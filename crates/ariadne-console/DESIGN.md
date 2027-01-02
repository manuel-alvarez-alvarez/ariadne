# The design of the console

This page records the design of the full-screen console of `ariadne attach`
and of the daemon terminal route. It holds the audit of the console before
the redesign, the design direction, the catalogue of components, mockups
drawn from the real console, the evaluation, and the known gaps.

The rules that the code obeys are in
[`sessions-terminals-and-logs`](../../openspec/specs/sessions-terminals-and-logs/spec.md).
A quoted title in this page is the title of a requirement there.
The research behind the decisions is in [RESEARCH.md](RESEARCH.md). In this
page, **V** marks a fact that a source or a test shows, and **J** marks a
design judgment.

## 1. Research, in short

The full report compares OpenCode, Crush, Claude Code, Codex, Toad, Pi,
Gemini CLI, Aider, Herdr, Zed, lazygit, k9s, Helix and Zellij, with a link
for each finding. Its second part compares the nine coding-agent
applications in 31 categories, one table each, and says "not verified"
where it has no evidence. No application was run for it. These findings
changed the design:

1. Codex merged its executed commands into one "Ran N commands" row with no
   way back, and users objected until 0.153 restored them (**V**, RESEARCH
   [c14]). So a fold says which verbs ran, and a failure always leaves the
   fold.
2. OpenCode's quiet level summarises a run as "3 commands, 1 edit, 4 reads"
   (**V**, [o2]). The run handle of this console does the same from the
   kinds of its calls. Its fold glyph and label draw dim, like the `… N more lines` hint, to show that the row opens.
3. Pop-up permission dialogs hide the context, and users approve blind
   (**V**, [r10], [c17]). This console puts the picker under its call in the transcript.
   The call and the decision stay together.
4. Crush starts a dangerous request on Deny, and Codex labels each option
   with its scope (**V**, [r2], [c3]). This console now starts on the option
   that allows once and tags each lasting option `remembered`.
5. Painted truecolor themes go white on white on light terminals, and a
   colour-blind user asked for the terminal's own colours (**V**, [o8],
   [r9]). Pi and Codex read the real background instead (**V**, [p2],
   [c6]). The daemon terminal route cannot ask the terminal anything, so
   this console keeps the sixteen terminal colours and paints no surface.
6. Claude Code caps the width of prose in a wide terminal (**V**, [a3]).
   This console wraps prose at 100 columns.
7. Crush shows a sidebar from 120 columns, and OpenCode makes it an overlay
   at 120 columns or less (**V**, [r1], [o1]). A sidebar of 34 columns
   leaves a readable transcript only from about 140 columns (**J**).

## 2. Audit of the console before the redesign

The audit drew the console at 80 by 24, 100 by 30, 120 by 35 and 160 by 45
with a realistic session: a seat brief, a prompt, a run of reads and
searches, an answer with a list and code, a run with an edit, a failed test
and a running subagent, a plan, and a running command.

### What was already strong, and stays

- One status row, ranked facts that drop from the lowest rank on a narrow
  row, and a terminal title that carries the session name
  ("Two status rows").
- A transcript that moves only when the reader moves it, a sign for new
  lines below a held view, and a view that keeps its top item on a resize
  ("Head row of an opened block", "Top item at a resize").
- Requests that keep the call and selected choice in sight on a short screen
  ("Picker that does not fit").
  Permissions now draw under their call in the transcript.
- Folded runs that show only their handle, and read and search groups
  ("Content of a run handle", "Group of read and search steps").
- One meaning for each glyph, held by a test (`theme.rs`).
- The untrusted highlight ("Highlight of untrusted text"), copy as `ariadne session logs` prints
  ("Copy of the item at the cursor"), and the `?` overlay of every key
  ("Keys overlay").

### Problems found

| Problem | Where | Effect |
| --- | --- | --- |
| A head row `◆ System`, `❯ User`, `● Assistant` on every message | "Agent message with no head row" | Three rows of labels for each exchange; the eye reads labels, not content |
| The seat brief shows whole above every prompt | "Row of the seat brief" | A long brief takes the first screen of a session |
| A failed call is only a count, `1 failed`, inside a closed run | "Color of the failed count" | The reader opens the run to learn which command failed |
| The handle says `Tools · 4 done · 4s` | "Content of a run handle" | No word of what the run did; the time is in the text, so handles do not align |
| Assistant text is green, like a done step | `theme.rs` | Colour said "agent" in one place and "success" in another |
| Yellow for a running tool, a code span and a warning | `theme.rs` | Colour did not say whether something needed a person |
| Cyan headings, cyan user text | `theme.rs` | Colour on long prose, and an answer looked like a mix of widgets |
| The permission picker put `❯` before the question, the picked mark | "Content of a permission picker" | One glyph had two roles in one bar |
| The default pick was option 1, often `Always allow` | "Start pick of a new permission" | Enter by reflex gave a lasting allow |
| The bar's closing rule sat on the input's top rule | "Top rule of a permission" | Two rules in two rows |
| The input box looked the same with and without the keys | "Two zones of the screen" | The reader could not tell which zone took the next key |
| An answered question stayed whole, with every choice | "Folded row of a closed question" | Old decisions took as much room as open ones |
| A wide terminal drew 160-column lines of prose | "Width of message prose" | Lines too long to read |
| A wide terminal had no place for the plan, the context and the agents | "Strip of subagent links", "Plan line above the input", "Two status rows" | Facts competed for one status row |
| `no turn yet: what you type below is the first prompt` | "Empty transcript" | No word of how to send, or where the keys are |

## 3. Design direction

### Philosophy

The transcript is a document of one conversation. Text that a person wrote
or must decide on is loud. What the agent did is quiet, and opens on
request. Colour says a state, never an identity. Every row earns its place.
(**J**)

### Colour

Six roles, each one of the sixteen colours of the terminal (`theme.rs`):

| Role | Colour | Used for |
| --- | --- | --- |
| Accent | magenta | the bar of a typed prompt, the box that has the keys, a pick, a `recommended` tag, the plan line |
| Active | cyan | a running call, a running turn, the entry in progress, the running count |
| Success | green | a done mark, an added line |
| Warning | yellow | `◇` and what waits for a person, `remembered`, a context from 80% |
| Error | red | a failed mark, the failed count, a removed line, a context from 95% |
| Muted | dim | routine marks, icons of kinds, times, metadata |

The daemon's prompts take blue, which no state uses. Code spans are blue
too. Prose, headings and answers are the terminal's own foreground, with
weight for emphasis.

The suggested palette of the task (background `#15171C`, surface
`#1E222A` and so on) was not taken. The daemon terminal route writes bytes
to a socket and cannot ask the terminal for its background, so a painted
surface would be wrong on every light terminal. With the sixteen colours,
the terminal theme decides each hue, and light and dark themes both read.
The one painted background is the selection, which existed before. (**J**,
from RESEARCH section 9)

No colour stands alone: each comes with a glyph or a word that says the same
thing (`✓`, `✗`, `◇`, `failed`, `running`, `remembered`).

### Typography and spacing

- Bold marks a heading, a question, the call a permission allows, and a pick.
- One blank row separates two blocks. Rows in a block have no blank between
  them.
- The transcript has one column of margin on each side. Every body starts
  two columns in: two blank columns, or the bar and a space.
- Step rows start four columns in, under the handle of their run.
- Each tail (diff counts, time) ends at the right edge, so tails align.
- Prose wraps at 100 columns at most.

### Glyphs

| Glyph | Meaning |
| --- | --- |
| `▎` | a prompt: what you typed (accent) or what the daemon sent (blue) |
| `▸` `▾` | closed, open |
| `✓` `✗` `⊘` | done, failed, cancelled |
| `◐` and the spinner | in progress |
| `○` | pending, queued |
| `◇` | waits for a person |
| `↳` | a subagent |
| `$` `≡` `✎` `⌕` `⇣` `⌫` `→` `∴` `⇄` `⋄` `☰` | the kinds of calls, and a group |
| `☐` `◐` `☑` | a plan entry |
| `─` | a boundary: a turn, a bar, the input |
| `▰` `▱` | a share of the context window |

The test `one_glyph_has_one_meaning_over_the_whole_transcript` holds this
table.

### Hierarchy

| Content | How it shows |
| --- | --- |
| A pending permission | its transcript picker, or `◇ permission waiting` above the input while off screen |
| An open question | the live transcript picker, or `◇ question waiting` above the input while off screen |
| An error of a turn | always shown, also in a closed turn |
| Your prompt | the accent bar, full text |
| An answer of the agent | plain text, no label |
| A failed call | under its run's handle, also while the run is closed |
| A running call | under its run's handle |
| A run | one handle row: what it did, failures, `+N -N`, time |
| A finished question | one folded row |
| The seat brief | one folded row |
| Metadata | dim, at the right edge |

### Layout

| Width | Layout |
| --- | --- |
| Every width | transcript, then the strip of subagents, the plan line, the bar, the input, row 1 and row 2 |

The console has no sidebar. Row 1 holds the state and `? keys`. Row 2
holds the seat, the host, the model and the mode on the left, and the
context, the tokens and the cost against the right edge. Where row 2 leaves
the transcript fewer than 6 rows, it does not show, and row 1 holds the
model, the context share and the cost. The layout keeps every rule of the
console at 60 by 24.

### Density

Each block has its own fold, so a reader opens one call, one run or one
brief without a change of the whole screen. A global density mode was not
built (section 7).

## 4. Component catalogue

Each component lists only the states that it has. "Keys" names the keys
that act on it. The titles under a component
are its requirements. A component that this
console does not have says so, and says what takes its place.

### User message

Requirements: "Mark of a typed prompt", "Fold of a long prompt".

| State | Appearance |
| --- | --- |
| Default | `▎ text`, the bar in the accent colour, the text in the terminal's own colour |
| Long | the first 8 rows, then `▎ … N more lines` |
| Expanded | every row; Left folds it again |
| Selected | the selection background across the whole block; the bar keeps its colour |
| Pending | `○ queued` under it until a turn or the queue holds it |
| Failed | the refusal under the transcript after `✗` ("Refusal of a prompt shown") |
| Narrow | wraps at the width; the bar is on every row |
| Keys | Enter, a click on the more-lines row, Left, `y` copies it |

### Queued messages

Requirement: "List of the queued messages".

| State | Appearance |
| --- | --- |
| Default | one dim `○ queued  text` row each, above the input box, then `ctrl-q to change the queue` |
| More than 5 | the first 5 rows, then the count of the rest |
| Focused | `❯` and the selection background on the picked row, then the keys of the list |
| Empty | no rows |

### Assistant message

Requirement: "Agent message with no head row".

| State | Appearance |
| --- | --- |
| Default | Markdown, two columns in, no head row |
| Streaming | grows in place; the view follows only while it is at the end |
| Selected | the selection background across the block |
| Long | wraps at 100 columns at most ("Width of message prose") |
| Keys | `y` copies the text |

### System instructions

Requirements: "Row of the seat brief", "Open of the seat brief".

| State | Appearance |
| --- | --- |
| Collapsed | `▸ System instructions · N lines`, dim |
| Expanded | `▾ System instructions · N lines`, then the brief as Markdown |
| Keys | Enter or a click opens it, Left closes it, `y` copies it |

### Developer instructions

Requirement: "Mark of a daemon prompt".

| State | Appearance |
| --- | --- |
| Default | `▎ Developer`, then the text, the bar in blue |
| Long | as a user message: 8 rows and `… N more lines` |

### Project instructions

Not in this console. The daemon sends a seat brief and a prompt; the
instruction files that an agent loads are not in the trajectory (`trajectory`). The
brief row is the place they would take.

### Reasoning summary

Requirements: "Content of a run handle", "Tool step row".

| State | Appearance |
| --- | --- |
| Active | a run handle `▸ Thinking` with the spinner in the status row |
| Done | `▸ Thinking   4s` |
| Expanded | the thought as a dim step row, its text under it |

### Tool call

Requirement: "Tool step row".

| State | Appearance |
| --- | --- |
| Pending | `○ $ cargo test`, dim mark |
| Awaiting approval | the call row and its permission picker, in the fold; showing the request opens it |
| Running | `◐ $ cargo test   3s` in cyan, in the fold of its run |
| Completed | `✓ $ cargo test   5s`, green mark |
| Failed | `✗ $ cargo test   5s`, red mark, in the fold; the handle and the status row count it |
| Cancelled or interrupted | `⊘ $ cargo test`, dim |
| Denied | a red `✗` in the tail ("Mark of a rejection") |
| Expanded | the detail under the row ("Detail of an open call step") |
| Selected | the selection background across the row and its open detail |
| Narrow | the subject is cut with `…`; the tail keeps its column |
| Keys | Enter opens, a second Enter shows the detail whole, `r` raw, `y` copies |

### Tool group

Requirements: "Group of read and search steps", "State of a group".

| State | Appearance |
| --- | --- |
| Collapsed | `✓ ≡ src/a.rs, src/b.rs`, one row for consecutive reads and searches |
| Running | `◐` while one of its steps runs |
| Failed | `✗` where one of its steps failed |
| Expanded | a row for each step |

### Run

Requirement: "Content of a run handle".

| State | Appearance |
| --- | --- |
| Collapsed | `▸ Explored 3 files · 1 search          4s` |
| With failures | `▸ Edited 1 file · ran 1 command · 1 failed   +24 -6 7s`, and the failed call under it |
| Steps not held | `▸ 4 tools · 1 failed` |
| Active | `· 1 running` in cyan, the running call under it |
| Expanded | `▾ …`, every step |
| Narrow | the text is cut with `…` before the tail drops |

### File read, search result

Requirements: "Read detail", "Search and fetch details".

| State | Appearance |
| --- | --- |
| Row | `✓ ≡ src/verifier.rs`, `✓ ⌕ validate_stack` |
| Expanded | the path and the line, then the file text coloured by its grammar, first 24 lines; the pattern and the matches, plain |

### File modification and diff

Requirements: "Edit detail", "Diff counts of an edit row".

| State | Appearance |
| --- | --- |
| Row | `✓ ✎ Edit src/verifier.rs    +2 -1 2s` |
| Expanded | the file name, the hunk header, removed lines red with `-`, added lines green with `+`; first 24 lines, then `… N more lines` |
| Whole | a second Enter |

### Shell command and terminal output

Requirements: "Command detail rows", "Cut command output".

| State | Appearance |
| --- | --- |
| Running | `◐ $ cargo test   3s` |
| Expanded | `$ command` where the row cut it, `in <directory>`, the last 12 lines of output, `exit N` |
| Long output | `… N more lines` above the last 12 lines; a second Enter shows all |

### Test result and diagnostic

Not parsed. A test run is a command; its detail shows the last 12 lines,
where a runner prints its summary and its failures. A parser must not guess
counts from output that does not say them (section 7).

### Error and warning

Requirement: "Notice rows of a turn".

| State | Appearance |
| --- | --- |
| Error | `✗` and the text, red, in its turn whatever the fold |
| Warning note | `!` in yellow, in its turn whatever the fold |
| Turn that failed | `─ 10:42 · 6s · ✗ failed` on its divider |
| Turn that was cancelled | `─ 10:42 · 6s · ⊘ cancelled` |
| Refused prompt | `✗` and the reason under the transcript |
| Connection lost | `reconnecting` in place of the left side of the status row |

### Interactive question

Requirements: "One question for each form step", "Head of an open question",
"Live question in its transcript picker".

| State | Appearance |
| --- | --- |
| Open, not live | `◇ Question` in yellow, the text, plain numbered choices and dim descriptions |
| Live, in its transcript message | `◇ Question`, text, then `─ ◇ question ─` or the title, position and answer marks; `❯` marks the pick |
| Off screen | `◇ question waiting` above the input; the first answer key or a click scrolls back |
| Selection | The oldest pending permission starts live, else the oldest open question; the cursor or a click selects another |
| Permission pending | The permission keeps its keys until the cursor or a click selects an open question |
| Reading | `reading the question…` under the rule |
| Text field | `Type your answer in the box.` |
| Invalid | `<title> needs an answer.` |
| Answered | `▸ ✓ Answered · <answer>` |
| Declined or cancelled | `▸ ⊘ Declined`, `▸ ⊘ Cancelled` |
| Expanded | the whole question, its choices and the answer |
| Narrow | the transcript scrolls through the whole picker |
| Keys | Up, Down, 1 to 9, Space, Tab, Enter, Esc declines; a click on a choice acts as its number or Space |

### Permission request

Requirements: "Permission picker under its call", "Block of a permission".

| State | Appearance |
| --- | --- |
| Pending | Under its call row: `─ ◇ permission ─`, the question, exact call in bold, AI reason and options |
| Folded running turn | Pending calls keep their own blocks in turn order; the step cap never hides them |
| Auto-approved | An ordinary tool step that folds with the run |
| Selection | The oldest pending permission is live by default; cursor or click selects a call; input focus keeps it live |
| Off screen | `◇ permission waiting` above the input; the first answer key, a click on it or on an option scrolls to the call |
| Other pending permissions | Plain options under their call, without a picked mark |
| Focused | `❯` on the option that allows once |
| Lasting option | `· remembered` in yellow; keep the whole tag on its own row when it cannot follow the label |
| From a subagent | `· asked by subagent <name>` after the question |
| Click | A click on an option answers with it; with two pending, it only picks |
| Resolved | a mark in the tail of the row of its call: none for `auto` or a learned rule, a dim `✓` for the AI or you, a red `✗` for a rejection |
| Keys | Up, Down, 1 to 9, Enter |

The permission picker uses the question picker's shared live-item focus and waiting row.
The first offscreen answer key only reveals the call. The next key changes or sends the answer.
The strip and plan line stay above the input. They contain no permission text or options.
A lasting tag follows the question picker's recommendation-tag rule ("Place of the recommended tag").
Only a tag wider than its own row wraps. An answered permission remains a mark on its call.

### Plan

Requirement: "Plan line above the input".

| State | Appearance |
| --- | --- |
| Collapsed | `▸ plan 2/4 · Add regression tests` above the input |
| Expanded | the checklist, `☑` done, `◐` in progress, `☐` to do |
| Keys | Ctrl-T, a click on the line, the wheel over it |

Plan approval: ACP has no step that asks a person to approve a plan, so the
console has none. A plan that waits for a person comes as a question.

### Subagent and agent selector

Requirements: "Strip of subagent links", "Summary row of a subagent".

| State | Appearance |
| --- | --- |
| In main | `◐ ↳ Test engineer   8 steps · 18s`, Enter opens its tab |
| In the strip | `main [✓ Explore] ✗ Review`; the open tab in brackets and reversed |
| Failed | `✗` |
| Waiting for you | its permission under the call, `asked by subagent <name>` |
| Keys | Ctrl-N, Ctrl-P, Esc back to main |

### Background task, attention indicator and notification

The console has no background task of its own. A subagent that runs is the
background work: the status row counts it (`2 agents running`). A pending
decision is the attention indicator: `◇ waiting for you` in the status row,
and the inline permission picker. The terminal title names the session. The
console sends no desktop notification; the daemon's needs-attention list
does that (`needs-attention`).

### Context usage and compaction

Requirements: "Notice rows of a turn", "Context meter".

| State | Appearance |
| --- | --- |
| Compact | `context 42%` in row 1 where row 2 does not show; yellow from 80%, red from 95% |
| Detailed | row 2: a bar of 8 cells, `42% 84k/200k`, then `↑1.2M 89.1% ↓45k`; without the bar, `ctx 42%` |
| Unknown | not shown; never `0%` |
| Compaction | a notice row where it came in its turn: under its closed run, between the steps of an open one; Enter opens its summary |

### Status line

Requirements: "Two status rows", "Drop order of row 1".

| State | Appearance |
| --- | --- |
| Working | `◐ running cargo test · 28s · 1 agent running · Opus 5.5 · context 42% · $1.42   ? keys` |
| Thinking | `◐ thinking · 4s …` |
| Waiting | `◇ waiting for you` in yellow |
| Idle | `◉ idle · Opus 5.5 · context 42%` |
| Failed, ended | `✗ failed`, `■ ended` |
| Link down | `reconnecting` |
| Leaving | `ctrl-c again to leave` |
| Narrow | cuts the tool title, then drops the cost, the model, the context, `? keys`, the agents, the clock |

### Composer

Requirements: "Two zones of the screen", "Enter in the input zone", "Content of
the input zone".

| State | Appearance |
| --- | --- |
| Focused | the top rule and `❯` in the accent colour, the text cursor |
| Not focused | the rules and `❯` dim, no text cursor |
| Empty | `Tell the agent what to do`, or `Enter answers the question` |
| Multiline | grows to four rows, then scrolls with the cursor |
| Running turn | `ctrl-s steer` or `ctrl-s interrupt and send` at the right end of the bottom rule ("Send now hint") |
| Keys | Enter, Ctrl-S, Ctrl-Q for the queue, Shift-Enter or Alt-Enter or Ctrl-J, Up and Down for history, `/` |

### Autocomplete

Requirement: "Slash commands of the input".

| State | Appearance |
| --- | --- |
| Open | the session's commands over the box, `/name` and a dim description |
| Selected | `❯` on the pick |
| No match | a dim line that says so |
| Keys | Up, Down, Tab completes, Enter sends, Esc closes |

### Attachments

Requirement: "Path list of an at word".

The `@` list takes the place and the marks of the slash command list. Each
attachment of the draft is one dim row above the input box, `image` or `file`
and its name, with a row that names Ctrl-R. A word names the kind, so no new
glyph takes a meaning. The pick takes the accent colour, as in the queue.

### Command palette and session selector

Not built (section 7). The `?` overlay lists every key; `ariadne session ls`
lists the sessions.

## 5. Mockups

Each mockup is a screen that the console drew. Mockups marked **live** come
from the evaluation run of section 6: the daemon, its terminal route and the
stub agent of the integration tests, read by a terminal emulator. The others
come from the test backend. Blank rows and long daemon paths are cut. The
live clock times are as the run drew them. The fixtures of the test backend
start two days ago, so their running times (`54h 55m`) are shown as a few
seconds here.

### 1. Empty conversation

```
 No turn yet. What you type below is the first prompt.
 Enter sends · / lists the commands · ? lists the keys

────────────────────────────────────────────────────────────────────────
❯ Tell the agent what to do
────────────────────────────────────────────────────────────────────────
 ◉ idle                                                          ? keys
```

### 2. Ordinary coding session (live, 100 by 30)

```
 ─ 17:53 · 0s
 ▸ System instructions · 11 lines
 ▎ Developer
 ▎ # task: Develop (develop)
 ▎ …
 ▎ now.
   ▸ 3 tools                                                                                     0s
   The verifier checks locals but not the operand stack.
   • `verify_frame` skips the stack
   • `merge` drops `Top`
   ▸ Edited 1 file · ran 1 command · 1 failed                                              +1 -0 0s
     ✗ $ cargo test                                                                              0s
   One test fails; I will fix the merge.
▸ plan 1/3 · Add regression tests
────────────────────────────────────────────────────────────────────────────────────────────────────
❯ Tell the agent what to do
────────────────────────────────────────────────────────────────────────────────────────────────────
 ◉ idle · test-model · context 42%                                                           ? keys
```

The first run of reads and the search says `3 tools`: the console holds no
steps of an ended turn, and that run has no failure, so it is not read
until it is opened (section 7).

### 3. Long conversation with extensive exploration (100 by 30)

```
 ▎ Implement StackMapTable verification and add regression tests for invalid frame merges.

   ▸ Explored 3 files · 1 search                                                                 4s

   The current implementation checks local variables but does not validate the operand stack
   against the target frame.

   ▸ Edited 1 file · ran 1 command · 1 subagent · 1 failed · 1 running                +24 -6 18s
     ✗ $ cargo test                                                                              5s
     ◐ ↳ Test engineer                                                                 8 steps · 12s
```

### 4. System and developer instruction inspection

```
▾ System instructions · 5 lines
  You are the engineer seat.

  • Work only in the worktree.
  • Read `AGENTS.md` first.
  • Commit once.

▎ Fix the lint
```

### 5. Streaming assistant response (live)

```
 ─ 17:53
 ▎ Stream an answer
   Streaming starts.
   Streamed paragraph 1.
   Streamed paragraph 2.
────────────────────────────────────────────────────────────────────────────────────────────────────
❯ Tell the agent what to do
────────────────────────────────────────────────────────────────────────────────────────────────────
 ◐ thinking · 3s · test-model · context 42%                                                  ? keys
```

### 6. File modification

```
    ✓ ✎ Edit src/verifier.rs                      +2 -1 2s

      src/verifier.rs
      @@ -118,6 +118,8 @@ impl Verifier {
           fn verify_frame(&self, frame: &Frame) -> Resul…
               check_locals(frame)?;
      -        Ok(())
      +        validate_stack_map(frame)?;
      +        validate_operand_stack(frame)?;
      +        Ok(())
           }
```

### 7. Large diff inspection

As mockup 6: a diff keeps its first 24 lines and a row `… N more lines`.
A second Enter, or a click on that row, shows it whole in place. The diff
is unified; side by side is a known gap (section 7).

### 8. Running shell command

```
  ▸ Ran 1 command · 1 running                                       3s
    ◐ $ cargo test --workspace                                      3s
```

### 9. Failed shell command and 10. Test failures

```
    ✗ $ cargo test                                      2s

      in /repo/verifier
      … 24 more lines
      test verifier::tests::case_29 ... ok
      test verifier::tests::case_30 ... ok
      test verifier::tests::invalid_stack_merge ... FAILED

      failures:
          verifier::tests::invalid_stack_merge

      test result: FAILED. 46 passed; 1 failed
      exit 101
```

The tail keeps the summary and the failures that a test runner prints last.

### 11. Interactive single-choice question (live)

```
 ▎ Plan the migrations
 ◇ Question
   How should database migrations run?
   ─ ◇ question ─────────────────────────────────────────────────────────────────────────────────────
       1. Automatically on startup
     ❯ 2. An explicit migration command recommended
       3. An external migration service
   ──────────────────────────────────────────────────────────────────────────────────────────────────
────────────────────────────────────────────────────────────────────────────────────────────────────
❯ Enter answers the question
────────────────────────────────────────────────────────────────────────────────────────────────────
 ◇ waiting for you · 1s · test-model · context 42%                                           ? keys
```

After Enter (live):

```
 ▎ Plan the migrations
 ▸ ✓ Answered · how: command
```

### 12. Multi-question interaction

```
─ ◇ Which base branch? · 1 of 3 ○ ○ ○ ──────────────────────────────────
  ❯ 1. Main
    2. Next — the release line
────────────────────────────────────────────────────────────────────────
❯ Enter answers the question
```

### 13. Permission request (live)

```
 ▎ Install the helper
   ▸ Thinking                                                                                    0s
     ◇ permission Bash
─ ◇ permission ─────────────────────────────────────────────────────────────────────────────────────
  Bash
    $ npm install --save-dev @example/package
    1. Always allow npm install · remembered
  ❯ 2. Allow
    3. Reject
────────────────────────────────────────────────────────────────────────────────────────────────────
❯ Tell the agent what to do
────────────────────────────────────────────────────────────────────────────────────────────────────
 ◇ waiting for you · 0s · test-model · context 42%                                           ? keys
```

Enter sent `once` to the agent. The live run drew `▸ Thinking` on the
handle of this run, which holds only the permission; the fix of section 6
draws `▸ 1 step` there.

### 14. Plan approval

Not applicable: ACP has no plan approval step (section 4, Plan). The plan
shows as mockup 18 shows it.

### 15. Multiple running subagents

```
 ▎ prompt t1

 ◐ Explore  ◐ Test engineer  ✓ Reviewer
────────────────────────────────────────────────────────────────────────
❯ Tell the agent what to do
────────────────────────────────────────────────────────────────────────
 ◐ thinking · 2 agents running                                   ? keys
```

### 16. Nested subagent navigation

```
  Explore task
    ✓ $ Grep · Grep subject                                         2s

 main [✓ Explore] ✗ Review
```

The open tab is in brackets and reversed. Esc goes back to `main`.

### 17. Pending background decisions

```
  Allow Bash? · asked by subagent Test engineer
    $ cargo test
  ❯ 1. Allow
    2. Reject
────────────────────────────────────────────────────────────────────────
❯ Tell the agent what to do
────────────────────────────────────────────────────────────────────────
 ◇ waiting for you                                               ? keys
```

### 18. Context inspection (live, 160 by 45)

```
   One test fails; I will fix the merge.                                            ┊ SESSION
                                                                                    ┊ test-model
 ─ 17:53 · 0s                                                                       ┊
                                                                                    ┊ CONTEXT
 ▎ Install the helper                                                               ┊ ████████░░░░░░░░░░░░
                                                                                    ┊ 42% · 84k of 200k
   ▸ Thinking                                                                    0s ┊
                                                                                    ┊ PLAN · 1/3
   Installed the helper.                                                            ┊ ☑ Inspect frame merging
                                                                                    ┊ ◐ Add regression tests
                                                                                    ┊ ☐ Review the change
```

The live run had no subagent and reported no tokens, so the sidebar showed
no `AGENTS` section and no token row.

### 19. Context compaction

```
▎ Keep going

  Continuing.

    ✓ compaction context compacted
```

Enter on the row opens the summary of the compaction.

### 20. Command palette

Not built (section 7). The `?` overlay lists every key.

### 21. Autocomplete

```
❯ /context   Inspect context usage
  /continue  Continue the current session
  /compact   Compact the conversation
────────────────────────────────────────────────────────────────────────
❯ /co
```

### 22. Queued user messages

```
  ▸ ⠋ 3s
    ◐ $ cargo build                                             3s

  ○ queued  Add benchmarks for large repositories.
  ○ queued  Then update the manual.
  ctrl-q to change the queue
────────────────────────────────────────────────────────────────────────
❯ Tell the agent what to do
```

### 23. Narrow terminal (live, 60 by 24)

```
   ▸ 3 tools                                             0s
   The verifier checks locals but not the operand stack.
   • `verify_frame` skips the stack
   • `merge` drops `Top`
   ▸ 2 tools · 1 failed                                  0s
   One test fails; I will fix the merge.
▸ plan 1/3 · Add regression tests
────────────────────────────────────────────────────────────
❯ Tell the agent what to do
────────────────────────────────────────────────────────────
 ◉ idle · test-model · context 42%                   ? keys
```

### 24. Wide terminal

Mockup 18 is the wide terminal of the live run. A terminal of 140 by 24
keeps the sidebar; Ctrl-B hides it, and the model and the context go back to
the status row (live):

```
 ▎ Plan the migrations
 ▸ ✓ Answered · how: command
▸ plan 1/3 · Add regression tests
────────────────────────────────────────────────────────────────────────────────────────
❯ Tell the agent what to do
────────────────────────────────────────────────────────────────────────────────────────
 ◉ idle · test-model · context 42%                                               ? keys
```

### 25. Disconnected session

```
❯ Work
  ▸ ✓ 2s · 2 steps
  Done.
────────────────────────────────────────────────────────────────────────
❯ Tell the agent what to do
────────────────────────────────────────────────────────────────────────
 reconnecting                                                    ? keys
```

### 26. Completed session

```
  All 345 tests pass.
────────────────────────────────────────────────────────────────────────
❯ Tell the agent what to do
────────────────────────────────────────────────────────────────────────
 ■ ended · Opus 5.5 · context 45% · $0.42                        ? keys
```

A session that ends while the console is open closes the console, which
prints the turns it showed and how to revive the session
("Leave of an ended session").

## 6. Evaluation

### Method

Two kinds of run:

1. **Live run.** A temporary integration test started the daemon, cast a
   task on the stub ACP agent of `tests/it/common/acp.rs`, put the
   repository in the `ask` permission mode, and opened the terminal
   WebSocket of "Terminal WebSocket route". A `vt100` terminal emulator read the bytes, as a
   person's terminal would. The script of the stub sent a plan, reads, a
   search, an edit with a diff, a failed `cargo test`, a context report,
   then on later prompts a permission request, eight streamed paragraphs,
   and a question form. The run sent keys, wheel steps and resizes as a
   person would. The test was not committed: it prints screens and asserts
   nothing.
2. **Test backend.** The states the stub cannot send (subagents, a running
   command, a compaction, slash commands, a queued prompt, a lost link, an
   ended session) were drawn from fixtures.

No agent CLI ran, and no person used the console: comfort over a working
day, and the speed of a real model's stream, are not measured.

### Results of the live run

| Workflow | Steps | Result |
| --- | --- | --- |
| Streaming | type a prompt; two wheel steps up while the turn streams; eight paragraphs arrive | the top six rows did not move; the last row said `↓ new lines below · end or a click returns`; End returned to the newest line |
| Resizing | 100×30 → 80×24 → 120×35 → 160×45 → 200×55 → 60×24 → 100×30 | each size drew whole; the sidebar came at 160 and 200 and went at 120 and below; no row was lost |
| Decision: permission | type a prompt; Enter on the bar | the pick started on `Allow`; the agent got `optionId: once`; the bar left and the status row went back to `◉ idle` |
| Decision: question | type a prompt; Down; Enter | the bar showed `◇ question`; the agent got `how: command`; the transcript kept `▸ ✓ Answered · how: command` |
| Copying | Tab; Up twice; `y` | the console wrote OSC 52 with the text of the item at the cursor, as `ariadne session logs` prints it |
| Navigation | Tab; Up; Up; Enter; Down; Enter | the cursor moved between items; Enter opened the run of the edit to its steps in place |
| Interrupting | Esc in the input zone while a turn streamed | the turn was cancelled; see the findings |
| Leaving | one Ctrl-C | the status row said `ctrl-c again to leave` |

### Defects that the live run found, and their fixes

| Found | Fix |
| --- | --- |
| A finished turn said `2 tools · 1 failed` and did not show which call failed: the console holds no steps of an ended turn | a run with a failure is read once it comes into view, so its failed call shows under its closed handle ("Rows that show whatever the fold") |
| Esc cancelled a turn, and nothing on its divider said so | a turn that failed, was cancelled or was interrupted says so on its divider ("Bad end on a turn divider") |
| A run that held only a permission was labelled `Thinking` | a run with no call and no thought counts its steps: `1 step` ("Label of a run with no tool call") |
| The question bar put `recommended` on a row of its own after a short label | the tag follows the label where it fits, as in the transcript ("Place of the recommended tag") |

The reviews found five more, which are fixed too: a lasting tag that went
past the width of a long option, a long prompt that Left did not fold after
a click showed it, a short sidebar that cut off the subagents and hid the
current plan entry and the plan line, a sidebar with room for one subagent
row that showed one name and no count, and a plan with room for one entry
that showed the done entry before the current one. A test now draws the
sidebar at every height from 8 to 40 rows.

### Before and after

| Task | Before | After |
| --- | --- | --- |
| See which command failed | open the run (Tab, arrows, Enter) | read the row under the handle |
| Know what a closed run did | open it | read its handle, where the console holds its steps |
| Find the first prompt of a seat | scroll past the whole brief | one row, the brief folded |
| Tell a typed prompt from a daemon prompt | read the label | the bar colour and the `Developer` label |
| Answer a permission without a lasting grant | Down, then Enter | Enter |
| See which zone takes the key | nothing showed it | the accent on the input box |
| See context, plan and agents on a wide terminal | open the plan; read the status row | read the sidebar |
| Read old decisions | every choice, whole | one row each, open on request |
| Read prose on a wide terminal | lines of up to 158 columns | lines of up to 100 columns |
| Know a turn was cancelled | nothing showed it | `⊘ cancelled` on its divider |

Counted in rows, the turn of the audit takes 30 transcript rows before the
redesign and 24 after, at 120 columns, and the failed call is in view after
it.

## 7. Known gaps

The task asked for more than one change can hold. These were weighed and not
built here; each needs its own task.

- **A command palette.** Ctrl-P is the tab before ("Links of the strip"). A palette needs
  a free chord and a list of console actions.
- **A session list, an attention view across sessions, and nested agent
  breadcrumbs.** The console is attached to one session. A cross-session
  view belongs to `ariadne session ls` or the desktop app.
- **Global density modes** (compact, standard, detailed). Each block has its
  own fold now.
- **Esc as cancel.** Esc in the input zone cancels the running turn
  ("Escape on a running turn"), as in Claude Code. The divider now says so, but there is no undo.
- **Run summaries of older turns.** The console holds no steps of an ended
  turn, so an older run without a failure or a message says `4 tools` until
  it is opened.
- **Test result parsing** (`48 passed · 2 failed`). The command detail shows
  the last 12 lines; a parser must not guess counts from ambiguous output.
- **Side-by-side diffs.** The diff is unified, in the open detail.
- **Head and tail of finished output.** The output keeps its last 12 lines.
- **Done-but-unseen subagents**, as Herdr marks them.
- **Large pastes as placeholders** in the input box.
- **A light and a dark tint for user prompts**, blended from the real
  background. The daemon route cannot read the background.
- **Search and prompt jumps** in the transcript.
- **Turns of older daemons** without segments keep the layout of before the
  redesign.
