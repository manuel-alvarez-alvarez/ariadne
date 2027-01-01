# Spec Delta

## RENAMED Requirements

- FROM: `### Requirement: Branch of an aborted start`
- TO: `### Requirement: Branch of a start in conflict`

## MODIFIED Requirements

### Requirement: Base merge before the request
Before the request of a task on upstream branches opens, the base branch SHALL be
merged into it: by the daemon (`workflows`, "Base merge after the dependencies"),
or by the agent of the request column where that merge conflicts (`workflows`,
"Conflict of the base merge").

#### Scenario: The request column
- **GIVEN** a task on upstream branches whose upstreams finished
- **WHEN** its request column starts
- **THEN** the base is merged in before the request opens

### Requirement: Abort of a conflicting merge
A merge of the daemon that conflicts SHALL be aborted, and the branch in conflict
stays unmerged.

#### Scenario: A conflict
- **GIVEN** upstream branches that conflict
- **WHEN** the daemon merges them
- **THEN** the merge is aborted
- **AND** the worktree is clean

### Requirement: Branch of a start in conflict
The task branch and its worktree SHALL stay when a merge of the start conflicts,
for the agent that resolves the conflict (`goal-and-task-lifecycle`, "Conflict of
the upstream branches").

#### Scenario: A conflict at the start
- **GIVEN** upstream branches that conflict, and a start that cut the task
  branch
- **WHEN** the dependent starts
- **THEN** its agent works on that branch, in that worktree

## ADDED Requirements

### Requirement: Work of an agent at a merge
A merge of the daemon SHALL keep what an agent left in the worktree: an open merge
stays open, and an uncommitted edit stays. A branch that conflicts there is a
conflict as in a clean worktree.

#### Scenario: An open merge
- **GIVEN** a failed task whose agent left a merge open, half resolved
- **WHEN** the task is retried and its upstream branch conflicts
- **THEN** the merge is still open with the same content
- **AND** the agent gets the conflict

#### Scenario: An uncommitted edit
- **GIVEN** a failed task with an uncommitted edit of a file in conflict
- **WHEN** the task is retried
- **THEN** the edit stays
- **AND** the agent gets the conflict
