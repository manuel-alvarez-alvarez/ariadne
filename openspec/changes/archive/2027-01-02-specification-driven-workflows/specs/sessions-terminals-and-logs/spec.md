# Spec Delta

## RENAMED Requirements

- FROM: `### Requirement: Goal and seat of a staffed session`
- TO: `### Requirement: Task and seat of a staffed session`

- FROM: `### Requirement: One orchestrator session for each goal`
- TO: `### Requirement: One orchestrator session for each fan-out step`

- FROM: `### Requirement: Title in the session name`
- TO: `### Requirement: Title for the session name`

## MODIFIED Requirements

### Requirement: Task and seat of a staffed session
A staffed session SHALL belong to a task and a seat.

#### Scenario: A staffed session
- **WHEN** a session is staffed
- **THEN** it has a task and a seat

### Requirement: One orchestrator session for each fan-out step
A task SHALL reuse one orchestrator session for one fan-out step, also at a
later entry into that step.

#### Scenario: A later turn of the orchestrator
- **GIVEN** a task with the session of the agent of its fan-out step
- **WHEN** the orchestrator runs again
- **THEN** it runs in that session

### Requirement: No start during a switch
No scheduler pass SHALL start an agent on the seats of the request or the task
until a cross-agent or gateway-model switch ends.

#### Scenario: A pass during a switch
- **GIVEN** a cross-agent switch that runs
- **WHEN** a scheduler pass runs
- **THEN** it starts no second agent on the seat and relaunches no silent
  orchestrator

### Requirement: Refused session switch
A session of a cancelled task, a model turned off, or an already switched
session SHALL refuse switching.

#### Scenario: A second switch
- **GIVEN** a session that was switched
- **WHEN** it is switched again
- **THEN** it is refused

### Requirement: Title for the session name
The title in the session name SHALL be the one the listing shows: the pull
request's title with its URL beside it, `Fix the lint
(https://forge.test/r/pull/7)`, for a session that has a pull request the daemon
can read; else the title of its task; else the title the agent gave the session.

#### Scenario: A pull request session
- **WHEN** its name is made
- **THEN** it has the pull request title and URL

#### Scenario: A session of a task
- **GIVEN** a session of a task with no pull request
- **WHEN** its name is made
- **THEN** it has the title of the task

#### Scenario: A lost task
- **WHEN** the task is gone
- **THEN** the title that the agent gave the session is used

## REMOVED Requirements

### Requirement: No revive for a cancelled goal
**Reason**: No goal exists. The same rule for a task is a requirement of
`agent-launch`.

**Migration**: See `agent-launch`, "No revive for a cancelled task".
