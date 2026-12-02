//! The keeper's log: everything it writes to stderr, each line stamped
//! with the local time, appended to `%LOCALAPPDATA%\harness-edge\keeper.log`.
//! The logon task runs the keeper with no console anyone sees, so this is
//! the only place what it did shows.

use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, PipeWriter, Write};
use std::os::windows::io::AsRawHandle;
use std::path::PathBuf;
use std::thread::{self, JoinHandle};

use ::windows::Win32::Foundation::HANDLE;
use ::windows::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, SetStdHandle};
use ::windows::Win32::System::SystemInformation::GetLocalTime;

/// The log grows to this, then starts again, keeping the last one as
/// `keeper.old.log`.
const LIMIT: u64 = 10 << 20;

/// Sends stderr to the log until dropped.
pub struct Log {
    stderr: HANDLE,
    writer: Option<PipeWriter>,
    stamping: Option<JoinHandle<()>>,
}

/// Where the log is.
pub fn path() -> Result<PathBuf, String> {
    let local = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
    Ok(PathBuf::from(local).join(r"harness-edge\keeper.log"))
}

/// Sends this process's stderr to the log.
pub fn to_file() -> Result<Log, String> {
    let path = path()?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > LIMIT) {
        let _ = std::fs::rename(&path, path.with_file_name("keeper.old.log"));
    }
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let (reader, writer) = std::io::pipe().map_err(|e| format!("a pipe for stderr: {e}"))?;
    // SAFETY: plain calls; Rust's stderr looks the handle up on each write.
    let stderr = unsafe { GetStdHandle(STD_ERROR_HANDLE) }
        .map_err(|e| format!("this process's stderr: {}", e.message()))?;
    // SAFETY: `writer` stays open until `Log` is dropped, which puts the
    // old handle back first.
    unsafe { SetStdHandle(STD_ERROR_HANDLE, HANDLE(writer.as_raw_handle())) }
        .map_err(|e| format!("sending stderr to the log: {}", e.message()))?;
    let stamping = thread::spawn(move || stamp(BufReader::new(reader), file));
    Ok(Log {
        stderr,
        writer: Some(writer),
        stamping: Some(stamping),
    })
}

fn stamp(lines: impl BufRead, mut file: File) {
    for line in lines.lines() {
        let line = line.unwrap_or_else(|e| format!("(a line that is not text: {e})"));
        let _ = writeln!(file, "{} {line}", now());
    }
}

/// The local time, as `2026-12-02 10:51:03.123`.
fn now() -> String {
    // SAFETY: no arguments.
    let t = unsafe { GetLocalTime() };
    format!(
        "{}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
    )
}

impl Drop for Log {
    /// Writes out what is still on its way to the log.
    fn drop(&mut self) {
        // SAFETY: the handle stderr had before.
        let _ = unsafe { SetStdHandle(STD_ERROR_HANDLE, self.stderr) };
        drop(self.writer.take());
        if let Some(stamping) = self.stamping.take() {
            let _ = stamping.join();
        }
    }
}
