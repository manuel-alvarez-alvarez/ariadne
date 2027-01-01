# Spec Delta

## MODIFIED Requirements

### Requirement: First worktree of a moved task
The first worktree of a moved task here SHALL start its branch afresh: the tree
and the branch of an earlier run on this host go, and the branch starts at the
forge's copy of it where the branch was pushed, else at the base in
effect of the task (`goal-and-task-lifecycle`, "Base of a linked task branch").

#### Scenario: A pushed branch
- **WHEN** the moved branch was pushed
- **THEN** it restarts at the pushed tip

#### Scenario: A branch never pushed
- **WHEN** the moved branch was never pushed
- **THEN** it restarts from the base

#### Scenario: A named base and a branch never pushed
- **GIVEN** a moved task with the named base `feature/search`
- **WHEN** its branch was never pushed
- **THEN** it restarts from `feature/search`
