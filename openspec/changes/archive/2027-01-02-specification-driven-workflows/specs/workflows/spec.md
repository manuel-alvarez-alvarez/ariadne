# Spec Delta

## RENAMED Requirements

- FROM: `### Requirement: Staffing of a goal-less task`
- TO: `### Requirement: Staffing of a task`

- FROM: `### Requirement: Operation names for goal-less creation`
- TO: `### Requirement: Operation names in a create`

## ADDED Requirements

### Requirement: Form of a workflow document
A workflow document SHALL be one YAML document: a mapping with the keys `name`
and `steps`, the optional key `description`, and no other key. `steps` is a
list, and each entry of it is one step or one include (see "Include entry"). A
comment is part of the text and has no effect.

```yaml
name: develop-land
description: For a small change.
steps:
  - id: develop
    title: Develop
    skills: [coding]
    gate: committed
  - id: land
    session: develop
    gate: landed
```

#### Scenario: A shipped document
- **WHEN** the daemon reads each shipped document
- **THEN** it accepts each of them

#### Scenario: A text that is no YAML
- **WHEN** a document has a YAML syntax error on its fourth line
- **THEN** it is refused and the refusal names line 4

#### Scenario: No steps key
- **WHEN** a document has a `name` key and no `steps` key
- **THEN** it is refused and the refusal names a line

#### Scenario: No name key
- **WHEN** a document has a `steps` key and no `name` key
- **THEN** it is refused and the refusal names a line

#### Scenario: No description key
- **WHEN** a document has a `name` key and a `steps` key, and no top
  `description` key
- **THEN** it is accepted, and the workflow has no description

#### Scenario: Another top key
- **WHEN** a document has the top key `version`
- **THEN** it is refused and the refusal names the line of that key

#### Scenario: Two documents in one text
- **WHEN** a text holds two YAML documents
- **THEN** it is refused

#### Scenario: A comment
- **WHEN** a client saves a document with a `#` comment, and then reads the
  workflow
- **THEN** the save succeeds, and the read gives the text with the comment

### Requirement: Step entry
A step SHALL be a mapping with an `id` key. It takes no key other than `id`,
`title`, `description`, `skills`, `ranks`, `session`, `gate`, `subflow` and
`parallel`, and the form of the step says which of them it takes (see "Forms of
a step").

#### Scenario: A step
- **WHEN** a document has an entry with `id: develop` and `title: Develop`
- **THEN** the workflow has a step with the id `develop` and the title `Develop`

#### Scenario: No id
- **WHEN** an entry of `steps` has a `title` key, and no `id` key and no
  `include` key
- **THEN** the document is refused naming the line of that entry

#### Scenario: An unknown key
- **WHEN** a step has the key `on-fail: develop`
- **THEN** the document is refused naming the line of that key

#### Scenario: An entry that is no mapping
- **WHEN** an entry of `steps` is the scalar `develop`
- **THEN** the document is refused naming its line

### Requirement: Title of a step
The `title` of a step or of a member of a parallel step SHALL be optional. A
step or a member with none takes its id as its title.

#### Scenario: No title
- **WHEN** a step has `id: check` and no `title` key
- **THEN** its title is `check`

#### Scenario: A title
- **WHEN** a step has `id: review-spec` and `title: Review specification`
- **THEN** its title is `Review specification`

### Requirement: Values of a key
The value of `skills` and of `ranks` SHALL be a list of scalars, the value of
`steps`, `subflow` and `parallel` a list of mappings, the value of `gate` one
scalar or a list of scalars (see "Gate list"), and the value of each other key
one scalar. A scalar is read as its text, whatever type YAML gives it, with each
run of white space as one space and with none at its start or its end. A value
of another shape, a key with no value and an empty text are refused naming the
line of the key.

#### Scenario: A title that YAML reads as a number
- **WHEN** a step has `title: 2026`
- **THEN** its title is the text `2026`

#### Scenario: A title that YAML reads as a boolean
- **WHEN** a step has `title: no`
- **THEN** its title is the text `no`

#### Scenario: A scalar where a list belongs
- **WHEN** a step has `skills: coding, documentation`
- **THEN** the document is refused naming that line

#### Scenario: A list where a text belongs
- **WHEN** a step has `session: [develop]`
- **THEN** the document is refused naming that line

#### Scenario: A map where a text belongs
- **WHEN** a step has a `title` key whose value is a mapping
- **THEN** the document is refused naming the line of that key

#### Scenario: A key with no value
- **WHEN** a step has the line `description:` with no value
- **THEN** the document is refused naming that line

#### Scenario: An empty text
- **WHEN** a step has `title: ""`
- **THEN** the document is refused naming that line

#### Scenario: White space in a text
- **WHEN** a step has a `title` in quotes with two spaces between its two words
- **THEN** its title has one space between them

### Requirement: No anchor, alias or tag
A document with a YAML anchor, alias or tag SHALL be refused, and the refusal
names its line.

#### Scenario: An alias for a step
- **WHEN** a document has the anchor `&review` on one step and the alias
  `*review` as another entry of `steps`
- **THEN** it is refused naming the line of the anchor

#### Scenario: A tag
- **WHEN** a step has `title: !!str 2026`
- **THEN** the document is refused naming that line

### Requirement: Description key
The `description` key SHALL hold the description of its workflow, its step or
its member as one scalar. The description is one line, whatever form the scalar
has (see "Values of a key").

#### Scenario: A plain description
- **WHEN** a step has `description: Build the task on its branch and commit it.`
- **THEN** the description of the step is that sentence

#### Scenario: The description of a workflow
- **WHEN** a document has the top key `description: For a small change.`
- **THEN** the description of the workflow is that sentence

#### Scenario: A folded block
- **WHEN** a step has a `description: >` block with two lines of text
- **THEN** the description is the two lines joined with one space

#### Scenario: A literal block
- **WHEN** a step has a `description: |` block with two lines of text
- **THEN** the description is the two lines joined with one space

### Requirement: Forms of a step
A workflow SHALL be an ordered list of steps. A step with a `parallel` key is a
parallel step, and each other step is an agent step: the column of each other
requirement of this capability, which one agent works. An agent step with a
`subflow` key is a fan-out step. No key names the form of a step. An include is
no step: the steps of its workflow take its place (see "Include entry").

#### Scenario: The forms in one document
- **WHEN** the daemon parses a document with an agent step, a fan-out step and a
  parallel step with two members
- **THEN** it gets one step for each entry of `steps`, in the order of the
  document, each with its form

#### Scenario: A kind key
- **WHEN** a step has `kind: parallel`
- **THEN** the document is refused naming that line

### Requirement: First step of a list
The first entry of the `steps` of a document, and the first entry of a subflow,
SHALL be an agent step or an include.

#### Scenario: A parallel step first
- **WHEN** the first entry of the `steps` of a document has a `parallel` key
- **THEN** the document is refused naming that line

#### Scenario: A parallel step first in a subflow
- **WHEN** the first entry of the subflow of a fan-out step has a `parallel` key
- **THEN** the document is refused naming that line

#### Scenario: A fan-out step first
- **WHEN** the first entry of the `steps` of a document is a fan-out step
- **THEN** the document is accepted

#### Scenario: An include first
- **WHEN** the first entry of the `steps` of a document is an include
- **THEN** the document is accepted

### Requirement: Failure target of a step
The failure target of a step SHALL be the nearest agent step above it in its
list. An agent step with a `session` key counts, and a fan-out step counts. A
parallel step and a member of one are no target. A step with no agent step above
has no failure target, and its failure fails the task. No key of a document
names a failure target. A failed member of a parallel step sends the task to the
failure target of that parallel step.

#### Scenario: A converted document
- **GIVEN** the steps `develop`, `review` and `merge`, each an agent step
- **THEN** the failure target of `review` is `develop`, that of `merge` is
  `review`, and `develop` has none

#### Scenario: A step with a session key above
- **GIVEN** the steps `write`, `check` and `fix`, where `fix` has `session:
  write`, and then `verify`
- **THEN** the failure target of `verify` is `fix`, and that of `fix` is `check`

#### Scenario: A step below a fan-out step
- **GIVEN** the fan-out step `plan` and, below it, the step `validate`
- **THEN** the failure target of `validate` is `plan`, and no step of the
  subflow of `plan`

#### Scenario: A fan-out step
- **GIVEN** the step `review-spec` and, below it, the fan-out step `plan`
- **THEN** the failure target of `plan` is `review-spec`

#### Scenario: A parallel step and the step below it
- **GIVEN** the agent step `develop`, the parallel step `check` and the agent
  step `land`
- **THEN** the failure target of `check` is `develop`
- **AND** the failure target of `land` is `develop`, and not a member of `check`

#### Scenario: The steps of a subflow
- **GIVEN** a fan-out step whose subflow has the steps `develop` and `review`
- **THEN** the failure target of `review` is `develop`, and `develop` has none

#### Scenario: A failure with no target
- **WHEN** the agent of the first step of a task calls `fail_step`
- **THEN** the task is `failed`

### Requirement: No agent for a parallel step
A task SHALL take no agent for a parallel step: a create or an edit that staffs
one is refused and names the step. Its members take the agents (see "One agent
for each column"), and the step itself does not count as unstaffed.

#### Scenario: A staffing of a parallel step
- **WHEN** a create names an agent for a parallel step
- **THEN** it is refused and names the step

#### Scenario: A task with a parallel step
- **GIVEN** a workflow with the agent steps `develop` and `land`, and between
  them the parallel step `check` with two members
- **WHEN** a create staffs `develop`, `land` and the two members
- **THEN** the task is accepted

### Requirement: Gate list
The `gate` key SHALL take one gate, as one scalar or as a list of one, or two
gates as a list: `approved` and one of `committed` and `pushed`, in either
order. Each other list is refused, and the refusal names the line.

#### Scenario: Committed and approved
- **WHEN** a step has `gate: [committed, approved]`
- **THEN** the document is accepted, and the step has both gates

#### Scenario: Approved first
- **WHEN** a step has `gate: [approved, committed]`
- **THEN** the document is accepted, and the step has both gates

#### Scenario: A list of one gate
- **WHEN** a step has `gate: [approved]`
- **THEN** the document is accepted, and the step has the `approved` gate alone

#### Scenario: A landing gate with approved
- **WHEN** a step has `gate: [landed, approved]`, or `merged` or
  `request-merged` in the place of `landed`
- **THEN** the document is refused naming that line

#### Scenario: Two gates with no approval
- **WHEN** a step has `gate: [committed, pushed]`
- **THEN** the document is refused naming that line

#### Scenario: An empty list
- **WHEN** a step has `gate: []`
- **THEN** the document is refused naming that line

### Requirement: Wait for the approval
When the agent of a step with the `approved` gate completes that step, the task
SHALL stay `in_progress` on the step and wait for the approval of the user.
While it waits, no agent of the task gets work or a briefing, and each step call
is refused.

#### Scenario: A completed review
- **GIVEN** a task on the step `review-spec`, which has `gate: approved`
- **WHEN** the agent of `review-spec` calls `complete_step`
- **THEN** the task is `in_progress` on `review-spec`, and it waits for the
  approval
- **AND** no agent of the task runs a turn

#### Scenario: A step call during the wait
- **GIVEN** a task that waits for its approval
- **WHEN** the agent of its step calls `complete_step` or `fail_step`
- **THEN** the call is refused, and the task still waits

#### Scenario: A daemon restart
- **GIVEN** a task that waits for its approval
- **WHEN** the daemon restarts
- **THEN** the task still waits, and no agent starts

#### Scenario: A failure before the wait
- **GIVEN** a task on a step with the `approved` gate, whose agent has not
  completed it
- **WHEN** that agent calls `fail_step`
- **THEN** the task moves to the failure target of the step, and it waits for no
  approval

### Requirement: Second gate of a step with the approved gate
On a step with `approved` and a second gate, the second gate SHALL be checked
first and the approval is last, whatever the order of the list. The completion
of the agent checks the second gate, and the wait starts only where it holds.
The approval checks the second gate again, as the completion passed it, so with
`no_change` where the completion had it: where it no longer holds, the approval
is refused with the reason of that gate, and the task still waits.

#### Scenario: A gate that refuses the completion
- **GIVEN** a task on a step with `gate: [committed, approved]` and a dirty
  worktree
- **WHEN** the agent of the step calls `complete_step`
- **THEN** the `committed` gate refuses, and the task waits for no approval

#### Scenario: Approved first in the list
- **GIVEN** a task on a step with `gate: [approved, committed]` and a dirty
  worktree
- **WHEN** the agent of the step calls `complete_step`
- **THEN** the `committed` gate refuses, and the task waits for no approval

#### Scenario: A gate that holds
- **GIVEN** a step with `gate: [committed, approved]`, with a commit past the
  base and a clean worktree
- **WHEN** the agent of the step calls `complete_step`
- **THEN** the task waits for the approval

#### Scenario: A change during the wait
- **GIVEN** a task that waits on that step
- **WHEN** a file of its worktree changes, and then the user approves
- **THEN** the approval is refused with the reason of the `committed` gate
- **AND** the task still waits

#### Scenario: An approval after a completion with no change
- **GIVEN** a step with `gate: [committed, approved]`, whose agent completed it
  with `no_change`, on a branch with no commit past its base and a clean
  worktree
- **WHEN** the user approves
- **THEN** the approval succeeds, and the task moves

### Requirement: Approval of a step
The approval of the user SHALL move a task that waits for it to the next step,
or finish it from the last step. The approval MAY carry a note (for the reason
of the move, see "Record of an approval"). On a fan-out step, the approval
passes the step, and the task then waits for its subtasks (see "Pass of a
fan-out step").

#### Scenario: A step below
- **GIVEN** a task that waits on `review-spec`, above the step `plan`
- **WHEN** the user approves it
- **THEN** the task is on `plan`, and the agent of `plan` gets its briefing

#### Scenario: The last step
- **GIVEN** a task that waits on its last step
- **WHEN** the user approves it
- **THEN** the task is `finished`

#### Scenario: A task that does not wait
- **GIVEN** a task on a step with the `approved` gate, whose agent has not
  completed it
- **WHEN** an approval arrives
- **THEN** it is refused and the task does not move

#### Scenario: A step with no approved gate
- **GIVEN** a task on a step with the `committed` gate alone
- **WHEN** an approval arrives
- **THEN** it is refused and the task does not move

### Requirement: Send back of a step
A send back of the user, which MUST carry a nonempty note, SHALL move a task
that waits for its approval to the failure target of its step (see "Failure
target of a step"). The agent of the target gets a briefing with `back` and the
note (see "Briefing of a later entry"). Where the step has no failure target,
the step itself runs again, and its own agent gets that briefing.

#### Scenario: A send back
- **GIVEN** a task that waits on `review-spec`, whose failure target is
  `specify`
- **WHEN** the user sends it back with the note `Cover the offline case`
- **THEN** the task is on `specify`, and it no longer waits
- **AND** the agent of `specify` gets `back` and that note

#### Scenario: An empty note
- **WHEN** the user sends a task back with an empty note
- **THEN** it is refused and the task still waits

#### Scenario: A first step
- **GIVEN** a task that waits on its first step `work`
- **WHEN** the user sends it back with a note
- **THEN** the task is on `work`, and it no longer waits
- **AND** the agent of `work` gets `back` and the note

### Requirement: Caller of an approval
Only the user SHALL approve a step or send it back: an approval or a send back
of an agent session is refused.

#### Scenario: An agent that approves
- **GIVEN** a task that waits for its approval
- **WHEN** a session of an agent of that task, or of an agent of its parent,
  asks for the approval
- **THEN** it is refused and the task still waits

### Requirement: Record of an approval
The completion that starts a wait, an approval and a send back SHALL each write
one transition (see "Record of a step move"). The completion has the step as its
source and as its target, the report of the agent and the actor `agent`. An
approval has the step, the target step and the actor `user`. Its reason is that
report, and then a blank line and the note where the approval has one. A send
back has the step, the target step, the note and the actor `user`.

#### Scenario: A completion that starts the wait
- **WHEN** the agent of `review-spec` completes it with the report `The text
  holds`, and the task waits
- **THEN** one transition has `review-spec` as its source and as its target,
  that report and the actor `agent`

#### Scenario: An approval
- **GIVEN** that task
- **WHEN** the user approves `review-spec` with no note, and the task moves to
  `plan`
- **THEN** one transition has `review-spec`, `plan` and the actor `user`
- **AND** its reason is `The text holds`

#### Scenario: An approval with a note
- **GIVEN** that task
- **WHEN** the user approves `review-spec` with the note `Go`
- **THEN** the reason of the transition is the lines `The text holds`, a blank
  line and `Go`

#### Scenario: The briefing of the next step
- **WHEN** a task moves from `review-spec` to `plan` by an approval
- **THEN** the briefing of `plan` holds the report of the agent of `review-spec`

#### Scenario: A send back
- **GIVEN** that task
- **WHEN** the user sends `review-spec` back with the note `Cover the offline
  case`
- **THEN** one transition has `review-spec`, `specify`, that note and the actor
  `user`

### Requirement: Subflow of a fan-out step
The `subflow` key of an agent step SHALL hold the subflow of that step, which is
the steps of each of its subtasks (`goal-and-task-lifecycle`, "Steps of a
subtask"): a list of one step or more, each as a step of the document is. A
fan-out step takes each key of an agent step, but no `merged`, `request-merged`
or `landed` gate.

```yaml
  - id: plan
    subflow:
      - id: develop
        gate: committed
      - id: land
        session: develop
        gate: landed
```

#### Scenario: Two steps in a subflow
- **WHEN** the step `plan` has a `subflow` list with the entries `develop` and
  `land`
- **THEN** the document is accepted, and `plan` is a fan-out step whose subflow
  has those two steps in that order

#### Scenario: An empty list
- **WHEN** a step has `subflow: []`
- **THEN** the document is refused naming that line

#### Scenario: A landing gate on a fan-out step
- **WHEN** a step with a `subflow` key has `gate: landed`
- **THEN** the document is refused naming the line of the `gate` key

#### Scenario: A subflow in a subflow
- **WHEN** a step of a subflow is an agent step with a `subflow` key of its own
- **THEN** the document is accepted

#### Scenario: An include in a subflow
- **WHEN** an entry of a subflow is `include: develop-review-land`
- **THEN** the entry is an include (see "Include entry")

### Requirement: Scope of a step id
A `session` key SHALL name a step of the list that holds its own step: the
`steps` of the document, or one subflow. A key that names a step of another list
is refused as a key that names no step.

#### Scenario: A session key in a subflow
- **GIVEN** a document with the step `develop`, and a fan-out step whose subflow
  has the steps `develop` and `land`
- **WHEN** that `land` has `session: develop`
- **THEN** its session is the `develop` of the subflow

#### Scenario: A step of the outer list
- **GIVEN** a document with the agent step `specify`, and a fan-out step whose
  subflow has the step `review`
- **WHEN** `review` has `session: specify`
- **THEN** the document is refused naming that line

### Requirement: Pass of a fan-out step
When the agent of a fan-out step completes it and its gates hold, the step is
passed: the task SHALL stay `in_progress` on the step and wait for its subtasks,
which then start (`goal-and-task-lifecycle`, "Start of a subtask"). On a step
with the `approved` gate, the step is passed at the approval of the user, and
not before.

#### Scenario: A passed plan
- **GIVEN** a task on the fan-out step `plan`, which has no gate, with two
  `pending` subtasks
- **WHEN** the agent of `plan` calls `complete_step`
- **THEN** the task is `in_progress` on `plan`, and it waits for its subtasks
- **AND** the two subtasks start

#### Scenario: A gate that refuses
- **GIVEN** a task on a fan-out step with `gate: committed`, with a dirty
  worktree and one `pending` subtask
- **WHEN** the agent of the step calls `complete_step`
- **THEN** the `committed` gate refuses, and the subtask does not start

#### Scenario: An approval before the subtasks
- **GIVEN** a task on a fan-out step with `gate: approved`, with one `pending`
  subtask
- **WHEN** the agent of the step calls `complete_step`
- **THEN** the task waits for the approval, and the subtask does not start
- **AND** the subtask starts after the user approves

### Requirement: Record of the pass of a fan-out step
The pass of a fan-out step SHALL write one transition with the step as its
source and as its target (see "Record of a step move"): the completion of the
agent, with its report and the actor `agent`, or the approval, with the actor
`user` and the reason of an approval (see "Record of an approval"). A pass is no
entry into the step: the agent of the step gets no briefing from it.

#### Scenario: A pass by the agent
- **GIVEN** a task on the fan-out step `plan`, which has no gate
- **WHEN** the agent of `plan` calls `complete_step` with the report `Two
  subtasks`
- **THEN** one transition has `plan` as its source and as its target, that
  report and the actor `agent`
- **AND** the agent of `plan` gets no briefing

#### Scenario: A pass by an approval
- **GIVEN** a task that waits for its approval on a fan-out step with `gate:
  approved`, whose agent completed it with the report `Two subtasks`
- **WHEN** the user approves it with the note `Go`
- **THEN** the newest transition has that step as its source and as its target,
  and the actor `user`
- **AND** its reason is the lines `Two subtasks`, a blank line and `Go`
- **AND** the transition before it has the report `Two subtasks` and the actor
  `agent`

### Requirement: End of a fan-out step
The daemon SHALL move a task that waits for its subtasks to the next step, or
finish it from the last step, when each subtask of that step is `finished` or
`cancelled`. A fan-out step with no subtask ends when it is passed.

#### Scenario: The last subtask finishes
- **GIVEN** a task that waits for the two subtasks of its fan-out step, one
  `finished` and one `in_progress`
- **WHEN** the second subtask finishes
- **THEN** the task is on the next step

#### Scenario: A cancelled subtask
- **GIVEN** a task that waits for its subtasks, one `finished` and one `failed`
- **WHEN** the failed subtask is cancelled
- **THEN** the task is on the next step

#### Scenario: No subtask
- **WHEN** the agent of a fan-out step passes it, and the step has no subtask
- **THEN** the task is on the next step

#### Scenario: A step that is not passed
- **GIVEN** a task on a fan-out step whose agent has not completed it, with one
  `finished` subtask
- **WHEN** the daemon reconciles the task
- **THEN** the task stays on the step

### Requirement: Record of the end of a fan-out step
The end of a fan-out step SHALL write one transition from the step to the next
step, or to `finished` from the last step, with the actor `daemon` (see "Record
of a step move"). Its reason has the report of the last completion of the step
by its agent, where there is one, and then one line for each subtask of the step
in the order of their creation: its title, `: ` and its status. A blank line
separates the report from those lines where the reason has both.

#### Scenario: The last subtask finishes
- **GIVEN** a task whose agent passed `plan` with the report `Two subtasks`,
  with the subtasks `Add the index`, which is `finished`, and `Add the route`,
  which is `in_progress`, created in that order
- **WHEN** `Add the route` finishes
- **THEN** one transition has `plan`, the next step and the actor `daemon`
- **AND** its reason is the lines `Two subtasks`, a blank line, `Add the index:
  finished` and `Add the route: finished`, in that order

#### Scenario: A cancelled subtask
- **GIVEN** that task, where `Add the route` is `failed`
- **WHEN** `Add the route` is cancelled
- **THEN** the last line of the reason is `Add the route: cancelled`

#### Scenario: No subtask
- **WHEN** the agent of a fan-out step with no subtask passes it with the report
  `Nothing to build`
- **THEN** the task has two new transitions: the pass, and then the end, with
  the actor `daemon` and the reason `Nothing to build`

#### Scenario: A task from a goal
- **GIVEN** a task that the upgrade made from an `active` goal, which waits for
  its one subtask `Add the index`
- **WHEN** that subtask finishes
- **THEN** the transition to `finished` has the actor `daemon` and the reason
  `Add the index: finished`

#### Scenario: The briefing of the next step
- **WHEN** a task moves from `plan` to the agent step `validate` at the end of
  `plan`
- **THEN** the briefing of `validate` holds that reason

### Requirement: End of a fan-out step in one transaction
The check of the subtasks and the move out of a fan-out step SHALL be one write
transaction. A subtask that is created at the same time either comes first and
keeps the task on the step, or comes after and is judged against the new step.

#### Scenario: A create during the last finish
- **GIVEN** a task that waits for its subtasks, whose last subtask finishes
- **WHEN** the create of a new subtask is committed before the check
- **THEN** the task stays on the fan-out step

### Requirement: Failed subtask of a fan-out step
A fan-out step SHALL NOT end while a subtask of it is `failed`. When a subtask
fails while the task waits for its subtasks, the daemon SHALL tell the agent of
the step once, with the title of the subtask and the reason of the failure. A
subtask that is `failed` at a pass of the step is told in the same way at that
pass, and at no other time.

#### Scenario: A failed subtask
- **GIVEN** a task that waits for the subtasks of its fan-out step `plan`, one
  of them `finished`
- **WHEN** its other subtask fails with the reason `The suite does not compile`
- **THEN** the task stays on `plan`
- **AND** the agent of `plan` gets one message with the title of the subtask and
  that reason

#### Scenario: A retry by the agent
- **GIVEN** a failed subtask of a fan-out step
- **WHEN** the agent of the step retries it and it finishes
- **THEN** the fan-out step ends

#### Scenario: A failure while the task is on another step
- **GIVEN** a task that its agent moved from the fan-out step `plan` to
  `review-spec` with `fail_step`, with a subtask `in_progress`
- **WHEN** that subtask fails
- **THEN** no agent of the task gets a message about it

#### Scenario: A failed subtask at the next pass
- **GIVEN** that task, with that `failed` subtask, on `plan` again
- **WHEN** the agent of `plan` passes the step
- **THEN** that agent gets one message with the title of the subtask and the
  reason of its failure
- **AND** the task waits on `plan`

### Requirement: Step calls during the wait for subtasks
While a task waits for its subtasks, `complete_step` SHALL be refused: the
daemon ends the step. `fail_step` of the agent of the step SHALL move the task
to the failure target of the step (see "Failure target of a step"), and leave
each subtask as it is: one that runs goes on, and one that did not start does
not start. The agent can cancel a subtask before it fails the step
(`goal-and-task-lifecycle`, "Orchestrator of a subtask").

#### Scenario: A complete call
- **WHEN** the agent of a fan-out step calls `complete_step` while the task
  waits for its subtasks
- **THEN** it is refused and the task still waits

#### Scenario: A fail call
- **GIVEN** a task that waits for the subtasks of its fan-out step `plan`, which
  stands below the agent step `review-spec`, with a subtask `in_progress`
- **WHEN** the agent of `plan` calls `fail_step`
- **THEN** the task is on `review-spec`
- **AND** the subtask is still `in_progress`

#### Scenario: A subtask that ends after the fail call
- **GIVEN** that task on `review-spec`, with that subtask on its last step
- **WHEN** the agent of the subtask lands it
- **THEN** the subtask is `finished`, and the branch of the task has its squash
- **AND** the task is still on `review-spec`

#### Scenario: A cancel before the fail call
- **GIVEN** a task that waits for the subtasks of its fan-out step, with one
  subtask `in_progress`
- **WHEN** the agent of the step cancels that subtask, and then calls
  `fail_step`
- **THEN** the subtask is `cancelled`, and the task is on the failure target of
  the step

### Requirement: Later entry into a fan-out step
Each later entry into a fan-out step SHALL brief its agent as each other later
entry does (see "Briefing of a later entry"), and the step is not passed until
that agent completes it again. The agent can add subtasks before it does. Each
subtask of an earlier round stays as it is, and counts for the end of the step
as a new one does (see "End of a fan-out step").

#### Scenario: A failed validation
- **GIVEN** a task that went from `validate` back to the fan-out step `plan`,
  with two `finished` subtasks
- **WHEN** the agent of `plan` creates one new subtask and completes the step
- **THEN** the new subtask starts, and the step ends when that subtask finishes
- **AND** the two other subtasks are still `finished`

#### Scenario: A subtask that waits during the new round
- **GIVEN** that task on `plan`, whose agent created a new subtask and has not
  completed the step
- **WHEN** the daemon reconciles the new subtask
- **THEN** the subtask stays `pending`

#### Scenario: A subtask of an earlier round that still runs
- **GIVEN** a task that came back to the fan-out step `plan`, with a subtask of
  the earlier round `in_progress`
- **WHEN** the agent of `plan` completes the step
- **THEN** the task waits for that subtask, and the step ends when it finishes

#### Scenario: No subtask under way at the new pass
- **GIVEN** a task that came back to `plan`, whose subtasks all became
  `finished` or `cancelled` while it was on another step
- **WHEN** the agent of `plan` creates no subtask and completes the step
- **THEN** the task is on the next step

### Requirement: Keys of a parallel step
A parallel step SHALL take the keys `id`, `title`, `description` and `parallel`,
and no other key.

#### Scenario: A gate on a parallel step
- **WHEN** a step with a `parallel` key has a `gate` key
- **THEN** the document is refused naming the line of the `gate` key

#### Scenario: A subflow on a parallel step
- **WHEN** a step with a `parallel` key has a `subflow` key
- **THEN** the document is refused naming the line of the `subflow` key

### Requirement: Members of a parallel step
The `parallel` key of a step SHALL hold the members of that parallel step: a
list in which each entry is a mapping that is one member. Each member is the
work of one agent.

```yaml
  - id: check
    title: Check
    parallel:
      - id: review-code
        skills: [code-review]
      - id: review-security
        skills: [security-review]
```

#### Scenario: Two members
- **WHEN** the step `check` has a `parallel` list with the entries `review-code`
  and `review-security`
- **THEN** `check` is a parallel step, and both are its members, in that order

#### Scenario: A member that is no mapping
- **WHEN** an entry of a `parallel` list is the scalar `review-code`
- **THEN** the document is refused naming its line

### Requirement: Keys of a member
A member of a parallel step SHALL take the keys `id`, `title`, `description`,
`skills` and `ranks`, and no other key. A member is no step of the list: no
`session` key names one. For its agent, see "One agent for each column".

#### Scenario: A gate on a member
- **WHEN** a member has a `gate` key
- **THEN** the document is refused naming the line of that key

#### Scenario: A session key that names a member
- **WHEN** a step below a parallel step has a `session` key that names one of
  its members
- **THEN** the document is refused naming the line

### Requirement: Number of members
A parallel step SHALL have two members or more.

#### Scenario: One member
- **WHEN** the `parallel` list of a step has one entry
- **THEN** the document is refused naming the line of the parallel step

### Requirement: Entry into a parallel step
When a task enters a parallel step, the daemon SHALL brief the agent of each
member, and each of them works at the same time. The `step` of the task is the
parallel step, and a read of the task says, for each member, whether it runs,
completed or failed. Each member owns the delivery mark of its briefing for that
entry (see "Delivery mark of an entry").

#### Scenario: Two members
- **WHEN** a task enters the parallel step `check` with the members
  `review-code` and `review-security`
- **THEN** the agent of each member gets its briefing, and both run
- **AND** the `step` of the task is `check`

#### Scenario: Repeated passes
- **GIVEN** a task that entered `check`, where the briefing of `review-code` is
  written and that of `review-security` is queued
- **WHEN** the scheduler passes again
- **THEN** each of the two agents gets its briefing one time

### Requirement: Step calls of a member
While a task is on a parallel step, `complete_step` of the agent of a member
SHALL complete that member, and `fail_step` SHALL fail it. Neither moves the
task while another member runs, and a second call for a member that is completed
or failed is refused.

#### Scenario: The first member completes
- **GIVEN** a task on a parallel step with two running members
- **WHEN** the agent of one member calls `complete_step`
- **THEN** that member is completed, and the task stays on the parallel step

#### Scenario: A second call
- **GIVEN** a member that its agent completed
- **WHEN** that agent calls `fail_step`
- **THEN** it is refused and the member stays completed

### Requirement: End of a parallel step
A parallel step SHALL end when each of its members is completed or failed. Where
each member completed, the task moves to the next step, or finishes from the
last step. The step call that ends the last member, the check of the members and
the move are one write transaction, so two calls at the same time make one move.

#### Scenario: Each member completes
- **GIVEN** a task on a parallel step with two members, one completed
- **WHEN** the agent of the other member calls `complete_step`
- **THEN** the task is on the next step

#### Scenario: Two calls at the same time
- **GIVEN** a task on a parallel step with two running members
- **WHEN** both agents call `complete_step` at the same time
- **THEN** both members are completed, and the task has one new transition, to
  the next step

### Requirement: Record of a parallel step
A step call of a member SHALL write no transition while another member runs: the
state of the member keeps its report. The call that ends the step writes one
transition from the parallel step, with the actor `agent` (see "Record of a step
move"). Its reason has, in the order of the `parallel` list, the line `<id>:`
and then the report of each member where all completed, or of each failed member
where one failed. A blank line separates two members.

#### Scenario: The first member completes
- **GIVEN** a task on the parallel step `check` with the running members
  `review-code` and `review-security`, in that order of the list
- **WHEN** the agent of `review-security` calls `complete_step` with the report
  `No finding`
- **THEN** the task has no new transition

#### Scenario: Each member completed
- **GIVEN** that task
- **WHEN** the agent of `review-code` then calls `complete_step` with the report
  `Two nits`
- **THEN** one transition has `check`, the next step and the actor `agent`
- **AND** its reason is the lines `review-code:`, `Two nits`, a blank line,
  `review-security:` and `No finding`, in that order

#### Scenario: One member failed
- **GIVEN** a task on `check`, below the agent step `develop`, where
  `review-code` failed with the report `The test is missing`
- **WHEN** the agent of `review-security` calls `complete_step` with the report
  `No finding`
- **THEN** one transition has `check`, `develop` and the actor `agent`
- **AND** its reason is the lines `review-code:` and `The test is missing`, with
  no report of `review-security`

#### Scenario: The briefing of the next step
- **WHEN** a task moves from `check` to the agent step `land` after each member
  completed
- **THEN** the briefing of `land` holds the report of each member under its id

### Requirement: Failed member of a parallel step
Where one member or more failed, a parallel step SHALL still wait for each other
member. The task then moves to the failure target of the parallel step (see
"Failure target of a step"), with the return report of each failed member (see
"Record of a parallel step").

#### Scenario: One member fails first
- **GIVEN** a task on the parallel step `check`, which stands below the agent
  step `develop`
- **WHEN** the agent of `review-code` calls `fail_step`, and then the agent of
  `review-security` calls `complete_step`
- **THEN** the task stays on `check` after the first call
- **AND** it is on `develop` after the second call, with the report of
  `review-code` in the briefing

#### Scenario: Two members fail
- **WHEN** both members of a parallel step fail
- **THEN** the briefing of the failure target holds both return reports

### Requirement: Later entry into a parallel step
Each later entry into a parallel step SHALL run each member again, also a member
that completed before. Each member gets the briefing of a later entry, with the
reason of the move (see "Briefing of a later entry").

#### Scenario: A second round
- **GIVEN** a task that left the parallel step `check` because `review-code`
  failed
- **WHEN** it enters `check` again
- **THEN** the agents of `review-code` and of `review-security` both get a
  briefing with the reason of that entry

### Requirement: Include entry
An entry with the key `include` SHALL be an include of the workflow of that
name: the steps of that workflow take its place (see "Expansion of an include").
An include takes no other key. It is no step: it has no id, no agent and no
gate.

```yaml
  - include: develop-review-land
```

#### Scenario: An include
- **WHEN** a list of steps has the entry `include: develop-review-land`
- **THEN** that entry is an include of `develop-review-land`

#### Scenario: Another key on an include
- **WHEN** an entry has an `include` key and an `id` key
- **THEN** the document is refused naming the line of the second of the two

#### Scenario: An include in a parallel step
- **WHEN** an entry of a `parallel` list has an `include` key
- **THEN** the document is refused naming that line

### Requirement: Expansion of an include
The creation of a task SHALL put the steps of the named workflow in place of
each include of its workflow, in their order and with their own ids, also for an
include in a subflow and for an include that the named workflow has. So the
steps of a task hold no include.

#### Scenario: An include between two steps
- **GIVEN** a workflow with the step `specify`, an include of
  `develop-review-land`, and the step `close`
- **WHEN** a task is created on it
- **THEN** its steps are `specify`, `develop`, `review`, `land` and `close`
- **AND** the session of `land` is `develop`

#### Scenario: An include in an included workflow
- **GIVEN** a workflow `outer` with an include of `middle`, which has the step
  `prepare` and an include of `develop-review-land`
- **WHEN** a task is created on `outer`
- **THEN** its steps are `prepare`, `develop`, `review` and `land`

#### Scenario: The failure target of the first step
- **GIVEN** an include of `develop-review-land` below the agent step `specify`
- **WHEN** a task is created
- **THEN** the failure target of `develop` is `specify`

#### Scenario: A parallel step in the named workflow
- **GIVEN** an include of a workflow with the parallel step `check` and its
  member `review-code`
- **WHEN** a task is created
- **THEN** its steps have the parallel step `check` with the member
  `review-code`

#### Scenario: An include in a subflow
- **GIVEN** a workflow in which the subflow of the fan-out step `plan` has one
  entry, an include of `develop-review-land`
- **WHEN** a task is created on it, and then a subtask for `plan`
- **THEN** the steps of the subtask are `develop`, `review` and `land`

### Requirement: Document with an include at a save
A save SHALL check a document as its lists are after each include is expanded:
each rule of a list of steps applies to the result (see "Unique column id",
"Scope of a step id", "Column that a session line can name"). A refusal names a
line of the saved document: that of the include, or that of the key.

#### Scenario: An id of the document and of the included workflow
- **WHEN** a save has the step `develop` and, below it in the same list, an
  include of `develop-review-land`
- **THEN** it is refused and names the line of the include

#### Scenario: Two includes of one workflow in one list
- **WHEN** a save has two includes of `develop-review-land` in one list
- **THEN** it is refused and names the line of the second include

#### Scenario: One workflow in two lists
- **WHEN** a save has an include of `develop-review-land` in its `steps`, and
  one in the subflow of a fan-out step
- **THEN** it is accepted

#### Scenario: A session key that names an included step
- **GIVEN** a list with an include of `develop-review-land` and, below it, the
  step `deploy`
- **WHEN** `deploy` has `session: develop`
- **THEN** the document is accepted, and the session of `deploy` is the included
  `develop`

### Requirement: Save of an included workflow
A save of a workflow that another workflow includes, directly or through a third
one, SHALL be refused where that other workflow would then break a rule (see
"Document with an include at a save"). The refusal names that other workflow,
and the document stays as it was.

#### Scenario: A new id that another workflow has
- **GIVEN** a workflow `ship` with the step `prepare` and an include of
  `develop-review-land`
- **WHEN** a save of `develop-review-land` adds a step `prepare`
- **THEN** it is refused and names `ship`
- **AND** a read of `develop-review-land` gives the text from before

#### Scenario: A change that breaks no workflow
- **GIVEN** that workflow `ship`
- **WHEN** a save of `develop-review-land` changes the description of `develop`
- **THEN** it succeeds

### Requirement: Include checks of a reset
A reset of a built-in to its shipped document (see "Reset route") SHALL pass
each include check that a save of that document over the built-in passes: the
checks of the document itself (see "Unknown workflow of an include", "Include
cycle", "Document with an include at a save"), and the check of each workflow
that includes the built-in (see "Save of an included workflow"). A refused reset
names what the save would name, and the document of the user stays.

#### Scenario: A reset that breaks another workflow
- **GIVEN** a document of the user over `develop-review-land` that has no step
  `develop`, and a workflow `ship` with the step `develop` and, below it, an
  include of `develop-review-land`
- **WHEN** a client resets `develop-review-land`
- **THEN** the reset is refused and names `ship`
- **AND** a read of `develop-review-land` gives the document of the user

#### Scenario: A reset that breaks no workflow
- **GIVEN** a document of the user over `develop-review-land`, and a workflow
  `ship` that includes it and has no step `develop`, `review` or `land` of its
  own
- **WHEN** a client resets `develop-review-land`
- **THEN** the reset succeeds
- **AND** a new task on `ship` has the shipped steps of `develop-review-land`

#### Scenario: A built-in that no workflow includes
- **GIVEN** a document of the user over `develop-review-land`, which no workflow
  includes
- **WHEN** a client resets it
- **THEN** the reset succeeds

### Requirement: Unknown workflow of an include
A save SHALL refuse a document with an include of a name that no workflow of the
catalog has.

#### Scenario: An unknown name
- **WHEN** a save has an include of `no-such-flow`
- **THEN** it is refused and names the line

### Requirement: Include cycle
A save SHALL refuse a document whose includes lead back to itself, through one
workflow or through more. An include in a subflow counts as each other include.

#### Scenario: A workflow that includes itself
- **WHEN** a save of the workflow `loop` has an include of `loop`
- **THEN** it is refused and names the line

#### Scenario: A cycle through two workflows
- **GIVEN** a workflow `first` with an include of `second`
- **WHEN** a save of `second` has an include of `first`
- **THEN** it is refused and names the line

#### Scenario: An include in a subflow
- **WHEN** a save of the workflow `loop` has a fan-out step whose subflow has an
  include of `loop`
- **THEN** it is refused and names the line

### Requirement: Task on a workflow whose expansion breaks a rule
A create of a task SHALL be refused where the expansion of its workflow breaks a
rule of a list of steps (see "Document with an include at a save"), or has an
include of a name that no workflow of the catalog has. The refusal names the
workflow and that include, and no task is made. No save, reset or delete leaves
such a workflow (see "Save of an included workflow", "Include checks of a
reset"). A release that changes a shipped document can.

#### Scenario: A shipped document that gained an id
- **GIVEN** a database in which the stored document of the workflow `ship` has
  the step `prepare` and an include of `develop-review-land`, and the document
  of `develop-review-land` has a step `prepare` too, as a release with a changed
  shipped document leaves it
- **WHEN** a client creates a task on `ship`
- **THEN** it is refused, and the refusal names `ship` and its include of
  `develop-review-land`
- **AND** a create of a task on `develop-review-land` succeeds

#### Scenario: A save that repairs the workflow
- **GIVEN** that workflow `ship`
- **WHEN** a client saves `ship` with the id `prepare-ship` in the place of
  `prepare`, and then creates a task on it
- **THEN** both succeed

### Requirement: Includes in the parse of a draft
The parse of a draft (see "Parse route") SHALL read the catalog for the includes
of the draft, and make the checks of a save that need them (see "Unknown
workflow of an include", "Include cycle", "Document with an include at a save").
It makes no check of a workflow that includes the name of the draft.

#### Scenario: A session key that names an included step
- **WHEN** a client sends to the parse a draft with an include of
  `develop-review-land` and, below it, the step `deploy` with `session: develop`
- **THEN** the daemon answers 200

#### Scenario: An unknown name
- **WHEN** a client sends to the parse a draft with an include of `no-such-flow`
- **THEN** the daemon answers 400 `workflow_invalid` with the line of the
  include

#### Scenario: An id two times after the expansion
- **WHEN** a client sends to the parse a draft with the step `develop` and,
  below it, an include of `develop-review-land`
- **THEN** the daemon answers 400 `workflow_invalid` with the line of the
  include

### Requirement: The landed gate
The `landed` gate SHALL pass only where the task is on its base in effect in the
way of its landing (`goal-and-task-lifecycle`, "Landing of a task"). For a
squash merge, it passes as the `merged` gate does (see "The merged gate", "Local
branch of the parent at a landing gate"). For a request, it passes as the
`request_merged` gate does (see "The request_merged gate").

#### Scenario: A subtask
- **GIVEN** a subtask whose parent is on the branch `add-search-x1`
- **WHEN** its agent completes a `landed` step with a merge commit that is on
  `add-search-x1`
- **THEN** the gate passes, and `main` is as before

#### Scenario: A task whose landing is a squash merge
- **GIVEN** a task with no parent, whose landing is a squash merge, in a
  repository on `main`
- **WHEN** its agent completes a `landed` step with a merge commit that `main`
  lacks
- **THEN** the gate refuses

#### Scenario: A task whose landing is a request
- **GIVEN** a task with no parent, whose landing is a request
- **WHEN** its agent completes a `landed` step while the request is open
- **THEN** the gate refuses
- **AND** it passes after a fresh forge read says that the request merged

### Requirement: Rules of a landing step
A step with the `landed` gate SHALL follow each rule of this capability for a
column with the `merged` gate where the landing of the task is a squash merge,
and each rule for a column with the `request-merged` gate where it is a request.

#### Scenario: Nothing to land
- **GIVEN** a task with no commit past its base and a clean worktree
- **WHEN** its agent completes a `landed` step with `no_change`
- **THEN** the gate passes

#### Scenario: News of a request
- **GIVEN** a task whose landing is a request, on its `landed` step
- **WHEN** the request gets a comment
- **THEN** the agent of that step gets it once

#### Scenario: A quiet agent after a merge
- **GIVEN** a task whose landing is a request, on a `landed` step that is last
- **WHEN** the request merged and the agent is quiet past the nudge
- **THEN** the daemon finishes the task

### Requirement: Skill of a landing step
The agent of a step with the `landed` gate SHALL hold the skill of the landing
of its task, after the skills of the step: `merge` for a squash merge, and
`pr-babysit` for a request.

#### Scenario: A squash merge
- **GIVEN** the steps `develop`, with `skills: [coding]`, and `land`, with
  `session: develop` and `gate: landed`
- **WHEN** a subtask is staffed with no skills named
- **THEN** the agent holds `coding` then `merge`

#### Scenario: A request
- **GIVEN** the same steps, and a task with no parent whose landing is a request
- **WHEN** the task is staffed with no skills named
- **THEN** the agent holds `coding` then `pr-babysit`

### Requirement: Landing of a subtask in the worktree of its parent
The landing of a subtask on the host of its parent SHALL fast-forward the branch
of the parent in the worktree of that parent, and not in the primary checkout
(see "Fast-forward of the primary checkout"). After it, each file that the
squash changed is there as the branch has it. An uncommitted change of the
parent to another file stays, staged or not, and so does an untracked file at a
path that the squash does not add. A subtask of a parent with no branch lands as
a task with no parent does.

#### Scenario: A landed subtask
- **GIVEN** a parent on the branch `add-search-x1`, with a clean worktree
- **WHEN** a subtask of it lands
- **THEN** `add-search-x1` has the squash
- **AND** the worktree of the parent has the files of the squash, and `git
  status` reports no change there

#### Scenario: An uncommitted change to another file
- **GIVEN** a parent whose worktree has an unstaged change to `notes.md` and the
  untracked file `todo.md`
- **WHEN** a subtask whose squash changes `search.rs` alone lands
- **THEN** `search.rs` is there as the branch of the parent has it
- **AND** `notes.md` has that change, still unstaged, and `todo.md` is still
  untracked

#### Scenario: The primary checkout
- **GIVEN** a parent on `add-search-x1`, in a repository whose primary checkout
  is on `main`
- **WHEN** a subtask of it lands
- **THEN** the primary checkout and `main` are as before

#### Scenario: A parent with no branch
- **GIVEN** a task that the upgrade made from a goal, which has no branch and no
  worktree, in a repository on `main`
- **WHEN** a subtask of it lands
- **THEN** the primary checkout has the squash on `main`, as for a task with no
  parent

### Requirement: Uncommitted change that blocks the landing of a subtask
Where the squash of a subtask changes a file that has an uncommitted change in
the worktree of its parent, or adds a file at a path that is untracked there,
the fast-forward SHALL change nothing: the local branch of the parent and each
file of that worktree stay as they were. The gate of the landing step then
refuses (see "Local branch of the parent at a landing gate"), and the subtask
stays on its landing step.

#### Scenario: A changed file that the squash changes
- **GIVEN** a parent on `add-search-x1` whose worktree has an uncommitted change
  to `search.rs`, and a subtask whose squash changes `search.rs`
- **WHEN** the agent of the subtask lands it and calls `complete_step`
- **THEN** the local `add-search-x1` lacks the squash, and `search.rs` has the
  change of the parent
- **AND** the completion is refused, and the subtask is on its landing step

#### Scenario: An untracked file at a path that the squash adds
- **GIVEN** a parent whose worktree has the untracked file `plan.md`, and a
  subtask whose squash adds `plan.md`
- **WHEN** the agent of the subtask lands it and calls `complete_step`
- **THEN** the local branch of the parent lacks the squash, and `plan.md` is as
  the parent left it
- **AND** the completion is refused, and the subtask is on its landing step

#### Scenario: A second fast-forward
- **GIVEN** that first subtask, after the change to `search.rs` is gone from the
  worktree of the parent
- **WHEN** the agent of the subtask fast-forwards the branch of the parent again
  and calls `complete_step`
- **THEN** `search.rs` is there as the squash has it, and the gate passes

### Requirement: Local branch of the parent at a landing gate
A `landed` or `merged` gate of a subtask on the host of its parent SHALL pass
only where the branch of the subtask, and the merge commit where the completion
has one, are ancestors of the local branch of that parent. This holds also with
`no_change`, and where a fetched remote branch holds them (see "The merged
gate", "Gates of a completion with no change"). The refusal tells the agent to
fast-forward the base in the worktree of the parent. A parent with no branch
gives no such condition.

#### Scenario: A squash that the remote alone has
- **GIVEN** a configured remote, and a subtask whose squash is on the fetched
  branch of its parent and not on the local one
- **WHEN** its agent completes the `landed` step
- **THEN** the gate refuses
- **AND** the refusal tells the agent to fast-forward the base in the worktree
  of the parent

#### Scenario: The sha of the local branch from before the landing
- **GIVEN** that subtask
- **WHEN** its agent completes the `landed` step with the sha of the local
  branch of the parent as the merge commit
- **THEN** the gate refuses, because that branch lacks the branch of the subtask

#### Scenario: A no-change completion after the push
- **GIVEN** that subtask
- **WHEN** its agent completes the `landed` step with `no_change`
- **THEN** the gate refuses, because the local branch of the parent lacks the
  branch of the subtask

#### Scenario: Both branches have the squash
- **GIVEN** a configured remote, and a subtask whose squash is on the fetched
  branch of its parent and on the local one
- **WHEN** its agent completes the `landed` step
- **THEN** the gate passes

#### Scenario: A task with no parent
- **GIVEN** a configured remote, and a task with no parent whose squash is on
  the fetched base and not on the local one
- **WHEN** its agent completes the `landed` step
- **THEN** the gate passes, as the `merged` gate does

#### Scenario: A subtask of a parent with no branch
- **GIVEN** a configured remote, and a subtask of a task that the upgrade made
  from a goal, whose squash is on the fetched base and not on the local one
- **WHEN** its agent completes its `merged` step
- **THEN** the gate passes

### Requirement: Conversion of a stored document
The upgrade SHALL convert each stored workflow document in the old format to a
YAML document, at the first open of the database. The old format is the text
form of the release before: a first non-blank line `workflow <name>`, one line
`<id>[<Title>]` for each column, and the body lines of each column. A second
open converts nothing.

#### Scenario: A workflow of the user
- **GIVEN** a database with a workflow of the user's own in the old format
- **WHEN** the daemon upgrades it
- **THEN** the document of that workflow is a YAML document that a save accepts

#### Scenario: A document over a built-in
- **GIVEN** a database where the user wrote a document in the old format over a
  built-in
- **WHEN** the daemon upgrades it
- **THEN** that document is a YAML document, and it is still the document of
  that workflow

#### Scenario: A second open
- **GIVEN** an upgraded database
- **WHEN** the daemon opens it again
- **THEN** no document changes

### Requirement: Columns of a converted document
A converted document SHALL parse to the name of the old document, to no
description of the workflow and, in the same order, to its columns: each column
is an agent step with the same id, skills, ranks, session and gate. Its title
and its description are those of the column after the white-space rule of
"Values of a key": each run of white space is one space, and none stands at an
end. A title of white space alone gives a step with no `title` key, so its id is
its title (see "Title of a step").

#### Scenario: Each part of a column
- **GIVEN** a stored document with the line `workflow ship-docs` and the column
  `write[Write the page]`, which has two description lines, `skills:
  documentation, coding`, `ranks: fast, balanced` and `gate: committed`
- **WHEN** the daemon upgrades the database
- **THEN** the document parses to the name `ship-docs` and to the agent step
  `write` with the title `Write the page`
- **AND** the description of `write` is the two lines joined with one space
- **AND** `write` has those two skills, those two ranks and the gate `committed`
- **AND** the workflow has no description

#### Scenario: A session key
- **GIVEN** a stored document with a column `land[Land]` below `write`, with
  `session: write` and `gate: merged`
- **WHEN** the daemon upgrades the database
- **THEN** the step `land` has the session `write` and the gate `merged`

#### Scenario: A title with a colon
- **GIVEN** a stored document with the column `review[Review: code and tests]`
- **WHEN** the daemon upgrades the database
- **THEN** the title of the step `review` is `Review: code and tests`

#### Scenario: A description line that looks like a key
- **GIVEN** a stored document with the description line `rank: fast`
- **WHEN** the daemon upgrades the database
- **THEN** the description of that step holds `rank: fast`, and the step has no
  rank from it

#### Scenario: Runs of spaces in a title and in a description
- **GIVEN** a stored document with a column `write` whose title, between `[` and
  `]`, has a space at each end and two spaces between `Write` and `the page`,
  and whose one description line has two spaces between `Write it` and `well.`
- **WHEN** the daemon upgrades the database
- **THEN** the title of the step `write` is `Write the page`
- **AND** its description is `Write it well.`

#### Scenario: A title of spaces alone
- **GIVEN** a stored document with a column `write` whose title, between `[` and
  `]`, is three spaces
- **WHEN** the daemon upgrades the database
- **THEN** the converted document has no `title` key for `write`, and a save
  accepts it
- **AND** the title of the step `write` is `write`

#### Scenario: A column with a title alone
- **GIVEN** a stored document with a column that has no body line
- **WHEN** the daemon upgrades the database
- **THEN** its step has the id and the title, and no description, skill, rank,
  session or gate

#### Scenario: A task under way
- **GIVEN** a task `in_progress` on the columns that it saved from that workflow
- **WHEN** the daemon upgrades the database
- **THEN** the saved columns of the task are as before

### Requirement: Old format after the upgrade
A document in the old format (see "Conversion of a stored document") SHALL be
refused by each save and each parse. The refusal names the line of its `workflow
<name>` line, and says that a workflow document is YAML.

#### Scenario: A save in the old format
- **WHEN** a client saves a document whose first line is `workflow
  develop-review-merge`
- **THEN** it is refused
- **AND** the refusal names line 1 and says that a workflow document is YAML

#### Scenario: A parse in the old format
- **WHEN** a client sends that document to the parse of a draft
- **THEN** it gets the same refusal

### Requirement: Stored document that the conversion cannot read
A stored document that the rules of the old format refuse SHALL stay as it is at
the upgrade. The catalog lists its workflow, and a read gives its text. A create
of a task on it is refused, until a save writes a YAML document over it.

#### Scenario: A broken stored document
- **GIVEN** a database with a stored document that has no `workflow` line
- **WHEN** the daemon upgrades it
- **THEN** the workflow is in the catalog with the same text
- **AND** a create of a task on that workflow is refused

#### Scenario: A new document over it
- **GIVEN** that workflow
- **WHEN** a client saves a YAML document over it, and then creates a task on it
- **THEN** both succeed

### Requirement: Removed workflows at the upgrade
The upgrade SHALL take `develop-review-merge` and `develop-review-pr` out of the
catalog where the user wrote no document over them. One that holds a document of
the user stays under its name as a workflow of the user's own, with that
document in YAML (see "Conversion of a stored document").

#### Scenario: An unedited workflow
- **GIVEN** a database with `develop-review-merge` on its shipped text
- **WHEN** the daemon upgrades it
- **THEN** the catalog has no `develop-review-merge`

#### Scenario: An edited workflow
- **GIVEN** a database where the user wrote a document over `develop-review-pr`
- **WHEN** the daemon upgrades it
- **THEN** `develop-review-pr` is a workflow of the user's own with that
  document, converted
- **AND** a new task can run on it, and its `request-merged` gate works as
  before

### Requirement: Work on a removed workflow
A task that saved the columns of a removed workflow SHALL keep those columns and
the name of that workflow, and end on them.

#### Scenario: A task in review
- **GIVEN** a task `in_progress` on the `review` column of
  `develop-review-merge`
- **WHEN** the daemon upgrades the database, and the agents complete `review`
  and `merge`
- **THEN** the `merged` gate is checked as before, and the task is `finished`

#### Scenario: A retry after the upgrade
- **GIVEN** a `failed` task on the columns of `develop-review-pr`
- **WHEN** it is retried after the upgrade
- **THEN** it is on `develop`, and it has the same three columns

### Requirement: Steps of a task from a goal
A task that the upgrade made from a goal (`goal-and-task-lifecycle`, "Goal at
the upgrade") SHALL run on no workflow of the catalog. Ariadne fixes its one
step: `plan`, with the title `Plan`, a fan-out step whose agent is the
orchestrator of the goal and whose subflow is the columns that the goal saved.
The task records `plan-build` as its workflow name, and not that of the goal. A
goal with no orchestrator gives a `plan` step with no agent.

#### Scenario: An active goal
- **GIVEN** a database with an `active` goal that has an orchestrator
- **WHEN** the daemon upgrades it
- **THEN** its task has the one step `plan`, which is passed, and the task waits
  for its subtasks
- **AND** the subflow of `plan` is the columns that the goal saved
- **AND** the session of the orchestrator is the session of the agent of `plan`

#### Scenario: A goal with no orchestrator
- **GIVEN** a database with an `active` goal that has no orchestrator
- **WHEN** the daemon upgrades it
- **THEN** its task waits for its subtasks on `plan`, and `plan` has no agent

#### Scenario: The catalog
- **WHEN** a client lists the workflows after the upgrade
- **THEN** `plan-build` is not there

### Requirement: Reserved name of a task from a goal
The name `plan-build` SHALL be reserved as the operation names are (see
"Reserved names of the operations", "Operation names in a create"): a workflow
create under it is refused, and no create of a task, no include and no
repository default can name it.

#### Scenario: A create under the reserved name
- **WHEN** a user creates a workflow `plan-build`
- **THEN** it is refused as a reserved name

### Requirement: Workflow of the user under the reserved name at the upgrade
The upgrade SHALL rename a workflow of the user under the name `plan-build` to
`plan-build-2`, or to the first of `plan-build-3`, `plan-build-4` and so on that
no workflow has. Its document has the new name, each repository default that
named it names the new name, and each task that saved its steps records the new
name.

#### Scenario: A workflow of the user named plan-build
- **GIVEN** a database with a workflow of the user `plan-build`, which a
  repository names as its default
- **WHEN** the daemon upgrades it
- **THEN** the catalog has `plan-build-2` with the columns of that workflow, and
  no `plan-build`
- **AND** the default of that repository is `plan-build-2`

#### Scenario: A taken name
- **GIVEN** a database with the workflows of the user `plan-build` and
  `plan-build-2`
- **WHEN** the daemon upgrades it
- **THEN** the first one has the name `plan-build-3`, and the second one keeps
  its name

#### Scenario: A task on that workflow
- **GIVEN** a database with a `finished` task that saved the columns of the
  workflow of the user `plan-build`
- **WHEN** the daemon upgrades it
- **THEN** the workflow name of that task is `plan-build-2`

### Requirement: Saved steps of a task
The creation of a task SHALL copy each step of its workflow into the task's own
steps in order: id, title, description, skills, ranks, session and gates, with
each member of a parallel step and each step of the subflow of a fan-out step,
and with every listed rank whole. An include is copied as the steps that it
expands to (see "Expansion of an include").

#### Scenario: A new task
- **WHEN** a task is created
- **THEN** it has one step of its own for each step of the workflow, with these
  values

#### Scenario: A session key
- **WHEN** a task is created on a workflow with a `session:` key
- **THEN** the snapshot has the key

#### Scenario: An include
- **WHEN** a task is created on a workflow with an include
- **THEN** it has the steps that the include expands to, and no step for the
  include itself

#### Scenario: A fan-out step
- **WHEN** a task is created on a workflow whose fan-out step has a subflow of
  three steps
- **THEN** the task saves those three steps as the subflow of its fan-out step
- **AND** the task itself does not walk them: they are the steps of each subtask
  of that step

### Requirement: Workflow in use at a delete
`DELETE /v1/workflows/{name}` SHALL answer 409 `workflow_in_use` on a workflow
that a repository names, or that an include of another workflow names. A
workflow that tasks alone name is free to delete: each of them saved its steps,
with the steps of its subtasks.

#### Scenario: A repository names it
- **WHEN** a client deletes a workflow that a repository names, whatever the
  status of the tasks
- **THEN** the daemon answers 409 `workflow_in_use`

#### Scenario: Another workflow names it
- **GIVEN** a workflow `outer` with an include of `inner`
- **WHEN** a client deletes `inner`
- **THEN** the daemon answers 409 `workflow_in_use`

#### Scenario: The workflow of a task under way
- **GIVEN** a workflow of the user's own that only one `in_progress` task names,
  and that task is on its fan-out step
- **WHEN** a client deletes it
- **THEN** the delete succeeds
- **AND** the task keeps its steps, and a new subtask of it gets the subflow of
  its fan-out step

### Requirement: Ranks of a saved step
The ranks of a saved step SHALL be a JSON array that is never null.

#### Scenario: A step with no ranks
- **WHEN** a task saves a step with no ranks
- **THEN** it stores an empty array

### Requirement: Workflow of a task
A task with no parent SHALL use the workflow that its create names, else the
default workflow of its repository, and snapshot its steps at creation. For a
subtask, see `goal-and-task-lifecycle`, "Steps of a subtask".

#### Scenario: A create with a workflow
- **WHEN** a user creates a task with a workflow
- **THEN** it snapshots the steps of that workflow

#### Scenario: A create with no workflow
- **GIVEN** a repository with a default workflow
- **WHEN** a task with no parent is created with no workflow
- **THEN** it takes the default of its repository, and snapshots its steps

### Requirement: Walk of a task
A task SHALL walk its saved steps, and not the steps of the catalog, through
`complete_step` and `fail_step`, with their saved gates.

#### Scenario: A walk of the saved columns
- **WHEN** the column agents call the step tools
- **THEN** the task moves through its saved columns and is cleaned up after it
  finishes

#### Scenario: A restart
- **WHEN** the daemon restarts, and the task is retried or cancelled
- **THEN** the saved columns stay

### Requirement: Worktree path of a task
The worktree of a task with no parent SHALL be
`worktrees/tasks/<task-tail>-eng`, and that of a subtask
`worktrees/<parent-tail>/<task-tail>-eng`.

#### Scenario: A task with no parent
- **WHEN** its worktree is made
- **THEN** it is at `worktrees/tasks/<task-tail>-eng`

#### Scenario: A subtask
- **WHEN** the worktree of a subtask is made
- **THEN** it is at `worktrees/<parent-tail>/<task-tail>-eng`

### Requirement: Reserved names of the operations
The names `pr-review` and `pr-babysit` SHALL be reserved: a workflow create
under either is refused, and no include and no repository default can name
either, since no catalog row has it.

#### Scenario: A create under a reserved name
- **WHEN** a user creates a workflow `pr-babysit`
- **THEN** it is refused as a reserved name

#### Scenario: A repository default
- **WHEN** a repository default names a reserved name
- **THEN** it is refused

#### Scenario: An include
- **WHEN** a save has an include of `pr-review`
- **THEN** it is refused and names the line

### Requirement: The specification workflow
Ariadne SHALL ship the workflow `specification`, for a change of behavior. Its
steps are, in this order, `specify`, `review-spec`, the fan-out step `plan`,
`validate` and `land`. Each of the five has a requirement of its own in this
capability, with its shipped text.

#### Scenario: The head of the shipped document
- **WHEN** a fresh daemon reads the shipped text of `specification`
- **THEN** it starts with these lines, and its `steps` list has the five steps
  in that order

```yaml
name: specification
description: For a change of behavior. A specification is written, reviewed and approved. Subtasks build it. A validation proves the result before it lands.
```

#### Scenario: The shipped document parses
- **WHEN** a fresh daemon lists its workflows
- **THEN** `specification` parses, and each skill that it names is a shipped
  skill

#### Scenario: The agents of a task
- **WHEN** a task is created on `specification`
- **THEN** it takes four agents: one for each of `specify`, `review-spec`,
  `plan` and `validate`, and none for `land`

### Requirement: The specify step
The first step of `specification` SHALL be `specify`: an agent step with the
skill `spec-writing`, the ranks `frontier` and `flagship`, and the `committed`
gate. Its agent writes the specification (`planning-a-goal`, "Specification by
the agent of specify"). It has no failure target.

#### Scenario: The shipped text
- **WHEN** a reader opens the shipped text of `specification`
- **THEN** its first step is this text

```yaml
  - id: specify
    title: Specify
    description: Write the specification of the task with the specification tool of the repository. Ask the user each open point. Commit it on the branch of the task.
    skills: [spec-writing]
    ranks: [frontier, flagship]
    gate: committed
```

#### Scenario: A dirty worktree
- **GIVEN** a task on `specify` whose worktree has an uncommitted file
- **WHEN** its agent calls `complete_step`
- **THEN** the `committed` gate refuses, and the task is on `specify`

#### Scenario: A failure of specify
- **WHEN** the agent of `specify` calls `fail_step`
- **THEN** the task is `failed`

### Requirement: The review-spec step
The second step of `specification` SHALL be `review-spec`: an agent step with
the skill `spec-review`, the ranks `balanced`, `frontier` and `flagship`, and
the `approved` gate. Its failure, and a send back at its gate, move the task to
`specify` (see "Failure target of a step", "Send back of a step").

#### Scenario: The shipped text
- **WHEN** a reader opens the shipped text of `specification`
- **THEN** its second step is this text

```yaml
  - id: review-spec
    title: Review specification
    description: Judge the specification against the task and the repository rules. Fail the step with the changes to make.
    skills: [spec-review]
    ranks: [balanced, frontier, flagship]
    gate: approved
```

#### Scenario: A failed review
- **WHEN** the agent of `review-spec` calls `fail_step` with the changes to make
- **THEN** the task is on `specify`, and the agent of `specify` gets those
  changes

#### Scenario: A passed review
- **WHEN** the agent of `review-spec` calls `complete_step`
- **THEN** the task waits on `review-spec` for the approval of the user

### Requirement: The plan step
The third step of `specification` SHALL be `plan`: a fan-out step with the skill
`orchestration`, the ranks `frontier` and `flagship`, no gate and no `session`
key. Its agent creates the subtasks and attends them (`planning-a-goal`,
"Subtasks from the work list"). Its failure moves the task to `review-spec`.

#### Scenario: The shipped text
- **WHEN** a reader opens the shipped text of `specification`
- **THEN** its third step is this text, and then its subflow (see "Subflow of
  the plan step")

```yaml
  - id: plan
    title: Plan
    description: Split the work list of the specification into subtasks. Create and staff each one. Attend them until each one ends.
    skills: [orchestration]
    ranks: [frontier, flagship]
    subflow:
```

#### Scenario: A pass with no commit
- **GIVEN** a task on `plan` with two `pending` subtasks
- **WHEN** the agent of `plan` calls `complete_step`
- **THEN** no gate is checked, the task waits for its subtasks, and the two
  subtasks start

#### Scenario: A failure of plan
- **WHEN** the agent of `plan` calls `fail_step`
- **THEN** the task is on `review-spec`

### Requirement: Subflow of the plan step
The subflow of `plan` SHALL have the steps `develop`, `review` and `land`.
`develop` has `coding`, the four ranks from `fast` to `flagship` and the
`committed` gate. `review` has `code-review`, the ranks from `balanced` to
`flagship` and no gate. `land` has `session: develop` and the `landed` gate, and
it names no skill.

#### Scenario: The shipped text
- **WHEN** a reader opens the shipped text of `specification`
- **THEN** the `subflow` of `plan` is this text

```yaml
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
```

#### Scenario: A subtask of plan
- **WHEN** a subtask is created for `plan`
- **THEN** it has the steps `develop`, `review` and `land`, and it takes two
  agents

#### Scenario: The landing of a subtask
- **GIVEN** a subtask of a task on the branch `add-search-x1`
- **WHEN** its develop session completes `land`
- **THEN** `add-search-x1` has the squash of the subtask, and the base branch of
  the repository is as before

### Requirement: The validate step
The fourth step of `specification` SHALL be `validate`: an agent step with the
skill `validation`, the ranks `frontier` and `flagship`, and the `committed`
gate. Its agent proves the result and then closes the specification
(`planning-a-goal`, "Validation of the task", "Close of the specification"). Its
failure moves the task to `plan`.

#### Scenario: The shipped text
- **WHEN** a reader opens the shipped text of `specification`
- **THEN** its fourth step is this text

```yaml
  - id: validate
    title: Validate
    description: Run the full checks on the branch of the task. Judge each requirement of the specification. After a pass, close the specification with its tool and commit.
    skills: [validation]
    ranks: [frontier, flagship]
    gate: committed
```

#### Scenario: The end of the subtasks
- **GIVEN** a task that waits for the subtasks of `plan`
- **WHEN** its last subtask finishes
- **THEN** the task is on `validate`, and the agent of `validate` gets its
  briefing

#### Scenario: A failed validation
- **WHEN** the agent of `validate` calls `fail_step`
- **THEN** the task is on `plan`, and the agent of `plan` gets the report

### Requirement: The last land step
The last step of `specification` SHALL be `land`: an agent step with `session:
specify` and the `landed` gate, which names no skill. The agent of `specify`
lands the task on its base in effect (`planning-a-goal`, "Last landing by the
agent of specify"). Its failure moves the task to `validate`.

#### Scenario: The shipped text
- **WHEN** a reader opens the shipped text of `specification`
- **THEN** its last step is this text

```yaml
  - id: land
    title: Land
    description: Land the task on the base branch, as the repository says.
    session: specify
    gate: landed
```

#### Scenario: A repository that lands by a squash merge
- **GIVEN** a task on `specification` in a repository whose `landing` is `merge`
- **WHEN** the task enters `land`
- **THEN** the session of `specify` gets the work, with the `merge` skill

#### Scenario: A failure of the last landing
- **WHEN** the agent of `land` calls `fail_step`
- **THEN** the task is on `validate`

### Requirement: The develop-review-land workflow
Ariadne SHALL ship the workflow `develop-review-land`, for a small change that
needs no specification. Its steps are `develop`, `review` and `land`, with the
skills, the ranks, the session and the gates of the three steps of the subflow
of `plan` (see "Subflow of the plan step"). Its `land` lands the task on its
base in effect.

#### Scenario: The shipped text
- **WHEN** a fresh daemon reads the shipped text of `develop-review-land`
- **THEN** it is this document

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

#### Scenario: The same three steps in both documents
- **WHEN** a reader compares the steps of `develop-review-land` with the subflow
  of `plan` in `specification`
- **THEN** the id, the skills, the ranks, the session and the gate of each of
  the three are the same
- **AND** only the descriptions of `review` and of `land` are different

#### Scenario: A repository that lands by a request
- **GIVEN** a task on `develop-review-land` with no parent, in a repository
  whose `landing` is `pr`
- **WHEN** the task enters `land`
- **THEN** the develop session opens the request and keeps it

### Requirement: Step that can name orchestration
A save SHALL refuse a document that names `orchestration` in the `skills` of an
agent step with no `subflow`, or of a member of a parallel step. The refusal has
a text of its own, which is not the text for an unknown skill: it names the step
and says that `orchestration` needs a step with a `subflow`. A fan-out step MAY
name `orchestration`.

#### Scenario: A fan-out step
- **WHEN** a save names `orchestration` in a step that has a `subflow`
- **THEN** the save succeeds

#### Scenario: A step with no subflow
- **WHEN** a save names `orchestration` in the agent step `specify`, which has
  no `subflow`
- **THEN** it is refused, and the refusal names `specify` and says that
  `orchestration` needs a step with a `subflow`

#### Scenario: A member of a parallel step
- **WHEN** a save names `orchestration` in a member of a parallel step
- **THEN** it is refused with that text, and it names the member

#### Scenario: A step of a subflow
- **WHEN** a save names `orchestration` in the step `develop` of a subflow,
  which has no `subflow` of its own
- **THEN** it is refused with that text

### Requirement: Blocked fast-forward of a landing
Where the fast-forward of the base changes nothing because an uncommitted or an
untracked file of the checkout of that base blocks it (see "Uncommitted change
that blocks the landing of a subtask"), the agent of the landing step SHALL NOT
start again from the fetch, and SHALL change no file of that checkout. It posts
the blocking paths to its requester once, and it fast-forwards again after a
message says that the paths are clear.

#### Scenario: A blocked landing of a subtask
- **GIVEN** a subtask whose squash changes `search.rs`, and a parent whose
  worktree has an uncommitted change to `search.rs`
- **WHEN** the agent of the subtask lands it
- **THEN** the agent posts `search.rs` to the agent of the fan-out step one time
- **AND** it makes no second squash, and `search.rs` has the change of the
  parent

#### Scenario: The paths are clear
- **GIVEN** that subtask, after a message says that `search.rs` is clear
- **WHEN** its agent fast-forwards the branch of the parent again and calls
  `complete_step`
- **THEN** the gate passes, and the branch of the parent has one squash of the
  subtask

#### Scenario: A blocked primary checkout
- **GIVEN** a task with no parent whose squash changes `README.md`, and a
  primary checkout with an uncommitted change to `README.md`
- **WHEN** its agent lands it
- **THEN** the agent asks the user one time, and it changes no file of the
  primary checkout

### Requirement: Staffing of a linked task
A worker SHALL save the staffing of a linked task with the task itself, with no
record of its parent (`goal-and-task-lifecycle`, "Linked task").

#### Scenario: A parent on the source
- **WHEN** a worker takes a draft of a subtask with its staffing
- **THEN** it keeps the staffing, and it holds no task for the parent

### Requirement: Description in a workflow listing
Each entry of `GET /v1/workflows`, and the read of one workflow, SHALL carry the
`description` of the workflow, or null where its document has none.

#### Scenario: The shipped workflows
- **WHEN** a client sends `GET /v1/workflows`
- **THEN** `specification` and `develop-review-land` each have the description
  of their document

#### Scenario: A converted document
- **GIVEN** a workflow whose document has no top `description`
- **WHEN** a client reads it
- **THEN** its `description` is null

### Requirement: Steps in a workflow read
A read, a listing and a parse of a workflow SHALL give `steps` with each entry
of the document in order, and the `form` of each entry: `agent`, `parallel` or
`include`.

#### Scenario: An agent step
- **WHEN** a client reads `develop-review-land`
- **THEN** each step has the form `agent`, with its `id`, `title`,
  `description`, `skills`, `ranks`, `session` and `gates`

#### Scenario: A parallel step
- **WHEN** a client reads a workflow with a parallel step of two members
- **THEN** the step has the form `parallel`, and its `members` has the two
  members in order, each with its `id`, `title`, `description`, `skills` and
  `ranks`

#### Scenario: An include
- **WHEN** a client parses a document with `include: develop-review-land`
- **THEN** that entry has the form `include` and the `workflow`
  `develop-review-land`, with no id and no steps of that workflow

### Requirement: Gates in a step read
Each step of a workflow read and of a task read SHALL give its gates as `gates`:
a list of none, one or two, in the order of the document.

#### Scenario: No gate
- **WHEN** a client reads a step with no `gate` key
- **THEN** its `gates` is an empty list

#### Scenario: Two gates
- **WHEN** a client reads a step with `gate: [committed, approved]`
- **THEN** its `gates` is `committed` and then `approved`

### Requirement: Subflow in a step read
A fan-out step of a workflow read and of a task read SHALL give its `subflow`:
the steps of it, each with the fields of a step. Each other step has null.

#### Scenario: The plan step
- **WHEN** a client reads `specification`
- **THEN** the step `plan` has a `subflow` with `develop`, `review` and `land`

#### Scenario: A nested subflow
- **WHEN** a client reads a workflow whose subflow has a fan-out step
- **THEN** that inner step has a `subflow` of its own

### Requirement: Read of a document that the conversion cannot read
A read and a listing of a workflow whose stored document the conversion could
not read (see "Stored document that the conversion cannot read") SHALL give its
name, its text, no steps, and the refusal of the parser with its line in
`invalid`. For each other workflow `invalid` is null.

#### Scenario: A broken document
- **GIVEN** that workflow in the catalog
- **WHEN** a client sends `GET /v1/workflows`
- **THEN** the listing succeeds, and the entry has its text, an empty `steps`
  and the line of the refusal

#### Scenario: A good document
- **WHEN** a client reads `specification`
- **THEN** its `invalid` is null

### Requirement: Saved steps in a task read
A read of a task SHALL carry its workflow name in `workflow` and its saved steps
in `steps`, a subtask and a task with no parent alike (see "Saved steps of a
task").

#### Scenario: A task with no parent
- **WHEN** a client reads a task on `specification`
- **THEN** `workflow` is `specification`, and `steps` has its five steps

#### Scenario: A subtask
- **WHEN** a client reads a subtask of its step `plan`
- **THEN** `workflow` is `specification/plan`, and `steps` has `develop`,
  `review` and `land`

#### Scenario: The API document
- **WHEN** a client reads the OpenAPI document
- **THEN** it describes these fields

## MODIFIED Requirements

### Requirement: Gate line
`gate: <word>` SHALL name one of `committed`, `pushed`, `merged`,
`request-merged`, `landed` and `approved`. A step MAY name two gates as a list
(see "Gate list").

#### Scenario: An unknown gate
- **WHEN** a column has the line `gate: reviewed`
- **THEN** the document is refused and the refusal names that line

#### Scenario: The landed gate
- **WHEN** a column has the line `gate: landed`
- **THEN** the document is accepted, and the gate of that step is `landed`

#### Scenario: The approved gate
- **WHEN** a column has the line `gate: approved`
- **THEN** the document is accepted, and the gate of that step is `approved`

### Requirement: Parsed workflow
The parse of a document SHALL give a workflow with these values:

```
name         the name of the workflow
description  the description of the workflow, or none
steps        each entry in order, a step or an include. A step has its id,
             title, description, skills, capability band `ranks` (empty
             where the document named none), an optional session (the id of
             the earlier column it runs in) and its gates (none, one or
             two); its form (an agent step or a parallel step); the subflow
             of a fan-out step; and the members of a parallel step, each
             with its id, title, description, skills and ranks. An include
             has the name of its workflow
```

#### Scenario: A parsed document
- **WHEN** the daemon parses a shipped document
- **THEN** it gets the name and one step for each entry of `steps` with these
  values

#### Scenario: A document with each form
- **WHEN** the daemon parses a document with a fan-out step whose subflow has
  two steps, a parallel step with two members and an include
- **THEN** each step has its form, the fan-out step has the two steps of its
  subflow, the parallel step has its two members, and the include has the name
  of its workflow

#### Scenario: A description of the workflow
- **WHEN** the daemon parses a document with the top key `description: For a
  small change.`
- **THEN** the workflow has that description

### Requirement: Column that a session line can name
The id of a `session:` line MUST name a column above this one, and that column
MUST be an agent step with no `session:` key of its own.

#### Scenario: No earlier column
- **WHEN** a `session:` value names no earlier column
- **THEN** the document is refused naming the line

#### Scenario: A column with a session
- **WHEN** a `session:` value names a column that has a `session:` key
- **THEN** the document is refused naming the line

#### Scenario: A parallel step
- **WHEN** a `session:` value names a parallel step
- **THEN** the document is refused naming the line

### Requirement: Name of a workflow
The name of a workflow SHALL be kebab-case.

#### Scenario: A name with capitals
- **WHEN** a document has `name: Develop Review`
- **THEN** it is refused

### Requirement: Characters of a column id
The id of a step and the id of a member of a parallel step SHALL be kebab-case.

#### Scenario: An id with a space
- **WHEN** a step has `id: code review`
- **THEN** the document is refused

### Requirement: Unique column id
The ids of the steps and of the members SHALL be unique in one list of steps:
the `steps` of the document, or one subflow, as the list is after each include
is expanded (see "Document with an include at a save"). A member is in the list
of its parallel step.

#### Scenario: A repeated id
- **WHEN** a document has two columns with the id `develop`
- **THEN** it is refused and the refusal names the line

#### Scenario: A member with the id of a step
- **WHEN** a member of a parallel step has the id of a step of the list that
  holds that parallel step
- **THEN** the document is refused and the refusal names the line of the second
  of the two

#### Scenario: The same id in two lists
- **WHEN** a document has the step `land`, and the subflow of a fan-out step of
  it has a step `land`
- **THEN** the document is accepted

### Requirement: Skills line
The `skills` key SHALL name the skills of its step or its member, as a YAML
list.

#### Scenario: Two skills
- **WHEN** a step has `skills: [coding, documentation]`
- **THEN** the column names the two skills

#### Scenario: A block list
- **WHEN** a step has a `skills:` key with the entries `- coding` and `-
  documentation` on the two lines below it
- **THEN** the step names the two skills

#### Scenario: An empty list
- **WHEN** a step has `skills: []`
- **THEN** the document is accepted, and the step names no skill

### Requirement: Ranks line
The `ranks` key SHALL name the capability band of its step or its member, as a
YAML list: one or more of `fast`, `balanced`, `frontier`, `flagship` and
`local`, unordered and each at most once. A step that lists more than one lets a
staffing name a model of any rank that it named.

#### Scenario: Another order
- **WHEN** two documents list the same ranks in different orders
- **THEN** they define the same capability band

### Requirement: Refused ranks line
A `ranks` list with no entry, or with an entry that repeats another in the same
list or that names no rank, SHALL be refused, and the refusal names the line.

#### Scenario: A blank list
- **WHEN** a step has `ranks: []`
- **THEN** the document is refused naming that line

#### Scenario: A duplicate rank
- **WHEN** a `ranks:` list has one rank two times
- **THEN** the document is refused naming that line

#### Scenario: An unknown rank
- **WHEN** a `ranks:` list has a word that names no rank
- **THEN** the document is refused naming that line

### Requirement: Keys of a column
Each key SHALL appear at most once in a step, in a member and at the top of the
document.

#### Scenario: A repeated key
- **WHEN** a column has two `skills:` lines
- **THEN** the document is refused and the refusal names the line

#### Scenario: A repeated session key
- **WHEN** a column has two `session:` lines
- **THEN** the document is refused and the refusal names the line

#### Scenario: A repeated top key
- **WHEN** a document has two `name` keys
- **THEN** it is refused and the refusal names the line of the second one

### Requirement: Optional parts of a column
Skills, ranks, session, gate and description SHALL all be optional.

#### Scenario: A column with a title alone
- **WHEN** a step has the keys `id` and `title` alone
- **THEN** the document is accepted

### Requirement: The singular rank key
`rank` (singular) SHALL NOT be read as a compatibility alias for `ranks`. It is
a key that no step takes, and a document with it is refused (see "Step entry").

#### Scenario: A rank line
- **WHEN** a step has the key `rank: fast`
- **THEN** the document is refused naming that line

### Requirement: At least one column
A document SHALL have at least one step.

#### Scenario: No column
- **WHEN** a document has `steps: []`
- **THEN** it is refused naming a line

### Requirement: Name line of a saved document
A save SHALL refuse a document whose `name` key does not equal the name of the
row.

#### Scenario: A wrong name
- **WHEN** a user writes a document with another name over a workflow
- **THEN** the save is refused

### Requirement: Completion of a step
`POST /v1/tasks/{id}/step/complete`, which takes `reason` and optional
`merge_commit`, SHALL move the task to the next step, or finish it from the last
step. On a parallel step, the call completes the member of its caller alone (see
"Step calls of a member"). On a step with the `approved` gate, the call starts
the wait for the approval (see "Wait for the approval"). On a fan-out step, the
call passes the step, and the task waits for its subtasks (see "Pass of a
fan-out step").

#### Scenario: A middle column
- **GIVEN** a column whose gate holds
- **WHEN** the agent of `develop` completes its step
- **THEN** the task moves to `review`

#### Scenario: The last column
- **GIVEN** a column whose gate holds
- **WHEN** the agent of the last column completes its step
- **THEN** the task finishes

#### Scenario: Adjacent columns only
- **GIVEN** the columns `develop`, `review` and `merge`
- **WHEN** the agent of `develop` completes its step
- **THEN** the task is on `review`, and not on `merge`

#### Scenario: A column above a parallel step
- **GIVEN** the steps `develop`, the parallel step `check` with two members, and
  `land`
- **WHEN** the agent of `develop` completes its step
- **THEN** the task moves to `check`, and not to a member or to `land`

#### Scenario: A column with the approved gate
- **GIVEN** the steps `review-spec`, with `gate: approved`, and `plan`
- **WHEN** the agent of `review-spec` completes its step
- **THEN** the task stays on `review-spec`, and not on `plan`

#### Scenario: A fan-out column
- **GIVEN** the fan-out step `plan`, with one `pending` subtask, and `validate`
  below it
- **WHEN** the agent of `plan` completes its step
- **THEN** the task stays on `plan`, and not on `validate`

#### Scenario: The end by the agent
- **GIVEN** a task `in_progress`
- **WHEN** its agent ends it
- **THEN** the task can be `finished` or `failed`

### Requirement: Failure of a step
`POST /v1/tasks/{id}/step/fail`, which takes `reason`, SHALL move the task to
the failure target of its current step (see "Failure target of a step"), or fail
the task where that step has none. On a parallel step, the call fails the member
of its caller alone (see "Step calls of a member").

#### Scenario: A review returns
- **WHEN** the review agent calls the fail route
- **THEN** the task goes back to `develop`

#### Scenario: The first column
- **WHEN** the agent of the first column calls the fail route
- **THEN** the task fails

#### Scenario: A step below a fan-out step
- **GIVEN** the fan-out step `plan` and, below it, the step `validate`
- **WHEN** the agent of `validate` calls the fail route
- **THEN** the task goes back to `plan`, and the agent of `plan` gets `back` and
  the reason

### Requirement: Caller of a step call
Only an agent of the current step SHALL be able to call either step route: the
agent of an agent step, and the agent of a member of a parallel step. An agent
of another step, an agent of another task and the user receive 403.

#### Scenario: Another column
- **GIVEN** a current column that does not run in the session of that agent
- **WHEN** the agent of another column calls a step route
- **THEN** the daemon answers 403

#### Scenario: The orchestrator
- **WHEN** the orchestrator of a subtask, which is the agent of the fan-out step
  of its parent, calls a step route of that subtask
- **THEN** the daemon answers 403

#### Scenario: The user
- **WHEN** the user calls a step route
- **THEN** the daemon answers 403

### Requirement: Move that reaches a status
A move that reaches a status, `finished` or `failed`, SHALL be a transition of
the table (`goal-and-task-lifecycle`, "Transition table"), by the actor `agent`
where a step call makes it. For a move that no step call makes, see
`goal-and-task-lifecycle`, "Finish by the user or by the daemon".

#### Scenario: The last column completes
- **WHEN** a task finishes by a step call
- **THEN** the transition to `finished` has the actor `agent`

### Requirement: Work of the current column
Only the agents of the current step SHALL receive work or watchdog attention
(`scheduler-attention-and-watchdogs`, "Agent of the current column"): the agent
of an agent step, and the agent of each member of a parallel step that still
runs. While a task waits for an approval, none of its agents does (see "Wait for
the approval"). While it waits for its subtasks, the agent of the step gets the
news of a failed subtask (see "Failed subtask of a fan-out step"), and no nudge.

#### Scenario: A quiet agent of another column
- **WHEN** only the current column runs
- **THEN** the daemon nudges only its agent
- **AND** an idle column raises no attention

#### Scenario: A completed member
- **GIVEN** a task on a parallel step with one completed member and one running
  member
- **WHEN** the agent of the running member is quiet past the nudge
- **THEN** the daemon nudges that agent alone

### Requirement: Reset route
`POST /v1/workflows/{name}/reset` SHALL put a built-in back on its shipped text,
and answer 409 on a workflow of the user's own, and on a reset that an include
check refuses (see "Include checks of a reset"). A built-in is reset rather than
deleted.

#### Scenario: A reset built-in
- **GIVEN** a built-in with a user override
- **WHEN** a client resets it
- **THEN** the override is gone

#### Scenario: A user workflow
- **WHEN** a client resets a workflow of the user's own
- **THEN** the daemon answers 409

#### Scenario: A reset that would break another workflow
- **GIVEN** a built-in with a user override, and a workflow that includes it and
  that the shipped text would break
- **WHEN** a client resets the built-in
- **THEN** the daemon answers 409, and the override stays

### Requirement: Worktree of a failed or cancelled task
A failed or cancelled task SHALL keep its worktree, so the work is recoverable,
until the end of its parent removes it (`repositories-branches-and-worktrees`,
"Worktree of a failed or cancelled task", "Removal at the end of a parent").

#### Scenario: A failed task
- **WHEN** a task fails
- **THEN** its worktree stays

### Requirement: Fast-forward of the primary checkout
The merge agent SHALL then fast-forward the base branch in the primary checkout:
the `Repo:` path of the briefing, which the skill calls the primary checkout of
the repository. For a subtask, see "Landing of a subtask in the worktree of its
parent".

#### Scenario: A landed task
- **WHEN** the push succeeded
- **THEN** the base branch of the primary checkout is fast-forwarded

### Requirement: The merged gate
The `merged` gate SHALL pass only where the supplied merge commit and the task
branch are ancestors of the base branch. Where a remote is configured, the
daemon fetches its base first and checks that fetched tip. A completion with
`no_change` follows "Gates of a completion with no change" instead. In both
cases, a subtask has one more condition (see "Local branch of the parent at a
landing gate").

#### Scenario: A commit on the remote base
- **GIVEN** a configured remote
- **WHEN** the merge commit and the task branch are on the fetched base
- **THEN** the gate passes

#### Scenario: A commit that is only local
- **GIVEN** a configured remote
- **WHEN** the fetched base lacks the merge commit
- **THEN** the gate refuses
- **AND** the refusal tells the agent to push `HEAD:<base>` and retry

### Requirement: Delivery mark of an entry
The transition of each entry SHALL own its delivery mark, but for the entry into
a parallel step, where each member owns the mark of its own briefing (see "Entry
into a parallel step"). The runtime claims the mark right before it writes the
prompt and releases an unwritten claim, so a queued prompt counts only once
written and repeated passes queue it once (`scheduler-attention-and-watchdogs`,
"Delivery mark of a step entry", `posts-to-a-session`).

#### Scenario: A failed hand-off
- **WHEN** the prompt channel is closed at the hand-off
- **THEN** the delivery stays and is retried one time

#### Scenario: Repeated passes
- **WHEN** the scheduler passes again while the prompt is queued
- **THEN** the entry is queued once

### Requirement: Cancel by the user
A user's cancel of a task SHALL kill its agents at once, and the agents of each
subtask that the cancel takes with it (`goal-and-task-lifecycle`, "Cancellation
of a task with subtasks").

#### Scenario: A cancel during a turn
- **WHEN** the user cancels a task with a running turn
- **THEN** the agent is killed at once

#### Scenario: A subtask with a running turn
- **GIVEN** a task with a subtask whose agent runs a turn
- **WHEN** the user cancels the task
- **THEN** the agent of the subtask is killed at once

### Requirement: One agent for each column
A task SHALL be staffed one `agent` per agent step that has no `session:` key,
and one per member of a parallel step (see "No agent for a session column", "No
agent for a parallel step"), each with its own model, effort, skills and brief
(`AgentAssignment { step, skills, model, effort, brief }` in
`CreateTaskRequest.agents` and `UpdateTaskRequest.agents`).

#### Scenario: A staffed task
- **GIVEN** a workflow with `develop` and `review` columns and no `session:` key
- **WHEN** a task is created on it
- **THEN** it has one agent for each, with its own model, effort, skills and
  brief

#### Scenario: A parallel step
- **GIVEN** a workflow with a parallel step that has the members `review-code`
  and `review-security`
- **WHEN** a task is created on it
- **THEN** the task has one agent for each of the two members, each with its own
  model, effort, skills and brief

### Requirement: Agent on an unknown or doubled column
An agent that names a column that the steps of the task have none of, or a
column staffed twice, SHALL be refused by name.

#### Scenario: An unknown column
- **WHEN** a staffing names a column that the workflow does not have
- **THEN** it is refused and names the column

#### Scenario: A column staffed twice
- **WHEN** a staffing names one column two times
- **THEN** it is refused and names the column

### Requirement: Catalog edits after a snapshot
A later edit of the catalog SHALL affect later tasks only.

#### Scenario: An edit after the creation
- **GIVEN** a task on a workflow
- **WHEN** the workflow is edited
- **THEN** the steps of the task do not change

#### Scenario: An edit of an included workflow
- **GIVEN** a task on a workflow with an include of `develop-review-land`
- **WHEN** `develop-review-land` is edited
- **THEN** the steps of the task do not change

### Requirement: Staffing of a task
A create of a task SHALL staff each of its steps and each member of its parallel
steps that takes an agent (see "One agent for each column"). A create or an edit
that leaves one unstaffed is refused and names it. The steps of a subflow are
staffed at the creation of each subtask, and not at the creation of the parent.

#### Scenario: A missing agent
- **WHEN** a create leaves an agent step unstaffed
- **THEN** it is refused and names the step

#### Scenario: A subtask
- **WHEN** a create of a subtask leaves one step of the subflow of its fan-out
  step unstaffed
- **THEN** it is refused and names the step

#### Scenario: An edit
- **WHEN** an edit of a task would leave a column unstaffed
- **THEN** it is refused and names the column

#### Scenario: An unstaffed member
- **WHEN** a create leaves one member of a parallel step unstaffed
- **THEN** it is refused and names the member

#### Scenario: The steps of a subflow
- **GIVEN** a workflow whose fan-out step has a subflow with the agent steps
  `develop` and `review`
- **WHEN** a create of a task on it staffs each agent step of the document, and
  names no agent for `develop` or `review`
- **THEN** the task is accepted

### Requirement: Task with no workflow
A task that an earlier release created with no workflow SHALL keep none, and
SHALL end as `goal-and-task-lifecycle` says for a task with no workflow. No
create makes such a task (see "Workflow of a task").

#### Scenario: Finish of a task with no workflow
- **WHEN** its agent calls `complete_step`
- **THEN** the task finishes

#### Scenario: Retry after a failure
- **WHEN** a failed task with no workflow is retried
- **THEN** it runs again

#### Scenario: Staffing of such a task
- **GIVEN** a task with no workflow from an earlier release
- **WHEN** an edit gives it more than one agent, or an agent with a step
- **THEN** it is refused

#### Scenario: A task with no workflow at the upgrade
- **GIVEN** a database with a task with no workflow that is `in_progress`
- **WHEN** the daemon upgrades it
- **THEN** the task has no workflow and no step, and its one agent works on

#### Scenario: A remote task with no workflow
- **WHEN** its agent calls the finish or fail tool
- **THEN** it finishes or fails at that call

### Requirement: Base of the gates
The `committed` gate, the `merged` gate, the `landed` gate and the gates of a
completion with `no_change` SHALL read the base in effect of the task
(`goal-and-task-lifecycle`, "Base in effect of a subtask", "Base in effect of a
task with no parent").

#### Scenario: The committed gate on a named base
- **GIVEN** a named base `feature/search` with commits that `main` lacks, and a
  task branch with no commit of its own
- **WHEN** the agent completes the column
- **THEN** the gate refuses

#### Scenario: The merged gate on a named base
- **GIVEN** a task with the named base `feature/search` and a configured remote
- **WHEN** the merge commit is on `feature/search` of the remote and not on `main`
- **THEN** the gate passes

#### Scenario: A landing on the repository base
- **GIVEN** a task with the named base `feature/search`
- **WHEN** the merge commit is on `main` alone
- **THEN** the gate refuses, and the refusal says to push `HEAD:feature/search`

#### Scenario: Work on the named base
- **GIVEN** a task branch with no commit past its named base
- **WHEN** the agent completes with `no_change`
- **THEN** the gate passes

#### Scenario: The committed gate of a subtask
- **GIVEN** a parent whose branch has commits that `main` lacks, and a subtask
  branch with no commit of its own
- **WHEN** the agent of the subtask completes the column
- **THEN** the gate refuses

### Requirement: Base merge after the dependencies
Once every dependency finished, the daemon SHALL merge the base in effect of the
task into the branch of a task that started on its upstream branches
(`goal-and-task-lifecycle`, "Start on the upstream branches"), before the
column's agent gets its briefing.

#### Scenario: An upstream finished
- **GIVEN** a task that started on its upstream branches
- **WHEN** every upstream finishes
- **THEN** the daemon takes the base branch in
- **AND** the agent then gets its briefing

#### Scenario: A named base
- **GIVEN** a stacked subtask of a task from a goal with the named base
  `feature/search`
- **WHEN** every upstream finishes
- **THEN** the daemon merges `feature/search` into its branch, and not the base
  branch of the repository

### Requirement: Column of an operation task
The task of an operation, which has no parent, SHALL snapshot that column.

#### Scenario: An operation task
- **WHEN** an operation starts
- **THEN** its task has no parent and one snapshotted column

### Requirement: Operation names in a create
The reserved `pr-review` and `pr-babysit` workflows SHALL remain on their
operation routes, and the create of a task refuses them as a reserved name.

#### Scenario: A reserved name
- **WHEN** a user creates a task with `pr-review`
- **THEN** it is refused as a reserved name

### Requirement: No other shipped workflow
Ariadne SHALL ship no workflow but `specification` and `develop-review-land`.

#### Scenario: The catalog of a fresh daemon
- **WHEN** a fresh daemon lists its workflows
- **THEN** it lists `specification` and `develop-review-land` only

### Requirement: Last column of a shipped workflow
The last step of each shipped workflow SHALL run in the session of its first
step (see "Column with a session key"): `land` of `develop-review-land` and of
the subflow of `plan` has `session: develop`, and the last `land` of
`specification` has `session: specify`. So a task of `develop-review-land` and a
subtask of `plan` each have two agents and two sessions, and a task of
`specification` has four.

#### Scenario: A task of a shipped workflow
- **WHEN** a task of `develop-review-land` walks all its steps
- **THEN** it has two agents and two sessions, `develop` and `review`

#### Scenario: A task of specification
- **WHEN** a task of `specification` walks all its steps
- **THEN** it has four agents and four sessions: `specify`, `review-spec`,
  `plan` and `validate`
- **AND** each of its subtasks has two more, `develop` and `review`

### Requirement: Landing by the develop session
The develop session SHALL land the task in `land`, in the way of the landing of
the task (`goal-and-task-lifecycle`, "Landing of a task"): a subtask on the
branch of its parent, and a task with no parent on its base in effect.

#### Scenario: The merge column
- **GIVEN** a task of `develop-review-land` whose landing is a squash merge
- **WHEN** it enters `land`
- **THEN** the develop session lands it, with the `merge` skill

#### Scenario: A subtask
- **GIVEN** a subtask of a task on the branch `add-search-x1`
- **WHEN** it enters `land`
- **THEN** the develop session squashes it onto `add-search-x1`

### Requirement: Request kept by the develop session
Where the landing of the task is a request, the develop session SHALL keep the
request in `land` until it merges or closes.

#### Scenario: The pr column
- **GIVEN** a task of `develop-review-land` with no parent, whose landing is a
  request
- **WHEN** it enters `land`
- **THEN** the develop session keeps the request, with the `pr-babysit` skill

### Requirement: Skills of the shipped develop agent
The develop agent of a shipped workflow SHALL hold `coding` and then the skill
of the landing of its task (see "Skill of a landing step"): `merge`, or
`pr-babysit`.

#### Scenario: The develop agent of a merge workflow
- **GIVEN** a staffing that names no skills
- **WHEN** a task of `develop-review-land` whose landing is a squash merge is
  staffed
- **THEN** its develop agent holds `coding` then `merge`

#### Scenario: The develop agent of a subtask
- **GIVEN** a staffing that names no skills, in a repository whose `landing` is
  `pr`
- **WHEN** a subtask of `plan` is staffed
- **THEN** its develop agent holds `coding` then `merge`

### Requirement: The pr-babysit skill in a column
A save SHALL allow `pr-babysit` in a column: a workflow of the user can stage
it, and the daemon gives it to the agent of a landing step whose task lands by a
request (see "Skill of a landing step").

#### Scenario: A column with pr-babysit
- **WHEN** a save names `pr-babysit` in a column
- **THEN** the save succeeds

#### Scenario: The words of the skill
- **WHEN** the `pr-babysit` skill is read
- **THEN** it names no Ariadne word
- **AND** the `pr-babysit` supplement of the agent seat and of the keeper seat
  owns each rule that the skill gave up

### Requirement: Skills that a column can name
A save SHALL refuse a document whose `skills` name a skill that no row answers
to, or the skill of a reviewer pull request session (`pr-reviewer`) or of an
explainer (`explainer`): neither of them staffs a step agent. A step can name
`orchestration` only where it fans out (see "Step that can name orchestration").

#### Scenario: An unknown skill
- **WHEN** a save names a skill that does not exist
- **THEN** it is refused and names the skill

#### Scenario: A skill of another seat
- **WHEN** a save names `pr-reviewer` or `explainer`
- **THEN** it is refused and names the skill

### Requirement: Skills that a step agent can load
A step agent SHALL be able to load `pr-babysit`, and `pr-reviewer` and
`explainer` are refused (`skills-and-staffed-agents`, "Refused skills of a task
agent"). Only the agent of a fan-out step can load `orchestration` (see "Step
that can name orchestration").

#### Scenario: A refused skill
- **WHEN** a staffing names `orchestration` for the agent of a step with no
  `subflow`
- **THEN** it is refused

#### Scenario: The agent of a fan-out step
- **WHEN** a staffing names `orchestration` for the agent of the fan-out step
  `plan`
- **THEN** it is accepted

### Requirement: Failed check on no file of the task
A failed check that names no file of the task SHALL go to the requester, and
nothing lands. The requester of the agent of a subtask is its orchestrator
(`goal-and-task-lifecycle`, "Orchestrator of a subtask"), reached through
`post_to_session`. A task with no parent has no orchestrator: its agent asks the
user (`mcp-tool-surface`, "Questions of a column agent").

#### Scenario: A failure in other files
- **WHEN** a check of a subtask fails and names no file of the subtask
- **THEN** the agent posts it to the orchestrator
- **AND** nothing lands

#### Scenario: A task with no parent
- **WHEN** a check of a task with no parent fails and names no file of the task
- **THEN** the agent asks the user, and nothing lands

### Requirement: Failure that the change did not cause
Any other failure, such as of the base, a flaky test or the forge, SHALL be
fixed by nobody here: the agent of a subtask posts it to the orchestrator once
through `post_to_session`, the agent of a task with no parent asks the user
once, and a keeper asks the user once (`babysitting-a-request-by-hand`).

#### Scenario: A flaky test
- **WHEN** a check of a subtask fails for a cause that is not the change
- **THEN** the agent posts it one time and fixes nothing

### Requirement: Runnable task with an unstaffed column
A task that the scheduler finds runnable with a column unstaffed all the same,
one that an earlier release stored so, SHALL fail before it starts, naming the
column, and spends no launch.

#### Scenario: Such a task
- **WHEN** the scheduler finds it runnable
- **THEN** it fails and names the column, with no launch

### Requirement: Session column counts as staffed
A column with `session:` SHALL NOT count as unstaffed, so a create, an edit, a
retry and the scheduler accept the task without an agent for it.

#### Scenario: A task with no agent for merge
- **WHEN** a task of `develop-review-land` is created with no agent for `land`
- **THEN** the absent agent is no problem

### Requirement: Step of a session with no agent
A PR session, which carries no staffed agent, SHALL report no `step`. The
session of an orchestrator is the session of the agent of a fan-out step, and it
reports that step.

#### Scenario: An orchestrator session
- **WHEN** a client reads the session of the agent of the fan-out step `plan`
- **THEN** its `step` is `plan`

#### Scenario: A PR session
- **WHEN** a client reads a review session of a pull request
- **THEN** it has no `step`

### Requirement: Workflow in the orchestrator briefing
The briefing of the agent of a fan-out step SHALL name the workflow of its
subtasks (`goal-and-task-lifecycle`, "Steps of a subtask") and one line per step
of the subflow: its id, title, skills, capability band and gate
(`planning-a-goal`, "Content of the orchestrator briefing").

#### Scenario: A briefing
- **WHEN** the agent of `plan` of a task on `specification` is briefed
- **THEN** it reads the workflow name `specification/plan` and one line for each
  of `develop`, `review` and `land`

### Requirement: Base that moved
Where no failed check applies, the base has moved, and the agent SHALL start
again from the fetch. The signs are a push rejected as not a fast-forward, a
`git diff --stat` that lists a file the task did not touch, or a fast-forward
that fails because the base has a commit that the squash lacks. A fast-forward
that a file of the checkout blocks is no such sign (see "Blocked fast-forward of
a landing").

#### Scenario: A rejected push
- **WHEN** a push is rejected as not a fast-forward
- **THEN** the agent starts again from the fetch

#### Scenario: A blocked fast-forward
- **WHEN** a fast-forward changes nothing because an uncommitted file of the
  checkout blocks it
- **THEN** the agent does not start again from the fetch

### Requirement: Staffing of an incomplete draft
An incomplete draft MAY receive staffing before authorization
(`goal-and-task-lifecycle`, "Remote worker draft"), and SHALL NOT be required to
have it when the draft is made. The draft of a create has its staffing whole,
because the source refuses a create that leaves a step unstaffed (see "Staffing
of a task").

#### Scenario: A draft with no staffing
- **WHEN** staffing comes to a draft before its authorization
- **THEN** it is no error

### Requirement: Base of a remote branch
Remote branches SHALL start at the fetched remote base, which for a subtask is
the branch of its parent (`goal-and-task-lifecycle`, "Base of a linked task
branch").

#### Scenario: A new remote task
- **WHEN** the worker creates the branch
- **THEN** it starts at the fetched remote base

#### Scenario: A remote subtask
- **GIVEN** a subtask whose parent is on `add-search-x1` on the source
- **WHEN** the worker creates its branch
- **THEN** it starts at the fetched `add-search-x1`

### Requirement: Saved columns of a worker task
A remote worker task SHALL save its source workflow name and each step that the
draft carries, with its gates, its members and its subflow (`hosts`, "Content of
a worker draft").

#### Scenario: A far task
- **WHEN** a worker accepts a remote task
- **THEN** the task has the workflow name and its own columns, with their
  `session:` keys

#### Scenario: A task with a subflow
- **WHEN** a worker accepts a task on `specification`
- **THEN** the task has the subflow of `plan`, and a subtask that is created
  there gets those steps

### Requirement: Catalog edits and worker tasks
An edit of the local workflow catalog SHALL NOT replace the columns of a remote
worker task, or the steps of its subflow.

#### Scenario: A local edit
- **WHEN** the worker edits the workflow of the same name
- **THEN** the columns of the task stay

#### Scenario: A subtask after a local edit
- **GIVEN** a remote task on `specification`
- **WHEN** the worker edits `specification`, and then a subtask of the task is
  created there
- **THEN** the subtask has the steps that the draft carried

### Requirement: Parse route
`POST /v1/workflows/parse` SHALL parse a document without saving it anywhere:
200 with its name, description and steps, or 400 `workflow_invalid` with
`details.line` and the message.

#### Scenario: A good document
- **WHEN** a client sends a good document
- **THEN** the daemon answers 200 with its name, description and steps

#### Scenario: A bad document
- **WHEN** a client sends a bad document
- **THEN** the daemon answers 400 `workflow_invalid` with the line

#### Scenario: A bad session key
- **WHEN** a client sends a document with a bad `session:` key
- **THEN** the refusal names its line

### Requirement: Workflow routes
The daemon SHALL expose the catalog at `/v1/workflows`, mirroring the skill
routes (`skills-and-staffed-agents`) and their error codes.

#### Scenario: A round trip
- **WHEN** a client uses every route of the catalog that has a skill counterpart
- **THEN** each one answers as that skill route does

#### Scenario: The OpenAPI document
- **WHEN** a client reads the OpenAPI document
- **THEN** it has both step routes, their responses and every workflow field
- **AND** `WorkflowStepDto.ranks` is an array of `ModelRank`,
  `WorkflowStepDto.gates` is an array, and there is no `rank` field and no
  `gate` field
- **AND** `WorkflowDto` and `WorkflowStepDto` have no field for a landing, and the
  document has no field for an author, a reviewer or a pick

### Requirement: Optional step of an agent
`agents[].step` SHALL be optional in the request, because a task with no workflow
from an earlier release has no step. A create, and an edit of a task with a
workflow, refuse an agent that names no step.

#### Scenario: An agent with no step on a workflow task
- **WHEN** a create has an agent with no step
- **THEN** it is refused

## REMOVED Requirements

### Requirement: First line of a workflow document
**Reason**: A workflow document is YAML. The text form of the release before
goes.
**Migration**: See "Form of a workflow document". The upgrade converts each
stored document (see "Conversion of a stored document").

### Requirement: Column line
**Reason**: A workflow document is YAML. The text form of the release before
goes.
**Migration**: See "Step entry": the `id` and `title` keys of an entry of
`steps` take the place of `<id>[<Title>]`.

### Requirement: Lines of a column
**Reason**: YAML nests the keys of a step under its entry, so no rule about the
lines between two column lines is necessary.
**Migration**: See "Step entry".

### Requirement: Description lines
**Reason**: A workflow document is YAML. The text form of the release before
goes. A description is the value of a key, and no line without a key exists.
**Migration**: See "Description key". The upgrade puts the joined description
lines of each column in that key (see "Columns of a converted document").

### Requirement: Blank lines
**Reason**: YAML says what a blank line means.
**Migration**: See "Form of a workflow document".

### Requirement: Indentation
**Reason**: YAML gives indentation a meaning: it nests the keys of a step and
the members of a parallel step.
**Migration**: See "Form of a workflow document". The upgrade writes each stored
document with the indentation that YAML needs (see "Conversion of a stored
document").

### Requirement: Snapshot of the columns
**Reason**: A task saves the steps, and no goal does. The steps have more values
than the columns had.
**Migration**: See "Saved steps of a task".

### Requirement: Delete of a workflow in use
**Reason**: No goal names a workflow. A repository and an include of another
workflow now do, and a task does not.
**Migration**: See "Workflow in use at a delete".

### Requirement: Ranks of a goal column
**Reason**: A task saves the steps, and no goal does.
**Migration**: See "Ranks of a saved step".

### Requirement: Workflow of a goal-less task
**Reason**: Each task has a workflow, and a create that names none takes the
default of the repository.
**Migration**: See "Workflow of a task".

### Requirement: Walk of a goal-less task
**Reason**: There is one kind of task, and each one walks its saved steps.
**Migration**: See "Walk of a task".

### Requirement: Worktree of a goal-less task
**Reason**: The path of a task with no parent is the same. The path of a subtask
is now stated too.
**Migration**: See "Worktree path of a task".

### Requirement: Reserved operation names
**Reason**: No goal names a workflow. An include of a document can now name one,
and is refused too.
**Migration**: See "Reserved names of the operations".

### Requirement: Workflow of a goal
**Reason**: The store holds no goal. A task with no parent takes its workflow in
the same way.
**Migration**: See "Workflow of a task". The upgrade makes a task from each goal
(`goal-and-task-lifecycle`, "Goal at the upgrade").

### Requirement: Catalog edits and goal-less tasks
**Reason**: "Catalog edits after a snapshot" now states this for each task.
**Migration**: See "Catalog edits after a snapshot".

### Requirement: Workflow of a goal task
**Reason**: A task of a goal is a subtask, and a subtask takes the subflow of
its fan-out step.
**Migration**: See `goal-and-task-lifecycle`, "Steps of a subtask", and, for a
task of a goal from before, "Task of a goal at the upgrade".

### Requirement: Rules of a goal task
**Reason**: There is one kind of task. Each rule of this capability applies to a
task with a parent and to a task with none.
**Migration**: A task of a goal from before runs to its end on its saved columns
(`goal-and-task-lifecycle`, "Task of a goal at the upgrade").

### Requirement: Workflow of a goal row
**Reason**: The store holds no goal.
**Migration**: Each task saves its steps and the name of its workflow (see
"Saved steps of a task", "Workflow of a task").

### Requirement: Default workflow of a repository
**Reason**: `repositories-branches-and-worktrees` states the default workflow of
a repository. Two capabilities stated it.
**Migration**: See `repositories-branches-and-worktrees`, "Default workflow of a
new repository" and "Default workflow at the upgrade". The default is now
`specification`.

### Requirement: Change of a repository default
**Reason**: `repositories-branches-and-worktrees` states it. Two capabilities
stated it.
**Migration**: See `repositories-branches-and-worktrees`, "Change of the default
workflow".

### Requirement: Unstaffed column in an active goal
**Reason**: "Staffing of a task" now states this for each task.
**Migration**: See "Staffing of a task".

### Requirement: The develop-review-merge workflow
**Reason**: Ariadne ships `develop-review-land` in its place. The `landing` of
the repository holds the choice between a squash merge and a request.
**Migration**: See "The develop-review-land workflow". The upgrade takes the old
workflow out of the catalog (see "Removed workflows at the upgrade"), and a task
on its columns ends on them (see "Work on a removed workflow").

### Requirement: The develop-review-pr workflow
**Reason**: Ariadne ships `develop-review-land` in its place. The `landing` of
the repository holds the choice between a squash merge and a request.
**Migration**: See "The develop-review-land workflow". A repository whose
default was `develop-review-pr` has the `landing` `pr`
(`repositories-branches-and-worktrees`, "Options at the upgrade").

### Requirement: Task of a goal in planning
**Reason**: No goal and no plan document exist. A subtask is created only for a
fan-out step of its parent, and its staffing is checked at that creation.
**Migration**: See "Staffing of a task", and `goal-and-task-lifecycle`,
"Creation of a subtask".

### Requirement: Earlier task with unstaffed columns
**Reason**: No goal in planning holds a task, and no plan is approved. The
upgrade cancels a goal in planning.
**Migration**: See `goal-and-task-lifecycle`, "Goal in planning at the upgrade".
A runnable task with an unstaffed column still fails before it starts (see
"Runnable task with an unstaffed column").

### Requirement: Staffing of a worker task
**Reason**: The store holds no goal: its scenario named one.
**Migration**: See "Staffing of a linked task".

### Requirement: Snapshot in the goal DTO
**Reason**: No goal holds a snapshot. Each task has its saved steps.

**Migration**: See "Saved steps in a task read".

### Requirement: Workflow fields of a goal-less task
**Reason**: No goal exists, so one rule covers each task.

**Migration**: See "Saved steps in a task read".

### Requirement: Workflow fields of a goal task
**Reason**: No goal exists. A subtask has its own saved steps, and its read
gives them.

**Migration**: See "Saved steps in a task read".

### Requirement: Goal usage split
**Reason**: No goal exists. The agents of a task split its usage, and the
orchestrator is one of them.

**Migration**: See `http-api-event-stream-and-usage`, "Usage of a task with its
subtasks".
