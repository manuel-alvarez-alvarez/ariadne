# Spec Delta

## ADDED Requirements

### Requirement: First frame of a subtask that the host made
Where a frame names a task that the source does not know, and its parent is a
far task of the source on that host, the source SHALL record it as a far task
under that parent, and then write it from the frame (`hosts`, "Subtasks of a far
task in source views").

#### Scenario: A new subtask
- **GIVEN** a far task on `box`
- **WHEN** the frame of a new subtask of it arrives
- **THEN** the source records the subtask under that task, and no request goes
  to `box`

#### Scenario: A parent of another host
- **GIVEN** a far task on `box`
- **WHEN** a frame of `crate` names a subtask of it
- **THEN** the source writes nothing

### Requirement: Subtasks in the batched read
The answer of the batched read SHALL also hold, for each task that it names,
each subtask that the host made for it, at each depth. So a subtask that was
made while the link was down reaches the source (see "Answer of the batched
read").

#### Scenario: A subtask made while the link was down
- **GIVEN** a far task on `box`, and a stream that did not resume
- **WHEN** the source reads the task in the batched read
- **THEN** the answer has the subtask that `box` made in between, and the source
  records it

### Requirement: Send under way when a stream does not resume
A send still under way SHALL stay stale until its recovery records the current
task of the host. A refused send holds nothing back.

#### Scenario: A send under way
- **WHEN** the stream does not resume during a send
- **THEN** the task stays stale until the recovery

#### Scenario: A refused send
- **WHEN** a send is refused while its parent lets the task start
- **THEN** it holds nothing back

#### Scenario: A held frame
- **WHEN** a frame of a task is held
- **THEN** the cursor holds and the task stays stale until the replay

### Requirement: Dispatch of an event of a parent
A local event of a task SHALL also go to the worker of each host that has a far
subtask of it.

#### Scenario: A parent with far subtasks
- **GIVEN** a parent with far subtasks on two hosts
- **WHEN** the parent passes its fan-out step
- **THEN** the workers of both hosts get the event

#### Scenario: A cancelled parent
- **WHEN** that parent is cancelled
- **THEN** both workers get the event, and each one asks its host to cancel the
  subtask there

### Requirement: Request with no answer
A request that is not answered SHALL be tried again after the far retry delay,
for its own task alone.

#### Scenario: A subtask
- **WHEN** a request for a far subtask gets no answer
- **THEN** only that request is tried again after the far retry delay

#### Scenario: A task with no parent
- **WHEN** the reservation of a task with no parent gets no answer
- **THEN** it is tried again

### Requirement: Digest format with the repository options
A host whose repository digest covers the `landing` and the `specification`
SHALL answer another digest `format` than a host of the release before. So each
of two daemons on two releases falls back to the full push (see "Unknown digest
format").

#### Scenario: An older host
- **GIVEN** a source of this release, and a host of the release before
- **WHEN** the source reads the digest of the host
- **THEN** the full push runs, by the rules of `hosts`, "Workflows and options
  of a host of the release before"

#### Scenario: An older source
- **GIVEN** a source of the release before, and a host of this release
- **WHEN** the source reads the digest
- **THEN** its full push runs, and the host refuses each document in the text
  form

### Requirement: Open tasks of the fleet state
The tasks of the fleet state SHALL be each task with no parent that is not
`finished` or `cancelled`, and each subtask below one of them, whatever the
status of that subtask.

#### Scenario: A finished subtask
- **GIVEN** a parent that waits for its subtasks, with one `finished` subtask
- **WHEN** a host reads the fleet state
- **THEN** it has the parent and the subtask

#### Scenario: A task that no worker answered for
- **WHEN** a worker has not answered for a task with no parent
- **THEN** the fleet state still has it

#### Scenario: A removed task
- **WHEN** a task is removed
- **THEN** it leaves the fleet state

### Requirement: Ended tree in the fleet state
A `finished` or `cancelled` task with no parent SHALL leave the fleet state,
with each subtask below it.

#### Scenario: An ended parent
- **WHEN** a parent finishes
- **THEN** it leaves with its subtasks

### Requirement: Change that orders the tasks of the fleet state
A task (a far one too) SHALL have changed when it was created or moved to
another status, of which a dependency failure is one. So an edit of a field that
the state does not hold never moves it in or out.

#### Scenario: An edit of an excluded task
- **WHEN** an excluded task is edited
- **THEN** it stays out

#### Scenario: A dependency failure of an excluded far task
- **WHEN** an excluded far task fails for a dependency
- **THEN** it moves into the state

## MODIFIED Requirements

### Requirement: Source task
A source task SHALL be a task whose remote execution context names the daemon ID
of the source (`source_daemon_id`), a subtask that the host made for such a task
(`hosts`, "Subtasks of a far task"), or a legacy mirror task, which has an
`origin_task_id`.

#### Scenario: A task of this source
- **WHEN** the context of a task names the source
- **THEN** it is a source task

#### Scenario: A subtask made on the host
- **GIVEN** a source task on the host
- **WHEN** its agent creates a subtask there
- **THEN** the subtask is a source task of the same source, at each depth of the
  tree

### Requirement: Events that a link stream does not send
A link stream SHALL send no `agent_event`, no catalog, repository, permission,
forge, issue, request, dashboard or attention event, and no `host_updated` of
another host.

#### Scenario: A repository event
- **WHEN** the host publishes a repository event
- **THEN** the link stream does not send it

### Requirement: No other worker of an event
No other worker SHALL get a local task event.

#### Scenario: An unrelated host
- **WHEN** a host has no task or reference of the change
- **THEN** its worker does not get the event

### Requirement: Worker acts on one object
A worker that gets an event SHALL act on that task alone, and for an event of a
parent on the far subtasks of it on its own host.

#### Scenario: One event
- **WHEN** a worker gets an event of one task
- **THEN** it acts on that task only

### Requirement: No list read on an event
A worker SHALL read no list from the host on an event: no list of tasks, and no
read of other far tasks or references.

#### Scenario: A task change
- **WHEN** a local task changes
- **THEN** the worker sends no list read

### Requirement: Requests only for due actions
A worker SHALL send a request to the host only when an action is due: the send
of a draft that the host did not acknowledge (`hosts`, "Replay of a lost
creation response"), a cancel, an authorization, a dependency failure, a
dependency retry, a retry, or a revoke of a draft (`hosts`, "Revoke by the
follower").

#### Scenario: A routed event with nothing due
- **WHEN** an event needs no action
- **THEN** the worker sends no request

#### Scenario: A local cancel after the record
- **WHEN** the user cancels a recorded task
- **THEN** the cancel reaches the host

#### Scenario: A cancel during a send
- **WHEN** the user cancels during a send
- **THEN** the cancel reaches the task the host made

#### Scenario: A cancel after a lost send answer
- **WHEN** the send answer was lost and the user cancels
- **THEN** the cancel reaches the task the host made

#### Scenario: A cancel of a task the host lost
- **WHEN** the host lost the task
- **THEN** the cancel is sent once

### Requirement: Conflict reads one object
An action that answers `409` SHALL read its one task by its id, with `GET
/v1/tasks/{id}`, and no list.

#### Scenario: A conflict
- **WHEN** an action gets `409`
- **THEN** the worker reads that one task

### Requirement: Digest of a repository
The `repository:<host repository id>` item SHALL cover `default_workflow`,
`description`, `permission_mode`, `landing`, `specification`, `base_branch`,
`forge.enabled`, `forge.webhook_enabled` and `forge.poll_interval_minutes`
(`hosts`, "Settings of a matched repository", "Webhook settings of a matched
repository").

#### Scenario: A changed permission mode
- **WHEN** the permission mode changes
- **THEN** the digest changes

#### Scenario: A landing that the host changed
- **GIVEN** a matched repository on `merge` here
- **WHEN** its `landing` on the host is `pr`
- **THEN** the digest differs, and the push sets `merge` on the host

### Requirement: Digest of a workflow
The `workflow:<name>` item SHALL cover the YAML document as its text.

#### Scenario: A changed workflow
- **WHEN** the document changes
- **THEN** the digest changes

#### Scenario: A changed comment
- **WHEN** only a comment of a document changes here
- **THEN** the digest changes, and the document is pushed

### Requirement: Capability of part C
A host with part C SHALL list `fleet-state-v2` in `capabilities` of `GET
/v1/remote-tasks/protocol`.

#### Scenario: A protocol read
- **WHEN** a client reads the protocol
- **THEN** it lists `fleet-state-v2`

#### Scenario: A daemon of the release before
- **GIVEN** two daemons on two releases, one of which lists `fleet-state-v1` and
  knows the goals of a fleet state
- **WHEN** the link between them is up
- **THEN** no fleet state is pushed, and every other part of the link works

### Requirement: Only additions of part A to the capabilities
Part A SHALL be the only part that adds to this list, except `fleet-state-v2`
(see "Capability of part C").

#### Scenario: The list
- **WHEN** a client reads the capabilities of a host
- **THEN** the link adds only `link-stream-v1` and `fleet-state-v2`

### Requirement: Task entries of the fleet state
`tasks` SHALL have one entry for each task of the fleet, with `id`, `parent_id`
(null for a task with no parent), `title`, `status` and `host`, the host that
runs the task as the source names it (`local` for the source).

#### Scenario: A far task
- **WHEN** a task runs on `box`
- **THEN** its entry has the host `box`

#### Scenario: A subtask
- **GIVEN** a parent on this daemon with a subtask on `box`
- **WHEN** a host reads the fleet state
- **THEN** the entry of the subtask has the id of the parent, and the host `box`

### Requirement: Truncated flag
`truncated` SHALL be true where the size limit left out a task (see "Task limit
of the fleet state").

#### Scenario: More than the limit
- **WHEN** the source has more than 500 tasks
- **THEN** `truncated` is true

### Requirement: One push for each settle
The source SHALL send at most one push to a host each settle time of 1 second,
with the newest content.

#### Scenario: Many changes
- **WHEN** many changes come within a second
- **THEN** one push carries them

#### Scenario: A slow push
- **WHEN** a push is slow and a newer revision exists
- **THEN** the newer one is not marked as sent

#### Scenario: A restart of the source
- **GIVEN** a source that restarts and moves every host at once
- **WHEN** the moves come
- **THEN** one push carries them all

#### Scenario: The traffic of a busy minute
- **GIVEN** the store of this daemon shows 447 task status changes in 9.5 days,
  12 in its busiest minute
- **WHEN** that minute runs at the size limit of the fleet state
- **THEN** it costs about 24 KB/s for each host, and a state with one parent and
  nine subtasks is about 2 KB

### Requirement: Bus follow of the fleet pusher
The part C pusher SHALL follow the local bus for the changes of the fleet
content.

#### Scenario: A local change
- **WHEN** a task changes
- **THEN** the fleet pusher sees it

### Requirement: Scope of fleet_updated
`fleet_updated` SHALL have no task scope.

#### Scenario: A scoped client
- **WHEN** a client filters by a task
- **THEN** the event has no scope

## REMOVED Requirements

### Requirement: Send under way at a failed resume
**Reason**: The store holds no goal: its scenario named the status of one.
**Migration**: See "Send under way when a stream does not resume".

### Requirement: Dispatch of a goal event
**Reason**: The store holds no goal: a parent stands where a goal stood.
**Migration**: See "Dispatch of an event of a parent".

### Requirement: End of a legacy linked goal
**Reason**: The path of linked goals is gone. Each far task uses the worker
draft protocol.
**Migration**: The task that the upgrade of the host makes from a linked goal
ends when its subtasks end (`goal-and-task-lifecycle`, "Linked goal after the
upgrade"), so the source sends no end. A cancel goes to each linked task.

### Requirement: Ended linked goal and its end action
**Reason**: The path of linked goals is gone. Each far task uses the worker
draft protocol.
**Migration**: None: the source sends no end of a linked goal.

### Requirement: Retry of an unanswered request
**Reason**: The store holds no goal: its scenarios named a task with none.
**Migration**: See "Request with no answer".

### Requirement: Goal entries of the fleet state
**Reason**: The store holds no goal: the fleet state has tasks alone.
**Migration**: See "Task entries of the fleet state": an entry names its parent.

### Requirement: Goals of the fleet state
**Reason**: The store holds no goal: the fleet state has tasks alone.
**Migration**: See "Open tasks of the fleet state".

### Requirement: Tasks of the fleet state
**Reason**: The store holds no goal: its scenario named a task with none.
**Migration**: See "Open tasks of the fleet state".

### Requirement: Ended goal in the fleet state
**Reason**: The store holds no goal: a tree of tasks stands where a goal stood.
**Migration**: See "Ended tree in the fleet state".

### Requirement: Goal limit of the fleet state
**Reason**: The store holds no goal: one limit covers each task.
**Migration**: See "Task limit of the fleet state".

### Requirement: Change that orders the fleet state
**Reason**: The store holds no goal: its scenario named one.
**Migration**: See "Change that orders the tasks of the fleet state".
