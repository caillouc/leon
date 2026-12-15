//! Selecting text with the mouse in a transcript, as the user does: real
//! entries in the real list, in gpui-component's `Root` (which holds the
//! window's selection), dragged a few pixels at a time and copied with the
//! copy key. GPUI's test platform lays text out in a fixed-width font:
//! every character is 0.6 of the text size wide.
//!
//! The tests marked `ignore` fail because of gpui-base 0.10.0's window
//! selection, which Leon cannot change; each says what the library does.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    AnyElement, Bounds, ClipboardItem, Context, Entity, FocusHandle, ListAlignment, ListState,
    Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Render,
    TestAppContext, VisualTestContext, WeakEntity, Window, div, point, prelude::*, px, size,
};
use leon_domain::{ConversationId, Entry, TimedEntry};

use crate::click_slop::{Press, guard};
use crate::steady::Grip;
use crate::transcript::{entry_view, framed, transcript_list};
use crate::widgets::{Area, probe};

/// The app's text size, as the workspace sets it.
const TEXT: f32 = 13.;
/// A character's width at that size.
const CHAR: f32 = TEXT * 0.6;
/// A line's height at that size.
const LINE: f32 = 21.;
/// An answer's margin above its text (`my_1`).
const ABOVE: f32 = 4.;
/// In [`CODE`], the middle of the code's first line, from the answer's top:
/// the sentence, the gap after it, the block's border and padding.
const CODE_TOP: f32 = ABOVE + LINE + 12. + 15. + CODE_LINE / 2.;
/// A code line's height (1.6 times the text).
const CODE_LINE: f32 = TEXT * 1.6;

/// A transcript of agent answers, and to its right, when given, a pane of
/// to-dos as the right pane's Info tab shows them.
pub(crate) struct View {
    answers: Vec<String>,
    pub(crate) state: ListState,
    grip: Grip,
    press: Option<Press>,
    todos: Vec<String>,
    pub(crate) areas: Vec<Area>,
    focus: FocusHandle,
}

impl Render for View {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let answers: Arc<Vec<TimedEntry>> = Arc::new(
            self.answers
                .iter()
                .map(|text| TimedEntry {
                    at: 0,
                    entry: Entry::Agent { text: text.clone() },
                })
                .collect(),
        );
        let areas = self.areas.clone();
        let item = move |ix: usize, _: &mut Window, _: &mut gpui::App| -> AnyElement {
            let answer = entry_view(
                ConversationId(1),
                ix,
                &answers[ix],
                false,
                &WeakEntity::new_invalid(),
                &HashMap::new(),
            );
            framed(
                div()
                    .relative()
                    .child(probe(areas[ix].clone()))
                    .child(answer)
                    .into_any_element(),
            )
        };
        div()
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .text_size(crate::theme::rem(TEXT))
            .children(self.press.as_ref().map(guard))
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(transcript_list(&self.state, &self.grip, item)),
            )
            .when(!self.todos.is_empty(), |d| {
                d.child(
                    div().w(px(280.)).p_3().flex().flex_col().gap_2().children(
                        self.todos
                            .iter()
                            .enumerate()
                            .map(|(n, text)| crate::markdown::markdown(("todo", n), text)),
                    ),
                )
            })
    }
}

pub(crate) struct Setup<'a> {
    pub(crate) answers: &'a [&'a str],
    /// The click slop guard, as the workspace has it.
    pub(crate) guard: bool,
    /// Bottom-aligned, following its end, as a conversation's list.
    pub(crate) following: bool,
    pub(crate) todos: &'a [&'a str],
}

impl Setup<'_> {
    pub(crate) fn open(self, cx: &mut TestAppContext) -> (Entity<View>, &mut VisualTestContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            crate::theme::install(cx);
        });
        let (root, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| {
                let n = self.answers.len();
                let state = if self.following {
                    let state = ListState::new(n, ListAlignment::Bottom, px(400.));
                    state.set_follow_mode(gpui::FollowMode::Tail);
                    crate::parse_wait::wait_for_parse(&state);
                    state
                } else {
                    ListState::new(n, ListAlignment::Top, px(400.))
                };
                View {
                    answers: self.answers.iter().map(|&a| a.to_owned()).collect(),
                    state,
                    grip: Grip::default(),
                    press: self.guard.then(Press::default),
                    todos: self.todos.iter().map(|&t| t.to_owned()).collect(),
                    areas: (0..n).map(|_| Area::default()).collect(),
                    focus: cx.focus_handle(),
                }
            });
            // Something in the window has the keys, as in the app.
            view.read(cx).focus.clone().focus(window, cx);
            gpui_component::Root::new(view, window, cx)
        });
        cx.simulate_resize(size(px(1000.), px(700.)));
        draw(cx);
        let view = root.read_with(cx, |root, _| {
            root.view()
                .clone()
                .downcast::<View>()
                .unwrap_or_else(|_| unreachable!("the root holds the view"))
        });
        draw(cx);
        (view, cx)
    }
}

pub(crate) fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

/// Where answer `ix` is drawn, its top margin included.
fn area(view: &Entity<View>, ix: usize, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    view.read_with(cx, |v, _| v.areas[ix].get())
        .unwrap_or_else(|| unreachable!("answer {ix} was drawn"))
}

/// Inside character `col` of text line `row` of answer `ix`.
fn at(
    view: &Entity<View>,
    ix: usize,
    row: f32,
    col: f32,
    cx: &mut VisualTestContext,
) -> Point<Pixels> {
    let b = area(view, ix, cx);
    point(
        b.origin.x + px(CHAR * col + 1.),
        b.origin.y + px(ABOVE + LINE * row + LINE / 2.),
    )
}

/// A hand's way from `a` to `b`: a point every 3 pixels.
fn path(a: Point<Pixels>, b: Point<Pixels>) -> Vec<Point<Pixels>> {
    let (dx, dy) = (f32::from(b.x - a.x), f32::from(b.y - a.y));
    let steps = (dx.abs().max(dy.abs()) / 3.).ceil().max(1.);
    std::iter::successors(Some(0_f32), |i| (*i < steps).then_some(i + 1.))
        .map(|i| point(a.x + px(dx * i / steps), a.y + px(dy * i / steps)))
        .collect()
}

/// Presses at `a`, drags to `b` a frame per step, `each` run before every
/// frame, and lets go.
fn drag_with(
    a: Point<Pixels>,
    b: Point<Pixels>,
    cx: &mut VisualTestContext,
    mut each: impl FnMut(&mut VisualTestContext),
) {
    let modifiers = Modifiers::default();
    cx.simulate_event(MouseDownEvent {
        position: a,
        modifiers,
        button: MouseButton::Left,
        click_count: 1,
        first_mouse: false,
    });
    each(cx);
    draw(cx);
    for position in path(a, b).into_iter().skip(1) {
        cx.simulate_event(MouseMoveEvent {
            position,
            modifiers,
            pressed_button: Some(MouseButton::Left),
        });
        each(cx);
        draw(cx);
    }
    cx.simulate_event(MouseUpEvent {
        position: b,
        modifiers,
        button: MouseButton::Left,
        click_count: 1,
    });
    draw(cx);
}

fn drag(a: Point<Pixels>, b: Point<Pixels>, cx: &mut VisualTestContext) {
    drag_with(a, b, cx, |_| {});
}

/// What the copy key puts on the clipboard.
fn copied(cx: &mut VisualTestContext) -> String {
    cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
    cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-c"
    } else {
        "ctrl-c"
    });
    cx.read_from_clipboard()
        .and_then(|item| item.text())
        .unwrap_or_default()
}

const FIRST: &str = "alpha bravo charlie delta echo foxtrot\n\nsecond paragraph here";
const SECOND: &str = "golf hotel india juliet kilo lima";
const CODE: &str =
    "Run this:\n\n```rust\nfn main() {\n    let answer = 42;\n    println!(\"{answer}\");\n}\n```";

#[gpui::test]
fn a_drag_selects_the_text_it_covers(cx: &mut TestAppContext) {
    for guard in [false, true] {
        let mut cx = TestAppContext::build(cx.dispatcher.clone(), None);
        let (view, cx) = Setup {
            answers: &[FIRST, SECOND],
            guard,
            following: false,
            todos: &[],
        }
        .open(&mut cx);
        // (answer, row, column) from, to, copied.
        let cases = [
            ((0, 0., 2.), (0, 0., 8.), "pha br"),
            ((0, 0., 6.), (0, 0., 14.), "bravo ch"),
            // Backwards.
            ((0, 0., 14.), (0, 0., 6.), "bravo ch"),
            // Into the next answer, and back up from it.
            (
                (0, 0., 6.),
                (1, 0., 9.),
                "bravo charlie delta echo foxtrot\nsecond paragraph here\n\ngolf hote",
            ),
            (
                (1, 0., 9.),
                (0, 0., 6.),
                "bravo charlie delta echo foxtrot\nsecond paragraph here\n\ngolf hote",
            ),
        ];
        for ((ia, ra, ca), (ib, rb, cb), expected) in cases {
            let (a, b) = (at(&view, ia, ra, ca, cx), at(&view, ib, rb, cb, cx));
            drag(a, b, cx);
            assert_eq!(copied(cx), expected, "guard {guard}, {a:?} to {b:?}");
        }
    }
}

#[gpui::test]
fn a_drag_in_a_code_block_copies_the_part_it_covers(cx: &mut TestAppContext) {
    let (view, cx) = Setup {
        answers: &[CODE],
        guard: true,
        following: false,
        todos: &[],
    }
    .open(cx);
    let b = area(&view, 0, cx);
    // The code's text, after the block's border and padding.
    let code = |row: f32, col: f32| {
        point(
            b.origin.x + px(17. + CHAR * col + 1.),
            b.origin.y + px(CODE_TOP + CODE_LINE * row),
        )
    };
    let cases = [
        (code(0., 3.), code(0., 11.), "main() {"),
        (code(1., 8.), code(1., 14.), "answer"),
        (
            code(0., 3.),
            code(2., 13.),
            "main() {\n    let answer = 42;\n    println!(",
        ),
        // From the sentence above into the code.
        (
            at(&view, 0, 0., 4., cx),
            code(1., 11.),
            "this:\nfn main() {\n    let ans",
        ),
    ];
    for (a, b, expected) in cases {
        drag(a, b, cx);
        assert_eq!(copied(cx), expected, "{a:?} to {b:?}");
    }
}

#[gpui::test]
fn a_pointer_off_the_text_selects_up_to_where_it_is(cx: &mut TestAppContext) {
    let (view, cx) = Setup {
        answers: &[FIRST, SECOND],
        guard: true,
        following: false,
        todos: &[],
    }
    .open(cx);
    let (first, second) = (area(&view, 0, cx), area(&view, 1, cx));
    let start = at(&view, 0, 0., 6., cx);
    let cases = [
        // Past the end of its line.
        (
            point(first.right() - px(4.), start.y),
            "bravo charlie delta echo foxtrot",
        ),
        // Left of the text, in the item's padding.
        (point(first.left() - px(12.), start.y), "alpha"),
        // Between its two paragraphs.
        (
            point(start.x, first.top() + px(ABOVE + LINE + 6.)),
            "bravo charlie delta echo foxtrot",
        ),
        // Between the two answers.
        (
            point(start.x, second.top() - px(4.)),
            "bravo charlie delta echo foxtrot\nsecond paragraph here",
        ),
        // Below the last one.
        (
            point(start.x, second.bottom() + px(60.)),
            "bravo charlie delta echo foxtrot\nsecond paragraph here\n\ngolf hotel india juliet kilo lima",
        ),
    ];
    for (end, expected) in cases {
        drag(start, end, cx);
        assert_eq!(copied(cx), expected, "to {end:?}");
    }
}

#[gpui::test]
fn a_drag_across_a_tldr_answer_selects_its_parts(cx: &mut TestAppContext) {
    let answer = "Fixed the retry loop.\n\nTLDR: it works now, merge it.\n\nThanks.";
    let (view, cx) = Setup {
        answers: &[answer],
        guard: true,
        following: false,
        todos: &[],
    }
    .open(cx);
    // Paragraphs 12 px apart; the TLDR paragraph after its word and gap.
    let tldr_row = 1. + 12. / LINE;
    let cases = [
        (
            at(&view, 0, 0., 10., cx),
            at(&view, 0, tldr_row, 17., cx),
            "retry loop.\n\nit works now",
        ),
        (
            at(&view, 0, 2. + 24. / LINE, 3., cx),
            at(&view, 0, 0., 10., cx),
            "retry loop.\n\nit works now, merge it.\n\nTha",
        ),
    ];
    for (a, b, expected) in cases {
        drag(a, b, cx);
        assert_eq!(copied(cx), expected, "{a:?} to {b:?}");
    }
}

/// While an agent writes, its list follows the end and the text moves up
/// under a pointer held still: the selection grew over what moved.
#[gpui::test]
fn text_under_a_held_drag_stays_put_while_the_agent_writes(cx: &mut TestAppContext) {
    let earlier = "x ".repeat(2000);
    let (view, cx) = Setup {
        answers: &[&earlier, FIRST, SECOND, "Working"],
        guard: true,
        following: true,
        todos: &[],
    }
    .open(cx);
    // A word a frame, a new paragraph every eighth.
    let mut words = 0;
    let write = |cx: &mut VisualTestContext| {
        words += 1;
        view.update(cx, |v, cx| {
            let last = v.answers.len() - 1;
            v.answers[last].push_str(if words % 8 == 0 { "\n\nmore" } else { " more" });
            // As the workspace does for the answer being written.
            v.state.remeasure_items(last..last + 1);
            cx.notify();
        });
    };
    let (a, b) = (at(&view, 1, 0., 6., cx), at(&view, 1, 0., 14., cx));
    let before = area(&view, 1, cx);
    drag_with(a, b, cx, write);
    assert_eq!(copied(cx), "bravo ch");
    assert_eq!(area(&view, 1, cx), before, "the text did not move");
    // Back at the end, it follows again.
    view.update(cx, |v, _| v.state.scroll_to_end());
    draw(cx);
    assert!(view.read_with(cx, |v, _| v.state.is_following_tail()));
}

#[gpui::test]
fn a_click_or_a_drag_with_nothing_new_leaves_the_list_following(cx: &mut TestAppContext) {
    let earlier = "x ".repeat(2000);
    let (view, cx) = Setup {
        answers: &[&earlier, FIRST, SECOND],
        guard: true,
        following: true,
        todos: &[],
    }
    .open(cx);
    let (a, b) = (at(&view, 1, 0., 6., cx), at(&view, 1, 0., 14., cx));
    let before = area(&view, 1, cx);
    // A click, then a drag that a frame redrawn without change goes along.
    drag(a, point(a.x + px(1.), a.y), cx);
    drag_with(a, b, cx, |cx| view.update(cx, |_, cx| cx.notify()));
    assert_eq!(copied(cx), "bravo ch");
    assert_eq!(area(&view, 1, cx), before, "the text did not move");
    assert!(view.read_with(cx, |v, _| v.state.is_following_tail()));
    // New text then still scrolls the list to its end.
    view.update(cx, |v, cx| {
        v.answers.push("next".into());
        v.areas.push(Area::default());
        v.state.splice(3..3, 1);
        cx.notify();
    });
    draw(cx);
    assert!(area(&view, 1, cx).top() < before.top(), "the list followed");
}

/// Brought back within a pixel of its end (by letting go of a drag, by the
/// wheel), the list follows again but keeps the top it was drawn from until
/// it is drawn anew, which an idle conversation is not: a press must not
/// move it.
#[gpui::test]
fn a_press_once_back_near_the_end_leaves_the_text_still(cx: &mut TestAppContext) {
    let earlier = "x ".repeat(2000);
    let (view, cx) = Setup {
        answers: &[&earlier, FIRST, SECOND],
        guard: true,
        following: true,
        todos: &[],
    }
    .open(cx);
    view.update(cx, |v, _| {
        let state = &v.state;
        // Drawn from half a pixel above its end.
        state.set_follow_mode(gpui::FollowMode::Normal);
        state.scroll_by(px(24.) - state.viewport_bounds().size.height);
        let top = state.logical_scroll_top();
        state.set_follow_mode(gpui::FollowMode::Tail);
        state.scroll_to(gpui::ListOffset {
            offset_in_item: top.offset_in_item - px(0.5),
            ..top
        });
    });
    draw(cx);
    let top = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.state.logical_scroll_top());
    let before = top(cx);
    assert!(view.read_with(cx, |v, _| v.state.is_following_tail()));
    assert!(before.item_ix < 3, "drawn from {before:?}, not its end");
    let position = at(&view, 1, 0., 6., cx);
    cx.simulate_event(MouseDownEvent {
        position,
        modifiers: Modifiers::default(),
        button: MouseButton::Left,
        click_count: 1,
        first_mouse: false,
    });
    draw(cx);
    let after = top(cx);
    let moved = after.offset_in_item - before.offset_in_item;
    assert!(
        after.item_ix == before.item_ix && moved.abs() <= px(1.),
        "the list moved from {before:?} to {after:?}"
    );
}

/// gpui-base: a point over no text view (the gap between two answers, a
/// tool row, padding) is given to the view with the lowest top above it in
/// the whole window, whatever its column, and every view painted between
/// the two ends takes part with a band as wide as the window. The right
/// pane's to-dos come in.
#[gpui::test]
#[ignore = "gpui-base 0.10.0: selection endpoints fall back to any pane's text"]
fn a_drag_ending_between_answers_takes_no_other_panes_text(cx: &mut TestAppContext) {
    let (view, cx) = Setup {
        answers: &[FIRST, SECOND, "mike november oscar papa"],
        guard: true,
        following: false,
        todos: &["first todo", "second todo", "third todo", "fourth todo"],
    }
    .open(cx);
    let start = at(&view, 0, 0., 6., cx);
    let gap = point(start.x, area(&view, 2, cx).top() - px(4.));
    drag(start, gap, cx);
    assert_eq!(
        copied(cx),
        "bravo charlie delta echo foxtrot\nsecond paragraph here\n\ngolf hotel india juliet kilo lima"
    );
}

/// gpui-base: a view that leaves the window ends the selection it holds an
/// end of. A drag scrolling the list until its start is out of view loses
/// everything.
#[gpui::test]
#[ignore = "gpui-base 0.10.0: a selection is cleared once its start scrolls out of a list"]
fn a_selection_keeps_its_start_once_scrolled_out_of_view(cx: &mut TestAppContext) {
    let answers: Vec<String> = (0..60).map(|i| format!("answer {i} with words")).collect();
    let answers: Vec<&str> = answers.iter().map(String::as_str).collect();
    let (view, cx) = Setup {
        answers: &answers,
        guard: true,
        following: false,
        todos: &[],
    }
    .open(cx);
    let start = at(&view, 2, 0., 7., cx);
    // Held at the window's bottom edge, the list scrolls on its own.
    drag_with(start, point(start.x, px(699.)), cx, |cx| {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(100));
        cx.run_until_parked();
    });
    let text = copied(cx);
    assert!(
        text.starts_with("2 with words\n\nanswer 3"),
        "copied {text:?}"
    );
}

/// gpui-base: the copy key trims what it copies, so the first line of code
/// selected from its start loses its indent.
#[gpui::test]
#[ignore = "gpui-base 0.10.0: copy trims the selected text"]
fn copied_code_keeps_its_indent(cx: &mut TestAppContext) {
    let (view, cx) = Setup {
        answers: &[CODE],
        guard: true,
        following: false,
        todos: &[],
    }
    .open(cx);
    let b = area(&view, 0, cx);
    let line = |row: f32| b.origin.y + px(CODE_TOP + CODE_LINE * row);
    drag(
        point(b.origin.x + px(18.), line(1.)),
        point(b.origin.x + px(400.), line(2.)),
        cx,
    );
    assert_eq!(
        copied(cx),
        "    let answer = 42;\n    println!(\"{answer}\");"
    );
}
