//! Right-click menus: a flow's in the left pane (NAV-3, NAV-4, NAV-8:
//! rename in place, pin, mark as unread, archive, delete), a project's
//! (its Project workspace's page and members' folders, PW-15, PW-3; copy
//! its flows' stats, USE-2; remove it from Leon), and a conversation's on
//! its Flow box (NAV-4: mark it as unread); and "+ Add project"'s (a
//! folder, a new Project workspace, PW-4, or one of the user's
//! repositories, HOST-2). Deleting and removing ask first.

use gpui::{
    AnyElement, Context, IntoElement, PromptButton, PromptLevel, Stateful, Window, anchored,
    deferred, div, prelude::*,
};
use gpui_component::input::{InputEvent, InputState};
use leon_core::Intent;
use leon_domain::{ConversationId, FlowId, ProjectId};

use crate::theme;
use crate::workspace::{Workspace, value_of};

/// What a right-click menu is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MenuFor {
    Flow(FlowId),
    Project(ProjectId),
    Conversation(ConversationId),
    /// "+ Add project" in the left pane's Projects header.
    AddProject,
    /// Where to clone the repositories asked for (HOST-3): the folder last
    /// cloned into, or another.
    CloneInto,
}

impl Workspace {
    /// The open right-click menu, drawn above everything at the click.
    pub(crate) fn render_row_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (target, at) = self.row_menu?;
        let items = match target {
            MenuFor::Flow(id) => self.flow_items(id, cx)?,
            MenuFor::Project(id) => self.project_items(id, cx),
            MenuFor::Conversation(id) => vec![menu_item(
                "unread-conversation",
                "Mark as unread",
                false,
                cx,
                move |this, _, _| this.core.send(Intent::MarkConversationUnread(id)),
            )],
            MenuFor::CloneInto => self.clone_into_items(cx),
            MenuFor::AddProject => vec![
                menu_item("add-folder", "Add a folder…", false, cx, |_, _, cx| {
                    Self::add_project(cx);
                }),
                menu_item(
                    "create-workspace",
                    "Create a Project workspace…",
                    false,
                    cx,
                    |_, _, cx| Self::create_project_workspace(cx),
                ),
                menu_item(
                    "from-repositories",
                    "From my repositories…",
                    false,
                    cx,
                    |this, window, cx| {
                        this.open_screen(crate::workspace::Screen::Repositories, window, cx);
                    },
                ),
            ],
        };
        let menu = div()
            .id("row-menu")
            .min_w(crate::theme::rem(180.))
            .p_1()
            .rounded_lg()
            .border_1()
            .border_color(theme::border_strong())
            .bg(theme::overlay())
            .shadow_lg()
            .children(items)
            // A pick does not also click the row under the menu.
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.row_menu = None;
                cx.notify();
            }));
        Some(
            deferred(
                anchored()
                    .position(at)
                    .snap_to_window_with_margin(gpui::px(8.))
                    .child(menu),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }

    /// A project's menu: a Project workspace's page and members' folders
    /// first (PW-15, PW-3), then its stats, then removing it.
    fn project_items(&self, id: ProjectId, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut items = Vec::new();
        if self.snapshot.workspaces.contains_key(&id) {
            items.push(menu_item(
                "open-workspace",
                "Open Project workspace",
                false,
                cx,
                move |this, window, cx| {
                    this.open_screen(crate::workspace::Screen::ProjectWorkspace(id), window, cx);
                },
            ));
            items.push(menu_item(
                "member-folders",
                "Members' folders…",
                false,
                cx,
                move |this, _, _| this.members.folders_of = Some(id),
            ));
            items.push(separator());
        }
        items.push(menu_item(
            "copy-stats",
            "Copy stats",
            false,
            cx,
            move |this, _, _| {
                this.core.send(Intent::CopyStats(id));
            },
        ));
        items.push(separator());
        items.push(menu_item(
            "remove-project",
            "Remove project…",
            true,
            cx,
            move |this, window, cx| this.confirm_remove_project(id, window, cx),
        ));
        items
    }

    fn flow_items(&self, id: FlowId, cx: &mut Context<Self>) -> Option<Vec<AnyElement>> {
        let c = &self.snapshot.flow(id)?.flow;
        let (pinned, archived, unread) = (c.pinned, c.archived.is_some(), c.unread);
        let mut items = vec![
            menu_item("rename", "Rename", false, cx, move |this, window, cx| {
                this.start_rename(id, window, cx);
            }),
            menu_item(
                "pin",
                if pinned { "Unpin" } else { "Pin to top" },
                false,
                cx,
                move |this, _, _| this.core.send(Intent::Pin(id, !pinned)),
            ),
        ];
        if !unread {
            items.push(menu_item(
                "unread",
                "Mark as unread",
                false,
                cx,
                move |this, _, _| this.core.send(Intent::MarkUnread(id)),
            ));
        }
        let archive = if archived {
            "Unarchive".into()
        } else {
            format!(
                "Archive (deleted after {} days)",
                leon_domain::ARCHIVE_KEPT_DAYS
            )
        };
        items.push(menu_item(
            "archive",
            archive,
            false,
            cx,
            move |this, _, _| this.core.send(Intent::Archive(id, !archived)),
        ));
        items.push(separator());
        items.push(menu_item(
            "delete",
            "Delete…",
            true,
            cx,
            move |this, window, cx| {
                this.confirm_delete(id, window, cx);
            },
        ));
        Some(items)
    }

    /// Turns the row's title into an input, its text selected: typing
    /// replaces it; Enter or a click elsewhere saves.
    pub(crate) fn start_rename(&mut self, id: FlowId, window: &mut Window, cx: &mut Context<Self>) {
        let title = self
            .snapshot
            .flow(id)
            .map_or_default(|c| c.flow.title.clone());
        let input = cx.new(|cx| {
            let mut state = InputState::new(window, cx);
            state.set_value(title, window, cx);
            state
        });
        let subscription = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.finish_rename(cx);
            }
        });
        input.update(cx, |state, cx| {
            state.focus(window, cx);
            state.select_all(window, cx);
        });
        self.rename = Some((id, input, subscription));
        cx.notify();
    }

    pub(crate) fn finish_rename(&mut self, cx: &mut Context<Self>) {
        if let Some((id, input, _)) = self.rename.take() {
            let title = value_of(&input, cx);
            if !title.trim().is_empty() {
                self.core.send(Intent::Rename(id, title.trim().to_owned()));
            }
        }
        cx.notify();
    }

    fn confirm_delete(&mut self, id: FlowId, window: &mut Window, cx: &mut Context<Self>) {
        let title = self
            .snapshot
            .flow(id)
            .map_or_default(|c| c.flow.title.clone());
        self.confirm(
            &format!("Delete \u{201c}{title}\u{201d}?"),
            "Its conversations, to-dos and Claude Code sessions are deleted, and its running \
             agents stop. Files, worktrees, branches and Codex and Copilot CLI sessions stay.",
            "Delete",
            Intent::Delete(id),
            window,
            cx,
        );
    }

    fn confirm_remove_project(
        &mut self,
        id: ProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self.snapshot.projects.iter().find(|p| p.id == id) else {
            return;
        };
        let count = self
            .snapshot
            .flows
            .iter()
            .filter(|c| c.flow.project == id)
            .count();
        let flows = match count {
            0 => String::new(),
            1 => "Its flow is deleted from Leon. ".to_owned(),
            n => format!("Its {n} flows are deleted from Leon. "),
        };
        self.confirm(
            &format!("Remove \u{201c}{}\u{201d} from Leon?", project.name),
            &format!(
                "{flows}The folder {} and the CLIs' own sessions stay.",
                project.path.display()
            ),
            "Remove",
            Intent::RemoveProject(id),
            window,
            cx,
        );
    }

    /// Asks with the system's own dialog, then sends `intent` on `yes`.
    /// Cancel comes first: it is the button Enter and Esc pick on Windows
    /// (`TaskDialog`'s first button), and Esc's on macOS (`NSAlert`), so the
    /// keyboard never confirms a destructive `yes`.
    pub(crate) fn confirm(
        &self,
        question: &str,
        detail: &str,
        yes: &str,
        intent: Intent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let answer = window.prompt(
            PromptLevel::Warning,
            question,
            Some(detail),
            &[PromptButton::cancel("Cancel"), PromptButton::new(yes)],
            cx,
        );
        let core = self.core.clone();
        cx.spawn(async move |_, _| {
            if answer.await == Ok(1) {
                core.send(intent);
            }
        })
        .detach();
    }
}

/// A hairline between a menu's entries and its dangerous one.
fn separator() -> AnyElement {
    div()
        .my_1()
        .h(crate::theme::rem(1.))
        .bg(theme::border())
        .into_any_element()
}

/// One entry of a right-click menu: closes the menu, then runs `on_pick`.
pub(crate) fn menu_item(
    key: &'static str,
    text: impl Into<gpui::SharedString>,
    danger: bool,
    cx: &mut Context<Workspace>,
    on_pick: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
) -> AnyElement {
    let item: Stateful<gpui::Div> = div()
        .id(key)
        .px_3()
        .py(crate::theme::rem(5.))
        .rounded_md()
        .text_size(crate::theme::rem(12.5))
        .when(danger, |d| d.text_color(theme::err()))
        .cursor_pointer()
        .hover(|s| s.bg(theme::surface_2()))
        .child(text.into());
    item.on_click(cx.listener(move |this, _, window, cx| {
        this.row_menu = None;
        on_pick(this, window, cx);
        cx.notify();
    }))
    .into_any_element()
}

#[cfg(all(test, feature = "preview"))]
mod preview_tests {
    use gpui::TestAppContext;
    use leon_core::Intent;
    use leon_domain::FlowId;

    use crate::workspace_tests::{one_flow, workspace};

    #[gpui::test]
    fn renaming_a_flow_trims_the_title_and_drops_blank_edits(cx: &mut TestAppContext) {
        let (view, mut core, cx) = workspace(cx, one_flow());
        cx.update(|window, cx| {
            view.update(cx, |w, cx| {
                w.start_rename(FlowId(1), window, cx);
                let input = &w.rename.as_ref().unwrap().1;
                input.update(cx, |state, cx| {
                    state.set_value("  Release flow  ", window, cx);
                });
                w.finish_rename(cx);
                assert_eq!(
                    core.intents.try_recv().unwrap().1,
                    Intent::Rename(FlowId(1), "Release flow".into())
                );
                assert!(w.rename.is_none());

                w.start_rename(FlowId(1), window, cx);
                let input = &w.rename.as_ref().unwrap().1;
                input.update(cx, |state, cx| state.set_value("   ", window, cx));
                w.finish_rename(cx);
                assert!(core.intents.try_recv().is_err());
                assert!(w.rename.is_none());
            });
        });
    }
}
