# Spec Delta

## MODIFIED Requirements

### Requirement: Request formats
Existing request formats SHALL be unchanged, except `POST /v1/goals`, which takes
`repository_id` in place of `repository_ids` (`http-api-event-stream-and-usage`,
"Repository of a goal request").

#### Scenario: An older request
- **WHEN** a client sends it to a route other than `POST /v1/goals`
- **THEN** the daemon accepts it

#### Scenario: An older goal request
- **WHEN** a client sends `POST /v1/goals` with `repository_ids`
- **THEN** the daemon refuses it

### Requirement: Linked goal on the host
`POST /v1/goals` with `linked: { origin_goal_id }` SHALL give the workflow,
title, description and issue URL of the goal, and as `repository_id` the id on
the host of the repository of the task.

#### Scenario: The first far task of a goal
- **WHEN** the daemon sends it
- **THEN** the host gets a linked goal with these fields

#### Scenario: A later far task in another repository
- **GIVEN** an `active` linked goal on the host in the repository `widgets`, and
  an unsent legacy far task from before the upgrade in `gadgets`
- **WHEN** the daemon sends that task
- **THEN** the host has the task in `gadgets`, in the same linked goal

## REMOVED Requirements

### Requirement: Later repository of a linked goal
**Reason**: A linked goal has exactly one repository, so no other one joins it.

**Migration**: A send names the repository of its own task, and an `active`
linked goal accepts it (`goal-and-task-lifecycle`, "Repository of a linked task").
