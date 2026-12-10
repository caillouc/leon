//! An answer is read once the user is back on it (NAV-4): when Leon comes to
//! the front, the conversation shown is read at the user's first click,
//! scroll or key in the main view, not on the window's focus alone, nor on
//! the click that only brought the window up.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Bounds, DispatchPhase, IntoElement, MouseDownEvent, Pixels, Point, ScrollEvent, canvas,
    prelude::*,
};
use leon_core::{CoreHandle, Intent};

/// Whether the user is back on Leon since it last went behind another app.
pub(crate) type Present = Rc<Cell<bool>>;

/// The user is back: the core counts what is shown as seen again.
pub(crate) fn arrive(present: &Present, core: &CoreHandle) {
    if !present.replace(true) {
        core.send(Intent::WindowActive(true));
    }
}

/// Leon went behind another app: nothing shown is seen until the user is
/// back.
pub(crate) fn leave(present: &Present, core: &CoreHandle) {
    present.set(false);
    core.send(Intent::WindowActive(false));
}

/// Whether a press at `at` is the user at work in `bounds`, not the click
/// that brought the window up.
fn counts(first_mouse: bool, at: Point<Pixels>, bounds: Bounds<Pixels>) -> bool {
    !first_mouse && bounds.contains(&at)
}

/// An element filling the main view whose listeners notice the user there.
pub(crate) fn watch(present: &Present, core: &CoreHandle) -> impl IntoElement {
    let (present, core) = (Rc::clone(present), core.clone());
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let (down, down_core) = (Rc::clone(&present), core.clone());
            window.on_mouse_event(move |e: &MouseDownEvent, phase, _, _| {
                if phase == DispatchPhase::Capture && counts(e.first_mouse, e.position, bounds) {
                    arrive(&down, &down_core);
                }
            });
            let (wheel, wheel_core) = (Rc::clone(&present), core.clone());
            window.on_mouse_event(move |e: &ScrollEvent, phase, _, _| {
                if phase == DispatchPhase::Capture && bounds.contains(&e.position) {
                    arrive(&wheel, &wheel_core);
                }
            });
        },
    )
    .absolute()
    .size_full()
}

#[cfg(test)]
mod tests {
    use gpui::{Bounds, point, px, size};

    use super::counts;

    #[test]
    fn the_first_activity_after_leaving_reports_the_return_only_once() {
        use leon_core::{Intent, Snapshot, detached};

        let (core, mut channel) = detached(Snapshot::default());
        let present = super::Present::default();
        for _ in 0..2 {
            super::leave(&present, &core);
            super::arrive(&present, &core);
            super::arrive(&present, &core);
            assert_eq!(
                channel.intents.try_recv().unwrap().1,
                Intent::WindowActive(false)
            );
            assert_eq!(
                channel.intents.try_recv().unwrap().1,
                Intent::WindowActive(true)
            );
            assert!(channel.intents.try_recv().is_err());
        }
    }

    #[test]
    fn the_click_that_brings_leon_up_is_not_reading() {
        let main = Bounds::new(point(px(300.), px(0.)), size(px(800.), px(700.)));
        let cases = [
            (false, point(px(500.), px(300.)), true),
            // Only brought the window to the front.
            (true, point(px(500.), px(300.)), false),
            // Outside the main view: the left pane.
            (false, point(px(100.), px(300.)), false),
        ];
        for (first_mouse, at, expected) in cases {
            assert_eq!(
                counts(first_mouse, at, main),
                expected,
                "{first_mouse} {at:?}"
            );
        }
    }
}
