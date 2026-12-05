//! Where Leon's log goes. A Windows release is a GUI program with no
//! console: the app writes to `%LOCALAPPDATA%\leon\logs\leon.log`, where
//! Windows apps keep theirs, and moves the previous run's to `leon.log.old`
//! at start (as Zed), so it never grows past two runs. Everywhere else, and
//! for `leon hold`, `leon mcp` and `leon stats`, stderr as before: those
//! helpers never write to the app's file, so they cannot rotate it nor mix
//! their lines in (a holder's stderr goes nowhere; a bridge's to its CLI's
//! MCP log).

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::MakeWriter;

/// Starts logging; the app (`app`, not one of its helpers) logs to its
/// file on a Windows release, whose path is returned. Nothing is logged
/// above `info` unless `RUST_LOG` says so.
pub(crate) fn start(app: bool) -> Option<PathBuf> {
    let file = (app && cfg!(windows) && !cfg!(debug_assertions))
        .then(dirs::data_local_dir)
        .flatten()
        .map(|local| local.join("leon").join("logs").join("leon.log"));
    match file.as_deref().map(|path| (path, open(path))) {
        Some((path, Ok(log))) => {
            subscriber(Mutex::new(log), true);
            // A crash with no console: its message in the file too.
            let report = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |panic| {
                tracing::error!("{panic}");
                report(panic);
            }));
            Some(path.to_owned())
        }
        Some((path, Err(error))) => {
            subscriber(std::io::stderr, false);
            tracing::warn!(%error, file = %path.display(), "no log file: logging to stderr");
            None
        }
        None => {
            subscriber(std::io::stderr, false);
            None
        }
    }
}

/// Logs to `writer`; without colours to a `file`, else as the terminal
/// allows (`NO_COLOR` is honoured).
fn subscriber<W>(writer: W, file: bool)
where
    W: for<'w> MakeWriter<'w> + Send + Sync + 'static,
{
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let builder = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(writer);
    if file {
        builder.with_ansi(false).init();
    } else {
        builder.init();
    }
}

/// `path` for this run, the previous run's moved to `<path>.old` first. If
/// it cannot be moved, this run's lines follow the previous ones: so when
/// a second Leon starts while one runs (it stops at once, saying why), its
/// lines go after the running one's, whose file Windows does not let it
/// move (`FILE_SHARE_READ | FILE_SHARE_WRITE`, no `FILE_SHARE_DELETE`:
/// `WinNT.h`).
fn open(path: &Path) -> std::io::Result<std::fs::File> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut old = path.as_os_str().to_owned();
    old.push(".old");
    // None yet, or in use: this run's lines follow (logging is not set up
    // yet to say so).
    let _ = std::fs::rename(path, &old);
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 0x1 | 0x2);
    options.open(path)
}

#[cfg(test)]
mod tests {
    use super::open;

    /// Each start keeps one previous run, never more.
    #[test]
    fn each_run_keeps_the_previous_one() {
        use std::io::Write as _;
        let local = tempfile::tempdir().unwrap();
        let path = local.path().join("leon").join("logs").join("leon.log");
        let old = path.with_extension("log.old");
        for run in ["first", "second", "third"] {
            writeln!(open(&path).unwrap(), "{run}").unwrap();
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "third\n");
        assert_eq!(std::fs::read_to_string(&old).unwrap(), "second\n");
        assert_eq!(
            std::fs::read_dir(path.parent().unwrap()).unwrap().count(),
            2
        );
    }

    /// A Leon started while one runs leaves its log in place and writes
    /// after it.
    #[cfg(windows)]
    #[test]
    fn a_running_leons_log_stays() {
        use std::io::Write as _;
        let local = tempfile::tempdir().unwrap();
        let path = local.path().join("leon.log");
        let mut running = open(&path).unwrap();
        writeln!(running, "running").unwrap();
        writeln!(open(&path).unwrap(), "second").unwrap();
        writeln!(running, "still").unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "running\nsecond\nstill\n"
        );
        assert!(!path.with_extension("log.old").exists());
    }
}
