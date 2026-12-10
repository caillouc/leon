//! A Project workspace, `platform`, what it knows and one of its flows with
//! what its agents noted (PW-14): the "Learned" shots, in Info and in its
//! dialog, and What is known with a file open whole (PW-20).

use std::sync::Arc;

use leon_core::{FlowView, Snapshot};
use leon_domain::{
    Flow, FlowId, Item, ItemKind, Member, NoteKind, Noted, NotedId, Project, ProjectId,
    ProjectWorkspace, Status, Unreadable,
};
use leon_ui::preview::Shot;

use super::hours_ago;

/// The Project workspace's project.
pub const PLATFORM: ProjectId = ProjectId(3);

/// The flow that noted things, of `platform`.
pub const FLOW: FlowId = FlowId(5);

/// The long lesson's file.
const LESSON_FILE: &str = "lessons/2026-12-02-run-the-contract-tests-before-tagging-a-release.md";

/// A file of its own Leon wrote: its text, as `Noted::text` keeps it.
fn own_file(file: &str, kind: ItemKind, (line, detail): (&str, &str)) -> String {
    Item {
        file: file.into(),
        kind,
        about: Some("billing, gateway".into()),
        date: Some("2026-12-02".into()),
        source: Some("the user: \"run them first\", flow \"Ship release 2.4\"".into()),
        status: Some("kept".into()),
        other: Vec::new(),
        line: line.into(),
        detail: detail.into(),
    }
    .render()
}

/// What flow 5 noted, newest last: a long lesson, a fact, a decision whose
/// line is cut in Info, a lesson added to a skill, a record.
fn noted() -> Vec<Noted> {
    let noted = |id, kind, file: &str, line: &str, written: Option<String>, text| Noted {
        id: NotedId(id),
        flow: FLOW,
        kind,
        line: line.into(),
        file: file.into(),
        written,
        text,
        at: hours_ago(10 - id),
        undone: false,
    };
    let lesson = (
        "Run the contract tests against every consumer before tagging a release.",
        "Why: 2.3.0 shipped a renamed field in `invoice.paid` and the gateway kept \
         reading the old one for a day; its own tests passed because they use a \
         recorded copy of the event.\n\n\
         How:\n\
         - `make contract` in billing runs each consumer's recorded expectations \
         against the new schema.\n\
         - A consumer whose expectations are older than its last release is \
         recorded again first (`make record CONSUMER=<name>`).\n\
         - A failure blocks the tag: fix the producer, or release the consumer \
         first.\n\n\
         When it does not apply: a release with no change to any event or \
         endpoint, which the changelog says.",
    );
    let decision = (
        "Version the public events with a schema registry rather than per-topic JSON files, \
         so that every consumer can pin the version it reads",
        "Options: a schema registry; JSON files per topic in each repository.\n\
         Chosen: the registry, in the user's words: \"one place to look\".",
    );
    let decision_file = "decisions/2026-12-02-version-the-public-events-with-a-schema-registry.md";
    let record = (
        "Released 2.4.0 to staging.",
        "Evidence: pipeline 1182, green.",
    );
    let record_file = "records/2026-12-02-released-2-4-0-to-staging.md";
    let fact =
        "The gateway reads its rate limits from config/limits.toml at start, not per request.";
    let skill = "Tag from main only, after the changelog is merged.";
    vec![
        noted(
            1,
            NoteKind::Lesson,
            LESSON_FILE,
            lesson.0,
            None,
            Some(own_file(LESSON_FILE, ItemKind::Lesson, lesson)),
        ),
        noted(
            2,
            NoteKind::Fact,
            "projects/gateway.md",
            fact,
            Some(format!("- 2026-12-03 {fact} (src/limits.rs)")),
            None,
        ),
        noted(
            3,
            NoteKind::Decision,
            decision_file,
            decision.0,
            None,
            Some(own_file(decision_file, ItemKind::Decision, decision)),
        ),
        noted(
            4,
            NoteKind::Lesson,
            ".agents/skills/release/SKILL.md",
            skill,
            Some(format!("- 2026-12-03 {skill} (the user)")),
            None,
        ),
        noted(
            5,
            NoteKind::Record,
            record_file,
            record.0,
            None,
            Some(own_file(record_file, ItemKind::Record, record)),
        ),
    ]
}

/// `s` with the Project workspace `platform`, its flow `flow` and what it
/// noted.
pub fn add(s: &mut Snapshot, flow: Flow) {
    Arc::make_mut(&mut s.projects).push(Project {
        id: PLATFORM,
        name: "platform".into(),
        path: "/code/platform".into(),
        collapsed: false,
    });
    Arc::make_mut(&mut s.flows).push(FlowView {
        flow,
        status: Status::Idle,
        conversations: Vec::new(),
        folders: Vec::new(),
        issues: Vec::new(),
    });
    let member = |name: &str| Member {
        name: name.into(),
        ..Member::default()
    };
    Arc::make_mut(&mut s.workspaces).insert(
        PLATFORM,
        ProjectWorkspace {
            name: "Platform".into(),
            members: vec![member("billing"), member("gateway"), member("web")],
            items: items(),
            unreadable: vec![Unreadable {
                file: UNREADABLE.0.into(),
                why: "its header has no kind".into(),
                bytes: Some(UNREADABLE.1.into()),
            }],
            ..ProjectWorkspace::default()
        },
    );
    s.noted = Arc::new(noted());
}

/// A file Leon cannot read, and its text.
const UNREADABLE: (&str, &str) = (
    "decisions/2026-11-18-a-managed-queue-for-billing-events.md",
    "---\nabout: billing\ndate: 2026-11-18\nsource: the user\n---\nUse a managed queue for \
     billing events, not one we run.\n",
);

/// What `platform` knows: two profiles, two older lessons, one retired,
/// and the files its flow wrote.
fn items() -> Vec<Item> {
    let item = |file: &str, kind, (about, date, status): (&str, &str, &str), line: &str| Item {
        file: file.into(),
        kind,
        about: Some(about.into()),
        date: Some(date.into()),
        source: Some("the user".into()),
        status: Some(status.into()),
        other: Vec::new(),
        line: line.into(),
        detail: String::new(),
    };
    let mut items = vec![
        item(
            "projects/billing.md",
            ItemKind::Profile,
            ("billing", "2026-11-28", "kept"),
            "Invoices, payments and the billing events.",
        ),
        item(
            "projects/gateway.md",
            ItemKind::Profile,
            ("gateway", "2026-11-30", "kept"),
            "The public API gateway: routing, authentication and rate limits.",
        ),
        item(
            "lessons/2026-11-20-deploy-the-gateway-before-billing.md",
            ItemKind::Lesson,
            ("gateway, billing", "2026-11-20", "retired"),
            "Deploy the gateway before billing when an endpoint moves.",
        ),
        item(
            "lessons/2026-11-25-ask-before-renaming-an-event.md",
            ItemKind::Lesson,
            ("all", "2026-11-25", "kept"),
            "Ask before renaming an event: other teams read them.",
        ),
    ];
    items.extend(
        noted()
            .iter()
            .filter_map(|n| Item::parse(&n.file, n.text.as_deref()?).ok()),
    );
    items
}

/// "Learned" in the flow's Info; the dialog on the long lesson, on a short
/// fact, and saying why it was not saved.
pub fn shots() -> Vec<(String, Shot)> {
    let lesson = noted().remove(0).text.unwrap_or_default();
    vec![
        ("learned-info".to_owned(), Shot::Learned(FLOW, None, None)),
        ("known".to_owned(), Shot::Known(PLATFORM, None)),
        (
            "known-file".to_owned(),
            Shot::Known(PLATFORM, Some((LESSON_FILE, lesson))),
        ),
        (
            "known-unreadable".to_owned(),
            Shot::Known(PLATFORM, Some((UNREADABLE.0, UNREADABLE.1.to_owned()))),
        ),
        (
            "learned-lesson".to_owned(),
            Shot::Learned(FLOW, Some(NotedId(1)), None),
        ),
        (
            "learned-fact".to_owned(),
            Shot::Learned(FLOW, Some(NotedId(2)), None),
        ),
        (
            "learned-error".to_owned(),
            Shot::Learned(
                FLOW,
                Some(NotedId(3)),
                Some(
                    "Could not save \"Version the public events with a schema registry rather \
                     than per-topic JSON files, so that every consumer can pin the version it \
                     reads\": decisions/2026-12-02-version-the-public-events-with-a-schema-\
                     registry.md changed since it was noted: edit it by hand",
                ),
            ),
        ),
    ]
}
