//! What the agents of a Project workspace flow note with `remember`
//! (PW-13), kept at once in the Project workspace's folder through the
//! file port, never with git (PW-14, I41); what each flow noted, kept in
//! the store, and "Undo".

use std::path::Path;
use std::sync::Arc;

use leon_domain::{Day, FlowId, Keep, Note, NoteKind, Noted, NotedId, Project, remove_learned};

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
        self.read_workspaces(std::slice::from_ref(&project));
        let w = self
            .state
            .workspaces
            .get(&project.id)
            .ok_or("Not kept: the Project workspace's file cannot be read.")?;
        let skill = match &note.skill {
            Some(name) => self.skill(&project.path, name)?,
            None => None,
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
            skill
                .as_ref()
                .map(|(file, text)| (file.as_str(), text.as_str())),
            (&title, Day::from_unix_ms(now)),
        )?;
        let files = Arc::clone(&self.ports.workspace_files);
        blocking(|| match &kept {
            Keep::New(item) | Keep::Profile { item, .. } => files.write_item(&project.path, item),
            Keep::Skill { file, text, .. } => files.write_skill(&project.path, file, text),
        })
        .map_err(|e| format!("Not kept: {e}"))?;
        let storage = Arc::clone(&self.ports.storage);
        let noted = Noted::of(flow, note, &kept, now);
        match blocking(|| storage.add_noted(noted)) {
            Ok(noted) => Arc::make_mut(&mut self.state.noted).push(noted),
            // The file is kept; only its "Undo" is missing.
            Err(error) => tracing::error!(flow = flow.0, %error, "keeping what was noted"),
        }
        self.read_workspaces(std::slice::from_ref(&project));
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
            blocking(|| files.read_skill(folder, &file)).map_err(|e| format!("Not kept: {e}"))?;
        Ok(Some((file, text)))
    }

    /// The user undoes what a flow noted (PW-14): its file, or the line
    /// added, is removed, and the store says it was undone.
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
        self.read_workspaces(std::slice::from_ref(&project));
        if let Err(error) = self.remove_noted(&project, &noted) {
            self.flash(format!("Could not undo \"{}\": {error}", noted.line));
            return;
        }
        let storage = Arc::clone(&self.ports.storage);
        if Self::report(blocking(|| storage.set_undone(id))).is_none() {
            return;
        }
        for n in Arc::make_mut(&mut self.state.noted)
            .iter_mut()
            .filter(|n| n.id == id)
        {
            n.undone = true;
        }
        self.read_workspaces(std::slice::from_ref(&project));
    }

    /// Removes what `noted` wrote in Project workspace `project`: its
    /// file, or its line, when it is still there.
    fn remove_noted(&self, project: &Project, noted: &Noted) -> Result<(), PortError> {
        let folder = project.path.as_path();
        let files = Arc::clone(&self.ports.workspace_files);
        let Some(line) = &noted.written else {
            return blocking(|| files.remove_item(folder, &noted.file));
        };
        if noted.kind == NoteKind::Fact {
            let profile = self
                .state
                .workspaces
                .get(&project.id)
                .and_then(|w| w.items.iter().find(|i| i.file == noted.file));
            let Some(mut item) = profile.cloned() else {
                return Ok(());
            };
            let Some(detail) = remove_learned(&item.detail, line) else {
                return Ok(());
            };
            item.detail = detail;
            return blocking(|| files.write_item(folder, &item));
        }
        blocking(|| {
            let text = files.read_skill(folder, &noted.file)?;
            match remove_learned(&text, line) {
                Some(text) => files.write_skill(folder, &noted.file, &text),
                None => Ok(()),
            }
        })
    }
}
