# Spec Delta

## RENAMED Requirements

- FROM: `### Requirement: Reason of an upstream conflict`
- TO: `### Requirement: Briefing of an upstream conflict`

## MODIFIED Requirements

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

## ADDED Requirements

### Requirement: Dependents of a task in conflict
A merge conflict on the branch of a task SHALL NOT fail a task that depends on it.

#### Scenario: A chain of three tasks
- **GIVEN** a task that waits on a stacked task
- **WHEN** the stacked task starts with a conflict
- **THEN** the waiting task stays `pending`

## REMOVED Requirements

### Requirement: Notice of an upstream conflict
**Reason**: an upstream conflict no longer fails the task, so there is no failure
to tell the orchestrator.
**Migration**: none. The agent of the first column gets the conflict (see
"Briefing of an upstream conflict").
