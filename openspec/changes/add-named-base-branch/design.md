# Design

## Context

Each use of the base reads `repositories.base_branch` at the moment of the use. No
goal and no task stores a base. A task has its own `repo_id`, which is the
repository of its goal except for some tasks from before the one-repository
upgrade. A worker holds a remote task with no goal row, and a source holds a far
task as a reference with no task row.

`proposal.md` has the motivation, and the deltas have the behavior.

## Goals / Non-Goals

**Goals:** one place that resolves the base in effect; no change for work with no
named base; no branch of the user that moves by surprise.

**Non-Goals:** a stored base for work with no named base, and a route that lists
branches.

## Decisions

### Nullable columns and one resolver

`goals.base_branch` and `tasks.base_branch` are nullable, and hold a named base
alone. One function resolves the base in effect of a task, and each use on a task
path calls it:

```
task.base_branch, else goal.base_branch, else repository(task.repo_id).base_branch
```

A goal task on its own daemon leaves its column null. The copy of a goal task on a
worker sets it, because the worker has no goal row. A goal resolves in the same way
from its own column and repository.

*Alternative:* store the base in effect at the create for all work. Work with no
named base would then no longer follow an edit of its repository, which is a change
that the user did not want.

*Alternative:* copy the base of the goal into each task. Two rows would hold one
fact that cannot differ.

### Work with no named base follows the repository

The old text of "Tasks under way after a base branch edit" said that a task keeps
its base. The daemon keeps only its branch: the diff, the gates, the landing and
the request read the repository again. The user chose to keep that behavior and to
correct the text.

### Each use of `base_branch` in the code

Uses that change to the base in effect:

| Use | Place |
| --- | --- |
| Start of a worktree, local and linked | `launcher.rs` `task_worktree` |
| Cleanup of a task branch | `launcher.rs`, the guard on `repo.base_branch` |
| Base merge of a stacked task | `scheduler/tasks.rs` `hold_request` |
| Diff, commit gate, no-change gates, explanation | `http/channel.rs` `task_base` |
| Merged gate and its refusal | `http/steps.rs` |
| Request of a task and `base_unmerged` | `http/channel.rs` |
| Request of a task with no forge answer | `http/pull_requests.rs` `held_base` |
| Briefings of the orchestrator, a column and a stepless task | `agents/prompts.rs` |
| Draft and move | `http/source_tasks.rs`, `http/moves.rs`, `far.rs` |
| `goal inspect` | `commands/goal.rs` `goal_repo_label` |
| Goal facts and goal tooltip | `goal-panel.tsx`, `goal-board.tsx` |

`task_worktree` and `task_base` find a linked task by `goal.origin_goal_id`, which
is empty for a remote task without a goal. Both must also take each task that has a
`remote_task_context`. Else such a task starts at, and compares against, a local
branch that the worker does not have.

`goal ls` prints the path of the repository alone, and stays so. Its `repo` column
has 40 characters and is cut at the end, so a base after the path would be lost
first.

Uses that stay, because they are about the base of a repository:

- the registration, its edit and its unique pair: `http/repositories.rs`, the
  `repositories` store, `http/convert.rs`
- the unborn base of a checkout, which only its repository can have: the check of a
  create in `http/repositories.rs` and the start of a worktree in `launcher.rs`
- the cleanup in `launcher.rs`, which never deletes the base of the repository
- the pairing, the digest, the clone and the setup of hosts: `hosts/sync.rs`,
  `sync_digest.rs`, `hosts/clone.rs`, `hosts/setup/repositories.rs`. The worker
  fetches a named base by its name, so the base of its own checkout does not matter
- `repo` commands, and the names that the CLI gives a repository to resolve or to
  complete: `commands/repo.rs`, `resolve.rs`, `complete.rs`, the lookup in
  `commands/goal.rs`
- the Repositories screen, its form, `pairing.ts` and the options of the repository
  picker

Uses that stay, because they read the base that the forge gives for a request:

- `forge/`, `scheduler/pull_requests.rs`, the request reads of
  `http/pull_requests.rs`, `review_worktree` in `launcher.rs`, the reviewer and
  keeper briefings, `commands/pr.rs` and `pull-request-panel.tsx`. A request that a
  task opened has the base in effect there, because it was opened onto it

Each other match is a fixture or a test. No view of the terminal console shows a
base, so the console does not change.

### Order of a create

1. Run each other check of the create: fields, workflow, staffing, host and its
   capability.
2. Check the name with `is_valid_branch_name`.
3. Where the local branch exists, or is the unborn base of the repository, stop
   here with no network call.
4. Read the remote with `git ls-remote --heads`. A failed read refuses the create,
   and a checkout with no such remote skips the step.
5. Make the local branch: at the fetched remote tip, else at the tip of the local
   base of the repository. Use `git branch` with no checkout and no tracking.
6. Where the branch came from the repository base and the integration is on, push
   `refs/heads/<base>` to the forge remote, never with force.
7. Insert the goal or the task.

Steps 3 to 7 hold the lock on the Git common directory, so two creates make one
branch and a refused create never deletes the branch of another. Where step 6 or 7
fails, delete the local branch with `git update-ref -d` and the commit that step 5
gave, so a branch that moved stays. Run Git with no terminal prompt.

*Alternative:* make the branch at the first start. The user would then see a wrong
name or a refused push only later, in a task that fails.

*Alternative:* take the remote tip of the repository base. A local task starts at
the local base today, and a second rule for a new branch would differ from it.

Task `named-base-daemon` lands before the creation exists, so it refuses a base that
the checkout lacks with 409. Task `missing-base-branch` replaces that rule. The
deltas state the final behavior alone.

### Landing on a base that the remote lacks

This occurs where the integration is off, and for a local branch that was never
pushed. The `merge` skill fetches the base first, and that fetch fails today. The
skill reads the remote with `git ls-remote --exit-code --heads <remote> <base>`.
Exit code 2 says that the branch is not there: `<upstream>` is then the local
`<base>`, and the push of `HEAD:<base>` makes the branch. Another failure is no
proof, and stays a failure. The `merged` gate does not change: it fetches the base
after that push.

*Alternative:* land in the local checkout alone. The gate and the skill would each
get a second path.

### Cleanup

The guard keeps a branch that is the base of its repository, as today, or the named
base of a goal or a task that has not ended in the same checkout. Compare the
checkouts by their Git common directory, because one checkout can have two
registrations. A kept branch counts as a finished cleanup, as a branch that another
worktree holds does, so no later pass deletes it.

### Protocol with a worker

`CreateRemoteTaskRequest` gets an optional `base_branch`, left out where there is no
named base. An older worker denies unknown fields, so the field also stops a draft
that passed the check by mistake. The capability is the constant
`named-base-v1`, checked beside `task-titles-v1` in the placement, in a create that
names a host, in a move and in the check of a plan document.

The source reference stores the named base in a nullable column. The `base_branch`
of the worker's `TaskDto` is the base in effect and does not say if it was named, so
a move back to `local` cannot take it from there.

The linked goal path serves legacy far tasks alone. It carries `base_branch` too, so
that no path to a host loses the base.

*Alternative:* send the base in effect always. An older worker would then refuse each
task, also work with no named base.

## Risks / Trade-offs

- A create pushes to the remote of the user → it pushes only a branch that it made,
  only with the integration on, and never with force.
- The pre-push hooks of the user run in that push and can be slow or refuse → the
  refusal has the words of Git, and the create leaves no local branch.
- The local base of the repository can hold commits that the remote lacks → the new
  branch then carries them to the remote, as the first push of a task branch does.
- The insert can fail after the push → the remote keeps the new branch. The next
  create with that name finds it and makes the local branch from it.
- A user deletes the named base during the work → the next start fails with its name.
  The daemon makes no orphan branch, which is what a missing base gives today.
- The integration comes on after a local base was made → the remote can lack the
  base, and the forge refuses the request with its own words. The user pushes the
  branch.
- GitHub closes an issue only from a merge into the default branch → a `Closes` line
  of a request onto a named base does not close the issue. The manual says so.
- The orchestrator works in the primary checkout, which can be on another branch →
  its briefing names the base, and it reads that branch with Git.

## Migration Plan

One migration adds the two nullable columns, and the task for hosts adds one for the
source references. No row changes, so each existing goal and task has no named base.
An older release cannot open the database, as after each migration.

Upgrade a worker before it gets a task with a named base. Until then such a task runs
on `local` or on another host, and a create that names the old worker says to
upgrade it.
