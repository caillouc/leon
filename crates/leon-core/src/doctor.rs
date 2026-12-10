//! The doctor report (like `flutter doctor`): Leon's own facts, then each
//! outside tool, gathered off the core's thread at startup and on demand.

use std::sync::Arc;

use leon_domain::{BackendKind, DoctorCheck, DoctorSection};

use crate::app::Core;
use crate::repo::Internal;

/// Leon's own facts for the doctor: version, config, folders. Given by the
/// binary, which knows them.
pub type About = Arc<dyn Fn() -> Vec<DoctorCheck> + Send + Sync>;

/// The doctor's runs, kept by the core.
#[derive(Default)]
pub(crate) struct DoctorRuns {
    /// The last report as its checks found it, and when.
    found: Option<(i64, Vec<DoctorSection>)>,
    /// Doctor was asked to run while it ran: it runs again once done.
    again: bool,
}

impl Core {
    /// Runs every check in the background, looks for a newer Leon
    /// (DOCTOR-3) and asks the CLIs that can for their plan (DOCTOR-2).
    pub(crate) fn run_doctor(&mut self) {
        self.check_update(true);
        self.ask_plan_usage();
        self.run_checks();
    }

    /// Runs every check in the background; while a run goes, once it is
    /// done, so what changed meanwhile (an install) shows.
    fn run_checks(&mut self) {
        if self.state.doctor_running {
            self.doctor.again = true;
            return;
        }
        self.state.doctor_running = true;
        let about = Arc::clone(&self.ports.about);
        let (catalog, tools) = (
            Arc::clone(&self.ports.catalog),
            self.ports.app_tools.clone(),
        );
        let (backends, git, hosts) = (
            Arc::clone(&self.ports.backends),
            Arc::clone(&self.ports.git),
            self.hosts(),
        );
        let projects = Arc::clone(&self.state.projects);
        let tx = self.internal_tx.clone();
        crate::jobs::spawn(move || {
            let mut leon = about();
            leon.extend(tools.map(|t| t.doctor()));
            leon.extend(catalog.doctor());
            let mut sections = vec![DoctorSection {
                title: "Leon".to_owned(),
                checks: leon,
            }];
            sections.extend(backends.doctor());
            sections.push(git.doctor());
            // A host's CLI is needed only while a project is on it
            // (DOCTOR-1): read from the projects' `origin` here, as the
            // first run may come before the core read them. Its logins say
            // who it is logged in as, on which server, from where.
            let repos = hosts.repos(git.as_ref(), &projects);
            let used = crate::hosts::used(repos.values());
            let accounts = crate::login::read_accounts(&hosts);
            for (host, logins) in &accounts {
                let needed = used.contains(host);
                let mut section = hosts.get(*host).doctor(needed);
                section.checks.extend(host.login_checks(logins, needed));
                sections.push(section);
            }
            let _ = tx.send(Internal::Accounts(accounts));
            let _ = tx.send(Internal::Doctor(sections));
        });
    }

    pub(crate) fn doctor_done(&mut self, sections: Vec<DoctorSection>) {
        self.state.doctor_running = false;
        self.doctor.found = Some((self.now_ms(), sections));
        self.show_doctor();
        if std::mem::take(&mut self.doctor.again) {
            self.run_checks();
        }
    }

    /// The report as found, each CLI's install or update row (DOCTOR-4)
    /// after its first check.
    pub(crate) fn show_doctor(&mut self) {
        let Some((at, found)) = &self.doctor.found else {
            return;
        };
        let mut sections = found.clone();
        for section in &mut sections {
            // The backends' adapter titles each CLI's section with its name.
            let update = BackendKind::ALL
                .into_iter()
                .find(|b| b.display_name() == section.title)
                .and_then(|b| Some((b, self.cli_updates.get(&b)?)));
            if let Some((backend, update)) = update {
                section.insert_cli_row(update.check(backend, self.manages(backend)));
            }
        }
        self.state.doctor = Some((*at, Arc::new(sections)));
    }
}
