## 1. Auto-merge waits for the draft

- [x] 1.1 Make no auto-merge request and claim no attempt while the request
  reads as a draft; arm it at the first read out of draft. Proof:
  `cargo nextest run -p ariadne-daemon -E 'test(/^workflow_pull_request::auto_merge/)'`,
  with the new test
  `workflow_pull_request::auto_merge_waits_for_a_draft_to_be_marked_ready`.
