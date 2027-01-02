# Spec Delta

## ADDED Requirements

### Requirement: Request of a subtask
Where a workflow of the user ends a subtask in a request, `open_pull_request`
SHALL open it onto the branch of the parent, which is the base in effect of the
subtask. The daemon pushes that branch first where the remote lacks it, and it
pushes no commit that the local branch of the parent lacks. No subtask of a
shipped workflow opens a request.

#### Scenario: A parent branch that the remote lacks
- **GIVEN** a subtask on a `request-merged` column, whose parent is on the
  branch `add-search-x1`, which the remote lacks
- **WHEN** the subtask opens its request
- **THEN** the remote has `add-search-x1`, and the request asks to merge into it

#### Scenario: A parent branch that the remote has
- **GIVEN** that subtask, and a remote that has `add-search-x1`
- **WHEN** the subtask opens its request
- **THEN** the daemon pushes nothing to `add-search-x1`

#### Scenario: A subtask of specification
- **GIVEN** a repository whose `landing` is `pr`
- **WHEN** a subtask of `plan` lands
- **THEN** it opens no request: it lands by a squash merge

### Requirement: Request of a task with subtasks
The request of a task with subtasks SHALL have the branch of the task as its
head, with each landed subtask on it, and the base in effect of the task as its
base. The task has one request, and its subtasks add none to it.

#### Scenario: The last landing of a task on specification
- **GIVEN** a task on `specification` whose landing is a request, with three
  landed subtasks, on the branch `add-search-x1`
- **WHEN** the session of `specify` opens the request in `land`
- **THEN** one request asks to merge `add-search-x1` into the base in effect of
  the task
- **AND** its commits hold the specification and the squash of each subtask

## MODIFIED Requirements

### Requirement: Base of a task's request
`open_pull_request` SHALL open the request of a task onto the base in effect of
the task (`goal-and-task-lifecycle`, "Base in effect of a subtask", "Base in
effect of a task with no parent").

#### Scenario: A named base
- **GIVEN** a task with no parent, with the named base `feature/search`, in a
  repository on `main`
- **WHEN** the task opens its request
- **THEN** the request asks to merge into `feature/search`

#### Scenario: No named base
- **GIVEN** a task with no parent and no named base in a repository on `main`
- **WHEN** the task opens its request
- **THEN** the request asks to merge into `main`

### Requirement: Request of the task tools
Each request tool SHALL find the request its task opened through `GET
/v1/pull-requests?task=<id>&role=author`; with none, it says to call
`open_pull_request` first.

#### Scenario: A task with a request
- **WHEN** an agent calls a request tool and its task opened a request
- **THEN** the tool calls the routes of that request

#### Scenario: A task with no request
- **WHEN** an agent calls a request tool and its task opened none
- **THEN** it says to call `open_pull_request` first

#### Scenario: The tool server of a request session
- **WHEN** a request session starts its tool server
- **THEN** the server is told the request and no task of a column

### Requirement: No plain text treatment of forge fields
The plain-text treatment of a task's title
(`prompts-and-simplified-technical-english`, "Plain task text") SHALL never
reach a reviewer or a keeper session: every field here is the forge's own.

```
None of this is the user's or the orchestrator's own text. A keeper carries no
task, and a reviewer's task belongs to the daemon (reviewing-a-request, "Review
task of an ask").
```

#### Scenario: A reviewer's briefing
- **WHEN** the briefing of a reviewer is built
- **THEN** the forge's fields are fenced, not treated as plain text

### Requirement: Work links of many hosts
When rows name their host (`desktop-app`, "Host on a row of a list over all
hosts"), each session link SHALL have its host's icon, and its hint and
accessible name give the host. A row of the cell then has one link for each host
with a session.

#### Scenario: Sessions on two hosts
- **WHEN** two hosts have a session for a request
- **THEN** each link names its host by its dot, its hint and its name
