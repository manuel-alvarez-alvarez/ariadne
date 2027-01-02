# Spec Delta

## ADDED Requirements

### Requirement: Removal of the worktree of a cut
The daemon SHALL remove a cut worktree after the explanation ends, in `done` or
`failed`, and its agent is gone.

#### Scenario: A done one
- **GIVEN** a landed task explained in a cut
- **WHEN** the explanation ends and the agent is gone
- **THEN** the cut is removed

#### Scenario: A failed one
- **WHEN** the explanation of a cut fails
- **THEN** the cut goes

#### Scenario: A deleted parent
- **WHEN** the parent of the task of a cut is deleted, and the task with it
- **THEN** the cut goes with it

### Requirement: Explanation removed with its subject
An explanation SHALL go with its task and with its pull request row.

#### Scenario: A deleted parent
- **WHEN** a task is deleted with its subtasks (`goal-and-task-lifecycle`,
  "Deletion of a task with subtasks")
- **THEN** the explanation of each of those subtasks is removed

## REMOVED Requirements

### Requirement: Removal of a cut worktree
**Reason**: The rule stays, under a title and with scenarios that name no goal.
**Migration**: See "Removal of the worktree of a cut".

### Requirement: Explanation gone with its subject
**Reason**: The rule stays, under a title and with a scenario that name no goal.
**Migration**: See "Explanation removed with its subject".
