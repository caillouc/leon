//! A file of what a Project workspace knows, edited whole by the user or
//! retired (PW-20): only while it is as the user saw it, and only into a
//! file Leon can still read.

use super::Item;

/// Whether `text` may be saved whole in item file `file` (PW-20), the file
/// being `opened` when the user opened it and `now` on disk: only while
/// unchanged since, byte for byte, and only when Leon can read `text`, its
/// kind still the one its folder keeps; else why.
pub fn may_save(file: &str, (opened, now): (&str, &str), text: &str) -> Result<(), String> {
    if now != opened {
        return Err(format!("{file} changed since it was opened: open it again"));
    }
    Item::parse(file, text)
        .map(|_| ())
        .map_err(|why| format!("Leon could not read it: {why}"))
}

/// Item `text` retired (PW-20): its header's `status` is `retired`, added
/// when it has none, every other byte kept; `None` without a header.
pub fn retired(text: &str) -> Option<String> {
    let (mut lines, end) = header(text)?;
    let eol = |line: &str| line[line.trim_end_matches(['\r', '\n']).len()..].to_owned();
    if let Some(at) = (1..end).find(|&i| lines[i].starts_with("status:")) {
        lines[at] = format!("status: retired{}", eol(&lines[at]));
        // A value set in on the lines under it goes with it.
        let under = lines[at + 1..end]
            .iter()
            .take_while(|l| l.starts_with([' ', '\t', '-']))
            .count();
        lines.drain(at + 1..at + 1 + under);
    } else {
        let eol = eol(&lines[0]);
        lines.insert(end, format!("status: retired{eol}"));
    }
    Some(lines.concat())
}

/// `text`'s lines, each with its line break, and where its header's
/// closing `---` is; `None` without a header.
pub(super) fn header(text: &str) -> Option<(Vec<String>, usize)> {
    let lines: Vec<String> = text.split_inclusive('\n').map(str::to_owned).collect();
    if lines.first().map(|l| l.trim_end()) != Some("---") {
        return None;
    }
    let end = lines.iter().skip(1).position(|l| l.trim_end() == "---")? + 1;
    Some((lines, end))
}

#[cfg(test)]
mod tests {
    use super::{may_save, retired};
    use crate::Item;

    const LESSON: &str = "---\nkind: lesson\nabout: atlas\ndate: 2026-12-05\nsource: the user\nstatus: kept\nreview: monthly\n---\nRun make sync first.\n\nWhy: the schema.\n";

    /// Its status alone becomes `retired`, whatever it was or wherever it
    /// lacked; line breaks, other fields and the body stay byte for byte.
    #[test]
    fn retiring_keeps_everything_but_the_status() {
        let lesson = LESSON.replace("status: kept", "status: retired");
        let cases = [
            ("status kept", "lessons/a.md", LESSON, Some(lesson.as_str())),
            (
                "no status",
                "decisions/a.md",
                "---\nkind: decision\nabout: all\n---\nResults are final.\n",
                Some("---\nkind: decision\nabout: all\nstatus: retired\n---\nResults are final.\n"),
            ),
            (
                "Windows line breaks",
                "records/a.md",
                "---\r\nkind: record\r\nstatus: kept\r\n---\r\nReleased.\r\n",
                Some("---\r\nkind: record\r\nstatus: retired\r\n---\r\nReleased.\r\n"),
            ),
            (
                "a value on the lines under it",
                "lessons/a.md",
                "---\nkind: lesson\nstatus: >\n  kept\n  for now\nabout: all\n---\nA line.\n",
                Some("---\nkind: lesson\nstatus: retired\nabout: all\n---\nA line.\n"),
            ),
            ("no header", "lessons/a.md", "Just text\n", None),
        ];
        for (case, file, text, expected) in cases {
            let after = retired(text);
            assert_eq!(after.as_deref(), expected, "{case}");
            let Some(after) = after else { continue };
            let before = Item::parse(file, text).unwrap();
            let after = Item::parse(file, &after).unwrap();
            assert!(!after.is_kept(), "{case}");
            let status = before.status.clone();
            assert_eq!(Item { status, ..after }, before, "{case}");
        }
    }

    /// Saved only while the file is as opened and into a file Leon reads,
    /// its kind the one its folder keeps; else why.
    #[test]
    fn a_whole_file_is_saved_only_unchanged_and_readable() {
        let file = "lessons/2026-12-05-run-make-sync-first.md";
        let edited = LESSON.replace("first.", "first, then test.");
        let cases = [
            ("unchanged, readable", LESSON, edited.as_str(), Ok(())),
            (
                "changed since opened",
                "---\nkind: lesson\n---\nSomeone else's.\n",
                edited.as_str(),
                Err("lessons/2026-12-05-run-make-sync-first.md changed since it was opened"),
            ),
            (
                "its header gone",
                LESSON,
                "Run make sync first.\n",
                Err("Leon could not read it: it has no header"),
            ),
            (
                "no closing line to its header",
                LESSON,
                "---\nkind: lesson\nRun make sync first.\n",
                Err("it has no header"),
            ),
            (
                "no line that says it all",
                LESSON,
                "---\nkind: lesson\n---\n\n",
                Err("it has no line that says it all"),
            ),
            (
                "no kind",
                LESSON,
                "---\nabout: atlas\n---\nA line.\n",
                Err("its header has no kind"),
            ),
            (
                "a kind its folder does not keep",
                LESSON,
                "---\nkind: decision\n---\nA line.\n",
                Err("a decision is kept in decisions/, not lessons/"),
            ),
            (
                "an unknown kind",
                LESSON,
                "---\nkind: rumour\n---\nA line.\n",
                Err("its kind, rumour, is unknown"),
            ),
        ];
        for (case, now, text, expected) in cases {
            match (may_save(file, (LESSON, now), text), expected) {
                (Ok(()), Ok(())) => {}
                (Err(said), Err(why)) => assert!(said.contains(why), "{case}: {said}"),
                (said, _) => panic!("{case}: {said:?}"),
            }
        }
    }
}
