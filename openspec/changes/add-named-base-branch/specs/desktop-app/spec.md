# Spec Delta

## ADDED Requirements

### Requirement: Base field of the New dialog
The New dialog SHALL have an optional text field `Base branch` on Goal and on
Task, on a line of its own under the settings row.

#### Scenario: A goal with a base
- **GIVEN** a New dialog on Goal with each setting
- **WHEN** the user types `feature/search` in `Base branch` and creates
- **THEN** the body of `POST /v1/goals` has the `base_branch` `feature/search`

#### Scenario: A task with a base
- **GIVEN** a New dialog on Task with each setting
- **WHEN** the user types `release/2.1` in `Base branch` and creates
- **THEN** the body of `POST /v1/tasks` has the `base_branch` `release/2.1`

#### Scenario: Session
- **WHEN** the user opens the dialog on Session
- **THEN** it has no field `Base branch`

#### Scenario: A small window
- **GIVEN** a window of 900 by 600 pixels
- **WHEN** the user opens the dialog on Goal
- **THEN** the field is whole in the window

#### Scenario: A base that the daemon refuses
- **GIVEN** a daemon that refuses the base `main~1`
- **WHEN** the user creates the goal
- **THEN** the dialog shows the reason, and the field still has `main~1` (see
  "Create that the daemon refuses")

### Requirement: Empty base field
An empty `Base branch` field, or one with only spaces, SHALL send no
`base_branch`.

#### Scenario: No text
- **WHEN** the user creates a goal and leaves the field empty
- **THEN** the body has no `base_branch`

#### Scenario: Spaces around a name
- **WHEN** the user types ` feature/search ` and creates
- **THEN** the `base_branch` is `feature/search`

### Requirement: Placeholder of the base field
The placeholder of `Base branch` SHALL be the base branch of the picked
repository.

#### Scenario: A change of repository
- **GIVEN** a New dialog on Goal with a repository on `main`, and an empty field
- **WHEN** the user picks a repository on `trunk`
- **THEN** the placeholder is `trunk`

#### Scenario: No repository
- **WHEN** no repository is picked
- **THEN** the placeholder names no branch

### Requirement: Base that the user typed
A change of repository, of host, or between Goal and Task SHALL keep the text of
`Base branch`.

#### Scenario: Goal to Task
- **GIVEN** a New dialog on Goal with the base `feature/search`
- **WHEN** the user changes to Task
- **THEN** the field has `feature/search`

#### Scenario: Another repository
- **GIVEN** a New dialog with the base `feature/search`
- **WHEN** the user picks another repository
- **THEN** the field has `feature/search`

### Requirement: No saved base
The base SHALL NOT be a last choice of the New dialog (see "Last choices in the
New dialog").

#### Scenario: The next goal
- **GIVEN** a goal that the user created with the base `feature/search`
- **WHEN** the user opens the dialog on Goal again
- **THEN** the repository is the last one, and the field `Base branch` is empty

### Requirement: Base fact of a task
`Base` SHALL show the base in effect of the task. A review or a babysit task shows
no `Base`, because its request has its own base.

#### Scenario: A named base
- **GIVEN** a task without a goal, with the named base `release/2.1`
- **WHEN** the user opens its panel
- **THEN** `Base` shows `release/2.1`

#### Scenario: A review task
- **WHEN** the user opens the panel of a review task
- **THEN** the block has no `Base`

### Requirement: Base after an edit of the repository
When the base branch of a repository changes, the app SHALL read again the open
goals and tasks that show a base.

#### Scenario: A task with no named base
- **GIVEN** an open panel of a task with no named base, in a repository on `main`
- **WHEN** the base branch of the repository changes to `trunk`
- **THEN** `Base` shows `trunk`, with no action of the user

## MODIFIED Requirements

### Requirement: Settings row of the New dialog
One compact row under the description SHALL hold the settings of the kind:

```
| Kind    | Settings                                              |
| Session | repository, model with effort, host                   |
| Goal    | repository, workflow, model with effort, host         |
| Task    | repository, workflow, host, with its agent rows under |
|         | them                                                  |
```

Goal and Task also have the field `Base branch` under the row (see "Base field
of the New dialog"). The agent rows are those of a task with no goal (see "Agent
rows of a new task with a workflow").

#### Scenario: Row of each kind
- **WHEN** the user goes through the three kinds
- **THEN** Session shows Repository, Model and Host
- **AND** Task shows Repository, Workflow and Host
- **AND** Goal shows Repository, Workflow, Model and Host

#### Scenario: List that did not load
- **GIVEN** a daemon that answers the read of the models with an error
- **WHEN** the user opens the dialog on Session
- **THEN** the dialog shows the reason with a Retry
- **AND** a press on Retry reads the models again

### Requirement: Tooltip of a goal title
The tooltip of the title on a goal line SHALL give the full title, its
repository as `path [base]` with the base in effect of the goal, the created time,
and the progress as done against failed and stalled.

#### Scenario: A goal with two tasks
- **GIVEN** a goal on `/dev/ariadne` with the base branch `main`, one finished
  task and one failed task
- **WHEN** the user hovers its title
- **THEN** the tooltip has the full title, `/dev/ariadne [main]`, the created
  time and "1/2 done · 1 failed · 0 stalled"

#### Scenario: A goal with a named base
- **GIVEN** a goal on `/dev/ariadne` with the named base `feature/search`
- **WHEN** the user hovers its title
- **THEN** the tooltip has `/dev/ariadne [feature/search]`

### Requirement: Facts of the task panel
The task panel SHALL show these facts, in this order: `Branch`, `Base`,
`Worktree`, `Tokens`, `Merge commit`, `Pull request`.

#### Scenario: Task with each fact
- **GIVEN** a task with a worktree, a merge commit and a pull request
- **WHEN** the user opens its panel
- **THEN** the block has the six facts in that order

### Requirement: Fact with no value
A fact with no value SHALL NOT show. No block shows a dash or placeholder words.

#### Scenario: Goal with no orchestrator and no issue
- **WHEN** a goal panel shows a goal that has only its tokens and its repository
- **THEN** the block has `Tokens` and `Repository` alone, with no text
  `No orchestrator`

#### Scenario: Goal with no orchestrator, issue and repositories
- **GIVEN** a host of an older release, whose goals have no `repository` field
- **WHEN** a goal panel shows a goal of that host that has only its tokens
- **THEN** the block has the fact `Tokens` alone, with no text `No orchestrator`

#### Scenario: Task with no worktree, commit and request
- **WHEN** a task panel shows that task
- **THEN** the block has `Branch`, `Base` and `Tokens` alone

#### Scenario: Model with few fields
- **GIVEN** a gateway that gives no type, context window, owner and date of a
  model
- **WHEN** the user opens the sheet of the model from any cell of its row
- **THEN** the sheet has none of these facts

#### Scenario: AI output with no probability
- **WHEN** the learned permission sheet shows an output with a danger alone
- **THEN** it shows `AI label` and `Danger`, and no probability, threshold, cap
  or risk tags

### Requirement: Repository in the goal facts
`Repository` SHALL show the folder of the repository and the base in effect of the
goal.

#### Scenario: Goal with one repository
- **GIVEN** a goal with the repository `/home/me/dev/ariadne` and the base
  branch `main`
- **WHEN** the user opens its panel
- **THEN** `Repository` shows `ariadne` and `main`

#### Scenario: Goal with a named base
- **GIVEN** a goal with the named base `feature/search` in that repository
- **WHEN** the user opens its panel
- **THEN** `Repository` shows `ariadne` and `feature/search`
- **AND** the Repositories screen shows `main` for the repository
