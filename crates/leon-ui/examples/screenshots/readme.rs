//! The README's two pictures (`-- docs --readme`): a calm, made-up project.
//! In its one flow the user talks to a planner, which has a second planner
//! check its plan and starts two coders, each handing off to its reviewer;
//! the user also asks Claude Code a side question. Everyone is done, so the
//! pictures show the app more than its statuses.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use leon_core::{ConversationView, FlowView, Snapshot, TranscriptView};
use leon_domain::{
    BackendKind, Check, CheckState, Conversation, ConversationId, ConversationSettings, Entry,
    Flow, FlowId, GhKind, GhRef, Issue, PrState, Project, ProjectId, PullRequest, Status, Todo,
    TodoId, Usage,
};
use leon_ui::preview::Shot;

use crate::{hours_ago, options, repo};

const API: &str = "acme/bookshelf-api";
const WEB: &str = "acme/bookshelf-web";
const API_TREE: &str = "/code/bookshelf-api/.worktrees/rate-limit";
const WEB_TREE: &str = "/code/bookshelf-web/.worktrees/rate-limit";

/// The pictures, named as the README shows them.
pub fn shots() -> Vec<(String, Shot)> {
    vec![
        (
            "conversation".to_owned(),
            Shot::Agent(FlowId(1), ConversationId(1)),
        ),
        ("flow".to_owned(), Shot::Flow(FlowId(1))),
    ]
}

/// Who a conversation is: its agent (none for a plain CLI conversation),
/// its name, CLI and folder, who started it and whose work it continues.
#[derive(Clone, Copy)]
struct Who {
    agent: Option<&'static str>,
    name: &'static str,
    backend: BackendKind,
    folder: &'static str,
    started_by: Option<i64>,
    continues: Option<i64>,
}

fn conversation(id: i64, who: Who) -> ConversationView {
    let model = if who.backend == BackendKind::Codex {
        "gpt-6-luna"
    } else {
        "claude-opus-5-5"
    };
    ConversationView {
        conversation: Conversation {
            id: ConversationId(id),
            flow: FlowId(1),
            started_by: who.started_by.map(ConversationId),
            continues: who.continues.map(ConversationId),
            settings: ConversationSettings {
                backend: who.backend,
                agent: who.agent.map(str::to_owned),
                model: Some(model.to_owned()),
                effort: Some("high".to_owned()),
                permission: "auto".to_owned(),
            },
            working_dir: PathBuf::from(who.folder),
            cli_session: Some("s".to_owned()),
            unread: false,
            folder: None,
            tab_closed: false,
            failed: false,
            stopped: false,
        },
        status: Status::Idle,
        subagents: leon_core::Subagents::default(),
        plan: Vec::new(),
        question: None,
        suggestions: Vec::new(),
        name: who.name.into(),
        folder: None,
        waiting_for: Vec::new(),
        queued: Vec::new(),
        asked: Vec::new(),
    }
}

/// The flow's team (see the module's doc).
fn team() -> Vec<ConversationView> {
    let agent = |agent, name, backend, folder, (started_by, continues)| Who {
        agent: Some(agent),
        name,
        backend,
        folder,
        started_by,
        continues,
    };
    let (claude, codex) = (BackendKind::ClaudeCode, BackendKind::Codex);
    let by_planner = (Some(1), None);
    [
        agent("planner", "planner 1", claude, API_TREE, (None, None)),
        agent("coder", "coder 1", codex, API_TREE, by_planner),
        agent("coder", "coder 2", codex, WEB_TREE, by_planner),
        agent(
            "reviewer",
            "reviewer 1",
            claude,
            API_TREE,
            (Some(1), Some(2)),
        ),
        agent(
            "reviewer",
            "reviewer 2",
            claude,
            WEB_TREE,
            (Some(1), Some(3)),
        ),
        agent("planner", "planner 2", claude, API_TREE, by_planner),
        Who {
            agent: None,
            name: "Claude Code",
            backend: claude,
            folder: "/code/bookshelf-api",
            started_by: None,
            continues: None,
        },
    ]
    .into_iter()
    .zip(1..)
    .map(|(who, id)| conversation(id, who))
    .collect()
}

fn flow(id: i64, project: i64, title: &str, links: Vec<GhRef>) -> FlowView {
    let issues = links
        .iter()
        .filter(|link| link.kind == GhKind::Issue)
        .cloned()
        .collect();
    FlowView {
        flow: Flow {
            id: FlowId(id),
            project: ProjectId(project),
            title: title.into(),
            pinned: false,
            archived: None,
            unread: false,
            updated_at: hours_ago(id * 3),
            folders: Vec::new(),
            links,
            after: Vec::new(),
            todo_position: id,
            map: false,
        },
        status: if id == 3 {
            Status::Running
        } else {
            Status::Idle
        },
        conversations: if id == 1 {
            (1..=7).map(ConversationId).collect()
        } else {
            Vec::new()
        },
        folders: Vec::new(),
        issues,
    }
}

/// Entries a minute apart, ending an hour ago.
fn entries(list: Vec<Entry>) -> Arc<TranscriptView> {
    let start = hours_ago(1) - i64::try_from(list.len()).unwrap_or(0) * 60_000;
    Arc::new(TranscriptView {
        entries: Arc::new(
            list.into_iter()
                .zip(0..)
                .map(|(entry, ix)| leon_domain::TimedEntry {
                    at: start + ix * 60_000,
                    entry,
                })
                .collect(),
        ),
        partial: None,
    })
}

fn tool(id: &str, name: &str, detail: &str) -> Entry {
    Entry::Tool {
        id: id.into(),
        name: name.into(),
        detail: detail.into(),
        purpose: None,
        output: Some("…".into()),
        failed: false,
    }
}

fn said(text: &str) -> Entry {
    Entry::Agent { text: text.into() }
}

fn user(text: &str) -> Entry {
    Entry::User { text: text.into() }
}

fn from(id: i64, text: &str, answer: bool) -> Entry {
    Entry::FromAgent {
        from: ConversationId(id),
        text: text.into(),
        answer,
    }
}

fn end(input_tokens: u64, output_tokens: u64, cost: f64) -> Entry {
    Entry::TurnEnd {
        usage: Some(Usage {
            input_tokens,
            output_tokens,
            cost_usd: Some(cost),
        }),
    }
}

/// What each helper of the planner answered it.
const CODER_1: &str = "Done on branch `rate-limit`: a token bucket per key, its middleware on `/search` and `/books`, and 5 tests, all passing.";
const CODER_2: &str = "Done: API settings show each key's limit and what is left this minute, read from the new headers.";
const REVIEWER_1: &str = "Approved. One minor point: buckets of keys no longer used are never cleared; fine at today's traffic.";
const REVIEWER_2: &str = "Approved. The counter refreshes every 10 s, which is enough.";
const PLANNER_2: &str =
    "The plan holds. Keep the bucket per key rather than per IP: many clients share an office IP.";

/// The planner: the request, its plan checked by the second planner, the
/// go-ahead, the team's reports, its summary and a follow-up question.
fn planner() -> Arc<TranscriptView> {
    entries(vec![
        user(
            "Clients of the public API can flood `/search`. Add a rate limit per API key, 60 requests a minute, and tell clients when they can retry.",
        ),
        tool("p1", "Read", "src/api/router.rs"),
        tool("p2", "Read", "src/auth/api_key.rs"),
        said(
            "**Plan**\n\n1. A token bucket per API key, in memory: 60 requests a minute.\n2. Over the limit, answer `429 Too Many Requests` with `Retry-After`.\n3. Show each key's limit in the web app's API settings.\n\n**TLDR:** 60 a minute per key, then `429`. Approve it to start.",
        ),
        end(38_400, 1_240, 0.31),
        from(6, PLANNER_2, true),
        user("Go ahead."),
        from(2, CODER_1, true),
        from(4, REVIEWER_1, true),
        from(3, CODER_2, true),
        from(5, REVIEWER_2, true),
        said(
            "**Done.** Two pull requests, both reviewed:\n\n| Pull request | What | State |\n|---|---|---|\n| #128 bookshelf-api | 60 requests a minute per key, then `429` with `Retry-After` | checks green |\n| #64 bookshelf-web | each key's limit and what is left, in API settings | draft |\n\nMerge #128 first: the settings page reads the headers it adds. The reviewer's note on unused buckets is left as a to-do.\n\n**TLDR:** merge #128, then #64.",
        ),
        end(52_100, 860, 0.27),
        user("Do admin keys get the same limit?"),
        tool("p3", "Read", "src/api/rate_limit.rs"),
        said(
            "No. Admin keys skip the limit: `ApiKey::is_admin` is checked before the bucket (`src/api/rate_limit.rs:22`), so internal jobs are never slowed down.\n\n```rust\nif key.is_admin() {\n    return next.run(request).await;\n}\n```\n\nIf you want them limited too, I can give them their own, higher limit, say 600 a minute.",
        ),
        end(54_800, 410, 0.09),
    ])
}

/// The planner's helpers, each asked once, and the user's side question to
/// Claude Code.
fn others() -> HashMap<ConversationId, Arc<TranscriptView>> {
    let helper = |request: &str, work: Vec<Entry>, answer: &str| {
        let mut list = vec![from(1, request, false)];
        list.extend(work);
        list.extend([said(answer), end(24_000, 700, 0.12)]);
        entries(list)
    };
    let edited = |id, path| tool(id, "Edited", path);
    HashMap::from([
        (
            ConversationId(2),
            helper(
                "Implement steps 1 and 2 of the plan in `bookshelf-api`, with tests.",
                vec![
                    edited("c1", "src/api/rate_limit.rs"),
                    tool("c2", "Ran", "cargo test rate_limit"),
                ],
                CODER_1,
            ),
        ),
        (
            ConversationId(3),
            helper(
                "Implement step 3 in `bookshelf-web`.",
                vec![edited("w1", "src/settings/ApiKeys.tsx")],
                CODER_2,
            ),
        ),
        (
            ConversationId(4),
            helper(
                "Review coder 1's branch against `main`.",
                vec![tool("r1", "Read", "src/api/rate_limit.rs")],
                REVIEWER_1,
            ),
        ),
        (
            ConversationId(5),
            helper(
                "Review coder 2's branch against `main`.",
                vec![tool("r2", "Read", "src/settings/ApiKeys.tsx")],
                REVIEWER_2,
            ),
        ),
        (
            ConversationId(6),
            helper(
                "Second opinion on this plan, before it starts.",
                Vec::new(),
                PLANNER_2,
            ),
        ),
        (
            ConversationId(7),
            entries(vec![
                user("What should a client do with `Retry-After`?"),
                said(
                    "Wait that many seconds before trying again. Most HTTP clients can do it for you.",
                ),
                end(9_200, 140, 0.02),
            ]),
        ),
    ])
}

/// The flow's pull requests, checks green, and the issues they close.
fn github() -> (Linked<PullRequest>, Linked<Issue>) {
    let check = |name: &str| Check {
        name: name.into(),
        state: CheckState::Pass,
        url: None,
    };
    let pr = |repo: &str, number, title, state, issue| PullRequest {
        repo: repo.into(),
        branch: "rate-limit".into(),
        labels: Vec::new(),
        checks: vec![check("build"), check("test")],
        comments: Vec::new(),
        threads: Vec::new(),
        closes: vec![GhRef::issue(repo, issue)],
        conflicts: false,
        ..repo::pr(number, title, state)
    };
    let issue = |repo: &str, number, title: &str| Issue {
        repo: repo.into(),
        number,
        title: title.into(),
        labels: Vec::new(),
        status: None,
        priority: None,
        iterations: Vec::new(),
        ..repo::my_issues()[0].clone()
    };
    let prs = [
        pr(
            API,
            128,
            "Rate limit the public API per key",
            PrState::Open,
            121,
        ),
        pr(WEB, 64, "Show API limits in settings", PrState::Draft, 58),
    ];
    let issues = [
        issue(API, 121, "Public API has no rate limit"),
        issue(WEB, 58, "Show API limits in settings"),
    ];
    (
        Arc::new(prs.into_iter().map(|pr| (pr.item(), pr)).collect()),
        Arc::new(
            issues
                .into_iter()
                .map(|i| (GhRef::issue(&i.repo, i.number), i))
                .collect(),
        ),
    )
}

/// What GitHub said, by reference.
type Linked<T> = Arc<HashMap<GhRef, T>>;

fn todos() -> Vec<Todo> {
    let todo = |id, (when, what): (&str, &str), by: Option<i64>| Todo {
        id: TodoId(id),
        flow: FlowId(1),
        when: when.into(),
        what: what.into(),
        done: false,
        by: by.map(ConversationId),
        added_at: hours_ago(id),
    };
    vec![
        todo(1, ("Once #128 is deployed", "Merge #64"), Some(1)),
        todo(
            2,
            ("Next week", "Clear the buckets of unused keys"),
            Some(1),
        ),
        todo(3, ("", "Tell the partners about the limit"), None),
    ]
}

pub fn sample() -> Snapshot {
    let links = vec![
        GhRef::issue(API, 121),
        GhRef::issue(WEB, 58),
        GhRef::pull_request(API, 128),
        GhRef::pull_request(WEB, 64),
    ];
    let flows = vec![
        flow(1, 1, "Rate limit the public API", links),
        flow(2, 1, "Paginate search results", Vec::new()),
        flow(3, 2, "Dark mode for settings", Vec::new()),
        flow(4, 2, "Upgrade the date picker", Vec::new()),
    ];
    let mut transcripts = others();
    transcripts.insert(ConversationId(1), planner());
    let (linked_prs, linked_issues) = github();
    let project = |id, name: &str| Project {
        id: ProjectId(id),
        name: name.into(),
        path: format!("/code/{name}").into(),
        collapsed: false,
    };
    Snapshot {
        loaded: true,
        projects: Arc::new(vec![
            project(1, "bookshelf-api"),
            project(2, "bookshelf-web"),
        ]),
        flows: Arc::new(flows),
        conversations: Arc::new(team().into_iter().map(|c| (c.conversation.id, c)).collect()),
        transcripts,
        options: Arc::new(options()),
        linked_prs,
        linked_issues,
        todos: Arc::new(todos()),
        notifications: Arc::new(Vec::new()),
        ..Snapshot::default()
    }
}
