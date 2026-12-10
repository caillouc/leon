//! Schema migrations, tracked with SQLite's `user_version`.
//!
//! Append only: never edit a migration that has shipped; add a new one.

use rusqlite::Connection;

use crate::StoreError;

/// Migration `n` (1-based) brings the schema from version `n - 1` to `n`.
const MIGRATIONS: &[&str] = &[
    // 1: projects (NAV-2).
    "CREATE TABLE projects (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL,
        path TEXT NOT NULL UNIQUE,
        added_at INTEGER NOT NULL
    ) STRICT;",
    // 2: flows, conversations and their transcripts (P5).
    "CREATE TABLE conversations (
        id INTEGER PRIMARY KEY,
        project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        title TEXT NOT NULL,
        pinned INTEGER NOT NULL DEFAULT 0,
        archived INTEGER NOT NULL DEFAULT 0,
        unread INTEGER NOT NULL DEFAULT 0,
        updated_at INTEGER NOT NULL
    ) STRICT;
    CREATE TABLE agent_sessions (
        id INTEGER PRIMARY KEY,
        conversation_id INTEGER NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
        started_by INTEGER REFERENCES agent_sessions(id) ON DELETE SET NULL,
        backend TEXT NOT NULL,
        agent TEXT,
        model TEXT,
        effort TEXT,
        permission TEXT NOT NULL,
        working_dir TEXT NOT NULL,
        cli_session TEXT
    ) STRICT;
    CREATE TABLE entries (
        session_id INTEGER NOT NULL REFERENCES agent_sessions(id) ON DELETE CASCADE,
        seq INTEGER NOT NULL,
        at INTEGER NOT NULL,
        entry TEXT NOT NULL,
        PRIMARY KEY (session_id, seq)
    ) STRICT;",
    // 3: the folder a flow moved to (D3, P10).
    "ALTER TABLE conversations ADD COLUMN working_dir TEXT;",
    // 4: projects folded in the left pane (NAV-2).
    "ALTER TABLE projects ADD COLUMN collapsed INTEGER NOT NULL DEFAULT 0;",
    // 5: the issue a flow was started for, `owner/name#12` (GH-2).
    "ALTER TABLE conversations ADD COLUMN issue TEXT;",
    // 6: groups folded in the GitHub lists: board columns, repositories (GH-2,
    // GH-3).
    "CREATE TABLE folded_groups (key TEXT PRIMARY KEY) STRICT;",
    // 7: every folder a flow works in, a JSON array of paths, instead
    // of one (CTX-2).
    "ALTER TABLE conversations ADD COLUMN folders TEXT NOT NULL DEFAULT '[]';
    UPDATE conversations SET folders = json_array(working_dir) WHERE working_dir IS NOT NULL;
    ALTER TABLE conversations DROP COLUMN working_dir;",
    // 8: which conversation's answer is not read yet (NAV-4, FLOW-4).
    "ALTER TABLE agent_sessions ADD COLUMN unread INTEGER NOT NULL DEFAULT 0;",
    // 9: the tables take the app's words (D8): a left-pane entry is a flow,
    // an agent's own conversation in it a conversation. Renaming keeps the
    // rows and points the foreign keys at the new names.
    "ALTER TABLE conversations RENAME TO flows;
    ALTER TABLE agent_sessions RENAME COLUMN conversation_id TO flow_id;
    ALTER TABLE agent_sessions RENAME TO conversations;
    ALTER TABLE entries RENAME COLUMN session_id TO conversation_id;",
    // 10: every issue and pull request linked to a flow, in the order they
    // were linked, instead of only the issue it was started for (CTX-2).
    "CREATE TABLE flow_links (
        flow_id INTEGER NOT NULL REFERENCES flows(id) ON DELETE CASCADE,
        kind TEXT NOT NULL,
        repo TEXT NOT NULL,
        number INTEGER NOT NULL,
        PRIMARY KEY (flow_id, kind, repo, number)
    ) STRICT;
    INSERT INTO flow_links (flow_id, kind, repo, number)
      SELECT id, 'issue', substr(issue, 1, instr(issue, '#') - 1),
             CAST(substr(issue, instr(issue, '#') + 1) AS INTEGER)
      FROM flows WHERE instr(issue, '#') > 1 ORDER BY id;
    ALTER TABLE flows DROP COLUMN issue;",
    // 11: the folder each conversation works in, so the right pane shows
    // only the worktrees an agent works in, across restarts (CTX-2, I20).
    "ALTER TABLE conversations ADD COLUMN folder TEXT;",
    // 12: each project's place in the left pane, which the user changes by
    // dragging (NAV-2, I25); first the order they showed in, by name.
    "ALTER TABLE projects ADD COLUMN position INTEGER NOT NULL DEFAULT 0;
    UPDATE projects SET position = (
      SELECT COUNT(*) FROM projects AS other
      WHERE other.name < projects.name COLLATE NOCASE
         OR (other.name = projects.name COLLATE NOCASE AND other.id < projects.id)
    );",
    // 13: a flow's to-dos, added by the user or an agent (TODO-1).
    "CREATE TABLE todos (
        id INTEGER PRIMARY KEY,
        flow_id INTEGER NOT NULL REFERENCES flows(id) ON DELETE CASCADE,
        text TEXT NOT NULL,
        done INTEGER NOT NULL DEFAULT 0,
        added_by INTEGER REFERENCES conversations(id) ON DELETE SET NULL,
        added_at INTEGER NOT NULL
    ) STRICT;",
    // 14: what a to-do waits for, its "when" (its "what" is `text`) (TODO-1).
    "ALTER TABLE todos ADD COLUMN waits_for TEXT NOT NULL DEFAULT '';",
    // 15: each flow's group's place on the To do page, which the user
    // changes by dragging (TODO-3); first the order it showed in, the most
    // recent first.
    "ALTER TABLE flows ADD COLUMN todo_position INTEGER NOT NULL DEFAULT 0;
    UPDATE flows SET todo_position = (
      SELECT COUNT(*) FROM flows AS other
      WHERE other.updated_at > flows.updated_at
         OR (other.updated_at = flows.updated_at AND other.id > flows.id)
    );",
    // 16: when each flow was archived (NAV-8), so Leon deletes it a month
    // later; one archived before is counted from now, never at once.
    "ALTER TABLE flows ADD COLUMN archived_at INTEGER;
    UPDATE flows SET archived_at = CAST(strftime('%s', 'now') AS INTEGER) * 1000
    WHERE archived = 1;",
    // 17: what each CLI last said of its plan (DOCTOR-2, USE-1), shown
    // after a restart until it says again: its windows as JSON, its
    // credits, when.
    "CREATE TABLE plan_usage (
        backend TEXT PRIMARY KEY,
        windows TEXT NOT NULL,
        credits TEXT,
        at INTEGER NOT NULL
    ) STRICT;",
    // 18: the conversations whose tab the user closed (FLOW-3).
    "ALTER TABLE conversations ADD COLUMN tab_closed INTEGER NOT NULL DEFAULT 0;",
    // 19: the messages waiting for a conversation's turn to end, so a
    // restart loses none (I30): the user's queued ones (`from_id` NULL,
    // their images' files as JSON), then other conversations', in order.
    "CREATE TABLE waiting_messages (
        conversation_id INTEGER NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
        position INTEGER NOT NULL,
        from_id INTEGER REFERENCES conversations(id) ON DELETE CASCADE,
        kind TEXT NOT NULL,
        text TEXT NOT NULL,
        images TEXT NOT NULL DEFAULT '[]',
        PRIMARY KEY (conversation_id, position)
    ) STRICT;",
    // 20: whether a conversation's last turn failed, so it shows its error
    // after a restart; for the conversations saved before, from their
    // transcript: an error after the last message sent to them.
    "ALTER TABLE conversations ADD COLUMN failed INTEGER NOT NULL DEFAULT 0;
    UPDATE conversations SET failed = 1 WHERE (
      SELECT json_extract(e.entry, '$.kind') FROM entries e
      WHERE e.conversation_id = conversations.id
        AND json_extract(e.entry, '$.kind') IN ('user', 'from_agent', 'for_you', 'error')
      ORDER BY e.seq DESC LIMIT 1
    ) = 'error';",
    // 21: the conversation whose work a conversation carries on, as the
    // agent that started it said (I33); none for those saved before.
    "ALTER TABLE conversations ADD COLUMN continues INTEGER
        REFERENCES conversations(id) ON DELETE SET NULL;",
    // 22: the files marked reviewed in a diff, per folder and tab, with a
    // fingerprint of their diff then, in hexadecimal (I34).
    "CREATE TABLE reviewed_files (
        folder TEXT NOT NULL,
        tab TEXT NOT NULL,
        path TEXT NOT NULL,
        fingerprint TEXT NOT NULL,
        PRIMARY KEY (folder, tab, path)
    ) STRICT;",
    // 23: which of a flow's links must be done before which, as its agents
    // marked them (GH-10), in the order given; a link's marks go with it.
    "CREATE TABLE link_after (
        flow_id INTEGER NOT NULL,
        kind TEXT NOT NULL,
        repo TEXT NOT NULL,
        number INTEGER NOT NULL,
        after_kind TEXT NOT NULL,
        after_repo TEXT NOT NULL,
        after_number INTEGER NOT NULL,
        PRIMARY KEY (flow_id, kind, repo, number, after_kind, after_repo, after_number),
        FOREIGN KEY (flow_id, kind, repo, number)
          REFERENCES flow_links (flow_id, kind, repo, number) ON DELETE CASCADE,
        FOREIGN KEY (flow_id, after_kind, after_repo, after_number)
          REFERENCES flow_links (flow_id, kind, repo, number) ON DELETE CASCADE
    ) STRICT;",
    // 24: a pull request only waits for pull requests, an issue for issues
    // (GH-10): the marks between kinds saved before go.
    "DELETE FROM link_after WHERE kind <> after_kind;",
    // 25: the game's best streak of flags (GAME-1), one row.
    "CREATE TABLE game (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        best INTEGER NOT NULL
    ) STRICT;",
    // 26: high-water marks keep flow and conversation ids stable after a
    // delete, including when the database is reopened (NAV-8, CONV-1).
    "CREATE TABLE id_sequences (
        entity TEXT PRIMARY KEY,
        next_id INTEGER NOT NULL CHECK (next_id > 0)
    ) STRICT;
    INSERT INTO id_sequences (entity, next_id)
      SELECT 'flow', COALESCE(MAX(id), 0) + 1 FROM flows;
    INSERT INTO id_sequences (entity, next_id)
      SELECT 'conversation', COALESCE(MAX(id), 0) + 1 FROM conversations;",
    // 27: whether the user stopped a conversation's turn, so what waits for
    // it stays held after a restart until the user writes to it (CONV-6).
    "ALTER TABLE conversations ADD COLUMN stopped INTEGER NOT NULL DEFAULT 0;",
    // 28: which folder each member of a Project workspace is on this
    // machine (PW-3); a Project workspace's go with it.
    "CREATE TABLE member_folders (
        workspace_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        member TEXT NOT NULL,
        folder TEXT NOT NULL,
        PRIMARY KEY (workspace_id, member)
    ) STRICT;",
    // 29: a flow's agents were given a Project workspace's map (PW-9),
    // which its stats count (USE-2).
    "ALTER TABLE flows ADD COLUMN map INTEGER NOT NULL DEFAULT 0;",
    // 30: the folder repositories were last cloned into, offered again
    // (HOST-3), one row.
    "CREATE TABLE clone_parent (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        path TEXT NOT NULL
    ) STRICT;",
    // 31: what each flow of a Project workspace noted, where Leon kept it
    // (the line it added, or the whole file it wrote), and whether the user
    // undid it (PW-14); a flow's go with it.
    "CREATE TABLE noted (
        id INTEGER PRIMARY KEY,
        flow_id INTEGER NOT NULL REFERENCES flows(id) ON DELETE CASCADE,
        kind TEXT NOT NULL,
        line TEXT NOT NULL,
        file TEXT NOT NULL,
        written TEXT,
        text TEXT,
        noted_at INTEGER NOT NULL,
        undone INTEGER NOT NULL DEFAULT 0
    ) STRICT;",
    // 32: the questions a conversation's agent asked the user, waiting for
    // answers (CONV-25), by their number in its call; a conversation's go
    // with it.
    "CREATE TABLE asked_questions (
        conversation_id INTEGER NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
        number INTEGER NOT NULL,
        title TEXT NOT NULL,
        context TEXT,
        choices TEXT NOT NULL DEFAULT '[]',
        PRIMARY KEY (conversation_id, number)
    ) STRICT;",
];

/// Latest schema version this build knows.
pub(crate) fn latest() -> u32 {
    u32::try_from(MIGRATIONS.len()).unwrap_or(u32::MAX)
}

pub(crate) fn version(conn: &Connection) -> Result<u32, StoreError> {
    Ok(conn.pragma_query_value(None, "user_version", |row| row.get(0))?)
}

/// Applies every missing migration, each in its own transaction.
pub(crate) fn run(conn: &mut Connection) -> Result<(), StoreError> {
    let found = version(conn)?;
    let known = latest();
    if found > known {
        return Err(StoreError::TooNew { found, known });
    }
    for (version, sql) in (1u32..)
        .zip(MIGRATIONS)
        .filter(|(version, _)| *version > found)
    {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::{MIGRATIONS, latest, run, version};
    use crate::StoreError;

    /// Renaming the tables keeps every row and the cascades: deleting a
    /// flow still deletes its conversations and their entries.
    #[test]
    fn tables_take_the_new_names_and_keep_their_rows() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        for sql in &MIGRATIONS[..8] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 8).unwrap();
        conn.execute_batch(
            "INSERT INTO projects (id, name, path, added_at) VALUES (1, 'api', '/code/api', 0);
             INSERT INTO conversations (id, project_id, title, updated_at) VALUES (1, 1, 'Fix', 0);
             INSERT INTO agent_sessions (id, conversation_id, backend, permission, working_dir)
               VALUES (1, 1, 'codex', 'auto', '/code/api');
             INSERT INTO entries (session_id, seq, at, entry) VALUES (1, 1, 0, '{}');",
        )
        .unwrap();
        run(&mut conn).unwrap();
        let count = |sql: &str| -> i64 { conn.query_row(sql, [], |row| row.get(0)).unwrap() };
        assert_eq!(count("SELECT COUNT(*) FROM flows WHERE title = 'Fix'"), 1);
        assert_eq!(
            count("SELECT COUNT(*) FROM conversations WHERE flow_id = 1"),
            1
        );
        assert_eq!(
            count("SELECT COUNT(*) FROM entries WHERE conversation_id = 1"),
            1
        );
        conn.execute("DELETE FROM flows WHERE id = 1", []).unwrap();
        assert_eq!(count("SELECT COUNT(*) FROM conversations"), 0);
        assert_eq!(count("SELECT COUNT(*) FROM entries"), 0);
    }

    #[test]
    fn a_flows_folder_becomes_its_first_folder() {
        let mut conn = Connection::open_in_memory().unwrap();
        for sql in &MIGRATIONS[..6] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 6).unwrap();
        conn.execute_batch(
            "INSERT INTO projects (id, name, path, added_at) VALUES (1, 'api', '/code/api', 0);
             INSERT INTO conversations (id, project_id, title, updated_at, working_dir)
               VALUES (1, 1, 'moved', 0, '/code/api/.worktrees/fix'), (2, 1, 'stayed', 0, NULL);",
        )
        .unwrap();
        run(&mut conn).unwrap();
        let folders: Vec<String> = conn
            .prepare("SELECT folders FROM flows ORDER BY id")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(folders, [r#"["/code/api/.worktrees/fix"]"#, "[]"]);
    }

    /// The issue a flow was started for becomes its first link; the flow
    /// and its links go together.
    #[test]
    fn a_flows_issue_becomes_its_first_link() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        for sql in &MIGRATIONS[..9] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 9).unwrap();
        conn.execute_batch(
            "INSERT INTO projects (id, name, path, added_at) VALUES (1, 'api', '/code/api', 0);
             INSERT INTO flows (id, project_id, title, updated_at, issue)
               VALUES (1, 1, 'from an issue', 0, 'acme/api#12'), (2, 1, 'plain', 0, NULL);",
        )
        .unwrap();
        run(&mut conn).unwrap();
        let links: Vec<(i64, String, String, i64)> = conn
            .prepare("SELECT flow_id, kind, repo, number FROM flow_links")
            .unwrap()
            .query_map([], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(links, [(1, "issue".into(), "acme/api".into(), 12)]);
        conn.execute("DELETE FROM flows WHERE id = 1", []).unwrap();
        let left: i64 = conn
            .query_row("SELECT COUNT(*) FROM flow_links", [], |row| row.get(0))
            .unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn fresh_database_reaches_latest() {
        let mut conn = Connection::open_in_memory().unwrap();
        run(&mut conn).unwrap();
        assert_eq!(version(&conn).unwrap(), latest());
    }

    #[test]
    fn id_sequences_start_after_existing_rows_when_upgrading() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        for sql in &MIGRATIONS[..25] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 25).unwrap();
        conn.execute_batch(
            "INSERT INTO projects (id, name, path, added_at) VALUES (7, 'api', '/code/api', 0);
             INSERT INTO flows (id, project_id, title, updated_at) VALUES (41, 7, 'Fix', 0);
             INSERT INTO conversations (id, flow_id, backend, permission, working_dir)
               VALUES (83, 41, 'codex', 'auto', '/code/api');",
        )
        .unwrap();
        run(&mut conn).unwrap();
        let next: Vec<(String, i64)> = conn
            .prepare("SELECT entity, next_id FROM id_sequences ORDER BY entity")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(next, [("conversation".into(), 84), ("flow".into(), 42)]);
    }

    #[test]
    fn running_twice_is_harmless() {
        let mut conn = Connection::open_in_memory().unwrap();
        run(&mut conn).unwrap();
        run(&mut conn).unwrap();
        assert_eq!(version(&conn).unwrap(), latest());
    }

    #[test]
    fn newer_database_is_refused() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "user_version", latest() + 1)
            .unwrap();
        assert!(matches!(run(&mut conn), Err(StoreError::TooNew { .. })));
    }

    /// A conversation saved before whose last turn failed is marked
    /// failed; one written to since, or that ended well, is not.
    #[test]
    fn conversations_that_failed_are_marked() {
        let mut conn = Connection::open_in_memory().unwrap();
        for sql in &MIGRATIONS[..19] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 19).unwrap();
        conn.execute_batch(
            r#"INSERT INTO projects (id, name, path, added_at) VALUES (1, 'api', '/code/api', 0);
            INSERT INTO flows (id, project_id, title, updated_at) VALUES (1, 1, 'Fix', 0);
            INSERT INTO conversations (id, flow_id, backend, permission, working_dir) VALUES
              (1, 1, 'claude', 'auto', '/code/api'),
              (2, 1, 'claude', 'auto', '/code/api'),
              (3, 1, 'claude', 'auto', '/code/api');
            INSERT INTO entries (conversation_id, seq, at, entry) VALUES
              (1, 1, 0, '{"kind":"user","text":"go"}'),
              (1, 2, 0, '{"kind":"error","text":"boom"}'),
              (1, 3, 0, '{"kind":"turn_end","usage":null}'),
              (2, 1, 0, '{"kind":"error","text":"boom"}'),
              (2, 2, 0, '{"kind":"user","text":"again"}'),
              (3, 1, 0, '{"kind":"user","text":"go"}'),
              (3, 2, 0, '{"kind":"turn_end","usage":null}');"#,
        )
        .unwrap();
        run(&mut conn).unwrap();
        let failed: Vec<i64> = conn
            .prepare("SELECT id FROM conversations WHERE failed = 1")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(failed, [1]);
    }

    /// Conversations saved before continue none; a conversation that
    /// continues another one forgets it when that one goes, and stays.
    #[test]
    fn conversations_saved_before_continue_none() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        for sql in &MIGRATIONS[..20] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 20).unwrap();
        conn.execute_batch(
            "INSERT INTO projects (id, name, path, added_at) VALUES (1, 'api', '/code/api', 0);
            INSERT INTO flows (id, project_id, title, updated_at) VALUES (1, 1, 'Fix', 0);
            INSERT INTO conversations (id, flow_id, started_by, backend, permission, working_dir)
              VALUES (1, 1, NULL, 'claude', 'auto', '/code/api'),
                     (2, 1, 1, 'claude', 'auto', '/code/api');",
        )
        .unwrap();
        run(&mut conn).unwrap();
        let continues = |conn: &Connection| -> Vec<(i64, Option<i64>)> {
            conn.prepare("SELECT id, continues FROM conversations ORDER BY id")
                .unwrap()
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        };
        assert_eq!(continues(&conn), [(1, None), (2, None)]);
        conn.execute_batch(
            "INSERT INTO conversations (id, flow_id, started_by, continues, backend, permission, working_dir)
              VALUES (3, 1, 1, 2, 'claude', 'auto', '/code/api');",
        )
        .unwrap();
        assert_eq!(continues(&conn), [(1, None), (2, None), (3, Some(2))]);
        conn.execute("DELETE FROM conversations WHERE id = 2", [])
            .unwrap();
        assert_eq!(continues(&conn), [(1, None), (3, None)]);
    }

    /// Conversations saved before keep their rows and are not stopped
    /// (CONV-6).
    #[test]
    fn conversations_saved_before_are_not_stopped() {
        let mut conn = Connection::open_in_memory().unwrap();
        for sql in &MIGRATIONS[..26] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 26).unwrap();
        conn.execute_batch(
            "INSERT INTO projects (id, name, path, added_at) VALUES (1, 'api', '/code/api', 0);
            INSERT INTO flows (id, project_id, title, updated_at) VALUES (1, 1, 'Fix', 0);
            INSERT INTO conversations (id, flow_id, backend, permission, working_dir, failed)
              VALUES (1, 1, 'claude', 'auto', '/code/api', 1),
                     (2, 1, 'codex', 'auto', '/code/api', 0);",
        )
        .unwrap();
        run(&mut conn).unwrap();
        let rows: Vec<(i64, String, bool, bool)> = conn
            .prepare("SELECT id, backend, failed, stopped FROM conversations ORDER BY id")
            .unwrap()
            .query_map([], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            rows,
            [
                (1, "claude".into(), true, false),
                (2, "codex".into(), false, false)
            ]
        );
    }

    /// A database saved before keeps its conversations, which then hold
    /// questions that go with them (CONV-25).
    #[test]
    fn conversations_saved_before_hold_questions() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        for sql in &MIGRATIONS[..31] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 31).unwrap();
        conn.execute_batch(
            "INSERT INTO projects (id, name, path, added_at) VALUES (1, 'api', '/code/api', 0);
            INSERT INTO flows (id, project_id, title, updated_at) VALUES (1, 1, 'Fix', 0);
            INSERT INTO conversations (id, flow_id, backend, permission, working_dir)
              VALUES (1, 1, 'claude', 'auto', '/code/api');",
        )
        .unwrap();
        run(&mut conn).unwrap();
        assert_eq!(version(&conn).unwrap(), 32);
        conn.execute_batch(
            "INSERT INTO asked_questions (conversation_id, number, title)
              VALUES (1, 1, 'Which database?');",
        )
        .unwrap();
        let count = |conn: &Connection| -> i64 {
            conn.query_row("SELECT COUNT(*) FROM asked_questions", [], |row| row.get(0))
                .unwrap()
        };
        assert_eq!(count(&conn), 1);
        conn.execute("DELETE FROM conversations WHERE id = 1", [])
            .unwrap();
        assert_eq!(count(&conn), 0);
    }

    /// A mark goes with either of its links, and so with their flow
    /// (GH-10).
    #[test]
    fn marks_go_with_their_links() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        for sql in &MIGRATIONS[..22] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 22).unwrap();
        conn.execute_batch(
            "INSERT INTO projects (id, name, path, added_at) VALUES (1, 'api', '/code/api', 0);
             INSERT INTO flows (id, project_id, title, updated_at) VALUES (1, 1, 'Stack', 0), (2, 1, 'Other', 0);
             INSERT INTO flow_links (flow_id, kind, repo, number) VALUES
               (1, 'pull_request', 'acme/api', 1), (1, 'pull_request', 'acme/api', 2),
               (1, 'issue', 'acme/api', 3), (2, 'pull_request', 'acme/api', 1),
               (2, 'pull_request', 'acme/api', 2);",
        )
        .unwrap();
        run(&mut conn).unwrap();
        conn.execute_batch(
            "INSERT INTO link_after VALUES
               (1, 'pull_request', 'acme/api', 2, 'pull_request', 'acme/api', 1),
               (1, 'pull_request', 'acme/api', 2, 'issue', 'acme/api', 3),
               (2, 'pull_request', 'acme/api', 2, 'pull_request', 'acme/api', 1);",
        )
        .unwrap();
        // Not linked to the flow: refused.
        assert!(
            conn.execute_batch(
                "INSERT INTO link_after VALUES
                   (1, 'pull_request', 'acme/api', 9, 'pull_request', 'acme/api', 1);"
            )
            .is_err()
        );
        let count = |conn: &Connection| -> i64 {
            conn.query_row("SELECT COUNT(*) FROM link_after", [], |row| row.get(0))
                .unwrap()
        };
        conn.execute(
            "DELETE FROM flow_links WHERE flow_id = 1 AND kind = 'issue'",
            [],
        )
        .unwrap();
        assert_eq!(count(&conn), 2);
        conn.execute("DELETE FROM flows WHERE id = 2", []).unwrap();
        assert_eq!(count(&conn), 1);
    }

    /// The marks between a pull request and an issue saved before go; the
    /// others stay (GH-10).
    #[test]
    fn marks_between_kinds_go() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        for sql in &MIGRATIONS[..23] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 23).unwrap();
        conn.execute_batch(
            "INSERT INTO projects (id, name, path, added_at) VALUES (1, 'api', '/code/api', 0);
             INSERT INTO flows (id, project_id, title, updated_at) VALUES (1, 1, 'Stack', 0);
             INSERT INTO flow_links (flow_id, kind, repo, number) VALUES
               (1, 'pull_request', 'acme/api', 1), (1, 'pull_request', 'acme/api', 2),
               (1, 'issue', 'acme/api', 3), (1, 'issue', 'acme/api', 4);
             INSERT INTO link_after VALUES
               (1, 'pull_request', 'acme/api', 2, 'pull_request', 'acme/api', 1),
               (1, 'pull_request', 'acme/api', 2, 'issue', 'acme/api', 3),
               (1, 'issue', 'acme/api', 4, 'pull_request', 'acme/api', 1),
               (1, 'issue', 'acme/api', 4, 'issue', 'acme/api', 3);",
        )
        .unwrap();
        run(&mut conn).unwrap();
        let left: Vec<(i64, i64)> = conn
            .prepare("SELECT number, after_number FROM link_after ORDER BY rowid")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(left, [(2, 1), (4, 3)]);
    }

    /// Projects keep the order they showed in, by name, as their place.
    #[test]
    fn projects_get_their_place_by_name() {
        let mut conn = Connection::open_in_memory().unwrap();
        for sql in &MIGRATIONS[..11] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 11).unwrap();
        conn.execute_batch(
            "INSERT INTO projects (id, name, path, added_at) VALUES
               (1, 'web', '/code/web', 0), (2, 'API', '/code/api', 0), (3, 'docs', '/code/docs', 0);",
        )
        .unwrap();
        run(&mut conn).unwrap();
        let names: Vec<String> = conn
            .prepare("SELECT name FROM projects ORDER BY position")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(names, ["API", "docs", "web"]);
    }

    /// Flows keep the order the To do page showed them in, the most recent
    /// first, as their place there (TODO-3).
    #[test]
    fn flows_get_their_to_do_place_by_last_activity() {
        let mut conn = Connection::open_in_memory().unwrap();
        for sql in &MIGRATIONS[..14] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 14).unwrap();
        conn.execute_batch(
            "INSERT INTO projects (id, name, path, added_at) VALUES (1, 'api', '/code/api', 0);
             INSERT INTO flows (id, project_id, title, updated_at) VALUES
               (1, 1, 'old', 10), (2, 1, 'new', 30), (3, 1, 'tie', 10);",
        )
        .unwrap();
        run(&mut conn).unwrap();
        let titles: Vec<String> = conn
            .prepare("SELECT title FROM flows ORDER BY todo_position")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(titles, ["new", "tie", "old"]);
    }

    /// A flow archived before Leon knew when is counted from the
    /// migration, so it is not deleted at once (NAV-8).
    #[test]
    fn flows_already_archived_count_from_now() {
        let mut conn = Connection::open_in_memory().unwrap();
        for sql in &MIGRATIONS[..15] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 15).unwrap();
        conn.execute_batch(
            "INSERT INTO projects (id, name, path, added_at) VALUES (1, 'api', '/code/api', 0);
             INSERT INTO flows (id, project_id, title, updated_at, archived) VALUES
               (1, 1, 'archived', 10, 1), (2, 1, 'live', 10, 0);",
        )
        .unwrap();
        run(&mut conn).unwrap();
        let at: Vec<Option<i64>> = conn
            .prepare("SELECT archived_at FROM flows ORDER BY id")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        // 2026-01-01, well before any run of this test.
        assert!(at[0].is_some_and(|t| t > 1_767_225_600_000), "{at:?}");
        assert_eq!(at[1], None);
    }
    /// Each table's columns and foreign keys, in order, to compare schemas
    /// whatever text created them.
    fn shape(conn: &Connection) -> Vec<String> {
        let tables: Vec<String> = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let mut shape = Vec::new();
        for table in tables {
            for pragma in ["table_info", "foreign_key_list", "index_list"] {
                let mut stmt = conn
                    .prepare(&format!("SELECT * FROM pragma_{pragma}('{table}')"))
                    .unwrap();
                let width = stmt.column_count();
                let rows = stmt
                    .query_map([], |row| {
                        (0..width)
                            .map(|i| row.get::<_, rusqlite::types::Value>(i))
                            .collect::<Result<Vec<_>, _>>()
                    })
                    .unwrap();
                for row in rows {
                    shape.push(format!("{table} {pragma} {:?}", row.unwrap()));
                }
            }
        }
        shape
    }

    /// A database a `windows-support` build left at 27 gets every table
    /// and column the Project workspace adds.
    #[test]
    fn a_database_at_27_reaches_the_latest_version() {
        let mut conn = Connection::open_in_memory().unwrap();
        for sql in &MIGRATIONS[..27] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 27).unwrap();
        run(&mut conn).unwrap();
        assert_eq!(version(&conn).unwrap(), latest());
        let shape = shape(&conn);
        for wanted in [
            "member_folders table_info",
            "clone_parent table_info",
            "noted table_info",
            "asked_questions table_info",
            "conversations table_info",
        ] {
            assert!(shape.iter().any(|s| s.starts_with(wanted)), "{wanted}");
        }
        let map = |s: &&String| s.starts_with("flows table_info") && s.contains("\"map\"");
        assert!(shape.iter().any(|s| map(&s)));
        let mut fresh = Connection::open_in_memory().unwrap();
        run(&mut fresh).unwrap();
        assert_eq!(shape, self::shape(&fresh));
    }

    /// A build of the Project workspace before its migrations followed the
    /// Windows ones numbered them in another order (26 `member_folders` to
    /// 29 `noted`, then 30 `id_sequences`, 31 `conversations.stopped`, 32
    /// `asked_questions`): a database it left at 32 opens unchanged, with
    /// the schema a new one gets.
    #[test]
    fn a_database_numbered_in_the_old_order_has_the_same_schema() {
        const OLD_ID_SEQUENCES: &str = "CREATE TABLE IF NOT EXISTS id_sequences (
            entity TEXT PRIMARY KEY,
            next_id INTEGER NOT NULL CHECK (next_id > 0)
        ) STRICT;
        INSERT INTO id_sequences (entity, next_id)
          SELECT 'flow', COALESCE(MAX(id), 0) + 1 FROM flows WHERE true
          ON CONFLICT (entity) DO UPDATE SET next_id = MAX(next_id, excluded.next_id);
        INSERT INTO id_sequences (entity, next_id)
          SELECT 'conversation', COALESCE(MAX(id), 0) + 1 FROM conversations WHERE true
          ON CONFLICT (entity) DO UPDATE SET next_id = MAX(next_id, excluded.next_id);";
        let mut old = Connection::open_in_memory().unwrap();
        let old_order = MIGRATIONS[..25].iter().copied().chain([
            MIGRATIONS[27],
            MIGRATIONS[28],
            MIGRATIONS[29],
            MIGRATIONS[30],
            OLD_ID_SEQUENCES,
            MIGRATIONS[26],
            MIGRATIONS[31],
        ]);
        for sql in old_order {
            old.execute_batch(sql).unwrap();
        }
        old.pragma_update(None, "user_version", 32).unwrap();
        assert_eq!(latest(), 32);
        run(&mut old).unwrap();
        assert_eq!(version(&old).unwrap(), 32);
        let mut fresh = Connection::open_in_memory().unwrap();
        run(&mut fresh).unwrap();
        assert_eq!(shape(&old), shape(&fresh));
    }
}
