# Spec Delta

## ADDED Requirements

### Requirement: Base of a task's request
`open_pull_request` SHALL open the request of a task onto the base in effect of
the task (`goal-and-task-lifecycle`, "Base in effect of a goal task", "Base in
effect of a task without a goal").

#### Scenario: A named base
- **GIVEN** a goal with the named base `feature/search` in a repository on `main`
- **WHEN** a task of the goal opens its request
- **THEN** the request asks to merge into `feature/search`

#### Scenario: No named base
- **GIVEN** a goal with no named base in a repository on `main`
- **WHEN** a task of the goal opens its request
- **THEN** the request asks to merge into `main`

## MODIFIED Requirements

### Requirement: Message of a base refusal
The `base_unmerged` message SHALL name the base in effect of the task and say to
merge it.

#### Scenario: A refused request
- **WHEN** `open_pull_request` answers `base_unmerged`
- **THEN** the message says to merge the base branch

#### Scenario: A named base
- **GIVEN** a stacked task with the named base `feature/search`
- **WHEN** `open_pull_request` answers `base_unmerged`
- **THEN** the message says to merge `feature/search`
