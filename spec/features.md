# Features

What the app does. Owned by the maintainer; agents read it and never edit it.
**Not listed here = not built.** Items marked *(proposal)* wait for the
maintainer's go.

## Vision

One native, fast window to run and follow many coding-agent conversations
across many repositories, on top of the coding CLIs the user already pays for by
subscription: Claude Code, Codex and Copilot CLI (D7).

- Talk to any agent directly. No generic agent in between.
- See how agents work together: which agent started which, what they told each
  other, and open any of their conversations.
- Bring your own agents, skills and tools in standard formats. Another user
  makes the app theirs by adding their own files.
- **The simplest solution that does the job.** No complex feature when a simple
  one works.
- UX reference: the Claude Code desktop app; Copilot in VS Code for picking an
  agent directly; Zed for speed.

## Out of scope

- Integrated browser, integrated terminal.
- A generic "router" agent.
- Calling a model API directly (D1).
- The app running git commands that change a repo (D4).
- Attachments (for now).

## Features

### Left pane

- **NAV-1** Several projects and flows at once; flows run concurrently. The
  left and right panes are resized by dragging their edge.
  The right pane closes with its panel button, or by dragging its edge far
  enough; the same button in the flow's header opens it again. On a flow
  with nothing for Info (no pull request, issue, open to-do, Projects
  touched or Learned) it is closed until the user opens it on that flow.
- **NAV-2** Flows grouped by project/folder. Click a project to fold or
  unfold its flows; the choice is kept; its folder icon shows open or
  closed. A project without flows (none, or all pinned or archived) shows
  folded. Drag a project among the others to move it: its line, folded,
  follows the mouse up and down in the pane's column, tilting a little with
  its speed like a card held where it was taken (`/` going down, `\` going
  up), and rocking back level when the mouse stops, while the others make
  room, and the order is kept across restarts; a new project comes last.
  Projects sit well apart, so each flow's project is plain. A project is added with
  its own button in the Projects header, and removed from Leon with its
  right-click menu, after a confirmation: its flows go with it, the
  folder and the CLIs' own sessions stay.
- **NAV-3** Pinned flows sit at the top of the left pane, above the
  projects.
- **NAV-4** Unread indicator per flow; the user can also mark one as
  unread, from its row's right-click menu, or mark one agent as unread, from
  its Flow box's right-click menu, which makes its flow unread too; or in one
  click with "Mark as unread" at the right of the flow's title bar: the agent
  whose tab is shown, else the flow. An answer that arrives while the user is not looking — another
  flow shown, its Flow or another agent's tab, or Leon behind
  another app — is unread until the user opens that agent's tab, comes back
  to Leon on it and clicks, scrolls or types in the main view (the click
  that only brings Leon to the front does not count, nor the window's focus
  alone), or replies to it; the flow stays unread while one of its agents' answers is, and its
  Flow tab then shows a green dot. An agent
  that started others answers only once it has every report back: while one
  of them still works, or a report waits to reach it, its turns are not
  unread and do not notify.
- **NAV-5** Each flow's row says what it asks of the user: working
  (a loader, a little square jumping over its shadow, also on the agent's
  tab; on its Flow box, its colour going round it; "Working…"), needs you — an answer or a decision — (amber,
  "Needs you"), to review — done and not looked at yet — (green,
  "To review"), failed (red), or nothing, by its icon and pill, with no
  coloured edge. A folded project shows its most
  pressing colour. The line under its title says only that state, and its
  pull requests (NAV-6): no agent count, no time; a quiet flow is one line,
  its title, with its pull requests at the end of it.
- **NAV-6** The flow's PRs at the end of the line under its title: the PR
  icon and how many, in the colour of the most active one (open, then
  draft, merged, closed), in amber while an open one's checks run, or in
  red when an open one is blocked (a failed check, a conflict with its
  base), red first. On hover, the list of them, one line each (icon, title,
  number), each opening Leon's view of it.
- **NAV-7** Selecting a flow opens it in the main pane.
- **NAV-8** Rename, pin, mark as unread, archive and delete a flow from its
  right-click menu in the left pane; search flows. Rename edits the title in
  place, its text selected: typing replaces it, a click places the caret or
  selects text; Enter or a click elsewhere saves it, Esc cancels it. A message the user
  sends in an archived flow takes it out of the archive. The archive lists
  the flow archived last first, each saying since when it is there and
  when Leon deletes it ("Archived 3d ago · deleted in 27d"); the menu's
  Archive says it too ("Archive (deleted after 30 days)"). A flow in the
  archive for more than a month (30 days) is deleted by Leon, looked for at
  launch and once a day while it runs; one archived before this rule counts
  from the update that brought it. A deleted flow leaves nothing of Leon's:
  its agents are stopped, even mid-turn, Leon's logs of them go (and at
  launch, any left from an earlier delete), and so do their Claude Code
  sessions (`~/.claude/projects`). Codex and Copilot CLI keep their
  sessions: they index them in databases of their own. Worktrees and
  branches stay: they can hold work not pushed.
- **NAV-9** Titles are generated automatically, as in Claude Code.
- **NAV-10** A + next to each project starts a flow in it.
- **NAV-11** A flow's row shows no issue: its issues are in the right
  pane's Info (CTX-1). Its title stays readable next to "To review" or
  "Needs you".
- **NAV-12** Back and forward through the places visited — a flow on its
  Flow tab or on a conversation's tab, or a page: To do, a GitHub list,
  Doctor, Connectors, Settings — like a browser: ⌘[ and ⌘], or a mouse's
  back and forward buttons. A place gone since (a deleted flow) is
  skipped.

### Main pane

- **CONV-1** Send messages; see the agent's answer stream live. A message
  being written stays with its conversation: shown another one, the message
  box shows that one's (or nothing), and coming back shows it again, its
  long pastes with it, until the app is closed. The start page (CONV-2,
  FLOW-7) keeps the agent, CLI, model, effort, permission and folder the
  user changed in it the same way, until Start or another project.
- **CONV-2** Start a flow directly with a chosen agent. The new-flow page is
  a clean start page, as in GitHub Copilot's app: Leon's logo, then the
  message box with the agent, CLI, model, effort and permission in its row
  and Start, and under it the project (or, for another conversation in a
  flow, its folder) and the issue it is for. A flow always opens on its
  Flow tab (FLOW-4), also when clicked again in the left pane.
- **CONV-3** Choose the CLI per conversation: Claude Code, Codex, Copilot CLI.
- **CONV-4** Choose the model, the effort and the permission mode (default:
  auto). Models show their version (e.g. "Opus 5.5"); a picker never shows
  "default" but the value actually used. The models are the ones each CLI
  offers, asked at each launch (a new model shows without a Leon update),
  Copilot CLI's from its first conversation, each with its own effort
  levels when the CLI lists them. The model picker shows each family's
  newest version only ("Fable 5.2", not also "Fable 5.1"), and the model in
  use.
- **CONV-5** Change CLI, model, effort or permission mid-conversation. When the
  CLI can't switch live, a new CLI session starts with the previous context.
  A change made while the agent answers applies from the next message: the
  answer goes on with what it began with.
- **CONV-6** Stop a running answer. A tool call left without a result when
  its turn ends (stopped, or the CLI never said) no longer shows as running:
  it reads "No result: its turn ended first". Stopping holds what waits
  for that agent: its queued messages (CONV-19) and other agents' messages
  stay, still shown, until the user writes to it again. "Stopped by you"
  names the agents it started that still work; their answers wait too. An
  agent writing to a stopped one is told so and does not wait for its
  answer.
- **CONV-7** Go back to an earlier message: everything after it is dropped from
  the conversation, and the agent restarts in a new CLI session given only
  a text summary of the conversation before it (messages and answers, not
  tool calls or what it read), so part of what it knew is lost. A warning
  over the message box says so before sending, with what will be dropped
  ("1 message, 2 answers, 3 tool calls"); a note says it after. Files the
  agent changed stay as they are.
- **CONV-8** Edit the last message (= go back to before it, send the new
  text), also right after stopping its turn: the agent keeps its CLI
  session, told the new text replaces the old one, so it loses nothing.
  Without a session to resume, it goes as CONV-7. The warning says which.
- **CONV-9** Agent questions and permission requests appear as cards to answer
  with a click, as in Copilot and Claude Code. A permission request shows
  what it would allow, whole, to judge it: the command, and the paths it
  reaches (e.g. Copilot CLI asking to access paths outside its trusted
  folders for a command it is about to run). Several asked at once (tools
  run side by side) are each asked, one card after the other, none lost.
  Instead of an option, the user can type an answer in the card's own
  field ("Or type your own answer…", Enter or "Answer"; Enter in the message
  box does the same while a card shows): an agent's question takes it as
  the answer; a permission request
  is denied with it, given to the agent as said (Claude Code) or sent as
  the next message (Codex, Copilot CLI, which only take an option).
- **CONV-10** The agent's suggested next message shows greyed in the empty
  message box; Tab writes it in.
- **CONV-11** Slash commands and skills from the message box: typing `/`
  opens a list with each command's description; Tab writes the first one in,
  the caret after it. The arguments a command takes (its `argument-hint`)
  show greyed after the caret until each is typed.
- **CONV-12** Long pasted text is folded into a "Pasted text · N lines" block,
  expandable, as in the Claude CLI. A long message in a conversation (more than 12
  lines or about 900 characters) shows its start, a few lines that never
  cut a code block, and "Show all".
- **CONV-14** An agent's plan, when its CLI keeps one (Claude Code's task
  list, Codex's plan): its steps above the message box — done, in progress,
  to do — and its progress on the agent's box in the Flow tab. Per
  conversation, while Leon runs.
- **CONV-15** Your messages stand out from the agents'. Once an answer
  follows your last message, a button next to Send scrolls back to it, to
  read the answer from its start; a conversation with an answer not read
  yet opens there.
- **CONV-16** While an agent works, the bottom of its conversation, just
  above its queued messages and the message box, shows live what it does
  this moment: each command or edit it runs, as its row in the conversation
  says it (what it is for, else its name, then the command), and for how
  long, its running
  subagents, or "Thinking…"; under its plan when it keeps one. Below, and
  also while it does nothing itself, each agent it waits for — one it asked
  that has not answered yet — with that agent's state ("Waiting for coder ·
  Working"), here and on its Flow box.
- **CONV-17** Agents keep working when Leon quits (I24): a conversation in a
  turn goes on, its CLI held by a small process of Leon's. Reopening Leon
  shows each one as it is — working, waiting for an answer, or done with
  its answer to read — the turn it was in replayed from its start. Leon's
  own agent tools (starting an agent, linking a PR) do not work while Leon
  is closed. Conversations between turns stop with Leon and resume on the
  next message.
- **CONV-18** Images in a message: paste one, or drop image files (PNG,
  JPEG, GIF, WebP) on the message box, in a conversation or on the new-flow
  page. Each reads "[Image #1]" where it was put, as the Claude CLI shows it
  (no thumbnail for now); removing that text removes the image. The images
  go to the agent with the message; they stay with the draft (CONV-1) until
  it is sent.
- **CONV-19** A message written while the agent is answering can be sent
  (Enter, or Queue beside Stop): it waits, shown as "Queued" right above the
  message box, under what the agent is doing, one line each, with "Edit" and "Remove". Edit puts the
  message alone in the message box, what was written there put aside; sent
  again, it goes back to its place among the others and what was written
  comes back. When the answer ends, all of them go as one
  message, before any other agent's, unless the user stopped it (CONV-6).
  They survive a restart of Leon (I30).
- **CONV-20** The tool calls of an answer (commands, reads, edits…), wherever
  they came in it, gather at its top, above its text: one alone keeps its
  row, more fold into one grey line saying what they did ("Ran ×6 · Read
  ×2 · Slack ×3", an MCP server's tools counted as one); a click lists
  them, each opening on its own. A call's row says what it was for, when the agent said it ("Run the retry tests"), else what it
  did ("Ran"), then the start of its command. An open tool call shows its
  whole command (or input), not cut to the line, then its output.
- **CONV-21** A "TLDR" (or "TL;DR") starting a line of a message stands out:
  the word is written in the "To review" tag's green, so the conclusion is
  found at a glance.
- **CONV-22** Selecting text with the mouse in a conversation, an issue's or
  a pull request's view shows a small menu under where the mouse let go:
  "Comment" adds the text, quoted, at the end of the message being written
  in the flow's message box and puts the caret on the line right after it,
  for the comment (shown in the conversation outside the quote); "Copy" puts it on the clipboard. Where no message box is
  shown, only "Copy". A click elsewhere, a scroll or Esc closes it. A diff
  keeps its own way: dragging over lines opens the comment box (GIT-5).
- **CONV-23** The message box shows markdown as it is typed: a quote muted
  and in italics, a heading and **bold** in bold, `code` on a tint, their
  marks (`>`, `#`, `**`, backticks) faded. The line the caret is on shows as
  typed, so its marks can be edited; leaving it styles it again. The text
  sent is the text typed.
- **CONV-13** Subagents: show how many were started and how many are still
  running, without their content, and what each running one does now, a
  line each ("Subagent · <what it is for>: <its current step>"). One sent to
  the background keeps its conversation, and so its flow, shown as working
  after the answer has ended, until the CLI says it finished.
- **CONV-24** The worktree / branch name of the flow is visible (the
  folder picked in the right pane, CTX-2); one click copies it. *(proposal: in the main-pane header)*
- **CONV-25** Questions an agent has for the user come as an answer sheet,
  not as a list at the end of its answer. Leon gives every agent, in every
  CLI, a tool to ask them (and tells it to use it, CTX-3): each question a
  title, optionally a line of context and the answers it expects. The tool
  does not wait: the questions are kept with the conversation, also across
  a restart, and the agent ends its turn. The flow shows "Needs you" with
  how many questions wait, and its notification says the agent needs the
  user's answers. The sheet sits above the message box, as a question card
  (CONV-9): per question its title, its context, its expected answers as
  choices plus "Not sure", and a box for the user's own words, with or
  without a choice. Tab and Shift+Tab go from one answer to the next. "Send
  N answers" (Ctrl+Enter, ⌘Enter on macOS) sends the ones answered as one
  message, each question with its answer; the others stay in the sheet.
  "Skip the rest" closes it.
- **CONV-26** "Answer" on a list item of an agent's answer, shown on hover:
  it quotes that item in the message box, the caret after it, for
  questions an agent wrote as text.

### Agents working together

An agent can start another agent **in a new conversation**: a separate CLI
conversation with its own history (a planner starting a coder, then a
reviewer…). These are not CLI subagents (those stay counts only, CONV-13). All
conversations that come from the user's first message belong to the **same
flow**: one item in the left pane (D5).

- **FLOW-1** An agent starts another agent in a new conversation, with a
  prompt — one of the project's agent files, or, as the user can, the CLI's
  own agent without an agent file — and gets its answer back — also from a turn that agent's CLI
  starts by itself (a background command it waited for has finished), or
  once it got an answer from an agent of its own — until the user writes
  to that conversation. Only then, or when started for the user, do its
  answers go to the user. The Flow tab's arrows follow the same rule. Or, when the user asks, it starts one
  for the user: that conversation's answers go to the user, who reviews and
  continues it, and nothing goes back to the agent that started it.
  Starting one, the agent may name the conversation of the flow whose work
  the new one carries on, the way FLOW-2 names them (FLOW-4).
- **FLOW-2** An agent can send a follow-up to a conversation it started (e.g.
  the same coder fixes the reviewer's findings). Agents name the flow's
  conversations as the user sees them (planner, coder, coder 2, Pickle…),
  so when the user names one, the agent reaches it by that name. One without
  an agent file gets a playful name (Pickle, Noodle…) instead of its CLI's,
  and in a conversation a name is a pill whose hover shows its CLI, model
  and effort.
- **FLOW-3** Switch between the conversations of a flow and talk to any of
  them directly. A conversation's tab shows its name alone, not its CLI.
  Only the conversations the user talks with (wrote to, or started for
  them) and those they opened have a tab; a cross on the tab closes it,
  and the conversation stays in the flow and its diagram.
- **FLOW-4** A flow diagram is the flow's main tab: one box per conversation
  (plus a "You" box). A box is a band in its agent's colour (the agent, a
  green "You" on the conversations the user wrote to, so they stand out
  from those only agents talk to, and the model), then the conversation's
  name with its status, then the repository and branch its agent works in
  (CTX-2); there are arrows for the prompts sent and the reports returned, a dashed
  "hands off to" line from a conversation to the one that carries on its
  work (FLOW-1), a
  highlighted arrow for a question waiting for you, and live status on each
  box, with "To review" or "Needs you" on the agent whose answer or question
  waits for you; while an agent works, its colour goes round its box's
  border, starting from the band at its top, in place of the
  loader. What needs you outlines the whole box in the left pane's colour
  for it (green for "To review", amber for "Needs you", red for an error). Click a box to open its
  conversation; click an arrow to read its prompts or reports. Each agent has
  its own colour, the same in the right pane. Laid out by forces, after the
  "force" mode of CS Academy's graph editor: boxes push each other away, the
  arrows between them pull like springs, and boxes never overlap. A
  conversation that carries on the work of another than the one that
  started it hangs from that one: their hand-off line pulls; the arrows
  between it and the one that started it do not pull and show faint, still
  counted. So each chain of hand-offs comes out as an arm. Hovering a box
  of a chain of hand-offs lights up the chain and the boxes it exchanged
  messages with, and the lines between them, faint ones in full; every
  other box and line fades. Hovering a box in no chain changes nothing. So the boxes a conversation talks to
  spread all around it, every arrow about the same length (measured between
  the boxes' borders, as boxes are wide). The forces are CS Academy's own: their
  rules and strengths, scaled to Leon's boxes, no momentum, boxes pushing
  only the ones near them, without its pull toward the middle: the diagram
  stays where its boxes are put. It starts with each box's linked boxes spread
  evenly around it, each agent's conversations side by side, and the same
  flow always gets the same layout. Readability comes first; an arrow may
  cross another. Arrows are straight lines from box to box; a box sitting on
  one pushes it into a curve round its other side, as CS Academy bends an
  edge a node sits on. Those between the
  same two boxes (prompts one way, reports back) run side by side as one
  bundle under one small label, put where it covers no box and no other
  label; arrows of one kind going both ways (two agents that asked each
  other) share one line with a head at each end. The label shows only how
  many messages each line carries, in the line's colour, which the legend
  explains. A
  bar sums up the whole flow: its conversations, how many work, their
  messages, tool calls and usage.
- **FLOW-5** Nothing hardcoded: the flow diagram is built from what the agents
  actually do. A new agent that starts another agent shows up on its own.
- **FLOW-6** The diagram is a canvas: drag to pan, scroll or pinch to zoom, drag
  a box: the forces keep acting, live and soft, so a box let go bounces back
  to its place, or finds a new one when dragged far enough, and the others
  follow it loosely as in CS Academy's force mode; "Reset view" fits everything,
  "Reset layout" goes back to where the forces first settled it.
- **FLOW-7** Start a new conversation in an existing flow: "+ New
  conversation" at the top right of the Flow tab opens the form (one of the flow's folders, agent, CLI, model, effort,
  permission, first message); the new conversation gets its own tab and
  message box, and the user is the one who started it on the flow diagram.

### Right pane

- **CTX-1** The right pane's tabs are Info, Changes and Branch.
  Info is the whole flow's, whatever its repositories and worktrees: under
  "Pull requests", every pull request of the flow by state only (open,
  then draft, merged, closed), so none is missed; under "Issues", every
  issue it is linked to (each opening Leon's view of it, GitHub from
  there); then its to-dos (TODO-2). They stay up to date: opening a pull request's details updates
  it everywhere, and the flow looked at is read again every 30 s while one
  of its checks runs. What an agent is doing
  shows in its conversation (CONV-16), not here.
  Changes and Branch show one of the flow's worktrees at a time (CTX-2),
  named on one line under the tabs, as Zed's two pickers: the repository,
  picked there when the flow works in several, then its worktree by its
  branch name, picked there when that repository has several (a
  repository's own checkout, not a worktree of it, reads "main ·
  <branch>"); then a button copying that branch.
  The right pane's tabs
  are Info, Changes, Branch; a flow opens it on Info, and a tab picked by
  hand is kept per flow. The right pane stays narrow: a pull
  request opens in the details drawer, not in a tab of its own. A pull
  request or an issue shows the same wherever it is listed (Info, GH-2,
  GH-3, NAV-6): its icon in its state's colour (an issue's in its board
  column's), its title, its number at the end of the line (no state word,
  no age); under it its repository,
  and for a pull request which branch it merges into which ("fix-retry →
  dev", the destination brighter), the lines it adds and removes, its CI
  as one indicator in its state's colour — passing; running, how many jobs
  are done ("3/13 done"); failed, a red cross and the failing jobs by name,
  each opening its run on GitHub; skipped — its conflicts, then the
  labels. No coloured bar along its side. In
  Info a merged or closed pull request folds into one small line: its
  icon, title and number. Leon shows no time since anything happened (last
  opened, done, checked…): only how long something running has run.
- **CTX-2** One flow can edit several repositories, in several
  worktrees, with several PRs, linked to several issues, and Leon follows
  what the agents do: a folder joins the flow when an agent edits a
  file in it, tells Leon it moved there, or is started in it; each folder's branch brings its
  PR; each PR brings the issues it closes, after the issue the flow
  was started for. An agent also links to the flow each issue or PR it
  creates or works on, and the flow keeps them all. Several agents can
  work in several folders at once: on an agent's tab the right pane shows
  that agent's folder unless another is picked on that tab. The right pane
  offers only the worktrees an agent works in now. A repository's own
  checkout (the main checkout worktrees start from) shows, with its pull
  request, only once an agent works in it — changes a file there or says it
  works there — on any branch; an agent merely started there, or working in
  a worktree of it, leaves it hidden, so a diff or PR of other work never
  shows.
- **CTX-3** Leon tells every agent conversation, in every CLI, to keep it up to
  date with its tools each time it is needed (moving to another folder,
  naming the flow, linking an issue or PR it creates or works on), so the
  app always shows the current work; and that Leon is only the app around
  it: unless the user names another project, their questions are about the
  folder it was started in.
- **GIT-1** Uncommitted files of the flow's folder (CTX-2).
- **GIT-2** Diff of each uncommitted file, code in its language's colours
  as in Zed (I21). Changes and Branch list the files
  (with lines added and removed on the tab); clicking one opens a large drawer
  over the middle of the window with every file's diff, at the one clicked,
  and the same list of files down its side to go to another, unified or
  side by side; side by side, the divider between the sides is dragged
  left or right. Scrolled into a file, its header stays at the drawer's top
  (its name, lines, Reviewed box) until the next file's comes.
- **GIT-3** Whole diff of the worktree against its starting branch/commit, as a
  PR shows it. That base is fetched from the remote in the background when
  the flow is opened, at most every five minutes.
- **GIT-4** Auto-fold files whose path matches configured patterns (glob or
  regex).
- **GIT-5** Comment on lines of a diff: click a line's +, or drag it over
  several lines; the lines stay highlighted while the comment is written,
  and side by side the comment box sits under their side. Comments pile up
  as one pending review; "Send" posts them all
  as a single message to the conversation (file, lines, quoted code, comment)
  and closes the diff drawer. It goes by default to the conversation working
  in the diff's folder, when exactly one does, else the one shown; the first
  comment sets it, and "Send to" changes it.
- **GIT-7** Open in the user's editor: a diff's file header ("Open in Zed")
  opens its worktree in the editor with that file open; "Open in Zed" at the
  end of the right pane's worktree line (its icon alone when the pane is
  narrow) and "Open this worktree in Zed" in the diff drawer's header open
  the worktree. A pull request's diff, from GitHub, is
  read-only and says so: comments for an agent go on the flow's own diffs. The editor is chosen in Settings among
  those installed (VS Code, Zed), the first one found by default.
- **GIT-8** Mark a file of a diff as reviewed, on its header: it folds at
  once and goes below the files not reviewed, above the auto-folded ones
  (GIT-4): not reviewed, then reviewed, then auto-folded. Marked per tab
  (Changes, Branch) and kept across restarts; once the file gets a new edit
  its diff changes, the mark goes and it unfolds again.
- **GH-1** Status of each of the flow's PRs.
- **GH-10** An agent marks that one of the flow's pull requests must be
  merged before another, like a stack of pull requests, or that one of its
  issues must be closed before another, with Leon's `link_github` tool;
  a pull request only waits for pull requests, an issue only for issues. It
  reads what is linked and the order Leon shows with `list_github`, to
  change it. Info then shows those pull requests as a numbered rail, in
  merge order: merged ones checked in the merged colour, the next one to
  merge outlined green, the ones still waiting dashed, and "Next: #412 · 1
  of 3 merged" above it. Issues marked so get the same rail under Issues:
  closed ones checked, the next one to close outlined green, "Next: #31 ·
  1 of 3 closed". Without any such mark, Info shows its pull requests and
  issues as before.
- **TODO-1** A flow keeps to-dos: later steps for the user, each waiting
  for something — not an agent's own plan while it works (CONV-14). A to-do
  has a when (what it waits for: a deploy, a review, someone's answer, a
  date) and a what (the action). On the To do page, "When" and the when
  sit small over the what (Info: TODO-2), and at the row's end how long it
  has been open ("3d"), grey its first two days,
  amber from two days, red from a week. A command in backticks longer than about 50
  characters shows cut in the what, and in full in a block under it, with
  a copy button.
  The user adds one in the flow's Info tab, the when optional; an agent
  adds one with Leon's `add_todo` tool, which needs both, and refuses a
  to-do that waits for nothing (a step the user can take now belongs in the
  agent's answer); it is told a to-do is not for a ticket's routine
  (merging, deploying, reviewing, checking it worked) either. An agent
  reads the flow's to-dos with `list_todos`, open then done, each with its
  id and the agent that added it; it marks one of its flow's to-dos done
  with `mark_todo_done` (told to, when the user says they did it) and
  removes one with `remove_todo` (when it is no longer needed).
  The user ticks one with its box: it is done at once; a done one opens
  again with its box. The small red bin its row shows on hover removes it
  for good. Either way, a note at the window's bottom right offers "Undo"
  for a few seconds, which puts the to-do back as it was. A double click on
  a to-do's when or what edits it in place, its text where it was: Enter or
  leaving the box saves it, Esc gives up.
- **TODO-2** Info (CTX-1) shows, under the flow's pull requests and issues,
  its open to-dos under "To do", with a box to add one; the done ones fold
  under "N done". Each open to-do is one line, its what cut, so the list
  shows at a glance; a click unfolds it: its whole what, as markdown with
  its line breaks kept, then its when.
  The "To do" heading folds the whole section, in every flow, kept across
  restarts; folded, it still says how many are open.
- **TODO-3** A button at the top right of the main pane, just left of the
  right pane, says how many to-dos are open in every flow; it opens the To
  do page in the main pane, and clicked again there goes back to the place
  before: one foldable card per flow with open to-dos
  (the flow's title and project, marked in its pull requests' colour as on
  its left-pane row; on the right a short bar and how many of its to-dos
  are done, "1/3 done", and "Open flow", which opens it), its open to-dos, each
  marked done there; done to-dos show only in the flow's Info. The user drags a group by its header to move it among the others, as a
  project in the left pane (NAV-2); the order is kept across restarts, and
  a flow given its first open to-do comes last.
- **TODO-4** A flow's row in the left pane shows how many of its to-dos
  are open.

### GitHub

- **GH-2** My issues, at the top of the left pane (with GH-3), grouped by
  their GitHub Project status in the board's order (each status its own
  colour, never shared by two statuses; each group foldable, kept folded
  across restarts), sorted by priority (each priority in its
  board colour), filterable by sprint: the current sprint by default, each
  sprint shown with its dates.
  Clicking one opens its details in a drawer (fields, text, comments, link to
  GitHub). "Start flow" opens the new-flow form in the project whose
  repository it belongs to, the message starting with the issue
  (`owner/repo#12` and a blank line, the caret on it); the flow remembers the
  issue, and the issue then also offers "Open flow". "Start flow" is always
  offered, on a row's hover and in its drawer, even when a flow was already
  started for the issue: each new flow is linked to it too. When the lists
  cannot be read (no GitHub CLI, not logged in), the left pane says nothing:
  the list's page says why, and Doctor shows the problem.
- **GH-3** My open PRs, grouped by repository (each group foldable), with
  their state icon and checks. Clicking one opens its details in a drawer,
  laid out like its GitHub page: title and state pill, who wants to merge
  which branch into which with its labels on the right of that line, while
  it is open and GitHub says its branch conflicts with its base the box
  "This branch has conflicts that must be resolved" (also "Conflicts with
  <base>" on its row wherever it is listed, CTX-1), the checks box (how they went, the failing ones
  named), its description (GitHub's folded sections stay folded) and each
  review thread still open with the code it is on, people as coloured
  avatars, a box to comment. "Files changed" opens its changes over it, in
  the large drawer, read from GitHub so they are exactly what GitHub's own
  "Files changed" shows, whatever is checked out locally; read-only. Its actions (Copilot review, then ready or
  draft) sit left of "Copy link", which puts its
  address on the clipboard, and "Open on GitHub".
- **GH-4** Labels of issues and PRs.
- **GH-5** Request a Copilot review on a PR.
- **GH-6** Post a comment.
- **GH-7** Mark a pull request ready for review, or convert it back to a
  draft.
- **GH-8** Answer a review thread and resolve it, from Leon's view of the PR,
  or both at once ("Reply and resolve"; a failed answer resolves nothing).
  "Resolve as fixed" answers "Fixed" first, then resolves the thread.
  An action's button (GH-5..8) shows it under way the moment it is clicked
  ("Converting to draft…", "Posting…"), a second click does nothing, and its
  notice says how it went once GitHub answers.
- **GH-9** Every reference to an issue or a pull request — in the left pane,
  the right pane, the details drawer, or a GitHub link in a message — opens
  Leon's view of it first, GitHub from there.

### Repository hosts

Leon works with repositories on GitHub and on GitLab (D11). What follows
is the same on both, each through its own CLI; GitLab's differences are
GL-1 to GL-4. A project stays a local folder that needs neither.

- **HOST-1** A folder's host is the one its `origin` points to: GitHub,
  through the GitHub CLI, or GitLab, through the GitLab CLI (`glab`), on any
  GitLab that CLI is logged in to. Each CLI owns its login; Leon holds no
  token. A host whose CLI is missing or logged out shows nothing of its own
  (requests, issues, pipelines, repositories), and Doctor says why
  (DOCTOR-1). Nothing changes for a GitHub repository. Leon says which
  account each CLI is logged in as, on which server, and where that login
  comes from when the CLI says it (an environment variable, the system
  keyring, the CLI's config file). "Log in" runs the CLI's own login in the
  browser: Leon shows the one-time code (with Copy) and opens the page,
  waits, and can cancel; the CLI keeps the login. One login runs at a time.
  On GitLab the user types the server, gitlab.com by default. Logged in,
  Leon reads the accounts, Doctor and the hosts' lists again at once; a
  login that fails says why, with the command to run in a terminal
  instead (Copy), and Leon updates the account by itself once logged in
  there: it reads the accounts again when its window comes back to the
  front (I51).
- **HOST-2** "Repositories": a page listing the repositories the user is a
  member of, on each host they are logged in to, with a search by name.
  Above the list, one line per host: its accounts and servers, or that its
  CLI is not installed and how to install it (Leon installs nothing), with
  "Log in" for a host not logged in, and on GitLab for another server too
  (HOST-1).
  GitLab calls them projects; in Leon a project is a registered folder, so
  the page says "repositories" for both hosts. Each shows whether it is
  here: a project of Leon's, or a member's folder, whose `origin` is that
  repository (HOST-4). One or several are picked and added as projects,
  each cloned first when it is not here (HOST-3). The page is reached from
  where a project is added (NAV-2).
- **HOST-3** Cloning: Leon runs the host's own clone (`gh repo clone`, `glab
  repo clone`), with the protocol and login the user set in that CLI, into a
  parent folder the user picks, the last one offered again. It shows that
  the clone runs, then the project, or why it failed. This is, with
  fetching a diff's base (I22), the only git command Leon runs that writes.
- **HOST-4** A repository is recognised by its `origin`, never by its name:
  a repository already cloned shows as here in HOST-2, and a member of a
  Project workspace whose repository (PW-2) is the `origin` of one of
  Leon's projects is bound to it without asking (PW-3).
- **HOST-5** A folder of a flow whose branch has no pull request or merge
  request shows, in Info, that branch's latest pipeline or checks as a
  request's are shown (CTX-1): passing, running with how many jobs are
  done, or failed with the failing jobs by name.
- **GL-1** A GitLab merge request is shown and handled wherever a GitHub
  pull request is (NAV-6, CTX-1, CTX-2, GH-1, GH-3, GH-4, GH-6 to GH-9),
  under GitLab's own words ("merge request", `!12`): its state (open,
  draft, merged, closed), its pipeline's jobs as its checks, its conflict
  with its target branch, its labels, its description, its open threads to
  answer and resolve, its changes read from GitLab, and the issues it
  closes. Requesting a Copilot review (GH-5) is GitHub's alone.
- **GL-2** "Approve" on a GitLab merge request, from Leon's view of it, and
  that it is approved.
- **GL-3** My issues on GitLab, with GitHub's (GH-2): the issues assigned to
  the user, grouped by repository, each with its labels and milestone;
  "Start flow" and "Open flow" as for a GitHub issue.
- **GL-4** Agents link GitLab issues and merge requests to a flow, and mark
  which must be merged or closed before which (GH-10), with the same
  `link_github` and `list_github` tools, which take GitLab's references too
  (`group/repo!12` for a merge request, `group/repo#12` for an issue).

### Notifications

- **NOTIF-1** Desktop notification, with a short sound, when an agent's answer
  is ready, and when an agent asks a question. A click on it brings Leon
  forward on its flow, as a click on the flow in the left pane does.

### Connectors

- **TOOLS-1** A Connectors view: one table, read-only, with a row per
  service (Slack, Gmail, Metabase…) working in at least one CLI and a column
  per CLI saying whether it works there (as a plugin, an MCP server or an
  account connector), to compare the CLIs; a search by name. Only what the
  user installed or connected is listed, not what a CLI ships or turns on by
  itself. The CLIs are asked at the same time; each column fills in when its
  CLI answers and says it is still checking until then. Then Leon's shared MCP list, which
  every CLI's conversations get (add and remove servers there, I14).

### Settings

- **SETTINGS-1** A Settings view edits the config file: new-flow
  defaults (agent — picked when the project has it —, CLI, model, effort,
  permission), diff auto-fold patterns, the folders of agents and skills (the
  ones Leon finds itself and the ones the user adds, each with how many
  agents and skills it holds), the order in which CLIs are tried for an
  agent's model (EXT-6), changed by dragging the CLIs' boxes. Saved at
  once into `config.toml`, keeping the rest of the file.
- **SETTINGS-2** The app's zoom: 100 (default), 125 or 150 %. Text, icons,
  spacing and widths grow together, so the conversation column and the
  panes keep their proportions; the flow diagram keeps its own zoom. A
  page's column (a conversation, Settings, the GitHub lists, Doctor,
  Connectors) also grows with the window: half the room a wider pane
  leaves goes to it.
- **SETTINGS-4** The editor "Open in …" uses (GIT-7), among those Leon
  finds installed.
- **SETTINGS-3** What a flow opens on when picked in the left pane: its
  Flow diagram (default) or its main conversation, the one the user started
  it with. A flow of one conversation opens on it either way: a diagram of
  one box says nothing. The Flow tab stays either way.
- **SETTINGS-6** A debug mode, off by default, switched in Settings and
  applied at once: Leon writes how long its work takes to `logs/leon.log`
  in its data folder (the core's steps slower than a frame, how long the
  user's actions wait for the core, slow agent CLI starts and blocking
  calls, slow updates and redraws of the window), to find what makes it
  slow. Names and durations only: no message, prompt or diff. Over 10 MB
  at a run's first line, the file moves to `leon.log.1`: two files at most.

### Doctor

- **DOCTOR-1** A doctor view, like `flutter doctor`: Leon's version and setup
  (config, data folder, notifications…), and for each CLI and tool it uses
  whether it is installed, which version, whether it is logged in, and what
  to do when something is missing. A coding CLI not installed, when another
  is, says "Not installed" and that it is optional, neither green nor a
  warning nor a problem; no coding CLI at all is a problem, and so is a
  missing git. The GitHub CLI and the GitLab CLI are each needed only for
  their host (HOST-1): one that is missing or logged out, while a project's
  `origin` is on its host, is a problem, with what to do; with no
  such project it says "Not installed" and that it is optional. Each names
  its accounts and servers ("@you on github.com") and where each login
  comes from, with "Log in" under it (HOST-1). Doctor's icon in the left
  pane carries a dot only for a warning (amber) or a problem (red), none
  when all works. Its first check runs once
  Leon's own tools listen, so it is right at launch. Settings, Doctor and Connectors sit side by
  side at the bottom of the left pane.
- **DOCTOR-2** Usage limits, first in Doctor: for each CLI that said how
  much of the user's plan is used, one bar per window (5h, week…), its
  share — amber from 75 %, red from 90 % — and when it starts again, with
  when the CLI said it ("said 5m ago"). What a CLI said last is kept across
  restarts until it says again: Claude Code says it during a turn, Claude
  Code and Codex also when Doctor runs (at launch, "Run again"); a window
  past its reset shows empty. A model's own window shows too when the CLI
  has one (Claude Code's Fable week), kept until it resets as a turn tells
  it only on that model's turns. Copilot CLI does not say it: its line
  reads "No time windows: Copilot counts AI credits".
- **DOCTOR-3** Updates: Leon checks for a newer release at launch and once a
  day. Doctor then shows that it is available (which version, which one runs,
  a link to its release notes), and its icon in the left pane carries a blue
  dot (a warning or a problem keeps its own colour). On macOS, "Update"
  downloads it, checks it is Leon's own (same checksum as GitHub gives, signed
  and notarized by the same developer), puts it in place of the Leon that
  runs, then offers "Restart Leon"; agents keep working through the restart.
  Elsewhere, only the link. Without the GitHub CLI logged in, Doctor says it
  cannot check.
- **DOCTOR-4** CLI updates: for each installed coding CLI, Doctor says when
  a newer version is out (amber, with the dot on Doctor's icon). The user
  can let Leon manage a CLI, chosen per CLI in Doctor: "Install with Leon"
  on a missing one, "Let Leon update it" on one they installed. Leon
  installs it with its vendor's official installer and, when a newer
  version is out, offers "Update", which updates it the way that installer
  supports. Doctor shows what the installer or updater says; Leon then reads
  the CLI's version and its models again, so the new models show without
  restarting Leon, and an install after which the CLI is not found failed.
  A CLI Leon does not manage only gets the notice.

### Usage

- **USE-1** Usage stats: plan limits stay as they are (DOCTOR-2); for a CLI
  not on a subscription, its cost and credit usage: Claude Code's cost under
  each answer only when it runs on an API key (on a subscription it is only
  what the API would bill); the credits Codex's account has left, in
  Doctor's usage card, when it has some. Copilot CLI runs on a subscription.
- **USE-2** A flow's figures in one line, to compare flows: "Copy stats" in a
  project's right-click menu puts on the clipboard one tab-separated line
  per flow of the project, under a header line: flow, started, CLI, map
  (given or not, PW-9), conversations, members visited (PW-12), your
  messages, tool calls, input tokens, output tokens, cost, noted and undone
  (PW-14). `leon stats` prints the same lines in a terminal. The figures are
  the ones the Flow tab's bar sums (FLOW-4).

### Project workspace

A **Project workspace** is a project whose folder holds what is known about
several other projects, its **members**, and the agents that work across
them (D10). The user starts flows in it; their agents go to the members,
already knowing them.

- **PW-1** A project is a Project workspace when its folder has the shared
  file (PW-2). Its flows, and the agents and skills of its `.agents/`, work
  as any project's, also for an agent started in a member. Any folder can be
  one; without git it has no diff to review and no profile's age (PW-15).
  One project can be a member of several Project workspaces.
- **PW-2** The shared file, `.leon/workspace.toml`, versioned: the Project
  workspace's name and its members, each a name, an optional role and an
  optional group, and where it comes from: its repository's address, read
  from its `origin`, and its folder inside that repository when it is not
  the root. Leon writes the members there, keeping the rest of the file,
  and never a path of this machine. A file from a newer Leon, or one it
  cannot read, shows a notice and gives no map: the project works as an
  ordinary one.
- **PW-3** A member is a working directory: a repository's root or a folder
  inside one, several possible in one repository. Each machine binds a
  member to a folder of its own: without asking when one of Leon's projects
  has the member's repository as its `origin` (HOST-4), else from a dialog
  in the Project workspace's right-click menu and from its page (PW-15):
  each member with its folder or "not on this machine", the folder picker
  to set it, and "Clone" when its repository is known (HOST-3). Removing a
  project from Leon (NAV-2) unbinds it. A project added that is a Project
  workspace says so at once: its name, how many lessons its agents are
  given, and which members were bound to which folders (I61).
- **PW-4** Creating one opens its page (PW-15) on three steps. The folder:
  picked or created, where Leon puts the shared file, a starter `AGENTS.md`
  and the empty folders of PW-5; no git command (D4). The members: picked
  among the user's projects or added as folders, each with a name (its
  folder's, to change), an optional role and group. The baseline: import
  what exists (PW-7), discover the projects (PW-8), or write the profiles
  by hand. Creating one starts from where a project is added (NAV-2).
- **PW-5** What is known is kept as one Markdown file per item, at the
  folder's root: `projects/` (a profile per member, PW-6), `lessons/`,
  `decisions/`, `features/` (a note per feature that crosses members) and
  `records/` (PW-13). Each file has a short header (kind, which member,
  group or all it is about, date, source, status), then one line that says
  it all, then the detail. Files other than profiles are named by their date
  and title. A decision holds its context, the decision in the user's
  words, the options considered and the consequences.
- **PW-6** A member's profile: what it is, what the user calls it, what it
  owns and which members it uses (its summary); where things are; its
  contract files; each member it uses with the file where the call is; how
  to build and test it; where it runs, when it does (which branch goes to
  which environment); its own guides; and what was learned since (PW-14).
- **PW-7** "Import what exists": one flow the user watches, in which an
  agent turns the maps, registries and guides the folder or its members
  already hold into the files of PW-5, and lists the long rules that should
  become skills.
- **PW-8** "Discover the projects": one flow the user watches. Before it
  starts, Leon says what will run: how many agents, on which CLI and model.
  Its first agent starts one agent per member, ten at a time. Each reads
  first what the project already says (README, `AGENTS.md` or `CLAUDE.md`,
  manifests, interface descriptions, compose or deployment files, a service
  catalog file, its own decision records) and answers in the profile's
  shape, a path for each claim, "unknown" in place of a guess. The first
  agent compares the answers, writes the profiles, notes a lesson for each
  word that misleads, and lists what the members disagree on as questions
  for the user. "Discover" on one member runs it for that member alone.
  Leon never starts either baseline by itself.
- **PW-9** The map: every conversation started in the Project workspace's
  folder is given, with Leon's own rules (CTX-3) and the same way in every
  CLI: its name and how many members it has; each member with its folder on
  this machine or "not on this machine", what it is, what it is called, what
  it owns and what it uses; what is not a source (the members' worktrees
  unless asked, copies inside the folder); how to go about a task (choose
  the members by what the user calls them and what they own, read their
  profile, start an agent in each with its path, and not explore a project
  to find out what it is); the lessons' one-liners; how many feature notes
  and decisions there are and where; the newest records' titles; and a
  reminder to note what it learns (PW-13).
- **PW-10** A conversation of a Project workspace flow started in a member
  is given that member's view: what it is, where things are, its contracts,
  which members use it (worked out from the other profiles, with the file
  when they give one), how to build and test it, its guides, the lessons
  about it, the Project workspace's folder, and the same reminder.
- **PW-11** What is given stays within a budget: 75 lines in the Project
  workspace's folder, 20 in a member's. Past it the map shrinks by itself:
  four lines per member, then one, then one line per group with its
  members' names; the oldest lessons stay in their files and are no longer
  given. A line from its files past 200 characters is cut (I60). The page
  says what was left out.
- **PW-12** "Projects touched" in the Info of a Project workspace flow: each
  member as changed (an agent edited a file there, or a commit was made
  there during the flow, read from git whatever its host), checked (an
  agent worked there and changed nothing) or not visited.
- **PW-13** Agents of a Project workspace flow note what they learn with
  Leon's `remember` tool: a lesson (the user corrected the agent, or a rule
  would have saved it time), about the whole, a member, or one of the
  Project workspace's skills; a decision (the user chose between options,
  or gave a direction); a fact about a member (verified, and missing or
  wrong in its profile); a feature that crosses members; or a record (a
  dated account of what was done: a release, an audit, a review, with its
  evidence). The tool refuses a note about this change only given as a
  lesson, one without its source (the user's words, or the file checked),
  and one already kept.
- **PW-14** Everything noted is kept at once: Leon writes the file (a
  lesson, a decision, a feature note or a record of its own; a fact as one
  line under "Learned" in the member's profile). A lesson is given to later
  conversations from then on; one about a skill is added to that skill
  instead, and so read only when the skill is. What a flow noted shows as
  "Learned" in its Info, under its to-dos, and on the page, newest first,
  each opening in full by a click, where it can be edited and saved, and
  each with "Undo". "Tidy what is known" on the page starts a flow in which
  an agent merges lessons, folds learned facts into the profiles and
  retires what is stale.
- **PW-15** The Project workspace's page, in the main pane, a place of
  NAV-12 like To do. Its members: each with its folder, its summary and its
  profile's age (the date it was written and how many commits the member
  got since), with "Import", "Discover", the binding and "Clone" (PW-3). What is
  known: what was learned, newest first; how many lessons, decisions,
  feature notes and records are kept, a click on it opening all of them
  (PW-20); what the budget left out; how much
  every conversation is made to read (the lines Leon gives, and the size of
  the folder's own `AGENTS.md` and `CLAUDE.md`). Work in progress: its
  flows by state, their to-dos, and what its members got from them: the
  commits, the pull requests or merge requests, and their branches'
  pipelines (HOST-5). The numbers: USE-2's figures, month by month.
- **PW-20** What is known, a page of each Project workspace in the main
  pane, a place of NAV-12, opened from its page (PW-15): a section per kind
  (profiles, lessons, decisions, feature notes, records), each item with
  its line, what it is about and its date, newest first, a retired one
  marked so, and a file Leon cannot read with why. A click opens the whole
  file, its header included, where it can be edited and saved; Leon saves
  it only while the file is as it was opened and when it can still read
  it, else says why. Every item but a profile has "Retire": its status
  becomes `retired` and it is no longer given (PW-9, PW-10). Every item
  has "Delete", which removes its file after a confirmation; what a flow
  noted in that file leaves its "Learned" (PW-14). Retire and Delete
  refuse a file changed since the page listed it.

### Later

- **SCHED-1** Scheduled tasks — nice to have, last milestone.
- **GIT-6** Buttons for frequent git requests (commit, push, rebase…) that send
  the request to the agent as a message. Until then, the user asks the agent.

### Agents, skills, tools

- **EXT-1** Generic: a new user adds their own agent files and skills; no code
  change.
- **EXT-2** Agents, skills and tools (MCP servers, plugins) defined once, used by
  every CLI.
- **EXT-3** Today's standards, no invented formats.
- **EXT-4** Generic agent files, not tied to one CLI: `~/.agents/agents/` and a
  project's `.agents/agents/`, one Markdown file per agent (frontmatter
  `name`, `description`, optional `model` and `tools`; the body is its
  instructions). Leon also reads `.claude/agents/` and `.github/agents/`;
  on a name clash `.agents/` wins. Leon bridges each file to the CLI that runs
  it; how is documented for users.
- **EXT-5** Generic skills: `~/.agents/skills/<name>.md` and a project's
  `.agents/skills/`. Every CLI sees them and loads one only when the agent
  needs it (names and descriptions first). An agent names a skill in its text
  if it must use it; there is no skills field.
- **EXT-6** An agent file's `model` picks the CLI: the first CLI that offers
  that model, in an order set in Settings (default Claude Code, Codex,
  Copilot CLI). Also for an agent another agent starts. Without a `model`,
  the form's or the calling agent's CLI and model.
- **EXT-7** An agent file's `tools` limits what the agent can do, in GitHub's
  custom-agent words (`read`, `search`, `edit`, `execute`, `web`, `agent`,
  `todo`; Claude Code's tool names are understood too). Without `tools`, the
  agent has every tool its CLI has; MCP tools are never limited.
- **EXT-8** Shared instructions: `~/.agents/AGENTS.md` goes to every agent, in
  every CLI, like a `CLAUDE.md` for all of them. A project's own `AGENTS.md`
  stays with the CLIs, which read it themselves.

### Platform and quality

- **PLAT-1** Builds and runs on macOS, Linux and Windows.
- **QUAL-1** Fast and very responsive — Zed is the reference.
- **QUAL-2** Small footprint.
- **QUAL-3** Clean, modern UI: one coherent colour theme, no emoji in the UI;
  a repository shows by its name, without its owner (`api#12`, not
  `acme/api#12`).
- **QUAL-4** The usual menus and shortcuts: Quit, Hide, Close, Minimize, an
  Edit menu (macOS dictation and emoji), ⌘N new flow, ⌘, Settings,
  Tab message box, the caret after the text already there (also with Leon
  alone out), ⌘K or / search (Tab and / only outside a text box, where
  they type as usual), ⌘B opens or closes the right pane, ⌘T opens or closes
  the To do page (back to the place before), ⌘[ / ⌘] back / forward
  (NAV-12), Esc
  closes what is open on top. The left and right panes resize by dragging.
- **QUAL-5** Copying from the interface (a code block, the worktree's branch,
  a pull request's link) shows "Copied" for a moment just above where it was
  clicked.
- **QUAL-6** Keyboard shortcuts for most actions, each changed in Settings
  (click it, press the new key). By default Esc stops a running
  conversation, once nothing is open on top; Enter sends a message, adds a
  diff comment to the pending review, and sends the review: one comment is
  typed, Enter, Enter. Where there is room, a button shows its key faint
  after its label ("Send ↵", "Stop esc", "Send review ↵").
- **OSS-1** Open source.

### Game

- **GAME-1** A small game over the whole interface, on a shortcut (⌘⇧G by
  default, again to end it), on macOS and Linux: a one-off run each time it
  starts. While it runs, the top right of the window says the game is on,
  with a very small scoreboard under it: the score is the streak of flags
  reached, and the best streak ever, kept across restarts and updates. A small square, like the
  loader's, appears at a starting point picked at random, and the user moves
  it with A and D, jumps with Space, and drops faster with S; S pressed
  while standing drops it down through what it stands on, and held on,
  on through every line it can without stopping, landing on the next one
  once let go. Esc quits
  the game whatever it is doing. Each key is changed in Settings, where
  Leon's keys have their own section, grouped by where they work (alone and in
  the game, alone only, in the game only). What is visible in the window is the
  ground — text, boxes, buttons, lines — with nothing drawn to show it: the
  square stands, runs, bumps and jumps on what is already there. It can jump
  up through a line of text or a box from below only when there is room to
  land on top within its jump; under a paragraph too tall to clear, or where
  the gap between two lines is too small for it, it bumps its head. With
  the higher jump, or dashing up, it goes up through a paragraph's lines
  together, as many as its jump's or dash's height clears. Some of
  the interface is not ground, so moving around stays easy: the square runs
  from one pane to the next without hitting a wall, and the flow diagram's
  arrows are not ground. Landing on a box of the flow diagram weighs on it:
  the diagram's forces move it and its neighbours while the square stands
  there. Falling off the bottom of the window brings the square back to its
  starting point. A destination is marked somewhere on screen; reaching it
  marks a new one. From 10 points on, each flag must be reached in a
  limited time, shown as it runs out; past it, the flag disappears and is
  marked somewhere else, and the streak falls back to 10. Power-ups sit here and there, picked up by touching them,
  each for a while: a higher jump, a double jump, a glide, a dash (with its
  own key, Shift by default), a wall jump, small (the square half its size,
  so it fits between lines; it grows back once there is room for it) and a
  jet pack (holding the jump in the air flies it up). It should feel like a real
  platformer: tight, forgiving controls (coyote time, jump buffering,
  variable jump height) and a lively square (stretching as it jumps,
  squashing as it lands, leaning and drifting as it runs), with dust,
  trails and celebrations, without sound. The interface stays live while
  playing (agents keep writing); the ground follows what is drawn, frame by
  frame. While playing, the game's keys go to the game only. With the game
  off, it costs nothing.

- **GAME-2** Leon, the game's square, can also come out on its own, on a
  shortcut of its own (changed in Settings, again to send it away): just
  the character, free to move around the interface with the game's keys and
  ground, with no flag, no power-up, no score and no game card — a small
  companion. Settings chooses which power-ups Leon always has when out
  on its own (higher jump, double jump, glide, dash, wall jump, small, jet
  pack; none by default). It takes the keys only while no text box has the focus: in a
  text box, typing works as usual and Leon waits. A key (Enter by default,
  changed in Settings) clicks what Leon stands on, as the mouse would: a
  button, a flow, a tab, a pull request or an issue in a list; two keys (the
  up and down arrows by default) scroll the view Leon is in, as the mouse
  wheel would, smoothly; anywhere in the main pane, on its tabs or its
  message box too, they scroll the main pane's view. Only a text box with the focus makes Leon wait: what its
  click focuses otherwise leaves it the keys. It stays
  out until sent away, and costs next to nothing while it rests.

## Layout *(proposal)*

```
┌──────────────────────┬────────────────────────────────────┬─────────────────────┐
│ PINNED               │ Fix login · pc-fix-login [copy]    │ Info | Changes |    │
│   Release notes    • │ [Flow] Planner  Coder  Reviewer    │ Branch              │
│ PROJECT-A            │                                    │                     │
│   Fix login   (run)• │ transcript (streamed)              │ files               │
│   Add cache  (done)  │ subagents: 2 started, 1 running    │ ─────               │
│ PROJECT-B            │ ┌────────────────────────────────┐ │ diff + line comments│
│   Migrate   (error)• │ │ question card / suggestions    │ │                     │
│                      │ │ message…  [Pasted text · 80 l] │ │ [Send review (3)]   │
│ [+ New]              │ │ CLI▾ agent▾ model▾ effort▾ ... │ │                     │
└──────────────────────┴────────────────────────────────────┴─────────────────────┘
```

- **Status** (NAV-5): idle · running · needs input · error — shown with colour
  and shape, not emoji.
- **Unread** (NAV-4): set when a flow whose messages are not on screen —
  not shown, shown on its Flow tab, or Leon's window not the active one —
  finishes an answer, needs input or fails; cleared when the user opens one
  of its agents' tabs or replies in it.
- **PR badge** (NAV-6): draft · open + checks (pending / passing / failing) ·
  merged · closed. One per folder of the flow (CTX-2): the PR whose
  head is that folder's branch, or one bound explicitly.
- **Tabs** (FLOW-3, FLOW-4): Flow first, then one tab per conversation the
  user talks with or opened: the one shown, then the others from the one
  opened last, then those never opened in start order; opening a tab brings
  the row back to its start. The cross shows on the tab shown and on a
  hovered one; closing the tab shown shows the Flow tab. A closed tab stays
  closed across restarts, and comes back when its conversation is opened
  again (its box, a notification).
  A flow opens on its Flow tab, or on its main conversation (SETTINGS-3).
- **Flow diagram** (FLOW-4, FLOW-6): laid out by forces from who started
  whom and who carries on whose work; straight arrows, bundled by pair of boxes. One line per kind between two boxes, both ways sharing it,
  labelled with its count ("2"); the arrow panel lists each message with its
  time and, on a line going both ways, who sent it. Prompt arrows are
  solid, report arrows dashed, a hand-off line dashed in white, without a
  label, the arrows a hand-off sets loose faint, a question to you is amber, a prompt still being
  worked on is animated. The view refits on its own until you pan, zoom or move
  a box.
- **Branch diff** (GIT-3): `merge-base(base, HEAD)..HEAD`, like a PR;
  uncommitted changes stay in their own tab. The base (the PR's, else the
  remote's default branch) is fetched with `git fetch origin <base>` when the
  flow is opened or its Changes, Branch or folder is clicked, at most every
  five minutes per folder (I22).
- **Auto-fold** (GIT-4): `diff.fold` patterns in the config, global and per
  project; no built-in patterns.

## Milestones *(proposal)*

| # | Milestone | Features |
|---|---|---|
| M0 | UI spike (P1), workspace, CI macOS, Linux and Windows, empty three-pane window, config, storage | PLAT-1, QUAL-* |
| M1 | Claude Code end to end: conversation with an agent, stream, stop, cards, resume | CONV-* |
| M2 | Codex, to prove the CLI abstraction early | CONV-3 |
| M3 | Left pane: groups, pins, unread, status, rename/archive/delete/search, notifications | NAV-*, NOTIF-1 |
| M4 | Agents working together: tabs, counts, flow diagram | FLOW-*, CONV-13 |
| M5 | Git: uncommitted, branch diff, auto-fold, review comments | GIT-1…5 |
| M6 | GitHub | NAV-6, GH-* |
| M7 | Shared agents, skills, tools | EXT-* |
| M8 | Copilot CLI | CONV-3 |
| M9 | Usage stats | USE-1 |
| M10 | Scheduled tasks, git buttons | SCHED-1, GIT-6 |
| M11 | Project workspace: it knows its members and learns | USE-2, PW-1…15, PW-20 |
| M12 | GitLab, discovery and cloning on both hosts | HOST-1…5, GL-1…4 |

## Open

- Scheduled tasks: trigger, what runs, where results land, app open or not?
  *(still to define)*
- Remote projects over SSH, as in Zed *(maybe, later)*.
