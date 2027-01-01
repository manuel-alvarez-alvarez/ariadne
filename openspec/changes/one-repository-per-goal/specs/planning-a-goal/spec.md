# Spec Delta

## MODIFIED Requirements

### Requirement: One session in the checkout of the goal
A goal with a local orchestrator SHALL open with one session in the primary
checkout of its repository.

#### Scenario: A new goal
- **WHEN** a goal with a local orchestrator is created
- **THEN** one session opens in the primary checkout of its repository

### Requirement: Content of the orchestrator briefing
The orchestrator briefing SHALL describe the goal, its workflow and its
repository. The workflow part is the name, then one line per column with its
id, title, skills, capability band, and description.

#### Scenario: A workflow and its columns
- **WHEN** the orchestrator is briefed
- **THEN** the briefing names the workflow and its columns

#### Scenario: The repository
- **WHEN** the orchestrator is briefed
- **THEN** the briefing names the repository of the goal with its base branch

#### Scenario: Every repository
- **GIVEN** a goal that had several repositories before the upgrade
- **WHEN** the orchestrator is briefed
- **THEN** the briefing names the repository that the goal kept, and no other

#### Scenario: No forge
- **WHEN** the orchestrator's own texts are read
- **THEN** they name no forge

### Requirement: Workflow of a goal in planning
The workflow of a goal SHALL be chosen when the goal is created, or taken from
the default of its repository (`workflows`).

#### Scenario: No workflow named
- **GIVEN** a goal created with no workflow
- **WHEN** it is planned
- **THEN** it runs on its repository's default

## RENAMED Requirements

- FROM: `### Requirement: One session in the first checkout`
- TO: `### Requirement: One session in the checkout of the goal`
