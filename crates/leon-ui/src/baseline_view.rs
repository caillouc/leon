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
        let import = cx.listener(move |this, _, _, cx| {
            this.members.baseline = Some((id, Baseline::Import));
            cx.notify();
        });
        let discover = cx.listener(move |this, _, _, cx| {
            this.members.baseline = Some((id, Baseline::Discover(None)));
            cx.notify();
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
            let baseline = baseline.clone();
            primary(
                "baseline-start",
                "Start",
                cx.listener(move |this, _, _, cx| {
                    this.members.baseline = None;
                    this.core.send(Intent::Baseline(id, baseline.clone()));
                    this.pending_open = true;
                    cx.notify();
                }),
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
