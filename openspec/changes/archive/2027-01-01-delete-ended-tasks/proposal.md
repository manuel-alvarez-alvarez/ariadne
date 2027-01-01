# Proposal

## Why

A failed task stays on the Active view of the goals board, among the tasks that
agents work on, until somebody retries or cancels it. Nothing works on it, and
the user cannot delete it: only a whole ended goal can be deleted, and a task
with no goal never.

## What Changes

- The Active view hides failed tasks, in a goal or with none, as it hides
  finished and cancelled ones. The other views show them.
- The `live` task list leaves out failed tasks with no goal.
- The user can delete a failed, a finished or a cancelled task, from the task
  menu, with `ariadne task rm`, or with `DELETE /v1/tasks/{id}`.
- The deletion of a far task also deletes the copy on its worker.
- A new event, `task_deleted`, says that a task is gone.

In scope: one task at a time. Out of scope: a deletion of many tasks, a
deletion by age, the removal of the branch and the worktree of a deleted task,
and the needs-attention item of a failed task, which still asks for a decision.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-app`: the Active view, and Delete task in the task menu.
- `goal-and-task-lifecycle`: the deletion of a task.
- `http-api-event-stream-and-usage`: the `live` filter, the route and the event.
- `hosts`: the deletion of a far task.
- `command-line-interface`: `task rm`.
- `needs-attention`: the event that takes the item of a deleted task away.

## Impact

- A new route and a new event kind in the API. No schema change.
- A worker with an older Ariadne refuses the deletion, and the refusal says to
  upgrade it.
