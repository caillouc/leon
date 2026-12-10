//! The `PATH` Leon gives every program it starts (I11), read again after a
//! coding CLI's install or update (I54).

use std::ffi::{OsStr, OsString};
use std::process::{Command, Stdio};
use std::sync::{Arc, LazyLock, PoisonError, RwLock};
use std::time::Duration;

use leon_core::programs::{POWERSHELL_UTF8, login_shell, output_in_group};

/// The user's shell `PATH`, read on first use and again after a coding
/// CLI's install or update. An app started from the Finder inherits a
/// minimal `PATH` that misses where `git`, `gh` and the coding CLIs usually
/// live. Read from an interactive login shell: many setups add to `PATH`
/// only in `~/.zshrc` or `~/.bashrc` (Claude Code's installer adds
/// `~/.local/bin` there; seen on 2026-11-18); a plain login shell is the
/// fallback. `None` on Windows until an install or update: the inherited
/// one.
static LOGIN_PATH: LazyLock<RwLock<Option<Arc<OsString>>>> =
    LazyLock::new(|| RwLock::new(read_login_path()));

pub(crate) fn login_path() -> Option<Arc<OsString>> {
    LOGIN_PATH
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// Reads `PATH` again: an installer may have added a folder. From the login
/// shell on macOS and Linux; on Windows, what Leon started with, then the
/// folders of the machine's and the user's `Path` (I54) it lacks, which an
/// app keeps as it started with. A failed read keeps the `PATH` Leon has.
pub(crate) fn reread_path() {
    let path = if cfg!(windows) {
        read_windows_path()
    } else {
        read_login_path()
    };
    if let Some(path) = path {
        *LOGIN_PATH.write().unwrap_or_else(PoisonError::into_inner) = Some(path);
    } else {
        tracing::warn!("could not read PATH again; keeping the one Leon has");
    }
}

fn read_login_path() -> Option<Arc<OsString>> {
    let shell = login_shell()?;
    let path = shell_path(&shell, "-ilc").or_else(|| shell_path(&shell, "-lc"))?;
    Some(Arc::new(OsString::from(path)))
}

/// The `PATH` Leon started with, then the folders it lacks of Windows'
/// `Path` as a new terminal gets it, the machine's then the user's.
fn read_windows_path() -> Option<Arc<OsString>> {
    let script = windows_script();
    let out = printed(
        OsStr::new("powershell"),
        &["-NoProfile", "-Command", &script],
    )?;
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let path = joined_path(&out, &inherited.to_string_lossy())?;
    Some(Arc::new(OsString::from(path)))
}

/// The PowerShell script that prints the machine's then the user's `Path`,
/// each between marks, in UTF-8 (a real run, 2026-12-06).
fn windows_script() -> String {
    let part = |target: &str| format!("[Environment]::GetEnvironmentVariable('Path','{target}')");
    format!(
        "{POWERSHELL_UTF8}'{MARK}' + {} + '{MARK}' + {} + '{MARK}'",
        part("Machine"),
        part("User")
    )
}

/// Marks the `PATH` in a shell's output, which may also hold what its
/// startup files print.
const MARK: &str = "__LEON_PATH__";

/// `PATH` as `shell` with `flags` sees it.
fn shell_path(shell: &OsStr, flags: &str) -> Option<String> {
    let out = printed(
        shell,
        &[flags, &format!("printf '{MARK}%s{MARK}' \"$PATH\"")],
    )?;
    marked_path(&out)
}

/// What `program` prints on stdout, or `None` when it cannot start or takes
/// more than a few seconds (a startup file waiting for input).
fn printed(program: &OsStr, args: &[&str]) -> Option<String> {
    let mut command = Command::new(program);
    command.args(args).stdin(Stdio::null());
    match output_in_group(&mut command, Duration::from_secs(5)) {
        Ok(out) => Some(String::from_utf8_lossy(&out.stdout).into_owned()),
        Err(error) => {
            tracing::debug!(%error, program = %program.to_string_lossy(), "reading PATH");
            None
        }
    }
}

/// The `PATH` between the marks, when not empty.
fn marked_path(out: &str) -> Option<String> {
    let (_, rest) = out.split_once(MARK)?;
    let (path, _) = rest.split_once(MARK)?;
    (!path.trim().is_empty()).then(|| path.trim().to_owned())
}

/// The folders of `inherited`, `;` between them, then each folder of the
/// marked `Path`s it lacks, in order: the launch environment's own folders
/// (a developer shell's, a virtual environment's) keep their place ahead
/// of the system's, and a folder an installer added is found. Duplicates,
/// whatever their case, empty entries and a missing value are left out.
/// `None` when the marks hold none.
fn joined_path(out: &str, inherited: &str) -> Option<String> {
    fn folders(path: &str) -> impl Iterator<Item = &str> {
        path.split(';').map(str::trim).filter(|f| !f.is_empty())
    }
    let (_, rest) = out.split_once(MARK)?;
    let (paths, _) = rest.rsplit_once(MARK)?;
    let read: Vec<&str> = paths.split(MARK).flat_map(folders).collect();
    if read.is_empty() {
        return None;
    }
    let mut joined: Vec<&str> = Vec::new();
    for folder in folders(inherited).chain(read) {
        if !joined.iter().any(|f| f.eq_ignore_ascii_case(folder)) {
            joined.push(folder);
        }
    }
    Some(joined.join(";"))
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use std::ffi::OsStr;

    use super::{joined_path, marked_path, windows_script};

    #[test]
    fn the_path_is_read_between_marks_whatever_the_shell_prints() {
        let cases = [
            ("__LEON_PATH__/a:/b__LEON_PATH__", Some("/a:/b")),
            (
                "Welcome!\n__LEON_PATH__/a:/b__LEON_PATH__\nbye",
                Some("/a:/b"),
            ),
            ("__LEON_PATH____LEON_PATH__", None),
            ("/a:/b", None),
        ];
        for (out, expected) in cases {
            assert_eq!(marked_path(out).as_deref(), expected, "{out:?}");
        }
    }

    /// The script PowerShell runs: UTF-8 output first, so a folder such as
    /// `C:\Users\Rémi` is not mangled, then the machine's and the user's
    /// `Path` between marks (I54).
    #[test]
    fn the_windows_path_script_prints_utf8_between_marks() {
        assert_eq!(
            windows_script(),
            "[Console]::OutputEncoding=[Text.Encoding]::UTF8; '__LEON_PATH__' + \
             [Environment]::GetEnvironmentVariable('Path','Machine') + '__LEON_PATH__' + \
             [Environment]::GetEnvironmentVariable('Path','User') + '__LEON_PATH__'"
        );
    }

    /// Windows' `Path`: the inherited `PATH`'s folders, then those of the
    /// machine's and the user's, as PowerShell prints them between marks,
    /// that it lacks, whatever their case; empty entries and a missing
    /// value are left out (I54).
    #[test]
    fn the_windows_path_is_the_inherited_then_the_machine_s_and_the_user_s() {
        let cases = [
            (
                "__LEON_PATH__C:\\Windows;C:\\Git\\cmd__LEON_PATH__C:\\Users\\Rémi\\.local\\bin__LEON_PATH__\r\n",
                "",
                Some("C:\\Windows;C:\\Git\\cmd;C:\\Users\\Rémi\\.local\\bin"),
            ),
            (
                "__LEON_PATH__C:\\Windows;;C:\\Git\\cmd;__LEON_PATH__;C:\\u\\bin; __LEON_PATH__",
                "",
                Some("C:\\Windows;C:\\Git\\cmd;C:\\u\\bin"),
            ),
            (
                "__LEON_PATH__C:\\Windows;C:\\u\\.local\\bin__LEON_PATH____LEON_PATH__",
                "C:\\VS\\bin;c:\\windows;;C:\\venv\\Scripts",
                Some("C:\\VS\\bin;c:\\windows;C:\\venv\\Scripts;C:\\u\\.local\\bin"),
            ),
            (
                "__LEON_PATH____LEON_PATH__C:\\u\\bin__LEON_PATH__",
                "",
                Some("C:\\u\\bin"),
            ),
            (
                "__LEON_PATH__C:\\Windows__LEON_PATH____LEON_PATH__",
                "",
                Some("C:\\Windows"),
            ),
            (
                "__LEON_PATH____LEON_PATH____LEON_PATH__",
                "C:\\Windows",
                None,
            ),
            ("__LEON_PATH__C:\\Windows", "", None),
            ("", "C:\\Windows", None),
        ];
        for (out, inherited, expected) in cases {
            assert_eq!(joined_path(out, inherited).as_deref(), expected, "{out:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn login_shell_path_is_taken_from_between_the_marks() {
        let path = super::shell_path(OsStr::new("/bin/sh"), "-c");
        assert!(path.is_some_and(|path| path.contains("/")));
        assert_eq!(super::shell_path(OsStr::new("/no/such/shell"), "-c"), None);
    }

    #[cfg(windows)]
    #[test]
    fn windows_uses_its_own_path_for_doctor() {
        assert!(super::login_path().is_none());
    }
}
