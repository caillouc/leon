//! `ask_questions` (CONV-23): an agent asks the user its questions; Leon
//! keeps them on the answer sheet and the call returns at once, the
//! answers coming later as the user's message.

use leon_core::ports::AppToolCall;
use leon_domain::{AskedQuestion, NOT_SURE};
use serde_json::{Value, json};

use crate::tools::{ToolError, optional_text, optional_texts, text};

pub(crate) const ASK_QUESTIONS: &str = "ask_questions";

/// `ask_questions` in `tools/list`.
pub(crate) fn tool() -> Value {
    json!({
        "name": ASK_QUESTIONS,
        "description": "Ask the user your questions. Leon shows them on a sheet: each \
            question with the answers you expect as choices, plus \"Not sure\" and a box for \
            the user's own words. Returns at once, without the answers: end your turn after \
            it, without repeating the questions in your answer. The user answers in a later \
            message starting `Answers to your questions:`, one line per answered question \
            (`<number>. <title> → <answer>`), then `Not answered yet:` and the numbers left. \
            Ask all your questions in one call: a new call replaces the questions still \
            waiting.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "questions": {
                    "type": "array",
                    "minItems": 1,
                    "maxItems": MAX_QUESTIONS,
                    "description": "The questions, in the order to answer them; numbered \
                        from 1 in this order.",
                    "items": {
                        "type": "object",
                        "properties": {
                            "title": {
                                "type": "string",
                                "maxLength": MAX_TEXT,
                                "description": "The question, one short sentence.",
                            },
                            "context": {
                                "type": "string",
                                "maxLength": MAX_TEXT,
                                "description": "One line the user needs to answer it, if \
                                    any: what it changes, what you found.",
                            },
                            "choices": {
                                "type": "array",
                                "maxItems": MAX_CHOICES,
                                "items": { "type": "string", "maxLength": MAX_CHOICE },
                                "description": "The answers you expect, each a few words, \
                                    the one you recommend first. Leave it out for an open \
                                    question.",
                            },
                        },
                        "required": ["title"],
                    },
                },
            },
            "required": ["questions"],
        },
    })
}

/// At most this many questions in a call…
const MAX_QUESTIONS: usize = 20;
/// …characters in a title or a context…
const MAX_TEXT: usize = 300;
/// …choices to a question, and characters in a choice: what a sheet shows.
const MAX_CHOICES: usize = 8;
const MAX_CHOICE: usize = 100;

/// An `ask_questions` call's arguments: each question numbered in its order.
pub(crate) fn parse(arguments: &Value) -> Result<AppToolCall, ToolError> {
    let items = arguments
        .get("questions")
        .and_then(Value::as_array)
        .filter(|items| !items.is_empty())
        .ok_or_else(|| too("`questions` is required: a non-empty list of questions"))?;
    if items.len() > MAX_QUESTIONS {
        return Err(too(&format!("`questions`: at most {MAX_QUESTIONS}")));
    }
    let questions = (1u32..)
        .zip(items)
        .map(|(number, item)| {
            question(number, item).map_err(|error| match error {
                ToolError::Arguments(why) => too(&format!("question {number}: {why}")),
                ToolError::Unknown => ToolError::Unknown,
            })
        })
        .collect::<Result<_, _>>()?;
    Ok(AppToolCall::AskQuestions(questions))
}

/// Question `number`, its texts trimmed and within their limits; "Not
/// sure", every question's own, and a choice given twice left out.
fn question(number: u32, item: &Value) -> Result<AskedQuestion, ToolError> {
    let title = text(item, "title")?.trim().to_owned();
    let context = optional_text(item, "context")?.map(|c| c.trim().to_owned());
    let mut choices: Vec<String> = Vec::new();
    for choice in optional_texts(item, "choices")?.unwrap_or_default() {
        let choice = choice.trim();
        let shown = |c: &str| c.eq_ignore_ascii_case(choice);
        if !choice.is_empty() && !shown(NOT_SURE) && !choices.iter().any(|c| shown(c)) {
            choices.push(choice.to_owned());
        }
    }
    let long = |text: &str, max: usize| text.chars().count() > max;
    if long(&title, MAX_TEXT) || context.as_deref().is_some_and(|c| long(c, MAX_TEXT)) {
        return Err(too(&format!(
            "`title` and `context` at most {MAX_TEXT} characters"
        )));
    }
    if choices.len() > MAX_CHOICES || choices.iter().any(|c| long(c, MAX_CHOICE)) {
        return Err(too(&format!(
            "at most {MAX_CHOICES} `choices` of {MAX_CHOICE} characters"
        )));
    }
    Ok(AskedQuestion {
        number,
        title,
        context,
        choices,
    })
}

fn too(message: &str) -> ToolError {
    ToolError::Arguments(message.to_owned())
}

#[cfg(test)]
mod tests {
    use leon_core::ports::AppToolCall;
    use leon_domain::AskedQuestion;
    use serde_json::json;

    use super::parse;
    use crate::tools::ToolError;

    #[test]
    fn questions_are_numbered_in_their_order() {
        let call = parse(&json!({ "questions": [
            { "title": "Which database? ", "context": "Prod runs Postgres.", "choices": ["Postgres", " ", "SQLite"] },
            { "title": "Who reviews?", "context": "", "choices": null },
        ] }));
        assert_eq!(
            call,
            Ok(AppToolCall::AskQuestions(vec![
                AskedQuestion {
                    number: 1,
                    title: "Which database?".into(),
                    context: Some("Prod runs Postgres.".into()),
                    choices: vec!["Postgres".into(), "SQLite".into()],
                },
                AskedQuestion {
                    number: 2,
                    title: "Who reviews?".into(),
                    context: None,
                    choices: Vec::new(),
                },
            ]))
        );
    }

    /// "Not sure" is every question's own choice, and a choice given twice
    /// is one: neither shows a second chip, nor counts in the limit.
    #[test]
    fn not_sure_and_repeated_choices_are_one_chip() {
        let mut choices = vec!["Postgres", "not sure", "SQLite", "postgres ", "Not sure"];
        choices.extend(["A", "B", "C", "D", "E", "F"]);
        let call =
            parse(&json!({ "questions": [{ "title": "Which database?", "choices": choices }] }));
        let Ok(AppToolCall::AskQuestions(asked)) = call else {
            panic!("{call:?}")
        };
        assert_eq!(
            asked[0].choices,
            ["Postgres", "SQLite", "A", "B", "C", "D", "E", "F"]
        );
    }

    #[test]
    fn wrong_arguments_say_what_is_expected() {
        let cases = [
            (json!({}), "`questions` is required"),
            (json!({ "questions": [] }), "`questions` is required"),
            // Which question is wrong, a blank title as a missing one.
            (
                json!({ "questions": [{ "title": "A" }, { "context": "x" }] }),
                "question 2: `title` is required",
            ),
            (
                json!({ "questions": [{ "title": " \n " }] }),
                "question 1: `title` is required",
            ),
            (
                json!({ "questions": [{ "title": "A", "choices": "yes" }] }),
                "`choices` must be a list",
            ),
            // Within what a sheet shows (trust boundary).
            (
                json!({ "questions": vec![json!({ "title": "A" }); 21] }),
                "at most 20",
            ),
            (
                json!({ "questions": [{ "title": "A".repeat(301) }] }),
                "at most 300 characters",
            ),
            (
                json!({ "questions": [{ "title": "A", "context": "c".repeat(301) }] }),
                "at most 300 characters",
            ),
            (
                json!({ "questions": [{ "title": "A", "choices": (1..=9).map(|n| n.to_string()).collect::<Vec<_>>() }] }),
                "question 1: at most 8 `choices` of 100 characters",
            ),
            (
                json!({ "questions": [{ "title": "A", "choices": ["x".repeat(101)] }] }),
                "at most 8 `choices` of 100 characters",
            ),
        ];
        for (arguments, expected) in cases {
            match parse(&arguments) {
                Err(ToolError::Arguments(message)) => {
                    assert!(message.contains(expected), "{arguments}: {message}");
                }
                other => panic!("{arguments}: {other:?}"),
            }
        }
    }
}
