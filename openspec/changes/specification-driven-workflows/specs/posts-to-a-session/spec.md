# Spec Delta

## ADDED Requirements

### Requirement: Targets that a post refuses
The daemon SHALL refuse a post to a column that the task does not staff, to a
task of another tree, and to a legacy mirror task. The tree of a task is the
task with no parent above it and each task below that one. Each refusal says
why.

#### Scenario: An unstaffed column
- **WHEN** a sender posts to a column that the task does not staff
- **THEN** the post is refused and says why

#### Scenario: Another tree
- **WHEN** a sender posts to a subtask of a task that is not above the sender
- **THEN** the post is refused and says why

#### Scenario: A sibling
- **WHEN** an agent of a subtask posts to a column of another subtask of the
  same parent
- **THEN** the post is accepted

#### Scenario: A legacy mirror task
- **WHEN** a sender posts to a legacy mirror task
- **THEN** the post is refused and says why

### Requirement: Orchestrator of a post
The address `orchestrator` SHALL be the orchestrator of the task of the post:
the agent of the fan-out step that the task belongs to, in its parent
(`goal-and-task-lifecycle`, "Orchestrator of a subtask"). A task with no parent
has no such address (`mcp-tool-surface`, "Posts of a task with no parent").

#### Scenario: A post of a subtask
- **GIVEN** a subtask of the `plan` step of a task
- **WHEN** its develop agent posts to `orchestrator`
- **THEN** the agent of `plan` of that task gets the post as a turn

#### Scenario: A post of the orchestrator
- **WHEN** the agent of `plan` posts to `develop` with the `task_id` of one of
  its subtasks
- **THEN** the develop agent of that subtask gets the post

## MODIFIED Requirements

### Requirement: Delivery of a source_post frame
The source SHALL put each `source_post` frame into the live orchestrator session
of the task on the source as the next turn.

#### Scenario: A worker agent post
- **WHEN** the source reads a `source_post` frame
- **THEN** it arrives in the orchestrator session as a turn and writes no row

### Requirement: Prompt of a source_post
The prompt of a `source_post` SHALL name the column of the sender, and the id
and the title of the task as the source knows it (`hosts`, "Referenced tasks in
source views").

#### Scenario: A frame
- **WHEN** the source queues it
- **THEN** the prompt names the column, the task id and the title

### Requirement: Frame with no live orchestrator
A frame for an orchestrator with no live session SHALL be dropped, and "Dropped
post notice" tells the sender.

#### Scenario: No orchestrator
- **WHEN** the task on the source has no live orchestrator session
- **THEN** the frame is dropped

### Requirement: Dropped post notice
When the source drops a `source_post` frame because the orchestrator of the task
on the source has no live session, it SHALL send one notice to the worker, at
`POST /v1/remote-tasks/{id}/posts` with `dropped` set to the reason and `body`
set to the dropped body.

#### Scenario: A dropped post
- **WHEN** the source drops a frame for this reason
- **THEN** it sends one notice to the worker

## REMOVED Requirements

### Requirement: Wrong targets of a post
**Reason**: The rule stays, under a title and with scenarios that name no goal:
the tree of a task takes the place of the goal.
**Migration**: See "Targets that a post refuses".
