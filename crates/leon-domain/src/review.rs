//! Pending review (GIT-5): comments on diff lines, each put in the message
//! to the agent.

use crate::LineKind;

/// A comment on one line of a diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewComment {
    /// Repo-relative path.
    pub path: String,
    /// First line number: in the new file, or in the old one for a removed
    /// line.
    pub line: u32,
    /// Last line number, counted the same way; `line` for one line.
    pub end: u32,
    /// Kind of the last commented line.
    pub kind: LineKind,
    /// The commented lines, as quoted to the agent, one per line.
    pub code: String,
    /// What the user wrote.
    pub text: String,
}

/// A comment as it goes in the message to the agent: its file and lines,
/// the quoted code, then the comment.
pub fn review_block(c: &ReviewComment) -> String {
    let lines = if c.end > c.line {
        format!("{}-{}", c.line, c.end)
    } else {
        c.line.to_string()
    };
    let place = match (c.kind, c.end > c.line) {
        (LineKind::Removed, false) => format!("{} (removed line {lines})", c.path),
        (LineKind::Removed, true) => format!("{} (removed lines {lines})", c.path),
        (LineKind::Added | LineKind::Context, _) => format!("{}:{lines}", c.path),
    };
    let quote: Vec<String> = c.code.lines().map(|l| format!("> {l}\n")).collect();
    let quote = quote.concat();
    format!("`{place}`\n{quote}\n{}\n", c.text.trim())
}

#[cfg(test)]
mod tests {
    use super::{ReviewComment, review_block};
    use crate::LineKind;

    fn comment(kind: LineKind, line: u32, text: &str) -> ReviewComment {
        ReviewComment {
            path: "src/retry.rs".into(),
            line,
            end: line,
            kind,
            code: "let delay = base * 2;".into(),
            text: text.into(),
        }
    }

    #[test]
    fn a_comment_quotes_its_lines_then_says_it() {
        let range = ReviewComment {
            end: 44,
            code: "let a = 1;\nlet b = 2;\nlet c = 3;".into(),
            ..comment(LineKind::Added, 42, "Merge these.")
        };
        let cases = [
            (
                comment(LineKind::Added, 42, "Cap the delay. "),
                "`src/retry.rs:42`\n> let delay = base * 2;\n\nCap the delay.\n",
            ),
            (
                comment(LineKind::Context, 3, "Why?"),
                "`src/retry.rs:3`\n> let delay = base * 2;\n\nWhy?\n",
            ),
            (
                comment(LineKind::Removed, 9, "Keep this."),
                "`src/retry.rs (removed line 9)`\n> let delay = base * 2;\n\nKeep this.\n",
            ),
            (
                range,
                "`src/retry.rs:42-44`\n> let a = 1;\n> let b = 2;\n> let c = 3;\n\nMerge these.\n",
            ),
        ];
        for (comment, expected) in cases {
            assert_eq!(review_block(&comment), expected);
        }
    }
}
