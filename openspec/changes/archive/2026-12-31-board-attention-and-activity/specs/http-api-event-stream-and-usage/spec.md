## MODIFIED Requirements

### Requirement: Fields of a task row
Each entry of `tasks` SHALL be a `TaskRowDto`, the short row of a task, with
these fields:

```
id, goal_id, title, status, step, stalled, running, reason, branch, pr_url,
operation, depends_on, stacked_on, usage, created_at, updated_at, last_activity_at, host,
host_daemon_id, host_unreachable, host_pending, execution_context
```

#### Scenario: A row of a list
- **WHEN** a client reads a page of tasks
- **THEN** each row holds only what a list shows

#### Scenario: Many tasks
- **WHEN** a client reads a page of many tasks
- **THEN** each row holds the parts of its own task

## ADDED Requirements

### Requirement: Latest session activity of a task row
A task row SHALL carry `last_activity_at` as RFC 3339 text when a session of that task on the answering daemon has recorded activity. The latest such instant wins, including from ended sessions.

#### Scenario: An ended session has the latest activity
- **GIVEN** a task whose ended session last moved at 10:04 and whose live session last moved at 10:02
- **WHEN** a client reads the task row
- **THEN** its `last_activity_at` is 10:04

#### Scenario: A session has no recorded activity
- **GIVEN** a task whose only session has a creation time and no activity time
- **WHEN** a client reads the task row
- **THEN** the row omits `last_activity_at`
