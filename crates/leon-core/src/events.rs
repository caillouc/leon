//! How a CLI event changes an conversation.

use leon_domain::{ConversationId, Entry, Status};

use crate::app::Core;
use crate::ports::BackendEvent;
use crate::snapshot::Question;

pub(crate) fn apply(core: &mut Core, id: ConversationId, event: BackendEvent) {
    match event {
        BackendEvent::Ready { cli_session } => {
            if let Some(s) = core.state_mut().conversations.get_mut(&id) {
                s.conversation.cli_session = Some(cli_session);
            }
            core.save_conversation(id);
        }
        BackendEvent::Models(models) => core.session_models(id, models),
        BackendEvent::TextDelta(delta) => {
            if let Some(t) = core
                .state_mut()
                .conversations
                .get_mut(&id)
                .and_then(|s| s.transcript.as_mut())
            {
                t.partial.get_or_insert_with(String::new).push_str(&delta);
            }
        }
        BackendEvent::Text(text) => {
            if let Some(t) = core
                .state_mut()
                .conversations
                .get_mut(&id)
                .and_then(|s| s.transcript.as_mut())
            {
                t.partial = None;
            }
            core.record_entry(id, Entry::Agent { text });
        }
        BackendEvent::Tool {
            id: tool,
            name,
            detail,
            purpose,
        } => tool_started(core, id, tool, (name, detail, purpose)),
        BackendEvent::FilesChanged(paths) => core.files_changed(id, &paths),
        BackendEvent::ToolDone {
            id: tool,
            output,
            failed,
        } => tool_done(core, id, &tool, output, failed),
        BackendEvent::Notice(text) => {
            core.record_entry(id, Entry::Notice { text });
        }
        BackendEvent::Suggestion(text) => {
            if let Some(s) = core.state_mut().conversations.get_mut(&id)
                && !s.suggestions.contains(&text)
            {
                s.suggestions.push(text);
            }
        }
        BackendEvent::Plan(steps) => {
            if let Some(s) = core.state_mut().conversations.get_mut(&id) {
                s.plan = steps;
            }
        }
        BackendEvent::Subagents(subagents) => {
            if let Some(s) = core.state_mut().conversations.get_mut(&id) {
                s.subagents = subagents;
            }
        }
        BackendEvent::Question {
            id: question,
            title,
            detail,
            options,
            permission,
        } => asked(
            core,
            id,
            Question {
                id: question,
                title,
                detail,
                options,
                permission,
            },
        ),
        BackendEvent::TurnEnded { stopped, usage } => {
            if stopped {
                // Stopped by the user: what waits for it is held until the
                // user writes to it again (CONV-6).
                core.set_stopped(id, true);
                let text = core.stopped_note(id);
                core.record_entry(id, Entry::Notice { text });
            }
            core.finish_turn(id, usage, None);
            // Its agents may have written what a Project workspace knows.
            core.reread_workspace_of(id);
        }
        BackendEvent::Failed(text) => {
            if let Some(s) = core.state_mut().conversations.get_mut(&id) {
                s.status = Status::Error;
            }
            core.set_failed(id, true);
            core.record_entry(id, Entry::Error { text });
        }
        BackendEvent::Limits { windows, credits } => plan(core, id, (windows, credits)),
    }
}

/// Tool call `tool` starts, with its name, detail and purpose; its output
/// comes later.
fn tool_started(
    core: &mut Core,
    id: ConversationId,
    tool: String,
    (name, detail, purpose): (String, String, Option<String>),
) {
    let entry = Entry::Tool {
        id: tool.clone(),
        name,
        detail,
        purpose,
        output: None,
        failed: false,
    };
    if let Some(index) = core.record_entry(id, entry)
        && let Some(s) = core.state_mut().conversations.get_mut(&id)
    {
        s.pending_tools.insert(tool, index);
    }
}

/// The CLI waits for the user (CONV-9).
fn asked(core: &mut Core, id: ConversationId, question: Question) {
    let Some(s) = core.state_mut().conversations.get_mut(&id) else {
        return;
    };
    s.status = Status::NeedsInput;
    // Asked again (a CLI resending it): it keeps its place.
    match s.questions.iter_mut().find(|q| q.id == question.id) {
        Some(asked) => *asked = question,
        None => s.questions.push(question),
    }
    let flow = s.conversation.flow;
    core.answered(id, flow, crate::app::Why::Question(1));
}

fn tool_done(core: &mut Core, id: ConversationId, tool: &str, output: String, failed: bool) {
    let Some(s) = core.state_mut().conversations.get_mut(&id) else {
        return;
    };
    let Some(index) = s.pending_tools.remove(tool) else {
        return;
    };
    let Some(t) = s.transcript.as_mut() else {
        return;
    };
    let entries = std::sync::Arc::make_mut(&mut t.entries);
    let Some(timed) = entries.get_mut(index) else {
        return;
    };
    if let Entry::Tool {
        output: o,
        failed: f,
        ..
    } = &mut timed.entry
    {
        *o = Some(output);
        *f = failed;
    }
    let done = timed.clone();
    let flow = s.conversation.flow;
    core.save_entry(id, &done);
    if let leon_domain::Entry::Tool { name, .. } = &done.entry
        && matches!(name.as_str(), "Edited" | "Wrote" | "Ran")
    {
        core.refresh_git(flow);
    }
}

/// What conversation `id`'s CLI says of its plan, for that CLI (DOCTOR-2,
/// USE-1).
fn plan(core: &mut Core, id: ConversationId, said: crate::ports::PlanSaid) {
    let backend = core
        .state_mut()
        .conversations
        .get(&id)
        .map(|s| s.conversation.settings.backend);
    if let Some(backend) = backend {
        core.plan_said(backend, said);
    }
}
