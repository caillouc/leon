//! The `glab` argument lists Leon runs. Each value is one argument: text a
//! user or an agent wrote goes after `=` in one (`-f path=…`,
//! `--message=…`), so it is never read as a flag. Reads name the host with
//! `--hostname`, changes the repository with `-R https://<host>/<path>`
//! (`glab mr --help`: "The full URL or Git URL is also accepted", 1.131.0,
//! 2026-12-05).

/// The merge requests of one source branch, with their details, and the
/// repository's default branch.
const MERGE_REQUEST: &str = include_str!("graphql/merge_request.graphql");
/// One merge request by number, with its details.
const MERGE_REQUEST_NUMBER: &str = include_str!("graphql/merge_request_number.graphql");
/// The open merge requests the user wrote.
const MY_MERGE_REQUESTS: &str = include_str!("graphql/my_merge_requests.graphql");
/// One issue by number, with its body and comments.
const ISSUE: &str = include_str!("graphql/issue.graphql");
/// The latest pipeline of a branch, with its jobs.
const BRANCH_PIPELINE: &str = include_str!("graphql/branch_pipeline.graphql");
/// The merge request fields every query reads.
const MR_FIELDS: &str = include_str!("graphql/mr_fields.graphql");
/// A merge request's details: description, pipeline jobs, discussions.
const MR_DETAILS: &str = include_str!("graphql/mr_details.graphql");

/// `host/path` split: `gitlab.com` and `group/repo`.
/// `None` when a part is empty or starts with `-`, which `glab` would read
/// as a flag.
pub(crate) fn host_and_path(repo: &str) -> Option<(&str, &str)> {
    let (host, path) = repo.split_once('/')?;
    let valid = path.contains('/')
        && repo
            .split('/')
            .all(|part| !part.is_empty() && !part.starts_with('-'));
    valid.then_some((host, path))
}

fn owned<const N: usize>(args: [&str; N]) -> Vec<String> {
    args.iter().map(|a| (*a).to_owned()).collect()
}

/// `glab api graphql` on `host` with `query` and its variables.
fn graphql(host: &str, query: &str, variables: &[(&str, &str)]) -> Vec<String> {
    let mut args = owned(["api", "graphql", "--hostname", host]);
    for (name, value) in variables {
        args.push("-f".into());
        args.push(format!("{name}={value}"));
    }
    args.push("-f".into());
    args.push(format!("query={query}"));
    args
}

/// The merge requests whose source is `branch` in `path` on `host`.
/// Run on 2026-12-05 (`glab` 1.131.0, gitlab.com), recorded in `fixtures/`.
pub(crate) fn merge_request(host: &str, path: &str, branch: &str) -> Vec<String> {
    graphql(
        host,
        &format!("{MERGE_REQUEST}{MR_FIELDS}{MR_DETAILS}"),
        &[("path", path), ("branch", branch)],
    )
}

/// Merge request `number` of `path` on `host`.
/// Run on 2026-12-05 (`glab` 1.131.0, gitlab.com), recorded in `fixtures/`.
pub(crate) fn merge_request_number(host: &str, path: &str, number: u64) -> Vec<String> {
    graphql(
        host,
        &format!("{MERGE_REQUEST_NUMBER}{MR_FIELDS}{MR_DETAILS}"),
        &[("path", path), ("iid", &number.to_string())],
    )
}

/// The open merge requests the user wrote on `host` (GH-3).
/// Run on 2026-12-05 (`glab` 1.131.0, gitlab.com), recorded in `fixtures/`.
pub(crate) fn my_merge_requests(host: &str) -> Vec<String> {
    graphql(host, &format!("{MY_MERGE_REQUESTS}{MR_FIELDS}"), &[])
}

/// Issue `number` of `path` on `host`.
/// Run on 2026-12-05 (`glab` 1.131.0, gitlab.com), recorded in `fixtures/`.
pub(crate) fn issue(host: &str, path: &str, number: u64) -> Vec<String> {
    graphql(host, ISSUE, &[("path", path), ("iid", &number.to_string())])
}

/// The latest pipeline of `branch` in `path` on `host` (HOST-5).
/// Run on 2026-12-05 (`glab` 1.131.0, gitlab.com), recorded in `fixtures/`.
pub(crate) fn branch_pipeline(host: &str, path: &str, branch: &str) -> Vec<String> {
    graphql(host, BRANCH_PIPELINE, &[("path", path), ("branch", branch)])
}

/// The open issues assigned to the user on `host`, labels with their
/// colours (GL-3). Across repositories: GitLab's REST `GET /issues`, the
/// user's own scope (GitLab's API documentation, "List issues", read
/// 2026-12-05; run the same day).
pub(crate) fn my_issues(host: &str) -> Vec<String> {
    owned([
        "api",
        "--hostname",
        host,
        "issues?scope=assigned_to_me&state=opened&per_page=100&with_labels_details=true",
    ])
}

/// The issues merge request `number` closes once merged, as `glab mr
/// issues` reads them (GitLab's REST `closes_issues`).
/// Run on 2026-12-05 (`glab` 1.131.0, gitlab.com), recorded in `fixtures/`.
pub(crate) fn closes_issues(host: &str, path: &str, number: u64) -> Vec<String> {
    let project = path.replace('/', "%2F");
    owned([
        "api",
        "--hostname",
        host,
        &format!("projects/{project}/merge_requests/{number}/closes_issues"),
    ])
}

/// Which hosts `glab` is logged in to, without the token.
/// Run on 2026-12-05 (`glab` 1.131.0, gitlab.com), recorded in `fixtures/`.
pub(crate) fn auth_status() -> Vec<String> {
    owned(["auth", "status", "--all", "--output", "json"])
}

/// `glab`'s own login on `server` in the browser (I51): `--web` skips the
/// login type prompt and goes straight to OAuth, glab opening the browser
/// itself and waiting for its answer on localhost; without a terminal
/// (`GLAB_NO_PROMPT`, stdin empty) it asks nothing else, and the token is
/// kept by glab (keyring, else its config file). From `glab auth login
/// --help` (1.131.0, read 2026-12-05) and glab 1.131.0's
/// `internal/commands/auth/login/login.go`; ⚠️ not run: it logs in. A
/// company's GitLab needs glab's OAuth application set there first (`glab
/// config set client_id`), else glab says so and fails.
pub(crate) fn log_in(server: &str) -> Vec<String> {
    owned(["auth", "login", &format!("--hostname={server}"), "--web"])
}

/// How many repositories a page of `glab repo list` holds.
pub(crate) const PER_PAGE: usize = 100;

/// `glab repo list --member`: one page of the repositories the user is a
/// member of, on the host `GITLAB_HOST` names (HOST-2; run 2026-12-05).
pub(crate) fn my_repositories(page: usize) -> Vec<String> {
    owned([
        "repo",
        "list",
        "--member",
        "--output",
        "json",
        &format!("--per-page={PER_PAGE}"),
        &format!("--page={page}"),
    ])
}

/// `glab repo clone <group/name> <folder>`, run with `GITLAB_HOST` naming
/// the host: the clone with the protocol set in `glab` (HOST-3). Run on
/// 2026-12-05 with `glab` 1.131.0 set to ssh, on a public gitlab.com
/// repository: `group/name` gave the `origin` `git@gitlab.com:group/name.git`,
/// the full `https://gitlab.com/group/name` gave
/// `https://gitlab.com/group/name.git`, the address unchanged.
pub(crate) fn clone(path: &str, into: &std::path::Path) -> Vec<String> {
    vec![
        "repo".to_owned(),
        "clone".to_owned(),
        path.to_owned(),
        into.to_string_lossy().into_owned(),
    ]
}

/// `-R` for `glab`'s own commands: the repository's address.
fn repo_flag(host: &str, path: &str) -> String {
    format!("--repo=https://{host}/{path}")
}

/// `glab mr diff`: merge request `number`'s changes as a git diff. Run on
/// 2026-12-05 (`glab` 1.131.0, `--repo` given a URL).
pub(crate) fn merge_request_diff(host: &str, path: &str, number: u64) -> Vec<String> {
    owned([
        "mr",
        "diff",
        &number.to_string(),
        "--raw",
        "--color=never",
        &repo_flag(host, path),
    ])
}

/// `glab mr approve` (GL-2). Flags from
/// `glab mr approve --help` (1.131.0, read 2026-12-05); ⚠️ not run: it writes.
pub(crate) fn approve(host: &str, path: &str, number: u64) -> Vec<String> {
    owned(["mr", "approve", &number.to_string(), &repo_flag(host, path)])
}

/// `glab mr update --draft` or `--ready` (GH-7). Flags from
/// `glab mr update --help` (1.131.0, read 2026-12-05); ⚠️ not run: it writes.
pub(crate) fn set_draft(host: &str, path: &str, number: u64, draft: bool) -> Vec<String> {
    let flag = if draft { "--draft" } else { "--ready" };
    owned([
        "mr",
        "update",
        &number.to_string(),
        flag,
        &repo_flag(host, path),
    ])
}

/// `glab mr note create` or `glab issue note`: a comment (GH-6). Flags from
/// `glab mr note create --help` and `glab issue note --help` (1.131.0, read
/// 2026-12-05); ⚠️ not run: it writes.
pub(crate) fn comment(host: &str, path: &str, number: u64, mr: bool, body: &str) -> Vec<String> {
    let mut args = if mr {
        owned(["mr", "note", "create"])
    } else {
        owned(["issue", "note"])
    };
    args.extend([
        number.to_string(),
        format!("--message={body}"),
        repo_flag(host, path),
    ]);
    args
}

/// `glab mr note create --reply`: an answer to discussion `thread` (GH-8). Flags from
/// `glab mr note create --help` (1.131.0, read 2026-12-05); ⚠️ not run: it writes.
pub(crate) fn reply(host: &str, path: &str, number: u64, thread: &str, body: &str) -> Vec<String> {
    owned([
        "mr",
        "note",
        "create",
        &number.to_string(),
        &format!("--reply={thread}"),
        &format!("--message={body}"),
        &repo_flag(host, path),
    ])
}

/// `glab mr note resolve`: discussion `thread` resolved (GH-8). Flags from
/// `glab mr note resolve --help` (1.131.0, read 2026-12-05); ⚠️ not run: it writes.
pub(crate) fn resolve(host: &str, path: &str, number: u64, thread: &str) -> Vec<String> {
    owned([
        "mr",
        "note",
        "resolve",
        thread,
        &number.to_string(),
        &repo_flag(host, path),
    ])
}

#[cfg(test)]
mod tests {
    use super::{clone, comment, host_and_path, merge_request, my_repositories, reply, resolve};

    #[test]
    fn a_repository_is_its_host_and_path() {
        assert_eq!(
            host_and_path("gitlab.com/acme/platform/api"),
            Some(("gitlab.com", "acme/platform/api"))
        );
        assert_eq!(host_and_path("acme/api"), None);
        // Never a flag.
        for repo in [
            "gitlab.com/-x/api",
            "gitlab.com/acme/--upload-pack=x",
            "-h/a/b",
            "h//a",
        ] {
            assert_eq!(host_and_path(repo), None, "{repo}");
        }
    }

    #[test]
    fn listing_and_cloning_repositories() {
        assert_eq!(
            my_repositories(2),
            [
                "repo",
                "list",
                "--member",
                "--output",
                "json",
                "--per-page=100",
                "--page=2"
            ]
        );
        let into = std::path::Path::new("/src/api");
        // The path, never a URL: a URL is cloned as given, whatever the
        // protocol set in `glab`.
        assert_eq!(
            clone("acme/platform/api", into),
            [
                "repo",
                "clone",
                "acme/platform/api",
                &into.to_string_lossy()
            ]
        );
    }

    /// What a user wrote stays one value, never a flag.
    #[test]
    fn text_goes_after_its_flag() {
        let args = comment("gitlab.example.com", "acme/api", 12, true, "--draft");
        assert_eq!(
            args,
            [
                "mr",
                "note",
                "create",
                "12",
                "--message=--draft",
                "--repo=https://gitlab.example.com/acme/api"
            ]
        );
        assert_eq!(comment("h.io", "a/b", 3, false, "x")[0], "issue");
        let args = reply("h.io", "a/b", 3, "abc123", "Done");
        assert_eq!(args[3..6], ["3", "--reply=abc123", "--message=Done"]);
        assert_eq!(
            resolve("h.io", "a/b", 3, "abc123")[2..5],
            ["resolve", "abc123", "3"]
        );
        let read = merge_request("h.io", "a/b", "-x");
        assert_eq!(read[..4], ["api", "graphql", "--hostname", "h.io"]);
        assert!(read.contains(&"branch=-x".to_owned()));
    }
}
