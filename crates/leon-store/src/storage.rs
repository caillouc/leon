//! The core's [`Storage`] port on SQLite.

use std::path::{Path, PathBuf};

use leon_core::ports::{NewConversation, PortError, Storage, WaitingFor};
use leon_domain::{
    BackendKind, Conversation, ConversationId, ConversationSettings, Flow, FlowId, GhKind, GhRef,
    LinkAfter, Project, ProjectId, TimedEntry, Todo, TodoId,
};
use rusqlite::{OptionalExtension as _, Row, params};

use crate::Store;

fn err(context: &'static str) -> impl Fn(rusqlite::Error) -> PortError {
    move |e| PortError::new(context, e)
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The `folders` column: a JSON array of paths; unreadable, none.
fn folders(json: &str) -> Vec<PathBuf> {
    serde_json::from_str::<Vec<String>>(json)
        .map_or_default(|paths| paths.into_iter().map(PathBuf::from).collect())
}

fn project_row(row: &Row<'_>) -> rusqlite::Result<Project> {
    Ok(Project {
        id: ProjectId(row.get(0)?),
        name: row.get(1)?,
        path: PathBuf::from(row.get::<_, String>(2)?),
        collapsed: row.get(3)?,
    })
}

/// How a link's kind is stored.
fn kind_text(kind: GhKind) -> &'static str {
    match kind {
        GhKind::Issue => "issue",
        GhKind::PullRequest => "pull_request",
    }
}

/// An item's number as SQLite stores it.
fn number(item: &GhRef) -> i64 {
    i64::try_from(item.number).unwrap_or(i64::MAX)
}

/// The item in columns `at` (kind), `at + 1` (repository) and `at + 2`
/// (number); an unknown kind is `None`.
fn item_at(row: &Row<'_>, at: usize) -> rusqlite::Result<Option<GhRef>> {
    let kind: String = row.get(at)?;
    let repo: String = row.get(at + 1)?;
    let number = u64::try_from(row.get::<_, i64>(at + 2)?).unwrap_or_default();
    Ok(match kind.as_str() {
        "issue" => Some(GhRef::issue(&repo, number)),
        "pull_request" => Some(GhRef::pull_request(&repo, number)),
        _ => None,
    })
}

/// A stored link; an unknown kind is skipped.
fn link_row(row: &Row<'_>) -> rusqlite::Result<(i64, Option<GhRef>)> {
    Ok((row.get(0)?, item_at(row, 1)?))
}

/// A stored mark (GH-10); one with an unknown kind is skipped.
fn mark_row(row: &Row<'_>) -> rusqlite::Result<(i64, Option<LinkAfter>)> {
    let mark = item_at(row, 1)?
        .zip(item_at(row, 4)?)
        .map(|(link, after)| LinkAfter { link, after });
    Ok((row.get(0)?, mark))
}

fn next_id(tx: &rusqlite::Transaction<'_>, entity: &str) -> rusqlite::Result<i64> {
    tx.query_row(
        "UPDATE id_sequences SET next_id = next_id + 1 WHERE entity = ?1 RETURNING next_id - 1",
        [entity],
        |row| row.get(0),
    )
}

impl Store {
    /// Gives each row of `ids` its index as its place, in one transaction:
    /// `update` sets row `?1`'s place to `?2`.
    fn set_positions(
        &self,
        update: &str,
        ids: impl IntoIterator<Item = i64>,
        context: &'static str,
    ) -> Result<(), PortError> {
        let mut conn = self.lock();
        let tx = conn.transaction().map_err(err(context))?;
        for (position, id) in ids.into_iter().enumerate() {
            let position = i64::try_from(position).unwrap_or(i64::MAX);
            tx.execute(update, params![id, position])
                .map_err(err(context))?;
        }
        tx.commit().map_err(err(context))
    }
}

fn flow_row(row: &Row<'_>) -> rusqlite::Result<Flow> {
    Ok(Flow {
        id: FlowId(row.get(0)?),
        project: ProjectId(row.get(1)?),
        title: row.get(2)?,
        pinned: row.get(3)?,
        // The time it was archived, while it is.
        archived: row
            .get::<_, bool>(4)?
            .then(|| row.get::<_, Option<i64>>(9))
            .transpose()?
            .flatten(),
        unread: row.get(5)?,
        updated_at: row.get(6)?,
        folders: folders(&row.get::<_, String>(7)?),
        links: Vec::new(),
        after: Vec::new(),
        todo_position: row.get(8)?,
        map: row.get(10)?,
    })
}

const CONVERSATION_COLUMNS: &str = "id, flow_id, started_by, backend, agent, model, effort, permission, working_dir, cli_session, unread, folder, tab_closed, failed, continues, stopped";

fn conversation_row(row: &Row<'_>) -> rusqlite::Result<Conversation> {
    let backend: String = row.get(3)?;
    Ok(Conversation {
        id: ConversationId(row.get(0)?),
        flow: FlowId(row.get(1)?),
        started_by: row.get::<_, Option<i64>>(2)?.map(ConversationId),
        settings: ConversationSettings {
            backend: BackendKind::from_id(&backend).unwrap_or(BackendKind::ClaudeCode),
            agent: row.get(4)?,
            model: row.get(5)?,
            effort: row.get(6)?,
            permission: row.get(7)?,
        },
        working_dir: PathBuf::from(row.get::<_, String>(8)?),
        cli_session: row.get(9)?,
        unread: row.get(10)?,
        folder: row.get::<_, Option<String>>(11)?.map(PathBuf::from),
        tab_closed: row.get(12)?,
        failed: row.get(13)?,
        continues: row.get::<_, Option<i64>>(14)?.map(ConversationId),
        stopped: row.get(15)?,
    })
}

impl Storage for Store {
    fn list_projects(&self) -> Result<Vec<Project>, PortError> {
        const C: &str = "listing projects";
        let conn = self.lock();
        let mut stmt = conn
            .prepare_cached("SELECT id, name, path, collapsed FROM projects ORDER BY position, id")
            .map_err(err(C))?;
        let rows = stmt.query_map([], project_row).map_err(err(C))?;
        rows.collect::<Result<_, _>>().map_err(err(C))
    }

    fn add_project(&self, name: &str, path: &Path, now: i64) -> Result<Project, PortError> {
        const C: &str = "adding a project";
        let conn = self.lock();
        conn.execute(
            // A new project comes last.
            "INSERT INTO projects (name, path, added_at, position)
             VALUES (?1, ?2, ?3, (SELECT COALESCE(MAX(position) + 1, 0) FROM projects))
             ON CONFLICT(path) DO NOTHING",
            params![name, path_text(path), now],
        )
        .map_err(err(C))?;
        conn.query_row(
            "SELECT id, name, path, collapsed FROM projects WHERE path = ?1",
            [path_text(path)],
            project_row,
        )
        .map_err(err(C))
    }

    fn set_project_order(&self, order: &[ProjectId]) -> Result<(), PortError> {
        self.set_positions(
            "UPDATE projects SET position = ?2 WHERE id = ?1",
            order.iter().map(|p| p.0),
            "ordering projects",
        )
    }

    fn set_todo_order(&self, order: &[FlowId]) -> Result<(), PortError> {
        self.set_positions(
            "UPDATE flows SET todo_position = ?2 WHERE id = ?1",
            order.iter().map(|f| f.0),
            "ordering the To do page's flows",
        )
    }

    fn todos(&self) -> Result<Vec<Todo>, PortError> {
        crate::todos::todos(&self.lock())
    }

    fn plan_usage(&self) -> Result<Vec<leon_domain::PlanUsage>, PortError> {
        crate::usage::plan_usage(&self.lock())
    }

    fn save_plan_usage(&self, usage: &leon_domain::PlanUsage) -> Result<(), PortError> {
        crate::usage::save(&self.lock(), usage)
    }

    fn waiting(&self) -> Result<Vec<(ConversationId, WaitingFor)>, PortError> {
        crate::waiting::waiting(&self.lock())
    }

    fn save_waiting(&self, id: ConversationId, waiting: &WaitingFor) -> Result<(), PortError> {
        crate::waiting::save(&mut self.lock(), id, waiting)
    }

    fn asked(&self) -> Result<Vec<(ConversationId, Vec<leon_domain::AskedQuestion>)>, PortError> {
        crate::asked::asked(&self.lock())
    }

    fn save_asked(
        &self,
        id: ConversationId,
        asked: &[leon_domain::AskedQuestion],
    ) -> Result<(), PortError> {
        crate::asked::save(&mut self.lock(), id, asked)
    }

    fn reviewed_files(&self) -> Result<Vec<leon_domain::Reviewed>, PortError> {
        crate::reviewed::all(&self.lock())
    }

    fn set_reviewed(&self, file: &leon_domain::Reviewed, reviewed: bool) -> Result<(), PortError> {
        crate::reviewed::set(&self.lock(), file, reviewed)
    }

    fn add_todo(
        &self,
        flow: FlowId,
        when_what: (&str, &str),
        by: Option<ConversationId>,
        now: i64,
    ) -> Result<Todo, PortError> {
        crate::todos::add(&self.lock(), flow, when_what, by, now)
    }

    fn set_todo_done(&self, id: TodoId, done: bool) -> Result<(), PortError> {
        crate::todos::set_done(&self.lock(), id, done)
    }

    fn remove_todo(&self, id: TodoId) -> Result<(), PortError> {
        crate::todos::remove(&self.lock(), id)
    }

    fn restore_todo(&self, todo: &Todo) -> Result<(), PortError> {
        crate::todos::restore(&self.lock(), todo)
    }

    fn edit_todo(&self, id: TodoId, when_what: (&str, &str)) -> Result<(), PortError> {
        crate::todos::edit(&self.lock(), id, when_what)
    }

    fn noted(&self) -> Result<Vec<leon_domain::Noted>, PortError> {
        crate::noted::noted(&self.lock())
    }

    fn add_noted(&self, noted: leon_domain::Noted) -> Result<leon_domain::Noted, PortError> {
        crate::noted::add(&self.lock(), noted)
    }

    fn set_undone(&self, id: leon_domain::NotedId) -> Result<(), PortError> {
        crate::noted::set_undone(&self.lock(), id)
    }

    fn move_noted(
        &self,
        id: leon_domain::NotedId,
        file: &str,
        text: Option<&str>,
    ) -> Result<(), PortError> {
        crate::noted::move_noted(&self.lock(), id, file, text)
    }

    fn set_project_collapsed(&self, id: ProjectId, collapsed: bool) -> Result<(), PortError> {
        self.lock()
            .execute(
                "UPDATE projects SET collapsed = ?2 WHERE id = ?1",
                params![id.0, collapsed],
            )
            .map(drop)
            .map_err(err("folding a project"))
    }

    fn list_flows(&self) -> Result<Vec<Flow>, PortError> {
        const C: &str = "listing flows";
        let conn = self.lock();
        let mut stmt = conn
            .prepare_cached(
                "SELECT id, project_id, title, pinned, archived, unread, updated_at, folders, todo_position,
                        archived_at, map
                 FROM flows
                 ORDER BY updated_at DESC, id DESC",
            )
            .map_err(err(C))?;
        let mut flows: Vec<Flow> = stmt
            .query_map([], flow_row)
            .map_err(err(C))?
            .collect::<Result<_, _>>()
            .map_err(err(C))?;
        let mut links = conn
            .prepare_cached("SELECT flow_id, kind, repo, number FROM flow_links ORDER BY rowid")
            .map_err(err(C))?;
        for row in links.query_map([], link_row).map_err(err(C))? {
            let (id, link) = row.map_err(err(C))?;
            if let (Some(flow), Some(link)) = (flows.iter_mut().find(|f| f.id.0 == id), link) {
                flow.links.push(link);
            }
        }
        let mut marks = conn
            .prepare_cached(
                "SELECT flow_id, kind, repo, number, after_kind, after_repo, after_number
                 FROM link_after ORDER BY rowid",
            )
            .map_err(err(C))?;
        for row in marks.query_map([], mark_row).map_err(err(C))? {
            let (id, mark) = row.map_err(err(C))?;
            if let (Some(flow), Some(mark)) = (flows.iter_mut().find(|f| f.id.0 == id), mark) {
                flow.after.push(mark);
            }
        }
        Ok(flows)
    }

    fn list_conversations(&self) -> Result<Vec<Conversation>, PortError> {
        const C: &str = "listing conversations";
        let conn = self.lock();
        let mut stmt = conn
            .prepare_cached(&format!(
                "SELECT {CONVERSATION_COLUMNS} FROM conversations ORDER BY id"
            ))
            .map_err(err(C))?;
        let rows = stmt.query_map([], conversation_row).map_err(err(C))?;
        rows.collect::<Result<_, _>>().map_err(err(C))
    }

    fn create_flow(&self, project: ProjectId, title: &str, now: i64) -> Result<Flow, PortError> {
        const C: &str = "creating a flow";
        let mut conn = self.lock();
        let tx = conn.transaction().map_err(err(C))?;
        let id = next_id(&tx, "flow").map_err(err(C))?;
        tx.execute(
            "INSERT INTO flows (id, project_id, title, updated_at) VALUES (?1, ?2, ?3, ?4)",
            params![id, project.0, title, now],
        )
        .map_err(err(C))?;
        tx.commit().map_err(err(C))?;
        Ok(Flow {
            id: FlowId(id),
            project,
            title: title.to_owned(),
            pinned: false,
            archived: None,
            unread: false,
            updated_at: now,
            folders: Vec::new(),
            links: Vec::new(),
            after: Vec::new(),
            todo_position: 0,
            map: false,
        })
    }

    fn update_flow(&self, c: &Flow) -> Result<(), PortError> {
        const C: &str = "saving a flow";
        let mut conn = self.lock();
        let tx = conn.transaction().map_err(err(C))?;
        tx.execute(
            "UPDATE flows SET title = ?2, pinned = ?3, archived = ?4, unread = ?5, updated_at = ?6,
             folders = ?7, archived_at = ?8, map = ?9 WHERE id = ?1",
            params![
                c.id.0,
                c.title,
                c.pinned,
                c.archived.is_some(),
                c.unread,
                c.updated_at,
                serde_json::Value::from(c.folders.iter().map(|p| path_text(p)).collect::<Vec<_>>())
                    .to_string(),
                c.archived,
                c.map,
            ],
        )
        .map_err(err(C))?;
        // Its links, in their order, then which waits for which (deleting
        // its links deletes those).
        tx.execute("DELETE FROM flow_links WHERE flow_id = ?1", [c.id.0])
            .map_err(err(C))?;
        for link in &c.links {
            tx.execute(
                "INSERT OR IGNORE INTO flow_links (flow_id, kind, repo, number) VALUES (?1, ?2, ?3, ?4)",
                params![c.id.0, kind_text(link.kind), link.repo, number(link)],
            )
            .map_err(err(C))?;
        }
        for mark in &c.after {
            tx.execute(
                "INSERT OR IGNORE INTO link_after
                 (flow_id, kind, repo, number, after_kind, after_repo, after_number)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    c.id.0,
                    kind_text(mark.link.kind),
                    mark.link.repo,
                    number(&mark.link),
                    kind_text(mark.after.kind),
                    mark.after.repo,
                    number(&mark.after),
                ],
            )
            .map_err(err(C))?;
        }
        tx.commit().map_err(err(C))
    }

    fn folded_groups(&self) -> Result<Vec<String>, PortError> {
        const C: &str = "reading the folded groups";
        let conn = self.lock();
        let mut stmt = conn
            .prepare("SELECT key FROM folded_groups ORDER BY key")
            .map_err(err(C))?;
        stmt.query_map([], |row| row.get(0))
            .map_err(err(C))?
            .collect::<Result<Vec<String>, _>>()
            .map_err(err(C))
    }

    fn game_best(&self) -> Result<u32, PortError> {
        const C: &str = "reading the game's best";
        let best: Option<u32> = self
            .lock()
            .query_row("SELECT best FROM game WHERE id = 1", [], |row| row.get(0))
            .optional()
            .map_err(err(C))?;
        Ok(best.unwrap_or(0))
    }

    fn save_game_best(&self, best: u32) -> Result<(), PortError> {
        self.lock()
            .execute(
                "INSERT INTO game (id, best) VALUES (1, ?1)
                 ON CONFLICT (id) DO UPDATE SET best = excluded.best",
                [best],
            )
            .map(drop)
            .map_err(err("saving the game's best"))
    }

    fn clone_parent(&self) -> Result<Option<PathBuf>, PortError> {
        let path: Option<String> = self
            .lock()
            .query_row("SELECT path FROM clone_parent WHERE id = 1", [], |row| {
                row.get(0)
            })
            .optional()
            .map_err(err("reading the folder last cloned into"))?;
        Ok(path.map(PathBuf::from))
    }

    fn save_clone_parent(&self, parent: &Path) -> Result<(), PortError> {
        self.lock()
            .execute(
                "INSERT INTO clone_parent (id, path) VALUES (1, ?1)
                 ON CONFLICT (id) DO UPDATE SET path = excluded.path",
                [parent.to_string_lossy()],
            )
            .map(drop)
            .map_err(err("keeping the folder last cloned into"))
    }

    fn set_folded_group(&self, key: &str, folded: bool) -> Result<(), PortError> {
        let sql = if folded {
            "INSERT OR IGNORE INTO folded_groups (key) VALUES (?1)"
        } else {
            "DELETE FROM folded_groups WHERE key = ?1"
        };
        self.lock()
            .execute(sql, [key])
            .map(drop)
            .map_err(err("folding a group"))
    }

    fn remove_project(&self, id: ProjectId) -> Result<(), PortError> {
        const C: &str = "removing a project";
        let mut conn = self.lock();
        let tx = conn.transaction().map_err(err(C))?;
        let path: Option<String> = tx
            .query_row("SELECT path FROM projects WHERE id = ?1", [id.0], |r| {
                r.get(0)
            })
            .optional()
            .map_err(err(C))?;
        if let Some(path) = path {
            crate::bindings::unbind_inside(&tx, Path::new(&path))?;
        }
        // Its flows, conversations and entries go with it, and its own
        // members' folders (ON DELETE CASCADE).
        tx.execute("DELETE FROM projects WHERE id = ?1", [id.0])
            .map_err(err(C))?;
        tx.commit().map_err(err(C))
    }

    fn bindings(&self) -> Result<Vec<leon_domain::Binding>, PortError> {
        crate::bindings::all(&self.lock())
    }

    fn bind(&self, binding: &leon_domain::Binding) -> Result<(), PortError> {
        crate::bindings::bind(&self.lock(), binding)
    }

    fn unbind(&self, workspace: ProjectId, member: &str) -> Result<(), PortError> {
        crate::bindings::unbind(&self.lock(), workspace, member)
    }

    fn delete_flow(&self, id: FlowId) -> Result<(), PortError> {
        self.lock()
            .execute("DELETE FROM flows WHERE id = ?1", [id.0])
            .map(drop)
            .map_err(err("deleting a flow"))
    }

    fn create_conversation(&self, new: &NewConversation) -> Result<Conversation, PortError> {
        const C: &str = "creating a conversation";
        let mut conn = self.lock();
        let tx = conn.transaction().map_err(err(C))?;
        let id = next_id(&tx, "conversation").map_err(err(C))?;
        let s = &new.settings;
        tx.execute(
            "INSERT INTO conversations (id, flow_id, started_by, continues, backend, agent, model, effort, permission, working_dir)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                id,
                new.flow.0,
                new.started_by.map(|id| id.0),
                new.continues.map(|id| id.0),
                s.backend.id(),
                s.agent,
                s.model,
                s.effort,
                s.permission,
                path_text(&new.working_dir)
            ],
        )
        .map_err(err(C))?;
        tx.commit().map_err(err(C))?;
        Ok(Conversation {
            id: ConversationId(id),
            flow: new.flow,
            started_by: new.started_by,
            continues: new.continues,
            settings: new.settings.clone(),
            working_dir: new.working_dir.clone(),
            cli_session: None,
            unread: false,
            folder: None,
            tab_closed: false,
            failed: false,
            stopped: false,
        })
    }

    fn delete_conversation(&self, id: ConversationId) -> Result<(), PortError> {
        self.lock()
            .execute("DELETE FROM conversations WHERE id = ?1", [id.0])
            .map(drop)
            .map_err(err("rolling back a conversation"))
    }

    fn update_conversation(&self, a: &Conversation) -> Result<(), PortError> {
        let s = &a.settings;
        self.lock()
            .execute(
                "UPDATE conversations SET backend = ?2, agent = ?3, model = ?4, effort = ?5, permission = ?6,
                 working_dir = ?7, cli_session = ?8, unread = ?9, folder = ?10, tab_closed = ?11,
                 failed = ?12, stopped = ?13
                 WHERE id = ?1",
                params![
                    a.id.0,
                    s.backend.id(),
                    s.agent,
                    s.model,
                    s.effort,
                    s.permission,
                    path_text(&a.working_dir),
                    a.cli_session,
                    a.unread,
                    a.folder.as_deref().map(path_text),
                    a.tab_closed,
                    a.failed,
                    a.stopped
                ],
            )
            .map(drop)
            .map_err(err("saving a conversation"))
    }

    fn append_entry(
        &self,
        conversation: ConversationId,
        entry: &TimedEntry,
    ) -> Result<(), PortError> {
        const C: &str = "saving a transcript entry";
        let json = serde_json::to_string(&entry.entry).map_err(|e| PortError::new(C, e))?;
        let conn = self.lock();
        let next: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(seq), 0) + 1 FROM entries WHERE conversation_id = ?1",
                [conversation.0],
                |r| r.get(0),
            )
            .map_err(err(C))?;
        conn.execute(
            "INSERT INTO entries (conversation_id, seq, at, entry) VALUES (?1, ?2, ?3, ?4)",
            params![conversation.0, next, entry.at, json],
        )
        .map(drop)
        .map_err(err(C))
    }

    fn replace_entries(
        &self,
        conversation: ConversationId,
        entries: &[TimedEntry],
    ) -> Result<(), PortError> {
        const C: &str = "rewriting a transcript";
        let mut conn = self.lock();
        let tx = conn.transaction().map_err(err(C))?;
        tx.execute(
            "DELETE FROM entries WHERE conversation_id = ?1",
            [conversation.0],
        )
        .map_err(err(C))?;
        for (seq, entry) in (1i64..).zip(entries) {
            let json = serde_json::to_string(&entry.entry).map_err(|e| PortError::new(C, e))?;
            tx.execute(
                "INSERT INTO entries (conversation_id, seq, at, entry) VALUES (?1, ?2, ?3, ?4)",
                params![conversation.0, seq, entry.at, json],
            )
            .map_err(err(C))?;
        }
        tx.commit().map_err(err(C))
    }

    fn entries(&self, conversation: ConversationId) -> Result<Vec<TimedEntry>, PortError> {
        const C: &str = "reading a transcript";
        let conn = self.lock();
        let mut stmt = conn
            .prepare_cached("SELECT at, entry FROM entries WHERE conversation_id = ?1 ORDER BY seq")
            .map_err(err(C))?;
        let rows = stmt
            .query_map([conversation.0], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(err(C))?;
        let mut out = Vec::new();
        for row in rows {
            let (at, json) = row.map_err(err(C))?;
            // An entry written by a newer Leon is skipped rather than failing
            // the whole transcript.
            if let Ok(entry) = serde_json::from_str(&json) {
                out.push(TimedEntry { at, entry });
            }
        }
        Ok(out)
    }
}

impl Store {
    /// Whether a flow exists (used by tests and checks).
    #[cfg(test)]
    fn has_flow(&self, id: FlowId) -> bool {
        self.lock()
            .query_row("SELECT 1 FROM flows WHERE id = ?1", [id.0], |_| Ok(()))
            .optional()
            .ok()
            .flatten()
            .is_some()
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use leon_core::ports::{NewConversation, Sent, Storage, Waiting, WaitingFor};
    use leon_domain::{
        BackendKind, ConversationSettings, DiffTab, Entry, GhRef, LinkAfter, Reviewed, TimedEntry,
    };

    use crate::Store;

    fn settings() -> ConversationSettings {
        ConversationSettings {
            backend: BackendKind::Codex,
            agent: Some("planner".into()),
            model: None,
            effort: Some("high".into()),
            permission: "never ask".into(),
        }
    }

    #[test]
    fn projects_are_unique_by_path() {
        let store = Store::open_in_memory().unwrap();
        store.add_project("web", Path::new("/code/web"), 1).unwrap();
        store.add_project("Api", Path::new("/code/api"), 2).unwrap();
        let again = store
            .add_project("other name", Path::new("/code/web"), 3)
            .unwrap();
        assert_eq!(again.name, "web");
        let names: Vec<_> = store
            .list_projects()
            .unwrap()
            .into_iter()
            .map(|p| p.name)
            .collect();
        // In the order added; the user orders them by dragging (NAV-2).
        assert_eq!(names, ["web", "Api"]);
        store.set_project_collapsed(again.id, true).unwrap();
        let folded: Vec<_> = store
            .list_projects()
            .unwrap()
            .into_iter()
            .map(|p| p.collapsed)
            .collect();
        assert_eq!(folded, [true, false]);
    }

    /// Which link waits for which is saved with the flow, in its order, and
    /// a new list replaces the old one (GH-10).
    #[test]
    fn marks_round_trip_with_their_flow() {
        let store = Store::open_in_memory().unwrap();
        let project = store.add_project("api", Path::new("/code/api"), 1).unwrap();
        let mut flow = store.create_flow(project.id, "Stack", 10).unwrap();
        let (pr, issue) = (GhRef::pull_request, GhRef::issue);
        flow.links = vec![issue("acme/api", 12), pr("acme/web", 7), pr("acme/web", 8)];
        flow.after = vec![
            LinkAfter {
                link: pr("acme/web", 8),
                after: pr("acme/web", 7),
            },
            LinkAfter {
                link: pr("acme/web", 8),
                after: issue("acme/api", 12),
            },
        ];
        store.update_flow(&flow).unwrap();
        assert_eq!(store.list_flows().unwrap(), vec![flow.clone()]);
        flow.after.truncate(1);
        store.update_flow(&flow).unwrap();
        assert_eq!(store.list_flows().unwrap(), vec![flow]);
    }

    #[test]
    fn flow_conversation_and_entries_round_trip() {
        let store = Store::open_in_memory().unwrap();
        let project = store.add_project("api", Path::new("/code/api"), 1).unwrap();
        let mut conv = store.create_flow(project.id, "Fix retry", 10).unwrap();
        let mut conversation = store
            .create_conversation(&NewConversation {
                flow: conv.id,
                started_by: None,
                continues: None,
                settings: settings(),
                working_dir: PathBuf::from("/code/api"),
            })
            .unwrap();
        conversation.cli_session = Some("thread-1".into());
        conversation.unread = true;
        conversation.folder = Some(PathBuf::from("/code/api/.worktrees/fix"));
        conversation.tab_closed = true;
        conversation.failed = true;
        conversation.stopped = true;
        store.update_conversation(&conversation).unwrap();
        conv.pinned = true;
        conv.map = true;
        conv.folders = vec![
            PathBuf::from("/code/api/.worktrees/fix"),
            PathBuf::from("/code/web/.worktrees/fix"),
        ];
        conv.links = vec![
            leon_domain::GhRef::issue("acme/api", 12),
            leon_domain::GhRef::pull_request("acme/web", 7),
        ];
        store.update_flow(&conv).unwrap();
        store
            .append_entry(
                conversation.id,
                &TimedEntry {
                    at: 11,
                    entry: Entry::User { text: "hi".into() },
                },
            )
            .unwrap();
        store
            .append_entry(
                conversation.id,
                &TimedEntry {
                    at: 12,
                    entry: Entry::Agent {
                        text: "hello".into(),
                    },
                },
            )
            .unwrap();
        store
            .append_entry(
                conversation.id,
                &TimedEntry {
                    at: 13,
                    entry: Entry::FromAgent {
                        from: conversation.id,
                        text: "done".into(),
                        answer: true,
                    },
                },
            )
            .unwrap();

        assert_eq!(store.list_flows().unwrap(), vec![conv.clone()]);
        assert_eq!(
            store.list_conversations().unwrap(),
            vec![conversation.clone()]
        );
        let entries = store.entries(conversation.id).unwrap();
        assert_eq!(entries.len(), 3);
        assert_eq!(
            entries[1].entry,
            Entry::Agent {
                text: "hello".into()
            }
        );
        assert_eq!(
            entries[2].entry,
            Entry::FromAgent {
                from: conversation.id,
                text: "done".into(),
                answer: true,
            }
        );

        store
            .replace_entries(conversation.id, &entries[..1])
            .unwrap();
        assert_eq!(
            store.entries(conversation.id).unwrap(),
            entries[..1].to_vec()
        );
        store.append_entry(conversation.id, &entries[2]).unwrap();
        assert_eq!(store.entries(conversation.id).unwrap().len(), 2);

        store.delete_flow(conv.id).unwrap();
        assert!(!store.has_flow(conv.id));
        assert_eq!(store.entries(conversation.id).unwrap(), Vec::new());
    }

    #[test]
    fn flow_and_conversation_ids_are_not_reused_after_deletion() {
        let store = Store::open_in_memory().unwrap();
        let project = store.add_project("api", Path::new("/code/api"), 1).unwrap();
        let new_conversation = |flow| NewConversation {
            flow,
            started_by: None,
            continues: None,
            settings: settings(),
            working_dir: PathBuf::from("/code/api"),
        };

        let first = store.create_flow(project.id, "First", 1).unwrap();
        let first_conversation = store
            .create_conversation(&new_conversation(first.id))
            .unwrap();
        let highest = store.create_flow(project.id, "Highest", 2).unwrap();
        let highest_conversation = store
            .create_conversation(&new_conversation(highest.id))
            .unwrap();
        store.delete_flow(highest.id).unwrap();

        let replacement = store.create_flow(project.id, "Replacement", 3).unwrap();
        let replacement_conversation = store
            .create_conversation(&new_conversation(replacement.id))
            .unwrap();
        assert!(replacement.id.0 > highest.id.0);
        assert!(replacement_conversation.id.0 > highest_conversation.id.0);

        store.delete_flow(first.id).unwrap();
        store.delete_flow(replacement.id).unwrap();
        let after_all_deleted = store.create_flow(project.id, "After all", 4).unwrap();
        let after_all_deleted_conversation = store
            .create_conversation(&new_conversation(after_all_deleted.id))
            .unwrap();
        assert!(after_all_deleted.id.0 > replacement.id.0);
        assert!(after_all_deleted_conversation.id.0 > replacement_conversation.id.0);
        assert!(first_conversation.id.0 < highest_conversation.id.0);
    }

    #[test]
    fn flow_and_conversation_id_high_water_marks_survive_reopening() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.db");
        let new_conversation = |flow| NewConversation {
            flow,
            started_by: None,
            continues: None,
            settings: settings(),
            working_dir: PathBuf::from("/code/api"),
        };
        let (project_id, first_flow_id, first_conversation_id) = {
            let store = Store::open(&path).unwrap();
            let project = store.add_project("api", Path::new("/code/api"), 1).unwrap();
            let flow = store.create_flow(project.id, "First", 1).unwrap();
            let conversation = store
                .create_conversation(&new_conversation(flow.id))
                .unwrap();
            store.delete_flow(flow.id).unwrap();
            (project.id, flow.id, conversation.id)
        };

        let (second_flow_id, second_conversation_id) = {
            let store = Store::open(&path).unwrap();
            let flow = store.create_flow(project_id, "Second", 2).unwrap();
            let conversation = store
                .create_conversation(&new_conversation(flow.id))
                .unwrap();
            assert!(flow.id.0 > first_flow_id.0);
            assert!(conversation.id.0 > first_conversation_id.0);
            store.delete_flow(flow.id).unwrap();
            (flow.id, conversation.id)
        };

        let store = Store::open(&path).unwrap();
        let flow = store.create_flow(project_id, "Third", 3).unwrap();
        let conversation = store
            .create_conversation(&new_conversation(flow.id))
            .unwrap();
        assert!(flow.id.0 > second_flow_id.0);
        assert!(conversation.id.0 > second_conversation_id.0);
    }

    /// Who started a conversation and whose work it carries on are saved
    /// with it (FLOW-4).
    #[test]
    fn a_conversation_keeps_whose_work_it_carries_on() {
        let store = Store::open_in_memory().unwrap();
        let project = store.add_project("api", Path::new("/code/api"), 1).unwrap();
        let flow = store.create_flow(project.id, "Fix", 2).unwrap();
        let new = |started_by, continues| NewConversation {
            flow: flow.id,
            started_by,
            continues,
            settings: settings(),
            working_dir: PathBuf::from("/code/api"),
        };
        let planner = store.create_conversation(&new(None, None)).unwrap();
        let helper = store
            .create_conversation(&new(Some(planner.id), None))
            .unwrap();
        let coder = store
            .create_conversation(&new(Some(planner.id), Some(helper.id)))
            .unwrap();
        assert_eq!(coder.continues, Some(helper.id));
        assert_eq!(
            store.list_conversations().unwrap(),
            vec![planner, helper, coder]
        );
    }

    #[test]
    fn removing_a_project_removes_its_flows_not_others() {
        let store = Store::open_in_memory().unwrap();
        let api = store.add_project("api", Path::new("/code/api"), 1).unwrap();
        let web = store.add_project("web", Path::new("/code/web"), 1).unwrap();
        let gone = store.create_flow(api.id, "Fix", 2).unwrap();
        let kept = store.create_flow(web.id, "Keep", 2).unwrap();
        let conversation = store
            .create_conversation(&NewConversation {
                flow: gone.id,
                started_by: None,
                continues: None,
                settings: settings(),
                working_dir: PathBuf::from("/code/api"),
            })
            .unwrap();
        let entry = TimedEntry {
            at: 3,
            entry: Entry::User { text: "hi".into() },
        };
        store.append_entry(conversation.id, &entry).unwrap();

        store.remove_project(api.id).unwrap();
        let names: Vec<_> = store
            .list_projects()
            .unwrap()
            .into_iter()
            .map(|p| p.name)
            .collect();
        assert_eq!(names, ["web"]);
        assert!(!store.has_flow(gone.id));
        assert!(store.has_flow(kept.id));
        assert_eq!(store.entries(conversation.id).unwrap(), Vec::new());
    }

    #[test]
    fn the_game_s_best_is_kept() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(store.game_best().unwrap(), 0);
        store.save_game_best(14).unwrap();
        store.save_game_best(17).unwrap();
        assert_eq!(store.game_best().unwrap(), 17);
    }

    /// Migration 28: the folder last cloned into, one row (HOST-3).
    #[test]
    fn the_folder_last_cloned_into_is_kept() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(store.clone_parent().unwrap(), None);
        store.save_clone_parent(Path::new("/src")).unwrap();
        store.save_clone_parent(Path::new("/work/repos")).unwrap();
        assert_eq!(
            store.clone_parent().unwrap(),
            Some(PathBuf::from("/work/repos"))
        );
    }

    #[test]
    fn folded_groups_are_kept() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(store.folded_groups().unwrap(), Vec::<String>::new());
        store.set_folded_group("In review", true).unwrap();
        store.set_folded_group("repo:acme/web", true).unwrap();
        store.set_folded_group("In review", true).unwrap();
        store.set_folded_group("repo:acme/web", false).unwrap();
        assert_eq!(store.folded_groups().unwrap(), ["In review"]);
    }

    #[test]
    fn data_survives_reopening_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.db");
        Store::open(&path)
            .unwrap()
            .add_project("api", Path::new("/code/api"), 1)
            .unwrap();
        assert_eq!(
            Store::open(&path).unwrap().list_projects().unwrap().len(),
            1
        );
    }

    /// A restart keeps a conversation tree and all of its related state; deleting
    /// one flow leaves another flow and its data untouched (FLOW-1, I30, GIT-8).
    #[test]
    fn a_real_database_keeps_related_state_and_isolates_deleted_flow() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.db");
        let store = Store::open(&path).unwrap();
        let api = store.add_project("api", Path::new("/code/api"), 1).unwrap();
        let web = store.add_project("web", Path::new("/code/web"), 2).unwrap();
        let api_flow = store.create_flow(api.id, "Ship", 3).unwrap();
        let web_flow = store.create_flow(web.id, "Docs", 4).unwrap();
        let new = |flow, started_by, working_dir| NewConversation {
            flow,
            started_by,
            continues: None,
            settings: settings(),
            working_dir: PathBuf::from(working_dir),
        };
        let planner = store
            .create_conversation(&new(api_flow.id, None, "/code/api"))
            .unwrap();
        let coder = store
            .create_conversation(&new(api_flow.id, Some(planner.id), "/code/api"))
            .unwrap();
        let web_agent = store
            .create_conversation(&new(web_flow.id, None, "/code/web"))
            .unwrap();
        let entry = TimedEntry {
            at: 10,
            entry: Entry::Agent {
                text: "Docs are ready".into(),
            },
        };
        store.append_entry(coder.id, &entry).unwrap();

        let waiting = WaitingFor {
            queued: vec![(
                "Also update the changelog".into(),
                vec![PathBuf::from("/data/changelog.png")],
            )],
            inbox: vec![Waiting {
                from: planner.id,
                text: "Review the docs".into(),
                sent: Sent::Request,
            }],
        };
        store.save_waiting(coder.id, &waiting).unwrap();
        store
            .add_todo(api_flow.id, ("After review", "Publish"), Some(coder.id), 20)
            .unwrap();
        let web_todo = store
            .add_todo(web_flow.id, ("Tomorrow", "Publish docs"), None, 21)
            .unwrap();
        let mark = Reviewed {
            folder: PathBuf::from("/code/api"),
            tab: DiffTab::Changes,
            path: "src/lib.rs".into(),
            fingerprint: 42,
        };
        store.set_reviewed(&mark, true).unwrap();
        drop(store);

        let store = Store::open(&path).unwrap();
        let coder_id = coder.id;
        assert_eq!(
            store.list_conversations().unwrap(),
            [planner, coder, web_agent.clone()]
        );
        assert_eq!(store.entries(coder_id).unwrap(), [entry]);
        assert_eq!(store.waiting().unwrap(), [(coder_id, waiting)]);
        assert_eq!(store.todos().unwrap().len(), 2);
        assert_eq!(store.reviewed_files().unwrap(), std::slice::from_ref(&mark));

        store.delete_flow(api_flow.id).unwrap();
        drop(store);
        let store = Store::open(&path).unwrap();
        assert_eq!(store.list_flows().unwrap(), [web_flow]);
        assert_eq!(store.list_conversations().unwrap(), [web_agent]);
        assert_eq!(store.entries(coder_id).unwrap(), []);
        assert_eq!(store.waiting().unwrap(), []);
        assert_eq!(store.todos().unwrap(), [web_todo]);
        // Review marks belong to a folder, independently of its flows.
        assert_eq!(store.reviewed_files().unwrap(), [mark]);
    }

    /// Projects come in the order the user put them, kept across restarts;
    /// a new one comes last (NAV-2).
    #[test]
    fn projects_keep_the_order_given() {
        let store = Store::open_in_memory().unwrap();
        let web = store.add_project("web", Path::new("/code/web"), 0).unwrap();
        let api = store.add_project("api", Path::new("/code/api"), 0).unwrap();
        let names = |store: &Store| -> Vec<String> {
            store
                .list_projects()
                .unwrap()
                .into_iter()
                .map(|p| p.name)
                .collect()
        };
        assert_eq!(names(&store), ["web", "api"]);
        store.set_project_order(&[api.id, web.id]).unwrap();
        assert_eq!(names(&store), ["api", "web"]);
        store
            .add_project("docs", Path::new("/code/docs"), 0)
            .unwrap();
        assert_eq!(names(&store), ["api", "web", "docs"]);
    }

    /// The To do page's flows keep the order the user gave them across
    /// restarts; saving a flow leaves it (TODO-3).
    #[test]
    fn the_to_do_page_order_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.db");
        let store = Store::open(&path).unwrap();
        let project = store.add_project("api", Path::new("/code/api"), 1).unwrap();
        let mut first = store.create_flow(project.id, "First", 1).unwrap();
        let second = store.create_flow(project.id, "Second", 2).unwrap();
        for flow in [&first, &second] {
            store.add_todo(flow.id, ("", "Merge"), None, 3).unwrap();
        }
        store.set_todo_order(&[second.id, first.id]).unwrap();
        first.title = "First, renamed".into();
        store.update_flow(&first).unwrap();
        drop(store);
        let store = Store::open(&path).unwrap();
        let shown = leon_domain::todo_flows(&store.list_flows().unwrap(), &store.todos().unwrap());
        assert_eq!(shown, [second.id, first.id]);
    }

    /// When a flow was archived is kept across restarts, and cleared when
    /// it leaves the archive (NAV-8).
    #[test]
    fn the_archive_time_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.db");
        let store = Store::open(&path).unwrap();
        let project = store.add_project("api", Path::new("/code/api"), 1).unwrap();
        let mut flow = store.create_flow(project.id, "Fix", 1).unwrap();
        flow.archived = Some(42);
        store.update_flow(&flow).unwrap();
        drop(store);
        let store = Store::open(&path).unwrap();
        assert_eq!(store.list_flows().unwrap()[0].archived, Some(42));
        flow.archived = None;
        store.update_flow(&flow).unwrap();
        assert_eq!(store.list_flows().unwrap()[0].archived, None);
    }
}
