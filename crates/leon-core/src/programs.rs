//! Starting another program the same way on every system: found on a
//! `PATH` as the system's shell finds it, and without a console window
//! popping up on Windows.
//!
//! Windows' process flags are Win32's (`WinBase.h`).

use std::ffi::{OsStr, OsString};
use std::io::{self, BufRead as _, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

/// Maximum time a synchronous one-off CLI command may run.
const ONE_OFF_TIMEOUT: Duration = Duration::from_secs(30);

/// Maximum time a one-off command that transfers from the network may run
/// (`git fetch`, `gh release download`, a host's clone, a coding CLI's
/// installer): minutes on a slow link.
pub const TRANSFER_TIMEOUT: Duration = Duration::from_mins(10);

/// Maximum bytes retained from either stream of a one-off CLI command.
const ONE_OFF_OUTPUT_BYTES: usize = 8 * 1024 * 1024;

/// Starts a PowerShell script whose output is piped to Leon: in UTF-8, which
/// Windows PowerShell 5.1 otherwise writes in the OEM code page (I54).
pub const POWERSHELL_UTF8: &str = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; ";

/// Longest pause between checks for the exit of a command whose pipes have
/// closed.
const EXIT_POLL: Duration = Duration::from_millis(10);

/// `CREATE_NEW_PROCESS_GROUP`: Ctrl+C in Leon's console does not reach it.
#[cfg(windows)]
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
/// `CREATE_NO_WINDOW`: a console program gets a console without a window.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The user's login shell (`$SHELL`), where Leon reads `PATH` (I11);
/// `None` on Windows, which gives an app the user's whole `PATH` and has no
/// such shell.
pub fn login_shell() -> Option<OsString> {
    if cfg!(windows) {
        return None;
    }
    std::env::var_os("SHELL")
}

/// `name` with `PATH` set to `search` when given, without a console window.
/// On Windows it is looked for here, on that `PATH` (or the inherited one),
/// with `PATHEXT`; a program not found keeps its name, and starting it
/// fails as "not found". Elsewhere the system looks for it when it starts,
/// as a terminal does.
pub fn command(search: Option<&OsString>, name: &str) -> Command {
    #[cfg(windows)]
    let found = resolve_kept(search, name);
    #[cfg(windows)]
    let program = found.as_deref().map_or(OsStr::new(name), Path::as_os_str);
    #[cfg(not(windows))]
    let program = name;
    let mut command = Command::new(program);
    if let Some(search) = search {
        command.env("PATH", search);
    }
    hide_console(&mut command);
    command
}

/// Runs a one-off command with a deadline and bounded stdout and stderr.
///
/// Both pipes are drained while the child runs, so a verbose command cannot
/// stall on a full pipe. A timed-out (`TimedOut`) or over-limit
/// (`InvalidData`) command is stopped, with what it started, before this
/// function returns.
pub fn output(command: &mut Command) -> io::Result<Output> {
    output_within(command, ONE_OFF_TIMEOUT)
}

/// [`output`] with deadline `timeout`, e.g. [`TRANSFER_TIMEOUT`].
pub fn output_within(command: &mut Command, timeout: Duration) -> io::Result<Output> {
    output_with_limits(command, timeout, ONE_OFF_OUTPUT_BYTES)
}

/// Runs a host CLI's one-off command (`gh`, `glab`) as [`output`]: within
/// [`TRANSFER_TIMEOUT`] when it transfers from the network (`transfer`: a
/// clone, a download), else the short deadline. Stopped past its deadline
/// or its output limit, its error names the command. Each adapter sorts
/// the rest of its failures.
pub fn run_cli(command: &mut Command, transfer: bool) -> io::Result<Output> {
    let timeout = if transfer {
        TRANSFER_TIMEOUT
    } else {
        ONE_OFF_TIMEOUT
    };
    output_within(command, timeout).map_err(|e| named(command, e, timeout))
}

/// `error` of `command`, which ran within `timeout`, saying which command
/// when it was stopped at a limit: its program and first two arguments.
fn named(command: &Command, error: io::Error, timeout: Duration) -> io::Error {
    let what = || {
        let program = Path::new(command.get_program()).file_stem();
        let words: Vec<_> = program
            .into_iter()
            .chain(command.get_args().take(2))
            .map(OsStr::to_string_lossy)
            .collect();
        words.join(" ")
    };
    let message = match error.kind() {
        io::ErrorKind::InvalidData => format!("the output of {} is too large to show", what()),
        io::ErrorKind::TimedOut => format!(
            "{} took more than {} seconds and was stopped",
            what(),
            timeout.as_secs()
        ),
        _ => return error,
    };
    io::Error::new(error.kind(), message)
}

/// [`output_within`] in Leon's own process group, for an interactive shell:
/// in a group of its own, a terminal Leon was started from would stop it
/// as a background job (SIGTTIN) when it takes the terminal. A timeout
/// stops the program only, not what it started.
pub fn output_in_group(command: &mut Command, timeout: Duration) -> io::Result<Output> {
    hide_console(command);
    collect(command, timeout, ONE_OFF_OUTPUT_BYTES)
}

fn output_with_limits(
    command: &mut Command,
    timeout: Duration,
    max_output: usize,
) -> io::Result<Output> {
    // Its own process group: stopping it ends what it started (ssh under
    // git fetch), which would keep the pipes open.
    detach(command);
    collect(command, timeout, max_output)
}

/// Runs `command` and collects both its streams.
fn collect(command: &mut Command, timeout: Duration, max_output: usize) -> io::Result<Output> {
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn()?;
    let deadline = Instant::now() + timeout;
    let (sender, received) = mpsc::channel();
    read_pipe(
        child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("one-off command did not provide stdout"))?,
        0,
        max_output,
        sender.clone(),
    );
    read_pipe(
        child
            .stderr
            .take()
            .ok_or_else(|| io::Error::other("one-off command did not provide stderr"))?,
        1,
        max_output,
        sender,
    );
    let mut streams = [Vec::new(), Vec::new()];
    for _ in 0..streams.len() {
        let left = deadline.saturating_duration_since(Instant::now());
        match received.recv_timeout(left) {
            Ok((index, Ok(bytes))) => streams[index] = bytes,
            Ok((_, Err(error))) => {
                end(&mut child);
                return Err(error);
            }
            Err(_) => {
                end(&mut child);
                return Err(timed_out());
            }
        }
    }
    let status = exit(&mut child, deadline)?;
    let [stdout, stderr] = streams;
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

/// Reads `pipe` to its end on a thread of its own and sends it, tagged
/// `index`; stops as soon as it holds more than `max_output` bytes.
fn read_pipe<R: Read + Send + 'static>(
    pipe: R,
    index: usize,
    max_output: usize,
    sender: Sender<(usize, io::Result<Vec<u8>>)>,
) {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = match pipe.take(max_output as u64 + 1).read_to_end(&mut bytes) {
            Ok(_) if bytes.len() > max_output => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("one-off command output exceeded {max_output} bytes"),
            )),
            Ok(_) => Ok(bytes),
            Err(error) => Err(error),
        };
        // Nobody listens once the command has timed out.
        let _ = sender.send((index, result));
    });
}

/// `child`'s exit status once its pipes have closed, which is at its exit
/// unless it closed them early; stopped at `deadline`.
fn exit(child: &mut Child, deadline: Instant) -> io::Result<ExitStatus> {
    let mut pause = Duration::from_millis(1);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if Instant::now() >= deadline => {
                end(child);
                return Err(timed_out());
            }
            Ok(None) => {
                thread::sleep(pause);
                pause = (pause * 2).min(EXIT_POLL);
            }
            Err(error) => {
                end(child);
                return Err(error);
            }
        }
    }
}

fn timed_out() -> io::Error {
    io::Error::new(
        io::ErrorKind::TimedOut,
        "one-off command exceeded its deadline",
    )
}

/// The command that ends process `pid` with every process it started, for
/// holders and one-off commands: Windows' own `taskkill`, never one found
/// on `PATH`. An npm CLI is a `.cmd` whose `cmd.exe` runs `node`, which
/// would outlive `cmd.exe`.
#[cfg(windows)]
pub fn taskkill_tree(pid: u32) -> Command {
    let system = std::env::var_os("SystemRoot").map_or_else(|| r"C:\Windows".into(), PathBuf::from);
    let mut taskkill = Command::new(system.join(r"System32\taskkill.exe"));
    hide_console(&mut taskkill);
    taskkill
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    taskkill
}

/// Ends process group `pid` ([`detach`]): the one-off command and what it
/// started. POSIX `kill`; `--` so the negative id is not read as an option.
/// A process that leads no group has no group of that id: nothing ends.
#[cfg(not(windows))]
fn kill_group(pid: u32) -> Command {
    let mut kill = Command::new("kill");
    kill.args(["-s", "KILL", "--", &format!("-{pid}")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    kill
}

/// Ends `child` with what it started and waits for it: on Windows its
/// tree ([`taskkill_tree`]), elsewhere its process group when it leads one
/// ([`detach`]). Blocks briefly.
pub fn end(child: &mut Child) {
    #[cfg(windows)]
    let tree = taskkill_tree(child.id()).status();
    #[cfg(not(windows))]
    let tree = kill_group(child.id()).status();
    if let Err(error) = tree {
        tracing::debug!(%error, "ending a program's processes");
    }
    if let Err(error) = child.kill() {
        tracing::debug!(%error, "the program had already ended");
    }
    if let Err(error) = child.wait() {
        tracing::debug!(%error, "waiting for an ended program");
    }
}

/// Each line of `outputs` (a program's stdout, its stderr), as it comes,
/// each read on a thread of its own; the channel closes once all are
/// closed.
pub fn read_lines(outputs: impl IntoIterator<Item = Box<dyn Read + Send>>) -> Receiver<String> {
    let (tx, rx) = mpsc::channel();
    for output in outputs {
        let tx = tx.clone();
        thread::spawn(move || {
            for text in BufReader::new(output).lines().map_while(Result::ok) {
                if tx.send(text).is_err() {
                    break;
                }
            }
        });
    }
    rx
}

/// How often [`watch`] looks whether to stop.
const TICK: Duration = Duration::from_millis(100);

/// How a program run by [`watch`] ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ended {
    /// It exited by itself: whether it succeeded.
    Exited(bool),
    /// `cancel` was set: it was ended.
    Cancelled,
}

/// Runs a CLI's own login in the browser (I51), as long as the user takes:
/// what `read` finds in a line it prints (a one-time code, the page to
/// open) goes to `said`; it is ended once `cancel` is set. `Ok(Ok)` once it
/// ended well; `Ok(Err)` with what else it printed, or "cancelled"; `Err`
/// when it could not start. Blocks.
pub fn run_login(
    command: Command,
    cancel: &AtomicBool,
    read: fn(&str) -> Option<leon_domain::LoginSaid>,
    said: &mut dyn FnMut(leon_domain::LoginSaid),
) -> io::Result<Result<(), String>> {
    let mut lines: Vec<String> = Vec::new();
    let ended = watch(command, cancel, &mut |line| match read(line) {
        Some(found) => said(found),
        None if line.trim().is_empty() => {}
        None => lines.push(line.trim().to_owned()),
    })?;
    Ok(match ended {
        Ended::Exited(true) => Ok(()),
        Ended::Exited(false) if lines.is_empty() => Err("it ended without saying why".to_owned()),
        Ended::Exited(false) => Err(lines.join(" ")),
        Ended::Cancelled => Err("cancelled".to_owned()),
    })
}

/// Runs `command` to its end: each line it prints, on stdout or stderr,
/// goes to `line` as it comes; it is killed once `cancel` is set, looked at
/// every 100 ms. Its stdin is empty. Blocks.
fn watch(
    mut command: Command,
    cancel: &AtomicBool,
    line: &mut dyn FnMut(&str),
) -> io::Result<Ended> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn()?;
    let outputs: [Option<Box<dyn Read + Send>>; 2] = [
        child.stdout.take().map(|o| Box::new(o) as _),
        child.stderr.take().map(|e| Box::new(e) as _),
    ];
    let rx = read_lines(outputs.into_iter().flatten());
    loop {
        match rx.recv_timeout(TICK) {
            Ok(text) => line(&text),
            Err(RecvTimeoutError::Disconnected) => {
                return Ok(Ended::Exited(child.wait()?.success()));
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        // Exited, its output maybe still held open by a program it started
        // (a browser): what is already said is read, briefly. Exited before
        // a cancel, how it exited counts: a login done as Cancel came.
        if let Some(status) = child.try_wait()? {
            while let Ok(text) = rx.recv_timeout(TICK) {
                line(&text);
            }
            return Ok(Ended::Exited(status.success()));
        }
        if cancel.load(Ordering::SeqCst) {
            end(&mut child);
            return Ok(Ended::Cancelled);
        }
    }
}

/// Where `name` is on `search` (or the inherited `PATH`): the editors and
/// the Doctor ask, and on Windows [`command`] starts it.
pub fn resolve(search: Option<&OsString>, name: &str) -> Option<PathBuf> {
    let path = search.cloned().or_else(|| std::env::var_os("PATH"))?;
    find(&path, name)
}

/// [`resolve`], kept for the next call: every git and gh call starts its
/// program. A miss is not kept, so a program installed since is found; a
/// kept path gone since is looked for again.
#[cfg(windows)]
fn resolve_kept(search: Option<&OsString>, name: &str) -> Option<PathBuf> {
    use std::collections::BTreeMap;
    use std::sync::{Mutex, PoisonError};
    type Found = BTreeMap<(Option<OsString>, String), PathBuf>;
    static FOUND: Mutex<Found> = Mutex::new(BTreeMap::new());
    let key = (search.cloned(), name.to_owned());
    let kept = FOUND
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&key)
        .cloned();
    if let Some(path) = kept.filter(|path| runnable(path)) {
        return Some(path);
    }
    let path = resolve(search, name)?;
    FOUND
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(key, path.clone());
    Some(path)
}

/// `path` is a Windows batch script (`.cmd`, `.bat`), as npm installs a
/// CLI: Windows cannot pass it an argument with a line break (Rust refuses
/// to start it: "batch file arguments are invalid"; seen 2026-12-04).
pub fn is_batch(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat"))
}

/// `name` in one of `search`'s folders, runnable: on Windows, with one of
/// the extensions in `PATHEXT` (npm 11.16.0 installs a CLI as a `.cmd`, a
/// `.ps1` and an extensionless shell script; seen 2026-12-04). An absolute
/// path is only checked; a name with an extension is looked for as it is.
/// A relative folder (`.`, or an empty entry) is skipped: it would be read
/// from the current folder, a repository's for the holder.
pub fn find(search: &OsStr, name: &str) -> Option<PathBuf> {
    let path = Path::new(name);
    if path.is_absolute() {
        return runnable(path).then(|| path.to_owned());
    }
    #[cfg(windows)]
    let names: Vec<String> = if path.extension().is_some() {
        vec![name.to_owned()]
    } else {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_owned())
            .split(';')
            .filter(|ext| !ext.is_empty())
            .map(|ext| format!("{name}{ext}"))
            .collect()
    };
    #[cfg(not(windows))]
    let names = [name];
    std::env::split_paths(search)
        .filter(|dir| dir.is_absolute())
        .find_map(|dir| {
            names
                .iter()
                .map(|name| dir.join(name))
                .find(|path| runnable(path))
        })
}

/// A file that can be run: on Unix, one with an execute bit.
pub fn runnable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

/// No console window for `command` on Windows, where a console program
/// started from Leon would otherwise get one; nothing elsewhere.
pub fn hide_console(command: &mut Command) {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(command, CREATE_NO_WINDOW);
    #[cfg(not(windows))]
    let _ = command;
}

/// `command` in a process group of its own, so it outlives Leon and Leon's
/// terminal, and on Unix can be ended with all it started; on Windows also
/// without a console window.
pub fn detach(command: &mut Command) {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(command, 0);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(
        command,
        CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW,
    );
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use super::{Ended, find, is_batch, output_with_limits, run_login, watch};

    /// A shell running `script`.
    fn shell(script: &str) -> Command {
        let (program, flag) = if cfg!(windows) {
            ("cmd", "/C")
        } else {
            ("sh", "-c")
        };
        let mut command = Command::new(program);
        command.args([flag, script]);
        command
    }

    /// Every line, from stdout and stderr, as it comes; then how it ended.
    #[test]
    fn a_watched_program_says_each_line_then_how_it_ended() {
        let mut lines = Vec::new();
        let ended = watch(
            shell("echo code ABCD-1234 && echo failed 1>&2 && exit 3"),
            &AtomicBool::new(false),
            &mut |line| lines.push(line.trim().to_owned()),
        );
        lines.sort();
        assert_eq!(ended.unwrap(), Ended::Exited(false));
        assert_eq!(lines, ["code ABCD-1234", "failed"]);
        let ok = watch(shell("exit 0"), &AtomicBool::new(false), &mut |_| {});
        assert_eq!(ok.unwrap(), Ended::Exited(true));
    }

    /// A login: what it tells goes to `said`; its other lines say why it
    /// failed.
    #[test]
    fn a_login_says_its_code_then_why_it_failed() {
        let mut said = Vec::new();
        let ended = run_login(
            shell("echo code ABCD-1234 && echo the code expired 1>&2 && exit 1"),
            &AtomicBool::new(false),
            |line| {
                line.trim()
                    .strip_prefix("code ")
                    .map(|code| leon_domain::LoginSaid::Code(code.to_owned()))
            },
            &mut |s| said.push(s),
        );
        assert_eq!(ended.unwrap(), Err("the code expired".to_owned()));
        assert_eq!(said, [leon_domain::LoginSaid::Code("ABCD-1234".into())]);
    }

    /// Cancelled: ended at once, with what it started (on Windows the CLI
    /// may be a `cmd.exe` running the real one): the marker the started
    /// program would write after 2 s never comes.
    #[test]
    fn a_cancelled_program_is_ended_with_what_it_started() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("marker");
        #[cfg(windows)]
        let program = {
            let mut command = Command::new("cmd");
            std::os::windows::process::CommandExt::raw_arg(
                &mut command,
                format!(
                    "/C cmd /C \"ping -n 3 127.0.0.1 >NUL & type nul > {}\"",
                    marker.display()
                ),
            );
            command
        };
        #[cfg(not(windows))]
        let program = shell(&format!("sleep 2; touch '{}'", marker.display()));
        let cancel = Arc::new(AtomicBool::new(false));
        let setter = {
            let cancel = Arc::clone(&cancel);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(300));
                cancel.store(true, Ordering::SeqCst);
            })
        };
        let started = Instant::now();
        let ended = watch(program, &cancel, &mut |_| {});
        setter.join().unwrap();
        assert_eq!(ended.unwrap(), Ended::Cancelled);
        assert!(started.elapsed() < Duration::from_secs(2));
        std::thread::sleep(Duration::from_secs(4));
        assert!(!marker.exists(), "what it started still ran");
    }

    /// Exited while a program it started holds its output open: ended by
    /// its exit, not by the other's, what it said read. Cancelled once
    /// exited, how it exited counts: a login done as Cancel was clicked
    /// (finding 10).
    #[test]
    fn a_program_ends_when_it_exits_whatever_holds_its_output() {
        let script = if cfg!(windows) {
            "start /b ping -n 6 127.0.0.1 >NUL & echo done"
        } else {
            "sleep 5 & echo done"
        };
        let started = Instant::now();
        let cancel = AtomicBool::new(false);
        let mut lines = Vec::new();
        let ended = watch(shell(script), &cancel, &mut |l| {
            lines.push(l.trim().to_owned());
            // "done" is its last word: it has exited by then.
            std::thread::sleep(Duration::from_millis(300));
            cancel.store(true, Ordering::SeqCst);
        });
        assert_eq!(ended.unwrap(), Ended::Exited(true));
        assert_eq!(lines, ["done"]);
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    /// npm's `.cmd` (and a `.bat`) whatever the case; never a program.
    #[test]
    fn batch_scripts_are_told_apart() {
        let cases = [
            (r"C:\Users\u\AppData\Roaming\npm\claude.cmd", true),
            (r"C:\npm\CLAUDE.CMD", true),
            ("claude.bat", true),
            (r"C:\Users\u\.local\bin\claude.exe", false),
            (r"C:\npm\claude.ps1", false),
            ("/usr/local/bin/claude", false),
            ("claude.cmd.exe", false),
            ("cmd", false),
        ];
        for (path, batch) in cases {
            assert_eq!(is_batch(Path::new(path)), batch, "{path}");
        }
    }

    /// Found in a `PATH` folder when runnable; a plain file is not a tool.
    #[cfg(unix)]
    #[test]
    fn a_program_is_found_on_the_path() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().unwrap();
        let zed = dir.path().join("zed");
        std::fs::write(&zed, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&zed, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(dir.path().join("code"), "not runnable").unwrap();
        let search =
            std::env::join_paths([PathBuf::from("/nowhere"), dir.path().to_owned()]).unwrap();
        assert_eq!(find(&search, "zed"), Some(zed.clone()));
        assert_eq!(find(&search, "code"), None);
        // A path is only checked.
        assert_eq!(find(&search, &zed.to_string_lossy()), Some(zed));
        assert_eq!(find(&search, "/nowhere/zed"), None);
        // A relative folder is not read from the current one: here `/bin`.
        let up: PathBuf = std::env::current_dir()
            .unwrap()
            .components()
            .skip(1)
            .map(|_| "..")
            .collect();
        let bin = up.join("bin");
        assert!(bin.join("sh").is_file());
        assert_eq!(find(bin.as_os_str(), "sh"), None);
    }

    /// Found with an extension of `PATHEXT` (`.cmd`, `.exe`); the
    /// extensionless script npm puts next to a `.cmd` is not. A name with
    /// its extension, or a path, is found as it is.
    #[cfg(windows)]
    #[test]
    fn a_program_is_found_on_the_path() {
        let dir = tempfile::tempdir().unwrap();
        let copilot = dir.path().join("copilot.cmd");
        std::fs::write(&copilot, "@echo off\r\n").unwrap();
        let claude = dir.path().join("claude.exe");
        std::fs::write(&claude, "").unwrap();
        std::fs::write(dir.path().join("code"), "#!/bin/sh\n").unwrap();
        let search =
            std::env::join_paths([PathBuf::from(r"C:\nowhere"), dir.path().to_owned()]).unwrap();
        let found = |name: &str| find(&search, name).map(|p| p.to_string_lossy().to_lowercase());
        let lower = |p: PathBuf| Some(p.to_string_lossy().to_lowercase());
        assert_eq!(found("copilot"), lower(copilot.clone()));
        assert_eq!(found("claude"), lower(claude.clone()));
        assert_eq!(found("code"), None);
        assert_eq!(found("claude.exe"), lower(claude));
        assert_eq!(found("claude.cmd"), None);
        assert_eq!(found(&copilot.to_string_lossy()), lower(copilot));
        assert_eq!(found(r"C:\nowhere\copilot.cmd"), None);
        // A relative folder, or an empty entry, is not read from the
        // current one: the crate's.
        assert!(Path::new(r"src\lib.rs").is_file());
        assert_eq!(find(std::ffi::OsStr::new("src"), "lib.rs"), None);
        assert_eq!(find(std::ffi::OsStr::new(""), "Cargo.toml"), None);
    }

    /// A program missing at one call and installed since is found; one
    /// found and removed since is looked for again.
    #[cfg(windows)]
    #[test]
    fn a_program_is_found_once_installed_and_not_once_removed() {
        let dir = tempfile::tempdir().unwrap();
        let search = dir.path().as_os_str().to_owned();
        let program = |name: &str| {
            super::command(Some(&search), name)
                .get_program()
                .to_string_lossy()
                .to_lowercase()
        };
        assert_eq!(program("leon-test-tool"), "leon-test-tool");
        let tool = dir.path().join("leon-test-tool.exe");
        std::fs::write(&tool, "").unwrap();
        assert_eq!(
            program("leon-test-tool"),
            tool.to_string_lossy().to_lowercase()
        );
        std::fs::remove_file(&tool).unwrap();
        assert_eq!(program("leon-test-tool"), "leon-test-tool");
    }

    #[test]
    fn command_output_stops_at_a_deadline() {
        let mut command = child_command("child_sleep_for_timeout");
        let error = output_with_limits(&mut command, Duration::from_millis(20), 128).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
    }

    #[test]
    fn command_output_deadline_covers_pipes_after_child_exit() {
        let mut command = child_command("child_leaves_pipes_open");
        let started = std::time::Instant::now();
        let error = output_with_limits(&mut command, Duration::from_millis(40), 8192).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn command_output_bounds_chatty_commands() {
        let mut command = child_command("child_writes_too_much");
        let error = output_with_limits(&mut command, Duration::from_secs(2), 128).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
    }

    /// A host CLI stopped at a limit says which command; other failures
    /// are left to its adapter.
    #[test]
    fn a_host_cli_stopped_at_a_limit_says_which_command() {
        let mut clone = Command::new(Path::new("/bin").join("glab.exe"));
        clone.args(["repo", "clone", "acme/api", "/src/api"]);
        let said = |kind: std::io::ErrorKind, timeout| {
            let error = super::named(&clone, std::io::Error::from(kind), timeout);
            (error.kind(), error.to_string())
        };
        assert_eq!(
            said(std::io::ErrorKind::TimedOut, super::TRANSFER_TIMEOUT),
            (
                std::io::ErrorKind::TimedOut,
                "glab repo clone took more than 600 seconds and was stopped".to_owned()
            )
        );
        assert_eq!(
            said(std::io::ErrorKind::InvalidData, Duration::from_secs(30)).1,
            "the output of glab repo clone is too large to show"
        );
        assert_eq!(
            said(std::io::ErrorKind::NotFound, Duration::from_secs(30)).0,
            std::io::ErrorKind::NotFound
        );
    }

    #[test]
    fn command_output_reads_both_pipes() {
        let mut command = child_command("child_writes_both_streams");
        let output = output_with_limits(&mut command, Duration::from_secs(2), 8192).unwrap();
        assert!(output.status.success());
        assert!(output.stdout.windows(6).any(|bytes| bytes == b"stdout"));
        assert!(output.stderr.windows(6).any(|bytes| bytes == b"stderr"));
    }

    fn child_command(name: &str) -> Command {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command.args([
            "--exact",
            &format!("programs::tests::{name}"),
            "--ignored",
            "--nocapture",
            "--quiet",
        ]);
        command
    }

    #[test]
    #[ignore = "subprocess for command_output_stops_at_a_deadline"]
    fn child_sleep_for_timeout() {
        std::thread::sleep(Duration::from_secs(1));
    }

    #[test]
    #[ignore = "subprocess for command_output_deadline_covers_pipes_after_child_exit"]
    fn child_leaves_pipes_open() {
        let child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "programs::tests::child_sleep_for_timeout",
                "--ignored",
                "--nocapture",
                "--quiet",
            ])
            .spawn()
            .unwrap();
        // This subprocess deliberately outlives its parent to keep the pipes open.
        std::mem::forget(child);
    }

    #[test]
    #[ignore = "subprocess for command_output_bounds_chatty_commands"]
    fn child_writes_too_much() {
        use std::io::Write as _;
        std::io::stdout().write_all(&[b'x'; 4096]).unwrap();
    }

    #[test]
    #[ignore = "subprocess for command_output_reads_both_pipes"]
    fn child_writes_both_streams() {
        use std::io::Write as _;
        std::io::stdout().write_all(b"stdout").unwrap();
        std::io::stderr().write_all(b"stderr").unwrap();
    }
}
