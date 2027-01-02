# Spec Delta

## MODIFIED Requirements

### Requirement: Keeper seat
The session SHALL sit on the request alone, on a new seat, `keeper`. It is the
session of the one agent of a babysit operation's task (see "Babysit task of an
ask"), so it carries that task and agent, the same as a reviewer session does
(`reviewing-a-request`, "Session of a review task").

#### Scenario: A new keeper
- **WHEN** a keeper session starts
- **THEN** its seat is `keeper`, and it carries the task and agent

#### Scenario: The five seats
- **WHEN** the seats are read
- **THEN** they are the orchestrator, the agent, the reviewer, the keeper and
  the explainer, each with the word that the wire spells it with

### Requirement: Skills of a keeper session
The session SHALL load what its agent was staffed with: `pr-babysit` — the same
skill the `pr` column of a task stages — through the fixed `babysit` column
(`workflows`, "Column of a babysit operation"), and the skills the user picked
when asking, each one a task agent is staffed on.

#### Scenario: A keeper with picked skills
- **WHEN** a keeper starts
- **THEN** it has `pr-babysit` indexed and the picked skills

#### Scenario: The catalog
- **WHEN** the workflow catalog is read
- **THEN** it holds no pull request operation workflow, a babysit runs on its
  fixed `babysit` column, and no create and no repository default names
  `pr-babysit`

### Requirement: Babysit task of an ask
A babysit ask SHALL make one task of the babysit operation, with no parent, and
a stop or an end finishes it.

#### Scenario: A first ask
- **WHEN** the user asks to babysit a request
- **THEN** one task with no parent and no orchestrator is made

### Requirement: Column and agent of a babysit task
The task SHALL have no parent, run on the fixed `babysit` column, saved as the
steps of each other task are, with `pr-babysit` as its workflow name, and be
`in_progress` on it at once, with one agent: the pin of the ask and the column's
skills with the picked ones.

#### Scenario: A new babysit task
- **WHEN** the task is made
- **THEN** it is in the `babysit` column with one agent, whose session is the
  keeper

#### Scenario: A changed column definition
- **GIVEN** a babysit task
- **WHEN** the definition of the column changes
- **THEN** the task keeps the column that it took

### Requirement: Session of a babysit task
The request's own pass SHALL start, resume and watch the keeper session (see
"One live keeper per asked row"), and the session carries the task and the
agent, so the board, the task panel, the session panel, its history and its
usage read it as any other task's.

#### Scenario: The board
- **WHEN** the board shows a babysit task
- **THEN** it reads the session as that of any other task
