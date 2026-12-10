//! What a Project workspace knows, read and edited file by file by the
//! user (PW-20): a file read whole for the item dialog and saved whole
//! only while it is as opened and Leon can read it; an item retired, or a
//! file deleted, only while it is as listed. What was written is kept
//! after each without reading the folder again (`known_changed`), so its
//! page, the map and its budget follow. Through the file port, never with
//! git (D4).

use std::path::Path;
use std::sync::Arc;

use leon_domain::{Item, NotedId, Project, ProjectId, Unreadable, may_save, retired};

use crate::KnownText;
use crate::app::{Core, blocking};
use crate::ports::WorkspaceFiles;

/// Why nothing is done: the project is no Project workspace any more.
const GONE: &str = "it is no longer in a Project workspace";

impl Core {
    /// Project `id`, while it is a Project workspace.
    fn known_project(&self, id: ProjectId) -> Option<Project> {
        if !self.state.workspaces.contains_key(&id) {
            return None;
        }
        self.state.project(id).cloned()
    }

    /// The user opens file `file` of Project workspace `id` (PW-20): read
    /// whole for the item dialog; why not, in a flash, the answer naming
    /// the file without its text.
    pub(crate) fn open_known(&mut self, id: ProjectId, file: String) {
        let gone = || GONE.to_owned();
        let read = self.known_project(id).ok_or_else(gone).and_then(|p| {
            let files = Arc::clone(&self.ports.workspace_files);
            blocking(|| files.read_text(&p.path, &file)).map_err(|e| e.to_string())
        });
        let text = read
            .map_err(|why| self.flash(format!("Could not open {file}: {why}")))
            .ok();
        let opened = KnownText {
            workspace: id,
            file,
            text,
        };
        self.state.known_text = (self.state.known_text.0 + 1, Some(Arc::new(opened)));
    }

    /// The user saves `text` whole in file `file` of Project workspace
    /// `id`, `opened` when it was opened (PW-20); `item_saved` says
    /// whether it was, else why.
    pub(crate) fn save_known(&mut self, id: ProjectId, file: &str, (opened, text): (&str, &str)) {
        let result = self
            .write_known(id, file, (opened, text))
            .map_err(|why| format!("Could not save {file}: {why}"));
        self.state.item_saved = (self.state.item_saved.0 + 1, result.err());
    }

    /// Writes `text` in `file` while it is `opened` and readable.
    fn write_known(
        &mut self,
        id: ProjectId,
        file: &str,
        (opened, text): (&str, &str),
    ) -> Result<(), String> {
        let project = self.known_project(id).ok_or(GONE)?;
        let (folder, files) = (
            project.path.as_path(),
            Arc::clone(&self.ports.workspace_files),
        );
        let now = blocking(|| files.read_text(folder, file)).map_err(|e| e.to_string())?;
        may_save(file, (opened, &now), text)?;
        blocking(|| files.write_text(folder, file, text)).map_err(|e| e.to_string())?;
        self.known_changed(id, file, Some(text));
        Ok(())
    }

    /// The user retires `item` of Project workspace `id` (PW-20): its
    /// status becomes `retired`, so it is no longer given (PW-9, PW-10).
    pub(crate) fn retire_known(&mut self, id: ProjectId, item: &Item) {
        let file = item.file.as_str();
        self.change_known(id, file, Ok(item), "retire", |files, folder| {
            let text = files.read_text(folder, file).map_err(|e| e.to_string())?;
            let text = retired(&text).ok_or("it has no header")?;
            files
                .write_text(folder, file, &text)
                .map_err(|e| e.to_string())?;
            Ok(Some(text))
        });
    }

    /// The user deletes a file of Project workspace `id`, confirmed
    /// (PW-20): it is removed, an item or a file Leon cannot read, while
    /// it is as `listed`, byte for byte for the latter. What its flows
    /// noted in it goes from "Learned" (PW-14), as Undo makes it go.
    pub(crate) fn delete_known(&mut self, id: ProjectId, listed: Result<&Item, &Unreadable>) {
        let file = listed.map_or_else(|u| u.file.as_str(), |i| i.file.as_str());
        let deleted = self.change_known(id, file, listed, "delete", |files, folder| {
            files.remove_item(folder, file).map_err(|e| e.to_string())?;
            Ok(None)
        });
        if deleted {
            self.forget_noted(id, file);
        }
    }

    /// What the flows of Project workspace `id` noted in `file`, now
    /// deleted, is marked undone in the store and here, so its rows go
    /// for good.
    fn forget_noted(&mut self, id: ProjectId, file: &str) {
        let flows = &self.state.flows;
        let gone: Vec<NotedId> = self
            .state
            .noted
            .iter()
            .filter(|n| !n.undone && n.file == file)
            .filter(|n| flows.iter().any(|f| f.id == n.flow && f.project == id))
            .map(|n| n.id)
            .collect();
        let storage = Arc::clone(&self.ports.storage);
        for noted in gone {
            if Self::report(blocking(|| storage.set_undone(noted))).is_none() {
                continue;
            }
            for n in Arc::make_mut(&mut self.state.noted)
                .iter_mut()
                .filter(|n| n.id == noted)
            {
                n.undone = true;
            }
        }
    }

    /// Makes `change` to file `file` of Project workspace `id` while it is
    /// still as `listed`, read again now: agents may have written it
    /// since; `change` gives the file's text then, `None` when removed.
    /// Why not, in a flash naming what the user asked (`verb`); whether it
    /// was made.
    fn change_known(
        &mut self,
        id: ProjectId,
        file: &str,
        listed: Result<&Item, &Unreadable>,
        verb: &str,
        change: impl FnOnce(&dyn WorkspaceFiles, &Path) -> Result<Option<String>, String>,
    ) -> bool {
        let gone = || GONE.to_owned();
        let result = self.known_project(id).ok_or_else(gone).and_then(|project| {
            self.read_workspaces_now(std::slice::from_ref(&project));
            match self.state.workspaces.get(&id).and_then(|w| w.file(file)) {
                Some(now) if now == listed => {}
                Some(_) => return Err("it changed since it was listed".to_owned()),
                None => return Err("it is no longer there".to_owned()),
            }
            let files = Arc::clone(&self.ports.workspace_files);
            let now = blocking(|| change(&*files, &project.path))?;
            self.known_changed(id, file, now.as_deref());
            Ok(())
        });
        if let Err(why) = &result {
            self.flash(format!("Could not {verb} {file}: {why}"));
        }
        result.is_ok()
    }
}
