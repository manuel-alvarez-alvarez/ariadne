# Spec Delta

## ADDED Requirements

### Requirement: Check of a named base
A named base (`goal-and-task-lifecycle`, "Named base of a goal", "Named base of a
task without a goal") SHALL be checked against `git check-ref-format --branch`
before it is looked up, and a name that fails refuses the create.

#### Scenario: Revision syntax
- **WHEN** a create names the base `main~1` or `HEAD`
- **THEN** it is refused, and no goal, task or branch is made

#### Scenario: An empty name
- **WHEN** a create names an empty base
- **THEN** it is refused

### Requirement: Named base that exists
A create SHALL take a named base that the checkout has as it is: the daemon
neither moves that branch nor pushes it.

#### Scenario: A branch behind the remote
- **GIVEN** a local branch `feature/search` behind its copy on the remote
- **WHEN** a create names it
- **THEN** the create is accepted, and the local and the remote branch keep their
  tips

#### Scenario: A branch that only the checkout has
- **GIVEN** a local branch `feature/search` that the remote does not have, and the
  forge integration on
- **WHEN** a create names it
- **THEN** the create is accepted and nothing is pushed

#### Scenario: The unborn base of the repository
- **GIVEN** a repository with no commits, on the unborn branch `main`
- **WHEN** a create names `main`
- **THEN** the create is accepted

### Requirement: Named base that only the remote has
Where the checkout lacks the named base and the forge remote of the repository,
`origin` by default, has it, the create SHALL make the local branch at the tip of
the remote branch.

#### Scenario: A branch of another person
- **GIVEN** a remote with the branch `feature/search`, which the checkout lacks
- **WHEN** a create names `feature/search`
- **THEN** the checkout has the branch `feature/search` at the tip of the remote
  one
- **AND** nothing is pushed

### Requirement: Absent named base
Where neither the checkout nor its remote has the named base, the create SHALL
make the branch at the tip of the local base branch of the repository.

#### Scenario: A new feature branch
- **GIVEN** a repository on `main`, and no branch `feature/search` anywhere
- **WHEN** a create names `feature/search`
- **THEN** the checkout has the branch `feature/search` at the tip of `main`
- **AND** the checkout stays on the branch that it was on

#### Scenario: A checkout with no remote
- **GIVEN** a checkout with no remote, which lacks `feature/search`
- **WHEN** a create names it
- **THEN** the branch is made at the tip of the base branch of the repository

#### Scenario: Two creates at once
- **WHEN** two creates name the same absent base at the same time
- **THEN** the branch is made one time and both creates are accepted

### Requirement: Push of a created base
Where the forge integration of the repository is on (`forge-integration`), the
daemon SHALL push a base that it made from the repository base to the forge
remote before it answers the create.

#### Scenario: The integration on
- **GIVEN** a repository with the forge integration on
- **WHEN** a create makes the base `feature/search`
- **THEN** the forge remote has `feature/search` at the same commit when the
  create is answered

#### Scenario: The integration off
- **GIVEN** a repository with the forge integration off
- **WHEN** a create makes the base `feature/search`
- **THEN** the create is accepted and nothing is pushed

### Requirement: Create with a base that cannot be made
A create SHALL be refused, and make no goal and no task, where its named base
cannot be looked up, made or pushed.

#### Scenario: A refused push
- **GIVEN** a repository with the forge integration on, and a remote that refuses
  the push
- **WHEN** a create names an absent base
- **THEN** it is refused, and no goal and no task is made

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

### Requirement: Reason of a refused base
The refusal of a create for its named base SHALL name the branch and the cause.

#### Scenario: A refused push
- **WHEN** the remote refuses the push of the new base `feature/search`
- **THEN** the message has `feature/search` and the words of git

### Requirement: No new branch after a refused create
A create that is refused, for its base or for any other reason, SHALL leave no
local branch that it made.

#### Scenario: A refused push
- **WHEN** the push of a new base fails
- **THEN** the checkout does not have that branch

#### Scenario: Another check
- **WHEN** a create names an absent base and a workflow that does not exist
- **THEN** it is refused, and neither the checkout nor the remote has that branch

#### Scenario: A branch from before the create
- **GIVEN** a local branch `feature/search`
- **WHEN** a create that names it is refused for another reason
- **THEN** the branch is still there

### Requirement: Named base that is gone at a start
A start SHALL fail where the checkout lacks the named base, and its error names
the branch (see "Visible start error"). The daemon makes no branch then.

#### Scenario: A deleted base
- **GIVEN** a goal with the named base `feature/search`, which a user deleted after
  the create
- **WHEN** a task of the goal starts
- **THEN** the start fails with an error that names `feature/search`
- **AND** no orphan branch is cut

#### Scenario: A base that is back
- **GIVEN** a start that failed for a deleted base
- **WHEN** the user makes the branch again
- **THEN** a later try starts the task (see "Retry of a failed git start")

### Requirement: Base branch at the cleanup of a task
The cleanup of a finished task SHALL keep its branch while that branch is the
base branch of its repository, or the named base of a goal or a task that has not
ended in the same checkout.

#### Scenario: A goal on the branch of a task
- **GIVEN** `delete_merged_branches` set, and an `active` goal whose named base is
  the branch of a task of another goal
- **WHEN** that task finishes and is cleaned up
- **THEN** its branch stays

#### Scenario: Work that ended
- **GIVEN** `delete_merged_branches` set, and a `completed` goal whose named base
  is the branch of a task
- **WHEN** that task finishes and is cleaned up
- **THEN** its branch is deleted

## MODIFIED Requirements

### Requirement: New tasks after a base branch edit
An edit of the base branch SHALL change what new tasks with no named base branch
from (`goal-and-task-lifecycle`, "Fixed named base").

#### Scenario: A new task
- **GIVEN** a repository whose base branch was edited
- **WHEN** a new task with no named base starts
- **THEN** its branch comes from the new base branch

### Requirement: Tasks under way after a base branch edit
An edit of the base branch SHALL leave the branch and the commits of a task
already under way. A task with no named base then uses the new base branch for
each later use of its base (`goal-and-task-lifecycle`, "Base in effect of a goal
task", "Base in effect of a task without a goal").

#### Scenario: A task under way
- **GIVEN** a task under way with no named base, in a repository on `main`
- **WHEN** the base branch of its repository is edited to `trunk`
- **THEN** its branch and its commits stay
- **AND** its diff, its gates, its landing and its request use `trunk`

#### Scenario: A task under way with a named base
- **GIVEN** a task under way with the named base `feature/search`
- **WHEN** the base branch of its repository is edited
- **THEN** its diff, its gates, its landing and its request use `feature/search`

### Requirement: One worktree for a task
A task SHALL get one writable worktree, cut from its base in effect
(`goal-and-task-lifecycle`, "Base in effect of a goal task", "Base in effect of a
task without a goal") on its own task branch.

#### Scenario: A new task
- **GIVEN** a repository
- **WHEN** a task with no named base in that repository starts
- **THEN** its worktree is cut from that repository's base on its task branch

#### Scenario: A named base
- **GIVEN** a goal with the named base `feature/search` in a repository on `main`
- **WHEN** a task of the goal starts
- **THEN** its worktree is cut from `feature/search` on its task branch

#### Scenario: The lifecycle of a worktree
- **WHEN** a worktree is created, verified and removed
- **THEN** each step succeeds

### Requirement: Orphan branch on an unborn base
When the base in effect of a task is the unborn base branch of its repository,
the task branch SHALL be cut orphan, and its first commit is the repository's
first.

#### Scenario: An unborn base
- **GIVEN** a base branch with no commits
- **WHEN** a task starts
- **THEN** its worktree is orphan and has nothing to review until it commits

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
- **GIVEN** a goal with the named base `feature/search`, and a task of it that
  starts on the branch of an unfinished upstream
- **WHEN** it starts
- **THEN** its branch is `feature/search` with the upstream branch merged in
