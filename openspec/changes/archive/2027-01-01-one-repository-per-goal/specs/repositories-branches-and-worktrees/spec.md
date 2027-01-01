# Spec Delta

## MODIFIED Requirements

### Requirement: Default workflow of a new repository
The default workflow of a repository registered without one SHALL be
`develop-review-merge`.

#### Scenario: No workflow named
- **WHEN** a repository is registered with no default workflow
- **THEN** its default is `develop-review-merge`

#### Scenario: Another default
- **WHEN** a repository is registered or edited with another default
- **THEN** new goals in this repository with no workflow take that default

### Requirement: Workflow of a goal with none named
A goal that leaves its workflow out SHALL take the default of its repository
(`workflows`).

#### Scenario: A goal with no workflow
- **WHEN** a goal is created with no workflow
- **THEN** it takes the default of its repository

### Requirement: Place of an orchestrator
An orchestrator SHALL work in the primary checkout of the repository of its goal,
not a worktree of its own.

#### Scenario: An orchestrator
- **GIVEN** a goal in a repository
- **WHEN** its orchestrator starts
- **THEN** it works in the primary checkout of that repository
