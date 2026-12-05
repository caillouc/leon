//! What a click on a link in a text opens.

use std::path::Path;

use crate::markdown::Core;

/// A link: a GitHub issue or pull request opens Leon's view of it (GH-2,
/// GH-3); a file on this machine, written as its path, its app (a page an
/// agent made: the browser); anything else the browser.
pub(crate) fn open_link(url: &str, cx: &mut gpui::App) {
    if let Some(path) = local_path(url) {
        cx.open_with_system(path);
        return;
    }
    let Some(core) = cx.try_global::<Core>() else {
        cx.open_url(url);
        return;
    };
    match shown_in_leon(url, &core.0.snapshot().gitlab_hosts) {
        Some(item) => core.0.send(leon_core::Intent::ShowDetail(Some(item))),
        None => cx.open_url(url),
    }
}

/// The item a link opens in Leon: a GitHub one, or a GitLab one on a host
/// `glab` is logged in to (`gitlab_hosts`); any other in the browser
/// (HOST-1).
fn shown_in_leon(url: &str, gitlab_hosts: &[String]) -> Option<leon_domain::GhRef> {
    let item = leon_domain::GhRef::from_url(url)?;
    let host = item.repo.split('/').next().unwrap_or_default();
    let readable = item.host() == leon_domain::Host::GitHub
        || gitlab_hosts.iter().any(|h| h.eq_ignore_ascii_case(host));
    readable.then_some(item)
}

/// The file a link names by its absolute path, which the system cannot
/// open as a web address.
fn local_path(url: &str) -> Option<&Path> {
    url.starts_with('/').then(|| Path::new(url))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::local_path;

    /// A GitLab link on a host `glab` is not logged in to opens in the
    /// browser, not in a drawer that cannot read it (HOST-1).
    #[test]
    fn only_a_readable_host_opens_in_leon() {
        let hosts = vec!["gitlab.com".to_owned()];
        let cases = [
            ("https://github.com/acme/api/pull/7", true),
            ("https://gitlab.com/acme/api/-/merge_requests/7", true),
            (
                "https://gitlab.example.com/acme/api/-/merge_requests/7",
                false,
            ),
            ("https://example.com/page", false),
        ];
        for (url, in_leon) in cases {
            assert_eq!(
                super::shown_in_leon(url, &hosts).is_some(),
                in_leon,
                "{url}"
            );
        }
    }

    #[test]
    fn a_link_to_an_absolute_path_is_a_local_file() {
        let cases = [
            (
                "/Users/me/diagrams/flow.html",
                Some("/Users/me/diagrams/flow.html"),
            ),
            ("https://github.com/acme/api/pull/7", None),
            ("file:///Users/me/flow.html", None),
            ("src/main.rs", None),
            ("#usage", None),
        ];
        for (url, expected) in cases {
            assert_eq!(local_path(url), expected.map(Path::new), "{url}");
        }
    }
}
