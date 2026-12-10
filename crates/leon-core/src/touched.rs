//! "Projects touched" (PW-12, I46): each member of a Project workspace
//! flow's project as changed, with the commits made there, checked or not
//! visited. Where the flow went comes from the folders Leon follows
//! (CTX-2); what changed there is read from git, whatever the repository's
//! host, in a job.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use leon_domain::{
    Binding, Conversation, Flow, FlowId, ProjectId, ProjectWorkspace, Status, folder_of,
    repo_address,
};

use crate::app::Core;
use crate::given::places;
use crate::ports::Git;
use crate::repo::Internal;

/// How far a flow went in a member.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Touch {
    /// An agent edited a file there, or a commit was made there during the
    /// flow: how many commits, the most git found in one of its places
    /// (PW-15).
    Changed {
        /// The commits made there.
        commits: u32,
    },
    /// An agent worked there and changed nothing.
    Checked,
    /// No agent of the flow went there.
    NotVisited,
}

/// Where a flow's agents went.
#[derive(Debug, Clone, Default)]
pub(crate) struct Visits {
    /// The working trees it works in, and its conversations' last folders.
    trees: Vec<PathBuf>,
    /// The folders its conversations were started in.
    dirs: Vec<PathBuf>,
}

impl Visits {
    /// Where flow `flow`'s `conversations` went.
    pub(crate) fn of<'a>(
        flow: &Flow,
        conversations: impl Iterator<Item = &'a Conversation>,
    ) -> Self {
        let mut visits = Self {
            trees: flow.folders.clone(),
            dirs: Vec::new(),
        };
        for c in conversations {
            if let Some(folder) = c.folder.as_ref().filter(|f| !visits.trees.contains(f)) {
                visits.trees.push(folder.clone());
            }
            if !visits.dirs.contains(&c.working_dir) {
                visits.dirs.push(c.working_dir.clone());
            }
        }
        visits
    }
}

/// Each member of `w`, in the shared file's order, with how far the flow
/// that went to `visits` went in it while it ran, `during` (Unix
/// milliseconds: its first message, and its last activity, `None` while
/// it runs). Blocks: git is read.
pub(crate) fn read(
    git: &dyn Git,
    w: &ProjectWorkspace,
    here: (&[Binding], ProjectId),
    visits: &Visits,
    during: Option<(i64, Option<i64>)>,
) -> Vec<(String, Touch)> {
    // The flow's working trees, and those of the folders its conversations
    // were started in: a member's place in each is found by its repository.
    let mut roots = visits.trees.clone();
    for root in visits.dirs.iter().filter_map(|d| git.working_tree(d)) {
        if !roots.contains(&root) {
            roots.push(root);
        }
    }
    let trees: Vec<(PathBuf, Option<String>)> = roots
        .into_iter()
        .map(|t| {
            let address = git.origin(&t).and_then(|url| repo_address(&url));
            (t, address)
        })
        .collect();
    w.members
        .iter()
        .map(|m| {
            let places = places(m, folder_of(here, &m.name), &trees);
            let changed = |place: &Path| {
                let (commits, uncommitted) = git.changed_during(place, during?)?;
                (commits > 0 || uncommitted).then_some(commits)
            };
            (m.name.clone(), touch(&places, visits, changed))
        })
        .collect()
}

/// How far a flow that went to `visits` went in a member at `places`:
/// changed when `changed` gives the commits made in a place it reached (a
/// folder of it entered, or a working tree of the flow holding it);
/// checked when it entered one, started or working there; else not
/// visited.
fn touch(places: &[PathBuf], visits: &Visits, changed: impl Fn(&Path) -> Option<u32>) -> Touch {
    let entered = |p: &PathBuf| {
        visits
            .dirs
            .iter()
            .chain(&visits.trees)
            .any(|d| d.starts_with(p))
    };
    let reached = |p: &&PathBuf| entered(p) || visits.trees.iter().any(|t| p.starts_with(t));
    // The most, not the sum: a worktree and its main checkout can show the
    // same commits.
    if let Some(commits) = places
        .iter()
        .filter(reached)
        .filter_map(|p| changed(p))
        .max()
    {
        Touch::Changed { commits }
    } else if places.iter().any(entered) {
        Touch::Checked
    } else {
        Touch::NotVisited
    }
}

impl Core {
    /// Reads flow `id`'s "Projects touched" again, in a job, when its
    /// project is a Project workspace.
    pub(crate) fn read_touched(&mut self, id: FlowId) {
        let Some(flow) = self.state.flows.iter().find(|f| f.id == id) else {
            return;
        };
        let Some(w) = self.state.workspaces.get(&flow.project).cloned() else {
            return;
        };
        let conversations: Vec<&Conversation> = self
            .state
            .conversations
            .values()
            .map(|s| &s.conversation)
            .filter(|c| c.flow == id)
            .collect();
        let first = conversations.iter().map(|c| c.id).min();
        let until = (!self.flow_runs(id)).then_some(flow.updated_at);
        let visits = Visits::of(flow, conversations.into_iter());
        let (project, bindings) = (flow.project, Arc::clone(&self.state.bindings));
        let asked = self.state.touched_asked.entry(id).or_default();
        *asked += 1;
        let asked = *asked;
        let (git, storage, tx) = (
            Arc::clone(&self.ports.git),
            Arc::clone(&self.ports.storage),
            self.internal_tx.clone(),
        );
        crate::jobs::spawn(move || {
            let since = first
                .and_then(|c| storage.entries(c).ok())
                .and_then(|entries| entries.first().map(|e| e.at));
            let during = since.map(|since| (since, until));
            let touched = read(&*git, &w, (&bindings, project), &visits, during);
            let _ = tx.send(Internal::Touched(id, asked, touched));
        });
    }

    /// Whether a conversation of flow `id` runs a turn: its "Projects
    /// touched" is then read up to now.
    pub(crate) fn flow_runs(&self, id: FlowId) -> bool {
        self.state
            .conversations
            .values()
            .any(|s| s.conversation.flow == id && s.subagents.shown(s.status) == Status::Running)
    }

    /// Flow `id`'s "Projects touched", read; dropped when a later reading
    /// was asked.
    pub(crate) fn touched_read(&mut self, id: FlowId, asked: u64, touched: Vec<(String, Touch)>) {
        if self.state.touched_asked.get(&id) == Some(&asked) {
            Arc::make_mut(&mut self.state.touched).insert(id, touched);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{Touch, Visits, touch};

    fn paths(list: &[&str]) -> Vec<PathBuf> {
        list.iter().map(PathBuf::from).collect()
    }

    const CHANGED: Touch = Touch::Changed { commits: 1 };

    /// A case: what it shows, the member's places, the flow's working
    /// trees, the folders its conversations were started in, the folders
    /// git says changed, what the member is.
    type Case<'a> = (
        &'a str,
        &'a [&'a str],
        &'a [&'a str],
        &'a [&'a str],
        &'a [&'a str],
        Touch,
    );

    #[test]
    fn a_member_is_changed_checked_or_not_visited() {
        let cases: [Case; 9] = [
            (
                "nowhere near",
                &["/src/atlas"],
                &[],
                &["/docs/league"],
                &[],
                Touch::NotVisited,
            ),
            (
                "started there, nothing changed",
                &["/src/atlas"],
                &[],
                &["/src/atlas"],
                &[],
                Touch::Checked,
            ),
            (
                "started inside it",
                &["/src/atlas"],
                &[],
                &["/src/atlas/services"],
                &[],
                Touch::Checked,
            ),
            (
                "an edit or a commit there",
                &["/src/atlas"],
                &["/src/atlas"],
                &["/docs/league"],
                &["/src/atlas"],
                CHANGED,
            ),
            (
                "in its worktree",
                &["/src/hermes/worker", "/wt/fix/worker"],
                &["/wt/fix"],
                &[],
                &["/wt/fix/worker"],
                CHANGED,
            ),
            (
                "its worktree entered, nothing changed",
                &["/src/hermes/worker", "/wt/fix/worker"],
                &["/wt/fix"],
                &["/wt/fix/worker"],
                &[],
                Touch::Checked,
            ),
            (
                "another folder of its repository changed",
                &["/src/hermes/worker"],
                &["/src/hermes"],
                &["/src/hermes/api"],
                &[],
                Touch::NotVisited,
            ),
            (
                "a change found by git in a working tree the flow worked in",
                &["/src/hermes/worker"],
                &["/src/hermes"],
                &["/src/hermes/api"],
                &["/src/hermes/worker"],
                CHANGED,
            ),
            (
                "a change where the flow never went is not its own",
                &["/src/stats"],
                &[],
                &["/docs/league"],
                &["/src/stats"],
                Touch::NotVisited,
            ),
        ];
        for (case, places, trees, dirs, changed, expected) in cases {
            let visits = Visits {
                trees: paths(trees),
                dirs: paths(dirs),
            };
            let changed = paths(changed);
            // One commit in each folder git says changed.
            let got = touch(&paths(places), &visits, |p: &Path| {
                changed.iter().any(|c| c == p).then_some(1)
            });
            assert_eq!(got, expected, "{case}");
        }
    }
}
