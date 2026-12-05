//! A project's flow stats (USE-2), read from the store: every transcript
//! counts, loaded or not, and "Copy stats" and `leon stats` give the same
//! text.

use std::sync::Arc;

use leon_domain::{FlowStats, ProjectId};

use crate::app::Core;
use crate::ports::{PortError, Storage};
use crate::repo::Internal;

/// The header, then one line per flow of `project`, oldest first.
pub fn project_stats(storage: &dyn Storage, project: ProjectId) -> Result<String, PortError> {
    let conversations = storage.list_conversations()?;
    let mut flows: Vec<_> = storage
        .list_flows()?
        .into_iter()
        .filter(|f| f.project == project)
        .collect();
    flows.sort_by_key(|f| f.id);
    let mut stats = Vec::with_capacity(flows.len());
    for flow in &flows {
        let mut line = FlowStats::new(&flow.title);
        for c in conversations.iter().filter(|c| c.flow == flow.id) {
            line.add(c.settings.backend, &storage.entries(c.id)?);
        }
        stats.push(line);
    }
    Ok(leon_domain::stats_text(&stats))
}

impl Core {
    /// Reads `project`'s stats in the background, for the clipboard.
    pub(crate) fn copy_stats(&self, project: ProjectId) {
        let (storage, tx) = (Arc::clone(&self.ports.storage), self.internal_tx.clone());
        crate::jobs::spawn(move || {
            let stats = project_stats(&*storage, project).map_err(|e| e.to_string());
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
}
