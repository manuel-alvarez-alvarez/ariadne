# Spec Delta

## ADDED Requirements

### Requirement: Repository of a goal
A goal SHALL have exactly one repository.

#### Scenario: A new goal
- **WHEN** a goal is created in a repository
- **THEN** the goal has that repository and no other

#### Scenario: A create with no repository
- **WHEN** a goal create names no repository
- **THEN** it is refused and no goal is made

### Requirement: Repository of a goal at an upgrade
The upgrade to one repository for each goal SHALL keep, for each goal, the first
of its repositories in the order of path and then base branch.

#### Scenario: A goal with two repositories
- **GIVEN** a database with a goal in `/src/alpha` and `/src/beta`
- **WHEN** the daemon upgrades it
- **THEN** the repository of the goal is `/src/alpha`
- **AND** the repository `/src/beta` stays registered

#### Scenario: One path with two base branches
- **GIVEN** a database with a goal in `/src/alpha` on `main` and in `/src/alpha`
  on `dev`
- **WHEN** the daemon upgrades it
- **THEN** the repository of the goal is `/src/alpha` on `dev`

#### Scenario: A goal with one repository
- **GIVEN** a database with a goal in one repository
- **WHEN** the daemon upgrades it
- **THEN** the goal keeps that repository

### Requirement: Repository of a new goal task
A new task of a goal SHALL work in the repository of the goal, but see
"Repository of a linked task".

#### Scenario: No repository in the create
- **WHEN** a task of a goal is created with no `repo_id`
- **THEN** it works in the repository of the goal

#### Scenario: A different repository
- **GIVEN** a goal that is not linked
- **WHEN** a task create in it names a `repo_id` that is not the repository of
  the goal
- **THEN** it is refused and no task is made

### Requirement: Repository of a linked task
The create of a task with an `origin_task_id` SHALL NOT be refused because its
registered repository is not the one of the linked goal. Each other check of the
create stays (see "New task in an ended linked goal", "One task for each origin
task"). The origin daemon can hold a task from before the upgrade in a repository
that is not the one of its goal.

#### Scenario: A task in a different repository
- **GIVEN** an `active` linked goal in the repository `widgets`
- **WHEN** a create with a new `origin_task_id` names the registered repository
  `gadgets`
- **THEN** the task is created in `gadgets`
- **AND** the repository of the linked goal is still `widgets`

#### Scenario: A different repository in an ended linked goal
- **GIVEN** a linked goal in the repository `widgets` that ended
- **WHEN** a create with a new `origin_task_id` names the registered repository
  `gadgets`
- **THEN** it answers `409` and no task is made

#### Scenario: A repeated create in an ended linked goal
- **GIVEN** a linked goal in the repository `widgets` that ended, with a task in
  `gadgets`
- **WHEN** the create of that task is repeated
- **THEN** it answers `200` with that task and starts nothing

### Requirement: Goal task in another repository at an upgrade
A task from before the upgrade to one repository for each goal SHALL keep its
own repository until it ends, also where that is not the repository that its
goal keeps.

#### Scenario: A pending task
- **GIVEN** an upgraded goal in `/src/alpha` with a `pending` task in
  `/src/beta`
- **WHEN** the task starts
- **THEN** its worktree is cut from `/src/beta`

#### Scenario: A running task whose last column has the merged gate
- **GIVEN** an upgraded goal in `/src/alpha` with an `in_progress` task in
  `/src/beta`, on a last column with the `merged` gate
- **WHEN** its agent lands the branch on the base of `/src/beta` and calls
  `complete_step` with the merge commit
- **THEN** the gate passes on the base of `/src/beta` and the task is `finished`

#### Scenario: A running task whose last column has no gate
- **GIVEN** an upgraded goal in `/src/alpha` with an `in_progress` task in
  `/src/beta`, on a last column with no gate
- **WHEN** its agent calls `complete_step`
- **THEN** no gate is checked and the task is `finished`

#### Scenario: A retry
- **GIVEN** an upgraded goal in `/src/alpha` with a `failed` task in `/src/beta`
- **WHEN** the task is retried
- **THEN** it keeps the repository `/src/beta`

#### Scenario: A move to another host
- **GIVEN** an upgraded goal in `/src/alpha` with a `pending` task in
  `/src/beta`
- **WHEN** the task moves to a host that has a checkout of `/src/beta`
- **THEN** its repository on that host is that checkout

## MODIFIED Requirements

### Requirement: Dependencies that keep the wait for finished
A dependency on a host, a dependency whose repository is not the one of the task,
or a workflow that ends in another gate, SHALL keep the wait for `finished`: its
branch is not in the task's repository. Two tasks of one goal differ in
repository only where one is from before the upgrade (see "Goal task in another
repository at an upgrade").

#### Scenario: Another repository
- **GIVEN** a task in the repository of its goal, and an upstream from before the
  upgrade in another repository
- **THEN** the dependent waits for it to finish

#### Scenario: Two old tasks in one other repository
- **GIVEN** an upgraded goal in `/src/alpha`, and two tasks of it in `/src/beta`
  on the same host, one of which depends on the other
- **AND** a workflow that ends in a `request-merged` column
- **WHEN** the upstream passes its review and is in that last column
- **THEN** the dependent starts on the branch of the upstream

#### Scenario: Another gate
- **GIVEN** an upstream whose workflow ends in another gate
- **THEN** the dependent waits for it to finish

#### Scenario: A merge column
- **GIVEN** an upstream whose workflow ends in a column with the `merged` gate
- **WHEN** the upstream passes its review
- **THEN** the dependent waits for `finished`

### Requirement: Repeated create of a linked goal
A create whose origin goal has an `active` linked goal SHALL answer `200` with
the oldest such goal.

#### Scenario: A lost answer
- **GIVEN** the answer of a linked goal create was lost, and that goal is still
  `active`
- **WHEN** the create is repeated
- **THEN** it answers `200` and makes no second goal

#### Scenario: Two active linked goals
- **GIVEN** two `active` linked goals of one origin goal
- **WHEN** a create for that origin goal arrives
- **THEN** it answers with the oldest

#### Scenario: Another repository in the repeated create
- **GIVEN** an `active` linked goal in the repository `widgets`
- **WHEN** a repeated create names the repository `gadgets`
- **THEN** it answers `200` with that goal, whose repository is still `widgets`

## REMOVED Requirements

### Requirement: Repositories of a repeated create
**Reason**: A goal has exactly one repository, so a repeated create has none to
add.

**Migration**: A repeated create answers the linked goal as it is ("Repeated
create of a linked goal"). A linked task names its own repository ("Repository
of a linked task").
