## 1. Requests in other files

- [x] 1.1 Count the compaction requests of Claude Code. Verify with
  `transcript::tests::a_claude_compaction_counts_once_at_its_own_model` and
  `transcript::tests::a_resumed_claude_launch_leaves_an_earlier_compaction_out`.
- [x] 1.2 Count the subagents of a Codex session. Verify with
  `transcript::tests::a_codex_launch_counts_the_subagents_of_its_session`,
  `transcript::tests::a_resumed_codex_launch_leaves_earlier_subagents_out` and
  `transcript::tests::a_codex_launch_that_a_daemon_takes_over_counts_its_own_rollout_once`.
- [x] 1.3 Keep a launch that an earlier daemon saved on the files it read.
  Verify with `transcript::tests::a_launch_saved_by_an_earlier_daemon_keeps_its_files`.

## 2. Requests that were dropped

- [x] 2.1 Read each transcript when its agent ends. Verify with
  `transcript_usage::a_failed_turn_keeps_the_requests_written_before_it_ended`.
- [x] 2.2 Add separate reasoning to the output. Verify with
  `acp::tests::reasoning_apart_from_the_output_is_output`.
- [x] 2.3 Correct the known gaps of `http-api-event-stream-and-usage`. Verify
  with `scripts/openspec.sh validate --all --strict`.
