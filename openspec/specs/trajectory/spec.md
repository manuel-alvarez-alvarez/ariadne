# Trajectory Specification

## Purpose

The daemon folds the events of a session into typed turns. It serves them as a
snapshot and as a stream of updates.

In scope:

- the trajectory types of the API
- the event facts and the columns that hold them
- the fold and the bounded read
- the routes and the hub

The routes are listed in "Trajectory routes of a session" in
`http-api-event-stream-and-usage`.

Out of scope:

- the events themselves and their payloads, which are the ACP runtime's
  (`acp-runtime`)
- the console input, cancel and terminal routes, and the consoles that read the
  trajectory (`sessions-terminals-and-logs`)
- how a console draws the detail of a call
- how a console draws the rows of the steps: their state and kind icons, the
  group rows of consecutive `read` and `search` calls, and the `+N -N` of an
  edit from its `diff_stat`. The terminal console draws them by "Tool step row"
  in `sessions-terminals-and-logs`, and the desktop console by "Row design of
  the turn console" in `desktop-app`. Both read the steps and the `diff_stat`
  that this spec gives.
- the stored kinds of the session state an agent reports, and the display state
  the session row keeps, which are the ACP runtime's (`acp-runtime`, "Session
  state of an agent")

Known gaps:

- An agent may hold more questions open at once than a read loads. The read
  shows the newest that fit and counts the rest in `attention_more` (see
  "Count of the attention past the limits"); the steps route shows them.
- A diagnosis of an error older than the 20 turns with an error that a hub holds
  changes no step the stream sends. A page that holds the error shows the
  diagnosis.
- The steps route reads the stored events. A message that still streams is in
  the stream, and not yet in a page.
- A page with `before` holds the subagents and plans of its own read.
- A call of more than 500 stored events shows the fields of its opener and its
  newest 499. An agent that sends each field only once, and not the whole call
  in each update, can lose a field of an update between them.

## Requirements

### Requirement: No fold in a client
A client SHALL draw a session from the trajectory types, and SHALL NOT fold
events itself.

#### Scenario: A console
- **WHEN** a console draws a session
- **THEN** it draws from the typed turns and folds no events

### Requirement: No grouping by the daemon
The daemon SHALL group nothing: a console makes the group rows of steps.

#### Scenario: Consecutive reads
- **GIVEN** two consecutive `read` calls
- **WHEN** the daemon serves the turn
- **THEN** it serves two steps

### Requirement: Lane and facts columns
The store SHALL keep two columns beside each event's deflated payload: `lane`,
and `facts`, a small JSON.

#### Scenario: A stored event
- **WHEN** an event is stored
- **THEN** it has its lane and its facts beside the payload

### Requirement: Columns that a query reads
A query SHALL be able to read `lane` and `facts`.

#### Scenario: A query
- **WHEN** a query reads the events
- **THEN** it gets both columns

### Requirement: No payload in a query
No query SHALL be able to read a payload.

#### Scenario: Deflated payloads
- **WHEN** a query looks for a value inside a payload
- **THEN** it cannot read it

### Requirement: Migration of the columns
Migration 0031 SHALL add the two columns, an index on `(session_id, kind, id)`
for the reads of one kind, and the table that records the finished fills.

#### Scenario: An upgrade
- **GIVEN** a database from before migration 0031
- **WHEN** the store opens
- **THEN** it has the columns, the index and the table of fills

### Requirement: Lane of an event
`lane` SHALL be the subagent the payload names, or null for the session's own
lane, except as "Events of the session's lane" gives.

#### Scenario: A child's event
- **GIVEN** a tool call that names a subagent
- **WHEN** it is stored
- **THEN** its `lane` is that subagent

### Requirement: Events of the session's lane
A permission, a question and a subagent announcement SHALL be in the session's
lane whoever they name: the session answers and announces them.

#### Scenario: A child's permission
- **GIVEN** a permission request that names a subagent
- **WHEN** it is stored
- **THEN** it is in the session's lane

### Requirement: Facts of an event
`facts` SHALL hold what a read counts by:

```
a tool call          id, status, kind, paths, title and locations; the fields
                     of its input that its subject reads (a command's first
                     line, a path, a line, a pattern, a URL); whether it gives
                     a preview and carries diffs, never the output itself
a message            item_id
a subagent announcement   id and state
a question or a legacy request   id
a diagnosis          error
a stop               reason
a compaction         id
a plan event         ACP plan_id
a notice             severity
a permission request options, whether it names an Ariadne tool, and whether
                     the daemon answers it itself
a reply              option, decider and label
```

#### Scenario: A call with a long output
- **GIVEN** a tool call with a large output
- **WHEN** its facts are made
- **THEN** they hold its small fields and no output

#### Scenario: A preview flag
- **GIVEN** an output with a preview and one with none
- **WHEN** their facts are made
- **THEN** only the first is flagged

### Requirement: No content of an attention step in the facts
Facts SHALL be ids, states and kinds alone: no attention step's content is
copied there, so a permission, a question and an error show from their payloads.
The user decided this, through the orchestrator.

#### Scenario: A question
- **WHEN** a question is stored
- **THEN** its facts hold its id and not its text

### Requirement: Columns derived at insert
The store SHALL derive both columns from the kind and the payload at insert, so
the code that emits an event does not know them.

#### Scenario: An insert
- **WHEN** code emits an event with no facts
- **THEN** the stored row has its lane and facts

### Requirement: Call id of a stored call update
A stored `tool_call_update` `{session_id, tool_call_id, acp}` and a
`tool_call_abandoned` `{session_id, tool_call_id, reason, acp}` SHALL give their
call's id from `acp.toolCallId`, else `tool_call_id`.

#### Scenario: A stored update
- **GIVEN** a `tool_call_update` with `acp.toolCallId`
- **WHEN** its facts are made
- **THEN** they have that call id

### Requirement: State of an abandoned call
An abandoned call SHALL be `cancelled` for the reason `cancelled`, and
`interrupted` otherwise.

#### Scenario: A cancelled reason
- **GIVEN** a `tool_call_abandoned` with the reason `cancelled`
- **WHEN** it folds
- **THEN** the call is `cancelled`

#### Scenario: Another reason
- **GIVEN** a `tool_call_abandoned` with another reason
- **WHEN** it folds
- **THEN** the call is `interrupted`

### Requirement: Fill of the old rows
When the store opens, it SHALL fill the columns of every row stored before
migration 0031 from its payload, before it serves a read. So an old session
reads as exactly as a new one.

#### Scenario: An old session
- **GIVEN** a session stored before migration 0031
- **WHEN** the store opens and the session is read
- **THEN** it has the same counts, answer and attention as a new one

### Requirement: Fill that runs once
The fill SHALL run once, until a migration clears its record. A finished fill
writes its record, and a store with that record does not fill again.

#### Scenario: A second open
- **GIVEN** a store with a finished fill
- **WHEN** it opens again
- **THEN** it does not fill again

### Requirement: Fill again for a later fact
A later fact of an older kind SHALL come with a migration that clears the facts
of that kind and the record of the fill, so the fill runs again on those rows
alone.

#### Scenario: A new fact
- **GIVEN** a migration that adds a fact to a kind
- **WHEN** the store opens
- **THEN** the fill runs again on the rows of that kind alone

### Requirement: Migrations that run the fill again
Migration 0032 SHALL clear the facts and the record of the fill for
`plan_update` and `plan_removed`, whose facts now name the plan, migration 0033
for `notice`, whose facts now name its severity, and migration 0059 for
`permission_request`, whose facts now say whether the daemon answers it itself.

#### Scenario: Older plan events
- **GIVEN** plan events stored before migration 0032
- **WHEN** the store upgrades
- **THEN** their facts name the plan

#### Scenario: Older notices
- **GIVEN** notices stored before migration 0033
- **WHEN** the store upgrades
- **THEN** their facts name the severity

#### Scenario: Older requests
- **GIVEN** requests that the daemon answers itself, stored before migration
  0059
- **WHEN** the store upgrades
- **THEN** their facts say so

### Requirement: Safe stop of the fill
The fill SHALL be safe to stop.

#### Scenario: A stopped fill
- **GIVEN** a fill that stops after a batch
- **WHEN** the store opens again
- **THEN** each row is read once and the fill ends once

### Requirement: Batches of the fill
The fill SHALL read 500 rows a batch, each batch in a transaction of its own,
through a partial index of the rows with no facts.

#### Scenario: A large database
- **GIVEN** more than 500 old rows
- **WHEN** the store fills them
- **THEN** each batch of 500 rows commits on its own

### Requirement: Kept batches of a stopped fill
A fill that stops SHALL keep its finished batches.

#### Scenario: A stop
- **WHEN** the fill stops midway
- **THEN** the finished batches stay

### Requirement: Resume of a stopped fill
A fill that stops SHALL go on from the next row at the next open.

#### Scenario: The next open
- **GIVEN** a stopped fill
- **WHEN** the store opens again
- **THEN** the fill goes on from the next row

### Requirement: Cost of the fill
The fill SHALL cost one read and one inflate of each old row, once: about 46 µs
a row, so about four seconds for an 80,000-row database. Five hundred rows are
about five megabytes of payload, which one transaction holds.

#### Scenario: A resumed fill
- **GIVEN** a fill that stops and goes on
- **WHEN** it ends
- **THEN** each old row was read once

### Requirement: Open of a turn
A turn SHALL open on each stored `user_prompt_submit`.

#### Scenario: A prompt
- **WHEN** a `user_prompt_submit` is stored
- **THEN** a new turn opens

### Requirement: Id of a turn
The id of the turn SHALL be the id of its `user_prompt_submit`.

#### Scenario: A turn
- **WHEN** a turn opens
- **THEN** its id is the id of the prompt event

### Requirement: Prompt of a turn
The prompt of a turn SHALL carry the content the agent read and `text`, the text
as it was submitted: the first turn of a launch carries the seat brief in its
content, ahead of that text, where the agent takes no system prompt
(`prompts-and-simplified-technical-english`, "Turns without the system prompt").

#### Scenario: A first turn with a brief
- **GIVEN** an agent that takes no system prompt
- **WHEN** its first turn folds
- **THEN** the content has the brief ahead of `text`

### Requirement: Turn before the first prompt
The events of a session before its first prompt SHALL be a turn with no prompt,
opened by the first event that is not a lifecycle note.

#### Scenario: A warning before the first prompt
- **GIVEN** a warning before the first prompt
- **WHEN** the session is read
- **THEN** it opens a turn with a steps page

#### Scenario: A plan and a subagent before the first prompt
- **GIVEN** a plan and a subagent announced before the first prompt
- **WHEN** a cold read makes a snapshot
- **THEN** the snapshot holds both

### Requirement: Lifecycle notes before the first prompt
Lifecycle notes alone before the first prompt SHALL open no turn.

#### Scenario: A start note alone
- **GIVEN** a session with a start note and then a prompt
- **WHEN** it folds
- **THEN** the note opens no turn

#### Scenario: A cold fold
- **GIVEN** a quiet event before the first prompt
- **WHEN** a fold is built cold
- **THEN** the quiet event opens no turn
- **AND** the fold holds the startup note for the turn that opens

### Requirement: Brief of a prompt
`brief` SHALL hold the seat brief, as its own field, for each prompt that
carried one, and is null for each other prompt.

#### Scenario: A later prompt
- **GIVEN** a prompt without a brief
- **WHEN** it folds
- **THEN** its `brief` is null

### Requirement: Brief in the turn
Where the brief goes in a turn, the prompt of the first turn after a launch or a
model switch SHALL carry one.

#### Scenario: A launch
- **WHEN** the first turn after a launch is read
- **THEN** its prompt has the brief

### Requirement: Brief as the system prompt
Where the brief goes as the system prompt, the first prompt SHALL store it as
`brief`, and its content holds none.

#### Scenario: A system prompt
- **WHEN** the first prompt is stored
- **THEN** `brief` holds it and the content does not

### Requirement: Cancelled-turn note apart from the brief
The note of a cancelled turn, which may stand before the brief in the content,
SHALL NOT be part of `brief`.

#### Scenario: A brief after a cancel
- **GIVEN** a prompt with the cancelled-turn note before the brief
- **WHEN** it folds
- **THEN** `brief` leaves the note out

### Requirement: Content and text beside the brief
`content` and `text` SHALL keep their values beside `brief`.

#### Scenario: A prompt with a brief
- **WHEN** it folds
- **THEN** `text` is the text as submitted and `content` is what the agent read

### Requirement: Brief of an earlier prompt
The daemon SHALL read `brief` from the stored `brief`, else from `prompt` and
`text`: it is what `prompt` holds ahead of `text`. So a prompt stored before
this field has its `brief`, and no store migration runs.

#### Scenario: A prompt of an earlier daemon
- **GIVEN** a stored prompt with no brief field
- **WHEN** it folds
- **THEN** it has the same `brief`

### Requirement: Turn that an event joins
An event SHALL join the running turn. Where no turn runs, an event other than a
lifecycle note joins the newest turn.

#### Scenario: An event during a turn
- **WHEN** an event arrives during a running turn
- **THEN** it is in that turn

### Requirement: Lifecycle note during a turn
A lifecycle note received while a turn runs SHALL stay in that turn.

#### Scenario: A restart note during a turn
- **GIVEN** a running turn
- **WHEN** a `session_start` arrives
- **THEN** the note is in that turn

### Requirement: Lifecycle note between turns
A lifecycle note received without a running turn SHALL start the next turn.

#### Scenario: A note between turns
- **GIVEN** no running turn
- **WHEN** a lifecycle note arrives and then a prompt
- **THEN** the note reads with the turn of that prompt, on a steps page and on a
  cold read

### Requirement: Running state of a turn
A turn's `state` SHALL be `running` until an event ends it.

#### Scenario: A running turn
- **GIVEN** a turn with a prompt and no end
- **WHEN** it is read
- **THEN** its state is `running`

### Requirement: Turn ended by a stop
`stop` SHALL make a running turn `cancelled` for the stop reason `cancelled`,
and `completed` for every other reason.

#### Scenario: A cancel
- **WHEN** a turn stops for `cancelled`
- **THEN** the turn is `cancelled`

### Requirement: Stop reason of a turn
The turn SHALL keep the stop reason.

#### Scenario: A refusal
- **WHEN** a turn stops for `refusal`
- **THEN** the turn holds `refusal`

### Requirement: Turn ended by a session error
`session.error` SHALL make a running turn `failed`.

#### Scenario: An error
- **GIVEN** a running turn
- **WHEN** `session.error` arrives
- **THEN** the turn is `failed`

### Requirement: Turn ended by a session event or a prompt
`session_start`, `session_end` or a new prompt SHALL make a running turn
`interrupted`.

#### Scenario: A restart
- **GIVEN** a running turn
- **WHEN** a `session_start` arrives
- **THEN** the turn is `interrupted`

### Requirement: No streaming after the turn end
When a turn ends, its text SHALL stop streaming.

#### Scenario: A streaming message
- **GIVEN** a message that streams
- **WHEN** its turn ends
- **THEN** it streams no more

### Requirement: Open calls at the turn end
When a turn ends, its open tool calls SHALL become `cancelled` in a cancelled
turn and `interrupted` in every other.

#### Scenario: A cancelled turn
- **GIVEN** a cancelled turn with an open call
- **WHEN** it ends
- **THEN** the call is `cancelled`

#### Scenario: A failed turn
- **GIVEN** a failed turn with an open call
- **WHEN** it ends
- **THEN** the call is `interrupted`

### Requirement: Content of a closed turn
A closed turn SHALL carry its prompt, its activity, its attention, its notices,
its answer, its `segments` and its `shown` (see "Segments of a turn"), and no
steps.

#### Scenario: A closed turn
- **WHEN** a turn closes
- **THEN** it has its prompt, activity and answer, and no steps

### Requirement: Earlier steps of a closed turn
`earlier_steps` of a closed turn SHALL count its steps.

#### Scenario: A turn of three steps
- **GIVEN** a closed turn of three steps
- **WHEN** it is read
- **THEN** `earlier_steps` is 3

### Requirement: Form of a question step
The optional `form` of a question step SHALL hold its complete requested schema.

#### Scenario: A declined form
- **GIVEN** a declined form question
- **WHEN** it folds
- **THEN** it keeps its schema and no answers

### Requirement: Answers of a question step
The optional `answers` of a question step SHALL hold accepted values keyed by
field name.

#### Scenario: An accepted form
- **GIVEN** a form with two fields
- **WHEN** the user accepts it
- **THEN** `answers` holds both values by field name

### Requirement: Form and answers on every path
Snapshots, updates, step pages and cold reads SHALL retain both `form` and
`answers`.

#### Scenario: A restart
- **GIVEN** a closed form question
- **WHEN** the daemon restarts and the trajectory is read
- **THEN** the whole form and each answer are there

#### Scenario: A form in the desktop console
- **GIVEN** a closed form, also one of a subagent
- **WHEN** the desktop console draws it
- **THEN** it draws every field from the trajectory alone

#### Scenario: Forms in the terminal console
- **GIVEN** closed and reopened forms
- **WHEN** the terminal console draws them
- **THEN** a single form field does not repeat the question message
- **AND** reopened forms keep multi-select custom fields and closed states

### Requirement: Steps of a running turn
A running turn SHALL carry its last 50 steps, and `earlier_steps` counts the
rest. Fifty steps are about one screen of a client.

#### Scenario: A long running turn
- **GIVEN** a running turn of 60 steps
- **WHEN** it is read
- **THEN** it carries the last 50 and `earlier_steps` is 10

### Requirement: Newest running tool title
`newest_running_tool_title` SHALL supply the main lane's newest running or
pending tool title, even before the last 50 steps.

#### Scenario: A tool before the window
- **GIVEN** a running tool older than the last 50 steps
- **WHEN** the turn is read warm or cold
- **THEN** its title is in `newest_running_tool_title`

### Requirement: Snapshots and updates carry the tool title
Snapshots and turn updates SHALL carry `newest_running_tool_title`.

#### Scenario: An update
- **WHEN** a tool starts
- **THEN** the snapshot and the turn update carry its title

### Requirement: No running tool title
`newest_running_tool_title` SHALL be null when no tool in the main lane is
active or the turn ended.

#### Scenario: An ended turn
- **GIVEN** a turn that ended
- **WHEN** it is read
- **THEN** `newest_running_tool_title` is null

### Requirement: Answer of a turn
`answer` SHALL be the content of the newest message of the session's own agent
in the turn.

#### Scenario: Two messages
- **GIVEN** a turn with two messages of the agent
- **WHEN** it is read
- **THEN** `answer` is the content of the second

### Requirement: Answer step of a turn
`answer_step_id` SHALL name the message step of `answer`, or be null.

#### Scenario: A turn with no message
- **GIVEN** a turn with tool calls alone
- **WHEN** it is read
- **THEN** `answer_step_id` is null

#### Scenario: Answer ids in the API documents
- **WHEN** the committed OpenAPI document and the client types made from it are
  read
- **THEN** they hold the answer ids

### Requirement: Step of a user message
A `user_message` (`acp-runtime`, "Store of a steered message") SHALL be a
`message` step of its turn with the `source` `console`.

#### Scenario: A steered message
- **GIVEN** an agent that takes a message into its turn
- **WHEN** the turn folds
- **THEN** the message is a step with `source` `console`

### Requirement: No turn for a user message
A `user_message` SHALL open no turn.

#### Scenario: A steered message
- **WHEN** a `user_message` is stored during a turn
- **THEN** the turns stay as they were

### Requirement: User message as no answer
A `user_message` SHALL never be the answer.

#### Scenario: A message after the answer
- **GIVEN** a turn whose newest message step is a user message
- **WHEN** it is read
- **THEN** `answer` is still the agent's message

### Requirement: No source on agent messages
The agent's own messages SHALL carry no `source`.

#### Scenario: An agent message
- **WHEN** an agent's message folds
- **THEN** its step has no `source`

### Requirement: Attention of a turn
`attention` SHALL hold, open turn or closed, the waiting permissions and the
open questions of the turn, newest first, up to the read limit of 100, and then
the newest 20 errors of the turn, newest first, and no more. The user decided
this, through the orchestrator.

#### Scenario: A closed turn with an error
- **GIVEN** a closed turn with an error and a waiting question
- **WHEN** it is read
- **THEN** `attention` holds both

### Requirement: Attention limits on every path
The limits of `attention` SHALL hold on every path: a cold read, a warm hub's
snapshot, and a `turn_upsert`. A hundred waiting steps are five screens, and
with the 20 errors and a running turn's window they fit the payload budget of
one read, so a cold read and a warm hub hold the same steps.

#### Scenario: A warm fold and a cold read
- **GIVEN** the same events
- **WHEN** one hub folds them warm and another read is cold
- **THEN** both have the same `attention` and `attention_more`
- **AND** a `turn_upsert` carries them

### Requirement: Refill of the attention
When an answer or a new step changes which steps the limits hold, the hub SHALL
load the payloads of the steps its `attention` lacks, at most 500 at a time, and
fill them in.

#### Scenario: An answer after a cold read
- **GIVEN** a cold read with more waiting steps than the limit
- **WHEN** one is answered
- **THEN** the window is refilled as a new cold read holds it

### Requirement: One revision for an event and its refill
An event that calls for a refill, and that refill, SHALL be one revision: a
subscriber sees, and joins on, the whole window and never the turn between them.

#### Scenario: An answer over HTTP
- **GIVEN** a subscriber of a session
- **WHEN** an answer calls for a refill
- **THEN** one revision carries the answer and the refill

### Requirement: Row filled by a successful load
A row of a refill SHALL count as filled only once its load succeeded.

#### Scenario: A failed refill
- **GIVEN** a refill whose load fails
- **WHEN** the next refill runs
- **THEN** it loads those rows again

### Requirement: Failed load of a refill
A load of a refill that fails SHALL end the hub with `resync`, and the next open
reads the window whole.

#### Scenario: A load failure
- **GIVEN** a hub whose refill load fails
- **WHEN** the failure happens
- **THEN** the subscribers get `resync`
- **AND** the next open has the whole window

### Requirement: Count of the attention past the limits
`attention_more` SHALL count each attention step of the turn that `attention`
does not hold: the waiting steps past the read limit and the errors past 20. No
read leaves an attention step out without this count.

#### Scenario: Many errors
- **GIVEN** a turn with more than 20 errors
- **WHEN** it is read
- **THEN** `attention` holds the newest 20 errors and `attention_more` counts
  the rest

#### Scenario: Many questions
- **GIVEN** waiting questions past the read limit
- **WHEN** the turn is read
- **THEN** `attention_more` counts them

### Requirement: Steps route for the attention left out
The steps route of the turn SHALL return each step `attention` does not hold.

#### Scenario: Older errors
- **GIVEN** a turn with more than 20 errors
- **WHEN** the client pages its steps
- **THEN** the older errors are in the pages

### Requirement: Answered step out of the attention
An answer to a permission or a question SHALL take it out of `attention`.

#### Scenario: An answer
- **GIVEN** a waiting permission in `attention`
- **WHEN** it is answered
- **THEN** it leaves `attention`

### Requirement: Notices of a turn
`notices` SHALL hold, open turn or closed, the `note` steps of severity warning
and the `compaction` steps of the turn's own lane, newest first, and no more
than 20: a screen of them, as for the errors.

#### Scenario: A warning and a compaction
- **GIVEN** a turn with a warning note and a compaction
- **WHEN** it is read running or closed
- **THEN** `notices` holds both, newest first

#### Scenario: Many notices
- **GIVEN** a closed turn of more than 20 notices
- **WHEN** it is read
- **THEN** `notices` holds the newest 20, each compaction with its newest update

#### Scenario: The committed API documents
- **WHEN** the committed OpenAPI document and the client types made from it are
  read
- **THEN** they hold `notices` and `notices_more`

### Requirement: No info note in the notices
An info note SHALL be in no `notices` and in no count.

#### Scenario: An info note
- **GIVEN** a turn with an info note
- **WHEN** it is read
- **THEN** `notices` and `notices_more` leave it out

### Requirement: Count of the notices past the limit
`notices_more` SHALL count each warning note and compaction of the turn's own
lane that `notices` does not hold, exact from the index of the turn, which
counts each warning note by its kind and its facts and each compaction by its
first event (see "Severity from the facts of a notice" and "Turn of a
compaction").

#### Scenario: A short read
- **GIVEN** a turn of many more notices than the budget
- **WHEN** it is read
- **THEN** the budget is loaded at most and each notice not held is counted

### Requirement: Compaction in the notices
A compaction in `notices` SHALL show the status and the summary of its newest
update.

#### Scenario: An updated compaction
- **GIVEN** a compaction in `notices` with two updates
- **WHEN** the turn is read
- **THEN** it shows the newest status and summary

### Requirement: Change of a compaction in the notices
A change of a compaction in `notices` SHALL be a `turn_upsert`.

#### Scenario: An update
- **GIVEN** an open stream and a compaction in `notices`
- **WHEN** it gets an update
- **THEN** a `turn_upsert` carries it

### Requirement: Id of a notice step
Each step in `notices` SHALL have the id the steps route gives it.

#### Scenario: A page of steps
- **GIVEN** a step in `notices`
- **WHEN** the client pages the turn
- **THEN** the step has the same id

### Requirement: Steps route for the notices left out
The steps route of the turn SHALL return each step `notices` does not hold.

#### Scenario: Older notices
- **GIVEN** a turn of more than 20 notices
- **WHEN** the client pages its steps
- **THEN** the older notices are in the pages

### Requirement: Notice limit on every path
The limit of `notices` SHALL hold on the same paths as the limits of `attention`
(see "Attention limits on every path"): a cold read, a warm hub's snapshot and a
`turn_upsert`. The hub's refill loads the payloads of the steps its `notices`
lacks, a compaction with its newest update, as it does for its `attention`.

#### Scenario: Four paths
- **GIVEN** the same events
- **WHEN** a warm fold, a cold read, a `turn_upsert` and a refill of a short
  read run
- **THEN** all hold the same `notices` and `notices_more`

### Requirement: No notice in the attention
`attention` and `attention_more` SHALL hold no notice.

#### Scenario: A turn with warnings
- **GIVEN** a turn with a warning note
- **WHEN** it is read
- **THEN** `attention` does not hold it

### Requirement: Lane of the activity of a turn
`activity` SHALL count the session's own lane of the turn, every event of it.

#### Scenario: A closed turn over the budget
- **GIVEN** an oversized closed turn
- **WHEN** it is read
- **THEN** its activity is exact and it keeps its answer

### Requirement: Counts of the activity
The counts of an `activity`, over the lane it counts, SHALL be these:

```
tool_calls     the distinct tool call ids
steps          the tool calls and the subagents
files_changed  the distinct paths of completed edit, delete and move calls
failed         the calls in that state
cancelled      the calls in that state
thoughts       the thoughts
subagents      the subagents started
```

#### Scenario: Two edits of one file
- **GIVEN** two completed edits of one path
- **WHEN** the turn is read
- **THEN** `tool_calls` is 2 and `files_changed` is 1

### Requirement: Id of a step
The id of a step SHALL be the id of the stored event that opened it, except for
a message or a thought with an `item_id`.

#### Scenario: A tool call
- **WHEN** a `pre_tool_use` opens a step
- **THEN** the step has the id of that event

### Requirement: Item id of a message or a thought
A message and a thought SHALL take `payload.item_id` as their id where the
payload has one. That field joins live chunks and the stored whole into one
step.

#### Scenario: Chunks and whole
- **GIVEN** chunks and a stored whole with one `item_id`
- **WHEN** they fold
- **THEN** they are one step with that id

### Requirement: Open of a streaming step
The first chunk of a run SHALL open a `message` or `thought` step with
`streaming` true.

#### Scenario: A first chunk
- **WHEN** the first chunk of a message arrives
- **THEN** a `message` step opens with `streaming` true

### Requirement: Later chunk of a run
Each later chunk of the run before the stored whole SHALL be a `text_append` op.

#### Scenario: Streamed text
- **GIVEN** a streaming step
- **WHEN** more chunks arrive
- **THEN** each is an append

### Requirement: Stored whole of a run
The stored whole of a run SHALL replace the content of the step.

#### Scenario: The whole arrives
- **WHEN** the stored whole of a run is folded
- **THEN** the step has its content

### Requirement: End of streaming of a run
The stored whole of a run SHALL end `streaming`.

#### Scenario: The whole arrives
- **WHEN** the stored whole of a run is folded
- **THEN** the step no longer streams

### Requirement: Streaming ended by another event
An event in the lane of a streaming step that is not a chunk of its run SHALL
end `streaming`.

#### Scenario: A tool call after chunks
- **GIVEN** a streaming step
- **WHEN** a tool call opens in the same lane
- **THEN** the step streams no more

### Requirement: Late chunk
A chunk that reaches the stream after the whole of its item SHALL change
nothing, since the whole holds its text.

#### Scenario: A chunk after its whole
- **GIVEN** a stored whole
- **WHEN** a late chunk of its item arrives
- **THEN** nothing changes

### Requirement: Id of a streamed run
A run that streams SHALL have its `item_id` as its id on every open, and after
it ends: its chunks and its stored whole carry the same `item_id`
(`acp-runtime`, "Item id of a run on a relay"). The user decided this, through
the orchestrator.

#### Scenario: A run across opens
- **GIVEN** a streamed run
- **WHEN** a client opens during and after the run
- **THEN** the step has one id, also on the steps route

### Requirement: Run without an item id
A run with no `item_id`, from a daemon before that field, SHALL stream under the
id of the chunk that opened it, and has no promise of one id across a new open.

#### Scenario: A run of an earlier daemon
- **GIVEN** chunks with no `item_id`
- **WHEN** they stream
- **THEN** the step has the id of the first chunk

### Requirement: Whole of a run without an item id
When the whole of a run with no `item_id` is stored, it SHALL take the whole's
id and time: an `item_remove` of the chunk's id and an `item_upsert` of the
whole's id, the id a read of the store gives it.

#### Scenario: The end of such a run
- **GIVEN** a run with no `item_id`
- **WHEN** its whole is stored
- **THEN** the chunk's step is removed and the whole's step is upserted

### Requirement: Step of a tool call
`pre_tool_use` SHALL open a `tool_call` step.

#### Scenario: A new call
- **WHEN** a `pre_tool_use` arrives
- **THEN** a `tool_call` step opens

### Requirement: Changes of an open call
A `tool_call_update`, live or stored, a `post_tool_use` and a
`tool_call_abandoned` SHALL change the open call of the same lane and tool call
id.

#### Scenario: A completion
- **GIVEN** an open call
- **WHEN** its `post_tool_use` arrives
- **THEN** the same step completes

### Requirement: Detail revision of a change
Each change of a call SHALL add one to `detail_rev`.

#### Scenario: Two updates
- **GIVEN** an open call
- **WHEN** two updates arrive
- **THEN** `detail_rev` grows by two

### Requirement: Update with no open call
An update with no open call SHALL open a step.

#### Scenario: An update alone
- **WHEN** an update arrives for a call with no step
- **THEN** a step opens

### Requirement: Pending call in its row
A pending call that waits for no permission from a person SHALL read as
`running` while its turn runs.

#### Scenario: A pending call
- **GIVEN** a pending call with no permission request in a running turn
- **WHEN** it is read
- **THEN** it reads `running`

### Requirement: Call that waits for permission
A call waiting for permission from a person SHALL stay `pending` while its turn
runs.

#### Scenario: A waiting call
- **GIVEN** a call with an unanswered permission request
- **WHEN** it is read
- **THEN** it reads `pending`

### Requirement: New open of a running call
A new open SHALL show a running call with the status of its newest stored
progress and the preview of the newest stored update that gives one (see
"Preview of a call").

#### Scenario: A new open
- **GIVEN** a running call with stored progress
- **WHEN** a client opens the trajectory
- **THEN** it shows that status and preview

### Requirement: Fields that an update omits
A call SHALL keep the fields that an update does not send again.

#### Scenario: An update of the status
- **GIVEN** a call with a title
- **WHEN** an update sends only the status
- **THEN** the title stays

### Requirement: Cold read of a call
A cold read SHALL give a call of any count of updates the step a warm fold gives
it: it takes the title, kind, locations, subject and status of each update from
its facts, and counts each update in `detail_rev`.

#### Scenario: An intermediate update
- **GIVEN** a call whose middle update set a field
- **WHEN** a cold read makes the step
- **THEN** the step keeps that field

### Requirement: Payloads of a call in a cold read
A cold read of a call SHALL load the payload of the opener, the newest update,
the newest update that gives a preview and the newest with diffs.

#### Scenario: Many updates
- **GIVEN** a call of many updates
- **WHEN** a cold read runs
- **THEN** it loads those payloads alone

### Requirement: Preview of a call
The `preview` of a call SHALL be the first five lines, and at most 400
characters, of its output text, else of its `rawOutput`: a row shows that much.

#### Scenario: A long output
- **GIVEN** a call with ten lines of output
- **WHEN** it folds
- **THEN** the preview has the first five

### Requirement: Diff stat of a call
The `diff_stat` of a call SHALL count the files of its diffs, and the `+` and
`-` lines of a patch, or the lines between the common start and the common end
of an old and a new text.

#### Scenario: An edit
- **GIVEN** a call with one diff of an old and a new text
- **WHEN** it folds
- **THEN** `diff_stat` counts one file and the changed lines

### Requirement: Locations from the diffs
A call with no `locations` SHALL take the paths of its diffs.

#### Scenario: A diff alone
- **GIVEN** an edit with a diff and no locations
- **WHEN** it folds
- **THEN** its locations are the diff paths

### Requirement: Diff counts on a row
A console SHALL show the counts of `diff_stat` on the row of an edit
(`sessions-terminals-and-logs`, "Diff counts of an edit row", `desktop-app`,
"Line counts of an edit step").

#### Scenario: An edit row
- **WHEN** a console draws an edit
- **THEN** its row has the counts

### Requirement: Path subject in the working directory
A path subject of a path inside the session working directory SHALL be relative
to that directory.

#### Scenario: A file in the worktree
- **GIVEN** a read of a file under the working directory
- **WHEN** the step is made
- **THEN** its subject is the relative path

### Requirement: Path subject below home
A path subject of a path outside the session working directory and below home
SHALL start with `~`.

#### Scenario: A file in home
- **GIVEN** a read of a file below home, outside the working directory
- **WHEN** the step is made
- **THEN** its subject starts with `~`

### Requirement: Line number of a subject
A subject SHALL include its line number only above 1.

#### Scenario: Line one
- **GIVEN** a read at line 1
- **WHEN** the step is made
- **THEN** the subject has no line number

### Requirement: Title of an MCP call
An MCP title SHALL read `<server> · <tool>` for `mcp__server__tool` and
`mcp.server.tool`.

#### Scenario: Both forms
- **GIVEN** calls named `mcp__ariadne__post` and `mcp.ariadne.post`
- **WHEN** their steps are made
- **THEN** both titles read `ariadne · post`

### Requirement: Cleanup of a command preview
A command preview SHALL use the output cleanup of the command detail (see "Code
fence of a command output", "Line endings of a command output", "Replaced
progress in a command output" and "Line breaks of a command output") before its
length limit.

#### Scenario: A fenced output
- **GIVEN** a command output in an empty fence
- **WHEN** the preview is made
- **THEN** it has no fence

### Requirement: Step of a permission request
`permission_request` SHALL open a `permission` step in the main lane.

#### Scenario: A request
- **WHEN** a permission request arrives
- **THEN** a `permission` step opens in the main lane

### Requirement: Call that a permission asks about
The open call that a permission asks about SHALL name it in `permission`.

#### Scenario: A request for a call
- **GIVEN** an open call
- **WHEN** a permission request for it arrives
- **THEN** the call names the step in `permission`

### Requirement: Reply to a permission
`permission.replied` SHALL answer the newest pending permission of the session.

#### Scenario: Two pending permissions
- **GIVEN** two pending permissions
- **WHEN** a reply arrives
- **THEN** the newest one is answered

### Requirement: Removal of an allowed Ariadne tool step
A daemon allow of one of Ariadne's own tools SHALL remove its `permission` step
with an `item_remove`, as in `sessions-terminals-and-logs`.

#### Scenario: An Ariadne tool
- **WHEN** the daemon allows one of its own tools
- **THEN** the step is removed with an `item_remove`

### Requirement: Request that the daemon answers itself
A request with `waiting: false` is one the daemon answers itself (`auto`, `ai`,
`learned` or `plan`), and it SHALL wait on nobody: its step opens `answered`
with a null `answer`, which the reply fills in.

#### Scenario: An auto request
- **GIVEN** a request with `waiting: false`
- **WHEN** it folds
- **THEN** its step is `answered` with no answer
- **AND** the reply fills the answer

### Requirement: No attention for an answered request
A request that the daemon answers itself SHALL never be in `attention`.

#### Scenario: Warm and cold
- **GIVEN** a request that the daemon answers itself
- **WHEN** it is folded warm, read cold and read in the detail
- **THEN** it never waits

### Requirement: Call of a request that the daemon answers
The call of a request that the daemon answers itself SHALL stay `running`.

#### Scenario: An auto allowed call
- **GIVEN** an open call with an auto request
- **WHEN** it folds
- **THEN** the call stays `running`

### Requirement: Print of an answered request
`ariadne session logs -f` SHALL print a request that the daemon answers itself
with its answer.

#### Scenario: A followed log
- **GIVEN** a request that the daemon answered
- **WHEN** the user follows the logs
- **THEN** the request is printed with its answer

### Requirement: Step of a question
A native `question` (`acp-runtime`, "Question event") SHALL open a `question`
step.

#### Scenario: A question
- **WHEN** a `question` event arrives
- **THEN** a `question` step opens

#### Scenario: A question in the terminal console
- **GIVEN** a question with choices from a legacy host
- **WHEN** the terminal console draws it
- **THEN** it is a message with each choice and the recommended tag
- **AND** its answer shows as a user message

#### Scenario: A question in the desktop app
- **GIVEN** an open question from a legacy host
- **WHEN** the desktop app draws the trajectory
- **THEN** it is a message in turn order with the head `◇ Question`, numbered
  choices and the recommended tag

#### Scenario: A subagent's questions in the terminal console
- **GIVEN** a subagent lane
- **WHEN** the terminal console draws it
- **THEN** it uses whole messages, questions and run folds

### Requirement: Text of a question step
The `question` of the step SHALL be the message, and its `hint` and `options`
are the title and the choices of the form's first field that offers choices.

#### Scenario: A form with choices
- **GIVEN** a form whose second field offers choices
- **WHEN** the step is made
- **THEN** `hint` and `options` come from that field

### Requirement: Close of a question step
`question.resolved` SHALL close the step: `accept` is `answered`, with each
field of the content as `field: value` in `answer`; `decline` is `declined`; and
`cancel` is `cancelled`.

#### Scenario: An accepted question
- **GIVEN** an open question
- **WHEN** it is accepted
- **THEN** the step is `answered` with `field: value` lines

#### Scenario: A declined question
- **WHEN** a question is declined
- **THEN** the step is `declined`

### Requirement: Other field of a choice
A `<choice key>_other` field (`sessions-terminals-and-logs`, "Companion field of
a choice") SHALL have no line of its own in `answer`: its text follows the picks
in the line of its choice.

#### Scenario: A custom answer
- **GIVEN** a choice with picks and an `_other` text
- **WHEN** the answer is made
- **THEN** the text follows the picks in the line of the choice

#### Scenario: A field with no choices
- **GIVEN** an `_other` key whose field has no choices to pick
- **WHEN** the answer is made
- **THEN** it stays apart

### Requirement: Keys of an other answer
`answers` SHALL keep both the choice key and its `_other` key.

#### Scenario: A custom answer
- **WHEN** an answer with an `_other` text is accepted
- **THEN** `answers` has both keys

### Requirement: Stored text of an other answer
A stored `answer.text` SHALL give its `<choice key>_other: text` the line of its
choice, after the picks.

#### Scenario: A stored answer
- **GIVEN** a stored `answer.text` with an `_other` line
- **WHEN** it folds
- **THEN** the line names the question of the choice and not the field

### Requirement: Empty other value
An empty or null value of a choice key and its `_other` key SHALL add no text
and no comma.

#### Scenario: An empty custom text
- **GIVEN** an empty `_other` value
- **WHEN** the line is made
- **THEN** it has no trailing comma

### Requirement: Legacy request with a question
A legacy `agent_request` with a question SHALL fold the same way as a question.

#### Scenario: A legacy question
- **WHEN** a legacy `agent_request` with a question folds
- **THEN** it is a `question` step

### Requirement: Legacy request with no question
A legacy `agent_request` with no question SHALL be a `note`.

#### Scenario: A legacy request
- **WHEN** a legacy `agent_request` with no question folds
- **THEN** it is a `note`

### Requirement: Step of a session error
`session.error` SHALL be an `error` step, from its payload.

#### Scenario: An error
- **WHEN** `session.error` arrives
- **THEN** an `error` step opens

### Requirement: Diagnosis of an error
`session.diagnosis` SHALL set the `diagnosis` of the error it names
(`advisory-failure-diagnosis`), from its payload.

#### Scenario: A diagnosis
- **GIVEN** an error step
- **WHEN** a diagnosis names it
- **THEN** the step has the `diagnosis`

### Requirement: Errors counted from the head
The index SHALL count every error of a turn from its head.

#### Scenario: Many errors
- **GIVEN** a turn of 30 errors
- **WHEN** it is read
- **THEN** all 30 are counted

### Requirement: Error payloads of a read
A read SHALL load the payloads of the newest 20 errors of a turn and their
diagnoses.

#### Scenario: Many errors
- **GIVEN** a turn of 30 errors
- **WHEN** it is read
- **THEN** the newest 20 payloads load

### Requirement: Note steps of session events
`session_start`, `session_end`, `session.switched` and `session.pin_fallback`
SHALL be `note` steps.

#### Scenario: A switch
- **WHEN** `session.switched` arrives
- **THEN** a `note` step opens

### Requirement: Warning for a pin fallback
A pin fallback SHALL be a warning.

#### Scenario: A fallback
- **WHEN** `session.pin_fallback` arrives
- **THEN** its note is a warning

### Requirement: Lane of a note
A note SHALL be in the lane of its event, so a subagent's notice is a step of
that subagent's lane and the main lane does not count it (see "Lane of a
subagent event").

#### Scenario: A child's notice
- **WHEN** a subagent sends a notice
- **THEN** it is a note of the subagent's lane

### Requirement: Step of a notice
A `notice` (`acp-runtime`, "Notice event") SHALL be a `note` step with the
origin `notice`. Its text is the title, then ` · ` and the description where it
has one.

#### Scenario: A notice with a description
- **WHEN** a notice has a title and a description
- **THEN** the note reads `title · description`

### Requirement: Severity of a notice step
A `warning` or an `error` notice SHALL be a warning, and every other severity is
info: a note has no stronger severity.

#### Scenario: An error notice
- **WHEN** a notice of severity `error` folds
- **THEN** the note is a warning

### Requirement: Severity from the facts of a notice
The fold SHALL take the severity of a notice from its facts (see "Facts of an
event"), so a head counts a warning as its payload does.

#### Scenario: A head
- **GIVEN** a warning notice read as a head
- **WHEN** the turn counts its notices
- **THEN** it counts as a warning

### Requirement: Step of a compaction
The first `compaction_update` of a `compaction_id` in a lane SHALL open a
`compaction` step.

#### Scenario: A first update
- **WHEN** the first update of a compaction arrives
- **THEN** a `compaction` step opens

### Requirement: Change of a compaction step
A later `compaction_update` SHALL change the step: its status, its summary and
its error.

#### Scenario: A later update
- **WHEN** a second update of the same compaction arrives
- **THEN** the step changes and no step is added

### Requirement: Summary of a compaction step
A stored `compaction_update` holds the whole summary of its compaction so far,
so its summary SHALL replace the step's, an empty one included.

#### Scenario: An empty summary
- **GIVEN** a step with a summary
- **WHEN** a stored update has an empty summary
- **THEN** the step's summary is empty

### Requirement: Newest change of a compaction
The later `compaction_update` SHALL be the newest change of the compaction step,
so a read loads it beside the opener.

#### Scenario: A cold read
- **GIVEN** a compaction with two updates
- **WHEN** a cold read runs
- **THEN** it shows the newest

### Requirement: One compaction step in a lane
A compaction SHALL hold one step in its lane, found by the step its lane opened
for it: another lane may run a compaction of the same ACP id.

#### Scenario: One id in two lanes
- **GIVEN** the main lane and a child that compact with one ACP id
- **WHEN** both update
- **THEN** each changes its own step

### Requirement: Turn of a compaction
A compaction SHALL belong to the turn of its first event. An update after a
later prompt changes that step, and the later turn counts no step for it.

#### Scenario: A compaction across a prompt
- **GIVEN** a compaction that began before a prompt
- **WHEN** an update arrives after it
- **THEN** the first turn's step changes, warm, rebuilt and on the steps route

#### Scenario: A child's compaction
- **GIVEN** a child's compaction across a prompt
- **WHEN** it updates
- **THEN** the child's lane does the same

### Requirement: Update of a compaction with no first event
A read SHALL seed the first event of each compaction from the heads, so an
update whose first event the read does not hold opens no step.

#### Scenario: An update past the read
- **GIVEN** a read that does not hold the first event of a compaction
- **WHEN** it folds an update of it
- **THEN** no step opens

### Requirement: Compaction updates of a steps page
The steps route SHALL load the newest update of each compaction its page shows,
up to the read's bound, also past the turn.

#### Scenario: A later update
- **GIVEN** a compaction whose newest update is past the turn
- **WHEN** its turn is paged
- **THEN** the page shows that update

### Requirement: Compaction updates of a turn read
A read of turns SHALL load, up to the read's bound, the newest update of each
compaction in a shown turn's `notices`: from a turn the read skips, such as a
turn without the lane of a subagent query (see "Subagent query of the
trajectory"), and past the cursor of a page of older turns (see "Page of older
turns").

#### Scenario: A completion in a skipped turn
- **GIVEN** a compaction completed in a turn that a subagent query skips, behind
  more notices and payloads than the limits
- **WHEN** the query runs, or a page of older turns whose cursor comes before
  the update
- **THEN** it reads as a warm fold reads it

### Requirement: Update from outside the shown turns
A compaction update from outside the shown turns SHALL change the step of the
compaction, and opens no turn and no step.

#### Scenario: An update from a skipped turn
- **GIVEN** an update loaded from a skipped turn
- **WHEN** it folds
- **THEN** the step changes and no turn or step opens

### Requirement: Blob URL of a content block
A content block with bytes SHALL carry a `blob` URL under
`/v1/sessions/{id}/trajectory/blobs/`, and never the bytes.

#### Scenario: An image
- **GIVEN** a message with an image
- **WHEN** it is served
- **THEN** the image block has a blob URL and no bytes

### Requirement: Adjacent text blocks
Adjacent text blocks SHALL read as one: a stored whole keeps a block per chunk
(`acp-runtime`, "Content blocks of a run"), and the stream appends its chunks to
one block.

#### Scenario: A stored whole of chunks
- **GIVEN** a stored whole with a block per chunk
- **WHEN** it is read
- **THEN** the chunks are one text

### Requirement: Unknown event kind
An event of an unknown kind SHALL change nothing.

#### Scenario: An unknown kind
- **WHEN** an event of an unknown kind folds
- **THEN** nothing changes

### Requirement: Event without the fields of a later daemon
An event without the fields of a later daemon SHALL fold with what it has.

#### Scenario: An old event
- **GIVEN** an event without the fields of a later daemon
- **WHEN** it folds
- **THEN** it folds with its own fields

### Requirement: Step of a subagent
A subagent SHALL be a `subagent` step in the turn of its parent, opened by the
first event of the session that names it.

#### Scenario: A child of a turn
- **GIVEN** a turn whose child is announced
- **WHEN** it folds
- **THEN** the turn has a `subagent` step

### Requirement: Changes of a subagent
`subagent_update` SHALL change the subagent's title, task, state and
`can_cancel`.

#### Scenario: An update
- **WHEN** a `subagent_update` changes the state
- **THEN** the step has the new state

### Requirement: Subagents of a snapshot
The snapshot SHALL list every subagent in `subagents`, except as "Unlisted
subagent with no first event" gives.

#### Scenario: Two children
- **GIVEN** two subagents
- **WHEN** the snapshot is made
- **THEN** `subagents` lists both

### Requirement: Ended subagent
An ended subagent SHALL have `can_cancel` false.

#### Scenario: A completed child
- **GIVEN** a subagent that completed
- **WHEN** it is read
- **THEN** `can_cancel` is false

### Requirement: Seed of a subagent in a read
A read SHALL seed each subagent by the first event of the session that names it,
before it folds any head. A later turn's event of it opens no step there: the
turn's count, page and activity hold no phantom subagent step, also where the
first event is past the budget.

#### Scenario: A child from an earlier turn
- **GIVEN** a child known from an earlier turn, shown, left out or past the
  budget
- **WHEN** a later turn is read
- **THEN** it has no step for the child
- **AND** every read counts each turn as a warm fold does

### Requirement: Place of the step of a subagent
The step of a subagent SHALL open where its first event folds.

#### Scenario: A first event
- **WHEN** the first event of a subagent folds
- **THEN** its step opens there

### Requirement: No step for a subagent with no first event
A subagent whose first event no fold of the read holds SHALL have no step.

#### Scenario: No first event
- **WHEN** a read holds only a later event of a subagent
- **THEN** it has no step

### Requirement: Unlisted subagent with no first event
The snapshot SHALL NOT list a subagent whose first event no fold of the read
holds.

#### Scenario: No first event
- **WHEN** the snapshot is read
- **THEN** the subagent is not in `subagents`

### Requirement: Lane of a subagent event
An event that names a subagent SHALL be in that subagent's lane, except as
"Events of the session's lane" gives.

#### Scenario: A child's tool call
- **WHEN** a tool call names a subagent
- **THEN** it is in that lane

### Requirement: Activity of a subagent
A subagent's `activity` SHALL count its lane.

#### Scenario: A child with two calls
- **GIVEN** a subagent with two tool calls
- **WHEN** it is read
- **THEN** its `activity` counts both

### Requirement: Plan of a lane
A plan SHALL be the plan of a lane and an ACP `plan_id`.

#### Scenario: Updates of one plan id
- **GIVEN** two updates of one `plan_id` in one lane
- **WHEN** they fold
- **THEN** they change one plan in place

### Requirement: Plan id on the wire
The `plan_id` of a plan on the wire SHALL be the id of its first stored event,
so every fold of the session names it the same.

#### Scenario: A fold built again
- **GIVEN** a plan
- **WHEN** a fold is built again
- **THEN** it has the same `plan_id`

### Requirement: Plan named by its first event
A plan SHALL be named by its first event, a `plan_removed` included: a removal
that comes before the plan's first update names the plan.

#### Scenario: A removal first
- **GIVEN** a `plan_removed` before the plan's first update
- **WHEN** a warm fold and a rebuilt one read it
- **THEN** both name the plan by the removal

### Requirement: Plan names in a read
A read SHALL name each plan by its first event from the heads, whatever payloads
its budget loads. A later update of a plan the read did not load keeps that id.

#### Scenario: A plan past the budget
- **GIVEN** a plan past the read budget
- **WHEN** a later update of it arrives
- **THEN** it keeps the first id

### Requirement: Update of a plan
A `plan_update` SHALL replace the plan of its lane and `plan_id`: an `items`
plan with its entries, and a `markdown` plan with its content and its path.

#### Scenario: A markdown plan
- **WHEN** a `markdown` plan is updated
- **THEN** the snapshot holds its text and path

### Requirement: Plan of another type
A plan of another type SHALL fold as an `items` plan with the entries it has.

#### Scenario: An unknown plan type
- **WHEN** a plan of another type arrives
- **THEN** it folds as an `items` plan

### Requirement: Plan of the old kind
A `plan` of the old kind carries no `plan_id`, and SHALL replace the one
old-form plan of its lane.

#### Scenario: Two old plans
- **WHEN** two `plan` events arrive in one lane
- **THEN** they are one fixed plan

### Requirement: Removed plan
A `plan_removed` SHALL mark the plan of its lane and `plan_id` removed.

#### Scenario: A removal
- **GIVEN** an open plan
- **WHEN** `plan_removed` arrives
- **THEN** the plan is marked removed

### Requirement: Removed plan opened again
A later `plan_update` of a removed `plan_id` SHALL open the plan again.

#### Scenario: An update after a removal
- **GIVEN** a removed plan
- **WHEN** its `plan_update` arrives
- **THEN** the plan is open again

### Requirement: Removed markdown plan
A `markdown` plan SHALL be removed by a `plan_removed` of its lane and
`plan_id`, and keeps its text until then.

#### Scenario: A removal of a markdown plan
- **GIVEN** an open `markdown` plan
- **WHEN** `plan_removed` arrives
- **THEN** it is removed

### Requirement: Open markdown plan in the consoles
The consoles SHALL show an open `markdown` plan (`sessions-terminals-and-logs`,
"Open of the plan view", `desktop-app`, "Text of an open markdown plan").

#### Scenario: An open plan
- **GIVEN** an open `markdown` plan
- **WHEN** a console shows the session
- **THEN** the plan shows

### Requirement: Plan change op
Each change of a plan SHALL be a `plan_upsert` with the whole plan, and the turn
that made it.

#### Scenario: A change
- **WHEN** a plan changes
- **THEN** a `plan_upsert` carries the whole plan and the turn

### Requirement: Session from the row
`session` SHALL start from the row: status, attention, usage and context.

#### Scenario: A snapshot
- **WHEN** a snapshot is made
- **THEN** `session` has the status, attention, usage and context of the row

### Requirement: Session patch of an update event
A `session_updated` domain event of the session SHALL be a `session_patch`.

#### Scenario: A status change
- **GIVEN** an open stream
- **WHEN** the session is updated
- **THEN** it gets a `session_patch`

### Requirement: Running turn of the session
`running_turn_id` SHALL name the running turn.

#### Scenario: A running turn
- **GIVEN** a session with a running turn
- **WHEN** it is read
- **THEN** `running_turn_id` names it

### Requirement: Idle status with no running turn
With no running turn, a row status of `running` SHALL read as `idle` in the
trajectory.

#### Scenario: A quiet session
- **GIVEN** a row with status `running` and no running turn
- **WHEN** it is read
- **THEN** the trajectory says `idle`

### Requirement: Row unchanged by the idle reading
The `idle` reading SHALL NOT change the session row or the scheduler rules of
`scheduler-attention-and-watchdogs`.

#### Scenario: The row of a quiet session
- **GIVEN** a quiet session that reads `idle`
- **WHEN** the row is read
- **THEN** its status is still `running`

### Requirement: Display state in the session
`mode`, `config_options`, `title`, `cost` and `commands` SHALL start from the
display state that the current launch reported (`acp-runtime`, "Display state of
a session").

#### Scenario: A reported state
- **GIVEN** a launch that reported a mode, options, a title, a cost and commands
- **WHEN** the session is read
- **THEN** `session` holds them

### Requirement: Read of the display state after the follow
A hub SHALL read the display state after it follows the console, so a change
after that read reaches it live.

#### Scenario: A change during an open
- **GIVEN** a hub that opens
- **WHEN** the title changes after the read
- **THEN** the hub gets it live

### Requirement: Send now of the session
`send_now` SHALL be `steer` where the `steering` of the display state is true,
and `interrupt` everywhere else (`acp-runtime`, "Steering in the display
state").

#### Scenario: An agent without steering
- **GIVEN** an agent that does not know steering
- **WHEN** the session is read
- **THEN** `send_now` is `interrupt`

### Requirement: Prompt capabilities of the session
`prompt_capabilities` SHALL be that of the display state, and both of its fields
are false until the launch reports them (`acp-runtime`, "Prompt capabilities in
the display state").

#### Scenario: Before a report
- **GIVEN** a launch that reported nothing
- **WHEN** the session is read
- **THEN** both fields are false

### Requirement: Live display state update
A live `display_state_update` SHALL set each field it carries.

#### Scenario: A new mode
- **WHEN** an update carries a new mode
- **THEN** the session has the new mode

### Requirement: Patch of a display state change
A change from a live `display_state_update` SHALL be a `session_patch`.

#### Scenario: A change
- **WHEN** an update changes a field
- **THEN** the stream sends a `session_patch`

### Requirement: Staffing fields from the row
`seat`, `step`, `agent`, `model` and `effort` SHALL start from the row.

#### Scenario: A snapshot
- **WHEN** a snapshot is made
- **THEN** `session` has the five fields

#### Scenario: Fields in the API documents
- **WHEN** the committed OpenAPI document and the client types made from it are
  read
- **THEN** they hold `seat`, `step`, `agent`, `model`, `effort` and `host` of
  the session and `brief` of a prompt
- **AND** the schema requires each of them

### Requirement: Patch of a staffing change
A `session_updated` event of the session SHALL carry each change of `seat`,
`step`, `agent`, `model` and `effort` as a `session_patch`, a switch to another
model of the same agent included.

#### Scenario: A model switch
- **GIVEN** an open stream
- **WHEN** the session switches to another model of the same agent
- **THEN** it gets a `session_patch`

### Requirement: Seat and step of the session
`seat` SHALL be the seat of the session, and `step` is the workflow column of
its task agent, null where it has none.

#### Scenario: An orchestrator
- **GIVEN** an orchestrator session
- **WHEN** it is read
- **THEN** `step` is null

### Requirement: Agent of the session
`agent` SHALL be the ACP agent id of the session: the registry agent its model
pin names.

#### Scenario: A pinned agent
- **GIVEN** a model pin of a registry agent
- **WHEN** the session is read
- **THEN** `agent` is that agent's id

### Requirement: Model of the session
`model` SHALL be the current value of the config option of the category `model`,
where the agent offers it. An option that is offered gives its current value,
null where it has none.

#### Scenario: A model option
- **WHEN** the agent offers a model option
- **THEN** `model` is its current value

### Requirement: Effort of the session
`effort` SHALL be the current value of the option of the category
`thought_level`. An option that is offered gives its current value, null where
it has none.

#### Scenario: An effort option with no value
- **WHEN** the offered option has no current value
- **THEN** `effort` is null

### Requirement: Model with no option
Only where the agent offers no model option, `model` SHALL be the model of the
row's pin, without its agent.

#### Scenario: No model option
- **WHEN** the agent offers none
- **THEN** `model` is the model of the pin

### Requirement: Effort with no option
Only where the agent offers no option of the category `thought_level`, `effort`
SHALL be the effort of the row.

#### Scenario: No effort option
- **WHEN** the agent offers none
- **THEN** `effort` is the row's effort

### Requirement: Host of the session
`host` SHALL be the name of the host that runs the task of the session, and
`local` for a session with no task and for a task that names no host.

#### Scenario: An orchestrator
- **GIVEN** a session with no task
- **WHEN** it is read
- **THEN** `host` is `local`

### Requirement: Host unchanged under a hub
`host` SHALL NOT change while a hub follows the session.

#### Scenario: A followed session
- **GIVEN** a hub on a session
- **WHEN** the session is updated
- **THEN** `host` stays

### Requirement: Grouped values of a config option
A config option SHALL list the values of every group of a grouped select.

#### Scenario: A grouped select
- **GIVEN** an option with two groups
- **WHEN** it is read
- **THEN** it lists the values of both

### Requirement: Value of an option that is not text
A value of a config option that is not text, such as a boolean, SHALL read as
its JSON.

#### Scenario: A boolean
- **GIVEN** a boolean option
- **WHEN** it is read
- **THEN** its value is `true` or `false`

### Requirement: Commands of the agent
The agent's own `available_commands_update` SHALL set `commands`, except a
stored one (see "Stored command list of an earlier daemon").

#### Scenario: A live list
- **WHEN** the agent sends its command list
- **THEN** `commands` holds it

### Requirement: Stored command list of an earlier daemon
A stored `available_commands_update`, from a daemon before the display state,
SHALL set `commands` only where the current launch reported no display state.

#### Scenario: A reported state
- **GIVEN** a reported display state and an older stored list
- **WHEN** the session is read
- **THEN** the stored list yields to the state

### Requirement: Reported empty command list
A reported state SHALL be the agent's word, an empty list of commands included.

#### Scenario: An empty list
- **GIVEN** a reported empty command list and a stored list
- **WHEN** the session is read
- **THEN** `commands` is empty

### Requirement: Stored command list in a cold read
A cold read SHALL load the newest stored `available_commands_update` of the
session.

#### Scenario: Two stored lists
- **GIVEN** two stored lists and no display state
- **WHEN** a cold read runs
- **THEN** `commands` is the newest

### Requirement: Events and heads of the fold
The fold SHALL take full events and heads. A head is an event's id, kind, lane,
facts and time, and no payload.

#### Scenario: A head
- **WHEN** a read passes a head to the fold
- **THEN** the fold counts it with no payload

### Requirement: One path for the index of a turn
The fold SHALL keep the index of each turn, its step openers, its calls and its
counts, from both by one path, so a turn read as a few full events among many
heads counts as a turn read whole does.

#### Scenario: Heads and whole events
- **GIVEN** one turn
- **WHEN** it is folded from heads and from whole events
- **THEN** both count the same

### Requirement: Steps from full events
A full event SHALL also make and change steps.

#### Scenario: A full event
- **WHEN** a full tool event folds
- **THEN** its step is made

### Requirement: Opener of a step in the index
Each opener SHALL keep the step's id on the wire and the stored row that opened
it.

#### Scenario: A message with its own item id
- **GIVEN** a message whose `item_id` is not its event's id
- **WHEN** the index is made
- **THEN** it keeps both

### Requirement: Newest change of a step in the index
The index SHALL keep each step's newest stored change apart: a message whose
`item_id` is not its event's id is loaded by its rows.

#### Scenario: A read of such a message
- **GIVEN** a message whose `item_id` is not its event's id
- **WHEN** a cold read and a page run
- **THEN** it keeps its answer and pages by its place

### Requirement: Pairs outside the held turns
The fold SHALL pair every permission request and reply, and every question and
resolution, of the session, also those outside the turns it holds.

#### Scenario: A pruned turn
- **GIVEN** a pruned turn with an open question
- **WHEN** a later answer arrives
- **THEN** it finds the question

### Requirement: Payload budget of a read
A read SHALL load at most 500 full event payloads: an open, a page of older
turns, and a page of a turn's steps. Five hundred events are about five
megabytes at the ten-kilobyte average of a tool end.

#### Scenario: A long session
- **GIVEN** a session of many events
- **WHEN** it is opened
- **THEN** at most 500 payloads are loaded

#### Scenario: A long page
- **GIVEN** a turn of many more events than the budget
- **WHEN** a page of its steps is read
- **THEN** at most 500 payloads are loaded

### Requirement: Newest event of a read
A read SHALL take the newest event id first, and every query of the read stops
at it.

#### Scenario: An event during a read
- **GIVEN** a read in progress
- **WHEN** a new event is stored
- **THEN** the read holds nothing above its bound

### Requirement: Order of the loaded rows
A read SHALL fold the heads of the turns it shows, then load the rows a client
sees, as far as the budget goes, in this order:

```
1. each shown turn whole, newest turn first: its prompt, its answer, its
   newest 100 permissions and questions that wait, its newest 20 errors with
   their diagnoses, its newest 20 notices, each compaction with its newest
   update wherever it is, the limits of the attention and the notices, and the messages and
   questions of its shown with their newest changes
2. the last 50 steps of the newest turn's lane if it runs, each with its
   newest change, newest step first
3. the attention of the older turns that a read holds outside the shown
   ones, one step at a time
4. the first event of each plan, its newest update and its newest event,
   which can be a plan_removed
5. the first event and the newest update of each subagent
```

#### Scenario: A running turn and subagents
- **GIVEN** more rows than the budget
- **WHEN** a read runs
- **THEN** the running turn's window loads before the subagents

#### Scenario: A cold read of a plan
- **GIVEN** a plan past the shown turns
- **WHEN** a cold read runs
- **THEN** it names the plan by its first event

### Requirement: Budget of the turn wholes
The wholes of the shown turns SHALL take at most four fifths of the budget.

#### Scenario: A long open
- **GIVEN** many long turns
- **WHEN** a read opens
- **THEN** the whole turns stay within four fifths

### Requirement: Turn whose whole does not fit
Except the newest turn (see "Newest turn over the budget"), the first turn whose
whole does not fit SHALL NOT be shown, nor any older one, so each shown turn
holds the `attention` and the `shown` a warm hub holds.

#### Scenario: Twenty long turns
- **GIVEN** twenty closed turns of 25 messages and 20 warnings each, with a plan
  and a subagent
- **WHEN** a read with the budget runs
- **THEN** it shows the turns whose wholes fit, each with its whole `shown`
- **AND** the plan and the subagent load

#### Scenario: Attention of a shown turn
- **GIVEN** shown turns with errors
- **WHEN** a read runs
- **THEN** each holds its whole attention within the cap

### Requirement: Newest turn over the budget
The newest turn SHALL show its prompt and answer even where its whole does not
fit.

#### Scenario: An oversized newest turn
- **GIVEN** a newest turn whose whole does not fit
- **WHEN** it is read
- **THEN** its prompt and answer show

### Requirement: Budget left for the other rows
The fifth of the budget left SHALL be for the rows after the wholes: a hundred
rows of the 500 hold a window of 50 calls.

#### Scenario: A running turn
- **GIVEN** a running turn after large closed turns
- **WHEN** it is read
- **THEN** its window of 50 calls loads

### Requirement: Size of the largest whole
The largest whole, of 100 waiting steps, 20 errors, 20 notices and 20 shown
messages with their changes, is about 320 rows, and SHALL fit in the four fifths
of the budget.

#### Scenario: A full turn
- **GIVEN** a turn at every limit
- **WHEN** it is read
- **THEN** its whole fits

### Requirement: Older turns with attention in a read
A read SHALL also hold the older turns with attention, outside the turns it
shows, so that a later answer or diagnosis finds its step: every turn with a
permission or a question that waits, and the newest 20 turns with an error.
Twenty keeps a day of failed turns.

#### Scenario: Attention outside the window
- **GIVEN** an older turn with a waiting question
- **WHEN** a later answer arrives
- **THEN** it finds the step

#### Scenario: Many failed turns
- **GIVEN** a question behind more than twenty failed turns
- **WHEN** a read runs
- **THEN** the question stays in the read

### Requirement: First event from before the shown turns
A first event of a subagent or a plan from before the turns a read shows SHALL
keep the turn it came in.

#### Scenario: A child opened before the window
- **GIVEN** a subagent opened before the shown turns
- **WHEN** a read runs
- **THEN** it keeps its step and parent

### Requirement: Snapshot route
`GET /v1/sessions/{id}/trajectory` SHALL answer the snapshot: `rev`, `session`,
the newest `limit` turns oldest first (20 by default, at most 50), `has_older`,
`subagents` and `plans`.

#### Scenario: A first open
- **GIVEN** a session with more than 20 turns that fit the budget
- **WHEN** the client reads the trajectory
- **THEN** it gets the newest 20 turns, oldest first

#### Scenario: The committed API documents
- **WHEN** the committed OpenAPI document and the client types made from it are
  read
- **THEN** they hold every trajectory type, every step kind and every op

### Requirement: Turns of a snapshot
The turns of a snapshot SHALL be at most `limit`: the newest that fit the budget
of a read whole (see "Turn whose whole does not fit"), and the newest turn also
where it does not fit. A warm hub's snapshot chooses them by the same rule, so
it is no larger than a read.

#### Scenario: A warm and a cold snapshot
- **GIVEN** the same events
- **WHEN** a warm hub and a read make a snapshot
- **THEN** they show the same turns

### Requirement: Page of older turns
With `before=<turn_id>`, `GET /v1/sessions/{id}/trajectory` SHALL answer the
whole turns older than that turn, read from the store, at `rev` 0.

#### Scenario: An older page
- **GIVEN** a long session
- **WHEN** the client reads with `before`
- **THEN** it gets whole older turns with `rev` 0

### Requirement: Close of the last older turn
The prompt of `before` SHALL close the last turn of a `before` page as it closed
it in the session.

#### Scenario: An interrupted turn
- **GIVEN** a turn that the prompt of `before` interrupted
- **WHEN** the page is read
- **THEN** it shows the interruption

### Requirement: Subagent query of the trajectory
With `subagent=<id>`, `GET /v1/sessions/{id}/trajectory` SHALL read the store
and choose the newest `limit` turns that hold events of that lane, and each
carries the last 50 of them.

#### Scenario: A child's turns
- **GIVEN** a session with a subagent
- **WHEN** the client asks for it
- **THEN** the turns of its lane answer

### Requirement: Lane with no turn
A lane that no turn holds SHALL answer no turn.

#### Scenario: An unknown subagent
- **WHEN** the client asks for a subagent the session never had
- **THEN** the answer has no turn

### Requirement: Page of a turn's steps
`GET /v1/sessions/{id}/trajectory/turns/{turn_id}/steps` SHALL answer one page
of a turn's steps, oldest first: the `limit` steps before the step `before` (50
by default, at most 200), and `earlier_steps`.

#### Scenario: Pages of a turn
- **GIVEN** a turn of 120 steps
- **WHEN** the client pages it
- **THEN** the steps come in pages of 50

### Requirement: Cursor of a steps page
The page SHALL come from the cursor, whatever an open holds: `before` names a
step, and the page holds the steps the lane opened before it, by their place.

#### Scenario: A cursor outside the window
- **GIVEN** a `before` step older than the last open
- **WHEN** the page is read
- **THEN** it holds the steps before it

### Requirement: Unknown cursor
A `before` that names no step of the lane SHALL answer an empty page.

#### Scenario: A bad cursor
- **WHEN** the client sends an unknown `before`
- **THEN** the page is empty

### Requirement: Cursor of a run
The `before` of a run SHALL page that run (see "Cursor of a run segment").

#### Scenario: A run
- **GIVEN** a run with its `before`
- **WHEN** the client pages from it
- **THEN** it gets the run

### Requirement: Page cut short by the budget
A page cut short by the budget SHALL keep its newest steps, and `earlier_steps`
counts the rest.

#### Scenario: A page over the budget
- **GIVEN** a page whose payloads pass the budget
- **WHEN** it is read
- **THEN** it keeps the newest steps
- **AND** it loads the budget at most

### Requirement: Close of a paged turn
The prompt after the paged turn SHALL close it as it closed it in the session,
so a call that prompt cut short reads as `interrupted`.

#### Scenario: An interrupted turn
- **GIVEN** a turn whose call the next prompt cut short
- **WHEN** its steps are paged
- **THEN** the call reads `interrupted`

### Requirement: Steps of a subagent
With `subagent`, the steps route SHALL page that subagent's steps.

#### Scenario: A child's page
- **WHEN** the client pages a turn with `subagent`
- **THEN** it gets the steps of that lane

### Requirement: Unknown turn
A `turn_id` of the steps route that opens no turn SHALL be a 404.

#### Scenario: A bad turn id
- **WHEN** the client asks for the steps of an unknown turn
- **THEN** the answer is 404

### Requirement: Frames of the trajectory stream
`GET /v1/sessions/{id}/trajectory/stream` SHALL send one `snapshot`, then an
`update` frame `{rev, ops}` per revision.

#### Scenario: A stream
- **WHEN** a client opens the stream
- **THEN** it gets one snapshot and then updates

### Requirement: Consecutive revisions
Each `rev` of the stream SHALL be one more than the revision before it.

#### Scenario: Two updates
- **WHEN** two revisions go out
- **THEN** their `rev` values follow each other

### Requirement: Turn upsert
A `turn_upsert` SHALL carry the turn with its `segments`, and no steps and no
`shown`: a message that streams grows by its `item_upsert` and its `text_append`
ops (see "Later chunk of a run").

#### Scenario: A turn upsert
- **WHEN** a turn changes
- **THEN** the op has `segments` and no steps or `shown`

### Requirement: New snapshot on a reconnect
A reconnect SHALL get a new snapshot.

#### Scenario: A reconnect
- **GIVEN** a client that lost its stream
- **WHEN** it opens again
- **THEN** it gets a snapshot

### Requirement: One hub for each session
All the subscribers of a session SHALL share one hub: one merge of the stored
and the live events feeds one fold, and one broadcast sends each revision.

#### Scenario: Two subscribers
- **GIVEN** two clients of one session
- **WHEN** an event arrives
- **THEN** one fold makes one revision for both

### Requirement: Same revisions for all subscribers
Two subscribers of a session SHALL receive the same `rev` sequence.

#### Scenario: Two subscribers
- **GIVEN** two subscribers that open at once
- **WHEN** the session changes
- **THEN** both receive the same `rev` sequence

### Requirement: Concurrent first subscribers
Two subscribers that come at once to a session with no hub SHALL open one hub.

#### Scenario: Two cold subscribers
- **WHEN** two clients open a quiet session at once
- **THEN** they share one hub

### Requirement: Resync of a subscriber that falls behind
A subscriber that falls more than 1024 revisions behind SHALL receive `resync`.

#### Scenario: A slow subscriber
- **WHEN** a subscriber is 1025 revisions behind
- **THEN** it gets `resync`

### Requirement: Closed stream after a fall behind
The stream of a subscriber that falls behind SHALL close.

#### Scenario: A slow subscriber
- **WHEN** it got `resync`
- **THEN** its stream closes

### Requirement: End of a hub
The hub SHALL end when its last subscriber leaves.

#### Scenario: The last subscriber
- **GIVEN** a hub with one subscriber
- **WHEN** it leaves
- **THEN** the hub ends

### Requirement: Turns that a hub keeps
A hub SHALL keep the newest 100 turns, and the older ones with attention outside
them.

#### Scenario: A long session
- **GIVEN** a session of over 100 turns with an old waiting question
- **WHEN** a hub follows it
- **THEN** it keeps the newest 100 and the question's turn

### Requirement: Turns held by heads alone
The read a hub opens on SHALL hold the older turns of its 50 that do not fit
whole by their heads alone (see "Turn whose whole does not fit").

#### Scenario: A large older turn
- **WHEN** a hub opens
- **THEN** that turn is held by its heads

### Requirement: Head-held turn not shown
A turn that a hub holds by its heads alone SHALL show in no snapshot and in no
`turn_upsert`.

#### Scenario: A head-held turn
- **WHEN** a snapshot is made
- **THEN** it does not hold that turn

### Requirement: Turn that a later event lets fit
A later stored event can make a newer turn cheaper, so that one of the turns
held by heads alone fits. The hub SHALL then read the store as a new open does,
up to that event, and take that turn whole from it, in the same revision as the
event.

#### Scenario: A cheaper newest turn
- **GIVEN** a hub with a turn held by its heads
- **WHEN** later events make the newest turn cheaper
- **THEN** the hub loads the older turn whole
- **AND** its snapshot is a fresh read's

### Requirement: Reload that sees what the hub has seen
A stored event that waits to reach the hub SHALL NOT be in the reload of a turn
held by heads alone, so the read sees what the hub has seen, and the hub's
snapshot is a fresh read's.

#### Scenario: Waiting events
- **GIVEN** stored events that wait to reach the hub
- **WHEN** the hub reloads an older turn
- **THEN** the turn shows and the snapshot is a read up to the hub's last event

### Requirement: Failed reload
A reload of a turn held by heads alone that fails SHALL end the hub with
`resync`.

#### Scenario: A failed read
- **WHEN** the reload read fails
- **THEN** the hub ends with `resync`

### Requirement: Refused reload
The reload of a turn held by heads alone can refuse it only for a step a live
event opened and the store does not hold yet. The hub SHALL NOT ask the same
again while the turns it asks for and those steps stay the same, and asks again
once either changes.

#### Scenario: A refused reload
- **GIVEN** a reload that was refused
- **WHEN** nothing changes and then the choice changes
- **THEN** the hub waits, and asks again after the change

### Requirement: Routes of a remote session
A session on a remote host SHALL serve the trajectory routes through the
forwarder, with the session named by its alias (`hosts`).

#### Scenario: A worker session
- **GIVEN** a session on a worker
- **WHEN** the source reads its trajectory
- **THEN** the request reaches the worker

### Requirement: Host name through the forwarder
The forwarder SHALL name the host of the task as `host` in the `session` of a
snapshot and in each `session_patch`, and in no other place: the worker names
its own host `local`.

#### Scenario: A snapshot and a patch
- **GIVEN** a session on a worker
- **WHEN** the source reads it and gets a patch
- **THEN** `host` is the worker's host name in both

### Requirement: Call detail route
`GET /v1/sessions/{id}/trajectory/items/{item_id}` SHALL answer the
`ToolCallDetailDto` of the `tool_call` step `item_id`: its id, its tool call id,
title, kind, status, `detail_rev` and `detail`.

#### Scenario: A command detail
- **WHEN** the client reads the detail of a command call
- **THEN** it has the command, the directory, the latest stored progress, the
  output and the exit code

### Requirement: Events of a call detail
The call's events SHALL be those the fold joins to the step (see "Changes of an
open call"): from its opener on, the events of its lane and its tool call id, up
to the event that ends the call, the next `pre_tool_use` of that id, or the end
of its turn.

#### Scenario: Another call
- **GIVEN** two calls in one turn
- **WHEN** the detail of one is read
- **THEN** the other's events are left out

#### Scenario: The end of the turn
- **GIVEN** a call open at the end of its turn
- **WHEN** its detail is read
- **THEN** the events end at the turn end

### Requirement: Payloads of a call detail
The detail route SHALL load at most 500 of the payloads of the call's events,
the opener and the newest. The ACP runtime stores each update with the whole
call so far (`acp-runtime`), so the newest holds it.

#### Scenario: A long call
- **GIVEN** a call of over 500 events
- **WHEN** its detail is read
- **THEN** the opener and the newest updates load

### Requirement: Detail revision of a call detail
`detail_rev` SHALL count every update, and one more where the end of the turn
closed the call: the `detail_rev` of the call's step.

#### Scenario: An interrupted call
- **GIVEN** a call that its turn interrupted
- **WHEN** its step and its detail are read
- **THEN** both have the same status and `detail_rev`

### Requirement: Pending call in a call detail
A call that is `pending` with its turn running, and with no unanswered
permission request for it, SHALL read `running` in the detail as in its row.

#### Scenario: A pending call
- **GIVEN** a pending call with no request
- **WHEN** its detail is read
- **THEN** it reads `running`, as its row does

### Requirement: Call that opens after its turn
A call that opens after its turn ended SHALL stay `pending`.

#### Scenario: A late call
- **GIVEN** a call that opens after its turn ended
- **WHEN** its detail is read
- **THEN** it reads `pending`

### Requirement: Typed detail of a call
`detail` SHALL be tagged by `type`, by the call's kind. These are the rules of
the folds of the two consoles.

#### Scenario: A read call
- **WHEN** the detail of a `read` call is read
- **THEN** `detail.type` is `file`

#### Scenario: The committed API documents
- **WHEN** the committed OpenAPI document and the client types made from it are
  read
- **THEN** they hold every detail type, every detail kind and both routes

### Requirement: Later field of a call
A later field of the call SHALL replace an earlier one, as an ACP update does.

#### Scenario: A new title
- **GIVEN** two updates with two titles
- **WHEN** the detail is read
- **THEN** it has the later title

### Requirement: Command detail
An `execute` call SHALL have a `command` detail (see "Output text of a call" and
"Command output from a terminal and content"):

```
command    the whole command, else the title
cwd        the input's cwd, workdir or working_directory
output     the call's output text
exit_code  the rawOutput's exit_code, exitCode or metadata.exit, else
           _meta.terminal_exit.exit_code
signal     the _meta.terminal_exit.signal, absent where the agent names none
truncated
```

#### Scenario: A command
- **GIVEN** a completed command call
- **WHEN** its detail is read
- **THEN** it has the command, `cwd`, `output` and `exit_code`

### Requirement: Command directory from the terminal
Where the input names no directory, `cwd` SHALL be `_meta.terminal_info.cwd`.

#### Scenario: No directory in the input
- **GIVEN** a command with `_meta.terminal_info.cwd`
- **WHEN** its detail is read
- **THEN** `cwd` is that directory

### Requirement: Kept part of a long output
A command output longer than one megabyte SHALL keep its last megabyte, where
the result and the errors are.

#### Scenario: Two megabytes
- **WHEN** an output of two megabytes is read
- **THEN** its last megabyte is there

### Requirement: Truncated flag of a long output
`truncated` SHALL be true for an output longer than one megabyte.

#### Scenario: Two megabytes
- **WHEN** an output of two megabytes is read
- **THEN** `truncated` is true

### Requirement: Output cut by the runtime
`truncated` SHALL also be true where the output is the terminal's and the
runtime cut it (`acp-runtime`, "Cut mark of a terminal output").

#### Scenario: A cut terminal output
- **GIVEN** terminal output that the runtime cut
- **WHEN** the detail is read
- **THEN** `truncated` is true

### Requirement: Code fence of a command output
A code fence that wraps a whole command output SHALL be removed, including an
empty fenced block.

#### Scenario: An outer fence
- **GIVEN** an output in a code fence
- **WHEN** the detail is read
- **THEN** the fence is gone

#### Scenario: An empty fence
- **GIVEN** an empty fenced block
- **WHEN** the detail is read
- **THEN** the output is empty

### Requirement: Line endings of a command output
In a command output, CRLF SHALL be treated as a line ending.

#### Scenario: CRLF
- **GIVEN** an output with CRLF lines
- **WHEN** the detail is read
- **THEN** the lines stay

### Requirement: Replaced progress in a command output
On each line of a command output, the detail SHALL keep the text after its last
remaining carriage return.

#### Scenario: Progress text
- **GIVEN** a line that a carriage return rewrote
- **WHEN** the detail is read
- **THEN** it has the last text

### Requirement: Line breaks of a command output
Line breaks of a command output outside a whole-output fence SHALL be preserved.

#### Scenario: Many lines
- **GIVEN** an output of three lines
- **WHEN** the detail is read
- **THEN** it has three lines

### Requirement: Diff detail
An `edit` call SHALL have a `diff` detail: for each `diff` entry, its path,
`old_text`, `new_text`, `unified` and `language`.

#### Scenario: An edit
- **GIVEN** an edit of one file
- **WHEN** its detail is read
- **THEN** it has the path, both texts, the diff and the language

### Requirement: Unified text of a diff
`unified` SHALL be the agent's patch, under a file header from the entry's path
where it has none, else the hunks between the old and the new text with three
lines of context.

#### Scenario: A patch with no header
- **GIVEN** an agent patch with no file header
- **WHEN** the detail is read
- **THEN** `unified` has a header from the path

### Requirement: File detail
A `read` call SHALL have a `file` detail: the path, the number of the first
line, the language and the text.

#### Scenario: A read
- **WHEN** the detail of a read is read
- **THEN** it has the path, first line, language and text

### Requirement: Numbered wrapper of a read
Where the text sits in the wrapper of a known agent and every line in it carries
its number, the text SHALL lose the numbers and the wrapper, and the first
number is the line, whatever offset the input asked for. The wrappers are these:

```
Claude Code    each line after its number and a tab, in a fence of three
               backticks or more; it can end with a notice such as
               [File truncated: showing 2 of 90 lines]
OpenCode       each line after its number, a colon and a space, under a header
               Read file <path>, lines <from>-<to>; it can end with a notice
               such as [Output truncated. …]; its range can start before the
               offset asked for, when the offset is past the end
OpenCode 1.x   the same lines between the lines <path>…</path>,
               <type>file</type> and <content> and a closing </content>; a
               notice such as (End of file - total 1 lines) comes before the
               close, and a <system-reminder> can follow it; its ACP call
               carries that output as one text block (OpenCode v1.4.0,
               tool/read.ts and acp/agent.ts)
```

#### Scenario: An OpenCode read
- **GIVEN** an OpenCode read with its header
- **WHEN** the detail is read
- **THEN** it gives the range it read

#### Scenario: An OpenCode 1.x read
- **GIVEN** an OpenCode 1.x read
- **WHEN** the detail is read
- **THEN** it gives the lines inside its tags

### Requirement: Notice in a read output
A notice of a wrapper SHALL be no line of the file, and the text leaves it out.

#### Scenario: A truncation notice
- **GIVEN** a Claude Code read with a truncation notice
- **WHEN** the detail is read
- **THEN** the lines before the notice are kept and the notice is gone

### Requirement: Read text in no wrapper
A `read` text in no known wrapper with a number on every line SHALL be the
file's own, a number at the start of a line included: it stays as it is.

#### Scenario: Numbered lines of a file
- **WHEN** a file's own lines start with numbers
- **THEN** the text keeps them

### Requirement: First line of a text in no wrapper
The line of a text in no wrapper SHALL be the call's first location line, else
the input's `line` or `offset`.

#### Scenario: An offset
- **GIVEN** a text in no wrapper, of a call with no location line
- **WHEN** its input asks an `offset`
- **THEN** the line is that offset

### Requirement: Search detail
A `search` call SHALL have a `search` detail: the input's `pattern`, `query` or
`regex`, else the query of a title `Search for '<query>'` or `Search for
'<query>' in <path>`, as Codex names a search it ran in a shell; and the output
text.

#### Scenario: A Codex shell search
- **GIVEN** a search whose title names the query
- **WHEN** the detail is read
- **THEN** it takes the query from the title

### Requirement: Fetch detail
A `fetch` call SHALL have a `fetch` detail: the input's `url`, and the output
text.

#### Scenario: A fetch
- **WHEN** the detail of a fetch is read
- **THEN** it has the `url` and the output text

### Requirement: Terminal of another call
A call of a kind other than `execute` that runs in a terminal SHALL keep its
`detail` by its kind, and add `terminal`: the fields of `command` without
`type`.

#### Scenario: An edit in a terminal
- **GIVEN** an edit that ran in a terminal
- **WHEN** its detail is read
- **THEN** it gives its diff and its terminal

#### Scenario: A read in a terminal
- **GIVEN** a read that ran in a terminal
- **WHEN** its detail is read
- **THEN** it gives its file and its terminal

### Requirement: Output of a terminal
The `output` of a `terminal` SHALL be the `_meta.terminal_output` data; empty
data is no terminal output. For `edit` and `generic`, it is else the `rawOutput`
text.

#### Scenario: An empty terminal output
- **GIVEN** an edit or a command with empty terminal output
- **WHEN** its detail is read
- **THEN** it gives the `rawOutput` text

### Requirement: Call that runs in a terminal
A call SHALL count as running in a terminal where its content has a `terminal`
entry, or its `_meta` has `terminal_info`, `terminal_output`,
`terminal_output_delta` or `terminal_exit`.

#### Scenario: A terminal entry
- **GIVEN** a call with a `terminal` content entry
- **WHEN** its detail is read
- **THEN** it has `terminal`

### Requirement: Text of a call that runs in a terminal
The text of the `file`, `search` or `fetch` detail of a call that runs in a
terminal SHALL be what the call reports, never the terminal output.

#### Scenario: A read in a terminal
- **GIVEN** a read that ran in a terminal
- **WHEN** the detail is read
- **THEN** its `text` is not the terminal output

### Requirement: Call with no terminal
A call with no terminal SHALL have no `terminal`.

#### Scenario: A plain read
- **WHEN** the detail of a read with no terminal is read
- **THEN** it has no `terminal`

### Requirement: Command output from a terminal and content
The `output` of `execute` with a terminal output SHALL be that output and the
text of the content entries: the longer one where one holds the other, else the
terminal output and then the text. `rawOutput` does not add to it.

#### Scenario: A text block beside the terminal
- **GIVEN** a command with a terminal output and a text block
- **WHEN** the detail is read
- **THEN** it keeps the terminal output

### Requirement: Generic detail
A call of a kind other than `execute`, `edit`, `read`, `search` and `fetch`
SHALL be `generic`: the call's content blocks, with a `blob` URL that names the
event that last set the content.

#### Scenario: Another call
- **WHEN** the detail of a call of another kind is read
- **THEN** it gives its content blocks

### Requirement: Language of a detail
`language` SHALL be the name the web console's highlighter knows for the file's
extension, such as `rust` or `typescript`, or none.

#### Scenario: A Rust file
- **GIVEN** a diff of a `.rs` file
- **WHEN** the detail is read
- **THEN** `language` is `rust`

### Requirement: Output text of a call
A call's output text SHALL be the text of its content entries, else its
`rawOutput` where that is text, else the `stdout` and `stderr` of a `rawOutput`
object, else its `output`, `aggregated_output`, `formatted_output` or `text`,
else the `_meta.terminal_output` data.

#### Scenario: Stdout and stderr
- **GIVEN** a `rawOutput` object with `stdout` and `stderr` and no content
- **WHEN** the output text is made
- **THEN** it holds both

### Requirement: Raw output with no text
A `rawOutput` that is no text and has no `stdout`, `stderr`, `output`,
`aggregated_output`, `formatted_output` or `text` SHALL be raw data: no typed
detail writes it out.

#### Scenario: An opaque raw output
- **GIVEN** a `rawOutput` object with other keys
- **WHEN** the detail is read
- **THEN** it stays out of the typed detail

### Requirement: Raw data of a call detail
With `raw=true`, the answer SHALL add `raw`: the call's raw input and raw
output, and the original tool name as `title`.

#### Scenario: An MCP call
- **GIVEN** an MCP call whose row shows `server · tool`
- **WHEN** the detail is read with `raw=true`
- **THEN** `raw.title` is the original tool name

#### Scenario: Raw titles in the API documents
- **WHEN** the committed OpenAPI document and the client types made from it are
  read
- **THEN** they have the raw tool title

### Requirement: No raw data by default
With `raw=false`, and without the parameter, the answer SHALL have no `raw`.

#### Scenario: No parameter
- **WHEN** the detail is read with no `raw`
- **THEN** the answer has no `raw`

### Requirement: Running call in the detail
In the detail of a call, a running call SHALL show the newest stored update of
it.

#### Scenario: A running call
- **GIVEN** a running call with stored updates
- **WHEN** its detail is read
- **THEN** it shows the newest

### Requirement: Unstored progress of a call
Progress that the ACP runtime has not stored yet SHALL be in the stream alone
(`acp-runtime`).

#### Scenario: Live progress
- **GIVEN** an update that is not stored yet
- **WHEN** the detail is read
- **THEN** it does not hold that update

### Requirement: Blob route
`GET /v1/sessions/{id}/trajectory/blobs/{event_id}/{index}` SHALL answer the
bytes of one image, audio or resource block of the session's stored event
`event_id`, with its MIME type, else `application/octet-stream`.

#### Scenario: An image blob
- **WHEN** the client reads the blob URL of an image
- **THEN** it gets the bytes and the MIME type

### Requirement: Isolation of a blob response
The blob response SHALL use a sandbox CSP and `nosniff` to isolate active
content.

#### Scenario: An HTML resource
- **WHEN** the client reads a resource blob
- **THEN** the response has a sandbox CSP and `nosniff`

### Requirement: Headers of a remote blob
The forwarder SHALL apply the sandbox CSP and `nosniff` to remote blobs.

#### Scenario: A worker blob
- **GIVEN** a blob of a worker session
- **WHEN** the source forwards it
- **THEN** it has the sandbox CSP and `nosniff`

### Requirement: Index of a blob
`index` SHALL be the place of the block in the event's `content`, in a call's
`content` entries, or in a compaction's `summary`: the place a `blob` URL names
(see "Blob URL of a content block").

#### Scenario: The second block
- **GIVEN** an event with two blocks with bytes
- **WHEN** the client reads index 1
- **THEN** it gets the second block

### Requirement: Unknown item of a detail
An `item_id` that opens no `tool_call` step of the session SHALL be a 404.

#### Scenario: An unknown item
- **WHEN** the detail of an unknown item is asked
- **THEN** it answers 404

### Requirement: Unknown blob
A blob that names no event of the session or no block with bytes SHALL be a 404.

#### Scenario: A block with no bytes
- **WHEN** a blob names a text block
- **THEN** it answers 404

### Requirement: Item among the step openers
The detail route SHALL fold the heads of the item's turn, from its prompt to the
item, and the item must be one of the step openers the fold indexes (see "Opener
of a step in the index"). So a progress or a completion row of an open call,
which joins its step, names no item.

#### Scenario: A progress row
- **GIVEN** a stored progress of an open call
- **WHEN** the client reads its id as an item
- **THEN** the answer is 404

### Requirement: Detail and blob routes of a remote session
A session on a remote host SHALL serve the call detail and blob routes through
the forwarder (see "Routes of a remote session").

#### Scenario: A worker call
- **GIVEN** a worker session
- **WHEN** the source reads a call's detail and a blob
- **THEN** both come through the forwarder

### Requirement: Forwarded blob bytes
The forwarder SHALL pass a blob's bytes as they are.

#### Scenario: A forwarded image
- **WHEN** the source reads a worker's blob
- **THEN** the bytes are unchanged

### Requirement: Alias in a forwarded blob URL
The forwarder SHALL give the session's alias to each `blob` URL of a content
block.

#### Scenario: A forwarded detail
- **GIVEN** a worker detail with a blob URL
- **WHEN** the source reads it
- **THEN** the URL names the alias

### Requirement: Forwarded raw data
The forwarder SHALL pass a call's `raw` as the agent sent it: no session id or
URL in it changes.

#### Scenario: A URL in the raw input
- **GIVEN** a raw input that holds a session URL
- **WHEN** the source reads it with `raw=true`
- **THEN** the URL is unchanged

### Requirement: Segments of a turn
`segments` SHALL give the lane of a turn in order, oldest first: each `message`
and each `question` by its id, and each `run` of the steps between them.

#### Scenario: A turn in order
- **GIVEN** a turn with messages, a question and tool calls
- **WHEN** it is read
- **THEN** `segments` has them in order with the runs between

### Requirement: Lane of the segments
The lane of the segments SHALL be the session's own, and the subagent's lane for
a subagent query (see "Subagent query of the trajectory").

#### Scenario: A child's trajectory
- **WHEN** a subagent query is made
- **THEN** `segments` are those of its lane

### Requirement: Steps of a run
A run SHALL hold the tool calls, the thoughts, the subagents, the permissions,
the notes, the errors and the compactions between two messages or questions.

#### Scenario: A run of work
- **GIVEN** a thought, two calls and a note between two messages
- **WHEN** the segments are made
- **THEN** one run holds them

### Requirement: Shown steps of a turn
`shown` SHALL hold the steps of the newest 20 messages and questions that
`segments` names, oldest first, as far as the fold holds them: a question with
its content open or answered, including its complete form (see "Form of a
question step") and accepted field values.

#### Scenario: An open question
- **GIVEN** a running turn with an open question
- **WHEN** it is read
- **THEN** the question is in `shown`

### Requirement: Answer beside the segments
`answer` and `answer_step_id` SHALL keep their values, the last message of
`segments` (see "Answer of a turn").

#### Scenario: A turn with messages
- **GIVEN** a turn with no user message
- **WHEN** a turn is read
- **THEN** `answer` is the last message of `segments`

### Requirement: Leading run of a long turn
Past 20 messages and questions, the older part of the turn SHALL be one leading
run: every step before the oldest of the newest 20, its messages and its
questions included. Twenty are about a screen, as for the errors and notices;
the older part is a page of the steps route away, and a turn of a thousand
messages costs a read no more payloads than a turn of twenty.

#### Scenario: Past twenty messages
- **GIVEN** a turn of 25 messages
- **WHEN** it is read
- **THEN** the older part is one run that counts its messages and questions
- **AND** `shown` holds the newest 20

#### Scenario: Segments in the API documents
- **WHEN** the committed OpenAPI document and the client types made from it are
  read
- **THEN** they hold `TurnSegmentDto`, its three kinds and `RunSegmentDto`
- **AND** the schema requires `segments` and `shown`

### Requirement: Fields of a run segment
A run SHALL give its `id`, the id of its first step; `before`, the cursor of the
steps route that pages it (see "Cursor of a run"); and its counts: `steps`,
`messages`, `questions`, and its tool calls by status.

#### Scenario: A run
- **GIVEN** a run of three calls
- **WHEN** it is read
- **THEN** it has its `id`, `before` and counts

### Requirement: Call counts by status
The tool calls of a run SHALL count as `completed`, `failed`, `cancelled`,
`interrupted`, and `running` for a call not done yet, a pending one included.

#### Scenario: A pending call
- **GIVEN** a run with a pending call
- **WHEN** it is counted
- **THEN** it counts as `running`

### Requirement: Call counted by its own step
A call SHALL count by its own step: a later call of the same ACP id is another
step, and the earlier one keeps its status.

#### Scenario: A reused call id
- **GIVEN** two calls with one ACP id
- **WHEN** the run is counted
- **THEN** each counts by its own status

### Requirement: Cursor of a run segment
`before` SHALL be the message or the question after the run, where the store
holds it.

#### Scenario: A run before a message
- **GIVEN** a run and then a stored message
- **WHEN** it is read
- **THEN** `before` is that message

#### Scenario: A leading run longer than a page
- **GIVEN** a leading run longer than a page of the steps route
- **WHEN** the client pages from its cursor and on from the first step of each
  page
- **THEN** it gets every step once, in order, to the first

### Requirement: Run with no cursor
`before` SHALL be null for the last run of the turn, and for a run before a
message that still streams: that message is the newest step of its lane
(`acp-runtime`, "End of a run"), so the store holds no step after the run, and
the route pages the run with no cursor.

#### Scenario: A streaming message
- **GIVEN** a run before a message that streams
- **WHEN** it is read
- **THEN** `before` is null
- **AND** once the message is stored, the run takes it

### Requirement: Times of a run
`started_at` SHALL be the time of the first stored event of the run, and
`ended_at` the time of its newest: its openers, its calls' updates, the reply of
a permission, the diagnosis of an error and the update of a compaction. The last
run of a running turn has no end (see "Open end of the last run").

#### Scenario: A completed call
- **GIVEN** a run, not the last of a running turn, whose call completes later
- **WHEN** it is read
- **THEN** `ended_at` is the time of the completion

### Requirement: Time of a run with no stored event
A run that no stored event reached yet SHALL take the time of the live event
that opened it.

#### Scenario: A live run
- **GIVEN** a run opened by a live event
- **WHEN** it is read
- **THEN** its time is that event's time

### Requirement: Open end of the last run
`ended_at` SHALL be null for the last run of a running turn.

#### Scenario: A running turn
- **GIVEN** a running turn
- **WHEN** it is read
- **THEN** its last run has no end and no cursor

### Requirement: Segments built as steps open
The fold SHALL build the segments of each lane as its steps open, so a header
built at each event copies them and counts nothing again.

#### Scenario: A header
- **WHEN** an event updates a turn header
- **THEN** the segments are copied, not counted again

### Requirement: Same segments cold and warm
A cold read and a warm hub SHALL give the same `segments` and the same `shown`
for the same events, also after later events (see "Turns that a hub keeps").

#### Scenario: Two paths
- **WHEN** one session is read cold and from a warm hub
- **THEN** the segments and `shown` are the same

### Requirement: Same turns cold and warm
A cold read and a warm hub SHALL choose the same turns for the same events, also
after later events (see "Turn whose whole does not fit" and "Turns of a
snapshot", and "Turns that a hub keeps").

#### Scenario: Two paths
- **WHEN** a long session is read on both
- **THEN** they hold the same turns

#### Scenario: Later events
- **GIVEN** a long session with later events
- **WHEN** it is read on both paths
- **THEN** they hold the same turns

### Requirement: Place of a step
Each step SHALL give `place`, a zero-based unsigned integer within its turn,
except a streamed message before its stored whole (see "Place of a streamed
message").

#### Scenario: A first step
- **WHEN** the first step of a turn opens
- **THEN** its `place` is 0

### Requirement: Counter of the places
All lanes SHALL share the counter of `place`. Each opener takes the next value.

#### Scenario: Two lanes
- **GIVEN** a step of the main lane and then one of a subagent
- **WHEN** they open
- **THEN** they take two consecutive values

### Requirement: Place kept by an update
Updates SHALL retain the `place` of a step.

#### Scenario: An update
- **GIVEN** a step with a `place`
- **WHEN** it is updated
- **THEN** the `place` stays

### Requirement: Same place on every path
Snapshots, updates and steps pages SHALL agree on `place`. Cold reads and warm
hubs agree, including steps outside the loaded window.

#### Scenario: Four paths
- **GIVEN** one step
- **WHEN** it is read in a snapshot, an update, a page and a cold read
- **THEN** it has one `place`

### Requirement: Place of a streamed message
A streamed message SHALL take its `place` at its stored whole, where a read of
the store counts it, and has none before.

#### Scenario: A replay
- **GIVEN** a streamed message
- **WHEN** its whole is stored and a replay runs
- **THEN** both give the same `place`

### Requirement: Step without a place
Hosts that omit the `place` field SHALL remain readable.

#### Scenario: An older host
- **GIVEN** a step with no `place`
- **WHEN** the client reads it
- **THEN** it reads with none

### Requirement: Order of steps in a console
Both consoles SHALL use `place` to order steps and select their run.

#### Scenario: A console
- **WHEN** a console draws the steps of a turn
- **THEN** it orders them by `place`

### Requirement: Command that the agent still writes
A step of a call of the kind `execute` SHALL have `writing_command` true when the
agent opens the call as `pending` with an input that has no command.

#### Scenario: A call with an empty input
- **WHEN** a command call opens as `pending` with the input `{}`
- **THEN** its step has `writing_command` true

#### Scenario: Another field before the command
- **GIVEN** a call with `writing_command` true
- **WHEN** an update brings an input with a `description` and no command
- **THEN** `writing_command` stays true

#### Scenario: An agent that sends no input
- **WHEN** a command call opens as `pending` with no input
- **THEN** its step has `writing_command` false

### Requirement: End of the writing of a command
`writing_command` SHALL become false when the command arrives, when the agent
gives the call another status than `pending`, or when the agent asks for a
permission for the call.

#### Scenario: The command arrives
- **GIVEN** a call with `writing_command` true
- **WHEN** an update brings its command
- **THEN** `writing_command` is false, and the subject is the command

#### Scenario: A call that fails before its command
- **GIVEN** a call with `writing_command` true
- **WHEN** the call ends as `failed`
- **THEN** `writing_command` is false
