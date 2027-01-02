//! What a conversation's box on the flow diagram says (FLOW-4): a band in
//! its agent's colour (the agent, "You" when the user wrote to it, the
//! model), then its name with its status, then where it works.

use gpui::{Div, FontWeight, Rgba, SharedString, div, prelude::*, px};
use leon_domain::Attention;

use crate::icons::{Icon, icon};
use crate::theme;

/// The band's height, in diagram units.
pub(crate) const BAND: f32 = 27.;

/// A box's content, drawn at `scale`.
pub(crate) struct Card {
    /// Its agent: its agent file's name, else its CLI's.
    pub agent: String,
    pub color: Rgba,
    /// "Opus 5.5 · xhigh".
    pub model: String,
    /// The user wrote to it.
    pub talked: bool,
    pub name: SharedString,
    /// Its status pill.
    pub status: (String, Rgba),
    /// Its repository, and branch when known (CTX-2).
    pub place: (String, Option<String>),
}

impl Card {
    pub(crate) fn render(self, scale: f32) -> [Div; 2] {
        let s = scale;
        let cut = || {
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
        };
        let band = div()
            .flex_none()
            .h(px(BAND * s))
            // The box's top corners, its border aside: its overflow is
            // clipped square.
            .rounded_t(px((10. * s - 1.).max(0.)))
            .px(px(12. * s))
            .flex()
            .items_center()
            .gap(px(7. * s))
            .bg(Rgba {
                a: 0.13,
                ..self.color
            })
            .text_size(px(11. * s))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(self.color)
            .child(cut().child(self.agent))
            .when(self.talked, |d| d.child(you_pill(s)))
            .child(
                cut()
                    .flex_1()
                    .flex()
                    .justify_end()
                    .font_weight(FontWeight::NORMAL)
                    .text_color(theme::fg_muted())
                    .child(self.model),
            );
        let (repo, branch) = self.place;
        let place = div()
            .flex()
            .items_center()
            .gap(px(5. * s))
            .text_size(px(11.5 * s))
            .text_color(theme::fg_muted())
            .child(crate::icons::folder(false, theme::fg_muted(), 12.).size(px(12. * s)))
            .child(
                cut()
                    .flex_none()
                    .max_w(px(120. * s))
                    .text_color(theme::fg())
                    .child(repo),
            )
            .when_some(branch, |d, branch| {
                d.child(div().text_color(theme::fg_faint()).child("·"))
                    .child(icon(Icon::Branch, theme::fg_muted(), 12.).size(px(12. * s)))
                    .child(cut().font_family(theme::MONO).child(branch))
            });
        let (status, color) = self.status;
        // In the middle of the room under the band.
        let body = div()
            .flex_1()
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(7. * s))
            .px(px(12. * s))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8. * s))
                    .child(
                        cut()
                            .flex_1()
                            .text_size(px(12.5 * s))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.name),
                    )
                    // At most 60 % of the line, cut beyond: the name keeps room.
                    .child(
                        cut().flex_none().max_w(gpui::relative(0.6)).child(
                            crate::widgets::pill(status, color, s)
                                .max_w_full()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis(),
                        ),
                    ),
            )
            .child(place);
        [band, body]
    }
}

/// Leon perches on the top edge of the agent that needs the user.
/// Keep the entire greeting within the gap between boxes, even zoomed out.
pub(crate) fn asking(scale: f32) -> Div {
    let side = (22. * scale).min(20.);
    div()
        .debug_selector(|| "flow-question".to_owned())
        .absolute()
        .bottom(gpui::relative(1.))
        .left(px(16. * scale))
        .flex()
        .items_end()
        .gap(px(0.25 * side))
        .cursor_pointer()
        .child(crate::spinner::asking(px(side)))
        .child(
            div()
                .mb(px(0.5 * side))
                .text_size(px(side))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::warn())
                .child("?"),
        )
}

/// The status pill: what needs the user as the left pane says it (NAV-5),
/// else what it does.
pub(crate) fn status(attention: Attention, text: String) -> (String, Rgba) {
    match attention {
        Attention::NeedsYou => (text, theme::warn()),
        Attention::Review => ("To review".to_owned(), theme::ok()),
        Attention::Failed => ("Error".to_owned(), theme::err()),
        // Idle, or still at work (itself, or through the agents it waits
        // for).
        Attention::Nothing if text == "Done" => (text, theme::fg_muted()),
        Attention::Working | Attention::Nothing => (text, theme::accent()),
    }
}

/// "You", in the "You" box's green, in the band of a conversation the user
/// wrote to: it stands out from those only agents talk to (FLOW-4).
fn you_pill(scale: f32) -> Div {
    crate::widgets::pill("You", theme::ok(), scale)
}

#[cfg(test)]
mod tests {
    use leon_domain::Attention;

    use super::status;
    use crate::theme;

    #[test]
    fn the_pill_says_what_needs_the_user_else_what_it_does() {
        let cases = [
            (Attention::NeedsYou, "Needs you", "Needs you", theme::warn()),
            (Attention::Review, "Done", "To review", theme::ok()),
            (
                Attention::Failed,
                "Stopped with an error",
                "Error",
                theme::err(),
            ),
            (
                Attention::Working,
                "Working · 1 subagent running",
                "Working · 1 subagent running",
                theme::accent(),
            ),
            (Attention::Nothing, "Done", "Done", theme::fg_muted()),
            (
                Attention::Nothing,
                "Waiting for coder 1",
                "Waiting for coder 1",
                theme::accent(),
            ),
        ];
        for (attention, text, label, color) in cases {
            assert_eq!(
                status(attention, text.to_owned()),
                (label.to_owned(), color),
                "{text}"
            );
        }
    }
}
