# Spec Delta

## ADDED Requirements

### Requirement: Repository of a goal request
`CreateGoalRequest` SHALL take the repository of the goal as `repository_id`, a
required string with the id of a registered repository. A repeated create of a
linked goal answers the goal that exists, which keeps its own repository
(`goal-and-task-lifecycle`, "Repeated create of a linked goal").

#### Scenario: A registered repository
- **WHEN** `POST /v1/goals` makes a new goal with the `repository_id` of a
  registered repository
- **THEN** the new goal has that repository

#### Scenario: A repeated linked create
- **GIVEN** an `active` linked goal in the repository `widgets`
- **WHEN** a client repeats its create with the `repository_id` of the registered
  repository `gadgets`
- **THEN** the answer is `200` with that goal, and its `repository` is `widgets`

#### Scenario: An unknown repository
- **WHEN** a client sends `POST /v1/goals` with a `repository_id` that no
  repository has
- **THEN** the answer is 404 and names the id
- **AND** no goal is made

#### Scenario: No repository
- **WHEN** a client sends `POST /v1/goals` with no `repository_id`
- **THEN** the daemon refuses it and names `repository_id`

#### Scenario: The list of an older client
- **WHEN** a client sends `POST /v1/goals` with `repository_ids`
- **THEN** the daemon refuses it and names `repository_ids`

### Requirement: Repository of a goal answer
`GoalDto` SHALL carry the repository of the goal as `repository`, one whole
`RepositoryDto`, as the repository is at the read.

#### Scenario: A goal read
- **WHEN** a client reads a goal
- **THEN** `repository` is the `RepositoryDto` of its repository
- **AND** the answer has no `repos`

#### Scenario: An edited repository
- **GIVEN** a goal in a repository
- **WHEN** the base branch of the repository changes and a client reads the goal
- **THEN** `repository.base_branch` is the new one

#### Scenario: The fields in OpenAPI
- **WHEN** a client reads the OpenAPI document
- **THEN** `CreateGoalRequest` requires `repository_id` and `GoalDto` requires
  `repository`

## MODIFIED Requirements

### Requirement: Workflow of a goal request
`CreateGoalRequest` SHALL take the `workflow` of the goal.

#### Scenario: A named workflow
- **WHEN** a goal is created with a `workflow` in its request
- **THEN** the goal has that workflow

#### Scenario: A request with no workflow
- **WHEN** a goal is created with no `workflow`
- **THEN** the goal takes the default of its repository

### Requirement: Batched read of goals
A goal DTO, alone or in `GET /v1/goals`, SHALL be built from one batched read of
every goal of the answer: its repository, columns, seat usage and each task's
agents, skills and usage. The number of queries is fixed, whatever the number of
goals, tasks and agents.

#### Scenario: A list of many goals
- **WHEN** a client reads `GET /v1/goals`
- **THEN** each goal reads what it reads alone
