# Coding-agent terminal UIs: comparative UX research for the Ariadne console

Date: 2026-11-29. Scope: UX only. I do not rank models, providers, price or popularity.

Each finding has a tag. **V** (Verified) means I read it in source, docs or an issue, and the link is the evidence. **J** (Judgment) means it is my design opinion. Links are reference-style; the list is at the end.

## Method and source notes

- I read the TUI source of Codex, Crush, OpenCode and Herdr through the GitHub API. The files are in the source list.
- Repositories have moved. OpenCode is now `anomalyco/opencode` on the `dev` branch. Its shipping TUI is TypeScript/OpenTUI, and a Rust client does not ship yet ([o13]). Pi is now `earendil-works/pi`, and Herdr is now `herdrdev/herdr`.
- The Gemini CLI docs say Antigravity CLI replaced Gemini CLI for unpaid and Google One users on 2026-06-18 ([g2]). Its UX is still useful evidence.
- Premise correction: Aider does not follow the terminal's ANSI-16 palette. Its defaults are hex colours, such as user input `#00cc00` and assistant output `#0088ff`. Light terminals need a manual `--light-mode` flag ([d1]) **V**. Claude Code also ships hex presets by default. It adds `dark-ansi`/`light-ansi` and colour-blind ("daltonized") presets ([a3]) **V**.

---

## 1. Layout, header, sidebar, responsive widths, empty state

**Strongest: Crush (layout), Claude Code (width discipline).**

- Crush switches to a compact layout below 120 columns or 30 rows. Above that, it shows a 32-column sidebar ([r1]) **V**.
- OpenCode turns the sidebar into a dismissable overlay at 120 columns or less, and Esc closes it ([o1]) **V**.
- Claude Code has `maxProseWidth`, which wraps prose at a fixed number of columns in wide terminals ([a3]) **V**.
- Claude Code's empty prompt shows a grey example command taken from the project's git history ([a1]) **V**. Gemini CLI has `hideBanner`, `hideTips` and `hideContextSummary`, and you can turn off each one ([g1]) **V**.

**Why it works.** Explicit breakpoint constants make layout changes predictable. An overlay sidebar keeps the transcript at full width on laptops. **J**

**Weakness.** A 32-column sidebar takes a quarter of a 120-column terminal for data that rarely changes, such as files, LSP and MCP state. **J**

**Adopt.** Use no sidebar by default. Put the session identity in one header line. Set one named breakpoint (about 100 columns) where secondary fields drop. Cap prose width. **J**

**Improve.** Make the empty state do work. Show the goal or task text, the agent seat, and the first three key hints. Do not show a logo. **J**

## 2. Message hierarchy and reasoning

**Strongest: Codex.**

- A user prompt gets a `› ` gutter and a faint background tint. Codex computes the tint from the terminal's real background: 2% black on light terminals and 16% white on dark terminals ([c6], [c9]) **V**.
- Completed reasoning stays in the full transcript only, not in the compact scrollback ([c9]) **V**.
- Claude Code has theme tokens for `You`/`Claude` speaker labels and separate backgrounds for `!` shell entries and memory entries ([a3]) **V**.
- Gemini CLI turns inline thinking off by default (`inlineThinkingMode: off`) ([g1]) **V**. Pi toggles thinking blocks with Ctrl+T ([p1]) **V**.
- Crush caps collapsed thinking at 10 lines and shows a tail window ([r5]) **V**. Its users still ask for "quieter thinking" ([r11]) **V**.

**Why it works.** The hierarchy comes from one gutter glyph and one tint, not from boxes. The eye finds turn boundaries, and copied text stays clean. **J**

**Weakness.** Codex has no separate visual class for injected system or developer text. Ariadne needs one, because daemon prompts are a third speaker. **J**

**Adopt.** Use three speakers with three gutters: user `›`, daemon (for example `◆`, dim), and assistant (no gutter). Show reasoning as one dim line, such as "Thought for 12s", that expands in the transcript view. **J**

**Improve.** Give each daemon or system block a short source label, such as "daemon · review instructions", and fold it after three lines. Users need to see that it was injected, but they rarely read it. **J**

## 3. Tool calls

**Strongest: Codex for headers and grouping, Crush for output, OpenCode for configurable density.**

Codex details:

- A tool cell header is `• Ran <command>`, or `• Running` while the call is live. The bullet animates while live, then turns green on success or red on failure ([c1]) **V**.
- Exploration calls merge into one `Explored` cell (`Exploring` while live). The cell has `└ Read a.rs, b.rs`, `List`, `Search q in path` and `Run` sub-lines. Codex merges consecutive successful reads into one line. A non-zero exit breaks the read out of the group and shows the exit code ([c1]) **V**.
- Output keeps the first 5 lines and the last 5 lines. Between them is `… +N lines (ctrl+t to view transcript)` ([c1], [c19]) **V**.
- Diffs are unified, with line numbers, gutter signs and syntax highlighting. Tints differ for light and dark terminals, and ANSI-16 terminals get foreground-only colour ([c7]) **V**.

Crush details:

- Each tool has a status icon (pending, success, error, cancelled) and a header of the form `● ToolName params` ([r4]) **V**.
- Output collapses to 10 lines with "… (N lines hidden) [click or space to expand]" ([r5]) **V**.
- Live output shows the **tail**. Completed output shows the **head** ([r4]) **V**.
- A Bash header puts the model's description first. The command is on the next line and "always wraps and is never truncated" ([r13]) **V**.
- The permission dialog's diff becomes side-by-side at 140 columns or more, and `t` toggles it ([r2], [r3]) **V**.

OpenCode details:

- Verbosity has three levels: `low` (the default), `medium` and `high`. Low wraps each run of tools and thoughts in one summary line, such as "3 commands, 1 edit, 2 thoughts, 4 reads". While the run is live, the line shows "Running command…" ([o2], [o3]) **V**.
- The busy label is deliberately "independent of its details, so it doesn't flicker as they arrive" ([o2]) **V**.
- Split diffs start at more than 120 columns ([o1]) **V**.
- Toad offers side-by-side or unified diffs ([t1]) **V**.

**The counter-evidence matters most.** Codex 0.149 grouped successful commands into "Ran N commands · ctrl + t to view transcript" with no way to turn it off. Users objected. One commenter switched clients and thanks Codex for restoring the commands in 0.153 ([c14]) **V**. Another comment reports that diffs were then collapsed too ([c14]) **V**.

**Adopt.** Use one-line headers that always show the command or path. Group only read-only exploration. Show head and tail for completed output and the tail for live output, with the expand key in the truncation line. Split diffs only above a width breakpoint. **J**

**Improve.** Ariadne's folded "runs" should summarise with counts in OpenCode's style, and the header should list the verbs that ran, for example `▸ 6 calls · Read 3 · Search 2 · Ran cargo test ✗`. A failure inside a fold always lifts its line out of the fold. **J**

**Tests.** No studied TUI has a dedicated test-result cell that I could verify. A test run is a normal shell cell. **V** (absence in the files I read). Opinion: parse `cargo nextest`/`vitest` summaries into "212 passed, 1 failed: name" and keep the failure tail. **J**

## 4. Questions, permissions, plan approval

**Strongest: Codex for wording and audit, OpenCode for placement, Crush for safe default focus.**

- Codex options are full sentences with explicit scope ([c3]) **V**:
  - "Yes, proceed"
  - "Yes, and don't ask again for commands that start with `X`"
  - "Yes, and don't ask again for this command in this session"
  - "No, continue without running it"
  - "No, and tell Codex what to do differently"
- Esc always cancels an MCP elicitation, "so dismissal never silently becomes 'continue without info'" ([c3]) **V**.
- After the decision, Codex writes an audit line to history. It uses `✔` (green) or `✗` (red) and states the scope, for example "You approved codex to run `X` **this time**" or "… **every time this session**" ([c2]) **V**.
- Crush puts the cursor on **Deny** when a request is flagged dangerous, "so that answering the prompt by reflex refuses instead of approving" ([r2]) **V**.
- OpenCode renders the permission prompt and question forms **in the composer's slot**, so the transcript above stays visible ([o1]) **V**. A rejection opens a second stage where you can type a reason ([o4]) **V**.
- Claude Code lets Tab attach a comment to Yes or No ([a6]) **V**.

**Weaknesses (verified complaints).**

- Crush's modal "Permission Required" pop-up hides the context. The user writes: "i'm just blinding [sic] giving it permissions without knowing it's true intentions" ([r10]) **V**.
- A Codex approval prompt blocked scrolling and Ctrl+T while open ([c17]) **V**.
- In Claude Code before v2.1.235, Shift+Tab in the comment field selected "allow for the rest of the session" and dropped the comment ([a6]) **V**. A mode key that collides with a prompt key can grant permission.

**Adopt.** Dock the prompt above the composer, never as a modal, and keep the transcript scrollable. Label each option with its scope. Esc means deny. Focus the narrowest grant, or deny when flagged. Write a one-line audit entry. **J**

**Improve.** Show a "why" line above the options: the tool, the target and the requesting agent. Let the user defer the prompt (it stays pending in the status row) to read the context first. That is the exact request in [r10]. **J**

**Plans.** Codex renders an "Updated Plan" cell. Done steps get `✔` with dim strike-through, the step in progress gets `□` in bold accent, and pending steps get a dim `□`. A "Proposed Plan" cell has its own tint ([c8], [c6]) **V**. Crush shows the todo list as a one-line pill with the current task and a Ctrl+T hint, and expands it only when the terminal is tall enough ([r6]) **V**. Claude Code's Ctrl+T list shows up to five tasks ([a1]) **V**. For Ariadne's plan line, use Codex's glyphs, show "3/7" and the current step on one line, and expand on a key. **J**

## 5. Subagents, parallel agents, attention

**Strongest: Herdr for the state model, Claude Code for in-session handling.**

- Herdr has five states: `blocked` (needs input or approval), `working`, `done` (finished and **not yet seen**), `idle` (finished and seen) and `unknown` ([h2]) **V**.
- A workspace's state rolls up from its agents, and "seen" is tracked per client ([h2]) **V**. Herdr gets the state from per-agent hook scripts (for example `integration/assets/claude/herdr-agent-state.sh`) ([h3]) **V**. Crush pushes idle, working and blocked to Herdr over its socket "without screen scraping" ([r8]) **V**.
- Claude Code lists background subagents in a panel below the prompt ([a5]) **V**:
  - A row that succeeds disappears at once. A footer hint "/tasks to see subagents" stays for 30 s.
  - A row that fails or is stopped stays for 30 s.
  - A background subagent's permission prompt appears in the main session and names the subagent. Esc denies that one call without stopping the subagent.
  - Eight named colours tell subagents apart ([a3]).
- Codex switches agents with Alt+←/→ and shows "Waiting for …" cells while it waits ([c11]) **V**. Its task markers are `●` (unread, blue) and `○` (read, grey), with ANSI-16 fallbacks ([c6]) **V**.
- Gemini CLI writes Ready, Action Required and Working icons into the window title ([g1]) **V**. Claude Code reports working, waiting and done through OSC 7501 where the terminal supports it ([a3]) **V**.

**Weakness.** In Claude Code, a successful subagent's row vanishes, so a user who looks away misses the result. **J**

**Adopt.** Put a state glyph on each subagent tab: blocked, working, done-unseen and idle. Clear done-unseen only when the user opens the tab. Roll the most urgent state up to the status row ("1 blocked"). Show the requesting agent's name on every permission prompt. **J**

**Improve.** Order tabs by urgency (blocked first) only in a picker, not in the tab strip, so tab positions stay stable for muscle memory. **J**

## 6. Composer

**Strongest: Claude Code and Codex for queue and steer semantics, Pi for clarity.**

- Codex separates three kinds of pending input: **pending steers** (sent at the next tool/result boundary), **rejected steers** (sent again at the end of the turn) and **queued messages**. It lists them above the composer. Esc sends steers now, and Shift+← takes queued text back to edit it ([c5]) **V**. Tab queues ([c4]) **V**.
- Pi: "A message sent with `Enter` waits until the current response and its tool calls finish… A follow-up sent with `Alt+Enter` waits until Pi finishes the current task. Aborting returns queued messages to the editor." Alt+Up takes them back ([p1]) **V**.
- In Claude Code, Enter while busy queues the message. Messages show grey until Claude starts on them. Up takes queued text back, and Ctrl+Enter sends it now ([a1]) **V**.
- Zed queues by default, lets you edit or remove a queued message, and has "Send Now" ([z1]) **V**.
- OpenCode users asked to unqueue ([o9]) and to choose queue, steer or break ([o10]) **V**.

**Paste.**

- Codex replaces a paste over 1000 characters with `[Pasted Content N chars]`. A paste-burst state machine stops Enter from submitting mid-paste on terminals without bracketed paste ([c12], [c13]) **V**.
- Claude Code collapses a paste over 800 characters or 3 lines to `[Pasted text #1 +120 lines]` ([a3]) **V**.
- Crush turns a paste with more than 10 newlines into an attachment ([r1]) **V**.
- OpenCode users asked to expand the placeholder ([o11]) **V**.

**Multiline.** Claude Code accepts Ctrl+J and `\`+Enter in every terminal. Shift+Enter needs kitty-protocol terminals or a setup step ([a3]) **V**. Gemini CLI accepts five newline chords ([g2]) **V**.

**Esc semantics differ.** In Claude Code, Esc interrupts, and Esc Esc clears the draft or opens rewind ([a1]). In Codex, a second Esc browses earlier prompts to edit ([c10]). In Gemini CLI, Esc Esc clears the input or rewinds ([g2]). **V**

**Adopt.** Enter while busy queues, and a second key steers. Show a grey pending list with each entry's state. Up from the first row takes the queue back. Esc interrupts, and a second Esc never deletes text without a way back. Large pastes become expandable placeholders. **J**

**Improve.** Show the delivery point in the pending row ("→ after current tool" or "→ after turn"). That removes the guesswork every app's docs have to explain. **J**

## 7. Status line

**Strongest: Codex (degradation logic), Claude Code (honest data contract).**

- Codex's footer separates "instructional" hints from "contextual" ambient data. When there is not enough width, it drops context before the queue hint. Then it shortens "to queue message" to "to queue" ([c4]) **V**.
- Codex formats context as "N% context left" ([c4]) **V**.
- Gemini CLI **hides** the context percentage by default (`hideContextPercentage: true`), and each footer field can be turned off ([g1]) **V**.
- Claude Code labels `cost.total_cost_usd` as an "Estimated session cost … at list price … May differ from your actual bill". The context `used_percentage` counts input tokens only, and it "may be null early in the session" ([a4]) **V**. Claude Code also documents width: a line must be at least 4 columns narrower than `COLUMNS` ([a4]) **V**.
- Aider prints "Tokens: 12k sent, 133 received. Cost: $0.04 message, $0.10 session.". When the model has no price data, it **omits the cost** and does not print $0.00 ([d2]) **V**.

**Adopt.** Use a fixed priority order: pending action ("1 blocked"), run state, instructional hint, context left, model or seat, cost. Drop from the end. Show context as "% left". Show cost only when priced, and mark it "~" as an estimate. Show "—" when the value is unknown, never 0. **J**

**Improve.** Pin the plan line's progress ("3/7") to the status row on narrow widths, so the plan line can fold away. **J**

## 8. Scrolling, navigation, copy, density

**Strongest: Claude Code fullscreen, Toad for block interaction.**

- Claude Code fullscreen ([a2]) **V**:
  - Scrolling up pauses auto-follow. A "Jump to bottom" button shows "3 new messages".
  - A dim sticky header shows the prompt that scrolled out of view.
  - `{`/`}` jump between prompts, and the transcript view has less-style `/`, `n`, `N`.
  - `[` dumps the conversation to native scrollback, and `v` opens it in `$EDITOR`.
  - Selection is in-app, copies on mouse release, and falls back to OSC 52 over SSH.
  - A modifier-drag gives native selection, and `CLAUDE_CODE_DISABLE_MOUSE=1` turns mouse capture off.
- Toad redraws only changed regions. Users "scroll back, select text, and copy clean output". McGugan says copy in other TUIs "picks up line numbers, box-drawing characters, and hard line breaks" ([t2]) **V**. Toad also moves through the conversation block by block, to copy a block or send it to the prompt ([t3]) **V**.
- Density: Gemini CLI Tab-Tab switches minimal or full UI details and remembers the choice ([g2]) **V**. Claude Code has `/focus`, which shows only the last prompt, one summary line of tool calls and the final response ([a2]) **V**. OpenCode has the verbosity levels described in section 3 ([o3]) **V**.

**Verified complaints.**

- Claude Code (classic renderer): "the terminal scroll back and forth to the top" on long histories ([a7]). Fullscreen on by default "destroys terminal scrollback" ([a8]). Copy "includes unwanted indentation and trailing spaces" ([a9]). Both renderers draw complaints. **V**
- Gemini CLI 0.15 broke copy and paste and had "jittery" rendering ([g5]). Users asked to "remove copy mode" because it added steps ([g4]). Gemini's alternate buffer is off by default ([g1]). **V**
- Crush: the chat "stops auto-following even after scrolling back to bottom" ([r12]) **V** (title only).

**Adopt.** Pause auto-follow on scroll-up with an "↓ N new" pill. Add a sticky current-prompt header, prompt and run jumps, `/` search, and a dump-to-`$EDITOR` escape hatch. Copy without gutters, padding or hard wraps. **J**

**Improve.** Ariadne is already full-screen, so add block selection in Toad's style. A key focuses the previous block, Enter expands it, `y` copies its raw text (no gutters), and `o` opens it in `$EDITOR`. This avoids the mouse-capture debate entirely. **J**

## 9. Colour and theme

**Strongest: Pi.** Pi's default `system` theme queries the terminal's foreground, background and 16 ANSI colours. It takes each hue from an ANSI slot, then sets lightness so that body text keeps "at least a 4.5:1 WCAG contrast ratio on the background and every panel". It queries again when the terminal changes between light and dark. When the terminal reports nothing, it falls back to raw ANSI indices with no panel backgrounds ([p2]) **V**.

**Evidence of the tradeoff.**

- Painted truecolor surfaces. OpenCode rendered code "white on white" in light mode ([o8]). An OpenCode user wrote: "Custom full-color themes make for great for screenshots, but are annoying when you actually use the tool" ([o7]). A colour-blind Crush user "would ideally prefer if it just respected my terminal colors" ([r9]). Crush also failed to reset terminal colours on exit ([r14], title). **V**
- Hard-coded dark palettes. Codex's light-background issue reported prompts "almost invisible" ([c15]). Gemini CLI text was "unreadable if not in dark mode" ([g6], title). **V**
- Stale detection. Codex now reads the terminal background and blends tints ([c6]). It reads the palette only at startup, so input becomes unreadable after a light/dark switch ([c16]). Gemini CLI polls the background every 60 s ([g1]). **V**
- Convergence. OpenCode added a `system` theme that derives greys and diff tints from the terminal palette ([o5], [o6]). Claude Code has an auto option and ANSI-only presets ([a3]). **V**

**Adopt.** Use the default foreground and background for all text. Use ANSI-16 slots for meaning: red for failure, green for success, yellow for attention, blue for links or unread, and dim for secondary text. Allow tints only when blended from the queried background, and query again on change. Never paint a full-screen background. **J**

**Improve.** Add Pi's contrast floor to Ariadne's derived tints, and keep a `NO_COLOR`/ANSI-only mode that is tested in CI with snapshot fixtures for a light and a dark palette. **J**

## 10. Keyboard discoverability (brief)

- `?` opens context help in lazygit ([l1]), k9s ([k1]) and Gemini CLI, where the panel hides while the agent runs ([g2]). k9s adds a `:` command mode ([k1]). **V**
- Toad: "The footer will always display the most significant keys for the current context" ([t1]) **V**.
- Helix has `auto-info` boxes ([x2]) **V**. That they list the keys after a prefix is my recollection, not stated on that page **J**.
- Key collisions are a real cost. Zellij 0.41 added an "unlock-first" preset ([x1]), and Claude Code users in tmux press Ctrl+B twice ([a1]). **V**

---

## Patterns to adopt

1. Three speaker gutters: user `›`, daemon `◆` (dim, labelled with its source), and assistant with no gutter.
2. A user prompt gets a faint tint blended from the queried terminal background, never a fixed colour.
3. Tool header on one line: lifecycle bullet (animated, then green or red), verb, and the full command or path.
4. Group only read-only exploration ("Explored: Read 3, Search 2"). A failure always leaves the group.
5. Never hide which commands ran. A fold header lists the verbs and the failures.
6. Completed output shows head 5 + tail 5. Live output shows the tail. The truncation line names the expand key.
7. Diffs are unified by default and become split at 140 columns or more, with a toggle key.
8. Reasoning shows as one dim line ("Thought 12s"). It expands only in the transcript view.
9. Permissions and questions dock in the composer slot. The transcript stays scrollable.
10. Option labels state their scope ("this time", "this session", "always for `cargo *`").
11. Esc means deny or cancel, never approve. Default focus is the narrowest grant, or deny when the request is flagged.
12. Every resolution writes an audit line: `✔ approved cargo test · this session` or `✗ denied …`.
13. The requesting agent's name shows on every permission prompt.
14. Subagent tabs carry state glyphs: blocked, working, done-unseen and idle. Done-unseen clears only when the user views the tab.
15. The most urgent state rolls up into the status row ("1 blocked").
16. Enter while busy queues. A separate key steers. Pending rows show the delivery point and stay grey until consumed.
17. Up from the first composer row takes the queue back for editing. Interrupt never silently drops queued text.
18. A large paste becomes a placeholder (`[paste #1 +120 lines]`) with an expand action. Detect paste bursts.
19. Status row priority: pending action, run state, hint, context % left, seat or model, cost. Drop from the end.
20. Cost shows only when priced and marked as an estimate. Unknown values show "—", never 0.
21. Auto-follow pauses on scroll-up, with an "↓ N new" pill and a sticky header for the current prompt.
22. Jump keys for the previous or next prompt and tool run. `/` search in the transcript view.
23. Block focus: copy the raw text of a block with no gutters, or open it in `$EDITOR`.
24. Colour comes from the terminal's default colours plus ANSI-16 slots for meaning, with a contrast floor. Query again on a light/dark change.
25. Context-sensitive footer hints and a `?` overlay. Avoid chords that tmux or the terminal take, or give them an alternative.

## Pitfalls (from user complaints)

- Forced collapsing of executed commands, with no opt-out ([c14]).
- Modal permission pop-ups that hide the context ([r10]), or that block scrolling ([c17]).
- A mode key that also acts inside a prompt and grants a session-wide permission ([a6], before v2.1.235).
- Scroll jumps to the top while output streams ([a7]). Auto-follow that does not come back ([r12]).
- An alternate screen, on by default, that destroys native scrollback ([a8]).
- Extra steps to copy ([g4]). Copies that carry gutters, indentation or trailing spaces ([a9], [t2]).
- Painted themes that become white-on-white or low-contrast ([o8], [r9]). A palette read only at startup ([c16]). Colours not reset on exit ([r14]).
- Queued messages that cannot be edited or removed ([o9]). Unclear queue and steer semantics ([o10]).
- Paste placeholders that cannot be expanded ([o11]). Noisy reasoning streams ([r11]).
- Ctrl+C that exits even when configured not to ([r15], [o12]).

## What I could not verify

- I did not run any app, so render quality, flicker and timing are not observed.
- Toad's source was not read. Its claims come from the README and the author's posts only.
- Helix's key listing after a prefix is unconfirmed in its docs.
- The Codex issue about collapsed diffs (#49167) is known only from a comment.
- For Crush #2481, #1140 and #1928, I read only the titles.

---

## Sources

[c1]: https://github.com/openai/codex/blob/main/codex-rs/tui/src/exec_cell/render.rs
[c2]: https://github.com/openai/codex/blob/main/codex-rs/tui/src/history_cell/approvals.rs
[c3]: https://github.com/openai/codex/blob/main/codex-rs/tui/src/bottom_pane/approval_overlay.rs
[c4]: https://github.com/openai/codex/blob/main/codex-rs/tui/src/bottom_pane/footer.rs
[c5]: https://github.com/openai/codex/blob/main/codex-rs/tui/src/bottom_pane/pending_input_preview.rs
[c6]: https://github.com/openai/codex/blob/main/codex-rs/tui/src/style.rs
[c7]: https://github.com/openai/codex/blob/main/codex-rs/tui/src/diff_render.rs
[c8]: https://github.com/openai/codex/blob/main/codex-rs/tui/src/history_cell/plans.rs
[c9]: https://github.com/openai/codex/blob/main/codex-rs/tui/src/history_cell/messages.rs
[c10]: https://github.com/openai/codex/blob/main/codex-rs/tui/src/app_backtrack.rs
[c11]: https://github.com/openai/codex/blob/main/codex-rs/tui/src/multi_agents.rs
[c12]: https://github.com/openai/codex/blob/main/codex-rs/tui/src/bottom_pane/chat_composer.rs
[c13]: https://github.com/openai/codex/blob/main/codex-rs/tui/src/bottom_pane/paste_burst.rs
[c14]: https://github.com/openai/codex/issues/39903
[c15]: https://github.com/openai/codex/issues/2020
[c16]: https://github.com/openai/codex/issues/45163
[c17]: https://github.com/openai/codex/issues/47865
[c19]: https://github.com/openai/codex/blob/main/codex-rs/tui/src/ui_consts.rs
[r1]: https://github.com/charmbracelet/crush/blob/main/internal/ui/model/ui.go
[r2]: https://github.com/charmbracelet/crush/blob/main/internal/ui/dialog/permissions.go
[r3]: https://github.com/charmbracelet/crush/blob/main/internal/ui/dialog/permissions_layout.go
[r4]: https://github.com/charmbracelet/crush/blob/main/internal/ui/chat/tools.go
[r5]: https://github.com/charmbracelet/crush/blob/main/internal/ui/chat/assistant.go
[r6]: https://github.com/charmbracelet/crush/blob/main/internal/ui/model/pills.go
[r8]: https://github.com/charmbracelet/crush/blob/main/internal/herdr/client.go
[r9]: https://github.com/charmbracelet/crush/issues/755
[r10]: https://github.com/charmbracelet/crush/issues/149
[r11]: https://github.com/charmbracelet/crush/issues/2672
[r12]: https://github.com/charmbracelet/crush/issues/2481
[r13]: https://github.com/charmbracelet/crush/blob/main/internal/ui/chat/bash.go
[r14]: https://github.com/charmbracelet/crush/issues/1140
[r15]: https://github.com/charmbracelet/crush/issues/1928
[o1]: https://github.com/anomalyco/opencode/blob/dev/packages/tui/src/routes/session/index.tsx
[o2]: https://github.com/anomalyco/opencode/blob/dev/packages/tui/src/routes/session/activity-summary.ts
[o3]: https://github.com/anomalyco/opencode/blob/dev/packages/tui/src/routes/session/grouping/session.ts
[o4]: https://github.com/anomalyco/opencode/blob/dev/packages/tui/src/routes/session/permission.tsx
[o5]: https://github.com/anomalyco/opencode/blob/dev/packages/tui/src/theme/system.ts
[o6]: https://opencode.ai/docs/themes/
[o7]: https://github.com/anomalyco/opencode/issues/101
[o8]: https://github.com/anomalyco/opencode/issues/16470
[o9]: https://github.com/anomalyco/opencode/issues/4821
[o10]: https://github.com/anomalyco/opencode/issues/32157
[o11]: https://github.com/anomalyco/opencode/issues/8501
[o12]: https://github.com/anomalyco/opencode/issues/7957
[o13]: https://github.com/anomalyco/opencode/blob/dev/packages/cli-rs/README.md
[a1]: https://code.claude.com/docs/en/interactive-mode
[a2]: https://code.claude.com/docs/en/fullscreen
[a3]: https://code.claude.com/docs/en/terminal-config
[a4]: https://code.claude.com/docs/en/statusline
[a5]: https://code.claude.com/docs/en/sub-agents
[a6]: https://code.claude.com/docs/en/permissions
[a7]: https://github.com/anthropics/claude-code/issues/826
[a8]: https://github.com/anthropics/claude-code/issues/41965
[a9]: https://github.com/anthropics/claude-code/issues/18170
[g1]: https://geminicli.com/docs/cli/settings/
[g2]: https://geminicli.com/docs/reference/keyboard-shortcuts/
[g4]: https://github.com/google-gemini/gemini-cli/issues/13131
[g5]: https://github.com/google-gemini/gemini-cli/issues/13074
[g6]: https://github.com/google-gemini/gemini-cli/issues/12961
[p1]: https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/usage.md
[p2]: https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/themes.md
[t1]: https://github.com/batrachianai/toad/blob/main/README.md
[t2]: https://willmcgugan.github.io/announcing-toad/
[t3]: https://willmcgugan.github.io/toad-released/
[h2]: https://herdr.dev/docs/concepts/
[h3]: https://github.com/herdrdev/herdr/tree/master/src/integration/assets
[d1]: https://aider.chat/docs/config/options.html
[d2]: https://github.com/Aider-AI/aider/blob/main/aider/coders/base_coder.py
[z1]: https://zed.dev/docs/ai/agent-panel
[l1]: https://github.com/jesseduffield/lazygit/blob/master/docs/keybindings/Keybindings_en.md
[k1]: https://github.com/derailed/k9s/blob/master/README.md
[x1]: https://zellij.dev/news/colliding-keybinds-plugin-manager/
[x2]: https://docs.helix-editor.com/editor.html
