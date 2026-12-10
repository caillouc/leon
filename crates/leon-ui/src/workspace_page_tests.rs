//! A Project workspace's page on GPUI's test platform, not painted: what
//! its actions send and show (PW-4, PW-8).

use gpui::{Point, TestAppContext, point, px};
use leon_core::{Baseline, Intent, Snapshot};
use leon_domain::{ConversationId, FlowId, ProjectId};

use crate::test_data::league;
use crate::workspace::Screen;
use crate::workspace_tests::{one_flow, workspace};

const LEAGUE: ProjectId = ProjectId(1);

/// "Tidy what is known" and a member's "Discover", far down the page,
/// scroll the baseline's card, first on it, into sight (PW-8).
#[gpui::test]
fn a_baseline_asked_for_scrolls_its_card_into_sight(cx: &mut TestAppContext) {
    let (view, _core, cx) = workspace(cx, league(&["atlas"], &[]));
    for baseline in [Baseline::Tidy, Baseline::Discover(Some("atlas".into()))] {
        let scroll = view.update(cx, |w, _| {
            w.members.scrolls.entry(LEAGUE).or_default().clone()
        });
        scroll.set_offset(point(px(0.), px(-400.)));
        view.update(cx, |w, cx| w.ask_baseline(LEAGUE, baseline.clone(), cx));
        assert_eq!(scroll.offset(), Point::default());
        let asked = view.update(cx, |w, _| w.members.baseline.clone());
        assert_eq!(asked, Some((LEAGUE, baseline)));
    }
}

/// The baseline card's "Start" runs the baseline asked for once, and its
/// flow opens once the core has made it (PW-8).
#[gpui::test]
fn start_runs_the_baseline_and_opens_its_flow(cx: &mut TestAppContext) {
    let (view, mut core, cx) = workspace(cx, league(&["atlas"], &[]));
    view.update(cx, |w, cx| {
        w.ask_baseline(LEAGUE, Baseline::Tidy, cx);
        w.start_baseline(LEAGUE, cx);
        w.start_baseline(LEAGUE, cx);
    });
    let started: Vec<Intent> =
        std::iter::from_fn(|| core.intents.try_recv().ok().map(|(_, intent)| intent))
            .filter(|i| matches!(i, Intent::Baseline(..)))
            .collect();
    assert_eq!(started, [Intent::Baseline(LEAGUE, Baseline::Tidy)]);
    assert!(view.read_with(cx, |w, _| w.members.baseline.is_none()));
    let made = Snapshot {
        submission: (1, Some(ConversationId(3))),
        ..one_flow()
    };
    core.publish.send(made.into()).unwrap();
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |w, _| w.screen), Screen::Flow(FlowId(1)));
}
