# Spec Delta

## MODIFIED Requirements

### Requirement: Repository attribute
`repo` SHALL be the last part of the repository's checkout path, the name that the
`repo ls` path ends in.

#### Scenario: A repository label
- **WHEN** a metric names a repository
- **THEN** `repo` is the last part of its checkout path

#### Scenario: A goal and its orchestrator
- **GIVEN** a goal in the checkout `/src/widgets`
- **WHEN** the goal or the session of its orchestrator is counted
- **THEN** `repo` is `widgets`

### Requirement: Label of an absent value
An absent value SHALL be the label `none`: a session with no seat, a task with no
column, a flag that is not raised.

#### Scenario: A session with no seat
- **WHEN** a session with no seat is counted
- **THEN** its `seat` is `none`

#### Scenario: A goal over two repositories
- **GIVEN** a goal that had two repositories before the upgrade
- **WHEN** the goal is counted
- **THEN** its `repo` is the repository that it kept, and not `none`
