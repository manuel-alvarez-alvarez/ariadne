# Spec Delta

## MODIFIED Requirements

### Requirement: Conflict of the base merge
A base merge that conflicts SHALL NOT fail the task or move it to another column.
The request column starts, and its agent merges the base in place of the daemon,
before it opens the request. This is the exception to "Base merge after the
dependencies".

#### Scenario: A conflict
- **GIVEN** a stacked task in its request column, with every upstream finished
- **WHEN** the base merge conflicts
- **THEN** the task stays `in_progress` in that column, and its agent starts
- **AND** no column before it runs again

#### Scenario: A request before the merge
- **WHEN** the agent opens the request before it merged the base
- **THEN** the call is refused (`pull-requests`, "Refusal before the base merge")

## ADDED Requirements

### Requirement: Conflict in the briefing of a column
The briefing of a column SHALL name each branch that the daemon could not merge
for it, the commit of that branch and each file in conflict, and ask the agent to
merge them before its other work. Only the first column, for the upstream
branches (`goal-and-task-lifecycle`, "Conflict of the upstream branches"), and the
request column, for the base branch, have such conflicts.

#### Scenario: The base branch at the request column
- **GIVEN** the base branch `main`, which conflicts with the task branch on
  `driver`
- **WHEN** the agent of the request column gets its briefing
- **THEN** the briefing names `main`, its commit and `driver`

#### Scenario: A branch that is gone
- **GIVEN** an upstream that landed after the start, with its branch deleted
- **WHEN** the agent gets its briefing
- **THEN** the briefing still names the branch and the commit to merge

### Requirement: Conflict in a restarted column
An agent that the daemon starts again in its column SHALL get each conflict of the
column that is still open, before its resume.

#### Scenario: A restart after the briefing
- **GIVEN** an agent that got a conflict and has not merged the branch
- **WHEN** the daemon restarts
- **THEN** the agent gets the same conflict again

#### Scenario: A restart before the briefing
- **GIVEN** a task that started with a conflict, and no briefing yet
- **WHEN** the daemon restarts
- **THEN** the briefing names the conflict

### Requirement: End of a merge conflict
A conflict SHALL be open until the task branch holds the commit that the daemon
could not merge. The agent makes no call to end it.

#### Scenario: A merged branch
- **GIVEN** an agent that merged the branch and committed the merge
- **WHEN** the daemon starts the agent again
- **THEN** its resume names no conflict
