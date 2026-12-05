//! A diff's files marked reviewed (GIT-8): a box on each file's header in
//! the drawer; reviewed, a file folds and goes below those not reviewed,
//! above the auto-folded ones, until a new edit changes its diff.

use std::path::PathBuf;

use gpui::{AnyElement, ElementId, WeakEntity, div, prelude::*};
use leon_domain::{DiffTab, FileDiff, FlowId, Reviewed, is_reviewed};

use crate::diff_view::DiffSource;
use crate::icons::{Icon, icon};
use crate::theme;
use crate::workspace::Workspace;

/// Where a diff's files are marked: its folder and tab.
pub(crate) type Place = (PathBuf, DiffTab);

impl Workspace {
    /// Where the files of flow `id`'s diff `source` are marked; `None` for a
    /// pull request's, read-only, or without a folder yet.
    pub(crate) fn review_place(&self, id: FlowId, source: DiffSource) -> Option<Place> {
        let tab = match source {
            DiffSource::Changes => DiffTab::Changes,
            DiffSource::Branch => DiffTab::Branch,
            DiffSource::PullRequest => return None,
        };
        Some((self.folder(id)?, tab))
    }

    /// Whether `file` is marked reviewed at `place`, its diff unchanged
    /// since.
    pub(crate) fn is_reviewed(&self, place: Option<&Place>, file: &FileDiff) -> bool {
        place.is_some_and(|(folder, tab)| is_reviewed(&self.snapshot.reviewed, folder, *tab, file))
    }
}

/// The "Reviewed" box of `file`'s header: ticked, the file is marked and
/// folds; unticked, the mark goes and it opens.
pub(crate) fn reviewed_box(
    (id, source, place): (FlowId, DiffSource, &Place),
    file: &FileDiff,
    reviewed: bool,
    f: usize,
    view: &WeakEntity<Workspace>,
) -> AnyElement {
    let (glyph, color) = if reviewed {
        (Icon::Passed, theme::ok())
    } else {
        (Icon::Pending, theme::fg_muted())
    };
    let mark = Reviewed::of(&place.0, place.1, file);
    let view = view.clone();
    div()
        .id(ElementId::NamedInteger("diff-reviewed".into(), f as u64))
        .flex_none()
        .flex()
        .items_center()
        .gap_1()
        .text_color(theme::fg_muted())
        .cursor_pointer()
        .hover(|s| s.text_color(theme::fg()))
        .child(icon(glyph, color, 14.))
        .child("Reviewed")
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            let (mark, path) = (mark.clone(), mark.path.clone());
            view.update(cx, |this, cx| {
                // Its fold follows the mark: folded once reviewed, open again.
                this.right.open.remove(&(id, source, path));
                this.core
                    .send(leon_core::Intent::SetReviewed(mark, !reviewed));
                cx.notify();
            })
            .ok();
        })
        .into_any_element()
}

#[cfg(all(test, feature = "preview"))]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use gpui::TestAppContext;
    use leon_domain::{DiffLine, DiffTab, FileDiff, FileStatus, Hunk, LineKind, Reviewed};

    use super::Place;
    use crate::diff_view::DiffSource;
    use crate::workspace::{Screen, Tab};
    use crate::workspace_tests;

    fn file(text: &str) -> FileDiff {
        FileDiff {
            path: "src/lib.rs".into(),
            status: FileStatus::Modified,
            added: 1,
            removed: 0,
            binary: false,
            hunks: vec![Hunk {
                header: "@@ -1 +1 @@".into(),
                lines: vec![DiffLine {
                    kind: LineKind::Added,
                    old: None,
                    new: Some(1),
                    text: text.into(),
                }],
            }],
        }
    }

    #[gpui::test]
    fn review_places_follow_the_selected_folder_and_tab(cx: &mut TestAppContext) {
        let (view, _core, cx) = workspace_tests::workspace(cx, workspace_tests::one_flow());
        cx.update(|_, cx| {
            view.update(cx, |w, _| {
                w.screen = Screen::Flow(leon_domain::FlowId(1));
                w.tabs.insert(
                    leon_domain::FlowId(1),
                    Tab::Conversation(leon_domain::ConversationId(3)),
                );
                assert_eq!(
                    w.review_place(leon_domain::FlowId(1), DiffSource::Changes),
                    Some(("project".into(), DiffTab::Changes))
                );
                assert_eq!(
                    w.review_place(leon_domain::FlowId(1), DiffSource::Branch),
                    Some(("project".into(), DiffTab::Branch))
                );
                assert_eq!(
                    w.review_place(leon_domain::FlowId(1), DiffSource::PullRequest),
                    None
                );
            });
        });
    }

    #[gpui::test]
    fn a_review_mark_matches_the_same_diff_only(cx: &mut TestAppContext) {
        let folder = Path::new("project");
        let marked = file("same");
        let mut snapshot = workspace_tests::one_flow();
        snapshot.reviewed = Arc::new(vec![Reviewed::of(folder, DiffTab::Changes, &marked)]);
        let (view, _core, cx) = workspace_tests::workspace(cx, snapshot);
        cx.update(|_, cx| {
            view.update(cx, |w, _| {
                let place: Place = (folder.to_owned(), DiffTab::Changes);
                assert!(w.is_reviewed(Some(&place), &marked));
                assert!(!w.is_reviewed(Some(&place), &file("edited")));
                assert!(!w.is_reviewed(None, &marked));
            });
        });
    }
}
