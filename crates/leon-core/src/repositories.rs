//! The repositories the user is a member of, on each host (HOST-2), added
//! as projects, each cloned first with its host's own clone when it is not
//! here (HOST-3). A repository is recognised by its `origin`, never by its
//! name (HOST-4): one of Leon's projects, or the folder it would be cloned
//! into, whose `origin` is that repository.

use std::path::PathBuf;
use std::sync::Arc;

use leon_domain::clone_folder;

use crate::app::Core;
use crate::hosts::ByHost;
use crate::repo::Internal;
use crate::snapshot::Cloning;

impl Core {
    /// Reads who each host's CLI is logged in as (HOST-1) and the
    /// repositories the user is a member of on both hosts, side by side.
    pub(crate) fn refresh_repositories(&mut self) {
        let hosts = self.hosts();
        let tx = self.internal_tx.clone();
        crate::jobs::spawn(move || {
            std::thread::scope(|scope| {
                scope.spawn(|| {
                    let _ = tx.send(Internal::Accounts(crate::login::read_accounts(&hosts)));
                });
                let found = crate::hosts::on_both(&hosts, crate::ports::GitHub::my_repositories);
                let _ = tx.send(Internal::Repositories(found));
            });
        });
    }

    /// The repositories each host gave; a host that failed keeps its own.
    pub(crate) fn repositories_read(&mut self, read: ByHost<Vec<leon_domain::Repository>>) {
        let used = crate::hosts::used(self.state.project_repos.values());
        let previous = self.state.repositories.clone().unwrap_or_default();
        let (repos, error) = crate::hosts::merge(&previous, read, &used, |r| &r.repo);
        self.state.repositories = Some(Arc::new(repos));
        self.state.repositories_error = error;
    }

    /// Adds `repos` as projects: one already a project stays as it is; one
    /// whose folder in `parent` already has it as `origin` is added; any
    /// other is cloned there first, in the background, its clone shown
    /// running meanwhile.
    pub(crate) fn add_repositories(&mut self, repos: Vec<String>, parent: &std::path::Path) {
        let known: Vec<String> = self.state.project_repos.values().cloned().collect();
        self.keep_clone_parent(parent);
        for repo in repos {
            let project = known.iter().any(|r| r.eq_ignore_ascii_case(&repo));
            if project || self.state.cloning.get(&repo) == Some(&Cloning::Running) {
                continue;
            }
            let Some(into) = clone_folder(parent, &repo) else {
                let why = "its name is not a folder's name: clone it in a terminal".to_owned();
                Arc::make_mut(&mut self.state.cloning).insert(repo, Cloning::Failed(why));
                continue;
            };
            // Two repositories of one name: the second would clone over
            // the first, whatever the case of their names on macOS and
            // Windows. Said before anything runs.
            let taken = self
                .cloning_into
                .iter()
                .find(|(folder, _)| folder.as_os_str().eq_ignore_ascii_case(&into));
            if let Some((_, other)) = taken {
                let why = format!(
                    "{other} is cloned into {} too: clone this one into another folder",
                    into.display()
                );
                Arc::make_mut(&mut self.state.cloning).insert(repo, Cloning::Failed(why));
                continue;
            }
            self.cloning_into.insert(into.clone(), repo.clone());
            Arc::make_mut(&mut self.state.cloning).insert(repo.clone(), Cloning::Running);
            let (git, hosts) = (Arc::clone(&self.ports.git), self.hosts());
            let tx = self.internal_tx.clone();
            // A clone may last minutes: on its own thread, not a slot of
            // the short jobs (`jobs`).
            tokio::task::spawn_blocking(move || {
                let here = hosts
                    .repo_of(git.as_ref(), &into)
                    .is_some_and(|r| r.eq_ignore_ascii_case(&repo));
                let cloned = if here {
                    Ok(into)
                } else {
                    let existed = into.exists();
                    let cloned = hosts.of(&repo).clone_repository(&repo, &into);
                    // A clone stopped at its deadline leaves what it
                    // fetched, whose `origin` would pass as the repository
                    // at the next try: gone, unless it was there before.
                    if cloned.is_err()
                        && !existed
                        && let Err(e) = std::fs::remove_dir_all(&into)
                        && e.kind() != std::io::ErrorKind::NotFound
                    {
                        tracing::debug!(error = %e, "removing a failed clone's folder");
                    }
                    cloned.map_err(|e| e.to_string())
                };
                let _ = tx.send(Internal::Cloned(repo, cloned));
            });
        }
    }

    /// Keeps `parent` as the folder last cloned into, offered again.
    fn keep_clone_parent(&mut self, parent: &std::path::Path) {
        if self.state.clone_parent.as_deref() == Some(parent) {
            return;
        }
        let storage = Arc::clone(&self.ports.storage);
        if Self::report(crate::app::blocking(|| storage.save_clone_parent(parent))).is_some() {
            self.state.clone_parent = Some(parent.to_owned());
        }
    }

    /// A clone ended: the folder becomes a project — a member of a Project
    /// workspace whose repository it is gets bound to it (PW-3) — or the
    /// failure shows.
    pub(crate) fn cloned(&mut self, repo: String, cloned: Result<PathBuf, String>) {
        self.cloning_into.retain(|_, r| *r != repo);
        match cloned {
            Ok(folder) => {
                Arc::make_mut(&mut self.state.cloning).remove(&repo);
                self.add_project(&folder);
            }
            Err(error) => {
                Arc::make_mut(&mut self.state.cloning).insert(repo, Cloning::Failed(error));
            }
        }
    }
}
