use super::{Keep, Note, NoteKind, add_learned, fact_profile, keep, remove_learned};
use crate::{Day, Item, ItemKind, Member, ProjectWorkspace};

const SKILL: &str = "---\nname: release\n---\nRelease a member.\n\n1. Tag it.\n";

const ATLAS: &str = "---\nkind: profile\n---\nMatch results API.\n\nOwns: matches.\n\n## Runs\nproduction from main\n";

/// League: atlas (group core, with a profile) and hermes (no profile), one
/// lesson kept.
fn league() -> ProjectWorkspace {
    let parse = |file: &str, text: &str| Item::parse(file, text).unwrap();
    ProjectWorkspace {
        name: "League".into(),
        members: vec![
            Member {
                name: "atlas".into(),
                group: Some("core".into()),
                ..Member::default()
            },
            Member {
                name: "hermes".into(),
                ..Member::default()
            },
        ],
        items: vec![
            parse("projects/atlas.md", ATLAS),
            parse(
                "lessons/2026-12-01-check-every-consumer.md",
                "---\nkind: lesson\nstatus: kept\n---\nCheck every consumer.\n",
            ),
        ],
        ..ProjectWorkspace::default()
    }
}

fn note(kind: NoteKind, line: &str) -> Note {
    Note {
        kind,
        line: line.into(),
        about: None,
        skill: None,
        detail: None,
        source: Some("the user: \"start it first\"".into()),
        for_later: Some(true),
    }
}

/// `note` kept in League, the skill's or the profile's raw text given as
/// the core reads it.
fn kept(note: &Note) -> Result<Keep, String> {
    let day = Day::parse("2026-12-05").unwrap();
    let w = league();
    let target = if note.skill.as_deref() == Some("release") {
        Some((".agents/skills/release/SKILL.md", SKILL))
    } else {
        fact_profile(note, &w).map(|p| (p.file.as_str(), ATLAS))
    };
    keep(note, &w, target, ("Retry time", day))
}

/// Each kind but a fact is a file of its own, in its kind's folder, named
/// by its date and line, its source naming the flow.
#[test]
fn each_kind_is_kept_in_its_place() {
    let cases = [
        (
            NoteKind::Lesson,
            "lessons/2026-12-05-start-the-database-first.md",
            ItemKind::Lesson,
        ),
        (
            NoteKind::Decision,
            "decisions/2026-12-05-start-the-database-first.md",
            ItemKind::Decision,
        ),
        (
            NoteKind::Feature,
            "features/2026-12-05-start-the-database-first.md",
            ItemKind::Feature,
        ),
        (
            NoteKind::Record,
            "records/2026-12-05-start-the-database-first.md",
            ItemKind::Record,
        ),
    ];
    for (kind, file, item_kind) in cases {
        let mut n = note(kind, "Start the database  first.");
        n.about = Some("atlas, core".into());
        n.detail = Some("Why: the tests read it.\r\n".into());
        let Ok(Keep::New(item)) = kept(&n) else {
            panic!("{kind:?}: {:?}", kept(&n));
        };
        assert_eq!(
            (item.file.as_str(), item.kind, item.line.as_str()),
            (file, item_kind, "Start the database first."),
            "{kind:?}"
        );
        assert_eq!(item.about.as_deref(), Some("atlas, core"));
        assert_eq!(item.date.as_deref(), Some("2026-12-05"));
        assert_eq!(
            item.source.as_deref(),
            Some("the user: \"start it first\", flow \"Retry time\"")
        );
        assert_eq!(item.status.as_deref(), Some("kept"));
        assert_eq!(item.detail, "Why: the tests read it.");
    }
    // About nothing named: about all.
    let Ok(Keep::New(item)) = kept(&note(NoteKind::Lesson, "Run make sync")) else {
        panic!()
    };
    assert_eq!(item.about.as_deref(), Some("all"));
}

/// A fact is one line under "Learned" in its member's profile; a lesson
/// about a skill one in the skill.
#[test]
fn a_fact_and_a_skill_s_lesson_are_a_line_added() {
    let mut fact = note(NoteKind::Fact, "The event is built in services/match.go.");
    fact.about = Some("atlas".into());
    fact.source = Some("services/match.go".into());
    let line =
        "- 2026-12-05 The event is built in services/match.go. (services/match.go)".to_owned();
    assert_eq!(
        kept(&fact),
        Ok(Keep::Line {
            file: "projects/atlas.md".into(),
            text: format!("{ATLAS}\n## Learned\n{line}\n"),
            line: line.clone(),
        })
    );

    let mut lesson = note(NoteKind::Lesson, "Tag from main only.");
    lesson.skill = Some("release".into());
    let Ok(keep) = kept(&lesson) else {
        panic!("{:?}", kept(&lesson));
    };
    let line = "- 2026-12-05 Tag from main only. (the user: \"start it first\")";
    assert_eq!(
        keep,
        Keep::Line {
            file: ".agents/skills/release/SKILL.md".into(),
            text: format!("{SKILL}\n## Learned\n{line}\n"),
            line: line.into(),
        }
    );
    assert_eq!(
        keep.place(),
        (".agents/skills/release/SKILL.md", Some(line))
    );
}

/// What is refused says why, for the agent.
#[test]
fn what_is_refused_says_why() {
    let with = |kind, line: &str, change: fn(&mut Note)| {
        let mut n = note(kind, line);
        change(&mut n);
        n
    };
    let cases = [
        (
            "a lesson about this change only",
            with(NoteKind::Lesson, "Fix the typo", |n| {
                n.for_later = Some(false);
            }),
            "a lesson is a rule for later work",
        ),
        (
            "a lesson not saying it holds later",
            with(NoteKind::Lesson, "Fix the typo", |n| n.for_later = None),
            "set `for_later_work` to true",
        ),
        (
            "no source",
            with(NoteKind::Decision, "Events", |n| n.source = None),
            "give its `source`",
        ),
        (
            "a blank source",
            with(NoteKind::Record, "Released", |n| {
                n.source = Some(" ".into());
            }),
            "give its `source`",
        ),
        (
            "a lesson already kept",
            with(NoteKind::Lesson, "check every  consumer", |_| {}),
            "already kept in lessons/2026-12-01-check-every-consumer.md",
        ),
        (
            "a fact already in the profile",
            with(NoteKind::Fact, "Owns: matches", |n| {
                n.about = Some("atlas".into());
            }),
            "already in atlas's profile",
        ),
        (
            "a skill's lesson already in it",
            with(NoteKind::Lesson, "Tag it", |n| {
                n.skill = Some("release".into());
            }),
            "already in the skill release",
        ),
        (
            "a skill it does not have",
            with(NoteKind::Lesson, "Tag it", |n| {
                n.skill = Some("deploy".into());
            }),
            "deploy is not one of",
        ),
        (
            "a member it does not have",
            with(NoteKind::Feature, "Retry", |n| {
                n.about = Some("atlas, zeus".into());
            }),
            "zeus is no member or group",
        ),
        (
            "a fact about no member",
            with(NoteKind::Fact, "It runs", |_| {}),
            "a fact is about one member",
        ),
        (
            "a fact about a member without a profile",
            with(NoteKind::Fact, "It runs", |n| {
                n.about = Some("hermes".into());
            }),
            "hermes has no profile yet",
        ),
    ];
    for (case, note, why) in cases {
        let refused = kept(&note).unwrap_err();
        assert!(refused.starts_with("Not kept: "), "{case}: {refused}");
        assert!(refused.contains(why), "{case}: {refused}");
    }
}

#[test]
fn a_learned_line_is_added_and_removed() {
    let line = "- 2026-12-05 It runs.";
    let cases = [
        ("", format!("## Learned\n{line}")),
        (
            "Text\n\n## Runs\nmain",
            format!("Text\n\n## Runs\nmain\n\n## Learned\n{line}"),
        ),
        ("Text\n", format!("Text\n\n## Learned\n{line}\n")),
        (
            "## Learned\n- old\n\n## Runs\nmain",
            format!("## Learned\n- old\n{line}\n\n## Runs\nmain"),
        ),
    ];
    for (text, expected) in cases {
        let added = add_learned(text, line);
        assert_eq!(added, expected, "{text:?}");
        assert_eq!(
            remove_learned(&added, line).as_deref(),
            Some(text),
            "{text:?}"
        );
    }
    assert_eq!(remove_learned("## Learned\n- old\n", line), None);
    // A section emptied between two others goes, the sections still apart.
    assert_eq!(
        remove_learned(&format!("A\n\n## Learned\n{line}\n\n## Runs\nmain"), line).as_deref(),
        Some("A\n\n## Runs\nmain")
    );
}

/// The rest of the text stays byte for byte, its CRLF line breaks, an
/// indented header value and quoted values included; Undo gives it back
/// whole (PW-14).
#[test]
fn a_learned_line_keeps_the_rest_byte_for_byte() {
    let text = "---\r\nkind: profile\r\nabout:\r\n  atlas\r\nsource: \"the user\"\r\n---\r\n\
                Match results API.\r\n\r\n## Runs\r\nproduction from main\r\n";
    let line = "- 2026-12-05 It runs. (a.go)";
    let added = add_learned(text, line);
    assert_eq!(added, format!("{text}\r\n## Learned\r\n{line}\r\n"));
    assert_eq!(remove_learned(&added, line).as_deref(), Some(text));
}

/// A fact is already kept only when a whole line says it, not when a
/// longer line holds its words (PW-13).
#[test]
fn a_fact_already_kept_is_a_whole_line() {
    let fact = |line: &str| Note {
        about: Some("atlas".into()),
        ..note(NoteKind::Fact, line)
    };
    assert!(matches!(kept(&fact("Owns: match")), Ok(Keep::Line { .. })));
    assert!(matches!(kept(&fact("matches")), Ok(Keep::Line { .. })));
    assert!(kept(&fact("owns:  matches")).is_err());
    let Ok(Keep::Line { text, .. }) = kept(&fact("It runs on Postgres")) else {
        panic!()
    };
    // A learned line, with its date and source, says it too.
    let mut w = league();
    w.items[0] = Item::parse("projects/atlas.md", &text).unwrap();
    let again = keep(
        &fact("It runs on Postgres."),
        &w,
        Some(("projects/atlas.md", &text)),
        ("Retry time", Day::parse("2026-12-06").unwrap()),
    );
    assert!(again.unwrap_err().contains("already in atlas's profile"));
}
