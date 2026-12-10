//! The menu bar and keyboard shortcuts (QUAL-*): the usual macOS menus (on
//! Linux, the same shortcuts), so Quit, Hide, Close, Copy, Paste… work, and
//! a standard Edit menu, where macOS adds Start Dictation and Emoji.
//!
//! Leon's own shortcuts are the user's to change (QUAL-6, `keys`): ⌘N new
//! flow, ⌘, Settings, ⌘L the message box, ⌘K search, ⌃Tab next flow, ⌘B
//! the right pane, ⌘T the To do page… by default. Fixed here: the
//! system's, Tab and / for the message box and search while no text box has
//! the focus (in one, they type as usual), and Esc closing what is open on
//! top (a menu, a picker, a drawer).

use gpui::{
    App, Context, Div, KeyBinding, Menu, MenuItem, MouseButton, NavigationDirection, OsAction,
    Window, actions,
};
use gpui_component::input::{Copy, Cut, Paste, Redo, SelectAll, Undo};

use crate::history::Place;
use crate::workspace::{Screen, Tab, Workspace};

actions!(
    leon,
    [
        Quit,
        Hide,
        HideOthers,
        ShowAll,
        Minimize,
        Zoom,
        CloseWindow,
        NewFlow,
        AddProject,
        OpenSettings,
        FocusMessage,
        FocusSearch,
        ToggleRightPane,
        ToggleTodos,
        GoBack,
        GoForward,
        SendReview,
        ToggleGame,
        ToggleCompanion,
    ]
);

/// Binds the shortcuts and sets the menu bar; app-wide actions are handled
/// here, the others by the workspace.
pub(crate) fn install(cx: &mut App) {
    crate::keys::install(cx, fixed());
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    set_menus(cx);
}

/// The menu bar; set again when the keys change, as each item shows its
/// key from the keymap.
pub(crate) fn set_menus(cx: &mut App) {
    cx.set_menus([
        Menu::new("Leon").items([
            MenuItem::action("Settings…", OpenSettings),
            MenuItem::separator(),
            MenuItem::action("Hide Leon", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action("Quit Leon", Quit),
        ]),
        Menu::new("File").items([
            MenuItem::action("New Flow", NewFlow),
            MenuItem::action("Add Project…", AddProject),
            MenuItem::separator(),
            MenuItem::action("Close Window", CloseWindow),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Undo", Undo, OsAction::Undo),
            MenuItem::os_action("Redo", Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action("Cut", Cut, OsAction::Cut),
            MenuItem::os_action("Copy", Copy, OsAction::Copy),
            MenuItem::os_action("Paste", Paste, OsAction::Paste),
            MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
        ]),
        Menu::new("Go").items([
            MenuItem::action("Message Box", FocusMessage),
            MenuItem::action("Search Flows", FocusSearch),
            MenuItem::separator(),
            MenuItem::action("Right Pane", ToggleRightPane),
            MenuItem::action("To Do Page", ToggleTodos),
        ]),
        Menu::new("Window").items([
            MenuItem::action("Minimize", Minimize),
            MenuItem::action("Zoom", Zoom),
        ]),
    ]);
}

/// `key` with the platform's main modifier: ⌘ on macOS, Ctrl elsewhere.
/// (`KeyBinding::new` does not accept GPUI's `secondary-`.)
macro_rules! primary {
    ($key:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $key)
        } else {
            concat!("ctrl-", $key)
        }
    };
}

/// The shortcuts the user does not change. `KeyBinding::new` panics on a
/// keystroke it cannot parse, so the test below builds them all.
pub(crate) fn fixed() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new(primary!("q"), Quit, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-m", Minimize, None),
        KeyBinding::new(primary!("w"), CloseWindow, None),
        KeyBinding::new("/", FocusSearch, Some(crate::keys::OUTSIDE_TEXT)),
    ]
}

impl Workspace {
    /// The workspace's handlers, put on its root element.
    pub(crate) fn shortcut_handlers(&self, root: Div, cx: &mut Context<Self>) -> Div {
        use gpui::InteractiveElement as _;
        root.track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &Minimize, window, _| window.minimize_window()))
            .on_action(cx.listener(|_, _: &Zoom, window, _| window.zoom_window()))
            .on_action(cx.listener(|_, _: &CloseWindow, window, _| window.remove_window()))
            .on_action(cx.listener(|this, _: &NewFlow, window, cx| {
                let project = this.form.project;
                this.open_new_flow(project, None, window, cx);
            }))
            .on_action(cx.listener(|_, _: &AddProject, _, cx| Self::add_project(cx)))
            .on_action(cx.listener(|this, _: &OpenSettings, window, cx| {
                this.open_screen(Screen::Settings, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusMessage, window, cx| {
                // The caret after the text already written, to go on.
                if let Some(input) = this.message_box_shown() {
                    input.update(cx, |input, cx| {
                        let end = input.text().len();
                        input.set_selected_range(end..end, cx);
                        input.focus(window, cx);
                    });
                }
            }))
            .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                gpui::Focusable::focus_handle(this.search.read(cx), cx).focus(window, cx);
            }))
            .on_action(cx.listener(|this, _: &GoBack, window, cx| this.go(false, window, cx)))
            .on_action(cx.listener(|this, _: &GoForward, window, cx| this.go(true, window, cx)))
            // A mouse's back and forward buttons (NAV-12).
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _, window, cx| this.go(false, window, cx)),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|this, _, window, cx| this.go(true, window, cx)),
            )
            .on_action(cx.listener(|this, _: &ToggleRightPane, _, cx| {
                this.set_right(!this.right_shown(), cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleTodos, window, cx| {
                this.toggle_todos(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleGame, window, cx| {
                this.toggle_game(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleCompanion, window, cx| {
                this.toggle_companion(window, cx);
            }))
            // A game key let go stops what it did (GAME-1).
            .capture_key_up(cx.listener(|this, e: &gpui::KeyUpEvent, _, cx| {
                this.game_key_up(&e.keystroke, cx);
            }))
            // A game key set to a modifier alone (Dash on Shift).
            .on_modifiers_changed(cx.listener(
                |this, e: &gpui::ModifiersChangedEvent, window, cx| {
                    this.game_modifiers(e.modifiers, window, cx);
                },
            ))
    }

    /// The message box on screen: a conversation's, or a new flow's or
    /// conversation's form; `None` elsewhere (the diagram, Settings…).
    pub(crate) fn message_box_shown(
        &self,
    ) -> Option<gpui::Entity<gpui_component::input::TextareaState>> {
        match self.screen {
            Screen::NewFlow => Some(self.form_text.clone()),
            Screen::Flow(id) if self.tabs.get(&id) == Some(&Tab::New) => {
                Some(self.form_text.clone())
            }
            Screen::Flow(_) => self.current_conversation().map(|_| self.composer.clone()),
            Screen::Nothing
            | Screen::GitHub(_)
            | Screen::Doctor
            | Screen::Tools
            | Screen::Settings
            | Screen::Todos
            | Screen::Repositories
            | Screen::ProjectWorkspace(_)
            | Screen::Known(_) => None,
        }
    }

    /// A drawer covers the window: a pull request's or issue's details, or
    /// changes. What is drawn over the message box hides under it.
    pub(crate) fn drawer_open(&self) -> bool {
        self.right.drawer.is_some() || self.snapshot.detail.is_some()
    }

    /// Closes what is open on top, the most recent kind first; `false` when
    /// nothing was. A flow being renamed keeps its title.
    pub(crate) fn close_top(&mut self, cx: &mut Context<Self>) -> bool {
        let closed = if self.learned_edit.is_some() {
            // Esc is the dialog's, closing it or not while it is saved.
            self.close_learned(cx);
            true
        } else if self.open_picker.take().is_some()
            || self.row_menu.take().is_some()
            || self.quote_menu.take().is_some()
            || self.todos.editing.take().is_some()
            || self.rename.take().is_some()
            || self.members.editing.take().is_some()
            || self.members.folders_of.take().is_some()
        {
            true
        } else if let Some(slash) = self.slash_open.take() {
            self.slash_closed = Some(slash);
            true
        } else if self.right.drawer.is_some() {
            self.close_drawer(cx);
            true
        } else if self.snapshot.detail.is_some() {
            self.core.send(leon_core::Intent::ShowDetail(None));
            true
        } else {
            false
        };
        if closed {
            cx.notify();
        }
        closed
    }

    /// Back to the place visited before, or forward again (NAV-12): a flow
    /// on the tab it was on, or a page.
    fn go(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let snapshot = std::sync::Arc::clone(&self.snapshot);
        let there = |place: &Place| place.exists(&snapshot);
        let place = if forward {
            self.history.forward(there)
        } else {
            self.history.back(there)
        };
        match place {
            Some(Place::Flow(flow, tab)) => {
                self.select(flow, cx);
                let tab = tab.map_or(Tab::Flow, Tab::Conversation);
                self.tabs.insert(flow, tab);
                cx.notify();
            }
            Some(Place::Page(screen)) => self.open_screen(screen, window, cx),
            None => {}
        }
    }

    /// Opens the game over the interface, or ends it (GAME-1). The focus
    /// leaves any text box, so its keys type nowhere.
    pub(crate) fn toggle_game(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(game) = self.game.clone().filter(|g| !g.read(cx).quitting()) {
            // Leon alone becomes the game, where it stands (GAME-2).
            if game.read(cx).is_alone() {
                game.update(cx, crate::game::Game::join_game);
                self.focus.focus(window, cx);
            } else {
                self.end_game(cx);
            }
            return;
        }
        self.open_game(false, window, cx);
    }

    /// Brings Leon out on its own, or sends it away (GAME-2); nothing
    /// while the game runs.
    pub(crate) fn toggle_companion(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(game) = self.game.clone().filter(|g| !g.read(cx).quitting()) {
            if game.read(cx).is_alone() {
                self.end_game(cx);
            }
            return;
        }
        self.open_game(true, window, cx);
    }

    /// Opens the game, or Leon `alone`.
    fn open_game(&mut self, alone: bool, window: &mut Window, cx: &mut Context<Self>) {
        // A game ending meanwhile lets go of what it weighed on.
        self.flow.weigh(crate::game::Weight::NONE);
        let powers = alone.then_some(self.snapshot.settings.companion_powers.as_slice());
        let game = crate::game::Game::start(self.game_kept.clone(), powers, window, cx);
        self.game_watch = vec![
            // Folded away, it goes.
            cx.subscribe(&game, |this, _, _: &crate::game::Finished, cx| {
                this.game = None;
                this.game_watch.clear();
                this.flow.weigh(crate::game::Weight::NONE);
                cx.notify();
            }),
            // A best streak beaten is kept across restarts.
            cx.subscribe(&game, |this, _, best: &crate::game::Best, _| {
                this.core.send(leon_core::Intent::GameBest(best.0));
            }),
            // Where the square stands weighs on the flow diagram.
            cx.subscribe(&game, |this, _, weight: &crate::game::Weight, cx| {
                if this.flow.weigh(*weight) {
                    cx.notify();
                }
            }),
        ];
        self.game = Some(game);
        // Leon alone leaves the keyboard where it is: text boxes keep it.
        if !alone {
            self.focus.focus(window, cx);
        }
        cx.notify();
    }

    /// Ends the game, whatever it is doing.
    pub(crate) fn end_game(&mut self, cx: &mut Context<Self>) {
        if let Some(game) = &self.game {
            game.update(cx, crate::game::Game::quit);
        }
    }

    /// Opens the To do page, or leaves it for the place opened before
    /// (TODO-3); with none, the main pane is left empty.
    pub(crate) fn toggle_todos(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.screen != Screen::Todos {
            self.open_screen(Screen::Todos, window, cx);
            return;
        }
        self.go(false, window, cx);
        if self.screen == Screen::Todos {
            self.open_screen(Screen::Nothing, window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "preview")]
    #[gpui::test]
    fn back_and_forward_restore_the_tab_and_its_message_box(cx: &mut gpui::TestAppContext) {
        use super::{Place, Screen};
        use crate::workspace_tests::{one_flow, workspace};
        use leon_domain::{ConversationId, FlowId};

        let (view, _core, cx) = workspace(cx, one_flow());
        cx.update(|window, cx| {
            view.update(cx, |w, cx| {
                let flow = FlowId(1);
                w.history.visit(Place::Flow(flow, None));
                w.history.visit(Place::Flow(flow, Some(ConversationId(3))));
                w.history.visit(Place::Flow(flow, Some(ConversationId(9))));
                w.toggle_todos(window, cx);
                w.history.visit(Place::Page(w.screen));
                assert_eq!(w.screen, Screen::Todos);
                assert!(w.message_box_shown().is_none());

                w.toggle_todos(window, cx);
                assert_eq!(w.current_conversation(), Some(ConversationId(3)));
                assert_eq!(w.message_box_shown().as_ref(), Some(&w.composer));
                w.go(false, window, cx);
                assert_eq!(w.screen, Screen::Flow(flow));
                assert!(w.message_box_shown().is_none());
                w.go(true, window, cx);
                w.go(true, window, cx);
                assert_eq!(w.screen, Screen::Todos);

                w.select(flow, cx);
                w.open_new_in_flow(flow, cx);
                assert_eq!(w.message_box_shown().as_ref(), Some(&w.form_text));
                w.show_new_flow(None, cx);
                assert_eq!(w.message_box_shown().as_ref(), Some(&w.form_text));
            });
        });
    }

    #[cfg(feature = "preview")]
    #[gpui::test]
    fn escape_dismisses_one_overlay_at_a_time(cx: &mut gpui::TestAppContext) {
        use crate::workspace_tests::{one_flow, workspace};
        use leon_domain::FlowId;

        let (view, mut core, cx) = workspace(cx, one_flow());
        view.update(cx, |w, cx| {
            let menu = crate::row_menu::MenuFor::Flow(FlowId(1));
            w.row_menu = Some((menu, gpui::Point::default()));
            w.open_picker = Some("session-model".into());
            assert!(w.close_top(cx));
            assert!(w.open_picker.is_none());
            assert!(w.row_menu.is_some());
            assert!(w.close_top(cx));
            assert!(w.row_menu.is_none());
            assert!(!w.close_top(cx));
            assert!(core.intents.try_recv().is_err());
        });
    }

    #[test]
    fn every_shortcut_parses() {
        assert_eq!(super::fixed().len(), 6);
    }

    #[test]
    fn tab_and_slash_move_the_focus_only_outside_a_text_box() {
        use gpui::{KeyBinding, KeyContext, Keymap, Keystroke, Modifiers};
        use leon_domain::Shortcut;
        // Tab is the message box's default key (QUAL-6), bound as
        // `keys::action` binds it.
        let message = Shortcut::FocusMessage.default_key();
        assert_eq!(message, "tab");
        let mut bindings = super::fixed();
        bindings.push(KeyBinding::new(
            message,
            super::FocusMessage,
            Some(crate::keys::OUTSIDE_TEXT),
        ));
        let keymap = Keymap::new(bindings);
        let root = KeyContext::parse("Root").expect("context");
        let input = KeyContext::parse("Input").expect("context");
        // "/" on a French keyboard is Shift and the ":" key.
        let azerty_slash = Keystroke {
            modifiers: Modifiers::shift(),
            key: ":".into(),
            key_char: Some("/".into()),
        };
        let cases = [
            Keystroke::parse("tab").expect("key"),
            Keystroke::parse("/").expect("key"),
            azerty_slash,
        ];
        for typed in cases {
            let typed = [typed];
            let (outside, _) = keymap.bindings_for_input(&typed, std::slice::from_ref(&root));
            assert_eq!(outside.len(), 1, "{:?} outside a text box", typed[0]);
            let (inside, _) = keymap.bindings_for_input(&typed, &[root.clone(), input.clone()]);
            assert!(inside.is_empty(), "{:?} in a text box", typed[0]);
        }
    }
}
