# Leon

One native window to run many coding agents across many repositories, on
top of the coding CLIs you already use: Claude Code, Codex and Copilot CLI.

A conversation with an agent, and the flow's pull requests, issues and
to-dos on the right:

![A planner's conversation in Leon: its summary of two pull requests in a table, your question and its answer with code; on the right, the flow's pull requests, issues and to-dos (sample data)](docs/conversation.png)

The same flow as a diagram: who started whom, and what they sent each other:

![The flow's diagram: you talk to a planner, which has a second planner check its plan and starts two coders, each handing off to its reviewer; you also talk to Claude Code directly (sample data)](docs/flow.png)

## What it does

- **Flows**: one piece of work per flow, grouped by project. Each says what
  it needs from you: working, waiting for your answer, done.
- **Agents working together**: an agent can start others (a coder, a
  reviewer) and hear back from them. Talk to any of them directly; the
  diagram shows the whole team.
- **Your CLIs, your logins**: each conversation runs in the official CLI you
  pick, with its model, effort and permission mode. Leon never calls a model
  API itself and keeps everything on your machine.
- **Changes and reviews**: each flow's uncommitted changes and branch diff,
  with comments on lines sent to the agent as one review.
- **GitHub**: the flow's pull requests and issues, your issues and open pull
  requests, checks, review threads and comments, through `gh`.
- **To-dos**: later steps for you, added by you or an agent ("once deployed →
  run the backfill"), per flow and on one page.
- **Your own agents and skills**: read from the usual folders (`~/.agents/`,
  `~/.claude/`, the project's), the same for every CLI.
- **Doctor**: checks your setup, shows each CLI's usage limits, and tells you
  when a new Leon is out.

How it works, in plain language: [docs/how-leon-works.md](docs/how-leon-works.md).
Every feature in detail: [spec/features.md](spec/features.md).

## Install

Download the latest release from
[GitHub Releases](https://github.com/caillouc/leon/releases): a `.dmg` for
macOS (Apple Silicon), the Linux binary or the Windows one (`leon.exe` in a
zip, not signed).

Leon also needs `git` and at least one of the coding CLIs, installed and
logged in: `claude`, `codex` or `copilot`. For repositories on GitHub it uses
the GitHub CLI `gh`, and for those on GitLab (gitlab.com or a company's own)
the GitLab CLI `glab`, each logged in; neither is needed unless one of your
projects is on its host. The Doctor (bottom left in the app) checks all of
this and says what to fix.

## Build from source

You need [rustup](https://rustup.rs); the toolchain version is pinned in
`rust-toolchain.toml` and installed on first build.

As a Mac app (Leon.app with its icon, in /Applications):

```bash
cargo xtask bundle --install
```

Without `--install` it only builds `target/release/Leon.app`.

macOS asks Leon for access to folders such as Documents and Downloads. With
the default ad-hoc signature it asks again after every rebuild. To keep the
answer, sign with a certificate; the bundle step picks the first it finds in
your keychain:

1. **An Apple developer account** (preferred): Xcode → Settings → Accounts →
   your account → Manage Certificates… → + → *Developer ID Application* (or
   *Apple Development*).
2. **Without one**: Keychain Access → Keychain Access menu → Certificate
   Assistant → Create a Certificate…, name **Leon Local**, identity type
   *Self Signed Root*, certificate type *Code Signing*.

`LEON_SIGN_IDENTITY` names another one.

While working on Leon itself:

```bash
cargo run
```

Only one Leon runs at a time: quit the other one first.

Linux also needs the windowing and font libraries listed in
`.github/workflows/ci.yml`.

## Flow stats

`leon stats`, run in a project's folder, prints one tab-separated line per
flow of that project, the same text as "Copy stats" in the project's menu.
On Windows the release build is a windowed program and prints nothing in a
terminal: redirect its output to a file.

```bash
leon stats > stats.tsv
```

## Release

Pushing a version tag publishes a GitHub release
(`.github/workflows/release.yml`): a `.dmg` for macOS (Apple Silicon), signed
with a Developer ID and notarized by Apple, the Linux binary and the Windows
one (`leon.exe` in a zip, not signed), built side by side and published
together. Each push to `main` keeps their built
dependencies (`.github/workflows/release-cache.yml`), so a release compiles
only Leon's own crates.

Before tagging, add the version's section to `CHANGELOG.md` (`## v0.1.0`):
what changed for users, about six bullets of one short line each, never
wrapped (GitHub shows each newline as a line break). It becomes the
release's notes; without it the release stops before building.

```bash
git tag v0.1.0
```

```bash
git push origin v0.1.0
```

The workflow needs these repository secrets: `MACOS_CERTIFICATE_P12` (the
Developer ID certificate and key, exported as `.p12`, in base64),
`MACOS_CERTIFICATE_PASSWORD`, and an App Store Connect API key for
notarization: `NOTARY_KEY` (the `.p8` file's text), `NOTARY_KEY_ID`,
`NOTARY_ISSUER_ID`.

The same build on your Mac, with the key's path in `LEON_NOTARY_KEY` and
its ids in `LEON_NOTARY_KEY_ID` and `LEON_NOTARY_ISSUER`:

```bash
cargo xtask release
```

## Checks

```bash
cargo xtask ci
```

Runs formatting, clippy (warnings are errors), tests, the crate layer check and
`cargo-deny` (`cargo install --locked cargo-deny`).

## Where things live

| Path | What |
|---|---|
| `docs/how-leon-works.md` | How Leon works, in plain language, and the choices to review. |
| `docs/agent-files.md` | How Leon reads agent and skill files (`~/.agents/`) and hands them to each CLI. |
| `spec/` | Features, decisions, architecture. Read before changing anything. |
| `AGENTS.md` | Rules for anyone (human or AI) writing code here. |
| `crates/` | The app, split by layer (see `spec/architecture.md`). |
| `docs/ui-recipes.md` | GPUI patterns to copy. |
| `xtask/` | `cargo xtask ci` and the layer check. |

## Files Leon uses

- Settings: `~/.config/leon/config.toml` (or `$XDG_CONFIG_HOME/leon/`):

  ```toml
  version = 1

  [defaults]            # prefilled for a new flow
  backend = "claude"    # claude, codex, copilot
  permission = "auto"

  [diff]
  fold = ["glob:**/*.lock", "re:^generated/"]   # files folded in diffs

  [sources]
  folders = ["~/my-agent-kit"]   # agents/, skills/, commands/, .mcp.json
  ```

  Settings (bottom left in the app) edits this file for you and keeps your
  comments.

- Agents, skills and commands are also read from the usual folders:
  `~/.agents/`, `~/.claude/`, and the project's `.agents/`, `.claude/`,
  `.github/`.
- A Project workspace's folder: `.leon/workspace.toml`, its name and its
  members (each a name, a role, a group, its repository's address and its
  folder inside it), and what is known about them, one Markdown file per
  item in `projects/`, `lessons/`, `decisions/`, `features/` and
  `records/`. Meant to be versioned and shared; it never holds a path of
  your machine.
- App data: `~/Library/Application Support/leon/` on macOS,
  `~/.local/share/leon/` on Linux, `%APPDATA%\leon\` on Windows: the flows
  (`state.db`) and the socket agents use to reach Leon's tools (`tools.sock`;
  on Windows a file naming its named pipe).

## Licence

[GNU AGPL-3.0](LICENSE): free to use, study, change and share. Anyone who
distributes a changed Leon, or offers it as an online service, must publish
their changes under the same licence.
