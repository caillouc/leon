//! The item dialog: a "Learned" item opened in full (PW-14), or a file of
//! what a Project workspace knows opened whole, header included (PW-20).
//! Over the window, its text in a box to edit, "Cancel" and "Save" (⌘↵ /
//! Ctrl+↵). Esc and Cancel give up; a click outside closes it only while
//! the text is as it opened, so no edit is lost to a stray click. Saved,
//! it closes; not saved, it says why and keeps the text.

use gpui::{
    AnyElement, Context, Div, ElementId, Entity, FontWeight, IntoElement, SharedString, Stateful,
    Subscription, Window, div, prelude::*,
};
use gpui_component::input::{InputEvent, TextareaState};
use leon_core::Intent;
use leon_domain::{NotedId, ProjectId};

use crate::learned_info::LearnedRow;
use crate::theme::{self, rem};
use crate::widgets::{button, primary, with_key};
use crate::workspace::{Workspace, text_of};

/// The dialog's width at most: a text's, not a diff's.
const WIDTH: f32 = 640.;

/// What the dialog edits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Editing {
    /// What a flow noted: its line and detail, or the words of the line
    /// it added (PW-14).
    Noted(NotedId),
    /// A file of what a Project workspace knows, whole (PW-20).
    Known(ProjectId, String),
}

/// The item being read and edited.
pub(crate) struct LearnedEdit {
    pub what: Editing,
    /// Its title ("Learned · lesson"), and where it is kept.
    pub title: String,
    pub place: String,
    /// Its whole text as it opened.
    pub original: String,
    /// A line Leon added to a file (a fact, a lesson about a skill): one
    /// line, Enter saves it.
    pub one_line: bool,
    pub input: Entity<TextareaState>,
    /// The sequence of the core's saves when Save was sent, until it
    /// answers.
    pub saving: Option<u64>,
    /// Why it was not saved; for a file Leon cannot read, why from the
    /// start.
    pub error: Option<String>,
    _subscription: Subscription,
}

impl Workspace {
    /// `row` made to open what it shows on a click: pointer, `surface` on
    /// hover.
    pub(crate) fn opens(
        row: Div,
        id: impl Into<ElementId>,
        open: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        row.id(id)
            .cursor_pointer()
            .hover(|s| s.bg(theme::surface()))
            .on_click(cx.listener(move |this, _, window, cx| open(this, window, cx)))
    }

    /// `row` made to open its item.
    pub(crate) fn opens_learned(
        row: Div,
        item: &LearnedRow,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let item = item.clone();
        let id = SharedString::from(format!("learned-{}", item.id.0));
        Self::opens(
            row,
            id,
            move |this, window, cx| this.open_learned(&item, window, cx),
            cx,
        )
    }

    /// Opens `item` in full, its text in the box, which takes the keys.
    pub(crate) fn open_learned(
        &mut self,
        item: &LearnedRow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(noted) = self.snapshot.noted.iter().find(|n| n.id == item.id) else {
            return;
        };
        let (original, one_line) = (noted.body(), noted.written.is_some());
        let title = format!("Learned · {}", item.kind);
        let place = format!("{} · {}", item.file, item.flow);
        self.open_dialog(
            Editing::Noted(item.id),
            (title, place),
            (original, one_line),
            window,
            cx,
        );
    }

    /// Opens `file` of Project workspace `workspace`, read whole as `text`
    /// (PW-20); one Leon cannot read says why from the start.
    pub(crate) fn open_known(
        &mut self,
        (workspace, file): (ProjectId, &str),
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let why = self
            .snapshot
            .workspaces
            .get(&workspace)
            .and_then(|w| w.file(file)?.err())
            .map(|u| format!("Leon cannot read it: {}", u.why));
        self.open_dialog(
            Editing::Known(workspace, file.to_owned()),
            ("What is known".to_owned(), file.to_owned()),
            (text, false),
            window,
            cx,
        );
        if let Some(e) = self.learned_edit.as_mut() {
            e.error = why;
        }
    }

    /// The core's answer to opening a file of what is known: the dialog
    /// opens on it when it is the file asked for; an earlier ask's answer,
    /// read or not, waits for this one's.
    pub(crate) fn known_opened(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((sent, workspace, file)) = &self.members.opening else {
            return;
        };
        let (seq, opened) = &self.snapshot.known_text;
        let Some(o) = opened
            .clone()
            .filter(|o| seq > sent && o.workspace == *workspace && o.file == *file)
        else {
            return;
        };
        self.members.opening = None;
        // Not read: a flash says why.
        if let Some(text) = o.text.clone() {
            self.open_known((o.workspace, &o.file), text, window, cx);
        }
    }

    /// The dialog on `original`, its title and place above.
    fn open_dialog(
        &mut self,
        what: Editing,
        (title, place): (String, String),
        (original, one_line): (String, bool),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| {
            let state = TextareaState::new(window, cx);
            // One line: Enter saves, as the to-dos' boxes; else Enter is
            // a line break and Cmd/Ctrl+Enter saves.
            let mut state = if one_line {
                state.auto_grow(1, 18).submit_on_enter(true)
            } else {
                state.auto_grow(6, 18)
            };
            state.set_value(original.clone(), window, cx);
            state
        });
        let subscription = cx.subscribe_in(&input, window, move |this, _, event, _, cx| {
            if let InputEvent::PressEnter { secondary, shift } = event
                && (*secondary || (one_line && !*shift))
            {
                this.save_learned(cx);
            }
        });
        gpui::Focusable::focus_handle(&input, cx).focus(window, cx);
        // A file asked for before does not take this dialog's place.
        self.members.opening = None;
        self.learned_edit = Some(LearnedEdit {
            what,
            title,
            place,
            original,
            one_line,
            input,
            saving: None,
            error: None,
            _subscription: subscription,
        });
        cx.notify();
    }

    /// Sends the text to be saved, once; the core says why it is not, an
    /// empty one included.
    pub(crate) fn save_learned(&mut self, cx: &mut Context<Self>) {
        let sent = self.snapshot.item_saved.0;
        let Some(e) = self.learned_edit.as_mut().filter(|e| e.saving.is_none()) else {
            return;
        };
        let text = text_of(&e.input, cx);
        self.core.send(match &e.what {
            Editing::Noted(id) => Intent::EditNoted(*id, text),
            Editing::Known(workspace, file) => Intent::SaveKnown {
                workspace: *workspace,
                file: file.clone(),
                opened: e.original.clone(),
                text,
            },
        });
        e.saving = Some(sent);
        e.error = None;
        cx.notify();
    }

    /// The core's answer to Save: saved, the dialog closes; not, it says
    /// why.
    pub(crate) fn learned_saved(&mut self) {
        let (seq, error) = &self.snapshot.item_saved;
        let Some(e) = self
            .learned_edit
            .as_mut()
            .filter(|e| e.saving.is_some_and(|sent| *seq > sent))
        else {
            return;
        };
        match error {
            None => self.learned_edit = None,
            Some(error) => {
                e.saving = None;
                e.error = Some(error.clone());
            }
        }
    }

    /// The dialog, while an item is open.
    pub(crate) fn render_learned_edit(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let e = self.learned_edit.as_ref()?;
        let header = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_size(rem(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(e.title.clone()),
            )
            .child(
                div()
                    .text_size(rem(12.))
                    .text_color(theme::fg_muted())
                    .child(e.place.clone()),
            );
        let end = Self::learned_buttons(e.saving.is_some(), e.one_line, cx);
        let body = div()
            .px_4()
            .py_3()
            .flex()
            .flex_col()
            .gap_2()
            .child(crate::composer::message_box(
                div(),
                &e.input,
                None,
                std::iter::empty(),
                end,
            ))
            .children(e.error.clone().map(|error| {
                div()
                    .text_size(rem(12.))
                    .text_color(theme::err())
                    .child(error)
            }));
        Some(crate::drawer::dialog(
            "learned-edit-drawer",
            WIDTH,
            header,
            body,
            cx.listener(|this, _, _, cx| this.close_learned(cx)),
            cx.listener(|this, _, _, cx| this.clicked_outside(cx)),
        ))
    }

    /// "Cancel" and "Save ⌘↵" ("Save ↵" for one line; "Saving…" at 60 %
    /// while `saving`).
    fn learned_buttons(saving: bool, one_line: bool, cx: &mut Context<Self>) -> AnyElement {
        let os = cx.platform_info().os;
        // The text box sends Cmd+Enter / Ctrl+Enter as a secondary Enter.
        let key = if one_line {
            "enter"
        } else if os == gpui::OperatingSystem::Mac {
            "cmd-enter"
        } else {
            "ctrl-enter"
        };
        let save = with_key(
            primary(
                "learned-save",
                if saving { "Saving…" } else { "Save" },
                cx.listener(|this, _, _, cx| this.save_learned(cx)),
            )
            .when(saving, |b| b.opacity(0.6)),
            crate::keys::label(key, os),
        );
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(button(
                "learned-cancel",
                "Cancel",
                cx.listener(|this, _, _, cx| this.close_learned(cx)),
            ))
            .child(save)
            .into_any_element()
    }

    /// A click outside the dialog closes it only while its text is as it
    /// opened: an edit is never lost to a stray click (nor while saved).
    fn clicked_outside(&mut self, cx: &mut Context<Self>) {
        if self
            .learned_edit
            .as_ref()
            .is_some_and(|e| text_of(&e.input, cx) == e.original)
        {
            self.close_learned(cx);
        }
    }

    /// Closes the dialog, its text given up; not while it is being saved,
    /// which the core's answer ends.
    pub(crate) fn close_learned(&mut self, cx: &mut Context<Self>) {
        if self
            .learned_edit
            .as_ref()
            .is_some_and(|e| e.saving.is_none())
        {
            self.learned_edit = None;
            cx.notify();
        }
    }
}

#[cfg(test)]
#[cfg(feature = "preview")]
mod tests;
