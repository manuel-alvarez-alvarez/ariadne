# Design

## Context

See `proposal.md` for the reason of the change. This document says how to build
it, and it holds the decisions that the specification tasks of the goal share.
The first of them wrote the model: the deltas of `workflows`,
`goal-and-task-lifecycle` and `repositories-branches-and-worktrees`. The flow,
the surfaces and the hosts add their deltas and their decisions to this folder.

What exists, and what shapes the approach:

- **The parser** (`crates/ariadne-core/src/workflow.rs`) reads a document line by
  line. The first line is `workflow <name>`, a column line is `<id>[<Title>]`, and
  a body line is one of four keys (`skills:`, `ranks:`, `session:`, `gate:`) or a
  description line. Indentation and blank lines have no meaning. The user decided
  that this text form goes, and that a workflow document is YAML (see "Answers of
  the user").
- **No YAML parser** is in the Rust workspace: `Cargo.lock` names none. The
  desktop app has `js-yaml` (`ui/package.json`).
- **A stored document** exists only for a workflow of the user and for a built-in
  that the user wrote over. A built-in that nobody wrote over has a `NULL`
  document and runs on the text that Ariadne ships (`workflows`, "Storage of a
  workflow").
- **The step moves** (`crates/ariadne-daemon/src/http/steps.rs`) take the saved
  columns as a list: a completion goes to index + 1, and a failure to index - 1.
  `scheduler/pull_requests.rs` and `ariadne-store/src/tasks.rs` make the same
  assumption.
- **The store** holds two kinds of work. `goals` has a status, a workflow (a
  foreign key into `workflows`) and its saved columns in `goal_steps`. `tasks` has
  a nullable `goal_id`, one `step`, a branch and a worktree path. A task without
  a goal saves its own columns in `remote_task_steps`, and its workflow name in
  `task_workflows`, which has no foreign key. An orchestrator session names a goal
  and no task.
- **A dropped built-in workflow** is deleted at the open where it holds no
  document of the user, and it becomes a workflow of the user where it holds one
  (`seed_builtin_workflows`). `repositories.default_workflow` is a foreign key
  into `workflows`.
- **The board** of the desktop app (`ui/src/features/goals/goal-board.tsx`) is
  one dense table with one row for each task, in groups by goal. The steps of a
  task are marks in one cell of its row.
- **The merge skill** pushes `HEAD:<base>` where a remote exists, makes the base
  on a remote that lacks it, and fast-forwards the base in the checkout that its
  briefing names.

The Decisions of the plan document of the goal are fixed. Where this document
says "Decision 5 of the plan", it means that list. The user replaced Decision 6
of the plan ("Each present workflow document stays valid") with the YAML format
and a conversion, and changed Decisions 3, 4 and 19 of the plan (see "Answers of
the user").

## Goals / Non-Goals

**Goals:**

- One YAML format for the agent step, the fan-out step, the parallel step, the
  include, the `landed` gate and the `approved` gate, and a conversion in which
  each stored document keeps its columns.
- An engine that still walks an ordered list: the new parts change which step is
  next, and not the shape of the walk.
- One table of tasks for the whole tree, so that each present rule of a task
  (statuses, gates, diff, worktree, cleanup, hosts) applies to a subtask with no
  second path.
- An upgrade in place that loses no row of work. It starts no agent, but for the
  new task that takes the place of a goal in planning (Decision 13).

**Non-Goals:**

- A graph of steps. A flow goes down the list, and a failure goes up to the
  nearest agent step.
- A second document format. The code that reads the text form of the release
  before stays for the conversion alone, and no route reaches it.
- A command that converts a workflow file outside the catalog.
- A member of a parallel step that is a sequence of steps, or that commits.
- The routes, the fields, the commands and the screens: the deltas here say "a
  create", "an edit" and "a save", and `spec-surfaces` names each surface.
- The steps, the skills and the prompts of the two shipped workflows, the
  orchestrator seat and the specification tool: `spec-flow`.
- A tree whose parent and subtasks are on two worker hosts: a far parent keeps its
  subtasks on its own host (Decision 26).

## Decisions

### 1. The document is YAML

A workflow document is one YAML document: a mapping with `name`, `description`
and `steps`. The format that the user agreed to fixes the form, and this decision
fixes the details.

**The schema.** Each value is text unless a comment says a list.

```yaml
name: <kebab-case name>            # required; equal to the name of the row
description: <text>                # optional; the workflow picker shows it
steps:                             # required; one entry or more
  - id: <kebab-case id>            # required; unique in its list of steps
    title: <text>                  # optional; the id stands in
    description: <text>            # optional; read as one line
    skills: [<skill>, ...]         # a list
    ranks: [<rank>, ...]           # a list; not together with `session`
    session: <step id>             # an agent step above with no `session`
    gate: <gate>                   # one gate, or a list: [committed, approved]
    subflow:                       # a fan-out step: the steps of each subtask
      - <entry>                    # a step or an include, as in `steps`
    parallel:                      # a parallel step: two members or more
      - id: <kebab-case id>        # required
        title: <text>
        description: <text>
        skills: [<skill>, ...]
        ranks: [<rank>, ...]
  - include: <workflow name>       # an include: it takes no other key
```

A gate is one of `committed`, `pushed`, `merged`, `request-merged`, `landed` and
`approved`.

No key names the form of a step. The keys that a step has say it. Each step and
each member takes `id`, `title` and `description`, and an include takes `include`
alone.

| Form | How the document says it | `skills` `ranks` | `session` | `gate` | `subflow` | `parallel` |
| --- | --- | --- | --- | --- | --- | --- |
| Agent step | an `id`, and no `parallel` | yes | yes | yes | no | no |
| Fan-out step | an agent step with `subflow` | yes | yes | yes, but no landing gate | required | no |
| Parallel step | `parallel` | no | no | no | no | required |
| Member | an entry of `parallel` | yes | no | no | no | no |
| Include | `include`, and no other key | no | no | no | no | no |

A fan-out step is an agent step. Its agent does the work of the step and creates
the subtasks, and each subtask runs the subflow of the step: the steps of its
`subflow` list (Decision 5). The `steps` list at the top of a document keeps its
name.

The entries of a `parallel` list are the members of that parallel step. This text
does not call them branches: a branch is the git branch in each other place. A
member is no entry of `steps`. So the next step of a step is the entry below it
in its list, and no `session` key can name a member.

An include is no step. The steps of the workflow that it names take its place
(Decision 3).

Each list of steps is a scope of its own: the `steps` of the document, and each
subflow. An id is unique in its list, and a `session` key names a step of its
own list. So `specification` has a `land` step, and the subflow of its `plan`
step has a `land` step too (Decision 2).

No key names the step that a failure goes to. Decision 6 has that one rule.

A document needs no `kind` key: no two forms have the same keys. A `kind` key is
refused as each other key that no step takes.

**How a value is read.**

- Each scalar is text: it is read as its text, whatever type YAML gives it. So
  `title: 2026` is the text `2026`, and `title: no` is the text `no`. A list or
  a map in the place of a text is refused. The user agreed to it (point 15).
- In a text, each run of white space is one space, and the text has none at its
  start or its end. So a title and a description are one line in each scalar
  form: plain, quoted, folded (`>`) and literal (`|`).
- `skills` and `ranks` are YAML lists, in the flow form (`[a, b]`) or the block
  form (one `- a` line for each entry).
- A comment has no effect. A save keeps the text as it is, so a comment stays in
  the stored document.

**Each refusal of a save.** A refusal has the line number and one sentence
(`workflows`, "Refusal of a document"). The requirement in the last column states
it.

| What the document has | Line that the refusal names | Requirement of `workflows` |
| --- | --- | --- |
| A text that is no YAML | The line of the YAML error | "Form of a workflow document" |
| The text form of the release before | Its `workflow <name>` line | "Old format after the upgrade" |
| Two documents; a top value that is no mapping; no `name`; no `steps`; another top key | The line of the fault | "Form of a workflow document" |
| An anchor, an alias or a tag | Its line | "No anchor, alias or tag" |
| A key two times in one mapping | The second key | "Keys of a column" |
| A scalar where a list belongs, a list or a map where a text belongs, a key with no value, an empty text | The key | "Values of a key" |
| A `name` that is not kebab-case | The key | "Name of a workflow" |
| A `name` that is not the name of the row | The key | "Name line of a saved document" |
| A reserved name | The key | "Reserved names of the operations", "Reserved name of a task from a goal" |
| An empty `steps` list | The key | "At least one column" |
| An entry of `steps` that is no mapping, or has no `id` and no `include` | The entry | "Step entry" |
| A key that no step takes, with `rank`, `on-fail`, `kind`, `planned-by`, `branch-of`, `branches` and `workflow` | The key | "Step entry", "The singular rank key", "Forms of a step" |
| An `id` that is not kebab-case | The key | "Characters of a column id" |
| An `id` that a step or a member of the same list has | The second id | "Unique column id" |
| A first step of a list that is a parallel step | The step | "First step of a list" |
| A key that the form of the step does not take, or a second key of an include | The key | "Keys of a parallel step", "Keys of a member", "Include entry" |
| A fan-out step with a `merged`, `request-merged` or `landed` gate | The `gate` key | "Subflow of a fan-out step" |
| A `ranks` list that is empty, or has a rank two times, or a word that is no rank | The key | "Refused ranks line" |
| `ranks` and `session` in one step | The second of the two keys | "Ranks with a session" |
| A `gate` that is no gate | The key | "Gate line" |
| A `gate` list that is empty, or has two gates that are not `approved` with `committed` or `pushed` | The key | "Gate list" |
| A `session` that names no agent step above, or one with a `session` key | The key | "Column that a session line can name" |
| A `session` that names a step of another list | The key | "Scope of a step id" |
| An empty `subflow` list | The key | "Subflow of a fan-out step" |
| A parallel step with one member, or a member that is no mapping | The step | "Number of members", "Members of a parallel step" |
| A skill that no row has, or the skill of another seat | The key | "Skills that a column can name" |
| An include of a name that no workflow of the catalog has | The include | "Unknown workflow of an include" |
| Includes that lead back to the document | The include | "Include cycle" |
| A list that breaks a rule after its includes are expanded, such as an id two times | The include, or the key | "Document with an include at a save" |
| A save that breaks a workflow that includes the saved one | No line: the refusal names that workflow | "Save of an included workflow" |
| A reset of a built-in whose shipped document a save would refuse for an include | What that save names | "Include checks of a reset" |

The last six need the catalog. The parse of a draft, which saves nothing, makes
each check above them. It also reads the catalog for the includes of the draft,
and makes the three checks of its own includes: the unknown name, the cycle and
the list after the expansion (`workflows`, "Includes in the parse of a draft").
Without them, the editor would mark a good document as bad: a `session` key can
name a step that an include brings. The parse makes no check of the skills, as
today, and none of a workflow that includes the name of the draft.

An ordered list has no step that nothing reaches and no flow without an end, so a
save needs no such check.

**The conversion of a stored document.** The first open of the database after the
upgrade converts each stored document whose first non-blank line is
`workflow <name>`. The reader of the old form parses it, and the converter writes
the result as YAML. A second open finds no such document.

| Part of a present document | What the conversion writes |
| --- | --- |
| `workflow <name>` | `name: <name>`, and no top `description`: the old form has none |
| `<id>[<Title>]` | An entry of `steps` with `id: <id>` and `title: <Title>`, with each run of white space in the title as one space and none at an end; no `title` key where the title is white space alone |
| The description lines of a column | `description:` with the lines joined with one space, and each run of white space in a line as one space; no key where the column has none |
| `skills: a, b` | `skills: [a, b]` |
| `ranks: a, b` | `ranks: [a, b]` |
| `session: <id>` | `session: <id>` |
| `gate: <word>` | `gate: <word>` |
| A `rank:` line, which was a description line | A part of `description`, as each other description line |
| Blank lines and indentation | Nothing: the converter writes the indentation that YAML needs |

- The keys of a step are written in this order: `id`, `title`, `description`,
  `skills`, `ranks`, `session`, `gate`.
- A title or a description is written as a plain scalar where that reads back as
  the same text, and as a double-quoted scalar in each other case (a `:` followed
  by a space, a `#`, a first character that YAML reserves).
- Each column is an agent step, and a failure of an agent step goes to the column
  above (Decision 6), which is what a failure did before.
- The test of the conversion is one property: the converted document parses to
  the name and the columns that the old reader gave, with the title and the
  description of each column after the white-space rule of a YAML value
  (`workflows`, "Columns of a converted document").
- The old reader kept a title as it stood between `[` and `]`, and each
  description line with its inner spaces. A YAML value has each run of white
  space as one space (`workflows`, "Values of a key"). So the conversion cannot
  keep such a run, and it does not try: the two texts are equal after that rule.
  A title of white space alone would be an empty text, which a save refuses. The
  conversion writes no `title` key for it, and the id is then the title.
  *Alternative:* the upgrade leaves such a document unconverted. Rejected: a
  workflow that ran before the upgrade would run no new task after it, for the
  sake of spaces that no reader sees.
- The saved steps of each task are rows, and no document. The conversion changes
  none of them.
- A stored document that the old reader refuses stays as it is. The catalog lists
  its workflow, a read gives its text, and no new task runs on it until a save
  writes YAML over it (`workflows`, "Stored document that the conversion cannot
  read").

**A document in the old form after the upgrade.** Each save and each parse
refuses it, and the refusal names its `workflow <name>` line and says that a
workflow document is YAML. A generic YAML error for such a text would name a
later line and say nothing useful, so the parser looks for that first line before
it reads the YAML. The catalog holds no such document after the conversion, but
for the one that the old reader refuses. No command converts a file of the user.
`ariadne workflow show <name>` prints the converted text of a stored workflow,
so the user can take the new form of each workflow from there.

**The parser.** `ariadne-core` gets a YAML parser as a new dependency. The parser
must give the line of each node, find a key that appears two times, and give the
source text of a plain scalar. The build task of the language picks the crate,
and proves those three with tests before it builds on it. The line-based reader
stays in the tree as the input side of the conversion alone.

*Reason:* the user chose YAML. The new parts need nesting (the subflow of a
fan-out step, the members of a parallel step) and lists (two gates), a YAML document
says both with no new rule of ours, and each editor and each agent can already
write one.

*Alternative:* new keys in the flat text form, with a key that ties a member to
its parallel step. This was the first pick of this design, and the user rejected
it. It kept each present document valid, at the price of a form that only
Ariadne reads.

*Alternative:* both formats, with the old one read for ever. Rejected: two forms
of one thing on each surface, and two parsers to keep equal.

*Alternative:* a list of agent ids in place of nested members, each defined as a
step below. Rejected: a member would be a step of the list, and "the next step"
would need a rule that skips it.

### 2. The two shipped workflows

These are the two shipped workflows, whole. The user agreed to each name and
each description. The model was checked against them, and `spec-flow` states
them as requirements.

```yaml
name: specification
description: For a change of behavior. A specification is written, reviewed and approved. Subtasks build it. A validation proves the result before it lands.
steps:
  - id: specify
    title: Specify
    description: Write the specification of the task with the specification tool of the repository. Ask the user each open point. Commit it on the branch of the task.
    skills: [spec-writing]
    ranks: [frontier, flagship]
    gate: committed

  - id: review-spec
    title: Review specification
    description: Judge the specification against the task and the repository rules. Fail the step with the changes to make.
    skills: [spec-review]
    ranks: [balanced, frontier, flagship]
    gate: approved

  - id: plan
    title: Plan
    description: Split the work list of the specification into subtasks. Create and staff each one. Attend them until each one ends.
    skills: [orchestration]
    ranks: [frontier, flagship]
    subflow:
      - id: develop
        title: Develop
        description: Build the task on its branch and commit it.
        skills: [coding]
        ranks: [fast, balanced, frontier, flagship]
        gate: committed
      - id: review
        title: Review
        description: Judge the change against the task, the specification and the repository rules. Fail the step with the changes to make.
        skills: [code-review]
        ranks: [balanced, frontier, flagship]
      - id: land
        title: Land
        description: Land the task on the branch of its parent.
        session: develop
        gate: landed

  - id: validate
    title: Validate
    description: Run the full checks on the branch of the task. Judge each requirement of the specification. After a pass, close the specification with its tool and commit.
    skills: [validation]
    ranks: [frontier, flagship]
    gate: committed

  - id: land
    title: Land
    description: Land the task on the base branch, as the repository says.
    session: specify
    gate: landed
```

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

What this text fixes:

- Each step id and each title is a verb: `specify`, `review-spec`, `plan`,
  `develop`, `review`, `land` and `validate`.
- Each workflow has a `description` at the top, and the workflow picker shows it.
- `specify` names the skill `spec-writing`, `review-spec` names `spec-review`, and
  `validate` names `validation`. `spec-flow` states the three skills, and what
  changes in `orchestration`. The `review` step of a subtask keeps `code-review`.
- `plan` has an agent of its own, with the `orchestration` skill and no
  `session` key. The user decided: "The plan can get it's own agent and in there
  we can use the orchestrator skill just to make sure that it creates the
  required tasks and takes care of the subtasks". That agent is the orchestrator
  of each subtask (`goal-and-task-lifecycle`, "Orchestrator of a subtask").
- `orchestration` is the skill of `plan`, and not of `specify`. The present
  requirement `workflows`, "Skills that a column can name" refuses that skill in
  a step. `spec-flow` changes it, so that a step can name `orchestration`. No
  `specification` skill exists.
- `plan` has no gate, and it makes no squash (Decision 15). Its agent passes the
  step with `complete_step`, and the subtasks start then (Decision 5).
- The last `land` step keeps `session: specify`: the user chose that agent.
- `develop-review-land` takes the place of `develop-review-merge` and of
  `develop-review-pr`. Its last step has the `landed` gate and names no skill.
  The landing of the task gives its agent `merge` or `pr-babysit` (`workflows`,
  "Skill of a landing step").
- A failure goes to the nearest agent step above (Decision 6). So a failure of
  `review-spec` and a send back at its gate go to `specify`, a failure of
  `validate` goes to `plan`, and a failure of the last `land` goes to
  `validate`.
- **For the user: a failure of `plan` goes to `review-spec`, and not to
  `specify`. `plan` has no `on-fail` key, and no key can name another target.**
  The reviewer then gets the report of the planner. It fails its own step, which
  sends the task to `specify`, or it completes the step, and the user approves
  again.
- The subflow of `plan` is the three steps of `develop-review-land`, written
  out, with two other descriptions. Ariadne still ships `develop-review-land`,
  for a small change that needs no specification. An edit of one does not change
  the other. *Alternative:* the subflow of `plan` is one include of
  `develop-review-land`. The language allows it (Decision 3). The user wrote the
  steps out, so that the whole flow is in one document and the two descriptions
  can differ.

How the flow of the plan document maps onto it:

| Flow of the plan | Step | What the model gives |
| --- | --- | --- |
| 1. Specification | `specify` | The first agent step. Its agent writes the specification and commits it |
| 2. Review | `review-spec` | An agent step; a failure goes to `specify` |
| 3. Approval | The `approved` gate of `review-spec` | After the reviewer passes the step, the task waits for the user; a send back goes to `specify` with the note |
| 4. Landing of the specification | None | No step squashes the specification, and nothing lands before the last step. Each subtask gets it from the branch of the task (Decision 15) |
| 5. Each subtask | `plan` and its subflow | The agent of `plan` creates and staffs the subtasks. After `plan` is passed, each subtask runs `develop`, `review` and `land`, and lands on the branch of the task. `plan` ends when each subtask is `finished` or `cancelled` |
| 6. Validation and close | `validate` | An agent step; a failure goes to `plan`, where its agent adds subtasks. After a pass, the same agent closes the specification, and `committed` checks its commit |
| 7. Landing | `land` | The session of `specify`; `landed` reads the landing of the task, and the landing squashes the whole branch |

The task has four agents: the specification writer (`specify` and `land`), the
specification reviewer, the planner (`plan`) and the validator. Each subtask has
two: the developer (`develop`, `land`) and the reviewer.

### 3. An include is expanded when a task saves its steps

An entry `- include: <name>` copies another workflow: the steps of that workflow
take its place. It has no other key, so it has no id, no title and no gate. The
creation of a task puts the steps in, in their order and with their own ids,
also where the include is in a subflow, and where the named workflow has an
include of its own. A task holds no include, so the engine has no nested walk.

The included steps keep their ids, so a list must have each id one time after
the expansion. A save checks the document as its lists are after the expansion
(`workflows`, "Document with an include at a save"). A save of a workflow that
another workflow includes is refused where that other workflow would then break
a rule, and the refusal names it ("Save of an included workflow").

A reset of a built-in is no save: it removes the document of the user, and the
shipped document is the text again (`workflows`, "Reset route"). It changes what
the built-in and each including workflow expand to. So a reset passes each
include check that a save of the shipped document over the built-in passes, and
a refused reset answers 409 and keeps the document of the user ("Include checks
of a reset"). A delete of an included workflow is refused ("Workflow in use at a
delete"). So no call of a client leaves a workflow of the catalog that expands
to a list with a defect.

One path has no such check: a later release that changes a shipped document
that a workflow of the user includes. The open of a database refuses nothing
for it. The creation of a task makes the expansion, so it checks the result,
and it is refused with the name of the workflow and of the include ("Task on a
workflow whose expansion breaks a rule"). A save of the including workflow
repairs it. The steps of each task that exists are rows, and do not change.

- A list can include one workflow one time, because its ids would stand two
  times. The `steps` of a document and a subflow are two lists, and both can
  include the same workflow.
- A step below an include can name an included step in its `session` key. It
  follows from the one rule: each check reads the expanded list.
- The `description` at the top of the included workflow is not copied.
- A `parallel` list takes no include: each member is one agent.

*Reason:* the user chose the form `- include: <name>` with no other key. The
creation of a task already copies the steps. A later catalog edit then changes
no task that exists, also through an include.

*Alternative:* each included step gets the id `<workflow name>/<its id>`. No
save would then check another workflow. Rejected: the ids of a task would
differ from the ids in the document that the user reads, a list still could not
include one workflow two times, and each report, each transition and each mark
of the board would carry the long id. The user took the first form (point 31).

*Alternative:* the check at the creation of a task alone. Rejected: a workflow
of the catalog, or the default of a repository, could refuse each new task after
an edit of another workflow. The check at the creation stays as the second
line, for the one path above that no save and no reset guards.

*Alternative:* the open of the database repairs or removes a workflow of the
user that a new shipped document breaks. Rejected: the upgrade would change or
delete a document that the user wrote.

*Alternative:* a step form that runs the other workflow as a nested walk at run
time. Rejected: the task would need a stack of positions, each read of a task
would need the catalog, and a catalog edit could change a task under way.

### 4. A member of a parallel step is one agent

A parallel step holds its members in a `parallel` list. Each member has an agent
of its own, and takes no `gate` key and no `session` key. The step ends when
each member is completed or failed. Where a member failed, the task waits for
the other members and then goes to the failure target of the parallel step with
each return report. Each later entry runs each member again.

**The record of a parallel step.** A task has one position, so a parallel step
has one entry transition and one transition at its end (`workflows`, "Record of
a parallel step").

- The entry transition briefs each member. Each member owns the delivery mark
  of its own briefing, in the row of its state (Decision 9), because one mark on
  the transition cannot say which of two briefings is written.
- A step call of a member writes its state and its report in that row, and no
  transition, while another member runs. The newest transition of the task is
  then still the entry, which is what the scheduler reads.
- The call that ends the last member writes the one transition of the end, in
  the same write transaction as the state of that member and the check of the
  others. Two calls at the same time are two transactions in a row, and the
  second one makes the move.
- The reason of that transition is built from the rows, in the order of the
  `parallel` list and not of the calls: for each member the line `<id>:`, then
  its report, with a blank line between two members. Where each member
  completed, it holds each column report. Where one failed, it holds the return
  report of each failed member alone, because the agent of the failure target
  must read what to correct.
- The actor is `agent`, as for each move that a step call makes.
- The briefing of the step after it reads that reason as the report of the
  column before, with no new rule.

*Reason:* each step of a task works in one worktree. Two agents that commit there
at the same time break the `committed` gate. Work that writes in parallel belongs
in a fan-out step, where each subtask has a branch of its own.

*Alternative:* a member that is a sequence of steps with gates. Rejected for that
reason, and because a task would then need one position for each member.

*Alternative:* the first failure ends the step at once. Rejected: the agents of
the other members would lose their turns, and the failure target would get one
report where two defects exist.

### 5. A step with a `subflow` fans out

There is no each step, no `kind` key and no `planned-by` key. The user decided:
"the build step can be gone and make a child of the plan so we don't need the
kind and planned-by". An agent step can hold a `subflow` list, and it is then a
fan-out step. Its agent creates the subtasks, and each subtask runs the steps of
that subflow. The user named the key: "Instead of steps call it subflow, for the
actual build flow".

1. The task enters the step, and its agent gets the briefing, as on each other
   agent step. The agent does its work and creates the subtasks. A subtask that
   is created now stays `pending`.
2. The agent calls `complete_step`, and the gates of the step are checked. The
   step is then passed: the task stays `in_progress` on the step, it waits for
   its subtasks, and they start.
3. When each subtask is `finished` or `cancelled`, the daemon moves the task to
   the next step, in the transaction of the last move.

**For the user, who did not say these four rules. Each is one requirement of
`workflows`:**

- **The step ends when its agent passed it and each subtask is `finished` or
  `cancelled`: "Pass of a fan-out step", "End of a fan-out step".**
- **A failed subtask keeps the step open, and the daemon tells the agent of the
  step once, while the task waits for its subtasks or at the next pass of the
  step: "Failed subtask of a fan-out step".**
- **A task that comes back to the step briefs its agent again, and the agent can
  add subtasks before it passes the step again: "Later entry into a fan-out
  step".**
- **No `kind` key exists, and a step with a `parallel` list is a parallel step:
  "Forms of a step".**

The details of this design:

- The subtasks start at the pass, and not at their creation: no subtask starts
  before the agent of the step passed it (`goal-and-task-lifecycle`, "Start of a
  subtask"). The user agreed to this rule. *Reason:* the list of subtasks is
  complete before the first subtask starts, and the agent of the step writes no
  more on the branch that each subtask is cut from (Decision 10).
  *Alternative:* a subtask starts at its creation. Rejected: the first subtask
  could land while the agent of the step still works.
- The same rule holds for a task that comes back to the step. A subtask that did
  not start, new or from the earlier round, starts only after the agent passed
  the step again. A subtask that runs stays as it is.
- `plan` of `specification` has no gate, so its pass is the `complete_step` of
  its agent. A fan-out step of another workflow can have `committed`, `pushed`
  or `approved`, and its pass then needs each of them.
- On a fan-out step with the `approved` gate, the approval passes the step. So
  the user approves the list of subtasks before one of them starts.
- A fan-out step takes no `merged`, `request-merged` or `landed` gate: a subtask
  lands on the branch of its parent, and that branch would be gone or merged.
- While the task waits, `complete_step` is refused, because the daemon ends the
  step. `fail_step` of the agent of the step moves the task to its failure
  target, and leaves each subtask as it is. A subtask that runs goes on, and it
  can finish and land while the task is on another step. A subtask that did not
  start waits. The agent can cancel a subtask before it fails the step.
- When the task comes back to the step, each subtask of the earlier round stays
  as it is, and it counts for the end of the step as a new one does. So the step
  ends after the new pass when each subtask, old and new, is `finished` or
  `cancelled`.
- The agent of the step can create a subtask during the wait too, and that
  subtask starts at once.
- The pass and the end are each one transition (`workflows`, "Record of the pass
  of a fan-out step", "Record of the end of a fan-out step"). The pass has the
  step as its source and as its target: the completion, with the report and the
  actor `agent`, or the approval, with the actor `user` and the reason of an
  approval (Decision 7). The end
  goes from the step to the next step, or to `finished`, with the actor
  `daemon`.
- A transition from a step to the same step is an entry for the scheduler of
  today, which briefs the agent on the newest transition into its step. The
  wait of the task (Decision 9) tells the two cases apart. While the wait is
  set, such a transition is a pass or the start of an approval, and no entry:
  the scheduler briefs no agent. A send back of a step with no failure target
  (Decision 7) is such a transition too, but it clears the wait, so it is an
  entry and its agent gets the briefing.
- The reason of the end is what the next step must read: the report of the last
  completion of the step by its agent, then one line for each subtask, in the
  order of their creation, with its title and its status. A fan-out step with
  no subtask writes both transitions in the transaction of the pass, and the
  second one carries the report alone. A task from a goal has no completion of
  its `plan` step (Decision 13), so its reason has the lines alone.
- The parent saves the subflow of its fan-out step, with its own steps, at its
  creation. A subtask copies it from its parent. So a catalog edit changes
  no subtask of a task under way, also one that is created after the edit.
- The creation of a subtask staffs those steps. The creation of the parent does
  not.
- A step in the list can be a fan-out step, so a subtask can have subtasks of
  its own. The document fixes the depth of the tree.
- A subtask has no workflow of the catalog. Its workflow name is the name of its
  parent, then `/`, then the id of the fan-out step: `specification/plan`. A `/`
  is no character of a catalog name, so the name cannot be that of a workflow.
  *Alternative:* the name of its parent alone. Rejected: a list by workflow
  would show a subtask with the steps `develop`, `review` and `land` under
  `specification`.

*Reason:* the user decided it. The agent that plans the subtasks is the agent of
the step that holds their subflow, so a document needs no key that ties the two.

*Alternative:* an each step below a planning step, tied by `planned-by`. This
was the text before, and the user replaced it.

*Alternative:* the fan-out names a workflow of the catalog. This was the first
pick of this design, and the user replaced it. It needed a rule for a workflow
in use at a delete, and a later subtask could get other steps than an earlier
one.

### 6. A failure goes to the nearest agent step above

No step names the step that its failure goes to. The user removed the `on-fail`
key of the plan (Decision 4 of the plan): "on-fail makes no sense, when failing
the workflow goes to the previous one".

**For the user: one requirement states the rule, `workflows`, "Failure target of
a step".** Its text is:

> The failure target of a step SHALL be the nearest agent step above it in its
> list. An agent step with a `session` key counts, and a fan-out step counts.
> A parallel step and a member of one are no target. A step with no agent step
> above has no failure target, and its failure fails the task. No key of a
> document names a failure target. A failed member of a parallel step sends
> the task to the failure target of that parallel step.

- A failed validation below a fan-out step goes to that step, and to no step
  of its subflow: `validate` goes to `plan`.
- A failed member of a parallel step sends the task to the nearest agent step
  above the parallel step, when each other member is completed or failed
  (Decision 4).
- A send back at the `approved` gate goes the same way as a failure of that step
  (Decision 7).
- Each other requirement that moves a task back cites this one, and does not say
  the rule again.

The engine computes the target at each move from the saved steps. So the columns
that a task saved before the upgrade need no rewrite, and a converted document,
which has agent steps alone, moves back one column as before.

*Reason:* the user decided it. One rule is easy to read in a document and on the
board.

*Alternative:* the `on-fail` key of the plan, with this rule as its default. It
was in the first text of this design, and the user removed it.

*Alternative:* the step above, whatever its form. Rejected: a failure would land
on a parallel step, which has no agent of its own to brief.

### 7. The approval is a gate

There is no human step. The user decided that the approval is the gate
`approved` of an agent step. A step with that gate waits for a person after its
agent passes it.

1. The agent of the step calls `complete_step`. The task stays `in_progress` on
   the step, and it waits for the approval. No agent of the task has work, and
   each step call is refused.
2. The user approves. The task moves to the next step, or finishes from the last
   step. On a fan-out step, the approval passes the step, and the task then waits
   for its subtasks (Decision 5).
3. Or the user sends the step back, with a note. The task moves to the failure
   target of the step, and the agent of the target gets `back` and the note.

Only the user does 2 and 3. Each of the three writes one transition: the
completion with the report of the agent and the actor `agent`, the other two
with the actor `user` (`workflows`, "Record of an approval"). The reason of a
send back is its note. The reason of an approval is the report of the
completion, and then the note where the user gave one, after a blank line.
*Reason:* the briefing of the next step reads the reason of the move that
brought the task there. With the note alone, which is optional, the agent of
the next step would not get the report of the step before it.

**A second gate on the same step.** `gate` takes one gate or a list of two:
`approved`, and `committed` or `pushed`, such as `[committed, approved]`. The
order of the checks does not follow the order of the list: the second gate is
first, and the approval is last. The completion of the agent checks the second
gate, as it does today, and the wait starts only where that gate holds. The
approval checks the second gate again, and it is refused with the reason of the
gate where it no longer holds. It checks the gate as the completion passed it:
a completion with `no_change` passed `committed` with no commit past the base,
and the plain check would refuse each approval of it.

- *Reason for the list:* a step whose agent writes and whose user approves needs
  both, and a second step only for the approval would brief an agent that has
  nothing to do.
- *Reason for the second check:* a gate is the condition on which a task leaves
  its step. A file that changed during the wait would else go to the next step
  uncommitted.
- `approved` does not stand with `merged`, `request-merged` or `landed`. The
  work is on its base when such a gate holds, and a send back could not undo it.
- *Alternative:* `approved` stands alone on a step. Rejected for the reason of
  the list.
- *Alternative:* a key of its own, such as `approval: user`. Rejected: the user
  decided that the approval is a gate.

**A send back from a step with no failure target.** The first step of a list has
none. Its send back runs the step again: its own agent gets `back` and the note.
*Reason:* the user sends work back so that an agent changes it. *Alternative:*
the task fails, as it does when the agent of a first step fails it. Rejected: a
workflow with one step and an approval would fail at each send back.

### 8. The landing of a task is fixed at its creation

A task takes the `landing` of its repository at its creation, and a subtask
always lands by a squash merge (Decision 10 of the plan). The `landed` gate reads
the landing of the task: it passes as `merged` for a squash merge, and as
`request_merged` for a request. Each rule of a `merged` or `request-merged`
column applies to the step ("Rules of a landing step"), so the engine gets one
branch at the gate and no second set of rules.

*Alternative:* the gate reads the repository at each use. Rejected: an edit
between the briefing and the gate leaves a task that cannot pass, with a skill
for the other landing.

### 9. The task tree in the store

One table holds the tree.

- `tasks` gets `parent_id` (nullable, a reference to `tasks.id`), `parent_step`
  (the id of the fan-out step that a subtask belongs to) and `landing` (`merge` or
  `pr`). `goal_id` goes: for a task of a goal, `parent_id` is the old `goal_id`,
  because the task that the upgrade makes from a goal keeps the id of the goal.
- `remote_task_steps` becomes the saved steps of each task, with new columns for
  the gates. A member is a row of the same table that names its parallel step. A
  step of a subflow is a row that names its fan-out step. So the table holds
  the whole document of the task, and a subtask copies the rows of the subflow
  of its fan-out step as its own steps. Each task of a goal gets a copy of the
  columns of its goal. `task_workflows` keeps the workflow name of each task,
  with no foreign key. A task of a goal has no such row today, because its goal
  holds the name. The migration writes one for each task of a goal, with the
  name of the workflow of that goal, before `goals` goes
  (`goal-and-task-lifecycle`, "Task of a goal at the upgrade"). The store keeps
  that name on each task that the goal had, and in no other place: the task from
  the goal
  records `plan-build`, and a subtask that is created after the upgrade records
  `plan-build/plan`, as the one rule of a subtask says (`goal-and-task-lifecycle`,
  "Steps of a subtask"). *Alternative:* a column for the name of the workflow of
  the goal, and an exception of that rule for such a subtask. Rejected: the name
  is a label, the steps come from the saved subflow in both cases, and two
  capabilities would state the name of a subtask.
- The rows of `goal_steps` become the subflow of the `plan` step of a task from
  a goal. A new subtask of such a task copies them, as each other subtask
  copies the subflow of its fan-out step.
- A new table holds the state of each member of a parallel step for the current
  entry: the task, the member, whether it runs, completed or failed, its report,
  and the delivery mark of its briefing. `tasks.step` names the parallel step.
  The end of the step builds the reason of its transition from these rows
  (Decision 4), and each later entry starts them again.
- `tasks` gets one nullable column for the wait of its current step: for an
  approval, or for its subtasks. The completion of the agent sets it. The
  approval moves it from the first value to the second on a fan-out step. A move
  to another step, a send back (also one that runs the same step again), a
  cancel and a retry clear it. The completion, the approval
  and the send back are each a row of `task_transitions`.
- An orchestrator session gets the id of its goal as its task, and the agent of
  the `plan` step of that task. A row of events or usage that names a goal alone
  names the task with that id.
- `repositories` gets `landing` and `specification`, each with a check of its
  values, and the default `specification` for `default_workflow`. Host sync
  carries the two options with the other settings of a repository
  (`crates/ariadne-daemon/src/hosts/sync.rs`).
- `workflows.document` holds the YAML text of a workflow, as it holds the text of
  today. The conversion rewrites each value that is not `NULL` (Decision 1).
- The view `task_index` is made again with the parent.

*Reason:* a subtask is a task. Each query, gate and cleanup that reads `tasks`
then covers the tree, and a tree of any depth needs no new table.

*Alternative:* keep `goals` as the table of each task with subtasks. Rejected:
two tables for one kind of work is the present state, which Decision 15 of the
plan ends, and a subtask with subtasks would be a row of both.

### 10. A subtask works from the branch of its parent

The base in effect of a subtask is the branch of its parent. Its worktree is cut
from that branch, its diff and its gates compare against it, and its landing is
a squash on it. Each present rule that reads the base in effect applies with no
change. A tree of three levels works the same way at each level.

The parent has that branch checked out in its own worktree. So the landing of a
subtask fast-forwards the base there, and not in the primary checkout: the
briefing of a landing step names the checkout that holds the base branch, which
is the primary checkout for a task with no parent and the worktree of the parent
for a subtask. `spec-flow` states the briefing. The steps of the merge skill stay
as they are.

**The worktree of the parent at a landing.** The fast-forward is
`git merge --ff-only` in the worktree of the parent, and no reset. So the
result is what that command does (`workflows`, "Landing of a subtask in the
worktree of its parent", "Uncommitted change that blocks the landing of a
subtask"):

| The worktree of the parent has | The fast-forward |
| --- | --- |
| No uncommitted change | Succeeds: the branch and the files have the squash |
| An uncommitted change, staged or not, to a file that the squash does not change | Succeeds, and that change stays as it was |
| An untracked file at a path that the squash does not add | Succeeds, and the file stays |
| An uncommitted change to a file that the squash changes | Refuses, and changes nothing |
| An untracked file at a path that the squash adds | Refuses, and changes nothing |

With a remote, the push comes before the fast-forward, so a refused
fast-forward leaves the squash on the remote branch of the parent alone. The
`merged` gate of today reads the fetched branch where a remote exists, and
would pass. The worktree of the parent would then lack a landed squash, and the
next subtask would be cut from a branch without it. So a `landed` or `merged`
gate of a subtask on the host of its parent checks the local branch of the
parent too (`workflows`, "Local branch of the parent at a landing gate"), and
the subtask stays on its landing step until the fast-forward succeeds. The
check is on the branch of the subtask and on the merge commit. The merge commit
alone is not enough: the agent reads it from the base with `git rev-parse`, so
after a refused fast-forward it is the old tip of the local branch, which each
branch holds. The check holds for a completion with `no_change` too: after the
push, the branch of the subtask has no commit past the fetched base, and the
merge skill of today would then pass the work with nothing to land. The gate of a task
with no parent does not change. A parent from a goal has no branch and no
worktree, and its subtasks land as a task with no parent does.

*Alternative:* the landing resets the worktree of the parent to the new
branch. Rejected: it destroys a change of the parent, and the merge skill never
resets.

*Alternative:* the gate reads the fetched branch alone, as for a task with no
parent. Rejected for the reason above: the primary checkout is no place of work
of a task, and the worktree of a parent is.

The landing pushes `HEAD:<base>` where a remote exists, so the remote gets the
branch of the parent, as it gets a named base today. A subtask on another host
can reach its parent in no other way.

*Alternative:* each subtask works on the branch of its parent. Rejected: two
subtasks would share one branch and one worktree.

*Alternative:* a subtask lands with no push. Rejected: the `merged` gate would
need a second rule, and a far subtask could not land.

### 11. Cancel, failure, retry and deletion in the tree

- A cancel of a task cancels each subtask that is not `finished` or `cancelled`,
  down the tree, with the reason.
- A failure of a task changes no subtask: one under way runs to its end, and one
  that waits does not start, because its parent is not `in_progress` on the
  fan-out step.
- A `failed` parent can be retried, so it is no end of its subtasks. Each rule
  that acts on the subtasks of a parent names the two statuses `finished` and
  `cancelled`: the removal of their worktrees, the base branch that a cleanup
  keeps, and the state of a far subtask that no report of its host changes
  (`repositories-branches-and-worktrees`, "Worktree of a failed or cancelled
  task", "Base branch at the cleanup of a task"; `goal-and-task-lifecycle`,
  "Cancelled far task").
- A retry starts at the first step, as today, and leaves each subtask as it is.
- A deletion takes the subtasks, and is refused while one of them is `pending`,
  `ready` or `in_progress`.
- A subtask whose steps hold a fan-out step has subtasks of its own. The document
  fixes the depth of the tree, and nothing caps its width.

*Reason:* a cancel is the wish of a person to stop the work. A failure is one
step that gave up, and the work of the subtasks can still be good.

*Alternative:* a failure of a parent cancels its subtasks. Rejected: a retry
would then find the work of each subtask cancelled.

### 12. No new task with no workflow

A create that names no workflow takes the default workflow of its repository. A
task with no workflow from an earlier release keeps its one agent and ends by the
present rules.

*Reason:* a task runs a workflow (the Summary of the plan), and a workflow with
one step does the same work. *Alternative:* an explicit value in the create for
"no workflow". Rejected: one more kind of task on each surface.

### 13. The upgrade

The conversion of the goals and the tasks is SQL in a migration, as the upgrade
of the pull request operations was (`0029_pr_operation_tasks.sql`). The
conversion of the documents and the new task of a goal in planning need the
parser and the seeded `specification` workflow, so they run in code at the first
open after the migrations (see the Migration Plan).

| What exists | What the upgrade makes |
| --- | --- |
| A goal | One task with no parent, with the id of the goal and no branch |
| An `active` goal | That task, `in_progress` on its one fixed step `plan`, which is passed: the task waits for its subtasks |
| A `completed` goal | That task, `finished` |
| A `cancelled` goal | That task, `cancelled` |
| A goal in `planning` | That task, `cancelled`; and one new task on `specification` |
| A task of a goal | A subtask of that task, with each of its records |
| A task without a goal | A task with no parent, with each of its records |
| A repository | `landing` is `pr` where its default workflow is `develop-review-pr`, else `merge`; `specification` is `openspec` |
| A stored workflow document | The same workflow, with its document in YAML and the same columns |
| A removed workflow with no document of the user | Gone; each repository default that named it is `specification` |
| A removed workflow with a document of the user | A workflow of the user, under its name, with that document in YAML |
| A workflow of the user | As it is, with its document in YAML |

- A task from a goal keeps the id of the goal. *Reason:* each session, event,
  usage row and worktree path that names the goal then names the task, with no
  rewrite. Two ids of one table cannot collide: both are ULIDs.
- A task from a goal has no branch, and its subtasks keep the base that they had:
  the named base of the goal, else the base of their repository. *Reason:* a goal
  had no branch, and its tasks landed on the base. Nothing that is under way
  changes its target.
- A workflow of the user that has the name `plan-build` before the upgrade gets
  the name `plan-build-2`, or the first free name after it, with its repository
  defaults and the tasks that name it (`workflows`, "Workflow of the user under
  the reserved name at the upgrade"). The migration does it before it writes
  `plan-build` for a task from a goal, and the document gets the new name when
  the open converts it. *Alternative:* the upgrade drops the row, as an earlier
  upgrade dropped the operation rows. Rejected: those rows were shipped, and
  this one is a document of the user.
- A workflow of the user under the name `specification` or
  `develop-review-land` becomes the built-in of that name, with its document
  over the shipped one, as for each name that the catalog gains (`workflows`,
  "Adoption of a user workflow"). A reset gives the shipped document. The new
  task of a goal in planning then runs on the document of the user, with one
  agent for each step that takes one (`goal-and-task-lifecycle`, "Agents of the
  new task for a goal in planning").
- The fixed step `plan` is a fan-out step, under the reserved workflow name
  `plan-build`. The orchestrator of the goal is its agent, so it is the
  orchestrator of each subtask. Its subflow is the columns that the goal saved, so
  a new subtask gets them as each other subtask gets its steps, and its workflow
  name is `plan-build/plan`. Each task that the goal had keeps the workflow name
  that it had (Decision 9).
- An `active` goal whose tasks are all `finished` or `cancelled` is a finished
  task after the upgrade.
  *Alternative:* a last step that waits for the orchestrator, as `complete_goal`
  does today. Rejected: the converted task would need a path of its own.
- The repository default moves to `specification` (Decision 18 of the plan), and
  the `landing` option keeps the choice that the two old workflows held (Decision
  22 of the plan). A default that names a workflow of the user stays.
  *Alternative:* `develop-review-land`. Rejected: it would keep each repository
  off the default flow.

**A goal in planning.** The user decided: such a goal is cancelled, and it is
created again on the `specification` workflow.

- The goal becomes a `cancelled` task with its id and its sessions, as each other
  goal becomes a task. Its reason names the upgrade and the new task.
- Each task of the goal that is not `finished` or `cancelled` becomes a
  `cancelled` subtask of that `cancelled` task, with a reason that names the
  upgrade and the new task too. A `finished` task stays a `finished` subtask, as
  history (point 38). *Reason:* a goal in planning can hold a task from an
  earlier release (`planning-a-goal`, "Held task of an earlier release"), which
  waits for an approval that never comes now. A cancelled parent with a subtask
  that could start would do work that no specification covers.
- One new task with no parent takes its place. It has the title, the repository
  and the named base of the goal. Its description is the description of the goal
  and then the text of the last plan revision, so the agent of `specify` of the
  new task starts from the plan that existed.
- The new task has four agents: one for each of `specify`, `review-spec`, `plan`
  and `validate`. The last `land` runs in the session of the agent of `specify`.
  Each of the four gets the model and the effort of the orchestrator of the
  goal, the skills of its step, no brief and a new session. *Reason:* a goal in
  planning has one pin, that of its orchestrator (`models-effort-and-pins`, "Pin
  of the orchestrator"), and no other choice of the user exists to copy.
- The upgrade checks no rank. An agent keeps the model of the orchestrator also
  where its rank is outside the `ranks` of its step. *Reason:* the ranks of a
  step guide the choice of a model, and no create refuses a model by its rank
  today. The user can change the model of an agent of the new task, as of each
  other task. *Alternative:* the upgrade takes another model of a rank that the
  step names. Rejected: the upgrade would choose a model that the user did not
  choose, and a catalog can have no such model.
- **For the user, who did not say it: the new task starts at the first run after
  the upgrade, as each new task does.** It is `ready`, and then the agent of
  `specify` starts. *Reason:* the orchestrator of a goal in planning ran before
  the upgrade too, so the upgrade starts no work that was not under way. The user
  cancels a new task that is not wanted. *Alternative:* the new task waits until
  the user starts it. Rejected for now: no status of a task holds a task that is
  complete and not started, so it needs a new state on each surface.
- The migration records each goal in planning in a table of its own. The open
  creates the new task and removes the record in one transaction, so a second
  open, or an open that stopped halfway, creates no second task.

### 14. The board shows the tree, and a mark for each form

The board stays one dense table with one row for each task.

- A subtask row stands below the row of its parent, indented, and the parent row
  opens and closes its subtasks. The groups by goal go: the tree is the group.
- The flow of a subtask is the row of that subtask. So a nested flow needs no
  nested lanes: the mark of the fan-out step of the parent shows how many
  subtasks are `finished` or `cancelled`, and the rows below show each flow.
- The workflow cell shows one mark for each saved step of the task, in order. An
  agent step is the mark of today. A step with the `approved` gate shows that
  gate, and it has the state "waits for you" while the task waits for its
  approval. A fan-out step shows `done / all` of its subtasks, where a subtask is
  done when it is `finished` or `cancelled`, and the steps of
  its subflow are the marks of each subtask row. A parallel step is one mark that
  holds one small mark for each member, each with its own state.
- The steps that an include expanded to are marks as each other step.

*Reason:* the board is already a table of tasks, and a subtask is a task. The
narrowest board stays usable because a parallel step stacks its members in the
width of one mark. `spec-surfaces` states the screens.

*Alternative:* a swimlane for each parent with its subtasks as cards. Rejected:
it is a second board, and a tree of three levels has no place in it.

### 15. No step squashes the specification

The specification stays on the branch of the task as the commits that `specify`
made. No step squashes it, and `plan` has no gate. The last landing squashes the
whole branch. The user decided it, and it replaces the answer to point 10.

Nothing lands on the base before the last step of the task, and each subtask
still has the specification. The worktree of a subtask is cut from the branch of
its parent, and not from the base (Decision 10), and the specification is on
that branch. A subtask that starts later also has the code that each earlier
subtask landed on that branch (`repositories-branches-and-worktrees`, "One
worktree for a task").

The `committed` gate of `specify` proves that the specification is committed
before the review, and a send back goes through that gate again. So the branch
holds the approved text when `plan` starts.

A subtask on another host needs the branch of its parent at its start, and no
gate before `plan` pushes it. `spec-hosts` states how that host gets the branch.

*Alternative:* `plan` squashes the specification commits into one, behind a
`committed` gate. It was the text before, and the user removed it. The last
landing squashes the branch in each case, and a squash in the middle rewrites
commits that a subtask can be cut from.

*Alternative:* the agent of `specify` writes the specification on a branch of
its own, and a step merges that branch. Rejected: the language would need a new
part for one use.

### 16. The split of this change, and the name of the capability

This task changed each requirement of its three capabilities that the language,
the gates, the step moves, the task tree, the repository options and the upgrade
replace. The lists below name each requirement that it left, with the task that
gets it. `goal-and-task-lifecycle` keeps its folder name: a rename is a change of
its own, and each citation of the capability would change with it.

### 17. How the deltas change a requirement

`openspec validate --strict` refuses a MODIFIED block that lacks a scenario name
of the present requirement. So the deltas use three forms:

- **MODIFIED**, with each present scenario name, where the requirement stays.
- **RENAMED and MODIFIED**, where only the title named a goal.
- **REMOVED and ADDED under a new title**, where a scenario name named a goal, or
  where the requirement states a rule of the text form that YAML has no place
  for. The reason and the migration of the removed block name the new one.

Where a scenario only named a goal, its body now names the task or the subtask
that took its place. Where a scenario of the document syntax showed a line of the
text form, its body now shows the same case in YAML ("A name with capitals", "An
id with a space", "Two skills", "A blank list", "A column with a title alone",
"No column"). These scenarios keep their name and change more than that, because
the old body is no longer true:

| Capability | Requirement | Scenario | Why |
| --- | --- | --- | --- |
| `workflows` | Gate line | An unknown gate | Its body named `approved` as a word that is no gate. `approved` is a gate now, so the body names another word |
| `workflows` | The singular rank key | A rank line | A `rank:` line was a description line. YAML has no line without a key, so `rank` is a key that no step takes |
| `workflows` | Completion of a step | Adjacent columns only | A failure target can be a step that is not adjacent; the scenario now covers a completion |
| `workflows` | Caller of a step call | The orchestrator | The orchestrator of a subtask is an agent of its parent |
| `workflows` | Task with no workflow | Staffing of such a task | No create makes such a task; the rule now covers an edit |
| `goal-and-task-lifecycle` | Status of a task on its columns | A step move | As the row of "Adjacent columns only" |
| `goal-and-task-lifecycle` | Deletion of a task | A failed task of an active goal | The goal is a task from a goal |
| `goal-and-task-lifecycle` | Replacement of a supplied title | A provisional goal title | The goal is a task from a goal |
| `goal-and-task-lifecycle` | Staffing with no workflow | Two agents | As the row of "Staffing of such a task" |
| `goal-and-task-lifecycle` | Named base of a task | A task with no workflow | A create with no workflow now takes the default workflow |
| `repositories-branches-and-worktrees` | Base branch at the cleanup of a task | A goal on the branch of a task | The goal is a task from a goal |
| `repositories-branches-and-worktrees` | Place of the agent of a task from a goal | An orchestrator | The orchestrator of a new task works in the worktree of its task |
| `repositories-branches-and-worktrees` | Default workflow of a new repository | Another default | `workflows` states what a create does with the default |
| `desktop-app` | Refused line in the workflow editor | An unknown rank on line 2 | A YAML document has no rank on its line 2. The name stays, because a MODIFIED block keeps it, and the body names line 5 |
| `desktop-app` | Each requirement of the workflow help and of the preview | Each one that shows a line of the text form | Its body shows the same case in YAML |
| `desktop-app` | Clear filters on the sessions screen | Both chips | The screen has one chip for a task and its subtasks, so no second chip stands beside it |
| `desktop-app` | Settings row of the New dialog | Row of each kind | The dialog has one form, so the body has one row |

The titles "Gate line", "Session line", "Skills line", "Ranks line", "Keys of a
column" and their like keep the words "line" and "column". A key of a YAML step
is still a line, and an agent step is the column of each present requirement
(`workflows`, "Forms of a step"). A rename of each title would change each
citation of it for no change of behavior.

### 18. The skills of the flow

The user decided the split: `spec-writing` questions the user hard before it
writes, and `orchestration` only splits, staffs and attends. Ariadne ships
fifteen skills. Three are new: `spec-review`, `validation` and `openspec`. This
table says, for each skill of the release before, what the flow changes and what
stays (`skills-and-staffed-agents`).

| Skill | What changes | What stays |
| --- | --- | --- |
| `orchestration` | It loses each question rule, the plan document, plan mode and the wait for an approval. Its steps are: read the task and its specification, split the work list, write each ticket, staff, pass the work, attend. It asks the user only when a task cannot go on, and it returns the work where the specification is wrong | The unit of work, the four sections of a ticket, the dependency rules, the staffing and model rules, the answer to a failed task, and the rule that a task that talks to the user holds one open question |
| `spec-writing` | It asks the user itself, with each question rule that `orchestration` held. It writes in the format of the specification tool, with a work list. It commits when no point is open, and asks nobody to agree. It has a rule for a return | Claims that a test can check, the scope with its boundaries, one commit, no code |
| `coding` | Where the ticket names a specification, it reads it, builds the named items, marks them in the work list in its commit, and changes no requirement | Each other step and rule |
| `code-review` | Where the ticket names a specification, it judges the change against it too. A changed requirement and an unmarked item are must-fix | Each other step and rule, and its lens for a specification in a diff |
| `merge` | One failure rule more: a fast-forward that a file of the checkout blocks goes to the requester, and is no moved base | Each step. The checkout that it fast-forwards is the one that the briefing names (Decision 10) |
| `pr-babysit` | Nothing in its text. The request of a task with subtasks has the branch of the task as its head, and no subtask of a shipped workflow holds the skill | Each step and rule |
| `architecture-review`, `conflict-resolution`, `documentation`, `research`, `explainer`, `pr-reviewer` | Nothing | The whole text |

`spec-review` is a skill of its own again. An earlier release merged it into
`code-review`, because each staffing held both. The `review-spec` step holds it
alone, before any code exists, so the count that justified the merge no longer
applies. `code-review` keeps its lens for a specification in a diff.

*Alternative:* `review-spec` names `code-review`. Rejected by the user (change 7):
that skill reads a diff of code against a ticket, and ends with a verdict for
each criterion of a ticket.

*Alternative:* `validation` repairs what it finds. Rejected: the agent that
judges the result would then judge its own work. A failure goes to `plan`, and a
subtask repairs it.

### 19. Where each question rule went

The present `orchestration` skill holds the question rules. Each one moves, and
none is lost:

| Rule of `orchestration` | Where it is now |
| --- | --- |
| Ask every open point, one question at a time, and only where the answer changes what gets built | `skills-and-staffed-agents`, "Question rules of spec-writing"; `planning-a-goal`, "Questions until nothing is open" |
| Ask with the question tool, not in turn text; one question in each call; the answer is the tool result, so go on in the same turn; ask the next question after the answer; no second question in the context or the options | "Form of a question in spec-writing"; `planning-a-goal`, "No question in the turn text", "One question for each call", "Next question in the same turn" |
| The five parts of a question, and the recommended option first with "(Recommended)" and its reason | "Form of a question in spec-writing"; `planning-a-goal`, "Form of a question", "Parts of a question in the tool" |
| Ask nothing that a stage settles; ask nothing about the tasks, the models, the tracer size or the dependencies; ask no approval question | "Question rules of spec-writing"; `planning-a-goal`, "No question about the decisions", "No question about what a column settles" |
| A turn while a question is open | "Form of a question in spec-writing"; `planning-a-goal`, "Turn while a question is open" |
| The rules for a text that comes back: keep the edits of the user, repair only what broke, ask a point that opens, list each change with its reason | "Return in spec-writing"; `planning-a-goal`, "Return of a specification", "Question in a review", "List of the changes" |
| The four excuses of "Do not tell yourself" about a clear goal, two questions in one call, and an agreement | "Question rules that left orchestration" |
| A task that is a conversation with the user holds one open question | It stays in `orchestration` ("Question rules that left orchestration"; `planning-a-goal`, "Chain of tasks that talk to the user") |

`spec-writing` asks no question of agreement. The review of `review-spec` and
the `approved` gate are the agreement, so a question before the commit would ask
the user two times.

### 20. The seat of each agent, and the requester

The agent of each fan-out step has the `orchestrator` seat, and each other step
agent has the `agent` seat, the agent of `specify` too (point 37). The tools of
the `orchestrator` seat are those of today without `read_plan`, `write_plan` and
`complete_goal`, and with `complete_step` and `fail_step`. A save refuses
`orchestration` on a step with no `subflow` and on a member of a parallel step,
with a text of its own (`workflows`, "Step that can name orchestration").

The requester of a seat text depends on the task. For an agent of a subtask it
is the orchestrator, reached with `post_to_session`. A task with no parent has
no orchestrator, so the requester of each of its agents is the user
(`prompts-and-simplified-technical-english`, "Requester by the parent of a
task"). The question rule by seat changes with it: the orchestrator asks only
when a subtask cannot go on, and an agent asks where its skill says or where the
task cannot go on.

*Alternative:* the agent of `specify` has the `orchestrator` seat, because it
talks to the user. Rejected: that seat has the tools that create and staff
subtasks, and `specify` creates none.

### 21. One skill for each specification tool

Ariadne ships one skill for each specification tool, and the first is `openspec`
(point 34). The daemon adds it, after the skills of the step and the skill of
the landing, to each agent that holds `spec-writing`, `spec-review`, `validation`
or `orchestration`. The develop and the review agent of a subtask do not get it:
their ticket names the specification and its items. The user can edit the skill
as each other one. Its text keeps the rule of Decision 14 of the plan: a command
of the repository's own wins over the pinned one.

The pinned command comes from one constant, and it is in the supplement of the
skill alone, because a shipped skill names no version. The skill says to
initialize a repository that has no `openspec/` folder, on the branch of the
task. So the base branch gets the folder when the task lands, and not before.

`ariadne doctor` reports a host with no Node as a warning. A failure would be
wrong for a host that runs only `develop-review-land`.

*Alternative:* the flow skills name OpenSpec. Rejected: the seam would be in
four skills, and a second tool would change each of them.

*Alternative:* the daemon runs the validation and the close. Rejected for this
change: a command of the repository's own must win, and only an agent reads the
rules of the repository.

### 22. The attention of a task that waits

A task that waits for its approval raises one attention item, from a producer
that reads the task and its transitions alone. No agent of it is nudged while it
waits. A task that waits for its subtasks raises no item by itself: each subtask
raises its own, and the daemon ends the step. So each item and each repeat for a
goal with no task left goes, and so does each planning item.

The orchestrator of a waiting task is kept and never nudged. It is resumed to
hear of a failed subtask. Where it cannot start then, the task keeps its wait,
each subtask runs on, and one item tells the user (point 36). The task has a
give-up mark for it, and a failed subtask then shows its own item at once.
Before the pass of its step, that agent is a step agent as each other one, and
the task fails.

*Alternative:* the task fails when its orchestrator cannot start after the
pass. Rejected: the subtasks under way would lose their parent for a defect of
one session, and a retry of the task starts at `specify`.

### 23. No plan mode

No agent works in plan mode. The agent of `specify` writes files and commits,
which plan mode forbids, and the orchestrator calls tools that change the
store. So each plan mode requirement of `acp-runtime` goes, with the answers
that the daemon gave for `ExitPlanMode` and for the tools of Ariadne in plan
mode. Each tool of each session gets the answer of the permission mode of its
repository. The call that puts Claude in `default` at a launch stays.

### 24. The plan document at the upgrade

A goal keeps its plan at the upgrade as text (point 35). The description of the
task that the upgrade makes from a goal is the description of the goal, and
then the text of the approved revision of its plan document, or of the last
revision where none is approved. The store then holds no plan document. This
task changed `goal-and-task-lifecycle`, "Goal at the upgrade" for it, which
`spec-model` wrote.

*Alternative:* the plan document is deleted. Rejected: the orchestrator of an
`active` goal still attends its subtasks, and it reads the plan for the reason
of each one.

### 25. The supplements and their caps

Thirteen supplements ship. The `orchestration` supplement loses the form of the
plan document and the three removed calls, and it gets `complete_step` and
`fail_step`: its cap goes from 2,800 to 1,900. `spec-review` and `validation`
get a supplement of the `agent` seat with the two step calls, as `code-review`
has, with caps of 300 and 350. `openspec` gets the same supplement for the
`agent` and the `orchestrator` seat, with the pinned command, and a cap of 600
for each. The total is 7,980. The build task argues each cap in the
documentation of its test, as the present caps are argued.

### 26. A tree runs on this daemon, and its subtasks spread

A task that names no host and has a fan-out step runs on `local` (point 39), and
each of its subtasks is placed on its own. That is what a goal does today: its
orchestrator is here and its tasks are on each host. A create that names a host
puts the whole tree there, because the subtasks of a far task run on its worker
(point 40).

- The worker of a far parent makes, starts and lands each subtask itself, with no
  draft and no authorization. The source learns of it from the link stream, and
  from the batched read where the stream did not resume.
- A subtask that a worker made has its parent on that worker. So each rule of a
  local subtask holds there: the landing in the worktree of the parent, the local
  branch at the gate, and a post between the two agents, also with no open stream
  of the source. The source marks such a subtask `finished` at the report, with
  no fetch and no merge: the squash is on the worker.
- A parent that waits for its subtasks or for its approval runs no agent, so it
  does not count as an active task of its host. Else this daemon would rank
  behind each other host for a task that uses nothing.

*Alternative:* the source places the subtasks of a far parent. Rejected by the
user: a worker would have to create tasks on the source, and the link has no
write from a host to the source.

*Alternative:* a whole tree is placed on any free host. Rejected by the user: the
work of the tree would then stay on that one host.

### 27. The branch of a parent goes through the remote

The remote is the only place that both hosts reach.

1. The source pushes the local branch of the parent before it authorizes a far
   subtask, also with the forge integration off (point 41). The draft names that
   branch as its `base_branch`, so the worker uses the named base path that
   exists.
2. The agent of the subtask pushes its squash to that branch. The gate on the
   worker reads the fetched branch, and no local one.
3. When the worker reports `finished`, the source fetches the branch and merges it
   in the worktree of the parent (point 42). Only then is the subtask `finished`
   at the source. So each rule that reads `finished` stays as it is: the
   dependents, the end of the fan-out step and the counts on the board.

All three steps are for a parent on this daemon that has a branch. A far subtask
of a task from a goal lands on its base in effect by its own landing, as it did
before the upgrade (Decision 13), and it is `finished` at the report.

The merge is a fast-forward in the usual case: nobody commits on the branch of
the parent while its subtasks run. A parent that left its fan-out step can have a
commit of its own. The source then makes a merge commit and pushes it, so that
the local and the remote branch are the same for the next landing. The last
landing squashes the branch, so that merge commit reaches no base.

A blocked merge changes nothing. The subtask keeps `in_progress` with the paths
as its reason, the orchestrator gets one message, and the source tries again
after the far retry delay. This is the far form of "Uncommitted change that
blocks the landing of a subtask", where the gate refuses in the same case.

*Alternative:* `finished` at the report, and a second condition on the parent.
Rejected by the user: each rule that reads `finished` would need it too.

*Alternative:* a push only with the forge integration on. Rejected by the user: a
landing of a subtask pushes that branch in each case.

### 28. The linked path goes

The first form of a far task made a linked goal on the host and a linked task in
it. The worker draft protocol replaced it one day later, and no release tag
contains it. The upgrade keeps each record that exists (point 43):

| What exists | After the upgrade |
| --- | --- |
| A legacy far task that its host has | A far subtask of the task from its goal. It runs to its end, with cancel, retry and switch |
| A legacy far task that was not sent | A usual subtask that names its host, under its id |
| A linked goal on a host | A task of that host, as each other goal. It waits for its linked tasks, and ends with them |
| A far task of a goal in the draft protocol | A far subtask of the task from its goal, under its id |

A task from a goal keeps the id of the goal (Decision 13). So the id of the source
goal that a worker holds is the id of the parent after the upgrade, and neither
daemon must wait for the other one.

The source sends no end to a linked goal: the task from it ends by itself. A goal
that was cancelled while its host was away still sends the cancel of each linked
task.

A linked task is now each task that a daemon runs for another one
(`goal-and-task-lifecycle`, "Linked task"). The word stays because the fetch, the
gate and the diff of such a task differ from those of a local task.

### 29. Two releases on one link

One new capability, `task-tree-v1`, says that a worker takes the saved steps, the
landing and the parent of a task. It decides three things (point 44):

| Between | A new task | Host sync | Work under way |
| --- | --- | --- | --- |
| A new source and an older worker | Refused, or left out by the placement. The reason says to update the host | No workflow, no `landing`, no `specification` and no default workflow. One problem says to update the host. Each other setting goes | Goes on |
| An older source and a new worker | The worker refuses it. The refusal says to update the source | The worker refuses a document in the text form, and keeps its own | Goes on |

- The default workflow of a repository goes with the workflows: it can name
  `specification`, which an older host lacks, and that host would refuse the
  whole write of the repository.
- The worker still lists `goal-less-tasks-v1`. An older source checks it before it
  sends, and would else tell the user to update the worker, which is the wrong
  daemon.
- The digest gets a new `format`, because a repository digest covers two more
  fields. An unknown format already falls back to the full push, on both sides.
- The fleet state loses its goals, so its capability is `fleet-state-v2`. A daemon
  of the release before gets none.

*Alternative:* the source converts a YAML document back to the text form where it
has agent steps alone. Rejected by the user: a second converter, for hosts that
one update corrects.

### 30. The checks of a far create

The plan document checked each far task before the approval. The create of the
subtask now makes those checks, one for each subtask: the state, the protocol and
the checkout were there, and the skills and the efforts are new in `hosts`. A
refusal makes no subtask, and the orchestrator reads it as the answer of
`create_task`. So no draft is revoked for a second one that was refused. A draft
is revoked only where a worker that it does not name took it.

| Check or draft of `plan-documents` | Where it is now |
| --- | --- |
| "State of a far host" | `hosts`, "Host check before a far task", "Far task on a host that is not ready", "Far task on a host with no checkout", "Named host with no task tree support" |
| "Skills of a far host" | `hosts`, "Skill that the far host lacks" |
| "Models of a far host" | `hosts`, "Model that the far host does not list", "Disabled model of a far task" |
| "Efforts of a far host" | `hosts`, "Effort that the far host lacks" |
| "One host for all models of a task", "Model that no host runs", "Models with no common host" | `hosts`, "Eligible host", "Create that no host can run" |
| "Efforts of a task that names no host", "Efforts that a far host checks" | `hosts`, "Effort of a task that was placed" |
| "Draft on the worker of a far host" | `hosts`, "Draft of a subtask with a named host" |
| "Draft before the write", "Record of a draft" | `hosts`, "Reservation before the worker write" |
| "Worker that refuses a draft", "Revoke of the drafts" | `hosts`, "Draft of a subtask with a named host": the create of that one subtask is refused |
| "Answer of a worker that the draft does not name", "Revoke at a worker that the draft does not name" | `hosts`, "Worker that a create draft names", "Create draft at another worker", "Create draft that another worker took" |
| "Lost answer of a worker", "Draft again after a lost answer" | `hosts`, "Replay of a lost creation response", "Draft of a subtask with a named host" |

### 31. The approval of a far task, and Node on a worker

The user approves a far task through the source, and the worker checks the gates.
The source refuses an approval while the host is away, and keeps none for later:
an approval that arrives hours later could pass a state that the user did not
see. The source raises the one attention item, and the worker raises none for a
task that it does not own.

A worker with no Node gets a warning in the inspection of the host setup and in
`ariadne doctor` on that host, and it still gets tasks (point 45). Only the
agents of `specify`, `review-spec`, `plan` and `validate` hold `openspec`, and
with Decision 26 they run on a worker only where a create names it.

### 32. The fields of a task in the API

`TaskDto` and `TaskRowDto` say the whole state of a task in the tree, so that no
client derives it from a second read:

| Field | Value |
| --- | --- |
| `parent_id`, `parent_step` | The parent and its fan-out step, or null |
| `landing` | `merge` or `pr`, from the creation of the task. `merge` on a subtask |
| `wait` | `approval`, `subtasks` or null |
| `members` | For the current parallel step: the id, the title, the status (`running`, `completed` or `failed`) and the report of each member. A row leaves out the reports |
| `subtasks` | For each fan-out step: the count of the ended, of all and of the failed subtasks |
| `tree_usage` | The usage of the task with each of its subtasks |
| `steps` | The saved steps, with their form, on each row too |
| `issue_url` | The issue of a task with no parent, in `TaskDto` |

`goal_id` goes, and `goal_steps` of a workflow answer is `steps`. A step has a
`form` (`agent`, `parallel` or `include`), a list `gates` in the place of `gate`,
and its `subflow` or its `members`. A fan-out step is an agent step with a
`subflow`. A workflow also has its `description`, and `invalid` with the refusal of
a stored document that the conversion could not read.

The wait and the members go in the present task events. A new event type for each
would make each client join two streams of facts about one task.

*Alternative:* a status `waiting` of a task. Rejected: Decision 7 keeps the task
`in_progress`, and each present rule of a task that is under way stays true.

### 33. The filters of the tree

`task=<id>` names one task, and `tree=<id>` names a task with each of its subtasks,
in the lists of tasks, sessions, events and usage. The task list also takes
`parent=<id>` and `top=true`. `live=true` gives each tree whose top task is
`pending`, `ready` or `in_progress`, with its ended subtasks, because the count of a
fan-out step is wrong without them.

The filters `goal` and `no_goal` answer 400. A server that ignored them would give an
older client the whole list as a narrowed one. The `/v1/goals` routes and the
`ariadne goal` commands go with no alias: a goal has no meaning left that an alias
could keep.

### 34. The approval in each client

The two routes are `POST /v1/tasks/{id}/approve`, with an optional `note`, and
`POST /v1/tasks/{id}/send-back`, with a required one. No agent session can call them.
The CLI has the same two commands and asks for no confirmation.

In the desktop app, one place approves: the block at the top of the task panel. It has
the report of the step, `Approve`, `Send back` with its note, and a link to the
changes. The attention item and the board row open that panel. So the user never
approves a step from a row that does not show what the step made.

The attention item has the producer `approval` and the target `task`. The item of a
given-up orchestrator has the producer `recovery` and the same target, because its
task still runs and its session does not.

### 35. The New dialog

The dialog has one form, and it makes a task. The repository starts on the last one,
and the workflow starts on the default of that repository. The dialog shows one agent
row for each step and each member that takes an agent. A step of a subflow has none:
the agent of the fan-out step staffs each subtask.
A row starts on the values of the last create on the same workflow, else on the
skills of the step with no model. `Use for all steps` copies one model and effort to
each row whose ranks permit it. A create with a row that has no model is refused and
names the steps. `--agent STEP=MODEL[@EFFORT]` and `--model` of the CLI do the same.

The dialog sends each create to the settings daemon, with the `host` where it is not
`local`, because a task that names a host is a far task of this daemon. So the
repositories and the workflows are those of `local`. The New dialog then opens the panel
of the task, and the starting state of today goes.

A task from an issue takes its title and its `issue_url`. The `Closes` line goes in
the body of the request, or in the squash commit of a merge landing. `Create task` is
disabled where `local` has no checkout of the repository.

### 36. The board, its groups and its links

The screen is `Tasks`, at `#/tasks`. An old `#/goals` link opens it, and `?goal=`
becomes `?task=`, because the converted task has the id of its goal. This one redirect
stays: a saved link is outside the reach of an upgrade.

- The Group control has `Subtasks under their task`, which is the first form, then
  `Group by status` and `No group`. The last two show a `Parent` column.
- The Active view has the live trees. The Finished view has the top tasks that are
  `finished`, `cancelled` or `failed`, with their subtasks.
- A parent is a usual row with a chevron. It shows `tree_usage` and the count of its
  fan-out step. A subtask whose parent is not loaded stands alone, with a link to it.
- A search shows each match with its parents, so that a match has its place.
- The Sessions screen has one chip for a task. Its control `With subtasks` changes
  `?task=` to `?tree=`.
- The goal panel goes. A task panel opens over each screen, and the breadcrumb of a
  subtask names its parent. `New subtask` is on the panel of a parent, only while it
  is on its fan-out step.

### 37. The workflow editor and the Skills screen

The editor keeps its parts: help, completion, marks and preview. Each one reads YAML
now. The preview draws a subflow inside its step, the members side by side, and an
include as a card that opens its steps. A document that the conversion could not read
shows its refusal and its text, and no preview. The Skills screen shows `openspec` with
the scope `Specification`, and marks `orchestration` as a skill of a fan-out step.

### 38. The work list, and the host work

`tasks.md` has one group for each build task of the goal, in the order of their
dependencies. `far-subtasks` builds the far subtasks, the far tree and the far tasks
between two releases. Each other item that `spec-hosts` stated is in the group that
builds the same part: host sync of the two options in `repo-options`, the workflow push
in `workflow-language`, the far approval in `human-step`, the members of a far task in
`parallel-steps`, the warning about Node in `openspec-tool`, the linked work in
`convert-goals`, and the fleet state and the removal of the linked path in
`remove-goal-engine`.

Some work changes hands between two groups:

- `repo-options` lists `task-tree-v1`, because it is the first group that must know a
  host of the release before. Ariadne has no release between the groups, so a daemon
  that lists it has the whole tree.
- `landed-gate` removes the two old workflows before `specification` exists. It
  moves each default to `develop-review-land`, and `specification-workflow` changes
  the target of that same step to `specification`. So no released upgrade moves a
  default to `develop-review-land`.
- `fan-out` keeps each subtask on the daemon of its parent, and refuses a host for
  it. `far-subtasks` removes that refusal.
- `workflow-skills` changes the skill `orchestration`, and `specification-workflow`
  changes the seat text and the supplement of the orchestrator. From there until
  `convert-goals`, the orchestrator of a goal reads the texts of a fan-out step. No
  release has that state.
- `workflow-language` parses and shows each form. It refuses a task on a form that no
  engine runs yet, and `fan-out`, `human-step` and `parallel-steps` each remove their
  part of that refusal.
- A goal keeps its work until `convert-goals`, and no surface creates one after
  `one-creation`.

No client shows the fleet state of a source, as today. It loses its goals, and no
screen and no command changes.

## Risks / Trade-offs

- **A workflow file in the old form outside the catalog is refused.** A user can
  hold such a file in a repository or in a script. → The refusal names the
  `workflow <name>` line and says that a workflow document is YAML. Each stored
  document is converted, so a read of the workflow gives the YAML text of the
  same columns. The manual and the release notes show the two forms side by side.
- **YAML has forms that surprise.** A plain `no` is a boolean in some readers, an
  alias can copy a step, and a misspelled key is valid YAML. → A scalar is read
  as its text, an anchor, an alias and a tag are refused, and a key that no step
  takes is refused with its line. So nothing passes in silence.
- **A YAML parser is a new dependency of `ariadne-core`.** → The build task of
  the language picks a crate that gives the line of each node, a key that
  appears two times and the source text of a plain scalar, and proves the three
  with tests. The document of a user is small, and the parser reads no other
  input.
- **The conversion writes the text of a user again.** The text form has no
  comment, so none is lost, but the layout changes. → The test of the conversion
  is the property of Decision 1, on the shipped documents of each earlier release
  and on a document with each part. The conversion and the other steps of the
  open are one transaction.
- **A stored document that the old reader refuses cannot be converted.** A save
  always checked the syntax, so such a document is one that an older release
  accepted under older rules. → It stays as it is, the catalog lists it, and no
  new task runs on it until a save writes YAML over it. The upgrade does not
  stop for it.
- **A description line that looked like a key stays description text.** A
  present `rank: fast` line is a part of the description after the conversion,
  as it was before. → "Columns of a converted document" has that scenario.
- **The conversion folds each run of white space in a title and in a
  description.** A YAML value cannot keep it. → The text that a reader sees on
  the board is the same. A title of white space alone becomes the id of its
  column.
- **A new release can change a shipped document that a workflow of the user
  includes.** No save guards that path. → The creation of a task on the
  including workflow is refused with the name of the include, until a save
  repairs it. A release that changes the ids of a shipped workflow says so in
  its notes.
- **A user can have a workflow under a name that this release takes.** → One
  under `plan-build` is renamed. One under `specification` or
  `develop-review-land` stays as the document over the built-in, and the
  default flow of that user is then that document until a reset.
- **A reset of a built-in can be refused.** → The refusal names the workflow
  that includes it. The user changes that workflow first.
- **A task from a goal does not keep the name of the workflow of its goal.** →
  Each task that the goal had keeps it. A subtask that is created after the
  upgrade has the columns of the goal under the name `plan-build/plan`.
- **Each goal in planning starts a new task at the upgrade.** → The orchestrator
  of such a goal ran before the upgrade too. The scheduler starts the new tasks
  under its present limits, and the user cancels one that is not wanted. The
  release notes say it. See the sentence for the user in Decision 13.
- **Two hosts on two releases hold two forms.** Host sync pushes a document to
  each worker host (`hosts`, "Workflow push route"). → `spec-hosts` states what
  the push does between a host that reads YAML and one that does not.
- **A task that waits for an approval waits until a person acts.** → The task
  is `in_progress`, and no agent of it uses tokens. `spec-flow` states the
  attention item of the wait. The user can cancel the task.
- **An approval is refused after a change by hand.** The approval checks the
  second gate again. → The refusal has the reason of that gate, so the user
  commits the change, or sends the step back.
- **The three steps of a subtask stand in two documents.** `specification` has
  them as the subflow of `plan`, and `develop-review-land` has the same three
  with two other descriptions. → `spec-flow` owns both texts. A test reads both
  shipped documents and compares the id, the skills, the ranks, the session and
  the gate of each of the three.
- **The landing of a subtask changes files in the worktree of its parent.** →
  `specify` has the `committed` gate, and the agents of `review-spec` and of
  `plan` write no file. So that worktree is clean when the first subtask lands.
  No gate proves it at `plan`, which has none. A fast-forward that a changed
  file blocks changes nothing, the gate of the landing step refuses, and the
  subtask stays on its landing step (Decision 10). With a remote, the squash is
  then on the remote branch of the parent and not on the local one, until the
  change is gone and the fast-forward succeeds. `spec-flow` states in the skills
  what the agent of the subtask sends, and to whom.
- **The remote gets the branch of each parent with subtasks.** → A named base
  does the same today. The removal of that copy is out of scope (`proposal.md`),
  and a request of the parent uses that branch as its head.
- **A fan-out step does not end while a subtask is `failed`.** → The agent of the
  step is told once, with the reason, and the board shows the subtask. The user
  or that agent retries or cancels it. The watchdog of a quiet fan-out step is
  `spec-flow`.
- **A parent that fails leaves subtasks under way.** → It is the agreed rule
  (Decision 11). A cancel of the parent stops each of them.
- **A retry of a task on `specification` starts at `specify`.** → A retry at the
  failed step is out of scope. The specification is on the branch, so the first
  steps have little to do.
- **An `active` goal whose tasks are all `finished` or `cancelled` finishes at
  the upgrade.** → The user
  who wanted more work in it creates a new task. The release notes say it.
- **The conversion rewrites each goal, and a defect there cannot be undone.** →
  One migration in one transaction. Its tests open a database with a goal in each
  status, a task in each status, a linked goal, a task in another repository and
  an operation task, and a second open changes nothing.
- **A save of a workflow can be refused because of another workflow.** A
  workflow that includes it would then have an id two times. → The refusal names
  that workflow, and the user changes one of the two. A delete of an included
  workflow is refused in the same way.
- **A workflow of the user can end a subtask in `request-merged`.** The request
  of such a subtask targets the branch of its parent, which the remote may lack.
  → The shipped workflows do not do it. `spec-flow` states the rule in
  `pull-requests`.
- **A far landing needs the remote two times.** The source pushes before the start
  and fetches after the end. → A failure of either keeps the subtask where it is,
  with the words of git as its reason, and the source tries again. A subtask with
  no named host runs here instead.
- **A blocked merge of a far squash can wait for a person.** → The reason names
  the paths, the orchestrator is told once, and a cancel ends the wait. The squash
  then stays on the remote branch of the parent, and the next merge brings it.
- **A tree that names a host stays on it.** Its subtasks do not spread, and a task
  with a subtask does not move. → The create says the host. With no host in the
  create, the subtasks spread.
- **A linked task whose first send had a lost answer can run two times.** The
  source has it as not sent, so it sends it again under its own id. → Only a
  database from before the draft protocol can hold one, and no release had that
  path.
- **A host of the release before is `failed` in the sync until its update.** → One
  problem says it, and its work under way goes on.
- **Between two tasks of this goal, the tree holds a part of the model.** The
  foreign key from a goal to its workflow blocks the removal of the two old
  workflows before the goals are converted. → See the order below. The change is
  archived once, by the last task.

## Migration Plan

The build tasks land on `feat/specification-first` in the order of the plan. Each
landing leaves a tree that passes its checks (Decision 25 of the plan). What a
database of a user sees is one upgrade, in this order:

1. The repository options. `landing` is set from the default workflow of each
   repository while that name is still there.
2. The new columns of a task and of its saved steps.
3. The rename of a workflow of the user under the name `plan-build`, and then
   the conversion of each goal, each task of a goal and each session, event and
   usage row. After it, no row names a goal, and no foreign key points from work
   to a workflow. The migration records each goal in planning.
4. At the open, after the migrations, in one transaction:
   1. the conversion of each stored document to YAML;
   2. the seeding of `specification` and `develop-review-land`;
   3. the move of each repository default that names a removed workflow with no
      document of the user;
   4. the removal of that workflow;
   5. the new task of each goal in planning, with its agents.

   The order is fixed: a repository default is a foreign key into the catalog,
   and the new task saves the steps of the seeded `specification`.

On the feature branch:

- The build task of the language lands the YAML parser, the conversion and the
  YAML text of each shipped document in one change, so that no tree reads two
  forms. `develop-review-merge` and `develop-review-pr` are shipped in YAML from
  that change until the task that removes them.
- `landed-gate` lands before `convert-goals`. Until the conversion, a goal still
  names its workflow, so `landed-gate` drops that foreign key in its own
  migration: a goal has its saved columns and needs only the name.

There is no way back. A database that the new release opened does not open in
the release before, as for each other migration.

## Answers of the user

The user answered the twelve points that this task sent, and then changed the
model nine times, each time after a sketch of `specification`. The user then
agreed to one reviewed format, which replaces each earlier sketch. The text is
written to that format.

| Point | Answer |
| --- | --- |
| 1. Syntax | YAML is the one format, and the upgrade converts each stored document. None of the three options that were sent. It replaces Decision 6 of the plan |
| 2. Reference | Expanded when a task saves its steps. The reviewed format names it an include |
| 3. Branch of a parallel step | One agent, with no gate and no session. The reviewed format names it a member of a `parallel` list |
| 4. Each step | A planning step, and the daemon ends the each step. Change 5 replaced this answer |
| 5. Landing | Fixed at the creation of the task |
| 6. No workflow | No new task with none |
| 7. Repository default | A default that names a removed workflow is `specification`. A default of the user stays |
| 8. Goal in planning | Cancelled, and created again on the `specification` workflow |
| 9. Active goal | Finishes when each subtask is `finished` or `cancelled` |
| 10. Specification commits | The step after the approval makes them one commit. The reviewed format replaced this answer: no step squashes the specification |
| 11. Split of the change | As Decision 16; `spec-hosts` is a new task |
| 12. Other capabilities | The later tasks change them |

| Change | What the user decided |
| --- | --- |
| 1. Format | YAML is the one format, and the upgrade converts each present document |
| 2. Approval | The approval is the gate `approved`, and no step kind. It changes Decision 3 of the plan. Only the user approves or sends back |
| 3. Close of the change | The validation agent closes the change in its step, after a pass. It replaces Decision 19 of the plan, and it closes the earlier point 23 |
| 4. Failure | No `on-fail` key exists. A failure goes to the nearest agent step above, and a task with none above fails. It changes Decision 4 of the plan, and it closes the earlier point 24 |
| 5. Fan-out | A step with a nested list of steps fans out: its agent creates the subtasks, and each subtask runs those steps. Change 9 names the key of that list. No each step, no `kind` key and no `planned-by` key exist. A fan-out names no workflow, the include stays, and Ariadne still ships `develop-review-land` |
| 6. Skills | `specify` names no `orchestration` skill. Change 8 keeps that skill for `plan`, and replaced the rest of this change |
| 7. Review skill | The step that reviews the specification names a `spec-review` skill, and not `code-review`. `spec-flow` states the skill |
| 8. Plan agent | `plan` has an agent of its own, with the `orchestration` skill and its own ranks, and no `session` key. The `orchestration` skill stays. The last `land` keeps `session: specify` |
| 9. Subflow | The key of the nested list of a fan-out step is `subflow`, and the requirements use that word. The `steps` list at the top of a document keeps its name |

The answers to points 13 to 33, which this task sent after the YAML answer, after the changes and after the reviewed format:

| Point | Answer |
| --- | --- |
| 13. Title of a step | Optional, and the id is the title |
| 14. A key that no step takes | Refused, with its line |
| 15. Type of a scalar | Each scalar is text. A list or a map in the place of a text is refused |
| 16. Anchor, alias and tag | Refused |
| 17. `skills` and `ranks` | A YAML list only |
| 18. Description | Always one line |
| 19. The old form after the upgrade | Refused, and no command converts it. `ariadne workflow show` prints the converted text |
| 20. A stored document that the old reader refuses | It stays. The catalog lists it, and no new task runs on it |
| 21. Start of the new task of a goal in planning | At the first run |
| 22. Agents of that new task | Each of the four agents has the model and the effort of the orchestrator of the goal, also where that model is outside the ranks of its step |
| 23. Close of the change | `validate` validates, and after a pass it closes the specification in the same step. Its gate is `committed`. `land` only lands |
| 24. Failure of `plan` | No `on-fail` key exists. A failure of `plan` goes to `review-spec`, the nearest agent step above |
| 25. `approved` with a second gate | `gate: [committed, approved]` is a list. The approval is last, and it checks the second gate again |
| 26. Send back from a step with no agent step above | That step runs again, and its agent gets the note |
| 27. An include in a subflow | Permitted |
| 28. Workflow name of a subtask | The name of the parent, `/`, and the id of the step that holds the subflow, such as `specification/plan` |
| 29. Start of the subtasks of a step | At the pass of that step |
| 30. `fail_step` during the wait for subtasks | It moves the task to the failure target, and each subtask stays as it is. The agent can cancel a subtask before it fails the step. At a later entry, each subtask of the earlier round counts for the end of the step |
| 31. Ids of the steps of an include | The steps keep their ids. A save checks each list as it is after the expansion, and a save of an included workflow is refused where it breaks a workflow that includes it |
| 32. Description of a workflow | Optional, because a converted document has none |
| 33. Word for an entry of a `parallel` list | "member" |

The reviewed format, which the user agreed to:

| Part | What the user agreed to |
| --- | --- |
| Names of the steps | Each step id and each title is a verb: `specify`, `review-spec`, `plan`, `develop`, `review`, `land`, `validate` |
| Skill of `specify` | `spec-writing`. No `specification` skill exists. `spec-flow` states `spec-writing`, `spec-review` and `validation` |
| Parallel step | Its list is `parallel`, and not `branches`. Its entries are not called branches: that word is the git branch |
| Include | `- include: <name>` copies another workflow, and has no other key |
| Description of a workflow | A `description` at the top, which the workflow picker shows |
| Gates | `gate` takes one value or a list, such as `[committed, approved]`. The approval is the last check |
| Ids | An id is unique in its own list. A subflow and the top list can hold the same id. A `session` names a step of its own list |
| Refusals | A save refuses an unknown key, a doubled key, an anchor and a value that is not text |
| Squash | `plan` makes no squash and has no gate. The last landing squashes the whole branch. A subtask starts only after the agent of its fan-out step passed it |
| Shipped workflows | The text of Decision 2, whole, with each name, each description and each rank list |

The answers to points 34 to 38, which the task of the flow sent. The user told
the orchestrator to take the recommended option of each of points 34 to 37, and
to agree for them where the text matches their answers. Point 38 came with that
agreement:

| Point | Answer |
| --- | --- |
| 34. Where the pinned OpenSpec reaches an agent | Ariadne ships one skill for each specification tool, and the first is `openspec`. The daemon adds it to each agent that holds `spec-writing`, `spec-review`, `validation` or `orchestration`. The user can edit it. Its text keeps the rule that a command of the repository's own wins over the pinned one |
| 35. The plan document of a goal at the upgrade | The description of the converted task is the description of the goal, and then the text of the approved revision, or of the last revision where none is approved |
| 36. The agent of `plan` that cannot start | After the pass, the task keeps its wait, each subtask runs on, and one attention item tells the user. Before the pass, the task fails, as for each other step agent |
| 37. The seat of each agent | The agent of each fan-out step has the `orchestrator` seat, with the tools of today without `read_plan`, `write_plan` and `complete_goal`, and with `complete_step` and `fail_step`. Each other step agent has the `agent` seat. A save refuses `orchestration` on a step with no `subflow` and on a member, with a text of its own |
| 38. The tasks of a goal in `planning` at the upgrade | The upgrade cancels each task of such a goal that is not `finished` or `cancelled`. It becomes a `cancelled` subtask of the `cancelled` task, and its reason names the upgrade and the new task, as the reason of its parent does. A `finished` task stays `finished`, as history |

Six decisions of that task, which the orchestrator agreed to as the answers of
the user already give them:

| Decision | What it says |
| --- | --- |
| Questions | The agent of `specify` asks with the question tool of its client. Each question rule moves to `spec-writing`, which asks no question of agreement |
| `orchestration` | It keeps the split, the tickets, the staffing, the model rules and the attention. It asks the user only when a subtask cannot go on, and it fails its step where the specification is wrong |
| The work list | The developer of a subtask marks its items in its commit, and changes no requirement of the approved specification. `validation` fails where an item is open |
| `ariadne doctor` | A host with no Node is a warning, and not a failure |
| Removed rules | Each plan mode requirement of `acp-runtime` goes. Each item and each repeat for a goal with no task left goes |
| Items for later tasks | Each item that the flow leaves to `spec-surfaces` or to `spec-hosts` is in the list below |

The answers to points 39 to 45, which the task of the hosts sent. The user told
the orchestrator to take the recommended option of each one:

| Point | Answer |
| --- | --- |
| 39. A task with a fan-out step that names no host | It runs on this daemon, and its subtasks go to each free host. A create that names a host puts the whole tree on that host |
| 40. The subtasks of a task on another host | They run on that same host. The source shows each one, and can cancel or retry it |
| 41. The branch of the parent for a far subtask | The daemon of the parent pushes it before it starts the subtask there, also with the forge integration off. After a failed push, a subtask with a named host waits and the daemon tries again. A subtask with no named host runs on this daemon |
| 42. The squash of a far subtask | The daemon of the parent fetches the branch and merges it in the worktree of the parent. The subtask is `finished` only after that. Where a file blocks the merge, the subtask stays `in_progress` with that reason, and the daemon tells the agent of `plan` once and tries again |
| 43. Linked goals | The linked path goes. A linked task that runs on its host goes on to its end, with cancel and retry. One that was not sent becomes a usual subtask for that host. The linked goal on the host becomes a task, and it ends when its tasks end |
| 44. Two releases | A host on the release before gets no new task, no workflow and neither repository option. Its sync shows one problem that says to update the host. A new host refuses a new task and a text-form workflow from an old source, and says to update the source |
| 45. A worker host with no Node | A warning only, from `ariadne doctor` and from the inspection of the host setup. The host still gets tasks |

Six decisions of that task from the present rules, which the orchestrator kept:

| Decision | What it says |
| --- | --- |
| Checks of a create | A create of a subtask on a named host checks the state, the checkout, the skills, the models and the efforts of that host. It replaces the far checks of the plan document. A refusal makes no subtask |
| Draft | A subtask with a named host is a draft on its host at its creation. It starts after the agent of `plan` passes the step and its dependencies are `finished` |
| Approval | The user approves or sends back a task on another host through the source. The source refuses it while that host is not ready |
| Move | A task that has a subtask does not move to another host. A subtask of a parent on this daemon moves as a task of a goal did |
| Task from a goal | Its subtasks have no parent branch. Each keeps its present base, with no push and no merge by the daemon |
| Fleet state | The list of work that each host shows of the source has tasks only, and a subtask names its parent |

The answers to points 46 to 59, which the task of the surfaces sent. The user told the
orchestrator to take the recommended option of each one:

| Point | Answer |
| --- | --- |
| 46. Name and route of the board | The screen is `Tasks`, at `#/tasks`. An old `#/goals` link opens it |
| 47. Kinds of the New dialog | One form with no kinds. It creates a task, and its workflow starts on the default of the repository. `Session` and `Goal` go, with their chords. This replaces a first answer, one dialog with a session and a task, whose question had a wrong premise: it said that a session with no task exists, and that session is a task with one agent |
| 48. Agents in the New dialog | One row for each step that takes an agent, filled from the last create on the same workflow, else with the skills of the step and no model. `Use for all steps` copies one model and effort to each row whose ranks permit it |
| 49. Agents in the CLI | `--agent STEP=MODEL[@EFFORT]` for a step, and `--model` with `--effort` for each step that no `--agent` names. A missing model is refused, with the names of the steps |
| 50. Approval routes and commands | `POST /v1/tasks/{id}/approve` with an optional `note`, and `POST /v1/tasks/{id}/send-back` with a required one. `ariadne task approve` and `ariadne task send-back` |
| 51. Place of the approval | A block in the task panel, with the report, `Approve`, and `Send back` with its note. The attention item and the board row open that panel |
| 52. Create of a subtask | `POST /v1/tasks` with `parent_id` and an optional `parent_step`, `ariadne task create --parent <id>`, and `New subtask` on the parent |
| 53. Filters of the tree | `task=<id>` for one task, and `tree=<id>` for a task with its subtasks. The task list also has `parent=<id>` and `top=true`. The CLI has `--tree`, `--parent` and `--top` |
| 54. Live trees | `live=true` keeps each tree whose top task is `pending`, `ready` or `in_progress`, with its ended subtasks |
| 55. Group control | `Subtasks under their task`, which is first, `Group by status` and `No group` |
| 56. Attach | `ariadne task attach <id> [--step ID]`. With no `--step`, it opens the agent of the current step |
| 57. Fields | `goal_id` goes, and `goal_steps` is `steps`, also in the agent tools. `parent_id`, `parent_step`, `landing`, `wait` and `members` are new, and the present task events carry them |
| 58. Metrics | The goal metrics go. The task metrics have the attribute `kind`, which is `task` or `subtask` |
| 59. Removed surfaces | Each `ariadne goal` command and each `/v1/goals` route goes, with no alias |

## Open points

No point is open. Each point that the tasks of the model, of the flow, of the hosts
and of the surfaces sent has its answer in "Answers of the user", and the text is
written to those answers.

## Requirements left to the later tasks of this change

Each of these still names a goal, a plan, the orchestrator or the text form, or
depends on a part that a later task states. This task did not change them.

**`spec-flow`** changed or removed each requirement of its list, and added the
new text that the model needed from the flow (Decisions 18 to 25). It left these
as they are, because each is still true of the new flow:

- `workflows`: "Return to develop", "Seeding of the workflows", "Choice of a
  model by the orchestrator", "Briefing line of a session column", "Task tool
  texts" and "Seats of a session". The sixteen requirements that name the `pr`
  column also stay: that column is each step whose landing is a request
  (`workflows`, "Rules of a landing step").
- `goal-and-task-lifecycle`: "Who cancels a task" and "Retry with an unstaffed
  column". They cite the capability `planning-a-goal`, which still states the
  answer of the orchestrator to a failed subtask.
- `planning-a-goal` keeps its folder name, for the reason of Decision 16. In it,
  "the orchestrator" is the agent of a fan-out step (`planning-a-goal`, "Agents
  of the specification workflow").

**`spec-surfaces`** changed or removed each requirement of its list, and added the new
surfaces that the model, the flow and the hosts needed (Decisions 32 to 38). It left
these as they are, because each is still true:

- `command-line-interface`: "Document of a workflow write" and "Workflow check" send
  the text whole. "Forms in the workflow list and the check" states what the check
  prints.
- `hosts`, "Work under way between two releases", which states the rule for a report
  between two releases. `http-api-event-stream-and-usage`, "Report of a far task
  between two releases" states its fields.

**`spec-hosts`** changed or removed each requirement of its list, and added the new
text that the model and the flow needed from the hosts (Decisions 26 to 31). It
left these as they are, because each names no goal and is still true:

- `goal-and-task-lifecycle`, between "Linked goal on creation" and "Existing
  mirrors": "Origin daemon holds dependencies", "Remote of the base fetch",
  "Pending host of a task", "OpenAPI description of the task host", "Start after a
  far dependency", "Write to a sent far task",
  "Host of a far write", "Switch of a far session", "Stable task ID of a draft",
  "Draft waits for authorization", "Revision of a draft", "Revision of an
  authorization", "Repeated creation of a draft", "Repeated authorization",
  "Authorization after a cancellation", "Retry of an authorized task", "Recovery
  of a fenced dependency", "Transaction of the recovery", "User transitions
  unchanged" and "Dependency failure on a worker". The task of the model changed
  "Base of the comparison of other tasks" and "Cancelled far task".
- `mcp-tool-surface`: the other requirements of the host tools, from "Models of a
  host" to "Ids in tool addresses". A host tool reads the daemon that its session
  runs on.
- `posts-to-a-session`: the other requirements of the `source_post` frame. Each
  is about a frame or a post of the source, which a subtask that the worker made
  does not use.
- `hosts`, "Named base capability" and the requirements that read it: a worker of
  this release still lists `named-base-v1`.

**History, which stays as written.** Each states what an earlier upgrade did:
`workflows` "No picks or goal branches", "Earlier upgrade of the operation gate",
"Completed snapshots at the gate upgrade"; `goal-and-task-lifecycle` "Upgrade
that accepts a null goal", "Repository of a goal at an upgrade", "Named base at
an upgrade", "Linked goals at an upgrade", "Existing tasks and linked goals".

## Texts that the build tasks change by hand

No requirement cites a title that this change removes. Each citation that the model,
the flow and the hosts left for a later task is in a delta of the surfaces.

### Comments in the code

Comments in `crates/ariadne-store/src/goals.rs`,
`crates/ariadne-store/src/base_branch.rs`,
`crates/ariadne-daemon/src/scheduler/goals.rs` and
`crates/ariadne-daemon/tests/it/task_branches.rs` name a removed title, and the
build task that changes each file changes its comment.
The same holds for the titles that the flow removed: comments in
`crates/ariadne-daemon/src/acp.rs`, `crates/ariadne-daemon/src/launcher.rs`,
`crates/ariadne-daemon/src/http/plan_documents.rs`,
`crates/ariadne-daemon/src/agents/prompts.rs`,
`crates/ariadne-cli/src/commands/mcp/tools.rs`,
`crates/ariadne-store/src/goals.rs`, and the tests `adapters.rs`,
`plan_mode.rs` and `prompts.rs` of the daemon and `store.rs` of the store.

### Purposes that the archive does not change

The archive does not change the `## Purpose` of a capability. The last task edits each
of these by hand:

| Capability | What its Purpose says today that is not true after the change |
| --- | --- |
| `workflows` | A goal and its snapshot, and the workflow as a linear kanban. It cites "Delete of a skill in use", which is "Delete of a skill that a task names" now. It gets the YAML form, the forms of a step and the approval in its scope |
| `goal-and-task-lifecycle` | A goal, its statuses, its named base and its deletion. It gets the task tree and the upgrade of a goal |
| `repositories-branches-and-worktrees` | Nothing. It gets the two options of a repository in its scope |
| `planning-a-goal` | The goal, the plan and its document. It states the flow of `specification` now |
| `plan-documents` | The whole capability goes, with `retire_capabilities: true` |
| `skills-and-staffed-agents` and `models-effort-and-pins` | The orchestrator of a goal, and the workflow of a goal |
| `needs-attention` and `scheduler-attention-and-watchdogs` | The columns of the workflow of a goal. They get the approval and the given-up orchestrator in their scope |
| `hosts` | It cites titles of `desktop-app` that name the goals board. It gets the task tree on another host, the branch of a parent and the two releases in its scope |
| `the-ai-permission-mode` | It cites `acp-runtime`, "Permission mode of a session", which is "Permission mode by repository" now |
| `posts-to-a-session` | It cites `hosts`, "Free legacy far task", which is gone |
| `desktop-app` | The goals board, the goal panel and the goal actions. It cites "Columns that hide on a narrow board", which is "Widths at which a board column hides" now |
| `http-api-event-stream-and-usage`, `issues-and-goals`, `reviewing-a-request` and `model-prices` | One line with the word goal each, or two |
