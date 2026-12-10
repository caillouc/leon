//! The map, a member's view, "used by" and the budget (PW-9 to PW-11).

use std::path::{Path, PathBuf};

use leon_domain::{Binding, Item, Member, ProjectId, ProjectWorkspace};

use super::{MAP_LINES, MEMBER_LINES, budget, map, member_view, used_by};

const LEAGUE: ProjectId = ProjectId(2);

fn item(file: &str, header: &str, body: &str) -> Item {
    Item::parse(file, &format!("---\n{header}\n---\n{body}\n")).unwrap()
}

fn member(name: &str, role: Option<&str>, group: Option<&str>) -> Member {
    Member {
        name: name.into(),
        role: role.map(Into::into),
        group: group.map(Into::into),
        ..Member::default()
    }
}

/// League: atlas and hermes bound here with profiles, stats not on this
/// machine and without one; lessons, records and notes, a lesson, a
/// record and a decision retired, so never given nor counted (PW-20).
pub(crate) fn league() -> ProjectWorkspace {
    ProjectWorkspace {
        name: "League".into(),
        members: vec![
            Member {
                repository: Some("gitlab.com/acme/api".into()),
                ..member("atlas", None, None)
            },
            member("hermes", None, None),
            member("stats", Some("Standings"), None),
        ],
        items: vec![
            item(
                "projects/atlas.md",
                "kind: profile\nabout: atlas\ndate: 2026-12-04",
                "Match results API.\n\nCalled: \"the API\", \"results\"\n\
                 Owns: matches, results, the match.finished event\nUses: stats, mercury\n\n\
                 ## Where things are\n- Match lifecycle: services/match.go\n\
                 - Public API: api/openapi.yaml\n\n## Contracts\n- api/openapi.yaml\n- events/\n\n\
                 ## Uses\n- stats, for standings: clients/stats.go\n\n\
                 ## Build and test\nmake test (needs the local database)\n\n\
                 ## Guides\n- AGENTS.md\n- docs/contracts.md",
            ),
            item(
                "projects/hermes.md",
                "kind: profile\nabout: hermes",
                "Notifications.\n\nCalled: \"the bot\", \"alerts\"\nOwns: alerts, Discord delivery\n\
                 Uses: atlas\n\n## Uses\n- atlas, for results: worker/results.py",
            ),
            item(
                "lessons/2026-12-04-start-the-database.md",
                "kind: lesson\nabout: atlas\ndate: 2026-12-04\nstatus: kept",
                "Start the local database before the tests.",
            ),
            item(
                "lessons/2026-12-05-bot.md",
                "kind: lesson\nabout: all\ndate: 2026-12-05",
                "\"Bot\" alone can mean hermes or the Steam bots of atlas: read the context.",
            ),
            item(
                "lessons/2026-12-01-old.md",
                "kind: lesson\nabout: all\ndate: 2026-12-01\nstatus: retired",
                "A rule no longer true.",
            ),
            item(
                "records/2026-12-03-results-audit.md",
                "kind: record\ndate: 2026-12-03",
                "Results audit.",
            ),
            item(
                "records/2026-12-04-retry-time-released.md",
                "kind: record\ndate: 2026-12-04",
                "Retry time released.",
            ),
            item("features/a.md", "kind: feature", "Standings."),
            item("features/b.md", "kind: feature", "Alerts."),
            item("decisions/a.md", "kind: decision", "Use glab."),
            item(
                "decisions/b.md",
                "kind: decision\nstatus: retired",
                "Use gh only.",
            ),
            item(
                "records/2026-12-05-retired.md",
                "kind: record\ndate: 2026-12-05\nstatus: retired",
                "Retired record.",
            ),
        ],
        ..ProjectWorkspace::default()
    }
}

/// atlas and hermes bound here.
pub(crate) fn bound() -> Vec<Binding> {
    [("atlas", "/src/atlas"), ("hermes", "/src/hermes/worker")]
        .map(|(member, folder)| Binding {
            workspace: LEAGUE,
            member: member.into(),
            folder: PathBuf::from(folder),
        })
        .to_vec()
}

fn expected(fixture: &str) -> String {
    fixture.replace("\r\n", "\n").trim_end().to_owned()
}

#[test]
fn the_map_of_a_small_project_workspace() {
    let given = map("League", &league(), (&bound(), LEAGUE));
    assert_eq!(given.text, expected(include_str!("map.txt")));
    assert_eq!(given.left_out, Vec::<String>::new());
}

#[test]
fn a_member_s_view_with_and_without_a_profile() {
    let w = league();
    let home = Path::new("/docs/league");
    let atlas = member_view("League", &w, &w.members[0], home);
    assert_eq!(atlas.text, expected(include_str!("atlas.txt")));
    let stats = member_view("League", &w, &w.members[2], home);
    assert_eq!(stats.text, expected(include_str!("stats.txt")));
}

/// A lesson about several members, or a member and a group, reaches each
/// one's view, and no other (PW-10).
#[test]
fn a_lesson_about_several_members_reaches_each_view() {
    let mut w = league();
    w.members[2].group = Some("payments".into());
    w.items.push(item(
        "lessons/2026-12-06-both.md",
        "kind: lesson\nabout: hermes, atlas\ndate: 2026-12-06",
        "Release hermes after atlas.",
    ));
    w.items.push(item(
        "lessons/2026-12-07-group.md",
        "kind: lesson\nabout: atlas, payments\ndate: 2026-12-07",
        "Amounts are in cents.",
    ));
    let home = Path::new("/docs/league");
    let lessons = |m: usize| {
        let view = member_view("League", &w, &w.members[m], home).text;
        ["Release hermes after atlas.", "Amounts are in cents."]
            .map(|l| view.contains(&format!("- {l}")))
    };
    assert_eq!(lessons(0), [true, true], "atlas");
    assert_eq!(lessons(1), [true, false], "hermes");
    assert_eq!(lessons(2), [false, true], "stats, in payments");
}

#[test]
fn used_by_is_worked_out_from_the_other_profiles() {
    let w = league();
    let cases = [
        // From a `Uses` section line, with its file.
        ("atlas", vec![("hermes", Some("worker/results.py"))]),
        ("stats", vec![("atlas", Some("clients/stats.go"))]),
        // From nobody: hermes is in no profile's uses.
        ("hermes", vec![]),
        // From the summary's `Uses:` line alone, any case, its full stop
        // gone; never from its own profile.
        ("Mercury", vec![("atlas", None)]),
    ];
    for (name, users) in cases {
        let users: Vec<(String, Option<String>)> = users
            .into_iter()
            .map(|(m, f)| (m.to_owned(), f.map(str::to_owned)))
            .collect();
        assert_eq!(used_by(&w, name), users, "{name}");
    }
}

/// `members` members with a full profile, in groups of `group` (none when
/// 0), and `lessons` lessons about all, the first the oldest.
fn crowd(members: usize, group: usize, lessons: usize) -> ProjectWorkspace {
    let mut w = ProjectWorkspace {
        name: "Crowd".into(),
        ..ProjectWorkspace::default()
    };
    for n in 0..members {
        let name = format!("m{n}");
        let group = (group > 0).then(|| format!("g{}", n / group));
        w.members.push(member(&name, None, group.as_deref()));
        w.items.push(item(
            &format!("projects/{name}.md"),
            "kind: profile",
            "A service.\n\nCalled: \"it\"\nOwns: things\nUses: m0",
        ));
    }
    for n in 0..lessons {
        w.items.push(item(
            &format!("lessons/l{n:03}.md"),
            &format!(
                "kind: lesson\ndate: 2026-{:02}-{:02}",
                1 + n / 28,
                1 + n % 28
            ),
            &format!("Lesson {n}."),
        ));
    }
    w
}

/// The members go to one line each, then the oldest lessons go, and only
/// when the members alone do not fit are they given by group (PW-11).
#[test]
fn the_map_shrinks_by_itself_within_its_budget() {
    let line = "what each member owns and uses";
    let groups = "each member's own line: they are given by group";
    let cases: [(&str, ProjectWorkspace, Vec<&str>); 6] = [
        ("all of it", crowd(5, 0, 3), vec![]),
        ("one line per member", crowd(20, 0, 5), vec![line]),
        (
            "the oldest lessons go before the members are grouped",
            crowd(40, 10, 80),
            vec![line, "the 51 oldest lessons"],
        ),
        (
            "one line per group once one line each does not fit",
            crowd(80, 10, 5),
            vec![groups],
        ),
        (
            "grouped, and the oldest lessons go",
            crowd(80, 10, 80),
            vec![groups, "the 19 oldest lessons"],
        ),
        (
            "past a group per line, the groups are counted",
            crowd(100, 1, 2),
            vec![groups, "31 groups", "the 2 oldest lessons"],
        ),
    ];
    for (case, w, left) in cases {
        let given = map("Crowd", &w, (&[], LEAGUE));
        let lines = given.text.lines().count();
        assert!(lines <= MAP_LINES, "{case}: {lines} lines");
        assert_eq!(given.left_out, left, "{case}");
    }
    // The newest lessons stay, beside a line per member.
    let given = map("Crowd", &crowd(40, 10, 80), (&[], LEAGUE));
    assert!(given.text.contains("- Lesson 79."));
    assert!(given.text.contains("- Lesson 51."));
    assert!(!given.text.contains("- Lesson 50."));
}

#[test]
fn a_member_s_view_shrinks_by_itself_within_its_budget() {
    // atlas with `places` lines of where things are and `lessons` about it.
    let view = |places: usize, lessons: usize| {
        let mut w = crowd(0, 0, 0);
        w.members.push(member("atlas", None, None));
        let places: Vec<String> = (0..places)
            .map(|n| format!("- Part {n}: src/{n}.rs"))
            .collect();
        let body = format!(
            "Match results API.\n\n## Where things are\n{}",
            places.join("\n")
        );
        w.items
            .push(item("projects/atlas.md", "kind: profile", &body));
        for n in 0..lessons {
            w.items.push(item(
                &format!("lessons/{n:02}.md"),
                &format!("kind: lesson\nabout: atlas\ndate: 2026-12-{:02}", n + 1),
                &format!("Lesson {n}."),
            ));
        }
        member_view("Crowd", &w, &w.members[0].clone(), Path::new("/docs"))
    };
    let cases = [
        ("all of it", view(5, 2), vec![]),
        (
            "where things are shrinks first",
            view(30, 2),
            vec!["17 lines of where things are".to_owned()],
        ),
        (
            "then the oldest lessons go",
            view(30, 30),
            vec![
                "30 lines of where things are".to_owned(),
                "the 14 oldest lessons about atlas".to_owned(),
            ],
        ),
    ];
    for (case, given, left) in cases {
        let lines = given.text.lines().count();
        assert!(lines <= MEMBER_LINES, "{case}: {lines} lines");
        assert_eq!(given.left_out, left, "{case}");
    }
}

/// The map's lines, and what was left out said once.
#[test]
fn what_was_left_out_is_said_once() {
    let said = budget("League", &league(), (&bound(), LEAGUE));
    let given = map("League", &league(), (&bound(), LEAGUE));
    assert_eq!(said.map_lines, given.text.lines().count());
    assert_eq!(said.left_out, None);
    let crowd = budget("Crowd", &crowd(20, 0, 5), (&[], LEAGUE));
    assert!(crowd.map_lines <= MAP_LINES, "{}", crowd.map_lines);
    assert_eq!(
        crowd.left_out.as_deref(),
        Some("Left out to stay within the budget: the map: what each member owns and uses.")
    );
}

/// A line from the files past 200 characters is cut, in the map and in a
/// member's view, and counted in what was left out; Leon's own are whole,
/// and so is a group's line, each member's entry in it cut instead.
#[test]
fn a_long_line_is_cut_and_said() {
    use super::{FOR_A_TASK, NOT_SOURCES, NOTE};
    let mut w = league();
    w.members[2].role = Some("é".repeat(300));
    w.items.push(item(
        "lessons/2026-12-06-long.md",
        "kind: lesson\nabout: stats\ndate: 2026-12-06",
        &"word ".repeat(100),
    ));
    let map = map("League", &w, (&bound(), LEAGUE));
    let view = member_view("League", &w, &w.members[2], Path::new("/docs/league"));
    for given in [&map, &view] {
        assert!(
            given
                .text
                .lines()
                .filter(|l| ![NOTE, NOT_SOURCES, FOR_A_TASK].contains(l))
                .all(|l| l.chars().count() <= 200),
            "{}",
            given.text
        );
        assert!(given.text.contains('…'), "{}", given.text);
        assert_eq!(given.left_out, ["the end of 2 long lines"]);
    }
    assert!(map.text.contains(NOTE) && map.text.contains(FOR_A_TASK));

    let mut w = crowd(80, 10, 0);
    w.members[0].name = "m".repeat(300);
    let given = super::map("Crowd", &w, (&[], LEAGUE));
    assert_eq!(
        given.left_out,
        [
            "each member's own line: they are given by group",
            "the end of 1 long line"
        ]
    );
    assert!(given.text.contains("m1 (not on this machine)"));
}
