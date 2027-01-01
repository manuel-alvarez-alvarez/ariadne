# Spec Delta

## ADDED Requirements

### Requirement: Base branch of a goal request
`CreateGoalRequest` SHALL take the named base of the goal as `base_branch`, an
optional string, and a null one counts as absent (`goal-and-task-lifecycle`,
"Named base of a goal").

#### Scenario: A named base
- **WHEN** a client sends `POST /v1/goals` with `base_branch` `feature/search`
- **THEN** the named base of the new goal is `feature/search`

#### Scenario: A null base
- **WHEN** a client sends `POST /v1/goals` with a null `base_branch`
- **THEN** the new goal has no named base

### Requirement: Base branch of a goal-less task request
`CreateStandaloneTaskRequest`, the body of `POST /v1/tasks`, SHALL take the named
base of the task as `base_branch`, an optional string, and a null one counts as
absent (`goal-and-task-lifecycle`, "Named base of a task without a goal").

#### Scenario: A named base
- **WHEN** a client sends `POST /v1/tasks` with `base_branch` `release/2.1`
- **THEN** the named base of the new task is `release/2.1`

#### Scenario: A null base
- **WHEN** a client sends `POST /v1/tasks` with a null `base_branch`
- **THEN** the new task has no named base

### Requirement: Base branch of a goal answer
`GoalDto.base_branch` SHALL be the base in effect of the goal, and always set.
`GoalDto.repository.base_branch` stays the base branch of the repository.

#### Scenario: A named base
- **GIVEN** a goal with the named base `feature/search` in a repository on `main`
- **WHEN** a client reads the goal
- **THEN** `base_branch` is `feature/search` and `repository.base_branch` is `main`

#### Scenario: No named base after an edit of the repository
- **GIVEN** a goal with no named base in a repository on `main`
- **WHEN** the base branch of the repository changes to `trunk` and a client reads
  the goal
- **THEN** `base_branch` is `trunk`

### Requirement: Base branch of a task answer
`TaskDto.base_branch` SHALL be the base in effect of the task, and always set.

#### Scenario: A task of a goal
- **GIVEN** a goal with the named base `feature/search`
- **WHEN** a client reads a task of the goal
- **THEN** `base_branch` is `feature/search`

#### Scenario: A task of a pull request operation
- **GIVEN** a review task of a request onto `release/2.1`, in a repository on
  `main`
- **WHEN** a client reads the task
- **THEN** `base_branch` is `main`, and the base of the request is in the request

#### Scenario: A row of a task list
- **WHEN** a client reads a page of tasks
- **THEN** no row has `base_branch` (see "Fields of a task row")

#### Scenario: The fields in OpenAPI
- **WHEN** a client reads the OpenAPI document
- **THEN** `GoalDto` and `TaskDto` require `base_branch`, and the two create
  requests have it as optional

### Requirement: Absent base branch of an older daemon
A reader SHALL accept a goal and a task with no `base_branch`, which an older
daemon sends. It takes `repository.base_branch` for the goal, and shows no base
for the task.

#### Scenario: A goal of an older host
- **GIVEN** a host of an older release with a goal in a repository on `main`
- **WHEN** the CLI or the app reads the goal
- **THEN** it shows the base `main`

#### Scenario: A task of an older host
- **WHEN** the CLI or the app reads a task of that host
- **THEN** the read is no error, and the base of the task is not shown

### Requirement: Status of a refused base
A create SHALL answer 400 for a base name that is not valid, and 409 for a base
that cannot be looked up, made or pushed
(`repositories-branches-and-worktrees`, "Check of a named base", "Create with a
base that cannot be made").

#### Scenario: A name that is not valid
- **WHEN** a client sends `POST /v1/goals` with `base_branch` `main~1`
- **THEN** the answer is 400 and names `main~1`

#### Scenario: A refused push
- **WHEN** the remote refuses the push of the new base of a `POST /v1/tasks`
- **THEN** the answer is 409 and names the branch

## MODIFIED Requirements

### Requirement: Fields of a remote draft
The request of a remote draft SHALL have these fields:

```
source_goal   for goal tasks: `daemon_id`, `goal_id`, `title`, `description`
workflow      `name` and the ordered `WorkflowStepDto` columns
agents        `AgentAssignment`
title         the title of the task
description   the description of the task
base_branch   the named base of the task, left out where it has none (`hosts`,
              "Named base in a worker draft")
```

#### Scenario: A draft of a goal task
- **WHEN** a source sends the draft of a goal task
- **THEN** the request carries its source goal, workflow and agents
