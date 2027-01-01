# Spec Delta

## ADDED Requirements

### Requirement: Base in a briefing
Each briefing that names the base branch of a goal or of a task SHALL name its
base in effect (`goal-and-task-lifecycle`, "Base in effect of a goal", "Base in
effect of a goal task", "Base in effect of a task without a goal").

#### Scenario: The orchestrator
- **GIVEN** a goal with the named base `feature/search` in a repository on `main`
- **WHEN** its orchestrator is briefed
- **THEN** the line of the repository says `(base branch: feature/search)`

#### Scenario: A column agent
- **GIVEN** a task of that goal
- **WHEN** the agent of a column is briefed
- **THEN** its briefing has the line `Base: feature/search`

#### Scenario: A task with no workflow
- **GIVEN** a task with no workflow and the named base `release/2.1`
- **WHEN** its agent is briefed
- **THEN** its briefing has the line `Base: release/2.1`

#### Scenario: A reviewer or a keeper
- **WHEN** a session that reviews or keeps a request by hand is briefed
- **THEN** its briefing names the base branch of the request, as the forge gives it

## MODIFIED Requirements

### Requirement: Content of a lifecycle briefing
The lifecycle briefing SHALL carry the values of one goal, task or column and
what is true of this moment only: the instructions of the column and the summary
of the column before it (`workflows`), who sent a post, the task that it names
and where to answer it (`posts-to-a-session`).

#### Scenario: A first column briefing
- **WHEN** an agent gets the first briefing of a column
- **THEN** it has a `Column:` line, no `Goal:` line and no `Dependencies:` line,
  and `Previous:` reads `none` where no column came before

#### Scenario: A return
- **WHEN** a task comes back to a column
- **THEN** the text reads `Resume "<task>" at <column>.`, then one of three
  sentences, then `Reason: <reason>`

#### Scenario: A fresh session back in a column
- **WHEN** a new session goes back to a column that was seen before
- **THEN** it gets the full briefing, with the report of the column before it,
  from a move earlier than the return, as `Previous:`, then the return with its
  reason one time

#### Scenario: Repository ids
- **WHEN** the orchestrator of a goal gets its briefing
- **THEN** the briefing shows the path of the one repository, the base of the goal
  (see "Base in a briefing"), and no repository id

#### Scenario: Request briefings
- **WHEN** a review, keeper or explainer briefing renders
- **THEN** it has no `Repo:` line and every placeholder that it names is filled
