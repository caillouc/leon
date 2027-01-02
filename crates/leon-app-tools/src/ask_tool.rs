//! `ask_questions` (CONV-25): an agent asks the user its questions; Leon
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
        "description": "Ask related questions together. Each call replaces pending questions. \
            Leon adds Not sure and free text. End the turn without repeating the questions. \
            Neither missing answers nor Not sure imply consent.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "questions": {
                    "type": "array",
                    "minItems": 1,
                    "maxItems": MAX_QUESTIONS,
                    "items": {
                        "type": "object",
                        "properties": {
                            "title": {
                                "type": "string",
                                "maxLength": MAX_TEXT,
                                "description": "One self-contained question.",
                            },
                            "context": {
                                "type": "string",
                                "maxLength": MAX_TEXT,
                                "description": "Optional trade-off or consequence.",
                            },
                            "choices": {
                                "type": "array",
                                "maxItems": MAX_CHOICES,
                                "items": { "type": "string", "maxLength": MAX_CHOICE },
                                "description": "Short alternatives, recommended first. Omit for open questions.",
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
    let title = label(text(item, "title")?);
    let context = optional_text(item, "context")?.map(label);
    let long = |text: &str, max: usize| text.len() > max && text.chars().nth(max).is_some();
    if long(&title, MAX_TEXT) || context.as_deref().is_some_and(|c| long(c, MAX_TEXT)) {
        return Err(too(&format!(
            "`title` and `context` at most {MAX_TEXT} characters"
        )));
    }
    let raw = optional_texts(item, "choices")?.unwrap_or_default();
    let mut choices: Vec<String> = Vec::with_capacity(raw.len().min(MAX_CHOICES));
    for choice in raw {
        let choice = label(choice);
        if choice.is_empty()
            || choice.eq_ignore_ascii_case(NOT_SURE)
            || choices.iter().any(|c| c.eq_ignore_ascii_case(&choice))
        {
            continue;
        }
        if choices.len() == MAX_CHOICES || long(&choice, MAX_CHOICE) {
            return Err(too(&format!(
                "at most {MAX_CHOICES} `choices` of {MAX_CHOICE} characters"
            )));
        }
        choices.push(choice);
    }
    Ok(AskedQuestion {
        number,
        title,
        context,
        choices,
    })
}

/// A label never creates a second line in the agent's numbered reply.
fn label(value: String) -> String {
    if value.bytes().any(|b| matches!(b, b'\r' | b'\n' | b'\t')) {
        let mut line = String::with_capacity(value.len());
        for word in value.split_whitespace() {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        line
    } else if value.len() == value.trim().len() {
        value
    } else {
        value.trim().to_owned()
    }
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
    fn tool_labels_stay_on_one_line() {
        let input = json!({"questions":[{"title":"  Which\r\nformat? ", "context":"One\tservice\nstill uses YAML.", "choices":["Read\nboth","Read both","  TOML  "]}]});
        let Ok(AppToolCall::AskQuestions(q)) = parse(&input) else {
            panic!("valid question")
        };
        assert_eq!(q[0].title, "Which format?");
        assert_eq!(
            q[0].context.as_deref(),
            Some("One service still uses YAML.")
        );
        assert_eq!(q[0].choices, ["Read both", "TOML"]);
    }

    #[test]
    fn limits_count_characters_in_the_users_language() {
        let title = "選".repeat(300);
        let choice = "é".repeat(100);
        let input = json!({"questions":[{"title":title,"choices":[choice]}]});
        assert!(parse(&input).is_ok());
        let too_long = json!({"questions":[{"title":format!("{title}?")}]});
        assert!(matches!(parse(&too_long), Err(ToolError::Arguments(_))));
    }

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
