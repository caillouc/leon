# Instructions for AI agents

Leon (working name) is an open-source native desktop app, in Rust, to run many
coding-agent conversations across many repositories, on top of the coding CLIs
(Claude Code, Codex, Copilot CLI).

**Phase: v1 built, under review** (2026-11-17). Milestones:
[spec/features.md](spec/features.md#milestones-proposal).

## Who owns what

| File | Owner | Agents |
|---|---|---|
| `AGENTS.md` | Maintainer | Follow it |
| [spec/features.md](spec/features.md) — what the app does | Maintainer | Read it; add or update a feature only when the maintainer explicitly asks for it |
| [spec/decisions.md](spec/decisions.md) — technical and product choices | Maintainer | Read it; record a decision only when the maintainer states it, in their words, never one of your own |
| [spec/architecture.md](spec/architecture.md) — how the code is organised | Agents | Keep it true to the code, within decisions.md |
| [spec/design.md](spec/design.md) — how the app looks | Agents | Follow it for every UI change; keep it true to the code; a new colour, size, shape or component is asked first |
| Code, tests, CI | Agents | |

## Hard rules

1. **Build only what features.md lists, the simplest way that does the job.**
   No extra feature, setting, button or option; no complex mechanism when a
   simple one works. If something seems missing, ask.
2. **Never decide what decisions.md doesn't cover**: a structural dependency, a
   file or storage format, a process, a new pattern or crate. Ask, with the
   options and your recommendation.
3. **Follow the conventions below.**
4. **Meet the speed targets** in architecture.md (Zed is the reference).
   Nothing blocks the UI thread.
5. **Never duplicate code.** Reuse or extend what exists; merge the copies you
   meet in the code you touch.
6. **Design for different developers.** Keep personal and team conventions out
   of code, defaults and test data. A feature must serve Leon's purpose of
   managing coding-agent conversations across repositories. If it only makes
   sense for one setup, identify the shared need with the maintainer first.
7. **Verify, don't infer.** A fact about an external tool (CLI flag, file path,
   protocol field) comes from its docs or a real run, with the date. Otherwise
   write `⚠️ not verified`.
8. **Safety.** Tests never touch a real repository, the network or a real
   account. No secrets or personal data in code, fixtures or logs.
9. **Prefer the reliable solution** (D6): an official CLI over a hand-written
   API client, a proven mechanism over a clever one.

When blocked — unclear feature, missing decision, two readings that lead to
different code — stop and ask: the question, the options, your recommendation.

## The smallest complete change (Ponytail)

Apply these rules when planning, coding and reviewing, even without the
Ponytail skill installed. When delegating, give each agent the feature IDs
and affected paths and ask it to read this file.

1. **Trace the behaviour first.** Identify the developer's goal and any
   provider-specific needs. Trace the closest workflow through its callers,
   UI, core, adapters, storage, tests and fixtures as applicable. Check which
   backends, repository hosts and platforms offer the same capability and
   what must keep working without the new integration.
2. **Extend the existing workflow.** Share common rules in the domain or core
   and reuse the same UI and intents where the behaviour matches. Keep CLI
   flags, authentication and response parsing in the adapter. Share only the
   fields and actions with the same meaning. Never copy a screen or workflow
   for a second provider or force it to support an action it lacks.
3. **Resolve gaps explicitly.** Cover every applicable integration in the
   approved scope. If an equivalent capability would be missing elsewhere and
   the spec is silent, raise the gap with a recommendation before committing
   to a provider-only design. Never silently expand scope or drop support.
4. **Keep it small.** Prefer existing code, then the standard library or
   platform, then an installed dependency. Make the smallest readable change
   that covers all affected callers. Keep a single case simple. Extract a
   shared abstraction only when concrete uses share a rule. Skip frameworks,
   wrappers, settings and dependencies for hypothetical providers.
   Preserve validation, error handling, accessibility and saved data.

**Example for future work.** A request for GitLab repository discovery must
also consider GitHub. If discovery is approved for both, share the selection
and registration steps and isolate how each host lists repositories. A Leon
Project remains a local folder that developers can add without either service.
This example grants no approval to build discovery or change other features.

## Conventions

### Structure

- Layers and crates: [spec/architecture.md](spec/architecture.md). Dependencies
  point one way; CI checks it.
- Every outside system (CLIs, git, GitHub, file watcher, clock, storage) sits
  behind a trait owned by the core. Tests use fakes.
- The UI holds no logic: it renders state and sends intents.
- One responsibility per module. Guideline: file ≤ 400 lines, function ≤ 50.
- No dead code, no commented-out code, no `TODO` without an issue link.

### Rust

- Edition 2024, toolchain pinned in `rust-toolchain.toml`, default `rustfmt`.
- Clippy `-D warnings` with `all` + `pedantic`; outside tests, `unwrap_used`,
  `expect_used`, `panic`, `todo`, `dbg_macro`, `print_stdout`, `print_stderr`
  are denied.
- `#![forbid(unsafe_code)]` in every crate.
- Errors: `thiserror` per crate, `anyhow` only in the binary. Errors say which
  conversation or command failed. Never ignore a `Result`.
- Logging: `tracing`, structured. Prompts, messages and diffs never above
  `debug`; secrets never.
- Newtype ids, enums for states, exhaustive `match` on our own enums.
- Anything persisted or read from outside is versioned and tested on fixtures.
  Unknown fields from a CLI are ignored, never a crash.
- A new crate is justified in the PR (why, maintenance, licence, size); a
  structural one needs a decision. `cargo-deny` runs in CI.

### Tests

| What | How |
|---|---|
| Domain logic | Table-driven unit tests |
| CLI adapters | Replay real CLI output recorded in `fixtures/<cli>/<cli-version>/`, snapshot with `insta`; scrubbed of personal data |
| Real CLIs | Opt-in contract tests, not in default CI |
| git | Temporary repos created by the test |
| GitHub | Recorded HTTP responses |
| UI | View-model tests, no rendering |
| Performance | Benchmarks on hot paths, checked against the targets |

A bug fix starts with a test that fails.

### Git and PRs

- Default branch `main`. Branches: short kebab-case slug, no ticket id.
- Commits: Conventional Commits, `type(scope): summary #<issue>`.
- PR body: **Why** / **What**, feature IDs, behaviour changes. CI green on macOS
  and Linux.

## Definition of done

- Cites the feature ID(s) it implements.
- Tests added; a bug fix has a test that failed before.
- For shared behaviour, test the common rule and each affected adapter's
  differences with fakes or fixtures. Check that existing workflows still
  work when the new integration is unavailable.
- In the PR or handoff, briefly name what was reused, which integrations were
  checked, and any intentional differences or gaps. Justify new abstractions
  with the concrete cases they serve.
- `cargo xtask ci` passes (fmt, clippy, tests, layer check, cargo-deny).
- architecture.md updated if the structure changed.
- design.md followed, and updated if the look changed.
- The report lists questions for the maintainer and anything not verified.

## Glossary

One word per concept, in code, UI and docs. A new concept: ask to add it here.

| Term | Meaning |
|---|---|
| Project | A folder registered in the app, usually a git repo. Groups flows. |
| Flow | One left-pane item: the conversations the user started in it, every conversation an agent started from them, and who started which, with the prompts sent and the answers returned (its diagram). In code: `Flow`. |
| Conversation | One agent's own CLI conversation in a flow (its id, its transcript, one working directory at a time), started by the user or by another agent. In code: `Conversation`. |
| Turn | One user message and everything the agent does until it waits again. |
| Backend | A coding CLI the app drives (`claude`, `codex`, `copilot`). Not an agent's *tool*. |
| Agent | A named definition (markdown + frontmatter) the user talks to directly. |
| Subagent | An agent the CLI itself runs inside a conversation. Shown only as counts. |
| Pending review | Diff comments collected before being sent as one message. |
| Skill | A folder with a `SKILL.md` (Agent Skills standard). |
| Tool | What an agent calls in a turn: a CLI built-in or an MCP tool. |
| Working directory | Where a conversation's CLI runs: the main checkout or a worktree. |
| Base | Branch and commit a flow's branch started from. |
| Status | `idle`, `running`, `needs_input`, `error`. |
| To-do | A later step for the user, kept per flow, often waiting for something (a deploy, a review, an answer); added by the user or an agent. Not an agent's plan. In code: `Todo`. |
| Project workspace | A project whose folder lists other projects, holds what is known about them and is where the flows across them are started. |
| Member | A project a Project workspace lists: a working directory, a repository's root or a folder inside one. |
| Map | The short text Leon gives an agent started from a Project workspace: its members, what each is called, owns and uses, and the lessons. |
| Lesson | A rule learned from work in a Project workspace, given to later agents. |
| Decision | A choice the user made in a flow of a Project workspace, kept with its options, in the user's words. |
| Profile | What a member is and how to work in it, kept in the Project workspace. |
| Feature note | How one feature runs across members, kept in the Project workspace. |
| Record | What one flow of a Project workspace did, dated. |
| Host | The service a repository lives on: GitHub or GitLab. |
| Pull request, merge request | One concept, a change proposed for a branch, under each host's own word on screen: "pull request" on GitHub, "merge request" on GitLab. In code: `PullRequest`. |
