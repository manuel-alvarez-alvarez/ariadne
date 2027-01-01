# Spec Delta

## MODIFIED Requirements

### Requirement: State of a far host
A far host that a task names SHALL be ready, take far tasks, and hold the
repository of the task. In a goal with a named base, it also supports a named base
(`hosts`, "Named base capability").

#### Scenario: A host that is not ready
- **GIVEN** a far host that is not ready
- **WHEN** a save has a task that names that host
- **THEN** the `Host:` line is a problem

#### Scenario: A host that takes no far tasks
- **GIVEN** a far host that takes no far tasks
- **WHEN** a save has a task that names that host
- **THEN** the `Host:` line is a problem

#### Scenario: A host with no support of a named base
- **GIVEN** a goal with a named base, and a far host that does not list
  `named-base-v1`
- **WHEN** a save has a task that names that host
- **THEN** the `Host:` line is a problem

#### Scenario: A host with no copy of the repository
- **GIVEN** a ready far host that does not hold the repository of the task
- **WHEN** a save has a task that names that host
- **THEN** the `Host:` line is a problem
