# Spec Delta

## RENAMED Requirements

- FROM: `### Requirement: Title instruction for a named goal`
- TO: `### Requirement: Title instruction for a named task`

## ADDED Requirements

### Requirement: Agents of the specification workflow
A task on `specification` SHALL have four agents. The agent of `specify` has the
`agent` seat, and its session also works the last `land`. The agents of
`review-spec` and of `validate` have the `agent` seat. The agent of `plan` has
the `orchestrator` seat, as the agent of each fan-out step has, and it is the
orchestrator of each requirement of this capability.

#### Scenario: The seats of a task
- **WHEN** a task on `specification` walks all its steps
- **THEN** the sessions of `specify`, `review-spec` and `validate` have the
  `agent` seat, and the session of `plan` has the `orchestrator` seat

#### Scenario: A fan-out step of another workflow
- **GIVEN** a workflow of the user with the fan-out step `split`
- **WHEN** a task on it enters `split`
- **THEN** the agent of `split` has the `orchestrator` seat

#### Scenario: The agent of specify
- **WHEN** the agent of `specify` lists its tools
- **THEN** it has the tools of the `agent` seat, and no `create_task`

### Requirement: Specification by the agent of specify
The agent of `specify` SHALL question the user until no point of the task is
open (see "Questions until nothing is open"). It then writes the specification
of the task with the specification tool of the repository
(`specification-tools`, "Specification tool of a repository"), with its
requirements and its work list, and commits it on the branch of the task.

#### Scenario: A task with open points
- **GIVEN** a task on `specify` with two open points
- **WHEN** its agent works the step
- **THEN** it asks the two points, one in each call of the question tool
- **AND** it then commits the specification and calls `complete_step`

#### Scenario: A task with no open point
- **WHEN** the agent of `specify` finds no open point in the task
- **THEN** it asks nothing and writes the specification

#### Scenario: No agreement question
- **WHEN** the specification is committed
- **THEN** the agent passes the work and asks the user no question about the
  approval

### Requirement: Last landing by the agent of specify
The session of the agent of `specify` SHALL work the last `land` step. It lands
the branch of the task on its base in effect as the landing of the task says: by
one squashed commit, or by a request that it keeps until it merges (`workflows`,
"The last land step", "Skill of a landing step"). It changes no requirement at
that step. A failure there moves the task to `validate`.

#### Scenario: A squash merge
- **GIVEN** a task on `specification` whose landing is a squash merge, with
  three landed subtasks
- **WHEN** the session of `specify` completes `land`
- **THEN** the base in effect has one commit with the specification and the work
  of the three subtasks, and the task is `finished`

#### Scenario: A request
- **GIVEN** a task on `specification` whose landing is a request
- **WHEN** the task enters `land`
- **THEN** the session of `specify` opens one request from the branch of the
  task into its base in effect, and keeps it until it merges

#### Scenario: A failed check at the landing
- **WHEN** a check of the squashed branch fails and the agent calls `fail_step`
- **THEN** the task is on `validate`

### Requirement: Review of the specification
The agent of `review-spec` SHALL judge the committed specification against the
task and the repository rules with `spec-review`, and validate it with the
specification tool. It ends with one verdict: it passes the work, or it fails
the step with each change to make, and the task then goes back to `specify`.

#### Scenario: A specification that holds
- **WHEN** the agent of `review-spec` finds no change to make
- **THEN** it calls `complete_step` with its verdict, and the task waits for the
  approval of the user

#### Scenario: A change to make
- **WHEN** the agent of `review-spec` finds a requirement that no test can check
- **THEN** it calls `fail_step` with that change, and the task is on `specify`

#### Scenario: A specification that its tool refuses
- **WHEN** the specification tool refuses the specification
- **THEN** the agent fails the step with the output of the tool

### Requirement: Approval of the specification
After a passed review, the task SHALL wait for the approval of the user
(`workflows`, "Wait for the approval"). The user approves the specification as
it is on the branch of the task, or sends it back with a note (`workflows`,
"Approval of a step", "Send back of a step"). No agent approves it, and no
subtask exists before the approval.

#### Scenario: An approval
- **GIVEN** a task that waits on `review-spec`
- **WHEN** the user approves it
- **THEN** the task is on `plan`, and the orchestrator gets its briefing

#### Scenario: A send back
- **GIVEN** a task that waits on `review-spec`
- **WHEN** the user sends it back with the note `Cover the offline case`
- **THEN** the agent of `specify` gets that note

#### Scenario: A subtask before the approval
- **GIVEN** a task that waits on `review-spec`
- **WHEN** a create of a subtask of it arrives
- **THEN** it is refused (`goal-and-task-lifecycle`, "Creation of a subtask")

### Requirement: Subtasks from the work list
The orchestrator SHALL split the work list of the approved specification into
subtasks, so that each item of the list is in exactly one subtask. It creates
and staffs each subtask, and the `## Interfaces` of each ticket names the
specification and the items that the subtask does. Where its task has no
specification, it splits the description of the task.

#### Scenario: A work list of five items
- **GIVEN** an approved specification whose work list has five items
- **WHEN** the orchestrator creates three subtasks
- **THEN** each of the five items is named by one ticket, and by no second one

#### Scenario: A ticket
- **WHEN** the orchestrator writes the ticket of a subtask
- **THEN** its `## Interfaces` names the specification and each item of the work
  list that the subtask does

#### Scenario: A task from a goal
- **GIVEN** a task that the upgrade made from a goal, which has no specification
- **WHEN** its orchestrator adds a subtask
- **THEN** the ticket names no specification

### Requirement: Pass of the plan step
After it created the subtasks, the orchestrator SHALL pass its step with
`complete_step`, and the subtasks then start (`workflows`, "Pass of a fan-out
step"). Its report lists each subtask with its items. It asks the user no
approval of the split, of the staffing or of the dependencies.

#### Scenario: A pass
- **GIVEN** an orchestrator that created three subtasks
- **WHEN** it calls `complete_step`
- **THEN** the three subtasks start, with no answer of the user

#### Scenario: The report
- **WHEN** the orchestrator passes its step
- **THEN** the report has one line for each subtask, with the items of the work
  list that it does

### Requirement: Question of the orchestrator
The orchestrator SHALL ask the user only when a subtask cannot go on without an
answer of the user: a question that an agent of a subtask sent for the user, or
a failed subtask that no retry, rewrite or cancel resolves. It asks with the
question tool, in the form of a question (see "Form of a question").

#### Scenario: A task with a clear specification
- **WHEN** the orchestrator splits, staffs and passes its step
- **THEN** it asks the user nothing

#### Scenario: A question of an agent
- **WHEN** an agent of a subtask posts a question for the user
- **THEN** the orchestrator asks the user that question, and posts the answer
  back to that agent

#### Scenario: A failure that a retry resolves
- **WHEN** a subtask fails on a flaky check
- **THEN** the orchestrator retries it and asks the user nothing

### Requirement: Specification that cannot be built
Where the approved specification is wrong, or cannot be built as it is written,
the orchestrator SHALL fail its step with the defect, and the task then goes to
`review-spec` (`workflows`, "The plan step"). It does not decide the point
alone, and it does not change the specification.

#### Scenario: A contradiction before the pass
- **GIVEN** an orchestrator that finds two requirements that contradict each
  other
- **WHEN** it calls `fail_step` with that defect
- **THEN** the task is on `review-spec`, and no subtask started

#### Scenario: A defect that a subtask reports
- **GIVEN** a task that waits for its subtasks, and a post of an agent that says
  a requirement cannot be built
- **WHEN** the orchestrator calls `fail_step` with that defect
- **THEN** the task is on `review-spec` (`workflows`, "Step calls during the
  wait for subtasks")

### Requirement: No file by the reviewer and the orchestrator
The agents of `review-spec` and of `plan` SHALL write no file in the worktree of
the task, and make no commit. The orchestrator writes no specification of its
own and no code, and the reviewer returns a defect and does not repair it.

#### Scenario: A defect in the specification
- **WHEN** the agent of `review-spec` finds a defect
- **THEN** it fails the step, and the files of the specification are as the
  agent of `specify` committed them

#### Scenario: The worktree at the first landing
- **GIVEN** a task whose `specify` step passed the `committed` gate
- **WHEN** the first subtask lands
- **THEN** the worktree of the task has no uncommitted change of the reviewer or
  of the orchestrator

#### Scenario: A task that wants code
- **WHEN** the orchestrator finds work that no subtask holds
- **THEN** it creates a subtask for it, and writes no code itself

### Requirement: Orchestrator after the pass
The pass of its step SHALL be a hand-off, not an ending: the orchestrator stays
up while its task waits for its subtasks. It is what the user talks to about
work already running.

#### Scenario: A task that waits for its subtasks
- **GIVEN** a task that waits for its subtasks, with subtasks under way and none
  that needs a decision
- **WHEN** a scheduler pass runs on it
- **THEN** the orchestrator is kept, nothing is typed to it, and it is not let
  go

#### Scenario: An idle orchestrator
- **WHEN** the orchestrator is idle for the whole wait
- **THEN** it stays up

#### Scenario: The end of the step
- **WHEN** the last subtask finishes and the task moves to `validate`
- **THEN** the session of the orchestrator is kept for a later entry into
  `plan`, as the session of each other step agent is

### Requirement: Validation of the task
When each subtask ended, the agent of `validate` SHALL run the full checks of
the repository on the branch of the task, and judge each requirement of the
specification against the code and its tests, with `validation`. Its report has
one verdict for each requirement. It changes no code and no requirement.

#### Scenario: A validation
- **GIVEN** a task on `validate` whose specification has four requirements
- **WHEN** its agent ends the step
- **THEN** the report names each check with its result, and has one pass or fail
  line for each of the four requirements

#### Scenario: A defect in the code
- **WHEN** the agent of `validate` finds a requirement that the code does not
  meet
- **THEN** it changes no file of the code, and it fails the step

### Requirement: Failed validation
Where a check fails, a requirement does not hold, or an item of the work list is
open, the agent of `validate` SHALL fail its step with one line for each defect,
and the task then goes to `plan`. The specification stays open. The orchestrator
creates the subtasks that repair the defects, and passes its step again
(`workflows`, "Later entry into a fan-out step").

#### Scenario: A requirement that does not hold
- **WHEN** the agent of `validate` fails the step with two defects
- **THEN** the task is on `plan`, and the orchestrator gets the two defects
- **AND** the specification is not closed

#### Scenario: An open item of the work list
- **GIVEN** a work list with one item that no subtask marked as done
- **WHEN** the agent of `validate` judges the task
- **THEN** it fails the step and names that item

#### Scenario: The next round
- **GIVEN** that task on `plan`
- **WHEN** the orchestrator creates one subtask for the defects and passes its
  step, and that subtask finishes
- **THEN** the task is on `validate` again

### Requirement: Close of the specification
After each check passed and each requirement holds, the agent of `validate`
SHALL close the specification with its tool in the same step
(`specification-tools`, "Close of a specification"), commit the result, and pass
its step at the `committed` gate. It does not close a specification that is
closed already.

#### Scenario: A pass
- **WHEN** the agent of `validate` finds each requirement met
- **THEN** it closes the specification, commits, and calls `complete_step`
- **AND** the task is on `land`

#### Scenario: A close that is not committed
- **GIVEN** a closed specification whose files are not committed
- **WHEN** the agent of `validate` calls `complete_step`
- **THEN** the `committed` gate refuses

#### Scenario: A second validation
- **GIVEN** a task that came back to `validate` from a failed `land`, with a
  closed specification
- **WHEN** its agent validates again
- **THEN** it runs the checks, and it closes nothing a second time

### Requirement: No plan document and no plan mode
No agent of a task SHALL write a plan document, and the daemon SHALL set no
agent to the plan mode of its client: each session has the permission mode of
its repository (`acp-runtime`, "Permission mode by repository"). The plan of a
task is its specification and its subtasks.

#### Scenario: The tools of the orchestrator
- **WHEN** the orchestrator lists its tools
- **THEN** it has no `read_plan`, no `write_plan` and no `complete_goal`

#### Scenario: The mode of the agent of specify
- **GIVEN** a repository whose permission mode is `ask`
- **WHEN** the agent of `specify` starts
- **THEN** its session is in the mode of `ask`, and not in plan mode

#### Scenario: The briefings
- **WHEN** the briefing of each agent of a task is read
- **THEN** none names a plan document or plan mode

### Requirement: Return of a specification
When a task comes back to `specify`, by a failed review or by a send back of the
user, the agent of `specify` SHALL keep each text that the user agreed to and
each edit that the user made on the branch, and repair only what the return
names. It commits the change and passes its step again.

#### Scenario: A send back with a note
- **GIVEN** a task that the user sent back with the note `Cover the offline
  case`
- **WHEN** the agent of `specify` works the step
- **THEN** it adds the offline case, and changes no other requirement

#### Scenario: An edit of the user
- **GIVEN** a specification that the user edited on the branch before the send
  back
- **WHEN** the agent of `specify` works the return
- **THEN** the edit of the user is still there, and the agent repaired only what
  the edit broke

## MODIFIED Requirements

### Requirement: Content of the orchestrator briefing
The orchestrator briefing SHALL be the briefing of its step
(`prompts-and-simplified-technical-english`, "Content of a lifecycle briefing"),
and it adds the workflow of the subtasks. That part is the name, then one line
per step of the subflow with its id, title, skills, capability band, and
description.

#### Scenario: A workflow and its columns
- **WHEN** the orchestrator is briefed
- **THEN** the briefing names the workflow of the subtasks and the steps of the
  subflow

#### Scenario: The repository
- **WHEN** the orchestrator is briefed
- **THEN** the briefing names the repository of the task with the base of the
  task (`prompts-and-simplified-technical-english`, "Base in a briefing")

#### Scenario: Every repository
- **GIVEN** a task from a goal that had several repositories before an earlier
  upgrade
- **WHEN** the orchestrator is briefed
- **THEN** the briefing names the repository of the task, and no other

#### Scenario: No forge
- **WHEN** the orchestrator's own texts are read
- **THEN** they name no forge

### Requirement: No question about the workflow
The orchestrator SHALL read the workflow off the briefing, and SHALL NOT ask for
it.

#### Scenario: A briefed workflow
- **WHEN** the orchestrator plans a task
- **THEN** it asks no question about the workflow

### Requirement: No task count in the briefing
The briefing SHALL carry no numbers: how many subtasks the task takes is what
the orchestrator decides.

#### Scenario: A briefing
- **WHEN** the orchestrator is briefed
- **THEN** the briefing states no number of tasks

### Requirement: Title instruction for a named task
If the daemon named a task with no parent, the first turn of the agent of its
first step SHALL include the title instruction of "Title request on the first
turn" in `prompts-and-simplified-technical-english`.

#### Scenario: A provisional title
- **GIVEN** a task with no parent that the daemon named
- **WHEN** the first turn of the agent of its first step starts
- **THEN** that agent is asked to name the task

### Requirement: No code by the orchestrator
The orchestrator SHALL never write code: its whole output is the subtasks and
the report of its step.

#### Scenario: A goal that needs code
- **WHEN** the orchestrator plans a task that needs code
- **THEN** it creates the subtasks and writes no code

### Requirement: Questions until nothing is open
The agent of `specify` SHALL ask the user about every unclear point, until
nothing about the task is open. It asks only where the answer changes what is
built.

#### Scenario: An unclear point
- **WHEN** the agent of `specify` finds an unclear point in the task
- **THEN** it asks the user before it writes the specification

#### Scenario: A point that changes nothing
- **WHEN** a point has one answer that the task or the repository already gives
- **THEN** the agent asks no question about it

### Requirement: Question tool
An agent that asks the user SHALL ask with the question tool of its own client
(`mcp-tool-surface`).

#### Scenario: A question
- **WHEN** the agent of `specify` asks the user
- **THEN** it calls the question tool of its client

### Requirement: Parts of a question in the tool
A question tool call SHALL have the title, the context and the direct question
in the question text, each option with its consequence as its description, the
recommended option first with "(Recommended)" ending its label, and the reason
for the pick in its description.

#### Scenario: A recommended option
- **WHEN** an agent asks the user a question
- **THEN** the recommended option is first, ends with "(Recommended)" and gives
  its reason

### Requirement: No question in the turn text
The agent of `specify` SHALL ask every question with that tool and never in its
turn text. The `spec-writing` skill says the same.

#### Scenario: A turn with a question
- **WHEN** the agent of `specify` has a question
- **THEN** its turn text holds no question

### Requirement: One question for each call
The agent of `specify` SHALL ask one question in each call of the tool.

#### Scenario: Several open points
- **GIVEN** a task with several open points
- **WHEN** the agent of `specify` asks
- **THEN** each call of the tool holds one question

### Requirement: Next question in the same turn
The answer is the tool result: the agent of `specify` SHALL read it and ask the
next question in the same turn.

#### Scenario: An answered question
- **GIVEN** another point is still open
- **WHEN** the user answers
- **THEN** the agent of `specify` asks the next question in the same turn

### Requirement: No end of turn after an answer
No text SHALL tell the agent of `specify` to end the turn after an answer.

#### Scenario: The instructions
- **WHEN** the instructions of that agent are read
- **THEN** none tells it to end the turn after an answer

### Requirement: Form of a question
Each question SHALL name its position, such as "Question 2 of 3"; give the
context that the user needs, with no earlier turn required; list two or more
labeled options and what each one causes; give a recommendation with one reason;
and end with one direct question that a "yes" answers with the recommendation.

#### Scenario: A question of a series
- **WHEN** the agent of `specify` asks its second of three questions
- **THEN** the question holds its position, context, options, recommendation and
  one direct question

### Requirement: Owner of the question rules
How to ask SHALL belong to the session rules (`mcp-tool-surface`). Asking one
question at a time, with these parts, belongs to the `spec-writing` skill
(`skills-and-staffed-agents`, "Question rules of spec-writing"). So does what to
do when a turn starts while a question has no answer (see "Turn while a question
is open").

#### Scenario: The two owners
- **WHEN** the session rules and the `spec-writing` skill are read
- **THEN** the skill holds the one question at a time and its parts
- **AND** it holds what to do when a turn starts while a question is open

### Requirement: Turn while a question is open
When a turn starts while a question has no answer, the agent that asked SHALL
handle the turn's cause, then ask the same question again. A turn that ends
without the call ends the wait. An agent's message or a late answer to an
earlier question each start such a turn.

#### Scenario: A message during a question
- **GIVEN** a question with no answer
- **WHEN** an agent's message starts a turn
- **THEN** the agent that asked handles it and asks the same question again

### Requirement: Answer in the terminal
The user SHALL answer in the terminal of the session that asked.

#### Scenario: An answer
- **GIVEN** a question in the session of the agent of `specify`
- **WHEN** the user attaches to that session
- **THEN** the user answers there

### Requirement: No nudge while a question is open
An agent that waits on an answer of the user SHALL NOT be nudged.

#### Scenario: A quiet wait
- **GIVEN** an agent of `specify` that waits on an answer
- **WHEN** it stays quiet
- **THEN** no nudge is sent

### Requirement: Sections of a ticket
Each ticket SHALL be four markdown sections in this order: Objective, Criteria,
Interfaces, Out of scope. Each heading is `##`.

#### Scenario: The four sections
- **WHEN** the orchestrator writes a ticket
- **THEN** it holds the four sections in order

#### Scenario: The skills
- **WHEN** the orchestration, coding and code-review skills are read
- **THEN** they all name the same ticket format

### Requirement: More powerful model
The orchestrator SHALL choose a more powerful eligible model only where the task
demands justify it, and state why in the report of its step.

#### Scenario: A demanding task
- **WHEN** the orchestrator chooses a more powerful model
- **THEN** the report of its step states why

### Requirement: Staffing of the local model
`local` SHALL be staffed only where the user names it.

#### Scenario: No mention of local
- **GIVEN** a task and a specification that do not name `local`
- **WHEN** the orchestrator staffs it
- **THEN** no agent is staffed with `local`

### Requirement: Notice of missing independent review
With no other agent eligible, the orchestrator SHALL write in the report of its
step that independent review was unavailable.

#### Scenario: No second agent
- **GIVEN** no eligible model of another ACP agent
- **WHEN** the orchestrator passes its step
- **THEN** the report says that independent review was unavailable

### Requirement: What the conversation settles
The conversation of the agent of `specify` with the user SHALL settle what the
task asks for (see "Questions until nothing is open"), and nothing else.

#### Scenario: The questions of a conversation
- **WHEN** the agent of `specify` asks the user
- **THEN** each question is about what the task asks for

### Requirement: Decisions of the orchestrator
The orchestrator SHALL decide the subtasks, the tracer size, the dependencies,
and what each agent runs on.

#### Scenario: A plan
- **WHEN** the orchestrator creates the subtasks
- **THEN** it has chosen the subtasks, sizes, dependencies and models itself

### Requirement: No question about the decisions
No agent SHALL ask the user about the subtasks, the tracer size, the
dependencies or the models, and none asks an approval question. The orchestrator
decides the first four (see "Decisions of the orchestrator"), and the approval
is the gate of `review-spec` (see "Approval of the specification").

#### Scenario: A planning conversation
- **WHEN** the `spec-writing` skill asks about the task
- **THEN** it asks nothing about tasks, models, tracer size, dependencies or
  approval

### Requirement: No question about what a column settles
No agent SHALL ask about what a column settles. Whether a task is reviewed, and
how it lands, follow from the workflow of the task and from the `landing` of its
repository (`workflows`).

#### Scenario: No reviewer question
- **WHEN** the orchestrator staffs a task
- **THEN** it asks no question about a reviewer or a landing

### Requirement: No approval tool for the orchestrator
No agent SHALL have a tool for the approval or for the send back of a step
(`workflows`, "Caller of an approval").

#### Scenario: The tools of the seat
- **WHEN** the tools of each seat are listed
- **THEN** none approves a step, and none sends one back

### Requirement: Changes to a running plan
While its task waits for its subtasks, `create_task`, `update_task` and
`cancel_task` of the orchestrator SHALL change the work that runs.

#### Scenario: A change
- **GIVEN** a task that waits for its subtasks
- **WHEN** the orchestrator calls one of them
- **THEN** the running work changes: a new subtask starts, an edited one has the
  new text, and a cancelled one stops

### Requirement: No message at the hand-off
Nothing SHALL be sent to the orchestrator for the pass of its step itself.

#### Scenario: The hand-off
- **WHEN** the orchestrator passes the `plan` step, and no subtask is `failed`
- **THEN** no prompt is sent to the orchestrator for it

### Requirement: Wake of the orchestrator
The daemon SHALL wake the orchestrator when its subtasks need a decision that no
column's agent can make: a subtask that failed, or a subtask that has gone
quiet. It does not wake it when each subtask ended: the daemon ends the step
(`workflows`, "End of a fan-out step").

#### Scenario: A failed task
- **WHEN** a subtask fails while its parent waits for its subtasks
- **THEN** the orchestrator is woken

#### Scenario: Nothing left to do
- **WHEN** all subtasks of a task have landed
- **THEN** the orchestrator gets no prompt, and the task is on its next step

#### Scenario: The nudge
- **GIVEN** an orchestrator that has not passed its step
- **WHEN** the daemon nudges it
- **THEN** the nudge is the resume of the orchestrator
  (`prompts-and-simplified-technical-english`, "Resume of the orchestrator")

### Requirement: No wake for work in progress
The daemon SHALL NOT wake the orchestrator for work in progress, which is what
it delegated.

#### Scenario: Running tasks
- **GIVEN** a task whose subtasks are running
- **WHEN** the daemon reconciles
- **THEN** the orchestrator is left alone

### Requirement: Posts from the agents
Any agent of a subtask SHALL be able to post to its orchestrator about anything
that it needs to know, and the post arrives as a turn (`posts-to-a-session`).

#### Scenario: A post
- **WHEN** an agent posts to the orchestrator
- **THEN** the post arrives as a turn

### Requirement: Choice for a failed task
For each failed subtask the orchestrator SHALL retry, rewrite or cancel it.

#### Scenario: A failed task
- **WHEN** the orchestrator handles it
- **THEN** it retries, rewrites or cancels it

#### Scenario: The attention prompt
- **WHEN** the attention prompt of a task with failed subtasks is read
- **THEN** it names the three choices for each failed subtask

### Requirement: No read-only hint
No Ariadne tool SHALL carry `readOnlyHint`, for any seat. The hint would have to
mark tools that change Ariadne's state, and Claude Code reads the tool list once
and ignores `notifications/tools/list_changed`.

#### Scenario: The tool list
- **WHEN** the tools are listed
- **THEN** no tool carries `readOnlyHint`

### Requirement: Planning craft of the skill
The `orchestration` skill SHALL keep the planning craft in plain words: read the
task and its specification, split the work into tracer tasks, write the four
sections of a ticket, staff each task, and attend the tasks to their end. It
holds no rule for a question to the user but when to ask one (see "Question of
the orchestrator").

#### Scenario: The skill text
- **WHEN** the `orchestration` skill is read
- **THEN** it holds that craft

### Requirement: Steps of the supplement
The supplement SHALL hold the call of each step, in the order of the steps: the
hosts (`list_hosts`), the skills (`list_skills`), the models (`list_models`),
`create_task` with `depends_on` and `brief`, `complete_step` for the pass,
`get_task` before a post, the posts, the relay of each question an agent asks of
the user and of the answer, the failed tasks, and `fail_step` for a
specification that cannot be built.

#### Scenario: The order
- **WHEN** the supplement is read
- **THEN** it holds the call of each step in that order
- **AND** it passes the step with `complete_step`, reads a task with `get_task`
  and relays an agent's question

#### Scenario: The form
- **WHEN** the supplement is read
- **THEN** it holds no form of a plan document, and it names no `read_plan`, no
  `write_plan` and no `complete_goal`

### Requirement: Question in a review
Where a return of the specification opens a point that the user must decide, the
agent of `specify` SHALL ask with the question tool using the parts of a
question (see "Form of a question").

#### Scenario: An open decision
- **WHEN** a return opens a point that the user must decide
- **THEN** the agent of `specify` asks a question card

### Requirement: List of the changes
Where the agent of `specify` changes the specification after a return, it SHALL
list each change with its reason in the report of its step.

#### Scenario: A fix
- **WHEN** a changed specification is committed after a return
- **THEN** the report lists each change with its reason

## REMOVED Requirements

### Requirement: One session in the checkout of the goal
**Reason**: No goal exists. The orchestrator is the agent of a fan-out step of a
task, and it works in the worktree of that task as each other step agent does.
**Migration**: See "Agents of the specification workflow", and `workflows`, "The
plan step".

### Requirement: Workflow of a goal in planning
**Reason**: No goal exists. A task names its workflow, or takes the default of
its repository.
**Migration**: See `workflows`, "Workflow of a task".

### Requirement: Complete plan document
**Reason**: No plan document exists. The plan of a task is its approved
specification and the subtasks that the orchestrator creates from its work list.
**Migration**: See "Subtasks from the work list", "Pass of the plan step" and
"No plan document and no plan mode".

### Requirement: Correction of the write problems
**Reason**: No plan document exists. The plan of a task is its approved
specification and the subtasks that the orchestrator creates from its work list.
**Migration**: See "Subtasks from the work list", "Pass of the plan step" and
"No plan document and no plan mode".

### Requirement: End of the planning turn
**Reason**: No plan document exists. The plan of a task is its approved
specification and the subtasks that the orchestrator creates from its work list.
**Migration**: See "Subtasks from the work list", "Pass of the plan step" and
"No plan document and no plan mode".

### Requirement: Only way to plan a goal
**Reason**: No plan document exists. The plan of a task is its approved
specification and the subtasks that the orchestrator creates from its work list.
**Migration**: See "Subtasks from the work list", "Pass of the plan step" and
"No plan document and no plan mode".

### Requirement: Read before a change
**Reason**: No plan document exists. The plan of a task is its approved
specification and the subtasks that the orchestrator creates from its work list.
**Migration**: See "Subtasks from the work list", "Pass of the plan step" and
"No plan document and no plan mode".

### Requirement: No specification of its own
**Reason**: The rule stays, under a title and with scenarios that name no goal,
and it now covers the reviewer of the specification too.
**Migration**: See "No file by the reviewer and the orchestrator".

### Requirement: Specification as a task
**Reason**: The specification of a task is the work of its own `specify` step,
and not of a subtask.
**Migration**: See "Specification by the agent of specify".

### Requirement: Only start of a plan
**Reason**: No plan document is approved. The user approves the `review-spec`
step of a task, and the subtasks start when the orchestrator passes the `plan`
step.
**Migration**: See "Approval of the specification" and "Pass of the plan step",
and `workflows`, "Approval of a step", "Pass of a fan-out step".

### Requirement: Tasks of an approval
**Reason**: No plan document is approved. The user approves the `review-spec`
step of a task, and the subtasks start when the orchestrator passes the `plan`
step.
**Migration**: See "Approval of the specification" and "Pass of the plan step",
and `workflows`, "Approval of a step", "Pass of a fan-out step".

### Requirement: Active goal at an approval
**Reason**: No plan document is approved. The user approves the `review-spec`
step of a task, and the subtasks start when the orchestrator passes the `plan`
step.
**Migration**: See "Approval of the specification" and "Pass of the plan step",
and `workflows`, "Approval of a step", "Pass of a fan-out step".

### Requirement: Start of the tasks at an approval
**Reason**: No plan document is approved. The user approves the `review-spec`
step of a task, and the subtasks start when the orchestrator passes the `plan`
step.
**Migration**: See "Approval of the specification" and "Pass of the plan step",
and `workflows`, "Approval of a step", "Pass of a fan-out step".

### Requirement: End of plan mode at an approval
**Reason**: No agent plans in plan mode. The agent of `specify` writes files and
commits, and the daemon sets no plan mode.
**Migration**: See "No plan document and no plan mode", and `acp-runtime`,
"Permission mode by repository".

### Requirement: Plan mode
**Reason**: No agent plans in plan mode. The agent of `specify` writes files and
commits, and the daemon sets no plan mode.
**Migration**: See "No plan document and no plan mode", and `acp-runtime`,
"Permission mode by repository".

### Requirement: Plan mode text of the briefing
**Reason**: No agent plans in plan mode. The agent of `specify` writes files and
commits, and the daemon sets no plan mode.
**Migration**: See "No plan document and no plan mode", and `acp-runtime`,
"Permission mode by repository".

### Requirement: No call of ExitPlanMode
**Reason**: No agent plans in plan mode. The agent of `specify` writes files and
commits, and the daemon sets no plan mode.
**Migration**: See "No plan document and no plan mode", and `acp-runtime`,
"Permission mode by repository".

### Requirement: Permission for the Ariadne tools
**Reason**: No agent plans in plan mode. The agent of `specify` writes files and
commits, and the daemon sets no plan mode.
**Migration**: See "No plan document and no plan mode", and `acp-runtime`,
"Permission mode by repository".

### Requirement: No task on a goal in planning
**Reason**: No goal exists. A subtask is created only while its parent is on the
fan-out step that it belongs to.
**Migration**: See `goal-and-task-lifecycle`, "Creation of a subtask".

### Requirement: Held task of an earlier release
**Reason**: No goal in planning exists after the upgrade, which cancels each
one, and each such task with it.
**Migration**: See `goal-and-task-lifecycle`, "Tasks of a goal in planning at
the upgrade", and for the start of a subtask, "Start of a subtask".

### Requirement: Completion by complete_goal
**Reason**: No goal exists, and no agent ends a task. The daemon ends a fan-out
step when each subtask is `finished` or `cancelled`, and the task then goes on
to its next step.
**Migration**: See `workflows`, "End of a fan-out step", and
`goal-and-task-lifecycle`, "Finish by the user or by the daemon".

### Requirement: Judgement of a met goal
**Reason**: No goal exists, and no agent ends a task. The daemon ends a fan-out
step when each subtask is `finished` or `cancelled`, and the task then goes on
to its next step.
**Migration**: See `workflows`, "End of a fan-out step", and
`goal-and-task-lifecycle`, "Finish by the user or by the daemon".

### Requirement: Refusal of an early completion
**Reason**: No goal exists, and no agent ends a task. The daemon ends a fan-out
step when each subtask is `finished` or `cancelled`, and the task then goes on
to its next step.
**Migration**: See `workflows`, "End of a fan-out step", and
`goal-and-task-lifecycle`, "Finish by the user or by the daemon".

### Requirement: Completion by the user
**Reason**: No goal exists, and no agent ends a task. The daemon ends a fan-out
step when each subtask is `finished` or `cancelled`, and the task then goes on
to its next step.
**Migration**: See `workflows`, "End of a fan-out step", and
`goal-and-task-lifecycle`, "Finish by the user or by the daemon".

### Requirement: Completion in the skill
**Reason**: No goal exists, and no agent ends a task. The daemon ends a fan-out
step when each subtask is `finished` or `cancelled`, and the task then goes on
to its next step.
**Migration**: See `workflows`, "End of a fan-out step", and
`goal-and-task-lifecycle`, "Finish by the user or by the daemon".

### Requirement: Orchestrator after the hand-off
**Reason**: The rule stays, under a title and with scenarios that name no goal:
the hand-off is the pass of the fan-out step.
**Migration**: See "Orchestrator after the pass".

### Requirement: Question before a spec
**Reason**: The orchestrator agrees to no specification. The user approves it at
the gate of `review-spec`.
**Migration**: See "Approval of the specification", and `workflows`, "Caller of
an approval".

### Requirement: Review of an edited document
**Reason**: No plan document is sent back. The user sends back the `review-spec`
step with a note, and the agent of `specify` gets it.
**Migration**: See "Return of a specification", and `workflows`, "Send back of a
step".

### Requirement: New revision after a review
**Reason**: No plan document is sent back. The user sends back the `review-spec`
step with a note, and the agent of `specify` gets it.
**Migration**: See "Return of a specification", and `workflows`, "Send back of a
step".

### Requirement: No revision without a problem
**Reason**: No plan document is sent back. The user sends back the `review-spec`
step with a note, and the agent of `specify` gets it.
**Migration**: See "Return of a specification", and `workflows`, "Send back of a
step".

### Requirement: Report of no problem
**Reason**: No plan document is sent back. The user sends back the `review-spec`
step with a note, and the agent of `specify` gets it.
**Migration**: See "Return of a specification", and `workflows`, "Send back of a
step".

### Requirement: Start of a linked goal
**Reason**: The path of linked goals is gone. Each far task uses the worker
draft protocol.
**Migration**: See `hosts`, "Draft of a subtask with a named host" and
"Conditions of an authorization".

### Requirement: Task posts to a linked goal
**Reason**: The path of linked goals is gone. Each far task uses the worker
draft protocol.
**Migration**: See `hosts`, "Draft of a subtask with a named host" and
"Conditions of an authorization".

### Requirement: Scheduling of a linked task
**Reason**: The path of linked goals is gone. Each far task uses the worker
draft protocol.
**Migration**: See `hosts`, "Draft of a subtask with a named host" and
"Conditions of an authorization".
