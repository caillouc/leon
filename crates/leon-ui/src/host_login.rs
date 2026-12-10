//! Who each host's CLI is logged in as, and "Log in" (HOST-1, HOST-2,
//! DOCTOR-1, I51): one line per host above the Repositories page's list,
//! and the same login under each host's card in Doctor. "Log in" runs the
//! CLI's own login in the browser through the core; while it runs, the
//! one-time code (with Copy) and the page, which Leon opens once; if it
//! fails, why, and the command to run in a terminal instead.

use gpui::{AnyElement, Context, FontWeight, IntoElement, SharedString, div, prelude::*};
use gpui_component::input::{Input, InputState};
use leon_core::{Intent, Login};
use leon_domain::{Host, Logins};

use crate::theme::{self, rem};
use crate::widgets::{button, text_action};
use crate::workspace::{Workspace, value_of};

/// What a host's line says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HostLine {
    /// Its accounts as they read, each with whether its login works.
    pub accounts: Vec<(String, bool)>,
    /// What stands in their place: still asked, not installed with how to
    /// install it, the CLI could not be asked, not logged in.
    pub note: Option<String>,
    /// "Log in" is offered, with a server to type (GitLab).
    pub log_in: Option<bool>,
    /// Its login, running or failed.
    pub login: Option<LoginView>,
}

/// A host's login started from Leon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LoginView {
    /// Running: the code and page once the CLI said them.
    Waiting {
        server: String,
        code: Option<String>,
        page: Option<String>,
    },
    /// Failed: why, and the command to run in a terminal instead, none
    /// when what was typed is no server.
    Failed {
        server: String,
        why: String,
        command: Option<String>,
    },
}

/// `host`'s line from what its CLI said (`accounts`, absent until read)
/// and the login running or failed.
pub(crate) fn host_line(
    host: Host,
    accounts: &[(Host, Logins)],
    login: Option<&Login>,
) -> HostLine {
    let logins = accounts.iter().find(|(h, _)| *h == host).map(|(_, l)| l);
    let (listed, note) = match logins {
        None => (Vec::new(), Some("Checking…".to_owned())),
        Some(Logins::Missing) => (
            Vec::new(),
            Some(format!("Not installed. {}.", host.install())),
        ),
        Some(Logins::Unknown(why)) => (
            Vec::new(),
            Some(format!("Could not ask {}: {why}", host.program())),
        ),
        Some(Logins::Read(list)) if list.is_empty() => {
            (Vec::new(), Some("Not logged in".to_owned()))
        }
        Some(Logins::Read(list)) => (
            list.iter()
                .map(|a| (a.describe(host), a.refused.is_none()))
                .collect(),
            None,
        ),
    };
    // One login at a time, whichever host's: another "Log in" would end it.
    let running = login_running(login);
    let login = login.filter(|l| l.host == host).map(|l| match &l.failed {
        Some(why) => LoginView::Failed {
            server: l.server.clone(),
            why: why.clone(),
            command: (!l.server.is_empty()).then(|| host.login_command(&l.server)),
        },
        None => LoginView::Waiting {
            server: l.server.clone(),
            code: l.code.clone(),
            page: l.page.clone(),
        },
    });
    let offered = logins.is_some_and(|l| host.offers_login(l));
    HostLine {
        accounts: listed,
        note,
        log_in: (offered && !running).then_some(host == Host::GitLab),
        login,
    }
}

/// A login from Leon runs, on either host.
fn login_running(login: Option<&Login>) -> bool {
    login.is_some_and(|l| l.failed.is_none())
}

/// The page to open in the browser: the one the login's CLI just said,
/// once (`opened`: the one already opened).
pub(crate) fn page_to_open<'a>(opened: Option<&str>, said: Option<&'a str>) -> Option<&'a str> {
    said.filter(|page| Some(*page) != opened)
}

/// Whether to read the logins again when Leon's window comes to the front
/// (I51): on a page that shows them, or with a failed login shown, whose
/// terminal command the user may just have run.
pub(crate) fn reads_on_focus(on_their_page: bool, login: Option<&Login>) -> bool {
    on_their_page || login.is_some_and(|l| l.failed.is_some())
}

/// An id unique to `host`.
fn id(what: &str, host: Host) -> SharedString {
    SharedString::from(format!("{what}-{}", host.program()))
}

/// The copy button's id for `host`'s `what` (`copy_button` takes static
/// ids).
fn copy_id(host: Host, code: bool) -> &'static str {
    match (host, code) {
        (Host::GitHub, true) => "login-code-gh",
        (Host::GitHub, false) => "login-command-gh",
        (Host::GitLab, true) => "login-code-glab",
        (Host::GitLab, false) => "login-command-glab",
    }
}

impl Workspace {
    /// The server typed for a GitLab login.
    pub(crate) fn new_login_server(
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> gpui::Entity<InputState> {
        cx.new(|cx| InputState::new(window, cx).placeholder(Host::GitLab.default_server()))
    }

    /// Opens the page a login's CLI said, once (I51).
    pub(crate) fn open_login_page(&mut self, cx: &mut Context<Self>) {
        let said = self.snapshot.login.as_ref().and_then(|l| l.page.clone());
        if let Some(url) = page_to_open(self.login_page.as_deref(), said.as_deref()) {
            crate::links::open_web(url, cx);
        }
        self.login_page = said;
    }

    /// The Repositories page's lines: each host, its accounts or what
    /// stands instead, and its login (HOST-2).
    pub(crate) fn host_lines(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .children(Host::ALL.map(|host| {
                let line = host_line(host, &self.snapshot.accounts, self.snapshot.login.as_ref());
                let accounts = line.accounts.iter().map(|(text, works)| {
                    div()
                        .text_color(if *works {
                            theme::fg_muted()
                        } else {
                            theme::err()
                        })
                        .child(text.clone())
                });
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap_3()
                            .child(
                                div()
                                    .w(rem(64.))
                                    .flex_none()
                                    .text_size(rem(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(host.name()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .text_size(rem(12.5))
                                    .children(accounts)
                                    .children(line.note.clone().map(|note| {
                                        div().text_color(theme::fg_muted()).child(note)
                                    })),
                            )
                            .children(self.log_in_controls(host, line.log_in, cx)),
                    )
                    .children(login_view(host, line.login.as_ref(), cx))
            }))
            .into_any_element()
    }

    /// Doctor's login under a host's card: "Log in" and the login's state,
    /// none when there is nothing to do (DOCTOR-1).
    pub(crate) fn doctor_login(&self, host: Host, cx: &mut Context<Self>) -> Option<AnyElement> {
        let line = host_line(host, &self.snapshot.accounts, self.snapshot.login.as_ref());
        let controls = self.log_in_controls(host, line.log_in, cx);
        let login = login_view(host, line.login.as_ref(), cx);
        (controls.is_some() || login.is_some()).then(|| {
            div()
                .px_4()
                .py(rem(8.))
                .border_t_1()
                .border_color(theme::border())
                .flex()
                .flex_col()
                .gap_2()
                .children(controls)
                .children(login)
                .into_any_element()
        })
    }

    /// "Log in", after the server's box when `server` (GitLab).
    fn log_in_controls(
        &self,
        host: Host,
        offered: Option<bool>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let server = offered?;
        Some(
            div()
                .flex()
                .items_center()
                .gap_2()
                .when(server, |d| {
                    d.child(div().w(rem(200.)).child(Input::new(&self.login_server)))
                })
                .child(button(
                    id("log-in", host),
                    "Log in",
                    cx.listener(move |this, _, _, cx| {
                        let server = if server {
                            value_of(&this.login_server, cx)
                        } else {
                            String::new()
                        };
                        this.core.send(Intent::LogIn { host, server });
                    }),
                ))
                .into_any_element(),
        )
    }
}

/// A login's state: waiting, with the code to copy and the page, and
/// Cancel; or why it failed, with the command to run in a terminal.
fn login_view(
    host: Host,
    login: Option<&LoginView>,
    cx: &mut Context<Workspace>,
) -> Option<AnyElement> {
    let text = |t: String| div().text_size(rem(12.5)).child(t);
    let mono = |t: String| div().font_family(theme::MONO).text_size(rem(13.)).child(t);
    let row = || div().flex().items_center().gap_2();
    Some(match login? {
        LoginView::Waiting { server, code, page } => div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                row()
                    .child(crate::spinner::spinner(
                        id("login-wait", host),
                        theme::accent(),
                        12.,
                    ))
                    .child(
                        text(format!("Log in to {server} in your browser…"))
                            .text_color(theme::fg_muted()),
                    )
                    .child(text_action(
                        id("login-cancel", host),
                        "Cancel",
                        cx.listener(|this, _, _, _| this.core.send(Intent::CancelLogIn)),
                    )),
            )
            .children(code.clone().map(|code| {
                row()
                    .child(text("One-time code".to_owned()).text_color(theme::fg_muted()))
                    .child(mono(code.clone()).font_weight(FontWeight::SEMIBOLD))
                    .child(crate::clipboard::copy_button(copy_id(host, true), code))
            }))
            .children(page.clone().map(|page| {
                let url = page.clone();
                row().child(
                    div()
                        .id(id("login-page", host))
                        .text_size(rem(12.))
                        .text_color(theme::accent())
                        .cursor_pointer()
                        .hover(|s| s.text_color(theme::fg()))
                        .child(page)
                        .on_click(move |_, _, cx| crate::links::open_web(&url, cx)),
                )
            }))
            .into_any_element(),
        LoginView::Failed {
            server,
            why,
            command,
        } => {
            let failed = if server.is_empty() {
                format!("Could not log in: {why}")
            } else {
                format!("Could not log in to {server}: {why}")
            };
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(text(failed).text_color(theme::err()))
                .children(command.clone().map(|command| {
                    row()
                        .child(text("Or in a terminal:".to_owned()).text_color(theme::fg_muted()))
                        .child(mono(command.clone()))
                        .child(crate::clipboard::copy_button(copy_id(host, false), command))
                }))
                .into_any_element()
        }
    })
}

#[cfg(test)]
mod tests;
