# Proposal

## Why

Ariadne has two kinds of work. A goal has an orchestrator, a plan document and
tasks, and a task without a goal has none of them. Each kind has its own create,
its own screens, its own commands and its own rules, and the user picks the kind
before the work is clear. The plan document says which tasks to run, and says
nothing that a test can check about what the product will do.

A workflow is also a fixed line of agent columns. It cannot wait for a person, and
it cannot split work into parts that run on their own branches. So the planning of
a goal lives outside the workflow, in code and in prompts that no user can change.

This change makes the specification the plan. The user creates one thing, a task,
and the task runs a workflow. The workflow language gains what the flow of a goal
needs, so that the default workflow can write a specification, wait for the
approval of the user, build the parts as subtasks, validate the result and land it.

## What Changes

The intent in one sentence: Ariadne runs each piece of work as one task on a
workflow, and the default workflow is specification-first.

- **One kind of work.** A task is the one thing that a user creates. A task can
  have subtasks, and a subtask can have subtasks of its own. **BREAKING**: goals go,
  with their statuses, their routes, their commands, their tools and their screens.
- **The workflow language.** A workflow is an ordered list of steps.
  - An agent step is the column of today.
  - An agent step can hold a subflow, which is a list of steps. It then fans
    out: its agent creates subtasks, and each subtask runs the subflow.
  - A parallel step runs its members at the same time, each with one agent.
  - A failure of a step goes back to the nearest agent step above it. No key
    names another target.
  - A list of steps can include another workflow by its name: the steps of
    that workflow are copied in.
  - The `landed` gate passes when the task is on its landing target.
  - The `approved` gate makes a step wait for the user after its agent passes it.
    The user approves the step, or sends it back with a note.
- **The document format.** A workflow document is YAML: a `name`, a
  `description` and a list of `steps`, with the `subflow` of a fan-out step and
  the `parallel` list of a parallel step nested under it. **BREAKING**: the
  text form of today goes. The upgrade converts each stored document, and each
  keeps its columns. A save in the old form is refused.
- **The task tree.** A subtask works on a branch that starts at the branch of its
  parent, and it lands on that branch by a squash merge. A task with no parent
  lands on its base branch, as its repository says.
- **Two repository options.** `landing` is `merge` or `pr`, and says how a task
  with no parent lands. `specification` names the specification tool, and
  `openspec` is its one value.
- **The shipped workflows.** Ariadne ships `specification`, the default, and
  `develop-review-land`. **BREAKING**: they replace `develop-review-merge` and
  `develop-review-pr`. The `landing` option now holds the difference between the
  old two.
- **The specification flow.** A specification agent writes the specification on
  the branch of the task. A review agent reviews it, and the user approves it. A
  planning agent, with the `orchestration` skill, then creates and staffs the
  subtasks, so that each item of the work list is in one subtask, and attends
  them. A validation agent
  validates the whole branch, and a failure goes back to the planning agent.
  After a pass, the validation agent closes the specification, and the task
  lands. The last landing squashes the whole branch. **BREAKING**: the plan
  document goes.
- **The specification tool.** Ariadne runs one pinned OpenSpec version through
  `npx`. The specification agent initializes a repository that has no `openspec/`
  folder, and `ariadne doctor` reports a host with no Node.
- **The upgrade.** Each goal becomes a task, and each task of a goal becomes a
  subtask of it. A goal in planning is cancelled, and a new task on the
  `specification` workflow takes its place. Each stored workflow document becomes
  YAML. Each repository gets its two options. A name of a removed workflow moves to
  its replacement. A database is converted in place, and no row of work is lost.
- **Other hosts.** A subtask can run on another host: it starts from the branch of
  its parent through the remote, lands on it there, and the parent gets the squash
  before the subtask is `finished`. A task that names a host runs there with each
  of its subtasks. **BREAKING**: a host of the release before gets no new task and
  no workflow until its update, and the path of linked goals goes.
- **The surfaces.** The API, the CLI, the agent tools and the desktop app name
  tasks and subtasks only. The desktop app has one New dialog with one form, a Tasks
  board that shows the tree, the approval of a step in the task panel, and a
  workflow editor for YAML and the new parts. **BREAKING**: each `/v1/goals` route,
  each `ariadne goal` command and the filters `goal` and `no_goal` go, with no alias.

Pull request reviews and babysits do not change.

In scope: the engine, the store, the API, the CLI, the agent tools, the prompts and
skills, the desktop app and the manual, on `local` and on a worker host.

Out of scope:

- a second specification tool, and a "no tool" value of `specification`
- a dependency between two tasks that have no parent
- a cap on the number of subtasks or on the depth of the tree
- a retry that starts at the step that failed, and not at the first step
- a member of a parallel step that is a sequence of steps, or that commits
- a second document format, and a command that converts a workflow file outside
  the catalog
- the removal of the copy that a landing of a subtask leaves on the remote
- a new folder name for a capability that has `goal` in its name
- a subtask on another host than its parent, where that parent is on a worker host
- a new task or a workflow between two daemons on two releases

## Capabilities

### New Capabilities

- `specification-tools`: the specification tool of a repository, the pinned
  OpenSpec, the skill that an agent gets for it, the initialization of a
  repository, the validation and the close of a specification, and the check of
  `ariadne doctor`.

### Modified Capabilities

The model, which the first deltas of this change state:

- `workflows`: the YAML form of a document, the conversion of each stored
  document, the forms of a step, the target of a failure, the include of a workflow,
  the `landed` gate, the worktree of a parent at the landing of a subtask, the
  `approved` gate, the step moves and their records, the steps that a task
  saves, and the upgrade of the removed workflows.
- `goal-and-task-lifecycle`: the task tree, the base in effect and the landing of a
  subtask, the start and the end of a subtask, the cancellation and the deletion of
  a task with subtasks, and the upgrade of each goal and of each task.
- `repositories-branches-and-worktrees`: the two options, the default workflow, the
  worktree of a subtask, the cleanup at the end of a parent, and the upgrade of each
  repository.

The flow, which later deltas of this change state:

- `workflows`: the two shipped workflows, step by step.
- `planning-a-goal`: the agent of `specify`, which writes the specification and
  asks the user, and the agent of `plan`, which creates the subtasks and attends
  them.
- `plan-documents`: each requirement goes, and the change says what replaced it.
- `skills-and-staffed-agents`, `prompts-and-simplified-technical-english` and
  `mcp-tool-surface`: the changed skills, prompts and tools.
- `needs-attention` and `scheduler-attention-and-watchdogs`: the item of a task
  that waits for its approval, and the wake of the agent of a fan-out step.
- `install-service-and-release` and `pull-requests`: an installer that needs no
  Node, and the request of a task with subtasks.
- `acp-runtime`, `agent-launch`, `posts-to-a-session`, `models-effort-and-pins`,
  `explanations` and `agent-install`: no plan mode, and each requirement that
  named a goal names the task.

The surfaces and the hosts, which the last deltas of this change state:

- `http-api-event-stream-and-usage`, `command-line-interface` and `desktop-app`:
  the routes, the events, the commands and the screens for tasks, subtasks,
  approvals and repository options.
- `hosts` and `daemon-link`: how a subtask runs on another host, what host sync
  carries, and what two releases do on one link.
- `specification-tools`, `mcp-tool-surface`, `posts-to-a-session`,
  `planning-a-goal` and `scheduler-attention-and-watchdogs`: their rules for a
  task on another host.
- `goal-and-task-lifecycle`, `workflows` and
  `repositories-branches-and-worktrees`: the requirements about linked goals, far
  tasks and worker drafts, which depend on the host protocol.
- Each other capability that names a goal: `babysitting-a-request-by-hand`,
  `forge-integration`, `issues-and-goals`, `metrics`, `reviewing-a-request` and
  `sessions-terminals-and-logs`.

## Impact

- `crates/ariadne-core`: the parser of the workflow document, with a YAML parser as
  a new dependency. The reader of the old form stays for the conversion alone.
- `crates/ariadne-store`: migrations for the parent of a task, the saved steps, the
  repository options and the conversion of each goal; the shipped workflows, skills
  and prompts.
- `crates/ariadne-daemon`: the step moves, the scheduler, the gates, the briefings,
  host sync and the daemon link.
- `crates/ariadne-api` and `crates/ariadne-cli`: the routes, the DTOs and the
  commands. **BREAKING**: each goal route, command and tool goes.
- `ui/`: the New dialog, the board, the task panel and the workflow editor, which
  reads YAML.
- `docs/` and `AGENTS.md`: the manual and the loop of a goal with more than one
  task.
- The database of each user: the upgrade converts it in place.
- A workflow file of a user outside the catalog: it is refused until it is YAML.
- The remote of the user: the landing of a subtask pushes the branch of its parent,
  as a landing on a named base does today.
