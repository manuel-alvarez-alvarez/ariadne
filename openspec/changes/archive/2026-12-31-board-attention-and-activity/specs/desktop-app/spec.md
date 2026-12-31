## MODIFIED Requirements

### Requirement: Last activity of a task
The last activity SHALL be the latest of the `updated_at` of the task and the
`last_activity_at` of every session of that task, previous ones included. It is
`updated_at` when no session has activity. The board and goal panel SHALL use the task row for both times (`http-api-event-stream-and-usage`, "Latest session activity of a task row"). A session event, including one relayed from a worker, SHALL advance the loaded task row's activity without another task or session list read.

#### Scenario: A session with a later activity
- **GIVEN** a task with a change on 1 January and a session with an activity on
  1 February
- **WHEN** the goal panel shows its card
- **THEN** the last activity is 1 February

#### Scenario: No session activity
- **GIVEN** a task with a change on 1 January and no session
- **WHEN** the goal panel shows its card
- **THEN** the last activity is 1 January

#### Scenario: A worker session moves
- **GIVEN** a far task whose row shows activity at 10:02
- **WHEN** its session event reports activity at 10:04
- **THEN** the row shows 10:04 without reading another task or session list

## ADDED Requirements

### Requirement: Session reads for board attention
The goals board and the task cards of the goal panel SHALL request session pages with `attention=true` to draw attention. They SHALL apply session events to the filtered result and leave `waiting_user` out of the badges.

#### Scenario: A new permission wait
- **GIVEN** the board has loaded all of its attention pages
- **WHEN** a task's session gains `waiting_permission` and the attention list names it
- **THEN** the task shows the badge and its attention block
- **AND** when the reason and the item clear, both go away

#### Scenario: A question from a session without a flag
- **GIVEN** an attention item names a session and identifies the task it works on
- **WHEN** the session has no attention reason
- **THEN** the board still draws the item below that task
