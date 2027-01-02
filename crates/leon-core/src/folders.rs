//! The folders a flow works in (CTX-2, D3): every working tree —
//! a repository or one of its worktrees — its agents change files in or say
//! they moved to, in the order Leon saw them. A worktree an agent is merely
//! started in joins too; a repository's own checkout does not: it is where
//! the user keeps the repository, often on another flow's branch.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use leon_domain::{ConversationId, FlowId};

use crate::app::Core;
use crate::repo::Internal;

/// How a conversation came to a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Came {
    /// It changed a file there.
    Changed,
    /// It said it works there (`set_working_directory`).
    Said,
    /// It was started there by another agent.
    Started,
}

impl Core {
    /// Files an conversation changed: the working trees holding them join
    /// its flow.
    pub(crate) fn files_changed(&mut self, conversation: ConversationId, paths: &[PathBuf]) {
        let Some(s) = self.state.conversations.get(&conversation) else {
            return;
        };
        let flow = s.conversation.flow;
        let dirs = changed_dirs(
            &s.conversation.working_dir,
            paths,
            #[cfg(windows)]
            &self.state.projects,
        );
        for dir in dirs {
            match self.working_trees.get(&dir).cloned() {
                Some(root) => {
                    let seq = self.next_lookup(conversation);
                    self.worked_in(conversation, flow, root, seq);
                }
                None => self.find_working_tree(conversation, flow, dir, Came::Changed),
            }
        }
    }

    /// Looks for the working tree holding `dir`, where `conversation`
    /// `came`, in the background, and whether it is a repository's own
    /// checkout.
    pub(crate) fn find_working_tree(
        &mut self,
        conversation: ConversationId,
        flow: FlowId,
        dir: PathBuf,
        came: Came,
    ) {
        let seq = self.next_lookup(conversation);
        let git = Arc::clone(&self.ports.git);
        let tx = self.internal_tx.clone();
        crate::jobs::spawn(move || {
            let root = git.working_tree(&dir);
            let main = root.as_deref().is_some_and(|r| git.is_main_checkout(r));
            let _ = tx.send(Internal::WorkingTree {
                conversation,
                seq,
                flow,
                dir,
                root,
                main,
                came,
            });
        });
    }

    /// Numbers a folder `conversation` works in, in the order it happened.
    fn next_lookup(&mut self, conversation: ConversationId) -> u64 {
        self.lookups += 1;
        self.latest_lookup.insert(conversation, self.lookups);
        self.lookups
    }

    /// The working tree holding `dir` (`main`: a repository's own
    /// checkout), where `conversation` came: it joins the flow, unless the
    /// conversation was only started in a repository's own checkout.
    pub(crate) fn working_tree_found(
        &mut self,
        (conversation, seq): (ConversationId, u64),
        flow: FlowId,
        dir: PathBuf,
        (root, main): (Option<PathBuf>, bool),
        came: Came,
    ) {
        match root {
            Some(root) => {
                self.working_trees.insert(dir, root.clone());
                if !(main && came == Came::Started) {
                    self.worked_in(conversation, flow, root, seq);
                }
            }
            // Outside a repository: only where it said or was started.
            None if came != Came::Changed => self.worked_in(conversation, flow, dir, seq),
            None => {}
        }
    }

    /// `conversation` works in `folder` (its `seq`th folder): the folder
    /// joins its flow, and is where the right pane shows it working unless
    /// it has worked somewhere since.
    fn worked_in(&mut self, conversation: ConversationId, flow: FlowId, folder: PathBuf, seq: u64) {
        let latest = self.latest_lookup.get(&conversation) == Some(&seq);
        let moved = self
            .state
            .conversations
            .get_mut(&conversation)
            .filter(|s| latest && s.conversation.folder.as_ref() != Some(&folder))
            .map(|s| s.conversation.folder = Some(folder.clone()))
            .is_some();
        if moved {
            self.save_conversation(conversation);
        }
        self.add_folder(flow, folder);
    }

    /// Adds a folder to a flow, once, and reads its git state (its
    /// pull request follows).
    fn add_folder(&mut self, flow: FlowId, folder: PathBuf) {
        let new = self
            .state
            .flows
            .iter()
            .find(|c| c.id == flow)
            .is_some_and(|c| !c.folders.contains(&folder));
        if new {
            self.edit(flow, |c| c.folders.push(folder.clone()));
            self.refresh_folder(folder);
        }
    }
}

fn changed_dirs(
    cwd: &Path,
    paths: &[PathBuf],
    #[cfg(windows)] projects: &[leon_domain::Project],
) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = paths
        .iter()
        .filter_map(|p| normalize(&cwd.join(p)).parent().map(Path::to_path_buf))
        .collect();
    dirs.sort();
    dirs.dedup();
    #[cfg(windows)]
    dirs.retain(|dir| allowed_folder(dir, projects).is_ok());
    dirs
}

/// `path` with its `.` and `..` parts resolved without reading the disk: a
/// CLI may give `../other-repo/file`.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// Validates a folder named by an agent. The caller runs this off the UI thread.
pub(crate) fn check_dir(path: &Path) -> Result<(), String> {
    if !path.is_absolute() {
        return Err(format!("{} is not an absolute path.", path.display()));
    }
    #[cfg(windows)]
    let exists = path.is_dir(); // Already running on a worker.
    #[cfg(not(windows))]
    let exists = tokio::task::block_in_place(|| path.is_dir());
    if !exists {
        return Err(format!("{} is not a folder.", path.display()));
    }
    Ok(())
}

#[cfg(windows)]
mod windows {
    use super::{Core, Internal, normalize};
    use crate::ports::{AppToolCall, AppToolRequest};
    use leon_domain::Project;
    use std::path::{Component, Path, PathBuf, Prefix};

    impl Core {
        /// Checks that folder `dir` of a tool call exists in the background, then
        /// runs the call: a network folder can keep the disk read waiting for
        /// the network's timeout.
        pub(crate) fn check_folder(&self, dir: PathBuf, request: AppToolRequest) {
            let tx = self.internal_tx.clone();
            crate::jobs::spawn(move || {
                let checked = super::check_dir(&dir);
                let _ = tx.send(Internal::FolderChecked(request, checked));
            });
        }
    }

    /// The folder a tool call names: where it works, or where it starts an
    /// agent.
    pub(crate) fn named_folder(call: &AppToolCall) -> Option<&Path> {
        match call {
            AppToolCall::SetWorkingDirectory { path }
            | AppToolCall::StartAgent {
                working_directory: Some(path),
                ..
            } => Some(path),
            _ => None,
        }
    }

    /// Opening a Windows network folder (`\\host\share`) uses the user's
    /// credentials. Allow one only inside a project, as with WSL.
    /// Windows resolves `..` without the disk, as `normalize` does.
    pub(crate) fn allowed_folder(dir: &Path, projects: &[Project]) -> Result<(), String> {
        let network = matches!(
            dir.components().next(),
            Some(Component::Prefix(p)) if !matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
        );
        if network {
            let dir = normalize(dir);
            if !projects.iter().any(|p| dir.starts_with(&p.path)) {
                return Err(format!(
                    "{} is a network folder outside the user's projects: Leon does not open it.",
                    dir.display()
                ));
            }
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use std::path::{Path, PathBuf};

        use leon_domain::{Project, ProjectId};

        use super::allowed_folder;

        #[test]
        fn a_relative_folder_is_refused() {
            let refused = super::super::check_dir(Path::new("repo")).unwrap_err();
            assert!(refused.contains("not an absolute path"), "{refused}");
        }

        /// A network folder opens a connection with the user's credentials:
        /// only one inside a project (WSL's) is read.
        #[test]
        fn a_network_folder_is_read_only_inside_a_project() {
            let projects = [Project {
                id: ProjectId(1),
                name: "repo".into(),
                path: PathBuf::from(r"\\wsl.localhost\Ubuntu\home\me\repo"),
                collapsed: false,
            }];
            let changed = super::super::changed_dirs(
                Path::new(r"C:\src"),
                &[
                    "local.txt".into(),
                    r"\\wsl.localhost\Ubuntu\home\me\repo\web\doc.txt".into(),
                    r"\\wsl.localhost\Ubuntu\home\me\repo\..\other\doc.txt".into(),
                    r"\\host\share\doc.txt".into(),
                    r"\\?\UNC\host\share\doc.txt".into(),
                ],
                &projects,
            );
            assert!(changed.contains(&PathBuf::from(r"C:\src")));
            assert!(changed.contains(&projects[0].path.join("web")));
            assert_eq!(changed.len(), 2, "{changed:?}");
            for (dir, allowed) in [
                (r"C:\src\repo", true),
                (r"\\?\C:\src\repo", true),
                (r"\\wsl.localhost\Ubuntu\home\me\repo", true),
                (r"\\wsl.localhost\Ubuntu\home\me\repo\web", true),
                (r"\\wsl.localhost\Ubuntu\home\me\repo\..\other", false),
                (r"\\wsl.localhost\Ubuntu\home\me\other", false),
                (r"\\203.0.113.9\share\repo", false),
                (r"\\?\UNC\203.0.113.9\share\repo", false),
                (r"\\.\UNC\203.0.113.9\share\repo", false),
            ] {
                assert_eq!(
                    allowed_folder(Path::new(dir), &projects).is_ok(),
                    allowed,
                    "{dir}"
                );
            }
        }
    }
}

#[cfg(windows)]
pub(crate) use windows::{allowed_folder, named_folder};
