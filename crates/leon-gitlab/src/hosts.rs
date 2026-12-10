//! The logins `glab` has, read from `glab auth status` and kept a few
//! minutes; a failed or empty read only half a minute, so a login made
//! meanwhile is seen soon (HOST-1) and a folder's refresh does not start
//! `glab` each time; forgotten once Leon logs `glab` in (I51).

use std::time::{Duration, Instant};

use leon_domain::Account;

use crate::run::GlabError;

/// How long a read with logins is kept.
const KEPT: Duration = Duration::from_mins(5);

/// How long a failed or empty read is kept.
const KEPT_NONE: Duration = Duration::from_secs(30);

/// The last read, none when it failed, and when it was made.
#[derive(Debug, Default)]
pub(crate) struct HostCache {
    read: Option<(Instant, Vec<Account>)>,
}

impl HostCache {
    /// The logins at `now`: the kept read while fresh, else `read`'s.
    pub(crate) fn get(
        &mut self,
        now: Instant,
        read: impl FnOnce() -> Result<Vec<Account>, GlabError>,
    ) -> Vec<Account> {
        if let Some((at, accounts)) = &self.read {
            let kept = if accounts.is_empty() { KEPT_NONE } else { KEPT };
            if now.duration_since(*at) < kept {
                return accounts.clone();
            }
        }
        self.refresh(now, read).unwrap_or_default()
    }

    /// The logins at `now`, read again whatever is kept (Doctor, the
    /// Repositories page), or why they could not be.
    pub(crate) fn refresh(
        &mut self,
        now: Instant,
        read: impl FnOnce() -> Result<Vec<Account>, GlabError>,
    ) -> Result<Vec<Account>, GlabError> {
        let accounts = read();
        self.read = Some((now, accounts.clone().unwrap_or_default()));
        accounts
    }

    /// Forgets what is kept: `glab` was just logged in.
    pub(crate) fn clear(&mut self) {
        self.read = None;
    }

    /// Keeps `accounts`, read at `now` (tests).
    #[cfg(test)]
    pub(crate) fn with(now: Instant, accounts: Vec<Account>) -> Self {
        Self {
            read: Some((now, accounts)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::time::{Duration, Instant};

    use leon_domain::Account;

    use super::HostCache;
    use crate::run::GlabError;

    fn host() -> Vec<Account> {
        vec![Account {
            server: "gitlab.example.com".into(),
            user: "dev-a".into(),
            source: None,
            refused: None,
            active: true,
        }]
    }

    #[test]
    fn a_failed_or_empty_read_is_kept_half_a_minute_and_a_good_one_a_few() {
        let start = Instant::now();
        let secs = Duration::from_secs;
        let reads = Cell::new(0);
        let read = |result: Result<Vec<Account>, GlabError>| {
            reads.set(reads.get() + 1);
            move || result
        };
        let again = || -> Result<Vec<Account>, GlabError> { panic!("read again") };
        let mut cache = HostCache::default();
        // Failed, then empty: each kept a short time, not read at each call.
        assert_eq!(cache.get(start, read(Err(GlabError::Missing))), []);
        assert_eq!(cache.get(start + secs(10), again), []);
        let soon = start + secs(31);
        assert_eq!(cache.get(soon, read(Ok(vec![]))), []);
        assert_eq!(cache.get(soon + secs(10), again), []);
        let later = soon + secs(31);
        assert_eq!(cache.get(later, read(Ok(host()))), host());
        // Kept: not read again.
        assert_eq!(cache.get(later + secs(60), again), host());
        assert_eq!(reads.get(), 3);
        // Stale: read again; Doctor reads again at once.
        let stale = later + Duration::from_mins(6);
        assert_eq!(cache.get(stale, read(Ok(vec![]))), []);
        assert_eq!(cache.refresh(stale, read(Ok(host()))), Ok(host()));
        assert_eq!(
            cache.refresh(stale, read(Err(GlabError::Missing))),
            Err(GlabError::Missing)
        );
        assert_eq!(cache.get(stale, again), []);
        // Logged in from Leon: read again at the next call.
        cache.clear();
        assert_eq!(cache.get(stale, read(Ok(host()))), host());
        assert_eq!(reads.get(), 7);
    }
}
