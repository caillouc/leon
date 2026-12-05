//! Each Project workspace's shared file and what it knows, read in a job
//! (PW-2, PW-5), an older reading landing late dropped; then the members
//! bound by origin, what its conversations are given counted once for its
//! page (PW-11, PW-15), and each profile's age read again when a profile's
//! date or a binding changed (PW-15).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use leon_domain::{ConversationId, Day, Project, ProjectId, ProjectWorkspace};

use crate::app::{Core, blocking};
use crate::repo::Internal;

/// A project's shared file and items as read: its id, its name, and the
/// Project workspace, why its file cannot be read, or `None` without one.
pub(crate) type WorkspaceRead = (ProjectId, String, Option<Result<ProjectWorkspace, String>>);

/// What a profile's age is read for: its member, its folder here, the day
/// its profile was written.
type AgeAsk = ((ProjectId, String), PathBuf, Day);

impl Core {
    /// Reads the shared file of each of `projects` in a job (startup, a
    /// project added, a turn ended in it): a Project workspace's members
    /// and what it knows, or a notice for a file that cannot be read, the
    /// project then working as an ordinary one (PW-2), and one for each
    /// file of what it knows that newly cannot be (PW-5).
    pub(crate) fn read_workspaces(&mut self, projects: &[Project]) {
        let asked = self.ask_workspaces(projects);
        let (files, tx) = (
            Arc::clone(&self.ports.workspace_files),
            self.internal_tx.clone(),
        );
        let projects: Vec<_> = projects
            .iter()
            .map(|p| (p.id, p.name.clone(), p.path.clone()))
            .collect();
        crate::jobs::spawn(move || {
            let read = projects
                .into_iter()
                .map(|(id, name, path)| (id, name, files.read(&path)))
                .collect();
            let _ = tx.send(Internal::Workspaces(asked, read));
        });
    }

    /// The same, read now: what an agent noted, or the user undid, shows
    /// at once.
    pub(crate) fn read_workspaces_now(&mut self, projects: &[Project]) {
        let asked = self.ask_workspaces(projects);
        let files = Arc::clone(&self.ports.workspace_files);
        let read = blocking(|| {
            projects
                .iter()
                .map(|p| (p.id, p.name.clone(), files.read(&p.path)))
                .collect()
        });
        self.workspaces_read(&asked, read);
    }

    /// A new reading of each of `projects`: its number, by project.
    fn ask_workspaces(&mut self, projects: &[Project]) -> HashMap<ProjectId, u64> {
        projects
            .iter()
            .map(|p| {
                let n = self.state.workspaces_asked.entry(p.id).or_default();
                *n += 1;
                (p.id, *n)
            })
            .collect()
    }

    /// The shared files read, `asked` the readings they are; one a later
    /// reading was asked after is dropped.
    pub(crate) fn workspaces_read(
        &mut self,
        asked: &HashMap<ProjectId, u64>,
        read: Vec<WorkspaceRead>,
    ) {
        let latest = |id: &ProjectId| self.state.workspaces_asked.get(id) == asked.get(id);
        let read: Vec<WorkspaceRead> = read.into_iter().filter(|(id, ..)| latest(id)).collect();
        if read.is_empty() {
            return;
        }
        let (mut ordinary, mut skipped) = (Vec::new(), Vec::new());
        let workspaces = Arc::make_mut(&mut self.state.workspaces);
        for (id, name, read) in read {
            match read {
                None => _ = workspaces.remove(&id),
                Some(Ok(workspace)) => {
                    let before = workspaces.get(&id).map(|w| w.unreadable.as_slice());
                    skipped.extend(
                        workspace
                            .unreadable
                            .iter()
                            .filter(|bad| !before.is_some_and(|b| b.contains(bad)))
                            .map(|(file, why)| format!("{name}: {file} cannot be read: {why}")),
                    );
                    workspaces.insert(id, workspace);
                }
                Some(Err(why)) => {
                    workspaces.remove(&id);
                    ordinary.push(format!("{name}: its .leon/workspace.toml is {why}"));
                }
            }
        }
        let mut notices = Vec::new();
        if !ordinary.is_empty() {
            notices.push(format!(
                "{}. Leon uses it as an ordinary project.",
                ordinary.join("; ")
            ));
        }
        if !skipped.is_empty() {
            let them = if skipped.len() == 1 { "it" } else { "them" };
            notices.push(format!("{}. Leon leaves {them} out.", skipped.join("; ")));
        }
        if !notices.is_empty() {
            self.flash(notices.join(" "));
        }
        self.bind_by_origin();
        self.workspaces_changed();
    }

    /// The Project workspaces, or their members' folders, changed: what
    /// their conversations are given is counted again for their page, and
    /// the profiles' ages read again when one is asked for anew.
    pub(crate) fn workspaces_changed(&mut self) {
        let budgets = self
            .state
            .workspaces
            .iter()
            .filter_map(|(id, w)| {
                let project = self.state.project(*id)?;
                let budget =
                    crate::budget(w.name_or(&project.name), w, (&self.state.bindings, *id));
                Some((*id, budget))
            })
            .collect();
        self.state.budgets = Arc::new(budgets);
        self.read_ages();
    }

    /// Reads again the Project workspace conversation `id` works for, once
    /// its turn ended: its agents may have written what it knows, and gone
    /// to its members (PW-12).
    pub(crate) fn reread_workspace_of(&mut self, id: ConversationId) {
        let Some(flow) = self
            .state
            .conversations
            .get(&id)
            .map(|s| s.conversation.flow)
        else {
            return;
        };
        let project = self
            .state
            .flows
            .iter()
            .find(|f| f.id == flow)
            .map(|f| f.project)
            .filter(|p| self.state.workspaces.contains_key(p))
            .and_then(|p| self.state.project(p).cloned());
        if let Some(project) = project {
            self.read_workspaces(&[project]);
            self.read_touched(flow);
        }
    }

    /// How many commits each member bound here got since the day its
    /// profile was written (PW-15): one git call per member, in a job,
    /// only when a profile's date or a member's folder changed.
    fn read_ages(&mut self) {
        let asks: Vec<AgeAsk> = self
            .state
            .bindings
            .iter()
            .filter_map(|b| {
                let day = self
                    .state
                    .workspaces
                    .get(&b.workspace)?
                    .profile(&b.member)?
                    .day()?;
                Some(((b.workspace, b.member.clone()), b.folder.clone(), day))
            })
            .collect();
        if asks == self.state.ages_for {
            return;
        }
        self.state.ages_for.clone_from(&asks);
        self.state.ages_asked += 1;
        let (asked, git, tx) = (
            self.state.ages_asked,
            Arc::clone(&self.ports.git),
            self.internal_tx.clone(),
        );
        crate::jobs::spawn(move || {
            let ages = asks
                .into_iter()
                .filter_map(|(key, folder, day)| Some((key, git.commits_since(&folder, day)?)))
                .collect();
            let _ = tx.send(Internal::Ages(asked, ages));
        });
    }

    /// The profiles' ages, read; dropped when a later reading was asked.
    pub(crate) fn ages_read(&mut self, asked: u64, ages: HashMap<(ProjectId, String), u32>) {
        if asked == self.state.ages_asked {
            self.state.profile_ages = Arc::new(ages);
        }
    }
}
