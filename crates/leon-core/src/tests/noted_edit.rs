//! What a flow noted, edited by the user (PW-14): rewritten in place
//! while still as Leon kept it, given so to later conversations, and still
//! undone.

use leon_domain::{NoteKind, NotedId};

use super::agents::call;
use super::given::{flow_in, league, told};
use super::remember::{RELEASE, caller, league_files, note, put_release, release, skill_lesson};
use super::*;
use crate::ports::{AppToolCall, WorkspaceFiles};

/// The user's `body` sent for `id`; the snapshot once it is saved or not.
async fn edit(h: &Harness, id: NotedId, body: &str) -> Arc<Snapshot> {
    let sent = h.core.snapshot().item_saved.0;
    h.core.send(Intent::EditNoted(id, body.into()));
    until(&h.core, "the edit answered", |s| s.item_saved.0 > sent).await
}

/// Each kind is rewritten where it is kept, its header, date and source
/// kept; the store and the lists have the new text, the next conversation
/// is given it, and Undo still removes exactly what is there.
#[tokio::test(flavor = "multi_thread")]
async fn each_kind_is_edited_in_its_place_then_still_undone() {
    let (h, league, files) = league().await;
    put_release(&files);
    flow_in(&h, league, BackendKind::ClaudeCode, 1).await;
    let before = league_files(&files);
    for n in [
        note(NoteKind::Lesson, "Run make sync first.", Some("atlas")),
        note(NoteKind::Decision, "Results are final.", Some("atlas")),
        note(NoteKind::Feature, "Scores flow to hermes.", Some("atlas")),
        note(NoteKind::Record, "Released 2.1.", Some("atlas")),
        note(NoteKind::Fact, "It listens on 8080.", Some("atlas")),
        skill_lesson("Tag from main only."),
    ] {
        call(&h, caller(&h, 0), AppToolCall::Remember(n))
            .await
            .unwrap();
    }
    let s = until(&h.core, "six noted", |s| s.noted.len() == 6).await;
    let edits = [
        (
            "Run make sync, then test.\n\nWhy: the schema moved.",
            "Run make sync, then test.",
        ),
        (
            "Results are final after 24 h.",
            "Results are final after 24 h.",
        ),
        ("  Scores flow to the site.\n", "Scores flow to the site."),
        ("Released 2.1.1.", "Released 2.1.1."),
        ("It listens\non 9090.", "It listens on 9090."),
        ("Tag from main, signed.", "Tag from main, signed."),
    ];
    for (n, (body, line)) in s.noted.iter().zip(edits) {
        let header = league_files(&files)
            .items
            .into_iter()
            .find(|i| i.file == n.file);
        let after = edit(&h, n.id, body).await;
        assert_eq!(after.item_saved.1, None, "{body}");
        let kept = after.noted.iter().find(|k| k.id == n.id).unwrap();
        assert_eq!((kept.line.as_str(), &kept.file), (line, &n.file));
        if n.written.is_none() {
            let item = league_files(&files)
                .items
                .into_iter()
                .find(|i| i.file == n.file)
                .unwrap();
            let header = header.unwrap();
            assert_eq!(item.line, line);
            assert_eq!(
                (&item.about, &item.date, &item.source, &item.status),
                (&header.about, &header.date, &header.source, &header.status)
            );
        }
    }
    let lesson = league_files(&files)
        .items
        .into_iter()
        .find(|i| i.file == s.noted[0].file)
        .unwrap();
    assert_eq!(lesson.detail, "Why: the schema moved.");
    let profile = league_files(&files).profile("atlas").unwrap().clone();
    assert!(
        profile
            .detail
            .ends_with("\n## Learned\n- 1970-01-01 It listens on 9090. (the user: \"always\")"),
        "{}",
        profile.detail
    );
    assert_eq!(
        release(&files),
        Some(format!(
            "{RELEASE}\n## Learned\n- 1970-01-01 Tag from main, signed. (the user: \"always\")\n"
        ))
    );
    let s = h.core.snapshot();
    assert_eq!(*h.storage.noted.lock().unwrap(), *s.noted);

    flow_in(&h, league, BackendKind::Codex, 2).await;
    let given = told(&h, 1).unwrap();
    assert!(given.contains("Run make sync, then test."), "{given}");
    assert!(!given.contains("Run make sync first."), "{given}");

    for n in s.noted.iter() {
        h.core.send(Intent::UndoNoted(n.id));
    }
    until(&h.core, "all undone", |s| s.noted.iter().all(|n| n.undone)).await;
    assert_eq!(league_files(&files).items, before.items);
    assert_eq!(release(&files).as_deref(), Some(RELEASE));
}

/// Nothing is written, and the user is told why naming it, for an empty
/// text, for what changed or went since it was kept, and for what was
/// undone.
#[tokio::test(flavor = "multi_thread")]
async fn what_changed_since_or_is_empty_is_not_saved() {
    let (h, league, files) = league().await;
    flow_in(&h, league, BackendKind::ClaudeCode, 1).await;
    let folder = Path::new("/docs/league");
    for n in [
        note(NoteKind::Lesson, "Run make sync first.", Some("atlas")),
        note(NoteKind::Record, "Released 2.1.", Some("atlas")),
        note(NoteKind::Fact, "It listens on 8080.", Some("atlas")),
        note(NoteKind::Decision, "Results are final.", Some("atlas")),
    ] {
        call(&h, caller(&h, 0), AppToolCall::Remember(n))
            .await
            .unwrap();
    }
    let s = until(&h.core, "four noted", |s| s.noted.len() == 4).await;
    let (lesson, record, fact, decision) = (&s.noted[0], &s.noted[1], &s.noted[2], &s.noted[3]);
    let mut edited = league_files(&files)
        .items
        .into_iter()
        .find(|i| i.file == lesson.file)
        .unwrap();
    edited.detail = "Why: the schema.".into();
    files.write_item(folder, &edited).unwrap();
    files.remove_item(folder, &record.file).unwrap();
    let profile = files.read_text(folder, &fact.file).unwrap();
    let without = leon_domain::remove_learned(&profile, fact.written.as_deref().unwrap()).unwrap();
    files.write_text(folder, &fact.file, &without).unwrap();
    h.core.send(Intent::UndoNoted(decision.id));
    until(&h.core, "undone", |s| s.noted.iter().any(|n| n.undone)).await;
    let on_disk = league_files(&files);
    let listed = Arc::clone(&h.core.snapshot().noted);

    for (n, body, why) in [
        (lesson, "Edited.", "changed since it was noted"),
        (lesson, " \n ", "its text is empty"),
        (record, "Edited.", "reading a file"),
        (fact, "Edited.", "changed since it was noted"),
        (decision, "Edited.", "no longer kept"),
    ] {
        let said = edit(&h, n.id, body).await.item_saved.1.clone().unwrap();
        assert!(said.contains(why), "{said}");
        if n.id != decision.id {
            assert!(said.contains(n.line.as_str()), "{said}");
        }
    }
    assert_eq!(league_files(&files), on_disk);
    assert_eq!(h.core.snapshot().noted, listed);
}

/// The store failing to keep an edit, the file is put back as it was, the
/// row stays as listed, and the user is told, naming it; Undo then still
/// removes it.
#[tokio::test(flavor = "multi_thread")]
async fn a_store_failure_puts_the_file_back() {
    let (h, league, files) = league().await;
    put_release(&files);
    flow_in(&h, league, BackendKind::ClaudeCode, 1).await;
    let before = league_files(&files);
    for n in [
        note(NoteKind::Lesson, "Run make sync first.", Some("atlas")),
        note(NoteKind::Fact, "It listens on 8080.", Some("atlas")),
        skill_lesson("Tag from main only."),
    ] {
        call(&h, caller(&h, 0), AppToolCall::Remember(n))
            .await
            .unwrap();
    }
    let s = until(&h.core, "three noted", |s| s.noted.len() == 3).await;
    let (on_disk, skill) = (league_files(&files), release(&files));
    let stored = h.storage.noted.lock().unwrap().clone();
    h.storage
        .fail_update_noted
        .store(true, std::sync::atomic::Ordering::Relaxed);
    for n in s.noted.iter() {
        let said = edit(&h, n.id, "Edited.")
            .await
            .item_saved
            .1
            .clone()
            .unwrap();
        assert!(said.contains(n.line.as_str()), "{said}");
        assert!(said.contains("write failed"), "{said}");
        assert_eq!(league_files(&files), on_disk);
        assert_eq!(release(&files), skill);
    }
    assert_eq!(h.core.snapshot().noted, s.noted);
    assert_eq!(*h.storage.noted.lock().unwrap(), stored);

    for n in s.noted.iter() {
        h.core.send(Intent::UndoNoted(n.id));
    }
    until(&h.core, "all undone", |s| s.noted.iter().all(|n| n.undone)).await;
    assert_eq!(league_files(&files).items, before.items);
    assert_eq!(release(&files).as_deref(), Some(RELEASE));
}
