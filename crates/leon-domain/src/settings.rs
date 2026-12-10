use crate::BackendKind;

/// The user's settings, independent of the file format they come from.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Settings {
    /// Prefilled choices for a new flow.
    pub defaults: ConversationDefaults,
    /// `diff.fold` patterns (GIT-4), as written.
    pub diff_fold: Vec<String>,
    /// `sources.folders`: the user's agents, skills and MCP servers in the
    /// plugin layout (P3, EXT-2), as written (`~/` allowed).
    pub sources: Vec<String>,
    /// `agents.cli_order`: the CLIs tried, in order, for an agent file's
    /// model (EXT-6), as written; [`crate::full_cli_order`] completes it.
    pub cli_order: Vec<BackendKind>,
    /// `clis.managed`: the coding CLIs Leon installs and updates
    /// (DOCTOR-4, I54).
    pub managed_clis: Vec<BackendKind>,
    /// `ui.zoom`: the app's zoom (SETTINGS-2).
    pub zoom: Zoom,
    /// `ui.open_flows_on`: what a flow opens on from the left pane
    /// (SETTINGS-3).
    pub open_on: OpenOn,
    /// `ui.editor`: the editor files and worktrees open in (GIT-7); `None`:
    /// the first one installed.
    pub editor: Option<Editor>,
    /// `[shortcuts]`: the keys the user set, each in place of its action's
    /// default (QUAL-6).
    pub shortcuts: std::collections::BTreeMap<crate::Shortcut, String>,
    /// `companion.powers`: the power-ups Leon always has when out on its
    /// own (GAME-2), in [`CompanionPower::ALL`]'s order; none by default.
    pub companion_powers: Vec<CompanionPower>,
    /// `debug.enabled`: Leon writes how long its work takes to its log
    /// file, to find what is slow (SETTINGS-6); off by default.
    pub debug: bool,
}

/// A power-up Leon can always have when out on its own (GAME-2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompanionPower {
    /// A jump twice as high.
    HigherJump,
    /// A second jump in the air.
    DoubleJump,
    /// Falling slowly with the jump key held.
    Glide,
    /// A short burst, once per time in the air.
    Dash,
    /// Sliding down walls and kicking off them.
    WallJump,
    /// Half its size, to fit between lines.
    Small,
    /// Flying up while the jump key is held in the air.
    JetPack,
}

impl CompanionPower {
    /// Every one, in the order Settings shows them.
    pub const ALL: [Self; 7] = [
        Self::HigherJump,
        Self::DoubleJump,
        Self::Glide,
        Self::Dash,
        Self::WallJump,
        Self::Small,
        Self::JetPack,
    ];

    /// As the config file writes it.
    pub fn id(self) -> &'static str {
        match self {
            Self::HigherJump => "higher_jump",
            Self::DoubleJump => "double_jump",
            Self::Glide => "glide",
            Self::Dash => "dash",
            Self::WallJump => "wall_jump",
            Self::Small => "small",
            Self::JetPack => "jet_pack",
        }
    }

    /// From the config file's word.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.id() == id)
    }

    /// Its name in Settings.
    pub fn label(self) -> &'static str {
        match self {
            Self::HigherJump => "Higher jump",
            Self::DoubleJump => "Double jump",
            Self::Glide => "Glide",
            Self::Dash => "Dash",
            Self::WallJump => "Wall jump",
            Self::Small => "Small",
            Self::JetPack => "Jet pack",
        }
    }
}

/// An editor Leon opens files and worktrees in (GIT-7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Editor {
    /// Visual Studio Code, `code`.
    VsCode,
    /// Zed, `zed`.
    Zed,
}

impl Editor {
    /// Every editor Leon knows, in the order it picks the first installed.
    pub const ALL: [Self; 2] = [Self::VsCode, Self::Zed];

    /// As the config file writes it.
    pub fn id(self) -> &'static str {
        match self {
            Self::VsCode => "vscode",
            Self::Zed => "zed",
        }
    }

    /// From the config file's word.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|e| e.id() == id)
    }

    /// Its name in the app.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::VsCode => "VS Code",
            Self::Zed => "Zed",
        }
    }

    /// Where files open: the `chosen` one when installed, else the first
    /// installed.
    pub fn pick(chosen: Option<Self>, installed: &[Self]) -> Option<Self> {
        chosen
            .filter(|e| installed.contains(e))
            .or_else(|| installed.first().copied())
    }
}

/// The app's zoom, in percent: text, icons, spacing and widths
/// (SETTINGS-2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zoom(pub u16);

impl Zoom {
    /// The sizes Settings offers.
    pub const CHOICES: [u16; 3] = [100, 125, 150];
    /// The sizes the config file may hold.
    pub const RANGE: std::ops::RangeInclusive<u16> = 75..=200;

    /// How much bigger than the default: 1.1 for 110 %.
    pub fn factor(self) -> f32 {
        f32::from(self.0) / 100.
    }
}

impl Default for Zoom {
    fn default() -> Self {
        Self(100)
    }
}

/// What a flow opens on when picked in the left pane (SETTINGS-3); its
/// other tabs stay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OpenOn {
    /// Its Flow tab, the diagram.
    #[default]
    Flow,
    /// The conversation the user started it with.
    Conversation,
}

impl OpenOn {
    /// As the config file writes it.
    pub fn id(self) -> &'static str {
        match self {
            Self::Flow => "flow",
            Self::Conversation => "conversation",
        }
    }

    /// From the config file's word.
    pub fn from_id(id: &str) -> Option<Self> {
        [Self::Flow, Self::Conversation]
            .into_iter()
            .find(|o| o.id() == id)
    }
}

/// Choices prefilled when the user starts a flow (CONV-3, CONV-4).
///
/// Model, effort and permission are the CLI's own values, so they stay
/// strings; the backend checks them when a conversation starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationDefaults {
    /// CLI to use.
    pub backend: BackendKind,
    /// Agent picked when the project has it; `None`: the CLI's own agent.
    pub agent: Option<String>,
    /// Model id; `None` lets the CLI pick its default.
    pub model: Option<String>,
    /// Effort level; `None` lets the CLI pick its default.
    pub effort: Option<String>,
    /// Permission mode (CONV-4: default auto).
    pub permission: String,
}

impl ConversationDefaults {
    /// A new conversation's settings, with no agent: the CLI's own.
    pub fn settings(&self) -> crate::ConversationSettings {
        crate::ConversationSettings {
            backend: self.backend,
            agent: None,
            model: self.model.clone(),
            effort: self.effort.clone(),
            permission: self.permission.clone(),
        }
    }
}

impl Default for ConversationDefaults {
    fn default() -> Self {
        Self {
            backend: BackendKind::ClaudeCode,
            agent: None,
            model: None,
            effort: None,
            permission: "auto".to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CompanionPower, Editor, OpenOn, Zoom};

    #[test]
    fn settings_choices_have_stable_ids_and_labels() {
        let powers = [
            (CompanionPower::HigherJump, "higher_jump", "Higher jump"),
            (CompanionPower::DoubleJump, "double_jump", "Double jump"),
            (CompanionPower::Glide, "glide", "Glide"),
            (CompanionPower::Dash, "dash", "Dash"),
            (CompanionPower::WallJump, "wall_jump", "Wall jump"),
        ];
        for (power, id, label) in powers {
            assert_eq!(power.id(), id);
            assert_eq!(power.label(), label);
            assert_eq!(CompanionPower::from_id(id), Some(power));
        }
        assert_eq!(CompanionPower::from_id("unknown"), None);

        for (editor, id, label) in [
            (Editor::VsCode, "vscode", "VS Code"),
            (Editor::Zed, "zed", "Zed"),
        ] {
            assert_eq!(editor.id(), id);
            assert_eq!(editor.display_name(), label);
            assert_eq!(Editor::from_id(id), Some(editor));
        }
        assert_eq!(Editor::from_id("vim"), None);
        assert_eq!(
            Editor::pick(Some(Editor::Zed), &[Editor::VsCode]),
            Some(Editor::VsCode)
        );
        assert_eq!(Editor::pick(Some(Editor::Zed), &[]), None);

        assert_eq!(Zoom(125).factor(), 1.25);
        assert_eq!(Zoom::default(), Zoom(100));
        assert_eq!(OpenOn::Flow.id(), "flow");
        assert_eq!(OpenOn::Conversation.id(), "conversation");
        assert_eq!(OpenOn::from_id("unknown"), None);
    }
}
