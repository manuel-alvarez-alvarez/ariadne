# Workflows

A workflow is a linear kanban of columns. Every goal runs on one: each task
of the goal is staffed one agent per column, except a column that runs in
another column's session, and it walks the columns on one
branch, in one worktree, until the last column's gate lets it finish.

Ariadne ships two workflows, `develop-review-merge` and `develop-review-pr`.
A pull request review or babysit runs on no workflow: it is
[one task with one fixed column](#pull-request-reviews-and-babysits).
`ariadne workflow` manages the catalog the way `ariadne skill` manages
skills: a shipped workflow is reset rather than deleted, and one of your own
is deleted rather than reset.

## The document

A workflow is a text document. The first line names it, and every other
non-blank line belongs to a column:

```
workflow develop-review-merge
  develop[Develop]
    Build the task on its branch and commit it.
    skills: coding
    ranks: fast, balanced, frontier, flagship
    gate: committed
  review[Review]
    Judge the change against the task and the repository rules.
    Fail the step with the changes to make.
    skills: code-review
    ranks: balanced, frontier, flagship
  merge[Merge]
    Rebase onto the base branch, squash, fast-forward and push.
    skills: merge
    session: develop
    gate: merged
```

1. The first non-blank line is `workflow <name>`. The name is kebab-case.
2. A column line is `<id>[<Title>]`. The id is kebab-case, and unique in one
   document.
3. Every non-blank line after a column line, and before the next one,
   belongs to that column.
4. A body line names a key or adds to the column's description:
   - `skills: a, b` names the column's skills, comma-separated.
   - `ranks: a, b` names the column's capability band: one or more of
     `fast`, `balanced`, `frontier`, `flagship` or `local`, comma-separated and
     unordered (see [the ranks](cli.md#work-with-tasks)). Planning may
     staff the column on any rank it names; a blank list, a rank repeated
     in the list, or a word that is no rank is refused. `rank:`
     (singular) is not a stand-in for it — it is read as a plain
     description line.
   - `session: <column id>` names the earlier column whose session this
     column runs in (see [Shared sessions](#shared-sessions)). That column
     must not have a `session:` key of its own, and this column must not
     have `ranks:`.
   - `gate: <word>` names what the column checks before a task moves on:
     `committed`, `pushed`, `merged` or `request-merged`.
   Each key appears at most once per column. Any other line is a
   description line, and consecutive description lines join with one
   space. Skills, ranks, session, gate and description are all optional.
5. Blank lines and indentation are ignored. At least one column is
   required.
6. A document that breaks one of these rules is refused, naming the line
   it broke on and what went wrong.

## The two workflows for goals

`develop-review-merge` — the document shown above — lands a task on the
base branch itself: its `merge` column rebases the task, squashes,
fast-forwards and pushes. The `merge` column runs in the `develop` session,
so a task has two agents and two sessions: one for `develop` and `merge`,
and one for `review`. The develop agent loads `coding` and `merge`. When
`review` fails the step back to `develop`, the develop session continues.

`develop-review-pr` shares its first two columns, and ends at a pull
request instead: its `pr` column pushes the branch, opens the request, and
keeps it until it merges or closes. It runs the same way: the `pr` column
runs in the `develop` session, and that session keeps the request until it
merges or closes. Its agent loads `coding` and `pr-babysit`.

```
workflow develop-review-pr
  develop[Develop]
    Build the task on its branch and commit it.
    skills: coding
    ranks: fast, balanced, frontier, flagship
    gate: committed
  review[Review]
    Judge the change against the task and the repository rules.
    Fail the step with the changes to make.
    skills: code-review
    ranks: balanced, frontier, flagship
  pr[Pull request]
    Push the branch, open the request and keep it until it merges or closes.
    skills: pr-babysit
    session: develop
    gate: request-merged
```

`develop-review-merge` is the default workflow of a repository that names
none.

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

A gate that fails answers 409 and leaves the task on its column; nothing
moves. The current column's agent can open the task's pull request before
completing a column gated on `request-merged`. See [The forge
integration](forge.md) for what the `pr` column's agent does with the
request it keeps.

## Capability bands

A column's `ranks` says how capable a model its agent may run on: `fast` is
quick and cheap, `balanced` is an everyday model, `frontier` is a highly
capable one for hard work, `flagship` is a vendor's most capable and most
costly model, for the hardest work only, and `local` runs on your own machine. A column may name more
than one, and planning may staff it on any rank it names — `ranks: balanced,
frontier` lets either answer. `ariadne models rank` sets which model answers
to each rank — see [Using the CLI](cli.md#work-with-tasks). A column with no
`ranks` is staffed on whichever model the task's creator or the orchestrator
picks. Planning assesses every task case by case, uses the smallest capable
eligible model, and uses a more powerful eligible model only where the task
demands justify it.

## The catalog

```sh
ariadne workflow ls
ariadne workflow show develop-review-merge
ariadne workflow check --file draft.md
ariadne workflow create my-workflow --file draft.md
ariadne workflow update my-workflow --file draft.md
ariadne workflow reset develop-review-merge
ariadne workflow rm my-workflow
```

`create` and `update` read the document from `--file`, or from stdin where
none is named or where `-` names it. `check` parses a draft without saving
it anywhere, and prints its columns, or the line a rule broke on. `show`
prints the document whole. Resetting puts a shipped workflow back on its
shipped text; deleting removes one of your own. Neither verb works on the
other kind: a shipped workflow refuses delete, and one of your own refuses
reset. A workflow a goal or a repository still names refuses delete too.

In the desktop app, the Workflows screen lists shipped and your own
workflows in two groups, each opening a document editor with a parsed
kanban preview beside it.

## The default and the override

A repository has a default workflow, `develop-review-merge` until you set
another:

```sh
ariadne repo add ~/projects/api --workflow develop-review-pr
ariadne repo update <repo-id> --workflow develop-review-merge
```

In the desktop app, the repository dialog has a default workflow picker.

A goal takes a workflow of its own, or its first repository's default
where it names none:

```sh
ariadne goal create --title "Add rate limiting" --repo ~/projects/api \
    --model codex-acp:<model-id> --workflow develop-review-pr
```

In the desktop app, the workflow of a new goal starts at the workflow of your
last goal, else at the first picked repository's default. Pick another to
replace it. A
goal's workflow is fixed once the goal is created, and a repository's later
change to its own default changes no goal already running.

Creating the goal copies the workflow's columns into it, so a later edit to
the catalog affects only goals created afterwards.

## Staffing a task

A task is staffed one agent per column, with `--agent
STEP[:SKILLS]=MODEL[@EFFORT]`, repeatable:

```sh
ariadne task create <goal-id> --title "Add the rate limiter" \
    --agent develop:coding=codex-acp:<model-id> \
    --agent review:code-review=claude-acp:<model-id>@high
```

Leaving `:SKILLS` out stages the column's own skills. While a goal is still
`planning`, a task may leave a column unstaffed, so the orchestrator can
staff it in a later call; finalizing the plan refuses a task with a column
nobody staffs, naming the task and the column. Once the goal is active,
every create or edit has to staff every column, or it is refused by the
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
- `fail_step`, with a reason, moves the task back one column for changes.
  Called from the first column, there is no column before it to move back
  to, so it fails the task instead.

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
