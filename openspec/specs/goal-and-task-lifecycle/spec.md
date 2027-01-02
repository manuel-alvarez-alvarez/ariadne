# Goal and task lifecycle Specification

## Purpose

What a task and a subtask are, the states they move through, and who may move
them. Every other spec assumes this vocabulary.

Ariadne has one kind of work, the task. A task on a fan-out step has subtasks,
and a subtask has none. `workflows` settles the steps, the staffing and the step
moves inside `in_progress`.

In scope:

- task statuses
- the transition table and its actors
- the audit trail
- the task tree: parents, subtasks and what the parent gives them
- dependencies
- the named base of a task, and the base in effect
- cancellation, failure and retry
- what deleting a task takes with it
- what the upgrade does to the goals and the tasks of an earlier release

Out of scope:

- how each state is worked: the steps of the workflow (`workflows`) and the
  flow of `specification` (`planning-a-goal`)
- how sessions are started for it (`sessions-terminals-and-logs`,
  `scheduler-attention-and-watchdogs`)

## Requirements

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
- **WHEN** a task moves from one step to another
- **THEN** its status is still `in_progress`, and its `step` names the new step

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
upstream branches"). A subtask moves only while its parent lets it start (see
"Start of a subtask").

#### Scenario: Finished dependencies
- **GIVEN** a `pending` subtask whose parent passed its fan-out step, not an
  unauthorized draft, with all dependencies finished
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
- **GIVEN** a subtask in the repository of its parent, and an upstream from
  before the upgrade in another repository
- **THEN** the dependent waits for it to finish

#### Scenario: Two old tasks in one other repository
- **GIVEN** a task from a goal in `/src/alpha`, and two subtasks of it in
  `/src/beta` on the same host, one of which depends on the other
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

#### Scenario: A landed column
- **GIVEN** an upstream whose workflow ends in a column with the `landed` gate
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

### Requirement: Base of a linked task branch
A new branch of a linked task (see "Linked task") SHALL start at the base in
effect of the task, as it is fetched from the remote.

#### Scenario: An advanced base
- **GIVEN** another host advanced the base
- **WHEN** a linked task starts
- **THEN** its branch starts at the fetched remote base

#### Scenario: A named base
- **GIVEN** a worker draft with the named base `feature/search`
- **WHEN** its task starts
- **THEN** its branch starts at the fetched `feature/search` of the remote

#### Scenario: A subtask of a parent on the source
- **GIVEN** a linked subtask whose parent is on the branch `add-search-x1` on
  the source
- **WHEN** it starts
- **THEN** its branch starts at the fetched `add-search-x1` of the remote
  (`hosts`, "Push of the branch of a parent")
- **AND** its worktree holds the specification that the parent committed

### Requirement: Remote of the base fetch
The daemon SHALL fetch the base of a linked task branch from the repository's
forge remote, with `origin` as the default.

#### Scenario: No forge remote
- **GIVEN** a repository with no forge remote set
- **WHEN** the daemon fetches the base
- **THEN** it fetches from `origin`

### Requirement: Base of the comparison of other tasks
Any other task SHALL compare against its base in effect: the tracking ref of the
remote base only where that ref holds the local base branch. So a merged remote
base is not part of the task's change. A local base branch with a commit that
the tracking ref lacks stands, and so does one with no tracking ref.

#### Scenario: A merged remote base
- **GIVEN** a task that is not linked, whose agent merged the remote base into
  its branch
- **WHEN** its diff is read while the tracking ref holds the local base branch
- **THEN** the diff leaves out the merged remote base

#### Scenario: A named base
- **GIVEN** a task with the named base `feature/search`, which has commits that
  `main` lacks
- **WHEN** the diff of the task is read
- **THEN** it holds only the commits of the task, and none of `feature/search`

#### Scenario: A subtask
- **GIVEN** a parent on the branch `add-search-x1`, which has commits that
  `main` lacks
- **WHEN** the diff of a subtask of it is read
- **THEN** it holds only the commits of the subtask, and none of `add-search-x1`

#### Scenario: A local base ahead of the remote
- **GIVEN** a local base branch ahead of the remote
- **WHEN** the diff is read
- **THEN** it compares against the local base branch

### Requirement: Task on this daemon
`CreateTaskRequest` SHALL take an optional string `host`. `local` creates a task
on this daemon.

#### Scenario: A local task
- **GIVEN** `host` is `local`, or it is omitted and no other host is configured
- **WHEN** a task is created
- **THEN** it runs on this daemon

### Requirement: Far task on a named host
A `host` name other than `local` on `CreateTaskRequest` SHALL create a far task
on that host (`hosts`, "Host check before a far task", "Protocol of new remote
tasks", "Last known state", "Task with no parent on a named host", "Draft of a
subtask with a named host", "Tree on a named host").

#### Scenario: A named host
- **WHEN** a create names a host
- **THEN** the task is pinned to that host

#### Scenario: A named host under a far parent
- **GIVEN** a parent that runs on `box`
- **WHEN** a create of a subtask names another host
- **THEN** it is refused (`hosts`, "Named host under a far task")

### Requirement: Task with no host
An omitted `host` SHALL leave the choice to the daemon: it places the task when
the task can start (`hosts`, "Placement of a task that names no host", "Task
with a fan-out step and no host", "Placement of a subtask", "Subtasks of a far
task", "Eligible host", "Ranking of eligible hosts", "Active tasks of a host",
"Create that no host can run", "Host pending flag", "Inputs of a placement").

#### Scenario: A placed task
- **WHEN** a task with no host can start
- **THEN** it goes to the eligible host with the fewest active tasks per core

#### Scenario: A task on specification
- **WHEN** a create of a task on `specification` names no host
- **THEN** the task runs on this daemon, and its subtasks are placed

### Requirement: Move of a task
A move SHALL change the host of a task later (`hosts`, "Move route", "Movable
tasks", "Checks of the new host", "Worker draft of a move", "Mark of a move off
a worker", "Swap of the owner", "Move back to an earlier worker", "move_task
tool").

#### Scenario: A move to a far host
- **GIVEN** a local task
- **WHEN** it moves to a far host
- **THEN** it keeps its id, ticket, agents, dependencies and parent

### Requirement: Host of a task
`TaskDto.host` SHALL be `local` for a task on this daemon, else the name of its
host.

#### Scenario: A far task
- **WHEN** a client reads a far task
- **THEN** `host` names its host

### Requirement: Unreachable host of a far task
`TaskDto.host_unreachable` SHALL be true while the host of a far task is not
`ready` (`hosts`, "Unreachable flag of a far task"). It is always false for a
`local` task.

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

### Requirement: Merge of a far task
A far task SHALL count as merged when its host reports it `finished`. A far
subtask whose parent runs on this daemon and has a branch counts as merged only
after that parent has the squash (`hosts`, "Finished far task", "Finish of a far
subtask").

#### Scenario: A finished report
- **WHEN** the host of a far task reports it `finished`
- **THEN** the far task is merged

#### Scenario: A squash that the parent lacks
- **GIVEN** a far subtask of a parent on this daemon, which its host reports
  `finished`
- **WHEN** a file of the worktree of its parent blocks its squash
- **THEN** it does not count as merged, and no dependent of it starts

#### Scenario: A subtask of a far parent
- **GIVEN** a subtask that a worker made for a far task
- **WHEN** the worker reports it `finished`
- **THEN** it counts as merged, and the source merges nothing for it

### Requirement: Start after a far dependency
A task that depends on a far task SHALL, after that far task merged, start as
for any other dependency.

#### Scenario: A far dependency
- **GIVEN** a task that depends on a far task
- **WHEN** the far task has merged
- **THEN** the task starts

### Requirement: Failed dependency of a far task
A dependency that failed or was cancelled SHALL fail a `pending` far task before
an agent of it starts on its host, as any waiting task fails (see "Failure from
a failed dependency").

#### Scenario: A failed dependency
- **GIVEN** a `pending` far task
- **WHEN** its dependency fails with no automatic retry due
- **THEN** it is `failed`, and no agent of it starts on its host (`hosts`,
  "Failure request for a failed dependency")

### Requirement: Cancelled far task
A far task cancelled here, or under a parent that is `finished` or `cancelled`
(see "Cancellation of a task with subtasks", "Task statuses"), SHALL keep that
state whatever its host reports (`hosts`, "Final far task").

#### Scenario: A late report
- **GIVEN** a far task cancelled here
- **WHEN** its host sends updates, also on its return
- **THEN** the task stays `cancelled`

#### Scenario: A cancelled parent
- **GIVEN** a far subtask that the cancellation of its parent cancelled
- **WHEN** its host reports it as `in_progress`
- **THEN** the subtask stays `cancelled`

#### Scenario: A failed parent
- **GIVEN** a far subtask that is `in_progress` under a `failed` parent
- **WHEN** its host reports it as `finished`
- **THEN** the subtask is `finished` (see "Failure of a task with subtasks")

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
The source SHALL mirror the result of a write to a sent legacy far task.

#### Scenario: A written task
- **WHEN** a write to a sent far task returns
- **THEN** the source shows the result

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

### Requirement: Switch of a far session
A client MAY switch a far agent's session on its host, and SHALL NOT be required
to switch it.

#### Scenario: A switch
- **WHEN** a client switches the session of a far agent on a `ready` host
- **THEN** the host switches it and that is no error

### Requirement: Remote worker draft
A remote worker draft SHALL store its source reference and execution context,
and no task for its parent.

#### Scenario: A new draft
- **WHEN** a remote draft is created on a worker
- **THEN** it has its context, and the worker has no task for its parent

### Requirement: Stable task ID of a draft
The task ID of a remote worker draft SHALL remain stable.

#### Scenario: A draft over time
- **WHEN** a draft is edited and authorized
- **THEN** its task ID is the same

### Requirement: Parent of a draft
The parent of a remote worker draft SHALL be the parent of the task on the
source, and none for a task with no parent.

#### Scenario: A read
- **WHEN** a client reads a draft
- **THEN** its parent is the id of the parent on the source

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
dependencies in a draft. The dependencies between subtasks that a worker made
for a far task belong to that worker (`hosts`, "Subtasks of a far task").

#### Scenario: A dependency on a worker
- **WHEN** a worker is asked to take task dependencies for remote execution
- **THEN** it refuses them

#### Scenario: Two subtasks that a worker made
- **GIVEN** a far task with two subtasks that its worker made, one of which
  depends on the other
- **WHEN** the first one is `finished`
- **THEN** the worker starts the second one, with no request of the source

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
"Usage of far subtasks").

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
Existing mirrors SHALL keep the rules of the legacy far tasks (see "Linked task
after the upgrade", "Write to a sent far task", "Mirror of a far write").

#### Scenario: A mirror from before
- **GIVEN** an existing mirrored far task
- **WHEN** it is written or its parent is cancelled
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
After that upgrade, the deletion of a local task and of a source task SHALL work
as before.

#### Scenario: Deletion after an upgrade
- **GIVEN** an upgraded database
- **WHEN** a local task and a source task are deleted
- **THEN** each deletion succeeds

### Requirement: Required fields of a create
The request of `POST /v1/tasks` with no `parent_id` MUST have a registered
`repo_id`, a known workflow or none (see "Optional workflow"), and complete
staffing.

#### Scenario: Missing context
- **WHEN** a create lacks a registered `repo_id`, a known workflow or staffing
- **THEN** it is refused

#### Scenario: A reserved workflow
- **WHEN** a create names `pr-review` or `pr-babysit`
- **THEN** it is refused as a pull request operation

### Requirement: No dependencies without a parent
A create of a task with no parent SHALL take no dependency (for a subtask, see
"Dependencies of a subtask").

#### Scenario: Dependencies in the request
- **WHEN** a create of a task with no parent names a dependency
- **THEN** it is refused

### Requirement: Start of a task with no parent
A local task with no parent SHALL start `ready`: no approval and no other task
gates its start.

#### Scenario: A new local task
- **WHEN** a local task with no parent is created
- **THEN** it is `ready`, and then the agent of its first step starts

### Requirement: Null parent ID
The `parent_id` and the `parent_step` of a task with no parent SHALL be null in
storage, task responses and events.

#### Scenario: Every place
- **WHEN** a task with no parent runs
- **THEN** its `parent_id` is null in storage, responses and events

### Requirement: Upgrade that accepts a null goal
The upgrade that admits tasks without a goal SHALL preserve the existing task
records and accept null goal references.

#### Scenario: Goal tasks
- **GIVEN** a database with goal tasks
- **WHEN** the daemon upgrades it
- **THEN** the goal tasks are kept and a null goal is accepted

### Requirement: Optional workflow
The `workflow` of `POST /v1/tasks` SHALL be optional, and a null one counts as
absent. A create with none takes a workflow as `workflows` says ("Workflow of a
task").

#### Scenario: A null workflow
- **WHEN** a create sends a null `workflow`
- **THEN** it is handled as a create with no workflow

### Requirement: Staffing with no workflow
A task with no workflow SHALL hold exactly one agent with no `step`, and an edit
with any other staffing is refused with a reason.

#### Scenario: Two agents
- **WHEN** an edit of a task with no workflow staffs two agents or an agent with
  a `step`
- **THEN** it is refused with a reason

### Requirement: Fields of a task with no workflow
A task with no workflow SHALL have no column: `TaskDto.workflow` is null,
`TaskDto.steps` is empty and `TaskDto.step` stays null.

#### Scenario: A read
- **WHEN** a client reads a task with no workflow
- **THEN** `workflow` and `step` are null and `steps` is empty

#### Scenario: The schema
- **WHEN** a client reads the OpenAPI document
- **THEN** it describes the creation of a task and the task columns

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
- **GIVEN** a remote task with no parent and no workflow
- **WHEN** its agent calls `complete_step`
- **THEN** the task ends `finished`

### Requirement: Fail step with no workflow
The agent's `fail_step` on a task with no workflow SHALL end the task `failed`.

#### Scenario: A fail step
- **WHEN** the agent calls `fail_step`
- **THEN** the task is `failed`

#### Scenario: A remote task that fails
- **GIVEN** a remote task with no parent and no workflow
- **WHEN** its agent calls `fail_step`
- **THEN** the task ends `failed`

### Requirement: Cleanup of a finished task with no workflow
A finished task with no workflow SHALL get the cleanup of a task with a
workflow.

#### Scenario: A finished task
- **WHEN** a task with no workflow finishes
- **THEN** it is cleaned up as a task with a workflow is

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

### Requirement: Optional title
A task with no parent SHALL be accepted without a title, and an empty or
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
- **WHEN** a task is created
- **THEN** the store keeps where the title came from

### Requirement: Replacement of a supplied title
When the daemon supplied the title, its owning agent MAY replace it once
(`http-api-event-stream-and-usage`), and SHALL NOT be required to do it.

#### Scenario: A provisional goal title
- **GIVEN** a task that the upgrade made from a goal, with a title from the
  daemon
- **WHEN** the agent of its `plan` step calls the title change
- **THEN** it replaces the title once
- **AND** a second call is refused

#### Scenario: A provisional title
- **GIVEN** a task with no parent, with a title from the daemon
- **WHEN** its owning agent calls the title change
- **THEN** it replaces the title once
- **AND** a second call is refused

#### Scenario: A worker agent title
- **GIVEN** a task with no parent on a far host with a title from the daemon
- **WHEN** its worker agent sets the title
- **THEN** the title reaches both daemons and the branch is unchanged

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
The user MAY delete a `failed`, `finished` or `cancelled` task, with a parent or
with none. The deletion SHALL take its sessions, events and usage rows with it,
and leave its parent and the other subtasks of that parent.

#### Scenario: A failed task of an active goal
- **GIVEN** a task that the upgrade made from an `active` goal, with a `failed`
  subtask and another subtask
- **WHEN** the user deletes the failed subtask
- **THEN** the subtask and its sessions are gone
- **AND** the parent and the other subtask stay

#### Scenario: A failed subtask of a task under way
- **GIVEN** an `in_progress` task with a `failed` subtask and another subtask
- **WHEN** the user deletes the failed subtask
- **THEN** the subtask and its sessions are gone
- **AND** the parent and the other subtask stay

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

### Requirement: Repository of a subtask
A new subtask SHALL work in the repository of its parent.

#### Scenario: No repository in the create
- **WHEN** a subtask is created with no `repo_id`
- **THEN** it works in the repository of its parent

#### Scenario: A different repository
- **GIVEN** a parent in the repository `/src/alpha`
- **WHEN** a create of a subtask of it names a `repo_id` that is not the
  repository of the parent
- **THEN** it is refused and no task is made

### Requirement: Subtask in another repository at an upgrade
A task from before the upgrade to one repository for each goal SHALL keep its
own repository until it ends, also where that is not the repository of its
parent.

#### Scenario: A pending task
- **GIVEN** a task from a goal in `/src/alpha` with a `pending` subtask in
  `/src/beta`
- **WHEN** the task starts
- **THEN** its worktree is cut from `/src/beta`

#### Scenario: A running task whose last column has the merged gate
- **GIVEN** a task from a goal in `/src/alpha` with an `in_progress` subtask in
  `/src/beta`, on a last column with the `merged` gate
- **WHEN** its agent lands the branch on the base of `/src/beta` and calls
  `complete_step` with the merge commit
- **THEN** the gate passes on the base of `/src/beta` and the task is `finished`

#### Scenario: A running task whose last column has no gate
- **GIVEN** a task from a goal in `/src/alpha` with an `in_progress` subtask in
  `/src/beta`, on a last column with no gate
- **WHEN** its agent calls `complete_step`
- **THEN** no gate is checked and the task is `finished`

#### Scenario: A retry
- **GIVEN** a task from a goal in `/src/alpha` with a `failed` subtask in
  `/src/beta`
- **WHEN** the task is retried
- **THEN** it keeps the repository `/src/beta`

#### Scenario: A move to another host
- **GIVEN** a task from a goal in `/src/alpha` with a `pending` subtask in
  `/src/beta`
- **WHEN** the task moves to a host that has a checkout of `/src/beta`
- **THEN** its repository on that host is that checkout

### Requirement: Named base of a task
A create of a task with no parent MAY name a base branch, the named base of the
task. A create that names none SHALL be accepted as before.

#### Scenario: A task with a named base
- **GIVEN** a repository with the base branch `main` and a branch `release/2.1`
- **WHEN** the user creates a task with no parent, with the base `release/2.1`
- **THEN** the named base of the task is `release/2.1`

#### Scenario: A task with no named base
- **WHEN** the user creates a task with no parent and names no base
- **THEN** the task is made and has no named base

#### Scenario: A task with no workflow
- **WHEN** the create names a base and no workflow
- **THEN** the task has that named base, and the default workflow of its
  repository

### Requirement: Base in effect of a task with no parent
The base in effect of a task with no parent SHALL be its named base. Where it
has none, it is the base branch of its repository as it is at each use.

#### Scenario: A named base
- **GIVEN** a task with no parent, with the named base `release/2.1`, in a
  repository on `main`
- **THEN** its base in effect is `release/2.1`

#### Scenario: No named base
- **GIVEN** a task with no parent and with no named base, in a repository on
  `main`
- **THEN** its base in effect is `main`

### Requirement: Fixed named base
The named base of a task SHALL NOT change after the create.

#### Scenario: An edit of the repository
- **GIVEN** a task with the named base `feature/search` in a repository on
  `main`
- **WHEN** the base branch of the repository changes to `trunk`
- **THEN** the base in effect of the task is `feature/search`

#### Scenario: A named base with the name of the repository base
- **GIVEN** a task that names `main` in a repository on `main`
- **WHEN** the base branch of the repository changes to `trunk`
- **THEN** the base in effect of the task is `main`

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

### Requirement: Dependents of a task in conflict
A merge conflict on the branch of a task SHALL NOT fail a task that depends on it.

#### Scenario: A chain of three tasks
- **GIVEN** a task that waits on a stacked task
- **WHEN** the stacked task starts with a conflict
- **THEN** the waiting task stays `pending`

### Requirement: Parent of a task
A task MAY have one parent task, and a task with a parent is a subtask of it. A
task SHALL keep its parent, or its lack of one, from its creation to its end.

#### Scenario: A subtask
- **WHEN** a subtask is created for a task
- **THEN** a read of the subtask names that task as its parent

#### Scenario: An edit of the parent
- **WHEN** an edit of a subtask names another parent
- **THEN** it is refused and the subtask keeps its parent

### Requirement: Subtasks of a subtask
A subtask whose steps hold a fan-out step (`workflows`, "Subflow of a fan-out
step") SHALL take subtasks of its own, as a task with no parent does.

#### Scenario: A tree of three levels
- **GIVEN** a subtask whose steps hold a fan-out step
- **WHEN** the agent of that fan-out step creates a subtask for it
- **THEN** the new subtask has the first subtask as its parent

### Requirement: Creation of a subtask
A subtask SHALL be created for one fan-out step of its parent (`workflows`,
"Subflow of a fan-out step"), by the user or by the agent of that step, and only
while the parent is `in_progress` on that step. Each other create of a subtask
is refused.

#### Scenario: A parent on its fan-out step
- **GIVEN** a task on its fan-out step `plan`, whose agent works on it
- **WHEN** that agent creates a subtask
- **THEN** the subtask is `pending`, and it belongs to `plan`

#### Scenario: A parent that waits for its subtasks
- **GIVEN** a task that waits for the subtasks of its fan-out step `plan`
- **WHEN** the agent of `plan` creates a subtask
- **THEN** the subtask belongs to `plan`, and it starts

#### Scenario: A parent on another step
- **GIVEN** a task on a step that is not the fan-out step
- **WHEN** a create of a subtask for that fan-out step arrives
- **THEN** it is refused, and the refusal names the step that the task is on

#### Scenario: Another agent
- **GIVEN** a task on its fan-out step
- **WHEN** an agent of one of its subtasks creates a subtask for it
- **THEN** it is refused

#### Scenario: A parent with no fan-out step
- **WHEN** a create of a subtask names a parent whose steps have no fan-out step
- **THEN** it is refused

#### Scenario: A finished, cancelled or failed parent
- **WHEN** a create of a subtask names a `finished`, `cancelled` or `failed`
  parent
- **THEN** it is refused

### Requirement: Orchestrator of a subtask
For each rule of this capability that names the orchestrator of a task (see "Who
cancels a task", "Retry of a failed task", "Move from ready back to pending"),
the orchestrator of a subtask SHALL be the agent of its fan-out step. Its moves
have the actor `orchestrator`.

#### Scenario: A cancellation
- **GIVEN** an `in_progress` subtask
- **WHEN** the agent of its fan-out step cancels it
- **THEN** the subtask is `cancelled`, by the actor `orchestrator`

#### Scenario: A retry
- **GIVEN** a `failed` subtask whose parent waits for its subtasks
- **WHEN** the agent of the fan-out step retries it
- **THEN** the subtask is `ready`

#### Scenario: An agent of another step
- **WHEN** an agent of the parent that is not the agent of the fan-out step
  cancels a subtask
- **THEN** it is refused and the subtask stays where it was

### Requirement: Steps of a subtask
The steps of a subtask SHALL be the subflow of its fan-out step, as its parent
saved it (`workflows`, "Saved steps of a task"), and a subtask takes no workflow
of the catalog. A create gives a subtask the workflow name of its parent, then
`/`, then the id of that fan-out step (for a subtask that the upgrade made, see
"Task of a goal at the upgrade"). A create of a subtask that names a workflow is
refused.

#### Scenario: A new subtask
- **GIVEN** a task on `specification`, whose fan-out step `plan` has a subflow
  with the steps `develop`, `review` and `land`
- **WHEN** a subtask is created for `plan`
- **THEN** the subtask has the steps `develop`, `review` and `land`
- **AND** its workflow name is `specification/plan`

#### Scenario: A subtask of a task from a goal
- **GIVEN** a task that the upgrade made from an `active` goal on
  `develop-review-pr`, which waits for one `in_progress` subtask (`workflows`,
  "Steps of a task from a goal")
- **WHEN** the agent of its `plan` step creates a subtask
- **THEN** the subtask has the columns `develop`, `review` and `pr` that the
  goal saved
- **AND** its workflow name is `plan-build/plan`

#### Scenario: A workflow in the create
- **WHEN** a create of a subtask names a workflow
- **THEN** it is refused and no subtask is made

#### Scenario: A catalog edit before the creation of a subtask
- **GIVEN** a task on a workflow with a fan-out step
- **WHEN** the workflow is edited, and then a subtask is created for that step
- **THEN** the subtask has the steps that its parent saved, and not the edited
  steps

### Requirement: Landing of a task
A task SHALL have one landing, which is fixed at its creation: a squash merge
onto its base in effect, or a request into its base in effect. The landing of a
subtask is a squash merge. The landing of a task with no parent is what the
`landing` of its repository names at the creation
(`repositories-branches-and-worktrees`, "Landing option of a repository"). The
`landed` gate reads it (`workflows`, "The landed gate").

#### Scenario: A task in a repository on pr
- **GIVEN** a repository whose `landing` is `pr`
- **WHEN** a task with no parent is created in it
- **THEN** the landing of the task is a request

#### Scenario: A subtask in a repository on pr
- **GIVEN** a repository whose `landing` is `pr`
- **WHEN** a subtask is created in it
- **THEN** the landing of the subtask is a squash merge

#### Scenario: An edit of the repository
- **GIVEN** a task with no parent that was created while the `landing` of its
  repository was `merge`
- **WHEN** the `landing` of the repository changes to `pr`
- **THEN** the landing of the task is still a squash merge

#### Scenario: A retry
- **GIVEN** a `failed` task whose landing is a request
- **WHEN** it is retried after the `landing` of its repository changed to
  `merge`
- **THEN** its landing is still a request

### Requirement: Start of a subtask
A subtask SHALL start only while its parent is `in_progress` on the fan-out step
that the subtask belongs to, and after that step is passed (`workflows`, "Pass
of a fan-out step"). Until then it stays `pending`, or `ready` after a retry,
and no agent of it starts. Its dependencies gate it as they gate each other task
(see "Dependencies gate a task").

#### Scenario: A parent whose agent works on the step
- **GIVEN** a subtask with no dependency, whose parent is on its fan-out step
  and has not passed it
- **WHEN** the daemon reconciles it
- **THEN** it stays `pending`

#### Scenario: A parent that passes its step
- **GIVEN** a `pending` subtask with no dependency
- **WHEN** its parent passes the fan-out step
- **THEN** the subtask is `ready`, and then its first agent starts

#### Scenario: A dependency
- **GIVEN** a parent that waits for its subtasks, and a subtask with an
  unfinished dependency that does not allow a stacked start
- **WHEN** the daemon reconciles the subtask
- **THEN** it stays `pending`

#### Scenario: A parent that leaves its fan-out step
- **GIVEN** a parent that waits for its subtasks, with one subtask `in_progress`
  and one `pending`
- **WHEN** the parent moves to another step
- **THEN** the first subtask stays `in_progress`
- **AND** the second subtask does not start

#### Scenario: A parent that came back to its fan-out step
- **GIVEN** a parent that came back to its fan-out step, whose agent has not
  completed the step again, and a `pending` subtask from the earlier round
- **WHEN** the daemon reconciles the subtask
- **THEN** it stays `pending`
- **AND** it starts after the agent completes the step again and the gates of
  the step hold

### Requirement: Dependencies of a subtask
A subtask MAY depend on other subtasks of its parent, and a dependency on each
other task SHALL be refused.

#### Scenario: Two subtasks of one parent
- **WHEN** a subtask is created with a dependency on another subtask of the same
  parent
- **THEN** it is accepted

#### Scenario: A subtask of another parent
- **WHEN** a create or an edit of a subtask names a dependency on a subtask of
  another parent, or on its own parent
- **THEN** it is refused

### Requirement: Failure of a task with subtasks
A failure of a task SHALL change no subtask of it: a subtask under way runs to
its end, and a subtask that waits does not start (see "Start of a subtask").

#### Scenario: A parent that fails
- **GIVEN** a task that waits for its subtasks, with one subtask `in_progress`
  and one `pending`
- **WHEN** the task fails
- **THEN** the first subtask is still `in_progress`, and the second is still
  `pending`

#### Scenario: A retry of the parent
- **GIVEN** a `failed` task with one `finished` subtask
- **WHEN** the task is retried
- **THEN** it is on its first step, and the subtask is still `finished`

### Requirement: Finish by the user or by the daemon
Beside `complete_step` (see "Finish through complete_step"), a task SHALL move
`in_progress → finished` by the user, through the approval of a last step that
waits for it, and by the daemon, when a fan-out step that is last ends
(`workflows`, "Approval of a step", "End of a fan-out step").

#### Scenario: An approval of the last step
- **GIVEN** a task that waits for its approval on its last step
- **WHEN** the user approves it
- **THEN** the task is `finished`, by the actor `user`

#### Scenario: The end of a last fan-out step
- **GIVEN** a task that waits for its subtasks on its last step
- **WHEN** its last subtask finishes
- **THEN** the task is `finished`, by the actor `daemon`

### Requirement: Goal at the upgrade
The upgrade SHALL make one task with no parent from each goal. The task keeps
the id, the title, the repository, the named base, the sessions, the events and
the usage of the goal, and it has no branch and no worktree of its own. Its
description is the description of the goal, then the text of the approved
revision of the plan document of the goal, or of the last revision where none is
approved. After the upgrade, the store holds no goal and no plan document.

#### Scenario: A goal with a named base
- **GIVEN** a database with the goal `Ship search`, which has the named base
  `feature/search`, an orchestrator session and usage
- **WHEN** the daemon upgrades it
- **THEN** a task with no parent has the id, the title, the description, the
  repository and the named base of that goal
- **AND** that session and that usage belong to the task
- **AND** the task has no branch, and no goal is left

#### Scenario: A goal with an approved plan
- **GIVEN** a database with an `active` goal whose plan document has three
  revisions, of which revision 2 is approved
- **WHEN** the daemon upgrades it
- **THEN** the description of its task is the description of the goal, and then
  the text of revision 2

#### Scenario: A goal with no approved revision
- **GIVEN** a database with a `cancelled` goal whose plan document has two
  revisions, none approved
- **WHEN** the daemon upgrades it
- **THEN** the description of its task ends with the text of revision 2

#### Scenario: A goal with no plan document
- **GIVEN** a database with a `completed` goal that has no plan document
- **WHEN** the daemon upgrades it
- **THEN** the description of its task is the description of the goal

#### Scenario: A second open of the database
- **GIVEN** an upgraded database
- **WHEN** the daemon opens it again
- **THEN** no task is made or changed

### Requirement: Status of a task from a goal
The task that the upgrade makes from a goal SHALL be `in_progress` for an
`active` goal, `finished` for a `completed` goal, and `cancelled` for a
`cancelled` goal (for a goal in `planning`, see "Goal in planning at the
upgrade").

#### Scenario: An active goal
- **GIVEN** a database with an `active` goal that has a task `in_progress`
- **WHEN** the daemon upgrades it
- **THEN** the task of the goal is `in_progress`

#### Scenario: An active goal whose tasks all ended
- **GIVEN** a database with an `active` goal whose tasks are all `finished` or
  `cancelled`
- **WHEN** the daemon upgrades it and runs
- **THEN** the task of the goal is `finished` (`workflows`, "End of a fan-out
  step")

#### Scenario: A completed goal
- **GIVEN** a database with a `completed` goal
- **WHEN** the daemon upgrades it
- **THEN** its task is `finished`, and no agent of it starts

### Requirement: Goal in planning at the upgrade
The upgrade SHALL make a `cancelled` task from a goal in `planning`. Its reason
says that the upgrade ended the planning, and that a new task took its place
(see "New task for a goal in planning"). It keeps the sessions of the goal, and
no agent of it starts.

#### Scenario: A goal in planning
- **GIVEN** a database with a goal in `planning` whose orchestrator session runs
- **WHEN** the daemon upgrades it
- **THEN** its task is `cancelled`, with a reason that names the upgrade and the
  new task
- **AND** the session of its orchestrator is kept, and does not run

### Requirement: Tasks of a goal in planning at the upgrade
The upgrade SHALL cancel each task of a goal in `planning` that is not
`finished` or `cancelled`. Such a task becomes a `cancelled` subtask of the
`cancelled` task of that goal (see "Goal in planning at the upgrade"), and its
reason names the upgrade and the new task, as the reason of its parent does. No
agent of it starts. A `finished` task of that goal stays a `finished` subtask,
as history.

#### Scenario: The tasks of a goal in planning
- **GIVEN** a database with a goal in `planning` that has one task `finished`,
  one `pending` and one `failed`
- **WHEN** the daemon upgrades it and runs
- **THEN** the second and the third are `cancelled` subtasks of the `cancelled`
  task of the goal, each with a reason that names the upgrade and the new task
- **AND** the first is a `finished` subtask of it
- **AND** no agent of the three starts

### Requirement: New task for a goal in planning
For each goal in `planning`, the upgrade SHALL also create one new task with no
parent on the `specification` workflow. The new task has the title, the
repository and the named base of the goal. Its description is the description of
the goal, then the text of the last revision of the plan document of the goal,
where one exists. A second open of the database creates no task.

#### Scenario: A goal with a plan document
- **GIVEN** a database with the goal `Ship search` in `planning`, with the named
  base `feature/search` and two plan revisions
- **WHEN** the daemon upgrades it
- **THEN** one new task with no parent has the title `Ship search`, the named
  base `feature/search` and the steps of `specification`
- **AND** its id is not the id of the goal
- **AND** its description ends with the text of revision 2

#### Scenario: A goal with no plan document
- **GIVEN** a database with a goal in `planning` that has no plan document
- **WHEN** the daemon upgrades it
- **THEN** the description of its new task is the description of the goal

#### Scenario: A second open of the database
- **GIVEN** an upgraded database with one such new task
- **WHEN** the daemon opens it again
- **THEN** the goal still has one new task, and no more

### Requirement: Agents of the new task for a goal in planning
The new task for a goal in `planning` SHALL have one agent for each step of its
workflow that takes an agent of its own (`workflows`, "One agent for each
column"): on the shipped `specification`, the steps `specify`, `review-spec`,
`plan` and `validate`. Each has the model and the effort of the orchestrator of
the goal, the skills of its step, no brief and a new session. The upgrade checks
no rank: an agent keeps that model also where its rank is outside the `ranks` of
its step.

#### Scenario: The four agents
- **GIVEN** a database with a goal in `planning` whose orchestrator has a model
  and an effort
- **WHEN** the daemon upgrades it
- **THEN** the new task has one agent for each of `specify`, `review-spec`,
  `plan` and `validate`, each with that model and that effort
- **AND** its last step `land` has no agent of its own, and runs in the session
  of the agent of `specify`

#### Scenario: The skills of each agent
- **WHEN** the daemon upgrades a database with a goal in `planning`
- **THEN** the agent of `review-spec` has the skill `spec-review`, the agent of
  `plan` has `orchestration`, and the agent of `validate` has `validation`
- **AND** the agent of `specify` has `spec-writing`, and then the skill of the
  landing of the task (`workflows`, "Skill of a landing step")

#### Scenario: A new session for each agent
- **WHEN** the daemon upgrades a database with a goal in `planning`
- **THEN** no agent of the new task has the session of the orchestrator of the
  goal, which stays with the cancelled task

#### Scenario: A model outside the ranks of a step
- **GIVEN** a database with a goal in `planning` whose orchestrator has a model
  of the rank `balanced`
- **WHEN** the daemon upgrades it
- **THEN** the agent of `specify`, whose step has `ranks: [frontier, flagship]`,
  has that model
- **AND** the upgrade succeeds

#### Scenario: A document of the user under the name
- **GIVEN** a database with a goal in `planning`, and a workflow of the user
  named `specification` with the agent steps `write` and `check` (`workflows`,
  "Adoption of a user workflow")
- **WHEN** the daemon upgrades it
- **THEN** the new task has the steps `write` and `check`
- **AND** it has one agent for each of the two, with the model and the effort of
  the orchestrator of the goal

### Requirement: Start of the new task for a goal in planning
The new task for a goal in `planning` SHALL start as each new task with no
parent does (see "Start of a task with no parent"): it is `ready` after the
upgrade, and no approval gates the start of the agent of its first step.

#### Scenario: The first run after the upgrade
- **GIVEN** a database with a goal in `planning`
- **WHEN** the daemon upgrades it and runs
- **THEN** the new task is `ready`, and then the agent of its `specify` step
  starts

### Requirement: Task of a goal at the upgrade
The upgrade SHALL make each task of a goal a subtask of the task of that goal.
The subtask keeps its id, status, step, saved columns, branch, worktree, agents,
dependencies, sessions, events and usage, and it runs to its end on those
columns. Its workflow name is the name of the workflow of its goal. A task of a
goal in `planning` keeps each of those but its status (see "Tasks of a goal in
planning at the upgrade").

#### Scenario: A task in review
- **GIVEN** a database with an `active` goal with the named base
  `feature/search`, and a task of it that is `in_progress` on `review`
- **WHEN** the daemon upgrades it
- **THEN** the task is a subtask of the task of the goal, `in_progress` on
  `review`, on the same branch and in the same worktree
- **AND** its base in effect is `feature/search` (see "Base in effect of a
  subtask")

#### Scenario: The end of such a subtask
- **GIVEN** that subtask, on the columns of `develop-review-merge`
- **WHEN** its agents complete `review` and `merge`
- **THEN** its squash is on `feature/search`, and the subtask is `finished`

#### Scenario: The workflow name
- **GIVEN** a database with a goal on `develop-review-pr` that has one task
- **WHEN** the daemon upgrades it
- **THEN** the workflow name of that subtask is `develop-review-pr`

#### Scenario: A dependency
- **GIVEN** a database with two tasks of one goal, one of which depends on the
  other
- **WHEN** the daemon upgrades it
- **THEN** the two subtasks have the same dependency

### Requirement: Task without a goal at the upgrade
The upgrade SHALL leave each task without a goal as a task with no parent, with
each of its records. Such a task takes the landing that the upgrade gives its
repository (`repositories-branches-and-worktrees`, "Options at the upgrade").

#### Scenario: A task under way
- **GIVEN** a database with a task without a goal that is `in_progress` on its
  second column
- **WHEN** the daemon upgrades it
- **THEN** the task has no parent, and it is `in_progress` on the same column

#### Scenario: A review of a pull request
- **GIVEN** a database with an open review task of a pull request
- **WHEN** the daemon upgrades it
- **THEN** the task has no parent and keeps its one column

### Requirement: No cap on the subtasks of a task
A task SHALL carry no cap on the number of its subtasks, and the tree of tasks
no cap on its depth. The agent of the fan-out step and the user settle how many
subtasks a task takes; the steps of each workflow settle how each one is checked
(`workflows`). A cap written down before that could only refuse work that they
had agreed.

#### Scenario: A large task
- **WHEN** the agent of a fan-out step creates forty subtasks for it
- **THEN** each subtask is accepted

### Requirement: Cancellation of a task with subtasks
The cancellation of a task SHALL cancel each subtask of it that is not
`finished` or `cancelled`, and the subtasks of each of those in the same way.

#### Scenario: A cancellation
- **WHEN** the user cancels a task with subtasks
- **THEN** the task is `cancelled`

#### Scenario: The subtasks of a cancelled task
- **WHEN** the user cancels a task with subtasks
- **THEN** every unfinished subtask is `cancelled` and none is `failed`

#### Scenario: A finished subtask
- **GIVEN** a task with one `finished` subtask and one `in_progress` subtask
- **WHEN** the task is cancelled
- **THEN** the first subtask is still `finished`

#### Scenario: A tree of three levels
- **GIVEN** a task with a subtask that has a subtask of its own, each
  `in_progress`
- **WHEN** the user cancels the task
- **THEN** the three are `cancelled`

### Requirement: Reason on the subtasks of a cancelled task
The cancellation of a task SHALL record the reason on every subtask that it
takes with it.

#### Scenario: A cancelled subtask
- **WHEN** the user cancels a task with subtasks
- **THEN** each subtask that is cancelled with it carries the reason

### Requirement: Deletion of a task with subtasks
The deletion of a task SHALL take its subtasks with it, and their sessions,
events and usage rows. It SHALL be refused while a subtask is `pending`, `ready`
or `in_progress`, and the refusal names each such subtask.

#### Scenario: A finished task
- **WHEN** a `finished` task with subtasks is deleted
- **THEN** its subtasks, and the sessions, events and usage rows of each, are
  deleted with it
- **AND** the deletion reaches the event stream

#### Scenario: A subtask under way
- **GIVEN** a `failed` task with a subtask that is `in_progress`
- **WHEN** a deletion of the task is asked
- **THEN** it is refused, names the subtask and keeps everything

### Requirement: Title of a subtask
A subtask SHALL keep its required title.

#### Scenario: A create with no title
- **WHEN** a create of a subtask has no title
- **THEN** it is refused

#### Scenario: An agent that replaces the title
- **WHEN** an agent tries to replace the title of a subtask
- **THEN** it is refused

### Requirement: Repository of a task
A task SHALL have exactly one repository.

#### Scenario: A new task
- **WHEN** a task is created in a repository
- **THEN** the task has that repository and no other

#### Scenario: A create with no repository
- **WHEN** a create of a task with no parent names no repository
- **THEN** it is refused and no task is made

### Requirement: No base of its own for a subtask
A create of a subtask SHALL NOT take a base branch.

#### Scenario: A base on a subtask
- **WHEN** a create of a subtask names a base branch
- **THEN** it is refused and no task is made

### Requirement: Base in effect of a subtask
The base in effect of a subtask SHALL be the branch of its parent. Where the
parent has no branch (see "Goal at the upgrade"), it is the named base of the
parent, and where the parent has none, the base branch of the repository of the
subtask, as it is at each use.

#### Scenario: Two subtasks of one parent
- **GIVEN** a task on the branch `add-search-x1`, with two subtasks
- **THEN** the base in effect of both subtasks is `add-search-x1`

#### Scenario: A parent with a named base
- **GIVEN** a task with the named base `feature/search`, on the branch
  `add-search-x1`, and a subtask of it
- **THEN** the base in effect of the subtask is `add-search-x1`, and not
  `feature/search`

#### Scenario: A subtask of a subtask
- **GIVEN** a subtask on the branch `add-index-y2`, with a subtask of its own
- **THEN** the base in effect of that subtask is `add-index-y2`

#### Scenario: A parent from a goal with a named base
- **GIVEN** a task that the upgrade made from a goal with the named base
  `feature/search`, and two subtasks
- **THEN** the base in effect of both subtasks is `feature/search`

#### Scenario: A parent from a goal with no named base
- **GIVEN** a task that the upgrade made from a goal with no named base, in a
  repository on `main`
- **THEN** the base in effect of each of its subtasks is `main`

#### Scenario: An old subtask in another repository
- **GIVEN** a task that the upgrade made from a goal in `/src/alpha` on `main`,
  with no named base, and a subtask of it in `/src/beta` on `trunk`
- **THEN** the base in effect of that subtask is `trunk`

### Requirement: Linked task
A linked task SHALL be a task that this daemon runs for another one, the source:
the copy of a worker draft, or a task that an earlier release made in a linked
goal. A subtask that this daemon made itself for such a task is not linked: its
parent is here (`hosts`, "Subtasks of a far task").

#### Scenario: A copy of a draft
- **WHEN** a source sends the draft of a subtask to this daemon
- **THEN** the task here is linked, and its source is that daemon

#### Scenario: A subtask of it
- **GIVEN** a linked task with a fan-out step
- **WHEN** its agent creates a subtask here
- **THEN** the subtask is not linked, and its base in effect is the local branch
  of its parent

### Requirement: Linked task after the upgrade
A legacy far task that its host has SHALL go on to its end after the upgrade of
either daemon, as a far subtask of the task that the upgrade made from its goal.
Its reports arrive, and it takes a cancel, a retry and a switch of its session.

#### Scenario: A linked task under way
- **GIVEN** a source with a legacy far task that is `in_progress` on `box`
- **WHEN** both daemons are upgraded
- **THEN** the source shows it as a subtask of the task from its goal, and it is
  `finished` when `box` finishes it

#### Scenario: A cancel
- **GIVEN** that task
- **WHEN** the user cancels it at the source
- **THEN** `box` cancels it

### Requirement: Unsent linked task at the upgrade
A legacy far task that the source has not recorded as sent SHALL become a
subtask that names its host, with its id, ticket, agents and dependencies. It
goes to that host as each other far subtask (`hosts`, "Draft of a subtask with a
named host").

#### Scenario: A task that waited for a dependency
- **GIVEN** a database with an unsent legacy far task for `box` that waits for a
  dependency
- **WHEN** the daemon is upgraded, and then the dependency finishes
- **THEN** `box` runs the task under the same id
- **AND** no linked goal is made

### Requirement: Linked goal after the upgrade
A linked goal SHALL become a task at the upgrade of its host, as each other goal
does (see "Goal at the upgrade", "Status of a task from a goal"). Its linked
tasks are its subtasks, and it ends when they end. No source ends it, and no
source adds a task to it.

#### Scenario: An active linked goal
- **GIVEN** a host with an `active` linked goal with two linked tasks, one
  `finished`
- **WHEN** the host is upgraded, and then the second task finishes
- **THEN** the task from the linked goal is `finished`, with no request of the
  source

#### Scenario: A source goal that was cancelled while the host was away
- **GIVEN** a source whose goal was cancelled while `box` was away, with a
  linked task under way there
- **WHEN** both are upgraded and `box` returns
- **THEN** `box` cancels the linked task, and the task from the linked goal is
  then `finished`

### Requirement: Far task of a goal at the upgrade
A far task of a goal in the worker draft protocol SHALL be a far subtask of the
task from that goal after the upgrade, with its id, host, dependencies and
cached progress. The id of the source goal that its worker holds is the id of
its parent, so neither daemon needs the other one to be upgraded.

#### Scenario: A far task under way
- **GIVEN** a source with an `active` goal and a far task that is `in_progress`
  on `box`
- **WHEN** the source is upgraded
- **THEN** the far task is a subtask of the task from the goal, `in_progress` on
  `box`, and its next report arrives

#### Scenario: An upgraded worker
- **GIVEN** a worker with the copy of a far task
- **WHEN** the worker is upgraded
- **THEN** the copy keeps its id, its step and its source

### Requirement: Base of the comparison of a linked task
The commit gate and the diff of a linked task SHALL compare against its fetched
base in effect, and not against a local branch of that name.

#### Scenario: A linked diff
- **GIVEN** another host advanced the base
- **WHEN** the diff of a linked task is read
- **THEN** it holds only the commits of the task

#### Scenario: A task with no parent
- **GIVEN** a linked task with no parent, with the named base `release/2.1`, on
  a worker whose checkout has no local `release/2.1`
- **WHEN** its commit gate runs or its diff is read
- **THEN** each compares against the fetched `release/2.1` of the remote

#### Scenario: A subtask of a parent on the source
- **GIVEN** a linked subtask whose parent is on `add-search-x1` on the source
- **WHEN** its diff is read
- **THEN** it holds only the commits of the subtask, and none of `add-search-x1`

### Requirement: Source parent on a worker
The worker SHALL answer `404` for the parent of a linked subtask, unless it has
that task itself.

#### Scenario: A read on the worker
- **GIVEN** a worker with a linked subtask whose parent is on the source
- **WHEN** a client reads that parent on the worker
- **THEN** it answers `404`

### Requirement: Required fields of a subtask create
The request of `POST /v1/tasks` with a `parent_id` MUST have a title and
complete staffing of the subflow of its fan-out step. It MAY name that step as
`parent_step`, its `depends_on` and a `host`. A `repo_id`, a `workflow`, a
`base_branch` or an `issue_url` in it is refused, because the parent gives each
one.

#### Scenario: A subtask with no step named
- **GIVEN** a task on its fan-out step `plan`
- **WHEN** the user creates a subtask with its `parent_id`, a title and the
  agents
- **THEN** the subtask belongs to `plan`

#### Scenario: A step that is not the current one
- **WHEN** a create names a `parent_step` that the parent is not on
- **THEN** it is refused, and the refusal names the step that the parent is on

#### Scenario: A base in the create
- **WHEN** a create of a subtask has a `base_branch`
- **THEN** it is refused, and the refusal names the field

#### Scenario: An unknown parent
- **WHEN** a create names a `parent_id` that no task has
- **THEN** it is refused as not found

### Requirement: List of tasks with no parent
`GET /v1/tasks?top=true` SHALL list only the tasks with no parent, and
`parent=<id>` only the subtasks of that task.

#### Scenario: The top tasks
- **WHEN** a client lists tasks with `top=true`
- **THEN** only tasks with no parent are listed

#### Scenario: The subtasks of one task
- **GIVEN** a task with two subtasks, one of which has a subtask of its own
- **WHEN** a client lists tasks with `parent` as the id of the first
- **THEN** the list has its two subtasks, and not the one below them
