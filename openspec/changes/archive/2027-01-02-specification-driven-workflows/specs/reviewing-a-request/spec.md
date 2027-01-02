# Spec Delta

## MODIFIED Requirements

### Requirement: Review task of an ask
A review ask SHALL make one task of the review operation, with no parent, and a
stop or an end finishes it.

#### Scenario: A first ask
- **WHEN** the user asks for a review
- **THEN** one task with no parent and no orchestrator is made
- **AND** the task and the request name each other

### Requirement: Column of a review task
The task SHALL have no parent, with the fixed `review` column (`workflows`,
"Column of a review operation") as its one column, saved as the steps of each
other task are, and `pr-review` as its workflow name.

#### Scenario: The task of a review
- **WHEN** a review task is read
- **THEN** it has no parent, the column `review` and the workflow `pr-review`

### Requirement: Session of a review task
The session SHALL carry the task and the agent, so the board, the task panel,
the session panel, its history and its usage read it as any other task's.

#### Scenario: The board
- **WHEN** the board shows a review task
- **THEN** it reads the session as that of any other task

## REMOVED Requirements

### Requirement: Upgrade of operation goals
**Reason**: An upgrade of an earlier release made each review goal and each
babysit goal a task. It is history, and after the upgrade of this release no
goal exists. The store keeps that step, so a database of each earlier release
still opens.

**Migration**: See `goal-and-task-lifecycle`, "Task without a goal at the
upgrade", for what such a task becomes.
