//! The user's lists read on each GitLab server `glab` is logged in to
//! (HOST-1, HOST-2): one server failing never hides another's items, and
//! keeps its own last good ones.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use leon_core::ports::PortError;

/// Each server's last good answer to one list.
pub(crate) type Kept<T> = Mutex<HashMap<String, Vec<T>>>;

/// What `read` gives on each of `hosts`, together: a server that answers
/// gives its items, which are `kept`; one that fails gives the items it
/// gave last. The port gives a list or an error, so a failure beside a
/// server that answered is not said; an error, naming each server and why,
/// only when every one failed (the core then keeps GitLab's last items and
/// says it).
pub(crate) fn on_each<T: Clone>(
    context: &'static str,
    hosts: &[String],
    kept: &Kept<T>,
    mut read: impl FnMut(&str) -> Result<Vec<T>, String>,
) -> Result<Vec<T>, PortError> {
    let answers: Vec<_> = hosts.iter().map(|host| (host, read(host))).collect();
    if answers.iter().all(|(_, a)| a.is_err()) {
        let errors: Vec<String> = answers
            .iter()
            .filter_map(|(host, a)| a.as_ref().err().map(|e| format!("{host}: {e}")))
            .collect();
        return Err(PortError::new(context, errors.join("; ")));
    }
    let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
    let mut items = Vec::new();
    for (host, answer) in answers {
        match answer {
            Ok(found) => {
                items.extend(found.iter().cloned());
                kept.insert(host.clone(), found);
            }
            Err(_) => items.extend(kept.get(host).into_iter().flatten().cloned()),
        }
    }
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::{Kept, on_each};

    /// Two servers: one failing keeps its last items beside the other's
    /// fresh ones; an error only when both fail, naming each.
    #[test]
    fn one_server_failing_keeps_its_last_items_and_the_other_s_fresh_ones() {
        let hosts = ["gitlab.com".to_owned(), "gitlab.example.com".to_owned()];
        let kept = Kept::default();
        let read = |failing: &'static [&'static str], round: u8| {
            move |host: &str| {
                if failing.contains(&host) {
                    Err("HTTP 502".to_owned())
                } else {
                    Ok(vec![format!("{host}/{round}")])
                }
            }
        };
        assert_eq!(
            on_each("listing", &hosts, &kept, read(&[], 1)).unwrap(),
            ["gitlab.com/1", "gitlab.example.com/1"]
        );
        assert_eq!(
            on_each("listing", &hosts, &kept, read(&["gitlab.example.com"], 2)).unwrap(),
            ["gitlab.com/2", "gitlab.example.com/1"]
        );
        let both = on_each(
            "listing",
            &hosts,
            &kept,
            read(&["gitlab.com", "gitlab.example.com"], 3),
        );
        assert_eq!(
            both.unwrap_err().to_string(),
            "listing: gitlab.com: HTTP 502; gitlab.example.com: HTTP 502"
        );
    }
}
