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
    /// The files of what it knows that cannot be read.
    pub unreadable: Vec<Unreadable>,
    /// Its folder's own `AGENTS.md` and `CLAUDE.md`, those it has, with how
    /// many lines each: what a CLI reads in every conversation started
    /// there (PW-15).
    pub guides: Vec<(String, usize)>,
}

/// A file of what a Project workspace knows that Leon cannot read (PW-5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreadable {
    /// The file, from the folder, `/`-separated.
    pub file: String,
    /// Why Leon cannot read it.
    pub why: String,
    /// Its bytes as read, so it is changed only while it is as listed
    /// (PW-20); `None` when they could not be read.
    pub bytes: Option<Vec<u8>>,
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

    /// File `file` of what it knows as read: its item, or what Leon could
    /// not read; `None` when it has no such file (PW-20).
    pub fn file(&self, file: &str) -> Option<Result<&Item, &Unreadable>> {
        let item = self.items.iter().find(|i| i.file == file);
        item.map(Ok)
            .or_else(|| self.unreadable.iter().find(|u| u.file == file).map(Err))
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
    /// Its folder in a checkout of its repository at `root`; `None` when a
    /// part of its folder is not one folder's name (`..`, or `C:`, which
    /// on Windows names a drive): it would lead out of the checkout.
    pub fn in_checkout(&self, root: &Path) -> Option<PathBuf> {
        let mut dir = root.to_owned();
        for part in self.folder.iter().flat_map(|f| f.split('/')) {
            if !crate::is_one_path_part(part) {
                return None;
            }
            dir.push(part);
        }
        Some(dir)
    }
}

/// The members bound without asking (PW-3, HOST-4): each with a repository
/// and no folder yet (`bound` names those with one), in the first of
/// `checkouts`, `(folder, repository address)` of Leon's projects, whose
/// `origin` is that repository, in any case, as hosts read paths. Names,
/// never compared.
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
            let (root, _) = checkouts
                .iter()
                .find(|(_, r)| r.eq_ignore_ascii_case(repository))?;
            Some((m.name.clone(), m.in_checkout(root)?))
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
        let cases: [Case; 7] = [
            (
                "the same repository under https and ssh",
                vec![member("atlas", Some(&atlas), None)],
                &[],
                vec![("atlas", "/src/results")],
            ),
            (
                "the same repository written in another case",
                vec![member("atlas", Some("gitlab.com/League/Atlas"), None)],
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

    /// A folder that would lead out of the checkout gives none: up, or a
    /// Windows drive (`C:` replaces the whole path when joined).
    #[test]
    fn a_member_s_folder_is_found_in_a_checkout() {
        let root = Path::new("/src/hermes");
        for (folder, dir) in [
            (None, Some("/src/hermes")),
            (Some("apps/worker"), Some("/src/hermes/apps/worker")),
            (Some("apps/C:x"), None),
            (Some("C:"), None),
            (Some("apps/../.."), None),
            (Some("apps//worker"), None),
        ] {
            let m = Member {
                folder: folder.map(Into::into),
                ..member("m", None, None)
            };
            assert_eq!(
                m.in_checkout(root).as_deref(),
                dir.map(Path::new),
                "{folder:?}"
            );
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
