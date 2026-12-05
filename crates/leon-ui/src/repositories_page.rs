//! "Repositories" (HOST-2, HOST-3, HOST-4): a page like the To do page,
//! reached from "+ Add project", listing the repositories the user is a
//! member of on each host whose CLI is logged in, with a search by name.
//! Each says whether it is here: one of Leon's projects, or a bound
//! member's folder of a Project workspace, whose `origin` is that
//! repository, never by its name. Those picked are added as projects,
//! each cloned first, into a folder the user picks, when it is not here;
//! a clone shows running, then the project, or why it failed.

use std::collections::{BTreeSet, HashMap};

use gpui::{
    AnyElement, Context, Entity, FontWeight, IntoElement, SharedString, Window, div, prelude::*,
};
use gpui_component::input::{Input, InputState};
use leon_core::{Cloning, Intent};
use leon_domain::{Host, Repository, address_of, repo_path};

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
}

impl RepoState {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        Self {
            search: cx.new(|cx| InputState::new(window, cx).placeholder("Find a repository")),
            picked: BTreeSet::new(),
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
                cx.listener(move |_, _, _, cx| {
                    let picked = picked.clone();
                    Self::pick_folder(
                        "Clone into",
                        move |this, parent| {
                            for repo in &picked {
                                this.repos.picked.remove(repo);
                            }
                            this.core.send(Intent::AddRepositories {
                                repos: picked.clone(),
                                parent: Some(parent),
                            });
                        },
                        cx,
                    );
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
        let stand = match row.stand {
            Stand::Here => Some(div().text_color(theme::fg_muted()).child("Here")),
            Stand::Cloning => Some(div().text_color(theme::fg_muted()).child("Cloning…")),
            Stand::Failed(why) => Some(
                div()
                    .text_color(theme::err())
                    .child(format!("Could not clone it: {why}")),
            ),
            Stand::Away { .. } => None,
        };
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
                    .children(stand.map(|s| s.text_size(rem(12.)))),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, HashMap};

    use leon_core::Cloning;
    use leon_domain::{Host, Repository, named_gitlab, repo_of_remote};

    use super::{Row, Stand, rows, to_clone};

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
