//! Where a conversation was started, for what it is given: a Project
//! workspace's folder, or a member's place on this machine, its folder bound
//! here or the same folder in another working tree of its repository
//! (PW-9, PW-10). "Projects touched" finds the members the same way (PW-12).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use leon_domain::{Binding, Conversation, Member, ProjectId, ProjectWorkspace, repo_address};

use super::{map, member_view};
use crate::app::{Core, blocking};

/// Where member `m` is on this machine: its folder bound here, `bound`,
/// then the same folder in each of `trees`, `(root, repository address)`,
/// that is a checkout of its repository, worktrees included.
pub(crate) fn places(
    m: &Member,
    bound: Option<&Path>,
    trees: &[(PathBuf, Option<String>)],
) -> Vec<PathBuf> {
    let mut places: Vec<PathBuf> = bound.map(Path::to_path_buf).into_iter().collect();
    for (root, address) in trees {
        if m.repository.is_some() && *address == m.repository {
            let place = m.in_checkout(root);
            if !places.contains(&place) {
                places.push(place);
            }
        }
    }
    places
}

/// Member `name`'s folder bound here.
pub(crate) fn folder_of<'a>(
    (bindings, id): (&'a [Binding], ProjectId),
    name: &str,
) -> Option<&'a Path> {
    bindings
        .iter()
        .find(|b| b.workspace == id && b.member == name)
        .map(|b| b.folder.as_path())
}

impl Core {
    /// What conversation `c` is given besides Leon's rules, and whether it
    /// is the map: the map when it was started in a Project workspace's
    /// folder; a member's view when it is of a Project workspace flow and
    /// was started in a member's folder or the same folder of another
    /// working tree of its repository, read from git (PW-9, PW-10).
    pub(crate) fn given_to(&self, c: &Conversation) -> Option<(String, bool)> {
        let dir = &c.working_dir;
        let named = |id: &ProjectId| {
            let project = self.state.project(*id)?;
            Some((project, self.state.workspaces.get(id)?))
        };
        let home = self
            .state
            .workspaces
            .keys()
            .filter_map(named)
            .find(|(p, _)| p.path == *dir);
        if let Some((project, w)) = home {
            let here = (self.state.bindings.as_slice(), project.id);
            return Some((map(w.name_or(&project.name), w, here).text, true));
        }
        let flow = self.state.flows.iter().find(|f| f.id == c.flow)?;
        let (project, w) = named(&flow.project)?;
        let here = (self.state.bindings.as_slice(), project.id);
        let member = member_at(w, here, dir, &[]).or_else(|| {
            let git = Arc::clone(&self.ports.git);
            let tree = blocking(|| {
                let root = git.working_tree(dir)?;
                let address = git.origin(&root).and_then(|url| repo_address(&url));
                Some((root, address))
            })?;
            member_at(w, here, dir, &[tree])
        })?;
        let view = member_view(w.name_or(&project.name), w, member, &project.path);
        Some((view.text, false))
    }
}

/// The member of `w` whose place holds `dir`, the deepest one.
fn member_at<'a>(
    w: &'a ProjectWorkspace,
    here: (&[Binding], ProjectId),
    dir: &Path,
    trees: &[(PathBuf, Option<String>)],
) -> Option<&'a Member> {
    w.members
        .iter()
        .filter_map(|m| {
            let depth = places(m, folder_of(here, &m.name), trees)
                .iter()
                .filter(|p| dir.starts_with(p))
                .map(|p| p.components().count())
                .max()?;
            Some((depth, m))
        })
        .max_by_key(|(depth, _)| *depth)
        .map(|(_, m)| m)
}
