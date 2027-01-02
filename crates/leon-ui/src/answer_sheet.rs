//! The answer sheet (CONV-25): the questions an agent asked with
//! `ask_questions`, above the message box, which stays usable. Per question its
//! title, its context, its expected answers as choices plus "Not sure", and
//! a box for the user's own words.
//!
//! What the user writes there is kept per conversation while Leon runs, as
//! the message box's drafts are (CONV-1).

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, Entity, Focusable as _, ScrollHandle, Subscription, Window, point,
    prelude::*, px,
};
use gpui_component::input::{InputEvent, TextareaState};
use leon_core::{ConversationView, Intent};
use leon_domain::{AskedQuestion, ConversationId, QuestionAnswer};

use crate::workspace::Workspace;

/// The answer being written to one question.
pub(crate) struct Answering {
    /// The question's title: one asked again under its number is another.
    title: String,
    choice: Option<String>,
    words: Entity<TextareaState>,
    _changed: Subscription,
}

impl Answering {
    /// Check the input in place. Copy the text only when sending.
    fn given(&self, cx: &App) -> bool {
        self.choice.is_some() || has_words(self.words.read(cx))
    }

    fn set_choice(&mut self, choice: Option<String>, window: &mut Window, cx: &mut App) {
        if self.choice.is_some() != choice.is_some() {
            let hint = if choice.is_some() {
                "Add a note (optional)"
            } else {
                "Your answer"
            };
            self.words
                .update(cx, |input, cx| input.set_placeholder(hint, window, cx));
        }
        self.choice = choice;
    }
}

fn has_words(input: &TextareaState) -> bool {
    input.text().chunks().any(|chunk| !chunk.trim().is_empty())
}

/// The drafts and scroll follow their conversation, even while hidden.
pub(crate) type Sheets = HashMap<ConversationId, Sheet>;

#[derive(Default)]
pub(crate) struct Sheet {
    asked: Arc<[AskedQuestion]>,
    answers: BTreeMap<u32, Answering>,
    scroll: ScrollHandle,
}

/// The row and each agent box count all visible questions when a sheet
/// is present. Native cards alone retain their usual "Needs you" label.
pub(crate) fn questions_for_you<'a>(
    agents: impl IntoIterator<Item = &'a ConversationView>,
) -> Option<String> {
    let (mut sheet, mut native) = (0, 0);
    for agent in agents {
        sheet += agent.asked.len();
        native += usize::from(agent.question.is_some());
    }
    let count = sheet + native;
    match (sheet, count) {
        (0, _) => None,
        (_, 1) => Some("1 question for you".to_owned()),
        _ => Some(format!("{count} questions for you")),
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
            self.sheets.remove(&s.conversation.id);
            return None;
        }
        self.sync_sheet(s.conversation.id, &s.asked, window, cx);
        Some(self.asked_sheet(s.conversation.id, &s.asked, window, cx))
    }

    /// Keeps an answer for each question `asked`, and none for others: a
    /// question asked again under the same number starts empty; asked
    /// again with other choices, it keeps no choice it no longer offers.
    pub(crate) fn sync_sheet(
        &mut self,
        conversation: ConversationId,
        asked: &Arc<[AskedQuestion]>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = self.sheets.entry(conversation).or_default();
        if Arc::ptr_eq(&state.asked, asked) {
            return;
        }
        state.asked = Arc::clone(asked);
        let sheet = &mut state.answers;
        sheet.retain(|number, a| {
            let Some(q) = asked
                .iter()
                .find(|q| q.number == *number && q.title == a.title)
            else {
                return false;
            };
            if a.choice.as_ref().is_some_and(|c| !q.offers(c)) {
                a.set_choice(None, window, cx);
            }
            true
        });
        for q in asked.iter() {
            if sheet.contains_key(&q.number) {
                continue;
            }
            let words = cx.new(|cx| {
                TextareaState::new(window, cx)
                    .auto_grow(1, 6)
                    .placeholder("Your answer")
            });
            // The input repaints itself. Only a change in completion can
            // change the count, check mark or send button.
            let mut was_given = false;
            let changed = cx.subscribe(&words, move |_, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let given = has_words(input.read(cx));
                    if given != was_given {
                        was_given = given;
                        cx.notify();
                    }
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
    pub(crate) fn choose(
        &mut self,
        conversation: ConversationId,
        number: u32,
        choice: &str,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(a) = self
            .sheets
            .get_mut(&conversation)
            .and_then(|s| s.answers.get_mut(&number))
        {
            let picked = (a.choice.as_deref() != Some(choice)).then(|| choice.to_owned());
            a.set_choice(picked, window, cx);
        }
    }

    /// The answers given on conversation `conversation`'s sheet.
    fn sheet_answers(&self, conversation: ConversationId, cx: &App) -> Vec<QuestionAnswer> {
        self.sheets.get(&conversation).map_or_default(|sheet| {
            sheet
                .answers
                .iter()
                .filter(|(_, a)| a.given(cx))
                .map(|(number, a)| QuestionAnswer {
                    number: *number,
                    title: a.title.clone(),
                    choice: a.choice.clone(),
                    words: a.words.read(cx).text().to_string(),
                })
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
        self.core
            .send(Intent::AnswerQuestions(conversation, answers));
        self.composer.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    /// "Skip the rest": its questions no longer wait. The sheet drops what
    /// was typed once the core drops them (the next snapshot), so a failed
    /// save loses nothing typed.
    fn skip_questions(&mut self, conversation: ConversationId, cx: &mut Context<Self>) {
        let Some(s) = self.snapshot.conversations.get(&conversation) else {
            return;
        };
        self.core
            .send(Intent::SkipQuestions(conversation, s.asked.to_vec()));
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
        let stops = sheet.answers.len() + 1;
        let at = from
            .and_then(|n| sheet.answers.keys().position(|m| *m == n))
            .unwrap_or(stops - 1);
        let next = if back {
            (at + stops - 1) % stops
        } else {
            (at + 1) % stops
        };
        if let Some(a) = sheet.answers.values().nth(next) {
            a.words.focus_handle(cx).focus(window, cx);
            scroll_to_answer(&sheet.scroll, next);
        } else {
            self.composer.focus_handle(cx).focus(window, cx);
        }
        cx.notify();
        true
    }

    /// The answers being written on conversation `conversation`'s sheet,
    /// while it shows.
    fn shown_sheet(&self, conversation: ConversationId) -> Option<&Sheet> {
        let s = self.snapshot.conversations.get(&conversation)?;
        self.sheets
            .get(&conversation)
            .filter(|sheet| Arc::ptr_eq(&s.asked, &sheet.asked))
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
        !self.drawer_open()
            && self.shown_sheet(conversation).is_some_and(|sheet| {
                !crate::keys::text_focused(window)
                    || sheet
                        .answers
                        .values()
                        .any(|a| a.words.focus_handle(cx).is_focused(window))
            })
    }

    /// Drops the answers of conversations gone, and their sheets' scroll.
    pub(crate) fn prune_sheets(&mut self) {
        let conversations = &self.snapshot.conversations;
        self.sheets
            .retain(|id, _| conversations.get(id).is_some_and(|s| !s.asked.is_empty()));
    }
}

mod look;

#[cfg(all(test, feature = "preview"))]
mod tests;
