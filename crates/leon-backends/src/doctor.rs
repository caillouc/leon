//! Doctor checks for the coding CLIs: installed, version, logged in. Login
//! commands checked on 2026-11-17: `claude auth status` prints JSON with
//! `loggedIn` (2.1.288); `codex login status` prints "Logged in using …"
//! (0.160.0). Copilot CLI has none (1.0.113, checked on 2026-11-18): its MCP
//! listing tells instead. Each CLI is optional: one not installed is only a
//! fact, unless none is.

use std::ffi::OsString;
use std::time::Duration;

use leon_domain::{BackendKind, DoctorCheck, DoctorSection, Health, version_check, version_word};
use serde_json::Value;

use crate::process::{NPM_CMD, NPM_CMD_FIX, Output, RunError, program, run, strings};

const TIMEOUT: Duration = Duration::from_secs(15);

/// The CLI version Leon's adapter was checked with.
fn checked_with(backend: BackendKind) -> &'static str {
    match backend {
        BackendKind::ClaudeCode => "2.1.288",
        BackendKind::Codex => "0.160.0",
        // Live tests (pong, a model without effort, Leon's own tools) pass on
        // 1.0.114, 2026-11-18.
        BackendKind::CopilotCli => "1.0.114",
    }
}

const INSTALLED: &str = "Installed";
const NOT_INSTALLED: &str = "Not installed";

/// Leon needs one coding CLI: when none is installed, each "Not installed"
/// is a problem.
pub(crate) fn require_one(sections: &mut [DoctorSection]) {
    let missing = |c: &DoctorCheck| c.name == NOT_INSTALLED;
    if sections.iter().all(|s| s.checks.iter().any(missing)) {
        for check in sections.iter_mut().flat_map(|s| &mut s.checks) {
            if missing(check) {
                check.health = Health::Problem;
                "Leon needs at least one coding CLI".clone_into(&mut check.detail);
            }
        }
    }
}

pub(crate) fn section(path: Option<&OsString>, backend: BackendKind) -> DoctorSection {
    let program = program(backend);
    let mut section = section_with(backend, |args| run(path, program, &strings(args), TIMEOUT));
    // Claude Code is started with multi-line instructions, which Windows
    // cannot pass to npm's `.cmd`.
    if cfg!(windows)
        && backend == BackendKind::ClaudeCode
        && leon_core::programs::resolve(path, program)
            .is_some_and(|found| leon_core::programs::is_batch(&found))
    {
        let check = DoctorCheck::new(Health::Warning, INSTALLED, NPM_CMD).fix(NPM_CMD_FIX);
        section.checks.insert(1.min(section.checks.len()), check);
    }
    section
}

/// The version of `backend` installed ("0.174.0", "0.175.0-alpha.1");
/// `None` when it is not found; an error when it is but its `--version`
/// failed, timed out or told no version (DOCTOR-4).
pub(crate) fn version(
    path: Option<&OsString>,
    backend: BackendKind,
) -> Result<Option<String>, String> {
    let program = program(backend);
    version_with(program, |args| run(path, program, &strings(args), TIMEOUT))
}

fn version_with(
    program: &str,
    run: impl Fn(&[&str]) -> Result<Output, RunError>,
) -> Result<Option<String>, String> {
    match run(&["--version"]) {
        Err(RunError::NotFound) => Ok(None),
        Err(error) => Err(format!("`{program} --version`: {error:?}")),
        Ok(out) => version_word(first_line(&out))
            .map(|version| Some(version.to_owned()))
            .ok_or_else(|| format!("`{program} --version` told no version")),
    }
}

/// The first line a command printed, trimmed.
fn first_line(out: &Output) -> &str {
    out.stdout.lines().next().unwrap_or_default().trim()
}

/// `backend`'s section, each command run by `run`.
fn section_with(
    backend: BackendKind,
    run: impl Fn(&[&str]) -> Result<Output, RunError>,
) -> DoctorSection {
    let name = backend.display_name();
    let program = program(backend);
    let mut checks = Vec::new();
    match run(&["--version"]) {
        Err(RunError::NotFound) => {
            checks.push(
                DoctorCheck::new(
                    Health::Info,
                    NOT_INSTALLED,
                    "optional: Leon needs one coding CLI, any",
                )
                // The alternative to "Install with Leon" (DOCTOR-4).
                .fix(format!(
                    "Or install it yourself so that `{program}` is on your PATH"
                )),
            );
            return DoctorSection {
                title: name.to_owned(),
                checks,
            };
        }
        Err(error) => checks.push(DoctorCheck::new(
            Health::Problem,
            INSTALLED,
            format!("`{program} --version`: {error:?}"),
        )),
        Ok(out) => {
            checks.push(version_check(
                "Version",
                first_line(&out),
                checked_with(backend),
            ));
        }
    }
    checks.push(login(backend, &run));
    DoctorSection {
        title: name.to_owned(),
        checks,
    }
}

fn login(backend: BackendKind, run: impl Fn(&[&str]) -> Result<Output, RunError>) -> DoctorCheck {
    type Read = fn(&Output) -> Option<bool>;
    let (args, read, fix): (&[&str], Read, &str) = match backend {
        BackendKind::ClaudeCode => (
            &["auth", "status", "--json"],
            claude_logged_in,
            "Run `claude auth login` in a terminal",
        ),
        BackendKind::Codex => (
            &["login", "status"],
            codex_logged_in,
            "Run `codex login` in a terminal",
        ),
        BackendKind::CopilotCli => (
            &["mcp", "list", "--json"],
            copilot_logged_in,
            "Run `copilot login` in a terminal",
        ),
    };
    match run(args) {
        Ok(out) => match read(&out) {
            Some(true) => DoctorCheck::new(Health::Ok, "Logged in", "yes"),
            Some(false) => DoctorCheck::new(Health::Problem, "Logged in", "no").fix(fix),
            None => DoctorCheck::new(
                Health::Warning,
                "Logged in",
                "could not tell from the CLI's answer",
            )
            .fix(fix),
        },
        Err(error) => DoctorCheck::new(
            Health::Warning,
            "Logged in",
            format!("could not ask: {error:?}"),
        ),
    }
}

/// `claude auth status --json`: `{"loggedIn": bool, …}`.
fn claude_logged_in(out: &Output) -> Option<bool> {
    serde_json::from_str::<Value>(&out.stdout).ok()?["loggedIn"].as_bool()
}

/// `codex login status`: `Logged in using ChatGPT` (on stderr), or a
/// failure.
#[allow(
    clippy::unnecessary_wraps,
    reason = "same signature as the other login readers"
)]
fn codex_logged_in(out: &Output) -> Option<bool> {
    let said = format!("{}{}", out.stdout, out.stderr);
    Some(out.ok && said.trim_start().starts_with("Logged in"))
}

/// What Copilot CLI prints on stderr when it could not check its built-in
/// GitHub server ("timed out checking for …" or "could not check for …").
const COPILOT_UNCHECKED: &str = "the built-in GitHub MCP server, so it is not shown here";

/// `copilot mcp list --json`: Copilot CLI has no login status command, but it
/// lists its built-in `github-mcp-server` (`"source": "builtin"`) only once
/// logged in. Checked on 2026-11-18 with 1.0.113: listed when logged in,
/// absent from an empty home with no token. A server of the user's under that
/// name hides the built-in one, so it tells nothing.
fn copilot_logged_in(out: &Output) -> Option<bool> {
    if !out.ok || out.stderr.contains(COPILOT_UNCHECKED) {
        return None;
    }
    let list = serde_json::from_str::<Value>(&out.stdout).ok()?;
    match list["mcpServers"].as_object()?.get("github-mcp-server") {
        None => Some(false),
        Some(server) => (server["source"].as_str() == Some("builtin")).then_some(true),
    }
}

#[cfg(test)]
mod tests;
