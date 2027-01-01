## Context

`goal_repositories` joins goals and repositories. `list_goal_repositories`
reads it in the order of path and base branch, and most readers take the first
row. A task has its own `repo_id`, and every start, worktree, diff, landing and
move of a task reads that value and not the repositories of the goal. Only three
checks compare the two: the task create, the store insert and the approval of a
plan.

A goal reads its repository live: an edit of the repository shows in the goal.
Shipped migrations never change, so the store change is a new migration. Foreign
keys are off while a migration runs, and the open checks them after it.

## Goals / Non-Goals

**Goals:** one repository in the API, the store and the plan document; an upgrade
that loses no goal and no task; an old task that runs to its end on each host.

**Non-Goals:** a new repository for an existing goal, a split of an old goal into
two, and support of the old request format.

## Decisions

### The contract of the API

`CreateGoalRequest.repository_id: String` and `GoalDto.repository:
RepositoryDto`. The request already denies unknown fields, so `repository_ids`
is refused by name with no new code.

*Alternative:* accept both fields for one release. Two fields need a rule for a
request with both, and a list of two has no right answer.

### The contract of the store

The column `goals.repository_id` refers to `repositories (id)`, and the table
`goal_repositories` goes. `NewGoal` has `repository_id: String`. The delete check
of a repository counts `goals.repository_id`, with an index on that column.

*Alternative:* keep the table with a unique index on `goal_id`. Each read then
still joins and still handles a list.

### The migration

Each old goal keeps its first repository by path and then base branch, the order
that `list_goal_repositories` has now:

```sql
ALTER TABLE goals ADD COLUMN repository_id TEXT REFERENCES repositories (id);
UPDATE goals SET repository_id = (
    SELECT r.id FROM goal_repositories gr
      JOIN repositories r ON r.id = gr.repository_id
     WHERE gr.goal_id = goals.id
     ORDER BY r.path, r.base_branch LIMIT 1);
DROP TABLE goal_repositories;
CREATE INDEX idx_goals_repository ON goals (repository_id);
```

`(path, base_branch)` is unique, so the order has one first row. That repository
is the one that the orchestrator runs in, so a live goal keeps its checkout and
its permission mode. The migration changes no row of `tasks`,
`source_task_references` or `repositories`.

The column is nullable in SQL, because SQLite adds no `NOT NULL` column without a
default. The one insert always writes it, and every release wrote one or more
rows of `goal_repositories` in the transaction of the goal. A test fixture that
inserts a goal with no such row gets one.

*Alternative:* rebuild `goals` with `NOT NULL`. It copies every goal and each
index for a rule that the one insert already keeps.

*Alternative:* one new goal for each other repository. It would need an
orchestrator and a plan that no user approved.

### An old task in another repository on its own host

It keeps its `tasks.repo_id`, and no step of its run reads the repository of the
goal:

1. A `pending` or `ready` task starts. Its worktree and its branch come from its
   own repository.
2. Its columns, its diff and its `repo` label use its own repository, and so does
   the request or the landing where its workflow has one. The gates of its
   workflow do not change.
3. A retry, an edit and a move check the repository of the task alone. So no
   check against the repository of the goal goes into them.
4. A dependency waits for `finished` where the repositories of its two tasks
   differ. Where both tasks are in the same other repository, the usual rule of
   the stacked start applies: the dependent gets its own branch from the base of
   that repository, with the branch of the upstream merged into it. The
   scheduler already compares the `repo_id` of the two tasks, and not the
   repository of the goal.
5. The delete of its repository is refused while the task is there, because the
   delete check also counts tasks.

The check against the repository of the goal stays in the create of a task and in
the approval of a plan, which make new tasks only.

### An old task in another repository on another host

- **A referenced task** (`remote-tasks-v1`): the worker holds the repository and
  the execution context of the task, and it has no goal. The source row keeps its
  `repo_id`. Nothing changes.
- **A legacy far task that was sent:** the host has it in a linked goal. The
  upgrade of the host keeps the first repository of that goal, and the task keeps
  its own `repo_id`. The source follows the task by its id.
- **A legacy far task that was not sent:** the source sends `repository_id` with
  the repository of that task, as the host names it. The host answers the
  `active` linked goal where there is one, in whatever repository. The task
  create then names its own `repo_id` with `origin_task_id`, and the linked goal
  accepts it. So a create with an `origin_task_id` skips the check against the
  repository of the goal, and that check alone. An ended linked goal still
  refuses a new task with `409`, and a repeated create still answers the task that
  the host holds.
- **A move to another host:** the source checks that the new host has the
  repository of the task, as it does now.

*Alternative:* one linked goal for each repository. The rule is one linked goal
for each origin goal, and the end of a goal closes the linked goals by that rule.

### The end of a linked goal on a host of the other release

The daemon that ends a goal reads the linked goals of its host. It needs `id`,
`status` and `linked` only, so it decodes these fields and not a whole `GoalDto`.
A host of an older release, whose goals have no `repository`, then still gets the
end of its linked goals.

### The plan document

The parser has no `Repository:` field. It reports the line with a message that
says to remove it, because the goal has one repository. The approval checks the
last revision again, so a revision from before the upgrade is refused with the
same message. No stored revision changes.

### The desktop app

The New dialog uses the single form of the repository field on each kind. The
saved choices keep their shape, and the app reads the first saved repository of a
goal, as it does for a session. So an upgrade needs no change of
`ariadne.settings`.

## Risks / Trade-offs

- A goal in planning with a plan over two repositories cannot be approved as it
  is → the problem names each line. The user keeps the tasks of one repository
  and makes a second goal for the other.
- An older source and a new host, or the reverse, cannot send a legacy far task:
  the host refuses the goal request → the far task fails with the words of the
  host ("Refusal of the host"). The user upgrades the older daemon and retries
  the task. Referenced tasks send no goal request, so they do not have this
  problem.
- The CLI cannot decode a goal of a host of an older release → the user upgrades
  that host. The desktop app shows such a goal without its repository.
- The upgrade removes the link of a goal to its other repositories, and an older
  release cannot open the database → the repositories and the tasks stay. Only a
  copy of the database from before the upgrade goes back.
- `api-contract` lands before `store-model`, so for a time an old goal with two
  repositories shows the first one only → both use one order, so the migration
  keeps the repository that the API already shows.
