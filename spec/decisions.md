# Decisions

Owned by the maintainer. Agents follow them and never add or change one: they
ask. When a decision changes, it is rewritten with the new date; history stays
in git.

## Decided

**D1 — Models only through the CLIs, on subscriptions.** (2026-11-17)
The app never calls a model API and holds no API key. Small AI tasks (e.g. a
conversation title) also go through a CLI call.
Why: the CLIs run on the user's subscriptions, with no per-call API cost; they
own login, the agent loop and tools.

**D2 — Who owns what.** (2026-11-17)
The maintainer owns `AGENTS.md`, `features.md` and `decisions.md`. Agents own
the code and `architecture.md`, and ask the maintainer for anything the first
three don't settle.

**D3 — Worktrees are created by agents.** (2026-11-17, changed 2026-11-18)
The app doesn't create worktrees. When an agent moves into a worktree, the app
follows (how: P10) and records the base branch and commit. The app never
deletes a worktree.
Changed 2026-11-18, in the maintainer's words: "one flow can edit several
repo, have several PRs, be linked to several issue, have several worktree.
All this should be doable and manageable and follow what the agent are
doing". A conversation is no longer limited to one working directory.

**D4 — Git changes go through agents.** (2026-11-17)
Commit, push, rebase… are asked to the agent in the conversation. The app only
reads git. Later buttons (GIT-6) just send that request as a message.

**D5 — Agents start other agents in new sessions, not as CLI subagents.**
(2026-11-17)
When a planner starts a coder, the coder gets its own CLI conversation, which
the user can open and talk to. All sessions that come from the user's first
message form one conversation in the left pane. CLI subagents still work but
are shown only as counts (CONV-13). How the call works: P15.

**D6 — Prefer the reliable solution.** (2026-11-17)
When two designs work, take the more reliable one: an official CLI over a
hand-written API client, a proven mechanism over a clever one.
Why: the maintainer would rather have something that keeps working than
something slightly faster or more direct (e.g. P7: `gh` over GitHub's API).

**D7 — Supported CLIs: Claude Code, Codex, Copilot CLI.** (2026-11-17)
No Google CLI (Antigravity is not supported; see P11).

**D8 — A left-pane entry is a Flow.** (2026-11-18)
In the maintainer's words: "Let's call an entry in the left pannel a 'Flow'.
Each flow can contain several agent conversation (as it is already the case)
But I also want to be able to start a new conv in an existing flow, which will
lead to a new input box and etc. This new naming/concept can appear in the
leon's UI if needed". Entries above and below written before this use
"conversation" for a flow and "agent session" for a conversation.

**D9 — Answers to the open questions (2026-11-24, changed 2026-12-05).**
In the maintainer's
words: right pane, "current right panel is fine"; talking to the coder
directly, "keep current behavior"; queueing the next message while an
answer runs, "if possible yes" (CONV-19); a notification when an agent asks
a question, "yes" (NOTIF-1); review requests in My issues / PRs, "no";
usage, "keep plan limit and show cost and credit usage when the cli is not
based on a subscription" (USE-1); GitHub review comments, "all good here.
keep current code"; scheduled tasks, "still to define"; theme, "keep this
single theme for now"; command palette or several windows, "no"; resuming
sessions started in a terminal, "no"; Windows, Linux arm64, remote/SSH,
"maybe remote yes" (Windows changed by D12); GitHub Enterprise or several
accounts, "no for now";
the UI word for the CLI choice, "same as today"; manual file editing in the
app, "no"; Claude's plan mode, "no need for the plan permission mode of
claude" (no longer offered in the permission picker).
For Windows, see I55 (2026-12-05).

**D10 — A Project workspace knows several projects and learns from the
flows.** (2026-12-05)
A project whose folder lists other projects, its members, holds what is
known about them, and is where the flows across them are started (PW-1 to
PW-15, USE-2). In the maintainer's words. Its name: "Name it project
Workspace". Its centre: "I am all for the new plan center on learning". What
its first version must show: "the orchestrator agent does not need to parse
EVERY single project to find the right stuff. It should know the project
across repo in the workspace". What it replaces, a coordination repository
kept by hand: "I need this leon project workspace to be a feature that
prevents what I did by automatically doing better". Who else it serves: "a
feature that will benefit user that works on micro services too". How it
should feel: "the project workspace is the CIC of the ship. I am the captain
and my crew is learning". Asked whether to measure before building: "Build
stage 1 now, measure afterwards". Its words are in the glossary: Project
workspace, Member, Map, Lesson, Decision, Profile, Feature note, Record.

**D11 — Leon supports GitLab too.** (2026-12-05)
In the maintainer's words: "I want Leon to support GitLab too. Like login
auto discovering the projects and cloning on demande (project workspace or
simple project) without impacting the github usage". Asked how far it goes:
"Everything at once, merge requests, pipelines and issues included". Asked
whether GitHub gets the same listing and cloning: "Yes: discover and clone
from GitHub the same way, through gh" (HOST-1 to HOST-5, GL-1 to GL-4).

**D12 — Leon runs on Windows too.** (2026-12-05)
PLAT-1 lists Windows with macOS and Linux, in place of D9's "maybe" for
it; Linux arm64 and remote/SSH stay as D9 has them. In the maintainer's
words, once Windows was built: "keep Windows in PLAT-1". How Leon runs
there: architecture.md.

## Accepted on 2026-11-17

Proposals P1–P15, accepted as written by the maintainer on 2026-11-17. Their
ids are kept so references stay valid. Facts checked on 2026-11-17 unless
marked otherwise.

**P1 — UI: GPUI + gpui-component.**
Pin one exact snapshot; GPUI used only in the UI crate; a short local "UI
recipes" doc for agents. The M0 spike must meet the speed targets (architecture.md) on
macOS and Linux, otherwise fall back to Tauri 2.
Why: fastest and lightest option; `gpui-component` (Apache-2.0, 0.10.0) has the
virtual list, markdown, highlighted diff, tree and resizable panes; Zeron and
Waku, apps of the same kind, run on it.
Risk: API churn (official `gpui` crate stuck at 0.2.2; snapshots published as
`gpui-pre` 0.3.13) and coding agents know it poorly.
Alternatives: Tauri 2 (best known by agents, heavier, weak Linux rendering
through WebKitGTK); Iced (no diff view); Slint (no code or diff view); egui
(hard to make look modern).

**P2 — How the app talks to each CLI.**
Claude Code: `stream-json` in and out. Codex: `codex app-server` (JSON-RPC).
Copilot CLI: ACP. Inside the app, one event model shaped like ACP's.
Why: ACP is stable (v1) and native in Copilot CLI; Claude and Codex reach it
only through Node adapters that lag their features; quotas and agent choice
need per-CLI code anyway. Codex marks app-server as experimental; accepted
(see I13).
Alternatives: ACP everywhere through adapters; each CLI's native protocol only.

**P3 — Agents, skills and MCP defined once.** (extended 2026-11-18: generic
files in `~/.agents/`, I15)
The user registers source folders in the plugin layout (`agents/`, `skills/`,
`.mcp.json`, optional `.claude-plugin/plugin.json`). Each CLI reads natively
what it can (skills in `~/.agents/skills`, plugin manifests). The app passes the
chosen agent and the MCP list when a conversation starts. It never writes into
the CLIs' own folders. MCP OAuth: each CLI logs in once per server.
Why: skills and plugin manifests already converge across CLIs; agent formats
and MCP config locations don't.
Alternatives: copy/convert files into each CLI's folders; an app-run MCP
gateway that logs in once for every CLI (more to build).

**P5 — Storage.**
SQLite holds the app's data and a copy of each conversation's events, in the
app's own format. The CLI keeps its transcript for resuming; the app never
parses it.
Why: four private transcript formats would break with every CLI update.

**P6 — git.** Run the `git` command with its machine-readable output.
Why: behaves exactly like the user's git (config, worktrees); no C or large
dependency. Alternatives: `git2` (C library), `gix` (still maturing).

**P7 — GitHub through the `gh` CLI.** (changed 2026-11-17)
Every GitHub read and action runs `gh` with the user's own login (`gh api
graphql` for reads); the app never reads the token. PR badges refresh with one
`gh` call per conversation every 2 minutes.
Why: more reliable (D6): `gh` owns login, hosts and rate limits; no HTTP
library in the app.
Alternative: call GitHub's API directly with the token from `gh auth token`
(one batched request for every badge, but the app owns auth and HTTP).

**P8 — Concurrency.** The core runs on tokio; GPUI stays in the UI crate; they
talk through channels. Why: the core stays independent of the UI framework.

**P9 — Config.** TOML at `~/.config/leon/config.toml` (macOS too), per-project
`.leon/config.toml`. App data in the platform data folder.

**P10 — Tools the app gives agents.** A small local MCP server added to every
agent session: start another agent and message it (P15), rename the
conversation, bind/unbind a PR, tell the app the session moved to a worktree or
another repo (D3).
Why: your workflow uses the Claude desktop app's equivalents
(`set_session_title`, `bind_pr`, `EnterWorktree`). Without it, the app can only
guess title, PR and folder from the CLI's events.

**P11 — No Google CLI.** (changed 2026-11-17)
Antigravity (`agy`) is not supported, nor Gemini CLI (D7).
Why: the maintainer does not want it.

**P12 — Build, don't fork Zeron.**
Zeron (MIT, GPUI, 3.7k ★) covers much of the same scope. Build our own, study
its notes, and reuse MIT/Apache code with attribution where it fits (e.g. the
`claude-codes` crate for Claude's `stream-json` types).

**P13 — Licence:** `AGPL-3.0-only`. (changed 2026-11-18)
In the maintainer's words: "I want an open one, but still avoid someone
stealing my idea which is free and public just make full money outside of
it", then "AGPL-3.0". Anyone who distributes a changed Leon, or offers it as
an online service, must publish their changes under the same licence.

**P14 — Name:** `leon` (binary and config folder).

**P15 — How one agent starts another (FLOW-1, FLOW-2).** (changed 2026-11-25)
The app's local MCP server (P10) gives every agent session two tools:
`start_agent(agent?, prompt, working_directory?)` (without `agent`, the CLI's
own agent, without an agent file) and
`message_agent(session, text)`. Both return at once. When the other session
finishes its answer, the app sends that answer as a new message to the session
that asked. The app records each call (who, to whom, prompt, answer) and draws
the flow from them.
Why: an implementation can run 30+ minutes; waiting inside one tool call would
hit tool-call timeouts (⚠️ not verified per CLI) and keep the caller blocked.
Returning at once works the same on every CLI (it only needs MCP and sending a
message), and the user can talk to the coder in the meantime.
Alternative: the tool waits for the answer, like a subagent call (simpler for
the calling agent, but timeouts and a blocked caller).

## Implementation choices, accepted on 2026-11-17

Made while building v1 where the decisions above were silent, reviewed and
accepted by the maintainer on 2026-11-17 (list in
[docs/how-leon-works.md](../docs/how-leon-works.md#choices-to-review)).

**I1 — How agents reach the app's tools (P10).** Each CLI starts `leon mcp`,
the app's own program as a stdio MCP server, which only relays to a Unix
socket the app listens on (`tools.sock` in the data folder). A second app
finding the socket in use refuses to start.
Why: every CLI supports stdio MCP servers; no HTTP server in the app.

**I2 — Stopping Claude Code.** Stop ends its process; the next message
resumes the CLI session by its id.

**I3 — Copilot CLI.** Started as `copilot --acp --stdio`; the "auto"
permission is `--allow-all-tools`; an agent's instructions go in ACP's system
prompt when Copilot offers it, else before the first message.

**I4 — Going back / editing a message (CONV-7, CONV-8).** Later entries are
dropped and a new CLI session starts with the conversation so far as text.
The same on every CLI, instead of each CLI's own rewind.

**I5 — Titles (NAV-9, D1).** One short CLI call per new conversation:
Claude Code `-p` with `haiku`, Codex `exec` with low effort. Copilot CLI keeps
the first line of the first message.

**I6 — The app's tools run without a prompt.** Claude Code
`--allowedTools mcp__leon`, Codex per-server approval, Copilot CLI
`--allow-tool`. The user's own MCP servers keep their usual prompts.

**I7 — A started agent's settings.** (changed 2026-11-18) An agent started by
another runs on the CLI and model its file's `model` picks (I17); without
one, or with a model no CLI offers, on the caller's CLI, model, effort and
permission. On another CLI than the caller's, the effort stays when that CLI
has it and the permission becomes that CLI's "auto".

**I8 — No notification for answers between agents.** NOTIF-1 fires when an
answer is for the user.

**I9 — Idle CLIs.** A CLI process idle for 10 minutes is stopped and resumed
by its session id on the next message.

**I10 — Source folders per CLI (P3).** (changed 2026-11-18) Claude Code loads
each folder with `--plugin-dir`; Codex and Copilot CLI get the folders'
`.mcp.json` stdio servers, and their skills through the skills bridge (I15).

**I11 — `PATH`.** Read once from the user's login shell and given to every
program the app starts, so an app started from the Finder finds the CLIs.

**I12 — Pending review.** Diff comments waiting to be sent live in the
window only; they are lost when the app quits.

**I13 — Codex app-server.** Kept although Codex marks it experimental (P2).

**I14 — Leon's shared MCP list (TOOLS-1, EXT-2).** Servers added in the Tools
view go to `mcp.json` (the `.mcp.json` shape) in Leon's config folder, owned by
Leon, and reach every CLI's sessions: Claude Code through `--mcp-config`,
Codex through its thread config, Copilot CLI through ACP. Local (stdio)
servers only. Each CLI's own servers are shown read-only and changed in the
CLI. Chosen by the maintainer on 2026-11-17 (P3 unchanged).

**I15 — Generic agent and skill files (EXT-4, EXT-5).** Leon's home for them
is `~/.agents/` (`agents/<name>.md`, `skills/<name>.md`) and a project's
`.agents/`; a skill may also be a `<name>/SKILL.md` folder. Leon also reads
`.claude/agents/` and `.github/agents/`; on a name clash `.agents/` wins.
Leon bridges the files to each CLI: the skills a CLI does not read itself are
copied at each session start into Leon's data folder (`skills/<cli>/…`, never
the CLIs' own folders, P3) and handed over with `--add-dir` (Claude Code),
`skills/extraRoots/set` (Codex), `--plugin-dir` (Copilot CLI). Every CLI
still loads a skill only when the agent needs it; there is no skills field,
an agent names a skill in its text. Chosen by the maintainer on 2026-11-18.

**I16 — An agent's `tools` (EXT-7).** In GitHub's custom-agent words (`read`,
`search`, `edit`, `execute`, `web`, `agent`, `todo`; Claude Code's tool names
understood too). They only take built-in abilities away, mapped per CLI as
`docs/agent-files.md` lists; without `tools` the agent has every tool its CLI
has, and MCP tools are never limited. Chosen by the maintainer on 2026-11-18.

**I17 — An agent's `model` picks the CLI (EXT-6).** The first CLI that offers
it, in an order the user sets in Settings (`[agents] cli_order`, default
Claude Code, Codex, Copilot CLI), for the new-conversation form and for an
agent another agent starts (I7). Chosen by the maintainer on 2026-11-18.

**I18 — Shared instructions (EXT-8).** `~/.agents/AGENTS.md`, read at each
session start, goes to every agent session: Claude Code through
`--append-system-prompt`, Codex before the agent's instructions in
`developerInstructions`, Copilot CLI through `COPILOT_CUSTOM_INSTRUCTIONS_DIRS`
(it then reads the file itself). Project `AGENTS.md` files are left to the
CLIs. Each CLI's own personal file (`~/.claude/CLAUDE.md`,
`~/.codex/AGENTS.md`, `~/.copilot/copilot-instructions.md`) still loads in
that CLI. Chosen by the maintainer on 2026-11-18.

**I19 — A flow's issues and pull requests (CTX-2).** Agents can link issues
and PRs to a flow in Leon, with Leon's `link_github` tool. A flow stores
several: SQLite table `flow_links` (flow, kind, repository, number), in the
order they were linked; the issue a flow was started for became its first
link (migration 10). Chosen by the maintainer on 2026-11-19: "Yes, enable
the fact that agent can link issues in PR in Leon. Yes, you can do the
storage migration to store several issues".

**I20 — Each conversation's folder is saved (CTX-2).** The worktree a
conversation last worked in is kept in SQLite `conversations.folder`
(migration 11), so the right pane shows only the worktrees an agent works
in, also after a restart. Chosen by the maintainer on 2026-11-19, asked
"Save each agent's folder in the store so empty worktrees can be hidden?":
"Yes, save it".

**I21 — Syntax colours in diffs (GIT-2, GIT-3, GH-3).** Tree-sitter, as in
Zed, through gpui-component's highlighter: its `tree-sitter-*` features for
Bash, C, C++, Go, HTML, Java, JavaScript, JSON, Make, Markdown, Python,
Rust, Scala, SQL, TOML, TypeScript and YAML; other files stay plain.
Grammars are built into the app, not downloaded. Chosen by the maintainer
on 2026-11-19, between tree-sitter and syntect: "Tree-sitter, like Zed";
then "just add C/C++, java, scala, make and remove CSS and TSX".

**I22 — Leon fetches a branch diff's base (GIT-3).** The one exception to
D4: when a flow is opened or its Changes, Branch or folder is clicked, each
folder's base (its PR's, else the remote's default branch) is fetched in
the background with `git fetch origin <base>`, at most every five minutes
per folder. Only `origin/<base>` moves: no file, local branch or
`FETCH_HEAD`, no maintenance, no prompt; a failure leaves the diff as it
was. The PR view needs none: it shows GitHub's own diff. Chosen by the
maintainer on 2026-11-19, asked whether Leon should fetch the base when a
branch diff opens: "Yes for background fetch when needed".

**I23 — Claude Code's questions and approvals come to Leon (CONV-9).**
Claude Code runs with `--permission-prompt-tool stdio`: its question tool
(`AskUserQuestion`, which it removes without that flag) and every approval
request (a command, a file change, an MCP tool) reach Leon as a
`control_request`, shown as a card, and the answer goes back as a
`control_response`. Several questions in one call show one after another;
a message typed while a card shows answers it (for an approval: denies it
with that message). Chosen by the maintainer on 2026-11-20, after an agent
could not ask its questions and another's Metabase query was refused by an
approval no one saw: "yes fix the claude questions, this is a very
important feature".

**I24 — Agents keep working when Leon quits.** Each conversation's CLI runs
under a small holder process of Leon's own binary (`leon hold`), in its own
process group, after derby's design: it keeps the CLI's input open, appends
the CLI's output to a file in Leon's data folder and takes Leon's lines on a
socket next to it. Quitting Leon leaves working agents running; reopening it
reconnects to each holder and replays the current turn, so the UI shows each
conversation as it is. Leon's own agent tools do not work while Leon is
closed. Tested 2026-11-20: Claude Code finishes a turn after its input closes,
Codex abandons it, hence the holder. Chosen by the maintainer on 2026-11-20:
"yes for the background thing", "You do not have to copy Derby's setup
exactly. I trust you suggestion".

**I25 — Each project's place is saved (NAV-2).** SQLite `projects.position`
(migration 12; first the order they showed in, by name); dragging a project
rewrites the places, a new project comes last. Asked by the maintainer on
2026-11-20: "allow me to reorder the project, via a nice drag and drop
feature. The project position should be remembered".

**I26 — Leon updates itself from its GitHub releases (DOCTOR-3).** The latest
release is read with `gh api repos/<owner/name>/releases/latest` (P7: no HTTP
library in the app), at launch, once a day and when Doctor runs again. On
macOS, "Update" downloads the `.dmg` with `gh release download`, checks its
SHA-256 against the digest GitHub gives for the asset, mounts it read-only
(`hdiutil`), checks the app's signature (`codesign --verify --deep
--strict`), that its Team ID is the running Leon's, and that Gatekeeper
accepts it as notarized (`spctl --assess`), then puts it in place of the
running app bundle and offers "Restart Leon" (agents keep running, I24).
Linux: the release link only. Not Sparkle (native code Rust cannot call
without `unsafe`, a separate feed, no Linux) nor the `self_update` crate (an
HTTP library, against P7). Each step checked by hand on the v0.4.2 release,
2026-11-23. Proposed in answer to "It would be nice to have a way to see in
doctor that an update is available and event better if the update could be
downloaded and installed directly from Leon"; chosen by the maintainer on
2026-11-23: "Yes, build it".

**I27 — Images in a message (CONV-18).** Each image is saved in Leon's data
folder, `images/<conversation id>/`, when the message is sent, and goes with
the conversation when it is deleted (NAV-8). Each CLI gets it as it takes
images: Claude Code an `image` block with the bytes in base64 in its
stream-json user message (2.1.288, a real run, 2026-11-24); Codex a
`localImage` input with the file's path (`turn/start`, app-server schema of
0.160.0, 2026-11-24); Copilot CLI an ACP `image` content block, base64 data
and its MIME type (ACP v1 schema; Copilot announces `promptCapabilities.image`,
1.0.114). The text keeps "[Image #N]" where each was put. Proposed with
thumbnails; chosen by the maintainer on 2026-11-24: "go without thumbnails
for now".

**I28 — What each CLI said of its plan is saved (DOCTOR-2).** SQLite
`plan_usage` (migration 17): per CLI, its windows as JSON, its credits and
when it said it; Doctor shows it with that time until the CLI says again.
Codex is also asked when Doctor runs, by a short `codex app-server`
(`account/rateLimits/read`, a real run on 0.160.0, 2026-11-24). Proposed as
"keep the last limits Leon saw" and "ask Codex at launch"; chosen by the
maintainer on 2026-11-24: "ok for both (can you show from when the display
usage come from)".

**I29 — The user's editor (GIT-7, SETTINGS-4).** (changed 2026-11-25) Leon
finds VS Code and Zed by their command-line tool on the login shell's `PATH`
(`code`; `zed` or `zeditor`), or on macOS inside their app, and opens a
worktree with a file in it with `code <folder> -g <file>` (1.140.0, its
`--help` on 2026-11-24) or, for Zed, `zed -e <folder> <file>` in one call:
in the window already open, Zed shows the worktree's project (adding it to
the window when missing) and opens the file there (Zed 1.30.2's source,
2026-11-26). Two calls (`zed <folder>`, then `zed <file>`) raced: the file
came before the worktree's project was ready and opened in the main
checkout's. Settings keeps the choice in `ui.editor`; without it, the first
installed. Chosen by the maintainer on 2026-11-24: "Setting, auto-detected";
on 2026-11-25: "Worktree first, then file"; on 2026-11-26: "Just do not open
a new zed folder. in the open window place me in the right worktree and open
the right file".

**I30 — Messages waiting for a busy agent are saved (CONV-19, FLOW-1).**
SQLite `waiting_messages` (migration 19): one row per message waiting for a
conversation's turn to end — the user's queued messages (their pasted
images saved to the images folder when queued, I27) and other agents'
requests and answers, in order — deleted once delivered or removed. At startup each
conversation gets its waiting messages back; one idle by then gets its
first at once. Proposed as "new table for every waiting message" or "agents'
messages only"; chosen by the maintainer on 2026-11-26: "New table, all".

**I31 — Each CLI's models come from the CLI (CONV-4).** At each launch, in
the background, Leon asks Claude Code and Codex which models they offer,
with no turn and no token: Claude Code's `initialize` control request over
stream-json (`--no-session-persistence`; 2.1.332, a real run on 2026-11-26),
Codex app-server's `model/list` (0.160.0, same day). Copilot CLI lists its
models in each session it opens over ACP (`session/new`, 1.0.114, same
day): Leon reads them from its conversations' sessions, since a session
opened only to ask stays in Copilot's history even after `session/close`.
The pickers show each model's own efforts when the CLI lists them. Until a
CLI answers, or when it fails, the list built into Leon shows. Proposed as
"all CLIs, at launch" or "Claude Code only"; chosen by the maintainer on
2026-11-26: "All CLIs, at launch"; for Copilot, after the empty sessions
showed, "From its conversations".

**I32 — A failed conversation stays failed across a restart (NAV-4).**
SQLite `conversations.failed` (migration 20): set when a turn fails, cleared
when the next message is sent; at startup a conversation with it shows
`error`, and so does its flow. Nothing else is read at startup; the
migration marks once, from their transcripts, the conversations saved
before. Proposed first as reading each transcript's end at every start;
chosen by the maintainer on 2026-11-27: "can't we just store the status of
the conversation when it is set the first time? it is important that
startup time remain short and very quick".

**I33 — Who carries on whose work is declared (FLOW-1, FLOW-4).**
`start_agent` takes an optional `continues`: the conversation of the flow
whose work the new one picks up, named the way `message_agent` names one.
Stored with the conversation in SQLite `conversations.continues` (migration
21). Flows from before show no hand-off. Proposed as "declared" by the
starting agent or "guessed from the data" (the worktree a coder and a
reviewer share); chosen by the maintainer on 2026-11-30: "Declared", and for
the diagram, "I want to keep the same dynamic graph option", then "Let's go
with B".

**I34 — A file marked reviewed is saved per tab (GIT-8).** SQLite
`reviewed_files` (migration 22): folder, tab (Changes or Branch), path and a
fingerprint of the file's diff when it was marked. A file shows reviewed
while its diff still has that fingerprint: a new edit changes it, so the
mark goes on its own. Proposed as "kept across restarts" or "until Leon
quits", and "per tab" or "per file, both tabs"; chosen by the maintainer on
2026-12-01: "Kept across restarts", "Per tab".

**I35 — Shortcuts are set in Settings, kept in `config.toml` (QUAL-6).**
Each action's key is changed in Settings, by clicking it and pressing the
new key, and saved under `[shortcuts]` in `config.toml`; a button shows its
key faint after its label where there is room. Proposed as "Settings page"
or "config.toml only", and "faint key in the button" or "tooltip on hover";
chosen by the maintainer on 2026-12-01: "Settings page", "Faint key in the
button".

**I36 — The game reads the window through GPUI's `test-support` feature
(GAME-1).** `Window::render_to_image`, the only way GPUI gives to read
what the window shows, is compiled in only with `test-support`, so the app
enables it on `gpui` and `gpui_platform`. Proposed as "ship it", "drop the
game" or "find another way"; chosen by the maintainer on 2026-12-03: "Yes
ship it. but also investigate if there is other solution. it is important
that the game feature has 0 impact on the performance of Leon, when the
game is not running".

**I37 — GPUI's `gpui-pre` crate is vendored in the repo, with its last
frame made public (GAME-1). Replaces I36.** `vendor/gpui-pre/` holds the
published crate, unchanged but for the accessor to the last rendered frame
(`Window::rendered_scene`), which upstream keeps behind `bench-support`;
`[patch.crates-io]` points Cargo at it. The game builds its ground from that
frame instead of reading pixels through `test-support`, which the app no
longer enables. Proposed as "keep the test-support game", "a full Zed fork"
or "a one-crate copy"; chosen by the maintainer on 2026-12-03: "ok for
keeping it inside leon repo. just document this well. but I feel the
advantage of doing this (perf and portability) is worth the price", "the
last frame seemed the best solution and the cost if it's simply coping a
crate and edit it with only 3 lines, this seems doable".

**I38 — A Project workspace's shared file and its bindings (PW-2, PW-3).**
The members are listed in `.leon/workspace.toml` in the Project workspace's
folder, P9's place for a project's Leon files: versioned, a name, an
optional role and group each, never a path. Which folder a member is on a
machine is kept by Leon on that machine. Proposed as `.leon/workspace.toml`
or `workspace.toml` at the folder's root; a dialog alone or with a
suggestion by folder name; a member as a working directory or only a
repository's root; any folder or a git repository only. Chosen by the
maintainer on 2026-12-04 and 2026-12-05: "`.leon/workspace.toml`: follows
P9, one convention"; "A dialog from the Project's right-click menu"; "A
working directory: a repository's root or a folder inside one, several
possible per repository, with an optional group"; "Any folder can be a
workspace; without git there is simply no diff to review".

**I39 — How the map reaches the agent (PW-9, PW-10, PW-11).** With Leon's
own rules (CTX-3), in the text each adapter already sends at every start of
its CLI: Claude Code `--append-system-prompt`, Codex `developerInstructions`,
Copilot CLI its system prompt when offered, else before the first message
(I3, I18). Claude Code keeps the prompt it recorded on a conversation's
first request across `--resume` until the conversation is compacted, and its
system prompt still applies after compaction (its documentation, CLI
reference and context window pages, read 2026-12-04); what Codex keeps
after compaction, and what a changed text does on `thread/resume`: ⚠️ not
verified. Proposed as a message before the first prompt or each CLI's
system prompt; the maintainer on 2026-12-04: "Find the most efficient way
according to the state of the art right now". CTX-3's sentence about the
folder a conversation was started in: "Leave it; change it only if agents
are seen confused". The budget, his numbers on 2026-12-05: 75 lines in the
Project workspace's folder, 20 in a member's.

**I40 — What a Project workspace knows is one Markdown file per item
(PW-5, PW-6).** At the folder's root, in `projects/`, `lessons/`,
`decisions/`, `features/` and `records/`: a short header (kind, what it is
about, date, source, status), one line that says it all, then the detail;
Leon builds what it gives from those lines. Claude Code's own memory has
this shape: an index, "one line per memory, loaded at session start", and
"one topic file per memory" read "on demand using its standard file tools"
(its documentation, memory page, read 2026-12-04). Asked where what is kept
should live, the maintainer on 2026-12-05: "the absolute best for the
agents. Even if we have to craft one from scratch"; then, shown this shape:
"Yes: one file per item at the folder's root". A profile, chosen: "Summary
(what it is, Called, Owns, Uses), Where things are, Contracts, Uses with
the file where the call is, Build and test, Guides, Learned". A decision
file, chosen: "Title, date, status, context, the decision in your words,
options considered, consequences; named by date and title".

**I41 — Agents note, Leon writes, nothing waits (PW-13, PW-14).** One more
tool on Leon's local MCP server (P10), `remember`, offered to the
conversations of a Project workspace flow only. Leon writes the files
itself and never runs git (D4). Proposed as Leon writing or an agent asked
for each item; noting by the tool alone or with one more CLI call at each
flow's end; lessons waiting for a yes, everything waiting, or nothing.
Chosen by the maintainer on 2026-12-05: "Leon writes and also can be helped
by an agent", that help "starts on your click"; "Agents note with remember
while they work; an end-of-flow pass is added only if they note too
little"; "Nothing waits: all kept at once, with 'Undo'", and for lessons,
told a wrong one is given to every later session until undone: "Keep my
choice: lessons are kept at once, shown in 'Learned' with 'Undo'". Where it
shows: "In the flow's Info tab, under its to-dos, and on the Project
workspace page". Who gets the tool: "Only conversations of a Project
workspace flow".

**I42 — Creating a Project workspace and its baseline (PW-4, PW-7,
PW-8).** Both baselines are a prompt Leon ships, sent as the first message
of an ordinary flow, on a CLI of the user's plan (D1); the agents are
started with `start_agent` (P15). Chosen by the maintainer on 2026-12-05:
"Three steps on its page (folder, members, baseline); Leon creates the
folder's skeleton; no git command"; "Offer both 'Import what exists' and
'Discover the projects'; never started by Leon itself"; ten agents at a
time, his number.

**I43 — The Project workspace's page is whole in its first version
(PW-15).** Proposed as its members and what is known first, with work in
progress and the numbers later; chosen by the maintainer on 2026-12-05:
"The whole page in version 1, with work in progress and numbers over time".
Its look is decided with design.md.

**I44 — A flow's figures, from the menu and from a command (USE-2).**
Proposed as "Copy stats" in a project's right-click menu or a `leon stats`
command; chosen by the maintainer on 2026-12-05: "Both".

**I46 — What the use of a hand-kept workspace changed (PW-6, PW-9, PW-12
to PW-15).** The maintainer's own coordination repository was read
with the history of the work done in it (31 sessions, 22 November to
4 December 2026). Four things followed: what a flow changed is read from
git, whatever the host, pull requests being an extra where there are some;
agents write records from the first version, and the newest are named in
the map; a lesson can be about a skill, and is then added to it; a profile
says where its member runs. Proposed after that review; chosen by the
maintainer on 2026-12-05: "Yes fold all of them in the plan and the
features".

**I47 — GitLab through the `glab` CLI (HOST-1).** As P7 for GitHub: every
GitLab read and action runs `glab` with the user's own login, on any GitLab
it is logged in to; Leon never reads the token. Checked by a real run of
`glab` 1.131.0 on 2026-12-05: `glab auth status`; `glab repo list --member
--output json`; `glab repo clone <repo> [<dir>]`, which uses the protocol
set in `glab`; `glab mr list --output json` (state, draft, conflicts,
source and target branch, labels); `glab mr update --draft` and `--ready`;
`glab mr note`, `glab mr approve`, `glab mr issues`; `glab ci get --output
json` (a branch's pipeline, its status and jobs); a merge request's threads
read with `glab api projects/:id/merge_requests/:iid/discussions`.
The user's merge requests across repositories were listed in the same run
(GitLab's GraphQL through `glab api graphql`, recorded in
`crates/leon-gitlab/fixtures/glab/1.131.0/my-merge-requests.json`).
Resolving a thread: ⚠️ not verified. Chosen by the maintainer on 2026-12-05: "The
same for GitLab: glab owns the login; Doctor shows its state and the
command to run; neither host's CLI is required unless you use that host";
"Any host glab is logged in to (gitlab.com or a company's own): Leon passes
the repository's host, nothing more".

**I48 — Repositories are listed and cloned from their host (HOST-2 to
HOST-4, PW-2, PW-3).** Leon runs the host's own clone: with fetching a
diff's base (I22), the second git command that writes, against D4. A
repository is recognised by its `origin`, and a Project workspace's shared
file keeps each member's repository address and its folder inside it.
`gh repo clone <repository> [<directory>]`, and `gh repo list`, which lists
only the repositories a user or an organization owns (the GitHub CLI's
manual, read 2026-12-05); every repository the user is a member of on
GitHub is listed with `gh api --paginate user/repos?affiliation=owner,
collaborator,organization_member --jq '.[] | {full_name, description}'`,
run with gh 2.106.1 on 2026-12-08. Chosen by the maintainer on 2026-12-05: "Leon
runs the host CLI's clone (glab repo clone, gh repo clone), in a parent
folder you pick, the last one remembered"; for what is listed, "Listing the
projects you are a member of on the host", "Recognising what is already
cloned", and in his words "Show my gitlab projects"; "Leon writes each
member's repository address (read from its origin) and its folder inside
the repository in the shared file; 'not on this machine' then offers
'Clone'".

**I49 — Where GitLab differs in Leon (HOST-5, GL-1 to GL-4).** Chosen by
the maintainer on 2026-12-05. The words: "Each host's own word for the
request ('pull request' on GitHub, 'merge request' on GitLab), one concept
in the code; a host's repositories are called 'repositories' on both". The
tools: "Keep the two names and let them take GitLab references too". My
issues: "Issues assigned to you, grouped by repository, with their labels
and milestone". A branch with no request: "Show the latest pipeline or
checks of a folder's branch when it has no request, on both hosts". Actions
one host alone has: "Also add 'Approve' for GitLab merge requests"; GitHub
keeps its Copilot review, and approving a GitHub pull request was not
asked.

**I50 — Answers after the first build of the Project workspace and GitLab (PW-3, PW-14, USE-2, HOST-3).** Asked on 2026-12-05, once both were built, the maintainer answered. Renaming a member renames its profile: "yes rename it". `leon stats` on Windows, where the release build is a windowed program and prints nothing in a terminal: "doc it", its output is redirected to a file. The two git calls on the core loop when a Project workspace conversation starts outside every member's folder: "leave it". The folder last cloned into, kept in Leon's store (migration 28) and offered as "Into <folder>" or "Another folder…" because GPUI's folder picker cannot open at a given folder: "ok". Adding to a feature note through `remember`: "no", the agent edits its file. The choices made while building: "all fine" (tests against expected values rather than snapshots; "+ Add project" as a menu of three entries; a member's "Clone" registering it as a project; "Remove" for a member; an unreadable shared file shown as a short notice; GitLab issues shown whatever the sprint filter; a GitLab thread not on a line of code kept a thread; `remember` refusing an unknown member, group or skill and a fact about a member with no profile; only the map counted against its 75 lines; the page's numbers read when it opens; at most 200 repositories listed before a search).

**I51 — Which account each host's CLI is logged in as, and "Log in" from
Leon (HOST-1, HOST-2, DOCTOR-1).** Amends I47's "Doctor shows its state and
the command to run": Doctor and the Repositories page show the accounts, and
Leon runs the CLI's own login. In the maintainer's words, on 2026-12-05:
"The login gitlab works but is a bit misterious nothing on the app say which
account iam logged onto and gitlab and github do not seems to mix I want to
be able to login in both. Make this very clear and seemless for the user";
"I did not see a clear Login into gitlab or login into github so only gitlab
was logged in cause of some kind of magic token. So I need to have a
possibility to login into github to have both working on my session".
Chosen, where: "Doctor's GitHub and GitLab sections name each account and
server ("@you on github.com"). The Repositories page shows the same for each
host above its list, with "Log in" for a host you're not logged in to".
Chosen, how: "A "Log in" button runs the host CLI's own browser login. Leon
shows the one-time code, opens the browser, and shows the account once
you're done. For GitLab it asks which server, gitlab.com by default. The CLI
keeps the login and Leon never sees a token", checked first for a run
without a terminal; for a host whose CLI cannot, "Keep the terminal: Leon
shows the command with a Copy button, and updates the account by itself
once you've logged in". Asked, once built, whether the "Host login" lines
(design.md) look right, whether GitLab keeps `glab auth login --web` rather
than `--device` (a code, GitLab 17.9+), whether no "Log out" or account
switch is fine, and whether a whole Doctor run after a login is acceptable:
"yes ok for all".

**I52 — Answers after the answer sheet's first build (CONV-25).** Asked on
2026-12-06 with a recommendation for each, the maintainer answered: "Go with
your recommendations on the 4 decisions". Copilot CLI's own `ask_user` tool:
Copilot is started with it excluded, so its agents ask through Leon's
`ask_questions`. A multi-select question of Claude Code's `AskUserQuestion`:
one choice per click, several only by typing them. Questions still waiting
after the user replies in the message box: they stay until answered or
skipped, as CONV-25 says. Keyboard focus on the sheet's choices and on
buttons: not part of CONV-25; app-wide, if ever.

**I53 — Every item of what is known is read and edited on a page of its
own (PW-20).** Asked by the maintainer on 2026-12-07: "I need to be able to
consult and edit every lesson or else of the workspace". Proposed as every
kind, lessons only, or all but the profiles; listed in the page's "What is
known" or on a page of its own; the line and detail edited, or the whole
file. Chosen by the maintainer on 2026-12-07: "Every kind: lessons,
decisions, feature notes, records, and member profiles"; "A separate
"Known" page per Project workspace, with one section per kind"; "The whole
file, header included"; and, offered as extras, both "Retire" (its status
`retired`, so agents stop getting it) and "Delete" (removes the file, after
a confirmation). Asked once it was built, the same day: no "Retire" on a
profile, "ok"; Retire and Delete refuse a file changed since it was listed,
"keep"; a Learned row whose file was deleted there, "make it disappear";
the `serde_json` advisories cargo-deny reported, "yes update serde_json".

**I54 — Coding CLIs installed and updated by Leon with their official
installers (DOCTOR-4).** A CLI's latest version is its repository's latest
release, read as I26 does with `gh api repos/<owner/name>/releases/latest`,
at launch, once a day and when Doctor runs again: `openai/codex`
(`rust-v0.174.0`), `anthropics/claude-code` (`v2.1.337`),
`github/copilot-cli` (`v1.0.121`), a real run on 2026-12-06. Without the
GitHub CLI logged in, Doctor says it cannot check. The CLIs Leon manages are
kept in `config.toml`, `[clis] managed = ["codex", …]`. On macOS and Linux,
Leon runs a vendor's piped installer with `bash -o pipefail -c`, on the
`PATH` it read from the login shell (I11), so a failed download fails the
install (a plain `curl … | sh` exits 0 when curl fails); an updater that is
a program (`claude update`, `copilot update`, winget) runs directly, as
Doctor runs `--version`. On Windows, a line runs with `powershell
-NoProfile -ExecutionPolicy Bypass -Command`, its output set to UTF-8 (when
its output is piped, PowerShell 5.1 otherwise writes it in the OEM code
page). The installers, read on 2026-12-06:

- Claude Code: installed with `curl -fsSL https://claude.ai/install.sh |
  bash` (Windows: `irm https://claude.ai/install.ps1 | iex`), always under
  the user's home; updated with `claude update` (its `--help`).
- Codex: installed and updated with `CODEX_NON_INTERACTIVE=1` and `curl
  -fsSL https://chatgpt.com/codex/install.sh | sh` (Windows:
  `$env:CODEX_NON_INTERACTIVE=1; irm https://chatgpt.com/codex/install.ps1 |
  iex`, what `codex update` told the maintainer to run on Windows).
- Copilot CLI: installed with `curl -fsSL https://gh.io/copilot-install |
  bash`, updated with `copilot update`; on Windows its installer runs
  `winget install GitHub.Copilot`, so Leon installs and updates it with
  `winget install` and `winget upgrade GitHub.Copilot`, each with
  `--accept-source-agreements --accept-package-agreements
  --disable-interactivity` (winget 1.29's `--help`, 2026-12-06; the CLI
  lines ⚠️ not verified by a run).

After an install or an update, Leon reads `PATH` again, so a CLI installed
in a new folder is found: from the login shell (I11) on macOS and Linux; on
Windows, the `PATH` Leon started with, then each folder it lacks of the
machine's and the user's `Path`, read through PowerShell
(`[Environment]::GetEnvironmentVariable('Path', 'Machine')`, then `'User'`;
a real run, 2026-12-06) (I66).
Then it reads the CLI's version (I65). Conversations keep running during
an update; on Windows, where a running program cannot be replaced, whether
`claude update`, Codex's `install.ps1` or `winget upgrade` cope with a CLI
an open conversation holds is ⚠️ not verified. What `winget upgrade` exits
with when there is nothing to upgrade is ⚠️ not verified; an update that
leaves the version as it was says another install may come first on
`PATH`, or the updater may not offer the latest release yet. Asked by the
maintainer on 2026-12-06: "Leon should alert and help update the clis",
then "I want
leon to install it's own CLIs so that he can manage easly. If this option is
not chosen by the user then let his auto update juste detect it and tell
him"; chosen the same day: "Leon runs the vendor's official installer",
"In Doctor, per CLI", an "Update" button rather than updating as soon
as a newer version is found, reading the Windows `Path` "through
PowerShell", and the winget agreement flags. How the lines run on each
system was then left to the lead ("I must go make every choices and take
your recommendation", 2026-12-06), after a review found that a piped
installer's failed download passed as an install.

**I55 — Leon builds and runs on Windows (PLAT-1). Changes D9's "maybe" for
Windows.** The same app as on macOS and Linux, built for
`x86_64-pc-windows-msvc` and released as `leon.exe` in a zip. What differs
there (finding the CLIs through `PATH` and `PATHEXT`, hidden console
windows, a process tree ended with `taskkill /T`, named pipes, I56) is in
architecture.md. Asked by the maintainer on 2026-12-04: "See this repo can
we make a build for windows?"; on 2026-12-05, once it was built: "keep
Windows in PLAT-1". Left to the lead, not chosen by the maintainer:
`leon.exe` carries the C runtime (`+crt-static`, `.cargo/config.toml`), so
it starts on a Windows without the Visual C++ Redistributable; its icon is
embedded at build time by the `embed-resource` crate (MIT, a build
dependency of `crates/leon` only). Leon's log is upstream's
(`logs/leon.log` in the data folder, SETTINGS-6); a Windows release has no
console, so its warnings, errors and panics go to that file too. I55 to I58
were written on 2026-12-08, when a review found these choices unrecorded
and the maintainer said: "fix every findings with commits".

**I56 — On Windows, Leon's processes talk over named pipes (P10, I24).**
The app tools' bridge and the app, and Leon and a conversation's holder,
use a named pipe where macOS and Linux use a Unix socket
(`leon_core::ipc`). Chosen by the maintainer on 2026-12-04: "Go with option
1, named pipes, I'll record the decision". Left to the lead:
- Each listener's pipe has a fresh name, `\\.\pipe\leon-` and 128 random
  bits from the `getrandom` crate (MIT or Apache-2.0, already in the tree
  through GPUI, a direct dependency of `leon-core` on Windows only). The
  name is written in a file at the socket's path, so the paths Leon uses
  stay the same on every system.
- Only this machine's processes may connect, and a listener may only
  identify a client, never act as it. The pipe keeps Windows' default
  security, so another account can open it read-only; it cannot send a
  line, and a client that sends none within a few seconds is dropped
  (`ipc::FIRST_LINE`), so it cannot keep the pipe's instances taken. A Leon
  from before this rule never greets a holder: a holder of this build drops
  it after those seconds. Its turn's answer is still read from the holder's
  files and its CLI is not ended, but Stop and the next message fail until
  a Leon of this build connects.
- Accepted risk, named by the `shortcut:` in `ipc/windows.rs`: after a
  holder crashes, its file still names the pipe, and a pipe another account
  creates under that name counts as the holder, so Leon would send it that
  conversation's lines. Ruling it out means checking the pipe server's
  owner, which needs the `windows-sys` crate and unsafe code: not done
  until that is decided.

**I57 — One Leon per data folder, on every system.** At start Leon takes an
OS lock on `instance.lock` in its data folder, and a second instance stops
with "another Leon instance is already running". The file stays after Leon
quits; its lock goes with the process. Left to the lead, for Windows: a
second Leon would otherwise write a new pipe name over the first one's
(I56) and recover the same holders. It applies on macOS and Linux too,
where a second instance already failed, later, on the tools socket in use.

**I58 — GPUI's `gpui-pre-macos` crate is vendored in the repo, a
confirmation's keyboard focus starting on Cancel (NAV-2, NAV-8).**
`vendor/gpui-pre-macos/` holds the published 0.3.15 crate (Apache-2.0),
unchanged but for two lines changed and one added in `fn prompt`
(`src/window.rs`, marked `LEON PATCH`): the system dialog's focus starts on
Cancel when it has one, so Space, with macOS's keyboard navigation on, no
longer presses "Delete". `[patch.crates-io]` points Cargo at it, as for
`gpui-pre` (I37), and the workspace excludes it; `LEON.md` there says what
changed and how to upgrade it with `gpui-pre`. Asked by the maintainer on
2026-12-05: "Ok fix the macOS dialog and save the stop hold, then build it
so I can try". Left to the lead: vendoring the crate as the way to fix it,
since upstream's `prompt` focuses the last button that is not Cancel
whatever their order.

**I60 — A line given from a Project workspace's files is cut at 200
characters (PW-11).** The map and a member's view cut each line built from
the files (a member's line, a lesson, a record, a profile's line; in the
group form each member's entry) at 200 characters and say how many were
cut with what was left out; Leon's own sentences stay whole. Asked by the
maintainer on 2026-12-08: "fix every findings with commits". The review
left the length to him; the option taken is the review's recommendation,
200 characters.

**I61 — A project added that is a Project workspace says so at once
(PW-3).** When a project the user adds turns out to be a Project
workspace, the notice names it, says how many lessons its agents are
given and which members were bound to which folders; members are still
bound without asking, and a project read at start says nothing. Asked by
the maintainer on 2026-12-08: "fix every findings with commits". The
review offered this notice or no binding by origin until the page was
opened once; the option taken is the review's recommendation, the notice.
It uses the existing flash, since `spec/design.md` has no notice that
stays until dismissed.

**I63 — GitLab is read by a crate of its own, `leon-gitlab`, beside
`leon-github` behind the same port (HOST-1, D11, I47).** Asked by the
maintainer on 2026-12-04: "Also I want Leon to support GitLab too. Like
login auto discovering the projects and cloning on demande (project
workspace or simple project) without impacting the github usage"; on
2026-12-05, on the lead's list of choices: "6 all fine". Left to the lead:
GitLab's adapter is the crate `leon-gitlab`, beside `leon-github`, and
implements the same `GitHub` port, so GitHub's code stays as it was and
each host keeps its CLI's flags, login and parsing in its own adapter. It
depends only on `leon-core`, `leon-domain` and `serde_json`, already in the
tree. Recorded on 2026-12-08, when a review found the crate built without a
record and the maintainer said: "fix every findings with commits".

**I64 — A host's logins in Doctor and in placing folders (HOST-1,
DOCTOR-1).** Two choices a review of the hosts left to the maintainer on
2026-12-08, who said: "fix every findings with commits"; the review's
recommended option was taken for each. A server `glab` keeps a login for
stays GitLab's when that login is refused: its folders' reads fail with
`glab`'s own words and Doctor shows the refused login as a problem, rather
than the merge request vanishing; my lists read only the servers whose
login works. A GitHub login on a server other than github.com, which Leon
never reads, is only said in Doctor, never a warning.

**I65 — An install of a coding CLI counts as done only when the CLI is
then found (DOCTOR-4).** After an install, as after an update, Leon reads
the CLI's version once `PATH` is read again; a CLI not found then makes the
install fail with "installed, but <CLI> is not found on PATH", and Leon
does not manage it. A review on 2026-12-08 found that an install was judged
by its exit code alone, while a piped PowerShell script exits 0 when the
command it runs fails. Decided on 2026-12-08 under the maintainer's "fix
every findings with commits": the option taken was the review's
recommendation.

**I66 — On Windows, `PATH` read again keeps what Leon started with
(DOCTOR-4, I54).** After an install or update, the `PATH` Leon inherited
at launch comes first, then each folder of the registry's machine and user
`Path` it lacks (compared ignoring case): a folder only a developer shell
or a virtual environment added stays found, ahead of the system's, and a
newly installed CLI's folder is found too. A review on 2026-12-08 found
such folders were lost until Leon restarted; a second review the same day
found them pushed behind the system's, so agents ran the system's `python`
or `node`. Decided on 2026-12-08 under the maintainer's "fix every
findings with commits": the option taken was the reviews' recommendation.

**I67 — Only a coding CLI not found is not installed (DOCTOR-4).** A CLI
found whose `--version` fails, times out or tells no version gets no
install or update row in Doctor, only its "Installed" problem, so Leon
never offers to install a second copy beside a broken one; a row showing
what Leon's own install or update just said stays, so that message is
not lost. A review on
2026-12-08 found such a CLI offered "Install with Leon". Decided on
2026-12-08 under the maintainer's "fix every findings with commits": the
option taken was the review's recommendation.
