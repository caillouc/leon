//! Agents working together (FLOW-1, FLOW-2, P15): tool calls from the app's
//! MCP server, messages between conversations, answers sent back to the
//! conversation that asked.

use std::path::PathBuf;

use leon_domain::{ConversationId, Entry, FlowId, Status};

use crate::app::Core;
use crate::ports::{AppToolCall, AppToolRequest, NewConversation};
use crate::state::{ConversationState, Sent, Waiting};

impl Core {
    /// A call naming a folder runs once the folder is checked (FLOW-1).
    pub(crate) fn on_tool(&mut self, request: AppToolRequest) {
        let dir = crate::folders::named_folder(&request.call).map(|dir| {
            crate::folders::allowed_folder(dir, &self.state.projects).map(|()| dir.to_owned())
        });
        match dir {
            Some(Ok(dir)) => self.check_folder(dir, request),
            Some(Err(error)) => self.run_tool(request, Err(error)),
            None => self.run_tool(request, Ok(())),
        }
    }

    /// Runs a tool call whose folder, if any, was `checked`.
    pub(crate) fn run_tool(&mut self, request: AppToolRequest, checked: Result<(), String>) {
        let AppToolRequest {
            conversation,
            call,
            reply,
        } = request;
        let result = checked.and_then(|()| self.tool(conversation, call));
        if reply.send(result).is_err() {
            tracing::debug!(
                conversation = conversation.0,
                "the agent left before its tool call ended"
            );
        }
    }

    fn tool(&mut self, caller: ConversationId, call: AppToolCall) -> Result<String, String> {
        let flow = self
            .state
            .conversations
            .get(&caller)
            .map(|s| s.conversation.flow)
            .ok_or_else(|| "Leon does not know this conversation.".to_owned())?;
        match call {
            AppToolCall::StartAgent {
                agent,
                prompt,
                working_directory,
                for_user,
                continues,
            } => {
                let sent = if for_user {
                    Sent::ForUser
                } else {
                    Sent::Request
                };
                let continues = continues.map(|name| self.named(flow, &name)).transpose()?;
                self.start_agent(
                    caller,
                    agent.as_deref(),
                    &prompt,
                    working_directory,
                    continues,
                    sent,
                )
            }
            AppToolCall::MessageAgent { conversation, text } => {
                let target = self.named(flow, &conversation)?;
                self.message_agent(caller, flow, target, &text)
            }
            AppToolCall::RenameFlow { title } => {
                let title = title.trim().to_owned();
                if title.is_empty() {
                    return Err("The title is empty.".to_owned());
                }
                self.edit(flow, |c| c.title = title);
                Ok("Renamed the flow.".to_owned())
            }
            AppToolCall::SetWorkingDirectory { path } => {
                let shown = path.display().to_string();
                self.find_working_tree(caller, flow, path, crate::folders::Came::Said);
                Ok(format!("Leon now shows the changes in {shown}."))
            }
            AppToolCall::LinkGithub { url, after } => self.link_github(flow, &url, after),
            AppToolCall::ListGithub => Ok(self.list_github(flow)),
            AppToolCall::AddTodo { when, what } => {
                // An agent's to-do waits for something: a step the user can
                // take now belongs in its answer (TODO-1).
                if when.trim().is_empty() {
                    return Err("`when` is empty: a to-do waits for something (a deploy, a \
                        date, someone's answer). A step the user can take now goes in your \
                        answer, not in a to-do."
                        .to_owned());
                }
                self.add_todo(flow, (&when, &what), Some(caller))
            }
            AppToolCall::ListTodos => Ok(self.list_todos(flow)),
            AppToolCall::MarkTodoDone { todo } => self.agent_todo(flow, todo, false),
            AppToolCall::RemoveTodo { todo } => self.agent_todo(flow, todo, true),
            AppToolCall::Remember(note) => self.remember(flow, &note),
            AppToolCall::AskQuestions(questions) => self.ask_questions(caller, questions),
        }
    }

    /// The conversation of flow `flow` that `name` designates, or an error
    /// for the agent naming the flow's conversations.
    fn named(&self, flow: FlowId, name: &str) -> Result<ConversationId, String> {
        self.state.find_conversation(flow, name).ok_or_else(|| {
            format!(
                "No conversation of this flow is called \"{name}\". Its conversations: {}.",
                self.state.roll_call(flow)
            )
        })
    }

    /// Starts an agent in a new conversation of the caller's flow, carrying
    /// on the work of `continues` when the caller said so (FLOW-1, FLOW-4).
    fn start_agent(
        &mut self,
        caller: ConversationId,
        agent: Option<&str>,
        prompt: &str,
        working_directory: Option<PathBuf>,
        continues: Option<ConversationId>,
        sent: Sent,
    ) -> Result<String, String> {
        if prompt.trim().is_empty() {
            return Err("The prompt is empty.".to_owned());
        }
        let from = self
            .state
            .conversations
            .get(&caller)
            .map(|s| s.conversation.clone())
            .ok_or_else(|| "Leon does not know this conversation.".to_owned())?;
        let flow = from.flow;
        let project = self
            .state
            .flows
            .iter()
            .find(|c| c.id == flow)
            .map(|c| c.project)
            .ok_or_else(|| "This flow no longer exists.".to_owned())?;
        // Without a name, the CLI's own agent, as the user can pick it.
        let model = match agent {
            Some(agent) => self.agent_model(project, agent)?,
            None => None,
        };
        let given = working_directory.is_some();
        let working_dir = working_directory.unwrap_or(from.working_dir);
        let mut settings = from.settings;
        settings.agent = agent.map(ToOwned::to_owned);
        // Its file's model picks its CLI (EXT-6); else the caller's (I7).
        if let Some(next) = crate::settings_for_agent(
            &settings,
            model.as_deref(),
            &self.state.settings.cli_order,
            &self.state.options,
        ) {
            settings = next;
        }
        let new = NewConversation {
            flow,
            started_by: Some(caller),
            continues,
            settings,
            working_dir,
        };
        let id = self.add_conversation(&new).map_err(|e| e.to_string())?;
        // Started in a folder of its own: the folder joins the flow at once.
        if given {
            self.find_working_tree(
                id,
                flow,
                new.working_dir.clone(),
                crate::folders::Came::Started,
            );
        }
        self.message(caller, id, prompt.to_owned(), sent);
        let name = self.state.conversation_name(id);
        if sent == Sent::ForUser {
            return Ok(format!(
                "Started {name} (conversation {n}) for the user: its answers go to the user, \
                 who reviews and continues it; nothing comes back here. The flow's \
                 conversations: {all}.",
                n = id.0,
                all = self.state.roll_call(flow)
            ));
        }
        Ok(format!(
            "Started {name} (conversation {n}). Its answer will arrive here as a new message \
             starting with [From {name} · conversation {n}]. For follow-ups, use message_agent \
             with conversation \"{name}\" or {n}. The flow's conversations: {all}.",
            n = id.0,
            all = self.state.roll_call(flow)
        ))
    }

    /// The model the agent file named `agent` of project `project` picks,
    /// or why there is no such file.
    fn agent_model(
        &self,
        project: leon_domain::ProjectId,
        agent: &str,
    ) -> Result<Option<String>, String> {
        let list = self
            .state
            .agents
            .get(&project)
            .map_or(&[][..], Vec::as_slice);
        if let Some(file) = list.iter().find(|a| a.name == agent) {
            return Ok(file.model.clone());
        }
        let names: Vec<&str> = list.iter().map(|a| a.name.as_str()).collect();
        let without = "or leave `agent` out to start the CLI's own agent, without an agent file";
        Err(if names.is_empty() {
            format!("No agent named \"{agent}\": this project has no agent files; {without}.")
        } else {
            format!(
                "No agent named \"{agent}\". Agents: {}; {without}.",
                names.join(", ")
            )
        })
    }

    fn message_agent(
        &mut self,
        caller: ConversationId,
        flow: FlowId,
        target: ConversationId,
        text: &str,
    ) -> Result<String, String> {
        if target == caller {
            return Err("A conversation cannot message itself.".to_owned());
        }
        if text.trim().is_empty() {
            return Err("The message is empty.".to_owned());
        }
        let (busy, stopped) = self
            .state
            .conversations
            .get(&target)
            .filter(|s| s.conversation.flow == flow)
            .map(|s| (!ready(s.status), s.conversation.stopped))
            .ok_or_else(|| format!("Conversation {} is not in this flow.", target.0))?;
        let name = self.state.conversation_name(target);
        self.message(caller, target, text.to_owned(), Sent::Request);
        Ok(if stopped {
            format!(
                "{name} (conversation {}) was stopped by the user: your message waits until \
                 the user writes to it. Do not wait for its answer.",
                target.0
            )
        } else if busy {
            format!(
                "{name} (conversation {}) is busy: your message is sent when it finishes. \
                 Its answer will arrive here as a new message.",
                target.0
            )
        } else {
            format!(
                "Sent to {name} (conversation {}). Its answer will arrive here as a new message.",
                target.0
            )
        })
    }

    /// Sends `text` from conversation `from` to conversation `to`: now if `to` is ready,
    /// else after its current turn. For a request, `to`'s answer goes back to
    /// `from`.
    pub(crate) fn message(
        &mut self,
        from: ConversationId,
        to: ConversationId,
        text: String,
        sent: Sent,
    ) {
        let name = self.state.conversation_name(from);
        let header = match sent {
            Sent::ForUser => format!(
                "[From {name} · conversation {} · for the user: your answers go to the user, \
                 who reviews and continues this conversation, not back to {name}]",
                from.0
            ),
            Sent::Request | Sent::Answer => format!("[From {name} · conversation {}]", from.0),
        };
        let Some(s) = self.state.conversations.get_mut(&to) else {
            return;
        };
        if !ready(s.status) || s.conversation.stopped {
            s.inbox.push_back(Waiting { from, text, sent });
            self.save_waiting(to);
            return;
        }
        if sent == Sent::Request {
            s.reply_to = Some(from);
        }
        let message = format!("{header}\n\n{text}");
        let entry = match sent {
            Sent::Request | Sent::Answer => Entry::FromAgent {
                from,
                text,
                answer: sent == Sent::Answer,
            },
            Sent::ForUser => Entry::ForYou { from, text },
        };
        if !self.deliver(to, entry, &message) {
            // The CLI could not start: the asker gets the error as the answer.
            self.after_turn(to, true);
        }
    }

    /// After a turn: the answer goes back to the conversation that asked —
    /// also for a turn its CLI started by itself — then the next waiting
    /// message is sent. `true` when the answer went to another
    /// conversation rather than to the user.
    pub(crate) fn after_turn(&mut self, id: ConversationId, failed: bool) -> bool {
        let Some(s) = self.state.conversations.get_mut(&id) else {
            return false;
        };
        // The asker waiting for this turn, else the one whose request it
        // works on: a turn its CLI started by itself answers there too.
        let reply_to = s.reply_to.take().or_else(|| works_for(s));
        let answer = reply_to.map(|_| last_answer(s, failed));
        if let (Some(to), Some(answer)) = (reply_to, answer) {
            self.message(id, to, answer, Sent::Answer);
        }
        // The user's waiting message first, then other agents' (CONV-19).
        self.send_next(id);
        reply_to.is_some()
    }

    /// Conversation `id`'s work goes on: it already reads its next message,
    /// or an agent it asked has not answered yet.
    pub(crate) fn goes_on(&self, id: ConversationId) -> bool {
        self.state
            .conversations
            .get(&id)
            .is_some_and(|s| s.status == Status::Running)
            || !self.state.waiting_for(id).is_empty()
    }
}

/// The conversation whose request `s` works on, by its transcript
/// ([`leon_domain::answers_to`]); `None` when it works for the user.
pub(crate) fn works_for(s: &ConversationState) -> Option<ConversationId> {
    s.transcript.as_ref().map_or_default(|t| {
        t.entries
            .iter()
            .fold(None, |to, e| leon_domain::answers_to(to, &e.entry))
    })
}

/// A conversation can take a message now: it is not in a turn.
pub(crate) fn ready(status: Status) -> bool {
    matches!(status, Status::Idle | Status::Error)
}

/// The answer of the turn that just ended: its agent messages since the
/// last message it received or its previous turn's end (a turn its CLI
/// started by itself), plus its error when it failed. Stopped by the
/// user, it says so first: the asker must not take it as finished (CONV-6).
fn last_answer(s: &ConversationState, failed: bool) -> String {
    let entries = s
        .transcript
        .as_ref()
        .map_or_default(|t| t.entries.as_slice());
    // This turn's own end is already recorded: the turn before it ends
    // further up.
    let entries = match entries.split_last() {
        Some((last, before)) if matches!(last.entry, Entry::TurnEnd { .. }) => before,
        _ => entries,
    };
    let start = entries
        .iter()
        .rposition(|e| {
            matches!(
                e.entry,
                Entry::User { .. }
                    | Entry::FromAgent { .. }
                    | Entry::ForYou { .. }
                    | Entry::TurnEnd { .. }
            )
        })
        .map_or(0, |i| i + 1);
    let mut parts: Vec<&str> = Vec::new();
    let mut stopped = false;
    for e in &entries[start..] {
        match &e.entry {
            Entry::Agent { text } => parts.push(text),
            Entry::Error { text } if failed => parts.push(text),
            Entry::Stopped { .. } => stopped = true,
            _ => {}
        }
    }
    match (parts.is_empty(), failed) {
        (true, _) if stopped => "The user stopped it before it wrote an answer.".to_owned(),
        (false, _) if stopped => format!(
            "The user stopped it before it finished.\n\n{}",
            parts.join("\n\n")
        ),
        (true, true) => "It stopped with an error before answering.".to_owned(),
        (true, false) => "It finished without a written answer.".to_owned(),
        (false, true) => format!("It stopped with an error.\n\n{}", parts.join("\n\n")),
        (false, false) => parts.join("\n\n"),
    }
}
