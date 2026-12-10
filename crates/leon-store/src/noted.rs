//! What each flow of a Project workspace noted, and what the user undid,
//! on SQLite (PW-14).

use leon_core::ports::PortError;
use leon_domain::{FlowId, NoteKind, Noted, NotedId};
use rusqlite::{Connection, Row, params};

fn err(context: &'static str) -> impl Fn(rusqlite::Error) -> PortError {
    move |e| PortError::new(context, e)
}

fn noted_row(row: &Row<'_>) -> rusqlite::Result<Option<Noted>> {
    let kind: String = row.get(2)?;
    // A kind from a newer Leon is left out.
    let Some(kind) = NoteKind::from_word(&kind) else {
        return Ok(None);
    };
    Ok(Some(Noted {
        id: NotedId(row.get(0)?),
        flow: FlowId(row.get(1)?),
        kind,
        line: row.get(3)?,
        file: row.get(4)?,
        written: row.get(5)?,
        text: row.get(6)?,
        at: row.get(7)?,
        undone: row.get(8)?,
    }))
}

/// Everything noted, in the order noted.
pub(crate) fn noted(conn: &Connection) -> Result<Vec<Noted>, PortError> {
    const C: &str = "reading what flows noted";
    let rows = conn
        .prepare_cached(
            "SELECT id, flow_id, kind, line, file, written, text, noted_at, undone FROM noted \
             ORDER BY id",
        )
        .map_err(err(C))?
        .query_map([], noted_row)
        .map_err(err(C))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err(C))?;
    Ok(rows.into_iter().flatten().collect())
}

/// Keeps what a flow noted; returns it with its id.
pub(crate) fn add(conn: &Connection, noted: Noted) -> Result<Noted, PortError> {
    conn.execute(
        "INSERT INTO noted (flow_id, kind, line, file, written, text, noted_at, undone)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            noted.flow.0,
            noted.kind.word(),
            noted.line,
            noted.file,
            noted.written,
            noted.text,
            noted.at,
            noted.undone
        ],
    )
    .map_err(err("keeping what a flow noted"))?;
    Ok(Noted {
        id: NotedId(conn.last_insert_rowid()),
        ..noted
    })
}

/// Marks what a flow noted undone.
pub(crate) fn set_undone(conn: &Connection, id: NotedId) -> Result<(), PortError> {
    conn.execute("UPDATE noted SET undone = 1 WHERE id = ?1", [id.0])
        .map(|_| ())
        .map_err(err("undoing what a flow noted"))
}

/// What a flow noted, as it is now: its line, its file, the line it added
/// and Leon's own file of it.
pub(crate) fn update(conn: &Connection, noted: &Noted) -> Result<(), PortError> {
    conn.execute(
        "UPDATE noted SET line = ?2, file = ?3, written = ?4, text = ?5 WHERE id = ?1",
        params![
            noted.id.0,
            noted.line,
            noted.file,
            noted.written,
            noted.text
        ],
    )
    .map(|_| ())
    .map_err(err("updating what a flow noted"))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use leon_core::ports::Storage;
    use leon_domain::{NoteKind, Noted, NotedId};

    use crate::Store;

    /// Migration 31: what each flow noted, where it was kept, and whether
    /// it was undone, kept across restarts and gone with its flow.
    #[test]
    fn what_flows_noted_round_trips_and_goes_with_its_flow() {
        let store = Store::open_in_memory().unwrap();
        let project = store
            .add_project("league", Path::new("/docs/league"), 1)
            .unwrap();
        let flow = store.create_flow(project.id, "Retry", 1).unwrap();
        let other = store.create_flow(project.id, "Docs", 1).unwrap();
        let noted = |flow, kind, file: &str, written: Option<&str>| Noted {
            id: NotedId(0),
            flow,
            kind,
            line: "Start the database first.".into(),
            file: file.into(),
            written: written.map(Into::into),
            text: written
                .is_none()
                .then(|| "---\nkind: lesson\n---\nStart the database first.\n".into()),
            at: 5,
            undone: false,
        };
        let lesson = store
            .add_noted(noted(flow.id, NoteKind::Lesson, "lessons/a.md", None))
            .unwrap();
        let fact = store
            .add_noted(noted(
                flow.id,
                NoteKind::Fact,
                "projects/atlas.md",
                Some("- 2026-12-05 It runs. (a.go)"),
            ))
            .unwrap();
        store
            .add_noted(noted(other.id, NoteKind::Record, "records/b.md", None))
            .unwrap();
        store.set_undone(lesson.id).unwrap();
        // Its member renamed: the profile's new file; then edited.
        let fact = Noted {
            line: "It runs fast.".into(),
            file: "projects/results.md".into(),
            written: Some("- 2026-12-05 It runs fast. (a.go)".into()),
            ..fact
        };
        store.update_noted(&fact).unwrap();
        let all = store.noted().unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!(
            all[0],
            Noted {
                undone: true,
                ..lesson
            }
        );
        assert_eq!(all[1], fact);
        assert_eq!(all[2].kind, NoteKind::Record);
        store.delete_flow(flow.id).unwrap();
        let left: Vec<_> = store.noted().unwrap().iter().map(|n| n.flow).collect();
        assert_eq!(left, [other.id]);
    }
}
