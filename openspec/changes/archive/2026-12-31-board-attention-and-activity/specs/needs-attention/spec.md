## ADDED Requirements

### Requirement: Work of an affected session
A session subject of an attention item SHALL identify its task with `task_id`, or its goal with `goal_id` where it belongs to a goal alone.

#### Scenario: An agent asks a question about a task
- **WHEN** the attention item for the question names the session
- **THEN** the affected session carries the ID of its task
