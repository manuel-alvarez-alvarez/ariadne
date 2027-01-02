# Spec Delta

## ADDED Requirements

### Requirement: Dropped row that an unfinished task loads
A dropped row that an agent of a task not yet `finished` or `cancelled` still
loads SHALL stay a built-in, so that the task still reads as the skills that it
runs on. It has no text behind it and reads as empty.

#### Scenario: An unfinished task
- **WHEN** an agent of an `in_progress` task loads a dropped skill
- **THEN** the row stays and reads as empty

#### Scenario: An old staffing on pull-request
- **WHEN** a database of an earlier release staffs an agent on `pull-request`
- **THEN** the row stays and reads as empty

### Requirement: Staffing of an ended task on a dropped skill
The same open SHALL take out the staffing of a `finished` or a `cancelled` task
on a dropped skill, since nothing staffs from that task again (see "Delete of a
skill that a task names"). The row goes on the first open after the last task
that names it ends.

#### Scenario: A skill that only an ended task names
- **WHEN** the database is opened after the task ended
- **THEN** the staffing and the row go, and the task keeps its other skills

### Requirement: Delete of a skill that a task names
A skill that a staffed agent still loads, or that the saved steps of a task name
(`workflows`, "Saved steps of a task"), SHALL NOT be deleted while that task is
not yet `finished` or `cancelled`. Once the task ends, a skill that only such a
task names is free to delete.

#### Scenario: A loaded skill
- **GIVEN** an agent of an unfinished task loads a skill
- **WHEN** a client deletes the skill
- **THEN** it is refused

#### Scenario: A skill in the subflow of a waiting task
- **GIVEN** a task that waits for its subtasks, whose saved subflow names a
  skill of the user's own
- **WHEN** a client deletes the skill
- **THEN** it is refused

#### Scenario: A task ends
- **GIVEN** a skill of the user's own that only one task's agent and saved steps
  name
- **WHEN** that task ends
- **THEN** the skill can be deleted

### Requirement: Question rules of spec-writing
`spec-writing` SHALL hold the rules for the questions to the user: it asks every
open point, one question at a time, and only where the answer changes what is
built. It asks nothing that a stage settles, nothing that a later stage decides,
and no question of agreement. It is done when no point is open.

#### Scenario: Each open point
- **WHEN** a reader checks `spec-writing`
- **THEN** it says to ask every open point, one question at a time, and only
  where the answer changes what gets built

#### Scenario: What a stage settles
- **WHEN** a reader checks `spec-writing`
- **THEN** it says to ask nothing that a stage settles, such as review or
  landing, and that the stages in the instructions are settled

#### Scenario: What a later stage decides
- **WHEN** a reader checks `spec-writing`
- **THEN** it says to ask no question about the tasks, the models, the tracer
  size or the dependencies

#### Scenario: No agreement question
- **WHEN** a reader checks `spec-writing`
- **THEN** it says to ask no approval question, and to commit and pass the work
  when no point is open

### Requirement: Form of a question in spec-writing
`spec-writing` SHALL say how to ask: with the question tool and not in turn
text, one question in each call, and the next one after the answer, which is the
tool result and is read in the same turn. Each question has five parts in order:
a title with its position, the context, two or more options with their
consequences, a recommendation with one reason, and one direct question.

#### Scenario: The tool
- **WHEN** a reader checks `spec-writing`
- **THEN** it says to ask with the question tool, one question in each call, and
  to go on in the same turn after the answer
- **AND** it says to put no second question in the context or in the options

#### Scenario: The five parts
- **WHEN** a reader checks `spec-writing`
- **THEN** it names the title with the position, such as "Question 2 of 3:
  <topic>", the context in the terms of the user, the options, the
  recommendation and the direct question that a "yes" accepts

#### Scenario: The recommended option
- **WHEN** a reader checks `spec-writing`
- **THEN** it puts the recommended option first, ends its label with
  "(Recommended)" and gives the reason in its description

#### Scenario: A turn while a question is open
- **WHEN** a reader checks `spec-writing`
- **THEN** it says to handle the cause of the turn, and then to ask the same
  question again

### Requirement: Question rules that left orchestration
Each rule for a question to the user that `orchestration` held SHALL be in
`spec-writing`, its excuses included, and `orchestration` holds none of them. It
keeps one rule: a task that is a conversation with the user holds one open
question, and such tasks are chained with dependencies.

#### Scenario: The orchestration skill
- **WHEN** a reader checks `orchestration`
- **THEN** it has no step that questions the user about the task, and no form of
  a question

#### Scenario: The excuses
- **WHEN** a reader checks the "Do not tell yourself" section of `spec-writing`
- **THEN** it answers "The task is clear enough" and "Two short questions fit in
  one call" with the rule to ask, one question at a time
- **AND** it answers the two excuses about an agreement with the rule that the
  user approves after the review

#### Scenario: The chain rule
- **WHEN** a reader checks `orchestration`
- **THEN** it still says that a task that is a conversation with the user holds
  one open question

### Requirement: Work list of spec-writing
`spec-writing` SHALL write a work list with the specification, in the form of
the specification tool: items in the order of their dependencies, each small
enough for one session, and each with the test or the command that proves it.

#### Scenario: A work list
- **WHEN** an agent follows `spec-writing`
- **THEN** the specification has a work list, and each item names its proof

#### Scenario: A requirement with no item
- **WHEN** a reader compares the requirements with the work list
- **THEN** each requirement is built by one item or more

### Requirement: Return in spec-writing
`spec-writing` SHALL have a rule for a return: keep the agreed text and each
edit of the user, repair only what the return names, ask a point that the return
opens in the same way as each other question, add one commit, and list each
change with its reason in the report (`planning-a-goal`, "Return of a
specification").

#### Scenario: The rule for a return
- **WHEN** a reader checks `spec-writing`
- **THEN** it holds that rule

### Requirement: Steps of orchestration
`orchestration` SHALL have these steps, in plain words: read the task and its
specification, split the work list into tasks, write each ticket, staff each
task, pass the work so that the tasks start, and attend the tasks until each one
ends. It names no plan document, no plan mode and no approval of a plan.

#### Scenario: The steps
- **WHEN** a reader checks `orchestration`
- **THEN** it has those steps in that order

#### Scenario: No plan document
- **WHEN** a reader checks `orchestration`
- **THEN** it names no plan document and no plan mode, and no step waits for an
  approval

#### Scenario: What stays
- **WHEN** a reader compares `orchestration` with the release before
- **THEN** the rules for a unit of work, a ticket, a dependency, the staffing
  and a failed task are still there

### Requirement: Questions in orchestration
`orchestration` SHALL say to ask the user only when a task cannot go on without
an answer of the user, and to return the work where the specification is wrong
or cannot be built (`planning-a-goal`, "Question of the orchestrator",
"Specification that cannot be built").

#### Scenario: The rule
- **WHEN** a reader checks `orchestration`
- **THEN** it says to ask the user only when a task cannot go on
- **AND** it says to return the work, and not to decide, where the specification
  is wrong

### Requirement: Scope of spec-review
Ariadne SHALL ship the skill `spec-review`, for the step `review-spec`. It
judges a committed specification before its code exists, against the task and
the repository rules: each requirement for ambiguity and testability, the whole
for duplication and scope, and the work list for a requirement that no item
builds.

#### Scenario: The shipped skill
- **WHEN** a fresh daemon lists its skills
- **THEN** `spec-review` is there, in the review scope

#### Scenario: A requirement that no test can check
- **WHEN** an agent follows `spec-review` on such a requirement
- **THEN** it is a must-fix finding

#### Scenario: A requirement with no item
- **WHEN** no item of the work list builds a requirement
- **THEN** it is a must-fix finding

### Requirement: Verdict of spec-review
`spec-review` SHALL end its stage with one verdict, by the shared rules of a
review (see "Verdict first", "Content of a must-fix finding", "No file edit in a
review"). It runs the validation of the specification tool. It returns the work
with each change to make on a must-fix finding, and passes it otherwise.

#### Scenario: A must-fix finding
- **WHEN** a review of a specification has a must-fix finding
- **THEN** it returns the work, with each change to make

#### Scenario: A refusal of the tool
- **WHEN** the specification tool refuses the specification
- **THEN** the refusal is a must-fix finding

#### Scenario: No finding
- **WHEN** a review of a specification has no must-fix finding
- **THEN** it passes the work, and it asks no approval: the stage after it is
  the user's

### Requirement: Scope of validation
Ariadne SHALL ship the skill `validation`, for the step `validate`. It runs the
full checks of the repository on the branch, and it judges each requirement of
the specification against the code and its tests. Its report has one pass or
fail line for each requirement. It changes no code, no test and no requirement.

#### Scenario: The shipped skill
- **WHEN** a fresh daemon lists its skills
- **THEN** `validation` is there, in the review scope

#### Scenario: The full checks
- **WHEN** an agent follows `validation`
- **THEN** it runs every check that the repository names for a landing, and not
  only the checks of the changed files

#### Scenario: A verdict for each requirement
- **WHEN** an agent follows `validation` on a specification of four requirements
- **THEN** the report has four lines, each with the proof that it read or ran

### Requirement: Return and close in validation
`validation` SHALL return the work where a check fails, a requirement does not
hold or an item of the work list is open, with one line for each defect. After a
pass of each one, it closes the specification with its tool, commits once, and
passes the work. It does not close a specification that is closed already.

#### Scenario: A failed check
- **WHEN** a check fails
- **THEN** the skill returns the work, and it closes nothing

#### Scenario: An open item
- **WHEN** the work list has an open item
- **THEN** the skill returns the work and names the item

#### Scenario: A pass
- **WHEN** each check passes and each requirement holds
- **THEN** the skill closes the specification, commits the result and passes the
  work

### Requirement: Supplements of spec-review and validation
The `agent` seat's supplement of `spec-review` and of `validation` SHALL map the
return to `fail_step` and the pass to `complete_step`, as the supplement of
`code-review` does, and the two skills name no step call.

#### Scenario: The two supplements
- **WHEN** a reader checks the supplements of `spec-review` and of `validation`
- **THEN** each holds the two step calls

#### Scenario: The two skills
- **WHEN** a reader checks `spec-review` and `validation`
- **THEN** neither names a step call or an Ariadne word

### Requirement: Specification in coding
Where the ticket names a specification, `coding` SHALL read it, build the items
of the work list that the ticket names, and mark each finished item in the work
list in its commit. It changes no requirement of that specification: where one
is wrong, it sends the defect to the requester.

#### Scenario: The items of a ticket
- **GIVEN** a ticket that names two items of a work list
- **WHEN** an agent follows `coding`
- **THEN** its commit has the code, the tests and the two items marked as done

#### Scenario: A wrong requirement
- **WHEN** the agent finds that a requirement of the specification cannot be
  built
- **THEN** it sends the defect to the requester, and it changes no requirement

#### Scenario: A ticket with no specification
- **WHEN** the ticket names no specification
- **THEN** `coding` works as before, and it changes the pages that its code
  binds

### Requirement: Specification in code-review
Where the ticket names a specification, `code-review` SHALL judge the change
against its requirements too. A change of a requirement of that specification,
and a named item of the work list that is not marked as done, are must-fix
findings.

#### Scenario: A change against a requirement
- **WHEN** the diff does what a requirement of the named specification forbids
- **THEN** it is a must-fix finding

#### Scenario: A changed requirement
- **WHEN** the diff of a subtask changes a requirement of the approved
  specification
- **THEN** it is a must-fix finding

#### Scenario: A ticket with no specification
- **WHEN** the ticket names no specification
- **THEN** `code-review` judges against the ticket and the repository rules, as
  before

### Requirement: Blocked fast-forward in merge
`merge` SHALL have a rule for a fast-forward that a file of the checkout of the
base blocks: it sends the blocking paths to the requester, lands nothing more,
changes no file there, and fast-forwards again after an update says that the
paths are clear (`workflows`, "Blocked fast-forward of a landing"). "Names" in
`merge` SHALL say that the base of a subtask is the branch of its parent, and that
its checkout is the one that holds that branch. Each other step and rule of `merge`
stays as it is.

#### Scenario: The rule
- **WHEN** a reader checks the failure rules of `merge`
- **THEN** a blocked fast-forward goes to the requester, and it is not a moved
  base

#### Scenario: The checkout of a parent
- **WHEN** a reader checks "Names" in `merge`
- **THEN** it says that for a subtask the base is the branch of its parent, and
  that the checkout is the one that holds that branch

#### Scenario: The steps
- **WHEN** a reader compares `merge` with the release before
- **THEN** its steps are the same

### Requirement: Request of a parent in pr-babysit
`pr-babysit` SHALL keep the request of a task with subtasks as it keeps each
other request: the head is the branch of the task, which holds the specification
and the squash of each subtask. Its steps stay as they are. No subtask of a
shipped workflow holds `pr-babysit`: a subtask lands by a squash merge
(`goal-and-task-lifecycle`, "Landing of a task").

#### Scenario: The last landing of a task on specification
- **GIVEN** a task on `specification` whose landing is a request
- **WHEN** the session of `specify` follows `pr-babysit` in `land`
- **THEN** it opens one request for the whole branch of the task

#### Scenario: A subtask in a repository on pr
- **GIVEN** a repository whose `landing` is `pr`
- **WHEN** a subtask of `plan` is staffed
- **THEN** its develop agent holds `merge`, and not `pr-babysit`

### Requirement: Skills that the flow does not change
The flow of `specification` SHALL change no text of `architecture-review`,
`conflict-resolution`, `documentation`, `research`, `explainer` and
`pr-reviewer`.

#### Scenario: The six skills
- **WHEN** a reader compares the six shipped documents with the release before
- **THEN** each is the same text

## MODIFIED Requirements

### Requirement: The five seats
There SHALL be five seats:

```
orchestrator  belongs to one fan-out step of one task (see workflows, "Forms of
              a step")
agent         belongs to one other column of one task
reviewer      belongs to a pull request (see reviewing-a-request, "Session of a
              review task")
keeper        belongs to a request of the user's own that was asked for by
              hand (see babysitting-a-request-by-hand)
explainer     belongs to one explanation of a change and holds the skill
              `explainer` (see explanations)
```

#### Scenario: The seat of a session
- **WHEN** the daemon starts a session
- **THEN** its seat is one of the five

#### Scenario: The agent of a fan-out step
- **WHEN** the daemon starts the session of the agent of the fan-out step `plan`
- **THEN** its seat is `orchestrator`

### Requirement: One agent for each column
A task SHALL have one agent per column of its workflow (`workflows`), and none
for a column with `session:`.

#### Scenario: A column with a session
- **WHEN** a task of `develop-review-land` is staffed
- **THEN** it has agents for `develop` and `review` only

### Requirement: Last column of the develop agent
In a shipped workflow, the develop agent SHALL also work the last column,
`land`, in its own session (`workflows`, "Column with a session key"). In
`specification`, the agent of `specify` works the last `land` of the task in the
same way.

#### Scenario: The merge column
- **WHEN** a task of a shipped workflow enters its last column
- **THEN** the agent of its first column works it in its own session

### Requirement: Review and landing questions
No agent SHALL ask the user whether a task is reviewed or how it lands, since
the workflow and the repository say both (`planning-a-goal`).

#### Scenario: A plan in the making
- **WHEN** the orchestrator plans a task
- **THEN** it asks no reviewer question
- **AND** it staffs one agent per column

### Requirement: Shipped skill catalog
Ariadne SHALL ship a catalog of fifteen skills, in six scopes:

```
orchestrate    orchestration, the playbook of the agent of a fan-out step
produce        spec-writing, coding, documentation, research
review         code-review, architecture-review, pr-reviewer, spec-review,
               validation
explain        explainer, which the daemon loads for each explanation of a
               change (see explanations)
operate        conflict-resolution, merge, pr-babysit
specification  openspec, the skill of a specification tool, which the daemon
               adds (see specification-tools)
```

#### Scenario: A fresh database
- **WHEN** a fresh database is opened
- **THEN** it holds every shipped skill, each on its own text

#### Scenario: The shipped workflows
- **WHEN** each shipped workflow is read
- **THEN** it stages shipped skills only

#### Scenario: An older database
- **WHEN** a database of the release before is opened
- **THEN** it holds `spec-review`, `validation` and `openspec` too, each on its
  shipped text

### Requirement: Merged review and refactoring skills
`refactoring` SHALL be merged into `coding`, and `performance-review` into
`code-review`. `spec-review` was merged into `code-review` too: it is a shipped
skill of its own again, for the review of a specification before its code exists
(see "Scope of spec-review"), and `code-review` keeps its lens for a
specification in a diff (see "Spec change lens").

```
By the staffing counts from the user's database over 98 goals: all 7 staffings
of `refactoring` sat beside `coding`, all 8 of `spec-review` beside
`code-review`, and all 7 of `performance-review` beside `code-review`.
```

#### Scenario: The merged skills
- **WHEN** a fresh daemon lists its skills
- **THEN** `refactoring` and `performance-review` are not there, and
  `spec-review` is

### Requirement: Dropped row on the shipped text
A dropped row still on the shipped text, which holds nothing of anybody's, SHALL
go, unless an unfinished task loads it (see "Dropped row that an unfinished task
loads").

#### Scenario: An untouched row
- **GIVEN** no unfinished task loads the dropped built-in
- **WHEN** it has no document of a user
- **THEN** the row is deleted

### Requirement: Skill that a workflow column names
A workflow's own column that names a skill SHALL keep blocking its delete: it
has no task that can end.

#### Scenario: A skill in a workflow
- **WHEN** a client deletes a skill that a workflow column names
- **THEN** it is refused

### Requirement: Stages of pr-babysit
`pr-babysit` SHALL be held by the agent of a landing step whose task lands by a
request (`workflows`, "Skill of a landing step"), and by the agent of a column
that names it. The daemon also loads it for a keeper session on a request asked
for by hand, where the fixed `babysit` column stages it too
(`babysitting-a-request-by-hand`).

#### Scenario: The pr column
- **GIVEN** a task with no parent whose landing is a request
- **WHEN** it enters `land`
- **THEN** its agent indexes `pr-babysit`

### Requirement: Refused skills of a task agent
The store SHALL refuse an agent of a task staffed on `explainer`, on
`orchestration` unless it is the agent of a fan-out step (`workflows`, "Step
that can name orchestration"), and on `pr-reviewer` unless the agent belongs to
the task of a review operation (`reviewing-a-request`).

#### Scenario: A new staffing
- **WHEN** a staffing names `orchestration` for the agent of a step with no
  `subflow`
- **THEN** it is refused

#### Scenario: A later edit
- **WHEN** an edit adds `explainer` to a task agent
- **THEN** it is refused

#### Scenario: The agent of a fan-out step
- **WHEN** a staffing names `orchestration` for the agent of the fan-out step
  `plan`
- **THEN** it is accepted

### Requirement: Load of the orchestrator skill
The launcher SHALL load the skills of an orchestrator session from the store as
it loads those of each other step agent: the skills that the agent is staffed
on, indexed and reached through the run directory's link
(`prompts-and-simplified-technical-english`, `agent-launch`). On the shipped
`plan` step, that is `orchestration`.

#### Scenario: An orchestrator session
- **WHEN** the session of the agent of `plan` starts
- **THEN** it indexes `orchestration` and holds its document in the run
  directory

### Requirement: Seat rules that a skill does not repeat
A skill document SHALL obey the rules that the seat texts state and repeat none
of them, since the `agent` and `orchestrator` seat texts own those words alone
(`prompts-and-simplified-technical-english`, "Owner of the worktree rule"). No
column skill says to work in the task's worktree, and `orchestration` does not
say to write no code.

#### Scenario: A column skill
- **WHEN** a reader checks a column skill
- **THEN** it does not say to work in the worktree

### Requirement: No tool in the orchestration skill
`orchestration` SHALL name no tool: the call of each of its steps, `create_task`
among them, and the model rules are the orchestrator seat's `orchestration`
supplement alone (`planning-a-goal`, "Steps of the supplement", "Model rules of
the supplement").

#### Scenario: The playbook
- **WHEN** a reader checks `orchestration`
- **THEN** it names no tool
- **AND** the supplement holds the call of each step in order

### Requirement: Scope of spec-writing
`spec-writing` SHALL write the specification that later tasks build against,
before its code exists: it questions the user, writes the requirements and the
work list, and commits them.

#### Scenario: A spec before code
- **WHEN** a task needs a spec before its code
- **THEN** `spec-writing` writes it

### Requirement: Spec format of the repository
`spec-writing` SHALL read the repository's spec rules and the specifications
already there first, and write in the format of the specification tool of the
repository, which the skill of that tool gives (`specification-tools`, "Skill of
a specification tool"). Where the two skills differ on a format or a command,
the skill of the tool wins.

#### Scenario: A repository with a format
- **WHEN** the agent starts a spec
- **THEN** it reads the format first

#### Scenario: A repository on openspec
- **GIVEN** a repository whose `specification` is `openspec`
- **WHEN** an agent follows `spec-writing`
- **THEN** the specification is an OpenSpec change, as the `openspec` skill says

### Requirement: Open questions of spec-writing
`spec-writing` SHALL ask the user each open question itself, with options and a
pick (see "Question rules of spec-writing", "Form of a question in
spec-writing"). It sends no list of questions to a requester.

#### Scenario: Two open points
- **WHEN** the agent has two open questions
- **THEN** it asks the user two questions, one after the other, each with
  options and a pick

### Requirement: Tests in a spec
`spec-writing` SHALL give every requirement a case that a test can check, and
name the test or the command that proves each item of the work list. An item
whose test does not exist yet stays open in the work list.

#### Scenario: An unbuilt test
- **WHEN** an item cites a test that does not exist
- **THEN** the item is open in the work list

### Requirement: Commit of a spec
`spec-writing` SHALL commit the spec once when no point is open, and ask no
agreement first: the review and the approval of the user come after
(`planning-a-goal`, "Approval of the specification"). On a return, it adds one
commit.

#### Scenario: Agreement
- **WHEN** no point is open and the spec is written
- **THEN** the agent makes one commit, and asks nobody to agree to it

### Requirement: Review session
A review session (`reviewing-a-request`) SHALL be the session of the one agent
of the task of a review operation, which has no parent.

#### Scenario: A review of a request
- **WHEN** a review operation starts
- **THEN** one session runs for its one agent

### Requirement: No native link for an empty skill
A skill with no document, shipped or written, or one of blank space only, SHALL
get no native link, and one already there is cleared like a link for a name that
the store no longer has. A dropped skill that an old staffing still names (see
"Dropped row that an unfinished task loads") keeps its shared folder for the run
directory of its task, but a native tool would offer it as an empty skill.

#### Scenario: A dropped skill
- **GIVEN** a dropped skill that an old staffing names
- **WHEN** a sync runs
- **THEN** its shared folder stays and no native directory links it, also where
  a link was there before

## REMOVED Requirements

### Requirement: Dropped row that an open goal loads
**Reason**: The rule stays, under a title and with scenarios that name no goal.
**Migration**: See "Dropped row that an unfinished task loads".

### Requirement: Staffing of an ended goal on a dropped skill
**Reason**: The rule stays, under a title that names no goal: an ended task
takes the place of the ended goal.
**Migration**: See "Staffing of an ended task on a dropped skill".

### Requirement: Delete of a skill in use
**Reason**: The rule stays, with scenarios that name no goal: the saved steps of
an unfinished task take the place of the snapshot of a goal.
**Migration**: See "Delete of a skill that a task names".
