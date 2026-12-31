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
- **GIVEN** a document that has each part of the format
- **WHEN** the daemon reads the document
- **THEN** the document gives its tasks, with their tickets, agents and dependencies
- **AND** the daemon finds no problem

### Requirement: Document title
The document MUST have one title, `# Plan: <goal title>`. The title MUST come
before each section.

#### Scenario: An empty document
- **GIVEN** a document with no text
- **WHEN** the daemon checks the document
- **THEN** the absent title is a problem

#### Scenario: A title in a different form
- **GIVEN** a document with the first heading `# Ship the widget`, or `# Plan:` with no goal title
- **WHEN** the daemon checks the document
- **THEN** the title is a problem

### Requirement: Summary and Decisions sections
The sections `## Summary` and `## Decisions` MUST follow the title. They MUST
be in this order, and each one MUST be there one time. Both headings are
required. Their text MAY be empty.

#### Scenario: An absent section
- **GIVEN** a document with no `## Summary` or no `## Decisions`
- **WHEN** the daemon checks the document
- **THEN** the absent section is a problem

#### Scenario: A repeated or misplaced section
- **GIVEN** a section that is there two times, or that stands after a section that it must precede
- **WHEN** the daemon checks the document
- **THEN** that section is a problem

#### Scenario: A section with no text
- **GIVEN** a document with both headings and no text in one of the two sections
- **WHEN** the daemon checks the document
- **THEN** the daemon finds no problem in that section

### Requirement: Task sections
Each task MUST be one section, `## Task <key>: <title>`. The task sections MUST
come after `## Summary` and `## Decisions`. The document MUST have one task or
more.

#### Scenario: A document with no task
- **GIVEN** a document with no task section
- **WHEN** the daemon checks the document
- **THEN** the absent task is a problem

#### Scenario: A task heading in a different form
- **GIVEN** a task heading `## Task store`, with no title
- **WHEN** the daemon checks the document
- **THEN** the heading is a problem

### Requirement: Task keys
A task key MUST be lowercase letters, digits and single hyphens. It MUST have
32 characters at most. Each key MUST be unique in the document.

#### Scenario: A key in a different form
- **GIVEN** a task key with a capital letter, a space or 33 characters
- **WHEN** the daemon checks the document
- **THEN** the task heading is a problem

#### Scenario: A repeated key
- **GIVEN** two tasks with the same key
- **WHEN** the daemon checks the document
- **THEN** the second task heading is a problem

### Requirement: Task fields
The fields of a task MUST stand between its heading and its Objective section.
They are `Repository:`, `Host:` and `Depends on:`. A task MAY omit each field.
The fields MAY be in any order.

#### Scenario: A task with no fields
- **GIVEN** a task with no field between its heading and its Objective section
- **WHEN** the daemon checks the document
- **THEN** the absent fields are no problem of the format

#### Scenario: A line that is no field
- **GIVEN** a line `Hosts: build-1` between a task heading and its Objective section
- **WHEN** the daemon checks the document
- **THEN** that line is a problem

### Requirement: Task dependencies
`Depends on:` MUST be a list of the keys of other tasks. A task MUST NOT depend
on itself. The dependencies MUST NOT make a cycle.

#### Scenario: An unknown key
- **GIVEN** a task that depends on a key that no task has
- **WHEN** the daemon checks the document
- **THEN** the field is a problem

#### Scenario: A task that depends on itself
- **GIVEN** a task that names its own key in `Depends on:`
- **WHEN** the daemon checks the document
- **THEN** the field is a problem

#### Scenario: A cycle
- **GIVEN** two tasks that depend on each other
- **WHEN** the daemon checks the document
- **THEN** the cycle is a problem

### Requirement: Sections of a task
A task MUST have the sections Objective, Criteria, Interfaces, Out of scope and
Agents. They MUST be in this order, and each one MUST be there one time. All
five headings are required. Objective and Criteria MUST have text. The other
sections MAY have no text.

#### Scenario: An absent, repeated or misplaced section
- **GIVEN** a section of a task that is absent, is there two times, or is not in its order
- **WHEN** the daemon checks the document
- **THEN** that section is a problem

#### Scenario: A required text that is absent
- **GIVEN** a task with no text in Objective or in Criteria
- **WHEN** the daemon checks the document
- **THEN** the empty section is a problem

#### Scenario: An optional text that is absent
- **GIVEN** a task with the heading of Interfaces and no text below it
- **WHEN** the daemon checks the document
- **THEN** the daemon finds no problem in that section

### Requirement: Agent entries
Each agent MUST be one entry under Agents, `#### <column>`. The column MUST be
the id of a workflow column (`workflows`). A task MUST name each column one
time at most.

#### Scenario: A repeated column
- **GIVEN** a task with two entries for the same column
- **WHEN** the daemon checks the document
- **THEN** the second entry is a problem

#### Scenario: Text before the first entry
- **GIVEN** a line of text between `### Agents` and the first entry
- **WHEN** the daemon checks the document
- **THEN** that line is a problem

### Requirement: Agent fields
The fields of an agent MUST be `Model:`, `Effort:`, `Skills:` and `Brief:`. Only
`Model:` is required. An agent MAY omit the others. An agent that names no
skills MUST take the skills of its column.

#### Scenario: An agent with no model
- **GIVEN** an agent with no `Model:`
- **WHEN** the daemon checks the document
- **THEN** the entry of the agent is a problem

#### Scenario: A model field with no value
- **GIVEN** an agent with a `Model:` that is empty
- **WHEN** the daemon checks the document
- **THEN** the field is a problem

#### Scenario: An agent that names no skills
- **GIVEN** an agent with no `Skills:`
- **WHEN** the daemon reads the document
- **THEN** the agent takes the skills of its column

### Requirement: Agent brief
`Brief:` MUST be the last field of an agent. Its text MUST be the rest of that
line and each line up to the next heading. A brief MAY thus have many lines.

#### Scenario: A brief with many lines
- **GIVEN** paragraphs and a list after a `Brief:` line and before the next heading
- **WHEN** the daemon reads the document
- **THEN** all those lines are the brief of the agent

### Requirement: Field values
A field MUST stand on one line, except the brief. A field that is present MUST
have a value, and it MUST be there one time. A list MUST have commas between its
names, and it MUST have each name one time.

#### Scenario: A field with no value
- **GIVEN** a field that is present and has no value
- **WHEN** the daemon checks the document
- **THEN** the field is a problem

#### Scenario: A repeated field
- **GIVEN** an agent or a task with the same field two times
- **WHEN** the daemon checks the document
- **THEN** the second field is a problem

#### Scenario: A list with a repeated or empty name
- **GIVEN** a list that has one name two times, or that ends with a comma
- **WHEN** the daemon checks the document
- **THEN** the list is a problem

### Requirement: Headings
A heading MUST start with one to four `#` characters and a space. Three spaces
at most MAY stand before it. A line in a fenced code block MUST NOT be a
heading.

#### Scenario: A heading in a code block
- **GIVEN** a fenced code block in Criteria with the line `## Task fake: not a task`
- **WHEN** the daemon reads the document
- **THEN** the line is text of Criteria
- **AND** the document gets no task from it

### Requirement: Headings that are text
These headings MUST be text, not structure:

- a `###` or a `####` in Summary and Decisions
- a `####` in a task section other than Agents
- each heading of level five and six.

Each other heading that the format does not name MUST be a problem.

#### Scenario: A heading below the headings of the format
- **GIVEN** a `###` heading in Summary, or a `####` heading in Objective
- **WHEN** the daemon checks the document
- **THEN** the heading is text of its section
- **AND** the daemon finds no problem in it

#### Scenario: An unknown heading
- **GIVEN** a section `## Choices` in the document, or a section `### Notes` in a task
- **WHEN** the daemon checks the document
- **THEN** that heading is a problem

### Requirement: Code blocks and text outside sections
A code block MUST have an end. Text that is in no section MUST be a problem.

#### Scenario: A code block with no end
- **GIVEN** a code block that starts and has no end
- **WHEN** the daemon checks the document
- **THEN** the first line of the code block is a problem

#### Scenario: Text in no section
- **GIVEN** a line of text between the title and `## Summary`
- **WHEN** the daemon checks the document
- **THEN** that line is a problem

### Requirement: Fields of a task creation
The document MUST be able to express each field that `create_task` accepts. The
ticket sections MUST be the description of the task.

#### Scenario: A task with each field
- **GIVEN** a task with its repository, host, dependencies and agents, and with its ticket sections
- **WHEN** the daemon reads the document
- **THEN** the document gives each of those values
- **AND** the ticket sections give the description of the task

### Requirement: Revisions
Each save MUST be a revision. A goal MUST count its revisions from 1. A revision
MUST have its author, `user` or `orchestrator`, its text and its problems. A
revision MUST NOT change later.

#### Scenario: Two saves by two authors
- **GIVEN** a goal in planning with no document
- **WHEN** the orchestrator saves a document, and the user then saves an edit of it
- **THEN** the first save is revision 1 with the author `orchestrator`
- **AND** the second save is revision 2 with the author `user`
- **AND** the text of revision 1 does not change

### Requirement: Life of a revision
Each revision MUST stay readable, also after the goal leaves planning. A
revision MUST go away with its goal.

#### Scenario: An older revision
- **GIVEN** a document with the last revision 2
- **WHEN** a client reads revision 1
- **THEN** the daemon gives the text and the author of revision 1

#### Scenario: A goal that left planning
- **GIVEN** a goal that has a document and is not in planning
- **WHEN** a client reads the document
- **THEN** the daemon gives the last revision

### Requirement: Base revision of a save
A save MUST name its base revision. The base is the revision that the edit
started from, or 0 for the first save. The daemon MUST refuse a save with 409
when its base is not the last revision. Of two saves on one base, the daemon
MUST store one.

#### Scenario: Two saves on one base
- **GIVEN** two saves that name the last revision as their base
- **AND** nothing else that refuses them
- **WHEN** the daemon gets both saves
- **THEN** the daemon stores one of them
- **AND** the other save gets 409

#### Scenario: A stale base
- **GIVEN** a document with the last revision 1
- **WHEN** a save names base revision 0
- **THEN** the save gets 409
- **AND** the last revision stays 1

### Requirement: Authors of a save
The daemon MUST accept a save only from the user and from the orchestrator of the
goal. Each other session MUST get 403.

#### Scenario: A save by a different session
- **GIVEN** a task agent, or the orchestrator of a different goal
- **WHEN** that session saves the document
- **THEN** the save gets 403
- **AND** the document does not change

### Requirement: Saves only in planning
The daemon MUST refuse a save with 409 when the goal is not in planning.

#### Scenario: A save after planning
- **GIVEN** a goal that has a document and is not in planning
- **WHEN** the user saves the document
- **THEN** the save gets 409
- **AND** the last revision stays readable

### Requirement: Line breaks
The daemon MUST store each line break of a text as one newline character.

#### Scenario: A text with different line breaks
- **GIVEN** a text with carriage returns in its line breaks
- **WHEN** the daemon stores a save of that text
- **THEN** the stored text has one newline character for each line break
- **AND** the line number of each problem agrees with the stored text

### Requirement: Check of a save
The daemon MUST check each save. It MUST give each problem its one-based line
and a message, in the order of the lines. One problem MUST NOT hide the others.
The one exception is a later check that needs the value that is wrong.

#### Scenario: Many problems in one save
- **GIVEN** a save with a problem on each of five lines
- **WHEN** the daemon checks the save
- **THEN** the check gives all five problems, in the order of their lines

### Requirement: Problems stay with their revision
The daemon MUST store a document that has problems. The problems MUST stay with
the revision. The daemon MUST NOT check an old revision again.

#### Scenario: A save with problems
- **GIVEN** a goal in planning, and a document with problems
- **WHEN** the user saves that document, and then saves a repaired document
- **THEN** the daemon stores both revisions
- **AND** the first revision keeps its problems
- **AND** the second revision has no problem

### Requirement: Same check as a task creation
The check MUST ask what a task creation asks, as the author of the save. These
rules set what a task creation asks: `planning-a-goal`,
`models-effort-and-pins`, `skills-and-staffed-agents`, `workflows` and `hosts`.
What `POST /v1/goals/{goal_id}/tasks` refuses MUST be a problem.

#### Scenario: A value that a task creation refuses
- **GIVEN** a task of the document with a value that a task creation refuses
- **WHEN** the daemon checks the document
- **THEN** that value is a problem in the same words as the refusal

### Requirement: Line of a problem
A problem MUST stand on the line that causes it. A part that is missing MUST
stand on the heading of its task or agent, or on the title.

#### Scenario: A wrong value
- **GIVEN** a field with a value that is wrong
- **WHEN** the daemon checks the document
- **THEN** the problem stands on the line of that field

#### Scenario: A missing part
- **GIVEN** an agent with no `Model:`
- **WHEN** the daemon checks the document
- **THEN** the problem stands on the heading of that agent

### Requirement: Repository of a task
`Repository:` MUST name a repository of the goal. It MAY use the id, the path or
the folder of the path. It MAY also use the name on the forge, alone or as
`owner/name`. A name that two repositories of the goal have MUST be a problem. A
task MAY omit the name where the goal has one repository. A goal with more
repositories MUST have a name in each task.

#### Scenario: Each form of a name
- **GIVEN** a task that uses one of the permitted forms
- **AND** one repository of the goal with that name
- **WHEN** the daemon checks the document
- **THEN** the daemon finds no problem in the name

#### Scenario: A name that two repositories have
- **GIVEN** two repositories of the goal with the name that a task uses
- **WHEN** the daemon checks the document
- **THEN** the field is a problem

#### Scenario: No name in a goal with two repositories
- **GIVEN** a goal with two repositories, and a task that names none
- **WHEN** the daemon checks the document
- **THEN** the task is a problem

### Requirement: One agent for each column
Each column that takes an agent MUST have one. A column that runs in the session
of another column MUST NOT take an agent (`workflows`).

#### Scenario: A column with no agent
- **GIVEN** a task with no entry for a column that takes an agent
- **WHEN** the daemon checks the document
- **THEN** the task is a problem

#### Scenario: A column in the session of another column
- **GIVEN** a task with an entry for a column that runs in the session of another column
- **WHEN** the daemon checks the document
- **THEN** that entry is a problem

### Requirement: Skills of an agent
The skills of an agent MUST be the skills that it would load. These are the
named skills or the skills of its column. They include the skills of each column
that runs in its session. Each skill MUST be in the skill catalog, and a task
agent MUST be able to load it (`skills-and-staffed-agents`).

#### Scenario: A skill that is not in the catalog
- **GIVEN** an agent that names a skill that the catalog does not have
- **WHEN** the daemon checks the document
- **THEN** the skill is a problem

#### Scenario: A skill that a task agent cannot load
- **GIVEN** an agent that names a skill that no task agent can load
- **WHEN** the daemon checks the document
- **THEN** the skill is a problem

### Requirement: Check of a task on the local host
The daemon MUST check a task with `Host: local` against itself. It MUST accept a
hand-typed model that the catalog does not list, as in a task creation. The
orchestrator MUST NOT name a model that is off. The user MAY name one.

#### Scenario: A model that the catalog does not list
- **GIVEN** a task with `Host: local` and a hand-typed model that the catalog does not list
- **WHEN** the daemon checks the document
- **THEN** the daemon finds no problem in the model

#### Scenario: A model that is off
- **GIVEN** a task with `Host: local` and a model that is off
- **WHEN** the daemon checks the document
- **THEN** the model is a problem in a save by the orchestrator
- **AND** the model is no problem in a save by the user

### Requirement: Check of a task on a far host
The daemon MUST check a task that names a far host against that host. The host
MUST be ready, MUST take far tasks and MUST hold the repository. The catalogs of
that host MUST have the skills, the models and the efforts. The models MUST be
turned on there.

#### Scenario: A host that is not ready
- **GIVEN** a task that names a far host that is not ready
- **WHEN** the daemon checks the document
- **THEN** the `Host:` line is a problem

#### Scenario: A host without the repository
- **GIVEN** a task that names a far host that does not hold its repository
- **WHEN** the daemon checks the document
- **THEN** the `Host:` line is a problem

#### Scenario: A catalog that lacks a value
- **GIVEN** a task that names a far host, and a model that the catalog of that host lacks
- **WHEN** the daemon checks the document
- **THEN** the model is a problem

#### Scenario: A model that is off on the far host
- **GIVEN** a task that names a far host, and a model that is off on that host
- **WHEN** the daemon checks the document
- **THEN** the model is a problem, also in a save by the user

#### Scenario: A skill that only the far host has
- **GIVEN** a task on a far host that names a skill that only that host has
- **AND** a task agent that can load the skill
- **WHEN** the daemon checks the document
- **THEN** the daemon finds no problem in the skill

### Requirement: Check of a task with no host
A task that names no host MUST need one host that can run all its models. A held
host counts too (`hosts`). Where no host can run them all, each model that no
host runs MUST be a problem. Where each model alone has a host, the task MUST be
the problem.

#### Scenario: All models on one far host
- **GIVEN** a task that names no host
- **AND** one far host that can run all its models
- **WHEN** the daemon checks the document
- **THEN** the daemon finds no problem in its models

#### Scenario: A model that no host runs
- **GIVEN** a task that names no host, and a model of it that no host runs
- **WHEN** the daemon checks the document
- **THEN** that model is a problem

#### Scenario: Models on different hosts
- **GIVEN** a task that names no host
- **AND** a host for each of its models, and no host that can run them all
- **WHEN** the daemon checks the document
- **THEN** the task is the problem

### Requirement: Efforts of a task with no host
The daemon MUST check the efforts of a task that names no host where this daemon
can run its models. Where only a far host can run them, that host MUST check the
efforts when it gets the task.

#### Scenario: Models that this daemon can run
- **GIVEN** a task that names no host, with a wrong effort
- **AND** models of that task that this daemon can run
- **WHEN** the daemon checks the document
- **THEN** the effort is a problem

#### Scenario: Models that only a far host can run
- **GIVEN** a task that names no host
- **AND** models of that task that only a far host can run
- **WHEN** the daemon checks the document
- **THEN** the check of the save does not check the efforts
- **AND** the far host checks them when it gets the task

### Requirement: Read of a plan document
`GET /v1/goals/{id}/plan` MUST give the `PlanDocumentDto`. The query
`?revision=<n>` MUST select an older revision. The answer for a revision that
does not exist MUST be 404.

#### Scenario: The fields of the answer
- **GIVEN** a goal with a plan document
- **WHEN** a client reads the plan document
- **THEN** the answer has these fields:
  - `goal_id`, `revision`, `author` and `text`
  - `problems`, each with `line` and `message`
  - `approved_revision` (see "Approved revision")
  - `other_author_revision`, the highest earlier revision that the other author saved, or null
  - `review`, the live review state (see "Live review state"), or null

#### Scenario: An older revision by number
- **GIVEN** a document with the last revision 2
- **WHEN** a client reads the document with `?revision=1`
- **THEN** the answer gives revision 1

#### Scenario: The last revision of the other author
- **GIVEN** revision 1 by the orchestrator, and revisions 2 and 3 by the user
- **WHEN** a client reads each revision
- **THEN** `other_author_revision` is 1 for revisions 2 and 3
- **AND** it is null for revision 1

#### Scenario: An unknown revision
- **GIVEN** a revision number that the document does not have
- **WHEN** a client reads that revision
- **THEN** the answer is 404

### Requirement: Read before the first save
Before the first save, the route MUST give revision 0, an empty text, no author
and no problems.

#### Scenario: A goal with no document
- **GIVEN** a goal that has no save
- **WHEN** a client reads the document of the goal
- **THEN** the answer has revision 0, an empty text, no author and no problems

### Requirement: Save route
`PUT /v1/goals/{id}/plan` MUST take `text` and `base_revision`. It MUST give the
same shape as the read.

#### Scenario: A stored save
- **GIVEN** a goal in planning
- **WHEN** the user sends `text` and `base_revision`, and the daemon stores the save
- **THEN** the answer is the `PlanDocumentDto` of the new revision

### Requirement: Event of a save
Each save MUST publish one `plan_document_updated` event with the whole
`PlanDocumentDto`. The event MUST have the scope of the goal. A refused save
MUST NOT publish an event.

#### Scenario: One save
- **GIVEN** a goal in planning
- **WHEN** the daemon stores a save
- **THEN** the stream gives one `plan_document_updated` event with the scope of the goal
- **AND** the event has the whole document

#### Scenario: A refused save
- **GIVEN** a save on a stale base
- **WHEN** the daemon refuses the save
- **THEN** the stream gives no event for it

### Requirement: Plan tab
The session view of the orchestrator of a goal MUST have a Plan tab
([[015:25]]). Each other session MUST NOT have it.

#### Scenario: The session of an orchestrator
- **GIVEN** the session of the orchestrator of a goal
- **WHEN** the user opens that session
- **THEN** the session view has a Plan tab

#### Scenario: A different session
- **GIVEN** the session of a task agent
- **WHEN** the user opens that session
- **THEN** the session view has no Plan tab

### Requirement: Content of the Plan tab
The tab MUST show the rendered document, the revision number, the author and the
number of problems. It MUST list each problem with its line.

#### Scenario: A revision with problems
- **GIVEN** a revision with problems
- **WHEN** the tab shows the revision
- **THEN** it shows the rendered document, its revision, its author and the number of problems
- **AND** it lists each problem with its line

#### Scenario: Two equal problems on one line
- **GIVEN** two problems of one line with the same message
- **WHEN** the tab lists the problems
- **THEN** the list shows both

### Requirement: Edit mode
The tab MUST offer Edit while the goal is in planning. Edit mode MUST show the
text and mark each problem at its line. The mark MUST move with its line while
the text changes.

#### Scenario: A new line above a problem
- **GIVEN** edit mode with a problem that is marked at its line
- **WHEN** the user adds a line above the marked line
- **THEN** the mark moves with its line

#### Scenario: A goal that is not in planning
- **GIVEN** a goal that is not in planning
- **WHEN** the user opens the Plan tab
- **THEN** the tab offers no Edit

### Requirement: Save in the editor
Save MUST write a new revision on the revision that the edit started from. The
editor MUST stay open on the new revision. A refused save MUST show the reason
and keep the draft.

#### Scenario: The first revision
- **GIVEN** a goal in planning with no document
- **WHEN** the user writes a document and saves it
- **THEN** the daemon stores revision 1

#### Scenario: A save that the daemon stores
- **GIVEN** an open editor with an edit
- **WHEN** the user saves the edit, and the daemon stores it
- **THEN** the save names the revision that the edit started from
- **AND** the editor stays open on the new revision

#### Scenario: A save that the daemon refuses
- **GIVEN** an open editor with an edit
- **WHEN** the user saves the edit, and the daemon refuses it
- **THEN** the tab shows the reason
- **AND** the draft stays

### Requirement: Saves by a different author
The tab MUST show a save by a different author without a reload. A draft with no
edit MUST follow it too.

#### Scenario: A save elsewhere
- **GIVEN** an open tab with no edit
- **WHEN** a different author saves the document
- **THEN** the tab shows the new revision without a reload
- **AND** an open draft shows the new text

#### Scenario: An event that comes late
- **GIVEN** a revision on screen
- **WHEN** an event brings an older revision
- **THEN** the tab keeps the newer revision

### Requirement: Draft with edits
A draft with edits MUST stay when the document changes elsewhere. The tab MUST
then offer "Load new version" and "Keep my draft". Save MUST be off until the
user chooses.

#### Scenario: Keep my draft
- **GIVEN** a draft with edits, and a new revision from elsewhere
- **WHEN** the user selects "Keep my draft"
- **THEN** the draft goes on the new revision
- **AND** the next save replaces the text of that revision

#### Scenario: Load new version
- **GIVEN** a draft with edits, and a new revision from elsewhere
- **WHEN** the user selects "Load new version"
- **THEN** the tab shows the text of the new revision in place of the draft

#### Scenario: The refusal of an earlier save
- **GIVEN** a tab that shows the refusal of a save on an old revision
- **WHEN** the user selects "Keep my draft" or "Load new version"
- **THEN** the refusal goes away

### Requirement: Life of a draft
A draft MUST stay while the user looks at another tab or screen. The draft is
lost when the app closes. When the goal leaves planning, the draft MUST stay
readable, and the user MUST NOT be able to save it.

#### Scenario: A visit to another tab
- **GIVEN** an open draft with marks
- **WHEN** the user opens another tab and comes back
- **THEN** the draft and its marks are there

#### Scenario: A goal that leaves planning
- **GIVEN** an open draft with edits
- **WHEN** the goal leaves planning
- **THEN** the draft stays readable
- **AND** the user cannot save it

### Requirement: Scroll and wrap
The document and the editor MUST scroll inside the pane. A long line MUST wrap.

#### Scenario: A long document with a long line
- **GIVEN** a document that is longer than the pane, with a line that is wider than the pane
- **WHEN** the tab shows the document or the editor
- **THEN** the document and the editor scroll inside the pane
- **AND** the long line wraps

### Requirement: Approval route
`POST /v1/goals/{id}/plan/approve` MUST take `revision`. It MUST give the
`status` of the goal and the `tasks` that it created. Each task MUST have its
`key` and its `id`. The tasks MUST be in the order of the document.

#### Scenario: An approval of two tasks
- **GIVEN** a revision with two tasks
- **WHEN** the user approves the revision, and the approval succeeds
- **THEN** the answer has the status `active`
- **AND** the answer has both tasks, each with its key and its id, in the order of the document

### Requirement: Only the user approves
The daemon MUST accept an approval only from the user. The orchestrator and each
other session MUST get 403.

#### Scenario: An approval by an agent
- **GIVEN** the orchestrator of a goal in planning, or a task agent
- **WHEN** that session approves a revision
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
- **GIVEN** a goal in planning
- **AND** an old revision, or a revision with problems
- **WHEN** the user approves that revision
- **THEN** the approval gets 409
- **AND** the goal stays in planning with no new task

#### Scenario: A second approval
- **GIVEN** a goal that an approval started
- **WHEN** the user approves the document of that goal
- **THEN** the approval gets 409

### Requirement: Check at the approval
The daemon MUST check the document again at the approval. It MUST check as the
author of the save (see "Same check as a task creation"). The daemon MUST refuse
the approval where it finds a problem now. The message MUST give each problem
with its line. The problems of the revision MUST stay as they are (see "Problems
stay with their revision").

#### Scenario: A document that became wrong
- **GIVEN** a revision that had no problem at its save
- **AND** a later change that makes one of its values wrong
- **WHEN** the user approves the revision
- **THEN** the approval is refused, and the message gives the problem with its line
- **AND** the stored problems of the revision do not change

### Requirement: One write for an approval
One write MUST create every task, record the approval and make the goal
`active`. Where one part fails, the daemon MUST NOT make any of it. An approval
MUST run to its end, also where its caller hangs up.

#### Scenario: A part that fails
- **GIVEN** a goal in planning, and an approval of its document
- **WHEN** one part of the write fails
- **THEN** the goal stays in planning
- **AND** the goal has no task of the approval

#### Scenario: A caller that hangs up
- **GIVEN** an approval that runs
- **WHEN** the caller hangs up
- **THEN** the approval runs to its end

### Requirement: Tasks of an approval
A task MUST get what a task creation of the author makes of the same values.
These are the title, the agents, the dependencies, the repository and the host.
A task that names no host MUST get one when it can start (`hosts`). The
description MUST be the four ticket sections, each one under a `##` heading. A
section with no text MUST say `None`.

#### Scenario: The same values in a task creation
- **GIVEN** an approval and a task creation of the same author, with the same values
- **WHEN** the daemon creates both tasks
- **THEN** both tasks have the same title, agents, dependencies, repository and host

#### Scenario: An empty ticket section
- **GIVEN** a task with no text in its Interfaces section
- **WHEN** an approval creates the task
- **THEN** the description has `## Interfaces` with the text `None`

### Requirement: Far tasks of an approval
A task that names a far host MUST be a draft on its worker ([[037:102]],
[[037:103]], [[037:104]], [[037:105]]). The daemon MUST record each draft before
it sends it. It MUST send each draft before the write of "One write for an
approval". The daemon MUST refuse the approval where a worker refuses a draft. It
MUST then revoke the drafts of the approval, also after a stop ([[037:138]]). A
lost answer MUST NOT be a refusal.

#### Scenario: A worker that takes its draft
- **GIVEN** a plan with a task on a far host
- **WHEN** the user approves the plan, and the worker takes the draft
- **THEN** the far task is what a task creation makes on that host

#### Scenario: A worker that refuses its draft
- **GIVEN** an approval of a plan with a task on a far host
- **WHEN** the worker refuses the draft of that task
- **THEN** the approval is refused and creates nothing
- **AND** the daemon revokes the drafts of the approval

#### Scenario: A stop before the revoke
- **GIVEN** a refused approval with drafts that the daemon did not revoke yet
- **WHEN** the daemon stops
- **THEN** the daemon revokes them after its next start

#### Scenario: An answer from a different worker
- **GIVEN** a draft that names one worker
- **WHEN** a different worker answers
- **THEN** the approval is refused
- **AND** that worker gets the revoke

#### Scenario: A lost answer
- **GIVEN** an approval that sends a draft
- **AND** nothing else that refuses the approval
- **WHEN** the answer of the worker is lost
- **THEN** the plan starts
- **AND** the follower of the host sends the same draft again

#### Scenario: A save during an approval
- **GIVEN** an approval that sends its drafts
- **WHEN** the daemon stores a save
- **THEN** the approval is refused

### Requirement: Start of a plan
The approval MUST be the only start of a plan ([[003:10]]). The scheduler MUST
start each task. Each live orchestrator session of the goal MUST leave plan mode
([[021:22]]). A task that was in the goal before MUST start too. Where such a
task has a column with no agent, the approval MUST get 409.

#### Scenario: An approval starts the tasks
- **GIVEN** a goal in planning that has a task from before the approval
- **WHEN** an approval of the user succeeds
- **THEN** the scheduler starts each task, and each task that was in the goal before
- **AND** each live orchestrator session of the goal leaves plan mode

#### Scenario: An approval during a launch
- **GIVEN** a session of the orchestrator that starts
- **WHEN** an approval succeeds before the start ends
- **THEN** that session leaves plan mode too

#### Scenario: An earlier task with no agent on a column
- **GIVEN** a task that was in the goal before and has a column with no agent
- **WHEN** the user approves the document
- **THEN** the approval gets 409

### Requirement: Approved revision
The daemon MUST record the approved revision. Each read of the document MUST
give it as `approved_revision`, null before the approval. The approval MUST
publish one `plan_document_updated` event with it. The daemon MUST NOT store a
save after it (see "Saves only in planning").

#### Scenario: A read after the approval
- **GIVEN** an approval of revision 2
- **WHEN** a client reads the document
- **THEN** `approved_revision` is 2
- **AND** the stream gave one `plan_document_updated` event with that value

#### Scenario: A save after the approval
- **GIVEN** a document that the user approved
- **WHEN** the user saves the document
- **THEN** the save gets 409

#### Scenario: A late event of the save
- **GIVEN** a save, and then the approval of its revision
- **WHEN** the event of the save comes after the event of the approval
- **THEN** the app keeps the approval of the revision

### Requirement: News of the start
The daemon MUST tell the orchestrator one time that the plan started. The news
MUST have the id of each task beside its key. With no live orchestrator, the
news MUST wait for the next one.

#### Scenario: A live orchestrator
- **GIVEN** a goal with a live orchestrator
- **WHEN** an approval succeeds
- **THEN** the orchestrator gets the news one time, with the key and the id of each task

#### Scenario: No live orchestrator
- **GIVEN** a goal with no live orchestrator
- **WHEN** an approval succeeds
- **THEN** the next live orchestrator gets the news

### Requirement: Approve button
The Plan tab MUST have an Approve button while the goal is in planning, also in
edit mode. It MUST approve the revision on screen. It MUST be off while the tab
holds an unsaved draft, and while the revision has problems. A refusal MUST show
its reason. The tab of one goal MUST NOT show anything of the approval of
another goal.

#### Scenario: An approval from the tab
- **GIVEN** a revision on screen, and an Approve button that is on
- **WHEN** the user selects Approve
- **THEN** the app approves the revision on screen

#### Scenario: An unsaved draft
- **GIVEN** a goal in planning
- **WHEN** the tab holds an unsaved draft
- **THEN** Approve is off

#### Scenario: Problems in the revision
- **GIVEN** a goal in planning
- **WHEN** the revision on screen has problems
- **THEN** Approve is off

#### Scenario: A refused approval
- **GIVEN** a revision on screen
- **WHEN** the user selects Approve, and the daemon refuses the approval
- **THEN** the tab shows the reason until a new revision comes

#### Scenario: The tab of another goal
- **GIVEN** an approval of one goal that runs, or that the daemon refused
- **WHEN** the user opens the tab of another goal
- **THEN** that tab shows nothing of the approval

### Requirement: Plan tab after the approval
After the approval, the tab MUST show the approved revision, marked Approved. It
MUST NOT have Edit or Approve. An open draft with no edit MUST close. A draft
with edits MUST stay readable until the user discards it (see "Life of a
draft").

#### Scenario: The record of the approval
- **GIVEN** a revision on screen
- **WHEN** the approval of that revision succeeds
- **THEN** the tab shows that revision, marked Approved, with no Edit and no Approve

#### Scenario: An open draft with no edit
- **GIVEN** an open draft with no edit
- **WHEN** the approval comes
- **THEN** the draft closes, and the tab shows the approved revision

#### Scenario: An open draft with edits
- **GIVEN** an open draft with edits
- **WHEN** the approval comes
- **THEN** the draft stays readable until the user discards it

### Requirement: Send back route
`POST /v1/goals/{id}/plan/review` MUST take `revision`. It MUST return the live
review state, `PlanReviewDto`, with `revision` and `session_id`. The daemon MUST
accept a send back only from the user. Each other session MUST get 403.

#### Scenario: A send back by the user
- **GIVEN** a goal in planning with a document
- **WHEN** the user sends the last revision back, and the daemon accepts it
- **THEN** the answer has the `revision` and the `session_id` of the review

#### Scenario: A send back by an agent
- **GIVEN** a session of an agent
- **WHEN** that session sends a revision back
- **THEN** the send back gets 403

### Requirement: Refused send backs
The daemon MUST refuse a send back with 409 in each of these conditions:

- the goal is not in planning
- the goal has no live orchestrator session
- the goal has no document
- the revision is not the last one
- a review already runs.

#### Scenario: No live orchestrator
- **GIVEN** a goal with no live orchestrator session
- **WHEN** the user sends a revision back
- **THEN** the send back gets 409

#### Scenario: A stale or absent document
- **GIVEN** a goal with no document, or a revision that is not the last one
- **WHEN** the user sends that revision back, or sends a revision back for that goal
- **THEN** the send back gets 409

#### Scenario: A second send back
- **GIVEN** a review that runs
- **WHEN** the user sends a revision back
- **THEN** the send back gets 409

### Requirement: Content of a send back
On a send back, the daemon MUST give the live orchestrator the last revision and
each problem of it. It MUST also give the unified difference from the last
revision of the orchestrator. Where the orchestrator saved none, the difference
MUST be from an empty document.

#### Scenario: An edit by the user
- **GIVEN** a revision of the orchestrator that the user edited and saved
- **WHEN** the user sends the last revision back, and the daemon accepts it
- **THEN** the orchestrator gets the last revision
- **AND** it gets the difference from its own last revision

#### Scenario: No revision of the orchestrator
- **GIVEN** a document with no revision of the orchestrator
- **WHEN** the daemon accepts a send back
- **THEN** the difference is from an empty document

### Requirement: Live review state
The start of a review MUST publish one `plan_document_updated` event with the
live review state. While the review turn runs, each read of the document and
each `plan_document_updated` event MUST carry that state. The daemon MUST then
refuse a save and an approval by the user with 409. The orchestrator MUST still
be able to save new revisions during its review turn.

#### Scenario: Saves and approvals during a review
- **GIVEN** a review turn that runs
- **WHEN** the user or the orchestrator saves the document, or the user approves it
- **THEN** a save by the user gets 409, and an approval by the user gets 409
- **AND** the daemon stores a save by the orchestrator on the last revision

#### Scenario: A daemon restart during a review
- **GIVEN** a relay that runs the review turn
- **WHEN** the daemon restarts and connects to the relay again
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
- **GIVEN** a review that runs
- **WHEN** the review turn ends
- **THEN** the stream gives one `plan_document_updated` event with `review: null`
- **AND** the user can save and approve again

#### Scenario: The turn fails
- **GIVEN** a review that runs
- **WHEN** the review turn fails
- **THEN** the review state ends

#### Scenario: The session stops
- **GIVEN** a review that runs
- **WHEN** the orchestrator session stops
- **THEN** the review state ends

### Requirement: Send back button
The Plan tab MUST have a `Send back` button beside `Approve`. The button MUST be
there while the goal is in planning, also in edit mode. It MUST NOT take a note.
It MUST be off while the tab holds an unsaved draft, while a review runs, and
after approval. A refusal MUST show its reason until a new revision comes.

#### Scenario: A send back from the tab
- **GIVEN** a revision on screen, also one with problems
- **AND** a `Send back` button that is on
- **WHEN** the user selects `Send back`
- **THEN** the app sends the revision on screen back, with no note

#### Scenario: A button that is off
- **GIVEN** an unsaved draft, a review that runs, or an approved plan
- **WHEN** the user opens the Plan tab
- **THEN** `Send back` is off

#### Scenario: A refused send back
- **GIVEN** a revision on screen
- **WHEN** the user selects `Send back`, and the daemon refuses it
- **THEN** the tab shows the reason until a new revision comes

### Requirement: Plan tab during a review
While a review runs, the Plan tab MUST show that state. It MUST disable `Edit`,
`Save`, `Send back` and `Approve`.

#### Scenario: A review that starts and ends
- **GIVEN** an open Plan tab, also in edit mode
- **WHEN** a review runs
- **THEN** the tab shows that state, and the four buttons are off
- **AND** the tab clears that state when the review ends

### Requirement: Changes view
A `Changes` toggle in the Plan tab MUST show the difference between two
revisions. They are the last revision and the last revision of the other author
(`other_author_revision`), read through `?revision=<n>`. The view MUST be a
single-column merge view that wraps its lines and fits a 34 rem panel. The
toggle MUST be off where the other author saved no earlier revision.

#### Scenario: Changes of the other author
- **GIVEN** an earlier revision of the other author
- **WHEN** the user selects `Changes`
- **THEN** the tab shows the difference between that revision and the last revision

#### Scenario: A narrow panel
- **GIVEN** a panel that is 34 rem wide, and a difference with long added and deleted lines
- **WHEN** the tab shows the difference
- **THEN** the lines wrap, and the view fits the panel

#### Scenario: No earlier revision of the other author
- **GIVEN** a document with no earlier revision of the other author
- **WHEN** the user opens the Plan tab
- **THEN** the toggle is off
