# Goal and task lifecycle Specification

## Purpose

What a goal and a task are, the states they move through, and who may move them.
Every other spec assumes this vocabulary.

Every goal runs on a workflow. `workflows` settles the columns, the staffing and
the step moves inside `in_progress`.

In scope:

- goal statuses
- task statuses
- the transition table and its actors
- the audit trail
- dependencies
- the named base of a goal or of a task, and the base in effect
- cancellation, failure and retry
- what deleting a goal takes with it

Out of scope:

- how each state is worked: planning (`planning-a-goal`) and the columns of the
  workflow (`workflows`)
- how sessions are started for it (`sessions-terminals-and-logs`,
  `scheduler-attention-and-watchdogs`)

## Requirements

### Requirement: Goal statuses
A goal SHALL be `planning`, `active`, `completed` or `cancelled`.

#### Scenario: The status of a goal
- **WHEN** a client reads a goal
- **THEN** its status is one of the four

### Requirement: Terminal goal statuses
`completed` and `cancelled` SHALL be terminal goal statuses.

#### Scenario: An ended goal
- **GIVEN** a goal that is `completed` or `cancelled`
- **THEN** it stays in that status

### Requirement: Opening status of a goal
A goal with a local orchestrator SHALL open in `planning`.

#### Scenario: A new goal
- **WHEN** the user creates a goal with a local orchestrator
- **THEN** the goal is `planning`

### Requirement: Sessions of a new goal
A goal with a local orchestrator SHALL open with only that orchestrator session
running.

#### Scenario: A new goal
- **WHEN** the user creates a goal with a local orchestrator
- **THEN** only the orchestrator session runs

### Requirement: Approval of the plan makes the goal active
The user's approval of the plan document SHALL move the goal to `active`
(`planning-a-goal`, `plan-documents`).

#### Scenario: An approved plan
- **GIVEN** a `planning` goal with a plan document
- **WHEN** the user approves the plan document
- **THEN** the goal is `active`

### Requirement: Approval of the plan starts the tasks
The user's approval of the plan document SHALL start every task at once
(`planning-a-goal`, `plan-documents`).

#### Scenario: The tasks of an approved plan
- **WHEN** the user approves the plan document
- **THEN** every task starts at once

### Requirement: Completion of a goal
A goal SHALL be `completed` when its orchestrator or the user says so, with
`complete_goal` (`planning-a-goal`).

#### Scenario: A completion
- **GIVEN** an `active` goal whose tasks are all terminal
- **WHEN** the orchestrator or the user calls `complete_goal`
- **THEN** the goal is `completed`

### Requirement: Completion with an unfinished task
The completion of a goal SHALL be refused while any task is not terminal.

#### Scenario: An unfinished task
- **GIVEN** a goal with a task that is not terminal
- **WHEN** a completion is asked
- **THEN** it is refused

### Requirement: Cancellation of a goal
A goal SHALL be `cancelled` when the user cancels it.

#### Scenario: A cancellation
- **WHEN** the user cancels the goal
- **THEN** the goal is `cancelled`

#### Scenario: The tasks of a cancelled goal
- **WHEN** the user cancels a goal with tasks
- **THEN** every unfinished task is `cancelled` and none is `failed`

### Requirement: Reason on the tasks of a cancelled goal
The cancellation of a goal SHALL record the reason on every task that it takes
with it.

#### Scenario: A cancelled task
- **WHEN** the user cancels a goal
- **THEN** each task that is cancelled with it carries the reason

### Requirement: No completion by the daemon
The daemon SHALL NOT decide on anybody's behalf that a goal is met. Whether the
goal is met is a judgement about the work.

#### Scenario: Every task ended
- **GIVEN** a goal whose tasks all ended
- **WHEN** nobody calls `complete_goal`
- **THEN** the daemon does not complete the goal

### Requirement: Completion in one transaction
The check of the tasks and the write of `completed` SHALL be one write
transaction. So a task that a linked goal admits at the same time (see "New task
in an ended linked goal") either comes first and refuses the completion, or
comes after and is refused.

#### Scenario: A task admitted first
- **GIVEN** a linked goal that admitted a task that is not terminal
- **WHEN** a completion is asked
- **THEN** the completion is refused and names the task

#### Scenario: A completion first
- **GIVEN** a linked goal that is completed
- **WHEN** a task for a new origin task is created in it
- **THEN** the task is refused

### Requirement: Task statuses
A task SHALL be `pending`, `ready`, `in_progress`, `finished`, `cancelled` or
`failed`.

#### Scenario: The status of a task
- **WHEN** a client reads a task
- **THEN** its status is one of the six

### Requirement: Terminal task statuses
`finished` and `cancelled` SHALL be terminal task statuses.

#### Scenario: A frozen status
- **GIVEN** a task that is `finished` or `cancelled`
- **WHEN** an actor asks for another status
- **THEN** the move is refused

### Requirement: Failed task is retryable
A `failed` task SHALL be retryable.

#### Scenario: A retry
- **GIVEN** a `failed` task with every column staffed
- **WHEN** the user retries it
- **THEN** the task leaves `failed`

### Requirement: Status of a task on its columns
A task SHALL be `in_progress` from its first column to its last. The column that
it is on SHALL be the task's `step`, not a status (`workflows`).

#### Scenario: A task on a middle column
- **GIVEN** a task on a column of its workflow
- **WHEN** a client reads it
- **THEN** its status is `in_progress` and its `step` names the column

#### Scenario: A step move
- **WHEN** a step move is asked
- **THEN** it reaches only an adjacent column

### Requirement: Transition table
Ordinary status changes SHALL be checked against one transition table, which
names both the move and the actor allowed to make it: `orchestrator`, `agent`,
`daemon` or `user`. The legal moves are in the requirements that follow.

#### Scenario: Every move and actor
- **WHEN** each of the six statuses is moved to each status by each of the four
  actors
- **THEN** each move is legal or refused exactly as the table says

#### Scenario: A walk through the statuses
- **WHEN** a task moves `pending`, `ready`, `in_progress`, `finished`
- **THEN** each move is accepted

### Requirement: Move from pending to ready
The daemon SHALL move a task `pending → ready` when every dependency has
finished, or when the task starts on its upstream branches (see "Start on the
upstream branches").

#### Scenario: Finished dependencies
- **GIVEN** a `pending` task of an `active` goal, not an unauthorized draft,
  with all dependencies finished
- **WHEN** the daemon reconciles it
- **THEN** it is `ready`

### Requirement: Move from ready back to pending
The orchestrator or the daemon SHALL move a task `ready → pending` when
dependencies are added back.

#### Scenario: A new dependency
- **GIVEN** a `ready` task
- **WHEN** an unfinished dependency is added to it
- **THEN** it is `pending`, with an audit row

### Requirement: Wait of a retried task
The daemon SHALL move a retried task `ready → pending` when it has a dependency
that has not finished: it waits for that dependency as any pending task does. So
a task failed by its dependency is retried with that dependency, not cancelled
and created again.

#### Scenario: A retry before the dependency finished
- **GIVEN** a task that failed because of its dependency, and the dependency is
  retried
- **WHEN** the task is retried before that dependency finished
- **THEN** it waits for the dependency
- **AND** it starts when the dependency finishes

#### Scenario: A retry after the dependency landed
- **GIVEN** a task retried after its dependency landed
- **WHEN** the daemon reconciles it
- **THEN** it is not failed again

### Requirement: Move from ready to in progress
The daemon SHALL move a task `ready → in_progress` when the first column's agent
starts.

#### Scenario: The first agent
- **GIVEN** a `ready` task
- **WHEN** the agent of its first column starts
- **THEN** the task is `in_progress`

### Requirement: Finish through complete_step
An agent or the daemon SHALL move a task `in_progress → finished` through
`complete_step` on the last column.

#### Scenario: The last column
- **GIVEN** a task on its last column
- **WHEN** its agent calls `complete_step`
- **THEN** the task is `finished`

### Requirement: Finish of a merged request
The daemon SHALL move a task `in_progress → finished` once a merged request's
column is last and its agent fell quiet (`workflows`).

#### Scenario: A merged request
- **GIVEN** a last column whose request is merged
- **WHEN** its agent falls quiet
- **THEN** the daemon finishes the task

### Requirement: Retry of a failed task
The user, the orchestrator or the daemon SHALL move a task `failed → ready`,
which is a retry. The daemon's retry is the automatic retry
(`scheduler-attention-and-watchdogs`, "Automatic retry").

#### Scenario: A retry
- **GIVEN** a `failed` task whose dependencies finished, with every column
  staffed
- **WHEN** the user, the orchestrator or the daemon retries it
- **THEN** it is `ready`

### Requirement: Who cancels a task
The user and the orchestrator SHALL be able to cancel a task, above the
transition table. The orchestrator can both cancel and retry, because the daemon
wakes it when a task fails, and retrying or giving up is the answer that it is
woken for (`planning-a-goal`).

#### Scenario: A cancellation by the orchestrator
- **GIVEN** a task that is not `finished` or `cancelled`
- **WHEN** the orchestrator cancels it
- **THEN** the task is `cancelled`

### Requirement: Who fails a task
Only the daemon or one of the task's own agents SHALL fail a task, above the
transition table.

#### Scenario: A column's agent
- **GIVEN** a task that an agent works on
- **WHEN** that agent fails it with a reason
- **THEN** the task is `failed` with the reason on it

#### Scenario: The orchestrator
- **WHEN** the orchestrator tries to fail a task
- **THEN** it is refused and the task stays where it was

### Requirement: Refusal of a cancellation
Cancellation SHALL be refused only after a task is `finished` or `cancelled`.

#### Scenario: A finished task
- **GIVEN** a `finished` task
- **WHEN** the user cancels it
- **THEN** the cancellation is refused

### Requirement: Sentence of a refused transition
A refused transition SHALL be answered with a sentence that names what would
have worked, in the API's own status vocabulary, not with a type name.

#### Scenario: A refusal
- **WHEN** a move is refused
- **THEN** the sentence names the refused command in status words
- **AND** it holds no type name

### Requirement: Transition and audit row in one transaction
The store SHALL validate the transition and write the audit row in one
transaction: an illegal transition changes nothing and records nothing.

#### Scenario: An illegal transition
- **WHEN** an illegal transition is asked
- **THEN** the task is unchanged and no audit row is written

### Requirement: No move to the same status
No status SHALL move to itself, so two writers that race to the same status
leave one of them refused.

#### Scenario: Two writers
- **WHEN** two writers move a task to one status at the same time
- **THEN** one of them is refused

### Requirement: Ending reason of a task
A `failed` or `cancelled` task SHALL carry its ending reason.

#### Scenario: A failed task
- **GIVEN** a task that failed
- **THEN** it carries the reason

#### Scenario: A task that has not ended
- **GIVEN** a task that has not ended
- **THEN** it carries no reason

### Requirement: Ending reason in task inspect
`ariadne task inspect` SHALL show the ending reason of a failed or cancelled
task.

#### Scenario: An inspection
- **GIVEN** a `failed` task
- **WHEN** the user runs `ariadne task inspect`
- **THEN** the output shows its reason

### Requirement: Dependencies gate a task
Dependencies SHALL be declared per task and gate `pending → ready`.

#### Scenario: An unfinished dependency
- **GIVEN** a task with an unfinished dependency that does not allow a stacked
  start
- **WHEN** the daemon reconciles it
- **THEN** it stays `pending`

### Requirement: Dependency cycles
Dependency cycles SHALL be refused.

#### Scenario: A cycle
- **WHEN** a dependency that closes a cycle is added
- **THEN** it is refused

### Requirement: Blocking dependency
A dependency that ends unmerged SHALL be reported as blocking, but see
"Dependency that waits for a retry".

#### Scenario: An unmerged dependency
- **GIVEN** a dependency with no automatic retry due
- **WHEN** it ends unmerged
- **THEN** it is reported as blocking

### Requirement: Failure from a failed dependency
A dependency that failed or was cancelled SHALL fail the task that waits on it.
A failed dependency that waits for an automatic retry is the exception (see
"Dependency that waits for a retry").

#### Scenario: A failed dependency
- **GIVEN** a task that waits on a dependency
- **WHEN** the dependency fails with no automatic retry due
- **THEN** the waiting task is `failed`

#### Scenario: A cancelled dependency
- **GIVEN** a task that waits on a dependency
- **WHEN** the dependency is cancelled
- **THEN** the waiting task is `failed`

### Requirement: Dependency that waits for a retry
A failed dependency that waits for an automatic retry
(`scheduler-attention-and-watchdogs`, "Automatic retry") SHALL NOT fail the task
that waits on it: the task waits until the retries are spent.

#### Scenario: A scheduled retry
- **GIVEN** a failed dependency with an automatic retry due
- **WHEN** the daemon reconciles the dependent
- **THEN** the dependent is not blocked and not failed

### Requirement: Start on the upstream branches
Where each dependency's workflow ends in a `request-merged` column
(`workflows`), a task SHALL NOT wait for `finished`. It becomes `ready` when
each unfinished dependency is in that last column, so it passed its review, and
none failed or was cancelled.

#### Scenario: An upstream in review
- **GIVEN** an upstream whose workflow ends in a `request-merged` column, still
  in review
- **WHEN** the daemon reconciles the dependent
- **THEN** the dependent waits

#### Scenario: An upstream that passed review
- **GIVEN** an upstream in the same repository and on the same host, whose
  workflow ends in a `request-merged` column
- **WHEN** the upstream passes its review and is in that last column
- **THEN** the dependent starts

### Requirement: Branch of a stacked task
A task that starts on its upstream branches SHALL have a branch that the daemon
cuts from its base in effect, with each unfinished dependency branch merged into it
(`repositories-branches-and-worktrees`, "Branch of a task on upstream
branches").

#### Scenario: A stacked branch
- **GIVEN** a task that starts on its upstream branches
- **WHEN** the daemon cuts its branch
- **THEN** the branch is the base with each unfinished dependency branch merged

### Requirement: Conflict of the upstream branches
A merge of the upstream branches that conflicts SHALL NOT fail the task. The task
starts on its first column, on a branch that has every upstream branch without a
conflict merged in, and the agent of that column merges the others. This is the
exception to "Branch of a stacked task".

#### Scenario: Conflicting upstreams
- **GIVEN** two upstream branches that conflict with each other
- **WHEN** the dependent starts
- **THEN** it is `in_progress` on its first column
- **AND** its branch has one of the two merged in

#### Scenario: A retried task with work of its own
- **GIVEN** a failed task whose branch holds a commit that conflicts with the
  branch of its unfinished upstream
- **WHEN** the task is retried
- **THEN** it is `in_progress` on its first column
- **AND** its branch still holds that commit

### Requirement: Briefing of an upstream conflict
The agent of the first column SHALL get the name of each upstream branch in
conflict, and of each file in conflict (`workflows`, "Conflict in the briefing of
a column").

#### Scenario: The named files
- **GIVEN** an upstream branch that conflicts with the base on `engine` and
  `pump`, and another one that conflicts with it on `hull`
- **WHEN** the dependent starts
- **THEN** the briefing of its agent names both branches, each with its own files

### Requirement: Dependencies that keep the wait for finished
A dependency on a host, a dependency whose repository is not the one of the task,
or a workflow that ends in another gate, SHALL keep the wait for `finished`: its
branch is not in the task's repository.

#### Scenario: Another repository
- **GIVEN** a task in the repository of its goal, and an upstream from before the
  upgrade in another repository
- **THEN** the dependent waits for it to finish

#### Scenario: Two old tasks in one other repository
- **GIVEN** an upgraded goal in `/src/alpha`, and two tasks of it in `/src/beta`
  on the same host, one of which depends on the other
- **AND** a workflow that ends in a `request-merged` column
- **WHEN** the upstream passes its review and is in that last column
- **THEN** the dependent starts, and its own branch is the base of `/src/beta`
  with the branch of the upstream merged into it (see "Branch of a stacked
  task")

#### Scenario: Another gate
- **GIVEN** an upstream whose workflow ends in another gate
- **THEN** the dependent waits for it to finish

#### Scenario: A merge column
- **GIVEN** an upstream whose workflow ends in a column with the `merged` gate
- **WHEN** the upstream passes its review
- **THEN** the dependent waits for `finished`

### Requirement: Failure of a stacked task
A task that started on its upstream branches SHALL fail as a waiting task does
when a dependency fails or is cancelled.

#### Scenario: A failed upstream
- **GIVEN** a task at work on the branch of its upstream
- **WHEN** the upstream fails with no automatic retry due
- **THEN** the task is `failed`

#### Scenario: A cancelled upstream
- **GIVEN** a task at work on the branch of its upstream
- **WHEN** the upstream is cancelled
- **THEN** the task is `failed`

### Requirement: Request column of a stacked task
The request column of a task that started on its upstream branches SHALL wait
until every dependency finished (`workflows`, "Request column that waits for
dependencies").

#### Scenario: An unfinished upstream
- **GIVEN** a stacked task whose upstream is not `finished`
- **WHEN** the task reaches its request column
- **THEN** the column waits

### Requirement: Reason of a stacked start
The reason of the transition that starts a task on its upstream branches SHALL
name each upstream by title and branch.

#### Scenario: The reason of the start
- **WHEN** a task starts on two upstream branches
- **THEN** the reason names each upstream by title and branch

### Requirement: Stacked upstreams of a task
`TaskDto.stacked_on` (`http-api-event-stream-and-usage`) SHALL list the ids of
the dependencies that the task first started on and that have not finished.

#### Scenario: The unfinished upstreams
- **WHEN** a task starts on its upstream branches
- **THEN** `stacked_on` lists the unfinished upstreams

#### Scenario: A read through the source daemon
- **GIVEN** a stacked task on another host
- **WHEN** it is read through its source daemon
- **THEN** the answer keeps `stacked_on`

### Requirement: Stacked list keeps the first start
A retry that replaces the dependencies, a move of an upstream to another host
and a move of the task away and back SHALL leave `stacked_on` as it was at the
first start.

#### Scenario: A retry with new dependencies
- **GIVEN** a stacked task
- **WHEN** it is retried with new dependencies
- **THEN** `stacked_on` keeps what the task started on

#### Scenario: A moved upstream
- **GIVEN** an upstream that moved to another host
- **THEN** it stays in `stacked_on` until it finishes on its host

#### Scenario: A task that moved away and back
- **GIVEN** a stacked task that moved away and back
- **THEN** `stacked_on` keeps what it first started on

### Requirement: Stacked record at an upgrade
An upgrade SHALL record the start of a started task that never went back to
`pending`, and none for one that did, whose dependencies may have changed.

#### Scenario: An upgrade
- **GIVEN** a database with started tasks
- **WHEN** the daemon upgrades it
- **THEN** a task that never went back to `pending` has its start recorded
- **AND** a task that did has none

### Requirement: Empty stacked list
`stacked_on` SHALL be empty for every other task, and become empty when the last
of its upstreams finishes.

#### Scenario: The last upstream finishes
- **GIVEN** a stacked task with one unfinished upstream
- **WHEN** that upstream finishes
- **THEN** `stacked_on` is empty

### Requirement: Event when an upstream finishes
The daemon SHALL send a `task_updated` event for each started dependent of the
task that finished, when its upstream finishes.

#### Scenario: A finished upstream
- **GIVEN** a started dependent with the upstream in `stacked_on`
- **WHEN** the upstream finishes
- **THEN** a `task_updated` event follows for the dependent

#### Scenario: An upstream on another host
- **GIVEN** an upstream that moved to another host
- **WHEN** it finishes there
- **THEN** the event is sent

### Requirement: Stacked fields of a moved task
A task that moved to this daemon and then starts stacked SHALL have the same
`stacked_on` field and reason.

#### Scenario: A moved task
- **GIVEN** a task that moved to this daemon
- **WHEN** it starts on its upstream branches
- **THEN** it shows `stacked_on` and the reason names its upstreams

### Requirement: No numbers about the plan
A goal SHALL carry no numbers about its plan. The orchestrator and the user
settle how many tasks it takes (`planning-a-goal`); the columns of the goal's
workflow settle how each task is checked (`workflows`). A cap written down
before that could only refuse a plan they had agreed.

#### Scenario: A large plan
- **WHEN** a goal takes as many tasks as its plan calls for
- **THEN** each task is accepted

### Requirement: Retry returns to the first column
A retry SHALL put a failed task back on its first column.

#### Scenario: A retried task
- **GIVEN** a task with every column staffed that failed on its second column
- **WHEN** it is retried
- **THEN** it is on its first column

### Requirement: Retry with an unstaffed column
The daemon SHALL refuse the retry of a task with a column that nobody staffs,
and name the column (`workflows`). The orchestrator staffs it with `update_task`
first.

#### Scenario: An unstaffed column
- **GIVEN** a failed task with a column that nobody staffs
- **WHEN** it is retried
- **THEN** the retry is refused by the column's name

### Requirement: Ready task with an unstaffed column
A task that the scheduler finds `ready` with a column that nobody staffs SHALL
fail before it starts, and name the column the same way.

#### Scenario: A ready task
- **GIVEN** a `ready` task with a column that nobody staffs
- **WHEN** the scheduler finds it
- **THEN** it fails before it starts and names the column

### Requirement: Deletion of a goal
A terminal goal MAY be deleted. The deletion of a goal SHALL take its tasks,
sessions, events and usage rows with it.

#### Scenario: A finished goal
- **WHEN** a terminal goal is deleted
- **THEN** its tasks, sessions, events and usage rows are deleted with it
- **AND** the deletion reaches the event stream

#### Scenario: An unfinished goal
- **WHEN** a deletion of an unfinished goal is asked
- **THEN** it is refused and keeps everything

### Requirement: Linked goal on creation
`POST /v1/goals` SHALL accept an optional `linked` object with a string
`origin_goal_id`. This names the goal on the daemon that supplies the tasks.

#### Scenario: A linked create
- **WHEN** a client sends `POST /v1/goals` with `linked`
- **THEN** the goal is created as a linked goal of that origin goal

### Requirement: Linked object of a goal
`GoalDto.linked` SHALL carry the same object as the create request, or null for
other goals.

#### Scenario: A linked goal
- **WHEN** a client reads a linked goal
- **THEN** `linked` keeps its origin ID

#### Scenario: An ordinary goal
- **WHEN** a client reads an ordinary goal
- **THEN** `linked` is null

### Requirement: OpenAPI description of the link
OpenAPI SHALL describe the `linked` object on the request and the response.

#### Scenario: The schema
- **WHEN** a client reads the OpenAPI document
- **THEN** it describes the link on creation and inspection

### Requirement: No planning for a linked goal
A linked goal SHALL skip planning (`planning-a-goal`, "Start of a linked goal").

#### Scenario: A new linked goal
- **WHEN** a linked goal is created
- **THEN** it does not go through planning

### Requirement: Repeated create of a linked goal
A create whose origin goal has an `active` linked goal SHALL answer `200` with
the oldest such goal.

#### Scenario: A lost answer
- **GIVEN** the answer of a linked goal create was lost, and that goal is still
  `active`
- **WHEN** the create is repeated
- **THEN** it answers `200` and makes no second goal

#### Scenario: Two active linked goals
- **GIVEN** two `active` linked goals of one origin goal
- **WHEN** a create for that origin goal arrives
- **THEN** it answers with the oldest

#### Scenario: Another repository in the repeated create
- **GIVEN** an `active` linked goal in the repository `widgets`
- **WHEN** a repeated create names the repository `gadgets`
- **THEN** it answers `200` with that goal, whose repository is still `widgets`

### Requirement: Create after an ended linked goal
A create whose origin goal has only linked goals that ended SHALL answer `409`,
name the last one, and make no goal: an ended linked goal is not replaced.

#### Scenario: An ended linked goal
- **GIVEN** an origin goal whose linked goals ended
- **WHEN** a create for it arrives
- **THEN** it answers `409` with the last linked goal
- **AND** no goal is made

### Requirement: One linked goal for overlapping creates
The lookup and the insert of a linked goal SHALL be one write transaction, so
creates that overlap make one goal.

#### Scenario: Creates at once
- **GIVEN** an origin goal with no linked goal yet
- **WHEN** several creates for it arrive at once
- **THEN** one linked goal is made

### Requirement: Linked goals at an upgrade
An upgrade SHALL keep every linked goal that an older daemon made, two active
ones of one origin goal too.

#### Scenario: Two active linked goals
- **GIVEN** a database with two active linked goals of one origin goal
- **WHEN** the daemon upgrades it
- **THEN** both stay

### Requirement: Origin daemon holds dependencies
The origin daemon SHALL hold each task until its dependencies merge.

#### Scenario: A task with a dependency
- **GIVEN** a task whose dependency has not merged
- **THEN** the origin daemon holds it

### Requirement: Dependencies in a linked goal
A linked goal SHALL refuse a nonempty `depends_on` list on task creation or
edit.

#### Scenario: A create
- **WHEN** a task with dependencies is created in a linked goal
- **THEN** it is refused

#### Scenario: An edit
- **WHEN** dependencies are added to a linked task
- **THEN** it is refused

### Requirement: Origin task of a task
`CreateTaskRequest.origin_task_id` SHALL name the far task on the origin daemon
that the task runs.

#### Scenario: A linked task
- **WHEN** a create names an `origin_task_id`
- **THEN** the task runs that far task

### Requirement: Origin task only in a linked goal
Only a linked goal SHALL take `CreateTaskRequest.origin_task_id`.

#### Scenario: An ordinary goal
- **WHEN** a create in an ordinary goal names an `origin_task_id`
- **THEN** it is refused

### Requirement: One task for each origin task
A daemon SHALL hold one task for each origin task, in whatever goal and status.
A repeated create answers `200` with the task that it holds, and starts nothing.

#### Scenario: A lost answer
- **GIVEN** the answer of a task create was lost
- **WHEN** the create is repeated
- **THEN** it answers `200` with the held task and starts nothing

#### Scenario: An ended linked goal
- **GIVEN** a task whose linked goal ended
- **WHEN** the create is repeated
- **THEN** the same task is found

### Requirement: New task in an ended linked goal
A linked goal that is not `active` SHALL take no new task: the create answers
`409`. The check is in the write transaction of the insert.

#### Scenario: An ended goal
- **GIVEN** a linked goal that ended
- **WHEN** a create of a new task arrives
- **THEN** it answers `409`
- **AND** the goal keeps its own task

### Requirement: Task list by origin task
`GET /v1/tasks?origin_task_id=<id>` SHALL list that task alone.

#### Scenario: A query by origin task
- **WHEN** a client lists tasks with `origin_task_id`
- **THEN** the answer holds only the task of that origin task

### Requirement: Origin task on another host
A create with `origin_task_id` and a `host` other than `local` SHALL answer
`400`.

#### Scenario: A host beside an origin task
- **WHEN** a linked create names a host other than `local` beside
  `origin_task_id`
- **THEN** it answers `400`

### Requirement: Base of a linked task branch
A new task branch for a linked goal or for a remote task SHALL start at the base
in effect of the task, as it is fetched from the remote.

#### Scenario: An advanced base
- **GIVEN** another host advanced the base
- **WHEN** a linked task starts
- **THEN** its branch starts at the fetched remote base

#### Scenario: A named base
- **GIVEN** a linked goal with the named base `feature/search`
- **WHEN** a task of it starts
- **THEN** its branch starts at the fetched `feature/search` of the remote

### Requirement: Remote of the base fetch
The daemon SHALL fetch the base of a linked task branch from the repository's
forge remote, with `origin` as the default.

#### Scenario: No forge remote
- **GIVEN** a repository with no forge remote set
- **WHEN** the daemon fetches the base
- **THEN** it fetches from `origin`

### Requirement: Gate and diff of a linked task
The commit gate and the task diff of a task of a linked goal or of a remote task,
with a goal or with none, SHALL compare against its fetched base in effect, not
the local base branch.

#### Scenario: A linked diff
- **GIVEN** another host advanced the base
- **WHEN** the diff of a linked task is read
- **THEN** it holds only the task's own commits

#### Scenario: A remote task without a goal
- **GIVEN** a remote task without a goal, with the named base `release/2.1`, on a
  worker whose checkout has no local `release/2.1`
- **WHEN** its commit gate runs or its diff is read
- **THEN** each compares against the fetched `release/2.1` of the remote

### Requirement: Base of the comparison of other tasks
Any other task SHALL compare against its base in effect: the tracking ref of the
remote base only where that ref holds the local base branch. So a merged remote
base is not part of the task's change. A local base branch with a commit that
the tracking ref lacks stands, and so does one with no tracking ref.

#### Scenario: A merged remote base
- **GIVEN** a task of an unlinked goal whose agent merged the remote base into
  its branch
- **WHEN** its diff is read while the tracking ref holds the local base branch
- **THEN** the diff leaves out the merged remote base

#### Scenario: A named base
- **GIVEN** a goal with the named base `feature/search`, which has commits that
  `main` lacks
- **WHEN** the diff of a task of the goal is read
- **THEN** it holds only the commits of the task, and none of `feature/search`

#### Scenario: A local base ahead of the remote
- **GIVEN** a local base branch ahead of the remote
- **WHEN** the diff is read
- **THEN** it compares against the local base branch

### Requirement: Task on the goal's own daemon
`CreateTaskRequest` SHALL take an optional string `host`. `local` creates a task
on the goal's own daemon.

#### Scenario: A local task
- **GIVEN** `host` is `local`, or it is omitted and no other host is configured
- **WHEN** a task is created
- **THEN** it runs on the goal's own daemon

### Requirement: Far task on a named host
A `host` name other than `local` on `CreateTaskRequest` SHALL create a far task
on that host (`hosts`, "Host check before a far task", "Records of legacy
mirrors", "Free legacy far task", "Event stream of a ready host", "Last known
state", "Stream on the next ready").

#### Scenario: A named host
- **WHEN** a create names a host
- **THEN** the task is pinned to that host

### Requirement: Task with no host
An omitted `host` SHALL leave the choice to the daemon: it places the task when
the task can start (`hosts`, "Placement of a task with no host", "Eligible
host", "Ranking of eligible hosts", "Active tasks of a host", "Create that no
host can run", "Host pending flag", "Inputs of a placement").

#### Scenario: A placed task
- **WHEN** a task with no host can start
- **THEN** it goes to the eligible host with the fewest active tasks per core

### Requirement: Origin task with no host
A task with an `origin_task_id` and no host SHALL stay on its daemon.

#### Scenario: A linked task
- **GIVEN** a linked goal that places its other tasks
- **WHEN** a task with an `origin_task_id` is created
- **THEN** it stays on its daemon

### Requirement: Move of a task
A move SHALL change the host of a task later (`hosts`, "Move route", "Movable
tasks", "Checks of the new host", "Worker draft of a move", "Mark of a move off
a worker", "Swap of the owner", "Move back to an earlier worker", "move_task
tool").

#### Scenario: A move to a far host
- **GIVEN** a local task
- **WHEN** it moves to a far host
- **THEN** it keeps its id, ticket, agents, dependencies and goal

### Requirement: Host of a task
`TaskDto.host` SHALL be `local` for a task on the goal's own daemon, else the
name of its host.

#### Scenario: A far task
- **WHEN** a client reads a far task
- **THEN** `host` names its host

### Requirement: Unreachable host of a far task
`TaskDto.host_unreachable` SHALL be true while the host of a far task is not
`ready` (`hosts`, "Unreachable flag"). It is always false for a `local` task.

#### Scenario: A ready host
- **GIVEN** a far task whose host is `ready`
- **THEN** `host_unreachable` is false

### Requirement: Pending host of a task
`TaskDto.host_pending` SHALL be true, and `host` `local`, while the daemon has
still to choose the host (`hosts`, "Host pending flag").

#### Scenario: A task not yet placed
- **GIVEN** a task that the daemon has not placed
- **WHEN** a client reads it
- **THEN** `host_pending` is true and `host` is `local`

### Requirement: OpenAPI description of the task host
OpenAPI SHALL carry `TaskDto.host`, `TaskDto.host_unreachable`,
`TaskDto.host_pending` and `CreateTaskRequest.host`.

#### Scenario: The schema
- **WHEN** a client reads the OpenAPI document
- **THEN** it carries the fields and the request's `host`

### Requirement: Dependencies of a legacy far task
A legacy far task SHALL stay `pending` until every task in its `depends_on` has
merged, on any host.

#### Scenario: A far and a local dependency
- **GIVEN** a far task with a far dependency and a local one
- **WHEN** both have merged
- **THEN** it goes to its host

### Requirement: Merge of a far task
A far task SHALL count as merged when its host reports it `finished` (`hosts`,
"Finished far task").

#### Scenario: A finished report
- **WHEN** the host of a far task reports it `finished`
- **THEN** the far task is merged

### Requirement: Start after a far dependency
A task that depends on a far task SHALL, after that far task merged, start as
for any other dependency.

#### Scenario: A far dependency
- **GIVEN** a task that depends on a far task
- **WHEN** the far task has merged
- **THEN** the task starts

### Requirement: Failed dependency of a far task
A dependency that failed or was cancelled SHALL fail a `pending` far task before
it goes to its host, as any waiting task fails (see "Failure from a failed
dependency").

#### Scenario: A failed dependency
- **GIVEN** a `pending` far task
- **WHEN** its dependency fails with no automatic retry due
- **THEN** it is `failed` and never goes to its host

### Requirement: Cancelled far task
A far task cancelled here, or in a goal that ended (see "Completion of a goal",
"Task statuses"), SHALL keep that state whatever its host reports (`hosts`,
"Final far task").

#### Scenario: A late report
- **GIVEN** a far task cancelled here
- **WHEN** its host sends updates, also on its return
- **THEN** the task stays `cancelled`

### Requirement: Write to a sent far task
A write to a sent legacy far task SHALL go to its host.

#### Scenario: An edit
- **GIVEN** a sent far task whose host is `ready`
- **WHEN** the user edits it
- **THEN** it is edited on its host

#### Scenario: A retry
- **GIVEN** a sent far task whose host is `ready`
- **WHEN** the user retries it
- **THEN** it is retried on its host

#### Scenario: A cancellation
- **GIVEN** a sent far task whose host is `ready`
- **WHEN** the user cancels it
- **THEN** it is cancelled on its host

### Requirement: Mirror of a far write
The goal's daemon SHALL mirror the result of a write to a sent legacy far task.

#### Scenario: A written task
- **WHEN** a write to a sent far task returns
- **THEN** the goal's daemon shows the result

### Requirement: Host of a far write
The host of an unheld far task MUST be `ready` for a write, even before
dispatch. A refusal names the host and its status.

#### Scenario: A down host and a sent task
- **GIVEN** a sent far task whose host is down
- **WHEN** a write arrives
- **THEN** it is refused and names the host

#### Scenario: A down host before dispatch
- **GIVEN** an unsent unheld far task whose host is down
- **WHEN** a write arrives
- **THEN** it is refused

### Requirement: Write to a held far task
A task that dependencies still hold SHALL be changed only on the goal's daemon.

#### Scenario: A cancellation while the host is down
- **GIVEN** a far task that dependencies hold
- **WHEN** the user cancels it while its host is down
- **THEN** it is cancelled on the goal's daemon

### Requirement: Switch of a far session
A client MAY switch a far agent's session on its host, and SHALL NOT be required
to switch it.

#### Scenario: A switch
- **WHEN** a client switches the session of a far agent on a `ready` host
- **THEN** the host switches it and that is no error

### Requirement: Ending of the linked goals
When a goal completes or is cancelled, its daemon SHALL send the same ending to
its linked goals.

#### Scenario: A completion
- **WHEN** a goal completes
- **THEN** its linked goal completes

#### Scenario: A cancellation
- **WHEN** a goal is cancelled
- **THEN** its linked goal is cancelled

### Requirement: Ending for a down host
If a host is down when a goal ends, its worker SHALL close the linked goals when
that host next becomes `ready`.

#### Scenario: A host that returns
- **GIVEN** a cancelled goal whose host is down
- **WHEN** the host returns
- **THEN** the linked goal is closed

### Requirement: Remote worker draft
A remote worker draft SHALL store its source reference and execution context
without a worker goal.

#### Scenario: A new draft
- **WHEN** a remote draft is created on a worker
- **THEN** it has context and no worker goal

### Requirement: Stable task ID of a draft
The task ID of a remote worker draft SHALL remain stable.

#### Scenario: A draft over time
- **WHEN** a draft is edited and authorized
- **THEN** its task ID is the same

### Requirement: Goal ID of a draft
The `goal_id` of a remote worker draft SHALL name the source goal.

#### Scenario: A read
- **WHEN** a client reads a draft
- **THEN** `goal_id` names the source goal

### Requirement: Source goal on the worker
The worker SHALL return `404` for the source goal unless it independently has
that local goal.

#### Scenario: A goal read on the worker
- **GIVEN** a worker without the source goal
- **WHEN** a client reads that goal
- **THEN** it answers `404`

### Requirement: Draft waits for authorization
A draft SHALL remain `pending` across restarts until explicit source
authorization.

#### Scenario: A restart
- **GIVEN** an incomplete draft
- **WHEN** the worker restarts, and the draft is staffed and authorized
- **THEN** it is authorized after the restart

### Requirement: Revision of a draft
Draft edits SHALL advance the draft's revision.

#### Scenario: An edit
- **WHEN** a draft is edited
- **THEN** its revision advances

### Requirement: Revision of an authorization
An authorization MUST match the current draft revision.

#### Scenario: An old authorization
- **GIVEN** a draft edited after an authorization was made
- **WHEN** that authorization arrives
- **THEN** it is rejected

### Requirement: Repeated creation of a draft
A repeated creation of a draft SHALL preserve its edits.

#### Scenario: A repeated create
- **GIVEN** an edited draft
- **WHEN** its creation is repeated
- **THEN** the edits stay

### Requirement: Repeated authorization
A repeated authorization SHALL never start another execution.

#### Scenario: Simultaneous calls
- **WHEN** creation and authorization arrive more than once at the same time
- **THEN** one task and one start result

### Requirement: Authorization after a cancellation
Cancellation SHALL permanently reject authorization of a draft.

#### Scenario: A cancelled draft
- **GIVEN** a cancelled draft
- **WHEN** an authorization arrives
- **THEN** it is rejected

### Requirement: Retry of an authorized task
Authorized failed tasks SHALL retain the normal retry path.

#### Scenario: A retry with columns
- **GIVEN** an authorized task with saved columns that failed
- **WHEN** it is retried
- **THEN** it runs again and its columns keep their gates

### Requirement: Dependencies of remote execution
Dependencies SHALL belong to source coordination. Workers accept no task
dependencies for remote execution.

#### Scenario: A dependency on a worker
- **WHEN** a worker is asked to take task dependencies for remote execution
- **THEN** it refuses them

### Requirement: Recovery of a fenced dependency
Fenced dependency recovery SHALL use a source-only `failed -> pending` exception
(`http-api-event-stream-and-usage`).

#### Scenario: A recovery
- **WHEN** the source recovers a fenced dependency failure
- **THEN** the task goes `failed -> pending`

### Requirement: Transaction of the recovery
The fenced dependency recovery SHALL validate the worker draft revision and
write its audit in one transaction.

#### Scenario: An old revision
- **WHEN** the recovery names an old draft revision
- **THEN** nothing changes and no audit row is written

### Requirement: User transitions unchanged
Generic `user` transitions SHALL retain their existing permissions.

#### Scenario: A user move
- **WHEN** the user asks for `failed -> pending`
- **THEN** it is refused as before

### Requirement: Existing tasks and linked goals
Existing local tasks and linked goals SHALL retain their records and behavior.

#### Scenario: An upgrade
- **GIVEN** a database with local tasks and linked goals
- **WHEN** the daemon upgrades it
- **THEN** their records are kept
- **AND** legacy deletion works

### Requirement: Source references for remote tasks
New remote tasks SHALL use source references (`hosts`, "Protocol of new remote
tasks", "Conditions of an authorization", "Failure request for a failed
dependency", "Referenced tasks in source views", "Worker resolution by daemon
ID", "Freshness of references", "No stored agent messages", "Cancel intent",
"Usage of referenced tasks").

#### Scenario: A new remote task
- **WHEN** a remote task is created
- **THEN** the worker holds a source reference for it

### Requirement: Dependency failure on a worker
Workers SHALL record dependency failure and recovery through the
source-controlled protocol (`http-api-event-stream-and-usage`).

#### Scenario: A failure and a retry
- **WHEN** a dependency fails and the task is retried
- **THEN** one authoritative worker draft is kept

#### Scenario: A cancellation after a reconnection
- **WHEN** the source cancels while the worker was away
- **THEN** the source waits for the worker's acknowledgment

### Requirement: Existing mirrors
Existing mirrors SHALL keep the rules of the legacy far tasks (see "Dependencies
of a legacy far task", "Write to a sent far task", "Ending of the linked
goals").

#### Scenario: A mirror from before
- **GIVEN** an existing mirrored far task
- **WHEN** it is written or its goal ends
- **THEN** it behaves as a legacy far task

### Requirement: Upgrade that drops the messages
A database of the release before the removal of the stored messages SHALL
upgrade in place. It loses its table of messages (`posts-to-a-session`) and no
other row.

#### Scenario: A populated database
- **GIVEN** a database of that release
- **WHEN** the daemon upgrades it
- **THEN** the messages are gone and every other row is kept

### Requirement: Deletion after the upgrade
After that upgrade, the deletion of a goal, of a local task and of a source task
SHALL work as before.

#### Scenario: Deletion after an upgrade
- **GIVEN** an upgraded database
- **WHEN** a goal and a task are deleted
- **THEN** each deletion succeeds

### Requirement: Task without a goal
The user MAY create work with `POST /v1/tasks` without a goal, and SHALL NOT be
required to make a goal for it.

#### Scenario: A task without a goal
- **WHEN** the user sends `POST /v1/tasks`
- **THEN** a task without a goal is created

### Requirement: Required fields of a task without a goal
The request of `POST /v1/tasks` MUST have a registered `repo_id`, a known
workflow or none (see "Optional workflow"), and complete staffing.

#### Scenario: Missing context
- **WHEN** a create lacks a registered `repo_id`, a known workflow or staffing
- **THEN** it is refused

#### Scenario: A reserved workflow
- **WHEN** a create names `pr-review` or `pr-babysit`
- **THEN** it is refused as a pull request operation

### Requirement: Title of a task without a goal
The title of a task without a goal SHALL follow the title rules (see "Optional
title").

#### Scenario: No title
- **WHEN** a task without a goal is created without a title
- **THEN** it gets the default title

### Requirement: No dependencies without a goal
`POST /v1/tasks` SHALL accept no `depends_on` field.

#### Scenario: Dependencies in the request
- **WHEN** a create sends `depends_on`
- **THEN** it is refused

### Requirement: Local task without a goal
A task without a goal whose `host` is `local` SHALL run on this daemon.

#### Scenario: A local create
- **WHEN** a create names `local`
- **THEN** the task runs here

### Requirement: Far task without a goal
A task without a goal on a ready far host SHALL follow "Goal-less create on a
host" in `hosts`.

#### Scenario: A ready far host
- **WHEN** a create names a ready far host
- **THEN** the task goes to that host

#### Scenario: A goal-less far task
- **WHEN** a task without a goal is created on a ready far host
- **THEN** it has no source goal
- **AND** it accepts cancel and retry

### Requirement: Placement of a task without a goal
A task without a goal and with no `host` SHALL be placed by the daemon (`hosts`,
"Placement of a task with no host", "Eligible host", "Ranking of eligible
hosts", "Active tasks of a host", "Create that no host can run", "Host pending
flag", "Inputs of a placement").

#### Scenario: No host
- **WHEN** a create names no host
- **THEN** the daemon places the task

### Requirement: Start of a local task without a goal
Local work without a goal SHALL start `ready`, without planning or an
orchestrator.

#### Scenario: A new local task
- **WHEN** a local task without a goal is created
- **THEN** it is `ready` and no orchestrator runs

### Requirement: Null goal ID
The nullable `goal_id` of a task without a goal SHALL stay null in storage,
sessions, task responses, and events.

#### Scenario: Every place
- **WHEN** a task without a goal runs
- **THEN** its `goal_id` is null in storage, sessions, responses and events

### Requirement: List of tasks without a goal
`GET /v1/tasks?no_goal=true` SHALL list only the tasks without a goal.

#### Scenario: The filter
- **WHEN** a client lists tasks with `no_goal=true`
- **THEN** only tasks without a goal are listed

### Requirement: Task rules without a goal
Cancel, retry, and completion cleanup of a task without a goal SHALL use the
existing task rules.

#### Scenario: Retry, cancel and cleanup
- **GIVEN** a task without a goal with saved columns
- **WHEN** it runs across a restart and finishes, after a retry too
- **THEN** the columns run and the cleanup follows

#### Scenario: A cancel
- **GIVEN** a running task without a goal
- **WHEN** it is cancelled
- **THEN** it is `cancelled` as a goal task is

#### Scenario: Saved columns on a far daemon
- **GIVEN** a remote task without a goal with saved columns and gates
- **WHEN** it runs
- **THEN** the gates of the columns hold
- **AND** a failed task can be retried

### Requirement: Upgrade that accepts a null goal
The upgrade that admits tasks without a goal SHALL preserve the existing task
records and accept null goal references.

#### Scenario: Goal tasks
- **GIVEN** a database with goal tasks
- **WHEN** the daemon upgrades it
- **THEN** the goal tasks are kept and a null goal is accepted

### Requirement: Optional workflow
The `workflow` of `POST /v1/tasks` SHALL be optional, and a null one counts as
absent.

#### Scenario: A null workflow
- **WHEN** a create sends a null `workflow`
- **THEN** it is handled as a create with no workflow

### Requirement: Staffing with no workflow
With no workflow, `agents` SHALL hold exactly one agent with no `step`, and any
other staffing is refused with a reason.

#### Scenario: Two agents
- **WHEN** a create with no workflow staffs two agents or an agent with a `step`
- **THEN** it is refused with a reason

### Requirement: Fields of a task with no workflow
A task with no workflow SHALL have no column: `TaskDto.workflow` is null,
`TaskDto.steps` is empty and `TaskDto.step` stays null.

#### Scenario: A read
- **WHEN** a client reads a task with no workflow
- **THEN** `workflow` and `step` are null and `steps` is empty

#### Scenario: The schema
- **WHEN** a client reads the OpenAPI document
- **THEN** it describes goal-less creation and the task columns

### Requirement: Launch with no workflow
When a task with no workflow starts, the scheduler SHALL launch its one agent.

#### Scenario: A start
- **WHEN** a task with no workflow starts
- **THEN** its one agent is launched

### Requirement: No gate with no workflow
No gate SHALL apply to a task with no workflow.

#### Scenario: A completion
- **WHEN** the agent completes its work
- **THEN** no gate is checked

### Requirement: Complete step with no workflow
The agent's `complete_step` on a task with no workflow SHALL end the task
`finished`.

#### Scenario: A complete step
- **WHEN** the agent calls `complete_step`
- **THEN** the task is `finished`

#### Scenario: A remote task that completes
- **GIVEN** a remote task with no goal and no workflow
- **WHEN** its agent calls `complete_step`
- **THEN** the task ends `finished`

### Requirement: Fail step with no workflow
The agent's `fail_step` on a task with no workflow SHALL end the task `failed`.

#### Scenario: A fail step
- **WHEN** the agent calls `fail_step`
- **THEN** the task is `failed`

#### Scenario: A remote task that fails
- **GIVEN** a remote task with no goal and no workflow
- **WHEN** its agent calls `fail_step`
- **THEN** the task ends `failed`

### Requirement: Cleanup of a finished task with no workflow
A finished task with no workflow SHALL get the cleanup of a goal task.

#### Scenario: A finished task
- **WHEN** a task with no workflow finishes
- **THEN** it is cleaned up as a goal task is

### Requirement: Failed task with no workflow
A failed task with no workflow SHALL keep its worktree and branch.

#### Scenario: A failed task
- **WHEN** a task with no workflow fails
- **THEN** its worktree and branch stay

### Requirement: Retry and cancel with no workflow
Retry and cancel SHALL work on a task with no workflow.

#### Scenario: A retry
- **GIVEN** a failed task with no workflow
- **WHEN** it is retried
- **THEN** it runs again

#### Scenario: A cancel
- **GIVEN** a running task with no workflow
- **WHEN** it is cancelled
- **THEN** it is `cancelled`

### Requirement: Instructions of an agent with no workflow
What the agent of a task with no workflow loads and is told SHALL follow
"Briefing of a task with no workflow" and "Skills of a task with no workflow" in
`prompts-and-simplified-technical-english`.

#### Scenario: A launch
- **WHEN** the agent of a task with no workflow starts
- **THEN** it loads and is told what that rule states

### Requirement: Workflow of a goal task
A task of a goal SHALL still require a workflow (`workflows`, "Rules of a goal
task").

#### Scenario: A goal task
- **WHEN** a task of a goal is created
- **THEN** it runs on a workflow

### Requirement: Optional title
A goal or a task with no goal SHALL be accepted without a title, and an empty or
whitespace-only title counts as absent.

#### Scenario: A blank title
- **WHEN** a create sends a blank title
- **THEN** it is handled as a create with no title

### Requirement: Default title
For a create with no title, the daemon SHALL use the first line with text of the
description as the title, strip leading Markdown marks, and limit it to 120
characters at a word boundary. If the first word alone exceeds the limit, the
title is cut at 120 characters.

#### Scenario: An omitted title
- **WHEN** a create omits the title
- **THEN** the title comes from the description

#### Scenario: A long first word
- **GIVEN** a description whose first word is longer than 120 characters
- **WHEN** a create omits the title
- **THEN** the title is cut at 120 characters

### Requirement: Title from an empty description
A create without a title whose description has no text SHALL be refused with a
reason that names the description.

#### Scenario: An empty description
- **WHEN** a create has no title and no text in the description
- **THEN** it is refused and the reason names the description

### Requirement: Provenance of a title
A title SHALL have stored provenance.

#### Scenario: A title
- **WHEN** a goal or a task is created
- **THEN** the store keeps where the title came from

### Requirement: Replacement of a supplied title
When the daemon supplied the title, its owning agent MAY replace it once
(`http-api-event-stream-and-usage`), and SHALL NOT be required to do it.

#### Scenario: A provisional goal title
- **GIVEN** a goal with a title from the daemon
- **WHEN** the owning orchestrator calls the title change
- **THEN** it replaces the title once
- **AND** a second call is refused

#### Scenario: A worker agent title
- **GIVEN** a task without a goal on a far host with a title from the daemon
- **WHEN** its worker agent sets the title
- **THEN** the title reaches both daemons and the branch is unchanged

### Requirement: Title of a goal task
A task in a goal SHALL keep its required title.

#### Scenario: A goal task
- **WHEN** an agent tries to replace the title of a task in a goal
- **THEN** it is refused

### Requirement: Protected titles
Titles that a user or an issue supplied SHALL be protected from the agent's
title call, also in records from before titles had provenance.

#### Scenario: An upgraded record
- **GIVEN** a record from before titles had provenance
- **WHEN** the daemon upgrades the database
- **THEN** the task and its children are kept
- **AND** its title is protected from the agent's title call

### Requirement: Branch name after a new title
The branch SHALL keep the name that was chosen at creation.

#### Scenario: A replaced title
- **WHEN** an agent replaces the title
- **THEN** the branch name is the same

### Requirement: Deletion of a task
The user MAY delete a `failed`, `finished` or `cancelled` task, with a goal or
with none. The deletion SHALL take its sessions, events and usage rows with it,
and leave its goal and the other tasks.

#### Scenario: A failed task of an active goal
- **GIVEN** an `active` goal with a `failed` task and another task
- **WHEN** the user deletes the failed task
- **THEN** the task and its sessions are gone
- **AND** the goal and the other task stay

#### Scenario: An agent that outlived its task
- **GIVEN** a `failed` task with an agent that still runs
- **WHEN** the user deletes the task
- **THEN** the agent is stopped before the task goes

### Requirement: Deletion of a task that has not ended
The deletion of a `pending`, `ready` or `in_progress` task SHALL be refused, and
the refusal says to cancel it first.

#### Scenario: A pending task
- **WHEN** the user deletes a `pending` task
- **THEN** the deletion is refused and the task stays
- **AND** the deletion succeeds after the user cancels the task

### Requirement: Deletion of a task that another one waits for
The deletion of a task SHALL be refused while a task that is neither `finished`
nor `cancelled` depends on it, and the refusal names each such task.

#### Scenario: A pending dependent
- **GIVEN** a `failed` task, and a `pending` task that depends on it
- **WHEN** the user deletes the failed task
- **THEN** the deletion is refused and names the pending task

#### Scenario: A cancelled dependent
- **GIVEN** a `failed` task, and a `cancelled` task that depends on it
- **WHEN** the user deletes the failed task
- **THEN** the task is deleted, and the cancelled task has no dependency

### Requirement: Who deletes a task
Only the user SHALL delete a task.

#### Scenario: An agent
- **WHEN** an agent session asks for the deletion of a task
- **THEN** it is refused and the task stays

### Requirement: Branch and worktree of a deleted task
The deletion of a task SHALL leave its branch, and a worktree that is still on
disk: they can hold work that nothing else has.

#### Scenario: A failed task with a worktree
- **GIVEN** a `failed` task with a worktree
- **WHEN** the user deletes the task
- **THEN** the worktree and the branch are still there

### Requirement: Repository of a goal
A goal SHALL have exactly one repository.

#### Scenario: A new goal
- **WHEN** a goal is created in a repository
- **THEN** the goal has that repository and no other

#### Scenario: A create with no repository
- **WHEN** a goal create names no repository
- **THEN** it is refused and no goal is made

### Requirement: Repository of a goal at an upgrade
The upgrade to one repository for each goal SHALL keep, for each goal, the first
of its repositories in the order of path and then base branch.

#### Scenario: A goal with two repositories
- **GIVEN** a database with a goal in `/src/alpha` and `/src/beta`
- **WHEN** the daemon upgrades it
- **THEN** the repository of the goal is `/src/alpha`
- **AND** the repository `/src/beta` stays registered

#### Scenario: One path with two base branches
- **GIVEN** a database with a goal in `/src/alpha` on `main` and in `/src/alpha`
  on `dev`
- **WHEN** the daemon upgrades it
- **THEN** the repository of the goal is `/src/alpha` on `dev`

#### Scenario: A goal with one repository
- **GIVEN** a database with a goal in one repository
- **WHEN** the daemon upgrades it
- **THEN** the goal keeps that repository

### Requirement: Repository of a new goal task
A new task of a goal SHALL work in the repository of the goal, but see
"Repository of a linked task".

#### Scenario: No repository in the create
- **WHEN** a task of a goal is created with no `repo_id`
- **THEN** it works in the repository of the goal

#### Scenario: A different repository
- **GIVEN** a goal that is not linked
- **WHEN** a task create in it names a `repo_id` that is not the repository of
  the goal
- **THEN** it is refused and no task is made

### Requirement: Repository of a linked task
The create of a task with an `origin_task_id` SHALL NOT be refused because its
registered repository is not the one of the linked goal. Each other check of the
create stays (see "New task in an ended linked goal", "One task for each origin
task"). The origin daemon can hold a task from before the upgrade in a repository
that is not the one of its goal.

#### Scenario: A task in a different repository
- **GIVEN** an `active` linked goal in the repository `widgets`
- **WHEN** a create with a new `origin_task_id` names the registered repository
  `gadgets`
- **THEN** the task is created in `gadgets`
- **AND** the repository of the linked goal is still `widgets`

#### Scenario: A different repository in an ended linked goal
- **GIVEN** a linked goal in the repository `widgets` that ended
- **WHEN** a create with a new `origin_task_id` names the registered repository
  `gadgets`
- **THEN** it answers `409` and no task is made

#### Scenario: A repeated create in an ended linked goal
- **GIVEN** a linked goal in the repository `widgets` that ended, with a task in
  `gadgets`
- **WHEN** the create of that task is repeated
- **THEN** it answers `200` with that task and starts nothing

### Requirement: Goal task in another repository at an upgrade
A task from before the upgrade to one repository for each goal SHALL keep its
own repository until it ends, also where that is not the repository that its
goal keeps.

#### Scenario: A pending task
- **GIVEN** an upgraded goal in `/src/alpha` with a `pending` task in
  `/src/beta`
- **WHEN** the task starts
- **THEN** its worktree is cut from `/src/beta`

#### Scenario: A running task whose last column has the merged gate
- **GIVEN** an upgraded goal in `/src/alpha` with an `in_progress` task in
  `/src/beta`, on a last column with the `merged` gate
- **WHEN** its agent lands the branch on the base of `/src/beta` and calls
  `complete_step` with the merge commit
- **THEN** the gate passes on the base of `/src/beta` and the task is `finished`

#### Scenario: A running task whose last column has no gate
- **GIVEN** an upgraded goal in `/src/alpha` with an `in_progress` task in
  `/src/beta`, on a last column with no gate
- **WHEN** its agent calls `complete_step`
- **THEN** no gate is checked and the task is `finished`

#### Scenario: A retry
- **GIVEN** an upgraded goal in `/src/alpha` with a `failed` task in `/src/beta`
- **WHEN** the task is retried
- **THEN** it keeps the repository `/src/beta`

#### Scenario: A move to another host
- **GIVEN** an upgraded goal in `/src/alpha` with a `pending` task in
  `/src/beta`
- **WHEN** the task moves to a host that has a checkout of `/src/beta`
- **THEN** its repository on that host is that checkout

### Requirement: Named base of a goal
A create of a goal MAY name a base branch, the named base of the goal. A create
that names none SHALL be accepted as before.

#### Scenario: A goal with a named base
- **GIVEN** a repository with the base branch `main` and a branch `feature/search`
- **WHEN** the user creates a goal with the base `feature/search`
- **THEN** the named base of the goal is `feature/search`

#### Scenario: A goal with no named base
- **WHEN** the user creates a goal and names no base
- **THEN** the goal is made and has no named base

### Requirement: Named base of a task without a goal
A create of a task without a goal MAY name a base branch, the named base of the
task. A create that names none SHALL be accepted as before.

#### Scenario: A task with a named base
- **GIVEN** a repository with the base branch `main` and a branch `release/2.1`
- **WHEN** the user creates a task without a goal, with the base `release/2.1`
- **THEN** the named base of the task is `release/2.1`

#### Scenario: A task with no workflow
- **WHEN** the create names a base and no workflow
- **THEN** the task has that named base

### Requirement: No base of its own for a goal task
A create of a task in a goal SHALL NOT take a base branch.

#### Scenario: A base on a goal task
- **WHEN** a create of a task in a goal names a base branch
- **THEN** it is refused and no task is made

### Requirement: Base in effect of a goal
The base in effect of a goal SHALL be its named base. Where it has none, it is
the base branch of its repository as it is at each use.

#### Scenario: A named base
- **GIVEN** a goal with the named base `feature/search` in a repository on `main`
- **THEN** its base in effect is `feature/search`

#### Scenario: No named base
- **GIVEN** a goal with no named base in a repository on `main`
- **THEN** its base in effect is `main`

### Requirement: Base in effect of a goal task
The base in effect of a task of a goal SHALL be the named base of its goal.
Where the goal has none, it is the base branch of the repository of the task, as
it is at each use.

#### Scenario: Two tasks of one goal
- **GIVEN** a goal with the named base `feature/search` and two tasks
- **THEN** the base in effect of both tasks is `feature/search`

#### Scenario: No named base
- **GIVEN** a goal with no named base in a repository on `main`
- **THEN** the base in effect of each of its tasks is `main`

#### Scenario: An old task in another repository
- **GIVEN** an upgraded goal in `/src/alpha` on `main`, with no named base, and a
  task of it in `/src/beta` on `trunk`
- **THEN** the base in effect of that task is `trunk`

### Requirement: Base in effect of a task without a goal
The base in effect of a task without a goal SHALL be its named base. Where it has
none, it is the base branch of its repository as it is at each use.

#### Scenario: A named base
- **GIVEN** a task without a goal, with the named base `release/2.1`, in a
  repository on `main`
- **THEN** its base in effect is `release/2.1`

#### Scenario: No named base
- **GIVEN** a task without a goal and with no named base, in a repository on
  `main`
- **THEN** its base in effect is `main`

### Requirement: Fixed named base
The named base of a goal or of a task SHALL NOT change after the create.

#### Scenario: An edit of the repository
- **GIVEN** a goal with the named base `feature/search` in a repository on `main`
- **WHEN** the base branch of the repository changes to `trunk`
- **THEN** the base in effect of the goal and of its tasks is `feature/search`

#### Scenario: A named base with the name of the repository base
- **GIVEN** a goal that names `main` in a repository on `main`
- **WHEN** the base branch of the repository changes to `trunk`
- **THEN** the base in effect of the goal is `main`

#### Scenario: An edit of a task
- **WHEN** an edit of a task names a base branch
- **THEN** it is refused and the task keeps its base

#### Scenario: A retry
- **GIVEN** a `failed` task with the named base `release/2.1`
- **WHEN** it is retried
- **THEN** its named base is `release/2.1`

### Requirement: Named base at an upgrade
The upgrade that adds the named base SHALL give no named base to the goals and
the tasks that exist.

#### Scenario: A database with goals and tasks
- **GIVEN** a database from before the named base, with a goal and a task without
  a goal
- **WHEN** the daemon upgrades it
- **THEN** both are kept and neither has a named base

### Requirement: Named base in a repeated linked create
A repeated create of a linked goal SHALL leave the named base of the goal that it
answers.

#### Scenario: Another base in the repeated create
- **GIVEN** an `active` linked goal with the named base `feature/search`
- **WHEN** a repeated create names the base `feature/other`
- **THEN** it answers `200` with that goal, whose named base is still
  `feature/search`

### Requirement: Dependents of a task in conflict
A merge conflict on the branch of a task SHALL NOT fail a task that depends on it.

#### Scenario: A chain of three tasks
- **GIVEN** a task that waits on a stacked task
- **WHEN** the stacked task starts with a conflict
- **THEN** the waiting task stays `pending`
