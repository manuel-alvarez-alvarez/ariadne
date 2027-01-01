# Metrics Specification

## Purpose

The metric catalog the daemon records.

In scope:

- every instrument of the catalog, its type, its unit, its attributes, its
  buckets and the place that records it
- the rules that every attribute obeys
- the removal of the ledger

Out of scope:

- how a point is stored, rolled up and retired (`telemetry`)
- the Prometheus and Loki reads and `ariadne query` (`telemetry-query-apis`)
- the shipped dashboard (`dashboards`)

## Requirements

### Requirement: Meter of the instruments
The daemon SHALL record each instrument through the global OpenTelemetry meter
that the telemetry pipeline sets (`telemetry`).

#### Scenario: A recorded instrument
- **WHEN** the daemon records an instrument
- **THEN** it records through the global meter

### Requirement: Storage of the instruments
The telemetry database SHALL keep each instrument.

#### Scenario: A recorded point
- **WHEN** a point is recorded
- **THEN** the telemetry database keeps it

### Requirement: One source of stats
The metrics SHALL be the one source of stats.

#### Scenario: A stat
- **WHEN** a stat is asked for
- **THEN** it comes from the metrics

### Requirement: One recorder
The daemon SHALL be the one recorder: the store records no metric.

#### Scenario: A store write
- **WHEN** the store writes a row
- **THEN** the store records no metric

### Requirement: No id or path in an attribute
An attribute SHALL never hold a goal id, a task id, a session id, a launch id or
a path.

#### Scenario: A finished task
- **WHEN** a finished task is counted
- **THEN** no label holds its id

### Requirement: Repository attribute
`repo` SHALL be the last part of the repository's checkout path, the name that the
`repo ls` path ends in.

#### Scenario: A repository label
- **WHEN** a metric names a repository
- **THEN** `repo` is the last part of its checkout path

#### Scenario: A goal and its orchestrator
- **GIVEN** a goal in the checkout `/src/widgets`
- **WHEN** the goal or the session of its orchestrator is counted
- **THEN** `repo` is `widgets`

### Requirement: Model attribute
`model` SHALL be the catalog id, `<agent>:<model>`.

#### Scenario: A model label
- **WHEN** a metric names a model
- **THEN** `model` is the catalog id

### Requirement: No agent attribute
No instrument SHALL have an `agent` attribute.

#### Scenario: A recorded point
- **WHEN** any instrument records
- **THEN** it has no `agent` attribute

### Requirement: Tool name label
The `tool_name` label of the tool-call and permission metrics SHALL be the stable
provider tool name where ACP supplies one, else its standard `kind`, else
`unknown`. It never uses a display title, tool-call id or tool input.

#### Scenario: An unnamed tool
- **WHEN** ACP supplies no stable provider name
- **THEN** `tool_name` is the standard `kind`, or `unknown`

### Requirement: Call details in the transcript
The display title, the tool-call id and the tool input SHALL remain in the
transcript.

#### Scenario: A tool call
- **WHEN** a tool call is recorded
- **THEN** its call details are in the transcript

### Requirement: Newly recorded points alone
The `tool_name` rule SHALL apply to newly recorded points; existing metric names
and labels remain unchanged.

#### Scenario: An older point
- **WHEN** a point was recorded before the rule
- **THEN** its metric name and labels are unchanged

### Requirement: Label of an absent value
An absent value SHALL be the label `none`: a session with no seat, a task with no
column, a flag that is not raised.

#### Scenario: A session with no seat
- **WHEN** a session with no seat is counted
- **THEN** its `seat` is `none`

#### Scenario: A goal over two repositories
- **GIVEN** a goal that had two repositories before the upgrade
- **WHEN** the goal is counted
- **THEN** its `repo` is the repository that it kept, and not `none`

### Requirement: Monotonic counters
A counter SHALL be monotonic.

#### Scenario: A counter
- **WHEN** a counter is read over time
- **THEN** it does not go down while its writer runs

### Requirement: Unit of a histogram
A histogram SHALL be in seconds.

#### Scenario: A duration
- **WHEN** a histogram records a duration
- **THEN** it is in seconds

### Requirement: Buckets of a histogram
A histogram SHALL have explicit buckets fit to its range, which the meter
provider's View gives it:

```
- lead times, lifetimes and waits on a person: from 1 s to 1 day
- requests, passes and AI decisions: from 1 ms to 30 s
- launches, turns and forge fetches: from 0.5 s to 1 hour
```

#### Scenario: Each range
- **WHEN** the histograms are read
- **THEN** each range has the buckets of the View

### Requirement: Prometheus name of an instrument
The Prometheus name of an instrument SHALL follow the name translation
(`telemetry-query-apis`, "Characters of a Prometheus name", "Unit suffix of a
name", "Total suffix of a counter", "Names of a histogram"): `.` becomes `_`, a
counter ends in `_total`, a unit of `s` adds `_seconds` and a unit of `By` adds
`_bytes`, and a histogram is `_bucket` (with `le`), `_sum` and `_count`.

#### Scenario: The cost of a session
- **WHEN** a running daemon is asked for the cost of a session
- **THEN** it is a series of `ariadne_cost_total`

### Requirement: Recording of task metrics
The daemon SHALL record a task's endings and the time it spends in each status
from the store's change hook, where each task change carries its transition
once.

```
A task has many writers, and the hook sees all of them.
```

#### Scenario: A finished task
- **WHEN** a task finishes
- **THEN** each status it left is counted with the seconds spent there

### Requirement: Recording of a goal ending
A goal's ending SHALL be recorded at the two calls that end it, cancel and
complete.

```
A goal change carries no transition, so the change hook cannot tell an ending
from a later edit of an ended goal.
```

#### Scenario: A cancelled goal
- **WHEN** a goal is cancelled
- **THEN** one ending is recorded

### Requirement: Two endings of one goal
Both calls SHALL end the goal through one check and write in one transaction: of
two endings racing for one goal, one lands and is recorded, and the other is a
409.

#### Scenario: A cancel and a completion
- **WHEN** a cancel and a completion race for one goal
- **THEN** one lands and one ending is counted

#### Scenario: A second cancel
- **WHEN** a second cancel is refused
- **THEN** it counts nothing

### Requirement: Recording of attention
An attention raise and clear SHALL be recorded from the change hook, off each
session row that the store sends after a write of its flag.

#### Scenario: A raised and cleared flag
- **WHEN** a flag is raised and then cleared
- **THEN** the raise, the clear, the wait and the pending flag are counted

### Requirement: Flag raised before the daemon started
A flag first seen with an `attention_since` from before the daemon started SHALL
count no raise.

#### Scenario: A flag of an earlier daemon
- **WHEN** the daemon first sees a flag from before its start
- **THEN** no raise is counted

### Requirement: Recording of a run end
A run's end SHALL be recorded from the change hook, off the first committed row
of a launch that is no longer live.

#### Scenario: A run that ends
- **WHEN** a run ends
- **THEN** one ending and one lifetime are counted

### Requirement: One count for a launch
A repeated end, a kill and the end its agent reports after it, and every later
write of the ended row SHALL count nothing more: they carry the same launch. The
session's next launch ends on its own.

#### Scenario: A repeated end
- **WHEN** a run's end is reported several times
- **THEN** it counts one ending and one lifetime

#### Scenario: A kill and a report
- **WHEN** a kill is followed by the end its agent reports
- **THEN** they are one end

#### Scenario: The next launch
- **WHEN** the session launches again and ends
- **THEN** that launch ends on its own

### Requirement: Ends from before the daemon started
A row that ended before the daemon started SHALL count nothing.

#### Scenario: An old ended row
- **WHEN** the daemon writes a row that ended before its start
- **THEN** nothing is counted

### Requirement: Step of a usage write
A usage write SHALL record the step that the counter of each kind rose, as the
store answers it from the read and the write of one transaction. Two reports
racing on one source each count their own step.

#### Scenario: Deltas by label
- **WHEN** usage is written
- **THEN** its deltas are counted by kind, model, seat and repository

#### Scenario: Racing reports
- **WHEN** reports race on one source
- **THEN** each step is counted once

### Requirement: Counter of ended tasks
`ariadne.tasks.ended` SHALL be a counter with `status`, `step`, `landed`,
`workflow`, `repo` and `model`, recorded at the change hook on a transition to
`finished`, `cancelled` or `failed`.

#### Scenario: A finished task
- **WHEN** a task finishes
- **THEN** one ending is counted with its column, model, workflow, repository and
  landing

### Requirement: Lead time of a task
`ariadne.task.lead_time` SHALL be a histogram in `s` with `status`, `step`,
`workflow` and `repo`, recorded at the same transition, from the task's creation
to the ending.

#### Scenario: A finished task
- **WHEN** a task finishes
- **THEN** one lead time is recorded

### Requirement: Time of a task in a status
`ariadne.task.status_time` SHALL be a histogram in `s` with `status`, the status
left, recorded at the change hook on each transition, from the transition before
it (or the task's creation).

#### Scenario: A left status
- **WHEN** a task leaves a status
- **THEN** the seconds spent there are recorded

### Requirement: Counter of ended goals
`ariadne.goals.ended` SHALL be a counter with `status`, `workflow` and `repo`,
recorded at goal cancel and complete.

#### Scenario: A completed goal
- **WHEN** a goal is completed
- **THEN** one ending is counted with its repository

### Requirement: Lead time of a goal
`ariadne.goal.lead_time` SHALL be a histogram in `s` with `status` and
`workflow`, recorded at goal cancel and complete, from the goal's creation.

#### Scenario: A cancelled goal
- **WHEN** a goal is cancelled
- **THEN** one lead time is recorded

### Requirement: Counter of ended sessions
`ariadne.sessions.ended` SHALL be a counter with `status`, `seat`, `model`,
`step` and `attention_reason`, recorded at the change hook on the first committed
row of a launch that is no longer live.

#### Scenario: A run that ends
- **WHEN** a run ends
- **THEN** one ending is counted

### Requirement: Lifetime of a session
`ariadne.session.lifetime` SHALL be a histogram in `s` with `seat`, `model` and
`step`, recorded at the same row, from the launch (or the creation) to the end.

#### Scenario: A run that ends
- **WHEN** a run ends
- **THEN** one lifetime is recorded

### Requirement: Counter of tokens
`ariadne.tokens` SHALL be a counter with `kind` (`input`, `cached_input`,
`output`), `model`, `seat`, `repo` and `step`, recorded at each usage write, ACP
and ingestion, by the delta it adds.

#### Scenario: A usage write
- **WHEN** usage is written
- **THEN** its tokens are counted by kind

### Requirement: Counter of cost
`ariadne.cost` SHALL be a counter in USD with `model`, `seat`, `repo` and `step`,
recorded at each usage write, ACP and ingestion, by the cost it adds.

#### Scenario: Cost labels
- **WHEN** a usage write adds cost
- **THEN** it is counted under the same labels as the tokens

#### Scenario: A cost that an ACP session reports
- **WHEN** an ACP session reports a cost
- **THEN** the daemon answers it as a series of `ariadne_cost_total`

#### Scenario: Usage that an event brings
- **WHEN** an event brings usage
- **THEN** the daemon answers its cost as a series of `ariadne_cost_total`

### Requirement: Counter of switches
`ariadne.switches` SHALL be a counter with `reason`, `automatic`, `same_agent`,
`from_model` and `to_model`, recorded at a switch of a session, before the pin
moves.

#### Scenario: A requested cross-agent switch
- **WHEN** a cross-agent switch is requested
- **THEN** the models left and entered are counted

### Requirement: Counter of permission answers
`ariadne.permissions` SHALL be a counter with `decided_by`, `answer` and
`tool_name`, recorded at each ACP permission answer, by its stable tool identity.

#### Scenario: A console answer
- **WHEN** a permission is answered in the console
- **THEN** it is counted by its stable provider name, or by category where
  unnamed

### Requirement: Wait for a permission
`ariadne.permission.wait` SHALL be a histogram in `s` with `decided_by`, recorded
at each ACP permission answer, from the request to the answer.

#### Scenario: An answered permission
- **WHEN** a permission is answered
- **THEN** its wait is recorded

### Requirement: Counter of raised flags
`ariadne.attention.raised` SHALL be a counter with `reason`, recorded at the
change hook when a flag is raised.

#### Scenario: A raised flag
- **WHEN** a flag is raised
- **THEN** one raise is counted

### Requirement: Counter of cleared flags
`ariadne.attention.cleared` SHALL be a counter with `reason`, recorded at the
change hook when a flag is cleared or replaced.

#### Scenario: A cleared flag
- **WHEN** a flag is cleared
- **THEN** one clear is counted

### Requirement: Wait of a flag
`ariadne.attention.wait` SHALL be a histogram in `s` with `reason`, recorded at
the change hook when a flag is cleared or replaced, from `attention_since` to the
clear.

#### Scenario: A cleared flag
- **WHEN** a flag is cleared
- **THEN** its wait is recorded

### Requirement: No record for a falling delta
A delta below zero SHALL record nothing, so spend moves while a turn runs and
never goes down.

#### Scenario: A smaller total
- **WHEN** a usage write has a smaller total
- **THEN** it counts nothing

### Requirement: Cost of a usage write
A usage write SHALL record in `ariadne.cost` the cost that the store says it
added (`http-api-event-stream-and-usage`).

#### Scenario: An added cost
- **WHEN** a usage write adds cost
- **THEN** `ariadne.cost` counts it in USD

### Requirement: No record for no added cost
An addition of zero or below SHALL record nothing. Thus, after a reported cost
corrects a computed one down, the counter is above the stored cost.

#### Scenario: A correction down
- **WHEN** a reported cost corrects a computed one down
- **THEN** it counts nothing

### Requirement: Startup backfill not counted
The startup backfill (`http-api-event-stream-and-usage`) is not a usage write,
so its estimates SHALL NOT be counted.

#### Scenario: A backfill
- **WHEN** the startup backfill writes estimates
- **THEN** `ariadne.cost` does not count them

### Requirement: Landed attribute
`landed` SHALL be whether the task carries the commit its change landed as.

#### Scenario: A landed task
- **WHEN** a finished task has its landing commit
- **THEN** its ending names it as landed

### Requirement: Model of a task
The `model` of a task SHALL be the model of the agent of its first column with
`gate: committed` (`workflows`), or, where the workflow names no such column,
the model of the agent of its last column.

#### Scenario: A later column on another model
- **WHEN** a task finishes on a later column on another model than its
  committed-gate column
- **THEN** it names the model of the committed-gate column

### Requirement: Task with no column
A task that never reached a column SHALL name no model.

#### Scenario: A task cancelled early
- **WHEN** a task is cancelled before its first column
- **THEN** it names no column and no model

### Requirement: Answer attribute of a permission
`answer` SHALL be `allow` where the chosen option is an allowing one or the AI
model allowed, `cancelled` where no option was chosen, else `deny`.

#### Scenario: No option
- **WHEN** no option was chosen
- **THEN** `answer` is `cancelled`

#### Scenario: An allowing option
- **WHEN** an allowing option was chosen
- **THEN** `answer` is `allow`

### Requirement: Step attribute
`step` SHALL be the workflow column id of an agent session's staffed task agent.
A session that no column staffs — the orchestrator's, a reviewer's, a keeper's —
carries `none`.

#### Scenario: A session on no column
- **WHEN** a session on no column is counted
- **THEN** its `step` is `none`

### Requirement: Gauge of active tasks
`ariadne.tasks.active` SHALL be a gauge with `status`, each status but the three
endings.

#### Scenario: A running task
- **WHEN** the gauges are collected
- **THEN** a running task is counted under its status

### Requirement: Gauge of active goals
`ariadne.goals.active` SHALL be a gauge with `status`, each status but
`completed` and `cancelled`.

#### Scenario: An open goal
- **WHEN** the gauges are collected
- **THEN** an open goal is counted under its status

### Requirement: Gauge of live sessions
`ariadne.sessions.live` SHALL be a gauge with `status`, `seat` and `step`.

#### Scenario: A live session
- **WHEN** the gauges are collected
- **THEN** a live session is counted

### Requirement: Gauge of pending flags
`ariadne.attention.pending` SHALL be a gauge with `reason`.

#### Scenario: A pending flag
- **WHEN** the gauges are collected
- **THEN** a pending flag is counted by its reason

### Requirement: Counts read on each collection
Each collection SHALL read these counts off the store.

#### Scenario: A collection
- **WHEN** the live-state gauges are collected
- **THEN** they read the store

### Requirement: Runtime of a gauge read
A gauge read SHALL run on a small runtime of the metrics module's own, never on
a daemon thread that a flush may be blocking: a gauge callback runs on the
metric reader's own thread.

#### Scenario: A flush
- **WHEN** a gauge is read while a flush blocks a daemon thread
- **THEN** the read is not on that thread

### Requirement: Failed gauge read
A read that fails, or takes longer than 2 s, SHALL observe nothing for that gauge
and forget nothing it saw.

#### Scenario: A failed read
- **WHEN** a gauge read fails
- **THEN** it observes nothing and reports no zero

### Requirement: Zero for an emptied attribute set
An attribute set that the gauge reported before SHALL report zero only where a
successful read no longer holds it.

#### Scenario: A status that empties
- **WHEN** a successful read no longer holds a status
- **THEN** that status reads zero

### Requirement: Series of a gauge that observes nothing
A gauge that observes nothing SHALL NOT mean "no change": the store ends its
series at that export (`telemetry`, "End of a series").

#### Scenario: A silent gauge
- **WHEN** a gauge observes nothing at an export
- **THEN** its series ends there

### Requirement: Duration of a request
`http.server.request.duration` SHALL be a histogram in `s` with
`http.request.method`, `http.route` and `http.response.status_code`, recorded at
a layer on the router that both the socket and the TCP listener serve.

#### Scenario: A request
- **WHEN** a request is served
- **THEN** it is timed under its route template

### Requirement: Duration of a scheduler pass
`ariadne.scheduler.tick.duration` SHALL be a histogram in `s`, recorded at each
periodic full reconciliation.

#### Scenario: A scheduler pass
- **WHEN** a scheduler pass runs
- **THEN** it is timed

### Requirement: Counter of launches
`ariadne.acp.launches` SHALL be a counter with `outcome` (`ready`, `failed`,
`spawn_failed`), recorded at the ACP runtime's spawn and its `session_start` or
`session_end`.

#### Scenario: A ready launch
- **WHEN** an agent run starts
- **THEN** its ready launch is counted

### Requirement: Duration of a launch
`ariadne.acp.launch.duration` SHALL be a histogram in `s` with `outcome`,
recorded at the same events, from the spawn to the session ready, or to its end
before that.

#### Scenario: A launch
- **WHEN** an agent run starts
- **THEN** its launch time is recorded

### Requirement: Duration of a forge fetch
`ariadne.forge.poll.duration` SHALL be a histogram in `s` with `repo` and
`outcome` (`ok`, `rate_limited`, `failed`), recorded at each fetch of a
repository's requests.

#### Scenario: A fetch
- **WHEN** the requests of a repository are fetched
- **THEN** the fetch is timed by repository and outcome

### Requirement: Counter of webhook deliveries
`ariadne.forge.webhooks` SHALL be a counter with `outcome` (`accepted`,
`refused`, `failed`), recorded at each webhook delivery.

#### Scenario: A refused delivery
- **WHEN** a webhook delivery is refused
- **THEN** it is counted

### Requirement: Gauge of event stream followers
`ariadne.events.stream.clients` SHALL be a gauge, recorded at the followers of
`/v1/events/stream`.

#### Scenario: A follower
- **WHEN** a follower of the event stream follows
- **THEN** it is counted while it follows

### Requirement: Counter of stream resyncs
`ariadne.events.stream.resyncs` SHALL be a counter, recorded at each follower of
the stream that fell behind.

#### Scenario: A lagged follower
- **WHEN** a follower lags
- **THEN** a resync is counted

### Requirement: Gauge of database size
`ariadne.db.size` SHALL be a gauge in `By` with `file`, the size of `ariadne.db`
and `telemetry.db`, read on collection.

#### Scenario: A collection
- **WHEN** the gauges are collected
- **THEN** the database size is read

### Requirement: Counter of retention deletes
`ariadne.telemetry.deleted` SHALL be a counter with `table`, recorded at the
retention sweep (`telemetry`), by the rows it deleted.

#### Scenario: A retention pass
- **WHEN** the retention pass deletes rows
- **THEN** it counts what it deletes

### Requirement: Counter of CPU time
`process.cpu.time` SHALL be a counter in `s`, the process CPU clock, read on
collection.

#### Scenario: A collection
- **WHEN** the metrics are collected
- **THEN** the CPU time is read

### Requirement: Gauge of memory
`process.memory.usage` SHALL be a gauge in `By`, the resident memory, read on
collection.

#### Scenario: A collection
- **WHEN** the metrics are collected
- **THEN** the resident memory is read

### Requirement: Route template of a request
`http.route` SHALL be the matched route template, never the path.

#### Scenario: A request with an id
- **WHEN** a request has an id in its path
- **THEN** no label holds the path

### Requirement: Routes that are not timed
The layer SHALL leave out `/v1/events/stream`, `/v1/logs/stream`, a session's
console stream and its terminal WebSocket, and every route under `/otlp/`,
`/api/v1/` and `/loki/`.

#### Scenario: A stream
- **WHEN** an event stream is served
- **THEN** its request is not timed

### Requirement: Counter of turns
`ariadne.turns` SHALL be a counter with `seat`, `model` and `step`, recorded at
each stored `stop`.

#### Scenario: A turn
- **WHEN** an agent run stops a turn
- **THEN** the turn is counted

### Requirement: Duration of a turn
`ariadne.turn.duration` SHALL be a histogram in `s` with `seat`, `model` and
`step`, recorded at each stored `stop`, from its `user_prompt_submit`.

#### Scenario: A turn
- **WHEN** an agent run stops a turn
- **THEN** its duration is recorded

### Requirement: Counter of tool calls
`ariadne.tool_calls` SHALL be a counter with `tool_name` and `model`, recorded at
each stored `pre_tool_use`, by its stable tool identity.

#### Scenario: A tool call
- **WHEN** an agent run makes a tool call
- **THEN** it is counted by its stable provider name, or by category where
  unnamed

### Requirement: Counter of AI permission decisions
`ariadne.ai_permissions.decisions` SHALL be a counter with `verdict` (`allow`,
`deny`, `ask`, `unanswered`), recorded at each decision of the AI permission
model (`the-ai-permission-mode`).

#### Scenario: A decision
- **WHEN** the AI permission model decides
- **THEN** the decision is counted by verdict

### Requirement: Latency of AI permission decisions
`ariadne.ai_permissions.latency` SHALL be a histogram in `s`, recorded at each
decision of the AI permission model.

#### Scenario: A decision
- **WHEN** the AI permission model decides
- **THEN** the decision is timed

### Requirement: Drop of the stats ledger table
A database migration SHALL drop the table of the stats ledger from `ariadne.db`.

#### Scenario: A migrated database
- **WHEN** the migration runs on `ariadne.db`
- **THEN** the ledger table is gone

### Requirement: Removal of the stats routes
The routes under `/v1/stats/*`, their answer types, and the ledger code of the
store and the daemon SHALL be gone.

#### Scenario: A stats route
- **WHEN** a route under `/v1/stats/` is called
- **THEN** there is no such route
