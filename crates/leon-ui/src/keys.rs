//! The user's shortcuts (QUAL-6, I35): bound from Settings, bound again
//! when they change, read back as a button shows them ("Send ↵").
//!
//! Most go through GPUI's keymap. Four act in a text box or on what runs,
//! so they are caught first, in `intercept_keys`: Stop, Send answers (from
//! an answer sheet), and Send and Add comment when set to a key other than
//! Enter (with Enter, the text box sends on Enter itself and Shift+Enter
//! starts a line). While the game
//! is open (GAME-1), its keys, its quit key and its own shortcut are
//! caught there first too, so they reach the game only (`game_keys`).

use std::collections::BTreeMap;

use gpui::{Action, App, Context, Global, KeyBinding, Keystroke, OperatingSystem, Window};
use leon_core::Intent;
use leon_domain::{Settings, Shortcut, Status};

use crate::game_keys::{GameRoute, alone_route, game_route};
use crate::shortcuts::{
    FocusMessage, FocusSearch, GoBack, GoForward, NewFlow, OpenSettings, SendReview,
    ToggleCompanion, ToggleGame, ToggleRightPane, ToggleTodos,
};
use crate::workspace::Workspace;

/// The user's keys last bound; `None` before the first snapshot.
pub(crate) type Applied = Option<BTreeMap<Shortcut, String>>;

/// The bindings Leon does not own (the text boxes', the lists'…), kept to
/// bind again after the keymap is cleared.
struct Base(Vec<KeyBinding>);

impl Global for Base {}

/// Keeps the bindings already there, then binds Leon's fixed ones and the
/// default keys; the user's come with the first snapshot.
pub(crate) fn install(cx: &mut App, fixed: Vec<KeyBinding>) {
    let base = cx.key_bindings().borrow().bindings().cloned().collect();
    cx.set_global(Base(base));
    cx.bind_keys(fixed);
    cx.bind_keys(user_bindings(&Settings::default(), cx));
}

/// Binds the keys of `settings` in place of the ones bound before.
fn apply(settings: &Settings, cx: &mut App) {
    let base = cx.global::<Base>().0.clone();
    let user = user_bindings(settings, cx);
    cx.clear_key_bindings();
    cx.bind_keys(base);
    cx.bind_keys(crate::shortcuts::fixed());
    cx.bind_keys(user);
    crate::shortcuts::set_menus(cx);
}

/// The action a key is bound to in the keymap, with its key context;
/// `None` for those caught in `intercept_keys`.
fn action(shortcut: Shortcut) -> Option<(Box<dyn Action>, Option<&'static str>)> {
    let action: Box<dyn Action> = match shortcut {
        Shortcut::NewFlow => Box::new(NewFlow),
        Shortcut::OpenSettings => Box::new(OpenSettings),
        Shortcut::FocusSearch => Box::new(FocusSearch),
        Shortcut::ToggleRightPane => Box::new(ToggleRightPane),
        Shortcut::ToggleTodos => Box::new(ToggleTodos),
        Shortcut::ToggleGame => Box::new(ToggleGame),
        Shortcut::ToggleCompanion => Box::new(ToggleCompanion),
        Shortcut::GoBack => Box::new(GoBack),
        Shortcut::GoForward => Box::new(GoForward),
        // Once a comment is added, the focus is on the pending review.
        Shortcut::SendReview => return Some((Box::new(SendReview), Some(PENDING_REVIEW))),
        // A key typed in a text box types there (Tab indents…).
        Shortcut::FocusMessage => return Some((Box::new(FocusMessage), Some(OUTSIDE_TEXT))),
        Shortcut::Send
        | Shortcut::SendAnswers
        | Shortcut::LeaveTextBox
        | Shortcut::ClickUnderLeon
        | Shortcut::LeonScrollUp
        | Shortcut::LeonScrollDown
        | Shortcut::Stop
        | Shortcut::AddComment
        | Shortcut::GameLeft
        | Shortcut::GameRight
        | Shortcut::GameJump
        | Shortcut::GameDown
        | Shortcut::GameDash
        | Shortcut::GameQuit => return None,
    };
    Some((action, None))
}

/// The text boxes' key context (gpui-base 0.10, read 2026-11-20)…
const TEXT_BOX: &str = "Input";
/// …and outside one.
pub(crate) const OUTSIDE_TEXT: &str = "!Input";

/// Whether a text box has the keyboard in `window` (GAME-2): what has
/// the focus is in one. Anything else focused (a list Leon clicked) is not
/// typing: Leon keeps the keys.
pub(crate) fn text_focused(window: &Window) -> bool {
    typing_in(&window.context_stack())
}

/// Whether the focus, in `contexts` (the focused element's key contexts,
/// outermost first), is in a text box.
fn typing_in(contexts: &[gpui::KeyContext]) -> bool {
    contexts.iter().any(|c| c.contains(TEXT_BOX))
}

/// The pending review's key context (GIT-5).
pub(crate) const PENDING_REVIEW: &str = "PendingReview";

fn user_bindings(settings: &Settings, cx: &App) -> Vec<KeyBinding> {
    Shortcut::ALL
        .into_iter()
        .filter_map(|shortcut| {
            let (action, context) = action(shortcut)?;
            let context = context.and_then(|c| gpui::KeyBindingContextPredicate::parse(c).ok());
            let key = settings.shortcut(shortcut);
            KeyBinding::load(key, action, context.map(Into::into), false, None, cx)
                .map_err(|error| tracing::warn!(key, %error, "a shortcut's key, skipped"))
                .ok()
        })
        .collect()
}

/// How `key` reads on a button or in Settings: "⌘⇧O", "↵", "esc"; `None`
/// when GPUI cannot read it, or it names modifiers only.
pub(crate) fn label(key: &str, os: OperatingSystem) -> Option<String> {
    let keystroke = Keystroke::parse_with_os(key, os)
        .ok()
        .filter(|k| !k.key.is_empty())?;
    let shown = keystroke.display(os).to_string();
    Some(match keystroke.key.as_str() {
        "enter" => shown.replace("enter", "↵"),
        "escape" => shown.replace('⎋', "esc"),
        _ => shown,
    })
}

/// Whether `typed` is `key`.
pub(crate) fn pressed(typed: &Keystroke, key: &str, os: OperatingSystem) -> bool {
    Keystroke::parse_with_os(key, os)
        .is_ok_and(|k| k.modifiers == typed.modifiers && k.key == typed.key)
}

impl Workspace {
    /// The label of `shortcut`'s key, for a button.
    pub(crate) fn key_label(&self, shortcut: Shortcut, cx: &App) -> Option<String> {
        label(
            self.snapshot.settings.shortcut(shortcut),
            cx.platform_info().os,
        )
    }

    /// Binds the user's keys again once they changed, and tells the text
    /// boxes whether Enter sends.
    pub(crate) fn apply_shortcuts(&mut self, cx: &mut Context<Self>) {
        let shortcuts = &self.snapshot.settings.shortcuts;
        if self.applied_shortcuts.as_ref() == Some(shortcuts) {
            return;
        }
        self.applied_shortcuts = Some(shortcuts.clone());
        let settings = self.snapshot.settings.clone();
        apply(&settings, cx);
        let on_enter = |shortcut| settings.shortcut(shortcut) == "enter";
        let (send, comment) = (on_enter(Shortcut::Send), on_enter(Shortcut::AddComment));
        for (input, enter) in [
            (self.composer.clone(), send),
            (self.form_text.clone(), send),
            (self.right.comment.clone(), comment),
        ] {
            input.update(cx, |state, cx| state.set_submit_on_enter(enter, cx));
        }
    }

    /// Keys caught before anything else gets them, wherever the focus is: a
    /// key being set in Settings, Esc closing what is open on top, then
    /// Stop, Send and Add comment.
    pub(crate) fn intercept_keys(cx: &mut Context<Self>) -> gpui::Subscription {
        let view = cx.entity().downgrade();
        cx.intercept_keystrokes(move |e, window, cx| {
            let typed = e.keystroke.clone();
            let caught = view
                .update(cx, |this, cx| this.catch_key(&typed, window, cx))
                .unwrap_or(false);
            if caught {
                cx.stop_propagation();
            }
        })
    }

    fn catch_key(
        &mut self,
        typed: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // Typing in the main view's message box is being back on it (NAV-4).
        let typing = [&self.composer, &self.form_text]
            .iter()
            .any(|input| gpui::Focusable::focus_handle(input.read(cx), cx).is_focused(window));
        if typing {
            crate::presence::arrive(&self.present, &self.core);
        }
        let os = cx.platform_info().os;
        if let Some(shortcut) = self.recording {
            // Only while Settings shows it waiting.
            if self.screen == crate::workspace::Screen::Settings {
                return self.record(shortcut, typed, os);
            }
            self.recording = None;
        }
        if let Some(game) = self.game.clone().filter(|g| !g.read(cx).quitting()) {
            let route = if game.read(cx).is_alone() {
                let typing = text_focused(window);
                if typing {
                    // Leon alone waits while a text box has the keyboard.
                    game.update(cx, |game, _| game.release_all());
                }
                alone_route(typed, &self.snapshot.settings, os, typing)
            } else {
                // A text box clicked meanwhile does not keep the keyboard.
                self.focus.focus(window, cx);
                game_route(typed, &self.snapshot.settings, os)
            };
            match route {
                GameRoute::Quit => self.end_game(cx),
                GameRoute::Press(key) => game.update(cx, |game, cx| game.press(key, cx)),
                GameRoute::Swallow => {}
                GameRoute::Through => return false,
                GameRoute::Pass => return self.catch_app_key(typed, window, cx),
                GameRoute::Click => crate::leon_mouse::click_under_leon(&game, window, cx),
                GameRoute::ScrollUp => crate::leon_mouse::scroll_under_leon(&game, true, cx),
                GameRoute::ScrollDown => crate::leon_mouse::scroll_under_leon(&game, false, cx),
            }
            return true;
        }
        self.catch_app_key(typed, window, cx)
    }

    /// The app's own keys caught first: Esc closing what is open on top,
    /// then Stop, Send and Add comment.
    fn catch_app_key(
        &mut self,
        typed: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let os = cx.platform_info().os;
        let snapshot = std::sync::Arc::clone(&self.snapshot);
        let settings = &snapshot.settings;
        let is = |shortcut| pressed(typed, settings.shortcut(shortcut), os);
        // What is open on top closes first; then, Leon alone out, the text
        // box typed in is left, Leon taking the keys again (GAME-2); then
        // Stop.
        let alone = self.game.as_ref().is_some_and(|g| g.read(cx).is_alone());
        let job = crate::game_keys::escape_job(
            typed.key == "escape" && self.close_top(cx),
            alone && text_focused(window) && is(Shortcut::LeaveTextBox),
        );
        match job {
            crate::game_keys::EscapeJob::Closed => return true,
            crate::game_keys::EscapeJob::LeaveTextBox => {
                self.focus.focus(window, cx);
                return true;
            }
            crate::game_keys::EscapeJob::Others => {}
        }
        if is(Shortcut::Stop)
            && let Some(conversation) = self.current_conversation()
            && self
                .snapshot
                .conversations
                .get(&conversation)
                .is_some_and(|c| c.status == Status::Running)
        {
            self.core.send(Intent::Stop(conversation));
            return true;
        }
        // Send answers, from the answer sheet (CONV-25).
        if is(Shortcut::SendAnswers)
            && let Some(conversation) = self.current_conversation()
            && self.sheet_has_keys(conversation, window, cx)
        {
            self.send_answers(conversation, window, cx);
            return true;
        }
        let focused = |input: &gpui::Entity<gpui_component::input::TextareaState>| {
            gpui::Focusable::focus_handle(input.read(cx), cx).is_focused(window)
        };
        // With Enter, the text boxes send on their own.
        let custom = |shortcut| settings.shortcut(shortcut) != "enter" && is(shortcut);
        if custom(Shortcut::Send) && focused(&self.composer) {
            self.send_composer(window, cx);
        } else if custom(Shortcut::Send) && focused(&self.form_text) {
            self.submit_form(cx);
        } else if custom(Shortcut::AddComment) && focused(&self.right.comment) {
            self.save_comment(window, cx);
        } else {
            return false;
        }
        true
    }

    /// The key typed while `shortcut`'s is being set in Settings becomes
    /// its key; a modifier alone waits for the rest.
    fn record(&mut self, shortcut: Shortcut, typed: &Keystroke, os: OperatingSystem) -> bool {
        // A game key may be a modifier alone (Dash on Shift): GPUI types
        // one when it is let go with nothing pressed meanwhile.
        let alone = shortcut.is_game()
            && !matches!(shortcut, Shortcut::ToggleGame | Shortcut::ToggleCompanion);
        if typed.key.is_empty() || (typed.is_modifier_key() && !alone) {
            return false;
        }
        self.recording = None;
        let key = typed.unparse(os);
        let mut settings = self.snapshot.settings.clone();
        if key == shortcut.default_key() {
            settings.shortcuts.remove(&shortcut);
        } else {
            settings.shortcuts.insert(shortcut, key);
        }
        self.save(settings);
        true
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Keystroke, OperatingSystem::Mac};
    use leon_domain::Shortcut;

    use super::{label, pressed, typing_in};

    /// Leon waits only while a text box has the focus, not for any focus.
    #[test]
    fn only_a_text_box_is_typing() {
        let parse = |c: &str| gpui::KeyContext::parse(c).expect("a context");
        let cases = [
            (vec![], false),
            (vec![parse("Root"), parse("Workspace")], false),
            (vec![parse("Root"), parse("List")], false),
            (vec![parse("Root"), parse("Input")], true),
        ];
        for (contexts, typing) in cases {
            assert_eq!(typing_in(&contexts), typing, "{contexts:?}");
        }
    }

    /// Every default reads; a few labels.
    #[test]
    fn keys_read_as_buttons_show_them() {
        for shortcut in Shortcut::ALL {
            let key = shortcut.default_key();
            assert!(label(key, Mac).is_some(), "{shortcut:?}: {key}");
        }
        let cases = [
            ("enter", "↵"),
            ("escape", "esc"),
            ("cmd-shift-o", "⌘⇧O"),
            ("cmd-enter", "⌘↵"),
        ];
        for (key, shown) in cases {
            assert_eq!(label(key, Mac).as_deref(), Some(shown), "{key}");
        }
        assert_eq!(label("cmd-", Mac), None);
    }

    #[test]
    fn pressed_requires_the_same_key_and_modifiers() {
        let typed = Keystroke::parse_with_os("cmd-enter", Mac).unwrap();
        assert!(pressed(&typed, "cmd-enter", Mac));
        assert!(!pressed(&typed, "enter", Mac));
        assert!(!pressed(&typed, "cmd-shift-enter", Mac));
    }
}

#[cfg(all(test, feature = "preview"))]
mod escape_tests {
    use std::collections::HashMap;
    use std::sync::Arc;

    use gpui::{Entity, TestAppContext, VisualTestContext};
    use leon_core::{Detached, Intent, Snapshot, ports::SlashCommand};
    use leon_domain::{ConversationId, FlowId, ProjectId, Status};

    use crate::message_input::write_in;
    use crate::workspace::{Tab, Workspace};
    use crate::workspace_tests::{one_flow, workspace};

    const SHOWN: ConversationId = ConversationId(3);

    /// The one flow, its conversation shown and running, its project with
    /// a `/release` command.
    fn running(cx: &mut TestAppContext) -> (Entity<Workspace>, Detached, &mut VisualTestContext) {
        let mut snapshot: Snapshot = one_flow();
        Arc::make_mut(&mut snapshot.conversations)
            .entry(SHOWN)
            .and_modify(|s| s.status = Status::Running);
        snapshot.commands = Arc::new(HashMap::from([(
            ProjectId(2),
            vec![SlashCommand {
                name: "release".into(),
                description: "Ship it".into(),
                argument_hint: None,
            }],
        )]));
        let (view, core, cx) = workspace(cx, snapshot);
        view.update(cx, |w, cx| {
            w.select(FlowId(1), cx);
            w.tabs.insert(FlowId(1), Tab::Conversation(SHOWN));
        });
        (view, core, cx)
    }

    fn stopped(core: &mut Detached) -> bool {
        std::iter::from_fn(|| core.intents.try_recv().ok().map(|(_, intent)| intent))
            .any(|i| i == Intent::Stop(SHOWN))
    }

    #[gpui::test]
    fn esc_closes_the_slash_list_before_it_stops(cx: &mut TestAppContext) {
        let (view, mut core, cx) = running(cx);
        let list_shown = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                view.update(cx, |w, cx| {
                    w.slash_open = None;
                    w.render_composer(SHOWN, None, window, cx);
                    w.slash_open.is_some()
                })
            })
        };
        cx.update(|window, cx| {
            view.update(cx, |w, cx| write_in(&w.composer, "/rel".into(), window, cx));
        });
        assert!(list_shown(cx));
        cx.simulate_keystrokes("escape");
        assert!(!list_shown(cx), "Esc closed the list");
        assert!(!stopped(&mut core), "and did not stop the agent");
        cx.simulate_keystrokes("escape");
        assert!(stopped(&mut core), "the next Esc stops it");
        // Typed again, the same command shows again.
        for typed in ["/re", "/rel"] {
            cx.update(|window, cx| {
                view.update(cx, |w, cx| write_in(&w.composer, typed.into(), window, cx));
            });
            list_shown(cx);
        }
        assert!(list_shown(cx), "the list is back");
    }

    #[gpui::test]
    fn esc_cancels_a_rename_before_it_stops(cx: &mut TestAppContext) {
        let (view, mut core, cx) = running(cx);
        cx.update(|window, cx| {
            view.update(cx, |w, cx| {
                w.start_rename(FlowId(1), window, cx);
                let input = &w.rename.as_ref().expect("renaming").1;
                input.update(cx, |state, cx| state.set_value("Other title", window, cx));
            });
        });
        cx.simulate_keystrokes("escape");
        assert!(view.read_with(cx, |w, _| w.rename.is_none()));
        let intents: Vec<_> =
            std::iter::from_fn(|| core.intents.try_recv().ok().map(|(_, intent)| intent)).collect();
        assert!(
            !intents
                .iter()
                .any(|i| matches!(i, Intent::Rename(..) | Intent::Stop(_))),
            "{intents:?}"
        );
        cx.simulate_keystrokes("escape");
        assert!(stopped(&mut core));
    }
}
