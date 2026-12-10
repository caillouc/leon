//! A Project workspace's baseline on its page (PW-7, PW-8): "Import" and
//! "Discover" ask for it, as "Tidy what is known" (PW-14) does for its own
//! flow; a card then says what will run, from the core
//! (`leon_core::announce`), and starts it only on "Start".

use gpui::{AnyElement, Context, IntoElement, div, prelude::*};
use leon_core::{Baseline, Intent};
use leon_domain::ProjectId;

use crate::theme::{self, rem};
use crate::widgets::{primary, text_action};
use crate::workspace::Workspace;
use crate::workspace_page::{card, row};

impl Workspace {
    /// "Import what exists" and "Discover the projects", each asking for
    /// its baseline in Project workspace `id`.
    pub(crate) fn baseline_actions(id: ProjectId, cx: &mut Context<Self>) -> AnyElement {
        let import = cx.listener(move |this, _, _, cx| this.ask_baseline(id, Baseline::Import, cx));
        let discover = cx.listener(move |this, _, _, cx| {
            this.ask_baseline(id, Baseline::Discover(None), cx);
        });
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(text_action("baseline-import", "Import what exists", import))
            .child(text_action(
                "baseline-discover",
                "Discover the projects",
                discover,
            ))
            .into_any_element()
    }

    /// Asks for `baseline` in Project workspace `id`: its card, first on
    /// the page, is scrolled into sight, wherever the action was (PW-8).
    pub(crate) fn ask_baseline(
        &mut self,
        id: ProjectId,
        baseline: Baseline,
        cx: &mut Context<Self>,
    ) {
        self.members.baseline = Some((id, baseline));
        if let Some(scroll) = self.members.scrolls.get(&id) {
            scroll.set_offset(gpui::Point::default());
        }
        cx.notify();
    }

    /// "Start": the baseline asked for in Project workspace `id` runs; its
    /// flow opens once the core has made it.
    pub(crate) fn start_baseline(&mut self, id: ProjectId, cx: &mut Context<Self>) {
        let Some((_, baseline)) = self.members.baseline.take_if(|(w, _)| *w == id) else {
            return;
        };
        self.core.send(Intent::Baseline(id, baseline));
        self.pending = Some(crate::drafts::Pending::Flow);
        cx.notify();
    }

    /// The baseline asked for in Project workspace `id`: what will run, how
    /// many agents on which CLI and model, with "Start" and "Cancel".
    pub(crate) fn baseline_card(
        &self,
        id: ProjectId,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (_, baseline) = self.members.baseline.as_ref().filter(|(w, _)| *w == id)?;
        let title = match baseline {
            Baseline::Import => "Import what exists".to_owned(),
            Baseline::Discover(None) => "Discover the projects".to_owned(),
            Baseline::Discover(Some(member)) => format!("Discover {member}"),
            Baseline::Tidy => "Tidy what is known".to_owned(),
        };
        let said = leon_core::announce(&self.snapshot, id, baseline);
        let start = said.is_some().then(|| {
            primary(
                "baseline-start",
                "Start",
                cx.listener(move |this, _, _, cx| this.start_baseline(id, cx)),
            )
        });
        let actions = div()
            .flex()
            .items_center()
            .gap_2()
            .child(text_action(
                "baseline-cancel",
                "Cancel",
                cx.listener(|this, _, _, cx| {
                    this.members.baseline = None;
                    cx.notify();
                }),
            ))
            .children(start);
        let text = said.unwrap_or_else(|| {
            "No member to discover is on this machine: choose its folder in Members' folders."
                .to_owned()
        });
        Some(card(
            title,
            Some(actions.into_any_element()),
            vec![
                row()
                    .text_size(rem(12.5))
                    .text_color(theme::fg_muted())
                    .child(text)
                    .into_any_element(),
            ],
        ))
    }
}
