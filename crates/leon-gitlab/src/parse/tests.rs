//! Recorded from glab 1.131.0 on gitlab.com (2026-12-05), every name,
//! host, repository, branch, title and text scrubbed to invented values.

use leon_domain::{
    Check, CheckState, Comment, GhRef, Issue, Label, PrState, PullRequest, ReviewThread, unix_ms,
};
use serde_json::json;

use super::{
    LoggedIn, branch_pipeline, closes_issues, hosts, issue, merge_request, merge_request_number,
    my_issues, my_merge_requests, repositories,
};

macro_rules! fixture {
    ($name:literal) => {
        include_str!(concat!("../../fixtures/glab/1.131.0/", $name))
    };
}

const HOST: &str = "gitlab.example.com";

fn at(text: &str) -> i64 {
    unix_ms(text).unwrap()
}

/// A branch's open draft merge request, its pipeline passed.
#[test]
fn recorded_branch_merge_request() {
    let json = fixture!("merge-request-branch.json");
    let mr = merge_request(json, "feature/change-2").unwrap().unwrap();
    let expected = PullRequest {
        repo: format!("{HOST}/acme/repo-2"),
        number: 1,
        title: "Draft: Change 1".into(),
        url: format!("https://{HOST}/acme/repo-2/-/merge_requests/1"),
        state: PrState::Draft,
        branch: "feature/change-2".into(),
        base: "main".into(),
        labels: vec![],
        checks: vec![Check {
            name: "verify".into(),
            state: CheckState::Pass,
            url: Some(format!("https://{HOST}/acme/repo-2/-/jobs/1001")),
        }],
        rollup: None,
        reviewers: vec![],
        approved_by: vec![],
        // GitLab's own notes ("added 1 commit") are not comments.
        comments: vec![],
        body: "What it changes, and why.".into(),
        threads: vec![],
        author: "dev-b".into(),
        closes: vec![],
        lines: Some((25_546, 59)),
        conflicts: false,
    };
    assert_eq!(mr, expected);
    assert_eq!(mr.item().short(), "repo-2!1");
    // The repository's default branch has no request of its own.
    assert_eq!(merge_request(json, "main").unwrap(), None);
}

#[test]
fn recorded_labels_keep_their_colour() {
    let mr = merge_request(
        fixture!("merge-request-branch-labels.json"),
        "feature/change-3",
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        mr.labels,
        [Label {
            name: "codex".into(),
            color: "6699cc".into(),
        }]
    );
    assert_eq!((mr.state, mr.checks_state()), (PrState::Open, None));
}

#[test]
fn recorded_branch_without_a_merge_request() {
    let json = fixture!("merge-request-branch-none.json");
    assert_eq!(merge_request(json, "main").unwrap(), None);
    assert_eq!(merge_request(json, "feature/x").unwrap(), None);
}

/// A merge request read by number: merged, two threads on its code still
/// open, a resolved one left out.
#[test]
fn recorded_merge_request_with_open_threads() {
    let mr = merge_request_number(fixture!("merge-request-number.json"))
        .unwrap()
        .unwrap();
    assert_eq!(
        (mr.number, mr.state, mr.base.as_str()),
        (24, PrState::Merged, "master")
    );
    let thread = |n: u32, line| ReviewThread {
        id: format!("{n:040x}"),
        can_resolve: true,
        path: "src/app/auth.ts".into(),
        line: Some(line),
        comments: vec![Comment {
            author: "dev-b".into(),
            body: format!("Comment {n}.1 on this line."),
            at: at("2024-02-26T20:14:53Z"),
        }],
        code: vec![],
    };
    let codeless: Vec<ReviewThread> = mr
        .threads
        .iter()
        .map(|t| ReviewThread {
            code: vec![],
            ..t.clone()
        })
        .collect();
    assert_eq!(codeless, [thread(4, 10), thread(5, 23)]);
    // The last lines of the code, the commented one last, with their sign.
    assert_eq!(
        mr.threads[0].code,
        [
            "+    line(7);",
            "+    line(8);",
            "+    line(9);",
            "+    line(10);"
        ]
    );
    assert_eq!(mr.comments, []);
}

/// My merge requests: approved, in conflict, a pipeline waiting for a
/// manual job, labels; the pipeline summed up, its jobs not read.
#[test]
fn recorded_my_merge_requests() {
    let mrs = my_merge_requests(fixture!("my-merge-requests.json")).unwrap();
    assert_eq!(mrs.len(), 8);
    assert!(mrs.iter().all(|mr| mr.repo.starts_with(HOST)));
    assert_eq!(
        (mrs[0].state, mrs[0].rollup),
        (PrState::Draft, Some(CheckState::Pass))
    );
    let approved = &mrs[4];
    assert_eq!(approved.number, 3);
    assert_eq!(approved.approved_by, ["dev-b"]);
    assert_eq!(approved.rollup, Some(CheckState::Skipped));
    assert!(mrs[5].conflicts);
    assert_eq!(mrs[3].labels[0].name, "codex");
}

#[test]
fn recorded_failed_and_missing_pipelines() {
    let failed = branch_pipeline(fixture!("branch-pipeline-failed.json"), HOST).unwrap();
    assert_eq!(
        failed,
        [Check {
            name: "test".into(),
            state: CheckState::Fail,
            url: Some(format!("https://{HOST}/acme/repo-8/-/jobs/1002")),
        }]
    );
    assert_eq!(
        branch_pipeline(fixture!("branch-pipeline-none.json"), HOST).unwrap(),
        []
    );
}

/// GitLab gives an issue's page as a work item's.
#[test]
fn recorded_issue() {
    let found = issue(fixture!("issue.json")).unwrap().unwrap();
    let expected = Issue {
        repo: format!("{HOST}/acme/repo-7"),
        number: 6,
        title: "Show the image link in the overview".into(),
        url: format!("https://{HOST}/acme/repo-7/-/work_items/6"),
        closed: false,
        labels: vec![Label {
            name: "Done".into(),
            color: "c21e56".into(),
        }],
        updated_at: at("2022-11-12T01:51:13Z"),
        status: None,
        priority: None,
        milestone: None,
        iterations: vec![],
        assignees: vec![],
        body: String::new(),
        comments: vec![],
    };
    assert_eq!(found, expected);
}

#[test]
fn recorded_my_issues() {
    let issues = my_issues(fixture!("my-issues.json")).unwrap();
    let numbers: Vec<(String, u64)> = issues.iter().map(|i| (i.repo.clone(), i.number)).collect();
    let repo = format!("{HOST}/acme/repo-7");
    assert_eq!(numbers, [4, 3, 2, 1].map(|n| (repo.clone(), n)));
    assert_eq!(issues[0].assignees, ["dev-b"]);
    assert_eq!(issues[0].labels[0].color, "c21e56");
}

/// Shapes no recorded item had: a milestone, comments, issues closed.
/// From GitLab's API documentation (GraphQL `Issue.milestone`, `Note`;
/// REST `closes_issues`), read 2026-12-05; ⚠️ not recorded.
#[test]
fn milestones_comments_and_closed_issues() {
    let rest = json!([{ "iid": 9, "title": "Slow upload", "state": "opened",
        "web_url": "https://gitlab.com/acme/api/-/issues/9", "labels": [],
        "milestone": { "title": "v2.1" }, "assignees": [], "updated_at": "2026-12-01T10:00:00Z" }]);
    let issues = my_issues(&rest.to_string()).unwrap();
    assert_eq!(issues[0].milestone.as_deref(), Some("v2.1"));
    let graphql = json!({ "data": { "project": { "issue": {
        "iid": "9", "title": "Slow upload", "state": "closed", "webUrl": "https://gitlab.com/acme/api/-/issues/9",
        "milestone": { "title": "v2.1" },
        "notes": { "nodes": [
            { "body": "closed", "system": true, "author": { "username": "dev-a" }, "createdAt": "2026-12-01T10:00:00Z" },
            { "body": "Seen it too.", "system": false, "author": null, "createdAt": "2026-12-01T09:00:00Z" }
        ] } } } } });
    let found = issue(&graphql.to_string()).unwrap().unwrap();
    assert!(found.closed);
    assert_eq!(found.milestone.as_deref(), Some("v2.1"));
    assert_eq!(
        found.comments,
        [Comment {
            author: String::new(),
            body: "Seen it too.".into(),
            at: at("2026-12-01T09:00:00Z"),
        }]
    );
    let closes = json!([{ "iid": 9, "web_url": "https://gitlab.com/acme/api/-/issues/9" }]);
    assert_eq!(
        closes_issues(&closes.to_string()).unwrap(),
        [GhRef::issue("gitlab.com/acme/api", 9)]
    );
    assert_eq!(
        closes_issues(fixture!("closes-issues-none.json")).unwrap(),
        []
    );
}

/// A general discussion is a comment; on a merge request a failed job
/// allowed to fail passes, and a running one is pending.
#[test]
fn comments_and_job_states() {
    let mr = json!({ "data": { "project": { "mergeRequest": {
        "iid": "2", "title": "t", "webUrl": "https://gitlab.com/acme/api/-/merge_requests/2",
        "state": "opened", "draft": false, "sourceBranch": "b", "targetBranch": "main",
        "headPipeline": { "status": "RUNNING", "jobs": { "nodes": [
            { "name": "lint", "status": "FAILED", "allowFailure": true },
            { "name": "test", "status": "RUNNING", "allowFailure": false }
        ] } },
        "discussions": { "nodes": [
            { "id": "gid://gitlab/Discussion/ab", "resolvable": true, "resolved": true,
              "notes": { "nodes": [{ "body": "Looks good.", "system": false,
                "author": { "username": "dev-a" }, "createdAt": "2026-12-01T10:00:00Z", "position": null }] } }
        ] } } } } });
    let mr = merge_request_number(&mr.to_string()).unwrap().unwrap();
    let states: Vec<CheckState> = mr.checks.iter().map(|c| c.state).collect();
    assert_eq!(states, [CheckState::Pass, CheckState::Pending]);
    assert_eq!(mr.comments[0].body, "Looks good.");
    assert_eq!(mr.threads, []);
}

#[test]
fn recorded_auth_status() {
    assert_eq!(
        hosts(fixture!("auth-status.json")).unwrap(),
        [LoggedIn {
            host: HOST.into(),
            ok: true,
        }]
    );
}

/// HOST-2: my repositories, each as Leon writes it, its host first.
#[test]
fn recorded_repositories_i_am_a_member_of() {
    let repos = repositories(fixture!("repo-list-member.json")).unwrap();
    let names: Vec<&str> = repos.iter().map(|r| r.repo.as_str()).collect();
    assert_eq!(
        names,
        [
            "gitlab.example.com/acme/repo-1",
            "gitlab.example.com/acme-labs/repo-2",
            "gitlab.example.com/acme/repo-3",
            "gitlab.example.com/acme/repo-4"
        ]
    );
    assert_eq!(repos[0].url, "https://gitlab.example.com/acme/repo-1");
}
