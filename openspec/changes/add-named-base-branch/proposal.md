# Proposal

## Why

The base branch is a field of the registered repository, so each task starts from
that one branch and lands on it. A user who works on a feature branch or a release
branch has to register the same checkout a second time, and the forge integration
can be on for only one of the two registrations. A base that the user names on the
work itself removes that detour.

## What Changes

- A create of a goal, and a create of a task without a goal, can name a base
  branch. Work with no named base uses the base branch of its repository, as
  today.
- Each task of a goal uses the base of its goal, and takes none of its own.
- The start, the stacked start, the base merge, the diff, the gates, the landing,
  the request and the briefings use the base in effect.
- The named base is fixed at the create.
- The daemon checks the name with `git check-ref-format --branch`, and refuses a
  name that fails.
- A named base that only the remote has becomes a local branch. A named base that
  exists nowhere is made from the base branch of the repository, and pushed where
  the forge integration is on.
- A landing on a base that the remote lacks makes the branch on the remote.
- The cleanup of a finished task keeps its branch while unfinished work uses that
  branch as its named base.
- `goal create` and `task create` get `--base`, and the New dialog gets the field
  `Base branch`. The views of a goal and of a task show the base in effect.
- The source sends the named base to a worker. A worker that does not advertise
  `named-base-v1` gets no task with a named base.
- The text of "Tasks under way after a base branch edit" now says what the daemon
  does: a task under way with no named base follows the new base of its
  repository. It said that such a task keeps its base.

In scope: goals and goal-less tasks, on `local` and on a worker, in the API, the
CLI and the desktop app.

Out of scope:

- a branch that Ariadne makes for each goal by itself
- a base for one task of a goal
- the rules of the repository registration, and the pairing of repositories between
  hosts
- the deletion of a base that Ariadne made
- a push of a base by the create where the forge integration is off
- a list, a search or a completion of branch names
- a base in the Session kind of the New dialog

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `goal-and-task-lifecycle`: the named base, the base in effect, and the base of a
  stacked task and of a linked task.
- `repositories-branches-and-worktrees`: the check, the lookup, the creation and
  the push of a named base, the start from it, the edit of the repository base, and
  the cleanup.
- `workflows`: the base of the gates, of the landing and of the base merge.
- `pull-requests`: the base of a request that a task opens.
- `reviewing-a-request`: the base of such a request when the forge does not answer.
- `scheduler-attention-and-watchdogs`: the base of the first worktree of a moved
  task.
- `prompts-and-simplified-technical-english` and `planning-a-goal`: the base in the
  briefings.
- `plan-documents`: the check of a far host that a plan names.
- `http-api-event-stream-and-usage`: `base_branch` of the requests and the answers.
- `command-line-interface`: `--base` and the views.
- `desktop-app`: the field of the New dialog and the views.
- `hosts`: the capability, the draft, the worker and the move.

Read, and with no change: `forge-integration` (the integration and its remote stay
as they are), `daemon-link` (the digest and the pairing read the base of the
repository alone, and the new capability belongs to `hosts`), `explanations` (its
range comes from the task reads) and `mcp-tool-surface` (`get_task` gives the
`TaskDto` with its new field, and no tool takes a base).

## Impact

- `crates/ariadne-api`, `crates/ariadne-store` with a migration and the `merge`
  skill, `crates/ariadne-daemon` and `crates/ariadne-cli`.
- `ui/src/features/new/`, `goals/` and `tasks/`, `ui/src/events/` and the generated
  API schema.
- `docs/cli.md`, `docs/how-it-works.md`, `docs/hosts.md` and `docs/forge.md`.
- The remote of the user: a create can push a new branch, and a landing can make
  one.
