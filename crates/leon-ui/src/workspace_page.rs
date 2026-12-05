//! A Project workspace's page (PW-15, PW-4), in the main pane, a place of
//! NAV-12 like To do: its first steps until every member has a profile,
//! then its members (`members_view`), each with its folder here or "not
//! on this machine", its profile's summary and age; the members' folders
//! drawer binds them (PW-3); Import and Discover start the baseline
//! (`baseline_view`, PW-7, PW-8).

use std::path::{Path, PathBuf};

use gpui::{AnyElement, Context, FontWeight, IntoElement, SharedString, div, prelude::*};
use leon_core::{Baseline, Intent, MemberChange, Snapshot};
use leon_domain::{Member, ProjectId};

use crate::icons::{Icon, icon};
use crate::picker::Look;
use crate::theme::{self, rem};
use crate::widgets::{centered, empty, pane_header, text_action};
use crate::workspace::Workspace;

/// What the page shows. Later steps add beside these: what is known, the
/// work in progress and the numbers.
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
    /// What the budgets of what agents are given left out (PW-11).
    pub left_out: Option<String>,
}

/// One of the first steps (PW-4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Step {
    pub title: &'static str,
    pub detail: String,
    pub done: bool,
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
                folder: snapshot
                    .bindings
                    .iter()
                    .find(|b| b.workspace == id && b.member == m.name)
                    .map(|b| b.folder.clone()),
                summary,
                age,
            }
        })
        .collect();
    let total = members.len();
    let written = members.iter().filter(|m| !m.summary.is_empty()).count();
    let steps = (total == 0 || written < total).then(|| {
        [
            Step {
                title: "The folder",
                detail: project.path.display().to_string(),
                done: true,
            },
            Step {
                title: "The members",
                detail: match total {
                    0 => "Add your projects, or folders inside them".to_owned(),
                    1 => "1 member".to_owned(),
                    n => format!("{n} members"),
                },
                done: total > 0,
            },
            Step {
                title: "The baseline",
                detail: format!(
                    "Import what exists, discover the projects, or write each member's \
                     profile by hand in projects/<name>.md: {written} of {total} written"
                ),
                done: false,
            },
        ]
    });
    let bound: Vec<&Path> = members.iter().filter_map(|m| m.folder.as_deref()).collect();
    let addable = snapshot
        .projects
        .iter()
        .filter(|p| p.id != id && !bound.contains(&p.path.as_path()))
        .map(|p| (p.name.clone(), p.path.clone()))
        .collect();
    let title = w.name_or(&project.name).to_owned();
    Some(Page {
        left_out: leon_core::left_out(&title, w, (&snapshot.bindings, id)),
        title,
        folder: project.path.clone(),
        steps,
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
    /// The baseline the user asked for, said before it starts (PW-8).
    pub baseline: Option<(ProjectId, Baseline)>,
}

impl Workspace {
    /// Project workspace `id`'s page.
    pub(crate) fn render_project_workspace(
        &mut self,
        id: ProjectId,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(page) = page(&self.snapshot, id) else {
            return empty("This project is no Project workspace.");
        };
        let s = if page.members.len() == 1 { "" } else { "s" };
        let subtitle = format!("Project workspace · {} member{s}", page.members.len());
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(pane_header(page.title.clone(), Some(subtitle)))
            .child(
                div()
                    .id("workspace-page")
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
                            .children(self.baseline_card(id, cx))
                            .children(
                                page.steps
                                    .as_ref()
                                    .map(|steps| steps_card(steps, Self::baseline_actions(id, cx))),
                            )
                            .child(self.members_card(id, &page, cx))
                            // What is known: here only what was left out.
                            .children(page.left_out.clone().map(|said| {
                                let said = row()
                                    .text_size(rem(12.5))
                                    .text_color(theme::fg_muted())
                                    .child(said);
                                card("What is known", None, vec![said.into_any_element()])
                            })),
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

/// The first steps: each done (green check) or to do (muted square), its
/// title and where it stands; the baseline's with `baseline`, its actions.
fn steps_card(steps: &[Step; 3], baseline: AnyElement) -> AnyElement {
    let mut baseline = Some(baseline);
    let rows = steps
        .iter()
        .enumerate()
        .map(|(i, step)| {
            let (glyph, color) = if step.done {
                (Icon::Passed, theme::ok())
            } else {
                (Icon::Pending, theme::fg_muted())
            };
            row()
                .flex()
                .items_start()
                .gap_3()
                .child(div().flex_none().pt(rem(2.)).child(icon(glyph, color, 16.)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(rem(3.))
                        .child(
                            div()
                                .text_size(rem(13.5))
                                .font_weight(FontWeight::MEDIUM)
                                .child(format!("{}. {}", i + 1, step.title)),
                        )
                        .child(
                            div()
                                .text_size(rem(12.5))
                                .text_color(theme::fg_muted())
                                // The folder is a path.
                                .when(i == 0, |d| d.font_family(theme::MONO))
                                .child(step.detail.clone()),
                        )
                        .children(if i == 2 { baseline.take() } else { None }),
                )
                .into_any_element()
        })
        .collect();
    card("First steps", None, rows)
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

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::Arc;

    use leon_core::Snapshot;
    use leon_domain::{Binding, Item, Member, Project, ProjectId, ProjectWorkspace, profile_file};

    use super::{MemberRow, page};

    /// A case: the members, those with a profile, each step done or not
    /// (`None`: no steps).
    type Case<'a> = (&'a [&'a str], &'a [&'a str], Option<[bool; 3]>);

    fn project(id: i64, name: &str, path: &str) -> Project {
        Project {
            id: ProjectId(id),
            name: name.into(),
            path: path.into(),
            collapsed: false,
        }
    }

    fn member(name: &str) -> Member {
        Member {
            name: name.into(),
            ..Member::default()
        }
    }

    /// League (1) lists `members`, `profiles` written; api (2) is bound
    /// as `atlas`; web (3) is not a member.
    fn snapshot(members: &[&str], profiles: &[&str]) -> Snapshot {
        let league = ProjectWorkspace {
            name: String::new(),
            members: members.iter().map(|m| member(m)).collect(),
            items: profiles
                .iter()
                .map(|p| {
                    let text = format!("---\nkind: profile\n---\nWhat {p} is.\n");
                    Item::parse(&profile_file(p), &text).unwrap()
                })
                .collect(),
            ..ProjectWorkspace::default()
        };
        Snapshot {
            projects: Arc::new(vec![
                project(1, "league", "/docs/league"),
                project(2, "api", "/src/api"),
                project(3, "web", "/src/web"),
            ]),
            workspaces: Arc::new(HashMap::from([(ProjectId(1), league)])),
            bindings: Arc::new(vec![Binding {
                workspace: ProjectId(1),
                member: "atlas".into(),
                folder: "/src/api".into(),
            }]),
            ..Snapshot::default()
        }
    }

    /// The three steps of a new Project workspace, then none once every
    /// member has a profile.
    #[test]
    fn the_first_steps_follow_the_members_and_their_profiles() {
        let cases: [Case; 4] = [
            (&[], &[], Some([true, false, false])),
            (&["atlas", "stats"], &[], Some([true, true, false])),
            (&["atlas", "stats"], &["atlas"], Some([true, true, false])),
            (&["atlas", "stats"], &["atlas", "stats"], None),
        ];
        for (members, profiles, done) in cases {
            let page = page(&snapshot(members, profiles), ProjectId(1)).unwrap();
            let shown = page.steps.as_ref().map(|s| s.clone().map(|step| step.done));
            assert_eq!(shown, done, "{members:?} {profiles:?}");
        }
        let page = page(&snapshot(&["atlas", "stats"], &["atlas"]), ProjectId(1)).unwrap();
        let steps = page.steps.unwrap();
        assert_eq!(
            steps[0].detail,
            PathBuf::from("/docs/league").display().to_string()
        );
        assert!(
            steps[2].detail.ends_with("1 of 2 written"),
            "{}",
            steps[2].detail
        );
    }

    /// Each member with its folder here, or none: not on this machine, and
    /// its profile's summary; the projects to add leave out this one and
    /// those bound already.
    #[test]
    fn members_show_their_folder_here() {
        let page = page(&snapshot(&["atlas", "stats"], &["atlas"]), ProjectId(1)).unwrap();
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

    #[test]
    fn an_ordinary_project_has_no_page() {
        assert_eq!(page(&snapshot(&[], &[]), ProjectId(2)), None);
    }

    /// Past the map's budget the page says what was left out (PW-11).
    #[test]
    fn the_page_says_what_the_budget_left_out() {
        let small = page(&snapshot(&["atlas", "stats"], &["atlas"]), ProjectId(1)).unwrap();
        assert_eq!(small.left_out, None);
        let names: Vec<String> = (0..71).map(|n| format!("m{n}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let crowd = page(&snapshot(&names, &[]), ProjectId(1)).unwrap();
        assert_eq!(
            crowd.left_out.as_deref(),
            Some(
                "Left out to stay within the budget: the map: each member's own line: \
                 they are given by group."
            )
        );
    }
}
