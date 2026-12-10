//! Project workspaces (PW-1 to PW-5, PW-15): each project's shared file and
//! what it knows read (`read`), its members written there, which folder
//! each member is on this machine, bound by `origin` without asking
//! (HOST-4) or by the user; what it knows edited file by file (`known`,
//! PW-20).

mod known;
pub(crate) mod read;
mod rename;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use leon_domain::{Binding, Member, Project, ProjectId, free_name, repo_address};

use crate::Checkout;
use crate::app::{Core, blocking};
use crate::intent::MemberChange;
use crate::repo::Internal;

/// A folder the user added as a member, with what git says of it: its
/// folder in the working tree holding it, as git names it, and that
/// tree's repository address.
#[derive(Debug)]
pub(crate) struct Found {
    workspace: ProjectId,
    dir: PathBuf,
    folder: Option<String>,
    repository: Option<String>,
}

impl Core {
    /// Reads the members' folders (startup), then the checkout holding
    /// each in the background.
    pub(crate) fn load_bindings(&mut self) {
        let storage = Arc::clone(&self.ports.storage);
        self.state.bindings =
            Arc::new(Self::report(blocking(|| storage.bindings())).unwrap_or_default());
        let folders = self
            .state
            .bindings
            .iter()
            .map(|b| b.folder.clone())
            .collect();
        self.read_checkouts(folders);
    }

    /// Each of Leon's projects whose `origin` was read, with its address.
    fn project_addresses(&self) -> Vec<(PathBuf, String)> {
        self.state
            .projects
            .iter()
            .filter_map(|p| Some((p.path.clone(), self.state.addresses.get(&p.id)?.clone())))
            .collect()
    }

    /// Binds, without asking, each member not bound yet whose repository
    /// is the `origin` of one of Leon's projects (PW-3, HOST-4): once the
    /// Project workspaces are read, and once the projects' `origin` is.
    /// Whether it bound one.
    pub(crate) fn bind_by_origin(&mut self) -> bool {
        let checkouts = self.project_addresses();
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
        let any = !found.is_empty();
        for binding in found {
            self.bind(binding);
        }
        any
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
        self.workspaces_changed();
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
                folder: git.folder_in_tree(&dir),
                dir,
                repository,
            };
            let _ = tx.send(Internal::Member(Box::new(found)));
        });
    }

    /// A folder added as a member, read: it joins the members, named
    /// after its folder, and is bound to it here.
    pub(crate) fn member_found(&mut self, found: Found) {
        self.read_members_now(found.workspace);
        let Some(w) = self.state.workspaces.get(&found.workspace) else {
            return;
        };
        let wanted = found
            .dir
            .file_name()
            .map_or_else(|| "member".to_owned(), |n| n.to_string_lossy().into_owned());
        let member = Member {
            name: free_name(&w.members, &wanted),
            repository: found.repository,
            folder: found.folder,
            ..Member::default()
        };
        let mut members = w.members.clone();
        members.push(member.clone());
        if self.write_members(found.workspace, members) {
            self.bind(Binding {
                workspace: found.workspace,
                member: member.name,
                folder: found.dir,
            });
            self.workspaces_changed();
        }
    }

    /// The user changes member `name` of `workspace` into `member`: its
    /// name, role or group (PW-4). Its folder here follows a new name.
    fn edit_member(&mut self, workspace: ProjectId, name: &str, member: Member) {
        self.read_members_now(workspace);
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
        } else if member.name != name {
            self.profile_clash(workspace, &member.name)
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
        let folder =
            leon_domain::folder_of((&self.state.bindings, workspace), name).map(Path::to_path_buf);
        self.unbind(workspace, name);
        if let Some(folder) = folder {
            self.bind(Binding {
                workspace,
                member: member.name.clone(),
                folder,
            });
        }
        // Its profile and what is known about it follow (PW-3).
        self.rename_member_files(workspace, name, &member.name);
    }

    /// The user takes member `name` out of `workspace`.
    fn remove_member(&mut self, workspace: ProjectId, name: &str) {
        self.read_members_now(workspace);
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

    /// Reads `workspace`'s shared file again now, before its members are
    /// written whole: a pull or a hand edit may have added one since.
    fn read_members_now(&mut self, workspace: ProjectId) {
        if let Some(project) = self.state.project(workspace).cloned() {
            self.read_workspaces_now(&[project]);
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
        // A member renamed keeps its folder, whose checkout is read already.
        let fresh = !all.iter().any(|b| b.folder == binding.folder);
        let folder = binding.folder.clone();
        all.retain(|b| (b.workspace, &b.member) != (binding.workspace, &binding.member));
        all.push(binding);
        if fresh {
            self.read_checkouts(vec![folder]);
        }
    }

    /// Reads in the background the checkout holding each of `folders` and
    /// its `origin`'s address (HOST-2, HOST-4); a project's `origin`, read
    /// already, is not read again.
    fn read_checkouts(&self, folders: Vec<PathBuf>) {
        if folders.is_empty() {
            return;
        }
        let known = self.project_addresses();
        let (git, tx) = (Arc::clone(&self.ports.git), self.internal_tx.clone());
        crate::jobs::spawn(move || {
            for folder in folders {
                let checkout = git.working_tree(&folder).and_then(|root| {
                    let address = match known.iter().find(|(path, _)| *path == root) {
                        Some((_, address)) => address.clone(),
                        None => repo_address(&git.origin(&root)?)?,
                    };
                    // As the user wrote the folder, not as git does (`C:/…`).
                    let root = folder
                        .ancestors()
                        .find(|a| *a == root)
                        .map_or(root.clone(), Path::to_path_buf);
                    Some(Checkout { root, address })
                });
                let _ = tx.send(Internal::Checkout(folder, checkout));
            }
        });
    }

    /// The checkout holding bound folder `folder`, read.
    pub(crate) fn checkout_read(&mut self, folder: PathBuf, checkout: Option<Checkout>) {
        let all = Arc::make_mut(&mut self.state.checkouts);
        match checkout {
            Some(checkout) => _ = all.insert(folder, checkout),
            None => _ = all.remove(&folder),
        }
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
        self.workspaces_changed();
    }
}
