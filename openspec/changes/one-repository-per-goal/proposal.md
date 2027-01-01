## Why

A goal holds a list of repositories, but each task works in one repository, and
the orchestrator, the default workflow and the permission mode come from the
first one of the list. So each part of the system needs a rule for "the first
repository" and a rule for "another repository of the goal", and a user cannot
see which repository decides. One repository for each goal removes both kinds of
rule.

## What Changes

- A goal has exactly one repository. Work in two repositories is two goals.
- **BREAKING**: `POST /v1/goals` takes `repository_id`, a required string, and
  refuses `repository_ids`.
- **BREAKING**: a `GoalDto` has `repository`, one `RepositoryDto`, in place of
  the list `repos`.
- **BREAKING**: `ariadne goal create` takes `--repo` one time.
- **BREAKING**: a `Repository:` line of a plan document is a problem. Each task
  of a plan works in the repository of the goal.
- The orchestrator, the default workflow, the permission mode and the `repo`
  label of a goal come from its one repository.
- A repeated create of a linked goal adds no repository. An `active`
  linked goal accepts a linked task in each repository that its daemon has
  registered.
- The upgrade keeps the first repository of each goal, by path and then base
  branch. A task that is already in another repository runs to its end there.
- The New dialog and the goal panel of the desktop app show one repository.

In scope: the goal, its API, its store, the plan document, the CLI, the desktop
app and the send of a legacy far task.

Out of scope: the `repo_id` of a task, the tasks with no goal, the forge match
of the repositories of two hosts, and a change of the repository of a goal after
its creation.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `goal-and-task-lifecycle`: one repository of a goal, the upgrade, the
  repository of a goal task and of a linked task, and the repeated create of a
  linked goal.
- `planning-a-goal`: the place, the briefing and the default workflow of the
  orchestrator.
- `plan-documents`: no `Repository:` line, and the repository of each task.
- `workflows`: the default workflow of a goal, with no order of repositories.
- `acp-runtime`: the permission mode of an orchestrator.
- `repositories-branches-and-worktrees`: the default workflow and the checkout of
  an orchestrator.
- `hosts`: the request of a linked goal, and the exceptions of the goal request and
  the goal answer to the compatibility rules.
- `metrics`: the `repo` label of a goal.
- `prompts-and-simplified-technical-english`: the repository in the briefing of
  the orchestrator.
- `command-line-interface`: `--repo` of `goal create`.
- `http-api-event-stream-and-usage`: `repository_id` and `repository`.
- `forge-integration`: the forge of the repository of a goal.
- `desktop-app`: the repository field of a new goal, the form of a new task, the
  saved choices, the goal panel and the goal line.

## Impact

- `crates/ariadne-api`, `crates/ariadne-store` with a migration,
  `crates/ariadne-daemon`, `crates/ariadne-cli` and `crates/ariadne-core`.
- `ui/src/features/new/`, `goals/` and `tasks/`, and the generated API schema.
- `bench/performance-review/make_home.py`, which reads the table that goes.
- The pages `docs/how-it-works.md`, `docs/workflows.md`, `docs/permissions.md`
  and `docs/cli.md`.
- Each API client that creates or reads a goal, and each host of a daemon: a
  daemon and its hosts need the same release to send a legacy far task.
