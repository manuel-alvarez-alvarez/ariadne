# Spec Delta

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
- **THEN** the briefing shows the path and the base branch of the one repository,
  and no repository id

#### Scenario: Request briefings
- **WHEN** a review, keeper or explainer briefing renders
- **THEN** it has no `Repo:` line and every placeholder that it names is filled
