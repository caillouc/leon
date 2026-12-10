# Design

How Leon looks and moves. Every screen follows this; a change to the look
changes this file in the same change. Values are the code's: the theme in
`crates/leon-ui/src/theme.rs`, shared pieces in `crates/leon-ui/src/widgets.rs`.
A new colour, size, shape or component not listed here is asked to the
maintainer first.

## Principles

- **Calm and dense.** One dark theme (QUAL-3). Text and lines carry the
  screen; colour is kept for what means something.
- **Colour means a state.** Each meaning has one colour, everywhere (below).
  Never a colour for decoration; never red for anything but an error.
- **Shape backs colour.** A state reads without colour too: its icon or
  shape differs. No emoji.
- **One way per thing.** A button, a card, a pill, a status mark look the
  same on every screen. Reuse the shared function; add one when a pattern
  appears twice.
- **Sizes grow with the zoom.** Every size goes through `theme::rem(px)`,
  the size in pixels at 100 % (SETTINGS-2). Only the flow diagram (its own
  zoom) and GPUI's pixel-only APIs use `px`.

## Layout

- Three panes: **left** 268 (200–480), **main** at least 420, **right** 440
  (320–900; dragged under 200 it closes). Panes resize by dragging their
  edge.
- Every pane's top row is **48** high (`HEADER_HEIGHT`) with a hairline
  under it, so the dividers line up. A page's header is `pane_header`:
  title 15 semibold, a muted subtitle, actions on the right.
- **Page columns** are centred with `widgets::centered(base, …)`: `base`
  wide plus half the room a wider pane leaves; all of a narrower one.
  Bases: conversation and its message box 860 (`theme::COLUMN`), Settings
  760, Doctor 820, Connectors 820, GitHub lists 880, the To do page and a
  Project workspace's page 880, the new-flow page 680.
- **Start pages** (a new flow, after GitHub Copilot's app): vertically
  centred, Leon's bicorne (the app icon's hat alone, `leon-hat.png`, 160
  wide, 64 above the box), then the message box, then quiet pickers and the agent's
  description under it. No labelled form.
- **The right pane** shows on a flow only; every other screen (Settings,
  Doctor, Connectors, the GitHub lists, the To do page, a Project
  workspace's page, a new flow) leaves it
  out, and a flow shows it again as it was. Its tabs at the header's height (48), the close
  button at their right. Info is the whole flow's: PR rows under a
  "Pull requests" section label ("Merge requests" on GitLab, both words
  when the flow has both: `host_words`), a folder's branch without one
  last in that group (`gh_rows::branch_row`: the row's look, the branch
  icon faint, the branch as title, its repository and CI indicator under
  it, no click; HOST-5), then issue rows under "Issues", no box;
  each group's merge rail first, when agents marked an order in it; on a Project workspace's flow, "Projects touched" next, then the to-dos, then "Learned" (PW-14). On Changes and Branch, one line (36) under the tabs names
  the worktree they show, as Zed's two pickers — folder icon, the
  repository (a title picker when the flow works in several), its worktree
  by branch (a branch picker, mono and muted, when that repository has
  several: branch names only, "main · <branch>" for the repository's own
  checkout), shrinking first when the pane is narrow, then two icon
  buttons: copy the branch, and open the worktree in the editor (external
  link, with "Open in Zed" beside it from a pane 400 wide, the icon alone
  below).
- **A diff drawer** lists its files down its left side (280 at first,
  dragged from 160 to 640 by its right edge, `panel`), the same rows as the
  Changes and Branch tabs; the diffs fill the rest. Its header: the title,
  the summary, then at its right "Open this worktree in Zed" (a flow's own
  diff) and the Unified / Side by side choice; a pull request's adds, under
  it, why it is read-only (12 muted). A diff line's number
  columns fit its file's widest number (a digit 7, plus 8); a comment, being
  written or pending, starts where the code starts and runs to its end,
  side by side too, its box one line high at first with Cancel and "Add to
  review" at its right, centred on its height. Scrolled into a file, a copy of its header
  stays at the top of the diffs, on the window's colour with 8 above and 4
  below, without the header's top gap, until the next file's header comes
  (`diff_sticky`).
- **The left pane's bottom row** (Settings, Doctor, Connectors): each its
  icon 14 and name 11.5 on one line, centred, 4 above and below.
- **Drawers** (a PR or issue, a diff) open over everything: 84 % of the
  window wide, at most 1400, 90 % high, on a dimmed backdrop (`scrim`).
  Close button top right; a click outside or Esc closes them. A dialog
  (`drawer::dialog`) is a drawer narrower, as high as what it holds, at
  most 90 %.

## Spacing and shape

- GPUI's scale, in steps of 4: `gap_1` 4, `gap_2` 8, `gap_3` 12, `px_3` 12,
  `px_4` 16. Rows: 5–8 vertical padding; cards: 12–16 inside, 12 between.
  In the left pane, 16 above each project, so its flows read as its own:
  a project's name is a heading (12.5 semibold, `fg_muted`, its folder
  icon), its flows set in 14 under it, their titles bright; a pinned flow
  sits at the pane's edge.
- Radii: 4 small controls and chips (`rounded(rem(4))`), 6 buttons and rows
  (`rounded_md`), 8 cards (`rounded_lg`), 12 drawers and Doctor cards
  (`rounded_xl`), full for pills and dots.
- Hairlines are 1 (`border`); a card's or menu's edge `border_strong`.
- A text box never turns blue when focused: its edge stays as it was (the
  library's focus ring is `border_strong`); the caret shows where typing goes.
  What needs the user shows by its icon and pill; on the flow diagram, its
  box's whole outline takes its colour too. No row carries a coloured edge,
  and a PR, an issue or an agent never carries a permanent colour bar: its
  icon or name in its colour says it.

## Typography

- The system font; **mono** (`theme::MONO`: Menlo on macOS, Consolas on
  Windows, DejaVu Sans Mono elsewhere) for
  code, diffs, paths, branches, references (`api#12`) and model ids.
- Sizes, by role:

| Size | Role |
|---|---|
| 21 / 17 | A PR's title / an issue's title in their view |
| 15 | Pane title (`pane_header`), the flow's title, a form's title |
| 14 | Card and drawer titles |
| 13–13.5 | Body text, group headings |
| 12.5 | Rows, secondary body, notes in cards |
| 12 | Buttons, controls, meta lines |
| 11.5 | Row meta (under a flow's title), small headings |
| 11 | Chips, counts, mono details |
| 10.5 | Section labels (uppercase, faint: `widgets::label`), pills |

- Weights: semibold for titles and for what needs the user; medium for a
  name to stand out (an agent, a question); regular otherwise.
- Text is cut with an ellipsis on one line, never wrapped in rows.

## Colour

The palette is GitHub's Primer dark, as GitHub Copilot's app uses it
(GitHub theme, v1.4.3): its names in brackets. Tokens (`theme.rs`), never a
hex elsewhere except GitHub's own label colours and the agent palette:

| Token | Hex | GitHub | Use |
|---|---|---|---|
| `window` | 0d1117 | bgColor-default | Window, main pane, cards in a side pane |
| `panel` | 151b23 | bgColor-muted | Side panes, Doctor cards |
| `surface` | 212830 | control-bgColor-rest | Raised: inputs, the message box, buttons |
| `surface_2` | 262c36 | control-bgColor-hover | Hover, chips |
| `overlay` | 010409 | overlay-bgColor | Menus, pickers' lists, hover lists |
| `border` | 3d444d at 60 % | borderColor-default | Hairlines |
| `border_strong` | 3d444d | button border | Cards, menus, buttons |
| `fg` / `fg_muted` / `fg_faint` | f0f6fc / 9198a1 / 656c76 | fgColor-default / muted / disabled | Text: main / secondary / hints, labels, idle |
| `accent` | 4493f8 | fgColor-accent | Selection, primary button, links, **working** |
| `accent_soft` | 388bfd at 15 % | bgColor-accent-muted | Selected row, chosen segment |
| `warn` | d29922 | fgColor-attention | **Needs you**: a question, a decision; checks running; 75 % used |
| `ok` | 42a353 | fgColor-success (3fb950), a shade calmer (asked) | **To review** / done, success, open PR, "You" |
| `err` | f85149 | fgColor-danger | **Error**: failed, failing check, closed PR, conflicts, 90 % used |
| `merged` | ab7df8 | fgColor-done | Merged PR |
| `add_bg` / `del_bg` (+ gutters) | 2ea043 at 20 % / f85149 at 18 % | diffBlob, a little stronger | Diff lines, kept stronger than GitHub's (asked) |
| `scrim` | 010409 at 60 % | overlay black | Behind a drawer |

- Code in diffs takes GitHub's code colours ("prettylights": keyword ff7b72,
  string a5d6ff, constant and number 79c0ff, function d2a8ff, type ffa657,
  tag 7ee787, comment 9198a1), in `syntax.rs`.
- A tinted box is its colour at 12 % with an edge at 35 % (a problem's fix
  in Doctor); a pill is its colour at 18 % with the colour as text.
- **Agents** get a colour from `theme::agent_color` (8 of GitHub's label
  colours, in start order),
  the same in the diagram, tabs and name pills.
- **Board columns** get `theme::status_colors`: backlog grey, to do blue,
  in progress amber, review green, done purple; never red.
- **GitHub labels** keep GitHub's colours (red shown as a deeper orange).

## Status

One vocabulary for an agent, a flow and a check:

| State | Mark | Colour | Flow box outline | Pill / text |
|---|---|---|---|---|
| Working | the jumping square (loader) | accent | — | "Working…" |
| Needs you | message icon; filled square | warn | amber | "Needs you" |
| To review | square check | ok | green | "To review" |
| Error | square cross; filled square | err | red | "Stopped with an error" |
| Idle | outlined square, faint | fg_faint | — | when it was last active |

- **Status marks are small squares**, radius 2: a conversation's
  (`widgets::status_dot`, 9), any other state's (`widgets::mark(colour,
  size)`: a check's result 6, a board column 7–10, "connected" 8), the square
  icons (12–15) and the loader.
- **Doctor's checks**, each row and its card's header (its worst check):
  square check in `ok` (works), `triangle-alert` in `warn` (a warning),
  square cross in `err` (a problem), `info` in `fg_faint` (a fact): a
  warning and a fact differ by shape, not only colour.
- **Round is never a state**: notification dots (unread green, Doctor's
  worst finding — amber for a warning, red for a problem, else `accent` blue
  while a newer Leon is out (DOCTOR-3), none when all works — a folded project with something for the user), avatars, number
  badges.
- GitHub's own shapes stay: the issue and pull request icons, in GitHub's
  state colours (open green, draft grey, merged purple, closed red).
- Usage bars: accent, amber from 75 %, red from 90 %.
- Needs you, while an agent's questions wait (CONV-25): the flow's line in
  the left pane and its box's pill say how many, "6 questions for you",
  in place of "Waiting for your answer".

## Components

Use these; do not restyle them in place.

| Component | Function | Look |
|---|---|---|
| Button | `widgets::button` | 12 text, `surface`, `border_strong`, radius 6 |
| Primary button | `widgets::primary` | `accent` filled, `on_accent` text |
| Key hint | `widgets::with_key` | a button's shortcut after its label at 60 % opacity, in the label's colour, gap 4: "Send ↵", "Queue ↵", "Start ↵", "Stop esc", "Send review ↵", "Send 2 answers ⌘↵" (QUAL-6); keys as `keys::label` writes them (⌘⇧O; ↵ for Enter, esc for Escape) |
| Drag to reorder | `on_drag` / `on_drop`, `widgets::moved` | Projects: the project's line, folded, lifted (accent border, `surface`, shadow, closed hand), follows the mouse up and down only, in the pane's column, tilting with its speed about where the hand holds it (at most 4°, the far end lagging: `/` going down, `\` going up), rocking back level through the other way when the mouse stops (`drag_line.rs`: GPUI turns no box holding text, so the line is drawn in 2 px upright strips, each moved up or down); its place in the list stays empty from the drag's start and moves as it passes the others: it goes before the one under the mouse on that one's upper half, after it on its lower half (never by where that one shows, so the order holds still as the list makes room); a drop anywhere in the pane keeps that order. To do page groups: the same, by their header, the line as wide as the group (its project's mark, title, open count). CLI order: a lifted copy follows (accent border, `surface`, shadow, closed hand), the box under it is tinted `accent_soft`, a drop gives it that place |
| Button under way | `Workspace::act` + `snapshot.acting`; `known_doing` for "Retire" and "Undo" | the same button, its label in "…ing" ("Posting…", "Retiring…", "Undoing…"), at 60 % opacity, a second click ignored, until the action's notice (for Retire and Undo: until what is known, what was noted or the notice changes) |
| Drawer header button | `header_button` (gh_detail) | icon + label, quiet until hovered. A PR's header, right to left: Open on GitHub ("Open on GitLab" for a merge request), Copy link, Files changed, always there from the first frame; then its actions (draft, merge…), which come with its details, on their left, so nothing moves under the mouse when they appear |
| Small text action | `widgets::text_action` | 11.5, muted, hover `surface_2` and `fg` ("+ Add project", which opens a menu at the click, "Remove", "+ Add folder", "Members' folders", "Choose folder…", "Import what exists", "Discover the projects", a member's "Discover", "Cancel" on the baseline's card, "Open in Zed" at the end of a diff's file header, "Mark as unread" at the right of a flow's title bar, hidden when already unread, "Skip the rest" on an answer sheet, "Answer" at the right of a top-level list item of an agent's answer, shown while the item is hovered, its room kept: `answer_items`, CONV-26) |
| Segmented choice | `widgets::segmented` | options side by side, chosen one `accent_soft` |
| Section label | `widgets::label` | 10.5 uppercase faint |
| Scrollbar | `gpui_component::scroll::Scrollbar` | the widget library's, in its colours from `theme::install`; shown only while what it scrolls overflows (the answer sheet's questions) |
| To-do row | `todos_view`, `todo_info` | Info: an open one is one line (12 in, 6 above and below, radius 6, `surface` on hover): its box, its what as plain text cut with an ellipsis (13), its bin on hover, a faint chevron 13; a click on the text or the chevron unfolds it on `surface`: its whole what (as below), then its when 12 `fg_muted`, each editable in place; a done one as on the page but without the line. On the To do page, each under a `border` line (11 above, 12 below, 14 in like its card's head): its box 16 (open: muted square; done or ticked: green checked), then "WHEN" (10.5, faint, as section labels) on the when's first line, the when 13 `fg_muted` wrapping beside it, over the what (13.5, markdown with line breaks kept; a command in backticks over 52 characters cut to its first 26 and an ellipsis, in full in a code block after the what: `todo_text`); the what alone when it waits for nothing; then, on the To do page only, how long it has been open as a pill (`widgets::pill`, "3d", `left::ago`): muted its first two days, `warn` amber from two days, `err` red from a week; on hover a small red bin (`trash-2` 13, `err`) at its end that removes it; done: plain, struck through, muted. Ticked or binned, it goes at once, and the undo note shows (below). A double click on its when or what turns that part into an in-place edit (below). To do page: a `panel` card per flow, radius 12, `border`, like Doctor's: its head 14 in (chevron, mark, title 14 semibold, project 12 muted, then a 36 × 3 bar of the done share in `fg_muted` on `surface_2` and "1/3 done" 12 muted, then "Open flow"). Info: under the PRs and issues, "To do" (a fold toggle: chevron 15 then the label; folded, the open count faint after it, the whole section hidden, the same in every flow), then a row like a to-do's: a faint empty box, "When…" over "What to do", Enter in either adds it, then "N done" folded |
| Projects touched row | `touched_info` | Info, on a Project workspace's flow (PW-12), under the section label "Projects touched": each member in the shared file's order, one line as a folded to-do's (12 in, 6 above and below), no hover: the to-do's box 16 (changed: green checked; checked or not visited: muted square), the member's name 13 cut with an ellipsis, then at the right "changed", "checked" or "not visited" 12 `fg_muted` |
| Learned row | `learned_info::learned_section` | Info, on a Project workspace's flow that noted something (PW-14), under the section label "Learned", after the to-dos: what the flow noted and was not undone, nor its file deleted on What is known (PW-20), newest first, one line as a "Projects touched" row's (12 in, 6 above and below), radius 6, `surface` on hover, no box: its line 13 cut with an ellipsis, at the right its kind ("lesson", "decision", "fact", "feature", "record") 12 `fg_muted`, then "Undo" (a text action, its click its own). A click elsewhere on the row (here or on the page's "What is known", there `surface` on hover across the card's row) opens the Learned dialog |
| Learned dialog | `learned_edit::render_learned_edit` | a dialog (`drawer::dialog`, 640 wide at most): its title 14 semibold "Learned · lesson" over its file and flow 12 muted; under it, 16 in and 12 above and below, a message box (`composer::message_box`) holding the item's whole text (a file's line, a blank line, its detail), 6 to 18 lines high, with "Cancel" (`button`) and "Save ⌘↵" (`primary` with its key hint; "Saving…" at 60 % while saved); a line added to a file (a fact, a lesson about a skill) is one line: its box as high as its text, Enter saves ("Save ↵"); under the box, why it was not saved, 12 `err`. A file of What is known (PW-20, `open_known`) opens in the same dialog: its title "What is known" over its file, its whole text, header included, always several lines; one Leon cannot read says why under the box from the start ("Leon cannot read it: its header has no kind"). Esc and Cancel give up; a click outside closes it only while the text is unchanged; while it is saved, only the answer closes it |
| To-dos button | `todos_view::todos_corner` | at the main pane's top right (headers keep 72 free): list icon 15 + how many are open, quiet until hovered, `accent_soft` on the To do page it opens. On a flow with the right pane closed, the button opening that pane (`panel-right` 16) sits right of it, the flow's header keeping 36 more free |
| In-place edit | `widgets::in_place` | a flow's name in its row, a to-do's part, a member's name, role or group: the text box with no border and no focus ring, on `surface_2`, radius 4, its text at 13 exactly where the text was (its 4 inset taken back), growing with its lines |
| Repositories page | `repositories_page::render_repositories` | a page like the To do page (HOST-2), a place of NAV-12, opened from "+ Add project"'s menu ("From my repositories…"): `pane_header` "Repositories" with how many and the hosts, "Clone and add N" (`primary`, once some are picked; "Add N" when none needs a clone) and "Refresh"; each host's login (Host login, below); a search box (`Input`); then one foldable group per host (`Workspace::group`, title 13.5 semibold, the host's name), its rows by path: the to-do's box at 14 while it can be picked (muted square; picked: green checked), the path mono 13, what it holds 12 muted, then "Here", "In a Project workspace member's folder" (pickable: added with no clone) or "Cloning…" 12 muted, or "Could not clone it: …" 12 `err`; a click on a row picks it or not. "Clone and add" asks for the folder to clone into with the system's picker; past 200 rows, "N more: search to narrow the list." as an empty state |
| Host login | `host_login::host_lines`, `Workspace::doctor_login` | On the Repositories page, above the search, one line per host (gap 8): its name 13 semibold, 64 wide, then its accounts 12.5 muted, one a line ("@dev on github.com · kept in the system keyring"; a refused one in `err`), or what stands instead 12.5 muted ("Checking…", "Not logged in", not installed and how to install it), then at its right "Log in" (`button`), after the server's box (`Input`, 200 wide, "gitlab.com" as placeholder) on GitLab; no "Log in" on either host while a login runs. Under it while its login runs: the loader 12 in `accent` and "Log in to <server> in your browser…" 12.5 muted, "Cancel" (text action); "One-time code" 12.5 muted, the code mono 13 semibold and the copy button; the page as a link (12, `accent`, `fg` on hover). Failed: "Could not log in to <server>: …" 12.5 `err`, then "Or in a terminal:" 12.5 muted, the command mono 13 and the copy button (only "Could not log in: …" when what was typed is no server). In Doctor, the same "Log in" and login close a host's card, after a `border` line, 16 in, 8 above and below; its accounts are the card's checks |
| To do page | `todos_view::render_todos` | a page like the GitHub lists: `pane_header` with "N open", then one foldable group per flow, in the user's order, dragged by its header (`Workspace::group_with`, no count: its mark in its pull requests' colour, `flow_prs::prs_color`, as on its left-pane row, `fg_faint` without any; title 13.5 semibold and project faint, a click on them folding the group as on the rest of the header; on the right "1/3 done" 12 faint and "Open flow" (`gh_rows::flow_link`), the one way to open the flow from there), its open to-do rows; no done ones (they show in the flow's Info) |
| Project workspace page | `workspace_page::render_project_workspace` | a page like To do (PW-15), opened from its project's menu ("Open Project workspace") or when one is created: `pane_header` with its name and "Project workspace · N members", then cards as To do's groups (`rounded_xl`, `panel`, a `border` edge; head 14 in, 11 above and below, title 14 semibold, its actions on the right; each row under a `border` line, 11 above, 12 below, 14 in). "First steps" (`first_steps::steps_card`), until every member has a profile: three rows, the to-do's box 16 (done: green checked; to do: muted square), "1. The folder" 13.5 medium over where it stands, 12.5 muted (the folder mono); the baseline's row has under it the text actions "Import what exists" and "Discover the projects". "Members": on its head, once the first steps are gone, those two actions, then an inline picker "Add a project" (the user's projects not bound yet), "+ Add folder" and "Members' folders"; each member (`members_view::member_row`): its name 13.5 semibold over its role and group 12 muted ("Role", "Group" faint while empty), each edited in place on a click (`widgets::in_place`, Enter or leaving saves, Esc gives up), then its profile's summary, a line each, 12 muted (what it is, "Called: …", "Owns: …", "Uses: …") and its age 12 faint ("Written 2026-12-04, 3 commits since", only once git told it), or "No profile yet" 12 faint; at the right its folder, mono 11.5 muted, or "not on this machine" 12 faint, then "Discover" (when on this machine) and "Remove". "What is known", under the members (`known_view::known_card`), "Tidy what is known" (a text action) on its head: first two rows 12.5 muted, what is kept ("Kept: 3 lessons · 1 decision · 0 feature notes · 2 records"; a click on it, `surface` on hover across the card's row, opens What is known, PW-20) and what every conversation started there reads ("Every conversation started here reads the map Leon gives, 42 of 75 lines · AGENTS.md, 120 lines", or "· no AGENTS.md or CLAUDE.md"); then what its flows learned (PW-14), newest first, each a row: its line 13.5 over "lesson · lessons/….md · Retry time" 12.5 muted, "Undo" (a text action) at its right; "Nothing learned yet." (`empty`) without any; then, when a budget left something out of what agents are given (PW-11), one row, 12.5 muted, saying what ("Left out to stay within the budget: the map: what each member owns and uses."). "Work in progress" (`work_view::work_card`), on its head how many flows are in each state, 12 muted ("Needs you: 1 · Working: 2 · Idle: 3"): each flow not archived a row, the most pressing state first (Error, Needs you, To review, Working, Idle), then the latest active: its state's icon 14 as on its left-pane row (`flow_row::attention_icon`), its title 13.5 medium and "Open flow" (`gh_rows::flow_link`, 12) at the right; under it what its members got, 12.5 muted ("atlas: 2 commits · stats: changes not committed"); its open to-dos as in Info (`todos_view::todo_row`); its requests and branches as in Info, under their hosts' label (`widgets::label`, "Pull requests", "Merge requests"; `gh_rows::pr_row`, `gh_rows::branch_row`); "No flow yet." (`empty`) without any. "The numbers" (`numbers_view::numbers_card`): a row a month a flow started in, UTC, newest first: the month 13.5 medium ("2026-12") over its figures 12.5 muted ("2 flows, 2 given the map · 2 conversations · 4 members visited · 2 messages of yours · 2 tool calls · 2.0k in · 200 out · $1.00 · 2 noted, 0 undone"); "Reading the numbers…" or "No flow started yet." (`empty`), or why they could not be read (`problem`). Import, Discover or Tidy asked, a card on top of the page (`baseline_view::baseline_card`) titled "Import what exists", "Discover the projects", "Discover atlas" or "Tidy what is known", "Cancel" and the primary "Start" on its head, says in one row 12.5 muted what will run ("3 agents on Claude Code, Opus 5.5: one in this folder, then one per member, ten at a time."); without a member on this machine it says so and has no "Start" |
| What is known page | `known_page::render_known` | a page like the Project workspace's (PW-20), opened from the counts row of its "What is known": `pane_header` "What is known" with "Platform · Project workspace", then one card per kind, as the page's cards, in their folders' order ("Profiles", "Lessons", "Decisions", "Feature notes", "Records"), no action on their head; each file a row (`workspace_page::item_row`, as a Learned row of the page): its line 13.5 over "retired · billing, gateway · 2026-11-20 · lessons/….md" 12.5 muted (its status only when not kept), newest first; a file Leon cannot read last in its folder's card, its file as its line over "Leon cannot read it: …" 12.5 `err`; at the right "Retire" (an item still given, not a profile) and "Delete" (every row), text actions whose clicks are their own; `surface` on hover, a click elsewhere opens it in the Learned dialog. "Delete" asks first with the system's dialog, as deleting a flow ("Delete “lessons/….md”?", Cancel first). An empty card says "No feature notes yet." (`empty`) |
| Members' folders | `members_view::render_member_folders` | a drawer (PW-3), from the page or the project's menu: its title 14 semibold "Members' folders · League" over "Where each member is on this machine" 12 muted; each member a card row: its name 13.5 medium, its folder as on the page, "Choose folder…" (the system's folder picker); a member not on this machine whose repository is known also has "Clone" (a text action), then "Cloning…" 12 muted, or "Could not clone it: …" 12 `err` before "Clone" again, the Repositories page's words (`Workspace::member_clone`), on its row of the page too (PW-3) |
| Merge rail | `info_rail::rail_view` | Info only, the same for pull requests (under "Pull requests") and issues (under "Issues"), and only for a kind with an order agents marked (GH-10; a pull request only waits for pull requests, an issue for issues); without one, that group is unchanged. First "Next: #412" as an `ok` pill (`widgets::pill`, none when nothing can be done now) then "1 of 3 merged" ("1 of 3 closed" for issues; 12 muted), 12 in, 2 above and 4 below; then each item on the rail, in order, as its usual row set in 24, beside a square 14 (radius 3, edge 1.5, 10.5 bold) level with the row's icon on a 2-wide `border_strong` line 20 from the left: done (merged, or a closed issue, as GitHub shows a completed one), filled `merged` with a ✓ in `window`; next, `panel` with an `ok` edge and its number in `ok`; waiting, `panel` with a dashed `fg_faint` edge and its number in `fg_muted`. The group's other items follow as before |
| State mark | `widgets::mark`, `widgets::status_dot` | see Status |
| Fold header | `widgets::fold_toggle` | chevron 15 + title; folded state saved |
| Empty state | `widgets::empty` | 12.5 faint |
| Error in place of a list | `widgets::problem` | like an empty state, in `err` red: what failed is never taken for "nothing here" (e.g. GitHub could not be read, on the list's page; never in the left pane, where Doctor's dot says it) |
| Pane header | `widgets::pane_header` | see Layout |
| Page column | `widgets::centered` | see Layout |
| Drawer | `drawer::drawer`, `drawer::dialog` | see Layout; each drawer has its own id |
| Card | Doctor's cards: `rounded_xl`, `panel`, header row with icon + 14 semibold title. The To do page's groups and a Project workspace page's sections are cards too, with a `border` edge. Other lists (Info, the GitHub lists, the left pane) are plain rows and sections, never boxed | |
| PR and issue row | `gh_rows::pr_row`, `Workspace::issue_row` | the one look of a PR or an issue in every list (GitHub lists, Info, hover list): icon 16 in its state's colour (an issue's board column's), title medium, `#number` faint at the line's end (`!number` for a GitLab merge request) (no state word, no age); under it a 12 muted line: repository, branch → base, lines, the CI indicator (one, in its state's colour: ✓ "Checks passing", □ "3/13 done", ✗ and the failing jobs' names, each opening its run, ⧄ "Checks skipped"), conflicts, labels. Folded (a merged or closed PR in Info): that first line alone, muted. In the GitHub lists, an issue's details line ends with "Open flow" (the row link) when a flow was started for it, and "Start flow" (a button) floats over the row's right end on hover, always; its drawer's header has both. No card, no colour bar |
| Pill | `attention_pill`, labels | radius full, colour at 18 %, 10.5 semibold |
| Name pill | `name_pill::name_pill`, `name_pill::said` | a conversation's name where another one's words show it: a message's header ("Message from", "Answer from", "For you, from", 11.5 `fg_muted`), a stop's notice, the "Waiting for Pickle · Working" line above the message box: a pill (`widgets::pill`) in its agent's colour among the line's words; hovered, its tooltip |
| Chip | CLI, model, counts | `surface_2`, radius 4, 10.5–11 muted |
| Message box | `composer::message_box` | `surface`, `border_strong`, radius 8: the text, then a row of inline pickers and the action (Send, Stop, Start) kept right; the same in a conversation and a start page. A long paste is a "Pasted text · N lines" token, an image a "[Image #N]" token (no thumbnail), both as the text box draws its tokens; files dragged over it turn its border `accent` |
| Picker | `picker_look(Look::Inline / Field / Title / Branch)` | inline: 12 muted text + caret, in a message box or under it, opens upwards; field: boxed, full width, opens downwards; title: 13 semibold + faint caret, opens downwards; branch: 11.5 mono muted + caret, beside a title. A choice's second line (after `\n`) is faint mono. The list is at least 160 wide, but a title or branch picker's list hugs its choices, no wider than they are |
| File row | `file_rows` (diff_view) | status letter, mono path (muted when reviewed or folded), reviewed / folded / comments tags, lines |
| Reviewed box | `reviewed::reviewed_box` | at the end of a diff's file header, before "Open in Zed": the to-do's box at 14 (open: muted square; ticked: green checked) and "Reviewed" muted, `fg` on hover; not on a pull request's diff (GIT-8) |
| Link in a row | e.g. a check's "Failing ↗" in the PR view, a failed job's name in a row | only the text is clickable, brighter on hover |
| Tool call row | `tool_rows::tool_row` | chevron 12, what it was for (else its name) in `fg`, at most 60 % of the row, the detail's first line muted, cut with an ellipsis, "running" in `accent`; all 12, `err` red when it failed. Open: a `surface` box, `border`, radius 6, mono 11.5, 16 in: the whole detail in `fg`, wrapping, a `border` line, then the output |
| An answer's tool calls | `tool_rows::turn_tools` | at the answer's top, above its text, wherever they came in it: one alone keeps its row; more, one line like a tool row's but all muted, so it never reads as the agent's words: "Ran ×6 · Read ×2 · Slack ×3" (each name and count, in first-call order; an MCP tool counts as its server), "N failed" in `err`, "running" in `accent`; open, their tool rows under it, 20 in (past its chevron and gap) |
| TLDR | `tldr::tldr_view` | "TLDR" or "TL;DR" starting a line of markdown, outside code: the word bold in `ok` (the "To review" green), as written, its paragraph's text beside it (the markdown has no text colour, so the word is drawn apart) |
| Row of short settings | `settings_view::stacked` | New flows' five pickers on one line, five even columns (gap 12), each its name above it (12 muted, gap 4) and its field picker filling the column |
| Shortcut list in Settings | `settings_keys::shortcut_list` | a grid of three columns filling the section (gaps 32 across, 8 down), a cell per action: the action's short label (13 muted, cut with "…"), "Reset" (text action) when changed, then its key as a chip at the cell's end (mono 12, `surface_2`, radius 4, `border_strong` on hover); clicked, the chip reads "Press…" with an `accent` border until a key is pressed or it is clicked again |
| List of short values in Settings | `settings_fold::fold_patterns` | Diffs' fold patterns: each a chip (mono 12, `surface_2`, radius 4) ending with a cross (`x` 11) that removes it; under them a one-line box (420 wide) and Add, Enter adding too; a value refused says why under the box in `err` red; each change saved at once, no Save button |
| Notice in a conversation | `transcript` (`Entry::Notice`, `Entry::Stopped`) | "You answered: …", "Stopped by you" (with what still works for it, each a name pill: "Stopped by you. reviewer 2 is still working: its answer will wait."), a setting changed: 12 faint, left, where a tool row's name starts (20 in, past its chevron and gap), so an answer reads under the tool it allowed; never centred |
| Update card | `update_view::update_card` | Doctor's first card while there is something to say about Leon's own update (none when up to date): a Doctor card, `info` icon 16 in `accent`, the title says the state ("Leon 0.5.0 is available", "Updating to…", "…is installed", "…could not be installed", "Updates" when GitHub could not be asked: "Could not check for newer versions of Leon and the coding CLIs: …", the one place Doctor says it); one row: what it means, muted (the error in `err` red), then its buttons on the right — Update (primary, macOS app only) and Release notes; "Updating…" at 60 %; Restart Leon (primary); Try again and Release notes |
| A CLI's install and updates in Doctor | `doctor::report` (`CliUpdate::check`) | a row of the CLI's own Doctor card, after its first check, its button at the row's end, kept within the row's line. Missing: "Install" (faint fact), "runs its official installer, then Leon updates it", with Install with Leon (primary). Installed: "Updates", what is out then who updates it — a warning (amber triangle, counted in Doctor's dot) while a newer release is out ("0.174.0 is out, you update it"), green when it is the latest ("up to date, Leon updates it"), a faint fact ("Leon updates it", "you update it") when GitHub could not be asked, which Leon's update card says once; Update (primary) only for a CLI Leon manages and a newer release, Let Leon update it (plain button) on every CLI it does not manage. Running: the button under way ("Installing…", "Updating…"), the row saying "this can take a few minutes". What the installer or update printed in the row's tinted box: "The installer said", "The update said", or a failure's "The install failed", "The update failed" in `err` red (the box keeps the row's tint); after an update that left the version as it was, "Still 0.160.0 after the update: another install of Codex may come first on your PATH, or its updater does not offer 0.174.0 yet" instead of "The update said"; then the output, mono 11.5 muted, wrapping, at most 220 high, scrolling beyond |
| Queued message | `queued::queued_lines` | right above the message box, under what the agent is doing (its running commands, subagents, the agents it waits for), one line per message waiting for the answer to end: "Queued" in `accent`, its first line 12 muted, cut with an ellipsis, then "Edit" (none while one is edited) and "Remove" (small text actions). While the agent answers and the box holds text, "Queue" (primary) shows beside Stop |
| Question card | `question_card` | amber edge, "QUESTION" label, title, detail (mono 12.5 on `surface_2`, wrapping, one line each: `$ <command>`, then each path), one button per option (first primary), and on their right, in the same row (wrapping when narrow), a one-line field "Or type your own answer…" (12, framed as a button and as tall: 1 px `border_strong`, radius md; filling the rest, 180 at least) and "Answer ↵" (a button, its key faint) |
| Answer sheet | `answer_sheet` | where the question card sits (under it when both show), the message box still usable under it (CONV-25). `panel`, amber edge, radius 8, 12 inside and between: "QUESTIONS · 6" (10.5 semibold uppercase, `warn`) and at its right "2 of 6 answered" (12 muted); then the questions, scrolling past 320 so the transcript stays in sight, each under a `border` line (12 above): its number (12 faint, 18 wide; a green square check 14 once answered), its title 13 semibold, its context 12.5 muted, its choices as chips then "Not sure" (12, `surface_2`, radius 4, muted, `fg` on hover; picked: `accent_soft`, `accent` edge and text; a second click drops it; a long one wraps in its chip), then its box (`surface`, `border_strong`, `accent` while it has the keyboard, radius 6, text 13, one line growing to 6; "Or in your own words", "Your answer" without choices); a draft goes with its question, one asked again under its number starting empty. While questions start out of sight, "2 more above" over the scroll area and "3 more below" under it (12 muted); while they overflow, a scrollbar always shown at the area's right, in the card's padding, never over an answer box. Tab and Shift+Tab go from answer to answer and on to the message box, Shift+Tab there back to the last answer; the box taking the keyboard scrolls into sight (a question taller than the area to its end, where its box is). Last row: "Skip the rest" (text action), and at its right "Send N answers" (primary, with its key) once one is answered; what was typed stays until the core has sent it. While the sheet shows, the line under it saying what the agent waits for ("Waiting for your answer") does not |
| Hover list | e.g. a flow's PRs (`flow_prs`) | `overlay`, `border_strong`, shadow, 340 wide, body text 13 set on it (it is drawn outside the window's root); PR rows folded to one line |
| A flow's PRs in its row | `flow_prs::flow_prs` | the leading state's PR icon 13 and how many, in that state's colour; in `warn` amber (the running CI indicator's) while an open one's checks run; in `err` red when an open one is blocked (a failed check, a conflict), red first; no separate mark |
| Menu | right-click (`row_menu`), "+ Add project" ("Add a folder…", "Create a Project workspace…", "From my repositories…"), and where to clone once a folder was cloned into ("Into <folder>", "Another folder…", HOST-3) | `surface`, `border_strong`, at the click; a flow's says how long the archive keeps it: "Archive (deleted after 30 days)" |
| Selection menu (CONV-22) | `quote_menu` | the menu's box (`overlay`, `border_strong`, radius lg, `shadow_lg`, 4 inside) in a row: "Comment" (`Chat`) and "Copy" (`Copy`), each an icon button with its label; 12 under where the mouse let go, centred on it |
| Message box markdown (CONV-23) | `draft_markdown` | a quote `fg_muted` italic; a heading and bold bold; code on `surface_2`; the marks `fg_faint`; the caret's line, while focused, unstyled |
| Flash | `flash.rs` | an action's result, top right under the header, 4 s, once |
| Agent tab | `Workspace::tab_button`, `flow_pane::close_tab` | the flow's tab row under its title: its status mark, its name, then a cross (`x` 12, faint, padding 2, radius 4, hover `surface_2`) on the tab shown and on a hovered one, its room kept on the others; the tab shown underlined in `accent`. The Flow tab has no cross |
| Undo note | `todo_undo.rs` | the flash's box (`flash::toast`) at the window's bottom right, 6 s: "To-do done" or "To-do removed", then "Undo" (12.5, accent); a newer tick or removal takes its place |
| Icon button | `widgets::icon_button` | an icon 13 muted, its words 11.5 muted after it when given, 3 around, radius 4, hover `surface_2`: the copy button (`clipboard::copy_button`: a code block, the right pane's branch), "Open in Zed" on the right pane's worktree line |
| Flow box | `flow_card::Card` | 250 × 82, `surface`, radius 10, a 1 `border_strong` edge: a band 27 high in the agent's colour at 13 % (the agent 11 semibold in its colour, "You" as an `ok` pill when the user wrote to it, the model 11 muted at the right), then, 12 in and in the middle of the room left (9 above and below, 7 between its two lines): the name 12.5 semibold and the status pill (`widgets::pill`, its state's colour, "Done" muted, at most 60 % of the line), then the folder icon, the repository in `fg`, "·", the branch icon and the branch mono, 11.5 muted. What needs the user outlines the whole box (1.5) in its colour, in place of the edge |
| Flow diagram line | `flow_paint::Arrow`, `flow_paint::legend` | 1.6 wide (2.8 while its messages are open), head 9: a prompt `accent` solid, a report `fg_muted` dashed 5/4, a question `warn`. "Hands off to": `fg` at 85 %, 2.2 wide, dashed 7/5, one head at the conversation that carries on, no label. The arrows between a conversation and the one that started it, when it carries on another's work: 22 % opacity, their label too. A hovered box of a chain of hand-offs lights up its own (a box in no chain, nothing): what it does not, boxes, lines and labels, at 13 % opacity, at once; the lines between lit boxes in full, faint ones too. Legend at the bottom left: an 18 × 2 bar in each line's colour and its name, "hands off to" last |
| Copied | `clipboard::copy` | "✓ Copied" just above the click, 1.2 s |
| Tooltip | `name_pill` (`About`), GPUI's `tooltip` | the hover list's box (`overlay`, `border_strong`, radius 8, shadow, 8 × 12 in) hugging its lines, 12: one per value, what it is in `fg_muted` (44 wide), the value in `fg`; a name pill's: CLI, Model, Effort, the values the message box's pickers show. Elsewhere prefer visible text |
| Game (GAME-1) | `game.rs`, `game/paint.rs`, `game/hud.rs`, `game/card_view.rs`, `game/fx.rs`, `game/pose.rs` | one layer over the whole window, over menus and pickers too, no mouse but its card's, nothing showing the ground; in pixels, not rems (the game's world is the window's pixels). The square 11, `accent`, corners 2, drawn as the loader's square (`spinner::square_outline`), shaped round the middle of its bottom, with two eyes (1.6 × 2.6, rounded, `window`, 4.2 apart, 1.2 above its middle) that look 1.4 ahead and up to 0.9 up or down and blink; outlined 1.5 around in the colour of the power it has (the one lasting longest), the outline blinking at 4 Hz its last 3 s; `fg` for 0.1 s when it picks one up. The destination a flag 12 high (pole 1.5 wide `fg_muted`, pennant a triangle in `ok`), a beacon ring in `ok` (1 wide). Power-ups 12 marks, each in its power's colour: one triangle up (higher jump, `agent_color(3)` yellow), two stacked (double jump, `agent_color(1)` purple), a flat bar a third high (glide, `agent_color(2)` teal), an arrow head right with a dash behind it (dash, `agent_color(6)` orange), an upright bar with a chevron off it (wall jump, `agent_color(4)` pink), a small square in the middle with the four corners of the whole round it (small, `agent_color(7)` cyan), a pack with a flame pointing down under it (jet pack, `agent_color(5)` green), three 2 × 2 dots going round each at 9. Small, the square is 6 instead of 11 (its eyes and outline with it); a power at work throws two sparks every 12 ms, each shrinking to 1 and 95 % fading out as it slows, its colour changing every third of its life: on the jet pack as it flies a flame under it (from its feet's middle ±2, down at 120–220 ±25 aside, 4 big, 0.18–0.3 s; yellow `agent_color(3)`, orange `agent_color(6)`, then `err`), with dust puffs; dashing a streak back from its back (anywhere on its height, back at 80–180 ±20, 3 big, 0.15–0.25 s; `fg`, then the dash's orange), its afterimages in the dash's orange, and a ring in it (3 to 20, 0.25 s) as it starts; gliding wind off both sides (1 out, up at 30–60 and back at 20–50, 2.5 big, 0.3–0.45 s; `fg`, then the glide's teal); sliding down a wall sparks up off the wall at its feet (up at 40–90, away 10–50, 2.5 big, 0.2–0.35 s; `fg`, then the wall jump's pink). A power's move bursts its sparks (70–150, 2.5 big, 0.25–0.4 s; `fg`, then its colour): a higher jump 10 in a fan down from its feet, a double jump 10 all round with its ring in the double jump's purple, a wall kick 8 away from the wall, shrinking or growing back (small) 12 all round its middle. Dust: squares 2.5 shrinking to 0, `fg_muted`, 45 % fading out; confetti 2 × 3 in `accent`, `ok`, `warn` and `merged`; rings 1.5 wide; afterimages the square in `accent` (the dash's orange for a dash's) at 25 % fading out. "+1" 13 semibold `ok` over a flag reached, rising 20 over 0.8 s; a power's name 13 semibold in its colour, rising 16 over 1 s, as they fade. The game's card, a small window floating over Leon (in rems, as the interface): 230 wide, `overlay`, a 1 px `border_strong` edge, radius 10, `shadow_lg`; it starts at the top right, 16 from the right, under the header and the flash's place (header + 12 + 52), and goes where the user drags it by its title bar, inside the window, kept there for the next game (in memory only). Title bar (10 × 6 inside, 7 apart): a grip "⋮⋮" 10 `fg_faint`, the accent status mark 8 (radius 2), "Game" 12 semibold, then two buttons 20 × 20, radius 5, `fg_muted`, `surface_2` and `fg` on hover: "–" folds the card to its title bar (again opens it), × (the Close icon 11) quits the game as its quit key does. Under a 1 px `border` line (10 in from each side): "SCORE" 10.5 `fg_faint`, the score 22 bold `fg` under it, "best 7" 12 `fg_muted` beside (the best streak, kept across restarts), and at the right, while the flag is timed, a ring 34 (track `surface_2`, 3 wide; the time left 3 wide from its top clockwise) with the seconds 11 bold inside, `ok`, then `warn` from 2 s, `err` from 1 s; nothing there when the flag is not timed. Then a row of chips, one per power running (5 apart, 10 in): 20 high, 7 inside, radius 4, its colour at 18 %, its mark 10, its name and seconds 11.5 semibold in its colour, a bar 2 high along its bottom draining with its time out of the time it had when last picked up; the chip at 35 % every other quarter second in its last 3 s. The card is ground: one solid block. A timed flag (from 10 points) has a ring round it (radius 11, 2.5 wide) that empties clockwise from its top as its time runs out, `ok`, then `warn` from 2 s, `err` from 1 s; its seconds are on the card. A flag may float in the air: it then hovers ±2 every 1.6 s. At 10 points, "Timed flags from now on!" 13 semibold `warn` rises 12 over the square for 2.2 s. Leon out on its own (GAME-2) is the same square with none of the rest: no flag, power-up, card, hint or word, no power outline (its chosen powers are always on, so nothing to show). Settings' "Leon shortcuts" section groups Leon's keys by where they work, each group under its name (13 semibold `fg`, 8 above its keys; 24 between groups): "Leon alone and in the game", "Leon alone only", "In the game only"; the alone group ends with "Leon alone always has" (13 `fg`) and a box per power (the to-do box: `Passed` in `ok` ticked, `Pending` in `fg_muted` not, 16, its name 13 `fg_muted` beside), saved at once. Every piece is a path, so the game never stands on itself |

## Icons

- Lucide, stroke 2 on 24, drawn with `icons::icon(Icon, colour, size)`;
  sizes 11–16 (13 in buttons, 14 in rows, 15–16 in headers).
- A new icon is a Lucide SVG in `assets/icons/`, added to `Icon` and its
  `ALL` list. Colour comes from a token, never from the file.
- A project is a folder: `folder-open` while its flows show, `folder` when
  folded; hovered, the fold arrow (chevron) takes its place. A project
  without flows shows folded and keeps its `folder` on hover: nothing to
  unfold. Its flow count ends the row; hovered, the + to start a flow in it
  shows at the end and the count moves left of it. A repository or
  worktree (the right pane's repository line, an agent box's place) is a
  `folder` too; the branch icon is only for branches (a PR's "branch →
  base").
- Leon's app icon (`assets/leon.svg`) ships as `assets/leon.icns` on macOS
  and `assets/leon.ico` on Windows, where the executable and taskbar share it.
  Only start pages use the bicorne alone (`assets/leon-hat.png`).

## Motion

Only what shows work going on moves:

- **Loader**: a square that drops, squashes and turns a quarter turn over
  its shadow, every 0.5 s (`spinner.rs`), in the working blue.
- **Dragged project**: its line leans with the mouse's speed and swings
  back once into place when the mouse stops.
- **Flow box**: a working agent's colour goes round its box's border.
  With reduced motion, the loader shows instead. Its status line is in
  `accent` while it works and while it waits for another agent ("Waiting
  for coder").
- **The game** (GAME-1), while the user plays it, frame by frame (drawn
  between physics steps), sized to read at 11 px. The square: pops in at
  its start (scale 0 → 1, back-out, 0.25 s, 6 puffs of dust), again when
  it falls off the window's bottom; stretches to 0.71 × 1.40 on a jump or
  a wall kick, squashes on landing by its impact k (fall speed / 840):
  height 1 − 0.5k, width its inverse, none under k 0.15, with 4 + 6k
  puffs; stretches falling (height up to 1 + 0.25 × speed / 840); every
  recovery one spring (5 Hz, damping 0.4), width × height kept about 1.
  Running, it leans up to 12° (5 Hz, damping 0.45: it lags as it starts
  and rocks past upright as it stops) and drifts up to 3 px behind as it
  speeds up, ahead as it slows (6 Hz, damping 0.45); idle it breathes
  (height ±4 % at 0.5 Hz); its eyes look where it goes (10 Hz, damping
  0.7) and blink 0.12 s about every 3.7 s. It squashes 1.25 × 0.80 with 3
  puffs when it turns round running, teeters ±5° at 3 Hz standing idle
  past an edge, spins a full turn in 0.15 s (ease-out) as it dashes in the air (not on the ground: it would roll through the floor), and in 0.28 s (ease-out) on a double jump; standing, it is drawn lifted just enough that a lean or a turn never takes a corner under the floor
  over a ring growing 3 → 14 under its feet, glides at 1.33 × 0.75
  swaying ±4° at 2 Hz, puffs at its feet sliding down a wall and 4 puffs
  at the wall when it kicks off, leaves afterimages (one every 1/40 s, 6
  kept, fading over 0.15 s) faster than 600 px/s or dashing, puffs behind
  it near its top speed, folds to 1.4 × 0 in 0.15 s when the game ends.
  The destination's pennant waves ±1.5 at 2 Hz, a beacon ring every 1.5 s
  (4 → 20, 0.9 s, ease-out, 30 % fading); reached: 50 ms hit-stop, the
  flag swells to 1.35 and springs back, 14 confetti, a ring 6 → 36 in
  0.35 s, "+1" rising 20 over 0.8 s, the next flag popping in 0.3 s later (0 → 1, back-out, 0.35 s). A new or moved flag calls the eye: 5 rings in `ok`, one every 0.4 s, each 6 → 30 over 0.6 s; and for 4 s an arrow (a triangle 6 long, 8 wide, `ok`) 20 from the square's middle points to it, fading in, out over its last 0.8 s, and out as the square gets within 120 of it; a timed flag run out, or one whose ground is gone, puffs (6 dust, a ring 4 → 16) and the next pops in elsewhere.
  A power-up bobs ±2 (1.33 s) with its three dots going round every
  1.5 s; picked up: 40 ms hit-stop, the mark shrinks into the square in
  0.12 s, a ring 4 → 28 in its colour in 0.3 s, its name rising 16 over
  1 s; a power ending puffs. Down and Jump standing drops it down through what
  it stands on, stretched, with 3 puffs, where there is room under it;
  where there is none it squashes a little (0.85). A flow diagram box it
  stands on is a moving platform: pulled down by its weight, it sinks
  about 17 px, a few px deeper after a hard landing, and never rises
  under the square while it stands,
  its arrows pulling its neighbours after it (the planner about 5 px),
  and stays down while the square stands; when the square leaves, the
  diagram springs back where it rested (about a quarter of a second) and
  stops. No screenshake, no sound. With reduced
  motion: no dust, confetti, afterimages or hit-stops.
- Nothing else animates: no fades, no slides.

## Words

- The glossary's words only (AGENTS.md): flow, conversation, agent, turn…
- Sentence case. Buttons say what they do ("Archive", "Copy link").
- Short units without a space: "2m", "in 3d", "5h"; a share with one:
  "34 %", "125 %". No time since ("15h ago", "checked 5m ago"): only how
  long something running has run, and when a limit resets.
- Numbers of lines as GitHub: "+52 −12", green and red.
- Each host's own words (I49): "pull request" and `#12` on GitHub, "merge
  request" and `!12` on GitLab; a screen showing both names both ("My open
  pull requests and merge requests"; the left pane's section "GitHub and
  GitLab"). A merge request's actions are "Approve" (a `button`, "Approving…"
  under way) beside draft or ready, where a pull request has "Request
  Copilot review"; who approved it ends its header's line ("· approved by
  …", GL-2). A GitLab issue's milestone is a `sprints::chip` after its
  sprints.
