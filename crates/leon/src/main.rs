//! Leon's entry point: builds the adapters, starts the core on tokio (P8) and
//! hands the UI a handle on it. No logic lives here.

// A release opens no console window next to Leon's on Windows (as Zed);
// a debug build keeps it, for the logs.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod about;
mod editors;
mod logs;
mod update;

use std::ffi::OsString;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use anyhow::Context as _;
use leon_domain::Settings;

fn main() -> anyhow::Result<()> {
    let started = Instant::now();
    let helper = std::env::args().nth(1);
    let log = logs::start(!matches!(helper.as_deref(), Some("mcp" | "hold" | "stats")));
    match helper.as_deref() {
        // A coding CLI inside Leon starts `leon mcp` as its MCP server (P10).
        Some("mcp") => leon_app_tools::bridge().context("running the MCP bridge for Leon's tools"),
        // Leon runs each CLI under `leon hold <dir> -- <cli> <args…>`, which
        // outlives Leon (I24).
        Some("hold") => hold(),
        // The user compares flows in a terminal (USE-2).
        Some("stats") => stats(),
        _ => {
            let logged = log.is_some();
            app(started, log).inspect_err(|error| {
                // In the file too: a Windows release has no console.
                if logged {
                    tracing::error!("{error:#}");
                }
            })
        }
    }
}

/// Leon itself, logging to `log` when it is a file.
fn app(started: Instant, log: Option<std::path::PathBuf>) -> anyhow::Result<()> {
    let (settings, config, config_warnings) = load_settings();
    // Leon's shared MCP list (I14) sits next to the config file.
    let shared_tools = config
        .as_ref()
        .and_then(|c| c.parent())
        .map(|dir| dir.join("mcp.json"));
    let data = data_dir()?;
    let _instance_lock = instance_lock(&data)?;
    let store = open_store(&data)?;
    let socket = data.join("tools.sock");
    let exe = std::env::current_exe().context("finding Leon's own program")?;
    let user_config = leon_config::UserConfig::new(config.clone());
    let about = about::about(about::Facts {
        config,
        config_warnings,
        data: data.clone(),
        exe: exe.clone(),
        log,
        login_path,
    });
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("leon-core")
        .build()
        .context("starting the core runtime")?;
    let home = dirs::home_dir().context("no home folder for this user")?;
    let sources = settings
        .sources
        .iter()
        .map(|folder| leon_config::expand_home(folder, &home))
        .collect();
    let ports = leon_core::Ports {
        storage: Arc::new(store),
        backends: Arc::new(
            leon_backends::Clis::new(login_path)
                .with_skills_folder(data.join("skills"))
                .with_holders(exe.clone(), data.join("runs"))
                .with_home(home.clone())
                .with_images(data.join("images")),
        ),
        catalog: Arc::new(leon_catalog::AgentFiles::new(home, sources)),
        git: Arc::new(leon_git::GitCli::new(login_path)),
        github: Arc::new(leon_github::GhCli::new(login_path)),
        gitlab: Arc::new(leon_gitlab::GlabCli::new(login_path)),
        app_tools: Some(Arc::new(leon_app_tools::LocalTools::new(
            exe.clone(),
            socket.clone(),
        ))),
        shared_tools: Arc::new(leon_catalog::SharedFile::new(
            shared_tools.unwrap_or_else(|| data.join("mcp.json")),
        )),
        config: Arc::new(user_config),
        clock: now_ms,
        about,
        updater: Arc::new(update::SelfUpdate::new(&exe, &data)),
        workspace_files: Arc::new(leon_config::WorkspaceToml),
        editors: Arc::new(editors::LocalEditors::new(login_path)),
    };
    let core = leon_core::start(runtime.handle(), ports, settings);
    match leon_app_tools::serve(runtime.handle(), &socket, core.app_tools()) {
        Ok(()) => {}
        Err(error @ leon_app_tools::Error::InUse { .. }) => {
            return Err(error).context("starting Leon");
        }
        Err(error) => tracing::error!(%error, "agents cannot start other agents"),
    }
    // Only now: the doctor checks Leon's tools listen.
    core.send(leon_core::Intent::RunDoctor);
    leon_ui::run(core, started);
    Ok(())
}

/// `leon stats`: the stats of every flow of the project whose folder holds
/// the current one, as "Copy stats" copies them (USE-2). Reads the store
/// beside a running Leon: SQLite's WAL lets readers in while it writes.
fn stats() -> anyhow::Result<()> {
    use leon_core::ports::Storage as _;
    use std::io::Write as _;
    let store = open_store(&data_dir()?)?;
    // The same folder however it is written (a link, a drive letter's case).
    let canonical =
        |path: &std::path::Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let here = std::env::current_dir().context("reading the current folder")?;
    let projects: Vec<_> = store
        .list_projects()?
        .into_iter()
        .map(|p| leon_domain::Project {
            path: canonical(&p.path),
            ..p
        })
        .collect();
    let project =
        leon_domain::Project::holding(&projects, &canonical(&here)).with_context(|| {
            format!(
                "no project of Leon's holds {}: run `leon stats` in a project's folder",
                here.display()
            )
        })?;
    let git = leon_git::GitCli::new(login_path);
    let text = leon_core::project_stats(&store, &leon_config::WorkspaceToml, &git, project.id)
        .with_context(|| format!("reading the stats of {}", project.name))?;
    std::io::stdout()
        .write_all(text.as_bytes())
        .context("printing the stats")
}

/// `leon hold <dir> -- <cli> <args…>`: runs the CLI as its holder until it
/// ends (I24).
fn hold() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(2).collect();
    let (Some(dir), Some("--")) = (args.first(), args.get(1).map(String::as_str)) else {
        anyhow::bail!("usage: leon hold <dir> -- <cli> <args…>");
    };
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("starting the holder's runtime")?
        .block_on(leon_backends::hold(std::path::Path::new(dir), &args[2..]))
        .context("holding a CLI")
}

/// The user's shell `PATH`, read once on first use. An app started from
/// the Finder inherits a minimal `PATH` that misses where `git`, `gh` and
/// the coding CLIs usually live. Read from an interactive login shell:
/// many setups add to `PATH` only in `~/.zshrc` or `~/.bashrc` (Claude
/// Code's installer adds `~/.local/bin` there; seen on 2026-11-18); a plain
/// login shell is the fallback.
fn login_path() -> Option<&'static OsString> {
    static PATH: OnceLock<Option<OsString>> = OnceLock::new();
    PATH.get_or_init(|| {
        // Windows gives an app the user's whole `PATH`; a Unix-like shell
        // there (Git Bash) would give its own, in another form.
        if cfg!(windows) {
            return None;
        }
        let shell = std::env::var_os("SHELL")?;
        let path = shell_path(&shell, "-ilc").or_else(|| shell_path(&shell, "-lc"))?;
        Some(OsString::from(path))
    })
    .as_ref()
}

/// Marks the `PATH` in a shell's output, which may also hold what its
/// startup files print.
const MARK: &str = "__LEON_PATH__";

/// `PATH` as `shell` with `flags` sees it, or `None` when it fails or takes
/// more than a few seconds (a startup file waiting for input).
fn shell_path(shell: &std::ffi::OsStr, flags: &str) -> Option<String> {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    let mut child = Command::new(shell)
        .args([flags, &format!("printf '{MARK}%s{MARK}' \"$PATH\"")])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + Duration::from_secs(5);
    while child.try_wait().ok()?.is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let out = child.wait_with_output().ok()?;
    marked_path(&String::from_utf8_lossy(&out.stdout))
}

/// The `PATH` between the marks, when not empty.
fn marked_path(out: &str) -> Option<String> {
    let (_, rest) = out.split_once(MARK)?;
    let (path, _) = rest.split_once(MARK)?;
    (!path.trim().is_empty()).then(|| path.trim().to_owned())
}

fn now_ms() -> i64 {
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
}

/// User settings (P9), the config file's path and its problems. Problems are
/// logged too; the app always starts.
fn load_settings() -> (Settings, Option<std::path::PathBuf>, Vec<String>) {
    let Some(path) = leon_config::user_config_path() else {
        tracing::warn!("no home directory: using default settings");
        return (Settings::default(), None, Vec::new());
    };
    let loaded = leon_config::load(&path);
    for warning in &loaded.warnings {
        tracing::warn!(file = %path.display(), "config: {warning}");
    }
    let warnings = loaded.warnings.iter().map(ToString::to_string).collect();
    (loaded.settings, Some(path), warnings)
}

/// App data lives in the platform data folder (P9): `~/Library/Application
/// Support/leon` on macOS, `$XDG_DATA_HOME/leon` on Linux, `%APPDATA%\leon`
/// on Windows. On Unix only its user may enter it: it holds the sockets.
fn data_dir() -> anyhow::Result<std::path::PathBuf> {
    let dir = dirs::data_dir()
        .context("no data folder for this user")?
        .join("leon");
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    #[cfg(unix)]
    std::fs::set_permissions(&dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))
        .with_context(|| format!("keeping {} to this user", dir.display()))?;
    Ok(dir)
}

/// Keeps a second instance from recovering the same store and tools. The
/// file remains after a clean exit; its OS lock does not.
fn instance_lock(data: &std::path::Path) -> anyhow::Result<std::fs::File> {
    let path = data.join("instance.lock");
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&path)
        .with_context(|| format!("opening {}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(std::fs::TryLockError::WouldBlock) => {
            anyhow::bail!("another Leon instance is already running")
        }
        Err(std::fs::TryLockError::Error(error)) => {
            Err(error).with_context(|| format!("locking {}", path.display()))
        }
    }
}

fn open_store(dir: &std::path::Path) -> anyhow::Result<leon_store::Store> {
    let path = dir.join("state.db");
    leon_store::Store::open(&path).with_context(|| format!("opening {}", path.display()))
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use std::ffi::OsStr;

    use super::{marked_path, now_ms, open_store};
    use leon_core::ports::Storage;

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

    #[test]
    fn a_store_is_created_under_the_data_directory() {
        let dir = tempfile::tempdir().unwrap();
        let store = open_store(dir.path()).unwrap();
        assert!(dir.path().join("state.db").exists());
        assert_eq!(store.list_projects().unwrap().len(), 0);
    }

    #[test]
    fn timestamps_use_milliseconds_since_the_unix_epoch() {
        let now = now_ms();
        let seconds = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        assert!(now.unsigned_abs().div_euclid(1_000).abs_diff(seconds) <= 1);
    }

    #[test]
    fn the_instance_lock_is_exclusive_but_reopens_after_exit() {
        let dir = tempfile::tempdir().unwrap();
        let first = super::instance_lock(dir.path()).unwrap();
        assert!(dir.path().join("instance.lock").is_file());
        assert!(super::instance_lock(dir.path()).is_err());
        drop(first);
        assert!(super::instance_lock(dir.path()).is_ok());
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
