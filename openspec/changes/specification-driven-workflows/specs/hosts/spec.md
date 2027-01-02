# Spec Delta

## RENAMED Requirements

- FROM: `### Requirement: Unavailable host for goal-less work`
- TO: `### Requirement: Unavailable host for a task with no parent`

- FROM: `### Requirement: Controls of goal-less tasks`
- TO: `### Requirement: Controls of a far task with no parent`

- FROM: `### Requirement: Retry of a goal-less task`
- TO: `### Requirement: Retry of a far task with no parent`

- FROM: `### Requirement: No goal wake`
- TO: `### Requirement: No wake of another task`

## ADDED Requirements

### Requirement: New fields of a setup answer
Each new field of a setup, inspection or review answer SHALL be additive: no
present field changes its name or its form.

#### Scenario: An older reader
- **WHEN** an older reader reads a setup answer with new fields
- **THEN** the fields that it knows keep their form

### Requirement: Format of the setup requests
The format of each existing setup, inspection and review request SHALL be
unchanged.

#### Scenario: An older request
- **WHEN** a client sends a setup request of an earlier release
- **THEN** the daemon accepts it

### Requirement: CLI and a setup answer with no new field
The CLI SHALL read a setup answer that lacks the new fields.

#### Scenario: An older daemon
- **WHEN** a setup answer of an older daemon has no new field
- **THEN** the CLI reads it

### Requirement: Task tree capability
A worker that takes the saved steps, the landing and the parent of a task (see
"Content of a worker draft") SHALL list `task-tree-v1` in the capabilities of
its protocol (see "Remote task protocol").

#### Scenario: A protocol read
- **WHEN** a client reads the protocol of a worker
- **THEN** it lists `task-tree-v1`

### Requirement: Named host with no task tree support
A create or a move that names a far host SHALL be refused where the host lacks
`task-tree-v1`. The refusal names the host and asks for its update. Nothing is
recorded, and nothing changes.

#### Scenario: A create
- **GIVEN** a host `box` that runs the release before
- **WHEN** a create of a subtask names `box`
- **THEN** it is refused, and the refusal names `box` and its update
- **AND** no subtask is made on either daemon

#### Scenario: A move
- **WHEN** a move takes a task to such a host
- **THEN** it is refused, and the task stays where it is

### Requirement: Draft of a source of an older release
A worker SHALL refuse a new draft that has no landing and no saved steps in the
form of this release (see "Content of a worker draft"), as a source of the
release before sends it. The refusal says to update the source, and the worker
makes no task.

#### Scenario: An older source
- **GIVEN** a worker of this release, and a source of the release before
- **WHEN** the source sends a new draft
- **THEN** the worker refuses it, and the refusal says to update the source
- **AND** the worker holds no task of it

### Requirement: Capabilities kept for an older source
The protocol SHALL still list each capability that a source of the release
before needs to send a draft, `goal-less-tasks-v1` too, so that its create
reaches the refusal that names the right daemon to update (see "Draft of a
source of an older release").

#### Scenario: A create on an older source
- **GIVEN** a source of the release before, which checks `goal-less-tasks-v1`
- **WHEN** a create on it names a worker of this release
- **THEN** the create is refused with the sentence of the worker, and not with a
  request to update the worker

### Requirement: Work under way between two releases
A far task that its worker accepted before either daemon was updated SHALL go on
to its end: its reports, its authorization, its cancel and its retry work as
before while the source and the worker run different releases.

#### Scenario: An updated source
- **GIVEN** a far task that runs on a worker of the release before
- **WHEN** the source is updated
- **THEN** the task is still a far task of the source, and its reports arrive
- **AND** the user can cancel or retry it

#### Scenario: A draft that waits
- **GIVEN** a worker draft that waits for its dependency on a worker of the
  release before
- **WHEN** the source is updated, and then the dependency finishes
- **THEN** the draft is authorized, and it runs on its columns

#### Scenario: An updated worker
- **GIVEN** a far task that runs on a worker, and a source of the release before
- **WHEN** the worker is updated
- **THEN** the task keeps its id, and its reports still reach the source

### Requirement: Content of a worker draft
A draft SHALL carry the title, the description, the agents with their skills,
the workflow name, the landing and the saved steps of the task, as the source
saved them: each gate, each member of a parallel step and each subflow
(`workflows`, "Saved steps of a task"). It names the source by its daemon ID,
and for a subtask its parent by id and title. It names the base as "Base of a
worker draft" says.

#### Scenario: A subtask
- **GIVEN** a subtask of the task `Add search`, with the steps `develop`,
  `review` and `land`
- **WHEN** the source sends its draft
- **THEN** the draft has those three steps with their gates, a squash merge as
  its landing, and `Add search` as the title of the parent

#### Scenario: A task with a fan-out step
- **GIVEN** a task with no parent on `specification`, whose landing is a request
- **WHEN** a create names a far host
- **THEN** its draft has the steps of `specification`, with the subflow of
  `plan`, and a request as its landing

#### Scenario: A workflow that the worker lacks
- **GIVEN** a workflow that the catalog of the worker does not have
- **WHEN** a draft of a task on it arrives
- **THEN** the worker takes it: the steps come from the draft

### Requirement: Steps of a far task
A worker SHALL walk the steps of a far task by the rules of `workflows`, as it
walks those of a task of its own: the gates, the approval, the members of a
parallel step, the failure target and the fan-out.

#### Scenario: A failed review
- **GIVEN** a far subtask on `review`
- **WHEN** its reviewer fails the step
- **THEN** the worker moves it to `develop`, and the source shows it on
  `develop`

#### Scenario: A parallel step
- **GIVEN** a far task on a parallel step with two members
- **WHEN** one member completes
- **THEN** the task stays on that step on both daemons until the second member
  ends

### Requirement: Subtasks of a far task
A subtask of a task that runs on a worker SHALL be a task of that worker: the
worker holds it, starts it and lands it on the branch of its parent there. It
needs no draft and no authorization of the source, and it goes to no other host.

#### Scenario: A plan on a worker
- **GIVEN** a task on `specification` that runs on `box`, on its step `plan`
- **WHEN** the agent of `plan` creates two subtasks and passes the step
- **THEN** both run on `box`, and each is cut from the branch of their parent
  there
- **AND** `plan` ends on `box` when both are `finished` or `cancelled`

#### Scenario: A source that is away
- **GIVEN** that task, and a source that is offline
- **WHEN** the agent of `plan` passes the step
- **THEN** the subtasks start

#### Scenario: A tree of three levels
- **GIVEN** a far subtask whose steps hold a fan-out step
- **WHEN** its agent creates a subtask
- **THEN** that subtask runs on the same worker

### Requirement: Named host under a far task
A create of a subtask of a far task SHALL take no host but the one of its
parent. Each other name is refused, and the refusal names the host of the
parent.

#### Scenario: Another host
- **GIVEN** a task that runs on `box`
- **WHEN** a create of a subtask of it names another host
- **THEN** it is refused, and the refusal names `box`

#### Scenario: No host
- **WHEN** a create of a subtask of it names no host
- **THEN** the subtask runs on `box`

### Requirement: Create of a subtask of a far task at the source
A create of a subtask that the user sends to the source for a far parent SHALL
go to the worker of that parent, which applies the rules of a create
(`goal-and-task-lifecycle`, "Creation of a subtask"). The source refuses it
while that host is not `ready`.

#### Scenario: A user create
- **GIVEN** a far task on `box` that waits for the subtasks of `plan`
- **WHEN** the user creates a subtask for it on the source
- **THEN** the worker makes the subtask, and the source shows it under its
  parent

#### Scenario: A host that is down
- **GIVEN** that task, while `box` is `down`
- **WHEN** the user creates a subtask for it
- **THEN** the create is refused and names `box` with its status, and no subtask
  is made

### Requirement: Subtasks of a far task in source views
The source SHALL show each subtask that a worker made for a far task, with its
stable id, its parent and the host, and keep its last known progress, as for
each other far task (see "Referenced tasks in source views", "Last known
state"). It writes the record when the first report of the subtask arrives.

#### Scenario: A new subtask on the worker
- **GIVEN** a far task on `box`
- **WHEN** its agent creates a subtask there
- **THEN** a client of the source sees the subtask under that task, with the
  host `box`

#### Scenario: A subtask made while the link was down
- **GIVEN** a far task on `box`, and a link that is down
- **WHEN** its agent creates a subtask, and then the link returns
- **THEN** the source shows the subtask

### Requirement: Controls of a subtask of a far task
The user SHALL be able to cancel and retry each subtask of a far task at the
source, through the controls of each other far task (see "Worker resolution by
daemon ID", "Cancel intent").

#### Scenario: A cancel
- **GIVEN** a subtask that a worker made for a far task
- **WHEN** the user cancels it at the source
- **THEN** it is `cancelled` on the worker, and then on the source

#### Scenario: A retry
- **GIVEN** such a subtask that failed
- **WHEN** the user retries it at the source
- **THEN** the worker retries it

### Requirement: Task with a fan-out step and no host
A task that names no host and whose saved steps hold a fan-out step SHALL be
placed on `local`, so that each of its subtasks can go to each eligible host.

#### Scenario: A task on specification
- **GIVEN** two ready hosts with no active task
- **WHEN** a create of a task on `specification` names no host
- **THEN** the task runs on this daemon
- **AND** a subtask of it that names no host can go to either host

#### Scenario: A task with no fan-out step
- **WHEN** a create of a task on `develop-review-land` names no host
- **THEN** the daemon can choose any eligible host

#### Scenario: A model that local lacks
- **GIVEN** a model that `box` alone lists
- **WHEN** a create of a task on `specification` staffs it and names no host
- **THEN** it is refused (see "Create that no host can run"), and the refusal
  says that this task runs on a far host only where the create names one

#### Scenario: A local that is held
- **GIVEN** that `local` is held, and a far host that is free
- **WHEN** a task on `specification` that names no host can start
- **THEN** it waits for `local`, and its reason names the hold

### Requirement: Tree on a named host
A create of a task with a fan-out step that names a far host SHALL put the task
there, and with it each subtask (see "Subtasks of a far task").

#### Scenario: A pinned tree
- **WHEN** a create of a task on `specification` names `box`
- **THEN** the task and each of its subtasks run on `box`

### Requirement: Placement of a subtask
A subtask that names no host, of a parent on this daemon, SHALL be placed when
it can start, as each other task that names no host (see "Time of the
placement", "Eligible host").

#### Scenario: Two subtasks
- **GIVEN** a parent on this daemon that passes `plan`, with two subtasks that
  name no host, and two eligible hosts
- **WHEN** both can start
- **THEN** each host gets one

### Requirement: Wait of a far task
The report of a far task SHALL say what the task waits for: the approval of the
user, its subtasks, or nothing. The source shows that wait.

#### Scenario: An approval
- **GIVEN** a task on `specification` that runs on `box`
- **WHEN** its agent of `review-spec` completes the step
- **THEN** a client of the source sees that the task waits for its approval

### Requirement: Approval of a far task
The approval and the send back of a far task SHALL go from the source to its
worker, as the word of the user, and the worker applies the rules of each
(`workflows`, "Approval of a step", "Send back of a step"). A refusal of the
worker returns with its sentence.

#### Scenario: An approval
- **GIVEN** a far task that waits for its approval on `review-spec`
- **WHEN** the user approves it at the source
- **THEN** the task is on `plan` on the worker, by the actor `user`, and the
  source shows it there

#### Scenario: A send back
- **WHEN** the user sends it back at the source with a note
- **THEN** the task is on `specify` on the worker, and its agent gets the note

#### Scenario: A gate that no longer holds
- **GIVEN** a far task whose second gate no longer holds
- **WHEN** the user approves it at the source
- **THEN** the approval is refused with the reason of that gate, and the task
  still waits

### Requirement: Approval while the host is away
The source SHALL refuse an approval or a send back of a far task while its host
is not `ready`. It names the host and its status, and records nothing for later.

#### Scenario: A down host
- **GIVEN** a far task that waits for its approval, on a host that is `down`
- **WHEN** the user approves it
- **THEN** the approval is refused and names the host
- **AND** the task still waits after the host returns

### Requirement: Attention item of a far approval
The source SHALL raise the item of a far task that waits for its approval
(`needs-attention`, "Item for a task that waits for its approval"), and the
worker SHALL raise none for a task that another daemon owns. So the user has one
item for it.

#### Scenario: One item
- **GIVEN** a far task of this daemon that waits for its approval on `box`
- **WHEN** a client reads the attention lists of both daemons
- **THEN** the list of this daemon has one item for the task, and the list of
  `box` has none

#### Scenario: A host that went away
- **GIVEN** that item
- **WHEN** `box` leaves `ready`
- **THEN** the item stays, as the last known state of the task

### Requirement: Skill that the far host lacks
A create of a far task SHALL be refused where an agent of it holds a skill that
the catalog of the host does not have. The refusal names the skill and the host.
The local catalog does not decide.

#### Scenario: A skill that the host lacks
- **WHEN** a create names `box` and the skill `juggling`, which `box` does not
  have
- **THEN** it is refused, and the refusal names `juggling` and `box`

#### Scenario: A skill that only the host has
- **GIVEN** the skill `juggling`, which `box` has and this daemon does not have
- **WHEN** a create names `box` and that skill
- **THEN** it is accepted

### Requirement: Effort that the far host lacks
A create of a far task SHALL be refused where an agent of it has an effort that
its model does not have on the host. The refusal names the effort, the model and
the host.

#### Scenario: An unknown effort
- **GIVEN** a model that has no effort `max` on `box`
- **WHEN** a create names `box` and that model with the effort `max`
- **THEN** it is refused, and the refusal names the effort, the model and `box`

### Requirement: Effort of a task that was placed
Where a create names no host, the host that the placement chooses SHALL check
the efforts when it gets the task. A host that refuses one is left out, as "Host
that does not take a task" says.

#### Scenario: An effort that one host lacks
- **GIVEN** two far hosts that list a model, of which one lacks the effort
  `high`
- **WHEN** the placement sends a task with that model and effort to that host
- **THEN** the host refuses it, and the task goes to the other one

### Requirement: Unreachable flag of a far task
When the host leaves `ready`, `host_unreachable` of each far task on it SHALL be
true, whatever the status of the task and of its parent.

#### Scenario: A finished parent
- **GIVEN** a far subtask of a `finished` task
- **WHEN** its host leaves `ready`
- **THEN** its `host_unreachable` is true

#### Scenario: A subtask that the worker made
- **GIVEN** a far task with a subtask that its worker made
- **WHEN** the host leaves `ready`
- **THEN** `host_unreachable` of both is true

### Requirement: Draft of a subtask with a named host
A subtask of a parent on this daemon that names a far host SHALL be a draft on
the worker of that host from its creation, before the agent of the fan-out step
passes the step. The draft waits, `pending`, for its authorization (see
"Conditions of an authorization"). A subtask of a far parent needs no draft (see
"Subtasks of a far task").

#### Scenario: A subtask of a plan under way
- **GIVEN** a parent on this daemon whose agent of `plan` works
- **WHEN** that agent creates a subtask on `box`
- **THEN** `box` holds the subtask as a draft, and no agent of it starts

#### Scenario: A lost answer
- **GIVEN** a worker that takes the draft and whose answer is lost
- **WHEN** the create ends
- **THEN** the source keeps the subtask, and its follower of `box` sends the
  same draft again
- **AND** `box` has one task

#### Scenario: A refusal of the worker
- **WHEN** the worker refuses the draft
- **THEN** the create is refused with the sentence of the worker, and the source
  has no such subtask

### Requirement: Worker that a create draft names
The draft of a create SHALL name the daemon ID of the worker that the endpoint
of the host named at the checks of the create (see "Host check before a far task").
Each later send of the draft names the same worker.

#### Scenario: A create
- **GIVEN** a host `box` whose endpoint names the worker `worker-a`
- **WHEN** a create names `box`
- **THEN** the draft names `worker-a`

#### Scenario: A later send
- **GIVEN** a draft that names `worker-a` and whose answer was lost
- **WHEN** the endpoint of `box` leads to `worker-b`
- **THEN** the source sends no draft to `worker-b`, and the far task keeps
  `worker-a` as its owner (see "Replacement of the recorded owner")

### Requirement: Create draft at another worker
A worker that the draft of a create does not name SHALL refuse the draft with
`409` and make no copy. The source then refuses the create, names the host and
the worker that it expected, and has no such task.

#### Scenario: Another worker behind the endpoint
- **GIVEN** a draft of a create that names `worker-a`
- **WHEN** the endpoint leads to `worker-b`, which gets the draft
- **THEN** `worker-b` answers `409` and has no copy
- **AND** the create is refused, and the source has no such task

### Requirement: Create draft that another worker took
Where the answer to the draft of a create names another owner than the worker of
the draft, the source SHALL refuse the create and revoke the copy at the worker
that answered. It tries a failed revoke again (see "Retry of a follower
revoke"). The copy has no authorization, so it never starts.

#### Scenario: A worker that does not check the name
- **GIVEN** a draft of a create that names `worker-a`
- **WHEN** `worker-b` takes the draft and answers as its owner
- **THEN** the create is refused, and the source has no such task
- **AND** the copy on `worker-b` is `cancelled`, and no agent of it started

#### Scenario: A revoke that fails
- **GIVEN** that copy
- **WHEN** the first revoke at `worker-b` fails
- **THEN** the source sends it to `worker-b` again after the far retry delay

### Requirement: Push of the branch of a parent
Before the source authorizes a far subtask, it SHALL push the local branch of
the parent to the forge remote of the repository, `origin` by default, so that
the remote branch holds each commit of the local one. It does so also where the
forge integration of the repository is off, and it never forces the push. A
parent with no branch gets no push.

#### Scenario: The first far subtask
- **GIVEN** a parent on the branch `add-search-x1` with the commits of its
  specification, which the remote lacks
- **WHEN** a far subtask of it can start
- **THEN** the remote has `add-search-x1` at the local tip before the worker
  starts the subtask

#### Scenario: The forge integration off
- **GIVEN** a repository with the forge integration off and a remote
- **WHEN** a far subtask can start
- **THEN** the branch of the parent is pushed all the same

#### Scenario: A local subtask that landed before
- **GIVEN** a subtask that landed on `add-search-x1` on this daemon
- **WHEN** a far subtask that depends on it can start
- **THEN** the worktree of the far subtask holds the squash of the first one

#### Scenario: A parent from a goal
- **GIVEN** a task that the upgrade made from a goal, which has no branch
- **WHEN** a far subtask of it can start
- **THEN** nothing is pushed for it, and the subtask starts at the named base of
  that task, or at the base branch of the repository

#### Scenario: A remote branch that is ahead
- **GIVEN** a remote branch of the parent with the squash of a far subtask that
  the local one lacks
- **WHEN** a second far subtask can start
- **THEN** the source first takes that squash (see "Squash of a far subtask in
  the worktree of its parent"), and then pushes

### Requirement: Failed push for a subtask with a named host
Where the push of the branch of the parent fails, a subtask that names its host
SHALL wait, and its reason names the branch and the words of git. The source
tries again after the far retry delay, and the subtask spends no launch.

#### Scenario: A remote that refuses
- **GIVEN** a subtask pinned to `box`, and a remote that refuses `add-search-x1`
- **WHEN** the subtask can start
- **THEN** it does not start, and its reason names `add-search-x1` with the
  words of git
- **AND** it starts on `box` after a later push succeeds

### Requirement: Failed push for a subtask with no named host
Where the push of the branch of the parent fails while the placement of a
subtask has chosen a far host, each far host SHALL be left out, and the subtask
runs on this daemon.

#### Scenario: A remote that does not answer
- **GIVEN** a subtask that names no host, and a remote that does not answer
- **WHEN** the placement chooses `box`
- **THEN** the subtask runs on this daemon, and `box` holds no copy of it that
  can start

### Requirement: Base of a worker draft
The draft of a subtask SHALL carry the branch of its parent as `base_branch`.
The draft of each other task, and of a subtask whose parent has no branch,
carries the named base in effect, and none where no base is named.

#### Scenario: A subtask
- **GIVEN** a parent on the branch `add-search-x1`, with the named base
  `feature/search`
- **WHEN** the source sends the draft of a subtask
- **THEN** the draft has `base_branch` `add-search-x1`, and not `feature/search`

#### Scenario: A task with no parent
- **GIVEN** a task with no parent, with the named base `release/2.1`
- **WHEN** the source sends its draft
- **THEN** the draft has `base_branch` `release/2.1`

#### Scenario: A subtask of a task from a goal
- **GIVEN** a task that the upgrade made from a goal with the named base
  `feature/search`
- **WHEN** the source sends the draft of a subtask of it
- **THEN** the draft has `base_branch` `feature/search`

#### Scenario: No named base
- **WHEN** the source sends the draft of a task with no parent and no named base
- **THEN** the draft has no `base_branch`

### Requirement: Landing of a far subtask
A subtask that runs on another host than its parent, where the parent has a
branch, SHALL land by a squash that its agent pushes to the branch of the parent
on the remote. The gate of the landing reads that branch as it is fetched there.
The worker holds no branch and no worktree of the parent, so no local branch of
it is a condition on the worker (`workflows`, "Local branch of the parent at a
landing gate").

#### Scenario: A landed subtask
- **GIVEN** a far subtask whose parent is on `add-search-x1` on the source
- **WHEN** its agent pushes the squash to `add-search-x1` and completes `land`
- **THEN** the gate passes on the worker, and the worker reports the subtask
  `finished`
- **AND** the base branch of the repository has no commit of it on the remote

#### Scenario: A squash on the wrong branch
- **GIVEN** that subtask
- **WHEN** its agent pushes the squash to `main` and completes `land`
- **THEN** the gate refuses, and the refusal says to push to `add-search-x1`

#### Scenario: Two far subtasks that land at once
- **GIVEN** two far subtasks of one parent on two hosts
- **WHEN** the second push is refused because the first squash is on the remote
- **THEN** the agent of the second one starts again from the fetch, and the
  remote branch gets both squashes

### Requirement: Landing of a far subtask of a parent with no branch
A far subtask of a parent with no branch SHALL land on the worker as a far task
with no parent does: on its base in effect, by its own landing, a squash merge
or a request.

#### Scenario: A squash merge
- **GIVEN** a far subtask of a task that the upgrade made from a goal with the
  named base `feature/search`, whose landing is a squash merge
- **WHEN** its agent pushes the squash to `feature/search` and completes its
  landing step
- **THEN** the gate passes on the worker, and the worker reports the subtask
  `finished`

#### Scenario: A request
- **GIVEN** a far subtask of a task that the upgrade made from a goal with no
  named base, in a repository on `main`, whose landing is a request
- **WHEN** the request to `main` is merged
- **THEN** the gate passes on the worker, and no squash is pushed to a branch of
  the parent

### Requirement: Squash of a far subtask in the worktree of its parent
When a worker reports a far subtask `finished` whose parent runs on this daemon,
the source SHALL fetch the branch of that parent from the remote and merge it
into the local branch in the worktree of the parent: a fast-forward where one is
possible, and else a merge commit, which the source pushes. A change of the
parent to a file that the merge does not touch stays. A parent with no branch
gets neither, and nor does a far parent (see "Finished subtask of a far
parent").

#### Scenario: A fast-forward
- **GIVEN** a parent on `add-search-x1` with a clean worktree, at the commit
  from which a far subtask started
- **WHEN** the worker reports that subtask `finished`
- **THEN** the local `add-search-x1` is at the tip of the remote one, and the
  worktree has the files of the squash

#### Scenario: A commit that the remote lacks
- **GIVEN** a parent whose agent committed on `add-search-x1` while a far
  subtask ran
- **WHEN** the worker reports that subtask `finished`
- **THEN** the local branch has a merge of both, and the remote branch is at the
  same commit

#### Scenario: An uncommitted change to another file
- **GIVEN** a parent whose worktree has an uncommitted change to `notes.md`
- **WHEN** a far subtask that changed `search.rs` alone is reported `finished`
- **THEN** the local branch has the squash, and `notes.md` has its change, still
  uncommitted

#### Scenario: A parent from a goal
- **GIVEN** a far subtask of a task that the upgrade made from a goal
- **WHEN** the worker reports it `finished`
- **THEN** the subtask is `finished`, and the primary checkout is as before

### Requirement: Finish of a far subtask
A far subtask whose parent runs on this daemon and has a branch SHALL be
`finished` at the source only after the local branch of that parent has its
squash. Until then it stays `in_progress` on its landing step. So no dependent
of it starts and the fan-out step of its parent does not end before that.

#### Scenario: The last subtask
- **GIVEN** a parent that waits for one far subtask
- **WHEN** the worker reports it `finished`, and the merge in the worktree of
  the parent succeeds
- **THEN** the subtask is `finished`, and then the parent is on its next step,
  whose agent sees the files of the squash

#### Scenario: A dependent on this daemon
- **GIVEN** a local subtask that depends on a far one
- **WHEN** the far one is reported `finished`
- **THEN** the local subtask starts only after the branch of the parent has that
  squash, and its worktree holds it

### Requirement: Finished subtask of a far parent
The source SHALL mark a subtask of a far parent `finished` at the report of the
worker, with no fetch, no merge and no push. Its squash is on the branch of the
parent on that worker, where it landed (see "Subtasks of a far task").

#### Scenario: A subtask that the worker made
- **GIVEN** a far parent on `box`, with a subtask that `box` made
- **WHEN** `box` reports the subtask `finished`
- **THEN** the source shows it `finished`, and the source fetched, merged and
  pushed nothing for it

#### Scenario: A remote that does not answer
- **GIVEN** that subtask, and a remote that the source cannot reach
- **WHEN** `box` reports the subtask `finished`
- **THEN** the source shows it `finished`

### Requirement: Blocked merge of a far squash
Where a file of the worktree of the parent blocks the merge, or the merge stops
on a conflict, the source SHALL leave that branch and each file as they were.
The subtask stays `in_progress`, and its reason names the blocking paths. Where
the fetch or the push fails, the reason has the words of git.

#### Scenario: An uncommitted change to the same file
- **GIVEN** a parent whose worktree has an uncommitted change to `search.rs`
- **WHEN** a far subtask that changed `search.rs` is reported `finished`
- **THEN** the subtask is `in_progress`, and its reason names `search.rs`
- **AND** the local branch lacks the squash, and `search.rs` has the change of
  the parent

#### Scenario: A conflict
- **GIVEN** a parent with a commit of its own that conflicts with the squash of
  a far subtask
- **WHEN** the worker reports that subtask `finished`
- **THEN** the merge is undone, no conflict marker is in the worktree, and the
  reason names each path in conflict

### Requirement: News of a blocked merge
The source SHALL tell the orchestrator of the subtask once of a blocked merge,
with the title of the subtask and the paths, at the times at which it tells a
failed subtask (`workflows`, "Failed subtask of a fan-out step").

#### Scenario: One message
- **GIVEN** a parent that waits for its subtasks
- **WHEN** the merge of a far squash is blocked, and each later try is blocked
  too
- **THEN** the agent of `plan` gets one message with the title and the paths

### Requirement: Retry of a blocked merge
The source SHALL try a blocked merge again after the far retry delay, and at the
next pass after a restart, until it succeeds or the subtask is `cancelled`.

#### Scenario: A clear worktree
- **GIVEN** a far subtask whose squash `search.rs` blocks
- **WHEN** the change to `search.rs` is committed or gone
- **THEN** a later try succeeds, and the subtask is `finished`

#### Scenario: A restart
- **GIVEN** that subtask
- **WHEN** the source restarts
- **THEN** the subtask still has its reason, and the source tries again

#### Scenario: A cancel
- **GIVEN** that subtask
- **WHEN** the user cancels it
- **THEN** it is `cancelled` at the source, the source tries no more for it, and
  its squash stays on the remote branch

### Requirement: Worker sessions in a list of a task
A session list that a client narrows to one task, or to one task with its
subtasks, SHALL add the worker sessions of each far task in that scope.

#### Scenario: A parent with a far subtask
- **WHEN** a client lists the sessions of a task with its subtasks, one of which
  is far
- **THEN** the worker sessions of that subtask are in the list

#### Scenario: A far task alone
- **WHEN** a client lists the sessions of a far task
- **THEN** its worker sessions are in the list

### Requirement: Checks before a read of far events
Before it reads far events, the source SHALL check that the task of the request
is the far task, and that the worker is the recorded owner (`execution_owner` is
the recorded worker ID).

#### Scenario: Another task
- **WHEN** the scope of the request does not match the far task
- **THEN** the source does not read from the worker

#### Scenario: Another worker
- **WHEN** another daemon answers at the endpoint
- **THEN** the source reads no events from it

### Requirement: Events read of a parent
A read of the events of a task on this daemon SHALL reach no worker, also where
that task has far subtasks.

#### Scenario: A parent with a far subtask
- **WHEN** a client asks the events of a parent on this daemon
- **THEN** no worker is read

### Requirement: Parent of session control
A session of the source SHALL control a far session only where its own task is
the parent of the far task and it is the orchestrator of it.

#### Scenario: The orchestrator
- **WHEN** the orchestrator of a far subtask switches its session
- **THEN** the worker switches it

#### Scenario: Another task
- **WHEN** a session of another task names that far session
- **THEN** it is refused

### Requirement: Cancellation of a parent with far subtasks
The cancellation of a parent SHALL ask the worker of each far subtask that is
not `finished` or `cancelled` to cancel it, and for a worker that is away the
request waits (see "Cancel intent").

#### Scenario: A far subtask that runs
- **GIVEN** a parent with an `in_progress` subtask on `box`
- **WHEN** the user cancels the parent
- **THEN** `box` is asked to cancel the subtask, and its agents stop there

#### Scenario: A host that is away
- **GIVEN** that parent, while `box` is away
- **WHEN** the user cancels the parent
- **THEN** the parent is `cancelled`, and `box` is asked when it returns

#### Scenario: A far tree
- **GIVEN** a far task with two subtasks on its worker
- **WHEN** the user cancels the far task at the source
- **THEN** the worker cancels the task and both subtasks

### Requirement: End of a fan-out step with far subtasks
A far subtask of a parent on this daemon SHALL count for the end of the fan-out
step of that parent by its status at the source (`workflows`, "End of a fan-out
step"), as "Finish of a far subtask" gives it. The fan-out step of a far parent
ends on its worker (see "Subtasks of a far task").

#### Scenario: A running far subtask
- **GIVEN** a parent that waits for its subtasks
- **WHEN** its local subtasks are `finished` and a far one runs
- **THEN** the parent stays on the fan-out step

### Requirement: Deletion of a parent with far subtasks
The deletion of a parent SHALL delete the copy of each far subtask on its worker
first, as "Deletion of a far task" says. Where the configured host of one is not
`ready`, the deletion is refused and changes nothing (see "Deletion of a far
task while its host is away").

#### Scenario: A finished parent
- **GIVEN** a `finished` parent with a `finished` subtask on `box`
- **WHEN** the user deletes the parent
- **THEN** neither daemon has the subtask, and the source has no parent

#### Scenario: A host that is away
- **GIVEN** that parent, while `box` is not `ready`
- **WHEN** the user deletes the parent
- **THEN** the deletion is refused and names `box`, and both tasks stay

#### Scenario: A far tree
- **WHEN** the user deletes a far task that has subtasks on its worker
- **THEN** the worker and the source have none of them

### Requirement: Usage of far subtasks
The usage of a task with its subtasks SHALL add the cached usage of each far
subtask once.

#### Scenario: A parent with a far subtask
- **WHEN** a client reads the usage of a parent with its subtasks, one of which
  is far
- **THEN** the far usage counts once

### Requirement: Task with no parent on a named host
A create of a task with no parent SHALL accept each ready host that passes the
checks of "Host check before a far task".

#### Scenario: A ready host
- **WHEN** a user creates a task with no parent on a ready host
- **THEN** the worker runs it, and the source shows it

### Requirement: Authorization of a task with no parent
The source SHALL authorize the draft of a task with no parent at its create,
with no further condition.

#### Scenario: A new task
- **WHEN** a user creates a task with no parent on a ready host
- **THEN** the source holds a reference, and the draft is authorized at once

### Requirement: No record of the parent on a worker
A worker SHALL hold the id and the title of the parent of a far subtask with
that subtask, and no task for it.

#### Scenario: A far subtask
- **WHEN** a worker takes the draft of a subtask
- **THEN** its list of tasks has the subtask, and not the parent

### Requirement: Progress of a far task
The source SHALL report the status, the step, the reason, the wait, the state of
each member of a parallel step, the branch, the request URL and the merge commit
of each far task from the cached report of its worker, but for what "Finish of a
far subtask" holds back.

#### Scenario: A step move
- **WHEN** the worker moves a far task
- **THEN** the source shows its status, its step and its reason

#### Scenario: A member that ended
- **GIVEN** a far task on a parallel step
- **WHEN** one member completes
- **THEN** the source shows that member as completed, and the other one as
  running

### Requirement: Placement of a task that names no host
The daemon SHALL choose the host of each task that names none, a subtask or a
task with no parent (but see "Task with a fan-out step and no host", "Subtasks
of a far task").

#### Scenario: Two hosts
- **WHEN** a subtask names no host
- **THEN** it goes to the host with the fewest active tasks per core

#### Scenario: A task with no parent
- **WHEN** a task with no parent and no fan-out step names no host
- **THEN** it is placed too

### Requirement: Capabilities of an eligible far host
A far host MUST also speak the worker protocol of new remote tasks (see "Remote
task protocol"): it is a distinct `remote-tasks-v1` worker with
`source-dependency-controls-v1`, `task-moves-v1` and `task-tree-v1`.

#### Scenario: A host without the protocol
- **WHEN** a host lacks the protocol
- **THEN** it gets no task

#### Scenario: A host of the release before
- **GIVEN** a host that lacks `task-tree-v1`
- **WHEN** the daemon places a task
- **THEN** that host does not get it, and the reason that it gives for the host
  says to update it

### Requirement: Tasks that an orchestrator moves
An orchestrator session SHALL move only a subtask of its own task.

#### Scenario: Another parent
- **WHEN** an orchestrator moves a subtask of another task
- **THEN** it is refused

### Requirement: Branch of the parent before a move
A move of a subtask to a far host SHALL leave its start to the rules of each far
subtask: the source pushes the branch of the parent before it authorizes the
moved draft (see "Push of the branch of a parent").

#### Scenario: A failed local subtask
- **GIVEN** a `failed` subtask on this daemon, whose parent waits for its
  subtasks on a branch that the remote lacks
- **WHEN** the user moves the subtask to `box` and retries it
- **THEN** the remote has the branch of the parent before the subtask starts on
  `box`

### Requirement: End of a move at a refused swap
A swap that a cancel of the task or a deletion of it or of its parent refuses
SHALL end the move too.

#### Scenario: A cancel during the move
- **WHEN** the task is cancelled during the move
- **THEN** the move ends

### Requirement: Draft after a refused swap
A move that ends at a refused swap SHALL give its draft up, and nothing waits on
that refusal.

#### Scenario: A cancel during the move
- **WHEN** the task is cancelled during the move
- **THEN** the draft is given up, and its worker cancels it

### Requirement: Status after a move
On the new host, a subtask SHALL be `pending`, and a task with no parent
`ready`.

#### Scenario: A subtask
- **WHEN** a subtask arrives on the new host
- **THEN** it is `pending`

#### Scenario: A task with no parent
- **WHEN** it arrives
- **THEN** it is `ready`

### Requirement: Order of the workflow push
The push of the workflows SHALL send an included workflow before each workflow
that includes it (`workflows`, "Include entry"), and the deletion of an
including one before that of the included one. So no push is refused for an
include that the host gets later.

#### Scenario: A workflow with an include
- **GIVEN** the new workflows `ship` and `finish`, of which `ship` includes
  `finish`, and a host that has neither
- **WHEN** the full push runs
- **THEN** `finish` arrives first, and both are on the host

#### Scenario: Two deletions
- **WHEN** both are deleted here while the host is away, and then it returns
- **THEN** the host deletes `ship`, and then `finish`

### Requirement: Workflow that the host refuses for its own one
A pushed workflow that the host refuses, because a workflow that only the host
has would then break a rule (`workflows`, "Save of an included workflow"), SHALL
be a failed push with the refusal of the host as its reason.

#### Scenario: A workflow of the host
- **GIVEN** a workflow on `box` alone that includes `develop-review-land` and
  has a step `prepare`
- **WHEN** the push of `develop-review-land` with a new step `prepare` arrives
- **THEN** the problems of `box` have that refusal, and the document on `box` is
  as before

### Requirement: Workflows and options of a host of the release before
To a host that lacks `task-tree-v1`, the source SHALL push no workflow, and a
repository without its `landing`, its `specification` and its default workflow,
which names a workflow that the host can lack. Each other setting goes there as
before.

#### Scenario: A new source and an older host
- **GIVEN** a host of the release before with a matched repository
- **WHEN** the full push runs
- **THEN** the host gets the skills, the description and the permission mode of
  the repository, and each other setting
- **AND** its workflows and the default workflow of its repository stay as they
  were

### Requirement: Problem of a host of the release before
A host that lacks `task-tree-v1` SHALL have one sync problem for the workflows
and the two options, whatever their number: a failed push of the item
`workflows`, whose message says to update Ariadne on that host.

#### Scenario: One problem
- **GIVEN** ten local workflows and a host of the release before
- **WHEN** the full push ends
- **THEN** the host is `failed`, and its problems have one entry for the
  workflows, which says to update it

#### Scenario: After the update
- **GIVEN** that host
- **WHEN** it is updated and is `ready` again
- **THEN** it gets each workflow and the two options, and that problem is gone

### Requirement: Workflow from a source of the release before
Where a worker refuses a workflow document in the old format (`workflows`, "Old
format after the upgrade"), the refusal SHALL also say to update the daemon that
sent it. The document of the worker stays.

#### Scenario: An older source
- **GIVEN** a source of the release before, and a worker of this release
- **WHEN** the source pushes `develop-review-merge` in the text form
- **THEN** the worker refuses it, and the problem that the source shows says to
  update the source
- **AND** each workflow of the worker is as before

## MODIFIED Requirements

### Requirement: Host check before a far task
A create of a task or of a subtask with a `host` other than `local`
(`goal-and-task-lifecycle`, "Far task on a named host") SHALL check the host
before it creates the far task. The checks are those of this capability: the
state, the protocol, the checkout, the skills, the models and the efforts.

#### Scenario: A far create
- **WHEN** a client creates a task with a far host
- **THEN** the daemon checks the host first

#### Scenario: A refused subtask
- **GIVEN** a parent on this daemon
- **WHEN** the agent of its fan-out step creates a subtask on a host that fails
  one check
- **THEN** the create is refused with the reason, and no subtask is made on
  either daemon

### Requirement: Wait before process replacement
The worker SHALL wait for admitted tasks and active turns before it replaces its
process. A task that waits for its subtasks or for its approval runs no agent
(see "Tasks that are not active"), and SHALL NOT hold the drain. Each subtask of
it that runs holds the drain, and so does each active turn.

#### Scenario: A turn in flight
- **WHEN** a turn runs
- **THEN** the worker does not replace its process yet

#### Scenario: A parent with a queued subtask
- **GIVEN** a parent that waits for its subtasks, with one subtask that
  maintenance keeps queued and none that runs
- **WHEN** no turn is active
- **THEN** the drain is ready

#### Scenario: A parent with a running subtask
- **GIVEN** a parent that waits for its subtasks
- **WHEN** maintenance starts while one of its subtasks is `in_progress`
- **THEN** the worker waits for that subtask

#### Scenario: A task at its approval
- **GIVEN** a task that waits on an `approved` gate
- **WHEN** maintenance starts and no turn is active
- **THEN** the drain is ready

### Requirement: Records of legacy mirrors
A legacy mirror is a far task from before the worker draft protocol, which its
host already has. An existing one SHALL retain its local execution records
through the upgrade (`goal-and-task-lifecycle`, "Linked task after the
upgrade").

#### Scenario: A legacy far task
- **WHEN** the daemon is upgraded
- **THEN** its records stay, and it is a subtask of the task that the upgrade
  made from its goal

### Requirement: Task list of legacy far tasks
The source SHALL keep each legacy far task in its own task list.

#### Scenario: A legacy far task
- **WHEN** a client lists the subtasks of its parent
- **THEN** the far task is there

### Requirement: Stored fields of a legacy far task
The store SHALL keep the host of a legacy far task and the id of the task on the
host.

#### Scenario: A sent task
- **WHEN** a legacy far task has gone to its host
- **THEN** the store has these two values

### Requirement: No agent for a far task
The source SHALL never start an agent for a far task.

#### Scenario: A far task
- **WHEN** the scheduler runs
- **THEN** it starts no agent for it here

### Requirement: Event stream of a ready host
For legacy mirrors, the source SHALL follow `GET /v1/events/stream` of each
`ready` host.

#### Scenario: A ready host
- **WHEN** a host with a far task is `ready`
- **THEN** the source follows its event stream

### Requirement: Mirror of a far task
Each `task_updated` of a far task SHALL write its status, step, branch, request
URL and merge commit on the far task. For a far subtask whose parent runs on
this daemon and has a branch, a report of `finished` waits for the squash (see
"Finish of a far subtask").

#### Scenario: A far task that moves on
- **WHEN** the host publishes `task_updated`
- **THEN** the far task here has the same column, branch, request URL, merge
  commit and status

### Requirement: Finished far task
A far task that the host reports `finished` SHALL have merged. A far subtask
whose parent runs on this daemon and has a branch has merged only after that
parent has the squash (see "Finish of a far subtask").

#### Scenario: A finished far task
- **WHEN** the host reports `finished`
- **THEN** the far task here is merged

#### Scenario: A finished far subtask
- **GIVEN** a far subtask whose parent is on the branch `add-search-x1` on this
  daemon
- **WHEN** the host reports it `finished`, and `add-search-x1` lacks its squash
  here
- **THEN** the far task here is not merged yet

#### Scenario: A finished subtask of a far parent
- **GIVEN** a subtask that `box` made for a far task
- **WHEN** `box` reports it `finished`
- **THEN** the far task here is merged

### Requirement: Final far task
A far task whose state is final here SHALL never be written: one that is
`finished` or `cancelled`, and one whose parent is `finished` or `cancelled`
(`goal-and-task-lifecycle`, "Terminal task statuses", "Cancellation of a task
with subtasks"; `workflows`, "End of a fan-out step").

#### Scenario: A cancelled far task
- **WHEN** the host reports another state for it
- **THEN** it stays cancelled, live and on the read after a return

### Requirement: Reopen of the event stream
The source SHALL open a lost event stream again after the far retry delay.

#### Scenario: A dropped stream
- **WHEN** the stream ends
- **THEN** it opens again after the far retry delay

### Requirement: Stream on the next ready
On the next `ready`, the source SHALL open the event stream of the host.

#### Scenario: A host that returns
- **WHEN** the host is `ready` again
- **THEN** the daemon opens its stream

### Requirement: Read of far tasks on the next ready
On the next `ready`, after it opens the stream, the daemon SHALL read again each
far task that went to the host, whatever its state and its parent (`GET
/v1/tasks/{id}` on the host).

#### Scenario: A cancelled far task
- **WHEN** the host returns
- **THEN** the daemon reads also the cancelled far task

### Requirement: Remote task protocol
`GET /v1/remote-tasks/protocol` SHALL explicitly publish `remote-tasks-v1`
support and the durable daemon ID of the worker.

#### Scenario: A remote draft
- **WHEN** a client reads the protocol and makes a draft
- **THEN** the worker has a durable identity and holds no record of the parent

### Requirement: Protocol of new remote tasks
New remote creation and execution SHALL use the worker draft protocol
(`http-api-event-stream-and-usage`), for a subtask and for a task with no
parent.

#### Scenario: A new far task
- **WHEN** a source creates one
- **THEN** the worker holds one task with the same id, and no other record of
  the source

### Requirement: No legacy fallback
No legacy fallback SHALL create duplicate records.

#### Scenario: An incompatible worker
- **WHEN** a create fails
- **THEN** no task is made in another way

### Requirement: Conditions of an authorization
Source authorization of a subtask SHALL require a parent that lets it start
(`goal-and-task-lifecycle`, "Start of a subtask"), completed dependencies on
every host, and the branch of its parent on the remote (see "Push of the branch
of a parent"). A task with no parent has none of these conditions.

#### Scenario: A plan that is not finished
- **WHEN** the agent of the fan-out step of the parent has not passed it, or a
  dependency is not finished
- **THEN** the worker draft is not authorized

#### Scenario: A plan that passes
- **GIVEN** a draft of a subtask with no dependency
- **WHEN** the agent of the fan-out step passes it, and the branch of the parent
  is on the remote
- **THEN** the source authorizes the draft, and its first agent starts on the
  worker

#### Scenario: A parent that left its step
- **GIVEN** a draft that was not authorized
- **WHEN** the parent moves to another step
- **THEN** the source does not authorize it until the parent passes the fan-out
  step again

### Requirement: Named base on the worker
The worker SHALL take the `base_branch` of a draft as the named base of that
work, and never the base branch of its own repository in its place.

#### Scenario: A worker repository on another base
- **GIVEN** a worker whose repository is on `main`, and a draft with the
  `base_branch` `feature/search`
- **WHEN** the task runs there
- **THEN** its branch starts at `feature/search` of the remote
- **AND** its gates, its diff and its request use `feature/search`

#### Scenario: A source of an older release
- **GIVEN** a draft with no `base_branch` that a source of an older release sent
  before the worker was updated
- **WHEN** the task runs
- **THEN** the base in effect of the task is the base branch of the worker's
  repository, as before

#### Scenario: A far subtask
- **GIVEN** a draft of a subtask with the `base_branch` `add-search-x1`, in a
  worker repository on `main`
- **WHEN** the subtask runs there
- **THEN** its branch starts at `add-search-x1` of the remote
- **AND** its gates, its diff and its landing use `add-search-x1`, and `main` is
  as before

### Requirement: No creation of a base on a worker
A worker SHALL make and push no base branch for a draft. The source made a named
base at its own create (`repositories-branches-and-worktrees`, "Absent named
base"), and it pushes the branch of a parent (see "Push of the branch of a
parent").

#### Scenario: A base that the worker lacks
- **GIVEN** a worker checkout with no `feature/search`
- **WHEN** it gets a draft with that `base_branch`
- **THEN** it takes the draft and makes no branch `feature/search`

### Requirement: Fields of a far session row
Each far row SHALL have the `far~` session ID, the task as the source knows it,
and the host of the task.

#### Scenario: A far row
- **WHEN** a client reads it
- **THEN** it has these values

### Requirement: Far events of another scope
A `task` that names another task than that of the session SHALL answer an empty
list.

#### Scenario: Another task
- **WHEN** the query names another task
- **THEN** the answer is empty

### Requirement: Parameters of a far events read
The source SHALL send `after`, `before`, `limit`, `order`, `task` and the worker
`session`, and never the parent of the task: the worker holds no record of it.

#### Scenario: A scoped read
- **WHEN** the source reads far events
- **THEN** its request names no parent

### Requirement: Existing usage
Existing local usage SHALL remain unchanged.

#### Scenario: A local task
- **WHEN** the usage of its parent is read
- **THEN** local usage counts as before

### Requirement: Existing legacy usage
Existing legacy usage SHALL remain unchanged.

#### Scenario: A local task
- **WHEN** the usage of its parent is read
- **THEN** legacy usage counts as before

### Requirement: Unavailable host for a task with no parent
The existing host checks SHALL refuse unavailable hosts and name the cause.

#### Scenario: A down host
- **WHEN** a create of a task with no parent names it
- **THEN** it is refused with the cause

### Requirement: Controls of a far task with no parent
Source cancel SHALL use the existing worker controls.

#### Scenario: A cancel
- **WHEN** the user cancels a far task with no parent
- **THEN** the worker control takes it

### Requirement: Retry of a far task with no parent
Source retry SHALL use the existing worker controls.

#### Scenario: Columns and gates
- **WHEN** a remote task with no parent has columns
- **THEN** they keep their gates and can retry

### Requirement: No wake of another task
The reference of a task with no parent SHALL wake no other task when its cache
refreshes.

#### Scenario: A refresh
- **WHEN** the cache of the reference of a task with no parent refreshes
- **THEN** no other task is reconciled

### Requirement: Supplement about list_hosts
The `orchestration` supplement of the orchestrator seat
(`prompts-and-simplified-technical-english`, "Calls of the orchestration
phases") SHALL tell the orchestrator to call `list_hosts` once, before it staffs
its subtasks.

#### Scenario: The supplement
- **WHEN** an orchestrator reads its skill
- **THEN** it says to call `list_hosts` once

### Requirement: Supplement about host models
The `orchestration` supplement SHALL tell the orchestrator to call `list_models`
once for each ready host.

#### Scenario: Two ready hosts
- **WHEN** the orchestrator staffs its subtasks
- **THEN** its skill says to read each ready host once

### Requirement: Manual of far hosts
The manual at `docs/hosts.md` SHALL tell users how a task sends its subtasks to
other hosts, and how to put a whole task on one host.

#### Scenario: The page
- **WHEN** a user reads `docs/hosts.md`
- **THEN** it explains both

### Requirement: Time of the placement
The daemon SHALL choose the host when the task can start, not when the task is
created: once its parent, where it has one, and its dependencies let the task
start, the scheduler makes the task `ready` and asks for its host.

#### Scenario: Dependencies
- **WHEN** the dependencies of a task finish
- **THEN** then the task gets its host

### Requirement: Pinned task
`local` or a host name SHALL pin the task at its create, with the checks of a
pinned create (see "Host check before a far task", "Task with no parent on a
named host").

#### Scenario: A named host
- **WHEN** a create names a host
- **THEN** the task is pinned to it

### Requirement: Active tasks of a host
The active tasks of a host SHALL be the tasks of this daemon that run there or
are free to start there, pinned or not: `ready`, `in_progress`, or `pending`
with every dependency finished, with no parent or under a parent that lets it
start.

#### Scenario: A pinned ready task
- **WHEN** a pinned task is `ready` on a host
- **THEN** it counts for that host

### Requirement: Tasks that are not active
A task that waits for its dependencies or for the pass of the fan-out step of
its parent SHALL NOT be active, and neither is a task with no host yet. A task
that waits for its approval or for its subtasks runs no agent, and is not active
either.

#### Scenario: A waiting task
- **WHEN** a task waits for dependencies
- **THEN** it does not count on its host

#### Scenario: A parent that waits for its subtasks
- **GIVEN** two hosts with the same cores, and a parent on this daemon that
  waits for two subtasks
- **WHEN** the daemon ranks the hosts
- **THEN** the parent does not count for this daemon

### Requirement: Tasks sent by another daemon
A task that another daemon sent here SHALL NOT be active, and neither is a
subtask that this daemon made for it.

#### Scenario: A worker draft
- **WHEN** another daemon sent a draft here
- **THEN** it does not count

### Requirement: Inputs of a placement
The placement of a task SHALL take the repository, the staffed models, whether
its steps hold a fan-out step, its title provenance, and the hosts to leave out.

#### Scenario: Excluded hosts
- **WHEN** a placement leaves out hosts
- **THEN** none of them is chosen

### Requirement: Other refused moves
The daemon SHALL also refuse with `409` each case of this list:

```
a task that another daemon owns, and a subtask of it
a far task that its worker made for a far parent
a task that has a subtask
a legacy mirror, and the task that runs it on its host
the task of a pull request operation
a task whose cancel waits for its worker
a task that moves already (before the daemon places it or sends a draft)
a move to the host the task is on or to another host name of its worker
a subtask whose parent is finished or cancelled
```

#### Scenario: Another name of the worker
- **WHEN** a move names another host name of the task's worker
- **THEN** the answer is `409`

#### Scenario: A task that moves already
- **WHEN** a move waits and another arrives
- **THEN** the second is refused

#### Scenario: A task with a subtask
- **GIVEN** a `failed` task with one `finished` subtask
- **WHEN** a move of the task arrives
- **THEN** it is refused, and the reason says that the task has a subtask

#### Scenario: A subtask of a far task
- **GIVEN** a subtask that `box` made for a far task
- **WHEN** a move takes the subtask to this daemon
- **THEN** it is refused, and the subtask stays on `box`

### Requirement: Checks of the new host
The new host of a move MUST pass the checks of a pinned create (see "Host check
before a far task", "Task with no parent on a named host").

#### Scenario: A host that cannot take it
- **WHEN** a move names a host that fails a check
- **THEN** the move is refused and nothing changes

### Requirement: Fields that a move keeps
The task SHALL keep its id, title and its provenance, description, branch, named
base, landing, saved steps, agents, dependencies and parent.

#### Scenario: A moved task
- **WHEN** a task moves
- **THEN** these fields are the same

#### Scenario: A named base on each host
- **GIVEN** a task with no parent, with the named base `release/2.1`
- **WHEN** it moves from `local` to a worker, to a second worker and back to
  `local`
- **THEN** its base in effect is `release/2.1` on each of them

#### Scenario: A subtask that comes home
- **GIVEN** a far subtask whose parent is on `add-search-x1` on this daemon
- **WHEN** it moves to this daemon
- **THEN** its parent is the same, and its base in effect is the local
  `add-search-x1`

### Requirement: Workflow push route
A workflow SHALL be pushed the same way as a skill, with the workflow routes.
The push carries the YAML document whole, with its comments.

#### Scenario: A workflow that the host lacks
- **WHEN** the `PUT` of a workflow answers 404
- **THEN** the daemon creates it with a `POST`

#### Scenario: A YAML document
- **GIVEN** a local workflow with a fan-out step and a comment
- **WHEN** it is pushed to a host of this release
- **THEN** a read of the workflow on the host gives the same text

### Requirement: Settings of a matched repository
For each match the daemon SHALL send `PUT /v1/repositories/{id}` with the local
`default_workflow`, `description` (empty for none), `permission_mode`,
`landing`, `specification`, and `base_branch` and `forge.enabled` where they
differ.

#### Scenario: A matched repository
- **WHEN** a match exists
- **THEN** the host repository takes the local settings

#### Scenario: A changed landing
- **GIVEN** a matched repository whose `landing` is `merge` on both hosts
- **WHEN** its `landing` changes to `pr` here
- **THEN** the host repository has the `landing` `pr`
- **AND** each task that the host has keeps its own landing

## REMOVED Requirements

### Requirement: Additive fields
**Reason**: The store holds no goal: its one exception was a field of a goal
answer.
**Migration**: See "New fields of a setup answer".

### Requirement: Request formats
**Reason**: The store holds no goal: its one exception was the create of a goal.
**Migration**: See "Format of the setup requests".

### Requirement: CLI without the new fields
**Reason**: The store holds no goal: its one exception was the answer of a goal.
**Migration**: See "CLI and a setup answer with no new field".

### Requirement: Free legacy far task
**Reason**: The path of linked goals is gone. Each far task uses the worker
draft protocol.
**Migration**: A legacy far task that was not sent is a usual subtask for its
host (`goal-and-task-lifecycle`, "Unsent linked task at the upgrade"). Its start
follows "Conditions of an authorization".

### Requirement: Send of a free far task
**Reason**: The path of linked goals is gone. Each far task uses the worker
draft protocol.
**Migration**: A legacy far task that was not sent is a usual subtask for its
host (`goal-and-task-lifecycle`, "Unsent linked task at the upgrade"). Its start
follows "Conditions of an authorization".

### Requirement: Repeated send
**Reason**: The path of linked goals is gone. Each far task uses the worker
draft protocol.
**Migration**: See "Replay of a lost creation response": the id of the task is
the same on both daemons.

### Requirement: Question before a send
**Reason**: The path of linked goals is gone. Each far task uses the worker
draft protocol. The source and the worker use one id for a task, so the source
asks for no origin task.
**Migration**: See "Reservation before the worker write" and "Replay of a lost
creation response".

### Requirement: Read of a found task
**Reason**: The path of linked goals is gone. Each far task uses the worker
draft protocol. The source and the worker use one id for a task, so the source
asks for no origin task.
**Migration**: See "Reservation before the worker write" and "Replay of a lost
creation response".

### Requirement: Bare list of an older host
**Reason**: The path of linked goals is gone. Each far task uses the worker
draft protocol. The source and the worker use one id for a task, so the source
asks for no origin task.
**Migration**: See "Reservation before the worker write" and "Replay of a lost
creation response".

### Requirement: Record of a found task
**Reason**: The path of linked goals is gone. Each far task uses the worker
draft protocol. The source and the worker use one id for a task, so the source
asks for no origin task.
**Migration**: See "Reservation before the worker write" and "Replay of a lost
creation response".

### Requirement: End of a send at a found task
**Reason**: The path of linked goals is gone. Each far task uses the worker
draft protocol. The source and the worker use one id for a task, so the source
asks for no origin task.
**Migration**: See "Reservation before the worker write" and "Replay of a lost
creation response".

### Requirement: Linked goal on the host
**Reason**: The path of linked goals is gone. Each far task uses the worker
draft protocol.
**Migration**: See "Protocol of new remote tasks" and "Content of a worker
draft".

### Requirement: Model of the linked goal
**Reason**: The path of linked goals is gone. Each far task uses the worker
draft protocol.
**Migration**: See "Protocol of new remote tasks" and "Content of a worker
draft".

### Requirement: One linked goal for each host
**Reason**: The path of linked goals is gone. Each far task uses the worker
draft protocol.
**Migration**: See "Protocol of new remote tasks" and "Content of a worker
draft".

### Requirement: Task in the linked goal
**Reason**: The path of linked goals is gone. Each far task uses the worker
draft protocol.
**Migration**: See "Protocol of new remote tasks" and "Content of a worker
draft".

### Requirement: Record of the task that the host answers
**Reason**: The path of linked goals is gone. Each far task uses the worker
draft protocol.
**Migration**: See "Protocol of new remote tasks" and "Content of a worker
draft".

### Requirement: Ended linked goal
**Reason**: The path of linked goals is gone. Each far task uses the worker
draft protocol.
**Migration**: A linked goal becomes a task of its host at the upgrade
(`goal-and-task-lifecycle`, "Linked goal after the upgrade"), and it takes no
new task from a source.

### Requirement: Unreachable flag
**Reason**: The store holds no goal: its scenario named the status of one.
**Migration**: See "Unreachable flag of a far task".

### Requirement: Draft record of a plan approval
**Reason**: A plan document is gone, and no approval writes a draft.
**Migration**: A subtask with a named host is a draft on its worker at its
creation (see "Draft of a subtask with a named host"), and "Reservation before
the worker write" covers each create.

### Requirement: Named base in a worker draft
**Reason**: The store holds no goal: its scenarios named one.
**Migration**: See "Base of a worker draft".

### Requirement: Named base in the linked goal
**Reason**: The path of linked goals is gone. Each far task uses the worker
draft protocol.
**Migration**: See "Base of a worker draft".

### Requirement: Legacy far task and a host with no named base support
**Reason**: The path of linked goals is gone. Each far task uses the worker
draft protocol.
**Migration**: See "Named host with no named base support" and "Named host with
no task tree support".

### Requirement: Worker sessions in a filtered list
**Reason**: The store holds no goal: a session list has no goal filter.
**Migration**: See "Worker sessions in a list of a task".

### Requirement: Scope checks of far events
**Reason**: The store holds no goal: the scope of a far event is its task.
**Migration**: See "Checks before a read of far events".

### Requirement: Goal read of events
**Reason**: The store holds no goal: an events read has no goal scope.
**Migration**: See "Events read of a parent".

### Requirement: Source goal of session control
**Reason**: The store holds no goal: the parent of a task is the scope of its
orchestrator.
**Migration**: See "Parent of session control".

### Requirement: Goal cancellation
**Reason**: The store holds no goal: a parent stands where a goal stood.
**Migration**: See "Cancellation of a parent with far subtasks".

### Requirement: Goal completion
**Reason**: The store holds no goal: a fan-out step stands where the completion
of a goal stood.
**Migration**: See "End of a fan-out step with far subtasks".

### Requirement: Source deletion
**Reason**: The store holds no goal: a parent stands where a goal stood, and no
deletion takes a task under way.
**Migration**: See "Deletion of a parent with far subtasks".

### Requirement: Usage of referenced tasks
**Reason**: The store holds no goal: the usage of a parent stands where that of
a goal stood.
**Migration**: See "Usage of far subtasks".

### Requirement: Goal-less create on a host
**Reason**: The store holds no goal: each create of a user makes a task with no
parent.
**Migration**: See "Task with no parent on a named host".

### Requirement: Authorization of goal-less work
**Reason**: The store holds no goal: no task waits for the planning of one.
**Migration**: See "Reservation before the worker write" and "Authorization of a
task with no parent".

### Requirement: Authorization of a goal-less draft
**Reason**: The store holds no goal: no task waits for the planning of one.
**Migration**: See "Authorization of a task with no parent".

### Requirement: No source goal on the worker
**Reason**: The store holds no goal: a parent stands where a goal stood.
**Migration**: See "No record of the parent on a worker".

### Requirement: Goal-less capability
**Reason**: The store holds no goal: each worker of this release takes a task
with no parent.
**Migration**: See "Task tree capability" and "Capabilities kept for an older
source".

### Requirement: Source fields of goal-less requests
**Reason**: The store holds no goal: a draft names a source and a parent.
**Migration**: See "Content of a worker draft".

### Requirement: Progress of goal-less references
**Reason**: The store holds no goal: each far task reports in one way.
**Migration**: See "Progress of a far task".

### Requirement: Rules of goal tasks
**Reason**: The store holds no goal: a subtask stands where a task of a goal
stood.
**Migration**: See "Steps of a far task" and "Conditions of an authorization".

### Requirement: Placement of a task with no host
**Reason**: The store holds no goal: a subtask stands where a task of a goal
stood.
**Migration**: See "Placement of a task that names no host".

### Requirement: Task with an origin task
**Reason**: The path of linked goals is gone. Each far task uses the worker
draft protocol.
**Migration**: See "Subtasks of a far task": a daemon places no task that it
runs for another daemon.

### Requirement: Protocol of an eligible far host
**Reason**: The store holds no goal: its scenario named a task of one.
**Migration**: See "Capabilities of an eligible far host".

### Requirement: Goal of an orchestrator move
**Reason**: The store holds no goal: an orchestrator has the subtasks of its own
task.
**Migration**: See "Tasks that an orchestrator moves".

### Requirement: Refused swap
**Reason**: The store holds no goal: a deleted task ends a move too.
**Migration**: See "End of a move at a refused swap".

### Requirement: Draft of a refused swap
**Reason**: The store holds no goal: a deleted task ends a move too.
**Migration**: See "Draft after a refused swap".

### Requirement: Status on the new host
**Reason**: The store holds no goal: its scenarios named a task of one.
**Migration**: See "Status after a move".
