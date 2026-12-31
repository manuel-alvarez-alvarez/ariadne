## 1. The page in the store

- [x] 1.1 Add migration `0071_session_listing.sql` with the two keys and the two indexes; verify with `scripts/check-migrations.sh`, `session_page::tests::an_index_gives_the_order_of_the_listing` and `session_page::tests::an_index_gives_the_sessions_of_a_goal_in_the_order_of_the_listing`
- [x] 1.2 Filter, sort, count and cut the page in the store; verify with `session_list::the_moment_of_the_activity_orders_the_rows_whatever_its_text`, `session_list::dir_matches_whole_path_parts_however_either_side_is_written`, `session_list::the_agent_is_what_the_model_names_before_its_first_colon` and `session_list::q_matches_the_title_of_the_task_the_goal_or_the_request`

## 2. The listing of the daemon

- [x] 2.1 Read the parts of a page in one batch; verify with `session_list::a_page_runs_as_many_queries_for_many_sessions_as_for_few` and `session_list::each_row_of_a_page_has_its_own_usage_and_step`
- [x] 2.2 Load no row beyond the page; verify with `session_list::a_page_loads_as_many_rows_whatever_the_daemon_holds`
- [x] 2.3 Merge the far rows with the page of the store; verify with `far_tasks::source_references::far_rows_stand_between_local_rows_in_the_order_of_their_activity` and `far_tasks::source_references::pages_and_total_cover_the_merged_local_and_far_rows`
