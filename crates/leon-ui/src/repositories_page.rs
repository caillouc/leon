//! "Repositories" (HOST-2, HOST-3, HOST-4): a page like the To do page,
//! reached from "+ Add project", listing the repositories the user is a
//! member of on each host whose CLI is logged in, with a search by name.
//! Each says whether it is here: one of Leon's projects, or a bound
//! member's folder of a Project workspace, whose `origin` is that
//! repository, never by its name. Those picked are added as projects,
//! each cloned first, into a folder the user picks, when it is not here;
//! a clone shows running, then the project, or why it failed. A member of
//! a Project workspace not on this machine whose repository is known offers
//! the same "Clone" (PW-3), its clone shown the same way. The folder last
//! cloned into is offered again (HOST-3).

use std::collections::{BTreeSet, HashMap};

use gpui::{
    AnyElement, Context, Entity, FontWeight, IntoElement, SharedString, Window, div, prelude::*,
};
use gpui_component::input::{Input, InputState};
use leon_core::{Cloning, Intent};
use leon_domain::{Host, Repository, address_of, repo_of_address, repo_path};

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
    /// The repositories whose clone waits for its folder to be chosen.
    to_clone: Vec<String>,
}

impl RepoState {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        Self {
            search: cx.new(|cx| InputState::new(window, cx).placeholder("Find a repository")),
            picked: BTreeSet::new(),
            to_clone: Vec::new(),
        }
    }
}

/// Where a repository stands, for its row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Stand<'a> {
    /// One of Leon's projects has it as `origin`.
    Here,
    /// Being cloned.
    Cloning,
    /// Its clone failed, with why.
    Failed(&'a str),
    /// Not here: it can be picked.
    Away {
        /// Picked to be added.
        picked: bool,
    },
}

/// One repository's row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row<'a> {
    /// As Leon writes it.
    pub repo: &'a str,
    /// As its host shows it: `owner/name`, `group/sub/name`.
    pub path: &'a str,
    /// What it holds.
    pub description: &'a str,
    pub stand: Stand<'a>,
}

/// The rows of each host with some, GitHub first, each host's by path;
/// only those whose path holds `search` (any case). Here: a project's
/// `origin` is it (`project_repos`, read from `origin`), or a bound
/// member's (`members`: their repositories' addresses), HOST-4.
pub(crate) fn rows<'a>(
    repos: &'a [Repository],
    (project_repos, members): (&[&str], &[&str]),
    search: &str,
    picked: &BTreeSet<String>,
    cloning: &'a HashMap<String, Cloning>,
) -> Vec<(Host, Vec<Row<'a>>)> {
    let search = search.trim().to_lowercase();
    let mut groups: Vec<(Host, Vec<Row<'a>>)> = Vec::new();
    for repo in repos {
        let path = repo_path(&repo.repo);
        if !path.to_lowercase().contains(&search) {
            continue;
        }
        let address = address_of(&repo.repo);
        let here = project_repos
            .iter()
            .any(|p| p.eq_ignore_ascii_case(&repo.repo))
            || members.iter().any(|m| m.eq_ignore_ascii_case(&address));
        let stand = match cloning.get(&repo.repo) {
            _ if here => Stand::Here,
            Some(Cloning::Running) => Stand::Cloning,
            // Picked again: tried again.
            Some(Cloning::Failed(why)) if !picked.contains(&repo.repo) => Stand::Failed(why),
            Some(Cloning::Failed(_)) | None => Stand::Away {
                picked: picked.contains(&repo.repo),
            },
        };
        let row = Row {
            repo: &repo.repo,
            path,
            description: &repo.description,
            stand,
        };
        match groups.iter_mut().find(|(h, _)| *h == repo.host()) {
            Some((_, rows)) => rows.push(row),
            None => groups.push((repo.host(), vec![row])),
        }
    }
    groups.sort_by_key(|(host, _)| *host);
    for (_, rows) in &mut groups {
        rows.sort_by_key(|r| r.path.to_lowercase());
    }
    groups
}

/// A member's clone (PW-3): `None` when it is on this machine
/// (`here`) or its repository is not known; else its repository as Leon
/// writes it and where its clone stands, as on the Repositories page.
pub(crate) fn member_clone<'a>(
    here: bool,
    address: Option<&str>,
    cloning: &'a HashMap<String, Cloning>,
) -> Option<(String, Stand<'a>)> {
    if here {
        return None;
    }
    let repo = repo_of_address(address?);
    let stand = match cloning.get(&repo) {
        Some(Cloning::Running) => Stand::Cloning,
        Some(Cloning::Failed(why)) => Stand::Failed(why),
        None => Stand::Away { picked: false },
    };
    Some((repo, stand))
}

/// "Cloning…" muted, or why a clone failed in `err`, 12.
fn stand_text(stand: &Stand<'_>) -> Option<gpui::Div> {
    let text = match stand {
        Stand::Here => div().text_color(theme::fg_muted()).child("Here"),
        Stand::Cloning => div().text_color(theme::fg_muted()).child("Cloning…"),
        Stand::Failed(why) => div()
            .text_color(theme::err())
            .child(format!("Could not clone it: {why}")),
        Stand::Away { .. } => return None,
    };
    Some(text.text_size(rem(12.)))
}

/// The picked repositories that need a clone: not here, not cloning.
pub(crate) fn to_clone<'a>(groups: &[(Host, Vec<Row<'a>>)]) -> Vec<&'a str> {
    groups
        .iter()
        .flat_map(|(_, rows)| rows)
        .filter(|r| r.stand == Stand::Away { picked: true })
        .map(|r| r.repo)
        .collect()
}

impl Workspace {
    /// The page.
    pub(crate) fn render_repositories(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let search = value_of(&self.repos.search, cx);
        let none = Vec::new();
        let repos = self.snapshot.repositories.as_deref().unwrap_or(&none);
        let projects: Vec<&str> = self
            .snapshot
            .project_repos
            .values()
            .map(String::as_str)
            .collect();
        let members = self.bound_members();
        let members: Vec<&str> = members.iter().map(String::as_str).collect();
        let groups = rows(
            repos,
            (&projects, &members),
            &search,
            &self.repos.picked,
            &self.snapshot.cloning,
        );
        let picked = to_clone(&groups);
        let count = picked.len();
        let add = (count > 0).then(|| {
            let picked: Vec<String> = picked.iter().map(|r| (*r).to_owned()).collect();
            primary(
                "repositories-add",
                format!("Clone and add {count}"),
                cx.listener(move |this, e: &gpui::ClickEvent, _, cx| {
                    this.ask_clone(picked.clone(), e.position(), cx);
                }),
            )
        });
        let sections: Vec<AnyElement> = groups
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
                "No repository: is the GitHub or GitLab CLI logged in? Doctor says.",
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
                            .child(Input::new(&self.repos.search))
                            .children(
                                self.snapshot
                                    .repositories_error
                                    .clone()
                                    .map(crate::widgets::problem),
                            )
                            .children(state)
                            .children(sections),
                    )),
            )
            .into_any_element()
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
    fn clone_into(&mut self, repos: Vec<String>, parent: std::path::PathBuf) {
        for repo in &repos {
            self.repos.picked.remove(repo);
        }
        self.repos.to_clone.clear();
        self.core.send(Intent::AddRepositories {
            repos,
            parent: Some(parent),
        });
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

    /// The repositories' addresses of the members bound to a folder here.
    fn bound_members(&self) -> Vec<String> {
        let s = &self.snapshot;
        s.bindings
            .iter()
            .filter_map(|b| {
                let workspace = s.workspaces.get(&b.workspace)?;
                let member = workspace.members.iter().find(|m| m.name == b.member)?;
                member.repository.clone()
            })
            .collect()
    }

    /// A repository: its box while it can be picked, its path, what it
    /// holds; "Here", "Cloning…" or why its clone failed.
    fn repo_row(row: &Row<'_>, cx: &mut Context<Self>) -> AnyElement {
        let repo = row.repo.to_owned();
        let (glyph, color) = match row.stand {
            Stand::Away { picked: true } => (Some(Icon::Passed), theme::ok()),
            Stand::Away { picked: false } | Stand::Failed(_) => {
                (Some(Icon::Pending), theme::fg_muted())
            }
            Stand::Here | Stand::Cloning => (None, theme::fg_muted()),
        };
        let stand = stand_text(&row.stand);
        let pickable = matches!(row.stand, Stand::Away { .. } | Stand::Failed(_));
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
                        if !this.repos.picked.remove(&repo) {
                            this.repos.picked.insert(repo.clone());
                        }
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
                            .child(row.path.to_owned()),
                    )
                    .when(!row.description.is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(rem(12.))
                                .text_color(theme::fg_muted())
                                .child(row.description.to_owned()),
                        )
                    })
                    .children(stand),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, HashMap};

    use leon_core::Cloning;
    use leon_domain::{Host, Repository, named_gitlab, repo_of_remote};

    use super::{Row, Stand, member_clone, rows, to_clone};

    fn repo(repo: &str) -> Repository {
        Repository {
            repo: repo.into(),
            url: String::new(),
            description: String::new(),
        }
    }

    fn listed() -> Vec<Repository> {
        [
            "acme/web",
            "acme/api",
            "gitlab.com/team/infra",
            "gitlab.com/team/api",
        ]
        .map(repo)
        .to_vec()
    }

    fn stands<'a>(groups: &'a [(Host, Vec<Row<'a>>)]) -> Vec<(Host, &'a str, Stand<'a>)> {
        groups
            .iter()
            .flat_map(|(host, rows)| rows.iter().map(|r| (*host, r.path, r.stand.clone())))
            .collect()
    }

    /// Here by `origin`, whichever way it is reached: a project cloned over
    /// ssh is the repository listed with its https page (HOST-4).
    #[test]
    fn a_repository_is_here_by_origin() {
        let origins = [
            "git@gitlab.com:team/api.git",
            "https://github.com/Acme/Web.git",
        ];
        let projects: Vec<String> = origins
            .iter()
            .filter_map(|o| repo_of_remote(o, named_gitlab))
            .collect();
        let projects: Vec<&str> = projects.iter().map(String::as_str).collect();
        let repos = listed();
        let cloning = HashMap::new();
        let groups = rows(&repos, (&projects, &[]), "", &BTreeSet::new(), &cloning);
        let away = Stand::Away { picked: false };
        assert_eq!(
            stands(&groups),
            [
                (Host::GitHub, "acme/api", away.clone()),
                (Host::GitHub, "acme/web", Stand::Here),
                (Host::GitLab, "team/api", Stand::Here),
                (Host::GitLab, "team/infra", away),
            ]
        );
    }

    #[test]
    fn a_search_narrows_by_name() {
        let repos = listed();
        let cloning = HashMap::new();
        let groups = rows(&repos, (&[], &[]), " API ", &BTreeSet::new(), &cloning);
        let paths: Vec<&str> = stands(&groups).into_iter().map(|(_, p, _)| p).collect();
        assert_eq!(paths, ["acme/api", "team/api"]);
        assert_eq!(
            rows(&repos, (&[], &[]), "nothing", &BTreeSet::new(), &cloning),
            []
        );
    }

    /// Several picked are cloned together; one here, cloning, or whose
    /// clone failed is not picked again until picked anew.
    #[test]
    fn several_picked_and_their_clones() {
        let repos = listed();
        let picked: BTreeSet<String> = ["acme/api", "gitlab.com/team/infra", "acme/web"]
            .map(str::to_owned)
            .into();
        let cloning = HashMap::from([
            ("acme/web".to_owned(), Cloning::Running),
            (
                "gitlab.com/team/api".to_owned(),
                Cloning::Failed("destination path already exists".into()),
            ),
        ]);
        let groups = rows(&repos, (&[], &[]), "", &picked, &cloning);
        assert_eq!(to_clone(&groups), ["acme/api", "gitlab.com/team/infra"]);
        let shown = stands(&groups);
        assert_eq!(shown[1].2, Stand::Cloning);
        assert_eq!(shown[2].2, Stand::Failed("destination path already exists"));
    }

    /// A bound member's folder of a Project workspace whose `origin` is the
    /// repository makes it here too, whatever the protocol (HOST-4).
    #[test]
    fn a_bound_members_folder_makes_it_here() {
        let member = leon_domain::repo_address("git@gitlab.com:team/infra.git").unwrap();
        let github = leon_domain::repo_address("https://github.com/acme/api.git").unwrap();
        let repos = listed();
        let cloning = HashMap::new();
        let groups = rows(
            &repos,
            (&[], &[member.as_str(), github.as_str()]),
            "",
            &BTreeSet::new(),
            &cloning,
        );
        let here: Vec<&str> = stands(&groups)
            .into_iter()
            .filter(|(_, _, s)| *s == Stand::Here)
            .map(|(_, p, _)| p)
            .collect();
        assert_eq!(here, ["acme/api", "team/infra"]);
    }

    /// PW-3: "Clone" only for a member not here whose repository is known,
    /// its clone running or failed as on the Repositories page.
    #[test]
    fn a_member_offers_clone_when_not_here_and_its_repository_known() {
        let cloning = HashMap::from([
            ("gitlab.com/acme/api".to_owned(), Cloning::Running),
            ("acme/web".to_owned(), Cloning::Failed("no access".into())),
        ]);
        let cases = [
            (true, Some("gitlab.com/acme/new"), None),
            (false, None, None),
            (
                false,
                Some("gitlab.com/acme/new"),
                Some(("gitlab.com/acme/new", Stand::Away { picked: false })),
            ),
            (
                false,
                Some("gitlab.com/acme/api"),
                Some(("gitlab.com/acme/api", Stand::Cloning)),
            ),
            (
                false,
                Some("github.com/acme/web"),
                Some(("acme/web", Stand::Failed("no access"))),
            ),
        ];
        for (here, address, expected) in cases {
            let got = member_clone(here, address, &cloning);
            let got = got
                .as_ref()
                .map(|(repo, stand)| (repo.as_str(), stand.clone()));
            assert_eq!(got, expected, "{address:?}");
        }
    }

    /// A host whose CLI is logged out gave nothing: it has no section.
    #[test]
    fn a_host_that_gave_nothing_shows_nothing() {
        let repos = vec![repo("gitlab.com/team/api")];
        let cloning = HashMap::new();
        let groups = rows(&repos, (&[], &[]), "", &BTreeSet::new(), &cloning);
        let hosts: Vec<Host> = groups.iter().map(|(h, _)| *h).collect();
        assert_eq!(hosts, [Host::GitLab]);
    }
}
