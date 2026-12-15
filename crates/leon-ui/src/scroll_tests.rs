//! Scrolling a transcript with the wheel, as the user does, over answers the
//! text library parses off the UI thread (over 4 KB).

use gpui::{Modifiers, ScrollDelta, ScrollEvent, TestAppContext, TouchPhase, point, px};

use crate::selection_tests::{Setup, draw};

/// How far one wheel step scrolls.
const STEP: f32 = 40.;

#[gpui::test]
fn a_scroll_up_into_a_long_answer_moves_by_the_scroll(cx: &mut TestAppContext) {
    let long = "Some words in a long answer, enough of them.\n\n".repeat(90);
    assert!(long.len() > 4 * 1024, "parsed off the UI thread");
    let last = "A line.\n\n".repeat(40);
    let (view, cx) = Setup {
        answers: &[&long, "Can you write the command?", &last],
        guard: false,
        following: true,
        todos: &[],
    }
    .open(cx);
    cx.run_until_parked();
    // The short message between the two answers, where the wheel brings it.
    let mut was: Option<f32> = None;
    while was.is_none_or(|y| y + STEP < 600.) {
        view.update(cx, |v, cx| {
            v.areas.iter().for_each(|area| area.set(None));
            cx.notify();
        });
        cx.simulate_event(ScrollEvent {
            position: point(px(500.), px(300.)),
            delta: ScrollDelta::Pixels(point(px(0.), px(STEP))),
            modifiers: Modifiers::default(),
            touch_phase: TouchPhase::Moved,
            source: gpui::ScrollSource::default(),
        });
        draw(cx);
        // The library's parse lands.
        cx.run_until_parked();
        let now = view.read_with(cx, |v, _| v.areas[1].get().map(|b| f32::from(b.origin.y)));
        if let Some(y) = was {
            assert_eq!(now, Some(y + STEP), "the message moved by the scroll");
        }
        was = now;
    }
}
