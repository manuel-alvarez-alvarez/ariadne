# Design

## Context

A far task has two records: the reference of its source, and the copy that its
worker runs. The proposal and the specs say what a deletion does; this says how
the two records go.

## Decisions

- **The worker goes first.** The source asks the worker for
  `DELETE /v1/remote-tasks/{id}` and drops its reference after the answer. The
  other order would leave a copy that no source names. A 404 counts as deleted,
  so a repeat after a lost answer succeeds.
- **The worker records a revocation with the deletion**, as a move does, so a
  create that arrives late makes no copy.
- **The checks run in the write transaction too.** The handler checks before it
  stops an agent or calls a worker, and the store checks again in the write, so
  a retry or a new dependency in between wins.
- **The branch and the worktree stay**, as with the deletion of a goal. The
  alternative, to remove them, can lose work that was never committed.

## Risks

- An older worker does not know the route and answers 405. The source turns it
  into a refusal that asks for an upgrade, and keeps the task.
- A client that does not know `task_deleted` keeps the row until it reads its
  list again. A goal task also publishes `goal_updated`.
