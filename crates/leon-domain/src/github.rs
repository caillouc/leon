//! Pull requests and issues Leon shows (NAV-6, GH-*, GL-1), independent of
//! the API and of their host: a GitLab merge request is a `PullRequest`
//! too, named with GitLab's own words on screen (I49).

use crate::{Host, Iteration};

/// State of a pull request (NAV-6), ordered from the most active: open,
/// draft, merged, closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PrState {
    /// Open, ready for review.
    Open,
    /// Open as a draft.
    Draft,
    /// Merged.
    Merged,
    /// Closed without merging.
    Closed,
}

/// Outcome of a check run (GH-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckState {
    /// Passed (or neutral).
    Pass,
    /// Skipped: it did not run.
    Skipped,
    /// Failed, cancelled or timed out.
    Fail,
    /// Queued or running.
    Pending,
}

impl CheckState {
    /// Several states summed up: failing if any fails, pending if any
    /// runs, passing if any passed, skipped when all were; `None` without
    /// any.
    pub fn worst(states: impl IntoIterator<Item = Self>) -> Option<Self> {
        states.into_iter().max_by_key(|s| match s {
            Self::Skipped => 0,
            Self::Pass => 1,
            Self::Pending => 2,
            Self::Fail => 3,
        })
    }
}

/// One CI check of a pull request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    /// Check name.
    pub name: String,
    /// Outcome.
    pub state: CheckState,
    /// Its run on GitHub (an Actions job's log), when GitHub gives one.
    pub url: Option<String>,
}

/// Which kind of GitHub item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GhKind {
    /// An issue.
    Issue,
    /// A pull request.
    PullRequest,
}

/// An issue or a pull request, by repository and number.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GhRef {
    /// Issue or pull request.
    pub kind: GhKind,
    /// `owner/name` on GitHub, `<host>/<group>/…/<name>` on GitLab.
    pub repo: String,
    /// Number.
    pub number: u64,
}

impl GhRef {
    /// An issue.
    pub fn issue(repo: &str, number: u64) -> Self {
        Self {
            kind: GhKind::Issue,
            repo: repo.to_owned(),
            number,
        }
    }

    /// A pull request.
    pub fn pull_request(repo: &str, number: u64) -> Self {
        Self {
            kind: GhKind::PullRequest,
            repo: repo.to_owned(),
            number,
        }
    }

    /// The host its repository is on (HOST-1).
    pub fn host(&self) -> Host {
        Host::of(&self.repo)
    }

    /// `#12`, or `!12` for a GitLab merge request.
    pub fn number_text(&self) -> String {
        let sign = match self.kind {
            GhKind::Issue => '#',
            GhKind::PullRequest => self.host().request_sign(),
        };
        format!("{sign}{}", self.number)
    }

    /// `owner/name#12`; `gitlab.com/group/name!12` for a merge request.
    pub fn text(&self) -> String {
        format!("{}{}", self.repo, self.number_text())
    }

    /// `name#12`, as the UI shows it: the repository without its owner.
    pub fn short(&self) -> String {
        format!("{}{}", repo_name(&self.repo), self.number_text())
    }

    /// The issue `owner/name#12` names.
    pub fn issue_from_text(text: &str) -> Option<Self> {
        let (repo, number) = text.rsplit_once('#')?;
        (repo.contains('/')).then_some(())?;
        Some(Self::issue(repo, number.parse().ok()?))
    }

    /// Its page on its host.
    pub fn url(&self) -> String {
        match (self.host(), self.kind) {
            (Host::GitHub, GhKind::PullRequest) => {
                format!("https://github.com/{}/pull/{}", self.repo, self.number)
            }
            (Host::GitHub, GhKind::Issue) => {
                format!("https://github.com/{}/issues/{}", self.repo, self.number)
            }
            (Host::GitLab, GhKind::PullRequest) => {
                format!("https://{}/-/merge_requests/{}", self.repo, self.number)
            }
            (Host::GitLab, GhKind::Issue) => {
                format!("https://{}/-/issues/{}", self.repo, self.number)
            }
        }
    }

    /// What an agent names (GL-4): a link to an issue or a request, see
    /// [`Self::from_url`], or a GitLab reference, `group/repo!12` for a merge
    /// request and `group/repo#12` for an issue. Its repository is written
    /// as Leon does (`gitlab.com/group/repo`) or as GitLab does
    /// (`group/repo`), then looked for among `gitlab`, the GitLab
    /// repositories Leon knows, else taken on gitlab.com for a merge request
    /// or a subgroup's. `owner/name#12` alone does not say whether it is a
    /// GitHub issue or pull request: `None`.
    pub fn from_reference(text: &str, gitlab: &[&str]) -> Option<Self> {
        let text = text.trim();
        if let Some(found) = Self::from_url(text) {
            return Some(found);
        }
        let (repo, kind, number) = if let Some((repo, number)) = text.rsplit_once('!') {
            (repo, GhKind::PullRequest, number)
        } else {
            let (repo, number) = text.rsplit_once('#')?;
            (repo, GhKind::Issue, number)
        };
        let number = number.parse().ok()?;
        let parts = repo.split('/').count();
        if parts < 2
            || repo
                .split('/')
                .any(|p| p.is_empty() || p.contains(char::is_whitespace))
        {
            return None;
        }
        let qualified = parts >= 3 && repo.split('/').next().is_some_and(|h| h.contains('.'));
        let known = gitlab.iter().find(|known| {
            known
                .split_once('/')
                .is_some_and(|(_, path)| path.eq_ignore_ascii_case(repo))
        });
        // A known repository first: a group may hold a dot (`my.org/…`).
        let repo = match known {
            Some(known) => (*known).to_owned(),
            None if qualified => repo.to_owned(),
            None if kind == GhKind::PullRequest || parts >= 3 => format!("gitlab.com/{repo}"),
            None => return None,
        };
        Some(Self { kind, repo, number })
    }

    /// The issue or pull request a page's address names: on GitHub
    /// `https://github.com/owner/name/issues/12` or `…/pull/12`, on a GitLab
    /// `https://<host>/<group>/…/<name>/-/issues/12` or
    /// `…/-/merge_requests/12`; with or without a tab, a query or an anchor
    /// after it.
    pub fn from_url(url: &str) -> Option<Self> {
        let rest = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"))?;
        let rest = rest.split(['?', '#']).next()?;
        if let Some(rest) = rest.strip_prefix("github.com/") {
            return Self::from_github_path(rest);
        }
        let (repo, item) = rest.split_once("/-/")?;
        let mut parts = item.split('/');
        let (kind, number) = (parts.next()?, parts.next()?.parse().ok()?);
        if Host::of(repo) != Host::GitLab || repo.split('/').any(str::is_empty) {
            return None;
        }
        match kind {
            // GitLab gives an issue's page as a work item's (recorded
            // 2026-12-05, gitlab.com).
            "issues" | "work_items" => Some(Self::issue(repo, number)),
            "merge_requests" => Some(Self::pull_request(repo, number)),
            _ => None,
        }
    }

    /// `owner/name/issues/12` or `owner/name/pull/12`, and what follows.
    fn from_github_path(rest: &str) -> Option<Self> {
        let mut parts = rest.split('/');
        let (owner, name, kind, number) =
            (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
        if owner.is_empty() || name.is_empty() {
            return None;
        }
        let repo = format!("{owner}/{name}");
        let number = number.parse().ok()?;
        match kind {
            "issues" => Some(Self::issue(&repo, number)),
            "pull" => Some(Self::pull_request(&repo, number)),
            _ => None,
        }
    }
}

/// A repository's name without its owner or group: `api` for `acme/api` and
/// `gitlab.com/acme/api`, as the UI shows it.
pub fn repo_name(repo: &str) -> &str {
    repo.rsplit_once('/').map_or(repo, |(_, name)| name)
}

/// A label (GH-4), with GitHub's own color.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    /// Name.
    pub name: String,
    /// Six hex digits, e.g. `d73a4a`.
    pub color: String,
}

/// An issue's value in a single-select field of its GitHub Project board,
/// such as "Status" (the board's column) or "Priority".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardOption {
    /// The option, e.g. "In progress" or "P1".
    pub name: String,
    /// Its place among the field's options, for the board's order.
    pub order: usize,
    /// GitHub's color name for it (`GRAY`, `BLUE`, `GREEN`…), if any.
    pub color: Option<String>,
}

/// A comment on a pull request or an issue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    /// Author login.
    pub author: String,
    /// Markdown body.
    pub body: String,
    /// When, Unix milliseconds.
    pub at: i64,
}

/// A pull request with what the right pane shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequest {
    /// `owner/name`.
    pub repo: String,
    /// Number.
    pub number: u64,
    /// Title.
    pub title: String,
    /// Web URL.
    pub url: String,
    /// State.
    pub state: PrState,
    /// Head branch.
    pub branch: String,
    /// Base branch.
    pub base: String,
    /// Labels (GH-4).
    pub labels: Vec<Label>,
    /// CI checks.
    pub checks: Vec<Check>,
    /// The checks summed up by GitHub, when the checks themselves were not
    /// read (lists).
    pub rollup: Option<CheckState>,
    /// Requested or past reviewers, by login.
    pub reviewers: Vec<String>,
    /// Who approved it, by login (GL-2); GitHub's are not read.
    pub approved_by: Vec<String>,
    /// Comments, oldest first.
    pub comments: Vec<Comment>,
    /// Markdown description. Read with the pull request alone (details).
    pub body: String,
    /// Review threads not resolved yet, oldest first. Read with the pull
    /// request alone (details).
    pub threads: Vec<ReviewThread>,
    /// Who opened it, by login; empty when GitHub did not say.
    pub author: String,
    /// The issues it closes when merged, as GitHub links them (CTX-2).
    pub closes: Vec<GhRef>,
    /// Lines added and removed, when GitHub gave them.
    pub lines: Option<(u32, u32)>,
    /// GitHub says its branch conflicts with its base: it cannot be merged
    /// until they are resolved (GH-3).
    pub conflicts: bool,
}

/// A review thread on a pull request's code, not resolved yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewThread {
    /// Its id on its host (GitHub's node id, GitLab's discussion id), to
    /// answer or resolve it (GH-8).
    pub id: String,
    /// The user may resolve it.
    pub can_resolve: bool,
    /// File it is on.
    pub path: String,
    /// Line it is on, when GitHub still knows it.
    pub line: Option<u32>,
    /// Its comments, oldest first.
    pub comments: Vec<Comment>,
    /// The last lines of the code it is on, the commented line last, each
    /// with its diff sign (`+`, `-` or a space); empty when unknown.
    pub code: Vec<String>,
}

impl PullRequest {
    /// Which pull request it is.
    pub fn item(&self) -> GhRef {
        GhRef::pull_request(&self.repo, self.number)
    }

    /// The checks summed up: failing if any fails, pending if any runs,
    /// passing otherwise; `None` without checks.
    pub fn checks_state(&self) -> Option<CheckState> {
        if self.checks.is_empty() {
            return self.rollup;
        }
        CheckState::worst(self.checks.iter().map(|c| c.state))
    }
}

/// An issue (GH-2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    /// `owner/name`.
    pub repo: String,
    /// Number.
    pub number: u64,
    /// Title.
    pub title: String,
    /// Web URL.
    pub url: String,
    /// Closed: done, for a pull request that waits for it (GH-10).
    pub closed: bool,
    /// Labels (GH-4).
    pub labels: Vec<Label>,
    /// Last update, Unix milliseconds.
    pub updated_at: i64,
    /// Its column on a GitHub Project board (the "Status" field), if any.
    pub status: Option<BoardOption>,
    /// Its "Priority" on the board, if any.
    pub priority: Option<BoardOption>,
    /// Its milestone on GitLab, if any (GL-3).
    pub milestone: Option<String>,
    /// The iterations it is planned in, one per iteration field.
    pub iterations: Vec<Iteration>,
    /// Assignees, by login. Read with the issue alone (details).
    pub assignees: Vec<String>,
    /// Markdown body. Read with the issue alone (details).
    pub body: String,
    /// Comments, oldest first. Read with the issue alone (details).
    pub comments: Vec<Comment>,
}

/// Issues grouped by their board column, in the board's order; issues on
/// no board come last, under `None`. Inside a group, by priority (in the
/// board's order, none last), else in the order given.
pub fn issues_by_status(issues: &[Issue]) -> Vec<(Option<&BoardOption>, Vec<&Issue>)> {
    let mut groups: Vec<(Option<&BoardOption>, Vec<&Issue>)> = Vec::new();
    for issue in issues {
        let key = issue.status.as_ref();
        let same = |s: Option<&BoardOption>| s.map(|s| &s.name) == key.map(|k| &k.name);
        match groups.iter_mut().find(|(s, _)| same(*s)) {
            Some((_, members)) => members.push(issue),
            None => groups.push((key, vec![issue])),
        }
    }
    groups.sort_by_key(|(s, _)| s.map_or(usize::MAX, |s| s.order));
    for (_, members) in &mut groups {
        members.sort_by_key(|i| i.priority.as_ref().map_or(usize::MAX, |p| p.order));
    }
    groups
}

/// Pull requests or issues grouped by repository (GH-3, GL-3),
/// repositories by name, each keeping the order given.
pub fn by_repo<'a, T>(
    items: &'a [T],
    repo: impl Fn(&'a T) -> &'a str,
) -> Vec<(&'a str, Vec<&'a T>)> {
    let mut groups: std::collections::BTreeMap<&str, Vec<&T>> = std::collections::BTreeMap::new();
    for item in items {
        groups.entry(repo(item)).or_default().push(item);
    }
    groups.into_iter().collect()
}

/// Pull requests grouped by repository (GH-3), repositories by name, each
/// keeping the order given.
pub fn prs_by_repo(prs: &[PullRequest]) -> Vec<(&str, Vec<&PullRequest>)> {
    by_repo(prs, |pr| &pr.repo)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_ui_shows_a_repository_without_its_owner() {
        assert_eq!(super::repo_name("acme/payments-api"), "payments-api");
        assert_eq!(super::repo_name("payments-api"), "payments-api");
        assert_eq!(
            super::GhRef::pull_request("acme/payments-api", 412).short(),
            "payments-api#412"
        );
    }

    #[test]
    fn github_addresses_name_issues_and_pull_requests() {
        use super::GhRef;
        let cases = [
            (
                "https://github.com/acme/api/issues/12",
                Some(GhRef::issue("acme/api", 12)),
            ),
            (
                "https://github.com/acme/api/pull/7/files",
                Some(GhRef::pull_request("acme/api", 7)),
            ),
            (
                "https://github.com/acme/api/pull/7#discussion_r1",
                Some(GhRef::pull_request("acme/api", 7)),
            ),
            (
                "https://github.com/acme/api/issues/12?q=1",
                Some(GhRef::issue("acme/api", 12)),
            ),
            ("https://github.com/acme/api/blob/main/a.rs", None),
            ("https://github.com/acme/api/pull/new", None),
            ("https://example.com/acme/api/pull/7", None),
        ];
        for (url, expected) in cases {
            assert_eq!(GhRef::from_url(url), expected, "{url}");
        }
    }

    #[test]
    fn gitlab_addresses_name_issues_and_merge_requests() {
        use super::GhRef;
        let cases = [
            (
                "https://gitlab.com/acme/api/-/merge_requests/7/diffs",
                Some(GhRef::pull_request("gitlab.com/acme/api", 7)),
            ),
            (
                "https://gitlab.example.com/acme/platform/api/-/issues/12#note_3",
                Some(GhRef::issue("gitlab.example.com/acme/platform/api", 12)),
            ),
            (
                "https://gitlab.com/acme/api/-/work_items/4",
                Some(GhRef::issue("gitlab.com/acme/api", 4)),
            ),
            ("https://gitlab.com/acme/api/-/pipelines/7", None),
            ("https://gitlab.com/acme/-/issues/7", None),
            ("https://gitlab.com/acme/api/-/merge_requests/new", None),
        ];
        for (url, expected) in cases {
            assert_eq!(GhRef::from_url(url), expected, "{url}");
        }
    }

    /// GL-4: what an agent may give `link_github`.
    #[test]
    fn agents_name_gitlab_items_by_reference() {
        use super::GhRef;
        let known = [
            "gitlab.example.com/team/api",
            "gitlab.com/acme/web",
            "gitlab.com/my.org/team/app",
        ];
        let cases = [
            // Written as Leon does: its host first.
            (
                "gitlab.com/acme/api!12",
                Some(GhRef::pull_request("gitlab.com/acme/api", 12)),
            ),
            (
                "gitlab.example.com/team/api#3",
                Some(GhRef::issue("gitlab.example.com/team/api", 3)),
            ),
            // Written as GitLab does: a repository Leon knows, any case.
            (
                "team/api!4",
                Some(GhRef::pull_request("gitlab.example.com/team/api", 4)),
            ),
            (" Acme/Web#5 ", Some(GhRef::issue("gitlab.com/acme/web", 5))),
            // Unknown: a merge request or a subgroup's is on gitlab.com.
            (
                "group/repo!12",
                Some(GhRef::pull_request("gitlab.com/group/repo", 12)),
            ),
            (
                "group/sub/repo#12",
                Some(GhRef::issue("gitlab.com/group/sub/repo", 12)),
            ),
            // A group with a dot, known: not read as a host.
            (
                "my.org/team/app!12",
                Some(GhRef::pull_request("gitlab.com/my.org/team/app", 12)),
            ),
            // `owner/name#12` alone: GitHub's issue or pull request, unknown.
            ("owner/name#12", None),
            // Links stay links.
            (
                "https://github.com/acme/api/pull/7",
                Some(GhRef::pull_request("acme/api", 7)),
            ),
            ("api!12", None),
            ("group/repo!x", None),
            ("group//repo!1", None),
        ];
        for (text, expected) in cases {
            assert_eq!(GhRef::from_reference(text, &known), expected, "{text}");
        }
    }

    #[test]
    fn each_host_writes_its_items_its_own_way() {
        use super::GhRef;
        let mr = GhRef::pull_request("gitlab.com/acme/api", 12);
        assert_eq!(
            (mr.text(), mr.short(), mr.url()),
            (
                "gitlab.com/acme/api!12".to_owned(),
                "api!12".to_owned(),
                "https://gitlab.com/acme/api/-/merge_requests/12".to_owned()
            )
        );
        let issue = GhRef::issue("gitlab.com/acme/api", 3);
        assert_eq!(
            (issue.short(), issue.url()),
            (
                "api#3".to_owned(),
                "https://gitlab.com/acme/api/-/issues/3".to_owned()
            )
        );
        assert_eq!(GhRef::issue_from_text(&issue.text()), Some(issue));
        let pr = GhRef::pull_request("acme/api", 7);
        assert_eq!(
            (pr.text(), pr.url()),
            (
                "acme/api#7".to_owned(),
                "https://github.com/acme/api/pull/7".to_owned()
            )
        );
        assert_eq!(GhRef::from_url(&pr.url()), Some(pr));
        assert_eq!(GhRef::from_url(&mr.url()), Some(mr));
    }

    #[test]
    fn issue_text_requires_a_repository_and_number() {
        use super::GhRef;
        let cases = [
            ("acme/api#12", Some(GhRef::issue("acme/api", 12))),
            ("acme/api#0", Some(GhRef::issue("acme/api", 0))),
            ("api#12", None),
            ("acme/api#", None),
            ("acme/api#x", None),
            ("acme/api", None),
        ];
        for (text, expected) in cases {
            assert_eq!(GhRef::issue_from_text(text), expected, "{text}");
        }
    }

    use super::{
        BoardOption, Check, CheckState, Issue, PrState, PullRequest, issues_by_status, prs_by_repo,
    };

    #[test]
    fn pull_requests_group_by_repository() {
        let pr = |repo: &str, number| PullRequest {
            repo: repo.into(),
            number,
            ..pr(&[])
        };
        let prs = [pr("acme/web", 1), pr("acme/api", 2), pr("acme/web", 3)];
        let got: Vec<(&str, Vec<u64>)> = prs_by_repo(&prs)
            .into_iter()
            .map(|(repo, list)| (repo, list.iter().map(|p| p.number).collect()))
            .collect();
        assert_eq!(got, [("acme/api", vec![2]), ("acme/web", vec![1, 3])]);
        assert_eq!(prs_by_repo(&[]).len(), 0);
    }

    fn pr(states: &[CheckState]) -> PullRequest {
        PullRequest {
            repo: "o/r".into(),
            number: 1,
            title: "t".into(),
            url: String::new(),
            state: PrState::Open,
            branch: "b".into(),
            base: "main".into(),
            labels: vec![],
            rollup: None,
            checks: states
                .iter()
                .map(|s| Check {
                    name: "c".into(),
                    state: *s,
                    url: None,
                })
                .collect(),
            reviewers: vec![],
            approved_by: vec![],
            comments: vec![],
            body: String::new(),
            threads: vec![],
            author: String::new(),
            closes: vec![],
            lines: None,
            conflicts: false,
        }
    }

    #[test]
    fn checks_sum_up() {
        assert_eq!(pr(&[]).checks_state(), None);
        assert_eq!(
            pr(&[CheckState::Pass, CheckState::Pass]).checks_state(),
            Some(CheckState::Pass)
        );
        assert_eq!(
            pr(&[CheckState::Pass, CheckState::Pending]).checks_state(),
            Some(CheckState::Pending)
        );
        assert_eq!(
            pr(&[CheckState::Pending, CheckState::Fail]).checks_state(),
            Some(CheckState::Fail)
        );
        assert_eq!(
            pr(&[CheckState::Skipped, CheckState::Pass]).checks_state(),
            Some(CheckState::Pass)
        );
        assert_eq!(
            pr(&[CheckState::Skipped, CheckState::Skipped]).checks_state(),
            Some(CheckState::Skipped)
        );
        let listed = PullRequest {
            rollup: Some(CheckState::Pending),
            ..pr(&[])
        };
        assert_eq!(listed.checks_state(), Some(CheckState::Pending));
    }

    #[test]
    fn issues_group_in_board_order_with_no_status_last() {
        type Groups<'a> = Vec<(Option<&'a str>, Vec<u64>)>;
        let issue = |number, status: Option<(&str, usize)>| Issue {
            repo: "o/r".into(),
            number,
            title: String::new(),
            url: String::new(),
            closed: false,
            labels: vec![],
            updated_at: 0,
            status: status.map(|(name, order)| BoardOption {
                name: name.into(),
                order,
                color: None,
            }),
            milestone: None,
            priority: None,
            iterations: vec![],
            assignees: vec![],
            body: String::new(),
            comments: vec![],
        };
        let urgent = |number, status| Issue {
            milestone: None,
            priority: Some(BoardOption {
                name: "P0".into(),
                order: 0,
                color: None,
            }),
            ..issue(number, status)
        };
        let cases: [(Vec<Issue>, Groups); 3] = [
            (vec![], vec![]),
            (
                vec![issue(1, None), issue(2, None)],
                vec![(None, vec![1, 2])],
            ),
            (
                vec![
                    issue(1, None),
                    issue(2, Some(("Done", 3))),
                    issue(3, Some(("Todo", 0))),
                    issue(4, Some(("In progress", 1))),
                    issue(5, Some(("Todo", 0))),
                ],
                vec![
                    (Some("Todo"), vec![3, 5]),
                    (Some("In progress"), vec![4]),
                    (Some("Done"), vec![2]),
                    (None, vec![1]),
                ],
            ),
        ];
        let prioritised = (
            vec![
                issue(1, Some(("Todo", 0))),
                urgent(2, Some(("Todo", 0))),
                issue(3, Some(("Todo", 0))),
            ],
            vec![(Some("Todo"), vec![2, 1, 3])],
        );
        for (issues, expected) in cases.into_iter().chain([prioritised]) {
            let got: Vec<_> = issues_by_status(&issues)
                .into_iter()
                .map(|(s, members)| {
                    (
                        s.map(|s| s.name.as_str()),
                        members.iter().map(|i| i.number).collect::<Vec<_>>(),
                    )
                })
                .collect();
            assert_eq!(got, expected);
        }
    }
}
