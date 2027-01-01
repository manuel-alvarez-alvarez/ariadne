## MODIFIED Requirements

### Requirement: Tasks that the Active view hides
Active SHALL hide the finished, the cancelled and the failed tasks: no agent
works on them.

#### Scenario: A goal with a finished task
- **GIVEN** an active goal with a finished task and a task in progress
- **WHEN** the user picks Active
- **THEN** the board shows only the row of the task in progress

#### Scenario: A failed task of an active goal
- **GIVEN** an active goal with a failed task and a task in progress
- **WHEN** the user picks Active
- **THEN** the board shows only the row of the task in progress

#### Scenario: A failed task with no goal
- **GIVEN** a failed task with no goal
- **WHEN** the user picks Active, and then All
- **THEN** the board hides the row under Active
- **AND** the board shows the row under All

### Requirement: Same tasks in each form of Group
Each form of `Group` SHALL show the same tasks: those that the status filter,
the title search and the host selection leave.

#### Scenario: Active filter
- **GIVEN** a board with tasks in each status, and each fold open
- **WHEN** the user picks each form of `Group` under the Active filter
- **THEN** each form shows the same tasks, with no finished, no
  cancelled and no failed one

#### Scenario: Title search
- **GIVEN** a board with a search for `later`
- **WHEN** the user picks each form of `Group`
- **THEN** each form shows the same tasks

#### Scenario: Picked host
- **GIVEN** the tasks `here` on `local`, and `there` and `alone there` on `box`
- **WHEN** the user picks each form of `Group` with `box` as the picked host
- **THEN** each form shows `there` and `alone there` alone

#### Scenario: Far task under a picked host
- **GIVEN** a task on `box`, and `box` as the picked host
- **WHEN** the user picks each form of `Group`
- **THEN** the row of the task names no host, and the board has no Host column

#### Scenario: Far task with no goal
- **GIVEN** a task with no goal that `local` holds and that runs on `box`
- **AND** a board that reads the two hosts
- **WHEN** the user picks each form of `Group`
- **THEN** each form shows the row of `local` one time, with the host `box`
- **AND** no form shows the copy of `box`

#### Scenario: More tasks to load
- **GIVEN** a host with 5 tasks that gives 3 in its first page
- **WHEN** the user presses `Load more tasks` in a form of `Group`
- **THEN** that form shows the 5 tasks

## ADDED Requirements

### Requirement: Delete task in the task menu
The task menu SHALL have Delete task for a failed, a finished or a cancelled
task, and for no other.

#### Scenario: A failed task
- **WHEN** the user opens the menu of a failed task
- **THEN** the menu has Delete task

#### Scenario: A task in progress
- **WHEN** the user opens the menu of a task in progress
- **THEN** the menu has no Delete task

### Requirement: Confirmation of Delete task
Delete task SHALL ask for a confirmation that names the task, and says that its
sessions go and that its branch and its worktree stay.

#### Scenario: A confirmed deletion
- **WHEN** the user confirms Delete task
- **THEN** the app sends `DELETE /v1/tasks/{id}` to the daemon that supplied the
  task
- **AND** a toast says "Task deleted"

### Requirement: Refusal of Delete task
The dialog of Delete task SHALL stay open on a refusal and show the reason of
the daemon.

#### Scenario: A task that another one waits for
- **WHEN** the daemon answers the deletion with 409 and a reason
- **THEN** the dialog shows that reason
- **AND** the panel of the task stays open

### Requirement: Panel of a deleted task
The panel of a task SHALL close when the user deletes the task from it.

#### Scenario: A deletion from the panel
- **GIVEN** the panel of a failed task
- **WHEN** the user confirms Delete task and the daemon deletes the task
- **THEN** the panel closes

### Requirement: Deleted task in the cached lists
A `task_deleted` event SHALL take the task out of the app with no reload: the
app drops what it holds of the task, and reads the lists of tasks, goals,
sessions and attention items again.

#### Scenario: A task that the CLI deletes
- **GIVEN** a board that shows a failed task
- **WHEN** a `task_deleted` event names the task
- **THEN** the board shows no row of the task
