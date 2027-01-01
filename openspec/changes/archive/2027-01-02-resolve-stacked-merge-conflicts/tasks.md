# Tasks

Run the Rust tests with `cargo nextest run -p <crate> -E 'test(<name>)'`. The
daemon tests without another path are in
`crates/ariadne-daemon/tests/it/stacked_dependencies.rs`.

## 1. Keep the conflict

- [x] 1.1 Add the table `task_merge_conflicts` and its reads and writes in the store, with the rows of a start in the transaction of the start; verify with `crates/ariadne-store/tests/store.rs` `a_start_replaces_the_merge_conflicts_of_the_start_before` and `scripts/check-migrations.sh`
- [x] 1.2 Merge every branch, abort each merge that conflicts, and answer its name, commit and files; verify with `every_branch_and_every_file_in_conflict_is_named`
- [x] 1.3 Keep an open merge and an uncommitted edit of an agent; verify with `a_merge_that_an_agent_left_open_survives_the_retry` and `a_retried_task_with_an_uncommitted_edit_starts_with_the_conflict`

## 2. Give it to the agent

- [x] 2.1 Write the text that names the branches and the fenced files; verify with `a_merge_conflict_names_each_branch_and_fences_its_files` in `crates/ariadne-daemon/src/agents/prompts.rs`
- [x] 2.2 Start a stacked task with its conflict, also on a retry, and fail no dependent; verify with `upstream_branches_that_conflict_start_the_dependent_with_the_conflict` and `a_retried_task_whose_work_conflicts_starts_with_the_conflict`
- [x] 2.3 Keep a task with a base conflict in its request column, and refuse the request until the base is merged; verify with `a_base_that_conflicts_goes_to_the_agent_of_the_request_column`
- [x] 2.4 Give an open conflict again after a restart; verify with `a_restart_gives_the_agent_an_open_conflict_again` and `a_restart_before_the_briefing_keeps_the_conflict`
- [x] 2.5 Correct the account of a conflict in `docs/how-it-works.md`; verify that its relative links resolve
