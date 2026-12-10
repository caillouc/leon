//! The Repositories page's "Clone and add N" on GPUI's test platform, not
//! painted (HOST-2, HOST-3).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use gpui::{TestAppContext, point, px};
use leon_core::{Checkout, Intent, Snapshot};
use leon_domain::{Binding, ProjectId, Repository};

use crate::row_menu::MenuFor;
use crate::workspace_tests::workspace;

fn repo(repo: &str) -> Repository {
    Repository {
        repo: repo.into(),
        description: String::new(),
    }
}

/// acme/api picked in a member's checkout is added from it, with no clone;
/// acme/web picked is cloned into the folder chosen in the menu at the
/// click, the folder last cloned into offered first.
#[gpui::test]
fn clone_and_add_adds_from_a_checkout_and_clones_the_rest(cx: &mut TestAppContext) {
    let bound = PathBuf::from("/src/api/services/results");
    let snapshot = Snapshot {
        repositories: Some(Arc::new(vec![repo("acme/api"), repo("acme/web")])),
        bindings: Arc::new(vec![Binding {
            workspace: ProjectId(1),
            member: "results".into(),
            folder: bound.clone(),
        }]),
        checkouts: Arc::new(HashMap::from([(
            bound,
            Checkout {
                root: "/src/api".into(),
                address: "github.com/acme/api".into(),
            },
        )])),
        clone_parent: Some("/src".into()),
        ..Snapshot::default()
    };
    let (view, mut core, cx) = workspace(cx, snapshot);
    let at = point(px(10.), px(20.));
    view.update(cx, |w, cx| {
        w.toggle_pick("acme/api");
        w.toggle_pick("acme/web");
        w.add_picked(at, cx);
    });
    let sent: Vec<Intent> =
        std::iter::from_fn(|| core.intents.try_recv().ok().map(|(_, intent)| intent)).collect();
    assert_eq!(sent, [Intent::AddProject("/src/api".into())]);
    view.read_with(cx, |w, _| {
        assert_eq!(w.repos.to_clone, ["acme/web"]);
        assert_eq!(w.row_menu, Some((MenuFor::CloneInto, at)));
        assert!(!w.repos.picked.contains("acme/api"));
    });
}
