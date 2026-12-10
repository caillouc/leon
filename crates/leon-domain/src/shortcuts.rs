//! Keyboard shortcuts (QUAL-6): the actions a key is set for, each with
//! its default; the user's own keys are kept in [`Settings::shortcuts`],
//! as GPUI writes keys ("cmd-shift-o", "escape").

use crate::Settings;

/// Where one of Leon's keys works: out on its own (GAME-2), in the game
/// (GAME-1), or both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeonScope {
    /// Out on its own and in the game: its moves.
    Both,
    /// Out on its own only.
    Alone,
    /// In the game only.
    Game,
}

impl LeonScope {
    /// Every scope, in the order Settings lists them.
    pub const ALL: [Self; 3] = [Self::Both, Self::Alone, Self::Game];
}

/// An action the user can set a key for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Shortcut {
    /// Open the new-flow form.
    NewFlow,
    /// Open Settings.
    OpenSettings,
    /// Put the focus in the message box.
    FocusMessage,
    /// Put the focus in the search box.
    FocusSearch,
    /// Open or close the right pane.
    ToggleRightPane,
    /// Open or close the To do page (TODO-3).
    ToggleTodos,
    /// Back to the place visited before (NAV-12).
    GoBack,
    /// Forward again (NAV-12).
    GoForward,
    /// Send the message written, from the message box.
    Send,
    /// Send the answers written on an answer sheet (CONV-25).
    SendAnswers,
    /// Stop the conversation shown while it runs.
    Stop,
    /// Add the comment written on a diff to the pending review.
    AddComment,
    /// Send the pending review, once a comment is added.
    SendReview,
    /// Start or end the game (GAME-1).
    ToggleGame,
    /// Bring Leon out on its own, or send it away (GAME-2).
    ToggleCompanion,
    /// With Leon alone out, leave the text box being typed in, so Leon
    /// takes the keys again (GAME-2).
    LeaveTextBox,
    /// With Leon alone out, click what it stands on, as the mouse would
    /// (GAME-2).
    ClickUnderLeon,
    /// With Leon alone out, scroll the view it is in up (GAME-2).
    LeonScrollUp,
    /// …or down.
    LeonScrollDown,
    /// In the game, run left.
    GameLeft,
    /// In the game, run right.
    GameRight,
    /// In the game, jump; held, a dash's way up.
    GameJump,
    /// In the game, fall faster; pressed while standing, drop down
    /// through what it stands on, and held on, through every line it can;
    /// with a dash, its way down.
    GameDown,
    /// In the game, dash: a short burst, once per jump.
    GameDash,
    /// End the game, whatever it is doing.
    GameQuit,
}

impl Shortcut {
    /// Every action, in the order Settings lists them.
    pub const ALL: [Self; 25] = [
        Self::Send,
        Self::SendAnswers,
        Self::Stop,
        Self::AddComment,
        Self::SendReview,
        Self::NewFlow,
        Self::OpenSettings,
        Self::FocusMessage,
        Self::FocusSearch,
        Self::ToggleRightPane,
        Self::ToggleTodos,
        Self::GoBack,
        Self::GoForward,
        Self::ToggleGame,
        Self::ToggleCompanion,
        Self::LeaveTextBox,
        Self::ClickUnderLeon,
        Self::LeonScrollUp,
        Self::LeonScrollDown,
        Self::GameLeft,
        Self::GameRight,
        Self::GameJump,
        Self::GameDown,
        Self::GameDash,
        Self::GameQuit,
    ];

    /// Leon's keys (GAME-1, GAME-2), listed apart from the app's in
    /// Settings.
    pub fn is_game(self) -> bool {
        self.leon_scope().is_some()
    }

    /// Where one of Leon's keys works; `None` for the app's.
    pub fn leon_scope(self) -> Option<LeonScope> {
        match self {
            Self::GameLeft | Self::GameRight | Self::GameJump | Self::GameDown | Self::GameDash => {
                Some(LeonScope::Both)
            }
            Self::ToggleCompanion
            | Self::LeaveTextBox
            | Self::ClickUnderLeon
            | Self::LeonScrollUp
            | Self::LeonScrollDown => Some(LeonScope::Alone),
            Self::ToggleGame | Self::GameQuit => Some(LeonScope::Game),
            Self::NewFlow
            | Self::OpenSettings
            | Self::FocusMessage
            | Self::FocusSearch
            | Self::ToggleRightPane
            | Self::ToggleTodos
            | Self::GoBack
            | Self::GoForward
            | Self::Send
            | Self::SendAnswers
            | Self::Stop
            | Self::AddComment
            | Self::SendReview => None,
        }
    }

    /// As the config file writes it.
    pub fn id(self) -> &'static str {
        match self {
            Self::NewFlow => "new_flow",
            Self::OpenSettings => "open_settings",
            Self::FocusMessage => "focus_message",
            Self::FocusSearch => "focus_search",
            Self::ToggleRightPane => "toggle_right_pane",
            Self::ToggleTodos => "toggle_todos",
            Self::GoBack => "go_back",
            Self::GoForward => "go_forward",
            Self::Send => "send",
            Self::SendAnswers => "send_answers",
            Self::Stop => "stop",
            Self::AddComment => "add_comment",
            Self::SendReview => "send_review",
            Self::ToggleGame => "game",
            Self::ToggleCompanion => "companion",
            Self::LeaveTextBox => "leave_text_box",
            Self::ClickUnderLeon => "click_under_leon",
            Self::LeonScrollUp => "leon_scroll_up",
            Self::LeonScrollDown => "leon_scroll_down",
            Self::GameLeft => "game_left",
            Self::GameRight => "game_right",
            Self::GameJump => "game_jump",
            Self::GameDown => "game_down",
            Self::GameDash => "game_dash",
            Self::GameQuit => "game_quit",
        }
    }

    /// From the config file's word.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.id() == id)
    }

    /// What it does, as Settings shows it.
    pub fn label(self) -> &'static str {
        match self {
            Self::NewFlow => "New flow",
            Self::OpenSettings => "Settings",
            Self::FocusMessage => "Message box",
            Self::FocusSearch => "Search flows",
            Self::ToggleRightPane => "Right pane",
            Self::ToggleTodos => "To do page",
            Self::GoBack => "Back",
            Self::GoForward => "Forward",
            Self::Send => "Send message",
            Self::SendAnswers => "Send answers",
            Self::Stop => "Stop agent",
            Self::AddComment => "Add review comment",
            Self::SendReview => "Send review",
            Self::ToggleGame => "Start or end the game",
            Self::ToggleCompanion => "Bring out or send away",
            Self::LeaveTextBox => "Leave a text box",
            Self::ClickUnderLeon => "Click under Leon",
            Self::LeonScrollUp => "Scroll up",
            Self::LeonScrollDown => "Scroll down",
            Self::GameLeft => "Left",
            Self::GameRight => "Right",
            Self::GameJump => "Jump",
            Self::GameDown => "Down",
            Self::GameDash => "Dash",
            Self::GameQuit => "Quit the game",
        }
    }

    /// Its key unless the user sets another: with ⌘ on macOS, Ctrl
    /// elsewhere.
    pub fn default_key(self) -> &'static str {
        let mac = cfg!(target_os = "macos");
        let primary = |mac_key, other| if mac { mac_key } else { other };
        match self {
            Self::NewFlow => primary("cmd-n", "ctrl-n"),
            Self::OpenSettings => primary("cmd-,", "ctrl-,"),
            Self::FocusMessage => "tab",
            Self::FocusSearch => primary("cmd-k", "ctrl-k"),
            Self::ToggleRightPane => primary("cmd-b", "ctrl-b"),
            Self::ToggleTodos => primary("cmd-t", "ctrl-t"),
            Self::GoBack => primary("cmd-[", "ctrl-["),
            Self::GoForward => primary("cmd-]", "ctrl-]"),
            Self::Send | Self::AddComment | Self::SendReview | Self::ClickUnderLeon => "enter",
            Self::SendAnswers => primary("cmd-enter", "ctrl-enter"),
            Self::Stop | Self::GameQuit | Self::LeaveTextBox => "escape",
            Self::ToggleGame => primary("cmd-shift-g", "ctrl-shift-g"),
            Self::ToggleCompanion => primary("cmd-shift-l", "ctrl-shift-l"),
            Self::LeonScrollUp => "up",
            Self::LeonScrollDown => "down",
            Self::GameLeft => "a",
            Self::GameRight => "d",
            Self::GameJump => "space",
            Self::GameDown => "s",
            Self::GameDash => "shift",
        }
    }
}

impl Settings {
    /// The key of `action`: the user's, else its default.
    pub fn shortcut(&self, action: Shortcut) -> &str {
        self.shortcuts
            .get(&action)
            .map_or(action.default_key(), String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::Shortcut;
    use crate::Settings;

    /// Leon's keys by where they work: the click and leaving a text box
    /// only alone, quitting only in the game, the moves in both.
    #[test]
    fn leon_s_keys_say_where_they_work() {
        use super::LeonScope::{Alone, Both, Game};
        let cases = [
            (Shortcut::GameLeft, Some(Both)),
            (Shortcut::GameDash, Some(Both)),
            (Shortcut::ClickUnderLeon, Some(Alone)),
            (Shortcut::LeonScrollDown, Some(Alone)),
            (Shortcut::LeaveTextBox, Some(Alone)),
            (Shortcut::ToggleCompanion, Some(Alone)),
            (Shortcut::ToggleGame, Some(Game)),
            (Shortcut::GameQuit, Some(Game)),
            (Shortcut::Send, None),
            (Shortcut::FocusMessage, None),
        ];
        for (action, scope) in cases {
            assert_eq!(action.leon_scope(), scope, "{action:?}");
        }
    }

    #[test]
    fn each_action_reads_back_and_has_its_key() {
        let mut labels = std::collections::HashSet::new();
        for action in Shortcut::ALL {
            assert_eq!(Shortcut::from_id(action.id()), Some(action));
            assert_ne!(action.label().trim(), "");
            assert!(
                labels.insert(action.label()),
                "duplicate label for {action:?}"
            );
            assert_ne!(action.default_key(), "", "{action:?}");
        }
        assert_eq!(Shortcut::from_id("quit"), None);
        let mut settings = Settings::default();
        assert_eq!(settings.shortcut(Shortcut::Stop), "escape");
        settings
            .shortcuts
            .insert(Shortcut::Send, "cmd-enter".into());
        assert_eq!(settings.shortcut(Shortcut::Send), "cmd-enter");
    }
}
