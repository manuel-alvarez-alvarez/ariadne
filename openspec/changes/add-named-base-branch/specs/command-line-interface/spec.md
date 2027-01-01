# Spec Delta

## ADDED Requirements

### Requirement: Base of a new goal
`goal create --base <BRANCH>` SHALL send the branch as `base_branch`. Without the
flag, the body has no `base_branch`.

#### Scenario: A named base
- **WHEN** a user gives `goal create --base feature/search`
- **THEN** the CLI sends `base_branch` `feature/search`

#### Scenario: No base
- **WHEN** a user creates a goal with no `--base`
- **THEN** the body has no `base_branch`

#### Scenario: A goal from an issue
- **WHEN** a user gives `--from-issue` and `--base feature/search`
- **THEN** the CLI sends the issue and `base_branch` `feature/search`

#### Scenario: A base that the daemon refuses
- **WHEN** the daemon refuses the base `main~1`
- **THEN** the command fails and prints the message of the daemon

### Requirement: Base of a new goal-less task
With no goal, `task create --base <BRANCH>` SHALL send the branch as
`base_branch`. Without the flag, the body has no `base_branch`.

#### Scenario: A named base
- **WHEN** a user gives `task create --repo <repo> --base release/2.1`
- **THEN** the CLI posts to `/v1/tasks` with `base_branch` `release/2.1`

#### Scenario: No base
- **WHEN** a user creates a goal-less task with no `--base`
- **THEN** the body has no `base_branch`

### Requirement: Base flag on a goal task
With a goal, `--base` SHALL be refused as a usage error that says that a task of a
goal uses the base of its goal, and nothing is sent.

#### Scenario: A base on a goal task
- **WHEN** a user gives `task create <goal-id> --base feature/search`
- **THEN** the command fails with that reason, and no request reaches the daemon

### Requirement: Base in the goal views
`goal ls`, in its `repo` column, and `goal inspect`, in its `repository` line,
SHALL show the repository as `<path> [<base>] (<id>)` with the base in effect of
the goal.

#### Scenario: A named base
- **GIVEN** a goal with the named base `feature/search` in `/work/widgets`, on
  `main`
- **WHEN** a user runs `goal inspect`
- **THEN** the line says `/work/widgets [feature/search]` and the id of the
  repository

#### Scenario: The repository commands
- **GIVEN** that goal
- **WHEN** a user runs `repo inspect` on its repository
- **THEN** the branch is `main`

### Requirement: Base in task inspect
`task inspect` SHALL print the base in effect of the task as `base`, after
`branch`.

#### Scenario: A named base
- **GIVEN** a task with the named base `release/2.1`
- **WHEN** a user inspects it
- **THEN** the line after `branch` is `base` with `release/2.1`

#### Scenario: A task of a pull request operation
- **WHEN** a user inspects a review or a babysit task
- **THEN** it prints no `base` line, because the request has its own base
