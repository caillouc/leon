//! Colours of the theme in use (SETTINGS-7, design.md, Colour): every
//! colour in the UI comes from here. The default is GitHub's Primer dark
//! palette, as GitHub Copilot's app uses it; each theme's values are in
//! [`palettes`].

mod palettes;

use std::sync::atomic::{AtomicUsize, Ordering};

use gpui::{Rgba, rgb, rgba};
use leon_domain::Theme;

pub(crate) use palettes::Palette;

/// The theme in use, by its place in [`Theme::ALL`]: read by every token,
/// on any thread, without a context.
static CURRENT: AtomicUsize = AtomicUsize::new(0);

/// Makes `theme` the one in use; `true` when it changed.
pub fn set(theme: Theme) -> bool {
    let ix = Theme::ALL.iter().position(|t| *t == theme).unwrap_or(0);
    CURRENT.swap(ix, Ordering::Relaxed) != ix
}

/// `theme`'s colours, for a preview of a theme not in use.
pub(crate) fn palette_of(theme: Theme) -> &'static Palette {
    palettes::of(theme)
}

fn palette() -> &'static Palette {
    let theme = Theme::ALL
        .get(CURRENT.load(Ordering::Relaxed))
        .copied()
        .unwrap_or_default();
    palettes::of(theme)
}

/// Window background.
pub fn window() -> Rgba {
    rgba(palette().window)
}
/// Side panes background.
pub fn panel() -> Rgba {
    rgba(palette().panel)
}
/// Raised surfaces: inputs, buttons, chips.
pub fn surface() -> Rgba {
    rgba(palette().surface)
}
/// Hovered rows and buttons.
pub fn surface_2() -> Rgba {
    rgba(palette().surface_2)
}
/// Menus, pickers' lists and hover lists, with a strong border: darker
/// than everything in the default theme, as GitHub's overlays.
pub fn overlay() -> Rgba {
    rgba(palette().overlay)
}
/// Hairlines.
pub fn border() -> Rgba {
    rgba(palette().border)
}
/// Stronger borders: cards, menus.
pub fn border_strong() -> Rgba {
    rgba(palette().border_strong)
}
/// Main text.
pub fn fg() -> Rgba {
    rgba(palette().fg)
}
/// Secondary text.
pub fn fg_muted() -> Rgba {
    rgba(palette().fg_muted)
}
/// Hints, empty states, section labels.
pub fn fg_faint() -> Rgba {
    rgba(palette().fg_faint)
}
/// Accent: selection, primary buttons, running.
pub fn accent() -> Rgba {
    rgba(palette().accent)
}
/// Accent wash behind selected rows.
pub fn accent_soft() -> Rgba {
    rgba(palette().accent_soft)
}
/// Text on accent backgrounds.
pub fn on_accent() -> Rgba {
    rgba(palette().on_accent)
}
/// Needs attention: questions, pending.
pub fn warn() -> Rgba {
    rgba(palette().warn)
}
/// Errors, removed lines.
pub fn err() -> Rgba {
    rgba(palette().err)
}
/// Success, added lines, open pull requests.
pub fn ok() -> Rgba {
    rgba(palette().ok)
}
/// Merged pull requests.
pub fn merged() -> Rgba {
    rgba(palette().merged)
}
/// Background of an added line: a clear green, not the muted one of
/// text, so it reads as green on the dark background.
pub fn add_bg() -> Rgba {
    rgba(palette().add_bg)
}
/// Line-number gutter of an added line.
pub fn add_gutter() -> Rgba {
    rgba(palette().add_gutter)
}
/// Background of a removed line: a clear red, likewise.
pub fn del_bg() -> Rgba {
    rgba(palette().del_bg)
}
/// Line-number gutter of a removed line.
pub fn del_gutter() -> Rgba {
    rgba(palette().del_gutter)
}

/// Width of the reading column: a transcript, its composer, an item's
/// details. Centred in its pane, wider in a wider one
/// ([`crate::widgets::centered`]).
pub const COLUMN: f32 = 860.;

/// Monospace font for code, paths and diffs.
pub const MONO: &str = if cfg!(target_os = "macos") {
    "Menlo"
} else if cfg!(windows) {
    "Consolas"
} else {
    "DejaVu Sans Mono"
};

/// A color from six hex digits (`d73a4a`), as GitHub gives labels.
pub fn hex(digits: &str) -> Option<Rgba> {
    let value = u32::from_str_radix(digits.trim_start_matches('#'), 16).ok()?;
    (digits.trim_start_matches('#').len() == 6).then(|| rgb(value))
}

/// Board columns' colours, in the colours pull requests use, as each name
/// means it: backlog grey (like a draft), to do blue, in progress amber, in
/// review or QA green (like a ready pull request), done or in production
/// purple (like merged). Two columns never share a colour: in board order,
/// each column first gets the colour its name means unless an earlier one
/// took it; the others then get the colours no column has. Never red: red means an
/// error. `columns` are (name, place on the board).
pub fn status_colors(columns: &[(&str, usize)]) -> Vec<Rgba> {
    let palette = [
        fg_muted(),
        accent(),
        warn(),
        ok(),
        merged(),
        rgb(0x0039_c5cf),
        rgb(0x00db_6d28),
        rgb(0x00db_61a2),
    ];
    let mut order: Vec<usize> = (0..columns.len()).collect();
    order.sort_by_key(|&i| columns[i].1);
    let mut colors: Vec<Option<Rgba>> = vec![None; columns.len()];
    // First the colours names mean, then the rest from what is left.
    for &i in &order {
        if let Some(color) = meaning(columns[i].0).filter(|c| !colors.contains(&Some(*c))) {
            colors[i] = Some(color);
        }
    }
    for &i in &order {
        if colors[i].is_none() {
            colors[i] = palette
                .iter()
                .copied()
                .find(|c| !colors.contains(&Some(*c)));
        }
    }
    colors
        .into_iter()
        .map(|c| c.unwrap_or_else(fg_muted))
        .collect()
}

/// The colour a column's name means, if any.
fn meaning(name: &str) -> Option<Rgba> {
    let name = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    Some(
        if has(&[
            "done", "closed", "merged", "shipped", "complete", "released", "prod", "deployed",
        ]) {
            merged()
        } else if has(&["review", "qa", "test", "validat"]) {
            ok()
        } else if has(&["progress", "doing", "wip", "working", "dev"]) {
            warn()
        } else if has(&["backlog", "icebox", "triage", "later", "someday"]) {
            fg_muted()
        } else if has(&["todo", "to do", "ready", "next", "planned", "selected"]) {
            accent()
        } else {
            return None;
        },
    )
}

/// A board option's GitHub colour (`BLUE`, `RED`…) in the app's palette.
/// Red shows as a deeper orange: red means an error.
pub fn github_color(name: &str) -> Option<Rgba> {
    Some(match name.to_ascii_uppercase().as_str() {
        "GRAY" => fg_muted(),
        "BLUE" => accent(),
        "GREEN" => ok(),
        "YELLOW" => warn(),
        "RED" => rgb(0x00f7_794b),
        "ORANGE" => rgb(0x00ed_8326),
        "PINK" => rgb(0x00e5_7bb2),
        "PURPLE" => merged(),
        _ => return None,
    })
}

/// Dims the window behind a drawer: the theme's darkest, at 60 %.
pub fn scrim() -> Rgba {
    rgba(palette().scrim)
}

/// An agent's colour in the flow diagram, by its place among the
/// flow's agents.
pub fn agent_color(index: usize) -> Rgba {
    // GitHub's label colours (dark).
    const PALETTE: [u32; 8] = [
        0x004d_a0ff, // blue
        0x00b6_87f7, // purple
        0x001c_b0ab, // teal
        0x00d3_910d, // yellow
        0x00e5_7bb2, // pink
        0x0041_b445, // green
        0x00ed_8326, // orange
        0x0007_ace4, // cyan
    ];
    rgb(PALETTE[index % PALETTE.len()])
}

/// A colour of [`agent_color`]'s for a name (a repository, a login): the
/// same name, the same colour, everywhere.
pub fn name_color(name: &str) -> Rgba {
    agent_color(name.bytes().map(usize::from).sum())
}

/// Gives the widget library (inputs, menus, scrollbars) Leon's colours:
/// a focused text box looks as it does unfocused, no blue, no halo.
pub fn install(cx: &mut gpui::App) {
    use gpui::Hsla;
    let theme = gpui_component::Theme::global_mut(cx);
    let hsla = |c: Rgba| Hsla::from(c);
    theme.background = hsla(window());
    theme.foreground = hsla(fg());
    theme.muted_foreground = hsla(fg_muted());
    theme.border = hsla(border());
    theme.input = hsla(border_strong());
    theme.ring = hsla(border_strong());
    // No halo round a focused control either: a text box looks the same
    // focused or not, as the message box does.
    theme.focus_ring = false;
    theme.popover = hsla(overlay());
    theme.secondary = hsla(surface_2());
    theme.accent = hsla(surface_2());
    theme.caret = hsla(fg());
    theme.selection = hsla(Rgba {
        a: 0.35,
        ..accent()
    });
    // Tables in messages: the app's surfaces, a tinted header, rows apart.
    theme.table = hsla(surface());
    theme.table_even = hsla(panel());
    theme.table_head = hsla(surface_2());
    theme.table_head_foreground = hsla(fg());
    theme.table_hover = hsla(surface_2());
    theme.table_row_border = hsla(border());
    theme.table_active = hsla(accent_soft());
    theme.table_active_border = hsla(accent());
    // The base layer (markdown, tables) reads its own copy of the colours:
    // bring it in line, or tables keep the stock near-black surface.
    let tokens = theme.semantic_tokens();
    theme.apply_semantic_tokens(&tokens);
    gpui_component::Theme::sync_base(cx);
}

/// A size given in pixels at 100 %, which grows with the app's zoom
/// (SETTINGS-2): the window's rem is 16 px times the zoom. Text, icons,
/// spacing and widths use it; the flow diagram keeps pixels, under its own
/// zoom.
pub fn rem(size: f32) -> gpui::Rems {
    gpui::rems(size / 16.)
}

#[cfg(test)]
mod tests {
    use super::{accent, err, fg_muted, github_color, merged, ok, rgb, status_colors, warn};

    #[test]
    fn board_columns_get_their_meaning_and_never_share_a_colour() {
        let one = |name: &str| status_colors(&[(name, 0)])[0];
        let cases = [
            ("Backlog", fg_muted()),
            ("Todo", accent()),
            ("Ready", accent()),
            ("In progress", warn()),
            ("In DEV", warn()),
            ("In review", ok()),
            ("In QA | to validate", ok()),
            ("Done", merged()),
            ("In PROD | tech to validate", merged()),
        ];
        for (name, colour) in cases {
            assert_eq!(one(name), colour, "{name}");
        }
        // A real board: "To do" and "In PROD" used to share blue.
        let board = [
            ("Backlog", 0),
            ("To do", 1),
            ("In DEV", 2),
            ("In progress", 3),
            ("In review", 4),
            ("In QA | to validate", 5),
            ("In PROD | tech to validate", 6),
            ("Blocked by legal", 7),
        ];
        let colors = status_colors(&board);
        for (i, a) in colors.iter().enumerate() {
            assert_ne!(*a, err(), "{}", board[i].0);
            for (j, b) in colors.iter().enumerate().skip(i + 1) {
                assert_ne!(a, b, "{} and {}", board[i].0, board[j].0);
            }
        }
        // The earlier column keeps the colour its name means.
        assert_eq!((colors[2], colors[4]), (warn(), ok()));
    }

    #[test]
    fn github_colours_map_to_the_palette_without_red() {
        let cases = [
            // GitHub's coral and orange label colours.
            ("RED", Some(rgb(0x00f7_794b))),
            ("orange", Some(rgb(0x00ed_8326))),
            ("YELLOW", Some(warn())),
            ("BLUE", Some(accent())),
            ("GREEN", Some(ok())),
            ("PURPLE", Some(merged())),
            ("GRAY", Some(fg_muted())),
            ("TEAL", None),
        ];
        for (name, expected) in cases {
            assert_eq!(github_color(name), expected, "{name}");
            assert_ne!(github_color(name), Some(err()), "{name}");
        }
    }
}
