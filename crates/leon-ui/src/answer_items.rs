//! "Answer" on a list item of an agent's answer (CONV-26): for questions an
//! agent wrote as text, the item hovered shows the action; clicked, it is
//! quoted at the end of the message box, the caret after it.

use gpui::{AnyElement, Context, ElementId, SharedString, WeakEntity, Window, div, prelude::*};
use leon_domain::ConversationId;

use crate::markdown::{closes, fence, markdown};
use crate::theme;
use crate::workspace::{Workspace, text_of};

/// A piece of an answer: markdown between lists, or one top-level list
/// item with its continuation (nested items, indented lines).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Block<'a> {
    Text(&'a str),
    Item(&'a str),
}

/// Whether `line` starts a top-level list item: `-`, `*`, `+` or a number
/// with `.` or `)`, then a space, set in less than 2 spaces. On a
/// paragraph's next line (`in_paragraph`) a numbered one starts a list only
/// at 1, as Markdown has it: `2024. Since then` there is prose.
fn starts_item(line: &str, in_paragraph: bool) -> bool {
    let rest = line.trim_start_matches(' ');
    if line.len() - rest.len() > 1 {
        return false;
    }
    let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let after = match digits {
        0 => rest.strip_prefix(['-', '*', '+']),
        1..=9 if in_paragraph && rest[..digits].parse() != Ok(1_u32) => None,
        1..=9 => rest[digits..].strip_prefix(['.', ')']),
        _ => None,
    };
    after.is_some_and(|a| a.starts_with(' ') || a.is_empty())
}

/// `text` cut at its top-level list items, code blocks kept whole.
pub(crate) fn blocks(text: &str) -> Vec<Block<'_>> {
    fn push<'a>(out: &mut Vec<Block<'a>>, piece: &'a str, item: bool) {
        if item {
            out.push(Block::Item(piece));
        } else if !piece.trim().is_empty() {
            out.push(Block::Text(piece));
        }
    }
    let mut out = Vec::new();
    let (mut start, mut at, mut in_item, mut prev_blank) = (0, 0, false, false);
    let mut in_paragraph = false;
    let mut open: Option<&str> = None;
    for line in text.split_inclusive('\n') {
        let bare = line.trim_end_matches(['\n', '\r']);
        if open.is_none() {
            let item = starts_item(bare, in_paragraph);
            let blank = bare.trim().is_empty();
            let block = bare.starts_with('#') || fence(bare).is_some();
            // Blank lines, indented lines and a paragraph's next line go on.
            let goes_on = blank || bare.starts_with([' ', '\t']) || (!prev_blank && !block);
            if item || (in_item && !goes_on) {
                push(&mut out, &text[start..at], in_item);
                (start, in_item) = (at, item);
            }
            prev_blank = blank;
            in_paragraph = !blank && !in_item && !block;
        }
        if let Some(found) = fence(bare) {
            open = match open {
                Some(start) if closes(start, bare) => None,
                None => Some(found),
                still => still,
            };
        }
        at += line.len();
    }
    push(&mut out, &text[start..], in_item);
    out
}

/// `item` quoted, each line after `> `, its number or bullet kept.
pub(crate) fn quote(item: &str) -> String {
    item.trim_end()
        .lines()
        .map(|line| {
            if line.trim().is_empty() {
                ">".to_owned()
            } else {
                format!("> {line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// What goes at the end of a message box holding `written` to add
/// `quoted`: a blank line before it unless the box is empty, one after.
pub(crate) fn appended(written: &str, quoted: &str) -> String {
    let before = if written.trim().is_empty() || written.ends_with("\n\n") {
        ""
    } else if written.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    format!("{before}{quoted}\n\n")
}

/// An agent's answer: markdown, each top-level list item with "Answer" at
/// its right on hover.
pub(crate) fn agent_answer(
    id: &ElementId,
    conversation: ConversationId,
    text: &str,
    view: &WeakEntity<Workspace>,
) -> AnyElement {
    let blocks = blocks(text);
    if !blocks.iter().any(|b| matches!(b, Block::Item(_))) {
        return markdown(id.clone(), text);
    }
    let mut previous_item = false;
    let children = blocks.into_iter().enumerate().map(|(n, block)| {
        let part = ElementId::Name(format!("{id}-{n}").into());
        let item = matches!(block, Block::Item(_));
        // A list's items as close as in one list; other text a line apart.
        let gap = match (n, item && previous_item) {
            (0, _) => 0.,
            (_, true) => 4.,
            (_, false) => 10.,
        };
        previous_item = item;
        let shown = match block {
            Block::Text(piece) => markdown(part, piece.trim_end()),
            Block::Item(piece) => item_view(&part, piece, conversation, view),
        };
        div().mt(theme::rem(gap)).child(shown).into_any_element()
    });
    div()
        .flex()
        .flex_col()
        .children(children)
        .into_any_element()
}

/// A list item, "Answer" at its right while hovered, its room kept.
fn item_view(
    part: &ElementId,
    piece: &str,
    conversation: ConversationId,
    view: &WeakEntity<Workspace>,
) -> AnyElement {
    let group = SharedString::from(format!("{part}-item"));
    // Quoted on the click only: the item is drawn every frame.
    let (view, item) = (view.clone(), piece.to_owned());
    let answer = crate::widgets::text_action(
        ElementId::Name(format!("{part}-answer").into()),
        "Answer",
        move |_, window, cx| {
            let _ = view.update(cx, |this, cx| {
                this.quote_in_message_box(conversation, &quote(&item), window, cx);
            });
        },
    );
    div()
        .group(group.clone())
        .flex()
        .items_start()
        .gap_2()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(markdown(part.clone(), piece.trim_end())),
        )
        .child(answer.opacity(0.).group_hover(group, |s| s.opacity(1.)))
        .into_any_element()
}

impl Workspace {
    /// Puts `quoted` at the end of conversation `conversation`'s message
    /// box, a blank line after it, the caret there, the box focused.
    pub(crate) fn quote_in_message_box(
        &mut self,
        conversation: ConversationId,
        quoted: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Its transcript shows: its message box is the one shown.
        if self.current_conversation() != Some(conversation) {
            return;
        }
        let written = text_of(&self.composer, cx);
        let added = appended(&written, quoted);
        self.composer.update(cx, |state, cx| {
            state.set_selected_range(written.len()..written.len(), cx);
            state.insert(added, window, cx);
        });
        gpui::Focusable::focus_handle(self.composer.read(cx), cx).focus(window, cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{Block, appended, blocks, quote};

    #[test]
    fn answers_are_cut_at_their_list_items() {
        let text = "Before I go on:\n\n1. Keep the endpoint?\n   It is still called.\n2. Which database?\n   - Postgres\n   - SQLite\n\nThat is all.\n```\n- not an item\n```\n* last\nlazy line\n";
        assert_eq!(
            blocks(text),
            [
                Block::Text("Before I go on:\n\n"),
                Block::Item("1. Keep the endpoint?\n   It is still called.\n"),
                Block::Item("2. Which database?\n   - Postgres\n   - SQLite\n\n"),
                Block::Text("That is all.\n```\n- not an item\n```\n"),
                Block::Item("* last\nlazy line\n"),
            ]
        );
        assert_eq!(blocks("No list here."), [Block::Text("No list here.")]);
        // Not items: a rule, a number without a dot, too deep, a number
        // other than 1 on a paragraph's next line.
        for text in [
            "---",
            "2024 was good",
            "    - code",
            "12345678901. big",
            "The last tag was cut in\n2024. Since then, none.",
        ] {
            assert_eq!(blocks(text), [Block::Text(text)], "{text:?}");
        }
        // At 1 it starts a list there; after a blank line, at any number.
        assert_eq!(
            blocks("Two steps:\n1. Build\n\n2024. Ship\n"),
            [
                Block::Text("Two steps:\n"),
                Block::Item("1. Build\n\n"),
                Block::Item("2024. Ship\n"),
            ]
        );
    }

    /// An item keeps its indented code block (even a line in it that looks
    /// like an item) and its nested list; a fence at the margin ends it.
    #[test]
    fn an_item_keeps_its_code_and_nested_list() {
        let item = "1. Fix:\n\n   ```rust\n2. not an item\n   ```\n\n   Then:\n   - a\n   - b\n";
        let text = format!("{item}```\n- code\n```\n");
        assert_eq!(
            blocks(&text),
            [Block::Item(item), Block::Text("```\n- code\n```\n")]
        );
    }

    #[test]
    fn an_item_is_quoted_with_its_number_at_the_end_of_the_box() {
        let quoted = quote("3. Which database?\n\n   Prod runs Postgres.\n\n");
        assert_eq!(quoted, "> 3. Which database?\n>\n>    Prod runs Postgres.");
        let cases = [
            ("", "> q\n\n"),
            ("  ", "> q\n\n"),
            ("Thanks.", "\n\n> q\n\n"),
            ("Thanks.\n", "\n> q\n\n"),
            ("Thanks.\n\n", "> q\n\n"),
        ];
        for (written, added) in cases {
            assert_eq!(appended(written, "> q"), added, "{written:?}");
        }
    }
}
