# Command-line interface Specification

## Purpose

`ariadne` is the surface that a person drives the daemon from. It has one verb
for each action, a help screen that explains itself, and a failure that fits on
one line.

In scope:

- the command tree and its shape
- display and listing flags
- status filters
- model and effort flags
- what a failure prints and exits with
- shell completions
- `ariadne doctor`

Out of scope:

- the daemon endpoints behind the commands (`http-api-event-stream-and-usage`)
- the MCP server that the same binary also serves (`mcp-tool-surface`)

Known gaps:

- Live agent events contain no payload. `ariadne events -f` therefore cannot
  derive a tool detail when their summary is empty.
- The CLI test for `--seat` parses `orchestrator`, `agent` and `reviewer`, but
  does not parse `keeper`. `keeper` is a valid seat. The core seat test lists
  all four values. Add a CLI parser test before relying on this coverage.

## Requirements

### Requirement: Each action in both surfaces
Every user-facing action SHALL exist both in the CLI and in the desktop app.

#### Scenario: An action of the app
- **WHEN** a user can do an action in the desktop app
- **THEN** the CLI has a command for it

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

### Requirement: No agent launch from the tree
No command SHALL launch an agent or report on behalf of one: the ACP runtime of
the daemon does both (`acp-runtime`).

#### Scenario: A command that needs an agent
- **WHEN** a command needs an agent
- **THEN** the daemon launches it, and not the CLI

### Requirement: Daemon start
`ariadne daemon start` SHALL launch `ariadned` where it is not already answering.

#### Scenario: A daemon that answers
- **WHEN** the daemon already answers
- **THEN** `daemon start` launches no other one

### Requirement: Daemon stop
`ariadne daemon stop` SHALL wait for the socket of the daemon to go.

#### Scenario: A running daemon
- **WHEN** a user stops it
- **THEN** the command returns after the socket is gone

### Requirement: Daemon restart
`ariadne daemon restart` SHALL run the own restart of the service manager where
one manages this home, and a stop followed by a start where none does.

#### Scenario: A home with no service manager
- **WHEN** no service manager manages the home
- **THEN** the restart stops the daemon and starts it

### Requirement: Daemon status
`ariadne daemon status` SHALL read the health of the daemon and, on this machine,
the pid and the service that manages it.

#### Scenario: A managed daemon
- **WHEN** a user runs `daemon status`
- **THEN** it shows the health, the pid and the service

### Requirement: Daemon logs
`ariadne daemon logs [-f]` SHALL read the ring buffer of the daemon over the API,
and fall back to the log file when the daemon does not answer.

#### Scenario: A daemon that does not answer
- **WHEN** the daemon does not answer
- **THEN** the command reads the log file

### Requirement: Worker update and maintenance commands
The explicit worker update and maintenance commands SHALL follow "Update route",
"Reuse of setup parts in updates", "Upgrade only in an explicit update",
"Release after a successful update" and "Update commands" in `hosts`.

#### Scenario: A worker update
- **WHEN** a user runs a worker update command
- **THEN** it behaves as those rules say

### Requirement: Forge tunnel command
`ariadne forge tunnel [on|off]` SHALL show the webhook tunnel or switch it. The
tunnel, what it carries and what stays registered without it are those of
`webhooks-and-tunnel`.

#### Scenario: No argument
- **WHEN** a user runs `forge tunnel`
- **THEN** it shows the tunnel

### Requirement: One help shape
The root and every group SHALL share one help-screen shape.

#### Scenario: Each group
- **WHEN** a user asks for the help of the root or a group
- **THEN** all have the same shape

### Requirement: No endpoint in help
No help screen SHALL leak the endpoint of the shell that it runs in.

#### Scenario: A shell with an endpoint
- **WHEN** the shell sets an endpoint and a user asks for help
- **THEN** no help screen shows it

### Requirement: Place of the display flags
The display flags, `--format` and the listing flags, SHALL parse on either side
of the subcommand.

#### Scenario: A flag before the subcommand
- **WHEN** a display flag comes before the subcommand or after it
- **THEN** the command line parses

#### Scenario: Quiet after a mutation
- **WHEN** `-q` comes after a mutation
- **THEN** it parses

### Requirement: Display flags only where honored
The display flags SHALL be advertised exactly where they are honored, never on a
command that would ignore them.

#### Scenario: Each command
- **WHEN** a user reads the help of a command
- **THEN** it advertises `--format` and the listing flags only if it honors them

### Requirement: Hidden finished work
A listing SHALL hide finished work behind the same flag everywhere, `--all`.

#### Scenario: A listing with no flag
- **WHEN** a user lists with no `--all`
- **THEN** finished work is hidden

### Requirement: Spelling of a status filter
A status filter SHALL take only the values that the daemon knows, spelled in
kebab or in snake case.

#### Scenario: Two spellings
- **WHEN** a status, or another enum of a flag such as `--seat` or
  `repo add --permission-mode`, `ai` included, is spelled in kebab or snake case
- **THEN** it parses

#### Scenario: No permission mode on a task
- **WHEN** a user gives a permission mode to `task create`
- **THEN** it does not parse

### Requirement: Several statuses on one flag
A status filter SHALL take several values on one flag.

#### Scenario: Two statuses
- **WHEN** a user names two statuses on one flag
- **THEN** the filter has both

### Requirement: Unknown status value
A value that is no spelling of a status SHALL get a list of the real values.

#### Scenario: A retired status word
- **WHEN** a user names a retired status word or another non-status
- **THEN** the error lists the six real ones

### Requirement: Model and effort for every agent
A model SHALL be chosen for every agent on the command line, with an effort
beside it.

#### Scenario: Several agents
- **WHEN** a command line names several agents
- **THEN** each takes its own model and effort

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

### Requirement: Usage errors of models and efforts
A missing model, a model that names no agent, an effort with no meaning and an
agent slot that misses a half SHALL be usage errors, refused before anything is
sent.

#### Scenario: A model with no agent
- **WHEN** a model names no agent
- **THEN** it is a usage error

#### Scenario: An effort with no meaning
- **WHEN** an effort says nothing
- **THEN** it is a usage error

#### Scenario: A slot that names no real agent
- **WHEN** an agent slot names no real agent
- **THEN** it is a usage error

### Requirement: Agent id as typed
An agent id SHALL be sent as typed: which agents exist is the registry of the
daemon, and the daemon refuses one that it does not hold
(`models-effort-and-pins`).

#### Scenario: An unknown agent id
- **WHEN** a user names an agent that the CLI does not know
- **THEN** the CLI sends it, and the daemon decides

### Requirement: Models listing
`ariadne models ls` SHALL list what every agent can be pinned to, narrowed to one
agent on request.

#### Scenario: One agent
- **WHEN** a user names an agent to `models ls`
- **THEN** the list is narrowed to it

#### Scenario: Ranks in the list
- **WHEN** the list has a ranked model and a model that nobody ranked
- **THEN** one row shows the word of the rank, and the other a dash

### Requirement: Models show
`ariadne models show` SHALL show one model and the efforts that it takes.

#### Scenario: A model in the spelling of --model
- **WHEN** a user names a model as `--model` takes it
- **THEN** `models show` shows it, and refuses what `--model` refuses

#### Scenario: The default effort
- **WHEN** a model has a default effort and no description
- **THEN** its row stars the default effort and dashes what is unsaid

### Requirement: Enable and disable of models
`ariadne models enable` and `ariadne models disable` SHALL let agents be staffed
on a model again or stop them.

#### Scenario: A disabled model
- **WHEN** a user disables a model
- **THEN** no agent can be staffed on it

### Requirement: Rank of a model
`ariadne models rank` SHALL set or clear the rank of a model that the user
gives, the own rank of the staffing ladder (`models-effort-and-pins`).

#### Scenario: A rank
- **WHEN** a user sets a rank
- **THEN** the CLI puts the id and the rank whole to the daemon

#### Scenario: A clear
- **WHEN** a user uses `--clear`
- **THEN** the CLI puts a `null` rank

#### Scenario: An unknown rank word
- **WHEN** a user names an unknown word, or neither a rank nor `--clear`
- **THEN** the command is refused by name

#### Scenario: An unknown model id
- **WHEN** the daemon refuses an unknown model
- **THEN** its refusal prints

### Requirement: Flag for the empty list
The empty list SHALL be a flag of its own wherever a repeatable flag names one,
since a repeatable flag cannot be given zero times on purpose: `--clear-depends-on`
for a task with nothing to wait for.

#### Scenario: A task with no dependency
- **WHEN** a user gives `--clear-depends-on`
- **THEN** the task has nothing to wait for

### Requirement: Staffing of each task from the CLI
The CLI SHALL set how each task is staffed, with `--agent` (see "Agent slot of a
task").

#### Scenario: A staffed task
- **WHEN** a user creates a task with `--agent`
- **THEN** the task is staffed as the slots say

### Requirement: No task messages command
`task messages` SHALL NOT exist: it is gone with the agent messages
(`posts-to-a-session`).

#### Scenario: The removed command
- **WHEN** a user runs `task messages`
- **THEN** it does not parse

### Requirement: Task history table
`task history` SHALL be a table too: each row is one transition, with `from` and
`to` painted with the same status glyphs that every other status cell carries.

#### Scenario: A transition with no reason
- **WHEN** a transition has no reason
- **THEN** its row has a dash

### Requirement: Line of an event
`ariadne events` SHALL print one line for each event,
`time · kind · subject · detail`.

#### Scenario: A change of the AI permissions
- **WHEN** an AI permissions event prints
- **THEN** its subject is `ai permissions`

### Requirement: Detail of an agent event
The detail of an agent event SHALL be the non-empty `summary` of the daemon.

#### Scenario: An event with a summary
- **WHEN** an agent event has a non-empty summary
- **THEN** the line keeps it

### Requirement: Detail of a tool call with no summary
A recorded tool call with no summary SHALL name its tool and first argument.

#### Scenario: A call with an empty summary
- **WHEN** a recorded tool call has no summary
- **THEN** the line names the tool and the first argument

### Requirement: Detail of a recorded tool result
A recorded tool result SHALL read its tool and argument from its matching opener,
not from its tool-use id.

#### Scenario: A result with an opener
- **WHEN** a result has a matching opener
- **THEN** the line has the tool and argument of the opener

#### Scenario: A result with no opener
- **WHEN** a result has no matching opener
- **THEN** the line never prints its call id

### Requirement: Snapshot of the events command
The snapshot that `ariadne events` opens with SHALL be the 200 most recent
recorded events, asked for newest first and printed oldest first, so that `-f`
goes on in the same direction.

#### Scenario: A large database
- **WHEN** a user runs `ariadne events`
- **THEN** it asks for the newest page and prints it oldest first

### Requirement: One line for a failure
A failure SHALL print `error: <sentence>` and nothing else: no `Caused by:` block,
no transport detail, no repeated envelope.

#### Scenario: A bare message
- **WHEN** a failure has a bare message
- **THEN** that line is the whole output

#### Scenario: A local failure
- **WHEN** a local failure has a context and a cause
- **THEN** the line reads as the context then the cause

### Requirement: Recovery commands of an attach failure
An attach failure SHALL keep its recovery commands in the rendered hint on that
same line.

#### Scenario: A failed attach
- **WHEN** an attach fails with a hint
- **THEN** one line has the error and the recovery commands

### Requirement: Envelope in JSON
`--format json` SHALL print the envelope of the daemon instead, so that a script
keeps the status and code that the human line drops.

#### Scenario: A failure in JSON
- **WHEN** a command fails with `--format json`
- **THEN** it prints the status and the code of the envelope

#### Scenario: A failed host command
- **WHEN** a host command fails in JSON
- **THEN** the envelope prints

### Requirement: Success with no body
A route whose contract carries no body on success, a `204` or a `200` answered
empty, SHALL be read as success with nothing decoded: the client reads the status
alone and never parses the body.

#### Scenario: A 204
- **WHEN** a bodyless route answers 204 with no body
- **THEN** the call succeeds

#### Scenario: An empty 200
- **WHEN** a bodyless route answers 200 with an empty body
- **THEN** the call succeeds

### Requirement: Decode error of a JSON route
A route that returns JSON SHALL still report a malformed or missing body as a
decode error, since the bodyless path never touches it.

#### Scenario: A malformed body
- **WHEN** a JSON route answers a malformed body
- **THEN** the call is a decode error

### Requirement: Envelope of a failed call
A failed call SHALL keep the own error envelope of the daemon, with or without a
body contract, decided from the status before either path looks at the body.

#### Scenario: A failed bodyless call
- **WHEN** a bodyless route fails
- **THEN** the error keeps the envelope of the daemon

### Requirement: Exit code of each failure kind
The exit code SHALL say what kind of failure it was, and every kind has one of
its own.

#### Scenario: Each kind
- **WHEN** commands fail in different ways
- **THEN** each kind has its own exit code

### Requirement: Exit codes in help
The exit codes SHALL be documented in `ariadne --help`.

#### Scenario: A read of the help
- **WHEN** a user reads `ariadne --help`
- **THEN** it documents the exit codes

### Requirement: Shells with completions
Completions SHALL be generated for bash and zsh.

#### Scenario: A bash or zsh user
- **WHEN** a user asks for the completions of bash or zsh
- **THEN** the CLI generates them

### Requirement: Live completion candidates
Completions SHALL complete against live data: candidates newest first, and live
sessions before ended ones when attaching.

#### Scenario: Many candidates
- **WHEN** a completion has several candidates
- **THEN** the newest come first

#### Scenario: An attach completion
- **WHEN** a user completes an attach
- **THEN** live sessions come first and ended ones last

### Requirement: Completion of efforts
The completion of an effort SHALL offer the efforts that an entry lists and no
others.

#### Scenario: One entry
- **WHEN** a user completes an effort for an entry
- **THEN** only the efforts of the entry are offered

### Requirement: Installation of completions
`completions install <shell>` SHALL write the registration into the own startup
file of that shell.

#### Scenario: An install
- **WHEN** a user installs the completions of a shell
- **THEN** the startup file of the shell has the registration

### Requirement: Doctor on a daemon that does not start
`ariadne doctor` SHALL answer why the daemon will not start, including a
database written by a release whose migrations this one no longer ships. It
names that database with the file to delete (`install-service-and-release`).

#### Scenario: A database from before the squash
- **WHEN** the database is from before the squashed schema
- **THEN** the check fails

### Requirement: Version of a tool
A tool SHALL be checked for its version as well as its presence where a version
is what decides.

#### Scenario: A version line
- **WHEN** a tool prints a version line
- **THEN** it is read down to its major and minor

### Requirement: Old git warning
Git below 2.42 has no `worktree add --orphan` and so cannot start a task in a
repository with no commits (`repositories-branches-and-worktrees`). `doctor`
SHALL warn, naming that one case, on this PATH and on that of the daemon alike.

#### Scenario: A git below the floor
- **WHEN** git is below 2.42
- **THEN** the report warns about repositories with no commits

### Requirement: Orchestrator-only skills in the listing
`skill ls` SHALL mark an orchestrator-only skill, while it leaves it available to
inspect, edit and reset.

#### Scenario: A listing
- **WHEN** a catalog has an orchestrator-only skill
- **THEN** the listing marks it

### Requirement: Skill inspection
`skill inspect` SHALL show the summary, scope and source of one skill beside its
whole document.

#### Scenario: One skill
- **WHEN** a user inspects a skill
- **THEN** it shows the summary, scope, source and document

### Requirement: Skill document alone
`skill get` SHALL print that document alone, raw, ready to pipe to a file that
`skill set --file` can read back.

#### Scenario: A round trip
- **WHEN** a user pipes `skill get` to a file
- **THEN** `skill set --file` can read it back

### Requirement: Doctor report of agents
`doctor` SHALL report every installed and configured agent from the cached probe
of the daemon, and each agent that is pinned and not installed (`agent-install`,
"Doctor on pinned agents").

#### Scenario: Every registry agent
- **WHEN** a user runs `doctor`
- **THEN** every registry agent is reported with what discovery made of it

### Requirement: Capabilities in the doctor report
`doctor` SHALL show the measured capabilities, every degraded feature, and the
rejection reason when an agent cannot satisfy the required contract.

#### Scenario: A rejected probe
- **WHEN** an ACP probe rejects an agent or finds gaps
- **THEN** the report shows the rejection and the gaps

### Requirement: Agent verdict of doctor
In the `doctor` report, one ready agent SHALL be enough. A registry with none is
a failure, since no session can be spawned.

#### Scenario: One ready agent
- **WHEN** one agent is ready
- **THEN** the report does not fail on the agents

#### Scenario: No ready agent
- **WHEN** no agent is ready
- **THEN** the report fails

### Requirement: Commands in the agent failure
The failure for a registry with no ready agent SHALL name
`ariadne agent ls --available` and `ariadne agent install <id>`.

#### Scenario: A failed agent section
- **WHEN** the report fails because no agent is ready
- **THEN** the failure names the two commands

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

### Requirement: Doctor sections as tables
Each `doctor` section SHALL be a shared output table: its check, verdict and
detail columns fit the terminal, and `--no-trunc` prints their cells whole.

#### Scenario: A narrow terminal
- **WHEN** the terminal is narrow
- **THEN** the details are cut

#### Scenario: No truncation
- **WHEN** a user gives `--no-trunc`
- **THEN** the details and columns print whole

### Requirement: Watch of the lists
`task ls`, `session ls` and `attention` SHALL take `--watch`: the table is
redrawn whole on every event that the command cares about, until Ctrl-C.

#### Scenario: A watched list
- **WHEN** a user watches a list and an event that it cares about arrives
- **THEN** the table is drawn again

### Requirement: One redraw for one change
The redraws of `--watch` SHALL be coalesced over a short settle window, so that
one change is one redraw.

#### Scenario: A burst of events
- **WHEN** one change sends several events
- **THEN** the table is drawn one time

### Requirement: Filters under watch
Every filter that the command takes SHALL still narrow what a redraw shows.

#### Scenario: A watched list with a filter
- **WHEN** a user watches a filtered list
- **THEN** each redraw shows the filtered rows alone

### Requirement: Redraw escapes on a terminal
The redraw escapes SHALL reach only a real terminal.

#### Scenario: A piped watch
- **WHEN** the output of `--watch` is a pipe
- **THEN** it has no redraw escape

### Requirement: Commands that advertise a watch
`--watch` SHALL be advertised only on the commands of "Watch of the lists".

#### Scenario: Another command
- **WHEN** a user reads the help of another command
- **THEN** it has no `--watch`

### Requirement: One fit for several tables
A screen of several tables SHALL be fitted once, across every group of rows.

#### Scenario: Several groups
- **WHEN** a screen has several groups
- **THEN** every group drops and cuts the same columns

### Requirement: Unknown column
A `--columns` that names an unknown column SHALL fail before the screen prints.

#### Scenario: A bad column of a table
- **WHEN** `--columns` names no column
- **THEN** nothing prints, and the command fails

#### Scenario: A bad column of attention
- **WHEN** `attention --columns` names no column
- **THEN** it is refused before any table

### Requirement: Columns of attention
`ariadne attention --columns` SHALL display the shared items of the daemon in the
selected column order. Its columns are `id` (item ID), `title` (summary),
`reason` (cause), `task` (affected task labels, or `-`), and `age` (time since the
occurrence).

#### Scenario: Selected columns
- **WHEN** a user selects columns in an order
- **THEN** the table has only those fields, in that order, and a partial read
  keeps its warning

#### Scenario: Only the IDs
- **WHEN** a user selects only `id`
- **THEN** the attention details are not there, and the warnings of a partial
  read stay

#### Scenario: Quiet and JSON output
- **WHEN** a user gives `-q` or JSON with a column selection
- **THEN** the selection is ignored

### Requirement: Default output of attention
The default output of `attention` SHALL keep its detailed section.

#### Scenario: No column selection
- **WHEN** a user runs `attention` with no `--columns`
- **THEN** it prints the detailed section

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

### Requirement: One heading style
A section heading and the column header of a table SHALL have one style
everywhere: both are bold and uppercase.

#### Scenario: A screen with headings
- **WHEN** a screen has a section heading and a table
- **THEN** both headings have the same style

### Requirement: Quiet output of several tables
`-q` SHALL print the first cell of every row of every group, and nothing else.

#### Scenario: Several groups
- **WHEN** a user gives `-q` to a screen of several groups
- **THEN** it prints the first cell of each row alone

### Requirement: Columns in quiet output
Like every other `-q` listing, `-q` SHALL read no `--columns`, and so refuse none.

#### Scenario: A bad column with quiet output
- **WHEN** a user gives `-q` and a bad column
- **THEN** the column is not refused

### Requirement: Human mutation output
Human mutation output SHALL be one styled line.

#### Scenario: A mutation
- **WHEN** a user changes something
- **THEN** one styled line prints

### Requirement: Quiet mutation output
Quiet mutation output SHALL be only the affected id.

#### Scenario: A quiet mutation
- **WHEN** a user gives `-q` to a mutation
- **THEN** only the id prints

### Requirement: Inspect keys
Inspect keys SHALL use lowercase words separated by spaces.

#### Scenario: An inspect block
- **WHEN** a user inspects an entity
- **THEN** no key has an underscore

### Requirement: Reading order of a request inspection
`pr inspect` SHALL print a fixed reading order of its own, with the body last after
a `---` line (see "Review of a request").

#### Scenario: A request with a body
- **WHEN** a user inspects a request
- **THEN** it prints readable lowercase keys in order, and the body last

### Requirement: Missing session fields
A missing task or seat of a session SHALL print a dash.

#### Scenario: A session with no task
- **WHEN** a session has no task
- **THEN** its task cell is a dash

### Requirement: Seat of a column agent
An agent seat whose task agent still has a workflow column SHALL name it too,
`agent · develop`, also in the `seat` column of `session ls`. Every other seat
names only itself.

#### Scenario: An agent with a column
- **WHEN** `session inspect` or the confirmation of `session kill` names an agent
  with a column
- **THEN** it names the seat and the column

#### Scenario: An orchestrator
- **WHEN** the session is that of an orchestrator
- **THEN** its seat names no column

#### Scenario: The columns of the tasks
- **WHEN** the CLI reads the column of each row
- **THEN** it reads it off the agents of each task

#### Scenario: A column agent and an orchestrator
- **WHEN** the list has both
- **THEN** only the row of the column agent names a column

### Requirement: Subject column of a row
The subject column of a row SHALL be `title`, except that the agent listing keeps
`agent`.

#### Scenario: A session and a model row
- **WHEN** a user lists sessions or models
- **THEN** the subject column is `title`

#### Scenario: The agent listing
- **WHEN** a user lists the agents
- **THEN** the column is `agent`

### Requirement: Words of a boolean column
Boolean columns SHALL use the shared `yes` and `no` wording.

#### Scenario: A boolean of a model
- **WHEN** a model has a boolean column
- **THEN** it reads `yes` or `no`

### Requirement: Empty listings
Every empty listing SHALL state what is empty, and then give the next command
when one exists.

#### Scenario: An empty list with a next command
- **WHEN** a list is empty and a next command exists
- **THEN** the command is on its own line

### Requirement: Agent flags commands
`ariadne agent ls|update` SHALL list and edit the flags that each installed or
configured agent is launched with, keyed by its registry id.

#### Scenario: A list of agents
- **WHEN** a user runs `agent ls`
- **THEN** it lists each agent with its flags by registry id

### Requirement: Versions in the agent listing
`ls` SHALL also show the installed version and the version of an upgrade.

#### Scenario: An agent with an upgrade
- **WHEN** an installed agent has an upgrade
- **THEN** its row shows both versions

### Requirement: Listing of available agents
`ls --available` SHALL list the agents that are not installed.

#### Scenario: An available agent
- **WHEN** a user runs `agent ls --available`
- **THEN** it lists the agents that are not installed

### Requirement: Install, upgrade and uninstall of agents
`ariadne agent install|upgrade|uninstall` SHALL change what is installed
(`agent-install`, "Install command", "Columns of agent ls").

#### Scenario: An install
- **WHEN** a user installs an agent
- **THEN** the set of installed agents changes

### Requirement: Flags of an agent update
`update` SHALL take a flag list, a clear, or a reset, and only one of them.

#### Scenario: Two of them
- **WHEN** a user gives a clear and a reset
- **THEN** the command is refused

### Requirement: Flag value that looks like a CLI flag
A flag value that reads like a flag of the CLI SHALL be taken as it is.

#### Scenario: A value with a dash
- **WHEN** an agent flag looks like a flag
- **THEN** it is stored as it is

### Requirement: Agent refresh
`ariadne agent refresh` SHALL reprobe every installed and configured agent, and
then list the result of the daemon with each id, status and command, plus the
reason of every rejected agent.

#### Scenario: A refresh
- **WHEN** a user runs `agent refresh`
- **THEN** it calls the reprobe endpoint once

#### Scenario: A rejected agent
- **WHEN** the refresh rejects an agent
- **THEN** its row keeps the reason

### Requirement: JSON of an agent refresh
The JSON of `agent refresh` SHALL be the list of the daemon without the agents
that are not installed.

#### Scenario: A refresh in JSON
- **WHEN** a user refreshes in JSON
- **THEN** no agent that is not installed is in the output

### Requirement: Session listing page
`ariadne session ls` SHALL list one filtered page of Ariadne sessions and PR
review sessions.

#### Scenario: A page
- **WHEN** a user runs `session ls`
- **THEN** it lists one page

### Requirement: Columns of the session list
The columns of `session ls` SHALL be `id`, `title`, `status`, `task`, `seat`,
`agent`, `model`, `age` and `tokens`. `directory` is available with `--columns`.

#### Scenario: An Ariadne row
- **WHEN** a session is listed
- **THEN** its row keeps its agent, model and token columns

#### Scenario: A column by name
- **WHEN** a user selects `model` by its header name
- **THEN** the list shows it

### Requirement: Task read for the seat column
The `seat` column of `session ls` SHALL read the task behind each row.

#### Scenario: A row of a task
- **WHEN** a row has a task
- **THEN** the column comes from the task, and not from the DTO of the listing

### Requirement: Filters and pages of the session list
The filters and the paging of `session ls` SHALL follow
`http-api-event-stream-and-usage`.

#### Scenario: Every flag
- **WHEN** a user gives each session flag
- **THEN** each reaches its query parameter, `pull_request` its own

### Requirement: Date bounds of the session list
A date activity bound SHALL use the start of its UTC day for `--since` and the end
for `--until`.

#### Scenario: A date
- **WHEN** a user gives a date to `--since` or `--until`
- **THEN** the bound is the edge of that UTC day

### Requirement: End of the session table
The table SHALL end with `<shown> of <total> sessions` and a reusable next-page
command when the daemon returns a cursor.

#### Scenario: A next cursor
- **WHEN** the daemon returns a cursor
- **THEN** the command for the next page prints

#### Scenario: No cursor
- **WHEN** the daemon returns no cursor
- **THEN** no next-page command prints

### Requirement: All pages of the session list
`--all` SHALL follow every cursor into one table.

#### Scenario: Many pages
- **WHEN** a user gives `--all`
- **THEN** every page is read, and each session appears once

### Requirement: All with a cursor
`--all` SHALL NOT be combined with `--cursor`.

#### Scenario: Both flags
- **WHEN** a user gives `--all` and `--cursor`
- **THEN** the command line is refused

### Requirement: JSON of the session list
The JSON of `session ls` SHALL preserve the page object.

#### Scenario: A JSON listing
- **WHEN** a user lists sessions in JSON
- **THEN** the output is the page object

### Requirement: Quiet session list
The quiet output of `session ls` SHALL print its session ids.

#### Scenario: A quiet listing
- **WHEN** a user gives `-q`
- **THEN** it prints the ids

### Requirement: No session discover command
`session discover` SHALL NOT exist.

#### Scenario: The command
- **WHEN** a user runs `session discover`
- **THEN** it does not parse

### Requirement: Attach commands
`ariadne attach` and `task attach` SHALL open the console of the session that an
id names, revived first when it is gone.

#### Scenario: A gone session
- **WHEN** a user attaches to a session that is gone
- **THEN** it is revived, and its console opens

### Requirement: Whole id of an attach
A whole ID SHALL go to the daemon with no list read.

#### Scenario: A whole ID
- **WHEN** a user gives a whole ID
- **THEN** the CLI reads no list

### Requirement: Far session id
For a session, `far~TASK~SESSION` (`hosts`, "Far session IDs") SHALL also be a
whole ID.

#### Scenario: A far session id
- **WHEN** a user gives a far session ID
- **THEN** it resolves with no lookup

### Requirement: Revive of a finished task
A finished task whose worktree is gone SHALL revive its session.

#### Scenario: A finished task
- **WHEN** a user attaches to a finished task with no worktree
- **THEN** its session is revived

### Requirement: Full-screen console on a terminal
On a terminal, attach SHALL open the full-screen console with no flag, as these
rules define it:

```
sessions-terminals-and-logs, "Terminal modes of the console", "Stream of the
  console", "Start time on a turn divider", "Content of a run handle", "Two
  zones of the screen", "Enter in the input zone", "Cursor keys of the
  transcript", "Wheel scroll of the transcript", "Redraw at a resize",
  "Permission picker under its call", "Content of the input zone", "Printed
  format on leaving", "Detail of an open call step", "Raw view of a call",
  "Strip of subagent links", "Plan line above the input", "Notice rows of a
  turn", "Permission mark on a call row", "Two status rows", "Line of a block
  with no text"
```

#### Scenario: A terminal on both ends
- **WHEN** stdin and stdout are terminals
- **THEN** the full-screen console opens

### Requirement: Line protocol when redirected
With stdin or stdout redirected, attach SHALL be the plain line protocol over
the trajectory stream (`trajectory`, "Frames of the trajectory stream"): one
`kind · summary` line for each finished item, the numbered options of a
permission that waits, and one prompt for each line read.

#### Scenario: A piped console
- **WHEN** the console is piped
- **THEN** it prints a line for each finished item, and sends each line as a
  prompt

### Requirement: Number answers a permission
In the line protocol, a number SHALL answer the permission that waits.

#### Scenario: A waiting permission
- **WHEN** a permission waits and a user types a number
- **THEN** the option with that number is sent

### Requirement: Session send
`session send` SHALL post one line to that same console input.

#### Scenario: A sent line
- **WHEN** a user runs `session send` with an id and a text
- **THEN** the text goes to the console input of the session

### Requirement: End of a session that attach revived
A session that `attach` itself revived SHALL end with its console: when the console
closes, by leaving it or by SIGHUP or SIGTERM on Unix (console close on Windows),
`attach` reads the state of the session and kills it (`POST /v1/sessions/{id}/kill`)
when no turn runs and no message waits behind one.

#### Scenario: A closed console
- **GIVEN** no turn runs and no message waits
- **WHEN** the console of a revived session closes, on a terminal or on a piped
  stdin
- **THEN** the session is killed

#### Scenario: A signal
- **GIVEN** no turn runs and no message waits
- **WHEN** the console gets SIGHUP or SIGTERM, or its terminal closes
- **THEN** the revived session is killed

### Requirement: Revived session at work
With a turn running or a message waiting, `attach` SHALL leave the revived session
alone, and say how to kill it.

#### Scenario: A running turn
- **WHEN** the console closes while a turn runs or a message waits
- **THEN** the session stays

#### Scenario: A session that ended by itself
- **WHEN** the revived session has already ended
- **THEN** `attach` leaves it alone

### Requirement: Second console of a revived session
`attach` SHALL NOT check whether another console is open on the revived session, so
the reviving console ends it between turns even if a second console later attached.

#### Scenario: Two consoles
- **GIVEN** a second console attached to a revived session
- **WHEN** the reviving console closes between turns
- **THEN** the session ends

### Requirement: Sessions that attach does not end
A session that was live before the attach, and one revived by `session resume`, SHALL
never be ended this way.

#### Scenario: A live session
- **WHEN** the console of a session that was already live closes
- **THEN** the session stays

### Requirement: Typed turns in the logs
`session logs` and `task logs` SHALL print the typed turns of the trajectory
routes (`trajectory`, "Snapshot route", "Page of older turns", "Subagent query
of the trajectory", "Page of a turn's steps"), with local times.

#### Scenario: A log
- **WHEN** a user reads a log
- **THEN** it prints the turns with local times

#### Scenario: The query of the routes
- **WHEN** the client reads a trajectory page
- **THEN** it sends the route and the query that are given, and no empty field

### Requirement: Folded turn
Each turn of a log SHALL be its prompt, one activity line and its answer.

#### Scenario: A turn
- **WHEN** a log prints a turn
- **THEN** it has the prompt, one activity line and the answer

### Requirement: Attention of a folded turn
Under the prompt of a turn are the steps of its `attention`, and a log SHALL print
a line with the count `attention_more` when that is above zero.

#### Scenario: Hidden attention
- **WHEN** a turn has more attention than it shows
- **THEN** a line counts the rest

### Requirement: Steps of a log
`--steps` SHALL print each step of the turn under it, read from the steps route,
in place of the attention.

#### Scenario: A log with steps
- **WHEN** a user gives `--steps`
- **THEN** each step prints under its turn, and no count of hidden attention

### Requirement: Kind filter of a log
`--kind` SHALL keep the steps of the step kinds that it names.

#### Scenario: One kind
- **WHEN** a user names a kind
- **THEN** only the steps of that kind stay

### Requirement: Tail of a log
`--tail N` SHALL keep the last N turns, and read older pages until it has them.

#### Scenario: A tail past one page
- **WHEN** N is more than one page holds
- **THEN** the log reads older pages

### Requirement: Since filter of a log
`--since` SHALL keep the turns that started, ended or still run at or after its
instant, and the steps at or after it.

#### Scenario: A since instant
- **WHEN** a user gives `--since`
- **THEN** older turns and steps are left out

### Requirement: Filters on the attention of a log
`--kind` and `--since` SHALL narrow the attention that a folded turn shows, as
they narrow its steps.

#### Scenario: A kind on a folded turn
- **WHEN** a user gives `--kind` with no `--steps`
- **THEN** the attention is narrowed too

### Requirement: JSON of a log
`--format json` SHALL print one typed turn in each line. With `--steps` the turn
carries all its steps; without it, `earlier_steps` counts them.

#### Scenario: A JSON log
- **WHEN** a user reads a log in JSON
- **THEN** each line is one typed turn

### Requirement: Follow of a log
`-f` SHALL follow the trajectory stream, with snapshots of 50 turns.

#### Scenario: A followed log
- **WHEN** a user gives `-f`
- **THEN** the log follows the stream

#### Scenario: A view of updates
- **WHEN** an update arrives
- **THEN** the view applies each op to its snapshot

### Requirement: Older turns at the start of a follow
At the start, a follow SHALL read older pages as far as `--tail` and `--since`
reach.

#### Scenario: A follow with a tail
- **WHEN** a follow starts with `--tail`
- **THEN** it reads the older turns that the tail reaches, and leaves out the rest

### Requirement: Each item one time
A follow SHALL print each finished item one time: a prompt when its turn opens, a
step when it is settled, and the activity line and answer when the turn closes.

#### Scenario: Snapshots that overlap
- **WHEN** two snapshots hold one item
- **THEN** it prints once

#### Scenario: A step that changes
- **WHEN** a step still changes
- **THEN** it prints only once it stops changing

#### Scenario: A step before its turn closes
- **WHEN** an update closes a turn after a step
- **THEN** the step shows before the close

### Requirement: JSON of a follow
With `--format json`, a follow SHALL print the typed turn when it closes, in one
line, with all its steps under `--steps`.

#### Scenario: A JSON follow with steps
- **WHEN** a turn closes during a JSON follow with `--steps`
- **THEN** one line has the turn and its steps

### Requirement: Reconnect of a follow
A dropped stream, a `resync` and a skipped revision SHALL reconnect the follow.

#### Scenario: A skipped revision
- **WHEN** an update skips a revision
- **THEN** the view refuses it, changes nothing, and reconnects

### Requirement: Turns that passed while the stream was down
After a reconnect, a follow SHALL read older pages until it reaches a turn that it
has seen, so that a turn that opened and closed while the stream was down prints
too.

#### Scenario: A turn during the outage
- **WHEN** a turn came and went while the stream was down
- **THEN** it prints after the reconnect

### Requirement: Stored steps after a reconnect
The follow SHALL also read the stored steps of each turn with a permission or a
question that it printed while it waited, so that a close that came while the
stream was down prints too.

#### Scenario: A question closed during the outage
- **WHEN** a printed question closes while the stream is down
- **THEN** its close prints after the reconnect

### Requirement: Only what was not printed
After a reconnect, a follow SHALL print only what was not printed.

#### Scenario: A reconnect
- **WHEN** a follow reconnects
- **THEN** no item prints a second time

### Requirement: Step before the header of its turn
The daemon sends the steps of a revision before the header of a turn that they
open, as the note of `session_start` before its turn. The view and the follower
SHALL keep such a step until its turn comes, and it prints under that turn, open
or closed, in text, JSON and the piped console.

#### Scenario: A starting session
- **WHEN** the first step of a session arrives before its turn
- **THEN** it prints under the turn, in text, JSON and the piped console

#### Scenario: A turn that comes closed
- **WHEN** the header of the turn comes closed
- **THEN** the step still prints in it

### Requirement: Close after its turn closed
A close that comes on the live stream after its turn closed SHALL print too, from
the step that the update sends.

#### Scenario: A late question close
- **WHEN** a question closes on the live stream after its turn closed
- **THEN** its close prints

#### Scenario: An answer on a closed turn
- **WHEN** an answer arrives for a closed turn
- **THEN** the view takes that step out of the attention

### Requirement: Line of a late close
A close after its turn closed SHALL print whole, under a line that names its turn
by time and prompt.

#### Scenario: The owner line
- **WHEN** a late close prints
- **THEN** a line names the turn by its time and the start of its prompt

### Requirement: Late diagnosis
A diagnosis that comes after its error SHALL print once, as a `diagnosis:` line
under it.

#### Scenario: A diagnosis after a printed error
- **WHEN** a diagnosis arrives after the error printed
- **THEN** it prints once

### Requirement: End of a follow
A follow SHALL end when the session is no longer live and no turn runs.

#### Scenario: An ended session
- **WHEN** the session is not live and no turn runs
- **THEN** the follow ends

### Requirement: Permission number in a piped console
A piped console SHALL answer with a number only the permission that waits when the
line is read, and only once.

#### Scenario: A permission that another client answered
- **WHEN** a number arrives after another client answered the permission
- **THEN** the number is a prompt

### Requirement: Other lines of a piped console
In a piped console, any other line SHALL be a prompt.

#### Scenario: A text line
- **WHEN** a line is no answer to a waiting permission
- **THEN** it is sent as a prompt

### Requirement: Context window in session inspect
`session inspect` SHALL show a reported context window as `<used> / <size>` with
the compact token spelling.

#### Scenario: A reported window
- **WHEN** the agent reported a context window
- **THEN** the block shows compact token counts

### Requirement: No context line with no report
`session inspect` SHALL show no context line when the agent has not reported one.

#### Scenario: No report
- **WHEN** the agent reported no window
- **THEN** the block has no context line

### Requirement: Replaced session in session inspect
`session inspect` SHALL print `continues`, the session that a switch replaced, or
a dash.

#### Scenario: A session with no predecessor
- **WHEN** no switch replaced a session
- **THEN** `continues` is a dash

### Requirement: Session switch
`session switch <id> --model AGENT:MODEL [--effort EFFORT]` SHALL switch the
session to a new conversation on the requested pin, preserving its seat.

#### Scenario: A switch
- **WHEN** a user switches a session
- **THEN** the CLI posts the pin and returns the new session

### Requirement: Default values of a switch
`session switch` SHALL refuse `--model default` locally.

#### Scenario: A default model
- **WHEN** a user gives `--model default`
- **THEN** it is refused locally

### Requirement: Default effort of a switch
`--effort default` of `session switch` SHALL leave the effort unpinned.

#### Scenario: A default effort
- **WHEN** a user gives `--effort default`
- **THEN** the command is accepted with no pinned effort

### Requirement: Output of a switch
`session switch` SHALL print the new session id and pin, or the full DTO with
`--format json`.

#### Scenario: A switched session
- **WHEN** a switch succeeds
- **THEN** it prints the new id and pin

### Requirement: Daemon refusal of a switch
`session switch` SHALL print the refusals of the daemon whole.

#### Scenario: A refused switch
- **WHEN** the daemon refuses a switch
- **THEN** its refusal prints whole

### Requirement: Session resume
`session resume <id>` SHALL revive an ended session on a fresh agent process, the
same conversation.

#### Scenario: An ended session
- **WHEN** a user resumes an ended session
- **THEN** the same conversation runs on a new process

### Requirement: Relaunch notice of a resume
`session resume` SHALL say whether a relaunch was needed.

#### Scenario: A live session
- **WHEN** no relaunch was needed
- **THEN** the command says so

### Requirement: Session kill
`session kill <id>` SHALL kill the agent process of the session and retire the
row, behind the usual confirmation.

#### Scenario: A confirmed kill
- **WHEN** a user confirms the kill
- **THEN** the process is killed and the row retired

### Requirement: AI permission commands
`ariadne permissions ai` SHALL manage the AI permission model behind the `ai`
permission mode (`the-ai-permission-mode`).

#### Scenario: Every verb
- **WHEN** each `permissions ai` verb is parsed
- **THEN** all parse

### Requirement: Permissions group help
`ariadne permissions` SHALL print the group help, and accept no flat command.

#### Scenario: A former flat command
- **WHEN** a user runs a former flat command
- **THEN** it is refused

### Requirement: Show of the AI permission model
`show` SHALL be a key-value block of the whole status: the gateway and the model
in use, their `source` (`own` or `default`), the thresholds, the state and the
reason of an `unavailable` one.

#### Scenario: A show
- **WHEN** a user runs `permissions ai show`
- **THEN** it prints the gateway, the model, the source, the state and the reason

### Requirement: JSON of the AI permission show
`--format json` of `permissions ai show` SHALL print the DTO unchanged.

#### Scenario: A show in JSON
- **WHEN** a user shows the status in JSON
- **THEN** it prints the DTO

### Requirement: Enable and disable of the AI permission model
`enable` and `disable` SHALL turn the model on and off.

#### Scenario: An enable
- **WHEN** a user runs `enable`
- **THEN** the CLI sends `enabled: true` and nothing else

### Requirement: Set of the AI permission model
`set` SHALL change `--gateway`, `--model`, `--allow-threshold` or
`--deny-threshold`.

#### Scenario: A gateway and a model
- **WHEN** a user sets both
- **THEN** the CLI sends those two fields and nothing else

#### Scenario: Thresholds
- **WHEN** a user sets both thresholds
- **THEN** the CLI sends those two fields and nothing else

### Requirement: Use of the default model
`--use-default` of `set` SHALL clear the own gateway and model, and takes neither
`--gateway` nor `--model`.

#### Scenario: Back to the default
- **WHEN** a user gives `--use-default`
- **THEN** the CLI sends two nulls

### Requirement: Flags of a set
`set` SHALL require at least one flag.

#### Scenario: No flag
- **WHEN** a user runs `set` with no flag
- **THEN** it is a usage error

### Requirement: Only the given fields
Only the flags that are given to `set` SHALL reach the daemon.

#### Scenario: One flag
- **WHEN** a user gives one flag
- **THEN** the daemon gets that field alone

### Requirement: State after a change
`enable`, `disable` and `set` SHALL each end at once on the state that the daemon
answers.

#### Scenario: A change
- **WHEN** a change succeeds
- **THEN** the command prints the state and its reason

### Requirement: Local refusal of a bad threshold
A bad threshold SHALL be refused locally, in the words that the daemon would use,
before anything is sent.

#### Scenario: A bad threshold
- **WHEN** a user gives a bad threshold
- **THEN** it is refused, and nothing is sent

### Requirement: Refusal of a model that cannot answer
The refusal of the daemon of a model that cannot answer SHALL survive whole.

#### Scenario: A refused enable
- **WHEN** the daemon refuses the model
- **THEN** `enable` prints why

### Requirement: Hint of a disabled model
An `ai_disabled` refusal, on `permissions` and on
`repo add|update --permission-mode ai` alike, SHALL carry the hint
`run ariadne permissions ai enable`.

#### Scenario: A test on a disabled model
- **WHEN** the daemon answers `ai_disabled`
- **THEN** its message stays, and the hint is added

#### Scenario: A repository in ai mode
- **WHEN** `repo update --permission-mode ai` gets `ai_disabled`
- **THEN** the error carries the command that answers it

### Requirement: Local writes of AI permission settings
`enable`, `disable` and `set` SHALL be written on `local`, which syncs them to
every host (`hosts`, "AI permission settings push").

#### Scenario: A set on a named host
- **WHEN** a user runs `set` on a named host
- **THEN** it is refused

### Requirement: AI permission show on every host
`permissions ai show --host all` SHALL print one block for each ready host, in
registry order, headed by its name, with a warning for each host that fails, as
every read that each host answers does (see "Single reads on all hosts").

#### Scenario: Every host
- **WHEN** a user shows the status with `--host all`
- **THEN** it prints a block for each host

### Requirement: AI permission test
`ariadne permissions ai test` SHALL send one request to the AI permission model
without selecting or recording an approval, with these flags:

```
--tool <title> [--kind <K>] --input <json> [--option <name>]...
[--location <path>]... [--workspace <dir>]
```

#### Scenario: A test request
- **WHEN** a user runs a test
- **THEN** the request parses, and no approval is recorded

### Requirement: Tool title of a test
`--tool` SHALL be the tool call title that the model sees, not the tool name.

#### Scenario: A titled call
- **WHEN** a user gives `--tool`
- **THEN** the model sees it as the title

### Requirement: Invalid input of a test
`permissions ai test` SHALL refuse invalid input JSON locally.

#### Scenario: Bad JSON
- **WHEN** `--input` is not JSON
- **THEN** it is refused locally

### Requirement: Output of a test
`permissions ai test` SHALL print one score line for people, and the response
unchanged with `--format json`.

#### Scenario: A test for a person
- **WHEN** a test answers
- **THEN** one score line prints and names no answer

### Requirement: AI permission model in doctor
`ariadne doctor` SHALL report the AI permission model next to the own environment
of the daemon (see "Doctor report of agents").

#### Scenario: A doctor run
- **WHEN** a user runs `doctor`
- **THEN** the report has `ai permissions`

### Requirement: No failure on the AI permission model
The AI permission model SHALL never fail the `doctor` report, since `ai` is one
permission mode among four: `ai permissions` is `ok` for `disabled` and `ready`,
and a warning with the reason for `unavailable`.

#### Scenario: Each state
- **WHEN** the model is disabled, ready or unavailable
- **THEN** the report does not fail

### Requirement: Model that doctor judges
`doctor` SHALL judge the model in use (`the-ai-permission-mode`, "Own selection
in use", "Default decision model in use"), and say when that is the default.

#### Scenario: The default model
- **WHEN** the model in use is the default
- **THEN** the report says so

### Requirement: Command telemetry
Every command SHALL export one command count and duration to the OTLP endpoints of
the daemon. The count has its command path and outcome.

#### Scenario: A finished command
- **WHEN** a command ends
- **THEN** one count and one duration are exported

### Requirement: Telemetry logs
Warnings and errors of a command SHALL export as OTLP logs.

#### Scenario: A warning
- **WHEN** a command warns
- **THEN** the warning is exported as a log

### Requirement: Telemetry switch
`ARIADNE_TELEMETRY=off` SHALL disable this pipeline.

#### Scenario: Telemetry off
- **WHEN** the variable is `off`
- **THEN** nothing is exported

### Requirement: No prompt in telemetry
Prompt and message values SHALL never enter telemetry.

#### Scenario: A send of a prompt
- **WHEN** a user sends a prompt
- **THEN** no signal has its text

### Requirement: Flush at exit
An exit SHALL flush both signals within 250 ms.

#### Scenario: An exit
- **WHEN** a command exits
- **THEN** the flush takes 250 ms at most

### Requirement: Periodic export of long commands
`mcp serve` and `attach` SHALL export every 30 seconds.

#### Scenario: A long attach
- **WHEN** a user stays attached
- **THEN** telemetry is exported every 30 seconds

### Requirement: Telemetry of daemon start
`daemon start` SHALL export nothing until its daemon answers.

#### Scenario: A daemon that does not answer yet
- **WHEN** the daemon does not answer yet
- **THEN** `daemon start` exports nothing

### Requirement: Learned permissions command
`ariadne permissions learned` SHALL list, show, remove and widen or narrow learned
permissions.

#### Scenario: The verbs
- **WHEN** the `learned` verbs are parsed
- **THEN** list, show and remove parse

### Requirement: Columns of the learned list
`list` SHALL show the columns id, repository, tool, level, family, key, scope,
target, selected, ai, created and updated. It has no source column.

#### Scenario: A listed row
- **WHEN** a user lists learned permissions
- **THEN** each row has the level, the family, the key and the scope

### Requirement: AI column of the learned list
The AI column SHALL show the label and danger to four decimal places, or a dash
where the model did not score the row.

#### Scenario: A row with no score
- **WHEN** the model did not score a row
- **THEN** its AI column is a dash

### Requirement: Show of a learned permission
`show` SHALL print every field: the level, the family, the key, the risk tags and
the scope among them, and the JSON fields pretty-printed, the raw input in the
tool call included.

#### Scenario: A shown row
- **WHEN** a user shows a row
- **THEN** it has the new fields and the raw input

### Requirement: Scope command of a learned permission
`scope <id> <all|repository>` SHALL send the chosen scope to `PUT
/v1/permissions/learned/{id}` (`http-api-event-stream-and-usage`, "Scope write
of a learned permission") and print the updated row.

#### Scenario: A widened row
- **WHEN** a user gives the scope `all`
- **THEN** the CLI sends `{"scope": "all"}` and nothing else

### Requirement: Local refusal of a scope
A scope that is neither `all` nor `repository` SHALL be refused locally, before
anything is sent.

#### Scenario: Another word
- **WHEN** a user gives another scope word
- **THEN** it is refused, and nothing is sent

### Requirement: Daemon refusal of a scope
The own refusal of the daemon of an unknown id or a bad scope SHALL print whole.

#### Scenario: An unknown id
- **WHEN** the daemon refuses an unknown id
- **THEN** its refusal prints whole

### Requirement: No add or edit of learned permissions
There SHALL be no `add` or `edit` of learned permissions.

#### Scenario: An add
- **WHEN** a user runs `learned add` or `learned edit`
- **THEN** it does not parse

### Requirement: Repository of a learned command
A repository of the learned commands MAY be an id or a path, and a caller SHALL
NOT be required to use one of the two forms.

#### Scenario: A path
- **WHEN** a user names a repository by its path
- **THEN** the form is no error

### Requirement: JSON of the learned verbs
Every verb of `permissions learned` SHALL support JSON.

#### Scenario: A JSON verb
- **WHEN** a user runs a verb with `--format json`
- **THEN** it prints JSON

### Requirement: Query command
`ariadne query EXPR [--at RFC3339|SPAN | --since RFC3339|SPAN [--step SPAN]]`
SHALL evaluate a PromQL expression through the Prometheus API of the daemon
(`telemetry-query-apis`, "Instant query of the command", "Table of a query
result", "Removal of the stats command").

#### Scenario: Instant and range flags
- **WHEN** a user gives `--at`, or `--since` with `--step`
- **THEN** the command parses

#### Scenario: Flags that conflict
- **WHEN** a user gives `--at` with `--since`, or `--step` without `--since`
- **THEN** the command is refused

### Requirement: Query as a listing
`query` is a listing: it SHALL take the table flags, and `--format json` prints the
answer of the daemon whole.

#### Scenario: A JSON query
- **WHEN** a user gives `--format json`
- **THEN** the whole answer prints

### Requirement: No stats command
`ariadne stats` SHALL NOT exist: it is removed.

#### Scenario: The command
- **WHEN** a user runs `ariadne stats`
- **THEN** it does not parse

### Requirement: Workflow catalog commands
`ariadne workflow` SHALL manage the workflow catalog (`workflows`) the way
`ariadne skill` manages skills.

#### Scenario: Every verb
- **WHEN** each `workflow` verb is parsed
- **THEN** all parse and are classified

#### Scenario: Flags of the verbs
- **WHEN** the help of the verbs is read
- **THEN** `--format` and the listing flags are where they are honored, with
  `workflow ls` a listing and `workflow show` paged

### Requirement: Workflow list
`ls` SHALL list every workflow, shipped and written, with its `name` column marked
`builtin` with the shared `yes` and `no` wording, and its `columns` column the titles of
its steps joined with ` → `.

#### Scenario: A listing
- **WHEN** a user lists workflows
- **THEN** a built-in is marked, and the column titles are joined

### Requirement: Workflow show
`show` SHALL print the document whole, through `$PAGER` as `task diff` does.

#### Scenario: A shown workflow
- **WHEN** a user shows a workflow
- **THEN** its document prints in the pager

### Requirement: JSON of a workflow show
`--format json` of `workflow show` SHALL print the DTO.

#### Scenario: A JSON show
- **WHEN** a user shows a workflow in JSON
- **THEN** the DTO prints

### Requirement: Document of a workflow write
`create --file <path>|-` and `update --file <path>|-` SHALL read the document from
`--file`, or from stdin where none is named or where `-` names it, and send
`{document}`.

#### Scenario: A file and stdin
- **WHEN** a user creates from a file or from stdin
- **THEN** the CLI sends the document whole and nothing else

### Requirement: Reset and removal of a workflow
`reset` SHALL put a shipped workflow back on the text that Ariadne ships, and `rm`
SHALL delete one of the user's own, each behind the usual confirmation.

#### Scenario: A reset
- **WHEN** a user confirms a reset of a shipped workflow
- **THEN** it has the shipped text again

### Requirement: Workflow check
`check --file <path>|-` SHALL post the document to the parse route without saving
it anywhere.

#### Scenario: A checked document
- **WHEN** a user checks a document
- **THEN** nothing is saved

### Requirement: Columns of a checked workflow
`check` SHALL print the columns of a document that parses.

#### Scenario: A good document
- **WHEN** the document parses
- **THEN** its columns print

### Requirement: Invalid workflow of a check
`check` SHALL read a `workflow_invalid` refusal of the daemon apart from the rest,
the line of its `details` beside the sentence, as `line <N>: <message>`, as a
usage error.

#### Scenario: A refused document
- **WHEN** the daemon answers `workflow_invalid`
- **THEN** the line number prints with the message, and the exit is a usage error

### Requirement: Other refusals of workflow commands
Every other refusal of the daemon of a workflow command SHALL print whole, the way
that of any other command does.

#### Scenario: Another refusal
- **WHEN** the daemon refuses a workflow command for another reason
- **THEN** the refusal prints whole

### Requirement: Default workflow of a repository
`repo add --workflow <name>` and `repo update --workflow <name>` SHALL set the own
default of a repository, which `repo ls` and `repo inspect` show.

#### Scenario: A default
- **WHEN** a user gives `repo add --workflow`
- **THEN** the CLI sends `default_workflow`, and `repo ls` shows it

### Requirement: Completion of a workflow name
`task create --workflow` and the `repo` `--workflow` flags SHALL complete the
name against `GET /v1/workflows`.

#### Scenario: A completion
- **WHEN** a user completes a workflow name
- **THEN** the names come from the daemon

### Requirement: Repository removal
`repo rm` SHALL delete a registered repository, behind the usual confirmation.

#### Scenario: A confirmed removal
- **WHEN** a user confirms `repo rm`
- **THEN** the repository is removed

### Requirement: Agent slot of a task
A task SHALL be staffed with `--agent STEP[:SKILLS]=MODEL[@EFFORT]`, repeatable,
one for each column, sent as `agents`. `SKILLS` is comma-separated.

#### Scenario: A full slot
- **WHEN** a user gives a column, skills, a model and an effort
- **THEN** each part reaches the daemon as one `agents` entry

### Requirement: Default skills of a slot
`SKILLS` MAY be left out of an agent slot, and the column SHALL then stage its own.

#### Scenario: No skills
- **WHEN** a slot names no skills
- **THEN** the column takes its own

### Requirement: Staffing update of a task
`task update --agent` SHALL replace the whole staffing of the task.

#### Scenario: An update with agents
- **WHEN** a user gives `--agent` to `task update`
- **THEN** the whole staffing is replaced

#### Scenario: Flags that were given
- **WHEN** a user updates a task
- **THEN** only the given flags reach the daemon

### Requirement: No model flags on a task update
`task update` SHALL take no `--model` or `--effort` of its own: a pin belongs to
the agent of a column.

#### Scenario: A model on update
- **WHEN** a user gives `task update --model` or `--effort`
- **THEN** it does not parse

### Requirement: No author and reviewer flags
There SHALL be no `--author`, `--reviewer` or `--no-reviewer`.

#### Scenario: An author flag
- **WHEN** a user gives `--author`
- **THEN** it does not parse

### Requirement: No author or reviewer in help
No help text SHALL name an author or a reviewer. Only the help of a command that
reads or sets the landing of a repository names a landing (see "Repository
options on the command line").

#### Scenario: Every help screen
- **WHEN** every help screen is read
- **THEN** none names an author or a reviewer
- **AND** no help screen of a `task` command or of a `workflow` command has a
  `--landing` flag

### Requirement: Step column of the task list
`task ls` SHALL carry a `step` column after `status`.

#### Scenario: A task list
- **WHEN** a user lists tasks
- **THEN** `step` follows `status`

### Requirement: Step filter of the task list
`--step <id>` SHALL narrow the task list to that column, on the client, the way
every filter that the own listing of the daemon does not know narrows elsewhere in
this tree.

#### Scenario: A step filter
- **WHEN** a user gives `--step`
- **THEN** the list has only the tasks of that column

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

### Requirement: Columns in the task history
`task history` SHALL paint the column that a move left and the one that it entered
beside the from and to statuses.

#### Scenario: A move between columns
- **WHEN** a transition crosses columns
- **THEN** its row paints both columns

### Requirement: Task cancel
`task cancel` SHALL cancel a task, behind the usual confirmation.

#### Scenario: A confirmed cancel
- **WHEN** a user confirms the cancel
- **THEN** the task is cancelled

### Requirement: Task retry
`task retry` SHALL retry a failed task.

#### Scenario: A failed task
- **WHEN** a user retries it
- **THEN** the task runs again

### Requirement: Task diff
`task diff` SHALL show the diff of the task branch against its base, or the diff
of the request that a review or babysit task works on
(`http-api-event-stream-and-usage`).

#### Scenario: A task branch
- **WHEN** a user runs `task diff`
- **THEN** it shows the diff of the branch against its base

### Requirement: Display of a task diff
`task diff` SHALL color and page the diff on a terminal, and print the bytes of the
daemon alone in a pipe.

#### Scenario: A pipe
- **WHEN** the output is a pipe
- **THEN** it has the bytes of the daemon alone

### Requirement: Attach to a column
`task attach --step <id>` SHALL open the console of the agent of that column, live
or revived, whether or not it is the current column of the task.

#### Scenario: A named column
- **WHEN** a user attaches with `--step`
- **THEN** the session of that column opens

### Requirement: Session of the current column
With no `--step`, `task attach`, `ariadne attach` and `task logs` SHALL resolve
the current column of the task first and pick the session of the agent of that
column, live or revived, however the sessions of the left columns are listed (on
a parallel step, see "Attach during a wait").

#### Scenario: A left column listed first
- **WHEN** two columns have live sessions and the left column is listed first
- **THEN** attach, logs and revive pick the session of the current column

### Requirement: Seat values
`--seat` SHALL take `orchestrator`, `agent`, `reviewer` or `keeper` wherever a seat
is.

#### Scenario: Each seat word
- **WHEN** a user gives a seat word
- **THEN** it parses

### Requirement: Agent seat of the session list
`session ls --seat agent` SHALL list every column session.

#### Scenario: Agent sessions
- **WHEN** a user filters by the agent seat
- **THEN** the list has every column session

### Requirement: Six statuses of a filter
A status filter SHALL take the six statuses of `goal-and-task-lifecycle` and no
other word.

#### Scenario: Another word
- **WHEN** a status filter gets a word that is no status
- **THEN** it is refused

### Requirement: Review of a request
`pr review <repo> <number> --model AGENT:MODEL [--effort E] [--skill S]...
[--attach]` SHALL ask Ariadne to review a request of your own
(`reviewing-a-request`).

#### Scenario: An ask
- **WHEN** a user asks for a review with a pin
- **THEN** the CLI sends the ask body with its pin whole

### Requirement: Model of a review ask
`--model` of `pr review` SHALL take the spelling that every other `--model` takes,
and SHALL refuse `default`, since a review pins a model of its own.

#### Scenario: A default model
- **WHEN** a user gives `--model default`
- **THEN** it is refused

### Requirement: Required model of a review
`--model` SHALL be required with neither `--stop` nor `--again`: there is no
repository pin to fall back to, so leaving it out is a usage error that names
`--model`.

#### Scenario: No model and no stop
- **WHEN** a user asks with no `--model` and no `--stop`
- **THEN** the command is refused and names `--model`

### Requirement: Attach of a review
`--attach` SHALL wait for the review session to start and open its console, with
`ariadne attach`.

#### Scenario: An attached review
- **WHEN** a user gives `--attach`
- **THEN** the console of the review opens when its session starts

### Requirement: Stop of a review
`pr review <repo> <number> --stop` SHALL send `{asked: false}` alone.

#### Scenario: A stop
- **WHEN** a user stops a review
- **THEN** the CLI sends the stop body alone

### Requirement: Stop with asking flags
`--stop` SHALL conflict with `--model`, `--effort`, `--skill` and `--attach`.

#### Scenario: A stop with a model
- **WHEN** a user gives `--stop` with an asking flag
- **THEN** the command is refused

### Requirement: Output of a review command
`pr review` SHALL print one styled mutation line, the request id with `-q`, and the
DTO with `--format json`.

#### Scenario: A quiet ask
- **WHEN** a user gives `-q`
- **THEN** it prints the request id

### Requirement: Review again
`pr review <repo> <number> --again` SHALL post an empty body to the round route
(`reviewing-a-request`, "Answer of the round route").

#### Scenario: Another round
- **WHEN** a user gives `--again`
- **THEN** the CLI posts an empty round request

### Requirement: Again with other flags
`--again` SHALL conflict with `--model`, `--effort`, `--skill`, `--attach` and
`--stop`.

#### Scenario: Again with a model
- **WHEN** a user gives `--again` with an asking flag
- **THEN** the command is refused

### Requirement: Search of requests
`pr search --repo <repo> <query>` SHALL search the last fetched open requests of
that enabled repository that are not yours.

#### Scenario: A search
- **WHEN** a user searches a repository
- **THEN** the result has no request of the user

#### Scenario: The list columns
- **WHEN** a user lists requests
- **THEN** `pr ls` shows the branches and the session

### Requirement: Refresh of requests
`pr refresh [--repo <repo>]` SHALL request a fetch for the requests of that
repository, or of every enabled repository where none is named.

#### Scenario: One repository
- **WHEN** a user names a repository
- **THEN** its requests are fetched

### Requirement: Return of a refresh
`pr refresh` SHALL return after the fetch wakes, so a following `pr ls` can still
show the previous list.

#### Scenario: A list right after
- **WHEN** a user lists right after a refresh
- **THEN** the previous list is no error

### Requirement: Host selection
`--host local|NAME|all` SHALL select the host that a command runs on.

#### Scenario: A named host
- **WHEN** a user gives `--host` with a name
- **THEN** the command runs on that host

### Requirement: Host value that looks like an address
A `--host` value with `/`, `:`, `.` or `@`, or that starts with `~`, looks like an
address: it SHALL be refused, and the refusal names `--endpoint`.

#### Scenario: An address
- **WHEN** a user gives an address to `--host`
- **THEN** it is refused, and the refusal names `--endpoint`

### Requirement: Host registry of the CLI
The CLI SHALL read the host registry from `GET /v1/hosts` on the local daemon
(`hosts`, "Host list route").

#### Scenario: A named host
- **WHEN** a command names a host
- **THEN** the CLI reads the registry of the local daemon

### Requirement: Help of the host flag
The help of `--host` SHALL name `local`, a host name and `all`, and say that `all`
is for reads.

#### Scenario: A read of the help
- **WHEN** a user reads the help of `--host`
- **THEN** it names the three values and says that `all` is for reads

### Requirement: Endpoint of local
`local` SHALL keep the endpoint that the CLI resolved.

#### Scenario: The local host
- **WHEN** a user gives `--host local`
- **THEN** the command uses the resolved endpoint

### Requirement: Endpoint of a named host
A named host SHALL be reached on the `endpoint` of its registry row.

#### Scenario: A named host
- **WHEN** a command runs on a named host
- **THEN** it uses the endpoint of the row

### Requirement: Unknown host name
An unknown host name SHALL be a usage error that names each configured host with
its status, even for a local-only command.

#### Scenario: A wrong name
- **WHEN** a user names a host that is not there
- **THEN** the error lists the hosts with their statuses

### Requirement: Host that is not ready
A host that is not `ready` SHALL be a usage error with its status and its error,
before any local-only command guard.

#### Scenario: A down host
- **WHEN** a command names a host that is down
- **THEN** the error has its status and error

### Requirement: Local-only command with all
A local-only command SHALL refuse `all` before registry access, even when the local
daemon is down.

#### Scenario: A daemon that is down
- **WHEN** a local-only command gets `--host all` with the daemon down
- **THEN** it is refused

### Requirement: Local-only command with no registry
If registry access fails, a local-only command SHALL still refuse a named host with
its usage message.

#### Scenario: A failed registry read
- **WHEN** the registry cannot be read and a local-only command names a host
- **THEN** it refuses with its usage message

### Requirement: Spelling of a host status
Each status in a message or a warning SHALL be lowercase, as the registry spells
it.

#### Scenario: A warning
- **WHEN** a warning names a status
- **THEN** it is lowercase

### Requirement: Kind of each command path
Each command path SHALL declare one kind in one table of the CLI. The kind never
comes from the last word of the path.

#### Scenario: Every command
- **WHEN** the kinds are checked
- **THEN** every command declares one kind

### Requirement: Command kinds
The kinds of a command SHALL be those of this list:

```
a list
a read of one ID
a read that every host answers: version, doctor, completions, forge tunnel with
  no argument, workflow check, permissions ai test, permissions ai show,
  daemon status, models show, ai-gateway models, ai-gateway default with no
  arguments, skill get, skill inspect, workflow show
a stream: events, session logs, task logs, daemon logs
a write
a host-owned write: repo add, repo update, repo rm
local only
```

#### Scenario: A read that every host answers
- **WHEN** the kind of such a read is checked
- **THEN** it is not a write

#### Scenario: A bare tunnel
- **WHEN** `forge tunnel` has no argument
- **THEN** it is a read, and a tunnel switch is a synced setting

### Requirement: Synced settings that are local only
These commands SHALL be local only, and `local` writes them and syncs them to
every host (`hosts`, "Refused synced-setting commands on a host"):

```
forge tunnel on|off, models rank|enable|disable, dashboard set|rm|reset,
agent install|upgrade|uninstall (agent-install, "Local-only agent commands"),
ai-gateway add|edit|rm, ai-gateway coding ls|add|rm,
ai-gateway default GATEWAY MODEL, ai-gateway default --clear (ai-gateways)
```

#### Scenario: The default decision model
- **WHEN** a user reads, sets or clears the default pair
- **THEN** it works on `local`, and a write to another host is refused

#### Scenario: The coding models
- **WHEN** a user shows, adds or removes a coding model
- **THEN** it works on `local`, and writes nothing for a model that is not
  selected or for another host

### Requirement: List on all hosts
With `all`, the CLI SHALL read a list from each ready host at the same time, and
print one list in registry order (see "Form of a list on all hosts").

#### Scenario: Two ready hosts
- **WHEN** a user lists with `--host all`
- **THEN** both hosts are read at the same time, and one list prints

### Requirement: Failed host of a list
A host that is not ready, has no endpoint or fails SHALL get one warning on stderr,
and the list succeeds while one host answers.

#### Scenario: A down host
- **WHEN** one host is down or has no endpoint
- **THEN** it gets one warning, and the list succeeds

### Requirement: Single reads on all hosts kind
A read that is not a list SHALL follow "Single reads on all hosts".

#### Scenario: A read of one ID
- **WHEN** a user reads one ID with `--host all`
- **THEN** it follows the rules of single reads

### Requirement: Merged watch on all hosts
Watched task, session and PR lists SHALL redraw one merged table after events
from any ready host.

#### Scenario: An event of one host
- **WHEN** a ready host sends an event
- **THEN** the merged table is drawn again

### Requirement: Merged watch of attention
Watched attention SHALL redraw its merged view too.

#### Scenario: A merged view
- **WHEN** a ready host sends an event
- **THEN** the merged attention view is drawn again, before the streams end

### Requirement: Followers on all hosts
Event and daemon log followers SHALL run concurrently across ready hosts.

#### Scenario: Two streams
- **WHEN** two hosts stream
- **THEN** both host names appear before either stream closes

### Requirement: Host name of a followed line
Each output line of a follower SHALL name its host.

#### Scenario: A log line
- **WHEN** a followed line prints
- **THEN** it names its host

### Requirement: Host field of a followed event
The JSON events of a follower SHALL carry a `host` field.

#### Scenario: A JSON event
- **WHEN** an event prints in JSON
- **THEN** it has `host`

### Requirement: Host of a log follower
Task and session log followers SHALL select the host that has the ID.

#### Scenario: A session on a far host
- **WHEN** a user follows its log with `--host all`
- **THEN** the follower reads that host

### Requirement: Warning for a lost host
A host that is unavailable at startup, or dropped during following, SHALL get one
warning.

#### Scenario: A dropped host
- **WHEN** a stream of a host drops
- **THEN** one warning prints

### Requirement: Failed snapshot of a watched host
A failed watch snapshot SHALL retire that host before the next redraw.

#### Scenario: A failed snapshot
- **WHEN** a snapshot of a host fails
- **THEN** no more requests go to that host

### Requirement: No second warning for a retired host
The later stream disconnect of a retired host SHALL NOT print another warning.

#### Scenario: A disconnect after the failure
- **WHEN** the stream of the retired host disconnects
- **THEN** no second warning prints

### Requirement: Other hosts continue
Other hosts SHALL continue after one host is lost.

#### Scenario: A drop of one host
- **WHEN** one host drops
- **THEN** the others keep their streams

### Requirement: No reconnect of dropped hosts
Dropped hosts SHALL NOT be reconnected.

#### Scenario: A host that comes back
- **WHEN** a dropped host answers again
- **THEN** the follower does not connect to it

### Requirement: Interrupt of the followers
Ctrl-C SHALL cancel all followers and child processes.

#### Scenario: An interrupt
- **WHEN** a user presses Ctrl-C
- **THEN** every follower stops

### Requirement: Local registry alone
These forms of `--host all` SHALL work with only `local` in the registry.

#### Scenario: One host
- **WHEN** the registry has only `local`
- **THEN** each form works

### Requirement: Write with all
A write with `all` SHALL be refused, and the refusal names only the hosts that take
this write: each ready host, or `local` alone for a synced setting.

#### Scenario: A write of a synced setting
- **WHEN** a user writes a synced setting with `--host all`
- **THEN** the refusal names `local` alone

### Requirement: Form of a list on all hosts
A list with `all` SHALL have the form of the same list without `--host`, with one
table fitted across every host.

#### Scenario: Two hosts
- **WHEN** two ready hosts answer
- **THEN** one aligned table holds the rows of both

### Requirement: Host column of a list on all hosts
`HOST` SHALL be the first column of a list with `all`, also with `--columns`, and
with `local` alone.

#### Scenario: Selected columns
- **WHEN** a user selects columns with `--host all`
- **THEN** `HOST` stays first

#### Scenario: Local alone
- **WHEN** the registry has only `local`
- **THEN** the column and the field stay

### Requirement: Display of a list on all hosts
Color, terminal fit, `--no-trunc` and `-q` (IDs only) SHALL be those of the list
without `--host`.

#### Scenario: A quiet list
- **WHEN** a user gives `-q` with `--host all`
- **THEN** it prints only the IDs of every host

### Requirement: One summary of a list on all hosts
A summary line, such as `N of M sessions`, SHALL print one time and count every
host.

#### Scenario: Sessions of two hosts
- **WHEN** two hosts have sessions
- **THEN** one summary counts them, and it is no row

### Requirement: Attention on all hosts
`attention` SHALL keep its bullets, with a `host:` line on each item and
`--host NAME` on each command that it names.

#### Scenario: An item of a far host
- **WHEN** an item comes from a named host
- **THEN** its bullet names the host, and its command has `--host NAME`

### Requirement: Empty list on all hosts
A list that is empty on every host SHALL print its empty note one time.

#### Scenario: No rows
- **WHEN** every host has no rows
- **THEN** one empty note prints

### Requirement: Hints of a list on all hosts
The hint and the incomplete-read note of a host SHALL start with the host name, and
a `Next:` command adds `--host NAME`.

#### Scenario: A hint
- **WHEN** a host gives a hint
- **THEN** it names its host, and a legend prints one time

### Requirement: JSON of a list on all hosts
`--format json` SHALL keep the JSON form: an array stays an array and an object
stays an object, and each item has a `host` key.

#### Scenario: One host without a name
- **WHEN** the list is that of one host with no name
- **THEN** it prints as it was

### Requirement: Joined JSON object
In a JSON object of a list with `all`, arrays SHALL join, counts add up, and a flag
holds where it holds on every host.

#### Scenario: A summed total
- **WHEN** two hosts answer a page
- **THEN** `total` is the sum

### Requirement: Cursors of a list on all hosts
The `next_cursor` of `session ls` with `all` SHALL be an object with one cursor for
each host name.

#### Scenario: Two hosts with a next page
- **WHEN** both hosts have a next page
- **THEN** `next_cursor` has one cursor for each

### Requirement: Cursor flag with all
`--cursor` with `all` SHALL be a usage error that names `--host NAME`.

#### Scenario: A cursor with all
- **WHEN** a user gives `--cursor` with `--host all`
- **THEN** it is refused

### Requirement: Limit on all hosts
`--limit` SHALL apply to each host.

#### Scenario: A limit
- **WHEN** a user gives `--limit` with `--host all`
- **THEN** each host answers that many at most

### Requirement: Filter ID that no host has
When no host resolves the ID of a filter, the command SHALL fail as not found.

#### Scenario: No host
- **WHEN** every host lacks the task
- **THEN** the command fails as not found

### Requirement: Single reads on all hosts
A read that is not a list, with `all`, SHALL run on each ready host at the same
time, in this process: the CLI never runs its own binary for it.

#### Scenario: A read on several hosts
- **WHEN** a user reads with `--host all`
- **THEN** each ready host is read

### Requirement: Warning of a failed single read
In such a read, a host that is not ready or fails SHALL get one warning on stderr,
`warning: <host>: <reason>`, with the true error of that host, and the other hosts
still print.

#### Scenario: A failed host
- **WHEN** one host fails a read
- **THEN** its true error prints as a warning

### Requirement: Read of one ID on all hosts
A read of one ID SHALL print the answer of the one host that has the ID, after a
first line `host: <host>`; in JSON the answer has a `host` field.

#### Scenario: One ID
- **WHEN** one host has the ID
- **THEN** its answer prints under its host line

### Requirement: Host that lacks an ID
A host that lacks the ID SHALL get no warning.

#### Scenario: A host without it
- **WHEN** a host answers not found
- **THEN** it gets no warning

### Requirement: ID on two hosts
An ID or a prefix that matches on two hosts SHALL be a usage error that names each
of them.

#### Scenario: A read
- **WHEN** an ID matches on two hosts
- **THEN** the read is refused and names both

#### Scenario: An attach prefix
- **WHEN** an attach prefix matches on two hosts
- **THEN** the attach is refused

### Requirement: ID on no host
`no host has that ID` (not found) SHALL print only when each ready host answered
not found.

#### Scenario: Every host lacks it
- **WHEN** each ready host answers not found
- **THEN** the command prints that no host has the ID

### Requirement: Failed host of an ID read
When a host failed in a read of one ID that no host answered, the command SHALL
fail with the exit code of that host.

#### Scenario: A failed host
- **WHEN** no host has the ID and one host failed
- **THEN** the exit code is that of the failed host

### Requirement: Attach on all hosts
`attach` and `task attach` SHALL find the host that has the ID in the same way,
and attach there.

#### Scenario: A host that is down
- **WHEN** an attach with `--host all` meets a down host
- **THEN** it warns for that host and attaches on the one with the ID

### Requirement: Blocks of a read that every host answers
A read that every host answers SHALL print one block for each host that answered,
in registry order, headed by the host name, with an empty line between blocks.

#### Scenario: Two hosts
- **WHEN** two hosts answer such a read
- **THEN** two blocks print, one for each

#### Scenario: A piped document
- **WHEN** a document is piped to `workflow check` with `--host all`
- **THEN** each host gets it

### Requirement: JSON of a read that every host answers
In JSON, such a read SHALL print an array, and each item has a `host` field. A
payload that is not an object is its `value`.

#### Scenario: A JSON read
- **WHEN** a user reads in JSON with `--host all`
- **THEN** each item has `host`

### Requirement: Exit code of a read that every host answers
Such a read SHALL exit with the first exit code of a host that is not 0.

#### Scenario: One failed host
- **WHEN** one host fails
- **THEN** the exit code is that of the first failed one

### Requirement: Daemon logs on all hosts
`daemon logs` without `-f` SHALL print the lines of each host that answered, each
led by its host name.

#### Scenario: Two hosts
- **WHEN** a user reads the logs of all hosts
- **THEN** each line starts with its host

### Requirement: Single reads with local alone
With only `local` in the registry, each form of a single read SHALL keep the
`host:` line, the heading and the `host` field.

#### Scenario: One host
- **WHEN** the registry has only `local`
- **THEN** the host line, heading and field stay

### Requirement: Local-only command with a host
A local-only command with `--host NAME` or `--host all` SHALL be a usage error that
names its reason and `--host local`.

#### Scenario: A named host
- **WHEN** a local-only command gets `--host NAME`
- **THEN** the error names its reason and `--host local`

### Requirement: Local-only commands
The local-only commands of this error SHALL be these:

```
the skill, workflow and permissions writes of synced settings
  (hosts, "Fields of the sync state", "Push on ready", "Push of local events",
  "Failed push", "Forge repository match", "Learned permission push", "AI
  permission settings push")
host ls, which reads the registry of the local daemon
daemon start, stop and restart
completions install
mcp serve
```

#### Scenario: Each command of the list
- **WHEN** one of them gets `--host NAME`
- **THEN** it is refused

### Requirement: Host-owned writes on a named host
A host-owned write SHALL run on the named host.

#### Scenario: A write on a named host
- **WHEN** a user adds a repository on a named host
- **THEN** that host takes the write

### Requirement: Host-owned repository commands
`repo add PATH [--branch]`, `repo update ID --path` and `repo rm ID` SHALL be the
own writes of the host.

#### Scenario: A path update
- **WHEN** a user updates the path of a repository on a named host
- **THEN** that host takes it

### Requirement: Synced flags on a named host
A flag of a synced setting (`--description`, `--permission-mode`, `--workflow`,
`--forge`, `--landing`, `--specification`, and `--branch` of `repo update`)
SHALL stay refused on a named host, and the refusal names the flag.

#### Scenario: A synced flag
- **WHEN** a user gives `--workflow` to `repo update` on a named host
- **THEN** it is refused and names `--workflow`

### Requirement: Daemon status of a named host
`daemon status --host NAME` SHALL show the health and version of that host only: no
service manager, pid or TCP setting of this machine.

#### Scenario: A named host
- **WHEN** a user asks for the status of a named host
- **THEN** it shows only that host

### Requirement: Daemon logs of a named host
`daemon logs --host NAME` SHALL print the log of that host, and fail with the reason
when the host does not answer. It never reads the local log file.

#### Scenario: A silent host
- **WHEN** the named host does not answer
- **THEN** the command fails with the reason

### Requirement: Status and logs of local
With `--host local` or without `--host`, `daemon status` and `daemon logs` SHALL use
the daemon of `--home` or `--endpoint`.

#### Scenario: A given home
- **WHEN** a user gives `--home` with `--host local`
- **THEN** both use the daemon of that home

### Requirement: Query on a host
`query` SHALL accept `--host NAME|all`.

#### Scenario: A query on a host
- **WHEN** a user gives `--host` to `query`
- **THEN** the flag is no error

### Requirement: Query through the local daemon
The local daemon serves a query of a host under `/v1/hosts/{host}` (`hosts`,
"Query command on a host"), so the CLI SHALL NOT fan it out.

#### Scenario: The route of a host
- **WHEN** a query names a host
- **THEN** the route moves under the prefix of the hosts

#### Scenario: A query on all hosts
- **WHEN** a user queries with `--host all`
- **THEN** the CLI reads the merged answer

### Requirement: Query on an unknown host
A query on a named host that is unknown or not ready SHALL end with the usage exit
code, as for every command; the message names the configured hosts, or gives the
status.

#### Scenario: An unknown host
- **WHEN** a query names an unknown host
- **THEN** it is a usage error that names the configured hosts

### Requirement: Host column of a query
With `all`, `HOST` SHALL be the first column of a query result that has the `host`
label.

#### Scenario: A result with hosts
- **WHEN** a result has the `host` label
- **THEN** `HOST` is first

### Requirement: Warnings of a query on all hosts
With `all`, each warning of a host of a query SHALL print on stderr as
`warning: <host>: <reason>`.

#### Scenario: A host warning
- **WHEN** a host warns
- **THEN** the warning prints on stderr with its host

### Requirement: Host list columns
`host ls` SHALL print these columns: name, icon, kind, status, endpoint, remote,
sync (`in_sync`, `pending` or `failed`), missing (repositories that the host
lacks), skipped (learned permissions not pushed), error and sync_error.

#### Scenario: A host with sync state
- **WHEN** a user lists hosts
- **THEN** it shows the remote and sync state of each

### Requirement: Columns selection of the host list
`--columns` SHALL select the columns of `host ls`.

#### Scenario: A selection
- **WHEN** a user gives `--columns`
- **THEN** only those columns print

### Requirement: JSON of the host list
`--format json` of `host ls` SHALL print the host objects unchanged.

#### Scenario: A JSON list
- **WHEN** a user lists hosts in JSON
- **THEN** the objects print unchanged

### Requirement: Icon column of a host
The ICON column SHALL print the stored name or `-`.

#### Scenario: A host with no icon
- **WHEN** a host has no icon
- **THEN** its ICON cell is `-`

### Requirement: Host references by name
Other host references SHALL use names.

#### Scenario: A host in a message
- **WHEN** a message names a host
- **THEN** it uses the name

### Requirement: Completion of a host name
Completion of `--host` SHALL read the registry of the daemon that `--endpoint` on
the command line names, and offer `local` and `all` when that daemon does not answer
or lists only `local`.

#### Scenario: A typed endpoint
- **WHEN** a user completes `--host` after `--endpoint`
- **THEN** the names come from that daemon

#### Scenario: A silent daemon
- **WHEN** that daemon does not answer
- **THEN** completion offers `local` and `all`

### Requirement: Completion of an ID on a host
Completion of an ID SHALL read the host that `--host NAME` names, and every ready
host for `--host all`.

#### Scenario: One named host
- **WHEN** a user completes an ID after `--host NAME`
- **THEN** the candidates come from that host

### Requirement: Host reconnect
`host reconnect NAME|all` SHALL post `/v1/hosts/{name}/reconnect` to the local
daemon for the named host, or for each named host (every host but `local`) with
`all`.

#### Scenario: One host
- **WHEN** a user reconnects one host
- **THEN** the CLI posts for it

### Requirement: Wait of a reconnect
`host reconnect` SHALL poll `GET /v1/hosts` until each host is `ready` or `down`,
for at most `--timeout SECONDS` (default 30).

#### Scenario: A slow host
- **WHEN** a host is not done at the timeout
- **THEN** the command stops waiting

### Requirement: Output of a reconnect
`host reconnect` SHALL then print one row for each host with the columns of
`host ls`, or the hosts as JSON with `--format json`.

#### Scenario: A JSON reconnect
- **WHEN** a user reconnects in JSON
- **THEN** the hosts print as JSON

### Requirement: Exit code of a reconnect
`host reconnect` SHALL exit 1 when a host is not `ready` at the end.

#### Scenario: A down host
- **WHEN** one host stays down
- **THEN** the exit code is 1

### Requirement: Reconnect of local
`local` SHALL be a usage error of `host reconnect`.

#### Scenario: Local
- **WHEN** a user reconnects `local`
- **THEN** it is refused

### Requirement: Reconnect of an unknown host
An unknown name of `host reconnect` SHALL be a usage error that lists the
configured hosts.

#### Scenario: A wrong name
- **WHEN** a user reconnects an unknown host
- **THEN** the error lists the configured hosts

### Requirement: Reconnect with no named host
`host reconnect all` with only `local` SHALL say that no named host is configured.

#### Scenario: Only local
- **WHEN** the registry has only `local`
- **THEN** the command says so

### Requirement: Host flag on reconnect
`--host` on `host reconnect` SHALL be a usage error.

#### Scenario: A host flag
- **WHEN** a user gives `--host` to it
- **THEN** it is refused

### Requirement: Completion of reconnect
Completion of `host reconnect` SHALL offer the named hosts and `all`.

#### Scenario: A completion
- **WHEN** a user completes the argument
- **THEN** it offers the named hosts and `all`, not `local`

### Requirement: Host add
`host add NAME --endpoint ENDPOINT [--remote REMOTE] [--color COLOR]
[--icon NAME | --no-icon]` SHALL post `/v1/hosts` with
`{name, endpoint, remote?, color?, icon?}` to the local daemon and print the row of
the new host, with the columns of `host ls`.

#### Scenario: A new host
- **WHEN** a user adds a host
- **THEN** the CLI posts it and prints its row

### Requirement: Host edit
`host edit NAME` SHALL patch `/v1/hosts/{name}` with only the given fields, and
print the row. Its flags are:

```
[--endpoint ENDPOINT] [--remote REMOTE | --no-remote]
[--color COLOR | --no-color] [--icon NAME | --no-icon]
```

#### Scenario: One field
- **WHEN** a user edits one field
- **THEN** the patch has only that field

### Requirement: Clear flags of a host edit
`--no-remote`, `--no-color` and `--no-icon` SHALL send `null`.

#### Scenario: A clear
- **WHEN** a user gives `--no-color`
- **THEN** the patch sends a null color

### Requirement: Host edit with no flag
A `host edit` with no flag SHALL be a usage error before any request.

#### Scenario: No flag
- **WHEN** a user gives no flag
- **THEN** it is refused, and no request is sent

### Requirement: Colors of a host
`--color` of `host add` and `host edit` SHALL take only the eight `HostColor`
values.

#### Scenario: Another color
- **WHEN** a user gives a color outside the eight
- **THEN** it is refused

### Requirement: Completion of a host color
Completion SHALL offer the eight host colors.

#### Scenario: A color completion
- **WHEN** a user completes `--color`
- **THEN** it offers exactly the eight colors

### Requirement: Color of a host
The `--color` of these two commands SHALL be the color of the host, not the global
output setting.

#### Scenario: A host color
- **WHEN** a user gives `--color` to `host add`
- **THEN** it sets the color of the host

### Requirement: Endpoint of a host
The `--endpoint` of these two commands SHALL be the address of the host, not of the
daemon.

#### Scenario: A host endpoint
- **WHEN** a user gives `--endpoint` to `host add`
- **THEN** it is the address of the host

### Requirement: Global endpoint before the subcommand
The global `--endpoint` before the subcommand SHALL still select the daemon.

#### Scenario: Both endpoints
- **WHEN** a user gives one before the subcommand and one after it
- **THEN** the first selects the daemon

### Requirement: Exclusive host flags
`--remote` and `--no-remote`, `--color` and `--no-color`, and `--icon` and
`--no-icon` SHALL exclude each other.

#### Scenario: A clashing pair
- **WHEN** a user gives both flags of a pair
- **THEN** it is refused

### Requirement: Icon names of a host
The daemon SHALL validate icon names (`hosts`, "Form of an icon name").

#### Scenario: An unknown icon
- **WHEN** a user gives an unknown icon name
- **THEN** the daemon refuses it

### Requirement: Host removal
`host rm NAME` SHALL send `DELETE /v1/hosts/{name}` and print the removed name.

#### Scenario: A removal
- **WHEN** a user removes a host
- **THEN** its name prints

### Requirement: Completion of host edit and rm
Completion of `host edit` SHALL offer each host, and of `host rm` each host but
`local`.

#### Scenario: A removal completion
- **WHEN** a user completes `host rm`
- **THEN** `local` is not offered

### Requirement: Daemon errors of host commands
A daemon error of these commands SHALL print its message and exit 1, whatever its
status, a 404 or 409 included.

#### Scenario: A conflict
- **WHEN** the daemon answers 409
- **THEN** the message prints, and the exit is 1

### Requirement: JSON of host writes
`--format json` SHALL print the `HostDto` of `add` and `edit`, and
`{"name": NAME}` for `rm`.

#### Scenario: A JSON add
- **WHEN** a user adds a host in JSON
- **THEN** the `HostDto` prints

### Requirement: Daemon of host writes
The three host write commands SHALL run on the local daemon of `--endpoint`.

#### Scenario: A host edit
- **WHEN** a user edits a host
- **THEN** the local daemon takes it

### Requirement: Host all of host writes
`--host all` SHALL be a usage error for the three host write commands.

#### Scenario: All hosts
- **WHEN** a user gives `--host all` to one of them
- **THEN** it is refused, and `--host local` runs on the local daemon

### Requirement: Host column of the task list
`task ls` SHALL carry a `HOST` column after `title` when one task of the list has a
`host` other than `local`, or has `host_pending`.

#### Scenario: A far task
- **WHEN** one task is on another host
- **THEN** `HOST` follows `title`

#### Scenario: A task with no host yet
- **WHEN** one task has `host_pending`
- **THEN** the column is there

### Requirement: Task list with no far task
Without such a task, the table of `task ls` SHALL keep the columns that it has
without `HOST`.

#### Scenario: A local list
- **WHEN** every task is local
- **THEN** the columns do not change

### Requirement: Unreachable host of a task
A task with `host_unreachable` true SHALL show its host followed by
`(unreachable)` in the `HOST` column.

#### Scenario: An unreachable host
- **WHEN** the host of a task cannot be reached
- **THEN** the cell is marked

### Requirement: Task with no host yet
A task with `host_pending` (`hosts`, "Host pending flag") SHALL show `not
chosen` in the `HOST` column and as the host of `task inspect`.

#### Scenario: A pending task
- **WHEN** the host is not chosen
- **THEN** both show `not chosen`

### Requirement: All pages of the task list
A command that needs all tasks SHALL read every page of `GET /v1/tasks`
(`http-api-event-stream-and-usage`) and put them oldest first: `task ls`, `task
inspect` and each other command that takes an id prefix, and the completion of a
task id.

#### Scenario: Two pages
- **WHEN** the list has two pages and a task is in both
- **THEN** it is given once, and the tasks are oldest first

### Requirement: No pages in the output
No output SHALL say that the task list has pages, and no task is cut from it.

#### Scenario: Many tasks
- **WHEN** the daemon answers several pages
- **THEN** the output has every task and names no page

### Requirement: JSON of the task list
`task ls --format json` SHALL print the short rows of the list
(`http-api-event-stream-and-usage`).

#### Scenario: A JSON list
- **WHEN** a user lists tasks in JSON
- **THEN** each item is a short row

### Requirement: Host fields of the task list JSON
`task ls --format json` SHALL carry `host` and `host_unreachable` on each task.

#### Scenario: A far task in JSON
- **WHEN** a user lists a far task in JSON
- **THEN** it has both fields

### Requirement: Details of a task in JSON
`task inspect --format json` SHALL hold the description, the agents and the usage of
each agent.

#### Scenario: A JSON inspect
- **WHEN** a user inspects a task in JSON
- **THEN** it has the description, the agents and their usage

### Requirement: Task host column with all
With `--host all`, the `HOST` column SHALL be the daemon that answered, as "Host
column of a list on all hosts" says.

#### Scenario: A far task in a merged list
- **WHEN** a user lists tasks with `--host all`
- **THEN** `HOST` is the answering daemon

### Requirement: Own host of a task with all
With `--host all`, the own host of a task SHALL be a second column, `TASK HOST`.
A host with no far task shows `local` in that column.

#### Scenario: A projected task
- **WHEN** a list has a far task
- **THEN** `TASK HOST` names its host

### Requirement: Task host in JSON with all
In `--format json` with `--host all`, `host` SHALL be the daemon that answered and
`task_host` the own host of the task.

#### Scenario: A JSON merged list
- **WHEN** an item already names its host
- **THEN** it keeps it as `task_host`

### Requirement: Projected task shown once
A source projection and its worker response SHALL appear once, under the source
host.

#### Scenario: A projected task
- **WHEN** both the source and the worker answer one task
- **THEN** it shows once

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

### Requirement: Task move
`task move ID [--to HOST]` SHALL send `POST /v1/tasks/{id}/move` with
`MoveTaskRequest { host }`. Without `--to`, the body names no host and the daemon
picks one.

#### Scenario: A named target
- **WHEN** a user moves with `--to`
- **THEN** the CLI posts that host

#### Scenario: No target
- **WHEN** a user moves with no `--to`
- **THEN** the CLI posts no host and prints the host that the daemon chose

### Requirement: Output of a task move
On success, `task move` SHALL print the task id and its new host.

#### Scenario: A moved task
- **WHEN** the move succeeds
- **THEN** the task and its host print

### Requirement: Refused task move
A refusal of `task move` SHALL print the reason of the daemon and exit non-zero.

#### Scenario: A refused move
- **WHEN** the daemon refuses
- **THEN** the reason prints, and the exit is not 0

### Requirement: Pending task move
A `409` with the code `move_pending` SHALL print that the move finishes by itself
when the old host answers, then the reason of the daemon, and exit with the
conflict code.

#### Scenario: A pending move
- **WHEN** the daemon answers `move_pending`
- **THEN** the message says the move finishes by itself, and the exit code is that
  of a conflict

### Requirement: Completion of a move target
`--to` of `task move` SHALL complete to `local` and the configured hosts, never
`all`.

#### Scenario: A completion
- **WHEN** a user completes `--to`
- **THEN** `all` is not offered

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

### Requirement: Spelling of a cost
The CLI SHALL spell a cost as the desktop does (`desktop-app`, "Spelling of a
cost"): `$1.42`, `<$0.01` below one cent, the units of the token counts from
$1000, and `>$999T` past `$999T`.

#### Scenario: Each range
- **WHEN** costs of each range print
- **THEN** they read as the web spells them

### Requirement: Mark of an estimated cost
An estimated cost SHALL read `~$1.42 est.`: the word says what the desktop says in
a hover, which a terminal does not have.

#### Scenario: An estimate
- **WHEN** a cost is estimated
- **THEN** it carries the mark

### Requirement: Empty cost
An empty cost SHALL print nothing: no line and no zero.

#### Scenario: No cost
- **WHEN** a usage has no cost
- **THEN** no figure and no zero print in a list or a block

### Requirement: Cost fields in JSON
The JSON output SHALL carry `cache_write_input_tokens`, `cost_usd` and
`cost_estimated` in each `usage` object (`http-api-event-stream-and-usage`).

#### Scenario: Each command
- **WHEN** a command prints usage in JSON
- **THEN** it has the three fields

### Requirement: Title from the description
The daemon SHALL name work with no title from its description
(`goal-and-task-lifecycle`, "Title from an empty description").

#### Scenario: An untitled task
- **WHEN** a create has no title
- **THEN** the daemon names it from the description

### Requirement: Task rm
`task rm` SHALL delete a failed, a finished or a cancelled task, behind the
usual confirmation.

#### Scenario: A confirmed deletion
- **WHEN** a user confirms the deletion of a failed task
- **THEN** the task is deleted, and the command prints its id

#### Scenario: A task that has not ended
- **WHEN** a user runs `task rm` on a task in progress
- **THEN** the command fails and names `ariadne task cancel`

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

### Requirement: Base in task inspect
`task inspect` SHALL print the base in effect of the task as `base`, after
`branch`.

#### Scenario: A named base
- **GIVEN** a task with the named base `release/2.1`
- **WHEN** a user inspects it
- **THEN** the line after `branch` is `base` with `release/2.1`

#### Scenario: A task of a pull request operation
- **WHEN** a user inspects a review or a babysit task
- **THEN** it prints no `base` line, because the request has its own base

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
