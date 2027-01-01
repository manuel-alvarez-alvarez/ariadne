## MODIFIED Requirements

### Requirement: Events that invalidate the list
A client SHALL read this list live: it invalidates it on the same SSE events
that already carry its evidence, rather than on a dedicated event. A fresh
`GET /v1/attention` on each is simpler than a patch of a derived list by hand.

```
session_updated
task_updated
task_deleted
repository_updated
repository_deleted
goal_deleted
goal_updated           the orchestrator's confirmed-turn and give-up marks
pull_requests_changed  the reviewer's give-up mark
```

#### Scenario: Evidence of a goal
- **WHEN** a `goal_updated` event comes
- **THEN** Desktop reads the attention list again

#### Scenario: Evidence of a reviewer
- **WHEN** a `pull_requests_changed` event comes
- **THEN** Desktop reads the attention list again
- **AND** `--watch` of the CLI draws the list again on a `goal_updated` or a
  `pull_requests_changed` event

#### Scenario: A deleted failed task
- **GIVEN** a failed task with an item
- **WHEN** a `task_deleted` event names the task
- **THEN** Desktop reads the attention list again, and the item is gone
