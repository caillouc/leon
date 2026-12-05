//! `glab` answers into domain types: GitLab's GraphQL for merge requests,
//! issues and pipelines, its REST for my issues and what a merge request
//! closes, `glab auth status` for its logins, `glab auth login` for what
//! the user needs. A node missing a field Leon
//! needs is skipped and unknown fields are ignored; only invalid JSON fails.
//! A repository is read from an item's web address, so it carries its host
//! (`leon_domain::GhRef::from_url`).

use leon_domain::{
    Account, Check, CheckState, Comment, GhKind, GhRef, Issue, Label, LoginSaid, PrState,
    PullRequest, Repository, ReviewThread, TokenSource, repo_address, unix_ms,
};
use serde_json::Value;

#[cfg(test)]
mod tests;

/// The logins of `glab auth status --all --output json` (recorded
/// 2026-12-05); the token is never in it unless asked for. A host with no
/// token (`token_source: none`) is no login. `token_source` is
/// `keyring`, `environment` or `config_file`, and the environment
/// variable is not named (`tokenSourceKind`, glab 1.131.0's
/// `internal/commands/auth/status/status.go`, read 2026-12-05).
pub(crate) fn accounts(json: &str) -> Result<Vec<Account>, serde_json::Error> {
    let root: Value = serde_json::from_str(json)?;
    Ok(root["hosts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|h| h["token_source"].as_str() != Some("none"))
        .filter_map(|h| {
            let refused = (h["state"].as_str() != Some("success"))
                .then(|| text(&h["error"]).unwrap_or_else(|| "no answer".to_owned()));
            Some(Account {
                server: text(&h["host"])?,
                user: text(&h["user"]).unwrap_or_default(),
                source: match h["token_source"].as_str() {
                    Some("keyring") => Some(TokenSource::Keyring),
                    Some("environment") => Some(TokenSource::Environment(None)),
                    Some("config_file") => Some(TokenSource::ConfigFile),
                    _ => None,
                },
                refused,
                active: true,
            })
        })
        .collect())
}

/// What a line of `glab auth login --web` tells the user: the page to open
/// when glab could not open the browser itself ("Failed opening a browser
/// at <url>", glab 1.131.0's `internal/oauth2/oauth2.go`, read 2026-12-05;
/// ⚠️ not seen in a real run).
pub(crate) fn login_said(line: &str) -> Option<LoginSaid> {
    LoginSaid::page(line.split_once("Failed opening a browser at ")?.1)
}

/// The repositories of `glab repo list --member --output json` (recorded
/// 2026-12-05): each as Leon writes it, from its page's address.
pub(crate) fn repositories(json: &str) -> Result<Vec<Repository>, serde_json::Error> {
    let root: Value = serde_json::from_str(json)?;
    Ok(root
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let url = text(&r["web_url"])?;
            Some(Repository {
                repo: repo_address(&url)?,
                description: text(&r["description"]).unwrap_or_default(),
            })
        })
        .collect())
}

/// The merge request of `branch`: the newest open one, else the newest.
/// `None` without any, or when `branch` is the repository's default branch.
pub(crate) fn merge_request(
    json: &str,
    branch: &str,
) -> Result<Option<PullRequest>, serde_json::Error> {
    let root: Value = serde_json::from_str(json)?;
    let project = &root["data"]["project"];
    if project["repository"]["rootRef"].as_str() == Some(branch) {
        return Ok(None);
    }
    let mut mrs: Vec<PullRequest> = nodes(&project["mergeRequests"])
        .filter_map(merge_request_node)
        .collect();
    let open = mrs
        .iter()
        .position(|mr| matches!(mr.state, PrState::Open | PrState::Draft));
    Ok(match open {
        Some(i) => Some(mrs.swap_remove(i)),
        None if mrs.is_empty() => None,
        None => Some(mrs.swap_remove(0)),
    })
}

/// One merge request read by number; `None` when GitLab sent none.
pub(crate) fn merge_request_number(json: &str) -> Result<Option<PullRequest>, serde_json::Error> {
    let root: Value = serde_json::from_str(json)?;
    Ok(merge_request_node(&root["data"]["project"]["mergeRequest"]))
}

/// The user's open merge requests.
pub(crate) fn my_merge_requests(json: &str) -> Result<Vec<PullRequest>, serde_json::Error> {
    let root: Value = serde_json::from_str(json)?;
    Ok(nodes(&root["data"]["currentUser"]["authoredMergeRequests"])
        .filter_map(merge_request_node)
        .collect())
}

/// One issue read by number; `None` when GitLab sent none.
pub(crate) fn issue(json: &str) -> Result<Option<Issue>, serde_json::Error> {
    let root: Value = serde_json::from_str(json)?;
    let node = &root["data"]["project"]["issue"];
    Ok(issue_from(node, "webUrl", "updatedAt").map(|mut issue| {
        issue.labels = labels(nodes(&node["labels"]), "title");
        issue.milestone = text(&node["milestone"]["title"]);
        issue.assignees = nodes(&node["assignees"])
            .filter_map(|a| text(&a["username"]))
            .collect();
        issue.body = text(&node["description"]).unwrap_or_default();
        issue.comments = notes(&node["notes"]);
        issue
    }))
}

/// My issues, from REST `GET /issues` (GL-3).
pub(crate) fn my_issues(json: &str) -> Result<Vec<Issue>, serde_json::Error> {
    let root: Value = serde_json::from_str(json)?;
    Ok(root
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|node| {
            let mut issue = issue_from(node, "web_url", "updated_at")?;
            issue.labels = labels(node["labels"].as_array().into_iter().flatten(), "name");
            issue.milestone = text(&node["milestone"]["title"]);
            issue.assignees = node["assignees"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|a| text(&a["username"]))
                .collect();
            Some(issue)
        })
        .collect())
}

/// The issues a merge request closes, from REST `closes_issues`.
pub(crate) fn closes_issues(json: &str) -> Result<Vec<GhRef>, serde_json::Error> {
    let root: Value = serde_json::from_str(json)?;
    Ok(root
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| GhRef::from_url(i["web_url"].as_str()?))
        .collect())
}

/// The jobs of a branch's latest pipeline; none without one (HOST-5).
pub(crate) fn branch_pipeline(json: &str, host: &str) -> Result<Vec<Check>, serde_json::Error> {
    let root: Value = serde_json::from_str(json)?;
    let pipeline = nodes(&root["data"]["project"]["pipelines"]).next();
    Ok(pipeline.map_or_else(Vec::new, |p| jobs(&p["jobs"], host)))
}

/// An issue's fields both reads share; the rest empty.
fn issue_from(node: &Value, url: &str, updated: &str) -> Option<Issue> {
    let url = text(&node[url])?;
    let item = GhRef::from_url(&url).filter(|i| i.kind == GhKind::Issue)?;
    Some(Issue {
        repo: item.repo,
        number: item.number,
        title: text(&node["title"])?,
        url,
        closed: node["state"].as_str() == Some("closed"),
        labels: Vec::new(),
        updated_at: node[updated].as_str().and_then(unix_ms).unwrap_or(0),
        status: None,
        priority: None,
        milestone: None,
        iterations: Vec::new(),
        assignees: Vec::new(),
        body: String::new(),
        comments: Vec::new(),
    })
}

fn merge_request_node(mr: &Value) -> Option<PullRequest> {
    let url = text(&mr["webUrl"])?;
    let item = GhRef::from_url(&url).filter(|i| i.kind == GhKind::PullRequest)?;
    let host = item.repo.split('/').next().unwrap_or_default().to_owned();
    let pipeline = &mr["headPipeline"];
    let checks = jobs(&pipeline["jobs"], &host);
    let (comments, threads) = discussions(&mr["discussions"]);
    let users = |field: &str| -> Vec<String> {
        nodes(&mr[field])
            .filter_map(|u| text(&u["username"]))
            .collect()
    };
    Some(PullRequest {
        repo: item.repo,
        number: item.number,
        title: text(&mr["title"])?,
        url,
        state: mr_state(mr)?,
        branch: text(&mr["sourceBranch"])?,
        base: text(&mr["targetBranch"])?,
        labels: labels(nodes(&mr["labels"]), "title"),
        rollup: checks
            .is_empty()
            .then(|| pipeline["status"].as_str().map(|s| job_state(s, false)))
            .flatten(),
        checks,
        reviewers: users("reviewers"),
        approved_by: users("approvedBy"),
        comments,
        body: text(&mr["description"]).unwrap_or_default(),
        threads,
        author: text(&mr["author"]["username"]).unwrap_or_default(),
        closes: Vec::new(),
        lines: count(&mr["diffStatsSummary"]["additions"])
            .zip(count(&mr["diffStatsSummary"]["deletions"])),
        conflicts: mr["conflicts"].as_bool().unwrap_or(false),
    })
}

/// `MergeRequestState` (schema read 2026-12-05): `opened`, `closed`,
/// `merged`, `locked` (being merged).
fn mr_state(mr: &Value) -> Option<PrState> {
    let draft = mr["draft"].as_bool().unwrap_or(false);
    Some(match mr["state"].as_str()? {
        "opened" | "locked" if draft => PrState::Draft,
        "opened" | "locked" => PrState::Open,
        "merged" => PrState::Merged,
        "closed" => PrState::Closed,
        _ => return None,
    })
}

/// A pipeline's jobs as checks; each job's latest run only (the query
/// leaves retried ones out). Its page from its `webPath` on `host`.
fn jobs(jobs: &Value, host: &str) -> Vec<Check> {
    nodes(jobs)
        .filter_map(|job| {
            Some(Check {
                name: text(&job["name"])?,
                state: job_state(
                    job["status"].as_str()?,
                    job["allowFailure"].as_bool().unwrap_or(false),
                ),
                url: job["webPath"]
                    .as_str()
                    .map(|path| format!("https://{host}{path}")),
            })
        })
        .collect()
}

/// `CiJobStatus` and `PipelineStatusEnum` (schema read 2026-12-05). A
/// failure allowed does not fail the pipeline, as GitLab shows it; a
/// manual job not started did not run.
fn job_state(status: &str, allowed_to_fail: bool) -> CheckState {
    match status {
        "SUCCESS" => CheckState::Pass,
        "FAILED" if allowed_to_fail => CheckState::Pass,
        "FAILED" | "CANCELED" | "CANCELING" => CheckState::Fail,
        "SKIPPED" | "MANUAL" => CheckState::Skipped,
        _ => CheckState::Pending,
    }
}

/// How many lines a thread shows, the commented one last.
const CODE_LINES: usize = 4;

/// A merge request's discussions: its comments (the people's, not
/// GitLab's own notes, nor threads on code once resolved) and its open
/// threads.
fn discussions(discussions: &Value) -> (Vec<Comment>, Vec<ReviewThread>) {
    let (mut comments, mut threads) = (Vec::new(), Vec::new());
    for d in nodes(discussions) {
        let Some(first) = nodes(&d["notes"]).next() else {
            continue;
        };
        if first["system"].as_bool().unwrap_or(false) {
            continue;
        }
        let position = &first["position"];
        let open =
            d["resolvable"].as_bool().unwrap_or(false) && !d["resolved"].as_bool().unwrap_or(false);
        if open {
            let id = text(&d["id"]).unwrap_or_default();
            let lines: Vec<String> = d["truncatedDiffLines"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|l| text(&l["text"]))
                .collect();
            threads.push(ReviewThread {
                // `glab mr note` takes the id without GraphQL's prefix.
                id: id
                    .strip_prefix("gid://gitlab/Discussion/")
                    .unwrap_or(&id)
                    .to_owned(),
                can_resolve: d["userPermissions"]["resolveNote"]
                    .as_bool()
                    .unwrap_or(false),
                path: text(&position["newPath"])
                    .or_else(|| text(&position["oldPath"]))
                    .unwrap_or_default(),
                line: count(&position["newLine"]).or_else(|| count(&position["oldLine"])),
                comments: notes(&d["notes"]),
                code: lines[lines.len().saturating_sub(CODE_LINES)..].to_vec(),
            });
        } else if position.is_null() {
            comments.extend(notes(&d["notes"]));
        }
    }
    comments.sort_by_key(|c| c.at);
    (comments, threads)
}

/// The people's notes of a connection, oldest first.
fn notes(connection: &Value) -> Vec<Comment> {
    nodes(connection)
        .filter(|n| !n["system"].as_bool().unwrap_or(false))
        .filter_map(|n| {
            Some(Comment {
                author: text(&n["author"]["username"]).unwrap_or_default(),
                body: text(&n["body"])?,
                at: n["createdAt"].as_str().and_then(unix_ms).unwrap_or(0),
            })
        })
        .collect()
}

/// Labels with GitLab's colour, `#` left out as Leon keeps them.
fn labels<'a>(labels: impl Iterator<Item = &'a Value>, name: &str) -> Vec<Label> {
    labels
        .filter_map(|l| {
            Some(Label {
                name: text(&l[name])?,
                color: l["color"]
                    .as_str()
                    .map_or_else(String::new, |c| c.trim_start_matches('#').to_owned()),
            })
        })
        .collect()
}

fn nodes(connection: &Value) -> impl Iterator<Item = &Value> {
    connection["nodes"].as_array().into_iter().flatten()
}

fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}

/// A count GitLab gives, as far as it fits.
fn count(value: &Value) -> Option<u32> {
    value.as_u64().map(|n| u32::try_from(n).unwrap_or(u32::MAX))
}
