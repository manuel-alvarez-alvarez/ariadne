## ADDED Requirements

### Requirement: Deletion of a task
The user MAY delete a `failed`, `finished` or `cancelled` task, with a goal or
with none. The deletion SHALL take its sessions, events and usage rows with it,
and leave its goal and the other tasks.

#### Scenario: A failed task of an active goal
- **GIVEN** an `active` goal with a `failed` task and another task
- **WHEN** the user deletes the failed task
- **THEN** the task and its sessions are gone
- **AND** the goal and the other task stay

#### Scenario: An agent that outlived its task
- **GIVEN** a `failed` task with an agent that still runs
- **WHEN** the user deletes the task
- **THEN** the agent is stopped before the task goes

### Requirement: Deletion of a task that has not ended
The deletion of a `pending`, `ready` or `in_progress` task SHALL be refused, and
the refusal says to cancel it first.

#### Scenario: A pending task
- **WHEN** the user deletes a `pending` task
- **THEN** the deletion is refused and the task stays
- **AND** the deletion succeeds after the user cancels the task

### Requirement: Deletion of a task that another one waits for
The deletion of a task SHALL be refused while a task that is neither `finished`
nor `cancelled` depends on it, and the refusal names each such task.

#### Scenario: A pending dependent
- **GIVEN** a `failed` task, and a `pending` task that depends on it
- **WHEN** the user deletes the failed task
- **THEN** the deletion is refused and names the pending task

#### Scenario: A cancelled dependent
- **GIVEN** a `failed` task, and a `cancelled` task that depends on it
- **WHEN** the user deletes the failed task
- **THEN** the task is deleted, and the cancelled task has no dependency

### Requirement: Who deletes a task
Only the user SHALL delete a task.

#### Scenario: An agent
- **WHEN** an agent session asks for the deletion of a task
- **THEN** it is refused and the task stays

### Requirement: Branch and worktree of a deleted task
The deletion of a task SHALL leave its branch, and a worktree that is still on
disk: they can hold work that nothing else has.

#### Scenario: A failed task with a worktree
- **GIVEN** a `failed` task with a worktree
- **WHEN** the user deletes the task
- **THEN** the worktree and the branch are still there
