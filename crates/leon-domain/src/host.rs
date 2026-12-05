//! Where a repository lives (HOST-1): GitHub or GitLab, read from its
//! `origin`, and what differs between the two on screen and in actions
//! (I49). One concept in code, each host's own words.
//!
//! A repository is written `owner/name` on GitHub, as before, and
//! `<host>/<group>/…/<name>` on GitLab: the host's name first, so a
//! self-managed GitLab is told from gitlab.com and every saved link of a
//! GitHub repository keeps its meaning.

use crate::{DoctorCheck, Health};

/// A service repositories live on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Host {
    /// github.com, through the GitHub CLI.
    GitHub,
    /// gitlab.com or a company's own GitLab, through the GitLab CLI.
    GitLab,
}

impl Host {
    /// Both hosts, GitHub first.
    pub const ALL: [Self; 2] = [Self::GitHub, Self::GitLab];

    /// The host of a repository as Leon writes it: GitLab's carry their
    /// host's name before their path, so at least two `/`.
    pub fn of(repo: &str) -> Self {
        if repo.matches('/').count() >= 2 {
            Self::GitLab
        } else {
            Self::GitHub
        }
    }

    /// Its name on screen.
    pub fn name(self) -> &'static str {
        match self {
            Self::GitHub => "GitHub",
            Self::GitLab => "GitLab",
        }
    }

    /// Its word for a change proposed for a branch (I49).
    pub fn request(self) -> &'static str {
        match self {
            Self::GitHub => "pull request",
            Self::GitLab => "merge request",
        }
    }

    /// Its sign before a request's number: `#12`, `!12`.
    pub fn request_sign(self) -> char {
        match self {
            Self::GitHub => '#',
            Self::GitLab => '!',
        }
    }

    /// A Copilot review can be asked for its requests (GH-5).
    pub fn has_copilot_review(self) -> bool {
        self == Self::GitHub
    }

    /// Its requests can be approved from Leon (GL-2).
    pub fn has_approve(self) -> bool {
        self == Self::GitLab
    }

    /// Its CLI's section in Doctor, and the program run.
    fn cli(self) -> (&'static str, &'static str) {
        match self {
            Self::GitHub => ("the GitHub CLI", "gh"),
            Self::GitLab => ("the GitLab CLI", "glab"),
        }
    }

    /// Doctor's check for its CLI not installed (DOCTOR-1): a problem while
    /// one of the user's projects is on this host (`needed`), else only
    /// optional; `fix` says how to install it.
    pub fn not_installed(self, needed: bool, fix: &str) -> DoctorCheck {
        let (cli, _) = self.cli();
        if needed {
            DoctorCheck::new(
                Health::Problem,
                "Not installed",
                format!(
                    "a project's origin is on {}: Leon reads it with {cli}",
                    self.name()
                ),
            )
        } else {
            DoctorCheck::new(
                Health::Info,
                "Not installed",
                format!("optional: needed only for projects on {}", self.name()),
            )
        }
        .fix(fix)
    }

    /// Doctor's check for its CLI logged in to nothing (DOCTOR-1): a
    /// problem while a project is on this host, else only said.
    pub fn logged_out(self, needed: bool) -> DoctorCheck {
        let (_, program) = self.cli();
        let health = if needed {
            Health::Problem
        } else {
            Health::Info
        };
        DoctorCheck::new(health, "Logged in", "no")
            .fix(format!("Run `{program} auth login` in a terminal"))
    }
}

/// A repository the user is a member of on a host (HOST-2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repository {
    /// As Leon writes it: `owner/name` on GitHub, `<host>/<path>` on GitLab.
    pub repo: String,
    /// What it holds, as its host says; empty without.
    pub description: String,
}

impl Repository {
    /// Its host.
    pub fn host(&self) -> Host {
        Host::of(&self.repo)
    }
}

/// A repository as its host shows it: `owner/name`, `group/sub/name`,
/// without a GitLab's host.
pub fn repo_path(repo: &str) -> &str {
    match Host::of(repo) {
        Host::GitHub => repo,
        Host::GitLab => repo.split_once('/').map_or(repo, |(_, path)| path),
    }
}

/// A repository's address (`host/path`, as [`repo_address`] gives an
/// `origin`'s) from Leon's way of writing it: GitHub's get their host.
pub fn address_of(repo: &str) -> String {
    match Host::of(repo) {
        Host::GitHub => format!("github.com/{repo}"),
        Host::GitLab => repo.to_owned(),
    }
}

/// A repository as Leon writes it from its address (`host/path`): the
/// inverse of [`address_of`]. Any host but github.com is taken as a
/// GitLab's: its clone runs with `glab`, which says when it is none.
pub fn repo_of_address(address: &str) -> String {
    address
        .strip_prefix("github.com/")
        .filter(|path| path.matches('/').count() == 1)
        .map_or_else(|| address.to_owned(), str::to_owned)
}

/// The folder a repository is cloned into, in `parent`: its name (HOST-3).
pub fn clone_folder(parent: &std::path::Path, repo: &str) -> std::path::PathBuf {
    parent.join(crate::repo_name(repo))
}

/// A host name that is a GitLab's by its name alone: gitlab.com, or a
/// company's `gitlab.…`. Others are GitLab when its CLI is logged in to
/// them.
pub fn named_gitlab(host: &str) -> bool {
    host == "gitlab.com" || host.starts_with("gitlab.")
}

/// The repository a git remote's URL points to, as Leon writes it, when it
/// is on a host Leon knows: `owner/name` on github.com, `<host>/<path>` on a
/// host `gitlab` says is a GitLab. `None` for a local path or another host.
pub fn repo_of_remote(url: &str, gitlab: impl Fn(&str) -> bool) -> Option<String> {
    known_repo(&repo_address(url)?, gitlab)
}

/// The same from a remote's [`repo_address`].
pub fn known_repo(address: &str, gitlab: impl Fn(&str) -> bool) -> Option<String> {
    let (host, path) = address.split_once('/')?;
    if host == "github.com" {
        return (path.matches('/').count() == 1).then(|| path.to_owned());
    }
    gitlab(host).then(|| address.to_owned())
}

/// A remote's repository as `<host>/<path>`, whatever the way it is
/// reached: the host in lower case, without scheme, user, port, `.git` or
/// trailing `/`, so the https and ssh remotes of one repository are equal
/// (HOST-4). Read from `https://`, `ssh://`, `git://` and `user@host:path`
/// remotes; `None` for a local path, a `file://` URL, or a path of fewer
/// than two parts.
pub fn repo_address(url: &str) -> Option<String> {
    let url = url.trim();
    let (authority, path) = if let Some((scheme, rest)) = url.split_once("://") {
        if !matches!(scheme, "https" | "http" | "ssh" | "git" | "git+ssh") {
            return None;
        }
        rest.split_once('/')?
    } else {
        // `user@host:path`, as git reads it: no `/` before the `:`.
        let (authority, path) = url.split_once(':')?;
        if authority.contains('/') {
            return None;
        }
        (authority, path)
    };
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = host.split_once(':').map_or(host, |(h, _)| h);
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    // One letter: a Windows drive (`C:/src/api`), not a host.
    let valid = host.len() > 1 && path.contains('/') && !path.split('/').any(str::is_empty);
    valid.then(|| format!("{}/{path}", host.to_ascii_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::{Host, named_gitlab, repo_address, repo_of_remote, repo_path};
    use crate::Health;

    #[test]
    fn remotes_give_their_repository_on_a_known_host() {
        let known = |host: &str| named_gitlab(host) || host == "git.example.org";
        let cases = [
            // GitHub, as before.
            ("git@github.com:acme/api.git", Some("acme/api")),
            ("https://github.com/acme/api.git", Some("acme/api")),
            ("https://github.com/acme/api", Some("acme/api")),
            ("ssh://git@github.com/acme/api.git\n", Some("acme/api")),
            ("https://github.com/acme", None),
            ("https://github.com/acme/api/extra", None),
            // gitlab.com, https and ssh, with subgroups.
            (
                "https://gitlab.com/acme/api.git",
                Some("gitlab.com/acme/api"),
            ),
            ("git@gitlab.com:acme/api.git", Some("gitlab.com/acme/api")),
            (
                "git@gitlab.com:acme/platform/billing/api.git",
                Some("gitlab.com/acme/platform/billing/api"),
            ),
            (
                "https://oauth2:x@gitlab.com/acme/api",
                Some("gitlab.com/acme/api"),
            ),
            // Self-managed: by its name, or a host the CLI is logged in to,
            // with a port dropped.
            (
                "ssh://git@gitlab.example.com:2222/acme/api.git",
                Some("gitlab.example.com/acme/api"),
            ),
            (
                "https://Git.Example.org/team/api/",
                Some("git.example.org/team/api"),
            ),
            ("git@gitlab.com:acme", None),
            // Neither host, or no host at all.
            ("https://bitbucket.org/acme/api.git", None),
            ("git@codeberg.org:acme/api.git", None),
            ("/srv/git/api.git", None),
            ("../api", None),
            ("file:///srv/git/acme/api.git", None),
            ("C:/src/acme/api", None),
            ("", None),
        ];
        for (url, expected) in cases {
            assert_eq!(repo_of_remote(url, known).as_deref(), expected, "{url}");
        }
    }

    /// HOST-4: one repository's remotes, however reached, are one address.
    #[test]
    fn every_remote_of_one_repository_has_one_address() {
        let one = [
            "https://bitbucket.org/acme/api.git",
            "git@bitbucket.org:acme/api.git",
            "ssh://git@Bitbucket.org:22/acme/api",
            "https://user:x@bitbucket.org/acme/api/",
        ];
        for url in one {
            assert_eq!(
                repo_address(url).as_deref(),
                Some("bitbucket.org/acme/api"),
                "{url}"
            );
        }
        for url in [
            "/srv/api.git",
            "file:///srv/acme/api",
            "C:/src/acme/api",
            "git@host:api",
        ] {
            assert_eq!(repo_address(url), None, "{url}");
        }
    }

    #[test]
    fn a_repository_says_its_host_and_words() {
        let cases = [
            ("acme/api", Host::GitHub, "pull request", '#'),
            ("gitlab.com/acme/api", Host::GitLab, "merge request", '!'),
            (
                "gitlab.com/acme/platform/api",
                Host::GitLab,
                "merge request",
                '!',
            ),
        ];
        for (repo, host, word, sign) in cases {
            let got = Host::of(repo);
            assert_eq!((got, got.request(), got.request_sign()), (host, word, sign));
        }
    }

    #[test]
    fn a_repository_shows_as_its_host_does() {
        assert_eq!(repo_path("acme/api"), "acme/api");
        for origin in ["git@github.com:acme/api.git", "https://gitlab.com/acme/api"] {
            let repo = repo_of_remote(origin, named_gitlab).unwrap();
            assert_eq!(Some(super::address_of(&repo)), repo_address(origin));
            assert_eq!(super::repo_of_address(&super::address_of(&repo)), repo);
        }
        assert_eq!(
            repo_path("gitlab.com/acme/platform/api"),
            "acme/platform/api"
        );
        assert_eq!(
            super::clone_folder(std::path::Path::new("/src"), "gitlab.com/acme/platform/api"),
            std::path::Path::new("/src/api")
        );
    }

    #[test]
    fn each_host_offers_its_own_actions() {
        assert!(Host::GitHub.has_copilot_review() && !Host::GitHub.has_approve());
        assert!(Host::GitLab.has_approve() && !Host::GitLab.has_copilot_review());
    }

    #[test]
    fn a_host_cli_is_a_problem_only_while_a_project_is_on_its_host() {
        for host in Host::ALL {
            let used = host.not_installed(true, "install it");
            let unused = host.not_installed(false, "install it");
            assert_eq!(
                (used.health, unused.health),
                (Health::Problem, Health::Info)
            );
            assert_eq!(unused.name, "Not installed");
            assert!(unused.detail.starts_with("optional"));
            assert_eq!(host.logged_out(true).health, Health::Problem);
            assert_eq!(host.logged_out(false).health, Health::Info);
        }
        assert_eq!(
            Host::GitLab.logged_out(true).fix.as_deref(),
            Some("Run `glab auth login` in a terminal")
        );
    }

    /// The Project workspace track's cases for `repo_address` (HOST-4).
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
            ("/srv/git/api.git", None),
            ("file:///srv/git/api.git", None),
            ("C:\\repos\\api", None),
            ("C:/repos/api", None),
            ("../api", None),
            ("https://gitlab.com/api", None),
            ("", None),
        ];
        for (url, expected) in cases {
            assert_eq!(repo_address(url).as_deref(), expected, "{url}");
        }
    }
}
