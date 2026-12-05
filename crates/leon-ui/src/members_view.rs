//! A Project workspace's members on its page (PW-4, PW-15): each member's
//! row, its parts edited in place, and the members' folders drawer (PW-3).

use std::path::Path;

use gpui::{
    AnyElement, ClickEvent, Context, Entity, FontWeight, IntoElement, SharedString, Subscription,
    Window, div, prelude::*,
};
use gpui_component::input::{Input, InputEvent, InputState};
use leon_core::{Intent, MemberChange};
use leon_domain::{Member, ProjectId};

use crate::theme::{self, rem};
use crate::widgets::{empty, text_action};
use crate::workspace::{Workspace, value_of};
use crate::workspace_page::{MemberRow, page, row};

impl Workspace {
    /// A member: its name, role and group, each edited in place on a
    /// click; its folder here; "Remove".
    pub(crate) fn member_row(
        &self,
        id: ProjectId,
        m: &MemberRow,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = m.member.name.clone();
        let part = |part, size: f32, color, placeholder: &'static str, cx: &mut Context<Self>| {
            self.member_part(id, &m.member, part, (size, color, placeholder), cx)
        };
        row()
            .flex()
            .items_start()
            .gap_3()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(rem(3.))
                    .child(part(Part::Name, 13.5, theme::fg(), "", cx))
                    .child(
                        div()
                            .flex()
                            .gap_3()
                            .child(part(Part::Role, 12., theme::fg_muted(), "Role", cx))
                            .child(part(Part::Group, 12., theme::fg_muted(), "Group", cx)),
                    ),
            )
            .child(folder_text(m.folder.as_deref()))
            .child(text_action(
                SharedString::from(format!("member-remove-{name}")),
                "Remove",
                cx.listener(move |this, _, _, _| {
                    this.core
                        .send(Intent::Member(id, MemberChange::Remove(name.clone())));
                }),
            ))
            .into_any_element()
    }

    /// One part of member `m`, or its box while it is edited; a click
    /// edits it. An empty one shows `placeholder`, faint.
    fn member_part(
        &self,
        id: ProjectId,
        m: &Member,
        part: Part,
        (size, color, placeholder): (f32, gpui::Rgba, &'static str),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if let Some(e) = self
            .members
            .editing
            .as_ref()
            .filter(|e| e.workspace == id && e.member == m.name && e.part == part)
        {
            return div()
                .min_w(rem(120.))
                .child(crate::widgets::in_place(
                    Input::new(&e.input).appearance(false),
                ))
                .into_any_element();
        }
        let (text, color) = match part.of(m) {
            Some(text) => (text.to_owned(), color),
            None => (placeholder.to_owned(), theme::fg_faint()),
        };
        let member = m.clone();
        div()
            .id(SharedString::from(format!("member-{part:?}-{}", m.name)))
            .min_w_0()
            .cursor_text()
            .text_size(rem(size))
            .text_color(color)
            .when(part == Part::Name, |d| d.font_weight(FontWeight::SEMIBOLD))
            .child(text)
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.edit_member_part(id, &member, part, window, cx);
            }))
            .into_any_element()
    }

    /// Edits one part of member `m` in a box holding its text.
    fn edit_member_part(
        &mut self,
        id: ProjectId,
        m: &Member,
        part: Part,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = part.of(m).unwrap_or_default().to_owned();
        let input = cx.new(|cx| {
            let mut state = InputState::new(window, cx);
            state.set_value(text, window, cx);
            state
        });
        let subscription = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.save_member_edit(cx);
            }
        });
        gpui::Focusable::focus_handle(&input, cx).focus(window, cx);
        self.members.editing = Some(Editing {
            workspace: id,
            member: m.name.clone(),
            part,
            input,
            _subscription: subscription,
        });
        cx.notify();
    }

    /// Saves the part being edited, the member's other parts as they were.
    fn save_member_edit(&mut self, cx: &mut Context<Self>) {
        let Some(e) = self.members.editing.take() else {
            return;
        };
        let text = value_of(&e.input, cx);
        let Some(mut member) = self
            .snapshot
            .workspaces
            .get(&e.workspace)
            .and_then(|w| w.members.iter().find(|m| m.name == e.member))
            .cloned()
        else {
            return;
        };
        match e.part {
            Part::Name => member.name = text,
            Part::Role => member.role = Some(text),
            Part::Group => member.group = Some(text),
        }
        let name = e.member;
        self.core.send(Intent::Member(
            e.workspace,
            MemberChange::Edit { name, member },
        ));
        cx.notify();
    }

    /// The members' folders drawer (PW-3): each member with its folder
    /// here or "not on this machine", and the folder picker to set it.
    pub(crate) fn render_member_folders(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let id = self.members.folders_of?;
        let page = page(&self.snapshot, id)?;
        let header = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_size(rem(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("Members' folders · {}", page.title)),
            )
            .child(
                div()
                    .text_size(rem(12.))
                    .text_color(theme::fg_muted())
                    .child("Where each member is on this machine"),
            );
        let rows: Vec<AnyElement> = page
            .members
            .iter()
            .map(|m| {
                let name = m.member.name.clone();
                row()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(rem(13.5))
                            .font_weight(FontWeight::MEDIUM)
                            .child(name.clone()),
                    )
                    .child(folder_text(m.folder.as_deref()))
                    .child(text_action(
                        SharedString::from(format!("member-folder-{name}")),
                        "Choose folder…",
                        cx.listener(move |_, _, _, cx| {
                            let member = name.clone();
                            Self::pick_folder(
                                "Choose folder",
                                move |this, path| {
                                    let bind = MemberChange::Bind(member.clone(), path);
                                    this.core.send(Intent::Member(id, bind));
                                },
                                cx,
                            );
                        }),
                    ))
                    .into_any_element()
            })
            .collect();
        let body = div()
            .id("member-folders")
            .flex_1()
            .overflow_y_scroll()
            .px_4()
            .py_3()
            .when(rows.is_empty(), |d| d.child(empty("No member yet.")))
            .children(rows);
        Some(crate::drawer::drawer(
            "member-folders-drawer",
            header,
            body,
            None,
            cx.listener(|this, _, _, cx| {
                this.members.folders_of = None;
                cx.notify();
            }),
        ))
    }
}
/// A member's part being edited: Enter or leaving the box saves it, Esc
/// gives up.
pub(crate) struct Editing {
    workspace: ProjectId,
    member: String,
    part: Part,
    input: Entity<InputState>,
    _subscription: Subscription,
}

/// A part of a member the user edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    Name,
    Role,
    Group,
}

impl Part {
    fn of(self, m: &Member) -> Option<&str> {
        match self {
            Self::Name => Some(&m.name),
            Self::Role => m.role.as_deref(),
            Self::Group => m.group.as_deref(),
        }
    }
}

/// A member's folder here, mono and muted, or "not on this machine".
fn folder_text(folder: Option<&Path>) -> AnyElement {
    let text = div()
        .flex_none()
        .max_w(rem(360.))
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis();
    match folder {
        Some(folder) => text
            .font_family(theme::MONO)
            .text_size(rem(11.5))
            .text_color(theme::fg_muted())
            .child(folder.display().to_string()),
        None => text
            .text_size(rem(12.))
            .text_color(theme::fg_faint())
            .child("not on this machine"),
    }
    .into_any_element()
}
