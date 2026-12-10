//! What a Project workspace knows, read and edited file by file by the
//! user (PW-20): opened whole and saved whole only while unchanged and
//! readable, an unreadable file fixed, an item retired, a file deleted;
//! the Project workspace read again after each, so the map follows; and
//! "Undo" of what a flow noted still refusing what was changed here.

use leon_domain::{Item, NoteKind, Unreadable};

use super::agents::call;
use super::given::{flow_in, league, told};
use super::remember::{caller, league_files, note};
use super::workspaces::FakeFiles;
use super::*;
use crate::ports::{AppToolCall, WorkspaceFiles};

const LESSON: &str = "lessons/2026-12-04-start-the-database.md";
const FOLDER: &str = "/docs/league";

/// League's item `file`, as its files hold it.
fn item(files: &FakeFiles, file: &str) -> Option<Item> {
    league_files(files)
        .items
        .into_iter()
        .find(|i| i.file == file)
}

/// League's file `file` as listed: its item, or what Leon cannot read.
fn listed(files: &FakeFiles, file: &str) -> Result<Item, Unreadable> {
    let w = league_files(files);
    w.file(file).unwrap().cloned().map_err(Clone::clone)
}

/// File `file` of League opened: its text, read whole.
async fn open(h: &Harness, league: ProjectId, file: &str) -> Option<String> {
    let sent = h.core.snapshot().known_text.0;
    h.core.send(Intent::OpenKnown(league, file.into()));
    let s = until(&h.core, "opened", |s| s.known_text.0 > sent).await;
    let opened = s.known_text.1.clone()?;
    assert_eq!((opened.workspace, opened.file.as_str()), (league, file));
    opened.text.clone()
}

/// `text` saved in `file`, `opened` when opened: why not, when not.
async fn save(
    h: &Harness,
    league: ProjectId,
    file: &str,
    opened: &str,
    text: &str,
) -> Option<String> {
    let sent = h.core.snapshot().item_saved.0;
    h.core.send(Intent::SaveKnown {
        workspace: league,
        file: file.into(),
        opened: opened.into(),
        text: text.into(),
    });
    let s = until(&h.core, "saved or not", |s| s.item_saved.0 > sent).await;
    s.item_saved.1.clone()
}

/// What the user is told next, once it names `file`.
async fn told_of(h: &Harness, file: &str) -> String {
    let s = until(&h.core, "told", |s| {
        s.flash.as_ref().is_some_and(|(_, f)| f.contains(file))
    })
    .await;
    s.flash.clone().unwrap().1
}

/// A file opens whole, header included; saved whole, the Project
/// workspace is read again and the next conversation is given it.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_opens_whole_and_is_saved_whole() {
    let (h, league, files) = league().await;
    let opened = open(&h, league, LESSON).await.unwrap();
    assert_eq!(opened, item(&files, LESSON).unwrap().render());
    let text = opened
        .replace("about: atlas", "about: atlas, hermes")
        .replace(
            "Start the local database",
            "Start the database and the queue",
        );
    assert_eq!(save(&h, league, LESSON, &opened, &text).await, None);
    let saved = item(&files, LESSON).unwrap();
    assert_eq!(saved, Item::parse(LESSON, &text).unwrap());
    let s = h.core.snapshot();
    assert!(s.workspaces[&league].items.contains(&saved));
    flow_in(&h, league, BackendKind::ClaudeCode, 1).await;
    let given = told(&h, 0).unwrap();
    assert!(
        given.contains("Start the database and the queue"),
        "{given}"
    );
    assert!(!given.contains("Start the local database"), "{given}");
}

/// Nothing is written over a file changed since it was opened, nor what
/// Leon could not read; the dialog is told why.
#[tokio::test(flavor = "multi_thread")]
async fn what_changed_or_cannot_be_read_is_not_saved() {
    let (h, league, files) = league().await;
    let opened = open(&h, league, LESSON).await.unwrap();
    let edited = opened.replace("Start the local", "Start the");
    let mut theirs = item(&files, LESSON).unwrap();
    theirs.detail = "Why: an agent wrote it.".into();
    files.write_item(Path::new(FOLDER), &theirs).unwrap();
    let said = save(&h, league, LESSON, &opened, &edited).await.unwrap();
    assert!(
        said.contains(&format!(
            "Could not save {LESSON}: {LESSON} changed since it was opened"
        )),
        "{said}"
    );
    assert_eq!(item(&files, LESSON), Some(theirs));

    let opened = open(&h, league, LESSON).await.unwrap();
    let before = league_files(&files);
    for (text, why) in [
        ("Start the database.\n", "it has no header"),
        ("", "it has no header"),
        ("---\nkind: lesson\n---\n\n", "no line that says it all"),
        (
            "---\nkind: decision\n---\nUse glab.\n",
            "a decision is kept in decisions/, not lessons/",
        ),
    ] {
        let said = save(&h, league, LESSON, &opened, text).await.unwrap();
        assert!(said.contains(why), "{said}");
        assert_eq!(league_files(&files), before);
    }
}

/// A file Leon cannot read opens as it is, and saved readable it is an
/// item again, on the page and in the map.
#[tokio::test(flavor = "multi_thread")]
async fn an_unreadable_file_is_fixed_by_saving_it() {
    let (h, league, files) = league().await;
    let file = "lessons/2026-12-06-broken.md";
    let broken = "kind: lesson\nAlways tag from main.\n";
    files.write_text(Path::new(FOLDER), file, broken).unwrap();
    assert_eq!(open(&h, league, file).await.as_deref(), Some(broken));
    let fixed = "---\nkind: lesson\n---\nAlways tag from main.\n";
    assert_eq!(save(&h, league, file, broken, fixed).await, None);
    let w = &h.core.snapshot().workspaces[&league];
    assert!(w.unreadable.is_empty(), "{:?}", w.unreadable);
    assert_eq!(w.file(file).unwrap().unwrap().line, "Always tag from main.");
    flow_in(&h, league, BackendKind::ClaudeCode, 1).await;
    assert!(told(&h, 0).unwrap().contains("Always tag from main."));
}

/// Retired, its status alone changes and it is no longer given; one that
/// changed since it was listed is left as it is, and the user told.
#[tokio::test(flavor = "multi_thread")]
async fn a_retired_item_is_no_longer_given() {
    let (h, league, files) = league().await;
    let listed = item(&files, LESSON).unwrap();
    h.core.send(Intent::RetireKnown(league, listed.clone()));
    until(&h.core, "retired", |s| {
        s.workspaces[&league]
            .file(LESSON)
            .is_some_and(|i| i.is_ok_and(|i| !i.is_kept()))
    })
    .await;
    let retired = item(&files, LESSON).unwrap();
    assert_eq!(retired.status.as_deref(), Some("retired"));
    assert_eq!(
        Item {
            status: listed.status.clone(),
            ..retired
        },
        listed
    );
    flow_in(&h, league, BackendKind::ClaudeCode, 1).await;
    let given = told(&h, 0).unwrap();
    assert!(!given.contains(&listed.line), "{given}");

    let bot = "lessons/2026-12-05-bot.md";
    let listed = item(&files, bot).unwrap();
    let mut theirs = listed.clone();
    theirs.line = "\"Bot\" means hermes.".into();
    files.write_item(Path::new(FOLDER), &theirs).unwrap();
    h.core.send(Intent::RetireKnown(league, listed));
    let said = told_of(&h, bot).await;
    assert!(
        said.contains(&format!(
            "Could not retire {bot}: it changed since it was listed"
        )),
        "{said}"
    );
    assert_eq!(item(&files, bot), Some(theirs));
}

/// Deleted after its confirmation: an item, a profile or a file Leon
/// cannot read is removed; one that changed since it was listed stays.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_is_deleted_while_as_listed() {
    let (h, league, files) = league().await;
    let broken = "lessons/2026-12-06-broken.md";
    files
        .write_text(Path::new(FOLDER), broken, "no header\n")
        .unwrap();
    for file in [LESSON, "projects/hermes.md", broken] {
        h.core
            .send(Intent::DeleteKnown(league, listed(&files, file)));
        until(&h.core, "deleted", |s| {
            s.workspaces[&league].file(file).is_none()
        })
        .await;
        assert_eq!(league_files(&files).file(file), None, "{file}");
    }
    let record = "records/2026-12-03-results-audit.md";
    let was = listed(&files, record);
    let mut theirs = item(&files, record).unwrap();
    theirs.detail = "Evidence: the report.".into();
    files.write_item(Path::new(FOLDER), &theirs).unwrap();
    h.core.send(Intent::DeleteKnown(league, was));
    let said = told_of(&h, record).await;
    assert!(said.contains("Could not delete"), "{said}");
    assert_eq!(item(&files, record), Some(theirs));
}

/// A file Leon cannot read, rewritten since it was listed with the same
/// fault, is not deleted: its bytes are compared, not only why.
#[tokio::test(flavor = "multi_thread")]
async fn an_unreadable_file_rewritten_since_is_not_deleted() {
    let (h, league, files) = league().await;
    let (folder, broken) = (Path::new(FOLDER), "lessons/2026-12-06-broken.md");
    files.write_text(folder, broken, "no header\n").unwrap();
    let was = listed(&files, broken);
    let theirs = "An agent's new text, without a header either.\n";
    files.write_text(folder, broken, theirs).unwrap();
    assert_eq!(
        listed(&files, broken).unwrap_err().why,
        was.as_ref().unwrap_err().why
    );
    h.core.send(Intent::DeleteKnown(league, was));
    let said = told_of(&h, broken).await;
    assert!(
        said.contains(&format!(
            "Could not delete {broken}: it changed since it was listed"
        )),
        "{said}"
    );
    assert_eq!(files.read_text(folder, broken).unwrap(), theirs);
}

/// A file that cannot be opened: the answer names it, without text, and
/// the user is told why.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_cannot_be_opened_is_named_in_the_answer() {
    let (h, league, _files) = league().await;
    let gone = "lessons/2026-12-06-gone.md";
    assert_eq!(open(&h, league, gone).await, None);
    let said = told_of(&h, gone).await;
    assert!(said.contains(&format!("Could not open {gone}")), "{said}");
}

/// What a flow noted, then its file deleted here (its own, or the profile
/// a fact is a line of): its row goes from "Learned", in the store too, so
/// it stays gone after a restart; a row on another file stays. One only
/// edited here keeps its row, and its "Undo" refuses.
#[tokio::test(flavor = "multi_thread")]
async fn deleting_a_file_drops_what_was_learned_in_it() {
    let (h, league, files) = league().await;
    flow_in(&h, league, BackendKind::ClaudeCode, 1).await;
    for n in [
        note(NoteKind::Lesson, "Run make sync first.", Some("atlas")),
        note(NoteKind::Decision, "Results are final.", Some("atlas")),
        note(NoteKind::Fact, "It listens on 8080.", Some("atlas")),
        note(NoteKind::Record, "Released 2.1.", Some("atlas")),
    ] {
        call(&h, caller(&h, 0), AppToolCall::Remember(n))
            .await
            .unwrap();
    }
    let s = until(&h.core, "four noted", |s| s.noted.len() == 4).await;
    let (lesson, decision, fact) = (&s.noted[0], &s.noted[1], &s.noted[2]);
    let opened = open(&h, league, &lesson.file).await.unwrap();
    let text = opened.replace("Run make sync first.", "Run make sync, then test.");
    assert_eq!(save(&h, league, &lesson.file, &opened, &text).await, None);
    for file in [&decision.file, &fact.file] {
        h.core
            .send(Intent::DeleteKnown(league, listed(&files, file)));
        until(&h.core, "deleted", |s| {
            s.workspaces[&league].file(file).is_none()
        })
        .await;
    }
    let undone =
        |noted: &[leon_domain::Noted]| -> Vec<bool> { noted.iter().map(|n| n.undone).collect() };
    let s = h.core.snapshot();
    assert_eq!(undone(&s.noted), [false, true, true, false]);
    assert_eq!(
        undone(&h.storage.noted.lock().unwrap()),
        [false, true, true, false]
    );

    let before = league_files(&files);
    h.core.send(Intent::UndoNoted(lesson.id));
    let said = told_of(&h, &lesson.line).await;
    assert!(said.contains("changed since it was noted"), "{said}");
    assert_eq!(league_files(&files), before);
    assert!(!h.core.snapshot().noted[0].undone);
}

/// `remember`, Edit and Undo of what was noted, and the page's Save,
/// Retire and Delete read the folder whole once at most: what they wrote
/// is kept as a reading would keep it (PW-14, PW-20).
#[tokio::test(flavor = "multi_thread")]
async fn each_change_reads_the_folder_once_at_most() {
    use std::sync::atomic::Ordering::Relaxed;
    let (h, league, files) = league().await;
    flow_in(&h, league, BackendKind::ClaudeCode, 1).await;
    let reads = || files.reads.load(Relaxed);
    let mut counted = Vec::new();
    for n in [
        note(NoteKind::Lesson, "Run make sync first.", Some("atlas")),
        note(NoteKind::Fact, "It listens on 8080.", Some("atlas")),
    ] {
        let before = reads();
        call(&h, caller(&h, 0), AppToolCall::Remember(n))
            .await
            .unwrap();
        counted.push(("remember", reads() - before));
    }
    let s = until(&h.core, "two noted", |s| s.noted.len() == 2).await;
    let (lesson, fact) = (s.noted[0].clone(), s.noted[1].clone());
    let (sent, before) = (s.item_saved.0, reads());
    h.core
        .send(Intent::EditNoted(lesson.id, "Run make sync once.".into()));
    until(&h.core, "edited", |s| s.item_saved.0 > sent).await;
    counted.push(("edit", reads() - before));
    let before = reads();
    h.core.send(Intent::UndoNoted(fact.id));
    until(&h.core, "undone", |s| s.noted.iter().any(|n| n.undone)).await;
    counted.push(("undo", reads() - before));
    let opened = item(&files, LESSON).unwrap().render();
    let text = opened.replace("local database", "database");
    let before = reads();
    assert_eq!(save(&h, league, LESSON, &opened, &text).await, None);
    counted.push(("save", reads() - before));
    let bot = item(&files, "lessons/2026-12-05-bot.md").unwrap();
    let before = reads();
    h.core.send(Intent::RetireKnown(league, bot.clone()));
    until(&h.core, "retired", |s| {
        s.workspaces[&league]
            .file(&bot.file)
            .is_some_and(|i| i.is_ok_and(|i| !i.is_kept()))
    })
    .await;
    counted.push(("retire", reads() - before));
    let record = "records/2026-12-03-results-audit.md";
    let listed = listed(&files, record);
    let before = reads();
    h.core.send(Intent::DeleteKnown(league, listed));
    until(&h.core, "deleted", |s| {
        s.workspaces[&league].file(record).is_none()
    })
    .await;
    counted.push(("delete", reads() - before));
    assert_eq!(
        counted,
        [
            ("remember", 1),
            ("remember", 1),
            ("edit", 0),
            ("undo", 1),
            ("save", 0),
            ("retire", 1),
            ("delete", 1),
        ]
    );
    let sorted = |mut items: Vec<Item>| {
        items.sort_by(|a, b| a.file.cmp(&b.file));
        items
    };
    let kept = h.core.snapshot().workspaces[&league].items.clone();
    assert_eq!(sorted(kept), sorted(league_files(&files).items));
}
