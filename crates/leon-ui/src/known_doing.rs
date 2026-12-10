//! "Retire" and "Undo" under way (PW-14, PW-20): from the click until the
//! core answers, by a change to what is known or to what was noted, or by
//! a notice saying why not, the action says so and a second click sends
//! nothing, as a button under way does (`Workspace::act`).

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{App, ClickEvent, ElementId, SharedString, Stateful, Window, prelude::*};
use leon_core::{Intent, Snapshot};
use leon_domain::{Noted, NotedId, ProjectId, ProjectWorkspace};

use crate::widgets::text_action;
use crate::workspace::Workspace;

/// An action on what is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Doing {
    /// A file of a Project workspace retired.
    Retire(ProjectId, String),
    /// What a flow noted undone.
    Undo(NotedId),
}

/// The actions sent, and what the snapshot held then.
pub(crate) struct Sent {
    workspaces: Arc<HashMap<ProjectId, ProjectWorkspace>>,
    noted: Arc<Vec<Noted>>,
    flash: Option<u64>,
    doing: Vec<Doing>,
}

impl Sent {
    /// Whether the core answered since: what is known, what was noted or
    /// the notice changed.
    fn answered(&self, s: &Snapshot) -> bool {
        !Arc::ptr_eq(&self.workspaces, &s.workspaces)
            || !Arc::ptr_eq(&self.noted, &s.noted)
            || self.flash != s.flash.as_ref().map(|(id, _)| *id)
    }
}

/// Whether `doing` was sent and the core has not answered yet.
pub(crate) fn under_way(sent: Option<&Sent>, s: &Snapshot, doing: &Doing) -> bool {
    sent.is_some_and(|sent| !sent.answered(s) && sent.doing.contains(doing))
}

/// Keeps `doing` as sent now; whether to send it: not when under way.
pub(crate) fn start(sent: &mut Option<Sent>, s: &Snapshot, doing: Doing) -> bool {
    match sent {
        Some(kept) if !kept.answered(s) => {
            if kept.doing.contains(&doing) {
                return false;
            }
            kept.doing.push(doing);
        }
        _ => {
            *sent = Some(Sent {
                workspaces: Arc::clone(&s.workspaces),
                noted: Arc::clone(&s.noted),
                flash: s.flash.as_ref().map(|(id, _)| *id),
                doing: vec![doing],
            });
        }
    }
    true
}

impl Workspace {
    /// Sends `intent` for `doing`, unless it is under way.
    pub(crate) fn send_doing(&mut self, doing: Doing, intent: Intent) {
        if start(&mut self.members.sent, &self.snapshot, doing) {
            self.core.send(intent);
        }
    }

    /// The text action `label` for `doing`; while it is under way, `busy`
    /// at 60 %, its click doing nothing. Its click is its own, not its
    /// row's.
    pub(crate) fn doing_action(
        &self,
        id: impl Into<ElementId>,
        (label, busy): (&'static str, &'static str),
        doing: &Doing,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Stateful<gpui::Div> {
        if under_way(self.members.sent.as_ref(), &self.snapshot, doing) {
            return text_action(id, SharedString::from(busy), |_, _, cx| {
                cx.stop_propagation();
            })
            .opacity(0.6);
        }
        text_action(id, label, on_click)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Arc;

    use leon_core::Snapshot;
    use leon_domain::{NotedId, ProjectId};

    use super::{Doing, start, under_way};

    /// A second click sends nothing until the core answers: by what is
    /// known, by what was noted, or by a notice; then it sends again.
    #[test]
    fn a_retire_or_undo_under_way_is_sent_once() {
        let retire = Doing::Retire(ProjectId(1), "lessons/a.md".into());
        let undo = Doing::Undo(NotedId(2));
        let answers: [fn(&mut Snapshot); 3] = [
            |s| s.workspaces = Arc::new(HashMap::new()),
            |s| s.noted = Arc::new(Vec::new()),
            |s| s.flash = Some((1, "Could not retire lessons/a.md".into())),
        ];
        for answer in answers {
            let (mut s, mut sent) = (Snapshot::default(), None);
            assert!(start(&mut sent, &s, retire.clone()));
            assert!(!start(&mut sent, &s, retire.clone()));
            assert!(start(&mut sent, &s, undo.clone()));
            assert!(!start(&mut sent, &s, undo.clone()));
            assert!(under_way(sent.as_ref(), &s, &retire));
            answer(&mut s);
            assert!(!under_way(sent.as_ref(), &s, &retire));
            assert!(!under_way(sent.as_ref(), &s, &undo));
            assert!(start(&mut sent, &s, retire.clone()));
        }
    }
}
