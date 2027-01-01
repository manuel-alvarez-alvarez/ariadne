# Spec Delta

## MODIFIED Requirements

### Requirement: Content of the orchestrator briefing
The orchestrator briefing SHALL describe the goal, its workflow and its
repository. The workflow part is the name, then one line per column with its
id, title, skills, capability band, and description.

#### Scenario: A workflow and its columns
- **WHEN** the orchestrator is briefed
- **THEN** the briefing names the workflow and its columns

#### Scenario: The repository
- **WHEN** the orchestrator is briefed
- **THEN** the briefing names the repository of the goal with the base of the goal
  (`prompts-and-simplified-technical-english`, "Base in a briefing")

#### Scenario: Every repository
- **GIVEN** a goal that had several repositories before the upgrade
- **WHEN** the orchestrator is briefed
- **THEN** the briefing names the repository that the goal kept, and no other

#### Scenario: No forge
- **WHEN** the orchestrator's own texts are read
- **THEN** they name no forge
