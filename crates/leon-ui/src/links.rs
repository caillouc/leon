//! What a click on a link in a text opens.
//!
//! Links come from text Leon did not write (agents' answers, issues,
//! comments), and the system's handler runs programs and reaches network
//! folders: only web pages and local documents are opened.

use std::ffi::OsStr;
use std::path::Path;

use crate::markdown::Core;

/// The kinds of local file a link may open: documents, never a program.
const DOCUMENTS: [&str; 8] = ["html", "htm", "pdf", "svg", "png", "jpg", "md", "txt"];

/// A link: a document on this machine, written as its absolute path, opens
/// in its app (a page an agent made: the browser); an issue or a request
/// on a host Leon reads opens Leon's view of it (GH-2, GH-3, HOST-1);
/// another web page the browser; anything else nothing.
pub(crate) fn open_link(url: &str, cx: &mut gpui::App) {
    if let Some(path) = local_document(url) {
        cx.open_with_system(path);
    } else if let Some(core) = cx.try_global::<Core>()
        && let Some(item) = shown_in_leon(url, &core.0.snapshot().gitlab_hosts)
    {
        core.0.send(leon_core::Intent::ShowDetail(Some(item)));
    } else {
        open_web(url, cx);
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

/// Opens `url` in the browser when it is a web page; does nothing otherwise.
pub(crate) fn open_web(url: &str, cx: &mut gpui::App) {
    if is_web(url) {
        cx.open_url(url);
    }
}

/// Whether `url` is an `http` or `https` address, without the spaces or
/// quotes that could split a browser's command line.
fn is_web(url: &str) -> bool {
    ["http://", "https://"].iter().any(|scheme| {
        url.get(..scheme.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(scheme))
    }) && !url
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || c == '"')
}

/// The document a link names by its absolute path on this machine, or by a
/// `file:` URL without a host; never a network path (`//host`, `\\host`).
fn local_document(url: &str) -> Option<&Path> {
    let path = match url.strip_prefix("file://") {
        // A file URL's path has a `/` before its drive: `file:///C:/x`.
        Some(rest) if cfg!(windows) => rest.strip_prefix('/')?,
        Some(rest) => rest,
        None => url,
    };
    if path.chars().take(2).all(|c| c == '/' || c == '\\') {
        return None;
    }
    let path = Path::new(path);
    let document = path
        .extension()
        .and_then(OsStr::to_str)
        .is_some_and(|ext| DOCUMENTS.iter().any(|d| d.eq_ignore_ascii_case(ext)));
    (path.is_absolute() && document).then_some(path)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{is_web, local_document};

    /// A link, the local file it opens, and whether the browser opens it.
    type Case = (&'static str, Option<&'static str>, bool);

    const ANYWHERE: [Case; 12] = [
        ("https://github.com/acme/api/pull/7", None, true),
        ("HTTP://example.com/a?b=c#d", None, true),
        ("https://example.com/\" --gpu-launcher=calc", None, false),
        ("javascript:alert(1)", None, false),
        ("mailto:me@example.com", None, false),
        ("ms-settings:", None, false),
        ("file://203.0.113.9/x/log.html", None, false),
        ("file:////203.0.113.9/x/log.html", None, false),
        ("//203.0.113.9/x/log.html", None, false),
        ("\\\\203.0.113.9\\x\\log.html", None, false),
        ("src/report.html", None, false),
        ("#usage", None, false),
    ];

    #[cfg(not(windows))]
    const HERE: [Case; 6] = [
        (
            "/Users/me/diagrams/flow.html",
            Some("/Users/me/diagrams/flow.html"),
            false,
        ),
        ("/Users/me/REPORT.PDF", Some("/Users/me/REPORT.PDF"), false),
        (
            "file:///Users/me/flow.html",
            Some("/Users/me/flow.html"),
            false,
        ),
        ("/Users/me/repo/tools/run.command", None, false),
        ("file:///Users/me/repo/tools/run.command", None, false),
        ("/Users/me/repo/notes", None, false),
    ];

    #[cfg(windows)]
    const HERE: [Case; 8] = [
        (
            "C:\\Users\\me\\flow.html",
            Some("C:\\Users\\me\\flow.html"),
            false,
        ),
        (
            "C:/Users/me/REPORT.PDF",
            Some("C:/Users/me/REPORT.PDF"),
            false,
        ),
        (
            "file:///C:/Users/me/flow.html",
            Some("C:/Users/me/flow.html"),
            false,
        ),
        ("C:/src/repo/tools/report.cmd", None, false),
        ("file:///C:/src/repo/tools/report.cmd", None, false),
        ("C:/src/repo/tools/link.url", None, false),
        ("C:flow.html", None, false),
        ("/Users/me/flow.html", None, false),
    ];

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
    fn only_web_pages_and_local_documents_are_opened() {
        for (url, file, web) in ANYWHERE.iter().chain(&HERE) {
            assert_eq!(local_document(url), file.map(Path::new), "{url}");
            assert_eq!(is_web(url), *web, "{url}");
        }
    }
}
