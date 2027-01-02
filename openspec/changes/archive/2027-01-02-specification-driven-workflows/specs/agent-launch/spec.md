# Spec Delta

## ADDED Requirements

### Requirement: No revive for a cancelled task
A session of a cancelled task SHALL NOT be revived.

#### Scenario: A cancelled task
- **GIVEN** a session of the orchestrator of a cancelled task
- **WHEN** a revive is asked
- **THEN** it is refused

### Requirement: Revive for a finished task
The session of the orchestrator of a `finished` task SHALL permit revival
without changing the task (`sessions-terminals-and-logs`, "Resume without a
worktree").

#### Scenario: A finished task
- **WHEN** the session of its orchestrator is revived
- **THEN** it runs, and the task stays `finished`

## MODIFIED Requirements

### Requirement: Pin from the session row
Both the model and the effort SHALL come off the session row, so no launch of a
session moves either.

#### Scenario: A relaunch
- **GIVEN** a staffed agent whose pin changed after its session started
- **WHEN** a session relaunches
- **THEN** it keeps its started model and effort

### Requirement: Session context in the environment
A staffed launch SHALL carry the session context in its environment —
`ARIADNE_SESSION_ID`, `ARIADNE_LAUNCH_ID`, `ARIADNE_SEAT`, `ARIADNE_SOCKET`, and
`ARIADNE_TASK_ID` for a task seat, the orchestrator seat included. A
pull-request session carries the id of its request (see "Context of a
pull-request session").

#### Scenario: Every launch
- **WHEN** a session launches
- **THEN** the agent and the MCP server get the context

#### Scenario: An orchestrator
- **WHEN** the agent of a fan-out step launches
- **THEN** its environment has `ARIADNE_TASK_ID` with the id of its task, and
  the seat `orchestrator`

### Requirement: Context of a pull-request session
A pull-request session SHALL carry `ARIADNE_PULL_REQUEST_ID` in its environment.

#### Scenario: A pull-request session
- **WHEN** it launches
- **THEN** it has the request id

### Requirement: Working directory of a launch
A staffed launch SHALL run in the worktree of its task, the orchestrator
included. The orchestrator of a task with no worktree runs in the repository
(`repositories-branches-and-worktrees`).

#### Scenario: An orchestrator
- **WHEN** the orchestrator of a task on `specification` launches
- **THEN** it runs in the worktree of that task

### Requirement: First prompt of an orchestrator spawn
Orchestrator spawns SHALL carry their briefing as the first prompt, as the spawn
of each other step agent does.

#### Scenario: An orchestrator
- **WHEN** it spawns
- **THEN** its briefing is the first prompt

## REMOVED Requirements

### Requirement: No revive for a cancelled goal
**Reason**: No goal exists. The rule stays for a cancelled task.
**Migration**: See "No revive for a cancelled task".

### Requirement: Revive for a completed goal
**Reason**: No goal exists. The rule stays for the orchestrator of a finished
task.
**Migration**: See "Revive for a finished task".
