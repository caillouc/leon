//! What changed in a folder while a flow ran (PW-12, PW-15): the commits
//! of `HEAD` there between its first message and its last activity, and
//! whether a file there is not committed and was modified in that time. By time, never by author: agents commit as the user.

use std::ffi::OsString;
use std::path::Path;
use std::time::UNIX_EPOCH;

use crate::run::{git, git_line};

/// The commits made in `dir` from `since` to `until` (Unix milliseconds;
/// `None`: up to now), and whether a file there is not committed and was
/// modified in that time; `None` outside a repository.
pub(crate) fn changed_during(
    path: Option<&OsString>,
    dir: &Path,
    (since, until): (i64, Option<i64>),
) -> Option<(u32, bool)> {
    // `@<seconds>` is a time to the second (git 2.55, run 2026-12-05); the
    // end is rounded up so a commit in its last second counts.
    let after = format!("--since=@{}", since.div_euclid(1000));
    let before = until.map(|u| format!("--until=@{}", (u + 999).div_euclid(1000)));
    let mut args = vec!["rev-list", "--count", &after];
    args.extend(before.as_deref());
    args.extend(["HEAD", "--", "."]);
    // No commit yet: nothing committed since.
    let commits = git_line(path, dir, &args)
        .ok()
        .and_then(|n| n.parse::<u32>().ok())
        .unwrap_or(0);
    let status = [
        "status",
        "--porcelain",
        "-z",
        "--untracked-files=all",
        "--",
        ".",
    ];
    let output = git(path, dir, &status).ok()?;
    let root = git_line(path, dir, &["rev-parse", "--show-toplevel"]).ok()?;
    let recent = paths(&output)
        .iter()
        .any(|file| modified_during(&Path::new(&root).join(file), (since, until)));
    Some((commits, recent))
}

/// The paths of `git status --porcelain -z` output, from the repository
/// root; a rename's or copy's original path left out.
fn paths(output: &[u8]) -> Vec<String> {
    let mut paths = Vec::new();
    let mut fields = output.split(|byte| *byte == 0);
    while let Some(field) = fields.next() {
        let Some(path) = field.get(3..).filter(|p| !p.is_empty()) else {
            continue;
        };
        paths.push(String::from_utf8_lossy(path).into_owned());
        if matches!(field.first(), Some(b'R' | b'C')) {
            fields.next();
        }
    }
    paths
}

/// Whether `file` was modified from `since` to `until`, Unix milliseconds
/// (`None`: up to now); a file gone (deleted) by the time its folder, or
/// the nearest one left, was.
fn modified_during(file: &Path, (since, until): (i64, Option<i64>)) -> bool {
    file.ancestors()
        .find_map(|p| std::fs::symlink_metadata(p).ok())
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .is_some_and(|ms| ms >= since && until.is_none_or(|u| ms <= u))
}

#[cfg(test)]
mod tests {
    use super::paths;

    #[test]
    fn status_paths_leave_out_a_rename_s_origin() {
        let output = b" M a.txt\0R  new.txt\0old.txt\0?? dir/b c.txt\0";
        assert_eq!(paths(output), ["a.txt", "new.txt", "dir/b c.txt"]);
        assert_eq!(paths(b""), Vec::<String>::new());
    }
}
