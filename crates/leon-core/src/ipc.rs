//! Lines between Leon's own processes on this machine: the app tools' bridge
//! and the app (P10), Leon and a conversation's holder (I24). Each listener
//! has a path: on Unix, its socket there; on Windows, a file there naming
//! its named pipe (a fresh random name per listener), so two data folders,
//! or two holders, never share one.
//!
//! On Windows a pipe has no half-close: shutting down a stream's writing
//! side does nothing, the other side reads the end only once the stream is
//! dropped.

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
pub use unix::{Accepted, Blocking, Connected, Listener, connect, connect_blocking, exists};
#[cfg(windows)]
pub use windows::{Accepted, Blocking, Connected, Listener, connect, connect_blocking, exists};

/// How long a listener waits for a client's first line. Leon's own clients
/// write it at once; one that says nothing is dropped, so another account
/// opening a Windows pipe read-only cannot keep its instances taken.
#[cfg(windows)]
pub const FIRST_LINE: std::time::Duration = std::time::Duration::from_secs(5);

#[cfg(test)]
mod tests;
