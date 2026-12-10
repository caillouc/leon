//! What the agents of a Project workspace flow note with `remember`
//! (PW-13), kept at once in its folder and undone (PW-14).

use leon_domain::{Note, NoteKind, ProjectWorkspace};

use super::agents::call;
use super::given::{flow_in, league, told};
use super::workspaces::FakeFiles;
use super::*;
use crate::ports::{AppToolCall, WorkspaceFiles};

const SKILL: &str = ".agents/skills/release/SKILL.md";
pub(super) const RELEASE: &str = "---\nname: release\n---\nRelease a member.\n";

pub(super) fn note(kind: NoteKind, line: &str, about: Option<&str>) -> Note {
    Note {
        kind,
        line: line.into(),
        about: about.map(Into::into),
        skill: None,
        detail: None,
        source: Some("the user: \"always\"".into()),
        for_later: Some(true),
    }
}

/// A lesson about League's skill `release`.
pub(super) fn skill_lesson(line: &str) -> Note {
    Note {
        skill: Some("release".into()),
        ..note(NoteKind::Lesson, line, None)
    }
}

/// The conversation the `index`th CLI started runs.
pub(super) fn caller(h: &Harness, index: usize) -> ConversationId {
    h.backends.started.lock().unwrap()[index].spec.conversation
}

/// League's folder as its files hold it.
pub(super) fn league_files(files: &FakeFiles) -> ProjectWorkspace {
    files.read(Path::new("/docs/league")).unwrap().unwrap()
}

/// League's skill `release` and its text.
pub(super) fn release(files: &FakeFiles) -> Option<String> {
    files
        .texts
        .lock()
        .unwrap()
        .get(&(PathBuf::from("/docs/league"), SKILL.to_owned()))
        .cloned()
}

pub(super) fn put_release(files: &FakeFiles) {
    files.texts.lock().unwrap().insert(
        (PathBuf::from("/docs/league"), SKILL.to_owned()),
        RELEASE.to_owned(),
    );
}

/// Only a Project workspace flow's conversations are offered `remember`;
/// an ordinary one's server is as before, and a call from it is refused.
#[tokio::test(flavor = "multi_thread")]
async fn remember_is_offered_to_a_project_workspace_flow_only() {
    let (h, league, files) = league().await;
    flow_in(&h, league, BackendKind::ClaudeCode, 1).await;
    flow_in(&h, ProjectId(1), BackendKind::ClaudeCode, 2).await;
    let args = |index: usize| {
        h.backends.started.lock().unwrap()[index]
            .spec
            .mcp_servers
            .iter()
            .find(|s| s.name == "leon")
            .map(|s| s.args.clone())
    };
    assert_eq!(args(0), Some(vec!["mcp".to_owned(), "remember".to_owned()]));
    assert_eq!(args(1), Some(vec!["mcp".to_owned()]));
    let before = league_files(&files);
    let refused = call(
        &h,
        caller(&h, 1),
        AppToolCall::Remember(note(NoteKind::Lesson, "Run it", None)),
    )
    .await;
    assert!(
        refused
            .unwrap_err()
            .contains("not one of a Project workspace"),
        "an ordinary flow"
    );
    assert_eq!(league_files(&files), before);
    assert!(h.storage.noted.lock().unwrap().is_empty());
}

/// Each kind is kept at once through the file port: a file of its own in
/// its kind's folder, or a fact's line under "Learned" in its member's
/// profile; each is what the flow noted.
#[tokio::test(flavor = "multi_thread")]
async fn each_kind_is_kept_in_its_place() {
    let (h, league, files) = league().await;
    let flow = flow_in(&h, league, BackendKind::Codex, 1).await;
    let line = "Run make sync first.";
    for (kind, file) in [
        (
            NoteKind::Lesson,
            "lessons/1970-01-01-run-make-sync-first.md",
        ),
        (
            NoteKind::Decision,
            "decisions/1970-01-01-run-make-sync-first.md",
        ),
        (
            NoteKind::Feature,
            "features/1970-01-01-run-make-sync-first.md",
        ),
        (
            NoteKind::Record,
            "records/1970-01-01-run-make-sync-first.md",
        ),
    ] {
        let said = call(
            &h,
            caller(&h, 0),
            AppToolCall::Remember(note(kind, line, Some("atlas"))),
        )
        .await
        .unwrap();
        assert!(said.starts_with(&format!("Kept {file}.")), "{said}");
        let w = league_files(&files);
        let item = w.items.iter().find(|i| i.file == file).unwrap();
        assert_eq!(
            (item.line.as_str(), item.about.as_deref()),
            (line, Some("atlas")),
            "{kind:?}"
        );
        assert_eq!(
            item.source.as_deref(),
            Some("the user: \"always\", flow \"Add the field\"")
        );
    }
    let fact = note(NoteKind::Fact, "It listens on 8080.", Some("atlas"));
    let said = call(&h, caller(&h, 0), AppToolCall::Remember(fact))
        .await
        .unwrap();
    assert!(
        said.starts_with("Kept under \"Learned\" in projects/atlas.md."),
        "{said}"
    );
    let profile = league_files(&files).profile("atlas").unwrap().clone();
    assert!(
        profile
            .detail
            .ends_with("\n\n## Learned\n- 1970-01-01 It listens on 8080. (the user: \"always\")"),
        "{}",
        profile.detail
    );
    let s = until(&h.core, "five noted", |s| s.noted.len() == 5).await;
    assert!(s.noted.iter().all(|n| n.flow == flow && !n.undone));
    assert_eq!(*h.storage.noted.lock().unwrap(), *s.noted);
}

/// A lesson noted in one flow is in the map the next conversation is
/// given; one about a skill lands in the skill, not in the map.
#[tokio::test(flavor = "multi_thread")]
async fn a_lesson_reaches_the_next_conversation_or_its_skill() {
    let (h, league, files) = league().await;
    put_release(&files);
    flow_in(&h, league, BackendKind::ClaudeCode, 1).await;
    let lesson = note(NoteKind::Lesson, "Tag releases on Mondays.", None);
    call(&h, caller(&h, 0), AppToolCall::Remember(lesson))
        .await
        .unwrap();
    let said = call(
        &h,
        caller(&h, 0),
        AppToolCall::Remember(skill_lesson("Tag from main only.")),
    )
    .await
    .unwrap();
    assert!(said.contains("Agents read it with the skill"), "{said}");
    assert_eq!(
        release(&files).as_deref(),
        Some(format!(
            "{RELEASE}\n## Learned\n- 1970-01-01 Tag from main only. (the user: \"always\")\n"
        ))
        .as_deref()
    );

    flow_in(&h, league, BackendKind::Codex, 2).await;
    let given = told(&h, 1).unwrap();
    assert!(given.contains("- Tag releases on Mondays."), "{given}");
    assert!(!given.contains("Tag from main only"), "{given}");
    assert!(!told(&h, 0).unwrap().contains("Tag releases on Mondays."));
    assert!(
        league_files(&files)
            .items
            .iter()
            .all(|i| i.line != "Tag from main only."),
        "no lesson file for the skill's"
    );
}

/// "Undo" removes exactly what was written, file or line, and the store
/// keeps that it was undone, which the stats count.
#[tokio::test(flavor = "multi_thread")]
async fn undo_removes_exactly_what_was_written() {
    let (h, league, files) = league().await;
    put_release(&files);
    let flow = flow_in(&h, league, BackendKind::ClaudeCode, 1).await;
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
    assert_ne!(league_files(&files).items, before.items);
    for n in s.noted.iter() {
        h.core.send(Intent::UndoNoted(n.id));
    }
    until(&h.core, "all undone", |s| s.noted.iter().all(|n| n.undone)).await;
    assert_eq!(league_files(&files).items, before.items);
    assert_eq!(release(&files).as_deref(), Some(RELEASE));
    let kept = h.storage.noted.lock().unwrap().clone();
    assert_eq!(kept.len(), 3);
    assert!(kept.iter().all(|n| n.flow == flow && n.undone));

    let stats = crate::project_stats(&*h.storage, &*files, &*h.git, league).unwrap();
    let line = stats.lines().nth(1).unwrap();
    assert!(line.ends_with("\t3\t3"), "{line}");
}

/// "Undo" leaves what changed since it was noted: a lesson whose detail
/// was edited, one retired, a fact's line folded into its profile; none
/// is marked undone, and the user is told (PW-14).
#[tokio::test(flavor = "multi_thread")]
async fn undo_leaves_what_changed_since() {
    let (h, league, files) = league().await;
    flow_in(&h, league, BackendKind::ClaudeCode, 1).await;
    let folder = Path::new("/docs/league");
    for n in [
        note(NoteKind::Lesson, "Run make sync first.", Some("atlas")),
        note(NoteKind::Decision, "Results are final.", Some("atlas")),
        note(NoteKind::Fact, "It listens on 8080.", Some("atlas")),
    ] {
        call(&h, caller(&h, 0), AppToolCall::Remember(n))
            .await
            .unwrap();
    }
    let s = until(&h.core, "three noted", |s| s.noted.len() == 3).await;
    let item = |file: &str| {
        league_files(&files)
            .items
            .into_iter()
            .find(|i| i.file == file)
            .unwrap()
    };
    let (lesson, decision, fact) = (&s.noted[0], &s.noted[1], &s.noted[2]);
    let mut edited = item(&lesson.file);
    edited.detail = "Why: the schema.".into();
    files.write_item(folder, &edited).unwrap();
    let mut retired = item(&decision.file);
    retired.status = Some("retired".into());
    files.write_item(folder, &retired).unwrap();
    let profile = files.read_text(folder, &fact.file).unwrap();
    let without = leon_domain::remove_learned(&profile, fact.written.as_deref().unwrap()).unwrap();
    files.write_text(folder, &fact.file, &without).unwrap();
    let before = league_files(&files);

    for n in s.noted.iter() {
        h.core.send(Intent::UndoNoted(n.id));
        let s = until(&h.core, "told", |s| {
            s.flash
                .as_ref()
                .is_some_and(|(_, f)| f.contains(n.line.as_str()))
        })
        .await;
        let (_, said) = s.flash.clone().unwrap();
        assert!(said.contains("changed since it was noted"), "{said}");
    }
    assert_eq!(league_files(&files), before);
    assert!(h.core.snapshot().noted.iter().all(|n| !n.undone));
    assert!(h.storage.noted.lock().unwrap().iter().all(|n| !n.undone));
}

/// "Undo" whose undoing the store cannot keep: the user is told, so the
/// row's "Undoing…" ends; what was noted stays not undone (PW-14).
#[tokio::test(flavor = "multi_thread")]
async fn undo_the_store_cannot_keep_is_told() {
    let (h, league, files) = league().await;
    flow_in(&h, league, BackendKind::ClaudeCode, 1).await;
    let n = note(NoteKind::Lesson, "Run make sync first.", Some("atlas"));
    call(&h, caller(&h, 0), AppToolCall::Remember(n))
        .await
        .unwrap();
    let s = until(&h.core, "noted", |s| s.noted.len() == 1).await;
    let kept = |files: &FakeFiles| {
        league_files(files)
            .items
            .iter()
            .any(|i| i.line == "Run make sync first.")
    };
    assert!(kept(&files));
    h.storage
        .fail_set_undone
        .store(true, std::sync::atomic::Ordering::Relaxed);
    h.core.send(Intent::UndoNoted(s.noted[0].id));
    let s = until(&h.core, "told", |s| {
        s.flash
            .as_ref()
            .is_some_and(|(_, f)| f.starts_with("Could not undo"))
    })
    .await;
    let (_, said) = s.flash.clone().unwrap();
    assert!(
        said.contains("Could not undo \"Run make sync first.\""),
        "{said}"
    );
    assert!(said.contains("write failed"), "{said}");
    assert!(s.noted.iter().all(|n| !n.undone));
    assert!(!kept(&files));
}

/// "Undo" of what is gone already, a record merged away by Tidy or a
/// profile deleted by hand, marks it undone without a word, so its row
/// goes (PW-14).
#[tokio::test(flavor = "multi_thread")]
async fn undo_of_a_file_gone_marks_it_undone() {
    let (h, league, files) = league().await;
    flow_in(&h, league, BackendKind::ClaudeCode, 1).await;
    let folder = Path::new("/docs/league");
    for n in [
        note(NoteKind::Record, "Released 2.1.", Some("atlas")),
        note(NoteKind::Fact, "It retries twice.", Some("hermes")),
    ] {
        call(&h, caller(&h, 0), AppToolCall::Remember(n))
            .await
            .unwrap();
    }
    let s = until(&h.core, "two noted", |s| s.noted.len() == 2).await;
    for n in s.noted.iter() {
        files.remove_item(folder, &n.file).unwrap();
    }
    let flashed = s.flash.clone();
    for n in s.noted.iter() {
        h.core.send(Intent::UndoNoted(n.id));
    }
    until(&h.core, "both undone", |s| s.noted.iter().all(|n| n.undone)).await;
    assert!(h.storage.noted.lock().unwrap().iter().all(|n| n.undone));
    assert_eq!(h.core.snapshot().flash, flashed);
}

/// A member renamed: its profile and the items about it follow, so the
/// map and its view still give them; what its flow noted before is still
/// undone; a name a profile has already is refused, nothing renamed
/// (PW-3).
#[tokio::test(flavor = "multi_thread")]
async fn a_renamed_member_takes_its_profile_and_what_is_known() {
    let (h, league, files) = league().await;
    flow_in(&h, league, BackendKind::ClaudeCode, 1).await;
    for n in [
        note(NoteKind::Fact, "It listens on 8080.", Some("atlas")),
        note(NoteKind::Lesson, "Run make sync first.", Some("atlas")),
    ] {
        call(&h, caller(&h, 0), AppToolCall::Remember(n))
            .await
            .unwrap();
    }
    let s = until(&h.core, "two noted", |s| s.noted.len() == 2).await;
    let atlas = s.workspaces[&league].members[0].clone();
    let rename = |from: &str, member: leon_domain::Member| {
        Intent::Member(
            league,
            crate::MemberChange::Edit {
                name: from.into(),
                member,
            },
        )
    };
    h.core.send(rename(
        "atlas",
        leon_domain::Member {
            name: "scores".into(),
            ..atlas
        },
    ));
    let s = until(&h.core, "renamed", |s| {
        s.workspaces[&league].profile("scores").is_some()
    })
    .await;
    let w = &s.workspaces[&league];
    assert!(w.profile("atlas").is_none());
    assert!(w.items.iter().all(|i| !i.is_about("atlas")));
    let profile = w.profile("scores").unwrap();
    assert_eq!(profile.about.as_deref(), Some("scores"));
    assert!(profile.detail.contains("It listens on 8080."));
    assert_eq!(s.noted[0].file, "projects/scores.md");
    // The map and its view give its profile and its lessons.
    let here = (s.bindings.as_slice(), league);
    let given = crate::given::map("League", w, here).text;
    assert!(
        given.contains("scores  /code/api  Match results API."),
        "{given}"
    );
    let scores = w.members.iter().find(|m| m.name == "scores").unwrap();
    let view = crate::given::member_view("League", w, scores, Path::new("/docs/league")).text;
    assert!(
        view.contains("Start the local database before the tests."),
        "{view}"
    );
    assert!(view.contains("Run make sync first."), "{view}");

    // Undone after the rename, both go.
    let before_undo: Vec<_> = s.noted.iter().map(|n| n.id).collect();
    // A profile with no member, then the undo reads the folder again.
    let zeus =
        leon_domain::Item::parse("projects/zeus.md", "---\nkind: profile\n---\nZeus.\n").unwrap();
    files.write_item(Path::new("/docs/league"), &zeus).unwrap();
    for id in before_undo {
        h.core.send(Intent::UndoNoted(id));
    }
    let s = until(&h.core, "undone", |s| s.noted.iter().all(|n| n.undone)).await;
    let w = &s.workspaces[&league];
    assert!(!w.profile("scores").unwrap().detail.contains("8080"));
    assert!(w.items.iter().all(|i| i.line != "Run make sync first."));

    // A name a profile has already: refused, nothing renamed.
    let stats = w.members[2].clone();
    h.core.send(rename(
        "stats",
        leon_domain::Member {
            name: "zeus".into(),
            ..stats
        },
    ));
    let s = until(&h.core, "refused", |s| {
        s.flash
            .as_ref()
            .is_some_and(|(_, f)| f.contains("projects/zeus.md exists already"))
    })
    .await;
    let w = &s.workspaces[&league];
    assert_eq!(w.members[2].name, "stats");
    assert_eq!(
        league_files(&files)
            .items
            .iter()
            .filter(|i| i.file == "projects/zeus.md")
            .count(),
        1
    );
}

/// A refusal reaches the agent and keeps nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_note_keeps_nothing() {
    let (h, league, files) = league().await;
    flow_in(&h, league, BackendKind::ClaudeCode, 1).await;
    let before = league_files(&files);
    let mut sourceless = note(NoteKind::Record, "Released.", None);
    sourceless.source = None;
    let refused = call(&h, caller(&h, 0), AppToolCall::Remember(sourceless))
        .await
        .unwrap_err();
    assert!(refused.contains("give its `source`"), "{refused}");
    assert_eq!(league_files(&files), before);
    assert!(h.core.snapshot().noted.is_empty());
}
