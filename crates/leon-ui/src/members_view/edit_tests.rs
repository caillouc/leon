//! A member's parts edited in place, and "Remove", on GPUI's test
//! platform, not painted (PW-4): Enter saves the member with that part
//! changed, Esc gives up, a member renamed meanwhile is not written over.

use gpui::{Entity, TestAppContext, VisualTestContext};
use gpui_component::input::{InputEvent, InputState};
use leon_core::{Detached, Intent, MemberChange};
use leon_domain::{Member, ProjectId};

use super::Part;
use crate::test_data::{league, member};
use crate::workspace::Workspace;
use crate::workspace_tests::workspace;

const LEAGUE: ProjectId = ProjectId(1);

/// The intents sent since the last call.
fn sent(core: &mut Detached) -> Vec<Intent> {
    std::iter::from_fn(|| core.intents.try_recv().ok().map(|(_, intent)| intent)).collect()
}

/// Atlas's role clicked, `role` typed in its box: the box.
fn edit_role(
    view: &Entity<Workspace>,
    cx: &mut VisualTestContext,
    role: &str,
) -> Entity<InputState> {
    cx.update(|window, cx| {
        view.update(cx, |w, cx| {
            w.edit_member_part(LEAGUE, &member("atlas"), Part::Role, window, cx);
        });
    });
    let input = view.update(cx, |w, _| {
        w.members.editing.as_ref().map(|e| e.input.clone())
    });
    let input = input.unwrap_or_else(|| unreachable!("a click edits the part"));
    cx.update(|window, cx| input.update(cx, |s, cx| s.set_value(role.to_owned(), window, cx)));
    input
}

fn press(input: &Entity<InputState>, event: InputEvent, cx: &mut VisualTestContext) {
    input.update(cx, |_, cx| cx.emit(event));
    cx.run_until_parked();
}

const ENTER: InputEvent = InputEvent::PressEnter {
    secondary: false,
    shift: false,
};

/// Enter saves the member, only the part edited changed; Esc gives up,
/// and leaving the box then saves nothing.
#[gpui::test]
fn enter_saves_the_part_and_esc_gives_up(cx: &mut TestAppContext) {
    let (view, mut core, cx) = workspace(cx, league(&["atlas", "stats"], &[]));
    sent(&mut core);
    let input = edit_role(&view, cx, "Match results API");
    press(&input, ENTER, cx);
    let edited = Member {
        role: Some("Match results API".into()),
        ..member("atlas")
    };
    let edit = MemberChange::Edit {
        name: "atlas".into(),
        member: edited,
    };
    assert_eq!(sent(&mut core), [Intent::Member(LEAGUE, edit)]);
    assert!(view.read_with(cx, |w, _| w.members.editing.is_none()));

    let input = edit_role(&view, cx, "Something else");
    assert!(view.update(cx, Workspace::close_top));
    press(&input, InputEvent::Blur, cx);
    assert_eq!(sent(&mut core), []);
}

/// Renamed by another edit while its role is edited, the member is not
/// written over under its old name.
#[gpui::test]
fn a_member_renamed_meanwhile_is_not_written_over(cx: &mut TestAppContext) {
    let (view, mut core, cx) = workspace(cx, league(&["atlas"], &[]));
    let input = edit_role(&view, cx, "Match results API");
    core.publish.send(league(&["results"], &[]).into()).unwrap();
    cx.run_until_parked();
    sent(&mut core);
    press(&input, ENTER, cx);
    assert_eq!(sent(&mut core), []);
}

/// "Remove" takes out its row's member, and only it.
#[gpui::test]
fn remove_takes_out_its_rows_member(cx: &mut TestAppContext) {
    let (view, mut core, cx) = workspace(cx, league(&["atlas", "stats"], &[]));
    sent(&mut core);
    view.update(cx, |w, _| w.remove_member(LEAGUE, "stats"));
    let remove = MemberChange::Remove("stats".into());
    assert_eq!(sent(&mut core), [Intent::Member(LEAGUE, remove)]);
}
