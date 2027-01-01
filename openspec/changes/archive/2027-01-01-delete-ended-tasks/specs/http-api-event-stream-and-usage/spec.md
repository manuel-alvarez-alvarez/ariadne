## MODIFIED Requirements

### Requirement: Live tasks filter
`live=true` SHALL keep the tasks of the goals that are planning or active, ended
tasks too, and the tasks with no goal that are pending, ready or in progress.

#### Scenario: Work of an ended goal
- **WHEN** a client sends `live=true`
- **THEN** no page has the work of an ended goal

#### Scenario: A failed task with no goal
- **GIVEN** a failed task with no goal
- **WHEN** a client sends `live=true`
- **THEN** no page has that task

## ADDED Requirements

### Requirement: Deletion route of a task
`DELETE /v1/tasks/{id}` SHALL delete a task (`goal-and-task-lifecycle`,
"Deletion of a task") and answer 204.

#### Scenario: A failed task
- **WHEN** the user sends the request for a failed task
- **THEN** the answer is 204
- **AND** `GET /v1/tasks/{id}` then answers 404

#### Scenario: A refused deletion
- **WHEN** the deletion is refused
- **THEN** the answer is 409 with the reason

### Requirement: Event of a deleted task
The deletion of a task SHALL publish `task_deleted` with the id of the task, in
the scope of the task and of its goal.

#### Scenario: A stream of one goal
- **GIVEN** a stream that follows one goal
- **WHEN** a task of that goal is deleted
- **THEN** the stream carries `task_deleted` with the id of the task
