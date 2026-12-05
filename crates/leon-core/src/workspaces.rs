//! Project workspaces (PW-1 to PW-5, PW-15): each project's shared file and
//! what it knows read, its members written there, which folder each member
//! is on this machine, bound by `origin` without asking (HOST-4) or by the
//! user, and how many commits each member got since its profile.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use leon_domain::{Binding, ConversationId, Member, Project, ProjectId, free_name, repo_address};

use crate::app::{Core, blocking};
use crate::intent::MemberChange;
use crate::repo::Internal;

/// A folder the user added as a member, with what git says of it: the
/// working tree holding it and that tree's repository address.
#[derive(Debug)]
pub(crate) struct Found {
    workspace: ProjectId,
    dir: PathBuf,
    root: Option<PathBuf>,
    repository: Option<String>,
}

impl Core {
    /// Reads the shared file of each of `projects` (startup, a project
    /// added, a turn ended in it): a Project workspace's members and what
    /// it knows, or a notice for a file that cannot be read, the project
    /// then working as an ordinary one (PW-2), and one for each file of
    /// what it knows that newly cannot be (PW-5); then binds the members it
    /// can by origin.
    pub(crate) fn read_workspaces(&mut self, projects: &[Project]) {
        let files = Arc::clone(&self.ports.workspace_files);
        let read: Vec<_> = blocking(|| {
            projects
                .iter()
                .map(|p| (p.id, p.name.clone(), files.read(&p.path)))
                .collect()
        });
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
    /// profile was written (PW-15): one git call per member, in a job.
    fn read_ages(&mut self) {
        let asks: Vec<_> = self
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

    /// Reads the members' folders (startup).
    pub(crate) fn load_bindings(&mut self) {
        let storage = Arc::clone(&self.ports.storage);
        self.state.bindings =
            Arc::new(Self::report(blocking(|| storage.bindings())).unwrap_or_default());
    }

    /// Binds, without asking, each member not bound yet whose repository
    /// is the `origin` of one of Leon's projects (PW-3, HOST-4).
    fn bind_by_origin(&mut self) {
        let checkouts: Vec<(PathBuf, String)> = self
            .state
            .projects
            .iter()
            .filter_map(|p| Some((p.path.clone(), self.state.addresses.get(&p.id)?.clone())))
            .collect();
        let mut found = Vec::new();
        for (&workspace, w) in self.state.workspaces.iter() {
            let bound: Vec<&str> = self
                .state
                .bindings
                .iter()
                .filter(|b| b.workspace == workspace)
                .map(|b| b.member.as_str())
                .collect();
            found.extend(
                leon_domain::bind_by_origin(&w.members, &bound, &checkouts)
                    .into_iter()
                    .map(|(member, folder)| Binding {
                        workspace,
                        member,
                        folder,
                    }),
            );
        }
        for binding in found {
            self.bind(binding);
        }
    }

    /// Each project's repository address, from its `origin` (HOST-4).
    pub(crate) fn read_addresses(&mut self) {
        let (git, projects) = (
            Arc::clone(&self.ports.git),
            Arc::clone(&self.state.projects),
        );
        self.state.addresses = blocking(|| {
            projects
                .iter()
                .filter_map(|p| Some((p.id, repo_address(&git.origin(&p.path)?)?)))
                .collect::<HashMap<_, _>>()
        });
    }

    /// A change the user makes to `workspace`'s members.
    pub(crate) fn change_member(&mut self, workspace: ProjectId, change: MemberChange) {
        match change {
            MemberChange::Add(folder) => self.add_member(workspace, folder),
            MemberChange::Edit { name, member } => self.edit_member(workspace, &name, member),
            MemberChange::Remove(name) => self.remove_member(workspace, &name),
            MemberChange::Bind(member, folder) => self.bind(Binding {
                workspace,
                member,
                folder,
            }),
        }
        self.read_ages();
    }

    /// The user creates a Project workspace in `folder` (PW-4): its first
    /// files, then the project, whose page the UI opens.
    pub(crate) fn create_workspace(&mut self, folder: &Path) {
        let name = crate::app::folder_name(folder);
        let files = Arc::clone(&self.ports.workspace_files);
        match blocking(|| files.create(folder, &name)) {
            Ok(()) => self.add_project(folder),
            Err(error) => self.flash(format!("Could not create the Project workspace: {error}")),
        }
    }

    /// The user adds folder `dir` as a member of `workspace` (PW-4): what
    /// git says of it is read in the background.
    fn add_member(&mut self, workspace: ProjectId, dir: PathBuf) {
        if self
            .state
            .bindings
            .iter()
            .any(|b| b.workspace == workspace && b.folder == dir)
        {
            self.flash(format!("{} is a member already", dir.display()));
            return;
        }
        let (git, tx) = (Arc::clone(&self.ports.git), self.internal_tx.clone());
        crate::jobs::spawn(move || {
            let root = git.working_tree(&dir);
            let repository = root
                .as_deref()
                .and_then(|root| git.origin(root))
                .and_then(|url| repo_address(&url));
            let found = Found {
                workspace,
                dir,
                root,
                repository,
            };
            let _ = tx.send(Internal::Member(Box::new(found)));
        });
    }

    /// A folder added as a member, read: it joins the members, named
    /// after its folder, and is bound to it here.
    pub(crate) fn member_found(&mut self, found: Found) {
        let Some(w) = self.state.workspaces.get(&found.workspace) else {
            return;
        };
        let wanted = found
            .dir
            .file_name()
            .map_or_else(|| "member".to_owned(), |n| n.to_string_lossy().into_owned());
        let member = Member::of_folder(
            free_name(&w.members, &wanted),
            &found.dir,
            found.root.as_deref(),
            found.repository,
        );
        let mut members = w.members.clone();
        members.push(member.clone());
        if self.write_members(found.workspace, members) {
            self.bind(Binding {
                workspace: found.workspace,
                member: member.name,
                folder: found.dir,
            });
            self.read_ages();
        }
    }

    /// The user changes member `name` of `workspace` into `member`: its
    /// name, role or group (PW-4). Its folder here follows a new name.
    fn edit_member(&mut self, workspace: ProjectId, name: &str, member: Member) {
        let Some(w) = self.state.workspaces.get(&workspace) else {
            return;
        };
        let tidy = |t: Option<String>| t.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
        let member = Member {
            name: member.name.trim().to_owned(),
            role: tidy(member.role),
            group: tidy(member.group),
            ..member
        };
        let refused = if member.name.is_empty() {
            Some("A member needs a name".to_owned())
        } else if member.name.contains(['/', '\\']) {
            Some(format!("A member's name has no / or \\: {}", member.name))
        } else if member.name != name && w.members.iter().any(|m| m.name == member.name) {
            Some(format!("A member is called {} already", member.name))
        } else {
            None
        };
        if let Some(why) = refused {
            self.flash(why);
            return;
        }
        let mut members = w.members.clone();
        let Some(slot) = members.iter_mut().find(|m| m.name == name) else {
            return;
        };
        *slot = member.clone();
        if !self.write_members(workspace, members) || member.name == name {
            return;
        }
        let folder = self
            .state
            .bindings
            .iter()
            .find(|b| b.workspace == workspace && b.member == name)
            .map(|b| b.folder.clone());
        self.unbind(workspace, name);
        if let Some(folder) = folder {
            self.bind(Binding {
                workspace,
                member: member.name,
                folder,
            });
        }
    }

    /// The user takes member `name` out of `workspace`.
    fn remove_member(&mut self, workspace: ProjectId, name: &str) {
        let Some(w) = self.state.workspaces.get(&workspace) else {
            return;
        };
        let members: Vec<Member> = w
            .members
            .iter()
            .filter(|m| m.name != name)
            .cloned()
            .collect();
        if self.write_members(workspace, members) {
            self.unbind(workspace, name);
        }
    }

    /// Writes `members` into `workspace`'s shared file, then keeps them;
    /// `false`, with a notice, when the file could not be written.
    fn write_members(&mut self, workspace: ProjectId, members: Vec<Member>) -> bool {
        let Some(folder) = self.state.project(workspace).map(|p| p.path.clone()) else {
            return false;
        };
        let files = Arc::clone(&self.ports.workspace_files);
        if let Err(error) = blocking(|| files.write_members(&folder, &members)) {
            self.flash(format!("Could not save the members: {error}"));
            return false;
        }
        if let Some(w) = Arc::make_mut(&mut self.state.workspaces).get_mut(&workspace) {
            w.members = members;
        }
        true
    }

    /// Binds a member to a folder of this machine, in place of its folder
    /// before (PW-3).
    fn bind(&mut self, binding: Binding) {
        let storage = Arc::clone(&self.ports.storage);
        if Self::report(blocking(|| storage.bind(&binding))).is_none() {
            return;
        }
        let all = Arc::make_mut(&mut self.state.bindings);
        all.retain(|b| (b.workspace, &b.member) != (binding.workspace, &binding.member));
        all.push(binding);
    }

    fn unbind(&mut self, workspace: ProjectId, member: &str) {
        let storage = Arc::clone(&self.ports.storage);
        if Self::report(blocking(|| storage.unbind(workspace, member))).is_some() {
            Arc::make_mut(&mut self.state.bindings)
                .retain(|b| b.workspace != workspace || b.member != member);
        }
    }

    /// Project `project`, removed from Leon, is no Project workspace nor a
    /// member's folder any more: the store forgot both (PW-3).
    pub(crate) fn forget_workspace(&mut self, project: &Project) {
        Arc::make_mut(&mut self.state.workspaces).remove(&project.id);
        self.state.addresses.remove(&project.id);
        Arc::make_mut(&mut self.state.bindings)
            .retain(|b| b.workspace != project.id && !b.folder.starts_with(&project.path));
    }
}
