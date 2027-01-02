# Spec Delta

## RENAMED Requirements

- FROM: `### Requirement: No landing on a task`
- TO: `### Requirement: No landing in a task request`

- FROM: `### Requirement: Events of a goal`
- TO: `### Requirement: Events of a tree`

- FROM: `### Requirement: Title replacement routes`
- TO: `### Requirement: Title replacement route`

- FROM: `### Requirement: Base branch of a goal-less task request`
- TO: `### Requirement: Base branch of a task request`

## ADDED Requirements

### Requirement: Parent of a task in a read
`TaskDto` and `TaskRowDto` SHALL carry `parent_id`, the id of the parent, and
`parent_step`, the fan-out step that the subtask belongs to
(`goal-and-task-lifecycle`, "Parent of a task"). Both are null for a task with
no parent.

#### Scenario: A subtask
- **WHEN** a client reads a subtask of the step `plan`
- **THEN** `parent_id` is the id of its parent, and `parent_step` is `plan`

#### Scenario: A subtask of a parent on another daemon
- **WHEN** a client reads a far subtask on its worker
- **THEN** `parent_id` is the id of the parent on the source

### Requirement: Landing of a task in a read
`TaskDto` and `TaskRowDto` SHALL carry `landing`, which is `merge` or `pr`
(`goal-and-task-lifecycle`, "Landing of a task").

#### Scenario: A task in a repository on pr
- **WHEN** a client reads a task with no parent that was created in a repository
  on `pr`
- **THEN** its `landing` is `pr`

#### Scenario: A subtask of it
- **WHEN** a client reads a subtask of that task
- **THEN** its `landing` is `merge`

### Requirement: Wait of a task in a read
`TaskDto` and `TaskRowDto` SHALL carry `wait`: `approval` while the task waits
for the approval of its step, `subtasks` while it waits for its subtasks, and
null otherwise.

#### Scenario: A passed review
- **WHEN** the agent of a step with the `approved` gate completes it
- **THEN** the `wait` of the task is `approval`, and its `status` is
  `in_progress`

#### Scenario: An approval
- **WHEN** the user approves that step, and the task moves
- **THEN** its `wait` is null

#### Scenario: A passed plan
- **WHEN** the agent of a fan-out step completes it while one subtask is not
  ended
- **THEN** the `wait` of the task is `subtasks`

### Requirement: Members of a parallel step in a read
`TaskDto` and `TaskRowDto` SHALL carry `members`: for a task on a parallel step,
one entry for each member with its `id`, its `title`, its `status` (`running`,
`completed` or `failed`) and its `report`, and an empty list otherwise. A row
leaves out each `report`.

#### Scenario: One member completed
- **GIVEN** a task on a parallel step with two members
- **WHEN** one member completes, and a client reads the task
- **THEN** its entry is `completed` with its report, and the other one is
  `running` with a null report

#### Scenario: A task on another step
- **WHEN** that task moves to the next step
- **THEN** its `members` is empty

### Requirement: Count of the subtasks in a read
`TaskDto` and `TaskRowDto` SHALL carry `subtasks`: one entry for each fan-out
step of the task, with the id of the `step`, `all`, the number of its subtasks,
`done`, those that are `finished` or `cancelled`, and `failed`, those that are
`failed`.

#### Scenario: A task with three subtasks
- **GIVEN** a task with one `finished`, one `failed` and one `in_progress`
  subtask of `plan`
- **WHEN** a client reads the task
- **THEN** `subtasks` has the entry `plan` with `done` 1, `failed` 1 and `all` 3

#### Scenario: A subtask that changes
- **WHEN** the last of them finishes
- **THEN** a `task_updated` event of the parent carries the new counts

#### Scenario: A task with no fan-out step
- **WHEN** a client reads a task on `develop-review-land`
- **THEN** its `subtasks` is empty

### Requirement: Create of a subtask
`POST /v1/tasks` SHALL create a subtask where the request has a `parent_id`,
with an optional `parent_step` and `depends_on` (`goal-and-task-lifecycle`,
"Required fields of a subtask create"). The answer is 201 with its `TaskDto`.

#### Scenario: A subtask with no step named
- **GIVEN** a task on its fan-out step `plan`
- **WHEN** a client sends the create with its `parent_id`, a title and the
  agents
- **THEN** the answer is 201, and the `parent_step` of the new task is `plan`

#### Scenario: A parent on another step
- **WHEN** the parent is not on the step of the create
- **THEN** the answer is 409 with the reason

#### Scenario: A field that the parent gives
- **WHEN** the create has a `workflow`, a `repo_id`, a `base_branch` or an
  `issue_url` beside `parent_id`
- **THEN** the answer is 400 and names the field

#### Scenario: An unknown parent
- **WHEN** no task has the `parent_id`
- **THEN** the answer is 404 and names the id

### Requirement: Issue of a create
`POST /v1/tasks` SHALL take the issue of a task with no parent as `issue_url`,
an optional string, and `TaskDto` gives it back (`issues-and-goals`, "Issue URL
of a task").

#### Scenario: A task from an issue
- **WHEN** a client sends the create with an `issue_url`
- **THEN** the `issue_url` of the new task is that URL

#### Scenario: No issue
- **WHEN** a client reads a task that came from no issue
- **THEN** its `issue_url` is null

### Requirement: Approval route
`POST /v1/tasks/{id}/approve` SHALL approve the step that the task waits on
(`workflows`, "Approval of a step") and answer 200 with its `TaskDto`. The body
MAY have a `note`.

#### Scenario: An approval with no note
- **GIVEN** a task that waits for its approval on `review-spec`
- **WHEN** the user sends the request with an empty body
- **THEN** the answer is 200, and the `step` of the task is `plan`

#### Scenario: A task that does not wait
- **WHEN** the task waits for no approval
- **THEN** the answer is 409 with the reason

#### Scenario: A second gate that no longer holds
- **WHEN** the second gate of the step no longer holds
- **THEN** the answer is 409 with the reason of that gate, and the `wait` is
  still `approval`

### Requirement: Send-back route
`POST /v1/tasks/{id}/send-back` SHALL send back the step that the task waits on
(`workflows`, "Send back of a step") and answer 200 with its `TaskDto`. The body
MUST have a `note` that is not blank.

#### Scenario: A send back
- **GIVEN** a task that waits for its approval on `review-spec`
- **WHEN** the user sends the note `Cover the offline case`
- **THEN** the answer is 200, and the `step` of the task is `specify`

#### Scenario: A blank note
- **WHEN** the `note` is absent or blank
- **THEN** the answer is 400 and names `note`, and the task still waits

#### Scenario: A task that does not wait
- **WHEN** the task waits for no approval
- **THEN** the answer is 409 with the reason

### Requirement: Caller of the approval routes
The approval route and the send-back route SHALL answer 403 to a request of an
agent session, whatever its seat (`workflows`, "Caller of an approval").

#### Scenario: The orchestrator of a task
- **WHEN** the agent of the fan-out step sends an approval of its own task or of
  a subtask
- **THEN** the answer is 403, and the task still waits

### Requirement: Approval routes of a far task
For a far task whose host is not `ready`, the approval route and the send-back
route SHALL answer 409 with the name and the status of the host (`hosts`,
"Approval while the host is away").

#### Scenario: A host that is down
- **WHEN** the user approves a far task while its host is `down`
- **THEN** the answer is 409 and names the host and `down`

#### Scenario: A ready host
- **WHEN** the user approves a far task while its host is `ready`
- **THEN** the answer is the `TaskDto` of the source, with the step that the
  worker moved to

### Requirement: Event of a wait and of a member
Each start and end of a wait, and each end of a member of a parallel step, SHALL
publish `task_updated` with the whole task.

#### Scenario: The start of a wait
- **WHEN** a task starts to wait for its approval
- **THEN** `task_updated` carries `wait` `approval`

#### Scenario: The end of a member
- **WHEN** one member of a parallel step completes
- **THEN** `task_updated` carries `members` with that member `completed`

### Requirement: Events of a subtask
`task_created`, `task_updated` and `task_deleted` SHALL cover a subtask as each
other task, and each one carries its `parent_id`.

#### Scenario: A new subtask
- **WHEN** an orchestrator creates a subtask
- **THEN** `task_created` carries it with its `parent_id`

#### Scenario: A deleted subtask
- **WHEN** a deletion of a task takes its subtasks
- **THEN** one `task_deleted` goes out for each of them

### Requirement: Tree filter
The filter `tree=<id>` of the task list, the session listing, the event listing
and the event stream SHALL keep what belongs to that task or to a subtask of it,
at each depth. `task=<id>` keeps what belongs to that one task.

#### Scenario: A tree of three levels
- **GIVEN** a task with a subtask that has a subtask of its own
- **WHEN** a client lists the sessions with `tree` as the id of the first
- **THEN** the page has the sessions of the three tasks

#### Scenario: One task of it
- **WHEN** a client lists the sessions with `task` as the id of the first
- **THEN** the page has the sessions of that task alone

#### Scenario: Both filters
- **WHEN** a request has `task` and `tree`
- **THEN** the answer is 400 and names both

### Requirement: Filters of the tree in the task list
`top=true` SHALL keep the tasks with no parent, and `parent=<id>` the subtasks
of one task (`goal-and-task-lifecycle`, "List of tasks with no parent").

#### Scenario: The top tasks
- **WHEN** a client reads `GET /v1/tasks?top=true`
- **THEN** no entry has a `parent_id`

#### Scenario: The subtasks of one task
- **WHEN** a client reads `GET /v1/tasks?parent=<id>`
- **THEN** each entry has that `parent_id`

### Requirement: Usage of a task with its subtasks
`TaskDto` and `TaskRowDto` SHALL carry `tree_usage`: the sum of the usage of the
task and of each subtask below it, in the fields of a usage. `usage` stays the
usage of the task itself.

#### Scenario: A parent with two subtasks
- **GIVEN** a task and two subtasks, each with usage
- **WHEN** a client reads the task
- **THEN** `tree_usage` is the sum of the three, and `usage` is its own

#### Scenario: A task with no subtask
- **WHEN** a client reads it
- **THEN** `tree_usage` is equal to the total of its `usage`

#### Scenario: A deep tree
- **WHEN** a subtask of a subtask reports usage
- **THEN** the `tree_usage` of the task at the top counts it once

### Requirement: Options of a repository in the API
`RepositoryDto` SHALL carry `landing` and `specification`, and the requests that
register, clone and edit a repository take both as optional
(`repositories-branches-and-worktrees`, "Setting of the two options").

#### Scenario: A create with no option
- **WHEN** a client registers a repository and names neither
- **THEN** its `landing` is `merge` and its `specification` is `openspec`

#### Scenario: An edit
- **WHEN** a client edits the `landing` to `pr`
- **THEN** the answer and the `repository_updated` event carry `pr`

#### Scenario: A value that is not permitted
- **WHEN** a client sends the `landing` `rebase`
- **THEN** the answer is 400 and names `merge` and `pr`

### Requirement: Specification scope of a skill
The skill routes SHALL take `specification` as one of the scopes of a skill, and
the shipped `openspec` skill has it (`specification-tools`, "Skill of a
specification tool").

#### Scenario: The skill list
- **WHEN** a client reads `GET /v1/skills`
- **THEN** the entry of `openspec` has the scope `specification`

#### Scenario: A skill of the user
- **WHEN** a client creates a skill with the scope `specification`
- **THEN** the daemon accepts it and gives the scope back

### Requirement: Removed routes
No route SHALL live under `/v1/goals`, and no alias or redirect stands for one.

#### Scenario: A call of an old route
- **WHEN** a client sends `GET /v1/goals`, or a request to a path below it
- **THEN** the answer is 404

#### Scenario: The API document
- **WHEN** a client reads the OpenAPI document
- **THEN** it has no path under `/v1/goals`, and no schema of a goal or of a
  plan document

### Requirement: Removed filters
A request with the filter `goal` or `no_goal` SHALL be refused, so that an older
client does not read a list as a narrowed one.

#### Scenario: An older client
- **WHEN** a client sends `GET /v1/tasks?goal=<id>`
- **THEN** the answer is 400 and names `goal`

### Requirement: Events with no task scope
These events SHALL belong to no task, so a stream with the filter `task` or
`tree` carries none of them:

```
ai_permissions_updated
pull_requests_changed
forge_settings_updated
host_updated
ai_gateway_updated, ai_gateway_deleted
issues_changed
explanation_updated    of a pull request
```

#### Scenario: A stream of one task
- **WHEN** a client filters the stream by a task, and one of these events occurs
- **THEN** the stream does not carry it

#### Scenario: A stream with no filter
- **WHEN** a client opens the stream with no filter
- **THEN** it carries each of them

### Requirement: Report of a far task between two releases
A source SHALL read a report of a worker of the release before, which has no
`parent_id`, no `wait`, no `members` and no `landing`, and take each one as
absent (`hosts`, "Work under way between two releases"). A worker SHALL answer a
source of that release with each field that the release reads.

#### Scenario: A report with no new field
- **GIVEN** a far task that runs on a worker of the release before
- **WHEN** the source reads its report
- **THEN** the read succeeds, and the source keeps the parent and the landing
  that it has

#### Scenario: A field that this release does not have
- **WHEN** that report has a field that this release removed
- **THEN** the source ignores it

#### Scenario: An older source
- **GIVEN** a worker that was updated, with a far task of a source of the
  release before
- **WHEN** that source reads the task
- **THEN** its status, step, reason, branch, request and merge commit are in the
  fields that the source knows

### Requirement: Worker sessions in the session listing
A `task` or `tree` filter SHALL also list the worker sessions of each far task
in its scope (`hosts`, "Worker sessions in a list of a task").

#### Scenario: A task with a far subtask
- **WHEN** a client lists the sessions of a far task, or of the tree of a task
  with a far subtask
- **THEN** the page has the worker sessions, ended ones too, with their host

#### Scenario: Pages of local and far rows
- **WHEN** a listing has local rows and far rows
- **THEN** the pages and `total` cover the merged rows

### Requirement: Query fields of the session listing
`SessionPageQuery` SHALL keep `agent`, `dir`, `since`, `until`, `q`, `status`,
`seat`, `task`, `tree`, `pull_request`, `attention`, `all`, `limit` and
`cursor`.

#### Scenario: The agent filter
- **WHEN** a client filters by agent
- **THEN** the page has only the Ariadne work of that agent

#### Scenario: The task filter
- **WHEN** a client filters by `task`
- **THEN** the page has the sessions of that one task

#### Scenario: The tree filter
- **WHEN** a client filters by `tree`
- **THEN** the page has the sessions of that task and of its subtasks

#### Scenario: The seat filter
- **WHEN** a client filters by `seat`
- **THEN** the page has the sessions of that one seat

#### Scenario: The status filter
- **WHEN** a client filters by `status`
- **THEN** the page has the sessions of that one status

#### Scenario: The attention filter
- **WHEN** a client filters by `attention`
- **THEN** the page has only the sessions that wait on somebody

### Requirement: Live trees filter
`live=true` SHALL keep each tree whose task with no parent is `pending`, `ready`
or `in_progress`, with each subtask of it, ended ones too.

#### Scenario: An ended subtask of a live task
- **GIVEN** an `in_progress` task with a `finished` subtask
- **WHEN** a client sends `live=true`
- **THEN** the pages have both

#### Scenario: Work of an ended task
- **GIVEN** a `finished` task with its subtasks
- **WHEN** a client sends `live=true`
- **THEN** no page has one of them

#### Scenario: A failed task with no parent
- **GIVEN** a `failed` task with no parent
- **WHEN** a client sends `live=true`
- **THEN** no page has that task

### Requirement: Steps of a task row
Each task row SHALL carry `steps`, one short entry for each saved step: its
`id`, its `title`, its `form`, its `gates`, the shared `session`, and the id and
the title of each member. It leaves out the description, the skills, the ranks
and the subflow.

#### Scenario: A task with a workflow
- **WHEN** a list has a task on `specification`
- **THEN** its row carries `steps` with five entries, and `review-spec` has the
  gate `approved`

#### Scenario: A subtask
- **WHEN** the list has a subtask
- **THEN** its row carries the steps of the subflow

#### Scenario: A task with no workflow
- **WHEN** the list has a task with no workflow
- **THEN** its `steps` is empty

### Requirement: Attention on an awaited agent
Attention SHALL be raised only on an agent that somebody still waits on: the
agent of a column that the task left, and the orchestrator of an ended task,
raise none.

#### Scenario: A column that the task left
- **WHEN** an event of the agent of a left column asks for attention
- **THEN** no attention is raised

#### Scenario: A passed fan-out step
- **GIVEN** a task that waits for its subtasks
- **WHEN** an event of the agent of its fan-out step asks for attention
- **THEN** the attention is raised, because that agent still answers for the
  subtasks

#### Scenario: An orchestrator of a finished task
- **WHEN** an event of the orchestrator of a finished task asks for attention
- **THEN** no attention is raised

### Requirement: Usage of a task
The usage of each session of a task SHALL roll up to the task, the session of
its orchestrator included.

#### Scenario: Reported usage
- **WHEN** a session of a task reports usage
- **THEN** the task has it

#### Scenario: A task with an orchestrator
- **WHEN** the agent of its fan-out step reports usage
- **THEN** the task has it, and the split by agent names that step

#### Scenario: Many tasks in one batch
- **WHEN** many tasks are read in one batch
- **THEN** each reads what it reads alone

### Requirement: Estimated mark of a backfilled cost
The backfill SHALL set `cost_estimated`.

#### Scenario: A task with past usage
- **WHEN** a task holds past usage
- **THEN** its cost is estimated

#### Scenario: A parent of that task
- **WHEN** a client reads the `tree_usage` of its parent
- **THEN** that cost is estimated too

### Requirement: Removal of events with their subject
An event SHALL go with what it was reported against: a deleted session takes its
events, and a deleted task takes its own.

#### Scenario: A deleted tree
- **WHEN** a task is deleted with its subtasks
- **THEN** no event of its sessions, of its subtasks or of their sessions stays

### Requirement: Events read of a far task
On a source daemon, `session=far~TASK_ID~WORKER_SESSION_ID`, or a `task` that
names a far task with no `session`, SHALL be read from the worker (`hosts`,
"Events of a far session").

#### Scenario: A far session and a far task
- **WHEN** a client reads the events of a far session or a far task
- **THEN** they come from the worker, and keep the scope of the source task

#### Scenario: Events of another task or session
- **WHEN** a far read asks for events of another task or session, or names a
  worker session of another task
- **THEN** the answer is empty

#### Scenario: The tree of a local parent
- **WHEN** a client reads the events of a local task with `tree`, and one of its
  subtasks is far
- **THEN** the answer has the events of this daemon, and no worker is read
  (`hosts`, "Events read of a parent")

#### Scenario: A different or unreachable worker
- **WHEN** a far read names a different worker or an unreachable one
- **THEN** the answer is an error that names it

### Requirement: Task scope of an explanation event
The explanation event of a task SHALL have the scope of that task.

#### Scenario: A stream of the tree of the task
- **WHEN** a client filters the stream by the task, or by the tree that it is in
- **THEN** it gets the event

### Requirement: Fields of a worker draft
The request of a remote draft SHALL have `source_daemon_id`, `workflow` (its
`name` and its ordered `steps`), `landing`, `agents`, `title` and `description`.
It has `parent` (the `id`, the `title` and the `step`) for a subtask alone, and
`issue_url` and `base_branch` only where the task has one. What each one holds
is in `hosts`, "Content of a worker draft" and "Base of a worker draft".

#### Scenario: A draft of a subtask
- **WHEN** a source sends the draft of a subtask
- **THEN** the request carries its parent, its workflow, its landing and its
  agents

#### Scenario: A draft of a task with no parent
- **WHEN** a source sends the draft of a task with no parent
- **THEN** the request has no `parent`

### Requirement: Parent id of a remote task
The `parent_id` of a remote subtask SHALL name the parent on the source.

#### Scenario: A remote subtask
- **WHEN** a client reads a remote subtask on its worker
- **THEN** `parent_id` is the task of the source daemon

### Requirement: Title of the parent of a remote task
`TaskDto` SHALL carry the optional string `parent_title`. On the worker of a
subtask of another daemon it is the title of the parent as the source sent it,
because the worker does not have the parent. It is null for each other task,
whose parent a client reads by its `parent_id`. A client takes an absent field as
null, because a daemon of the release before sends none.

#### Scenario: A remote subtask
- **GIVEN** a draft whose source names the parent "Source parent"
- **WHEN** a client reads the task on its worker
- **THEN** `parent_title` is "Source parent"

#### Scenario: A task with no parent
- **WHEN** a client reads a remote task whose source names no parent
- **THEN** `parent_title` is null

#### Scenario: A subtask of a parent on this daemon
- **WHEN** a client reads a subtask on the daemon that has its parent
- **THEN** `parent_title` is null

### Requirement: No parent on a worker
Reads, transitions, usage, sessions and diffs of a remote subtask SHALL NOT
require its parent on the worker.

#### Scenario: A worker with no parent
- **WHEN** a worker has a remote subtask and no task for its parent
- **THEN** its reads, transitions, usage, sessions and diffs work

### Requirement: Event of a replaced title
A replacement SHALL publish the existing `task_updated` event with the new
title.

#### Scenario: A replaced title
- **WHEN** the title of a task is replaced
- **THEN** `task_updated` carries the new title

#### Scenario: The events of a worker title
- **WHEN** a worker agent replaces a title
- **THEN** its events carry the new title

### Requirement: Event of a task that is deleted
The deletion of a task SHALL publish `task_deleted` with the id of the task, in
the scope of the task and of the tree that it was in.

#### Scenario: A stream of one tree
- **GIVEN** a stream that follows the tree of one task
- **WHEN** a subtask in it is deleted
- **THEN** the stream carries `task_deleted` with the id of the subtask

### Requirement: Repository of a task request
`POST /v1/tasks` with no `parent_id` SHALL take the repository of the task as
`repo_id`, a required string with the id of a registered repository.

#### Scenario: A registered repository
- **WHEN** a client sends the create with the `repo_id` of a registered
  repository
- **THEN** the new task has that repository

#### Scenario: An unknown repository
- **WHEN** the `repo_id` is one that no repository has
- **THEN** the answer is 404 and names the id
- **AND** no task is made

#### Scenario: No repository
- **WHEN** the create has no `repo_id`
- **THEN** the daemon refuses it and names `repo_id`

### Requirement: Base in effect of a task answer
`TaskDto.base_branch` SHALL be the base in effect of the task, and always set.

#### Scenario: A task with a named base
- **GIVEN** a task with no parent and with the named base `feature/search`, in a
  repository on `main`
- **WHEN** a client reads the task
- **THEN** `base_branch` is `feature/search`

#### Scenario: No named base after an edit of the repository
- **GIVEN** a task with no named base in a repository on `main`
- **WHEN** the base branch of the repository changes to `trunk` and a client
  reads the task
- **THEN** `base_branch` is `trunk`

#### Scenario: A subtask
- **GIVEN** a task on the branch `add-search-x1`
- **WHEN** a client reads a subtask of it
- **THEN** `base_branch` is `add-search-x1`

#### Scenario: A task of a pull request operation
- **GIVEN** a review task of a request onto `release/2.1`, in a repository on
  `main`
- **WHEN** a client reads the task
- **THEN** `base_branch` is `main`, and the base of the request is in the
  request

#### Scenario: A row of a task list
- **WHEN** a client reads a page of tasks
- **THEN** no row has `base_branch` (see "Fields of a task row")

#### Scenario: The fields in OpenAPI
- **WHEN** a client reads the OpenAPI document
- **THEN** `TaskDto` requires `base_branch`, and the create request has it as
  optional

### Requirement: Absent base branch in an older answer
A reader SHALL accept a task with no `base_branch`, which an older daemon sends,
and shows no base for it.

#### Scenario: A task of an older host
- **WHEN** the CLI or the app reads a task of that host
- **THEN** the read is no error, and the base of the task is not shown

## MODIFIED Requirements

### Requirement: Session listing
`GET /v1/sessions` SHALL list sessions of tasks and PR reviews.

#### Scenario: A page of sessions
- **WHEN** a client reads `GET /v1/sessions`
- **THEN** the page lists the sessions of tasks and reviews

### Requirement: Fields of a session entry
Each entry of a session page SHALL carry its session fields and the title of its
task or request.

#### Scenario: A session of a task
- **WHEN** the page has a session of a task
- **THEN** its entry carries the title of the task

### Requirement: Filters of the task list
`tree`, `parent`, `top`, `live`, `status` and `origin_task_id` SHALL narrow the
list before it is cut in pages.

#### Scenario: A filtered list
- **WHEN** a client sends one of these filters
- **THEN** each page has only the tasks that pass it

### Requirement: Fields of a task row
Each entry of `tasks` SHALL be a `TaskRowDto`, the short row of a task, with
these fields:

```
id, parent_id, parent_step, title, status, step, wait, members, steps,
subtasks, landing, stalled, running, reason, branch, pr_url, operation,
depends_on, stacked_on, usage, tree_usage, created_at, updated_at,
last_activity_at, host, host_daemon_id, host_unreachable, host_pending,
execution_context
```

#### Scenario: A row of a list
- **WHEN** a client reads a page of tasks
- **THEN** each row holds only what a list shows

#### Scenario: Many tasks
- **WHEN** a client reads a page of many tasks
- **THEN** each row holds the parts of its own task

### Requirement: Execution context of a task row
The `execution_context` of a task row SHALL hold only the execution owner, the
source parent and the source daemon.

#### Scenario: A row of a remote task
- **WHEN** a list has a remote task
- **THEN** its execution context has those three values alone

### Requirement: Removal of unowned sessions
A database migration SHALL delete the sessions with no task, request or seat.

#### Scenario: An upgrade with unowned sessions
- **WHEN** a database with unowned sessions is upgraded
- **THEN** those sessions and the rows that reference them are gone

#### Scenario: A database that kept rows of removed sessions
- **WHEN** a database that already removed the sessions and kept their rows is
  opened
- **THEN** a later migration clears those rows, and the database opens

### Requirement: Data of owned sessions
Task and PR review sessions SHALL keep their data.

#### Scenario: An upgrade with seated sessions
- **WHEN** a database with seated sessions is upgraded
- **THEN** the sessions and their rows stay

### Requirement: Fields of a usage
The `usage` of each session and task, and the `tree_usage` of each task, SHALL
have the fields of this table:

```
| Field                      | What it holds                                    |
| -------------------------- | ------------------------------------------------ |
| `input_tokens`             | every prompt token: fresh, cache read and write  |
| `cached_input_tokens`      | the cache reads, a part of the input             |
| `cache_write_input_tokens` | the cache writes, a part of the input            |
| `output_tokens`            | every token the model wrote, reasoning included  |
| `cost_usd`                 | the cost in USD, or null where no part has one   |
| `cost_estimated`           | true where a part of the cost is a backfilled one |
```

#### Scenario: A usage of a session with cache traffic
- **WHEN** a session reads and writes a cache
- **THEN** `input_tokens` counts the fresh tokens, the reads and the writes

### Requirement: Computed cost of a source
In the cost of a source, fresh input, cache reads, cache writes and output SHALL
each take their own price (`model-prices`). Fresh input is the input less the
two cache counters, so no token is counted two times.

#### Scenario: Each kind of token
- **WHEN** a source has each kind of token
- **THEN** each token is priced one time, at the price of its kind

#### Scenario: A claude request
- **WHEN** a new claude session and its subagent run
- **THEN** each request costs at the price of its own model, and the task has
  the sum

#### Scenario: A codex rollout
- **WHEN** a new codex session runs
- **THEN** it costs at the price of the model that its rollout names

#### Scenario: An antigravity response
- **WHEN** a new antigravity session runs
- **THEN** its responses cost at the price of its model

#### Scenario: A launch of two models
- **WHEN** a launch uses two models
- **THEN** each model takes its own price

#### Scenario: A resumed codex session
- **WHEN** a codex session is resumed
- **THEN** no token of the launch before is priced

### Requirement: Filters of the event listing
The event listing SHALL narrow by `session`, by `task` and by `tree`.

#### Scenario: A session filter
- **WHEN** a client filters by `session`
- **THEN** the page has only the events of that session

### Requirement: Events of a tree
A tree SHALL reach an event through the task of the session that reported it, or
through the task that it was on: an event that nothing reported carries a task
and no session, and is still of the tree of that task.

#### Scenario: An event with no session
- **WHEN** a task and its subtasks have events of their sessions, and one with
  no session
- **THEN** the `tree` filter gives all of them

### Requirement: Execution context of a remote task
A remote task SHALL return `source_daemon_id`, `source_parent`,
`execution_owner`, `workflow`, `revision`, `authorized` and
`authorized_revision` in its context.

#### Scenario: A remote task
- **WHEN** a client reads a remote task
- **THEN** its context has those values, with a null `source_parent` for a task
  with no parent

### Requirement: Range of an unmerged task
Before the merge, the head SHALL be the task branch, and the base the base of
"Base of the comparison of a linked task" in `goal-and-task-lifecycle`.

#### Scenario: An open task
- **WHEN** a client reads a task before its merge
- **THEN** the head is the task branch

### Requirement: Optional title of a creation
`POST /v1/tasks` with no `parent_id` MAY carry a `title`, and a caller SHALL NOT
be required to send one.

#### Scenario: A creation with no title
- **WHEN** a creation has no title or a blank one
- **THEN** the description text gives the title

#### Scenario: The request types in OpenAPI
- **WHEN** a client reads the OpenAPI document
- **THEN** the title of the create is optional, and the title route is there

### Requirement: Title of a creation response
The response of a creation SHALL always have `title`. The rules for a missing
title are in `goal-and-task-lifecycle`.

#### Scenario: A response
- **WHEN** a task is created
- **THEN** the response has a `title`

### Requirement: Title replacement route
`PUT /v1/tasks/{id}/title` SHALL take `{ "title": string }` and return
`TaskDto`.

#### Scenario: A worker agent
- **WHEN** a worker agent replaces the title of its task
- **THEN** the title reaches both daemons and the branch does not change

### Requirement: Callers of a title replacement
Only the live agent of a task with no parent, on its execution daemon, SHALL be
able to call its title route: the orchestrator of the task, or the agent of its
current step. A different caller, or a call for a subtask, gets 403.

#### Scenario: The owning orchestrator
- **WHEN** the live orchestrator of the task replaces the provisional title
- **THEN** the replacement is taken once

#### Scenario: Another caller
- **WHEN** a different caller replaces the title
- **THEN** the answer is 403

### Requirement: Rows behind a session page
Without `q`, `task` and `tree`, the number of rows that the daemon loads for a
page of `GET /v1/sessions` SHALL NOT grow with the number of sessions, tasks and
pull requests that it holds.

#### Scenario: Sessions beyond the page
- **GIVEN** a page of two sessions
- **WHEN** the daemon gets twenty older sessions, with their tasks and requests,
  and a client reads the page again
- **THEN** the page has the same two sessions and a larger `total`, and the
  daemon loads as many rows as before

### Requirement: Base branch of a task request
The body of `POST /v1/tasks` with no `parent_id` SHALL take the named base of
the task as `base_branch`, an optional string, and a null one counts as absent
(`goal-and-task-lifecycle`, "Named base of a task").

#### Scenario: A named base
- **WHEN** a client sends `POST /v1/tasks` with `base_branch` `release/2.1`
- **THEN** the named base of the new task is `release/2.1`

#### Scenario: A null base
- **WHEN** a client sends `POST /v1/tasks` with a null `base_branch`
- **THEN** the new task has no named base

### Requirement: Status of a refused base
A create SHALL answer 400 for a base name that is not valid, and 409 for a base
that cannot be looked up, made or pushed (`repositories-branches-and-worktrees`,
"Check of a named base", "Create with a base that cannot be made").

#### Scenario: A name that is not valid
- **WHEN** a client sends `POST /v1/tasks` with `base_branch` `main~1`
- **THEN** the answer is 400 and names `main~1`

#### Scenario: A refused push
- **WHEN** the remote refuses the push of the new base of a `POST /v1/tasks`
- **THEN** the answer is 409 and names the branch

### Requirement: Doctor report
`doctor` SHALL report the environment that the daemon runs in: its own paths,
every installed and configured agent with what discovery made of it, each agent
that is pinned and not installed (`agent-install`, "Doctor on pinned agents"),
the tools that a session and a published task need (`git`, `gh`, `node` and
`npx`, `specification-tools`, "Node check of doctor"), and a worktree root that
it cannot write.

#### Scenario: A report of the agents
- **WHEN** a user runs `doctor`
- **THEN** every registry agent is reported with what discovery made of it

#### Scenario: A report of the tools and paths
- **WHEN** a user runs `doctor`
- **THEN** it reports the tools and the own paths of the daemon, and leaves the
  paths as they were

#### Scenario: An unwritable worktree root
- **WHEN** the daemon cannot write the worktree root
- **THEN** `doctor` reports it as such

### Requirement: Request URL of a task
`TaskDto.pr_url` SHALL be the request that a column of the task opened, such as
the `land` column of a task whose `landing` is `pr`.

#### Scenario: A task with an opened request
- **WHEN** the `land` column of a task opens a request
- **THEN** `TaskDto.pr_url` is that request

### Requirement: References of remote tasks
Source routes SHALL project new remote tasks through references (`hosts`,
"Protocol of new remote tasks", "Conditions of an authorization", "Failure
request for a failed dependency", "Referenced tasks in source views", "Worker
resolution by daemon ID", "Freshness of references", "No stored agent messages",
"Cancel intent", "Usage of far subtasks").

#### Scenario: A new remote task on the source
- **WHEN** a client reads a new remote task on the source
- **THEN** the source projects it through its reference

### Requirement: Meanings of the task fields
Each field of a task, with its parent, its landing, its wait and its members,
SHALL have the same meaning on a remote task as on a local one.

#### Scenario: A remote task read
- **WHEN** a client reads a remote task that waits for its approval
- **THEN** its fields mean what they mean on a local task
- **AND** its `wait` is `approval`

### Requirement: No landing in a task request
The create and the edit of a task SHALL NOT take a landing: a task takes that of
its repository at its creation (`goal-and-task-lifecycle`, "Landing of a task").
A read of the task gives it (see "Landing of a task in a read").

#### Scenario: The fields in OpenAPI
- **WHEN** a client reads the OpenAPI document
- **THEN** neither the create request nor the edit request of a task has a field
  for a landing

## REMOVED Requirements

### Requirement: Workflow of a goal request
**Reason**: No goal exists. The create of a task takes the workflow.

**Migration**: See `workflows`, "Workflow of a task".

### Requirement: Workflow of a goal answer
**Reason**: No goal exists. The read of a task carries its workflow and its
steps.

**Migration**: See `workflows`, "Saved steps in a task read".

### Requirement: Far sessions in the session listing
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Worker sessions in the session listing".

### Requirement: Fields of the session query
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Query fields of the session listing".

### Requirement: Live tasks filter
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Live trees filter".

### Requirement: Columns of a task row with no goal
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Steps of a task row".

### Requirement: Attention only on an awaited agent
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Attention on an awaited agent".

### Requirement: Usage of a task and a goal
**Reason**: No goal exists. The usage of an orchestrator belongs to its task,
and the sum of a tree is a field of its own.

**Migration**: See "Usage of a task".

### Requirement: Mark of a backfilled cost
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Estimated mark of a backfilled cost".

### Requirement: Batched read of goals
**Reason**: No goal exists. A page of the task list is built from one batched
read.

**Migration**: See "Fields of a task row".

### Requirement: Removal of events
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Removal of events with their subject".

### Requirement: Events of a far task
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Events read of a far task".

### Requirement: Scope of the AI permission event
**Reason**: Seven requirements said the same of seven events. One requirement
now names each event that has no task scope.

**Migration**: See "Events with no task scope".

### Requirement: Scope of the pull request event
**Reason**: One requirement now names each event that has no task scope.

**Migration**: See "Events with no task scope".

### Requirement: Scope of the forge settings event
**Reason**: One requirement now names each event that has no task scope.

**Migration**: See "Events with no task scope".

### Requirement: Scope of the host event
**Reason**: One requirement now names each event that has no task scope.

**Migration**: See "Events with no task scope".

### Requirement: Scope of the AI gateway events
**Reason**: One requirement now names each event that has no task scope.

**Migration**: See "Events with no task scope".

### Requirement: Scope of a pull request explanation event
**Reason**: One requirement now names each event that has no task scope.

**Migration**: See "Events with no task scope".

### Requirement: Scope of the issue event
**Reason**: One requirement now names each event that has no task scope.

**Migration**: See "Events with no task scope".

### Requirement: Scope of a task explanation event
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Task scope of an explanation event".

### Requirement: Event of a plan document
**Reason**: No plan document exists, and `plan_document_updated` goes.

**Migration**: The specification of a task is files on its branch. See
`planning-a-goal`, "Specification by the agent of specify".

### Requirement: Scope of the plan document event in the stream
**Reason**: No plan document exists, and `plan_document_updated` goes.

**Migration**: See "Event of a wait and of a member" for the events of an
approval.

### Requirement: Fields of a remote draft
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Fields of a worker draft".

### Requirement: Goal id of a remote task
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Parent id of a remote task".

### Requirement: No worker goal
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "No parent on a worker".

### Requirement: Event of a title replacement
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Event of a replaced title".

### Requirement: Event of a deleted task
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Event of a task that is deleted".

### Requirement: Repository of a goal request
**Reason**: No goal exists, and no create of a linked goal. The create of a task
takes one repository.

**Migration**: See "Repository of a task request".

### Requirement: Repository of a goal answer
**Reason**: No goal exists. A task names its repository by `repo_id`, and the
repository routes give the record.

**Migration**: Read `GET /v1/repositories/{id}` with the `repo_id` of the task.

### Requirement: Base branch of a goal request
**Reason**: No goal exists. The create of a task takes the named base
(`goal-and-task-lifecycle`, "Named base of a task").

**Migration**: See "Base branch of a task request".

### Requirement: Base branch of a goal answer
**Reason**: No goal exists. Each task gives its base in effect.

**Migration**: See "Base in effect of a task answer".

### Requirement: Base branch of a task answer
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Base in effect of a task answer".

### Requirement: Absent base branch of an older daemon
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Absent base branch in an older answer".
