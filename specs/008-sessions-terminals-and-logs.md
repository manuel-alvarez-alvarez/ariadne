---
id: sessions-terminals-and-logs
status: current
updated: 2026-12-30
areas: [daemon, cli, console, ui]
commits: [e4816cf6, 39937143, a69b953f, 7880c022, 29e6d84e, 1b09ac10, a4d7da95]
tests:
  - crates/ariadne-console/src/markdown.rs
  - crates/ariadne-console/src/link.rs
  - crates/ariadne-console/src/usage.rs
  - crates/ariadne-console/src/theme.rs
  - crates/ariadne-store/tests/session_place.rs
  - crates/ariadne-store/tests/relay_outputs.rs
  - crates/ariadne-daemon/tests/it/acp_recovery.rs
  - crates/ariadne-daemon/tests/it/acp_console.rs
  - crates/ariadne-daemon/tests/it/send_now.rs
  - crates/ariadne-daemon/tests/it/attachments.rs
  - crates/ariadne-daemon/tests/it/acp_runtime.rs
  - crates/ariadne-daemon/tests/it/acp_terminal.rs
  - crates/ariadne-daemon/tests/it/resume.rs
  - crates/ariadne-daemon/tests/it/switch.rs
  - crates/ariadne-daemon/tests/it/explanations.rs
  - crates/ariadne-cli/src/commands/transcript.rs
  - crates/ariadne-console/src/trajectory/print.rs
  - crates/ariadne-console/src/app/tests.rs
  - crates/ariadne-console/src/app/history.rs
  - crates/ariadne-daemon/tests/it/far_tasks/source_references.rs
  - crates/ariadne-cli/src/commands/console/app.rs
  - crates/ariadne-cli/src/commands/console/terminal.rs
  - crates/ariadne-cli/src/cli/tests.rs
  - crates/ariadne-client/src/lib.rs
---

# Sessions, terminals and logs

How Ariadne keeps agent sessions and lets clients read, control, and switch
them.

## Scope

In: session rows, launches, kill and resume, the console input and cancel routes, terminal
WebSockets, CLI attach, the full-screen console, and session switches.

Out: ACP process ownership (021), task transitions (001), and prompt wording
(006).

## Behavior

1. A staffed session belongs to a goal and seat, and a column session also belongs to its task.
2. A session stores its worktree, model, optional effort, agent session id, and optional place.
3. A session is starting, running, idle, exited, or failed.
4. A task reuses one session for each column agent, and a goal reuses one orchestrator session.
   A column with `session:` has no agent and no session of its own: it runs in the session of the agent of the column it names (030 rule 15).
5. Each launch has a new launch id, which is stored before the agent starts.
6. A stale launch report cannot update a later launch of the same session.
7. Killing a live session kills its process and leaves the row resumable.
8. Resume revives the same row and conversation, using the repository checkout when its worktree is absent.
   Place selection and old-process cleanup follow 021 rule 17.
9. A session without an agent conversation cannot resume, and a cancelled goal session cannot revive.
10. `GET /v1/sessions/{id}/console` and `GET /v1/sessions/{id}/console/stream` are gone: each answers `404`, also for a session on a remote host, which the source answers without asking the worker, and the OpenAPI document lists neither.
11. A session's turns are read through the trajectory (040), and its stored events through `GET /v1/events` (012).
12. `POST /v1/sessions/{id}/console/input` sends or queues one prompt and answers a pending permission request.
    The optional `delivery` is `queue` or `now`. A request without it queues.
    `now` delivers the text to the turn that runs, or cancels that turn and sends the text next. See 021 rule 28.
    The `send_now` of the trajectory's session (040 rule 33) says which: `steer` or `interrupt`.
    Between turns, `now` acts as `queue`.
    A pending permission request takes the text as its answer, whatever the `delivery`.
12a. The optional `attachments` of console input is a list of at most 8.
    An image is `{type: "image", mime_type, data}` with base64 `data`, and a file is `{type: "file", path}`.
    The `path` is relative to the working directory of the session, and can name a directory.
    021 rule 29 says what the agent gets.
    `prompt_capabilities` of the trajectory's session, `{image, embedded_context}`, tells what the agent supports.
    These inputs get `400`: more than 8 attachments, a `mime_type` that is not `image/*`, `data` that is empty, not base64 or over 1 MiB, a path that cannot be read, and a path outside the working directory.
    The daemon follows symbolic links before it compares the path.
    These inputs get `409`: an image for an agent that takes none, an attachment before the agent has told its capabilities, and an attachment while a permission request is pending.
    A refused input sends nothing. An input without `attachments` acts as rule 12 says.
    The body of the request can hold 10 MiB, also through the source of a far task (037).
12b. `GET /v1/sessions/{id}/console/files?query=` answers `{paths}`, for `@` completion.
    The paths are the files of the working directory that Git tracks or does not ignore, and their directories, each with a `/` at its end.
    A path matches where it contains the query, without regard to case. An empty query matches every path.
    A name that starts with the query comes first, then a name that contains it, then the rest. In each group a short path comes before a long one.
    The answer holds at most 50 paths. It holds no path that is gone or that leads out of the working directory.
    A session with no running agent gets `409`.
    The worker answers for a session of a far task (037).
13. A finished or unavailable session refuses console input with `409`.
14. `POST /v1/sessions/{id}/console/cancel` cancels a running turn and refuses a session without a running turn with `409`.
15. `GET /v1/sessions/{id}/console/terminal` upgrades a known session to the terminal WebSocket.
    It sends the full-screen console of rules 39 to 58, as terminal bytes: the alternate screen, the mouse and bracketed paste, then the screen.
    It sends nothing before the client's first `resize`.
    A session on a remote host serves the route through the source's forwarder, with the frames of both ways unchanged.
    The host of this route reads no stored model and no subagent steps.
    So its status row names the model only where the agent sends a model option (rule 57).
    It reads the detail of a tool call from the same code as the detail route (rule 51), with no HTTP round trip.
    An open tool call, an MCP call too, shows its typed or generic detail.
    A detail read that fails shows the text of the step and the reason.
    A subagent opens only to the live steps of its lane that the view holds (rule 53).
16. Closing the terminal socket leaves the session alive, and session completion closes its sockets.
    As the console ends, the socket gives the screen back and writes the turns it showed, folded, to the main screen (rule 50).
17. The terminal accepts `resize`, `key`, `paste` and `mouse` messages.
    A `resize` draws the whole screen again at the client size (rule 47).
    A `mouse` message has a `kind` and the cell, `col` and `row`, counted from zero.
    `wheel_up` and `wheel_down` are one step of the wheel, and `click` is the left button.
    The route gives the console a `click` as a press and a release of the left button, so a click acts as it does in `ariadne attach` (rule 68). The protocol has no drag message, so the console of the route selects no text.
    The console obeys each as rule 46 says.
    A `key` message of `r` shows the raw input and the raw output of the tool call at the cursor.
18. See [015](015-desktop-app.md) for the desktop console, which reads the trajectory stream and posts to the input and cancel routes rather than the terminal WebSocket.
19 to 22. Ended with the inline attach pane, which is gone. The console of rules 39 to 58 is the one `attach` opens.
23. A session switch records the old session and starts the replacement with its handoff.
24. A same-agent switch keeps the conversation and applies the new model and effort.
25. A cross-agent switch starts a new conversation and leaves the old session exited. A switch to or from a model of an AI gateway does the same (042, rule 42). No scheduler pass starts an agent on the seats of the request, task or goal until the switch ends. The end of the switch wakes a pass.
26. A cancelled-goal session, a model turned off, or an already switched session refuses switching.
27. See [033](033-telemetry.md) for the daemon's own log: the telemetry store it is read from, and its snapshot and stream routes.
28 to 35. Ended with the inline attach pane. Rules 43 to 58 hold the outcome of each in the full-screen console.
36. `POST /v1/sessions/{id}/console/cancel` takes an optional body, `{"subagent_id"}`. Named, it cancels that subagent's turn (021 rule 16) instead of the session's own, which is left as it is; the body omitted, or `subagent_id` omitted, cancels the session's own turn as before. It refuses with `409` a subagent that is unknown, has already ended, or was never said to be cancellable.
37. Ended with the inline attach pane. Rule 48 describes the waiting row for an open question.
38. An agent form uses one question per step inside its transcript message.
    In the terminal console, the live question draws the existing form picker below its message text.
    The picker shows choices once, including the own-answer entry and dim descriptions.
    Its top rule shows `◇ question`.
    In a form of several questions, the rule shows the title, position and answer marks.
    A text field shows "Type your answer in the box.".
    While the host reads the form, the picker shows "reading the question…".
    The oldest pending permission is live by default; with none, the oldest open question is live.
    The transcript cursor or a click on an open question makes it live.
    It stays live when the input zone takes the keys.
    Switching live questions keeps each form's answers and position.
    Test: `ariadne-console::app::tests::switching_live_questions_keeps_each_forms_answers`.
    When the live item closes, the same default selects the next live item.
    The desktop console draws the form of every open question, and the live question is only the one that takes the answer keys (015, rule 89c).
    In the terminal console, other open questions show their choices as plain numbered lists.
    A pending permission does not block question selection or answers.
    Tests: `ariadne-console::app::tests::the_live_question_draws_one_picker_inside_its_message`,
    `::a_click_selects_any_open_question_and_keeps_it_live_in_the_input_zone`,
    `::the_transcript_cursor_makes_an_open_question_live`,
    `::closing_the_live_question_returns_to_the_oldest_open_question`,
    `::a_pending_permission_allows_the_live_question_to_take_an_answer`.
    A case-insensitive "(Recommended)" suffix becomes an accent "recommended" tag.
    - An Other companion is a plain string field directly after its choice field.
      Its key is `<choice key>_custom` or `<choice key>_other`.
      Claude sends `question_N` and `question_N_custom`. Antigravity sends `qN` and `qN_other`.
      Codex and OpenCode send no companion.
      A question combines that pair, or contains one field.
    - Picks remain in `content[key]`. Typed answers remain in the companion key,
      `content[key_custom]` or `content[key_other]`.
      A typed single answer sends only its companion key.
      A typed multi-select answer with no checked choices also sends only its companion key.
      The answer endpoint remains `POST /v1/sessions/{id}/questions/{question_id}/answer`.
    - The companion appears as the last choice, "Type your own answer…".
      Enter takes text from the input. The companion has no separate step.
    - Up and Down move between choices. Single-select numbers 1–9 or Enter answer and advance.
      Multi-select Space checks a choice, and Enter advances.
      The last step sends the form only when every required question has an answer.
      Otherwise, it returns to the first missing required question and shows "<title> needs an answer."
      A companion answer satisfies its required choice question. Tab and Left/Right move between questions only while the input box is empty; with text in it they belong to the box.
      Esc declines.
    - A click on a choice of the live picker does what its keys do, and gives the keys to the input.
      It answers a single choice and advances, and it checks or unchecks a multi-select choice.
      It picks the own-answer entry. With text in the box, it only picks the choice.
      A click on the picker answers its question while a permission is pending.
      Tests: `ariadne-console::app::tests::a_click_on_a_single_choice_answers_the_question`,
      `::a_click_on_a_choice_of_a_form_answers_checks_and_picks_as_its_keys_do`,
      `::a_click_on_a_choice_with_text_in_the_box_only_picks_it`,
      `::a_click_on_the_live_question_answers_it_while_a_permission_waits`.
    - Other field types retain one step per field and their existing validation.
      Empty forms accept Enter.
      A pending permission keeps its keys until the user selects an open question with the cursor or a click.
      Only that selected question takes answer keys before the permission, including the waiting-row scroll key.
      When the selected question closes, the permission takes its keys again.
      Tests: `ariadne-console::app::tests::a_pending_permission_keeps_its_keys_until_a_question_is_selected`,
      `::closing_a_selected_question_returns_answer_keys_to_the_pending_permission`,
      `::a_pending_permission_allows_the_live_question_to_take_an_answer`.
    - Closed forms show compact summaries in the console and transcript output.
      Each question shows "<field title, else the message> → <answer>", with custom text merged.
      Declined, withdrawn and cancelled forms show one line.
      Followed logs draw the close when it arrives.
      In the console, a closed question is one folded row (rule 41). Opened, it shows every field again.

### The full-screen console

`ariadne attach` opens it on a terminal, with no flag.
Its code is `crates/ariadne-console/src/app/`.
The inline pane of rules 19 to 22, 28 to 35 and 37 is gone with its code: `attach` opens only this console.

39. On a terminal, `attach` takes the alternate screen, raw mode, the mouse and bracketed paste.
    The console gives the terminal back on each way out: a leave, an error, a panic and Ctrl-C.
    Without a terminal on both ends, `attach` prints the line protocol.
    `attach` has no `--full-screen` flag.
40. The console reads the trajectory stream (040) and draws the client view of the trajectory.
    A drop, a `resync`, or an update that skips a revision shows `reconnecting` and dials the stream again.
    The next snapshot replaces the view. Thus a reconnect shows no item two times.
41. The interactive transcript starts each turn with a divider that shows its start as the local time of day, `HH:MM`, as the desktop console does.
    An ended turn's divider also shows its duration. A turn that failed, was cancelled or was interrupted shows how it ended after the duration: `✗ failed`, `⊘ cancelled` or `⊘ interrupted`. A completed turn whose stop reason is not `end_turn` shows it the same way with `⚠` and the reason: `⚠ refusal`, `⚠ max_tokens` or `⚠ max_turn_requests`. The divider draws at full contrast.
    One blank line separates each two blocks: dividers, messages, questions, run handles and notices.
    The transcript has a margin of one column on each side.
    All message bodies share one indent of two columns.
    Each message shows whole as rendered Markdown, and its first column says who speaks (`theme.rs`):
    - A typed prompt is a User message: the bar `▎` down its left edge in the accent colour, and no label.
    - A daemon prompt is a Developer message: the same bar in the information colour, under a head row `▎ Developer`.
    - A prompt longer than 12 rows shows its first 8 rows and a row `… N more lines`. Enter or a click on that row shows it whole, and Left folds it again, whichever of the two showed it.
    - A prompt's seat brief is one folded row above the prompt, `▸ System instructions · N lines`, with the line count of its text. Enter or a click opens it to its whole text as Markdown.
    - Each agent message is an Assistant message, including while text arrives. It has no head row: its text reads as a document under the run that came before it.
    Each glyph of the console has one meaning (`theme.rs`).
    Each message keeps its untrusted highlight (rule 62).
    Messages and questions stay in turn order, with each run between them as one collapsible.
    An open question is a message with the head `◇ Question` in the warning colour and the body indent of the other messages.
    Its body is the question text as Markdown, then the field title of the step where it differs.
    In the terminal console, the live question holds the picker of rule 38, and other open questions show plain numbered choices. The desktop console draws the form of every open question (015, rule 89c).
    Each choice keeps its description under it in the dim style.
    The recommended choice has an accent `recommended` tag, and the agent's reason under it where the agent gave one.
    The tag follows the last row of the label where it fits, else it takes a row of its own.
    The step's recommended option and a "(Recommended)" suffix (rule 38) both mark a choice so.
    Tests: `ariadne-console::app::tests::a_choice_titled_recommended_shows_the_tag_in_place_of_the_suffix`,
    `::the_live_picker_shows_the_agents_recommendation_reason`.
    A question that is over is one folded row of what came of it: `▸ ✓ Answered · <header>: <answer>`, with each field of an accepted form after a separator, or `▸ ⊘ Declined` or `▸ ⊘ Cancelled`.
    The header is the field's title, and where the question has no header or its title is empty, the question's first line. A field id such as `question_0` never shows in the row. A multi-select field keeps its picks beside its custom text.
    A legacy answer with no structured values takes the same headers: a line that starts with a field's key or id takes that field's header in place of the key, and any other line takes the one field's header, else the question's first line.
    Tests: `ariadne-console::app::tests::an_answered_question_row_shows_the_header_before_the_answer_and_no_field_id`,
    `::an_answered_question_without_a_header_shows_its_question_text_before_the_answer`,
    `::each_field_of_an_answered_question_row_shows_its_header_with_its_answer`,
    `::a_structured_field_with_an_empty_title_shows_the_question_text_before_its_answer`,
    `::an_answered_multi_select_row_keeps_its_picks_beside_the_custom_text`,
    `::a_legacy_answer_text_row_shows_the_header_before_the_answer`,
    `::a_legacy_answer_text_row_without_a_header_shows_the_question_text_before_the_answer`,
    `::a_legacy_answer_text_row_never_shows_a_field_id`,
    `::a_closed_form_draws_every_field_from_the_trajectory`.
    Enter or a click opens it to the whole question and its choices. An answered question then shows its answer as a User message, and a declined or a cancelled one shows one status line, `declined` or `cancelled`, in its body.
    The live question takes answers in its transcript picker (rules 38 and 48).
    Tests: `ariadne-console::app::tests::segments_show_whole_messages_and_a_separate_run_handle`,
    `::one_blank_line_separates_each_two_blocks_of_the_transcript`,
    `::the_transcript_has_a_margin_of_one_column_on_each_side`,
    `::all_message_bodies_share_one_indent`,
    `::each_actor_has_its_own_mark_and_its_colour_says_its_role`,
    `::a_long_prompt_shows_its_first_rows_until_it_is_opened`,
    `::left_folds_a_long_prompt_that_a_click_on_its_more_lines_row_showed_whole`,
    `::the_divider_of_a_turn_that_did_not_end_well_says_how_it_ended`,
    `::a_turn_that_stopped_for_a_reason_other_than_end_turn_says_why_on_its_divider`,
    `ariadne-console::trajectory::print::tests::a_turn_that_stopped_for_a_reason_other_than_end_turn_says_so_on_its_line` (the line form),
    `::a_brief_is_one_folded_row_that_enter_opens_and_left_closes`,
    `::a_turn_divider_shows_the_local_clock_time`,
    `ariadne-console::theme::tests::one_glyph_has_one_meaning_over_the_whole_transcript`,
    `::each_actor_keeps_its_whole_markdown_and_untrusted_highlight`,
    `::an_answered_segment_question_keeps_its_options_and_answer`,
    `::a_question_is_a_message_with_each_choice_its_recommended_tag_and_its_answer_as_a_user_message`,
    `::a_choice_titled_recommended_shows_the_tag_in_place_of_the_suffix`,
    `::a_recommended_label_that_fills_its_row_keeps_the_whole_tag`,
    `::a_declined_or_cancelled_question_shows_one_status_line_and_no_answer`,
    `::the_text_of_a_question_form_draws_as_markdown`,
    `::a_shown_message_takes_text_even_outside_the_live_step_window`,
    `::a_completed_turn_keeps_a_message_received_before_its_header`,
    `::a_run_handle_counts_each_status_and_a_turn_divider_has_its_times`,
    `::an_open_question_shows_its_form_in_its_message_and_the_keys_answer_it`.
42. Each run's handle shows its fold mark, what the run did, its failed, cancelled and running counts, and, in one column at the right edge, the added and removed lines of its edits and its elapsed time.
    What the run did comes from the kinds of its calls, where the console holds every step of the run: `Explored 3 files · 1 search` for reads and searches alone, else the verbs in order, such as `Read 2 files · edited 1 file · ran 2 commands`. A read counts its distinct paths.
    Where the console does not hold every step, the handle counts the calls: `4 tools`. A run that has no tool call is `Thinking`, unless the console holds its steps and none is a thought: then it counts its steps, `1 step`. The fold glyph and the label of the handle draw dim, as the `… N more lines` hint does. The failed, cancelled and running counts, the line counts and the time keep their own colors.
    The failed count is in the danger colour and the running count in the colour of work in progress. A narrow handle cuts its text before it drops the tail.
    An open detail has one blank line before it and one after it.
    Interrupted calls count as cancelled. Zero counts do not show.
    Enter and a click on the head toggle a run. Right opens it. Left closes it.
    Ctrl-O toggles the newest run in the active lane.
    An open run reads its steps through the steps route (040), starting at its `before` cursor.
    The read stops at the page that holds the run's first step. It shows step rows and read and search groups as in rule 59.
    A run holds the steps from its first step to the step before its `before` step, in the order the steps route and the trajectory give them.
    No code decides that membership or that order by a text comparison of step ids: a message step id `<id>:output:<n>` does not sort by time against the other ids.
    A run opens to all its steps, whatever follows it: an assistant message, a question or the end of the turn, in main and in a subagent tab.
    A late update of a tool that the live snapshot lacks stays out of the newest run when the console has read the older run that holds it.
    A closed run shows only its handle: its running steps, its failed calls and its calls that wait on a permission are in its fold, with every other step. A call that starts, ends or fails adds no row outside the fold and removes none, so the transcript changes height only where the reader opens or closes a fold.
    A closed run reads no step when it shows, also where it holds a failed call and a message or a question: it reads its steps once it opens (a run with a message and no failed call reads once it shows). Its handle says the failed calls.
    A call that waits on a permission is in the fold with its picker. Showing the request, by the waiting row or the first answer key, opens the run that holds the call (rule 48). Where the console has not read the lane of the call yet, the run opens when the read arrives.
    A folded turn that has no runs shows no step, whether it runs or not: its running steps add no row, and the status row says them (rule 57).
    Inside an open run, a failed read and a running read fold into one group row as any two reads do (rule 59).
    Item updates also change cached steps in closed runs, in main and subagent lanes.
    A completed turn keeps no stale running call outside its fold.
    Errors, warning notes and compactions show whatever the fold, as in rule 55.
    When the older part of a turn comes into view, the console reads it and shows its messages and questions whole between their runs.
    A loading line shows during that read. A failed read shows its error.
    A subagent tab shows its lane with the same design.
    Tests: `ariadne-console::app::tests::a_segment_run_folds_every_step_and_opens_to_all_of_them`,
    `::a_closed_run_hides_its_failed_call_and_the_handle_says_what_the_run_did`,
    `::a_finished_run_with_a_failure_reads_no_step_and_shows_only_its_handle`,
    `::a_closed_run_with_a_failed_call_and_a_message_reads_no_step_when_it_shows`,
    `::an_open_run_groups_a_failed_read_and_a_running_read_like_any_two_reads`,
    `::a_folded_running_turn_shows_no_step_and_a_new_call_adds_no_row`,
    `::a_folded_running_turn_shows_no_step_and_opens_to_its_group`,
    `::a_running_turn_draws_the_whole_answer_and_no_step`,
    `::a_run_of_steps_with_no_call_and_no_thought_counts_its_steps`,
    `::a_run_with_only_thoughts_is_labelled_thinking`,
    `::a_run_handle_draws_dim_and_a_turn_divider_at_full_contrast`,
    `::an_open_detail_has_one_blank_line_before_and_after_it`,
    `::enter_arrows_and_a_click_control_a_run`,
    `::an_open_run_pages_from_its_cursor_and_stops_at_its_first_step`,
    `::an_open_run_shows_its_steps_whatever_step_follows_it_and_in_the_order_given`,
    `::a_run_before_a_message_opens_by_a_click_and_by_enter_from_the_live_steps`,
    `::a_late_update_of_an_older_tool_stays_out_of_the_newest_run`,
    `::an_older_part_of_a_long_turn_shows_its_messages_questions_and_runs_in_the_order_read`,
    `::a_subagent_run_before_a_message_opens_to_its_steps`,
    `::older_segment_messages_stay_whole_between_their_runs`,
    `::older_messages_load_only_when_their_run_comes_into_view`,
    `::a_subagent_lane_uses_whole_messages_questions_and_run_folds`,
    `::a_subagent_lane_refreshes_for_new_messages_without_new_tool_steps`,
    `ariadne-cli::commands::console::app::tests::the_host_reads_the_subagent_header_through_the_lane_query`,
    `ariadne-console::app::tests::a_run_handle_counts_each_status_and_a_turn_divider_has_its_times`,
    `ariadne-console::app::tests::a_segment_run_keeps_notices_outside_its_fold_and_groups_reads_inside`,
    `ariadne-console::app::tests::a_cached_running_call_enters_its_closed_fold_when_the_turn_finishes`,
    `ariadne-console::app::tests::a_cached_lane_call_enters_its_closed_fold_when_the_turn_finishes`,
    `ariadne-console::app::tests::a_read_lane_call_enters_its_closed_fold_when_the_turn_finishes`,
    `crates/ariadne-daemon/tests/it/acp_terminal.rs::a_click_message_opens_and_closes_the_run_under_it`,
    `::a_body_click_keeps_the_daemon_terminal_step_open`.
43. The screen has two zones: the transcript and the input. The input zone has the keys at the start.
    Tab gives the keys to the transcript, with the cursor on its newest selectable item.
    In the transcript, Tab, Escape or a typed character gives the keys back to the input.
    A typed character goes into the input box.
44. In the input zone, Enter sends the box. Up and Down move through the rows of the box, then through the prompt history.
    PgUp and PgDn scroll the transcript. Ctrl-O opens or closes the newest run (rule 42).
    Escape cancels the running turn after error notices are dismissed.
    Tab completes the pick while the suggestion list is open, and moves between the questions of a form.
45. In the transcript zone, Up, Down, `j` and `k` move the cursor between messages, questions, runs and open steps.
    The cursor marks the whole block, head and body, with a background across the full width.
    Text keeps its colours and untrusted highlights.
    Enter and Right open the item in place. An open step shows its detail under its row (rule 51).
    Left closes an open item, or moves the cursor from a step to its run. Left never puts the cursor on an item that is not drawn: with no run or turn drawn above the step, the cursor stays on the step.
    The cursor stays on its item when the stream changes the items. When its item is gone, the cursor goes to the nearest drawn item, first the item above it.
    Home and End move the cursor to the first and the newest selectable item.
    `y` copies the item at the cursor as `ariadne session logs` prints it. The CLI sends it to the clipboard with OSC 52.
    A message or question copies its text.
    Tests: `ariadne-console::app::tests::messages_select_by_click_and_keys_and_copy_their_text`,
    `::question_clicks_and_cursor_keys_select_its_text_and_blank_rows_do_nothing`,
    `::a_selected_message_marks_its_head_and_body_and_keeps_the_actor_colour`.
46. The wheel scrolls the transcript three lines in both zones.
    A click on a head opens or closes its block and moves the cursor to it.
    A click in an open body selects its block and closes nothing.
    A click on a message or question selects it. Blank lines and turn dividers do nothing.
    Tests: `ariadne-console::app::tests::body_clicks_select_without_closing_and_more_lines_expand`,
    `::messages_select_by_click_and_keys_and_copy_their_text`,
    `::question_clicks_and_cursor_keys_select_its_text_and_blank_rows_do_nothing`,
    `::a_selected_message_marks_its_head_and_body_and_keeps_the_actor_colour`,
    `::a_selected_run_marks_its_open_steps_too`,
    `::the_wheel_scrolls_in_both_zones_and_a_click_opens_or_closes_an_item`.
    The daemon route follows these rules:
    `crates/ariadne-daemon/tests/it/acp_terminal.rs::a_click_message_opens_and_closes_the_run_under_it`,
    `::a_body_click_keeps_the_daemon_terminal_step_open`.
    The transcript moves only when the reader moves it, or when the view follows the newest lines.
    A transcript scrolled to its end follows the new lines.
    A view that does not follow keeps the blocks on its screen at their rows. Lines that come or go above the view do not move it: a read of older steps, and a step that goes into a closed run.
    Each wheel notch and page key moves the view from the screen that the reader sees, also after a block closes.
    A block that the reader opens keeps its head row on its screen row when its body fits below that row in the view.
    When the body does not fit, the view moves up until the last body row shows, and stops when the head row is on the first row of the view.
    This holds where the body arrives after the open, for example after `reading the steps…` or `reading the detail…`, unless the reader moved the view first.
    This holds for Enter, Right, a click on the head, Ctrl-O, `r`, and a click on the `N more lines` row.
    The sign `↓ new lines below` does not hide the last body row of the block.
    A block that the reader closes keeps its head row on its screen row, also while the view follows.
    When new lines come at the end below a view that does not follow, the last row of the transcript shows a sign. End, or a click on the sign, returns to the newest line. End does this in the transcript zone, and in the input zone while the box is empty.
47. A resize draws the whole screen again from the view, at the new size. No line is lost. The top item of the view stays at the top.
    The margin of rule 41 holds at each size, and the screen still fits 60 columns by 24 rows.
    The screen on an ANSI terminal is the screen that the test backend draws.
48. A pending permission draws its picker under its tool call row in the transcript.
    Its block keeps the call text and numbered options in turn order. Under a closed run or a folded turn, the call and its block are in the fold, and showing the request opens it (rule 42): `a_folded_turn_keeps_the_call_that_waits_and_its_picker_in_its_fold_until_it_is_shown`, `a_closed_run_keeps_the_call_that_waits_and_its_picker_in_its_fold_until_it_is_shown`, `a_permission_run_of_an_unread_lane_opens_when_the_lane_arrives`.
    An auto-approved call remains an ordinary tool step and folds with its run.
    The transcript cursor or a click on a pending permission's call makes that permission live.
    Input focus keeps it live. Other pending permissions show plain options without a pick.
    Nothing above the input repeats the permission or its options.
    Tests: `ariadne-console::app::tests::the_permission_picker_stays_under_its_call_before_later_transcript_text`,
    `::permission_call_selection_and_offscreen_keys_use_the_shared_live_item`.
    The shared live-item focus selects the oldest pending permission, else the oldest open question (rule 38).
    While the live permission is off screen, the shared waiting row shows `◇ permission waiting`.
    Its first answer key scrolls the block into view without changing or sending the answer.
    A click on the waiting row also scrolls to that block.
    With two or more pending permissions Enter sends no answer: the daemon holds one receiver per session and an answer names no request.
    A click on an option of a pending permission makes it live and answers with that option.
    With two or more pending, or where the bar cannot show the whole call, the click only picks the option.
    With the call of the permission out of view, the click scrolls back to it and answers nothing.
    A drag that starts on an option answers nothing (rule 68).
    Tests: `ariadne-console::app::tests::a_click_on_a_permission_option_answers_with_that_option`,
    `::a_click_on_an_option_while_two_permissions_wait_picks_it_and_sends_nothing`,
    `::a_click_on_an_option_of_a_permission_with_its_call_offscreen_scrolls_it_back_first`.
    A call in a subagent lane reveals in that lane, not in the lane of its permission.
    Tests: `ariadne-console::app::tests::permission_call_selection_and_offscreen_keys_use_the_shared_live_item`,
    `::the_live_permission_reveals_in_the_lane_of_its_call`.
    An open question takes answers in its transcript message (rule 38).
    While a row of the live question is out of view, a waiting row shows `◇ question waiting`. The same holds for a row of the live permission. In the terminal console, the waiting row is a row above the input.
    The desktop console shows this waiting row in row 1 of its status rows, under the input, and not over the transcript (015, rules 89d and 99b).
    The row shows only then: while the whole live question or permission is in view, no waiting row shows.
    An item taller than the transcript is never whole in view. Its first row in view ends the waiting row, so the key that scrolls to it is not asked twice.
    In the terminal console, the waiting row takes the last row of the transcript. The rows above it are drawn one time: no row shows twice, and no row holds characters of two lines.
    The waiting row goes when the answer is sent, before the daemon holds the answer. A sent question takes no more keys. A sent permission stays drawn with its pick until the daemon marks it.
    A question whose answer was refused waits again.
    A live question or permission with no row in the open tab, as on a subagent tab, is out of view.
    Tests: `ariadne-console::app::tests::a_waiting_question_draws_each_transcript_line_one_time`,
    `::a_question_waits_while_any_of_its_rows_is_out_of_view_and_not_while_all_are_in`,
    `::an_answer_that_is_sent_ends_the_waiting_line_and_the_input_hint`,
    `::a_permission_that_is_sent_stays_quiet_when_it_scrolls_out_of_view`,
    `::a_question_waits_while_a_subagent_tab_hides_it`.
    For a question that owns the keys (rule 38), the first answer key scrolls it into view.
    This key does not change the answer.
    The next key acts on the question. Typed text still comes from the input box.
    Enter with typed text on a field that takes no text is a prompt: it is sent, and does not scroll.
    A click on the waiting row also scrolls the live question into view.
    Tests: `ariadne-console::app::tests::an_offscreen_question_takes_one_key_to_scroll_back_before_it_answers`,
    `::a_click_on_the_waiting_row_scrolls_the_live_question_into_view`,
    `::a_typed_prompt_is_sent_while_the_live_question_waits_off_screen`,
    `::a_selected_offscreen_question_keeps_its_scroll_key_while_a_permission_waits`.
    The permission picker keeps its call and selected choice visible after a resize and on a short screen.
    The top rule of a permission has the mark `◇` and the label `permission` in the warning colour. Under it are the question, then the exact call it allows, bold and whole: the icon of its kind and its subject, never cut. Then the reason of the AI, where it gave one, and the numbered options.
    An option whose answer lasts after this call, `allow_always` or `reject_always`, has a ` · remembered` tag in the warning colour. The tag follows the last row of the label where it fits. Otherwise, the whole tag takes its own row, as the recommendation tag does (rule 41). Only a tag wider than that row wraps. The picked option's rows, its tag included, count toward the fit that lets Enter answer.
    The live picker keeps the recommendation tag and the agent's reason (rule 41).
    A new permission starts on its first `allow_once` option, else on its first option that is not `allow_always`. Where every option is `allow_always`, no option is picked, and Enter sends nothing until Up, Down or a number picks one. Enter on a new request never gives a lasting allow by itself.
    Where the picker does not fit, its top rule, the call and the picked option take the rows first. The question, the reason and the other options take the rows left. Enter never answers a call that the picker does not show.
    Where the rule, the whole call and the picked option do not fit, the picker shows the rule, the start of the call and `the call does not fit · a taller terminal answers it` in the warning colour. Enter then sends nothing.
    The permission takes the keys of rule 12: Up, Down and a number pick, and Enter sends the option.
    Failed question reads retry at most three times per snapshot; a reconnect permits another attempt.
    With a loaded question that owns the keys, the input placeholder says `Enter answers the question`. It shows only while a question waits for an answer: once the answer is sent, the placeholder is the ordinary one.
    The question is the form of rule 38. The console reads its form from `GET /v1/sessions/{id}/questions`.
49. The input zone holds the input box, the prompt history, the slash commands, the queued prompts and Ctrl-C.
    On a truncated trajectory, the host reads the prompt history through the pages of older turns of the trajectory (040), at most four pages of 50 turns.
    The terminal of rule 15 does the same.
    The slash commands are the commands of the session in the trajectory.
    A sent prompt shows `○ queued` under it until a new console turn holds its text, or a message of a turn that the user sent (rule 73).
    A message of the daemon's queue shows as a `○ queued` row above the input box, also in a console that did not send it (021 rule 30). Its pending block then shows no more (rule 74).
    A transcript with no turn says what the box does and where the keys are, in two dim rows.
    The box that has the keys shows the accent colour on its top rule and its prompt `❯`. The box without them is dim.
    A refused prompt leaves the queue and goes back to the input box, and the console shows the refusal under the transcript.
    One Ctrl-C arms the leave and row 1 says so (rule 60). A second Ctrl-C leaves. Ctrl-D leaves only with an empty input box. Escape dismisses error notices before its other actions.
50. On leaving, the console keeps the existing printed format, distinct from the interactive transcript of rules 41 and 42.
    It prints the turns that this attach showed, folded, as `ariadne session logs` prints them.
    It prints the newest 20 at most, then a hint to `ariadne session logs <id> --steps`.
    The question message and the answer bar of rules 38 and 41 do not change this printed format.
    A session that ended before the attach leaves after its snapshot.
51. An open tool call step reads its detail from the detail route (040) and shows it by its kind.
    A command shows its command only when the text of its row does not hold the whole command, then its working directory, its output, its exit code and the signal that ended it.
    Where the output was cut, a line above it says so.
    A call of another kind that ran in a terminal shows its detail, then its terminal as a command shows.
    The detail of a call that had a permission ends with the answer of the permission and who decided, also in the raw view and where the detail failed to read: the answer and its decider, the reason of the AI and the learned rule, each where it exists.
    An edit shows each file as a coloured diff.
    A read shows the path and the line, then the file text coloured by the grammar of its language.
    A search and a fetch show what they looked for and what they found. Any other call shows its content, under its raw input as coloured JSON.
    A generic, command, search or fetch detail that shows an input and an output has a dim `input` row above the input and a dim `output` row above the output. A detail that shows only one of them has no label row. A diff and a file detail have no label row.
    A call whose typed or generic detail draws no lines shows its raw input and raw output as coloured JSON in its place, and a generic call with no content shows its raw output under its input. A detail that draws lines stays as it is, and its raw output stays out. Where there is no raw payload either, the call shows one line that says it has no detail.
    A text draws by its kind. Text that parses whole as JSON, in a call's content, a fetch or the raw view, draws indented and coloured as a `json` block is, with the keys of each object in the order of the source text.
    Any other text of a generic call or a fetch, a note, an error, other open steps, the question of a permission and the text of a question form draw as Markdown.
    A command's output and a search's results stay plain and exact. A command's output draws without the escape sequences and the control characters of its source, before it wraps and folds, so no row the fold keeps starts inside a sequence. A sequence goes as ECMA-48 bounds it: a CSI sequence to its final byte, and a control string (DCS, OSC, SOS, PM, APC), in its 7-bit or its 8-bit form, to BEL, `ESC \` or `ST`.
    An output keeps its last 12 lines. A diff, a file and raw JSON keep their first 24 lines.
    Each fold shows a count of the lines it left out, JSON and Markdown included. A second Enter or a click on the `N more lines` row shows the step whole.
    Test: `ariadne-console::app::tests::body_clicks_select_without_closing_and_more_lines_expand`.
    A change of `detail_rev` reads the detail again.
    A host that cannot read the detail shows the text of the step and the reason.
    Any other open step shows its whole text under its row.
52. In the transcript zone, `r` shows the raw input and the raw output of the tool call at the cursor, as indented, coloured JSON, with the keys in the order of the source text. The permission answer and its deciders show under it as in the detail.
    The console reads them with `raw=true`. A second `r` shows the detail again.
53. A strip of links opens the subagents of the session. It replaces the tab bar. It is the first row of the area above the input, so the plan line (rule 54) follows it, then the input. Permissions and questions stay in the transcript (rule 48), and the top row of the screen belongs to the transcript. It links `main` first, then each subagent that runs now and each subagent of the newest turn, in start order.
    The strip shows at every width where the session has a subagent.
    Where no subagent qualifies, the strip links `main` and the newest subagent, so a subagent stays in reach. A session with no subagent shows no strip, and the transcript uses the row.
    Test: `ariadne-console::app::tests::the_strip_and_plan_stay_below_the_permission_and_above_the_input`.
    A link shows the state mark of the subagent and its title. The open subagent stays in the strip even when it does not qualify. The open tab, `main` included, is in brackets and reversed, so it is clear without colour.
    A narrow strip cuts the titles to four columns and keeps the marks. Then it shows the links round the open tab, with `‹` and `›` where links are past an edge.
    From five columns, the open tab cuts its own title further, so its brackets, its state mark and the edge marks fit whole.
    In `main`, a subagent is one summary row: the state mark, the subagent icon `↳`, the name, the step count and the time. It does not open in place.
    Enter or a click on a summary row opens the tab of that subagent.
    A subagent tab shows its task, then its steps with the rows of an open turn (rules 42, 51 and 59). Its steps do not name their lane.
    The console reads them with `subagent=<id>` (040, rule 44). While the turn runs, the live steps of its lane join them.
    A click on a link opens its tab. An older subagent stays reachable from its summary row in `main`.
    Ctrl-N moves to the next tab and Ctrl-P to the tab before; the ends wrap. Esc in a subagent tab returns to `main`. Tab still moves between the zones.
    Each tab keeps its own view, as rule 46 holds it, and its cursor row. The input sends to the session from every tab.
54. While a plan of entries has an entry that is not completed, or a `markdown` plan has text, one plan line shows above the input.
    The plan line and its Ctrl-T view show at every width where the plan is open.
    The line of an entries plan has the count of the completed entries and the entry in progress, else the next one.
    The line of a `markdown` plan has no count: it has the first line of the text, without its heading marks.
    Ctrl-T, or a click on the line, opens it to the checklist, or for a `markdown` plan to its text, and closes it again.
    A checklist taller than its room shows a part of its entries and a row with the counts above and below.
    A later version of a plan replaces its line and its view. A removed plan shows nowhere.
    The wheel over the open checklist scrolls it. One notch moves three lines at most, and no more than the checklist shows.
    So each entry can show, also on a short terminal. The wheel elsewhere scrolls the transcript.
55. A turn shows a row for each warning note and each compaction in its `notices` field (040, rule 16), open or folded.
    The console reads them from the turn and reads no steps for them.
    Each of these rows is an item of the cursor. Enter opens it in place to its whole text.
    Where `notices_more` is above zero, one row gives the count.
    An open turn shows them also where its steps cannot be read.
    A step row of an open turn that is one of these notices does not show again.
    An info note shows only in an open turn, as a step row.
56. An answered permission is a mark in the tail of the row of its call (rule 59).
    An allow that `auto` or a learned permission gave shows no mark. An allow by the AI or by the user shows a dim mark. A rejection shows a red mark.
    The permission has no row of its own where the row of its call shows.
    Pending permissions use the inline block of rule 48; the answered mark replaces that picker.
    Test: `ariadne-console::app::tests::an_answered_permission_is_a_mark_on_the_row_of_its_call`.
57. Two status rows under the input box replace the status row and the footer. They show at every width.
    Row 1 is directly under the input. It shows, in this order: the mark of the session state, the state word with the count of the running tools and the title of the newest, the clock of the running turn, the failed calls of the running turn (`2 failed`) and the count of the subagents that run now (`2 agents running`). `? keys` is at its right edge (rule 60).
    Row 2 is under row 1. Its left side shows the seat with its step (`agent · develop`), the host, the model and the mode, in this order, with ` · ` between them. The terminal prints `on <host>`. The desktop shows the host icon (015, rule 82). The host is the host of the task of the session, and `local` for a task on this daemon and for a session with no task. Both hosts of the console read the seat and the host as they read the name of the window.
    The right side of row 2 touches the right edge. It shows the context meter, the session tokens and the cost, for example `▰▰▰▱▱▱▱▱ 42% 84k/200k · ↑1.2M 89.1% ↓45k · $1.42`. The meter is a bar of 8 cells, the share of the context window and its tokens. The session tokens are the input, the share of it that the cache served, and the output, in the format of the desktop app figure and of the CLI `usage_cell`, from `ariadne_console::usage`. The share is `0.0%` with no input. The cost is the `usage.cost_usd` of the session (012), not the total that the agent reports. `ariadne_console::usage::cost` spells it (014 rule 68), as `~$1.42 est.` for an estimate. An empty cost shows no fact.
    At least two blank columns separate the two sides of row 2.
    The context share and its bar show in the warning colour from 80% and in the danger colour from 95%.
    A session with no context size shows no bar and no share. Its session tokens still show. A fact that the agent does not report does not show.
    Where row 2 does not fit, it removes whole facts in this order: the session tokens, the mode, the context size `84k/200k`, the bar, the seat and step, the host, the cost, the model. Without the bar, the share shows as `ctx 42%`. The context share goes last.
    Where row 2 leaves the transcript fewer than 6 rows, or holds no fact, row 2 does not show, and the transcript keeps its row. Then row 1 also shows the model, the context share (`context 42%`) and the cost, after the count of the subagents. While row 2 shows, row 1 shows no model, context or cost.
    No row overlaps another text, cuts a wide glyph in half or goes past the right edge, at any width from 1 column up.
    The state word is one of `starting`, `idle`, `thinking`, `running <N tools · title of the newest>`, `waiting for you`, `failed` and `ended`.
    It derives `thinking` and `running <N tools · title>` from the tool calls of the running turn that have not ended, as the web status row does (015, rule 99b): `running 2 tools · Run the tests`, and `running 1 tool · Run the tests` for one. The title is the first line of the newest active tool title that the trajectory supplies. It includes a call before the live step window without a transcript page read (`the_status_row_uses_the_turn_title_for_a_call_before_the_steps_window`). The counts are the larger of the calls in the live window and the calls its runs count. The failed fact counts the failed tool calls of the running turn, and shows only where there is one. Both consoles say the same text. It shows only while `session.running_turn_id` names a turn.
    `waiting for you` shows in the warning colour, after the mark `◇`, while a permission is pending or a question is open.
    A narrow row 1 cuts the text of the tools with an ellipsis first. Then it drops whole facts, the lowest rank first: the cost, the model, the context, then `? keys` (rule 60), then the count of the subagents and the failed fact, the clock, the state word and the mark.
    The model and the context come from the session state (040). The model is the model config option of the agent. Where the agent sends none, it is the model of the session state, then the stored model of the session row.
    The title of the session shows in no row. The title of the terminal window carries the title, the seat and the step.
    The console of `ariadne attach` and the console of the daemon's terminal route show the same two rows and the same strip.
    While the console is open it sets the title of the terminal window to the name of the session, `<title> · <seat> · <step>`, and it sets the title back when the user leaves. The title is the one the listing shows: the pull request's title with its URL beside it, `Fix the lint (https://forge.test/r/pull/7)`, for a session that has a pull request the daemon can read; else the title of its task; else the title of its goal; else the title the agent gave the session.
    The rows show no key-hint string for a zone.
58. An image, an audio block, a resource without text and a resource link show as one line: `[<type>] <name>`.
    The name is the last part of the URI, else the MIME type, else the title of a link, else its name.
    A change of a shown field draws the line again, also when the text of the turn stays the same.
59. A tool step row has its state mark, then the icon of its kind from `theme::KINDS`, then its subject.
    A kind with no entry there has one fallback icon, `⋄`.
    Consecutive tool steps of kind `read` or `search` in one run fold into one group row, which shows the subject of each step, cut to the width.
    A group of one kind has the icon of that kind, and a group of both kinds has the group glyph `☰`.
    Each run groups its read and search steps inside its fold (rule 42), whatever their status.
    A step of another kind ends a group, and a group of one step is a normal row.
    The state mark of a group is running while a step in it runs, else failed if a step failed, else completed.
    Enter on a group row opens it and shows its steps as rows, and each opens its detail (rule 51).
    An edit row shows `+N -N` from its `diff_stat`, when it has one.
    A row shows the first line of the title, and the subject after it only when the title does not contain the subject.
    The tail of each row is in one column at the right edge: the permission mark (rule 56), the diff counts, then the duration.
60. The right side of row 1 shows `? keys`, which ends in the last column. It drops after the cost, the model and the context where row 1 shows them, and before the count of the subagents, the clock, the state word and the mark.
    `reconnecting` and `ctrl-c again to leave` replace the left side of row 1 while they apply, and `? keys` drops after them.
61. `?` opens an overlay that lists every key of the console, in a group for each zone: the input, its box editing, a permission, a login (rule 72), a question, the transcript, the tabs, and the keys of every zone.
    It opens in the transcript zone and in an empty input box. `?` in a box that holds text types the character.
    Ctrl-B does nothing, and the overlay does not list it.
    The first row names the close and all keyboard scroll keys. Up, Down, `j`, `k`, PgUp, PgDn, Home and End scroll the list where it is taller than the screen, so every key shows on a 60 by 24 terminal.
    The groups stand in columns where the width holds two or more: a column takes 3 columns of indent, 14 of key, the longest description and a gap of 2, and the overlay has as many columns as fit across the width, and one where fewer than two fit.
    Each group stays whole in one column with its keys under its heading, and the groups keep their order down each column, then across. The columns are as short as that order allows, so every key shows with no scroll on a 160 by 50 terminal.
    While the overlay is open the screen shows no text cursor. The cursor returns to the input box when it closes.
    The list describes messages, questions, runs and steps. It names the drag that selects text and copies it (rule 68), and it names no Shift with a drag.
    `?` or Esc closes it. The transcript position and the input text stay as they were.

62. Displayed prose hides `<<<untrusted>>>` and `<<<end untrusted>>>` and gives enclosed text a dark gray background.
    Enclosed text is never dim, so it reads on a dark terminal.
    Existing Markdown formatting stays visible where the TUI renders Markdown.
    Plain tool details (a command's output and a search's results) keep their line breaks, indentation and literal syntax.
    Inline and fenced code keep literal markers.
    An opening marker applies through the current text end until its closing marker arrives.
    Wrapping, shortened prompts and streamed redraws keep the highlight.
    The keys overlay includes a styled trust legend that identifies highlighted text as untrusted data.
    This changes presentation only; stored text, agent input, raw views, copying and exports keep their existing contracts.
63. The console takes each key, click and frame at once, also during a read and on a long transcript.
    A read of steps, a lane, a detail or the questions runs beside the loop. The loop does not wait for it.
    A read that ends is one event of the loop. A read that has ended goes before a key or a frame.
    The loop takes a frame and a terminal event in turn. A stream that sends with no pause leaves room for each key.
    The loop draws the screen one time for each event.
    The console keeps the rendered Markdown of each block by its text and its width.
    This includes a pending permission and the form of an open question.
    A draw renders the Markdown of a block again only where its text or its width changed. A new pick of an option is not a change of text.
    A read changes the view only while it is the newest read of its place.
    A detail read without raw and a raw read of the same call run side by side.
    A detail read of an older revision changes nothing. A read without raw keeps the raw input and output of its revision.
    After a reconnect, a read of a run, a lane or the questions that started before it changes nothing.
    A failed read still shows its error. The daemon terminal route draws the same console.
    Tests: `ariadne-console::app::tests::a_key_and_a_click_take_effect_while_a_read_is_under_way`,
    `::keys_take_effect_while_the_stream_sends_updates_with_no_pause`,
    `::a_draw_renders_the_markdown_of_a_changed_block_only`,
    `::a_draw_renders_no_markdown_again_for_an_unchanged_permission_or_a_new_pick`,
    `::a_draw_renders_no_markdown_again_for_an_unchanged_form_or_a_new_pick`,
    `::the_loop_draws_the_screen_one_time_for_each_event`,
    `::a_read_that_ends_after_a_reconnect_leaves_the_new_view_as_it_is`,
    `::a_detail_read_that_ends_after_the_raw_read_keeps_the_raw_view`,
    `::a_detail_read_of_an_older_revision_that_ends_last_changes_nothing`,
    `::question_reads_retry_after_failure_and_reconnect`,
    `::a_host_that_reads_no_detail_shows_the_step_text_and_the_reason`,
    `crates/ariadne-daemon/tests/it/acp_terminal.rs::a_click_message_opens_and_closes_the_run_under_it`,
    `::a_body_click_keeps_the_daemon_terminal_step_open`.

64. Removed: the console has no sidebar. The status rows of rule 57 show its facts, and the strip (rule 53) and the plan line (rule 54) show at every width.
    Tests: `ariadne-console::app::tests::two_status_rows_under_the_input_show_the_state_then_the_session_and_no_sidebar`,
    `::ctrl_b_does_nothing_and_the_key_list_does_not_name_it`,
    `::the_strip_and_the_plan_line_show_at_every_width`.
65. The prose of a message wraps at 100 columns at most, also on a wider transcript.
    Test: `ariadne-console::app::tests::prose_wraps_at_a_hundred_columns_on_a_wide_terminal`.
66. The palette has six roles, each one of the sixteen colours of the terminal, so a light and a dark theme both read: the accent (magenta) for focus, the selection and the user's own voice; work in progress (cyan); success (green); a decision or a limit (yellow); a failure (red); and dim for routine metadata. A colour is always next to a glyph or a word that says the same thing.
    The design, the research behind it and its known gaps are in `crates/ariadne-console/DESIGN.md`.
    Tests: `ariadne-console::theme::tests::one_glyph_has_one_meaning_over_the_whole_transcript`,
    `ariadne-console::app::tests::the_box_with_the_keys_has_the_accent_on_its_top_rule_and_its_prompt`,
    `::a_new_permission_starts_on_the_option_that_allows_once_and_tags_lasting_answers`,
    `::a_lasting_option_whose_label_fills_its_row_keeps_its_whole_tag_inside_the_width`,
    `::a_permission_whose_every_option_lasts_starts_with_no_pick_and_enter_sends_nothing`,
    `::a_short_permission_bar_keeps_the_call_when_a_lasting_tag_wraps`,
    `::enter_answers_no_permission_whose_call_and_pick_the_bar_cannot_show`,
    `::a_narrow_permission_picker_keeps_the_lasting_tag_inside_the_width`,
    `::the_recommended_tag_of_the_picker_follows_its_label_where_it_fits`,
    `::an_empty_transcript_says_what_the_box_does_and_where_the_keys_are`.
67. A Markdown link and a bare URL in the transcript draw underlined, in prose, in a table cell, in plain text such as a prompt, and in the output of a command, and each one is an OSC 8 hyperlink on the crossterm backend of `ariadne attach` and on the ANSI backend of the daemon terminal route.
    A Markdown link links its text and its destination to the destination. A bare URL starts with `https://` or `http://` at the start of a word, and ends at a space or a control character. A stop, a comma and a closing bracket that opened before it are not part of it.
    A target that holds a control character or a space is no link: its text stays underlined, and the console writes no OSC 8 sequence for it.
    Each cell of a link keeps the width of its text, so the wrap and the layout do not move. The backend writes the links of the cells it draws: each contiguous set of drawn cells of one link, on one row, writes its target once, opening before the first cell and closing after the last. A cell that a redraw touches alone is a whole link, and a cell that it skips leaves no link open. A bare URL that the Markdown parser splits at an entity, as `&amp;`, keeps its whole target.
    A link and the text that touches it with no space between, such as the stop that ends a sentence, wrap as one word.
    A URL that wraps over two or more rows is one link on each row, with the whole URL as its target.
    The console handles no click on a link: a click on it acts as a click on its text (rule 46). The console opens no link itself.
    Tests: `ariadne-console::app::tests::a_markdown_link_and_a_bare_url_are_underlined_osc_8_links_on_both_backends`,
    `::a_url_that_wraps_is_one_link_on_each_row_to_the_whole_url`,
    `::a_click_on_a_link_selects_its_message_as_a_click_on_its_text_does`,
    `::a_url_in_command_output_is_a_link`,
    `::a_link_whose_target_has_a_control_character_writes_no_osc_8_target`,
    `ariadne-console::link::tests::a_bare_url_ends_where_its_sentence_does`,
    `::a_target_with_a_control_character_or_a_space_is_no_link`,
    `ariadne-console::markdown::tests::a_url_that_ends_a_sentence_wraps_with_its_stop`,
    `::a_link_in_a_table_cell_keeps_its_target`.
68. A left drag in the transcript selects its text and shows the selection reversed. The release puts the selected text on the clipboard through `Host::copy`, which the CLI sends with OSC 52.
    In the copy, rows that the wrap split join into one line: prose, plain text, the output and the command of a tool call, and the answer of a permission. Each row loses its trailing spaces, and a row that starts a line keeps no blank columns left of the column where the selection started. The copy holds no escape code, also where the selection covers a link, and no escape sequence that the source text holds, also where the sequence goes on over the rows of a wrap and the selection starts in one of them. The first row after the count of a folded output does not join the count, and a fold keeps no part of an escape sequence that it cut. A space after a long word whose last part fills its row stays in the copy, also where the next word is wider than a row, so the two words stay apart. The cells of a table do not join.
    A selection that starts or ends inside a wide character holds the whole character, in the highlight and in the copy. A transcript that wraps anew, at another width, before the release cancels the selection, and the release copies nothing.
    A drag at the top or the bottom row of the transcript scrolls it one line.
    A click on the transcript acts at the release, where no drag came between the press and the release, as rule 46 says, and copies nothing. So a drag that starts on a head opens and closes nothing, and a drag that starts on a summary row of a subagent opens no tab. A new click or a key clears the selection.
    The daemon terminal route has no drag message, so it selects no text (rule 17). Its client selects text itself.
    The input box and the status rows have no selection.
    Tests: `ariadne-console::app::tests::a_drag_selects_the_text_reversed_and_the_release_copies_it_through_the_host`,
    `::a_click_with_no_drag_copies_nothing_and_a_click_or_a_key_clears_a_selection`,
    `::a_drag_at_the_top_or_the_bottom_edge_scrolls_the_transcript`,
    `::a_selection_across_wrapped_command_output_joins_its_rows_and_drops_escapes`,
    `::a_drag_that_starts_on_a_head_toggles_nothing_and_copies_the_rows_it_covers`,
    `::a_drag_that_starts_on_a_subagent_row_opens_no_tab`,
    `::a_copy_reads_an_escape_sequence_of_the_source_over_the_rows_it_wraps`,
    `::a_copy_from_the_count_of_a_folded_output_does_not_join_the_count_to_it`,
    `::a_fold_of_command_output_keeps_no_part_of_an_escape_sequence_it_cut`,
    `::a_copy_keeps_the_space_after_a_long_word_that_fills_its_row`,
    `::a_copy_keeps_the_space_between_two_words_that_each_fill_more_than_a_row`,
    `::a_device_control_string_in_command_output_draws_and_copies_nothing`,
    `ariadne-console::wrap::tests::a_space_that_a_full_row_drops_still_joins_the_next_row`,
    `::a_dropped_space_waits_for_the_cut_of_a_long_next_word`,
    `::every_control_string_goes_to_its_terminator`,
    `crates/ariadne-daemon/tests/it/acp_terminal.rs::a_click_message_opens_and_closes_the_run_under_it`.
69. An `explainer` session belongs to one explanation of a task or a pull request (044). It runs once.
    A resume and a model switch of it are refused.
70. In a subagent tab of the terminal console, `ctrl-x` cancels that subagent's turn (rule 36) and leaves the session's own turn as it is.
    It does nothing where the subagent has ended, or does not permit cancel, and in `main`.
    The `?` list shows the `ctrl-x` row only in a subagent tab whose subagent runs and permits cancel.
    `esc` keeps its meaning: in `main` it cancels the running turn, and in a subagent tab it goes back to `main`.
    Proof: `ariadne-console::app::tests::ctrl_x_in_a_subagent_tab_cancels_that_subagent_only`, `::ctrl_x_in_a_subagent_tab_sends_nothing_when_it_does_not_permit_cancel`, `::ctrl_x_on_main_cancels_no_subagent_and_escape_still_cancels_the_turn`, `::ctrl_x_sends_nothing_for_a_subagent_that_has_ended_though_it_permits_cancel`, `::help_lists_ctrl_x_only_in_a_subagent_tab_whose_subagent_permits_cancel`.
    The daemon terminal console sends the same cancel: `crates/ariadne-daemon/tests/it/acp_terminal.rs::ctrl_x_in_a_subagent_tab_cancels_that_subagent_over_the_terminal`.
71. `Ctrl-G` opens a picker of the mode and the config options of the session
    (021, rule 27), over the screen.
    - It lists the mode first, then each option that has values, each with
      its current value. The mode takes its values from the option of
      category `mode`, else from the ACP session modes. A boolean option
      takes the values On and Off.
    - `↑↓` and `j k` move. Enter opens the values of a setting, and Enter on a
      value chooses it and closes the picker. Escape goes back, then closes.
    - A row above the input shows each pending choice, and each refused one
      with its reason and the value that stays. Escape puts a refused one away.
    - A value shows as current when the agent confirms it.
72. While the session state holds a `login` (021 rule 26), the console shows the login view at the end of the transcript, in `main` and in a subagent tab.
    Its top rule has the mark `◇` and the label `login`. Under it: `The agent needs you to log in.`, then the reason of the newest `session.login_required` event since the last `session.login_resolved`.
    The console reads the reason from `GET /v1/events` (012) about each second while the view shows.
    Each terminal method shows its name, its description, the host of the session and its whole command. No key and no click runs it.
    The numbered options are the last rows: each agent method, then `Retry`. The first option is picked at the start.
    While the input box is empty, Up, Down and a number pick an option, and Enter starts it. A click on an option starts it.
    With text in the box, the keys keep their input meaning. A pending permission or a question takes its keys first.
    A key acts only while the picked option is in view. Else the key only returns the transcript to its end.
    An agent method sends `POST /v1/sessions/{id}/console/login` with its `method_id`. `Retry` sends a null `method_id`.
    After the daemon accepts a request, the view says `the login request is sent` until a newer report comes.
    A refused request keeps the notice of an earlier one.
    A failed login shows the new reason, and a refused request shows its error as a notice. The methods stay on the screen.
    The view closes when the session state has no login.
    The CLI console and the daemon terminal console both show it.
    Proof:
    - The methods, the host and the command: `ariadne-console::app::tests::a_session_that_waits_for_a_login_shows_the_methods_of_the_agent`.
    - A pick of an agent method: `::a_pick_of_an_agent_method_sends_the_login_request_for_it`, `::a_click_on_an_agent_method_sends_the_login_request_for_it`.
    - A terminal method is no option: `::a_terminal_method_is_no_option_and_no_key_starts_it`.
    - The retry: `::retry_sends_the_login_request_with_no_method`.
    - Typed text: `::enter_with_typed_text_sends_the_prompt_and_starts_no_login`.
    - A key out of view: `::a_key_acts_on_no_login_option_out_of_view`, `::the_new_lines_sign_over_the_picked_login_option_stops_its_key`.
    - Fewer methods: `::enter_starts_the_shown_option_after_the_methods_shrink`.
    - A question first: `::enter_on_a_question_still_read_starts_no_login`, `::an_open_question_takes_its_digits_during_a_login`.
    - A resolved login: `::a_login_report_from_before_a_resolved_login_is_not_current`.
    - The notice: `::a_login_before_the_first_report_keeps_the_sent_notice`, `::a_refused_second_login_keeps_the_sent_notice`, `::a_failure_read_by_a_poll_under_way_ends_the_sent_notice`.
    - A failure: `::a_failed_login_shows_the_reason_and_keeps_the_methods`, `::a_refused_login_shows_the_reason_and_keeps_the_methods`.
    - The close: `::the_login_view_closes_when_the_session_state_has_no_login`.
    - The hosts: `ariadne-cli::commands::console::app::tests::the_host_posts_the_login_and_reads_its_newest_report`, `crates/ariadne-daemon/tests/it/acp_terminal.rs::the_terminal_logs_the_agent_in_with_the_picked_method`.
73. Enter during a turn queues the prompt. Ctrl-S sends it now, with `delivery: "now"` (rule 12), from both zones.
    With an empty input box, and no permission or question waiting, Ctrl-S sends the first queued message now (rule 74). With no queued message, it sends no input and cancels no turn.
    Ctrl-S does all that Enter does in the input zone. A pending permission and an open question take it as they take Enter. The login view of rule 72 is the exception: Ctrl-S starts no login.
    Between turns it sends as Enter does.
    While a turn runs, the bottom rule of the input box names the action at its right end: `ctrl-s steer` where the `send_now` of the session is `steer`, else `ctrl-s interrupt and send`.
    The hint does not show between turns, while the stream is down, or while a permission or a question waits. A rule with no room for the whole hint shows none of it.
    A `message` step with the `source` `console` (040 rule 15) draws as a user message at its place in the turn. Its pending prompt then shows no more.
    The key list names Ctrl-S.
74. The console lists the queued messages of the user (021 rule 31) above the input box, in order, one row each.
    The list shows at most 5 rows, then a row that names Ctrl-Q.
    Ctrl-Q gives the list the keys, and gives them back. Ctrl-Q does nothing with an empty queue.
    In the list, Up, Down, `j` and `k` select a message. Shift+Up, Shift+Down, `K` and `J` move it.
    Enter or `e` takes it back into the input box, ahead of a draft. The message leaves the queue.
    `d`, Delete or Backspace removes it. Ctrl-S sends it now. Escape or Tab gives the keys back to the input.
    A refused change shows the reason under the transcript, and the console reads the queue again.
    The terminal of rule 15 and `ariadne attach` have the same keys.
75. `ariadne attach` adds images and files to the draft. The terminal of rule 15 adds none: there `@`, a paste and Ctrl-V act as in a plain box.
    A `@` word at the cursor opens a list of the paths of the files route (rule 12b), with the text after `@` as the query.
    The list stays closed while a permission or a question waits, and Ctrl-V then does nothing.
    The list shows only the paths of the query in the box. Before they come, Enter sends the box.
    Up and Down select a path. Escape closes the list until the cursor leaves the `@` word or its `@` goes.
    Enter attaches the path as a file and writes `@<path> ` in the box. Tab does the same for a file, and writes a directory in the box to list what it holds.
    Tab writes each space of that directory with a backslash before it, and such a space does not end the `@` word.
    A list with no path says `no matching path`, and Enter then sends the box.
    A paste that is only the path of a `png`, `jpg`, `jpeg`, `gif` or `webp` file attaches that image and writes no text.
    Such a path has a backslash before each space, or is quoted and starts with `/` or `~`, as a terminal writes a dragged file.
    Quotes count only at both ends, with no quote of that kind between them.
    Ctrl-V attaches the image whose path ends at the cursor, and takes the path out of the box.
    The console refuses an image file over 768 KiB.
    The console reads the image from the machine of the terminal. A paste that it cannot read is text, and the console shows the reason.
    Where `prompt_capabilities.image` is false, a pasted image path is text, and Ctrl-V attaches nothing. Both show `the agent of this session takes no images`.
    The key list then shows no Ctrl-V, and says that the agent takes no images.
    Each attachment of the draft has a row above the input box, `image <name>` or `file <path>`.
    Where the screen does not hold every row, a row says how many more there are, and the selected one stays in sight.
    Ctrl-R gives the rows the keys, and gives them back. Up and Down select one, and `d`, Delete or Backspace removes it. Escape or Tab gives the keys back to the input.
    A prompt with attachments needs text. Enter on attachments with no text sends nothing and says so.
    A prompt with attachments goes with its `attachments` (rule 12a). A prompt without them goes as before.
    A refused prompt goes back to the input box with its attachments, and the console shows the reason.
    A queued message that the user takes back (rule 74) brings no attachment.
76. The daemon stores each output frame of a relay (038), and marks it processed after it stores what the frame did.
    A reconnect reads the frames of a live session, so a live session keeps them all.
    The write that ends a session (`exited` or `failed`) deletes its processed frames.
    A frame that is not processed stays until it is processed. A frame processed after the end is deleted then.
    The session views and the trajectory of an ended session do not read these frames.
    At each start, the daemon deletes the processed frames that ended sessions still have, for example from an earlier version.
    This cleanup runs beside the start, in bounded batches.

## Acceptance criteria

- Rule 12a: `crates/ariadne-daemon/tests/it/attachments.rs::a_malformed_or_too_large_attachment_is_refused`;
  `::a_path_outside_the_working_directory_is_refused`;
  `::an_image_is_refused_where_the_agent_takes_none`;
  `::an_attachment_is_refused_while_a_permission_waits`.
- Rule 12b: `crates/ariadne-daemon/tests/it/attachments.rs::the_files_route_gives_the_paths_that_match_a_query`.
- Rules 12a and 12b, a far task:
  `crates/ariadne-daemon/tests/it/far_tasks/source_references.rs::source_console_attaches_the_files_of_the_worker`.
- Rule 12, `delivery`: `crates/ariadne-daemon/tests/it/send_now.rs::a_steering_agent_takes_the_message_into_its_turn`;
  `::an_agent_without_steering_is_interrupted`;
  `::a_message_sent_now_between_turns_is_a_normal_prompt`;
  `::queued_input_and_daemon_prompts_never_steer`;
  `::text_sent_now_answers_a_pending_permission`.
- Complete forms and persisted reads: `ariadne_daemon::trajectory::fold::tests::a_closed_question_keeps_the_whole_form_and_each_answer`;
  `ariadne_daemon::trajectory::fold::tests::declined_and_cancelled_forms_keep_their_schema_without_answers`;
  `ariadne_daemon::trajectory::read::tests::every_read_keeps_a_closed_form_whole` closes and reopens the store before reconstruction.
  `crates/ariadne-daemon/tests/it/trajectory.rs::a_closed_form_survives_a_daemon_trajectory_restart` checks fresh daemon HTTP state.
- Terminal forms: `ariadne_console::app::tests::a_single_form_field_does_not_repeat_the_question_message`;
  `::reopened_forms_keep_multi_select_custom_fields_and_closed_states`;
  `::an_answered_question_row_shows_the_header_before_the_answer_and_no_field_id`;
  `::an_answered_question_without_a_header_shows_its_question_text_before_the_answer`;
  `::each_field_of_an_answered_question_row_shows_its_header_with_its_answer`;
  `::a_structured_field_with_an_empty_title_shows_the_question_text_before_its_answer`;
  `::an_answered_multi_select_row_keeps_its_picks_beside_the_custom_text`;
  `::a_legacy_answer_text_row_shows_the_header_before_the_answer`;
  `::a_legacy_answer_text_row_without_a_header_shows_the_question_text_before_the_answer`;
  `::a_legacy_answer_text_row_never_shows_a_field_id`;
  `::a_subagent_lane_uses_whole_messages_questions_and_run_folds`.
- Desktop forms: `ui/src/features/sessions/trajectory/question-message.test.tsx`
  ("draws every field of a closed form from the trajectory alone", "reopens a %s form with multiple choices and its custom field");
  `ui/src/features/sessions/trajectory/step-detail.test.tsx`
  ("draws the steps and every field of a closed form of a subagent in its tab") checks a subagent form.
- Legacy hosts: `ariadne_console::app::tests::a_question_is_a_message_with_each_choice_its_recommended_tag_and_its_answer_as_a_user_message`;
  `ui/src/features/sessions/trajectory/question-message.test.tsx`
  ("draws an open question in turn order as a message with the head ◇ Question, its numbered choices and the recommended tag").

1. Launch ids are unique (`crates/ariadne-daemon/tests/it/resume.rs::every_launch_of_a_session_reports_under_a_new_id`), and stale reports cannot change later work (`events.rs::an_event_from_a_launch_the_session_has_moved_past_changes_nothing`).
2. Kill and resume keep the session row and conversation (`crates/ariadne-daemon/tests/it/acp_runtime.rs::killing_an_acp_session_kills_its_agent_process`, `::resuming_an_acp_author_replaces_the_agent_and_keeps_the_session`).
3. Resume reuses its row and falls back from a missing worktree (`crates/ariadne-daemon/tests/it/resume.rs::reviving_a_session_revives_it_in_place`, `::a_session_with_a_deleted_worktree_revives_in_the_repository_checkout`).
4. Console input and cancellation work, and the two old event routes are gone: each answers `404` and neither is in the OpenAPI document (`crates/ariadne-daemon/tests/it/acp_console.rs::posted_input_reaches_the_agent_and_queues_behind_a_running_turn`, `::cancelling_a_running_turn_ends_it_as_cancelled`, `::the_old_console_event_routes_are_gone`, `crates/ariadne-daemon/tests/it/far_tasks/source_references.rs::the_retired_console_routes_of_a_worker_session_are_not_forwarded`).
5. Rules 15 to 17: the terminal draws the full-screen console, takes keys, answers a permission, redraws on a resize, obeys the wheel and the click, and keeps the session alive when its socket closes (`crates/ariadne-daemon/tests/it/acp_terminal.rs::the_terminal_draws_the_full_screen_console_at_the_client_size`, `::typed_keys_and_enter_reach_the_stub_agent_as_a_prompt`, `::a_key_answers_a_pending_permission_question`, `::closing_the_socket_leaves_the_session_alive_and_the_session_ending_closes_it`, `::a_relaunch_keeps_the_socket_open_and_a_later_socket_too`, `::a_socket_opened_after_the_session_ended_gets_the_transcript_and_closes`, `::ctrl_c_twice_or_ctrl_d_closes_the_socket_and_the_session_stays_alive`, `::a_resize_redraws_at_the_new_size`, `::a_click_message_opens_and_closes_the_run_under_it` (the run's handle stays on the clicked row), `crates/ariadne-daemon/tests/it/acp_terminal.rs::a_wheel_message_scrolls_the_transcript`). A remote session serves the route through the forwarder (`crates/ariadne-daemon/tests/it/far_tasks/source_references.rs::source_trajectory_stream_and_terminal_connections_reach_the_worker_session`). The OpenAPI document holds the route and its messages (`crates/ariadne-daemon/tests/it/acp_terminal.rs::the_terminal_endpoint_and_its_messages_are_in_the_openapi_document`). A host that reads no stored model, no detail and no subagent steps shows the step text, the reason and no model (`ariadne-console::app::tests::a_host_that_reads_no_detail_shows_the_step_text_and_the_reason`). The terminal route reads the detail of an open tool call (`crates/ariadne-daemon/tests/it/acp_terminal.rs::an_open_tool_call_shows_its_detail_in_the_terminal`, `::an_open_mcp_call_shows_its_detail_in_the_terminal`, `::a_body_click_keeps_the_daemon_terminal_step_open`), shows its raw input and output at the `r` key (`::the_r_key_shows_the_raw_input_and_output_of_the_call_at_the_cursor`), and shows the step text and the reason where a read fails (`::a_detail_read_that_fails_shows_the_step_text_and_the_reason`).
8. Session switches preserve the required conversation behavior (`crates/ariadne-daemon/tests/it/switch.rs::a_same_agent_switch_keeps_the_row_and_conversation`, `::a_switched_agent_starts_a_new_session_briefed_on_its_column`, `::a_session_already_switched_is_not_switched_again`, `::a_pass_during_a_switch_starts_no_second_agent_on_the_seat`, `::a_pass_during_a_switch_relaunches_no_silent_orchestrator`).
17. Naming a `subagent_id` cancels that child with its own session id and leaves the session's own turn as it is, and is refused for a child that is unknown, has ended, or never advertised the capability (`crates/ariadne-daemon/tests/it/acp_console.rs::cancelling_an_announced_subagent_sends_session_cancel_with_its_own_id`, `::cancelling_an_unknown_subagent_is_refused`, `::cancelling_an_ended_subagent_is_refused`, `::cancelling_a_subagent_that_does_not_advertise_cancel_is_refused`, `ariadne-daemon::acp_subagents::tests::a_child_may_be_cancelled_only_while_running_and_advertising_it`).

20. A session place survives a store restart (`crates/ariadne-store/tests/session_place.rs::the_session_place_survives_a_store_restart`).
21. A question draws its fields inside its transcript message with the option text as written, the keys answer it field by field, Esc declines it, a form with no fields is accepted, text typed on a choice field without a companion is a prompt, and a required field is not left empty (`ariadne-console::app::tests::an_open_question_shows_its_form_in_its_message_and_the_keys_answer_it`, `::the_keys_answer_each_field_and_the_last_enter_sends_the_content`, `::escape_declines_the_open_question`, `::enter_accepts_a_form_without_fields_with_empty_content`, `::text_typed_on_a_choice_field_is_a_prompt_and_answers_nothing`, `::a_required_field_with_no_choice_is_not_taken_empty`, `::left_and_tab_with_text_in_the_box_do_not_change_the_question`, `::a_required_question_left_unanswered_blocks_the_send_until_it_is_answered`).
22.  `ariadne session logs` draws an open question with its options as written and a closed one with its compact answer, and a followed log draws the close under it (`ariadne-console::trajectory::print::tests::a_question_prints_its_options_while_open_and_its_answer_once_closed`, `ariadne-cli::commands::transcript::tests::a_follow_prints_each_item_once_across_snapshots`).

23. Stepper acceptance: paired Claude fields and typed single/multi answers use
`ariadne-console::app::tests::a_choice_and_its_other_companion_are_one_step_and_the_typed_answer_stands_for_the_choice`.
Number fields use `ariadne-console::app::tests::a_number_field_is_one_step_and_sends_its_value`.
Number selection and question navigation use
`ariadne-console::app::tests::a_number_picks_a_choice_and_moving_between_questions_keeps_the_answers`.

Antigravity fields, in the picker and the closed row, use
`ariadne-console::app::tests::a_choice_and_its_underscore_other_field_are_one_step` and
`::an_answered_row_shows_the_underscore_other_text_in_the_line_of_its_question`.
An opened question draws the `_other` field as part of its choice question
(`ariadne-console::app::tests::an_opened_question_draws_an_underscore_other_field_in_its_choice_question`).

24. Required multi-select custom answers contain no unchecked choices
(`ariadne-console::app::tests::a_required_multi_select_answered_with_text_alone_sends_no_unchecked_choice`).

25. Rule 39: `ariadne-cli::commands::console::app::tests::the_console_takes_the_alternate_screen_and_the_mouse_and_gives_both_back`, `::the_terminal_is_given_back_when_ctrl_c_leaves_the_console_and_on_an_error`, `::the_terminal_is_given_back_when_setup_or_drive_panics`, `::terminal_restore_continues_after_a_failed_write`, `ariadne-cli::cli::tests::attach_opens_the_full_screen_console_with_no_flag`, `ariadne-cli::commands::console::terminal::tests::only_a_terminal_on_both_ends_gets_the_full_screen_console`.
26. Rule 40: `ariadne-cli::commands::console::app::tests::an_update_that_skips_a_revision_dials_the_stream_again`, `ariadne-console::app::tests::a_reconnect_shows_no_item_two_times`.
27. Rule 41: the tests named in rule 41 prove whole Markdown messages, the blank lines, the margin, the shared indent, actor marks, questions, streaming and local times.
28. Rule 42: the tests named in rule 42 prove run controls, the labels, the open detail space, reads, pagination, the closed fold and subagent lanes.
29. Rule 43: `ariadne-console::app::tests::tab_gives_the_keys_to_the_transcript_and_tab_escape_or_a_typed_character_gives_them_back`.
30. Rule 44: `ariadne-console::app::tests::enter_sends_the_prompt_and_it_shows_queued_until_a_turn_holds_it`, `::the_daemons_queue_shows_queued_to_a_console_that_did_not_send_it`, `::a_sent_prompt_that_the_daemon_queues_shows_once`, `::up_and_down_move_through_the_rows_then_through_the_prompt_history`, `::page_up_and_page_down_scroll_the_transcript_and_the_end_follows`, `::ctrl_o_opens_and_closes_the_newest_turn`, `::escape_cancels_the_running_turn`, `::a_slash_opens_the_session_commands_and_tab_completes_the_pick`.
31. Rule 45: `ariadne-console::app::tests::the_cursor_walks_turns_and_steps_with_the_arrows_and_j_and_k`, `::enter_and_right_open_the_item_and_left_closes_it_or_goes_to_its_turn`, `::home_and_end_go_to_the_first_and_the_newest_turn`, `::y_copies_the_item_at_the_cursor_to_the_clipboard`, `ariadne-cli::commands::console::app::tests::y_puts_the_text_on_the_clipboard_through_osc_52`, `::the_cursor_marks_the_block_across_the_width_and_keeps_colour`. The cursor on a changed stream and Left: `ariadne-console::app::tests::the_cursor_stays_on_its_item_as_the_stream_changes_and_goes_to_the_nearest_drawn_item`, `::left_on_a_step_with_no_run_above_it_keeps_the_cursor_on_a_drawn_item`.
32. Rule 46: `ariadne-console::app::tests::the_wheel_scrolls_in_both_zones_and_a_click_opens_or_closes_an_item`, `::page_up_and_page_down_scroll_the_transcript_and_the_end_follows`, `::after_a_block_closes_the_next_wheel_notch_or_page_key_moves_the_view_at_once`, `::a_block_opened_or_closed_keeps_its_head_row_also_while_the_view_follows`, `::an_opened_block_keeps_its_head_row_when_its_body_fits_below_it`, `::an_opened_block_moves_up_to_show_its_body_and_stops_with_its_head_row_first`, `::an_opened_step_shows_its_detail_by_each_way_to_open_it`, `::a_click_on_the_more_lines_row_moves_the_view_up_to_show_the_whole_detail`, `::the_sign_of_new_lines_does_not_hide_the_last_row_of_an_opened_body`, `::a_fitting_body_that_arrives_after_the_open_keeps_the_head_row`, `::a_body_that_arrives_after_the_reader_moved_the_view_does_not_move_it`, `::a_block_the_reader_closes_keeps_its_head_row`, `::end_from_the_empty_input_box_drops_a_pending_open_while_the_steps_load`, `::a_read_of_older_steps_keeps_the_top_item_of_the_view_in_place`, `::a_step_that_moves_into_a_closed_run_above_the_view_keeps_the_view_in_place`, `::a_sign_shows_new_lines_below_the_view_and_end_or_a_click_on_it_returns_to_them`, `::the_cursor_stays_above_the_new_lines_sign_as_down_moves_it`. The daemon terminal route: `crates/ariadne-daemon/tests/it/acp_terminal.rs::a_click_message_opens_and_closes_the_run_under_it`,
    `::a_body_click_keeps_the_daemon_terminal_step_open`.
33. Rule 47: `ariadne-console::app::tests::a_resize_draws_the_whole_screen_again_and_loses_no_line`, `::the_screen_on_an_ansi_terminal_reads_back_as_the_test_backend_draws_it`, `::a_resize_keeps_the_top_item_of_the_view_at_the_top`, `::the_transcript_has_a_margin_of_one_column_on_each_side`.
34. Rule 48: `ariadne-console::app::tests::a_pending_permission_shows_under_its_call_and_enter_sends_the_picked_option`, `::an_open_question_shows_its_form_in_its_message_and_the_keys_answer_it`, `::escape_declines_the_open_question`, `::question_reads_retry_after_failure_and_reconnect`, `::the_selected_permission_option_stays_visible_after_resize_and_answers`, `::the_active_question_and_choice_stay_visible_after_resize_and_answer`, `::a_short_screen_keeps_the_selected_choice_in_the_transcript`, `::a_permission_whose_every_option_lasts_starts_with_no_pick_and_enter_sends_nothing`, `::a_short_permission_bar_keeps_the_call_when_a_lasting_tag_wraps`, `::enter_answers_no_permission_whose_call_and_pick_the_bar_cannot_show`, `::a_narrow_permission_picker_keeps_the_lasting_tag_inside_the_width`, `::a_form_of_several_questions_shows_the_position_and_title_in_the_live_picker`, `::a_question_whose_form_is_still_read_shows_the_rule_and_a_reading_line`, `::a_text_field_shows_where_to_type_in_the_live_picker`. A click on an option: `::a_click_on_a_permission_option_answers_with_that_option`, `::a_click_on_an_option_while_two_permissions_wait_picks_it_and_sends_nothing`, `::a_click_on_an_option_of_a_permission_with_its_call_offscreen_scrolls_it_back_first`, `::a_click_on_a_single_choice_answers_the_question`, `::a_click_on_a_choice_of_a_form_answers_checks_and_picks_as_its_keys_do`, `::a_click_on_a_choice_with_text_in_the_box_only_picks_it`, `::a_click_on_the_live_question_answers_it_while_a_permission_waits`.
35. Rule 49: `ariadne-cli::commands::console::app::tests::prompt_history_reaches_past_the_trajectory_page`, `ariadne-console::app::history::tests::the_history_reaches_back_through_the_older_pages_oldest_first`, `::a_page_that_cannot_be_read_ends_the_reach_with_what_it_has`, `ariadne-console::app::tests::a_slash_opens_the_session_commands_and_tab_completes_the_pick`, `::enter_sends_the_prompt_and_it_shows_queued_until_a_turn_holds_it`, `::a_refused_prompt_is_said_under_the_transcript_and_is_no_longer_queued`, `::one_ctrl_c_keeps_the_console_and_the_second_leaves_it`, `::up_and_down_move_through_the_rows_then_through_the_prompt_history`.
36. Rule 50: `ariadne-console::app::tests::the_farewell_prints_at_most_twenty_folded_turns_and_a_hint_to_the_log`, `::a_session_that_has_ended_leaves_after_its_snapshot`, `ariadne-cli::commands::console::app::tests::the_console_closing_says_whether_the_session_still_runs`.
37. Rule 51: `ariadne-console::app::tests::an_open_command_a_signal_ended_says_so_and_that_its_output_was_cut`, `::an_open_edit_that_ran_in_a_terminal_shows_its_diff_and_its_terminal`, `::generic_and_fetch_text_that_parses_whole_as_json_draws_indented_and_coloured`, `::an_open_generic_call_shows_its_input_as_coloured_json_above_its_output`, `::command_output_that_is_json_stays_plain_and_exact`, `::a_note_draws_as_markdown`, `::the_permission_question_draws_as_markdown`, `::the_text_of_a_question_form_draws_as_markdown`, `ariadne-console::app::tests::an_open_command_shows_the_command_and_its_output_folded_then_whole`, `::an_open_edit_shows_its_change_as_a_coloured_diff`, `::an_open_read_shows_the_file_in_its_language`, `::enter_and_right_open_the_item_and_left_closes_it_or_goes_to_its_turn`, `ariadne-cli::commands::console::app::tests::the_host_reads_a_detail_and_the_steps_of_a_subagent_from_their_routes`, `ariadne-client::tests::a_step_detail_sends_its_route_and_reads_the_typed_detail`, `::an_open_command_shows_the_command_only_when_its_row_cut_it`, `::an_open_command_shows_the_command_when_its_multiline_title_lost_lines_to_its_row`, `::an_unrelated_second_title_line_does_not_make_the_detail_repeat_a_whole_command`, `::a_call_whose_detail_failed_still_shows_its_permission_answer_and_deciders`, `::the_open_detail_of_a_call_shows_its_permission_answer_and_each_decider`, `::the_raw_view_of_a_call_still_shows_its_permission_answer_and_deciders`, `::the_raw_view_draws_its_json_coloured`, `::a_call_whose_output_is_only_in_its_raw_output_shows_it_when_opened`, `::a_read_search_or_fetch_with_no_fields_shows_its_raw_payload_not_a_blank`, `::an_open_command_with_nothing_but_its_command_shows_its_raw_payload`, `::a_typed_detail_with_content_keeps_the_raw_output_out`, `::an_open_call_with_no_raw_payload_either_says_it_has_no_detail`, `::a_detail_with_an_input_and_an_output_labels_each_of_them`, `::a_detail_with_only_an_output_has_no_label`, `::a_fold_of_command_output_keeps_no_part_of_an_escape_sequence_it_cut`, `::a_device_control_string_in_command_output_draws_and_copies_nothing`, `ariadne-console::wrap::tests::every_control_string_goes_to_its_terminator`
38. Rule 52: `ariadne-console::app::tests::r_shows_the_raw_input_and_output_of_the_call_at_the_cursor`, `::the_raw_view_of_a_call_still_shows_its_permission_answer_and_deciders`, `::the_raw_view_draws_its_json_coloured`, `::the_input_of_a_generic_call_and_the_raw_view_keep_the_key_order_of_the_source`.
39. Rule 53, the strip: `ariadne-console::app::tests::the_row_above_the_input_is_a_strip_of_the_subagents_in_start_order_and_main_joins_it_in_a_tab`, `::the_strip_links_each_running_subagent_and_each_subagent_of_the_newest_turn`, `::the_strip_keeps_main_and_the_newest_subagent_while_none_runs_or_belongs_to_the_newest_turn`, `::an_open_older_subagent_shows_in_the_strip_after_a_main_link`, `::a_click_on_a_link_of_the_strip_changes_the_tab`, `::the_strip_and_plan_stay_below_the_permission_and_above_the_input`, `::the_strip_and_plan_stay_below_the_question_message_and_above_the_input`, `::a_short_screen_keeps_the_strip_with_the_input_and_the_status_row`, `::a_session_with_no_subagent_shows_no_tab_bar_and_the_transcript_uses_the_row`, `::a_narrow_bar_cuts_the_names_keeps_the_marks_and_marks_tabs_off_the_screen`, `::from_five_columns_the_active_tab_its_mark_and_the_edge_marks_fit_whole`, `::the_strip_and_the_plan_line_show_at_every_width`.
    The summary row and the tab: `::a_subagent_in_main_is_one_summary_row_that_does_not_open_in_place`, `::enter_on_a_summary_row_opens_the_tab_of_its_subagent_with_the_rows_of_main`, `::a_click_on_a_summary_row_opens_the_tab_of_its_subagent`, `::a_shown_subagent_tab_is_read_again_when_its_turn_completes`, `ariadne-cli::commands::console::app::tests::the_host_reads_a_detail_and_the_steps_of_a_subagent_from_their_routes`.
    The keys, the places and the input: `ariadne-console::app::tests::ctrl_n_and_ctrl_p_move_between_tabs_and_escape_returns_to_main`, `::each_tab_keeps_its_own_scroll_position_and_cursor_row`, `::the_input_sends_to_the_session_from_a_subagent_tab`.
40. Rule 54: `ariadne-console::app::tests::a_plan_with_an_open_entry_shows_one_line_above_the_input_that_opens_to_the_checklist`, `::a_markdown_plan_shows_one_line_above_the_input_that_opens_to_its_text`, `::a_later_markdown_plan_replaces_the_earlier_one_and_a_removed_one_leaves`, `::an_open_markdown_plan_renders_no_markdown_again_for_an_unchanged_draw`, `::a_markdown_plan_title_skips_its_trust_delimiters_and_an_empty_title_has_no_separator`, `::every_entry_of_a_checklist_taller_than_its_room_is_reached_with_the_wheel`, `::the_wheel_reaches_every_entry_of_a_plan_on_a_short_terminal`, `::the_strip_and_the_plan_line_show_at_every_width`.
41. Rule 55: `ariadne-console::app::tests::warnings_and_compactions_show_in_their_turn_from_its_notices_without_a_step_read`, `::an_open_turn_shows_its_notices_and_their_count_once_whether_its_steps_read_or_not`, `::a_notice_is_an_item_the_cursor_reaches_and_it_opens_in_place_to_its_whole_text`, `::an_info_note_shows_in_the_open_turn_and_not_in_the_folded_one`.
42. Rule 56: `ariadne-console::app::tests::an_answered_permission_is_a_mark_on_the_row_of_its_call`, `::the_open_detail_of_a_call_shows_its_permission_answer_and_each_decider`, `::a_learn_mode_rejection_with_an_id_of_the_agent_is_still_a_red_mark`, `::an_ask_mode_rejection_whose_option_shares_a_name_is_still_a_red_mark`.
43. Rule 57: `ariadne-console::app::tests::row_2_shows_the_cost_of_the_session_and_nothing_for_an_empty_one`, `ariadne-console::usage::tests::a_cost_is_spelled_the_way_the_web_spells_it`, `::an_estimated_cost_carries_a_mark`, `ariadne-console::app::tests::two_status_rows_under_the_input_show_the_state_then_the_session_and_no_sidebar`, `::the_two_status_rows_are_the_only_rows_under_the_input_and_show_no_other_fact`, `::the_keys_hint_ends_in_the_last_column_of_row_1`, `::row_2_drops_its_facts_in_order_and_the_context_share_goes_last`, `::at_every_width_the_two_rows_keep_each_fact_whole_inside_the_edge_and_apart` (every width from 1 to 200 columns), `::row_2_shows_only_where_the_transcript_keeps_six_rows_and_row_1_then_shows_the_session` (every height from 1 to 30 rows), `::row_1_alone_drops_the_cost_the_model_and_the_context_in_the_order_of_rule_57`, `::row_2_of_a_session_with_no_context_size_shows_its_tokens_and_no_share`, `::the_share_and_the_bar_of_row_2_show_the_warning_colour_from_80_percent_and_danger_from_95`, `::the_status_row_says_the_state_of_the_session_in_one_word`, `::the_status_row_shows_thinking_or_the_running_tool_and_the_clock_of_the_running_turn` (the count of the running tools, the title of the newest, and the failed fact), `::the_status_row_counts_the_calls_of_the_whole_turn_also_those_before_its_steps`, `::the_status_row_shows_waiting_for_you_in_the_warning_colour_while_a_question_is_open`, `::the_status_row_shows_waiting_for_you_while_a_permission_is_pending`, `::the_status_row_shows_the_context_in_the_warning_colour_from_80_percent_and_danger_from_95`, `::a_narrow_status_row_cuts_the_tool_title_first_then_drops_the_cost_the_model_the_context_and_the_keys`, `::a_narrow_status_row_drops_whole_facts_in_rank_order_and_the_keys_hint_after_the_context`, `::the_status_row_counts_the_subagents_that_run_and_drops_them_after_the_hint`, `::the_transcript_takes_the_row_that_a_second_status_row_used`, `::a_short_screen_keeps_the_status_row`, `::the_status_row_names_the_stored_model_where_the_agent_sends_no_model_option`, `::a_session_is_named_by_its_title_and_its_seat_with_the_step`, `ariadne-console::usage::tests::a_token_count_is_spelled_the_way_the_web_spells_it`, `::the_cached_share_is_a_percent_to_one_decimal_between_zero_and_a_hundred`, `::a_spend_reads_as_its_input_with_the_cached_share_and_its_output`, `ariadne-cli::commands::console::app::tests::the_session_is_named_by_its_task_title_seat_and_step`, `::a_pull_request_session_is_named_with_its_url_and_a_lost_task_falls_back_to_its_goal`, `::the_window_is_titled_with_the_session_name_and_the_title_is_put_back`, `::the_stored_model_is_read_from_the_session_row`, `::the_host_of_the_session_is_the_host_of_its_task`, `crates/ariadne-daemon/tests/it/acp_terminal.rs::the_terminal_shows_two_status_rows_and_names_the_window_with_the_session_name` (the terminal route shows the same two rows, with the seat, the host and the stored model), `::the_terminal_draws_the_full_screen_console_at_the_client_size`, `::a_resize_redraws_at_the_new_size`, `ariadne-console::app::tests::tab_gives_the_keys_to_the_transcript_and_tab_escape_or_a_typed_character_gives_them_back`, `crates/ariadne-daemon/tests/it/acp_terminal.rs::a_wheel_message_scrolls_the_transcript`.
44. Rule 58: `ariadne-console::app::tests::an_image_audio_resource_and_link_show_as_one_line_with_type_and_name`, `::a_changed_image_name_or_link_title_draws_again_while_the_text_stays`.
45. Rule 59: `ariadne-console::app::tests::a_row_whose_subject_has_no_room_keeps_its_whole_tail`, `::a_tool_row_starts_with_its_state_mark_and_the_icon_of_its_kind_and_prints_no_kind_word`, `::a_kind_with_no_icon_shows_the_fallback_icon`, `::consecutive_read_and_search_steps_show_as_one_group_row_of_their_subjects`, `::a_group_row_cuts_its_subjects_to_the_width`, `::a_group_is_running_while_a_step_runs_failed_if_one_failed_and_completed_otherwise`, `::enter_on_a_group_row_opens_its_steps_as_rows_that_open_their_detail`, `::an_edit_row_shows_its_subject_and_the_lines_it_added_and_removed`, `::a_group_of_one_kind_has_the_icon_of_that_kind`. Run folds: `::a_segment_run_folds_every_step_and_opens_to_all_of_them`.
46. Rule 60: `ariadne-console::app::tests::a_narrow_status_row_drops_whole_facts_in_rank_order_and_the_keys_hint_after_the_context`, `::reconnecting_and_the_leave_hint_replace_the_left_side_of_the_row_while_they_apply`, `::one_ctrl_c_keeps_the_console_and_the_second_leaves_it`.
47. Rule 61: `ariadne-console::app::tests::a_question_mark_opens_an_overlay_of_every_key_in_groups_by_zone`, `::a_question_mark_in_a_non_empty_input_types_the_character`, `::a_question_mark_or_escape_closes_the_overlay_and_the_screen_stays_as_it_was`, `::the_question_mark_opens_the_overlay_from_the_transcript_zone_too`, `::every_key_of_the_overlay_is_reached_by_scrolling_in_a_60_by_24_terminal`, `::a_wide_overlay_shows_its_groups_whole_in_columns_with_no_scroll`, `::an_overlay_fills_every_column_the_width_holds`, `::a_narrow_overlay_shows_one_column`, `::the_overlay_hides_the_text_cursor_and_closing_it_brings_the_cursor_back`, `::the_key_list_names_scroll_keys_selection_and_current_transcript_items` (it names the drag that copies and no Shift).

48. Rule 62: `ariadne-console::markdown::tests::untrusted_prose_keeps_formatting_and_code_examples`,
    `::untrusted_regions_survive_wrapping_streaming_and_fenced_examples`,
    `::untrusted_markers_preserve_headings_lists_and_table_cells`,
    `::untrusted_tables_keep_trust_when_narrow_and_preserve_literal_unicode`,
    `::plain_highlight_preserves_tabs_blank_lines_and_wrapped_indentation`.
    TUI presentation and the legend use
    `ariadne-console::app::tests::untrusted_prompts_and_answers_show_highlights_and_a_help_legend`.
    Streaming uses `::streamed_untrusted_answers_keep_the_highlight_until_the_close_arrives`.
    No dim text on the highlight uses `::untrusted_text_draws_no_dim_and_reads_on_a_dark_terminal`.
    Plain details preserve line breaks, indentation and literal syntax, with highlighting:
    `::search_details_keep_plain_lines_and_syntax_while_highlighting_untrusted_text`.
    The input of a generic call keeps it: `::the_input_of_a_generic_call_keeps_the_highlight_of_untrusted_text`.
    JSON text keeps it, also where the marker is escaped, and keeps its colour around a plain `<<<`: `::json_text_with_an_escaped_marker_keeps_the_highlight_and_an_ordinary_angle_run_keeps_colour`.
    Markdown text details keep the highlight: `::generic_and_fetch_text_that_is_not_json_draws_as_markdown_with_untrusted_highlight`.
    Original copying uses `::copying_untrusted_prose_keeps_its_original_delimiters`.
    Existing raw-view and overlay tests continue to pass.

49. Rule 63: a key and a click take effect while a read is under way (`ariadne-console::app::tests::a_key_and_a_click_take_effect_while_a_read_is_under_way`) and while the stream sends with no pause (`::keys_take_effect_while_the_stream_sends_updates_with_no_pause`). A draw renders only the Markdown of a changed block (`::a_draw_renders_the_markdown_of_a_changed_block_only`), also for a permission and a question form and a new pick (`::a_draw_renders_no_markdown_again_for_an_unchanged_permission_or_a_new_pick`, `::a_draw_renders_no_markdown_again_for_an_unchanged_form_or_a_new_pick`). The loop draws one time for each event (`::the_loop_draws_the_screen_one_time_for_each_event`). A read that ends after a reconnect leaves the new view as it is (`::a_read_that_ends_after_a_reconnect_leaves_the_new_view_as_it_is`). A detail read that ends after the raw read keeps the raw view (`::a_detail_read_that_ends_after_the_raw_read_keeps_the_raw_view`). A detail read of an older revision that ends last changes nothing (`::a_detail_read_of_an_older_revision_that_ends_last_changes_nothing`). A failed read shows its error (`::question_reads_retry_after_failure_and_reconnect`, `::a_host_that_reads_no_detail_shows_the_step_text_and_the_reason`), also a raw read that fails before the typed detail ends (`::a_raw_read_that_fails_before_the_detail_read_ends_still_shows_its_error`). The daemon terminal route behaves the same (`crates/ariadne-daemon/tests/it/acp_terminal.rs::a_click_message_opens_and_closes_the_run_under_it`).
50. Rule 64, no sidebar: `ariadne-console::app::tests::two_status_rows_under_the_input_show_the_state_then_the_session_and_no_sidebar`, `::ctrl_b_does_nothing_and_the_key_list_does_not_name_it`, `::the_strip_and_the_plan_line_show_at_every_width`.
51. Rule 65: `ariadne-console::app::tests::prose_wraps_at_a_hundred_columns_on_a_wide_terminal`.
52. Rule 66: `ariadne-console::theme::tests::one_glyph_has_one_meaning_over_the_whole_transcript`, `ariadne-console::app::tests::each_actor_has_its_own_mark_and_its_colour_says_its_role`, `::the_box_with_the_keys_has_the_accent_on_its_top_rule_and_its_prompt`, `::a_new_permission_starts_on_the_option_that_allows_once_and_tags_lasting_answers`, `::a_lasting_option_whose_label_fills_its_row_keeps_its_whole_tag_inside_the_width`, `::the_recommended_tag_of_the_picker_follows_its_label_where_it_fits`, `::an_empty_transcript_says_what_the_box_does_and_where_the_keys_are`, `::a_long_prompt_shows_its_first_rows_until_it_is_opened`, `::left_folds_a_long_prompt_that_a_click_on_its_more_lines_row_showed_whole`, `::the_divider_of_a_turn_that_did_not_end_well_says_how_it_ended`, `::a_turn_that_stopped_for_a_reason_other_than_end_turn_says_why_on_its_divider`, `::a_finished_run_with_a_failure_reads_no_step_and_shows_only_its_handle`, `::a_run_of_steps_with_no_call_and_no_thought_counts_its_steps`, `::a_brief_is_one_folded_row_that_enter_opens_and_left_closes`, `::a_closed_run_hides_its_failed_call_and_the_handle_says_what_the_run_did`.
53. Rule 67: `ariadne-console::app::tests::a_markdown_link_and_a_bare_url_are_underlined_osc_8_links_on_both_backends`, `::a_long_url_writes_its_target_once_per_row_on_both_backends`, `ariadne-console::link::tests::a_cell_redrawn_alone_or_after_a_gap_is_a_whole_link`, `ariadne-console::markdown::tests::a_bare_url_with_an_entity_keeps_its_whole_target`, `ariadne-console::app::tests::a_url_that_wraps_is_one_link_on_each_row_to_the_whole_url`, `::a_url_that_wraps_is_one_link_on_each_row_to_the_whole_url`, `::a_click_on_a_link_selects_its_message_as_a_click_on_its_text_does`, `::a_url_in_command_output_is_a_link`, `::a_link_whose_target_has_a_control_character_writes_no_osc_8_target`, `ariadne-console::link::tests::a_bare_url_ends_where_its_sentence_does`, `::a_target_with_a_control_character_or_a_space_is_no_link`, `ariadne-console::markdown::tests::a_url_that_ends_a_sentence_wraps_with_its_stop`, `::a_link_in_a_table_cell_keeps_its_target`.
54. Rule 68: `ariadne-console::app::tests::a_drag_selects_the_text_reversed_and_the_release_copies_it_through_the_host`, `::a_drag_over_a_transcript_that_wrapped_anew_copies_nothing`, `::a_selection_that_starts_inside_a_wide_character_holds_the_whole_character`, `::a_click_with_no_drag_copies_nothing_and_a_click_or_a_key_clears_a_selection`, `::a_drag_at_the_top_or_the_bottom_edge_scrolls_the_transcript`, `::a_selection_across_wrapped_command_output_joins_its_rows_and_drops_escapes`, `::a_drag_that_starts_on_a_head_toggles_nothing_and_copies_the_rows_it_covers`, `::a_drag_that_starts_on_a_subagent_row_opens_no_tab`, `::a_copy_reads_an_escape_sequence_of_the_source_over_the_rows_it_wraps`, `::a_copy_from_the_count_of_a_folded_output_does_not_join_the_count_to_it`, `::a_fold_of_command_output_keeps_no_part_of_an_escape_sequence_it_cut`, `::a_copy_keeps_the_space_after_a_long_word_that_fills_its_row`, `::a_copy_keeps_the_space_between_two_words_that_each_fill_more_than_a_row`, `::a_device_control_string_in_command_output_draws_and_copies_nothing`, `ariadne-console::wrap::tests::a_space_that_a_full_row_drops_still_joins_the_next_row`, `::a_dropped_space_waits_for_the_cut_of_a_long_next_word`, `::every_control_string_goes_to_its_terminator`, `crates/ariadne-daemon/tests/it/acp_terminal.rs::a_click_message_opens_and_closes_the_run_under_it` (a click of the route is a press and a release).

50. Spec 040 rule 59 places late tools in their original run before any read.
    `ariadne-console::app::tests::an_unread_old_run_keeps_a_late_tool_by_its_place`
    also proves that a new tool enters the newest run.
    Existing run tests prove compatibility with hosts that omit `place`.

55. Rule 69: `crates/ariadne-daemon/tests/it/explanations.rs::a_session_that_dies_fails_the_explanation_and_is_not_resumed`.

57. Rule 72: the tests that the rule names.
Safe key acceptance: rules 44, 49 and 60 use `ariadne-console::app::tests::ctrl_d_keeps_typed_text_and_leaves_only_an_empty_box` and `::escape_dismisses_error_notices_and_keeps_typed_text`. Rules 45 and 61 use `::ctrl_b_does_nothing_and_the_key_list_does_not_name_it`, `::the_key_list_names_scroll_keys_selection_and_current_transcript_items`, `::every_key_of_the_overlay_is_reached_by_scrolling_in_a_60_by_24_terminal` and `::a_wide_overlay_shows_its_groups_whole_in_columns_with_no_scroll`. The question placeholder uses `::an_open_question_shows_its_form_in_its_message_and_the_keys_answer_it`.
56. Rule 71: `ariadne-console::app::tests::ctrl_g_lists_the_modes_and_sets_the_picked_one`,
    `::ctrl_g_lists_each_option_with_its_values_and_sets_the_picked_one` and
    `::an_unconfirmed_choice_shows_pending_and_a_refused_one_its_reason`.
58. Rule 73, the empty box: `ariadne-console::app::tests::ctrl_s_on_an_empty_box_sends_the_first_queued_message`, `::ctrl_s_on_an_empty_box_with_no_queued_message_sends_nothing`, `::ctrl_s_sends_no_queued_message_while_a_question_or_a_permission_waits`, `::ctrl_s_on_an_empty_box_starts_no_login`.
    Rule 73, the key: `ariadne-console::app::tests::ctrl_s_sends_the_draft_now_and_enter_queues_it`, `::ctrl_s_sends_the_draft_from_the_transcript_zone_too`, `::ctrl_s_between_turns_sends_as_enter_does`, `::ctrl_s_between_turns_adds_a_prompt_of_a_queued_text_as_enter_does`, `::a_message_sent_now_reaches_the_host_as_now_and_enter_as_queue`, `::ctrl_s_answers_a_pending_permission_as_enter_does_and_shows_no_hint`, `::ctrl_s_answers_an_open_question_as_enter_does_and_shows_no_hint`.
    The terminal route: `crates/ariadne-daemon/tests/it/acp_terminal.rs::ctrl_s_sends_the_typed_message_into_the_running_turn`.
    The hint: `ariadne-console::app::tests::the_footer_names_what_ctrl_s_does_while_a_turn_runs`, `::a_footer_with_no_room_for_the_whole_hint_shows_no_part_of_it`.
    The transcript: `::a_steered_message_shows_where_the_agent_took_it_and_is_no_longer_queued`.
    The key list: `::every_key_of_the_overlay_is_reached_by_scrolling_in_a_60_by_24_terminal`, `::a_question_mark_opens_an_overlay_of_every_key_in_groups_by_zone`.
59. Rule 74: `ariadne-console::app::tests::the_queued_messages_stand_above_the_input_box_in_order`, `::ctrl_q_gives_the_queue_the_keys_to_edit_remove_move_and_send`, `::ctrl_q_with_an_empty_queue_leaves_the_keys_in_the_box`, `::a_message_edited_from_the_queue_goes_back_to_the_box_ahead_of_the_draft`, `::a_refused_change_is_said_and_the_queue_is_read_again`, `::the_daemons_queue_shows_queued_to_a_console_that_did_not_send_it`, `::a_sent_prompt_that_the_daemon_queues_shows_once`.
60. Rule 75, `@`: `ariadne-console::app::tests::an_at_sign_lists_the_paths_of_the_working_directory`, `::a_picked_path_goes_with_the_message_as_a_file`, `::tab_on_a_directory_completes_into_it`.
    Rule 75, images: `ariadne-console::app::tests::a_pasted_or_typed_image_path_goes_with_the_message_as_an_image`, `::a_session_without_images_offers_no_image_action_and_says_why`, `ariadne-cli::commands::console::app::tests::an_image_file_is_read_as_an_image_attachment`.
    Rule 75, the draft: `ariadne-console::app::tests::the_draft_shows_each_attachment_and_one_can_be_removed`, `::a_refused_message_keeps_its_text_and_attachments`, `::enter_on_attachments_without_text_asks_for_text`, `::a_message_without_attachments_is_sent_as_before`.
    Rule 75, the list: `ariadne-console::app::tests::enter_before_the_paths_of_a_new_query_come_picks_no_path_of_the_old_one`, `::paths_that_come_after_their_word_ended_are_not_listed_for_the_next`, `::an_at_sign_typed_again_after_escape_opens_the_list_again`.
    Rule 75, pastes, keys and rows: `ariadne-console::app::tests::pasted_text_with_quotes_that_is_no_path_is_text`, `::ctrl_v_attaches_nothing_while_a_permission_waits`, `::a_short_screen_keeps_the_selected_attachment_in_sight`, `::tab_on_a_directory_with_a_space_lists_what_it_holds`.
    Rule 75, the terminal of rule 15: `ariadne-console::app::tests::a_host_that_attaches_nothing_takes_an_at_sign_and_a_path_as_text`.
61. Rule 76, the end: `crates/ariadne-store/tests/relay_outputs.rs::the_end_of_a_session_deletes_its_processed_frames_and_no_other`, `::a_session_that_stays_live_keeps_its_processed_frames`, `::an_unprocessed_frame_of_an_ended_session_stays_until_it_is_processed`, and `crates/ariadne-daemon/tests/it/acp_runtime.rs::an_ended_session_keeps_no_processed_relay_frame_and_the_same_turns`.
    Rule 76, the start: `crates/ariadne-store/tests/relay_outputs.rs::the_cleanup_deletes_the_processed_frames_of_sessions_that_ended_before` proves the deletion over more than one batch, `::the_cleanup_writes_nothing_where_ended_sessions_keep_only_unprocessed_frames` proves that a cleaned session causes no write, and `crates/ariadne-daemon/tests/it/acp_recovery.rs::a_daemon_start_deletes_the_processed_frames_of_sessions_that_ended_before` proves that a start makes it.

## Sources

- crates/ariadne-store/src/sessions.rs
- crates/ariadne-console/src/app/mod.rs
- crates/ariadne-console/src/app/draw.rs
- crates/ariadne-console/src/app/runs.rs
- crates/ariadne-console/src/app/reads.rs
- crates/ariadne-console/src/app/attach.rs
- crates/ariadne-console/src/markdown.rs
- crates/ariadne-console/src/app/detail.rs
- crates/ariadne-console/src/app/status.rs
- crates/ariadne-console/src/app/tabs.rs
- crates/ariadne-console/src/app/login.rs
- crates/ariadne-console/src/app/select.rs
- crates/ariadne-console/src/link.rs
- crates/ariadne-console/src/usage.rs
- crates/ariadne-console/src/wrap.rs
- crates/ariadne-console/src/diff.rs
- crates/ariadne-cli/src/commands/console/app.rs
- crates/ariadne-daemon/src/http/console.rs
- crates/ariadne-daemon/src/http/terminal.rs
- crates/ariadne-daemon/src/http/source_sessions.rs
- crates/ariadne-console/src/ansi.rs
- crates/ariadne-daemon/src/http/sessions.rs
- crates/ariadne-console/src/app/history.rs
- ui/src/features/sessions/console/console-stream.ts
- ui/src/features/sessions/console/transcript.ts
- ui/src/features/sessions/console/session-console.tsx
