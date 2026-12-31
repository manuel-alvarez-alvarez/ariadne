## 1. The page in the store

- [x] 1.1 Add migration `0071_session_listing.sql` with the keys and the indexes; verify with `scripts/check-migrations.sh` and `session_page::tests::a_stored_time_has_the_key_of_the_moment_that_the_daemon_reads`
- [x] 1.2 Read each page and each cursor range from an index; verify with `session_page::tests::an_index_gives_the_order_of_every_session`, `session_page::tests::an_index_gives_the_order_of_the_live_sessions_and_their_count`, `session_page::tests::an_index_gives_the_order_of_the_sessions_of_one_status` and `session_page::tests::an_index_gives_the_order_of_the_sessions_of_a_goal`
- [x] 1.3 Filter, sort, count and cut the page in the store; verify with `session_list::the_moment_of_the_activity_orders_the_rows_whatever_its_text`, `session_list::every_form_of_a_time_places_its_row_by_its_moment`, `session_list::dir_matches_whole_path_parts_however_either_side_is_written`, `session_page::tests::a_directory_holds_the_paths_that_start_with_its_parts`, `session_list::the_agent_is_what_the_model_names_before_its_first_colon`, `session_list::q_matches_the_title_of_the_task_the_goal_or_the_request` and `session_list::a_row_that_q_kept_shows_the_title_that_it_matched`

## 2. The listing of the daemon

- [x] 2.1 Read the parts of a page in one batch; verify with `session_list::a_page_runs_as_many_queries_for_many_sessions_as_for_few` and `session_list::each_row_of_a_page_has_its_own_usage_and_step`
- [x] 2.2 Load no row beyond the page; verify with `session_list::a_page_loads_as_many_rows_whatever_the_daemon_holds`
- [x] 2.3 Merge the far rows with the page of the store; verify with `far_tasks::source_references::far_rows_stand_between_local_rows_in_the_order_of_their_activity` and `far_tasks::source_references::pages_and_total_cover_the_merged_local_and_far_rows`
