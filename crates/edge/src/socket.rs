//! The channel clients reach the keeper by on Linux: a Unix socket.

use std::io;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;

use crate::platform::{Channel, Listener};

/// The keeper's Unix socket at `path`, readable and writable by its user
/// alone.
pub struct Socket(UnixListener);

impl Socket {
    pub fn bind(path: &Path) -> io::Result<Socket> {
        if UnixStream::connect(path).is_ok() {
            return Err(io::Error::new(
                io::ErrorKind::AddrInUse,
                format!("a keeper already listens at {}", path.display()),
            ));
        }
        let _ = std::fs::remove_file(path);
        let listener = UnixListener::bind(path)?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        Ok(Socket(listener))
    }
}

impl Listener for Socket {
    fn accept(&mut self) -> io::Result<Channel> {
        let (stream, _) = self.0.accept()?;
        Ok(Channel {
            read: Box::new(stream.try_clone()?),
            write: Box::new(Closer(stream)),
        })
    }
}

/// The writing half of a client's socket, which closes the whole socket
/// when dropped.
struct Closer(UnixStream);

impl io::Write for Closer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        io::Write::write(&mut self.0, bytes)
    }
    fn flush(&mut self) -> io::Result<()> {
        io::Write::flush(&mut self.0)
    }
}

impl Drop for Closer {
    fn drop(&mut self) {
        let _ = self.0.shutdown(std::net::Shutdown::Both);
    }
}
