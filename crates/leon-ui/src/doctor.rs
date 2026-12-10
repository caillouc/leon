//! The doctor view: what works, what is missing, and what to do, like
//! `flutter doctor`. Opened from the bottom of the left pane.

use gpui::{AnyElement, Context, FontWeight, IntoElement, Rgba, div, prelude::*};
use leon_core::Intent;
use leon_domain::{BackendKind, CliAction, DoctorCheck, DoctorSection, Health};

use crate::icons::{Icon, icon};
use crate::theme;
use crate::widgets::{button, empty, pane_header, primary};
use crate::workspace::Workspace;

fn mark(health: Health) -> (Icon, Rgba) {
    match health {
        Health::Ok => (Icon::Passed, theme::ok()),
        Health::Warning => (Icon::Warning, theme::warn()),
        Health::Problem => (Icon::Failed, theme::err()),
        Health::Info => (Icon::Info, theme::fg_faint()),
    }
}

/// Problems and warnings in a report.
fn counts(sections: &[DoctorSection]) -> (usize, usize) {
    let count = |h| {
        sections
            .iter()
            .flat_map(|s| &s.checks)
            .filter(|c| c.health == h)
            .count()
    };
    (count(Health::Problem), count(Health::Warning))
}

/// The colour of a report's worst finding: amber for a warning, red for a
/// problem; `None` when all works, which needs no mark.
pub(crate) fn worst(sections: &[DoctorSection]) -> Option<Rgba> {
    match counts(sections) {
        (0, 0) => None,
        (0, _) => Some(theme::warn()),
        _ => Some(theme::err()),
    }
}

/// Doctor's dot in the left pane: a warning or a problem in its colour
/// first; else a newer Leon in blue (DOCTOR-3); else none.
pub(crate) fn dot(report: Option<&[DoctorSection]>, update: &leon_domain::Update) -> Option<Rgba> {
    report
        .and_then(worst)
        .or_else(|| update.release().map(|_| theme::accent()))
}

fn summary(problems: usize, warnings: usize) -> String {
    let plural = |n: usize, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
    match (problems, warnings) {
        (0, 0) => "Everything works".to_owned(),
        (0, w) => plural(w, "warning"),
        (p, 0) => plural(p, "problem"),
        (p, w) => format!("{}, {}", plural(p, "problem"), plural(w, "warning")),
    }
}

/// The shared frame for Doctor's cards.
pub(crate) fn card() -> gpui::Div {
    div()
        .rounded_xl()
        .border_1()
        .border_color(theme::border())
        .bg(theme::panel())
        .overflow_hidden()
}

impl Workspace {
    /// The report in the main pane.
    pub(crate) fn render_doctor(&self, cx: &mut Context<Self>) -> AnyElement {
        let running = self.snapshot.doctor_running;
        let subtitle = self.snapshot.doctor.as_ref().map(|(_, sections)| {
            let (p, w) = counts(sections);
            summary(p, w)
        });
        let header = pane_header("Doctor", subtitle).child(
            button(
                "doctor-run",
                if running { "Checking…" } else { "Run again" },
                cx.listener(|this, _, _, _| this.core.send(Intent::RunDoctor)),
            )
            .when(running, |b| b.opacity(0.6)),
        );
        let Some((_, sections)) = &self.snapshot.doctor else {
            return div()
                .size_full()
                .flex()
                .flex_col()
                .child(header)
                .child(empty("Checking what Leon needs…"))
                .into_any_element();
        };
        // Under each host's card, its "Log in" and its login (I51).
        let body = report(sections, cx, |section, cx| {
            leon_domain::Host::ALL
                .into_iter()
                .find(|host| host.doctor_title() == section.title)
                .and_then(|host| self.doctor_login(host, cx))
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .id("doctor-body")
                    .flex_1()
                    .overflow_y_scroll()
                    .px_6()
                    .py_4()
                    .text_size(crate::theme::rem(13.))
                    .child(crate::widgets::centered(
                        820.,
                        div()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .children(self.update_card(cx))
                            .child(self.limits_card())
                            .children(body),
                    )),
            )
            .into_any_element()
    }
}

/// A report's sections, each a card: its title with its worst mark, then
/// one row per check — mark, name, detail, a CLI's install or update button
/// (DOCTOR-4) — and under a problem, what to do in a tinted box, with what
/// an installer printed in mono; then what `under` gives for it.
pub(crate) fn report(
    sections: &[DoctorSection],
    cx: &mut Context<Workspace>,
    mut under: impl FnMut(&DoctorSection, &mut Context<Workspace>) -> Option<AnyElement>,
) -> Vec<AnyElement> {
    sections
        .iter()
        .enumerate()
        .map(|(section_ix, section)| {
            let (glyph, color) = mark(section.health());
            let rows = (section.checks.iter().enumerate())
                .map(|(ix, check)| check_row(section_ix, ix, check, cx));
            card()
                .child(
                    div()
                        .px_4()
                        .py_3()
                        .flex()
                        .items_center()
                        .gap_2()
                        .border_b_1()
                        .border_color(theme::border())
                        .child(icon(glyph, color, 16.))
                        .child(
                            div()
                                .text_size(crate::theme::rem(14.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(section.title.clone()),
                        ),
                )
                .children(rows)
                .children(under(section, cx))
                .into_any_element()
        })
        .collect()
}

/// Check `ix` of section `section_ix`: its mark, name, detail and button,
/// then what to do.
fn check_row(
    section_ix: usize,
    ix: usize,
    check: &DoctorCheck,
    cx: &mut Context<Workspace>,
) -> gpui::Div {
    let (glyph, color) = mark(check.health);
    div()
        .px_4()
        .py(crate::theme::rem(8.))
        .flex()
        .flex_col()
        .gap(crate::theme::rem(6.))
        .when(ix > 0, |d| d.border_t_1().border_color(theme::border()))
        .child(
            div()
                .flex()
                .items_start()
                .gap_3()
                .child(
                    div()
                        .pt(crate::theme::rem(1.))
                        .child(icon(glyph, color, 15.)),
                )
                .child(
                    div()
                        .w(crate::theme::rem(170.))
                        .flex_none()
                        .text_color(theme::fg())
                        .child(check.name.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(theme::fg_muted())
                        .child(check.detail.clone()),
                )
                .children(action_button(section_ix, check, cx)),
        )
        .children(fix_box(section_ix, check, color))
}

/// A CLI's install or update button (DOCTOR-4), dimmed while it runs.
fn action_button(
    section_ix: usize,
    check: &DoctorCheck,
    cx: &mut Context<Workspace>,
) -> Option<gpui::Stateful<gpui::Div>> {
    let (backend, action) = check.action?;
    let id = ("cli-action", section_ix);
    let b = match (action, check.running) {
        (_, true) => primary(id, action.running_label(), |_, _, _| {}).opacity(0.6),
        (CliAction::Install | CliAction::Update, false) => {
            primary(id, action.label(), send(backend, action, cx))
        }
        (CliAction::Manage, false) => button(id, action.label(), send(backend, action, cx)),
    };
    // Its border and padding stay inside the row's line.
    Some(
        b.flex_none()
            .my(crate::theme::rem(-3.))
            .debug_selector(|| format!("cli-action-{section_ix}")),
    )
}

/// What to do, in a box tinted `color`, a failure's heading in red, then
/// what an installer printed in mono.
fn fix_box(section_ix: usize, check: &DoctorCheck, color: Rgba) -> Option<gpui::Div> {
    let fix = check.fix.as_ref()?;
    Some(
        div()
            .ml(crate::theme::rem(27.))
            .px_3()
            .py(crate::theme::rem(6.))
            .flex()
            .flex_col()
            .gap(crate::theme::rem(4.))
            .rounded_md()
            .bg(Rgba { a: 0.12, ..color })
            .border_1()
            .border_color(Rgba { a: 0.35, ..color })
            .text_size(crate::theme::rem(12.5))
            .child(
                div()
                    .when(check.failed, |d| d.text_color(theme::err()))
                    .child(fix.clone()),
            )
            .children(check.output.as_ref().map(|output| {
                div()
                    .id(("cli-output", section_ix))
                    .max_h(crate::theme::rem(220.))
                    .overflow_y_scroll()
                    .font_family(theme::MONO)
                    .text_size(crate::theme::rem(11.5))
                    .text_color(theme::fg_muted())
                    .child(output.clone())
            })),
    )
}

/// A click asking Leon to do `action` for `backend` (DOCTOR-4).
fn send(
    backend: BackendKind,
    action: CliAction,
    cx: &mut Context<Workspace>,
) -> impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static {
    cx.listener(move |this, _, _, _| this.core.send(Intent::CliAction(backend, action)))
}

#[cfg(test)]
mod tests {
    use leon_domain::{DoctorCheck, DoctorSection, Health};

    use super::{counts, dot, summary, worst};
    use crate::theme;

    #[test]
    fn the_summary_counts_problems_and_warnings() {
        let sections = [DoctorSection {
            title: "Codex".into(),
            checks: vec![
                DoctorCheck::new(Health::Problem, "Logged in", "no"),
                DoctorCheck::new(Health::Warning, "Version", "old"),
                DoctorCheck::new(Health::Info, "Path", "/x"),
            ],
        }];
        assert_eq!(counts(&sections), (1, 1));
        assert_eq!(summary(1, 1), "1 problem, 1 warning");
        assert_eq!(summary(0, 2), "2 warnings");
        assert_eq!(summary(0, 0), "Everything works");
        // The left pane's dot: red for a problem, amber for a warning, none
        // when all works.
        let ok = DoctorSection {
            title: "Git".into(),
            checks: vec![DoctorCheck::new(Health::Ok, "Installed", "yes")],
        };
        let warned = DoctorSection {
            title: "Git".into(),
            checks: vec![DoctorCheck::new(Health::Warning, "Version", "old")],
        };
        assert_eq!(worst(&sections), Some(theme::err()));
        assert_eq!(worst(std::slice::from_ref(&warned)), Some(theme::warn()));
        assert_eq!(worst(std::slice::from_ref(&ok)), None);
        // A newer Leon: blue, unless something is wrong (DOCTOR-3).
        let newer = leon_domain::Update::Available(leon_domain::Release {
            version: "0.5.0".into(),
            page: String::new(),
            dmg: None,
            sha256: None,
        });
        let fine = leon_domain::Update::UpToDate;
        let cases = [
            (
                Some(std::slice::from_ref(&ok)),
                &newer,
                Some(theme::accent()),
            ),
            (
                Some(std::slice::from_ref(&warned)),
                &newer,
                Some(theme::warn()),
            ),
            (None, &newer, Some(theme::accent())),
            (Some(std::slice::from_ref(&ok)), &fine, None),
        ];
        for (report, update, expected) in cases {
            assert_eq!(dot(report, update), expected, "{update:?}");
        }
    }
}

/// The Doctor page drawn on GPUI's test platform.
#[cfg(all(test, feature = "preview"))]
mod drawn {
    use std::sync::Arc;
    use std::time::Instant;

    use gpui::{Entity, Modifiers, TestAppContext, Window, prelude::*};
    use leon_core::{Intent, Snapshot, detached};
    use leon_domain::{BackendKind, CliAction, DoctorCheck, DoctorSection, Health};

    use crate::workspace::Workspace;

    /// The Doctor page as the window's content.
    struct Page(Entity<Workspace>);

    impl Render for Page {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.0.update(cx, |w, cx| w.render_doctor(cx))
        }
    }

    /// A CLI's row button asks the core for its action (DOCTOR-4).
    #[gpui::test]
    fn a_cli_row_s_button_sends_its_action(cx: &mut TestAppContext) {
        let install = DoctorCheck::new(Health::Info, "Install", "runs its official installer")
            .action(BackendKind::Codex, CliAction::Install);
        let section = DoctorSection {
            title: "Codex".into(),
            checks: vec![install],
        };
        let snapshot = Snapshot {
            doctor: Some((0, Arc::new(vec![section]))),
            ..Snapshot::default()
        };
        let (core, mut channel) = detached(snapshot);
        cx.update(|cx| {
            gpui_component::init(cx);
            crate::shortcuts::install(cx);
            crate::theme::install(cx);
        });
        let (_, cx) = cx.add_window_view(|window, cx| {
            let w = cx.new(|cx| Workspace::new(&core, Instant::now(), window, cx));
            let page = cx.new(|_| Page(w));
            gpui_component::Root::new(page, window, cx)
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let button = cx.debug_bounds("cli-action-0").expect("the row's button");
        cx.simulate_click(button.center(), Modifiers::none());
        let sent: Vec<Intent> = std::iter::from_fn(|| channel.intents.try_recv().ok())
            .map(|(_, intent)| intent)
            .collect();
        assert!(
            sent.contains(&Intent::CliAction(BackendKind::Codex, CliAction::Install)),
            "{sent:?}"
        );
    }
}
