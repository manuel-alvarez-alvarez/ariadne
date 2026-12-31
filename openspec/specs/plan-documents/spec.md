# Plan documents

## Purpose

A goal in planning holds one plan document. The document is one Markdown text.
It holds the decisions of the plan and one section for each task. The user and
the orchestrator edit the same document, and the daemon checks each save. The
user approves one revision. The daemon then creates the tasks of that revision
and starts the goal.

The plan document is not the plan of an agent. That plan is the checklist that
an agent keeps for its own work (`trajectory`).

### Scope

In scope:

- The format, the revisions and the check of a save.
- The approval, and the send back for review.
- The four routes and the event.
- The Plan tab in the session of the orchestrator, with its Changes view.

Out of scope:

- A change of the document after the approval.
- A note with a send back.
- A review on each save.
- The prompts and the skill of the orchestrator (`planning-a-goal`).
- The shapes of the tools `read_plan` and `write_plan` (`mcp-tool-surface`).

## Requirements

### Requirement: Document format
A plan document MUST have this format.

```
# Plan: <goal title>

## Summary
## Decisions

## Task <key>: <title>
Repository: <name>
Host: <name>
Depends on: <key>, <key>

### Objective
### Criteria
### Interfaces
### Out of scope
### Agents
#### <column>
Model: <agent>:<model>
Effort: <effort>
Skills: <skill>, <skill>
Brief: <text>
```

#### Scenario: A whole document
- **WHEN** the daemon reads a document that has each part of the format
- **THEN** the document gives its tasks, with their tickets, agents and dependencies
- **AND** the daemon finds no problem

### Requirement: Document title
The document MUST have one title, `# Plan: <goal title>`. The title MUST come
before each section.

#### Scenario: An empty document
- **WHEN** the daemon checks an empty document
- **THEN** the absent title is a problem

#### Scenario: A title in a different form
- **WHEN** the first heading is `# Ship the widget`, or `# Plan:` with no goal title
- **THEN** the title is a problem

### Requirement: Summary and Decisions sections
The sections `## Summary` and `## Decisions` MUST follow the title. They MUST
be in this order, and each one MUST be there one time. Both headings are
required. Their text can be empty.

#### Scenario: An absent section
- **WHEN** the document has no `## Summary` or no `## Decisions`
- **THEN** the absent section is a problem

#### Scenario: A repeated or misplaced section
- **WHEN** a section is there two times, or stands after a section that it must precede
- **THEN** that section is a problem

#### Scenario: A section with no text
- **WHEN** both headings are present and one of them has no text
- **THEN** the daemon finds no problem in that section

### Requirement: Task sections
Each task MUST be one section, `## Task <key>: <title>`. The task sections MUST
come after `## Summary` and `## Decisions`. The document MUST have one task or
more.

#### Scenario: A document with no task
- **WHEN** the document has no task section
- **THEN** the absent task is a problem

#### Scenario: A task heading in a different form
- **WHEN** a task heading is `## Task store`, with no title
- **THEN** the heading is a problem

### Requirement: Task keys
A task key MUST be lowercase letters, digits and single hyphens. It MUST have
32 characters at most. Each key MUST be unique in the document.

#### Scenario: A key in a different form
- **WHEN** a key has a capital letter, a space or 33 characters
- **THEN** the task heading is a problem

#### Scenario: A repeated key
- **WHEN** two tasks have the same key
- **THEN** the second task heading is a problem

### Requirement: Task fields
The fields of a task MUST stand between its heading and its Objective section.
They are `Repository:`, `Host:` and `Depends on:`. Each field is optional, and
their order is free.

#### Scenario: A task with no fields
- **WHEN** a task has no field between its heading and its Objective section
- **THEN** the absent fields are no problem of the format

#### Scenario: A line that is no field
- **WHEN** a line `Hosts: build-1` stands between the task heading and its Objective section
- **THEN** that line is a problem

### Requirement: Task dependencies
`Depends on:` MUST be a list of the keys of other tasks. A task MUST NOT depend
on itself. The dependencies MUST NOT make a cycle.

#### Scenario: An unknown key
- **WHEN** a task depends on a key that no task has
- **THEN** the field is a problem

#### Scenario: A task that depends on itself
- **WHEN** a task names its own key in `Depends on:`
- **THEN** the field is a problem

#### Scenario: A cycle
- **WHEN** two tasks depend on each other
- **THEN** the cycle is a problem

### Requirement: Sections of a task
A task MUST have the sections Objective, Criteria, Interfaces, Out of scope and
Agents. They MUST be in this order, and each one MUST be there one time. All
five headings are required. Objective and Criteria MUST have text. The text of
the other sections is optional.

#### Scenario: An absent, repeated or misplaced section
- **WHEN** a section of a task is absent, is there two times, or is not in its order
- **THEN** that section is a problem

#### Scenario: A required text that is absent
- **WHEN** Objective or Criteria has no text
- **THEN** the empty section is a problem

#### Scenario: An optional text that is absent
- **WHEN** Interfaces has its heading and no text
- **THEN** the daemon finds no problem in that section

### Requirement: Agent entries
Each agent MUST be one entry under Agents, `#### <column>`. The column MUST be
the id of a workflow column (`workflows`). A task MUST name each column one
time at most.

#### Scenario: A repeated column
- **WHEN** a task has two entries for the same column
- **THEN** the second entry is a problem

#### Scenario: Text before the first entry
- **WHEN** a line of text stands between `### Agents` and the first entry
- **THEN** that line is a problem

### Requirement: Agent fields
The fields of an agent MUST be `Model:`, `Effort:`, `Skills:` and `Brief:`. Only
`Model:` is required. An agent that names no skills MUST take the skills of its
column.

#### Scenario: An agent with no model
- **WHEN** an agent has no `Model:`
- **THEN** the entry of the agent is a problem

#### Scenario: A model field with no value
- **WHEN** an agent has a `Model:` that is empty
- **THEN** the field is a problem

#### Scenario: An agent that names no skills
- **WHEN** an agent has no `Skills:`
- **THEN** the agent takes the skills of its column

### Requirement: Agent brief
`Brief:` MUST be the last field of an agent. Its text MUST be the rest of that
line and each line up to the next heading. A brief can thus have many lines.

#### Scenario: A brief with many lines
- **WHEN** paragraphs and a list follow a `Brief:` line before the next heading
- **THEN** all those lines are the brief of the agent

### Requirement: Field values
A field MUST stand on one line, except the brief. A field that is present MUST
have a value, and it MUST be there one time. A list MUST have commas between its
names, and it MUST have each name one time.

#### Scenario: A field with no value
- **WHEN** a field is present and has no value
- **THEN** the field is a problem

#### Scenario: A repeated field
- **WHEN** an agent or a task has the same field two times
- **THEN** the second field is a problem

#### Scenario: A list with a repeated or empty name
- **WHEN** a list has one name two times, or ends with a comma
- **THEN** the list is a problem

### Requirement: Headings
A heading MUST start with one to four `#` characters and a space. Three spaces
at most can stand before it. A line in a fenced code block MUST NOT be a
heading.

#### Scenario: A heading in a code block
- **WHEN** a fenced code block in Criteria has the line `## Task fake: not a task`
- **THEN** the line is text of Criteria
- **AND** the document gets no task from it

### Requirement: Headings that are text
These headings MUST be text, not structure:

- a `###` or a `####` in Summary and Decisions
- a `####` in a task section other than Agents
- each heading of level five and six.

Each other heading that the format does not name MUST be a problem.

#### Scenario: A heading below the headings of the format
- **WHEN** Summary has a `###` heading, or Objective has a `####` heading
- **THEN** the heading is text of its section
- **AND** the daemon finds no problem in it

#### Scenario: An unknown heading
- **WHEN** the document has a section `## Choices`, or a task has a section `### Notes`
- **THEN** that heading is a problem

### Requirement: Code blocks and text outside sections
A code block MUST have an end. Text that is in no section MUST be a problem.

#### Scenario: A code block with no end
- **WHEN** a code block starts and has no end
- **THEN** the first line of the code block is a problem

#### Scenario: Text in no section
- **WHEN** a line of text stands between the title and `## Summary`
- **THEN** that line is a problem

### Requirement: Fields of a task creation
The document MUST be able to express each field that `create_task` accepts. The
ticket sections MUST be the description of the task.

#### Scenario: A task with each field
- **WHEN** a task names its repository, host, dependencies and agents, and has its ticket sections
- **THEN** the document gives each of those values
- **AND** the ticket sections give the description of the task

### Requirement: Revisions
Each save MUST be a revision. A goal MUST count its revisions from 1. A revision
MUST have its author, `user` or `orchestrator`, its text and its problems. A
revision MUST NOT change later.

#### Scenario: Two saves by two authors
- **WHEN** the orchestrator saves a document, and the user then saves an edit of it
- **THEN** the first save is revision 1 with the author `orchestrator`
- **AND** the second save is revision 2 with the author `user`
- **AND** the text of revision 1 does not change

### Requirement: Life of a revision
Each revision MUST stay readable, also after the goal leaves planning. A
revision MUST go away with its goal.

#### Scenario: An older revision
- **WHEN** a client reads revision 1 after the save of revision 2
- **THEN** the daemon gives the text and the author of revision 1

#### Scenario: A goal that left planning
- **WHEN** a client reads the document of a goal that is not in planning
- **THEN** the daemon gives the last revision

### Requirement: Base revision of a save
A save MUST name its base revision. The base is the revision that the edit
started from, or 0 for the first save. The daemon MUST refuse a save with 409
when its base is not the last revision. Of two saves on one base, the daemon
MUST store one.

#### Scenario: Two saves on one base
- **WHEN** two saves name the last revision as their base, and nothing else refuses them
- **THEN** the daemon stores one of them
- **AND** the other save gets 409

#### Scenario: A stale base
- **WHEN** a save names base revision 0 and the last revision is 1
- **THEN** the save gets 409
- **AND** the last revision stays 1

### Requirement: Authors of a save
The daemon MUST accept a save only from the user and from the orchestrator of the
goal. Each other session MUST get 403.

#### Scenario: A save by a different session
- **WHEN** a task agent, or the orchestrator of a different goal, saves the document
- **THEN** the save gets 403
- **AND** the document does not change

### Requirement: Saves only in planning
The daemon MUST refuse a save with 409 when the goal is not in planning.

#### Scenario: A save after planning
- **WHEN** the user saves the document of a goal that is not in planning
- **THEN** the save gets 409
- **AND** the last revision stays readable

### Requirement: Line breaks
The daemon MUST store each line break of a text as one newline character.

#### Scenario: A text with different line breaks
- **WHEN** a save has carriage returns in its line breaks
- **THEN** the stored text has one newline character for each line break
- **AND** the line number of each problem agrees with the stored text

### Requirement: Check of a save
The daemon MUST check each save. It MUST give each problem its one-based line
and a message, in the order of the lines. One problem MUST NOT hide the others.
The one exception is a later check that needs the value that is wrong.

#### Scenario: Many problems in one save
- **WHEN** a save has a problem on each of five lines
- **THEN** the check gives all five problems, in the order of their lines

### Requirement: Problems stay with their revision
The daemon MUST store a document that has problems. The problems MUST stay with
the revision. The daemon MUST NOT check an old revision again.

#### Scenario: A save with problems
- **WHEN** the user saves a document with problems, and then saves a repaired document
- **THEN** the daemon stores both revisions
- **AND** the first revision keeps its problems
- **AND** the second revision has no problem

### Requirement: Same check as a task creation
The check MUST ask what a task creation asks, as the author of the save. These
rules set what a task creation asks: `planning-a-goal`,
`models-effort-and-pins`, `skills-and-staffed-agents`, `workflows` and `hosts`.
What `POST /v1/goals/{goal_id}/tasks` refuses MUST be a problem.

#### Scenario: A value that a task creation refuses
- **WHEN** a task of the document has a value that a task creation refuses
- **THEN** that value is a problem in the same words as the refusal

### Requirement: Line of a problem
A problem MUST stand on the line that causes it. A part that is missing MUST
stand on the heading of its task or agent, or on the title.

#### Scenario: A wrong value
- **WHEN** a field has a value that is wrong
- **THEN** the problem stands on the line of that field

#### Scenario: A missing part
- **WHEN** an agent has no `Model:`
- **THEN** the problem stands on the heading of that agent

### Requirement: Repository of a task
`Repository:` MUST name a repository of the goal. It can use the id, the path or
the folder of the path. It can also use the name on the forge, alone or as
`owner/name`. A name that two repositories of the goal have MUST be a problem. A
goal with one repository needs no name. A goal with more repositories MUST have
a name in each task.

#### Scenario: Each form of a name
- **WHEN** a task uses one of the permitted forms, and one repository of the goal has that name
- **THEN** the daemon finds no problem in the name

#### Scenario: A name that two repositories have
- **WHEN** two repositories of the goal have the name that a task uses
- **THEN** the field is a problem

#### Scenario: No name in a goal with two repositories
- **WHEN** the goal has two repositories and a task names none
- **THEN** the task is a problem

### Requirement: One agent for each column
Each column that takes an agent MUST have one. A column that runs in the session
of another column MUST NOT take an agent (`workflows`).

#### Scenario: A column with no agent
- **WHEN** a task has no entry for a column that takes an agent
- **THEN** the task is a problem

#### Scenario: A column in the session of another column
- **WHEN** a task has an entry for a column that runs in the session of another column
- **THEN** that entry is a problem

### Requirement: Skills of an agent
The skills of an agent MUST be the skills that it would load. These are the
named skills or the skills of its column. They include the skills of each column
that runs in its session. Each skill MUST be in the skill catalog, and a task
agent MUST be able to load it (`skills-and-staffed-agents`).

#### Scenario: A skill that is not in the catalog
- **WHEN** an agent names a skill that the catalog does not have
- **THEN** the skill is a problem

#### Scenario: A skill that a task agent cannot load
- **WHEN** an agent names a skill that no task agent can load
- **THEN** the skill is a problem

### Requirement: Check of a task on the local host
The daemon MUST check a task with `Host: local` against itself. It MUST accept a
hand-typed model that the catalog does not list, as in a task creation. The
orchestrator MUST NOT name a model that is off. The user can name one.

#### Scenario: A model that the catalog does not list
- **WHEN** a task with `Host: local` names a hand-typed model that the catalog does not list
- **THEN** the daemon finds no problem in the model

#### Scenario: A model that is off
- **WHEN** a task with `Host: local` names a model that is off
- **THEN** the model is a problem in a save by the orchestrator
- **AND** the model is no problem in a save by the user

### Requirement: Check of a task on a far host
The daemon MUST check a task that names a far host against that host. The host
MUST be ready, MUST take far tasks and MUST hold the repository. The catalogs of
that host MUST have the skills, the models and the efforts. The models MUST be
turned on there.

#### Scenario: A host that is not ready
- **WHEN** a task names a far host that is not ready
- **THEN** the `Host:` line is a problem

#### Scenario: A host without the repository
- **WHEN** a task names a far host that does not hold its repository
- **THEN** the `Host:` line is a problem

#### Scenario: A catalog that lacks a value
- **WHEN** the catalog of the far host lacks a model that a task names
- **THEN** the model is a problem

#### Scenario: A model that is off on the far host
- **WHEN** a task names a far host, and its model is off on that host
- **THEN** the model is a problem, also in a save by the user

#### Scenario: A skill that only the far host has
- **WHEN** a task on a far host names a skill that only that host has
- **AND** a task agent can load the skill
- **THEN** the daemon finds no problem in the skill

### Requirement: Check of a task with no host
A task that names no host MUST need one host that can run all its models. A held
host counts too (`hosts`). Where no host can run them all, each model that no
host runs MUST be a problem. Where each model alone has a host, the task MUST be
the problem.

#### Scenario: All models on one far host
- **WHEN** a task names no host, and one far host can run all its models
- **THEN** the daemon finds no problem in its models

#### Scenario: A model that no host runs
- **WHEN** a task names no host, and no host runs one of its models
- **THEN** that model is a problem

#### Scenario: Models on different hosts
- **WHEN** a task names no host, each of its models has a host, and no host can run them all
- **THEN** the task is the problem

### Requirement: Efforts of a task with no host
The daemon MUST check the efforts of a task that names no host where this daemon
can run its models. Where only a far host can run them, that host MUST check the
efforts when it gets the task.

#### Scenario: Models that this daemon can run
- **WHEN** this daemon can run the models of a task with no host, and an effort is wrong
- **THEN** the effort is a problem

#### Scenario: Models that only a far host can run
- **WHEN** only a far host can run the models of a task with no host
- **THEN** the check of the save does not check the efforts
- **AND** the far host checks them when it gets the task

### Requirement: Read of a plan document
`GET /v1/goals/{id}/plan` MUST give the `PlanDocumentDto`. The query
`?revision=<n>` MUST select an older revision. The answer for a revision that
does not exist MUST be 404.

#### Scenario: The fields of the answer
- **WHEN** a client reads the plan document
- **THEN** the answer has these fields:
  - `goal_id`, `revision`, `author` and `text`
  - `problems`, each with `line` and `message`
  - `approved_revision` (see "Approved revision")
  - `other_author_revision`, the highest earlier revision that the other author saved, or null
  - `review`, the live review state (see "Live review state"), or null

#### Scenario: An older revision by number
- **WHEN** a client reads the document with `?revision=1` and the last revision is 2
- **THEN** the answer gives revision 1

#### Scenario: The last revision of the other author
- **WHEN** the orchestrator saved revision 1, and the user saved revisions 2 and 3
- **THEN** `other_author_revision` is 1 for revisions 2 and 3
- **AND** it is null for revision 1

#### Scenario: An unknown revision
- **WHEN** a client reads a revision that does not exist
- **THEN** the answer is 404

### Requirement: Read before the first save
Before the first save, the route MUST give revision 0, an empty text, no author
and no problems.

#### Scenario: A goal with no document
- **WHEN** a client reads the document of a goal that has no save
- **THEN** the answer has revision 0, an empty text, no author and no problems

### Requirement: Save route
`PUT /v1/goals/{id}/plan` MUST take `text` and `base_revision`. It MUST give the
same shape as the read.

#### Scenario: A stored save
- **WHEN** the user sends `text` and `base_revision`, and the daemon stores the save
- **THEN** the answer is the `PlanDocumentDto` of the new revision

### Requirement: Event of a save
Each save MUST publish one `plan_document_updated` event with the whole
`PlanDocumentDto`. The event MUST have the scope of the goal. A refused save
MUST NOT publish an event.

#### Scenario: One save
- **WHEN** the daemon stores a save
- **THEN** the stream gives one `plan_document_updated` event with the scope of the goal
- **AND** the event has the whole document

#### Scenario: A refused save
- **WHEN** the daemon refuses a save
- **THEN** the stream gives no event for it

### Requirement: Plan tab
The session view of the orchestrator of a goal MUST have a Plan tab
([[015:25]]). Each other session MUST NOT have it.

#### Scenario: The session of an orchestrator
- **WHEN** the user opens the session of the orchestrator of a goal
- **THEN** the session view has a Plan tab

#### Scenario: A different session
- **WHEN** the user opens the session of a task agent
- **THEN** the session view has no Plan tab

### Requirement: Content of the Plan tab
The tab MUST show the rendered document, the revision number, the author and the
number of problems. It MUST list each problem with its line.

#### Scenario: A revision with problems
- **WHEN** the tab shows a revision with problems
- **THEN** it shows the rendered document, its revision, its author and the number of problems
- **AND** it lists each problem with its line

#### Scenario: Two equal problems on one line
- **WHEN** two problems of one line have the same message
- **THEN** the list shows both

### Requirement: Edit mode
The tab MUST offer Edit while the goal is in planning. Edit mode MUST show the
text and mark each problem at its line. The mark MUST move with its line while
the text changes.

#### Scenario: A new line above a problem
- **WHEN** the user adds a line above a marked line
- **THEN** the mark moves with its line

#### Scenario: A goal that is not in planning
- **WHEN** the goal is not in planning
- **THEN** the tab offers no Edit

### Requirement: Save in the editor
Save MUST write a new revision on the revision that the edit started from. The
editor MUST stay open on the new revision. A refused save MUST show the reason
and keep the draft.

#### Scenario: The first revision
- **WHEN** the goal has no document, and the user writes one and saves it
- **THEN** the daemon stores revision 1

#### Scenario: A save that the daemon stores
- **WHEN** the user saves an edit, and the daemon stores it
- **THEN** the save names the revision that the edit started from
- **AND** the editor stays open on the new revision

#### Scenario: A save that the daemon refuses
- **WHEN** the daemon refuses a save
- **THEN** the tab shows the reason
- **AND** the draft stays

### Requirement: Saves by a different author
The tab MUST show a save by a different author without a reload. A draft with no
edit MUST follow it too.

#### Scenario: A save elsewhere
- **WHEN** a different author saves while the tab is open and has no edit
- **THEN** the tab shows the new revision without a reload
- **AND** an open draft shows the new text

#### Scenario: An event that comes late
- **WHEN** an event brings an older revision than the one on screen
- **THEN** the tab keeps the newer revision

### Requirement: Draft with edits
A draft with edits MUST stay when the document changes elsewhere. The tab MUST
then offer "Load new version" and "Keep my draft". Save MUST be off until the
user chooses.

#### Scenario: Keep my draft
- **WHEN** the user selects "Keep my draft"
- **THEN** the draft goes on the new revision
- **AND** the next save replaces the text of that revision

#### Scenario: Load new version
- **WHEN** the user selects "Load new version"
- **THEN** the tab shows the text of the new revision in place of the draft

#### Scenario: The refusal of an earlier save
- **WHEN** the tab shows the refusal of a save on an old revision, and the user chooses
- **THEN** the refusal goes away

### Requirement: Life of a draft
A draft MUST stay while the user looks at another tab or screen. The draft is
lost when the app closes. When the goal leaves planning, the draft MUST stay
readable, and the user MUST NOT be able to save it.

#### Scenario: A visit to another tab
- **WHEN** the user opens another tab and comes back
- **THEN** the draft and its marks are there

#### Scenario: A goal that leaves planning
- **WHEN** the goal leaves planning while a draft with edits is open
- **THEN** the draft stays readable
- **AND** the user cannot save it

### Requirement: Scroll and wrap
The document and the editor MUST scroll inside the pane. A long line MUST wrap.

#### Scenario: A long document with a long line
- **WHEN** the document is longer than the pane and has a line that is wider than the pane
- **THEN** the document and the editor scroll inside the pane
- **AND** the long line wraps

### Requirement: Approval route
`POST /v1/goals/{id}/plan/approve` MUST take `revision`. It MUST give the
`status` of the goal and the `tasks` that it created. Each task MUST have its
`key` and its `id`. The tasks MUST be in the order of the document.

#### Scenario: An approval of two tasks
- **WHEN** the user approves a revision with two tasks, and the approval succeeds
- **THEN** the answer has the status `active`
- **AND** the answer has both tasks, each with its key and its id, in the order of the document

### Requirement: Only the user approves
The daemon MUST accept an approval only from the user. The orchestrator and each
other session MUST get 403.

#### Scenario: An approval by an agent
- **WHEN** the orchestrator or a task agent approves a revision
- **THEN** the approval gets 403
- **AND** the goal does not start

### Requirement: Refused approvals
The daemon MUST refuse an approval with 409 in each of these conditions:

- the goal is not in planning
- the goal has no document
- the revision is not the last one
- the document has no task
- the revision has problems.

A refused approval MUST NOT change anything.

#### Scenario: A revision that cannot start the goal
- **WHEN** the user approves an old revision or a revision with problems
- **THEN** the approval gets 409
- **AND** the goal stays in planning with no new task

#### Scenario: A second approval
- **WHEN** the user approves the document of a goal that an approval started
- **THEN** the approval gets 409

### Requirement: Check at the approval
The daemon MUST check the document again at the approval. It MUST check as the
author of the save (see "Same check as a task creation"). The daemon MUST refuse
the approval where it finds a problem now. The message MUST give each problem
with its line. The problems of the revision MUST stay as they are (see "Problems
stay with their revision").

#### Scenario: A document that became wrong
- **WHEN** a revision had no problem at its save, and a later change makes one of its values wrong
- **THEN** the approval is refused, and the message gives the problem with its line
- **AND** the stored problems of the revision do not change

### Requirement: One write for an approval
One write MUST create every task, record the approval and make the goal
`active`. Where one part fails, the daemon MUST NOT make any of it. An approval
MUST run to its end, also where its caller hangs up.

#### Scenario: A part that fails
- **WHEN** one part of the write fails
- **THEN** the goal stays in planning
- **AND** the goal has no task of the approval

#### Scenario: A caller that hangs up
- **WHEN** the caller hangs up during an approval
- **THEN** the approval runs to its end

### Requirement: Tasks of an approval
A task MUST get what a task creation of the author makes of the same values.
These are the title, the agents, the dependencies, the repository and the host.
A task that names no host MUST get one when it can start (`hosts`). The
description MUST be the four ticket sections, each one under a `##` heading. A
section with no text MUST say `None`.

#### Scenario: The same values in a task creation
- **WHEN** an approval and a task creation of the same author use the same values
- **THEN** both tasks have the same title, agents, dependencies, repository and host

#### Scenario: An empty ticket section
- **WHEN** the Interfaces section of a task has no text
- **THEN** the description has `## Interfaces` with the text `None`

### Requirement: Far tasks of an approval
A task that names a far host MUST be a draft on its worker ([[037:102]],
[[037:103]], [[037:104]], [[037:105]]). The daemon MUST record each draft before
it sends it. It MUST send each draft before the write of "One write for an
approval". The daemon MUST refuse the approval where a worker refuses a draft. It
MUST then revoke the drafts of the approval, also after a stop ([[037:138]]). A
lost answer MUST NOT be a refusal.

#### Scenario: A worker that takes its draft
- **WHEN** the user approves a plan with a task on a far host, and the worker takes the draft
- **THEN** the far task is what a task creation makes on that host

#### Scenario: A worker that refuses its draft
- **WHEN** a worker refuses a draft of the approval
- **THEN** the approval is refused and creates nothing
- **AND** the daemon revokes the drafts of the approval

#### Scenario: A stop before the revoke
- **WHEN** the daemon stops after a refusal and before it revokes the drafts
- **THEN** the daemon revokes them after its next start

#### Scenario: An answer from a different worker
- **WHEN** the worker that answers is not the worker that the draft names
- **THEN** the approval is refused
- **AND** that worker gets the revoke

#### Scenario: A lost answer
- **WHEN** the answer of a worker is lost, and nothing else refuses the approval
- **THEN** the plan starts
- **AND** the follower of the host sends the same draft again

#### Scenario: A save during an approval
- **WHEN** a save is stored while the approval sends its drafts
- **THEN** the approval is refused

### Requirement: Start of a plan
The approval MUST be the only start of a plan ([[003:10]]). The scheduler MUST
start each task. Each live orchestrator session of the goal MUST leave plan mode
([[021:22]]). A task that was in the goal before MUST start too. Where such a
task has a column with no agent, the approval MUST get 409.

#### Scenario: An approval starts the tasks
- **WHEN** an approval of the user succeeds
- **THEN** the scheduler starts each task, and each task that was in the goal before
- **AND** each live orchestrator session of the goal leaves plan mode

#### Scenario: An approval during a launch
- **WHEN** an approval succeeds while the session of the orchestrator starts
- **THEN** that session leaves plan mode too

#### Scenario: An earlier task with no agent on a column
- **WHEN** a task that was in the goal before has a column with no agent
- **THEN** the approval gets 409

### Requirement: Approved revision
The daemon MUST record the approved revision. Each read of the document MUST
give it as `approved_revision`, null before the approval. The approval MUST
publish one `plan_document_updated` event with it. The daemon MUST NOT store a
save after it (see "Saves only in planning").

#### Scenario: A read after the approval
- **WHEN** a client reads the document after the approval of revision 2
- **THEN** `approved_revision` is 2
- **AND** the stream gave one `plan_document_updated` event with that value

#### Scenario: A save after the approval
- **WHEN** the user saves the document after the approval
- **THEN** the save gets 409

#### Scenario: A late event of the save
- **WHEN** the event of the save comes after the event of the approval
- **THEN** the app keeps the approval of the revision

### Requirement: News of the start
The daemon MUST tell the orchestrator one time that the plan started. The news
MUST have the id of each task beside its key. With no live orchestrator, the
news MUST wait for the next one.

#### Scenario: A live orchestrator
- **WHEN** an approval succeeds, and the orchestrator is live
- **THEN** the orchestrator gets the news one time, with the key and the id of each task

#### Scenario: No live orchestrator
- **WHEN** an approval succeeds, and no orchestrator is live
- **THEN** the next live orchestrator gets the news

### Requirement: Approve button
The Plan tab MUST have an Approve button while the goal is in planning, also in
edit mode. It MUST approve the revision on screen. It MUST be off while the tab
holds an unsaved draft, and while the revision has problems. A refusal MUST show
its reason. The tab of one goal MUST NOT show anything of the approval of
another goal.

#### Scenario: An approval from the tab
- **WHEN** the user selects Approve
- **THEN** the app approves the revision on screen

#### Scenario: An unsaved draft
- **WHEN** the tab holds an unsaved draft
- **THEN** Approve is off

#### Scenario: Problems in the revision
- **WHEN** the revision on screen has problems
- **THEN** Approve is off

#### Scenario: A refused approval
- **WHEN** the daemon refuses the approval
- **THEN** the tab shows the reason until a new revision comes

#### Scenario: The tab of another goal
- **WHEN** an approval of one goal runs or is refused, and the user opens the tab of another goal
- **THEN** that tab shows nothing of the approval

### Requirement: Plan tab after the approval
After the approval, the tab MUST show the approved revision, marked Approved. It
MUST NOT have Edit or Approve. An open draft with no edit MUST close. A draft
with edits MUST stay readable until the user discards it (see "Life of a
draft").

#### Scenario: The record of the approval
- **WHEN** the approval of the revision on screen succeeds
- **THEN** the tab shows that revision, marked Approved, with no Edit and no Approve

#### Scenario: An open draft with no edit
- **WHEN** the approval comes while a draft with no edit is open
- **THEN** the draft closes, and the tab shows the approved revision

#### Scenario: An open draft with edits
- **WHEN** the approval comes while a draft with edits is open
- **THEN** the draft stays readable until the user discards it

### Requirement: Send back route
`POST /v1/goals/{id}/plan/review` MUST take `revision`. It MUST return the live
review state, `PlanReviewDto`, with `revision` and `session_id`. The daemon MUST
accept a send back only from the user. Each other session MUST get 403.

#### Scenario: A send back by the user
- **WHEN** the user sends the last revision back, and the daemon accepts it
- **THEN** the answer has the `revision` and the `session_id` of the review

#### Scenario: A send back by an agent
- **WHEN** an agent sends a revision back
- **THEN** the send back gets 403

### Requirement: Refused send backs
The daemon MUST refuse a send back with 409 in each of these conditions:

- the goal is not in planning
- the goal has no live orchestrator session
- the goal has no document
- the revision is not the last one
- a review already runs.

#### Scenario: No live orchestrator
- **WHEN** the user sends a revision back, and the goal has no live orchestrator session
- **THEN** the send back gets 409

#### Scenario: A stale or absent document
- **WHEN** the user sends back an old revision, or the goal has no document
- **THEN** the send back gets 409

#### Scenario: A second send back
- **WHEN** the user sends a revision back while a review runs
- **THEN** the send back gets 409

### Requirement: Content of a send back
On a send back, the daemon MUST give the live orchestrator the last revision and
each problem of it. It MUST also give the unified difference from the last
revision of the orchestrator. Where the orchestrator saved none, the difference
MUST be from an empty document.

#### Scenario: An edit by the user
- **WHEN** the user edits the revision of the orchestrator, and the daemon accepts the send back
- **THEN** the orchestrator gets the last revision
- **AND** it gets the difference from its own last revision

#### Scenario: No revision of the orchestrator
- **WHEN** the orchestrator saved no revision, and the daemon accepts a send back
- **THEN** the difference is from an empty document

### Requirement: Live review state
The start of a review MUST publish one `plan_document_updated` event with the
live review state. While the review turn runs, each read of the document and
each `plan_document_updated` event MUST carry that state. The daemon MUST then
refuse a save and an approval by the user with 409. The orchestrator MUST still
be able to save new revisions during its review turn.

#### Scenario: Saves and approvals during a review
- **WHEN** the review turn runs
- **THEN** a save by the user gets 409, and an approval by the user gets 409
- **AND** the daemon stores a save by the orchestrator on the last revision

#### Scenario: A daemon restart during a review
- **WHEN** the daemon restarts and connects again to a relay that runs the review turn
- **THEN** each read and each event still carries the live review state
- **AND** the daemon still refuses a save and an approval by the user

#### Scenario: A save whose check started before the review
- **GIVEN** a save by the user whose check started before the review
- **WHEN** the review still runs at the last check of the review state, before the write
- **THEN** that save gets 409

### Requirement: End of a review
The review state MUST end when the review turn ends, when the turn fails, or
when the orchestrator session stops. The daemon MUST publish one
`plan_document_updated` event with `review: null`. Saves and approvals by the
user MUST work again.

#### Scenario: The turn ends
- **WHEN** the review turn ends
- **THEN** the stream gives one `plan_document_updated` event with `review: null`
- **AND** the user can save and approve again

#### Scenario: The turn fails
- **WHEN** the review turn fails
- **THEN** the review state ends

#### Scenario: The session stops
- **WHEN** the orchestrator session stops during a review
- **THEN** the review state ends

### Requirement: Send back button
The Plan tab MUST have a `Send back` button beside `Approve`. The button MUST be
there while the goal is in planning, also in edit mode. It MUST NOT take a note.
It MUST be off while the tab holds an unsaved draft, while a review runs, and
after approval. A refusal MUST show its reason until a new revision comes.

#### Scenario: A send back from the tab
- **WHEN** the user selects `Send back` on a revision, also one with problems
- **THEN** the app sends the revision on screen back, with no note

#### Scenario: A button that is off
- **WHEN** the tab holds an unsaved draft, a review runs, or the plan is approved
- **THEN** `Send back` is off

#### Scenario: A refused send back
- **WHEN** the daemon refuses the send back
- **THEN** the tab shows the reason until a new revision comes

### Requirement: Plan tab during a review
While a review runs, the Plan tab MUST show that state. It MUST disable `Edit`,
`Save`, `Send back` and `Approve`.

#### Scenario: A review that starts and ends
- **WHEN** a review runs, also in edit mode
- **THEN** the tab shows that state, and the four buttons are off
- **AND** the tab clears that state when the review ends

### Requirement: Changes view
A `Changes` toggle in the Plan tab MUST show the difference between two
revisions. They are the last revision and the last revision of the other author
(`other_author_revision`), read through `?revision=<n>`. The view MUST be a
single-column merge view that wraps its lines and fits a 34 rem panel. The
toggle MUST be off where the other author saved no earlier revision.

#### Scenario: Changes of the other author
- **WHEN** the user selects `Changes`, and the other author saved an earlier revision
- **THEN** the tab shows the difference between that revision and the last revision

#### Scenario: A narrow panel
- **WHEN** the panel is 34 rem wide, and the difference has long added and deleted lines
- **THEN** the lines wrap, and the view fits the panel

#### Scenario: No earlier revision of the other author
- **WHEN** the other author saved no earlier revision
- **THEN** the toggle is off
