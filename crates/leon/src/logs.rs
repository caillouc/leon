//! Leon's log (SETTINGS-6): warnings and errors to stderr always; with the
//! debug mode on, Leon's own debug lines (how long its work takes) also go
//! to `logs/leon.log` in its data folder, switched as the setting changes.
//! A Windows release has no console to show stderr: its warnings, errors
//! and panics go to that file too, debug mode or not.
//! Over `KEEP` bytes at the first line of a run, the file moves to
//! `leon.log.1` and a new one starts: two files at most.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use tracing::Level;
use tracing_subscriber::filter::{FilterExt, Targets};
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::prelude::*;
use tracing_subscriber::{EnvFilter, Registry, reload};

/// Past this size a run starts a new file.
const KEEP: u64 = 10 * 1024 * 1024;

/// Whether Leon has a console for stderr: not a Windows release, a GUI
/// program (`windows_subsystem` in `main.rs`).
pub(crate) const CONSOLE: bool = !cfg!(all(windows, not(debug_assertions)));

/// Switches the debug log on or off.
pub(crate) type Switch = reload::Handle<Targets, Registry>;

/// What the debug log lets through: Leon's crates at debug when on;
/// nothing when off.
fn targets(on: bool) -> Targets {
    if on {
        Targets::new().with_target("leon", Level::DEBUG)
    } else {
        Targets::new()
    }
}

/// Logs to stderr, and to `file` while the debug mode is on; off at
/// first. `None`: no data folder, stderr only.
pub(crate) fn init(file: Option<PathBuf>) -> Option<Switch> {
    let Some(path) = file else {
        tracing_subscriber::registry().with(stderr()).init();
        return None;
    };
    let (filter, switch) = reload::Layer::new(targets(false));
    let file = LogFile::new(path);
    if CONSOLE {
        tracing_subscriber::registry()
            .with(to_file(file).with_filter(filter))
            .with(stderr())
            .init();
    } else {
        without_console(file, filter, shown()).init();
        // A crash with no console: its message in the file too.
        let report = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panic| {
            tracing::error!("{panic}");
            report(panic);
        }));
    }
    Some(switch)
}

/// Writes to `file`, without colours.
fn to_file<S>(file: LogFile) -> impl tracing_subscriber::Layer<S>
where
    S: tracing::Subscriber + for<'a> tracing_subscriber::registry::LookupSpan<'a>,
{
    tracing_subscriber::fmt::layer()
        .with_ansi(false)
        .with_writer(file)
}

/// One layer to `file`: what `shown` lets through, and the debug log while
/// it is on; each line once.
fn without_console(
    file: LogFile,
    debug: reload::Layer<Targets, Registry>,
    shown: EnvFilter,
) -> impl tracing::Subscriber + Send + Sync + 'static {
    tracing_subscriber::registry().with(to_file(file).with_filter(debug.or(shown)))
}

/// Info and up, or as `RUST_LOG` says.
fn shown() -> EnvFilter {
    EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"))
}

/// What [`shown`] lets through, to stderr.
fn stderr<S>() -> impl tracing_subscriber::Layer<S>
where
    S: tracing::Subscriber + for<'a> tracing_subscriber::registry::LookupSpan<'a>,
{
    tracing_subscriber::fmt::layer()
        .with_writer(std::io::stderr)
        .with_filter(shown())
}

/// Turns the debug log on or off.
pub(crate) fn set(switch: &Switch, on: bool) {
    if let Err(error) = switch.reload(targets(on)) {
        tracing::warn!(%error, "could not switch the debug log");
    }
}

/// Switches the debug log as the setting is, now and each time it changes.
pub(crate) fn follow(
    runtime: &tokio::runtime::Handle,
    core: &leon_core::CoreHandle,
    switch: Switch,
) {
    let mut snapshots = core.subscribe();
    runtime.spawn(async move {
        let mut on = None;
        loop {
            let debug = snapshots.borrow_and_update().settings.debug;
            if on != Some(debug) {
                set(&switch, debug);
                tracing::debug!("debug log on");
                on = Some(debug);
            }
            if snapshots.changed().await.is_err() {
                return;
            }
        }
    });
}

/// The log file, opened at its first line.
#[derive(Clone)]
struct LogFile {
    path: PathBuf,
    file: Arc<Mutex<Option<File>>>,
}

impl LogFile {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            file: Arc::new(Mutex::new(None)),
        }
    }

    /// Opens the file to append, moving a full one aside first.
    fn open(&self) -> std::io::Result<File> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        if std::fs::metadata(&self.path).is_ok_and(|m| m.len() > KEEP) {
            std::fs::rename(&self.path, self.path.with_extension("log.1"))?;
        }
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
    }
}

/// One line's writer.
struct Line(LogFile);

impl Write for Line {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let Ok(mut file) = self.0.file.lock() else {
            return Ok(bytes.len());
        };
        if file.is_none() {
            *file = Some(self.0.open()?);
        }
        match file.as_mut() {
            Some(file) => file.write(bytes),
            None => Ok(bytes.len()),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for LogFile {
    type Writer = Line;

    fn make_writer(&'a self) -> Self::Writer {
        Line(self.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::{KEEP, LogFile, targets, without_console};
    use std::io::Write;
    use tracing_subscriber::EnvFilter;
    use tracing_subscriber::fmt::MakeWriter;
    use tracing_subscriber::reload;

    /// With no console, warnings reach the file with the debug mode off;
    /// debug lines only once it is on, and no line twice.
    #[test]
    fn without_a_console_the_file_holds_what_stderr_would() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("leon.log");
        let (filter, switch) = reload::Layer::new(targets(false));
        let log = without_console(LogFile::new(path.clone()), filter, EnvFilter::new("info"));
        tracing::subscriber::with_default(log, || {
            tracing::warn!(target: "leon", "first warning");
            tracing::debug!(target: "leon", "hidden");
            switch.reload(targets(true)).unwrap();
            tracing::debug!(target: "leon", "timing");
            tracing::warn!(target: "leon", "second warning");
        });
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3, "{text}");
        assert!(lines[0].ends_with("first warning"), "{text}");
        assert!(lines[1].ends_with("timing"), "{text}");
        assert!(lines[2].ends_with("second warning"), "{text}");
    }

    /// A line goes to the file; a full file moves aside at the next run's
    /// first line.
    #[test]
    fn the_log_file_keeps_two_files_at_most() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("logs").join("leon.log");
        LogFile::new(path.clone())
            .make_writer()
            .write_all(b"one\n")
            .unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one\n");
        std::fs::write(&path, vec![b'x'; usize::try_from(KEEP + 1).unwrap()]).unwrap();
        LogFile::new(path.clone())
            .make_writer()
            .write_all(b"two\n")
            .unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "two\n");
        assert!(path.with_extension("log.1").exists());
    }
}
