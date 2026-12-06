//! Questions an agent asks the user with Leon's `ask_questions` tool (CONV-23):
//! kept with its conversation until answered or skipped, answered on the
//! answer sheet, sent back as one message.

/// The choice every question offers besides the agent's own.
pub const NOT_SURE: &str = "Not sure";

/// One question waiting for the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskedQuestion {
    /// Its number in the agent's call, from 1: the answers name it.
    pub number: u32,
    /// The question.
    pub title: String,
    /// A line the user needs to answer it.
    pub context: Option<String>,
    /// The answers the agent expects, the one it recommends first.
    pub choices: Vec<String>,
}

/// The user's answer to one question: a choice ([`NOT_SURE`] too), their
/// own words, or both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionAnswer {
    /// The question's number.
    pub number: u32,
    /// The question's title, as answered: a question asked again in its
    /// place under the same number is another one.
    pub title: String,
    /// The choice picked.
    pub choice: Option<String>,
    /// What the user wrote.
    pub words: String,
}

impl QuestionAnswer {
    /// Whether it says anything: a choice or words.
    pub fn is_given(&self) -> bool {
        self.choice.is_some() || !self.words.trim().is_empty()
    }

    /// Whether it answers `q`: given, to that number and that title.
    pub fn answers(&self, q: &AskedQuestion) -> bool {
        self.number == q.number && self.title == q.title && self.is_given()
    }
}

/// The message carrying the `answers` given to `asked`: each answered
/// question by its number and title, then the numbers still unanswered.
pub fn answers_message(asked: &[AskedQuestion], answers: &[QuestionAnswer]) -> String {
    let answer_of = |q: &AskedQuestion| answers.iter().find(|a| a.answers(q));
    let mut lines = vec!["Answers to your questions:".to_owned()];
    let mut left = Vec::new();
    for q in asked {
        let Some(answer) = answer_of(q) else {
            left.push(q.number.to_string());
            continue;
        };
        let words = answer.words.trim();
        let said = match (&answer.choice, words.is_empty()) {
            (Some(choice), true) => choice.clone(),
            (Some(choice), false) => format!("{choice}. {words}"),
            (None, _) => words.to_owned(),
        };
        lines.push(format!("{}. {} → {said}", q.number, q.title.trim()));
    }
    if !left.is_empty() {
        lines.push(format!("Not answered yet: {}.", left.join(", ")));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::{AskedQuestion, NOT_SURE, QuestionAnswer, answers_message};

    fn asked(number: u32, title: &str) -> AskedQuestion {
        AskedQuestion {
            number,
            title: title.into(),
            context: None,
            choices: vec!["Yes".into(), "No".into()],
        }
    }

    fn answer(number: u32, choice: Option<&str>, words: &str) -> QuestionAnswer {
        let titles = [
            "",
            "Keep the old endpoint?",
            "Which database?",
            "Ship today?",
        ];
        QuestionAnswer {
            number,
            title: titles
                .get(number as usize)
                .map_or("Who reviews?", |t| *t)
                .into(),
            choice: choice.map(str::to_owned),
            words: words.into(),
        }
    }

    #[test]
    fn answers_name_their_question_and_the_ones_left() {
        let questions = [
            asked(1, "Keep the old endpoint?"),
            asked(2, "Which database?"),
            asked(3, "Ship today?"),
            asked(5, "Who reviews?"),
        ];
        let cases = [
            (
                vec![
                    answer(1, Some("Yes"), ""),
                    answer(2, Some("No"), " Postgres, as in prod. "),
                    answer(5, None, "Ana"),
                    answer(3, Some(NOT_SURE), ""),
                ],
                "Answers to your questions:\n1. Keep the old endpoint? → Yes\n2. Which database? → No. Postgres, as in prod.\n3. Ship today? → Not sure\n5. Who reviews? → Ana",
            ),
            // Blank words answer nothing; the rest wait, by number.
            (
                vec![answer(2, None, "  "), answer(3, None, "Tomorrow")],
                "Answers to your questions:\n3. Ship today? → Tomorrow\nNot answered yet: 1, 2, 5.",
            ),
            // An answer to a question no longer asked under its number.
            (
                vec![QuestionAnswer {
                    title: "Ship next week?".into(),
                    ..answer(3, None, "Yes")
                }],
                "Answers to your questions:\nNot answered yet: 1, 2, 3, 5.",
            ),
        ];
        for (answers, message) in cases {
            assert_eq!(answers_message(&questions, &answers), message);
        }
    }
}
