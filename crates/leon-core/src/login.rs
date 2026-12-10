//! Who each host's CLI is logged in as, and logging it in (HOST-1,
//! DOCTOR-1, I51). The logins are read with Doctor, each time the
//! Repositories page shows, and when Leon's window comes to the front on
//! those pages or with a failed login shown. "Log in" runs the CLI's own
//! login in the browser on a thread of its own, as long as the user takes;
//! once it ends, what depends on a login is read again, or why it failed
//! shows. A login made in a terminal is taken as one made from Leon once a
//! reading finds it, and a failed one is then forgotten.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use leon_domain::{Host, LoginSaid, Logins, hide_secrets, server_name};

use crate::app::Core;
use crate::hosts::Hosts;
use crate::repo::Internal;
use crate::snapshot::Login;

/// Each host's logins, as its CLI said them.
pub(crate) type Accounts = Vec<(Host, Logins)>;

/// Ends a login's CLI when dropped: cancelled, replaced, or Leon quitting
/// or restarting for an update (the core dropped with its runtime), so
/// the CLI never outlives Leon nor keeps its shutdown waiting.
#[derive(Debug)]
pub(crate) struct CancelOnDrop(Arc<AtomicBool>);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// Both hosts' logins, asked at once. Blocks.
pub(crate) fn read_accounts(hosts: &Hosts) -> Accounts {
    crate::hosts::on_both(hosts, |port| Ok(port.accounts()))
        .into_iter()
        .map(|(host, logins)| (host, logins.unwrap_or_else(Logins::Unknown)))
        .collect()
}

/// Whether `next` logs a host in to a server it was not logged in to in
/// `previous`, for a host `previous` had read.
fn newly_working(previous: &Accounts, next: &Accounts) -> bool {
    next.iter().any(|(host, logins)| {
        let Some((_, before)) = previous.iter().find(|(h, _)| h == host) else {
            return false;
        };
        let Logins::Read(accounts) = logins else {
            return false;
        };
        accounts
            .iter()
            .any(|a| a.refused.is_none() && !before.works_on(&a.server))
    })
}

impl Core {
    /// Reads both hosts' logins in the background (the window back in
    /// front, I51).
    pub(crate) fn refresh_accounts(&self) {
        let (hosts, tx) = (self.hosts(), self.internal_tx.clone());
        crate::jobs::spawn(move || {
            let _ = tx.send(Internal::Accounts(read_accounts(&hosts)));
        });
    }

    /// Some hosts' logins, read, in place of what they said before. A
    /// failed login is forgotten once its server's login works; a login
    /// that works now and did not, made in a terminal, reads everything
    /// again as one made from Leon does. The GitLab servers `glab` is
    /// logged in to follow (HOST-1).
    pub(crate) fn accounts_read(&mut self, read: Accounts) {
        if let Some(login) = &self.state.login
            && login.failed.is_some()
            && read
                .iter()
                .any(|(host, logins)| *host == login.host && logins.works_on(&login.server))
        {
            self.state.login = None;
        }
        let newly = newly_working(&self.state.accounts, &read);
        let accounts = Arc::make_mut(&mut self.state.accounts);
        for (host, logins) in read {
            match accounts.iter_mut().find(|(h, _)| *h == host) {
                Some(entry) => entry.1 = logins,
                None => accounts.push((host, logins)),
            }
        }
        accounts.sort_by_key(|(host, _)| *host);
        self.state.gitlab_hosts = Arc::new(gitlab_servers(accounts));
        if newly {
            self.logged_in();
        }
    }

    /// Logs `host`'s CLI in to `server`, as the user typed it — its CLI's
    /// own server when left empty. Refused while another login runs: the
    /// UI offers none then.
    pub(crate) fn log_in(&mut self, host: Host, server: &str) {
        if self.login_run.is_some() {
            return;
        }
        let server = if server.trim().is_empty() {
            host.default_server()
        } else {
            server
        };
        let mut login = Login {
            host,
            server: String::new(),
            code: None,
            page: None,
            failed: None,
        };
        // No server: no command to offer for a terminal either.
        let Some(server) = server_name(server) else {
            login.failed = Some("this is not a server's name, such as gitlab.com".to_owned());
            self.state.login = Some(login);
            return;
        };
        login.server.clone_from(&server);
        self.state.login = Some(login);
        self.logins += 1;
        let (id, cancel) = (self.logins, Arc::new(AtomicBool::new(false)));
        self.login_run = Some((id, CancelOnDrop(Arc::clone(&cancel))));
        let (hosts, tx) = (self.hosts(), self.internal_tx.clone());
        // It lasts as long as the user takes in the browser: on its own
        // thread, not a slot of the short jobs (`jobs`).
        tokio::task::spawn_blocking(move || {
            let said = tx.clone();
            let ended = hosts.get(host).log_in(&server, &cancel, &mut |s| {
                let _ = said.send(Internal::LoginSaid(id, s));
            });
            let _ = tx.send(Internal::LoginEnded(id, ended.map_err(|e| e.message)));
        });
    }

    /// Ends the login running, or forgets the one that failed.
    pub(crate) fn cancel_login(&mut self) {
        self.login_run = None;
        self.state.login = None;
    }

    /// What the CLI of login `id` said the user needs.
    pub(crate) fn login_said(&mut self, id: u64, said: LoginSaid) {
        if !self.is_login(id) {
            return;
        }
        if let Some(login) = &mut self.state.login {
            match said {
                LoginSaid::Code(code) => login.code = Some(code),
                LoginSaid::Page(page) => login.page = Some(page),
            }
        }
    }

    /// Login `id` ended: logged in, everything is read again; else why
    /// shows, every token hidden. Logged in just before a Cancel reached
    /// it, it is read again all the same.
    pub(crate) fn login_ended(&mut self, id: u64, ended: Result<(), String>) {
        if !self.is_login(id) {
            if ended.is_ok() && id == self.logins {
                self.logged_in();
            }
            return;
        }
        self.login_run = None;
        let host = self.state.login.as_ref().map(|l| l.host);
        match ended {
            Ok(()) => {
                self.state.login = None;
                // "Checking…" until the new logins are read, never the old
                // "Not logged in" with "Log in" again.
                if let Some(host) = host {
                    Arc::make_mut(&mut self.state.accounts).retain(|(h, _)| *h != host);
                }
                self.logged_in();
            }
            Err(why) => {
                if let Some(login) = &mut self.state.login {
                    login.failed = Some(hide_secrets(&why));
                }
            }
        }
    }

    /// A host was logged in: Doctor, the logins, the projects' `origin`
    /// (a host its CLI now reads may place some it did not), then every
    /// host list, are read again at once.
    fn logged_in(&mut self) {
        self.run_doctor();
        // A reading of my lists started before the login may still run,
        // its answer the logged-out one: one more is owed once it lands.
        // Else they are read again once the origins are (`origins_read`).
        self.lists_owed = self.state.github_loading;
        self.read_origins(self.state.projects.to_vec());
        self.refresh_repositories();
    }

    /// Login `id` is the one running: not one cancelled or replaced.
    fn is_login(&self, id: u64) -> bool {
        self.login_run.as_ref().is_some_and(|(run, _)| *run == id)
    }
}

/// The GitLab servers whose login works (HOST-1).
fn gitlab_servers(accounts: &Accounts) -> Vec<String> {
    accounts
        .iter()
        .filter(|(host, _)| *host == Host::GitLab)
        .flat_map(|(_, logins)| match logins {
            Logins::Read(accounts) => accounts
                .iter()
                .filter(|a| a.refused.is_none())
                .map(|a| a.server.clone())
                .collect(),
            Logins::Missing | Logins::Unknown(_) => Vec::new(),
        })
        .collect()
}
