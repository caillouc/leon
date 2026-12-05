//! A Project workspace (PW-1 to PW-4): the members its shared file lists,
//! and which folder each member is on this machine.

use std::path::{Component, Path, PathBuf};

use crate::{Item, ItemKind, ProjectId, profile_file};

/// A project a Project workspace lists: a working directory, a repository's
/// root or a folder inside one (PW-2, PW-3). Never a path of this machine.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Member {
    /// What it is called, unique in its Project workspace.
    pub name: String,
    /// What it is, in a few words.
    pub role: Option<String>,
    /// The group it is in ("payments").
    pub group: Option<String>,
    /// Its repository's address ([`crate::repo_address`] of its `origin`).
    pub repository: Option<String>,
    /// Its folder inside that repository, `/`-separated, when not the root.
    pub folder: Option<String>,
}

/// A Project workspace as its folder holds it (PW-2).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProjectWorkspace {
    /// Its name; empty when the file gives none.
    pub name: String,
    /// Its members, in the file's order.
    pub members: Vec<Member>,
    /// What it knows (PW-5), each item in its folder's file order.
    pub items: Vec<Item>,
    /// The files of what it knows that cannot be read, `(file, why)`.
    pub unreadable: Vec<(String, String)>,
    /// Its folder's own `AGENTS.md` and `CLAUDE.md`, those it has, with how
    /// many lines each: what a CLI reads in every conversation started
    /// there (PW-15).
    pub guides: Vec<(String, usize)>,
}

impl ProjectWorkspace {
    /// Its name, else its project's, `project`.
    pub fn name_or<'a>(&'a self, project: &'a str) -> &'a str {
        if self.name.trim().is_empty() {
            project
        } else {
            &self.name
        }
    }

    /// Member `member`'s profile, when it has one (PW-6).
    pub fn profile(&self, member: &str) -> Option<&Item> {
        let file = profile_file(member);
        self.items
            .iter()
            .find(|i| i.kind == ItemKind::Profile && i.file == file)
    }
}

/// The folder a member of a Project workspace is on this machine (PW-3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    /// The Project workspace.
    pub workspace: ProjectId,
    /// The member, by name.
    pub member: String,
    /// Its folder here.
    pub folder: PathBuf,
}

/// Member `name` of Project workspace `id`'s folder bound here (PW-3).
pub fn folder_of<'a>((bindings, id): (&'a [Binding], ProjectId), name: &str) -> Option<&'a Path> {
    bindings
        .iter()
        .find(|b| b.workspace == id && b.member == name)
        .map(|b| b.folder.as_path())
}

impl Member {
    /// A member for folder `dir`, inside the checkout at `root` of the
    /// repository at `repository` when it is in one (`root`, `repository`),
    /// called `name`.
    pub fn of_folder(
        name: String,
        dir: &Path,
        root: Option<&Path>,
        repository: Option<String>,
    ) -> Self {
        let folder = root
            .and_then(|root| dir.strip_prefix(root).ok())
            .map(|inside| {
                inside
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/")
            })
            .filter(|f| !f.is_empty());
        Self {
            name,
            repository,
            folder,
            ..Self::default()
        }
    }

    /// Its folder in a checkout of its repository at `root`.
    pub fn in_checkout(&self, root: &Path) -> PathBuf {
        let mut dir = root.to_owned();
        dir.extend(self.folder.iter().flat_map(|f| f.split('/')));
        dir
    }
}

/// The members bound without asking (PW-3, HOST-4): each with a repository
/// and no folder yet (`bound` names those with one), in the first of
/// `checkouts`, `(folder, repository address)` of Leon's projects, whose
/// `origin` is that repository. Names, never compared.
pub fn bind_by_origin(
    members: &[Member],
    bound: &[&str],
    checkouts: &[(PathBuf, String)],
) -> Vec<(String, PathBuf)> {
    members
        .iter()
        .filter(|m| !bound.contains(&m.name.as_str()))
        .filter_map(|m| {
            let repository = m.repository.as_deref()?;
            let (root, _) = checkouts.iter().find(|(_, r)| r == repository)?;
            Some((m.name.clone(), m.in_checkout(root)))
        })
        .collect()
}

/// `wanted`, or `wanted-2`, `wanted-3`… the first no member is called.
pub fn free_name(members: &[Member], wanted: &str) -> String {
    let taken = |name: &str| members.iter().any(|m| m.name == name);
    if !taken(wanted) {
        return wanted.to_owned();
    }
    let mut n = 2;
    loop {
        let name = format!("{wanted}-{n}");
        if !taken(&name) {
            return name;
        }
        n += 1;
    }
}

/// Whether `text` names a place of this machine: an absolute path, a home
/// one, one from here (`./`), a Windows drive, a folder going up. A
/// folder named with a dot (`.github`) is none. The shared file never
/// holds one (PW-2).
pub fn is_machine_path(text: &str) -> bool {
    let path = Path::new(text);
    text.starts_with(['/', '\\', '~'])
        || text.contains('\\')
        || text.as_bytes().get(1) == Some(&b':')
        || path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{Member, bind_by_origin, free_name, is_machine_path};
    use crate::repo_address;

    /// A case: what it shows, the members, those bound already, what is
    /// bound `(member, folder)`.
    type Case<'a> = (&'a str, Vec<Member>, &'a [&'a str], Vec<(&'a str, &'a str)>);

    fn member(name: &str, repository: Option<&str>, folder: Option<&str>) -> Member {
        Member {
            name: name.into(),
            repository: repository.map(Into::into),
            folder: folder.map(Into::into),
            ..Member::default()
        }
    }

    /// Bound by the repository its `origin` names, whatever the protocol
    /// and whatever the folders are called (HOST-4).
    #[test]
    fn members_are_bound_by_origin_never_by_name() {
        let address = |url: &str| repo_address(url).unwrap();
        let checkouts = [
            // Cloned over ssh, in a folder named otherwise.
            (
                PathBuf::from("/src/results"),
                address("git@gitlab.com:league/atlas.git"),
            ),
            (
                PathBuf::from("/src/hermes"),
                address("https://gitlab.com/league/hermes"),
            ),
            // Named like a member, but another repository.
            (
                PathBuf::from("/src/stats"),
                address("https://gitlab.com/other/stats"),
            ),
        ];
        let atlas = address("https://gitlab.com/league/atlas.git");
        let hermes = address("git@gitlab.com:league/hermes.git");
        let stats = address("https://gitlab.com/league/stats");
        let cases: [Case; 6] = [
            (
                "the same repository under https and ssh",
                vec![member("atlas", Some(&atlas), None)],
                &[],
                vec![("atlas", "/src/results")],
            ),
            (
                "a folder inside a repository",
                vec![member("worker", Some(&hermes), Some("apps/worker"))],
                &[],
                vec![("worker", "/src/hermes/apps/worker")],
            ),
            (
                "two members in one repository",
                vec![
                    member("hermes", Some(&hermes), None),
                    member("worker", Some(&hermes), Some("worker")),
                ],
                &[],
                vec![("hermes", "/src/hermes"), ("worker", "/src/hermes/worker")],
            ),
            (
                "no origin: left for the user",
                vec![member("notes", None, None)],
                &[],
                vec![],
            ),
            (
                "a folder named like it is not its repository",
                vec![member("stats", Some(&stats), None)],
                &[],
                vec![],
            ),
            (
                "one bound already keeps its folder",
                vec![member("atlas", Some(&atlas), None)],
                &["atlas"],
                vec![],
            ),
        ];
        for (case, members, bound, expected) in cases {
            let expected: Vec<(String, PathBuf)> = expected
                .into_iter()
                .map(|(n, f)| (n.to_owned(), PathBuf::from(f)))
                .collect();
            assert_eq!(
                bind_by_origin(&members, bound, &checkouts),
                expected,
                "{case}"
            );
        }
    }

    #[test]
    fn a_member_s_folder_is_kept_inside_its_repository() {
        let root = Path::new("/src/hermes");
        let cases = [
            ("/src/hermes", Some(root), None),
            ("/src/hermes/apps/worker", Some(root), Some("apps/worker")),
            ("/elsewhere/notes", None, None),
        ];
        for (dir, root, folder) in cases {
            let m = Member::of_folder("m".into(), Path::new(dir), root, None);
            assert_eq!(m.folder.as_deref(), folder, "{dir}");
            if let Some(root) = root {
                assert_eq!(m.in_checkout(root), Path::new(dir), "{dir}");
            }
        }
    }

    #[test]
    fn a_name_taken_gets_a_number() {
        let members = [member("worker", None, None), member("worker-2", None, None)];
        assert_eq!(free_name(&members, "api"), "api");
        assert_eq!(free_name(&members, "worker"), "worker-3");
    }

    #[test]
    fn paths_of_this_machine_are_told_apart() {
        for text in [
            "/src/api", "~/api", "./api", "../api", "C:\\src", "C:/src", "a\\b", "a/../b",
        ] {
            assert!(is_machine_path(text), "{text}");
        }
        // A folder named with a dot is a folder of the repository.
        for text in [
            "apps/worker",
            "gitlab.com/league/atlas",
            "worker",
            ".github",
            ".agents/skills",
        ] {
            assert!(!is_machine_path(text), "{text}");
        }
    }
}
