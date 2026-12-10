//! A given text's lines from the Project workspace's files cut at a fixed
//! length, so the text stays within what a CLI accepts as one argument,
//! and how many were said with what was left out (PW-11).

use super::{FOR_A_TASK, Given, NOT_SOURCES, NOTE};

/// The most characters a line from the Project workspace's files gives.
const LINE_CHARS: usize = 200;

/// The text of `lines`, `cut` of them cut, said in `left_out`.
pub(super) fn given_text(lines: &[String], mut left_out: Vec<String>, cut: usize) -> Given {
    if cut > 0 {
        let s = if cut == 1 { "" } else { "s" };
        left_out.push(format!("the end of {cut} long line{s}"));
    }
    Given {
        text: lines.join("\n"),
        left_out,
    }
}

/// Cuts each of `lines` from the Project workspace's files, Leon's own
/// left whole; how many were.
pub(super) fn clip_all(lines: &mut [String]) -> usize {
    lines
        .iter_mut()
        .filter(|l| ![NOTE, NOT_SOURCES, FOR_A_TASK].contains(&l.as_str()))
        .map(clip)
        .filter(|&cut| cut)
        .count()
}

/// Cuts `line` at [`LINE_CHARS`] characters, an ellipsis the last one;
/// whether it was longer.
pub(super) fn clip(line: &mut String) -> bool {
    // Where its 200th character starts, when a 201st follows.
    let mut starts = line.char_indices().map(|(at, _)| at);
    let (Some(end), Some(_)) = (starts.nth(LINE_CHARS - 1), starts.next()) else {
        return false;
    };
    line.truncate(end);
    line.push('…');
    true
}
