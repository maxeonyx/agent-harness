//! The keeper's named pipe ([`crate::pipe`]), which only its own Windows
//! user can open: the keeper's [`Listener`], and the client's end that
//! `harness-edge connect` relays over SSH.
//!
//! Each connection is one [`Pipe`] handle, split into a [`Reading`] and a
//! [`Writing`] half used from two threads at once. A handle opened for
//! synchronous I/O would make a write wait behind a read blocked on the
//! other side, so both ends are opened overlapped and each call waits for
//! its own completion.

use std::io::{self, Read, Write};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use ::windows::Win32::Foundation::{
    CloseHandle, ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_NO_DATA, ERROR_PIPE_BUSY,
    ERROR_PIPE_CONNECTED, ERROR_PIPE_NOT_CONNECTED, GENERIC_READ, GENERIC_WRITE, HANDLE, HLOCAL,
    LocalFree,
};
use ::windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use ::windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use ::windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FILE_SHARE_NONE,
    OPEN_EXISTING, PIPE_ACCESS_DUPLEX, ReadFile, WriteFile,
};
use ::windows::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};
use ::windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT, WaitNamedPipeW,
};
use ::windows::Win32::System::Threading::{CreateEventW, GetCurrentProcess, OpenProcessToken};
use ::windows::core::{HSTRING, PWSTR};

/// One end of a connection on the keeper's pipe.
struct Pipe(HANDLE);

// SAFETY: a pipe handle may be used from any thread, and overlapped calls on
// it from several at once.
unsafe impl Send for Pipe {}
// SAFETY: as above.
unsafe impl Sync for Pipe {}

impl Drop for Pipe {
    fn drop(&mut self) {
        // SAFETY: we own the handle, and nothing uses it after this.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

impl Pipe {
    /// Runs one overlapped call to completion and returns the bytes it
    /// moved.
    fn complete(
        &self,
        call: impl FnOnce(*mut OVERLAPPED) -> ::windows::core::Result<()>,
    ) -> io::Result<u32> {
        // SAFETY: an unnamed manual-reset event, closed below.
        let event = unsafe { CreateEventW(None, true, false, None) }.map_err(io)?;
        let mut overlapped = OVERLAPPED {
            hEvent: event,
            ..Default::default()
        };
        let mut moved = 0;
        let result = match call(&mut overlapped) {
            Err(e) if e.code() != ERROR_IO_PENDING.to_hresult() => Err(e),
            // SAFETY: `overlapped` and its event live until the call is
            // complete, which this waits for.
            _ => unsafe { GetOverlappedResult(self.0, &overlapped, &mut moved, true) },
        };
        // SAFETY: the call is complete; nothing waits on the event.
        let _ = unsafe { CloseHandle(event) };
        result.map(|()| moved).map_err(io)
    }
}

/// A Windows error as the [`io::Error`] of its Win32 code, so its text and
/// [`io::Error::raw_os_error`] are Windows' own.
fn io(e: ::windows::core::Error) -> io::Error {
    let code = e.code().0 as u32;
    if code & 0xFFFF_0000 == 0x8007_0000 {
        io::Error::from_raw_os_error((code & 0xFFFF) as i32)
    } else {
        io::Error::other(e)
    }
}

fn is(e: &io::Error, code: ::windows::Win32::Foundation::WIN32_ERROR) -> bool {
    e.raw_os_error() == Some(code.0 as i32)
}

/// Whether an error means the other end has gone.
fn closed(e: &io::Error) -> bool {
    [ERROR_BROKEN_PIPE, ERROR_NO_DATA, ERROR_PIPE_NOT_CONNECTED]
        .into_iter()
        .any(|code| is(e, code))
}

/// The reading half of a connection.
pub struct Reading(Arc<Pipe>);

/// The writing half of a connection. Dropping the keeper's closes the
/// connection, so its reading half ends.
pub struct Writing {
    pipe: Arc<Pipe>,
    keeper: bool,
}

fn halves(pipe: Pipe, keeper: bool) -> (Reading, Writing) {
    let pipe = Arc::new(pipe);
    (Reading(pipe.clone()), Writing { pipe, keeper })
}

impl Read for Reading {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        (&*self.0).read(buf)
    }
}

impl Write for Writing {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        (&*self.pipe).write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for Writing {
    fn drop(&mut self) {
        if self.keeper {
            // SAFETY: the handle lives while `pipe` does; a read waiting on
            // it fails with ERROR_PIPE_NOT_CONNECTED, which reads as the end.
            let _ = unsafe { DisconnectNamedPipe(self.pipe.0) };
        }
    }
}

impl Read for &Pipe {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        // SAFETY: `buf` outlives the call, which `complete` waits for.
        match self.complete(|o| unsafe { ReadFile(self.0, Some(buf), None, Some(o)) }) {
            Ok(n) => Ok(n as usize),
            Err(e) if closed(&e) => Ok(0),
            Err(e) => Err(e),
        }
    }
}

impl Write for &Pipe {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        // SAFETY: `buf` outlives the call, which `complete` waits for.
        self.complete(|o| unsafe { WriteFile(self.0, Some(buf), None, Some(o)) })
            .map(|n| n as usize)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The keeper's end: the pipe, and the instance of it waiting for the next
/// client.
pub struct Listener {
    name: HSTRING,
    owner_only: SecurityDescriptor,
    next: Pipe,
}

// SAFETY: the security descriptor is only read, to make each new instance,
// and the pipe handle may move between threads.
unsafe impl Send for Listener {}

/// How long a new keeper waits for the one it replaces to let go of the
/// pipe.
const HAND_OVER: Duration = Duration::from_secs(30);

impl Listener {
    /// Takes the pipe `name`, which only this process's user can open, and
    /// only from this machine. While another keeper has it, waits up to
    /// [`HAND_OVER`] for it to let go, as the one this build replaces does.
    pub fn take(name: &str) -> Result<Listener, String> {
        let name = HSTRING::from(name);
        let owner_only = SecurityDescriptor::owner_only()
            .map_err(|e| format!("making the pipe's security descriptor: {e}"))?;
        let until = Instant::now() + HAND_OVER;
        let next = loop {
            match instance(&name, &owner_only, true) {
                Ok(next) => break next,
                Err(_) if Instant::now() < until => thread::sleep(Duration::from_millis(250)),
                Err(e) => {
                    return Err(format!(
                        "can't take {name}: {e}; another keeper has held it for {HAND_OVER:?}"
                    ));
                }
            }
        };
        Ok(Listener {
            name,
            owner_only,
            next,
        })
    }
}

impl crate::platform::Listener for Listener {
    /// Waits for the next client and returns its connection. A client that
    /// hangs up before it is accepted is passed over.
    fn accept(&mut self) -> io::Result<crate::platform::Channel> {
        loop {
            let waiting = &self.next;
            // SAFETY: the handle is ours; `complete` waits for the call.
            let connected = waiting.complete(|o| unsafe { ConnectNamedPipe(waiting.0, Some(o)) });
            let fresh = instance(&self.name, &self.owner_only, false)?;
            let taken = std::mem::replace(&mut self.next, fresh);
            match connected {
                Err(e) if closed(&e) => continue,
                Err(e) if !is(&e, ERROR_PIPE_CONNECTED) => return Err(e),
                _ => {
                    let (read, write) = halves(taken, true);
                    return Ok(crate::platform::Channel {
                        read: Box::new(read),
                        write: Box::new(write),
                    });
                }
            }
        }
    }
}

fn instance(name: &HSTRING, security: &SecurityDescriptor, first: bool) -> io::Result<Pipe> {
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: security.0.0,
        bInheritHandle: false.into(),
    };
    let mut mode = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED;
    if first {
        mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
    }
    // SAFETY: `name` and `attributes` outlive the call.
    let handle = unsafe {
        CreateNamedPipeW(
            name,
            mode,
            PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            1 << 16,
            1 << 16,
            0,
            Some(&attributes),
        )
    };
    if handle.is_invalid() {
        return Err(io::Error::last_os_error());
    }
    Ok(Pipe(handle))
}

/// A security descriptor whose only entry gives this process's user full
/// access.
struct SecurityDescriptor(PSECURITY_DESCRIPTOR);

impl SecurityDescriptor {
    fn owner_only() -> io::Result<SecurityDescriptor> {
        let sid = current_user_sid()?;
        let sddl = HSTRING::from(format!("D:P(A;;GA;;;{sid})"));
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: `sddl` outlives the call; the descriptor is freed on drop.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &sddl,
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )
        }
        .map_err(io)?;
        Ok(SecurityDescriptor(descriptor))
    }
}

impl Drop for SecurityDescriptor {
    fn drop(&mut self) {
        // SAFETY: Windows allocated it with LocalAlloc.
        unsafe { LocalFree(Some(HLOCAL(self.0.0))) };
    }
}

/// This process's user, as an SDDL SID string (`S-1-5-21-…`).
fn current_user_sid() -> io::Result<String> {
    let mut token = HANDLE::default();
    // SAFETY: the token handle is closed below.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.map_err(io)?;
    let mut buffer = vec![0u8; 256];
    let mut len = 0;
    // SAFETY: `buffer` holds its length in bytes and outlives the call.
    let got = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            buffer.len() as u32,
            &mut len,
        )
    };
    // SAFETY: we opened it above and use it no more.
    let _ = unsafe { CloseHandle(token) };
    got.map_err(io)?;
    // SAFETY: GetTokenInformation filled `buffer` with a TOKEN_USER, whose
    // SID points into the same buffer.
    let user = unsafe { &*buffer.as_ptr().cast::<TOKEN_USER>() };
    let mut text = PWSTR::null();
    // SAFETY: the SID is valid while `buffer` lives; `text` is freed below.
    unsafe { ConvertSidToStringSidW(user.User.Sid, &mut text) }.map_err(io)?;
    // SAFETY: Windows wrote a NUL-terminated string there.
    let sid = unsafe { text.to_string() };
    // SAFETY: Windows allocated it with LocalAlloc.
    unsafe { LocalFree(Some(HLOCAL(text.0.cast()))) };
    sid.map_err(|e| io::Error::other(format!("this user's SID is not text: {e}")))
}

/// A client's end of the pipe `name`, waiting a while if every instance is
/// busy.
pub fn open(name: &str) -> io::Result<(Reading, Writing)> {
    let name = HSTRING::from(name);
    loop {
        // SAFETY: `name` outlives the call; the handle is owned by `Pipe`.
        match unsafe {
            CreateFileW(
                &name,
                (GENERIC_READ | GENERIC_WRITE).0,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                None,
            )
        } {
            Ok(handle) => return Ok(halves(Pipe(handle), false)),
            Err(e) if e.code() == ERROR_PIPE_BUSY.to_hresult() => {
                // SAFETY: `name` outlives the call.
                if !unsafe { WaitNamedPipeW(&name, 5_000) }.as_bool() {
                    return Err(io(e));
                }
            }
            Err(e) => return Err(io(e)),
        }
    }
}
