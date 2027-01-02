# Models, effort and pins Specification

## Purpose

What an agent runs on: which registry agent, which model of it, how hard it
reasons, and who gets to choose at each level.

In scope:

- the ACP agent registry and what discovery reads off each agent
- the model catalog, and which of it the user allows
- the `<agent>:<model>` spelling
- effort levels
- where a pin may be set: each agent that a task staffs, the orchestrator of a
  fan-out step included
- how a running session keeps what it started on

Out of scope:

- how a launch hands the pin to the agent (`agent-launch`, `acp-runtime`)
- how the orchestrator decides (`planning-a-goal`)

## Requirements

### Requirement: Spelling of a model
A model SHALL be spelled `<agent>:<model>`: the id of an agent in the ACP registry,
and one model of that agent.

#### Scenario: A model string
- **WHEN** a model names an agent and a model
- **THEN** it is read as that agent and that model

### Requirement: Split at the first colon
The first `:` SHALL split the two halves, so a model id with colons of its own
survives whole.

#### Scenario: A model id with colons
- **WHEN** the model half holds a `:`
- **THEN** it stays whole

### Requirement: Both halves of a model
Both halves SHALL be required. A model is required wherever an agent is pinned, and
no agent default stands in for one.

#### Scenario: A pin with an agent
- **WHEN** an agent is pinned without a model
- **THEN** no default of the agent takes its place

### Requirement: Refused model strings
A bare agent, a string with no `:`, an empty agent half, and an empty or
whitespace-only model half SHALL each be refused. A missing or blank model says a
model is required.

#### Scenario: A bare agent
- **WHEN** a bare agent is written wherever a model is written
- **THEN** it is refused

#### Scenario: A string with no colon
- **WHEN** a model string has no `:`
- **THEN** it is refused with the form that was wanted

#### Scenario: A missing half
- **WHEN** a model has no agent before the colon or no model after it
- **THEN** it is refused

#### Scenario: A blank model half
- **WHEN** a model has only white space after the colon
- **THEN** the refusal says a model is required

### Requirement: Request without a model
A request with no model, an empty or whitespace-only one, or the word `default` as a
model SHALL be refused, and the refusal says a model is required.

#### Scenario: A missing model
- **WHEN** a request has no model, a blank one or `default`
- **THEN** it is refused because a model is required

### Requirement: Agent of the registry
The agent half MUST name an agent that the registry holds. Any other agent is
refused by name, and the refusal points at the ACP registry.

#### Scenario: An unknown agent
- **WHEN** a model names an agent that the registry does not hold
- **THEN** it is refused by name

### Requirement: Storage of a pin
A pin SHALL be stored whole, as typed, as the model of its row.

#### Scenario: A stored pin
- **WHEN** a model is pinned
- **THEN** it is stored as typed, whatever the catalog lists

#### Scenario: The schema
- **WHEN** the database schema is read
- **THEN** it names agents by registry id alone

### Requirement: Effort belongs to its model
An effort SHALL say how deeply a model reasons, and belong to the model that it runs
at.

#### Scenario: An effort on a pin
- **WHEN** a pin has an effort
- **THEN** it is an effort of its model

### Requirement: Pin with no effort
A pin that names a model and no effort SHALL run at the own default of the agent.

#### Scenario: No effort
- **WHEN** a pin has no effort
- **THEN** the agent runs at its default

### Requirement: Effort set on its own
An effort set on its own SHALL run at the model already pinned.

#### Scenario: An effort edit
- **WHEN** an edit names the model that a column already runs with another effort
- **THEN** it runs at that effort

### Requirement: Default effort
`default` SHALL be a word for efforts alone: `--effort default` clears the effort
back to the own one of the agent.

#### Scenario: A cleared effort
- **WHEN** an edit gives `default` as an effort
- **THEN** the effort is cleared

### Requirement: Effort checked against its model
An effort SHALL be checked against the model that it would run at.

#### Scenario: A wrong effort
- **WHEN** an effort does not fit the model that it would run at
- **THEN** it is refused

### Requirement: Efforts of a listed model
A model that the catalog lists SHALL take its listed efforts and nothing else.

#### Scenario: A known model
- **WHEN** an effort of a listed model is given
- **THEN** only a listed effort is accepted

#### Scenario: Discovered choices
- **WHEN** a discovered model has effort choices
- **THEN** they bound its pin

### Requirement: Listed model with no effort
A listed model that lists no effort SHALL take none.

#### Scenario: A model with no effort control
- **WHEN** an effort is given for it
- **THEN** it is refused

### Requirement: Efforts of an unlisted model
A model that the catalog does not list SHALL take any effort that is not blank,
since only its agent knows the list.

#### Scenario: An unlisted model
- **WHEN** any effort but a blank one is given
- **THEN** it is accepted

#### Scenario: The picker
- **WHEN** the desktop picker has a model of a known agent that the catalog does not
  list
- **THEN** it takes a free-text effort

### Requirement: Moving the pin whole
An edit that moves the model SHALL move the pin whole: an effort that belonged to
the model left behind does not travel with it.

#### Scenario: A new model
- **WHEN** an edit moves the model
- **THEN** the old effort does not stay

### Requirement: Pin of the orchestrator
The pin of an orchestrator SHALL be the pin of its staffed agent, the agent of
the fan-out step of its task, as for each other step agent.

#### Scenario: An orchestrator respawn
- **WHEN** the orchestrator is launched again
- **THEN** it stays on the pin of its staffed agent

### Requirement: Pins of the staffed agents
Every other pin SHALL sit on the agent that the task staffs
(`skills-and-staffed-agents`), one per column.

#### Scenario: A task
- **WHEN** a task staffs several agents
- **THEN** each has its own pin

### Requirement: Column that shares a session
A column with `session:` SHALL have no pin of its own: it runs on the pin of the
agent of the column that it names (`workflows`, "Column with a session key").

#### Scenario: A shared column
- **WHEN** a column with `session:` runs
- **THEN** it runs on the pin of the named column

### Requirement: Switch of a shared session
A switch of the session of a column with `session:` SHALL move the pin of the
column that it names (`workflows`, "Model switch of a shared session").

#### Scenario: A switch
- **WHEN** such a session is switched
- **THEN** the pin of the named agent moves

### Requirement: Frozen pin of a session
A session SHALL freeze its pin at its first launch: a re-pin steers the next spawn,
never the conversation already running.

#### Scenario: A relaunch
- **WHEN** an agent is launched again after a re-pin
- **THEN** it stays on the model that its session started on, for every seat

### Requirement: New session on an edited pin
A column agent whose pin an edit moved SHALL get a session of its own at its
next entry (the retry of a failed task) on the new pin, and the session that ran
on the old pin stays as history (`workflows`).

#### Scenario: A retry after an edit
- **WHEN** a task is retried after a staffing edit
- **THEN** a new session starts on the new pin

### Requirement: Switch moves the pin
A switch SHALL move the pin of the seat, which is the pin of the staffed agent
for a column agent and for an orchestrator alike.

#### Scenario: A column agent
- **WHEN** a column agent is switched
- **THEN** its staffed pin moves and a new session is briefed on its column

#### Scenario: An orchestrator
- **WHEN** the orchestrator is switched
- **THEN** the pin of its staffed agent moves

### Requirement: Switch with a gateway model
A switch to or from a gateway model SHALL be a cross-agent switch
(`ai-gateways`, "Switch of a gateway model").

#### Scenario: A gateway model
- **WHEN** a switch names a gateway model
- **THEN** it is handled as a cross-agent switch

### Requirement: Same-agent switch
A same-agent switch SHALL move the pin of the running session and keep its
conversation.

#### Scenario: The same agent
- **WHEN** a session is switched to another model of its agent
- **THEN** its row and conversation stay and its pin moves, the effort included

#### Scenario: A set effort
- **WHEN** a same-agent switch sets an effort
- **THEN** the pin holds that effort

#### Scenario: A later switch with no effort
- **GIVEN** a switch that set an effort
- **WHEN** a later switch gives no effort
- **THEN** the old effort is cleared

### Requirement: Resume after a same-agent switch
A same-agent switch of a session with no turn running or owed SHALL give it the
resume of its seat, so it goes on with its work (`acp-runtime`, "Resume after a
same-agent switch").

#### Scenario: An idle agent
- **WHEN** an idle agent is switched on the same agent
- **THEN** it gets the resume of its column

### Requirement: Cross-agent switch
A cross-agent switch SHALL start a new session (`sessions-terminals-and-logs`).

#### Scenario: Another agent
- **WHEN** a session is switched to another agent
- **THEN** a new session starts

### Requirement: Agents of the registry
The registry SHALL hold the agents of the ACP registry index that Ariadne
installed (`agent-install`), `claude-acp`, `codex-acp` and `opencode` among
those that it can install, plus every entry configured under `acp_agents`
(`agent-launch`).

#### Scenario: A listing
- **WHEN** the registry has an installed index agent and a configured agent
- **THEN** the API lists both

#### Scenario: Refresh
- **WHEN** discovery is refreshed on demand
- **THEN** the cache is replaced

### Requirement: Id of a registry entry
The id of each entry SHALL be the agent half of every pin on it.

#### Scenario: A pin
- **WHEN** a pin names an entry
- **THEN** it uses the id of the entry

### Requirement: Pins on installed agents
A pin SHALL NOT name an agent that is not installed.

#### Scenario: A missing agent
- **WHEN** a pin names an agent that is not installed
- **THEN** it is refused

### Requirement: Form of a registry id
A registry id SHALL be any word without the `:` delimiter.

#### Scenario: A plain id
- **WHEN** an id has no `:`
- **THEN** it is a registry id

### Requirement: Id that spells a CLI name
An id that spells the own name of a CLI SHALL be an agent like any other.

#### Scenario: A CLI name
- **WHEN** a registry id is the name of a CLI
- **THEN** it is an agent like any other

### Requirement: Configured entry over installed
A configured entry SHALL replace the installed agent of its id.

#### Scenario: The same id
- **WHEN** a configured entry has the id of an installed agent
- **THEN** the configured one is used

### Requirement: First configured entry of an id
Between configured entries the first with an id SHALL keep it, in configuration
order.

#### Scenario: Two entries
- **WHEN** two configured entries have one id
- **THEN** the first keeps the command

### Requirement: Rejected registry entries
A later entry with a taken id, or an entry whose id carries `:`, SHALL stay listed,
rejected with the reason, and is never resolved.

#### Scenario: A taken id
- **WHEN** an id is already taken
- **THEN** the later entry is rejected

#### Scenario: A colon in an id
- **WHEN** an id has the catalog delimiter
- **THEN** the entry is rejected

### Requirement: Probe at startup
The daemon SHALL probe every installed and configured agent at startup and cache the
result.

#### Scenario: A start
- **WHEN** the daemon starts
- **THEN** it probes each agent

### Requirement: Refresh of the probe cache
`POST /v1/acp-agents/refresh` SHALL replace that cache on demand.

#### Scenario: A refresh
- **WHEN** a user calls the route
- **THEN** the cache is replaced

### Requirement: Protocol of a probe
A probe SHALL speak ACP version 1 over standard input and output.

#### Scenario: A probe
- **WHEN** the daemon probes an agent
- **THEN** it speaks ACP version 1 on standard input and output

### Requirement: Session of a probe
A probe SHALL create a session only to read a catalog that the store does not keep
for the version of the agent, or on a refresh, and close it again.

#### Scenario: A kept catalog
- **WHEN** the store keeps the catalog of the agent version
- **THEN** a startup probe creates no session

### Requirement: No prompt in a probe
A probe SHALL send no prompt, which would be a billed model turn
(`agent-launch`).

#### Scenario: A probe
- **WHEN** an agent is probed
- **THEN** no model turn is billed

### Requirement: Rejected agents
An agent without version 1, `session/new`, or a usable model option SHALL be
rejected with its reason.

#### Scenario: A missing capability
- **WHEN** an agent lacks a required capability
- **THEN** it is rejected

#### Scenario: No model option
- **WHEN** an agent has no model option
- **THEN** it is rejected and `doctor` shows why

### Requirement: Degraded agents
A missing thought level, session listing or session loading SHALL mark the agent
degraded: no efforts, no adoption, or no restart resume respectively.

#### Scenario: A gap
- **WHEN** an agent lacks an optional capability
- **THEN** its degradation flag is set

### Requirement: Catalog from discovery only
The catalog SHALL be what discovery found, and nothing else: no model is listed by
code.

#### Scenario: A catalog
- **WHEN** the catalog is read
- **THEN** every model came from discovery

### Requirement: Models of an accepted agent
The model option of an accepted agent SHALL become its models, each listed as
`<agent>:<model>` with `agent_id` beside it.

#### Scenario: Discovered models
- **WHEN** discovery accepts an agent
- **THEN** each model is listed as its agent runs it

#### Scenario: Agent tabs
- **WHEN** the desktop lists the models
- **THEN** each model is in the tab of the agent that runs it

### Requirement: Model option with no choices
A model option with no choices SHALL offer the one value that it holds.

#### Scenario: One value
- **WHEN** a model option has no choices
- **THEN** its current value is offered

### Requirement: Efforts from the thought level
The choices of the thought-level option of an agent SHALL become the efforts of each
model, in the order offered, with the one that it runs at flagged as the default.

#### Scenario: Efforts
- **WHEN** an agent offers thought levels
- **THEN** each model has them with its default

### Requirement: Option named model or effort
An option whose id or name says model or effort SHALL count as one when its category
does not.

#### Scenario: A name fallback
- **WHEN** an option is named model or effort in its id or name alone
- **THEN** it enters the discovered catalog

### Requirement: Rows of gateway models
The catalog SHALL also have a row for each coding model of an AI gateway
(`ai-gateways`, "Catalog row of a coding model").

#### Scenario: A refresh
- **WHEN** a gateway lists a selected coding model
- **THEN** the catalog has its row

#### Scenario: A model not listed
- **WHEN** the gateway does not list the model
- **THEN** no row is there

### Requirement: Id of a gateway row
The id of a gateway row SHALL be `<agent>:<gateway>/<model>`.

#### Scenario: A row
- **WHEN** a gateway row is read
- **THEN** its id has that form

### Requirement: Gateway field
The `gateway` field of a gateway row SHALL name the gateway. No other row has that
field.

#### Scenario: A plain row
- **WHEN** a row is not of a gateway
- **THEN** it has no `gateway` field

### Requirement: No efforts of a gateway row
A gateway row SHALL have no efforts, so its pin takes none.

#### Scenario: An effort
- **WHEN** an effort is given for a gateway model
- **THEN** it is refused

### Requirement: Gateway row replaces an agent row
A gateway row SHALL replace a row of the agent with the same id.

#### Scenario: A same id
- **WHEN** an agent lists a model with the id of a gateway row
- **THEN** the gateway row is there in its place

### Requirement: Fixed rank of a gateway row
The rank of a gateway row SHALL always be `local`: a stored rank has no effect.

#### Scenario: A stored rank
- **WHEN** a rank is stored for a gateway row
- **THEN** the row keeps the rank `local`

#### Scenario: A batch for an unlisted row
- **WHEN** a batch turns off a gateway model that the gateway does not list
- **THEN** the answer gives it the rank `local`

### Requirement: Rank write for a gateway row
A rank write for a gateway row SHALL be `409` with the code `model_rank_fixed`.

#### Scenario: A rank write
- **WHEN** a user ranks a gateway row
- **THEN** the answer is `409`

### Requirement: Batch that ranks a gateway row
A batch (see "Batch of model settings") that ranks a gateway row SHALL be refused
whole.

#### Scenario: A batch
- **WHEN** a batch gives a gateway model a rank
- **THEN** the batch is refused

### Requirement: Gateway row of a ready host only
The fixed rank and the refusals of its writes SHALL also hold for a row that only a
`ready` host lists, because the gateway is only there.

#### Scenario: A host-only row
- **WHEN** only a ready host lists a gateway row
- **THEN** it takes no rank

### Requirement: Sync of a gateway rank
`PUT /v1/models/sync` (see "Sync of model settings") SHALL still store the rank that
it is given for a gateway row.

#### Scenario: A pushed rank
- **WHEN** a sync gives a gateway row a rank
- **THEN** the rank is stored

### Requirement: Ranking of a gateway row
The ranking (see "Ranking after a refresh") SHALL never ask about a gateway row.

#### Scenario: The decision model
- **WHEN** the catalog has a gateway row with no stored rank
- **THEN** the decision model is not asked about it

### Requirement: No automatic switch with a gateway row
No automatic switch SHALL move a session to a gateway row or from it.

#### Scenario: An exhausted model
- **WHEN** a model is exhausted
- **THEN** no switch goes to a gateway model

### Requirement: Enabled switch of a gateway row
The enabled switch of a gateway row SHALL work as on any row.

#### Scenario: A turned-off gateway row
- **WHEN** a user turns a gateway row off
- **THEN** it is off like any other model

### Requirement: Description and efforts of a model
Discovery SHALL supply the description and the efforts of a model.

#### Scenario: A discovered model
- **WHEN** a model is discovered
- **THEN** it has its description and efforts

### Requirement: User rank of a model
The user SHALL be able to set the rank of a model to `flagship`, `frontier`,
`balanced`, `fast` or `local`.

#### Scenario: Each rank
- **WHEN** a user sets each of the ranks
- **THEN** it is set

#### Scenario: The contract
- **WHEN** the OpenAPI document is read
- **THEN** it describes the rank endpoint, the nullable fields and the five rank words

### Requirement: Ladder of the ranks
`fast`, `balanced`, `frontier` and `flagship` SHALL be a ladder of capability and
cost, from `fast` up; `local` is off it and says where a model runs.

#### Scenario: The ladder
- **WHEN** the ranks are compared
- **THEN** `fast` is the lowest and `flagship` the highest

### Requirement: Meaning of each rank
Each rank SHALL have one sentence of meaning:

```
flagship: the most capable and most costly model of its vendor, for the hardest
  work only
frontier: a highly capable model, for hard work that a balanced model would get
  wrong
balanced: an everyday model
fast: small, quick and cheap, for simple and well-defined work
local: runs on the user's own machine at no usage cost
```

#### Scenario: A rank
- **WHEN** a rank is read
- **THEN** it has its sentence

### Requirement: Use of the rank sentence
The sentence of a rank SHALL be what `list_models` gives with each model
(`mcp-tool-surface`) and what the ranking (see "Ranking after a refresh") asks
by.

#### Scenario: The catalog of an agent
- **WHEN** `list_models` gives a ranked model
- **THEN** it has the sentence

### Requirement: Rank in the model list
`GET /v1/models` SHALL return the rank of each model, or `null` for an unranked
model.

#### Scenario: A list
- **WHEN** the catalog is listed
- **THEN** it has user ranks and explicit nulls

### Requirement: Rank write
`PUT /v1/models/rank` SHALL take the model `id` and `rank` in its body.

#### Scenario: A write
- **WHEN** a user sends an id and a rank
- **THEN** the rank is stored

#### Scenario: An id with a slash
- **WHEN** the desktop sends a model id that has a slash
- **THEN** the id goes in the body

### Requirement: Null rank
A `null` rank SHALL clear the stored rank.

#### Scenario: A null rank
- **WHEN** a user sends `null`
- **THEN** the stored rank is cleared

### Requirement: Rank of an unknown id
A rank write for an unknown id SHALL be refused by name.

#### Scenario: A model outside the catalog
- **WHEN** a user ranks or clears it
- **THEN** the refusal names its id

### Requirement: Unknown rank
An unknown rank SHALL be refused with the allowed words.

#### Scenario: A wrong word
- **WHEN** a user sends another word
- **THEN** the refusal lists the allowed words

### Requirement: Separate storage of ranks
The store SHALL keep ranks separately from discovery and the enabled flag.

#### Scenario: A reopen
- **WHEN** the store is opened again
- **THEN** the ranks are there and clear independently of enabled

### Requirement: Rank across off and on
Turning a model off and on SHALL preserve its rank.

#### Scenario: Off and on
- **WHEN** a ranked model is turned off and on
- **THEN** it keeps its rank, and setting a rank keeps the enabled flag

### Requirement: Rank of a new model
A newly discovered model SHALL arrive unranked, until a refresh ranks it (see
"Ranking after a refresh").

#### Scenario: No decision model
- **WHEN** a refresh gains a model and no default decision model is set
- **THEN** it arrives unranked and no gateway is asked

### Requirement: Rank and the orchestrator
Rank SHALL NOT change how the orchestrator chooses models.

#### Scenario: A choice
- **WHEN** a model gets a rank
- **THEN** the orchestrator chooses as before

### Requirement: Agent not accepted
An agent that discovery has not accepted SHALL offer no model.

#### Scenario: A rejected agent
- **WHEN** an agent is not accepted
- **THEN** it offers nothing

### Requirement: No bare agent in the catalog
No agent SHALL be listed bare.

#### Scenario: The catalog
- **WHEN** the catalog is read
- **THEN** no entry is a bare agent

### Requirement: Ranking after a refresh
A `POST /v1/acp-agents/refresh` on `local` SHALL start a ranking after its
probe, when a default decision model is set (`ai-gateways`).

#### Scenario: A gained model
- **WHEN** a refresh gains a model
- **THEN** it gets a rank from the default decision model, and existing ranks stay

### Requirement: Refresh without waiting for the ranking
The refresh SHALL answer without waiting for the ranking.

#### Scenario: A slow ranking
- **WHEN** the ranking takes long
- **THEN** the refresh answers first and each rank shows as it arrives

### Requirement: Background ranking
The ranking SHALL run in the background until its last question ends or the daemon
stops.

#### Scenario: A running ranking
- **WHEN** the refresh has answered
- **THEN** the ranking goes on

### Requirement: Models that the ranking asks about
The ranking SHALL ask the decision model about each model with no rank, of `local`
and of each `ready` host.

#### Scenario: Ready hosts
- **WHEN** a ready host has models
- **THEN** they are ranked and pushed

### Requirement: Models that the ranking skips
The ranking SHALL skip a model that `local` ranks, or that an answering host lists
with a rank.

#### Scenario: A ranked host model
- **WHEN** a host has a rank
- **THEN** it stays

### Requirement: User rank during the ranking
A rank that the user sets on `local` while the ranking runs SHALL stay.

#### Scenario: A set rank
- **WHEN** the user ranks a model during the ranking
- **THEN** the user rank stays

### Requirement: Push of a new rank
The push of a new rank SHALL replace a rank of a host that `local` did not read,
as the push of a user rank does (`hosts`, "Model settings push route"): a host
whose models were not read, a rank that the host got after the read, or a rank
of a model that the host does not list.

#### Scenario: An unread host rank
- **WHEN** a host has a rank that `local` did not read
- **THEN** the new rank replaces it

### Requirement: Question of the ranking
Each question SHALL be a `choice` of `fast`, `balanced` or `frontier`, each with its
meaning as its criterion, about the model id, its agent and its description.

#### Scenario: A question
- **WHEN** the decision model is asked
- **THEN** it chooses one of the three words

### Requirement: No flagship or local from the ranking
A question SHALL never offer `flagship` or `local`, which are for the user to give.

#### Scenario: A local answer
- **WHEN** the decision model answers `local`
- **THEN** the answer is invalid and the model stays unranked

### Requirement: Questions that wait together
At most three questions SHALL wait at the gateway together.

#### Scenario: Many models
- **WHEN** many models have no rank
- **THEN** at most three questions wait

### Requirement: Time limit of a question
Each question SHALL have its own time limit of 60 seconds, so a slow answer costs
only its own model.

#### Scenario: A slow answer
- **WHEN** one question runs out of time
- **THEN** only its own model stays unranked

### Requirement: Failed question
A failed call, an invalid answer or a question past its limit SHALL leave that model
unranked.

#### Scenario: A failed call
- **WHEN** a call fails or the answer is invalid
- **THEN** the model stays unranked and the refresh succeeds

### Requirement: Silent host in the ranking
A host that is not `ready`, or does not answer for its models in 10 seconds, SHALL
add no model to the ranking.

#### Scenario: A down host
- **WHEN** a host is down or silent
- **THEN** the refresh does not fail

### Requirement: Storage of each answer
Each rank SHALL be stored when its answer arrives, and `local` then pushes it as it
pushes a user rank (see "Push of model settings").

#### Scenario: An answer
- **WHEN** an answer arrives
- **THEN** its rank is stored and pushed

### Requirement: One ranking at a time
One ranking SHALL run at a time: a refresh during it starts no second one.

#### Scenario: A second refresh
- **WHEN** a refresh comes during a ranking
- **THEN** no second ranking starts

### Requirement: Run after a refresh during a ranking
After a refresh during a ranking, the ranking SHALL run once more when it ends, for
the models that the refresh found.

#### Scenario: A later refresh
- **WHEN** the first ranking ends
- **THEN** the models of the later refresh are ranked next

### Requirement: Status of the ranking
`GET /v1/models/ranking` SHALL answer how far the ranking is, or how the last one
ended: `running`, the `total` of models that had no rank, how many are `ranked`, and
the ids that `failed`.

#### Scenario: Failed models
- **WHEN** a question failed
- **THEN** the status names that model

#### Scenario: The contract
- **WHEN** the OpenAPI document is read
- **THEN** it has the route and the event

### Requirement: Status with no ranking
A daemon that ran no ranking SHALL answer zeros.

#### Scenario: A new daemon
- **WHEN** no ranking ran
- **THEN** the status is zeros

### Requirement: Ranking event
Each change of the ranking status SHALL be the event `model_ranking_updated`, with
the same body.

#### Scenario: Progress
- **WHEN** the status changes
- **THEN** the event carries it

### Requirement: Refresh with no decision model
With no default decision model, a refresh SHALL rank nothing and call no gateway.

#### Scenario: No decision model
- **WHEN** a refresh runs with none
- **THEN** nothing is ranked

### Requirement: Ranking on a managed host
A host that a source manages (`agent-install`, "Managed host") SHALL rank
nothing.

#### Scenario: A managed host
- **WHEN** a managed host refreshes
- **THEN** it ranks nothing

### Requirement: Ranking at a daemon start
A daemon start SHALL rank nothing.

#### Scenario: A start
- **WHEN** the daemon starts
- **THEN** no model is ranked

### Requirement: Ranking and the ai permission mode
The switch of the `ai` permission mode SHALL have no effect on the ranking.

#### Scenario: The mode off
- **WHEN** the `ai` permission mode is off
- **THEN** a refresh still ranks

### Requirement: Turning a model off
Each entry of the catalog SHALL be able to be turned off, and every model is on
until it is.

#### Scenario: A new model
- **WHEN** a model is available
- **THEN** it stays on until it is turned off

### Requirement: Stored subtraction from discovery
What is stored SHALL be the subtraction from discovery, so a model that an agent
gains arrives usable.

#### Scenario: A gained model
- **WHEN** an agent gains a model
- **THEN** it is on

### Requirement: Turned-off model in the catalog
A model turned off SHALL stay in the catalog, marked off.

#### Scenario: A turned-off model
- **WHEN** a model is turned off
- **THEN** it stays in the catalog

### Requirement: Manual pin of a turned-off model
A user MAY pin a turned-off model through the desktop app or CLI, and pinning it
SHALL NOT change its enabled state.

#### Scenario: A manual pin
- **WHEN** a user pins a turned-off model
- **THEN** it is accepted and stays off

### Requirement: Turned-off model left out of automation
Automatic staffing and MCP `list_models` SHALL leave a turned-off model out.

#### Scenario: Staffing
- **WHEN** a model is off
- **THEN** automatic staffing cannot use it and the orchestrator is not offered it

### Requirement: Turned-off models in the desktop picker
The desktop picker SHALL list a turned-off model, muted and marked off, while its
"Show disabled" switch is on, and in every search.

#### Scenario: The switch on
- **WHEN** the switch is on
- **THEN** the off models are muted and marked off, in catalog order among the rest
  with no section of their own

#### Scenario: A search
- **WHEN** a user searches
- **THEN** every matching model is listed, on and off, in one list

### Requirement: Switch decides the columns
The "Show disabled" switch alone SHALL decide the columns of the picker, for the
pinned model too.

#### Scenario: A turned-off pin with the switch off
- **WHEN** the switch is turned off
- **THEN** the pinned off model is hidden

### Requirement: Picker turns the switch on
The picker SHALL turn the switch on when it opens on a turned-off pin, or when a
search picks a turned-off model.

#### Scenario: A turned-off pin
- **WHEN** the picker opens on it
- **THEN** the switch is on

#### Scenario: A pick from a search
- **WHEN** a search picks a model
- **THEN** the search is cleared and the columns show that agent and model

### Requirement: Kept switch of the picker
The app SHALL keep the "Show disabled" switch across opens, pickers and restarts.

#### Scenario: A restart
- **WHEN** the app restarts
- **THEN** the switch keeps its state

### Requirement: Work on a turned-off model
Work already staffed on a model turned off SHALL NOT be disturbed: a task keeps
running.

#### Scenario: A running task
- **WHEN** its model is turned off
- **THEN** the task keeps running

### Requirement: Effort edit on a turned-off model
On work already staffed on a model turned off, an effort moved on its own SHALL
still move.

#### Scenario: A new effort
- **GIVEN** a task staffed on a turned-off model
- **WHEN** an edit moves the effort alone
- **THEN** the effort moves

### Requirement: Turning off an unknown id
An id that the catalog does not carry SHALL NOT be turned off.

#### Scenario: An unknown id
- **WHEN** a user turns it off
- **THEN** it is refused

### Requirement: Turning off the last model
The last entry left on SHALL NOT be turned off.

#### Scenario: The last one
- **WHEN** a user turns off the last model that is on
- **THEN** it is refused

#### Scenario: A refusal in the desktop
- **WHEN** the daemon refuses to turn a model off
- **THEN** the app says why

### Requirement: Pin shape check of the desktop
The desktop app SHALL check the shape of a pin before a submit, and leave which
agents exist to the daemon.

#### Scenario: One half alone
- **WHEN** a field holds one half of a pin
- **THEN** it is refused by showing where the other goes

### Requirement: Sync of model settings
`PUT /v1/models/sync` SHALL take the ranks and disabled flags that another
daemon pushes (`hosts`, "Model settings push route").

#### Scenario: A push
- **WHEN** another daemon pushes its settings
- **THEN** they are stored

### Requirement: Unknown id in a sync
Unlike the rank write and the enabled write (see "Rank of an unknown id" and
"Turning off an unknown id"), the sync SHALL store an id that the catalog does not
carry.

#### Scenario: An unlisted model
- **WHEN** a pushed rank or disabled entry is for an unlisted model
- **THEN** it is stored

### Requirement: Catalog list after a sync
The catalog list SHALL be unchanged by the sync of an unlisted id.

#### Scenario: A list
- **WHEN** a sync stored an unlisted id
- **THEN** the list is as it was

### Requirement: Sync that turns off the last model
The sync SHALL refuse a body that turns off the last catalog entry left on.

#### Scenario: The last one
- **WHEN** a pushed body turns off the last enabled model
- **THEN** it is refused

### Requirement: Batch of model settings
`PUT /v1/models/batch` SHALL take `{ models: [{ id, rank?, enabled? }] }` and apply
every rank and every enabled flag in one transaction.

#### Scenario: A batch
- **WHEN** a batch sets ranks and flags
- **THEN** they apply together

### Requirement: Null and absent fields of a batch
In a batch a `rank` of `null` SHALL clear it, and an absent field changes nothing.

#### Scenario: A null rank
- **WHEN** an entry has a `null` rank
- **THEN** the rank is cleared

### Requirement: Unknown id in a batch
Like the sync (see "Unknown id in a sync"), a batch SHALL take an id that the local
catalog does not carry.

#### Scenario: An id outside the catalog
- **WHEN** a batch has it
- **THEN** it is stored

### Requirement: Answer of a batch
A batch SHALL answer `200` with `{ models: [{ id, enabled, rank }] }`, one per
requested entry, in request order, as stored.

#### Scenario: An order
- **WHEN** a batch is answered
- **THEN** the entries are in request order

### Requirement: Rank in the batch answer
`rank` SHALL always be present in each answered entry, `null` when unranked.

#### Scenario: An unranked entry
- **WHEN** an entry has no rank
- **THEN** its `rank` is `null`

### Requirement: Empty or malformed batch
An empty `models` or an id that is not `<agent>:<model>` (see "Spelling of a model")
SHALL be `400`.

#### Scenario: A bad batch
- **WHEN** the list is empty or an id is malformed
- **THEN** the answer is `400`

### Requirement: Unknown rank in a batch
An unknown rank in a batch SHALL be `422`.

#### Scenario: A wrong word
- **WHEN** a batch has an unknown rank
- **THEN** the answer is `422`

### Requirement: Batch that disables the whole catalog
A batch that leaves a non-empty local catalog with no model enabled SHALL be `409`
and store nothing.

#### Scenario: All off
- **WHEN** a batch turns off the whole catalog
- **THEN** it stores nothing

### Requirement: Serialized enabled writes
The check and the write of every route that turns models on or off SHALL be one
critical section, so concurrent writes run one after the other and each is checked
against the result of the one before.

#### Scenario: Concurrent writes
- **WHEN** two writes come together
- **THEN** the second is checked against the result of the first

### Requirement: Concurrent writes that disable everything
Two writes that together would leave the catalog with nothing enabled SHALL NOT both
land: the second is `409`.

#### Scenario: Two different models
- **WHEN** two writes each turn off a different model and leave none
- **THEN** one is `409`

### Requirement: Concurrent writes that keep a model
Two writes that enable models, or that leave one on, SHALL both land.

#### Scenario: Two safe writes
- **WHEN** both leave a model on
- **THEN** both land

### Requirement: Ids of the write routes
`PUT /v1/models/enabled` and `PUT /v1/models/rank` SHALL take an id that the
local catalog carries or that the `GET /v1/models` of any `ready` host carries
(`hosts`, "Model id of a host").

#### Scenario: A host-only model
- **WHEN** only a ready host carries a model
- **THEN** it is written on `local` and reaches the host at once

### Requirement: Id that no daemon carries
An id that neither the local catalog nor a `ready` host carries SHALL be `404`.

#### Scenario: An unknown id
- **WHEN** no daemon carries it
- **THEN** the answer is `404`

### Requirement: Last-model rule of the local catalog
The last-model rule (see "Turning off the last model") SHALL read the local catalog
only.

#### Scenario: Host models
- **WHEN** a host has more models
- **THEN** they do not count for the rule

### Requirement: Push of model settings
Each successful write of a rank, of an enabled flag and of a batch SHALL push
the model settings to the hosts at once (`hosts`, "Model push at once").

#### Scenario: A write
- **WHEN** a write succeeds
- **THEN** the settings are pushed

### Requirement: Split of a pin at launch
The launch SHALL split the pin again at the first `:`, and hand the agent the
model half.

#### Scenario: A launch
- **WHEN** an agent is launched on a pin
- **THEN** it gets the model half

#### Scenario: A discovered id
- **WHEN** a discovered catalog id pins agents through the API
- **THEN** it reaches the command of the registry

#### Scenario: A task with a model for its first step
- **WHEN** a task is created with a model for the agent of `specify`
- **THEN** that agent writes the specification on it
