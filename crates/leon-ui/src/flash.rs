//! The flash message: an action's result ("#12 is a draft again"), shown
//! once for a few seconds at the window's top right, under the header; the
//! look of every such note. Text the core made for the clipboard ("Copy
//! stats", USE-2) comes with a flash saying so, and is copied once.

use std::time::Duration;

use gpui::{AnyElement, ClipboardItem, Context, Div, IntoElement, div, prelude::*};

use crate::theme;
use crate::widgets::HEADER_HEIGHT;
use crate::workspace::Workspace;

/// How long a message stays.
const SHOWN: Duration = Duration::from_secs(4);

/// The flash message on screen, and the latest one already shown.
#[derive(Debug, Default)]
pub(crate) struct Flash {
    /// Id of the latest message shown: it, and older ones, never show again.
    seen: u64,
    text: Option<String>,
    /// Id of the latest text put on the clipboard, the same way.
    copied: u64,
}

/// The core's latest message or text, if it has not been taken yet.
fn unseen<T: Clone>(latest: Option<&(u64, T)>, seen: u64) -> Option<(u64, T)> {
    latest.filter(|(id, _)| *id > seen).cloned()
}

impl Workspace {
    /// Shows the core's latest flash message for a few seconds, once, and
    /// puts the text it made for the clipboard there, once.
    pub(crate) fn show_flash(&mut self, cx: &mut Context<Self>) {
        if let Some((id, text)) = unseen(self.snapshot.copy.as_ref(), self.flash.copied) {
            self.flash.copied = id;
            cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
        }
        let Some((id, text)) = unseen(self.snapshot.flash.as_ref(), self.flash.seen) else {
            return;
        };
        self.flash.seen = id;
        self.flash.text = Some(text);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SHOWN).await;
            this.update(cx, |this, cx| {
                if this.flash.seen == id {
                    this.flash.text = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn render_flash(&self) -> Option<AnyElement> {
        let text = self.flash.text.clone()?;
        Some(
            toast()
                .top(crate::theme::rem(HEADER_HEIGHT + 12.))
                .right_4()
                .child(text)
                .into_any_element(),
        )
    }
}

/// A note over the window, for a few seconds (the flash message, a to-do's
/// undo): placed by the caller.
pub(crate) fn toast() -> Div {
    div()
        .absolute()
        .max_w(crate::theme::rem(360.))
        .px_3()
        .py_2()
        .rounded_lg()
        .border_1()
        .border_color(theme::border_strong())
        .bg(theme::surface())
        .shadow_lg()
        .text_size(crate::theme::rem(12.5))
}

#[cfg(test)]
mod tests {
    use super::unseen;

    #[cfg(feature = "preview")]
    #[gpui::test]
    fn a_new_flash_gets_its_full_time_even_as_the_previous_one_expires(
        cx: &mut gpui::TestAppContext,
    ) {
        use crate::workspace_tests::{one_flow, workspace};

        let mut snapshot = one_flow();
        let (view, core, cx) = workspace(cx, snapshot.clone());
        for (id, text) in [(1, "Saved"), (2, "Published")] {
            snapshot.flash = Some((id, text.into()));
            core.publish.send(snapshot.clone().into()).unwrap();
            cx.run_until_parked();
            cx.executor().advance_clock(super::SHOWN / 2);
            cx.run_until_parked();
            assert_eq!(
                view.read_with(cx, |w, _| w.flash.text.clone()).as_deref(),
                Some(text)
            );
        }
        cx.executor().advance_clock(super::SHOWN / 2);
        cx.run_until_parked();
        assert!(view.read_with(cx, |w, _| w.flash.text.is_none()));
        core.publish.send(snapshot.into()).unwrap();
        cx.run_until_parked();
        assert!(view.read_with(cx, |w, _| w.flash.text.is_none()));
    }

    #[test]
    fn a_message_shows_once() {
        let latest = (3, "#12 is a draft again".to_owned());
        let cases = [
            (None, 0, None),
            (Some(&latest), 0, Some(3)),
            (Some(&latest), 2, Some(3)),
            // Shown and gone: later snapshots carry it still, it stays gone.
            (Some(&latest), 3, None),
            (Some(&latest), 4, None),
        ];
        for (latest, seen, shown) in cases {
            assert_eq!(unseen(latest, seen).map(|(id, _)| id), shown, "seen {seen}");
        }
    }
}
