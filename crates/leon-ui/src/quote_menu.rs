//! The menu over text selected with the mouse (CONV-22): "Comment" quotes it
//! at the end of the message being written, or in an issue's or pull
//! request's view in its comment box; "Copy" puts it on the clipboard.

use gpui::{
    Anchor, AnyElement, Context, DispatchPhase, IntoElement, MouseButton, MouseDownEvent,
    MouseUpEvent, Pixels, Point, ScrollEvent, Window, anchored, canvas, deferred, div, point,
    prelude::*, px,
};
use gpui_base::TextSelection;
use leon_domain::ConversationId;

use crate::icons::Icon;
use crate::theme;
use crate::workspace::{Workspace, text_of};

/// The open menu: where the mouse let go, and the text it was selecting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct QuoteMenu {
    at: Point<Pixels>,
    text: String,
}

/// What to add after `draft` so it ends with `quote` quoted in markdown,
/// then the caret on the next line for the comment.
fn quote_after(draft: &str, quote: &str) -> String {
    let quoted = quote
        .trim()
        .lines()
        .map(|line| format!("> {line}").trim_end().to_owned())
        .collect::<Vec<_>>()
        .join("\n");
    crate::message_end::after(draft, &format!("{quoted}\n"))
}

/// Whether a press outside the menu closes it: a right click leaves it
/// open, since the selection it acts on stays.
fn closes(press: &MouseDownEvent) -> bool {
    press.button != MouseButton::Right
}

impl Workspace {
    /// An empty element hearing every mouse-up in the window, even over a
    /// drawer that hides the window behind it: once the text selection has
    /// taken it, the menu opens on what is selected. A scroll closes it.
    pub(crate) fn watch_selection(cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity().downgrade();
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                let up = view.clone();
                window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble || e.button != MouseButton::Left {
                        return;
                    }
                    let (up, at) = (up.clone(), e.position);
                    window.defer(cx, move |window, cx| {
                        up.update(cx, |this, cx| this.offer_quote(at, window, cx))
                            .ok();
                    });
                });
                let scrolled = view.clone();
                window.on_mouse_event(move |_: &ScrollEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        scrolled.update(cx, Self::close_quote_menu).ok();
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }

    fn offer_quote(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let text = TextSelection::selected_text(window, cx);
        let menu = (!text.trim().is_empty()).then_some(QuoteMenu { at, text });
        if self.quote_menu != menu {
            self.quote_menu = menu;
            cx.notify();
        }
    }

    pub(crate) fn close_quote_menu(&mut self, cx: &mut Context<Self>) {
        if self.quote_menu.take().is_some() {
            cx.notify();
        }
    }

    /// Where "Comment" quotes: the comment box of the issue or pull request
    /// open in its view (GH-6), else the message box shown.
    fn quote_box(&self) -> Option<gpui::Entity<gpui_component::input::TextareaState>> {
        match self.snapshot.detail {
            Some(leon_core::Detail::Issue(_) | leon_core::Detail::PullRequest(_)) => {
                Some(self.gh.comment.clone())
            }
            Some(leon_core::Detail::Loading(_) | leon_core::Detail::Failed(..)) | None => {
                self.message_box_shown()
            }
        }
    }

    /// "Answer" (CONV-26) targets only the conversation that showed the
    /// item. A drawer opened since the click has its own comment box.
    pub(crate) fn quote_list_item(
        &mut self,
        conversation: ConversationId,
        item: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.drawer_open() && self.current_conversation() == Some(conversation) {
            self.quote_in_message(item, window, cx);
        }
    }

    /// "Comment" and "Answer" put the caret on the line after the quote.
    fn quote_in_message(&mut self, quote: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = self.quote_box() else {
            return;
        };
        let added = quote_after(&text_of(&input, cx), quote);
        input.update(cx, |input, cx| {
            crate::message_end::add_at_end(input, added, window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    /// The menu, drawn above everything under where the mouse let go.
    pub(crate) fn render_quote_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let QuoteMenu { at, text } = self.quote_menu.clone()?;
        let comment = self.quote_box().is_some().then(|| {
            let text = text.clone();
            crate::widgets::icon_button(
                "quote-comment",
                Icon::Chat,
                Some("Comment".into()),
                cx.listener(move |this, _, window, cx| {
                    this.close_quote_menu(cx);
                    TextSelection::clear(window, cx);
                    this.quote_in_message(&text, window, cx);
                }),
            )
        });
        let copy = crate::widgets::icon_button(
            "quote-copy",
            Icon::Copy,
            Some("Copy".into()),
            cx.listener(move |this, _, window, cx| {
                this.close_quote_menu(cx);
                TextSelection::clear(window, cx);
                crate::clipboard::copy(window, cx, text.clone());
            }),
        );
        let menu = div()
            .id("quote-menu")
            .flex()
            .items_center()
            .gap_1()
            .p_1()
            .rounded_lg()
            .border_1()
            .border_color(theme::border_strong())
            .bg(theme::overlay())
            .shadow_lg()
            .children(comment)
            .child(copy)
            // A pick does not also click what is under the menu.
            .occlude()
            .on_mouse_down_out(cx.listener(|this, press, _, cx| {
                if closes(press) {
                    this.close_quote_menu(cx);
                }
            }));
        Some(
            deferred(
                anchored()
                    .position(point(at.x, at.y + px(12.)))
                    .anchor(Anchor::TopCenter)
                    .snap_to_window_with_margin(px(8.))
                    .child(menu),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use gpui::{MouseButton, MouseDownEvent};

    use super::{closes, quote_after};

    #[test]
    fn only_a_press_other_than_a_right_click_closes_the_menu() {
        let cases = [
            (MouseButton::Left, true),
            (MouseButton::Middle, true),
            (MouseButton::Right, false),
        ];
        for (button, closed) in cases {
            let press = MouseDownEvent {
                button,
                ..MouseDownEvent::default()
            };
            assert_eq!(closes(&press), closed, "{button:?}");
        }
    }

    #[test]
    fn the_quote_goes_after_the_draft_then_a_line_break() {
        let cases = [
            ("", "a line", "> a line\n"),
            ("  ", " a line \n", "> a line\n"),
            ("Look:", "a", "\n\n> a\n"),
            ("Look:\n", "a", "\n> a\n"),
            ("Look:\n\n", "a", "> a\n"),
            ("", "one\n\ntwo", "> one\n>\n> two\n"),
            (
                "Thanks.",
                "3. Which database?\n\n   Prod runs Postgres.\n\n",
                "\n\n> 3. Which database?\n>\n>    Prod runs Postgres.\n",
            ),
        ];
        for (draft, quote, added) in cases {
            assert_eq!(quote_after(draft, quote), added, "{draft:?} + {quote:?}");
        }
    }
}
