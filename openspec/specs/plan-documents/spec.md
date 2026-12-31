# Plan documents Specification

## Purpose

A plan document is the plan of a goal in planning. It is a Markdown text with
the decisions of the plan and one section for each task. The user and the
orchestrator edit the same document, and the daemon checks each save. The user
approves one revision, and the daemon creates its tasks and starts the goal.

The plan document is not the plan of an agent. That plan is the checklist that
an agent keeps for its own work ([[trajectory]]).

In scope:

- the format
- the revisions
- the check of a save
- the approval
- sending back for review
- the four routes and the event
- the Plan tab of the session of the orchestrator, with the Changes view

Out of scope:

- a change of the document after the approval
- a note with a send back
- a review on each save
- the prompts and the skill of the orchestrator ([[planning-a-goal]])
- the shapes of its tools `read_plan` and `write_plan` ([[mcp-tool-surface]])

## Requirements

### Requirement: One plan document for each goal
A goal in planning SHALL hold one plan document.

#### Scenario: Two authors of one goal
- **GIVEN** a goal in planning whose orchestrator saved revision 1
- **WHEN** the user saves a text on revision 1
- **THEN** the text is revision 2 of the same plan document

### Requirement: Title of a plan document
A plan document SHALL have one title of the form `# Plan: <goal title>`. The
document has this outline:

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

#### Scenario: A document with a title
- **WHEN** a save has the title `# Plan: Ship the widget`
- **THEN** the title of the plan is `Ship the widget`

#### Scenario: A title with no name
- **WHEN** a save has the title `# Plan:`
- **THEN** the title is a problem

#### Scenario: A title in another form
- **WHEN** a save has the title `# Ship the widget`
- **THEN** the title is a problem

### Requirement: Title before each section
The title of a plan document SHALL come before each section.

#### Scenario: A second level-one heading
- **WHEN** a save has the line `# Decisions` after its Summary section
- **THEN** that line is a problem

### Requirement: Summary and Decisions sections
A plan document SHALL have the headings `## Summary` and `## Decisions`, each
one time.

#### Scenario: A document with no sections
- **WHEN** the text of a save is empty
- **THEN** the absent Summary section is a problem
- **AND** the absent Decisions section is a problem

#### Scenario: A repeated section
- **WHEN** a save has two `## Summary` headings
- **THEN** the second heading is a problem

### Requirement: Order of Summary and Decisions
The Decisions section SHALL follow the Summary section.

#### Scenario: Decisions first
- **WHEN** a save has `## Decisions` before `## Summary`
- **THEN** the order is a problem

### Requirement: Empty Summary and Decisions text
The daemon SHALL accept a Summary section and a Decisions section with no text.

#### Scenario: Two empty sections
- **WHEN** a save has the two headings with no text below them
- **THEN** the two sections are no problem

### Requirement: Task section
Each task of a plan document SHALL be one section with the heading
`## Task <key>: <title>`.

#### Scenario: A task with a colon in its title
- **WHEN** a save has the heading `## Task page: Show the widget: a page`
- **THEN** the plan has a task with the key `page` and the title
  `Show the widget: a page`

#### Scenario: A task heading with no title
- **WHEN** a save has the heading `## Task store`
- **THEN** that heading is a problem

### Requirement: Task sections after Summary and Decisions
The task sections SHALL come after the Summary section and the Decisions
section.

#### Scenario: A Decisions section after a task
- **WHEN** a save has its `## Decisions` heading after a task section
- **THEN** that heading is a problem

### Requirement: One task or more
A plan document SHALL have one task or more.

#### Scenario: A document with no task
- **WHEN** a save has a title, a Summary section and a Decisions section, and no
  task
- **THEN** the absent task is a problem

### Requirement: Characters of a task key
A task key SHALL have only lowercase letters, digits and single hyphens.

#### Scenario: A key with an uppercase letter
- **WHEN** a save has the heading `## Task Page: Show`
- **THEN** that heading is a problem

#### Scenario: A key with a space
- **WHEN** a save has the heading `## Task page one: Show`
- **THEN** that heading is a problem

### Requirement: Length of a task key
A task key SHALL have 32 characters at most.

#### Scenario: A key of 33 characters
- **WHEN** a save has a task with a key of 33 characters
- **THEN** the heading of that task is a problem

### Requirement: Unique task key
Each task key SHALL be unique in the document.

#### Scenario: One key on two tasks
- **WHEN** a save has two tasks with the key `store`
- **THEN** the heading of the second task is a problem

### Requirement: Place of the task fields
The fields of a task, `Repository:`, `Host:` and `Depends on:`, SHALL stand
between its heading and its Objective section.

#### Scenario: Fields below the heading of a task
- **WHEN** a save has `Repository: widgets` and `Host: build-1` between a task
  heading and its Objective section
- **THEN** the task has the repository `widgets` and the host `build-1`

#### Scenario: A line that is no field
- **WHEN** a save has the line `Hosts: build-1` between a task heading and its
  Objective section
- **THEN** that line is a problem

### Requirement: Optional task fields
Each field of a task SHALL be optional.

#### Scenario: A task with no fields
- **WHEN** a save has a task with no `Repository:`, no `Host:` and no
  `Depends on:`
- **THEN** no absent field is a problem of the format

### Requirement: Free order of the task fields
The daemon SHALL accept the fields of a task in each order.

#### Scenario: Dependencies first
- **WHEN** a save has a task with `Depends on:` before `Host:` and `Repository:`
- **THEN** the order of the fields is no problem

### Requirement: Dependencies of a task
`Depends on:` SHALL be a list of the keys of other tasks.

#### Scenario: A dependency on another task
- **WHEN** a save has a task with `Depends on: store`, and a task with the key
  `store`
- **THEN** the first task depends on the task `store`

#### Scenario: A key that no task has
- **WHEN** a save has a task with `Depends on: nope`, and no task with the key
  `nope`
- **THEN** the `Depends on:` line is a problem

### Requirement: Task that depends on itself
A task SHALL NOT depend on itself.

#### Scenario: A task with its own key as a dependency
- **WHEN** a save has the task `page` with `Depends on: page`
- **THEN** the `Depends on:` line is a problem

### Requirement: Dependency cycle
The dependencies of the tasks SHALL NOT make a cycle.

#### Scenario: Two tasks that depend on each other
- **WHEN** a save has the task `store` that depends on `page`, and the task
  `page` that depends on `store`
- **THEN** the cycle is a problem

### Requirement: Sections of a task
A task SHALL have the headings of its five sections, Objective, Criteria,
Interfaces, Out of scope and Agents, each one time.

#### Scenario: A task with no Interfaces section
- **WHEN** a save has a task with no `### Interfaces` heading
- **THEN** the absent section is a problem on the heading of the task

### Requirement: Order of the sections of a task
The sections of a task SHALL have the order Objective, Criteria, Interfaces, Out
of scope, Agents.

#### Scenario: Out of scope before Interfaces
- **WHEN** a save has a task with `### Out of scope` before `### Interfaces`
- **THEN** the order is a problem

### Requirement: Text of the sections of a task
Of the sections of a task, only Objective and Criteria MUST have text.

#### Scenario: A task with an empty Objective section
- **WHEN** a save has a task with no text in its Objective section
- **THEN** the absent text is a problem

#### Scenario: A task with empty Interfaces and Out of scope sections
- **WHEN** a save has a task with no text in its Interfaces section and its Out
  of scope section
- **THEN** the two empty sections are no problem

### Requirement: Agent entry
Each agent of a task SHALL be one entry under the Agents section, with the
heading `#### <column>`.

#### Scenario: Two agents
- **WHEN** a save has a task with the entries `#### develop` and `#### review`
  under Agents
- **THEN** the task has an agent on the column `develop` and an agent on the
  column `review`

#### Scenario: Text before the first entry
- **WHEN** a save has a line of text between `### Agents` and the first entry
- **THEN** that line is a problem

### Requirement: Column of an agent
The column of an agent entry SHALL be the id of a workflow column
([[workflows]]).

#### Scenario: A column that the workflow does not have
- **WHEN** a save has an agent entry whose column is no column of the workflow
- **THEN** the heading of that entry is a problem

### Requirement: One agent on each column
A task SHALL name each column one time.

#### Scenario: Two agents on one column
- **WHEN** a save has a task with two `#### develop` entries
- **THEN** the heading of the second entry is a problem

### Requirement: Fields of an agent
The fields of an agent SHALL be `Model:`, `Effort:`, `Skills:` and `Brief:`.

#### Scenario: An agent with each field
- **WHEN** a save has an agent with the four fields
- **THEN** the agent has the model, the effort, the skills and the brief of
  those fields

#### Scenario: A field with another name
- **WHEN** a save has an agent with the line `Efforts: high`
- **THEN** that line is a problem

### Requirement: Required model of an agent
An agent SHALL have a `Model:` field, and each other field of an agent is
optional.

#### Scenario: An agent with a model alone
- **WHEN** a save has an agent with `Model: codex-acp:o3` and no other field
- **THEN** no absent field is a problem

#### Scenario: An agent with no model
- **WHEN** a save has an agent with no `Model:` field
- **THEN** the absent model is a problem on the heading of the agent

### Requirement: Default skills of an agent
An agent that names no skills SHALL take the skills of its column.

#### Scenario: An agent with no Skills field
- **GIVEN** a workflow column with skills
- **WHEN** the user approves a plan with an agent on that column and no
  `Skills:` field
- **THEN** the agent of the task has the skills of the column

### Requirement: Brief as the last field
`Brief:` SHALL be the last field of an agent.

#### Scenario: A field below the brief
- **WHEN** a save has the line `Model: codex-acp:o3` only below the `Brief:`
  line of an agent
- **THEN** the line is text of the brief
- **AND** the agent has no model, and that is a problem

### Requirement: Lines of a brief
The text of a brief SHALL be the rest of the `Brief:` line and each line up to
the next heading.

#### Scenario: A brief of many lines
- **WHEN** a save has a `Brief:` line, a blank line and a list before the next
  heading
- **THEN** the brief has the text of that line, the blank line and the list

### Requirement: One line for each field
Each field except the brief SHALL stand on one line.

#### Scenario: A second line below a field
- **WHEN** a save has a line of text below the `Effort:` line of an agent with
  no brief
- **THEN** that line is a problem

### Requirement: Value of a field
A field that is present SHALL have a value.

#### Scenario: A field with no value
- **WHEN** a save has the line `Host:` with no value
- **THEN** that line is a problem

### Requirement: One use of each field
A field that is present SHALL be there one time.

#### Scenario: A repeated field
- **WHEN** a save has a task with `Host: build-1` and `Host: local`
- **THEN** the second line is a problem

### Requirement: Commas of a list
A list SHALL have commas between its names.

#### Scenario: A list of two skills
- **WHEN** a save has the line `Skills: coding, documentation`
- **THEN** the agent has the skills `coding` and `documentation`

### Requirement: Unique names in a list
A list SHALL have each name one time.

#### Scenario: A repeated name
- **WHEN** a save has the line `Skills: coding, coding`
- **THEN** that line is a problem

### Requirement: Form of a heading
A heading SHALL start with one to four `#` characters and a space, after three
spaces at most.

#### Scenario: A heading after four spaces
- **WHEN** a save has the line `## Summary` after four spaces
- **THEN** that line is not a heading

### Requirement: Headings in a code block
A line in a fenced code block SHALL never be a heading.

#### Scenario: A task heading in a code block
- **WHEN** a save has the line `## Task fake: not a task` in a fenced code block
  of a Criteria section
- **THEN** the plan has no task with the key `fake`
- **AND** the line is text of the Criteria section

### Requirement: Headings that are text
These headings SHALL be text and not structure:

- a `###` or a `####` in Summary and Decisions
- a `####` in a task section other than Agents
- each heading of level five and six

#### Scenario: A level-three heading in Summary
- **WHEN** a save has the heading `### Why now` in its Summary section
- **THEN** the heading is text of the Summary section
- **AND** the heading is no problem

#### Scenario: A level-four heading in Objective
- **WHEN** a save has the heading `#### Where` in the Objective section of a
  task
- **THEN** the heading is no problem

#### Scenario: A level-five heading in Criteria
- **WHEN** a save has the heading `##### First` in the Criteria section of a
  task
- **THEN** the heading is no problem

### Requirement: Headings that the format does not name
Each other heading that this format does not name SHALL be a problem.

#### Scenario: An unknown section
- **WHEN** a save has the heading `## Choices`
- **THEN** that heading is a problem

#### Scenario: An unknown task section
- **WHEN** a save has the heading `### Notes` in a task
- **THEN** that heading is a problem

### Requirement: End of a code block
A code block SHALL have an end.

#### Scenario: A code block with no end
- **WHEN** a save has a code block that no line closes
- **THEN** the first line of the code block is a problem

### Requirement: Text in no section
Text that is in no section SHALL be a problem.

#### Scenario: Text below the title
- **WHEN** a save has the line `Hello.` between the title and `## Summary`
- **THEN** that line is a problem

### Requirement: Fields of a task creation
A plan document SHALL be able to express each field that `create_task` accepts.

#### Scenario: A plan and a task creation with the same values
- **GIVEN** a plan document with one task that sets each field
- **WHEN** the user approves the plan
- **THEN** the task has the values that `create_task` gives a task from the same
  fields

### Requirement: Ticket sections as the task description
The ticket sections of a task SHALL be the description of the task.

#### Scenario: The description of a task from a plan
- **GIVEN** a plan document with a task that has text in its Objective and
  Criteria sections
- **WHEN** the user approves the plan
- **THEN** the description of the task has the text of the two sections

### Requirement: Revision for each save
Each save of a plan document SHALL be a revision.

#### Scenario: Two saves
- **GIVEN** a goal in planning with no plan document
- **WHEN** the user saves a text and then saves another text
- **THEN** the document has two revisions

### Requirement: Number of a revision
A goal SHALL count its revisions from 1.

#### Scenario: The first save
- **GIVEN** a goal in planning with no plan document
- **WHEN** the user saves a text
- **THEN** the revision of the document is 1

### Requirement: Content of a revision
A revision SHALL have its author, `user` or `orchestrator`, its text and its
problems.

#### Scenario: A save by the orchestrator
- **WHEN** the orchestrator of the goal saves a text
- **THEN** the author of the new revision is `orchestrator`
- **AND** the revision has the saved text and the problems of that text

### Requirement: Unchanged revisions
A revision SHALL NOT change after its save.

#### Scenario: A later save
- **GIVEN** a document with revision 1
- **WHEN** the orchestrator saves revision 2
- **THEN** revision 1 has the same author, text and problems as before

### Requirement: Readable revisions
Each revision SHALL stay readable, also after the goal leaves planning.

#### Scenario: A read after planning
- **GIVEN** a goal with two revisions that left planning
- **WHEN** a client reads revision 1
- **THEN** the daemon gives revision 1

### Requirement: Removal of revisions
The revisions of a plan document SHALL go away with their goal.

#### Scenario: A deleted goal
- **GIVEN** a goal with two revisions
- **WHEN** the goal is deleted
- **THEN** its revisions are gone

### Requirement: Base revision of a save
A save SHALL name its base revision, which is the revision that the edit started
from, or 0 for the first save.

#### Scenario: The first save
- **GIVEN** a goal in planning with no plan document
- **WHEN** the user saves a text with the base revision 0
- **THEN** the daemon stores revision 1

### Requirement: Stale base revision
The daemon SHALL refuse a save with 409 when its base revision is not the last
revision.

#### Scenario: A save on an old revision
- **GIVEN** a document at revision 2
- **WHEN** the user saves a text with the base revision 1
- **THEN** the daemon answers 409
- **AND** the last revision is still revision 2

### Requirement: Two saves on one base revision
Of two saves on one base revision, the daemon SHALL store one.

#### Scenario: Two saves at the same time
- **GIVEN** a document at revision 1
- **WHEN** two saves with the base revision 1 arrive at the same time
- **THEN** the daemon stores one of them as revision 2
- **AND** the daemon answers the other one with 409

### Requirement: Sessions that can save
Only the user and the orchestrator of the goal SHALL be able to save, and each
other session gets 403.

#### Scenario: A save by the user
- **WHEN** the user saves a text on the last revision
- **THEN** the daemon stores the revision

#### Scenario: A save by a different session
- **WHEN** a session of a task agent, or the orchestrator of another goal, saves
  a text
- **THEN** the daemon answers 403

### Requirement: Save outside planning
The daemon SHALL refuse a save with 409 when the goal is not in planning.

#### Scenario: A save on an active goal
- **GIVEN** a goal with a plan document that is `active`
- **WHEN** the user saves a text on the last revision
- **THEN** the daemon answers 409

### Requirement: Line breaks of a text
The daemon SHALL store each line break of a text as one newline character.

#### Scenario: A text with carriage returns
- **WHEN** the user saves a text with `\r\n` line breaks
- **THEN** the stored text has one `\n` for each line break

### Requirement: Check of each save
The daemon SHALL check each save and give each problem its one-based line and a
message.

#### Scenario: A save with a problem on its first line
- **WHEN** a save has the title `# Ship the widget` on its first line
- **THEN** the revision has a problem with the line 1 and a message

### Requirement: Order of the problems
The daemon SHALL give the problems in the order of their lines.

#### Scenario: Problems in different parts of the text
- **WHEN** a save has a problem in its last task and a problem in its first task
- **THEN** the problem of the first task comes first

### Requirement: Independent problems
One problem SHALL NOT hide the others, except where a later check needs the
value that is wrong.

#### Scenario: A save with more than one problem
- **WHEN** a save has an unknown section, an unknown skill and a repeated field
- **THEN** the revision has a problem for each of the three

### Requirement: Storage of a document with problems
The daemon SHALL store a document that has problems.

#### Scenario: A save with a problem
- **GIVEN** a document at revision 1
- **WHEN** the user saves a text with a problem
- **THEN** the daemon stores revision 2 with the problem

### Requirement: Problems of an old revision
The problems SHALL stay with their revision, and the daemon does not check an
old revision again.

#### Scenario: A read of an old revision
- **GIVEN** a revision with a problem about a model that no agent had at the
  save
- **AND** an agent that has that model now
- **WHEN** a client reads that revision
- **THEN** the revision still has the problem

### Requirement: Check against a task creation
The check SHALL ask what a task creation asks ([[planning-a-goal]],
[[models-effort-and-pins]], [[skills-and-staffed-agents]], [[workflows]],
[[hosts]]). What `POST /v1/goals/{goal_id}/tasks` refuses is a problem.

#### Scenario: A value that a task creation refuses
- **GIVEN** an effort that `POST /v1/goals/{goal_id}/tasks` refuses for a model
- **WHEN** a save has an agent with that model and that effort
- **THEN** the `Effort:` line is a problem with the words of that refusal

### Requirement: Author in the check
The check SHALL ask as the author of the save.

#### Scenario: One text from two authors
- **GIVEN** a model that is off
- **WHEN** the user and the orchestrator each save a text with a task that has
  `Host: local` and that model
- **THEN** the revision of the orchestrator has a problem
- **AND** the revision of the user has no problem

### Requirement: Line of a problem
A problem SHALL stand on the line that causes it.

#### Scenario: An unknown skill
- **WHEN** a save has an unknown skill in a `Skills:` line
- **THEN** the problem has the line of that `Skills:` line

### Requirement: Line of a part that is missing
A problem about a part that is missing SHALL stand on the heading of its task or
agent, or on the title.

#### Scenario: An agent with no model
- **WHEN** a save has an agent with no `Model:` field
- **THEN** the problem has the line of the heading of that agent

#### Scenario: A task with no Criteria section
- **WHEN** a save has a task with no `### Criteria` heading
- **THEN** the problem has the line of the heading of that task

### Requirement: Name of a repository
`Repository:` SHALL name a repository of the goal by its id, its path, the
folder of its path, or its name on the forge, alone or as `owner/name`.

#### Scenario: The name on the forge
- **GIVEN** a goal with a repository that is `acme/gears` on the forge, and one
  more repository
- **WHEN** a save has a task with `Repository: gears`
- **THEN** the task has that repository

#### Scenario: A repository of no goal
- **GIVEN** a repository that is not one of the goal
- **WHEN** a save has a task that names that repository
- **THEN** the `Repository:` line is a problem

### Requirement: Repository name that two repositories have
A repository name that two repositories of the goal have SHALL be a problem.

#### Scenario: Two folders with one name
- **GIVEN** a goal with repositories in the paths `one/widgets` and
  `two/widgets`
- **WHEN** a save has a task with `Repository: widgets`
- **THEN** the `Repository:` line is a problem

### Requirement: Goal with one repository
In a goal with one repository, a task SHALL need no `Repository:` field.

#### Scenario: A task that names no repository
- **GIVEN** a goal with one repository
- **WHEN** a save has a task with no `Repository:` field
- **THEN** the absent field is no problem

### Requirement: Goal with more than one repository
In a goal with more than one repository, each task MUST name its repository.

#### Scenario: A task that names none of two repositories
- **GIVEN** a goal with two repositories
- **WHEN** a save has a task with no `Repository:` field
- **THEN** the absent repository is a problem on the heading of the task

### Requirement: Agent for each column
Each column that takes an agent SHALL have one.

#### Scenario: A column with no agent
- **GIVEN** a workflow with the column `review` that takes an agent
- **WHEN** a save has a task with no `#### review` entry
- **THEN** the absent agent is a problem of the task

### Requirement: Column in the session of another column
A column that runs in the session of another column SHALL take no agent
([[workflows]]).

#### Scenario: An agent on a column with no session of its own
- **GIVEN** a workflow column that runs in the session of another column
- **WHEN** a save has a task with an agent entry for that column
- **THEN** that entry is a problem

### Requirement: Skills that the check reads
The skills of an agent SHALL be those that it would load: the named skills or
those of its column, and those of each column that runs in its session.

#### Scenario: A column that runs in the session of the agent
- **GIVEN** a workflow with a column that runs in the session of the `develop`
  column
- **AND** a skill of that column that is not in the skill catalog
- **WHEN** a save has a task with an agent on `develop`
- **THEN** that skill is a problem

### Requirement: Skill in the catalog
Each skill of an agent SHALL be in the skill catalog.

#### Scenario: A skill that does not exist
- **WHEN** a save has the line `Skills: juggling`, and no skill has that name
- **THEN** that line is a problem

### Requirement: Skill that a task agent can load
A task agent SHALL be able to load each skill of an agent
([[skills-and-staffed-agents]]).

#### Scenario: A skill of a different seat
- **GIVEN** a skill in the catalog that a task agent cannot load
- **WHEN** a save has a task with an agent that names that skill
- **THEN** the `Skills:` line is a problem

### Requirement: Task on the local host
The daemon SHALL check a task with `Host: local` against itself.

#### Scenario: A skill that only a far host has
- **GIVEN** a skill that a far host has and this daemon does not have
- **WHEN** a save has a task with `Host: local` and that skill
- **THEN** the `Skills:` line is a problem

### Requirement: Hand-typed model
The daemon SHALL accept a hand-typed model that the catalog does not list, as in
a task creation.

#### Scenario: A model that is not in the catalog
- **GIVEN** a task with `Host: local`
- **WHEN** a save gives an agent of the task a model that the catalog of its
  coding agent does not list
- **THEN** the `Model:` line is no problem

### Requirement: Model that is off from the orchestrator
The orchestrator SHALL NOT be able to name a model that is off.

#### Scenario: A save by the orchestrator
- **GIVEN** a model that is off
- **WHEN** the orchestrator saves a text with a task that has `Host: local` and
  that model
- **THEN** the `Model:` line is a problem

### Requirement: Model that is off from the user
The user SHALL be able to name a model that is off.

#### Scenario: A save by the user
- **GIVEN** a model that is off
- **WHEN** the user saves a text with a task that has `Host: local` and that
  model
- **THEN** the `Model:` line is no problem

### Requirement: Task on a far host
The daemon SHALL check a task that names a far host against that host.

#### Scenario: A skill that only the far host has
- **GIVEN** a far host with the skill `juggling`, which this daemon does not
  have
- **WHEN** a save has a task that names that host and the line
  `Skills: juggling`
- **THEN** that line is no problem

### Requirement: State of a far host
A far host that a task names SHALL be ready, take far tasks, and hold the
repository of the task.

#### Scenario: A host that is not ready
- **GIVEN** a far host that is not ready
- **WHEN** a save has a task that names that host
- **THEN** the `Host:` line is a problem

#### Scenario: A host that takes no far tasks
- **GIVEN** a far host that takes no far tasks
- **WHEN** a save has a task that names that host
- **THEN** the `Host:` line is a problem

#### Scenario: A host with no copy of the repository
- **GIVEN** a ready far host that does not hold the repository of the task
- **WHEN** a save has a task that names that host
- **THEN** the `Host:` line is a problem

### Requirement: Skills of a far host
The skill catalog of the far host SHALL have the skills of its task.

#### Scenario: A skill that the far host does not have
- **GIVEN** a ready far host that takes far tasks and holds the repository
- **WHEN** a save has a task that names the host and a skill that the host does
  not have
- **THEN** the `Skills:` line is a problem

### Requirement: Models of a far host
The model catalog of the far host SHALL have the models of its task, turned on.

#### Scenario: A model that the far host does not have
- **GIVEN** a ready far host that takes far tasks and holds the repository
- **WHEN** a save has a task that names the host and a model that the host does
  not have
- **THEN** the `Model:` line is a problem

#### Scenario: A model that is off on the far host
- **GIVEN** a ready far host with a model that is off there
- **WHEN** a save has a task that names the host and that model
- **THEN** the `Model:` line is a problem

### Requirement: Efforts of a far host
The model catalog of the far host SHALL have the efforts of its task.

#### Scenario: An effort that the far host does not have
- **GIVEN** a ready far host that takes far tasks and holds the repository
- **WHEN** a save has a task that names the host and an effort that its model
  does not have there
- **THEN** the `Effort:` line is a problem

### Requirement: One host for all models of a task
A task that names no host SHALL need one host that can run all its models, also
a held one ([[hosts]]).

#### Scenario: Models that a far host alone runs
- **GIVEN** a far host that holds the repository and has each model of the task
- **AND** this daemon does not have those models
- **WHEN** a save has the task with no `Host:` field
- **THEN** the models are no problem

#### Scenario: A held host
- **GIVEN** a held host is the one host that has each model of the task
- **WHEN** a save has the task with no `Host:` field
- **THEN** the models are no problem

### Requirement: Model that no host runs
Where no host can run all models of a task, each model that no host runs SHALL
be a problem.

#### Scenario: One model with no host
- **GIVEN** a model that no host runs
- **WHEN** a save has a task with no `Host:` field and that model
- **THEN** the `Model:` line is a problem

### Requirement: Models with no common host
Where each model of a task alone has a host and no host has them all, the task
SHALL be the problem.

#### Scenario: Two models on two hosts
- **GIVEN** a model that only this daemon runs, and a model that only a far host
  runs
- **WHEN** a save has a task with no `Host:` field and the two models
- **THEN** the heading of the task is a problem

### Requirement: Efforts of a task that names no host
The daemon SHALL check the efforts of a task that names no host where this
daemon can run its models.

#### Scenario: An unknown effort
- **GIVEN** this daemon can run each model of a task that names no host
- **WHEN** a save gives an agent of the task an unknown effort
- **THEN** the `Effort:` line is a problem

### Requirement: Efforts that a far host checks
Where only a far host can run the models of a task that names no host, that host
SHALL check the efforts when it gets the task.

#### Scenario: An effort of a far model
- **GIVEN** a far host is the one host that can run the models of a task that
  names no host
- **WHEN** a save gives an agent of the task an effort
- **THEN** the effort is no problem of the save
- **AND** the far host checks the effort when it gets the task

### Requirement: Read of the plan document
`GET /v1/goals/{id}/plan` SHALL give the `PlanDocumentDto` with these fields:

- `goal_id`, `revision`, `author` and `text`
- `problems`, each with `line` and `message`
- `approved_revision` (see "Record of the approved revision")
- `other_author_revision`
- `review`

#### Scenario: A read of the last revision
- **GIVEN** a document with two revisions
- **WHEN** a client sends `GET /v1/goals/{id}/plan`
- **THEN** the answer has the revision 2, with its author, its text and its
  problems

### Requirement: Last revision of the other author
`other_author_revision` SHALL be the highest earlier revision that the other
author saved, or null.

#### Scenario: Saves by two authors
- **GIVEN** the orchestrator saved revision 1, and the user saved revisions 2
  and 3
- **WHEN** a client reads the document
- **THEN** `other_author_revision` is 1

#### Scenario: Saves by one author
- **GIVEN** the user saved each revision
- **WHEN** a client reads the document
- **THEN** `other_author_revision` is null

### Requirement: Review field of a read
`review` SHALL be the live review state (see "Review state in reads"), or null.

#### Scenario: No review
- **GIVEN** a goal in planning with no review that runs
- **WHEN** a client reads the document
- **THEN** `review` is null

### Requirement: Read of an older revision
`?revision=<n>` SHALL select an older revision.

#### Scenario: A read of revision 1
- **GIVEN** a document with two revisions
- **WHEN** a client sends `GET /v1/goals/{id}/plan?revision=1`
- **THEN** the answer has the text of revision 1

### Requirement: Read of a revision that does not exist
A read of a revision that does not exist SHALL be 404.

#### Scenario: A revision after the last one
- **GIVEN** a document at revision 2
- **WHEN** a client sends `GET /v1/goals/{id}/plan?revision=3`
- **THEN** the daemon answers 404

### Requirement: Read before the first save
Before the first save, the route SHALL give revision 0, an empty text, no author
and no problems.

#### Scenario: A goal with no document
- **GIVEN** a goal in planning with no plan document
- **WHEN** a client sends `GET /v1/goals/{id}/plan`
- **THEN** the answer has the revision 0 and an empty text
- **AND** the answer has no author and no problems

### Requirement: Request of a save
`PUT /v1/goals/{id}/plan` SHALL take `text` and `base_revision`.

#### Scenario: A save through the route
- **GIVEN** a document at revision 1
- **WHEN** the user sends `PUT /v1/goals/{id}/plan` with a `text` and the
  `base_revision` 1
- **THEN** the daemon stores the text as revision 2

### Requirement: Answer of a save
A save SHALL give the shape of the read (see "Read of the plan document").

#### Scenario: A stored save
- **GIVEN** a document at revision 1
- **WHEN** the user saves a text on revision 1
- **THEN** the answer is the `PlanDocumentDto` of revision 2

### Requirement: Event of a save
Each save SHALL publish one `plan_document_updated` event with the whole
`PlanDocumentDto`.

#### Scenario: A stored save
- **WHEN** the daemon stores a save
- **THEN** it publishes one `plan_document_updated` event
- **AND** the event has the text, the author and the problems of the new
  revision

### Requirement: Scope of the plan document event
A `plan_document_updated` event SHALL have the scope of the goal.

#### Scenario: A listener of the goal
- **GIVEN** a client that listens to the events of the goal
- **WHEN** the daemon stores a save of the plan document of the goal
- **THEN** the client gets the event

### Requirement: No event for a refused save
A refused save SHALL publish no `plan_document_updated` event.

#### Scenario: A save on an old revision
- **WHEN** the daemon refuses a save with 409
- **THEN** it publishes no `plan_document_updated` event

### Requirement: Plan tab of the orchestrator session
The session view of the orchestrator of a goal SHALL have a Plan tab
([[desktop-app#25]]).

#### Scenario: The session of an orchestrator
- **WHEN** the user opens the session of the orchestrator of a goal
- **THEN** the session view has a Plan tab

### Requirement: No Plan tab in another session
No other session SHALL have a Plan tab.

#### Scenario: The session of a task agent
- **WHEN** the user opens the session of a task agent
- **THEN** the session view has no Plan tab

### Requirement: Facts in the Plan tab
The Plan tab SHALL show the rendered document, the revision number, the author
and the number of problems.

#### Scenario: A document with two problems
- **GIVEN** a document at revision 2 by the orchestrator, with two problems
- **WHEN** the user opens the Plan tab
- **THEN** the tab shows the rendered document
- **AND** the tab shows the revision 2, the author `orchestrator` and a count of
  two problems

### Requirement: Problems in the Plan tab
The Plan tab SHALL list each problem with its line.

#### Scenario: Two equal problems of one line
- **GIVEN** a revision with two problems that have the same line and the same
  message
- **WHEN** the user opens the Plan tab
- **THEN** the list has the two problems, each with its line

### Requirement: Edit button
The Plan tab SHALL offer Edit while the goal is in planning.

#### Scenario: A goal in planning
- **GIVEN** a goal in planning
- **WHEN** the user opens the Plan tab
- **THEN** the tab has an Edit button

#### Scenario: A goal that left planning
- **GIVEN** a goal that is `active`
- **WHEN** the user opens the Plan tab
- **THEN** the tab has no Edit button

### Requirement: Text in edit mode
Edit mode SHALL show the text of the document.

#### Scenario: A document at revision 2
- **GIVEN** a document at revision 2
- **WHEN** the user selects Edit
- **THEN** the editor shows the text of revision 2

### Requirement: Marks in edit mode
Edit mode SHALL mark each problem at its line.

#### Scenario: A revision with a problem on line 6
- **GIVEN** a revision with a problem on line 6
- **WHEN** the user selects Edit
- **THEN** line 6 of the editor has a mark

### Requirement: Marks that move with the text
The mark of a problem SHALL move with its line while the text changes.

#### Scenario: A new line above a mark
- **GIVEN** an editor with a mark on line 6
- **WHEN** the user adds a line above line 6
- **THEN** the mark is on line 7

### Requirement: Save from the Plan tab
Save SHALL write a new revision on the revision that the edit started from.

#### Scenario: A save of an edited draft
- **GIVEN** an edit that started from revision 2
- **WHEN** the user changes the text and selects Save
- **THEN** the tab sends the text with the base revision 2

#### Scenario: The first revision
- **GIVEN** a goal in planning with no plan document
- **WHEN** the user starts a document in the tab and selects Save
- **THEN** the tab sends the text with the base revision 0

### Requirement: Editor after a save
The editor SHALL stay open on the new revision after a save.

#### Scenario: A stored save
- **GIVEN** an edit that started from revision 2
- **WHEN** the user selects Save and the daemon stores revision 3
- **THEN** the editor stays open on revision 3

### Requirement: Reason of a refused save
A refused save SHALL show the reason.

#### Scenario: A save that the daemon refuses
- **GIVEN** a draft with edits
- **WHEN** the user selects Save and the daemon refuses the save
- **THEN** the tab shows the reason of the daemon

### Requirement: Draft after a refused save
A refused save SHALL keep the draft.

#### Scenario: A save that the daemon refuses
- **GIVEN** a draft with edits
- **WHEN** the user selects Save and the daemon refuses the save
- **THEN** the editor still has the draft

### Requirement: Save by a different author
The Plan tab SHALL show a save by a different author without a reload.

#### Scenario: A save by the orchestrator
- **GIVEN** the user has the Plan tab open at revision 1
- **WHEN** the orchestrator saves revision 2
- **THEN** the tab shows revision 2 without a reload

#### Scenario: An event that comes late
- **GIVEN** the Plan tab shows revision 3
- **WHEN** an event of revision 2 comes
- **THEN** the tab still shows revision 3

### Requirement: Draft with no edit
A draft with no edit SHALL follow a save by a different author.

#### Scenario: An open editor with no edit
- **GIVEN** an open editor on revision 1 with no edit
- **WHEN** the orchestrator saves revision 2
- **THEN** the editor shows the text of revision 2

### Requirement: Draft with edits when the document changes
A draft with edits SHALL stay when the document changes elsewhere.

#### Scenario: A save by the orchestrator during an edit
- **GIVEN** a draft with edits on revision 1
- **WHEN** the orchestrator saves revision 2
- **THEN** the editor still has the draft

### Requirement: Choice between a draft and a new revision
When the document changes elsewhere under a draft with edits, the Plan tab SHALL
offer "Load new version" and "Keep my draft".

#### Scenario: The user loads the new version
- **GIVEN** a draft with edits on revision 1, and a new revision 2
- **WHEN** the user selects "Load new version"
- **THEN** the editor has the text of revision 2

#### Scenario: A refusal before the choice
- **GIVEN** the daemon refused a save of a draft on an old revision, and the tab
  shows the reason
- **WHEN** the user selects "Load new version" or "Keep my draft"
- **THEN** the tab does not show that reason

### Requirement: Draft that the user keeps
"Keep my draft" SHALL put the draft on the new revision, and the next save
replaces the text of that revision.

#### Scenario: A save after the choice
- **GIVEN** a draft with edits on revision 1, and a new revision 2
- **WHEN** the user selects "Keep my draft" and then selects Save
- **THEN** the tab sends the draft with the base revision 2

### Requirement: Save before the choice
Save SHALL be off until the user chooses.

#### Scenario: No choice yet
- **GIVEN** a draft with edits on revision 1, and a new revision 2
- **WHEN** the user has not selected "Load new version" or "Keep my draft"
- **THEN** Save is off

### Requirement: Draft behind another tab or screen
A draft SHALL stay while the user looks at another tab or screen.

#### Scenario: A visit to another tab
- **GIVEN** a draft with edits and a mark of a problem
- **WHEN** the user opens another tab and then opens the Plan tab again
- **THEN** the editor has the draft and the mark

### Requirement: Draft when the app closes
A draft SHALL be lost when the app closes.

#### Scenario: A restart of the app
- **GIVEN** a draft with edits
- **WHEN** the user closes the app and opens it again
- **THEN** the Plan tab has no draft

### Requirement: Draft after planning
When the goal leaves planning, a draft SHALL stay readable.

#### Scenario: A goal that leaves planning during an edit
- **GIVEN** a draft with edits
- **WHEN** the goal leaves planning
- **THEN** the tab still shows the text of the draft

### Requirement: Save of a draft after planning
When the goal leaves planning, the user SHALL NOT be able to save a draft.

#### Scenario: A goal that leaves planning during an edit
- **GIVEN** a draft with edits
- **WHEN** the goal leaves planning
- **THEN** the user cannot save the draft

### Requirement: Scroll inside the pane
The document and the editor SHALL scroll inside the pane.

#### Scenario: A long document
- **GIVEN** a document that is taller than the pane
- **WHEN** the user scrolls the document or the editor
- **THEN** the text moves inside the pane
- **AND** the pane does not move

### Requirement: Long lines in the pane
A long line of the document and of the editor SHALL wrap.

#### Scenario: A line that is wider than the pane
- **WHEN** the document has a line that is wider than the pane
- **THEN** the line wraps
- **AND** the pane has no horizontal scroll

### Requirement: Approval of a revision
`POST /v1/goals/{id}/plan/approve` SHALL take the `revision` that the user
approves.

#### Scenario: The last revision with no problem
- **GIVEN** a goal in planning whose last revision is 2, with no problem
- **WHEN** the user sends the request with the `revision` 2
- **THEN** the daemon approves revision 2

### Requirement: Answer of an approval
An approval SHALL give the `status` of the goal and the `tasks` that it created,
each with its `key` and its `id`, in the order of the document.

#### Scenario: A plan of two tasks
- **GIVEN** a document with the task `store` and then the task `page`
- **WHEN** the user approves it
- **THEN** the answer has the status `active`
- **AND** the answer has the key and the id of `store`, and then those of `page`

### Requirement: Only the user approves
Only the user SHALL approve a revision, and the orchestrator and each other
session get 403.

#### Scenario: An approval by the orchestrator
- **WHEN** the orchestrator of the goal sends an approval
- **THEN** the daemon answers 403

#### Scenario: An approval by a different session
- **WHEN** a session of a task agent sends an approval
- **THEN** the daemon answers 403

### Requirement: Refused approval
An approval SHALL get 409 in each of these cases:

- the goal is not in planning
- the goal has no document
- the revision is not the last one
- the document has no task
- the revision has problems

#### Scenario: A goal that is not in planning
- **GIVEN** a goal whose plan is approved
- **WHEN** the user approves the revision again
- **THEN** the daemon answers 409

#### Scenario: A goal with no document
- **GIVEN** a goal in planning with no plan document
- **WHEN** the user sends an approval
- **THEN** the daemon answers 409

#### Scenario: An old revision
- **GIVEN** a document at revision 2
- **WHEN** the user approves revision 1
- **THEN** the daemon answers 409

#### Scenario: A document with no task
- **GIVEN** a last revision with no task
- **WHEN** the user approves it
- **THEN** the daemon answers 409

#### Scenario: A revision with problems
- **GIVEN** a last revision with a problem
- **WHEN** the user approves it
- **THEN** the daemon answers 409

### Requirement: State after a refused approval
A refused approval SHALL change nothing.

#### Scenario: A refused approval of a goal in planning
- **GIVEN** a goal in planning with a problem in its last revision
- **WHEN** the user approves that revision
- **THEN** the goal is still in planning
- **AND** the goal has no new task

### Requirement: Check at the approval
The daemon SHALL check the document again at the approval, as the author of its
save (see "Author in the check").

#### Scenario: A model that went off after the save
- **GIVEN** a revision by the orchestrator with no problem
- **AND** a model of the revision that went off after the save
- **WHEN** the user approves the revision
- **THEN** the check finds a problem

### Requirement: Problem at the approval
A problem that the check finds at the approval SHALL refuse the approval.

#### Scenario: A new problem
- **GIVEN** a revision that had no problem at its save and has a problem now
- **WHEN** the user approves the revision
- **THEN** the daemon refuses the approval

### Requirement: Message of a problem at the approval
The message of that refusal SHALL give each problem with its line.

#### Scenario: Two new problems
- **GIVEN** a revision that had no problem at its save and has two problems now
- **WHEN** the user approves the revision
- **THEN** the message has the two problems, each with its line

### Requirement: Problems of a revision after its approval check
The problems of the revision SHALL stay as they are after the check at the
approval (see "Problems of an old revision").

#### Scenario: A read after a refused approval
- **GIVEN** a revision that had no problem at its save
- **AND** an approval that the daemon refused for a new problem
- **WHEN** a client reads the revision
- **THEN** the revision has no problem

### Requirement: One write for an approval
One write SHALL create every task, record the approval and make the goal
`active`, and where one part fails, none of it is made.

#### Scenario: Each part succeeds
- **GIVEN** a last revision with two tasks and no problem
- **WHEN** the user approves it
- **THEN** the goal has the two tasks
- **AND** the goal is `active`

#### Scenario: A save during the approval
- **GIVEN** an approval of revision 1 that is under way
- **WHEN** a save stores revision 2 before the write
- **THEN** the daemon refuses the approval
- **AND** the goal has no new task and is still in planning

### Requirement: Approval whose caller hangs up
An approval SHALL run to its end also where its caller hangs up.

#### Scenario: A closed connection
- **GIVEN** an approval that is under way
- **WHEN** its caller closes the connection
- **THEN** the approval runs to its end

### Requirement: Task from a plan
A task SHALL get what a task creation of the author makes of the same values:
the title, the agents, the dependencies, the repository and the host.

#### Scenario: A plan and a task creation with the same values
- **GIVEN** a task creation by the author with the values of a task in the plan
- **WHEN** the user approves the plan
- **THEN** the task of the plan has the same title, agents, dependencies,
  repository and host

### Requirement: Task from a plan that names no host
A task that names no host SHALL get one when it can start ([[hosts]]).

#### Scenario: A task that waits for a dependency
- **GIVEN** a plan with a task that names no host and depends on another task
- **WHEN** the user approves the plan
- **THEN** the task has no host while it waits
- **AND** the task gets a host when it can start

### Requirement: Description of a task from a plan
The description of a task SHALL be its four ticket sections, each one under a
`##` heading.

#### Scenario: A task with text in each ticket section
- **GIVEN** a plan with a task that has text in Objective, Criteria, Interfaces
  and Out of scope
- **WHEN** the user approves the plan
- **THEN** the description has the headings `## Objective`, `## Criteria`,
  `## Interfaces` and `## Out of scope`
- **AND** each heading has the text of its section

### Requirement: Ticket section with no text
A ticket section with no text SHALL say `None` in the description.

#### Scenario: An empty Interfaces section
- **GIVEN** a plan with a task that has no text in its Interfaces section
- **WHEN** the user approves the plan
- **THEN** the description has `None` under `## Interfaces`

### Requirement: Draft on the worker of a far host
A task that names a far host SHALL be a draft on its worker ([[hosts#102]],
[[hosts#103]], [[hosts#104]], [[hosts#105]]).

#### Scenario: A plan with a far task
- **GIVEN** a plan with a task that names a far host
- **WHEN** the user approves the plan
- **THEN** the worker of that host holds the task as a draft
- **AND** the task starts there after the approval

### Requirement: Draft before the write
The daemon SHALL send each draft before the write of the approval
(see "One write for an approval").

#### Scenario: A plan with a far task and a local task
- **GIVEN** a plan with a task that names a far host and a task on the local
  host
- **WHEN** the user approves the plan
- **THEN** the worker gets the draft before the goal is `active`

### Requirement: Record of a draft
The daemon SHALL record each draft before it sends it.

#### Scenario: A stop after the record
- **GIVEN** an approval that recorded a draft
- **WHEN** the daemon stops before the write
- **THEN** the record of the draft is there after the start

### Requirement: Worker that refuses a draft
A worker that refuses a draft SHALL refuse the approval.

#### Scenario: One refused draft of two
- **GIVEN** a plan with two tasks that name a far host
- **WHEN** the user approves the plan and the worker refuses the second draft
- **THEN** the daemon refuses the approval
- **AND** the goal has no new task and is still in planning

### Requirement: Revoke of the drafts
When the approval is refused, the daemon SHALL revoke the drafts of the
approval, also after a stop ([[hosts#138]]).

#### Scenario: A draft that another worker accepted
- **GIVEN** an approval with a draft that a worker accepted
- **WHEN** a worker refuses another draft of the approval
- **THEN** the accepted draft is cancelled on its worker

#### Scenario: A save during the approval
- **GIVEN** an approval of revision 1 with a draft that a worker holds
- **WHEN** a save stores revision 2, and the daemon refuses the approval
- **THEN** the draft is cancelled on its worker

#### Scenario: A stop before the revoke
- **GIVEN** a refused approval with a draft that is not revoked
- **WHEN** the daemon stops and starts again
- **THEN** the daemon revokes the draft

### Requirement: Answer of a worker that the draft does not name
Where a worker answers that the draft does not name, the daemon SHALL refuse the
approval.

#### Scenario: A draft that reaches another worker
- **GIVEN** a draft that names the worker `worker-a`
- **WHEN** another worker takes the draft and answers
- **THEN** the daemon refuses the approval

### Requirement: Revoke at a worker that the draft does not name
A worker that answers and that the draft does not name SHALL get the revoke.

#### Scenario: A draft that another worker took
- **GIVEN** a draft that names the worker `worker-a`
- **WHEN** another worker takes the draft and answers
- **THEN** the draft is cancelled on the worker that took it

### Requirement: Lost answer of a worker
A lost answer of a worker SHALL be no refusal, and the plan starts.

#### Scenario: An answer that does not arrive
- **GIVEN** a plan with a task that names a far host
- **WHEN** the worker takes the draft and its answer is lost
- **THEN** the daemon approves the plan

### Requirement: Draft again after a lost answer
After a lost answer, the follower of the host SHALL send the same draft again.

#### Scenario: An answer that does not arrive
- **GIVEN** a plan with a task that names a far host
- **WHEN** the worker takes the draft and its answer is lost
- **THEN** the follower of the host sends the draft again
- **AND** the worker has one task, and that task starts

### Requirement: Approval as the only start of a plan
The approval SHALL be the only start of a plan ([[planning-a-goal#10]]).

#### Scenario: A plan with no approval
- **GIVEN** a goal in planning with a document that has no problem
- **WHEN** no user approves the document
- **THEN** no task of the document starts

### Requirement: Start of the tasks
After an approval, the scheduler SHALL start each task.

#### Scenario: A task with no dependency
- **GIVEN** a plan with a task that has no dependency
- **WHEN** the user approves the plan
- **THEN** the scheduler starts the task

### Requirement: End of plan mode
At the approval, each live orchestrator session of the goal SHALL leave plan
mode ([[acp-runtime#22]]).

#### Scenario: A live orchestrator
- **GIVEN** a live orchestrator session in plan mode
- **WHEN** the user approves the plan
- **THEN** the session goes back to its own mode

#### Scenario: An orchestrator that launches during the approval
- **GIVEN** an orchestrator session of the goal that launches
- **WHEN** the user approves the plan during the launch
- **THEN** the session leaves plan mode

### Requirement: Earlier task of the goal
A task that was in the goal before the approval SHALL start too.

#### Scenario: A goal with one task and a plan of one task
- **GIVEN** a goal in planning that has a task, and a document with one more
  task
- **WHEN** the user approves the document
- **THEN** the two tasks start

### Requirement: Earlier task with a column that has no agent
Where a task that was in the goal before has a column with no agent, the
approval SHALL get 409.

#### Scenario: A column `review` with no agent
- **GIVEN** a goal in planning that has a task with no agent on the column
  `review`
- **WHEN** the user approves the document
- **THEN** the daemon answers 409
- **AND** the goal has no new task

### Requirement: Record of the approved revision
The daemon SHALL record the approved revision, and each read of the document
gives it as `approved_revision`, null before the approval.

#### Scenario: A read before the approval
- **GIVEN** a goal in planning with a document
- **WHEN** a client reads the document
- **THEN** `approved_revision` is null

#### Scenario: A read after the approval
- **GIVEN** the user approved revision 2
- **WHEN** a client reads the document
- **THEN** `approved_revision` is 2

### Requirement: Event of an approval
The approval SHALL publish one `plan_document_updated` event with the
`approved_revision`.

#### Scenario: An approved revision
- **WHEN** the user approves revision 2
- **THEN** the daemon publishes one `plan_document_updated` event with the
  `approved_revision` 2

#### Scenario: The event of the save comes late
- **GIVEN** the app got the event of the approval of revision 2
- **WHEN** the event of the save of revision 2 comes
- **THEN** the app still shows revision 2 as approved

### Requirement: Save after an approval
No save SHALL come after the approval (see "Save outside planning").

#### Scenario: A save on the approved revision
- **GIVEN** the user approved revision 2
- **WHEN** the orchestrator saves a text with the base revision 2
- **THEN** the daemon answers 409

### Requirement: News of the start
The daemon SHALL tell the orchestrator one time that the plan started, with the
id of each task beside its key.

#### Scenario: A live orchestrator
- **GIVEN** a goal with a live orchestrator
- **WHEN** the user approves a plan with the tasks `store` and `page`
- **THEN** the orchestrator gets one message that the plan started
- **AND** the message has the id of each task beside its key

### Requirement: News with no live orchestrator
With no live orchestrator, the news of the start SHALL wait for the next one.

#### Scenario: An orchestrator that starts later
- **GIVEN** an approved plan of a goal with no live orchestrator
- **WHEN** an orchestrator of the goal starts
- **THEN** that orchestrator gets the news

### Requirement: Approve button
The Plan tab SHALL have an Approve button while the goal is in planning, also in
edit mode.

#### Scenario: Edit mode with no edit
- **GIVEN** a goal in planning with a document that has no problem
- **WHEN** the user selects Edit
- **THEN** the tab has an Approve button

### Requirement: Revision that the button approves
The Approve button SHALL approve the revision on screen.

#### Scenario: Revision 2 on screen
- **GIVEN** the tab shows revision 2
- **WHEN** the user selects Approve
- **THEN** the tab sends an approval of revision 2

### Requirement: Approve button that is off
The Approve button SHALL be off while the tab holds an unsaved draft, and while
the revision has problems.

#### Scenario: An unsaved draft
- **GIVEN** a draft with edits
- **WHEN** the user looks at the tab
- **THEN** Approve is off

#### Scenario: A revision with problems
- **GIVEN** a last revision with a problem
- **WHEN** the user looks at the tab
- **THEN** Approve is off

### Requirement: Refused approval in the Plan tab
A refusal of an approval SHALL show its reason.

#### Scenario: An approval that the daemon refuses
- **WHEN** the user selects Approve and the daemon refuses the approval
- **THEN** the tab shows the reason of the daemon

#### Scenario: A new revision after the refusal
- **GIVEN** the tab shows the reason of a refused approval
- **WHEN** a new revision comes
- **THEN** the tab does not show that reason

### Requirement: Approval of another goal
The Plan tab of one goal SHALL show nothing of the approval of another.

#### Scenario: A refusal in another goal
- **GIVEN** the daemon refused an approval of a first goal
- **WHEN** the user opens the Plan tab of a second goal
- **THEN** the tab does not show that refusal

### Requirement: Plan tab after the approval
After the approval, the Plan tab SHALL show the approved revision, marked
Approved.

#### Scenario: An approved plan
- **WHEN** the user approves revision 2
- **THEN** the tab shows revision 2 with the mark Approved

### Requirement: Buttons after the approval
After the approval, the Plan tab SHALL have no Edit and no Approve.

#### Scenario: An approved plan
- **WHEN** the user approves revision 2
- **THEN** the tab has no Edit button
- **AND** the tab has no Approve button

### Requirement: Draft with no edit at the approval
At the approval, an open draft with no edit SHALL close.

#### Scenario: An open editor with no edit
- **GIVEN** an open editor with no edit
- **WHEN** the revision is approved
- **THEN** the editor closes
- **AND** the tab shows the approved revision

### Requirement: Draft with edits at the approval
At the approval, an open draft with edits SHALL stay readable until the user
discards it (see "Draft after planning").

#### Scenario: A draft that the user discards
- **GIVEN** a draft with edits
- **WHEN** the revision is approved
- **THEN** the draft stays readable
- **AND** the tab shows the approved revision after the user discards the draft

### Requirement: Send back for review
`POST /v1/goals/{id}/plan/review` SHALL take the `revision` that the user sends
back.

#### Scenario: A send back of the last revision
- **GIVEN** a goal in planning with a live orchestrator and a document at
  revision 2
- **WHEN** the user sends the request with the `revision` 2
- **THEN** the orchestrator reviews revision 2

### Requirement: Answer of a send back
A send back SHALL return the live review state, a `PlanReviewDto` with
`revision` and `session_id`.

#### Scenario: A send back of revision 2
- **GIVEN** a goal in planning with a live orchestrator and a document at
  revision 2
- **WHEN** the user sends revision 2 back
- **THEN** the answer has the `revision` 2 and the `session_id` of the
  orchestrator

### Requirement: Only the user sends back
Only the user SHALL send a revision back, and each other session gets 403.

#### Scenario: A send back by the orchestrator
- **WHEN** the orchestrator of the goal sends a revision back
- **THEN** the daemon answers 403

### Requirement: Refused send back
A send back SHALL get 409 in each of these cases:

- the goal is not in planning
- the goal has no live orchestrator session
- the goal has no document
- the revision is not the last one
- a review already runs

#### Scenario: A goal that is not in planning
- **GIVEN** a goal that is `active`
- **WHEN** the user sends a revision back
- **THEN** the daemon answers 409

#### Scenario: No live orchestrator
- **GIVEN** a goal in planning with no live orchestrator session
- **WHEN** the user sends the last revision back
- **THEN** the daemon answers 409

#### Scenario: A goal with no document
- **GIVEN** a goal in planning with no plan document
- **WHEN** the user sends a revision back
- **THEN** the daemon answers 409

#### Scenario: An old revision
- **GIVEN** a document at revision 2
- **WHEN** the user sends revision 1 back
- **THEN** the daemon answers 409

#### Scenario: A review that runs
- **GIVEN** a review that runs
- **WHEN** the user sends the last revision back again
- **THEN** the daemon answers 409

### Requirement: Content of a send back
On a send back, the daemon SHALL give the live orchestrator these parts:

- the last revision
- any problems on it
- its unified difference from the last revision of the orchestrator, or from an
  empty document where the orchestrator saved none

#### Scenario: A revision of the user after one of the orchestrator
- **GIVEN** the orchestrator saved revision 1, and the user saved revision 2
  with a problem
- **WHEN** the user sends revision 2 back
- **THEN** the orchestrator gets the text of revision 2 and its problem
- **AND** the orchestrator gets the difference from revision 1 to revision 2

#### Scenario: No revision of the orchestrator
- **GIVEN** the user saved each revision
- **WHEN** the user sends the last revision back
- **THEN** the orchestrator gets the difference from an empty document

### Requirement: Event of a review that starts
The start of a review SHALL publish one `plan_document_updated` event with the
live review state.

#### Scenario: A send back
- **WHEN** the user sends the last revision back
- **THEN** the daemon publishes one `plan_document_updated` event
- **AND** the `review` of the event has the revision and the session

### Requirement: Review state in reads
While the review turn runs, each read of the plan document SHALL carry the live
review state, also after a daemon restart that reconnects to a relay that runs
the turn.

#### Scenario: A read during the review
- **GIVEN** a review that runs
- **WHEN** a client reads the document
- **THEN** `review` has the revision and the session of the review

#### Scenario: A daemon restart during the review
- **GIVEN** a review whose turn runs in a relay
- **WHEN** the daemon restarts and reconnects to the relay
- **THEN** a read of the document has the live review state

### Requirement: Review state in events
While the review turn runs, each `plan_document_updated` event SHALL carry the
live review state, also after a daemon restart that reconnects to a relay that
runs the turn.

#### Scenario: A save of the orchestrator during the review
- **GIVEN** a review that runs
- **WHEN** the orchestrator saves a revision
- **THEN** the event of the save has the live review state

### Requirement: User save during a review
While the review turn runs, the daemon SHALL refuse a save by the user with 409,
also a save whose check started before the review.

#### Scenario: A save by the user
- **GIVEN** a review that runs
- **WHEN** the user saves a text on the last revision
- **THEN** the daemon answers 409

#### Scenario: A save whose check started before the review
- **GIVEN** a save by the user whose check runs
- **WHEN** a review starts before the check ends
- **THEN** the daemon answers the save with 409

### Requirement: User approval during a review
While the review turn runs, the daemon SHALL refuse an approval by the user with
409.

#### Scenario: An approval by the user
- **GIVEN** a review that runs
- **WHEN** the user approves the last revision
- **THEN** the daemon answers 409

### Requirement: Orchestrator save during a review
The orchestrator SHALL still save new revisions during its review turn.

#### Scenario: A save by the orchestrator
- **GIVEN** a review that runs
- **WHEN** the orchestrator saves a text on the last revision
- **THEN** the daemon stores a new revision

### Requirement: End of a review
The review state SHALL end when the review turn ends, when the turn fails, or
when the orchestrator session stops.

#### Scenario: The turn ends
- **GIVEN** a review that runs
- **WHEN** the review turn ends
- **THEN** a read of the document has the `review` null

#### Scenario: The turn fails
- **GIVEN** a review that runs
- **WHEN** the review turn fails
- **THEN** a read of the document has the `review` null

#### Scenario: The session stops
- **GIVEN** a review that runs
- **WHEN** the orchestrator session stops
- **THEN** a read of the document has the `review` null

### Requirement: Event of a review that ends
At the end of a review, the daemon SHALL publish one `plan_document_updated`
event with `review: null`.

#### Scenario: The review turn ends
- **GIVEN** a review that runs
- **WHEN** the review turn ends
- **THEN** the daemon publishes one `plan_document_updated` event with
  `review: null`

### Requirement: User save after a review
After the end of a review, a save by the user SHALL work again.

#### Scenario: A save after the review
- **GIVEN** a review that ended
- **WHEN** the user saves a text on the last revision
- **THEN** the daemon stores a new revision

### Requirement: User approval after a review
After the end of a review, an approval by the user SHALL work again.

#### Scenario: An approval after the review
- **GIVEN** a review that ended, and a last revision with no problem
- **WHEN** the user approves the last revision
- **THEN** the daemon approves the revision

### Requirement: Send back button
The Plan tab SHALL have a `Send back` button beside `Approve` while the goal is
in planning, also in edit mode.

#### Scenario: A revision with problems
- **GIVEN** a goal in planning with a problem in its last revision
- **WHEN** the user selects `Send back`
- **THEN** the tab sends the revision on screen back for review

### Requirement: No note with a send back
The `Send back` button SHALL take no note.

#### Scenario: A click on the button
- **WHEN** the user selects `Send back`
- **THEN** the tab sends the revision back and asks for no note

### Requirement: Send back button that is off
The `Send back` button SHALL be off while the tab holds an unsaved draft, while
a review runs, and after approval.

#### Scenario: An unsaved draft
- **GIVEN** a draft with edits
- **WHEN** the user looks at the tab
- **THEN** `Send back` is off

#### Scenario: A review that runs
- **GIVEN** a review that runs
- **WHEN** the user looks at the tab
- **THEN** `Send back` is off

#### Scenario: An approved plan
- **GIVEN** the user approved the plan
- **WHEN** the user looks at the tab
- **THEN** the user cannot send the revision back

### Requirement: Refused send back in the Plan tab
A refusal of a send back SHALL show its reason until a new revision comes.

#### Scenario: A send back that the daemon refuses
- **WHEN** the user selects `Send back` and the daemon refuses it
- **THEN** the tab shows the reason of the daemon

#### Scenario: A new revision after the refusal
- **GIVEN** the tab shows the reason of a refused send back
- **WHEN** a new revision comes
- **THEN** the tab does not show that reason

### Requirement: Review state in the Plan tab
While a review runs, the Plan tab SHALL show that state.

#### Scenario: A review that starts and ends in edit mode
- **GIVEN** the user has the editor open
- **WHEN** a review starts
- **THEN** the tab shows that a review runs
- **AND** the tab does not show it after the review ends

### Requirement: Edit during a review
While a review runs, the Plan tab SHALL disable `Edit`.

#### Scenario: The document on screen
- **GIVEN** a review that runs
- **WHEN** the user looks at the document in the tab
- **THEN** `Edit` is off

### Requirement: Save button during a review
While a review runs, the Plan tab SHALL disable `Save`.

#### Scenario: An open editor
- **GIVEN** an open editor with edits
- **WHEN** a review starts
- **THEN** `Save` is off

### Requirement: Send back button during a review
While a review runs, the Plan tab SHALL disable `Send back`.

#### Scenario: The document on screen
- **GIVEN** a review that runs
- **WHEN** the user looks at the document in the tab
- **THEN** `Send back` is off

### Requirement: Approve button during a review
While a review runs, the Plan tab SHALL disable `Approve`.

#### Scenario: A revision with no problem
- **GIVEN** a review that runs on a revision with no problem
- **WHEN** the user looks at the document in the tab
- **THEN** `Approve` is off

### Requirement: Changes view
A `Changes` toggle in the Plan tab SHALL show the difference between the last
revision and the last revision of the other author. The tab reads
`other_author_revision` through `?revision=<n>`.

#### Scenario: A revision of the user after one of the orchestrator
- **GIVEN** the orchestrator saved revision 1, and the user saved revision 2
- **WHEN** the user selects `Changes`
- **THEN** the tab reads revision 1
- **AND** the tab shows the difference from revision 1 to revision 2

### Requirement: Layout of the Changes view
The Changes view SHALL be a single-column wrapped merge view that fits a 34 rem
panel.

#### Scenario: Long changed lines
- **GIVEN** a panel of 34 rem, and a difference with long added and deleted
  lines
- **WHEN** the user selects `Changes`
- **THEN** the long lines wrap
- **AND** the view fits the panel

### Requirement: Changes toggle that is off
The `Changes` toggle SHALL be off where the other author has saved no earlier
revision.

#### Scenario: Revisions of one author
- **GIVEN** the user saved each revision
- **WHEN** the user looks at the tab
- **THEN** `Changes` is off
