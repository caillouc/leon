//! What waits for a conversation's turn to end — the user's queued message
//! (CONV-19), other agents' messages (FLOW-1) — saved at each change so a
//! restart loses none of it (I30), and sent once the turn ends.

use std::sync::Arc;

use leon_domain::ConversationId;

use crate::app::{Core, blocking};
use crate::ports::{Image, PortError, WaitingFor};

impl Core {
    /// Attachments are saved before a message can enter the durable queue.
    pub(crate) fn queue(
        &mut self,
        id: ConversationId,
        at: Option<usize>,
        text: &str,
        files: Vec<std::path::PathBuf>,
    ) -> Result<(), PortError> {
        let Some(s) = self.state.conversations.get_mut(&id) else {
            return Err(PortError::new("queuing a message", "conversation removed"));
        };
        let at = at.map_or(s.queued.len(), |at| at.min(s.queued.len()));
        s.queued.insert(at, (text.trim().to_owned(), files));
        if let Err(error) = self.persist_waiting(id) {
            if let Some(s) = self.state.conversations.get_mut(&id) {
                s.queued.remove(at);
            }
            return Err(error);
        }
        Ok(())
    }

    /// Check saved attachments before removing anything from the queue. A
    /// missing file after restart leaves the message available for editing,
    /// and lets other agents' messages go meanwhile (FLOW-1).
    pub(crate) fn send_next(&mut self, id: ConversationId) {
        // Stopped by the user: it all waits for the user's next message.
        let Some(s) = self
            .state
            .conversations
            .get(&id)
            .filter(|s| !s.conversation.stopped)
        else {
            return;
        };
        if !s.queued.is_empty() {
            let images = s
                .queued
                .iter()
                .flat_map(|(_, files)| files.iter().cloned().map(Image::File))
                .collect::<Vec<_>>();
            match self.save_images(id, &images) {
                Ok(files) => return self.send_queued(id, files),
                Err(error) => self.flash(format!("Message still queued. {error}")),
            }
        }
        let Some(w) = self
            .state
            .conversations
            .get_mut(&id)
            .and_then(|s| s.inbox.pop_front())
        else {
            return;
        };
        if let Err(error) = self.persist_waiting(id) {
            if let Some(s) = self.state.conversations.get_mut(&id) {
                s.inbox.push_front(w);
            }
            self.flash(error.to_string());
            return;
        }
        self.message(w.from, id, w.text, w.sent);
    }

    /// Sends the user's queued messages as one, with their saved `files`.
    fn send_queued(&mut self, id: ConversationId, files: Vec<std::path::PathBuf>) {
        let Some(s) = self.state.conversations.get_mut(&id) else {
            return;
        };
        let queued = std::mem::take(&mut s.queued);
        if let Err(error) = self.persist_waiting(id) {
            if let Some(s) = self.state.conversations.get_mut(&id) {
                s.queued = queued;
            }
            self.flash(error.to_string());
            return;
        }
        let texts = queued.into_iter().map(|(text, _)| text).collect::<Vec<_>>();
        self.send_saved(id, &texts.join("\n\n"), files);
    }

    pub(crate) fn save_waiting(&mut self, id: ConversationId) {
        if let Err(error) = self.persist_waiting(id) {
            self.flash(error.to_string());
        }
    }

    fn persist_waiting(&self, id: ConversationId) -> Result<(), PortError> {
        let Some(s) = self.state.conversations.get(&id) else {
            return Ok(());
        };
        let waiting = WaitingFor {
            queued: s.queued.clone(),
            inbox: s.inbox.iter().cloned().collect(),
        };
        blocking(|| self.ports.storage.save_waiting(id, &waiting))
    }

    /// At startup: each conversation gets back what waited for it.
    pub(crate) fn load_waiting(&mut self) {
        let storage = Arc::clone(&self.ports.storage);
        let saved = Self::report(blocking(|| storage.waiting())).unwrap_or_default();
        for (id, waiting) in saved {
            let Some(s) = self.state.conversations.get_mut(&id) else {
                continue;
            };
            s.queued = waiting.queued;
            s.inbox = waiting.inbox.into();
        }
    }

    /// Once Leon is back with the CLIs still working: a conversation idle
    /// by then gets what waits for it; one in a turn, when it ends.
    pub(crate) fn send_waiting(&mut self) {
        let idle: Vec<ConversationId> = self
            .state
            .conversations
            .values()
            .filter(|s| crate::agents::ready(s.status))
            .filter(|s| !s.queued.is_empty() || !s.inbox.is_empty())
            .map(|s| s.conversation.id)
            .collect();
        for id in idle {
            self.send_next(id);
        }
    }

    /// "Stopped by you", and what still works for the conversation: those
    /// answers wait with the rest (CONV-6, FLOW-1).
    pub(crate) fn stopped_note(&self, id: ConversationId) -> String {
        let mut names: Vec<String> = self
            .state
            .waiting_for(id)
            .into_iter()
            .map(|c| self.state.conversation_name(c))
            .collect();
        names.sort();
        let Some(last) = names.pop() else {
            return "Stopped by you".to_owned();
        };
        if names.is_empty() {
            format!("Stopped by you. {last} is still working: its answer will wait.")
        } else {
            format!(
                "Stopped by you. {} and {last} are still working: their answers will wait.",
                names.join(", ")
            )
        }
    }
}
