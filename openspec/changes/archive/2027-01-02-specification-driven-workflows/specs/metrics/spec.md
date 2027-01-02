# Spec Delta

## ADDED Requirements

### Requirement: Kind attribute
Each task metric (`ariadne.tasks.ended`, `ariadne.task.lead_time`,
`ariadne.task.status_time` and `ariadne.tasks.active`) SHALL carry the attribute
`kind`: `subtask` for a task with a parent, and `task` for each other task.

#### Scenario: A subtask
- **WHEN** a subtask finishes
- **THEN** its ending is counted with the `kind` `subtask`

#### Scenario: A task with subtasks
- **WHEN** its parent finishes
- **THEN** that ending is counted with the `kind` `task`

#### Scenario: A review of a request
- **WHEN** a task of a review operation finishes
- **THEN** its ending is counted with the `kind` `task`

### Requirement: Value of the repository attribute
`repo` SHALL be the last part of the repository's checkout path, the name that
the `repo ls` path ends in.

#### Scenario: A repository label
- **WHEN** a metric names a repository
- **THEN** `repo` is the last part of its checkout path

#### Scenario: A task and its orchestrator
- **GIVEN** a task in the checkout `/src/widgets`
- **WHEN** the task or the session of its orchestrator is counted
- **THEN** `repo` is `widgets`

### Requirement: Label for an absent value
An absent value SHALL be the label `none`: a session with no seat, a task with
no column, a flag that is not raised.

#### Scenario: A session with no seat
- **WHEN** a session with no seat is counted
- **THEN** its `seat` is `none`

#### Scenario: A task with no column
- **WHEN** a task that never reached a column is counted
- **THEN** its `step` is `none`

## MODIFIED Requirements

### Requirement: No id or path in an attribute
An attribute SHALL never hold a task id, a session id, a launch id or a path.

#### Scenario: A finished task
- **WHEN** a finished task is counted
- **THEN** no label holds its id

### Requirement: Counter of ended tasks
`ariadne.tasks.ended` SHALL be a counter with `status`, `kind`, `step`,
`landed`, `workflow`, `repo` and `model`, recorded at the change hook on a
transition to `finished`, `cancelled` or `failed`.

#### Scenario: A finished task
- **WHEN** a task finishes
- **THEN** one ending is counted with its column, model, workflow, repository
  and landing

### Requirement: Lead time of a task
`ariadne.task.lead_time` SHALL be a histogram in `s` with `status`, `kind`,
`step`, `workflow` and `repo`, recorded at the same transition, from the task's
creation to the ending.

#### Scenario: A finished task
- **WHEN** a task finishes
- **THEN** one lead time is recorded

### Requirement: Time of a task in a status
`ariadne.task.status_time` SHALL be a histogram in `s` with `kind` and `status`,
the status left, recorded at the change hook on each transition, from the
transition before it (or the task's creation).

#### Scenario: A left status
- **WHEN** a task leaves a status
- **THEN** the seconds spent there are recorded

### Requirement: Gauge of active tasks
`ariadne.tasks.active` SHALL be a gauge with `kind` and `status`, each status
but the three endings.

#### Scenario: A running task
- **WHEN** the gauges are collected
- **THEN** a running task is counted under its status

### Requirement: Step attribute
`step` SHALL be the workflow column id of an agent session's staffed task agent.
A session that no column staffs, such as a reviewer's or a keeper's, carries
`none`.

#### Scenario: A session on no column
- **WHEN** a session on no column is counted
- **THEN** its `step` is `none`

## REMOVED Requirements

### Requirement: Repository attribute
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Value of the repository attribute".

### Requirement: Label of an absent value
**Reason**: No goal exists, so the case of a goal that had two repositories
goes. The rule stays for each other value.

**Migration**: See "Label for an absent value".

### Requirement: Recording of a goal ending
**Reason**: No goal exists. The ending of each task is recorded at its
transition.

**Migration**: See "Recording of task metrics" and "Kind attribute".

### Requirement: Two endings of one goal
**Reason**: No goal exists. A task ends by one transition, which the state
machine permits once.

**Migration**: See "Recording of task metrics".

### Requirement: Counter of ended goals
**Reason**: No goal exists. `ariadne.goals.ended` goes, with no alias.

**Migration**: Use `ariadne.tasks.ended` with the `kind` `task` (see "Kind
attribute").

### Requirement: Lead time of a goal
**Reason**: No goal exists. `ariadne.goal.lead_time` goes, with no alias.

**Migration**: Use `ariadne.task.lead_time` with the `kind` `task` (see "Kind
attribute").

### Requirement: Gauge of active goals
**Reason**: No goal exists. `ariadne.goals.active` goes, with no alias.

**Migration**: Use `ariadne.tasks.active` with the `kind` `task` (see "Kind
attribute").
