## ADDED Requirements

### Requirement: Task rm
`task rm` SHALL delete a failed, a finished or a cancelled task, behind the
usual confirmation.

#### Scenario: A confirmed deletion
- **WHEN** a user confirms the deletion of a failed task
- **THEN** the task is deleted, and the command prints its id

#### Scenario: A task that has not ended
- **WHEN** a user runs `task rm` on a task in progress
- **THEN** the command fails and names `ariadne task cancel`
