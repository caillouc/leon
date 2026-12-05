//! Keeping what Leon shows of each host up to date (CTX-1, GH-3, HOST-5): a pull
//! request read anywhere (its details, a folder's branch, a link, my list)
//! replaces every copy Leon keeps of it, and the flow looked at is read
//! again often while its checks run.

use std::path::PathBuf;
use std::sync::Arc;

use leon_domain::{Check, CheckState, FlowId, GhRef, Issue, PullRequest};

use crate::app::Core;
use crate::snapshot::Detail;

impl Core {
    /// `pr` was just read from GitHub: every copy of it takes it, so the
    /// flow's Info, the lists and the details never disagree.
    pub(crate) fn fresh_pr(&mut self, pr: &PullRequest) {
        let same = |p: &PullRequest| p.repo == pr.repo && p.number == pr.number && p != pr;
        if self.state.prs.values().any(same) {
            for p in Arc::make_mut(&mut self.state.prs).values_mut() {
                if same(p) {
                    p.clone_from(pr);
                }
            }
        }
        let item = pr.item();
        if self.state.linked_prs.get(&item).is_some_and(same) {
            Arc::make_mut(&mut self.state.linked_prs).insert(item, pr.clone());
        }
        if self.state.my_prs.iter().any(same) {
            for p in Arc::make_mut(&mut self.state.my_prs) {
                if same(p) {
                    p.clone_from(pr);
                }
            }
        }
        if let Some(Detail::PullRequest(shown)) = &mut self.state.detail
            && same(shown)
        {
            **shown = pr.clone();
        }
    }

    /// The pull request of folder `dir`'s branch, or none, just read.
    pub(crate) fn folder_pr_read(&mut self, dir: PathBuf, pr: Option<PullRequest>) {
        let before = self.pr_base(&dir);
        match pr {
            Some(pr) => {
                self.fresh_pr(&pr);
                Arc::make_mut(&mut self.state.prs).insert(dir.clone(), pr);
                if self.state.branch_checks.contains_key(&dir) {
                    Arc::make_mut(&mut self.state.branch_checks).remove(&dir);
                }
            }
            None => {
                Arc::make_mut(&mut self.state.prs).remove(&dir);
            }
        }
        // Another base: the branch diff is compared again (GIT-3).
        if self.pr_base(&dir) != before {
            self.refresh_folder(dir);
        }
    }

    /// The latest checks of folder `dir`'s branch, which has no request
    /// (HOST-5); none forgets them.
    pub(crate) fn branch_checks_read(&mut self, dir: PathBuf, checks: Vec<Check>) {
        if checks.is_empty() {
            if self.state.branch_checks.contains_key(&dir) {
                Arc::make_mut(&mut self.state.branch_checks).remove(&dir);
            }
        } else if self.state.branch_checks.get(&dir) != Some(&checks) {
            Arc::make_mut(&mut self.state.branch_checks).insert(dir, checks);
        }
    }

    /// My issues and pull requests, just read (GH-2, GH-3, GL-3), with why
    /// a host in use could not give its own.
    pub(crate) fn lists_read(
        &mut self,
        read: crate::hosts::ByHost<(Vec<Issue>, Vec<PullRequest>)>,
    ) {
        let used = crate::hosts::used(self.state.project_repos.values());
        let (issues, prs): (Vec<_>, Vec<_>) = read
            .into_iter()
            .map(|(host, answer)| match answer {
                Ok((issues, prs)) => ((host, Ok(issues)), (host, Ok(prs))),
                Err(error) => ((host, Err(error.clone())), (host, Err(error))),
            })
            .unzip();
        let (issues, error) =
            crate::hosts::merge(&self.state.my_issues, issues, &used, |i| &i.repo);
        let (prs, _) = crate::hosts::merge(&self.state.my_prs, prs, &used, |p| &p.repo);
        self.state.my_issues = Arc::new(issues);
        for pr in &prs {
            self.fresh_pr(pr);
        }
        self.state.my_prs = Arc::new(prs);
        self.state.github_error = error;
    }

    /// Reads again the pull requests and links of flow `id`.
    pub(crate) fn refresh_flow_github(&mut self, id: FlowId) {
        self.refresh_pr(id);
        for item in self.links_of(id) {
            self.read_link(item);
        }
    }

    /// The issues and pull requests linked to flow `id`.
    fn links_of(&self, id: FlowId) -> Vec<GhRef> {
        self.state
            .flows
            .iter()
            .find(|c| c.id == id)
            .map_or_default(|c| c.links.clone())
    }

    /// Between two full refreshes: the flow looked at is read again while
    /// one of its pull requests' checks, or a branch's (HOST-5), still runs,
    /// so its count moves.
    pub(crate) fn quick_refresh(&mut self) {
        let Some(id) = self.viewing else { return };
        let links = self.links_of(id);
        let folders = self.state.folders_of(id);
        let running = folders
            .iter()
            .filter_map(|f| self.state.prs.get(f))
            .chain(links.iter().filter_map(|l| self.state.linked_prs.get(l)))
            .any(|pr| pr.checks_state() == Some(CheckState::Pending))
            || folders
                .iter()
                .filter_map(|f| self.state.branch_checks.get(f))
                .any(|checks| checks.iter().any(|c| c.state == CheckState::Pending));
        if running {
            self.refresh_flow_github(id);
        }
    }
}
