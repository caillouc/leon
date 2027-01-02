# What's new in Leon

Each release, what changed for you: one short line per change, the newest
release first.

## v1.0.13

- **Windows**: Leon now runs on Windows x64: download `leon.exe` (in a zip, not signed) from the release. Use Claude Code's native installer there.
- **Security**: Linux's D-Bus libraries updated for three advisories (RUSTSEC-2026-0740, 0741, 0752).

## v1.0.12

- **Right pane**: closed on a flow until you open it there; each flow then keeps it as you left it, also after a restart, and a newly linked pull request no longer opens it.
- **Linux**: under GNOME (Wayland), the window moves by its top row: drag it anywhere but on a button, double-click it to maximise, right-click it for the window menu; the window's buttons end that row on the right.

## v1.0.11

- **Scroll**: scrolling up past a long answer no longer throws you back to the end of the conversation.

## v1.0.10

- **Codex**: in auto, Codex can now reach the network and files outside its folder when its own reviewer approves, instead of failing in its sandbox.
- **Codex**: in "on request" and "read only", its approval requests always come to you.
- **Ready to review**: a conversation is marked, notified and rings only once its agent is done, not while its subagents or background commands still run.
- **Scroll**: a new answer in the conversation you are on no longer moves you; only a conversation you open unread opens at your last message.

## v1.0.9

- **Game**: a new power-up, Wrap: off one side of the window, in at the other, left and right, top and bottom; Leon alone can have it too.
- **Game**: Leon no longer stays stuck in the air beside a flow diagram box.
- **Game**: flags and power-ups spread over the whole window, no longer mostly on its left.
- **Agents**: an agent and one it started no longer send each other answers without end (as when the CLI is out of credits).
- **Editing a message**: the warning above the message box wraps, its Cancel button always in view.

## v1.0.8

- **Issues and pull requests**: "Comment" on text selected in an issue's or pull request's view quotes it in that view's comment box.
- **My issues, my pull requests**: every one is listed, not only the 50 most recently updated.
- **Pastel theme**: the default theme's greys with pastel colours, no longer violet.
- **Nord theme**: darker backgrounds, without the washed grey look.

## v1.0.7

- **Themes**: pick the app's colours in Settings: Default, Pastel (Catppuccin Mocha) or Nord, each shown with a small preview; the change applies at once.

## v1.0.6

- **Message box**: after "Comment", the box scrolls to show the caret under a long quote.
- **Diff**: drag over the code itself to choose lines for a comment, as with the +.
- **Diff comments**: each one also goes into the message you are writing, to be sent with the rest of it; "Send message" sends the whole message.
- **Text boxes**: no grey halo round a focused text box anywhere.

## v1.0.5

- **Agents**: a report an agent writes after its background commands end now reaches the agent that asked.
- **Scrolling**: scrolling up into a long answer moves by the scroll, instead of jumping to the answer's top.

## v1.0.4

- **Unread answers**: a conversation already on screen while Leon was behind another app now also opens at your last message.
- **Your last message**: the button scrolls there at once, instead of at the next redraw.

## v1.0.3

- **Info**: the issues a flow's pull requests close now show their title, status and labels, not only their repository and number.

## v1.0.2

- **Files in a message**: paste or drop a PDF, a folder or any other file on the message box to put its full path in the message, for the agent to open.

## v1.0.1

- **Selection menu**: a right click no longer closes the Comment / Copy menu over selected text.

## v1.0.0

- **Leon 1.0**: the first stable release.
- **Icon**: a new app icon, Leon the game's square in Napoleon's bicorne.
- **Start page**: the same Leon, in its bicorne, above the message box.

## v0.14.1

- **Right pane**: closed on a flow with no pull request, issue or open to-do, until you open it there.
- **Message box**: the "⇥ Tab" suggestion hint no longer shows over a pull request's or issue's view.

## v0.14.0

- **Selection menu**: select text in a conversation or an issue or pull request to quote it in your message ("Comment") or copy it.
- **Message box**: shows markdown as you type (quotes, bold, code, headings); the line the caret is on stays as typed.
- **CLI questions**: type your own answer in the question card when none of the options fits.
- **Power-ups**: Jet pack, Dash, Glide, wall slide, double jump, higher jump and Small now spark in colour.
- **Leon**: the higher jump or an upward dash goes through a paragraph when it is high enough to clear it.
- **Text fields**: no longer outlined in blue when focused.

## v0.13.4

- **Leon**: runs across a table's columns: the empty filled spacers between them are no longer walls.

## v0.13.3

- **Leon**: Down held after a drop falls through every line it can without stopping, gaining speed; let go to land on the next line.

## v0.13.2

- **Background commands**: a shell command an agent leaves running in the background shows in its conversation, and Leon no longer stops its CLI as idle until it ends.

## v0.13.1

- **My issues**: an issue on several GitHub boards shows under the column of the board that has it in a sprint, not the first board's.

## v0.13.0

- **Debug mode**: a Settings switch that writes how long Leon's work takes to `logs/leon.log`, to find what makes it slow.
- **Power-ups**: Small makes Leon fit between lines; Jet pack flies it up while Jump is held. Both can be always-on for Leon alone.
- **Leon alone**: copy, paste and every key that isn't Leon's work as without it.
- **Message box**: a click on "⇥ Tab" after the agent's suggestion writes it in.
- **Leon**: one jump key, Space by default; W no longer jumps (set it in Settings if you want it).
- **Leon**: scrolling no longer carries flags and power-ups off the bottom of the window.

## v0.12.13

- **Leon**: Down held after a drop keeps dropping, line after line, with a short pause on each; let go to stay.

## v0.12.12

- **Leon**: pressing Down (S) while standing drops it through what it stands on, no jump needed; held while falling, it lands as before.

## v0.12.11

- **GitHub lists**: Refresh reads "Refreshing…", dimmed, while My issues and My open pull requests are read again.

## v0.12.10

- **Leon**: runs across the columns of a table in an answer; its column lines are no longer walls.

## v0.12.9

- **Leon alone**: the arrow keys (changeable in Settings) scroll smoothly the view Leon is in; anywhere in the main pane, the main view.
- **Leon alone**: no longer stuck after clicking something that is not a text box; it waits only while a text box has the focus.

## v0.12.8

- **Leon**: your outlined message box is crossed through its edges again, where there is room above them; big paragraphs block Leon from below again.

## v0.12.7

- **Leon**: jumps up through a selected row or a message box from below, landing above the text close over them.

## v0.12.6

- **Settings**: each group of Leon shortcuts has a bold title.

## v0.12.5

- **Settings**: "Leon shortcuts" groups Leon's keys by where they work: alone and in the game, alone only, in the game only.

## v0.12.4

- **Leon alone**: Enter (changeable in Settings) clicks what Leon stands on: a button, a flow, a tab, a pull request or an issue; Leon stays where it is.

## v0.12.3

- **Game**: your best streak is kept across restarts and updates.
- **Game**: the selected flow's box in the left pane is solid ground at every zoom.

## v0.12.2

- **Game**: the score is your streak of flags; a timed flag missed brings it back to 10, and best is your longest streak.

## v0.12.1

- **Shortcuts**: Tab is the Message box shortcut by default, changeable in Settings, and now also works with Leon alone out.
- **Shortcuts**: the Next flow shortcut is gone.

## v0.12.0

- **Game**: ⌘⇧G turns the interface into a platformer: run, jump and dash on what is on screen, reach flags, collect power-ups.
- **Leon**: ⌘⇧L brings the game's square out alone as a small companion you move when no text box has the focus.
- **Pull request order**: agents mark which pull requests or issues come first; Info shows them as a numbered merge rail.
- **Graph and to-dos**: cleaner agent boxes on the flow diagram, to-do cards on the To do page, folded to-dos in Info.
- **Editing a message**: editing your last message keeps the agent's session; the warning says when an earlier edit restarts it.
- **Fixes**: background agents are no longer stopped after 10 idle minutes, and resumed ones show as running.

## v0.11.0

- **Subagents**: a conversation running a subagent in the background shows as working, with a line per subagent saying what it is doing.
- **Text selection**: the conversation stops scrolling while you select, so the selection no longer jumps onto new text.
- **Archive**: the most recently archived flow comes first, each saying since when it is archived.
- **Shortcuts**: ⌘B opens or closes the right pane, ⌘T the To do page; Add project and Previous flow lose theirs.
- **Message box**: Tab puts the caret after the text already written.

## v0.10.4

- **Agents**: told that a question is about the folder they were started in unless you name another project, so they no longer drift to Leon itself.

## v0.10.3

- **Unread**: bringing Leon to the front no longer reads the conversation shown; your first click, scroll or keystroke in it does.

## v0.10.2

- **Diffs**: scrolling down a long file keeps its header, with its Reviewed box, at the top of the drawer.

## v0.10.1

- **Links**: a link in an agent's answer opens with one click, not two.

## v0.10.0

- **Hand-offs**: the flow diagram shows which conversation carries on whose work; hovering a box lights up its chain.
- **Reviewed files**: mark a diff's file reviewed; it folds and moves below the others until it is edited again.
- **Shortcuts**: change them in Settings; buttons show their key, Esc stops an agent, Enter adds a comment then sends the review.
- **Reviews**: sending a review closes the diff.
- **To-dos**: agents can mark their flow's to-dos done or remove them.
- **Notifications**: clicking one opens its flow.

## v0.9.5

- **Copilot usage**: Doctor's Copilot CLI line now says it counts AI credits, as Copilot itself does.

## v0.9.4

- **Fable usage**: Doctor shows Claude Code's Fable weekly limit as soon as it runs, without a Fable turn first.
- **Copilot usage**: Doctor says why Copilot CLI has no usage bars (it counts premium requests).
- **To do page**: each flow's header shows "x/y done" and an "Open flow" button; its mark takes its pull requests' colour.
- **To-do age**: on the To do page, a pill shows how long each to-do has been open, amber from 2 days, red from a week.
- **Settings**: Diffs' fold patterns show as chips, each removed by its cross, added from a box under them and saved at once.

## v0.9.3

- **Errors**: a conversation whose last turn failed still shows its error after Leon restarts, in its flow and the left pane.

## v0.9.2

- **Commands**: an MCP server's tools count as one in an answer's folded line ("Slack ×3").

## v0.9.1

- **Models**: each CLI's models come from the CLI itself, so a new one (like Fable 5.2) shows without a Leon update.
- **Model picker**: only the newest version of each model, plus the one in use; the effort picker offers that model's own levels.
- **Zed**: "Open in Zed" opens the file in the worktree's own project, in the window already open.
- **Images**: images in a message you are writing stay when you switch conversation.

## v0.9.0

- **Commands**: an answer's commands gather in one grey line at its top; opened, each says what it was for.
- **Full commands**: opening a command shows it whole, not cut to the line.
- **Queued messages**: a Queue button beside Stop; each queued message shows on its own line, can be edited in place, and all go as one.
- **Restarts**: queued messages and agents waiting for each other are kept when Leon restarts.
- **New conversation**: the agent, CLI and model you pick stay while you look at another conversation.
- **TLDR**: a line starting with TLDR stands out in green.

## v0.8.6

- **Projects**: a project's flow count ends its row; on hover it moves left of the +.

## v0.8.5

- **To-dos**: the To do page is lighter: no "Added by" line, no "Open flow" link (a flow's title opens it).

## v0.8.4

- **Agents**: an agent can start a conversation without an agent file, as you can from the new-conversation form.
- **Zed**: a file opens in its worktree's own workspace, not in the main checkout's window.
- **Links**: a link to a file on your Mac, like a page an agent made, opens it.

## v0.8.3

- **Tabs**: a flow shows tabs only for the agents you talk with or opened, each with a cross to close it.

## v0.8.2

- **To-dos**: ticking or removing one happens at once, with an Undo at the bottom right.

## v0.8.1

- **Archive**: sending a message in an archived flow takes it out of the archive.
- **Projects**: a project without flows shows folded.

## v0.8.0

- **Mark as unread**: one click in a flow's title bar, for the conversation shown or the whole flow.

## v0.7.1

- **CI checks**: a pull request's checks count each job once, as GitHub shows them.

## v0.7.0

- **Queued messages**: write while the agent works; your message goes when it finishes.
- **Open in your editor**: open a worktree or a file in Zed or VS Code (pick it in Settings).
- **Usage**: Doctor remembers each CLI's usage and shows how old it is.
- **Cost**: shown only for a CLI on an API key, no longer on a subscription.
- **Diffs**: more room for code, a wider comment box, a resizable file list.
- **Cleaner screens**: right pane on flows only, smaller bottom buttons, fewer built-in connectors.
