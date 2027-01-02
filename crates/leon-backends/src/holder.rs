//! The holder (I24): a small process of Leon's own, `leon hold <dir> --
//! <cli> <args…>`, that runs one conversation's CLI and outlives Leon. It
//! keeps the CLI's input open (Codex abandons its turn when its input
//! closes), appends what the CLI prints to `<dir>/out` and `<dir>/err`,
//! takes Leon's lines at `<dir>/sock` (a Unix socket, or on Windows the
//! file naming its named pipe: `leon_core::ipc`), and writes `<dir>/exit`
//! once the CLI has ended and all its output is written.
//!
//! On Windows, Leon's first line ([`HELLO`]) comes at once; a
//! client silent for `leon_core::ipc::FIRST_LINE` is dropped. Then a line
//! `>text` goes to the CLI's input as `text`; the line `!stop` ends the
//! CLI. When Leon goes away (its connection ends) between turns — no
//! `busy` mark — the holder ends the CLI and itself: only working agents
//! outlive Leon.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use leon_core::ipc::Listener;
use tokio::fs::{File, OpenOptions};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

#[cfg(windows)]
use crate::process::{NPM_CMD, NPM_CMD_FIX};

/// The files of a holder's folder.
pub(crate) const OUT: &str = "out";
pub(crate) const ERR: &str = "err";
pub(crate) const SOCK: &str = "sock";
pub(crate) const EXIT: &str = "exit";
/// Leon's marks: a turn runs; where in `out` it started.
pub(crate) const BUSY: &str = "busy";
pub(crate) const TURN: &str = "turn";
/// Leon's first line on a holder's connection.
pub(crate) const HELLO: &[u8] = b"!leon\n";

/// What Leon asks of the CLI.
enum Ask {
    Line(String),
    Stop,
}

/// Runs `cli` (its program, then its arguments) until it ends, as the
/// holder in `dir`. Its environment and folder are the holder's.
///
/// # Errors
/// When the folder, the listener or the CLI cannot be set up. On Windows a CLI that
/// cannot start leaves why in `err` and its exit mark, so Leon says so at
/// once.
pub async fn hold(dir: &Path, cli: &[String]) -> std::io::Result<()> {
    let Some((program, args)) = cli.split_first() else {
        return Err(std::io::Error::other("no CLI to run"));
    };
    tokio::fs::create_dir_all(dir).await?;
    let sock = dir.join(SOCK);
    #[cfg(windows)]
    let (mut child, out_file, err_file, listener) =
        start_windows(dir, &sock, program, args).await?;
    #[cfg(unix)]
    let mut child = tokio::process::Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let (Some(mut stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        return Err(std::io::Error::other("no stdio pipes"));
    };
    #[cfg(unix)]
    let (out_file, err_file) = (opened(&dir.join(OUT)).await?, opened(&dir.join(ERR)).await?);
    let out = tokio::spawn(append(stdout, out_file));
    let err = tokio::spawn(append(stderr, err_file));
    #[cfg(unix)]
    let listener = {
        let _ = tokio::fs::remove_file(&sock).await;
        Listener::bind(&sock)?
    };
    let (asks, mut asked) = unbounded_channel();
    let accepting = tokio::spawn(accept(listener, asks, dir.to_owned()));
    let status = loop {
        tokio::select! {
            status = child.wait() => break status,
            ask = asked.recv() => match ask {
                Some(Ask::Line(line)) => {
                    let line = format!("{line}\n");
                    if stdin.write_all(line.as_bytes()).await.is_err() {
                        end(&mut child).await;
                    }
                    let _ = stdin.flush().await;
                }
                Some(Ask::Stop) => end(&mut child).await,
                None => {}
            },
        }
    };
    accepting.abort();
    // A Unix socket's file, or a Windows pipe's name: nothing listens now.
    let _ = tokio::fs::remove_file(&sock).await;
    // The exit mark comes last: once it is there, the output is whole.
    let _ = out.await;
    let _ = err.await;
    let code = status
        .ok()
        .and_then(|s| s.code())
        .map_or_else(|| "signal".to_owned(), |c| c.to_string());
    tokio::fs::write(dir.join(EXIT), code).await
}

#[cfg(windows)]
async fn start_windows(
    dir: &Path,
    sock: &Path,
    program: &str,
    args: &[String],
) -> std::io::Result<(tokio::process::Child, File, File, Listener)> {
    // The output files exist before the listener: once Leon can connect,
    // it can read.
    let (out_file, mut err_file) = (opened(&dir.join(OUT)).await?, opened(&dir.join(ERR)).await?);
    // On Windows a locked name file can prevent publication. Do not start
    // a CLI that Leon cannot reach.
    let listener = match Listener::bind(sock) {
        Ok(listener) => listener,
        Err(error) => {
            startup_failed(
                dir,
                &mut err_file,
                &format!("could not start holder listener: {error}\n"),
            )
            .await?;
            return Err(error);
        }
    };
    let mut batch = false;
    let launched = leon_core::programs::command(None, program).and_then(|mut command| {
        command
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        batch = leon_core::programs::is_batch(Path::new(command.get_program()));
        tokio::process::Command::from(command).spawn()
    });
    let child = match launched {
        Ok(child) => child,
        Err(error) => {
            // Windows refuses a line break in a `.cmd`'s arguments.
            let why = if batch && error.kind() == std::io::ErrorKind::InvalidInput {
                format!("could not start {program}: {NPM_CMD}. {NPM_CMD_FIX}.\n")
            } else {
                format!("could not start {program}: {error}\n")
            };
            drop(listener);
            let _ = tokio::fs::remove_file(sock).await;
            startup_failed(dir, &mut err_file, &why).await?;
            return Err(error);
        }
    };
    Ok((child, out_file, err_file, listener))
}

#[cfg(windows)]
async fn startup_failed(dir: &Path, err: &mut File, why: &str) -> std::io::Result<()> {
    err.write_all(why.as_bytes()).await?;
    err.flush().await?;
    tokio::fs::write(dir.join(EXIT), "failed").await
}

/// Ends the CLI. On Windows with everything it started: an npm CLI is a
/// `.cmd` whose `cmd.exe` runs `node`, which would outlive `cmd.exe` and
/// keep its output open (`taskkill /T`: the process and its children).
#[cfg_attr(
    not(windows),
    allow(clippy::unused_async, reason = "awaits on Windows only")
)]
async fn end(child: &mut tokio::process::Child) {
    #[cfg(windows)]
    if let Some(pid) = child.id() {
        let taskkill = crate::process::taskkill(pid);
        if let Err(error) = tokio::process::Command::from(taskkill).status().await {
            tracing::debug!(%error, "ending a CLI's processes");
        }
    }
    if let Err(error) = child.start_kill() {
        tracing::debug!(%error, "stopping a CLI");
    }
}

/// `path`, created if needed, to append to.
async fn opened(path: &Path) -> std::io::Result<File> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .await
}

/// Appends everything `from` prints to `file`, as it comes.
async fn append(mut from: impl AsyncRead + Unpin, mut file: File) {
    let mut buf = vec![0; 64 * 1024];
    while let Ok(n) = from.read(&mut buf).await {
        if n == 0 || file.write_all(&buf[..n]).await.is_err() {
            break;
        }
        let _ = file.flush().await;
    }
}

/// Takes Leon's connections, one after another as Leon comes back. Once
/// the last one ends with no turn running, the CLI is ended.
async fn accept(mut listener: Listener, asks: UnboundedSender<Ask>, dir: PathBuf) {
    let connected = Arc::new(AtomicUsize::new(0));
    loop {
        let Ok(stream) = listener.accept().await else {
            // A client gone before it was taken: Leon connects again.
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };
        // Unix counts the socket as soon as it is accepted, even before
        // the connection task first runs. Windows waits for a greeting.
        #[cfg(unix)]
        connected.fetch_add(1, Ordering::SeqCst);
        tokio::spawn(connection(
            stream,
            asks.clone(),
            connected.clone(),
            dir.clone(),
        ));
    }
}

/// On Windows a silent client neither keeps a pipe instance nor ends
/// the CLI by leaving. A discard may start directly with `!stop`.
async fn connection(
    stream: impl AsyncRead + Unpin,
    asks: UnboundedSender<Ask>,
    connected: Arc<AtomicUsize>,
    dir: PathBuf,
) {
    let mut lines = BufReader::new(stream).lines();
    #[cfg(windows)]
    let mut pending = {
        let first = tokio::time::timeout(leon_core::ipc::FIRST_LINE, lines.next_line()).await;
        let Ok(Ok(Some(line))) = first else {
            return;
        };
        connected.fetch_add(1, Ordering::SeqCst);
        Some(line)
    };
    #[cfg(unix)]
    let mut pending = lines.next_line().await.unwrap_or_default();
    while let Some(line) = pending {
        let ask = if let Some(text) = line.strip_prefix('>') {
            Some(Ask::Line(text.to_owned()))
        } else if line == "!stop" {
            Some(Ask::Stop)
        } else {
            None
        };
        if let Some(ask) = ask
            && asks.send(ask).is_err()
        {
            return;
        }
        pending = lines.next_line().await.unwrap_or_default();
    }
    let left = connected.fetch_sub(1, Ordering::SeqCst) - 1;
    if left == 0 && !dir.join(BUSY).exists() {
        let _ = asks.send(Ask::Stop);
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use tokio::sync::mpsc::unbounded_channel;

    use super::connection;

    /// A client that says nothing (another account may open a Windows
    /// pipe read-only) is dropped after a few seconds, uncounted: it keeps
    /// no pipe instance and ends nothing.
    #[tokio::test(start_paused = true)]
    async fn a_silent_client_is_dropped_and_ends_nothing() {
        let (client, server) = tokio::io::duplex(64);
        let (asks, mut asked) = unbounded_channel();
        let connected = Arc::new(AtomicUsize::new(0));
        let serving = tokio::spawn(connection(server, asks, connected.clone(), PathBuf::new()));
        tokio::time::timeout(Duration::from_secs(60), serving)
            .await
            .unwrap()
            .unwrap();
        assert!(asked.try_recv().is_err());
        assert_eq!(connected.load(Ordering::SeqCst), 0);
        drop(client);
    }
}
