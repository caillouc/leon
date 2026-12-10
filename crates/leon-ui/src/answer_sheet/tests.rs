//! The answer sheet drawn on GPUI's test platform (CONV-25): Tab and
//! Shift+Tab go round its answer boxes and the message box, the questions
//! out of sight are counted, Send answers sends what is answered once; and
//! an agent's list item quoted in the message box (CONV-26).

use std::sync::Arc;
use std::time::Instant;

use gpui::{
    Entity, Focusable as _, Modifiers, MouseButton, TestAppContext, VisualTestContext, Window,
    point, prelude::*, px, size,
};
use leon_core::{ConversationView, Detached, Detail, Intent, detached};
use leon_domain::{AskedQuestion, ConversationId, FlowId, GhKind, GhRef, QuestionAnswer, Shortcut};

use super::out_of_sight;
use crate::message_input::write_in;
use crate::workspace::{Tab, Workspace, text_of};
use crate::workspace_tests::one_flow;

const SHOWN: ConversationId = ConversationId(3);

/// The shown conversation's message box and sheet, as the window's content.
struct Composer(Entity<Workspace>);

impl Render for Composer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.0.update(cx, |w, cx| {
            let shown = w.current_conversation().unwrap_or(SHOWN);
            w.render_composer(shown, None, window, cx)
        })
    }
}

/// `count` questions, the first three named.
fn asked(count: u32) -> Vec<AskedQuestion> {
    let named = ["Keep the old endpoint?", "Which database?", "Ship today?"];
    (1..=count)
        .map(|number| AskedQuestion {
            number,
            title: named
                .get(number as usize - 1)
                .map_or_else(|| format!("Question {number}?"), |t| (*t).to_owned()),
            context: None,
            choices: vec!["Yes".into(), "No".into()],
        })
        .collect()
}

fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

/// Changes the shown conversation as the core's next snapshot would.
fn change(
    view: &Entity<Workspace>,
    cx: &mut VisualTestContext,
    f: impl FnOnce(&mut ConversationView),
) {
    view.update(cx, |w, _| {
        let snapshot = Arc::make_mut(&mut w.snapshot);
        if let Some(s) = Arc::make_mut(&mut snapshot.conversations).get_mut(&SHOWN) {
            f(s);
        }
    });
    draw(cx);
}

/// The one flow shown, its conversation's agent having asked three
/// questions.
fn open(cx: &mut TestAppContext) -> (Entity<Workspace>, Detached, &mut VisualTestContext) {
    open_with(cx, 3)
}

/// The one flow shown, its conversation's agent having asked `count`
/// questions.
fn open_with(
    cx: &mut TestAppContext,
    count: u32,
) -> (Entity<Workspace>, Detached, &mut VisualTestContext) {
    let mut snapshot = one_flow();
    Arc::make_mut(&mut snapshot.conversations)
        .entry(SHOWN)
        .and_modify(|s| s.asked = asked(count));
    let (core, channel) = detached(snapshot);
    cx.update(|cx| {
        gpui_component::init(cx);
        crate::shortcuts::install(cx);
        crate::theme::install(cx);
    });
    let mut workspace = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let w = cx.new(|cx| Workspace::new(&core, Instant::now(), window, cx));
        workspace = Some(w.clone());
        let view = cx.new(|cx| {
            cx.observe(&w, |_, _, cx| cx.notify()).detach();
            Composer(w)
        });
        gpui_component::Root::new(view, window, cx)
    });
    let view = workspace.unwrap_or_else(|| unreachable!("made with the window"));
    view.update(cx, |w, cx| {
        w.select(FlowId(1), cx);
        w.tabs.insert(FlowId(1), Tab::Conversation(SHOWN));
    });
    cx.simulate_resize(size(px(900.), px(700.)));
    draw(cx);
    (view, channel, cx)
}

/// Where the keyboard is: a question's answer box, else (`None`) the
/// message box.
fn focused(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<u32> {
    cx.update(|window, cx| {
        let w = view.read(cx);
        let answer = w.sheets.answers[&SHOWN]
            .iter()
            .find(|(_, a)| a.words.focus_handle(cx).is_focused(window))
            .map(|(number, _)| *number);
        assert!(
            answer.is_some() || w.composer.focus_handle(cx).is_focused(window),
            "the keyboard is on an answer or the message box"
        );
        answer
    })
}

fn focus(view: &Entity<Workspace>, number: u32, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        let words = view.read(cx).sheets.answers[&SHOWN][&number].words.clone();
        words.focus_handle(cx).focus(window, cx);
    });
    draw(cx);
}

/// The answers sent since the last call.
fn answers_sent(core: &mut Detached) -> Vec<Intent> {
    std::iter::from_fn(|| core.intents.try_recv().ok().map(|(_, intent)| intent))
        .filter(|i| matches!(i, Intent::AnswerQuestions { .. }))
        .collect()
}

#[gpui::test]
fn tab_goes_round_the_answer_boxes_and_the_message_box(cx: &mut TestAppContext) {
    let (view, _core, cx) = open(cx);
    focus(&view, 1, cx);
    let steps = [
        ("tab", Some(2)),
        ("tab", Some(3)),
        ("tab", None),
        ("shift-tab", Some(3)),
        ("shift-tab", Some(2)),
        ("shift-tab", Some(1)),
        ("shift-tab", None),
    ];
    for (key, next) in steps {
        cx.simulate_keystrokes(key);
        draw(cx);
        assert_eq!(focused(&view, cx), next, "after {key}");
    }
}

/// Scrolled to a later question, the sheet counts those whose title left
/// sight above, as it counts those below.
#[gpui::test]
fn questions_out_of_sight_are_counted_above_and_below(cx: &mut TestAppContext) {
    let (view, _core, cx) = open_with(cx, 8);
    let fold = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| out_of_sight(&view.read(cx).sheets.scrolls[&SHOWN], 8))
    };
    let (above, below) = fold(cx);
    assert_eq!(above, 0);
    assert!(below > 0, "a long sheet has questions below");
    focus(&view, 7, cx);
    cx.simulate_keystrokes("tab");
    // A frame scrolls to the eighth, the next lays it out.
    draw(cx);
    draw(cx);
    let (above, below) = fold(cx);
    assert!(above > 0, "the first questions left sight above");
    assert_eq!(below, 0);
}

/// Each conversation's sheet keeps its own scroll: another one, with as
/// many questions, opens at its first; back on the first, it is where it was.
#[gpui::test]
fn each_conversation_s_sheet_scrolls_on_its_own(cx: &mut TestAppContext) {
    let (view, _core, cx) = open_with(cx, 8);
    let other = ConversationId(4);
    view.update(cx, |w, _| {
        let snapshot = Arc::make_mut(&mut w.snapshot);
        Arc::make_mut(&mut snapshot.flows)[0]
            .conversations
            .push(other);
        let conversations = Arc::make_mut(&mut snapshot.conversations);
        let mut s = conversations[&SHOWN].clone();
        s.conversation.id = other;
        conversations.insert(other, s);
    });
    let above = |id, cx: &mut VisualTestContext| {
        cx.update(|_, cx| out_of_sight(&view.read(cx).sheets.scrolls[&id], 8).0)
    };
    let show = |id, cx: &mut VisualTestContext| {
        view.update(cx, |w, _| {
            w.tabs.insert(FlowId(1), Tab::Conversation(id));
        });
        draw(cx);
        draw(cx);
    };
    focus(&view, 7, cx);
    cx.simulate_keystrokes("tab");
    draw(cx);
    draw(cx);
    assert!(above(SHOWN, cx) > 0, "the first sheet scrolled down");
    show(other, cx);
    assert_eq!(above(other, cx), 0, "the other opens at its first question");
    show(SHOWN, cx);
    assert!(above(SHOWN, cx) > 0, "the first is where it was");
}

/// The scrollbar sits in the card's padding at the right of the questions:
/// dragging its thumb down scrolls them, and the counts follow.
#[gpui::test]
fn dragging_the_scrollbar_scrolls_the_questions(cx: &mut TestAppContext) {
    let (view, _core, cx) = open_with(cx, 8);
    let area = cx.update(|_, cx| view.read(cx).sheets.scrolls[&SHOWN].bounds());
    // The thumb: 4 in from the bar's right, 12 past the area's.
    let x = area.right() + px(5.);
    let (from, to) = (area.top() + px(10.), area.bottom() - px(2.));
    let none = Modifiers::none();
    cx.simulate_mouse_move(point(x, from), None, none);
    cx.simulate_mouse_down(point(x, from), MouseButton::Left, none);
    cx.simulate_mouse_move(point(x, to), MouseButton::Left, none);
    cx.simulate_mouse_up(point(x, to), MouseButton::Left, none);
    draw(cx);
    draw(cx);
    let (shift, (above, below)) = cx.update(|_, cx| {
        let scroll = &view.read(cx).sheets.scrolls[&SHOWN];
        (scroll.offset().y, out_of_sight(scroll, 8))
    });
    assert!(shift < px(0.), "the questions scrolled");
    assert!(above > 0, "the first questions left sight above");
    assert_eq!(below, 0);
}

/// In a narrow pane, a question with eight long choices (each wrapping in
/// its chip) is taller than the sheet's scroll area: Tab scrolls to its
/// end, where its answer box is.
#[gpui::test]
fn tab_into_a_tall_question_shows_its_answer_box(cx: &mut TestAppContext) {
    let (view, _core, cx) = open(cx);
    let long = "Keep it for one more minor release, mark it deprecated and warn in the logs";
    change(&view, cx, |s| {
        s.asked[1].choices = (1..=8).map(|n| format!("{n}. {long}")).collect();
    });
    cx.simulate_resize(size(px(420.), px(700.)));
    draw(cx);
    focus(&view, 1, cx);
    cx.simulate_keystrokes("tab");
    draw(cx);
    draw(cx);
    let (bottom, area, taller) = cx.update(|_, cx| {
        let scroll = &view.read(cx).sheets.scrolls[&SHOWN];
        let (area, block) = (scroll.bounds(), scroll.bounds_for_item(1));
        let block = block.unwrap_or_else(|| unreachable!("laid out"));
        (
            block.bottom() + scroll.offset().y,
            area.bottom(),
            block.size.height > area.size.height,
        )
    });
    assert!(taller, "the question is taller than the area");
    assert!(bottom <= area + px(1.), "its end, the box, shows");
}

#[gpui::test]
fn send_answers_sends_what_is_answered_and_keeps_it_until_sent(cx: &mut TestAppContext) {
    let (view, mut core, cx) = open(cx);
    view.update(cx, |w, _| w.choose(SHOWN, 1, "Yes"));
    cx.update(|window, cx| {
        let words = view.read(cx).sheets.answers[&SHOWN][&2].words.clone();
        write_in(&words, "Postgres".into(), window, cx);
    });
    focus(&view, 2, cx);
    cx.simulate_keystrokes(Shortcut::SendAnswers.default_key());
    draw(cx);
    assert_eq!(
        answers_sent(&mut core),
        [Intent::AnswerQuestions {
            conversation: SHOWN,
            answers: vec![
                QuestionAnswer {
                    number: 1,
                    title: "Keep the old endpoint?".into(),
                    choice: Some("Yes".into()),
                    words: String::new(),
                },
                QuestionAnswer {
                    number: 2,
                    title: "Which database?".into(),
                    choice: None,
                    words: "Postgres".into(),
                },
            ],
        }]
    );
    // Until the core says they are sent (its next snapshot), what was
    // typed stays: a save that fails loses nothing.
    let kept = cx.update(|_, cx| {
        let words = view.read(cx).sheets.answers[&SHOWN][&2].words.clone();
        text_of(&words, cx)
    });
    assert_eq!(kept, "Postgres");
}

/// The same question asked again with other choices: a choice picked
/// that it no longer offers goes, so it is never sent unseen; "Not sure"
/// stays, as every question offers it.
#[gpui::test]
fn a_choice_no_longer_offered_is_dropped(cx: &mut TestAppContext) {
    let (view, _core, cx) = open(cx);
    view.update(cx, |w, _| {
        w.choose(SHOWN, 1, "Yes");
        w.choose(SHOWN, 2, leon_domain::NOT_SURE);
    });
    change(&view, cx, |s| {
        for q in &mut s.asked {
            q.choices = vec!["Red".into(), "Blue".into()];
        }
    });
    let answers = cx.update(|_, cx| view.read(cx).sheet_answers(SHOWN, cx));
    assert_eq!(
        answers,
        [QuestionAnswer {
            number: 2,
            title: "Which database?".into(),
            choice: Some(leon_domain::NOT_SURE.into()),
            words: String::new(),
        }]
    );
}

/// A question asked again under the same number is another: its old draft
/// goes, so an answer never lands on the new question.
#[gpui::test]
fn a_replaced_question_starts_with_an_empty_answer(cx: &mut TestAppContext) {
    let (view, _core, cx) = open(cx);
    view.update(cx, |w, _| w.choose(SHOWN, 1, "Yes"));
    cx.update(|window, cx| {
        let words = view.read(cx).sheets.answers[&SHOWN][&2].words.clone();
        write_in(&words, "Postgres".into(), window, cx);
    });
    let mut replaced = asked(3);
    replaced[0].title = "Rename the endpoint?".into();
    cx.update(|window, cx| {
        view.update(cx, |w, cx| w.sync_sheet(SHOWN, &replaced, window, cx));
    });
    let answers = cx.update(|_, cx| view.read(cx).sheet_answers(SHOWN, cx));
    assert_eq!(
        answers,
        [QuestionAnswer {
            number: 2,
            title: "Which database?".into(),
            choice: None,
            words: "Postgres".into(),
        }]
    );
}

/// Once every question is answered, an answer sent never comes back: the
/// same question asked again later starts empty.
#[gpui::test]
fn a_question_asked_again_after_its_answer_was_sent_starts_empty(cx: &mut TestAppContext) {
    let (view, _core, cx) = open(cx);
    view.update(cx, |w, _| w.choose(SHOWN, 1, "Yes"));
    change(&view, cx, |s| s.asked.clear());
    change(&view, cx, |s| s.asked = asked(3));
    let answers = cx.update(|_, cx| view.read(cx).sheet_answers(SHOWN, cx));
    assert_eq!(answers, []);
}

/// "Skip the rest" keeps what was typed until the core has dropped the
/// questions: a skip it could not save loses nothing.
#[gpui::test]
fn skip_keeps_what_was_typed_until_the_questions_go(cx: &mut TestAppContext) {
    let (view, mut core, cx) = open(cx);
    cx.update(|window, cx| {
        let words = view.read(cx).sheets.answers[&SHOWN][&2].words.clone();
        write_in(&words, "Postgres".into(), window, cx);
    });
    view.update(cx, |w, cx| w.skip_questions(SHOWN, cx));
    draw(cx);
    let sent: Vec<Intent> =
        std::iter::from_fn(|| core.intents.try_recv().ok().map(|(_, intent)| intent)).collect();
    assert!(sent.contains(&Intent::SkipQuestions(SHOWN)));
    let kept = cx.update(|_, cx| view.read(cx).sheet_answers(SHOWN, cx));
    assert_eq!(kept.len(), 1, "the typed answer stays");
    change(&view, cx, |s| s.asked.clear());
    let kept = cx.update(|_, cx| view.read(cx).sheet_answers(SHOWN, cx));
    assert_eq!(kept, []);
}

/// A dialog or drawer open above the sheet keeps Send answers for itself:
/// the answers underneath go only once it is closed.
#[gpui::test]
fn an_overlay_keeps_send_answers_from_the_sheet(cx: &mut TestAppContext) {
    let (view, mut core, cx) = open(cx);
    view.update(cx, |w, _| w.choose(SHOWN, 1, "Yes"));
    let overlays: [fn(&mut Workspace, bool); 2] = [
        |w, open| w.members.folders_of = open.then_some(leon_domain::ProjectId(1)),
        |w, open| {
            let pull_request = GhRef {
                kind: GhKind::PullRequest,
                repo: "acme/api".into(),
                number: 12,
            };
            Arc::make_mut(&mut w.snapshot).detail =
                open.then(|| Detail::Failed(pull_request, "Not found".into()));
        },
    ];
    for overlay in overlays {
        view.update(cx, |w, _| overlay(w, true));
        cx.simulate_keystrokes(Shortcut::SendAnswers.default_key());
        draw(cx);
        assert_eq!(answers_sent(&mut core), []);
        view.update(cx, |w, _| overlay(w, false));
    }
    cx.simulate_keystrokes(Shortcut::SendAnswers.default_key());
    draw(cx);
    assert_eq!(answers_sent(&mut core).len(), 1);
}

#[gpui::test]
fn an_answered_list_item_is_quoted_at_the_end_of_the_box(cx: &mut TestAppContext) {
    let (view, _core, cx) = open(cx);
    cx.update(|window, cx| {
        view.update(cx, |w, cx| {
            write_in(&w.composer, "Thanks.".into(), window, cx);
            w.quote_in_message_box(SHOWN, "> 2. Which database?", window, cx);
        });
    });
    let (text, caret, box_focused) = cx.update(|window, cx| {
        let composer = &view.read(cx).composer;
        (
            text_of(composer, cx),
            composer.read(cx).cursor(),
            composer.focus_handle(cx).is_focused(window),
        )
    });
    assert_eq!(text, "Thanks.\n\n> 2. Which database?\n\n");
    assert_eq!(caret, text.len(), "the caret after the quote");
    assert!(box_focused);
}
