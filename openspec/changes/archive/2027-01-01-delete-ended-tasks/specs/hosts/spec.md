## ADDED Requirements

### Requirement: Deletion of a far task
The deletion of a far task SHALL delete its copy on its worker first, and then
the record of the source.

#### Scenario: A failed far task
- **GIVEN** a far task that failed on its worker
- **WHEN** the user deletes it on the source
- **THEN** neither the source nor the worker has the task

### Requirement: Deletion of a far task while its host is away
The deletion of a far task SHALL be refused while its configured host is not
`ready`, and change nothing. A task whose host is no longer configured is
deleted on the source alone.

#### Scenario: A host that does not answer
- **GIVEN** a failed far task whose host is not `ready`
- **WHEN** the user deletes it
- **THEN** the deletion is refused
- **AND** the source and the worker keep the task

### Requirement: Deletion of a copy on its worker
A worker SHALL refuse the deletion of a copy by anyone but its source, and say
that the source owns the task.

#### Scenario: A user of the worker
- **WHEN** the user sends `DELETE /v1/tasks/{id}` to the worker of a far task
- **THEN** the answer is 409 and the copy stays
