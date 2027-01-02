# How Ariadne works

Ariadne turns a goal into finished work without taking over your checkout.
The daemon drives an orchestrator and, for every task, one agent per column
of the goal's workflow that has its own session — two in
`develop-review-land`, `develop` and `review` — each as an ACP session; a task's columns all work in
its own git worktree. A task can also run with no goal, on the
[`specification` workflow](#from-task-to-change-with-a-specification).

## From goal to change

1. Register a repository and create a goal with a discovered model, and
   optionally a workflow. A model is written `<agent-id>:<model-id>`;
   `ariadne models ls` provides the valid names. A goal with no workflow of
   its own takes the default workflow of its repository. A goal cannot run on
   `specification`, the default of a new repository: name
   `develop-review-land` for the goal, or set it as the default.
2. Connect to the orchestrator with `ariadne goal attach <goal-id>`. It asks
   about anything the goal leaves open. Your answers are console input, not
   commands for an underlying agent CLI. After your last answer it writes the
   [plan document](#the-plan-document): the summary, the decisions, and each
   task with its agents and models.
3. Read the plan in the **Plan** tab of the orchestrator's session, change what
   you want, and click **Approve**. Nothing runs before that. The daemon then
   creates the tasks and starts every task's first column. It
   sends prompts, receives events, and keeps each conversation alive between
   turns.
4. A task walks its workflow's columns in order, one agent per column
   except a last column that runs in the develop session, sharing one
   branch and one worktree throughout. In `develop-review-land` a task
   has two agents and two sessions: `develop` and `review`. The current column's
   agent calls `complete_step`, with a reason, to move the task to the next
   column or finish it from the last one; it calls `fail_step` to send the
   task back one column for changes, with what to change. A development
   column builds and commits the change; a review column judges it against
   the task and the repository's rules, failing the step back where it
   finds a problem. See [Workflows](workflows.md) for the shipped
   workflow, every column's gate, and how to write your own.
5. The last column's gate decides whether the task is actually done. In
   `develop-review-land`, its `land` column lands the task as the repository
   says. With the landing `merge`, it rebases the task onto the base branch,
   squashes, pushes and fast-forwards; the repository's checks run at that
   push. With the landing `pr`, it pushes the branch and opens a request
   through the daemon's own call to the forge — never a command the agent
   runs itself — and keeps the request until a human merges or closes it.
6. The agent that opened a request keeps it open with the `pr-babysit`
   skill until a human merges or closes it; a request asking for your
   review gets a `pr-reviewer` session instead. See [The forge
   integration](forge.md) for how each keeps up with the request, and what
   `ariadne attention` shows while one waits on you.

Every task the orchestrator writes is one ticket, in four sections.
`## Objective` names one outcome. `## Criteria` is a numbered list of
outcomes. `## Interfaces` names any contract with another task.
`## Out of scope` draws the task's boundaries.

## From task to change with a specification

`specification` is the default workflow of a new repository, for a change of
behavior. A task runs on it with no goal and no plan document: the
specification is the plan, and you approve it before any code is written.
Create the task with one agent for each of four steps:

```sh
ariadne task create -d "Add notes to a host" --repo ~/projects/api \
    --workflow specification \
    --agent specify=claude-acp:<model-id> --agent review-spec=codex-acp:<model-id> \
    --agent plan=claude-acp:<model-id> --agent validate=codex-acp:<model-id>
```

The task then walks five steps on one branch, in one worktree:

1. `specify`. The agent asks you each point that the description leaves open.
   It writes the specification with the
   [specification tool](configuration.md#options-of-a-repository) of the
   repository, and commits it on the branch of the task.
2. `review-spec`. A second agent judges the specification, and a failure
   returns the task to `specify` with the changes to make. After a pass, the
   task waits for you. `ariadne task approve <task-id>` lets it go on, and
   `ariadne task send-back <task-id> --note "..."` returns it to `specify`.
3. `plan`. The agent of this step is the orchestrator of the task. It creates
   one subtask for each part of the work list of the specification, staffs
   each one, and attends them until each one ends. It writes no file and makes
   no commit. Each subtask runs `develop`, `review` and `land` on a branch of
   its own, and lands as one squashed commit on the branch of the task.
4. `validate`. An agent runs the full checks on the branch of the task and
   judges each requirement of the specification. A failure returns the task to
   `plan`, where the orchestrator creates subtasks for the defects. After a
   pass, the same agent closes the specification with its tool and commits.
5. `land`. The session of `specify` lands the whole task as the repository
   says: one squash merge onto the base branch, or one request that it keeps
   until a human merges it.

The task has four agents and four sessions. No agent of it is in plan mode.
See [The specification workflow](workflows.md#the-specification-workflow) for
the gate of each step, and
[A step with subtasks](workflows.md#a-step-with-subtasks) for how a subtask
starts and lands.

## Name a base branch

Work starts from the base branch of its repository and lands on it. To use
another branch, such as a feature or release branch, name it when you create the
work. You do not register the checkout a second time. This is a named base.

```sh
ariadne goal create --title "Add search" --repo ~/projects/api \
    --model claude-acp:<model-id> --base feature/search
ariadne task create -d "Backport the fix" --repo ~/projects/api \
    --agent :coding=codex-acp:<model-id> --base release/2.1
```

In Ariadne Desktop, fill in **Base branch** in the New dialog, on Goal or on
Task. Leave it empty to use the base branch of the repository.

- A goal and a task with no goal can have a named base. Each task of a goal uses
  the base of its goal, and takes none of its own.
- You cannot change a named base after the create. An edit of the repository
  does not move it. Work with no named base follows the edit.
- Each task branch starts from the named base. Its diff, its gates, its landing
  and its pull request use that branch too.

### How the base is made

The create checks the name as `git check-ref-format --branch` does. Then:

| Where the branch is | What the create does |
| --- | --- |
| In your checkout | Takes it as it is. It moves nothing and pushes nothing. |
| Only on the remote | Makes the local branch at the tip of the remote one. |
| Nowhere | Makes the branch at the tip of the local base branch of the repository, and does not check it out. |

The remote is the forge remote of the repository, `origin` by default. The
daemon pushes only a branch that it made from the base branch of the repository.
It pushes it only where the
[forge integration](forge.md) is on, and never with force. The push runs your
Git hooks. The new branch also holds each commit of your local base that the
remote lacks.

The create is refused, and makes no goal, task or branch, when:

- the name is not a branch name, such as `main~1` or `HEAD`;
- the remote does not answer, and your checkout lacks the branch;
- Git cannot make the branch, for example `feature/search` beside a branch
  `feature`, or in a repository with no commits;
- the push of the new branch is refused.

The message names the branch and the cause. If you delete a named base while
its work is under way, the next start of a task fails and names the branch. Make
the branch again, and retry the task.

### The first landing on it

A base that you made with the integration off, or never pushed, is not on the
remote. With the landing `merge`, the first landing then makes the branch on
the remote with its push. A checkout with no remote lands on the local branch.

If you turn the integration on after such a create, push the base yourself.
Else the forge refuses a pull request onto it.

GitHub closes an issue only when a merge reaches the default branch. So the
`Closes` line of a request onto another base does not close its issue. Close the
issue yourself.

The rules are in
[`goal-and-task-lifecycle`](../openspec/specs/goal-and-task-lifecycle/spec.md)
and
[`repositories-branches-and-worktrees`](../openspec/specs/repositories-branches-and-worktrees/spec.md).
For work on another host, see
[A named base on another host](hosts.md#a-named-base-on-another-host).

## Skills

A skill is one document that says how to do one kind of work, such as
`coding`, `code-review` or `merge`. An agent is its skills, its model and its
brief. A shipped skill holds craft only. It names no Ariadne tool and no
Ariadne word, so you can load it in a session outside Ariadne and it reads the
same.

The Ariadne rules of a shipped skill are not in the skill. They are in a
supplement: a short text, kept in the daemon's code, for one skill in one
seat. When a session has a staffed skill that has a supplement for its seat,
the daemon adds that supplement to the system prompt. It goes after the seat
text and before the skill index. The supplement names the tools and calls
that the plain words of the skill stand for in Ariadne. You cannot edit a
supplement: `ariadne skill set` and `ariadne skill reset` change the skill
only, and an edited shipped skill still gets the supplement of its name.
"Supplement of a skill and a seat" in
[`prompts-and-simplified-technical-english`](../openspec/specs/prompts-and-simplified-technical-english/spec.md)
has the rule and its limits.

A skill you make needs no Ariadne word. It gets the rules of the seat and no
supplement, whatever its name. Write it in plain words, as for any harness.

The skill `explainer` is one you can edit as any other, but no task agent
loads it. The daemon loads it when you ask for an explanation of a change.

## Explain a change

The Diff tab of a task and of a pull request has an
**Explain** control. It starts a fresh agent session that reads the change and
writes a walkthrough of it. The session changes no file.

1. Click **Explain** and pick a model of the host, and an effort where the
   model has one. The app opens the picker on your last pick.
2. Click **Start explanation**. The control links the session while it runs.
3. Move over the steps with Previous and Next. Click the control to see the
   list of the steps and the model that wrote them.

Each step is a card in the diff, at the lines it is about. A lamp marks each
file that a step is about.

Ariadne keeps each finished explanation. If you ask again for the same change
on the same model and effort, it shows the kept one and starts no session. To
get another one, click **Explain with another model** in the list of the steps.
If new commits change the head, the control shows that the explanation is
outdated and offers to explain again. If the agent refuses the model or the
effort, the start fails and shows the reason. The explanation does not run on
another model. The start also fails where the agent needs you to sign in, or
does not answer in 60 seconds.

To change how explanations are written, edit the skill `explainer` with
`ariadne skill set` or on the Skills screen. The next start loads your text.
If you had a skill of your own called `explainer`, Ariadne moves it to the
first free name of `explainer-custom`, `explainer-custom-2` and so on. Your
tasks and workflows then use that name, and `ariadne skill ls` lists it.
The rules are in [`explanations`](../openspec/specs/explanations/spec.md).

## The plan document

A goal in planning has one plan document: a Markdown text with a summary,
the decisions, and one section for each task. The orchestrator writes it, and you
can edit the same document. It is the only way to plan a goal: until you approve
it, the goal takes no task from the orchestrator, the app or `ariadne task create`.
When the document is complete, Needs attention says that the plan is ready for your
review.

1. Open the goal in Ariadne Desktop and click **Open plan**.
2. Click **Edit**. The editor marks each problem at its line.
3. Click **Save**. Each save is a new revision with its author.

A text that has problems is saved too, so you can stop and go on later. A
problem is, for example, a model that no host has or a dependency on a task that is
not there. If the document changes while you edit, your draft stays. Click **Load new
version** to drop it, or **Keep my draft** to put it on the new revision.

Click **Changes** to compare the last revision with the other author's last revision.
Click **Send back** to hand your edited revision back to the orchestrator for review.
The orchestrator keeps your edits, repairs what they broke, and asks a question where
an edit opens a decision. While the review turn runs, saving and approving wait until
it ends.

When the plan is right, click **Approve**. Ariadne checks the document again, creates
each of its tasks and starts the goal. If it refuses, it creates no task and shows
the reason. The button is off while you have unsaved edits or the revision has
problems. After the approval, the tab keeps the approved revision as a record that
nobody can edit.

Each task of a plan works in the repository of the goal. The document names no
repository, and a `Repository:` line is a problem.

This is a document with one task:

```markdown
# Plan: Ship the widget

## Summary
One task stores the widget.

## Decisions
- Keep the old route.

## Task store: Store the widget

### Objective
A widget is stored.
### Criteria
1. The store keeps a widget after a restart.
### Interfaces
### Out of scope
### Agents
#### develop
Model: claude-acp:opus
Effort: high
Brief: Read the store first.
#### review
Model: codex-acp:gpt-5.5
```

The format and the rules are in [`plan-documents`](../openspec/specs/plan-documents/spec.md).

## Sessions and attention

A session is the conversation an ACP agent holds for the orchestrator, for
one column's agent, or a PR reviewer or keeper. `ariadne session ls` lists every one of them, newest activity
first, and `ariadne attention` shows those waiting for a person. Connect
with `ariadne attach <id>` to read events and send a prompt: in a terminal
it is a full-screen console, with the turns of the session above and the
input box and one bottom row under them. Escape cancels the running turn, and Ctrl-C twice
disconnects your console without stopping the agent.

`GET /v1/attention` is the one list both the CLI and Ariadne Desktop read
for a blocker only a person can clear: a model's quota with no automatic
switch left, a task failed on a machine's own descriptor limit, or a forge
CLI missing from the daemon's PATH. Automatic recovery still trying — a
model switch about to run, a forge poll about to retry — raises nothing
there; only recovery that has spent its options does. See
[`scheduler-attention-and-watchdogs`](../openspec/specs/scheduler-attention-and-watchdogs/spec.md)
for the rules, and [`needs-attention`](../openspec/specs/needs-attention/spec.md) for
the item shape and the producers that fill it.

When an agent needs a human decision, it asks with the question tool of
its own client: the question, the options to pick from, the option it
recommends first, and why. Needs attention shows the question and the agent
console.

A planning orchestrator can end its turn with no complete plan and no question
form. Needs attention then says it may have asked in text.
Open its console, read the message, and answer there.
The item clears when its next turn starts or the goal leaves planning.

The question tool is `AskUserQuestion` in
Claude, `request_user_input` in Codex, or `question` in opencode. Ariadne
holds the question open until you answer it, in every permission mode, and
Needs attention lists it with its session's console. In the terminal, run
`ariadne attach <session-id>`. The console draws the question as a form
above the input, one field at a time. Pick a choice with the arrows or its
number, check several with Space, or type the answer of a text field in the
box. Enter takes a field, and the last Enter sends the answer. Esc declines
the question. Text you type on a choice field is a prompt, and it waits for
the turn to end. `ariadne session logs <session-id>` shows the question and
its answer. See "Question of an agent" in
[`acp-runtime`](../openspec/specs/acp-runtime/spec.md) for the rules.

`attach` revives an ended Ariadne session before it opens the console.
The session keeps its work and conversation. [Resuming a
session](resuming-sessions.md) has the commands.

Permission requests can pause a session. In the CLI or desktop console,
select one of the displayed options. Each repository says whether Ariadne
approves, asks, or learns approvals; see [Permission modes](permissions.md).

## Task lifecycle

A task is `pending` while its dependencies are still running, then `ready`
once every dependency has finished. It becomes `in_progress` the moment the
first column's agent starts, and stays `in_progress` from there to its last
column — the column it is on is its `step`, not a status of its own — until
the last column's gate lets it finish. It can also be `cancelled` by the
user or the orchestrator, or `failed`, by any column's agent or by the
daemon, and later retried: a retry puts it back on its first column.
`ariadne task inspect <task-id>` shows the task, its workflow, each column's
agent, and the reason it carries, whichever way it ended.

A task that lands by a request does not hold back the tasks that depend on it in
the same repository. Such a task starts once every dependency has passed its
review. Its branch is cut from the base branch, and each dependency branch is
merged into it. Its develop and review columns run while the dependency pull
requests are still open. Its own landing column waits until every dependency has merged. Then
the base branch is merged into its branch, and its pull request shows only
its own change. If a dependency fails or is cancelled, the task fails with the
reason. See
"Dependencies gate a task" in
[`goal-and-task-lifecycle`](../openspec/specs/goal-and-task-lifecycle/spec.md).

A merge conflict does not fail the task. If a dependency branch conflicts, the
task starts all the same, and the agent of its first column merges that branch.
If the base branch conflicts later, the agent of the landing column merges
it before it opens the pull request. The agent gets the name of each branch and
each file in conflict, also after a restart of the daemon.

Any column's agent can fail the task with a reason instead of moving it.
Ariadne keeps that reason with the task so the orchestrator and user can
decide whether to retry, change the task, or cancel it.

You can delete a task that failed, finished or was cancelled. Use "Delete task"
in the task menu of the desktop app, or `ariadne task rm <task-id>`. The task
and its sessions go for good. Its branch and its worktree stay on disk. Ariadne
refuses the deletion while another unfinished task depends on the task. The
Active view of the Goals board hides such tasks, and All shows them.

For Ariadne, direct landing squashes each task into one Conventional Commit on main.
Only main requires linear history. Direct pushes remain permitted.
Merge main into published PR branches and push normally. Never rebase their published commits.
Never force-push main. Require current GitHub CI before a GitHub squash merge.
Other repositories retain their explicit landing policies.

The desktop Goals board is a table with one short line for each task. One line
at the top names the columns: Task, Workflow, Tokens, Cost, Updated and PR.
Each task opens its panel. The grouping control at the top right says how
the tasks stand, and each choice shows the same tasks:

- **Group by goal** puts the tasks of one goal together under the goal's line.
  A task with no goal is a row of its own, but for a review or babysit (below).
- **Group by status** has the sections Needs you, Working, Waiting and Done.
  Done starts folded.
- **No group** is one flat list, with what needs you first.

Group by status and No group name the goal of each task in a Goal column.

The **Tree** toggle beside it puts a task under a task that it depends on, in
the same group, and joins the two with lines. The link mark beside a title
counts the dependencies that no line shows. Point at the mark to see their
titles.

A review or babysit of a pull request stands under the task that opened the
request. A line joins the two, with **Tree** on or off. Under
**Group by status**, the two can be in different sections. The row then has a
mark that links to that task ("Original task mark" in
[`desktop-app`](../openspec/specs/desktop-app/spec.md)).

- The Workflow column shows one mark for each step. A check is a step that is
  done, a filled mark is the current step, and a ring is a step still ahead.
  Point at a mark to see the step and its agent. A task with no workflow shows
  its model.
- The Tokens column shows the input, the cached share of the input, and the
  output of the task, such as `↑1.2M 89.1% ↓45k`. Point at the figure to see
  the figure of each step.
- The goal line is always shown. It names the goal, its status, its progress
  and the orchestrator's attention badge. The tokens and the cost of the whole
  goal sit directly above those of its rows.
- The goal line's chevron folds the goal. A folded goal shows its summary on
  the goal line.
- A goal with no task to show adds one muted line that says why.
- From 33.9rem wide up, the board never scrolls sideways. A narrow board
  hides the step names first, then the goal, the host, the last activity and the pull
  request. A pinned task panel narrows the board the same way as a
  narrow window. Below 44rem the output of a token figure stands under its
  input. Below 33.9rem the board scrolls sideways and cuts no column.

Under Goal, goals and tasks that need you come first, then the work that runs, then the
finished work. The **New** menu in the header creates a goal or a task with
no goal. The Active filter hides finished and cancelled tasks. All, Finished,
and custom filters show all tasks in matching goals. The heading counts the
shown task rows; goal progress counts include hidden tasks. See
[`desktop-app`](../openspec/specs/desktop-app/spec.md).

## Dismiss an attention reminder

Run `ariadne attention` to list reminders and their dismissal commands.
Use `ariadne attention dismiss <item-id>` to dismiss one occurrence.
Keep the item ID unchanged, including any `/` in its model name.
In Desktop, select **Dismiss** in the header popover or expanded attention drawer.
The change applies to all clients and survives daemon restarts.

If a read is incomplete, both clients show only the available daemon items and keep the warning visible.
Dismissed reminders stay hidden. Desktop offers Retry; CLI quiet output still fails to signal the incomplete list.

Dismissal leaves questions, permissions and underlying work unchanged.
A cause appears again after it clears and returns, or when additional work joins
its group. If some affected work recovers, the remaining group stays dismissed.
The group appears again if recovered work returns or new affected work joins.
Separate causes keep separate dismissals, even when they concern the same pull request.
For example, a keeper failure does not restore a dismissed reviewer recovery reminder.
Dead sessions lose their questions and permission reminders.
Recovery blockers link to the active work or settings that can address them.
See [`needs-attention`](../openspec/specs/needs-attention/spec.md) for the shared contract.

## Search desktop goals

Use Goals to search goal titles and filter by status. The URL carries the title search.
See [`desktop-app`](../openspec/specs/desktop-app/spec.md) for the behavior contract.
