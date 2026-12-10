//! A Project workspace's page (PW-15, PW-4), in the main pane, a place of
//! NAV-12 like To do, one card each with its own view-model: the first
//! steps until every member has a profile (`first_steps`); its members
//! (here, each drawn by `members_view`), with its folder here or "not on
//! this machine", its profile's summary and age, the members' folders
//! drawer binding them (PW-3), Import and Discover starting the baseline
//! (`baseline_view`, PW-7, PW-8); what is known (`known_view`, with what
//! its flows learned, `learned_info`, PW-14); its work in progress
//! (`work_view`); and the numbers month by month (`numbers_view`, USE-2).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui::{AnyElement, Context, FontWeight, IntoElement, SharedString, div, prelude::*};
use leon_core::{Baseline, Intent, MemberChange, Snapshot};
use leon_domain::{Member, ProjectId};

use crate::first_steps::{Step, steps, steps_card};
use crate::page_model::{Kept, KnownModel, PageModel, page_model, same_page};
use crate::picker::Look;
use crate::theme::{self, rem};
use crate::widgets::{centered, empty, pane_header, text_action};
use crate::workspace::Workspace;

/// What the page's head, first steps and members show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Page {
    /// Its name, else its project's.
    pub title: String,
    /// Its folder.
    pub folder: PathBuf,
    /// The first steps, until every member has a profile (PW-4).
    pub steps: Option<[Step; 3]>,
    /// Its members, in the shared file's order.
    pub members: Vec<MemberRow>,
    /// The user's projects that can join: neither this one nor one a
    /// member is bound to, `(name, folder)`.
    pub addable: Vec<(String, PathBuf)>,
}

/// A member as the page lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MemberRow {
    pub member: Member,
    /// Its folder here; `None`: not on this machine.
    pub folder: Option<PathBuf>,
    /// Its profile's summary, line by line; empty without a profile.
    pub summary: Vec<String>,
    /// Its profile's age, when git told it (PW-15).
    pub age: Option<String>,
}

/// The page of Project workspace `id`; `None` when it is none.
pub(crate) fn page(snapshot: &Snapshot, id: ProjectId) -> Option<Page> {
    let project = snapshot.projects.iter().find(|p| p.id == id)?;
    let w = snapshot.workspaces.get(&id)?;
    let members: Vec<MemberRow> = w
        .members
        .iter()
        .map(|m| {
            let (summary, age) =
                crate::members_view::profile_parts(w, &snapshot.profile_ages, id, &m.name);
            MemberRow {
                member: m.clone(),
                folder: leon_domain::folder_of((&snapshot.bindings, id), &m.name)
                    .map(Path::to_path_buf),
                summary,
                age,
            }
        })
        .collect();
    let bound: Vec<&Path> = members.iter().filter_map(|m| m.folder.as_deref()).collect();
    let addable = snapshot
        .projects
        .iter()
        .filter(|p| p.id != id && !bound.contains(&p.path.as_path()))
        .map(|p| (p.name.clone(), p.path.clone()))
        .collect();
    Some(Page {
        title: w.name_or(&project.name).to_owned(),
        folder: project.path.clone(),
        steps: steps(&project.path, &members),
        members,
        addable,
    })
}

/// What the page remembers between renders.
#[derive(Default)]
pub(crate) struct PageState {
    /// The folder of a Project workspace being created: its page opens
    /// once it shows up (PW-4).
    pub creating: Option<PathBuf>,
    /// The Project workspace whose members' folders drawer is open (PW-3).
    pub folders_of: Option<ProjectId>,
    /// A member's part being edited in place.
    pub editing: Option<crate::members_view::Editing>,
    /// The file of what is known asked to be opened (PW-20): the core's
    /// answers up to then, its Project workspace and its file.
    pub opening: Option<(u64, ProjectId, String)>,
    /// The baseline the user asked for, said before it starts (PW-8).
    pub baseline: Option<(ProjectId, Baseline)>,
    /// Each Project workspace page's scroll: a baseline asked for scrolls
    /// its card, first on the page, into sight (PW-8).
    pub scrolls: HashMap<ProjectId, gpui::ScrollHandle>,
    /// Retires and undos sent, until the core answers (PW-14, PW-20).
    pub sent: Option<crate::known_doing::Sent>,
    /// The page's view-model, kept between renders (`page_model`).
    pub page: Kept<Option<PageModel>>,
    /// What is known's, kept the same way.
    pub known: Kept<Option<KnownModel>>,
}

impl Workspace {
    /// Project workspace `id`'s page.
    pub(crate) fn render_project_workspace(
        &mut self,
        id: ProjectId,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let model = self
            .members
            .page
            .get(&self.snapshot, id, same_page, page_model);
        let Some(m) = model.as_ref() else {
            return empty("This project is no Project workspace.");
        };
        let page = &m.page;
        let scroll = self.members.scrolls.entry(id).or_default().clone();
        let s = if page.members.len() == 1 { "" } else { "s" };
        let subtitle = format!("Project workspace · {} member{s}", page.members.len());
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(pane_header(page.title.clone(), Some(subtitle)))
            .child(
                div()
                    // Each Project workspace's page scrolls on its own.
                    .id(SharedString::from(format!("workspace-page-{}", id.0)))
                    .flex_1()
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    .child(centered(
                        880.,
                        div()
                            .px_6()
                            .py_5()
                            .flex()
                            .flex_col()
                            .gap_5()
                            .children(self.baseline_card(id, cx))
                            .children(
                                page.steps
                                    .as_ref()
                                    .map(|steps| steps_card(steps, Self::baseline_actions(id, cx))),
                            )
                            .child(self.members_card(id, page, cx))
                            .children(
                                m.known
                                    .as_ref()
                                    .map(|known| self.known_card(id, known, &m.learned, cx)),
                            )
                            .child(self.work_card(&m.work, cx))
                            .child(crate::numbers_view::numbers_card(&m.numbers)),
                    )),
            )
            .into_any_element()
    }

    /// The members, with how to add one and the members' folders drawer.
    fn members_card(&self, id: ProjectId, page: &Page, cx: &mut Context<Self>) -> AnyElement {
        let choices = page
            .addable
            .iter()
            .map(|(name, path)| (path.to_string_lossy().into_owned(), name.clone()))
            .collect::<Vec<_>>();
        let add_project = (!choices.is_empty()).then(|| {
            self.picker_look(
                Look::Inline,
                "workspace-add-project",
                "Add a project",
                choices,
                cx,
                move |this, path, _, _| {
                    this.core
                        .send(Intent::Member(id, MemberChange::Add(path.into())));
                },
            )
        });
        // On the first steps' baseline row while they show.
        let baseline = page.steps.is_none().then(|| Self::baseline_actions(id, cx));
        let actions = div()
            .flex()
            .items_center()
            .gap_1()
            .children(baseline)
            .children(add_project)
            .child(text_action(
                "workspace-add-folder",
                "+ Add folder",
                cx.listener(move |_, _, _, cx| {
                    Self::pick_folder(
                        "Add member",
                        move |this, path| {
                            this.core.send(Intent::Member(id, MemberChange::Add(path)));
                        },
                        cx,
                    );
                }),
            ))
            .child(text_action(
                "workspace-folders",
                "Members' folders",
                cx.listener(move |this, _, _, cx| {
                    this.members.folders_of = Some(id);
                    cx.notify();
                }),
            ));
        let rows: Vec<AnyElement> = if page.members.is_empty() {
            vec![row().child(empty("No member yet.")).into_any_element()]
        } else {
            page.members
                .iter()
                .map(|m| self.member_row(id, m, cx))
                .collect()
        };
        card("Members", Some(actions.into_any_element()), rows)
    }
}

/// A card, as the To do page's groups: its title (14 semibold) with
/// `actions` on its right, then its rows.
pub(crate) fn card(
    title: impl Into<SharedString>,
    actions: Option<AnyElement>,
    rows: Vec<AnyElement>,
) -> AnyElement {
    div()
        .rounded_xl()
        .border_1()
        .border_color(theme::border())
        .bg(theme::panel())
        .overflow_hidden()
        .child(
            div()
                .px(rem(14.))
                .py(rem(11.))
                .flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .flex_1()
                        .text_size(rem(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title.into()),
                )
                .children(actions),
        )
        .children(rows)
        .into_any_element()
}

/// A row of a card, under a line, set in like its head.
pub(crate) fn row() -> gpui::Div {
    div()
        .px(rem(14.))
        .pt(rem(11.))
        .pb(rem(12.))
        .border_t_1()
        .border_color(theme::border())
}

/// A row of a card saying one thing, 12.5 muted.
pub(crate) fn note_row(text: impl Into<SharedString>) -> AnyElement {
    note(text).into_any_element()
}

/// The same, to make clickable.
pub(crate) fn note(text: impl Into<SharedString>) -> gpui::Div {
    row()
        .text_size(rem(12.5))
        .text_color(theme::fg_muted())
        .child(text.into())
}

/// A row of a card for one item: its line (13.5) over what is said of it
/// (12.5, `meta`'s colour), `actions` on its right (what was learned, what
/// is known).
pub(crate) fn item_row(
    line: impl Into<SharedString>,
    (meta, color): (impl Into<SharedString>, gpui::Rgba),
    actions: impl IntoElement,
) -> gpui::Div {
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
                .child(div().text_size(rem(13.5)).child(line.into()))
                .child(
                    div()
                        .text_size(rem(12.5))
                        .text_color(color)
                        .child(meta.into()),
                ),
        )
        .child(actions)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use leon_domain::ProjectId;

    use super::{MemberRow, page};
    use crate::test_data::{league, member};

    /// Each member with its folder here, or none: not on this machine, and
    /// its profile's summary; the projects to add leave out this one and
    /// those bound already.
    #[test]
    fn members_show_their_folder_here() {
        let page = page(&league(&["atlas", "stats"], &["atlas"]), ProjectId(1)).unwrap();
        assert_eq!(page.title, "league");
        assert_eq!(
            page.members,
            [
                MemberRow {
                    member: member("atlas"),
                    folder: Some("/src/api".into()),
                    summary: vec!["What atlas is.".into()],
                    age: None,
                },
                MemberRow {
                    member: member("stats"),
                    folder: None,
                    summary: Vec::new(),
                    age: None,
                },
            ]
        );
        assert_eq!(
            page.addable,
            [("web".to_owned(), PathBuf::from("/src/web"))]
        );
    }

    /// An ordinary project has no page, nor any of its cards.
    #[test]
    fn an_ordinary_project_has_no_page() {
        let snapshot = league(&[], &[]);
        assert_eq!(page(&snapshot, ProjectId(2)), None);
        assert_eq!(crate::known_view::known(&snapshot, ProjectId(2)), None);
    }
}
