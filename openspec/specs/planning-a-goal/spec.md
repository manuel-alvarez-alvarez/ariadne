# Planning a goal Specification

## Purpose

How a task on `specification` goes from a description to a landed change: the
agent of `specify` writes the specification and asks the user, the user approves
it, and the orchestrator splits its work list into subtasks and attends them.
The orchestrator is the agent of a fan-out step. It is the one agent type
Ariadne defines (`skills-and-staffed-agents`).

In scope:

- the flow of `specification` and its four agents
- the questions to the user until nothing about the task is open
- the specification, its review, its approval and its return
- the orchestrator session, the split into subtasks and their tickets
- the staffing of the subtasks
- what the orchestrator is woken for after its pass
- the validation and the close of the specification

Out of scope:

- the steps and their gates (`workflows`)
- the model catalog that the sizing reads (`models-effort-and-pins`)
- the skills that the staffing names (`skills-and-staffed-agents`)
- the shapes of the MCP tools (`mcp-tool-surface`)
- the specification tool (`specification-tools`)

## Requirements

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

### Requirement: One task for each unit of work
The orchestrator SHALL write one task per unit of work: one cohesive outcome,
one repository, and a complete path through every layer that the outcome
touches.

#### Scenario: A task
- **WHEN** the orchestrator writes a task
- **THEN** it has one cohesive outcome and its complete affected path

### Requirement: Behaviors in one task
A task SHALL group behaviors that share context and verification rather than
split them apart.

#### Scenario: Related behaviors
- **GIVEN** two behaviors that share context and verification
- **WHEN** the orchestrator writes the tasks
- **THEN** they are in one task

### Requirement: Language of a ticket
Each ticket SHALL be written in Simplified Technical English
(`prompts-and-simplified-technical-english`).

#### Scenario: A ticket
- **WHEN** the orchestrator writes a ticket
- **THEN** it is in Simplified Technical English

### Requirement: Sections of a ticket
Each ticket SHALL be four markdown sections in this order: Objective, Criteria,
Interfaces, Out of scope. Each heading is `##`.

#### Scenario: The four sections
- **WHEN** the orchestrator writes a ticket
- **THEN** it holds the four sections in order

#### Scenario: The skills
- **WHEN** the orchestration, coding and code-review skills are read
- **THEN** they all name the same ticket format

### Requirement: Objective of a ticket
The `## Objective` section of a ticket SHALL state one outcome.

#### Scenario: An objective
- **WHEN** a ticket is written
- **THEN** its Objective states one outcome

### Requirement: Criteria of a ticket
The `## Criteria` section of a ticket SHALL be a numbered list, and each item is
one outcome.

#### Scenario: Numbered criteria
- **WHEN** a ticket is written
- **THEN** its Criteria are numbered, with one outcome in each item
- **AND** they state outcomes and leave the tests to the coding agent

### Requirement: Interfaces of a ticket
The `## Interfaces` section of a ticket SHALL name each contract with another
task, as a route, a response shape, a function or a file. Write "None" where
there is none.

#### Scenario: A contract
- **GIVEN** a task that shares a route with another task
- **WHEN** its ticket is written
- **THEN** Interfaces names the route

### Requirement: Boundaries of a ticket
The `## Out of scope` section of a ticket SHALL state the task's boundaries.

#### Scenario: A boundary
- **WHEN** a ticket is written
- **THEN** Out of scope states what the task leaves out

### Requirement: Tests chosen by the coding agent
The coding agent SHALL choose the test cases and the verification of a task.

#### Scenario: A ticket with no test
- **WHEN** the orchestrator writes a ticket
- **THEN** it names no check for the coding agent to run

### Requirement: No pasted history
A ticket SHALL carry no pasted history: a plan longer than the code that it
describes has written the code.

#### Scenario: A ticket
- **WHEN** a ticket is written
- **THEN** it holds no pasted history

### Requirement: Reading of a ticket
The coding column SHALL read the four sections by name.

#### Scenario: A coding column
- **WHEN** the coding column starts
- **THEN** it reads the four sections by their names

### Requirement: Report of the coding column
The coding column SHALL end its column report with one line per criterion number
and the proof for that criterion.

#### Scenario: A report
- **WHEN** the coding column completes
- **THEN** its report holds one line per criterion number with its proof

### Requirement: Verdict of the review column
The review column SHALL give one pass or fail line per criterion number in its
verdict.

#### Scenario: A verdict
- **WHEN** the review column decides
- **THEN** the verdict holds one pass or fail line for each criterion

### Requirement: Judgement against the boundaries
The review column SHALL judge the diff against `## Out of scope`.

#### Scenario: A change outside the scope
- **GIVEN** a diff that changes what Out of scope leaves out
- **WHEN** the review column judges it
- **THEN** it judges the change against that section

### Requirement: Use of depends_on
`depends_on` SHALL be for a genuine compilation, execution, or acceptance
prerequisite only. Tasks that merely touch nearby files run together.

#### Scenario: A real prerequisite
- **WHEN** the orchestrator sets `depends_on`
- **THEN** it names only a real prerequisite

### Requirement: Tasks that run together
Tasks that run together SHALL stay off the same code.

#### Scenario: Parallel tasks
- **WHEN** the orchestrator plans tasks that run together
- **THEN** they change different code

### Requirement: Interface between tasks
Where one task hands another a route, a response shape, a function or a file,
the orchestrator SHALL name that interface in both tickets instead of a
`depends_on` edge.

#### Scenario: A shared route
- **WHEN** two tasks share a route
- **THEN** both tickets name it and no `depends_on` edge is added

### Requirement: Chain of tasks that talk to the user
Tasks that are conversations with the user SHALL be chained with `depends_on`,
since each holds one open question in the console and the user holds one at a
time.

#### Scenario: Two conversation tasks
- **WHEN** the orchestrator plans two tasks that are conversations with the user
- **THEN** one depends on the other

### Requirement: Word for a dependency in the skill
The `orchestration` skill SHALL say "a dependency".

#### Scenario: The skill text
- **WHEN** the `orchestration` skill is read
- **THEN** it says "a dependency"

### Requirement: Name of a dependency in the supplement
The orchestrator seat's `orchestration` supplement SHALL say that a dependency
is `depends_on` (see "Owner of each Ariadne rule").

#### Scenario: The supplement
- **WHEN** the supplement is read
- **THEN** it says that a dependency is `depends_on`

### Requirement: One read of the catalogs
The orchestrator SHALL read the skill and model catalogs once for the whole
plan, not once per task.

#### Scenario: A plan of several tasks
- **WHEN** the orchestrator staffs them
- **THEN** it reads each catalog once

### Requirement: One agent for each column
The orchestrator SHALL staff one agent on every column of each task
(`workflows`), but none on a column with `session:` (`workflows`, "No agent for
a session column").

#### Scenario: The columns of a task
- **WHEN** the orchestrator staffs a task
- **THEN** each column but a `session:` column has one agent

### Requirement: One model for each agent
The orchestrator SHALL give every agent one model from the catalog
(`models-effort-and-pins`). A model is required, so no agent is staffed without
one.

#### Scenario: A staffed agent
- **WHEN** the orchestrator staffs an agent
- **THEN** it has one model of the catalog

### Requirement: Skills of a column's agent
A column's agent SHALL run on the column's skills unless the task names others.

#### Scenario: No skills named
- **WHEN** a task names no skills for an agent
- **THEN** the agent runs on the column's skills

### Requirement: Brief of an agent
An agent SHALL get a brief (`skills-and-staffed-agents`, "Effort and brief of a
staffing") for what it alone needs and the ticket does not say, such as sources,
a work order, or what to judge, and none where the ticket says everything. Every
column reads the ticket, so a hint for one agent has nowhere else to go.

#### Scenario: A ticket that says everything
- **GIVEN** a ticket that says everything an agent needs
- **WHEN** the orchestrator staffs it
- **THEN** the agent gets no brief

### Requirement: Rank of a column's model
For each column the orchestrator SHALL take a model at one of the ranks in the
column's capability band (`workflows`). A band that names more than one rank
lets it pick any rank in it.

#### Scenario: A band of two ranks
- **GIVEN** a column whose band names two ranks
- **WHEN** the orchestrator takes a model
- **THEN** it has one of those ranks

### Requirement: Smallest capable model
The orchestrator SHALL assess each task's scope and complexity case by case, and
for routine or uncertain work choose the smallest capable model and effort.

#### Scenario: Routine work
- **WHEN** the orchestrator staffs a routine task
- **THEN** it chooses the smallest capable model and effort

### Requirement: More powerful model
The orchestrator SHALL choose a more powerful eligible model only where the task
demands justify it, and state why in the report of its step.

#### Scenario: A demanding task
- **WHEN** the orchestrator chooses a more powerful model
- **THEN** the report of its step states why

### Requirement: Column with no ranks
Where a column names no ranks, the orchestrator SHALL take the lowest rank and
effort that finish the work.

#### Scenario: A column without ranks
- **WHEN** the orchestrator staffs it
- **THEN** it takes the lowest rank and effort that finish the work

### Requirement: Staffing of the local model
`local` SHALL be staffed only where the user names it.

#### Scenario: No mention of local
- **GIVEN** a task and a specification that do not name `local`
- **WHEN** the orchestrator staffs it
- **THEN** no agent is staffed with `local`

### Requirement: Different agents for coding and review
A task's coding and review columns SHALL take models of different ACP agents
(`models-effort-and-pins`, "Agents of the registry") where an eligible one
stands at one of the review column's ranks.

#### Scenario: An eligible second agent
- **GIVEN** an eligible model of another ACP agent at a review rank
- **WHEN** the task is staffed
- **THEN** coding and review take different ACP agents

### Requirement: Review with no other eligible agent
With no other agent eligible, the review column SHALL take its normal rank-based
choice instead, even from the coding column's own agent.

#### Scenario: No second agent
- **GIVEN** no eligible model of another ACP agent
- **WHEN** the task is staffed
- **THEN** the review column takes its normal choice

### Requirement: Notice of missing independent review
With no other agent eligible, the orchestrator SHALL write in the report of its
step that independent review was unavailable.

#### Scenario: No second agent
- **GIVEN** no eligible model of another ACP agent
- **WHEN** the orchestrator passes its step
- **THEN** the report says that independent review was unavailable

### Requirement: Other columns unaffected
The rule of different ACP agents SHALL narrow no other column's choice.

#### Scenario: A third column
- **WHEN** the orchestrator staffs a column that is not coding or review
- **THEN** the rule does not limit its choice

### Requirement: Staffing rules in the skill
The `orchestration` skill SHALL say, in plain words, to read the catalogs once,
to staff one agent per stage with a brief where one is needed, and to give each
agent a model that fits its work.

#### Scenario: The skill text
- **WHEN** the `orchestration` skill is read
- **THEN** it says those three things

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

### Requirement: One wake for each situation
The daemon SHALL wake the orchestrator once per situation, as a prompt of its
own.

#### Scenario: A failed task
- **WHEN** a task fails
- **THEN** the orchestrator is woken once for it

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

### Requirement: Answer to a post
The orchestrator SHALL act on what it is told or post back.

#### Scenario: A question in a post
- **WHEN** an agent's post asks a question
- **THEN** the orchestrator acts or posts back

### Requirement: Tools of an answer
The orchestrator SHALL answer a wake with `list_tasks`, and then with
`retry_task`, `cancel_task`, `update_task`, `switch_session`
(`mcp-tool-surface`) or nothing at all.

#### Scenario: A wake
- **WHEN** the orchestrator is woken
- **THEN** it lists the tasks and then acts with one of those tools or not at
  all

### Requirement: Choice for a failed task
For each failed subtask the orchestrator SHALL retry, rewrite or cancel it.

#### Scenario: A failed task
- **WHEN** the orchestrator handles it
- **THEN** it retries, rewrites or cancels it

#### Scenario: The attention prompt
- **WHEN** the attention prompt of a task with failed subtasks is read
- **THEN** it names the three choices for each failed subtask

### Requirement: Retry with an unstaffed column
A retry of a task with a column that nobody staffs SHALL be refused by the
column's name (`goal-and-task-lifecycle`, "Retry with an unstaffed column"), and
`retry_task` says so.

#### Scenario: An unstaffed column
- **WHEN** `retry_task` names a task with an unstaffed column
- **THEN** it is refused by the column's name

### Requirement: Switch of a struggling agent
The orchestrator SHALL switch a task's session to a model one rank up where the
agent is exhausted, stuck or unsuitable.

#### Scenario: A stuck agent
- **GIVEN** a task whose agent is stuck
- **WHEN** the orchestrator handles it
- **THEN** it switches the session to a model one rank up

### Requirement: Notice of a switch
When it switches a task's session, the orchestrator SHALL say so to the user.

#### Scenario: A switch
- **WHEN** the orchestrator switches a session
- **THEN** it tells the user

### Requirement: Attention rules in the skill
The `orchestration` skill SHALL say to answer each agent, to retry, rewrite or
cancel a failed task, and to move a struggling agent to a stronger model.

#### Scenario: The skill text
- **WHEN** the `orchestration` skill is read
- **THEN** it says those three things

### Requirement: Attention calls in the supplement
The supplement SHALL name `post_to_session`, `retry_task`, `update_task`,
`cancel_task` and `switch_session`, and the rank (see "Owner of each Ariadne
rule").

#### Scenario: The supplement
- **WHEN** the supplement is read
- **THEN** it names those calls and one rank up

### Requirement: No read-only hint
No Ariadne tool SHALL carry `readOnlyHint`, for any seat. The hint would have to
mark tools that change Ariadne's state, and Claude Code reads the tool list once
and ignores `notifications/tools/list_changed`.

#### Scenario: The tool list
- **WHEN** the tools are listed
- **THEN** no tool carries `readOnlyHint`

### Requirement: No Ariadne word in the skill
The `orchestration` skill SHALL name no Ariadne word
(`skills-and-staffed-agents`, "No Ariadne word in a shipped skill").

#### Scenario: The skill text
- **WHEN** the `orchestration` skill is read
- **THEN** it holds no Ariadne word

### Requirement: Planning craft of the skill
The `orchestration` skill SHALL keep the planning craft in plain words: read the
task and its specification, split the work into tracer tasks, write the four
sections of a ticket, staff each task, and attend the tasks to their end. It
holds no rule for a question to the user but when to ask one (see "Question of
the orchestrator").

#### Scenario: The skill text
- **WHEN** the `orchestration` skill is read
- **THEN** it holds that craft

### Requirement: Owner of each Ariadne rule
Each Ariadne rule that the skill held SHALL have one owner: the orchestrator
seat text or the orchestrator seat's `orchestration` supplement
(`prompts-and-simplified-technical-english`, "Supplement of a skill and a
seat").

#### Scenario: One owner
- **WHEN** the seat text and the supplement are read
- **THEN** each rule stands in one of them

### Requirement: Three rules of the seat text
The orchestrator seat text SHALL keep its three rules (see "No code by the
orchestrator", `prompts-and-simplified-technical-english`, "Owner of the
planning rules").

#### Scenario: The seat text
- **WHEN** the seat text is read
- **THEN** it holds its three rules

### Requirement: Terms of the seat text
The orchestrator seat text SHALL tie a stage to a column and your instructions
to the briefing.

#### Scenario: The seat text
- **WHEN** the seat text is read
- **THEN** it ties stages to columns and instructions to the briefing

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

### Requirement: Model rules of the supplement
The supplement (see "Owner of each Ariadne rule") SHALL hold every model rule of
the staffing: the ranks, `local`, and different ACP agents for the coding and
review columns.

#### Scenario: The ranks
- **WHEN** the supplement is read
- **THEN** it keeps each choice within its column's ranks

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
