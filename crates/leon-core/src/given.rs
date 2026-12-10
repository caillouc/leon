//! What a conversation of a Project workspace is given with Leon's own rules
//! (CTX-3), the same way in every CLI (I39): in the Project workspace's
//! folder the map (PW-9), in a member's folder that member's view (PW-10).
//! Each stays within its budget, shrinking by itself and saying what it
//! left out (PW-11).

use std::path::Path;

use leon_domain::{
    Binding, Item, ItemKind, Member, Profile, ProjectId, ProjectWorkspace, Section, folder_of,
};

mod cut;
mod place;

use cut::{clip, clip_all, given_text};
pub(crate) use place::places;

/// The most lines the map gives, in the Project workspace's folder.
pub const MAP_LINES: usize = 75;
/// The most lines a member's view gives.
pub const MEMBER_LINES: usize = 20;
/// How many of the newest records the map names.
const RECORDS: usize = 3;

/// The reminder to note what is learned with `remember` (PW-13).
pub const NOTE: &str = "Note what you learn with Leon's `remember` tool, with its source: a \
correction or a rule that would have saved time, a choice the user made, a fact verified about \
a member, a feature across members, a record of what was done.";

const NOT_SOURCES: &str = "Not sources: the members' worktrees, unless the user asks; copies of \
members inside this folder.";

const FOR_A_TASK: &str = "For a task: choose the members by what the user calls them and what \
they own, read projects/<name>.md for where things are, then start an agent in each with its \
folder. Do not explore a project to find out what it is.";

/// A text given, and what its budget left out of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Given {
    /// The text, a line each.
    pub text: String,
    /// What was left out, a few words each; empty when nothing was.
    pub left_out: Vec<String>,
}

/// How the map gives the members, from the longest to the shortest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    /// Up to four lines each: what it is, called, owns, uses.
    Full,
    /// One line each: what it is and what it is called.
    Line,
    /// One line per group, with its members' names and folders.
    Groups,
}

/// The map of Project workspace `w`, called `title`, its members' folders
/// here bound in `here`.
pub fn map(title: &str, w: &ProjectWorkspace, here: (&[Binding], ProjectId)) -> Given {
    let n = w.members.len();
    let head = format!(
        "Project workspace {title}, {n} member{}. This folder holds what is known about them, \
         not their code.",
        if n == 1 { "" } else { "s" }
    );
    let counted = |kind| {
        w.items
            .iter()
            .filter(|i| i.kind == kind && i.is_kept())
            .count()
    };
    let features = counted(ItemKind::Feature);
    let mut end = vec![format!(
        "Features: {features} note{} in features/. Decisions: {} in decisions/.",
        if features == 1 { "" } else { "s" },
        counted(ItemKind::Decision)
    )];
    end.extend(records(w));
    end.push(NOTE.to_owned());
    let lessons = lessons(w, |_| true);
    let room = MAP_LINES.saturating_sub(1 + 2 + end.len());
    // The members go to one line each first, then the oldest lessons go;
    // only when the members alone still do not fit are they given by group.
    let mut form = Form::Full;
    let (mut lines, mut cut) = members(w, here, form);
    if lines.len() + listed(lessons.len()) > room {
        form = Form::Line;
        (lines, cut) = members(w, here, form);
        if lines.len() > room {
            form = Form::Groups;
            (lines, cut) = members(w, here, form);
        }
    }
    let mut left_out = match form {
        Form::Full => Vec::new(),
        Form::Line => vec!["what each member owns and uses".to_owned()],
        Form::Groups => vec!["each member's own line: they are given by group".to_owned()],
    };
    if lines.len() > room {
        // shortcut: the groups past the budget are only counted; a shorter
        // form is needed if Project workspaces of that many groups appear.
        let kept = room.saturating_sub(1);
        let more = lines.len() - kept;
        lines.truncate(kept);
        lines.push(format!("… {more} more groups: see .leon/workspace.toml"));
        left_out.push(format!("{more} groups"));
    }
    let given = fit(lessons.len(), room.saturating_sub(lines.len()));
    if given < lessons.len() {
        left_out.push(oldest(lessons.len() - given, ""));
    }
    let mut text = vec![head, NOT_SOURCES.to_owned(), FOR_A_TASK.to_owned()];
    text.extend(list(
        "Lessons (each a file in lessons/):",
        &lessons[..given],
    ));
    text.extend(end);
    cut += clip_all(&mut text);
    // The members' lines, each member's cut already.
    text.splice(1..1, lines);
    given_text(&text, left_out, cut)
}

/// The view of member `member` of Project workspace `w`, called `title`,
/// whose folder is `home`.
pub fn member_view(title: &str, w: &ProjectWorkspace, member: &Member, home: &Path) -> Given {
    let name = &member.name;
    let profile = w.profile(name).map(Profile::of);
    let section = |s| profile.as_ref().and_then(|p| p.section(s));
    let mut middle = Vec::new();
    let labelled = [
        (
            "Contracts",
            section(Section::Contracts).map(|t| inline(t, ", ")),
        ),
        ("Used by", Some(used_by_text(w, name))),
        (
            "Build and test",
            section(Section::BuildAndTest).map(|t| inline(t, "; ")),
        ),
        (
            "Guides here",
            section(Section::Guides).map(|t| inline(t, ", ")),
        ),
    ];
    for (label, text) in labelled {
        if let Some(text) = text.filter(|t| !t.is_empty()) {
            middle.push(format!("{label}: {text}"));
        }
    }
    let places: Vec<String> = section(Section::WhereThingsAre).map_or_default(|t| {
        t.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect()
    });
    let lessons = lessons(w, |i| {
        i.is_about(name) || member.group.as_deref().is_some_and(|g| i.is_about(g))
    });
    let all = if profile.is_some() {
        format!(
            "All of it: {}, its profile in projects/{name}.md.",
            home.display()
        )
    } else {
        format!("All of it: {}.", home.display())
    };
    // Its places shrink first, then its oldest lessons.
    let room = MEMBER_LINES.saturating_sub(1 + middle.len() + 2);
    let given = fit(lessons.len(), room);
    let shown = fit(places.len(), room - listed(given));
    let mut left_out = Vec::new();
    if shown < places.len() {
        left_out.push(format!(
            "{} line{} of where things are",
            places.len() - shown,
            if places.len() - shown == 1 { "" } else { "s" }
        ));
    }
    if given < lessons.len() {
        left_out.push(oldest(lessons.len() - given, &format!(" about {name}")));
    }
    let what = what_of(member, profile.as_ref());
    let mut text = vec![format!("Project workspace {title} | {name} | {what}")];
    text.extend(list("Where things are:", &places[..shown]));
    text.extend(middle);
    let lessons: Vec<String> = lessons[..given].to_vec();
    text.extend(list(&format!("Lessons for {name}:"), &lessons));
    text.extend([all, NOTE.to_owned()]);
    let cut = clip_all(&mut text);
    given_text(&text, left_out, cut)
}

/// The members of `w` that use member `member`, each with the file where
/// the call is when its profile gives one: worked out from the other
/// profiles' `Uses` section, else their summary's `Uses:` line (PW-10).
pub fn used_by(w: &ProjectWorkspace, member: &str) -> Vec<(String, Option<String>)> {
    let same = |word: &str| {
        word.trim()
            .trim_end_matches('.')
            .eq_ignore_ascii_case(member)
    };
    w.members
        .iter()
        .filter(|m| m.name != member)
        .filter_map(|m| {
            let profile = Profile::of(w.profile(&m.name)?);
            let line = profile.section(Section::Uses).and_then(|uses| {
                uses.lines()
                    .map(|l| l.trim().trim_start_matches("- "))
                    .find(|l| l.split([',', ':', ' ']).next().is_some_and(&same))
            });
            if let Some(line) = line {
                let file = line
                    .rsplit_once(": ")
                    .map(|(_, file)| file.trim().to_owned())
                    .filter(|f| !f.is_empty());
                return Some((m.name.clone(), file));
            }
            profile
                .uses
                .as_deref()
                .is_some_and(|uses| uses.split(',').any(same))
                .then(|| (m.name.clone(), None))
        })
        .collect()
}

/// What a Project workspace's page says of what its conversations are
/// given (PW-11, PW-15).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Budget {
    /// The lines of the map, given in its folder, of [`MAP_LINES`].
    pub map_lines: usize,
    /// What the budgets left out, said once; `None` when nothing was.
    pub left_out: Option<String>,
}

/// What Project workspace `w`'s conversations are given, for its page.
pub fn budget(title: &str, w: &ProjectWorkspace, here: (&[Binding], ProjectId)) -> Budget {
    let home = Path::new("");
    let mut said = Vec::new();
    let map = map(title, w, here);
    if !map.left_out.is_empty() {
        said.push(format!("the map: {}", map.left_out.join(", ")));
    }
    for m in &w.members {
        let view = member_view(title, w, m, home);
        if !view.left_out.is_empty() {
            said.push(format!("{}'s view: {}", m.name, view.left_out.join(", ")));
        }
    }
    Budget {
        map_lines: map.text.lines().count(),
        left_out: (!said.is_empty())
            .then(|| format!("Left out to stay within the budget: {}.", said.join("; "))),
    }
}

/// The lines giving the members in form `form`, each member's line, or
/// its entry in its group's, cut; how many were.
fn members(
    w: &ProjectWorkspace,
    here: (&[Binding], ProjectId),
    form: Form,
) -> (Vec<String>, usize) {
    let folder = |m: &Member| {
        folder_of(here, &m.name).map_or_else(
            || "not on this machine".to_owned(),
            |f| f.display().to_string(),
        )
    };
    let mut lines = Vec::new();
    let mut cut = 0;
    if form == Form::Groups {
        let mut groups: Vec<(Option<&str>, Vec<String>)> = Vec::new();
        for m in &w.members {
            let mut entry = format!("{} ({})", m.name, folder(m));
            cut += usize::from(clip(&mut entry));
            match groups.iter_mut().find(|(g, _)| *g == m.group.as_deref()) {
                Some((_, names)) => names.push(entry),
                None => groups.push((m.group.as_deref(), vec![entry])),
            }
        }
        let grouped = groups.iter().any(|(g, _)| g.is_some());
        for (group, names) in groups {
            let mut label = group
                .unwrap_or(if grouped { "Others" } else { "Members" })
                .to_owned();
            cut += usize::from(clip(&mut label));
            lines.push(format!("{label}: {}", names.join(", ")));
        }
        return (lines, cut);
    }
    for m in &w.members {
        let profile = w.profile(&m.name).map(Profile::of);
        let what = what_of(m, profile.as_ref());
        let p = profile.unwrap_or_default();
        let first = format!("{}  {}  {what}", m.name, folder(m));
        if form == Form::Line {
            lines.push(match &p.called {
                Some(called) => format!("{first} Called: {called}"),
                None => first,
            });
            continue;
        }
        lines.push(first);
        for (label, text) in [("called", &p.called), ("owns", &p.owns), ("uses", &p.uses)] {
            if let Some(text) = text {
                lines.push(format!("  {label}: {text}"));
            }
        }
    }
    cut += clip_all(&mut lines);
    (lines, cut)
}

/// What member `m` is: its profile's line, else its role.
fn what_of(m: &Member, profile: Option<&Profile>) -> String {
    profile
        .map(|p| p.what.clone())
        .or_else(|| m.role.clone())
        .unwrap_or_else(|| "no profile yet".to_owned())
}

/// The lessons given, those `about` keeps, newest first: kept ones, or
/// ones no later step marked (PW-14).
fn lessons(w: &ProjectWorkspace, about: impl Fn(&Item) -> bool) -> Vec<String> {
    let mut items: Vec<&Item> = w
        .items
        .iter()
        .filter(|i| i.kind == ItemKind::Lesson)
        .filter(|i| i.is_kept())
        .filter(|i| about(i))
        .collect();
    items.sort_by(|a, b| (&b.date, &b.file).cmp(&(&a.date, &a.file)));
    items.into_iter().map(|i| i.line.clone()).collect()
}

/// The newest kept records' line, when there is one.
fn records(w: &ProjectWorkspace) -> Option<String> {
    let mut items: Vec<&Item> = w
        .items
        .iter()
        .filter(|i| i.kind == ItemKind::Record && i.is_kept())
        .collect();
    items.sort_by(|a, b| (&b.date, &b.file).cmp(&(&a.date, &a.file)));
    let named: Vec<String> = items
        .iter()
        .take(RECORDS)
        .map(|i| {
            let line = i.line.trim_end_matches('.');
            i.date
                .as_ref()
                .map_or_else(|| line.to_owned(), |d| format!("{d} {line}"))
        })
        .collect();
    (!named.is_empty()).then(|| format!("Records, newest: {}.", named.join("; ")))
}

/// Who uses member `name`, on one line.
fn used_by_text(w: &ProjectWorkspace, name: &str) -> String {
    used_by(w, name)
        .into_iter()
        .map(|(m, file)| file.map_or_else(|| m.clone(), |f| format!("{m} ({f})")))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A section's lines on one, joined by `sep`, their bullets gone.
fn inline(text: &str, sep: &str) -> String {
    text.lines()
        .map(|l| l.trim().trim_start_matches("- ").trim())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(sep)
}

/// A list under `title`, nothing when it is empty.
fn list(title: &str, items: &[String]) -> Vec<String> {
    if items.is_empty() {
        return Vec::new();
    }
    std::iter::once(title.to_owned())
        .chain(items.iter().map(|i| {
            if i.starts_with("- ") {
                i.clone()
            } else {
                format!("- {i}")
            }
        }))
        .collect()
}

/// How many lines `n` items take under their title.
fn listed(n: usize) -> usize {
    if n == 0 { 0 } else { n + 1 }
}

/// How many of `n` items fit in `room` lines, under their title.
fn fit(n: usize, room: usize) -> usize {
    n.min(room.saturating_sub(1))
}

/// "the 2 oldest lessons" and what they are `about`.
fn oldest(n: usize, about: &str) -> String {
    if n == 1 {
        format!("the oldest lesson{about}")
    } else {
        format!("the {n} oldest lessons{about}")
    }
}

#[cfg(test)]
pub(crate) mod tests;
