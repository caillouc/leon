//! The two repository hosts (HOST-1): GitHub and GitLab behind one port,
//! each item sent to its repository's host, each folder to its `origin`'s.
//! A folder whose `origin` Leon does not place goes to GitHub, as before:
//! `gh` finds its repository there by itself.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use leon_domain::{Host, Project, ProjectId, known_repo, named_gitlab, repo_address};

use crate::app::Core;
use crate::ports::{Git, GitHub};

/// Both hosts' ports, cheap to clone into a background job.
#[derive(Clone)]
pub(crate) struct Hosts {
    github: Arc<dyn GitHub>,
    gitlab: Arc<dyn GitHub>,
}

impl Hosts {
    /// The port of `host`.
    pub(crate) fn get(&self, host: Host) -> &dyn GitHub {
        match host {
            Host::GitHub => self.github.as_ref(),
            Host::GitLab => self.gitlab.as_ref(),
        }
    }

    /// The port of repository `repo`'s host.
    pub(crate) fn of(&self, repo: &str) -> &dyn GitHub {
        self.get(Host::of(repo))
    }

    /// The port of a folder whose `origin` is `repo`, if Leon read it.
    pub(crate) fn of_folder(&self, repo: Option<&str>) -> &dyn GitHub {
        repo.map_or(self.github.as_ref(), |repo| self.of(repo))
    }

    /// The repository `dir`'s `origin` points to, on GitHub or a GitLab.
    /// Blocks: git, and once `glab` for a host not named as a GitLab.
    pub(crate) fn repo_of(&self, git: &dyn Git, dir: &Path) -> Option<String> {
        self.repo_at(&repo_address(&git.origin(dir)?)?)
    }

    /// The repository at `address`, a remote's [`repo_address`], on GitHub
    /// or a GitLab. Blocks: once `glab` for a host not named as a GitLab.
    fn repo_at(&self, address: &str) -> Option<String> {
        known_repo(address, |host| {
            named_gitlab(host) || self.gitlab.is_host(host)
        })
    }

    /// Each project's repository, from its `origin`. Blocks.
    pub(crate) fn repos(&self, git: &dyn Git, projects: &[Project]) -> HashMap<ProjectId, String> {
        projects
            .iter()
            .filter_map(|p| Some((p.id, self.repo_of(git, &p.path)?)))
            .collect()
    }
}

/// The hosts some project's repository is on: their CLI is needed
/// (DOCTOR-1), and a list they fail to give is said (HOST-1).
pub(crate) fn used<'a>(repos: impl IntoIterator<Item = &'a String>) -> HashSet<Host> {
    repos.into_iter().map(|repo| Host::of(repo)).collect()
}

/// What each host gave, or why not.
pub(crate) type ByHost<T> = Vec<(Host, Result<T, String>)>;

/// Reads `read` on both hosts at once, each its own answer.
pub(crate) fn on_both<T: Send>(
    hosts: &Hosts,
    read: impl Fn(&dyn GitHub) -> Result<T, crate::ports::PortError> + Sync,
) -> ByHost<T> {
    let read = |host| (host, read(hosts.get(host)).map_err(|e| e.to_string()));
    std::thread::scope(|scope| {
        let gitlab = scope.spawn(|| read(Host::GitLab));
        let github = read(Host::GitHub);
        let gitlab = gitlab
            .join()
            .unwrap_or_else(|_| (Host::GitLab, Err("reading GitLab stopped".to_owned())));
        vec![github, gitlab]
    })
}

/// One list from both hosts' answers: a host that answered gives its
/// items, one that failed keeps its `previous` ones (`repo` says whose an
/// item is); why a host some project is on (`used`) failed. A host no
/// project is on that fails — its CLI missing or logged out — says
/// nothing: Doctor says why (HOST-1).
pub(crate) fn merge<T: Clone>(
    previous: &[T],
    read: Vec<(Host, Result<Vec<T>, String>)>,
    used: &HashSet<Host>,
    repo: impl Fn(&T) -> &str,
) -> (Vec<T>, Option<String>) {
    let (mut items, mut errors) = (Vec::new(), Vec::new());
    for (host, answer) in read {
        match answer {
            Ok(found) => items.extend(found),
            Err(error) => {
                items.extend(
                    previous
                        .iter()
                        .filter(|i| Host::of(repo(i)) == host)
                        .cloned(),
                );
                if used.contains(&host) {
                    errors.push(error);
                } else {
                    tracing::debug!(%error, "a host not in use");
                }
            }
        }
    }
    (items, (!errors.is_empty()).then(|| errors.join("\n")))
}

impl Core {
    /// Both hosts' ports.
    pub(crate) fn hosts(&self) -> Hosts {
        Hosts {
            github: Arc::clone(&self.ports.github),
            gitlab: Arc::clone(&self.ports.gitlab),
        }
    }

    /// The GitLab repositories Leon knows, from projects' and folders'
    /// `origin`: those an agent may name as GitLab does (GL-4).
    pub(crate) fn known_gitlab(&self) -> Vec<String> {
        let mut known: Vec<String> = self
            .state
            .project_repos
            .values()
            .chain(self.state.git.values().filter_map(|g| g.repo.as_ref()))
            .filter(|repo| Host::of(repo) == Host::GitLab)
            .cloned()
            .collect();
        known.sort();
        known.dedup();
        known
    }

    /// Whether `item`'s host is one Leon reads: github.com, or a GitLab
    /// `glab` is logged in to (HOST-1).
    pub(crate) fn readable(&self, item: &leon_domain::GhRef) -> bool {
        item.host() == Host::GitHub || {
            let host = item.repo.split('/').next().unwrap_or_default();
            self.state
                .gitlab_hosts
                .iter()
                .any(|h| h.eq_ignore_ascii_case(host))
        }
    }

    /// Reads the `origin` of `projects` in the background, once each: its
    /// repository address (HOST-4) and its repository on its host (HOST-1);
    /// then who `glab` is logged in as, the hosts it reads among them.
    pub(crate) fn read_origins(&self, projects: Vec<Project>) {
        let (git, hosts, tx) = (
            Arc::clone(&self.ports.git),
            self.hosts(),
            self.internal_tx.clone(),
        );
        crate::jobs::spawn(move || {
            let origins = projects
                .iter()
                .map(|p| {
                    let address = git.origin(&p.path).and_then(|url| repo_address(&url));
                    let repo = address.as_deref().and_then(|a| hosts.repo_at(a));
                    (p.id, address, repo)
                })
                .collect();
            let _ = tx.send(crate::repo::Internal::Origins(origins));
            let gitlab = vec![(Host::GitLab, hosts.get(Host::GitLab).accounts())];
            let _ = tx.send(crate::repo::Internal::Accounts(gitlab));
        });
    }

    /// The `origin` of some projects, read: their address binds members
    /// (PW-3, HOST-4), their repository sends them to their host, whose
    /// lists of my issues and requests are read again (HOST-1).
    pub(crate) fn origins_read(&mut self, origins: Vec<Origin>) {
        for (id, address, repo) in origins {
            // A project removed meanwhile.
            if self.state.project(id).is_none() {
                continue;
            }
            match address {
                Some(address) => _ = self.state.addresses.insert(id, address),
                None => _ = self.state.addresses.remove(&id),
            }
            let repos = Arc::make_mut(&mut self.state.project_repos);
            match repo {
                Some(repo) => _ = repos.insert(id, repo),
                None => _ = repos.remove(&id),
            }
        }
        // A member bound now: its page's counts and its profile's age.
        if self.bind_by_origin() {
            self.workspaces_changed();
        }
        self.refresh_lists();
    }
}

/// A project's `origin`, read: its repository address, and its repository
/// on its host.
pub(crate) type Origin = (ProjectId, Option<String>, Option<String>);
