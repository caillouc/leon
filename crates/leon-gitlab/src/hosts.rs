//! The logins `glab` has, read from `glab auth status` and kept a few
//! minutes: never a failed or empty read, so a login made meanwhile is seen
//! at the next call (HOST-1); forgotten once Leon logs `glab` in (I51).

use std::time::{Duration, Instant};

use leon_domain::Account;

use crate::run::GlabError;

/// How long a read is kept.
const KEPT: Duration = Duration::from_mins(5);

/// The last good read and when it was made.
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
        if let Some((at, accounts)) = &self.read
            && now.duration_since(*at) < KEPT
        {
            return accounts.clone();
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
        self.read = accounts
            .as_ref()
            .ok()
            .filter(|a| !a.is_empty())
            .map(|a| (now, a.clone()));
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
    fn a_failed_or_empty_read_is_never_kept_and_a_good_one_a_few_minutes() {
        let start = Instant::now();
        let reads = Cell::new(0);
        let read = |result: Result<Vec<Account>, GlabError>| {
            reads.set(reads.get() + 1);
            move || result
        };
        let mut cache = HostCache::default();
        assert_eq!(cache.get(start, read(Err(GlabError::Missing))), []);
        assert_eq!(cache.get(start, read(Ok(vec![]))), []);
        assert_eq!(cache.get(start, read(Ok(host()))), host());
        // Kept: not read again.
        let later = start + Duration::from_secs(60);
        assert_eq!(cache.get(later, || panic!("read again")), host());
        assert_eq!(reads.get(), 3);
        // Stale: read again; Doctor reads again at once.
        let stale = start + Duration::from_mins(6);
        assert_eq!(cache.get(stale, read(Ok(vec![]))), []);
        assert_eq!(cache.refresh(stale, read(Ok(host()))), Ok(host()));
        assert_eq!(
            cache.refresh(stale, read(Err(GlabError::Missing))),
            Err(GlabError::Missing)
        );
        assert_eq!(cache.get(stale, read(Ok(host()))), host());
        // Logged in from Leon: read again at the next call.
        cache.clear();
        assert_eq!(cache.get(stale, read(Ok(vec![]))), []);
        assert_eq!(reads.get(), 8);
    }
}
