# ACP runtime Specification

## Purpose

The daemon drives each agent over ACP version 1. The daemon owns a direct child
or connects to a relay in a detached multiplexer pane. The relay command and the
socket protocol follow `agent-relay`.

The wire follows the typed v1 schema of the Agent Client Protocol. An adapter
lets the protocol run over direct pipes and relay streams.

The daemon asks for no compaction. An agent compacts its own conversation near
the context limit and carries on (`agent-launch`, "No compaction request").

In scope:

- the child process and its lifecycle
- the protocol conversation
- the model and effort pins
- the events the runtime reports
- permission requests
- prompt delivery
- liveness
- the kill

Out of scope:

- the registry, discovery, and what a launch is made of (`agent-launch`)
- which model is pinned (`models-effort-and-pins`)
- what the session is briefed with (`prompts-and-simplified-technical-english`)
- the console a person reads and types into (`sessions-terminals-and-logs`)
- the sweep that retires a row whose agent is gone
  (`scheduler-attention-and-watchdogs`)
- the optional advisory diagnosis a `session.error` may later carry beside it,
  which reads what "Exhausted prompt" already decided and never changes it
  (`advisory-failure-diagnosis`)

Known gaps:

- An agent on another protocol version (see "Refusal of another protocol
  version") is refused only at discovery, not at launch: discovery rejects it
  (`agent-launch`), and no pin can name a model of a rejected agent
  (`models-effort-and-pins`), so no test launches one.
- Discovery rejects an agent with no model option the same way, so the fallback
  of "Launch pin that does not land" for a missing option is proven only by the
  refused pin, which takes the same path.

## Requirements

### Requirement: One handling for every seat
Every seat SHALL use the same event ingestion, console, permission handling and
usage accounting.

#### Scenario: An orchestrator and a column agent
- **GIVEN** an orchestrator seat and a column agent's seat
- **WHEN** each runs on the registry agent
- **THEN** both run over the same event ingestion, console, permission handling
  and usage accounting

### Requirement: Owner of a direct process group
The daemon SHALL own the process group of a direct agent child.

#### Scenario: A direct child
- **GIVEN** an agent that runs as a direct child
- **WHEN** its session is killed
- **THEN** the daemon kills the process group of the child

### Requirement: Owner of a multiplexer process group
The relay SHALL own the process group of an agent in a multiplexer pane.

#### Scenario: An agent behind a relay
- **GIVEN** an agent that runs behind a relay in a detached pane
- **WHEN** its process group is stopped
- **THEN** the relay, which owns that group, stops it

### Requirement: Compaction capability for storage alone
The daemon SHALL advertise `session.compaction` only to store what the agent
reports of it for the trajectory (see "Session state capabilities").

#### Scenario: A compaction report
- **GIVEN** an agent that reports a compaction of its conversation
- **WHEN** the report arrives
- **THEN** the daemon stores it for the trajectory

### Requirement: No wait for a compaction
The daemon SHALL wait on no compaction.

#### Scenario: An agent that compacts
- **GIVEN** an agent that compacts its conversation
- **WHEN** the daemon drives the session
- **THEN** the daemon waits on no compaction

### Requirement: Agent messages read as sent
Both messages an agent sends SHALL be read as the JSON the agent sent, and not
as the typed values of the protocol schema. This keeps an update kind added to
the protocol from failing a live session.

#### Scenario: An update of a new kind
- **GIVEN** a live session
- **WHEN** the agent sends a session update of an unknown kind
- **THEN** the session keeps running

### Requirement: Tool call stored as the agent wrote it
A tool call SHALL be stored as the agent wrote it, so whatever an adapter
attaches to one reaches the console.

#### Scenario: A call with an attachment of an adapter
- **GIVEN** an adapter that attaches its own data to a tool call
- **WHEN** the call is stored
- **THEN** the data reaches the console

### Requirement: Close of a catalog session
Discovery SHALL close each catalog session when the agent advertises
`session/close`.

#### Scenario: A probe of an agent with session close
- **GIVEN** an `opencode-v2` agent that advertises `session/close`
- **WHEN** discovery probes it
- **THEN** discovery closes the session that `session/new` returned

### Requirement: Delete of an OpenCode catalog session
For OpenCode, discovery SHALL then run the program of the registry entry as
`session delete <session id>`, once. It uses the probe's launch environment and
a discovery timeout, on the id that the probe's `session/new` returned, after
the probe ends whether it accepted the agent or rejected its catalog. OpenCode
is the shipped registry ids `opencode` and `opencode-v2`, and the legacy
`opencode-acp` a configured agent may still carry.

#### Scenario: A probe of the shipped id
- **GIVEN** the agent `opencode`, which advertises `session/close`
- **WHEN** discovery probes it
- **THEN** discovery closes and deletes the session id that `session/new`
  returned, once

#### Scenario: A probe of the legacy id
- **GIVEN** a configured agent `opencode-acp`
- **WHEN** discovery probes it
- **THEN** the session is deleted the same way

#### Scenario: A probe of OpenCode 2
- **GIVEN** the agent `opencode-v2`, which advertises `session/close`
- **WHEN** discovery probes it
- **THEN** discovery closes the session and then deletes it

#### Scenario: A rejected catalog
- **GIVEN** an OpenCode catalog with no model option
- **WHEN** discovery rejects it
- **THEN** the session that `session/new` returned is still deleted

#### Scenario: Another agent
- **GIVEN** an agent that is not OpenCode
- **WHEN** discovery probes it
- **THEN** no session delete runs

### Requirement: Failed close or delete of a catalog session
A failed close or delete of a catalog session SHALL be logged as a warning.

#### Scenario: A failed delete
- **WHEN** the delete of a catalog session fails
- **THEN** a warning is logged

### Requirement: Agent kept after a failed close or delete
A failed close or delete of a catalog session SHALL NOT reject the agent or
discard its catalog.

#### Scenario: A failed delete
- **WHEN** the delete of a catalog session fails
- **THEN** the agent is not rejected and keeps its catalog

### Requirement: Catalog read from the store
A catalog read from the store, rather than from a fresh `session/new`, SHALL
open no session, so it leaves nothing to delete.

#### Scenario: A cached catalog
- **GIVEN** a catalog read at an earlier probe of the same agent version
- **WHEN** a later probe runs
- **THEN** it opens no session and runs no deletion

### Requirement: Agent at the selected place
The agent SHALL run at the place selected under "Selection of the session
place".

#### Scenario: A selected place
- **GIVEN** a launch that selects tmux
- **WHEN** the agent starts
- **THEN** it runs in the selected place

### Requirement: Direct child process
A direct child SHALL run the registry command the launch names (`agent-launch`),
with the launch's environment, in the seat's working directory, on piped stdio,
as the leader of a process group of its own.

#### Scenario: A column agent on stdio
- **GIVEN** a launch of a column agent with no multiplexer
- **WHEN** the daemon starts it
- **THEN** the agent runs the registry command in the seat's working directory
  on piped stdio
- **AND** it leads a process group of its own

#### Scenario: A review column agent
- **GIVEN** the agent of the review column
- **WHEN** it launches
- **THEN** it runs the same way in the task's one worktree

### Requirement: One agent for each seat
A launch for a session that already has an agent here SHALL kill that agent
first (see "Kill of the process group"), and start once it is reaped: one seat,
one agent.

#### Scenario: A relaunch over a running agent
- **GIVEN** a session with a running agent
- **WHEN** a launch for the session starts
- **THEN** the old agent is killed
- **AND** the new one starts once the old one is reaped

### Requirement: Launch after a kill that is not reaped
A launch after a kill of the session's agent that has not been reaped yet SHALL
wait for that reap the same way.

#### Scenario: A relaunch after a kill
- **GIVEN** a killed agent that is not reaped yet
- **WHEN** a launch for its session starts
- **THEN** the launch resumes once the killed agent and its writer are gone

### Requirement: ACP version 1
The runtime SHALL speak ACP version 1.

#### Scenario: A handshake
- **WHEN** the runtime starts a conversation with an agent
- **THEN** it speaks ACP version 1

### Requirement: Refusal of another protocol version
The runtime SHALL send `initialize` and refuse an agent that negotiates any
other version (see Known gaps).

#### Scenario: An agent on another version
- **GIVEN** an agent that answers `initialize` with another protocol version
- **WHEN** the runtime reads the answer
- **THEN** it refuses the agent

### Requirement: Open of the agent session
For a session that is not a resume, the runtime SHALL then open the session with
`session/new`.

#### Scenario: A spawn
- **WHEN** a new session opens
- **THEN** the runtime sends `session/new`

### Requirement: Open of a resumed agent session
For a resume the runtime SHALL open with `session/resume` where the agent
advertises it, and with `session/load` where the agent only advertises loading.

#### Scenario: Resume advertised
- **WHEN** a session resumes on an agent with `session/resume`
- **THEN** the runtime sends `session/resume`

#### Scenario: Loading only
- **WHEN** the agent only advertises loading
- **THEN** the runtime sends `session/load`

### Requirement: MCP servers on each open
The runtime SHALL pass the MCP servers of the launch file every time it opens a
session.

#### Scenario: An orchestrator seat
- **WHEN** the runtime opens the orchestrator's session
- **THEN** `session/new` has the `ariadne` MCP server

### Requirement: Kept options and modes
The runtime SHALL keep the configuration options and the ACP session modes that
the answer to the open carries, for the pins (see "Model option") and the plan
mode (see "Order of the plan mode call").

#### Scenario: Modes in the answer
- **GIVEN** an agent whose `session/new` answer carries session modes
- **WHEN** the runtime sets the plan mode
- **THEN** it uses the modes of that answer

### Requirement: Model of a gateway session from its environment
A session on a model of an AI gateway SHALL take its model from its environment
(`ai-gateways`, "Environment of a gateway session").

#### Scenario: A gateway model
- **WHEN** a session on a gateway model launches
- **THEN** the environment names the model

### Requirement: No options on a gateway model
A session on a model of an AI gateway SHALL get neither the model option nor the
effort option (`ai-gateways`, "No model option on a gateway session").

#### Scenario: A gateway model
- **WHEN** a session on a gateway model launches
- **THEN** the runtime sets no model or effort option

### Requirement: Model option
For a session not on a gateway model, the model SHALL be set through
`session/set_config_option` on the option of category `model`, or, where no
option has that category, on the option whose id or name is `model`.

#### Scenario: An option with no category
- **GIVEN** an agent whose model option has the id `model` and no category
- **WHEN** a session with a model pin launches
- **THEN** the runtime sets the model on that option

### Requirement: Effort option
For a session not on a gateway model, the effort SHALL be set through
`session/set_config_option`, on category `thought_level` with `effort`,
`reasoning` and `thought_level` as the id-or-name fallback, and only when the
launch or a same-agent switch carries one.

#### Scenario: A launch with an effort
- **GIVEN** a launch that carries an effort and an agent with a `reasoning`
  option
- **WHEN** the launch sets the pins
- **THEN** the runtime sets the effort on that option

#### Scenario: A launch with no effort
- **GIVEN** a launch that carries no effort
- **WHEN** it sets the pins
- **THEN** no effort option is set

### Requirement: Value of a pin read back
The value the agent answers with SHALL be read back.

#### Scenario: An answer with a value
- **WHEN** the agent answers a `session/set_config_option`
- **THEN** the runtime reads the value of the answer

### Requirement: Model pin without the context hint
A model pin settled on the same id without its trailing context hint SHALL count
as landed, if the option no longer offers the hinted id. An example is
`claude-fable-5-1` for `claude-fable-5-1[1m]`: Claude's agent lists the model
that way on a resumed conversation.

#### Scenario: A resumed Claude session
- **GIVEN** a model pin with a context hint and an option that offers only the
  bare id
- **WHEN** the pin settles on the bare id
- **THEN** the pin has landed

### Requirement: Launch pin that does not land
A launch pin that does not land SHALL NOT stop the launch, except for an
explainer (see "Explainer pin that does not land"): the session runs on whatever
the agent runs, its own default or what the resumed conversation ran on. A pin
does not land where there is no matching option, a refused or failed call, or
another value settled on.

#### Scenario: A refused model pin
- **GIVEN** an agent that refuses the model pin
- **WHEN** the session launches
- **THEN** it runs on the agent's own model

### Requirement: Pin fallback event
When a launch pin does not land, a `session.pin_fallback` event SHALL name the
pin, the value the agent runs instead and the reason.

#### Scenario: A fallback
- **GIVEN** a launch pin that does not land
- **WHEN** the launch goes on
- **THEN** a `session.pin_fallback` event names the pin, the value in use and
  the reason

### Requirement: Pin kept after a fallback
The row SHALL keep a launch pin that did not land, so the next launch asks for
it again.

#### Scenario: The next launch
- **GIVEN** a session whose model pin did not land
- **WHEN** it launches again
- **THEN** the launch asks for the same pin

### Requirement: Bare id beside the hinted id
Where the hinted id is still offered beside the bare one, a pin of the hinted id
settled on the bare one SHALL fall back the same way, because the bare one is a
smaller context window.

#### Scenario: Both ids offered
- **GIVEN** an option that offers `claude-fable-5-1` and `claude-fable-5-1[1m]`
- **WHEN** a pin of the hinted id settles on the bare id
- **THEN** the pin falls back with a `session.pin_fallback` event

### Requirement: Explainer pin that does not land
For an explainer, a launch pin that does not land SHALL end its launch with the
reason, before the first prompt (`explanations`, "Pick that the agent does not
take").

#### Scenario: A refused explainer pick
- **GIVEN** an explainer whose agent does not take the pick
- **WHEN** the explainer starts
- **THEN** the launch ends with the reason before the first prompt

### Requirement: Option call of a same-agent switch
A same-agent switch SHALL also call `session/set_config_option` on the live
conversation, after its running turn and before queued prompts.

#### Scenario: A switch between turns
- **GIVEN** a live session between turns
- **WHEN** the user switches its model on the same agent
- **THEN** the row and the conversation stay, with the option set on the live
  conversation

#### Scenario: A switch during a turn
- **GIVEN** a session with a running turn and queued input
- **WHEN** a same-agent switch happens
- **THEN** the option call goes out after the turn and before the queued input

### Requirement: Failed switch pin
A switch pin MUST land: a refused option fails a switch between turns with the
agent's reason.

#### Scenario: A refused switch option
- **GIVEN** a session between turns
- **WHEN** the agent refuses the option of a same-agent switch
- **THEN** the switch fails with the agent's reason

### Requirement: Old pin after a refused switch
The session SHALL keep its old pin where a refused option fails a switch.

#### Scenario: The pin after a refused switch
- **GIVEN** a same-agent switch whose option the agent refuses
- **WHEN** the switch fails
- **THEN** the session keeps its old pin

### Requirement: Text of a runtime prompt
A prompt the runtime sends SHALL be its own text.

#### Scenario: A later prompt
- **GIVEN** a session that has had its first prompt of this launch, with no
  model switch or cancelled turn since
- **WHEN** a prompt goes out
- **THEN** the agent gets the text of the prompt alone

### Requirement: System prompt on the session open
For an agent that advertises `systemPrompt`, `session/new`, `session/resume` and
`session/load` SHALL carry the system prompt.

#### Scenario: An agent with `systemPrompt`
- **WHEN** a session opens
- **THEN** the open request holds the system prompt

### Requirement: No system prompt in a prompt
For an agent that advertises `systemPrompt`, no prompt SHALL carry the system
prompt.

#### Scenario: A first prompt
- **GIVEN** an agent with `systemPrompt`
- **WHEN** the first prompt goes out
- **THEN** it holds no system prompt

### Requirement: System prompt ahead of a prompt
For each agent that does not advertise `systemPrompt`, the first prompt of a
launch and the first after a model switch SHALL carry the system prompt and a
blank line ahead of that text, unless it is a command (see "Command sent
alone"), so a resumed or loaded session gets it again
(`prompts-and-simplified-technical-english`, "System prompt on a relaunch").

#### Scenario: The first turn and a switch
- **GIVEN** an agent that takes no system prompt
- **WHEN** its first prompt, or the first after a model switch, goes out
- **THEN** the seat brief comes ahead of the text

#### Scenario: A resume before the first prompt
- **GIVEN** a session of an agent that takes no system prompt, resumed before
  its first prompt
- **WHEN** its first prompt goes out
- **THEN** it still gets and records the brief

#### Scenario: A restart after a failed resume
- **GIVEN** a resume that failed, of an agent that takes no system prompt
- **WHEN** the session starts again
- **THEN** the agent gets the seat brief again

### Requirement: Command sent alone
A command SHALL never carry the system prompt: where text from any source starts
with `/` and its first word, without `/`, equals the `name` of a command the
agent last offered, the runtime sends the text alone.

#### Scenario: An offered command
- **GIVEN** an agent that offers the command `compact`
- **WHEN** the text `/compact` is sent
- **THEN** the agent gets the text alone

### Requirement: Brief after a command
For an agent without `systemPrompt`, the system prompt SHALL wait for the next
turn when a command goes out alone.

#### Scenario: A resume and then a command alone
- **GIVEN** a resumed session of an agent that takes no system prompt, whose
  first prompt is an offered command
- **WHEN** the next turn starts
- **THEN** that turn carries the brief

### Requirement: First prompt of a launch
The first prompt of a launch SHALL be the one its launch file carries, if any.

#### Scenario: A launch with a briefing
- **GIVEN** a launch file with a prompt
- **WHEN** the agent is up
- **THEN** that prompt is the first prompt of the launch

### Requirement: Fields of a submitted prompt
`user_prompt_submit` SHALL carry the whole prompt as sent as `prompt`, the text
alone as `text`, the whole prompt as its ACP content blocks in `content` (see
"Content blocks of a run"), a new `item_id`, and a `source`.

#### Scenario: Typed console input
- **WHEN** the user sends console input
- **THEN** `user_prompt_submit` carries the typed text and its source

### Requirement: Source of a submitted prompt
The `source` of `user_prompt_submit` SHALL be `console` for console input
(`sessions-terminals-and-logs`) and `daemon` for everything the daemon itself
says.

#### Scenario: A daemon nudge
- **WHEN** the daemon sends a resume nudge
- **THEN** its `user_prompt_submit` has the source `daemon`

### Requirement: Kind of a lifecycle prompt
A daemon prompt that is a lifecycle kind, such as a resume nudge, SHALL also
carry its `prompt_kind` (`agent_resume`, `orchestrator_resume`); the others
carry none.

#### Scenario: An orchestrator resume
- **WHEN** the daemon sends the orchestrator's resume
- **THEN** the prompt carries `prompt_kind` `orchestrator_resume`

#### Scenario: Console input
- **WHEN** the user types a prompt
- **THEN** it carries no `prompt_kind`

### Requirement: Resume after a same-agent switch
A same-agent switch SHALL send the seat's resume, with its `prompt_kind`, to an
agent with no turn running or owed, except an inactive column or a request's
session: the orchestrator's resume, or the resume of the current column.

#### Scenario: An idle agent
- **GIVEN** an idle agent with no turn owed, not of an inactive column or a
  request's session
- **WHEN** the user switches it on the same agent
- **THEN** it is told to go on with the seat's resume

### Requirement: Inactive column after a switch
An inactive column SHALL stay idle after a same-agent switch.

#### Scenario: A switch of an inactive column
- **GIVEN** the agent of an inactive column
- **WHEN** the user switches it on the same agent
- **THEN** it gets no resume and stays idle

### Requirement: Running turn after a switch
A turn that runs SHALL go on by itself after a same-agent switch.

#### Scenario: A switch during a turn
- **GIVEN** a session with a running turn
- **WHEN** the user switches it on the same agent
- **THEN** the turn goes on with no resume prompt

### Requirement: Request session after a switch
A request's session SHALL wait for its next news after a same-agent switch.

#### Scenario: A switch of a request session
- **GIVEN** an idle session of a request
- **WHEN** the user switches it on the same agent
- **THEN** it waits for the next news of the request

### Requirement: First daemon prompt left out of a handoff
The handoff of a model switch (`prompts-and-simplified-technical-english`,
"Handoff of a switched session", "Events left out of the handoff") SHALL leave
out the session's first daemon prompt, which the new session reads in full in
its own briefing, unless that prompt holds the handoff of an earlier switch, as
the first prompt of a switched session does: that prompt stays whole, past the
daemon prompt fold.

#### Scenario: A first switch
- **WHEN** a session switches its model
- **THEN** the handoff has no first daemon prompt

#### Scenario: A second switch
- **GIVEN** a switched session
- **WHEN** it switches again
- **THEN** its first prompt stays whole in the handoff

### Requirement: Resume prompts left out of a handoff
The handoff of a model switch SHALL leave out every prompt whose `prompt_kind`
is `agent_resume` or `orchestrator_resume`, and never find it by its text.

#### Scenario: A resume nudge
- **GIVEN** a transcript with a prompt of kind `agent_resume`
- **WHEN** the handoff is made
- **THEN** the prompt is left out by its kind

### Requirement: Earlier errors left out of a handoff
The handoff of a model switch SHALL leave out every `session.error` but the
last.

#### Scenario: Two errors
- **GIVEN** a session with two `session.error` events
- **WHEN** the handoff is made
- **THEN** only the last error stays

### Requirement: Last error cut in a handoff
The handoff SHALL cut the last `session.error` to its first line.

#### Scenario: An error of many lines
- **GIVEN** a last error with three lines
- **WHEN** the handoff is made
- **THEN** it holds the first line alone

### Requirement: Agent events on the ingestion path
What the agent does SHALL become agent events on the ingestion path
(`http-api-event-stream-and-usage`):

```
session_start, with the agent's own session id
user_prompt_submit
tool calls, as pre_tool_use, tool_call_update, post_tool_use and
  tool_call_abandoned (see "Merge of tool call updates")
plan, with the entries of each ACP plan update
the turn's text (see "Runs of a turn's text")
stop, with the stop reason
permission_request and permission.replied
session.error
session_end
```

#### Scenario: A column agent end to end
- **GIVEN** a column agent on the registry agent
- **WHEN** it runs a turn
- **THEN** its events are in the store

### Requirement: Launch id on each event
Every event SHALL carry the launch id (`agent-launch`).

#### Scenario: An event of a launch
- **WHEN** the runtime reports an event
- **THEN** the event carries the launch id

### Requirement: Agent session id on the row
The agent's session id SHALL be recorded on the row.

#### Scenario: A new session
- **WHEN** the agent opens a session
- **THEN** its session id is captured on the row

### Requirement: Usage on the stop event
The `stop` event SHALL carry `ariadne_usage` with the launch id as its source:
the launch's totals read from the agent's own transcript, a Codex rollout or a
Claude Code transcript (`http-api-event-stream-and-usage`, "Usage from the
transcript"), or else from the prompt responses (see "Usage from the prompt
responses").

#### Scenario: A Codex session
- **GIVEN** a Codex session with a rollout
- **WHEN** a turn ends
- **THEN** the stored total is the one of the rollout and not of the prompt
  response

#### Scenario: Two launches of one session
- **GIVEN** two launches of one Codex session
- **WHEN** both report their usage
- **THEN** the figures add up

### Requirement: Transcript reads during a turn
While a turn runs, the runtime SHALL read the transcript again at each
transcript poll interval and write the totals to the store, so a long turn's
figure moves.

#### Scenario: A running turn
- **GIVEN** a running turn whose transcript grows
- **WHEN** the poll interval passes
- **THEN** the figure moves before the `stop`

### Requirement: Usage from the prompt responses
Where no transcript is found by the end of a turn, or it holds nothing of the
launch while the responses do, the launch SHALL use the prompt responses
instead.

#### Scenario: A session without a transcript
- **GIVEN** a session with no transcript
- **WHEN** a turn ends
- **THEN** it keeps the figure of its prompt response

### Requirement: Reading of the usage of a prompt response
Where a launch uses the prompt responses, the runtime SHALL take quota totals
before standard usage, read them as what that turn spent, and add them to the
launch's earlier turns.

#### Scenario: Both usage reports
- **GIVEN** a prompt response with quota totals and standard usage, and no
  transcript
- **WHEN** the turn ends
- **THEN** the quota totals count

#### Scenario: Turns of one launch
- **GIVEN** two turns with standard usage and no transcript
- **WHEN** both end
- **THEN** the launch's totals add them up

#### Scenario: Cache figures
- **GIVEN** a response with cache writes and cache reads, and no transcript
- **WHEN** the usage is read
- **THEN** cache writes are in input
- **AND** only cache reads are cached input

#### Scenario: A resumed launch
- **GIVEN** a resumed session with no transcript
- **WHEN** its turn ends
- **THEN** a new launch total is added

#### Scenario: An absent report
- **GIVEN** a prompt response with no usage, and no transcript
- **WHEN** the turn ends
- **THEN** the totals stay zero
- **AND** the `stop` is recorded

### Requirement: One usage source for a launch
A launch SHALL never report both the transcript totals and the prompt response
totals.

#### Scenario: A launch with a transcript
- **GIVEN** a launch with a transcript and prompt responses with usage
- **WHEN** a turn ends
- **THEN** the launch reports the transcript totals alone

### Requirement: Model figures in the usage report
The usage report SHALL also have the tokens and the price of each model, and the
last cost that the agent reported in the turn
(`http-api-event-stream-and-usage`, "Models and cost of a stop report").

#### Scenario: A turn with a reported cost
- **GIVEN** an agent that reports a cost in a turn
- **WHEN** the turn ends
- **THEN** the report has the tokens and price of each model and that cost

### Requirement: Window figures of a usage update
A `usage_update` SHALL keep its latest `used` and `size` on the session while
the turn runs.

#### Scenario: A context update
- **GIVEN** a running turn
- **WHEN** a `usage_update` arrives
- **THEN** the session's window has the new `used` and `size` before the turn
  ends

### Requirement: Cost of a usage update in the display state
The `cost` of a `usage_update` SHALL go to the display state (see "Display state
of a session").

#### Scenario: A cost update
- **WHEN** a `usage_update` carries a `cost`
- **THEN** the display state has that cost

### Requirement: USD cost of a usage update
A `cost` in USD SHALL also go to the store at once, as the cost of the launch
(`http-api-event-stream-and-usage`, "Reported cost").

#### Scenario: A Claude cost
- **GIVEN** a running turn of Claude
- **WHEN** a `usage_update` reports a cost in USD
- **THEN** it is the cost of the launch, during the turn and after its `stop`

### Requirement: Latest command list
An `available_commands_update` SHALL keep the agent's latest complete command
list while it runs, including between turns and through every `session/load`
replay.

#### Scenario: A list between turns
- **GIVEN** a session between turns
- **WHEN** the agent sends an `available_commands_update`
- **THEN** the runtime keeps that list

### Requirement: Live command list
An `available_commands_update` SHALL go live to the trajectory alone
(`trajectory`) as `available_commands_update` with `{session_id,
available_commands}`; each command is the ACP JSON the agent sent.

#### Scenario: A trajectory follower
- **GIVEN** an open trajectory stream
- **WHEN** the agent sends its command list
- **THEN** the stream gets the list with each command as sent

### Requirement: Command list not stored
An `available_commands_update` SHALL never be stored.

#### Scenario: A stored event list
- **WHEN** the agent sends its command list
- **THEN** no event of it is stored

### Requirement: Replacement of the command list
A later command list, including an empty one, SHALL replace the earlier list.

#### Scenario: A later list
- **GIVEN** a session with a command list
- **WHEN** the agent sends an empty list
- **THEN** the empty list replaces the earlier one

### Requirement: Command list at the agent end
The command list SHALL be dropped when the agent ends.

#### Scenario: An ended agent
- **GIVEN** a session with a command list
- **WHEN** its agent ends
- **THEN** the list is dropped

### Requirement: Runs of a turn's text
A turn's text SHALL be stored run by run, where the agent wrote it.

#### Scenario: Text around a plan and a tool call
- **GIVEN** a turn with text, a plan and a tool call
- **WHEN** the turn ends
- **THEN** each run of text is stored before what ended it

### Requirement: End of a run
A run SHALL be the chunks of one kind in a row, and of one message where the
chunks carry an ACP `messageId`. It ends at a chunk of the other kind, a chunk
that names another `messageId` than the run's, a plan, a tool call or its
update, a permission request, or the end of the turn.

#### Scenario: Two named messages
- **GIVEN** two chunk messages with two `messageId` values in a row
- **WHEN** the runtime stores them
- **THEN** each message is stored on its own

### Requirement: Stored event of a run
A run SHALL be stored when it ends, once, whole, as `agent_thought` or
`agent_message` `{session_id, item_id, message_id, content, text}`, before
whatever ended it.

#### Scenario: A run before a tool call
- **GIVEN** a run of message chunks and then a tool call
- **WHEN** the call arrives
- **THEN** one `agent_message` is stored before the call

### Requirement: Content blocks of a run
`content` SHALL hold each ACP content block of the run, in order: one block for
each chunk, as the agent sent it, an empty text included.

#### Scenario: Blocks in order
- **GIVEN** a message of three chunks
- **WHEN** it is stored
- **THEN** `content` holds the three blocks in order

### Requirement: Run of empty chunks
A run of empty chunks SHALL be stored too.

#### Scenario: Empty chunks
- **GIVEN** a run whose chunks have empty text
- **WHEN** the run ends
- **THEN** it is stored

### Requirement: Text of a run
`text` SHALL be the run's text alone.

#### Scenario: A run with other blocks
- **GIVEN** a run with text and an image block
- **WHEN** it is stored
- **THEN** `text` holds the text alone

### Requirement: Message id of a run
`message_id` SHALL be the run's `messageId`, and is absent where the agent sent
none.

#### Scenario: A message with an id
- **GIVEN** chunks that carry `messageId` `m1`
- **WHEN** the run is stored
- **THEN** it carries `message_id` `m1`

#### Scenario: A message with no id
- **GIVEN** chunks with no `messageId`
- **WHEN** the run is stored
- **THEN** it has no `message_id`

### Requirement: Oversized content block
A content block larger than 1 MB SHALL be stored as a placeholder `{type,
mime_type, size, omitted: true}`. Its size is the bytes of its data, its text or
its embedded resource, else of the block as compact JSON.

#### Scenario: A block over 1 MB
- **GIVEN** a chunk with a content block over 1 MB
- **WHEN** the run is stored
- **THEN** the block is a placeholder with its size

### Requirement: Replayed user message run
A replayed `user_message_chunk` run SHALL be stored the same way, as
`user_prompt_submit`.

#### Scenario: A replayed prompt
- **GIVEN** a session load that replays user message chunks
- **WHEN** the run ends
- **THEN** it is stored as `user_prompt_submit`

### Requirement: Text around a tool call
A turn that speaks around a tool call SHALL store its text before the call and
its text after it as two events.

#### Scenario: Text on both sides
- **GIVEN** a turn with text, a tool call and more text
- **WHEN** the turn ends
- **THEN** the two texts are two events

### Requirement: Last run before the stop
The last run of a turn SHALL come before `stop`.

#### Scenario: The end of a turn
- **GIVEN** a turn that ends with text
- **WHEN** the turn ends
- **THEN** the run is stored before the `stop`

### Requirement: Last run of a failed turn
A turn that fails SHALL store its last run before the error.

#### Scenario: An agent that dies mid-turn
- **GIVEN** an agent that dies while it writes text
- **WHEN** the turn fails
- **THEN** the run it was writing is stored before the error

### Requirement: Text between turns
Text that arrives between turns SHALL NOT be stored.

#### Scenario: A chunk with no turn
- **GIVEN** a session with no running turn
- **WHEN** a message chunk arrives
- **THEN** no event is stored

### Requirement: Live chunks of a run
While the turn runs, each chunk SHALL go live to the session's trajectory alone
(`trajectory`), as `agent_message_chunk` and `agent_thought_chunk`, each
`{session_id, item_id, text}`, with the `item_id` that the run's stored whole
carries.

#### Scenario: A streamed run
- **GIVEN** an open trajectory stream
- **WHEN** a run streams and then ends
- **THEN** each live chunk has the `item_id` of the stored whole

#### Scenario: Appends to one step
- **GIVEN** an open trajectory stream
- **WHEN** message chunks arrive before the turn ends
- **THEN** they are appends to the step that the first chunk opened

### Requirement: Item id of a run on a relay
On a relay (see "Retained frames"), the `item_id` SHALL come from the launch and
the output frame of the run's first chunk, so a reconnect that replays the frame
stores the whole under the id its live chunks carried.

#### Scenario: A reconnect during a run
- **GIVEN** a run that streams through a relay
- **WHEN** the daemon reconnects and replays its frame
- **THEN** the stored whole has the id of the live chunks

### Requirement: Item id of a run of a direct child
The runs of a direct child SHALL take a new id.

#### Scenario: A run of a direct child
- **GIVEN** a direct child
- **WHEN** it writes a run
- **THEN** the run takes a new `item_id`

### Requirement: Item id of a submitted prompt
The `item_id` of a `user_prompt_submit` SHALL be its turn's id, which a
reconnect keeps.

#### Scenario: A reconnect during a turn
- **GIVEN** a turn whose prompt is submitted
- **WHEN** the daemon reconnects
- **THEN** the prompt keeps the `item_id` of the turn

### Requirement: Chunks not stored
No chunk SHALL be stored.

#### Scenario: A stored turn
- **GIVEN** a turn whose text came in chunks
- **WHEN** the turn ends
- **THEN** no chunk is in the store

### Requirement: No chunk on the events routes
No chunk SHALL reach `/v1/events` or `/v1/events/stream`.

#### Scenario: The domain stream
- **GIVEN** a client of `/v1/events/stream`
- **WHEN** a turn streams text
- **THEN** neither the listing nor the stream carries a chunk

### Requirement: Every chunk on an open trajectory stream
A trajectory stream open before the turn starts SHALL receive every chunk of it
unless it falls behind the live buffer.

#### Scenario: A stream that keeps up
- **GIVEN** a trajectory stream open before the turn
- **WHEN** the turn streams
- **THEN** it receives every chunk

### Requirement: Trajectory stream behind the live buffer
A trajectory stream that falls behind the live buffer SHALL get a `resync`,
which is the end of the stream (`http-api-event-stream-and-usage`).

#### Scenario: A lagged client
- **GIVEN** a trajectory client that falls behind the live buffer
- **WHEN** the buffer overruns
- **THEN** it gets a `resync`
- **AND** the stream ends

### Requirement: Order of a chunk and its stored whole
Each chunk a trajectory stream receives SHALL come below the stored whole that
follows it: a stored event never goes out while a chunk sent before its commit
is still waiting on the live channel.

#### Scenario: A chunk that waits
- **GIVEN** a chunk that waits on the live channel
- **WHEN** a later event commits
- **THEN** the chunk goes out below that commit

### Requirement: Merge of tool call updates
Tool call updates SHALL be merged per `toolCallId`: every field an update sets
replaces the one on record, `content` included, except the terminal keys of
`_meta`.

#### Scenario: An update that sets content
- **GIVEN** a call with content on record
- **WHEN** an update sets `content`
- **THEN** the new content replaces the old

### Requirement: Terminal keys of a tool call
`terminal_info` and `terminal_exit` SHALL stay until an update sets them again.

#### Scenario: An update with no terminal keys
- **GIVEN** a call with `terminal_info` on record
- **WHEN** an update sets only its status
- **THEN** `terminal_info` stays

### Requirement: Terminal output of a tool call
The `data` of each `terminal_output` and `terminal_output_delta` SHALL join the
output on record, under `_meta.terminal_output`.

#### Scenario: Output across updates
- **GIVEN** a call with terminal output on record
- **WHEN** an update carries `terminal_output_delta`
- **THEN** its data joins the output

### Requirement: Limit of a terminal output
The terminal output on record SHALL keep its last megabyte.

#### Scenario: Two megabytes
- **WHEN** a command prints two megabytes
- **THEN** the record keeps the last megabyte

### Requirement: Cut mark of a terminal output
`truncated` of the terminal output on record SHALL say that some was cut.

#### Scenario: A cut output
- **WHEN** the output goes past the limit
- **THEN** `truncated` is true

### Requirement: Limit of the output that a call opens with
The last-megabyte limit SHALL hold for the output a call opens with.

#### Scenario: A large first output
- **WHEN** a call opens with two megabytes of output
- **THEN** the last megabyte is kept

### Requirement: Call as it opened
`pre_tool_use` SHALL carry the call as it opened, including its input.

#### Scenario: A new call
- **WHEN** a tool call opens with an input
- **THEN** `pre_tool_use` has the call and that input

### Requirement: Stored progress of a running call
The daemon SHALL store a non-terminal update of a running call as
`tool_call_update` `{session_id, tool_call_id, acp}`, with the call merged so
far, when the tool progress interval (5 seconds) has passed since the store took
the call's last stored event: its `pre_tool_use` or its last stored
`tool_call_update`.

#### Scenario: A long call
- **GIVEN** a running call whose last stored event is over 5 seconds old
- **WHEN** an update arrives
- **THEN** it is stored as `tool_call_update`

### Requirement: Start of the progress interval
The progress interval SHALL start when the write ends, not when it begins, so a
slow write cannot let two updates into one interval.

#### Scenario: A slow write
- **GIVEN** a stored update whose write takes long
- **WHEN** the next update arrives
- **THEN** the interval counts from the end of that write

### Requirement: Stored progress in the events listing
`GET /v1/events` SHALL list a stored `tool_call_update`.

#### Scenario: A listing
- **WHEN** the events are listed
- **THEN** the stored updates are there

### Requirement: Stored progress in the trajectory
The trajectory SHALL read a stored `tool_call_update` from the store.

#### Scenario: A new open
- **WHEN** the trajectory is opened
- **THEN** it shows the stored progress

### Requirement: Progress inside the interval
An update inside the progress interval SHALL go live to the trajectory alone, in
the same shape.

#### Scenario: Two fast updates
- **WHEN** a second update comes inside the interval
- **THEN** the trajectory gets it live

### Requirement: Progress inside the interval not stored
An update inside the progress interval SHALL NOT be stored.

#### Scenario: Two fast updates
- **WHEN** a second update comes inside the interval
- **THEN** the store holds no event of it

### Requirement: Live send of a refused progress
An update the store refuses SHALL also go live.

#### Scenario: A refused write
- **GIVEN** an open trajectory stream
- **WHEN** the store refuses an update
- **THEN** the update reaches the stream

### Requirement: Retry of a refused progress
The next update after a refused one SHALL try the store again.

#### Scenario: The update after a refusal
- **GIVEN** an update that the store refused
- **WHEN** the next update arrives
- **THEN** the daemon tries to store it

### Requirement: One stored update for each interval
A call SHALL store at most one update in each interval, and a call that ends
within its first interval stores none.

#### Scenario: A short call
- **GIVEN** a call that ends within 5 seconds
- **WHEN** it ends
- **THEN** no `tool_call_update` is stored for it

### Requirement: Event of an ended call
`post_tool_use`, on a `completed` or `failed` update, SHALL carry `tool_name`,
`tool_input` and the merged call under `acp`, `rawOutput` included. `acp` drops
only `rawInput`, which `tool_input` holds.

#### Scenario: A completed call
- **GIVEN** a call with an input and a raw output
- **WHEN** it completes
- **THEN** `post_tool_use` keeps the input as `tool_input` and the raw output,
  and stores the input once

### Requirement: Abandonment of open calls
When a turn ends with calls still open, the daemon SHALL store one
`tool_call_abandoned` `{session_id, tool_call_id, reason, acp}` for each, in the
order they opened, after the last run and before the `stop`.

#### Scenario: Open calls at the end
- **GIVEN** a turn with two open calls
- **WHEN** the turn ends
- **THEN** both are abandoned in the order they opened, before the `stop`
- **AND** the session still goes idle on the `stop`

### Requirement: Reason of an abandonment at the turn end
`reason` SHALL be `cancelled` where the turn's stop reason is `cancelled`, and
`turn_ended` otherwise.

#### Scenario: A cancelled turn
- **GIVEN** a cancelled turn with an open call
- **WHEN** it ends
- **THEN** the call is abandoned as `cancelled`

#### Scenario: A normal end
- **GIVEN** a turn that ends with an open call
- **WHEN** it ends
- **THEN** the call is abandoned as `turn_ended`

### Requirement: Limit response with an open call
A response that reports a model limit (see "Exhausted prompt") SHALL count as a
failed turn, not one that ended.

#### Scenario: A limit response
- **GIVEN** a turn with an open call
- **WHEN** its response reports a model limit
- **THEN** the call is abandoned as `session_ended`

### Requirement: Abandonment at the agent end
A call still open when the agent ends SHALL be stored as `session_ended`, before
the `session.error` and the `session_end`. The agent ends after a failed turn, a
death or a kill whose grace ran out.

#### Scenario: An agent that ends mid-call
- **GIVEN** a running call
- **WHEN** the agent dies
- **THEN** the call is abandoned as `session_ended`

### Requirement: Open call
A call SHALL be open only once an event about it is stored, and only while it
runs.

#### Scenario: A call with no stored event
- **GIVEN** a call that the store holds no event of
- **WHEN** a snapshot is taken
- **THEN** the call is not shown open

### Requirement: Call that opens ended
A call that opens `completed` or `failed` SHALL never be open.

#### Scenario: A call that opens completed
- **GIVEN** a call whose first report is `completed`
- **WHEN** the turn ends
- **THEN** it is never abandoned

### Requirement: Call with a refused opener
A call whose `pre_tool_use` the store refused SHALL be kept, so the updates that
follow merge into its opening.

#### Scenario: An update after a refused opener
- **GIVEN** a call whose opener the store refused
- **WHEN** an update arrives
- **THEN** it merges into the opening

### Requirement: Refused opener out of snapshots
No snapshot SHALL show a call whose opener the store refused, while no event of
it is stored.

#### Scenario: A snapshot after a refusal
- **GIVEN** a call whose opener the store refused
- **WHEN** a trajectory snapshot is taken before an update
- **THEN** the call is not in it

### Requirement: No abandonment of a refused opener
No turn's end SHALL abandon a call of which no event is stored because the store
refused its opener.

#### Scenario: A turn end after a refusal
- **GIVEN** a call whose opener the store refused, with no update
- **WHEN** the turn ends
- **THEN** no `tool_call_abandoned` is stored for it

### Requirement: First update of a call with a refused opener
The first update of a call whose `pre_tool_use` the store refused SHALL be
stored at once, whatever the interval, with the call merged from its opening,
and from then the call is open.

#### Scenario: The first update
- **GIVEN** a call whose opener the store refused
- **WHEN** its first update arrives
- **THEN** it is stored at once with the merged opening
- **AND** the call is open

### Requirement: End of a call with a refused opener
The `post_tool_use` of a call whose `pre_tool_use` the store refused SHALL keep
the opening's input.

#### Scenario: A refused opener
- **WHEN** the call ends
- **THEN** its end holds the input

### Requirement: Snapshot of a call with a refused opener
A snapshot SHALL keep the end of a call whose `pre_tool_use` the store refused
with its opening input.

#### Scenario: A later snapshot
- **WHEN** a snapshot is read after the end
- **THEN** it has the end with the input

### Requirement: Open until the abandonment is stored
A call SHALL stay open until the store holds its `tool_call_abandoned`.

#### Scenario: A refused abandonment
- **GIVEN** a call whose abandonment the store refused
- **WHEN** the turn has ended
- **THEN** the call is still open

### Requirement: Retry of a refused abandonment
An abandonment write the store refuses, or that a kill cuts off, SHALL be tried
again at the next turn's start and when the agent ends, with its first reason.

#### Scenario: The next turn
- **GIVEN** an abandonment that the store refused
- **WHEN** the next turn starts
- **THEN** it is tried again with the same reason

### Requirement: Refused abandonment out of snapshots
A call whose abandonment is not stored yet SHALL be out of every snapshot while
the write waits for its retry.

#### Scenario: A snapshot before the retry
- **GIVEN** a call whose abandonment the store refused
- **WHEN** a snapshot is taken
- **THEN** the call is not in it

### Requirement: One abandonment for each call
The store SHALL keep one `tool_call_abandoned` event for each call: each
abandonment is stored once under the call's own source in its launch.

#### Scenario: A replayed relay effect
- **GIVEN** a stored abandonment
- **WHEN** the relay effect is replayed
- **THEN** the store still has one event and one usage record

### Requirement: Open calls in a snapshot
A trajectory snapshot taken while a turn runs SHALL show each open call, merged
so far.

#### Scenario: A new open during a call
- **GIVEN** a running call with stored progress
- **WHEN** a trajectory is opened
- **THEN** it shows the newest stored progress of the call

### Requirement: Call state and the snapshot
A snapshot SHALL hold a call only from the first stored event about it: its
`pre_tool_use` or, where the store refused that, its first stored
`tool_call_update`.

#### Scenario: A call with no stored event
- **WHEN** a snapshot is read before the first stored event
- **THEN** the call is not in it

### Requirement: One step for a call state and its events
A call's state changes, and its events are stored or published, in one step with
respect to the read of a snapshot: a snapshot SHALL never see one without the
other.

#### Scenario: A read during a change
- **WHEN** a snapshot is read as a call changes
- **THEN** it sees the state and the event together, or neither

### Requirement: No status change from progress or abandonment
Neither `tool_call_update` nor `tool_call_abandoned` SHALL move the session's
status or attention.

#### Scenario: A stored progress
- **GIVEN** a session with a status and an attention
- **WHEN** a `tool_call_update` or a `tool_call_abandoned` is stored
- **THEN** the status and the attention stay

### Requirement: No activity stamp from progress or abandonment
Neither `tool_call_update` nor `tool_call_abandoned` SHALL stamp the activity
clock a stall is measured from (`scheduler-attention-and-watchdogs`).

#### Scenario: The activity clock
- **WHEN** a `tool_call_update` or a `tool_call_abandoned` is stored
- **THEN** the activity clock does not move

### Requirement: No tool call count from progress or abandonment
Neither `tool_call_update` nor `tool_call_abandoned` SHALL count in
`ariadne.tool_calls`.

#### Scenario: The metric
- **WHEN** a `tool_call_update` or a `tool_call_abandoned` is stored
- **THEN** `ariadne.tool_calls` does not change

### Requirement: Only post_tool_use as an ended tool
Neither `tool_call_update` nor `tool_call_abandoned` SHALL be an ended tool:
only `post_tool_use` reports that a tool call ended.

#### Scenario: Turn reports
- **GIVEN** a follower of the turn reports of a launch
- **WHEN** a call is abandoned
- **THEN** no ended tool is reported for it

### Requirement: Subagent field on the calls of a child
A child's calls SHALL carry its `subagent` field on both `tool_call_update` and
`tool_call_abandoned` (see "Child updates on the parent session").

#### Scenario: An abandoned call of a child
- **GIVEN** an open call of a child
- **WHEN** the turn ends
- **THEN** its `tool_call_abandoned` carries the `subagent` field

### Requirement: Cancel of a running turn
A running turn SHALL be cancelled with ACP `session/cancel`, sent while the
`session/prompt` it interrupts is still in flight.

#### Scenario: A cancel
- **GIVEN** a running turn
- **WHEN** the user cancels it
- **THEN** `session/cancel` goes out while the prompt is in flight

### Requirement: End of a cancelled turn
The response of a cancelled turn SHALL end the turn as any other: the text so
far stored, and `stop` with `stop_reason: cancelled`.

#### Scenario: The response
- **GIVEN** a cancelled turn with text
- **WHEN** the response arrives
- **THEN** the text is stored
- **AND** the `stop` has `stop_reason: cancelled`

### Requirement: Cancel between turns
The runtime SHALL refuse a cancel of the parent's turn between turns, because
there is nothing to cancel.

#### Scenario: A cancel with no turn
- **GIVEN** a session with no running turn
- **WHEN** a cancel arrives
- **THEN** it is refused

### Requirement: Cancel of a replaced launch
A cancel MAY name the launch it was decided on, and SHALL then be refused too
where the session has been relaunched since.

#### Scenario: A cancel of an old launch
- **GIVEN** a cancel that names a launch that is replaced
- **WHEN** it arrives
- **THEN** it is refused

### Requirement: Turn reports of a launch
Each launch SHALL report its turns as they go to followers of its own, with no
report ever dropped: a tool call ended, by the name its `post_tool_use` carries,
and the turn ended.

#### Scenario: A follower
- **GIVEN** a follower of a launch
- **WHEN** a tool call ends and then the turn
- **THEN** the follower gets both reports, the call by its tool name

### Requirement: Follow of turn reports
Turn reports SHALL be followed by session and launch, and a follow is refused
for a launch that is not the one running, so a report of the process before
never passes for the current one.

#### Scenario: A follow of an old launch
- **GIVEN** a session that has been relaunched
- **WHEN** a follow names the old launch
- **THEN** it is refused

### Requirement: Cancel of the open permission requests
A cancel of a running turn SHALL answer every open permission request
`cancelled`.

#### Scenario: A request open at a cancel
- **GIVEN** an open permission request
- **WHEN** the turn is cancelled
- **THEN** the request is answered `cancelled`

### Requirement: Cancelled-turn note
The first daemon prompt after a turn that ended `cancelled` SHALL start with the
cancelled-turn note (`prompts-and-simplified-technical-english`, "Scheduler
notices as constants"): the calls were stopped, and nobody refused them,
although an agent reads a `cancelled` answer as the user refusing the call.

#### Scenario: The prompt after a cancel
- **GIVEN** a turn that ended `cancelled`
- **WHEN** the daemon sends its next prompt
- **THEN** it starts with the note
- **AND** the prompt after that does not

### Requirement: No note on typed input
A prompt typed at the console SHALL carry no cancelled-turn note.

#### Scenario: A typed prompt
- **GIVEN** a cancelled turn
- **WHEN** the user types a prompt
- **THEN** it has no note

### Requirement: No note on a slash command
A slash command SHALL carry no cancelled-turn note.

#### Scenario: A command
- **GIVEN** a cancelled turn
- **WHEN** the user sends a slash command
- **THEN** it has no note

### Requirement: Permission mode of a session
The ACP permission mode SHALL be the repository's
(`repositories-branches-and-worktrees`), read at launch: a task's sessions take
its repository's, an orchestrator its goal's repository's, and a PR session
its request's repository's.

#### Scenario: An orchestrator of a goal
- **GIVEN** a goal whose repository is set to `ask`
- **WHEN** its orchestrator launches
- **THEN** the session runs in `ask`

#### Scenario: An orchestrator of a goal with two repositories
- **GIVEN** a goal that had two repositories before the upgrade, and the one that
  it kept is set to `ask`
- **WHEN** its orchestrator launches
- **THEN** the session runs in `ask`

### Requirement: Auto mode
`auto` SHALL select the first allowing option, then the first option, and cancel
only an empty list.

#### Scenario: An allowing option
- **GIVEN** a permission request with an allowing option in the middle
- **WHEN** `auto` answers it
- **THEN** the allowing option is selected
- **AND** the ask and the answer are events

### Requirement: Ask mode
`ask` SHALL record the request in the console, raise session attention and block
until console input selects an option.

#### Scenario: A request in `ask`
- **GIVEN** a repository set to `ask`
- **WHEN** the agent asks for permission
- **THEN** the session raises attention
- **AND** console input unblocks the turn

### Requirement: Learn mode
`learn` SHALL do the same as `ask` for a request that no allowing row answers.

#### Scenario: An approval across a restart
- **GIVEN** a repository set to `learn` with a console approval recorded at the
  `command` or `family` level
- **WHEN** the same request comes after a daemon restart
- **THEN** the row auto-allows it

#### Scenario: A denial
- **GIVEN** a console denial in `learn`
- **WHEN** the same request comes again
- **THEN** it is asked again
- **AND** a later approval replaces the row

### Requirement: Choices of a console question
In `learn` and `ai`, a console question SHALL offer these choices, in this
order:

```
once     Allow once
command  Allow this command
family   Allow every <family> call
reject   Reject
```

#### Scenario: A question in learn
- **GIVEN** a repository set to `learn`, and an agent that offers allowing and
  rejecting options
- **WHEN** a request needs an answer
- **THEN** the question publishes the four choices

### Requirement: Allow choices of a console question
In `learn` and `ai`, a console question SHALL offer the allow choices only if
the agent offers an allowing option.

#### Scenario: No allowing option
- **GIVEN** a session in `learn` or `ai`
- **WHEN** the agent offers no allowing option
- **THEN** the question has no allow choice

### Requirement: Reject choice of a console question
In `learn` and `ai`, a console question SHALL offer Reject only if the agent
offers a rejecting option.

#### Scenario: No rejecting option
- **GIVEN** a session in `learn` or `ai`
- **WHEN** the agent offers no rejecting option
- **THEN** the question has no Reject

### Requirement: Kept agent options
In `learn` and `ai`, the request SHALL keep the agent's options as
`agent_options`.

#### Scenario: A request
- **GIVEN** a session in `learn` or `ai`
- **WHEN** a permission request is recorded
- **THEN** `agent_options` holds the agent's options

### Requirement: Options of an ask request
`ask` SHALL keep the agent's options as `options`.

#### Scenario: Ask
- **WHEN** an `ask` request is recorded
- **THEN** `options` holds them

### Requirement: Allowing option of a console answer
A console answer that allows SHALL select the agent's first `allow_once`, else
first `allow_always`.

#### Scenario: An allow
- **GIVEN** an agent with both allowing kinds
- **WHEN** the user allows
- **THEN** the first `allow_once` is selected

### Requirement: Rejecting option of a console answer
A console answer that rejects SHALL select the agent's first `reject_once`, else
its first `reject_always` when that is its only rejecting kind.

#### Scenario: Only a lasting rejection
- **GIVEN** an agent with `reject_always` alone
- **WHEN** the user rejects
- **THEN** `reject_always` is selected

### Requirement: Tool name of a request
The tool name of a permission request SHALL be `toolCall.name`, else
`toolCall._meta.claudeCode.toolName`, else `toolCall.title`, else
`toolCall.toolCallId`.

#### Scenario: A call with a name
- **GIVEN** a request with `toolCall.name` `Bash`
- **WHEN** the runtime records it
- **THEN** the tool name is `Bash`

### Requirement: Ariadne tool of a planning orchestrator
While the goal is in `planning`, the daemon SHALL answer the orchestrator's
permission request for a tool of Ariadne's MCP server with the agent's allowing
option (the choice of a console answer), in `auto`, `ask`, `learn` and `ai`. In
plan mode, an Ariadne tool call is such a permission request (`planning-a-goal`,
"Permission for the Ariadne tools").

#### Scenario: Every permission mode
- **GIVEN** a planning orchestrator in any permission mode
- **WHEN** it calls an Ariadne tool
- **THEN** the call is allowed with no console request

### Requirement: Record of a planning answer
The daemon SHALL record that answer as it records its answers to `ExitPlanMode`
(see "Record of a refused ExitPlanMode").

#### Scenario: An allowed Ariadne tool
- **GIVEN** a planning orchestrator
- **WHEN** the daemon allows its Ariadne tool
- **THEN** the request and the reply are recorded

### Requirement: Name of an Ariadne tool
The tool SHALL be Ariadne's where its name is `mcp__<server>__<tool>`, with
`<server>` the name of the server the daemon passed at launch and `<tool>`
holding no `__`.

#### Scenario: A name that only starts like Ariadne's
- **GIVEN** a tool name that starts like Ariadne's but has another form
- **WHEN** the daemon reads it
- **THEN** the tool is not Ariadne's

### Requirement: Permission mode of every other tool
A tool of a planning orchestrator that is not Ariadne's SHALL keep the
repository's mode, except `ExitPlanMode` (see "ExitPlanMode of a planning
orchestrator"), as does every tool of a column's agent, a pull request session
and an orchestrator out of `planning`.

#### Scenario: Another server
- **GIVEN** a planning orchestrator
- **WHEN** it calls a tool of another server
- **THEN** the permission mode answers it

#### Scenario: A column agent
- **GIVEN** a column agent
- **WHEN** it calls an Ariadne tool
- **THEN** the permission mode answers it

#### Scenario: After the approval
- **GIVEN** an orchestrator after the approval of its plan
- **WHEN** it calls an Ariadne tool
- **THEN** the permission mode answers it

### Requirement: Learned permission row
The store SHALL keep one learned permission row per repository, tool name, level
and key.

#### Scenario: Two writes of one key
- **GIVEN** a stored row
- **WHEN** a write has the same repository, tool name, level and key
- **THEN** there is still one row

#### Scenario: A new database
- **WHEN** a fresh database is made
- **THEN** the table of learned rows has its fifteen columns

### Requirement: Fields of a learned key
The key of a learned row SHALL be made from `rawInput`, in steps that start with
the fields that each tool keeps:

```
Bash                                        command
Edit, Write, Read, MultiEdit, NotebookEdit  file_path
an mcp__ tool                               every field but body, summary,
                                            description, title and reason
WebFetch                                    the host of url, as {"host": …}
WebSearch                                   no field
every other tool                            every field but description
```

#### Scenario: Two edits of one file
- **GIVEN** two `Edit` calls on one file with other contents
- **WHEN** their keys are made
- **THEN** the keys are equal

#### Scenario: A fetch and a search
- **GIVEN** a `WebFetch` call and a `WebSearch` call
- **WHEN** their keys are made
- **THEN** the fetch keys on its host and the search on nothing

### Requirement: Leading cd of a Bash command
A leading `cd <path>` followed by `&&`, `;` or a newline SHALL go from the
command in the learned key, where the path is the worktree, the repository or a
directory under one of them; a relative path without `..` counts as under the
worktree.

#### Scenario: A cd into the worktree
- **GIVEN** a command `cd <worktree> && cargo test`
- **WHEN** its key is made
- **THEN** the `cd` is gone

#### Scenario: A cd elsewhere
- **GIVEN** a command that starts with a `cd` to another directory
- **WHEN** its key is made
- **THEN** the `cd` stays

### Requirement: Error redirect of a Bash command
Every `2>&1` SHALL go from the command in the learned key.

#### Scenario: A redirect
- **GIVEN** a command with `2>&1`
- **WHEN** its key is made
- **THEN** the `2>&1` is gone

### Requirement: Output filter of a Bash command
A trailing pipe chain SHALL go from the command in the learned key where every
program in it is `tail`, `head`, `wc`, `cat`, `sort` or `uniq`, and every
argument after the program is a value-free flag or an accepted count. `tail` and
`head` accept `-40`, or a number immediately after `-n`, `-c`, `--lines` or
`--bytes`.

#### Scenario: A tail of the output
- **GIVEN** a command that ends with `| tail -40`
- **WHEN** its key is made
- **THEN** the pipe is gone

#### Scenario: A command row and output filters
- **GIVEN** an allowed command row
- **WHEN** its command comes with a `tail` or `head` filter
- **THEN** the row answers it
- **AND** the daemon asks again for a filter that can write a file or run a
  program

### Requirement: Kept pipe of a Bash command
A pipe SHALL remain in the learned key where a filter redirects, substitutes,
names a file or a program (`-o`, `--output`, `--compress-program`, `-T` or
`--files0-from`), has a bare operand or has an option with `=`.

#### Scenario: A writing filter
- **GIVEN** a command that ends with `| sort -o out.txt`
- **WHEN** its key is made
- **THEN** the pipe stays in the key

### Requirement: Placeholders of a learned key
Every string value of a key SHALL get placeholders:

```
the repository path  <REPO>
the worktree         <WORKTREE>
the session's branch <BRANCH>
  (these three, the longest first)
then the home directory                       <HOME>
then a /tmp/… or /private/tmp/… path          <TMP>
a whole word of 7 to 64 hex characters in
  either case, with a letter and a digit      <HASH>
an Ariadne id (0 and 25 of [0-9a-z], a
  whole word)                                 <ID>
```

#### Scenario: One-time values
- **GIVEN** a request with a worktree path, a branch and a SHA
- **WHEN** its key is made
- **THEN** the values are placeholders, replaced in order

#### Scenario: An uppercase hash
- **GIVEN** a command with an uppercase hex word with a letter and a digit
- **WHEN** its key is made
- **THEN** the word is `<HASH>`

#### Scenario: Another branch
- **GIVEN** a command that names a branch that is not the session's
- **WHEN** its key is made
- **THEN** that name stays

### Requirement: Numbers in a learned key
Numbers SHALL stay in a learned key.

#### Scenario: A number
- **GIVEN** a command with a line count
- **WHEN** its key is made
- **THEN** the number stays

### Requirement: No branch of an orchestrator for its key
An orchestrator SHALL have no branch for its key.

#### Scenario: An orchestrator
- **WHEN** its key is made
- **THEN** no branch goes in it

### Requirement: Branch of a column agent for its key
A column agent's branch SHALL be its task's, shared by every column of the task
(`workflows`).

#### Scenario: Two columns
- **WHEN** agents of two columns of one task ask
- **THEN** their keys use the same branch

### Requirement: Form of a learned key
The key SHALL be the compact JSON of the kept fields with sorted keys. So `git
rebase main 2>&1 | tail -40` with a `description` is `{"command":"git rebase
main"}`, and a `merge_commit` of any SHA is `{"merge_commit":"<HASH>"}`.

#### Scenario: Four forms of one rebase
- **GIVEN** four forms of one rebase command
- **WHEN** their keys are made
- **THEN** they give one key

#### Scenario: A request that differs by one-time values
- **GIVEN** an approved request
- **WHEN** a request differs only by a SHA, a `description` and a `2>&1 | tail
  -60`
- **THEN** `learn` answers it

### Requirement: Family of a Bash request
The family of a `Bash` request SHALL be the program of the first simple command
of the normalized command, after `NAME=value` assignments and the wrappers
`sudo`, `env`, `time`, `nohup`, `timeout`, `nice`, `command` and `exec`, with
their options, the value of an option that takes one (`time -f`, `-o`), and the
duration of `timeout`.

#### Scenario: A wrapped command
- **GIVEN** the command `timeout 60 env A=1 ls`
- **WHEN** the family is made
- **THEN** it is `ls`

### Requirement: Subcommand in a Bash family
For `git`, `cargo`, `npm`, `npx`, `pnpm`, `yarn`, `go`, `docker`, `gh`, `make`,
`kubectl`, `pip`, `pip3` and `brew`, the first argument that does not start with
`-` SHALL follow the program in the family, after the global options of `git`:
`git push`, `cargo nextest`, `ls`.

#### Scenario: A git command
- **GIVEN** the command `git -C dir push origin`
- **WHEN** the family is made
- **THEN** it is `git push`

### Requirement: Family of another tool
The family of every tool other than `Bash` SHALL be the tool name.

#### Scenario: An edit
- **GIVEN** an `Edit` request
- **WHEN** the family is made
- **THEN** it is `Edit`

### Requirement: Commands a Bash family row answers
A family row for `Bash` SHALL answer only one simple command and its stripped
output-filter tail. It does not answer a command with `&&`, `||`, `;`, a
newline, command substitution, or a pipe that the key did not strip, with an
unquoted `>` or `<`, with a `NAME=value` assignment before its program,
including one `env` takes, or with an option that selects a program or an output
file.

#### Scenario: A chained command
- **GIVEN** an allowed family row for `Bash`
- **WHEN** a chained command, a redirect or an unsafe program setup comes
- **THEN** the row does not answer it and the request is asked

### Requirement: Programs that can use a Bash family row
Only these programs SHALL use a Bash family row, and every other program asks
again. The list gives what each one rejects:

```
git    -c, --config-env and --exec-path before its subcommand; -O and
       --open-files-in-pager for grep; --output for diff, log and
       format-patch; -o for format-patch; --upload-pack, --receive-pack
       and -u for fetch, clone and ls-remote; --receive-pack for push;
       -x and --exec for rebase; -x and --extcmd for difftool
cargo  --config
go     -exec and -toolexec
make   NAME=value, --eval, -f, --file and --makefile
npm, pnpm, yarn   --script-shell and --node-options
find   -exec, -execdir, -ok, -okdir, -delete, -fprint, -fprint0,
       -fprintf and -fls
rg     --pre
sort   -o, --output, --compress-program, -T and --files0-from
```

#### Scenario: An unlisted program
- **GIVEN** an allowed family row
- **WHEN** the command runs an unlisted program
- **THEN** it is asked again

#### Scenario: A rejected option
- **GIVEN** an allowed family row for `git rebase`
- **WHEN** the command has `--exec`
- **THEN** it is asked again

### Requirement: Form of a rejected option
A listed one-letter short option SHALL be rejected in a one-hyphen option bundle
or with an attached value. A long option is rejected as its full name, or as a
prefix of at least three letters, with or without `=value`. Go rejects its two
options with either one or two hyphens.

#### Scenario: A long option prefix
- **GIVEN** an allowed family row
- **WHEN** the command has a three-letter prefix of a rejected long option
- **THEN** it is asked again

### Requirement: Level and scope of a learned row
The level of a learned row SHALL be `once`, `command` or `family`, and the scope
`repository` or `all`.

#### Scenario: A stored row
- **GIVEN** a learned row
- **WHEN** it is read
- **THEN** it has one of the three levels and one of the two scopes

### Requirement: Content of a learned row
Each learned row SHALL keep the key, the level, the family, the request's
derived risk tags (`the-ai-permission-mode`) in the order of the derivation, the
scope, the whole `toolCall` with its `rawInput` keys sorted, the `options`, the
selected option, the `target` and the model `output`. `target` is the permission
mode at the time of the decision.

#### Scenario: A choice in ask
- **GIVEN** a console choice in `ask`
- **WHEN** the row is written
- **THEN** it has `target` `ask` and the tool name from `toolCall.name`

#### Scenario: A written row
- **WHEN** a row is written
- **THEN** it carries the key, the level, the family, the tags and the scope

### Requirement: Level of a console choice in learn and ai
A console choice in `learn` or `ai` SHALL write a row at level `once`,
`command`, `family`, or `once` for the four choices in the order of the
question.

#### Scenario: The family choice
- **GIVEN** a console question in `learn`
- **WHEN** the user picks `family`
- **THEN** a row at level `family` is written

#### Scenario: A reject
- **GIVEN** a console question in `learn`
- **WHEN** the user picks `reject`
- **THEN** a one-time row is written

### Requirement: Key of a family row
A `family` row SHALL use its family as its key; every other row uses the
normalized key.

#### Scenario: A family row
- **GIVEN** a family choice on `git rebase main`
- **WHEN** the row is written
- **THEN** its key is the family

### Requirement: Level of a console choice in ask
A console choice in `ask` SHALL write at level `once`.

#### Scenario: An ask approval
- **GIVEN** a console approval in `ask`
- **WHEN** the row is written
- **THEN** its level is `once`

### Requirement: Scope of a new row
Every row SHALL be written with scope `repository`.

#### Scenario: A new row
- **WHEN** a console choice writes a row
- **THEN** its scope is `repository`

### Requirement: Row of a deny
A model deny, a rule deny and a cap deny SHALL write a row too.

#### Scenario: A model deny
- **GIVEN** a repository set to `ai`
- **WHEN** the model denies a request
- **THEN** a row is written

### Requirement: No row for an automatic allow
A model allow, a learned allow and an `auto` allow SHALL write nothing.

#### Scenario: A confident model allow
- **GIVEN** a repository set to `ai`
- **WHEN** the model allows a request
- **THEN** no row is written

### Requirement: Write on an existing key
A write on an existing key SHALL keep its id and `created_at`, and replace the
rest, the scope included.

#### Scenario: A second write
- **GIVEN** a row
- **WHEN** a second write has the same key
- **THEN** the row keeps its id and `created_at`
- **AND** it takes the new scope

### Requirement: Order of the learned rows
In `learn` and `ai` only, an allowing `command` row for the normalized key SHALL
answer first, then an allowing `family` row for the family.

#### Scenario: A family row
- **GIVEN** a family approval of one rebase
- **WHEN** a later rebase call comes
- **THEN** the family row answers it
- **AND** a call of a different family is asked

#### Scenario: Ask mode
- **GIVEN** a repository set to `ask` with an allowed row
- **WHEN** the same request comes
- **THEN** it is not auto-allowed

### Requirement: Repository row before an all row
At each level, the repository's own row SHALL take precedence where one exists;
otherwise a row of scope `all` from any repository can answer when its tool
name, level and key match.

#### Scenario: Both rows
- **GIVEN** a row of the repository and an `all` row of another repository
- **WHEN** a request matches both
- **THEN** the repository's row answers

#### Scenario: An all row alone
- **GIVEN** an `all` row of another repository only
- **WHEN** a request matches it
- **THEN** it answers

### Requirement: Option kind of a learned answer
The agent option that a learned row selects MUST have kind `allow_once` or
`allow_always`.

#### Scenario: An allow answer
- **GIVEN** an allowing row
- **WHEN** it answers a request
- **THEN** the selected option has kind `allow_once` or `allow_always`

### Requirement: Risk tags of a learned answer
At the `command` and `family` levels, every derived risk tag of the request MUST
be among the row's tags for the row to answer.

#### Scenario: A force push
- **GIVEN** a `git push` family row with `remote`
- **WHEN** a force push with the extra `force` tag comes
- **THEN** the row does not answer it

#### Scenario: A row that lacks a tag
- **GIVEN** a row whose risk tags lack one of the request's
- **WHEN** the request comes
- **THEN** the row does not answer it

### Requirement: Change of the scope of a row
A person MAY widen the scope of a row to `all`, or narrow it back, with `PUT
/v1/permissions/learned/{id}` (`http-api-event-stream-and-usage`, "Scope write
of a learned permission"). The change SHALL keep its key, its level and
everything else about it.

#### Scenario: A widened row
- **GIVEN** a choice of one repository that a second repository asks again
- **WHEN** the user widens the row to `all`
- **THEN** the second repository's matching request is answered as learned with
  no attention

### Requirement: Once row
A `once` row SHALL never answer a later request.

#### Scenario: A one-time approval
- **GIVEN** a `once` choice
- **WHEN** the same request comes again
- **THEN** it is asked again

### Requirement: Denied row
A denied row SHALL never auto-allow and never auto-deny.

#### Scenario: A denied request
- **GIVEN** a row of a denial
- **WHEN** the same request comes again
- **THEN** the row answers nothing

### Requirement: Request with no raw input
A request with no `rawInput` SHALL never be auto-allowed by a learned row.

#### Scenario: No raw input
- **GIVEN** a request with no `rawInput`
- **WHEN** the user approves it and it comes again
- **THEN** a row is written but it never auto-allows

### Requirement: Raw input for the AI permission model
The AI permission model SHALL read the raw input, not the key.

#### Scenario: A model request
- **GIVEN** a repository set to `ai`
- **WHEN** the model is asked
- **THEN** it receives the raw input

### Requirement: AI decision before the learned rows
In `ai`, the AI permission model SHALL decide first (`the-ai-permission-mode`),
then `learn` handles every answer that is not a confident allow or deny.

#### Scenario: A confident allow
- **WHEN** the model allows with confidence
- **THEN** the call runs at once and reports `ai`

#### Scenario: An uncertain allow
- **WHEN** the model is uncertain
- **THEN** the console is asked, and later the learned approval answers

#### Scenario: A deny with no rejecting option
- **GIVEN** a request with no rejecting option
- **WHEN** the model denies
- **THEN** the request waits for the console

### Requirement: Answering row on the permission events
The answering row's id, level and key SHALL appear on `permission_request` and
`permission.replied`; all three are null if no row answered.

#### Scenario: A learned answer
- **WHEN** a row answers a request
- **THEN** both events carry its id, level and key

#### Scenario: No row
- **WHEN** the console answers a request
- **THEN** the three fields are null

### Requirement: Agent stays up after a turn
After a turn ends the agent SHALL stay up and the runtime keeps serving it.

#### Scenario: After the first turn
- **GIVEN** a column agent that ended its first turn
- **WHEN** nothing else happens
- **THEN** the agent is still up

### Requirement: Daemon messages as prompts
Everything the daemon says to the agent after the launch, such as a scheduler
nudge, a review briefing or a post, SHALL be a `session/prompt`, sent at once
between turns and queued in order behind a running one. Only console input that
asks for `now` leaves that order (see "Input sent now during a turn").

#### Scenario: A scheduler nudge
- **WHEN** the scheduler nudges a session
- **THEN** the nudge arrives at the agent as a `session/prompt`

### Requirement: Console input delivery
Console input (`sessions-terminals-and-logs`) SHALL arrive the same way, except
that a pending permission question takes it as the answer (see "Ask mode"): only
a person's input selects a console choice.

#### Scenario: Input during a turn
- **GIVEN** a running turn
- **WHEN** console input is posted
- **THEN** it reaches the agent behind the running turn

#### Scenario: Text that answers a permission
- **GIVEN** a pending permission question
- **WHEN** text is sent now
- **THEN** it answers the question

#### Scenario: Between turns
- **GIVEN** no running turn
- **WHEN** a message is sent now
- **THEN** it is a normal prompt

### Requirement: Step briefing of a column with a session
The step briefing of a column with `session:` SHALL go to the session of the
agent of the column it names (`workflows`, "Entry into a session column").

#### Scenario: A shared session
- **GIVEN** a column with `session:`
- **WHEN** its step briefing goes out
- **THEN** it goes to the session of the named column's agent

### Requirement: Claim of a prompt
A prompt that carries a step briefing or a request's news SHALL be claimed right
before it goes out, and skipped when the claim fails.

#### Scenario: A failed claim
- **GIVEN** a queued briefing whose claim fails
- **WHEN** its turn comes
- **THEN** it is skipped

### Requirement: No second queue entry
A delivery already in the queue SHALL NOT be queued again.

#### Scenario: A repeated delivery
- **GIVEN** a delivery in the queue
- **WHEN** the same delivery is sent
- **THEN** the queue holds it once

### Requirement: Claim of an unwritten prompt
The runtime watches the agent's stdin for each `session/prompt` line written
whole. A claimed prompt that was never written SHALL give its claim back when
its launch ends.

#### Scenario: A launch that ends before the write
- **GIVEN** a claimed prompt that is not written
- **WHEN** the launch ends
- **THEN** its claim is given back

### Requirement: Claim of a written prompt
A written claimed prompt SHALL keep its claim, an error answer included.

#### Scenario: An error answer
- **GIVEN** a written prompt that the agent answers with an error
- **WHEN** the launch ends
- **THEN** the claim stays

### Requirement: Reap of an ended agent
The child SHALL be reaped whenever it ends.

#### Scenario: A dead agent
- **GIVEN** an agent that dies mid-turn
- **WHEN** the runtime sees the exit
- **THEN** it is reaped and its session retired

### Requirement: Session end on an agent exit
The child's own exit SHALL end the session on the record: `session.error` first
if the protocol failed, then `session_end`.

#### Scenario: A protocol failure
- **GIVEN** an agent whose protocol failed
- **WHEN** it exits
- **THEN** `session.error` is recorded before `session_end`

### Requirement: Kill of the agent with its session
Killing the session SHALL kill the child.

#### Scenario: A killed session
- **WHEN** the session is killed
- **THEN** its agent process is killed

### Requirement: Row of a killed session
Killing the session SHALL retire the row.

#### Scenario: The row
- **WHEN** the session is killed
- **THEN** its row is retired

### Requirement: Kill with no wait for the reap
The kill of a session SHALL NOT wait for the reap.

#### Scenario: A slow reap
- **GIVEN** an agent that takes long to exit
- **WHEN** the session is killed
- **THEN** the kill returns before the reap

### Requirement: Kill of the process group
Killing the child, and reaping it, SHALL send the kill to its whole process
group: an adapter that runs the agent in a process of its own, such as
codex-acp's `codex app-server`, leaves no process behind that still writes the
conversation.

#### Scenario: Processes of the agent
- **GIVEN** an agent that started processes of its own
- **WHEN** the session is killed
- **THEN** those processes are killed too

### Requirement: Cancel on a kill during a turn
A kill that finds a turn running SHALL first send `session/cancel`, unless the
turn waits on a permission answer.

#### Scenario: A kill mid-turn
- **GIVEN** a running turn that waits on no permission answer
- **WHEN** the session is killed
- **THEN** the turn is cancelled first

#### Scenario: A waiting turn
- **GIVEN** a turn that waits on a permission answer
- **WHEN** the session is killed
- **THEN** no `session/cancel` is sent for it

### Requirement: No queued prompt on a kill
A kill that finds a turn running SHALL start no queued prompt.

#### Scenario: A queued prompt
- **GIVEN** a running turn and a queued prompt
- **WHEN** the session is killed
- **THEN** the queued prompt does not start

### Requirement: Wait for the turn response on a kill
A kill that finds a turn running SHALL wait up to five seconds for the turn's
response, whose `stop` records what the turn spent.

#### Scenario: The spend of a killed turn
- **GIVEN** a running turn
- **WHEN** the session is killed and the agent answers
- **THEN** the `stop` keeps what the turn spent

#### Scenario: A relaunch over a running turn
- **GIVEN** a running turn
- **WHEN** the session is launched again
- **THEN** the new agent starts once the old one is reaped, and the old launch's
  spend is kept

### Requirement: Agent that does not answer a kill
An agent that does not answer the cancel of a kill SHALL be killed when the wait
runs out.

#### Scenario: An agent that ignores the cancel
- **GIVEN** an agent that ignores `session/cancel`
- **WHEN** the session is killed
- **THEN** it is killed when the wait runs out

### Requirement: Fresh process on a resume
A resume SHALL start a fresh agent process on the stored conversation.

#### Scenario: A resume of a column agent
- **GIVEN** a session with a stored conversation
- **WHEN** it is resumed
- **THEN** a new agent loads the conversation
- **AND** the instruction rides the new prompt

### Requirement: Reap of the predecessor
A resume SHALL reap the predecessor process.

#### Scenario: The old process
- **GIVEN** a session with an old process
- **WHEN** it is resumed
- **THEN** the old process is reaped

### Requirement: Exit of the predecessor
The exit of a predecessor SHALL take neither the seat nor the row down.

#### Scenario: The exit after a resume
- **GIVEN** a resumed session
- **WHEN** the old process exits
- **THEN** the seat and the row stay

### Requirement: Liveness from the registry
Liveness SHALL be the runtime's own registry of running agents, and it always
answers.

#### Scenario: A liveness question
- **WHEN** a caller asks if a session is live
- **THEN** the registry of running agents answers

### Requirement: No child after a daemon restart
After a daemon restart no child of the old daemon SHALL be running.

#### Scenario: A restart
- **WHEN** the daemon restarts
- **THEN** no child of the old daemon runs

### Requirement: Revive through a new process
A revive after a restart SHALL reach the stored conversation through a new
process.

#### Scenario: A revive
- **WHEN** a session is revived after a restart
- **THEN** a new process resumes the conversation

### Requirement: Exhausted prompt
A failed prompt SHALL be exhausted when one of these holds:

```
data.codexErrorInfo is usageLimitExceeded
_meta.jetbrains.air.sessionFailure.category in its error or response is limit
data.errorKind is rate_limit
its message or the detail line of its data contains one configured exhausted
  pattern, without regard to case
```

#### Scenario: A Codex limit
- **GIVEN** an error with `data.codexErrorInfo` `usageLimitExceeded`
- **WHEN** the runtime reads it
- **THEN** the prompt is exhausted

#### Scenario: A pattern in the detail
- **GIVEN** an error whose detail has a configured pattern
- **WHEN** the runtime reads it
- **THEN** the prompt is exhausted

#### Scenario: A plain error
- **GIVEN** an error with no such signal
- **WHEN** the runtime reads it
- **THEN** it is not exhausted and nothing switches

### Requirement: Exhausted fields of a session error
`session.error` SHALL add `exhausted: true` plus the structured value or
matching pattern as `exhausted_reason` for an exhausted prompt.

#### Scenario: An exhausted error
- **GIVEN** an exhausted prompt
- **WHEN** `session.error` is recorded
- **THEN** it has `exhausted: true` and `exhausted_reason`

### Requirement: Code and message of a session error
`session.error` SHALL preserve the JSON-RPC code and message.

#### Scenario: A JSON-RPC error
- **WHEN** a prompt fails with a code and a message
- **THEN** `session.error` keeps both

### Requirement: Detail line of an error
For every ACP agent, an error with data and no non-empty string `data.message`
SHALL add one line to `data.message` of `session.error`.

#### Scenario: An error with details
- **GIVEN** an error with `data.details` and no `data.message`
- **WHEN** `session.error` is recorded
- **THEN** the message has the detail line

#### Scenario: The event summary and the logs
- **GIVEN** that error
- **WHEN** the user reads the event summary or `ariadne session logs`
- **THEN** they show the combined line

### Requirement: Source of the detail line
The detail line SHALL take a data string first, then the first non-empty string
at `details`, `detail`, `error`, `reason`, `description`, or `stderr`, including
a string one object level below those keys. Otherwise it takes compact JSON, cut
to 200 characters.

#### Scenario: A nested detail
- **GIVEN** data with a string one level below `error`
- **WHEN** the line is made
- **THEN** it is that string

#### Scenario: Long JSON
- **GIVEN** data with no such string and long JSON
- **WHEN** the line is made
- **THEN** it is compact JSON cut to 200 characters

### Requirement: Message before the detail
The ACP message SHALL come before the detail unless they are equal.

#### Scenario: A detail equal to the message
- **GIVEN** a detail equal to the ACP message
- **WHEN** the line is made
- **THEN** the text appears once

### Requirement: Other data keys of an error
`session.error` SHALL keep every other data key.

#### Scenario: Extra keys
- **GIVEN** data with details and another key
- **WHEN** `session.error` is recorded
- **THEN** the other key stays

### Requirement: Error data that is not an object
For data that is not an object, `session.error` SHALL also keep the original
value in `data.details`.

#### Scenario: String data
- **GIVEN** an error whose data is a string
- **WHEN** `session.error` is recorded
- **THEN** `data.details` holds the string

### Requirement: Error that stays unchanged
An error without data and one with a non-empty string `data.message` SHALL get
no added line.

#### Scenario: No data
- **GIVEN** an error without data
- **WHEN** it is recorded
- **THEN** it is unchanged

#### Scenario: An existing message
- **GIVEN** data with a non-empty `data.message`
- **WHEN** it is recorded
- **THEN** the message is unchanged

#### Scenario: An empty message
- **GIVEN** data with an empty `data.message` and a `reason`
- **WHEN** it is recorded
- **THEN** the reason fills the message

### Requirement: Subagent capability
The runtime SHALL understand subagents: `initialize` advertises
`clientCapabilities.subagents: {}`, read and written as raw JSON, since the
typed schema still marks the draft as unstable.

#### Scenario: The handshake
- **WHEN** the runtime sends `initialize`
- **THEN** it advertises `subagents: {}`

### Requirement: Updates of a child session
The runtime SHALL take the announcement of a child that an agent makes on its
own session, and the child's updates that the agent sends under the child's
session id.

#### Scenario: A child of an agent
- **GIVEN** an agent that announced a child
- **WHEN** it sends an update under the child's session id
- **THEN** the runtime takes it as the child's

### Requirement: Shapes of a subagent announcement
The runtime SHALL take each of these three shapes as the announcement of a
child:

```
subagent_update            the draft protocol; the child is sessionId;
                           title, description, capabilities and state are
                           patches, and an omitted one keeps its value
subagent_spawned           the adapters; subagentSessionId, name, task,
                           capabilities
subagent_state_update      the adapters; subagentSessionId, state
```
codex-acp and claude-agent-acp send the two adapter shapes.

#### Scenario: The shape of codex-acp
- **GIVEN** a codex-acp child
- **WHEN** it is announced and ends
- **THEN** both fold onto the parent session

#### Scenario: A draft patch
- **GIVEN** a child with a title
- **WHEN** a draft update omits the title
- **THEN** the title keeps its value

### Requirement: Stored subagent update
Each shape SHALL fold into one stored event, `subagent_update`, on the parent
session: `session_id` (the session it came on), `subagent {id, title,
description}`, `state` and `capabilities {cancel}`.

#### Scenario: A child announced on a child
- **GIVEN** a child session that announces a child of its own
- **WHEN** the event is stored
- **THEN** it names that child session

### Requirement: Subagent state
`state` SHALL be `running`, `completed`, `failed`, `cancelled` or null, by this
mapping:

```
draft idle state    cancelled on a cancelled stop reason, failed on a refusal
                    or an error, and completed otherwise
draft requires_action    running
adapter disconnected     failed
anything else            null
```

#### Scenario: A cancelled end
- **GIVEN** a claude-agent-acp child whose work is cancelled
- **WHEN** it folds
- **THEN** the state is `cancelled`

#### Scenario: A draft idle child
- **GIVEN** a draft child that is idle with a `refusal`
- **WHEN** it folds
- **THEN** the state is `failed`

### Requirement: Cancel capability of a subagent
`cancel` SHALL be true only where the child's capabilities hold a `cancel`
object.

#### Scenario: A cancel capability
- **GIVEN** a child that advertises a `cancel` object
- **WHEN** it folds
- **THEN** `cancel` is true

#### Scenario: A later announcement without it
- **GIVEN** a child that advertised `cancel`
- **WHEN** a later concrete `capabilities` object has no `cancel`
- **THEN** `cancel` is not true

### Requirement: Announcement of a child
The first stored update for a child id SHALL be its announcement.

#### Scenario: The first update
- **GIVEN** a child with no stored update
- **WHEN** its first update is stored
- **THEN** the child counts as announced

### Requirement: Child updates on the parent session
An update under an announced child's session id SHALL be stored on the parent
session under its own kind, with a `subagent {id, title}` field; so is the live
chunk or tool update it sends, and a permission request the child asks.

#### Scenario: A child's permission request
- **GIVEN** an announced child
- **WHEN** it asks for permission
- **THEN** the request carries the child

#### Scenario: A child's tool call
- **GIVEN** an announced child
- **WHEN** it runs a tool
- **THEN** the call is stored on the parent with the child named

#### Scenario: An agent that announces nothing
- **GIVEN** an agent that announces no child
- **WHEN** its updates are stored
- **THEN** no `subagent_update` is stored, and no update has a `subagent` field

### Requirement: Text of a child
A child's text SHALL be a run of its own (see "Runs of a turn's text").

#### Scenario: Interleaved text
- **WHEN** a child and its parent send text
- **THEN** each has its own run

### Requirement: Tool calls of a child
A child's tool calls SHALL be merged apart from the parent's (see "Merge of tool
call updates").

#### Scenario: One call id
- **WHEN** a child and its parent use one call id
- **THEN** they are two calls

### Requirement: Usage update of a child
A child's `usage_update` SHALL be dropped, because the window is the session's
own agent's.

#### Scenario: A child's usage
- **WHEN** a child sends a `usage_update`
- **THEN** the session's window does not change

### Requirement: Command list of a child
A child's `available_commands_update` SHALL go live to the trajectory as
`available_commands_update` with the `subagent` field.

#### Scenario: A child's commands
- **GIVEN** an open trajectory stream
- **WHEN** a child sends its command list
- **THEN** the stream gets it with the `subagent` field

### Requirement: Child command list not stored
A child's command list SHALL never be stored (see "Command list not stored").

#### Scenario: A stored list
- **WHEN** a child sends its command list
- **THEN** it is not stored

### Requirement: Child command list apart from the session list
A child's command list SHALL never replace the session's own list.

#### Scenario: The parent's list
- **GIVEN** a session with its own command list
- **WHEN** a child sends its list
- **THEN** the trajectory keeps the session's list

### Requirement: Update under another session id
An update under a session id that is not an announced child's SHALL be the
parent's own.

#### Scenario: An unknown session id
- **GIVEN** an agent that announced no child
- **WHEN** it sends an update under another id
- **THEN** the update is the parent's own

### Requirement: Unknown update kind
An unknown update kind SHALL be let by.

#### Scenario: An unknown kind
- **GIVEN** a live session
- **WHEN** an unknown update kind arrives
- **THEN** the session keeps running

### Requirement: Agent session id and child events
A child's event SHALL never set the row's agent session id.

#### Scenario: A child event
- **WHEN** a child's event is stored
- **THEN** the row keeps its agent session id

### Requirement: Cancel of a subagent
A child the agent announced MAY be cancelled by its own session id,
independently of the parent's own turn. The cancel SHALL be ACP
`session/cancel`, sent with the child's id rather than read off the parent's
running turn (`sessions-terminals-and-logs`, "Cancel of a subagent turn by its
id").

#### Scenario: A cancel after the parent's turn
- **GIVEN** a cancellable child and a parent turn that has ended
- **WHEN** the child is cancelled
- **THEN** `session/cancel` goes out with the child's own id

### Requirement: Refused cancel of a subagent
A cancel of a child SHALL be refused where `subagent_id` names a child the agent
never announced, where the registry's latest update for it is `completed`,
`failed` or `cancelled`, or where that update's capabilities never held a
`cancel` object.

#### Scenario: An unknown child
- **WHEN** a cancel names a child that the agent never announced
- **THEN** it is refused and sends nothing

#### Scenario: An ended child
- **GIVEN** a child whose work has ended
- **WHEN** a cancel names it
- **THEN** it is refused and sends nothing

#### Scenario: No cancel capability
- **GIVEN** a child that never advertised `cancel`
- **WHEN** a cancel names it
- **THEN** it is refused and sends nothing

### Requirement: Latest announcement for a cancel
The registry that a cancel reads SHALL be the same one that the announcements
fold into (see "Stored subagent update"), so a later announcement's capabilities
or state apply at once.

#### Scenario: A later state
- **GIVEN** a cancellable child
- **WHEN** an update says it completed and a cancel follows
- **THEN** the cancel is refused

### Requirement: Parent turn on a subagent cancel
The parent's own turn, running or not, SHALL be untouched by a cancel of a
child.

#### Scenario: A running parent
- **GIVEN** a running parent turn
- **WHEN** a child is cancelled
- **THEN** the parent's turn goes on

### Requirement: Selection of the session place
At every first launch and resume, unless `session_place` forces a place, the
daemon SHALL select herdr, then tmux, then a direct child.

#### Scenario: Herdr before tmux
- **GIVEN** herdr and tmux both available, and no forced place
- **WHEN** a session launches
- **THEN** herdr is selected

#### Scenario: Tmux before a direct child
- **GIVEN** tmux available, no herdr and no forced place
- **WHEN** a session launches
- **THEN** tmux is selected

#### Scenario: No multiplexer
- **GIVEN** neither herdr nor tmux, and no forced place
- **WHEN** a session launches
- **THEN** it runs as a direct child

### Requirement: Herdr found
Herdr SHALL be found when its executable is on the daemon's search path and its
server answers a ping.

#### Scenario: A herdr that answers
- **GIVEN** a herdr executable and a server that answers a ping
- **WHEN** the place is selected
- **THEN** herdr counts as found

### Requirement: Herdr server that does not answer
A herdr server that does not answer SHALL count as not found, so automatic
selection uses tmux or a direct child.

#### Scenario: A silent server
- **GIVEN** a herdr server that does not answer
- **WHEN** the place is selected
- **THEN** herdr is not found

### Requirement: Wait on herdr or tmux
Every wait on herdr or tmux SHALL last the probe time of the running daemon's
timeouts, 5 seconds by default.

#### Scenario: A slow herdr
- **GIVEN** the default timeouts
- **WHEN** a herdr call gets no answer
- **THEN** the wait ends after 5 seconds

### Requirement: Forced session place
`session_place` SHALL be able to force `none`, `tmux`, or `herdr`.

#### Scenario: Each forced value
- **GIVEN** a daemon configuration with `session_place` `tmux`, `none` or
  `herdr`
- **WHEN** the daemon reads it
- **THEN** it accepts the value

### Requirement: Missing forced multiplexer
A missing forced multiplexer SHALL fail the launch or resume with its name and
reason.

#### Scenario: A forced herdr with no herdr
- **GIVEN** `session_place` `herdr` and no herdr
- **WHEN** a session launches or resumes
- **THEN** it fails with the name and the reason

### Requirement: Recorded session place
The daemon SHALL record the selected place on the session row before starting
its process.

#### Scenario: A launch
- **WHEN** a place is selected
- **THEN** the row has it before the process starts

### Requirement: Selection on a resume
A resume SHALL select again, and does not preserve the previous place.

#### Scenario: A resume after a change
- **GIVEN** a session on a place that is no longer selected
- **WHEN** it resumes
- **THEN** the place is selected again

### Requirement: Old relay on a new start
Before starting the process of a launch or resume, the daemon SHALL stop any old
relay or pane for the session.

#### Scenario: A resume with an old pane
- **GIVEN** a session with an old relay pane
- **WHEN** it resumes
- **THEN** the old pane is stopped before the new process starts
- **AND** the conversation is kept

### Requirement: Fallback of an automatic resume
An automatic resume SHALL be able to fall back when the previous multiplexer is
unavailable.

#### Scenario: A lost multiplexer
- **GIVEN** a session on a multiplexer that has disappeared
- **WHEN** it resumes with automatic selection
- **THEN** it selects another place, stops its old relay and stores the new
  place

### Requirement: Stored place on a reconnect
Reconnect SHALL preserve an existing relay's stored place, and never runs
selection again.

#### Scenario: A changed forced setting
- **GIVEN** a live relay and a changed forced setting
- **WHEN** the daemon reconnects
- **THEN** the reconnect comes before the liveness sweep
- **AND** the row keeps its stored place

### Requirement: Place in the doctor report
`ariadne doctor` SHALL report the selection and its reason, including an
unavailable forced place.

#### Scenario: Herdr selected
- **GIVEN** herdr is selected
- **WHEN** the user runs `ariadne doctor`
- **THEN** it reports herdr with its reason

#### Scenario: A missing forced place
- **GIVEN** a forced place that is unavailable
- **WHEN** the user runs `ariadne doctor`
- **THEN** it reports the place and the reason

### Requirement: Relay pane with tmux
With tmux selected, the daemon SHALL start `ariadned relay` in a detached pane
on a private server for the daemon home.

#### Scenario: A tmux launch
- **GIVEN** tmux is selected
- **WHEN** a session launches
- **THEN** `ariadned relay` runs in a detached pane, and ACP setup goes through
  it
- **AND** the pane can be found and stopped

### Requirement: Relay arguments without a shell
The daemon SHALL pass the working directory, command arguments and environment
of the relay without shell interpretation.

#### Scenario: Arguments with shell characters
- **GIVEN** a command argument with shell characters
- **WHEN** the relay pane starts
- **THEN** the agent gets it unchanged

### Requirement: ACP through the relay socket
ACP SHALL go through the relay socket, never through pane keystrokes or pane
text.

#### Scenario: Console input on a relay
- **GIVEN** a tmux session
- **WHEN** console input is sent
- **THEN** it goes through the relay socket

#### Scenario: A permission answer on a relay
- **GIVEN** a permission request of a tmux session
- **WHEN** the user answers it
- **THEN** the agent gets the selected option once
- **AND** the event kinds are the same

### Requirement: Pane discovery locales
Pane discovery SHALL work in UTF-8 and non-UTF-8 daemon locales.

#### Scenario: The C locale
- **GIVEN** a tmux client in the C locale
- **WHEN** the panes are listed
- **THEN** the relay pane is found

### Requirement: Named tmux targets
Pane discovery SHALL name its tmux targets, and needs no current client or
session.

#### Scenario: No current target
- **GIVEN** a tmux server with no current target
- **WHEN** the panes are listed
- **THEN** no pane query is needed

### Requirement: Pane listing with no server or session
tmux pane discovery SHALL return no panes when no server runs, or when the
server has no relay session.

#### Scenario: No server
- **GIVEN** no tmux server
- **WHEN** the panes are listed
- **THEN** the list is empty

#### Scenario: No session
- **GIVEN** a server with no relay session
- **WHEN** the panes are listed
- **THEN** the list is empty

### Requirement: Pane found directly after its start
Pane discovery SHALL find a pane directly after that pane starts.

#### Scenario: A new pane
- **WHEN** a pane starts and the panes are listed at once
- **THEN** the pane is in the list

### Requirement: Failed pane listing
A tmux error other than a missing server or session SHALL fail the listing with
tmux's reason.

#### Scenario: A tmux that cannot run
- **GIVEN** a tmux that cannot run
- **WHEN** the panes are listed
- **THEN** the listing fails with the reason

### Requirement: Server closed with its last session
A tmux server that closes with its last session SHALL be asked again.

#### Scenario: A closing server
- **GIVEN** a server that closes with its last session during a listing
- **WHEN** the listing runs
- **THEN** it asks the server again

### Requirement: Warning for a server exit
The listing SHALL log one warning when the server exited during it, in the
session listing or the pane listing, never two for one listing.

#### Scenario: An exit during the session listing
- **GIVEN** a server that exits during the session listing
- **WHEN** the listing ends
- **THEN** one warning is logged

### Requirement: Server exit during the pane listing
A server that exits during the pane listing SHALL yield no panes, including none
collected before.

#### Scenario: An exit during the pane listing
- **GIVEN** a server that exits during the pane listing
- **WHEN** the listing ends
- **THEN** it returns no panes
- **AND** it logs a warning

### Requirement: Server that keeps failing
A tmux server that keeps failing SHALL be an error.

#### Scenario: A repeated failure
- **GIVEN** a server that fails again and again
- **WHEN** the panes are listed
- **THEN** the listing returns an error

### Requirement: Daemon stop with a relay
A daemon stop SHALL close its connection without stopping the relay, pane, or
agent.

#### Scenario: A daemon that disconnects
- **GIVEN** a session behind a relay
- **WHEN** the daemon disconnects
- **THEN** the row stays, and the same agent takes more ACP traffic

### Requirement: Session kill with a relay
A session kill SHALL stop the relay's agent process group before removing its
pane.

#### Scenario: A killed relay session
- **GIVEN** a session behind a relay
- **WHEN** it is killed
- **THEN** the agent, relay and pane are stopped

### Requirement: Log of a failed reconnect
A failed session reconnect SHALL log its reason.

#### Scenario: A stale socket
- **GIVEN** a session whose relay socket is stale
- **WHEN** the daemon reconnects
- **THEN** the reason is logged

### Requirement: Row of a failed reconnect
A failed session reconnect SHALL leave the row for the liveness sweep
(`scheduler-attention-and-watchdogs`, "Liveness sweep after the reconnects").

#### Scenario: A stale socket
- **GIVEN** a session whose relay socket is stale
- **WHEN** the reconnect fails
- **THEN** the row stays for the sweep

#### Scenario: No tmux server
- **GIVEN** a stale socket and no tmux server
- **WHEN** the daemon starts
- **THEN** the row is left for the sweep

### Requirement: Broken launch data at startup
Stale sockets and missing, unreadable, or mismatched launch metadata SHALL NOT
abort daemon startup.

#### Scenario: Invalid launch metadata
- **GIVEN** a session whose launch metadata is missing, unreadable or mismatched
- **WHEN** the daemon starts
- **THEN** it starts

#### Scenario: A missing pane metadata file
- **GIVEN** a live relay whose pane metadata file is missing
- **WHEN** the daemon reconnects
- **THEN** it finds the live relay

### Requirement: Other sessions after a failed reconnect
Other sessions SHALL continue reconnecting after a failed reconnect.

#### Scenario: One bad session
- **GIVEN** one session with a stale socket and one with a live relay
- **WHEN** the daemon starts
- **THEN** the live relay reconnects

### Requirement: Input ledger
The daemon SHALL persist numbered daemon inputs before sending them to the
relay.

#### Scenario: An input
- **WHEN** the daemon sends an input to a relay
- **THEN** the input is stored with its number first

### Requirement: Resend of unaccepted inputs
On connect, the daemon SHALL resend only numbers above the relay greeting's
accepted input number.

#### Scenario: A reconnect
- **GIVEN** a relay that accepted some inputs
- **WHEN** the daemon reconnects
- **THEN** only the later inputs are sent again

### Requirement: Store before the acknowledgement
The daemon SHALL store each output frame before acknowledging it to the relay.

#### Scenario: An output frame
- **WHEN** an output frame arrives
- **THEN** it is stored before the acknowledgement

### Requirement: Setup from retained responses
The daemon SHALL reconstruct ACP setup from retained responses without
initializing the live agent again.

#### Scenario: A reconnect to a live agent
- **GIVEN** a live agent behind a relay
- **WHEN** the daemon reconnects
- **THEN** the agent gets no second `initialize`

### Requirement: Restored turn state
A reconnect SHALL restore the pending prompt, buffered text, permission state
and completed usage.

#### Scenario: Offline output
- **GIVEN** an agent that wrote output while the daemon was away
- **WHEN** the daemon reconnects
- **THEN** the text and the usage survive, with no repeated prompt and no
  repeated permission answer

#### Scenario: An unanswered permission
- **GIVEN** an unanswered permission request
- **WHEN** the daemon reconnects
- **THEN** it returns to the console

### Requirement: Restored subagents and commands
A reconnect SHALL restore subagent registrations and available commands from
earlier turns.

#### Scenario: A subagent of an earlier turn
- **GIVEN** a subagent announced in a completed turn
- **WHEN** the daemon reconnects
- **THEN** it keeps its name

#### Scenario: Commands of an earlier turn
- **GIVEN** commands offered in a completed turn
- **WHEN** the daemon reconnects
- **THEN** the trajectory has the command list

### Requirement: Turn identity across a reconnect
A reconnect SHALL keep the active turn's identity and delivery metadata.

#### Scenario: A running turn
- **GIVEN** a running turn
- **WHEN** the daemon reconnects
- **THEN** the turn keeps its identity and delivery metadata

### Requirement: Transcript baseline across a reconnect
The daemon SHALL preserve the launch's original transcript baseline when reading
usage after reconnect.

#### Scenario: A resumed launch
- **GIVEN** a resumed launch with a transcript baseline
- **WHEN** the daemon reconnects
- **THEN** usage counts from that baseline

### Requirement: Retained frames
The relay recovery SHALL retain processed frames to reconstruct buffered text
during replay.

#### Scenario: A replay of a run
- **GIVEN** a run of processed frames
- **WHEN** the daemon replays them
- **THEN** the buffered text is reconstructed

### Requirement: Identity of a normalized effect
The daemon SHALL identify normalized effects by session, launch, source and
ordinal.

#### Scenario: A replayed effect
- **GIVEN** two effects of one frame
- **WHEN** they are stored
- **THEN** each has its own identity

### Requirement: Replayed effect
Replaying an effect SHALL keep its existing event identity and usage source.

#### Scenario: A replay
- **GIVEN** a stored effect
- **WHEN** it is replayed
- **THEN** there is still one event and one usage record

### Requirement: Replayed effect on the session
A replayed effect SHALL move no session status, attention or activity clock
again.

#### Scenario: A replayed status effect
- **GIVEN** a stored effect that moved the session status
- **WHEN** it is replayed
- **THEN** the status does not move again

### Requirement: Processed permission request
A permission request SHALL be marked processed only after its answer reaches the
durable input ledger.

#### Scenario: A sent answer
- **GIVEN** a permission answer that is in the ledger
- **WHEN** recovery reads the request
- **THEN** it counts as processed

#### Scenario: An unanswered turn
- **GIVEN** an unanswered turn and a received prompt response not yet stored
- **WHEN** recovery reads them
- **THEN** the response stays pending until its effects are stored

### Requirement: Relay pane with herdr
With herdr selected, the daemon SHALL start `ariadned relay` in a herdr pane
through the herdr socket API.

#### Scenario: A herdr launch
- **GIVEN** herdr is selected
- **WHEN** a session launches
- **THEN** ACP runs through the relay in a herdr pane

### Requirement: Herdr socket path
The herdr socket SHALL be `HERDR_SOCKET_PATH`, then the session socket for
`HERDR_SESSION`, then `~/.config/herdr/herdr.sock`.

#### Scenario: No environment
- **GIVEN** neither `HERDR_SOCKET_PATH` nor `HERDR_SESSION`
- **WHEN** the daemon connects to herdr
- **THEN** it uses `~/.config/herdr/herdr.sock`

### Requirement: Herdr request format
Each herdr request SHALL be one line of JSON on a new connection, and each
answer is one line.

#### Scenario: Two requests
- **WHEN** the daemon makes two requests
- **THEN** each uses its own connection and one line

### Requirement: Start of a herdr pane
The daemon SHALL start a herdr pane with `workspace.create`, then `layout.apply`
on the new tab with the relay as the pane's argv command.

#### Scenario: A new pane
- **WHEN** a herdr session launches
- **THEN** `workspace.create` and then `layout.apply` are called

### Requirement: Name of a herdr pane tab
The daemon SHALL name only the tab, never both the tab and its workspace.

#### Scenario: The layout call
- **WHEN** a herdr pane starts
- **THEN** only the tab has a name

### Requirement: Fields of a herdr pane
The working directory and environment of a herdr pane SHALL be passed as fields,
without shell interpretation.

#### Scenario: A working directory with spaces
- **GIVEN** a working directory with spaces
- **WHEN** a herdr pane starts
- **THEN** it goes as a field

### Requirement: Label of a herdr pane
The daemon SHALL label the pane with the launch, the session and a tag of the
daemon home.

#### Scenario: A new pane
- **WHEN** a herdr pane starts
- **THEN** its label has the three parts

### Requirement: Listing of herdr panes
The daemon SHALL list panes with `pane.list`, and keep only the panes whose
label carries this home's tag.

#### Scenario: A pane of another home
- **GIVEN** panes of two daemon homes
- **WHEN** the daemon lists its panes
- **THEN** it keeps only those of its home

### Requirement: Stop of a herdr pane
The daemon SHALL stop a herdr pane after its relay with `pane.close`.

#### Scenario: A kill
- **GIVEN** a herdr session
- **WHEN** it is killed
- **THEN** the agent, relay and pane stop, with `pane.close`

### Requirement: Herdr pane on stop, reconnect and kill
A daemon stop, a new daemon's reconnect and a kill SHALL follow "Daemon stop
with a relay" and "Session kill with a relay", with herdr in place of tmux.

#### Scenario: A daemon stop with herdr
- **GIVEN** a herdr session
- **WHEN** the daemon stops and a new one starts
- **THEN** the pane stays, and the new daemon reconnects with the row live

### Requirement: No herdr agent-state detection
The daemon SHALL NOT use the herdr agent-state detection.

#### Scenario: A herdr pane
- **GIVEN** a herdr session
- **WHEN** the daemon reads its state
- **THEN** it does not use the herdr agent state

### Requirement: Question of an agent
The runtime SHALL take the question that an agent asks the user with its own
question tool through ACP `elicitation/create`. The routes are in "Routes of
agent questions" in `http-api-event-stream-and-usage`, the attention item in
"Item for an open question" in `needs-attention`, the watchdog in "Agent that
waits on a question" in `scheduler-attention-and-watchdogs`, and the console in
"One question for each form step" in `sessions-terminals-and-logs`.

```
claude-agent-acp   AskUserQuestion
codex-acp          request_user_input
opencode acp       question tool

one choice         a string with oneOf
several choices    an array with items.anyOf
free text          a plain string
```

#### Scenario: A question
- **GIVEN** an agent with a question tool
- **WHEN** it asks the user
- **THEN** the daemon gets `elicitation/create`

### Requirement: Form elicitation capability
`initialize` SHALL declare `elicitation: {form: {}}`, form mode only.

#### Scenario: The handshake
- **WHEN** the runtime sends `initialize`
- **THEN** it declares form elicitation and no other mode

### Requirement: Question in another mode
The runtime SHALL decline a request in another mode at once.

#### Scenario: A URL request
- **GIVEN** an elicitation in a mode that is not form
- **WHEN** it arrives
- **THEN** the runtime declines it

### Requirement: Held question
The runtime SHALL hold the request open off the dispatch loop: the agent's
updates, its other requests and its cancel still arrive meanwhile.

#### Scenario: An update during a question
- **GIVEN** an open question
- **WHEN** the agent sends an update
- **THEN** it is processed

### Requirement: Close of a question
The question SHALL close on the person's answer, on the agent's
`$/cancel_request`, on a cancel of the turn, or at the end of the session.

#### Scenario: An agent that cancels its request
- **GIVEN** an open question
- **WHEN** the agent cancels its own request
- **THEN** the question closes

#### Scenario: A second answer
- **GIVEN** an answered question
- **WHEN** a second answer comes
- **THEN** it is refused

### Requirement: Cancel of a turn with questions
A cancel of the turn SHALL answer each open question `cancel`.

#### Scenario: A cancelled turn
- **GIVEN** an open question
- **WHEN** the turn is cancelled
- **THEN** the question is answered `cancel`

### Requirement: No automatic answer to a question
No permission mode SHALL answer a question.

#### Scenario: Every permission mode
- **GIVEN** a repository in any permission mode
- **WHEN** the agent asks a question
- **THEN** it waits for a person, and the agent reads the answer as the result
  of its request

### Requirement: Console form input
Console form input SHALL follow "One question for each form step" in
`sessions-terminals-and-logs`.

#### Scenario: A form answer
- **GIVEN** an open question
- **WHEN** the user answers its form at the console
- **THEN** the answer follows the console rule

### Requirement: Prompts outside a form
While a question is open, prompts submitted outside the form SHALL wait behind
the turn.

#### Scenario: Typed input
- **GIVEN** an open question
- **WHEN** the user types console input
- **THEN** it waits behind the turn
- **AND** the question stays open

### Requirement: Question id
The question id SHALL be a digest of the launch and the request id, so a request
that a relay replays keeps its question.

#### Scenario: A replayed request
- **GIVEN** a question request
- **WHEN** a relay replays it in the same launch
- **THEN** the question id is the same

### Requirement: Question event
The event `question` SHALL record the question before the agent can read an
answer. Its payload has `question` (`id`, `session_id`, `message`, `schema`,
`created_at`) and `tool_call_id` where the agent gives one.

#### Scenario: A recorded question
- **WHEN** an agent asks a question
- **THEN** the `question` event records it

### Requirement: Schema of a question
`schema` SHALL be the `requestedSchema`, unchanged.

#### Scenario: The form
- **GIVEN** a request with a requested schema
- **WHEN** the `question` event is stored
- **THEN** `schema` is that schema

### Requirement: Question resolved event
The event `question.resolved` SHALL record the close. Its payload has
`question_id`, `action` (`accept`, `decline` or `cancel`), `content` with
`accept`, and `closed_by` (`user`, `agent` or `session`).

#### Scenario: An accepted question
- **GIVEN** an open question
- **WHEN** the user answers it
- **THEN** `question.resolved` has `action` `accept`, the content and
  `closed_by` `user`

### Requirement: Answered question on a reconnect
On a reconnect (see "Restored turn state") a question SHALL behave as an open
permission does: an answered question request gets the stored answer again.

#### Scenario: An answered request
- **GIVEN** an answered question
- **WHEN** a relay replays the request
- **THEN** it gets the stored answer

### Requirement: Open question on a reconnect
On a reconnect an open question SHALL be open again under the same id and
`created_at`.

#### Scenario: A reconnect
- **GIVEN** an open question
- **WHEN** the relay reconnects
- **THEN** it is open with the same id
- **AND** its answer reaches the agent once

### Requirement: Question event stored once
On a reconnect the event of an open question SHALL NOT be stored twice.

#### Scenario: A reconnect
- **GIVEN** an open question
- **WHEN** the relay reconnects
- **THEN** the store holds one `question` event

### Requirement: Codex question feature
Every codex-acp process SHALL run with the Codex feature
`default_mode_request_user_input` on (`agent-launch`, "Codex question feature"),
so Codex asks in its default mode too.

#### Scenario: A Codex question
- **GIVEN** a codex-acp session in its default mode
- **WHEN** Codex needs an answer
- **THEN** it can ask with `request_user_input`

### Requirement: Plan mode of a planning orchestrator
The orchestrator of a goal in `planning` SHALL run in the plan mode of its
agent.

#### Scenario: A planning orchestrator
- **GIVEN** a goal in `planning`
- **WHEN** its orchestrator launches
- **THEN** it is put in plan mode

### Requirement: No setting for plan mode
No setting SHALL turn the plan mode of a planning orchestrator off.

#### Scenario: A configured daemon
- **GIVEN** each daemon setting
- **WHEN** a planning orchestrator launches
- **THEN** it runs in plan mode

### Requirement: Detection of plan mode
An agent SHALL count as offering plan mode when it offers a session mode with
the id `plan`. The runtime finds a configuration option of category `mode` with
the value `plan`, else an ACP session mode with the id `plan`.

#### Scenario: A session mode alone
- **GIVEN** an agent with no mode option and a `plan` session mode
- **WHEN** the runtime sets plan mode
- **THEN** it puts the session in that session mode

### Requirement: Launches with plan mode
The launch file SHALL carry `planMode`. The launcher sets it for every
orchestrator launch whose goal is in `planning`: a spawn, a respawn, a resume,
and a switch to another agent.

#### Scenario: A plan mode launch
- **WHEN** the launcher makes a launch for a planning orchestrator
- **THEN** the launch file tells the runtime

#### Scenario: A resume and a switch
- **GIVEN** a planning orchestrator
- **WHEN** it resumes, or switches to another agent
- **THEN** it is put in plan mode again

### Requirement: Launches without plan mode
The launcher SHALL never set `planMode` for a column's agent, a pull request
session, or an orchestrator of a goal out of `planning`.

#### Scenario: A column agent
- **WHEN** a column agent launches
- **THEN** it gets no `plan` mode call

#### Scenario: An active goal
- **WHEN** the orchestrator of an active goal launches
- **THEN** it gets no `plan` mode call

### Requirement: Order of the plan mode call
With `planMode`, the runtime SHALL set `plan` after the pins (see "Model
option") and before the first prompt.

#### Scenario: The first prompt
- **GIVEN** a planning orchestrator with a model pin
- **WHEN** it launches
- **THEN** `plan` is set after the pin and before the first prompt

### Requirement: Call that sets plan mode
The runtime SHALL set plan mode with `session/set_config_option` on the mode
option, else with `session/set_mode`.

#### Scenario: A mode option
- **GIVEN** an agent with a mode option
- **WHEN** plan mode is set
- **THEN** the call is `session/set_config_option`

### Requirement: Agent without plan mode
An agent that offers no plan mode, such as Codex, SHALL get no mode call.

#### Scenario: No plan mode
- **GIVEN** an agent without a plan mode
- **WHEN** a planning orchestrator launches
- **THEN** it gets no `plan` mode call

### Requirement: Refused plan mode
A refused or failed plan mode call SHALL NOT stop the launch: the session runs
in the agent's own mode.

#### Scenario: A refused call
- **GIVEN** an agent that refuses `plan`
- **WHEN** the orchestrator launches
- **THEN** the session runs in the agent's own mode

### Requirement: Event of a refused plan mode
For a refused or failed plan mode call, a `session.pin_fallback` event SHALL
name the option `mode`, the value `plan`, the mode the agent runs in, and the
reason.

#### Scenario: The record of a refusal
- **GIVEN** a refused plan mode call
- **WHEN** the launch goes on
- **THEN** the event says why

### Requirement: Mode after the approval
When the user approves the plan document (`plan-documents`, "Approval as the
only start of a plan"), the daemon SHALL set the live session back to the mode
it ran in before `plan`. Where that mode is unknown or is `plan`, it uses
`default`, else the first offered mode that is not `plan`.

#### Scenario: An approval
- **GIVEN** an orchestrator that was in `code` before `plan`
- **WHEN** the user approves the plan
- **THEN** it goes back to `code`

#### Scenario: A session that was already planning
- **GIVEN** an orchestrator that was already in `plan`
- **WHEN** the user approves the plan
- **THEN** it goes back to `default`

#### Scenario: An unknown mode
- **GIVEN** a mode before `plan` that is unknown
- **WHEN** the user approves the plan
- **THEN** it ends in `default`

### Requirement: Mode call of an approval
The mode call of an approval SHALL go out on its own task, because the session
can be inside a turn.

#### Scenario: An approval during a turn
- **GIVEN** an orchestrator inside a turn
- **WHEN** the user approves
- **THEN** the approval does not wait for the turn

### Requirement: Failed mode call of an approval
A failed mode call of an approval SHALL be logged.

#### Scenario: A failure
- **WHEN** the mode call of an approval fails
- **THEN** the failure is logged

### Requirement: Approval during a launch
A launch of that orchestrator that is under way at the moment of an approval
SHALL set `plan` and then end it itself.

#### Scenario: An approval during a launch
- **GIVEN** a planning orchestrator that is launching
- **WHEN** the user approves the plan
- **THEN** the launch ends plan mode too

### Requirement: ExitPlanMode of a planning orchestrator
While the goal is in `planning`, the daemon SHALL answer the orchestrator's
permission request for `ExitPlanMode` with the agent's rejecting option. This
applies in `auto`, `ask`, `learn` and `ai`, and before every permission mode.

#### Scenario: Every permission mode
- **GIVEN** a planning orchestrator in any permission mode
- **WHEN** it asks for `ExitPlanMode`
- **THEN** the request is refused

### Requirement: Record of a refused ExitPlanMode
The request and the reply of a refused `ExitPlanMode` SHALL be recorded as
`permission_request` and `permission.replied`, with `decided_by` `plan`.

#### Scenario: The record
- **WHEN** the daemon refuses `ExitPlanMode`
- **THEN** both events have `decided_by` `plan`

### Requirement: ExitPlanMode out of planning
Out of `planning`, the permission mode SHALL answer `ExitPlanMode` as any other
tool.

#### Scenario: An active goal
- **GIVEN** a session out of planning
- **WHEN** it asks for `ExitPlanMode`
- **THEN** the permission mode answers it

### Requirement: Turn file of an earlier release
A relay turn file that an earlier release wrote SHALL still load.

#### Scenario: An agent message turn file
- **GIVEN** a turn file of an agent message
- **WHEN** the daemon loads it
- **THEN** it loads with no delivery

### Requirement: Unknown delivery or prompt kind
A delivery or a prompt kind that this build does not know, such as an agent
message (`posts-to-a-session`), SHALL load as none. The turn keeps its prompt
and has nothing to claim.

#### Scenario: A known delivery
- **GIVEN** a turn file with a delivery and a kind that this build knows
- **WHEN** it loads
- **THEN** both are kept

### Requirement: Session state of an agent
The runtime SHALL keep the session state that the agent reports, and reads each
update as raw JSON.

#### Scenario: A reported state
- **GIVEN** an agent that reports modes, options, a title, a cost and commands
- **WHEN** the reports arrive
- **THEN** the session keeps them

### Requirement: Session state capabilities
`initialize` SHALL advertise `clientCapabilities.plan: {}`, `session.notices:
{}` and `session.compaction: {}`. The typed schema still marks `plan` as
unstable, so the runtime adds it to the request's JSON.

#### Scenario: The handshake
- **WHEN** the runtime sends `initialize`
- **THEN** it advertises plans, notices and compaction

### Requirement: Plan update event
The runtime SHALL store `plan_update` as `plan_update` with `{session_id,
plan}`. `plan` is `{type: "items", plan_id, entries}` or `{type: "markdown",
plan_id, content, path}`. A plan of another type is stored as the agent sent it.

#### Scenario: Two plan shapes
- **WHEN** the agent sends an items plan and a markdown plan
- **THEN** both are stored under their own kind

### Requirement: Removed plan event
The runtime SHALL store `plan_removed` as `plan_removed` with `{session_id,
plan_id}`.

#### Scenario: A removed plan
- **WHEN** the agent removes a plan
- **THEN** `plan_removed` is stored

### Requirement: Notice event
The runtime SHALL store `notice` as `notice` with `{session_id, severity, title,
description}`.

#### Scenario: A notice
- **WHEN** the agent sends a notice
- **THEN** it is stored with its fields
- **AND** the trajectory shows it as a note

### Requirement: Compaction summary chunk
A `compaction_summary_chunk` SHALL go live alone as `compaction_summary_chunk`
with `{session_id, compaction_id, content}`.

#### Scenario: A chunk
- **GIVEN** an open trajectory stream
- **WHEN** a summary chunk arrives
- **THEN** it goes live and is not stored

### Requirement: Summary of a compaction
The runtime SHALL add the content of a summary chunk to the summary of that
compaction.

#### Scenario: Two chunks
- **WHEN** two summary chunks arrive for one compaction
- **THEN** the summary holds both

#### Scenario: A whole summary
- **GIVEN** a compaction with summary chunks
- **WHEN** an update gives a whole summary
- **THEN** it replaces the chunks

### Requirement: Compaction update event
The runtime SHALL store `compaction_update` as `compaction_update` with
`{session_id, compaction_id, status, summary, error}`. `summary` is the whole
summary so far.

#### Scenario: A stored compaction
- **GIVEN** a compaction with two summary chunks
- **WHEN** a `compaction_update` arrives
- **THEN** the stored event holds the whole summary

### Requirement: Patch of a compaction update
A `summary` or `error` in a compaction update SHALL be a patch: an omitted one
keeps its value, null clears it, and a value replaces it.

#### Scenario: A null summary
- **GIVEN** a compaction with a summary
- **WHEN** an update sets `summary` to null
- **THEN** the summary is cleared

### Requirement: Compactions after a relay reconnect
A relay reconnect (see "Relay pane with tmux" and "Relay pane with herdr") SHALL
fold the retained frames of completed turns into each compaction before it
handles a later update.

#### Scenario: A reconnect
- **GIVEN** a compaction with earlier summary chunks
- **WHEN** the daemon reconnects and a later update arrives
- **THEN** the summary keeps the earlier chunks

### Requirement: Mode update event
The runtime SHALL store `current_mode_update` as `mode_update` with
`{session_id, current_mode_id}`.

#### Scenario: A mode change
- **WHEN** the agent sends `current_mode_update`
- **THEN** `mode_update` is stored

### Requirement: Display state of a session
The session row SHALL keep a display state:

```
{mode {current_id, available}, config_options, title,
 cost {amount, currency}, commands, steering,
 prompt_capabilities {image, embedded_context}}
```
"Steering in the display state" sets `steering`, and "Prompt capabilities in the
display state" sets `prompt_capabilities`. Each mode, option and command is the
ACP JSON.

#### Scenario: A full report
- **GIVEN** an agent that reports modes, options, a title, a cost and commands
- **WHEN** the reports arrive
- **THEN** the display state holds them

### Requirement: Display state across a restart
The display state SHALL be in the store, so it survives a daemon restart.

#### Scenario: A reopened store
- **GIVEN** a session with a display state
- **WHEN** the store is opened again
- **THEN** the state is still there

### Requirement: Read of no reported state
A read of the reported display state SHALL give none where the current launch
has reported none, so a reader tells an empty report from no report.

#### Scenario: An empty report
- **GIVEN** a launch that reported an empty state
- **WHEN** the state is read
- **THEN** it is told from no report

### Requirement: Opening state of a launch
A launch SHALL write the modes and the options that the session opened with,
after the pins (see "Model option") and the plan mode (see "Order of the plan
mode call").

#### Scenario: A new launch
- **WHEN** a launch opens a session
- **THEN** the display state starts from its modes and options

### Requirement: Mode change before the first write
A mode change that the agent reported before the opening write SHALL keep its
mode.

#### Scenario: An early mode change
- **GIVEN** a mode change before the first write of a launch
- **WHEN** the launch writes its opening state
- **THEN** the changed mode stays

### Requirement: No setup write on a reconnect
A relay reconnect SHALL write nothing at setup, since its setup answers are the
relay's record and the state has moved past them.

#### Scenario: A reconnect
- **GIVEN** a session whose options have changed
- **WHEN** the daemon reconnects
- **THEN** the reported options stay

### Requirement: Updates that change the display state
`current_mode_update`, `config_option_update`, the `title` of a
`session_info_update`, the `cost` of a `usage_update` and
`available_commands_update` SHALL change the display state.

#### Scenario: A title update
- **WHEN** a `session_info_update` carries a `title`
- **THEN** the display state has that title

### Requirement: Options after a model switch
A model switch SHALL write to the display state the options of the last
`session/set_config_option` answer that carried options, whatever the daemon's
own copy holds.

#### Scenario: Options equal to the opening ones
- **GIVEN** a switch whose answer matches the options the session opened with
- **WHEN** the switch ends
- **THEN** those options are written

### Requirement: Options after a refused switch
A refused switch SHALL leave the options that the agent reported.

#### Scenario: A refused switch
- **GIVEN** reported options
- **WHEN** a switch is refused
- **THEN** the options stay

### Requirement: Live display state change
Each change of the display state SHALL go live as `display_state_update` with
`{session_id}` and the fields that changed.

#### Scenario: A change
- **GIVEN** an open trajectory stream
- **WHEN** the title changes
- **THEN** it gets `display_state_update` with the title

### Requirement: Display state of one launch
The display state SHALL belong to one launch. Once the row names another launch,
the earlier launch's state reads as empty, also where the new launch ends before
it writes.

#### Scenario: A new launch that writes nothing
- **GIVEN** a session with a display state
- **WHEN** a new launch ends before it writes
- **THEN** the state reads as empty

### Requirement: First write of a new launch
The first write of a new launch to the display state SHALL start from an empty
state.

#### Scenario: A first write
- **GIVEN** the state of an earlier launch
- **WHEN** the new launch first writes
- **THEN** it starts from empty

### Requirement: Write from a replaced launch
A write to the display state from a launch that the session has replaced SHALL
change nothing.

#### Scenario: A late write
- **GIVEN** a session with a new launch
- **WHEN** the replaced launch writes
- **THEN** the state does not change

### Requirement: Subagent update and the display state
An update from a subagent (see "Child updates on the parent session") SHALL
never change the display state.

#### Scenario: A child's updates
- **WHEN** a child sends session state updates
- **THEN** the display state does not change

### Requirement: Mode update of a child
A child's `mode_update` SHALL be stored with its `subagent` field.

#### Scenario: A child mode change
- **WHEN** a child changes its mode
- **THEN** `mode_update` carries the `subagent` field

### Requirement: Default mode of Claude
A session of `claude-acp` SHALL run in its agent's `default` mode, whatever mode
the user's Claude settings name. In `auto`, where Claude's agent starts without
such a setting, it approves calls itself, and the repository's permission mode
(see "Permission mode of a session") never sees them.

#### Scenario: Settings that name auto
- **GIVEN** Claude settings that name `auto`
- **WHEN** a `claude-acp` session launches
- **THEN** it runs in `default`

### Requirement: Call that sets the default mode
For `claude-acp`, after the pins and before the plan mode (see "Order of the
plan mode call"), the runtime SHALL set `default` on a spawn and on a resume,
where the agent offers it and runs in another mode. It sets it as it sets `plan`
(see "Call that sets plan mode").

#### Scenario: A launch and a resume
- **GIVEN** Claude in another mode
- **WHEN** it launches, and later resumes
- **THEN** it is put in `default` each time

#### Scenario: A session mode
- **GIVEN** Claude with session modes and no mode option
- **WHEN** it launches
- **THEN** it is put in `default`

#### Scenario: Already in default
- **GIVEN** Claude that runs in `default`
- **WHEN** it launches
- **THEN** it gets no mode change

### Requirement: Planning orchestrator after the approval
A planning Claude orchestrator SHALL go back to `default` when the user approves
the plan.

#### Scenario: An approval
- **GIVEN** a planning Claude orchestrator
- **WHEN** the user approves the plan
- **THEN** it ends in `default`

### Requirement: Event of a refused default mode
A `session.pin_fallback` event SHALL name a refused or failed call that sets
`default`, as for plan mode (see "Event of a refused plan mode").

#### Scenario: A refusal
- **GIVEN** an agent that refuses `default`
- **WHEN** the launch goes on
- **THEN** the refusal is recorded

### Requirement: Refused default mode in auto
In a repository whose permission mode is `auto`, the launch SHALL go on after a
refused or failed `default` mode call.

#### Scenario: Auto repository
- **GIVEN** a repository in `auto` and a refused `default`
- **WHEN** the session launches
- **THEN** it runs

### Requirement: Claude left in another mode where the repository decides
In `ask`, `learn` and `ai`, the launch SHALL end with a `session.error` before
its first prompt where the `claude-acp` agent stays in another mode, also where
it does not offer `default`: it would approve calls that the repository decides.

#### Scenario: Claude left in auto
- **GIVEN** a repository in `ask` and a Claude that stays in `auto`
- **WHEN** it launches
- **THEN** it gets no prompt and the session ends with an error

### Requirement: Agent that reports no mode
A `claude-acp` launch SHALL NOT end because the agent reports no mode.

#### Scenario: No mode report
- **GIVEN** a Claude agent that reports no mode
- **WHEN** it launches
- **THEN** the launch goes on

### Requirement: Recorded default mode choice
The retained launch SHALL record whether to set `default`, as `default_mode`.

#### Scenario: A new launch
- **WHEN** a `claude-acp` launch is retained
- **THEN** it has `default_mode`

### Requirement: Launch of an earlier release
A launch of an earlier release has no `default_mode` and SHALL get no call that
sets `default`, because a relay reconnect repeats the setup that the relay
recorded.

#### Scenario: An old launch
- **GIVEN** a retained launch of an earlier release
- **WHEN** it reconnects
- **THEN** it sets no default mode

### Requirement: No default mode call for another agent
No other agent SHALL get the call that sets `default`.

#### Scenario: Codex
- **WHEN** a Codex session launches
- **THEN** it gets no default mode call

### Requirement: Login methods
The runtime SHALL keep the login methods from `initialize.authMethods`.

#### Scenario: Advertised methods
- **GIVEN** an agent with login methods
- **WHEN** the handshake ends
- **THEN** the runtime keeps them

### Requirement: Call that needs a login
A call refused with ACP error `-32000` SHALL wait for login and keep the session
live.

#### Scenario: A refused setup call
- **GIVEN** an agent that refuses its setup with `-32000`
- **WHEN** the session launches
- **THEN** it waits for login and stays live

### Requirement: Login in the session state
The trajectory's session state SHALL carry `login: {methods: [{id, name,
description, kind, command}]}` during the wait. Outside the wait, `login` is
null.

#### Scenario: A wait
- **GIVEN** a session that waits for login
- **WHEN** the trajectory is read
- **THEN** `login` has the methods

#### Scenario: No wait
- **GIVEN** a session that does not wait
- **WHEN** the trajectory is read
- **THEN** `login` is null

### Requirement: Discovery of an agent that needs a login
Discovery SHALL leave the agent available if its catalog request needs login.

#### Scenario: A probe
- **GIVEN** an agent whose catalog request returns `-32000`
- **WHEN** discovery probes it
- **THEN** the agent stays available

### Requirement: Login attention
The runtime SHALL raise the attention item of a login (`needs-attention`, "Item
of a session that waits for login").

#### Scenario: A wait for login
- **WHEN** a session starts to wait for login
- **THEN** the attention item is raised

### Requirement: Login request
`POST /v1/sessions/{id}/console/login` SHALL accept `{method_id}` and return
`204` when the request is queued.

#### Scenario: A request
- **GIVEN** a session that waits for login
- **WHEN** the client posts a method id
- **THEN** the answer is `204`

### Requirement: Refused login request
The login route SHALL return `404` for a missing session and `409` when no login
can start with that request.

#### Scenario: A missing session
- **WHEN** the client posts to a session that does not exist
- **THEN** the answer is `404`

#### Scenario: No login to start
- **GIVEN** a session that waits for no login
- **WHEN** the client posts a method id
- **THEN** the answer is `409`

### Requirement: Agent login method
An agent method SHALL send ACP `authenticate` with that method id.

#### Scenario: An agent method
- **GIVEN** a wait with an agent method
- **WHEN** the client picks it
- **THEN** the runtime sends `authenticate`

### Requirement: Retry after a successful login
A successful answer to `authenticate` SHALL retry the blocked call.

#### Scenario: A successful login
- **GIVEN** a blocked setup request
- **WHEN** `authenticate` succeeds
- **THEN** the same setup request runs again

### Requirement: Reason of a failed login
A failed answer to `authenticate` SHALL record its reason in
`session.login_required`.

#### Scenario: A failed login
- **WHEN** `authenticate` fails
- **THEN** `session.login_required` has the reason

### Requirement: Wait after a failed login
A failed answer to `authenticate` SHALL keep the session waiting.

#### Scenario: A failed login
- **WHEN** `authenticate` fails
- **THEN** the session still waits for login

### Requirement: Terminal login method
A terminal method SHALL show the command for the user to run on the session's
host.

#### Scenario: A terminal method
- **GIVEN** a wait with a terminal method
- **WHEN** the state is read
- **THEN** it shows the command

### Requirement: Environment of a terminal login command
The command of an ACP `terminal` method SHALL carry the environment of the
agent's registry entry. The method's own value wins over the same name.

#### Scenario: An entry with environment
- **GIVEN** a registry entry with an environment variable
- **WHEN** a terminal command is shown
- **THEN** it carries that variable

### Requirement: Login route for a terminal method
For terminal methods the login route SHALL return `409`.

#### Scenario: A terminal method id
- **GIVEN** a wait with a terminal method
- **WHEN** the client posts its id
- **THEN** the answer is `409`

### Requirement: No login command by the daemon
The daemon SHALL run no login command.

#### Scenario: A terminal login
- **WHEN** the user picks a terminal method
- **THEN** the daemon runs no command

### Requirement: Retry with a null method
A null method id SHALL retry the blocked call after the user logs in.

#### Scenario: A null retry
- **GIVEN** a user who logged in at a terminal
- **WHEN** the client posts a null method id
- **THEN** the blocked call runs again

### Requirement: Prompt retry after a login
Retrying a prompt SHALL keep its text and turn.

#### Scenario: A blocked prompt
- **GIVEN** a prompt that login blocks
- **WHEN** the client retries it
- **THEN** the same prompt and turn run

### Requirement: Console input during a login wait
Console input SHALL be refused with `409` during a login wait.

#### Scenario: Input
- **GIVEN** a session that waits for a login
- **WHEN** input is posted
- **THEN** it answers `409`

### Requirement: Model switch during a login wait
A model switch on the same agent SHALL be refused with `409` during a login
wait.

#### Scenario: A switch
- **GIVEN** a session that waits for a login
- **WHEN** its model is switched on the same agent
- **THEN** it answers `409`

### Requirement: Login request of a worker session
The source SHALL forward the login request for a worker session.

#### Scenario: A pick
- **GIVEN** a session on a worker
- **WHEN** a login is posted on the source
- **THEN** the worker gets it

### Requirement: Login state of a worker session
The source SHALL forward the trajectory state for a worker session.

#### Scenario: A waiting worker
- **GIVEN** a worker session that waits for a login
- **WHEN** the source's trajectory is read
- **THEN** it holds `login`

### Requirement: Change of a live session setting
A user SHALL be able to change the mode and the config options of a live session
with `POST /v1/sessions/{id}/config`, body `{option_id, value}`. A null
`option_id` names the mode.

#### Scenario: A chosen option
- **GIVEN** a live session
- **WHEN** the user posts an option and a value
- **THEN** the option goes to the agent
- **AND** the value shows once the agent confirms it

### Requirement: Only the user changes a setting
Only the user SHALL call `POST /v1/sessions/{id}/config`: an agent session gets
`403`. A mode decides which calls the agent approves by itself.

#### Scenario: An agent session
- **WHEN** an agent session posts a choice
- **THEN** it gets `403`

### Requirement: Terminal choice of an agent session
The console of `GET /v1/sessions/{id}/console/terminal` SHALL refuse the choice
of an agent session too, also through the source of a far task (`hosts`).

#### Scenario: A choice through the terminal
- **GIVEN** an agent session on the terminal
- **WHEN** it chooses a mode
- **THEN** it is refused

#### Scenario: A far task
- **GIVEN** the source terminal of a worker session
- **WHEN** an agent session chooses a mode
- **THEN** it is refused

### Requirement: Boolean config option
The client SHALL advertise boolean config options.

#### Scenario: Initialize
- **WHEN** the daemon sends `initialize`
- **THEN** it advertises boolean options

### Requirement: Values of a boolean config option
A boolean config option SHALL take the values `true` and `false`, and the agent
gets a boolean value.

#### Scenario: A choice
- **WHEN** the user sets `true`
- **THEN** the agent gets a boolean

### Requirement: Answer of a setting change
The daemon SHALL answer `202` to a change of a live session setting.

#### Scenario: An accepted change
- **WHEN** the user posts a valid choice
- **THEN** the answer is `202`

### Requirement: Refused setting change
A change for a session with no running agent, for an option the agent does not
offer, or to a value it does not offer SHALL get `409`.

#### Scenario: A value not offered
- **GIVEN** an agent that offers only some values
- **WHEN** the user posts another value
- **THEN** the answer is `409`

### Requirement: Choice of an option
A choice of an option SHALL go to the agent as `session/set_config_option`.

#### Scenario: An option choice
- **WHEN** the user chooses an option value
- **THEN** the agent gets `session/set_config_option`

### Requirement: Choice of a mode
A mode SHALL go as `session/set_config_option` to the option of category `mode`
that offers the value. With no such option, it goes as `session/set_mode`.

#### Scenario: A mode option
- **GIVEN** an agent with a mode option
- **WHEN** the user chooses a mode
- **THEN** it goes as `session/set_config_option`

#### Scenario: Modes only
- **GIVEN** an agent with session modes only
- **WHEN** the user chooses a mode
- **THEN** it goes as `session/set_mode`

### Requirement: Choice that the agent no longer offers
An option, a value or a mode that the agent no longer offers when the choice
goes out SHALL be refused with that reason.

#### Scenario: A dropped option
- **GIVEN** a queued choice of an option the agent dropped
- **WHEN** it goes out
- **THEN** it is refused and sets no mode

#### Scenario: A dropped value
- **GIVEN** a queued value the option no longer offers
- **WHEN** it goes out
- **THEN** it is refused and not sent

### Requirement: Shown mode after a mode option update
A `config_option_update` that moves the option of category `mode` SHALL move
`mode.current_id` too, where the modes hold the value.

#### Scenario: A mode option change
- **WHEN** the agent moves its mode option
- **THEN** the shown mode moves

### Requirement: Queue of a choice
The choice SHALL wait in the queue of a model switch, ahead of the next prompt,
so a choice made during a turn goes out when the turn ends.

#### Scenario: A choice during a turn
- **GIVEN** a running turn
- **WHEN** the user makes a choice
- **THEN** it is pending until the turn ends

### Requirement: Choices in the display state
The display state (see "Display state of a session") SHALL hold `choices`, each
`{id, option_id, value, error}`. A choice with no `error` is pending.

#### Scenario: A pending choice
- **WHEN** the user makes a choice during a turn
- **THEN** `choices` holds it with no `error`

### Requirement: Confirmed choice
A confirmed choice SHALL leave the list, and its value shows in `config_options`
or `mode`.

#### Scenario: A confirmation
- **GIVEN** a pending choice
- **WHEN** the agent confirms it
- **THEN** it leaves `choices` and shows in the options

### Requirement: Refused choice
A refused choice SHALL stay with the reason.

#### Scenario: A refusal
- **WHEN** the agent refuses a value
- **THEN** the choice stays with the reason

### Requirement: Value after a refused choice
After a refused choice the old value SHALL stay.

#### Scenario: A refusal
- **WHEN** the agent refuses a value
- **THEN** the current value does not change

### Requirement: Replaced choice
A new choice of the same setting SHALL replace the earlier choice of that
setting.

#### Scenario: A second choice
- **GIVEN** a choice of a setting in the list, refused or pending
- **WHEN** the user chooses the same setting again
- **THEN** the new choice replaces it

### Requirement: Pending choices after a reconnect
A daemon that reconnects to a relay SHALL drop the pending choices, whose queue
went with the old daemon.

#### Scenario: A reconnect
- **GIVEN** a pending choice
- **WHEN** the daemon reconnects
- **THEN** the choice is dropped

### Requirement: Pins after a choice
A choice SHALL change no pin and no staffing (`models-effort-and-pins`). The
next launch runs on the pin.

#### Scenario: A chosen model
- **GIVEN** a session with a model pin
- **WHEN** the user chooses another option value
- **THEN** the pin and the staffing stay

### Requirement: Chosen mode after the approval
A mode the user chose SHALL stay after the approval (see "Mode after the
approval").

#### Scenario: A user mode at approval
- **GIVEN** a planning orchestrator whose mode the user chose
- **WHEN** the user approves the plan
- **THEN** the chosen mode stays

### Requirement: Seat brief for a chosen model
A new model SHALL read the seat brief again, as after a switch.

#### Scenario: A model choice
- **GIVEN** an agent that takes no system prompt
- **WHEN** the user chooses a new model
- **THEN** its next prompt carries the seat brief

### Requirement: Input sent now during a turn
Console input with `delivery: "now"` (`sessions-terminals-and-logs`, "Console
input sent now") SHALL reach a turn that runs. The adapters take it through the
extension `_session/steering`.

#### Scenario: A steering agent
- **GIVEN** a running turn on an agent that steers
- **WHEN** the user sends input now
- **THEN** the turn takes the message
- **AND** there is one stored message in its place and one turn

### Requirement: Steering support
The runtime SHALL read `_meta.steering.supported` from the `initialize` result.
Only `true` turns steering on.

#### Scenario: A false value
- **GIVEN** an agent whose `_meta.steering.supported` is not `true`
- **WHEN** the runtime reads it
- **THEN** steering stays off

### Requirement: Steering in the display state
The display state SHALL keep the steering value as `steering`, so a relay
reconnect reads the last one.

#### Scenario: A reconnect
- **GIVEN** a session that steers
- **WHEN** the daemon reconnects
- **THEN** it reads `steering` from the display state

### Requirement: Steering request
An agent that steers SHALL get `_session/steering` with `{sessionId, prompt,
_meta: {steering: {idleBehavior: "promptRequired"}}}`. `prompt` is the text and
its attachments (see "Attachments of console input"), with no seat brief.

#### Scenario: A request
- **GIVEN** an agent that takes no system prompt
- **WHEN** a steering request goes out
- **THEN** its `prompt` has no seat brief

### Requirement: One steering request at a time
One steering request SHALL be out at a time, so the messages keep their order.

#### Scenario: Two messages
- **GIVEN** two messages sent now
- **WHEN** the first request is out
- **THEN** the second waits for its answer

### Requirement: Message that the turn takes
The outcome `injected` or `startedNewTurn` SHALL store the message as
`user_message` with `{session_id, content, text, source: "console"}`.

#### Scenario: An injected message
- **WHEN** the steering outcome is `injected`
- **THEN** `user_message` is stored with source `console`

### Requirement: Order of a steered message
The run of text before a steered message SHALL end first (see "End of a run").

#### Scenario: A streaming answer
- **WHEN** a message steers during a run
- **THEN** the run ends before the message

### Requirement: Store of a steered message
The runtime SHALL store a steered message before it reads the agent's next
message.

#### Scenario: Next text
- **WHEN** the agent sends more text after the message
- **THEN** the message is stored before it

### Requirement: One record of a steered message
The `user_message` event SHALL be the one record of the message: a live
`user_message_chunk` that echoes it is dropped.

#### Scenario: An echo
- **WHEN** the agent echoes the injected message as a `user_message_chunk`
- **THEN** the echo is dropped

### Requirement: Steering that needs a prompt
The outcome `promptRequired` SHALL make the message the next prompt.

#### Scenario: A prompt required
- **WHEN** the steering outcome is `promptRequired`
- **THEN** the message is sent as the next prompt

### Requirement: Failed steering message
The outcome `failed`, another outcome, or another error than `-32601` SHALL make
the message the next prompt.

#### Scenario: A refused message
- **WHEN** the agent refuses the message
- **THEN** it heads the queue

### Requirement: Notice of failed steering
The outcome `failed`, another outcome, or another error than `-32601` SHALL
store a `notice` of severity `warning`.

#### Scenario: A refused message
- **WHEN** the agent refuses the message
- **THEN** a warning notice is stored

### Requirement: Agent that does not know steering
The error `-32601` SHALL turn steering off for the session. The runtime then
interrupts, for this message and each later one.

#### Scenario: Method not found
- **WHEN** the steering call returns `-32601`
- **THEN** the runtime interrupts for this message and each later one

#### Scenario: After a reconnect
- **GIVEN** a reconnect to an agent that does not know steering
- **WHEN** the request returns `-32601`
- **THEN** the runtime interrupts

### Requirement: Interrupt for a message
To interrupt, the runtime SHALL cancel the turn (see "Cancel of a running turn")
and make the message the next prompt.

#### Scenario: An interrupt
- **GIVEN** a running turn on an agent without steering
- **WHEN** a message is sent now
- **THEN** the turn is cancelled and the message is the next prompt

### Requirement: Agent without steering
When a message is sent now during a turn, an agent without steering SHALL always
be interrupted.

#### Scenario: No steering
- **GIVEN** an agent without steering
- **WHEN** a message is sent now
- **THEN** the agent is interrupted

### Requirement: Order of the next prompts
A message that waits as the next prompt SHALL go out before every queued prompt.

#### Scenario: A queued prompt
- **GIVEN** a queued prompt and a next prompt
- **WHEN** the turn ends
- **THEN** the next prompt goes first

### Requirement: Order among the next prompts
Several messages that wait as next prompts SHALL keep the order they were sent
in.

#### Scenario: Two messages
- **WHEN** two messages wait as next prompts
- **THEN** they go out in the order sent

### Requirement: Message of one turn
A message SHALL act only on the turn it was sent in.

#### Scenario: A message of an ended turn
- **GIVEN** a message sent in a turn that ended
- **WHEN** the next turn runs
- **THEN** the message does not steer or cancel it

### Requirement: Message that its turn did not take
A message that the turn did not take before it ended SHALL wait as a next
prompt.

#### Scenario: A turn that ends first
- **WHEN** the turn ends before it takes the message
- **THEN** the message goes as the next prompt

### Requirement: No later effect of an untaken message
A message that the turn did not take SHALL neither steer nor cancel a later
turn.

#### Scenario: A later turn
- **GIVEN** an untaken message
- **WHEN** a later turn runs
- **THEN** the message does not steer or cancel it

### Requirement: Login block and new messages
A prompt that login blocks (see "Call that needs a login") SHALL take no more
messages.

#### Scenario: A login wait
- **GIVEN** a prompt that login blocks
- **WHEN** a message is sent now
- **THEN** the prompt does not take it

### Requirement: Messages that a login block did not take
The messages that a prompt blocked by login did not take SHALL wait as next
prompts, behind the prompt that is retried.

#### Scenario: A login wait
- **GIVEN** messages sent now at a login wait
- **WHEN** the user logs in
- **THEN** the blocked prompt runs first and the messages follow

### Requirement: Turn end with a steering request out
A turn that ends with a steering request still out SHALL wait for its answer up
to the steering answer limit (5 seconds), before its `stop`.

#### Scenario: A slow answer
- **GIVEN** a steering request that is out
- **WHEN** the turn's response arrives
- **THEN** the `stop` waits for the answer

### Requirement: Steering request with no answer
A steering request with no answer within the steering answer limit SHALL count
as `failed`.

#### Scenario: No answer
- **GIVEN** a steering request with no answer
- **WHEN** the limit passes
- **THEN** the message heads the queue after the turn

### Requirement: Late steering answer
The runtime SHALL ignore an answer to a steering request after the steering
answer limit, so an agent that takes the message but answers after the limit
gets it twice.

#### Scenario: An answer after the limit
- **GIVEN** a request past its limit
- **WHEN** the answer arrives
- **THEN** the runtime ignores it

### Requirement: Steering requests after a relay reconnect
A relay reconnect SHALL take up each request of the turn that is not over, in
order. The same outcomes and the same limit apply, so each message is stored
once, in its place, or is the next prompt.

#### Scenario: A reconnect
- **GIVEN** two steering requests in flight
- **WHEN** the relay reconnects
- **THEN** both are taken up in order

### Requirement: No second steering request after a reconnect
A relay reconnect SHALL send no steering request again.

#### Scenario: A reconnect
- **GIVEN** a steering request in flight
- **WHEN** the relay reconnects
- **THEN** it is not sent a second time

### Requirement: Answer of an earlier turn
The runtime SHALL ignore an answer to a request of an earlier turn.

#### Scenario: A request of an earlier turn
- **GIVEN** a reconnect with a request of an earlier turn
- **WHEN** its answer arrives
- **THEN** the runtime ignores it
- **AND** it sends no message of that turn again

### Requirement: Queue after a daemon restart
The queue SHALL NOT survive a daemon restart, and neither does a message that
interrupted a turn or whose turn ended before it went out.

#### Scenario: A restart
- **GIVEN** a message that waits as a next prompt
- **WHEN** the daemon restarts
- **THEN** the message is gone

### Requirement: No steering for daemon input
A step briefing, a post, news and a scheduler nudge SHALL never steer.

#### Scenario: A queued input and a daemon prompt
- **GIVEN** a running turn
- **WHEN** a daemon prompt or a queued input arrives
- **THEN** it does not steer

### Requirement: Attachments of console input
Console input MAY carry `attachments` (`sessions-terminals-and-logs`,
"Attachments of a console input"). Each one SHALL go to the agent as an ACP
content block that the agent supports.

#### Scenario: An attachment
- **GIVEN** console input with an attachment
- **WHEN** it goes out
- **THEN** the agent gets a content block for it

### Requirement: Prompt capabilities
The runtime SHALL read `agentCapabilities.promptCapabilities` from the
`initialize` result of each launch.

#### Scenario: A new launch
- **WHEN** a launch initializes
- **THEN** the runtime reads its prompt capabilities

### Requirement: Prompt capabilities in the display state
The display state SHALL keep `image` and `embeddedContext` as
`prompt_capabilities`. An absent one is false.

#### Scenario: The session state
- **GIVEN** an agent with `image` and no `embeddedContext`
- **WHEN** the state is read
- **THEN** `image` is true and `embedded_context` is false

### Requirement: Order of the attachment blocks
The attachment blocks SHALL follow the text block, in the order of the list. An
input with attachments and no text sends no text block.

#### Scenario: An image with text
- **GIVEN** a queued input with text and an image
- **WHEN** it goes out
- **THEN** the image comes after the text and shows in the trajectory

#### Scenario: An image with no text
- **WHEN** an input has an image and no text
- **THEN** no text block is sent

### Requirement: Image attachment
An image SHALL go as `image`.

#### Scenario: An image
- **GIVEN** an agent with `image`
- **WHEN** an image is attached
- **THEN** it goes as an `image` block

### Requirement: Image for an agent without images
An agent without `image` SHALL refuse an input with an image.

#### Scenario: No image capability
- **GIVEN** an agent without `image`
- **WHEN** an image is attached
- **THEN** the input is refused

### Requirement: Embedded file
A file within the embed limits (see "Limits of an embedded file") SHALL go as
`resource`, with its text and its `file:` URI, where the agent has
`embeddedContext`.

#### Scenario: A text file
- **WHEN** a file is attached for an agent with `embeddedContext`
- **THEN** the block is a `resource` with its text

### Requirement: Limits of an embedded file
An embedded file MUST be UTF-8 text of at most 256 KiB, with no NUL byte.

#### Scenario: A binary file
- **WHEN** a file with a NUL byte is attached
- **THEN** it does not go as `resource`

### Requirement: Linked file
Every file that is not an image and does not go as `resource`, and each
directory, SHALL go as `resource_link` with its path as `name`, its `file:` URI,
and the `size` of a file.

#### Scenario: A file that cannot be embedded
- **GIVEN** a large file or a binary file
- **WHEN** it is attached
- **THEN** it goes as `resource_link`

#### Scenario: No embedded context
- **GIVEN** an agent without `embeddedContext`
- **WHEN** a file is attached
- **THEN** it is linked

### Requirement: Read of an attached file
The daemon that runs the agent SHALL read the file when it accepts the input. A
later change of the file does not change a queued input.

#### Scenario: A change after the input
- **GIVEN** a queued input with a file
- **WHEN** the file changes before it goes out
- **THEN** the agent gets the old content

### Requirement: Blocks of a queued input
The attachment blocks SHALL stay with the input while it is queued, when it
steers, when it becomes the next prompt (see "Interrupt for a message"), and
through a relay reconnect.

#### Scenario: A steered message
- **GIVEN** a message with attachments that steers
- **WHEN** the turn takes it
- **THEN** it carries its attachments

#### Scenario: A next prompt
- **GIVEN** a message with attachments that becomes the next prompt
- **WHEN** it goes out
- **THEN** it keeps its attachments

#### Scenario: A reconnect
- **GIVEN** a steered message with attachments
- **WHEN** the daemon reconnects
- **THEN** the attachments stay

### Requirement: Stored attachment blocks
`user_prompt_submit` and `user_message` SHALL store the blocks in `content`
after the text.

#### Scenario: A stored prompt
- **GIVEN** a prompt with an attachment
- **WHEN** it is stored
- **THEN** `content` has the text block and then the attachment block

### Requirement: Size limit of attachment blocks
The input limits SHALL keep each attachment block below the 1 MB limit of a
stored block (see "Oversized content block").

#### Scenario: A large input
- **WHEN** the largest accepted attachment is stored
- **THEN** its block is not a placeholder

### Requirement: Queued messages held by the daemon
The daemon SHALL hold each console message that waits behind a turn, not the
console that sent it. A closed console loses no message.

#### Scenario: A closed terminal
- **GIVEN** a queued message of a terminal that closes
- **WHEN** a new terminal opens
- **THEN** the message is still queued and shows on it

### Requirement: Queued list of the display state
Each console message that does not answer a permission SHALL join `queued` of
the display state (see "Display state of a session"), each `{id, text}`, oldest
first. This also applies while the agent starts.

#### Scenario: A queued message
- **GIVEN** a running turn
- **WHEN** a message is sent
- **THEN** it is listed until it goes out once

#### Scenario: A starting agent
- **GIVEN** an agent that starts
- **WHEN** a message is sent
- **THEN** it is listed and goes out once

### Requirement: Queued entries in a console
A console SHALL show each entry of `queued` as queued.

#### Scenario: A console
- **GIVEN** a queued message
- **WHEN** a console shows the session
- **THEN** the message shows as queued

### Requirement: Entry that leaves the queued list
The entry SHALL leave the list when the message goes out as a prompt, or when
the running turn takes it (see "Message that the turn takes").

#### Scenario: A message that the turn takes
- **GIVEN** a queued message that steers
- **WHEN** the turn takes it
- **THEN** its entry leaves the list

### Requirement: Queued messages of an ended session
A session that ends first SHALL store a `notice` of severity `warning` for each
entry, titled `A queued message was not sent`, with its text.

#### Scenario: A session that ends
- **GIVEN** a session with a queued message
- **WHEN** it ends
- **THEN** a warning reports the message as not sent

### Requirement: Queued messages after a reconnect
A daemon that reconnects to a relay SHALL store that warning notice for each
entry, except that of a steering request of the running turn, before the session
takes console input.

#### Scenario: A reconnect
- **GIVEN** a queued message
- **WHEN** the daemon reconnects
- **THEN** it is reported as not sent before new input

### Requirement: Steering entry after a reconnect
A steering request of the running turn SHALL keep its entry after a reconnect.

#### Scenario: A steering request
- **GIVEN** a steering request of the running turn
- **WHEN** the daemon reconnects
- **THEN** its entry stays

### Requirement: Taken message after a reconnect
A request that the turn took SHALL have no entry after a reconnect, also where
another message has its text.

#### Scenario: Two equal texts
- **GIVEN** a taken message and a queued message with the same text
- **WHEN** the daemon reconnects
- **THEN** only the queued one is reported as not sent

### Requirement: Change of a queued message
A user SHALL be able to change each message that waits, by the `id` of its entry
(see "Queued list of the display state").

#### Scenario: A list of messages
- **GIVEN** several queued messages of the user
- **WHEN** the user reads the queue
- **THEN** each has an id to change it by

### Requirement: No entry for daemon messages
A post, a step briefing, news and a scheduler nudge SHALL have no entry, so no
user changes them.

#### Scenario: A daemon prompt in the queue
- **GIVEN** a queued post and a queued user message
- **WHEN** the user lists the queue
- **THEN** it holds the user's message alone

### Requirement: Removal of a queued message
`DELETE /v1/sessions/{id}/console/queue/{message_id}` SHALL take the message
out, and the agent never gets it.

#### Scenario: A removed message
- **GIVEN** a queued message
- **WHEN** the user removes it
- **THEN** the agent never receives it

### Requirement: Answer of a removal
The removal route SHALL answer `{id, text}`.

#### Scenario: A removal answer
- **WHEN** the user removes a message
- **THEN** the answer has its `id` and `text`

### Requirement: Move of a queued message
`POST /v1/sessions/{id}/console/queue/{message_id}/move` with `{position}` SHALL
move the message among the entries, from 0. A position past the end is the last
one.

#### Scenario: A move to the front
- **GIVEN** three queued messages
- **WHEN** the user moves the last one to position 0
- **THEN** it is first

#### Scenario: A position past the end
- **WHEN** the user moves a message to position 100
- **THEN** it is last

### Requirement: Prompt with no entry during a move
A prompt with no entry SHALL keep its place in the queue during a move.

#### Scenario: A move around a post
- **GIVEN** a queued post between two messages
- **WHEN** the user moves a message
- **THEN** the post keeps its place

### Requirement: Send of a queued message
`POST /v1/sessions/{id}/console/queue/{message_id}/send` SHALL send the message
now, as `delivery: "now"` does (see "Input sent now during a turn").

#### Scenario: A send
- **GIVEN** a queued message and a turn that runs
- **WHEN** the user sends it now
- **THEN** it is steered into the turn once, or interrupts and goes out once

### Requirement: Entry of a message sent now during a turn
While a turn runs, a sent-now message SHALL leave the list at once.

#### Scenario: A send now
- **WHEN** a queued message is sent now
- **THEN** it leaves the list

### Requirement: One delivery of a message sent now
While a turn runs, a message sent now SHALL reach the agent once.

#### Scenario: A send now
- **GIVEN** a running turn
- **WHEN** a queued message is sent now
- **THEN** the agent gets it one time

### Requirement: Sent-now mark
While a turn runs, the entry of a message sent now SHALL stay in the display
state, marked `sent_now`, so a lost message is still reported (see "Queued
messages of an ended session").

#### Scenario: A lost message
- **GIVEN** a message sent now during a turn, which the session loses
- **WHEN** the session ends
- **THEN** it is reported as not sent

### Requirement: Send with no turn that runs
With no turn that runs, a message that the send route sends SHALL go to the
front of the queue and stays listed.

#### Scenario: A send between turns
- **GIVEN** no running turn
- **WHEN** the user sends a queued message
- **THEN** it goes to the front of the queue and stays listed

### Requirement: Send during a login wait
A login wait SHALL refuse a send of a queued message.

#### Scenario: A login wait
- **GIVEN** a session that waits for login
- **WHEN** the user sends a queued message
- **THEN** it is refused

### Requirement: Input sent now is not listed
Console input with `delivery: "now"` while a turn runs SHALL NOT wait: its entry
is marked `sent_now` from the start, so no list holds it.

#### Scenario: A message sent now
- **GIVEN** a running turn
- **WHEN** the user sends input now
- **THEN** no list holds it

### Requirement: Sent-now mark after a reconnect
A relay reconnect SHALL keep the mark on the entry of each steering request.

#### Scenario: A reconnect with a steered message
- **GIVEN** a steered message that is not over
- **WHEN** the daemon reconnects
- **THEN** the message is not listed as queued, and its entry stays marked

### Requirement: Move in one step
A move SHALL change the order of the queue in one step.

#### Scenario: A concurrent read
- **GIVEN** a move
- **WHEN** the queue is read
- **THEN** it shows the order before or after the move

### Requirement: Move of a taken message
A message that the agent took meanwhile SHALL refuse a move.

#### Scenario: A move of a received message
- **GIVEN** a message that the agent received
- **WHEN** the user moves it
- **THEN** the move is refused

### Requirement: Change of a sent message
A message that went out, or that the running turn or a next prompt already
holds, SHALL refuse a removal, a move and a send with `409`.

#### Scenario: A message that went out
- **GIVEN** a message that went out
- **WHEN** the user removes, moves or sends it
- **THEN** each gets `409`

### Requirement: Followers of the queue
Each change SHALL reach the followers of the trajectory as a new `queued` of the
session (`trajectory`).

#### Scenario: A follower
- **GIVEN** an open trajectory stream
- **WHEN** the queue changes
- **THEN** the stream carries the new `queued`

### Requirement: Queue routes of a far session
The daemon that runs the agent SHALL serve the queue routes.

#### Scenario: A worker
- **WHEN** a queue route is asked for a session it runs
- **THEN** it serves the route

### Requirement: Forwarded queue routes
The daemon of a session on another host SHALL forward the queue routes.

#### Scenario: A source
- **WHEN** a queue route is asked for a worker session
- **THEN** the source forwards it
