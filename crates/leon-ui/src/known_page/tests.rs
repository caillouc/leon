//! What is known's view-model (PW-20): a card per kind in their folders'
//! order, newest first, a retired item marked, a file Leon cannot read in
//! its folder's card with why, and which files can be retired.

use std::collections::HashMap;
use std::sync::Arc;

use leon_domain::{Item, ProjectId, Unreadable};

use super::{KnownRow, known_page};
use crate::test_data::league;

/// League with `items` (`(file, header)`) and the files Leon cannot read.
fn with(items: &[(&str, &str)], unreadable: &[(&str, &str)]) -> leon_core::Snapshot {
    let mut snapshot = league(&["atlas"], &[]);
    let mut workspaces = HashMap::clone(&snapshot.workspaces);
    let w = workspaces.get_mut(&ProjectId(1)).unwrap();
    w.items = items
        .iter()
        .map(|(file, header)| {
            Item::parse(file, &format!("---\n{header}\n---\nLine of {file}.\n")).unwrap()
        })
        .collect();
    w.unreadable = unreadable
        .iter()
        .map(|(f, why)| Unreadable {
            file: (*f).to_owned(),
            why: (*why).to_owned(),
            bytes: None,
        })
        .collect();
    snapshot.workspaces = Arc::new(workspaces);
    snapshot
}

/// A row as shown: its file, line and meta.
type Shown = (String, String, String);

/// Each card's title and its rows.
fn shown(snapshot: &leon_core::Snapshot) -> Vec<(&'static str, Vec<Shown>)> {
    let (name, sections) = known_page(snapshot, ProjectId(1)).unwrap();
    assert_eq!(name, "league");
    sections
        .into_iter()
        .map(|s| {
            let rows = s
                .rows
                .into_iter()
                .map(|r| (r.file, r.line, r.meta))
                .collect();
            (s.title, rows)
        })
        .collect()
}

fn row(file: &str, meta: &str) -> Shown {
    (file.to_owned(), format!("Line of {file}."), meta.to_owned())
}

/// Every kind has its card, in the folders' order, empty or not; in each,
/// the newest first, undated last; a retired item says so; a file Leon
/// cannot read comes last in its folder's card, with why.
#[test]
fn every_kind_has_its_card_newest_first() {
    let snapshot = with(
        &[
            (
                "lessons/a.md",
                "kind: lesson\nabout: atlas\ndate: 2026-12-01\nstatus: kept",
            ),
            (
                "lessons/b.md",
                "kind: lesson\ndate: 2026-12-05\nstatus: retired",
            ),
            ("lessons/c.md", "kind: lesson\nabout: all"),
            ("lessons/d.md", "kind: lesson\ndate: 2026-12-03"),
            (
                "projects/atlas.md",
                "kind: profile\nabout: atlas\ndate: 2026-12-04",
            ),
            ("records/e.md", "kind: record\ndate: 2026-12-02"),
        ],
        &[
            ("lessons/broken.md", "it has no header"),
            ("decisions/odd.md", "its kind, rumour, is unknown"),
        ],
    );
    let unreadable = |file: &str, why: &str| {
        (
            file.to_owned(),
            file.to_owned(),
            format!("Leon cannot read it: {why}"),
        )
    };
    assert_eq!(
        shown(&snapshot),
        [
            (
                "Profiles",
                vec![row(
                    "projects/atlas.md",
                    "atlas · 2026-12-04 · projects/atlas.md"
                )]
            ),
            (
                "Lessons",
                vec![
                    row("lessons/b.md", "retired · 2026-12-05 · lessons/b.md"),
                    row("lessons/d.md", "2026-12-03 · lessons/d.md"),
                    row("lessons/a.md", "atlas · 2026-12-01 · lessons/a.md"),
                    row("lessons/c.md", "all · lessons/c.md"),
                    unreadable("lessons/broken.md", "it has no header"),
                ]
            ),
            (
                "Decisions",
                vec![unreadable(
                    "decisions/odd.md",
                    "its kind, rumour, is unknown"
                )]
            ),
            ("Feature notes", vec![]),
            (
                "Records",
                vec![row("records/e.md", "2026-12-02 · records/e.md")]
            ),
        ]
    );
}

/// "Retire" on an item still given but a profile; never on a profile, a
/// retired item or a file Leon cannot read.
#[test]
fn retire_is_offered_on_what_is_still_given() {
    let snapshot = with(
        &[
            ("projects/atlas.md", "kind: profile"),
            ("lessons/a.md", "kind: lesson\nstatus: kept"),
            ("lessons/b.md", "kind: lesson\nstatus: retired"),
            ("decisions/c.md", "kind: decision"),
            ("features/d.md", "kind: feature"),
            ("records/e.md", "kind: record"),
        ],
        &[("lessons/broken.md", "it has no header")],
    );
    let (_, sections) = known_page(&snapshot, ProjectId(1)).unwrap();
    let retire: Vec<(String, bool)> = sections
        .into_iter()
        .flat_map(|s| s.rows)
        .map(|r: KnownRow| (r.file.clone(), r.can_retire()))
        .collect();
    let expected = [
        ("projects/atlas.md", false),
        ("lessons/a.md", true),
        ("lessons/b.md", false),
        ("lessons/broken.md", false),
        ("decisions/c.md", true),
        ("features/d.md", true),
        ("records/e.md", true),
    ];
    let expected: Vec<(String, bool)> = expected
        .into_iter()
        .map(|(f, r)| (f.to_owned(), r))
        .collect();
    assert_eq!(retire, expected);
}

/// An ordinary project has no such page.
#[test]
fn an_ordinary_project_has_none() {
    assert_eq!(known_page(&league(&[], &[]), ProjectId(2)), None);
}
