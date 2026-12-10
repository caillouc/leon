//! The Project workspace page's and What is known's view-models (PW-15,
//! PW-20), kept between renders until a part of the snapshot they are made
//! of changes, by identity, as the Repositories page's rows are
//! (`repositories_model::Cache`): while conversations stream, a render
//! computes none of them again.

use std::sync::Arc;

use leon_core::Snapshot;
use leon_domain::ProjectId;

use crate::known_page::KnownSection;
use crate::known_view::{Known, known};
use crate::learned_info::{LearnedRow, workspace_learned};
use crate::numbers_view::{Numbers, numbers};
use crate::work_view::{Work, work};
use crate::workspace_page::{Page, page};

/// What a Project workspace's page shows.
#[derive(Debug)]
pub(crate) struct PageModel {
    pub page: Page,
    /// `None` until the core counted what its conversations are given.
    pub known: Option<Known>,
    pub learned: Vec<LearnedRow>,
    pub work: Work,
    pub numbers: Numbers,
}

/// What is known: the Project workspace's name and a card per kind.
pub(crate) type KnownModel = (String, Vec<KnownSection>);

/// Project workspace `id`'s page; `None` when it is none.
pub(crate) fn page_model(s: &Snapshot, id: ProjectId) -> Option<PageModel> {
    Some(PageModel {
        page: page(s, id)?,
        known: known(s, id),
        learned: workspace_learned(s, id),
        work: work(s, id),
        numbers: numbers(s, id),
    })
}

/// Whether `a` and `b` hold the same `parts`, by identity.
macro_rules! same_parts {
    ($a:expr, $b:expr; $($part:ident),+) => {
        $(Arc::ptr_eq(&$a.$part, &$b.$part))&&+
    };
}

/// Whether the page made from `a` stands for `b`.
pub(crate) fn same_page(a: &Snapshot, b: &Snapshot) -> bool {
    same_parts!(a, b; projects, workspaces, bindings, profile_ages, budgets, noted, flows, todos,
        prs, linked_prs, git, branch_checks, touched, numbers)
}

/// Whether What is known made from `a` stands for `b`.
pub(crate) fn same_known(a: &Snapshot, b: &Snapshot) -> bool {
    same_parts!(a, b; projects, workspaces)
}

/// A view-model of one Project workspace, with the snapshot it was made
/// from: made again only for another one, or once a part it reads changed.
pub(crate) struct Kept<V>(Option<(ProjectId, Arc<Snapshot>, Arc<V>)>);

impl<V> Default for Kept<V> {
    fn default() -> Self {
        Self(None)
    }
}

impl<V> Kept<V> {
    /// Project workspace `id`'s, from `s`: kept while `same` says the
    /// snapshot it was made from stands for `s`, else made with `make`.
    pub(crate) fn get(
        &mut self,
        s: &Arc<Snapshot>,
        id: ProjectId,
        same: fn(&Snapshot, &Snapshot) -> bool,
        make: fn(&Snapshot, ProjectId) -> V,
    ) -> Arc<V> {
        if let Some((kept, from, value)) = &self.0
            && *kept == id
            && same(from, s)
        {
            return Arc::clone(value);
        }
        let value = Arc::new(make(s, id));
        self.0 = Some((id, Arc::clone(s), Arc::clone(&value)));
        value
    }

    /// The last one made, when it was Project workspace `id`'s: what was
    /// drawn.
    pub(crate) fn last(&self, id: ProjectId) -> Option<&V> {
        self.0
            .as_ref()
            .filter(|(kept, _, _)| *kept == id)
            .map(|(_, _, value)| value.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Arc;

    use leon_domain::ProjectId;

    use super::{Kept, page_model, same_known, same_page};
    use crate::known_page::known_page;
    use crate::test_data::{conversation, league};

    /// Kept while only what it does not read changes (a conversation
    /// streaming); made again once a part it reads changes, or for
    /// another Project workspace.
    #[test]
    fn the_page_is_made_again_only_when_its_parts_change() {
        let mut s = Arc::new(league(&["atlas"], &["atlas"]));
        let mut kept = Kept::default();
        let first = kept.get(&s, ProjectId(1), same_page, page_model);
        assert!(first.is_some());
        Arc::make_mut(&mut s).conversations = Arc::new(HashMap::from([(
            leon_domain::ConversationId(3),
            conversation(3, None),
        )]));
        assert!(Arc::ptr_eq(
            &first,
            &kept.get(&s, ProjectId(1), same_page, page_model)
        ));
        Arc::make_mut(&mut s).todos = Arc::new(Vec::new());
        let second = kept.get(&s, ProjectId(1), same_page, page_model);
        assert!(!Arc::ptr_eq(&first, &second));
        let other = kept.get(&s, ProjectId(2), same_page, page_model);
        assert!(other.is_none());
        assert!(kept.last(ProjectId(1)).is_none());
    }

    /// What is known is made again once what is known changes, not when
    /// a flow does.
    #[test]
    fn what_is_known_is_made_again_only_when_it_changes() {
        let mut s = Arc::new(league(&["atlas"], &["atlas"]));
        let mut kept = Kept::default();
        let first = kept.get(&s, ProjectId(1), same_known, known_page);
        Arc::make_mut(&mut s).flows = Arc::new(Vec::new());
        let again = kept.get(&s, ProjectId(1), same_known, known_page);
        assert!(Arc::ptr_eq(&first, &again));
        Arc::make_mut(&mut s).workspaces = Arc::new(HashMap::clone(&s.workspaces));
        let changed = kept.get(&s, ProjectId(1), same_known, known_page);
        assert!(!Arc::ptr_eq(&first, &changed));
    }
}
