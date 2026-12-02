//! Max's Edge: where its data is, which profiles it has, the endpoint it
//! writes each time it starts with remote debugging on, and starting it.

use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ::windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0, WAIT_TIMEOUT};
use ::windows::Win32::Storage::FileSystem::{
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FindCloseChangeNotification,
    FindFirstChangeNotificationW, FindNextChangeNotification,
};
use ::windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use ::windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use ::windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use ::windows::Win32::System::Threading::{
    CREATE_NEW_PROCESS_GROUP, CreateProcessW, PROCESS_INFORMATION, STARTF_USESHOWWINDOW,
    STARTUPINFOW, WaitForSingleObject,
};
use ::windows::Win32::UI::WindowsAndMessaging::SW_SHOWMINNOACTIVE;
use ::windows::core::{HSTRING, PCWSTR, PWSTR, w};

use super::failed;
use crate::local_state::{self, Profile};

/// Edge's `User Data`, which holds every profile.
pub fn user_data() -> Result<PathBuf, String> {
    let local = std::env::var_os("LOCALAPPDATA")
        .ok_or("LOCALAPPDATA is not set, so I can't find Edge's data")?;
    Ok(Path::new(&local).join(r"Microsoft\Edge\User Data"))
}

/// The profiles of the Edge whose data is `user_data`.
pub fn profiles(user_data: &Path) -> Result<Vec<Profile>, String> {
    let path = user_data.join("Local State");
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("can't read {}: {e}", path.display()))?;
    local_state::profiles(&text)
}

/// The browser endpoint Edge last wrote to `DevToolsActivePort`, such as
/// `ws://127.0.0.1:64758/devtools/browser/dc62…`, or `None` if there is
/// none (remote debugging off, or Edge never started with it on). Edge
/// leaves the file behind when it closes, so the endpoint may be stale: a
/// refused connection means Edge is not running.
pub fn endpoint(user_data: &Path) -> Option<String> {
    let text = std::fs::read_to_string(user_data.join("DevToolsActivePort")).ok()?;
    let mut lines = text.lines();
    let port: u16 = lines.next()?.trim().parse().ok()?;
    let path = lines.next()?.trim();
    path.starts_with('/')
        .then(|| format!("ws://127.0.0.1:{port}{path}"))
}

/// Calls `look` now, each time a file in `user_data` changes (as
/// `DevToolsActivePort` does each time Edge starts with remote debugging
/// on), and at least every `every`, for what no file shows. Returns only if
/// Windows stops telling it about changes.
pub fn watch(user_data: &Path, every: Duration, mut look: impl FnMut()) -> String {
    let dir: Vec<u16> = user_data.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: `dir` is a NUL-terminated wide string that outlives the call.
    let watch = match unsafe {
        FindFirstChangeNotificationW(
            PCWSTR(dir.as_ptr()),
            false,
            FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE,
        )
    } {
        Ok(watch) => watch,
        Err(e) => return failed(&format!("watching {}", user_data.display()), e),
    };
    let every = u32::try_from(every.as_millis()).unwrap_or(u32::MAX);
    let why = loop {
        look();
        // SAFETY: `watch` is a live change notification handle until the
        // FindCloseChangeNotification below.
        match unsafe { WaitForSingleObject(watch, every) } {
            WAIT_TIMEOUT => continue,
            WAIT_OBJECT_0 => {}
            _ => break format!("waiting on changes to {}", user_data.display()),
        }
        // SAFETY: as above.
        if let Err(e) = unsafe { FindNextChangeNotification(watch) } {
            break failed("re-arming the watch on Edge's data", e);
        }
    };
    // SAFETY: as above; nothing uses `watch` after this.
    let _ = unsafe { FindCloseChangeNotification(watch) };
    why
}

/// Whether Edge runs in this Windows session.
pub fn running() -> bool {
    let mine = session(std::process::id());
    // SAFETY: the snapshot is closed below; each entry is a plain struct.
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return false;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = false;
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more && !found {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(0);
            found = String::from_utf16_lossy(&entry.szExeFile[..len])
                .eq_ignore_ascii_case("msedge.exe")
                && session(entry.th32ProcessID) == mine;
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
        found
    }
}

fn session(pid: u32) -> Option<u32> {
    let mut session = 0;
    // SAFETY: `session` outlives the call.
    unsafe { ProcessIdToSessionId(pid, &mut session) }.ok()?;
    Some(session)
}

/// Runs Edge with `args` (none starts it as Max would from the taskbar, so
/// it opens what his settings say), asking for its window minimised and
/// without focus. If Edge runs, the new process hands `args` to it and
/// exits. Returns once the process has started.
pub fn launch(args: &str) -> Result<(), String> {
    let exe = installed_edge()?;
    let mut command: Vec<u16> = format!("\"{}\" {args}", exe.display())
        .encode_utf16()
        .chain([0])
        .collect();
    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        dwFlags: STARTF_USESHOWWINDOW,
        wShowWindow: SW_SHOWMINNOACTIVE.0 as u16,
        ..Default::default()
    };
    let mut started = PROCESS_INFORMATION::default();
    // SAFETY: `command` is a writable NUL-terminated buffer, and the
    // structures live across the call.
    unsafe {
        CreateProcessW(
            &HSTRING::from(exe.as_path()),
            Some(PWSTR(command.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_NEW_PROCESS_GROUP,
            None,
            PCWSTR::null(),
            &startup,
            &mut started,
        )
    }
    .map_err(|e| failed(&format!("starting {}", exe.display()), e))?;
    // SAFETY: CreateProcessW gave us these handles, and we keep neither.
    unsafe {
        let _ = CloseHandle(started.hThread);
        let _ = CloseHandle(started.hProcess);
    }
    Ok(())
}

/// Where Edge is installed, as Windows' App Paths says.
fn installed_edge() -> Result<PathBuf, String> {
    let mut buffer = vec![0u16; 1024];
    let mut bytes = (buffer.len() * 2) as u32;
    // SAFETY: `buffer` holds `bytes` bytes and outlives the call.
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\msedge.exe"),
            PCWSTR::null(),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    }
    .ok()
    .map_err(|e| failed("finding Edge in App Paths", e))?;
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    Ok(PathBuf::from(String::from_utf16_lossy(&buffer[..len])))
}
