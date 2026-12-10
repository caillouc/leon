//! What the Repositories page shows (HOST-2 to HOST-4), computed when its
//! inputs change, never per frame: each host's repositories by path,
//! narrowed by the search, each with where it stands. Here: one of Leon's
//! projects has it as `origin`; in a member's folder: a bound member of a
//! Project workspace has it, which can be added as a project without a
//! clone; else it can be picked to be cloned and added.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use leon_core::{Cloning, Snapshot};
use leon_domain::{Host, Repository, address_of, repo_of_address, repo_path};

/// How many rows the page shows; a search narrows the others.
pub(crate) const SHOWN: usize = 200;

/// Where a repository stands, for its row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Stand {
    /// One of Leon's projects has it as `origin`.
    Here,
    /// A member's folder of a Project workspace has it, in the checkout at
    /// `root`: added as a project without a clone.
    InMember {
        /// The checkout's root.
        root: PathBuf,
        /// Picked to be added.
        picked: bool,
    },
    /// Being cloned.
    Cloning,
    /// Its clone failed, with why.
    Failed(String),
    /// Not here: it can be picked to be cloned and added.
    Away {
        /// Picked to be added.
        picked: bool,
    },
}

/// One repository's row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    /// As Leon writes it.
    pub repo: String,
    /// As its host shows it: `owner/name`, `group/sub/name`.
    pub path: String,
    /// What it holds.
    pub description: String,
    pub stand: Stand,
}

/// Each host's rows.
pub(crate) type Groups = Vec<(Host, Vec<Row>)>;

/// Every repository's rows, and those the search finds: picks hidden by
/// the search are cloned and added with the others (HOST-2).
#[derive(Debug, Default)]
pub(crate) struct Rows {
    pub all: Groups,
    pub found: Groups,
}

/// What the rows are made of.
pub(crate) struct Inputs<'a> {
    pub repos: &'a [Repository],
    /// The projects' repositories, as Leon writes them.
    pub projects: &'a [&'a str],
    /// The bound members' repository addresses, with their checkout's root.
    pub members: &'a [(String, PathBuf)],
    pub picked: &'a BTreeSet<String>,
    pub cloning: &'a HashMap<String, Cloning>,
}

/// The rows of each host with some, GitHub first, each host's by path.
pub(crate) fn rows(inputs: &Inputs<'_>) -> Groups {
    let mut groups: Groups = Vec::new();
    for repo in inputs.repos {
        let path = repo_path(&repo.repo);
        let picked = inputs.picked.contains(&repo.repo);
        let project = inputs
            .projects
            .iter()
            .any(|p| p.eq_ignore_ascii_case(&repo.repo));
        let address = address_of(&repo.repo);
        let member = inputs
            .members
            .iter()
            .find(|(a, _)| a.eq_ignore_ascii_case(&address));
        let stand = match (project, member, inputs.cloning.get(&repo.repo)) {
            (true, _, _) => Stand::Here,
            (false, Some((_, root)), _) => Stand::InMember {
                root: root.clone(),
                picked,
            },
            (false, None, Some(Cloning::Running)) => Stand::Cloning,
            // Picked again: tried again.
            (false, None, Some(Cloning::Failed(why))) if !picked => Stand::Failed(why.clone()),
            (false, None, _) => Stand::Away { picked },
        };
        let row = Row {
            repo: repo.repo.clone(),
            path: path.to_owned(),
            description: repo.description.clone(),
            stand,
        };
        match groups.iter_mut().find(|(h, _)| *h == repo.host()) {
            Some((_, rows)) => rows.push(row),
            None => groups.push((repo.host(), vec![row])),
        }
    }
    groups.sort_by_key(|(host, _)| *host);
    for (_, rows) in &mut groups {
        rows.sort_by_cached_key(|r| r.path.to_lowercase());
    }
    groups
}

/// The rows whose path holds `search` (any case).
pub(crate) fn found(groups: &Groups, search: &str) -> Groups {
    let search = search.trim().to_lowercase();
    groups
        .iter()
        .filter_map(|(host, rows)| {
            let rows: Vec<Row> = rows
                .iter()
                .filter(|r| r.path.to_lowercase().contains(&search))
                .cloned()
                .collect();
            (!rows.is_empty()).then_some((*host, rows))
        })
        .collect()
}

/// The picked repositories that need a clone.
pub(crate) fn to_clone(groups: &Groups) -> Vec<String> {
    picked_rows(groups)
        .filter(|r| r.stand == Stand::Away { picked: true })
        .map(|r| r.repo.clone())
        .collect()
}

/// The picked repositories already in a member's folder, and their
/// checkouts.
pub(crate) fn to_add(groups: &Groups) -> (Vec<String>, Vec<PathBuf>) {
    picked_rows(groups)
        .filter_map(|r| match &r.stand {
            Stand::InMember { root, picked: true } => Some((r.repo.clone(), root.clone())),
            _ => None,
        })
        .unzip()
}

fn picked_rows(groups: &Groups) -> impl Iterator<Item = &Row> {
    groups.iter().flat_map(|(_, rows)| rows)
}

/// The first [`SHOWN`] rows of each group in order, and how many are left
/// out.
pub(crate) fn capped(groups: &Groups) -> (Vec<(Host, &[Row])>, usize) {
    let (mut shown, mut left) = (Vec::new(), SHOWN);
    let mut hidden = 0;
    for (host, rows) in groups {
        let n = rows.len().min(left);
        if n > 0 {
            shown.push((*host, &rows[..n]));
        }
        hidden += rows.len() - n;
        left -= n;
    }
    (shown, hidden)
}

/// A member's clone (PW-3): `None` when it is on this machine
/// (`here`) or its repository is not known; else its repository as Leon
/// writes it and where its clone stands, as on the Repositories page.
pub(crate) fn member_clone(
    here: bool,
    address: Option<&str>,
    cloning: &HashMap<String, Cloning>,
) -> Option<(String, Stand)> {
    if here {
        return None;
    }
    let repo = repo_of_address(address?);
    let stand = match cloning.get(&repo) {
        Some(Cloning::Running) => Stand::Cloning,
        Some(Cloning::Failed(why)) => Stand::Failed(why.clone()),
        None => Stand::Away { picked: false },
    };
    Some((repo, stand))
}

/// The repository addresses of the bound members' folders, each with its
/// checkout, as git read them.
pub(crate) fn bound_members(s: &Snapshot) -> Vec<(String, PathBuf)> {
    s.bindings
        .iter()
        .filter_map(|b| s.checkouts.get(&b.folder))
        .map(|c| (c.address.clone(), c.root.clone()))
        .collect()
}

/// The page's rows, kept until what they are made of changes.
#[derive(Default)]
pub(crate) struct Cache {
    key: Option<Key>,
    rows: Arc<Rows>,
}

/// What the rows were made of: the snapshot's parts (by identity), the
/// search and the picks (by their count of changes).
struct Key {
    repos: Option<Arc<Vec<Repository>>>,
    projects: Arc<HashMap<leon_domain::ProjectId, String>>,
    bindings: Arc<Vec<leon_domain::Binding>>,
    checkouts: Arc<HashMap<PathBuf, leon_core::Checkout>>,
    cloning: Arc<HashMap<String, Cloning>>,
    search: String,
    picks: u64,
}

impl Key {
    fn of(s: &Snapshot, search: &str, picks: u64) -> Self {
        Self {
            repos: s.repositories.clone(),
            projects: Arc::clone(&s.project_repos),
            bindings: Arc::clone(&s.bindings),
            checkouts: Arc::clone(&s.checkouts),
            cloning: Arc::clone(&s.cloning),
            search: search.to_owned(),
            picks,
        }
    }

    fn same(&self, other: &Self) -> bool {
        let repos = match (&self.repos, &other.repos) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        repos
            && Arc::ptr_eq(&self.projects, &other.projects)
            && Arc::ptr_eq(&self.bindings, &other.bindings)
            && Arc::ptr_eq(&self.checkouts, &other.checkouts)
            && Arc::ptr_eq(&self.cloning, &other.cloning)
            && self.search == other.search
            && self.picks == other.picks
    }
}

impl Cache {
    /// The rows for `s`, the search and the picks (`picks` counting their
    /// changes); computed again only when one of them changed.
    pub(crate) fn rows(
        &mut self,
        s: &Snapshot,
        search: &str,
        picked: &BTreeSet<String>,
        picks: u64,
    ) -> Arc<Rows> {
        let key = Key::of(s, search, picks);
        if self.key.as_ref().is_some_and(|k| k.same(&key)) {
            return Arc::clone(&self.rows);
        }
        let projects: Vec<&str> = s.project_repos.values().map(String::as_str).collect();
        let members = bound_members(s);
        let none = Vec::new();
        let all = rows(&Inputs {
            repos: s.repositories.as_deref().unwrap_or(&none),
            projects: &projects,
            members: &members,
            picked,
            cloning: &s.cloning,
        });
        let found = found(&all, search);
        self.rows = Arc::new(Rows { all, found });
        self.key = Some(key);
        Arc::clone(&self.rows)
    }
}

#[cfg(test)]
mod tests;
