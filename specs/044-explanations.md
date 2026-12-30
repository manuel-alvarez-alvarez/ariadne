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
  - crates/ariadne-daemon/src/agents/prompts.rs
  - crates/ariadne-cli/src/commands/mcp.rs
  - crates/ariadne-cli/src/commands/mcp/tools.rs
---

# Explanations

An explanation is a guided walkthrough of one change. A fresh agent session
reads the change and submits the steps. The daemon checks, stores and reports them.

## Scope

In: the life of an explanation, the `explainer` seat, the shapes, the routes,
the event and the check of the anchors.

Out: how a client shows an explanation. The tree and file routes (012). Forge
comments, which an explanation never writes.

## Behavior

### Start

1. An explanation is of a task's change or of a pull request's change.
   `POST /v1/tasks/{id}/explanations` starts one of a task.
   `POST /v1/pull-requests/{id}/explanations` starts one of a request.
   Each answers `202` with the `ExplanationDto`, in status `running` and with its `session_id`.
2. One explanation runs for a subject at a time. A second start answers `409`.
   A start after the end of the first makes a new explanation and keeps the old one.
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
5. The model and effort are those of the agent on the task's first column.
   For a request that a task opened, they are that task's.
   For any other request, they are those of its review: the one asked, else its last review session.
   With no such pin, the start answers `409`.
6. The start pins two commits: the head, and the merge base of the base and the head.
   The change of a task is the one of 012, "Task read routes" rule 1.
   The change of a request is from its base to the `HEAD` of the worktree, or to its own head for a cut (rule 4).
   The base of a request is the one of its diff read, with the shared fetch (026 rule 27).
   A later commit moves neither.
7. A start whose agent does not start answers `409`. Its explanation is `failed`, with the reason.

### The explainer

8. The session is new and has seat `explainer`. It has no earlier conversation.
   It names its task or its request. It is no agent of a column, a review or a babysit.
9. It reads the change and writes nothing in the worktree. Its seat text says so.
   It loads no skill, and it asks the user nothing.
10. Its first turn is its one briefing. The briefing names the change, the worktree and the two commits.
    It says: read the diff, read the files, submit once, then stop.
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

20. `GET /v1/tasks/{id}/explanation` and `GET /v1/pull-requests/{id}/explanation` answer the newest explanation.
    They answer `404` where there is none.
    For a task on another host, the start and the read answer `session_id` as the `far~` id of 037 rule 105.
    That id opens the session at the source.
21. Each change of an explanation emits `explanation_updated` with the `ExplanationDto` (012).
    For a task on another host, the source emits the event of the host again, with the `far~` id as `session_id`.
22. The shapes are in `ariadne-api/src/explanations.rs`:

    | Shape | Fields |
    | --- | --- |
    | `ExplanationDto` | `id`, `subject_kind`, `subject_id`, `head_sha`, `session_id`, `status`, `steps`, `error`, `created_at`, `ended_at` |
    | `StepDto` | `title`, `body` (Markdown), `anchors` |
    | `AnchorDto` | `path`, `start_line`, `end_line`, `side` |

    `subject_kind` is `task` or `pull_request`. `status` is `running`, `done` or `failed`.
    `side` is `old` or `new`: the file at the pinned base or at `head_sha`.
    The OpenAPI document names the step `ExplanationStepDto`, because `StepDto` there is a trajectory step (040).

## Acceptance criteria

Each test is in `crates/ariadne-daemon/tests/it/explanations.rs` unless another file is named.

- Rules 1, 2, 20 and 21: `a_start_answers_running_with_its_session_and_a_second_one_is_refused`.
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
  Rules 4, 5 and 10, a request under review: `a_request_under_review_is_explained_in_its_worktree_on_the_review_pin`.
  Rules 4 and 5, a request of a task: `a_request_of_a_task_is_explained_on_the_pin_and_in_the_worktree_of_the_task`.
- Rule 5: `the_explainer_runs_on_the_pin_of_the_first_column`.
  Rules 4 and 5, the refusals: `a_task_with_nobody_on_its_first_column_or_with_no_change_starts_nothing`.
  Rule 5, a request with no task and no review: `a_request_under_review_is_explained_in_its_worktree_on_the_review_pin`.
  Rules 4, 5, 6, 10 and 18, a request of a task with no worktree: `a_request_with_no_worktree_is_explained_in_one_cut_at_its_head`.
  Rules 4, 5 and 18, a request whose review stopped:
  `a_request_whose_review_stopped_is_explained_in_a_cut_that_goes_with_its_row`.
  Rule 4, a worktree that is no checkout: `a_request_whose_worktree_lost_its_checkout_is_explained_in_a_cut`.
  Rule 6, a merged request (029 rule 12): `a_merged_request_is_explained_against_what_its_merge_landed_on`.
  Rules 4 and 6, a range that is not known: `a_request_whose_base_cannot_be_had_is_not_explained`,
  `a_request_with_no_common_commit_is_not_explained`.
  Rule 4, a request whose head cannot be fetched or cut: `a_request_whose_worktree_cannot_be_cut_says_why_and_leaves_none`.
- Rules 6 and 12: `a_commit_made_since_the_start_moves_neither_the_diff_nor_the_check`.
- Rule 7: `a_start_whose_agent_does_not_start_fails_the_explanation_and_says_why`.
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
`crates/ariadne-daemon/src/http/explanations.rs`,
`crates/ariadne-daemon/src/http/source_tasks.rs`,
`crates/ariadne-daemon/src/far.rs`, `crates/ariadne-daemon/src/link.rs`,
`crates/ariadne-daemon/src/scheduler/explanations.rs`,
`crates/ariadne-daemon/src/launcher.rs`, `crates/ariadne-cli/src/commands/mcp.rs`.
