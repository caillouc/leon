/// A coding CLI Leon drives (glossary: backend). CONV-3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BackendKind {
    /// Claude Code, binary `claude`.
    ClaudeCode,
    /// Codex CLI, binary `codex`.
    Codex,
    /// GitHub Copilot CLI, binary `copilot`.
    CopilotCli,
}

impl BackendKind {
    /// Every backend, in the order the UI lists them.
    pub const ALL: [Self; 3] = [Self::ClaudeCode, Self::Codex, Self::CopilotCli];

    /// Stable id used in config files and storage.
    pub fn id(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude",
            Self::Codex => "codex",
            Self::CopilotCli => "copilot",
        }
    }

    /// Finds a backend by its stable id.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.id() == id)
    }

    /// Name shown in the UI.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::ClaudeCode => "Claude Code",
            Self::Codex => "Codex",
            Self::CopilotCli => "Copilot CLI",
        }
    }

    /// The GitHub repository whose latest release is its latest version
    /// (DOCTOR-4, I54; tags `v2.1.337`, `rust-v0.174.0`, `v1.0.121`, read
    /// on 2026-12-06).
    pub fn releases(self) -> &'static str {
        match self {
            Self::ClaudeCode => "anthropics/claude-code",
            Self::Codex => "openai/codex",
            Self::CopilotCli => "github/copilot-cli",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::BackendKind;

    #[test]
    fn ids_round_trip() {
        for kind in BackendKind::ALL {
            assert_eq!(BackendKind::from_id(kind.id()), Some(kind));
        }
    }

    #[test]
    fn unknown_id_is_none() {
        assert_eq!(BackendKind::from_id("gemini"), None);
        assert_eq!(BackendKind::from_id("agy"), None);
        assert_eq!(BackendKind::from_id(""), None);
    }
}
