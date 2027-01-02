//! Questions an agent asks the user with Leon's `ask_questions` tool (CONV-25):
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

impl AskedQuestion {
    /// A choice still available when a draft is shown or sent.
    pub fn offers(&self, choice: &str) -> bool {
        choice == NOT_SURE || self.choices.iter().any(|c| c == choice)
    }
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
        self.number == q.number
            && self.title == q.title
            && self.is_given()
            && self.choice.as_ref().is_none_or(|c| q.offers(c))
    }
}

/// Keep replies in question order, marking gaps where the user did not answer.
pub fn answers_message(asked: &[AskedQuestion], answers: &[QuestionAnswer]) -> String {
    let answer_of = |q: &AskedQuestion| answers.iter().find(|a| a.answers(q));
    let mut message = String::from("Answers to your questions:");
    for q in asked {
        // Markdown renumbers ordered lists, so keep the ID inside a bullet.
        message.push_str("\n- Q");
        message.push_str(&q.number.to_string());
        message.push_str(". ");
        let Some(answer) = answer_of(q) else {
            message.push_str("Unanswered");
            continue;
        };
        message.push_str(q.title.trim());
        message.push_str(" → ");
        let words = answer.words.trim();
        if let Some(choice) = &answer.choice {
            message.push_str(choice);
            if !words.is_empty() {
                message.push_str(". ");
            }
        }
        // Indent continuations under the bullet, including nested lists.
        for (i, line) in words.lines().enumerate() {
            if i > 0 {
                message.push_str("\n  ");
            }
            message.push_str(line);
        }
    }
    message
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
    fn a_choice_withdrawn_before_send_cannot_answer_a_question() {
        let mut q = asked(1, "Keep the old endpoint?");
        q.choices.clear();
        assert!(!answer(1, Some("Yes"), "").answers(&q));
        assert!(answer(1, Some(NOT_SURE), "").answers(&q));
        assert!(answer(1, None, "Maybe").answers(&q));
    }

    #[test]
    fn a_multiline_answer_cannot_look_like_a_second_decision() {
        let q = asked(1, "Keep the old endpoint?");
        assert_eq!(
            answers_message(&[q], &[answer(1, Some("Yes"), "Only for:\n1. CLI\n2. API")]),
            "Answers to your questions:\n- Q1. Keep the old endpoint? → Yes. Only for:\n  1. CLI\n  2. API"
        );
    }

    #[test]
    fn markdown_cannot_renumber_partial_answers() {
        // Q2 was answered on a previous turn.
        let questions = [asked(1, "Keep the old endpoint?"), asked(3, "Ship today?")];
        let answers = [answer(1, Some("Yes"), ""), answer(3, Some("No"), "")];
        let message = answers_message(&questions, &answers);
        assert_eq!(
            message,
            "Answers to your questions:\n- Q1. Keep the old endpoint? → Yes\n- Q3. Ship today? → No"
        );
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
                "Answers to your questions:\n- Q1. Keep the old endpoint? → Yes\n- Q2. Which database? → No. Postgres, as in prod.\n- Q3. Ship today? → Not sure\n- Q5. Who reviews? → Ana",
            ),
            // Blank words answer nothing; the rest wait, by number.
            (
                vec![answer(2, None, "  "), answer(3, None, "Tomorrow")],
                "Answers to your questions:\n- Q1. Unanswered\n- Q2. Unanswered\n- Q3. Ship today? → Tomorrow\n- Q5. Unanswered",
            ),
            // An answer to a question no longer asked under its number.
            (
                vec![QuestionAnswer {
                    title: "Ship next week?".into(),
                    ..answer(3, None, "Yes")
                }],
                "Answers to your questions:\n- Q1. Unanswered\n- Q2. Unanswered\n- Q3. Unanswered\n- Q5. Unanswered",
            ),
        ];
        for (answers, message) in cases {
            assert_eq!(answers_message(&questions, &answers), message);
        }
    }
}
