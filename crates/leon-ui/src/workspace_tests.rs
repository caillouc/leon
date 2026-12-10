//! Workspace state and intents on GPUI's test platform. The workspace isn't
//! attached to the window, so these tests don't paint it.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use gpui::{Entity, TestAppContext, VisualTestContext, prelude::*};
use leon_core::{Detached, Intent, Snapshot, detached};
use leon_domain::{ConversationId, FlowId, GhRef, ProjectId};

use crate::message_input::write_in;
use crate::test_data::{conversation, flow_view};
use crate::workspace::{Screen, Tab, Workspace, text_of};

pub(crate) fn workspace(
    cx: &mut TestAppContext,
    snapshot: Snapshot,
) -> (Entity<Workspace>, Detached, &mut VisualTestContext) {
    let (core, channel) = detached(snapshot);
    cx.update(|cx| {
        gpui_component::init(cx);
        crate::shortcuts::install(cx);
    });
    let cx = cx.add_empty_window();
    let view =
        cx.update(|window, cx| cx.new(|cx| Workspace::new(&core, Instant::now(), window, cx)));
    (view, channel, cx)
}

pub(crate) fn one_flow() -> Snapshot {
    let mut flow = flow_view(FlowId(1), ProjectId(2));
    flow.conversations.push(ConversationId(3));
    flow.folders.push("project".into());
    Snapshot {
        loaded: true,
        flows: vec![flow].into(),
        conversations: HashMap::from([(ConversationId(3), conversation(3, None))]).into(),
        ..Snapshot::default()
    }
}

#[gpui::test]
fn streaming_and_rewinding_update_only_the_active_transcript_list(cx: &mut TestAppContext) {
    let (view, _core, cx) = workspace(cx, one_flow());
    view.update(cx, |w, _| {
        let active = ConversationId(3);
        let other = w.list_for(ConversationId(4), 2, false);
        let list = w.list_for(active, 0, true);
        for (count, streaming) in [(12, false), (13, true), (13, false), (3, false), (0, false)] {
            w.list_for(active, count, streaming);
            assert_eq!(list.item_count(), count);
            assert_eq!(other.item_count(), 2);
        }
    });
}

#[gpui::test]
fn dropping_a_project_commits_the_preview_order_only_once(cx: &mut TestAppContext) {
    use crate::drag_line::{DraggedProject, dropped, shown};

    type DropProject = Box<dyn Fn(&DraggedProject, &mut gpui::Window, &mut gpui::App)>;
    let (view, mut core, cx) = workspace(cx, one_flow());
    let order = [ProjectId(1), ProjectId(2), ProjectId(3)];
    let drop_project = view.update(cx, |_, cx| -> DropProject {
        Box::new(dropped::<DraggedProject, _>(
            order.to_vec(),
            |w| &mut w.project_drag,
            Intent::OrderProjects,
            cx,
        ))
    });
    for to in [0, 2] {
        let drag = Some((order[0], to));
        view.update(cx, |w, _| w.project_drag = drag);
        let expected = shown(&order, drag);
        cx.update(|window, cx| drop_project(&DraggedProject(order[0]), window, cx));
        assert!(view.read_with(cx, |w, _| w.project_drag.is_none()));
        if to == 2 {
            assert_eq!(expected, [order[1], order[2], order[0]]);
            assert_eq!(
                core.intents.try_recv().unwrap().1,
                Intent::OrderProjects(expected)
            );
        }
        cx.update(|window, cx| drop_project(&DraggedProject(order[0]), window, cx));
        assert!(core.intents.try_recv().is_err());
    }
}

#[gpui::test]
fn pane_drag_uses_unzoomed_width_and_stops_when_the_button_is_released(cx: &mut TestAppContext) {
    use crate::panes::Side;
    use gpui::{MouseButton, MouseMoveEvent, point, px};

    let mut snapshot = one_flow();
    snapshot.settings.zoom = leon_domain::Zoom(150);
    let (view, _core, cx) = workspace(cx, snapshot);
    cx.update(|window, cx| {
        view.update(cx, |w, cx| {
            w.panes.resizing = Some(Side::Right);
            let mut movement = MouseMoveEvent {
                position: point(window.viewport_size().width - px(285.), px(20.)),
                pressed_button: Some(MouseButton::Left),
                ..MouseMoveEvent::default()
            };
            w.resize_panes(&movement, window, cx);
            assert!(!w.panes.right_open);
            movement.pressed_button = None;
            w.resize_panes(&movement, window, cx);
            assert!(w.panes.resizing.is_none());
            movement.position.x = px(10.);
            movement.pressed_button = Some(MouseButton::Left);
            w.resize_panes(&movement, window, cx);
            assert!(!w.panes.right_open);
        });
    });
}

#[gpui::test]
fn only_a_confirmed_folder_is_registered_as_a_project(cx: &mut TestAppContext) {
    let (view, mut core, cx) = workspace(cx, Snapshot::default());
    let folder = std::path::PathBuf::from("sample project");
    for choice in [None, Some(vec![folder.clone()])] {
        view.update(cx, |_, cx| Workspace::add_project(cx));
        assert!(cx.did_prompt_for_paths());
        cx.simulate_path_prompt_response(move |options| {
            assert!(options.directories && !options.files && !options.multiple);
            choice
        });
        cx.run_until_parked();
    }
    assert_eq!(
        core.intents.try_recv().unwrap().1,
        Intent::AddProject(folder)
    );
    assert!(core.intents.try_recv().is_err());
}

#[gpui::test]
fn hosted_items_open_in_leon_and_other_links_go_to_the_browser(cx: &mut TestAppContext) {
    let (_view, mut core, cx) = workspace(cx, one_flow());
    for (url, item) in [
        (
            "https://github.com/org/project/issues/23",
            GhRef::issue("org/project", 23),
        ),
        (
            "https://github.com/org/project/pull/7",
            GhRef::pull_request("org/project", 7),
        ),
    ] {
        cx.update(|_, cx| crate::links::open_link(url, cx));
        assert_eq!(
            core.intents.try_recv().unwrap().1,
            Intent::ShowDetail(Some(item))
        );
        assert!(cx.opened_url().is_none());
    }
    let docs = "https://example.org/docs";
    cx.update(|_, cx| crate::links::open_link(docs, cx));
    assert_eq!(cx.opened_url().as_deref(), Some(docs));
    assert!(core.intents.try_recv().is_err());
}

#[gpui::test]
fn initial_load_skips_old_notifications_and_keeps_the_best_local_score(cx: &mut TestAppContext) {
    let (view, core, cx) = workspace(cx, Snapshot::default());
    let mut snapshot = one_flow();
    snapshot.notifications = vec![leon_core::Notification {
        id: 11,
        flow: FlowId(1),
        title: "Review".into(),
        body: "Finished".into(),
    }]
    .into();
    for (published, expected) in [(12, 12), (7, 12), (15, 15)] {
        snapshot.game_best = published;
        core.publish.send(snapshot.clone().into()).unwrap();
        cx.run_until_parked();
        view.read_with(cx, |w, _| {
            assert_eq!(w.shown_notifications, 11);
            assert_eq!(w.game_kept.best.get(), expected);
        });
    }
}

#[gpui::test]
fn another_conversation_uses_the_picked_folder_and_opens_its_tab(cx: &mut TestAppContext) {
    let mut snapshot = one_flow();
    let folder = std::path::PathBuf::from("worktree");
    Arc::make_mut(&mut snapshot.flows)[0]
        .folders
        .insert(0, folder.clone());
    let (view, mut core, cx) = workspace(cx, snapshot.clone());
    let flow = FlowId(1);
    cx.update(|window, cx| {
        view.update(cx, |w, cx| {
            w.select(flow, cx);
            assert_eq!(core.intents.try_recv().unwrap().1, Intent::View(Some(flow)));
            w.open_new_in_flow(flow, cx);
            w.form.folder = Some(folder.clone());
            w.submit_form(cx);
            assert!(core.intents.try_recv().is_err());
            write_in(&w.form_text, "Review".into(), window, cx);
            w.submit_form(cx);
            assert_eq!(
                core.intents.try_recv().unwrap().1,
                Intent::NewConversation {
                    flow,
                    settings: w.form.settings.clone(),
                    working_dir: folder,
                    text: "Review".into(),
                    images: vec![],
                }
            );
            assert_eq!(w.current_conversation(), None);
            // The form stays until the core confirms.
            assert_eq!(text_of(&w.form_text, cx), "Review");
            assert_eq!(w.tabs.get(&flow), Some(&Tab::New));
        });
    });
    let added = ConversationId(4);
    snapshot.submission = (1, Some(added));
    Arc::make_mut(&mut snapshot.flows)[0]
        .conversations
        .push(added);
    Arc::make_mut(&mut snapshot.conversations).insert(added, conversation(4, None));
    core.publish.send(snapshot.into()).unwrap();
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |w, _| w.current_conversation()),
        Some(added)
    );
}

#[gpui::test]
fn switching_pages_leaves_the_flow_and_refreshes_the_right_data(cx: &mut TestAppContext) {
    let (view, mut core, cx) = workspace(cx, one_flow());
    cx.update(|window, cx| {
        view.update(cx, |w, cx| {
            for (screen, refresh) in [
                (Screen::Doctor, Intent::RunDoctor),
                (Screen::Tools, Intent::RefreshTools),
            ] {
                w.select(FlowId(1), cx);
                assert_eq!(
                    core.intents.try_recv().unwrap().1,
                    Intent::View(Some(FlowId(1)))
                );
                w.open_screen(screen, window, cx);
                assert_eq!(w.screen, screen);
                assert_eq!(w.current_conversation(), None);
                assert_eq!(core.intents.try_recv().unwrap().1, Intent::View(None));
                assert_eq!(core.intents.try_recv().unwrap().1, refresh);
            }
        });
    });
}

#[gpui::test]
fn starting_from_an_issue_opens_the_new_flow_only_when_it_arrives(cx: &mut TestAppContext) {
    let (view, mut core, cx) = workspace(cx, Snapshot::default());
    let issue = GhRef::issue("org/project", 17);
    cx.update(|window, cx| {
        view.update(cx, |w, cx| {
            w.open_new_flow(Some(ProjectId(2)), Some(issue.clone()), window, cx);
            assert_eq!(text_of(&w.form_text, cx), "org/project#17\n\n");
            assert_eq!(core.intents.try_recv().unwrap().1, Intent::View(None));
            w.submit_form(cx);
            assert_eq!(
                core.intents.try_recv().unwrap().1,
                Intent::NewFlow {
                    project: ProjectId(2),
                    settings: w.form.settings.clone(),
                    text: issue.text(),
                    images: vec![],
                    issue: Some(issue.clone()),
                }
            );
            assert_eq!(w.form.issue, Some(issue.clone()));
            assert_eq!(text_of(&w.form_text, cx), "org/project#17\n\n");
            assert_eq!(w.screen, Screen::NewFlow);
        });
    });
    let failed = Snapshot {
        submission: (1, None),
        ..Snapshot::default()
    };
    core.publish.send(failed.into()).unwrap();
    cx.run_until_parked();
    cx.update(|window, cx| {
        view.update(cx, |w, cx| {
            assert_eq!(w.form.issue, Some(issue));
            assert_eq!(text_of(&w.form_text, cx), "org/project#17\n\n");
            w.submit_form(cx);
            assert!(matches!(
                core.intents.try_recv().map(|(_, intent)| intent),
                Ok(Intent::NewFlow { .. })
            ));
            // Typed while it is saved: kept, and the flow still opens.
            write_in(&w.form_text, "and more".into(), window, cx);
        });
    });
    let mut saved = one_flow();
    saved.submission = (2, Some(ConversationId(3)));
    core.publish.send(saved.into()).unwrap();
    cx.run_until_parked();
    assert_eq!(
        core.intents.try_recv().unwrap().1,
        Intent::View(Some(FlowId(1)))
    );
    view.read_with(cx, |w, cx| {
        assert_eq!(w.current_conversation(), Some(ConversationId(3)));
        assert_eq!(w.form.issue, None);
        assert_eq!(text_of(&w.form_text, cx), "and more");
    });
    core.publish.send(Snapshot::default().into()).unwrap();
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |w, _| w.screen), Screen::Nothing);
}

#[gpui::test]
fn an_empty_edit_waits_and_only_its_first_send_rewinds(cx: &mut TestAppContext) {
    let (view, mut core, cx) = workspace(cx, one_flow());
    let conversation = ConversationId(3);
    cx.update(|window, cx| {
        view.update(cx, |w, cx| {
            w.select(FlowId(1), cx);
            assert_eq!(
                core.intents.try_recv().unwrap().1,
                Intent::View(Some(FlowId(1)))
            );
            w.start_edit(conversation, 4, "original", window, cx);
            assert_eq!(text_of(&w.composer, cx), "original");
            write_in(&w.composer, "  ".into(), window, cx);
            w.send_composer(window, cx);
            assert!(core.intents.try_recv().is_err());
            write_in(&w.composer, "revised".into(), window, cx);
            w.send_composer(window, cx);
            assert_eq!(
                core.intents.try_recv().unwrap().1,
                Intent::Rewind {
                    conversation,
                    entry: 4,
                    text: "revised".into(),
                    images: vec![],
                }
            );
            assert_eq!(text_of(&w.composer, cx), "");
            write_in(&w.composer, "next".into(), window, cx);
            w.send_composer(window, cx);
            assert_eq!(
                core.intents.try_recv().unwrap().1,
                Intent::Send {
                    conversation,
                    text: "next".into(),
                    images: vec![],
                }
            );
        });
    });
}

#[gpui::test]
fn a_double_click_on_a_card_answers_it_once(cx: &mut TestAppContext) {
    let (view, mut core, cx) = workspace(cx, one_flow());
    let conversation = ConversationId(3);
    cx.update(|window, cx| {
        view.update(cx, |w, cx| {
            // The first click answers card 1; card 2 is drawn under the second.
            w.click_option(conversation, "1".into(), "Allow".into(), 1, window, cx);
            w.click_option(conversation, "2".into(), "Allow".into(), 2, window, cx);
        });
    });
    let answers: Vec<_> =
        std::iter::from_fn(|| core.intents.try_recv().ok().map(|(_, intent)| intent)).collect();
    assert_eq!(
        answers,
        [Intent::Answer {
            conversation,
            question: "1".into(),
            answer: "Allow".into(),
        }]
    );
}
