# Spec Delta

## ADDED Requirements

### Requirement: Posts of a task with no parent
`post_to_session` SHALL refuse an orchestrator recipient for an agent of a task
with no parent, which has no orchestrator (`posts-to-a-session`, "Orchestrator
of a post"). The refusal says that the task has no orchestrator.

#### Scenario: A post to an orchestrator
- **WHEN** the agent of `validate` of a task with no parent posts to
  `orchestrator`
- **THEN** it is refused, and the refusal says that the task has no orchestrator

#### Scenario: A post of a subtask
- **WHEN** an agent of a subtask posts to `orchestrator`
- **THEN** the agent of the fan-out step of its parent gets the post

### Requirement: create_task creates a subtask
MCP `create_task` SHALL create a subtask of the task of the calling
orchestrator, for its fan-out step, and nothing else (`goal-and-task-lifecycle`,
"Creation of a subtask"). It takes no parent and no workflow: the session gives
the first, and the subflow of the step gives the steps.

#### Scenario: A create
- **WHEN** the orchestrator of a task on its `plan` step calls `create_task`
- **THEN** the new task is a subtask of that task, for `plan`

#### Scenario: A parent that is on another step
- **GIVEN** a task that went back from `plan` to `review-spec`
- **WHEN** the agent of `plan` calls `create_task`
- **THEN** it is refused, and the refusal names the step that the task is on

### Requirement: Steps of a task in get_task
`get_task` SHALL read the steps of a task from the task itself (`workflows`,
"Saved steps of a task"): the subflow of its fan-out step for a subtask, and its
own saved steps for a task with no parent. No read of another record is needed
for them.

#### Scenario: A subtask
- **WHEN** an agent of a subtask of `plan` calls `get_task`
- **THEN** the steps are `develop`, `review` and `land`

#### Scenario: A task with no parent
- **WHEN** the agent of `validate` calls `get_task`
- **THEN** the steps are the five steps of `specification`

## MODIFIED Requirements

### Requirement: Identity from the environment
The server SHALL read its identity from the environment: session, seat and, for
a task session, the task and its column.

#### Scenario: Every launch
- **WHEN** a session is launched
- **THEN** its server carries the session context

#### Scenario: An orchestrator
- **WHEN** the session of the agent of a fan-out step is launched
- **THEN** its server has the `orchestrator` seat, the task and the column of
  that step

### Requirement: Request sessions
A review session (`reviewing-a-request`) or a keeper session
(`babysitting-a-request-by-hand`) SHALL carry `ARIADNE_PULL_REQUEST_ID` in place
of a task, and tools act on that request.

#### Scenario: A review session
- **WHEN** a review session starts
- **THEN** its MCP server is told the request

### Requirement: No id in the header
The header of the instructions SHALL name no session, task, column or pull
request id.

#### Scenario: The header
- **WHEN** the header is read
- **THEN** it names the seat and no id

### Requirement: Questions of the orchestrator
The orchestrator SHALL be told to ask the user only when a subtask cannot go on
without an answer of the user (`planning-a-goal`, "Question of the
orchestrator"). The user answers in the console.

#### Scenario: A question of the orchestrator
- **WHEN** the session rules of the orchestrator are read
- **THEN** they say to ask the user only when a subtask cannot go on

### Requirement: Questions of a column agent
The agent of a column SHALL work alone, and ask the user only where its skill
says to ask, or where the task cannot go on without the answer.

#### Scenario: A column agent
- **WHEN** a column agent is told of questions
- **THEN** it is told to work alone, and to ask only where its skill says or
  where the task cannot go on

#### Scenario: The agent of specify
- **WHEN** the agent of `specify` follows `spec-writing`, which says to ask each
  open point
- **THEN** its session rules permit those questions

### Requirement: Question tool of the orchestrator
The orchestrator, and an agent whose skill says to ask the user, SHALL be told
to ask every question with that tool and never to ask a question in its turn
text where the client has the tool.

#### Scenario: The orchestrator
- **WHEN** the instructions of the orchestrator are read
- **THEN** they say to ask with the question tool, and not in turn text

### Requirement: Tools of the orchestrator seat
The orchestrator seat SHALL list these tools, `post_to_session` among them
(`posts-to-a-session`):

```
get_task, create_task, update_task, list_models, list_hosts, list_skills,
list_tasks, retry_task, cancel_task, move_task, switch_session, complete_step,
fail_step, post_to_session
```

#### Scenario: The orchestrator listing
- **WHEN** the orchestrator lists its tools
- **THEN** `switch_session` and `list_hosts` are offered to it alone

#### Scenario: The post tool
- **WHEN** the orchestrator lists its tools
- **THEN** it has `post_to_session`

#### Scenario: The step calls
- **WHEN** the orchestrator lists its tools
- **THEN** it has `complete_step` and `fail_step`, and no `fail_task`

#### Scenario: The removed tools
- **WHEN** the orchestrator lists its tools
- **THEN** it has no `read_plan`, no `write_plan` and no `complete_goal`

### Requirement: Staffing of create_task
`create_task` SHALL staff the subtask with `agents`, one per step of the subflow
of the fan-out step and none for a step with `session:` (`workflows`, "No agent
for a session column").

#### Scenario: A workflow task
- **WHEN** a subtask is created for the `plan` step of `specification`
- **THEN** it has one agent for `develop` and one for `review`, and none for
  `land`

### Requirement: Supervision tools
The orchestrator SHALL supervise its subtasks, before and after the pass of its
step (`planning-a-goal`), with `list_tasks`, `retry_task`, `cancel_task`,
`move_task` and `switch_session`.

#### Scenario: A plan under way
- **WHEN** the subtasks of a task run
- **THEN** the orchestrator has these five tools

#### Scenario: The tasks of list_tasks
- **WHEN** the orchestrator calls `list_tasks`
- **THEN** it gets the subtasks of its own task, and no other task

### Requirement: Tools of the pull request reviewer seat
A session with `ARIADNE_PULL_REQUEST_ID` set and seat `reviewer`
(`reviewing-a-request`) SHALL list these tools:

```
get_pull_request, get_diff, list_comments, get_comment, reply_comment,
escalate_comment, submit_review, resolve_thread
```

#### Scenario: A review session
- **WHEN** a review session has a task in its environment
- **THEN** the seat still decides its tools and gives it no task tool

#### Scenario: The reviewer listing
- **WHEN** the pull request reviewer seat lists its tools
- **THEN** it has its eleven tools and no task or message tool

### Requirement: No task or message tool of the keeper
The keeper seat SHALL have no task tool and no message tool, the same as the
reviewer: it has no task or staffed agent to write to, and the user reaches it
through its console.

#### Scenario: The listing
- **WHEN** the keeper lists its tools
- **THEN** it has no task or message tool

### Requirement: Skill with no document
`list_skills` SHALL leave out a skill with no document, shipped, written, or
blank space only: the row of a dropped skill stays for the old staffing that
still names it (`skills-and-staffed-agents`, "Staffing of an ended task on a
dropped skill") and reads as empty, and the catalog never offers it as a fresh
choice.

#### Scenario: An empty document
- **WHEN** a skill has no document or one of blank space only
- **THEN** it is not listed

### Requirement: Short write acknowledgement
A write SHALL answer a short acknowledgement, not the full task.

#### Scenario: A write
- **WHEN** a tool writes
- **THEN** it answers its short acknowledgement

### Requirement: Input of set_title
`set_title` SHALL take a `title` and infer the task ID from the session.

#### Scenario: A title
- **WHEN** an owning seat sets a title
- **THEN** the title goes to the subject of the session

### Requirement: Columns of a remote task
`get_task` of a remote task SHALL read its saved workflow columns from the task
context (`http-api-event-stream-and-usage`), and requires no read of its parent.

#### Scenario: A remote task
- **WHEN** a remote task is read
- **THEN** its saved steps are `steps`, with no fetch of the parent

### Requirement: Host of create_task
`create_task` SHALL take an optional `host`: `local` or the `name` of a `ready`
host. An orchestrator whose own task is a far one gives none: each subtask runs
where its parent runs (`hosts`, "Named host under a far task").

#### Scenario: The schema
- **WHEN** `create_task` is read
- **THEN** it offers `host`

#### Scenario: An orchestrator on a worker
- **GIVEN** a task that runs on `box` for another daemon
- **WHEN** its orchestrator calls `create_task` with the name of another host
- **THEN** it gets the refusal of the daemon, and no subtask is made

### Requirement: No host given
A call with no `host` SHALL send none, so the daemon places the task when it can
start, and the answer gives no host name until then. The placement follows these
rules:

```
hosts, "Placement of a task that names no host", "Eligible host", "Ranking of eligible
  hosts", "Active tasks of a host", "Create that no host can run", "Host pending
  flag", "Inputs of a placement"
```

#### Scenario: No host
- **WHEN** no host is given
- **THEN** none is sent

### Requirement: Refusal of a named host
The daemon SHALL refuse a named host that cannot run the task (`hosts`, "Host
check before a far task", "Skill that the far host lacks", "Model that the far
host does not list", "Effort that the far host lacks").

#### Scenario: A host that cannot run the task
- **WHEN** the named host cannot run it
- **THEN** the create is refused

### Requirement: Tools on remote tasks
Existing source MCP task tools SHALL also operate through references for new remote
tasks, by these rules:

```
hosts, "Protocol of new remote tasks", "Conditions of an authorization",
  "Failure request for a failed dependency", "Referenced tasks in source views",
  "Worker resolution by daemon ID", "Freshness of references", "No stored agent
  messages", "Cancel intent", "Usage of far subtasks"
```

#### Scenario: A source tool
- **WHEN** the source uses a task tool on a remote task
- **THEN** it works through the reference

### Requirement: Compact results
Every tool result SHALL be compact JSON on one line.

#### Scenario: A result
- **WHEN** a tool answers
- **THEN** the JSON is one compact line

#### Scenario: A read of a task
- **WHEN** `get_task` answers
- **THEN** it has `steps` and no `usage`, `created_at` or `updated_at`

### Requirement: Result fields of reads
`get_task`, `list_tasks`, `get_pull_request` and `list_comments` SHALL name the
fields of their result.

#### Scenario: list_tasks
- **WHEN** the description of `list_tasks` is read
- **THEN** it says "as a summary"

#### Scenario: A task list
- **WHEN** `list_tasks` answers
- **THEN** it reads every page of `GET /v1/tasks?parent=<task id>` with the id
  of its own task, then each subtask on `GET /v1/tasks/{id}`, and returns
  `steps`, the subflow of its step, once and the subtasks, oldest first, each
  with `id`, `title`, `status`, `step`, `depends_on`, `branch`, `pr_url`,
  `reason`, `stalled` and `agents`, with each agent as `get_task` gives it

#### Scenario: Fields a task list leaves out
- **WHEN** `list_tasks` answers
- **THEN** it holds no `description`, `usage`, timestamps or steps of each
  subtask

## REMOVED Requirements

### Requirement: Plan document tools
**Reason**: No plan document exists, so no tool reads or writes one.
**Migration**: The orchestrator reads the specification on the branch of its
task, and it creates the subtasks with `create_task` (`planning-a-goal`,
"Subtasks from the work list"). See "Tools of the orchestrator seat".

### Requirement: Answer of write_plan
**Reason**: No plan document exists, so no tool reads or writes one.
**Migration**: The orchestrator reads the specification on the branch of its
task, and it creates the subtasks with `create_task` (`planning-a-goal`,
"Subtasks from the work list"). See "Tools of the orchestrator seat".

### Requirement: Answer of read_plan
**Reason**: No plan document exists, so no tool reads or writes one.
**Migration**: The orchestrator reads the specification on the branch of its
task, and it creates the subtasks with `create_task` (`planning-a-goal`,
"Subtasks from the work list"). See "Tools of the orchestrator seat".

### Requirement: Empty values of the plan answers
**Reason**: No plan document exists, so no tool reads or writes one.
**Migration**: The orchestrator reads the specification on the branch of its
task, and it creates the subtasks with `create_task` (`planning-a-goal`,
"Subtasks from the work list"). See "Tools of the orchestrator seat".

### Requirement: Answer of complete_goal
**Reason**: No goal exists, and no tool ends a task: the daemon ends a fan-out
step when each subtask is `finished` or `cancelled`.
**Migration**: The orchestrator passes its step with `complete_step`
(`workflows`, "Pass of a fan-out step", "End of a fan-out step").

### Requirement: Start without a goal ID
**Reason**: No goal exists, so each task is a task with no goal. The rule for a
goal-less task is the rule for each task.
**Migration**: See "Identity from the environment".

### Requirement: Columns of a goal-less task
**Reason**: No goal exists, so each task is a task with no goal. The rule for a
goal-less task is the rule for each task.
**Migration**: See "Steps of a task in get_task", and `workflows`, "Saved steps
of a task".

### Requirement: Step tools of a goal-less task
**Reason**: No goal exists, so each task is a task with no goal. The rule for a
goal-less task is the rule for each task.
**Migration**: The step tools have their gates and permissions for each task
(`workflows`).

### Requirement: Columns of local and legacy tasks
**Reason**: No goal holds columns. Each task has its saved steps, and a subtask
has the subflow that its parent saved.
**Migration**: See "Steps of a task in get_task", and `goal-and-task-lifecycle`,
"Steps of a subtask".

### Requirement: Posts of a goal-less task
**Reason**: The rule stays, under a title and with a scenario that name no goal.
**Migration**: See "Posts of a task with no parent".

### Requirement: create_task needs a goal
**Reason**: No goal exists. `create_task` creates a subtask of the task of the
orchestrator.
**Migration**: See "create_task creates a subtask".

### Requirement: Linked goals
**Reason**: The path of linked goals is gone. Each far task uses the worker
draft protocol.
**Migration**: See `goal-and-task-lifecycle`, "Linked goal after the upgrade".

### Requirement: Held tasks of a mirror
**Reason**: A legacy far task that was not sent is a usual subtask after the
upgrade.
**Migration**: See "Tools on remote tasks".
