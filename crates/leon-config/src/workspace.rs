//! A Project workspace's shared file, `.leon/workspace.toml` (PW-1, PW-2,
//! PW-4): read, its members written keeping the rest of the file, and the
//! folder's first files put in place.
//!
//! Must not: write a path of this machine, or rewrite a file it cannot read
//! (one from a newer Leon included).

use std::fmt::Display;
use std::path::{Path, PathBuf};

use leon_core::files::write_atomic;
use leon_core::ports::{PortError, WorkspaceFiles};
use leon_domain::{ItemKind, Member, ProjectWorkspace, is_machine_path};
use toml::{Table, Value};
use toml_edit::{ArrayOfTables, DocumentMut, Item, value};

/// The shared file's format version this build reads and writes.
pub const WORKSPACE_VERSION: i64 = 1;

/// The shared file of the Project workspace in `folder`.
pub fn workspace_file(folder: &Path) -> PathBuf {
    folder.join(".leon").join("workspace.toml")
}

/// The [`WorkspaceFiles`] port on the folders' own files.
#[derive(Debug, Clone, Copy, Default)]
pub struct WorkspaceToml;

impl WorkspaceFiles for WorkspaceToml {
    fn read(&self, folder: &Path) -> Option<Result<ProjectWorkspace, String>> {
        let path = workspace_file(folder);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
            Err(error) => return Some(Err(format!("cannot read {}: {error}", path.display()))),
        };
        Some(parse_workspace(&text).map(|(name, members)| {
            let (items, unreadable) = crate::known::read_items(folder);
            let guides = ["AGENTS.md", "CLAUDE.md"]
                .into_iter()
                .filter_map(|name| {
                    let text = std::fs::read_to_string(folder.join(name)).ok()?;
                    Some((name.to_owned(), text.lines().count()))
                })
                .collect();
            ProjectWorkspace {
                name,
                members,
                items,
                unreadable,
                guides,
            }
        }))
    }

    fn write_members(&self, folder: &Path, members: &[Member]) -> Result<(), PortError> {
        let path = workspace_file(folder);
        let fail = |e: &dyn Display| {
            PortError::new(
                "writing a Project workspace's members",
                format!("{}: {e}", path.display()),
            )
        };
        let text = std::fs::read_to_string(&path).map_err(|e| fail(&e))?;
        let text = write_members(&text, members).map_err(|e| fail(&e))?;
        write_atomic(&path, text.as_bytes()).map_err(|e| fail(&e))
    }

    fn create(&self, folder: &Path, name: &str) -> Result<(), PortError> {
        let fail = |path: &Path, e: &dyn Display| {
            PortError::new(
                "creating a Project workspace",
                format!("{}: {e}", path.display()),
            )
        };
        let file = workspace_file(folder);
        if !file.exists() {
            let mut doc = DocumentMut::new();
            doc["version"] = value(WORKSPACE_VERSION);
            doc["name"] = value(name);
            write_atomic(&file, doc.to_string().as_bytes()).map_err(|e| fail(&file, &e))?;
        }
        let guide = folder.join("AGENTS.md");
        if !guide.exists() {
            write_atomic(&guide, starter_guide(name).as_bytes()).map_err(|e| fail(&guide, &e))?;
        }
        for kind in ItemKind::ALL {
            let dir = folder.join(kind.folder());
            std::fs::create_dir_all(&dir).map_err(|e| fail(&dir, &e))?;
        }
        Ok(())
    }

    fn write_item(&self, folder: &Path, item: &leon_domain::Item) -> Result<(), PortError> {
        crate::known::write_item(folder, item)
    }

    fn remove_item(&self, folder: &Path, file: &str) -> Result<(), PortError> {
        crate::known::remove_item(folder, file)
    }

    fn read_text(&self, folder: &Path, file: &str) -> Result<String, PortError> {
        let path = crate::known::text_path(folder, file)?;
        std::fs::read_to_string(&path)
            .map_err(|e| PortError::new("reading a file", format!("{file}: {e}")))
    }

    fn write_text(&self, folder: &Path, file: &str, text: &str) -> Result<(), PortError> {
        let path = crate::known::text_path(folder, file)?;
        write_atomic(&path, text.as_bytes())
            .map_err(|e| PortError::new("writing a file", format!("{file}: {e}")))
    }

    fn rename_profile(&self, folder: &Path, from: &str, to: &str) -> Result<(), PortError> {
        crate::known::rename_profile(folder, from, to)
    }
}

/// The `AGENTS.md` a new Project workspace starts with: what the folder is
/// and where things go.
fn starter_guide(name: &str) -> String {
    format!(
        "# {name}\n\n\
         A Project workspace: this folder holds what is known about the projects\n\
         listed in `.leon/workspace.toml`, not their code.\n\n\
         - `projects/`: one profile per project: what it is, what it owns and\n  \
         uses, where things are, how to build and test it.\n\
         - `lessons/`, `decisions/`, `features/`, `records/`: one Markdown file\n  \
         per item.\n\n\
         For a task, choose the projects it concerns, read their profile, then\n\
         work in each project's own folder.\n"
    )
}

/// The name and members in the shared file's text, or why it cannot be
/// read: not TOML, from a newer Leon, a value of the wrong kind, a member
/// without a name or with a path of this machine, two members of one name.
/// Unknown keys are ignored.
pub fn parse_workspace(text: &str) -> Result<(String, Vec<Member>), String> {
    let table: Table = text
        .parse()
        .map_err(|e: toml::de::Error| format!("not valid TOML: {}", e.message()))?;
    match table.get("version") {
        None | Some(Value::Integer(WORKSPACE_VERSION)) => {}
        Some(Value::Integer(found)) if *found > WORKSPACE_VERSION => {
            return Err(format!(
                "written by a newer Leon (version {found}; this one reads {WORKSPACE_VERSION})"
            ));
        }
        Some(_) => return Err(format!("its version must be {WORKSPACE_VERSION}")),
    }
    let name = match table.get("name") {
        None => String::new(),
        Some(Value::String(name)) => name.clone(),
        Some(_) => return Err("its name is not text".into()),
    };
    let members = match table.get("members") {
        None => Vec::new(),
        Some(Value::Array(items)) => items.iter().map(member).collect::<Result<Vec<_>, _>>()?,
        Some(_) => return Err("its members are not a list".into()),
    };
    if let Some((i, m)) = members
        .iter()
        .enumerate()
        .find(|(i, m)| members[..*i].iter().any(|o| o.name == m.name))
    {
        return Err(format!("two members are called \"{}\" ({})", m.name, i + 1));
    }
    Ok((name, members))
}

/// One `[[members]]` table.
fn member(item: &Value) -> Result<Member, String> {
    let Value::Table(table) = item else {
        return Err("a member is not a table".into());
    };
    let text = |key: &str| match table.get(key) {
        None => Ok(None),
        Some(Value::String(s)) if s.trim().is_empty() => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(format!("a member's {key} is not text")),
    };
    let name = text("name")?.ok_or("a member has no name")?;
    let member = Member {
        role: text("role")?,
        group: text("group")?,
        repository: text("repository")?,
        folder: text("folder")?,
        name,
    };
    no_machine_path(&member)?;
    Ok(member)
}

/// Refuses a member whose repository or folder is a path of this machine.
fn no_machine_path(member: &Member) -> Result<(), String> {
    let paths = [member.repository.as_deref(), member.folder.as_deref()];
    match paths.into_iter().flatten().find(|p| is_machine_path(p)) {
        Some(path) => Err(format!(
            "member \"{}\": \"{path}\" is a path of this machine",
            member.name
        )),
        None => Ok(()),
    }
}

/// The shared file's `text` with `members` in place of its members. The
/// rest stays: comments, order, keys Leon does not know, a member's own
/// unknown keys (found by its name, else by its repository and folder). A
/// file that cannot be read is never rewritten.
pub fn write_members(text: &str, members: &[Member]) -> Result<String, String> {
    parse_workspace(text)?;
    members.iter().try_for_each(no_machine_path)?;
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| e.message().to_owned())?;
    let mut old: Vec<toml_edit::Table> = match doc.get_mut("members").map(std::mem::take) {
        Some(Item::ArrayOfTables(tables)) => tables.into_iter().collect(),
        Some(Item::Value(toml_edit::Value::Array(items))) => items
            .into_iter()
            .filter_map(|v| match v {
                toml_edit::Value::InlineTable(t) => Some(t.into_table()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    // Where the members were in the file: there, in the order given.
    let at = old.iter().filter_map(toml_edit::Table::position).min();
    let mut tables = ArrayOfTables::new();
    for m in members {
        let same = |t: &toml_edit::Table, key: &str, v: Option<&str>| {
            t.get(key).and_then(Item::as_str) == v
        };
        let found = old
            .iter()
            .position(|t| same(t, "name", Some(&m.name)))
            .or_else(|| {
                old.iter().position(|t| {
                    m.repository.is_some()
                        && same(t, "repository", m.repository.as_deref())
                        && same(t, "folder", m.folder.as_deref())
                })
            });
        let mut table = found.map_or_else(toml_edit::Table::new, |i| old.remove(i));
        let keys = [
            ("name", Some(m.name.as_str())),
            ("role", m.role.as_deref()),
            ("group", m.group.as_deref()),
            ("repository", m.repository.as_deref()),
            ("folder", m.folder.as_deref()),
        ];
        for (key, v) in keys {
            match v {
                Some(v) => table[key] = value(v),
                None => _ = table.remove(key),
            }
        }
        table.set_position(at);
        tables.push(table);
    }
    if members.is_empty() {
        doc.remove("members");
    } else {
        doc["members"] = Item::ArrayOfTables(tables);
    }
    if !doc.contains_key("version") {
        doc["version"] = value(WORKSPACE_VERSION);
    }
    Ok(doc.to_string())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use leon_core::ports::WorkspaceFiles;
    use leon_domain::{ItemKind, Member};

    use super::{WorkspaceToml, parse_workspace, workspace_file, write_members};

    const V1: &str = include_str!("../tests/fixtures/workspace-v1.toml");
    const NEWER: &str = include_str!("../tests/fixtures/workspace-v2.toml");
    const UNREADABLE: &str = include_str!("../tests/fixtures/workspace-unreadable.toml");

    fn member(name: &str, repository: Option<&str>, folder: Option<&str>) -> Member {
        Member {
            name: name.into(),
            repository: repository.map(Into::into),
            folder: folder.map(Into::into),
            ..Member::default()
        }
    }

    #[test]
    fn the_current_version_is_read_whole() {
        let (name, members) = parse_workspace(V1).unwrap();
        assert_eq!(name, "League");
        assert_eq!(
            members,
            [
                Member {
                    role: Some("Match results API".into()),
                    group: Some("core".into()),
                    ..member("atlas", Some("gitlab.com/league/atlas"), None)
                },
                member(
                    "worker",
                    Some("gitlab.com/league/hermes"),
                    Some("apps/worker")
                ),
                member("notes", None, None),
            ]
        );
    }

    #[test]
    fn a_newer_or_unreadable_file_is_not_read_nor_rewritten() {
        let cases = [
            (NEWER, "newer Leon"),
            (UNREADABLE, "not valid TOML"),
            ("[[members]]\nrole = \"API\"\n", "no name"),
            ("members = \"atlas\"\n", "not a list"),
            (
                "[[members]]\nname = \"a\"\n[[members]]\nname = \"a\"\n",
                "two members",
            ),
            (
                "[[members]]\nname = \"a\"\nfolder = \"/src/a\"\n",
                "path of this machine",
            ),
        ];
        for (text, why) in cases {
            let error = parse_workspace(text).unwrap_err();
            assert!(error.contains(why), "{why}: {error}");
            let refused = write_members(text, &[member("b", None, None)]).unwrap_err();
            assert_eq!(refused, error, "{why}");
        }
    }

    #[test]
    fn members_are_written_keeping_the_rest_of_the_file() {
        let members = [
            // Renamed: found by its repository and folder, its own keys kept.
            member(
                "hermes-worker",
                Some("gitlab.com/league/hermes"),
                Some("apps/worker"),
            ),
            Member {
                role: Some("Match results".into()),
                ..member("atlas", Some("gitlab.com/league/atlas"), None)
            },
            member("stats", Some("gitlab.com/league/stats"), None),
        ];
        let text = write_members(V1, &members).unwrap();
        assert_eq!(
            text,
            include_str!("../tests/fixtures/workspace-v1-written.toml")
        );
        let (_, read) = parse_workspace(&text).unwrap();
        assert_eq!(read, members);
    }

    #[test]
    fn no_path_of_this_machine_is_ever_written() {
        for bad in [
            member("a", Some("/srv/git/a.git"), None),
            member("a", None, Some("C:\\src\\a")),
            member("a", None, Some("../a")),
        ] {
            assert!(write_members(V1, &[bad]).is_err());
        }
    }

    #[test]
    fn a_new_project_workspace_gets_its_files_and_keeps_what_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("league");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("AGENTS.md"), "mine").unwrap();
        WorkspaceToml.create(&folder, "League").unwrap();
        assert_eq!(
            std::fs::read_to_string(folder.join("AGENTS.md")).unwrap(),
            "mine"
        );
        for kind in ItemKind::ALL {
            assert!(folder.join(kind.folder()).is_dir(), "{kind:?}");
        }
        let read = WorkspaceToml.read(&folder).unwrap().unwrap();
        assert_eq!((read.name.as_str(), read.members.len()), ("League", 0));
        // The folder's own guides, with their lines.
        assert_eq!(read.guides, [("AGENTS.md".to_owned(), 1)]);
        std::fs::write(folder.join("CLAUDE.md"), "# Rules\n\nOne.\n").unwrap();
        let read = WorkspaceToml.read(&folder).unwrap().unwrap();
        assert_eq!(
            read.guides,
            [("AGENTS.md".to_owned(), 1), ("CLAUDE.md".to_owned(), 3)]
        );

        // Members written, then a profile by hand: the file holds no path
        // of this machine, the profile is seen.
        let members = [member("api", Some("gitlab.com/acme/api"), Some("svc"))];
        WorkspaceToml.write_members(&folder, &members).unwrap();
        std::fs::write(
            folder.join("projects/api.md"),
            "---\nkind: profile\n---\nAPI\n",
        )
        .unwrap();
        let read = WorkspaceToml.read(&folder).unwrap().unwrap();
        assert_eq!(read.members, members);
        assert!(read.profile("api").is_some());
        let text = std::fs::read_to_string(workspace_file(&folder)).unwrap();
        let here = dir.path().to_string_lossy();
        assert!(!text.contains(here.as_ref()), "{text}");

        // Created again: the shared file stays as it is.
        WorkspaceToml.create(&folder, "Other").unwrap();
        assert_eq!(WorkspaceToml.read(&folder).unwrap().unwrap().name, "League");
    }

    #[test]
    fn a_folder_without_the_file_is_an_ordinary_project() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(WorkspaceToml.read(dir.path()), None);
        assert_eq!(WorkspaceToml.read(Path::new("/no/such/folder")), None);
    }
}
