# Spec Delta

## ADDED Requirements

### Requirement: Repository line of a task
A `Repository:` line between the heading of a task and its Objective section
SHALL be a problem: a goal has one repository, so a task has none to name.

#### Scenario: A line that names the repository of the goal
- **GIVEN** a goal in the repository `widgets`
- **WHEN** a save has `Repository: widgets` below a task heading
- **THEN** that line is a problem

#### Scenario: A line that names another repository
- **GIVEN** a goal in the repository `widgets`, and the registered repository
  `gears`
- **WHEN** a save has `Repository: gears` below a task heading
- **THEN** that line is a problem

#### Scenario: A revision from before the upgrade
- **GIVEN** a revision with a `Repository:` line that had no problem at its save
- **WHEN** the user approves the revision
- **THEN** the daemon refuses the approval and names that line

### Requirement: Repository of a task from a plan
Each task that an approval creates SHALL work in the repository of the goal.

#### Scenario: An approved plan
- **GIVEN** a goal in the repository `widgets` and a plan with two tasks
- **WHEN** the user approves the plan
- **THEN** both tasks work in `widgets`

## MODIFIED Requirements

### Requirement: Title of a plan document
A plan document SHALL have one title of the form `# Plan: <goal title>`. The
document has this outline:

```
# Plan: <goal title>

## Summary
## Decisions

## Task <key>: <title>
Host: <name>
Depends on: <key>, <key>

### Objective
### Criteria
### Interfaces
### Out of scope
### Agents
#### <column>
Model: <agent>:<model>
Effort: <effort>
Skills: <skill>, <skill>
Brief: <text>
```

#### Scenario: A document with a title
- **WHEN** a save has the title `# Plan: Ship the widget`
- **THEN** the title of the plan is `Ship the widget`

#### Scenario: A title with no name
- **WHEN** a save has the title `# Plan:`
- **THEN** the title is a problem

#### Scenario: A title in another form
- **WHEN** a save has the title `# Ship the widget`
- **THEN** the title is a problem

### Requirement: Place of the task fields
The fields of a task, `Host:` and `Depends on:`, SHALL stand between its heading
and its Objective section.

#### Scenario: Fields below the heading of a task
- **WHEN** a save has `Host: build-1` and `Depends on: store` between a task
  heading and its Objective section, and a task with the key `store`
- **THEN** the task has the host `build-1` and depends on the task `store`

#### Scenario: A line that is no field
- **WHEN** a save has the line `Hosts: build-1` between a task heading and its
  Objective section
- **THEN** that line is a problem

### Requirement: Optional task fields
Each field of a task SHALL be optional.

#### Scenario: A task with no fields
- **WHEN** a save has a task with no `Host:` and no `Depends on:`
- **THEN** no absent field is a problem of the format

### Requirement: Free order of the task fields
The daemon SHALL accept the fields of a task in each order.

#### Scenario: Dependencies first
- **WHEN** a save has a task with `Depends on:` before `Host:`
- **THEN** the order of the fields is no problem

## REMOVED Requirements

### Requirement: Name of a repository
**Reason**: A goal has exactly one repository, so a task of its plan names none.

**Migration**: Remove the `Repository:` line of each task and save the document
("Repository line of a task"). Each task works in the repository of the goal
("Repository of a task from a plan").

### Requirement: Repository name that two repositories have
**Reason**: A goal has exactly one repository, so no name stands for two of
them.

**Migration**: Remove the `Repository:` line of each task and save the document
("Repository line of a task"). Each task works in the repository of the goal
("Repository of a task from a plan").

### Requirement: Goal with one repository
**Reason**: Each goal has one repository, so the rule is no special case.

**Migration**: "Repository line of a task" and "Repository of a task from a
plan" replace it.

### Requirement: Goal with more than one repository
**Reason**: No goal has more than one repository.

**Migration**: Plan the work of each repository in a goal of its own.
