# Spec Delta

## RENAMED Requirements

- FROM: `### Requirement: Start of a local task without a goal`
- TO: `### Requirement: Start of a task with no parent`

- FROM: `### Requirement: No dependencies without a goal`
- TO: `### Requirement: No dependencies without a parent`

- FROM: `### Requirement: Repository of a new goal task`
- TO: `### Requirement: Repository of a subtask`

- FROM: `### Requirement: Goal task in another repository at an upgrade`
- TO: `### Requirement: Subtask in another repository at an upgrade`

- FROM: `### Requirement: Named base of a task without a goal`
- TO: `### Requirement: Named base of a task`

- FROM: `### Requirement: Base in effect of a task without a goal`
- TO: `### Requirement: Base in effect of a task with no parent`

## ADDED Requirements

### Requirement: Parent of a task
A task MAY have one parent task, and a task with a parent is a subtask of it. A
task SHALL keep its parent, or its lack of one, from its creation to its end.

#### Scenario: A subtask
- **WHEN** a subtask is created for a task
- **THEN** a read of the subtask names that task as its parent

#### Scenario: An edit of the parent
- **WHEN** an edit of a subtask names another parent
- **THEN** it is refused and the subtask keeps its parent

### Requirement: Subtasks of a subtask
A subtask whose steps hold a fan-out step (`workflows`, "Subflow of a fan-out
step") SHALL take subtasks of its own, as a task with no parent does.

#### Scenario: A tree of three levels
- **GIVEN** a subtask whose steps hold a fan-out step
- **WHEN** the agent of that fan-out step creates a subtask for it
- **THEN** the new subtask has the first subtask as its parent

### Requirement: Creation of a subtask
A subtask SHALL be created for one fan-out step of its parent (`workflows`,
"Subflow of a fan-out step"), by the user or by the agent of that step, and only
while the parent is `in_progress` on that step. Each other create of a subtask
is refused.

#### Scenario: A parent on its fan-out step
- **GIVEN** a task on its fan-out step `plan`, whose agent works on it
- **WHEN** that agent creates a subtask
- **THEN** the subtask is `pending`, and it belongs to `plan`

#### Scenario: A parent that waits for its subtasks
- **GIVEN** a task that waits for the subtasks of its fan-out step `plan`
- **WHEN** the agent of `plan` creates a subtask
- **THEN** the subtask belongs to `plan`, and it starts

#### Scenario: A parent on another step
- **GIVEN** a task on a step that is not the fan-out step
- **WHEN** a create of a subtask for that fan-out step arrives
- **THEN** it is refused, and the refusal names the step that the task is on

#### Scenario: Another agent
- **GIVEN** a task on its fan-out step
- **WHEN** an agent of one of its subtasks creates a subtask for it
- **THEN** it is refused

#### Scenario: A parent with no fan-out step
- **WHEN** a create of a subtask names a parent whose steps have no fan-out step
- **THEN** it is refused

#### Scenario: A finished, cancelled or failed parent
- **WHEN** a create of a subtask names a `finished`, `cancelled` or `failed`
  parent
- **THEN** it is refused

### Requirement: Orchestrator of a subtask
For each rule of this capability that names the orchestrator of a task (see "Who
cancels a task", "Retry of a failed task", "Move from ready back to pending"),
the orchestrator of a subtask SHALL be the agent of its fan-out step. Its moves
have the actor `orchestrator`.

#### Scenario: A cancellation
- **GIVEN** an `in_progress` subtask
- **WHEN** the agent of its fan-out step cancels it
- **THEN** the subtask is `cancelled`, by the actor `orchestrator`

#### Scenario: A retry
- **GIVEN** a `failed` subtask whose parent waits for its subtasks
- **WHEN** the agent of the fan-out step retries it
- **THEN** the subtask is `ready`

#### Scenario: An agent of another step
- **WHEN** an agent of the parent that is not the agent of the fan-out step
  cancels a subtask
- **THEN** it is refused and the subtask stays where it was

### Requirement: Steps of a subtask
The steps of a subtask SHALL be the subflow of its fan-out step, as its parent
saved it (`workflows`, "Saved steps of a task"), and a subtask takes no workflow
of the catalog. A create gives a subtask the workflow name of its parent, then
`/`, then the id of that fan-out step (for a subtask that the upgrade made, see
"Task of a goal at the upgrade"). A create of a subtask that names a workflow is
refused.

#### Scenario: A new subtask
- **GIVEN** a task on `specification`, whose fan-out step `plan` has a subflow
  with the steps `develop`, `review` and `land`
- **WHEN** a subtask is created for `plan`
- **THEN** the subtask has the steps `develop`, `review` and `land`
- **AND** its workflow name is `specification/plan`

#### Scenario: A subtask of a task from a goal
- **GIVEN** a task that the upgrade made from an `active` goal on
  `develop-review-pr`, which waits for one `in_progress` subtask (`workflows`,
  "Steps of a task from a goal")
- **WHEN** the agent of its `plan` step creates a subtask
- **THEN** the subtask has the columns `develop`, `review` and `pr` that the
  goal saved
- **AND** its workflow name is `plan-build/plan`

#### Scenario: A workflow in the create
- **WHEN** a create of a subtask names a workflow
- **THEN** it is refused and no subtask is made

#### Scenario: A catalog edit before the creation of a subtask
- **GIVEN** a task on a workflow with a fan-out step
- **WHEN** the workflow is edited, and then a subtask is created for that step
- **THEN** the subtask has the steps that its parent saved, and not the edited
  steps

### Requirement: Landing of a task
A task SHALL have one landing, which is fixed at its creation: a squash merge
onto its base in effect, or a request into its base in effect. The landing of a
subtask is a squash merge. The landing of a task with no parent is what the
`landing` of its repository names at the creation
(`repositories-branches-and-worktrees`, "Landing option of a repository"). The
`landed` gate reads it (`workflows`, "The landed gate").

#### Scenario: A task in a repository on pr
- **GIVEN** a repository whose `landing` is `pr`
- **WHEN** a task with no parent is created in it
- **THEN** the landing of the task is a request

#### Scenario: A subtask in a repository on pr
- **GIVEN** a repository whose `landing` is `pr`
- **WHEN** a subtask is created in it
- **THEN** the landing of the subtask is a squash merge

#### Scenario: An edit of the repository
- **GIVEN** a task with no parent that was created while the `landing` of its
  repository was `merge`
- **WHEN** the `landing` of the repository changes to `pr`
- **THEN** the landing of the task is still a squash merge

#### Scenario: A retry
- **GIVEN** a `failed` task whose landing is a request
- **WHEN** it is retried after the `landing` of its repository changed to
  `merge`
- **THEN** its landing is still a request

### Requirement: Start of a subtask
A subtask SHALL start only while its parent is `in_progress` on the fan-out step
that the subtask belongs to, and after that step is passed (`workflows`, "Pass
of a fan-out step"). Until then it stays `pending`, or `ready` after a retry,
and no agent of it starts. Its dependencies gate it as they gate each other task
(see "Dependencies gate a task").

#### Scenario: A parent whose agent works on the step
- **GIVEN** a subtask with no dependency, whose parent is on its fan-out step
  and has not passed it
- **WHEN** the daemon reconciles it
- **THEN** it stays `pending`

#### Scenario: A parent that passes its step
- **GIVEN** a `pending` subtask with no dependency
- **WHEN** its parent passes the fan-out step
- **THEN** the subtask is `ready`, and then its first agent starts

#### Scenario: A dependency
- **GIVEN** a parent that waits for its subtasks, and a subtask with an
  unfinished dependency that does not allow a stacked start
- **WHEN** the daemon reconciles the subtask
- **THEN** it stays `pending`

#### Scenario: A parent that leaves its fan-out step
- **GIVEN** a parent that waits for its subtasks, with one subtask `in_progress`
  and one `pending`
- **WHEN** the parent moves to another step
- **THEN** the first subtask stays `in_progress`
- **AND** the second subtask does not start

#### Scenario: A parent that came back to its fan-out step
- **GIVEN** a parent that came back to its fan-out step, whose agent has not
  completed the step again, and a `pending` subtask from the earlier round
- **WHEN** the daemon reconciles the subtask
- **THEN** it stays `pending`
- **AND** it starts after the agent completes the step again and the gates of
  the step hold

### Requirement: Dependencies of a subtask
A subtask MAY depend on other subtasks of its parent, and a dependency on each
other task SHALL be refused.

#### Scenario: Two subtasks of one parent
- **WHEN** a subtask is created with a dependency on another subtask of the same
  parent
- **THEN** it is accepted

#### Scenario: A subtask of another parent
- **WHEN** a create or an edit of a subtask names a dependency on a subtask of
  another parent, or on its own parent
- **THEN** it is refused

### Requirement: Failure of a task with subtasks
A failure of a task SHALL change no subtask of it: a subtask under way runs to
its end, and a subtask that waits does not start (see "Start of a subtask").

#### Scenario: A parent that fails
- **GIVEN** a task that waits for its subtasks, with one subtask `in_progress`
  and one `pending`
- **WHEN** the task fails
- **THEN** the first subtask is still `in_progress`, and the second is still
  `pending`

#### Scenario: A retry of the parent
- **GIVEN** a `failed` task with one `finished` subtask
- **WHEN** the task is retried
- **THEN** it is on its first step, and the subtask is still `finished`

### Requirement: Finish by the user or by the daemon
Beside `complete_step` (see "Finish through complete_step"), a task SHALL move
`in_progress → finished` by the user, through the approval of a last step that
waits for it, and by the daemon, when a fan-out step that is last ends
(`workflows`, "Approval of a step", "End of a fan-out step").

#### Scenario: An approval of the last step
- **GIVEN** a task that waits for its approval on its last step
- **WHEN** the user approves it
- **THEN** the task is `finished`, by the actor `user`

#### Scenario: The end of a last fan-out step
- **GIVEN** a task that waits for its subtasks on its last step
- **WHEN** its last subtask finishes
- **THEN** the task is `finished`, by the actor `daemon`

### Requirement: Goal at the upgrade
The upgrade SHALL make one task with no parent from each goal. The task keeps
the id, the title, the repository, the named base, the sessions, the events and
the usage of the goal, and it has no branch and no worktree of its own. Its
description is the description of the goal, then the text of the approved
revision of the plan document of the goal, or of the last revision where none is
approved. After the upgrade, the store holds no goal and no plan document.

#### Scenario: A goal with a named base
- **GIVEN** a database with the goal `Ship search`, which has the named base
  `feature/search`, an orchestrator session and usage
- **WHEN** the daemon upgrades it
- **THEN** a task with no parent has the id, the title, the description, the
  repository and the named base of that goal
- **AND** that session and that usage belong to the task
- **AND** the task has no branch, and no goal is left

#### Scenario: A goal with an approved plan
- **GIVEN** a database with an `active` goal whose plan document has three
  revisions, of which revision 2 is approved
- **WHEN** the daemon upgrades it
- **THEN** the description of its task is the description of the goal, and then
  the text of revision 2

#### Scenario: A goal with no approved revision
- **GIVEN** a database with a `cancelled` goal whose plan document has two
  revisions, none approved
- **WHEN** the daemon upgrades it
- **THEN** the description of its task ends with the text of revision 2

#### Scenario: A goal with no plan document
- **GIVEN** a database with a `completed` goal that has no plan document
- **WHEN** the daemon upgrades it
- **THEN** the description of its task is the description of the goal

#### Scenario: A second open of the database
- **GIVEN** an upgraded database
- **WHEN** the daemon opens it again
- **THEN** no task is made or changed

### Requirement: Status of a task from a goal
The task that the upgrade makes from a goal SHALL be `in_progress` for an
`active` goal, `finished` for a `completed` goal, and `cancelled` for a
`cancelled` goal (for a goal in `planning`, see "Goal in planning at the
upgrade").

#### Scenario: An active goal
- **GIVEN** a database with an `active` goal that has a task `in_progress`
- **WHEN** the daemon upgrades it
- **THEN** the task of the goal is `in_progress`

#### Scenario: An active goal whose tasks all ended
- **GIVEN** a database with an `active` goal whose tasks are all `finished` or
  `cancelled`
- **WHEN** the daemon upgrades it and runs
- **THEN** the task of the goal is `finished` (`workflows`, "End of a fan-out
  step")

#### Scenario: A completed goal
- **GIVEN** a database with a `completed` goal
- **WHEN** the daemon upgrades it
- **THEN** its task is `finished`, and no agent of it starts

### Requirement: Goal in planning at the upgrade
The upgrade SHALL make a `cancelled` task from a goal in `planning`. Its reason
says that the upgrade ended the planning, and that a new task took its place
(see "New task for a goal in planning"). It keeps the sessions of the goal, and
no agent of it starts.

#### Scenario: A goal in planning
- **GIVEN** a database with a goal in `planning` whose orchestrator session runs
- **WHEN** the daemon upgrades it
- **THEN** its task is `cancelled`, with a reason that names the upgrade and the
  new task
- **AND** the session of its orchestrator is kept, and does not run

### Requirement: Tasks of a goal in planning at the upgrade
The upgrade SHALL cancel each task of a goal in `planning` that is not
`finished` or `cancelled`. Such a task becomes a `cancelled` subtask of the
`cancelled` task of that goal (see "Goal in planning at the upgrade"), and its
reason names the upgrade and the new task, as the reason of its parent does. No
agent of it starts. A `finished` task of that goal stays a `finished` subtask,
as history.

#### Scenario: The tasks of a goal in planning
- **GIVEN** a database with a goal in `planning` that has one task `finished`,
  one `pending` and one `failed`
- **WHEN** the daemon upgrades it and runs
- **THEN** the second and the third are `cancelled` subtasks of the `cancelled`
  task of the goal, each with a reason that names the upgrade and the new task
- **AND** the first is a `finished` subtask of it
- **AND** no agent of the three starts

### Requirement: New task for a goal in planning
For each goal in `planning`, the upgrade SHALL also create one new task with no
parent on the `specification` workflow. The new task has the title, the
repository and the named base of the goal. Its description is the description of
the goal, then the text of the last revision of the plan document of the goal,
where one exists. A second open of the database creates no task.

#### Scenario: A goal with a plan document
- **GIVEN** a database with the goal `Ship search` in `planning`, with the named
  base `feature/search` and two plan revisions
- **WHEN** the daemon upgrades it
- **THEN** one new task with no parent has the title `Ship search`, the named
  base `feature/search` and the steps of `specification`
- **AND** its id is not the id of the goal
- **AND** its description ends with the text of revision 2

#### Scenario: A goal with no plan document
- **GIVEN** a database with a goal in `planning` that has no plan document
- **WHEN** the daemon upgrades it
- **THEN** the description of its new task is the description of the goal

#### Scenario: A second open of the database
- **GIVEN** an upgraded database with one such new task
- **WHEN** the daemon opens it again
- **THEN** the goal still has one new task, and no more

### Requirement: Agents of the new task for a goal in planning
The new task for a goal in `planning` SHALL have one agent for each step of its
workflow that takes an agent of its own (`workflows`, "One agent for each
column"): on the shipped `specification`, the steps `specify`, `review-spec`,
`plan` and `validate`. Each has the model and the effort of the orchestrator of
the goal, the skills of its step, no brief and a new session. The upgrade checks
no rank: an agent keeps that model also where its rank is outside the `ranks` of
its step.

#### Scenario: The four agents
- **GIVEN** a database with a goal in `planning` whose orchestrator has a model
  and an effort
- **WHEN** the daemon upgrades it
- **THEN** the new task has one agent for each of `specify`, `review-spec`,
  `plan` and `validate`, each with that model and that effort
- **AND** its last step `land` has no agent of its own, and runs in the session
  of the agent of `specify`

#### Scenario: The skills of each agent
- **WHEN** the daemon upgrades a database with a goal in `planning`
- **THEN** the agent of `review-spec` has the skill `spec-review`, the agent of
  `plan` has `orchestration`, and the agent of `validate` has `validation`
- **AND** the agent of `specify` has `spec-writing`, and then the skill of the
  landing of the task (`workflows`, "Skill of a landing step")

#### Scenario: A new session for each agent
- **WHEN** the daemon upgrades a database with a goal in `planning`
- **THEN** no agent of the new task has the session of the orchestrator of the
  goal, which stays with the cancelled task

#### Scenario: A model outside the ranks of a step
- **GIVEN** a database with a goal in `planning` whose orchestrator has a model
  of the rank `balanced`
- **WHEN** the daemon upgrades it
- **THEN** the agent of `specify`, whose step has `ranks: [frontier, flagship]`,
  has that model
- **AND** the upgrade succeeds

#### Scenario: A document of the user under the name
- **GIVEN** a database with a goal in `planning`, and a workflow of the user
  named `specification` with the agent steps `write` and `check` (`workflows`,
  "Adoption of a user workflow")
- **WHEN** the daemon upgrades it
- **THEN** the new task has the steps `write` and `check`
- **AND** it has one agent for each of the two, with the model and the effort of
  the orchestrator of the goal

### Requirement: Start of the new task for a goal in planning
The new task for a goal in `planning` SHALL start as each new task with no
parent does (see "Start of a task with no parent"): it is `ready` after the
upgrade, and no approval gates the start of the agent of its first step.

#### Scenario: The first run after the upgrade
- **GIVEN** a database with a goal in `planning`
- **WHEN** the daemon upgrades it and runs
- **THEN** the new task is `ready`, and then the agent of its `specify` step
  starts

### Requirement: Task of a goal at the upgrade
The upgrade SHALL make each task of a goal a subtask of the task of that goal.
The subtask keeps its id, status, step, saved columns, branch, worktree, agents,
dependencies, sessions, events and usage, and it runs to its end on those
columns. Its workflow name is the name of the workflow of its goal. A task of a
goal in `planning` keeps each of those but its status (see "Tasks of a goal in
planning at the upgrade").

#### Scenario: A task in review
- **GIVEN** a database with an `active` goal with the named base
  `feature/search`, and a task of it that is `in_progress` on `review`
- **WHEN** the daemon upgrades it
- **THEN** the task is a subtask of the task of the goal, `in_progress` on
  `review`, on the same branch and in the same worktree
- **AND** its base in effect is `feature/search` (see "Base in effect of a
  subtask")

#### Scenario: The end of such a subtask
- **GIVEN** that subtask, on the columns of `develop-review-merge`
- **WHEN** its agents complete `review` and `merge`
- **THEN** its squash is on `feature/search`, and the subtask is `finished`

#### Scenario: The workflow name
- **GIVEN** a database with a goal on `develop-review-pr` that has one task
- **WHEN** the daemon upgrades it
- **THEN** the workflow name of that subtask is `develop-review-pr`

#### Scenario: A dependency
- **GIVEN** a database with two tasks of one goal, one of which depends on the
  other
- **WHEN** the daemon upgrades it
- **THEN** the two subtasks have the same dependency

### Requirement: Task without a goal at the upgrade
The upgrade SHALL leave each task without a goal as a task with no parent, with
each of its records. Such a task takes the landing that the upgrade gives its
repository (`repositories-branches-and-worktrees`, "Options at the upgrade").

#### Scenario: A task under way
- **GIVEN** a database with a task without a goal that is `in_progress` on its
  second column
- **WHEN** the daemon upgrades it
- **THEN** the task has no parent, and it is `in_progress` on the same column

#### Scenario: A review of a pull request
- **GIVEN** a database with an open review task of a pull request
- **WHEN** the daemon upgrades it
- **THEN** the task has no parent and keeps its one column

### Requirement: No cap on the subtasks of a task
A task SHALL carry no cap on the number of its subtasks, and the tree of tasks
no cap on its depth. The agent of the fan-out step and the user settle how many
subtasks a task takes; the steps of each workflow settle how each one is checked
(`workflows`). A cap written down before that could only refuse work that they
had agreed.

#### Scenario: A large task
- **WHEN** the agent of a fan-out step creates forty subtasks for it
- **THEN** each subtask is accepted

### Requirement: Cancellation of a task with subtasks
The cancellation of a task SHALL cancel each subtask of it that is not
`finished` or `cancelled`, and the subtasks of each of those in the same way.

#### Scenario: A cancellation
- **WHEN** the user cancels a task with subtasks
- **THEN** the task is `cancelled`

#### Scenario: The subtasks of a cancelled task
- **WHEN** the user cancels a task with subtasks
- **THEN** every unfinished subtask is `cancelled` and none is `failed`

#### Scenario: A finished subtask
- **GIVEN** a task with one `finished` subtask and one `in_progress` subtask
- **WHEN** the task is cancelled
- **THEN** the first subtask is still `finished`

#### Scenario: A tree of three levels
- **GIVEN** a task with a subtask that has a subtask of its own, each
  `in_progress`
- **WHEN** the user cancels the task
- **THEN** the three are `cancelled`

### Requirement: Reason on the subtasks of a cancelled task
The cancellation of a task SHALL record the reason on every subtask that it
takes with it.

#### Scenario: A cancelled subtask
- **WHEN** the user cancels a task with subtasks
- **THEN** each subtask that is cancelled with it carries the reason

### Requirement: Deletion of a task with subtasks
The deletion of a task SHALL take its subtasks with it, and their sessions,
events and usage rows. It SHALL be refused while a subtask is `pending`, `ready`
or `in_progress`, and the refusal names each such subtask.

#### Scenario: A finished task
- **WHEN** a `finished` task with subtasks is deleted
- **THEN** its subtasks, and the sessions, events and usage rows of each, are
  deleted with it
- **AND** the deletion reaches the event stream

#### Scenario: A subtask under way
- **GIVEN** a `failed` task with a subtask that is `in_progress`
- **WHEN** a deletion of the task is asked
- **THEN** it is refused, names the subtask and keeps everything

### Requirement: Title of a subtask
A subtask SHALL keep its required title.

#### Scenario: A create with no title
- **WHEN** a create of a subtask has no title
- **THEN** it is refused

#### Scenario: An agent that replaces the title
- **WHEN** an agent tries to replace the title of a subtask
- **THEN** it is refused

### Requirement: Repository of a task
A task SHALL have exactly one repository.

#### Scenario: A new task
- **WHEN** a task is created in a repository
- **THEN** the task has that repository and no other

#### Scenario: A create with no repository
- **WHEN** a create of a task with no parent names no repository
- **THEN** it is refused and no task is made

### Requirement: No base of its own for a subtask
A create of a subtask SHALL NOT take a base branch.

#### Scenario: A base on a subtask
- **WHEN** a create of a subtask names a base branch
- **THEN** it is refused and no task is made

### Requirement: Base in effect of a subtask
The base in effect of a subtask SHALL be the branch of its parent. Where the
parent has no branch (see "Goal at the upgrade"), it is the named base of the
parent, and where the parent has none, the base branch of the repository of the
subtask, as it is at each use.

#### Scenario: Two subtasks of one parent
- **GIVEN** a task on the branch `add-search-x1`, with two subtasks
- **THEN** the base in effect of both subtasks is `add-search-x1`

#### Scenario: A parent with a named base
- **GIVEN** a task with the named base `feature/search`, on the branch
  `add-search-x1`, and a subtask of it
- **THEN** the base in effect of the subtask is `add-search-x1`, and not
  `feature/search`

#### Scenario: A subtask of a subtask
- **GIVEN** a subtask on the branch `add-index-y2`, with a subtask of its own
- **THEN** the base in effect of that subtask is `add-index-y2`

#### Scenario: A parent from a goal with a named base
- **GIVEN** a task that the upgrade made from a goal with the named base
  `feature/search`, and two subtasks
- **THEN** the base in effect of both subtasks is `feature/search`

#### Scenario: A parent from a goal with no named base
- **GIVEN** a task that the upgrade made from a goal with no named base, in a
  repository on `main`
- **THEN** the base in effect of each of its subtasks is `main`

#### Scenario: An old subtask in another repository
- **GIVEN** a task that the upgrade made from a goal in `/src/alpha` on `main`,
  with no named base, and a subtask of it in `/src/beta` on `trunk`
- **THEN** the base in effect of that subtask is `trunk`

## MODIFIED Requirements

### Requirement: Status of a task on its columns
A task SHALL be `in_progress` from its first column to its last. The column that
it is on SHALL be the task's `step`, not a status (`workflows`).

#### Scenario: A task on a middle column
- **GIVEN** a task on a column of its workflow
- **WHEN** a client reads it
- **THEN** its status is `in_progress` and its `step` names the column

#### Scenario: A step move
- **WHEN** a task moves from one step to another
- **THEN** its status is still `in_progress`, and its `step` names the new step

### Requirement: Move from pending to ready
The daemon SHALL move a task `pending → ready` when every dependency has
finished, or when the task starts on its upstream branches (see "Start on the
upstream branches"). A subtask moves only while its parent lets it start (see
"Start of a subtask").

#### Scenario: Finished dependencies
- **GIVEN** a `pending` subtask whose parent passed its fan-out step, not an
  unauthorized draft, with all dependencies finished
- **WHEN** the daemon reconciles it
- **THEN** it is `ready`

### Requirement: Dependencies that keep the wait for finished
A dependency on a host, a dependency whose repository is not the one of the task,
or a workflow that ends in another gate, SHALL keep the wait for `finished`: its
branch is not in the task's repository.

#### Scenario: Another repository
- **GIVEN** a subtask in the repository of its parent, and an upstream from
  before the upgrade in another repository
- **THEN** the dependent waits for it to finish

#### Scenario: Two old tasks in one other repository
- **GIVEN** a task from a goal in `/src/alpha`, and two subtasks of it in
  `/src/beta` on the same host, one of which depends on the other
- **AND** a workflow that ends in a `request-merged` column
- **WHEN** the upstream passes its review and is in that last column
- **THEN** the dependent starts, and its own branch is the base of `/src/beta`
  with the branch of the upstream merged into it (see "Branch of a stacked
  task")

#### Scenario: Another gate
- **GIVEN** an upstream whose workflow ends in another gate
- **THEN** the dependent waits for it to finish

#### Scenario: A merge column
- **GIVEN** an upstream whose workflow ends in a column with the `merged` gate
- **WHEN** the upstream passes its review
- **THEN** the dependent waits for `finished`

#### Scenario: A landed column
- **GIVEN** an upstream whose workflow ends in a column with the `landed` gate
- **WHEN** the upstream passes its review
- **THEN** the dependent waits for `finished`

### Requirement: Base of the comparison of other tasks
Any other task SHALL compare against its base in effect: the tracking ref of the
remote base only where that ref holds the local base branch. So a merged remote
base is not part of the task's change. A local base branch with a commit that
the tracking ref lacks stands, and so does one with no tracking ref.

#### Scenario: A merged remote base
- **GIVEN** a task that is not linked, whose agent merged the remote base into
  its branch
- **WHEN** its diff is read while the tracking ref holds the local base branch
- **THEN** the diff leaves out the merged remote base

#### Scenario: A named base
- **GIVEN** a task with the named base `feature/search`, which has commits that
  `main` lacks
- **WHEN** the diff of the task is read
- **THEN** it holds only the commits of the task, and none of `feature/search`

#### Scenario: A subtask
- **GIVEN** a parent on the branch `add-search-x1`, which has commits that
  `main` lacks
- **WHEN** the diff of a subtask of it is read
- **THEN** it holds only the commits of the subtask, and none of `add-search-x1`

#### Scenario: A local base ahead of the remote
- **GIVEN** a local base branch ahead of the remote
- **WHEN** the diff is read
- **THEN** it compares against the local base branch

### Requirement: Deletion of a task
The user MAY delete a `failed`, `finished` or `cancelled` task, with a parent or
with none. The deletion SHALL take its sessions, events and usage rows with it,
and leave its parent and the other subtasks of that parent.

#### Scenario: A failed task of an active goal
- **GIVEN** a task that the upgrade made from an `active` goal, with a `failed`
  subtask and another subtask
- **WHEN** the user deletes the failed subtask
- **THEN** the subtask and its sessions are gone
- **AND** the parent and the other subtask stay

#### Scenario: A failed subtask of a task under way
- **GIVEN** an `in_progress` task with a `failed` subtask and another subtask
- **WHEN** the user deletes the failed subtask
- **THEN** the subtask and its sessions are gone
- **AND** the parent and the other subtask stay

#### Scenario: An agent that outlived its task
- **GIVEN** a `failed` task with an agent that still runs
- **WHEN** the user deletes the task
- **THEN** the agent is stopped before the task goes

### Requirement: Deletion after the upgrade
After that upgrade, the deletion of a local task and of a source task SHALL work
as before.

#### Scenario: Deletion after an upgrade
- **GIVEN** an upgraded database
- **WHEN** a local task and a source task are deleted
- **THEN** each deletion succeeds

### Requirement: Cancelled far task
A far task cancelled here, or under a parent that is `finished` or `cancelled`
(see "Cancellation of a task with subtasks", "Task statuses"), SHALL keep that
state whatever its host reports (`hosts`, "Final far task").

#### Scenario: A late report
- **GIVEN** a far task cancelled here
- **WHEN** its host sends updates, also on its return
- **THEN** the task stays `cancelled`

#### Scenario: A cancelled parent
- **GIVEN** a far subtask that the cancellation of its parent cancelled
- **WHEN** its host reports it as `in_progress`
- **THEN** the subtask stays `cancelled`

#### Scenario: A failed parent
- **GIVEN** a far subtask that is `in_progress` under a `failed` parent
- **WHEN** its host reports it as `finished`
- **THEN** the subtask is `finished` (see "Failure of a task with subtasks")

### Requirement: Start of a task with no parent
A local task with no parent SHALL start `ready`: no approval and no other task
gates its start.

#### Scenario: A new local task
- **WHEN** a local task with no parent is created
- **THEN** it is `ready`, and then the agent of its first step starts

### Requirement: No dependencies without a parent
A create of a task with no parent SHALL take no dependency (for a subtask, see
"Dependencies of a subtask").

#### Scenario: Dependencies in the request
- **WHEN** a create of a task with no parent names a dependency
- **THEN** it is refused

### Requirement: Optional workflow
The `workflow` of `POST /v1/tasks` SHALL be optional, and a null one counts as
absent. A create with none takes a workflow as `workflows` says ("Workflow of a
task").

#### Scenario: A null workflow
- **WHEN** a create sends a null `workflow`
- **THEN** it is handled as a create with no workflow

### Requirement: Staffing with no workflow
A task with no workflow SHALL hold exactly one agent with no `step`, and an edit
with any other staffing is refused with a reason.

#### Scenario: Two agents
- **WHEN** an edit of a task with no workflow staffs two agents or an agent with
  a `step`
- **THEN** it is refused with a reason

### Requirement: Cleanup of a finished task with no workflow
A finished task with no workflow SHALL get the cleanup of a task with a
workflow.

#### Scenario: A finished task
- **WHEN** a task with no workflow finishes
- **THEN** it is cleaned up as a task with a workflow is

### Requirement: Optional title
A task with no parent SHALL be accepted without a title, and an empty or
whitespace-only title counts as absent.

#### Scenario: A blank title
- **WHEN** a create sends a blank title
- **THEN** it is handled as a create with no title

### Requirement: Provenance of a title
A title SHALL have stored provenance.

#### Scenario: A title
- **WHEN** a task is created
- **THEN** the store keeps where the title came from

### Requirement: Replacement of a supplied title
When the daemon supplied the title, its owning agent MAY replace it once
(`http-api-event-stream-and-usage`), and SHALL NOT be required to do it.

#### Scenario: A provisional goal title
- **GIVEN** a task that the upgrade made from a goal, with a title from the
  daemon
- **WHEN** the agent of its `plan` step calls the title change
- **THEN** it replaces the title once
- **AND** a second call is refused

#### Scenario: A provisional title
- **GIVEN** a task with no parent, with a title from the daemon
- **WHEN** its owning agent calls the title change
- **THEN** it replaces the title once
- **AND** a second call is refused

#### Scenario: A worker agent title
- **GIVEN** a task with no parent on a far host with a title from the daemon
- **WHEN** its worker agent sets the title
- **THEN** the title reaches both daemons and the branch is unchanged

### Requirement: Repository of a subtask
A new subtask SHALL work in the repository of its parent, but see "Repository of
a linked task".

#### Scenario: No repository in the create
- **WHEN** a subtask is created with no `repo_id`
- **THEN** it works in the repository of its parent

#### Scenario: A different repository
- **GIVEN** a parent that is not linked
- **WHEN** a create of a subtask of it names a `repo_id` that is not the
  repository of the parent
- **THEN** it is refused and no task is made

### Requirement: Subtask in another repository at an upgrade
A task from before the upgrade to one repository for each goal SHALL keep its
own repository until it ends, also where that is not the repository of its
parent.

#### Scenario: A pending task
- **GIVEN** a task from a goal in `/src/alpha` with a `pending` subtask in
  `/src/beta`
- **WHEN** the task starts
- **THEN** its worktree is cut from `/src/beta`

#### Scenario: A running task whose last column has the merged gate
- **GIVEN** a task from a goal in `/src/alpha` with an `in_progress` subtask in
  `/src/beta`, on a last column with the `merged` gate
- **WHEN** its agent lands the branch on the base of `/src/beta` and calls
  `complete_step` with the merge commit
- **THEN** the gate passes on the base of `/src/beta` and the task is `finished`

#### Scenario: A running task whose last column has no gate
- **GIVEN** a task from a goal in `/src/alpha` with an `in_progress` subtask in
  `/src/beta`, on a last column with no gate
- **WHEN** its agent calls `complete_step`
- **THEN** no gate is checked and the task is `finished`

#### Scenario: A retry
- **GIVEN** a task from a goal in `/src/alpha` with a `failed` subtask in
  `/src/beta`
- **WHEN** the task is retried
- **THEN** it keeps the repository `/src/beta`

#### Scenario: A move to another host
- **GIVEN** a task from a goal in `/src/alpha` with a `pending` subtask in
  `/src/beta`
- **WHEN** the task moves to a host that has a checkout of `/src/beta`
- **THEN** its repository on that host is that checkout

### Requirement: Named base of a task
A create of a task with no parent MAY name a base branch, the named base of the
task. A create that names none SHALL be accepted as before.

#### Scenario: A task with a named base
- **GIVEN** a repository with the base branch `main` and a branch `release/2.1`
- **WHEN** the user creates a task with no parent, with the base `release/2.1`
- **THEN** the named base of the task is `release/2.1`

#### Scenario: A task with no named base
- **WHEN** the user creates a task with no parent and names no base
- **THEN** the task is made and has no named base

#### Scenario: A task with no workflow
- **WHEN** the create names a base and no workflow
- **THEN** the task has that named base, and the default workflow of its
  repository

### Requirement: Base in effect of a task with no parent
The base in effect of a task with no parent SHALL be its named base. Where it
has none, it is the base branch of its repository as it is at each use.

#### Scenario: A named base
- **GIVEN** a task with no parent, with the named base `release/2.1`, in a
  repository on `main`
- **THEN** its base in effect is `release/2.1`

#### Scenario: No named base
- **GIVEN** a task with no parent and with no named base, in a repository on
  `main`
- **THEN** its base in effect is `main`

### Requirement: Fixed named base
The named base of a task SHALL NOT change after the create.

#### Scenario: An edit of the repository
- **GIVEN** a task with the named base `feature/search` in a repository on
  `main`
- **WHEN** the base branch of the repository changes to `trunk`
- **THEN** the base in effect of the task is `feature/search`

#### Scenario: A named base with the name of the repository base
- **GIVEN** a task that names `main` in a repository on `main`
- **WHEN** the base branch of the repository changes to `trunk`
- **THEN** the base in effect of the task is `main`

#### Scenario: An edit of a task
- **WHEN** an edit of a task names a base branch
- **THEN** it is refused and the task keeps its base

#### Scenario: A retry
- **GIVEN** a `failed` task with the named base `release/2.1`
- **WHEN** it is retried
- **THEN** its named base is `release/2.1`

## REMOVED Requirements

### Requirement: No numbers about the plan
**Reason**: The plan document goes, and a task with subtasks takes the place of
a goal with tasks.
**Migration**: See "No cap on the subtasks of a task".

### Requirement: Cancellation of a goal
**Reason**: The store holds no goal: a task with no parent does the work of a
goal, and its subtasks are the tasks of the goal.
**Migration**: See "Cancellation of a task with subtasks".

### Requirement: Reason on the tasks of a cancelled goal
**Reason**: The store holds no goal: a task with no parent does the work of a
goal, and its subtasks are the tasks of the goal.
**Migration**: See "Reason on the subtasks of a cancelled task".

### Requirement: Deletion of a goal
**Reason**: The store holds no goal: a task with no parent does the work of a
goal, and its subtasks are the tasks of the goal.
**Migration**: See "Deletion of a task with subtasks".

### Requirement: Title of a goal task
**Reason**: A task of a goal is a subtask.
**Migration**: See "Title of a subtask".

### Requirement: Repository of a goal
**Reason**: The store holds no goal: a task with no parent does the work of a
goal, and its subtasks are the tasks of the goal.
**Migration**: See "Repository of a task".

### Requirement: No base of its own for a goal task
**Reason**: A task of a goal is a subtask.
**Migration**: See "No base of its own for a subtask".

### Requirement: Base in effect of a goal task
**Reason**: A task of a goal is a subtask, and a subtask works from the branch
of its parent.
**Migration**: See "Base in effect of a subtask".

### Requirement: Goal statuses
**Reason**: The store holds no goal: a task with no parent does the work of a
goal.
**Migration**: The statuses of a task apply (see "Task statuses"). The upgrade
gives each goal the status of a task (see "Status of a task from a goal", "Goal
in planning at the upgrade").

### Requirement: Terminal goal statuses
**Reason**: The store holds no goal: a task with no parent does the work of a
goal.
**Migration**: See "Terminal task statuses".

### Requirement: Opening status of a goal
**Reason**: The store holds no goal: a task with no parent does the work of a
goal.
**Migration**: A task with no parent starts `ready` (see "Start of a task with
no parent"). The first steps of its workflow do the planning.

### Requirement: Sessions of a new goal
**Reason**: The store holds no goal: a task with no parent does the work of a
goal.
**Migration**: Only the agent of the current step of a task works (`workflows`,
"Work of the current column").

### Requirement: Approval of the plan makes the goal active
**Reason**: The plan document goes. The `approved` gate of a step holds the
approval of the user.
**Migration**: See `workflows`, "Approval of a step". A goal in `planning` is
cancelled at the upgrade, and a new task on `specification` takes its place (see
"Goal in planning at the upgrade", "New task for a goal in planning").

### Requirement: Approval of the plan starts the tasks
**Reason**: The plan document goes. The subtasks of a task start when their
fan-out step is passed.
**Migration**: See "Start of a subtask", and `workflows`, "Pass of a fan-out
step".

### Requirement: Completion of a goal
**Reason**: A task ends by its workflow, and no call completes it.
**Migration**: A task finishes from its last step (see "Finish through
complete_step", "Finish by the user or by the daemon"). A task that the upgrade
made from an `active` goal finishes when each of its subtasks is `finished` or
`cancelled` (`workflows`, "End of a fan-out step").

### Requirement: Completion with an unfinished task
**Reason**: No call completes a task with subtasks. Its fan-out step waits for
them.
**Migration**: See `workflows`, "End of a fan-out step" and "Failed subtask of a
fan-out step".

### Requirement: No completion by the daemon
**Reason**: The steps of the workflow, with their gates, now judge the work. The
daemon ends a fan-out step when each subtask is `finished` or `cancelled`, and
the later steps judge the whole.
**Migration**: See `workflows`, "End of a fan-out step". To keep a task from a
goal open, keep one of its subtasks open, or create a new one.

### Requirement: Completion in one transaction
**Reason**: No call completes a task with subtasks.
**Migration**: See `workflows`, "End of a fan-out step in one transaction".

### Requirement: Task without a goal
**Reason**: Each task that the user creates is a task with no parent, and no
goal exists to make.
**Migration**: See "Parent of a task" and "Start of a task with no parent".

### Requirement: Task rules without a goal
**Reason**: There is one kind of task. The rules of cancel, retry and cleanup
apply to a task with a parent and to a task with none.
**Migration**: See "Who cancels a task", "Retry of a failed task", and
`workflows`, "Walk of a task".

### Requirement: Workflow of a goal task
**Reason**: A task of a goal is a subtask, and a subtask takes the subflow of
its fan-out step.
**Migration**: See "Steps of a subtask".

### Requirement: Title of a task without a goal
**Reason**: "Optional title" states it for a task with no parent.
**Migration**: See "Optional title".

### Requirement: Named base of a goal
**Reason**: The store holds no goal: a task with no parent does the work of a
goal.
**Migration**: See "Named base of a task". The task that the upgrade makes from
a goal keeps the named base of the goal (see "Goal at the upgrade").

### Requirement: Base in effect of a goal
**Reason**: The store holds no goal: a task with no parent does the work of a
goal.
**Migration**: See "Base in effect of a task with no parent".
