//! A new Project workspace's first steps (PW-4), on its page until every
//! member has a profile: the folder, the members, the baseline.

use std::path::Path;

use gpui::{AnyElement, FontWeight, IntoElement, div, prelude::*};

use crate::icons::{Icon, icon};
use crate::theme::{self, rem};
use crate::workspace_page::{MemberRow, card, row};

/// One of the first steps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Step {
    pub title: &'static str,
    pub detail: String,
    pub done: bool,
}

/// The first steps of the Project workspace in `folder` listing `members`;
/// `None` once every member has a profile.
pub(crate) fn steps(folder: &Path, members: &[MemberRow]) -> Option<[Step; 3]> {
    let total = members.len();
    let written = members.iter().filter(|m| !m.summary.is_empty()).count();
    (total == 0 || written < total).then(|| {
        [
            Step {
                title: "The folder",
                detail: folder.display().to_string(),
                done: true,
            },
            Step {
                title: "The members",
                detail: match total {
                    0 => "Add your projects, or folders inside them".to_owned(),
                    1 => "1 member".to_owned(),
                    n => format!("{n} members"),
                },
                done: total > 0,
            },
            Step {
                title: "The baseline",
                detail: format!(
                    "Import what exists, discover the projects, or write each member's \
                     profile by hand in projects/<name>.md: {written} of {total} written"
                ),
                done: false,
            },
        ]
    })
}

/// The first steps: each done (green check) or to do (muted square), its
/// title and where it stands; the baseline's with `baseline`, its actions.
pub(crate) fn steps_card(steps: &[Step; 3], baseline: AnyElement) -> AnyElement {
    let mut baseline = Some(baseline);
    let rows = steps
        .iter()
        .enumerate()
        .map(|(i, step)| {
            let (glyph, color) = if step.done {
                (Icon::Passed, theme::ok())
            } else {
                (Icon::Pending, theme::fg_muted())
            };
            row()
                .flex()
                .items_start()
                .gap_3()
                .child(div().flex_none().pt(rem(2.)).child(icon(glyph, color, 16.)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(rem(3.))
                        .child(
                            div()
                                .text_size(rem(13.5))
                                .font_weight(FontWeight::MEDIUM)
                                .child(format!("{}. {}", i + 1, step.title)),
                        )
                        .child(
                            div()
                                .text_size(rem(12.5))
                                .text_color(theme::fg_muted())
                                // The folder is a path.
                                .when(i == 0, |d| d.font_family(theme::MONO))
                                .child(step.detail.clone()),
                        )
                        .children(if i == 2 { baseline.take() } else { None }),
                )
                .into_any_element()
        })
        .collect();
    card("First steps", None, rows)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use leon_domain::ProjectId;

    use crate::test_data::league;
    use crate::workspace_page::page;

    /// A case: the members, those with a profile, each step done or not
    /// (`None`: no steps).
    type Case<'a> = (&'a [&'a str], &'a [&'a str], Option<[bool; 3]>);

    /// The three steps of a new Project workspace, then none once every
    /// member has a profile.
    #[test]
    fn the_first_steps_follow_the_members_and_their_profiles() {
        let cases: [Case; 4] = [
            (&[], &[], Some([true, false, false])),
            (&["atlas", "stats"], &[], Some([true, true, false])),
            (&["atlas", "stats"], &["atlas"], Some([true, true, false])),
            (&["atlas", "stats"], &["atlas", "stats"], None),
        ];
        for (members, profiles, done) in cases {
            let page = page(&league(members, profiles), ProjectId(1)).unwrap();
            let shown = page.steps.as_ref().map(|s| s.clone().map(|step| step.done));
            assert_eq!(shown, done, "{members:?} {profiles:?}");
        }
        let page = page(&league(&["atlas", "stats"], &["atlas"]), ProjectId(1)).unwrap();
        let steps = page.steps.unwrap();
        assert_eq!(
            steps[0].detail,
            PathBuf::from("/docs/league").display().to_string()
        );
        assert!(
            steps[2].detail.ends_with("1 of 2 written"),
            "{}",
            steps[2].detail
        );
    }
}
