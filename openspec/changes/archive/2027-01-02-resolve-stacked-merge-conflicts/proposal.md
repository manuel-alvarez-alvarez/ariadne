# Proposal

## Why

A task that starts on the branches of its upstreams fails when a merge of the
daemon conflicts: an upstream branch at its start, or the base branch at its
request column. Its failure then fails every task that depends on it. A retry
runs each column again, and stops on the same conflict where the branch already
holds work. On one goal this failed six tasks in an hour, and a person had to
merge each branch by hand. An agent of the task can resolve the conflict where
it happens.

## What Changes

- An upstream branch that conflicts at a stacked start no longer fails the task.
  The task starts on its first column, and the agent of that column merges the
  branch. This also holds for a retried task whose branch holds work already.
- A base branch that conflicts at the request column no longer fails the task.
  The task stays in that column, and the agent of the column merges the base
  before it opens the request.
- The briefing of that agent names each branch in conflict, its commit and each
  file in conflict.
- The daemon keeps the conflict until the branch holds the merge, so a restart
  gives it to the agent again.
- The daemon leaves alone a merge that an agent left open in the worktree.

In scope: the two merges that the daemon makes into the branch of a stacked
task. Out of scope: when a stacked task starts, the failure of a task whose
upstream failed or was cancelled, the merge of a request, and any check that the
agent resolved the conflict before it completes its first column.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `goal-and-task-lifecycle`: an upstream conflict starts the task, and no longer
  fails it or tells the orchestrator.
- `workflows`: a base conflict keeps the task in the request column, and the
  column gets the conflict in its briefing and after a restart.
- `repositories-branches-and-worktrees`: the task branch stays after a start in
  conflict, and the daemon keeps the work that an agent left in the worktree.
- `prompts-and-simplified-technical-english`: the files of a conflict are fenced,
  and the text that names them is Simplified Technical English.

## Impact

- The scheduler, the launcher and the git code of the daemon.
- One new table in the database.
- No change of the HTTP API, the CLI or the desktop app.
