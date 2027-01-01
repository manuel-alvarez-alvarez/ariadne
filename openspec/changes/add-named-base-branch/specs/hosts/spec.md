# Spec Delta

## ADDED Requirements

### Requirement: Named base capability
A worker that takes a named base SHALL advertise it as `named-base-v1` in the
capabilities of its protocol (see "Remote task protocol").

#### Scenario: A protocol read
- **WHEN** a client reads the protocol of a worker
- **THEN** it lists `named-base-v1`

### Requirement: Named base in a worker draft
The draft of a task with a named base, of a goal or of none, SHALL carry it as
`base_branch`. The draft of a task with no named base carries none.

#### Scenario: A task of a goal
- **GIVEN** a goal with the named base `feature/search`
- **WHEN** the source sends the draft of one of its tasks
- **THEN** the draft has `base_branch` `feature/search`

#### Scenario: A task without a goal
- **GIVEN** a task without a goal, with the named base `release/2.1`
- **WHEN** the source sends its draft
- **THEN** the draft has `base_branch` `release/2.1`

#### Scenario: No named base
- **WHEN** the source sends the draft of a task with no named base
- **THEN** the draft has no `base_branch`, so a worker of an older release takes it

### Requirement: Named base in the linked goal
The create of a linked goal on the host (see "Linked goal on the host") SHALL
carry the named base of the goal as `base_branch`, and none where the goal has
none.

#### Scenario: A legacy far task
- **GIVEN** a goal with the named base `feature/search` and an unsent legacy far
  task
- **WHEN** the daemon sends the task
- **THEN** the linked goal on the host has the named base `feature/search`

### Requirement: Named base on the worker
The worker SHALL take the `base_branch` of a draft or of a linked goal as the
named base of that work, and never the base branch of its own repository in its
place.

#### Scenario: A worker repository on another base
- **GIVEN** a worker whose repository is on `main`, and a draft with the
  `base_branch` `feature/search`
- **WHEN** the task runs there
- **THEN** its branch starts at `feature/search` of the remote
- **AND** its gates, its diff and its request use `feature/search`

#### Scenario: A source of an older release
- **WHEN** a source sends a draft with no `base_branch`
- **THEN** the base in effect of the task is the base branch of the worker's
  repository, as before

### Requirement: No creation of a base on a worker
A worker SHALL make and push no base branch for a draft or for a linked goal. The
source made the branch at its own create
(`repositories-branches-and-worktrees`, "Absent named base").

#### Scenario: A base that the worker lacks
- **GIVEN** a worker checkout with no `feature/search`
- **WHEN** it gets a draft with that `base_branch`
- **THEN** it takes the draft and makes no branch `feature/search`

### Requirement: Named base that the remote of a worker lacks
The start of a task on a worker SHALL fail where the remote lacks the named base,
and its error names the branch (`repositories-branches-and-worktrees`, "Visible
start error").

#### Scenario: A base that was not pushed
- **GIVEN** a base that the source made with the forge integration off
- **WHEN** a task on it starts on a worker
- **THEN** the start fails, and the error names the branch
- **AND** the task does not start on the base branch of the worker's repository

### Requirement: Named base support of an eligible far host
For a task with a named base, a far host MUST also list `named-base-v1` (see
"Named base capability").

#### Scenario: No support
- **GIVEN** a far host that lacks `named-base-v1`
- **WHEN** the daemon places a task with a named base
- **THEN** that host does not get the task, and the reason that it gives for the
  host names `named-base-v1`

#### Scenario: A task with no named base
- **WHEN** the daemon places a task with no named base
- **THEN** that host can get the task

### Requirement: Named host with no named base support
A create or a move that names a far host SHALL answer `409` where the task has a
named base and the host lacks `named-base-v1`. The message names the host and
asks for its upgrade.

#### Scenario: A create
- **WHEN** a create with a named base names a host that lacks `named-base-v1`
- **THEN** the answer is `409` with the host and the upgrade, and no task is made

#### Scenario: A move
- **WHEN** a move takes a task with a named base to such a host
- **THEN** the answer is `409`, and the task stays where it is

### Requirement: Legacy far task and a host with no named base support
A legacy far task of a goal with a named base SHALL fail before its send where the
host lacks `named-base-v1`, with a reason that names the host and its upgrade.

#### Scenario: An older host
- **GIVEN** an unsent legacy far task of a goal with a named base
- **WHEN** it is free to go to a host that lacks `named-base-v1`
- **THEN** it is `failed` with that reason
- **AND** the host has no linked goal and no task of it

### Requirement: Base branch of a projected task
A projection SHALL give the `base_branch` that the worker gives. Where the worker
gives none or has not answered yet, the source gives the base in effect by its own
records.

#### Scenario: A named base before the first answer
- **GIVEN** a far task with the named base `feature/search` and no answer of its
  worker
- **WHEN** a client reads the task on the source
- **THEN** `base_branch` is `feature/search`

#### Scenario: A worker of an older release
- **GIVEN** a far task with no named base, in a source repository on `main`, on a
  worker of an older release
- **WHEN** a client reads the task on the source
- **THEN** `base_branch` is `main`

## MODIFIED Requirements

### Requirement: Fields that a move keeps
The task SHALL keep its id, title and its provenance, description, branch, named
base, agents, dependencies and goal. A task of no goal keeps its workflow.

#### Scenario: A moved task
- **WHEN** a task moves
- **THEN** these fields are the same

#### Scenario: A named base on each host
- **GIVEN** a task without a goal, with the named base `release/2.1`
- **WHEN** it moves from `local` to a worker, to a second worker and back to
  `local`
- **THEN** its base in effect is `release/2.1` on each of them
