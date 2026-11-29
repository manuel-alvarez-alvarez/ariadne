# The design of the console

This page records the design of the full-screen console of `ariadne attach`
and of the daemon terminal route. It holds the audit of the console before
the redesign, the design direction, the catalogue of components, mockups
drawn from the real console, the evaluation, and the known gaps.

The rules that the code obeys, each with its test, are in
[spec 008, rules 38 to 66](../../specs/008-sessions-terminals-and-logs.md).
The research behind the decisions is in [RESEARCH.md](RESEARCH.md). In this
page, **V** marks a fact that a source or a test shows, and **J** marks a
design judgment.

## 1. Research, in short

The full report compares OpenCode, Crush, Claude Code, Codex, Toad, Pi,
Gemini CLI, Aider, Herdr, Zed, lazygit, k9s, Helix and Zellij, with a link
for each finding. These findings changed the design:

1. Codex merged its executed commands into one "Ran N commands" row with no
   way back, and users objected until 0.153 restored them (**V**, RESEARCH
   [c14]). So a fold says which verbs ran, and a failure always leaves the
   fold.
2. OpenCode's quiet level summarises a run as "3 commands, 1 edit, 4 reads"
   (**V**, [o2]). The run handle of this console does the same from the
   kinds of its calls.
3. Pop-up permission dialogs hide the context, and users approve blind
   (**V**, [r10], [c17]). This console already docks the request above the
   input, where the transcript stays visible and scrolls. That stays.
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
  row, and a terminal title that carries the session name (rule 57).
- A transcript that moves only when the reader moves it, a sign for new
  lines below a held view, and a view that keeps its top item on a resize
  (rules 46 and 47).
- Requests that dock above the input, with the selected choice kept in sight
  on a short screen (rule 48).
- Folded runs with live steps under the handle, and read and search groups
  (rules 42 and 59).
- One meaning for each glyph, held by a test (`theme.rs`).
- The untrusted highlight (rule 62), copy as `ariadne session logs` prints
  (rule 45), and the `?` overlay of every key (rule 61).

### Problems found

| Problem | Where | Effect |
| --- | --- | --- |
| A head row `◆ System`, `❯ User`, `● Assistant` on every message | rule 41 | Three rows of labels for each exchange; the eye reads labels, not content |
| The seat brief shows whole above every prompt | rule 41 | A long brief takes the first screen of a session |
| A failed call is only a count, `1 failed`, inside a closed run | rule 42 | The reader opens the run to learn which command failed |
| The handle says `Tools · 4 done · 4s` | rule 42 | No word of what the run did; the time is in the text, so handles do not align |
| Assistant text is green, like a done step | `theme.rs` | Colour said "agent" in one place and "success" in another |
| Yellow for a running tool, a code span and a warning | `theme.rs` | Colour did not say whether something needed a person |
| Cyan headings, cyan user text | `theme.rs` | Colour on long prose, and an answer looked like a mix of widgets |
| The permission picker put `❯` before the question, the picked mark | rule 48 | One glyph had two roles in one bar |
| The default pick was option 1, often `Always allow` | rule 48 | Enter by reflex gave a lasting allow |
| The bar's closing rule sat on the input's top rule | rule 48 | Two rules in two rows |
| The input box looked the same with and without the keys | rule 43 | The reader could not tell which zone took the next key |
| An answered question stayed whole, with every choice | rule 41 | Old decisions took as much room as open ones |
| A wide terminal drew 160-column lines of prose | rule 41 | Lines too long to read |
| A wide terminal had no place for the plan, the context and the agents | rules 53, 54, 57 | Facts competed for one status row |
| `no turn yet: what you type below is the first prompt` | rule 41 | No word of how to send, or where the keys are |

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
| `─` `┊` | a boundary: a turn, a bar, the input, the sidebar |

The test `one_glyph_has_one_meaning_over_the_whole_transcript` holds this
table.

### Hierarchy

| Content | How it shows |
| --- | --- |
| A pending permission or question | the bar above the input, `◇` in yellow, and `◇ waiting for you` in the status row |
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
| 60 to 139 columns | transcript, then the strip of subagents, the plan line, the bar, the input and the status row |
| 140 columns and more | the same, with a sidebar of 34 columns beside the transcript; the plan line and the model, context and cost of the status row move into it |

Ctrl-B hides the sidebar. The layout keeps every rule of the console at 60
by 24.

### Density

Each block has its own fold, so a reader opens one call, one run or one
brief without a change of the whole screen. A global density mode was not
built (section 7).

## 4. Component catalogue

Each entry gives the forms that the console draws. The rule numbers are of
spec 008.

**User message** (rule 41). Default: `▎ text`, the bar in the accent
colour. Long: the first 8 rows, then `▎ … N more lines`; Enter, a click on
that row, or a click on the head shows it whole, Left folds it. Selected:
the selection background across the block, the bar keeps its colour.
Queued: `○ queued` under it.

**Developer message** (rule 41). `▎ Developer`, then the text, the bar in
blue. Long: as a user message.

**System instructions** (rule 41). Closed: `▸ System instructions · 24
lines`, dim. Open: `▾ …`, then the brief as Markdown.

**Assistant message** (rule 41). The text as Markdown, two columns in, no
head row. Streaming: the text grows in place; the view follows only at the
end.

**Tool call** (rule 59). `✓ $ cargo test        5s`: the state mark, the
icon of the kind, the subject, the tail. Running: `◐` in cyan. Failed: `✗`
in red. Pending: `○` dim. Cancelled: `⊘` dim. Open: the detail under it
(rule 51). Permission answered: a mark in the tail (rule 56).

**Tool group** (rule 59). `✓ ≡ src/a.rs, src/b.rs`; Enter shows each step.

**Run** (rule 42). Closed: `▸ Explored 3 files · 1 search             4s`.
With failures: `▸ Edited 1 file · ran 1 command · 1 failed   +24 -6 7s`,
and each failed and running call under it. Steps not held:
`▸ 4 tools · 1 failed`. No tool: `▸ Thinking`. Narrow: the text is cut
with `…` before the tail drops.

**File read, search, file change, diff, shell command, terminal output**
(rule 51). In the open detail of a call: the path and a coloured file; the
pattern and the matches; a coloured diff per file; `$ command` where the row
cut it, the directory, the last 12 lines of output, and the exit code.

**Error and warning** (rule 55). `✗` in red and the text; a warning note has
`!` in yellow. Both show in a closed turn.

**Interactive question** (rules 38 and 41). In the transcript: `◇ Question`
in yellow, the text, the numbered choices with dim descriptions and the
accent `recommended` tag. In the bar: `─ ◇ Which base branch? · 1 of 3 ○ ○
○ ─`, the choices, `❯` on the pick. Finished: `▸ ✓ Answered · next`, or
`▸ ⊘ Declined`; open, the whole question and the answer.

**Permission request** (rule 48). `─ ◇ permission ─`, the question, the
exact call in bold, the reason of the AI, the options. A lasting option ends
`· remembered` in yellow. The pick starts on the first `allow_once`.

**Plan** (rule 54). `▸ plan 2/4 · Add regression tests`; Ctrl-T opens the
checklist. In the sidebar: `PLAN · 2/4` and every entry.

**Subagent** (rule 53). In main: `◐ ↳ Test engineer   8 steps · 18s`;
Enter opens its tab. Strip: `main` and the open tab in brackets, reversed.
Sidebar: `◐ Test engineer   8 steps`, a click opens its tab.

**Context usage** (rules 57 and 64). Row: `context 42%`, yellow from 80%,
red from 95%. Sidebar: a bar of 20 cells, `42% · 84k of 200k`, and the
tokens of the session as the agent reported them.

**Compaction** (rule 55). A notice row of its turn, shown whatever the fold.

**Status line** (rule 57). `◐ running cargo test · 28s · 1 agent running ·
Opus 5.5 · context 42% · $1.42   ? keys`. Waiting: `◇ waiting for you` in
yellow. Link down: `reconnecting`. Narrow: the tool title is cut, then the
cost, the model, the context, `? keys`, the agents, the clock, the word and
the mark drop in that order.

**Composer** (rules 43, 44 and 49). With the keys: the top rule and `❯` in
the accent colour. Without: dim. Empty: `Tell the agent what to do`, or
`Enter answers the question`.

**Autocomplete** (rule 49). The slash commands of the session over the box,
Tab completes the pick.

**Keys overlay** (rule 61). `?`: every key in a group for each zone.

**Empty transcript**. `No turn yet. What you type below is the first
prompt.` and `Enter sends · / lists the commands · ? lists the keys`, dim.

## 5. Mockups

Each mockup below comes from a screen that the console draws on the test
backend. The clock times are set to realistic values in place of those of the
fixture, and the subagent and the token counts of the session are added to the
wide mockup, which is also cut to fit this page.

### Ordinary session, 100 by 30

```
 ─ 10:00

 ▸ System instructions · 3 lines

 ▎ Implement StackMapTable verification and add regression tests for invalid frame merges.

   ▸ Explored 3 files · 1 search                                                                 4s

   The current implementation checks local variables but does not validate the operand stack
   against the target frame.

   • `verify_frame` skips the stack
   • `merge` drops the `Top` type

   rust
     fn verify_frame(frame: &Frame) -> Result<()> {
         validate_stack_map(frame)?;
     }

   ▸ Edited 1 file · ran 1 command · 1 subagent · 1 failed · 1 running                +24 -6 18s
     ✗ $ cargo test                                                                              5s
     ◐ ↳ Test engineer                                                                 8 steps · 12s

   I'll investigate the failed test and correct the frame merge.

   ▸ Ran 1 command · 1 running                                                                  3s
     ◐ $ cargo test -p verifier invalid_stack_merge                                             3s
▸ plan 2/4 · Add regression tests
────────────────────────────────────────────────────────────────────────────────────────────────────
❯ Tell the agent what to do
────────────────────────────────────────────────────────────────────────────────────────────────────
 ◐ running cargo test -p verifier invalid_stack_merge · 28s · 1 agent running · context 42% · $1.42
```

### Narrow terminal, 80 by 24

```
   ▸ Edited 1 file · ran 1 command · 1 subagent · 1 failed · 1 … +24 -6 18s
     ✗ $ cargo test                                                          5s
     ◐ ↳ Test engineer                                             8 steps · 12s

   I'll investigate the failed test and correct the frame merge.

   ▸ Ran 1 command · 1 running                                               3s
     ◐ $ cargo test -p verifier invalid_stack_merge                          3s
▸ plan 2/4 · Add regression tests
────────────────────────────────────────────────────────────────────────────────
❯ Tell the agent what to do
────────────────────────────────────────────────────────────────────────────────
 ◐ running cargo test -p verifier inva… · 28s · context 42% · $1.42  ? keys
```

### Wide terminal, 160 by 45, with the sidebar

```
 ▸ System instructions · 3 lines                                                              ┊ SESSION
                                                                                              ┊ Opus 5.5 · Code
 ▎ Implement StackMapTable verification and add regression tests for invalid frame merges.    ┊ $1.42 reported
                                                                                              ┊
   ▸ Explored 3 files · 1 search                                                          4s  ┊ CONTEXT
                                                                                              ┊ ████████░░░░░░░░░░░░
   The current implementation checks local variables but does not validate the operand        ┊ 42% · 84k of 200k
   stack against the target frame.                                                            ┊ 412k in · 18k out · 380k cached
                                                                                              ┊
   ▸ Edited 1 file · ran 1 command · 1 subagent · 1 failed · 1 running          +24 -6 18s   ┊ PLAN · 2/4
     ✗ $ cargo test                                                                       5s  ┊ ☑ Inspect frame merging
     ◐ ↳ Test engineer                                                          8 steps · 12s ┊ ☑ Refactor token validation
                                                                                              ┊ ◐ Add regression tests
   I'll investigate the failed test and correct the frame merge.                              ┊ ☐ Review changes
                                                                                              ┊
   ▸ Ran 1 command · 1 running                                                            3s  ┊ AGENTS · 1 running
     ◐ $ cargo test -p verifier invalid_stack_merge                                       3s  ┊ ◐ Test engineer          8 steps
────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
❯ Tell the agent what to do
────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
 ◐ running cargo test -p verifier invalid_stack_merge · 28s · 1 agent running                                         ? keys
```

### Permission request

```
─ ◇ permission ─────────────────────────────────────────────────────────
  Allow Bash to run this command?
    $ npm install --save-dev @example/package
    1. Always allow npm install · remembered
  ❯ 2. Allow
    3. Reject
────────────────────────────────────────────────────────────────────────
❯ Tell the agent what to do
────────────────────────────────────────────────────────────────────────
 ◇ waiting for you                                               ? keys
```

### Multi-question form

```
─ ◇ Which base branch? · 1 of 3 ○ ○ ○ ──────────────────────────────────
  ❯ 1. Main
    2. Next — the release line
────────────────────────────────────────────────────────────────────────
❯ Enter answers the question
────────────────────────────────────────────────────────────────────────
 ◇ waiting for you                                               ? keys
```

### A question in the transcript, open and then answered

```
◇ Question
  Pick a base
  Which base branch?
  1. Main
     Stable base
  2. Next recommended
     The release line
     It has the fix.
```

```
▸ ✓ Answered · Which base branch?: next

  Thanks.
```

### A long prompt, closed

```
▎ Line 1
▎
▎ Line 2
▎
▎ Line 3
▎
▎ Line 4
▎
▎ … 31 more lines
```

### Queued prompt

```
▎ Add benchmarks for large repositories.
  ○ queued
```

### Empty conversation

```
 No turn yet. What you type below is the first prompt.
 Enter sends · / lists the commands · ? lists the keys
```

### Other states of the list in the task

These states are drawn by rules that the redesign kept, and their tests
show them: a running shell command and its output (rule 51), a large diff in
the open detail (rule 51), a reconnect (`reconnecting`, rule 60), a session
that ended (`■ ended`, rule 57), the command list over the box (rule 49), a
subagent tab and the strip (rule 53), a compaction notice (rule 55), and
the keys overlay (rule 61).

## 6. Evaluation

The console was drawn at 60 by 24, 80 by 24, 100 by 30, 120 by 35, 139 and
140 columns, and 160 by 45, on the test backend and through the ANSI
backend. These checks compare the two consoles on the same session.

| Task | Before | After |
| --- | --- | --- |
| See which command failed | open the run (Tab, arrows, Enter) | read the row under the handle |
| Know what a closed run did | open it | read its handle |
| Find the first prompt of a seat | scroll past the whole brief | one row, the brief folded |
| Tell a typed prompt from a daemon prompt | read the label | the bar colour and the `Developer` label |
| Answer a permission without a lasting grant | press Down, then Enter | press Enter |
| See which zone takes the key | none | the accent on the input box |
| See context, plan and agents on a wide terminal | open the plan, read the status row | read the sidebar |
| Read old decisions | every choice, whole | one row each, open on request |
| Read prose on a wide terminal | lines of up to 158 columns | lines of up to 100 columns |

Counted in rows, the turn of the audit takes 30 transcript rows before the
redesign and 24 after, at 120 columns, and the failed call is in view after
it.

## 7. Known gaps

The task asked for more than one change can hold. These were weighed and not
built here; each needs its own task.

- **A command palette.** Ctrl-P is the tab before (rule 53). A palette needs
  a free chord and a list of console actions.
- **A session list, an attention view across sessions, and nested agent
  breadcrumbs.** The console is attached to one session. A cross-session
  view belongs to `ariadne session ls` or the desktop app.
- **Global density modes** (compact, standard, detailed). Each block has its
  own fold now.
- **Steering versus queueing**, and editing a queued prompt. The daemon has
  one input route; a steer needs an agent capability first.
- **Test result parsing** (`48 passed · 2 failed`). The command detail shows
  the last 12 lines; a parser must not guess counts from ambiguous output.
- **Side-by-side diffs.** The diff is unified, in the open detail.
- **Head and tail of finished output.** The output keeps its last 12 lines.
- **Done-but-unseen subagents**, as Herdr marks them.
- **Large pastes as placeholders** in the input box.
- **A light and a dark tint for user prompts**, blended from the real
  background. The daemon route cannot read the background.
- **Search and prompt jumps** in the transcript.
