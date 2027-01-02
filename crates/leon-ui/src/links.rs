//! What a click on a link in a text opens.

use std::path::Path;

use crate::markdown::Core;

/// A link: a GitHub issue or pull request opens Leon's view of it (GH-2,
/// GH-3); a file on this machine, written as its path, its app (a page an
/// agent made: the browser). Windows only passes web links to the browser.
pub(crate) fn open_link(url: &str, cx: &mut gpui::App) {
    if let Some(path) = local_path(url) {
        #[cfg(windows)]
        let path = path.as_path();
        cx.open_with_system(path);
        return;
    }
    match (leon_domain::GhRef::from_url(url), cx.try_global::<Core>()) {
        (Some(item), Some(core)) => core.0.send(leon_core::Intent::ShowDetail(Some(item))),
        #[cfg(windows)]
        _ if !is_web(url) => {}
        _ => cx.open_url(url),
    }
}

/// The file a link names by its absolute path, which the system cannot
/// open as a web address.
#[cfg(not(windows))]
fn local_path(url: &str) -> Option<&Path> {
    url.starts_with('/').then(|| Path::new(url))
}

#[cfg(windows)]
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

#[cfg(windows)]
/// The document a link names by its absolute path on this machine, or by a
/// `file:` URL without a host; never a network path (`//host`, `\\host`).
fn local_path(url: &str) -> Option<std::path::PathBuf> {
    const DOCUMENTS: [&str; 8] = ["html", "htm", "pdf", "svg", "png", "jpg", "md", "txt"];
    let path = match url.strip_prefix("file://") {
        // A file URL's path has a `/` before its drive: `file:///C:/x`.
        Some(rest) => percent_encoding::percent_decode_str(rest.strip_prefix('/')?)
            .decode_utf8()
            .ok()?,
        None => std::borrow::Cow::Borrowed(url),
    };
    if path.chars().any(char::is_control) || path.chars().take(2).all(|c| c == '/' || c == '\\') {
        return None;
    }
    let path = Path::new(path.as_ref());
    let document = path
        .extension()
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(|ext| DOCUMENTS.iter().any(|d| d.eq_ignore_ascii_case(ext)));
    (path.is_absolute() && document).then(|| path.to_owned())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::local_path;

    #[cfg(windows)]
    #[test]
    fn windows_links_open_only_local_documents_or_web_pages() {
        for (url, expected) in [
            (r"C:\src\flow.html", Some(r"C:\src\flow.html")),
            ("file:///C:/src/report.PDF", Some("C:/src/report.PDF")),
            ("file:///C:/My%20Report.pdf", Some("C:/My Report.pdf")),
            ("file:///C:/caf%C3%A9.txt", Some("C:/caf\u{e9}.txt")),
            ("C:/literal%20name.txt", Some("C:/literal%20name.txt")),
            ("file:///%5C%5Chost/share/doc.txt", None),
            ("file:///C:/app.cmd%00.txt", None),
            ("file:///C:/bad%FF.txt", None),
            ("C:report.html", None),
            ("file:///C:/src/start.cmd", None),
            (r"\\host\share\flow.html", None),
            ("file://host/share/flow.html", None),
        ] {
            assert_eq!(local_path(url).as_deref(), expected.map(Path::new), "{url}");
            assert!(!super::is_web(url));
        }
        assert!(super::is_web("https://example.com"));
    }

    #[cfg(not(windows))]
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
