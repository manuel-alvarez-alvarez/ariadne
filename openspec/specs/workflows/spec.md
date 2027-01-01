# Workflows Specification

## Purpose

A workflow is a linear kanban of columns. Every goal runs on one: the goal
snapshots the columns, every task is staffed one agent per column that has no
`session:` key, and a task walks the columns on one branch in one worktree until
the last column's gate lets it finish. This spec is the whole account of that
engine: the document that defines a workflow, the catalog that Ariadne ships,
the routes over it, the staffing, the step moves, the gates, the prompts, the
pull request column, and the schema that replaced the fixed
author/reviewer/landing pipeline.

In scope:

- the syntax of the workflow document
- the catalog rules that it follows (`skills-and-staffed-agents`, "Home of a
  shipped document", "Seeding by name", "Built-in that the catalog no longer
  holds", "Reset of a shipped skill", "Delete of a skill in use")
- the `merge` skill
- the daemon routes over the catalog
- goal snapshots, column staffing, step moves and their gates
- the shared worktree, prompt delivery and retries
- the `pr` column
- the schema that replaced the fixed pipeline

Out of scope:

- the transition table that the step moves sit inside
  (`goal-and-task-lifecycle`)
- the orchestrator that writes and staffs the tasks (`planning-a-goal`)
- the channel that the agents talk on (`posts-to-a-session`)
- what the forge holds of a request (`pull-requests`)
- the CLI (`command-line-interface`) and the desktop (`desktop-app`)

## Requirements

### Requirement: First line of a workflow document
The first non-blank line SHALL be `workflow <name>`.

```
workflow develop-review-merge
  develop[Develop]
    Build the task on its branch and commit it.
    skills: coding
    ranks: fast, balanced, frontier, flagship
    gate: committed
  review[Review]
    Judge the change against the task and the repository rules.
    skills: code-review
    ranks: balanced, frontier, flagship
  merge[Merge]
    Land the task on the base branch.
    skills: merge
    session: develop
    gate: merged
```

#### Scenario: A shipped document
- **WHEN** the daemon reads each of the two shipped documents
- **THEN** it accepts them

#### Scenario: No workflow line
- **WHEN** a document has no `workflow` line
- **THEN** it is refused and the refusal names its line

### Requirement: Name of a workflow
The name of a workflow SHALL be kebab-case.

#### Scenario: A name with capitals
- **WHEN** a document has the line `workflow Develop Review`
- **THEN** it is refused

### Requirement: Column line
A column line SHALL be `<id>[<Title>]`.

#### Scenario: A column
- **WHEN** a document has the line `develop[Develop]`
- **THEN** the workflow has a column with the id `develop` and the title
  `Develop`

### Requirement: Characters of a column id
A column id SHALL be kebab-case.

#### Scenario: An id with a space
- **WHEN** a column line has the id `code review`
- **THEN** the document is refused

### Requirement: Unique column id
Column ids SHALL be unique in one document.

#### Scenario: A repeated id
- **WHEN** a document has two columns with the id `develop`
- **THEN** it is refused and the refusal names the line

### Requirement: Lines of a column
Every non-blank line after a column line and before the next column line SHALL
belong to that column.

#### Scenario: A body of a column
- **WHEN** a document has lines between two column lines
- **THEN** those lines belong to the first of the two columns

### Requirement: Skills line
A body line `skills: a, b` SHALL name the skills of the column, comma-separated.

#### Scenario: Two skills
- **WHEN** a column has the line `skills: coding, documentation`
- **THEN** the column names the two skills

### Requirement: Ranks line
A body line `ranks: a, b` SHALL name the capability band of the column: one or
more of `fast`, `balanced`, `frontier`, `flagship` and `local`, comma-separated,
unordered and each at most once. A column that lists more than one lets planning
staff it on any rank that it named.

#### Scenario: Another order
- **WHEN** two documents list the same ranks in different orders
- **THEN** they define the same capability band

### Requirement: Refused ranks line
`ranks:` with no word, or with a word that repeats another in the same list or
that names no rank, SHALL be refused, and the refusal names the line.

#### Scenario: A blank list
- **WHEN** a column has the line `ranks:`
- **THEN** the document is refused naming that line

#### Scenario: A duplicate rank
- **WHEN** a `ranks:` list has one rank two times
- **THEN** the document is refused naming that line

#### Scenario: An unknown rank
- **WHEN** a `ranks:` list has a word that names no rank
- **THEN** the document is refused naming that line

### Requirement: Session line
`session: <column id>` SHALL name the earlier column whose session this column
runs in (see "Column with a session key").

#### Scenario: An earlier column
- **WHEN** a column has a `session:` line that names a column above it
- **THEN** the column runs in the session of that column

### Requirement: Column that a session line can name
The id of a `session:` line MUST name a column above this one, and that column
MUST have no `session:` key of its own.

#### Scenario: No earlier column
- **WHEN** a `session:` value names no earlier column
- **THEN** the document is refused naming the line

#### Scenario: A column with a session
- **WHEN** a `session:` value names a column that has a `session:` key
- **THEN** the document is refused naming the line

### Requirement: Ranks with a session
A column with `session:` SHALL have no `ranks:`, in either order, and a breach
is refused naming the line of the second key.

#### Scenario: Both keys
- **WHEN** one column has `ranks:` and `session:`
- **THEN** the document is refused naming the line of the second key

#### Scenario: Ranks after session
- **WHEN** a column has `session:` and then `ranks:`
- **THEN** the refusal names the line of `ranks:`

### Requirement: Gate line
`gate: <word>` SHALL name one of `committed`, `pushed`, `merged` and
`request-merged`.

#### Scenario: An unknown gate
- **WHEN** a column has the line `gate: approved`
- **THEN** the document is refused and the refusal names that line

### Requirement: Keys of a column
Each key SHALL appear at most once per column.

#### Scenario: A repeated key
- **WHEN** a column has two `skills:` lines
- **THEN** the document is refused and the refusal names the line

#### Scenario: A repeated session key
- **WHEN** a column has two `session:` lines
- **THEN** the document is refused and the refusal names the line

### Requirement: Description lines
Every other body line SHALL be a description line, and the description joins its
lines with one space.

#### Scenario: Two description lines
- **WHEN** a column has two body lines with no key
- **THEN** the description is the two lines joined with one space

### Requirement: Optional parts of a column
Skills, ranks, session, gate and description SHALL all be optional.

#### Scenario: A column with a title alone
- **WHEN** a column has no body line
- **THEN** the document is accepted

### Requirement: The singular rank key
`rank:` (singular) SHALL NOT be read as a compatibility alias for `ranks:`, and
it falls through to a description line instead.

#### Scenario: A rank line
- **WHEN** a column has the line `rank: fast`
- **THEN** the column has no rank from it
- **AND** the line is part of the description

### Requirement: Content of a column description
A column's description SHALL name what its agent does, in one line. It SHALL NOT
repeat what its skill says, which is the skill document's to say.

#### Scenario: A shipped column
- **WHEN** a user reads the description of a shipped column
- **THEN** it names in one line what the agent does

### Requirement: Blank lines
Blank lines SHALL be ignored.

#### Scenario: A document with blank lines
- **WHEN** a document has blank lines between its lines
- **THEN** it reads as the same document without them

### Requirement: Indentation
Indentation SHALL be ignored.

#### Scenario: A document with no indentation
- **WHEN** a document has no indentation
- **THEN** it reads as the same document with indentation

### Requirement: At least one column
A document SHALL have at least one column.

#### Scenario: No column
- **WHEN** a document has only its `workflow` line
- **THEN** it is refused naming a line

### Requirement: Refusal of a document
A document that breaks a rule SHALL be refused with the line number and one
sentence.

#### Scenario: A broken rule
- **WHEN** a document breaks a syntax rule
- **THEN** the refusal has the line number and one sentence

### Requirement: Parsed workflow
The parse of a document SHALL give a workflow with these values:

```
name    the name of the workflow
steps   each with its id, title, description, skills, capability band
        `ranks` (empty where the document named none), an optional session
        (the id of the earlier column it runs in) and an optional gate
```

#### Scenario: A parsed document
- **WHEN** the daemon parses a shipped document
- **THEN** it gets the name and one step for each column with these values

### Requirement: Spelling of the request gate
The document SHALL spell the fourth gate word with a hyphen, `request-merged`,
like every other kebab-case word in it, and the wire SHALL spell the same gate
`request_merged`, like every other wire enum (`models-effort-and-pins`).

#### Scenario: One gate in two places
- **WHEN** a column has `gate: request-merged`
- **THEN** the wire gives its gate as `request_merged`

### Requirement: Storage of a workflow
A workflow SHALL be stored the way a skill is (`skills-and-staffed-agents`,
"Home of a shipped document", "Seeding by name", "Built-in that the catalog no
longer holds", "Reset of a shipped skill"): a `NULL` document while it runs on
the text that Ariadne ships.

#### Scenario: A shipped workflow
- **WHEN** nobody wrote over a shipped workflow
- **THEN** the store holds no document for it
- **AND** it runs on the shipped text

### Requirement: Seeding of the workflows
Every open of the database SHALL seed the shipped workflows by name.

#### Scenario: A fresh database
- **WHEN** a fresh database is opened
- **THEN** it holds both shipped workflows on their shipped text

#### Scenario: A reopen
- **GIVEN** a database that holds the workflows
- **WHEN** it is opened again
- **THEN** no workflow row is seeded again

### Requirement: Adoption of a user workflow
The open SHALL adopt a user workflow under a name that the catalog gains.

#### Scenario: A new shipped name
- **GIVEN** a user workflow with a name that the catalog now ships
- **WHEN** the database is opened
- **THEN** that workflow becomes the built-in of the name

### Requirement: Pruning of a dropped built-in
The open SHALL prune a built-in that the catalog drops and that holds nothing of
anybody's.

#### Scenario: A dropped built-in
- **GIVEN** a built-in with no user text that the catalog no longer ships
- **WHEN** the database is opened
- **THEN** it is gone

### Requirement: The develop-review-merge workflow
Ariadne SHALL ship `develop-review-merge` with these columns:

```
develop  ranks fast, balanced, frontier, flagship   gate committed
review   ranks balanced, frontier, flagship         no gate
merge    session develop, no ranks, skill merge     gate merged
```

#### Scenario: The shipped columns
- **WHEN** a fresh daemon lists its workflows
- **THEN** `develop-review-merge` parses, stages shipped skills and has these
  rank bands

### Requirement: The develop-review-pr workflow
Ariadne SHALL ship `develop-review-pr` with these columns:

```
develop           the same band and gate as in develop-review-merge
review            the same band and gate as in develop-review-merge
pr[Pull request]  session develop, no ranks, skill pr-babysit
                  gate request-merged
```

#### Scenario: The shipped columns
- **WHEN** a fresh daemon lists its workflows
- **THEN** `develop-review-pr` parses, stages shipped skills and has these rank
  bands

### Requirement: Last column of a shipped workflow
The last column of each shipped workflow SHALL run in the develop session (see
"Column with a session key"), so a task of either has two agents and two
sessions, `develop` and `review`.

#### Scenario: A task of a shipped workflow
- **WHEN** a task of either shipped workflow walks all its columns
- **THEN** it has two agents and two sessions

### Requirement: Landing by the develop session
The develop session SHALL land the task in `merge`.

#### Scenario: The merge column
- **WHEN** a task of `develop-review-merge` enters `merge`
- **THEN** the develop session lands it

### Requirement: Request kept by the develop session
The develop session SHALL keep the request in `pr` until it merges or closes.

#### Scenario: The pr column
- **WHEN** a task of `develop-review-pr` enters `pr`
- **THEN** the develop session keeps the request

### Requirement: Return to develop
A return from `review` to `develop` SHALL continue the develop session.

#### Scenario: Changes asked
- **WHEN** the review column returns a task
- **THEN** the same develop session continues

### Requirement: Skills of the shipped develop agent
The develop agent SHALL hold `coding` then `merge` (or `pr-babysit`).

#### Scenario: The develop agent of a merge workflow
- **GIVEN** a staffing that names no skills
- **WHEN** a task of `develop-review-merge` is staffed
- **THEN** its develop agent holds `coding` then `merge`

### Requirement: Default workflow of a repository
`develop-review-merge` SHALL be the default of every repository that names none,
so the `default_workflow` of a repository is never null.

#### Scenario: A repository with no default
- **WHEN** a user adds a repository with no default workflow
- **THEN** its default is `develop-review-merge`

### Requirement: No other shipped workflow
Ariadne SHALL ship no other workflow.

#### Scenario: The catalog of a fresh daemon
- **WHEN** a fresh daemon lists its workflows
- **THEN** it lists `develop-review-merge` and `develop-review-pr` only

### Requirement: Choice of a model by the orchestrator
The orchestrator SHALL assess each task case by case, choose the smallest
capable eligible model, and choose a more powerful eligible model only where the
demands of the task justify it.

#### Scenario: A small task
- **GIVEN** a task that a small model can do
- **WHEN** the orchestrator staffs it
- **THEN** it chooses the smallest capable eligible model

### Requirement: Syntax check of a save
A save, a create or a document write, SHALL parse the document and refuse one
that breaks a syntax rule, naming the line.

#### Scenario: A broken document
- **WHEN** a user saves a document that breaks a syntax rule
- **THEN** the save is refused and names the line

### Requirement: Name line of a saved document
A save SHALL refuse a document whose `workflow <name>` line does not equal the
name of the row.

#### Scenario: A wrong name
- **WHEN** a user writes a document with another name over a workflow
- **THEN** the save is refused

### Requirement: Skills that a column can name
A save SHALL refuse a document whose `skills` name a skill that no row answers
to, or the skill of the orchestrator (`orchestration`), of a reviewer pull
request session (`pr-reviewer`) or of an explainer (`explainer`): none of them
staffs a task agent, which is what a workflow column does.

#### Scenario: An unknown skill
- **WHEN** a save names a skill that does not exist
- **THEN** it is refused and names the skill

#### Scenario: A skill of another seat
- **WHEN** a save names `orchestration` or `pr-reviewer`
- **THEN** it is refused and names the skill

### Requirement: The pr-babysit skill in a column
A save SHALL allow `pr-babysit` in a column: the `pr` column of
`develop-review-pr` stages it.

#### Scenario: A column with pr-babysit
- **WHEN** a save names `pr-babysit` in a column
- **THEN** the save succeeds

#### Scenario: The words of the skill
- **WHEN** the `pr-babysit` skill is read
- **THEN** it names no Ariadne word
- **AND** the `pr-babysit` supplement of the agent seat and of the keeper seat
  owns each rule that the skill gave up

### Requirement: The shipped merge skill
The `merge` skill SHALL be shipped alongside the two workflows.

#### Scenario: The skill catalog
- **WHEN** a fresh daemon lists its skills
- **THEN** `merge` is there, named once and describing itself

### Requirement: Work of the merge agent
The agent of the `merge` skill SHALL land the reviewed task or return it.

#### Scenario: A reviewed task
- **WHEN** the merge agent gets a reviewed task
- **THEN** it lands the task or returns it

### Requirement: Files of the merge agent
The merge agent SHALL fix no code: it never changes a file of the task, except
to resolve a conflict in its step 2.

#### Scenario: A failed check
- **WHEN** a check fails on a file of the task
- **THEN** the merge agent changes no file of the task and returns it

### Requirement: Commits of the merge agent
The merge agent SHALL commit nothing but the merge of its step 2 and the squash.

#### Scenario: A landing
- **WHEN** the merge agent lands a task
- **THEN** its only commits are the merge of step 2 and the squash

### Requirement: Fetch before a landing
The merge agent SHALL first fetch the base where a remote exists and has it (see
"Landing on a base that the remote lacks").

#### Scenario: A repository with a remote
- **GIVEN** a remote that has the base
- **WHEN** a landing starts
- **THEN** the agent fetches the base

### Requirement: Update of a branch before the squash
The merge agent SHALL read the history rules of the repository and test with
`git ls-remote --heads` whether the branch is published. It then merges the
upstream into a published branch and rebases an unpublished one onto it.

#### Scenario: A published branch
- **WHEN** the branch is published
- **THEN** the agent merges the upstream into it

#### Scenario: An unpublished branch
- **WHEN** the branch is not published
- **THEN** the agent rebases it onto the upstream

### Requirement: Conflict in the update
A rebase or merge that stops on a conflict SHALL go to `conflict-resolution`,
which alone states the conflict method. The skill locates its document as
`../conflict-resolution/SKILL.md` beside its own, since the index of the
briefing names a path only for a staffed skill.

#### Scenario: A conflict
- **WHEN** the update of step 2 stops on a conflict
- **THEN** the agent follows the `conflict-resolution` document

### Requirement: Squash of the landing
The merge agent SHALL note the head revision and then squash onto the merge base
with this message: a subject in the repository's commit convention, a body of up
to three sentences and no other line.

```
The squash goes onto the merge base rather than onto the name of the base branch
or of the upstream, since the base can move while the push runs.
```

#### Scenario: A landing while the base moves
- **WHEN** the base branch gets a commit during a landing
- **THEN** the squash does not undo that commit

### Requirement: Restore after a failed squash commit
Where the squash commit fails, the merge agent SHALL restore the noted revision
with `git reset --soft`, and apply the failure rules for a hook failure where a
hook failed.

#### Scenario: A hook refuses the squash
- **WHEN** a hook refuses the squash commit
- **THEN** the agent restores the noted revision
- **AND** it applies the failure rules for a hook failure

### Requirement: Failed squash commit with another cause
The merge agent SHALL return a commit failure other than a hook failure, with
the cause.

#### Scenario: A commit failure that is no hook
- **WHEN** the squash commit fails for another cause
- **THEN** the agent returns the task with the cause

### Requirement: No hard reset
The merge agent SHALL never run `git reset --hard`.

#### Scenario: A failed squash
- **WHEN** the squash commit fails
- **THEN** the agent does not run `git reset --hard`

### Requirement: Check of the landed files
The merge agent SHALL check `git diff --stat` of the squash.

#### Scenario: A squash
- **WHEN** the agent made the squash
- **THEN** it checks the listed files before the push

### Requirement: Push of the landing
The merge agent SHALL push `HEAD:<base>` where a remote exists.

#### Scenario: A repository with a remote
- **WHEN** the squash is checked
- **THEN** the agent pushes `HEAD:<base>`

### Requirement: One push at a time
The merge agent SHALL run one push at a time. A shell that returns before the
hook ends is a push that still runs: the agent waits for it and never starts it
again.

#### Scenario: A shell that returns early
- **GIVEN** a push whose hook still runs after the shell returns
- **WHEN** the agent sees the shell return
- **THEN** it waits for the push and starts no other one

### Requirement: Fast-forward of the primary checkout
The merge agent SHALL then fast-forward the base branch in the primary checkout:
the `Repo:` path of the briefing, which the skill calls the primary checkout of
the repository.

#### Scenario: A landed task
- **WHEN** the push succeeded
- **THEN** the base branch of the primary checkout is fast-forwarded

### Requirement: Report of a landing
The merge agent SHALL pass the work with the report and the full sha of the base
branch, read with `git rev-parse`, as the merge commit.

#### Scenario: A finished landing
- **WHEN** the landing succeeded
- **THEN** the agent passes the work with the full sha of the base branch

### Requirement: No Ariadne word in the merge skill
The `merge` skill SHALL name no Ariadne word.

#### Scenario: The skill document
- **WHEN** a reader checks the `merge` skill
- **THEN** it names no Ariadne word

### Requirement: Step calls of the merge supplement
The `merge` supplement of the `agent` seat SHALL own the step calls:
`complete_step` with the full sha as `merge_commit`, and `fail_step` as "Failed
check on a file of the task" says.

#### Scenario: The supplement
- **WHEN** a reader checks the `merge` supplement of the `agent` seat
- **THEN** it holds the two step calls that the skill does not

### Requirement: Checks of a landing
The repository's hooks SHALL run the suite at the push of the landing, and the
merge agent runs no check that the push hook runs, except the checks that
`conflict-resolution` runs on a conflict in step 2.

#### Scenario: A repository with a push hook
- **GIVEN** a repository with a remote
- **WHEN** the agent lands with no conflict
- **THEN** it runs no check of the push hook itself

### Requirement: Checks with no remote
With no remote, the merge agent SHALL run the checks that the repository names
for a landing.

#### Scenario: No remote
- **WHEN** the repository has no remote
- **THEN** the agent runs the named checks for a landing

### Requirement: Order of the failure rules
A failure of a landing SHALL have one owner: the rules of the skill for it are
read in order, and the first that fits applies.

#### Scenario: A failure that fits two rules
- **WHEN** a failure fits more than one rule
- **THEN** the first rule that fits applies

### Requirement: Failed check on a file of the task
A failed check that names a file of the task SHALL go back to the previous
column through `fail_step` with the output of the check. A hook that fails is a
failed check, never a moved base.

#### Scenario: A hook names a file of the task
- **WHEN** the push hook fails on a file of the task
- **THEN** the task goes back with the output of the check

### Requirement: Failed check on no file of the task
A failed check that names no file of the task SHALL go to the requester, the
orchestrator, through `post_to_session`, and nothing lands.

#### Scenario: A failure in other files
- **WHEN** a check fails and names no file of the task
- **THEN** the agent posts it to the orchestrator
- **AND** nothing lands

### Requirement: Base that moved
Where no failed check applies, the base has moved, and the agent SHALL start
again from the fetch. The signs are a push rejected as not a fast-forward, a
`git diff --stat` that lists a file the task did not touch, or a fast-forward
that fails.

#### Scenario: A rejected push
- **WHEN** a push is rejected as not a fast-forward
- **THEN** the agent starts again from the fetch

### Requirement: No forced push by the merge agent
The merge agent SHALL never force-push any branch or remote, including with
`--force-with-lease`.

#### Scenario: A rejected push
- **WHEN** the remote rejects a push
- **THEN** the agent does not force the push

### Requirement: No skill merges a request
No skill SHALL merge a request. A human merges it, or GitHub does when
auto-merge is on (`pull-requests`, "Auto-merge request").

#### Scenario: The shipped skills
- **WHEN** a reader checks the shipped skills
- **THEN** none of them merges a request

### Requirement: Text rules of the merge skill
The `merge` skill SHALL obey the STE rules
(`prompts-and-simplified-technical-english`, "Simplified Technical English of
shipped texts") and the size caps (`prompts-and-simplified-technical-english`,
"Size caps of skill documents") and the tests of the shipped skills, the same as
every other skill in the catalog.

#### Scenario: The shipped skill tests
- **WHEN** the tests of the shipped skills run
- **THEN** `merge` is in STE and within its cap

### Requirement: Workflow routes
The daemon SHALL expose the catalog at `/v1/workflows`, mirroring the skill
routes (`skills-and-staffed-agents`) and their error codes.

#### Scenario: A round trip
- **WHEN** a client uses every route of the catalog that has a skill counterpart
- **THEN** each one answers as that skill route does

#### Scenario: The OpenAPI document
- **WHEN** a client reads the OpenAPI document
- **THEN** it has both step routes, their responses and every workflow field
- **AND** `WorkflowStepDto.ranks` is an array of `ModelRank`, and there is no
  `rank` field
- **AND** it has nothing of a landing, an author, a reviewer or a pick

### Requirement: List route
`GET /v1/workflows` SHALL list every workflow, shipped and written.

#### Scenario: A list
- **GIVEN** a workflow of the user's own
- **WHEN** a client sends `GET /v1/workflows`
- **THEN** the list has it and the shipped ones

### Requirement: Create route
`POST /v1/workflows` SHALL create a workflow of the user's own, with 201, or 409
on a taken name or an invalid document.

#### Scenario: A new workflow
- **WHEN** a client creates a workflow with a free name
- **THEN** the daemon answers 201

#### Scenario: A taken name
- **WHEN** a client creates a workflow with a taken name
- **THEN** the daemon answers 409

### Requirement: Read route
`GET /v1/workflows/{name}` SHALL answer 404 `workflow_not_found` for a workflow
that does not exist.

#### Scenario: A missing workflow
- **WHEN** a client reads a name that no workflow has
- **THEN** the daemon answers 404 `workflow_not_found`

### Requirement: Write route
`PUT /v1/workflows/{name}` SHALL write a new document over the workflow's, or
answer 404 or 409.

#### Scenario: A new document
- **WHEN** a client writes a good document over a workflow
- **THEN** the workflow has that document

### Requirement: Reset route
`POST /v1/workflows/{name}/reset` SHALL put a built-in back on its shipped text,
and answer 409 on a workflow of the user's own. A built-in is reset rather than
deleted.

#### Scenario: A reset built-in
- **GIVEN** a built-in with a user override
- **WHEN** a client resets it
- **THEN** the override is gone

#### Scenario: A user workflow
- **WHEN** a client resets a workflow of the user's own
- **THEN** the daemon answers 409

### Requirement: Delete route
`DELETE /v1/workflows/{name}` SHALL answer 204 for a workflow of the user's own,
which is deleted rather than reset, and 409 on a built-in.

#### Scenario: A user workflow
- **WHEN** a client deletes a free workflow of the user's own
- **THEN** the daemon answers 204

#### Scenario: A built-in
- **WHEN** a client deletes a built-in
- **THEN** the daemon answers 409

### Requirement: Delete of a workflow in use
`DELETE /v1/workflows/{name}` SHALL answer 409 `workflow_in_use` on a workflow
that a repository names, or that a goal names while that goal is not yet
`completed` or `cancelled`. A workflow that only terminal goals name is free to
delete: nothing more will ever staff a task from their snapshots.

#### Scenario: A repository names it
- **WHEN** a client deletes a workflow that a repository names, whatever the
  status of the goals
- **THEN** the daemon answers 409 `workflow_in_use`

#### Scenario: A goal ends
- **GIVEN** a workflow of the user's own that no repository names and only one
  goal names
- **WHEN** that goal ends
- **THEN** a client can delete the workflow

### Requirement: Parse route
`POST /v1/workflows/parse` SHALL parse a document without saving it anywhere:
200 with its name and steps, or 400 `workflow_invalid` with `details.line` and
the message.

#### Scenario: A good document
- **WHEN** a client sends a good document
- **THEN** the daemon answers 200 with its name and steps

#### Scenario: A bad document
- **WHEN** a client sends a bad document
- **THEN** the daemon answers 400 `workflow_invalid` with the line

#### Scenario: A bad session key
- **WHEN** a client sends a document with a bad `session:` key
- **THEN** the refusal names its line

### Requirement: Document of a workflow
`WorkflowDto.document` SHALL be the effective text: the override, or the shipped
one.

#### Scenario: A shipped workflow
- **WHEN** a client reads a workflow with no override
- **THEN** `document` is the shipped text

### Requirement: Events of a workflow write
Every write SHALL publish a fat domain event, `workflow_created`,
`workflow_updated` or `workflow_deleted`, on `/v1/events/stream`, carrying the
whole `WorkflowDto` the way a skill event does.

#### Scenario: One write
- **WHEN** a client creates, writes or deletes a workflow
- **THEN** the daemon emits one fat event for that write

### Requirement: Preview of the desktop editor
The desktop's workflow editor and its New workflow dialog SHALL write a draft
against the `parse` route for their live preview and their error marks. The UI
rules for both are in `desktop-app`, not here.

#### Scenario: A draft in the editor
- **WHEN** the user types a draft in the editor or the New workflow dialog
- **THEN** the preview and the error marks come from `POST /v1/workflows/parse`

### Requirement: Workflow of a goal
A goal SHALL take its named workflow, else the default of its repository, which
is `develop-review-merge` where none was set.

#### Scenario: A goal with no workflow
- **GIVEN** a repository with a default workflow
- **WHEN** a goal is created with no workflow
- **THEN** it takes the default of its repository

### Requirement: Snapshot of the columns
The creation of a goal SHALL copy each column into the goal's own columns in
order: id, title, description, skills, ranks and gate, with every listed rank
whole.

#### Scenario: A new goal
- **WHEN** a goal is created
- **THEN** it has one column of its own for each column of the workflow, with
  these values

#### Scenario: A session key
- **WHEN** a goal is created on a workflow with a `session:` key
- **THEN** the snapshot has the key

### Requirement: Catalog edits after a snapshot
A later edit of the catalog SHALL affect later goals only.

#### Scenario: An edit after the creation
- **GIVEN** a goal on a workflow
- **WHEN** the workflow is edited
- **THEN** the columns of the goal do not change

### Requirement: Snapshot in the goal DTO
`GoalDto.workflow` and `GoalDto.steps` SHALL carry the snapshot.

#### Scenario: A goal read
- **WHEN** a client reads a goal
- **THEN** it has the workflow name and the snapshot of its columns

### Requirement: Default in the repository DTO
`RepositoryDto.default_workflow` SHALL carry the default of the repository.

#### Scenario: A repository read
- **WHEN** a client reads a repository
- **THEN** it has its `default_workflow`

### Requirement: Change of a repository default
A change of a repository's default SHALL change no existing goal.

#### Scenario: A new default
- **GIVEN** a goal that took the default of a repository
- **WHEN** the default changes
- **THEN** the goal keeps its workflow

### Requirement: One agent for each column
A task SHALL be staffed one `agent` per column that has no `session:` key (see
"No agent for a session column"), each with its own model, effort, skills and
brief (`AgentAssignment { step, skills, model, effort, brief }` in
`CreateTaskRequest.agents` and `UpdateTaskRequest.agents`).

#### Scenario: A staffed task
- **GIVEN** a workflow with `develop` and `review` columns and no `session:` key
- **WHEN** a task is created on it
- **THEN** it has one agent for each, with its own model, effort, skills and
  brief

### Requirement: Agent on an unknown or doubled column
An agent that names a column that the goal's workflow has none of, or a column
staffed twice, SHALL be refused by name.

#### Scenario: An unknown column
- **WHEN** a staffing names a column that the workflow does not have
- **THEN** it is refused and names the column

#### Scenario: A column staffed twice
- **WHEN** a staffing names one column two times
- **THEN** it is refused and names the column

### Requirement: Inherited skills
Empty skills of an agent SHALL inherit the skills of its column.

#### Scenario: No skills
- **WHEN** a staffing gives an agent no skills
- **THEN** the agent has the skills of the column

### Requirement: Skills that a step agent can load
A step agent SHALL be able to load `pr-babysit`, and `orchestration`,
`pr-reviewer` and `explainer` are refused (`skills-and-staffed-agents`, "Refused
skills of a task agent").

#### Scenario: A refused skill
- **WHEN** a staffing names `orchestration` for a column agent
- **THEN** it is refused

### Requirement: Task of a goal in planning
A goal in `planning` SHALL take no task (`planning-a-goal`, "No task on a goal
in planning"). A column that nobody staffs is a problem of its plan document
(`plan-documents`).

#### Scenario: A create in planning
- **WHEN** a client creates a task on a goal in `planning`
- **THEN** it is refused

#### Scenario: A plan with an unstaffed column
- **WHEN** a plan document has a task with a column that nobody staffs
- **THEN** the column is a problem of the document

### Requirement: Earlier task with unstaffed columns
A task that a goal in planning holds from an earlier release MAY leave columns
unstaffed, and the approval SHALL then be refused, naming the task and the
column.

#### Scenario: Approval of such a goal
- **GIVEN** a goal in planning with such a task
- **WHEN** the user approves the plan
- **THEN** it is refused and names the task and the column

### Requirement: Unstaffed column in an active goal
Once the goal is active, a create or an edit that leaves a column unstaffed
SHALL be refused by name, because a task is runnable the moment that it is
written.

#### Scenario: An edit of an active goal
- **WHEN** an edit on an active goal would leave a column unstaffed
- **THEN** it is refused and names the column

### Requirement: Runnable task with an unstaffed column
A task that the scheduler finds runnable with a column unstaffed all the same,
one written while the goal was still planned and left so when the goal went
active, SHALL fail before it starts, naming the column, and spends no launch.

#### Scenario: Such a task
- **WHEN** the scheduler finds it runnable
- **THEN** it fails and names the column, with no launch

### Requirement: Replacement of the staffing
`update_task.agents` SHALL replace the complete staffing while the task is
`pending`, `ready` or `failed`.

#### Scenario: An edit of a ready task
- **WHEN** the user sends a new list of agents for a `ready` task
- **THEN** the list replaces the staffing

### Requirement: Kept agent row
An agent already on its column SHALL keep its row, and with it the sessions and
usage that name it.

#### Scenario: An edit that keeps an agent
- **WHEN** an edit names the same column again
- **THEN** the agent keeps its row and its sessions

### Requirement: New agent row
A column that is staffed for the first time SHALL get a new row.

#### Scenario: A new column
- **WHEN** an edit staffs a column that had no agent
- **THEN** it gets a new row

### Requirement: Two rows on one column
Two rows on one column SHALL fold into the first.

#### Scenario: A doubled row
- **GIVEN** a task with two rows on one column
- **WHEN** a new staffing names that column
- **THEN** the first row stays and the second folds into it

### Requirement: Column that an edit leaves out
A column that the edit leaves out SHALL lose its agent only while nothing names
the agent, and the edit is refused by name otherwise.

#### Scenario: A named agent left out
- **GIVEN** an agent that a session names
- **WHEN** an edit leaves out its column
- **THEN** the edit is refused and names it

### Requirement: Step of a session
A session on a staffed agent SHALL report that agent's column as its own `step`
(`SessionDto.step`).

#### Scenario: A session of a column agent
- **WHEN** a client reads the session of the `develop` agent
- **THEN** its `step` is `develop`

### Requirement: Step of a session with no agent
An orchestrator or PR session, which carries no staffed agent, SHALL report no
`step`.

#### Scenario: An orchestrator session
- **WHEN** a client reads the session of an orchestrator
- **THEN** it has no `step`

### Requirement: Step in the session list
An entry of `GET /v1/sessions` SHALL carry the same `step`.

#### Scenario: A list entry
- **WHEN** a client lists the sessions of a task
- **THEN** the entry of a column agent has its `step`

### Requirement: Shared branch and worktree
All columns SHALL share the branch and worktree of the task
(`repositories-branches-and-worktrees`).

#### Scenario: A walk of the columns
- **WHEN** a task moves from `develop` to `review`
- **THEN** both work on one branch in one worktree

### Requirement: Status between columns
The task SHALL start in the first column and stay `in_progress` between columns,
and `TaskDto.step` is the column it is on.

#### Scenario: A move forward
- **WHEN** a task moves to the next column
- **THEN** it stays `in_progress`
- **AND** `TaskDto.step` is the new column

### Requirement: Work of the current column
Only the agent of the current column SHALL receive work or watchdog attention
(`scheduler-attention-and-watchdogs`, "Agent of the current column").

#### Scenario: A quiet agent of another column
- **WHEN** only the current column runs
- **THEN** the daemon nudges only its agent
- **AND** an idle column raises no attention

### Requirement: Idle column agents
The other column agents SHALL remain idle until their column becomes current.

#### Scenario: A task in develop
- **WHEN** the task is in `develop`
- **THEN** the review agent stays idle

### Requirement: Completion of a step
`POST /v1/tasks/{id}/step/complete`, which takes `reason` and optional
`merge_commit`, SHALL move the task forward one column, or finish it from the
last column.

#### Scenario: A middle column
- **GIVEN** a column whose gate holds
- **WHEN** the agent of `develop` completes its step
- **THEN** the task moves to `review`

#### Scenario: The last column
- **GIVEN** a column whose gate holds
- **WHEN** the agent of the last column completes its step
- **THEN** the task finishes

#### Scenario: Adjacent columns only
- **WHEN** a step move goes to a column that is not adjacent
- **THEN** it is refused

#### Scenario: The end by the agent
- **GIVEN** a task `in_progress`
- **WHEN** its agent ends it
- **THEN** the task can be `finished` or `failed`

### Requirement: Failure of a step
`POST /v1/tasks/{id}/step/fail`, which takes `reason`, SHALL move the task back
one column, or fail it from the first column.

#### Scenario: A review returns
- **WHEN** the review agent calls the fail route
- **THEN** the task goes back to `develop`

#### Scenario: The first column
- **WHEN** the agent of the first column calls the fail route
- **THEN** the task fails

### Requirement: Reason of a step call
Every step call SHALL need a nonempty reason.

#### Scenario: An empty reason
- **WHEN** an agent calls a step route with an empty reason
- **THEN** it is refused

### Requirement: Caller of a step call
Only the agent of the current column SHALL be able to call either step route.
Another column's agent, the orchestrator and the user receive 403.

#### Scenario: Another column
- **GIVEN** a current column that does not run in the session of that agent
- **WHEN** the agent of another column calls a step route
- **THEN** the daemon answers 403

#### Scenario: The orchestrator
- **WHEN** the orchestrator calls a step route
- **THEN** the daemon answers 403

### Requirement: Record of a step move
Every move SHALL write its source column, target column and reason into one
transition (`TransitionDto.from_step`, `to_step`).

#### Scenario: A move
- **WHEN** a task moves from `review` back to `develop`
- **THEN** one transition has both columns and the reason

### Requirement: Move that reaches a status
A move that reaches a status, `finished` or `failed`, SHALL be a transition of
the table (`goal-and-task-lifecycle`, "Transition table"), by the actor `agent`.

#### Scenario: The last column completes
- **WHEN** a task finishes by a step call
- **THEN** the transition to `finished` has the actor `agent`

### Requirement: Reports of the step calls
The `reason` of `complete_step` SHALL be the column report, and that of
`fail_step` the return report, each owned by the description of that tool
(`mcp-tool-surface`, "Owner of the column report", "Owner of the return
report").

#### Scenario: The tool descriptions
- **WHEN** an agent reads the two tools
- **THEN** each description says what its report holds

### Requirement: Gate check of a completion
A completion SHALL check the gate of its column before it moves the task.

#### Scenario: A column with a gate
- **WHEN** an agent completes a column whose gate does not hold
- **THEN** the task does not move

### Requirement: The committed gate
The `committed` gate SHALL pass only with at least one commit past the base and
a clean worktree. A completion with `no_change` follows "Gates of a completion
with no change" instead.

#### Scenario: A dirty worktree
- **WHEN** an agent completes with a dirty worktree
- **THEN** the gate refuses

### Requirement: The pushed gate
The `pushed` gate SHALL pass only where the remote holds the tip of the branch.
A completion with `no_change` follows "Gates of a completion with no change"
instead.

#### Scenario: A tip not on the remote
- **WHEN** the remote does not have the current tip
- **THEN** the gate refuses

### Requirement: The merged gate
The `merged` gate SHALL pass only where the supplied merge commit and the task
branch are ancestors of the base branch. Where a remote is configured, the
daemon fetches its base first and checks that fetched tip. A completion with
`no_change` follows "Gates of a completion with no change" instead.

#### Scenario: A commit on the remote base
- **GIVEN** a configured remote
- **WHEN** the merge commit and the task branch are on the fetched base
- **THEN** the gate passes

#### Scenario: A commit that is only local
- **GIVEN** a configured remote
- **WHEN** the fetched base lacks the merge commit
- **THEN** the gate refuses
- **AND** the refusal tells the agent to push `HEAD:<base>` and retry

### Requirement: Failed fetch at the merged gate
If the fetch of the base fails, the daemon SHALL log a warning and check the
current remote-base ref instead.

#### Scenario: A failed fetch
- **WHEN** the fetch of the base fails at the gate
- **THEN** the daemon logs a warning and uses the current remote-base ref

### Requirement: The request_merged gate
The `request_merged` gate SHALL pass only where a fresh forge read says that the
request of the task merged. A completion with `no_change` follows "Gates of a
completion with no change" instead.

#### Scenario: An open request
- **WHEN** an agent completes while the request is open
- **THEN** the gate answers 409

#### Scenario: A merged request
- **WHEN** a fresh forge read says that the request merged
- **THEN** the step finishes

### Requirement: Completion with no change
A completion with `no_change` (`CompleteStepRequest.no_change`) SHALL say that
the task has nothing to land, because its work is on the base already
(`coding`).

#### Scenario: Work on the base
- **WHEN** the work of the task is on the base and the agent completes with
  `no_change`
- **THEN** the daemon takes it as a claim that there is nothing to land

### Requirement: Gates of a completion with no change
With `no_change`, each gate SHALL pass only where the task branch holds no
commit past its base and the worktree is clean, and refuses the completion
otherwise.

#### Scenario: A clean branch
- **GIVEN** the branch has no commit past the base and the worktree is clean
- **WHEN** the agent completes with `no_change`
- **THEN** the commit gate and the request gate pass

#### Scenario: A commit past the base
- **GIVEN** the branch has a commit past the base, or the worktree is dirty
- **WHEN** the agent completes with `no_change`
- **THEN** the completion is refused

### Requirement: Way out in a refused committed gate
A refused `committed` gate SHALL name `no_change` as the way out for a task
whose work is on the base.

#### Scenario: A plain refusal
- **WHEN** a plain completion meets the `committed` gate with no commit
- **THEN** the refusal names `no_change`

### Requirement: Review of a no-change claim
The review column SHALL judge the claim of `no_change` (`code-review`).

#### Scenario: A claim
- **WHEN** a task comes to review with `no_change`
- **THEN** the reviewer judges whether the work is on the base

### Requirement: Landing of a no-change task
With `no_change`, the merge column SHALL skip the landing (`merge`).

#### Scenario: A task with nothing to land
- **WHEN** it comes to `merge`
- **THEN** the agent lands nothing

### Requirement: Request of a no-change task
With `no_change`, the request column SHALL open no request (`pr-babysit`).

#### Scenario: A task with nothing to land
- **WHEN** it comes to `pr`
- **THEN** no request is opened
- **AND** the request gate passes with `no_change`

### Requirement: Column with no gate
A column with no gate SHALL move on the reason alone.

#### Scenario: The review column
- **WHEN** the review agent completes with a reason
- **THEN** the task moves

### Requirement: Failed gate
A gate that fails SHALL return 409 `step_gate_failed` and leave the task in
place.

#### Scenario: A failed gate
- **WHEN** a gate refuses a completion
- **THEN** the daemon answers 409 `step_gate_failed`
- **AND** the task stays on its column

### Requirement: Unknown stored gate word
A stored gate word that no gate answers to SHALL refuse the completion without
moving the task.

#### Scenario: An invalid stored gate
- **WHEN** a column has a stored gate word that is not known
- **THEN** the completion errors and the task does not move

#### Scenario: Invalid stored skills and ranks
- **WHEN** stored skills or ranks of a column are invalid
- **THEN** the daemon returns an error, with no panic and no step change

### Requirement: Request before completion
The current agent MAY open the task's request before it completes its column,
and SHALL NOT be required to complete the column first.

#### Scenario: An early request
- **WHEN** the current agent opens the request before it completes
- **THEN** it is no error

### Requirement: Briefing of a first entry
The briefing of a first entry to a column SHALL carry the task, the column's
title, description and skills (`Skills:`, the column's own, or `none`), the base
branch and the summary that the previous column completed with.

#### Scenario: A first entry
- **WHEN** a task enters `review` for the first time
- **THEN** the agent gets a briefing with these values

#### Scenario: The default texts
- **WHEN** the default texts are checked
- **THEN** each one meets its size cap and Simplified Technical English
- **AND** the builders of the briefings fill every declared placeholder

### Requirement: Briefing of a later entry
The briefing of a later entry to a column SHALL carry `forward`, `back` or
`retry` and the reason of the move.

#### Scenario: A return
- **WHEN** the review column returns a task
- **THEN** the develop agent gets `back` and the reason

### Requirement: Nudge of a column
A nudge of a task SHALL go to the current column alone.

#### Scenario: A nudge
- **WHEN** the scheduler nudges a task
- **THEN** only the current column's agent gets it

### Requirement: Delivery mark of an entry
The transition of each entry SHALL own its delivery mark. The runtime claims the
mark right before it writes the prompt and releases an unwritten claim, so a
queued prompt counts only once written and repeated passes queue it once
(`scheduler-attention-and-watchdogs`, "Delivery mark of a step entry",
`posts-to-a-session`).

#### Scenario: A failed hand-off
- **WHEN** the prompt channel is closed at the hand-off
- **THEN** the delivery stays and is retried one time

#### Scenario: Repeated passes
- **WHEN** the scheduler passes again while the prompt is queued
- **THEN** the entry is queued once

### Requirement: Stale entry
A stale entry SHALL be skipped if another column already owns the task.

#### Scenario: A move before the delivery
- **GIVEN** a queued entry of `develop`
- **WHEN** the task is already in `review`
- **THEN** the daemon skips the `develop` entry

### Requirement: Entry of the column that a pass read
A pass SHALL hand an entry only to the column that the entry moved the task to.
A pass that read the task before its column completed finds the next column's
entry newest, neither starts nor briefs an agent for it, and leaves it to the
pass that the move wakes, which reads the task afresh.

#### Scenario: A pass behind a completion
- **GIVEN** a pass that read the task before its column completed
- **WHEN** it sees the next column's entry
- **THEN** it briefs nobody
- **AND** the next pass briefs the agent of that column

#### Scenario: A return during a pass
- **GIVEN** a return of the task
- **WHEN** a step call moves the task again while the pass that reads it still
  runs
- **THEN** the agent that the return addresses gets the briefing

### Requirement: Stop rule of the columns
The stop rule of the agent seat text
(`prompts-and-simplified-technical-english`, "Owner of the stop rule") SHALL
bind every column alike.

#### Scenario: The agent seat text
- **WHEN** a column agent reads its seat text
- **THEN** it states the stop rule once

### Requirement: No attempt limit in a skill
No skill SHALL name its own limit on an attempt.

#### Scenario: The shipped skills
- **WHEN** a reader checks the shipped skills
- **THEN** none repeats or changes the stop rule

### Requirement: Failure of a task by a step agent
Any step agent SHALL be able to fail the task with `fail_task`
(`goal-and-task-lifecycle`, "Who fails a task").

#### Scenario: A later column
- **WHEN** the review agent calls `fail_task`
- **THEN** the task fails
- **AND** usage and facts name its column

### Requirement: Retry on the first column
A retry SHALL put the task back on the first column and reuse the conversation
of its agent where one exists on the pin that the agent still has.

#### Scenario: A first-column failure
- **GIVEN** the pin of its agent did not change
- **WHEN** a task that failed on `develop` is retried
- **THEN** it goes to `develop` with the same session and a retry briefing

### Requirement: Retry after a changed pin
On a retry, an agent whose model or effort an edit moved SHALL get a fresh
session on the new pin, and the old session stays as history
(`models-effort-and-pins`, "New session on an edited pin").

#### Scenario: An edit before the retry
- **WHEN** an edit changes the model of the agent and the task is retried
- **THEN** a new session runs on the new pin
- **AND** the old session stays

### Requirement: Retry of an unstaffed task
The daemon SHALL refuse a retry of a task with an unstaffed column, naming the
column, until `update_task` staffs it.

#### Scenario: An unstaffed task
- **WHEN** a client retries a task with an unstaffed column
- **THEN** it is refused and names the column

### Requirement: Agents of an ended task
Finished, failed and cancelled tasks SHALL stop every task agent.

#### Scenario: A finished task
- **WHEN** a task finishes
- **THEN** every agent of the task stops

### Requirement: Worktree of a finished task
A finished task SHALL use the configured worktree cleanup.

#### Scenario: A finished task with cleanup
- **WHEN** a task finishes
- **THEN** its worktree is cleaned as configured

### Requirement: Worktree of a failed or cancelled task
A failed or cancelled task SHALL keep its worktree, so the work is recoverable.

#### Scenario: A failed task
- **WHEN** a task fails
- **THEN** its worktree stays

### Requirement: Turn that ended the task
The agent of a finished or failed task SHALL keep its running turn, so the step
call that ended the task returns its result to the agent.

#### Scenario: A finishing step call
- **WHEN** `complete_step` finishes a task
- **THEN** the call returns inside the agent's turn

#### Scenario: A first-column failure
- **WHEN** `fail_step` fails a task from the first column
- **THEN** the call returns inside the agent's turn

### Requirement: Kill after the turn
The daemon SHALL kill the agent of a finished or failed task when its turn
stops, or when the turn-end grace timeout runs out, whichever comes first.

#### Scenario: A turn that stops
- **WHEN** the turn stops
- **THEN** the daemon kills the agent

#### Scenario: A turn that does not stop
- **WHEN** the turn runs past the grace timeout
- **THEN** the daemon kills the agent

### Requirement: Agent with no running turn
An agent of a finished or failed task with no running turn SHALL be killed at
once.

#### Scenario: An idle agent
- **WHEN** a task finishes or fails while its agent is idle
- **THEN** the daemon kills the agent at once

### Requirement: Cancel by the user
A user's cancel of a task or a goal SHALL kill its agents at once.

#### Scenario: A cancel during a turn
- **WHEN** the user cancels a task or a goal with a running turn
- **THEN** the agent is killed at once

### Requirement: Removal of a finished worktree
The worktree and branch of a finished task SHALL go after its agent processes
exit.

#### Scenario: A slow agent
- **GIVEN** an agent that is slow to honour its kill
- **WHEN** the task is finished
- **THEN** the worktree stays until the agent exits

### Requirement: Workflow in the orchestrator briefing
The orchestrator briefing SHALL name the workflow and one line per column: its
id, title, skills, capability band and gate (`planning-a-goal`, "Content of the
orchestrator briefing").

#### Scenario: A briefing
- **WHEN** an orchestrator is briefed
- **THEN** it reads the workflow name and one line for each column

### Requirement: Briefing line of a session column
The briefing line of a column with a `session:` key SHALL end with
`Session: <column id>. Staff no agent on it.`

#### Scenario: A column with a session
- **WHEN** an orchestrator is briefed on such a column
- **THEN** its line ends with those words

### Requirement: Task tool texts
The texts of `create_task` and `update_task` SHALL tell the orchestrator the
same about session columns (`mcp-tool-surface`).

#### Scenario: The tool texts
- **WHEN** the orchestrator reads `create_task`
- **THEN** it says to staff no agent on a column with a session

### Requirement: Step sessions
Step sessions SHALL carry the seat `agent`, share the task branch, and load
their assigned skill documents.

#### Scenario: A step session
- **WHEN** a column agent starts
- **THEN** its seat is `agent`, it is on the task branch and it loads its model
  and skill documents

### Requirement: Task usage by column
`TaskUsageDto { total, agents }` SHALL name the column of each agent.

#### Scenario: Usage of a task
- **WHEN** a client reads the usage of a task
- **THEN** each agent entry names its column

### Requirement: Goal usage split
`GoalUsageDto { total, orchestrator, agents }` SHALL split the usage of the
goal.

#### Scenario: Usage of a goal
- **WHEN** a client reads the usage of a goal
- **THEN** it has the total, the orchestrator and the agents

### Requirement: Workflow of a goal row
The schema SHALL require that each goal names a workflow of the catalog: the
workflow of a goal is never null.

#### Scenario: A goal row
- **WHEN** a goal is stored
- **THEN** it names a workflow

### Requirement: Key of a task agent
The schema SHALL key an agent of a task by its column (`step`), not by a seat.

#### Scenario: Two column agents
- **WHEN** a task is staffed
- **THEN** each agent row is keyed by its column

### Requirement: Seats of a session
The seat of an agent session SHALL be `orchestrator`, `agent` or `reviewer`.

#### Scenario: A session row
- **WHEN** a session is stored
- **THEN** its seat is one of the three

### Requirement: No table of messages
The schema SHALL have no table of messages.

#### Scenario: A fresh database
- **WHEN** the schema is read
- **THEN** it has no table of messages

### Requirement: Actors of a task transition
The actor of a task transition SHALL be `orchestrator`, `agent`, `daemon` or
`user`.

#### Scenario: A transition row
- **WHEN** a transition is stored
- **THEN** its actor is one of the four

### Requirement: No picks or goal branches
The schema SHALL hold no picks of a task, no picked agent of a task and no goal
branch of a goal repository.

#### Scenario: A fresh database
- **WHEN** the schema is read
- **THEN** none of them is there

### Requirement: Database of an unshipped schema
A database on a schema that this release does not ship, the replaced
author/reviewer/landing pipeline included, SHALL be refused at open with the
pre-squash message, which names the file to delete. Shipped migrations never
change, so such a database is recreated rather than edited
(`install-service-and-release`, "No edit of a shipped migration").

#### Scenario: An old pipeline database
- **WHEN** the daemon opens it
- **THEN** it is refused with the message that names the file

### Requirement: Ranks of a goal column
The ranks of a snapshotted column SHALL be a JSON array that is never null.

#### Scenario: A column with no ranks
- **WHEN** a goal snapshots a column with no ranks
- **THEN** it stores an empty array

### Requirement: Opening of the request
The agent of the `pr` column SHALL push the branch and open the request through
`open_pull_request` once, as the `pr-babysit` supplement of the agent seat says.

#### Scenario: A new request
- **GIVEN** a task with commits, no unfinished dependency and no request
- **WHEN** it enters `pr`
- **THEN** the agent pushes the branch and opens one request

### Requirement: Repeated open call
A repeated `open_pull_request` call SHALL return the same URL.

#### Scenario: A second call
- **WHEN** the agent calls `open_pull_request` again
- **THEN** it gets the same URL and no second request is made

### Requirement: Session with an open request
A session that starts with the request already open SHALL skip straight to
reading its news.

#### Scenario: A resumed session
- **GIVEN** a task whose request is open
- **WHEN** a new session of the column starts
- **THEN** it reads the news and opens nothing

### Requirement: News to the column agent
The news of the request SHALL go to the agent of the `pr` column
(`pull-requests`): its session is the `session_id` of the request DTO, and the
tools of the request accept that session.

#### Scenario: A new comment
- **WHEN** the request gets a comment and a failed check
- **THEN** the agent gets each of them once

### Requirement: Quiet wait on the forge
The idle agent of a `pr` column whose request is open SHALL wait on the forge
without a quiet nudge (`scheduler-attention-and-watchdogs`, "Idle agent of an
open request").

#### Scenario: An idle agent with an open request
- **WHEN** the agent is quiet
- **THEN** the daemon does not nudge it

### Requirement: No check on its own
The session rules of its seat SHALL say never to check the request on its own
(`prompts-and-simplified-technical-english`, "Owner of never polling a
request").

#### Scenario: The seat text
- **WHEN** the agent reads its session rules
- **THEN** they say not to check the request on its own

### Requirement: Readiness from forge evidence
The daemon SHALL decide readiness from forge evidence alone (`pull-requests`,
"Draft marked ready from evidence").

#### Scenario: A request with passed checks
- **WHEN** the current forge evidence is read
- **THEN** the readiness comes from that evidence only

### Requirement: Read of the asks
The agent of the `pr` column SHALL read the request and the unanswered comments,
and verify each ask at the head.

#### Scenario: A new ask
- **WHEN** a comment asks for a change
- **THEN** the agent checks the ask against the head

### Requirement: One batch for each wake
The agent of the `pr` column SHALL put all accepted asks, suggestions and
failures that its change caused in one batch per wake.

#### Scenario: Several asks in one wake
- **WHEN** two asks and one failure wake the agent
- **THEN** one batch holds all three

### Requirement: Commits of a batch
Within a batch, the agent of the `pr` column SHALL keep related changes in one
commit and unrelated changes in separate commits.

#### Scenario: Two unrelated asks
- **WHEN** a batch has two unrelated changes
- **THEN** it makes two commits

### Requirement: Push of a batch
The agent of the `pr` column SHALL push a batch once.

#### Scenario: A batch of two commits
- **WHEN** the agent finishes a batch
- **THEN** it pushes one time

### Requirement: Replies after a batch
After the push, the agent of the `pr` column SHALL reply once per comment.

#### Scenario: Two comments fixed
- **WHEN** the push of the batch succeeds
- **THEN** each comment gets one reply

### Requirement: Reply for a fix
A reply for a fix SHALL read `Fixed in <short sha>:` then one sentence on what
changed.

#### Scenario: A fixed ask
- **WHEN** the agent replies on a comment that it fixed
- **THEN** the reply has that form

### Requirement: Reply for kept code
A reply for kept code SHALL read `Not changed:` then one sentence on why the
code stays.

#### Scenario: A rejected ask
- **WHEN** the agent keeps the code
- **THEN** the reply has that form

### Requirement: Reply to a question
A question SHALL get one sentence.

#### Scenario: A question
- **WHEN** a comment asks a question
- **THEN** the reply is one sentence

### Requirement: Thanks
A thanks SHALL get no reply.

#### Scenario: A thanks
- **WHEN** a comment says thanks
- **THEN** the agent writes nothing

### Requirement: New ask
A new ask SHALL get action.

#### Scenario: A new ask in an old thread
- **WHEN** a thread gets a new ask
- **THEN** the agent acts on it

### Requirement: First rejection of an outcome
The first rejection of the outcome of the agent of the `pr` column SHALL get one
answer with evidence: a fix, or one sentence on what the head does. This
includes `Still there:` and a human's pushback.

#### Scenario: Still there
- **WHEN** a reviewer answers `Still there:` for the first time
- **THEN** the agent gives one answer with evidence

### Requirement: Second rejection of an outcome
The second rejection SHALL go to the user with a one-line reason, with no reply
and no further fix. The supplement of each seat names `escalate_comment` for it.

#### Scenario: A second pushback
- **WHEN** the outcome is rejected a second time
- **THEN** the agent escalates the comment and writes no reply

### Requirement: Comment on the conversation
The agent of the `pr` column SHALL answer a comment of the other side on the
conversation once (`pull-requests`, "Conversation replies of the column agent").

#### Scenario: A conversation comment
- **WHEN** the other side writes on the conversation
- **THEN** the agent answers once

### Requirement: Status comments
The agent of the `pr` column SHALL post no status comment.

#### Scenario: A finished batch
- **WHEN** the agent finishes a batch
- **THEN** it posts no status comment on the request

### Requirement: No readiness report by the agent
The agent of the `pr` column SHALL report no readiness.

#### Scenario: A green request
- **WHEN** all checks pass
- **THEN** the agent reports no readiness

### Requirement: No draft mark by the agent
The agent of the `pr` column SHALL mark no draft.

#### Scenario: A draft request
- **WHEN** the agent works on it
- **THEN** it changes no draft mark

### Requirement: Accepted suggestion block
A finding with a suggestion block that the agent accepts SHALL be applied rather
than rewritten, except where it fails to compile or pass.

#### Scenario: A good suggestion
- **WHEN** the agent accepts a suggestion that compiles and passes
- **THEN** it applies the suggestion as it is

### Requirement: Rejected suggestion
For a suggestion that the agent does not accept, it SHALL keep the code, with a
reason.

#### Scenario: A bad suggestion
- **WHEN** the agent does not accept a suggestion
- **THEN** it keeps the code and gives a reason

### Requirement: List of failed checks
The agent of the `pr` column SHALL work from the one list of failed checks that
the news carries at the final rollup (`pull-requests`, "Failed checks and final
states at once"), reproduce each at the head, and fix every failure that the
request's own change causes in one batch.

#### Scenario: Two failures of its own
- **WHEN** the news lists two failed checks that the change caused
- **THEN** the agent reproduces both and fixes them in one batch

### Requirement: Failure that the change did not cause
Any other failure, such as of the base, a flaky test or the forge, SHALL be
fixed by nobody here: the task's agent posts it to the orchestrator once through
`post_to_session`, and a keeper asks the user once
(`babysitting-a-request-by-hand`).

#### Scenario: A flaky test
- **WHEN** a check fails for a cause that is not the change
- **THEN** the agent posts it one time and fixes nothing

### Requirement: Branch update
The history rules of the repository SHALL choose the branch update, for
confirmed base conflicts or when the news says that the forge requires it: where
they require a linear request branch in words, the agent rebases, and otherwise
it merges.

#### Scenario: A linear history rule
- **WHEN** the rules require a linear request branch and there is a conflict
- **THEN** the agent rebases

#### Scenario: No such rule
- **GIVEN** no rule that requires a linear request branch
- **WHEN** there is a confirmed base conflict
- **THEN** the agent merges the base

### Requirement: Time of a branch update
A branch update SHALL be allowed inside a fix batch, and is done before the
checks of the batch run.

#### Scenario: A batch with a conflict
- **WHEN** a fix batch needs a base update
- **THEN** the update comes before the checks

### Requirement: Conflict in a branch update
A rebase or merge of the request branch that stops on a conflict SHALL go to
`conflict-resolution`, whose document the skill locates as
`../conflict-resolution/SKILL.md` beside its own, as `merge` does.

#### Scenario: A conflict
- **WHEN** a branch update stops on a conflict
- **THEN** the agent follows the `conflict-resolution` document

### Requirement: Conflict resolution commits
Confirmed conflicts SHALL permit resolution commits without review or CI fixes.

#### Scenario: A conflict and nothing else
- **WHEN** the request has a confirmed conflict and no comment or failed check
- **THEN** the agent commits the resolution

### Requirement: Conflicts before pending checks
Confirmed conflicts SHALL be handled before unrelated pending checks, with the
same branch update and push.

#### Scenario: A conflict while checks run
- **WHEN** checks are pending and a conflict is confirmed
- **THEN** the agent handles the conflict first

### Requirement: Checks of a fix batch
A fix batch SHALL run the tests, the lint and the format check of the files that
it changed, before it pushes.

#### Scenario: A fix batch
- **WHEN** a batch changes two files
- **THEN** the agent runs the checks of those files
- **AND** it pushes only after them

### Requirement: Base update with no fix
A base update with no fix SHALL run no check, since the hook runs at the push
and the checks of the forge run on the head.

#### Scenario: A plain update
- **WHEN** the agent updates the branch and fixes nothing
- **THEN** it runs no check before the push

### Requirement: Push after a merge
After a merge, the agent that keeps the request SHALL push only when the update
fast-forwards, `HEAD:<head>`, the head branch of the request, on either seat. A
keeper's briefing spells that command with its remote
(`babysitting-a-request-by-hand`, "Push target of a keeper").

#### Scenario: A merged base
- **WHEN** a merge update fast-forwards
- **THEN** the agent pushes `HEAD:<head>`

### Requirement: Push after a rebase
A rebase replaces the pushed commits of the head branch, so after one the agent
that keeps the request SHALL push that branch alone with `--force-with-lease`
pinned to the tip that it fetched, the lease and the target both naming the head
branch, since the local branch of a keeper is not the head branch.

#### Scenario: A rebased branch
- **WHEN** the agent rebased the head branch
- **THEN** it pushes with the lease on the tip that it fetched

### Requirement: Commits of others before a rebase push
Before the push after a rebase, the agent that keeps the request SHALL first
take in every commit that others pushed to the head branch.

#### Scenario: A commit of another
- **WHEN** another user pushed to the head branch
- **THEN** the agent takes the commit in before it pushes

### Requirement: Rejected lease or push
A lease that fails, like any rejected push, SHALL be reported and not pushed
again.

#### Scenario: A failed lease
- **WHEN** the push is rejected
- **THEN** the agent reports it and does not push again

### Requirement: No other force push
The agent that keeps the request SHALL never force-push another way or another
branch, push to another branch, or amend a pushed commit outside the rebase of
"Push after a rebase".

#### Scenario: A pushed commit
- **WHEN** the agent wants to change a pushed commit outside a rebase
- **THEN** it adds a new commit and does not amend

### Requirement: Review after a rebase
A rebase can replace commit ids, so a reviewer SHALL use an incremental scope
only while its previous reviewed commit remains an ancestor. Otherwise it
reviews the full current diff and does not reuse check evidence that no longer
covers it.

#### Scenario: A replaced commit
- **WHEN** the previous reviewed commit is no ancestor of the head
- **THEN** the reviewer reviews the full diff

### Requirement: Head read after fixes
The agent of the `pr` column SHALL read the head again after its fixes.

#### Scenario: A batch of fixes
- **WHEN** the agent pushed its fixes
- **THEN** it reads the head again

### Requirement: Ready mark of a checked draft
The daemon SHALL mark a checked draft ready for review from current forge
evidence (`pull-requests`, "Draft marked ready from evidence").

#### Scenario: A draft with passed checks
- **WHEN** the current forge evidence says that the draft is ready
- **THEN** the daemon marks it ready for review

### Requirement: Merged request
On a merge, the agent of the `pr` column SHALL bring the remote base into the
checkout, the primary checkout at the `Repo:` path of the briefing as `merge`
names it, before it completes the step.

#### Scenario: A merge
- **WHEN** the news says that the request merged
- **THEN** the agent updates the base of the primary checkout and then completes

### Requirement: Late step call after a merge
A late step call that is refused because the daemon already finished the task
SHALL need nothing more.

#### Scenario: A finished task
- **WHEN** the daemon finished the task before the agent's call
- **THEN** the agent does nothing more

### Requirement: Close of a request
A close SHALL be news that finishes nothing: the agent fails the task.

#### Scenario: A closed request
- **WHEN** the request closes without a merge
- **THEN** the daemon tells the agent and finishes nothing
- **AND** the agent fails the task

### Requirement: Merged request and a quiet agent
The daemon SHALL itself advance a merged request column whose agent falls quiet
for the quiet nudge, and finish the task when that column is last. A later
column runs when one follows.

#### Scenario: A last column
- **WHEN** the request merged and the agent is quiet past the nudge
- **THEN** the daemon finishes the task

#### Scenario: A column after the request
- **WHEN** the request merged and the agent is quiet, with a later column
- **THEN** the later column runs
- **AND** the task, worktree and request stay until the later work finishes

### Requirement: Cleanup of a request
Cleanup SHALL stop every agent, remove the worktree and branch, and remove the
request row and its marks.

#### Scenario: A merged task
- **WHEN** cleanup runs
- **THEN** agents, worktree, branch, request row and marks are gone

### Requirement: Request column that waits for dependencies
A `request-merged` column of a task with no request SHALL wait while a
dependency of the task has not finished. The daemon starts no agent for it, and
the wait of the task reads `waits for every upstream request to merge`.

#### Scenario: An open upstream request
- **GIVEN** a task with no request
- **WHEN** it reaches its request column while its upstream is open
- **THEN** no agent starts
- **AND** the wait reads `waits for every upstream request to merge`

### Requirement: Columns before a waiting request column
The `develop` and `review` columns before a waiting request column SHALL run as
usual.

#### Scenario: A stacked task
- **WHEN** the upstream request is open
- **THEN** the task walks `develop` and `review`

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
- **GIVEN** a stacked task of a goal with the named base `feature/search`
- **WHEN** every upstream finishes
- **THEN** the daemon merges `feature/search` into its branch, and not the base
  branch of the repository

### Requirement: Diff after the base merge
After the base merge, the request SHALL show only the change of the task.

#### Scenario: A stacked task's request
- **WHEN** the request opens after the base merge
- **THEN** its diff holds only the change of the task

### Requirement: Conflict of the base merge
A base merge that conflicts SHALL NOT fail the task or move it to another column.
The request column starts, and its agent merges the base in place of the daemon,
before it opens the request. This is the exception to "Base merge after the
dependencies".

#### Scenario: A conflict
- **GIVEN** a stacked task in its request column, with every upstream finished
- **WHEN** the base merge conflicts
- **THEN** the task stays `in_progress` in that column, and its agent starts
- **AND** no column before it runs again

#### Scenario: A request before the merge
- **WHEN** the agent opens the request before it merged the base
- **THEN** the call is refused (`pull-requests`, "Refusal before the base merge")

### Requirement: No catalog workflow for a pull request operation
A pull request operation SHALL run on no workflow of the catalog: Ariadne fixes
the one column of each operation in code.

#### Scenario: The catalog
- **WHEN** a client lists the workflows
- **THEN** neither operation name is there

### Requirement: Column of a review operation
The column of a `review` operation SHALL be `review[Review]`, which loads
`pr-reviewer`.

#### Scenario: A review task
- **WHEN** a review operation starts
- **THEN** its task snapshots `review` with `pr-reviewer`

### Requirement: Column of a babysit operation
The column of a `babysit` operation SHALL be `babysit[Babysit]`, which loads
`pr-babysit`.

#### Scenario: A babysit task
- **WHEN** a babysit operation starts
- **THEN** its task snapshots `babysit` with `pr-babysit`

### Requirement: Ranks and gate of the operation columns
Both operation columns SHALL allow the `balanced`, `frontier` and `flagship`
ranks and wait on the `request-merged` gate.

#### Scenario: A new operation
- **WHEN** an operation task is made
- **THEN** its column has these ranks and that gate

### Requirement: Column of an operation task
The task of an operation, which belongs to no goal, SHALL snapshot that column.

#### Scenario: An operation task
- **WHEN** an operation starts
- **THEN** its task has no goal and one snapshotted column

### Requirement: Workflow name of an operation task
The task of an operation SHALL record `pr-review` or `pr-babysit` as its
workflow name.

#### Scenario: An operation task
- **WHEN** an operation starts
- **THEN** its task records that workflow name

### Requirement: Reserved operation names
The names `pr-review` and `pr-babysit` SHALL be reserved: a workflow create
under either is refused, and no goal or repository default can name either,
since no catalog row has it.

#### Scenario: A create under a reserved name
- **WHEN** a user creates a workflow `pr-babysit`
- **THEN** it is refused as a reserved name

#### Scenario: A goal or repository default
- **WHEN** a goal or a repository default names a reserved name
- **THEN** it is refused

### Requirement: Start and end of an operation task
The task of an operation SHALL be started and ended by `reviewing-a-request`,
for a babysit as for a review (`babysitting-a-request-by-hand`, "Lifecycle of
the babysit task").

#### Scenario: A babysit task
- **WHEN** a babysit operation ends
- **THEN** it ends by the rules of reviewing a request

### Requirement: Upgrade of the operation workflows
An upgrade SHALL drop both operation catalog rows, with any edit that the user
wrote over them.

#### Scenario: A database with edited rows
- **WHEN** the daemon upgrades it
- **THEN** both rows are gone

### Requirement: Open operations after an upgrade
An open operation SHALL keep the columns that it snapshotted.

#### Scenario: An open operation at the upgrade
- **WHEN** the daemon upgrades the database
- **THEN** the operation keeps its columns

### Requirement: Earlier upgrade of the operation gate
The earlier upgrade SHALL add the gate to custom operation workflows and to
active goal snapshots.

#### Scenario: Custom workflows and active goals
- **WHEN** the upgrade that added the gate runs
- **THEN** custom operation workflows and active goal snapshots get the gate
- **AND** custom settings stay

### Requirement: Completed snapshots at the gate upgrade
The earlier upgrade that added the gate SHALL preserve completed snapshots.

#### Scenario: A completed snapshot
- **WHEN** the upgrade that added the gate runs
- **THEN** the history of completed goals stays

### Requirement: Saved columns of a worker task
A remote worker task SHALL save its source workflow name and all workflow
columns per task.

#### Scenario: A far task
- **WHEN** a worker accepts a remote task
- **THEN** the task has the workflow name and its own columns, with their
  `session:` keys

### Requirement: Staffing of a worker task
A remote worker task SHALL save its staffing independently of a local goal.

#### Scenario: No local goal
- **WHEN** a worker takes a task with staffing
- **THEN** it keeps the staffing with no local goal

### Requirement: Catalog edits and worker tasks
An edit of the local workflow catalog SHALL NOT replace the columns of a remote
worker task.

#### Scenario: A local edit
- **WHEN** the worker edits the workflow of the same name
- **THEN** the columns of the task stay

### Requirement: Staffing of an incomplete draft
An incomplete draft MAY receive staffing before authorization
(`goal-and-task-lifecycle`, "Remote worker draft"), and SHALL NOT be required to
have it when the draft is made.

#### Scenario: A draft with no staffing
- **WHEN** staffing comes to a draft before its authorization
- **THEN** it is no error

### Requirement: Lifecycle of an authorized worker task
An authorized task SHALL use the saved column order and gates through the normal
lifecycle.

#### Scenario: A walk of saved columns
- **WHEN** an authorized task runs
- **THEN** it keeps the commit gate, column returns and retries of its saved
  columns

### Requirement: Launch of a worker task
A worker task SHALL use the prompt templates and the repository permissions of
the worker at launch, as local tasks do.

#### Scenario: A launch
- **WHEN** the worker launches a column agent
- **THEN** it uses the worker's templates and permissions, with no source
  connection

### Requirement: Worktree of a worker task
Every column of a worker task SHALL share the worktree of the task.

#### Scenario: Two columns
- **WHEN** the task moves to the next column
- **THEN** it works in the same worktree

### Requirement: Base of a remote branch
Remote branches SHALL start at the fetched remote base
(`goal-and-task-lifecycle`, "Base of a linked task branch").

#### Scenario: A new remote task
- **WHEN** the worker creates the branch
- **THEN** it starts at the fetched remote base

### Requirement: Workflow of a goal-less task
A goal-less task with a workflow SHALL use its own named workflow and snapshot
its columns at creation.

#### Scenario: A goal-less create
- **WHEN** a user creates a task with a workflow and no goal
- **THEN** it snapshots the columns of that workflow

### Requirement: Staffing of a goal-less task
A goal-less task with a workflow SHALL need one agent for each column, with the
same staffing checks as goal tasks.

#### Scenario: A missing agent
- **WHEN** a goal-less create leaves a column unstaffed
- **THEN** it is refused with the same reasons as a goal task

### Requirement: Walk of a goal-less task
A goal-less task with a workflow SHALL walk the saved columns through
`complete_step` and `fail_step`, with their saved gates.

#### Scenario: A walk with no goal
- **WHEN** the column agents call the step tools
- **THEN** the task moves through its saved columns and is cleaned up after it
  finishes

#### Scenario: A restart
- **WHEN** the daemon restarts, and the task is retried or cancelled
- **THEN** the saved columns stay

### Requirement: Catalog edits and goal-less tasks
A catalog edit SHALL NOT change the columns of a goal-less task with a workflow.

#### Scenario: An edit after the creation
- **WHEN** the workflow is edited
- **THEN** the columns of the task stay

### Requirement: Worktree of a goal-less task
The worktree of a goal-less task with a workflow SHALL be
`worktrees/tasks/<task-tail>-eng`.

#### Scenario: A goal-less task with a workflow
- **WHEN** its worktree is made
- **THEN** it is at that path

### Requirement: Workflow fields of a goal-less task
`TaskDto.workflow` SHALL name the saved workflow of a goal-less task with a
workflow, and `TaskDto.steps` carries its saved columns.

#### Scenario: A read of such a task
- **WHEN** a client reads a goal-less task
- **THEN** it has the workflow name and the columns
- **AND** the API document describes goal-less creation and these fields

### Requirement: Workflow fields of a goal task
A goal task SHALL carry null and an empty array in `TaskDto.workflow` and
`TaskDto.steps`.

#### Scenario: A read of a goal task
- **WHEN** a client reads a goal task
- **THEN** `workflow` is null and `steps` is empty

### Requirement: Operation names for goal-less creation
The reserved `pr-review` and `pr-babysit` workflows SHALL remain on their
operation routes, and goal-less creation refuses them with the same reason as an
ordinary goal.

#### Scenario: A reserved name
- **WHEN** a user creates a goal-less task with `pr-review`
- **THEN** it is refused with the reason of an ordinary goal

### Requirement: Task with no workflow
A goal-less task on any ready host MAY have no workflow, and SHALL then behave
as "Optional workflow" in `goal-and-task-lifecycle` says.

#### Scenario: Finish of a task with no workflow
- **WHEN** its agent calls `complete_step`
- **THEN** the task finishes

#### Scenario: Retry after a failure
- **WHEN** a failed task with no workflow is retried
- **THEN** it runs again

#### Scenario: Staffing of such a task
- **WHEN** a create gives it more than one agent, or an agent with a step
- **THEN** it is refused

#### Scenario: A remote task with no workflow
- **WHEN** its agent calls the finish or fail tool
- **THEN** it finishes or fails at that call

### Requirement: Optional step of an agent
`agents[].step` SHALL be optional in the request, and a task with a workflow
refuses an agent that names none.

#### Scenario: An agent with no step on a workflow task
- **WHEN** a create with a workflow has an agent with no step
- **THEN** it is refused

### Requirement: Workflow of a goal task
A task of a goal SHALL still require a workflow.

#### Scenario: A goal task
- **WHEN** a task is created on a goal
- **THEN** it walks the columns of the goal's workflow

### Requirement: Rules of a goal task
A task of a goal SHALL keep the behavior of the goal rules, from the rule for
its workflow (see "Workflow of a goal") to the last rule for a goal-less task
(see "Operation names for goal-less creation").

#### Scenario: A goal task
- **WHEN** a goal task runs
- **THEN** it behaves as before

#### Scenario: A goal task beside goal-less tasks
- **WHEN** a task of a goal runs on its workflow
- **THEN** it is staffed, gated, briefed and ended as those requirements say

### Requirement: Column with a session key
A column with `session: <column>` SHALL run in the session of the agent of the
named column. The agent of the column is that agent.

#### Scenario: A merge column
- **WHEN** a task enters a column with `session: develop`
- **THEN** the agent of `develop` does its work

### Requirement: No agent for a session column
A task SHALL take no agent for a column with `session:`: the create and update
routes refuse one and name the column, and the agent list of the task has no
entry for it.

#### Scenario: A staffing of a session column
- **WHEN** a create names a session column
- **THEN** it is refused and names the column

### Requirement: Session column counts as staffed
A column with `session:` SHALL NOT count as unstaffed, so the approval of the
plan, a retry and the scheduler accept the task without an agent for it.

#### Scenario: A task with no agent for merge
- **WHEN** a plan of `develop-review-merge` is approved
- **THEN** the absent merge agent is no problem

### Requirement: Skills of a shared agent
The agent of the named column SHALL hold the skills of its own column, then the
skills of each column that names it, with no repeat.

#### Scenario: Two columns in one session
- **WHEN** the agent of `develop` also runs `merge`
- **THEN** it holds the skills of both, once each

### Requirement: Explicit skills of a shared agent
Explicit skills in the staffing SHALL replace only the skills of the agent's own
column.

#### Scenario: Named skills for develop
- **WHEN** the staffing names skills for `develop`
- **THEN** they replace the `develop` skills
- **AND** the skills of `merge` stay

### Requirement: Entry into a session column
When the task enters the column, the daemon SHALL send the step briefing to the
session of that agent and start no other session.

#### Scenario: The merge column
- **WHEN** a task enters `merge`
- **THEN** the develop session gets the briefing, which names the column's
  skills
- **AND** no other session starts

### Requirement: Dead shared session
Where the shared agent has no live process, the daemon SHALL resume or replace
its conversation by the rules of any column agent (`models-effort-and-pins`,
"New session on an edited pin", `scheduler-attention-and-watchdogs`, "Resume of
a column agent").

#### Scenario: A dead shared session
- **WHEN** the scheduler finds it dead while the task is in the shared column
- **THEN** it relaunches the conversation and nudges it on the column

### Requirement: Step calls of a shared session
The step calls of a shared session SHALL succeed in each of its columns, and it
receives 403 in each other column.

#### Scenario: Both columns
- **WHEN** the shared session completes `develop` and later `merge`
- **THEN** both calls succeed
- **AND** each other column gets 403

### Requirement: Messages for a session column
Request news, posts and resume messages for a column with `session:` SHALL go to
the shared session.

#### Scenario: A post to the column
- **WHEN** a session posts to the `merge` column
- **THEN** the develop session gets it

### Requirement: Model switch of a shared session
A model switch of the shared session SHALL move the pin of that agent, so it
applies in each of its columns, and the successor is briefed on the current
column.

#### Scenario: A switch in merge
- **WHEN** the model is switched while the task is in `merge`
- **THEN** the new model applies to `develop` too
- **AND** the successor is briefed on `merge`

### Requirement: Gates of a session column
The gates of a column with `session:`, `merged` and `request-merged` included,
SHALL work as for any column (see "Gate check of a completion").

#### Scenario: The merged gate
- **WHEN** the shared session completes `merge`
- **THEN** the `merged` gate is checked

### Requirement: Step of a shared session
The `step` of a shared session SHALL stay the column of its agent while the task
is in a column that names it.

#### Scenario: A task in merge
- **WHEN** a client reads the develop session while the task is in `merge`
- **THEN** its `step` is `develop`

### Requirement: Workflow with no session key
A workflow with no `session:` key SHALL run as before, with no shared session.

#### Scenario: No session key
- **WHEN** a task walks such a workflow
- **THEN** each column has its own agent and session

### Requirement: Explainer beside the columns
An explainer (`explanations`) SHALL run beside the columns of a task and work
none of them.

#### Scenario: A task with nobody on its first column
- **WHEN** a user asks for an explanation of such a task
- **THEN** an explainer runs and acts on no task

### Requirement: Model of an explainer
An explainer SHALL run on the model that the user picks (`explanations`, "Pick
of the model and the effort").

#### Scenario: A chosen model
- **WHEN** the user picks a model for an explanation
- **THEN** the explainer runs on it

### Requirement: Gates and step calls with an explainer
The gates and the step calls SHALL NOT see an explainer.

#### Scenario: An explainer during a step call
- **WHEN** a column completes while an explainer runs
- **THEN** the gate and the step call do not count the explainer

### Requirement: Cleanup of the column agents
Cleanup SHALL end the agents of the columns.

#### Scenario: A cleanup
- **WHEN** cleanup runs
- **THEN** the agents of the columns end

### Requirement: Cleanup of an explainer
Cleanup SHALL end an explainer only when it removes the worktree.

#### Scenario: A cleanup that keeps the worktree
- **WHEN** cleanup runs and keeps the worktree
- **THEN** the explainer keeps running

### Requirement: History of the main branch
For Ariadne, only main SHALL require linear history.

#### Scenario: A branch other than main
- **GIVEN** a PR branch in Ariadne
- **WHEN** a change lands on it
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

### Requirement: Base of the gates
The `committed` gate, the `merged` gate and the gates of a completion with
`no_change` SHALL read the base in effect of the task (`goal-and-task-lifecycle`,
"Base in effect of a goal task", "Base in effect of a task without a goal").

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

### Requirement: Base of a landing
The merge agent SHALL land a task on its base in effect, which its briefing gives
as `Base:` (`prompts-and-simplified-technical-english`, "Base in a briefing").

#### Scenario: A named base
- **GIVEN** a task with the named base `feature/search` in a repository on `main`
- **WHEN** the merge agent lands it
- **THEN** `feature/search` has the squash, and `main` is as before

#### Scenario: A primary checkout on another branch
- **GIVEN** a primary checkout on `main`, and a task with the named base
  `feature/search`
- **WHEN** the landing is pushed
- **THEN** the local `feature/search` is fast-forwarded, and the checkout is still
  on `main`

### Requirement: Landing on a base that the remote lacks
Where a remote exists and lacks the base, the merge agent SHALL squash and check
against the local base branch. Its push of `HEAD:<base>` then makes the branch on
the remote.

#### Scenario: The first landing
- **GIVEN** the forge integration off, a remote, and the local base
  `feature/search` that the remote lacks
- **WHEN** the merge agent lands a task
- **THEN** the remote has `feature/search` with the squash, and the `merged` gate
  passes

#### Scenario: The next landing
- **GIVEN** a base that an earlier landing put on the remote
- **WHEN** the next task lands
- **THEN** the merge agent fetches the base from the remote, as for each other one

#### Scenario: A remote that does not answer
- **WHEN** the merge agent cannot read whether the remote has the base
- **THEN** it does not take the remote to lack the base

### Requirement: Conflict in the briefing of a column
The briefing of a column SHALL name each branch that the daemon could not merge
for it, the commit of that branch and each file in conflict, and ask the agent to
merge them before its other work. Only the first column, for the upstream
branches (`goal-and-task-lifecycle`, "Conflict of the upstream branches"), and the
request column, for the base branch, have such conflicts.

#### Scenario: The base branch at the request column
- **GIVEN** the base branch `main`, which conflicts with the task branch on
  `driver`
- **WHEN** the agent of the request column gets its briefing
- **THEN** the briefing names `main`, its commit and `driver`

#### Scenario: A branch that is gone
- **GIVEN** an upstream that landed after the start, with its branch deleted
- **WHEN** the agent gets its briefing
- **THEN** the briefing still names the branch and the commit to merge

### Requirement: Conflict in a restarted column
An agent that the daemon starts again in its column SHALL get each conflict of the
column that is still open, before its resume.

#### Scenario: A restart after the briefing
- **GIVEN** an agent that got a conflict and has not merged the branch
- **WHEN** the daemon restarts
- **THEN** the agent gets the same conflict again

#### Scenario: A restart before the briefing
- **GIVEN** a task that started with a conflict, and no briefing yet
- **WHEN** the daemon restarts
- **THEN** the briefing names the conflict

### Requirement: End of a merge conflict
A conflict SHALL be open until the task branch holds the commit that the daemon
could not merge. The agent makes no call to end it.

#### Scenario: A merged branch
- **GIVEN** an agent that merged the branch and committed the merge
- **WHEN** the daemon starts the agent again
- **THEN** its resume names no conflict
