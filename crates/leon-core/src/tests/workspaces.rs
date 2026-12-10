//! Project workspaces: the shared file read and written, members bound by
//! origin or by the user, unbound with their project (PW-1 to PW-4).

use std::collections::HashMap;

use leon_domain::{Binding, Member, ProjectWorkspace};

use super::*;
use crate::MemberChange;
use crate::ports::WorkspaceFiles;

/// The shared files of a few folders, in memory.
#[derive(Default)]
pub(super) struct FakeFiles {
    files: Mutex<HashMap<PathBuf, Result<ProjectWorkspace, String>>>,
    /// The text of files not kept as items, by folder and file: a
    /// skill's, or an item Leon cannot read.
    pub texts: Mutex<HashMap<(PathBuf, String), String>>,
    /// How many times a folder was read whole, every item file with it.
    pub reads: std::sync::atomic::AtomicUsize,
}

impl FakeFiles {
    /// `folder` holds Project workspace `w`.
    pub(super) fn put(&self, folder: &str, w: ProjectWorkspace) {
        self.files.lock().unwrap().insert(folder.into(), Ok(w));
    }

    /// File `file` of `folder` is neither an item nor unreadable now.
    fn forget(&self, folder: &Path, file: &str) {
        if let Some(Ok(w)) = self.files.lock().unwrap().get_mut(folder) {
            w.items.retain(|i| i.file != file);
            w.unreadable.retain(|u| u.file != file);
        }
        self.texts
            .lock()
            .unwrap()
            .remove(&(folder.to_owned(), file.to_owned()));
    }
}

impl WorkspaceFiles for FakeFiles {
    fn read(&self, folder: &Path) -> Option<Result<ProjectWorkspace, String>> {
        self.reads
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.files.lock().unwrap().get(folder).cloned()
    }
    fn write_members(&self, folder: &Path, members: &[Member]) -> Result<(), PortError> {
        match self.files.lock().unwrap().get_mut(folder) {
            Some(Ok(w)) => {
                w.members = members.to_vec();
                Ok(())
            }
            _ => Err(PortError::new("writing members", "no shared file")),
        }
    }
    fn create(&self, folder: &Path, name: &str) -> Result<(), PortError> {
        self.files
            .lock()
            .unwrap()
            .entry(folder.to_owned())
            .or_insert_with(|| {
                Ok(ProjectWorkspace {
                    name: name.into(),
                    ..ProjectWorkspace::default()
                })
            });
        Ok(())
    }
    /// In place of the item of its file, else last.
    fn write_item(&self, folder: &Path, item: &leon_domain::Item) -> Result<(), PortError> {
        self.texts
            .lock()
            .unwrap()
            .remove(&(folder.to_owned(), item.file.clone()));
        if let Some(Ok(w)) = self.files.lock().unwrap().get_mut(folder) {
            w.unreadable.retain(|u| u.file != item.file);
            match w.items.iter_mut().find(|i| i.file == item.file) {
                Some(kept) => *kept = item.clone(),
                None => w.items.push(item.clone()),
            }
        }
        Ok(())
    }
    fn remove_item(&self, folder: &Path, file: &str) -> Result<(), PortError> {
        self.forget(folder, file);
        Ok(())
    }
    /// An item as it renders, else the file's text.
    fn read_text(&self, folder: &Path, file: &str) -> Result<String, PortError> {
        if let Some(Ok(w)) = self.files.lock().unwrap().get(folder)
            && let Some(item) = w.items.iter().find(|i| i.file == file)
        {
            return Ok(item.render());
        }
        self.texts
            .lock()
            .unwrap()
            .get(&(folder.to_owned(), file.to_owned()))
            .cloned()
            .ok_or_else(|| PortError::new("reading a file", file))
    }
    /// An item read back as itself, or listed as unreadable with why, as
    /// the folder's reading does; else a skill's file.
    fn write_text(&self, folder: &Path, file: &str, text: &str) -> Result<(), PortError> {
        let item = leon_domain::ItemKind::ALL
            .iter()
            .any(|k| file.starts_with(&format!("{}/", k.folder())));
        if item {
            match leon_domain::Item::parse(file, text) {
                Ok(item) => return self.write_item(folder, &item),
                Err(why) => {
                    self.forget(folder, file);
                    if let Some(Ok(w)) = self.files.lock().unwrap().get_mut(folder) {
                        w.unreadable.push(leon_domain::Unreadable {
                            file: file.to_owned(),
                            why,
                            bytes: Some(text.as_bytes().to_vec()),
                        });
                    }
                }
            }
        }
        self.texts
            .lock()
            .unwrap()
            .insert((folder.to_owned(), file.to_owned()), text.to_owned());
        Ok(())
    }
    /// The profile's item takes its new file; refused over one there.
    fn rename_profile(&self, folder: &Path, from: &str, to: &str) -> Result<(), PortError> {
        let mut files = self.files.lock().unwrap();
        let Some(Ok(w)) = files.get_mut(folder) else {
            return Err(PortError::new("renaming a profile", "no shared file"));
        };
        if w.items.iter().any(|i| i.file == to) {
            return Err(PortError::new(
                "renaming a profile",
                format!("{to} exists already"),
            ));
        }
        for item in w.items.iter_mut().filter(|i| i.file == from) {
            item.file = to.to_owned();
        }
        Ok(())
    }
}

fn member(name: &str, repository: Option<&str>, folder: Option<&str>) -> Member {
    Member {
        name: name.into(),
        repository: repository.map(Into::into),
        folder: folder.map(Into::into),
        ..Member::default()
    }
}

fn bound(s: &Snapshot) -> Vec<(String, PathBuf)> {
    let mut all: Vec<_> = s
        .bindings
        .iter()
        .map(|b| (b.member.clone(), b.folder.clone()))
        .collect();
    all.sort();
    all
}

/// A core over `storage`'s projects and `files`.
async fn core_with(storage: &Arc<FakeStorage>, files: &Arc<FakeFiles>) -> CoreHandle {
    let core = start(
        &tokio::runtime::Handle::current(),
        Ports {
            workspace_files: Arc::clone(files) as Arc<dyn WorkspaceFiles>,
            git: Arc::new(super::repo::FakeGit::on_gitlab()),
            ..ports(
                Arc::clone(storage) as Arc<dyn Storage>,
                Arc::new(FakeBackends::default()),
            )
        },
        Settings::default(),
    );
    until(&core, "loaded", |s| s.loaded).await;
    core
}

#[tokio::test(flavor = "multi_thread")]
async fn a_project_without_the_shared_file_is_an_ordinary_one() {
    let h = harness();
    let s = until(&h.core, "loaded", |s| s.loaded).await;
    assert_eq!(s.projects.len(), 1);
    assert!(s.workspaces.is_empty());
    assert!(s.bindings.is_empty());
    assert_eq!(s.flash, None);
}

/// At start, a member whose repository is a project's `origin` is bound
/// to it, a folder inside it too, whatever the protocol; removing that
/// project unbinds them (PW-3, HOST-4).
#[tokio::test(flavor = "multi_thread")]
async fn members_are_bound_by_origin_and_unbound_with_their_project() {
    let storage = Arc::new(FakeStorage::default());
    let api = storage
        .add_project("api", Path::new("/code/api"), 0)
        .unwrap();
    let docs = storage
        .add_project("league", Path::new("/docs/league"), 0)
        .unwrap();
    let files = Arc::new(FakeFiles::default());
    let league = ProjectWorkspace {
        name: "League".into(),
        members: vec![
            member("results", Some("gitlab.com/acme/api"), None),
            member(
                "worker",
                Some("gitlab.com/acme/api"),
                Some("services/worker"),
            ),
            member("stats", Some("gitlab.com/acme/stats"), None),
            member("notes", None, None),
        ],
        ..ProjectWorkspace::default()
    };
    files
        .files
        .lock()
        .unwrap()
        .insert("/docs/league".into(), Ok(league));
    let core = core_with(&storage, &files).await;
    let s = until(&core, "bound", |s| s.bindings.len() == 2).await;
    assert_eq!(
        bound(&s),
        [
            ("results".to_owned(), PathBuf::from("/code/api")),
            (
                "worker".to_owned(),
                PathBuf::from("/code/api/services/worker")
            ),
        ]
    );
    assert!(s.workspaces.contains_key(&docs.id));

    core.send(Intent::RemoveProject(api.id));
    let s = until(&core, "unbound", |s| s.bindings.is_empty()).await;
    assert!(s.workspaces.contains_key(&docs.id));
    assert!(storage.bindings.lock().unwrap().is_empty());
}

/// A project added mid-run has its `origin` read once, in the background:
/// a member whose repository it is gets bound to it, and its requests go
/// to its host (PW-3, HOST-1, HOST-4).
#[tokio::test(flavor = "multi_thread")]
async fn an_added_project_s_origin_is_read_once_for_binding_and_its_host() {
    let storage = Arc::new(FakeStorage::default());
    storage
        .add_project("league", Path::new("/docs/league"), 0)
        .unwrap();
    let files = Arc::new(FakeFiles::default());
    files.put(
        "/docs/league",
        ProjectWorkspace {
            name: "League".into(),
            members: vec![member("results", Some("gitlab.com/acme/api"), None)],
            ..ProjectWorkspace::default()
        },
    );
    let git = Arc::new(super::repo::FakeGit::on_gitlab());
    let core = start(
        &tokio::runtime::Handle::current(),
        Ports {
            workspace_files: Arc::clone(&files) as Arc<dyn WorkspaceFiles>,
            git: Arc::clone(&git) as Arc<dyn crate::ports::Git>,
            ..ports(
                Arc::clone(&storage) as Arc<dyn Storage>,
                Arc::new(FakeBackends::default()),
            )
        },
        Settings::default(),
    );
    until(&core, "loaded", |s| s.loaded).await;
    core.send(Intent::AddProject(PathBuf::from("/code/api")));
    let s = until(&core, "bound and on its host", |s| {
        !s.bindings.is_empty() && s.project_repos.len() == 1
    })
    .await;
    assert_eq!(
        bound(&s),
        [("results".to_owned(), PathBuf::from("/code/api"))]
    );
    assert_eq!(
        s.project_repos.values().collect::<Vec<_>>(),
        ["gitlab.com/acme/api"]
    );
    assert_eq!(git.origin_reads.lock().unwrap()[Path::new("/code/api")], 1);
}

/// Reading the Project workspace counts what its map gives once, for its
/// page; a profile's age is read again only when a profile's date or a
/// member's folder changed, not at each change that leaves them be
/// (PW-11, PW-15).
#[tokio::test(flavor = "multi_thread")]
async fn the_budget_is_kept_and_ages_read_only_when_they_can_change() {
    let storage = Arc::new(FakeStorage::default());
    storage
        .add_project("api", Path::new("/code/api"), 0)
        .unwrap();
    let league = storage
        .add_project("league", Path::new("/docs/league"), 0)
        .unwrap()
        .id;
    let files = Arc::new(FakeFiles::default());
    let atlas = member("atlas", Some("gitlab.com/acme/api"), None);
    files.put(
        "/docs/league",
        ProjectWorkspace {
            name: "League".into(),
            members: vec![atlas.clone()],
            items: vec![
                leon_domain::Item::parse(
                    "projects/atlas.md",
                    "---\nkind: profile\ndate: 2026-12-01\n---\nMatch results API.\n",
                )
                .unwrap(),
            ],
            ..ProjectWorkspace::default()
        },
    );
    let git = Arc::new(super::repo::FakeGit::on_gitlab());
    let core = start(
        &tokio::runtime::Handle::current(),
        Ports {
            workspace_files: Arc::clone(&files) as Arc<dyn WorkspaceFiles>,
            git: Arc::clone(&git) as Arc<dyn crate::ports::Git>,
            ..ports(
                Arc::clone(&storage) as Arc<dyn Storage>,
                Arc::new(FakeBackends::default()),
            )
        },
        Settings::default(),
    );
    let s = until(&core, "the age", |s| !s.profile_ages.is_empty()).await;
    let w = &s.workspaces[&league];
    assert_eq!(
        s.budgets[&league],
        crate::budget("League", w, (&s.bindings, league))
    );
    assert_eq!(*git.age_reads.lock().unwrap(), 1);
    // Its role changed: no date nor folder did.
    core.send(Intent::Member(
        league,
        MemberChange::Edit {
            name: "atlas".into(),
            member: Member {
                role: Some("API".into()),
                ..atlas
            },
        },
    ));
    // Its folder changed.
    core.send(Intent::Member(
        league,
        MemberChange::Bind("atlas".into(), "/code/web".into()),
    ));
    until(&core, "no age at its new folder", |s| {
        s.profile_ages.is_empty()
    })
    .await;
    assert_eq!(*git.age_reads.lock().unwrap(), 2);
}

/// Created from a folder, it gets its files and its project; a member
/// added as a folder is named after it, keeps where it is in its
/// repository and is bound here; renamed, its folder follows; taken out,
/// it is unbound (PW-4).
#[tokio::test(flavor = "multi_thread")]
async fn a_project_workspace_is_created_and_its_members_kept() {
    let storage = Arc::new(FakeStorage::default());
    let files = Arc::new(FakeFiles::default());
    let core = core_with(&storage, &files).await;
    core.send(Intent::CreateWorkspace("/docs/league".into()));
    let s = until(&core, "created", |s| !s.workspaces.is_empty()).await;
    let id = s.projects[0].id;
    assert_eq!(s.workspaces[&id].name, "league");

    let worker = PathBuf::from("/code/api/services/worker");
    core.send(Intent::Member(id, MemberChange::Add(worker.clone())));
    let s = until(&core, "member", |s| s.workspaces[&id].members.len() == 1).await;
    assert_eq!(
        s.workspaces[&id].members,
        [member(
            "worker",
            Some("gitlab.com/acme/api"),
            Some("services/worker")
        )]
    );
    assert_eq!(bound(&s), [("worker".to_owned(), worker.clone())]);

    let edit = MemberChange::Edit {
        name: "worker".into(),
        member: Member {
            role: Some(" Sends the alerts ".into()),
            group: Some("  ".into()),
            ..member(
                "alerts",
                Some("gitlab.com/acme/api"),
                Some("services/worker"),
            )
        },
    };
    core.send(Intent::Member(id, edit));
    let s = until(&core, "renamed", |s| {
        s.workspaces[&id].members[0].name == "alerts"
    })
    .await;
    assert_eq!(
        s.workspaces[&id].members[0].role.as_deref(),
        Some("Sends the alerts")
    );
    assert_eq!(s.workspaces[&id].members[0].group, None);
    assert_eq!(bound(&s), [("alerts".to_owned(), worker)]);

    core.send(Intent::Member(id, MemberChange::Remove("alerts".into())));
    let s = until(&core, "removed", |s| s.workspaces[&id].members.is_empty()).await;
    assert!(s.bindings.is_empty());
}

/// The user binds a member with no origin to a folder of their choice.
#[tokio::test(flavor = "multi_thread")]
async fn the_user_binds_a_member_to_a_folder() {
    let storage = Arc::new(FakeStorage::default());
    let docs = storage
        .add_project("league", Path::new("/docs/league"), 0)
        .unwrap();
    let files = Arc::new(FakeFiles::default());
    let league = ProjectWorkspace {
        members: vec![member("notes", None, None)],
        ..ProjectWorkspace::default()
    };
    files
        .files
        .lock()
        .unwrap()
        .insert("/docs/league".into(), Ok(league));
    let core = core_with(&storage, &files).await;
    let folder = PathBuf::from("/elsewhere/notes");
    core.send(Intent::Member(
        docs.id,
        MemberChange::Bind("notes".into(), folder),
    ));
    let s = until(&core, "bound", |s| !s.bindings.is_empty()).await;
    assert_eq!(
        s.bindings.as_slice(),
        [Binding {
            workspace: docs.id,
            member: "notes".into(),
            folder: "/elsewhere/notes".into(),
        }]
    );
}

/// A folder the user binds has its checkout read by git: its root, however
/// deep the folder or the member's own `folder`, and its `origin`'s
/// address; a folder in no checkout has none (HOST-2, HOST-4).
#[tokio::test(flavor = "multi_thread")]
async fn a_bound_folder_s_checkout_is_read_by_git() {
    let storage = Arc::new(FakeStorage::default());
    let docs = storage
        .add_project("league", Path::new("/docs/league"), 0)
        .unwrap();
    let files = Arc::new(FakeFiles::default());
    files.put(
        "/docs/league",
        ProjectWorkspace {
            members: vec![
                member("api", Some("gitlab.com/acme/api"), Some("services/api")),
                member("web", None, None),
                member("notes", None, None),
            ],
            ..ProjectWorkspace::default()
        },
    );
    let core = core_with(&storage, &files).await;
    for (name, folder) in [
        ("api", "/code/api"),
        ("web", "/code/web/site"),
        ("notes", "/elsewhere/notes"),
    ] {
        let bind = MemberChange::Bind(name.into(), folder.into());
        core.send(Intent::Member(docs.id, bind));
    }
    let s = until(&core, "checkouts read", |s| s.checkouts.len() == 2).await;
    let checkout = |root: &str, address: &str| crate::Checkout {
        root: root.into(),
        address: address.into(),
    };
    assert_eq!(
        *s.checkouts,
        HashMap::from([
            (
                PathBuf::from("/code/api"),
                checkout("/code/api", "gitlab.com/acme/api")
            ),
            (
                PathBuf::from("/code/web/site"),
                checkout("/code/web", "gitlab.com/acme/web")
            ),
        ])
    );
}

/// A member a pull or a hand edit added to the shared file while Leon ran
/// is kept when the user edits, removes or adds one (PW-2, PW-4).
#[tokio::test(flavor = "multi_thread")]
async fn members_added_on_disk_are_kept_when_one_is_changed() {
    let storage = Arc::new(FakeStorage::default());
    let docs = storage
        .add_project("league", Path::new("/docs/league"), 0)
        .unwrap();
    let files = Arc::new(FakeFiles::default());
    let with = |names: &[&str]| ProjectWorkspace {
        members: names.iter().map(|n| member(n, None, None)).collect(),
        ..ProjectWorkspace::default()
    };
    files.put("/docs/league", with(&["notes"]));
    let core = core_with(&storage, &files).await;
    until(&core, "read", |s| s.workspaces.contains_key(&docs.id)).await;
    let on_disk = || -> Vec<String> {
        let w = files.read(Path::new("/docs/league")).unwrap().unwrap();
        w.members.into_iter().map(|m| m.name).collect()
    };

    files.put("/docs/league", with(&["notes", "billing"]));
    let edit = MemberChange::Edit {
        name: "notes".into(),
        member: member("wiki", None, None),
    };
    core.send(Intent::Member(docs.id, edit));
    until(&core, "edited", |s| {
        s.workspaces[&docs.id]
            .members
            .iter()
            .any(|m| m.name == "wiki")
    })
    .await;
    assert_eq!(on_disk(), ["wiki", "billing"]);

    files.put("/docs/league", with(&["wiki", "billing", "crm"]));
    core.send(Intent::Member(docs.id, MemberChange::Remove("wiki".into())));
    until(&core, "removed", |s| {
        s.workspaces[&docs.id]
            .members
            .iter()
            .all(|m| m.name != "wiki")
    })
    .await;
    assert_eq!(on_disk(), ["billing", "crm"]);

    files.put("/docs/league", with(&["billing", "crm", "dash"]));
    let worker = PathBuf::from("/code/api/services/worker");
    core.send(Intent::Member(docs.id, MemberChange::Add(worker)));
    until(&core, "added", |s| {
        s.workspaces[&docs.id]
            .members
            .iter()
            .any(|m| m.name == "worker")
    })
    .await;
    assert_eq!(on_disk(), ["billing", "crm", "dash", "worker"]);
}

/// A file from a newer Leon, or one it cannot read, shows a notice; the
/// project stays an ordinary one (PW-2).
#[tokio::test(flavor = "multi_thread")]
async fn a_shared_file_that_cannot_be_read_shows_a_notice() {
    let storage = Arc::new(FakeStorage::default());
    storage
        .add_project("league", Path::new("/docs/league"), 0)
        .unwrap();
    let files = Arc::new(FakeFiles::default());
    files
        .files
        .lock()
        .unwrap()
        .insert("/docs/league".into(), Err("written by a newer Leon".into()));
    let core = core_with(&storage, &files).await;
    let s = until(&core, "notice", |s| s.flash.is_some()).await;
    assert!(s.workspaces.is_empty());
    let (_, notice) = s.flash.clone().unwrap();
    assert!(
        notice.contains("league") && notice.contains("newer Leon"),
        "{notice}"
    );
}

/// A project added that is a Project workspace says at once how many
/// lessons its agents are given and which members were bound to which
/// folders here; one read at start says nothing (PW-3).
#[tokio::test(flavor = "multi_thread")]
async fn an_added_project_workspace_says_what_it_gives() {
    let storage = Arc::new(FakeStorage::default());
    let api = storage
        .add_project("api", Path::new("/code/api"), 0)
        .unwrap();
    let files = Arc::new(FakeFiles::default());
    let mut league = crate::given::tests::league();
    league.members.push(member(
        "worker",
        Some("gitlab.com/acme/api"),
        Some("services/worker"),
    ));
    files.put("/docs/league", league.clone());
    files.put("/docs/other", league);
    storage
        .add_project("other", Path::new("/docs/other"), 0)
        .unwrap();
    let core = core_with(&storage, &files).await;
    until(&core, "api's origin", |s| {
        s.project_repos.contains_key(&api.id)
    })
    .await;
    let s = until(&core, "bound", |s| s.bindings.len() == 2).await;
    assert_eq!(s.flash, None);

    core.send(Intent::AddProject("/docs/league".into()));
    let s = until(&core, "told", |s| s.flash.is_some()).await;
    let (_, said) = s.flash.clone().unwrap();
    let worker = Path::new("/code/api").join("services").join("worker");
    assert_eq!(
        said,
        format!(
            "League is a Project workspace: its agents are given 2 lessons from its files; its \
             members bound here: atlas to /code/api, worker to {}.",
            worker.display()
        )
    );
}
