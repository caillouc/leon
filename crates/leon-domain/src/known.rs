//! What a Project workspace knows (PW-5, I40): one Markdown file per item
//! at its folder's root, in the folder of its kind. A short header (kind,
//! what it is about, date, source, status), then one line that says it
//! all, then the detail. The header is read as agent files' are (EXT-4).
//! The files are version 1 of the Project workspace, the version of its
//! shared file (PW-2).

use std::fmt::Write as _;

use crate::{Day, frontmatter};

/// A kind of item, each kept in its own folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemKind {
    /// What a member is and how to work in it (PW-6), `projects/<member>.md`.
    Profile,
    /// A rule learned from work.
    Lesson,
    /// A choice the user made, with its options.
    Decision,
    /// How one feature runs across members.
    Feature,
    /// What one flow did, dated.
    Record,
}

impl ItemKind {
    /// Every kind, in the order the folder's skeleton lists them.
    pub const ALL: [Self; 5] = [
        Self::Profile,
        Self::Lesson,
        Self::Decision,
        Self::Feature,
        Self::Record,
    ];

    /// The word of its header's `kind`.
    pub fn word(self) -> &'static str {
        match self {
            Self::Profile => "profile",
            Self::Lesson => "lesson",
            Self::Decision => "decision",
            Self::Feature => "feature",
            Self::Record => "record",
        }
    }

    /// Its folder, at the Project workspace folder's root.
    pub fn folder(self) -> &'static str {
        match self {
            Self::Profile => "projects",
            Self::Lesson => "lessons",
            Self::Decision => "decisions",
            Self::Feature => "features",
            Self::Record => "records",
        }
    }

    fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.word() == word)
    }
}

/// One item: one file of a Project workspace's folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Where it is kept, from the folder, `/`-separated:
    /// `lessons/2026-12-05-start-the-database-first.md`.
    pub file: String,
    /// Its kind, which its folder matches.
    pub kind: ItemKind,
    /// Which member, group or `all` it is about.
    pub about: Option<String>,
    /// When it was written, `YYYY-MM-DD` ([`Item::day`]).
    pub date: Option<String>,
    /// Where it comes from: the user's words, a file, a flow.
    pub source: Option<String>,
    /// `kept`, or what a later step says of it.
    pub status: Option<String>,
    /// The header's fields Leon does not know, in their order: kept.
    pub other: Vec<(String, String)>,
    /// The one line that says it all.
    pub line: String,
    /// The rest, after a blank line.
    pub detail: String,
}

impl Item {
    /// The item in `file`'s `text`, or why it cannot be read: no header,
    /// no `kind` or one Leon does not know, a kind kept in another folder,
    /// no line that says it all.
    pub fn parse(file: &str, text: &str) -> Result<Self, String> {
        let (fields, body) = frontmatter(text);
        if fields.is_empty() {
            return Err("it has no header".to_owned());
        }
        let mut item = Self {
            file: file.to_owned(),
            kind: ItemKind::Profile,
            about: None,
            date: None,
            source: None,
            status: None,
            other: Vec::new(),
            line: String::new(),
            detail: String::new(),
        };
        let mut kind = None;
        for (key, value) in fields {
            let value = Some(value).filter(|v| !v.is_empty());
            match key.as_str() {
                "kind" => kind = value,
                "about" => item.about = value,
                "date" => item.date = value,
                "source" => item.source = value,
                "status" => item.status = value,
                _ => item.other.push((key, value.unwrap_or_default())),
            }
        }
        let word = kind.ok_or("its header has no kind")?;
        item.kind = ItemKind::from_word(&word).ok_or(format!("its kind, {word}, is unknown"))?;
        let folder = file.split('/').next().unwrap_or_default();
        if folder != item.kind.folder() {
            return Err(format!(
                "a {word} is kept in {}/, not {folder}/",
                item.kind.folder()
            ));
        }
        item.set_body(body);
        if item.line.is_empty() {
            return Err("it has no line that says it all".to_owned());
        }
        Ok(item)
    }

    /// Its line and detail from `body`, the text after its header: its
    /// first line says it all, the rest is the detail.
    pub fn set_body(&mut self, body: &str) {
        let (line, detail) = body.split_once('\n').unwrap_or((body, ""));
        line.trim().clone_into(&mut self.line);
        self.detail = detail
            .trim_start_matches(['\r', '\n'])
            .trim_end()
            .replace("\r\n", "\n");
    }

    /// The text after its header as the user reads it: its line, then
    /// its detail after a blank line.
    pub fn body(&self) -> String {
        if self.detail.is_empty() {
            return self.line.clone();
        }
        format!("{}\n\n{}", self.line, self.detail)
    }

    /// Its file's text: the header, the line, then the detail.
    pub fn render(&self) -> String {
        let mut text = format!("---\nkind: {}\n", self.kind.word());
        let known = [
            ("about", &self.about),
            ("date", &self.date),
            ("source", &self.source),
            ("status", &self.status),
        ];
        for (key, value) in known {
            if let Some(value) = value {
                field(&mut text, key, value);
            }
        }
        for (key, value) in &self.other {
            field(&mut text, key, value);
        }
        let _ = write!(text, "---\n{}\n", self.line);
        if !self.detail.is_empty() {
            let _ = write!(text, "\n{}\n", self.detail);
        }
        text
    }

    /// The day it was written, when its date is one.
    pub fn day(&self) -> Option<Day> {
        Day::parse(self.date.as_deref()?)
    }

    /// Whether it is kept: `status: kept`, or no later step marked it
    /// otherwise (`retired`, PW-14).
    pub fn is_kept(&self) -> bool {
        self.status.as_deref().is_none_or(|s| s == "kept")
    }

    /// Whether its `about` names member `name`, alone or in a list.
    pub fn is_about(&self, name: &str) -> bool {
        self.about
            .as_deref()
            .is_some_and(|about| about.split(',').any(|a| a.trim() == name))
    }
}

/// Item `text` with member `old` named `new` in its header's `about`, alone
/// or in a list, the rest byte for byte; `None` when it does not name
/// `old` (PW-3).
pub fn rename_about(text: &str, old: &str, new: &str) -> Option<String> {
    let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_owned).collect();
    if lines.first().map(|l| l.trim_end()) != Some("---") {
        return None;
    }
    let end = lines.iter().skip(1).position(|l| l.trim_end() == "---")? + 1;
    let at = (1..end).find(|&i| lines[i].starts_with("about:"))?;
    let mut changed = false;
    // Its value: the rest of its line, then the lines set in under it.
    let mut i = at;
    while i < end && (i == at || lines[i].starts_with([' ', '\t'])) {
        let line = lines[i].clone();
        let (head, value) = line.split_at(if i == at { "about:".len() } else { 0 });
        let renamed: Vec<String> = value
            .split(',')
            .map(|part| {
                if part.trim() == old {
                    changed = true;
                    part.replacen(old, new, 1)
                } else {
                    part.to_owned()
                }
            })
            .collect();
        lines[i] = format!("{head}{}", renamed.join(","));
        i += 1;
    }
    changed.then(|| lines.concat())
}

/// `key: value` in a header; a value of several lines as a literal block.
fn field(text: &mut String, key: &str, value: &str) {
    if value.contains('\n') {
        let _ = writeln!(text, "{key}: |");
        for line in value.lines() {
            let _ = writeln!(text, "  {line}");
        }
    } else if value.is_empty() {
        let _ = writeln!(text, "{key}:");
    } else if [">", "|", ">-", "|-"].contains(&value)
        || ['"', '\'']
            .iter()
            .any(|q| value.len() > 1 && value.starts_with(*q) && value.ends_with(*q))
    {
        // Quoted, so it is read back as it is.
        let _ = writeln!(text, "{key}: \"{value}\"");
    } else {
        let _ = writeln!(text, "{key}: {value}");
    }
}

/// Where member `member`'s profile is kept.
pub fn profile_file(member: &str) -> String {
    format!("{}/{member}.md", ItemKind::Profile.folder())
}

/// Where an item other than a profile is kept: named by its date and its
/// title, so two machines never write the same file.
pub fn item_file(kind: ItemKind, day: Day, title: &str) -> String {
    /// A name stays readable in a file list.
    const MOST: usize = 60;
    let mut slug = String::new();
    for c in title.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    if slug.chars().count() > MOST {
        let cut: String = slug.chars().take(MOST + 1).collect();
        // At the last word's end, unless one word fills it all.
        slug = match cut.rfind('-') {
            Some(at) if at > 0 => cut[..at].to_owned(),
            _ => cut.chars().take(MOST).collect(),
        };
    }
    let slug = slug.trim_end_matches('-');
    let slug = if slug.is_empty() { "untitled" } else { slug };
    format!("{}/{day}-{slug}.md", kind.folder())
}

#[cfg(test)]
mod tests {
    use super::{Item, ItemKind, item_file, profile_file, rename_about};
    use crate::Day;

    #[test]
    fn files_are_named_by_date_and_title() {
        let long = "a".repeat(70);
        let long_file = format!("lessons/2026-12-05-{}.md", "a".repeat(60));
        let cases = [
            (
                ItemKind::Lesson,
                "Start the local database before the tests.",
                "lessons/2026-12-05-start-the-local-database-before-the-tests.md",
            ),
            (
                ItemKind::Decision,
                "Use `glab` for GitLab: one CLI per host",
                "decisions/2026-12-05-use-glab-for-gitlab-one-cli-per-host.md",
            ),
            (
                ItemKind::Feature,
                "Équipes & scores — v2",
                "features/2026-12-05-équipes-scores-v2.md",
            ),
            (
                ItemKind::Record,
                "  ...  ",
                "records/2026-12-05-untitled.md",
            ),
            (
                ItemKind::Lesson,
                "Check every consumer before changing an event's fields, and its tests",
                "lessons/2026-12-05-check-every-consumer-before-changing-an-event-s-fields-and.md",
            ),
            (ItemKind::Lesson, long.as_str(), long_file.as_str()),
        ];
        let day = Day::parse("2026-12-05").unwrap();
        for (kind, title, expected) in cases {
            assert_eq!(item_file(kind, day, title), expected, "{title}");
        }
        assert_eq!(profile_file("atlas"), "projects/atlas.md");
    }

    #[test]
    fn a_header_value_of_several_lines_comes_back() {
        let item = Item {
            other: vec![
                ("review".into(), "first\nsecond".into()),
                ("called".into(), "\"the API\", \"results\"".into()),
                ("fold".into(), ">".into()),
            ],
            ..Item::parse("lessons/a.md", "---\nkind: lesson\n---\nA line.\n").unwrap()
        };
        assert_eq!(Item::parse("lessons/a.md", &item.render()), Ok(item));
    }

    #[test]
    fn what_cannot_be_read_says_why() {
        let cases = [
            ("lessons/a.md", "Just text\n", "no header"),
            ("lessons/a.md", "---\nabout: all\n---\nA line\n", "no kind"),
            (
                "lessons/a.md",
                "---\nkind: rumour\n---\nA line\n",
                "unknown",
            ),
            (
                "projects/a.md",
                "---\nkind: lesson\n---\nA line\n",
                "lessons/",
            ),
            ("lessons/a.md", "---\nkind: lesson\n---\n\n", "no line"),
        ];
        for (file, text, why) in cases {
            let error = Item::parse(file, text).unwrap_err();
            assert!(error.contains(why), "{why}: {error}");
        }
    }

    /// A member renamed in an item's `about`, alone, in a list, or on a
    /// line set in under it; only that name changes, line breaks and all
    /// (PW-3).
    #[test]
    fn a_renamed_member_is_renamed_in_about() {
        let cases = [
            (
                "---\r\nkind: lesson\r\nabout: atlas\r\n---\r\nA line.\r\n",
                Some("---\r\nkind: lesson\r\nabout: results\r\n---\r\nA line.\r\n"),
            ),
            (
                "---\nkind: lesson\nabout: hermes, atlas ,core\n---\natlas line.\n",
                Some("---\nkind: lesson\nabout: hermes, results ,core\n---\natlas line.\n"),
            ),
            (
                "---\nkind: profile\nabout:\n  atlas\nsource: atlas\n---\nA line.\n",
                Some("---\nkind: profile\nabout:\n  results\nsource: atlas\n---\nA line.\n"),
            ),
            ("---\nkind: lesson\nabout: atlases\n---\nA line.\n", None),
            ("---\nkind: lesson\n---\nabout: atlas\n", None),
        ];
        for (text, renamed) in cases {
            assert_eq!(
                rename_about(text, "atlas", "results").as_deref(),
                renamed,
                "{text:?}"
            );
        }
    }
}
