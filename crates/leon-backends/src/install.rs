//! The coding CLIs Leon installs and updates (DOCTOR-4, I54), with their
//! vendors' official installers, read on 2026-12-06. A piped installer runs
//! with `bash -o pipefail -c` on macOS and Linux, so a failed download fails
//! it, and in PowerShell on Windows; an updater that is a program runs
//! directly, as Doctor runs `--version`. Each runs on Leon's `PATH` (I11);
//! what it prints is shown in Doctor.

use std::ffi::OsString;

use leon_core::programs::{POWERSHELL_UTF8, TRANSFER_TIMEOUT};
use leon_domain::BackendKind;

use crate::process::{Output, RunError, program, run_with_env, screen_tail};

/// What Leon runs for a CLI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Job {
    Install,
    Update,
}

/// How a CLI's install or update runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// A vendor's piped installer, which needs a shell.
    Piped(&'static str),
    /// A program and its arguments.
    Program(&'static str, &'static [&'static str]),
}

type Env = &'static [(&'static str, &'static str)];

/// Codex's installer asks nothing with this set (I54).
const CODEX_ENV: Env = &[("CODEX_NON_INTERACTIVE", "1")];

/// Copilot CLI's install and update on Windows, agreements accepted and
/// no prompt (I54).
const WINGET_INSTALL: &[&str] = &[
    "install",
    "GitHub.Copilot",
    "--accept-source-agreements",
    "--accept-package-agreements",
    "--disable-interactivity",
];
const WINGET_UPGRADE: &[&str] = &[
    "upgrade",
    "GitHub.Copilot",
    "--accept-source-agreements",
    "--accept-package-agreements",
    "--disable-interactivity",
];

/// The one table of what installs and updates each CLI, on Windows or
/// elsewhere. Claude Code updates itself (`claude update`, its `--help`);
/// Codex's installer also updates it (`codex update` prints the installer's
/// line on Windows, seen by the maintainer); Copilot CLI's installer uses
/// winget on Windows (winget 1.29's `--help`; ⚠️ `copilot update` and the
/// winget lines not verified by a run).
fn step(backend: BackendKind, job: Job, windows: bool) -> (Step, Env) {
    use BackendKind::{ClaudeCode, Codex, CopilotCli};
    match (backend, job, windows) {
        (ClaudeCode, Job::Install, false) => (
            Step::Piped("curl -fsSL https://claude.ai/install.sh | bash"),
            &[],
        ),
        (ClaudeCode, Job::Install, true) => {
            (Step::Piped("irm https://claude.ai/install.ps1 | iex"), &[])
        }
        (Codex, _, false) => (
            Step::Piped("curl -fsSL https://chatgpt.com/codex/install.sh | sh"),
            CODEX_ENV,
        ),
        (Codex, _, true) => (
            Step::Piped("irm https://chatgpt.com/codex/install.ps1 | iex"),
            CODEX_ENV,
        ),
        (CopilotCli, Job::Install, false) => (
            Step::Piped("curl -fsSL https://gh.io/copilot-install | bash"),
            &[],
        ),
        (CopilotCli, Job::Install, true) => (Step::Program("winget", WINGET_INSTALL), &[]),
        (CopilotCli, Job::Update, true) => (Step::Program("winget", WINGET_UPGRADE), &[]),
        (ClaudeCode | CopilotCli, Job::Update, _) => {
            (Step::Program(program(backend), &["update"]), &[])
        }
    }
}

impl Step {
    /// The program and arguments that run it: a piped line in `bash -o
    /// pipefail -c`, or PowerShell with its output in UTF-8 on Windows.
    fn command(self, windows: bool) -> (&'static str, Vec<String>) {
        match self {
            Self::Program(program, args) => {
                (program, args.iter().map(|a| (*a).to_owned()).collect())
            }
            Self::Piped(line) if windows => (
                "powershell",
                vec![
                    "-NoProfile".into(),
                    "-ExecutionPolicy".into(),
                    "Bypass".into(),
                    "-Command".into(),
                    format!("{POWERSHELL_UTF8}{line}"),
                ],
            ),
            Self::Piped(line) => (
                "bash",
                ["-o", "pipefail", "-c", line].map(str::to_owned).to_vec(),
            ),
        }
    }

    /// The line as the user would type it.
    fn shown(self) -> String {
        match self {
            Self::Piped(line) => line.to_owned(),
            Self::Program(program, args) => [program]
                .iter()
                .chain(args)
                .copied()
                .collect::<Vec<_>>()
                .join(" "),
        }
    }
}

/// Installs or updates `backend`: what it printed, as the error when it
/// failed. Blocks: up to minutes.
pub(crate) fn run(
    path: Option<&OsString>,
    backend: BackendKind,
    job: Job,
) -> Result<String, String> {
    let windows = cfg!(windows);
    let (step, env) = step(backend, job, windows);
    let (program, args) = step.command(windows);
    let shown = step.shown();
    let what = format!("{}: `{shown}`", backend.display_name());
    tracing::info!(cli = backend.id(), line = %shown, "running a CLI's installer");
    let said = said(
        &what,
        program,
        run_with_env(path, program, &args, env, TRANSFER_TIMEOUT),
    );
    if said.is_err() {
        tracing::warn!(cli = backend.id(), line = %shown, "a CLI's installer failed");
    }
    said
}

/// What `what` (a CLI and its line, run by `program`) printed, both
/// streams, as a terminal leaves it; when it failed, that, or why it could
/// not run.
fn said(what: &str, program: &str, out: Result<Output, RunError>) -> Result<String, String> {
    let out = out.map_err(|error| match error {
        RunError::NotFound => format!("{what} could not start: {program} was not found"),
        RunError::TimedOut => format!(
            "{what} took more than {} minutes and was stopped",
            TRANSFER_TIMEOUT.as_secs() / 60
        ),
        RunError::Other(error) => format!("{what} could not run: {error}"),
    })?;
    tracing::debug!(stdout = %out.stdout, stderr = %out.stderr, "{what} printed");
    let printed = screen_tail(&format!("{}\n{}", out.stdout, out.stderr));
    match (out.ok, printed.is_empty()) {
        (true, _) => Ok(printed),
        (false, true) => Err(format!("{what} failed and printed nothing")),
        (false, false) => Err(printed),
    }
}

#[cfg(test)]
mod tests {
    use leon_domain::BackendKind;

    use super::{CODEX_ENV, Job, said, step};
    use crate::process::{Output, RunError};

    /// Each CLI × job × system → the program, its arguments and variables
    /// (I54).
    #[test]
    fn each_cli_has_its_installer_and_update_per_system() {
        use BackendKind::{ClaudeCode, Codex, CopilotCli};
        let none: &[(&str, &str)] = &[];
        let bash = |line: &str| ("bash", ["-o", "pipefail", "-c", line].join("\u{0}"));
        let powershell = |line: &str| {
            (
                "powershell",
                [
                    "-NoProfile",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-Command",
                    &format!("[Console]::OutputEncoding=[Text.Encoding]::UTF8; {line}"),
                ]
                .join("\u{0}"),
            )
        };
        let direct = |program: &'static str, args: &[&str]| (program, args.join("\u{0}"));
        let winget = |verb: &str| {
            direct(
                "winget",
                &[
                    verb,
                    "GitHub.Copilot",
                    "--accept-source-agreements",
                    "--accept-package-agreements",
                    "--disable-interactivity",
                ],
            )
        };
        let codex_sh = "curl -fsSL https://chatgpt.com/codex/install.sh | sh";
        let codex_ps = "irm https://chatgpt.com/codex/install.ps1 | iex";
        let cases = [
            (
                ClaudeCode,
                Job::Install,
                false,
                bash("curl -fsSL https://claude.ai/install.sh | bash"),
                none,
            ),
            (
                ClaudeCode,
                Job::Install,
                true,
                powershell("irm https://claude.ai/install.ps1 | iex"),
                none,
            ),
            (
                ClaudeCode,
                Job::Update,
                false,
                direct("claude", &["update"]),
                none,
            ),
            (
                ClaudeCode,
                Job::Update,
                true,
                direct("claude", &["update"]),
                none,
            ),
            (Codex, Job::Install, false, bash(codex_sh), CODEX_ENV),
            (Codex, Job::Install, true, powershell(codex_ps), CODEX_ENV),
            (Codex, Job::Update, false, bash(codex_sh), CODEX_ENV),
            (Codex, Job::Update, true, powershell(codex_ps), CODEX_ENV),
            (
                CopilotCli,
                Job::Install,
                false,
                bash("curl -fsSL https://gh.io/copilot-install | bash"),
                none,
            ),
            (CopilotCli, Job::Install, true, winget("install"), none),
            (
                CopilotCli,
                Job::Update,
                false,
                direct("copilot", &["update"]),
                none,
            ),
            (CopilotCli, Job::Update, true, winget("upgrade"), none),
        ];
        for (backend, job, windows, (program, args), env) in cases {
            let (step, step_env) = step(backend, job, windows);
            let (found, found_args) = step.command(windows);
            let what = format!("{backend:?} {job:?} windows={windows}");
            assert_eq!((found, found_args.join("\u{0}")), (program, args), "{what}");
            assert_eq!(step_env, env, "{what}");
        }
        assert_eq!(CODEX_ENV, [("CODEX_NON_INTERACTIVE", "1")]);
    }

    /// A line shows as the user would type it.
    #[test]
    fn a_line_shows_as_typed() {
        let shown = |backend, job, windows| step(backend, job, windows).0.shown();
        assert_eq!(
            shown(BackendKind::CopilotCli, Job::Update, true),
            "winget upgrade GitHub.Copilot --accept-source-agreements \
             --accept-package-agreements --disable-interactivity"
        );
        assert_eq!(
            shown(BackendKind::ClaudeCode, Job::Update, false),
            "claude update"
        );
        assert_eq!(
            shown(BackendKind::Codex, Job::Install, false),
            "curl -fsSL https://chatgpt.com/codex/install.sh | sh"
        );
    }

    fn printed(ok: bool, stdout: &str, stderr: &str) -> Output {
        Output {
            ok,
            stdout: stdout.to_owned(),
            stderr: stderr.to_owned(),
        }
    }

    /// The installer's own words as a terminal leaves them, success or
    /// failure, both streams; one that cannot run or takes too long says
    /// which CLI and line.
    #[test]
    fn what_the_installer_printed_is_shown() {
        let what = "Codex: `curl -fsSL https://chatgpt.com/codex/install.sh | sh`";
        let cases = [
            (
                Ok(printed(true, "Codex installed: 0.174.0\n", "")),
                Ok("Codex installed: 0.174.0".to_owned()),
            ),
            (
                Ok(printed(true, "", "Already up to date\n")),
                Ok("Already up to date".to_owned()),
            ),
            (
                Ok(printed(true, "\u{1b}[32m✔\u{1b}[0m done\n10%\r100%\n", "")),
                Ok("✔ done\n100%".to_owned()),
            ),
            // A failed download fails the line (`pipefail`), with curl's words.
            (
                Ok(printed(
                    false,
                    "",
                    "curl: (6) Could not resolve host: chatgpt.com\n",
                )),
                Err("curl: (6) Could not resolve host: chatgpt.com".to_owned()),
            ),
            (
                Ok(printed(false, "", "")),
                Err(format!("{what} failed and printed nothing")),
            ),
            (
                Err(RunError::TimedOut),
                Err(format!("{what} took more than 10 minutes and was stopped")),
            ),
            (
                Err(RunError::NotFound),
                Err(format!("{what} could not start: bash was not found")),
            ),
            (
                Err(RunError::Other("Access is denied.".into())),
                Err(format!("{what} could not run: Access is denied.")),
            ),
        ];
        for (ix, (out, expected)) in cases.into_iter().enumerate() {
            assert_eq!(said(what, "bash", out), expected, "case {ix}");
        }
    }
}
