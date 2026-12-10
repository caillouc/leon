//! What the agents of a Project workspace flow note with `remember`
//! (PW-13), kept at once in the Project workspace's folder through the
//! file port, never with git (PW-14, I41); what each flow noted, kept in
//! the store, and "Undo".

use std::path::Path;
use std::sync::Arc;

use leon_domain::{
    Day, FlowId, Keep, Note, NoteKind, Noted, NotedId, Project, fact_profile, remove_learned,
};

use crate::app::{Core, blocking};
use crate::ports::PortError;

impl Core {
    /// Reads what every flow noted (startup).
    pub(crate) fn load_noted(&mut self) {
        let storage = Arc::clone(&self.ports.storage);
        self.state.noted = Arc::new(Self::report(blocking(|| storage.noted())).unwrap_or_default());
    }

    /// The project of flow `flow`, when it is a Project workspace.
    pub(crate) fn workspace_of(&self, flow: FlowId) -> Option<Project> {
        let project = self.state.flows.iter().find(|f| f.id == flow)?.project;
        if !self.state.workspaces.contains_key(&project) {
            return None;
        }
        self.state.project(project).cloned()
    }

    /// Keeps what an agent of flow `flow` noted (PW-13, PW-14): says where,
    /// or why it is not kept.
    pub(crate) fn remember(&mut self, flow: FlowId, note: &Note) -> Result<String, String> {
        let project = self
            .workspace_of(flow)
            .ok_or("Not kept: this flow is not one of a Project workspace.")?;
        // Read again: agents may have written what it knows since.
        self.read_workspaces_now(std::slice::from_ref(&project));
        let w = self
            .state
            .workspaces
            .get(&project.id)
            .ok_or("Not kept: the Project workspace's file cannot be read.")?;
        // The file a line goes into, read byte for byte: the skill's, or a
        // fact's profile.
        let target = match &note.skill {
            Some(name) => self.skill(&project.path, name)?,
            None => match fact_profile(note, w) {
                Some(profile) => {
                    let files = Arc::clone(&self.ports.workspace_files);
                    let text = blocking(|| files.read_text(&project.path, &profile.file))
                        .map_err(|e| format!("Not kept: {e}"))?;
                    Some((profile.file.clone(), text))
                }
                None => None,
            },
        };
        let title = self
            .state
            .flows
            .iter()
            .find(|f| f.id == flow)
            .map_or_default(|f| f.title.clone());
        let now = self.now_ms();
        let kept = leon_domain::keep(
            note,
            w,
            target
                .as_ref()
                .map(|(file, text)| (file.as_str(), text.as_str())),
            (&title, Day::from_unix_ms(now)),
        )?;
        let files = Arc::clone(&self.ports.workspace_files);
        blocking(|| match &kept {
            Keep::New(item) => files.write_item(&project.path, item),
            Keep::Line { file, text, .. } => files.write_text(&project.path, file, text),
        })
        .map_err(|e| format!("Not kept: {e}"))?;
        let storage = Arc::clone(&self.ports.storage);
        let noted = Noted::of(flow, note, &kept, now);
        match blocking(|| storage.add_noted(noted)) {
            Ok(noted) => Arc::make_mut(&mut self.state.noted).push(noted),
            // The file is kept; only its "Undo" is missing.
            Err(error) => tracing::error!(flow = flow.0, %error, "keeping what was noted"),
        }
        // Kept as written: the folder is not read again (a skill's file is
        // no item, and not kept).
        match &kept {
            Keep::New(item) => self.known_changed(project.id, &item.file, Some(&item.render())),
            Keep::Line { file, text, .. } => self.known_changed(project.id, file, Some(text)),
        }
        let (file, line) = kept.place();
        let place = if line.is_some() {
            format!("under \"Learned\" in {file}")
        } else {
            file.to_owned()
        };
        let given = match (note.kind, &kept) {
            (NoteKind::Lesson, Keep::New(_)) => " Later conversations are given it.",
            (NoteKind::Lesson, _) => " Agents read it with the skill.",
            _ => "",
        };
        Ok(format!(
            "Kept {place}.{given} The user sees it under \"Learned\" in the flow's Info, and can \
             undo it."
        ))
    }

    /// Skill `name` of the Project workspace in `folder`: its file, from
    /// the folder, and its text; `None` when it has no such skill.
    fn skill(&self, folder: &Path, name: &str) -> Result<Option<(String, String)>, String> {
        let (catalog, files) = (
            Arc::clone(&self.ports.catalog),
            Arc::clone(&self.ports.workspace_files),
        );
        let file = blocking(|| catalog.skills(folder))
            .into_iter()
            .filter(|s| s.name == name)
            .find_map(|s| {
                let inside = s.file.strip_prefix(folder).ok()?;
                Some(
                    inside
                        .components()
                        .map(|c| c.as_os_str().to_string_lossy())
                        .collect::<Vec<_>>()
                        .join("/"),
                )
            });
        let Some(file) = file else {
            return Ok(None);
        };
        let text =
            blocking(|| files.read_text(folder, &file)).map_err(|e| format!("Not kept: {e}"))?;
        Ok(Some((file, text)))
    }

    /// The user undoes what a flow noted (PW-14): its file, or the line
    /// added, is removed while still as Leon wrote it, and the store says
    /// it was undone; changed since, it is left for the user to edit.
    pub(crate) fn undo_noted(&mut self, id: NotedId) {
        let Some(noted) = self
            .state
            .noted
            .iter()
            .find(|n| n.id == id && !n.undone)
            .cloned()
        else {
            return;
        };
        let Some(project) = self.workspace_of(noted.flow) else {
            self.flash(format!(
                "Could not undo \"{}\": its flow is no longer in a Project workspace",
                noted.line
            ));
            return;
        };
        let now = match self.remove_noted(&project, &noted) {
            Ok(Undone::Now(now)) => now,
            Ok(Undone::Changed) => {
                self.flash(format!(
                    "Could not undo \"{}\": changed since it was noted: edit {} by hand",
                    noted.line, noted.file
                ));
                return;
            }
            Err(error) => {
                self.flash(format!("Could not undo \"{}\": {error}", noted.line));
                return;
            }
        };
        let storage = Arc::clone(&self.ports.storage);
        if let Err(error) = blocking(|| storage.set_undone(id)) {
            // Its file or line is gone: What is known says so; the row stays,
            // and the user is told why.
            self.flash(format!(
                "Could not undo \"{}\": its {} was removed, but Leon could not keep that it \
                 was undone: {error}",
                noted.line, noted.file
            ));
            self.known_changed(project.id, &noted.file, now.as_deref());
            return;
        }
        for n in Arc::make_mut(&mut self.state.noted)
            .iter_mut()
            .filter(|n| n.id == id)
        {
            n.undone = true;
        }
        self.known_changed(project.id, &noted.file, now.as_deref());
    }

    /// The user edits what a flow noted (PW-14): its file's line and
    /// detail, or the words of the line it added, rewritten while still as
    /// Leon kept it; the store follows, so the lists and Undo have it, and
    /// so do later conversations. `item_saved` says whether it was saved.
    pub(crate) fn edit_noted(&mut self, id: NotedId, body: &str) {
        let result = self.save_noted(id, body);
        self.state.item_saved = (self.state.item_saved.0 + 1, result.err());
    }

    /// Writes `body` in place of what `id` kept; why not, naming it.
    fn save_noted(&mut self, id: NotedId, body: &str) -> Result<(), String> {
        let noted = self
            .state
            .noted
            .iter()
            .find(|n| n.id == id && !n.undone)
            .cloned()
            .ok_or("Could not save it: it is no longer kept")?;
        let fail =
            |why: &dyn std::fmt::Display| format!("Could not save \"{}\": {why}", noted.line);
        let project = self
            .workspace_of(noted.flow)
            .ok_or_else(|| fail(&"its flow is no longer in a Project workspace"))?;
        let (folder, files) = (
            project.path.as_path(),
            Arc::clone(&self.ports.workspace_files),
        );
        let now = blocking(|| files.read_text(folder, &noted.file)).map_err(|e| fail(&e))?;
        let (edited, text) = noted.edited(&now, body).map_err(|e| fail(&e))?;
        blocking(|| files.write_text(folder, &noted.file, &text)).map_err(|e| fail(&e))?;
        let storage = Arc::clone(&self.ports.storage);
        if let Err(error) = blocking(|| storage.update_noted(&edited)) {
            // The store keeps the old text, so the file does too: else the
            // list, Undo and a later edit would no longer find it.
            let restored = blocking(|| files.write_text(folder, &noted.file, &now));
            return Err(match restored {
                Ok(()) => fail(&error),
                Err(again) => {
                    self.read_workspaces_now(std::slice::from_ref(&project));
                    fail(&format!(
                        "{error}; {} could not be put back: {again}",
                        noted.file
                    ))
                }
            });
        }
        if let Some(kept) = Arc::make_mut(&mut self.state.noted)
            .iter_mut()
            .find(|n| n.id == id)
        {
            *kept = edited;
        }
        self.known_changed(project.id, &noted.file, Some(&text));
        Ok(())
    }

    /// Removes what `noted` wrote in Project workspace `project`, read
    /// again now: its file while it is as Leon wrote it, or its line while
    /// the file has it; nothing when its file of what it knows is gone
    /// (merged away by Tidy, deleted by hand).
    fn remove_noted(&self, project: &Project, noted: &Noted) -> Result<Undone, PortError> {
        let folder = project.path.as_path();
        let files = Arc::clone(&self.ports.workspace_files);
        blocking(|| {
            let w = files.read(folder).and_then(Result::ok);
            // Its own file or a profile; a skill's file is not one of them.
            let known = noted.written.is_none() || noted.kind == NoteKind::Fact;
            if known && w.as_ref().is_some_and(|w| w.file(&noted.file).is_none()) {
                return Ok(Undone::Now(None));
            }
            let Some(line) = &noted.written else {
                let unchanged = w
                    .and_then(|w| w.items.into_iter().find(|i| i.file == noted.file))
                    .is_some_and(|item| noted.unchanged(&item));
                if !unchanged {
                    return Ok(Undone::Changed);
                }
                files.remove_item(folder, &noted.file)?;
                return Ok(Undone::Now(None));
            };
            let text = files.read_text(folder, &noted.file)?;
            match remove_learned(&text, line) {
                Some(text) => files
                    .write_text(folder, &noted.file, &text)
                    .map(|()| Undone::Now(Some(text))),
                None => Ok(Undone::Changed),
            }
        })
    }
}

/// What Undo found of what a flow noted.
enum Undone {
    /// It changed since: nothing was removed.
    Changed,
    /// Removed: its file's text now, `None` when the file is gone.
    Now(Option<String>),
}
