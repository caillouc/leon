//! Issues and pull requests linked to a flow (CTX-2): the issue it was
//! started for, and those its agents link with Leon's `link_github` tool.
//! Each is read from its host (GitHub or GitLab, GL-4) for Info when linked, at startup and at each
//! tick, like the folders' pull requests. An agent also marks which must
//! be done before which (GH-10).

use std::collections::HashSet;

use leon_domain::{FlowId, GhKind, GhRef, Refused, set_after};

use crate::app::Core;
use crate::repo::Internal;

impl Core {
    /// An agent's `link_github`: links `url` to flow `id` (CTX-2) and, with
    /// `after`, the items to be done before it, which then replace those
    /// said before (GH-10). The answer, or why nothing changed, is for the
    /// agent.
    pub(crate) fn link_github(
        &mut self,
        id: FlowId,
        url: &str,
        after: Option<Vec<String>>,
    ) -> Result<String, String> {
        let known = self.known_gitlab();
        let known: Vec<&str> = known.iter().map(String::as_str).collect();
        let item = self.readable_reference(url, &known)?;
        let text = item.text();
        let Some(urls) = after else {
            self.link(id, item);
            return Ok(format!("Linked {text} to the flow: Leon shows it in Info."));
        };
        let mut needs: Vec<GhRef> = Vec::new();
        for url in &urls {
            let need = self.readable_reference(url, &known)?;
            if !needs.contains(&need) {
                needs.push(need);
            }
        }
        let marks = self
            .state
            .flows
            .iter()
            .find(|f| f.id == id)
            .map_or(&[][..], |f| f.after.as_slice());
        let marks = set_after(marks, &item, &needs).map_err(|refused| match refused {
            Refused::Itself => format!(
                "{text} cannot come after itself: leave it out of `after`. Nothing changed."
            ),
            Refused::Mixed(other) => {
                let kind = |item: &GhRef| match item.kind {
                    GhKind::PullRequest => format!("a {}", item.host().request()),
                    GhKind::Issue => "an issue".to_owned(),
                };
                format!(
                    "{text} is {} and {} {}: a pull request only comes after pull requests, \
                     an issue after issues. Nothing changed.",
                    kind(&item),
                    other.text(),
                    kind(&other),
                )
            }
            Refused::Cycle(other) => format!(
                "{} already comes after {text}, directly or through others, so {text} cannot \
                 come after it. Nothing changed.",
                other.text()
            ),
        })?;
        self.link(id, item);
        for need in &needs {
            self.link(id, need.clone());
        }
        self.edit(id, |f| f.after = marks);
        let order = if needs.is_empty() {
            "waiting for nothing".to_owned()
        } else {
            let texts: Vec<String> = needs.iter().map(GhRef::text).collect();
            format!("after {}", texts.join(", "))
        };
        Ok(format!(
            "Linked {text} to the flow, {order}: Leon shows it in Info."
        ))
    }

    /// What `url` names, on a host Leon reads, or why not for the agent.
    fn readable_reference(&self, url: &str, known: &[&str]) -> Result<GhRef, String> {
        let item = from_reference(url, known)?;
        if self.readable(&item) {
            return Ok(item);
        }
        let host = item.repo.split('/').next().unwrap_or_default();
        Err(format!(
            "{url} is on {host}, which the GitLab CLI is not logged in to: Leon cannot read \
             it. The user can log in from Leon's Repositories page, or run `{}`, then link \
             it again.",
            leon_domain::Host::GitLab.login_command(host)
        ))
    }

    /// Links `item` to flow `id`, once, and reads it.
    pub(crate) fn link(&mut self, id: FlowId, item: GhRef) {
        let new = self
            .state
            .flows
            .iter()
            .find(|c| c.id == id)
            .is_some_and(|c| !c.links.contains(&item));
        if new {
            self.edit(id, |c| c.links.push(item.clone()));
        }
        self.read_link(item);
    }

    /// Reads every link of the flows not archived.
    pub(crate) fn refresh_links(&mut self) {
        let mut seen = HashSet::new();
        let links: Vec<GhRef> = self
            .state
            .flows
            .iter()
            .filter(|c| c.archived.is_none())
            .flat_map(|c| c.links.iter().cloned())
            .filter(|item| seen.insert(item.clone()))
            .collect();
        for item in links {
            self.read_link(item);
        }
    }

    /// Whether `item` is linked to a flow: an action on it reads it again.
    pub(crate) fn is_linked(&self, item: &GhRef) -> bool {
        self.state.flows.iter().any(|c| c.links.contains(item))
    }

    /// Reads a linked issue or pull request in the background.
    pub(crate) fn read_link(&mut self, item: GhRef) {
        if !self.links_in_flight.insert(item.clone()) {
            self.links_dirty.insert(item);
            return;
        }
        let hosts = self.hosts();
        let tx = self.internal_tx.clone();
        crate::jobs::spawn(move || {
            let host = hosts.of(&item.repo);
            let read = match item.kind {
                GhKind::Issue => host
                    .issue(&item.repo, item.number)
                    .map(|issue| Internal::LinkedIssue(item.clone(), Box::new(issue))),
                GhKind::PullRequest => host
                    .pull_request_by_number(&item.repo, item.number)
                    .map(|pr| Internal::LinkedPr(item.clone(), Box::new(pr))),
            };
            match read {
                Ok(found) => {
                    let _ = tx.send(found);
                }
                Err(error) => {
                    tracing::debug!(%error, item = %item.text(), "reading a linked item");
                    let _ = tx.send(Internal::LinkReadDone(item));
                }
            }
        });
    }

    pub(crate) fn link_read_done(&mut self, item: GhRef) {
        self.links_in_flight.remove(&item);
        if self.links_dirty.remove(&item) {
            self.read_link(item);
        }
    }
}

/// The issue or request `url` links to or names (GL-4), among the GitLab
/// repositories Leon knows, or an error for the agent.
fn from_reference(url: &str, known: &[&str]) -> Result<GhRef, String> {
    GhRef::from_reference(url, known).ok_or_else(|| {
        format!(
            "{url} is not the link of a GitHub issue or pull request, like \
             https://github.com/owner/name/issues/12 or …/pull/12, nor a GitLab issue or \
             merge request, like its link or group/repo#12 and group/repo!12."
        )
    })
}
