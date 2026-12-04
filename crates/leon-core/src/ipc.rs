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

#[cfg(test)]
mod tests;
