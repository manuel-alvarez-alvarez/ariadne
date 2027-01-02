# Spec Delta

## RENAMED Requirements

- FROM: `### Requirement: No author, reviewer or landing in help`
- TO: `### Requirement: No author or reviewer in help`

- FROM: `### Requirement: Repository of a goal-less task`
- TO: `### Requirement: Repository of task create`

- FROM: `### Requirement: Dependencies of a goal-less task`
- TO: `### Requirement: Dependencies of a task with no parent`

- FROM: `### Requirement: Nothing sent for a refused goal-less create`
- TO: `### Requirement: Nothing sent for a refused create`

- FROM: `### Requirement: Host of a goal-less task`
- TO: `### Requirement: Host of task create`

- FROM: `### Requirement: Goal-less create with all`
- TO: `### Requirement: Create with all`

- FROM: `### Requirement: Base of a new goal-less task`
- TO: `### Requirement: Base of a new task`

- FROM: `### Requirement: Watch advertised on four commands`
- TO: `### Requirement: Commands that advertise a watch`

## ADDED Requirements

### Requirement: Removed goal commands
The CLI SHALL have no `goal` command, no `--goal` flag and no `--no-goal` flag,
with no alias for one.

#### Scenario: An old command
- **WHEN** a user runs `ariadne goal ls`
- **THEN** it is a usage error for an unknown command, and nothing is sent

#### Scenario: An old flag
- **WHEN** a user gives `--goal` to `task ls`
- **THEN** it is a usage error

### Requirement: Task approve
`ariadne task approve <id> [--note TEXT]` SHALL approve the step that the task
waits on, through the approval route (`http-api-event-stream-and-usage`,
"Approval route"), and print the id of the task and its new step.

#### Scenario: An approval
- **GIVEN** a task that waits for its approval on `review-spec`
- **WHEN** the user runs `task approve` with its id
- **THEN** the CLI prints the id and `plan`

#### Scenario: A note
- **WHEN** the user gives `--note "Go"`
- **THEN** the CLI sends that note

#### Scenario: A task that does not wait
- **WHEN** the daemon refuses the approval
- **THEN** the command fails and prints the reason of the daemon

### Requirement: Task send-back
`ariadne task send-back <id> --note TEXT` SHALL send back the step that the task
waits on, through the send-back route, and print the id of the task and its new
step. `--note` is required.

#### Scenario: A send back
- **GIVEN** a task that waits for its approval on `review-spec`
- **WHEN** the user runs `task send-back` with the note `Cover the offline case`
- **THEN** the CLI sends the note, and prints the id and `specify`

#### Scenario: No note
- **WHEN** the user gives no `--note`, or a blank one
- **THEN** it is a usage error, and nothing is sent

### Requirement: Approval with no confirmation
`task approve` and `task send-back` SHALL run with no confirmation: the name of
each command says what it does.

#### Scenario: A script
- **WHEN** a script runs `task approve` with no terminal
- **THEN** the command runs and asks nothing

### Requirement: Subtask of task create
`task create --parent <id> [--parent-step STEP]` SHALL create a subtask of that
task, with `--title`, `-d`, one `--agent` for each step of the subflow, and an
optional `--depends-on` and `--host`.

#### Scenario: A subtask
- **GIVEN** a task on its fan-out step `plan`
- **WHEN** a user gives `--parent` with its id, a title and the agents
- **THEN** the CLI posts to `/v1/tasks` with that `parent_id`

#### Scenario: A dependency
- **WHEN** the user also gives `--depends-on` with the id of another subtask
- **THEN** the CLI sends it as `depends_on`

#### Scenario: A flag that the parent gives
- **WHEN** the user gives `--repo`, `--workflow`, `--base` or `--from-issue`
  beside `--parent`
- **THEN** it is a usage error that names the flag, and nothing is sent

### Requirement: One model for each step of a create
`task create --model MODEL [--effort EFFORT]` SHALL staff each step and each
member that takes an agent and that no `--agent` names, with that model and
effort and the skills of the step.

#### Scenario: One model for the whole workflow
- **WHEN** a user creates a task on `specification` with `--model` alone
- **THEN** the CLI sends one agent for each of `specify`, `review-spec`, `plan`
  and `validate`, with that model

#### Scenario: One step apart
- **WHEN** the user also gives `--agent review-spec=MODEL`
- **THEN** `review-spec` has the model of its slot, and each other step has the
  one of `--model`

#### Scenario: A subtask
- **WHEN** a user gives `--parent` and `--model`
- **THEN** each step of the subflow that takes an agent has that model

### Requirement: Step with no model in a create
Where a step or a member takes an agent and neither `--agent` nor `--model`
gives its model, `task create` SHALL fail as a usage error that names each such
step, and send nothing.

#### Scenario: Two steps with no model
- **WHEN** a user creates a task on `specification` with an agent for `specify`
  and one for `plan` only
- **THEN** the command fails and names `review-spec` and `validate`

#### Scenario: The default workflow of a repository
- **GIVEN** a repository whose default workflow is `specification`
- **WHEN** a user creates a task with `--repo` alone
- **THEN** the command fails and names the four steps

### Requirement: Filters of the tree in task ls
`task ls` SHALL take `--tree <id>`, `--parent <id>` and `--top`, and send each
one to the daemon (`http-api-event-stream-and-usage`, "Tree filter", "Filters of
the tree in the task list").

#### Scenario: The subtasks of one task
- **WHEN** a user gives `--parent` with the id of a task
- **THEN** the list has only its subtasks

#### Scenario: The top tasks
- **WHEN** a user gives `--top`
- **THEN** the list has no subtask

#### Scenario: Two of them
- **WHEN** a user gives `--top` and `--parent`
- **THEN** it is a usage error

### Requirement: Tree filter of the other lists
`session ls` and `events` SHALL take `--tree <id>`, which narrows to that task
and its subtasks at the daemon.

#### Scenario: The sessions of a tree
- **WHEN** a user gives `session ls --tree` with the id of a parent
- **THEN** the list has the sessions of the parent and of each subtask

#### Scenario: The live stream
- **WHEN** a user follows `events -f --tree` with that id
- **THEN** an event of a subtask prints

### Requirement: Subtasks in the task list
`task ls` SHALL print each subtask directly below its parent, with its title
indented by two spaces for each level. A subtask whose parent is not in the list
stands at its own place.

#### Scenario: A parent with two subtasks
- **WHEN** a user lists a task with two subtasks
- **THEN** the two rows are below the row of the parent, with indented titles

#### Scenario: A list with the parent left out
- **WHEN** a user gives `--parent`
- **THEN** the rows have no indent

#### Scenario: JSON
- **WHEN** a user lists in JSON
- **THEN** the entries keep their order of `GET /v1/tasks`, each with its
  `parent_id`

### Requirement: Progress of the subtasks in the task list
`task ls` SHALL print, after the step of a task that has subtasks, the count
`done/all` of its current fan-out step, and the number of failed ones where
there is one.

#### Scenario: A waiting parent
- **GIVEN** a task that waits for three subtasks, one of which is finished and
  one failed
- **WHEN** a user lists the tasks
- **THEN** its step cell is `plan 1/3 · 1 failed`

#### Scenario: A task with no subtask
- **WHEN** a task has no subtask
- **THEN** its step cell is the step alone

### Requirement: Wait in the task list
The `status` cell of `task ls` SHALL say `in progress · needs approval` for a
task that waits for its approval, and `in progress · waits for subtasks` for one
that waits for its subtasks.

#### Scenario: A passed review
- **WHEN** a task waits for its approval
- **THEN** its cell says `in progress · needs approval`

#### Scenario: A status filter
- **WHEN** a user gives `--status in-progress`
- **THEN** the list has both kinds

### Requirement: Tree and wait in task inspect
`task inspect` SHALL print the `parent` of a subtask with its id and title, the
`landing`, the `waits for` line of a task that waits, and a `subtasks` block
with the id, the title, the status and the step of each subtask.

#### Scenario: A waiting parent
- **GIVEN** a task that waits for two subtasks
- **WHEN** a user inspects it
- **THEN** it prints `waits for: subtasks (1/2)`, and one line for each of the
  two

#### Scenario: A subtask
- **WHEN** a user inspects a subtask
- **THEN** it prints the id and the title of its parent

#### Scenario: A task that waits for its approval
- **WHEN** a user inspects it
- **THEN** it prints `waits for: approval` and the report of the agent that
  passed the step

### Requirement: Gates and forms in task inspect
The line of each step in `task inspect` SHALL give its gates. A parallel step
has one line for each member with its state, and a fan-out step has the titles
of its subflow.

#### Scenario: A parallel step
- **GIVEN** a task on a parallel step with one completed member
- **WHEN** a user inspects it
- **THEN** the line of that member says `completed`, and the other one says
  `running`

#### Scenario: A fan-out step
- **WHEN** a user inspects a task on `specification`
- **THEN** the line of `plan` names `Develop`, `Review` and `Land`

### Requirement: Description in the workflow list
`workflow ls` SHALL have a `description` column with the description of each
workflow, and a dash where it has none.

#### Scenario: The shipped workflows
- **WHEN** a user lists the workflows
- **THEN** `specification` and `develop-review-land` each have their description

### Requirement: Forms in the workflow list and the check
The steps of a workflow in `workflow ls` and in `workflow check` SHALL show each
form: a fan-out step with its subflow in parentheses, a parallel step with its
members joined by ` + `, and an include as `include <name>`. `check` also prints
the gates of each step.

#### Scenario: A fan-out step
- **WHEN** a user checks the document of `specification`
- **THEN** the line of `plan` has `(Develop → Review → Land)`

#### Scenario: A parallel step
- **WHEN** a user checks a document whose parallel step has the members `Review
  code` and `Review security`
- **THEN** the line has `Review code + Review security`

#### Scenario: An include
- **WHEN** a user checks a document with an include of `develop-review-land`
- **THEN** the line says `include develop-review-land`

#### Scenario: The approval
- **WHEN** a user checks the document of `specification`
- **THEN** the line of `review-spec` has the gate `approved`

### Requirement: Workflow that cannot be read
`workflow ls` SHALL mark a workflow whose stored document the daemon cannot
read, and `workflow show` prints its text with the refusal and its line on
stderr (`workflows`, "Read of a document that the conversion cannot read").

#### Scenario: A broken document
- **GIVEN** that workflow in the catalog
- **WHEN** a user lists the workflows
- **THEN** its row says `cannot be read` in the place of its steps

#### Scenario: A show of it
- **WHEN** a user shows it
- **THEN** stdout has its text alone, and stderr has the refusal

### Requirement: Repository options on the command line
`repo add` and `repo update` SHALL take `--landing merge|pr` and
`--specification openspec`, and `repo ls` and `repo inspect` show both values.

#### Scenario: An add
- **WHEN** a user gives `repo add PATH --landing pr`
- **THEN** the CLI sends `landing` `pr`

#### Scenario: An update of another field
- **WHEN** a user gives `repo update ID --description TEXT`
- **THEN** the body has no `landing` and no `specification`

#### Scenario: A value that is not permitted
- **WHEN** a user gives `--landing rebase`
- **THEN** it is a usage error that names `merge` and `pr`, and nothing is sent

### Requirement: Attach during a wait
`task attach <id>` SHALL open the console of the agent of the current step also
while the task waits for its approval or for its subtasks, and of the agent that
asks where that step has a question open. On a parallel step with no `--step`,
it opens the member that asks, else the first running one.

#### Scenario: A question of the specification
- **GIVEN** a task on `specify`, whose agent has a question open
- **WHEN** the user runs `task attach` with its id
- **THEN** the console of the agent of `specify` opens, with the question

#### Scenario: A wait for the subtasks
- **GIVEN** a task that waits for the subtasks of `plan`
- **WHEN** the user runs `task attach` with its id
- **THEN** the console of the agent of `plan` opens

#### Scenario: A member
- **WHEN** the user gives `--step` with the id of a member of the parallel step
- **THEN** the console of that member opens

### Requirement: Approval item in the attention list
The `attention` row of a task that waits for its approval SHALL print `ariadne
task approve <id>` and `ariadne task send-back <id> --note TEXT` as its actions.

#### Scenario: A waiting task
- **WHEN** a user runs `ariadne attention` while a task waits for its approval
- **THEN** the row names the task and the step, and has the two commands

### Requirement: Judgements about a task from the CLI
Every judgement about the work of a task and its subtasks SHALL be possible from
the CLI too.

#### Scenario: A task run from the CLI
- **WHEN** a user drives a task and its subtasks with the CLI alone
- **THEN** each judgement about its work has a command

### Requirement: Workflow flag of task create
`task create --workflow <name>` SHALL set the workflow of a task with no parent.
It is fixed once the task is created, and it is the default of its repository
where it is not given (`workflows`, "Workflow of a task").

#### Scenario: No workflow flag
- **WHEN** a user creates a task with no `--workflow`
- **THEN** it takes the default of its repository

#### Scenario: A named workflow
- **WHEN** a user gives `--workflow`
- **THEN** the CLI sends the name

### Requirement: Cancel of a task with subtasks
`task cancel` SHALL cancel a task with each subtask under it, and its
confirmation names how many subtasks that have not ended it cancels.

#### Scenario: A cancelled parent
- **GIVEN** a task with two subtasks in progress
- **WHEN** a user confirms `task cancel`
- **THEN** the task and the two subtasks are cancelled
- **AND** the confirmation said that 2 subtasks are cancelled with it

#### Scenario: A task with no subtask
- **WHEN** a user cancels a task with no subtask
- **THEN** the confirmation names the task alone

### Requirement: Narrowed events snapshot
`--task`, `--tree` and `--session` SHALL each narrow that snapshot at the daemon
(`http-api-event-stream-and-usage`).

#### Scenario: One tree
- **WHEN** a user gives `--tree`
- **THEN** the daemon narrows the snapshot to that task and its subtasks

### Requirement: Counts of the subtasks at a parent
The counts of a parent in `task ls` and `task inspect` SHALL be those that the
daemon gives (`http-api-event-stream-and-usage`, "Count of the subtasks in a
read"), and not a sum of the listed rows.

#### Scenario: A list that hides ended work
- **GIVEN** a task with one finished and one running subtask
- **WHEN** a user lists with no `--all`
- **THEN** the finished subtask has no row, and the count of its parent is `1/2`

### Requirement: Step lines of task inspect
`task inspect` SHALL show, on one line for each step, its capability band, every
rank that it lists (`workflows`), and its gates.

#### Scenario: A long value
- **WHEN** a value wraps
- **THEN** the continuation lines align under the value column

### Requirement: Filter of an ID that a host lacks
A host where the ID of a filter (`task ls --tree T`) resolves to nothing SHALL
add no rows and no warning.

#### Scenario: A task of one host
- **WHEN** one host lacks the task
- **THEN** it adds no row and no warning

### Requirement: Route of task create
`task create` SHALL post to `POST /v1/tasks`, for a task with no parent and for
a subtask.

#### Scenario: A task with no parent
- **WHEN** a user creates a task with `--repo`
- **THEN** the CLI posts to `/v1/tasks` with no `parent_id`

#### Scenario: A subtask
- **WHEN** a user creates a task with `--parent`
- **THEN** the CLI posts to `/v1/tasks` with the `parent_id`

### Requirement: Optional title of task create
`task create` with no `--parent` SHALL accept an omitted `--title`.

#### Scenario: A task with no title
- **WHEN** a user creates a task with no `--title`
- **THEN** the absent title is no error

### Requirement: Title of a task from an issue
A task that is created from an issue MAY take its title from the issue, and the
daemon SHALL NOT be required to do it.

#### Scenario: A task from an issue
- **WHEN** a task is created from an issue with no title
- **THEN** a title from the issue is no error

### Requirement: Required title of a subtask
`task create --parent <id>` SHALL require `--title`.

#### Scenario: A subtask with no title
- **WHEN** a user creates a subtask with no `--title`
- **THEN** it is refused

### Requirement: Base of a task from an issue
`task create --from-issue <url> --base <BRANCH>` SHALL send the issue and the
base.

#### Scenario: An issue and a base
- **WHEN** a user gives `--from-issue` and `--base feature/search`
- **THEN** the CLI sends the `issue_url` and `base_branch` `feature/search`

### Requirement: Base flag on a subtask
With `--parent`, `--base` SHALL be refused as a usage error that says that a
subtask starts from the branch of its parent, and nothing is sent.

#### Scenario: A base on a subtask
- **WHEN** a user gives `task create --parent <id> --base feature/search`
- **THEN** the command fails with that reason, and no request reaches the daemon

### Requirement: No landing flag of a task
No `task` command and no `workflow` command SHALL have a `--landing` flag: a
task takes the landing of its repository (`goal-and-task-lifecycle`, "Landing of
a task").

#### Scenario: A landing flag of a create
- **WHEN** a user gives `--landing` to `task create`
- **THEN** it does not parse

#### Scenario: The flag of a repository
- **WHEN** a user gives `--landing pr` to `repo add`
- **THEN** it parses (see "Repository options on the command line")

## MODIFIED Requirements

### Requirement: Shape of the command tree
The command tree SHALL be one verb for each action, grouped by entity, plus one
hidden command that the agents use, `mcp serve`. The entities and commands are:

```
version, doctor, completions, daemon, agent, models, query, skill,
workflow (workflows), pr (pull-requests), repo,
forge (webhooks-and-tunnel), issue (issues-and-goals), permissions,
task, session, events, attention, attach
```

#### Scenario: A well formed tree
- **WHEN** the command tree is checked
- **THEN** it is well formed, and every command is classified

### Requirement: Required model
The model SHALL be required: the `=MODEL` half of every `--agent` slot must be
written, a create names a model for each agent (see "Step with no model in a
create"), a bare agent names no model, and `--model default` is refused. Only
`--effort` still takes that word.

#### Scenario: A line with no model
- **WHEN** a command line has no model
- **THEN** it is refused

#### Scenario: Default as a model
- **WHEN** a user writes `--model default`
- **THEN** it is refused

### Requirement: Watch of the lists
`task ls`, `session ls` and `attention` SHALL take `--watch`: the table is
redrawn whole on every event that the command cares about, until Ctrl-C.

#### Scenario: A watched list
- **WHEN** a user watches a list and an event that it cares about arrives
- **THEN** the table is drawn again

### Requirement: Items of attention
The items of `attention` SHALL be those of `needs-attention`, with no local task
or session fallback rows.

#### Scenario: An incomplete read in JSON
- **WHEN** a read is incomplete and the format is JSON
- **THEN** the envelope has only the items of the daemon and their count

#### Scenario: An incomplete read in a table
- **WHEN** a read is incomplete
- **THEN** the table has no dismissed or dead rows, and keeps the warning

#### Scenario: An incomplete quiet read
- **WHEN** a read is incomplete and the output is quiet
- **THEN** it prints only daemon IDs and still fails

### Requirement: Missing session fields
A missing task or seat of a session SHALL print a dash.

#### Scenario: A session with no task
- **WHEN** a session has no task
- **THEN** its task cell is a dash

### Requirement: Columns of the session list
The columns of `session ls` SHALL be `id`, `title`, `status`, `task`, `seat`,
`agent`, `model`, `age` and `tokens`. `directory` is available with `--columns`.

#### Scenario: An Ariadne row
- **WHEN** a session is listed
- **THEN** its row keeps its agent, model and token columns

#### Scenario: A column by name
- **WHEN** a user selects `model` by its header name
- **THEN** the list shows it

### Requirement: Attach commands
`ariadne attach` and `task attach` SHALL open the console of the session that an
id names, revived first when it is gone.

#### Scenario: A gone session
- **WHEN** a user attaches to a session that is gone
- **THEN** it is revived, and its console opens

### Requirement: Completion of a workflow name
`task create --workflow` and the `repo` `--workflow` flags SHALL complete the
name against `GET /v1/workflows`.

#### Scenario: A completion
- **WHEN** a user completes a workflow name
- **THEN** the names come from the daemon

### Requirement: Task inspection
`task inspect` SHALL print the `workflow` of the task, its current `step`, and
one line for each column of its saved steps: the column, its skills, its pin and
its session, a column that nobody has staffed yet included.

#### Scenario: A stepped task
- **WHEN** a user inspects a task
- **THEN** it prints the workflow, the step, and a line for each column

#### Scenario: A worker task
- **WHEN** a user inspects a remote task on a worker whose parent is not there
- **THEN** the inspection uses its saved workflow

#### Scenario: A list on a worker
- **WHEN** a user lists worker tasks with `--tree` and a prefix of the id of a
  parent on the source
- **THEN** the prefix resolves

### Requirement: Merged watch on all hosts
Watched task, session and PR lists SHALL redraw one merged table after events
from any ready host.

#### Scenario: An event of one host
- **WHEN** a ready host sends an event
- **THEN** the merged table is drawn again

### Requirement: Filter ID that no host has
When no host resolves the ID of a filter, the command SHALL fail as not found.

#### Scenario: No host
- **WHEN** every host lacks the task
- **THEN** the command fails as not found

### Requirement: Attach on all hosts
`attach` and `task attach` SHALL find the host that has the ID in the same way,
and attach there.

#### Scenario: A host that is down
- **WHEN** an attach with `--host all` meets a down host
- **THEN** it warns for that host and attaches on the one with the ID

### Requirement: All pages of the task list
A command that needs all tasks SHALL read every page of `GET /v1/tasks`
(`http-api-event-stream-and-usage`) and put them oldest first: `task ls`, `task
inspect` and each other command that takes an id prefix, and the completion of a
task id.

#### Scenario: Two pages
- **WHEN** the list has two pages and a task is in both
- **THEN** it is given once, and the tasks are oldest first

### Requirement: Repository of task create
Without `--parent`, `--repo` (an id or a registered path) or `--from-issue`
SHALL be required, and `--repo` is given once. A task from an issue with no
`--repo` takes the repository of the issue (`issues-and-goals`).

#### Scenario: A named repository
- **WHEN** a user gives `--repo` with a registered path
- **THEN** the CLI sends the id of that repository as `repo_id`

#### Scenario: Two repositories
- **WHEN** a user gives `--repo` two times
- **THEN** the command is a usage error and sends nothing

#### Scenario: An issue with no repository flag
- **WHEN** a user gives `--from-issue` and no `--repo`
- **THEN** the CLI sends the repository of the issue

#### Scenario: No repository
- **WHEN** a create has no `--repo`, no `--from-issue` and no `--parent`
- **THEN** it is refused and names `--repo`, and nothing is sent

### Requirement: Dependencies of a task with no parent
Without `--parent`, `--depends-on` SHALL be refused as a usage error that says a
task with no parent has no other task to wait for.

#### Scenario: A dependency
- **WHEN** a create with no parent has `--depends-on`
- **THEN** it is refused

### Requirement: Nothing sent for a refused create
A create that is refused for its repository or its dependencies SHALL send
nothing to the daemon.

#### Scenario: A refused create
- **WHEN** the CLI refuses it
- **THEN** no request reaches the daemon

### Requirement: Host of task create
A named `--host` of `task create` SHALL be sent in the request body to the local
daemon, which runs the task there.

#### Scenario: A named host
- **WHEN** a create names a host
- **THEN** the body carries it

### Requirement: Body with no host
Without a `--host`, or with `local`, the body of a create SHALL name no host.

#### Scenario: The local host
- **WHEN** a user gives `--host local`
- **THEN** the body has no host

### Requirement: Create with all
`--host all` SHALL be refused for `task create`, as for any write.

#### Scenario: All hosts
- **WHEN** a create has `--host all`
- **THEN** it is refused

### Requirement: Cost beside the tokens
`task ls` and `session ls` SHALL print the cost after the token cell, such as
`↑1.2M 89.1% ↓45k $1.42`.

#### Scenario: Each list
- **WHEN** a list has tokens with a cost
- **THEN** the cost follows the tokens

### Requirement: Cost lines of an inspection
`task inspect` and `session inspect` SHALL print a `cost` line in the usage
block, and the cost on each breakdown line. For a task with subtasks, the block
also has the total of the task with its subtasks.

#### Scenario: Each block
- **WHEN** a block shows usage with a cost
- **THEN** it shows the cost of the total and of each part

### Requirement: Base of a new task
`task create --base <BRANCH>` SHALL send the branch as `base_branch`. Without
the flag, the body has no `base_branch`.

#### Scenario: A named base
- **WHEN** a user gives `task create --repo <repo> --base release/2.1`
- **THEN** the CLI posts to `/v1/tasks` with `base_branch` `release/2.1`

#### Scenario: No base
- **WHEN** a user creates a task with no `--base`
- **THEN** the body has no `base_branch`

#### Scenario: A base that the daemon refuses
- **WHEN** the daemon refuses the base `main~1`
- **THEN** the command fails and prints the message of the daemon

### Requirement: Synced flags on a named host
A flag of a synced setting (`--description`, `--permission-mode`, `--workflow`,
`--forge`, `--landing`, `--specification`, and `--branch` of `repo update`)
SHALL stay refused on a named host, and the refusal names the flag.

#### Scenario: A synced flag
- **WHEN** a user gives `--workflow` to `repo update` on a named host
- **THEN** it is refused and names `--workflow`

### Requirement: Tool checks of doctor
Beside the agents, `doctor` SHALL check `git`, `gh`, `node` and `npx`, on this
PATH and on that of the daemon. A missing `node` or `npx` is a warning
(`specification-tools`, "Node check of doctor").

#### Scenario: The tools of a session
- **WHEN** a user runs `doctor`
- **THEN** it reports the tools that a session and a published task need

#### Scenario: A report of the daemon
- **WHEN** the CLI reads the report of the daemon
- **THEN** it reads its tools the same way as its own

#### Scenario: An unwritable worktree root
- **WHEN** the daemon cannot write the worktree root
- **THEN** the report says so

### Requirement: Session of the current column
With no `--step`, `task attach`, `ariadne attach` and `task logs` SHALL resolve
the current column of the task first and pick the session of the agent of that
column, live or revived, however the sessions of the left columns are listed (on
a parallel step, see "Attach during a wait").

#### Scenario: A left column listed first
- **WHEN** two columns have live sessions and the left column is listed first
- **THEN** attach, logs and revive pick the session of the current column

### Requirement: Commands that advertise a watch
`--watch` SHALL be advertised only on the commands of "Watch of the lists".

#### Scenario: Another command
- **WHEN** a user reads the help of another command
- **THEN** it has no `--watch`

### Requirement: No author or reviewer in help
No help text SHALL name an author or a reviewer. Only the help of a command that
reads or sets the landing of a repository names a landing (see "Repository
options on the command line").

#### Scenario: Every help screen
- **WHEN** every help screen is read
- **THEN** none names an author or a reviewer
- **AND** no help screen of a `task` command or of a `workflow` command has a
  `--landing` flag

## REMOVED Requirements

### Requirement: Judgements about a goal from the CLI
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Judgements about a task from the CLI".

### Requirement: Workflow of a new goal
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Workflow flag of task create".

### Requirement: End of a goal
**Reason**: No goal exists, and no command completes a task: the daemon ends it.
`task cancel` cancels a task with each subtask under it.

**Migration**: See "Cancel of a task with subtasks".

### Requirement: Narrowing of the events snapshot
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Narrowed events snapshot".

### Requirement: Goal list redraws on task changes
**Reason**: No goal list exists. The task list shows the progress of a parent,
and it redraws on each task event.

**Migration**: See "Watch of the lists" and "Progress of the subtasks in the
task list".

### Requirement: Goal inspection of a workflow
**Reason**: No goal exists. `task inspect` shows the workflow, its steps and the
landing.

**Migration**: See "Task inspection" and "Tree and wait in task inspect".

### Requirement: Task progress in the goal list
**Reason**: No goal list exists. The task list gives the counts at the row of
the parent.

**Migration**: See "Progress of the subtasks in the task list".

### Requirement: Goal inspection
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Step lines of task inspect".

### Requirement: Filter ID that a host lacks
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Filter of an ID that a host lacks".

### Requirement: Goal of task create
**Reason**: No goal exists. `task create` takes a parent for a subtask.

**Migration**: See "Subtask of task create".

### Requirement: Task create with no goal
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Route of task create".

### Requirement: Task create in a goal
**Reason**: No goal exists. A task is created under a parent in its place.

**Migration**: See "Subtask of task create".

### Requirement: Workflow of a goal-less task
**Reason**: No goal exists. One rule now covers the workflow flag.

**Migration**: See "Workflow flag of task create".

### Requirement: Agents of a goal-less task with a workflow
**Reason**: No goal exists. Each task runs a workflow, and one rule covers the
slots.

**Migration**: See "Agent slot of a task".

### Requirement: Agent of a task with no workflow
**Reason**: No create makes a task with no workflow (`workflows`, "Task with no
workflow"), so no slot leaves its step out.

**Migration**: Name the step in each slot, or use `--model` (see "One model for
each step of a create").

### Requirement: Wrong agent slots of a task with no workflow
**Reason**: No create makes a task with no workflow.

**Migration**: See "Step with no model in a create" and "Usage errors of models
and efforts".

### Requirement: Tasks with no goal
**Reason**: No goal exists. `task ls --top` lists the tasks with no parent.

**Migration**: See "Filters of the tree in task ls".

### Requirement: No-goal with goal
**Reason**: Both flags are gone.

**Migration**: See "Removed goal commands".

### Requirement: Optional title of a create
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Optional title of task create".

### Requirement: Title from an issue
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Title of a task from an issue".

### Requirement: Required title of a goal task
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Required title of a subtask".

### Requirement: Repository of a new goal
**Reason**: No goal exists. `task create` takes the repository.

**Migration**: See "Repository of task create".

### Requirement: Base of a new goal
**Reason**: No goal exists. `task create` takes the base.

**Migration**: See "Base of a new task".

### Requirement: Base flag on a goal task
**Reason**: No goal exists. The rule stays for a task and its subtasks.

**Migration**: See "Base flag on a subtask".

### Requirement: Base in goal inspect
**Reason**: No goal exists. `task inspect` shows the base in effect of a task.

**Migration**: See "Base in task inspect".

### Requirement: No landing flag
**Reason**: A repository has a landing option now, so `repo add` and `repo
update` take the flag.

**Migration**: See "No landing flag of a task".
