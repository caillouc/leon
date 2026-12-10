//! Leon's user interface (P1). The only crate that uses GPUI.
//!
//! Renders the core's snapshots and turns input into intents.
//!
//! Must not: do I/O, or hold business rules. Patterns to copy live in
//! `docs/ui-recipes.md`.

#![allow(
    clippy::too_many_lines,
    reason = "GPUI element trees are long builder chains; views are split by meaning, not by line count"
)]

mod agent_color;
mod answer_items;
mod answer_sheet;
mod attach;
mod baseline_view;
mod click_slop;
mod clipboard;
mod composer;
mod diff_drawer;
mod diff_rows;
mod diff_split;
mod diff_sticky;
mod diff_view;
mod doctor;
mod draft_markdown;
mod drafts;
mod drag_line;
mod drawer;
mod first_steps;
mod flash;
mod flow;
mod flow_card;
mod flow_model;
mod flow_paint;
mod flow_pane;
mod flow_prs;
mod flow_row;
mod flow_tabs;
mod flow_weight;
mod form;
mod game;
mod game_keys;
mod gh_detail;
mod gh_rows;
mod github;
mod history;
mod host_login;
mod host_words;
mod icons;
mod info_rail;
mod info_refs;
mod keys;
mod known_doing;
mod known_page;
mod known_view;
mod learned_edit;
mod learned_info;
mod left;
mod leon_mouse;
mod limits_view;
mod links;
mod live_lines;
mod markdown;
mod members_view;
mod message_input;
mod name_pill;
mod nav;
mod notify;
mod numbers_view;
mod page_model;
mod panes;
mod picker;
mod pr_page;
mod pr_thread;
mod pr_view;
mod presence;
#[cfg(feature = "preview")]
pub mod preview;
#[cfg(feature = "preview")]
mod preview_game;
mod question_card;
mod queued;
mod quote_menu;
mod repositories_model;
mod repositories_page;
mod reviewed;
mod right;
mod right_folders;
mod row_menu;
#[cfg(all(test, feature = "preview"))]
mod selection_tests;
mod settings_agents;
mod settings_fold;
mod settings_keys;
mod settings_pickers;
mod settings_view;
mod shell;
mod shortcuts;
mod sound;
mod spinner;
mod sprints;
mod steady;
mod suggestion;
mod syntax;
#[cfg(test)]
mod test_data;
mod theme;
mod tldr;
mod todo_info;
mod todo_text;
mod todo_undo;
mod todos_view;
mod tool_rows;
mod tools_view;
mod touched_info;
mod transcript;
mod update_view;
mod widgets;
mod work_view;
mod workspace;
mod workspace_page;
#[cfg(all(test, feature = "preview"))]
mod workspace_page_tests;
#[cfg(all(test, feature = "preview"))]
mod workspace_tests;

use std::time::Instant;

use gpui::{App, AppContext as _, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};
use gpui_component::{Theme, ThemeMode};
use leon_core::CoreHandle;

pub use crate::icons::Assets;
use crate::workspace::Workspace;

/// Opens Leon's window and runs the UI until the user quits.
///
/// `started` is when the process started; the first frame logs the startup
/// time against it.
pub fn run(core: CoreHandle, started: Instant) {
    gpui_platform::application()
        .with_assets(icons::Assets)
        .run(move |cx: &mut App| {
            gpui_component::init(cx);
            shortcuts::install(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            theme::install(cx);
            let bounds = Bounds::centered(None, size(px(1360.), px(860.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Leon".into()),
                    ..TitlebarOptions::default()
                }),
                ..WindowOptions::default()
            };
            let opened = cx.open_window(options, |window, cx| {
                let workspace = cx.new(|cx| Workspace::new(&core, started, window, cx));
                // Shortcuts reach the workspace before anything is clicked.
                let focus = workspace.read(cx).focus.clone();
                focus.focus(window, cx);
                cx.new(|cx| crate::shell::root(workspace, window, cx))
            });
            if let Err(error) = opened {
                tracing::error!(%error, "could not open the window");
                cx.quit();
                return;
            }
            cx.on_window_closed(|cx, _window| cx.quit()).detach();
            cx.activate(true);
        });
}
