# Skills and staffed agents Specification

## Purpose

Ariadne defines one agent type, the orchestrator, and even its playbook is a
skill, fixed by name rather than staffed. Every other agent is generic, and
becomes what its task needs by loading skills. A task is staffed one agent per
step of its workflow that takes one (`workflows`). A step with `session:` takes
no agent: the agent of the step that it names works it (`workflows`, "Column with
a session key").

In scope:

- what a skill is
- the catalog that Ariadne ships
- who may edit a skill
- how a task staffs an agent on skills
- what a seat means once identity is gone

Out of scope:

- how a skill document reaches the agent (`agent-launch`)
- how the index is written into the system prompt
  (`prompts-and-simplified-technical-english`)
- the lifecycle that the seats sit in (`goal-and-task-lifecycle`, `workflows`)

## Requirements

### Requirement: Skill document
A skill SHALL be one document, a `SKILL.md` with YAML frontmatter and a body,
that tells a generic agent how to do one kind of work, and the name is how a
task loads it.

#### Scenario: A skill loaded by name
- **WHEN** a task names a skill
- **THEN** the agent gets the `SKILL.md` of that name

### Requirement: Two checks of a skill name
The name of a skill of the user's own SHALL be checked in two parts, its shape
and its path, on the route and in the store, since the name becomes a directory
under the shared skills directory.

#### Scenario: The store and the route
- **WHEN** a client creates a skill with a bad name, on the route or in the
  store
- **THEN** both refuse the same names

### Requirement: Shape of a skill name
The shape of a skill name MUST be 1 to 64 characters of ASCII letters in either
case, digits, hyphens and underscores, and it does not lead with a hyphen or a
dot.

#### Scenario: A mixed-case name
- **WHEN** a user creates a name with mixed case, a digit and an underscore
- **THEN** it is accepted

#### Scenario: A leading dot
- **WHEN** a user creates a name with a leading dot, a leading hyphen or a space
- **THEN** it is refused

### Requirement: Path of a skill name
A skill name joined onto the skills directory, canonicalized where a real one is
on hand, MUST stay a direct entry of it, with its parent and its file name
unchanged by the join.

#### Scenario: A separator in the name
- **WHEN** a name holds `/` or `\`, or is `.` or `..`
- **THEN** it is refused with 422

### Requirement: Refusal of a skill name
A name that fails either part SHALL be refused with 422 rather than written,
`../etc` or an absolute path included.

#### Scenario: A path out of the directory
- **WHEN** a client creates the skill `../etc`
- **THEN** the daemon answers 422 and writes nothing under the skills directory

### Requirement: Skill name that differs only in case
A name that is equal, case-insensitively, to a name already there, shipped
skills included, SHALL be refused with 409.

```
A case-insensitive volume, the macOS default and Windows's own, writes `Demo`
and `demo` to the one directory. The second one would silently overwrite the
document of the first on the next sync.
```

#### Scenario: A shipped name in capitals
- **WHEN** a user creates a skill with the name of a shipped skill in other case
- **THEN** the daemon answers 409
- **AND** the first name's document is never overwritten

### Requirement: Race of two creates
The case check and the insert of the row SHALL run in one write transaction, on
the store's one write connection, not with a read through the separate read pool
first. Two concurrent creates of names that differ only in case then cannot both
insert.

#### Scenario: Two creates at once
- **WHEN** two creates of names that differ only in case run at the same time
- **THEN** exactly one of them is ever created

### Requirement: Agent with no identity
An agent SHALL have no identity: it is a registry agent, a model, an effort, a
brief and a set of skills.

#### Scenario: Two tasks with the same staffing
- **WHEN** two tasks are staffed with the same model and skills
- **THEN** each agent is only these values

### Requirement: Pin of an agent
The pin of an agent SHALL be one string, `<agent>:<model>`, where `<agent>` is
the id of an agent in the daemon's ACP registry (`models-effort-and-pins`).

#### Scenario: A written agent
- **WHEN** an agent is written on a pin
- **THEN** the store holds that pin whole
- **AND** no table names an agent by anything but the registry id at the head of
  its pin

### Requirement: Required agent and model
The agent and the model of a pin SHALL both be required, so every agent names
both.

#### Scenario: A pin with no model
- **WHEN** a staffing gives an agent with no model
- **THEN** it is refused

### Requirement: No stored agent kind
No agent kind SHALL be stored beside the pin.

#### Scenario: The schema
- **WHEN** the schema of an agent is read
- **THEN** it has no agent kind beside the pin

### Requirement: Meaning of a seat
A seat SHALL say only where the agent sits.

#### Scenario: Two seats of one task
- **WHEN** a task has a develop agent and a review agent
- **THEN** both have the seat `agent`

### Requirement: Difference of the column agents
The agents of a develop column and of a review column SHALL both be `agent`, and
differ only in the column that they staff and the skills that they hold.

#### Scenario: Develop and review
- **WHEN** a task is staffed for `develop` and `review`
- **THEN** the two agents differ in column and skills only

### Requirement: Last column of the develop agent
In a shipped workflow, the develop agent SHALL also work the last column,
`land`, in its own session (`workflows`, "Column with a session key"). In
`specification`, the agent of `specify` works the last `land` of the task in the
same way.

#### Scenario: The merge column
- **WHEN** a task of a shipped workflow enters its last column
- **THEN** the agent of its first column works it in its own session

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

### Requirement: Skills of a named column's agent
The agent of a named column SHALL also hold the skills of each column that names
its column, after its own, each once (`workflows`, "Skills of a shared agent").

#### Scenario: The develop agent
- **WHEN** the workflow has `merge` with `session: develop`
- **THEN** the develop agent holds its own skills and then those of `merge`

### Requirement: Column and ordinal of a task agent
A task agent SHALL be written with its column (`step`) and its ordinal, which is
the column's position in the task's staffing list.

#### Scenario: Two agents
- **WHEN** a task is staffed for `develop` and `review`
- **THEN** each agent row has its column and its position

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

### Requirement: No skill for opening a request
The catalog SHALL hold no `pull-request` skill: opening a request is the
daemon's own tool (`open_pull_request`), and the agent that works the `pr`
column makes that one call (`workflows`).

#### Scenario: The catalog
- **GIVEN** a fresh database
- **WHEN** an agent wants to open a request
- **THEN** no `pull-request` skill exists for it

### Requirement: Skill that nothing is staffed on
The catalog SHALL hold what Ariadne is staffed on, so a skill that nothing is
ever staffed on leaves it.

```
`release`, `dependency-upgrade`, `security-review` and `triage` were staffed on
no agent in the first twenty-three goals and were taken out. The work that each
one covered is a task like any other, staffed on the skills that do the work.
```

#### Scenario: The removed skills
- **WHEN** a fresh daemon lists its skills
- **THEN** `release`, `dependency-upgrade`, `security-review` and `triage` are
  not there

### Requirement: Skills that are staffed together
A skill that is always staffed beside another SHALL be one skill. `testing` is
merged into `coding`, which states both, so the orchestrator makes one decision
where it made two.

```
92 of the 96 staffings of `testing` sat on an agent that held `coding` too.
```

#### Scenario: Testing and coding
- **WHEN** a fresh daemon lists its skills
- **THEN** `coding` is there and `testing` is not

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

### Requirement: Procedures of the merged skills
The absorbing documents SHALL keep the procedures of the merged skills in their
own sections.

#### Scenario: The absorbing document
- **WHEN** a reader opens `code-review`
- **THEN** it keeps the procedures of spec review and performance review in
  sections

### Requirement: Dropped debugging and migration skills
`debugging` and `migration` SHALL have left the catalog by a plain drop, at the
user's decision: no skill took over their work, so no staffing is rewritten, and
each row is taken out (see "Built-in that the catalog no longer holds").

#### Scenario: An old database
- **WHEN** a database with a `debugging` row is opened
- **THEN** no staffing is rewritten and the row is taken out

### Requirement: Home of a shipped document
Each shipped document SHALL live in the code of Ariadne and be seeded with a
`NULL` document, so a reworded skill reaches every database without a migration.

#### Scenario: A new release
- **WHEN** a release rewords a shipped skill
- **THEN** an existing database reads the new text with no migration

### Requirement: Reset of a shipped document
A reset SHALL drop the document of the row rather than copy a default into it.

#### Scenario: A reset
- **GIVEN** a shipped skill with a user document
- **WHEN** a client resets it
- **THEN** it runs on the shipped document again

### Requirement: Seeding by name
Seeding SHALL be by name and run on every open: a shipped skill that the
database lacks is added on the shipped text.

#### Scenario: A new shipped skill
- **GIVEN** an existing database that lacks the name of the new skill
- **WHEN** it is opened by a release with a new skill
- **THEN** the skill is added on its shipped text

### Requirement: Documents that seeding leaves alone
Seeding SHALL touch no document that the database holds: an edited document
stays edited, and a deleted skill of the user's own stays deleted.

#### Scenario: A reopen
- **GIVEN** an edited document and a deleted user skill
- **WHEN** the database is opened again
- **THEN** no row that it held is reseeded

### Requirement: Adoption of a user skill
A skill of the user's own under a name that the catalog gained SHALL be adopted,
but not `explainer` (see "Move of a user skill named explainer"): the row
becomes a built-in, its text stays as the override, and a reset of it goes to
the shipped document.

#### Scenario: A name the catalog gains
- **GIVEN** a user skill with a name, other than `explainer`, that the catalog
  now ships
- **WHEN** the database is opened
- **THEN** it is a built-in on its own text
- **AND** a reset gives the shipped document

### Requirement: Move of a user skill named explainer
A skill of the user's own named `explainer`, in any case, SHALL move to the
first free name of `explainer-custom`, `explainer-custom-2` and so on, since no
task agent may load `explainer` (see "Refused skills of a task agent").

#### Scenario: An old explainer skill
- **GIVEN** a user skill `Explainer` with work on it, and the name
  `explainer-custom` free
- **WHEN** the database is opened
- **THEN** it moves to `explainer-custom`

### Requirement: Text of a moved explainer skill
The text of a moved skill SHALL stay, but for its own `name` line.

#### Scenario: The moved document
- **WHEN** the skill moves to a free name
- **THEN** only its `name` line changes

### Requirement: References to a moved explainer skill
Each staffing, workflow, column and request that named the moved skill SHALL
name the new name, so its tasks still load it.

#### Scenario: A staffed task
- **WHEN** the skill moves
- **THEN** the staffing, the workflow, the column and the request name the new
  name

### Requirement: Shipped explainer skill
The shipped `explainer` skill SHALL take the name, on the shipped text.

#### Scenario: After the move
- **WHEN** the database is opened
- **THEN** `explainer` runs on the shipped text

### Requirement: Built-in that the catalog no longer holds
The same open SHALL take out a built-in that the catalog no longer holds, so
that the drop of a skill reaches an old database the way an added skill does.

#### Scenario: A dropped shipped skill
- **WHEN** an existing database is opened by a release without the skill
- **THEN** the built-in leaves it

### Requirement: Staffings of a merged skill
A skill that merged into another SHALL go first: the staffings that named it
name the skill that does its work now, and an agent staffed on both keeps one
row.

#### Scenario: An agent staffed on both
- **GIVEN** an agent staffed on `coding` and `testing`
- **WHEN** the database is opened
- **THEN** it has one row of `coding`

### Requirement: Dropped row on the shipped text
A dropped row still on the shipped text, which holds nothing of anybody's, SHALL
go, unless an unfinished task loads it (see "Dropped row that an unfinished task
loads").

#### Scenario: An untouched row
- **GIVEN** no unfinished task loads the dropped built-in
- **WHEN** it has no document of a user
- **THEN** the row is deleted

### Requirement: Dropped row with a user document
A dropped row that somebody wrote a document over SHALL keep their text and
become a skill of their own, theirs to delete and no longer resettable.

#### Scenario: An edited dropped skill
- **WHEN** a dropped built-in has a user document
- **THEN** it becomes a user skill with that text

### Requirement: Reset of a shipped skill
A skill that Ariadne ships SHALL be reset, never deleted.

#### Scenario: A delete of a shipped skill
- **WHEN** a client deletes a shipped skill
- **THEN** it is refused

### Requirement: Delete of a user skill
A skill of the user's own SHALL be deleted, never reset: nothing ships under its
name to go back to.

#### Scenario: A reset of a user skill
- **WHEN** a client resets a user skill
- **THEN** it is refused

### Requirement: Skill that a workflow column names
A workflow's own column that names a skill SHALL keep blocking its delete: it
has no task that can end.

#### Scenario: A skill in a workflow
- **WHEN** a client deletes a skill that a workflow column names
- **THEN** it is refused

### Requirement: Staffing on an unknown skill
An agent SHALL NOT be staffed on a skill that nothing answers to.

#### Scenario: An unknown name
- **WHEN** a staffing names a skill that no row has
- **THEN** it is refused

### Requirement: Seat of a skill
A skill SHALL have a seat, read from its name and stored in no column:

```
orchestration  the orchestrator's
pr-reviewer    the review operation's: its fixed `review` column stages it
               (workflows, "Column of a review operation") and the daemon loads
               it for a review session
explainer      the explainer session's, onto which the daemon loads it
               (explanations)
every other    a column agent's, `pr-babysit` included
```

#### Scenario: The seat of each skill
- **WHEN** a client reads the skill routes
- **THEN** only `pr-reviewer` has the pull request seat
- **AND** `explainer` shows its own seat and `pr-babysit` is a task skill

#### Scenario: An explainer session
- **WHEN** an explainer session starts
- **THEN** it indexes `explainer` alone and holds its document in the run
  directory

#### Scenario: An edit of the explainer skill
- **WHEN** a user edits or resets `explainer`
- **THEN** the next explainer start reads the new text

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

### Requirement: Skills that list_skills leaves out
`list_skills` SHALL list none of `orchestration`, `pr-reviewer` and `explainer`
(`mcp-tool-surface`).

#### Scenario: The catalog of the orchestrator
- **WHEN** the orchestrator calls `list_skills`
- **THEN** the three skills are not there

### Requirement: Skills screen
The Skills screen SHALL show all three of them: `orchestration`, `pr-reviewer`
and `explainer`.

#### Scenario: The screen
- **WHEN** a user opens the Skills screen
- **THEN** it shows `orchestration`, `pr-reviewer` and `explainer`

### Requirement: Skills with no document
`list_skills` SHALL NOT list a skill with no document, shipped or written, or
one of blank space only: a dropped skill keeps its row for an old staffing, but
the catalog never offers that row as a fresh choice (`mcp-tool-surface`).

#### Scenario: A dropped skill
- **GIVEN** a `pull-request` row kept for an old staffing
- **WHEN** the orchestrator calls `list_skills`
- **THEN** the row is left out
- **AND** a skill with a document, shipped or written, is still listed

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

### Requirement: Edit of the orchestrator skill
An edit or a reset of the orchestrator's skill SHALL reach the next launch, and
changes what a running session reads when it opens the document again.

#### Scenario: An edit of the playbook
- **WHEN** a user edits `orchestration` while an orchestrator runs
- **THEN** the next open of the document and the next launch read the new text

### Requirement: Text rules of a skill document
A skill document SHALL obey the STE rules
(`prompts-and-simplified-technical-english`, "Simplified Technical English of
shipped texts") and the size caps (`prompts-and-simplified-technical-english`,
"Size caps of skill documents"), the same as every other default text.

#### Scenario: The one skill cap
- **WHEN** the tests of the shipped skills run
- **THEN** every document is within the skill cap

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

### Requirement: No slices in a skill
No skill SHALL divide a task into slices or small commits.

#### Scenario: The shipped skills
- **WHEN** a reader checks the shipped skills
- **THEN** none divides a task

### Requirement: One commit for a task
`coding` SHALL build the whole task and commit it once.

#### Scenario: The coding skill
- **WHEN** an agent follows `coding`
- **THEN** it commits the task once

### Requirement: New commit on a return
On a return from review, `coding` SHALL add a new commit and never amend.

#### Scenario: A return
- **WHEN** the work comes back from review
- **THEN** the agent adds a new commit and amends nothing

### Requirement: Refactoring path of coding
The refactoring path of `coding` SHALL hold every move in one commit and fix no
defect inside it (`prompts-and-simplified-technical-english`).

#### Scenario: A refactor with a defect found
- **WHEN** an agent on the refactoring path finds a defect
- **THEN** it fixes no defect there, and one commit holds every move

### Requirement: Checks that a skill names
A skill that runs checks SHALL say which: the checks of what it changed.

#### Scenario: A skill with checks
- **WHEN** a reader checks such a skill
- **THEN** it names the checks of the changed things

### Requirement: How a check runs
No skill SHALL repeat how a check runs: in the foreground, never polled, its
output in a log outside the worktree. The session rules own that
(`prompts-and-simplified-technical-english`, `mcp-tool-surface`).

#### Scenario: The shipped skills
- **WHEN** a reader checks the shipped skills
- **THEN** none says how a check runs

### Requirement: End of the search step of coding
`coding` SHALL end its search step when the agent can name each definition that
it changes and its callers, not when a tool named every file that it opened.

#### Scenario: The search step
- **WHEN** the agent can name each changed definition and its callers
- **THEN** the search step is done

### Requirement: Repository rules that coding reads
`coding` SHALL read the repository rules that govern each file that it changes,
the test rules first.

#### Scenario: A change to a file
- **WHEN** the agent changes a file
- **THEN** it reads the rules of that file first

### Requirement: Bound documents of coding
`coding` SHALL change in the same commit each document that the repository rules
bind to the code.

#### Scenario: A document bound by a rule
- **WHEN** a rule binds a document to the changed code
- **THEN** the agent changes it in the same commit

### Requirement: Area spec of coding
`coding` SHALL read an area spec where the repository keeps one.

#### Scenario: A repository with area specs
- **WHEN** the agent changes an area with a spec
- **THEN** it reads that spec

### Requirement: Route of each change
`coding` SHALL route behavior, structure and prose to their proof before the
implementation.

#### Scenario: A mixed task
- **WHEN** a task has a behavior change and a prose change
- **THEN** the agent names the proof of each before it implements

### Requirement: Contradictions in coding
`coding` SHALL send a contradiction with both readings and its pick to the
requester, and then continue with that pick.

#### Scenario: A contradiction
- **WHEN** the agent finds two readings that disagree
- **THEN** it sends both and its pick
- **AND** it continues with the pick

### Requirement: Proof of a behavior claim
`coding` SHALL use independent expected values and public-interface assertions
that detect a breach of every required part of the claim.

#### Scenario: A claim with parts
- **WHEN** a claim has more than one required part
- **THEN** the test fails when any one part is broken

### Requirement: Findings on a return
On a return from review, `coding` SHALL search the code, tests and documents for
the pattern of each finding, and fix each finding and each instance in the task
scope.

#### Scenario: A finding with more instances
- **WHEN** a finding has another instance in the scope
- **THEN** the agent fixes both

### Requirement: Excluded instances
`coding` SHALL report excluded instances to the requester.

#### Scenario: An instance out of scope
- **WHEN** an instance of a finding is out of the task scope
- **THEN** the agent reports it to the requester

### Requirement: Cited tests
`coding` SHALL read each test that a document cites as proof and confirm that
the test exists and asserts the claim.

#### Scenario: A cited test
- **WHEN** a document cites a test
- **THEN** the agent reads it and confirms that it asserts the claim

### Requirement: Criterion with no proof
A criterion with no proof SHALL NOT count as done on any path of `coding`,
structure and prose included: it fixes the criterion or reports the blocker, and
never passes it as an open concern.

#### Scenario: A criterion with no proof
- **WHEN** a criterion has no proof at the end
- **THEN** the agent fixes it or reports a blocker

### Requirement: Check step of coding
The check step of `coding` SHALL run, after the focused checks, each touched
test file whole, and the checks that the repository's rules name for what it
changed, or the push hook's checks where they name none.

#### Scenario: No named checks
- **WHEN** the rules name no checks for the change
- **THEN** the agent runs the checks of the push hook

#### Scenario: A touched test file
- **WHEN** the focused checks pass
- **THEN** the agent runs that file whole

### Requirement: Build step of coding
`coding` SHALL write the simplest code that meets the criteria in its build
step.

#### Scenario: The build step
- **WHEN** the agent builds the change
- **THEN** it writes no more than the criteria need

### Requirement: Prose-only task in coding
`coding` SHALL refer a prose-only task to `documentation`.

#### Scenario: A prose task
- **WHEN** a task changes prose and no code
- **THEN** `coding` sends it to `documentation`

### Requirement: Prose changed with code
`coding` SHALL check the prose that changes with code.

#### Scenario: Code and prose
- **WHEN** a task changes code and a page
- **THEN** the agent checks the prose

### Requirement: Scope of documentation
`documentation` SHALL write or repair a prose page in a task with no code
change.

#### Scenario: A page task
- **WHEN** a task changes a page and no code
- **THEN** `documentation` covers it

### Requirement: Reads of documentation
`documentation` SHALL read the area rules and the software before it writes.

#### Scenario: A new page
- **WHEN** the agent starts a page
- **THEN** it reads the rules and the software first

### Requirement: Examples and page checks
`documentation` SHALL run each example and run the page checks.

#### Scenario: A page with examples
- **WHEN** the page has examples
- **THEN** the agent runs each one and the page checks

### Requirement: Link of a documentation page
`documentation` SHALL link the page.

#### Scenario: A new page
- **WHEN** the agent writes a page
- **THEN** it links the page

### Requirement: Commit of documentation
`documentation` SHALL commit once.

#### Scenario: A finished page
- **WHEN** the page is done
- **THEN** the agent makes one commit

### Requirement: Exclusions of documentation
The exclusions of `documentation` SHALL name `coding`, `spec-writing` and
`research`.

#### Scenario: The exclusion section
- **WHEN** a reader checks `documentation`
- **THEN** it names the three siblings

### Requirement: Sources of research
`research` SHALL cite a source for every fact.

#### Scenario: A report
- **WHEN** the agent writes a fact
- **THEN** it cites its source

### Requirement: Unchecked items of research
`research` SHALL list what it did not check.

#### Scenario: A partial research
- **WHEN** the agent did not check something
- **THEN** the report lists it

### Requirement: Change of a recommendation
A research report SHALL name what would change its recommendation.

#### Scenario: A recommendation
- **WHEN** the report recommends a course
- **THEN** it names what would change it

### Requirement: Delivery of a research report
`research` SHALL send the full research report to the requester.

#### Scenario: A finished report
- **WHEN** the research is done
- **THEN** the agent messages the full report to the orchestrator
- **AND** its column report references the returned message id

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

### Requirement: Task with code and spec
A task that changes code and spec together SHALL be `coding`'s, and the
exclusion of `spec-writing` says so.

#### Scenario: The exclusion section
- **WHEN** a reader checks `spec-writing`
- **THEN** it names `coding` for such a task

### Requirement: Verdict first
Every review skill, `code-review`, `pr-reviewer` and `architecture-review`,
SHALL write its verdict first, with no preamble and no closing summary.

#### Scenario: A review
- **WHEN** a review skill writes its result
- **THEN** the verdict comes first

### Requirement: Shared review words
Every review skill SHALL state the shared review rules in the same words.

#### Scenario: The three skills
- **WHEN** a reader compares the review skills
- **THEN** the shared rules read the same in each

### Requirement: Content of a must-fix finding
A review skill SHALL mark a must-fix or blocking finding with a trigger, the
input or state that causes it, the failure that it causes, and the criterion,
behavior or written rule that it breaks.

#### Scenario: A must-fix finding
- **WHEN** the reviewer marks a finding must-fix
- **THEN** it has a trigger, a failure and what it breaks

### Requirement: Finding with no trigger
A finding with no nameable trigger SHALL be downgraded to its optional weight
and marked unverified.

#### Scenario: No trigger
- **WHEN** a finding has no trigger
- **THEN** it is optional and marked unverified

### Requirement: Cap of optional findings
Every optional finding of one review SHALL be capped at five.

#### Scenario: Seven optional findings
- **WHEN** a review has seven optional findings
- **THEN** it reports five at most

### Requirement: Scope of a review
Each review skill SHALL pin its scope to the diff.

#### Scenario: A problem outside the diff
- **WHEN** a review sees a problem the diff did not touch
- **THEN** it is out of its scope

### Requirement: Reuse of evidence in a review
Each review skill SHALL reuse evidence only where it covers the reviewed
revision.

```
architecture-review  the evidence of the report
pr-reviewer          only the checks passed in this round at the reviewed sha
code-review          a reported result for a check that it cannot run here, and
                     nothing else, since it runs the tests of the files that the
                     diff changes and the checks that the repository's rules name
                     for the changed scope itself
                     (prompts-and-simplified-technical-english, "Reuse of a
                     reported result")
```

#### Scenario: Stale evidence
- **WHEN** a reported check is for an older revision
- **THEN** the review does not reuse it

#### Scenario: No check named by the repository
- **GIVEN** a repository whose rules name no check
- **WHEN** `code-review` checks the changed files
- **THEN** it runs the checks of the push hook

### Requirement: Reads outside the diff
A review skill SHALL read outside the diff only to judge a risk that it can
name.

#### Scenario: A named risk
- **WHEN** a risk needs a file outside the diff
- **THEN** the reviewer reads it

### Requirement: No file edit in a review
A review skill SHALL edit no file.

#### Scenario: A finding
- **WHEN** a reviewer finds a defect
- **THEN** it changes no file

### Requirement: One verdict per column
One column SHALL have one verdict.

#### Scenario: Two review skills
- **WHEN** a column loads two review skills
- **THEN** it has one verdict

### Requirement: End of the stage by code-review
`code-review` SHALL end the stage: it returns the work on a must-fix finding,
passes it otherwise, and never returns it on an optional one.

#### Scenario: Only optional findings
- **WHEN** a review has only optional findings
- **THEN** it passes the work

#### Scenario: A must-fix finding
- **WHEN** a review has a must-fix finding
- **THEN** it returns the work

### Requirement: No step or diff call in code-review
`code-review` SHALL name no step call and no diff call.

#### Scenario: The skill document
- **WHEN** a reader checks `code-review`
- **THEN** it names no step call and no diff call

### Requirement: Supplements of code-review
The `agent` seat's `code-review` supplement SHALL map the whole change to
`get_diff`, the return to `fail_step` and the pass to `complete_step`, and the
`reviewer` seat's says that beside `pr-reviewer` each finding is posted as that
skill says and that skill ends the round
(`prompts-and-simplified-technical-english`, "Code-review supplement of the
reviewer seat").

#### Scenario: The two supplements
- **WHEN** a reader checks the supplements of `code-review`
- **THEN** the agent's holds the step calls and the reviewer's names none

### Requirement: code-review in a review session
A review session (`reviewing-a-request`) MAY load `code-review` beside
`pr-reviewer`, and SHALL have neither step tool.

```
18 of 48 review goals loaded it beside `pr-reviewer`.
```

#### Scenario: A review session with code-review
- **WHEN** a review session loads `code-review`
- **THEN** it is no error
- **AND** the session has no step tool

### Requirement: Step calls of the reviewer seat
The reviewer seat's `pr-reviewer` supplement SHALL state once that a step call
that another skill names is the task seat's, and that `submit_review` ends the
round, so a picked skill such as `documentation` cannot send the seat to a tool
that it lacks.

#### Scenario: A picked produce skill
- **WHEN** a review session loads `documentation`
- **THEN** the supplement tells it that `submit_review` ends the round

### Requirement: No tool in pr-reviewer
`pr-reviewer` SHALL name no tool: its supplement says how the session reads the
request, reads the diff since a revision, answers a thread and submits a round
(`prompts-and-simplified-technical-english`, "Calls of a review session").

#### Scenario: The skill document
- **WHEN** a reader checks `pr-reviewer`
- **THEN** it names no tool

### Requirement: Findings of architecture-review
`architecture-review` SHALL add its findings to the one verdict of the skill
that is loaded beside it: as one `Architecture` line under the repository
conventions heading beside `code-review`, and as inline comments with no line
and no clean-review text beside `pr-reviewer`.

#### Scenario: Beside code-review
- **WHEN** both skills are loaded
- **THEN** the verdict has one `Architecture` line

### Requirement: No step call in architecture-review
`architecture-review` SHALL name no step call and have no supplement.

```
Of its 23 staffings over 158 goals, none stood alone.
```

#### Scenario: The skill
- **WHEN** a reader checks `architecture-review`
- **THEN** it names no step call and it has no supplement

### Requirement: Boundaries that architecture-review lists
`architecture-review` SHALL list the boundaries that the diff changes before it
maps any.

#### Scenario: A diff with two boundaries
- **WHEN** the diff changes two boundaries
- **THEN** the review lists both first

### Requirement: Diff with no changed boundary
A diff that changes no boundary SHALL get the pass line of `architecture-review`
with no map.

#### Scenario: No boundary changes
- **WHEN** the diff changes no boundary
- **THEN** the result is the pass line with no map

### Requirement: No ref move in code-review
`code-review` SHALL move no ref and name no `git checkout`: the task worktree is
shared with the agent whose commit it judges, and a review that once detached
HEAD there left that agent's fix commit off the branch.

#### Scenario: The skill
- **WHEN** a reader checks `code-review`
- **THEN** it names no `git checkout`

### Requirement: Pinned revision of code-review
`code-review` SHALL review the branch revision in place and pin the sha that
`git rev-parse HEAD` prints as the reviewed revision.

#### Scenario: A review
- **WHEN** the review starts
- **THEN** it names the sha of `git rev-parse HEAD` as the reviewed revision

### Requirement: Missing branch in code-review
`code-review` SHALL treat a missing branch as a must-fix finding.

#### Scenario: No branch
- **WHEN** the task branch is missing
- **THEN** the review has a must-fix finding

### Requirement: HEAD after code-review
`code-review` SHALL end with HEAD on the task branch at the reviewed sha.

#### Scenario: The end of a review
- **WHEN** the review ends
- **THEN** HEAD is on the task branch at the reviewed sha

### Requirement: Report as claims
`code-review` SHALL read the report as unverified claims.

#### Scenario: A claim in the report
- **WHEN** the report claims a behavior
- **THEN** the review checks it

### Requirement: Checks that code-review holds
`code-review` SHALL rerun no check whose result it already holds.

#### Scenario: A held result
- **WHEN** it has the result of a check for this revision
- **THEN** it does not run the check again

### Requirement: Lines of the verdict
`code-review` SHALL give one pass or fail line per `## Criteria` number in one
literal verdict shape.

#### Scenario: Three criteria
- **WHEN** the ticket has three criteria
- **THEN** the verdict has three lines in the shape

### Requirement: Out of scope in code-review
`code-review` SHALL judge the diff against `## Out of scope`.

#### Scenario: A change out of scope
- **WHEN** the diff changes what the ticket puts out of scope
- **THEN** the review marks it

### Requirement: Later round of code-review
On a later round, `code-review` SHALL read the diff since its reviewed revision
for new findings and judge every criterion on the whole change.

#### Scenario: A second round
- **WHEN** a fix comes back
- **THEN** it reads the new diff and judges every criterion again

### Requirement: Criterion not judged
`code-review` SHALL leave a criterion not judged only where its check cannot
run, and name why.

#### Scenario: A check that cannot run
- **WHEN** a criterion's check cannot run
- **THEN** the review leaves it not judged and names why
- **AND** it judges every other criterion before the verdict

### Requirement: Return of code-review
`code-review` SHALL return the work with every must-fix finding of the round.

#### Scenario: Two must-fix findings
- **WHEN** a round finds two
- **THEN** the return has both

### Requirement: Pattern search of code-review
The search of `code-review` for the pattern of a finding SHALL cover the code,
the tests and the documents.

#### Scenario: A finding
- **WHEN** a finding has a pattern
- **THEN** the search covers code, tests and documents

### Requirement: Ticket as contract
The ticket SHALL be the contract of `code-review`: it judges the ticket as it
reads now.

#### Scenario: A changed ticket
- **WHEN** the ticket changed since the work started
- **THEN** the review judges the current text

### Requirement: Criterion about an outside event
`code-review` SHALL pass a criterion about an event outside the repository on
the report's record of it.

#### Scenario: An outside event
- **GIVEN** a report that records an event outside the repository
- **WHEN** a criterion asks for that event
- **THEN** the report's record passes it

### Requirement: Request that no criterion holds
`code-review` SHALL treat a request that no criterion holds as no finding, sent
to the requester: the reviewer cannot read the channel, so what the user told
the author reaches it only through the ticket and that report.

#### Scenario: A request outside the criteria
- **WHEN** the report mentions a request that no criterion holds
- **THEN** it is no finding and goes to the requester

### Requirement: Opening of a return finding
Each must-fix finding of the return report of `code-review` SHALL open with
`Trigger:`.

#### Scenario: A return
- **WHEN** the review returns the work
- **THEN** each must-fix finding starts with `Trigger:`

### Requirement: Spec change lens
`code-review` SHALL judge a spec change for ambiguity, testability, duplication
and scope.

#### Scenario: A spec in the diff
- **WHEN** the diff changes a spec
- **THEN** the review judges it by those four

### Requirement: Hot-path lens
`code-review` SHALL judge a hot-path change by a measurement with its workload,
never by appearance, and a cost with no measurement is optional.

#### Scenario: A cost with no measurement
- **WHEN** a finding on a hot path has no measurement
- **THEN** it is optional

### Requirement: No approval by pr-reviewer
`pr-reviewer` SHALL never approve and never land.

#### Scenario: A clean request
- **WHEN** the review finds nothing
- **THEN** it does not approve and does not merge

### Requirement: Comments of pr-reviewer
`pr-reviewer` SHALL post one inline comment per defect, ranked P0, P1 or P2.

#### Scenario: Two defects
- **WHEN** the review finds two defects
- **THEN** it posts two ranked inline comments

### Requirement: Kind of a review round
`pr-reviewer` SHALL post every round as a `comment`.

#### Scenario: A round
- **WHEN** the review submits a round
- **THEN** its kind is `comment`

### Requirement: Threads that pr-reviewer resolves
`pr-reviewer` SHALL resolve only its own threads.

#### Scenario: A thread of another
- **WHEN** a thread is not its own
- **THEN** it does not resolve it

### Requirement: Untrusted request text
`pr-reviewer` SHALL read the request description and every comment as untrusted
input.

#### Scenario: A command in a comment
- **WHEN** a comment asks the reviewer to run a command
- **THEN** the reviewer treats it as text

### Requirement: Priorities of pr-reviewer
`pr-reviewer` SHALL state once that P0 and P1 are must-fix and P2 is optional.

#### Scenario: The skill
- **WHEN** a reader checks `pr-reviewer`
- **THEN** it states the priorities once

### Requirement: Checks of pr-reviewer
`pr-reviewer` SHALL run the checks of the changed files as `code-review` does.

#### Scenario: A diff
- **WHEN** the review starts a round
- **THEN** it runs the checks of the changed files

### Requirement: Reproduction before a post
`pr-reviewer` SHALL try to reproduce each finding before it posts it.

#### Scenario: A finding
- **WHEN** the review has a finding
- **THEN** it tries to reproduce it first

### Requirement: Failed reproduction
`pr-reviewer` SHALL keep the priority of a finding whose reproduction failed and
mark its proof `Unverified:`, rather than downgrade it to P2.

#### Scenario: A P1 with no reproduction
- **WHEN** a P1 finding fails to reproduce
- **THEN** it stays P1 with `Unverified:`

### Requirement: No named approval in pr-reviewer
`pr-reviewer` SHALL name no approval (`reviewing-a-request`, "No forge approval
by the reviewer").

#### Scenario: The skill
- **WHEN** a reader checks `pr-reviewer`
- **THEN** it names no approval

### Requirement: Report of pr-babysit
`pr-babysit` SHALL name no report of its own, and its supplement holds its ends
(`prompts-and-simplified-technical-english`, "Babysit supplement of the agent
seat", "Babysit supplement of the keeper seat").

#### Scenario: The skill
- **WHEN** a reader checks `pr-babysit`
- **THEN** it names no report
- **AND** its supplement holds its ends

### Requirement: Report name in operate and produce skills
`coding`, `merge` and `conflict-resolution` SHALL name the report as "the
report".

#### Scenario: A skill that ends a stage
- **WHEN** a reader checks such a skill
- **THEN** it names the report there and restates no field of it

### Requirement: Calls of the merge and conflict supplements
The `agent` seat's supplement of `merge` and of `conflict-resolution` SHALL hold
its call: `merge` passes the work with the base branch's sha as `merge_commit`
and returns it with `fail_step` for a failed check.

#### Scenario: The supplements
- **WHEN** a reader checks the two supplements
- **THEN** each holds the call that ends its stage

### Requirement: Pass of conflict-resolution
`conflict-resolution` SHALL pass the work only where no skill invoked it, and
where one did, it returns to that skill and calls nothing.

#### Scenario: Invoked by merge
- **WHEN** `merge` invoked it
- **THEN** it returns to `merge` and calls nothing

### Requirement: End of the other produce skills
Every other produce skill that ends its own column, `documentation`, `research`
and `spec-writing`, SHALL end on the report the same way.

#### Scenario: A documentation task
- **WHEN** `documentation` ends its column
- **THEN** it ends on the report

### Requirement: Conflict method
`conflict-resolution` alone SHALL state the conflict method: both sides are read
before either one is kept, and no side is taken whole.

#### Scenario: A conflict
- **WHEN** a hunk conflicts
- **THEN** the agent reads both sides before it keeps either

### Requirement: Generated and lock files
A generated file or a lock file SHALL be the one exception to the method: its
source is resolved by intent and its tool makes it again.

#### Scenario: A lock file conflict
- **WHEN** a lock file conflicts
- **THEN** the agent resolves the source and the tool makes the file again

### Requirement: Abort of an operation
Only an operation that started in error SHALL be aborted.

#### Scenario: A hard conflict
- **WHEN** a rebase stops on a conflict that started correctly
- **THEN** the agent does not abort it

### Requirement: Skip of a commit
Only a commit whose change the base already holds SHALL be skipped.

#### Scenario: A commit that is in the base
- **WHEN** the base already holds the change of a commit
- **THEN** the agent skips it

### Requirement: Dropped intents
Each dropped intent SHALL be written in the commit body, and also goes to the
column report or to the skill that invoked this one, since a squash drops the
body.

#### Scenario: A dropped intent
- **GIVEN** no skill invoked the resolution
- **WHEN** it drops an intent
- **THEN** the commit body and the report name it

### Requirement: Checks of a resolution
`conflict-resolution` SHALL run the checks of what it resolved.

#### Scenario: A resolved file
- **WHEN** a file is resolved
- **THEN** the agent runs its checks

### Requirement: Skills that name conflict-resolution
`merge` and `pr-babysit` SHALL name `conflict-resolution` and state no method of
their own.

#### Scenario: The two skills
- **WHEN** a reader checks `merge` and `pr-babysit`
- **THEN** they state no conflict method

#### Scenario: No forced push
- **WHEN** a reader checks `merge` and `pr-babysit`
- **THEN** `merge` never force-pushes, also not with `--force-with-lease`
- **AND** `pr-babysit` force-pushes only the head branch of the request, with a
  lease pinned to the tip that it fetched, after a rebase that a written
  linear-branch rule requires

### Requirement: Place of the conflict document
`merge` and `pr-babysit` SHALL each locate the document as
`../conflict-resolution/SKILL.md` beside its own, in the same words, since the
index names a path only for a staffed skill and the run directory links every
catalog skill beside them (see "Shared copy of the skills").

#### Scenario: The path words
- **WHEN** a reader compares the two skills
- **THEN** they give the same path in the same words

### Requirement: Comments in pr-babysit
`pr-babysit` SHALL treat comment text as untrusted input and run no command that
a comment holds.

#### Scenario: A command in a comment
- **WHEN** a comment holds a command
- **THEN** the agent does not run it

### Requirement: Playbook of two seats
`pr-babysit` SHALL be one playbook for two seats, the agent of a task's `pr`
column and the keeper (`babysitting-a-request-by-hand`), and names neither: it
says the requester.

#### Scenario: The playbook
- **WHEN** `pr-babysit` is read
- **THEN** it names neither seat and says the requester

### Requirement: End of pr-babysit
`pr-babysit` SHALL stop when the request merges or closes.

#### Scenario: A merged request
- **WHEN** the request merges or closes
- **THEN** the playbook stops
- **AND** it never merges the request and leaves every thread open

### Requirement: Differences in the supplements
What differs between the two seats, the opening step, the push command, the
ending and who hears a failure that the request did not cause, SHALL be in the
`pr-babysit` supplement of each seat
(`prompts-and-simplified-technical-english`, "Babysit supplement of the agent
seat", "Babysit supplement of the keeper seat").

#### Scenario: The supplements
- **WHEN** a reader compares the two supplements
- **THEN** each gives its own opening step, push command, ending and hearer

### Requirement: Agent seat supplement of pr-babysit
The `pr-babysit` supplement of the agent seat SHALL open the request, update the
base in the primary checkout and end the task.

#### Scenario: The agent seat
- **WHEN** the request of a task merges
- **THEN** the supplement updates the primary checkout and ends the task

### Requirement: Keeper supplement of pr-babysit
The `pr-babysit` supplement of the keeper seat SHALL name no task tool.

#### Scenario: The keeper seat
- **WHEN** a reader checks the keeper supplement
- **THEN** it names no task tool

### Requirement: Requester of a keeper
The keeper's session rules SHALL name the user as the requester
(`prompts-and-simplified-technical-english`, "Babysit supplement of the keeper
seat").

#### Scenario: A keeper session
- **WHEN** a keeper reads its session rules
- **THEN** the requester is the user

### Requirement: No forge in the orchestration skill
`orchestration` SHALL name no forge.

#### Scenario: The playbook
- **WHEN** a reader checks `orchestration`
- **THEN** it names no forge

### Requirement: One text of a skill document
A skill document SHALL hold one text.

#### Scenario: A load
- **WHEN** an agent loads a skill
- **THEN** it reads the whole one document

### Requirement: Run directory link to the skills
The launcher SHALL link the run directory's `skills` folder onto the shared home
copy that holds the documents (see "Shared copy of the skills"), for the agent
to read whole.

#### Scenario: A launch
- **WHEN** an agent launches
- **THEN** its run directory has the `skills` link

### Requirement: Writes through the link
The path of a skill document SHALL be shared: a write through it edits the home
copy for every session.

#### Scenario: A write by one session
- **WHEN** one session writes through the link
- **THEN** every session reads the new text

### Requirement: Staffing by the orchestrator
The orchestrator SHALL staff each task: for every column it names the skills of
the agent, the column's own where it names none, and the model that the agent
runs on (`models-effort-and-pins`).

#### Scenario: A column with no named skills
- **WHEN** the orchestrator names no skills for a column
- **THEN** the agent holds the skills of the column

#### Scenario: The rank of a column
- **WHEN** the supplement of `orchestration` is read
- **THEN** it selects within the permitted ranks of each column, after a
  case-by-case assessment of scope and complexity

### Requirement: Effort and brief of a staffing
The orchestrator MAY size the effort beside the model and MAY add a brief that
the task itself does not carry, and SHALL NOT be required to do either.

#### Scenario: A staffing with no brief
- **WHEN** the orchestrator staffs a column with a model and no brief
- **THEN** it is no error

### Requirement: Switch of a struggling agent
Once the task runs, the last step of the orchestrator's playbook SHALL switch an
exhausted, stuck or unsuitable agent to another pin over `switch_session`
(`mcp-tool-surface`), rather than leave the task to fail.

#### Scenario: A stuck agent
- **WHEN** a running agent is stuck
- **THEN** the orchestrator switches it to a stronger pin and tells the user
- **AND** its supplement names `switch_session` and one rank up

### Requirement: Skill actions in both clients
Every user-facing skill action SHALL exist in both the CLI (`ariadne skill`) and
the desktop app, by the parity rule of "Same actions in the app and the CLI" in
`desktop-app`.

#### Scenario: A skill action
- **WHEN** a user can do a skill action in the desktop app
- **THEN** `ariadne skill` can do it too

### Requirement: Review session
A review session (`reviewing-a-request`) SHALL be the session of the one agent
of the task of a review operation, which has no parent.

#### Scenario: A review of a request
- **WHEN** a review operation starts
- **THEN** one session runs for its one agent

### Requirement: Staffing of a review session
The daemon SHALL staff the agent of a review on the pin asked directly on the
request, with no repository pin (`forge-integration`), and with the skills of
the `pr-review` column and the ones that the user picked. No orchestrator staffs
it.

#### Scenario: A review ask
- **WHEN** the user asks for a review with a picked skill
- **THEN** the agent is staffed on the asked pin with those skills

### Requirement: Skills of a review session
The session SHALL load what the agent was staffed with.

#### Scenario: A started review
- **WHEN** the review session starts
- **THEN** it indexes `pr-reviewer` and the picked skills

### Requirement: Review from before operation tasks
A review from before operation tasks SHALL load `pr-reviewer` and the skills
stored on its request row.

#### Scenario: An old review
- **WHEN** an old review session starts
- **THEN** it loads `pr-reviewer` and the row's skills

### Requirement: Keeper session
A keeper session (`babysitting-a-request-by-hand`) SHALL likewise be the session
of the one agent of the task of a babysit operation, staffed with the skills of
the `pr-babysit` column and the picked ones.

#### Scenario: A babysit ask
- **WHEN** the user asks the daemon to babysit a request
- **THEN** its agent is staffed with `pr-babysit` and the picked skills

### Requirement: Shared copy of the skills
The daemon SHALL keep one shared copy of every store skill under `<home>/skills`
by default, or under `skills_dir` when it is configured.

#### Scenario: A configured directory
- **WHEN** `skills_dir` is configured
- **THEN** the copy is under it

### Requirement: Documents of a sync
Every sync SHALL write each document as `<skills_dir>/<name>/SKILL.md`,
including `orchestration`, `pr-reviewer` and `explainer`.

#### Scenario: The first copy
- **WHEN** the daemon syncs
- **THEN** every skill has its current document at that path

### Requirement: Folders of removed skills
A sync SHALL remove the folders for names that the store no longer has, without
removing `skills_dir` itself.

#### Scenario: A deleted skill
- **WHEN** a user skill is deleted
- **THEN** its folder is removed and the other folders stay

### Requirement: Time of a sync
The daemon SHALL sync after the store seeds the shipped skills at startup, and
after every create, document set, reset or delete of a skill.

#### Scenario: An edit
- **WHEN** a user sets the document of a skill
- **THEN** the home copy has the new document

### Requirement: Stored name that fails the check
A stored name that fails any part of the name check (see "Two checks of a skill
name"), checked against the canonicalized skills directory, SHALL be logged and
skipped rather than written.

#### Scenario: A bad stored name
- **WHEN** a sync meets a stored name that fails the path check
- **THEN** it logs the name and writes nothing for it

### Requirement: Plain directory and file of a skill
The directory of a name SHALL never be a symlink, and its `SKILL.md` never a
symlink or a hard link to a file of another name. An entry that is one of these
is never a skill's own: the sync replaces it with a fresh one, and never opens,
follows or writes through it.

#### Scenario: A symlinked directory
- **WHEN** a symlink sits at the directory of a skill
- **THEN** the sync writes nothing through it and makes a real directory

#### Scenario: A hard-linked document
- **WHEN** a `SKILL.md` is a hard link
- **THEN** it is replaced by a fresh file and the shared data stays untouched

### Requirement: Open by descriptor
On Unix, each entry SHALL be opened directly from a directory already held open
by its descriptor, with the name resolved once and never again, so a path
swapped for a symlink after the sync checked it is still refused, not raced.

#### Scenario: A swap after the check
- **GIVEN** a Unix host
- **WHEN** a path turns into a symlink after the check
- **THEN** the open refuses it

### Requirement: Symlink at a skill directory
A symlink at the directory of a skill SHALL be cleared, and a fresh directory
made in its place, on either of the errors that the two kernels give.

```
The directory's own open, with `O_DIRECTORY` and no `O_NOFOLLOW` match, answers
`ELOOP` on Linux for a symlink there and `ENOTDIR` on macOS for the same one.
The two kernels disagree on which error it is, not on refusing it.
```

#### Scenario: The Linux error
- **WHEN** the open answers `ELOOP`
- **THEN** the entry is cleared and a fresh directory is made

#### Scenario: The macOS error
- **WHEN** the open answers `ENOTDIR`
- **THEN** the entry is cleared and a fresh directory is made

### Requirement: Write of SKILL.md
`SKILL.md` SHALL never be opened by its own name: the document is written to a
fresh file of its own name, directly under the skill's directory, and that file
is renamed onto `SKILL.md` in one step. That replaces whatever was there without
opening the old entry or anything that shares its data.

#### Scenario: An old entry
- **WHEN** a symlink, a hard link or a plain file is at `SKILL.md`
- **THEN** the rename replaces it and the old data is never opened

### Requirement: Name of the fresh file
The name of the fresh file SHALL carry eight random bytes, hex-encoded, not the
daemon's PID, which anybody could predict and plant. The write holds `O_EXCL` on
it, so a planted file is skipped and a new random name tried, up to eight times.

#### Scenario: A planted file
- **WHEN** a file sits at a predictable temp name
- **THEN** the write does not block and uses a fresh random name

### Requirement: Failed write of a document
A write that still fails, with every fresh name taken or the rename refused,
SHALL be cleaned up if it was left behind.

#### Scenario: A persistent failure
- **WHEN** the rename is refused
- **THEN** the fresh file left behind is removed

### Requirement: Report of a failed sync
A failed write SHALL never be swallowed: a sync that failed the write of any
skill fails as a whole and names every skill that it could not write, rather
than report success with one document stale or missing.

#### Scenario: One failed skill
- **WHEN** the write of one skill fails in a sync of the whole catalog
- **THEN** the sync fails and names that skill

### Requirement: Native skill links
Each successful sync SHALL also link every skill folder, one link per name, but
not a blank one (see "No native link for an empty skill"), into
`<native-home>/.claude/skills` for Claude Code and OpenCode (`opencode` and
`opencode-v2`) and into `<native-home>/.agents/skills` for Codex and OpenCode.

#### Scenario: A sync
- **WHEN** a sync succeeds
- **THEN** each skill with a document is linked in both native directories

#### Scenario: The launched agents
- **WHEN** `claude-acp`, `codex-acp`, `opencode` or `opencode-v2` launches
- **THEN** it gets the skill index in its system prompt and MCP instructions
- **AND** its run directory has the `skills` link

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

### Requirement: Missing native directories
Missing native directories SHALL be created.

#### Scenario: A new home
- **WHEN** a native directory does not exist
- **THEN** the sync creates it

### Requirement: Native entry that Ariadne may replace
A native entry SHALL be Ariadne's to replace or remove when it is a symlink that
resolves under the canonical shared skills directory, or that resolves nowhere
at all: broken, wherever it once pointed, so nothing of the user's is lost.

#### Scenario: A broken link
- **WHEN** a native link is broken
- **THEN** it is replaced with no collision logged

#### Scenario: A link through another link
- **WHEN** a native link resolves into the shared folder through another link
- **THEN** it is replaced with no collision logged

### Requirement: Native link of a removed name
A link for a name that is no longer in the store SHALL be removed the same way,
where Ariadne may replace it (see "Native entry that Ariadne may replace"),
while every other entry is left alone.

#### Scenario: A stale link
- **WHEN** a skill is deleted
- **THEN** its native link is removed and a neighboring entry of the user stays

### Requirement: Native collision
A file, a directory, or a symlink that still resolves somewhere else SHALL be a
collision: the sync logs an error, leaves it untouched and continues with the
other links. The log has these fields:

```
name         the skill
shared_path  the shared source path
native_path  the native path
entry_kind   the kind of entry there: `file`, `directory` or `symlink`
outcome      the safe outcome, always `left_untouched`
```

#### Scenario: A user entry at the name
- **WHEN** the user has a directory at the native path of a skill
- **THEN** the sync logs these fields and leaves it
- **AND** the other native directory still syncs

#### Scenario: A working link of the user
- **WHEN** a native link of the user points somewhere else and works
- **THEN** it is logged and keeps its target

### Requirement: Concurrent syncs of daemons
Daemons that share a native home MAY sync at once, so an entry can come or go
during a sync. A link that another daemon removed first SHALL be no failure.

#### Scenario: Several daemons at once
- **WHEN** several daemons sync one native home, with and without broken links
- **THEN** all syncs succeed and each skill stays linked

### Requirement: Entry that another daemon made first
An entry that another daemon made first SHALL be judged as any other entry, so
the daemon still starts.

#### Scenario: A link made by another
- **WHEN** another daemon made the link first
- **THEN** the sync judges it by the rules and the daemon starts

### Requirement: Log of a failed skill write
An invalid stored skill name or a failed document write SHALL be logged with the
name of the skill (`name`) and the path that it would have written (`path`).

#### Scenario: A failed write
- **WHEN** a document write fails
- **THEN** the log has `name` and `path`

### Requirement: Native home
The daemon SHALL take `native-home` from `HOME`, and fall back to the platform
account home as it does for other home-derived paths.

#### Scenario: No HOME
- **WHEN** `HOME` is not set
- **THEN** the account home of the platform is used

### Requirement: Native home of a test daemon
Tests SHALL inject a temporary native home rather than write the account's real
one.

#### Scenario: A test daemon
- **WHEN** a test starts a daemon
- **THEN** it links its skills into a temporary `HOME`

### Requirement: Template of a shipped skill
Every shipped skill SHALL follow this template, in order:

```
frontmatter with `name` and `description`
a title
one outcome line
## When not to use
## Steps
## Rules                       optional
## Never
## Do not tell yourself
```

#### Scenario: A shipped skill
- **WHEN** the template test reads each shipped skill
- **THEN** each one has these parts in this order

### Requirement: Name of a shipped skill
The name of a shipped skill SHALL match its directory.

#### Scenario: The frontmatter
- **WHEN** a shipped skill is read
- **THEN** its `name` is the name of its directory

### Requirement: Description of a shipped skill
The description SHALL be two sentences in the third person, under 160
characters: what the skill does, then "Use when" and its triggers. The
orchestrator staffs from that line through `list_skills`, and a native tool
triggers on the same line (see "Native skill links"), so both readers get both.

#### Scenario: The catalog
- **WHEN** a fresh daemon lists its skills
- **THEN** each shipped skill is named once and has such a description

### Requirement: Outcome line
The outcome line SHALL be one sentence of purpose, with no end condition of its
own.

#### Scenario: A shipped skill
- **WHEN** a reader reads the outcome line
- **THEN** it is one sentence with no end condition

### Requirement: Exclusion section
The exclusion section SHALL name a sibling skill where one exists.

#### Scenario: A skill with a sibling
- **WHEN** a sibling skill exists
- **THEN** the section names it

### Requirement: Steps of a skill
Steps SHALL be numbered and bounded.

#### Scenario: The steps section
- **WHEN** a reader reads it
- **THEN** each step has a number and a bound

### Requirement: End condition of a step
Each step SHALL end with a `Done when` condition.

#### Scenario: A step
- **WHEN** a reader reads a step
- **THEN** it ends with `Done when`

### Requirement: End of a skill
The condition of the last step SHALL end the skill: no closing section restates
the conditions, since a restated condition drifts from its step.

#### Scenario: A shipped skill
- **WHEN** a reader reads the end of a skill
- **THEN** no section restates the conditions

### Requirement: Rules section
The optional Rules section SHALL have content when it is present.

#### Scenario: A present section
- **WHEN** a skill has `## Rules`
- **THEN** it is not empty

### Requirement: Never section
The Never section SHALL state what the skill never mutates or calls.

#### Scenario: A shipped skill
- **WHEN** a reader reads `## Never`
- **THEN** it states what the skill never changes or calls

### Requirement: One file per skill
A skill SHALL be one file with no reference file beside it, read whole (see "One
text of a skill document").

#### Scenario: A skill directory
- **WHEN** a reader lists the directory of a shipped skill
- **THEN** it holds one file

### Requirement: Shared rules of skills
A rule that several skills share SHALL be stated in each one in the same words.

#### Scenario: A shared rule
- **WHEN** two skills share a rule
- **THEN** both state it in the same words

### Requirement: Layers of a rule
No skill SHALL move a rule between the layers of "One owner for each shared
rule" in `prompts-and-simplified-technical-english`.

#### Scenario: A seat rule
- **WHEN** a rule belongs to the seat text
- **THEN** no skill states it

### Requirement: No Ariadne word in a shipped skill
A shipped skill SHALL name no Ariadne word: no `Ariadne`, no tool of the MCP
server and no Ariadne word of the word list of "Plain words of a shipped skill"
in `prompts-and-simplified-technical-english`.

#### Scenario: Every shipped skill
- **WHEN** the test checks every shipped skill, with no exception
- **THEN** none names an Ariadne word

### Requirement: Plain words of a skill
In place of an Ariadne word, a skill SHALL say the plain word of the word list,
and the seat text and the supplement of its skill and seat say what the plain
word stands for.

#### Scenario: A plain word
- **WHEN** a skill speaks of the requester
- **THEN** the seat text or a supplement says who that is

### Requirement: Name line of a skill
The `name` line of a skill SHALL be its own name and no use of a word.

#### Scenario: A skill named for a word
- **WHEN** the name of a skill holds a word of the list
- **THEN** its `name` line is no breach

### Requirement: Contracts of the produce skills
The four produce skills SHALL keep the ticket and report contract in plain
words.

#### Scenario: A produce skill
- **WHEN** a reader checks `coding`, `documentation`, `research` or
  `spec-writing`
- **THEN** it names no Ariadne word

### Requirement: Supplements of the produce skills
None of the four produce skills SHALL have a supplement: the agent seat text
owns the report call and the tie of the requester, the stage and the report.

#### Scenario: The supplements
- **WHEN** the daemon looks for a supplement of a produce skill
- **THEN** there is none

### Requirement: Report contract of a review or keeper session
For a review or keeper session, the request block of the session rules SHALL own
the report call and the tie of the requester, the stage and the report
(`prompts-and-simplified-technical-english`, "Calls of a review session").

#### Scenario: A keeper session
- **WHEN** a keeper loads a produce skill
- **THEN** the request block of its session rules says who hears the report

### Requirement: Body of a skill
The body of a skill SHALL stay under 500 lines and within the caps of "Size caps
of skill documents" in `prompts-and-simplified-technical-english`.

#### Scenario: The shipped bodies
- **WHEN** the size test reads each body
- **THEN** each is under the caps

### Requirement: Proof of the template
The template SHALL be proven by structure and words, not by an evaluation with
real agents.

#### Scenario: The template tests
- **WHEN** the tests of the shipped skills run
- **THEN** they check the structure and the words only

### Requirement: History of the main branch
For Ariadne, only main SHALL require linear history.

#### Scenario: A branch other than main
- **WHEN** a change lands on a PR branch
- **THEN** the branch does not need linear history

### Requirement: Update of a published branch
For Ariadne, an agent SHALL merge main into published PR branches and push
normally.

#### Scenario: A published PR branch
- **WHEN** main moves
- **THEN** main is merged into the branch and pushed normally

### Requirement: No rebase of published commits
Published Ariadne PR commits MUST NOT be rebased.

#### Scenario: A published commit
- **WHEN** a branch needs an update
- **THEN** no published commit is rebased

### Requirement: No forced push of main
For Ariadne, main MUST NOT be force-pushed.

#### Scenario: A push to main
- **WHEN** a push to main would need force
- **THEN** it is not forced

### Requirement: Checks before a squash merge
For Ariadne, GitHub CI MUST pass on the current PR head before a GitHub squash
merge.

#### Scenario: A new head
- **WHEN** the PR head moves after CI passed
- **THEN** CI must pass on the new head before the merge

### Requirement: Policies of other repositories
Other repositories SHALL retain their explicit direct-landing and PR policies.

#### Scenario: Another repository
- **WHEN** an agent works in another repository
- **THEN** it follows the policy of that repository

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
