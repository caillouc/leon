//! The answer sheet (CONV-25): the questions an agent asked with
//! `ask_questions`, above the message box, which stays usable. Per question its
//! title, its context, its expected answers as choices plus "Not sure", and
//! a box for the user's own words.
//!
//! What the user writes there is kept per conversation while Leon runs, as
//! the message box's drafts are (CONV-1).

use std::collections::{BTreeMap, HashMap};

use gpui::{
    AnyElement, App, Context, Entity, Focusable as _, ScrollHandle, Subscription, Window, point,
    prelude::*, px,
};
use gpui_component::input::{InputEvent, TextareaState};
use leon_core::{ConversationView, Intent};
use leon_domain::{AskedQuestion, ConversationId, NOT_SURE, QuestionAnswer};

use crate::workspace::{Workspace, text_of};

/// The answer being written to one question.
pub(crate) struct Answering {
    /// The question's title: one asked again under its number is another.
    title: String,
    choice: Option<String>,
    words: Entity<TextareaState>,
    _changed: Subscription,
}

/// The answers being written, by conversation and question number; each
/// conversation's sheet scrolls on its own.
#[derive(Default)]
pub(crate) struct Sheets {
    answers: HashMap<ConversationId, BTreeMap<u32, Answering>>,
    scrolls: HashMap<ConversationId, ScrollHandle>,
}

/// How a row or a box says how many questions wait: "3 questions for you".
pub(crate) fn questions_for_you(n: usize) -> String {
    if n == 1 {
        "1 question for you".to_owned()
    } else {
        format!("{n} questions for you")
    }
}

/// How many of `count` questions start out of sight above and below
/// `scroll`'s area, as its last layout placed them: their title hidden.
pub(crate) fn out_of_sight(scroll: &ScrollHandle, count: usize) -> (usize, usize) {
    let (area, shift) = (scroll.bounds(), scroll.offset().y);
    (0..count)
        .filter_map(|ix| scroll.bounds_for_item(ix))
        .fold((0, 0), |(above, below), b| {
            let top = b.top() + shift;
            // A question scrolled to sits at the top, give or take rounding.
            let hidden_above = top < area.top() - px(1.);
            (
                above + usize::from(hidden_above),
                below + usize::from(top >= area.bottom()),
            )
        })
}

/// Scrolls `scroll` so question `ix`'s answer box shows: the whole
/// question, or its end (where the box is) when taller than the area.
fn scroll_to_answer(scroll: &ScrollHandle, ix: usize) {
    let area = scroll.bounds();
    match scroll.bounds_for_item(ix) {
        Some(b) if b.size.height > area.size.height => {
            scroll.set_offset(point(scroll.offset().x, area.bottom() - b.bottom()));
        }
        _ => scroll.scroll_to_item(ix),
    }
}

impl Workspace {
    /// The sheet of conversation `s`: the questions its agent asked, if any.
    pub(crate) fn question_sheet(
        &mut self,
        s: &ConversationView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if s.asked.is_empty() {
            // All answered or skipped: a question asked again later starts
            // empty, never with an answer already sent.
            self.sheets.answers.remove(&s.conversation.id);
            self.sheets.scrolls.remove(&s.conversation.id);
            return None;
        }
        Some(self.asked_sheet(s.conversation.id, &s.asked, window, cx))
    }

    /// Keeps an answer for each question `asked`, and none for others: a
    /// question asked again under the same number starts empty; asked
    /// again with other choices, it keeps no choice it no longer offers.
    pub(crate) fn sync_sheet(
        &mut self,
        conversation: ConversationId,
        asked: &[AskedQuestion],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let sheet = self.sheets.answers.entry(conversation).or_default();
        sheet.retain(|number, a| {
            let Some(q) = asked
                .iter()
                .find(|q| q.number == *number && q.title == a.title)
            else {
                return false;
            };
            let offered = |c: &String| c == NOT_SURE || q.choices.contains(c);
            a.choice = a.choice.take().filter(offered);
            true
        });
        for q in asked {
            if sheet.contains_key(&q.number) {
                continue;
            }
            let placeholder = if q.choices.is_empty() {
                "Your answer"
            } else {
                "Or in your own words"
            };
            let words = cx.new(|cx| {
                TextareaState::new(window, cx)
                    .auto_grow(1, 6)
                    .placeholder(placeholder)
            });
            // "k of N answered" follows the typing.
            let changed = cx.subscribe(&words, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            });
            sheet.insert(
                q.number,
                Answering {
                    title: q.title.clone(),
                    choice: None,
                    words,
                    _changed: changed,
                },
            );
        }
    }

    /// Picks `choice` for question `number`, or drops it when picked.
    pub(crate) fn choose(&mut self, conversation: ConversationId, number: u32, choice: &str) {
        if let Some(a) = self
            .sheets
            .answers
            .get_mut(&conversation)
            .and_then(|s| s.get_mut(&number))
        {
            a.choice = (a.choice.as_deref() != Some(choice)).then(|| choice.to_owned());
        }
    }

    /// The answers given on conversation `conversation`'s sheet.
    fn sheet_answers(&self, conversation: ConversationId, cx: &App) -> Vec<QuestionAnswer> {
        self.sheets
            .answers
            .get(&conversation)
            .map_or_default(|sheet| {
                sheet
                    .iter()
                    .map(|(number, a)| QuestionAnswer {
                        number: *number,
                        title: a.title.clone(),
                        choice: a.choice.clone(),
                        words: text_of(&a.words, cx),
                    })
                    .filter(QuestionAnswer::is_given)
                    .collect()
            })
    }

    /// Sends the answers given as one message; the sheet drops them once
    /// the core says they are sent (the next snapshot), so a failed save
    /// loses nothing typed.
    pub(crate) fn send_answers(
        &mut self,
        conversation: ConversationId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let answers = self.sheet_answers(conversation, cx);
        if answers.is_empty() {
            return;
        }
        self.core.send(Intent::AnswerQuestions {
            conversation,
            answers,
        });
        self.composer.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    /// "Skip the rest": its questions no longer wait. The sheet drops what
    /// was typed once the core drops them (the next snapshot), so a failed
    /// save loses nothing typed.
    fn skip_questions(&mut self, conversation: ConversationId, cx: &mut Context<Self>) {
        self.core.send(Intent::SkipQuestions(conversation));
        cx.notify();
    }

    /// Puts the keyboard in the answer after (or before, `back`) question
    /// `from`'s, or the message box's (`None`): the answers and the message
    /// box go round, scrolled into sight. Whether the sheet shows to do it.
    pub(crate) fn focus_answer(
        &mut self,
        conversation: ConversationId,
        from: Option<u32>,
        back: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(sheet) = self.shown_sheet(conversation) else {
            return false;
        };
        let numbers: Vec<u32> = sheet.keys().copied().collect();
        // The message box is the last stop, after every answer.
        let stops = numbers.len() + 1;
        let at = from
            .and_then(|n| numbers.iter().position(|m| *m == n))
            .unwrap_or(numbers.len());
        let next = if back {
            (at + stops - 1) % stops
        } else {
            (at + 1) % stops
        };
        if let Some(number) = numbers.get(next) {
            sheet[number].words.focus_handle(cx).focus(window, cx);
            if let Some(scroll) = self.sheets.scrolls.get(&conversation) {
                scroll_to_answer(scroll, next);
            }
        } else {
            self.composer.focus_handle(cx).focus(window, cx);
        }
        cx.notify();
        true
    }

    /// The answers being written on conversation `conversation`'s sheet,
    /// while it shows.
    fn shown_sheet(&self, conversation: ConversationId) -> Option<&BTreeMap<u32, Answering>> {
        let s = self.snapshot.conversations.get(&conversation)?;
        (!s.asked.is_empty())
            .then(|| self.sheets.answers.get(&conversation))
            .flatten()
    }

    /// Whether the keyboard is on the shown conversation's sheet, or on
    /// nothing while one shows: Send answers then sends its answers. Never
    /// while a dialog or drawer is open above it: the key is that one's.
    pub(crate) fn sheet_has_keys(
        &self,
        conversation: ConversationId,
        window: &Window,
        cx: &App,
    ) -> bool {
        let covered = self.learned_edit.is_some()
            || self.right.drawer.is_some()
            || self.snapshot.detail.is_some()
            || self.members.folders_of.is_some();
        !covered
            && self.shown_sheet(conversation).is_some_and(|sheet| {
                !crate::keys::text_focused(window)
                    || sheet
                        .values()
                        .any(|a| a.words.focus_handle(cx).is_focused(window))
            })
    }

    /// The screenshot's sheet: the first question's first choice picked,
    /// words for the second, the keyboard in question `focus`'s box,
    /// scrolled to it.
    #[cfg(feature = "preview")]
    pub(crate) fn preview_sheet(
        &mut self,
        conversation: ConversationId,
        focus: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(asked) = self
            .snapshot
            .conversations
            .get(&conversation)
            .map(|s| s.asked.clone())
        else {
            return;
        };
        self.sync_sheet(conversation, &asked, window, cx);
        let scroll = self.sheets.scrolls.entry(conversation).or_default().clone();
        let Some(sheet) = self.sheets.answers.get_mut(&conversation) else {
            return;
        };
        for (ix, (number, a)) in sheet.iter_mut().enumerate() {
            if ix == 0 {
                a.choice = asked.first().and_then(|q| q.choices.first().cloned());
            } else if ix == 1 {
                crate::message_input::write_in(
                    &a.words,
                    "v2.3.0: the old key still works as an alias".into(),
                    window,
                    cx,
                );
            }
            if *number == focus {
                a.words.focus_handle(cx).focus(window, cx);
                scroll_to_answer(&scroll, ix);
            }
        }
    }

    /// Drops the answers of conversations gone, and their sheets' scroll.
    pub(crate) fn prune_sheets(&mut self) {
        let conversations = &self.snapshot.conversations;
        let sheets = &mut self.sheets;
        sheets
            .answers
            .retain(|id, _| conversations.get(id).is_some_and(|s| !s.asked.is_empty()));
        sheets
            .scrolls
            .retain(|id, _| sheets.answers.contains_key(id));
    }
}

mod look;

#[cfg(all(test, feature = "preview"))]
mod tests;
