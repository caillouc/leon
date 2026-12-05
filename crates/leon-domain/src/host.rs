//! Where a repository lives, from its `origin`'s address (HOST-4).

/// A repository's address from its `origin` URL, the same whatever the
/// protocol: `host/path`, the host in lower case, without scheme, user,
/// port, `.git` or trailing slash (`git@gitlab.com:acme/api.git` and
/// `https://gitlab.com/acme/api` both give `gitlab.com/acme/api`). `None`
/// for a folder of this machine (a path, `file://`, a Windows drive) or an
/// address with fewer than two path segments.
pub fn repo_address(url: &str) -> Option<String> {
    let url = url.trim();
    let (authority, path) = match url.split_once("://") {
        Some((scheme, _)) if scheme.eq_ignore_ascii_case("file") => return None,
        Some((_, rest)) => {
            let (authority, path) = rest.split_once('/')?;
            let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
            (host.split_once(':').map_or(host, |(h, _)| h), path)
        }
        // `user@host:path`, as scp writes it; a path or a drive is no host.
        None => {
            let (authority, path) = url.split_once(':')?;
            if authority.contains(['/', '\\']) || authority.len() == 1 {
                return None;
            }
            (
                authority.rsplit_once('@').map_or(authority, |(_, h)| h),
                path,
            )
        }
    };
    let path = path.trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    (!authority.is_empty() && segments.len() >= 2)
        .then(|| format!("{}/{}", authority.to_ascii_lowercase(), segments.join("/")))
}

#[cfg(test)]
mod tests {
    use super::repo_address;

    #[test]
    fn one_repository_has_one_address_whatever_the_protocol() {
        let cases = [
            ("https://gitlab.com/acme/api", Some("gitlab.com/acme/api")),
            (
                "https://gitlab.com/acme/api.git/",
                Some("gitlab.com/acme/api"),
            ),
            ("git@gitlab.com:acme/api.git", Some("gitlab.com/acme/api")),
            (
                "ssh://git@GitLab.com:2222/acme/api.git",
                Some("gitlab.com/acme/api"),
            ),
            ("https://user@github.com/o/n", Some("github.com/o/n")),
            (
                "git@gitlab.example.org:group/sub/svc.git",
                Some("gitlab.example.org/group/sub/svc"),
            ),
            // Folders of this machine: never an address.
            ("/srv/git/api.git", None),
            ("file:///srv/git/api.git", None),
            ("C:\\repos\\api", None),
            ("C:/repos/api", None),
            ("../api", None),
            // Too short to name a repository.
            ("https://gitlab.com/api", None),
            ("", None),
        ];
        for (url, expected) in cases {
            assert_eq!(repo_address(url).as_deref(), expected, "{url}");
        }
    }
}
