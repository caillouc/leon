//! A project's flow stats (USE-2), read from the store: every transcript
//! counts, loaded or not, and "Copy stats", `leon stats` and a Project
//! workspace's page (PW-15) read the same figures. In a Project workspace,
//! a flow's map and members visited too (PW-9, PW-12), the members read
//! from its folder and git, and what its agents noted and the user undid
//! (PW-14).

use std::collections::HashMap;
use std::sync::Arc;

use leon_domain::{FlowId, FlowStats, ProjectId};

use crate::app::Core;
use crate::ports::{Git, PortError, Storage, WorkspaceFiles};
use crate::repo::Internal;
use crate::touched::{Touch, Visits};

/// A flow as its stats read it: its id, its figures, and in a Project
/// workspace each member with how far it went there (PW-12).
pub(crate) type FlowRead = (FlowId, FlowStats, Vec<(String, Touch)>);

/// The header, then one line per flow of `project`, oldest first. Blocks:
/// git is read for a Project workspace's flows.
pub fn project_stats(
    storage: &dyn Storage,
    files: &dyn WorkspaceFiles,
    git: &dyn Git,
    project: ProjectId,
) -> Result<String, PortError> {
    let flows: Vec<FlowStats> = flow_stats(storage, files, git, project)?
        .into_iter()
        .map(|(_, stats, _)| stats)
        .collect();
    Ok(leon_domain::stats_text(&flows))
}

/// Each flow of `project`, oldest first, as its stats read it. Blocks: git
/// is read for a Project workspace's flows.
pub(crate) fn flow_stats(
    storage: &dyn Storage,
    files: &dyn WorkspaceFiles,
    git: &dyn Git,
    project: ProjectId,
) -> Result<Vec<FlowRead>, PortError> {
    let conversations = storage.list_conversations()?;
    let noted = storage.noted()?;
    let workspace = storage
        .list_projects()?
        .into_iter()
        .find(|p| p.id == project)
        .and_then(|p| files.read(&p.path)?.ok());
    let bindings = match workspace {
        Some(_) => storage.bindings()?,
        None => Vec::new(),
    };
    let mut flows: Vec<_> = storage
        .list_flows()?
        .into_iter()
        .filter(|f| f.project == project)
        .collect();
    flows.sort_by_key(|f| f.id);
    let mut stats = Vec::with_capacity(flows.len());
    for flow in &flows {
        let mut line = FlowStats::new(&flow.title);
        let of_flow = || conversations.iter().filter(|c| c.flow == flow.id);
        for c in of_flow() {
            line.add(c.settings.backend, &storage.entries(c.id)?);
        }
        line.map = flow.map;
        for n in noted.iter().filter(|n| n.flow == flow.id) {
            line.noted += 1;
            line.undone += usize::from(n.undone);
        }
        let touched = match &workspace {
            Some(w) => {
                let visits = Visits::of(flow, of_flow());
                // While it ran: from its first message to its last activity.
                let during = line.started.map(|since| (since, Some(flow.updated_at)));
                crate::touched::read(git, w, (&bindings, project), &visits, during)
            }
            None => Vec::new(),
        };
        line.members_visited = touched
            .iter()
            .filter(|(_, touch)| *touch != Touch::NotVisited)
            .count();
        stats.push((flow.id, line, touched));
    }
    Ok(stats)
}

impl Core {
    /// Reads `project`'s stats in the background, for the clipboard.
    pub(crate) fn copy_stats(&self, project: ProjectId) {
        let (storage, files, git, tx) = (
            Arc::clone(&self.ports.storage),
            Arc::clone(&self.ports.workspace_files),
            Arc::clone(&self.ports.git),
            self.internal_tx.clone(),
        );
        crate::jobs::spawn(move || {
            let stats =
                project_stats(&*storage, &*files, &*git, project).map_err(|e| e.to_string());
            let _ = tx.send(Internal::Stats(stats));
        });
    }

    /// Hands the stats read to the UI's clipboard, or says why there are none.
    pub(crate) fn stats_read(&mut self, stats: Result<String, String>) {
        match stats {
            Ok(text) => {
                let flows = text.lines().count().saturating_sub(1);
                let s = if flows == 1 { "" } else { "s" };
                self.flash(format!("Copied the stats of {flows} flow{s}"));
                self.state.copy = Some((self.next_flash, text.into()));
            }
            Err(error) => self.flash(format!("Could not read the stats: {error}")),
        }
    }

    /// Reads `project`'s figures in the background, for its Project
    /// workspace's page (PW-15), and with them how far each of its flows
    /// went in the members (PW-12).
    pub(crate) fn read_numbers(&mut self, project: ProjectId) {
        // A running flow's figures end at its last activity; its "Projects
        // touched" is read up to now, so they do not replace it.
        let ended: Vec<FlowId> = (self.state.flows.iter())
            .filter(|f| f.project == project && !self.flow_runs(f.id))
            .map(|f| f.id)
            .collect();
        let mut asked = HashMap::new();
        for id in ended {
            let n = self.state.touched_asked.entry(id).or_default();
            *n += 1;
            asked.insert(id, *n);
        }
        let (storage, files, git, tx) = (
            Arc::clone(&self.ports.storage),
            Arc::clone(&self.ports.workspace_files),
            Arc::clone(&self.ports.git),
            self.internal_tx.clone(),
        );
        crate::jobs::spawn(move || {
            let read = flow_stats(&*storage, &*files, &*git, project).map_err(|e| e.to_string());
            let _ = tx.send(Internal::Numbers(project, asked, read));
        });
    }

    /// `project`'s figures, read: kept for its page, and each flow's
    /// "Projects touched" unless a later reading of it was asked.
    pub(crate) fn numbers_read(
        &mut self,
        project: ProjectId,
        asked: &HashMap<FlowId, u64>,
        read: Result<Vec<FlowRead>, String>,
    ) {
        let numbers = read.map(|flows| {
            flows
                .into_iter()
                .map(|(id, stats, touched)| {
                    if let Some(asked) = asked.get(&id).filter(|_| !touched.is_empty()) {
                        self.touched_read(id, *asked, touched);
                    }
                    stats
                })
                .collect()
        });
        Arc::make_mut(&mut self.state.numbers).insert(project, numbers);
    }
}
