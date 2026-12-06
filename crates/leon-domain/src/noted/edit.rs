//! What a flow noted, read in full and edited by the user (PW-14): a file
//! of its own gets its line and detail anew, its header kept; a line added
//! under "Learned" (a fact, a lesson about a skill) gets its words anew,
//! its date and source kept. Only while it is still as Leon kept it.

use std::borrow::Cow;

use super::{Noted, joined, lines_of, one_line};
use crate::Item;

impl Noted {
    /// Its whole text, as the user reads and edits it: its file's line and
    /// detail, or the words of the line it added.
    pub fn body(&self) -> String {
        self.text
            .as_deref()
            .and_then(|text| Item::parse(&self.file, text).ok())
            .map_or_else(|| self.line.clone(), |item| item.body())
    }

    /// It with `body` as its text, its file's text read now being `now`:
    /// what it becomes, and its file's new text; or why it is not saved:
    /// empty, or changed since Leon kept it.
    pub fn edited(&self, now: &str, body: &str) -> Result<(Self, String), String> {
        let body = body.trim();
        if body.is_empty() {
            return Err("its text is empty".to_owned());
        }
        let changed = || format!("{} changed since it was noted: edit it by hand", self.file);
        let Some(written) = &self.written else {
            let mut item = Item::parse(&self.file, now)
                .ok()
                .filter(|item| self.unchanged(item))
                .ok_or_else(changed)?;
            item.set_body(body);
            let text = item.render();
            let noted = Self {
                line: one_line(&item.line),
                text: Some(text.clone()),
                ..self.clone()
            };
            return Ok((noted, text));
        };
        let line = one_line(body);
        // Leon wrote it `- <day> <line> (<source>)`: day and source stay.
        let new = written
            .strip_prefix("- ")
            .and_then(|rest| rest.split_once(' '))
            .and_then(|(day, rest)| {
                let tail = rest.strip_prefix(self.line.as_str())?;
                Some(format!("- {day} {line}{tail}"))
            })
            .ok_or_else(changed)?;
        let text = replace_line(now, written, &new).ok_or_else(changed)?;
        let noted = Self {
            line,
            written: Some(new),
            ..self.clone()
        };
        Ok((noted, text))
    }
}

/// `text` with its line `line` replaced by `new`, its line break and the
/// rest byte for byte; `None` when it has no such line.
fn replace_line(text: &str, line: &str, new: &str) -> Option<String> {
    let (mut lines, _) = lines_of(text);
    let at = lines.iter().position(|l| l.trim_end() == line)?;
    let eol = lines[at][lines[at].trim_end_matches(['\r', '\n']).len()..].to_owned();
    lines[at] = Cow::Owned(format!("{new}{eol}"));
    Some(joined(text, &lines))
}

#[cfg(test)]
mod tests {
    use super::one_line;
    use crate::{FlowId, Item, NoteKind, Noted, NotedId};

    const LESSON: &str = "---\nkind: lesson\nabout: atlas\ndate: 2026-12-05\nsource: the user, flow \"Retry\"\nstatus: kept\nreview: monthly\n---\nRun make sync first.\n\nWhy: the schema.\n";

    const FACT: &str = "- 2026-12-05 It listens on 8080. (a.go)";

    const PROFILE: &str = "---\r\nkind: profile\r\n---\r\nMatch results API.\r\n\r\n## Learned\r\n- 2026-12-01 It is Go. (go.mod)\r\n- 2026-12-05 It listens on 8080. (a.go)\r\n- 2026-12-06 It logs JSON. (log.go)\r\n";

    const SKILL: &str = "---\nname: release\n---\nRelease a member.\n\n## Learned\n- 2026-12-05 Tag from main only. (the user)";

    /// What a flow noted: Leon's own file `lessons/…`, `decisions/…`…, or
    /// a line it added to `file`.
    fn noted(kind: NoteKind, file: &str, line: &str, written: Option<&str>) -> Noted {
        Noted {
            id: NotedId(1),
            flow: FlowId(1),
            kind,
            line: line.into(),
            file: file.into(),
            written: written.map(Into::into),
            text: written
                .is_none()
                .then(|| LESSON.replace("kind: lesson", &format!("kind: {}", kind.word()))),
            at: 1,
            undone: false,
        }
    }

    /// A file of its own gets its line and detail anew, its header byte
    /// for byte; a line added gets its words anew, its date, its source
    /// and every other line of its file byte for byte.
    #[test]
    fn each_kind_is_edited_in_its_place() {
        let edit = "  Run make sync, then test.\n\nWhy: the schema moved.\n";
        for (kind, folder) in [
            (NoteKind::Lesson, "lessons"),
            (NoteKind::Decision, "decisions"),
            (NoteKind::Feature, "features"),
            (NoteKind::Record, "records"),
        ] {
            let file = format!("{folder}/2026-12-05-run-make-sync-first.md");
            let n = noted(kind, &file, "Run make sync first.", None);
            let now = n.text.clone().unwrap();
            assert_eq!(n.body(), "Run make sync first.\n\nWhy: the schema.");
            let (after, text) = n.edited(&now, edit).unwrap();
            let header = now.split("---\nRun").next().unwrap();
            assert_eq!(
                text,
                format!("{header}---\nRun make sync, then test.\n\nWhy: the schema moved.\n"),
                "{kind:?}"
            );
            assert_eq!(after.line, "Run make sync, then test.");
            assert_eq!(after.text.as_deref(), Some(text.as_str()));
            assert_eq!((after.file.as_str(), after.id), (file.as_str(), n.id));
            // Undo still knows it.
            assert!(after.unchanged(&Item::parse(&n.file, &text).unwrap()));
        }
        for (kind, file, line, before, now, new, expected) in [
            (
                NoteKind::Fact,
                "projects/atlas.md",
                "It listens on 8080.",
                FACT,
                PROFILE,
                "It listens\non 9090.",
                PROFILE.replace("on 8080.", "on 9090."),
            ),
            (
                NoteKind::Lesson,
                ".agents/skills/release/SKILL.md",
                "Tag from main only.",
                "- 2026-12-05 Tag from main only. (the user)",
                SKILL,
                "Tag from main, signed.",
                SKILL.replace("main only.", "main, signed."),
            ),
        ] {
            let n = noted(kind, file, line, Some(before));
            assert_eq!(n.body(), line);
            let (after, text) = n.edited(now, new).unwrap();
            assert_eq!(text, expected, "{kind:?}");
            assert_eq!(after.line, one_line(new));
            let written = after.written.clone().unwrap();
            assert!(text.contains(&written), "{written}");
            assert_eq!(after.text, None);
        }
    }

    /// Nothing is saved empty, nor over what changed since it was kept.
    #[test]
    fn what_is_not_saved_says_why() {
        let lesson = noted(
            NoteKind::Lesson,
            "lessons/a.md",
            "Run make sync first.",
            None,
        );
        let fact = noted(
            NoteKind::Fact,
            "projects/atlas.md",
            "It listens on 8080.",
            Some(FACT),
        );
        let lesson_now = lesson.text.clone().unwrap();
        let cases = [
            (&lesson, lesson_now.as_str(), " \n\t", "its text is empty"),
            (
                &lesson,
                &lesson_now.replace("the schema", "the API"),
                "Edited.",
                "lessons/a.md changed since it was noted",
            ),
            (
                &lesson,
                &lesson_now.replace("status: kept", "status: retired"),
                "Edited.",
                "lessons/a.md changed since it was noted",
            ),
            (&lesson, "no header", "Edited.", "changed since"),
            (
                &fact,
                &PROFILE.replace("on 8080.", "on 9090."),
                "Edited.",
                "projects/atlas.md changed since it was noted",
            ),
            (&fact, PROFILE, "", "its text is empty"),
        ];
        for (n, now, edit, why) in cases {
            let said = n.edited(now, edit).unwrap_err();
            assert!(said.contains(why), "{said}");
        }
    }
}
