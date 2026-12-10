//! What is known (PW-20): a page of each Project workspace in the main
//! pane, a place of NAV-12 opened from its page's "What is known"
//! (`known_view`). A card per kind, in their folders' order; each item with
//! its line, then what it is about, its date and its file, newest first, a
//! retired one marked so; each file Leon cannot read in its folder's card,
//! with why. A click opens the file whole in the item dialog
//! (`learned_edit`); "Retire" and "Delete" on its right.

use gpui::{AnyElement, Context, IntoElement, SharedString, div, prelude::*};
use leon_core::{Intent, Snapshot};
use leon_domain::{Item, ItemKind, ProjectId, Unreadable};

use crate::known_doing::Doing;
use crate::page_model::same_known;
use crate::theme;
use crate::widgets::{centered, empty, pane_header, text_action};
use crate::workspace::Workspace;
use crate::workspace_page::{card, item_row, row};

/// A file of what is known, as the page lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KnownRow {
    /// Its file, from the Project workspace's folder.
    pub file: String,
    /// Its line; its file, for one Leon cannot read.
    pub line: String,
    /// Its status when not kept, what it is about, its date and its file;
    /// why Leon cannot read it.
    pub meta: String,
    /// As listed: its item, or what Leon cannot read.
    pub listed: Result<Item, Unreadable>,
}

impl KnownRow {
    /// "Retire": an item still given, but a profile.
    pub(crate) fn can_retire(&self) -> bool {
        self.listed
            .as_ref()
            .is_ok_and(|i| i.kind != ItemKind::Profile && i.is_kept())
    }
}

/// One kind's card: its title and its files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KnownSection {
    pub title: &'static str,
    pub rows: Vec<KnownRow>,
}

/// The page of Project workspace `id`: its name and a section per kind;
/// `None` when it is none.
pub(crate) fn known_page(
    snapshot: &Snapshot,
    id: ProjectId,
) -> Option<(String, Vec<KnownSection>)> {
    let project = snapshot.projects.iter().find(|p| p.id == id)?;
    let w = snapshot.workspaces.get(&id)?;
    let sections = ItemKind::ALL.map(|kind| {
        let mut items: Vec<&Item> = w.items.iter().filter(|i| i.kind == kind).collect();
        // Newest first; undated last, in their folder's order.
        items.sort_by_key(|i| std::cmp::Reverse(i.day()));
        let folder = format!("{}/", kind.folder());
        let unreadable = w
            .unreadable
            .iter()
            .filter(|u| u.file.starts_with(&folder))
            .map(|u| KnownRow {
                file: u.file.clone(),
                line: u.file.clone(),
                meta: format!("Leon cannot read it: {}", u.why),
                listed: Err(u.clone()),
            });
        KnownSection {
            title: title(kind),
            rows: items
                .into_iter()
                .map(item_known)
                .chain(unreadable)
                .collect(),
        }
    });
    Some((w.name_or(&project.name).to_owned(), sections.into()))
}

/// `item` as a row: "retired · atlas · 2026-12-05 · lessons/….md".
fn item_known(item: &Item) -> KnownRow {
    let status = item.status.as_deref().filter(|_| !item.is_kept());
    let meta: Vec<&str> = [status, item.about.as_deref(), item.date.as_deref()]
        .into_iter()
        .flatten()
        .chain([item.file.as_str()])
        .collect();
    KnownRow {
        file: item.file.clone(),
        line: item.line.clone(),
        meta: meta.join(" · "),
        listed: Ok(item.clone()),
    }
}

/// A kind's card title.
fn title(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::Profile => "Profiles",
        ItemKind::Lesson => "Lessons",
        ItemKind::Decision => "Decisions",
        ItemKind::Feature => "Feature notes",
        ItemKind::Record => "Records",
    }
}

impl Workspace {
    /// Project workspace `id`'s What is known.
    pub(crate) fn render_known(&mut self, id: ProjectId, cx: &mut Context<Self>) -> AnyElement {
        let model = self
            .members
            .known
            .get(&self.snapshot, id, same_known, known_page);
        let Some((name, sections)) = model.as_ref() else {
            return empty("This project is no Project workspace.");
        };
        let cards: Vec<AnyElement> = sections
            .iter()
            .map(|s| {
                let rows = if s.rows.is_empty() {
                    let none = format!("No {} yet.", s.title.to_lowercase());
                    vec![row().child(empty(none)).into_any_element()]
                } else {
                    s.rows.iter().map(|r| self.known_row(id, r, cx)).collect()
                };
                card(s.title, None, rows)
            })
            .collect();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(pane_header(
                "What is known",
                Some(format!("{name} · Project workspace")),
            ))
            .child(
                div()
                    // Each Project workspace's page scrolls on its own.
                    .id(SharedString::from(format!("known-page-{}", id.0)))
                    .flex_1()
                    .overflow_y_scroll()
                    .child(centered(
                        880.,
                        div()
                            .px_6()
                            .py_5()
                            .flex()
                            .flex_col()
                            .gap_5()
                            .children(cards),
                    )),
            )
            .into_any_element()
    }

    /// A file's row: a click opens it whole; "Retire" and "Delete", their
    /// clicks their own.
    fn known_row(&self, id: ProjectId, r: &KnownRow, cx: &mut Context<Self>) -> AnyElement {
        let retire = r.can_retire().then(|| {
            let (doing, file) = (Doing::Retire(id, r.file.clone()), r.file.clone());
            self.doing_action(
                SharedString::from(format!("known-retire-{file}")),
                ("Retire", "Retiring…"),
                &doing.clone(),
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    if let Some(Ok(item)) = this.listed_known(id, &file) {
                        this.send_doing(doing.clone(), Intent::RetireKnown(id, item));
                    }
                    cx.notify();
                }),
            )
        });
        let actions = div()
            .flex()
            .items_center()
            .gap_1()
            .children(retire)
            .child(Self::delete_known(id, &r.file, cx));
        let color = if r.listed.is_ok() {
            theme::fg_muted()
        } else {
            theme::err()
        };
        let file = r.file.clone();
        Self::opens(
            item_row(r.line.clone(), (r.meta.clone(), color), actions),
            SharedString::from(format!("known-{}", r.file)),
            move |this, _, cx| this.ask_known(id, file.clone(), cx),
            cx,
        )
        .into_any_element()
    }

    /// File `file` as What is known listed it when last drawn: its item,
    /// or what Leon cannot read; the core changes it only while still so.
    fn listed_known(&self, id: ProjectId, file: &str) -> Option<Result<Item, Unreadable>> {
        let (_, sections) = self.members.known.last(id)?.as_ref()?;
        sections
            .iter()
            .flat_map(|s| &s.rows)
            .find(|r| r.file == file)
            .map(|r| r.listed.clone())
    }

    /// "Delete" on file `file`'s row: asked first, as deleting a flow.
    fn delete_known(id: ProjectId, file: &str, cx: &mut Context<Self>) -> impl IntoElement {
        let file = file.to_owned();
        text_action(
            SharedString::from(format!("known-delete-{file}")),
            "Delete",
            cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                let Some(listed) = this.listed_known(id, &file) else {
                    return;
                };
                this.confirm(
                    &format!("Delete \u{201c}{file}\u{201d}?"),
                    "Its file is removed from the Project workspace's folder, and agents are no \
                     longer given it.",
                    "Delete",
                    Intent::DeleteKnown(id, listed),
                    window,
                    cx,
                );
            }),
        )
    }

    /// Asks the core for file `file` of Project workspace `id`, whole: the
    /// dialog opens on its answer (`known_opened`).
    pub(crate) fn ask_known(&mut self, id: ProjectId, file: String, cx: &mut Context<Self>) {
        self.members.opening = Some((self.snapshot.known_text.0, id, file.clone()));
        self.core.send(Intent::OpenKnown(id, file));
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
