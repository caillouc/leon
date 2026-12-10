use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use leon_core::{Checkout, Cloning, Snapshot};
use leon_domain::{
    Binding, Host, ProjectId, Repository, named_gitlab, repo_address, repo_of_remote,
};

use super::{
    Cache, Groups, Inputs, SHOWN, Stand, bound_members, capped, found, member_clone, rows, to_add,
    to_clone,
};

fn repo(repo: &str) -> Repository {
    Repository {
        repo: repo.into(),
        description: String::new(),
    }
}

fn listed() -> Vec<Repository> {
    [
        "acme/web",
        "acme/api",
        "gitlab.com/team/infra",
        "gitlab.com/team/api",
    ]
    .map(repo)
    .to_vec()
}

fn read(
    repos: &[Repository],
    (projects, members): (&[&str], &[(String, PathBuf)]),
    search: &str,
    picked: &BTreeSet<String>,
    cloning: &HashMap<String, Cloning>,
) -> Groups {
    let all = rows(&Inputs {
        repos,
        projects,
        members,
        picked,
        cloning,
    });
    found(&all, search)
}

fn stands(groups: &Groups) -> Vec<(Host, &str, Stand)> {
    groups
        .iter()
        .flat_map(|(host, rows)| {
            rows.iter()
                .map(|r| (*host, r.path.as_str(), r.stand.clone()))
        })
        .collect()
}

/// Here by `origin`, whichever way it is reached: a project cloned over
/// ssh is the repository listed with its https page (HOST-4).
#[test]
fn a_repository_is_here_by_origin() {
    let origins = [
        "git@gitlab.com:team/api.git",
        "https://github.com/Acme/Web.git",
    ];
    let projects: Vec<String> = origins
        .iter()
        .filter_map(|o| repo_of_remote(o, named_gitlab))
        .collect();
    let projects: Vec<&str> = projects.iter().map(String::as_str).collect();
    let repos = listed();
    let groups = read(
        &repos,
        (&projects, &[]),
        "",
        &BTreeSet::new(),
        &HashMap::new(),
    );
    let away = Stand::Away { picked: false };
    assert_eq!(
        stands(&groups),
        [
            (Host::GitHub, "acme/api", away.clone()),
            (Host::GitHub, "acme/web", Stand::Here),
            (Host::GitLab, "team/api", Stand::Here),
            (Host::GitLab, "team/infra", away),
        ]
    );
}

#[test]
fn a_search_narrows_by_name() {
    let repos = listed();
    let none = (BTreeSet::new(), HashMap::new());
    let groups = read(&repos, (&[], &[]), " API ", &none.0, &none.1);
    let paths: Vec<&str> = stands(&groups).into_iter().map(|(_, p, _)| p).collect();
    assert_eq!(paths, ["acme/api", "team/api"]);
    assert_eq!(read(&repos, (&[], &[]), "nothing", &none.0, &none.1), []);
}

/// Picks are kept across searches: one the search hides is counted and
/// cloned with the others (HOST-2).
#[test]
fn a_pick_hidden_by_the_search_is_cloned_too() {
    let snapshot = Snapshot {
        repositories: Some(Arc::new(listed())),
        ..Snapshot::default()
    };
    let picked: BTreeSet<String> = ["acme/api", "acme/web"].map(str::to_owned).into();
    let rows = Cache::default().rows(&snapshot, "web", &picked, 2);
    assert_eq!(stands(&rows.found).len(), 1);
    assert_eq!(to_clone(&rows.all), ["acme/api", "acme/web"]);
}

/// Several picked are cloned together; one here, cloning, or whose clone
/// failed is not picked again until picked anew.
#[test]
fn several_picked_and_their_clones() {
    let repos = listed();
    let picked: BTreeSet<String> = ["acme/api", "gitlab.com/team/infra", "acme/web"]
        .map(str::to_owned)
        .into();
    let cloning = HashMap::from([
        ("acme/web".to_owned(), Cloning::Running),
        (
            "gitlab.com/team/api".to_owned(),
            Cloning::Failed("destination path already exists".into()),
        ),
    ]);
    let groups = read(&repos, (&[], &[]), "", &picked, &cloning);
    assert_eq!(to_clone(&groups), ["acme/api", "gitlab.com/team/infra"]);
    let shown = stands(&groups);
    assert_eq!(shown[1].2, Stand::Cloning);
    assert_eq!(
        shown[2].2,
        Stand::Failed("destination path already exists".into())
    );
}

/// A bound member's folder of a Project workspace whose `origin` is the
/// repository: it can be picked and added from that folder's checkout,
/// with no clone (HOST-2, HOST-4).
#[test]
fn a_repository_in_a_members_folder_is_added_without_a_clone() {
    let member = repo_address("git@gitlab.com:team/infra.git").unwrap();
    let github = repo_address("https://github.com/acme/api.git").unwrap();
    let members = [
        (member, PathBuf::from("/src/infra")),
        (github, PathBuf::from("/src/api")),
    ];
    let repos = listed();
    let picked: BTreeSet<String> = ["gitlab.com/team/infra".to_owned()].into();
    let groups = read(&repos, (&[], &members), "", &picked, &HashMap::new());
    let shown = stands(&groups);
    assert_eq!(
        shown[0].2,
        Stand::InMember {
            root: PathBuf::from("/src/api"),
            picked: false
        }
    );
    assert_eq!(
        to_add(&groups),
        (
            vec!["gitlab.com/team/infra".to_owned()],
            vec![PathBuf::from("/src/infra")]
        )
    );
    assert_eq!(to_clone(&groups), Vec::<String>::new());
}

/// A member's checkout is the one git read where it is bound, whatever its
/// own `folder` says; a folder git found no checkout for is in none, even
/// for a member that names its repository (HOST-2, HOST-4).
#[test]
fn a_members_checkout_is_the_one_git_read() {
    let bind = |member: &str, folder: &str| Binding {
        workspace: ProjectId(1),
        member: member.into(),
        folder: folder.into(),
    };
    let snapshot = Snapshot {
        bindings: Arc::new(vec![
            bind("api", "/src/platform"),
            bind("web", "/elsewhere/web"),
        ]),
        checkouts: Arc::new(HashMap::from([(
            PathBuf::from("/src/platform"),
            Checkout {
                root: "/src/platform".into(),
                address: "github.com/acme/platform".into(),
            },
        )])),
        ..Snapshot::default()
    };
    assert_eq!(
        bound_members(&snapshot),
        [(
            "github.com/acme/platform".to_owned(),
            PathBuf::from("/src/platform")
        )]
    );
}

/// PW-3: "Clone" only for a member not here whose repository is known,
/// its clone running or failed as on the Repositories page.
#[test]
fn a_member_offers_clone_when_not_here_and_its_repository_known() {
    let cloning = HashMap::from([
        ("gitlab.com/acme/api".to_owned(), Cloning::Running),
        ("acme/web".to_owned(), Cloning::Failed("no access".into())),
    ]);
    let cases = [
        (true, Some("gitlab.com/acme/new"), None),
        (false, None, None),
        (
            false,
            Some("gitlab.com/acme/new"),
            Some(("gitlab.com/acme/new", Stand::Away { picked: false })),
        ),
        (
            false,
            Some("gitlab.com/acme/api"),
            Some(("gitlab.com/acme/api", Stand::Cloning)),
        ),
        (
            false,
            Some("github.com/acme/web"),
            Some(("acme/web", Stand::Failed("no access".into()))),
        ),
    ];
    for (here, address, expected) in cases {
        let got = member_clone(here, address, &cloning);
        let got = got
            .as_ref()
            .map(|(repo, stand)| (repo.as_str(), stand.clone()));
        assert_eq!(got, expected, "{address:?}");
    }
}

/// A host whose CLI is logged out gave nothing: it has no section.
#[test]
fn a_host_that_gave_nothing_shows_nothing() {
    let repos = vec![repo("gitlab.com/team/api")];
    let groups = read(&repos, (&[], &[]), "", &BTreeSet::new(), &HashMap::new());
    let hosts: Vec<Host> = groups.iter().map(|(h, _)| *h).collect();
    assert_eq!(hosts, [Host::GitLab]);
}

/// A long list shows its first rows and says how many a search would find.
#[test]
fn a_long_list_is_capped() {
    let repos: Vec<Repository> = (0..SHOWN + 5)
        .map(|n| repo(&format!("acme/r{n:04}")))
        .chain([repo("gitlab.com/team/api")])
        .collect();
    let groups = read(&repos, (&[], &[]), "", &BTreeSet::new(), &HashMap::new());
    let (shown, hidden) = capped(&groups);
    assert_eq!(shown.iter().map(|(_, r)| r.len()).sum::<usize>(), SHOWN);
    assert_eq!(hidden, 6);
}

/// The rows are computed again only when what they are made of changes.
#[test]
fn rows_are_kept_until_their_inputs_change() {
    let mut snapshot = Snapshot {
        repositories: Some(Arc::new(listed())),
        ..Snapshot::default()
    };
    let mut cache = Cache::default();
    let picked = BTreeSet::new();
    let first = cache.rows(&snapshot, "", &picked, 0);
    assert!(Arc::ptr_eq(&first, &cache.rows(&snapshot, "", &picked, 0)));
    assert!(!Arc::ptr_eq(
        &first,
        &cache.rows(&snapshot, "api", &picked, 0)
    ));
    let second = cache.rows(&snapshot, "api", &picked, 1);
    snapshot.repositories = Some(Arc::new(vec![repo("acme/api")]));
    let third = cache.rows(&snapshot, "api", &picked, 1);
    assert!(!Arc::ptr_eq(&second, &third));
    assert_eq!(third.found.len(), 1);
}
