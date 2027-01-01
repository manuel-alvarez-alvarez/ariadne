# Spec Delta

## ADDED Requirements

### Requirement: Named base of a goal
A create of a goal MAY name a base branch, the named base of the goal. A create
that names none SHALL be accepted as before.

#### Scenario: A goal with a named base
- **GIVEN** a repository with the base branch `main` and a branch `feature/search`
- **WHEN** the user creates a goal with the base `feature/search`
- **THEN** the named base of the goal is `feature/search`

#### Scenario: A goal with no named base
- **WHEN** the user creates a goal and names no base
- **THEN** the goal is made and has no named base

### Requirement: Named base of a task without a goal
A create of a task without a goal MAY name a base branch, the named base of the
task. A create that names none SHALL be accepted as before.

#### Scenario: A task with a named base
- **GIVEN** a repository with the base branch `main` and a branch `release/2.1`
- **WHEN** the user creates a task without a goal, with the base `release/2.1`
- **THEN** the named base of the task is `release/2.1`

#### Scenario: A task with no workflow
- **WHEN** the create names a base and no workflow
- **THEN** the task has that named base

### Requirement: No base of its own for a goal task
A create of a task in a goal SHALL NOT take a base branch.

#### Scenario: A base on a goal task
- **WHEN** a create of a task in a goal names a base branch
- **THEN** it is refused and no task is made

### Requirement: Base in effect of a goal
The base in effect of a goal SHALL be its named base. Where it has none, it is
the base branch of its repository as it is at each use.

#### Scenario: A named base
- **GIVEN** a goal with the named base `feature/search` in a repository on `main`
- **THEN** its base in effect is `feature/search`

#### Scenario: No named base
- **GIVEN** a goal with no named base in a repository on `main`
- **THEN** its base in effect is `main`

### Requirement: Base in effect of a goal task
The base in effect of a task of a goal SHALL be the named base of its goal.
Where the goal has none, it is the base branch of the repository of the task, as
it is at each use.

#### Scenario: Two tasks of one goal
- **GIVEN** a goal with the named base `feature/search` and two tasks
- **THEN** the base in effect of both tasks is `feature/search`

#### Scenario: No named base
- **GIVEN** a goal with no named base in a repository on `main`
- **THEN** the base in effect of each of its tasks is `main`

#### Scenario: An old task in another repository
- **GIVEN** an upgraded goal in `/src/alpha` on `main`, with no named base, and a
  task of it in `/src/beta` on `trunk`
- **THEN** the base in effect of that task is `trunk`

### Requirement: Base in effect of a task without a goal
The base in effect of a task without a goal SHALL be its named base. Where it has
none, it is the base branch of its repository as it is at each use.

#### Scenario: A named base
- **GIVEN** a task without a goal, with the named base `release/2.1`, in a
  repository on `main`
- **THEN** its base in effect is `release/2.1`

#### Scenario: No named base
- **GIVEN** a task without a goal and with no named base, in a repository on
  `main`
- **THEN** its base in effect is `main`

### Requirement: Fixed named base
The named base of a goal or of a task SHALL NOT change after the create.

#### Scenario: An edit of the repository
- **GIVEN** a goal with the named base `feature/search` in a repository on `main`
- **WHEN** the base branch of the repository changes to `trunk`
- **THEN** the base in effect of the goal and of its tasks is `feature/search`

#### Scenario: A named base with the name of the repository base
- **GIVEN** a goal that names `main` in a repository on `main`
- **WHEN** the base branch of the repository changes to `trunk`
- **THEN** the base in effect of the goal is `main`

#### Scenario: An edit of a task
- **WHEN** an edit of a task names a base branch
- **THEN** it is refused and the task keeps its base

#### Scenario: A retry
- **GIVEN** a `failed` task with the named base `release/2.1`
- **WHEN** it is retried
- **THEN** its named base is `release/2.1`

### Requirement: Named base at an upgrade
The upgrade that adds the named base SHALL give no named base to the goals and
the tasks that exist.

#### Scenario: A database with goals and tasks
- **GIVEN** a database from before the named base, with a goal and a task without
  a goal
- **WHEN** the daemon upgrades it
- **THEN** both are kept and neither has a named base

### Requirement: Named base in a repeated linked create
A repeated create of a linked goal SHALL leave the named base of the goal that it
answers.

#### Scenario: Another base in the repeated create
- **GIVEN** an `active` linked goal with the named base `feature/search`
- **WHEN** a repeated create names the base `feature/other`
- **THEN** it answers `200` with that goal, whose named base is still
  `feature/search`

## MODIFIED Requirements

### Requirement: Branch of a stacked task
A task that starts on its upstream branches SHALL have a branch that the daemon
cuts from its base in effect, with each unfinished dependency branch merged into it
(`repositories-branches-and-worktrees`, "Branch of a task on upstream
branches").

#### Scenario: A stacked branch
- **GIVEN** a task that starts on its upstream branches
- **WHEN** the daemon cuts its branch
- **THEN** the branch is the base with each unfinished dependency branch merged

### Requirement: Base of a linked task branch
A new task branch for a linked goal or for a remote task SHALL start at the base
in effect of the task, as it is fetched from the remote.

#### Scenario: An advanced base
- **GIVEN** another host advanced the base
- **WHEN** a linked task starts
- **THEN** its branch starts at the fetched remote base

#### Scenario: A named base
- **GIVEN** a linked goal with the named base `feature/search`
- **WHEN** a task of it starts
- **THEN** its branch starts at the fetched `feature/search` of the remote

### Requirement: Gate and diff of a linked task
The commit gate and the task diff of a task of a linked goal or of a remote task,
with a goal or with none, SHALL compare against its fetched base in effect, not
the local base branch.

#### Scenario: A linked diff
- **GIVEN** another host advanced the base
- **WHEN** the diff of a linked task is read
- **THEN** it holds only the task's own commits

#### Scenario: A remote task without a goal
- **GIVEN** a remote task without a goal, with the named base `release/2.1`, on a
  worker whose checkout has no local `release/2.1`
- **WHEN** its commit gate runs or its diff is read
- **THEN** each compares against the fetched `release/2.1` of the remote

### Requirement: Base of the comparison of other tasks
Any other task SHALL compare against its base in effect: the tracking ref of the
remote base only where that ref holds the local base branch. So a merged remote
base is not part of the task's change. A local base branch with a commit that
the tracking ref lacks stands, and so does one with no tracking ref.

#### Scenario: A merged remote base
- **GIVEN** a task of an unlinked goal whose agent merged the remote base into
  its branch
- **WHEN** its diff is read while the tracking ref holds the local base branch
- **THEN** the diff leaves out the merged remote base

#### Scenario: A named base
- **GIVEN** a goal with the named base `feature/search`, which has commits that
  `main` lacks
- **WHEN** the diff of a task of the goal is read
- **THEN** it holds only the commits of the task, and none of `feature/search`

#### Scenario: A local base ahead of the remote
- **GIVEN** a local base branch ahead of the remote
- **WHEN** the diff is read
- **THEN** it compares against the local base branch
