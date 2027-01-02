# Agent launch Specification

## Purpose

How Ariadne launches an agent: which agents there are, what discovery learns
about each, and what one launch is made of — the command, the environment, the
launch file, and the resume. Every agent is an ACP agent in the daemon's
registry. What Ariadne installs, and how, is `agent-install`.

In scope:

- the agent registry
- discovery and the capabilities it caches
- the flags each agent is launched with
- the launch plan and its launch file
- the session context in the environment
- the skill documents on disk
- resuming or reviving a session

Out of scope:

- the process and the protocol conversation (`acp-runtime`)
- the model catalog and where a pin is set (`models-effort-and-pins`)
- what the session is briefed with (`prompts-and-simplified-technical-english`)
- what a skill says (`skills-and-staffed-agents`)

Known gaps:

- No test starts the daemon binary, so the suite proves the probe of a daemon
  start only through the refresh endpoint.

## Requirements

### Requirement: Launch as a child of the daemon
A launched agent SHALL run as a child of the daemon.

#### Scenario: A launch
- **WHEN** a session launches
- **THEN** its agent runs as a child of the daemon

### Requirement: Launch file drives the runtime
The ACP runtime (`acp-runtime`) SHALL drive the launched agent from the launch
file (see "Launch file of a staffed launch").

#### Scenario: A launched agent
- **WHEN** the agent starts
- **THEN** the runtime drives it from the launch file

### Requirement: Agents of the registry
The registry SHALL hold the agents of the ACP registry index that Ariadne
installed (`agent-install`, "Registry agent by install only", "Custom entry as
an agent", "Skipped entries of the index", "Refused program of an entry", "Agent
that left the index"), and every `[[acp_agents]]` entry of the daemon config.

#### Scenario: Both sources
- **GIVEN** an installed index agent and a configured entry
- **WHEN** the agents are listed
- **THEN** both are there

### Requirement: Fields of a registry agent
Each registry agent SHALL be an `id`, a `command`, and an optional `icon`.

#### Scenario: A configured entry
- **WHEN** an entry has an `id` and a `command` and no icon
- **THEN** it is a registry agent

### Requirement: Program on the path
A program on `PATH` SHALL never be a registry agent.

#### Scenario: A program not installed by Ariadne
- **GIVEN** a registry program on `PATH` that Ariadne did not install
- **WHEN** the agents are listed
- **THEN** it is not an agent

### Requirement: Listing order and source
`GET /v1/acp-agents` SHALL list the installed agents first, then the configured
ones, then each other entry of the index (`agent-install`, "Order of the agent
list"), each with the `source` it came from — `registry` or `config`.

#### Scenario: A listing
- **WHEN** the agents are listed
- **THEN** each comes with its source, an installed one under the installed
  program

### Requirement: Icon of a listed agent
Each listed agent SHALL carry an optional `icon`: the `icon` configured on an
`[[acp_agents]]` entry, else the URL the index gives its id, and null where
neither names one.

#### Scenario: A registry agent
- **WHEN** the index gives an icon URL
- **THEN** the agent carries it

#### Scenario: A configured icon
- **WHEN** an entry sets its own `icon`
- **THEN** it carries its own

#### Scenario: Fall back to the index
- **WHEN** an entry has no icon and its id is in the index
- **THEN** it carries the index icon

#### Scenario: No icon
- **WHEN** an entry has a blank icon and its id is not in the index
- **THEN** its `icon` is null

### Requirement: Icon proxy of an agent
`GET /v1/acp-agents/{id}/icon` SHALL proxy only the HTTP(S) icon URL recorded
for a known agent.

#### Scenario: Refused requests
- **WHEN** the URL is not HTTP(S), or the agent is unknown
- **THEN** the route refuses it

#### Scenario: A safe redirect
- **WHEN** the upstream redirects safely
- **THEN** the route follows it

### Requirement: Checks of a proxied icon
The icon proxy SHALL verify an `image/*` response within 1 MiB.

#### Scenario: Bad responses
- **WHEN** the response is not an image, or is too large
- **THEN** the route refuses it

### Requirement: Isolation of a proxied icon
The icon proxy SHALL isolate the response with a sandbox CSP and `nosniff`.

#### Scenario: Image bytes
- **WHEN** a configured agent's image is proxied
- **THEN** the response has a sandbox CSP and `nosniff`

### Requirement: Vendored index snapshot
The index SHALL be vendored as a snapshot.

#### Scenario: No download
- **GIVEN** no stored index
- **WHEN** the daemon starts
- **THEN** the shipped snapshot is used

### Requirement: Id of a configured entry
The id of a configured entry SHALL be any non-empty word without `:`, the
delimiter that splits a pin into its agent and its model.

#### Scenario: A CLI name
- **WHEN** an entry's id spells a CLI name
- **THEN** it is an agent like any other

### Requirement: Configured entry that replaces an installed agent
A configured entry whose id an installed agent already holds SHALL replace that
agent, where it stands: the configured command is the one that is probed and
launched.

#### Scenario: Same id
- **GIVEN** an installed agent and a configured entry of one id
- **WHEN** the agent is launched
- **THEN** the configured command runs

### Requirement: First holder of a taken id
Between configured entries the first holder of an id SHALL keep it, in
configuration order.

#### Scenario: Two entries of one id
- **WHEN** two entries share an id
- **THEN** the first keeps it and the second is rejected

### Requirement: Rejected configured entry
A configured entry with a taken id, an empty id, or an id with `:` SHALL be
listed as rejected with the reason on it.

#### Scenario: A colon
- **WHEN** an id holds `:`
- **THEN** the entry is rejected with the reason

### Requirement: Rejected entry never probed
A rejected configured entry SHALL never be probed.

#### Scenario: A rejected entry
- **WHEN** discovery runs
- **THEN** the rejected entry is not probed

### Requirement: Rejected entry never answering
A rejected configured entry SHALL never answer for its id.

#### Scenario: A taken id
- **WHEN** the id is asked for
- **THEN** the rejected entry does not answer for it

### Requirement: Skipped index entry
An entry of the index with an id outside "Skipped entries of the index" in
`agent-install` SHALL be skipped.

#### Scenario: An unsafe id
- **WHEN** an index entry has an unsafe id or version
- **THEN** it is skipped

### Requirement: Probe of every agent
Discovery SHALL probe every installed and configured agent at once: it starts
the command — for an installed agent, the program of its record
(`agent-install`, "Start of an installed program") — and runs `initialize`.

#### Scenario: Refresh on demand
- **WHEN** discovery is refreshed
- **THEN** it probes every agent

### Requirement: Cached measures of a probe
Discovery SHALL cache what it measured.

#### Scenario: A probe
- **WHEN** a probe ends
- **THEN** the cache holds what it measured

### Requirement: Catalog of an agent
An agent's catalog — its models and efforts — SHALL come off a `session/new`.

#### Scenario: A catalog read
- **WHEN** an agent is read
- **THEN** its models and efforts come from `session/new`

### Requirement: Stored catalog by command and version
The store SHALL keep a catalog under the command and the version the agent
reported in `initialize` (`agentInfo.version`).

#### Scenario: One per agent
- **WHEN** a newer read of an agent arrives
- **THEN** the store keeps one catalog per agent, the newer one

### Requirement: Session at a daemon start
A daemon start SHALL open a session only on an agent whose command and version
have no kept catalog, or whose catalog lacks a default model, except as "Agent
with no version" and "Unreadable kept catalog" state.

#### Scenario: Same version
- **GIVEN** a kept catalog of the command and version that still reads and has a
  default model
- **WHEN** the daemon starts
- **THEN** no session is opened

#### Scenario: A new version
- **WHEN** the version changes, or a refresh is asked
- **THEN** the catalog is read again

### Requirement: Repaired catalog
The store SHALL keep the catalog that a daemon start reads again because it
lacked a default model.

#### Scenario: A repair
- **GIVEN** a catalog that lacks a default model
- **WHEN** the daemon starts and reads it
- **THEN** the store keeps the new one

### Requirement: Agent with no version
An agent that reports no version SHALL be read on every start.

#### Scenario: No version
- **WHEN** the daemon starts twice
- **THEN** the agent is read each time

### Requirement: Unreadable kept catalog
A kept catalog that no longer reads, such as one without the option names that
`model-prices` needs, SHALL be read again on every start.

#### Scenario: An old form
- **GIVEN** a kept catalog without the option names
- **WHEN** the daemon starts
- **THEN** the agent is read

### Requirement: No download at startup
Startup SHALL download nothing.

#### Scenario: A start
- **WHEN** the daemon starts
- **THEN** no index download happens

### Requirement: Index used at startup
Startup SHALL take the stored index only when its fetch time is after the
shipped snapshot's date at midnight UTC. Otherwise, it takes the snapshot.

#### Scenario: A newer stored index
- **GIVEN** a stored index fetched after the snapshot date
- **WHEN** the daemon restarts
- **THEN** it is used with no download

#### Scenario: An older index
- **GIVEN** a stored index older than or at the snapshot date
- **WHEN** the daemon restarts
- **THEN** the snapshot is used

### Requirement: Refresh download
`POST /v1/acp-agents/refresh` SHALL download the index from `acp_registry_url`,
then read every catalog again.

#### Scenario: A refresh
- **WHEN** refresh is posted
- **THEN** the configured index is downloaded and its agents are listed

### Requirement: No install on refresh
`POST /v1/acp-agents/refresh` SHALL install nothing.

#### Scenario: A new index entry
- **WHEN** a refresh brings a new entry
- **THEN** it is listed and not installed

### Requirement: Default registry URL
The default `acp_registry_url` SHALL be
`https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json`.

#### Scenario: No setting
- **GIVEN** no configured URL
- **WHEN** refresh is posted
- **THEN** the default URL is downloaded

### Requirement: Bound of the download
The registry download SHALL be bounded to 30 seconds.

#### Scenario: A stalled body
- **WHEN** the response body stalls
- **THEN** the download times out and the kept index stays

### Requirement: Stored index
The store SHALL keep one row: the URL, accepted document, and fetch time.

#### Scenario: A store restart
- **WHEN** a download is stored and the store reopens
- **THEN** the one index is there

### Requirement: Replaced stored index
Each good download SHALL replace the stored row.

#### Scenario: Two downloads
- **WHEN** two good downloads happen
- **THEN** one row is there, the newer one

### Requirement: Warning of a failed or refused download
A failed download or refused document SHALL log a warning.

#### Scenario: A failure
- **WHEN** a download fails or a document is refused
- **THEN** a warning is logged

### Requirement: Index kept after a failed download
A failed download or refused document SHALL keep the last good copy.

#### Scenario: A failure
- **WHEN** a download fails or a document is refused
- **THEN** the index stays

### Requirement: Probe after a failed download
Refresh SHALL probe every agent, also after a failed download or a refused
document.

#### Scenario: A failed download
- **WHEN** refresh cannot download
- **THEN** every agent is probed

#### Scenario: A refused document
- **WHEN** refresh refuses the document
- **THEN** every agent is probed

### Requirement: List of a refresh
Refresh SHALL return the agent list.

#### Scenario: A failed download
- **WHEN** refresh cannot download
- **THEN** it answers with the agents

#### Scenario: A refused document
- **WHEN** refresh refuses the document
- **THEN** it answers with the agents

### Requirement: Replaced cache snapshot
Discovery SHALL replace the cache as one snapshot.

#### Scenario: A refresh
- **WHEN** discovery ends
- **THEN** the whole cache is replaced at once

### Requirement: Closed probe session
The session a read opens SHALL be closed (`session/close`) where the agent
advertises it.

#### Scenario: An agent that closes sessions
- **WHEN** a catalog is read
- **THEN** the opened session is closed

### Requirement: No prompt in discovery
Discovery SHALL send no prompt, since a prompt is a model turn the agent bills.

#### Scenario: A probe
- **WHEN** discovery runs
- **THEN** no `session/prompt` is sent

### Requirement: Time limit of a probe
A probe SHALL have five seconds.

#### Scenario: A fast agent
- **WHEN** an agent answers in time
- **THEN** its probe does not run out

### Requirement: Rejected timed-out probe
A probe that runs out SHALL be rejected with every capability it measured before
it did.

#### Scenario: A slow agent
- **WHEN** a probe runs out of time
- **THEN** it is rejected and keeps what it measured

### Requirement: Kept catalog of a timed-out probe
A probe that runs out SHALL carry the catalog the store kept for its command —
the agent's last word on its models, which silence does not take back.

#### Scenario: A timed-out probe
- **GIVEN** a kept catalog for the command
- **WHEN** the probe runs out
- **THEN** its models are those kept

### Requirement: Replacement of offered models
The models an agent offers SHALL be replaced by an answer or by nothing at all.

#### Scenario: Silence
- **WHEN** an agent does not answer
- **THEN** its models are not replaced

### Requirement: Ready agent
An agent SHALL be `ready` only when it negotiates ACP version 1, opens a session
— now, or at the version its kept catalog was read from — and offers a model
option with at least one choice.

#### Scenario: Every capability
- **WHEN** an agent misses one of them
- **THEN** it is not ready

### Requirement: Rejected agent
Anything short of the ready conditions SHALL be `rejected`, with the reason on
the entry.

#### Scenario: No model option
- **WHEN** an agent has no model option
- **THEN** it is rejected, and `ariadne doctor` shows why

### Requirement: Degraded agent flags
A ready agent that lacks an optional capability SHALL be degraded, one flag per
gap: `no_efforts` for no effort option and `no_restart_resume` for no
`session_load`.

#### Scenario: Each gap
- **WHEN** an agent lacks an optional capability
- **THEN** its own flag is set

### Requirement: Listed models
`GET /v1/models` SHALL list the models of every agent whose catalog the registry
knows: what a ready agent has just answered, and what a kept catalog holds for
an agent whose probe ran out of time.

#### Scenario: A timed-out agent
- **GIVEN** a kept catalog
- **WHEN** the probe times out
- **THEN** its models are listed

### Requirement: No models of a rejected agent
An agent that answered and was rejected SHALL have no catalog and offer no
model.

#### Scenario: A rejected agent
- **WHEN** the models are listed
- **THEN** it offers none

### Requirement: Extra flags of an agent
Each installed or configured agent SHALL have one list of extra flags.

#### Scenario: Two sources
- **WHEN** an installed and a configured agent are read
- **THEN** each has one flag list

### Requirement: Listed agent flags
`GET /v1/agents` SHALL list every installed or configured agent with its flags
and an empty `default_flags`.

#### Scenario: A listing
- **WHEN** the flags are listed
- **THEN** every agent is there with its flags and no default

### Requirement: Replaced flags
`PUT /v1/agents/{id}` SHALL replace the list whole, an empty list included.

#### Scenario: An empty list
- **WHEN** an empty list is put
- **THEN** the agent has no flags

### Requirement: Unknown agent refused by name
`PUT /v1/agents/{id}` SHALL refuse an id the registry does not hold by name.

#### Scenario: An unknown id
- **WHEN** flags are put for an unknown agent
- **THEN** it is refused with the name

### Requirement: Command of a launch
A launch SHALL run the command of the agent the pin names, with that agent's
flags behind it: the program of the record of an installed agent
(`agent-install`, "Start of an installed program", "Environment of a process",
"Launch of an agent with no record"), or the `command` of a configured entry.

#### Scenario: An orchestrator
- **GIVEN** a pin of a registry agent
- **WHEN** the orchestrator launches
- **THEN** that command runs with the model half pinned

#### Scenario: The registry command
- **WHEN** a session of an orchestrator launches
- **THEN** the registry command of its pinned agent runs

### Requirement: Flags read on every launch
The flags SHALL be read on every launch, spawn and resume alike.

#### Scenario: A resume
- **GIVEN** flags changed after the spawn
- **WHEN** the session resumes
- **THEN** the new flags are used

### Requirement: No flag of the launch
The launch SHALL add no flag of its own.

#### Scenario: Configured flags
- **WHEN** a launch is planned
- **THEN** the configured flags pass once and nothing else is added

### Requirement: Model told to the agent
The pin is `<agent>:<model>` (`models-effort-and-pins`). The agent SHALL be told
only the model half.

#### Scenario: A bare model
- **WHEN** a session launches
- **THEN** the agent gets the model without the agent part

### Requirement: Effort told to the agent
The agent SHALL be told the effort only where the session pinned one.

#### Scenario: No pinned effort
- **WHEN** a session without an effort launches
- **THEN** the agent is told no effort

### Requirement: Pin from the session row
Both the model and the effort SHALL come off the session row, so no launch of a
session moves either.

#### Scenario: A relaunch
- **GIVEN** a staffed agent whose pin changed after its session started
- **WHEN** a session relaunches
- **THEN** it keeps its started model and effort

### Requirement: Session context in the environment
A staffed launch SHALL carry the session context in its environment —
`ARIADNE_SESSION_ID`, `ARIADNE_LAUNCH_ID`, `ARIADNE_SEAT`, `ARIADNE_SOCKET`, and
`ARIADNE_TASK_ID` for a task seat, the orchestrator seat included. A
pull-request session carries the id of its request (see "Context of a
pull-request session").

#### Scenario: Every launch
- **WHEN** a session launches
- **THEN** the agent and the MCP server get the context

#### Scenario: An orchestrator
- **WHEN** the agent of a fan-out step launches
- **THEN** its environment has `ARIADNE_TASK_ID` with the id of its task, and
  the seat `orchestrator`

### Requirement: Working directory of a launch
A staffed launch SHALL run in the worktree of its task, the orchestrator
included. The orchestrator of a task with no worktree runs in the repository
(`repositories-branches-and-worktrees`).

#### Scenario: An orchestrator
- **WHEN** the orchestrator of a task on `specification` launches
- **THEN** it runs in the worktree of that task

### Requirement: Codex full-access mode
Every `codex-acp` process SHALL carry `INITIAL_AGENT_MODE` set to
`agent-full-access`, so its sessions never hand an approval to Codex's guardian
sub-agent.

#### Scenario: A Codex launch
- **WHEN** a Codex session starts
- **THEN** it is in full-access mode with no guardian review

### Requirement: Codex question feature
Every `codex-acp` process SHALL also carry `CODEX_CONFIG` with the feature
`default_mode_request_user_input` on, so Codex asks the user with its own tool
in its default mode (`acp-runtime`, "Codex question feature").

#### Scenario: A question
- **WHEN** a Codex session starts
- **THEN** the question feature is on

### Requirement: Given Codex configuration
A `CODEX_CONFIG` the daemon was given SHALL be kept, with the feature added.

#### Scenario: A given configuration
- **GIVEN** a `CODEX_CONFIG` in the daemon's environment
- **WHEN** a Codex session starts
- **THEN** it keeps that configuration and adds the feature

### Requirement: Codex settings of the process only
The Codex settings SHALL apply to the `codex-acp` process only and not edit the
user's Codex configuration.

#### Scenario: A launch
- **WHEN** a Codex session ends
- **THEN** the user's configuration is unchanged

### Requirement: OpenCode process setting
Every staffed `opencode`, `opencode-v2` and legacy `opencode-acp` process SHALL
also carry `OPENCODE_CONFIG_CONTENT`.

#### Scenario: Each id
- **WHEN** one of these agents launches
- **THEN** its environment has the variable

### Requirement: MCP entry of the OpenCode setting
The JSON of `OPENCODE_CONFIG_CONTENT` SHALL have one `mcp.ariadne` local entry;
its command array holds the launch file's command and arguments, and its
environment equals that MCP server's environment.

#### Scenario: Spawn and resume
- **WHEN** the entry is built on spawn or resume
- **THEN** it matches the ACP MCP server entry

### Requirement: One launch plan for spawn and resume
Spawn and resume SHALL use the same launch plan.

#### Scenario: A resume
- **WHEN** an OpenCode session resumes
- **THEN** its setting is made as on spawn

### Requirement: No OpenCode setting for other agents
Agents other than `opencode`, `opencode-v2` and `opencode-acp` SHALL NOT receive
`OPENCODE_CONFIG_CONTENT`.

#### Scenario: Another agent
- **WHEN** a Claude session launches
- **THEN** it has no such variable

### Requirement: OpenCode setting of the process only
The OpenCode setting SHALL apply to the OpenCode process and not edit the user's
OpenCode configuration.

#### Scenario: A launch
- **WHEN** an OpenCode session runs
- **THEN** the user's configuration is unchanged

### Requirement: Context of a pull-request session
A pull-request session SHALL carry `ARIADNE_PULL_REQUEST_ID` in its environment.

#### Scenario: A pull-request session
- **WHEN** it launches
- **THEN** it has the request id

### Requirement: Fresh launch id for each process
The launch id SHALL be fresh for every process started under a session row. That
is what tells the events of a replaced agent from those of the agent that
replaces it.

#### Scenario: Each launch
- **WHEN** a session launches two times
- **THEN** each process reports under a new id

### Requirement: Launch id told before the process
The session row SHALL be told the launch id before the process starts.

#### Scenario: A launch
- **WHEN** a process starts
- **THEN** the row already holds its launch id

### Requirement: Launch file of a staffed launch
A staffed launch SHALL write `acp.json` into the session's run directory: the
system prompt, the first prompt, the model, the effort, whether both must land,
the session it resumes, and one MCP server.

#### Scenario: A spawn
- **WHEN** a session spawns
- **THEN** the file holds the briefing, the pins and the MCP server
- **AND** the plan carries what the file says

### Requirement: Model and effort that must land
The launch file SHALL say that the model and the effort must both land for an
explainer alone (`explanations`, "Pick that the agent does not take").

#### Scenario: An explainer
- **WHEN** an explainer launches
- **THEN** the file requires both

### Requirement: MCP server of a launch
The MCP server of the launch file SHALL be `ariadne` — the `ariadne` CLI with
the arguments `mcp serve` and the session context as its environment.

#### Scenario: Each supported agent
- **WHEN** `claude-acp`, `codex-acp`, `opencode` or `opencode-v2` launches
- **THEN** `session/new`, `session/resume` and `session/load` send the `ariadne`
  server
- **AND** the skill index is in the system prompt and the MCP instructions

### Requirement: Runtime sends the file
The runtime SHALL send the agent exactly what the launch file says.

#### Scenario: A session
- **WHEN** the runtime starts the conversation
- **THEN** it sends what the file holds

### Requirement: OpenCode setting from the launch record
The OpenCode process setting SHALL derive from the launch record.

#### Scenario: An OpenCode launch
- **WHEN** the setting is built
- **THEN** it comes from the launch file's record

### Requirement: First prompt of an orchestrator spawn
Orchestrator spawns SHALL carry their briefing as the first prompt, as the spawn
of each other step agent does.

#### Scenario: An orchestrator
- **WHEN** it spawns
- **THEN** its briefing is the first prompt

### Requirement: No initial prompt of a column agent
A column-agent spawn SHALL have no initial prompt.

#### Scenario: A column agent
- **WHEN** it spawns
- **THEN** it has no first prompt

### Requirement: Column prompt after the spawn
A column agent SHALL receive its column prompt after the spawn.

#### Scenario: A column agent
- **WHEN** it has spawned
- **THEN** it gets the column prompt

### Requirement: Session named by a resume
A resume SHALL name the agent session it continues.

#### Scenario: A resume
- **WHEN** a session resumes
- **THEN** the plan names the agent session

### Requirement: Instruction of a resume
A resume SHALL carry its instruction once, as the next prompt.

#### Scenario: An instruction
- **WHEN** a resume has an instruction
- **THEN** it is delivered once

### Requirement: Resume with an empty instruction
An empty instruction SHALL resume an agent that is told nothing.

#### Scenario: No instruction
- **WHEN** a resume has an empty instruction
- **THEN** nothing is delivered

### Requirement: No size limit of a briefing
A briefing SHALL have no size limit on its way to the agent.

#### Scenario: A large briefing
- **WHEN** a briefing of any size is sent
- **THEN** the agent gets it whole

### Requirement: Briefing never on a command line
A briefing SHALL travel in the launch file and the protocol, never on a command
line.

#### Scenario: A launch
- **WHEN** a session launches
- **THEN** the command line holds no briefing

### Requirement: Skills folder of a run directory
Before the launch is planned, the agent's run directory SHALL get a `skills`
folder linked onto the daemon's shared home copy (`skills-and-staffed-agents`),
except the copy of "Skills folder on Windows".

#### Scenario: A launch
- **GIVEN** a platform that grants a symlink
- **WHEN** a session launches
- **THEN** the run directory's `skills` links to the home copy

### Requirement: No own skills copy
The `skills` folder SHALL never be a copy of its own, except the copy of "Skills
folder on Windows", and never anything under the worktree.

#### Scenario: A worktree
- **WHEN** a session launches
- **THEN** no skill file is written under the worktree

### Requirement: Skills symlink on macOS and Linux
On macOS and Linux the `skills` folder SHALL be a symlink.

#### Scenario: A Linux launch
- **WHEN** a session launches on Linux
- **THEN** `skills` is a symlink to the home copy

### Requirement: Skills folder on Windows
On Windows the `skills` folder SHALL be a symlink where the platform grants one,
or else a copy of the whole home folder.

#### Scenario: Windows without symlinks
- **WHEN** the platform grants no symlink
- **THEN** every skill's document is copied

### Requirement: Skill paths in the system prompt
The index in the system prompt SHALL name each skill the agent was staffed with
by its path under the link (`prompts-and-simplified-technical-english`).

#### Scenario: An orchestrator
- **WHEN** its session starts
- **THEN** the named documents are on disk at those paths

### Requirement: Open of any linked skill
The agent SHALL be able to open any skill the link carries.

#### Scenario: Another skill
- **WHEN** the agent opens a skill it was not staffed with
- **THEN** the link gives it

### Requirement: Live skills link
The link SHALL be a live path to the home copy: a later sync can change a
document a running agent reads, and a write through the path changes the home
copy.

#### Scenario: A sync
- **GIVEN** a running agent whose `skills` is a symlink
- **WHEN** the home copy is synced
- **THEN** the agent reads the new document

### Requirement: Replaced link on a second launch
A second launch of the same session SHALL replace the link or copy, leaving the
home copy untouched.

#### Scenario: A second launch
- **WHEN** the session launches again
- **THEN** the link is replaced and the home copy is whole

### Requirement: Resume gate on discovery
A resume SHALL be gated on discovery: an agent whose cached capabilities lack
`session_load` is refused as not resumable.

#### Scenario: No session load
- **GIVEN** a session of an agent without `session_load`
- **WHEN** a resume is asked
- **THEN** it is refused as not resumable

### Requirement: No process for a refused resume
A resume that discovery refuses SHALL start no process.

#### Scenario: A refused resume
- **WHEN** the resume is refused
- **THEN** no process starts

### Requirement: No revive without an agent session id
A session with no agent session id SHALL NOT be revived.

#### Scenario: No agent id
- **GIVEN** a session without an agent session id
- **WHEN** a revive is asked
- **THEN** it is not revived

### Requirement: Fresh spawn after a session with no agent id
The next launch of the seat of a session with no agent session id SHALL be a
fresh spawn.

#### Scenario: A seat that runs again
- **GIVEN** a session without an agent session id
- **WHEN** its seat runs again
- **THEN** a fresh agent is spawned

### Requirement: Revive of the same row
A revive SHALL bring back the very row it names, on the same agent and model.

#### Scenario: A revive
- **WHEN** a session is revived
- **THEN** the same row runs on its agent and model

### Requirement: No compaction request
The daemon SHALL ask no agent to compact.

#### Scenario: A long session
- **WHEN** a session nears its context limit
- **THEN** the daemon asks for no compaction

### Requirement: No compaction listener
The daemon SHALL NOT listen for a compaction.

#### Scenario: Initialize
- **WHEN** the daemon sends `initialize`
- **THEN** it advertises no compaction support

### Requirement: Work after a compaction
An agent that compacts near its context limit carries on afterwards, and what it
does next SHALL move its session as any other work does.

#### Scenario: After a compaction
- **WHEN** a compacted agent works
- **THEN** its session moves as usual

### Requirement: Discovery at a daemon start
Discovery SHALL also run once when the daemon starts.

#### Scenario: A daemon start
- **WHEN** the daemon starts
- **THEN** discovery runs once

### Requirement: No revive for a cancelled task
A session of a cancelled task SHALL NOT be revived.

#### Scenario: A cancelled task
- **GIVEN** a session of the orchestrator of a cancelled task
- **WHEN** a revive is asked
- **THEN** it is refused

### Requirement: Revive for a finished task
The session of the orchestrator of a `finished` task SHALL permit revival
without changing the task (`sessions-terminals-and-logs`, "Resume without a
worktree").

#### Scenario: A finished task
- **WHEN** the session of its orchestrator is revived
- **THEN** it runs, and the task stays `finished`
