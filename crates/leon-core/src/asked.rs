//! Questions an agent asks the user with `ask_questions` (CONV-25): kept with
//! its conversation and saved at each change, so a restart loses none;
//! answered as one message, or skipped.

use std::sync::Arc;

use leon_domain::{AskedQuestion, ConversationId, QuestionAnswer, answers_message};

use crate::app::{Core, blocking};
use crate::ports::PortError;

impl Core {
    /// The agent of `caller` asks the user `questions`, in place of those
    /// still waiting. It does not wait: it ends its turn, and the answers
    /// come in a later message.
    pub(crate) fn ask_questions(
        &mut self,
        caller: ConversationId,
        questions: Vec<AskedQuestion>,
    ) -> Result<String, String> {
        let count = questions.len();
        if count == 0 {
            return Err("`questions` is empty: ask at least one.".to_owned());
        }
        // Working for another agent, it answers to that agent until the
        // user writes to it (FLOW-1).
        if let Some(asker) = self.state.conversations.get(&caller).and_then(|s| {
            s.reply_to
                .or_else(|| crate::agents::works_for(&self.state, caller))
        }) {
            return Err(format!(
                "You work on a request from {}: put your questions in your answer to it. \
                Leon asks the user only once the user writes to you.",
                self.state.conversation_name(asker)
            ));
        }
        self.set_asked(caller, questions)
            .map_err(|error| error.to_string())?;
        Ok(format!(
            "Questions shown: {count}. End your turn now. Answers arrive in a later message."
        ))
    }

    /// Sends the `answers` given as one message, queued when the agent is
    /// answering (CONV-19); once it went, the questions answered leave the
    /// sheet. Not sent (its CLI could not start, the queue not saved), they
    /// all stay.
    pub(crate) fn answer_questions(&mut self, id: ConversationId, answers: &[QuestionAnswer]) {
        let Some(s) = self.state.conversations.get(&id) else {
            return;
        };
        let answered = |q: &AskedQuestion| answers.iter().any(|a| a.answers(q));
        if !s.asked.iter().any(answered) {
            return;
        }
        let message = answers_message(&s.asked, answers);
        let left = s.asked.iter().filter(|q| !answered(q)).cloned().collect();
        // At the queue's end, after the messages already waiting (CONV-19).
        match self.send_at(id, &message, &[], None) {
            Ok(true) => {}
            // The transcript says why.
            Ok(false) => return,
            Err(error) => {
                // The queue was not saved. Keep the draft only on the sheet.
                if let Some(s) = self.state.conversations.get_mut(&id) {
                    s.queued.pop();
                }
                return self.not_saved(id, "send the answers to", &error);
            }
        }
        if let Err(error) = self.set_asked(id, left) {
            let name = self.state.conversation_name(id);
            self.flash(format!(
                "Answers already sent or queued for {name}. Could not clear the sheet: {error}"
            ));
        }
    }

    /// "Skip the rest": the questions still waiting go.
    pub(crate) fn skip_questions(&mut self, id: ConversationId, shown: &[AskedQuestion]) {
        if self
            .state
            .conversations
            .get(&id)
            .is_none_or(|s| s.asked.as_ref() != shown)
        {
            return;
        }
        if let Err(error) = self.set_asked(id, Vec::new()) {
            self.not_saved(id, "skip", &error);
        }
    }

    /// Says which conversation's questions could not be changed, and why.
    fn not_saved(&mut self, id: ConversationId, what: &str, error: &PortError) {
        let name = self.state.conversation_name(id);
        self.flash(format!("Could not {what} {name}'s questions: {error}"));
    }

    /// Puts `asked` in place of conversation `id`'s questions once saved.
    fn set_asked(
        &mut self,
        id: ConversationId,
        asked: Vec<AskedQuestion>,
    ) -> Result<(), PortError> {
        if !self.state.conversations.contains_key(&id) {
            return Err(PortError::new(
                "saving the questions",
                "conversation removed",
            ));
        }
        let storage = Arc::clone(&self.ports.storage);
        blocking(|| storage.save_asked(id, &asked))?;
        if let Some(s) = self.state.conversations.get_mut(&id) {
            s.asked = asked.into();
        }
        Ok(())
    }

    /// At startup: each conversation gets back its questions waiting.
    pub(crate) fn load_asked(&mut self) {
        let storage = Arc::clone(&self.ports.storage);
        let saved = Self::report(blocking(|| storage.asked())).unwrap_or_default();
        for (id, asked) in saved {
            if let Some(s) = self.state.conversations.get_mut(&id) {
                s.asked = asked.into();
            }
        }
    }
}
