//! A click stays a click: while the button is down, the pointer moving less
//! than a few pixels from where it was pressed is not passed on. A hand
//! moves a pixel on most clicks; the answers' text took that for the start
//! of a selection, and its links then needed a second click.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    DispatchPhase, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    Point, canvas, prelude::*,
};

/// How far the pointer moves, in pixels, before a press becomes a drag.
const SLOP: f32 = 4.;

/// Where the left button went down, while it is down and not yet a drag.
pub(crate) type Press = Rc<Cell<Option<Point<Pixels>>>>;

/// Whether the pointer at `now`, pressed at `press`, is still a click.
pub(crate) fn within(press: Point<Pixels>, now: Point<Pixels>) -> bool {
    let (dx, dy) = (f32::from(now.x - press.x), f32::from(now.y - press.y));
    dx * dx + dy * dy < SLOP * SLOP
}

/// An empty element whose listeners, first to hear the mouse, hold back the
/// small moves of a click; drags past the slop go through.
pub(crate) fn guard(press: &Press) -> impl IntoElement {
    let press = Rc::clone(press);
    canvas(
        |_, _, _| (),
        move |_, (), window, _| {
            let down = Rc::clone(&press);
            window.on_mouse_event(move |e: &MouseDownEvent, phase, _, _| {
                if phase == DispatchPhase::Capture && e.button == MouseButton::Left {
                    down.set(Some(e.position));
                }
            });
            let up = Rc::clone(&press);
            window.on_mouse_event(move |_: &MouseUpEvent, phase, _, _| {
                if phase == DispatchPhase::Capture {
                    up.set(None);
                }
            });
            let moved = Rc::clone(&press);
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                if phase != DispatchPhase::Capture || e.pressed_button != Some(MouseButton::Left) {
                    return;
                }
                match moved.get() {
                    Some(at) if within(at, e.position) => cx.stop_propagation(),
                    Some(_) => moved.set(None),
                    None => {}
                }
            });
        },
    )
    .absolute()
    .size_0()
}

#[cfg(test)]
mod tests {
    use gpui::{point, px};

    use super::within;

    #[test]
    fn a_few_pixels_are_still_a_click() {
        let at = point(px(100.), px(50.));
        let cases = [
            (point(px(100.), px(50.)), true),
            (point(px(101.), px(51.)), true),
            (point(px(103.), px(50.)), true),
            (point(px(104.), px(50.)), false),
            (point(px(97.), px(47.)), false),
        ];
        for (now, click) in cases {
            assert_eq!(within(at, now), click, "{now:?}");
        }
    }

    /// The bug: a real click moves a pixel while the button is down, and a
    /// link in an answer did not open. Needs GPUI's test platform.
    #[cfg(feature = "preview")]
    #[gpui::test]
    fn a_link_opens_with_one_click_that_moves_a_pixel(cx: &mut gpui::TestAppContext) {
        use gpui::{
            ListAlignment, ListState, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
            MouseUpEvent, Render, div, list, prelude::*,
        };

        struct View {
            state: ListState,
            press: super::Press,
        }

        impl Render for View {
            fn render(
                &mut self,
                _: &mut gpui::Window,
                _: &mut gpui::Context<Self>,
            ) -> impl IntoElement {
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .child(super::guard(&self.press))
                    .child(
                        list(self.state.clone(), |ix, _, _| {
                            crate::markdown::markdown(
                                ("answer", ix),
                                "see [the link](https://example.test/a) here",
                            )
                        })
                        .flex_1(),
                    )
            }
        }

        cx.update(gpui_component::init);
        // In gpui-component's Root, as Leon's window is: it holds the
        // window's text selection.
        let (_root, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|_| View {
                state: ListState::new(1, ListAlignment::Top, px(400.)),
                press: super::Press::default(),
            });
            gpui_component::Root::new(view, window, cx)
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        // On the link's text, near the top left.
        let (x, y) = (42., 8.);
        cx.simulate_event(MouseDownEvent {
            position: point(px(x), px(y)),
            modifiers: Modifiers::default(),
            button: MouseButton::Left,
            click_count: 1,
            first_mouse: false,
        });
        cx.simulate_event(MouseMoveEvent {
            position: point(px(x + 1.), px(y)),
            modifiers: Modifiers::default(),
            pressed_button: Some(MouseButton::Left),
        });
        cx.simulate_event(MouseUpEvent {
            position: point(px(x + 1.), px(y)),
            modifiers: Modifiers::default(),
            button: MouseButton::Left,
            click_count: 1,
        });
        assert_eq!(cx.opened_url().as_deref(), Some("https://example.test/a"));
    }
}
