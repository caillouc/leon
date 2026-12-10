# Architecture

How the code is organised. Owned by agents; must follow
[decisions.md](decisions.md). Follows D1–D5 and P1–P15
(accepted 2026-11-17).

## Processes

- One app process: UI thread (GPUI, P1), core on tokio (P8), and the app
  tools' MCP server (P10) listening at `tools.sock` in the data folder (on
  Unix the folder is set to mode 0700 at each start). The app first takes
  an exclusive file lock on `instance.lock` in its data folder, before
  opening SQLite or recovering conversations; a second Leon finding it
  locked stops. The OS releases the lock when the process exits, even
  after a crash.
- Leon's processes reach each other through `leon_core::ipc`, one listener
  per path: on Unix the socket at that path (the 0700 data folder keeps
  other users out; a socket in use refuses a second listener); on Windows
  the file at that path names the listener's named pipe, a fresh random
  `\\.\pipe\leon-<128 random bits>` per listener, written whole once the
  pipe exists (written aside, then moved in place), over whatever the file
  named before. Connecting reads the file; a missing file, or a pipe gone,
  is nothing listening. Local clients only, clients identify themselves
  but cannot be impersonated, Windows' default pipe security (only the
  user and administrators can write), no half-close. ⚠️ Pipe names are
  listable by every account while in use, but a name is never used again,
  so none can be taken ahead of Leon. A file outlives its pipe, though
  (`tools.sock` after Leon quits, a holder's `sock` after a crash), and
  another account may then create a pipe of that name: a new listener
  ignores it, but reconnecting to a crashed holder trusts it (checking the
  pipe server's owner needs unsafe Windows calls: not decided).
- Each CLI starts `leon mcp` (the app's own binary) as a stdio MCP server; that
  bridge only pipes bytes between its stdio and the socket, after one line
  naming its conversation (`LEON_SESSION`, `LEON_SOCKET` in its environment)
  and, for a conversation of a Project workspace flow, saying it is offered
  `remember` (`LEON_REMEMBER=1`, `"remember": true`, PW-13): the tool list
  is the caller's, and `remember` is an unknown tool elsewhere.
  When its input ends it closes its side and waits for Leon's last answers;
  on Windows, with no half-close, it ends at once.
- One CLI process per conversation, under its **holder** (I24): `leon hold
  <data>/runs/<conversation> -- <cli> <args…>`, the app's own
  binary, in its own process group (on Windows with no console window
  either) so it outlives the app (`leon-backends`: `holder.rs`
  runs in the holder, `conn.rs` is the app's side; a deleted conversation's
  holder is stopped and its folder removed, `conn::discard`, and its Claude
  Code session files go, `sessions.rs`, and its images, `images.rs`). The
  images of a message (CONV-18, I27) are saved by `Backends::save_image` in
  `<data>/images/<conversation>/` when it is sent, then each adapter gives
  them to its CLI (base64 for Claude Code and Copilot CLI, the path for
  Codex); the message box holds them meanwhile (`leon-ui/src/attach.rs`).
  The holder keeps the
  CLI's stdin open, appends its stdout to `out` and stderr to `err`, takes
  the app's lines at `sock` (first `!leon` at once, else the connection
  is dropped after `ipc::FIRST_LINE`; `>line` to stdin, `!stop`; on Windows a stop
  ends the CLI's process tree, `%SystemRoot%\System32\taskkill.exe /PID
  <pid> /T /F`, never one found on `PATH`, since an npm
  `.cmd` runs `node` under `cmd.exe`: a `.cmd` CLI's grandchild ended, run
  2026-12-04, `conn::tests::stopping_a_cmd_cli_ends_what_it_started`), and
  writes `exit` once the CLI has ended and its
  output is whole; a CLI that cannot start leaves why in `err` and `exit`
  at once (on Windows, an npm `.cmd` given Claude Code's multi-line
  instructions: "installed with npm, it can't start conversations…", the
  same words as the Doctor's warning on that install, both from
  `process::NPM_CMD`). The app
  reads `out` as it grows (every 30 ms when quiet) and writes through the
  socket. It also keeps two marks there: `busy` while a turn runs (set on a
  message, cleared on its end) and `turn`, the offset in `out` where that
  turn began. When the app's last connection goes and no turn runs, the
  holder ends the CLI and itself, so only working agents outlive the app.
  At start, the core asks for the conversations with a folder in `runs`,
  reconnects to each live holder, and for a busy one truncates the transcript
  to the message that started the turn and replays `out` from `turn`, marked
  working. A socket path must stay under the Unix limit (104 bytes on
  macOS): `runs` sits in the data folder for that; a Windows pipe name has
  room (256 characters: `CreateNamedPipe`, Microsoft Learn, read
  2026-12-04). Without holders (tests),
  the CLI is the app's own child, on pipes. A CLI crash sets that
  conversation to `error`; it never takes the app down.
- `leon stats`, run in a project's folder (the innermost project holding
  it, `Project::holding`), prints that project's flow stats (USE-2) on
  stdout: `leon_core::project_stats` over the store, a Project workspace's
  shared file and git (its members visited), the text "Copy stats"
  copies. It opens the database beside a running Leon: in WAL mode SQLite
  lets it read while Leon writes, and rusqlite waits up to 5 s on a lock
  (`sqlite3_busy_timeout(db, 5000)` in rusqlite 0.43's
  `inner_connection.rs`, read 2026-12-05). On Windows the release build
  is a windowed program (`windows_subsystem = "windows"`) and prints
  nothing in a terminal: its output is redirected to a file (`leon stats >
  stats.tsv`), as the README says (I50).
- `git`, `gh` and `glab` spawned per query (P6, P7, I47). GitHub goes
  through the `gh` CLI and GitLab through `glab`, not direct HTTPS calls
  (P7, D6).
- Every adapter that starts a program gets the user's login-shell `PATH` from
  the binary (`leon_core::ports::SearchPath`, `crates/leon/src/path.rs`),
  read on first use and again after a CLI's install or update
  (`Ports::reread_path`): an app started from the Finder inherits a `PATH`
  without `/opt/homebrew/bin`. On Windows an app gets the user's whole
  `PATH`: none is read at launch; after an install or update the machine's
  then the user's `Path` are read through PowerShell, its output in UTF-8
  (`programs::POWERSHELL_UTF8`), and each of their folders the `PATH` Leon
  started with lacks follows that `PATH`, so the launch environment's own
  folders (a developer shell's, a virtual environment's) keep their place
  ahead and a newly installed CLI is still found (I54). Programs start
  through `leon_core::programs`: found on that `PATH` (with `PATHEXT` on
  Windows, where npm installs a CLI as a `.cmd` next to a shell script:
  npm 11.16.0, 2026-12-04), with no console window. A relative `PATH`
  folder (`.`, an empty entry) is skipped: the holder runs in the
  repository. On Windows the path found is kept for the next call; a
  program not found is looked for again.
- On Windows a release build is a GUI program (`windows_subsystem`): no
  console opens next to Leon, so what goes to stderr elsewhere goes to the
  debug log's file, `%APPDATA%\leon\logs\leon.log`, debug mode or not
  (see Debug log; shown in Doctor), with a panic's message and the error
  Leon stops on. Only the app writes there; `leon hold`, `leon mcp` and
  `leon stats` log to their stderr, as everywhere else. A debug build keeps
  its console and stderr.
- Both Windows builds embed `assets/leon.ico` in `leon.exe` as icon resource
  1 (`crates/leon/build.rs`, `leon.rc`). GPUI loads that resource for the
  window class and taskbar (`gpui-pre-windows` 0.3.15, `platform.rs` and
  `window.rs`, checked 2026-12-04).

## Crates and layers

Ports and adapters: dependencies point inward, to the core and the domain.
`cargo xtask layers` checks it in CI (table in `xtask/src/layers.rs`).

| Ring | Crate | Does | May depend on |
|---|---|---|---|
| 1 | `leon-domain` | Pure types and rules: ids, projects, settings; later conversation state, events, status/unread rules, PR badge, fold matching | nothing internal |
| 2 | `leon-core` | Owns state, publishes snapshots, defines the ports (traits); later starts/resumes conversations and routes events. Also what every adapter shares with Leon's own processes: `ipc` (their local connections), `programs` (finding and starting a program; `run_login`: a CLI's login in the browser, read line by line until it ends or is cancelled) and `files` (`write_atomic`: a file written whole, through a temporary file then one rename) | domain |
| 3 | adapters: `leon-config` (TOML → settings; writes the user's file for Settings: `ConfigFile`; a Project workspace's shared file and what it knows: `WorkspaceFiles`), `leon-store` (SQLite: `Storage`), `leon-backends` (Claude Code stream-json; Codex app-server and ACP for Copilot CLI through one JSON-RPC runner: `Backends`), `leon-catalog` (agent files: `Catalog`), `leon-git` (`git` command: `Git`), `leon-github` (`gh` command: `GitHub`), `leon-gitlab` (`glab` command: the same `GitHub` port, for GitLab), `leon-app-tools` (MCP server for agents: `AppTools`, tool calls sent to the core as `AppToolRequest`s) | Implement one port each against the outside world | domain, core; never another adapter |
| 3 | `leon-ui` | Views, input → intents. The only crate that uses GPUI | domain, core |
| 4 | `leon` (bin) | Builds the adapters, starts the core, starts the UI; Leon's own facts for Doctor (`about.rs`) and updating itself (`update.rs`: `Updater`) | any |
| — | `xtask` | `cargo xtask ci`, `cargo xtask layers` | no Leon crate |
| — | `vendor/gpui-pre` | GPUI's published crate, its last frame made public for the game (I37, `vendor/gpui-pre/LEON.md`); `[patch.crates-io]` builds it in place of crates.io's, the workspace excludes it | — |
| — | `vendor/gpui-pre-macos` | GPUI's published macOS platform crate, a dialog's keyboard focus starting on its Cancel button (maintainer, 2026-12-05, `vendor/gpui-pre-macos/LEON.md`); `[patch.crates-io]` builds it in place of crates.io's, the workspace excludes it | — |

A new crate goes into both this table and `xtask/src/layers.rs`, or CI fails.

## Data flow

```
UI intent ─▶ core command ─▶ Backend port ─▶ CLI
CLI output ─▶ adapter ─▶ domain Event ─▶ apply(state, event) ─▶ store ─▶ UI notified
```

- The core is the only writer of state; the UI reads snapshots.
- Startup recovery requires a complete project, flow and conversation list.
  Each live CLI connection has its own token so a delayed event from a
  previous connection cannot affect its replacement (CONV-3, CONV-7).
- SQLite migration 26 records the next flow and conversation IDs in
  `id_sequences`. Allocation and insertion share a transaction. A deletion
  after migration 26 never frees an ID for reuse by a later conversation or
  its files (NAV-8); an ID deleted before it, above the highest one left,
  can come back once.
- The UI keeps a submitted form or message with attachments until the core
  confirms it in a snapshot. Queued images are copied before the message
  is saved and checked again before delivery (CONV-2, CONV-18, CONV-19).
- `apply(ConversationState, Event) -> ConversationState` is pure (in `leon-domain`);
  status, unread and usage derive from events. Replaying stored events rebuilds
  a conversation.
- A flow's status and unread are derived from its conversations
  (running if any runs, `needs_input` if any waits, and so on).

## Conversations (D5, P15)

```
Flow (folders: every working tree its agents work in, D3, CTX-2)
 ├─ Conversation  planner   (started_by: none, the user)
 ├─ Conversation  coder     (started_by: planner)
 ├─ Conversation  reviewer  (started_by: planner)
 └─ Conversation  tester    (started_by: none, the user, with "+ New": FLOW-7)
```

In code: `Flow` (`FlowId`, SQLite table `flows`) and `Conversation`
(`ConversationId`, table `conversations`, its transcript in `entries`).

1. Every conversation's CLI gets Leon's MCP server: Claude Code through
   `--mcp-config` and `--allowedTools mcp__leon`, Codex through `thread/start`
   `config.mcp_servers.leon` with `default_tools_approval_mode = "approve"`
   (checked live with Codex 0.160.0 and Claude Code 2.1.288 on 2026-11-17:
   both call Leon's tools without a prompt). The model sees a tool `t` as
   `mcp__leon__t` in Claude Code (permissions docs, 2026-12-06) and Codex
   (source on `main`, `codex-mcp/src/mcp/mod.rs`, 2026-12-06; ⚠️ not
   verified on 0.160.0), `leon-t` in Copilot CLI (command reference, "MCP
   server naming", 2026-12-06); `--allow-tool=leon` allows every tool of the
   server there (same reference, "Tool permission patterns"), and
   `--excluded-tools=ask_user` takes Copilot's own question tool away, so
   its agents ask through `ask_questions` (item 10).
2. The planner calls `start_agent(agent?, prompt, working_directory?,
   for_user?, continues?)`; without `agent`, the CLI's own agent, without an
   agent file. `continues` names the conversation whose work the new one
   carries on, as `message_agent` names one (`State::find_conversation`); it
   is saved in `conversations.continues` (I33). The core
   (`crates/leon-core/src/agents.rs`) creates the coder's conversation in the
   same flow with the planner's CLI, model, effort and permission, sends the
   prompt as `[From planner · conversation N]` and answers the tool at once.
   Names are the ones the user sees (`State::conversation_name`, in
   `crates/leon-core/src/names.rs`: the agent, else, for the CLI's own
   agent, a word from a fixed list picked by the conversation's id (`Pickle`),
   so nothing is saved; the later ones of one name in a flow are numbered:
   `coder`, `coder 2`; `Pickle`, `Pickle 2`), in the UI and for the agents
   alike; `message_agent` takes a name or an id. A stop records
   `Entry::Stopped` with the ids of the conversations still working for it,
   so the UI draws their names as pills.
3. The coder's transcript records the prompt as `Entry::FromAgent { answer:
   false }`; the coder's `reply_to` is the planner.
4. When the coder's turn ends, its answer (its agent messages since the
   prompt) is sent to the planner as `Entry::FromAgent { answer: true }`, now
   if the planner is idle, else when its turn ends (the conversation's inbox).
   Answers between agents raise no notification. The inbox and the user's
   queued messages (CONV-19, sent as one) are saved at each change in SQLite
   `waiting_messages` (I30, `crates/leon-core/src/waiting.rs`); at startup
   each conversation gets them back, and one idle by then gets its first
   once the projects' shared files are first read (`Core::waiting_held`),
   so a CLI it starts in a Project workspace is given the map and
   `remember`. A conversation found still in its turn gets its `reply_to` back from
   its transcript (`agents::works_for`). A turn the CLI reports stopped by
   the user (`TurnEnded { stopped: true }`) marks the conversation `stopped`
   (`Conversation::stopped`, saved in the SQLite `conversations.stopped`
   column from store migration 27, `Core::set_stopped`): its inbox and
   queued messages wait, `send_next` and `message` hold them, and a request
   held there is not waited for (`State::waiting_for`), until the user sends
   it a message or edits one (`send_at`, `rewind` clear the mark); after a
   restart the mark is loaded with the conversation, so they still wait.
5. `message_agent(conversation, text)` follows the same path. A message the
   user types in the coder's conversation is answered to the user.
6. `rename_flow` edits the flow. A folder joins the flow
   (`crates/leon-core/src/folders.rs`) when an agent calls
   `set_working_directory`, or when its CLI reports a file edit
   (`BackendEvent::FilesChanged`): the core asks git for the working tree
   holding the file (`Git::working_tree`, a repository or one of its
   worktrees) and adds it once; a conversation started with a
   `working_directory` brings it at once, unless that is a repository's own
   checkout (`folders::Came`: a main checkout joins when an agent changes a
   file there or says it works there). Each conversation keeps the folder
   it last worked in (`ConversationView::folder`), which the right pane shows
   on its tab, saved in `conversations.folder` (I20). The right pane shows
   only the folders a conversation works in; the folder a flow started in,
   before any joined, only when it is not a repository's own checkout
   (`GitView::main`). The folder the calling CLI
   was started in never changes (its resume depends on it).
7. Git state (`GitView`) and pull requests are kept per folder. A flow's
   links (`Flow::links`, SQLite `flow_links`, I19) are the issue it was
   started for and what its agents linked with `link_github`
   (`crates/leon-core/src/links.rs`), each read from GitHub when linked, at
   startup and at each tick. Its pull requests are its folders', then its
   linked ones; its issues its linked ones, then those its pull requests
   close (`closingIssuesReferences`). The right pane shows one folder at a
   time (`crates/leon-ui/src/right_folders.rs`).
   Which link must be done before which (GH-10) is `Flow::after`
   (`leon_domain::LinkAfter`, SQLite `link_after`, store migration 23, its
   rows going with either of their `flow_links`; migration 24 dropped the
   marks between kinds saved before), set by `link_github`'s `after`
   (`Core::link_github` in `links.rs`: the items named are linked too, the
   list replaces the item's old one; `leon_domain::set_after` refuses an
   item after itself, after an item of the other kind — a pull request only
   waits for pull requests, an issue for issues — or a loop).
   `leon_domain::merge_rail(kind, …)` orders one kind's marked items (each
   after what it waits for, ties by link order) and says which are done
   (merged, or closed: `Issue::closed`), next or waiting; a mark between
   kinds counts for no rail. `list_github` (`link_list.rs`) gives agents
   both orders ("Merge order", "Issue order") and the other links; Info
   draws each rail above the other items of its kind
   (`crates/leon-ui/src/info_rail.rs`: `listed` and `rail_view`, the same
   for both kinds), and nothing new without a mark.
   A flow's to-dos (TODO-1, `leon_domain::Todo`, SQLite `todos`) are added by
   the user (`Intent::AddTodo`) or an agent (`add_todo`, the author kept as
   its conversation), marked done or removed by the user or an agent of
   their flow (`mark_todo_done`, `remove_todo`), all loaded at startup
   (`crates/leon-core/src/todos.rs`); the UI shows them in Info, behind the
   main pane's top-right button (the To do page, `Screen::Todos`) and as a
   count on flow rows (`crates/leon-ui/src/todos_view.rs`).
   A flow's figures (`leon_domain::Figures`: conversations, messages, the
   user's own, tool calls, usage) are added up by one rule for the Flow
   tab's bar (FLOW-4) and for the stats (USE-2, `leon_domain::FlowStats`:
   one tab-separated line per flow under `STATS_HEADER`). "Copy stats"
   (`Intent::CopyStats`) reads them from the store in a job
   (`crates/leon-core/src/stats.rs`), since only the transcripts of flows
   opened are in memory; in a Project workspace, whether the map was given
   (`Flow::map`, set when a conversation of the flow starts with it, SQLite
   `flows.map`, store migration 29: it cannot be told afterwards), its
   members visited (changed or checked, PW-12, read as "Projects touched"
   is, since the flow's first message), and how much its agents noted and
   the user undid (PW-14, SQLite `noted`). It hands the text to the UI in
   `Snapshot::copy`
   with the flash saying so; the UI puts it on the clipboard once
   (`crates/leon-ui/src/flash.rs`). A Project workspace's page reads the
   same flows through the same function (`Intent::ReadNumbers`, into
   `Snapshot::numbers`) and adds them up by the month each started in,
   UTC (`leon_domain::by_month`, PW-15).
   A file marked reviewed in a diff (GIT-8) is a `leon_domain::Reviewed`:
   folder, tab, path and its diff's `FileDiff::fingerprint` (FNV-1a, the
   same across runs), saved in SQLite `reviewed_files` (I34,
   `crates/leon-core/src/reviewed.rs`) and read at startup. The UI compares
   the fingerprint with the diff shown (`is_reviewed`): a new edit changes
   it, so nothing tracks edits; `in_review_order` puts the files not
   reviewed, then reviewed, then auto-folded (`crates/leon-ui/src/reviewed.rs`).
   Whom a conversation's answers go to — the agent whose request it works
   on, or the user — is one rule over its transcript,
   `leon_domain::answers_to`: the core routes answers by it
   (`crates/leon-core/src/agents.rs`) and the Flow tab draws its arrows by
   it (`crates/leon-ui/src/flow_model.rs`).
8. Every conversation is told, in its CLI's system prompt or first message, to
   keep Leon up to date with these tools (`AppTools::instructions`, CTX-3;
   assembled in `crates/leon-backends/src/told.rs`). The core owns that
   text (`SessionSpec::app_instructions`): the rules, then, for a
   conversation of a Project workspace, the map or a member's view (PW-9,
   PW-10); the adapters send the field as they always did.
9. The flow diagram (FLOW-4) is built from the conversations' `started_by`
   and `continues`, their agents and their transcripts only
   (`crates/leon-ui/src/flow_model.rs`): boxes placed by
   `flow_model/force.rs` (CS Academy's force rules, from the stars
   `flow_model/start.rs` lays out around each box; sizes and geometry in
   `flow_model/layout.rs`), arrows drawn by `flow_model/arrows.rs` (straight,
   bundled by pair of boxes, labels in free spots). A conversation that
   continues another than the one that started it gets a hand-off line
   (`EdgeKind::HandOff`, no label) that pulls in place of "started" and of
   the arrows between it and its starter, which are drawn faint
   (`FlowModel::loose`); the start layout uses the same springs, so chains
   come out as arms. A hovered box of a chain of hand-offs lights up what
   `FlowModel::lit` returns (its chain and whom it talks to), the rest fades
   (`Line::strength`); a box in no chain changes nothing.
   When boxes come or go, `Sim::update` runs one step so
   the forces keep moving them until still.
10. `ask_questions(questions)` (CONV-25, `crates/leon-app-tools/src/ask_tool.rs`)
   numbers the questions in their order (`leon_domain::AskedQuestion`:
   title, context, choices, "Not sure" and a choice given twice left out)
   and replaces those still waiting for the
   calling conversation (`crates/leon-core/src/asked.rs`), at most 20, titles
   and context of 300 characters, 8 choices of 100, an error naming the
   question and the limit; a conversation working on
   another agent's request (`reply_to`, else `agents::works_for`) is refused
   until the user writes to it (FLOW-1). Its name is none of a CLI's own
   tools: Copilot CLI has a built-in `ask_user` (command reference, "Other
   tools", 2026-12-06), excluded with `--excluded-tools=ask_user`, a server
   option applied to every ACP session (ACP server page, "Options applied
   to every session", 2026-12-06; ⚠️ not verified on an installed Copilot);
   Claude Code's `AskUserQuestion` (tools reference, 2026-12-06) shows on
   its question card (CONV-9); Codex's `request_user_input` (namespace `message_user`) is offered
   only with `experimental_request_user_input_enabled`, outside Plan mode
   only with a feature flag, Leon setting neither (Codex source on `main`,
   `core/src/tools/spec_plan.rs`, `tools/src/tool_config.rs`, 2026-12-06;
   ⚠️ not verified on 0.160.0). They are saved
   in SQLite `asked_questions` (store migration 32, its rows going with
   their conversation) before the tool answers, at once, and loaded at
   startup. While some wait, the conversation's shown status is
   `NeedsInput` once its turn ends (`snapshot::shown_status`, its flow's
   too), and the turn's end notifies "<agent> needs your answers"
   (`Why::Question(n)`, `Core::tell_turn_end`), even while an agent it
   started still works for it. The UI's answer sheet
   (`crates/leon-ui/src/answer_sheet.rs`) keeps each answer being written
   per conversation while Leon runs; `Intent::AnswerQuestions` makes one
   message of those answered, matched by number and title so a question
   asked again in its place never takes an old answer
   (`QuestionAnswer::answers`, `leon_domain::answers_message`), sent or
   queued as a typed one (`Core::submit`, at the queue's end), and only
   once it went drops them: a CLI that cannot start or a queue not saved
   leaves them all on the sheet;
   `Intent::SkipQuestions` drops the rest.
   "Answer" on an agent's list item (CONV-26, `crates/leon-ui/src/answer_items.rs`)
   cuts the answer at its top-level items, each its own markdown, and
   quotes the item at the end of the message box.

## Events (sketch, shaped like ACP session updates — P2)

`SessionStarted` · `UserMessage` · `AgentTextDelta` / `AgentMessage` ·
`ThinkingDelta` · `ToolCall` / `ToolCallUpdate` · `PermissionRequest` ·
`Question` · `Usage` · `WorkingDirChanged` · `TurnEnded` · `BackendError`.
Persisted (P5), so versioned with migration tests.

## CLIs (P2)

`local` = checked on the installed CLI's `--help` on 2026-11-17; others from
official docs the same day, re-checked by contract tests before each adapter
ships.

| | Claude Code | Codex | Copilot CLI |
|---|---|---|---|
| Checked on | 2.1.288 local | 0.160.0 local | docs + ACP schema v1.32.0, 2026-11-17; 1.0.114 local: live tests 2026-11-18, a permission request recorded 2026-11-22 (`fixtures/copilot/1.0.114`) |
| Transport | `-p --input-format stream-json --output-format stream-json --include-partial-messages` (local) | `codex app-server` JSON-RPC, marked experimental; schema from `generate-json-schema` (local) | `copilot --acp --stdio` (preview) |
| Agent | `--agent`, `--agents <json>` (local) | No `--agent` flag (local) → agent's instructions in `thread/start.developerInstructions` (local schema) | instructions in ACP `systemPrompt` when advertised, else before the first prompt |
| Model / effort | `--model <full id>`, `--effort`; Leon always passes both. Models asked at launch (I31, `leon-backends/src/models.rs`): the `initialize` control request's `models`, by `resolvedModel`, the `default` one first (2.1.332); Claude Code reports no default effort, Leon uses `high` | `turn/start.model`, `turn/start.effort`; `model/list` default `gpt-6-luna`, effort `medium` | `--model=`, `--effort=` flags ⚠️ with `--acp`; Leon uses `medium` |
| Stop (CONV-6) | end the process; the next message resumes by session id (I2; run 2026-11-17: context kept) | `turn/interrupt` (local schema) | ACP `session/cancel` |
| Go back (CONV-7) | no flag in `--help` (local) ⚠️ — fallback: new session carrying the messages up to that point | `thread/revert { beforeTurnId }` (local schema) | ⚠️ |
| Subagent counts (CONV-13) | `parent_tool_use_id`; `--forward-subagent-text` (local) | `CollabAgent*` items (local schema) | ⚠️ |
| Suggested replies (CONV-10) | `--prompt-suggestions` → `prompt_suggestion` message (local) | ⚠️ | ⚠️ |
| Questions and approvals (CONV-9) | `--permission-prompt-tool stdio`: `control_request` `can_use_tool` on stdout (`AskUserQuestion` or the tool to approve), `control_response` `allow` (with `updatedInput.answers` for questions) or `deny` on stdin (run 2026-11-20); without the flag `AskUserQuestion` is not offered and approvals are refused (I23) | `item/commandExecution/requestApproval`, `item/fileChange/requestApproval` (local schema) | ACP `session/request_permission` |
| Usage limits (DOCTOR-2) | `rate_limit_event` on stream-json: `rate_limit_info.unifiedWindows.five_hour` / `.seven_day` / `.seven_day_overage_included` (Fable's, on Fable turns; `utilization` 0–1, `resetsAt` s), else the top-level window (runs 2026-11-20, 27); without a turn, a `get_usage` control request: `rate_limits.limits[]` (`group`, `percent`, `resets_at` RFC 3339, `scope.model`) (`plan.rs`, 2.1.332, run 2026-11-27) | `account/rateLimits/updated`: `rateLimits.primary` / `.secondary` (`usedPercent`, `windowDurationMins`, `resetsAt` s), `.credits` (recorded 0.160.0); without a turn, `account/rateLimits/read` from a short `codex app-server` (`plan.rs`, run 2026-11-24) | none over ACP; its session events (`session.usage_checkpoint`: `totalNanoAiu` AI credits, premium requests; `session.usage_record`: each call's tokens and their price per model, `copilotUsage.tokenDetails`) are per session; `/usage` says a session's AI credits as text; its plan and limit show only in Copilot's own "Usage and plan" (1.0.114, 2026-11-24 and 27) |
| Title (NAV-9) | one-off `claude -p --model haiku --output-format text` (run 2026-11-17) | one-off `codex exec --skip-git-repo-check --ephemeral -s read-only` (run 2026-11-17) | none: the first line stays |
| Permission | `--permission-mode acceptEdits\|auto\|bypassPermissions\|manual\|dontAsk\|plan` (local) | `-a`, `-s`, `--dangerously-bypass-approvals-and-sandbox` (local) | `--allow-all-tools`, `--allow-all` (I3) |
| MCP list | `--mcp-config` + `--allowedTools mcp__leon` (local) | `thread/start.config.mcp_servers`, Leon's with `default_tools_approval_mode = "approve"` (live, 0.160.0) | ACP `mcpServers`; `--allow-tool=leon` ⚠️; `--excluded-tools=ask_user` (ACP server page, 2026-12-06) ⚠️ |
| Resume | `--resume`, `--fork-session` (local) | `thread/resume`, `thread/fork` | ACP `session/resume`, else `session/load`, else a new session with a notice |
| Usage | `result.total_cost_usd`, `rate_limit_event` | `thread/tokenUsage/updated`, `account/rateLimits/read` | `/usage` |

Rules for every adapter:

- Always pass model, effort, permission and agent explicitly. Claude Code's docs
  announce `-p` defaulting to manual mode (v2.1.302) and `--bare` becoming the
  default ⚠️ not verified locally.
- Declare the supported CLI version range; check `--version` at startup.
- Pickers show what the CLI itself offers.

## Agents, skills, MCP (P3)

Where each CLI looks (docs, 2026-11-17):

| | Claude Code | Codex | Copilot CLI |
|---|---|---|---|
| Instructions | `CLAUDE.md` (`AGENTS.md` only if no CLAUDE.md) | `AGENTS.md` | `AGENTS.md`, `CLAUDE.md` |
| Skills | `~/.claude/skills`, plugins | `~/.agents/skills` | `~/.agents/skills`, `.github/skills`, `.claude/skills` |
| Agents | `.claude/agents/*.md` | TOML in `.codex/agents/` | `*.agent.md` |
| Plugins | `.claude-plugin/` | reads Claude manifests | reads `.claude-plugin/` |

`leon-catalog` reads, in this order (a later entry hides an earlier one of the
same name): the user's folders (`~/.claude`, `~/.github`, then Leon's generic
`~/.agents`), the source folders listed in `[sources] folders` of the config
(plugin layout: `agents/`, `skills/`, `commands/`, `.mcp.json`), then the
project's folders in the same order. It feeds the agent picker, the `/` list
(CONV-11) and Settings' folder list. Agent files give `model` and `tools`
(EXT-4, EXT-6, EXT-7): `leon_domain::agent_file` holds the tools vocabulary
and the model-to-CLI pick, `leon_core::settings_for_agent` applies it to a
conversation's settings (the form, and an agent another agent starts).

Each conversation gets the source folders, Leon's generic skills (EXT-5) and
`~/.agents/AGENTS.md` (EXT-8: `--append-system-prompt` for Claude Code, first in
Codex's `developerInstructions`, `COPILOT_CUSTOM_INSTRUCTIONS_DIRS` for Copilot
CLI).
`leon-backends/src/bridge.rs` copies the skills a CLI does not read itself
into `<data folder>/skills/<cli>/<hash>/`, in that CLI's layout, at each
conversation start:

- Claude Code: `--plugin-dir <folder>` per source folder (local `--help`,
  2.1.288), so its skills, commands, agents and MCP servers load natively
  (checked on 2026-11-17, with or without `.claude-plugin/plugin.json`);
  every `.agents/skills` skill through `--add-dir=<bridge>` (its
  `.claude/skills/` loads; checked live on 2026-11-18). An agent's missing
  tools become `--disallowedTools`.
- Codex: the folders' stdio MCP servers in `thread/start.config.mcp_servers`;
  `<name>.md` skills and source-folder skills through
  `skills/extraRoots/set`, sent before `thread/start`. Missing tools: a
  read-only sandbox, `features.shell_tool`, `web_search`,
  `features.multi_agent` in the thread config.
- Copilot CLI: over ACP it drops stdio MCP servers ("Rejecting non-http/sse
  MCP server", 1.0.113 log), so Leon's own tools and the folders' servers go
  in `--additional-mcp-config` when it starts (live-tested on 1.0.114); the
  same skills as Codex through `--plugin-dir=<bridge>`; missing tools as
  `--deny-tool=` rules (`read`, `write`, `shell`, `url`). It offers no ACP
  system prompt: an agent's instructions go before the first message.

Only stdio servers are passed; `.mcp.json` servers over HTTP are skipped.

## git (P6)

- Read-only commands with `--no-optional-locks`; the user's diff settings are
  overridden so the output always parses (`crates/leon-git`). Leon runs
  two git commands that write, nothing else: `git fetch
  --no-write-fetch-head --no-auto-maintenance origin <base>`, with
  `GIT_TERMINAL_PROMPT=0`, run by the core at most every five minutes per
  folder (I22); and a repository's clone, through its host's CLI, when the
  user adds it from Repositories (`GitHub::clone_repository`, HOST-3, I48).
- Every call has `-c safe.bareRepository=explicit`: a folder shaped like a
  bare repository inside a checkout is not read as one, so a cloned
  repository's own `config` (`core.fsmonitor`) runs nothing. A project that
  is itself a bare repository is not read either; its linked worktrees are.
- Uncommitted: `git status --porcelain=v2 -z` for untracked files, one
  `git diff HEAD` for tracked ones; untracked files are read from disk.
- Branch diff: `git diff <merge-base(base, HEAD)> HEAD`; the base is
  `origin/<PR base>` when the branch has a PR and that ref exists, else
  `origin/HEAD`, else the first of `origin/main`, `origin/master`, `main`,
  `master` that exists.
- Read off the core's async workers, through `jobs::spawn`: blocking jobs
  (git, `gh`, the doctor) run a few at a time (6), so a burst of them at
  launch or on a tick never runs out of open files (a macOS app gets 256);
  overlapping reads of a folder or linked item coalesce; both hosts' lists
  are read one reading at a time, a Refresh meanwhile adding none; a
  login that ends meanwhile reads them once more when that reading lands
  (`Core::lists_owed`), its answer being the logged-out one.
  Git, GitHub and GitLab commands have a 30 second deadline (10 minutes
  for the network transfers: `git fetch` of a base, `gh release download`,
  and each host's clone, `gh repo clone` and `glab repo clone`) and an
  8 MiB limit per output stream (`leon_core::programs`). A command
  past either is stopped with what it started (its process tree on
  Windows, its process group on Unix) and fails the request without
  parsing partial output; a diff past the limit says it is too large to
  show. `gh` and `glab` run through one `programs::run_cli`, whose error
  then names the command; each adapter sorts its other failures. The
  Doctor's one-off CLI checks and flow titles run the same way
  with their own deadline. Triggers: opening the flow, clicking the
  Changes or Branch tab, an agent's edit or command finishing, the turn ending.
  No file watcher yet.
- The UI renders a diff as one virtualised list of rows (summary, file,
  hunk, line, comment); files matching `diff.fold` start folded. The drawer
  (`crates/leon-ui/src/diff_drawer.rs`) reuses the same list for one file,
  without the summary and file rows.

## GitHub (P7)

- `gh` with the user's own login; the app never reads the token
  (`crates/leon-github`). Reads are one `gh api graphql` query each.
- A flow's PR: read when the flow is opened (its linked PRs too), when its
  branch changes, after a review request or comment, every 30 s for the
  flow looked at while one of its checks runs, and every 120 s for every
  open flow (one `gh` call each, not batched yet). A PR read anywhere (its
  details, a folder's branch, a link, my list) replaces every copy the core
  keeps of it (`crates/leon-core/src/fresh.rs`), so no view lags another.
- My issues and PRs: read at startup and when the list is opened. Issues
  come with their GitHub Project "Status", "Priority" (a board single-select
  or an organization issue field) and iterations
  (`projectItems(includeArchived: false).fieldValues`); on several boards,
  the board with the issue in a sprint gives its column and priority, then
  the others in order (`crates/leon-github/src/board.rs`); without the
  `read:project` scope the query is retried without them and issues show
  under "No status". A project's repository is read from its `origin`
  remote (`Git::origin`, `Hosts::repo_of`) to pick the project for an issue.
- A pull request's checks count each job once, its latest run: the most
  recently started per name, workflow and event, a status once per context,
  as `gh pr checks` does (`checks.rs`); GitHub's rollup keeps every run.
- An issue is read with its `state` (`IssueState`: `OPEN`, `CLOSED`,
  schema read with `gh api graphql` 2026-12-03), kept as `Issue::closed`
  for the issue rail (GH-10); recorded fixtures without it read as open.
- Details (the drawer): one query for the issue (body, assignees, comments)
  or the PR (checks, reviewers, comments, description, unresolved review
  threads), by repository and number, read in
  the background (`Intent::ShowDetail`). A flow started from an issue
  keeps it (`flows.issue`, store migration 5).
- Ready / draft: `gh pr ready <n> [--undo] --repo <owner/name>` (flags from
  `gh pr ready --help`, gh 2.101.0, 2026-11-18; never run for real).
- Copilot review: `gh pr edit <n> --add-reviewer @copilot` (documented in
  `gh pr edit --help`, gh 2.101.0, 2026-11-17; never run for real).

## Repository hosts (HOST-1, I47, I49)

- One port, two adapters: `trait GitHub` (`leon-core/src/ports.rs`) is the
  host port, implemented by `leon-github` (`gh`) and `leon-gitlab` (`glab`).
  An action one host alone has is a default method that fails on the
  other: `request_copilot_review`, `latest_release` and `download_release`
  are GitHub's, `approve` GitLab's (GL-2); a merge request approved from
  Leon shows "Approved" at once (`Snapshot::approved`), before GitLab is
  read again. The core holds both
  (`Ports::github`, `Ports::gitlab`) and sends each call to its item's host
  (`crates/leon-core/src/hosts.rs`: `Hosts`).
- A repository is written `owner/name` on GitHub, as before, and
  `<host>/<group>/…/<name>` on GitLab (`leon_domain::Host::of`: two `/` or
  more), so saved links keep their meaning and no store migration is
  needed. A folder's comes from its `origin` (`Git::origin`, then
  `leon_domain::repo_of_remote`: github.com, or a GitLab host: gitlab.com,
  a host named `gitlab.…`, or one `glab` has a login for, read once from
  `glab auth status --all --output json`, `GitHub::is_host`). A folder
  whose `origin` Leon does not place goes to GitHub, as before: `gh` finds
  its repository by itself. `leon_domain::repo_address` gives any remote
  as `host/path`, the same for its https and ssh addresses (HOST-4). It
  drops every port (a `shortcut:` there): a self-managed GitLab served on
  a port other than 443 is not matched to its `glab` login, until a real
  server shows how `glab` names it (⚠️ not verified).
- My issues and requests are read from both hosts at once (`hosts::on_both`,
  one thread each) and shown together (`hosts::merge`): a host that fails
  keeps the items it gave before, and its error shows while a project is on
  it (`hosts::used`, from `Snapshot::project_repos`); a host no project is
  on that fails — its CLI missing or logged out — says nothing. On GitLab
  each server logged in is read in turn (`leon-gitlab`'s `lists::on_each`):
  one that answers gives its fresh items, kept per server; one that fails
  gives its last good ones, its failure not said, since the port gives a
  list or an error; GitLab fails only when all do, naming each. Each
  project's `origin` is read in a job (`Core::read_origins`), at
  startup for all, when a project is added for it alone, and for all
  again once a host is logged in (a host its CLI now reads may place
  some): its address
  (`repo_address`, HOST-4) and its repository on its host
  (`leon_domain::known_repo`) come from that one reading, then the lists
  are read again. Doctor says why: its section is a problem only while a
  project is on its host (`GitHub::doctor(needed)`: installed and version,
  `Host::not_installed`, DOCTOR-1), then its logins (`GitHub::accounts`,
  `Host::login_checks` in `crates/leon-domain/src/account.rs`); it reads
  the projects' `origin` itself, since its first run may come before that
  job lands.
- `glab` is run only for a host it has a login for, working or refused
  (`GlabCli::on_host`; else "glab is not logged in to <host>"): a folder
  on a GitLab whose login expired stays GitLab's, its reads failing with
  `glab`'s own words and Doctor saying the login is refused, while my
  lists read only the servers whose login works. Those hosts come from `glab auth
  status --all --output json`, kept five minutes (`leon-gitlab`'s
  `HostCache`), a failed or empty read 30 seconds (a folder's refresh
  asks for each origin on another host), read again each time
  Doctor runs or the Repositories page shows, forgotten once Leon logs
  `glab` in; `glab` exits 1 when one server refuses its login, its JSON
  printed all the same, so its stdout is read whatever the exit
  (`run::glab_json`, recorded 2026-12-05). The core keeps the GitLab
  servers whose login works (`Snapshot::gitlab_hosts`) from the logins it
  reads (`Core::accounts_read`); the origins' job reads `glab`'s logins
  too. A link to a
  GitLab item on another host opens in the browser like any other link
  (`links::shown_in_leon`), and `link_github` refuses it, telling the agent
  the command to run.
- Accounts and "Log in" (HOST-1, HOST-2, DOCTOR-1, I51,
  `crates/leon-core/src/login.rs`). `GitHub::accounts` gives each host's
  `leon_domain::Logins`: its CLI missing, not asked (why), or its accounts
  (server, user, where the login comes from, refused or not, the one in
  use); read for both hosts at once with Doctor, beside the Repositories
  page's list, and when Leon's window comes back to the front on Doctor or
  Repositories or with a failed login shown (`Intent::ReadAccounts`,
  `host_login::reads_on_focus`), kept per host in `Snapshot::accounts`. A
  reading that finds a server newly logged in (made in a terminal) reads
  Doctor, my lists and my repositories again, as a login from Leon does.
  `gh auth status --json hosts` (since gh 2.81.0, its release notes, read
  2026-12-05; an older gh refuses the flag and is told to update, with no
  "Log in": ⚠️ its message not seen in a run; exits 0 whatever the logins;
  `{"hosts":{}}` logged out, recorded with gh 2.101.0 on 2026-12-05; ⚠️ a
  logged-in answer only from cli/cli v2.101.0's source) names an
  environment variable by its `_TOKEN` name; `glab auth status` says
  `keyring`, `environment` or `config_file` (glab 1.131.0's source, read
  2026-12-05). `Host::offers_login` says where "Log in" is offered (GitLab
  while glab answers, GitHub while github.com has no working login), for
  the UI and Doctor's fix lines alike. `Host::login_checks` counts only
  the servers Leon reads (any GitLab, github.com alone on GitHub): a
  refused login on a GitHub Enterprise server is only said, never a
  warning. `Intent::LogIn { host, server }`
  runs `GitHub::log_in` on a blocking thread of its own (as long as the
  user takes, not a slot of the short jobs); one at a time, a second
  refused (the UI offers none meanwhile). `programs::run_login` runs the
  CLI with its stdout and stderr read line by line (`programs::read_lines`,
  shared with `leon-backends`' `ask`), each adapter's parser finding the
  one-time code and the page in them (`Internal::LoginSaid`,
  `Snapshot::login`), and ends it when its flag is set (checked every
  100 ms) with what it started (`programs::end`: on Windows
  `programs::taskkill_tree`, shared with the holder, `ask` and the one-off
  runner's timeout). The flag is set by `Intent::CancelLogIn`, a new
  login, or the core being dropped (`login::CancelOnDrop`): Leon quitting
  or restarting for an update ends the CLI and never waits for it. Both
  login commands drop the CLIs' debug variables (`GH_DEBUG`, `DEBUG`,
  `GH_TELEMETRY`; `DEBUG`, `GLAB_DEBUG_HTTP`, `GLAB_DEBUG`), and a failure
  is kept with every token-like word hidden (`leon_domain::hide_secrets`).
  `gh auth login
  --hostname=github.com --web`, run without a terminal (stdin empty,
  `GH_PROMPT_DISABLED`), asks nothing, prints the code and "Open this URL
  to continue in your web browser: <url>" and leaves the browser to Leon;
  `glab auth login --hostname=<server> --web` (`GLAB_NO_PROMPT`, stdin
  empty) opens the browser itself and waits on localhost, saying the page
  only when it could not open it; a company's GitLab needs glab's OAuth
  application set there first, or glab fails saying so (cli/cli v2.101.0
  and glab 1.131.0 sources, `--help` of both, read 2026-12-05; ⚠️ neither
  run, as they log in). The UI opens a page once (`host_login::page_to_open`).
  Logged in, the core forgets that host's logins until read again (its
  line says "Checking…"), runs Doctor and reads the accounts, my lists and
  my repositories again, also when the CLI ended well just as Cancel came;
  a failure keeps why in `Snapshot::login` with the command for a terminal
  (`Host::login_command`), until a reading of the accounts finds its
  server logged in. A server is checked first (`leon_domain::server_name`:
  an address is cut to its host; none, a space or a leading `-` refused,
  and no command offered then) and passed as `--hostname=<server>`, never
  as a flag of its own.
- A folder's branch without a request gets its latest pipeline or checks
  (`GitHub::branch_checks`, HOST-5): GitHub's last commit's
  `statusCheckRollup`, GitLab's latest pipeline's jobs, kept in
  `Snapshot::branch_checks` and shown in Info under the requests
  (`gh_rows::branch_row`).
- Agents name GitLab items by link or by GitLab's reference
  (`group/repo!12`, `group/repo#12`) in `link_github` and `list_github`
  (`GhRef::from_reference`, GL-4): a repository written without its host is
  looked for among the GitLab repositories Leon knows, else taken on
  gitlab.com for a merge request or a subgroup's; `owner/name#12` alone is
  refused, being a GitHub issue or pull request.
- GitLab (`crates/leon-gitlab`): reads are GitLab's GraphQL (`glab api
  graphql --hostname <host>`: a branch's or a number's merge request with
  its pipeline jobs, approvals, discussions; the user's merge requests;
  an issue; a branch's latest pipeline) or REST (`glab api`: the user's
  issues, `GET /issues?scope=assigned_to_me`; what a merge request closes,
  `closes_issues`), recorded on 2026-12-05. A merge request's threads are
  its resolvable discussions not resolved, its comments its other
  discussions on no line, GitLab's own notes left out. `mr diff --raw
  --repo=https://<host>/<path>` reads a merge request's changes (run
  2026-12-05). Changes run `glab`'s commands on the same `--repo`: `mr
  approve`, `mr update --draft|--ready`, `mr note create [--reply=<id>]
  --message=…`, `issue note --message=…`, `mr note resolve <id>`, their
  flags from each command's `--help` (1.131.0, read 2026-12-05; ⚠️ none
  run: they write). `glab` runs with `GLAB_NO_PROMPT=1`, no colour, no
  update check, and without `GITLAB_HOST`, which would win over the host
  Leon names, but for the two commands that take no host of their own:
  `repo list` and `repo clone` get it as `GITLAB_HOST`.
- Repositories (HOST-2 to HOST-4, I48): `GitHub::my_repositories` lists
  those the user is a member of on each host whose CLI is logged in — on
  GitHub `gh api --paginate user/repos?affiliation=owner,collaborator,
  organization_member --jq '.[] | {full_name, description}'` (GitHub's
  REST docs, 2026-12-05; run with gh 2.106.1 on 2026-12-08), `--jq`
  applied page by page so only what Leon reads comes back, one object a
  line, far below the output limit for thousands; on GitLab `glab
  repo list --member --output json`, 100 a page, with `GITLAB_HOST` naming
  each host logged in (run 2026-12-05) — read from both hosts with the
  lists' rule (`hosts::on_both`) into `Snapshot::repositories`. One is
  here when one of Leon's projects has it as `origin` (`project_repos`),
  or the checkout holding a folder a member of a Project workspace is
  bound to has it as `origin`: the core reads that checkout's root and its
  `origin`'s address in a job when it binds the folder, and at start for
  the folders bound before (`Snapshot::checkouts`, by folder; a project's
  `origin` read already is not read again), compared by
  `leon_domain::address_of`: never by name, so its https and ssh remotes
  are the same. One in a member's folder only can be picked: that
  checkout's root is added as a project, with no clone. The page's rows are
  computed when what they are made of changes, not per frame
  (`crates/leon-ui/src/repositories_model.rs`, `Cache`), and the first 200
  are shown, a search narrowing the rest. Picks outlive a search: "Clone
  and add" counts and acts on every pick, those the search hides too
  (`Rows::all`). Two picked repositories that
  would clone into one folder: the second is marked failed, saying why,
  before anything runs (`Core::cloning_into`). Adding them
  (`Intent::AddRepositories`, `crates/leon-core/src/repositories.rs`):
  one already a project is left; one whose folder in the parent picked
  (`leon_domain::clone_folder`: its name, refused when it is not one
  folder's name, `leon_domain::is_one_path_part`) already has it as `origin` is
  added; any other is cloned there with its host's own clone, with the
  protocol and login set in that CLI: `glab repo clone <group/name>
  <folder>` with `GITLAB_HOST=<host>` — run on 2026-12-05 (`glab` 1.131.0
  set to ssh, a public gitlab.com repository): the path gave an ssh
  `origin`, while a full `https://` address is cloned as given, so Leon
  never passes one; `gh repo clone <owner/name> <folder>` (GitHub CLI
  manual, read 2026-12-05; ⚠️ not run, no `gh` here). A repository whose
  part starts with `-` is refused, never passed as a flag. Each clone runs
  on its own blocking thread, not a slot of the short jobs,
  shown in `Snapshot::cloning` (running, or why it failed) until its
  folder is added as a project. `clone_repository(repo, folder)` returns
  the folder. A clone that fails, stopped at its deadline included,
  leaves no folder: the one it was cloning into is removed unless it was
  there before, so a retry never takes a partial clone for the
  repository; two picks whose folders differ only in case are one folder
  (`Core::cloning_into`), so the second never removes the first's
  clone. A member of a Project workspace not on this machine whose
  repository is known gets the same clone (PW-3): its address becomes
  Leon's repository (`leon_domain::repo_of_address`, the inverse of
  `address_of`), the clone becomes a project, and binding by origin binds
  every member of that repository to it, at its root or its folder inside
  (`bind_by_origin`; `Member::in_checkout` gives none for a folder with a
  part that is not one folder's name, `..` or `C:`), as for any project added. The folder last cloned
  into is kept in the store (`clone_parent`, migration 30, one row like
  the game's best) and offered again, `Snapshot::clone_parent`: GPUI's
  folder picker takes no starting folder (`PathPromptOptions`, gpui-pre
  0.3.15), so it is offered in a menu at the click, "Into <folder>" or
  "Another folder…" (`Workspace::ask_clone`), for the Repositories page and
  a member's "Clone" alike.
- Words: one concept in code (`PullRequest`), each host's own on screen
  (`leon_domain::Host::request`, `request_sign`; `GhRef::number_text`:
  `#12`, `!12`; `crates/leon-ui/src/host_words.rs` for lists, labels and
  the actions a request's page offers).

## Settings and connectors

- Settings write `config.toml` in place with `toml_edit` (`leon-config`,
  `write.rs`): only the keys Settings own change; comments, order and
  unknown keys stay; a key equal to its default is removed. A file that does
  not parse is never rewritten. The new file replaces the old in one rename.
- Connectors (`Backends::connectors`, `crates/leon-backends/src/connectors.rs`):
  per CLI, `plugin list --json` and `mcp list --json` (Claude's `mcp list` is
  text; its `claude.ai …` lines are the account's connectors; Codex's runs
  with `--disable plugins`, plugins' servers being shown through their
  plugin). What a CLI ships or turns on itself is dropped by the readers
  (`connectors/parse.rs`), Claude's account connectors on every account
  (AccuWeather, Booking.com, Uber) by their hosts, `claude mcp list` not
  marking them. Read in the background each time the view opens:
  one task per CLI, its two commands at once; each answer lands in the
  snapshot on its own (`Snapshot::tools`), `Snapshot::tools_pending` naming
  the CLIs still asked.

## Project workspaces (PW-1 to PW-15, D10, I38 to I42, I46)

- A project is a Project workspace when its folder holds
  `.leon/workspace.toml`: `version = 1`, `name`, then one `[[members]]`
  table each (`name`, `role`, `group`, `repository`, `folder`). Read and
  written by `leon-config` (`workspace.rs`, `WorkspaceToml`, the core's
  `WorkspaceFiles` port), as Settings write `config.toml`: `toml_edit`,
  comments, order and unknown keys kept, a member's own unknown keys too
  (found by its name, else by its repository and folder), written whole
  (`files::write_atomic`). A file from a newer Leon, or one it cannot
  read, is never rewritten; the core flashes a notice naming the project,
  which stays an ordinary one. No path of this machine is read or written
  there (`leon_domain::is_machine_path`): `repository` is
  `leon_domain::repo_address` of the member's `origin` (`host/path`, the
  same under https and ssh), `folder` its place inside that repository,
  `/`-separated.
- Creating one (`Intent::CreateWorkspace`) puts the shared file, a starter
  `AGENTS.md` and the empty folder of each `leon_domain::ItemKind` in the
  folder, keeping what is there, then registers it as a project. No git
  command (D4).
- What it knows (PW-5, I40) is one Markdown file per item, a
  `leon_domain::Item`, in its kind's folder at the root: `projects/`
  (profiles, `projects/<member>.md`), `lessons/`, `decisions/`,
  `features/`, `records/`; the others named by `leon_domain::item_file`,
  `<date>-<title as lowercase words joined by ->.md`, cut at 60
  characters. A header (`kind`, `about`, `date`, `source`, `status`; other
  fields kept in their order and written back), the line that says it all,
  then the detail. The header is read by `leon_domain::frontmatter`, the
  reader of agent files' headers (EXT-4, moved there from `leon-catalog`,
  which uses it too). The files are version 1 of the Project workspace,
  the shared file's `version`. `WorkspaceFiles::read` reads them with the
  shared file (`leon-config/src/known.rs`), a file that is a link read
  through it while it resolves inside the folder (`text_path`'s check):
  a file that cannot be read (no header, an unknown kind, a kind in
  another kind's folder, no line, a link resolving outside) is
  left out and named in `ProjectWorkspace::unreadable` (a
  `leon_domain::Unreadable`: its file, why, and its bytes), the core flashing
  each one once; `WorkspaceFiles::write_item` writes a new one whole
  (`files::write_atomic`), only as a file of its kind's folder, never over
  a file there, readable or not; a kind's folder resolving outside the
  Project workspace's folder is named unreadable, and nothing is read,
  written or removed through it (`real_kind_folder`). The core
  reads the shared files and items in a job (`workspaces/read.rs`, an
  older reading landing late dropped), at start, when a project is added
  and whenever a turn of one of its conversations ends
  (`Core::reread_workspace_of`), since agents write these files; only
  `remember`, Undo and the user's edits of what is known (PW-20) read at
  once (`read_workspaces_now`), their answer depending on it.
- A member's profile (PW-6, I40, I46) is `leon_domain::Profile`, read from
  and written into its item: the line says what the member is, then the
  summary's `Called:`, `Owns:`, `Uses:` lines, then `## ` sections
  (`leon_domain::Section`: Where things are, Contracts, Uses, Build and
  test, Runs, Guides, Learned); other lines and sections are kept.
- The baseline (PW-7, PW-8, I42): `Intent::Baseline` with
  `leon_core::Baseline` (`Import`, or `Discover` of every member on this
  machine or of one) starts an ordinary flow in the Project workspace's
  folder (`Core::new_flow`), on the user's defaults for a new conversation
  (no agent file), its first message one of the prompts Leon ships
  (`crates/leon-core/src/baseline/`: `import.md`, `discover.md`, and
  `keep.md`: the profiles agents write themselves, everything else with
  `remember`), the members, their folders here and the profile's
  shape (from `Section`) filled in. "Tidy what is known" (PW-14) is
  `Baseline::Tidy`, started the same way with `tidy.md`: one agent merges
  lessons, folds the "Learned" lines into the profiles' sections and the
  skills' steps, and retires what is stale (`status: retired`, which the
  map then leaves out); its changes are reviewed in Changes. Discover's first agent starts one agent
  per member with `start_agent`, ten at a time. Nothing starts it but the
  intent. `leon_core::announce` says beforehand how many agents run, on
  which CLI and model; the page shows it.
- A profile's age (PW-15): for each member bound here with a dated
  profile, `Git::commits_since` (`git rev-list --count
  --since=<date>T23:59:59 HEAD -- .` in the member's folder: a date alone
  is read at the current time of day, git 2.55, run 2026-12-05), one call
  per member in a job, only when a profile's date or a member's folder
  changed (`State::ages_for`), into `Snapshot::profile_ages`; an older
  reading landing late is dropped.
  None without git.
- Which folder a member is on this machine is a `leon_domain::Binding`,
  SQLite `member_folders` (store migration 28), loaded at start. The core
  (`crates/leon-core/src/workspaces.rs`) reads each project's shared file
  at start and when a project is added; once the Project workspaces and
  the projects' addresses (`Core::read_origins`) are read, it binds
  without asking each member not bound yet whose repository is a
  project's `origin`, in any case
  (`leon_domain::bind_by_origin`, never by name). A project just added
  (`State::added`, in memory only) that is a Project workspace says so at
  once in the flash once its shared file is read: its name, how many kept
  lessons its agents are given, and each member bound here with its folder
  (`workspaces/read.rs`, `added_notice`); one read at start says nothing. The user adds, edits,
  removes and binds members with `Intent::Member` (`MemberChange`); an
  edit, a removal and a folder added read the shared file again first
  (`read_members_now`), so a member a pull or a hand edit added since is
  written back with the rest. A
  member renamed takes its profile and what is known about it
  (`workspaces/rename.rs`, I50): `projects/<old>.md` becomes
  `projects/<new>.md` (`WorkspaceFiles::rename_profile`, never over a file
  there other than itself named in another case, on a file system that
  ignores case: then nothing is renamed and the member keeps its name), each
  item whose header is about it names it anew
  (`leon_domain::rename_about`, only that header line changes, through
  `read_text`/`write_text`), and its flows' `noted` rows follow
  (`Storage::update_noted`: the profile's new file, Leon's own file's text
  renamed the same way), so Undo still works; no git command. A
  folder added is read in a job (its folder in its working tree as git
  names it, `Git::folder_in_tree`, `git rev-parse --show-prefix`, so links
  and short names on the way do not matter, git 2.55, 2026-12-05; and that
  tree's `origin`). Removing a project unbinds it, in the store's same
  transaction: its own members, and every member bound to its folder or a
  folder in it.
- The page (PW-15, PW-4) is `Screen::ProjectWorkspace`, a place of NAV-12,
  one card per view-model, each built from the snapshot:
  `leon_ui::workspace_page::page` (from `workspaces`, `bindings` and
  `profile_ages`: each member with its folder here or none, its profile's
  summary and age, `members_view::profile_parts`, the projects that can
  join) and its first steps (`first_steps.rs`); "What is known"
  (`known_view.rs`: how many lessons, decisions, feature notes and records
  are kept, status `kept` or none; the map's lines and the folder's own
  `AGENTS.md` and `CLAUDE.md` with theirs, `ProjectWorkspace::guides`, read
  with the shared file; what the budgets left out and the map's lines,
  `Snapshot::budgets`, counted by `leon_core::budget` once each time the
  Project workspace or its members' folders change, never at a render);
  "Work in progress" (`work_view.rs`: the flows not
  archived by `Attention`, then the latest active, each with its open
  to-dos, the commits each member got from it from `Snapshot::touched`,
  and its requests and branch checks from `Snapshot::prs_of` and
  `branch_checks_of`, drawn with the To do page's, Info's and the lists'
  rows); "The numbers" (`numbers_view.rs`: `leon_domain::by_month` over
  `Snapshot::numbers`). These view-models, and What is known's
  (`known_page.rs`), are kept between renders (`page_model.rs`, `Kept`,
  with the snapshot they were made from) and made again only once a part
  they read changes, by identity, so a render while conversations stream
  computes none of them: the core builds the flows' views at each publish
  but publishes the last `Arc` again while they are equal
  (`Core::publish`); "Retire" and "Delete" find their item by its file
  in what was last drawn. Opening the page sends `Intent::ReadNumbers`: one
  job reads every flow of the project with `stats::flow_stats`, the
  function "Copy stats" and `leon stats` read through, and its result
  also gives each flow's "Projects touched" (an older reading landing late
  is dropped; a flow running a turn keeps its own, read up to now:
  `Core::flow_runs`). `members_view.rs` draws the members, their parts edited in
  place, and the members' folders drawer; `baseline_view.rs` the
  baseline's actions and the card that says what will run before
  "Start", first on the page: asking for a baseline scrolls the page, by
  its own `ScrollHandle`, back to it. "+ Add project" opens a menu:
  adding a folder, or creating a Project workspace in a folder the system's
  picker gives (it can create one), whose page opens once the core has
  read it.
- What a conversation is given (PW-9, PW-10, PW-11, I39) is built in
  `crates/leon-core/src/given.rs` from the shared file, the items and the
  profiles, and joined to Leon's rules in `Core::session_spec` at every
  start of its CLI. Started in a Project workspace's folder, it gets the
  map (`given::map`): the name and member count, each member with its
  folder here or "not on this machine", what it is, is called, owns and
  uses, what is not a source, how to go about a task, the lessons' lines
  newest first (status `kept` or none), the counts of kept feature notes
  and decisions, the three newest kept records, then `given::NOTE`, the reminder to
  note what is learned with `remember`.
  Started in a member's place by a flow of the Project workspace, it gets
  that member's view (`given::member_view`), "used by" worked out from the
  other profiles' `Uses` section (with its file) or summary
  (`given::used_by`). A member's place (`given/place.rs`) is its folder
  bound here, or the same folder in another working tree whose `origin`
  is its repository (`Git::working_tree`, `Git::origin`, read on the
  core's blocking pool only when the folder is in no bound one); the
  deepest place wins. Each text stays within its budget, 75 and 20 lines
  (`MAP_LINES`, `MEMBER_LINES`): the map gives its members four lines
  each, else one, then leaves out the oldest lessons, and only when one
  line each does not fit gives them one line per group (the maintainer's
  order, 2026-12-05; past one line per group, the last groups are only
  counted); a member's
  view cuts its "Where things are" lines, then its oldest lessons. Each
  line built from the files is cut at 200 characters (`given/cut.rs`; in
  the group form each member's entry and group name, never the group's
  line), Leon's own sentences whole, so the text stays one argument a CLI
  accepts. What was left out (`Given::left_out`, with "the end of N long
  lines") is said once for the page by
  `leon_core::budget`, with the map's lines, kept in `Snapshot::budgets`.
  Ordinary projects get Leon's
  rules alone, the
  same bytes as before.
- Learning (PW-13, PW-14, I41): `remember` is one more tool of Leon's MCP
  server (`crates/leon-app-tools/src/remember_tool.rs`), offered to the
  conversations of a Project workspace flow only (`AppTools::server`'s
  `remember`, from `Core::session_spec`); its call is a `leon_domain::Note`
  (`AppToolCall::Remember`), handled in the core as `add_todo` is
  (`crates/leon-core/src/remember.rs`). `leon_domain::keep`
  (`crates/leon-domain/src/noted.rs`) refuses, saying why, a lesson not
  said to hold beyond this change (`for_later_work`), a note without its
  source, one already kept (a whole line of its kind's items, the
  member's profile or the skill saying it, after a list's mark and a
  learned line's date, before its source), a member or group the Project
  workspace does not have; else it says how it is kept: a lesson,
  decision, feature note or record as a new item (`item_file`, `status:
  kept`, its source naming the flow); a fact as one dated line, with its
  source, under "Learned" in the member's profile (`add_learned`); a
  lesson about one of the Project workspace's skills (the catalog's skills
  in its folder) as such a line in the skill's file instead, so it is read
  with the skill and not given in the map. A line goes into the file's
  raw text (`WorkspaceFiles::read_text`, `write_text`, only for
  `projects/<name>.md` and files under `.agents/skills/`): the rest stays
  byte for byte, its line breaks included; the file is resolved through
  its links, written through them, never replacing one, and refused,
  with the reason given to the agent, when it resolves outside the
  folder. A new item is written whole (`write_item`). Leon writes at once,
  never git, reading the folder before, then keeping the file it wrote
  without reading the folder again (`Core::known_changed`; Undo and Edit
  of what was noted too), so later conversations'
  map has a new lesson. What a flow noted is a `leon_domain::Noted` (its
  kind, line, file, the line it added to a file the folder had, or the
  whole file it wrote), SQLite `noted` (store migration 31, going with its
  flow), loaded at start, in `Snapshot::noted`. `Intent::UndoNoted`
  removes the file only while it is as Leon wrote it (`Noted::unchanged`,
  read again then), or that line while the file still has it, with its
  "Learned" section when that leaves it empty (`remove_learned`), and
  marks it undone; a file of what it knows gone already (merged away by
  Tidy, deleted by hand) is marked undone with nothing to remove; changed
  since (edited, retired, the line folded into the profile), it removes
  nothing, stays not undone, and says
  to edit it by hand. Both stay in the store, which the stats count.
  `Intent::EditNoted` saves the user's text in its place
  (`Core::edit_noted`, `leon_domain::Noted::edited`, in
  `noted/edit.rs`), only while it is as Leon kept it, as Undo: a file of
  its own gets its line and detail anew, its header kept; a line added
  gets its words anew, its date and source kept; the file is written
  through `read_text`/`write_text`, the row through
  `Storage::update_noted`, so the lists, Undo and later conversations
  have the new text; `Snapshot::item_saved` (a sequence and why it was
  not saved) answers the dialog. The UI's "Learned"
  (`crates/leon-ui/src/learned_info.rs`: `flow_learned`,
  `workspace_learned`, its view-models) shows what was not undone, newest
  first, in a flow's Info under its to-dos and in the page's "What is
  known" card, with "Tidy what is known" on its head; a click opens one
  in full in a dialog (`learned_edit.rs`) to edit and save.
- What is known, file by file (PW-20, I53), is `Screen::Known`, a place
  of NAV-12 opened from the counts row of the page's "What is known"
  (`known_view.rs`). Its view-model, `leon_ui::known_page::known_page`,
  lists `ProjectWorkspace::items` and `unreadable` by kind in their
  folders' order, newest first by `Item::day`, each row keeping the item
  or the unreadable file as listed. A click sends `Intent::OpenKnown`:
  the core reads the file whole (`WorkspaceFiles::read_text`) into
  `Snapshot::known_text` (a sequence and a `leon_core::KnownText` naming
  the file, its text `None` with a flash when it cannot be read), and the
  UI opens it in the Learned dialog (`learned_edit::Editing::Known`) when
  it is the file it asked for and no other dialog opened since.
  Save sends `Intent::SaveKnown` with the text it opened on, an empty one
  too: `crates/leon-core/src/workspaces/known.rs` writes it (`write_text`)
  only while the file is that text byte for byte and Leon can read the
  new one (`leon_domain::may_save`: `Item::parse`, its kind the one its
  folder keeps), answering in `Snapshot::item_saved`. "Retire"
  (`Intent::RetireKnown`, every item still given but a profile) sets the
  header's `status: retired`, every other byte kept
  (`leon_domain::retired`, in `known/edit.rs`); "Delete"
  (`Intent::DeleteKnown`, after the system's confirmation, as deleting a
  flow) removes the file (`remove_item`: its kind's folder resolved
  through links and refused outside the Project workspace's folder; a
  file that is a link is removed itself, never what it points to). Both
  act only while the file, read again then, is as listed
  (`ProjectWorkspace::file`: the same item, or for an unreadable file the
  same bytes), else a flash says why. What was written is kept after
  each (`Core::known_changed`), so the page, the map and its budget follow. What a flow
  noted in a file deleted so (its own file, or the profile a fact is a
  line of) is marked undone in the store, as Undo marks it, so its
  "Learned" row goes for good; one in a file only edited keeps its row,
  and its Undo finds the file changed and refuses, as for any change.
  Skills' files are not listed there, so Delete never reaches a lesson
  about a skill. Never git (D4).
- "Projects touched" (PW-12, I46) is `crates/leon-core/src/touched.rs`:
  where a flow went is its working trees (CTX-2), its conversations' last
  folders and the folders they were started in (`Visits`); a member's
  places are found there as above. A member is changed when, in a place
  the flow reached, `Git::changed_during` (`leon-git/src/changed.rs`: `git
  rev-list --count --since=@<seconds> --until=@<seconds> HEAD -- .`, then
  `git status --porcelain -z --untracked-files=all -- .`; `@<seconds>`
  checked with git 2.55, 2026-12-05) finds commits made while the flow
  ran, from its first message to its last activity (`Flow::updated_at`,
  open while a turn of it runs), or a file not committed modified in that
  time (its modification time; a deleted one's folder's). By time,
  never by author: agents commit as the user. `Touch::Changed` keeps the
  most commits one place got; checked when a conversation entered a place
  and nothing
  changed; else not visited. Read in a job when a Project workspace flow
  is viewed and when a turn of it ends, into `Snapshot::touched`; an older
  reading landing late is dropped. Info draws it with
  `leon_ui::touched_info` (`touched_rows`, its view-model).

## UI shell

- Icons: Lucide SVGs embedded in the binary (`assets/icons`, ISC licence),
  served to GPUI by `leon_ui::Assets` (`crates/leon-ui/src/icons.rs`).
- Menus and shortcuts: `crates/leon-ui/src/shortcuts.rs`; the workspace holds
  a focus handle so shortcuts work with no text box focused. The user's keys
  (QUAL-6, `Settings::shortcuts`, `[shortcuts]` in `config.toml`) are bound
  by `crates/leon-ui/src/keys.rs`: gpui-component's own bindings are kept at
  launch, and when a key changes the keymap is cleared and they, Leon's
  fixed ones and the user's are bound again, the menu bar set again. Stop,
  and Send and Add comment on a key other than Enter, are caught before the
  keymap (`intercept_keys`); with Enter, the text boxes send on Enter
  themselves (`set_submit_on_enter`). Once a comment is added, the pending
  review takes the focus, so Send review's key (context `PendingReview`)
  sends it.
- Subagents (CONV-13): Claude Code's are followed by
  `crates/leon-backends/src/claude_subagents.rs`, from its Agent tool calls
  and its `system` task events (`task_started` with `is_backgrounded`,
  `task_progress`, `task_notification`, `background_tasks_changed`; 2.1.332,
  a real run, 2026-12-03); a background `local_agent` task announced with no
  Agent call seen (resumed with SendMessage, real run 2026-12-04) counts too;
  as `leon_core::Subagents` (started, running, what
  each does); `Subagents::shown` makes an idle conversation with one still
  running show as working, and its flow too, while its own status stays idle
  so a message to it is sent, not queued. Such a conversation's CLI is not
  stopped as idle (`crates/leon-core/src/idle.rs`), and any CLI Leon stops
  (`Core::drop_cli`) ends its subagents' count with it.
- Coming back to Leon (`crates/leon-ui/src/presence.rs`): the window going
  behind another app sends `Intent::WindowActive(false)`; coming back sends
  nothing until the user's first click (not the one that only raised the
  window), scroll or key in the main view, which sends `WindowActive(true)`
  and so reads what is shown (NAV-4).
- A click stays a click (`crates/leon-ui/src/click_slop.rs`): first to hear
  the mouse, the window's root holds back moves under 4 px while the button
  is down, which the text views took for a selection, so a link in an answer
  needed two clicks; drags past that go through.
- A conversation holds still under the mouse's button
  (`crates/leon-ui/src/steady.rs`): a left press in a transcript whose list
  follows its end pins the list where it is drawn, so new output does not
  move the text under a selection being dragged; after a click the list
  follows again, after a drag once the user is back at the end. Selecting
  in a transcript is tested end to end, real entries in the real list
  (`selection_tests.rs`, feature `preview`); the tests marked `ignore` fail
  on gpui-base's window selection, which Leon does not patch.
- Drawers (diffs, issue/PR details): `crates/leon-ui/src/drawer.rs`, over the
  window on a backdrop that blocks the mouse to everything behind.
- Every pane's top row is 48 px (`widgets::HEADER_HEIGHT`) so the dividers
  line up.
- The window's content (`crates/leon-ui/src/shell.rs`): it sets the
  window's rem size (the zoom, SETTINGS-2) on every frame, as
  gpui-component's root resets it at each frame's start and the cached
  workspace does not draw every frame. Under
  gpui-component's `Root`, a thin `Shell` view draws the workspace as a
  cached view (`AnyView::cached`), and the game beside it while one is
  open, deferred above every other deferred layer (menus, pickers) so it
  draws over them. A frame where only the game changed replays the workspace's last
  drawing: about 0.2 ms instead of 1.2 ms (release, 2720 × 1720 device
  pixels, the preview's benchmark, 2026-12-03). The workspace still owns
  the game entity, its keys and its focus.
- The game (GAME-1): `crates/leon-ui/src/game.rs`, a view taking no
  mouse but its card's, drawn over the workspace by the shell. Its ground is GPUI's last
  rendered frame, read each game frame through `Window::rendered_scene`,
  which GPUI keeps behind `bench-support` and Leon's vendored copy makes
  public (I37, `vendor/gpui-pre/LEON.md`): `game/scene.rs` turns its quads
  (GPUI's slices of a rounded quad merged back), glyph and icon sprites,
  underlines and images into plain pieces with their content mask and
  paint order (about 3 µs for 1,700 pieces); paths are not readable, so
  the flow diagram's arrows are not ground, nor a faded arrow's label (the
  flow view tells where those are; the others' labels are), nor a fill
  under half opaque unless it is a row, a pill or a chip (64 px high at
  most) tinted 10 % or more, a see-through unbordered row then solid whole
  (a selected row); the game draws all its pieces as paths to stay out of
  it, its words' areas being left out. `game/build.rs` makes the solids only when
  the pieces differ from the last frame's (about 35 µs): glyphs merged
  into line boxes, small boxes solid, large fills scenery but for their
  drawn top and bottom borders (the flow diagram's boxes are solid whole,
  taken from its layout: the flow view tells the game its area, its
  boxes' places with an id each (the same from frame to frame) and its
  labels' places as it draws, `game::Shapes` on the workspace; the game
  renders before the cached workspace in a frame, so what the flow view
  told last is what the frame read shows; each box is drawn when the
  frame drew its quad, so a menu or a drawer over it hides it; the game's
  card is one solid block the same way), thin upright strips
  (≤ 10 px wide, over 40 px tall: pane dividers, scrollbars, handles) left
  out so the square runs from pane to pane; the part of a piece a later
  opaque fill covers is cut away, and a scrim (a see-through fill over 60 %
  of the window: a drawer's or a dialog's backdrop; a fill and its border
  are judged apart, a half-strong border still drawing a card's edges)
  hides everything drawn
  before it; while one shows, flags and power-ups go only in the opaque
  panels drawn over it (`Ground::shown`).
  `game/ground.rs` holds them with the window's sides and top (its bottom
  is open) in a 64 px bucket grid, for sweeps, supports and carrying, the
  named ones (boxes, card) by id; `game/follow.rs` follows those from
  frame to frame however far or fast they move or the zoom changes: what
  stands on one rides it (swept, so it slides off what is in the way), one
  that comes over the square or sweeps past it puts it back on the side
  it was on, squeezed up, aside or ahead when blocked, never through a
  named solid; a randomized test runs the real carrying, push-out and
  physics under moving, panned and zoomed boxes and a square doing
  anything (300 seeds of 1,200 frames in the suite; 4,000 seeds of 2,400
  frames once, none failing). Guessing which solid was which from frame
  to frame (the nearest of the same size, all flow boxes being the same
  size) and falling back to the shortest way out let the square through
  a box. The
  rest is pure and tested without GPUI: `game/input.rs` (keys held),
  `game/tuning.rs` (the feel's numbers), `game/power.rs` (the seven powers,
  a step's and a frame's events), `game/body.rs` (the square's physics:
  fixed 1/120 s steps, coyote time, a buffered and variable jump, and the
  powers: higher and double jump, glide, dash, wall slide and jump; its
  size, the jet pack and the fall in `game/body/powered.rs`: small at once,
  grown back only where the whole square fits, its feet and middle kept),
  `game/collide.rs` (moves against the ground: corner and ledge help, up
  through a line or a box only when the square lands on top within its
  jump, down through what it stands on with Down and Jump only when it
  fits under it within a jump's height, push-out the way it came, else the
  shortest, never through a named solid nor past the middle of a line that
  grew over it; nothing pushed out while dropping through a line or
  rising through one), `game/lift.rs` (a jump's height from how long it is held: its
  speed kept while held, 0.035 to 0.115 s, then cut to 45 % and 3.1×
  gravity when let go), `game/place.rs` (platforms, which a jump or a fall
  connects), `game/world.rs` (steps fed by the frames with an
  accumulator, hit-stops, a power picked again adding its time up to 3×,
  a dash asked for waited for 0.1 s, falling off the bottom back to the
  start, quitting), `game/alone.rs` (Leon out on its own, GAME-2: the
  same world with `World::companion` set, no flag, power-up, score or
  timer, the powers chosen in Settings always on, taken at once when
  changed; it turns into the game
  where it stands and back), `game/placing.rs` (a random start on the ground; the
  destination where the square can get, 40 % of the time floating within
  a jump over a top it can get to; one power-up more per flag, up to 8,
  never 3 of a kind) and `game/keep.rs` (the ground read again: the square
  carried with what it stood on, the game's card included, and out of
  what came over it; a flag or a power-up keeps its place on the screen,
  carried with what it stood on, nudged out of what came over it within
  40 px, else moved elsewhere visibly, its time running on), `game/timer.rs` (from 10 points on, each flag's time:
  2.5 s plus its way across and up or down at 220 px/s, 2 % less per
  point past 10, never under 3 s; counted in steps, so hit-stops and an
  inactive window pause it), `game/fx.rs` (dust, confetti, rings, afterimages, a
  power's name: fixed buffers, closed-form motion on the game's clock;
  `game/fx/sparks.rs` the sparks a power throws, at work and at its move),
  `game/pose.rs` (squash and stretch springs, lean, drift, breathing,
  eyes, flips). `game/play.rs` runs a frame and holds what it draws,
  shared with the paint closure (`Rc<RefCell<…>>`, nothing cloned per
  frame); `game/marks.rs` holds the powers' colours and marks;
  `game/paint.rs` draws, the square through
  `spinner::square_outline`, between its last two steps; `game/hud.rs`
  lays out the floating words; `game/card.rs` places the game's card
  (dragged by its title bar, inside the window, folded, closed to quit)
  and `game/card_view.rs` draws it: the score (the streak of flags, back
  to 10 when a timed flag runs out), the best streak, a timed flag's
  ring, the powers running. What lasts between games is the workspace's
  `game::Kept`: the best streak, what the views tell the game, where the
  card was dropped. Only the best is saved: a streak past it is sent as
  `Intent::GameBest`, kept in SQLite `game` (store migration 25) and
  read back into `Snapshot::game_best` at start. Frames come one after
  the other while something moves, at about 30 a second when only the
  flag waves and the square breathes, none while Leon is not the active
  window; Leon alone at rest breathes, blinks and glances as in the game
  at about 25 frames a second (`game::pace`; each about 0.3 ms of CPU, the
  workspace replayed, release, the preview's benchmark, 2026-12-04), none
  while the window is not the active one or Leon is hidden under a
  drawer's scrim;
  with nothing open nothing of this exists. The workspace opens the game
  or Leon alone (`Game::start`, `ToggleGame`, `ToggleCompanion`): the
  game's shortcut turns Leon alone into the game, and ending a game that
  began so brings Leon alone back. Its keys
  (`crates/leon-ui/src/game_keys.rs`) are caught first in
  `intercept_keys` while it runs (its quit key, Esc by default, and its
  toggle end it; every other key that types or edits text is dropped,
  only ⌘/Ctrl shortcuts that edit nothing reach the app, and the focus
  goes back to the workspace on each key and click, so no text box gets
  the keyboard), their releases by the workspace root's
  `capture_key_up`, and a key set to a modifier alone (Dash on Shift) by
  its `on_modifiers_changed`; GPUI's keystroke for a modifier pressed and
  let go alone is let through (caught, it stopped the modifiers' change
  from reaching the game, so Dash stayed down and its next press was
  lost); opening it moves the focus off any text box. Leon alone
  (`alone_route`) takes only its own keys (its moves, its click, its
  scroll) and only while no text box has the keyboard; every other key
  (copy, paste, Esc, Tab, the game's shortcut) is the app's, takes no focus, and a click out of a text box, or its key to leave
  one (`LeaveTextBox`, Esc by default: after closing what is open on top,
  before Stop; `game_keys::escape_job`), gives the keyboard back to the
  workspace. Its click key (`ClickUnderLeon`, Enter by default) sends the
  window a left mouse down and up 2 px under the square's feet, deferred
  past the key's handling, then the mouse back where it was
  (`crates/leon-ui/src/leon_mouse.rs`), so whatever is there acts as on a
  real click and nothing stays hovered under Leon; its scroll keys
  (`LeonScrollUp`, `LeonScrollDown`, the arrows by default) add 80 px to
  the game's scroll (`Game::scroll`), sent as wheel steps a slice per
  frame at the square's middle, or, anywhere in the main pane (its bounds
  read by a probe, `game::Kept::main`), at that pane's middle height
  (`leon_mouse::scroll_target`), eased out (`leon_mouse::scroll_slice`, time
  constant 50 ms), so a press glides and a held key flows. "A text box has the
  keyboard" is the focused element's key contexts holding `Input`
  (`keys::text_focused`), not any focus off the workspace; for a second after,
  what the click changes moves Leon only up or down
  (`World::keeps_across`, read in `World::ground_changed`). The game says where the square stands (`game::Weight`, window
  pixels, and a landing's impact); the workspace hands it to the flow
  diagram (`crates/leon-ui/src/flow_weight.rs`), which finds the box under
  it and says how hard to pull it (20 px, up to 8 more after a hard
  landing, held while the square stands: the pull never eases off, and
  the weighed box never rises under the square); `Sim::tick` makes it a
  moving platform: while a
  weight is on, and until the diagram is back, each box is tied to where
  it rested by a weak spring (15 % of the way a step), the weighed one to
  a place that far under by a stronger one (40 %); its arrows drag its
  neighbours; once the weight is gone the ties bring every box back and
  go (within 1 px, put there; held off by a drag, untied and left to the
  forces); a drag meanwhile makes the layout then the rest. The flow view
  runs a step whenever the boxes are tied (`Sim::needs_step`): when the
  square left a still diagram nothing moved, no step ran, and the box
  stayed down. The square
  rides the box through `game/follow.rs`. The preview draws the ground
  outlined over screens and popups and times a game's frames
  (`preview_game.rs`, `--bench`).

## Doctor

Every port that reaches an outside tool has a `doctor` method that checks it
(installed, version, logged in), each in its adapter; the binary adds Leon's
own facts (`crates/leon/src/about.rs`). The core runs them all off its
thread at start and on `Intent::RunDoctor` (`crates/leon-core/src/doctor.rs`)
and publishes the report in the snapshot; the coding CLIs are checked at the
same time. A run asked while one goes runs once that one is done
(`DoctorRuns`). Versions are compared with the ones each adapter was
checked with; older ones are warnings.

Leon's own update (DOCTOR-3, I26): the core asks `GitHub::latest_release`
when Doctor runs and on the 2-minute tick once a day
(`crates/leon-core/src/update.rs`); the `Updater` port, in the binary
(`crates/leon/src/update.rs`), gives the repository (the workspace's
`repository`), the version running, whether it runs from an app bundle, and
on "Update" checks the `.dmg` that `GitHub::download_release` saved in the
data folder's `updates/` and swaps the bundle; "Restart Leon" starts a
detached wait that opens the bundle once this process ended, then the UI
quits (`Update::Restarting`).

The coding CLIs (DOCTOR-4, I54) ride the same check: at each
`check_update`, the core asks `Backends::version` (the `--version` Doctor
reads, `crates/leon-backends/src/doctor.rs`, its pre-release kept) and, for
an installed CLI, `GitHub::latest_release` of `BackendKind::releases`, and
keeps a `CliUpdate` per CLI (`crates/leon-core/src/cli_update.rs`). Only a
CLI not found is not installed: one found whose `--version` fails, times
out or tells no version gets no row, so no install of a second copy is
offered; Doctor's "Installed" check says what went wrong. A row showing
what Leon's install or update said stays though, with the version last
read, so that message is not lost. An answer from an
older round of checks than the last one asked (`Core::cli_round`) is
dropped. The report it publishes is the one the
checks found with each CLI's "Install" or "Updates" row after its first
check (`Core::show_doctor`, `CliUpdate::check`, placed by
`DoctorSection::insert_cli_row`, which the screenshots use too), whose
button sends `Intent::CliAction`. The CLIs Leon manages are `Settings::managed_clis`
(`clis.managed` in `config.toml`, saved as Settings saves).
`Backends::install` and `Backends::update` run what one table gives
(`crates/leon-backends/src/install.rs`) on Leon's `PATH`, off the core's
thread, within `programs::TRANSFER_TIMEOUT`: a piped installer with `bash
-o pipefail -c` (PowerShell on Windows, output in UTF-8), an updater that is
a program (`claude update`, `copilot update`, winget) directly. One runs at
a time per CLI (`CliUpdate::running`), a second click is ignored. What it
printed reaches the core as a terminal leaves it, its last 12 lines
(`process::screen_tail`); a timeout or a program that cannot start names
the CLI and its line. Then `PATH` is read again, and the version, which the
row then shows: an install whose CLI is not found failed ("installed, but
Codex is not found on PATH"), since a piped script can exit 0 when what it
runs fails; an update that left the version as it was says another install
may come first on `PATH`, or its updater may not offer the latest release
yet (`CliUpdate::unchanged`). A CLI installed is managed, and the core
runs Doctor and asks that CLI's models again.

## Speed targets (QUAL-1, QUAL-2)

Engineering targets for "as fast as Zed", app process only (CLIs excluded).
Agents measure against them; they are not features.

| What | Target |
|---|---|
| Cold start → interactive | < 300 ms |
| Keystroke → painted | < 16 ms |
| Switch to a 1,000-message conversation | < 50 ms |
| 10 conversations streaming at once | 60 fps |
| Open a 10,000-line diff | first screen < 200 ms, scroll at 60 fps |
| Idle memory, 50 flows listed | < 150 MB |
| Idle CPU | ~0 % |

## Files (P9, P5)

- `~/.config/leon/config.toml`, `<project>/.leon/config.toml` — TOML, versioned.
  A bad value warns and uses the default; the app always starts.
- App data: SQLite (`rusqlite`, WAL) in the platform data folder.

## Debug log (SETTINGS-6)

`crates/leon/src/logs.rs` sets tracing up: info and up to stderr (or as
`RUST_LOG` says), and a second layer writing Leon's crates at debug to
`logs/leon.log` in the data folder behind a reloadable filter, off at
first; a task follows the snapshots and switches it as `Settings::debug`
changes (`debug.enabled` in the config file). With no console (a Windows
release) there is one layer, to the file, letting through both. The timings come from
`leon_core::perf`: the core loop times each step and the publish after it,
an intent carries when it was sent (`CoreHandle::send`), `blocking` names
its caller, `ensure_live` times a CLI's start; the UI times applying each
snapshot and building each redraw. A step is named (its variant, from its
`Debug` form cut at the name) only while the debug log is on.
