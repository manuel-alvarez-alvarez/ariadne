---
id: goal-and-task-lifecycle
status: current
updated: 2026-12-31
areas: [core, store, daemon]
commits: [e4816cf6, c98b83da, ad268ee0, 7bcb30a0, 94486b02, a69b953f, 29e6d84e, 1b09ac10]
tests:
  - crates/ariadne-daemon/tests/it/titles.rs
  - crates/ariadne-daemon/tests/it/task_moves.rs
  - crates/ariadne-daemon/tests/it/placement.rs
  - crates/ariadne-daemon/tests/it/far_tasks/source_references.rs
  - crates/ariadne-store/tests/standalone_migration.rs
  - crates/ariadne-store/tests/stacked_start_migration.rs
  - crates/ariadne-daemon/tests/it/standalone_tasks.rs
  - crates/ariadne-store/tests/remote_task_migration.rs
  - crates/ariadne-store/tests/message_migration.rs
  - crates/ariadne-daemon/tests/it/remote_tasks.rs
  - crates/ariadne-core/src/state_machine.rs
  - crates/ariadne-store/tests/store.rs
  - crates/ariadne-daemon/tests/it/scheduler_dependencies.rs
  - crates/ariadne-daemon/tests/it/stacked_dependencies.rs
  - crates/ariadne-daemon/tests/it/task_failure.rs
  - crates/ariadne-daemon/tests/it/goal_delete.rs
  - crates/ariadne-daemon/tests/it/workflow_steps.rs
  - crates/ariadne-daemon/tests/it/linked_goals.rs
  - crates/ariadne-daemon/tests/it/far_tasks.rs
  - crates/ariadne-store/tests/far_task_migration.rs
---

# Goal and task lifecycle

What a goal and a task are, the states they move through, and who may move
them. Every other spec assumes this vocabulary.

Every goal runs on a workflow. [030](030-workflows.md) settles the columns, the
staffing and the step moves inside `in_progress`.

## Scope

In: goal statuses, task statuses, the transition table and its actors, the
audit trail, dependencies, cancellation, failure and retry, and what deleting
a goal takes with it.

Out: how each state is *worked* — planning (003), the columns of the workflow
(030) — and how sessions are started for it (008, 009).

## Behavior

1. A goal is `planning`, `active`, `completed` or `cancelled`. `completed`
   and `cancelled` are terminal.
2. A goal with a local orchestrator opens in `planning` with only that
   orchestrator session running. The user's approval of the plan document moves it to
   `active` and starts every task at once (003, 046).
3. A goal is `completed` when its orchestrator or the user says so
   (`complete_goal`, 003) — refused while any task is not terminal — and
   `cancelled` when the user cancels it. Cancelling records the reason on
   every task it takes with it. Whether the goal is *met* is a judgement
   about the work, so the daemon never makes it on anybody's behalf.
   The check of the tasks and the write of `completed` are one write
   transaction. So a task that a linked goal admits at the same time (rule 15)
   either comes first and refuses the completion, or comes after and is refused.
4. A task is `pending`, `ready`, `in_progress`, `finished`, `cancelled` or
   `failed`. `finished` and `cancelled` are terminal; `failed` is retryable.
   A task is `in_progress` from its first column to its last: the column it
   is on is the task's `step`, not a status (030).
5. Ordinary status changes are checked against one transition table
   (`ariadne_core::state_machine`), which names both the move and the actor
   allowed to make it — `orchestrator`, `agent`, `daemon`, `user`. The legal
   moves are:
   - `pending → ready` (daemon), when every dependency has finished, or
     when the task starts on its upstream branches (rule 10)
   - `ready → pending` (orchestrator, daemon), when dependencies are added
     back, and (daemon) when a retried task has a dependency that has not
     finished: it waits for it as any pending task does, so a task failed by
     its dependency is retried with that dependency rather than cancelled
     and created again
   - `ready → in_progress` (daemon), when the first column's agent starts
   - `in_progress → finished` (agent, daemon), through `complete_step` on
     the last column, or by the daemon once a merged request's column is
     last and its agent fell quiet (030)
   - `failed → ready` (user, orchestrator, daemon), which is a retry;
     the daemon's is the automatic retry of 009 rule 50
6. Two blanket rules sit above that table: the **user** and the
   **orchestrator** cancel a task, and only the **daemon** or one of the
   task's own **agents** fails one. Cancellation is refused only after a task
   is finished or cancelled. The orchestrator has both because the daemon wakes it when
   a task fails, and retrying or giving up is the answer it is woken for
   (003).
7. A refused transition is answered with a sentence naming what would have
   worked, in the API's own status vocabulary, not with a type name.
8. The store validates the transition and writes the audit row in one
   transaction: an illegal transition changes nothing and records nothing.
   No status moves to itself, so two writers that race to the same status
   leave one of them refused.
9. A failed or cancelled task carries its ending reason, which `ariadne task inspect` shows.
10. Dependencies are declared per task and gate `pending → ready`. Cycles are
    refused. A dependency that ends unmerged is reported as blocking, and a
    dependency that failed or was cancelled fails the task waiting on it. A
    failed dependency that waits for an automatic retry (009 rule 50) does not
    fail it: the task waits until the retries are spent.
    Where the workflow of every dependency ends in a column with the
    `request-merged` gate (030), the task does not wait for `finished`. It
    becomes ready when each dependency that has not finished is in that last
    column, so it passed its review, and none failed or was cancelled. The
    task then starts on its upstream branches: the daemon cuts its branch
    from the base and merges each unfinished dependency branch into it
    (002 rule 7). A merge that conflicts fails the task before it starts. The
    failure reason names the branch and the files, and the failure tells the
    orchestrator. A dependency on a host or in another repository of the
    goal, or a workflow that ends in another gate, keeps the wait for
    `finished`: its branch is not in the task's repository. A task that started on its upstream
    branches fails as a waiting task does when a dependency fails or is
    cancelled. Its request column waits until every dependency finished
    (030 rule 10).
    The reason of the transition that starts such a task names each upstream
    by title and branch. `TaskDto.stacked_on` (012) lists the ids of the
    dependencies the task first started on that have not finished. A retry that
    replaces the dependencies leaves the list as it was at that start, and so
    does a move of an upstream to another host, and a move of the task away and
    back. An upgrade records the start of a started task that never went back
    to pending, and none for one that did, whose dependencies may have changed. It is empty for
    every other task, and becomes empty when the last of them finishes. The
    daemon then sends a `task_updated` event for each started dependent of
    the task that finished. A task that moved to this daemon and then starts
    stacked has the same field and reason.
11. A goal carries no numbers about its plan. How many tasks it takes is
    settled between the orchestrator and the user (003); how each task is
    checked is settled by the columns of the goal's workflow (030). A cap
    written down before that conversation could only refuse a plan they had
    already agreed.
12. A retry puts a failed task back on its first column. The daemon refuses
    the retry of a task with a column nobody staffs, and names the column
    (030); the orchestrator staffs it with `update_task` first. A task the
    scheduler finds ready with a column nobody staffs fails before it
    starts, naming the column the same way.
13. A terminal goal can be deleted, and deleting it takes its tasks,
    sessions, events and usage rows with it.
14. `POST /v1/goals` accepts an optional `linked` object with a string
    `origin_goal_id`. This names the goal on the daemon that supplies the tasks.
    `GoalDto.linked` carries the same object, or null for other goals.
    OpenAPI describes the object on the request and the response.
    A linked goal skips planning (003 rule 17).
    A create whose origin goal has an `active` linked goal answers `200` with the
    oldest such goal, and adds to it each of `repository_ids` that it lacks. A create
    whose origin goal has only linked goals that ended answers `409`, names the last
    one, and makes no goal: an ended linked goal is not replaced. The lookup and the
    insert are one write transaction, so creates that overlap make one goal. An
    upgrade keeps every linked goal that an older daemon made, two active ones of
    one origin goal too.
15. The origin daemon holds each task until its dependencies merge.
    A linked goal refuses a nonempty `depends_on` list on task creation or edit.
    `CreateTaskRequest.origin_task_id` names the far task on the origin daemon that the
    task runs, and only a linked goal takes it. A daemon holds one task for each origin
    task, in whatever goal and status: a repeated create answers `200` with the task it
    holds, and starts nothing. A linked goal that is not `active` takes no new task: the
    create answers `409`. The check is in the write transaction of the insert. `GET /v1/tasks?origin_task_id=<id>` lists that task alone.
    A create with `origin_task_id` and a `host` other than `local` answers `400`.
16. A new task branch for a linked goal starts at the fetched remote base.
    The daemon fetches from the repository's forge remote, with `origin` as the default.
    The commit gate and the task diff compare against that fetched base, not the local base branch.
    Any other task compares against the tracking ref of the remote base only where that ref holds the local base branch.
    So a remote base that the agent merged into the task branch is not part of the task's change.
    A local base branch with a commit that the tracking ref lacks stands, and so does one with no tracking ref.
17. `CreateTaskRequest` takes an optional string `host`. `local` creates a task on the goal's
    own daemon. Any other name creates a far task on that host (037, rules 95 to 100).
    An omitted host leaves the choice to the daemon: it places the task when the task can start
    (037, rules 128 to 134). A task with an `origin_task_id` and no host stays on its daemon.
    A move changes the host of a task later (037, rules 135 to 142).
18. `TaskDto.host` is `local` for a task on the goal's own daemon, else the name of its host.
    `TaskDto.host_unreachable` is true while the host of a far task is not `ready` (037 rule 99).
    It is always false for a `local` task. `TaskDto.host_pending` is true, and `host` is `local`,
    while the daemon has still to choose the host (037 rule 133). OpenAPI carries these fields and `CreateTaskRequest.host`.
19. A legacy far task stays `pending` until every task in its `depends_on` has merged, on any host.
    A far task merges when its host reports it `finished` (037 rule 98). A task that
    depends on a far task then starts as for any other dependency. A dependency that failed
    or was cancelled fails a pending far task before it goes to its host, as rule 10 fails
    any waiting task. A far task cancelled here, or in a goal that rules 3 and 4 ended,
    keeps that state whatever its host reports (037 rule 98).
20. A write to a sent legacy far task goes to its host. The goal's daemon mirrors the
    result. The host of an unheld far task must be `ready`, even before dispatch;
    a refusal names the host and its status.
    A task still held by dependencies is changed only on the goal's daemon.
    A far agent's session can be switched on its host.
21. When a goal completes or is cancelled, its daemon sends the same ending
    to its linked goals. If a host is down, its worker closes the linked
    goals when that host next becomes `ready`.

22. A remote worker draft stores its source reference and execution context without a worker goal.
    Its task ID remains stable. Its `goal_id` names the source goal.
    The worker returns 404 for that goal unless it independently has that local goal.
    A draft remains pending across restarts until explicit source authorization.
    Draft edits advance its revision. Authorization must match the current draft revision.
    Repeated creation preserves edits. Repeated authorization never starts another execution.
    Cancellation permanently rejects authorization. Authorized failed tasks retain the normal retry path.
    Dependencies belong to source coordination. Workers accept no task dependencies for remote execution.
    Fenced dependency recovery uses a source-only `failed -> pending` exception (012).
    It validates the worker draft revision and writes its audit in one transaction.
    Generic User transitions retain their existing permissions.
    Existing local tasks and linked goals retain their records and behavior.

23. New remote tasks use source references under 037 rules 102 through 110.
    Workers record dependency failure and recovery through the source-controlled protocol in 012.
    Existing mirrors keep rules 19 through 21.
24. A database of the release before migration 0025 upgrades in place. It
    loses its `messages` table (018) and no other row. The deletion of a
    goal, of a local task and of a source task works as before.

25. The user can create work with `POST /v1/tasks` without a goal.
    The request requires a registered `repo_id`, a known workflow or none (rule 26), and complete staffing. The title follows rule 27.
    It accepts no `depends_on` field. `local` runs here. A ready far host follows 037 rule 111.
    An absent host is placed (037 rules 128 to 134).
    Local work starts `ready`, without planning or an orchestrator.
    Its nullable `goal_id` stays null in storage, sessions, task responses, and events.
    `GET /v1/tasks?no_goal=true` lists only these tasks.
    Cancel, retry, and completion cleanup use the existing task rules.
    Migration 0026 preserves existing task records and accepts null goal references.
26. The `workflow` of that request is optional, and a null one counts as absent.
    With no workflow, `agents` holds exactly one agent with no `step`, and any other staffing is refused with a reason.
    The task has no column: `TaskDto.workflow` is null, `TaskDto.steps` is empty and `TaskDto.step` stays null.
    When it starts, the scheduler launches its one agent. No gate applies.
    The agent's `complete_step` ends the task `finished`, and its `fail_step` ends it `failed`.
    A finished task gets the cleanup of a goal task, and a failed task keeps its worktree and branch.
    Retry and cancel work on it.
    What the agent loads and is told is in 006 rule 20. A task of a goal still requires a workflow (030 rule 13).

27. A goal or a task with no goal may be created without a title. An empty or
    whitespace-only title counts as absent. The daemon uses the first line
    with text from the description, strips leading Markdown marks, and limits
    it to 120 characters at a word boundary. If the first word alone exceeds
    the limit it is cut at 120 characters. A description with no text is
    refused with a reason that names the description.
28. A title has stored provenance. When the daemon supplied the title, its
    owning agent may replace it once through spec 012. A task in a goal
    keeps its required title. Titles supplied by a user or an issue,
    including records from before migration 0067, are protected from the
    agent's title call. The branch keeps the name chosen at creation.

## Acceptance criteria

- Rule 27: `titles.rs::omitted_and_blank_titles_use_description_text`.
- Rule 28: `titles.rs::only_the_owning_orchestrator_can_replace_a_provisional_goal_title_once`,
  `titles.rs::a_worker_agent_title_reaches_both_daemons_without_changing_the_branch`,
  `remote_task_migration.rs::remote_execution_migration_keeps_existing_tasks_and_their_children`.

- Rule 10, a dependency that waits for an automatic retry: `store::a_dependency_that_waits_for_an_automatic_retry_blocks_nothing`.
- Rule 10, the start on the upstream branches: the task waits while its upstream is in review and starts once the upstream passed it
  (`stacked_dependencies.rs::a_dependent_starts_on_its_upstream_branch_once_the_upstream_passes_review`);
  an upstream that ends in a merge column keeps the wait for `finished`
  (`::a_dependent_waits_for_an_upstream_that_ends_in_a_merge_column`), and so does an upstream in another repository
  (`::a_dependent_in_another_repository_waits_for_its_upstream_to_finish`);
  upstream branches that conflict fail the task before it starts, naming the files
  (`::upstream_branches_that_conflict_fail_the_dependent_before_it_starts`);
  an upstream that fails or is cancelled fails the task at work on its branch
  (`::a_failed_upstream_fails_the_dependent_at_work_on_its_branch`,
  `::a_cancelled_upstream_fails_the_dependent_at_work_on_its_branch`).
- Rule 10, `stacked_on` and the reason of a stacked start: the field lists the unfinished upstreams, and the reason names each by title and branch
  (`stacked_dependencies.rs::a_stacked_start_lists_its_upstreams_and_names_them_in_its_reason`);
  the field empties and a `task_updated` event follows when the upstream finishes
  (`::stacked_on_empties_and_a_task_event_follows_when_the_upstream_finishes`);
  a retry with new dependencies keeps what the task started on
  (`::a_retry_with_new_dependencies_keeps_what_the_task_started_on`);
  a moved upstream stays in the list and its finish on the other host sends the event
  (`task_moves.rs::a_moved_upstream_stays_in_stacked_on_until_it_finishes_on_its_host`);
  an upgrade records a started task unless it went back to pending
  (`ariadne-store/tests/stacked_start_migration.rs::an_upgrade_records_the_start_of_a_task_unless_its_dependencies_may_have_changed`);
  a task that moves away and back keeps its first start
  (`task_moves.rs::a_task_that_moves_away_and_back_keeps_what_it_first_started_on`);
  a started task read through its source daemon keeps `stacked_on`
  (`task_moves.rs::a_stacked_task_on_another_host_keeps_stacked_on_in_the_source_read`);
  a task that moved to this daemon shows both
  (`task_moves.rs::a_task_that_moves_here_and_starts_stacked_shows_its_upstreams`).
- Rule 25: `far_tasks::source_references::a_goal_less_far_task_has_no_source_goal_and_accepts_cancel_and_retry`.
  Worker columns and gates: `remote_tasks::goal_less_remote_columns_keep_their_gates_and_can_retry`.
  No workflow: `remote_tasks::a_remote_task_without_a_workflow_finishes_or_fails_at_its_agent_call`.

- Rule 25: `standalone_tasks::a_user_creates_a_ready_task_without_a_goal`, `standalone_tasks::admission_refuses_missing_context_dependencies_and_reserved_workflows`, `standalone_tasks::saved_columns_run_without_a_goal_and_cleanup_after_finish`, `standalone_tasks::retry_cancel_and_saved_columns_survive_a_restart`.
  `crates/ariadne-store/tests/standalone_migration.rs::an_upgrade_preserves_goal_tasks_and_accepts_a_null_goal` proves the migration.

- Rule 26: `standalone_tasks::a_task_with_no_workflow_is_finished_by_its_agents_complete_step`, `standalone_tasks::a_failed_task_with_no_workflow_runs_again_after_a_retry`, `standalone_tasks::a_running_task_with_no_workflow_takes_a_cancel`, `standalone_tasks::a_no_workflow_task_refuses_any_staffing_but_one_agent_with_no_step`, `standalone_tasks::openapi_describes_goal_less_creation_and_task_columns`.

- Rule 24: `crates/ariadne-store/tests/message_migration.rs::an_upgrade_drops_the_messages_and_keeps_every_other_row`
  and `::a_goal_and_a_task_still_delete_after_the_upgrade`.

- Rule 23: `far_tasks::source_references::dependency_failure_and_retry_preserve_one_authoritative_worker_draft`
  and `::source_cancellation_waits_for_worker_acknowledgment_after_reconnection`.

- Rule 22: `remote_tasks.rs::a_remote_draft_has_context_without_a_worker_goal`,
  `::draft_edits_invalidate_old_authorization_and_cancellation_is_final`,
  `::simultaneous_creation_and_authorization_keep_one_task_and_one_start`, and
  `::an_incomplete_draft_can_be_staffed_and_authorized_after_restart` prove remote admission.
  `::saved_columns_keep_their_gates_and_a_failed_task_can_retry` proves retries.
  `crates/ariadne-store/tests/remote_task_migration.rs::remote_execution_migration_keeps_existing_tasks_and_their_children`
  proves migration preservation and legacy deletion.


- Rule 20: editing, retrying and cancelling a sent task reach its host
  (`far_tasks.rs::editing_a_sent_far_task_edits_it_on_its_host`,
  `::retrying_a_sent_far_task_retries_it_on_its_host`,
  `::cancelling_a_sent_far_task_cancels_it_on_its_host`). A down host is named
  (`::a_write_to_a_sent_far_task_refuses_a_down_host`,
  `::an_unsent_unheld_far_task_refuses_a_write_while_its_host_is_down`), while a task held by
  dependencies can be cancelled locally (`::a_dependency_held_far_task_can_be_cancelled_while_its_host_is_down`).
  The host switches its agent (`::a_far_agent_session_can_be_switched_on_its_host`).
- Rule 21: completion and cancellation close the linked goal
  (`far_tasks.rs::completing_a_goal_completes_its_linked_goal`,
  `::cancelling_a_goal_cancels_its_linked_goal`); a host that returns closes it
  then (`::a_cancelled_goal_closes_its_linked_goal_when_the_host_returns`).

- Every `(from, to, actor)` triple of the six statuses and four actors is
  legal or refused exactly as the table says — checked against a second
  reading of the table (`state_machine.rs::exhaustive_transition_table`),
  and a refusal names the command that was refused in status words
  (`state_machine.rs::human_messages_name_the_command_that_was_refused`,
  `::human_messages_never_leak_pascal_case`). Terminal states are frozen
  (`::terminal_states_are_frozen`), an agent fails the task it works on
  (`::an_agent_may_fail_the_task_it_works_on`), and a step move reaches only
  an adjacent column (`::step_moves_only_reach_adjacent_columns`).
- An illegal transition leaves no audit row
  (`store.rs::illegal_transitions_are_rejected_and_unaudited`).
- A task walks `pending → ready → in_progress → finished` through the store
  (`store.rs::task_happy_path_to_finished`).
- Dependencies gate a task and cycles are refused
  (`store.rs::dependencies_gate_and_reject_cycles`); adding them to a ready
  task downgrades it with an audit row
  (`store.rs::setting_the_dependencies_of_a_ready_task_downgrades_it_with_audit`).
- A failed or cancelled dependency fails its dependent
  (`scheduler_dependencies.rs::a_failed_dependency_fails_the_task_waiting_on_it`,
  `::a_cancelled_dependency_fails_the_task_waiting_on_it`), and a task
  retried after that dependency landed is not failed again
  (`::a_task_retried_after_its_dependency_landed_is_not_failed_again`); one
  retried before that dependency finished waits for it, then starts
  (`::a_task_retried_before_its_dependency_finished_waits_for_it`).
- Cancelling a goal leaves every task cancelled and none failed
  (`scheduler_dependencies.rs::cancelling_the_goal_leaves_every_task_cancelled_and_none_failed`).
- A column's agent fails its own task with the reason on it, the
  orchestrator may not, and a task that has not ended carries no reason
  (`task_failure.rs::a_column_agent_fails_its_own_task_with_the_reason_on_it`,
  `::the_orchestrator_may_not_fail_a_task_and_the_task_stays_where_it_was`,
  `::a_task_that_has_not_ended_carries_no_reason`).
- A retry of a task with an unstaffed column is refused by the column's name,
  and a ready task with one fails before it starts
  (`workflow_steps.rs::a_retry_refuses_a_task_with_an_unstaffed_column_by_name`,
  `::a_runnable_task_with_an_unstaffed_column_fails_before_it_starts`).
- A goal takes as many tasks as its plan calls for
  (`store.rs::a_goal_takes_as_many_tasks_as_its_plan_calls_for`).
- An unfinished goal is refused deletion and keeps everything
  (`goal_delete.rs::an_unfinished_goal_is_refused_and_keeps_everything`); a
  finished one takes its children and reaches the event stream
  (`::deleting_a_finished_goal_takes_its_children_and_reaches_the_stream`).
- A linked goal keeps its origin ID in the goal API. An ordinary goal carries null
  (`linked_goals.rs::a_linked_goal_keeps_its_origin_id_in_the_goal_api`).
  OpenAPI describes the link on creation and inspection
  (`::the_openapi_schema_describes_linked_goals`).
- A linked goal refuses task dependencies on creation and edit
  (`linked_goals.rs::a_linked_goal_refuses_task_dependencies`,
  `::a_linked_task_refuses_dependencies_on_edit`).
- A linked task starts at the remote base after another host advances it
  (`linked_goals.rs::a_linked_task_starts_at_the_fetched_remote_base`).
- A linked task's diff holds only its own commits after another host advances the base
  (`linked_goals.rs::a_linked_task_compares_its_work_against_the_fetched_remote_base`).
- The diff of any other task leaves out the remote base that its branch merged, and
  reads a local base that is ahead of the remote
  (`linked_goals.rs::a_task_that_merged_the_remote_base_compares_against_it`,
  `::a_task_compares_against_a_local_base_that_is_ahead_of_the_remote`).
- Rule 17: a task with `local`, or with no host where no other host is configured, runs
  on the goal's own daemon (`far_tasks.rs::a_task_with_no_other_host_runs_on_the_goals_own_daemon`).
  A named host pins the task (`placement.rs::a_named_host_pins_the_task`), an omitted one
  is placed (`::a_task_with_no_host_goes_to_the_host_with_the_fewest_active_tasks`), and a
  task with an `origin_task_id` stays
  (`::a_linked_goal_places_each_task_but_the_one_with_an_origin_task`).
  A move keeps the id, ticket, agents, dependencies and goal
  (`task_moves.rs::a_local_task_moves_to_a_far_host_with_its_id_ticket_agents_and_dependencies`).
- Rule 18: a far task carries its host and clears `host_unreachable` while its host is
  `ready` (`far_tasks.rs::a_far_task_mirrors_the_state_its_host_reports`). OpenAPI carries
  both fields and the request's `host`
  (`far_tasks.rs::the_openapi_document_carries_the_host_of_a_task`).
- Rule 19: a far task waits for a far dependency and a local one, and goes to its host
  once both merged (`far_tasks.rs::a_far_task_waits_until_its_dependencies_merge_on_any_host`).
  A dependency that failed fails it, and it never goes to its host
  (`far_tasks.rs::a_far_task_fails_when_a_dependency_ends_unmerged`). A cancellation here holds
  against the host's updates and its read on return
  (`far_tasks.rs::a_far_task_cancelled_here_stays_cancelled_whatever_its_host_reports`).
- Rules 14 and 15: a repeated create of the linked goal and of its task, after a lost
  answer, makes no second goal or task
  (`far_tasks.rs::a_lost_answer_of_the_host_makes_no_second_goal_or_task`), and a repeated
  create of the goal adds the repository it lacks
  (`far_tasks.rs::a_repository_set_up_later_joins_the_same_linked_goal`). The task is found
  again after its linked goal ended
  (`far_tasks.rs::a_task_the_host_made_is_found_again_after_its_linked_goal_ended`). A host
  beside an origin task is refused
  (`far_tasks.rs::a_linked_task_takes_no_host_beside_its_origin_task`). Creates that overlap
  make one goal (`far_tasks.rs::linked_goal_creates_at_once_make_one_goal`). An ended linked
  goal is not replaced (`far_tasks.rs::a_linked_goal_that_ended_takes_no_more_tasks`), and takes
  no new task while it keeps its own
  (`far_tasks.rs::a_linked_goal_that_ended_takes_no_new_task_and_keeps_its_own`).
- Rules 3 and 15, the two orders: a task admitted first refuses the completion and names the
  task (`far_tasks.rs::a_linked_goal_with_an_admitted_task_cannot_complete`), and a completion
  first refuses the task (`::a_linked_goal_that_ended_takes_no_new_task_and_keeps_its_own`). An
  upgrade keeps two active linked goals of one origin goal, and a create answers the oldest
  (`crates/ariadne-store/tests/far_task_migration.rs::an_upgrade_keeps_two_active_linked_goals_of_one_origin`).

## Sources

`crates/ariadne-core/src/state_machine.rs` (the authority),
`crates/ariadne-core/src/lib.rs` (`GoalStatus`, `TaskStatus`, `Seat`),
`crates/ariadne-store/src/tasks.rs`, `crates/ariadne-daemon/src/scheduler/`.
