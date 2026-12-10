//! The questions each conversation's agent asked the user, waiting for
//! answers (CONV-25), on SQLite: one row per question, its choices a JSON
//! array.

use std::collections::BTreeMap;

use leon_core::ports::PortError;
use leon_domain::{AskedQuestion, ConversationId};
use rusqlite::{Connection, params};

fn err(context: &'static str) -> impl Fn(rusqlite::Error) -> PortError {
    move |e| PortError::new(context, e)
}

/// Every conversation's, by id, each in its numbers' order.
pub(crate) fn asked(
    conn: &Connection,
) -> Result<Vec<(ConversationId, Vec<AskedQuestion>)>, PortError> {
    const C: &str = "reading the questions asked";
    type Row = (i64, u32, String, Option<String>, String);
    let rows: Vec<Row> = conn
        .prepare_cached(
            "SELECT conversation_id, number, title, context, choices FROM asked_questions
             ORDER BY conversation_id, number",
        )
        .map_err(err(C))?
        .query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })
        .map_err(err(C))?
        .collect::<Result<_, _>>()
        .map_err(err(C))?;
    let mut all: BTreeMap<i64, Vec<AskedQuestion>> = BTreeMap::new();
    for (conversation, number, title, context, choices) in rows {
        all.entry(conversation).or_default().push(AskedQuestion {
            number,
            title,
            context,
            choices: serde_json::from_str(&choices).map_err(|e| PortError::new(C, e))?,
        });
    }
    Ok(all
        .into_iter()
        .map(|(id, asked)| (ConversationId(id), asked))
        .collect())
}

pub(crate) fn save(
    conn: &mut Connection,
    id: ConversationId,
    asked: &[AskedQuestion],
) -> Result<(), PortError> {
    const C: &str = "saving the questions asked";
    let tx = conn.transaction().map_err(err(C))?;
    tx.execute(
        "DELETE FROM asked_questions WHERE conversation_id = ?1",
        [id.0],
    )
    .map_err(err(C))?;
    for q in asked {
        let choices = serde_json::to_string(&q.choices).map_err(|e| PortError::new(C, e))?;
        tx.execute(
            "INSERT INTO asked_questions (conversation_id, number, title, context, choices)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id.0, q.number, q.title, q.context, choices],
        )
        .map_err(err(C))?;
    }
    tx.commit().map_err(err(C))
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use leon_core::ports::{NewConversation, Storage};
    use leon_domain::{AskedQuestion, BackendKind, ConversationSettings, ProjectId};

    use crate::Store;

    /// Saved, read back after a restart in their order; saved again, the
    /// rest only; its flow deleted, they go with it.
    #[test]
    fn questions_survive_a_restart() {
        let store = Store::open_in_memory().unwrap();
        store.add_project("api", Path::new("/code/api"), 0).unwrap();
        let flow = store.create_flow(ProjectId(1), "Fix", 0).unwrap();
        let id = store
            .create_conversation(&NewConversation {
                flow: flow.id,
                started_by: None,
                continues: None,
                settings: ConversationSettings {
                    backend: BackendKind::ClaudeCode,
                    agent: None,
                    model: None,
                    effort: None,
                    permission: "auto".into(),
                },
                working_dir: PathBuf::from("/code/api"),
            })
            .unwrap()
            .id;
        let asked = vec![
            AskedQuestion {
                number: 1,
                title: "Which database?".into(),
                context: Some("Prod runs Postgres 16.".into()),
                choices: vec!["Postgres".into(), "SQLite".into()],
            },
            AskedQuestion {
                number: 2,
                title: "Ship today?".into(),
                context: None,
                choices: Vec::new(),
            },
        ];
        store.save_asked(id, &asked).unwrap();
        assert_eq!(store.asked().unwrap(), [(id, asked.clone())]);
        store.save_asked(id, &asked[1..]).unwrap();
        assert_eq!(store.asked().unwrap(), [(id, asked[1..].to_vec())]);
        // Choices that do not read are an error, never lost silently.
        store
            .lock()
            .execute("UPDATE asked_questions SET choices = 'nope'", [])
            .unwrap();
        assert!(store.asked().is_err());
        store.delete_flow(flow.id).unwrap();
        assert_eq!(store.asked().unwrap(), []);
    }
}
