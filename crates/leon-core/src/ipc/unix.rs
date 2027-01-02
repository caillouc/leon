//! Unix sockets, at their own paths: the 0700 data folder keeps other
//! users out. A socket path must stay under the system's limit (104 bytes
//! on macOS).

use std::io;
use std::os::unix::fs::FileTypeExt as _;
use std::path::Path;

/// A connection a [`Listener`] took.
pub type Accepted = tokio::net::UnixStream;
/// A connection to a [`Listener`].
pub type Connected = tokio::net::UnixStream;
/// A blocking connection to a [`Listener`], from [`connect_blocking`].
pub type Blocking = std::os::unix::net::UnixStream;

/// Takes connections at a path.
#[derive(Debug)]
pub struct Listener(tokio::net::UnixListener);

impl Listener {
    /// Listens at `path`, within a tokio runtime. A socket there that no
    /// one listens on, left by a process that ended, is replaced; one in
    /// use fails with [`io::ErrorKind::AddrInUse`], any other file with
    /// [`io::ErrorKind::AlreadyExists`].
    pub fn bind(path: &Path) -> io::Result<Self> {
        if let Ok(meta) = std::fs::symlink_metadata(path) {
            if !meta.file_type().is_socket() {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "a file that is not a socket is there",
                ));
            }
            if Blocking::connect(path).is_ok() {
                return Err(io::Error::new(
                    io::ErrorKind::AddrInUse,
                    "another process listens there",
                ));
            }
            std::fs::remove_file(path)?;
        }
        tokio::net::UnixListener::bind(path).map(Self)
    }

    /// The next connection.
    pub async fn accept(&mut self) -> io::Result<Accepted> {
        self.0.accept().await.map(|(stream, _)| stream)
    }
}

/// Connects to the listener at `path`.
pub async fn connect(path: &Path) -> io::Result<Connected> {
    Connected::connect(path).await
}

/// Connects to the listener at `path`, blocking.
pub fn connect_blocking(path: &Path) -> io::Result<Blocking> {
    Blocking::connect(path)
}

/// Whether something listens, or listened, at `path`: its socket is there.
/// Connects to nothing.
pub fn exists(path: &Path) -> bool {
    path.exists()
}
