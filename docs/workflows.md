# Workflows

A workflow is a linear kanban of columns. Every goal runs on one: each task
of the goal is staffed one agent per column, except a column that runs in
another column's session, and it walks the columns on one
branch, in one worktree, until the last column's gate lets it finish.

Ariadne ships two workflows. [`specification`](#the-specification-workflow) is
for a change of behavior, and
[`develop-review-land`](#the-develop-review-land-workflow) is for a small change.
A pull request review or babysit runs on no workflow: it is
[one task with one fixed column](#pull-request-reviews-and-babysits).
`ariadne workflow` manages the catalog the way `ariadne skill` manages
skills: a shipped workflow is reset rather than deleted, and one of your own
is deleted rather than reset.

## The document

A workflow is a YAML document. It names itself and lists its steps, and each
step is one column of the board:

```yaml
name: develop-review-land
description: For a small change that needs no specification. One agent builds it, one agent reviews it, and it lands.
steps:
  - id: develop
    title: Develop
    description: Build the task on its branch and commit it.
    skills: [coding]
    ranks: [fast, balanced, frontier, flagship]
    gate: committed
  - id: review
    title: Review
    description: Judge the change against the task and the repository rules. Fail the step with the changes to make.
    skills: [code-review]
    ranks: [balanced, frontier, flagship]
  - id: land
    title: Land
    description: Land the task on the base branch, as the repository says.
    session: develop
    gate: landed
```

The top of the document has three keys:

| Key | What it holds |
| --- | --- |
| `name` | The name of the workflow, in kebab case. Required. |
| `description` | What the workflow is for. `ariadne workflow ls` and the pickers show it. |
| `steps` | The list of steps, with one step or more. Required. |

A step has these keys. Only `id` is required:

| Key | What it holds |
| --- | --- |
| `id` | The name of the step in its own list, in kebab case. |
| `title` | The title on the board. Without it, the board shows the `id`. |
| `description` | What the agent of the step does. |
| `skills` | The list of skills that the agent loads. Only a step with a `subflow` can name `orchestration`. |
| `ranks` | The [capability band](#capability-bands): one or more of `fast`, `balanced`, `frontier`, `flagship` and `local`. |
| `session` | The `id` of an earlier step of the same list. The step runs in the [session of that step](#shared-sessions), so it takes no `ranks`. |
| `gate` | What must be true before the next step starts: one [gate](#gates), or a list. |
| `subflow` | The steps of each subtask. See [A step with subtasks](#a-step-with-subtasks). |
| `parallel` | The members of the step. See [A parallel step](#a-parallel-step). |

An entry of the list can also be an [include](#an-include) in place of a step.

Ariadne reads the document in a strict way:

- Each value is read as its text, so `title: no` is the title `no`.
- A text can go over more than one line, and each run of white space in it
  is one space.
- A list has the form `[a, b]` or one `- a` line for each entry.
- An anchor, an alias, a tag, an unknown key and a key that stands two times
  are refused.
- A comment stays in the document, and changes nothing.

Each refusal names the line of the document and what is wrong with it.

### A step with subtasks

A step with a `subflow` splits its task into subtasks. Each subtask runs the
steps of the `subflow`, and can have subtasks of its own where one of them has a
`subflow` too. That list is a scope of its own: an `id` in it can be
the same as one in the list above, and a `session` names a step of the same
list. Such a step takes no gate that waits for a landing.

```yaml
name: plan-and-build
description: Split a change into subtasks, and check the whole.
steps:
  - id: plan
    title: Plan
    description: Split the change, and staff each part.
    ranks: [frontier]
    subflow:
      - id: develop
        title: Develop
        skills: [coding]
        ranks: [fast, balanced]
        gate: committed
      - id: review
        title: Review
        skills: [code-review]
        ranks: [balanced]
  - id: validate
    title: Validate
    description: Check the whole change.
    skills: [code-review]
    ranks: [frontier]
```

The agent of such a step is the orchestrator of the subtasks. It works in the
worktree of the task, as each other step agent does, and it has the task tools
of an orchestrator. A task with such a step runs on the daemon that made it,
unless you name a host for it. Each subtask can run on another host. See
[Subtasks on other hosts](hosts.md#subtasks-on-other-hosts).

The step runs in this order:

1. The agent creates one subtask for each part, with its ticket, its staffing
   and its dependencies. It gives one agent for each step of the `subflow`. No
   subtask starts yet.
2. The agent calls `complete_step`. That call passes the step, and the task then
   waits for its subtasks. Where the step has the `approved` gate, your approval
   is the pass.
3. Each subtask starts when its dependencies are finished. It gets a branch and
   a worktree of its own, cut from the branch of its parent.
4. A step of the `subflow` with the `landed` gate squashes the subtask onto the
   branch of its parent. Where the repository has a remote, the agent of the
   subtask pushes the squash to that branch there first. It then fast-forwards
   the branch in the worktree of the parent. A file of the parent that blocks
   the fast-forward holds the subtask on that step, and the refusal says so.
   For a subtask on another host, the daemon takes the squash into that worktree
   itself.
5. The daemon ends the step when each subtask is `finished` or `cancelled`. A
   step with no subtask ends at its pass.

A failed subtask does not end the step. The daemon tells the agent of the step
one time, with the title of the subtask and the reason. That agent retries the
subtask, changes and retries it, or cancels it. While the task waits, the agent
is not nudged, and `complete_step` is refused. `fail_step` moves the task to the
step before, and leaves each subtask as it is.

When the task comes back to the step, its agent is briefed again and can add
subtasks. Each earlier subtask still counts.

A task and its subtasks are one tree. A cancel of a task cancels each subtask
below it that has not ended. A delete takes the subtasks with it, and is refused
while one of them has not ended. The end of a task removes the worktree of each
subtask and deletes no branch. A skill that the saved steps of an open task name
cannot be deleted. See [Work with subtasks](cli.md#work-with-subtasks) for the
commands.

### A parallel step

A step with `parallel` has two members or more, and one agent works each
member at the same time. A member takes `id`, `title`, `description`,
`skills` and `ranks`. The step itself takes `id`, `title` and `description`
alone. The first step of a list cannot be a parallel step.

```yaml
name: two-reviews
description: Build a change, and review it from two sides.
steps:
  - id: develop
    title: Develop
    skills: [coding]
    gate: committed
  - id: reviews
    title: Reviews
    parallel:
      - id: correctness
        title: Correctness
        skills: [code-review]
        ranks: [frontier]
      - id: architecture
        title: Architecture
        skills: [architecture-review]
        ranks: [frontier]
```

The step runs in this order:

1. The agent of each member starts when the task enters the step. Each member
   has an agent and a session of its own, and all of them work in the one
   worktree of the task. The briefing of a member names its
   own part alone.
2. A member ends with its own `complete_step` or `fail_step`. Its report stays
   with the task, and the other members work on. A failure does not stop them.
3. The step ends when each member ended. Where each one completed, the task
   moves to the next step, and the agent there reads each report. Where one
   failed, the task goes back to the nearest step above that is not a parallel
   step, with the report of each failed member and no other.

When the task comes to the step again, each member runs again, also one that
completed before.

Staff each member as you staff a step, by its `id`: `--agent
correctness=MODEL`. The parallel step itself takes no agent. The board stacks the
members in one mark, and the task panel has a row for each one with its state,
its model and its session. `ariadne task inspect` prints a line for each member,
and `ariadne task attach <task-id> --step correctness` opens its console.

### An include

An entry with `include` stands for the steps of another workflow of the
catalog. It takes no other key. An `id` still stands one time in the list
after the steps are put in, and a later `session` can name an included step.

```yaml
name: review-and-announce
description: The usual flow, with a note at the end.
steps:
  - include: develop-review-land
  - id: announce
    title: Announce
    description: Write what changed for the users.
    session: develop
```

A task copies the included steps when it is created, and runs them as its own:
it staffs each one that takes an agent, and nothing on the board names the
include. A later edit of the included workflow changes no task that exists. A
create is refused where the steps no longer fit together, and the refusal names
the line of the include.

A save is refused where the included workflow does not exist, where includes
lead back to the document, and where the change breaks a workflow that
includes this one. An included workflow cannot be deleted.

### What a goal does not run

A task runs each form above. A goal runs no `subflow`, no `parallel` list and no
`include`. A create of a goal on such a workflow is refused, and the refusal
names the part. Create a task on the workflow.

### A document of an earlier release

Earlier releases had a text form that started with `workflow <name>`. The
upgrade writes each stored document again in YAML, with the same columns. The
text form is refused after that.

A stored document that broke the rules of the text form stays as it is.
`ariadne workflow ls` and the Workflows screen mark it and show its refusal.
No goal and no task runs on it until you save a YAML document over it.

A [host](hosts.md) of an earlier release gets no workflow from this one.
Update Ariadne on that host.

## The specification workflow

`specification` is the default workflow of a repository that names none. A task
on it gets a specification first, which you approve. Subtasks then build it, and
a validation proves the result before the task lands. `ariadne workflow show
specification` prints the document. It has five steps:

| Step | Who works it | What it does | What ends it |
| --- | --- | --- | --- |
| `specify` | An agent with `spec-writing` | It asks you each open point, writes the specification with the tool of the repository, and commits it on the branch of the task. | The gate `committed`. |
| `review-spec` | An agent with `spec-review` | It judges the specification. A failure returns the task to `specify`. | [Your approval](#approval-of-a-step). A send back returns the task to `specify` with your note. |
| `plan` | An agent with `orchestration`, on the orchestrator seat | It creates and staffs one subtask for each part of the work list, and attends them. It writes no file and makes no commit. | Each subtask is finished or cancelled. |
| `validate` | An agent with `validation` | It runs the full checks and judges each requirement. A failure returns the task to `plan`, and the orchestrator creates subtasks for the defects. After a pass, it closes the specification and commits. | The gate `committed`. |
| `land` | The session of `specify` | It lands the task as the repository says. | The gate `landed`. |

Each subtask runs `develop`, `review` and `land`, as
[A step with subtasks](#a-step-with-subtasks) says, and lands on the branch of
the task. The task has four agents and four sessions. Ariadne adds the skill of
the [specification tool](configuration.md#options-of-a-repository) to each
agent that reads or writes the specification, and the skill of the landing to
the agent of `specify`.

No agent of this workflow is in plan mode, and none writes a plan document. The
specification is the plan, and you approve it at `review-spec`.

A goal cannot run on `specification`, as
[What a goal does not run](#what-a-goal-does-not-run) says. Name
`develop-review-land` for a goal, or set it as the default of the repository.

## The develop-review-land workflow

`develop-review-land` is the document shown above. Its `land` column lands the
task as the repository says. The column runs in the `develop` session, so a task has two
agents and two sessions: one for `develop` and `land`, and one for `review`.
When `review` fails the step back to `develop`, the develop session continues.

The [landing option](configuration.md#options-of-a-repository)
of the repository has two values:

| Landing | What the `land` column does | Skill | When the task finishes |
| --- | --- | --- | --- |
| `merge` | It squashes the task onto its base branch, pushes, and fast-forwards your checkout. | `merge` | The merge commit is on the base branch. |
| `pr` | It pushes the branch, opens a request, and keeps it. | `pr-babysit` | The request merges. |

Ariadne adds the skill of the landing to the agent that works the column. The
workflow names neither skill.

A task takes its landing from the repository when it is created, and keeps it.
A later change of the repository, an edit of the task and a retry do not change
it. `ariadne task inspect` and the task panel show it.

With `merge`, a change in your own checkout can block the fast-forward. The
agent then changes no file there. It asks you once to clear the paths, and
fast-forwards again after you answer.

Earlier releases shipped `develop-review-merge` and `develop-review-pr`. The
upgrade removes each one that you did not change, and a repository that used it
by default gets `specification`. One that you changed stays as your own
workflow. A task that started on a removed workflow keeps its columns and ends
on them.

## Pull request reviews and babysits

A review or a babysit of one pull request runs on no workflow of the
catalog. When you press **Start review** or **Start babysit** on a request,
or run `ariadne pr review` or `ariadne pr babysit`, Ariadne makes one task
for it. The task belongs to no goal and has no orchestrator. It has one
agent, on one column that Ariadne fixes:

| Operation | Column | Skill | Ranks | Gate |
| --- | --- | --- | --- | --- |
| Review | `review` | `pr-reviewer` | `balanced`, `frontier`, `flagship` | `request-merged` |
| Babysit | `babysit` | `pr-babysit` | `balanced`, `frontier`, `flagship` | `request-merged` |

The review agent reviews the request and each later push. The babysit agent
keeps the request open: it answers comments and fixes checks in its own
worktree, and pushes to the request's own head branch. Each agent works until
the request merges or closes. You see the task on the board like any other
task without a goal, with its session, history and usage. The task records
`pr-review` or `pr-babysit` as its workflow name, and no workflow of your
own can take either name.

You pick the model and the skills beside the column's own skill when you
ask. The ranks decide which models an ask accepts. A model you ranked outside
the band, or never ranked, is refused with a 400 that names the band. Rank a
model on the Agents screen or with `ariadne models rank` first. With a
[default decision model](ai-gateways.md#choose-the-default-decision-model), a
refresh of the agents ranks each unranked model for you. A task
already open keeps the band it started with.

Asking again on a request that has an open task for that operation keeps the
same task, and moves the model and skills onto its agent. A merge finishes
the task. A close without merging fails it. **Stop review** or **Stop
babysit**, or cancelling the task, cancels it, and the next ask makes a new
task. A babysit of a request that a task already keeps is refused with a
409, so one request never has two keepers. A review and a babysit of the
same request are independent, and each has a task of its own.

Earlier releases made a goal for each review and babysit. The upgrade turns
each of those goals into its task: the task keeps its column, sessions,
history and usage, and the goal goes.

Ariadne before this release shipped a `pr-review` and a `pr-babysit`
workflow that you could edit. The upgrade removes both, with any edits you
made to them. Reviews and babysits that were open at the upgrade keep the
columns they started with.

## Gates

A column's gate is what `complete_step` checks before the task moves to
the next column, or finishes from the last one:

| Gate | What it checks |
| --- | --- |
| none | Nothing; the step moves on the reason alone. |
| `committed` | At least one commit past the base branch, with a clean worktree. |
| `pushed` | The remote holds the branch's current tip. |
| `merged` | The supplied merge commit, and the task's branch, are both ancestors of the base branch. |
| `request-merged` | A fresh read of the forge says the task's pull request merged. |
| `landed` | The check of `merged` or of `request-merged`, by the [landing of the task](#the-develop-review-land-workflow). |
| `approved` | You approved the step. See [Approval of a step](#approval-of-a-step). |

`approved` can stand beside `committed` or `pushed`, as
`gate: [committed, approved]`. No other two gates stand together. The approval
is always the last check, whatever the order of the list.

A gate that fails answers 409 and leaves the task on its column; nothing
moves. The current column's agent can open the task's pull request before
completing a column gated on `request-merged`, or on `landed` with the landing
`pr`. See [The forge integration](forge.md) for what the agent does with the
request it keeps.

### Approval of a step

A step with the gate `approved` waits for you after its agent completes it. The
task stays `in_progress` on the step, and its agents stop. No agent can approve
the step.

While the task waits, Needs attention has one item for it. The item shows the
first line of the agent's report. Answer in one of these ways:

- Approve the step. The task moves to the next step, or finishes from the last
  one. The agent of the next step reads the report, and your note where you
  write one.
- Send the step back with a note. The task moves one step up, as it does
  when a step fails, and the agent there reads the note. The first step has no
  step above it, so it runs again and its own agent reads the note.

In Ariadne Desktop, open the task. The block at the top of its panel has the
report, **Approve**, **Send back** and **Changes**, which opens the diff. In the
terminal, run one of these commands:

```sh
ariadne task approve <task-id> --note "Keep the plan small"
ariadne task send-back <task-id> --note "Cover the offline case"
```

With a second gate, such as `committed`, the approval checks that gate again. If
it no longer holds, the approval is refused and the task still waits.

A task on another host waits in the same way. Answer it where you started it.
The answer is refused while that host is not ready.

## Capability bands

A column's `ranks` says how capable a model its agent may run on: `fast` is
quick and cheap, `balanced` is an everyday model, `frontier` is a highly
capable one for hard work, `flagship` is a vendor's most capable and most
costly model, for the hardest work only, and `local` runs on your own machine. A column may name more
than one, and planning may staff it on any rank it names — `ranks: [balanced,
frontier]` lets either answer. `ariadne models rank` sets which model answers
to each rank — see [Using the CLI](cli.md#work-with-tasks). A column with no
`ranks` is staffed on whichever model the task's creator or the orchestrator
picks. Planning assesses every task case by case, uses the smallest capable
eligible model, and uses a more powerful eligible model only where the task
demands justify it.

## The catalog

```sh
ariadne workflow ls
ariadne workflow show develop-review-land
ariadne workflow check --file draft.yaml
ariadne workflow create my-workflow --file draft.yaml
ariadne workflow update my-workflow --file draft.yaml
ariadne workflow reset develop-review-land
ariadne workflow rm my-workflow
```

`create` and `update` read the document from `--file`, or from stdin where
none is named or where `-` names it. `check` parses a draft without saving
it anywhere, and prints its steps, its subflows and its members, or the line a
rule broke on. `show`
prints the document whole. Resetting puts a shipped workflow back on its
shipped text; deleting removes one of your own. Neither verb works on the
other kind: a shipped workflow refuses delete, and one of your own refuses
reset. A workflow that a repository or an include still names refuses delete
too. A goal or a task does not block the delete, because it saved its columns.

In the desktop app, the Workflows screen lists shipped and your own
workflows in two groups, each opening a document editor with a parsed
kanban preview beside it.

## The default and the override

A repository has a default workflow, `specification` until you set
another:

```sh
ariadne repo add ~/projects/api --workflow my-workflow
ariadne repo update <repo-id> --workflow develop-review-land
```

In the desktop app, the repository dialog has a default workflow picker.

A task takes a workflow of its own, or the default of its repository
where it names none:

```sh
ariadne task create -d "Add rate limiting" --repo ~/projects/api \
    --model codex-acp:<model-id> --workflow my-workflow
```

In the desktop app, the workflow of a new task starts at the default of the
picked repository. The picker shows the description and the steps of each
workflow. Pick another to replace it. A task's workflow is fixed once the task
is created, and a repository's later change to its own default changes no task
already running.

Creating the task copies the workflow's columns into it, so a later edit to
the catalog affects only tasks created afterwards.

## Staffing a task

A task is staffed one agent per column, with `--agent
STEP[:SKILLS]=MODEL[@EFFORT]`, repeatable:

```sh
ariadne task create <goal-id> --title "Add the rate limiter" \
    --agent develop:coding=codex-acp:<model-id> \
    --agent review:code-review=claude-acp:<model-id>@high
```

Leaving `:SKILLS` out stages the column's own skills. A goal in planning takes no
task: its [plan document](how-it-works.md#the-plan-document) staffs each column
under `### Agents`, and marks a column that nobody staffs as a problem. Once the
goal is active, every create or edit has to staff every column, or it is refused by the
column's name. `task update --agent` replaces the whole staffing: an agent
already on its column keeps its row, its sessions and its usage; a column
staffed for the first time gets a new row; a column the edit leaves out
loses its agent only while nothing names it.

### Shared sessions

A column with `session: <column>` takes no agent. Do not staff it: a create
or an edit that names it is refused, with the column's name. The agent of
the named column works it, in its own session:

- That agent holds the skills of its own column, then the skills of each
  column that names it, each skill once. `:SKILLS` replaces only the skills
  of its own column.
- When the task enters the column, the daemon sends the column's briefing,
  with the column's skills, to that session. It starts no other session.
- That session's `complete_step` and `fail_step` work in each of its
  columns. Posts, request news and nudges for the column go to it.
- A model switch of that session applies in each of its columns.

The task's agent list has no entry for the column, and a session's `step`
stays the column of its agent.

## Moving between columns

All of a task's columns share its branch and worktree. The task starts on
the first column and stays `in_progress` until it finishes or fails; which
column it is on is its `step`, not a status of its own. Only the current
column's agent can move it:

- `complete_step`, with a reason and an optional `merge_commit`, checks the
  column's gate, then moves the task to the next column, or finishes it
  from the last one.
- `fail_step`, with a reason, moves the task back one column for changes, or
  past a [parallel step](#a-parallel-step) to the nearest column above it.
  Called from the first column, there is no column before it to move back
  to, so it fails the task instead.

On a column with the gate `approved`, the move waits for
[your approval](#approval-of-a-step).

Every move records both columns and its reason as one transition. Entering
a column for the first time briefs its agent with the task, the column's
description and skills, the base branch, and the previous column's summary.
A later entry tells the agent whether the task came back for changes, came
forward again, or is a retry, and why.

Any column's agent can also call `fail_task` directly, which fails the task
outright rather than moving it back a column — the way to say a task
cannot be done as written, whatever column it is on. A retry puts a failed
task back on its first column, reusing that column's agent's conversation
where one is still open on the pin it ran on.

## Sources

[How Ariadne works](how-it-works.md) follows one task through its columns
from `pending` to `finished`.

For Ariadne, direct landing squashes each task into one Conventional Commit on main.
Only main requires linear history. Direct pushes remain permitted.
Merge main into published PR branches and push normally. Never rebase their published commits.
Never force-push main. Require current GitHub CI before a GitHub squash merge.
Other repositories retain their explicit landing policies.
