//! Descriptors kept across an `execve`.

use std::io;
use std::os::fd::{FromRawFd, OwnedFd, RawFd};

/// Keep `fd` open across an `execve` (`kept`), clearing its close-on-exec,
/// or close it there again.
pub fn keep(fd: RawFd, kept: bool) -> io::Result<()> {
    let flags = if kept { 0 } else { libc::FD_CLOEXEC };
    // SAFETY: fcntl on a descriptor number; one that is not open fails.
    if unsafe { libc::fcntl(fd, libc::F_SETFD, flags) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Take a descriptor an earlier image of this process kept across its
/// `execve` ([`keep`]): close it on the next exec, and own it. Fails if no
/// descriptor `fd` is open. Take each before starting any thread or
/// process, so none is leaked into a child.
pub fn take(fd: RawFd) -> io::Result<OwnedFd> {
    keep(fd, false).map_err(|e| io::Error::new(e.kind(), format!("descriptor {fd}: {e}")))?;
    // SAFETY: an open descriptor that the earlier image handed this one and
    // nothing in this image owns yet.
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}
