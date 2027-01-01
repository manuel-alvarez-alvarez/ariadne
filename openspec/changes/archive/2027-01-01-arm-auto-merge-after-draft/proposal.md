# Proposal

## Why

Every request a task opens is a draft (`pull-requests`, "Draft request of a
task"), and GitHub refuses `enablePullRequestAutoMerge` on a draft. The daemon
asks once, while the request is still a draft, so a repository with
`auto_merge` on gets the error "Pull request is a draft", spends its single
attempt, and the user has to merge by hand.

## What Changes

- The daemon makes no auto-merge request while the request is a draft, and
  spends no attempt on it.
- The daemon makes its one auto-merge request at the first read that shows the
  request out of draft, whoever marked it ready.

In scope: when the auto-merge request is made. Out of scope: how a draft is
marked ready (`pull-requests`, "Draft marked ready from evidence"), the single
attempt, the title check, and what a refusal records.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pull-requests`: "Auto-merge request" waits for the request to leave draft.

## Impact

- `crates/ariadne-daemon/src/scheduler/pull_requests.rs`: the auto-merge pass.
- `crates/ariadne-daemon/tests/it/workflow_pull_request.rs`: its tests.
- No API, schema or stored data changes.
