# Using the CLI

Use `ariadne` to create goals, follow the work, and connect to an agent's
console. `ariadne --help` is the complete command reference.

## Command telemetry

The CLI sends a command count, duration, and operational logs at `info` and
above to its daemon. Set `RUST_LOG` to select other tracing levels or targets.
Set `ARIADNE_TELEMETRY=off` to disable this for one command or shell session.
The CLI does not send prompt or message text.

## A first run

Choose a model that `ariadne models ls` reports, then create a goal with its
full `<agent-id>:<model-id>` name.

```sh
ariadne daemon start
ariadne doctor
ariadne models ls

ariadne repo add ~/projects/api --description "the public API"
ariadne goal create --title "Add rate limiting" --repo ~/projects/api \
    --model codex-acp:<model-id>
ariadne goal attach <goal-id>
```

The final command opens the orchestrator console. Answer its questions there;
then it writes the [plan document](how-it-works.md#the-plan-document). Approve the
plan in Ariadne Desktop to start its tasks.

## Install and refresh ACP agents

Install an agent of the ACP registry, upgrade it, and remove it by its id:

```sh
ariadne agent ls --available
ariadne agent install codex-acp
ariadne agent upgrade codex-acp
ariadne agent uninstall codex-acp
```

`install` and `upgrade` wait for the end of the operation. On a terminal they
show the phase and the received bytes. A failure prints its cause and exits
non-zero. `ariadne agent ls` lists the installed and the configured agents:
`version` is the installed version, and `upgrade` is a newer version of the
registry. See [Connect an agent](install.md#connect-an-agent).

Download the newest registry and probe every agent again after you sign in to
an agent, or when its command changes:

```sh
ariadne agent refresh
```

It installs nothing. The listing shows the id, status and command of each
installed and configured agent. A rejected agent also
shows why it could not be used. Use `--format json` when a script needs the
unchanged list returned by the daemon.

## Test an AI permission request

Use this command to see how the enabled AI permission model scores one tool
request without granting or recording anything:

```sh
ariadne permissions ai test --tool "git status" --kind execute \
  --input '{"command":"git status","description":"Show the status"}' \
  --option Yes --option "Yes, and don't ask again for git status * commands" --option No \
  --workspace "$PWD"
```

It prints a line such as `ask · allow 62%, deny 5% · danger 21% (allow up to 5%, deny from 65%)`. `--tool` is
the tool call title the model sees: the command for `Bash`, `Edit <path>` for
an edit. Repeat `--option` for each offered option; the first represents an
allowing option. Repeat `--location` for each path the call touches.
`--input` must be valid JSON. `--format json` prints the full response.

## List every session

`ariadne session ls` lists Ariadne's own sessions — an orchestrator's, a
column agent's, a reviewer's, or a keeper's. Rows come newest activity first.

```sh
ariadne session ls
ariadne session ls --agent codex-acp --dir ~/projects/api
ariadne session ls --status running --attention
```

Its columns are `id`, `title`, `status`, `goal`, `task`, `seat`, `agent`,
`model`, `age` and `tokens`; add `directory` with `--columns`. The `tokens`
column also shows the [cost](configuration.md#where-the-cost-shows), such as
`↑1.2M 89.1% ↓45k $1.42`. The `seat`
column names a column agent's workflow column beside its seat, `agent ·
develop`; every other seat names only itself. By default, the table holds only the
last 7 days of activity. Use `--since` or `--until` to set an activity bound.
Use `--all` to remove the default 7-day window, include ended sessions, and
fetch every page into one table.
`--agent`, `--status`, `--seat`, `--goal`, `--task` and `--attention`
narrow which rows show; `--dir` and `--search` narrow by working directory and
text; `--limit` and `--cursor` page the table. See [Resuming a
session](resuming-sessions.md) for finding and continuing one of these.

## Connect to a session

`ariadne attach` is an interactive console, not a shell inside the agent. It
shows the session's recorded events and sends each line you type as the next
prompt. The agent keeps working after you leave. It takes a session id, a
task id or a goal id from the table above. A session that has ended is
revived first, and then its console opens. Leave the console with Ctrl-C
twice or Ctrl-D.

A session that `ariadne attach` revived ends again when you leave its
console or close its terminal window, unless a turn is still running or a
message waits behind one. Closing that first console ends the session
between turns even if a second console attached to it later. To keep an
ended session alive with no console, revive it with
`ariadne session resume <session-id>`.

```sh
ariadne attach <goal-id>                 # the orchestrator
ariadne attach <task-id>                 # the agent of the task's current column
ariadne task attach <task-id> --step review   # one column's or one member's agent
ariadne attach <session-id>              # one specific session, live or ended
```

On a [parallel step](workflows.md#a-parallel-step), a task id opens the member
that asks you something, else the first one that runs.

In a terminal the console is full screen. It takes the alternate screen of
the terminal, and it gives the screen back when you leave. Your shell and its
scrollback stay as they were. The screen has these parts, from the top:

- The transcript: each turn of the session, oldest at the top.
- The plan line, while the agent has a plan with an open entry.
- A permission or a question that waits for you.
- The input box.
- Two status rows: the state of the session and `? keys`, then the facts of
  the session (see [The status rows](#the-status-rows)).

```
─ 10:42 · 12s

▸ System instructions · 24 lines

▎ Fix the lint and run the tests.

  ▸ Explored 3 files · 1 search                              2s

  The lint fails on an unused import in `src/lib.rs`.

  ▸ Edited 1 file · ran 2 commands · 1 failed        +1 -2 9s
    ✗ $ cargo test                                           5s
▸ plan 1/3 · Fix the lint
──────────────────────────────────────────────────────────────
❯ Tell the agent what to do
──────────────────────────────────────────────────────────────
 ◐ running cargo clippy · 4s                            ? keys
 agent · develop · on local · Opus 5.5    ▰▰▰▱▱▱▱▱ 42% · $1.42
```

The design of the console, the research behind it, and its known gaps are
in [`crates/ariadne-console/DESIGN.md`](../crates/ariadne-console/DESIGN.md).

### Turns

A turn starts with a divider that shows its start time, and its duration
once it ends. A turn that failed, was cancelled or was interrupted says so
after the duration, such as `─ 10:42 · 6s · ⊘ cancelled`. Under the divider:

- The seat brief, where the daemon sent one, is one folded row:
  `▸ System instructions · 24 lines`. Press Enter on it, or click it, to read
  it whole.
- Your prompt has a bar `▎` down its left edge, in the accent colour. A
  prompt the daemon sent has the same bar in blue, under a `▎ Developer`
  row. A prompt longer than 12 rows shows its first 8 rows and
  `… N more lines`; press Enter on it, or click that row, to read it whole.
- Each answer of the agent is its text alone, with no label, as a document.
- Each run of tool calls between two answers is one row, its handle. The
  handle says what the run did, such as `Explored 3 files · 1 search` or
  `Edited 1 file · ran 2 commands`, then the calls that failed, were
  cancelled or still run. On the right are the lines its edits changed and
  its time. Where the console does not hold the steps of an older run, the
  handle counts its calls: `4 tools`. A call that runs or failed always
  shows under the handle, also while the run is closed: the console reads
  the steps of a run with a failure once the run comes into view.
- An open question shows as `◇ Question`, in yellow. Once it is over it is
  one folded row, such as `▸ ✓ Answered · Main`; open it to read the whole
  question and your answer.

A turn without these segments, from an older daemon, shows your prompt after
`❯`, one activity line, and the answer of the agent. The activity line has a fold mark (`▸` closed, `▾` open), the state mark
of the turn, how long it took, then its counts: steps first, then changed files,
failed, cancelled and subagents, each only above zero. A prompt the daemon sent
shows its first line with text after `» daemon`, without its Markdown mark.
Move the cursor to that line and press Enter to read the whole prompt as
Markdown, and Left to close it. The answer is markdown, and it streams while the
turn runs. A closed turn shows no step, also while it runs; the status row says what runs.

A warning note and a compaction always show under the activity line of
their turn, also while the turn is closed. Each one is a row the cursor can
reach: open it to read its whole text. Where a turn has more of them than it
carries, one row gives the count: `2 more notices in the steps of the turn`.
Open the turn to read them as its steps. Errors show under a closed turn
too. An info note shows only when you open the turn.

An image, an audio block, a resource and a resource link show as one line
with their type and their name, such as `[image] shot.png` or
`[resource link] The spec`.

### Steps

Open a turn to see a row for each of its steps. A row has the status mark
(`○` pending, `◐` running, `✓` done, `✗` failed, `⊘` cancelled), the icon of
its kind, and the first line of its title. The subject follows the title only
where the title does not contain it. The tail of each row is in one column at
the right edge: the permission mark, the `+N -N` of an edit, then how long the
step took. A permission that was answered is a mark on the row of its call, and
it has no row of its own. No mark shows for an allow that `auto` or a learned
permission gave. A dim `✓` is an allow by the AI or by you, and a red `✗` is a
rejection. The message step that is the answer of the turn is no row: the
answer shows under the turn.

Open a step to see its detail in place, under its row. The console reads it
from the daemon. What it shows depends on the kind of the call:

- A command shows `$ <command>` only where its row does not show the whole command, then its working
  directory, its output and its exit code. The output keeps its last 12 lines.
- An edit shows each file as a diff: the file name, then the hunks with the
  added lines green and the removed lines red. Where a hunk replaces as many
  lines as it removes, the words that changed are bold. The diff keeps its
  first 24 lines.
- A read shows the path and the line, then the file text, coloured by the
  grammar of its language. The text keeps its first 24 lines.
- A search and a fetch show what they looked for and what they found.

A fold shows the count of the lines it left out, such as `… 18 more lines`.
Press Enter again on the open step to see all of it. Press `r` on a tool call
to see its raw input and its raw output, as JSON. Press `r` again to see the
detail again. The detail of a call that had a permission ends with the answer
and who decided: `permission: Allow · by ai`, then the reason of the AI and
the learned rule where there are any.

```
    ✓ $ cargo nextest run                                  ✓ 8s
      … 41 more lines
          Summary [   7.910s] 345 tests run: 345 passed, 0 skipped
      exit 0
```

### Subagents

Some agents start subagents: child agents that do part of the turn, such as
an explorer that reads the repository. Codex ACP and Claude ACP announce
them; OpenCode does not.

While a subagent runs or belongs to the newest turn, a strip of tabs shows
above the input: `main` first, then one tab for each such subagent, in the
order they started. Each subagent tab has the state mark of the subagent and
its name. The active tab is in brackets and reversed. The strip shows at
every width:

```
[main] ✓ Explore  ◐ Review
```

In a narrow terminal, the bar cuts the names and keeps the marks. Where the
tabs do not fit, `‹` and `›` show that more tabs are past the edge.

In `main`, a subagent is one row in the turn that started it: its state
mark, `↳`, its name, its step count and its time. The row does not open in
place:

```
    ✓ ↳ Explore  12 steps · 1m 04s
```

Press Enter on the row to open the tab of the subagent. The tab shows the
task of the subagent and a row for each of its steps, the same rows as an
open turn shows. Press Ctrl-N for the next tab and Ctrl-P for the tab
before. Press Escape in a subagent tab to go back to `main`. Press Ctrl-X in
a subagent tab to cancel that subagent, while it runs and permits cancel; the
turn of the session keeps running. Each tab keeps its own scroll and its own
cursor. The input box sends to the session from every tab.

Open one of those steps to see its detail. A permission from a subagent
shows above the input with the name of the subagent:
`Bash · asked by subagent explorer`.

### The plan

While the agent has a plan with an entry that is not done, one line shows
above the input: `▸ plan 2/5 · <the entry in progress>`. Press Ctrl-T, or
click the line, to open the checklist: `☐` pending, `◐` in progress, `☑`
done. Press Ctrl-T again to close it. A checklist that does not fit shows a
part of its entries, and a last row such as `0 above · 23 below · the wheel
scrolls the plan`. Turn the wheel over the checklist to see the other
entries. One notch moves no more lines than the checklist shows, so no
entry is skipped.

### The status rows

Two rows sit under the input box, at every width.

Row 1 is directly under the input box. On the left it shows the mark of the
session state (`◐` running, `◉` idle, `◇` waiting for you, `✗` failed, `■`
ended), the state word or `running 2 tools · <title of the newest>`, the clock
of the running turn, how many of its calls failed (`1 failed`), and the count of
the subagents that run now. While the link is down the left
side reads `reconnecting`, and after one Ctrl-C it reads `ctrl-c again to
leave`.

Row 2 is under row 1:

```
 agent · develop · on build · Opus 5.5 · Code   ▰▰▰▱▱▱▱▱ 42% 84k/200k · ↑1.2M 89.1% ↓45k · $1.42
```

The left side shows the seat with its step, the host the session runs on,
the model and the mode. The host is the host of the task, or `local` for this
daemon. The right side touches the right edge. It shows the context window
that the agent uses, the tokens of the session and the cost. The tokens read
as the desktop app and the tables of the CLI show them: what went in, the
share of it that the prompt cache served, and what came out. They are what the
agent reported. The cost is the
[cost of the session](configuration.md#where-the-cost-shows), such as
`~$1.42 est.` for an [estimate](configuration.md#an-estimate). The share of the context and its bar show
in yellow from 80% and in red from 95%. A session whose agent reports no
context size shows no bar and no share, but still shows its tokens. A fact
that the agent does not report does not show.

A narrow row 2 removes whole facts in this order: the tokens, the mode, the
size of the context, the bar, the seat and step, the host, the cost and the
model. Without the bar, the share reads `ctx 42%`. The share of the context
goes last.

On a short terminal, where row 2 leaves the transcript fewer than 6 rows,
row 2 does not show. Then row 1 also shows the model, the context share and
the cost, and a narrow row 1 removes the cost first, then the model, then the
context, then `? keys`.

While the console is open it sets the title of the terminal window to the
name of the session, and it sets the title back when you leave. The name is
the title and the seat that `ariadne session ls` shows, with the step where
the session has one.

On the right row 1 shows `? keys`. Press `?` with an empty
input box, or in the transcript zone, to open a list of every key, in a group
for each zone. On a short terminal, scroll the list with the arrows, PgUp, PgDn, Home and End. `?` or Escape closes it, and the transcript and the input stay
as they were. A `?` in a box that holds text is a typed character.

### The two zones

The keys go to one zone at a time. The input zone has them when the console
opens. Tab gives them to the transcript, with the cursor on the newest turn.
Tab, Escape, or a typed character gives them back to the input. The line of
the item at the cursor is reversed. `?` lists the keys of each zone.

| Key, in the transcript | What it does |
| --- | --- |
| ↑, ↓, `k`, `j` | Moves the cursor between the turns and the rows of the open ones |
| Enter, → | Opens the item at the cursor; on an open step, shows its detail whole |
| ← | Closes the open item, or moves the cursor from a step to its turn |
| `r` | Shows the raw input and raw output of the tool call at the cursor |
| `y` | Copies the item at the cursor as `ariadne session logs` prints it, to the clipboard of the terminal (OSC 52) |
| Home, End | Moves the cursor to the first or the newest turn. End also returns the transcript to its newest line |
| Enter, on a subagent row | Opens the tab of the subagent |

Drag with the left button in the transcript to select its text. The
selection is reversed, and when you let go the console copies the text to
the clipboard of the terminal (OSC 52). Rows that a wrap split join into one
line, and the copy has no trailing spaces. A drag to the top or the bottom
row scrolls the transcript. A click acts when you let go of the button, so a
drag that starts on a turn, a step or a subagent row opens nothing. A new
click or a key clears the selection. The console in the desktop app selects
no text this way: its terminal selects text itself. Links
and URLs in the transcript are underlined, and a terminal that knows OSC 8
links opens them, often with Ctrl or Cmd and a click.

The wheel scrolls the transcript three lines, in both zones. Over an open
checklist of the plan, it scrolls the checklist instead. A click on a
turn or a step opens or closes it, and moves the cursor there. Its head row
stays on the same screen row. A transcript scrolled to its end follows the
new lines. Away from the end, the transcript moves only when you move it:
lines that come above the screen, such as older steps as they are read, do
not move it. When new lines come at the end, the last row of the transcript
says `↓ new lines below`. End, or a click on that row, returns to the newest
line. In the input zone, End does this while the box is empty. A resize draws
the whole screen again at the new size, keeps the top item at the top, and
loses no line.

The input box has a rule above and below it. While the box has the keys,
its top rule and its prompt `❯ ` are in the accent colour; while the
transcript has them, the box is dim. Continued rows align under the text. An empty box says `Tell the agent what
to do` in dim text. The box grows to four text rows, then scrolls with the
cursor.

| Key, in the input | What it does |
| --- | --- |
| Enter | Sends what you typed, or answers the permission question on screen. During a turn, the prompt waits in the queue |
| Ctrl-S | Sends what you typed now. It does the same as Enter between turns and for a permission or a question. From an empty box, sends the first queued message |
| Ctrl-Q | Gives the keys to the queued messages, and back |
| Shift+Enter, Alt+Enter, Ctrl-J | Starts a new line without sending. Shift+Enter needs a terminal that reports it through the kitty keyboard protocol; Alt+Enter and Ctrl-J work in every terminal |
| `\` then Enter | Removes the final backslash and starts a new line without sending |
| ↑, ↓ | Moves by a wrapped row; at the first or last row, moves through prompt history |
| Home, End, Ctrl-A, Ctrl-E | Moves to the start or the end of the line |
| Delete | Deletes the character after the cursor |
| Ctrl-U, Ctrl-K | Deletes to the start or the end of the line |
| Ctrl-W | Deletes the word before the cursor |
| Alt+←, Alt+→ | Moves back or forward one word (Alt-B and Alt-F do the same) |
| ↑, ↓, or 1 to 9 during a permission | Chooses a permission option instead of moving through input or history |
| PgUp, PgDn | Scrolls the transcript a screen, in both zones |
| Ctrl-O | Opens or closes the newest turn |
| Ctrl-T | Opens or closes the checklist of the plan |
| Ctrl-G | Picks the mode or a config option of the session: Enter opens and chooses, Escape goes back |
| Ctrl-N, Ctrl-P | Moves to the next tab or to the tab before, in both zones |
| Tab | Gives the keys to the transcript; while the slash-command list is open, completes the pick; in a form, goes to the next question |
| Escape | Cancels the running turn; in a form, declines the question; in a subagent tab, goes back to `main` |
| Ctrl-X | In a subagent tab, cancels that subagent while it runs and permits cancel; the turn of the session keeps running |
| Ctrl-C twice, Ctrl-D | Leaves the console; the session keeps running, and the console says how to attach again. A session that the attach revived ends, unless a turn is running |

Pasting puts the text into the input box where the cursor is, line breaks
and all; nothing is sent until you press Enter. Wide characters and emoji
take the two columns they draw on, in the transcript and in the box alike.
Moving down past the newest history entry restores the draft you were typing.
History includes prompts typed at a console, never prompts sent by the
daemon.

A typed prompt shows with its bar straight away. A prompt typed while a turn
runs waits for that turn to end. Press Ctrl-S instead of Enter to send it now.
The bottom rule of the input box then names what happens: `ctrl-s steer` puts
the message into the running turn, and `ctrl-s interrupt and send` cancels the
turn first. A prompt the daemon refuses leaves the queue, and the reason
shows under the transcript after `✗`. If the daemon's stream drops, the
footer says `reconnecting` until it is back, and nothing already on screen
is shown twice.

When you leave, the console gives the screen back and prints the turns it
showed, folded, as `ariadne session logs` prints them: the newest 20 at
most, and then the command that prints every turn with its steps. When the
session ends, the console closes and says how to revive the session with
`ariadne session resume`.

### Queued messages

Each message that waits shows as a `○ queued` row above the input box, in the
order the agent gets them. With an empty box, Ctrl-S sends the first one now.
Press Ctrl-Q to change the queue.

| Key, in the queue | What it does |
| --- | --- |
| ↑, ↓, `j`, `k` | Selects a message |
| Shift+↑, Shift+↓, `K`, `J` | Moves the message |
| Enter, `e` | Takes the message back into the input box, to edit it |
| `d`, Delete, Backspace | Removes the message; the agent never gets it |
| Ctrl-S | Sends the message now |
| Escape, Tab, Ctrl-Q | Gives the keys back to the input box |

The console refuses a change to a message that already went out, and reads the
queue again.

### Images and files

Type `@` to list the paths of the working directory of the session. The text
after `@` filters them. Up and Down select a path, Enter attaches it, and
Escape closes the list. Tab on a directory lists what it holds.

To attach an image, paste its path, or drag the file onto the terminal. You can
also type the path and press Ctrl-V. The image is a `png`, `jpg`, `gif` or
`webp` file of up to 768 KiB on the machine of your terminal. Where the agent takes no images,
the console says so and keeps the path as text.

Each attachment shows as a row above the input box. Press Ctrl-R, select a row,
and press `d` to remove it. Send the message with its text: a message of
attachments alone is not sent. A refused message stays in the box with its
attachments.

The daemon terminal route attaches nothing.

### Agent slash commands

When an agent supplies slash commands, type `/` at the start of the input box
to open its command list. Typing after the `/` filters the names without
regard to case. The list comes from the agent, so it can differ between
agents and sessions. Claude ACP, Codex ACP, and OpenCode supplied a list in
the terminal console check.

| Key | What it does while the list is open |
| --- | --- |
| Up, Down | Move the selected command without moving through prompt history |
| Tab | Put the selected command and a trailing space in the input box |
| Enter | Run a selected command without input; for a command with input, put its name and a trailing space in the box |
| Escape | Close the list and keep the text in the input box |

The hint after a command with input describes its argument and is not sent.
Other editing keys work as they do in the input box. Press Enter after a
command with its input to run it. If the text does not name a listed command,
including a path such as `/tmp/x`, Enter sends it as an ordinary prompt.

### Send a message now over HTTP

`POST /v1/sessions/{id}/console/input` takes `{"text": "<text>"}`. While a turn
runs, the text waits for its end. Add `"delivery": "now"` to deliver it at once.
An agent that supports steering takes the text into its turn and goes on. The
turn of any other agent is cancelled, and the text is its next prompt, before
each queued message. `send_now` in the `session` of
`GET /v1/sessions/{id}/trajectory` tells which: `steer` or `interrupt`.

### Change the queue over HTTP

`queued` in the same `session` lists each message that waits, as `{id, text}`.

| Request | What it does |
| --- | --- |
| `DELETE /v1/sessions/{id}/console/queue/{message_id}` | Removes the message and answers it |
| `POST .../queue/{message_id}/move` with `{"position": 0}` | Moves the message, from 0 |
| `POST .../queue/{message_id}/send` | Sends the message now |

A message that already went out answers `409`.

### Attach images and files over HTTP

Add `attachments` to the body of `POST /v1/sessions/{id}/console/input`, at most
8 of them:

```json
{
  "text": "Match this layout",
  "attachments": [
    { "type": "image", "mime_type": "image/png", "data": "<base64>" },
    { "type": "file", "path": "src/layout.css" }
  ]
}
```

An image takes at most 1 MiB of base64. `prompt_capabilities` in the `session`
of `GET /v1/sessions/{id}/trajectory` tells whether the agent takes images. An
agent that does not refuses the input with `409`.

A file path is relative to the working directory of the session, and must stay
inside it. The agent gets the text of a file of up to 256 KiB where it supports
that. It gets a link to a larger file, a file that is not text, or a directory.

`GET /v1/sessions/{id}/console/files?query=layout` lists up to 50 paths that
match.

### Cancel a subagent over HTTP

Over HTTP, `POST /v1/sessions/{id}/console/cancel` takes the same body either
way: omitted, or `{}`, cancels the session's own running turn, and
`{"subagent_id": "<id>"}` cancels that subagent's turn instead, leaving the
session's own turn untouched. It answers `409` for a subagent that is
unknown, has already ended, or was never said to be cancellable.

With stdin or stdout redirected there is no screen to draw: `ariadne attach`
then prints one `kind · summary` line for each finished item of the session:
a prompt, a step when it is done, and a turn when it ends. A permission that
waits prints its options with numbers. The console reads one prompt in each
line, and a number answers the waiting permission. That is what a script
wants.

Use `ariadne session logs <session-id>` to read without sending input. It
prints each turn of the session in three parts: its prompt, one activity line
and its answer. The activity line gives the state of the turn and its counts:
steps, changed files, failed and cancelled calls and subagents. A count of
zero is left out. Under the prompt, the turn shows each permission and question that
waits, and its errors. When the turn has more of these than it shows, a line
gives their count. `--steps` prints each step of the turn under it in place
of those lines: messages, thoughts, tool calls with their output preview,
permissions, questions, notes, errors, subagents and compactions. The task
form finds the session for you:

```sh
ariadne session logs <session-id> --tail 20
ariadne session logs <session-id> --steps --since 10m --kind tool_call
ariadne task logs <task-id> --follow
```

`--tail N` keeps the last N turns. `--since` accepts RFC 3339 or a duration
such as `10m`, and keeps the turns that started, ended or still run after
it, and the steps after it. Repeat `--kind` to keep several step kinds:
`message`, `thought`, `tool_call`, `permission`, `question`, `note`,
`error`, `subagent` or `compaction`. `--format json` prints one typed turn in
each line, as `GET /v1/sessions/{id}/trajectory` gives it. With `--steps`,
each turn carries all of its steps.

`--follow` prints the turns that the filters keep, and then each new item
one time when it is done. A turn prints its prompt when it starts, and its
activity line and answer when it ends. A lost stream reconnects. The follow
then reads the turns that started and ended while the stream was down, and
the answers to permissions and questions that came in that time. It prints
only what was not printed. An answer that comes after its turn ended prints
under a line that names that turn by its time and prompt. With `--format json`, a follow prints one
typed turn in each line when the turn ends, with all its steps when you give
`--steps`.

Use `ariadne session send <session-id> "Please explain the failure"`
when a script or a one-line response is enough. When a session is waiting on a
permission request, the console shows it above the input: the question, the
exact call it allows, whole and in bold, why the AI permission model had a
part where it did, and then its choices. A choice whose answer lasts after
this call ends with ` · remembered`. A new request starts on the choice that
allows once, so Enter by reflex never gives a lasting allow. Where every
choice lasts, no choice is picked, and Enter does nothing until you pick one.
Pick one with the arrow keys or its number key, and press Enter, or click it
to answer with it. With two requests open, a click only picks. On a short
terminal, the exact call and the picked choice always stay in sight. Where
they do not fit, the console says `the call does not fit · a taller terminal
answers it`, and Enter does nothing until the terminal is taller. See [Permission
modes](permissions.md).

When the agent of a session needs a login, the console shows a `◇ login` view
at the end of the transcript. It shows why, and each login method of the
agent. Do one of these:

- Pick an agent method with the arrows or its number, and press Enter, or click it.
- For a terminal method, run the shown command on the shown host. Then pick `Retry`.
- After a login outside the console, pick `Retry`.

The input box must be empty for these keys. The console never runs a command.
A failed login shows its reason, and the methods stay. The view closes after
the login.

When an agent asks you a question, it uses the question tool of its own
client: the question, the options you can pick, the option it recommends
first, and why. The console draws the question as a form above the input,
one field at a time, under a `◇ question` rule:

```
─ ◇ question ───────────────────────────────────
Pick a base branch
❯ 1/1 Which base branch should the task land on? · pick one
  ❯ 1. Main (Recommended) — Land on the trunk. The trunk is green.
    2. Next
────────────────────────────────────────────────
❯ Enter answers the question
```

Pick a choice with the arrows or its number key, check several with Space,
and press Enter to take a field. A click on a choice does what its number key
or Space does. On a text field, type the answer in the
box. The last Enter sends the answer, and Esc declines the question. Text you
type on a choice field is a prompt: it waits for the turn to end and leaves
the question open. While a permission request is open, your input answers
the permission and leaves the question open.

```
─ ◇ permission ─────────────────────────────────
  Allow Bash?
    $ cargo build
    1. Always allow · remembered
  ❯ 2. Allow
    3. Reject
────────────────────────────────────────────────
❯ Tell the agent what to do
```

The top rule of the bar and the top rule of the input box frame the request. Once you answer, the permission leaves the
space above the input, and the option you chose is a mark on the row of its
call.

The desktop app shows a session's console in its detail view, in the layout
and the blocks of the terminal console. From top to bottom it has the header,
the transcript, the strip of subagent links, the plan line, the input box and
two status rows. Only the transcript scrolls.

Each turn starts with a divider that shows its start time, its duration and,
where it did not end well, how it ended. The seat brief is one folded row,
`System instructions`. Your prompt has a bar down its left edge, and a prompt
the daemon sent has the head `Developer`. The agent's messages and questions
show whole, in turn order, with each run of steps between them as one handle
that says what the run did, such as `Read 2 files · edited 1 file · ran 2
commands`. Click a handle to open the run. Running calls, failed calls and
calls that wait for a permission stay under a closed handle. A step opens
under its row to show its input, output and code changes, and `Raw` shows the
raw data. A warning note and a compaction always show in their turn.

A permission request shows its options under the row of its call, in the
transcript. ↑, ↓ or a number key picks an option from an empty input box, and
Enter answers. A click on an option answers too. With two requests waiting, a
click only picks, and Enter sends nothing. Where the call is out of view, a
click on an option first scrolls the call into view; click again to answer.
A call taller than the transcript answers on the first click. A drag that
selects text answers nothing and opens nothing. While a permission waits, the
input box sends no text, because the daemon would take the text as the
answer; your text stays in the box. A permission that a subagent asked shows
in the tab of that subagent.
Once answered, the option you chose is a mark on the row of the call. Each
open question the agent asks shows its form inside its message, and a click
on a choice answers that question. A question that is over folds to one row
of its answer. While the request that waits for you is out of view, the first
status row under the input box says `◇ permission waiting` or `◇ question
waiting`; click it to scroll to the request.

The strip under the transcript links `main` and the subagents. Click a link,
or the row of a subagent in the transcript, to open the subagent as a tab in
the transcript region. Each tab keeps its own place, and Escape goes back to
`main`. The input box always sends to the session.

Type in the input box: Enter sends, and Shift+Enter adds a line. While a turn
runs, the send button opens a menu: **Queue** sends the message after the turn,
**Steer** or **Interrupt and send** sends it now, and **Stop the turn** cancels
the turn. Your agent does one of the two, and the menu names it. Escape in the
console cancels the turn too. A refused prompt
stays with Retry and Edit. If the daemon goes away mid-session, the console
says it is reconnecting, and shows the session afresh once it is back. The
agent receives the same input whichever console you use.

In the browser and desktop console, a message can carry attachments. Type `@`
and pick a path of the session's working directory to attach it. Paste or drop
an image, or pick **Attach image** in the plus menu, where the agent takes
images. A refused message with attachments goes back to the input box with the
reason.

Change the mode or an option of the agent with Ctrl-G in either console. The
browser and desktop console also list them in the plus menu. A choice
made during a turn shows as pending until the turn ends. A refused choice
shows the reason, and the old value stays. A choice lasts for this launch of
the agent. It does not change the model or the effort of the task.

The browser and desktop console have the keys of the terminal console. Escape
from an idle, empty input moves the keys to the transcript. There ↑ and ↓
(or `j` and `k`) move a cursor through the prompts, messages, questions,
runs and steps, and each item it reaches shows in view. Enter or → opens
the item, ← closes it, `r` shows the raw data of a call, and `y` copies the
item. Escape or any letter goes back to the input. In the input, ↑ and ↓
move through its lines, then through your earlier prompts, and your draft
comes back at the end. PgUp and PgDn scroll by one screen from either zone,
and End in an empty input follows the live output again. Press `?`, or
click `? keys` at the right of the first status row, to list every key.

The arrows beside Find, or Alt+PgUp and
Alt+PgDn, go to the previous and the next prompt. A wide console shows an
edit with its old and new lines side by side. Click an image to see it at
full size, and press Escape to close it. Your place in the transcript stays
where it was. See the keys in
[Ariadne Desktop](../ui/README.md#keyboard) and the rules in
[`desktop-app`](../openspec/specs/desktop-app/spec.md).

A plan with an open entry shows as one line above the input; click it to open
its checklist. A long checklist shows a part of its entries, with a row that
counts the entries above and below; click a count row, or turn the wheel over
the checklist, to move it. The first status row shows the state of the session, the
clock of the running turn and how many subagents run. The second shows the
seat and its step, the host, the model and the mode, and at its right edge
the context meter, the tokens and the cost. A narrow console drops whole
facts, the least useful first. Scroll to the top to load older turns. When
you scroll up to read, the console stays where you are, and `Jump to latest`
appears, with `New output` once more has arrived; click it to follow the live
output again. Find, Expand and the `+` menu stay in the console. Ctrl-O has
no action in the browser or desktop console; it still works in the terminal
console. Drafts, open turns and your place remain when you expand the
console or change tabs. See
[`desktop-app`](../openspec/specs/desktop-app/spec.md).

Code wraps inside the conversation. A code block shows its language when it
has one, colors comments, strings, numbers and keywords for the common
languages, and has a `Copy` button that copies the code as written. Diffs
keep their green and red lines.

## Repository options

A repository has a landing option and a specification option. `repo add` and
`repo update` set them:

```sh
ariadne repo add ~/projects/api --landing pr --specification openspec
ariadne repo update <repo-id> --landing merge --specification openspec
```

`--landing` takes `merge` or `pr`. `--specification` takes `openspec`.
`repo add` without these flags gives `merge` and `openspec`. `repo update`
without them keeps both values. `repo ls` and `repo inspect` show both values.
See [Options of a repository](configuration.md#options-of-a-repository).

## Work with tasks

```sh
ariadne attention                         # sessions and tasks needing you
ariadne attention dismiss <item-id>       # dismiss one attention occurrence
ariadne task ls --goal <goal-id>          # current tasks
ariadne session ls --attention            # only sessions waiting for input
ariadne task inspect <task-id>            # task, agents, diff, and history
ariadne task diff <task-id>               # proposed change
ariadne task approve <task-id>            # approve the step it waits on
ariadne task send-back <task-id> --note "Cover the offline case"
```

`ariadne attention` shows only the daemon's shared items, including during incomplete reads.
An incomplete table read keeps its warning; JSON keeps `complete: false`; quiet output exits unsuccessfully.
Dismissal hides one occurrence without answering a request or changing the underlying work.

`ariadne task approve` and `ariadne task send-back` answer a task that waits for
your approval, which `task ls` shows as `in progress · needs approval`. Each one
runs with no confirmation, and prints the task id and its new step. `--note` is
optional for an approval and required for a send back. See
[Approval of a step](workflows.md#approval-of-a-step).

Use `ariadne attention --columns id` to print an ID table without summaries or actions.
Select `id`, `title`, `reason`, `task`, and `age` in any order, separated by commas.
`title` contains the summary; `task` contains affected task names, or `-` when there are none.
Without `--columns`, the list includes the actions and affected subjects.

Models and effort are always supplied by ACP discovery. `ariadne models ls`
shows the available values, and its `rank` column shows the rank each has, or
a dash for a model nobody ranked.

Rank a model so the orchestrator staffs the smallest one a task earns:

```sh
ariadne models rank codex-acp:<model-id> frontier
ariadne models rank codex-acp:<model-id> --clear   # back to unranked
```

The ranks are a ladder of capability and cost:

| Rank | What it says of a model |
| --- | --- |
| `fast` | Small, quick and cheap, for simple and well-defined work. |
| `balanced` | An everyday model, for ordinary coding work. |
| `frontier` | Highly capable, for hard work that a balanced model would get wrong. |
| `flagship` | The most capable and most costly model of its vendor, for the hardest work only. |
| `local` | Runs on your own machine, at no usage cost. It is off the ladder. |

The orchestrator reads this meaning with each model when it lists them, and
staffs the lowest rank that covers the task. Give `flagship` to one model of a
vendor at most: only you can set it, as only you can set `local`. A [model of an AI
gateway](ai-gateways.md#run-claude-code-on-a-model) always has the rank `local`,
and refuses another one. A task can change its model before it starts:

```sh
ariadne task update <task-id> --model codex-acp:<model-id> --effort high
```

`task update` applies only while a task is pending or ready. How agents'
permission requests are answered belongs to the repository, not the task:

```sh
ariadne repo update <repo-id> --permission-mode ask
```

## Exhausted models and automatic switching

When a model runs out of tokens, reaches a rate limit, or hits another quota
exhaustion, the daemon can switch to another agent or model. Set `auto_switch`
to `false` in the configuration to wait for input instead.

The daemon picks a replacement in this order: another agent at the same rank,
then the same agent at the same rank, then one rank up, then one rank down. For
example, a `balanced` model tries another balanced agent, then itself, then
`frontier`, then `fast`. No switch goes up into `flagship`: a `flagship` model
steps down to `frontier`, and a `frontier` model to `balanced`.
When the current model has no rank, or when nothing fits, the daemon flags the
session `exhausted` and waits. OpenCode's silent retries are not detected, so a
token limit there cannot trigger a switch.

Switch to another agent or model yourself at any time:

```sh
ariadne session switch <id> --model codex-acp:<model-id>
```

See [Configuration](configuration.md) and [Resuming a session](resuming-sessions.md)
for the related configuration and session workflows.

## AI permissions

Use `ariadne permissions learned` to inspect and remove the recorded
permission answers:

```sh
ariadne permissions learned list --repo ~/projects/api
ariadne permissions learned show <id>
ariadne permissions learned rm <id>
```

`list` accepts a repository id or path, and shows the tool, the level, the
family, the key, the scope, the permission mode at the time (`target`) and
the selected option. `show` prints every field, the risk tags included, with
the tool call (its original input included), the options and the model
output as formatted JSON. Only a permission decision writes a row, so there is no `add` or
`edit`. Add `--format json` to any verb for JSON output.

`ariadne permissions ai` manages the AI permission model behind the `ai` permission
mode: see [Permission modes](permissions.md#the-ai-permission-model) for how to
choose it and what each setting does.

The mode asks the [default decision
model](ai-gateways.md#choose-the-default-decision-model). `--gateway` and
`--model` override it, and `--use-default` clears the override.

```sh
ariadne permissions ai set --gateway omlx --model d3-ultra-27B-MLX-8bit
ariadne permissions ai set --use-default       # back to the default model
ariadne permissions ai enable                  # refused when the model cannot answer
ariadne permissions ai show                    # model in use, its source, thresholds, state
ariadne permissions ai set --allow-threshold 0.2 --deny-threshold 0.8
ariadne permissions ai disable                 # keeps the settings
```

`set` takes one or more of `--gateway`, `--model`, `--use-default`,
`--allow-threshold` and `--deny-threshold`, and changes only what you name. Each threshold must be
from 0 to 1, and the allow threshold must be lower than the deny threshold.
The daemon refuses an invalid pair without changing either setting.

`enable`, `disable` and `set` print the state at once: `disabled`, `ready`, or
`unavailable` with the reason. A repository refused `ai` before the AI permission
model is on, and an `ai_disabled` error anywhere names the fix: `run ariadne
permissions ai enable`. `ariadne doctor` shows the same state, next to the rest
of the daemon's environment.

## Pull requests, issues and the forge

```sh
ariadne repo add ~/projects/api --forge on
ariadne repo update <repo-id> --forge off
```

`repo add` and `repo update` take `--forge on` or `--forge off` to work with
the forge a repository's remote is on, once `gh` is signed in to
its host. No `--forge` flag sends no change to it. `--webhook on|off` turns
the repository's webhook off or on again; `--poll-interval MINUTES` (1 to 60)
sets the wait between timer fetches, and `--reset-poll-interval` goes back to
5. `repo inspect` prints `webhook` and `poll interval`. See [The forge
integration](forge.md). There is no repository
setting that pins a review: every review's model and effort are picked on
the request itself, by `pr review` below. A request a task opens needs no
pin either way: the agent of the task's landing column keeps it. See [The
forge integration](forge.md) for what each session does.

```sh
ariadne pr ls --repo <repo-id>
ariadne pr ls --mine
ariadne pr ls --review-requests --watch
ariadne pr search --repo <repo-id> "rate limit"
ariadne pr inspect <repo-id> 42
ariadne pr refresh --repo <repo-id>
ariadne pr review <repo-id> 42 --model claude-acp:<model-id>
ariadne pr review <repo-id> 42 --model claude-acp:<model-id> --skill security-review --attach
ariadne pr review <repo-id> 42 --again
ariadne pr review <repo-id> 42 --stop
ariadne pr babysit <repo-id> 42 --model claude-acp:<model-id>
ariadne pr babysit <repo-id> 42 --stop
```

`ariadne pr ls` lists the open requests from each enabled repository's last
fetch, as the desktop's **All** does. A repository with no fetch yet has no
requests in the list. `--mine` narrows it to
your own, and `--review-requests` to the ones that ask for your review; the
two do not combine. `--repo` narrows it to one repository, and `--watch`
redraws it as requests move. The author column reads "you" on a request of
yours, and the `ariadne` column says whether Ariadne keeps it for a task,
reviews it, babysits it by hand, both of the last two together, or does
nothing with it; `branches` reads `head → base`, and `session` links the
request's newest session.
`ariadne pr inspect <repo> <number>` prints every field of one request as a
key-value block in a fixed reading order, the body last after a `---` line.
Where the daemon holds a read of the request, it prints that read and reads
the forge again in the background. Else it reads the forge first. `ariadne pr search` searches an enabled
repository's last fetched open requests, by number, title or author, your
own left out. `ariadne pr refresh` requests an immediate fetch for one
repository, or every enabled one. It returns after it wakes the fetch, not
after the fetch ends, so a following `pr ls` can still show the previous
list.

`ariadne pr review <repo> <number> --model AGENT:MODEL [--effort E] [--skill
S]... [--attach]` asks Ariadne to review a request of your own
([`reviewing-a-request`](../openspec/specs/reviewing-a-request/spec.md)):
`--model` is required with neither `--stop` nor `--again`, since there is no repository
setting to fall back to, and the model must be ranked `balanced`,
`frontier` or `flagship`, the band of the [fixed `review` column](workflows.md#pull-request-reviews-and-babysits).
The ask makes one task with no goal; `pr inspect` prints its id as `review
task`. `--skill` loads another skill beside `pr-reviewer`, which
every review loads anyway; repeat it for more than one. `--attach` waits for
the review session to start and opens its console, with `ariadne attach`. `ariadne pr review <repo> <number> --stop` stops Ariadne's
review and cannot be combined with `--model`, `--effort`, `--skill` or
`--attach`.

`ariadne pr review <repo> <number> --again` requests another round on the current head.
It requires an existing review ask and conflicts with `--model`, `--effort`, `--skill`, `--attach` and `--stop`.
The round runs when the session becomes idle.

`ariadne pr babysit <repo> <number> --model AGENT:MODEL [--effort E]
[--skill S]... [--attach]` asks Ariadne to keep an open request that
no task opened
([`babysitting-a-request-by-hand`](../openspec/specs/babysitting-a-request-by-hand/spec.md)), the same way `pr review` asks for a review:
`--model` is required with neither `--stop` nor `--again`, and the model must be ranked `balanced`,
`frontier` or `flagship`, the band of the [fixed `babysit`
column](workflows.md#pull-request-reviews-and-babysits). The ask makes one task with
no goal; `pr inspect` prints its id as `babysit task`. `--skill` loads another
skill beside `pr-babysit`, which every keeper session loads anyway. `--attach`
waits for the keeper session to start and opens its console. `ariadne pr
babysit <repo> <number> --stop` stops it, and cannot be combined with
`--model`, `--effort`, `--skill` or `--attach`. Asking is refused on a
request a task opened.

Beside these two ways to ask for or stop a review or a keeper session,
nothing here adds or removes a request: Ariadne starts and stops its other
work on one on its own (see [The forge integration](forge.md)).

```sh
ariadne issue ls --repo <repo-id>
ariadne issue ls --repo <repo-id> --all
ariadne goal create --from-issue https://github.com/owner/repo/issues/7 \
    --model codex-acp:<model-id>
```

`ariadne issue ls` lists open issues from an enabled repository, assigned to
your forge login by default, or every open one with `--all`. `goal create
--from-issue` reads one issue and uses its title and body to fill the goal.
The orchestrator reads them marked as somebody else's words, never yours,
since the issue could be anybody's; a title and description you type
yourself reach it in plain text.

```sh
ariadne forge tunnel
ariadne forge tunnel on
ariadne forge tunnel off
```

`ariadne forge tunnel` prints the webhook tunnel's switch, state, URL and
bound listener address; `on` and `off` set the switch. See [The forge
integration](forge.md) for enabling a repository's integration, how an
author keeps its request, what a `pr-reviewer` session does, and the tunnel's fallback
to polling; see [Configuration](configuration.md) for `gh_bin`
and the webhook keys.

## Query telemetry

`ariadne query` evaluates a PromQL expression over the daemon's metrics and
prints a table: one column per label of the result, then `VALUE`.

```sh
ariadne query 'sum by (seat) (ariadne_tokens_total)'
ariadne query 'ariadne_tokens_total' --at 2026-01-01T10:00:00Z
ariadne query 'rate(ariadne_tokens_total[5m])' --since 6h --step 1m
```

An instant query runs at now. `--at` moves it to an RFC 3339 time or a span
before now. `--since` runs a range query from a span before now (or an RFC
3339 time) to now, one point per `--step`; the step defaults to the span
over 250, rounded up to a whole second. A range adds a `TIME` column and
prints one row per point. The table flags apply, and `--format json` prints
the daemon's Prometheus answer whole. A refused query prints the daemon's
`error` sentence, such as `unsupported function stddev`. `--host NAME|all` reads
the metrics of one host or of every ready host.

`ariadne stats` is gone. See [Telemetry](telemetry.md#querying-metrics-and-logs)
for the supported PromQL and the metric names.

## Dashboards

`ariadne dashboard` manages Perses dashboard documents. Use `ls`, `get`, `set`, `reset`, and `rm`.

```sh
ariadne dashboard ls
ariadne dashboard get default
ariadne dashboard set mine dashboard.json
ariadne dashboard reset default
ariadne dashboard rm mine
```

## AI gateways

`ariadne ai-gateway` manages the OpenAI-compatible APIs that the daemon knows. Use `ls`, `add`, `edit`, `rm`, `models`, `coding`, and `default`.

```sh
ariadne ai-gateway add omlx --base-url http://127.0.0.1:8000/v1
ariadne ai-gateway models omlx
ariadne ai-gateway default omlx d3-ultra
ariadne ai-gateway default
ariadne ai-gateway default --clear
ariadne ai-gateway coding add omlx qwen3-coder
ariadne ai-gateway coding ls omlx
ariadne ai-gateway coding rm omlx qwen3-coder
ariadne ai-gateway edit omlx --api-key "$KEY"
ariadne ai-gateway rm omlx
```

Use `default GATEWAY MODEL` to select a decision model, `default` to show the
selection, and `default --clear` to clear it. `models NAME` marks the selected
model. Set or clear the default on `local`.

`coding` shows, adds and removes the models that [Claude Code runs
on](ai-gateways.md#run-claude-code-on-a-model). `coding add` and `coding rm`
take one or more model IDs. All three run on `local` only.

See [AI gateways](ai-gateways.md) for the key, the decision models, and other hosts.

## Custom workflows

A workflow is a linear kanban of columns a goal's tasks step through, one
agent per column. Ariadne ships two, `specification` and
`develop-review-land`; `ariadne workflow` manages the catalog the way `ariadne
skill` manages skills — a shipped one is reset rather than deleted, one of
your own is deleted rather than reset. See [Workflows](workflows.md) for the
document syntax and what each gate checks.

```sh
ariadne workflow ls
ariadne workflow show develop-review-land
ariadne workflow check --file draft.yaml
ariadne workflow create my-workflow --file draft.yaml
ariadne workflow update my-workflow --file draft.yaml
ariadne workflow reset develop-review-land
ariadne workflow rm my-workflow
```

`create` and `update` read the document from `--file`, or from stdin where
none is named or where `-` names it. `check` parses a draft without saving it anywhere: it prints
the document's columns, or the line a syntax rule broke on. `show` prints
the document whole, through `$PAGER`; `--format json` prints the DTO.

### Running a goal through a workflow

Every goal runs through a workflow. `goal create --workflow <name>` picks
it; left out, the goal takes its repository's default workflow.
`repo add --workflow <name>` and `repo update --workflow <name>` set that
default:

```sh
ariadne goal create --title "Add rate limiting" --repo ~/projects/api \
    --model codex-acp:<model-id> --workflow develop-review-land
ariadne repo update <repo-id> --workflow develop-review-land
```

The tasks of a goal come from its [plan document](how-it-works.md#the-plan-document).
`task create <goal-id>` adds a task after you approve the plan, or to a linked
goal. A goal in planning refuses it. A task is staffed one agent per column with
`--agent STEP[:SKILLS]=MODEL[@EFFORT]`, repeatable:

```sh
ariadne task create <goal-id> --title "Add the rate limiter" \
    --agent develop:coding=codex-acp:<model-id> \
    --agent review:code-review=claude-acp:<model-id>@high
ariadne task update <task-id> --agent develop=codex-acp:<other-model-id>
```

Leaving the `:SKILLS` half out stages the column's own skills. `task update
--agent` replaces the whole staffing.

With `goal create`, give `--repo REPO` once. `--from-issue` can supply the
repository when you omit `--repo`. You can omit `--title` and give a description. The
daemon uses its first line with text, and the orchestrator can give the goal a
more specific title as it starts. A task in a goal still needs `--title`.

`goal create --base BRANCH` names the branch that every task of the goal starts
from and lands on. Without it, the goal uses the base branch of its repository.
The named base is fixed at the create:

```sh
ariadne goal create --title "Add search" --repo ~/projects/api \
    --model codex-acp:<model-id> --base feature/search
```

A task of a goal takes no `--base` of its own, and `task create <goal-id>`
refuses the flag. `goal inspect` shows the repository with the base in effect.
`task inspect` prints it as `base`, except for a review or babysit
task. See [`goal-and-task-lifecycle`](../openspec/specs/goal-and-task-lifecycle/spec.md).

A task needs no goal. Leave the goal out and give `--repo`, a repository id or
registered path. `--workflow NAME` is optional; `--host NAME` names a ready
host. Without it, the daemon [picks the host](hosts.md#how-the-daemon-places-a-task).
`--host local` also leaves the choice to the daemon. `--depends-on` is refused,
since no other task is there to wait for. With a workflow, `--agent` staffs each
column as above. Without one, give exactly one `--agent` with no column.
`--base BRANCH` names the branch that the task starts from and lands on, in
place of the base branch of the repository:

```sh
ariadne task create -d "Bump the lockfile for the next release" --repo ~/projects/api \
    --agent :coding=codex-acp:<model-id>@high --host build
ariadne task create -d "Backport the fix" --repo ~/projects/api \
    --agent :coding=codex-acp:<model-id> --base release/2.1
ariadne task ls --no-goal
```

When you omit `--title` for a standalone task, its first agent can refine
the title taken from the description. The task keeps its original branch.

New tasks assigned to a remote host start as blocked worker drafts.
The source goal keeps their references and cached progress. The worker owns their execution and staffing.
Execution starts after the approval of the plan and dependency completion across hosts.
Both daemons use the same task ID. The worker needs no corresponding goal.
Older remote mirrors and linked goals keep their existing lifecycle.

Use the source goal's task commands to inspect and control this work.
Disconnected tasks retain acknowledged progress and show `(unreachable)`.
Cancellation remains pending until the worker confirms its outcome. A completion that wins cancellation stays finished.
The worker records dependency failures. An explicit source retry restores a blocked draft on the same task ID.
Execution still waits for source approval and completed dependencies.
The source retains cancellation coordination after goal deletion until the worker answers.
Workers need `remote-tasks-v1` and the `source-dependency-controls-v1` capability.
An incompatible worker produces an upgrade instruction before task creation.

`task ls` shows each task's current column in a `step` column, and `--step
<id>` narrows the list to it. A task that runs on another host adds a `HOST`
column after the title, which names that host. A host that cannot be reached
shows `(unreachable)` after its name. A task whose host the daemon has still to
choose shows `not chosen`. A list with no such task has no `HOST`
column. `task inspect` prints the workflow, the landing, the current
column, and one line per column — its skills, its pin, and its session.
On a worker, inspection uses the task’s saved workflow without a worker goal.
A goal filter can use the saved source-goal ID or its prefix.
With `--host all`, a source projection and worker response appear once.
`task history` paints the column a move left and the one it entered beside
the statuses. `goal inspect` prints the workflow and its columns, each with
its capability band — every rank it lists — and its gate:

```sh
ariadne task ls --step review
ariadne task inspect <task-id>
ariadne goal inspect <goal-id>
```

### Work with subtasks

A task on a step with a `subflow` has subtasks
([A step with subtasks](workflows.md#a-step-with-subtasks)). The agent of that
step creates them, and you can create one too while the task is on that step.
`task create --parent <task-id>` needs `--title`, and one `--agent` for each
step of the subflow. The parent gives the repository, the workflow and the
branch, so `--repo`, `--workflow` and `--base` are refused. `--depends-on` names
other subtasks of the same parent. `--parent-step` names the fan-out step, and
the default is the step that the parent is on:

```sh
ariadne task create --parent <task-id> --title "Add the search index" \
    --depends-on <subtask-id> --agent develop=codex-acp:<model-id> \
    --agent review=claude-acp:<model-id>
```

`task ls` prints each subtask below its parent, with its title indented. After
the step of a parent, it prints how many subtasks of that step ended, such as
`plan 1/3 · 1 failed`. `--top` lists only the tasks with no parent, `--parent
<id>` only the subtasks of one task, and `--tree <id>` a task with each subtask
below it. `session ls` and `events` take `--tree <id>` too:

```sh
ariadne task ls --top
ariadne task ls --parent <task-id>
ariadne session ls --tree <task-id>
ariadne events -f --tree <task-id>
```

`task inspect` prints the parent of a subtask, the line `waits for: subtasks
(1/2)` of a task that waits, and one line for each subtask. `task cancel` on a
task with subtasks says how many subtasks it cancels with the task.

`attach --step <id>` opens the console of that column's agent, live or not;
left out, it is the task's current column. `--seat agent` names the same
seat every stepped session carries, on `task attach`, `task logs` and
`session ls` alike:

```sh
ariadne task attach <task-id> --step review
ariadne session ls --seat agent
```

## Output and troubleshooting

Listings print tables by default. Add `--format json` for JSON, `-q` for ids
only, `-o wide` for every column, or `--columns id,title,age` for selected
columns. `--no-pager` writes long output directly to standard output.

```sh
ariadne task ls -o wide
ariadne task ls --columns id,title,age
ariadne task ls -q | xargs -n1 ariadne task inspect
ariadne doctor
```

`ariadne doctor` checks the CLI, daemon, configuration, service, and ACP
agents. It gives the reason for each agent that cannot run a session. It also
names each agent that an unfinished goal or task is pinned to and that is not
installed, with its install command. With no ready agent, it names the
commands that list and install one.

It gives a warning where `node` or `npx` is missing, because the pinned OpenSpec
needs them. The warning does not change the exit code.

## Update an SSH worker

Select the worker by name.
Updates use its saved SSH address and socket.

1. Create a JSON request with binary selections, tool selections, or both.
2. Run `ariadne host update builder --request worker-update.json`.
3. Read progress with `ariadne host update-status builder`.

A tools-only request leaves worker binaries in place:

```json
{"tools":{"agents":["codex-acp"],"github":true}}
```

A binary-only request leaves agent programs in place:

```json
{"source":{"kind":"daemon"}}
```

This selects the settings daemon’s own version.
A source daemon builds its commit on the worker before maintenance starts, as setup does.
Omitting `source` updates no Ariadne programs.
Combine both sections to update binaries and tools together.
The source also accepts an explicit verified release, as described under [worker setup](#install-an-ssh-worker).
Local binary paths refer to the settings daemon machine.
Do not include SSH settings, credentials, or repositories in update requests.

The Desktop Hosts screen offers the same selections under **Update** in the row of the machine.
Select **Update Ariadne binaries**, **Update agent tools**, or both.

The current worker and selected replacements must support maintenance.
Ariadne checks the current worker before transfer.
It checks staged replacements before changing installed binaries.
Unsupported versions produce guidance and preserve installed worker binaries.
Updates use Ariadne's own CLI for maintenance requests.
Only a source build on a worker without Rust needs curl.

Maintenance prevents new task starts and lets running tasks finish.
The operation then changes selected programs, restarts the service, and checks health.
Successful maintenance restores scheduling.
Automatic configuration synchronization never updates the Ariadne programs of a worker.

Selected tool updates require user-owned Homebrew for Git and optional GitHub CLI.
A required Node or uv runtime uses Homebrew, or an install in the user's home directory (see setup below).
An update upgrades a runtime that setup installed there, and leaves one that you installed.
The provider CLIs use the npm prefix of the worker user.
An update installs, upgrades and removes no agent: the sync does that.
Unsupported programs require manual installation.
No update runs administrator commands.

A failed update retains completed steps and reports the failed step.
Ariadne checks worker health after failure.
A healthy worker resumes scheduling.
Pending configuration maintenance can still delay new task starts.
Failed health checks or maintenance release leave scheduling held and report a separate resume error.

Correct the cause or change the failed selections, then retry.
For example, remove an unsupported tool or select another verified release.
Retries preserve unchanged completed steps and rerun work affected by changed selections.
Running operations refuse selection changes until they finish.

See "Update route" and the requirements after it in [`hosts`](../openspec/specs/hosts/spec.md) for the update contract.

## Install an SSH worker

1. Create a worker account and configure noninteractive SSH authentication and host trust.
2. Inspect the worker with `ariadne host inspect builder --ssh ssh://worker@build-machine:22`.

   Inspection requires no worker tools and changes no worker files.
   It reports the platform, available commands, credential-file presence, and user-service prerequisites.
   Provider login verification runs during setup because provider commands can create files.
   Each prerequisite names the missing capability, its resolution, and the recheck procedure.
   Inspection also lists the agents that are installed or configured on this machine, and credential transfers.
   It prints each agent, and GitHub CLI, under one of three groups:

   - **Ariadne installs**: setup installs the item.
   - **Already present**: the item is on the worker, and nobody installs it.
   - **Manual**: you install the item or sign in by hand on the worker.

   For an agent, the group is about what the agent needs on the worker: its runtime and its provider CLI.
   A manual item gives the reason and, where one exists, the command to run on the worker.
   An agent that this daemon can run on its own machine says `on this machine`.
   It gives a warning where the worker has no `node` or no `npx`, because the pinned OpenSpec needs them.
   Setup continues with that warning, and review repeats it.
   Inspection lists each sign-in, whether Ariadne can copy it, and the command that signs in on the worker.
   Add `--format json` for the `InspectionDto`, with its `agents`, `github`, `sign_ins` and `warnings` fields.

3. Create a request file on the machine where you run the CLI:

   ```json
   {
     "ssh": "ssh://worker@build-machine:22",
     "source": {
       "kind": "local",
       "cli": "/absolute/path/to/ariadne",
       "daemon": "/absolute/path/to/ariadned"
     }
   }
   ```

   You can also use a request that contains only `ssh`.
   Omission of `source` selects `{"kind":"daemon"}`.
   A release daemon downloads and verifies its own version for the worker’s platform.
   A source daemon builds its own commit on the worker:

   - It packs the commit from the checkout that built it, and sends it through SSH.
   - The worker gets the commit only. Uncommitted edits and untracked files stay on this machine.
   - Setup refuses before any transfer when the checkout or the commit is missing on this machine.
   - The worker needs a C compiler, a linker, the C library headers, and network access to crates.io.
     Setup compiles and links a small C program to check them.
   - When the worker has no Rust that runs, setup installs it with rustup in the user's home directory.
     This needs `curl` on the worker, unless `rustup` is already there.
   - Setup runs no administrator command. Review shows a missing compiler, linker, header, or `curl` under "Manual".
     Each manual item has the install command for the worker's OS.
     Setup stays incomplete until you install the item and run `ariadne host resume`.
   - The worker builds both programs in release mode, in `~/.ariadne/worker-build`.
     A first build takes several minutes. When the build fails, read `build.log` in that directory.
   - A retry uses a completed build of the same commit again.

   Inspection reports the method, version, tag, commit, and uncommitted status in `binaries`.
   See [`hosts`](../openspec/specs/hosts/spec.md) for the full rules.

   The source daemon machine runs the settings daemon.
   Both `cli` and `daemon` paths refer to files on that machine.
   Both binaries must match the remote OS and architecture.
   For a verified release, replace `source` with:

   ```json
   {"kind": "release", "repository": "owner/ariadne", "tag": "v1.0.0"}
   ```

   Add optional tool and credential selections to the request:

   ```json
   "tools": {"agents": ["codex-acp", "claude-acp"], "github": true},
   "credentials": ["codex", "github"]
   ```

   Select agents that are installed on this machine. Setup prepares the worker for each one: Node.js for an `npx` agent, uv for a `uvx` agent, and the provider CLI of Codex or Claude.
   Setup installs no agent. The sync [installs the agents of this machine](hosts.md#the-agents-of-a-host) after setup connects the worker.
   Setup also installs Git and selected GitHub tooling.
   Missing Git and GitHub CLI use an existing user-owned Homebrew installation.
   A missing Node.js or uv uses Homebrew when it is user-owned. Otherwise setup installs it in `~/.local`, with no administrator command:
   Node.js from the current LTS archive on nodejs.org, checked against its `SHASUMS256.txt`, and uv with the installer from astral.sh.
   If `/bin/bash` is missing, the step tells you to install Bash there and resume setup.
   The worker needs `/bin/bash` for runtime process supervision, `curl`, and for Node.js `tar`, and network access to nodejs.org or astral.sh.
   A failed install shows the network access and the command to run by hand.
   Otherwise, setup reports administrator prerequisites without running administrator commands.
   Custom commands require manual installation.

   Credential selections reference credentials on the source daemon machine.
   `codex` copies its default `.codex/auth.json` through SSH with private file permissions.
   `github` obtains the source GitHub CLI token for `github.com` and sends it through SSH input.
   GitHub CLI stores the worker login and configures Git authentication.
   No selection copies any other credential.
   Keychains, SSH keys, Claude credentials, and OpenCode credentials require separate worker login.
   Credential values never belong in the request file.
   The daemon rejects unknown credential references before it stores an operation.

   Setup checks Codex, Claude, and selected GitHub authentication before completion.
   Other agents lack supported authentication checks and leave setup incomplete.
   Complete their login separately; setup does not automate provider login flows.
   Progress names each tool, credential transfer, and authentication check.
   Retries preserve successful installations and credential transfers. Authentication checks run again.
   npm checks the provider CLI in the worker user's global installation prefix and preserves installed packages.
   Retry with exactly the original request, including its selections.

   Add selected source repository IDs and worker destinations:

   ```json
   "repositories": {"SOURCE_REPOSITORY_ID": "~/workspace/project"}
   ```

   Find source IDs with `ariadne repo ls --format json`.
   The proposed workspace root is `~/workspace` on the worker.
   Change each destination to an absolute path or a path that starts with `~/`.
   Setup expands `~/` with the worker home from the SSH probe.
   Git clones committed history from the selected repository's remote.
   Local edits and untracked files stay on the source machine.
   Git and forge authentication must work on the worker.
   For an SSH remote, setup copies this machine's `known_hosts` entry for the Git host to the worker, so the worker trusts the key you already trust.
   With no such entry, the clone step names the host and the `ssh -T` command to run once on the worker.
   Setup reports missing remotes, untrusted host keys, authentication failures, missing branches, and existing destinations in the repository steps, by repository name.
   It never replaces an unrelated directory.
   A matching registered forge checkout keeps its existing worker path.
   Matching uses forge kind, host, owner, and name, with the same base branch preferred.
   Completed clones and registrations survive retries.
   Existing settings and learned permissions follow the normal host synchronization.
   After setup completes, submit the same request with changed repository selections to populate more repositories.
   This explicit update preserves existing checkout paths.
   Desktop Settings provides repository checkboxes and editable destinations in the worker setup form.

4. Review the plan with `ariadne host review builder --request worker.json`.

   Review shows installations, selected credential transfers, repository destinations, preserved settings, and prerequisites.
   It prints one plan item for each thing that the request causes, under the same three groups.
   Each manual item gives its reason and, where one exists, the command to run on the worker.
   Review changes no worker files and starts no setup operation.
   Add `--format json` for the `SetupReviewDto`, with its `plan` field.

5. Apply the selections with `ariadne host setup builder --request worker.json`.
6. Read progress with `ariadne host setup-status builder`.

   Progress prints each step with its title, its name, its state and its error.
   Each step is under one of the three groups.
   A step that found its item on the worker and installed nothing is under **Already present**.
   A step that waits for manual work is under **Manual**, with the same reason and command as its plan item.

7. Resolve manual prerequisites on the worker.
8. Run `ariadne host resume builder` to recheck prerequisites and continue the saved operation.

Setup continues independent automatic actions when a selected tool or login needs manual action.
The worker remains incomplete until all selected required actions succeed.
Resume retains completed installations, credential transfers, clones, and registrations.
Desktop provides Inspect worker, Review setup, an explicit apply button, and Recheck and resume setup.
A changed selection requires a new review before application.
Load setup progress by worker name to resume without entering the selections again.

Run `ariadne host setups` to list each saved setup and update with its state and SSH address.
Run `ariadne host discard builder` to delete the saved record of a setup in state `incomplete` or `failed`.
The commands use `GET /v1/host-setups` and `DELETE /v1/hosts/{name}/setup`.
Discard changes no file on the worker. It refuses a setup that is `pending`, `running` or `complete`, and it never discards an update.
A new setup with the same name then starts from the first step.

Setup uses existing SSH keys, agent access, and SSH configuration without password prompts.
Inspection reports missing Git and tar. Install prerequisites manually when no supported automatic installation is available.
Release verification requires GitHub CLI 2.102.0 or later on the source daemon machine.
An administrator must provide missing system packages or user service support.
Linux workers need systemd user services and lingering for operation after logout.

Setup preserves worker data, configuration, existing service definitions, and completed installation steps.
It installs binaries in `~/.local/bin` and registers the platform's user service.
For new services, setup captures the remote user's PATH through a noninteractive login shell and prepends `~/.local/bin`.
Setup uses only PATH text between probe markers and ignores login-profile banners and other output.
If the shell fails, markers are missing, or the marked PATH is empty, setup uses the SSH session's PATH.
A PATH with control characters stops setup before transfer.
Existing service files retain their PATH and other machine-specific settings through retries.
Update an existing service file yourself if its PATH lacks required tools.
A custom remote daemon socket needs the request's optional absolute `remote` path.
The default socket is `~/.ariadne/ariadne.sock` on the worker.
A failed or incomplete status returns a failure exit code.
A complete status requires the daemon to answer and the connection to be registered.
Use `--format json` for operation state and per-step results.

The Desktop Hosts screen provides the same steps in its **Add machine** dialog.
Select **Install Ariadne on a machine through SSH**, then follow the steps Connect, Select, Review and Install.
Select **Connect to a daemon that already runs** for the same change as `host add`.
Each row has **Edit** and **Remove**, for the same changes as `host edit` and `host rm`.
Remove does not stop the daemon on the host.
Select **Check again** on the Install step to resume a stopped setup with its original request.
A failed tool other than Git, a credential copy or a sign-in check also has **Skip**.
A skipped step keeps its instructions, and **Continue setup** goes on without it, so the machine can connect.
Install the skipped item by hand later, or select it again in an update.
Agent installation, credential transfer, and repository cloning are separate operations.
See "Start of a worker setup" and the requirements after it in [`hosts`](../openspec/specs/hosts/spec.md).

## Selecting a host

Without `--host`, commands use the resolved daemon endpoint.

Use `ariadne host ls` to list configured hosts. The columns are `name`, `icon`, `kind`, `status`, `cpu`, `load`, `memory`, `swap`, `disk`, `pressure`, `held`, `endpoint`, `remote`, `sync`, `missing`, `skipped`, `error` and `sync_error`.
`cpu`, `load`, `memory`, `swap` and `disk` are the latest sample of the host's machine.
`pressure` is the worst level of the sample: `ok`, `warn` or `hold`.
`held` names the metrics that hold the host, for example `memory 92 %`.
A held host starts no new task and no next column. See [Host limits](configuration.md#host-limits).
A host that is down, or that sends no stats, shows `-` in these columns.
The `sync` column is `in_sync`, `pending`, `pending_restart` or `failed`.
`pending_restart` means the worker waits for admitted tasks before applying registry changes. `missing` counts the repositories the host lacks. `skipped` counts the learned permissions not pushed. `remote` is the far address of an `ssh` host. `sync_error` is why the last push failed, or the warnings of a host that is `in_sync`, for example an agent that the host cannot install. `--columns` selects them, and `--format json` prints the host objects.
Use `ariadne host reconnect NAME` to reconnect one named host, or `ariadne host reconnect all` for each named host.
The command waits until each host is `ready` or `down`, up to `--timeout SECONDS` (default 30).
It then prints one row per host, with the columns of `host ls`; `--format json` prints the hosts.
It exits 1 when a host is not `ready` at the end. `local` cannot be reconnected, and `--host` does not apply to it.
Use `ariadne host add NAME --endpoint ENDPOINT [--remote REMOTE] [--color COLOR] [--icon NAME | --no-icon]` to add a host, and print its row.
Use `ariadne host edit NAME` with `--endpoint`, `--remote`, `--no-remote`, `--color`, `--no-color`, `--icon` or `--no-icon` to change it. Only the flags you give change, and you must give one.
For example, `ariadne host edit local --icon laptop-minimal` sets the desktop icon for this machine.
Use `--no-icon` to restore the default. The `ICON` column prints the stored Lucide name or `-`.
Use `ariadne host rm NAME` to remove a host and print its name.
`--color` takes `red`, `orange`, `amber`, `green`, `teal`, `blue`, `violet` or `pink`. On these commands, `--endpoint` and `--color` belong to the host. Put the global `--endpoint` before `host`.
They run on the local daemon, and `--format json` prints the host.
Use `--host NAME` to run a command on a ready host from the local daemon's registry.
`--endpoint` still selects the local daemon that supplies this registry.
`--host local` selects that same daemon.

Use `--host all` for reads only.
A list across hosts is one list, read from every ready host at the same time.
It looks like the same list without `--host`, with a leading `HOST` column.
A task list also shows the host of each task in a `TASK HOST` column, when one of its tasks runs on another host.
The columns line up across hosts, and `--columns`, `--no-trunc` and `-q` work as usual.
Rows follow registry order. A summary line, such as `3 of 12 sessions`, counts every host.
`attention --host all` keeps its bullets and names the host of each item.
With `--format json`, the JSON keeps its form, and each item has a `host` field.
In `session ls` JSON, `total` counts every host and `next_cursor` holds one cursor for each host.
A hint, such as `Next:`, starts with its host and adds `--host NAME`.
To continue with `--cursor`, select one host with `--host NAME`. `--limit` applies to each host.
A host that lacks the ID of a filter, such as `task ls --goal G`, adds no rows.
When no host has that ID, the command fails as not found.
A host that is down, has no endpoint or fails produces a warning.
One successful host gives exit code 0.
With `--watch --host all`, goal, task, session and PR lists redraw one merged table after host changes.
`attention --watch --host all` redraws its merged view too.
`events -f --host all` follows every ready host and labels each line with its host.
JSON event lines have a `host` field.
`daemon logs -f --host all` labels each log line with its host.
Task and session logs find the host with the ID before following it.
An unavailable host produces one warning. Other hosts continue after a host drops, without reconnecting to it.
Ctrl-C stops all followers. These forms also work when the registry contains only `local`.
A command for one ID, such as `task inspect`, finds the host that has the ID.
Its first line is `host: NAME`, and in JSON the answer has a `host` field.
When the ID or its prefix matches on two hosts, the command is refused, and the message names both hosts.
`no host has that ID` prints only when each ready host answered not found. A host that fails prints its own error as a warning.
`attach`, `goal attach` and `task attach` find the host in the same way.
A read that every host answers prints one block for each host, headed by the host name.
These reads are `version`, `daemon status`, `doctor`, `models show`, `ai-gateway models`, `ai-gateway default` with no arguments, `skill get`, `skill inspect`, `workflow show`, `permissions ai show`, `permissions ai test`, `forge tunnel`, `workflow check` and `completions`.
With `--format json`, such a read prints an array, and each item has a `host` field.
`daemon logs --host all` prints the recent lines of each host, each led by the host name.
A host that is down or fails prints one warning on stderr, and the other hosts still print.

Writes run on one host. With `--host all`, a write is refused, and the message names the hosts that take it.
Skills, workflows, permissions and repository settings are written on `local`.
The local daemon syncs these settings to every host.
On a named host, these commands write the host's own settings:

- `repo add PATH [--branch BRANCH]`, `repo update ID --path PATH` and `repo rm ID`.
  A synced flag, such as `--description`, `--workflow`, `--landing` or `--specification`, is refused on a named host.

Some commands run on `local` only, and refuse `--host NAME` and `--host all`:

- `models rank`, `models enable`, `models disable`, `dashboard set`, `dashboard rm`, `dashboard reset`, `ai-gateway add`, `ai-gateway edit`, `ai-gateway rm`, `ai-gateway coding ls`, `ai-gateway coding add`, `ai-gateway coding rm`, `ai-gateway default GATEWAY MODEL`, `ai-gateway default --clear` and `forge tunnel on|off`. `local` writes these settings and syncs them to every host.
- `agent install`, `agent upgrade` and `agent uninstall`. Agents are installed on `local`.
- `host ls`, `host setup`, `host setup-status`, `host setups`, `host discard`, `host update`, and `host update-status`, which use the local daemon.
- `daemon start`, `daemon stop` and `daemon restart`. `daemon status` and `daemon logs` accept a host name.
- `completions install`, which writes the shell configuration of this machine.

An unknown host name gets a message that names the configured hosts.
A host that is not ready gets a message with its status and its error.
`daemon status --host NAME` shows only that host's health and version, with no service manager or TCP setting of this machine.
`daemon logs --host NAME` prints that host's log. When the host does not answer, the command fails with the reason and never prints the local log file.
`daemon --home PATH status --host local` and `daemon --home PATH logs --host local` use the daemon of that home.
`query` accepts a host name or `all`. An unknown host, or one that is not ready, ends with exit code 2, as for every command. With `all` one query runs over the series of every ready host. The table has `HOST` as its first column when the result keeps the `host` label. An aggregation keeps it with `by (host)`, or with a `without` that does not name `host`. A host that did not answer prints `warning: <host>: <reason>` on stderr.
Shell completion offers configured names and `all`.
A `--host` value that looks like an address gets a message that names `--endpoint`.
Addresses formerly passed through `--host` must use `--endpoint`.

See [Addressing another daemon](configuration.md#addressing-another-daemon) for endpoint resolution.

## Command reference

All commands accept `--endpoint`. Use [`--host`](#selecting-a-host) to select a configured host.
Table commands also accept `--format`,
`--color`, `--no-trunc`, `-q`, `--output`, and `--columns`; long output
accepts `--no-pager`. Use `ariadne help [COMMAND]` or `COMMAND --help` for
the built-in help screen.

| Group | Commands and options |
| --- | --- |
| `host` | `ls` lists configured hosts and their connection status. |
| `version`, `doctor` | No command-specific options. |
| `daemon` | `start`, `stop [--timeout SECONDS]`, `restart [--timeout SECONDS]`, `status`, and `logs [-f]`; each accepts `--home PATH`. |
| `agent` | `ls [--available]`, `install AGENT`, `upgrade AGENT`, `uninstall AGENT`, `refresh`, and `update AGENT [--flag FLAG]... [--clear-flags\|--reset]`. |
| `models` | `ls`, `show MODEL`, `enable MODEL`, `disable MODEL`, `rank MODEL RANK\|--clear`. |
| `ai-gateway` | `ls`, `add NAME --base-url URL [--api-key KEY]`, `edit NAME [--base-url URL] [--api-key KEY\|--clear-api-key]`, `rm NAME`, `models NAME`, `coding ls NAME`, `coding add NAME MODEL...`, `coding rm NAME MODEL...`, `default [GATEWAY MODEL\|--clear]`. |
| `skill` | `ls`, `get NAME`, `inspect NAME`, `create NAME [--file FILE] [--scope orchestrate\|produce\|review\|explain\|operate\|specification]`, `set NAME [--file FILE]`, `reset NAME [-y]`, `rm NAME [-y]`. |
| `workflow` | `ls`, `show NAME`, `check [--file FILE]`, `create NAME [--file FILE]`, `update NAME [--file FILE]`, `reset NAME [-y]`, `rm NAME [-y]`. |
| `repo` | `ls`, `inspect ID`, `add PATH`, `update ID`, `rm ID [-y]`. Add and update use `--branch`, `--description`, `--permission-mode auto\|ask\|learn\|ai`, `--workflow`, `--landing merge\|pr`, `--specification openspec`, and `--forge on\|off`; update also uses `--path`. |
| `goal` | `create --model AGENT:MODEL [--title] [-d\|--description] [--from-issue] [--repo REPO] [--effort] [--workflow] [--base BRANCH]`; `ls [--status STATUS,...] [-a] [--watch]`; `inspect`, `complete`, `cancel [-y]`, `rm [-y]`, and `attach` take an ID. |
| `task` | `create [GOAL] [--title TEXT] --agent [STEP][:SKILLS]=MODEL[@EFFORT] [--description] [--depends-on]... [--repo] [--base BRANCH]` (the title is required with `GOAL`, and `--base` is only for a task with no goal); `update ID` accepts `--title`, `--description`, repeatable `--agent` and `--depends-on`, or `--clear-depends-on`; `ls` accepts `--goal`, repeatable `--status`, `-a`, `--step`, and `--watch`; `inspect`, `history`, `approve [--note TEXT]`, `send-back --note TEXT`, `cancel [-y]`, `retry`, `rm [-y]` (a failed, finished or cancelled task), `move [--to HOST]`, `diff`, `attach [--seat] [--step]`, and `logs [--seat] [-f] [--steps] [--tail] [--since] [--kind]...` take an ID. |
| `session` | `ls` accepts `--agent`, `--task`, `--goal`, `--pull-request`, repeatable `--status`, `--seat`, `--attention`, `--dir`, `--since`, `--until`, `--search`, `--limit`, `--cursor`, `-a`, and `--watch`; `switch ID --model AGENT:MODEL [--effort]`; `inspect ID`; `send ID TEXT`; `logs ID [-f] [--steps] [--tail] [--since] [--kind]...`; `resume ID`; `kill ID [-y]`. |
| `events`, `attention`, `attach` | `events [-f] [--goal] [--task] [--session] [--kind]...`; `attention [--watch]`; `attach ID [--seat orchestrator\|agent\|reviewer\|keeper]`. |
| `query` | `query EXPR [--at RFC3339\|SPAN \| --since RFC3339\|SPAN [--step SPAN]]`; evaluates the supported PromQL subset at now, at `--at`, or as a range from `--since`. |
| `pr`, `issue`, `forge` | `pr ls [--repo] [--mine\|--review-requests] [--watch]`, `inspect REPO NUMBER`, `search --repo REPO QUERY`, `refresh [--repo]`, `review REPO NUMBER [--model] [--effort] [--skill]... [--attach\|--stop\|--again]`, `babysit REPO NUMBER [--model] [--effort] [--skill]... [--attach\|--stop]`; `issue ls --repo REPO [--all]`; `forge tunnel [on\|off]`. |
| `permissions` | `ai show`, `enable`, `disable`, `set` with `--gateway`, `--model`, `--allow-threshold`, or `--deny-threshold`, and `test --tool TEXT --input JSON [--kind] [--option]... [--location]... [--workspace]`; `learned list [--repo]`, `show ID`, `rm ID`, and `scope ID all\|repository`. |
| `completions`, `mcp` | `completions SHELL [--static]` for bash, elvish, fish, PowerShell, or zsh; `completions install [--shell bash\|zsh\|fish]`; `mcp serve`. |

`ariadne task move TASK [--to HOST]` moves a task that has no running agent to another host.
With `--to`, the task goes to `local` or a ready host from `ariadne host ls`; without it, the daemon picks the host.
A successful move prints the task id and its new host.
A refusal prints the daemon's reason and exits non-zero.
When the old host has not answered yet, the move reports that it is pending and finishes by itself; the command exits with the conflict code.

A successful `ariadne task retry` prints the returned task status. For a remote
task, the source can still report `failed` while delivery is queued; the status
changes when the worker acknowledges recovery. See [`http-api-event-stream-and-usage`](../openspec/specs/http-api-event-stream-and-usage/spec.md).

To wake an existing keeper immediately, run `ariadne pr babysit <repo> <number> --again`.
This works on requests a task keeps. It sends untold news or asks the keeper to read the request again.
Do not combine `--again` with `--model`, `--effort`, `--skill`, `--attach` or `--stop`.
The daemon decides readiness and promotes checked drafts. Sessions make no readiness report.

## Run a standalone agent relay

Use the `relay` subcommand of the installed `ariadned` binary.
Start one ACP agent with a session ID:

```sh
ariadned relay --session example --agent codex --task task1 -- codex-acp
```

Use `--home PATH` to select another Ariadne home.
The pane shows session status and an attach command without a daemon connection.
The daemon does not use this relay yet.
The displayed attach command will reach it after daemon integration lands.
Use Ctrl-C to stop the agent group and remove the session files.
An upgrade leaves each running relay on its existing code until its session stops.
Future daemon integration must use the versioned greeting to preserve compatibility with older relays.

Integrators can use the socket and journal contracts in
[`agent-relay`](../openspec/specs/agent-relay/spec.md).
