//! The coding CLIs installed and updated by Leon (DOCTOR-4, I54).

use std::sync::atomic::{AtomicUsize, Ordering};

use leon_domain::{CliAction, DoctorCheck, Health};

use super::*;

/// How many times the login shell's `PATH` was read again.
static PATH_READS: AtomicUsize = AtomicUsize::new(0);

/// The fake `Ports::reread_path`.
pub(super) fn reread_path() {
    PATH_READS.fetch_add(1, Ordering::SeqCst);
}

/// A core whose Codex is `codex` (`None`: not installed), Doctor run.
fn core_with(codex: Option<&str>) -> (CoreHandle, Arc<FakeBackends>, Arc<tools::FakeConfig>) {
    let backends = Arc::new(FakeBackends::default());
    *backends.codex_version.lock().unwrap() = codex.map(str::to_owned);
    let (core, config) = core_of(Arc::clone(&backends));
    (core, backends, config)
}

/// A core on `backends`, Doctor run.
fn core_of(backends: Arc<FakeBackends>) -> (CoreHandle, Arc<tools::FakeConfig>) {
    let config = Arc::new(tools::FakeConfig::default());
    let core = start(
        &tokio::runtime::Handle::current(),
        Ports {
            config: Arc::clone(&config) as Arc<dyn crate::ports::ConfigFile>,
            ..ports(Arc::new(FakeStorage::default()), backends)
        },
        Settings::default(),
    );
    core.send(Intent::RunDoctor);
    (core, config)
}

/// Codex's install or update row in Doctor.
fn codex_row(s: &Snapshot) -> Option<DoctorCheck> {
    let (_, sections) = s.doctor.as_ref()?;
    let codex = sections.iter().find(|s| s.title == "Codex")?;
    codex
        .checks
        .iter()
        .find(|c| c.name == "Install" || c.name == "Updates")
        .cloned()
}

fn offers(s: &Snapshot, action: CliAction) -> bool {
    codex_row(s).is_some_and(|c| c.action == Some((BackendKind::Codex, action)))
}

/// The pickers offer the model Codex 0.174.0 brings.
fn new_model(s: &Snapshot) -> bool {
    s.options
        .get(&BackendKind::Codex)
        .is_some_and(|o| o.models.iter().any(|m| m.id == "gpt-6.2-sol"))
}

/// "Install with Leon" runs the installer, then Leon manages the CLI, reads
/// `PATH` again and asks the CLI's models: the new ones show at once.
#[tokio::test(flavor = "multi_thread")]
async fn an_install_is_managed_and_reads_path_and_models_again() {
    let (core, _backends, config) = core_with(None);
    let s = until(&core, "Install offered", |s| offers(s, CliAction::Install)).await;
    assert!(!new_model(&s));
    let reads = PATH_READS.load(Ordering::SeqCst);

    core.send(Intent::CliAction(BackendKind::Codex, CliAction::Install));
    let s = until(&core, "Codex installed", |s| {
        new_model(s) && codex_row(s).is_some_and(|c| c.health == Health::Ok)
    })
    .await;
    assert!(PATH_READS.load(Ordering::SeqCst) > reads);
    assert_eq!(s.settings.managed_clis, [BackendKind::Codex]);
    assert_eq!(
        config
            .saved
            .lock()
            .unwrap()
            .as_ref()
            .map(|s| s.managed_clis.clone()),
        Some(vec![BackendKind::Codex])
    );
    let row = codex_row(&s).unwrap();
    assert_eq!(row.detail, "up to date, Leon updates it");
    assert_eq!(row.action, None);
    assert!(!row.running);
    assert_eq!(row.fix.as_deref(), Some("The installer said"));
    assert_eq!(row.output.as_deref(), Some("Installed 0.174.0"));
}

/// A CLI the user installed only gets the notice until they let Leon
/// update it; nothing runs then, and "Update" runs only on their word.
#[tokio::test(flavor = "multi_thread")]
async fn only_a_managed_cli_is_updated_on_the_user_s_word() {
    let (core, backends, _config) = core_with(Some("0.160.0"));
    let s = until(&core, "the notice", |s| offers(s, CliAction::Manage)).await;
    assert_eq!(codex_row(&s).unwrap().health, Health::Warning);

    // Not managed: asking to update does nothing.
    core.send(Intent::CliAction(BackendKind::Codex, CliAction::Update));
    core.send(Intent::CliAction(BackendKind::Codex, CliAction::Manage));
    let s = until(&core, "Update offered", |s| offers(s, CliAction::Update)).await;
    assert_eq!(s.settings.managed_clis, [BackendKind::Codex]);
    assert_eq!(
        backends.codex_version.lock().unwrap().as_deref(),
        Some("0.160.0")
    );

    core.send(Intent::CliAction(BackendKind::Codex, CliAction::Update));
    let s = until(&core, "Codex updated", |s| {
        new_model(s) && codex_row(s).is_some_and(|c| c.health == Health::Ok)
    })
    .await;
    let row = codex_row(&s).unwrap();
    assert_eq!(row.fix.as_deref(), Some("The update said"));
    assert_eq!(row.output.as_deref(), Some("Updated to 0.174.0"));
}

/// A second "Install" while the installer runs starts nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_click_while_one_runs_starts_nothing() {
    let (core, backends, _config) = core_with(None);
    until(&core, "Install offered", |s| offers(s, CliAction::Install)).await;
    let (release, gate) = std::sync::mpsc::channel();
    *backends.install_gate.lock().unwrap() = Some(gate);

    core.send(Intent::CliAction(BackendKind::Codex, CliAction::Install));
    core.send(Intent::CliAction(BackendKind::Codex, CliAction::Install));
    // Intents apply in order: this one shows both clicks were handled.
    core.send(Intent::GameBest(1));
    let s = until(&core, "both clicks handled", |s| s.game_best == 1).await;
    let row = codex_row(&s).unwrap();
    assert!(row.running);
    assert_eq!(row.action, Some((BackendKind::Codex, CliAction::Install)));

    release.send(()).unwrap();
    until(&core, "Codex installed", |s| {
        codex_row(s).is_some_and(|c| c.health == Health::Ok)
    })
    .await;
    assert_eq!(backends.installs.load(Ordering::SeqCst), 1);
}

/// An installer that failed (a download that failed, say) leaves the CLI
/// unmanaged and the config file as it was.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_install_is_not_managed() {
    let (core, backends, config) = core_with(None);
    until(&core, "Install offered", |s| offers(s, CliAction::Install)).await;
    backends.install_fails.store(true, Ordering::SeqCst);

    core.send(Intent::CliAction(BackendKind::Codex, CliAction::Install));
    let s = until(&core, "the install failed", |s| {
        codex_row(s).is_some_and(|c| c.failed && !c.running)
    })
    .await;
    let row = codex_row(&s).unwrap();
    assert_eq!(row.fix.as_deref(), Some("The install failed"));
    assert_eq!(
        row.output.as_deref(),
        Some("curl: (6) Could not resolve host: chatgpt.com")
    );
    assert_eq!(row.action, Some((BackendKind::Codex, CliAction::Install)));
    assert_eq!(s.settings.managed_clis, []);
    assert!(config.saved.lock().unwrap().is_none());
}

/// An installer that succeeded but left the CLI where `PATH` does not
/// reach (a PowerShell script whose download failed exits 0) failed: the
/// CLI is not managed, and Install is offered again.
#[tokio::test(flavor = "multi_thread")]
async fn an_install_whose_cli_is_not_found_failed() {
    let (core, backends, config) = core_with(None);
    until(&core, "Install offered", |s| offers(s, CliAction::Install)).await;
    backends.install_lost.store(true, Ordering::SeqCst);

    core.send(Intent::CliAction(BackendKind::Codex, CliAction::Install));
    let s = until(&core, "the install failed", |s| {
        codex_row(s).is_some_and(|c| c.failed && !c.running)
    })
    .await;
    let row = codex_row(&s).unwrap();
    assert_eq!(row.fix.as_deref(), Some("The install failed"));
    assert_eq!(
        row.output.as_deref(),
        Some("installed, but Codex is not found on PATH")
    );
    assert_eq!(row.action, Some((BackendKind::Codex, CliAction::Install)));
    assert_eq!(s.settings.managed_clis, []);
    assert!(config.saved.lock().unwrap().is_none());
}

/// A CLI that is found but whose `--version` fails or times out is not
/// "not installed": no row offers to install a second copy beside it.
#[tokio::test(flavor = "multi_thread")]
async fn a_cli_whose_version_fails_offers_no_install() {
    let (core, backends, _config) = core_with(Some("0.160.0"));
    until(&core, "the notice", |s| offers(s, CliAction::Manage)).await;
    backends.version_fails.store(true, Ordering::SeqCst);

    core.send(Intent::RunDoctor);
    until(&core, "Codex's row gone", |s| {
        s.doctor.is_some() && codex_row(s).is_none()
    })
    .await;
    core.send(Intent::CliAction(BackendKind::Codex, CliAction::Install));
    // Intents apply in order: this one shows the click was handled.
    core.send(Intent::GameBest(1));
    let s = until(&core, "the click handled", |s| s.game_best == 1).await;
    assert!(codex_row(&s).is_none());
    assert_eq!(backends.installs.load(Ordering::SeqCst), 0);
}

/// An install after which the CLI is found but its `--version` fails still
/// shows what it said, after the checks that follow too.
#[tokio::test(flavor = "multi_thread")]
async fn an_install_whose_version_then_fails_still_says_so() {
    let (core, backends, config) = core_with(None);
    until(&core, "Install offered", |s| offers(s, CliAction::Install)).await;
    backends.version_fails.store(true, Ordering::SeqCst);

    core.send(Intent::CliAction(BackendKind::Codex, CliAction::Install));
    let said = |s: &Snapshot| {
        codex_row(s).is_some_and(|c| {
            !c.running
                && c.failed
                && c.output.as_deref() == Some("installed, but reading a CLI's version: timed out")
        })
    };
    until(&core, "the install's message", said).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    let s = until(&core, "the message kept after the next check", said).await;
    assert_eq!(s.settings.managed_clis, []);
    assert!(config.saved.lock().unwrap().is_none());
}

/// An update that leaves the version as it was says so: another install
/// may come first on `PATH`, or the updater may not offer it yet.
#[tokio::test(flavor = "multi_thread")]
async fn an_update_that_changes_nothing_says_so() {
    let (core, backends, _config) = core_with(Some("0.160.0"));
    until(&core, "the notice", |s| offers(s, CliAction::Manage)).await;
    core.send(Intent::CliAction(BackendKind::Codex, CliAction::Manage));
    until(&core, "Update offered", |s| offers(s, CliAction::Update)).await;
    backends.update_stuck.store(true, Ordering::SeqCst);

    core.send(Intent::CliAction(BackendKind::Codex, CliAction::Update));
    let s = until(&core, "the update done", |s| {
        codex_row(s).is_some_and(|c| !c.running && c.output.is_some())
    })
    .await;
    let row = codex_row(&s).unwrap();
    assert_eq!(
        row.fix.as_deref(),
        Some(
            "Still 0.160.0 after the update: another install of Codex may come first on \
             your PATH, or its updater does not offer 0.174.0 yet"
        )
    );
    assert_eq!(row.output.as_deref(), Some("Updated to 0.174.0"));
    assert!(!row.failed);
}

/// Doctor asked to run while it runs (an install done meanwhile) runs
/// again once that run is done, not never.
#[tokio::test(flavor = "multi_thread")]
async fn doctor_asked_while_running_runs_again() {
    let backends = Arc::new(FakeBackends::default());
    let (release, gate) = std::sync::mpsc::channel();
    *backends.doctor_gate.lock().unwrap() = Some(gate);
    let (core, _config) = core_of(Arc::clone(&backends));
    core.send(Intent::RunDoctor);
    // Intents apply in order: this one shows both runs were asked.
    core.send(Intent::GameBest(1));
    let s = until(&core, "both asked", |s| s.game_best == 1).await;
    assert!(s.doctor_running);
    assert!(backends.doctor_runs.load(Ordering::SeqCst) <= 1);

    release.send(()).unwrap();
    for _ in 0..200 {
        if backends.doctor_runs.load(Ordering::SeqCst) == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    until(&core, "the second run done", |s| !s.doctor_running).await;
    assert_eq!(backends.doctor_runs.load(Ordering::SeqCst), 2);
}

/// A version read for an older round of checks that answers after a later
/// round's is dropped: it would put back the version from before an update.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_from_an_older_round_is_dropped() {
    let (core, backends, _config) = core_with(Some("0.160.0"));
    let newer = |s: &Snapshot| codex_row(s).is_some_and(|c| c.health == Health::Warning);
    until(&core, "the notice", newer).await;
    let (release, gate) = std::sync::mpsc::channel();
    *backends.version_gate.lock().unwrap() = Some(gate);
    core.send(Intent::RunDoctor);
    for _ in 0..200 {
        if backends.version_gate.lock().unwrap().is_none() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert!(
        backends.version_gate.lock().unwrap().is_none(),
        "never asked"
    );

    *backends.codex_version.lock().unwrap() = Some("0.174.0".into());
    core.send(Intent::RunDoctor);
    until(&core, "the later round", |s| {
        codex_row(s).is_some_and(|c| c.health == Health::Ok)
    })
    .await;
    release.send(()).unwrap();
    for _ in 0..200 {
        if backends.version_late.load(Ordering::SeqCst) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let mut rx = core.subscribe();
    let shown = tokio::time::timeout(Duration::from_millis(300), rx.wait_for(|s| newer(s))).await;
    assert!(shown.is_err(), "the older round's 0.160.0 came back");
}
