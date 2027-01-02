# Spec Delta

## RENAMED Requirements

- FROM: `### Requirement: Place of an orchestrator`
- TO: `### Requirement: Place of the agent of a task from a goal`

- FROM: `### Requirement: Base of a linked goal branch`
- TO: `### Requirement: Base of the branch of a linked task`

## ADDED Requirements

### Requirement: Landing option of a repository
A repository SHALL carry a `landing` option with one of two values: `merge`,
which names a squash merge onto the base, and `pr`, which names a request into
the base. A task reads the option at its creation (`goal-and-task-lifecycle`,
"Landing of a task").

#### Scenario: A registration with a landing
- **WHEN** a repository is registered with the `landing` `pr`
- **THEN** its record holds `pr`

#### Scenario: A read
- **WHEN** a client reads a repository
- **THEN** its `landing` is `merge` or `pr`

### Requirement: Default landing
The `landing` of a repository registered without one SHALL be `merge`.

#### Scenario: No landing named
- **WHEN** a repository is registered without a `landing`
- **THEN** its `landing` is `merge`

### Requirement: Specification option of a repository
A repository SHALL carry a `specification` option, which names the specification
tool of the repository. `openspec` is its one value.

#### Scenario: A registration with the tool
- **WHEN** a repository is registered with the `specification` `openspec`
- **THEN** its record holds `openspec`

### Requirement: Default specification tool
The `specification` of a repository registered without one SHALL be `openspec`.

#### Scenario: No tool named
- **WHEN** a repository is registered without a `specification`
- **THEN** its `specification` is `openspec`

### Requirement: Value of an option that is not permitted
A registration or an edit with a `landing` or a `specification` that is not
permitted SHALL be refused, and the refusal names each permitted value of that
option.

#### Scenario: An unknown landing
- **WHEN** a repository is registered or edited with the `landing` `rebase`
- **THEN** it is refused, and the refusal names `merge` and `pr`
- **AND** the repository is not made or changed

#### Scenario: No tool
- **WHEN** a repository is registered or edited with the `specification` `none`
- **THEN** it is refused, and the refusal names `openspec`

### Requirement: Setting of the two options
The `landing` and the `specification` SHALL be set when the repository is
registered, and changed by an edit of it.

#### Scenario: An edit of the landing
- **GIVEN** a repository whose `landing` is `merge`
- **WHEN** an edit names the `landing` `pr`
- **THEN** its `landing` is `pr`, and the edit emits one fat event

### Requirement: Edit without an option
An edit that names neither option SHALL keep both.

#### Scenario: Another field
- **GIVEN** a repository whose `landing` is `pr`
- **WHEN** an edit changes only its description
- **THEN** its `landing` is still `pr`, and its `specification` is as before

### Requirement: Options at the upgrade
The upgrade that adds the two options SHALL give the `landing` `pr` to each
repository whose default workflow is `develop-review-pr`, and `merge` to each
other one. It SHALL give the `specification` `openspec` to each repository.

#### Scenario: A repository on develop-review-pr
- **GIVEN** a database with a repository whose default workflow is
  `develop-review-pr`
- **WHEN** the daemon upgrades it
- **THEN** its `landing` is `pr`, and its `specification` is `openspec`

#### Scenario: A repository on develop-review-merge
- **GIVEN** a database with a repository whose default workflow is
  `develop-review-merge`
- **WHEN** the daemon upgrades it
- **THEN** its `landing` is `merge`

#### Scenario: A repository on a workflow of the user
- **GIVEN** a database with a repository whose default workflow is a workflow of
  the user's own
- **WHEN** the daemon upgrades it
- **THEN** its `landing` is `merge`

### Requirement: Default workflow at the upgrade
The upgrade SHALL give the default workflow `specification` to each repository
whose default workflow it takes out of the catalog (`workflows`, "Removed
workflows at the upgrade"). Each other repository keeps its default workflow.

#### Scenario: A removed default
- **GIVEN** a database with a repository whose default workflow is
  `develop-review-merge`, on its shipped text
- **WHEN** the daemon upgrades it
- **THEN** the default workflow of the repository is `specification`

#### Scenario: An edited default
- **GIVEN** a database where the user wrote a document over `develop-review-pr`,
  and a repository whose default workflow is `develop-review-pr`
- **WHEN** the daemon upgrades it
- **THEN** the default workflow of the repository is still `develop-review-pr`
- **AND** its `landing` is `pr`

#### Scenario: A default of the user
- **GIVEN** a database with a repository whose default workflow is a workflow of
  the user's own
- **WHEN** the daemon upgrades it
- **THEN** the repository keeps that default workflow

### Requirement: One record for a repository
A repository SHALL be registered once and referenced by every task that works in
it.

#### Scenario: A repository round trip
- **WHEN** a repository is created, read, edited and deleted
- **THEN** each write emits one fat event

#### Scenario: Two tasks
- **GIVEN** a registered repository
- **WHEN** two tasks work in it
- **THEN** both reference that one repository

### Requirement: Removal at the end of a parent
A subtask's worktree SHALL be removed when its parent is cancelled or finished,
whatever that subtask's own status is by then, when `delete_merged_worktrees` is
set.

#### Scenario: A cancelled parent
- **GIVEN** `delete_merged_worktrees` is set, and a task with running, failed
  and cancelled subtasks
- **WHEN** it is cancelled
- **THEN** every one of their worktrees is removed

#### Scenario: A finished parent
- **GIVEN** `delete_merged_worktrees` is set, and a task with a cancelled
  subtask
- **WHEN** it finishes
- **THEN** that subtask's worktree is removed

#### Scenario: The setting off
- **GIVEN** `delete_merged_worktrees = false`
- **WHEN** a task with subtasks is cancelled
- **THEN** every worktree is kept

### Requirement: No branch deleted at the end of a parent
Neither the cancellation nor the finish of a parent SHALL delete a branch of a
subtask: `delete_merged_branches` only ever reaches one that landed.

#### Scenario: A cancelled parent
- **WHEN** a task with subtasks is cancelled
- **THEN** every branch of its subtasks is kept

### Requirement: Worktree of a linked subtask
A worker SHALL clean up the worktree and the branch of a linked subtask as those
of a task with no parent, by the status of the subtask alone. The end of its
parent on the source removes no worktree on the worker (`hosts`, "No source
cleanup of worker worktrees").

#### Scenario: A finished linked subtask
- **GIVEN** `delete_merged_worktrees` set on the worker
- **WHEN** a linked subtask finishes
- **THEN** its worktree on the worker is removed

#### Scenario: A failed linked subtask
- **GIVEN** a `failed` linked subtask
- **WHEN** its parent on the source finishes or is cancelled
- **THEN** its worktree on the worker stays

#### Scenario: A parent on the worker
- **GIVEN** `delete_merged_worktrees` set, and a linked task with a cancelled
  subtask that the worker made
- **WHEN** the linked task finishes
- **THEN** the worker removes the worktree of that subtask (see "Removal at the
  end of a parent")

## MODIFIED Requirements

### Requirement: Fields of a repository
A repository SHALL carry a path, a base branch, an optional description, a
permission mode, a default workflow, a landing and a specification tool (see
"Landing option of a repository", "Specification option of a repository").

#### Scenario: A registration
- **WHEN** a repository is registered
- **THEN** its record holds those fields

### Requirement: Default workflow of a new repository
The default workflow of a repository registered without one SHALL be
`specification`.

#### Scenario: No workflow named
- **WHEN** a repository is registered with no default workflow
- **THEN** its default is `specification`

#### Scenario: Another default
- **WHEN** a repository is registered or edited with another default
- **THEN** that workflow is the default of the repository (for its use, see
  `workflows`, "Workflow of a task")

### Requirement: Change of the default workflow
A change of a repository's default workflow SHALL change no existing task.

#### Scenario: An edited default
- **GIVEN** a repository with existing tasks
- **WHEN** its default workflow is edited
- **THEN** no existing task changes

### Requirement: Deletion of a referenced repository
A repository that a task references SHALL NOT be deleted.

#### Scenario: A repository in use
- **GIVEN** a repository that a task references
- **WHEN** it is deleted
- **THEN** the delete is refused

### Requirement: Tasks under way after a base branch edit
An edit of the base branch SHALL leave the branch and the commits of a task
already under way. A task with no parent and no named base then uses the new
base branch for each later use of its base (`goal-and-task-lifecycle`, "Base in
effect of a subtask", "Base in effect of a task with no parent").

#### Scenario: A task under way
- **GIVEN** a task under way with no parent and no named base, in a repository
  on `main`
- **WHEN** the base branch of its repository is edited to `trunk`
- **THEN** its branch and its commits stay
- **AND** its diff, its gates, its landing and its request use `trunk`

#### Scenario: A task under way with a named base
- **GIVEN** a task under way with the named base `feature/search`
- **WHEN** the base branch of its repository is edited
- **THEN** its diff, its gates, its landing and its request use `feature/search`

#### Scenario: A subtask under way
- **GIVEN** a subtask under way, whose parent is on the branch `add-search-x1`
- **WHEN** the base branch of its repository is edited to `trunk`
- **THEN** its diff, its gates and its landing still use `add-search-x1`

### Requirement: One worktree for a task
A task SHALL get one writable worktree, cut from its base in effect
(`goal-and-task-lifecycle`, "Base in effect of a subtask", "Base in effect of a
task with no parent") on its own task branch.

#### Scenario: A new task
- **GIVEN** a repository
- **WHEN** a task with no named base in that repository starts
- **THEN** its worktree is cut from that repository's base on its task branch

#### Scenario: A named base
- **GIVEN** a task with the named base `feature/search` in a repository on
  `main`
- **WHEN** the task starts
- **THEN** its worktree is cut from `feature/search` on its task branch

#### Scenario: A subtask
- **GIVEN** a task on the branch `add-search-x1`, which has commits that `main`
  lacks
- **WHEN** a subtask of it starts
- **THEN** the worktree of the subtask is cut from `add-search-x1`, on the task
  branch of the subtask
- **AND** the parent keeps its own worktree on `add-search-x1`

#### Scenario: A subtask that starts after another one landed
- **GIVEN** a task on the branch `add-search-x1`, on which a first subtask
  landed its commit
- **WHEN** a second subtask of that task starts
- **THEN** the worktree of the second subtask holds the commit of the first one

#### Scenario: The lifecycle of a worktree
- **WHEN** a worktree is created, verified and removed
- **THEN** each step succeeds

### Requirement: Branch of a task on upstream branches
A task that starts on its upstream branches (`goal-and-task-lifecycle`, "Branch
of a stacked task") SHALL have its branch cut from its base in effect, with
each unfinished upstream task branch then merged into it, in the task's
worktree.

#### Scenario: An upstream in review
- **GIVEN** a task that starts on the branch of an unfinished upstream that
  passed review
- **WHEN** it starts
- **THEN** its branch is the base with the upstream branch merged in

#### Scenario: A named base
- **GIVEN** a task from a goal with the named base `feature/search`, and a
  subtask of it that starts on the branch of an unfinished upstream
- **WHEN** it starts
- **THEN** its branch is `feature/search` with the upstream branch merged in

### Requirement: Worktree of a failed or cancelled task
A task that fails or is cancelled on its own SHALL keep its worktree, for a
retry that may still come or for inspection. The worktree of a subtask stays so
while its parent is not `finished` or `cancelled`, so also under a `failed`
parent (see "Removal at the end of a parent").

#### Scenario: A failed task
- **GIVEN** an `in_progress` task
- **WHEN** one of its subtasks fails
- **THEN** the worktree of the subtask stays

#### Scenario: A subtask of a failed parent
- **GIVEN** `delete_merged_worktrees` is set, and a task with a running subtask
  and a failed subtask
- **WHEN** the task fails
- **THEN** the worktree of each of the two subtasks stays

#### Scenario: A failed task with no parent
- **WHEN** a task with no parent fails
- **THEN** its worktree stays

### Requirement: Check of a named base
A named base (`goal-and-task-lifecycle`, "Named base of a task") SHALL be
checked against `git check-ref-format --branch` before it is looked up, and a
name that fails refuses the create.

#### Scenario: Revision syntax
- **WHEN** a create names the base `main~1` or `HEAD`
- **THEN** it is refused, and no task and no branch is made

#### Scenario: An empty name
- **WHEN** a create names an empty base
- **THEN** it is refused

### Requirement: Create with a base that cannot be made
A create SHALL be refused, and make no task, where its named base cannot be
looked up, made or pushed.

#### Scenario: A refused push
- **GIVEN** a repository with the forge integration on, and a remote that refuses
  the push
- **WHEN** a create names an absent base
- **THEN** it is refused, and no task is made

#### Scenario: A name that another branch blocks
- **GIVEN** a checkout with the branch `feature`
- **WHEN** a create names the absent base `feature/search`
- **THEN** it is refused

#### Scenario: A remote that does not answer
- **GIVEN** a remote that does not answer, and a checkout that lacks the named base
- **WHEN** a create names it
- **THEN** it is refused, because the remote can have that branch

#### Scenario: A repository with no commits
- **GIVEN** a repository with no commits, on the unborn branch `main`
- **WHEN** a create names `feature/search`
- **THEN** it is refused

### Requirement: Named base that is gone at a start
A start SHALL fail where the checkout lacks the named base, and its error names
the branch (see "Visible start error"). The daemon makes no branch then.

#### Scenario: A deleted base
- **GIVEN** a task with the named base `feature/search`, which a user deleted
  after the create
- **WHEN** the task starts
- **THEN** the start fails with an error that names `feature/search`
- **AND** no orphan branch is cut

#### Scenario: A base that is back
- **GIVEN** a start that failed for a deleted base
- **WHEN** the user makes the branch again
- **THEN** a later try starts the task (see "Retry of a failed git start")

### Requirement: Base branch at the cleanup of a task
The cleanup of a finished task SHALL keep its branch while that branch is the
base branch of its repository, or the base in effect of a task in the same
checkout that is not `finished` or `cancelled`.

#### Scenario: A goal on the branch of a task
- **GIVEN** `delete_merged_branches` set, and a task that the upgrade made from
  an `active` goal, whose named base is the branch of another task
- **WHEN** that other task finishes and is cleaned up
- **THEN** its branch stays

#### Scenario: A task on the branch of another task
- **GIVEN** `delete_merged_branches` set, and an `in_progress` task whose named
  base is the branch of another task
- **WHEN** that other task finishes and is cleaned up
- **THEN** its branch stays

#### Scenario: A failed task on the branch of another task
- **GIVEN** `delete_merged_branches` set, and a `failed` task whose named base
  is the branch of another task
- **WHEN** that other task finishes and is cleaned up
- **THEN** its branch stays

#### Scenario: Work that ended
- **GIVEN** `delete_merged_branches` set, and a `finished` or `cancelled` task
  whose named base is the branch of another task
- **WHEN** that other task finishes and is cleaned up
- **THEN** its branch is deleted

### Requirement: Place of the agent of a task from a goal
The agent of the `plan` step of a task that the upgrade made from a goal
(`goal-and-task-lifecycle`, "Goal at the upgrade") SHALL work in the primary
checkout of the repository of that task, not a worktree of its own.

#### Scenario: An orchestrator
- **GIVEN** a task that the upgrade made from an `active` goal
- **WHEN** the agent of its `plan` step starts
- **THEN** it works in the primary checkout of that repository

#### Scenario: A new task
- **WHEN** the agent of the first step of a new task starts
- **THEN** it works in the worktree of the task, and not in the primary checkout

### Requirement: Base of the branch of a linked task
A linked task SHALL branch from the fetched remote base
(`goal-and-task-lifecycle`, "Base of a linked task branch").

#### Scenario: A linked task
- **WHEN** a linked task starts
- **THEN** its branch starts at the fetched remote base

## REMOVED Requirements

### Requirement: Registration of a repository
**Reason**: The store holds no goal, and each task references its repository.
**Migration**: See "One record for a repository".

### Requirement: Removal at the end of a goal
**Reason**: The store holds no goal: a parent that is cancelled or finished
stands where a goal that ended stood.
**Migration**: See "Removal at the end of a parent".

### Requirement: No branch deleted at the end of a goal
**Reason**: The store holds no goal: a parent that is cancelled or finished
stands where a goal that ended stood.
**Migration**: See "No branch deleted at the end of a parent".

### Requirement: Workflow of a goal with none named
**Reason**: The store holds no goal, and `workflows` states the workflow of a
task.
**Migration**: See `workflows`, "Workflow of a task".
