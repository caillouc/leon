//! Starting another program the same way on every system: found on a
//! `PATH` as the system's shell finds it, and without a console window
//! popping up on Windows.
//!
//! Windows' process flags are Win32's (`WinBase.h`).

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;

/// `CREATE_NEW_PROCESS_GROUP`: Ctrl+C in Leon's console does not reach it.
#[cfg(windows)]
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
/// `CREATE_NO_WINDOW`: a console program gets a console without a window.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// `name` with `PATH` set to `search` when given, without a console window.
/// On Windows it is looked for here, on that `PATH` (or the inherited one),
/// with `PATHEXT`. Elsewhere the system looks for it at launch.
///
/// # Errors
/// On Windows a lookup miss must stop here. Starting a bare name would
/// search Leon's own `PATH` again, even with a different `PATH` for the child.
#[cfg_attr(
    not(windows),
    allow(
        clippy::unnecessary_wraps,
        reason = "only Windows resolves the program before launch"
    )
)]
pub fn command(search: Option<&OsString>, name: &str) -> std::io::Result<Command> {
    #[cfg(windows)]
    let program = resolve_kept(search, name).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("{name} was not found on PATH"),
        )
    })?;
    #[cfg(not(windows))]
    let program = name;
    let mut command = Command::new(program);
    if let Some(search) = search {
        command.env("PATH", search);
    }
    hide_console(&mut command);
    Ok(command)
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
    // A holder runs inside a project. Skip relative Windows PATH entries.
    std::env::split_paths(search)
        .filter(|dir| !cfg!(windows) || dir.is_absolute())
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

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{find, is_batch};

    #[test]
    fn the_child_inherits_the_supplied_search_path() {
        let dir = tempfile::tempdir().unwrap();
        let search = dir.path().as_os_str().to_owned();
        let exe = dir.path().join("tool.exe");
        std::fs::write(&exe, "").unwrap();
        let cmd = super::command(Some(&search), exe.to_str().unwrap()).unwrap();
        assert!(
            cmd.get_envs()
                .any(|(key, value)| key == "PATH" && value == Some(search.as_os_str()))
        );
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
                .map(|cmd| cmd.get_program().to_string_lossy().to_lowercase())
        };
        assert_eq!(
            program("leon-test-tool").unwrap_err().kind(),
            std::io::ErrorKind::NotFound
        );
        let tool = dir.path().join("leon-test-tool.exe");
        std::fs::write(&tool, "").unwrap();
        assert_eq!(
            program("leon-test-tool").unwrap(),
            tool.to_string_lossy().to_lowercase()
        );
        std::fs::remove_file(&tool).unwrap();
        assert_eq!(
            program("leon-test-tool").unwrap_err().kind(),
            std::io::ErrorKind::NotFound
        );
    }
}
