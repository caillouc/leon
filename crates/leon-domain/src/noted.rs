//! What the agents of a Project workspace flow note with `remember`
//! (PW-13), how Leon keeps it at once (PW-14), and what each flow noted
//! and the user undid.

use std::borrow::Cow;

use crate::{Day, FlowId, Item, ItemKind, ProjectWorkspace, Section, item_file};

/// What an agent can note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NoteKind {
    /// A rule for later work, about the whole, a member, a group, or one
    /// of the Project workspace's skills.
    Lesson,
    /// A choice the user made, with its options.
    Decision,
    /// Something verified about a member, missing or wrong in its profile.
    Fact,
    /// How a feature runs across members.
    Feature,
    /// A dated account of what was done.
    Record,
}

impl NoteKind {
    /// Every kind, in the order the tool lists them.
    pub const ALL: [Self; 5] = [
        Self::Lesson,
        Self::Decision,
        Self::Fact,
        Self::Feature,
        Self::Record,
    ];

    /// Its word, in the tool and in the store.
    pub fn word(self) -> &'static str {
        match self {
            Self::Lesson => "lesson",
            Self::Decision => "decision",
            Self::Fact => "fact",
            Self::Feature => "feature",
            Self::Record => "record",
        }
    }

    /// The kind its word names.
    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.word() == word)
    }

    /// The item it is kept in: a fact is a line of a member's profile.
    fn item(self) -> ItemKind {
        match self {
            Self::Lesson => ItemKind::Lesson,
            Self::Decision => ItemKind::Decision,
            Self::Fact => ItemKind::Profile,
            Self::Feature => ItemKind::Feature,
            Self::Record => ItemKind::Record,
        }
    }
}

/// What an agent notes with `remember` (PW-13).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// What it is.
    pub kind: NoteKind,
    /// The one line that says it all.
    pub line: String,
    /// Which members it is about, comma-separated, a group, or `all`; for a
    /// fact, its member.
    pub about: Option<String>,
    /// For a lesson about one of the Project workspace's skills: its name.
    pub skill: Option<String>,
    /// The rest, Markdown.
    pub detail: Option<String>,
    /// Where it comes from: the user's words, or the file checked.
    pub source: Option<String>,
    /// For a lesson: whether it holds beyond the change at hand.
    pub for_later: Option<bool>,
}

/// How a note is kept (PW-14).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Keep {
    /// A file of its own, new.
    New(Item),
    /// A file the Project workspace has, from the folder, `line` added
    /// under "Learned": the member's profile for a fact, the skill's file
    /// for a lesson about a skill. Its text is the file's as it was, byte
    /// for byte, with that line.
    Line {
        /// Its file.
        file: String,
        /// Its whole text with it.
        text: String,
        /// The line added.
        line: String,
    },
}

impl Keep {
    /// Where it is kept, from the folder, and the line added there; `None`
    /// when the file is its own.
    pub fn place(&self) -> (&str, Option<&str>) {
        match self {
            Self::New(item) => (&item.file, None),
            Self::Line { file, line, .. } => (file, Some(line)),
        }
    }
}

/// Identifier of what a flow noted, in Leon's store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NotedId(pub i64);

/// What a flow noted, kept by Leon (PW-14), and whether the user undid it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Noted {
    /// Its id.
    pub id: NotedId,
    /// The flow whose agent noted it.
    pub flow: FlowId,
    /// What it is.
    pub kind: NoteKind,
    /// Its one line.
    pub line: String,
    /// Where it is kept, from the Project workspace's folder.
    pub file: String,
    /// The line added to `file`; `None` when the file is its own.
    pub written: Option<String>,
    /// The whole file Leon wrote, when the file is its own: Undo removes
    /// it only while it still is so.
    pub text: Option<String>,
    /// When it was noted, in milliseconds since the epoch.
    pub at: i64,
    /// The user undid it: its file or line was removed.
    pub undone: bool,
}

impl Noted {
    /// What flow `flow` noted, `note` kept as `keep`, at `at`; its id is
    /// the store's to give.
    pub fn of(flow: FlowId, note: &Note, keep: &Keep, at: i64) -> Self {
        let (file, written) = keep.place();
        Self {
            id: NotedId(0),
            flow,
            kind: note.kind,
            line: one_line(&note.line),
            file: file.to_owned(),
            written: written.map(str::to_owned),
            text: match keep {
                Keep::New(item) => Some(item.render()),
                Keep::Line { .. } => None,
            },
            at,
            undone: false,
        }
    }

    /// Whether Undo may remove `item`, the file it kept: it is still as
    /// Leon wrote it (PW-14).
    pub fn unchanged(&self, item: &Item) -> bool {
        self.text.as_deref() == Some(item.render().as_str())
    }
}

/// The profile a fact is about, when `note` is one and its member has one:
/// the file its line is added to.
pub fn fact_profile<'a>(note: &Note, w: &'a ProjectWorkspace) -> Option<&'a Item> {
    (note.kind == NoteKind::Fact)
        .then(|| w.profile(&one_line(note.about.as_deref()?)))
        .flatten()
}

/// How `note`, from flow `flow` on day `day`, is kept in Project workspace
/// `w`, or why it is not, for the agent. `target` is the file, from the
/// folder, and the raw text a line is added to: the skill the note names,
/// when the Project workspace has it, or a fact's profile
/// ([`fact_profile`]).
pub fn keep(
    note: &Note,
    w: &ProjectWorkspace,
    target: Option<(&str, &str)>,
    (flow, day): (&str, Day),
) -> Result<Keep, String> {
    let source = note
        .source
        .as_deref()
        .map(one_line)
        .filter(|s| !s.is_empty())
        .ok_or(
            "Not kept: give its `source`: the user's words, quoted, or the file you checked. \
             Without it, a later agent cannot tell whether to trust it.",
        )?;
    if note.kind == NoteKind::Lesson && note.for_later != Some(true) {
        return Err(
            "Not kept: a lesson is a rule for later work. About this change only, \
                    say it in your answer, or note a record of what was done; if it holds \
                    beyond this change, set `for_later_work` to true."
                .to_owned(),
        );
    }
    let line = one_line(&note.line);
    if line.is_empty() {
        return Err("Not kept: `line` is empty: one line that says it all.".to_owned());
    }
    let mark = format!("- {day} {line} ({source})");
    if let Some(name) = &note.skill {
        if note.kind != NoteKind::Lesson {
            return Err("Not kept: only a lesson can be about a skill.".to_owned());
        }
        let (file, text) = target.ok_or_else(|| {
            format!("Not kept: {name} is not one of this Project workspace's skills.")
        })?;
        if said(text, &line) {
            return Err(format!(
                "Not kept: it is already in the skill {name}, {file}."
            ));
        }
        return Ok(Keep::Line {
            file: file.to_owned(),
            text: add_learned(text, &mark),
            line: mark,
        });
    }
    let about = about(note, w)?;
    if note.kind == NoteKind::Fact {
        let no_profile = || {
            format!(
                "Not kept: {about} has no profile yet: write projects/{about}.md first, or note \
                 a lesson about {about}."
            )
        };
        let profile = w.profile(&about).ok_or_else(no_profile)?;
        let (file, text) = target
            .filter(|(file, _)| *file == profile.file)
            .ok_or_else(no_profile)?;
        if said(text, &line) {
            return Err(format!(
                "Not kept: it is already in {about}'s profile, {file}."
            ));
        }
        return Ok(Keep::Line {
            file: file.to_owned(),
            text: add_learned(text, &mark),
            line: mark,
        });
    }
    let kind = note.kind.item();
    let file = item_file(kind, day, &line);
    if let Some(kept) = w
        .items
        .iter()
        .find(|i| i.kind == kind && (i.file == file || plain(&i.line) == plain(&line)))
    {
        return Err(format!("Not kept: it is already kept in {}.", kept.file));
    }
    Ok(Keep::New(Item {
        file,
        kind,
        about: Some(about),
        date: Some(day.to_string()),
        source: Some(format!("{source}, flow \"{}\"", one_line(flow))),
        status: Some("kept".to_owned()),
        other: Vec::new(),
        line,
        detail: note
            .detail
            .as_deref()
            .map_or_default(|d| d.trim().replace("\r\n", "\n")),
    }))
}

/// What `note` is about: a fact's member, else members, groups or `all`
/// (the default), each known to `w`.
fn about(note: &Note, w: &ProjectWorkspace) -> Result<String, String> {
    let names = || {
        w.members
            .iter()
            .map(|m| m.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let about = note
        .about
        .as_deref()
        .map(one_line)
        .filter(|a| !a.is_empty());
    if note.kind == NoteKind::Fact {
        return about
            .filter(|a| w.members.iter().any(|m| &m.name == a))
            .ok_or_else(|| {
                format!(
                    "Not kept: a fact is about one member, named in `about`: {}.",
                    names()
                )
            });
    }
    let about = about.unwrap_or_else(|| "all".to_owned());
    let known = |name: &str| {
        name == "all"
            || w.members
                .iter()
                .any(|m| m.name == name || m.group.as_deref() == Some(name))
    };
    match about.split(',').map(str::trim).find(|a| !known(a)) {
        Some(unknown) => Err(format!(
            "Not kept: {unknown} is no member or group of this Project workspace. `about` \
             names members ({}), a group, or all.",
            names()
        )),
        None => Ok(about),
    }
}

/// `text` with `line` last in its "Learned" section, which is added at its
/// end when it has none. The rest stays byte for byte, its line breaks
/// (`\n` or `\r\n`) given to the lines added.
pub fn add_learned(text: &str, line: &str) -> String {
    let head = format!("## {}", Section::Learned.title());
    let (mut lines, eol) = lines_of(text);
    let added = Cow::Owned(format!("{line}{eol}"));
    if let Some(at) = lines.iter().position(|l| l.trim() == head) {
        let end = lines[at + 1..]
            .iter()
            .position(|l| l.starts_with("## "))
            .map_or(lines.len(), |n| at + 1 + n);
        let mut put = end;
        while put > at + 1 && lines[put - 1].trim().is_empty() {
            put -= 1;
        }
        lines.insert(put, added);
    } else {
        if lines.last().is_some_and(|l| !l.trim().is_empty()) {
            lines.push(Cow::Borrowed(eol));
        }
        lines.extend([Cow::Owned(format!("{head}{eol}")), added]);
    }
    joined(text, &lines)
}

/// `text` without its line `line`, and without its "Learned" section
/// when that leaves it empty, the rest byte for byte; `None` when it has
/// no such line.
pub fn remove_learned(text: &str, line: &str) -> Option<String> {
    let (mut lines, _) = lines_of(text);
    let at = lines.iter().position(|l| l.trim_end() == line)?;
    lines.remove(at);
    let head = lines[..at].iter().rposition(|l| l.starts_with("## "));
    if let Some(head) =
        head.filter(|h| lines[*h].trim() == format!("## {}", Section::Learned.title()))
    {
        let end = lines[head + 1..]
            .iter()
            .position(|l| l.starts_with("## "))
            .map_or(lines.len(), |n| head + 1 + n);
        if lines[head + 1..end].iter().all(|l| l.trim().is_empty()) {
            // Last, its blank lines before go too; else they part the
            // sections around it.
            let mut from = head;
            while end == lines.len() && from > 0 && lines[from - 1].trim().is_empty() {
                from -= 1;
            }
            lines.drain(from..end);
        }
    }
    Some(joined(text, &lines))
}

/// `text`'s lines, each with its line break, one given to the last when
/// it has none; and the text's line break.
fn lines_of(text: &str) -> (Vec<Cow<'_, str>>, &'static str) {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<Cow<'_, str>> = text.split_inclusive('\n').map(Cow::Borrowed).collect();
    if let Some(last) = lines.last_mut().filter(|l| !l.ends_with('\n')) {
        *last = Cow::Owned(format!("{last}{eol}"));
    }
    (lines, eol)
}

/// `lines` joined, ending with a line break only when `text` did.
fn joined(text: &str, lines: &[Cow<'_, str>]) -> String {
    let joined = lines.concat();
    if text.ends_with('\n') {
        return joined;
    }
    let cut = joined.strip_suffix('\n').unwrap_or(&joined);
    cut.strip_suffix('\r').unwrap_or(cut).to_owned()
}

/// `text` on one line, its spaces single.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `text` as compared: one line, lowercase, no final period.
fn plain(text: &str) -> String {
    one_line(text).trim_end_matches('.').to_lowercase()
}

/// Whether a whole line of `text` already says `line`: the same words,
/// after a list's mark and a learned line's date, before its source.
fn said(text: &str, line: &str) -> bool {
    let wanted = plain(line);
    text.lines().any(|l| {
        let l = l.trim_start();
        let l = ["- ", "* ", "+ "]
            .iter()
            .find_map(|mark| l.strip_prefix(mark))
            .or_else(|| {
                let digits = l.find(|c: char| !c.is_ascii_digit()).filter(|n| *n > 0)?;
                l[digits..]
                    .strip_prefix(". ")
                    .or_else(|| l[digits..].strip_prefix(") "))
            })
            .unwrap_or(l);
        let l = l
            .split_once(' ')
            .filter(|(day, _)| Day::parse(day).is_some())
            .map_or(l, |(_, rest)| rest);
        let l = plain(l);
        l == wanted
            || l.strip_prefix(wanted.as_str()).is_some_and(|rest| {
                let rest = rest.strip_prefix('.').unwrap_or(rest);
                rest.starts_with(" (") && rest.ends_with(')')
            })
    })
}

mod edit;

#[cfg(test)]
mod tests;
