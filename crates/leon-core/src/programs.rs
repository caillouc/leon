//! Starting another program the same way on every system: found on a
//! `PATH` as the system's shell finds it, and without a console window
//! popping up on Windows.
//!
//! Windows' process flags are Win32's (`WinBase.h`).

use std::ffi::{OsStr, OsString};
use std::io::{BufRead as _, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

/// `CREATE_NEW_PROCESS_GROUP`: Ctrl+C in Leon's console does not reach it.
#[cfg(windows)]
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
/// `CREATE_NO_WINDOW`: a console program gets a console without a window.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// `name` with `PATH` set to `search` when given, without a console window.
/// On Windows it is looked for here, on that `PATH` (or the inherited one),
/// with `PATHEXT`; a program not found keeps its name, and starting it
/// fails as "not found". Elsewhere the system looks for it when it starts,
/// as a terminal does.
pub fn command(search: Option<&OsString>, name: &str) -> Command {
    #[cfg(windows)]
    let found = resolve(search, name);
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

/// Where `name` is on `search` (or the inherited `PATH`): the editors and
/// the Doctor ask, and on Windows [`command`] starts it.
pub fn resolve(search: Option<&OsString>, name: &str) -> Option<PathBuf> {
    let path = search.cloned().or_else(|| std::env::var_os("PATH"))?;
    find(&path, name)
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
    std::env::split_paths(search).find_map(|dir| {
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
/// terminal; on Windows also without a console window.
pub fn detach(command: &mut Command) {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(command, 0);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(
        command,
        CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW,
    );
}

/// The command that ends process `pid` with every process it started:
/// Windows' own `taskkill`, never one found on `PATH`. An npm CLI is a
/// `.cmd` whose `cmd.exe` runs `node`, which would outlive `cmd.exe`.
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

/// Ends `child` and waits for it; on Windows with what it started
/// ([`taskkill_tree`]). Blocks briefly.
pub fn end(child: &mut Child) {
    #[cfg(windows)]
    if let Err(error) = taskkill_tree(child.id()).status() {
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
    let (tx, rx) = channel();
    for output in outputs {
        let tx = tx.clone();
        std::thread::spawn(move || {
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
) -> std::io::Result<Result<(), String>> {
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
) -> std::io::Result<Ended> {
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

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use super::{Ended, find, is_batch, run_login, watch};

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
    }
}
