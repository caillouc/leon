//! The two repository hosts (HOST-1): GitHub and GitLab behind one port,
//! each item sent to its repository's host, each folder to its `origin`'s.
//! A folder whose `origin` Leon does not place goes to GitHub, as before:
//! `gh` finds its repository there by itself.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use leon_domain::{Host, Project, ProjectId, named_gitlab, repo_of_remote};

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
        let url = git.origin(dir)?;
        repo_of_remote(&url, |host| named_gitlab(host) || self.gitlab.is_host(host))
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

/// Reads `read` on both hosts: what each gave, and why a host in use did
/// not; an error when one in use failed and no host gave anything. A host
/// no project is on that fails — its CLI missing or logged out — says
/// nothing: Doctor says why (HOST-1).
pub(crate) fn on_both<T>(
    hosts: &Hosts,
    used: &HashSet<Host>,
    read: impl Fn(&dyn GitHub) -> Result<T, crate::ports::PortError>,
) -> Result<(Vec<T>, Option<String>), String> {
    let (mut found, mut errors) = (Vec::new(), Vec::new());
    for host in Host::ALL {
        match read(hosts.get(host)) {
            Ok(value) => found.push(value),
            Err(error) if used.contains(&host) => errors.push(error.to_string()),
            Err(error) => tracing::debug!(%error, "a host not in use"),
        }
    }
    let error = (!errors.is_empty()).then(|| errors.join("\n"));
    match error {
        Some(error) if found.is_empty() => Err(error),
        error => Ok((found, error)),
    }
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

    /// Reads each project's repository in the background, then the lists
    /// of my issues and requests, which need to know the hosts in use.
    pub(crate) fn read_project_repos(&self) {
        let (git, hosts, projects) = (
            Arc::clone(&self.ports.git),
            self.hosts(),
            Arc::clone(&self.state.projects),
        );
        let tx = self.internal_tx.clone();
        crate::jobs::spawn(move || {
            let repos = hosts.repos(git.as_ref(), &projects);
            let _ = tx.send(crate::repo::Internal::ProjectRepos(repos));
        });
    }
}
