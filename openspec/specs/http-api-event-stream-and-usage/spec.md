# HTTP API, event stream and usage Specification

## Purpose

The surface of the daemon: what it listens on, the shape of a reply, the stream
that clients follow, the agent events that it records, and the token and cost
accounting behind every row.

In scope:

- the transports
- the DTO and error envelope
- OpenAPI
- the SSE stream and its guarantees
- how an agent event is ingested and summarized
- the agent flag and daemon log endpoints
- how token usage and its cost are rolled up

Out of scope:

- the CLI that consumes this (`command-line-interface`)
- the desktop app that consumes it (`desktop-app`)
- the ACP runtime that reports the agent events (`acp-runtime`)
- the price table (`model-prices`)

Known gaps:

- An agent with no transcript found falls back to its prompt responses. An
  adapter that reports neither supported usage shape then leaves its session
  and task usage at zero. That fallback is only as whole as the adapter
  makes it: older releases of codex-acp answer a prompt with the usage of the
  last model request of the turn, not of the turn.
- A request that an agent writes to no file is not counted. Codex adds nothing
  to its total for a compaction. Claude Code reports a few thousand tokens more
  for most launches than its files hold, and more than that for a few. The cost
  that claude reports includes them.
- A turn that fails gives no prompt response, so an agent with no transcript
  loses the usage of that turn.
- Claude Code shortens a project slug longer than 200 characters and adds a
  hash. Such a transcript of a worktree is not found, and the launch falls back.
  A Claude Code resume that writes a new file under a new id is not followed
  either.
- Claude bills a cache write that lives one hour at two times the input price.
  The price table has only the price of a five-minute one, so the computed cost
  of such a write is too low. The next cost that claude reports corrects it. A
  backfilled cost stays too low, because the usage of an earlier release has no
  cache-write counter and prices those tokens as fresh input.
- Where the transcript of a resumed claude conversation is not found, its saved
  total is not known. If such a launch reports a cost and ends before any of its
  usage is read, all of that total is its cost.
- Where claude does not answer the first start after the upgrade, the past
  sessions on its aliases keep an empty cost.
- An Antigravity prompt that never gets a `USER_INPUT` line makes the count of
  prompts one too high (see "Prompt of an Antigravity line"). A later line of a
  turn then reads as a line of an earlier prompt. While that turn runs, its
  requests are not added to what the ended turns spent. The figure rises only
  where the lines of the launch hold more than that. Below it, a line can still
  move tokens to the price of its model. A resumed launch can lag like this for
  all of its turns. It keeps the price of the model of the session for a request
  that it takes for a request of an earlier launch. The tokens at the end of each
  turn still match the prompt responses. In 40 real sessions, each recorded
  prompt that started a turn had its line. A message that went into a running
  turn was not measured.

## Requirements

### Requirement: Unix socket of the daemon
The daemon SHALL listen on the unix socket `~/.ariadne/ariadne.sock`.

#### Scenario: A started daemon
- **WHEN** the daemon starts
- **THEN** it listens on the unix socket

### Requirement: Mode of the unix socket
The unix socket SHALL have the mode `0600` from its creation.

#### Scenario: A new socket
- **WHEN** the daemon creates the socket
- **THEN** only its owner can use it from that moment

### Requirement: TCP address for the desktop app
The daemon MAY also listen on a loopback TCP address for the desktop app, and
SHALL NOT be required to do it.

#### Scenario: A loopback TCP listener
- **WHEN** `tcp_listen` is a loopback address
- **THEN** the daemon listens on it with no error

### Requirement: Refusal of a non-loopback TCP address
A `tcp_listen` that is not a loopback address SHALL be refused at startup and by
`ariadned --check-config`. The refusal SHALL direct the user to an SSH tunnel.

#### Scenario: A public address at startup
- **WHEN** the daemon starts with a `tcp_listen` that is not a loopback address
- **THEN** the start is refused

#### Scenario: A public address in a configuration check
- **WHEN** `ariadned --check-config` reads a `tcp_listen` that is not a loopback
  address
- **THEN** the check refuses it

### Requirement: Host of a TCP request
A TCP request MUST carry a loopback Host: `localhost`, `127.0.0.1` or `[::1]`,
each optionally with a port.

#### Scenario: A Host that is not loopback
- **WHEN** a TCP request carries a Host of another machine
- **THEN** the request is refused

### Requirement: Origin of a TCP request
A TCP request MAY carry no Origin. An Origin that a TCP request carries MUST be
an allowed Origin.

#### Scenario: An Origin that is not allowed
- **WHEN** a TCP request carries an Origin that is not allowed
- **THEN** the request is refused

#### Scenario: A request with no Origin
- **WHEN** a TCP request with a loopback Host carries no Origin
- **THEN** the absent Origin is no error

### Requirement: Allowed origins
The allowed origins SHALL be the packaged app, the development server, and the
serialized `scheme://host[:port]` values in `tcp_allowed_origins`.

#### Scenario: A value in another form
- **WHEN** `tcp_allowed_origins` has a value that is not a serialized origin
- **THEN** the configuration is refused

### Requirement: Origin check on the unix socket
The unix socket SHALL have the same Origin check as TCP.

#### Scenario: The app on the socket
- **WHEN** a request on the socket carries the allowed Origin of the app
- **THEN** the daemon accepts it

#### Scenario: Another origin on the socket
- **WHEN** a request on the socket carries an Origin that is not allowed
- **THEN** the daemon refuses it

### Requirement: Host of a request on the unix socket
The unix socket SHALL accept a missing Host, a loopback Host, or a hex-encoded
absolute socket path, optionally suffixed with `:0`. An SSH forward (`hosts`)
puts the socket of a worker on a loopback port where the desktop app calls it.
The socket client of the CLI sends no Origin and a Host that encodes the socket
path.

#### Scenario: The socket client of the CLI
- **WHEN** the real socket client calls the router of the socket
- **THEN** the request reaches it

### Requirement: Source of the API types
The DTOs and the error shape SHALL live in one API crate. They are the single
source of truth for the OpenAPI document from which every client generates.

#### Scenario: A client that generates its types
- **WHEN** a client generates from the OpenAPI document
- **THEN** its types are the DTOs of the API crate

### Requirement: Endpoints in the OpenAPI document
Every API endpoint SHALL appear in the OpenAPI document.

#### Scenario: The cancel and terminal endpoints
- **WHEN** a client reads the OpenAPI document
- **THEN** it has the cancel endpoint, and the terminal endpoint with its
  messages

#### Scenario: The doctor and models endpoints
- **WHEN** a client reads the OpenAPI document
- **THEN** it has the doctor endpoint, and the models endpoint with nothing to
  filter by

### Requirement: Redirect of the docs route
`/docs` SHALL redirect to `/docs/`.

#### Scenario: The path with no slash
- **WHEN** a browser gets `/docs`
- **THEN** the daemon redirects it to `/docs/`

### Requirement: Swagger UI of the docs route
`/docs/` SHALL serve the embedded Swagger UI and its assets.

#### Scenario: The page and its assets
- **WHEN** a browser gets the documentation page and its CSS and JavaScript
  assets
- **THEN** the daemon serves them

### Requirement: Document of the Swagger UI
The initializer of the Swagger UI SHALL load `/api-docs/openapi.json` from the
daemon.

#### Scenario: The schema that the page loads
- **WHEN** the documentation page loads its schema
- **THEN** the daemon serves its own OpenAPI document

### Requirement: Forge webhook ingress
The separate forge webhook ingress SHALL follow `webhooks-and-tunnel`.

#### Scenario: A delivery from a forge
- **WHEN** a forge sends a webhook to the separate ingress
- **THEN** the ingress treats it as `webhooks-and-tunnel` says

### Requirement: Refusal envelope
A refusal SHALL be an envelope with a machine-readable code and one sentence that
a person can act on.

#### Scenario: A refused request
- **WHEN** the daemon refuses a request
- **THEN** the answer has a code and one sentence

### Requirement: Sentence of a refused transition
Where a transition was refused, the sentence of the refusal SHALL be the own
explanation of the state machine (`goal-and-task-lifecycle`).

#### Scenario: A refused transition
- **WHEN** the state machine refuses a transition
- **THEN** the sentence of the answer is its explanation

### Requirement: Unknown field in a request body
A request DTO that opts into unknown-field denial SHALL refuse a body that
carries a field that the DTO does not declare, in the refusal envelope.

#### Scenario: A field that the DTO does not declare
- **WHEN** a body carries a field that its DTO does not declare
- **THEN** the daemon refuses it in the refusal envelope

### Requirement: Name of the unknown field
The refusal of an unknown field SHALL name the field.

#### Scenario: A refused field
- **WHEN** the daemon refuses a body for an unknown field
- **THEN** the refusal names that field

### Requirement: Unknown field in a response
A response DTO SHALL NOT deny a field.

#### Scenario: A response with a new field
- **WHEN** a reader decodes a response that has a field that the DTO does not
  declare
- **THEN** the field is no error

### Requirement: Agents of a task request
The task requests SHALL take `agents`, one for each column.

#### Scenario: A task with three columns
- **WHEN** a task request names one agent for each of three columns
- **THEN** the task has the three agents

### Requirement: Column of a task
`TaskDto.step` SHALL be the column that the task is in.

#### Scenario: A task that walks its columns
- **WHEN** a task passes from the column `develop` to the column `review`
- **THEN** `TaskDto.step` is `review`

### Requirement: No landing in a task request
The create and the edit of a task SHALL NOT take a landing: a task takes that of
its repository at its creation (`goal-and-task-lifecycle`, "Landing of a task").
A read of the task gives it (see "Landing of a task in a read").

#### Scenario: The fields in OpenAPI
- **WHEN** a client reads the OpenAPI document
- **THEN** neither the create request nor the edit request of a task has a field
  for a landing

### Requirement: Form of a merge commit in a request
A `merge_commit` of a request, on `POST /v1/tasks/{id}/transitions` and on `POST
/v1/tasks/{id}/step/complete` alike, SHALL be a hex sha of 7 to 64 characters,
else it gets 422 `invalid_request`. A later call hands it to git as the commit
that a `merged` or `request-merged` gate verifies (`workflows`).

#### Scenario: A bad merge commit on a step
- **WHEN** a step completion carries a `merge_commit` that starts with `-` or has
  a non-hex character
- **THEN** the daemon answers 422

#### Scenario: A bad merge commit on a transition
- **WHEN** a transition carries a `merge_commit` that starts with `-` or has a
  non-hex character
- **THEN** the daemon answers 422

### Requirement: Request URL of a task
`TaskDto.pr_url` SHALL be the request that a column of the task opened, such as
the `land` column of a task whose `landing` is `pr`.

#### Scenario: A task with an opened request
- **WHEN** the `land` column of a task opens a request
- **THEN** `TaskDto.pr_url` is that request

### Requirement: Request URL of a task with an operation
A task with an `operation` (`reviewing-a-request`) that opened no request SHALL
carry its associated request URL in `TaskDto.pr_url`.

#### Scenario: A review task
- **WHEN** a client reads the task of a review
- **THEN** `TaskDto.pr_url` is the URL of the reviewed request

### Requirement: Stored request URL of a task with an operation
The associated request URL of a task with an `operation` SHALL be in the response
only. The stored `pr_url` of the task stays null, so no reader of it in the
daemon changes.

#### Scenario: The stored field of a review task
- **WHEN** the response of a review task carries the request URL
- **THEN** the stored `pr_url` of the task is null

### Requirement: Stacked dependencies of a task
`TaskDto.stacked_on` SHALL be a list of the ids of the dependencies that the
task started on before they finished (`goal-and-task-lifecycle`, "Stacked
upstreams of a task") and that have not finished. It is empty for every other
task.

#### Scenario: A stacked start
- **WHEN** a task starts on dependencies that have not finished
- **THEN** `stacked_on` lists them, and the reason of the task names them

### Requirement: Absent stacked dependencies
An absent `stacked_on` SHALL read as an empty list, so that an older far host
still decodes.

#### Scenario: A task from an older far host
- **WHEN** a task of an older far host has no `stacked_on`
- **THEN** it decodes with an empty list

### Requirement: Fat event of each write
Every write SHALL emit a fat event: the whole changed entity, so that a client
can apply it with no second read.

#### Scenario: A write over HTTP
- **WHEN** a client changes an entity over HTTP
- **THEN** the stream carries the whole entity

#### Scenario: A write of the launcher
- **WHEN** the launcher writes a session
- **THEN** the stream carries a session event

### Requirement: Transition in a task event
The event of a task transition SHALL carry the transition that caused it, whether
the transition came through HTTP or from the scheduler.

#### Scenario: A transition over HTTP
- **WHEN** a transition comes through HTTP
- **THEN** `task_updated` carries that transition

#### Scenario: A transition of the scheduler
- **WHEN** the scheduler makes a transition with no HTTP request
- **THEN** `task_updated` is on the stream

### Requirement: Format of the stream
The event stream SHALL be SSE.

#### Scenario: A client that opens the stream
- **WHEN** a client opens the event stream
- **THEN** the daemon answers with SSE frames

### Requirement: Heartbeat at the start of the stream
The stream SHALL open with a heartbeat.

#### Scenario: A new stream
- **WHEN** a client opens the stream
- **THEN** the first frame is a heartbeat

### Requirement: Filters of the stream
The stream SHALL honor the filters of each client.

#### Scenario: A filtered client
- **WHEN** a client opens the stream with a filter
- **THEN** it gets only the frames that pass the filter

### Requirement: Resync of a client that lags
When a client lags, the stream SHALL signal a resync, and SHALL NOT drop events
silently.

#### Scenario: A lagging client
- **WHEN** a client lags behind the stream
- **THEN** it gets a resync signal

### Requirement: Close of a lagging stream
The stream of a client that lags SHALL close.

#### Scenario: After the resync signal
- **WHEN** the stream signals a resync to a lagging client
- **THEN** the stream closes

### Requirement: Posts of a source daemon
A stream that names a `source` daemon SHALL also carry the `source_post` frames
of that source (`posts-to-a-session`, "source_post frame").

#### Scenario: A stream with a source
- **WHEN** a client opens the stream with a `source` daemon
- **THEN** the stream carries the `source_post` frames of that source

### Requirement: CORS of the daemon
CORS, on TCP and on the socket, SHALL allow only the allowed origins of the app,
its HTTP methods and its request headers.

#### Scenario: A preflight from the app
- **WHEN** the app sends a preflight and then a cross-origin call
- **THEN** CORS allows them

### Requirement: Refused Host or Origin
A refused Host or Origin SHALL get `403` in the normal `forbidden` envelope, for
every route, event stream and terminal WebSocket.

#### Scenario: A terminal upgrade from a refused origin
- **WHEN** a terminal WebSocket upgrade carries a refused Origin
- **THEN** the answer is 403

### Requirement: No CORS headers on a refusal
The answer to a refused Host or Origin SHALL NOT include a CORS allow header, for
every route, event stream and terminal WebSocket.

#### Scenario: A refused stream
- **WHEN** a client with a refused Origin opens the event stream
- **THEN** the 403 has no CORS allow header

### Requirement: Session events on the stream
The stream SHALL also carry session events: launches, ingested agent events,
attention raised and cleared, and a head of a task branch that moves
(`repositories-branches-and-worktrees`).

#### Scenario: A launched session
- **WHEN** the launcher starts a session
- **THEN** the stream carries the launch

### Requirement: Frame of an agent event
An agent event on the domain stream is the exception to the fat event (see "Fat
event of each write"). Its frame SHALL be an `AgentEventSummaryDto` with the id,
the session id, the task id, the kind, the `summary` (see "Summary of an agent
event") and the time, and SHALL carry no payload. A payload reaches 1 MB, and
every client reads every frame.

#### Scenario: An agent event on the stream
- **WHEN** an agent event reaches the domain stream
- **THEN** its frame has no payload

#### Scenario: A client that reads the frame
- **WHEN** `ariadne events` prints an agent event from the stream
- **THEN** it reads the same as the same event from the listing

#### Scenario: The activity in the desktop app
- **WHEN** the desktop app gets the frame and reads the session again
- **THEN** it shows the activity of the session

### Requirement: Whole agent event in the listing
`GET /v1/events` SHALL answer the whole agent event, with its payload.

#### Scenario: A listed agent event
- **WHEN** a client reads the listing
- **THEN** the event carries its whole payload

### Requirement: HTTP access to a session
A session SHALL be read and driven over HTTP through its row, its kill, its
resume and its switch.

#### Scenario: A session row
- **WHEN** a client reads a session over HTTP
- **THEN** it gets the row of the session

### Requirement: Switch route of a session
`POST /v1/sessions/{id}/switch` SHALL take the body `SwitchSessionRequest` and
answer the new `SessionDto` with `switched_from`
(`sessions-terminals-and-logs`).

#### Scenario: The route in OpenAPI
- **WHEN** a client reads the OpenAPI document
- **THEN** it has the switch route with `SwitchSessionRequest`, and a
  `SessionDto` with `switched_from`

### Requirement: Console routes of a session
A session SHALL be read and driven over HTTP through its console input, cancel,
file paths and queue: `/v1/sessions/{id}/console/input`, `/console/cancel`,
`/console/files` and `/console/queue/{message_id}`
(`sessions-terminals-and-logs`, `acp-runtime`).

#### Scenario: A cancel
- **WHEN** a client posts to `/v1/sessions/{id}/console/cancel`
- **THEN** the daemon drives the console of that session

### Requirement: Trajectory routes of a session
A session SHALL be read over HTTP through its trajectory: `GET
/v1/sessions/{id}/trajectory`, `/trajectory/stream`,
`/trajectory/turns/{turn_id}/steps`, `/trajectory/items/{item_id}` and
`/trajectory/blobs/{event_id}/{index}` (`trajectory`).

#### Scenario: The snapshot and its stream
- **WHEN** a client follows the trajectory stream
- **THEN** it gets a snapshot, then updates, and text as appends

#### Scenario: The detail of a call
- **WHEN** a client reads the detail of a call
- **THEN** it gets its command, its progress, and its raw data on demand

#### Scenario: The routes and types in OpenAPI
- **WHEN** a client reads the committed API document
- **THEN** it has the routes of the turns, the steps, a call and a blob, and
  every trajectory type

### Requirement: Terminal WebSocket of a session
The one WebSocket, `/console/terminal` (`sessions-terminals-and-logs`), SHALL
serve the full-screen console drawn as terminal bytes for an emulator. It reads
the keys, mouse and size of the emulator.

#### Scenario: An attached emulator
- **WHEN** an emulator connects to `/console/terminal`
- **THEN** it gets the console as terminal bytes

### Requirement: Messages of the terminal WebSocket
The messages of the terminal WebSocket SHALL be DTOs of the API crate like every
other.

#### Scenario: The messages in OpenAPI
- **WHEN** a client reads the OpenAPI document
- **THEN** it has the messages of the terminal WebSocket

### Requirement: No access to the terminal of an agent
No endpoint SHALL type into, resize or read the own terminal of an agent.

#### Scenario: The console of a session
- **WHEN** a client drives a session through its console routes
- **THEN** no key reaches the own terminal of the agent

### Requirement: No endpoint for agent reports
No endpoint SHALL be one that an agent reports events to. The own ACP runtime of
the daemon is the one reporter, and it ingests in process.

#### Scenario: An event of an agent
- **WHEN** an agent does a tool call
- **THEN** the runtime of the daemon ingests it with no HTTP request

### Requirement: Session listing
`GET /v1/sessions` SHALL list sessions of tasks and PR reviews.

#### Scenario: A page of sessions
- **WHEN** a client reads `GET /v1/sessions`
- **THEN** the page lists the sessions of tasks and reviews

### Requirement: Fields of a session page
`SessionPageDto` SHALL carry `sessions`, `next_cursor`, `total` and
`unreachable_hosts` after filters.

#### Scenario: A worker that does not answer
- **WHEN** a worker does not answer a listing, or stalls its answer body
- **THEN** the page keeps the local rows and names the host in
  `unreachable_hosts`

#### Scenario: The query and page in OpenAPI
- **WHEN** a client reads the OpenAPI document
- **THEN** it has the session query and the page DTO

### Requirement: Fields of a session entry
Each entry of a session page SHALL carry its session fields and the title of its
task or request.

#### Scenario: A session of a task
- **WHEN** the page has a session of a task
- **THEN** its entry carries the title of the task

### Requirement: Column of a session entry
The entry of an agent SHALL also carry `step`, the workflow column of that agent
(`workflows`).

#### Scenario: The session of an agent
- **WHEN** the page has the session of an agent of a column
- **THEN** `step` names that column

### Requirement: Host of a session
Each session entry and each `SessionDto` SHALL carry `host`: `local`, or the host
of its far task.

#### Scenario: The fields in OpenAPI
- **WHEN** a client reads the OpenAPI document
- **THEN** the session types have `host` and `host_daemon_id`

### Requirement: Daemon of a session and a task
Each session entry, each `SessionDto` and each `TaskDto` SHALL carry
`host_daemon_id`: the durable ID of the daemon that runs it, the own ID of this
daemon, or the ID of the worker for a far task (`hosts`, "Daemon ID of far
rows").

#### Scenario: A far row and a local row
- **WHEN** a client lists a far task and a local task
- **THEN** the far row carries the daemon ID of the worker, and the local row the
  ID of this daemon

### Requirement: Absolute path of the directory filter
`dir` MUST be an absolute path.

#### Scenario: A directory filter
- **WHEN** a client filters by an absolute `dir`
- **THEN** the page has the sessions of that directory

### Requirement: Match of the directory filter
`dir` SHALL match that path and its descendants.

#### Scenario: The boundary of a directory
- **WHEN** a session works in the directory that `dir` names
- **THEN** the page has it, because the boundary is inclusive

### Requirement: Title filter
`q` SHALL match a case-insensitive substring of the title of the work.

#### Scenario: A part of a title
- **WHEN** a client sends `q` with a part of a title in another case
- **THEN** the page has the sessions of that work

### Requirement: Activity bounds
`since` and `until` SHALL be inclusive RFC 3339 activity bounds.

#### Scenario: Activity on a bound
- **WHEN** the activity of a session is equal to `since` or `until`
- **THEN** the page has the session

### Requirement: Default activity window
Without `since` and `until`, the window SHALL cover seven days.

#### Scenario: The default page
- **WHEN** a client sends no bound
- **THEN** the page holds the last seven days

#### Scenario: An explicit bound
- **WHEN** a client sends a bound
- **THEN** the bound replaces the default window

### Requirement: Removal of the window
`all` SHALL remove the window.

#### Scenario: All sessions
- **WHEN** a client sends `all`
- **THEN** the page also has sessions older than seven days

### Requirement: Live sessions on the default page
The default page SHALL include live sessions.

#### Scenario: A live session
- **WHEN** a client reads the default page
- **THEN** it has the live sessions

### Requirement: Ended sessions on a page
`all` or a named status SHALL include ended sessions.

#### Scenario: A named status of ended sessions
- **WHEN** a client names a status of ended sessions
- **THEN** the page has them

### Requirement: Activity that is missing
Missing activity SHALL fall back to the creation time.

#### Scenario: A session with no activity
- **WHEN** a session has no activity
- **THEN** its creation time stands for its activity

### Requirement: Order of the session entries
Session entries SHALL sort by activity descending, then agent id and session id
ascending.

#### Scenario: Two sessions with one activity
- **WHEN** two sessions have the same activity
- **THEN** the agent id and then the session id set their order

### Requirement: Limit of a session page
The `limit` of the session listing SHALL default to 50 and clamp to 1–200.

#### Scenario: Five sessions at limit two
- **WHEN** a client reads five sessions with `limit` 2
- **THEN** it gets three pages, newest first

### Requirement: Content of a session cursor
The opaque cursor SHALL carry the exact activity, agent id and session id of the
last entry.

#### Scenario: Activity below a millisecond
- **WHEN** two sessions differ in activity by less than a millisecond
- **THEN** the cursor keeps that precision

### Requirement: Page after a cursor
A cursor SHALL continue after its key, also when entries change between requests.

#### Scenario: Entries that change between pages
- **WHEN** entries change after a client read a page
- **THEN** the next page continues after the key of the cursor

### Requirement: Unreadable session cursor
An unreadable cursor SHALL get 400 with the code `invalid_cursor`.

#### Scenario: A bad cursor
- **WHEN** a client sends a cursor that the daemon cannot read
- **THEN** the daemon answers `invalid_cursor`

### Requirement: Task listing
`GET /v1/tasks` SHALL list tasks in pages, newest first, by descending task id.

#### Scenario: A list of many tasks
- **WHEN** a client reads `GET /v1/tasks`
- **THEN** the page lists the newest task first

### Requirement: Limit and cursor of the task list
The `limit` and `cursor` of `GET /v1/tasks` SHALL have the names, the default and
the bounds of those of `GET /v1/sessions`.

#### Scenario: A page with no limit
- **WHEN** a client reads a page with no `limit`, and then with a `limit` above
  200
- **THEN** the pages hold 50 tasks and 200 tasks at most, and the cursor
  continues the list

### Requirement: Unreadable task cursor
An unreadable cursor of `GET /v1/tasks` SHALL get the same answer as one of
`GET /v1/sessions`.

#### Scenario: A bad task cursor
- **WHEN** a client sends a cursor of the task list that the daemon cannot read
- **THEN** the daemon refuses it

### Requirement: Filters of the task list
`tree`, `parent`, `top`, `live`, `status` and `origin_task_id` SHALL narrow the
list before it is cut in pages.

#### Scenario: A filtered list
- **WHEN** a client sends one of these filters
- **THEN** each page has only the tasks that pass it

### Requirement: Fields of a task page
`TaskPageDto` SHALL carry `tasks`, `daemon_id`, `next_cursor` and `total`, the
number of tasks on all pages.

#### Scenario: A first page of more tasks
- **WHEN** the list has more tasks than one page
- **THEN** `total` counts the tasks of all pages

### Requirement: Fields of a task row
Each entry of `tasks` SHALL be a `TaskRowDto`, the short row of a task, with
these fields:

```
id, parent_id, parent_step, title, status, step, wait, members, steps,
subtasks, landing, stalled, running, reason, branch, pr_url, operation,
depends_on, stacked_on, usage, tree_usage, created_at, updated_at,
last_activity_at, host, host_daemon_id, host_unreachable, host_pending,
execution_context
```

#### Scenario: A row of a list
- **WHEN** a client reads a page of tasks
- **THEN** each row holds only what a list shows

#### Scenario: Many tasks
- **WHEN** a client reads a page of many tasks
- **THEN** each row holds the parts of its own task

### Requirement: Running field of a task row
`running` SHALL say that an agent of the task has a live session.

#### Scenario: A task with a live agent
- **WHEN** an agent of a task has a live session
- **THEN** `running` of its row says so

### Requirement: Usage of a task row
The `usage` of a task row SHALL be the total alone.

#### Scenario: A task with two agents
- **WHEN** two agents of a task reported usage
- **THEN** the row has their total and no usage per agent

### Requirement: Operation of a task row
`operation` SHALL be `review` or `babysit` on the task of a pull request
operation (`reviewing-a-request`, `babysitting-a-request-by-hand`). The row of
an ordinary task has no such field.

#### Scenario: A review task and an ordinary task
- **WHEN** a list has a review task, a babysit task and an ordinary task
- **THEN** only the rows of the review and babysit tasks name an `operation`

### Requirement: Execution context of a task row
The `execution_context` of a task row SHALL hold only the execution owner, the
source parent and the source daemon.

#### Scenario: A row of a remote task
- **WHEN** a list has a remote task
- **THEN** its execution context has those three values alone

### Requirement: Agent of a task row with no workflow
The row of a task with no workflow SHALL carry `agent` in place of `steps`: the
`model` and the `effort` of its one agent.

#### Scenario: A task with no workflow
- **WHEN** a list has a task with no workflow
- **THEN** its row names the model and the effort of its one agent

### Requirement: Absent fields of a task row
A task row SHALL leave out each field that is null, false or empty.

#### Scenario: A task with no request
- **WHEN** a task has no `pr_url`
- **THEN** its row has no `pr_url` field

### Requirement: Absent host of a task row
An absent `host` of a task row SHALL be `local`.

#### Scenario: A row with no host
- **WHEN** a client reads a row with no `host`
- **THEN** the task is on `local`

### Requirement: Absent daemon ID of a task row
An absent `host_daemon_id` of a task row SHALL be the `daemon_id` of the page.

#### Scenario: A row with no daemon ID
- **WHEN** a client reads a row with no `host_daemon_id`
- **THEN** the task runs on the daemon that `daemon_id` of the page names

### Requirement: Full task of one read
`GET /v1/tasks/{id}` SHALL give the full `TaskDto`.

#### Scenario: One task
- **WHEN** a client reads one task
- **THEN** it gets the full `TaskDto`

### Requirement: Parts that a task row does not have
A task row SHALL NOT have the description, the other agents, the usage per agent
or the workflow.

#### Scenario: A row of a task with a description
- **WHEN** a client reads the row of a task with a description
- **THEN** the row has no description

### Requirement: Size of a task page
A page of 200 task rows SHOULD stay below 100 KB. A different course MUST have a
valid reason.

#### Scenario: A full page of tasks with no workflow
- **WHEN** a page holds 200 rows of tasks with no workflow
- **THEN** it stays below 100 KB

### Requirement: No routes for unowned conversations
Routes that create or resume a session for an unowned conversation SHALL NOT
exist.

#### Scenario: A post to a removed route
- **WHEN** a client posts to a removed session creation route
- **THEN** the daemon refuses it

### Requirement: Removal of unowned sessions
A database migration SHALL delete the sessions with no task, request or seat.

#### Scenario: An upgrade with unowned sessions
- **WHEN** a database with unowned sessions is upgraded
- **THEN** those sessions and the rows that reference them are gone

#### Scenario: A database that kept rows of removed sessions
- **WHEN** a database that already removed the sessions and kept their rows is
  opened
- **THEN** a later migration clears those rows, and the database opens

### Requirement: Removal of the session title column
The migration that deletes unowned sessions SHALL drop their stored title column.

#### Scenario: An upgraded database
- **WHEN** a database is upgraded
- **THEN** its sessions have no title column

### Requirement: Data of owned sessions
Task and PR review sessions SHALL keep their data.

#### Scenario: An upgrade with seated sessions
- **WHEN** a database with seated sessions is upgraded
- **THEN** the sessions and their rows stay

### Requirement: Whole record of an ingested event
An ingested event SHALL be recorded whole, and then read in the one vocabulary of
the runtime.

#### Scenario: An event of the runtime
- **WHEN** the runtime reports an event
- **THEN** the daemon records it and acts on it

### Requirement: Events that mark a session running
`session_start`, `user_prompt_submit`, `pre_tool_use`, `post_tool_use` and
`permission.replied` SHALL mark the session running.

#### Scenario: A lifecycle event
- **WHEN** one of these events is ingested
- **THEN** the status moves to running, and the event raises nothing

### Requirement: Stop event
`stop` SHALL mark the session idle.

#### Scenario: The end of a turn
- **WHEN** a `stop` is ingested
- **THEN** the session is idle

### Requirement: Session end event
`session_end` SHALL mark the session exited.

#### Scenario: The end of a session
- **WHEN** a `session_end` is ingested
- **THEN** the session is exited

### Requirement: Permission request event
`permission_request` SHALL raise `waiting_permission`.

#### Scenario: A request that waits on the user
- **WHEN** a `permission_request` is ingested
- **THEN** the session is flagged as blocked

### Requirement: Exhausted session error
An exhausted `session.error` SHALL raise `exhausted`.

#### Scenario: A model at its limit
- **WHEN** an exhausted `session.error` is ingested
- **THEN** the attention of the session is `exhausted`

### Requirement: Other session error
A `session.error` that is not exhausted SHALL raise `agent_error`.

#### Scenario: An error of an agent
- **WHEN** another `session.error` is ingested
- **THEN** the attention of the session is `agent_error`

### Requirement: No liveness from a wait or an error
A `permission_request` and a `session.error` SHALL NOT read as liveness.

#### Scenario: A wait on the user
- **WHEN** a wait on the user is raised
- **THEN** it does not read as liveness

### Requirement: Events that move nothing
An event that matches nothing SHALL be recorded and move nothing:
`agent_thought`, `agent_message`, `user_message`, `plan`, a stored
`tool_call_update` and `tool_call_abandoned` (`acp-runtime`, "No status change
from progress or abandonment").

#### Scenario: A plan event
- **WHEN** a `plan` event is ingested
- **THEN** it is recorded, and the session does not move

### Requirement: Live-only console events
The live-only console events (`acp-runtime`) SHALL never be ingested:
`agent_message_chunk`, `agent_thought_chunk`, and a `tool_call_update` inside
its interval.

#### Scenario: A chunk of a message
- **WHEN** the runtime sends an `agent_message_chunk`
- **THEN** the daemon records no event for it

### Requirement: Reach of the live-only events
A live-only console event SHALL reach the trajectory of the session alone
(`trajectory`). Neither `GET /v1/events` nor `/v1/events/stream` carries one.

#### Scenario: The listing and the domain stream
- **WHEN** a session streams chunks
- **THEN** the events listing and the domain stream carry no chunk

### Requirement: Status written last
What an event moves SHALL land in one order, with the status last: the id of the
agent, the attention and the activity clock are on the row before it says what
the agent does. So a row that a concurrent reader sees at a new status already
carries everything that the status implies.

#### Scenario: A reader of the new status
- **WHEN** an event moves a session
- **THEN** the status is the last thing that it moves

### Requirement: Guard of the status write
The status write SHALL be guarded against the row that it touches, not the row
that the ingestion started on. A kill that lands during the ingestion keeps its
retirement, and a relaunch keeps the `starting` of its new launch, against a
status that was decided before it (`sessions-terminals-and-logs`).

#### Scenario: A kill during an ingestion
- **WHEN** a kill retires the session before the status write
- **THEN** the status is written only while the session is still live

#### Scenario: A relaunch during an ingestion
- **WHEN** a relaunch lands before the status write
- **THEN** the status is written only for the launch that it was decided for

### Requirement: Idle report
An idle report SHALL clear the stall and the error and nothing else, so that a
permission request survives it.

#### Scenario: An idle report during a permission wait
- **WHEN** a session that waits on a permission reports idle
- **THEN** the stall and the error are clear, and the permission wait stays

### Requirement: Permission reply
A permission reply SHALL hand control back to the agent and take the wait down.

#### Scenario: An answered ask
- **WHEN** a permission reply is ingested
- **THEN** the session no longer waits, and the agent has control

### Requirement: Events of an agent that nobody awaits
The events of an agent that nobody waits on SHALL be recorded, and the status
still follows them.

#### Scenario: A stop of a left column
- **WHEN** the agent of a left column reports a `stop`
- **THEN** the event is recorded, and the status follows it

### Requirement: Events of the current launch
An event SHALL be believed only where it comes from the launch that the session
is on (`sessions-terminals-and-logs`): a relaunched agent shares its session id
with the process that it replaced, whose exit is still to report. On a resumed
conversation it also shares its internal id.

#### Scenario: An event of the session
- **WHEN** an event of the current launch is ingested
- **THEN** it acts on the session, and its internal id is that of the session

### Requirement: Report of an earlier launch
A report from the launch before SHALL be recorded and change nothing but the
usage that it carries (see "Usage of each session and source"). The turn that a
relaunch cancelled reports what it spent only then (`acp-runtime`).

#### Scenario: A relaunch over a running turn
- **WHEN** the old launch reports after a relaunch over its running turn
- **THEN** the report changes nothing, and what it spent is kept

### Requirement: Session end of an earlier launch
The `session_end` of the launch before SHALL NOT be recorded: the session did
not end, and a console closes on a `session_end`
(`sessions-terminals-and-logs`).

#### Scenario: A late exit of a replaced process
- **WHEN** the replaced process reports its `session_end`
- **THEN** no event is recorded, and the session does not end

### Requirement: Event that names no launch
An event that names no launch SHALL be believed.

#### Scenario: A report with no launch
- **WHEN** an event names no launch
- **THEN** it acts on the session

### Requirement: Summary of an agent event
The DTO of every agent event SHALL carry a `summary`: one line that is built from
its payload when the DTO is built, and never stored.

#### Scenario: The listing and the stream
- **WHEN** a client reads an event from `GET /v1/events` and from the SSE stream
- **THEN** both carry the same `summary`

### Requirement: Summary of a tool call
A tool call SHALL read as its action and its subject, such as
`Bash: cargo nextest run`. The action comes from `tool_name`. The subject is the
first field of `tool_input` that it carries among `command`, `file_path`, `path`,
`pattern`, `url`, `prompt` and `description`.

#### Scenario: A command of a tool
- **WHEN** a tool call has a `tool_name` and a `command`
- **THEN** its summary reads as the action and the command

### Requirement: Summary of a tool call update
A `tool_call_update`, which carries only the call under `acp`, SHALL read its
`title` and `rawInput` in the same way.

#### Scenario: An update of a call
- **WHEN** an update carries a `title` and a `rawInput` under `acp`
- **THEN** its summary reads as the action and its subject

### Requirement: Summary of the words of an agent
Where the payload carries the words of the agent, the summary SHALL show them
verbatim: the prompt that began the turn, its `text` alone where the event
carries it beside the whole `prompt` (`acp-runtime`), the message or thought of
a turn, whole or as one chunk, or the message of a `session.error`.

#### Scenario: A message of an agent
- **WHEN** an event carries a message of the agent
- **THEN** its summary is that message

### Requirement: Summary of a permission reply
A `permission.replied` SHALL read as who answered and, where the AI permission
model had a part, why it did not decide (`the-ai-permission-mode`), in these
forms:

```
AI allowed · allow 99%, deny 0% · danger 1% (allow up to 5%, deny from 65%)
allow-once in the console — AI said ask · allow 62%, deny 5% · danger 21% (allow up to 5%, deny from 65%)
allow-once, learned · command
allow-once, learned · family git rebase
```

#### Scenario: An answered permission
- **WHEN** an answered permission is summarized
- **THEN** the line says who answered and why the model did not

### Requirement: Relative paths in a summary
A path under the `cwd` of the payload SHALL be printed relative to it.

#### Scenario: A file in the working directory
- **WHEN** the subject of a call is a path under the `cwd`
- **THEN** the summary prints the path relative to the `cwd`

### Requirement: No working directory in a summary
A summary SHALL NOT print the `cwd` itself.

#### Scenario: A payload with a working directory
- **WHEN** the payload carries a `cwd`
- **THEN** the `cwd` does not appear in the summary

### Requirement: Length of a summary
A summary SHALL be flattened to one line and cut at 200 characters with a
trailing `…`.

#### Scenario: A long message
- **WHEN** the line is longer than 200 characters
- **THEN** the summary is cut and ends with `…`

### Requirement: Summary of an unreadable payload
A payload that nothing can read SHALL summarize to `…`.

#### Scenario: A payload with only its working directory
- **WHEN** a payload has nothing readable but its `cwd`
- **THEN** its summary is `…`

### Requirement: Usage report of an event
An event MAY carry an `ariadne_usage`. It SHALL hold the cumulative totals of one
transcript, named by its `source`.

#### Scenario: A report of a transcript
- **WHEN** an event carries the totals of a transcript that it names
- **THEN** the daemon reads the whole report

### Requirement: Malformed usage report
A usage report with a missing, fractional or negative counter, or an empty
source, SHALL be dropped.

#### Scenario: A negative counter
- **WHEN** a report has a negative counter
- **THEN** the daemon takes no usage from it

### Requirement: Event of a dropped report
The event of a dropped usage report SHALL still land.

#### Scenario: A malformed report
- **WHEN** an event carries a malformed report
- **THEN** the event is recorded

### Requirement: Absent cache write counter
An absent `cache_write_input_tokens` SHALL read as zero, because an event of an
earlier release has none.

#### Scenario: A report of an earlier release
- **WHEN** a report has no `cache_write_input_tokens`
- **THEN** its cache writes are zero, and the report is kept

### Requirement: Models and cost of a stop report
The report of a `stop` SHALL also have `models`, the tokens and the price of each
model, and `reported`, the last cost that the agent reported in the turn (see
"Reported cost").

#### Scenario: A turn with a reported cost
- **WHEN** a turn ends after its agent reported a cost
- **THEN** the report of its `stop` has `models` and `reported`

### Requirement: Usage written during a turn
The ACP runtime SHALL also write the totals of a launch straight to the store
while a turn runs (see "Usage from the transcript"), under the same source that
its `stop` uses.

#### Scenario: A running turn
- **WHEN** a turn runs and its transcript grows
- **THEN** the usage of the session moves before the `stop`

### Requirement: Usage of each session and source
Token usage SHALL be kept per session and per source.

#### Scenario: Two sources of one session
- **WHEN** two sources report to one session
- **THEN** their totals add up

### Requirement: Replacement of the totals of a source
A source SHALL replace its own totals, and SHALL NOT add to them.

#### Scenario: A second report of a source
- **WHEN** a source reports again
- **THEN** its totals are those of the last report

### Requirement: Usage of a column agent
Every session of one column agent SHALL group together.

#### Scenario: An agent with two sessions
- **WHEN** one column agent of a task has two sessions
- **THEN** the usage of the task groups them together

### Requirement: Usage of a session with no report
A session that reported nothing SHALL read as zeros.

#### Scenario: A new session
- **WHEN** a session has reported nothing
- **THEN** its usage is zeros

### Requirement: Removal of usage
The usage of a session SHALL go when the session goes.

#### Scenario: A deleted session
- **WHEN** a session is deleted
- **THEN** its usage is gone

### Requirement: Context window of a session
A session SHALL also carry its latest context-window `used` and `size` pair from
an ACP `usage_update`. Both stay null when no update arrived.

#### Scenario: A context update in a turn
- **WHEN** a `usage_update` arrives before the turn ends
- **THEN** the session DTO changes before the end of the turn

### Requirement: Fields of a usage
The `usage` of each session and task, and the `tree_usage` of each task, SHALL
have the fields of this table:

```
| Field                      | What it holds                                    |
| -------------------------- | ------------------------------------------------ |
| `input_tokens`             | every prompt token: fresh, cache read and write  |
| `cached_input_tokens`      | the cache reads, a part of the input             |
| `cache_write_input_tokens` | the cache writes, a part of the input            |
| `output_tokens`            | every token the model wrote, reasoning included  |
| `cost_usd`                 | the cost in USD, or null where no part has one   |
| `cost_estimated`           | true where a part of the cost is a backfilled one |
```

#### Scenario: A usage of a session with cache traffic
- **WHEN** a session reads and writes a cache
- **THEN** `input_tokens` counts the fresh tokens, the reads and the writes

### Requirement: Computed cost of a source
In the cost of a source, fresh input, cache reads, cache writes and output SHALL
each take their own price (`model-prices`). Fresh input is the input less the
two cache counters, so no token is counted two times.

#### Scenario: Each kind of token
- **WHEN** a source has each kind of token
- **THEN** each token is priced one time, at the price of its kind

#### Scenario: A claude request
- **WHEN** a new claude session and its subagent run
- **THEN** each request costs at the price of its own model, and the task has
  the sum

#### Scenario: A codex rollout
- **WHEN** a new codex session runs
- **THEN** it costs at the price of the model that its rollout names

#### Scenario: An antigravity response
- **WHEN** a new antigravity session runs
- **THEN** its responses cost at the price of its model

#### Scenario: A launch of two models
- **WHEN** a launch uses two models
- **THEN** each model takes its own price

#### Scenario: A resumed codex session
- **WHEN** a codex session is resumed
- **THEN** no token of the launch before is priced

### Requirement: Priced tokens of each model
The store SHALL keep, for each model of a source, the tokens that have their
price.

#### Scenario: A second write of a source
- **WHEN** a source writes a larger total of one model
- **THEN** only the tokens that the model gained get a price

### Requirement: Price of a write
A write SHALL add the price of what each model gained since the write before, at
the price of that time.

#### Scenario: A write after more tokens
- **WHEN** a write has more tokens than the one before
- **THEN** it adds the price of the new tokens alone

### Requirement: Stored cost after a price change
A write SHALL never price the earlier tokens again, so that a later price change
does not change a stored cost.

#### Scenario: A later price
- **WHEN** the price of a model changes after a write
- **THEN** the stored cost does not change

### Requirement: Reported cost
A cost in USD that an agent reports in a `usage_update` SHALL replace the computed
cost of its launch.

#### Scenario: A cost of claude
- **WHEN** claude reports a cost
- **THEN** it replaces the computed cost of the launch

#### Scenario: A report with no counters
- **WHEN** a cost is reported with no counters
- **THEN** the counters stay

#### Scenario: A report seen again
- **WHEN** a report is seen again after a newer one
- **THEN** no cost changes

### Requirement: Tokens after a reported cost
The tokens that a launch adds after a reported cost SHALL be computed on top of
it, until the next report replaces the cost again.

#### Scenario: Tokens after a report
- **WHEN** a launch spends tokens after its report
- **THEN** their computed cost is added to the reported one

### Requirement: Cost in another currency
A cost in another currency than USD SHALL NOT be stored in the cost.

#### Scenario: A cost in another currency
- **WHEN** an agent reports a cost in another currency
- **THEN** the cost of the launch does not take it

### Requirement: Cost of a launch from a saved total
The cost of a launch SHALL be its total less that of the last `cost-state` line
before it, or less zero with none. A resumed conversation can carry on the total
of the agent or start it at zero. Claude Code writes the line, with its
`totalCostUSD`, at the end of its transcript where its process ends in order, and
a resume takes the total up from it. A killed process leaves none, so the total
can hold less than the earlier launches spent.

#### Scenario: A total carried on over a resume
- **WHEN** a resume carries its total on
- **THEN** that cost counts one time

#### Scenario: A total that starts again
- **WHEN** a resume starts the total again
- **THEN** the costs add up

#### Scenario: A total carried on over the upgrade
- **WHEN** a total carries on over the upgrade
- **THEN** it counts one time

#### Scenario: A saved total with no usage read
- **WHEN** a launch reports a total, its turn is cut, and no usage of it was read
- **THEN** the saved total of the conversation says what the total carries on

### Requirement: Total that the figures hold
Where the transcript has no `cost-state` line, which an older Claude Code never
writes, or is not found, the figures SHALL say what the total holds.

#### Scenario: A transcript with no saved total
- **WHEN** a resumed launch reports a total, and no saved total is known
- **THEN** the figures of the launch decide what the total holds

### Requirement: Test of a carried total
By the figures, the total SHALL carry on where it is not below the last total,
and where the tokens that it counts beyond those of this launch are more than
half of the tokens of the last total.

#### Scenario: A total that holds the earlier launches
- **WHEN** a total is above the last one, and most of the earlier tokens are in it
- **THEN** it carries on, and it holds what was spent after the last report

### Requirement: Test with no token count
Where the agent names no token count, the test of a carried total SHALL use USD.

#### Scenario: A report with a cost alone
- **WHEN** a report names no token count
- **THEN** the same test compares USD

### Requirement: Total of a launch with no usage read
Where no usage of the launch was read, the total SHALL be the own total of the
launch.

#### Scenario: A report before any usage
- **WHEN** a launch reports a total before any of its usage is read
- **THEN** the total stands as the cost of the launch

### Requirement: Repeated test of the total
Each write of the launch SHALL test its total again.

#### Scenario: A total reported before its usage
- **WHEN** a total is reported before its usage
- **THEN** it keeps its amount until the usage arrives

#### Scenario: A restarted total before its usage
- **WHEN** a total that started again is reported before its usage
- **THEN** it adds to the launch before

#### Scenario: A turn cut before its usage
- **WHEN** a turn is cut before its usage arrives
- **THEN** its total adds to the launch before

### Requirement: Settled figures of the test
The end of the first turn of a launch with its usage SHALL settle the figures of
the test.

#### Scenario: The end of a turn
- **WHEN** the first turn with usage ends
- **THEN** what the earlier launches spent is settled

### Requirement: Tokens after a report with no usage
Tokens that arrive after a report that had no usage SHALL be the tokens of that
report, and add no cost.

#### Scenario: Usage after its report
- **WHEN** the usage of a reported turn arrives after the report
- **THEN** its tokens add no cost

### Requirement: Cost of a launch from a total by the figures
The cost of a launch whose total carries on by the figures SHALL be the total
less what the earlier launches spent of it.

#### Scenario: A launch after one that reported nothing
- **WHEN** a total carries on after a launch that reported nothing
- **THEN** the total holds that launch

### Requirement: Spend of the earlier launches
What the earlier launches spent of a total SHALL be the last total that they
reported, the computed cost of what that launch spent after it, and the cost of
each launch since that reported nothing.

#### Scenario: Spend after the last report
- **WHEN** an earlier launch spent tokens after its last report
- **THEN** a total that carries on holds them

### Requirement: Session cost of a carried total
The cost of the session SHALL then be the total.

#### Scenario: A session with a carried total
- **WHEN** the last launch reports a total that carries on
- **THEN** the cost of the session is that total

### Requirement: Cost of a launch below zero
Where the earlier computed cost was too high, the cost of the launch SHALL be
below zero and correct it.

#### Scenario: An earlier cost that was too high
- **WHEN** a total is less than what the earlier launches were priced at
- **THEN** the cost of the launch is below zero

### Requirement: Order of the launches
The store SHALL number the launches of a session as they are made, and this is
their order: the id of a launch follows the clock, which can go back.

#### Scenario: A resumed launch with a lower id
- **WHEN** a launch has a lower id than the one that it resumes
- **THEN** it comes after it

### Requirement: Settling of the reported totals
Each write SHALL settle the reported totals of the whole session again: the last
word of a launch can arrive after the first report of the launch that replaced it
(see "Report of an earlier launch").

#### Scenario: Late usage of an earlier launch
- **WHEN** the usage of an earlier launch arrives late
- **THEN** it counts one time

### Requirement: Model with no price
A model with no price SHALL add no cost.

#### Scenario: A gateway model named after a vendor model
- **WHEN** a model of a gateway has the name of a vendor model
- **THEN** it takes no price of the vendor model

### Requirement: Source with no cost
A source with no priced model and no reported cost SHALL have an empty cost, not
zero.

#### Scenario: A session with a model with no price
- **WHEN** the model of a session has no price
- **THEN** its cost is empty

### Requirement: Total of the costs
A total SHALL add only the parts that have a cost.

#### Scenario: A sum with an empty part
- **WHEN** a total has a part with no cost
- **THEN** it is the sum of the parts that have one

### Requirement: Answer of a usage write
The store SHALL answer each usage write with the tokens and the cost that it
added to the session. That cost is below zero where a reported cost is less than
the computed one.

#### Scenario: A report below the computed cost
- **WHEN** a reported cost is less than the computed one
- **THEN** the write answers an added cost below zero

### Requirement: Backfill of past usage
At the first start after the upgrade, the daemon SHALL give each source from
before there were costs one cost.

#### Scenario: A first start
- **WHEN** the daemon starts for the first time after the upgrade
- **THEN** past usage has one cost

### Requirement: Price of the backfill
The backfill SHALL use the three stored counters and the price of the model of
the session.

#### Scenario: A session on an alias
- **WHEN** the model of a past session is an alias
- **THEN** its usage takes the price of what the alias runs

### Requirement: Backfill of a model with no price
A source whose model has no price SHALL keep an empty cost in the backfill.

#### Scenario: A past source of an unpriced model
- **WHEN** the model of a past source has no price
- **THEN** its cost stays empty

### Requirement: One run of the backfill
The backfill SHALL run one time for each source.

#### Scenario: A first start with an agent that does not answer
- **WHEN** an agent does not answer the first start
- **THEN** that start still settles all past usage

### Requirement: Data that the backfill keeps
The backfill SHALL change no token counter and delete no row.

#### Scenario: An upgrade of past usage
- **WHEN** the upgrade gives past usage a cost
- **THEN** every counter and every row stays

### Requirement: Backfill with an agent that does not answer
Where the agent of a model does not answer the first start, its aliases name no
model, so its sources SHALL keep an empty cost.

#### Scenario: An alias of a silent agent
- **WHEN** the agent of an alias does not answer the first start
- **THEN** the sources of that alias keep an empty cost

### Requirement: Estimate of a running launch
A launch that still runs after the upgrade SHALL keep its estimate and
`cost_estimated`.

#### Scenario: A launch that outlives the upgrade
- **WHEN** a launch outlives the upgrade
- **THEN** it keeps its estimate until a report replaces it

#### Scenario: A first write with no price
- **WHEN** the first write after the upgrade has no price
- **THEN** the estimate of the past usage stays

### Requirement: New spend of a running launch
Of a launch that still runs after the upgrade, only what it spends after the
upgrade SHALL be computed.

#### Scenario: New requests of a running launch
- **WHEN** such a launch makes new requests
- **THEN** it pays for its new requests alone

#### Scenario: A new turn of an antigravity launch
- **WHEN** such an antigravity launch runs a new turn
- **THEN** it pays for that turn alone

### Requirement: Past point of a taken-over launch
When the daemon takes such a launch over, it SHALL read the transcript, or the
prompt responses that the relay kept, up to the first point that holds the past
counters.

#### Scenario: A codex launch
- **WHEN** the daemon takes a codex launch over
- **THEN** the past usage is what its total was spent on

### Requirement: Unprocessed response in the past counters
A response that the daemon still has to process SHALL count in the past counters
too: the daemon before can have stored its usage.

#### Scenario: A response that waits at the relay
- **WHEN** the relay holds a response that was not processed
- **THEN** its usage counts toward the past point

### Requirement: Order of the lines of a Claude transcript
The lines of a Claude transcript and of the files of its subagents SHALL be in
the order of their `timestamp`.

#### Scenario: A claude launch with subagents
- **WHEN** the daemon looks for the past usage of a claude launch
- **THEN** it follows the times of its files

### Requirement: Past usage of a taken-over launch
What each model spent up to that point, by kind of token, SHALL be the past
usage, and gets no other price.

#### Scenario: Usage that cannot be told apart
- **WHEN** past usage cannot be told apart
- **THEN** it is never priced again

### Requirement: Past usage with no past point
Where no point holds the past counters, the totals of the first write after the
upgrade SHALL be the past usage.

#### Scenario: A transcript with no such point
- **WHEN** no point of the transcript holds the past counters
- **THEN** the first write after the upgrade prices none of its totals

### Requirement: Report over an estimate
A reported cost SHALL replace the estimate of its launch.

#### Scenario: A report after the upgrade
- **WHEN** a launch with an estimate reports a cost
- **THEN** the reported cost replaces the estimate

### Requirement: Batched read of tasks
A task DTO, and the rows of a page of `GET /v1/tasks`, SHALL be built in the same
way: one batched read of every task of the answer, in a number of queries that is
fixed whatever the number of tasks and agents.

#### Scenario: Many tasks and few tasks
- **WHEN** the list has many tasks or few
- **THEN** it runs as many queries for both

### Requirement: Skills in a batched read
The batched read of tasks SHALL read the skill names and no skill document.

#### Scenario: A task with skills
- **WHEN** a client reads a task with skills
- **THEN** the read takes the names of the skills alone

### Requirement: Usage from the transcript
The ACP runtime SHALL take the usage of a launch from the transcript that its
agent writes, found by the ACP session id of the session
(`internal_session_id`).

#### Scenario: A session with a transcript
- **WHEN** an agent writes a transcript of its session
- **THEN** the usage of the session comes from it

### Requirement: Source of transcript usage
The usage from a transcript SHALL name the running launch as its source.

#### Scenario: Two launches of one session
- **WHEN** one session has two launches
- **THEN** their usage adds up

### Requirement: Total of a Codex rollout
For Codex, the usage SHALL come from the `payload.info.total_token_usage` of the
last `token_count` line of the rollout
`$CODEX_HOME` (else `~/.codex`) `/sessions/**/rollout-*<id>.jsonl`.

#### Scenario: A codex session
- **WHEN** a codex session ends a turn
- **THEN** it stores the total of its rollout, and not its prompt response

### Requirement: Counters of a Codex total
The `input_tokens` of a Codex total already holds the cache reads
(`cached_input_tokens`) and any cache writes, and its `output_tokens` the
reasoning, so the daemon SHALL add nothing to either.

#### Scenario: A rollout with cached input
- **WHEN** a rollout has cached input tokens
- **THEN** the input is its `input_tokens` alone

### Requirement: Count of a Codex launch
A Codex launch SHALL count what each line adds to the total before it, the last
total of the earlier launch included. A resume carries the running total on in
the same file, or starts it again, by the version of Codex.

#### Scenario: A resume that carries the total on
- **WHEN** a resumed rollout carries the total on
- **THEN** the earlier launch is left out

#### Scenario: A restart inside one launch
- **WHEN** Codex restarts inside one launch
- **THEN** the segments of the launch add up

### Requirement: Codex total that starts again
A Codex total SHALL start again where it falls, or where it is the own
`last_token_usage` of its line.

#### Scenario: A total above the last one
- **WHEN** a resumed total starts again above the last one
- **THEN** it counts whole

### Requirement: Repeated Codex total
A total equal to the one before it repeats it and SHALL add nothing, except where
it is the own `last_token_usage` of the line and the model answered in a turn
that began since: it is then the first request of a new total.

#### Scenario: An equal total of a resumed launch
- **WHEN** a resumed launch reports a total equal to the last one, after a new
  turn that the model answered
- **THEN** it counts as a new request

### Requirement: Turn after a repeated Codex total
A repeated Codex total SHALL NOT end the turn.

#### Scenario: A repeat in a turn
- **WHEN** a rollout repeats a total in a turn
- **THEN** the turn goes on

### Requirement: Cache writes of Codex
The cache writes of Codex SHALL be its `cache_write_input_tokens`.

#### Scenario: A rollout with cache writes
- **WHEN** a rollout names `cache_write_input_tokens`
- **THEN** they are the cache writes of the launch

### Requirement: Model of Codex tokens
The tokens of a Codex line SHALL be of the model that the last `turn_context` line
before them names, and take its price.

#### Scenario: A rollout with a model
- **WHEN** a rollout names its model in a `turn_context` line
- **THEN** its tokens take the price of that model

### Requirement: Claude Code transcript
For Claude Code, the usage SHALL come from the transcript
`$CLAUDE_CONFIG_DIR` (else `~/.claude`) `/projects/<slug>/<id>.jsonl` and from
`<slug>/<id>/subagents/agent-*.jsonl` of its subagents. The slug is the real path
of the worktree with every character but an ASCII letter or digit made a `-`.

#### Scenario: A worktree behind a link
- **WHEN** the path of a worktree has a link
- **THEN** the project is named after the real path

#### Scenario: No transcript file
- **WHEN** no file of the transcript is there
- **THEN** it reads as no figure

#### Scenario: A line that is being written
- **WHEN** a line of a transcript is not complete
- **THEN** the daemon waits for its end

### Requirement: Claude requests
Each `assistant` request of a Claude transcript SHALL count once by `message.id`,
with these counters:

```
input         input_tokens + cache_read_input_tokens + cache_creation_input_tokens
cached input  the cache reads
cache writes  cache_creation_input_tokens
```

#### Scenario: A session with subagents
- **WHEN** a claude session has subagents
- **THEN** each request counts once, those of the subagents included

### Requirement: Price of a Claude request
Each Claude request SHALL take the price of its own `message.model`, a request of
a subagent included.

#### Scenario: A subagent on another model
- **WHEN** a subagent uses another model than its parent
- **THEN** its requests take the price of that model

### Requirement: Antigravity transcript
For Antigravity, the usage SHALL come from
`~/.gemini/antigravity-cli/brain/<id>/.system_generated/logs/transcript.jsonl`.
Each `PLANNER_RESPONSE` line is one request, counted once by `step_index`.

#### Scenario: A response line
- **WHEN** a `PLANNER_RESPONSE` line has one `step_index`
- **THEN** it counts as one request

### Requirement: Counters of an Antigravity request
The input of an Antigravity request SHALL be `input_tokens` +
`cache_read_tokens`, its cached input the cache reads, and its output
`output_tokens`, the reasoning included.

#### Scenario: A request with a cache read
- **WHEN** a request reads the cache
- **THEN** its input holds the read, and its cached input is the read

### Requirement: Price of an Antigravity request
Each Antigravity request SHALL take the price of its own `model`
(`model-prices`, "Effort at the end of an antigravity model").

#### Scenario: A model with an effort
- **WHEN** the model of a transcript has an effort in its name
- **THEN** the request takes the price of the model without the effort

### Requirement: Prompt of an Antigravity line
The daemon SHALL place a line by its `step_index`; each prompt is a `USER_INPUT`
line. It takes the file to have one for each recorded prompt of the conversation,
a message that went into a turn included. A new prompt is thus one that follows
as many prompts as were recorded before it. So an earlier prompt that is written
late, also in a transcript that was not there before, is not taken for it: a line
can reach the disk after the response of its turn.

#### Scenario: An earlier line that arrives late
- **WHEN** a line of an earlier turn arrives late
- **THEN** the running turn keeps its own requests

#### Scenario: An earlier transcript after a resume
- **WHEN** the transcript of an earlier launch appears after a resume, with a
  prompt of the same second
- **THEN** it adds nothing

#### Scenario: Two prompts of one second
- **WHEN** a transcript that appears after a turn has two prompts of one second
- **THEN** they are kept apart

### Requirement: No times of the Antigravity lines
The times of the lines SHALL NOT be used: they are whole seconds.

#### Scenario: Prompts with one time
- **WHEN** two prompt lines have the same time
- **THEN** their place comes from their `step_index`

### Requirement: Floor of a finished Antigravity turn
When an Antigravity turn ends, no counter SHALL be below what the prompt
responses add up to.

#### Scenario: A relayed launch at the end of a turn
- **WHEN** a turn ends and its lines hold less than the responses
- **THEN** the counters are at least the sum of the responses

### Requirement: Figure of a running Antigravity turn
A running Antigravity turn SHALL add the requests after its prompt to that
figure.

#### Scenario: A running turn
- **WHEN** an antigravity turn runs
- **THEN** the session shows its tokens and its cost

### Requirement: Spend beyond the Antigravity lines
What the launch spent beyond the lines names no model, and SHALL move to the model
of a line when the line arrives.

#### Scenario: A late line with no next turn
- **WHEN** a line is written after its turn
- **THEN** it takes the price of its model with no next turn

### Requirement: Reads while lines are owed
While lines are owed, the transcript SHALL also be read between turns.

#### Scenario: A transcript between turns
- **WHEN** the transcript appears between turns
- **THEN** it counts once

### Requirement: Last read at the end of the agent
The transcript of a launch SHALL be read one more time when its agent ends.

#### Scenario: A turn that ends in an error
- **WHEN** a codex or claude turn fails after requests that no poll read
- **THEN** the launch counts those requests

#### Scenario: A late line before the end
- **WHEN** a late line is there when the agent ends
- **THEN** the launch reads it

#### Scenario: A transcript just before the end
- **WHEN** the transcript appears just before the agent ends
- **THEN** it is read then

### Requirement: Floor of the lines
No counter SHALL be below the lines, which hold the requests of a turn whose
response reports no usage.

#### Scenario: A turn with no reported usage
- **WHEN** the response of a turn reports no usage
- **THEN** the turn keeps its requests

### Requirement: Requests of a resumed Antigravity launch
A resumed Antigravity launch SHALL count the requests after its first prompt.

#### Scenario: A resumed session
- **WHEN** an antigravity session is resumed, also with a late line of the earlier
  launch
- **THEN** it counts only the requests that it adds

### Requirement: Antigravity reader with no transcript
The Antigravity reader SHALL stay where no transcript is found by the end of a
turn.

#### Scenario: A transcript that is not there yet
- **WHEN** a turn ends and no transcript is found
- **THEN** the launch keeps its reader

#### Scenario: A launch with no Antigravity home
- **WHEN** a launch was saved without the Antigravity home
- **THEN** it reads no Antigravity transcript, and reads no file while idle

#### Scenario: A transcript with no usage
- **WHEN** the transcript has no usage
- **THEN** the figures of the prompt responses stay

### Requirement: Relayed Antigravity launch
A daemon that takes a relayed launch over SHALL take what the ended turns spent
from the prompt responses that the relay kept.

#### Scenario: A reconnected launch
- **WHEN** a daemon takes a relayed launch over
- **THEN** the figures of its ended turns stay

### Requirement: Cache writes of an Antigravity launch
No line tells the cache writes apart, so the cache writes of the responses SHALL
be counted in the input of one model each, and take no price twice.

#### Scenario: Cache writes of a response
- **WHEN** a response reports cache writes
- **THEN** they are a part of the input of one model

### Requirement: Antigravity launch from before the reader
A launch that a daemon without this reader started SHALL keep the figures of its
prompt responses.

#### Scenario: An older launch
- **WHEN** a launch of a daemon without the reader goes on
- **THEN** its figures come from its prompt responses

### Requirement: Antigravity prompt with no line
A prompt that never gets a line SHALL delay the live figures (see the known gaps).

#### Scenario: The turn after a prompt with no line
- **WHEN** an earlier prompt never got a line
- **THEN** the tokens of the next turn arrive when it ends

#### Scenario: A request above the ended turns
- **WHEN** the lines of the launch hold more than the ended turns spent
- **THEN** the figure of the running turn rises

#### Scenario: A resume after such a prompt
- **WHEN** a launch resumes after a prompt with no line
- **THEN** it keeps the figures of its responses

### Requirement: Count of a resumed launch
A launch that resumes a conversation SHALL count only what the file gains after
the launch starts: the rest is of an earlier launch, under its own source.

#### Scenario: A resumed codex or claude launch
- **WHEN** a launch resumes a conversation
- **THEN** it counts only what it appends

#### Scenario: A rollout that first appears after the start
- **WHEN** a rollout first appears after a resumed launch starts
- **THEN** all of it is new

### Requirement: Transcript poll
While a turn runs, the transcript SHALL be read again every transcript poll
interval, and written to the store at once.

#### Scenario: A running turn's figure
- **WHEN** a turn runs
- **THEN** its figure moves before its `stop`

### Requirement: Last read of a turn
The transcript SHALL be read once more at the end of a turn, onto the `stop` event
of the turn.

#### Scenario: The end of a turn
- **WHEN** a turn ends
- **THEN** its `stop` carries the last totals of the transcript

### Requirement: Fallback to the prompt response
Where no transcript is found by the end of a turn, or where it holds nothing of
the launch while the prompt responses do, the launch SHALL fall back to the
prompt response for the rest of its life. An Antigravity launch keeps its reader
(see "Antigravity reader with no transcript").

#### Scenario: A session with no transcript
- **WHEN** a session has no transcript
- **THEN** it keeps the figure of its prompt response

#### Scenario: A resumed launch with nothing in its transcript
- **WHEN** the transcript holds nothing of a resumed launch
- **THEN** the launch counts its prompt responses

#### Scenario: A response with no usage
- **WHEN** a prompt response carries no usage
- **THEN** the totals stay zero, and the `stop` is recorded

### Requirement: Usage of one prompt response
The fallback SHALL take the well-formed `_meta.quota.token_count` of a prompt
response, or its `usage` where quota is absent or malformed, as what that one
turn spent (`acp-runtime`).

#### Scenario: A response with quota and usage
- **WHEN** a response has both
- **THEN** the quota takes precedence

#### Scenario: Each shape of an adapter
- **WHEN** an adapter answers in the standard shape or the quota shape
- **THEN** the daemon maps each one

### Requirement: Counters of a prompt response
The fallback SHALL add cache reads and cache writes to input, record only the
cache reads as cached input, and record the cache writes (`cachedWriteTokens`, or
`cacheWriteInputTokens` in the quota of Codex) as cache writes. A cache write is a
token that the model read for the first time, not a cache hit.

#### Scenario: A response with cache writes
- **WHEN** a response reports cache writes
- **THEN** they count in input and in the cache writes, and not in cached input

### Requirement: Turns of a launch in the fallback
The fallback SHALL add each turn to the earlier turns of the launch.

#### Scenario: Two turns of one launch
- **WHEN** a launch has two turns
- **THEN** its totals are the sum, and they roll up

#### Scenario: A resumed launch
- **WHEN** a launch is resumed
- **THEN** the new launch adds its own total

### Requirement: Totals of the fallback on the stop
The fallback SHALL attach the totals of the launch to the `stop` event of the
turn.

#### Scenario: The end of a fallback turn
- **WHEN** a turn of a fallback launch ends
- **THEN** its `stop` carries the totals of the launch

### Requirement: One report of a launch
A launch SHALL never report its usage from both the transcript and the prompt
response.

#### Scenario: A launch that fell back
- **WHEN** a launch fell back to the prompt response
- **THEN** it reports from the prompt responses alone

### Requirement: Price of tokens with no model
Tokens that name no model, such as those of a prompt response, SHALL take the
price of the model of the session.

#### Scenario: A response with no model
- **WHEN** a prompt response fills the usage of a session
- **THEN** its tokens take the price of the model of the session

### Requirement: Price on an AI gateway
A session on an AI gateway SHALL take no price of the table for any model
(`model-prices`, "Price of a gateway model").

#### Scenario: A session on a gateway
- **WHEN** a session runs on an AI gateway
- **THEN** its tokens get no price of the table

### Requirement: Cached share
The cached share that the web and the CLI show SHALL be cached input over input,
to one decimal place, and the two spell it alike.

#### Scenario: A share between zero and a hundred
- **WHEN** the web and the CLI show a cached share
- **THEN** both show the same percent with one decimal

### Requirement: Agent flag listing
`GET /v1/agents` SHALL list the flags of every installed and configured agent, in
registry order, as `AgentConfigDto{agent_id, extra_flags, default_flags}`.

#### Scenario: Every registry agent
- **WHEN** a client reads `GET /v1/agents`
- **THEN** every registry agent is listed with its flags and its default flags

### Requirement: Replacement of agent flags
`PUT /v1/agents/{id}` SHALL replace the list of one agent whole, an empty list
included.

#### Scenario: New flags
- **WHEN** a client puts a list of flags
- **THEN** the list is replaced whole, and the default flags stay readable

### Requirement: Flags of an unknown agent
`PUT /v1/agents/{id}` SHALL refuse by name an agent that is not installed or
configured here or on a `ready` host (`hosts`, "Agent id that no daemon lists").

#### Scenario: An unknown agent
- **WHEN** a client puts flags for an unknown agent
- **THEN** the refusal names that agent

### Requirement: Flags at a launch
A launch SHALL pass the flags after the command of the agent.

#### Scenario: A launch with flags
- **WHEN** an agent with flags is launched
- **THEN** the launch takes its flags from the configuration

### Requirement: Log of the daemon
The account of the own log of the daemon SHALL be `telemetry`: the telemetry
store that it is read from, and its snapshot and stream routes.

#### Scenario: A client that reads the log
- **WHEN** a client reads the log of the daemon
- **THEN** it uses the snapshot and stream routes of `telemetry`

### Requirement: Doctor report
`doctor` SHALL report the environment that the daemon runs in: its own paths,
every installed and configured agent with what discovery made of it, each agent
that is pinned and not installed (`agent-install`, "Doctor on pinned agents"),
the tools that a session and a published task need (`git`, `gh`, `node` and
`npx`, `specification-tools`, "Node check of doctor"), and a worktree root that
it cannot write.

#### Scenario: A report of the agents
- **WHEN** a user runs `doctor`
- **THEN** every registry agent is reported with what discovery made of it

#### Scenario: A report of the tools and paths
- **WHEN** a user runs `doctor`
- **THEN** it reports the tools and the own paths of the daemon, and leaves the
  paths as they were

#### Scenario: An unwritable worktree root
- **WHEN** the daemon cannot write the worktree root
- **THEN** `doctor` reports it as such

### Requirement: ACP agent listing
`GET /v1/acp-agents` SHALL serve the cached ACP registry: the installed and
configured agents, then the agents of the index that are not installed
(`agent-install`, "Order of the agent list", "not_installed status", "New fields
of AcpAgentDto", "Fields of AgentOperationDto").

#### Scenario: An installed agent and a user agent
- **WHEN** an index agent is installed and a user agent is configured
- **THEN** the API lists both

### Requirement: Refresh of the ACP registry
`POST /v1/acp-agents/refresh` SHALL download the configured registry index, probe
every installed and configured agent, and replace the cache.

#### Scenario: A refresh
- **WHEN** a client posts a refresh
- **THEN** the daemon downloads the index and lists its agents

#### Scenario: Discovery on demand
- **WHEN** the set of agents changed, and a client posts a refresh
- **THEN** the cache has the new result

### Requirement: No install on a refresh
A refresh SHALL NOT install an agent.

#### Scenario: A refresh of a new index
- **WHEN** the index names an agent that is not installed
- **THEN** the refresh lists it and installs nothing

### Requirement: Warning for a refused index
A download failure or a refused document SHALL log a warning.

#### Scenario: A failed download
- **WHEN** the download of the index fails
- **THEN** the daemon logs a warning

### Requirement: Last good index
A download failure or a refused document SHALL keep the last good index.

#### Scenario: A refused document
- **WHEN** the daemon refuses the downloaded document
- **THEN** the index stays as it was

### Requirement: Probe after a failed index
A refresh with a download failure or a refused document SHALL still probe the
agents.

#### Scenario: A failed download
- **WHEN** the download of a refresh fails
- **THEN** the agents are probed again

### Requirement: Answer after a failed index
A refresh with a download failure or a refused document SHALL still answer the
agent list.

#### Scenario: A failed refresh
- **WHEN** the download of a refresh fails
- **THEN** the answer is the agent list

### Requirement: Fields of an ACP agent answer
The answers of the listing and of the refresh SHALL include status, measured
capabilities, degradation flags, and a rejection reason when discovery failed.

#### Scenario: An agent that fails discovery
- **WHEN** discovery fails for an agent
- **THEN** both routes answer its rejection reason

### Requirement: HTTPS registry URL
`acp_registry_url` SHALL be fetched only over `https`, with no exception. A plain
`http` URL is refused before anything is fetched, and logs a warning, the same as
a download failure.

#### Scenario: A plain URL
- **WHEN** `acp_registry_url` is a plain `http` URL
- **THEN** it is refused

#### Scenario: A loopback URL
- **WHEN** the plain `http` URL names a loopback host
- **THEN** it is still refused

### Requirement: Redirect of the registry download
The daemon SHALL check the `Location` of each redirect hop in the same way as the
first URL: a hop to `http` is refused, not silently taken.

#### Scenario: A redirect to http
- **WHEN** an `https` URL redirects to a plain `http` location
- **THEN** the fetch is refused

### Requirement: Index entry that names a shell
An index entry SHALL be refused by id, logged, and not installable
(`agent-install`, "Refused program of an entry") when a word of its command
names a shell interpreter (`sh`, `bash`, `zsh`, `dash`, `fish`, `cmd`,
`powershell`, `pwsh`), compared without case since `SH` can name the file `sh`,
or is a flag shaped like `-c`, bundled short options included, as `-lc` bundles
`-l` with it.

#### Scenario: A shell behind a launcher
- **WHEN** an entry names a shell directly, behind a launcher such as `env`, or in
  another case
- **THEN** it cannot be installed

#### Scenario: A bundled flag
- **WHEN** an entry has a flag such as `-lc`
- **THEN** it cannot be installed

### Requirement: Words of an index command
A word SHALL be read out of every element of the command, not only out of its own
element, split and quote-removed the way a shell reads a line: `s''h -'c'` is the
two words `sh` and `-c` to a shell, not the literal text that a plain split at
white space would see.

#### Scenario: A quoted spelling
- **WHEN** an entry spells a shell with quotes, such as `s''h -'c'`
- **THEN** it is refused

### Requirement: Split-string flag of env
The `-S` flag of `env`, also `--split-string`, SHALL be refused outright, wherever
`env` carries it and whatever it holds. `env -S STRING` folds two elements, such
as `sh` and `-c`, into one argument, and reads its own escapes, such as `\_` for a
non-splitting space. These are the own grammar of `env`, not of a shell, and the
daemon does not parse it.

#### Scenario: Each spelling of the flag
- **WHEN** an entry carries the flag long, bare, short-option attached or
  bundled with another flag, such as `-Ssh -c '...'`, `-Ssh\_-c\_'...'` or
  `-vSsh\_-c\_'...'`, or abbreviated, such as `--s=...` or `--sp=...`
- **THEN** it is refused, because GNU `env` accepts each of these for
  `--split-string`, as no other long option of it starts with `s`

#### Scenario: A string that cannot be parsed
- **WHEN** the flag holds a string that the check cannot parse with certainty
- **THEN** it is refused all the same

### Requirement: Rest of the index
The rest of the index SHALL still load when an entry is refused.

#### Scenario: One bad entry
- **WHEN** one entry of the index is refused
- **THEN** the other entries load

### Requirement: Event page
`GET /v1/events` SHALL answer one page of the recorded events.

#### Scenario: Many recorded events
- **WHEN** the database has more events than one page
- **THEN** the answer is one page of them

### Requirement: Ascending order of events
`order=asc` SHALL be the default, and answer the oldest events, oldest first,
which is what a client that sweeps forward reads.

#### Scenario: A page with no order
- **WHEN** a page asks for no order
- **THEN** it has the oldest events, oldest first

### Requirement: Descending order of events
`order=desc` SHALL answer the newest events, newest first: a database that has
recorded for months holds far more than one page, and the ascending page of it
never moves.

#### Scenario: A descending page
- **WHEN** a client asks for `order=desc`
- **THEN** it gets the events recorded last, newest first

### Requirement: Cursor after an event
`after` SHALL take the events above an id.

#### Scenario: A forward walk
- **WHEN** a client sends `after` with an id
- **THEN** it gets the events above that id

### Requirement: Cursor before an event
`before` SHALL take the events below an id.

#### Scenario: A walk back
- **WHEN** a client sends `before` with an id
- **THEN** it gets the events below that id

### Requirement: Next descending page
A descending page SHALL go on from the id of its own last row.

#### Scenario: Past the newest page
- **WHEN** a client sends the id of the last row of a descending page as `before`
- **THEN** the walk goes further back

### Requirement: Filters of the event listing
The event listing SHALL narrow by `session`, by `task` and by `tree`.

#### Scenario: A session filter
- **WHEN** a client filters by `session`
- **THEN** the page has only the events of that session

### Requirement: Events of a tree
A tree SHALL reach an event through the task of the session that reported it, or
through the task that it was on: an event that nothing reported carries a task
and no session, and is still of the tree of that task.

#### Scenario: An event with no session
- **WHEN** a task and its subtasks have events of their sessions, and one with
  no session
- **THEN** the `tree` filter gives all of them

### Requirement: Packed payload
A payload SHALL be stored packed, under a codec that its own row names
(`deflate`, or `none` where packing would not shrink it). These rows are most of a
database that has recorded for months.

#### Scenario: A payload above a kilobyte
- **WHEN** a payload is above a kilobyte
- **THEN** it is stored smaller than it reads

#### Scenario: A short payload
- **WHEN** a payload is too short to shrink
- **THEN** it is stored as it came

#### Scenario: An unknown codec
- **WHEN** a row names a codec that the build does not know
- **THEN** the read is a decode error

### Requirement: Unpacked payload
A payload SHALL be unpacked again in the store alone, so that every reader gets
the JSON that its reporter sent.

#### Scenario: A long payload
- **WHEN** a payload of 100 kilobytes is read back
- **THEN** it reads word for word

### Requirement: One statement for an event row
The row of an event SHALL be written and read back by one statement, which is all
the lock that orders the ids covers: every live console chunk of every session
waits behind that lock.

#### Scenario: A written event
- **WHEN** an event is written
- **THEN** one statement writes it and reads it back

### Requirement: Session ids of far events
Each `session_id` of an event of a far task SHALL answer under its `far~` id.

#### Scenario: A far event
- **WHEN** the source daemon answers an event of a worker
- **THEN** its `session_id` is the `far~` id

### Requirement: AI permission status route
`GET /v1/permissions/ai` SHALL answer the settings of the AI permission model,
the model that the `ai` permission mode answers with (`the-ai-permission-mode`),
and whether it can answer, as an `AiPermissionsStatusDto`.

#### Scenario: The routes and types in OpenAPI
- **WHEN** a client reads the OpenAPI document
- **THEN** it has the two AI permission paths, their schemas and the
  `ai_permissions_updated` kind

### Requirement: AI permission settings route
`PUT /v1/permissions/ai` SHALL change the settings of the AI permission model.

#### Scenario: A listed decision model
- **WHEN** a user turns on a listed decision model
- **THEN** the status is ready

### Requirement: AI permission test route
`POST /v1/permissions/ai/test` SHALL test one request.

#### Scenario: A test request
- **WHEN** a client posts a request to the test route
- **THEN** the AI permission model tests it

### Requirement: Event of an AI permission change
Every change of the AI permission settings SHALL be the domain event
`ai_permissions_updated` with the whole DTO. The daemon builds it, not the store
row, because the state is what the gateway lists at that moment.

#### Scenario: A change of the settings
- **WHEN** a user turns on the model
- **THEN** the change reaches the stream

### Requirement: Routes of the learned permissions
Learned permissions (`acp-runtime`, "Learned permission row") SHALL be exposed
under `/v1/permissions/learned` for list, get and delete.

#### Scenario: A read and a delete
- **WHEN** a client lists, gets and deletes learned permissions
- **THEN** the routes answer them

### Requirement: Scope write of a learned permission
`PUT /v1/permissions/learned/{id}` SHALL be the one write that a person makes on a
row directly: it widens the row to every repository, or narrows it back to its
own.

#### Scenario: A widened row
- **WHEN** a person puts the scope `all` on a row
- **THEN** the row applies to every repository

### Requirement: No create by a person
No route SHALL let a person create a learned row: only a permission decision
writes one.

#### Scenario: A permission decision
- **WHEN** a permission decision is made
- **THEN** it writes the row

#### Scenario: A POST on the learned permission routes
- **WHEN** a client sends `POST` on the learned permission routes
- **THEN** it is refused with 405

### Requirement: Push of a learned row
`POST /v1/permissions/learned` SHALL take a whole row, as a daemon that syncs to
this one pushes a decision that was made there (`the-ai-permission-mode`,
"Recorded learned row").

#### Scenario: A pushed decision
- **WHEN** a syncing daemon posts a whole row
- **THEN** this daemon keeps it

### Requirement: Repository filter of learned permissions
The list of learned permissions MAY be filtered by repository, and a caller SHALL
NOT be required to filter it.

#### Scenario: A filtered list
- **WHEN** a client filters the list by a repository
- **THEN** the filter is no error

### Requirement: Order of learned permissions
The list of learned permissions SHALL return newest first.

#### Scenario: Two rows
- **WHEN** a client lists two rows
- **THEN** the newer one comes first

### Requirement: Fields of a learned permission
`LearnedPermissionDto` SHALL have these fields:

```
id, repository_id, tool_name, key (the normalized input),
level (`once`, `command` or `family`), family,
risk_tags (an array of strings), scope (`repository` or `all`),
tool_call (JSON, the raw input whole), options (JSON), selected_option,
target (`auto`, `ask`, `learn` or `ai`), output (JSON or null),
created_at, updated_at
```

#### Scenario: The fields in OpenAPI
- **WHEN** a client reads the OpenAPI document
- **THEN** it names `key`, `level`, `family`, `risk_tags` and `scope`, with
  `level` and `scope` as enums

### Requirement: Body of a scope write
The body of the `PUT` of a learned permission SHALL be
`UpdateLearnedPermissionRequest`, with one field, `scope`.

#### Scenario: The request type in OpenAPI
- **WHEN** a client reads the OpenAPI document
- **THEN** it names `UpdateLearnedPermissionRequest`

### Requirement: Answer of a scope write
A scope write SHALL answer 200 with the updated `LearnedPermissionDto`.

#### Scenario: A narrowed row
- **WHEN** a client puts the scope `repository`
- **THEN** the answer is the updated row

### Requirement: Scope write for an unknown row
A scope write for an id that no row holds SHALL get 404
`learned_permission_not_found`.

#### Scenario: An unknown id
- **WHEN** a client puts a scope on an unknown id
- **THEN** the answer is 404 `learned_permission_not_found`

### Requirement: Scope write with a bad scope
A scope that is neither `repository` nor `all` SHALL get 422 `invalid_request`.

#### Scenario: Another scope
- **WHEN** a client puts another scope
- **THEN** the answer is 422 `invalid_request`

### Requirement: Event of a new learned row
A new learned row SHALL publish `learned_permission_created` with the complete
DTO.

#### Scenario: A new row
- **WHEN** a row is created
- **THEN** the stream carries the whole row

### Requirement: Event of a written learned row
A write on an existing key, or a `PUT`, SHALL publish
`learned_permission_updated` with the complete DTO.

#### Scenario: A second write of one key
- **WHEN** a decision writes an existing key, or a client puts a scope
- **THEN** the stream carries the updated row

### Requirement: Event of a deleted learned row
A delete SHALL publish `learned_permission_deleted` with the complete DTO.

#### Scenario: A deleted row
- **WHEN** a client deletes a row
- **THEN** the stream carries the whole row

### Requirement: Learned fields of a permission reply
`permission.replied` SHALL carry the nullable `learned_id`, `learned_level` and
`learned_key`.

#### Scenario: An answer from a row
- **WHEN** a learned row answers a request
- **THEN** the reply carries the three fields of that row

### Requirement: Learned fields of an unattended request
A `permission_request` that is answered without the console SHALL carry the same
row fields.

#### Scenario: A request that a row answers
- **WHEN** a request is answered without the console
- **THEN** its event carries the fields of the row

### Requirement: Learned fields with no row
The learned fields SHALL be null when no row answered.

#### Scenario: An answer from the console
- **WHEN** no row answered
- **THEN** the three fields are null

### Requirement: Learned fields in the reply schema
The reply schema SHALL name all three learned fields.

#### Scenario: The schema of the reply
- **WHEN** a client reads the reply schema
- **THEN** it names `learned_id`, `learned_level` and `learned_key`

### Requirement: Learned values of a family answer
An ACP family answer SHALL publish the values of the learned fields.

#### Scenario: A later call of one family
- **WHEN** a family choice answers a later call of that family
- **THEN** the reply publishes the values of the row, and other families are not
  answered

### Requirement: Switch settings of the config
`config.toml` SHALL accept `auto_switch` and `exhausted_patterns`.

#### Scenario: A config with both settings
- **WHEN** `config.toml` sets both
- **THEN** the daemon reads them

#### Scenario: An unknown key
- **WHEN** `config.toml` names an unknown key
- **THEN** the daemon stops

### Requirement: Default of automatic switching
`auto_switch` SHALL default to `true`.

#### Scenario: A config that says nothing
- **WHEN** `config.toml` does not set `auto_switch`
- **THEN** automatic switching is on

### Requirement: Shipped exhausted patterns
The shipped list of `exhausted_patterns` SHALL be `hit your usage limit`,
`session limit`, `weekly limit`, `usage limit reached`, `usage limit`,
`rate limit`, `quota` and `try again at`.

#### Scenario: A config with no list
- **WHEN** `config.toml` sets no list
- **THEN** the daemon has the shipped list

### Requirement: Configured exhausted patterns
A configured list SHALL replace the shipped list whole.

#### Scenario: A configured list
- **WHEN** `config.toml` sets `exhausted_patterns`
- **THEN** that list replaces the shipped one

### Requirement: Exhausted attention
Session attention SHALL also have `exhausted`, for active work whose current model
accepts no more work.

#### Scenario: A model at its limit
- **WHEN** the model of active work accepts no more work
- **THEN** the attention of the session is `exhausted`

### Requirement: Routes of agent questions
Two routes SHALL serve the questions that an agent asks with its own tool
(`acp-runtime`, "Question of an agent").

#### Scenario: A question of an agent
- **WHEN** an agent asks a question in any permission mode
- **THEN** the question waits for a person, and the routes serve it

### Requirement: No agent-request route for questions
The routes of agent questions SHALL NOT use a route under `/agent-requests`.

#### Scenario: The paths of the questions
- **WHEN** a client reads or answers a question
- **THEN** it uses the paths under `/v1/sessions/{id}/questions`

### Requirement: Open questions of a session
`GET /v1/sessions/{id}/questions` SHALL answer the open questions of the session,
oldest first, as `QuestionDto`: `id`, `session_id`, `message`, `schema` and
`created_at`.

#### Scenario: A session with open questions
- **WHEN** a client reads the questions
- **THEN** it gets the open ones with their forms

### Requirement: Schema of a question
The `schema` of a question SHALL be the `requestedSchema` of the agent, unchanged.

#### Scenario: A form of an agent
- **WHEN** an agent sends a `requestedSchema`
- **THEN** the question carries it unchanged

### Requirement: Questions of an unknown session
A read of the questions of an unknown session SHALL get 404.

#### Scenario: An unknown session
- **WHEN** a client reads the questions of an unknown session
- **THEN** the answer is 404

### Requirement: Answer of a question
`POST /v1/sessions/{id}/questions/{question_id}/answer` SHALL take
`AnswerQuestionRequest`,
`{"action": "accept" | "decline" | "cancel", "content": {...}}`, and answer 204.

#### Scenario: An accepted question
- **WHEN** a client posts an accept with content
- **THEN** the answer is 204

### Requirement: Content of an answer
`content` MUST be present with `accept` only, else the answer is 400.

#### Scenario: A malformed answer
- **WHEN** a decline carries `content`
- **THEN** the answer is 400

### Requirement: Result for the agent
The agent SHALL read the answer as the result of its request.

#### Scenario: A waiting agent
- **WHEN** a person answers the question
- **THEN** the request of the agent gets that answer as its result

### Requirement: Second answer to a question
One answer SHALL close one question: a second answer is 409 `question_closed`.

#### Scenario: A second answer
- **WHEN** a client answers a closed question
- **THEN** the answer is 409 `question_closed`

### Requirement: Question that is not open
A question that the session does not hold open SHALL get 404.

#### Scenario: An unknown question
- **WHEN** a client answers an unknown question
- **THEN** the answer is 404

### Requirement: Answers of the terminal console
The terminal console that the daemon hosts SHALL answer a question in the same
way as the route.

#### Scenario: An answer in the terminal console
- **WHEN** a user answers a question in the terminal console
- **THEN** the question closes as with the route

### Requirement: Event of changed pull requests
`pull_requests_changed` SHALL carry `{repository_id}`: the repository whose
requests moved, on the forge since its fetch last read them, or in what Ariadne
keeps of them (`pull-requests`).

#### Scenario: A request that moves
- **WHEN** a request of a repository moves
- **THEN** the event names that repository

### Requirement: Pull requests in memory
The daemon SHALL hold the requests in its memory from the last fetch, and SHALL
NOT store them.

#### Scenario: A restart of the daemon
- **WHEN** the daemon restarts
- **THEN** it has no request until the next fetch

### Requirement: No request in the pull request event
`pull_requests_changed` SHALL carry no request: a client reads them again.

#### Scenario: A client that gets the event
- **WHEN** a client gets `pull_requests_changed`
- **THEN** it reads the requests again

### Requirement: Event of the forge settings
`forge_settings_updated` SHALL carry the complete `ForgeTunnelDto`: the tunnel
switch, its state, URL, bound listener address, `since` and `error`
(`webhooks-and-tunnel`).

#### Scenario: A switch write
- **WHEN** a user writes the switch
- **THEN** the event carries the whole DTO

### Requirement: Publication of the forge settings event
The daemon SHALL publish `forge_settings_updated` on each switch write and each
tunnel state change.

#### Scenario: A change of the tunnel state
- **WHEN** the state of the tunnel changes
- **THEN** the daemon publishes the event

### Requirement: Event of a host
`host_updated` SHALL carry the complete `HostDto`: `name`, `kind`, `endpoint`,
`status`, `error` and `remote` (`hosts`).

#### Scenario: A host event
- **WHEN** a host changes
- **THEN** the event carries the whole `HostDto`

### Requirement: Publication of the host event
The daemon SHALL publish `host_updated` when the `status`, `endpoint` or `error`
of a host changes.

#### Scenario: A host that becomes ready
- **WHEN** the status of a host changes
- **THEN** the daemon publishes the event

### Requirement: Host listing
`GET /v1/hosts` SHALL list the hosts.

#### Scenario: A read of the hosts
- **WHEN** a client reads `GET /v1/hosts`
- **THEN** it gets the hosts

### Requirement: Event of a written AI gateway
`ai_gateway_updated` SHALL carry the complete `AiGatewayDto` of a created or
changed gateway, with `api_key_set` (`ai-gateways`).

#### Scenario: A new gateway
- **WHEN** a gateway is created
- **THEN** the event carries the whole DTO with `api_key_set`

### Requirement: No key in a gateway event
`ai_gateway_updated` SHALL never carry the key.

#### Scenario: A gateway with a key
- **WHEN** a gateway with a key changes
- **THEN** the event has no key

### Requirement: Event of a removed AI gateway
`ai_gateway_deleted` SHALL carry the `AiGatewayDto` of the removed gateway.

#### Scenario: A removed gateway
- **WHEN** a gateway is removed
- **THEN** the event carries its DTO

### Requirement: Event of an explanation
`explanation_updated` SHALL carry the complete `ExplanationDto`, with its
`steps` once it is `done` (`explanations`).

#### Scenario: A finished explanation
- **WHEN** an explanation is `done`
- **THEN** its event carries the DTO with its `steps`

### Requirement: Publication of the explanation event
The daemon SHALL publish `explanation_updated` on the start and on the end of an
explanation, and where a start answers a kept one (`explanations`, "Event of a
kept start").

#### Scenario: A start
- **WHEN** a user starts an explanation
- **THEN** the event carries the DTO

#### Scenario: A start on a kept key
- **WHEN** a start answers a kept explanation
- **THEN** the daemon publishes the event

### Requirement: Event of changed issues
`issues_changed` SHALL carry `{repository_id}`: the repository whose open issues
moved on its forge since its fetch last read them (`issues-and-goals`).

#### Scenario: A moved issue
- **WHEN** an open issue of a repository moves
- **THEN** the event names that repository

### Requirement: Issues not stored
The daemon SHALL NOT store the issues.

#### Scenario: A restart of the daemon
- **WHEN** the daemon restarts
- **THEN** it has no issue until the next fetch

### Requirement: No issue in the issue event
`issues_changed` SHALL carry no issue: a client reads them again.

#### Scenario: A client that gets the event
- **WHEN** a client gets `issues_changed`
- **THEN** it reads the issues again

### Requirement: Remote task protocol route
`GET /v1/remote-tasks/protocol` SHALL return `{protocol: "remote-tasks-v1",
daemon_id}` (`hosts`, "Remote task protocol").

#### Scenario: A source that asks a worker
- **WHEN** a source daemon reads the protocol of a worker
- **THEN** it gets the protocol name and the daemon ID

#### Scenario: The remote API in OpenAPI
- **WHEN** a client reads the OpenAPI document
- **THEN** it has the additive remote protocol and context

### Requirement: Route of a remote draft
`PUT /v1/remote-tasks/{id}` SHALL accept `CreateRemoteTaskRequest`. The source
supplies the stable task ID and the worker repository ID.

#### Scenario: A source that sends a draft
- **WHEN** a source puts a draft with its task ID
- **THEN** the worker creates the task under that ID

### Requirement: Answer of a new remote draft
A new draft SHALL return 201.

#### Scenario: A first request
- **WHEN** a worker gets a new draft
- **THEN** it answers 201

### Requirement: Repeated remote draft
An identical repeated request SHALL return 200 with the existing task.

#### Scenario: A request sent again
- **WHEN** a source sends the same draft again
- **THEN** the answer is 200 with the task

### Requirement: Different request for a remote draft
A different request for the same ID SHALL return 409.

#### Scenario: Another draft for one ID
- **WHEN** a source sends a different request for that ID
- **THEN** the answer is 409

### Requirement: Edit of a remote draft
A draft edit SHALL use the existing task PATCH route.

#### Scenario: A changed draft
- **WHEN** a draft needs an edit
- **THEN** the source patches the task

### Requirement: Authorization of a remote draft
`POST /v1/remote-tasks/{id}/authorize` SHALL accept `{revision}` and return the
task.

#### Scenario: A current revision
- **WHEN** a source authorizes the current revision with no source connection
  later
- **THEN** one saved workflow starts, and the task reads, history, usage and diffs
  answer

### Requirement: Refused authorization
A stale or cancelled authorization SHALL return 409 (`goal-and-task-lifecycle`,
"Authorization after a cancellation").

#### Scenario: A stale revision
- **WHEN** a source authorizes a stale revision
- **THEN** the answer is 409

### Requirement: No remote drafts from agent sessions
Agent sessions SHALL NOT create or authorize remote drafts.

#### Scenario: A request of an agent session
- **WHEN** an agent session creates or authorizes a remote draft
- **THEN** the daemon refuses it

### Requirement: Execution context of a local task
`TaskDto.execution_context` is additive and nullable. A local or legacy task SHALL
return null.

#### Scenario: A local task
- **WHEN** a client reads a local task
- **THEN** its `execution_context` is null

### Requirement: Execution context of a remote task
A remote task SHALL return `source_daemon_id`, `source_parent`,
`execution_owner`, `workflow`, `revision`, `authorized` and
`authorized_revision` in its context.

#### Scenario: A remote task
- **WHEN** a client reads a remote task
- **THEN** its context has those values, with a null `source_parent` for a task
  with no parent

### Requirement: Execution owner
`execution_owner` SHALL be the durable daemon ID of the worker.

#### Scenario: A read on the worker
- **WHEN** a client reads a remote task
- **THEN** `execution_owner` names the worker

### Requirement: Revision of a remote draft
`revision` SHALL describe the freshness of the draft.

#### Scenario: An edited draft
- **WHEN** a draft changes
- **THEN** its `revision` tells the new state from the old

### Requirement: Authorized revision
`authorized_revision` SHALL keep the exact source authorization through retries.

#### Scenario: A retried task
- **WHEN** an authorized task is retried
- **THEN** `authorized_revision` stays the revision that the source authorized

### Requirement: Meanings of the task fields
Each field of a task, with its parent, its landing, its wait and its members,
SHALL have the same meaning on a remote task as on a local one.

#### Scenario: A remote task read
- **WHEN** a client reads a remote task that waits for its approval
- **THEN** its fields mean what they mean on a local task
- **AND** its `wait` is `approval`

### Requirement: Later execution changes
The existing task timestamps and events SHALL expose later execution changes.

#### Scenario: A change after authorization
- **WHEN** the execution of a remote task changes
- **THEN** its timestamps and its events show it

### Requirement: Dependency control capability
`RemoteTaskProtocol.capabilities` SHALL advertise
`source-dependency-controls-v1` for both source dependency operations.

#### Scenario: A current worker
- **WHEN** a source reads the protocol of a current worker
- **THEN** its capabilities have `source-dependency-controls-v1`

### Requirement: Worker without the capability
New source creation SHALL require this capability. An older `remote-tasks-v1`
worker without it requires an upgrade.

#### Scenario: An older worker
- **WHEN** a source creates a task on a worker without the capability
- **THEN** the creation needs an upgrade of the worker

### Requirement: Route of a dependency failure
`POST /v1/remote-tasks/{id}/dependency-failure` SHALL take
`{revision, operation_id, reason}`.

#### Scenario: A failed upstream
- **WHEN** a source reports a failed dependency
- **THEN** it posts the revision, an operation ID and the reason

### Requirement: Draft that a dependency failure fails
A dependency failure SHALL fail only the matching pending, unauthorized draft
revision.

#### Scenario: A matching draft
- **WHEN** the revision matches a pending, unauthorized draft
- **THEN** that draft fails

#### Scenario: A failure that races an authorization
- **WHEN** a failure and an authorization race
- **THEN** exactly one of them wins

### Requirement: Audit of a dependency failure
A dependency failure SHALL record a daemon failure audit.

#### Scenario: An audited failure
- **WHEN** a draft fails on a dependency
- **THEN** the audit records it

### Requirement: Revision after a dependency failure
A successful dependency failure SHALL advance the draft revision.

#### Scenario: After a failure
- **WHEN** a dependency failure succeeds
- **THEN** the draft has a new revision

### Requirement: Answer of a dependency failure
The worker SHALL return the existing `TaskDto` failure and reason fields.

#### Scenario: A failed draft
- **WHEN** a dependency failure succeeds
- **THEN** the answer has the failure and the reason of the task

### Requirement: Replay of a dependency failure
Each operation ID SHALL bind the original revision and reason. An identical replay
returns the current state without another transition.

#### Scenario: The same operation again
- **WHEN** a source repeats a failure operation
- **THEN** it gets the current state, with no new transition

#### Scenario: A replay after a newer failure
- **WHEN** an old operation is replayed after a newer failure
- **THEN** it does not reset the newer one

### Requirement: Conflict of a dependency failure
The reuse of an operation ID with different arguments, and a new operation with a
stale revision, SHALL return 409.

#### Scenario: A reused ID
- **WHEN** a source reuses an operation ID with another reason
- **THEN** the answer is 409

#### Scenario: A stale revision
- **WHEN** a new operation names a stale revision
- **THEN** the answer is 409

### Requirement: Dependency failure of a later attempt
An authorized, cancelled or newer attempt SHALL reject new failure delivery.

#### Scenario: An authorized draft
- **WHEN** a failure arrives for an authorized draft
- **THEN** it is rejected

### Requirement: Route of a dependency retry
`POST /v1/remote-tasks/{id}/retry-dependency` SHALL take
`{revision, operation_id}` for the recorded dependency failure.

#### Scenario: A retry of a failed upstream
- **WHEN** a source retries a recorded failure
- **THEN** it posts the revision and the operation ID

### Requirement: Conditions of a dependency retry
A dependency retry SHALL require the current failed, unauthorized draft revision
and the original operation ID of the failure.

#### Scenario: Another operation ID
- **WHEN** a retry names another operation than the failure
- **THEN** it is refused

### Requirement: Effect of a dependency retry
A dependency retry SHALL record `failed -> pending`, advance the revision, and
leave execution unauthorized.

#### Scenario: A retried draft
- **WHEN** a retry succeeds
- **THEN** the draft is pending, on a new revision, and not authorized

### Requirement: Authorization after a dependency retry
The source SHALL still require approval and completed dependencies before it
authorizes the new revision.

#### Scenario: A retry with no new authorization
- **WHEN** a draft was retried and the source did not authorize it again
- **THEN** it stays blocked

### Requirement: Replay of a dependency retry
An identical retry SHALL return the current state without another transition, also
after a newer failure or authorization.

#### Scenario: An old retry
- **WHEN** a retry is replayed after a newer failure
- **THEN** it gets the current state, with no transition

### Requirement: Stale retry revision
A retry with a stale revision SHALL return 409.

#### Scenario: A stale retry
- **WHEN** a new retry names a stale revision
- **THEN** the answer is 409

### Requirement: Agent sessions on dependency operations
Both dependency operations SHALL reject every agent session header, as creation
and authorization do.

#### Scenario: An agent session header
- **WHEN** a dependency operation carries an agent session header
- **THEN** the daemon refuses it

### Requirement: Unchanged transitions and retries
The generic transition permissions of User and the ordinary local and legacy
retries SHALL remain unchanged.

#### Scenario: A generic user transition
- **WHEN** a user transitions a task
- **THEN** the permissions are those of before the dependency controls

### Requirement: References of remote tasks
Source routes SHALL project new remote tasks through references (`hosts`,
"Protocol of new remote tasks", "Conditions of an authorization", "Failure
request for a failed dependency", "Referenced tasks in source views", "Worker
resolution by daemon ID", "Freshness of references", "No stored agent messages",
"Cancel intent", "Usage of far subtasks").

#### Scenario: A new remote task on the source
- **WHEN** a client reads a new remote task on the source
- **THEN** the source projects it through its reference

### Requirement: Shapes of the existing task routes
The existing task routes SHALL keep their established shapes.

#### Scenario: A list on the source
- **WHEN** a client reads the existing task routes
- **THEN** their shapes are unchanged

### Requirement: Execution context of a source projection
A source projection SHALL include the execution context of the worker.

#### Scenario: A projected task
- **WHEN** the source projects a task of a worker
- **THEN** it has the execution context of the worker

### Requirement: Scope of source aliases
A source alias SHALL scope session routes to the recorded worker and task.

#### Scenario: A session route of an alias
- **WHEN** a client calls a session route with a source alias
- **THEN** the route reaches that worker and task alone

### Requirement: Stale source snapshot
`host_unreachable` SHALL mark a stale source snapshot.

#### Scenario: A worker that is away
- **WHEN** the source cannot reach the worker
- **THEN** its snapshot has `host_unreachable`

### Requirement: Direct reads of a worker task
The direct task reads of a worker SHALL keep their existing meanings.

#### Scenario: A read on the worker
- **WHEN** a client reads the task on the worker
- **THEN** the fields mean what they meant before

### Requirement: Types of the task reads
The types of the three task read routes SHALL be in the API crate.

#### Scenario: The reads in OpenAPI
- **WHEN** a client reads the OpenAPI document
- **THEN** it names the three routes and their types

### Requirement: Task reads with no session
A caller with no session SHALL be able to read all three task read routes.

#### Scenario: A read by a user
- **WHEN** a caller with no session reads the diff, the tree or a file of a task
- **THEN** the route answers it

### Requirement: Head and base of a task read
Each task read route SHALL read a head commit against a base.

#### Scenario: The merge base
- **WHEN** the base branch moved after the task branch left it
- **THEN** the tree compares the head with the merge base

### Requirement: Range of an unmerged task
Before the merge, the head SHALL be the task branch, and the base the base of
"Base of the comparison of a linked task" in `goal-and-task-lifecycle`.

#### Scenario: An open task
- **WHEN** a client reads a task before its merge
- **THEN** the head is the task branch

### Requirement: Range of a merged task
After the merge, the head SHALL be the merge commit, and the base its first
parent.

#### Scenario: A merged task
- **WHEN** a client reads a merged task
- **THEN** it reads the merge commit against the first parent

### Requirement: Range on an unborn base
Where the head has no earlier commit, the base SHALL be the empty tree of Git
(`repositories-branches-and-worktrees`, "Orphan branch on an unborn base").

#### Scenario: A branch on an unborn base
- **WHEN** a task branch is on an unborn base
- **THEN** its whole branch reads as added

### Requirement: Task with no branch
A task with no branch and no merge commit SHALL answer 409.

#### Scenario: A task with nothing to read
- **WHEN** a client reads a task with no branch
- **THEN** the answer is 409

### Requirement: Reads of a review or babysit task
The task of a review or a babysit (`reviewing-a-request`,
`babysitting-a-request-by-hand`) has no branch of its own. It SHALL read the
change of its request.

#### Scenario: A review task
- **WHEN** a client reads the task of a review
- **THEN** it gets the change of its request

#### Scenario: A babysit task
- **WHEN** a client reads the task of a babysit
- **THEN** it gets the change of its request

### Requirement: Reads of a kept request
While Ariadne has a row of the request, the reads SHALL be those of "Diff route
of a request" and "Tree route of a request" in `reviewing-a-request` for a call
with no session. They refuse no session.

#### Scenario: A call with a session
- **WHEN** a session reads the task of a kept request
- **THEN** the read is not refused

### Requirement: Commits of a request with no row
After the row of the request goes, the forge SHALL give the head, the base branch
and the merge commit.

#### Scenario: A merged request whose row went
- **WHEN** the request merged and its row went
- **THEN** the reads of its task still answer its change

### Requirement: Fetches for a request with no row
The reads of a request with no row SHALL fetch the base, and SHALL fetch
`refs/pull/<number>/head` only where the repository lacks the head.

#### Scenario: A head in the repository
- **WHEN** the repository has the head
- **THEN** the read fetches no pull ref

### Requirement: Base of a merged request with no row
The base of a merged request with no row SHALL be the first parent of its merge
commit.

#### Scenario: A finished review task
- **WHEN** a client reads the task of a finished review
- **THEN** the change is against the first parent of the merge commit

### Requirement: Unknown range of a request
A range that is not known SHALL answer the range error of "Range error" in
`reviewing-a-request`.

#### Scenario: A request with no known range
- **WHEN** the row went and the range is not known
- **THEN** the read answers the range error

### Requirement: Diff of a task
`GET /v1/tasks/{id}/diff` SHALL answer the unified diff as plain text.

#### Scenario: A diff of a task
- **WHEN** a client reads the diff
- **THEN** it gets a unified diff as text

### Requirement: Options of the task diff
The task diff SHALL take `stat` and `path`, as `GET /v1/pull-requests/{id}/diff`
does (`reviewing-a-request`).

#### Scenario: A stat of one path
- **WHEN** a client sends `stat` and `path`
- **THEN** the diff takes them

### Requirement: Diff of an explainer
An `explainer` session SHALL get the diff of the two commits that its
explanation started on (`explanations`, "Diff of the pinned commits").

#### Scenario: A commit after the start
- **WHEN** a commit is made after the explanation started
- **THEN** the diff of the explainer does not move

### Requirement: Tree of a task
`GET /v1/tasks/{id}/tree` SHALL answer `WorktreeTreeDto`: `head_sha`, `base_sha`
and `entries`.

#### Scenario: A tree read
- **WHEN** a client reads the tree
- **THEN** it gets the two shas and the entries

### Requirement: Base commit of the tree
`base_sha` SHALL be the merge base of the base and the head.

#### Scenario: A base that moved
- **WHEN** the base moved on
- **THEN** `base_sha` is the merge base

### Requirement: Entries of the tree
`entries` SHALL hold one `TreeEntryDto` for each file at the head and one for each
file deleted since the base, sorted by `path`.

#### Scenario: A deleted file
- **WHEN** a task deleted a file since the base
- **THEN** the tree lists each file at the head and the deleted file

### Requirement: Fields of a tree entry
An entry SHALL have `path`, `kind` (`file`, `symlink` or `submodule`), `change`
(`added`, `modified`, `deleted`, `renamed` or null) and `from_path`, the old path
of a renamed file, else null.

#### Scenario: A renamed file
- **WHEN** a task renamed a file
- **THEN** its entry has `change` `renamed` and the old path in `from_path`

### Requirement: File of a task
`GET /v1/tasks/{id}/files?path=` SHALL answer `FileContentsDto`, with the fields
`path`, `head_sha`, `size`, `binary`, `truncated` and `text`.

#### Scenario: A committed file
- **WHEN** a client reads a file at the head
- **THEN** it gets the committed contents

### Requirement: Large file
A file above 1 MiB SHALL answer `truncated: true` and no text.

#### Scenario: A large file
- **WHEN** a client reads a file above 1 MiB
- **THEN** the answer has no text

### Requirement: Binary file
A file with a NUL in its first 8000 bytes SHALL answer `binary: true` and no
text.

#### Scenario: A binary file
- **WHEN** a client reads a binary file
- **THEN** the answer has no text

### Requirement: Text of a symlink
The text of a symlink SHALL be its target.

#### Scenario: A symlink
- **WHEN** a client reads a symlink
- **THEN** the text is its target

### Requirement: Path that names no file
A path that names no file at the head SHALL answer 404. A directory and a
submodule are no file.

#### Scenario: A directory
- **WHEN** a client reads a path that is a directory
- **THEN** the answer is 404

### Requirement: Refused path
A `path` that is blank, absolute, or holds a `..` part or a NUL SHALL answer 400.

#### Scenario: A path with a parent part
- **WHEN** a path holds `..`
- **THEN** the answer is 400

### Requirement: File read with no path
A files read with no `path` SHALL answer 400.

#### Scenario: No path
- **WHEN** a client reads files with no `path`
- **THEN** the answer is 400

### Requirement: Reads of commits
The tree and file routes SHALL run Git plumbing on commits, and SHALL NOT read a
working file.

#### Scenario: A file that changed in the worktree
- **WHEN** a working file differs from the committed one
- **THEN** the read answers the committed contents

### Requirement: Served paths
A path SHALL be served as it is.

#### Scenario: A plain path
- **WHEN** a path is UTF-8 and does not start with `"`
- **THEN** it is served unchanged

### Requirement: Quoted paths
A path that is not UTF-8, or starts with `"`, SHALL be quoted as Git quotes it,
between `"` marks, with `"`, `\` and each byte outside printable ASCII escaped.

#### Scenario: A name that is not UTF-8
- **WHEN** a file has a name that is not UTF-8
- **THEN** the tree lists it quoted

### Requirement: Quoted path in fields and queries
`path` and `from_path` SHALL use the quoted form, and a `path` query takes it.

#### Scenario: A read back
- **WHEN** a client sends the quoted path of an entry
- **THEN** it reads that file

### Requirement: Check of a quoted path
The check of a `path` query (see "Refused path") SHALL apply to the unquoted path.

#### Scenario: A quoted parent part
- **WHEN** the unquoted form of a query holds `..`
- **THEN** the answer is 400

### Requirement: Optional title of a creation
`POST /v1/tasks` with no `parent_id` MAY carry a `title`, and a caller SHALL NOT
be required to send one.

#### Scenario: A creation with no title
- **WHEN** a creation has no title or a blank one
- **THEN** the description text gives the title

#### Scenario: The request types in OpenAPI
- **WHEN** a client reads the OpenAPI document
- **THEN** the title of the create is optional, and the title route is there

### Requirement: Title of a creation response
The response of a creation SHALL always have `title`. The rules for a missing
title are in `goal-and-task-lifecycle`.

#### Scenario: A response
- **WHEN** a task is created
- **THEN** the response has a `title`

### Requirement: Source of a title
`title_source` SHALL be absent for a supplied title, `daemon` for the provisional
title, and `agent` after its replacement.

#### Scenario: A replaced provisional title
- **WHEN** an agent replaces a provisional title
- **THEN** `title_source` is `agent`

### Requirement: Title replacement route
`PUT /v1/tasks/{id}/title` SHALL take `{ "title": string }` and return
`TaskDto`.

#### Scenario: A worker agent
- **WHEN** a worker agent replaces the title of its task
- **THEN** the title reaches both daemons and the branch does not change

### Requirement: Callers of a title replacement
Only the live agent of a task with no parent, on its execution daemon, SHALL be
able to call its title route: the orchestrator of the task, or the agent of its
current step. A different caller, or a call for a subtask, gets 403.

#### Scenario: The owning orchestrator
- **WHEN** the live orchestrator of the task replaces the provisional title
- **THEN** the replacement is taken once

#### Scenario: Another caller
- **WHEN** a different caller replaces the title
- **THEN** the answer is 403

### Requirement: Replacement of a fixed title
A title that was supplied or already replaced SHALL get 409.

#### Scenario: A second replacement
- **WHEN** the orchestrator replaces a title a second time
- **THEN** the answer is 409

### Requirement: Blank replacement title
A blank replacement title SHALL get 400.

#### Scenario: A blank title
- **WHEN** a replacement title is blank
- **THEN** the answer is 400

### Requirement: Batched read of a session page
The entries of a page of `GET /v1/sessions` SHALL be built from one batched read
of every session of the page: its title, its usage, the column of its agent and
the ID of the daemon. The number of queries is fixed, whatever the number of
sessions on the page.

#### Scenario: Many sessions and few sessions
- **WHEN** a page has fifteen sessions, and another has three
- **THEN** the daemon runs as many queries for both

#### Scenario: Entries of one batch
- **GIVEN** two sessions with a different usage, one of them of a column agent
- **WHEN** a client reads the page that has both
- **THEN** each entry carries the usage and the `step` of its own session

### Requirement: Rows behind a session page
Without `q`, `task` and `tree`, the number of rows that the daemon loads for a
page of `GET /v1/sessions` SHALL NOT grow with the number of sessions, tasks and
pull requests that it holds.

#### Scenario: Sessions beyond the page
- **GIVEN** a page of two sessions
- **WHEN** the daemon gets twenty older sessions, with their tasks and requests,
  and a client reads the page again
- **THEN** the page has the same two sessions and a larger `total`, and the
  daemon loads as many rows as before

### Requirement: Latest session activity of a task row
A task row SHALL carry `last_activity_at` as RFC 3339 text when a session of that task on the answering daemon has recorded activity. The latest such instant wins, including from ended sessions.

#### Scenario: An ended session has the latest activity
- **GIVEN** a task whose ended session last moved at 10:04 and whose live session last moved at 10:02
- **WHEN** a client reads the task row
- **THEN** its `last_activity_at` is 10:04

#### Scenario: A session has no recorded activity
- **GIVEN** a task whose only session has a creation time and no activity time
- **WHEN** a client reads the task row
- **THEN** the row omits `last_activity_at`

### Requirement: Deletion route of a task
`DELETE /v1/tasks/{id}` SHALL delete a task (`goal-and-task-lifecycle`,
"Deletion of a task") and answer 204.

#### Scenario: A failed task
- **WHEN** the user sends the request for a failed task
- **THEN** the answer is 204
- **AND** `GET /v1/tasks/{id}` then answers 404

#### Scenario: A refused deletion
- **WHEN** the deletion is refused
- **THEN** the answer is 409 with the reason

### Requirement: Compaction requests of Claude Code
A Claude Code launch SHALL also count each answered model call in
`<slug>/<id>/subagents/model-calls/calls.jsonl.record`, where Claude Code writes
the requests that compact the conversation. Each call SHALL count once, with the
counters of "Claude requests", at the price of the model that it was sent to.

#### Scenario: A compacted session
- **WHEN** Claude Code compacts a conversation during a launch
- **THEN** the tokens of the compaction request are in the usage of the launch

#### Scenario: A compaction with no answer
- **WHEN** a compaction is aborted and its record has no usage
- **THEN** it adds nothing

#### Scenario: A compaction of an earlier launch
- **WHEN** a launch resumes a conversation that was compacted before
- **THEN** the earlier compaction is not counted again

### Requirement: Subagents of a Codex session
A Codex launch SHALL also count the rollout of each subagent of its session: each
rollout whose `session_meta` names the session as its `session_id` or its
`parent_thread_id`. The total of the session does not hold their tokens.

#### Scenario: A codex session with a subagent
- **WHEN** a codex session starts a subagent
- **THEN** the usage of the launch is the total of both rollouts, each at the
  price of its own model

#### Scenario: The rollout of another session
- **WHEN** another codex session writes a rollout at the same time
- **THEN** it adds nothing

#### Scenario: A launch that a daemon takes over
- **WHEN** a daemon takes a running codex launch over
- **THEN** the rollout of the session, which names the session too, counts once

#### Scenario: A subagent of an earlier launch
- **WHEN** a launch resumes a session whose earlier launch had a subagent
- **THEN** the tokens of that subagent are not counted again

### Requirement: Reasoning apart from the output
Where the `totalTokens` of a prompt response holds its `thoughtTokens` on top of
its other counters, the fallback SHALL add the `thoughtTokens` to the output.

#### Scenario: Reasoning on top of the output
- **WHEN** a response has a total equal to its other counters and its
  `thoughtTokens` together
- **THEN** the output is `outputTokens` and `thoughtTokens`

#### Scenario: Reasoning inside the output
- **WHEN** a response has a total equal to its other counters without its
  `thoughtTokens`
- **THEN** the output is `outputTokens` alone

### Requirement: Base branch of a task request
The body of `POST /v1/tasks` with no `parent_id` SHALL take the named base of
the task as `base_branch`, an optional string, and a null one counts as absent
(`goal-and-task-lifecycle`, "Named base of a task").

#### Scenario: A named base
- **WHEN** a client sends `POST /v1/tasks` with `base_branch` `release/2.1`
- **THEN** the named base of the new task is `release/2.1`

#### Scenario: A null base
- **WHEN** a client sends `POST /v1/tasks` with a null `base_branch`
- **THEN** the new task has no named base

### Requirement: Status of a refused base
A create SHALL answer 400 for a base name that is not valid, and 409 for a base
that cannot be looked up, made or pushed (`repositories-branches-and-worktrees`,
"Check of a named base", "Create with a base that cannot be made").

#### Scenario: A name that is not valid
- **WHEN** a client sends `POST /v1/tasks` with `base_branch` `main~1`
- **THEN** the answer is 400 and names `main~1`

#### Scenario: A refused push
- **WHEN** the remote refuses the push of the new base of a `POST /v1/tasks`
- **THEN** the answer is 409 and names the branch

### Requirement: Parent of a task in a read
`TaskDto` and `TaskRowDto` SHALL carry `parent_id`, the id of the parent, and
`parent_step`, the fan-out step that the subtask belongs to
(`goal-and-task-lifecycle`, "Parent of a task"). Both are null for a task with
no parent.

#### Scenario: A subtask
- **WHEN** a client reads a subtask of the step `plan`
- **THEN** `parent_id` is the id of its parent, and `parent_step` is `plan`

#### Scenario: A subtask of a parent on another daemon
- **WHEN** a client reads a far subtask on its worker
- **THEN** `parent_id` is the id of the parent on the source

### Requirement: Landing of a task in a read
`TaskDto` and `TaskRowDto` SHALL carry `landing`, which is `merge` or `pr`
(`goal-and-task-lifecycle`, "Landing of a task").

#### Scenario: A task in a repository on pr
- **WHEN** a client reads a task with no parent that was created in a repository
  on `pr`
- **THEN** its `landing` is `pr`

#### Scenario: A subtask of it
- **WHEN** a client reads a subtask of that task
- **THEN** its `landing` is `merge`

### Requirement: Wait of a task in a read
`TaskDto` and `TaskRowDto` SHALL carry `wait`: `approval` while the task waits
for the approval of its step, `subtasks` while it waits for its subtasks, and
null otherwise.

#### Scenario: A passed review
- **WHEN** the agent of a step with the `approved` gate completes it
- **THEN** the `wait` of the task is `approval`, and its `status` is
  `in_progress`

#### Scenario: An approval
- **WHEN** the user approves that step, and the task moves
- **THEN** its `wait` is null

#### Scenario: A passed plan
- **WHEN** the agent of a fan-out step completes it while one subtask is not
  ended
- **THEN** the `wait` of the task is `subtasks`

### Requirement: Members of a parallel step in a read
`TaskDto` and `TaskRowDto` SHALL carry `members`: for a task on a parallel step,
one entry for each member with its `id`, its `title`, its `status` (`running`,
`completed` or `failed`) and its `report`, and an empty list otherwise. A row
leaves out each `report`.

#### Scenario: One member completed
- **GIVEN** a task on a parallel step with two members
- **WHEN** one member completes, and a client reads the task
- **THEN** its entry is `completed` with its report, and the other one is
  `running` with a null report

#### Scenario: A task on another step
- **WHEN** that task moves to the next step
- **THEN** its `members` is empty

### Requirement: Count of the subtasks in a read
`TaskDto` and `TaskRowDto` SHALL carry `subtasks`: one entry for each fan-out
step of the task, with the id of the `step`, `all`, the number of its subtasks,
`done`, those that are `finished` or `cancelled`, and `failed`, those that are
`failed`.

#### Scenario: A task with three subtasks
- **GIVEN** a task with one `finished`, one `failed` and one `in_progress`
  subtask of `plan`
- **WHEN** a client reads the task
- **THEN** `subtasks` has the entry `plan` with `done` 1, `failed` 1 and `all` 3

#### Scenario: A subtask that changes
- **WHEN** the last of them finishes
- **THEN** a `task_updated` event of the parent carries the new counts

#### Scenario: A task with no fan-out step
- **WHEN** a client reads a task on `develop-review-land`
- **THEN** its `subtasks` is empty

### Requirement: Create of a subtask
`POST /v1/tasks` SHALL create a subtask where the request has a `parent_id`,
with an optional `parent_step` and `depends_on` (`goal-and-task-lifecycle`,
"Required fields of a subtask create"). The answer is 201 with its `TaskDto`.

#### Scenario: A subtask with no step named
- **GIVEN** a task on its fan-out step `plan`
- **WHEN** a client sends the create with its `parent_id`, a title and the
  agents
- **THEN** the answer is 201, and the `parent_step` of the new task is `plan`

#### Scenario: A parent on another step
- **WHEN** the parent is not on the step of the create
- **THEN** the answer is 409 with the reason

#### Scenario: A field that the parent gives
- **WHEN** the create has a `workflow`, a `repo_id`, a `base_branch` or an
  `issue_url` beside `parent_id`
- **THEN** the answer is 400 and names the field

#### Scenario: An unknown parent
- **WHEN** no task has the `parent_id`
- **THEN** the answer is 404 and names the id

### Requirement: Issue of a create
`POST /v1/tasks` SHALL take the issue of a task with no parent as `issue_url`,
an optional string, and `TaskDto` gives it back (`issues-and-goals`, "Issue URL
of a task").

#### Scenario: A task from an issue
- **WHEN** a client sends the create with an `issue_url`
- **THEN** the `issue_url` of the new task is that URL

#### Scenario: No issue
- **WHEN** a client reads a task that came from no issue
- **THEN** its `issue_url` is null

### Requirement: Approval route
`POST /v1/tasks/{id}/approve` SHALL approve the step that the task waits on
(`workflows`, "Approval of a step") and answer 200 with its `TaskDto`. The body
MAY have a `note`.

#### Scenario: An approval with no note
- **GIVEN** a task that waits for its approval on `review-spec`
- **WHEN** the user sends the request with an empty body
- **THEN** the answer is 200, and the `step` of the task is `plan`

#### Scenario: A task that does not wait
- **WHEN** the task waits for no approval
- **THEN** the answer is 409 with the reason

#### Scenario: A second gate that no longer holds
- **WHEN** the second gate of the step no longer holds
- **THEN** the answer is 409 with the reason of that gate, and the `wait` is
  still `approval`

### Requirement: Send-back route
`POST /v1/tasks/{id}/send-back` SHALL send back the step that the task waits on
(`workflows`, "Send back of a step") and answer 200 with its `TaskDto`. The body
MUST have a `note` that is not blank.

#### Scenario: A send back
- **GIVEN** a task that waits for its approval on `review-spec`
- **WHEN** the user sends the note `Cover the offline case`
- **THEN** the answer is 200, and the `step` of the task is `specify`

#### Scenario: A blank note
- **WHEN** the `note` is absent or blank
- **THEN** the answer is 400 and names `note`, and the task still waits

#### Scenario: A task that does not wait
- **WHEN** the task waits for no approval
- **THEN** the answer is 409 with the reason

### Requirement: Caller of the approval routes
The approval route and the send-back route SHALL answer 403 to a request of an
agent session, whatever its seat (`workflows`, "Caller of an approval").

#### Scenario: The orchestrator of a task
- **WHEN** the agent of the fan-out step sends an approval of its own task or of
  a subtask
- **THEN** the answer is 403, and the task still waits

### Requirement: Approval routes of a far task
For a far task whose host is not `ready`, the approval route and the send-back
route SHALL answer 409 with the name and the status of the host (`hosts`,
"Approval while the host is away").

#### Scenario: A host that is down
- **WHEN** the user approves a far task while its host is `down`
- **THEN** the answer is 409 and names the host and `down`

#### Scenario: A ready host
- **WHEN** the user approves a far task while its host is `ready`
- **THEN** the answer is the `TaskDto` of the source, with the step that the
  worker moved to

### Requirement: Event of a wait and of a member
Each start and end of a wait, and each end of a member of a parallel step, SHALL
publish `task_updated` with the whole task.

#### Scenario: The start of a wait
- **WHEN** a task starts to wait for its approval
- **THEN** `task_updated` carries `wait` `approval`

#### Scenario: The end of a member
- **WHEN** one member of a parallel step completes
- **THEN** `task_updated` carries `members` with that member `completed`

### Requirement: Events of a subtask
`task_created`, `task_updated` and `task_deleted` SHALL cover a subtask as each
other task, and each one carries its `parent_id`.

#### Scenario: A new subtask
- **WHEN** an orchestrator creates a subtask
- **THEN** `task_created` carries it with its `parent_id`

#### Scenario: A deleted subtask
- **WHEN** a deletion of a task takes its subtasks
- **THEN** one `task_deleted` goes out for each of them

### Requirement: Tree filter
The filter `tree=<id>` of the task list, the session listing, the event listing
and the event stream SHALL keep what belongs to that task or to a subtask of it,
at each depth. `task=<id>` keeps what belongs to that one task.

#### Scenario: A tree of three levels
- **GIVEN** a task with a subtask that has a subtask of its own
- **WHEN** a client lists the sessions with `tree` as the id of the first
- **THEN** the page has the sessions of the three tasks

#### Scenario: One task of it
- **WHEN** a client lists the sessions with `task` as the id of the first
- **THEN** the page has the sessions of that task alone

#### Scenario: Both filters
- **WHEN** a request has `task` and `tree`
- **THEN** the answer is 400 and names both

### Requirement: Filters of the tree in the task list
`top=true` SHALL keep the tasks with no parent, and `parent=<id>` the subtasks
of one task (`goal-and-task-lifecycle`, "List of tasks with no parent").

#### Scenario: The top tasks
- **WHEN** a client reads `GET /v1/tasks?top=true`
- **THEN** no entry has a `parent_id`

#### Scenario: The subtasks of one task
- **WHEN** a client reads `GET /v1/tasks?parent=<id>`
- **THEN** each entry has that `parent_id`

### Requirement: Usage of a task with its subtasks
`TaskDto` and `TaskRowDto` SHALL carry `tree_usage`: the sum of the usage of the
task and of each subtask below it, in the fields of a usage. `usage` stays the
usage of the task itself.

#### Scenario: A parent with two subtasks
- **GIVEN** a task and two subtasks, each with usage
- **WHEN** a client reads the task
- **THEN** `tree_usage` is the sum of the three, and `usage` is its own

#### Scenario: A task with no subtask
- **WHEN** a client reads it
- **THEN** `tree_usage` is equal to the total of its `usage`

#### Scenario: A deep tree
- **WHEN** a subtask of a subtask reports usage
- **THEN** the `tree_usage` of the task at the top counts it once

### Requirement: Options of a repository in the API
`RepositoryDto` SHALL carry `landing` and `specification`, and the requests that
register, clone and edit a repository take both as optional
(`repositories-branches-and-worktrees`, "Setting of the two options").

#### Scenario: A create with no option
- **WHEN** a client registers a repository and names neither
- **THEN** its `landing` is `merge` and its `specification` is `openspec`

#### Scenario: An edit
- **WHEN** a client edits the `landing` to `pr`
- **THEN** the answer and the `repository_updated` event carry `pr`

#### Scenario: A value that is not permitted
- **WHEN** a client sends the `landing` `rebase`
- **THEN** the answer is 400 and names `merge` and `pr`

### Requirement: Specification scope of a skill
The skill routes SHALL take `specification` as one of the scopes of a skill, and
the shipped `openspec` skill has it (`specification-tools`, "Skill of a
specification tool").

#### Scenario: The skill list
- **WHEN** a client reads `GET /v1/skills`
- **THEN** the entry of `openspec` has the scope `specification`

#### Scenario: A skill of the user
- **WHEN** a client creates a skill with the scope `specification`
- **THEN** the daemon accepts it and gives the scope back

### Requirement: Removed routes
No route SHALL live under `/v1/goals`, and no alias or redirect stands for one.

#### Scenario: A call of an old route
- **WHEN** a client sends `GET /v1/goals`, or a request to a path below it
- **THEN** the answer is 404

#### Scenario: The API document
- **WHEN** a client reads the OpenAPI document
- **THEN** it has no path under `/v1/goals`, and no schema of a goal or of a
  plan document

### Requirement: Removed filters
A request with the filter `goal` or `no_goal` SHALL be refused, so that an older
client does not read a list as a narrowed one.

#### Scenario: An older client
- **WHEN** a client sends `GET /v1/tasks?goal=<id>`
- **THEN** the answer is 400 and names `goal`

### Requirement: Events with no task scope
These events SHALL belong to no task, so a stream with the filter `task` or
`tree` carries none of them:

```
ai_permissions_updated
pull_requests_changed
forge_settings_updated
host_updated
ai_gateway_updated, ai_gateway_deleted
issues_changed
explanation_updated    of a pull request
```

#### Scenario: A stream of one task
- **WHEN** a client filters the stream by a task, and one of these events occurs
- **THEN** the stream does not carry it

#### Scenario: A stream with no filter
- **WHEN** a client opens the stream with no filter
- **THEN** it carries each of them

### Requirement: Report of a far task between two releases
A source SHALL read a report of a worker of the release before, which has no
`parent_id`, no `wait`, no `members` and no `landing`, and take each one as
absent (`hosts`, "Work under way between two releases"). A worker SHALL answer a
source of that release with each field that the release reads.

#### Scenario: A report with no new field
- **GIVEN** a far task that runs on a worker of the release before
- **WHEN** the source reads its report
- **THEN** the read succeeds, and the source keeps the parent and the landing
  that it has

#### Scenario: A field that this release does not have
- **WHEN** that report has a field that this release removed
- **THEN** the source ignores it

#### Scenario: An older source
- **GIVEN** a worker that was updated, with a far task of a source of the
  release before
- **WHEN** that source reads the task
- **THEN** its status, step, reason, branch, request and merge commit are in the
  fields that the source knows

### Requirement: Worker sessions in the session listing
A `task` or `tree` filter SHALL also list the worker sessions of each far task
in its scope (`hosts`, "Worker sessions in a list of a task").

#### Scenario: A task with a far subtask
- **WHEN** a client lists the sessions of a far task, or of the tree of a task
  with a far subtask
- **THEN** the page has the worker sessions, ended ones too, with their host

#### Scenario: Pages of local and far rows
- **WHEN** a listing has local rows and far rows
- **THEN** the pages and `total` cover the merged rows

### Requirement: Query fields of the session listing
`SessionPageQuery` SHALL keep `agent`, `dir`, `since`, `until`, `q`, `status`,
`seat`, `task`, `tree`, `pull_request`, `attention`, `all`, `limit` and
`cursor`.

#### Scenario: The agent filter
- **WHEN** a client filters by agent
- **THEN** the page has only the Ariadne work of that agent

#### Scenario: The task filter
- **WHEN** a client filters by `task`
- **THEN** the page has the sessions of that one task

#### Scenario: The tree filter
- **WHEN** a client filters by `tree`
- **THEN** the page has the sessions of that task and of its subtasks

#### Scenario: The seat filter
- **WHEN** a client filters by `seat`
- **THEN** the page has the sessions of that one seat

#### Scenario: The status filter
- **WHEN** a client filters by `status`
- **THEN** the page has the sessions of that one status

#### Scenario: The attention filter
- **WHEN** a client filters by `attention`
- **THEN** the page has only the sessions that wait on somebody

### Requirement: Live trees filter
`live=true` SHALL keep each tree whose task with no parent is `pending`, `ready`
or `in_progress`, with each subtask of it, ended ones too.

#### Scenario: An ended subtask of a live task
- **GIVEN** an `in_progress` task with a `finished` subtask
- **WHEN** a client sends `live=true`
- **THEN** the pages have both

#### Scenario: Work of an ended task
- **GIVEN** a `finished` task with its subtasks
- **WHEN** a client sends `live=true`
- **THEN** no page has one of them

#### Scenario: A failed task with no parent
- **GIVEN** a `failed` task with no parent
- **WHEN** a client sends `live=true`
- **THEN** no page has that task

### Requirement: Steps of a task row
Each task row SHALL carry `steps`, one short entry for each saved step: its
`id`, its `title`, its `form`, its `gates`, the shared `session`, and the id and
the title of each member. It leaves out the description, the skills, the ranks
and the subflow.

#### Scenario: A task with a workflow
- **WHEN** a list has a task on `specification`
- **THEN** its row carries `steps` with five entries, and `review-spec` has the
  gate `approved`

#### Scenario: A subtask
- **WHEN** the list has a subtask
- **THEN** its row carries the steps of the subflow

#### Scenario: A task with no workflow
- **WHEN** the list has a task with no workflow
- **THEN** its `steps` is empty

### Requirement: Attention on an awaited agent
Attention SHALL be raised only on an agent that somebody still waits on: the
agent of a column that the task left, and the orchestrator of an ended task,
raise none.

#### Scenario: A column that the task left
- **WHEN** an event of the agent of a left column asks for attention
- **THEN** no attention is raised

#### Scenario: A passed fan-out step
- **GIVEN** a task that waits for its subtasks
- **WHEN** an event of the agent of its fan-out step asks for attention
- **THEN** the attention is raised, because that agent still answers for the
  subtasks

#### Scenario: An orchestrator of a finished task
- **WHEN** an event of the orchestrator of a finished task asks for attention
- **THEN** no attention is raised

### Requirement: Usage of a task
The usage of each session of a task SHALL roll up to the task, the session of
its orchestrator included.

#### Scenario: Reported usage
- **WHEN** a session of a task reports usage
- **THEN** the task has it

#### Scenario: A task with an orchestrator
- **WHEN** the agent of its fan-out step reports usage
- **THEN** the task has it, and the split by agent names that step

#### Scenario: Many tasks in one batch
- **WHEN** many tasks are read in one batch
- **THEN** each reads what it reads alone

### Requirement: Estimated mark of a backfilled cost
The backfill SHALL set `cost_estimated`.

#### Scenario: A task with past usage
- **WHEN** a task holds past usage
- **THEN** its cost is estimated

#### Scenario: A parent of that task
- **WHEN** a client reads the `tree_usage` of its parent
- **THEN** that cost is estimated too

### Requirement: Removal of events with their subject
An event SHALL go with what it was reported against: a deleted session takes its
events, and a deleted task takes its own.

#### Scenario: A deleted tree
- **WHEN** a task is deleted with its subtasks
- **THEN** no event of its sessions, of its subtasks or of their sessions stays

### Requirement: Events read of a far task
On a source daemon, `session=far~TASK_ID~WORKER_SESSION_ID`, or a `task` that
names a far task with no `session`, SHALL be read from the worker (`hosts`,
"Events of a far session").

#### Scenario: A far session and a far task
- **WHEN** a client reads the events of a far session or a far task
- **THEN** they come from the worker, and keep the scope of the source task

#### Scenario: Events of another task or session
- **WHEN** a far read asks for events of another task or session, or names a
  worker session of another task
- **THEN** the answer is empty

#### Scenario: The tree of a local parent
- **WHEN** a client reads the events of a local task with `tree`, and one of its
  subtasks is far
- **THEN** the answer has the events of this daemon, and no worker is read
  (`hosts`, "Events read of a parent")

#### Scenario: A different or unreachable worker
- **WHEN** a far read names a different worker or an unreachable one
- **THEN** the answer is an error that names it

### Requirement: Task scope of an explanation event
The explanation event of a task SHALL have the scope of that task.

#### Scenario: A stream of the tree of the task
- **WHEN** a client filters the stream by the task, or by the tree that it is in
- **THEN** it gets the event

### Requirement: Fields of a worker draft
The request of a remote draft SHALL have `source_daemon_id`, `workflow` (its
`name` and its ordered `steps`), `landing`, `agents`, `title` and `description`.
It has `parent` (the `id`, the `title` and the `step`) for a subtask alone, and
`issue_url` and `base_branch` only where the task has one. What each one holds
is in `hosts`, "Content of a worker draft" and "Base of a worker draft".

#### Scenario: A draft of a subtask
- **WHEN** a source sends the draft of a subtask
- **THEN** the request carries its parent, its workflow, its landing and its
  agents

#### Scenario: A draft of a task with no parent
- **WHEN** a source sends the draft of a task with no parent
- **THEN** the request has no `parent`

### Requirement: Parent id of a remote task
The `parent_id` of a remote subtask SHALL name the parent on the source.

#### Scenario: A remote subtask
- **WHEN** a client reads a remote subtask on its worker
- **THEN** `parent_id` is the task of the source daemon

### Requirement: Title of the parent of a remote task
`TaskDto` SHALL carry the optional string `parent_title`. On the worker of a
subtask of another daemon it is the title of the parent as the source sent it,
because the worker does not have the parent. It is null for each other task,
whose parent a client reads by its `parent_id`. A client takes an absent field as
null, because a daemon of the release before sends none.

#### Scenario: A remote subtask
- **GIVEN** a draft whose source names the parent "Source parent"
- **WHEN** a client reads the task on its worker
- **THEN** `parent_title` is "Source parent"

#### Scenario: A task with no parent
- **WHEN** a client reads a remote task whose source names no parent
- **THEN** `parent_title` is null

#### Scenario: A subtask of a parent on this daemon
- **WHEN** a client reads a subtask on the daemon that has its parent
- **THEN** `parent_title` is null

### Requirement: No parent on a worker
Reads, transitions, usage, sessions and diffs of a remote subtask SHALL NOT
require its parent on the worker.

#### Scenario: A worker with no parent
- **WHEN** a worker has a remote subtask and no task for its parent
- **THEN** its reads, transitions, usage, sessions and diffs work

### Requirement: Event of a replaced title
A replacement SHALL publish the existing `task_updated` event with the new
title.

#### Scenario: A replaced title
- **WHEN** the title of a task is replaced
- **THEN** `task_updated` carries the new title

#### Scenario: The events of a worker title
- **WHEN** a worker agent replaces a title
- **THEN** its events carry the new title

### Requirement: Event of a task that is deleted
The deletion of a task SHALL publish `task_deleted` with the id of the task, in
the scope of the task and of the tree that it was in.

#### Scenario: A stream of one tree
- **GIVEN** a stream that follows the tree of one task
- **WHEN** a subtask in it is deleted
- **THEN** the stream carries `task_deleted` with the id of the subtask

### Requirement: Repository of a task request
`POST /v1/tasks` with no `parent_id` SHALL take the repository of the task as
`repo_id`, a required string with the id of a registered repository.

#### Scenario: A registered repository
- **WHEN** a client sends the create with the `repo_id` of a registered
  repository
- **THEN** the new task has that repository

#### Scenario: An unknown repository
- **WHEN** the `repo_id` is one that no repository has
- **THEN** the answer is 404 and names the id
- **AND** no task is made

#### Scenario: No repository
- **WHEN** the create has no `repo_id`
- **THEN** the daemon refuses it and names `repo_id`

### Requirement: Base in effect of a task answer
`TaskDto.base_branch` SHALL be the base in effect of the task, and always set.

#### Scenario: A task with a named base
- **GIVEN** a task with no parent and with the named base `feature/search`, in a
  repository on `main`
- **WHEN** a client reads the task
- **THEN** `base_branch` is `feature/search`

#### Scenario: No named base after an edit of the repository
- **GIVEN** a task with no named base in a repository on `main`
- **WHEN** the base branch of the repository changes to `trunk` and a client
  reads the task
- **THEN** `base_branch` is `trunk`

#### Scenario: A subtask
- **GIVEN** a task on the branch `add-search-x1`
- **WHEN** a client reads a subtask of it
- **THEN** `base_branch` is `add-search-x1`

#### Scenario: A task of a pull request operation
- **GIVEN** a review task of a request onto `release/2.1`, in a repository on
  `main`
- **WHEN** a client reads the task
- **THEN** `base_branch` is `main`, and the base of the request is in the
  request

#### Scenario: A row of a task list
- **WHEN** a client reads a page of tasks
- **THEN** no row has `base_branch` (see "Fields of a task row")

#### Scenario: The fields in OpenAPI
- **WHEN** a client reads the OpenAPI document
- **THEN** `TaskDto` requires `base_branch`, and the create request has it as
  optional

### Requirement: Absent base branch in an older answer
A reader SHALL accept a task with no `base_branch`, which an older daemon sends,
and shows no base for it.

#### Scenario: A task of an older host
- **WHEN** the CLI or the app reads a task of that host
- **THEN** the read is no error, and the base of the task is not shown
