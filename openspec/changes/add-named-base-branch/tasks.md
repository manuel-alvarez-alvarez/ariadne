# Tasks

Each section is one task of the goal, with the same key. The tests are new, unless
the item says that the test exists. Run the Rust tests with
`cargo nextest run -p <crate> -E 'test(<name>)'`, and the UI tests with
`npx vitest run <path>` from `ui/`. A daemon test file is in
`crates/ariadne-daemon/tests/it/`.

## 1. named-base-daemon

- [ ] 1.1 Add the migration with the nullable columns `goals.base_branch` and `tasks.base_branch`; verify with `crates/ariadne-store/tests/named_base_migration.rs` `existing_goals_and_tasks_have_no_named_base` and `scripts/check-migrations.sh`
- [ ] 1.2 Take `base_branch` on `POST /v1/goals` and `POST /v1/tasks`, and store it; verify with `named_base.rs` `a_goal_and_a_standalone_task_take_a_named_base` and `a_null_base_is_no_named_base`
- [ ] 1.3 Refuse a base on the create of a goal task and on the edit of a task; verify with `named_base.rs` `a_goal_task_and_a_task_edit_take_no_base`
- [ ] 1.4 Refuse a name that `git check-ref-format --branch` refuses with 400; verify with `named_base.rs` `a_base_that_is_no_branch_name_is_refused`, over `main~1`, `HEAD` and an empty name
- [ ] 1.5 Refuse a base that the checkout lacks with 409 and its name, take the unborn base of the repository, and leave an existing branch at its tip; verify with `named_base.rs` `a_base_that_the_checkout_lacks_is_refused`, `the_unborn_base_of_the_repository_can_be_named` and `an_existing_base_keeps_its_tip_and_is_not_pushed`
- [ ] 1.6 Resolve the base in effect in one place; verify with `named_base.rs` `each_task_of_a_goal_has_the_base_of_its_goal` and `an_old_task_in_another_repository_keeps_that_base`
- [ ] 1.7 Keep a named base through an edit of the repository and through a retry, and let work with no named base follow the edit; verify with `named_base.rs` `a_repository_edit_leaves_a_named_base` and `work_with_no_named_base_follows_the_repository`
- [ ] 1.8 Give `GoalDto.base_branch` and `TaskDto.base_branch`, required in OpenAPI, and accept an answer with no such field; verify with `named_base.rs` `a_goal_and_a_task_read_give_the_base_in_effect`, `a_task_list_row_has_no_base` and `the_openapi_schema_requires_the_base_of_an_answer`, and with `a_goal_and_a_task_of_an_older_daemon_decode` in `crates/ariadne-api/src/`
- [ ] 1.9 Start each worktree from the base in effect, and fail a start whose named base is gone with no orphan branch; verify with `named_base.rs` `a_task_starts_from_the_named_base` and `a_deleted_base_fails_the_start_and_names_the_branch`
- [ ] 1.10 Use the base in effect for the stacked start and for the base merge; verify with `stacked_dependencies.rs` `a_stacked_task_starts_from_and_merges_the_named_base`
- [ ] 1.11 Use the base in effect for the diff and the tree; verify with `named_base.rs` `the_diff_of_a_task_leaves_out_the_commits_of_its_named_base`
- [ ] 1.12 Use the base in effect in the `committed` gate, the `merged` gate and the gates of `no_change`; verify with `named_base.rs` `the_committed_gate_reads_the_named_base`, `the_merged_gate_reads_the_named_base` and `no_change_passes_on_the_named_base`
- [ ] 1.13 Open the request of a task onto the base in effect, name it in `base_unmerged`, and use it where the forge does not answer; verify with `workflow_pull_request.rs` `a_request_opens_onto_the_named_base` and `base_unmerged_names_the_named_base`, and with `pull_request_base_fetch.rs` `a_task_request_with_no_forge_answer_reads_the_named_base`
- [ ] 1.14 Name the base in effect in the briefings of the orchestrator, of a column and of a task with no workflow; verify with `prompts.rs` `each_briefing_names_the_base_in_effect` in `crates/ariadne-daemon/src/agents/`
- [ ] 1.15 Land on a base that the remote lacks in the `merge` skill: the local base is the upstream, and the push makes the branch; verify with `operate.rs` `a_landing_makes_a_base_that_the_remote_lacks` and `a_remote_that_does_not_answer_is_not_a_missing_base` in `crates/ariadne-store/src/skill_tests/`, and with `named_base.rs` `the_merged_gate_passes_after_the_first_push_of_the_base`
- [ ] 1.16 Keep a task branch that is the named base of work that has not ended; verify with `named_base.rs` `the_cleanup_keeps_a_branch_that_is_a_base_of_unfinished_work` and `the_cleanup_deletes_a_branch_that_only_ended_work_names`
- [ ] 1.17 Generate `ui/openapi.json` and `ui/src/api/schema.d.ts` again; verify with `npm run typecheck` in `ui/`
- [ ] 1.18 Check that no task path reads the base of the repository by itself; verify that `grep -rn "repo.base_branch\|repository.base_branch" crates/ariadne-daemon/src` names only the resolver and the uses that `design.md` lets stay

## 2. missing-base-branch

- [ ] 2.1 Make an absent base at the tip of the local base of the repository, with no change of the checked-out branch, also in a checkout with no remote; verify with `missing_base.rs` `an_absent_base_is_made_from_the_repository_base` and `a_checkout_with_no_remote_gets_the_branch`, in place of `a_base_that_the_checkout_lacks_is_refused` of item 1.5
- [ ] 2.2 Make a local branch from a base that only the remote has, and push nothing; verify with `missing_base.rs` `a_base_that_only_the_remote_has_becomes_a_local_branch`
- [ ] 2.3 Push a base that the create made where the integration is on, before the answer; verify with `missing_base.rs` `a_new_base_is_on_the_forge_remote_when_the_create_answers` and `a_new_base_is_not_pushed_with_the_integration_off`, against a local bare remote
- [ ] 2.4 Refuse the create with 409, the branch and the cause, and make no goal and no task, where the base cannot be looked up, made or pushed; verify with `missing_base.rs` `a_refused_push_refuses_the_create`, `a_blocked_branch_name_refuses_the_create`, `a_remote_that_does_not_answer_refuses_the_create` and `a_repository_with_no_commit_has_no_tip_for_a_new_base`
- [ ] 2.5 Leave no new local branch after a refused create, and leave a branch from before it; verify with `missing_base.rs` `a_refused_create_leaves_no_new_branch`, which covers a refused push and an unknown workflow, and `a_refused_create_leaves_an_existing_branch`
- [ ] 2.6 Make one branch for creates at the same time; verify with `missing_base.rs` `two_creates_at_once_make_one_base`

## 3. named-base-cli

- [ ] 3.1 Send `goal create --base`, also with `--from-issue`, and print the refusal of the daemon; verify with `commands/goal.rs` `a_goal_create_sends_its_base` and `a_refused_base_prints_the_message_of_the_daemon` in `crates/ariadne-cli/src/`
- [ ] 3.2 Send `task create --base` with no goal; verify with `crates/ariadne-cli/tests/task_create.rs` `a_goal_less_task_sends_its_base`
- [ ] 3.3 Refuse `--base` with a goal, and send nothing; verify with `task_create.rs` `a_goal_task_takes_no_base_flag`
- [ ] 3.4 Show the base in effect in `goal ls` and `goal inspect`, and the base of the repository for a goal of an older daemon; verify with `commands/goal.rs` `the_goal_views_name_the_base_in_effect` and `a_goal_of_an_older_daemon_shows_the_repository_base`
- [ ] 3.5 Print `base` after `branch` in `task inspect`, and no such line for a review task, a babysit task or a task of an older daemon; verify with `commands/task.rs` `task_inspect_names_the_base_in_effect` and `an_operation_task_and_an_older_task_print_no_base`
- [ ] 3.6 Document `--base` on both commands in `docs/cli.md`; verify that `grep -n -- "--base" docs/cli.md` finds both

## 4. named-base-desktop

- [ ] 4.1 Add the field `Base branch` to the New dialog on Goal and on Task, and none on Session; verify with `ui/src/features/new/new-dialog.test.tsx` "sends the base of a goal and of a task" and "has no base field on Session"
- [ ] 4.2 Send no base for an empty field, and trim a name; verify with `new-dialog.test.tsx` "sends no base for an empty field" and "trims the base"
- [ ] 4.3 Show the base of the picked repository as the placeholder; verify with `new-dialog.test.tsx` "shows the base of the picked repository as the placeholder"
- [ ] 4.4 Keep the text through a change of repository, host and kind, and do not save it; verify with `new-dialog.test.tsx` "keeps the base through a change of repository, host and kind" and `last-choices.test.tsx` "does not keep the base of the last goal"
- [ ] 4.5 Show a refused base in the dialog with the text kept; verify with `new-dialog.test.tsx` "shows the reason of a refused base and keeps the text"
- [ ] 4.6 Show the field whole in a window of 900 by 600 pixels; verify with `new-dialog.browser.test.tsx` "shows the base field whole in the smallest window"
- [ ] 4.7 Show the base in effect in the goal facts and the goal tooltip, and the base of the repository for a goal of an older host; verify with `ui/src/features/goals/goal-panel.test.tsx` "shows the named base of the goal" and "shows the repository base of a goal of an older host", and `goal-board.test.tsx` "names the base of the goal in its tooltip"
- [ ] 4.8 Add the fact `Base` after `Branch` in the task panel, and none for a review task, a babysit task or a task of an older host; verify with `ui/src/features/tasks/task-panel.test.tsx` "shows the base of the task after its branch" and "shows no base for a request operation or an older host"
- [ ] 4.9 Read the goals and the tasks again after an edit of a repository; verify with `ui/src/events/dispatch.test.ts` "reads the tasks again when a repository changes"
- [ ] 4.10 Keep the base of the repository in the Repositories screen and in the repository picker; verify with `ui/src/features/repositories/repositories-page.test.tsx`, which exists

## 5. named-base-hosts

- [ ] 5.1 Advertise `named-base-v1`; verify with `remote_tasks.rs` `the_protocol_lists_named_base_support`
- [ ] 5.2 Store the named base with a source reference in a migration; verify with `named_base_migration.rs` `existing_references_have_no_named_base` in the store tests and `scripts/check-migrations.sh`
- [ ] 5.3 Send the named base with the draft of a goal task and of a goal-less task, and send none for other work; verify with `remote_tasks.rs` `a_draft_carries_the_named_base` and `a_draft_with_no_named_base_has_no_such_field`
- [ ] 5.4 Send the named base with a linked goal, and keep that of the goal in a repeated create; verify with `far_tasks.rs` `a_linked_goal_carries_the_named_base` and `linked_goals.rs` `a_repeated_linked_create_keeps_the_named_base`
- [ ] 5.5 Start the branch on the worker at the fetched named base, and use it for the gates, the diff and the request; verify with `remote_tasks.rs` `a_worker_runs_a_task_on_the_named_base`, with the worker repository on another base, and `a_goal_less_remote_task_compares_with_the_fetched_base`, with no local branch of that name
- [ ] 5.6 Make no base on a worker, and fail a start whose remote lacks it with the name of the branch; verify with `remote_tasks.rs` `a_worker_makes_no_base_branch` and `a_base_that_the_remote_lacks_fails_the_start_on_a_worker`
- [ ] 5.7 Leave a host with no support out of the placement, and name the capability in its reason; verify with `placement.rs` `a_named_base_goes_to_no_host_without_support` and `a_task_with_no_named_base_still_goes_to_an_older_host`
- [ ] 5.8 Refuse a create and a move that name such a host with 409 and the upgrade, and report it in the check of a plan; verify with `remote_tasks.rs` `a_create_on_a_host_without_named_base_support_is_refused`, `task_moves.rs` `a_move_to_a_host_without_named_base_support_is_refused` and `plan_documents.rs` `a_host_without_named_base_support_is_a_problem`
- [ ] 5.9 Fail a legacy far task of a goal with a named base before its send to such a host; verify with `far_tasks.rs` `a_legacy_far_task_with_a_named_base_needs_support`
- [ ] 5.10 Keep the named base through moves between `local` and workers, also for a branch that was never pushed; verify with `task_moves.rs` `a_moved_task_keeps_its_named_base` and `a_moved_branch_never_pushed_restarts_from_the_named_base`
- [ ] 5.11 Give `base_branch` in a projection before the first answer and for a worker of an older release; verify with `remote_tasks.rs` `a_projection_always_has_a_base`
- [ ] 5.12 Take a draft of a source of an older release on the base of the worker's repository; verify with `remote_tasks.rs` `a_draft_of_an_older_source_uses_the_repository_base`

## 6. archive-named-base

- [ ] 6.1 Check that each test that a finished item names exists, except `a_base_that_the_checkout_lacks_is_refused`, which item 2.1 replaces; verify with one `grep -rn "<name>" crates ui/src` for each name
- [ ] 6.2 Explain a named base, its creation, its push and the first landing on it in `docs/how-it-works.md`, with the limit of the `Closes` line; verify that `grep -n "named base" docs/how-it-works.md` finds it
- [ ] 6.3 Explain a named base on another host and the upgrade of an older worker in `docs/hosts.md`; verify that `grep -n "named base" docs/hosts.md` finds it
- [ ] 6.4 Give the named base in each page that tells the user to register a checkout again for another base, such as `docs/forge.md`; verify with `grep -rn "base branch" docs` and a read of each match
- [ ] 6.5 Resolve each relative link of the changed pages; verify that the target of each one exists, as `docs/AGENTS.md` asks
- [ ] 6.6 Add the named base to the `## Purpose` of `goal-and-task-lifecycle` and of `repositories-branches-and-worktrees`, by hand and in the commit of the archive; verify with `scripts/openspec.sh validate --all --strict`

Workflow follow-up, when each item above is `- [x]`:

- Archive with `scripts/openspec.sh archive add-named-base-branch --yes`, and then
  run `scripts/openspec.sh validate --all --strict`.
