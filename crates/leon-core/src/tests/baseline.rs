//! A Project workspace's baseline and its profiles' ages (PW-7, PW-8,
//! PW-15).

use std::collections::HashMap;

use leon_domain::{Item, Member, ProjectWorkspace};

use super::workspaces::FakeFiles;
use super::*;
use crate::Baseline;
use crate::ports::{BackendCommand, WorkspaceFiles};

/// League, in `/docs/league`, lists atlas, whose repository is api's
/// `origin` (bound without asking), with a profile written on 2026-12-04,
/// and stats, not on this machine and without a profile.
fn league() -> ProjectWorkspace {
    let profile = Item::parse(
        "projects/atlas.md",
        "---\nkind: profile\nabout: atlas\ndate: 2026-12-04\n---\nMatch results API.\n",
    )
    .unwrap();
    ProjectWorkspace {
        name: "League".into(),
        members: vec![
            Member {
                name: "atlas".into(),
                repository: Some("gitlab.com/acme/api".into()),
                ..Member::default()
            },
            Member {
                name: "stats".into(),
                ..Member::default()
            },
        ],
        items: vec![profile],
        ..ProjectWorkspace::default()
    }
}

/// A core over api and League, its CLIs in `backends`; League's id.
async fn core(backends: &Arc<FakeBackends>) -> (CoreHandle, ProjectId) {
    let storage = Arc::new(FakeStorage::default());
    storage
        .add_project("api", Path::new("/code/api"), 0)
        .unwrap();
    let docs = storage
        .add_project("league", Path::new("/docs/league"), 0)
        .unwrap();
    let files = Arc::new(FakeFiles::default());
    files.put("/docs/league", league());
    let core = start(
        &tokio::runtime::Handle::current(),
        Ports {
            workspace_files: Arc::clone(&files) as Arc<dyn WorkspaceFiles>,
            git: Arc::new(super::repo::FakeGit::on_gitlab()),
            ..ports(
                Arc::clone(&storage) as Arc<dyn Storage>,
                Arc::clone(backends) as Arc<dyn Backends>,
            )
        },
        Settings::default(),
    );
    until(&core, "atlas bound", |s| s.loaded && s.bindings.len() == 1).await;
    (core, docs.id)
}

/// The first message the CLI started first got.
async fn first_message(backends: &FakeBackends) -> String {
    for _ in 0..200 {
        if let Some(started) = backends.started.lock().unwrap().first_mut()
            && let Ok(BackendCommand::Send(prompt)) = started.commands.try_recv()
        {
            return prompt.text;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("no message reached the CLI");
}

/// Nothing starts by itself; on the intent, an ordinary flow of the
/// Project workspace, in its folder, gets the baseline's prompt as its
/// first message: Discover names the members on this machine, Import and
/// Tidy what is known (PW-14) all.
#[tokio::test(flavor = "multi_thread")]
async fn a_baseline_starts_an_ordinary_flow_only_on_its_intent() {
    for (baseline, named, left) in [
        (Baseline::Discover(None), "- atlas: ", "stats"),
        (
            Baseline::Import,
            "- stats: not on this machine",
            "- none yet",
        ),
        (
            Baseline::Tidy,
            "Fold each profile's `## Learned` lines",
            "- none yet",
        ),
    ] {
        let backends = Arc::new(FakeBackends::default());
        let (core, league) = core(&backends).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(core.snapshot().flows.is_empty());
        assert!(backends.started.lock().unwrap().is_empty());

        core.send(Intent::Baseline(league, baseline.clone()));
        let s = until(&core, "a flow", |s| s.submission.1.is_some()).await;
        assert_eq!(s.flows[0].flow.project, league);
        // The page opens it, as the form opens the flows it starts.
        let started = &s.conversations[&s.submission.1.unwrap()].conversation;
        assert_eq!(started.flow, s.flows[0].flow.id);
        let text = first_message(&backends).await;
        assert!(text.contains("Project workspace League"), "{text}");
        assert!(text.contains(named), "{baseline:?}: {text}");
        assert!(!text.contains(left), "{baseline:?}: {text}");
        let spec = &backends.started.lock().unwrap()[0].spec;
        assert_eq!(spec.working_dir, Path::new("/docs/league"));
    }
}

/// Discover on a member not on this machine starts nothing and says why.
#[tokio::test(flavor = "multi_thread")]
async fn discover_needs_the_member_here() {
    let backends = Arc::new(FakeBackends::default());
    let (core, league) = core(&backends).await;
    core.send(Intent::Baseline(
        league,
        Baseline::Discover(Some("stats".into())),
    ));
    let s = until(&core, "notice", |s| s.flash.is_some()).await;
    assert!(s.flows.is_empty());
    // The page waits for nothing more.
    assert_eq!(s.submission, (1, None));
    assert!(s.flash.clone().unwrap().1.contains("choose its folder"));
}

/// A member with a dated profile and a folder here gets the commits its
/// folder got since, through git; one without a profile gets none.
#[tokio::test(flavor = "multi_thread")]
async fn a_profiles_age_is_read_from_git() {
    let backends = Arc::new(FakeBackends::default());
    let (core, league) = core(&backends).await;
    let s = until(&core, "ages", |s| !s.profile_ages.is_empty()).await;
    assert_eq!(
        s.profile_ages.as_ref(),
        &HashMap::from([((league, "atlas".to_owned()), 3)])
    );
}
