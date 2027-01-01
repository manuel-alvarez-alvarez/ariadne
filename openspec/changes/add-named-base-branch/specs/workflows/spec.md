# Spec Delta

## ADDED Requirements

### Requirement: Base of the gates
The `committed` gate, the `merged` gate and the gates of a completion with
`no_change` SHALL read the base in effect of the task (`goal-and-task-lifecycle`,
"Base in effect of a goal task", "Base in effect of a task without a goal").

#### Scenario: The committed gate on a named base
- **GIVEN** a named base `feature/search` with commits that `main` lacks, and a
  task branch with no commit of its own
- **WHEN** the agent completes the column
- **THEN** the gate refuses

#### Scenario: The merged gate on a named base
- **GIVEN** a task with the named base `feature/search` and a configured remote
- **WHEN** the merge commit is on `feature/search` of the remote and not on `main`
- **THEN** the gate passes

#### Scenario: A landing on the repository base
- **GIVEN** a task with the named base `feature/search`
- **WHEN** the merge commit is on `main` alone
- **THEN** the gate refuses, and the refusal says to push `HEAD:feature/search`

#### Scenario: Work on the named base
- **GIVEN** a task branch with no commit past its named base
- **WHEN** the agent completes with `no_change`
- **THEN** the gate passes

### Requirement: Base of a landing
The merge agent SHALL land a task on its base in effect, which its briefing gives
as `Base:` (`prompts-and-simplified-technical-english`, "Base in a briefing").

#### Scenario: A named base
- **GIVEN** a task with the named base `feature/search` in a repository on `main`
- **WHEN** the merge agent lands it
- **THEN** `feature/search` has the squash, and `main` is as before

#### Scenario: A primary checkout on another branch
- **GIVEN** a primary checkout on `main`, and a task with the named base
  `feature/search`
- **WHEN** the landing is pushed
- **THEN** the local `feature/search` is fast-forwarded, and the checkout is still
  on `main`

### Requirement: Landing on a base that the remote lacks
Where a remote exists and lacks the base, the merge agent SHALL squash and check
against the local base branch. Its push of `HEAD:<base>` then makes the branch on
the remote.

#### Scenario: The first landing
- **GIVEN** the forge integration off, a remote, and the local base
  `feature/search` that the remote lacks
- **WHEN** the merge agent lands a task
- **THEN** the remote has `feature/search` with the squash, and the `merged` gate
  passes

#### Scenario: The next landing
- **GIVEN** a base that an earlier landing put on the remote
- **WHEN** the next task lands
- **THEN** the merge agent fetches the base from the remote, as for each other one

#### Scenario: A remote that does not answer
- **WHEN** the merge agent cannot read whether the remote has the base
- **THEN** it does not take the remote to lack the base

## MODIFIED Requirements

### Requirement: Fetch before a landing
The merge agent SHALL first fetch the base where a remote exists and has it (see
"Landing on a base that the remote lacks").

#### Scenario: A repository with a remote
- **GIVEN** a remote that has the base
- **WHEN** a landing starts
- **THEN** the agent fetches the base

### Requirement: Base merge after the dependencies
Once every dependency finished, the daemon SHALL merge the base in effect of the
task into the branch of a task that started on its upstream branches
(`goal-and-task-lifecycle`, "Start on the upstream branches"), before the
column's agent gets its briefing.

#### Scenario: An upstream finished
- **GIVEN** a task that started on its upstream branches
- **WHEN** every upstream finishes
- **THEN** the daemon takes the base branch in
- **AND** the agent then gets its briefing

#### Scenario: A named base
- **GIVEN** a stacked task of a goal with the named base `feature/search`
- **WHEN** every upstream finishes
- **THEN** the daemon merges `feature/search` into its branch, and not the base
  branch of the repository
