//! Named pipes. A listener's pipe has a fresh random name,
//! `\\.\pipe\leon-<128 random bits>`, written in the file at its path once
//! the pipe exists (whole: written aside, then moved in place); connecting
//! reads the file, then opens the pipe. A name is never used twice, so
//! another account cannot take a listener's name before it: pipe names are
//! listable while in use, but by then they are taken. The file outlives
//! its pipe, though, and another account may then create a pipe of that
//! name: a listener never trusts what it replaces (`instance.lock` keeps
//! Leon to one instance, and a holder's folder is emptied before it
//! starts).
//!
//! Each listener keeps one instance of its pipe waiting for the next
//! connection. Only this machine's processes may connect
//! (`reject_remote_clients`), and a listener may only identify a client,
//! never act as it (`SECURITY_IDENTIFICATION`, as tokio's clients). The
//! pipe has Windows' default security: full control for its creator,
//! `LocalSystem` and administrators, read access for everyone and
//! anonymous ("Named Pipe Security and Access Rights", Microsoft Learn,
//! read 2026-12-04). So only the user running Leon, or an administrator,
//! can send a line; another user can connect read-only, and is dropped
//! once [`super::FIRST_LINE`] passes without a line.
//!
//! Error codes and flags are Win32's (`winerror.h`, `WinBase.h`).

use std::fmt::Write as _;
use std::io;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[cfg(test)]
use super::tests::current_process_sid;
use tokio::net::windows::named_pipe::{
    ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions,
};
use windows_permissions::Sid;
use windows_permissions::constants::{SeObjectType, SecurityInformation};
#[cfg(not(test))]
use windows_permissions::utilities::current_process_sid;
use windows_permissions::wrappers::{GetSecurityDescriptorOwner, GetSecurityInfo};

/// `ERROR_PIPE_BUSY`: every instance of the pipe is connected.
const PIPE_BUSY: i32 = 231;
/// How long a connection waits for a busy pipe.
const BUSY_WAIT: Duration = Duration::from_secs(2);
/// How often it tries again meanwhile.
const BUSY_RETRY: Duration = Duration::from_millis(20);
/// `SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION`: the listener may
/// identify the client, not act as it.
const IDENTIFICATION_ONLY: u32 = 0x0010_0000 | 0x0001_0000;
/// Where Windows lists the pipes, and how Leon's names start there.
const PIPES: &str = r"\\.\pipe\";
const PREFIX: &str = "leon-";

/// A connection a [`Listener`] took.
pub type Accepted = NamedPipeServer;
/// A connection to a [`Listener`].
pub type Connected = NamedPipeClient;
/// A blocking connection to a [`Listener`], from [`connect_blocking`]: one
/// thread at a time may use it (a synchronous pipe handle serialises its
/// reads and writes).
pub type Blocking = std::fs::File;

/// Takes connections at a path.
#[derive(Debug)]
pub struct Listener {
    pipe: String,
    /// The instance waiting for the next connection.
    next: NamedPipeServer,
}

impl Listener {
    /// Listens at `path`, within a tokio runtime: a new pipe, its name
    /// written at `path` over whatever was there.
    pub fn bind(path: &Path) -> io::Result<Self> {
        let pipe = fresh_name()?;
        let next = options().first_pipe_instance(true).create(&pipe)?;
        let mut staged = path.as_os_str().to_owned();
        staged.push(format!(".{}.new", std::process::id()));
        let staged = PathBuf::from(staged);
        std::fs::write(&staged, &pipe)?;
        std::fs::rename(&staged, path).inspect_err(|_| {
            let _ = std::fs::remove_file(&staged);
        })?;
        Ok(Self { pipe, next })
    }

    /// The next connection. A new instance waits for the one after, even
    /// when this one failed (its client left before it was taken).
    pub async fn accept(&mut self) -> io::Result<Accepted> {
        let connected = self.next.connect().await;
        let next = options().create(&self.pipe)?;
        let taken = std::mem::replace(&mut self.next, next);
        connected.map(|()| taken)
    }
}

fn options() -> ServerOptions {
    let mut options = ServerOptions::new();
    options.reject_remote_clients(true);
    options
}

/// `\\.\pipe\leon-` and 128 random bits, never used before.
fn fresh_name() -> io::Result<String> {
    let mut bits = [0; 16];
    getrandom::fill(&mut bits).map_err(io::Error::other)?;
    Ok(bits
        .iter()
        .fold(format!("{PIPES}{PREFIX}"), |mut name, byte| {
            let _ = write!(name, "{byte:02x}");
            name
        }))
}

/// The pipe whose name is written at `path`, if one is: a missing or
/// foreign file means nothing listens.
fn pipe(path: &Path) -> io::Result<String> {
    let text = std::fs::read_to_string(path)?;
    let name = text.trim();
    if name
        .strip_prefix(PIPES)
        .is_some_and(|n| n.starts_with(PREFIX))
    {
        Ok(name.to_owned())
    } else {
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            "no pipe name there",
        ))
    }
}

/// Check the open handle before any bytes go to the server. A pipe name
/// left by a crashed holder can now belong to another account. Checking
/// the name before opening would also race a replacement.
fn verified<H: AsRawHandle>(handle: H, expected: &Sid) -> io::Result<H> {
    let descriptor = GetSecurityInfo(
        &handle,
        SeObjectType::SE_FILE_OBJECT,
        SecurityInformation::Owner,
    )?;
    if GetSecurityDescriptorOwner(&descriptor)? != Some(expected) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Leon pipe owner does not match the current Windows user",
        ));
    }
    Ok(handle)
}

/// Whether `error` is a busy pipe (between two connections) that is still
/// worth waiting for.
fn busy(error: &io::Error, started: Instant) -> bool {
    error.raw_os_error() == Some(PIPE_BUSY) && started.elapsed() < BUSY_WAIT
}

/// Connects to the listener at `path`, waiting a little while its pipe is
/// busy.
pub async fn connect(path: &Path) -> io::Result<Connected> {
    let pipe = pipe(path)?;
    let started = Instant::now();
    loop {
        match ClientOptions::new().open(&pipe) {
            Err(error) if busy(&error, started) => tokio::time::sleep(BUSY_RETRY).await,
            opened => return verified(opened?, &*current_process_sid()?),
        }
    }
}

/// Connects to the listener at `path`, blocking, waiting a little while
/// its pipe is busy.
pub fn connect_blocking(path: &Path) -> io::Result<Blocking> {
    let pipe = pipe(path)?;
    let started = Instant::now();
    loop {
        match std::os::windows::fs::OpenOptionsExt::security_qos_flags(
            std::fs::OpenOptions::new().read(true).write(true),
            IDENTIFICATION_ONLY,
        )
        .open(&pipe)
        {
            Err(error) if busy(&error, started) => std::thread::sleep(BUSY_RETRY),
            opened => return verified(opened?, &*current_process_sid()?),
        }
    }
}

/// Looks for the saved name in Windows' list of pipes without taking a
/// waiting instance. This is only a hint. Both clients verify the owner
/// on the connected handle before use.
pub fn exists(path: &Path) -> bool {
    let Ok(pipe) = pipe(path) else {
        return false;
    };
    let name = &pipe[PIPES.len()..];
    std::fs::read_dir(PIPES)
        .is_ok_and(|pipes| pipes.flatten().any(|entry| entry.file_name() == name))
}
