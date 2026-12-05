//! Which folder each member of a Project workspace is on this machine, on
//! SQLite (PW-3).

use std::path::{Path, PathBuf};

use leon_core::ports::PortError;
use leon_domain::{Binding, ProjectId};
use rusqlite::{Connection, params};

fn err(context: &'static str) -> impl Fn(rusqlite::Error) -> PortError {
    move |e| PortError::new(context, e)
}

/// Every member's folder.
pub(crate) fn all(conn: &Connection) -> Result<Vec<Binding>, PortError> {
    const C: &str = "reading the members' folders";
    conn.prepare_cached("SELECT workspace_id, member, folder FROM member_folders")
        .map_err(err(C))?
        .query_map([], |r| {
            Ok(Binding {
                workspace: ProjectId(r.get(0)?),
                member: r.get(1)?,
                folder: PathBuf::from(r.get::<_, String>(2)?),
            })
        })
        .map_err(err(C))?
        .collect::<Result<_, _>>()
        .map_err(err(C))
}

/// Binds a member to a folder, in place of its folder before.
pub(crate) fn bind(conn: &Connection, b: &Binding) -> Result<(), PortError> {
    conn.execute(
        "INSERT OR REPLACE INTO member_folders (workspace_id, member, folder)
         VALUES (?1, ?2, ?3)",
        params![b.workspace.0, b.member, b.folder.to_string_lossy()],
    )
    .map(drop)
    .map_err(err("binding a member to a folder"))
}

/// Unbinds one member.
pub(crate) fn unbind(
    conn: &Connection,
    workspace: ProjectId,
    member: &str,
) -> Result<(), PortError> {
    conn.execute(
        "DELETE FROM member_folders WHERE workspace_id = ?1 AND member = ?2",
        params![workspace.0, member],
    )
    .map(drop)
    .map_err(err("unbinding a member"))
}

/// Unbinds every member bound to `dir` or a folder in it.
pub(crate) fn unbind_inside(conn: &Connection, dir: &Path) -> Result<(), PortError> {
    for b in all(conn)?.iter().filter(|b| b.folder.starts_with(dir)) {
        unbind(conn, b.workspace, &b.member)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use leon_core::ports::Storage;
    use leon_domain::{Binding, ProjectId};

    use crate::Store;

    fn binding(workspace: ProjectId, member: &str, folder: &str) -> Binding {
        Binding {
            workspace,
            member: member.into(),
            folder: PathBuf::from(folder),
        }
    }

    fn sorted(store: &Store) -> Vec<Binding> {
        let mut all = store.bindings().unwrap();
        all.sort_by(|a, b| (a.workspace, &a.member).cmp(&(b.workspace, &b.member)));
        all
    }

    #[test]
    fn a_member_s_folder_is_kept_replaced_and_taken_away() {
        let store = Store::open_in_memory().unwrap();
        let league = store
            .add_project("league", Path::new("/docs/league"), 1)
            .unwrap()
            .id;
        store.bind(&binding(league, "atlas", "/src/atlas")).unwrap();
        store
            .bind(&binding(league, "atlas", "/src/atlas-2"))
            .unwrap();
        store
            .bind(&binding(league, "worker", "/src/hermes/worker"))
            .unwrap();
        assert_eq!(
            sorted(&store),
            [
                binding(league, "atlas", "/src/atlas-2"),
                binding(league, "worker", "/src/hermes/worker"),
            ]
        );
        store.unbind(league, "atlas").unwrap();
        assert_eq!(
            sorted(&store),
            [binding(league, "worker", "/src/hermes/worker")]
        );
    }

    /// Removing a project unbinds it: as a member of every Project
    /// workspace it is in, its folders inside too, and as a Project
    /// workspace, its own members.
    #[test]
    fn removing_a_project_unbinds_it() {
        let store = Store::open_in_memory().unwrap();
        let league = store
            .add_project("league", Path::new("/docs/league"), 1)
            .unwrap()
            .id;
        let ops = store
            .add_project("ops", Path::new("/docs/ops"), 1)
            .unwrap()
            .id;
        let hermes = store
            .add_project("hermes", Path::new("/src/hermes"), 1)
            .unwrap()
            .id;
        for workspace in [league, ops] {
            store
                .bind(&binding(workspace, "hermes", "/src/hermes"))
                .unwrap();
            store
                .bind(&binding(workspace, "worker", "/src/hermes/worker"))
                .unwrap();
            // Only the name starts the same: another folder.
            store
                .bind(&binding(workspace, "web", "/src/hermes-web"))
                .unwrap();
        }
        store.bind(&binding(league, "ops", "/docs/ops")).unwrap();

        store.remove_project(hermes).unwrap();
        assert_eq!(
            sorted(&store),
            [
                binding(league, "ops", "/docs/ops"),
                binding(league, "web", "/src/hermes-web"),
                binding(ops, "web", "/src/hermes-web"),
            ]
        );
        store.remove_project(ops).unwrap();
        assert_eq!(sorted(&store), [binding(league, "web", "/src/hermes-web")]);
    }
}
