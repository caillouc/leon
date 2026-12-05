//! Each host's own words on screen and the actions its requests offer
//! (HOST-1, GL-1, GL-2, I49): "pull request" and `#12` on GitHub, "merge
//! request" and `!12` on GitLab; a Copilot review on GitHub, an approval
//! on GitLab. A screen about both names both.

use leon_domain::Host;

/// The hosts `repos` are on, GitHub first; GitHub alone when none, as Leon
/// always showed it.
pub(crate) fn hosts<'a>(repos: impl IntoIterator<Item = &'a str>) -> Vec<Host> {
    let mut hosts: Vec<Host> = repos.into_iter().map(Host::of).collect();
    hosts.sort();
    hosts.dedup();
    if hosts.is_empty() {
        hosts.push(Host::GitHub);
    }
    hosts
}

/// "GitHub", "GitLab", "GitHub and GitLab".
pub(crate) fn names(hosts: &[Host]) -> String {
    joined(hosts.iter().map(|h| h.name().to_owned()))
}

/// "pull requests", "merge requests", "pull requests and merge requests".
pub(crate) fn requests(hosts: &[Host]) -> String {
    joined(hosts.iter().map(|h| format!("{}s", h.request())))
}

/// The same, with a capital: a section's label.
pub(crate) fn requests_label(hosts: &[Host]) -> String {
    let words = requests(hosts);
    let mut chars = words.chars();
    chars.next().map_or(words.clone(), |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

fn joined(words: impl Iterator<Item = String>) -> String {
    words.collect::<Vec<_>>().join(" and ")
}

/// What a request's page offers beside draft or ready.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Offer {
    /// "Request Copilot review" (GH-5).
    CopilotReview,
    /// "Approve" (GL-2).
    Approve,
}

/// The actions a request of `host` offers, left to right.
pub(crate) fn offers(host: Host) -> Vec<Offer> {
    let copilot = host.has_copilot_review().then_some(Offer::CopilotReview);
    let approve = host.has_approve().then_some(Offer::Approve);
    copilot.into_iter().chain(approve).collect()
}

/// "Open on GitHub", "Open on GitLab".
pub(crate) fn open_on(host: Host) -> &'static str {
    match host {
        Host::GitHub => "Open on GitHub",
        Host::GitLab => "Open on GitLab",
    }
}

/// The comment box's placeholder: "Comment on GitHub", "Comment on GitLab".
pub(crate) fn comment_on(host: Host) -> &'static str {
    match host {
        Host::GitHub => "Comment on GitHub",
        Host::GitLab => "Comment on GitLab",
    }
}

#[cfg(test)]
mod tests {
    use leon_domain::{GhRef, Host};

    use super::{Offer, comment_on, hosts, names, offers, open_on, requests, requests_label};

    #[test]
    fn each_host_has_its_words() {
        let github = hosts(["acme/api"]);
        let gitlab = hosts(["gitlab.com/acme/api", "gitlab.example.com/team/web"]);
        let both = hosts(["gitlab.com/acme/api", "acme/api"]);
        let none = hosts([]);
        let cases = [
            (&github, "GitHub", "pull requests", "Pull requests"),
            (&gitlab, "GitLab", "merge requests", "Merge requests"),
            (
                &both,
                "GitHub and GitLab",
                "pull requests and merge requests",
                "Pull requests and merge requests",
            ),
            // Nothing known yet: as Leon always showed it.
            (&none, "GitHub", "pull requests", "Pull requests"),
        ];
        for (hosts, name, words, label) in cases {
            assert_eq!(
                (names(hosts), requests(hosts), requests_label(hosts)),
                (name.to_owned(), words.to_owned(), label.to_owned())
            );
        }
        assert_eq!(GhRef::pull_request("acme/api", 7).short(), "api#7");
        assert_eq!(
            GhRef::pull_request("gitlab.com/acme/api", 7).short(),
            "api!7"
        );
        assert_eq!(GhRef::issue("gitlab.com/acme/api", 7).short(), "api#7");
        assert_eq!(open_on(Host::GitLab), "Open on GitLab");
        assert_eq!(comment_on(Host::GitLab), "Comment on GitLab");
        assert_eq!(comment_on(Host::GitHub), "Comment on GitHub");
    }

    #[test]
    fn each_host_offers_its_own_actions() {
        assert_eq!(offers(Host::GitHub), [Offer::CopilotReview]);
        assert_eq!(offers(Host::GitLab), [Offer::Approve]);
    }
}
