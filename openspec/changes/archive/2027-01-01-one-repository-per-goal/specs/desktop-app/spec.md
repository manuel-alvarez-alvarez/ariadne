# Spec Delta

## ADDED Requirements

### Requirement: One repository of a new goal
The repository field of the New dialog on Goal SHALL take one repository.

#### Scenario: A second pick
- **GIVEN** a New dialog on Goal with the repository `/second`
- **WHEN** the user picks `/first` in the repository field
- **THEN** the repository of the goal is `/first` alone
- **AND** the body of `POST /v1/goals` has the id of `/first` as `repository_id`

#### Scenario: No repository
- **GIVEN** a New dialog on Goal with no repository
- **WHEN** the user looks under the form
- **THEN** the dialog says `Pick a repository.`

### Requirement: Repository in the form of a new task
The form of a new task of a goal SHALL show the repository of the goal, and the
picker allows no change.

#### Scenario: The repository of the goal
- **GIVEN** a goal in the repository `/first`
- **WHEN** the user opens the form of a new task
- **THEN** the picker shows `/first` and the user cannot change it

### Requirement: Checkout of a repository that is not picked
After a change of host, a checkout of the new host that matches a repository
that is not picked SHALL NOT stand for the pick of the New dialog on Goal.

#### Scenario: A checkout on another branch
- **GIVEN** the repositories `main` and `dev` of one forge repository on
  `local`, with `main` picked, and `far` with one checkout on `dev`
- **WHEN** the user picks the host `far`
- **THEN** the checkout of `far` does not stand for the pick
- **AND** the dialog says that `far` has no checkout of it

### Requirement: Full width of a value in a facts block
One long value (a path, a branch, a key, a text over 40 characters) or a list
SHALL take the full width of a facts block. The limit holds for each free text,
such as a title, a model pin with its effort or an owner.

#### Scenario: Text at the limit
- **GIVEN** a facts block 544px wide
- **WHEN** it shows a text of 40 characters and a text of 41 characters
- **THEN** the first takes one column, and the second the full width

#### Scenario: Orchestrator with a long model name
- **WHEN** a goal panel shows the pin
  `claude-agent-acp:claude-sonnet-5-with-a-long-name`
- **THEN** `Orchestrator` takes the full width
- **AND** the short pin `stub:model` takes one column

#### Scenario: Repository of a goal
- **WHEN** a goal panel shows the repository of the goal, a path with its base
  branch
- **THEN** `Repository` takes the full width

## MODIFIED Requirements

### Requirement: Tooltip of a goal title
The tooltip of the title on a goal line SHALL give the full title, its
repository as `path [base_branch]`, the created time, and the progress as done
against failed and stalled.

#### Scenario: A goal with two tasks
- **GIVEN** a goal on `/dev/ariadne` with the base branch `main`, one finished
  task and one failed task
- **WHEN** the user hovers its title
- **THEN** the tooltip has the full title, `/dev/ariadne [main]`, the created
  time and "1/2 done · 1 failed · 0 stalled"

### Requirement: Repository of an edited task
An edited task SHALL show its assigned repository, and the picker allows no
change.

#### Scenario: An edit of a task
- **GIVEN** a task in the repository `/first`
- **WHEN** the user opens its edit form
- **THEN** the picker shows `/first` and the user cannot change it

#### Scenario: A task from before the upgrade
- **GIVEN** a goal in the repository `/first`, and a task of it in `/second` from
  before a goal had one repository
- **WHEN** the user opens its edit form
- **THEN** the picker shows `/second`

### Requirement: Default of the workflow picker of a new goal
The workflow picker of the New dialog on Goal SHALL start on the
`default_workflow` of the picked repository.

#### Scenario: A repository with a default workflow
- **GIVEN** a repository whose `default_workflow` is `build-test`
- **WHEN** the user picks it as the repository of a new goal
- **THEN** the workflow picker shows `build-test`

### Requirement: Repository after a host change
A change of host in the New dialog on Goal SHALL keep the picked repository.
It becomes the checkout of the new host for the same forge repository (`hosts`,
"Forge repository match").

#### Scenario: A checkout on box
- **GIVEN** the picked repository `/src/widgets` on `local`, and the same forge
  repository at `/box/widgets` on `box`
- **WHEN** the user picks the host `box` and creates the goal
- **THEN** the field shows `/box/widgets`, and `box` gets its own repository id

### Requirement: Workflow after a host change
After a change of host in the New dialog on Goal, the workflow SHALL start again
from the repository.

#### Scenario: Two default workflows
- **GIVEN** a picked repository with the default workflow `wf-local` on `local`
  and `wf-box` on `box`
- **WHEN** the user picks the host `box`
- **THEN** the workflow is `wf-box`, also where the dialog opened with the saved
  workflow `wf-local`

### Requirement: Create with a repository that the host does not have
The New dialog on Goal SHALL send nothing until the user picks a repository that
the host has, or the host changes.

#### Scenario: The user removes a saved repository
- **GIVEN** the saved repository `/src/plain`, and `box` with the checkout
  `/box/widgets` of a different repository only
- **WHEN** the user picks `box` and submits the dialog
- **THEN** the app sends nothing
- **AND** after the user removes `/src/plain` and picks `/box/widgets`, a submit
  creates the goal in that checkout

#### Scenario: The host changes back
- **GIVEN** a dialog that names a repository that `box` does not have
- **WHEN** the user picks the host `local` again
- **THEN** the message is gone, and the repository is in the field

### Requirement: Settings row of the New dialog
One compact row under the description SHALL hold the settings of the kind:

```
| Kind    | Settings                                              |
| Session | repository, model with effort, host                   |
| Goal    | repository, workflow, model with effort, host         |
| Task    | repository, workflow, host, with its agent rows under |
|         | them                                                  |
```

The agent rows are those of a task with no goal (see "Agent rows of a new task
with a workflow").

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

### Requirement: Choices of each kind
Session, Task and Goal SHALL each keep their own repository, workflow, host,
and models with their efforts.

#### Scenario: Two kinds with different repositories
- **GIVEN** a last session in `site` and a last goal in `widgets`
- **WHEN** the user opens the dialog on Session, and then opens it on Goal
- **THEN** Session shows `site`, and Goal shows `widgets`

#### Scenario: Saved goal with two repositories
- **GIVEN** a goal that an older app saved with the repositories `widgets` and
  `site`, in that order
- **WHEN** the user opens the dialog on Goal
- **THEN** Goal shows `widgets` alone

### Requirement: Setting with a saved choice that does not count
Where a saved choice does not count, the setting SHALL be empty or on its
default.

#### Scenario: Deleted repository
- **GIVEN** a saved repository that the host no longer has
- **WHEN** the dialog opens on Session
- **THEN** the repository is empty, and the dialog asks for one

#### Scenario: Goal with a workflow that is gone
- **GIVEN** a saved goal with a workflow that no longer exists
- **WHEN** the dialog opens on Goal
- **THEN** the workflow is the default of the repository

#### Scenario: Task with a workflow that is gone
- **GIVEN** a saved task with a workflow that no longer exists
- **WHEN** the dialog opens on Task
- **THEN** the workflow is `No workflow`

#### Scenario: Skill that is gone
- **GIVEN** a saved agent row of the column Build with a skill that is gone
- **WHEN** the dialog opens on Task
- **THEN** the row has the skills of the column

### Requirement: Saved repository after a change of host
After the user changes the host of a goal, the saved repository on screen
SHALL count as a pick (see "Repository after a host change").

#### Scenario: Saved repository with a checkout on the new host
- **GIVEN** a goal on `local` with a saved repository that `box` also has
- **WHEN** the user changes the host to `box`
- **THEN** the field has the checkout of that repository on `box`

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
- **THEN** the block has `Branch` and `Tokens` alone

#### Scenario: Model with few fields
- **GIVEN** a gateway that gives no type, context window, owner and date of a
  model
- **WHEN** the user opens the sheet of the model from any cell of its row
- **THEN** the sheet has none of these facts

#### Scenario: AI output with no probability
- **WHEN** the learned permission sheet shows an output with a danger alone
- **THEN** it shows `AI label` and `Danger`, and no probability, threshold, cap
  or risk tags

### Requirement: Facts of the goal panel
The goal panel SHALL show these facts, in this order: `Orchestrator`, `Tokens`,
`Issue`, `Repository`.

#### Scenario: Goal with each fact
- **GIVEN** a goal with an orchestrator, an issue and a repository
- **WHEN** the user opens its panel
- **THEN** the block has the four facts in that order
- **AND** `Orchestrator` shows `claude-agent-acp:claude-sonnet-5 @ high`

### Requirement: Repository in the goal facts
`Repository` SHALL show the folder of the repository and its base branch.

#### Scenario: Goal with one repository
- **GIVEN** a goal with the repository `/home/me/dev/ariadne` and the base
  branch `main`
- **WHEN** the user opens its panel
- **THEN** `Repository` shows `ariadne` and `main`

## REMOVED Requirements

### Requirement: Repository of a new task
**Reason**: A goal has exactly one repository, so the form of a new task has
none to pick.

**Migration**: "Repository in the form of a new task" replaces it.

### Requirement: One checkout for one pick
**Reason**: A goal has exactly one repository, so two picks cannot share a
checkout.

**Migration**: "Checkout of a repository that is not picked" keeps the rule for
one pick.

### Requirement: Long value in a facts block
**Reason**: A goal has exactly one repository, so its panel shows no list of
repositories.

**Migration**: "Full width of a value in a facts block" keeps the rule, with the
one repository of a goal.

### Requirement: Pick order of the repositories of a goal
**Reason**: A goal has exactly one repository, so its picks have no order.

**Migration**: "One repository of a new goal" replaces it.

## RENAMED Requirements

- FROM: `### Requirement: Repositories after a host change`
- TO: `### Requirement: Repository after a host change`
- FROM: `### Requirement: Saved repositories after a change of host`
- TO: `### Requirement: Saved repository after a change of host`
- FROM: `### Requirement: Repositories in the goal facts`
- TO: `### Requirement: Repository in the goal facts`
