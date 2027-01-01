# Planning a goal Specification

## Purpose

How a goal becomes a plan of tasks, and what the orchestrator does for the rest
of that goal. It is the one agent type Ariadne defines
(`skills-and-staffed-agents`), the one seat that talks to the user, and the one
that outlives its own hand-off.

Every goal runs on a workflow (`workflows`). The orchestrator plans the tasks;
the workflow's columns say how each task is built, checked and landed.

In scope:

- the orchestrator session
- the conversation that removes the uncertainty from a goal
- the plan document as the way to plan it
- what the orchestrator is woken for afterwards
- `complete_goal`

Out of scope:

- the columns and their gates (`workflows`)
- the model catalog that the sizing reads (`models-effort-and-pins`)
- the skills that the staffing names (`skills-and-staffed-agents`)
- the shapes of the MCP tools (`mcp-tool-surface`)
- the format, the check and the approval of the plan document (`plan-documents`)

## Requirements

### Requirement: One session in the checkout of the goal
A goal with a local orchestrator SHALL open with one session in the primary
checkout of its repository.

#### Scenario: A new goal
- **WHEN** a goal with a local orchestrator is created
- **THEN** one session opens in the primary checkout of its repository

### Requirement: Content of the orchestrator briefing
The orchestrator briefing SHALL describe the goal, its workflow and its
repository. The workflow part is the name, then one line per column with its
id, title, skills, capability band, and description.

#### Scenario: A workflow and its columns
- **WHEN** the orchestrator is briefed
- **THEN** the briefing names the workflow and its columns

#### Scenario: The repository
- **WHEN** the orchestrator is briefed
- **THEN** the briefing names the repository of the goal with the base of the goal
  (`prompts-and-simplified-technical-english`, "Base in a briefing")

#### Scenario: Every repository
- **GIVEN** a goal that had several repositories before the upgrade
- **WHEN** the orchestrator is briefed
- **THEN** the briefing names the repository that the goal kept, and no other

#### Scenario: No forge
- **WHEN** the orchestrator's own texts are read
- **THEN** they name no forge

### Requirement: Workflow of a goal in planning
The workflow of a goal SHALL be chosen when the goal is created, or taken from
the default of its repository (`workflows`).

#### Scenario: No workflow named
- **GIVEN** a goal created with no workflow
- **WHEN** it is planned
- **THEN** it runs on its repository's default

### Requirement: No question about the workflow
The orchestrator SHALL read the workflow off the briefing, and SHALL NOT ask for
it.

#### Scenario: A briefed workflow
- **WHEN** the orchestrator plans a goal
- **THEN** it asks no question about the workflow

### Requirement: No task count in the briefing
The briefing SHALL carry no numbers: how many tasks the goal takes is what the
conversation settles.

#### Scenario: A briefing
- **WHEN** the orchestrator is briefed
- **THEN** the briefing states no number of tasks

### Requirement: Title instruction for a named goal
If the daemon named the goal, the first orchestrator turn SHALL include the
title instruction of "Title request on the first turn" in
`prompts-and-simplified-technical-english`.

#### Scenario: A provisional title
- **GIVEN** a goal that the daemon named
- **WHEN** the first orchestrator turn starts
- **THEN** the orchestrator is asked to name the goal

### Requirement: No code by the orchestrator
The orchestrator SHALL never write code: its whole output is the plan.

#### Scenario: A goal that needs code
- **WHEN** the orchestrator plans a goal
- **THEN** it writes the plan and no code

### Requirement: Questions until nothing is open
The orchestrator SHALL ask the user about every unclear point, until nothing
about the goal is open.

#### Scenario: An unclear point
- **WHEN** the orchestrator finds an unclear point in the goal
- **THEN** it asks the user before it plans

### Requirement: Question tool
The orchestrator SHALL ask the user with the question tool of its own client
(`mcp-tool-surface`).

#### Scenario: A question
- **WHEN** the orchestrator asks the user
- **THEN** it calls the question tool of its client

### Requirement: Parts of a question in the tool
A question tool call SHALL have the title, the context and the direct question
in the question text, each option with its consequence as its description, the
recommended option first with "(Recommended)" ending its label, and the reason
for the pick in its description.

#### Scenario: A recommended option
- **WHEN** the orchestrator asks a question
- **THEN** the recommended option is first, ends with "(Recommended)" and gives
  its reason

### Requirement: No question in the turn text
The orchestrator SHALL ask every question with that tool and never in its turn
text. The `orchestration` skill says the same.

#### Scenario: A turn with a question
- **WHEN** the orchestrator has a question
- **THEN** its turn text holds no question

### Requirement: One question for each call
The orchestrator SHALL ask one question in each call of the tool.

#### Scenario: Several open points
- **GIVEN** a goal with several open points
- **WHEN** the orchestrator asks
- **THEN** each call of the tool holds one question

### Requirement: Next question in the same turn
The answer is the tool result: the orchestrator SHALL read it and ask the next
question in the same turn.

#### Scenario: An answered question
- **GIVEN** another point is still open
- **WHEN** the user answers
- **THEN** the orchestrator asks the next question in the same turn

### Requirement: No end of turn after an answer
No text SHALL tell the orchestrator to end the turn after an answer.

#### Scenario: The instructions
- **WHEN** the orchestrator's instructions are read
- **THEN** none tells it to end the turn after an answer

### Requirement: Form of a question
Each question SHALL name its position, such as "Question 2 of 3"; give the
context that the user needs, with no earlier turn required; list two or more
labeled options and what each one causes; give a recommendation with one reason;
and end with one direct question that a "yes" answers with the recommendation.

#### Scenario: A question of a series
- **WHEN** the orchestrator asks its second of three questions
- **THEN** the question holds its position, context, options, recommendation and
  one direct question

### Requirement: Owner of the question rules
How to ask SHALL belong to the session rules (`mcp-tool-surface`). Asking one
question at a time, with these parts, belongs to the playbook. So does what to
do when a turn starts while a question has no answer (see "Turn while a question
is open").

#### Scenario: The two owners
- **WHEN** the session rules and the playbook are read
- **THEN** the playbook holds the one question at a time and its parts
- **AND** it holds what to do when a turn starts while a question is open

### Requirement: Turn while a question is open
When a turn starts while a question has no answer, the orchestrator SHALL handle
the turn's cause, then ask the same question again. A turn that ends without the
call ends the wait. An agent's message or a late answer to an earlier question
each start such a turn.

#### Scenario: A message during a question
- **GIVEN** a question with no answer
- **WHEN** an agent's message starts a turn
- **THEN** the orchestrator handles it and asks the same question again

### Requirement: Answer in the terminal
The user SHALL answer in the session's terminal (`ariadne goal attach`).

#### Scenario: An answer
- **GIVEN** a question in the orchestrator's session
- **WHEN** the user attaches with `ariadne goal attach`
- **THEN** the user answers there

### Requirement: No nudge while a question is open
An orchestrator that waits on an answer SHALL NOT be nudged.

#### Scenario: A quiet wait
- **GIVEN** an orchestrator that waits on an answer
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
Interfaces, Out of scope. The headings are `###` in the plan document and `##`
in the task that comes from it.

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
demands justify it, and state why in the decisions of the document.

#### Scenario: A demanding task
- **WHEN** the orchestrator chooses a more powerful model
- **THEN** the decisions of the document state why

### Requirement: Column with no ranks
Where a column names no ranks, the orchestrator SHALL take the lowest rank and
effort that finish the work.

#### Scenario: A column without ranks
- **WHEN** the orchestrator staffs it
- **THEN** it takes the lowest rank and effort that finish the work

### Requirement: Staffing of the local model
`local` SHALL be staffed only where the user names it.

#### Scenario: No mention of local
- **GIVEN** a goal where the user does not name `local`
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
With no other agent eligible, the orchestrator SHALL write in the decisions that
independent review was unavailable.

#### Scenario: No second agent
- **GIVEN** no eligible model of another ACP agent
- **WHEN** the plan document is written
- **THEN** the decisions say that independent review was unavailable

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
The conversation SHALL settle what the goal asks for (see "Questions until
nothing is open"), and nothing else.

#### Scenario: The questions of a conversation
- **WHEN** the orchestrator asks the user
- **THEN** each question is about what the goal asks for

### Requirement: Decisions of the orchestrator
The orchestrator SHALL decide the tasks, the tracer size, the dependencies, and
what each agent runs on.

#### Scenario: A plan
- **WHEN** the orchestrator writes a plan
- **THEN** it has chosen the tasks, sizes, dependencies and models itself

### Requirement: No question about the decisions
The orchestrator SHALL ask no question about the tasks, the tracer size, the
dependencies or the models, and no approval question: the user reads each one in
the plan document and changes it there.

#### Scenario: A planning conversation
- **WHEN** the playbook asks about the goal
- **THEN** it asks nothing about tasks, models, tracer size, dependencies or
  approval

### Requirement: No question about what a column settles
The orchestrator SHALL NOT ask about what a column settles. Whether a task is
reviewed, and how it lands, follow from the goal's workflow (`workflows`).

#### Scenario: No reviewer question
- **WHEN** the orchestrator staffs a task
- **THEN** it asks no question about a reviewer or a landing

### Requirement: Complete plan document
After the last answer the orchestrator SHALL write the complete plan document
(`plan-documents`): the summary, each decision with its reason, and each task
with its ticket, its agents, its models and its dependencies.

#### Scenario: The last answer
- **WHEN** the user answers the last question
- **THEN** the orchestrator writes the whole document

### Requirement: Correction of the write problems
The orchestrator SHALL correct each problem that a write of the plan document
returns.

#### Scenario: A problem
- **WHEN** a write returns a problem
- **THEN** the orchestrator corrects it

### Requirement: End of the planning turn
After it corrects the problems of the write, the orchestrator SHALL end the
turn.

#### Scenario: A clean write
- **WHEN** a write returns no problems
- **THEN** the orchestrator ends the turn

### Requirement: Only way to plan a goal
The plan document SHALL be the only way to plan a goal.

#### Scenario: A plan
- **WHEN** the orchestrator plans a goal
- **THEN** it does so through the plan document

#### Scenario: The briefing
- **WHEN** the orchestrator is briefed
- **THEN** it gets the plan document and no other plan call

### Requirement: Read before a change
The orchestrator SHALL read the plan document again before it changes it, since
the user edits the same text.

#### Scenario: A change
- **WHEN** the orchestrator changes the plan document
- **THEN** it reads the document first

### Requirement: No specification of its own
The orchestrator SHALL write no specification of its own.

#### Scenario: A goal that wants a specification
- **WHEN** the orchestrator plans it
- **THEN** it writes no specification itself

### Requirement: Specification as a task
Where a goal wants a specification, it SHALL be a task like any other, staffed
with `spec-writing` on its develop column.

#### Scenario: A specification task
- **GIVEN** a goal that wants a specification
- **WHEN** the orchestrator plans it
- **THEN** a task staffs `spec-writing` on its develop column

### Requirement: Only start of a plan
The user's approval of one revision of the plan document SHALL be the only start
of a plan (`plan-documents`, "Approval of a revision", "Only the user approves",
"Refused approval", "Check at the approval", "One write for an approval", "Task
from a plan", "Draft on the worker of a far host", "Approval as the only start
of a plan", "Record of the approved revision", "News of the start").

#### Scenario: No approval
- **WHEN** the plan document is written and not approved
- **THEN** nothing starts

### Requirement: Tasks of an approval
The approval of the plan document SHALL create the tasks.

#### Scenario: An approval
- **WHEN** the user approves a revision
- **THEN** its tasks are created

### Requirement: Active goal at an approval
The approval of the plan document SHALL move the goal to `active`.

#### Scenario: An approval
- **WHEN** the user approves a revision
- **THEN** the goal is `active`

### Requirement: Start of the tasks at an approval
The approval of the plan document SHALL start every task.

#### Scenario: An approval
- **WHEN** the user approves a revision
- **THEN** every task starts

### Requirement: End of plan mode at an approval
The approval of the plan document SHALL end the plan mode that the orchestrator
planned in (`acp-runtime`, "Mode after the approval").

#### Scenario: The approval
- **GIVEN** an orchestrator in plan mode
- **WHEN** the user approves the plan
- **THEN** the orchestrator is back in its own mode

### Requirement: No approval tool for the orchestrator
The orchestrator SHALL have no tool for the approval.

#### Scenario: The tools of the seat
- **WHEN** the orchestrator's tools are listed
- **THEN** none starts a plan

### Requirement: No task on a goal in planning
A goal in `planning` SHALL take no task: `POST /v1/goals/{id}/tasks` answers 409
to the orchestrator, the app and the CLI alike, and the refusal names the plan
document.

#### Scenario: A task before the approval
- **GIVEN** a goal in `planning`
- **WHEN** the orchestrator or the user posts a task
- **THEN** it answers 409 and names the plan document

#### Scenario: A task after the approval
- **WHEN** the plan is approved and a task is posted
- **THEN** it is accepted

### Requirement: Held task of an earlier release
A task that a goal in planning holds from an earlier release SHALL stay
`pending` until the approval, which starts it: the daemon reconciles the tasks
of active goals alone.

#### Scenario: A held task
- **GIVEN** a goal in planning that holds a task
- **WHEN** the daemon reconciles
- **THEN** the task waits and starts only with the approval

### Requirement: Changes to a running plan
On an active goal, `create_task`, `update_task` and `cancel_task` SHALL change
the plan that runs.

#### Scenario: A change
- **GIVEN** an active goal
- **WHEN** the orchestrator calls one of them
- **THEN** the running plan changes

### Requirement: Orchestrator after the hand-off
The plan SHALL be a hand-off, not an ending: the orchestrator stays up for the
rest of the goal. It is what the user talks to about work already running.

#### Scenario: An active goal
- **GIVEN** an active goal with tasks under way and none that needs a decision
- **WHEN** a scheduler pass runs on it
- **THEN** the orchestrator is kept, nothing is typed to it, and it is not let
  go

#### Scenario: An idle orchestrator
- **WHEN** the orchestrator is idle for the whole goal
- **THEN** it stays up

#### Scenario: Work that waits
- **GIVEN** a goal with its orchestrator
- **WHEN** the goal is not yet over, also after the approval of its plan
- **THEN** work waits on the orchestrator

### Requirement: No message at the hand-off
Nothing SHALL be sent to the orchestrator for the hand-off itself.

#### Scenario: The hand-off
- **WHEN** the user approves the plan
- **THEN** no prompt is sent to the orchestrator for it

### Requirement: Wake of the orchestrator
The daemon SHALL wake the orchestrator when its tasks need a decision that no
column's agent can make: a task that failed, a task that has gone quiet, or a
goal with nothing left to do.

#### Scenario: A failed task
- **WHEN** a task fails
- **THEN** the orchestrator is woken

#### Scenario: Nothing left to do
- **WHEN** all tasks of a goal have landed
- **THEN** the orchestrator is woken

#### Scenario: The nudge
- **WHEN** the daemon nudges the orchestrator
- **THEN** the nudge fits planning or the goal under way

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
- **GIVEN** a goal whose tasks are running
- **WHEN** the daemon reconciles
- **THEN** the orchestrator is left alone

### Requirement: Posts from the agents
Any agent SHALL be able to post to the orchestrator about anything that it needs
to know, and the post arrives as a turn (`posts-to-a-session`).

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
For each failed task the orchestrator SHALL retry, rewrite or cancel it.

#### Scenario: A failed task
- **WHEN** the orchestrator handles it
- **THEN** it retries, rewrites or cancels it

#### Scenario: The attention prompt
- **WHEN** the attention prompt of a goal is read
- **THEN** it names the three choices for each task and what ends the goal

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

### Requirement: Completion by complete_goal
`complete_goal` SHALL end the goal.

#### Scenario: The orchestrator
- **GIVEN** a goal whose tasks are all done
- **WHEN** the orchestrator calls `complete_goal`
- **THEN** the goal is completed

#### Scenario: A second completion
- **GIVEN** a completed goal
- **WHEN** `complete_goal` is called again
- **THEN** it is refused, since only an active goal completes

### Requirement: Judgement of a met goal
The daemon SHALL NOT judge whether a goal is met, which is a judgement about the
work.

#### Scenario: Every task ended
- **GIVEN** a goal whose tasks all ended
- **WHEN** nobody calls `complete_goal`
- **THEN** the daemon does not complete it

### Requirement: Refusal of an early completion
The daemon SHALL refuse `complete_goal` while any task is not terminal, which is
the part that it can see.

#### Scenario: A task still going
- **WHEN** `complete_goal` is called while a task is going
- **THEN** it is refused and names the task

#### Scenario: A cancelled task
- **GIVEN** a goal whose other tasks are done and one is cancelled
- **WHEN** `complete_goal` is called
- **THEN** it is accepted

### Requirement: Completion by the user
The user MAY make the same call, and SHALL NOT be required to make it: a goal
whose orchestrator will not start is still one that they can close.

#### Scenario: The user
- **GIVEN** an `active` goal of the user whose tasks are all terminal
- **WHEN** the user completes it
- **THEN** it is completed

#### Scenario: A lower agent
- **WHEN** an agent below the orchestrator calls `complete_goal`
- **THEN** it is refused

### Requirement: Completion in the skill
The `orchestration` skill SHALL close the goal when every task is done.

#### Scenario: The skill text
- **WHEN** the `orchestration` skill is read
- **THEN** it says to close the goal when every task is done

### Requirement: Start of a linked goal
A linked goal SHALL start `active` without an orchestrator session.

#### Scenario: A new linked goal
- **WHEN** a linked goal is created
- **THEN** it is `active` and has no orchestrator session

### Requirement: Task posts to a linked goal
A linked goal SHALL accept `POST /v1/goals/{id}/tasks` without a session header.

#### Scenario: A post with no header
- **WHEN** a task is posted to a linked goal without a session header
- **THEN** it is accepted

### Requirement: Scheduling of a linked task
The daemon SHALL schedule each new task of a linked goal immediately, as on a
goal whose plan is approved.

#### Scenario: A new task
- **WHEN** a task is posted to a linked goal
- **THEN** it starts at once

### Requirement: Plan mode
The orchestrator SHALL plan in the plan mode of its agent, where the agent has
one (`acp-runtime`, "Plan mode of a planning orchestrator").

#### Scenario: An agent with plan mode
- **GIVEN** an orchestrator whose agent has a plan mode
- **WHEN** it starts to plan
- **THEN** it plans in plan mode

### Requirement: Plan mode text of the briefing
The orchestrator briefing SHALL say that it plans in plan mode, that the Ariadne
tools are permitted there, and that the user's approval ends plan mode. Claude
Code's plan mode tells the model to change nothing, and the model would refuse a
tool such as `write_plan` by itself.

#### Scenario: The briefing
- **WHEN** the orchestrator is briefed
- **THEN** the briefing explains plan mode and permits the Ariadne tools

### Requirement: No call of ExitPlanMode
The orchestrator briefing SHALL say not to call `ExitPlanMode`. An ACP
permission answer carries no reason, so the briefing carries the instruction.

#### Scenario: The briefing
- **WHEN** the orchestrator is briefed
- **THEN** it says not to call `ExitPlanMode`

### Requirement: Permission for the Ariadne tools
While the goal is in planning, the daemon SHALL allow the request for a tool of
Ariadne's server in every repository permission mode (`acp-runtime`, "Ariadne
tool of a planning orchestrator"). Claude Code asks permission for each MCP tool
that is not read-only, and an allow rule or a `PreToolUse` hook does not change
that.

#### Scenario: Every permission mode
- **GIVEN** a planning orchestrator
- **WHEN** it calls an Ariadne tool in any permission mode
- **THEN** the request is allowed and `ask` asks the user nothing for it

### Requirement: No read-only hint
No Ariadne tool SHALL carry `readOnlyHint`, for any seat. The hint would have to
mark tools that change Ariadne's state, and Claude Code reads the tool list once
and ignores `notifications/tools/list_changed`, so such a hint would stay after
the approval.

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
The `orchestration` skill SHALL keep the planning craft in plain words: explore,
ask one question at a time, split into tracer tasks, write the four sections of
a ticket, write the whole plan document, and run the plan to its end.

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

### Requirement: Question before a spec
The orchestrator seat text SHALL ask the user before it agrees to a spec.

#### Scenario: An agent's spec
- **WHEN** an agent asks the orchestrator to agree to a spec
- **THEN** the seat text makes it ask the user first

### Requirement: Terms of the seat text
The orchestrator seat text SHALL tie a stage to a column and your instructions
to the briefing.

#### Scenario: The seat text
- **WHEN** the seat text is read
- **THEN** it ties stages to columns and instructions to the briefing

### Requirement: Steps of the supplement
The supplement SHALL hold the call of each step, in the order of the steps: the
hosts (`list_hosts`), the skills (`list_skills`), the models (`list_models`),
`read_plan` and `write_plan`, the end of the turn after a write with no
problems, the form of the document, `get_task` before a post, the posts, the
relay of each question an agent asks of the user and of the answer, the failed
tasks and `complete_goal`.

#### Scenario: The order
- **WHEN** the supplement is read
- **THEN** it holds the call of each step in that order
- **AND** it ends the turn after a clean write, reads a task with `get_task` and
  relays an agent's question

#### Scenario: The form
- **WHEN** the form of the plan document in the supplement is parsed
- **THEN** the daemon reads it

### Requirement: Model rules of the supplement
The supplement (see "Owner of each Ariadne rule") SHALL hold every model rule of
the staffing: the ranks, `local`, and different ACP agents for the coding and
review columns.

#### Scenario: The ranks
- **WHEN** the supplement is read
- **THEN** it keeps each choice within its column's ranks

### Requirement: Review of an edited document
When the user sends an edited plan document back for review (`plan-documents`,
"Send back for review", "Refused send back", "Content of a send back", "Event of
a review that starts", "End of a review"), the `orchestration` skill SHALL keep
the user's edits and repair only what those edits broke.

#### Scenario: An edited plan
- **WHEN** the user sends an edited plan back
- **THEN** the edits are kept and only what they broke is repaired

### Requirement: Question in a review
Where an edit opens a point that the user must decide, the orchestrator SHALL
ask with the question tool using the parts of a question (see "Form of a
question").

#### Scenario: An open decision
- **WHEN** an edit opens a point that the user must decide
- **THEN** the orchestrator asks a question card

### Requirement: New revision after a review
Where a review finds a problem, the orchestrator SHALL write a new revision that
fixes it.

#### Scenario: A problem
- **WHEN** the review finds a problem
- **THEN** a new revision fixes it

### Requirement: List of the changes
Where a review fixes a problem, the orchestrator SHALL list each change with its
reason in the conversation.

#### Scenario: A fix
- **WHEN** a new revision is written
- **THEN** the conversation lists each change with its reason

### Requirement: No revision without a problem
Where a review finds no problem, the orchestrator SHALL write no revision.

#### Scenario: A good document
- **WHEN** the review finds no problem
- **THEN** no revision is written

### Requirement: Report of no problem
Where a review finds no problem, the orchestrator SHALL tell the user that the
document has no problem.

#### Scenario: A good document
- **WHEN** the review finds no problem
- **THEN** the user is told that the document has no problem
