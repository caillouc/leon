//! The doctor report (like `flutter doctor`): Leon's own facts, then each
//! outside tool, gathered off the core's thread at startup and on demand.

use std::sync::Arc;

use leon_domain::{DoctorCheck, DoctorSection};

use crate::app::Core;
use crate::repo::Internal;

/// Leon's own facts for the doctor: version, config, folders. Given by the
/// binary, which knows them.
pub type About = Arc<dyn Fn() -> Vec<DoctorCheck> + Send + Sync>;

impl Core {
    /// Runs every check in the background, looks for a newer Leon
    /// (DOCTOR-3) and asks the CLIs that can for their plan (DOCTOR-2); a
    /// run already going is enough.
    pub(crate) fn run_doctor(&mut self) {
        self.check_update(true);
        self.ask_plan_usage();
        if self.state.doctor_running {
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
            // first run may come before the core read them.
            let repos = hosts.repos(git.as_ref(), &projects);
            let used = crate::hosts::used(repos.values());
            for host in leon_domain::Host::ALL {
                sections.push(hosts.get(host).doctor(used.contains(&host)));
            }
            // Doctor read the hosts `glab` is logged in to again.
            let logged_in = hosts.get(leon_domain::Host::GitLab).logged_in_hosts();
            let _ = tx.send(Internal::LoggedIn(logged_in));
            let _ = tx.send(Internal::Doctor(sections));
        });
    }

    pub(crate) fn doctor_done(&mut self, sections: Vec<DoctorSection>) {
        self.state.doctor_running = false;
        self.state.doctor = Some((self.now_ms(), Arc::new(sections)));
    }
}
