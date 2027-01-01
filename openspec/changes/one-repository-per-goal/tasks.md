The tests below are new or renamed, unless the item says that the test exists.
Each section is one task of the goal, with the same key. Run the Rust tests with
`cargo nextest run -p <crate> -E 'test(<name>)'` and the UI tests with
`npx vitest run <path>` from `ui/`.

## 1. api-contract

Item 1.5 moves to the store-model column. The existing store adds repository
references on linked goal replay and uses those references to admit linked tasks.

- [x] 1.1 Replace `CreateGoalRequest.repository_ids` with `repository_id: String` and `GoalDto.repos` with `repository: RepositoryDto`; verify with `goal_repositories.rs` `a_goal_create_takes_one_repository_id_and_refuses_a_list` and `a_goal_carries_its_repository_as_registered` in the daemon tests
- [x] 1.2 Refuse an unknown and an absent repository; verify with `goal_repositories.rs` `a_goal_cannot_be_created_on_an_unknown_repository`, which exists, and `a_goal_create_with_no_repository_names_the_field`
- [x] 1.3 Describe both fields in OpenAPI; verify with `goal_repositories.rs` `the_openapi_schema_requires_the_repository_of_a_goal`
- [x] 1.4 Create each task of a goal in its repository, and refuse a different `repo_id`; verify with `goal_repositories.rs` `a_new_task_works_in_the_repository_of_its_goal`
- [ ] 1.5 Answer a repeated linked create with no new repository, and accept a linked task in each registered repository; verify with `linked_goals.rs` `a_repeated_linked_create_keeps_the_repository_of_the_goal`, `a_linked_goal_takes_a_linked_task_in_another_repository`, `an_ended_linked_goal_refuses_a_new_task_in_another_repository` and `a_repeated_task_create_in_another_repository_answers_the_held_task`
- [x] 1.6 Send `repository_id` with a legacy far task; verify with `far_tasks.rs` `a_far_task_in_another_repository_joins_the_same_linked_goal`, in place of `a_repository_set_up_later_joins_the_same_linked_goal`
- [x] 1.7 Read `id`, `status` and `linked` alone where the daemon ends a linked goal; verify with `far_tasks.rs` `a_linked_goal_of_an_older_host_still_ends`
- [x] 1.8 Take the briefing, the checkout, the permission mode and the `repo` label from the repository of the goal; verify with `prompts.rs` `the_orchestrator_sees_its_repository_and_no_id` in `crates/ariadne-daemon/src/agents/`, and with `goal_planning.rs` `an_orchestrator_runs_in_the_checkout_and_the_mode_of_its_repository` and `metrics.rs` `a_goal_is_counted_under_its_repository` in the daemon tests
- [x] 1.9 Take `goal create --repo` one time, show one repository in `goal ls` and `goal inspect`, and complete `task create --repo` from `repository`; verify with `cli/tests.rs` `a_goal_takes_one_repository_flag` and `commands/goal.rs` `goal_inspect_names_the_repository_by_path_branch_and_id` in `crates/ariadne-cli/src/`
- [x] 1.10 Correct the description of `repo_id` in the `create_task` tool, which speaks of a goal in several repositories; verify that `grep -rn "works in several" crates/ariadne-cli/src` finds nothing
- [x] 1.11 Generate the API schema of the app again; verify with `npm run typecheck` in `ui/`
- [x] 1.12 Take one repository in the New dialog on Goal, and the first one of a saved goal; verify with `new-dialog.test.tsx` "takes one repository for a goal, and sends its id", `last-choices.test.tsx` "opens on the first repository of a goal that an older app saved" and `new-dialog-hosts.test.tsx` "asks for another repository when the new host lacks the saved one"
- [x] 1.13 Show the repository of the goal in the task form, the goal panel and the goal line; verify with `task-form-dialog.test.tsx` "shows the repository of the goal, and allows no change", `goal-panel.test.tsx` "shows the repository of the goal on the full width" and "shows a goal of an older host without its repository", and `goal-board.test.tsx` "names the one repository in the tooltip of a goal"
- [x] 1.14 Correct `docs/how-it-works.md`, `docs/workflows.md`, `docs/permissions.md` and `docs/cli.md`; verify that `grep -rn "first repository" docs` finds nothing

## 2. store-model

- [ ] 2.1 Add the migration that fills `goals.repository_id` and drops `goal_repositories`; verify with `crates/ariadne-store/tests/goal_repository_migration.rs` `each_goal_keeps_its_first_repository_by_path_and_base_branch` and `scripts/check-migrations.sh`
- [ ] 2.2 Keep every repository and every task through the migration; verify with `goal_repository_migration.rs` `a_task_in_another_repository_keeps_it`
- [ ] 2.3 Create and read a goal with `repository_id`, in the batched read too; verify with `store.rs` `a_goal_reads_its_repository_live` and `a_goal_needs_a_repository_that_exists` in the store tests
- [ ] 2.4 Count `goals.repository_id` in the delete check of a repository; verify with `store.rs` `a_repository_a_goal_holds_cannot_be_deleted` in the store tests, which exists
- [ ] 2.5 Run an old task in another repository to its end on its own host, with the gates of its workflow; verify with `goal_repositories.rs` `an_old_task_in_another_repository_lands_there_under_the_merged_gate`, `an_old_task_in_another_repository_finishes_with_no_gate` and `a_failed_old_task_retries_in_its_own_repository` in the daemon tests
- [ ] 2.6 Hold a dependent until an old upstream in a different repository is `finished`, and start it where both old tasks are in the same one, on its own branch from the base with the upstream branch merged into it; verify with `stacked_dependencies.rs` `old_tasks_stack_only_in_the_same_repository`, which covers both cases
- [ ] 2.7 Run an old task in another repository on another host; verify with `task_moves.rs` `an_old_task_moves_to_a_host_with_its_own_repository` and `far_tasks.rs` `an_unsent_far_task_in_another_repository_runs_on_its_host`
- [ ] 2.8 Remove `goal_repositories` from `bench/performance-review/make_home.py`; verify that `grep -rn "goal_repositories" bench crates/*/src` finds nothing

## 3. plan-document

- [ ] 3.1 Report a `Repository:` line of a task as a problem that says to remove it; verify with `plan_document.rs` `a_repository_line_is_a_problem` in `crates/ariadne-core/src/`
- [ ] 3.2 Put each task of a plan in the repository of the goal, and remove the lookup by name; verify with `plan_approval.rs` `each_task_of_a_plan_works_in_the_repository_of_the_goal` in the daemon tests
- [ ] 3.3 Refuse the approval of an old revision with such a line; verify with `plan_approval.rs` `an_old_revision_with_a_repository_line_is_refused_at_the_approval`
- [ ] 3.4 Remove the line and its rule from the supplement of the orchestrator, and speak of one repository in the `orchestration` skill; verify with `defaults.rs` `the_plan_form_has_no_repository_line` in `crates/ariadne-store/src/`, and `cargo nextest run -p ariadne-store -E 'test(/skill_tests/)'`

## 4. archive

- [ ] 4.1 Find each rule on several repositories of a goal that is left; verify that `grep -rniE "first repository|repository_ids|goal_repositories" crates/*/src ui/src docs openspec/specs` names only the refusal of the old field and the filter of the learned approvals
- [ ] 4.2 Check that each test that a finished item names exists; verify with one `grep -rn "<name>" crates ui/src` for each name
- [ ] 4.3 Archive the change; verify with `scripts/openspec.sh archive one-repository-per-goal --yes` and `scripts/openspec.sh validate --all --strict`
