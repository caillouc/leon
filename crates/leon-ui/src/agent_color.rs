//! Each agent's colour, the same in the flow diagram, the right pane and
//! its tabs (FLOW-4, CTX-1).

use gpui::Rgba;
use leon_core::ConversationView;

use crate::theme;

/// The colour of `conversation`'s agent among a flow's `conversations`: one
/// per agent (its CLI's own agent counts as one), in the order the agents
/// first appear, so two agents never share one and every conversation of
/// one agent has its colour.
pub(crate) fn agent_color(
    conversations: &[&ConversationView],
    conversation: &ConversationView,
) -> Rgba {
    let mut agents: Vec<String> = Vec::new();
    for c in conversations {
        let agent = agent_of(c);
        if !agents.contains(&agent) {
            agents.push(agent);
        }
    }
    let ix = agents
        .iter()
        .position(|a| *a == agent_of(conversation))
        .unwrap_or(0);
    theme::agent_color(ix)
}

/// The agent a conversation talks to: its agent file's name, else its
/// CLI's (the flow diagram's regions follow the same rule).
pub(crate) fn agent_of(c: &ConversationView) -> String {
    let settings = &c.conversation.settings;
    settings
        .agent
        .clone()
        .unwrap_or_else(|| settings.backend.display_name().to_owned())
}

#[cfg(test)]
mod tests {
    use super::agent_color;
    use crate::test_data::conversation;
    use leon_domain::BackendKind;

    #[test]
    fn named_agents_keep_their_colour_across_backends_and_default_agents_are_distinct() {
        let codex = conversation(1, None);
        let mut reviewer = conversation(2, Some(1));
        reviewer.conversation.settings.agent = Some("reviewer".into());
        let mut second = conversation(3, Some(1));
        second.conversation.settings.agent = Some("reviewer".into());
        second.conversation.settings.backend = BackendKind::ClaudeCode;
        let mut claude = conversation(4, None);
        claude.conversation.settings.backend = BackendKind::ClaudeCode;
        let agents = [&codex, &reviewer, &second, &claude];
        let color = |c| agent_color(&agents, c);
        assert_eq!(color(&reviewer), color(&second));
        assert_ne!(color(&codex), color(&claude));
        assert_ne!(color(&reviewer), color(&codex));
        assert_ne!(color(&reviewer), color(&claude));
    }
}
