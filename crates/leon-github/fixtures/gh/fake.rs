//! Offline GitHub CLI for the recorded adapter tests.
use std::{env, io, process};

fn main() {
    let args = env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("\n");
    let has = |text: &str| args.contains(text);
    if has("projectItems") {
        eprintln!("missing scope");
        process::exit(1);
    }
    if has("fail/repo") || has("owner=fail") {
        eprintln!("network unavailable");
        process::exit(1);
    }
    if args == "--version" {
        println!("gh version 2.101.0 (2026-11-17)");
    } else if args == "auth\nstatus"
        || has("release\ndownload")
        || has("pr\nready")
        || has("--add-reviewer\n@copilot")
        || has("/comments\n-f")
        || has("addPullRequestReviewThreadReply")
        || has("resolveReviewThread")
    {
        return;
    } else if has("releases/latest") {
        print!("{}", include_str!("2.101.0/release-latest.json"));
    } else if has("pr\ndiff") && has("big/repo") {
        // Over Leon's 8 MiB limit; Leon stops reading, so the write may fail.
        let _ = io::Write::write_all(&mut io::stdout(), &vec![b'+'; 9 << 20]);
    } else if has("pr\ndiff") {
        print!("{}", include_str!("2.101.0/pr-diff.txt"));
    } else if has("branch=no-repo") {
        eprint!("{}", include_str!("2.101.0/stderr-not-a-github-remote.txt"));
        process::exit(1);
    } else if has("branch=bad-json") {
        println!("not-json");
    } else if has("q=is:issue") {
        print!("{}", include_str!("2.101.0/search-issues-board.json"));
    } else if has("q=is:pr") {
        print!("{}", include_str!("2.101.0/search-pull-requests.json"));
    } else if has("branch=") {
        print!("{}", include_str!("2.101.0/pull-request-open.json"));
    } else if has("issue(number") {
        print!("{}", include_str!("2.101.0/issue-comment.json"));
    } else if has("pullRequest(number") {
        print!("{}", include_str!("2.101.0/pull-request-number.json"));
    } else {
        eprintln!("unexpected gh invocation");
        process::exit(2);
    }
}
