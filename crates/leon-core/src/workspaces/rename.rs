//! A member renamed (PW-3, the maintainer's answer of 2026-12-05): its
//! profile `projects/<old>.md` becomes `projects/<new>.md`, the items whose
//! header is about it name it anew, each file edited as raw text through
//! the file port, and what its flows noted follows, so its lessons stay
//! given, its profile shows and Undo still works. No git command.

use std::sync::Arc;

use leon_domain::{FlowId, Noted, ProjectId, profile_file, rename_about};

use crate::app::{Core, blocking};
use crate::ports::PortError;

impl Core {
    /// Why member `old` of `workspace` cannot be called `new`: a profile
    /// has that name already.
    pub(super) fn profile_clash(&self, workspace: ProjectId, new: &str) -> Option<String> {
        let w = self.state.workspaces.get(&workspace)?;
        let to = profile_file(new);
        let taken = w.profile(new).is_some() || w.unreadable.iter().any(|(file, _)| *file == to);
        taken.then(|| format!("{to} exists already: the member keeps its name"))
    }

    /// Member `old` of `workspace` is now `new`: its profile and the items
    /// about it follow, and what its flows noted.
    pub(super) fn rename_member_files(&mut self, workspace: ProjectId, old: &str, new: &str) {
        let (Some(project), Some(w)) = (
            self.state.project(workspace).cloned(),
            self.state.workspaces.get(&workspace).cloned(),
        ) else {
            return;
        };
        let (from, to) = (profile_file(old), profile_file(new));
        let has_profile = w.items.iter().any(|i| i.file == from);
        // Each item about it, at its file once the profile is renamed.
        let about: Vec<String> = w
            .items
            .iter()
            .filter(|i| i.is_about(old))
            .map(|i| {
                if i.file == from {
                    to.clone()
                } else {
                    i.file.clone()
                }
            })
            .collect();
        let files = Arc::clone(&self.ports.workspace_files);
        let folder = project.path.clone();
        let renamed = blocking(|| {
            if has_profile {
                files.rename_profile(&folder, &from, &to)?;
            }
            for file in &about {
                let text = files.read_text(&folder, file)?;
                if let Some(text) = rename_about(&text, old, new) {
                    files.write_text(&folder, file, &text)?;
                }
            }
            Ok::<_, PortError>(())
        });
        if let Err(error) = renamed {
            self.flash(format!("Could not rename {old}'s files: {error}"));
        }
        self.move_noted(workspace, (old, new), (&from, &to));
        self.read_workspaces_now(&[project]);
    }

    /// What the flows of `workspace` noted follows member `old` renamed
    /// `new`: a line in its profile, now `to`, and a file Leon wrote about
    /// it, its `about` renamed as on disk.
    fn move_noted(
        &mut self,
        workspace: ProjectId,
        (old, new): (&str, &str),
        (from, to): (&str, &str),
    ) {
        let flows: Vec<FlowId> = self
            .state
            .flows
            .iter()
            .filter(|f| f.project == workspace)
            .map(|f| f.id)
            .collect();
        let moved: Vec<Noted> = self
            .state
            .noted
            .iter()
            .filter(|n| flows.contains(&n.flow))
            .filter_map(|n| {
                let file = if n.file == from {
                    to.to_owned()
                } else {
                    n.file.clone()
                };
                let text = n.text.as_deref().and_then(|t| rename_about(t, old, new));
                (file != n.file || text.is_some()).then(|| Noted {
                    file,
                    text: text.or_else(|| n.text.clone()),
                    ..n.clone()
                })
            })
            .collect();
        let storage = Arc::clone(&self.ports.storage);
        for n in moved {
            let saved = blocking(|| storage.move_noted(n.id, &n.file, n.text.as_deref()));
            if Self::report(saved).is_some()
                && let Some(kept) = Arc::make_mut(&mut self.state.noted)
                    .iter_mut()
                    .find(|k| k.id == n.id)
            {
                *kept = n;
            }
        }
    }
}
