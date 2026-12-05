//! The hosts `glab` has a login for, read from `glab auth status` and kept
//! a few minutes: never a failed or empty read, so a login made meanwhile
//! is seen at the next call (HOST-1).

use std::time::{Duration, Instant};

use crate::parse::LoggedIn;
use crate::run::GlabError;

/// How long a read is kept.
const KEPT: Duration = Duration::from_mins(5);

/// The last good read and when it was made.
#[derive(Debug, Default)]
pub(crate) struct HostCache {
    read: Option<(Instant, Vec<LoggedIn>)>,
}

impl HostCache {
    /// The hosts at `now`: the kept read while fresh, else `read`'s.
    pub(crate) fn get(
        &mut self,
        now: Instant,
        read: impl FnOnce() -> Result<Vec<LoggedIn>, GlabError>,
    ) -> Vec<LoggedIn> {
        if let Some((at, hosts)) = &self.read
            && now.duration_since(*at) < KEPT
        {
            return hosts.clone();
        }
        self.refresh(now, read)
    }

    /// The hosts at `now`, read again whatever is kept (Doctor).
    pub(crate) fn refresh(
        &mut self,
        now: Instant,
        read: impl FnOnce() -> Result<Vec<LoggedIn>, GlabError>,
    ) -> Vec<LoggedIn> {
        let hosts = read().unwrap_or_default();
        self.read = (!hosts.is_empty()).then(|| (now, hosts.clone()));
        hosts
    }

    /// Keeps `hosts`, read at `now` (tests).
    #[cfg(test)]
    pub(crate) fn with(now: Instant, hosts: Vec<LoggedIn>) -> Self {
        Self {
            read: Some((now, hosts)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::time::{Duration, Instant};

    use super::HostCache;
    use crate::parse::LoggedIn;
    use crate::run::GlabError;

    fn host() -> Vec<LoggedIn> {
        vec![LoggedIn {
            host: "gitlab.example.com".into(),
            ok: true,
        }]
    }

    #[test]
    fn a_failed_or_empty_read_is_never_kept_and_a_good_one_a_few_minutes() {
        let start = Instant::now();
        let reads = Cell::new(0);
        let read = |result: Result<Vec<LoggedIn>, GlabError>| {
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
        assert_eq!(cache.refresh(stale, read(Ok(host()))), host());
        assert_eq!(cache.refresh(stale, read(Err(GlabError::Missing))), []);
        assert_eq!(cache.get(stale, read(Ok(host()))), host());
    }
}
