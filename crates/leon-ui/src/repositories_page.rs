//! "Repositories" (HOST-2, HOST-3, HOST-4): a page like the To do page,
//! reached from "+ Add project", listing the repositories the user is a
//! member of on each host whose CLI is logged in, with a search by name;
//! above them, who each host's CLI is logged in as, and "Log in"
//! (`host_login`).
//! Each says whether it is here: one of Leon's projects, or a bound
//! member's folder of a Project workspace, whose `origin` is that
//! repository, never by its name. Those picked are added as projects,
//! each cloned first, into a folder the user picks, when it is not here;
//! a clone shows running, then the project, or why it failed. A member of
//! a Project workspace not on this machine whose repository is known offers
//! the same "Clone" (PW-3), its clone shown the same way. The folder last
//! cloned into is offered again (HOST-3).

use std::collections::BTreeSet;
use std::path::PathBuf;

use gpui::{
    AnyElement, Context, Entity, FontWeight, IntoElement, SharedString, Window, div, prelude::*,
};
use gpui_component::input::{Input, InputState};
use leon_core::Intent;

use crate::repositories_model::{Cache, Row, Stand, capped, member_clone, to_add, to_clone};

use crate::icons::{Icon, icon};
use crate::theme::{self, rem};
use crate::widgets::{button, centered, empty, pane_header, primary};
use crate::workspace::{Workspace, value_of};

/// What the page remembers while the window is open.
pub(crate) struct RepoState {
    /// Narrows the list by name.
    search: Entity<InputState>,
    /// The repositories picked, as Leon writes them.
    picked: BTreeSet<String>,
    /// How many times the picks changed: the rows' cache knows them by it.
    picks: u64,
    /// The repositories whose clone waits for its folder to be chosen.
    to_clone: Vec<String>,
    /// The rows, computed when what they are made of changes.
    cache: Cache,
}

impl RepoState {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        Self {
            search: cx.new(|cx| InputState::new(window, cx).placeholder("Find a repository")),
            picked: BTreeSet::new(),
            picks: 0,
            to_clone: Vec::new(),
            cache: Cache::default(),
        }
    }
}

/// "Cloning…" muted, or why a clone failed in `err`, 12.
fn stand_text(stand: &Stand) -> Option<gpui::Div> {
    let text = match stand {
        Stand::Here => div().text_color(theme::fg_muted()).child("Here"),
        Stand::InMember { .. } => div()
            .text_color(theme::fg_muted())
            .child("In a Project workspace member's folder"),
        Stand::Cloning => div().text_color(theme::fg_muted()).child("Cloning…"),
        Stand::Failed(why) => div()
            .text_color(theme::err())
            .child(format!("Could not clone it: {why}")),
        Stand::Away { .. } => return None,
    };
    Some(text.text_size(rem(12.)))
}

impl Workspace {
    /// The page.
    pub(crate) fn render_repositories(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let search = value_of(&self.repos.search, cx);
        let none = Vec::new();
        let repos = self.snapshot.repositories.as_deref().unwrap_or(&none);
        let listed = self.repos.cache.rows(
            &self.snapshot,
            &search,
            &self.repos.picked,
            self.repos.picks,
        );
        let (clones, adds) = (to_clone(&listed.all), to_add(&listed.all));
        let count = clones.len() + adds.1.len();
        let add = (count > 0).then(|| {
            let label = if clones.is_empty() {
                format!("Add {count}")
            } else {
                format!("Clone and add {count}")
            };
            primary(
                "repositories-add",
                label,
                cx.listener(|this, e: &gpui::ClickEvent, _, cx| this.add_picked(e.position(), cx)),
            )
        });
        let (shown, hidden) = capped(&listed.found);
        let sections: Vec<AnyElement> = shown
            .iter()
            .map(|(host, rows)| {
                let rows: Vec<AnyElement> =
                    rows.iter().map(|row| Self::repo_row(row, cx)).collect();
                self.group(
                    format!("repositories:{}", host.name()),
                    theme::fg_muted(),
                    div()
                        .text_size(rem(13.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(host.name())
                        .into_any_element(),
                    rows.len(),
                    rows,
                )
            })
            .collect();
        let state = match (&self.snapshot.repositories, sections.is_empty()) {
            (None, _) => Some(empty("Reading your repositories…")),
            (Some(_), true) if !search.trim().is_empty() => {
                Some(empty("No repository of yours has this name."))
            }
            (Some(_), true) if self.snapshot.repositories_error.is_none() => Some(empty(
                "No repository yet on the hosts above: log in to one to list yours.",
            )),
            _ => None,
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                pane_header(
                    "Repositories",
                    Some(format!(
                        "{} · Yours on {}, added as projects, cloned first when not here",
                        repos.len(),
                        crate::host_words::names(&crate::host_words::hosts(
                            repos.iter().map(|r| r.repo.as_str())
                        ))
                    )),
                )
                .children(add)
                .child(button(
                    "repositories-refresh",
                    "Refresh",
                    cx.listener(|this, _, _, _| this.core.send(Intent::RefreshRepositories)),
                )),
            )
            .child(
                div()
                    .id("repositories-page")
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
                            .child(self.host_lines(cx))
                            .child(Input::new(&self.repos.search))
                            .children(
                                self.snapshot
                                    .repositories_error
                                    .clone()
                                    .map(crate::widgets::problem),
                            )
                            .children(state)
                            .children(sections)
                            .when(hidden > 0, |d| {
                                d.child(empty(format!("{hidden} more: search to narrow the list.")))
                            }),
                    )),
            )
            .into_any_element()
    }

    /// "Clone and add N" (HOST-2): every pick in a member's folder is added
    /// from its checkout, the others are cloned into a folder asked for at
    /// `at`.
    fn add_picked(&mut self, at: gpui::Point<gpui::Pixels>, cx: &mut Context<Self>) {
        let search = value_of(&self.repos.search, cx);
        let listed = self.repos.cache.rows(
            &self.snapshot,
            &search,
            &self.repos.picked,
            self.repos.picks,
        );
        let (clones, adds) = (to_clone(&listed.all), to_add(&listed.all));
        self.add_folders(&adds);
        if !clones.is_empty() {
            self.ask_clone(clones, at, cx);
        }
    }

    /// Asks where to clone `repos`: a menu at `at` with the folder last
    /// cloned into and "Another folder…", or the folder picker when none
    /// was kept yet (HOST-3).
    pub(crate) fn ask_clone(
        &mut self,
        repos: Vec<String>,
        at: gpui::Point<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) {
        if self.snapshot.clone_parent.is_some() {
            self.repos.to_clone = repos;
            self.row_menu = Some((crate::row_menu::MenuFor::CloneInto, at));
            cx.notify();
        } else {
            Self::pick_clone_parent(repos, cx);
        }
    }

    /// The menu `ask_clone` opens.
    pub(crate) fn clone_into_items(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(last) = self.snapshot.clone_parent.clone() else {
            return Vec::new();
        };
        let repos = self.repos.to_clone.clone();
        vec![
            crate::row_menu::menu_item(
                "clone-into-last",
                format!("Into {}", last.display()),
                false,
                cx,
                move |this, _, _| this.clone_into(repos.clone(), last.clone()),
            ),
            crate::row_menu::menu_item(
                "clone-into-other",
                "Another folder…",
                false,
                cx,
                |this, _, cx| Self::pick_clone_parent(std::mem::take(&mut this.repos.to_clone), cx),
            ),
        ]
    }

    /// Asks for the folder to clone `repos` into with the system's picker.
    fn pick_clone_parent(repos: Vec<String>, cx: &mut Context<Self>) {
        Self::pick_folder(
            "Clone into",
            move |this, parent| this.clone_into(repos.clone(), parent),
            cx,
        );
    }

    /// Clones `repos` into `parent`, then adds them as projects; they are
    /// no longer picked.
    fn clone_into(&mut self, repos: Vec<String>, parent: PathBuf) {
        self.unpick(&repos);
        self.repos.to_clone.clear();
        self.core.send(Intent::AddRepositories { repos, parent });
    }

    /// Adds `folders`, the checkouts of picked repositories already in a
    /// member's folder (`repos`), as projects, with no clone (HOST-2).
    fn add_folders(&mut self, (repos, folders): &(Vec<String>, Vec<PathBuf>)) {
        self.unpick(repos);
        for folder in folders {
            self.core.send(Intent::AddProject(folder.clone()));
        }
    }

    /// Picks `repo`, or unpicks it.
    fn toggle_pick(&mut self, repo: &str) {
        if !self.repos.picked.remove(repo) {
            self.repos.picked.insert(repo.to_owned());
        }
        self.repos.picks += 1;
    }

    /// Unpicks `repos`.
    fn unpick(&mut self, repos: &[String]) {
        for repo in repos {
            self.repos.picked.remove(repo);
        }
        self.repos.picks += 1;
    }

    /// "Clone" on a member not on this machine whose repository is known
    /// (PW-3): its clone running, or why it failed, and "Clone" again.
    pub(crate) fn member_clone(
        &self,
        id: leon_domain::ProjectId,
        m: &crate::workspace_page::MemberRow,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (repo, stand) = member_clone(
            m.folder.is_some(),
            m.member.repository.as_deref(),
            &self.snapshot.cloning,
        )?;
        let action = (stand != Stand::Cloning).then(|| {
            crate::widgets::text_action(
                SharedString::from(format!("member-clone-{}-{}", id.0, m.member.name)),
                "Clone",
                cx.listener(move |this, e: &gpui::ClickEvent, _, cx| {
                    this.ask_clone(vec![repo.clone()], e.position(), cx);
                }),
            )
        });
        Some(
            div()
                .flex()
                .items_center()
                .gap_2()
                .children(stand_text(&stand))
                .children(action)
                .into_any_element(),
        )
    }

    /// A repository: its box while it can be picked, its path, what it
    /// holds; "Here", "Cloning…" or why its clone failed.
    fn repo_row(row: &Row, cx: &mut Context<Self>) -> AnyElement {
        let repo = row.repo.clone();
        let (glyph, color) = match row.stand {
            Stand::Away { picked: true } | Stand::InMember { picked: true, .. } => {
                (Some(Icon::Passed), theme::ok())
            }
            Stand::Away { picked: false }
            | Stand::InMember { picked: false, .. }
            | Stand::Failed(_) => (Some(Icon::Pending), theme::fg_muted()),
            Stand::Here | Stand::Cloning => (None, theme::fg_muted()),
        };
        let stand = stand_text(&row.stand);
        let pickable = matches!(
            row.stand,
            Stand::Away { .. } | Stand::InMember { .. } | Stand::Failed(_)
        );
        div()
            .id(SharedString::from(format!("repo-{repo}")))
            .px_3()
            .py(rem(8.))
            .rounded_lg()
            .flex()
            .items_start()
            .gap_3()
            .when(pickable, |d| {
                d.cursor_pointer()
                    .hover(|s| s.bg(theme::surface()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_pick(&repo);
                        cx.notify();
                    }))
            })
            .child(
                div()
                    .flex_none()
                    .pt(rem(2.))
                    .w(rem(14.))
                    .children(glyph.map(|g| icon(g, color, 14.))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(rem(3.))
                    .child(
                        div()
                            .font_family(theme::MONO)
                            .text_size(rem(13.))
                            .child(row.path.clone()),
                    )
                    .when(!row.description.is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(rem(12.))
                                .text_color(theme::fg_muted())
                                .child(row.description.clone()),
                        )
                    })
                    .children(stand),
            )
            .into_any_element()
    }
}

#[cfg(all(test, feature = "preview"))]
mod tests;
