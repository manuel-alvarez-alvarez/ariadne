# Spec Delta

## MODIFIED Requirements

### Requirement: Base of a task's request with no read
Where the forge does not answer and the daemon holds no read of the request, a
request that a task opened SHALL have the base in effect of that task
(`pull-requests`, "Base of a task's request").

#### Scenario: A task's request
- **WHEN** the forge does not answer for a request that a task opened
- **THEN** it is read from the branch of the task, against the base in effect
  of the task
