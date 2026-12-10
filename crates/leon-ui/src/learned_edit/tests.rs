//! The "Learned" dialog on GPUI's test platform, not painted: opened in
//! full, saved, refused, answered, given up.

use std::sync::Arc;

use gpui::{Entity, TestAppContext, VisualTestContext};
use leon_core::{Detached, Intent, Snapshot};
use leon_domain::{FlowId, Item, NoteKind, Noted, NotedId, ProjectId};

use crate::learned_edit::Editing;
use crate::learned_info::flow_learned;
use crate::workspace::{Workspace, text_of};
use crate::workspace_tests::{one_flow, workspace};

const LESSON: &str =
    "---\nkind: lesson\nabout: atlas\n---\nRun make sync first.\n\nWhy: the schema.\n";

/// Flow 1 noted a lesson (its own file) and a fact (a line it added).
fn noted() -> Snapshot {
    let noted =
        |id, kind, file: &str, line: &str, written: Option<&str>, text: Option<&str>| Noted {
            id: NotedId(id),
            flow: FlowId(1),
            kind,
            line: line.into(),
            file: file.into(),
            written: written.map(Into::into),
            text: text.map(Into::into),
            at: id,
            undone: false,
        };
    Snapshot {
        noted: Arc::new(vec![
            noted(
                1,
                NoteKind::Lesson,
                "lessons/a.md",
                "Run make sync first.",
                None,
                Some(LESSON),
            ),
            noted(
                2,
                NoteKind::Fact,
                "projects/atlas.md",
                "It listens on 8080.",
                Some("- 2026-12-05 It listens on 8080. (a.go)"),
                None,
            ),
        ]),
        ..one_flow()
    }
}

/// The workspace with item `id` of [`noted`] opened, as a click does.
fn opened(
    cx: &mut TestAppContext,
    id: i64,
) -> (Entity<Workspace>, Detached, &mut VisualTestContext) {
    let snapshot = noted();
    let row = flow_learned(&snapshot, FlowId(1))
        .into_iter()
        .find(|r| r.id == NotedId(id))
        .unwrap();
    let (view, core, cx) = workspace(cx, snapshot);
    cx.update(|window, cx| view.update(cx, |w, cx| w.open_learned(&row, window, cx)));
    (view, core, cx)
}

fn write(view: &Entity<Workspace>, cx: &mut VisualTestContext, text: &str) {
    cx.update(|window, cx| {
        view.update(cx, |w, cx| {
            let input = w.learned_edit.as_ref().unwrap().input.clone();
            input.update(cx, |state, cx| state.set_value(text.to_owned(), window, cx));
        });
    });
}

/// A click opens the whole text: a file's line and detail, a line's words.
#[gpui::test]
fn a_click_opens_the_whole_text(cx: &mut TestAppContext) {
    let body = Item::parse("lessons/a.md", LESSON).unwrap().body();
    for (id, kind, text) in [
        (1, "lesson", body.as_str()),
        (2, "fact", "It listens on 8080."),
    ] {
        let (view, _core, cx) = opened(cx, id);
        view.update(cx, |w, cx| {
            let e = w.learned_edit.as_ref().unwrap();
            assert_eq!(e.what, Editing::Noted(NotedId(id)));
            assert_eq!(e.title, format!("Learned · {kind}"));
            assert_eq!(text_of(&e.input, cx), text);
            assert_eq!(text, e.original);
        });
    }
}

/// Enter: one line (a fact) saves; a file of its own's text keeps it a
/// line break, Cmd/Ctrl+Enter saving.
#[gpui::test]
fn enter_saves_one_line_only(cx: &mut TestAppContext) {
    use gpui_component::input::InputEvent;
    let enter = |secondary| InputEvent::PressEnter {
        secondary,
        shift: false,
    };
    for (id, secondary, sent) in [(2, false, true), (1, false, false), (1, true, true)] {
        let (view, mut core, cx) = opened(cx, id);
        let input = view.update(cx, |w, _| w.learned_edit.as_ref().unwrap().input.clone());
        input.update(cx, |_, cx| cx.emit(enter(secondary)));
        cx.run_until_parked();
        assert_eq!(core.intents.try_recv().is_ok(), sent, "{id} {secondary}");
    }
}

/// Save sends the text once; the dialog waits, then closes once saved.
#[gpui::test]
fn save_sends_the_text_then_closes_once_saved(cx: &mut TestAppContext) {
    let (view, mut core, cx) = opened(cx, 1);
    write(&view, cx, "Run make sync, then test.");
    view.update(cx, |w, cx| {
        w.save_learned(cx);
        w.save_learned(cx);
        assert_eq!(w.learned_edit.as_ref().unwrap().saving, Some(0));
    });
    assert_eq!(
        core.intents.try_recv().unwrap().1,
        Intent::EditNoted(NotedId(1), "Run make sync, then test.".into())
    );
    assert!(core.intents.try_recv().is_err());
    let mut saved = noted();
    saved.item_saved = (1, None);
    core.publish.send(saved.into()).unwrap();
    cx.run_until_parked();
    view.update(cx, |w, _| assert!(w.learned_edit.is_none()));
}

/// An empty text is sent too, never dropped without a word: the core says
/// why it is not saved.
#[gpui::test]
fn an_empty_text_is_sent_for_the_core_to_say_why(cx: &mut TestAppContext) {
    let (view, mut core, cx) = opened(cx, 2);
    write(&view, cx, " \n ");
    view.update(cx, |w, cx| {
        w.save_learned(cx);
        assert_eq!(w.learned_edit.as_ref().unwrap().saving, Some(0));
    });
    assert_eq!(
        core.intents.try_recv().unwrap().1,
        Intent::EditNoted(NotedId(2), " \n ".into())
    );
}

/// Not saved (changed since, gone): the dialog stays with its text and
/// says why; Save works again.
#[gpui::test]
fn not_saved_it_stays_and_says_why(cx: &mut TestAppContext) {
    let (view, core, cx) = opened(cx, 1);
    write(&view, cx, "Edited.");
    view.update(cx, Workspace::save_learned);
    let why = "Could not save \"Run make sync first.\": lessons/a.md changed since it was noted";
    let mut refused = noted();
    refused.item_saved = (1, Some(why.into()));
    core.publish.send(refused.into()).unwrap();
    cx.run_until_parked();
    view.update(cx, |w, cx| {
        let e = w.learned_edit.as_ref().unwrap();
        assert_eq!(e.error.as_deref(), Some(why));
        assert_eq!(e.saving, None);
        assert_eq!(text_of(&e.input, cx), "Edited.");
    });
}

/// Esc and Cancel give up, nothing sent; a click outside closes it only
/// while the text is as it opened.
#[gpui::test]
fn esc_cancel_and_a_click_outside_send_nothing(cx: &mut TestAppContext) {
    let (view, mut core, cx) = opened(cx, 1);
    write(&view, cx, "Edited.");
    view.update(cx, |w, cx| {
        w.clicked_outside(cx);
        assert!(w.learned_edit.is_some());
        assert!(w.close_top(cx));
        assert!(w.learned_edit.is_none());
    });
    let row = flow_learned(&noted(), FlowId(1)).remove(0);
    cx.update(|window, cx| {
        view.update(cx, |w, cx| {
            w.open_learned(&row, window, cx);
            w.close_learned(cx);
            assert!(w.learned_edit.is_none());
            w.open_learned(&row, window, cx);
            w.clicked_outside(cx);
            assert!(w.learned_edit.is_none());
        });
    });
    assert!(core.intents.try_recv().is_err());
}

/// While it is being saved, Esc, Cancel and a click outside leave it open:
/// the core's answer closes it, so no answer lands on another dialog.
#[gpui::test]
fn while_saving_nothing_closes_it_but_the_answer(cx: &mut TestAppContext) {
    let (view, core, cx) = opened(cx, 2);
    view.update(cx, |w, cx| {
        w.save_learned(cx);
        assert!(w.close_top(cx), "Esc is the dialog's");
        w.close_learned(cx);
        w.clicked_outside(cx);
        assert_eq!(w.learned_edit.as_ref().unwrap().saving, Some(0));
    });
    let mut saved = noted();
    saved.item_saved = (1, None);
    core.publish.send(saved.into()).unwrap();
    cx.run_until_parked();
    view.update(cx, |w, _| assert!(w.learned_edit.is_none()));
}

/// `snapshot` with the core's answer `seq` to opening League's `file`:
/// its text, or `None` when it could not be read.
fn answer(snapshot: &Snapshot, seq: u64, file: &str, text: Option<&str>) -> Arc<Snapshot> {
    let mut s = snapshot.clone();
    s.known_text = (
        seq,
        Some(Arc::new(leon_core::KnownText {
            workspace: ProjectId(1),
            file: file.into(),
            text: text.map(Into::into),
        })),
    );
    Arc::new(s)
}

/// A file of what is known opens on the core's answer for it, not on an
/// earlier ask's, read or not: whole, and for one Leon cannot read, saying
/// why. Save sends its text with the text it opened on; saved, it closes.
#[gpui::test]
fn a_known_file_opens_on_its_answer_and_is_saved_whole(cx: &mut TestAppContext) {
    let mut snapshot = crate::test_data::league(&["atlas"], &["atlas"]);
    Arc::make_mut(&mut snapshot.workspaces)
        .get_mut(&ProjectId(1))
        .unwrap()
        .unreadable = vec![leon_domain::Unreadable {
        file: "lessons/broken.md".into(),
        why: "it has no header".into(),
        bytes: None,
    }];
    let answer = |seq, file: &str, text| answer(&snapshot, seq, file, text);
    let (view, mut core, cx) = workspace(cx, snapshot.clone());
    let profile = "---\nkind: profile\n---\nWhat atlas is.\n";
    let cases = [
        ("projects/atlas.md", profile, None),
        (
            "lessons/broken.md",
            "Tag from main.\n",
            Some("Leon cannot read it: it has no header"),
        ),
    ];
    for (n, (file, text, why)) in (0u64..).zip(cases) {
        view.update(cx, |w, cx| w.ask_known(ProjectId(1), file.into(), cx));
        assert_eq!(
            core.intents.try_recv().unwrap().1,
            Intent::OpenKnown(ProjectId(1), file.into())
        );
        // An earlier ask's answer, a file that could not be read.
        core.publish
            .send(answer(3 * n + 1, "lessons/other.md", None))
            .unwrap();
        cx.run_until_parked();
        view.update(cx, |w, _| assert!(w.learned_edit.is_none(), "{file}"));
        core.publish
            .send(answer(3 * n + 2, file, Some(text)))
            .unwrap();
        cx.run_until_parked();
        view.update(cx, |w, cx| {
            let e = w.learned_edit.as_ref().unwrap();
            assert_eq!(e.what, Editing::Known(ProjectId(1), file.into()));
            assert_eq!(
                (e.title.as_str(), e.place.as_str()),
                ("What is known", file)
            );
            assert_eq!(text_of(&e.input, cx), text);
            assert_eq!(e.error.as_deref(), why);
        });
        let edited = format!("---\nkind: lesson\n---\n{text}");
        write(&view, cx, &edited);
        view.update(cx, Workspace::save_learned);
        assert_eq!(
            core.intents.try_recv().unwrap().1,
            Intent::SaveKnown {
                workspace: ProjectId(1),
                file: file.into(),
                opened: text.into(),
                text: edited,
            }
        );
        let mut saved = (*answer(3 * n + 2, file, Some(text))).clone();
        saved.item_saved = (n + 1, None);
        core.publish.send(saved.into()).unwrap();
        cx.run_until_parked();
        view.update(cx, |w, _| assert!(w.learned_edit.is_none(), "{file}"));
    }
}

/// A file asked for, then another item opened before its answer: the
/// answer does not take the open dialog's place, edits and all.
#[gpui::test]
fn a_late_answer_leaves_an_open_dialog_alone(cx: &mut TestAppContext) {
    let snapshot = noted();
    let (view, core, cx) = workspace(cx, snapshot.clone());
    let row = flow_learned(&snapshot, FlowId(1)).remove(0);
    view.update(cx, |w, cx| {
        w.ask_known(ProjectId(1), "lessons/a.md".into(), cx);
    });
    cx.update(|window, cx| view.update(cx, |w, cx| w.open_learned(&row, window, cx)));
    write(&view, cx, "Edited.");
    core.publish
        .send(answer(&snapshot, 1, "lessons/a.md", Some(LESSON)))
        .unwrap();
    cx.run_until_parked();
    view.update(cx, |w, cx| {
        let e = w.learned_edit.as_ref().unwrap();
        assert_eq!(e.what, Editing::Noted(row.id));
        assert_eq!(text_of(&e.input, cx), "Edited.");
    });
}
