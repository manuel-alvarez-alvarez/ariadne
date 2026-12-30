---
id: explanations
status: current
updated: 2026-12-30
areas: [api, store, daemon, mcp, prompts, core]
commits: []
tests:
  - crates/ariadne-daemon/tests/it/explanations.rs
  - crates/ariadne-daemon/tests/it/pull_request_base_fetch.rs
  - crates/ariadne-daemon/tests/it/pull_request_reviews.rs
  - crates/ariadne-daemon/tests/it/far_tasks/source_references.rs
  - crates/ariadne-store/tests/store.rs
  - crates/ariadne-store/tests/explanation_migration.rs
  - crates/ariadne-store/src/defaults.rs
  - crates/ariadne-store/src/skill_tests/review.rs
  - crates/ariadne-daemon/src/agents/prompts.rs
  - crates/ariadne-cli/src/commands/mcp.rs
  - crates/ariadne-cli/src/commands/mcp/tools.rs
---

# Explanations

An explanation is a guided walkthrough of one change. A fresh agent session
reads the change and submits the steps. The daemon checks, stores and reports them.

## Scope

In: the life of an explanation, the model it runs on, the kept ones, the `explainer` seat and its skill,
the shapes, the routes, the event and the check of the anchors.

Out: how a client shows an explanation (015 rule 133). The tree and file routes (012). Forge
comments, which an explanation never writes.

## Behavior

### Start

1. An explanation is of a task's change or of a pull request's change.
   `POST /v1/tasks/{id}/explanations` starts one of a task.
   `POST /v1/pull-requests/{id}/explanations` starts one of a request.
   Each takes `{model, effort}` (rule 5).
   Each answers `202` with the `ExplanationDto`, in status `running` and with its `session_id`.
   A start on a kept key answers `200` in place of that (rule 23).
2. One explanation runs for a subject at a time. A start while one runs answers `409`, on a kept key too.
   Two starts of one subject take turns, from the read of what is kept to the row of the new session.
   The second of two that overlap reads what the first one left. It answers `409` where an explanation runs, and
   `200` where its key holds a `done` one. In both cases it cuts no worktree and starts no session.
   In every other case, such as a first start that failed, it goes on as a start of its own.
   An explanation that ended stays stored.
3. Only the user starts an explanation. A call from a session answers `403`.
   For a task on another host, the source refuses the session before it sends the call.
4. The explainer of a task runs in the task's worktree, where that one is on disk.
   Where it is absent, the daemon cuts a detached worktree at the pinned head, under `worktree_root`.
   The explainer runs there, and its briefing names it. The task row never records it.
   A start that cannot cut it answers `409` with the reason, and leaves no worktree.
   A task with no branch and no merge commit answers `409` (012).
   A review or babysit task whose range is not known (029 rule 12) also answers `409` with the reason.
   The explainer of a request runs in the request's `pr-<id>` worktree (029).
   Where that one is absent, it runs in the worktree of the task that opened the request.
   A directory that is no Git checkout any more counts as absent.
   With neither on disk, the daemon fetches the head and the base of the request.
   It then cuts a detached worktree at that head, as it does for a task.
   A start that cannot fetch the head, tell the range (029 rule 12), or cut the worktree, answers `409` with the reason, and leaves no worktree.
5. The user picks the model and the effort. `model` is required, as `<agent>:<model>`.
   `effort` is optional. An absent effort, `null` and `default` are the agent's own.
   A start with no model is refused, and so is one that this host cannot run: an agent that is unknown or not
   installed, or an effort that the model does not have. The answer has the reason. It is `422` for a body with
   no `model`, and `400` for every other refusal.
   The daemon hands an installed agent a model that its catalog does not list, as for any other pin (011).
   The agent has the last word. A start waits until the agent took the model and the effort. Where it refuses
   one, or settles on another value, the start answers `400` with the reason. The explainer gets no turn. Its
   explanation is `failed` with that reason, and a worktree cut for it goes.
   The daemon does not fall back to the agent's own model (021 rule 3). So a kept explanation always ran on the
   pick of its key. The daemon sees no such answer for a model of an AI gateway, which must list the model (042).
   So a `202` says that the agent took the pick (rule 7 for one that does not answer).
   The daemon reads no pin of a task or of a review.
6. The start pins two commits: the head, and the merge base of the base and the head.
   The change of a task is the one of 012, "Task read routes" rule 1.
   The change of a request is from its base to the `HEAD` of the worktree, or to its own head for a cut (rule 4).
   The base of a request is the one of its diff read, with the shared fetch (026 rule 27).
   A later commit moves neither.
7. A start whose agent does not start answers `409`. Its explanation is `failed`, with the reason.
   The same holds for an agent that does not confirm the pick: it ends before it is ready, asks the user to sign
   in, or needs more than 60 seconds. The daemon ends that agent and removes a worktree cut for it.
   A client that closes its request stops none of this: the start runs to its end.
   For a task on another host, the source waits for this answer 30 seconds longer than the host does.

### The explainer

8. The session is new and has seat `explainer`. It has no earlier conversation.
   It names its task or its request. It is no agent of a column, a review or a babysit.
9. The daemon loads the skill `explainer` onto it, and no other. An edit of that skill reaches the next start.
   A reset restores the shipped text (017 rules 5 and 8).
   The skill says how to read and explain a change, and that the session writes nothing (rule 26).
   The seat text says only that the session explains the change the user picked, and when it ends.
   The supplement of the seat names `get_diff` and `submit_explanation` (006 rule 21). It asks the user nothing.
10. Its first turn is its one briefing. The briefing names the change, the worktree and the two commits.
    It says: explain this change, then end the turn. The skill says the rest.
    The title, URL and body of a request are fenced (006 rule 18).
    The title and description of a review or babysit task hold forge values, and are fenced too.
11. Its MCP tools are `get_diff` and `submit_explanation` (013 rule 4), and no other.
    The daemon also refuses its calls on the task and on the request.
12. The diff routes answer an explainer the diff of the two pinned commits.
    An explainer that asks for another change gets `403`.

### Submission

13. `PUT /v1/explanations/{id}` takes `{steps}`, in reading order.
    It answers `403` unless the caller is the session of the explanation.
    It answers `409` unless the explanation runs.
14. The daemon checks each anchor against the two pinned commits. It answers `400` and names each anchor whose
    path is not in the change. The old path of a renamed file is in the change.
    A line range that starts before 1 or ends before its start is named the same way.
    A walkthrough with no step answers `400`. A refused submission leaves the explanation `running`.
15. An accepted submission stores the steps and sets status `done`. The session ends after its turn.

### End

16. A turn that ends with no submission sets status `failed`, and so does a session that dies.
    `error` holds the reason, and the last error of the session where it has one.
17. The daemon never resumes, relaunches or switches an explainer. A resume and a switch by the user are refused.
    A daemon that starts again fails each running explanation whose process is gone.
18. An explainer outlives the end of its task while its worktree stays. The removal of the worktree ends it.
    An explanation that still runs then is `failed`.
    The cleanup of a task or of a request leaves a cut worktree (rule 4).
    The daemon removes it after the explanation ends, in `done` or `failed`, and its agent is gone.
    A daemon that starts again removes each cut worktree that has no running explanation.
19. An explanation goes with its task and with its pull request row. A running explainer is ended.

### Read

20. `GET /v1/tasks/{id}/explanation` and `GET /v1/pull-requests/{id}/explanation` answer the explanation that the user asked for last.
    That is the last one started, or the kept one that a later start answered (rule 23).
    They answer `404` where there is none.
    For a task on another host, the start and the read answer `session_id` as the `far~` id of 037 rule 105.
    That id opens the session at the source.
21. Each change of an explanation emits `explanation_updated` with the `ExplanationDto` (012).
    For a task on another host, the source emits the event of the host again, with the `far~` id as `session_id`.
22. The shapes are in `ariadne-api/src/explanations.rs`:

    | Shape | Fields |
    | --- | --- |
    | `ExplanationDto` | `id`, `subject_kind`, `subject_id`, `head_sha`, `session_id`, `model`, `effort`, `status`, `steps`, `error`, `created_at`, `ended_at` |
    | `StepDto` | `title`, `body` (Markdown), `anchors` |
    | `AnchorDto` | `path`, `start_line`, `end_line`, `side` |

    The body of a start is `StartExplanationRequest`: `model` and `effort`.
    `model` and `effort` are what the explanation ran on. `effort` is `null` for the agent's own.
    A host from before the fields sends neither, and its explanation reads with an empty `model`.
    `subject_kind` is `task` or `pull_request`. `status` is `running`, `done` or `failed`.
    `side` is `old` or `new`: the file at the pinned base or at `head_sha`.
    The OpenAPI document names the step `ExplanationStepDto`, because `StepDto` there is a trajectory step (040).

### The kept explanations

23. The key of an explanation is its subject, its model, its effort and its two pinned commits.
    An absent effort is one value of the key.
    A start on a key that holds a `done` explanation answers `200` with that explanation.
    It starts no session and cuts no worktree. The kept explanation becomes the one that the read routes answer.
    The daemon emits `explanation_updated` with it.
24. A `failed` explanation is no entry. The same start runs again and answers `202`.
25. For a task on another host, the source passes the body to that host, and answers with its status.
    The rules of this spec hold there.

### The skill

26. The shipped skill `explainer` says how to write the walkthrough. It follows the template of 017 rule 16.
    - The explainer reads the whole diff and the files around it. It writes nothing.
    - Step 1 is an overview with no anchor: what the change does, why, and the reading order.
    - Each later step has one idea, in the order that is easiest to follow. Its body says what the lines do and why.
      It names a risk where there is one.
    - The change sets the number of the steps: one for each behavior change. Renames, generated files and lock
      files share one step. A test gets a step where it proves a claim.
    - A title has at most 60 characters, and a body at most 120 words. An anchor is the fewest lines that show the
      idea, and at most 40. A body names another place as `path:line`. It copies no code that the diff shows.

    These limits are of the skill. The daemon does not check them (rule 14).

## Acceptance criteria

Each test is in `crates/ariadne-daemon/tests/it/explanations.rs` unless another file is named.

- Rules 1, 2, 20 and 21: `a_start_answers_running_with_its_session_and_a_second_one_is_refused`.
  Rule 2, on a kept key: `another_effort_or_another_head_is_another_explanation`.
  Rule 2, two starts that overlap: `a_start_that_overlaps_another_waits_for_it_and_starts_nothing`.
  Rule 2, in the store: `crates/ariadne-store/tests/store.rs::one_explanation_runs_for_a_subject_and_ends_once`.
- Rule 3: `only_the_user_starts_an_explanation`.
  Rule 3, a task on another host:
  `crates/ariadne-daemon/tests/it/far_tasks/source_references.rs::only_the_user_starts_an_explanation_of_a_far_task`.
- Rules 4, 8 and 10, a task: `the_explainer_is_a_new_session_in_the_tasks_worktree_with_the_agreed_briefing`.
  Rules 4, 15 and 18, a landed task with no worktree:
  `a_landed_task_with_no_worktree_is_explained_in_one_cut_at_its_head`.
  Rules 4 and 10, a review task: `pull_request_reviews.rs::the_reads_of_a_review_task_answer_the_change_of_its_request`,
  `pull_request_reviews.rs::a_review_task_whose_range_is_not_known_answers_the_range_error`.
  Rule 4, a cut that fails: `a_start_that_fails_leaves_no_cut_worktree`.
  Rules 4, 5 and 10, a request under review: `a_request_under_review_is_explained_in_its_worktree_on_the_picked_model`.
  Rules 4 and 5, a request of a task: `a_request_of_a_task_is_explained_in_the_worktree_of_the_task`.
- Rule 5: `the_explainer_runs_on_the_model_and_the_effort_of_the_start`,
  `a_task_with_nobody_on_its_first_column_is_explained`.
  Rule 5, the refusals: `a_start_refuses_a_missing_model_and_what_the_host_cannot_run`.
  Rules 5 and 24, a pick that the agent does not take:
  `a_start_refuses_a_pick_the_agent_does_not_take_and_says_why`.
  Rule 4, a task with no change: `a_task_with_no_change_starts_nothing`.
  Rules 4, 5, 6, 10 and 18, a request of a task with no worktree: `a_request_with_no_worktree_is_explained_in_one_cut_at_its_head`.
  Rules 4, 5 and 18, a request whose review stopped:
  `a_request_whose_review_stopped_is_explained_in_a_cut_that_goes_with_its_row`.
  Rule 4, a worktree that is no checkout: `a_request_whose_worktree_lost_its_checkout_is_explained_in_a_cut`.
  Rule 6, a merged request (029 rule 12): `a_merged_request_is_explained_against_what_its_merge_landed_on`.
  Rules 4 and 6, a range that is not known: `a_request_whose_base_cannot_be_had_is_not_explained`,
  `a_request_with_no_common_commit_is_not_explained`.
  Rule 4, a request whose head cannot be fetched or cut: `a_request_whose_worktree_cannot_be_cut_says_why_and_leaves_none`.
- Rules 6 and 12: `a_commit_made_since_the_start_moves_neither_the_diff_nor_the_check`.
- Rule 7: `a_start_whose_agent_does_not_start_fails_the_explanation_and_says_why`,
  `a_start_whose_agent_dies_before_it_is_ready_is_refused_and_says_why`,
  `a_start_whose_pick_is_not_confirmed_is_refused_and_ends_the_agent`,
  `a_start_whose_client_hangs_up_still_ends_an_agent_that_is_not_ready`.
  Rule 7, the longer wait for a task on another host:
  `crates/ariadne-daemon/tests/it/far_tasks/source_references.rs::a_far_explanation_that_starts_late_outlasts_an_ordinary_call_to_the_host`.
- Rule 9, the skill: `the_explainer_is_a_new_session_in_the_tasks_worktree_with_the_agreed_briefing`,
  `an_edit_of_the_explainer_skill_reaches_the_next_start_and_a_reset_restores_it`,
  `crates/ariadne-store/src/defaults.rs::a_supplement_is_picked_by_its_skill_and_its_seat`.
- Rules 9 and 10, the texts: `crates/ariadne-store/src/defaults.rs::the_agreed_texts_ship_word_for_word`,
  `crates/ariadne-daemon/src/agents/prompts.rs::the_explainer_briefing_fills_every_placeholder_it_names`.
  Rule 9, no question: `crates/ariadne-cli/src/commands/mcp.rs::the_explainer_seat_reads_a_task_or_a_request_and_is_told_to_ask_nothing`.
- Rule 11: `crates/ariadne-cli/src/commands/mcp.rs::every_seat_has_the_tools_its_playbook_names_and_no_others`,
  `crates/ariadne-cli/src/commands/mcp/tools.rs::the_explainers_tools_read_its_change_and_put_its_steps`.
  Rules 11 and 12, in the daemon: `the_explainer_acts_on_no_task_and_reads_no_other_change`.
- Rule 13: `a_submission_is_refused_from_any_other_caller`,
  `a_submission_is_stored_and_ends_the_session_after_the_turn`.
- Rule 14: `a_submission_with_anchors_off_the_change_is_refused_and_names_each_one`.
- Rule 15: `a_submission_is_stored_and_ends_the_session_after_the_turn`.
- Rule 16: `a_turn_that_ends_with_no_submission_fails_the_explanation_and_starts_nothing`,
  `a_session_that_dies_fails_the_explanation_and_is_not_resumed`.
- Rule 17: `a_session_that_dies_fails_the_explanation_and_is_not_resumed`,
  `an_explainer_whose_process_is_gone_fails_at_the_next_pass`.
- Rule 18: `a_failed_task_is_explained_while_its_worktree_stays`,
  `a_cleanup_ends_the_explainer_only_with_its_worktree`.
  Rule 18, a cut worktree: `a_landed_task_with_no_worktree_is_explained_in_one_cut_at_its_head`,
  `a_cut_worktree_goes_when_its_explanation_fails`, `the_cut_of_a_request_goes_when_its_explanation_fails`,
  `a_request_whose_review_stopped_is_explained_in_a_cut_that_goes_with_its_row`, `a_cut_worktree_goes_with_the_goal_of_its_task`,
  `a_daemon_that_starts_again_removes_each_cut_with_no_running_explanation`,
  `a_daemon_that_starts_again_removes_a_cut_whose_repository_is_gone`.
- Rule 19: `deleting_the_goal_of_a_task_ends_the_explainer_and_removes_the_explanation`,
  `removing_the_request_row_removes_its_explanations_and_ends_the_explainer`,
  `crates/ariadne-store/tests/store.rs::an_explanation_goes_with_its_pull_request_row`.
- Rule 20, a task on another host:
  `crates/ariadne-daemon/tests/it/far_tasks/source_references.rs::the_explainer_of_a_far_task_opens_by_the_session_id_the_source_answers`.
  Rule 21, a task on another host, in the same file:
  `the_end_of_a_far_explanation_reaches_the_source_on_the_link_stream`,
  `the_end_of_a_far_explanation_reaches_the_source_from_an_old_host`.
- Rule 22, the model and the effort: `a_start_answers_running_with_its_session_and_a_second_one_is_refused`,
  `the_explainer_runs_on_the_model_and_the_effort_of_the_start`.
  The migration fills both for each kept explanation from its session:
  `crates/ariadne-store/tests/explanation_migration.rs::an_upgrade_fills_the_model_and_the_effort_of_each_explanation`.
- Rules 20, 21 and 23: `a_start_on_a_kept_key_answers_the_kept_explanation_and_starts_nothing`,
  `another_effort_or_another_head_is_another_explanation`,
  `a_request_under_review_is_explained_in_its_worktree_on_the_picked_model`.
  Rules 23 and 24, in the store: `crates/ariadne-store/tests/store.rs::a_kept_explanation_is_found_by_its_whole_key`.
- Rule 24: `a_turn_that_ends_with_no_submission_fails_the_explanation_and_starts_nothing`.
- Rule 25:
  `crates/ariadne-daemon/tests/it/far_tasks/source_references.rs::the_start_of_a_far_explanation_reaches_the_worker_with_its_model`.
- Rule 26: `crates/ariadne-store/src/skill_tests/review.rs::the_explainer_skill_states_how_to_explain_a_change`,
  `crates/ariadne-store/src/skill_tests/template.rs::every_skill_obeys_the_template`,
  `::no_shipped_skill_names_an_ariadne_word`.
- The migration keeps each session, its events and the triggers:
  `crates/ariadne-store/tests/explanation_migration.rs::an_upgrade_keeps_the_sessions_their_events_and_the_triggers`.
- Rule 6, the start of a request shares the recent fetch of its base:
  `crates/ariadne-daemon/tests/it/pull_request_base_fetch.rs::the_reads_of_a_request_in_the_reuse_time_share_one_fetch_of_its_base`.

## Known gap

- The source does not read an explanation again after a lost stream that does not resume (041 rule 8).
  A client shows the end of that explanation at its next read.
- The daemon does not end an explainer that hangs inside its turn. The user can kill the session.

## Sources

`crates/ariadne-api/src/explanations.rs`, `crates/ariadne-store/src/explanations.rs`,
`crates/ariadne-store/migrations/0055_explanations.sql`,
`crates/ariadne-store/migrations/0066_explanation_models.sql`,
`crates/ariadne-store/skills/explainer/SKILL.md`,
`crates/ariadne-store/supplements/explainer/explainer.md`,
`crates/ariadne-daemon/src/http/explanations.rs`,
`crates/ariadne-daemon/src/http/source_tasks.rs`,
`crates/ariadne-daemon/src/far.rs`, `crates/ariadne-daemon/src/link.rs`,
`crates/ariadne-daemon/src/scheduler/explanations.rs`,
`crates/ariadne-daemon/src/launcher.rs`, `crates/ariadne-cli/src/commands/mcp.rs`.
