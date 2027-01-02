# Sessions, terminals and logs Specification

## Purpose

How Ariadne keeps agent sessions and lets clients read, control, and switch
them.

In scope:

- session rows
- launches
- kill and resume
- the console input and cancel routes
- terminal WebSockets
- CLI attach
- the full-screen console
- session switches

Out of scope:

- ACP process ownership (`acp-runtime`)
- task transitions (`goal-and-task-lifecycle`)
- prompt wording (`prompts-and-simplified-technical-english`)

## Requirements

### Requirement: Goal and seat of a staffed session
A staffed session SHALL belong to a goal and seat.

#### Scenario: A staffed session
- **WHEN** a session is staffed
- **THEN** it has a goal and a seat

### Requirement: Task of a column session
A column session SHALL also belong to its task.

#### Scenario: A column session
- **WHEN** a column session is made
- **THEN** it has its task

### Requirement: Stored fields of a session
A session SHALL store its worktree, model, optional effort, agent session id,
and optional place.

#### Scenario: A stored session
- **WHEN** a session launches
- **THEN** its row holds these fields

#### Scenario: A store restart
- **GIVEN** a session with a place
- **WHEN** the store restarts
- **THEN** the place is still there

### Requirement: States of a session
A session SHALL be starting, running, idle, exited, or failed.

#### Scenario: A new session
- **WHEN** a session is read
- **THEN** its state is one of the five

### Requirement: One session for each column agent
A task SHALL reuse one session for each column agent.

#### Scenario: A column entered again
- **GIVEN** a task that returns to a column
- **WHEN** its agent runs again
- **THEN** it runs in the same session

### Requirement: One orchestrator session for each goal
A goal SHALL reuse one orchestrator session.

#### Scenario: A later turn of the orchestrator
- **GIVEN** a goal with an orchestrator session
- **WHEN** the orchestrator runs again
- **THEN** it runs in that session

### Requirement: Session of a column with session
A column with `session:` has no agent and no session of its own: it SHALL run in
the session of the agent of the column it names (`workflows`, "Column with a
session key").

#### Scenario: A shared column
- **GIVEN** a column with `session:`
- **WHEN** its step runs
- **THEN** it runs in the named column agent's session

### Requirement: Launch id of each launch
Each launch SHALL have a new launch id.

#### Scenario: Two launches
- **GIVEN** a session
- **WHEN** it launches two times
- **THEN** each launch reports under a new id

### Requirement: Launch id stored before the start
The launch id SHALL be stored before the agent starts.

#### Scenario: A launch
- **WHEN** a session launches
- **THEN** its row has the id before the agent runs

### Requirement: Stale launch report
A stale launch report SHALL NOT update a later launch of the same session.

#### Scenario: An event of an old launch
- **GIVEN** a session that moved to a new launch
- **WHEN** an event of the old launch arrives
- **THEN** nothing changes

### Requirement: Kill of a live session
Killing a live session SHALL kill its process.

#### Scenario: A kill
- **GIVEN** a live session
- **WHEN** it is killed
- **THEN** its process is killed

### Requirement: Killed session row
Killing a live session SHALL leave the row resumable.

#### Scenario: A resume after a kill
- **GIVEN** a killed session
- **WHEN** it is resumed
- **THEN** the row and the conversation are kept

### Requirement: Resume of a session
Resume SHALL revive the same row and conversation.

#### Scenario: A revive
- **GIVEN** an exited session with a conversation
- **WHEN** it is resumed
- **THEN** the same row is revived

### Requirement: Resume without a worktree
Resume SHALL use the repository checkout when the session's worktree is absent.

#### Scenario: A deleted worktree
- **GIVEN** a session whose worktree is deleted
- **WHEN** it is resumed
- **THEN** it revives in the repository checkout

### Requirement: Place and cleanup of a resume
Place selection and old-process cleanup of a resume SHALL follow "Selection on a
resume" in `acp-runtime`.

#### Scenario: A resume with an old pane
- **GIVEN** a session with an old relay
- **WHEN** it is resumed
- **THEN** the place is selected again and the old process is cleaned up

### Requirement: No resume without a conversation
A session without an agent conversation SHALL NOT resume.

#### Scenario: No conversation
- **GIVEN** a session with no agent session id
- **WHEN** a resume is asked
- **THEN** it is refused

### Requirement: No revive for a cancelled goal
A session of a cancelled goal SHALL NOT revive.

#### Scenario: A cancelled goal
- **GIVEN** a session of a cancelled goal
- **WHEN** a resume is asked
- **THEN** it is refused

### Requirement: Removed console read route
`GET /v1/sessions/{id}/console` is gone, and SHALL answer `404`.

#### Scenario: The read route
- **WHEN** a client gets `/v1/sessions/{id}/console`
- **THEN** the answer is `404`

### Requirement: Removed console stream route
`GET /v1/sessions/{id}/console/stream` is gone, and SHALL answer `404`.

#### Scenario: The stream route
- **WHEN** a client gets `/v1/sessions/{id}/console/stream`
- **THEN** the answer is `404`

### Requirement: Removed console routes of a remote session
For a session on a remote host, the source SHALL answer `404` on `GET
/v1/sessions/{id}/console` and `GET /v1/sessions/{id}/console/stream` without
asking the worker.

#### Scenario: A worker session
- **GIVEN** a session on a worker
- **WHEN** a client gets its console stream route
- **THEN** the source answers `404` and forwards nothing

### Requirement: Removed routes out of the OpenAPI document
The OpenAPI document SHALL list neither of the two removed routes.

#### Scenario: The document
- **WHEN** the OpenAPI document is read
- **THEN** it lists neither route

### Requirement: Read of the turns of a session
A session's turns SHALL be read through the trajectory (`trajectory`).

#### Scenario: A client read
- **WHEN** a client reads a session's turns
- **THEN** it reads the trajectory

### Requirement: Read of the stored events of a session
A session's stored events SHALL be read through `GET /v1/events`
(`http-api-event-stream-and-usage`).

#### Scenario: Events
- **WHEN** a client reads a session's events
- **THEN** it gets them from `GET /v1/events`

### Requirement: Console input route
`POST /v1/sessions/{id}/console/input` SHALL send or queue one prompt.

#### Scenario: A prompt behind a turn
- **GIVEN** a running turn
- **WHEN** a prompt is posted
- **THEN** it reaches the agent behind the running turn

### Requirement: Permission answer by console input
`POST /v1/sessions/{id}/console/input` SHALL answer a pending permission
request: the request takes the text as its answer, whatever the `delivery`.

#### Scenario: Text during a permission
- **GIVEN** a pending permission
- **WHEN** text is posted with `now`
- **THEN** it answers the permission

### Requirement: Delivery of console input
The optional `delivery` MAY be `queue` or `now`. A request without it SHALL
queue.

#### Scenario: No delivery
- **GIVEN** a running turn
- **WHEN** a prompt is posted with no `delivery`
- **THEN** it queues

### Requirement: Console input sent now
`now` SHALL deliver the text to the turn that runs, or cancel that turn and send
the text next (`acp-runtime`, "Input sent now during a turn").

#### Scenario: A steering agent
- **GIVEN** a running turn on a steering agent
- **WHEN** input is posted with `now`
- **THEN** the turn takes it

#### Scenario: Without steering
- **GIVEN** a running turn on an agent without steering
- **WHEN** input is posted with `now`
- **THEN** the turn is interrupted and the text goes next

### Requirement: Way of a send now in the trajectory
The `send_now` of the trajectory's session (`trajectory`, "Send now of the
session") SHALL say which way `now` goes: `steer` or `interrupt`.

#### Scenario: A steering agent
- **GIVEN** a steering agent
- **WHEN** the trajectory is read
- **THEN** `send_now` is `steer`

### Requirement: Send now between turns
Between turns, `now` SHALL act as `queue`.

#### Scenario: No turn
- **GIVEN** no running turn
- **WHEN** input is posted with `now`
- **THEN** it is a normal prompt

### Requirement: Attachments of a console input
Console input MAY hold `attachments`, and the list SHALL be of at most 8.

#### Scenario: An input with attachments
- **GIVEN** an agent that takes images and has told its capabilities, and no
  pending permission
- **WHEN** an input holds two attachments
- **THEN** it is accepted

### Requirement: Shape of an image attachment
An image SHALL be `{type: "image", mime_type, data}` with base64 `data`.

#### Scenario: An image
- **GIVEN** an agent that takes images and has told its capabilities, and no
  pending permission
- **WHEN** an input holds an image of this shape
- **THEN** it is accepted

### Requirement: Shape of a file attachment
A file SHALL be `{type: "file", path}`.

#### Scenario: A file
- **GIVEN** an agent that has told its capabilities, and no pending permission
- **WHEN** an input holds a file of this shape
- **THEN** it is accepted

### Requirement: Path of a file attachment
The `path` of a file SHALL be relative to the working directory of the session,
and can name a directory.

#### Scenario: A directory
- **GIVEN** an agent that has told its capabilities, and no pending permission
- **WHEN** a file attachment names a directory in the working directory
- **THEN** it is accepted

### Requirement: What the agent gets of an attachment
The agent SHALL get an attachment as "Order of the attachment blocks" in
`acp-runtime` says.

#### Scenario: An image
- **WHEN** an image is attached
- **THEN** the agent gets it as that rule says

### Requirement: Prompt capabilities in the trajectory
`prompt_capabilities` of the trajectory's session, `{image, embedded_context}`,
SHALL tell what the agent supports.

#### Scenario: A client check
- **GIVEN** an agent with `image`
- **WHEN** the trajectory is read
- **THEN** `prompt_capabilities.image` is true

### Requirement: Attachment input with a bad request
These inputs SHALL get `400`: more than 8 attachments, a `mime_type` that is not
`image/*`, `data` that is empty, not base64 or over 1 MiB, a path that cannot be
read, and a path outside the working directory.

#### Scenario: Too large
- **GIVEN** an image over 1 MiB
- **WHEN** it is posted
- **THEN** the answer is `400`

#### Scenario: Outside the directory
- **WHEN** a path outside the working directory is posted
- **THEN** the answer is `400`

### Requirement: Symbolic links of an attachment path
The daemon SHALL follow symbolic links before it compares the path with the
working directory.

#### Scenario: A link that leads out
- **GIVEN** a symbolic link in the working directory to a file outside it
- **WHEN** it is attached
- **THEN** the answer is `400`

### Requirement: Attachment input with a conflict
These inputs SHALL get `409`: an image for an agent that takes none, an
attachment before the agent has told its capabilities, and an attachment while a
permission request is pending.

#### Scenario: No image support
- **GIVEN** an agent that takes no images
- **WHEN** an image is posted
- **THEN** the answer is `409`

#### Scenario: A pending permission
- **GIVEN** a pending permission request
- **WHEN** an attachment is posted
- **THEN** the answer is `409`

### Requirement: Refused attachment input
A refused input SHALL send nothing.

#### Scenario: A refused input
- **WHEN** an input is refused
- **THEN** the agent gets no part of it

### Requirement: Input without attachments
An input without `attachments` SHALL act as console input does (see "Console
input route").

#### Scenario: Plain input
- **WHEN** a prompt has no `attachments`
- **THEN** it sends or queues as before

### Requirement: Body limit of console input
The body of the console input request SHALL be able to hold 10 MiB, also through
the source of a far task (`hosts`).

#### Scenario: A large body through the source
- **GIVEN** a session of a far task
- **WHEN** a body near 10 MiB is posted to the source
- **THEN** it reaches the worker

### Requirement: Files route for completion
`GET /v1/sessions/{id}/console/files?query=` SHALL answer `{paths}`, for `@`
completion.

#### Scenario: A query
- **WHEN** a client asks with a query
- **THEN** it gets `paths`

### Requirement: Paths of the files route
The paths SHALL be the files of the working directory that Git tracks or does
not ignore, and their directories, each with a `/` at its end.

#### Scenario: An ignored file
- **GIVEN** a file that Git ignores
- **WHEN** the paths are asked
- **THEN** it is not in them

### Requirement: Match of a path with the query
A path SHALL match where it contains the query, without regard to case. An empty
query matches every path.

#### Scenario: Another case
- **WHEN** the query is `READ` and a file is `readme.md`
- **THEN** it matches

### Requirement: Order of the matched paths
A name that starts with the query SHALL come first, then a name that contains
it, then the rest. In each group a short path comes before a long one.

#### Scenario: Three matches
- **WHEN** paths match in each of the three ways
- **THEN** they come in that order

### Requirement: Count of the matched paths
The answer SHALL hold at most 50 paths.

#### Scenario: Many matches
- **WHEN** 60 paths match
- **THEN** the answer holds 50

### Requirement: No gone or outside path
The answer SHALL hold no path that is gone or that leads out of the working
directory.

#### Scenario: A removed file
- **GIVEN** a tracked file that is deleted
- **WHEN** the paths are asked
- **THEN** it is not in them

### Requirement: Files route with no running agent
A session with no running agent SHALL get `409` from the files route.

#### Scenario: An exited session
- **WHEN** the files route of an exited session is asked
- **THEN** the answer is `409`

### Requirement: Files route of a far task
The worker SHALL answer the files route for a session of a far task (`hosts`).

#### Scenario: A worker session
- **GIVEN** a session of a far task
- **WHEN** the source gets the files route
- **THEN** the worker's files answer

### Requirement: Input to a finished session
A finished or unavailable session SHALL refuse console input with `409`.

#### Scenario: A finished session
- **WHEN** input is posted to it
- **THEN** the answer is `409`

### Requirement: Cancel route
`POST /v1/sessions/{id}/console/cancel` SHALL cancel a running turn.

#### Scenario: A cancel
- **GIVEN** a running turn
- **WHEN** the route is posted
- **THEN** the turn ends as `cancelled`

### Requirement: Cancel route with no turn
The cancel route SHALL refuse a session without a running turn with `409`.

#### Scenario: No turn
- **GIVEN** a session between turns
- **WHEN** the route is posted
- **THEN** the answer is `409`

### Requirement: Terminal WebSocket route
`GET /v1/sessions/{id}/console/terminal` SHALL upgrade a known session to the
terminal WebSocket.

#### Scenario: An upgrade
- **WHEN** a client upgrades the route of a known session
- **THEN** it gets the terminal WebSocket

#### Scenario: The OpenAPI document
- **WHEN** the OpenAPI document is read
- **THEN** it holds the route and its messages

### Requirement: Screen of the terminal route
The terminal route SHALL send the full-screen console (see "Attach on a
terminal"), as terminal bytes: the alternate screen, the mouse and bracketed
paste, then the screen.

#### Scenario: The first screen
- **GIVEN** a client that sent its size
- **WHEN** the console draws
- **THEN** the screen is the console at the client size

### Requirement: Nothing before the first resize
The terminal route SHALL send nothing before the client's first `resize`.

#### Scenario: No size yet
- **GIVEN** a client that sent no `resize`
- **WHEN** the socket is open
- **THEN** it gets no bytes

### Requirement: Terminal route of a remote session
A session on a remote host SHALL serve the terminal route through the source's
forwarder, with the frames of both ways unchanged.

#### Scenario: A worker session
- **GIVEN** a session on a worker
- **WHEN** a client opens its terminal on the source
- **THEN** the frames pass unchanged

### Requirement: No stored model read by the terminal console
The host of the terminal route SHALL read no stored model.

#### Scenario: The model
- **WHEN** the terminal console reads its data
- **THEN** it reads no stored model

### Requirement: No subagent step read by the terminal console
The host of the terminal route SHALL read no subagent steps.

#### Scenario: The steps
- **WHEN** the terminal console reads its data
- **THEN** it reads no subagent steps

### Requirement: Model in the terminal status row
The status row of the terminal route SHALL name the model only where the agent
sends a model option (see "Model of the status row").

#### Scenario: No model option
- **GIVEN** an agent that sends no model option
- **WHEN** the terminal console draws
- **THEN** its status row names no stored model

### Requirement: Detail of a call on the terminal route
The terminal route SHALL read the detail of a tool call from the same code as
the detail route (see "Detail of an open call step"), with no HTTP round trip.

#### Scenario: A detail
- **WHEN** a call is opened on the terminal
- **THEN** its detail is read with no HTTP request

### Requirement: Open tool call on the terminal route
An open tool call, an MCP call too, SHALL show its typed or generic detail on
the terminal route.

#### Scenario: An open MCP call
- **GIVEN** an open MCP call
- **WHEN** it is opened on the terminal
- **THEN** it shows its detail

### Requirement: Subagent on the terminal route
A subagent on the terminal route SHALL open only to the live steps of its lane
that the view holds (see "Subagent tab").

#### Scenario: A subagent tab
- **WHEN** a subagent is opened on the terminal
- **THEN** it shows the live steps that the view holds

### Requirement: Close of the terminal socket
Closing the terminal socket SHALL leave the session alive.

#### Scenario: A closed socket
- **WHEN** the client closes the socket
- **THEN** the session stays alive

#### Scenario: Leave keys
- **WHEN** the user presses Ctrl-C two times, or Ctrl-D
- **THEN** the socket closes and the session stays alive

### Requirement: Sockets of a completed session
Session completion SHALL close the session's terminal sockets.

#### Scenario: An ending session
- **GIVEN** an open terminal socket
- **WHEN** the session ends
- **THEN** the socket closes

#### Scenario: A relaunch
- **GIVEN** an open terminal socket
- **WHEN** the session is launched again
- **THEN** the socket stays open, and a later socket works too

#### Scenario: A socket after the end
- **WHEN** a socket opens after the session ended
- **THEN** it gets the transcript and closes

### Requirement: Screen given back over the socket
As the console ends, the socket SHALL give the screen back.

#### Scenario: A leave
- **WHEN** the console ends
- **THEN** the screen is given back

### Requirement: End of the console over the socket
As the console ends, the socket SHALL write the turns it showed, folded, to the
main screen (see "Turns printed on leaving").

#### Scenario: A leave
- **WHEN** the console ends
- **THEN** the main screen has the folded turns

### Requirement: Terminal messages
The terminal SHALL accept `resize`, `key`, `paste` and `mouse` messages.

#### Scenario: Each message
- **WHEN** a client sends each of the four
- **THEN** the terminal takes each

### Requirement: Resize message
A `resize` SHALL draw the whole screen again at the client size (see "Redraw at
a resize").

#### Scenario: A resize
- **WHEN** the client sends a new size
- **THEN** the screen is drawn at that size

### Requirement: Cell of a mouse message
A `mouse` message SHALL have a `kind` and the cell, `col` and `row`, counted
from zero.

#### Scenario: A top-left click
- **WHEN** a `mouse` message has `col` 0 and `row` 0
- **THEN** it is the top-left cell

### Requirement: Kinds of a mouse message
`wheel_up` and `wheel_down` SHALL be one step of the wheel.

#### Scenario: A wheel message
- **WHEN** the client sends `wheel_up`
- **THEN** the transcript scrolls one step

### Requirement: Click kind of a mouse message
`click` SHALL be the left button.

#### Scenario: A click
- **WHEN** the client sends `click`
- **THEN** it counts as the left button

### Requirement: Click of the terminal route
The route SHALL give the console a `click` as a press and a release of the left
button, so a click acts as it does in `ariadne attach` (see "Click at the
release").

#### Scenario: A click
- **WHEN** the client sends `click` on a head
- **THEN** its block opens or closes as in attach

### Requirement: No selection on the terminal route
The daemon terminal route has no drag message, so its console SHALL select no
text.

#### Scenario: A drag
- **WHEN** a user drags on the terminal route
- **THEN** the console selects no text

### Requirement: Mouse messages in the console
The console SHALL obey each `mouse` message as it obeys its own wheel and clicks
(see "Wheel scroll of the transcript").

#### Scenario: A click message
- **WHEN** a `click` message lands on a run handle
- **THEN** the run opens or closes and its handle stays on the clicked row

### Requirement: Stream of the desktop console
The desktop console SHALL read the trajectory stream, rather than the terminal
WebSocket (`desktop-app`).

#### Scenario: The desktop console
- **WHEN** the desktop console runs a session
- **THEN** it opens no terminal WebSocket

### Requirement: Desktop console routes
The desktop console SHALL post to the input and cancel routes (`desktop-app`).

#### Scenario: A prompt
- **WHEN** the user sends a prompt
- **THEN** it posts to the input route

### Requirement: Old session of a switch
A session switch SHALL record the old session.

#### Scenario: A switch
- **WHEN** a session is switched
- **THEN** the old session is recorded

### Requirement: Session switch
A session switch SHALL start the replacement with its handoff.

#### Scenario: A replacement
- **WHEN** a session is switched
- **THEN** the new one gets the handoff

### Requirement: Same-agent switch
A same-agent switch SHALL keep the conversation.

#### Scenario: A new model of the same agent
- **WHEN** the user switches to another model of the same agent
- **THEN** the row and the conversation stay

### Requirement: Pins of a same-agent switch
A same-agent switch SHALL apply the new model and effort.

#### Scenario: A new model of the same agent
- **WHEN** the user switches to another model of the same agent
- **THEN** the new model and effort apply

### Requirement: Cross-agent switch
A cross-agent switch SHALL start a new conversation.

#### Scenario: Another agent
- **WHEN** a session is switched to another agent
- **THEN** a new session starts, briefed on its column

### Requirement: Old session of a cross-agent switch
A cross-agent switch SHALL leave the old session exited.

#### Scenario: Another agent
- **WHEN** a session is switched to another agent
- **THEN** the old one is exited

### Requirement: Switch of a gateway model
A switch to or from a model of an AI gateway SHALL start a new conversation and
leave the old session exited (`ai-gateways`, "Switch of a gateway model").

#### Scenario: A gateway model
- **WHEN** a session is switched to a gateway model
- **THEN** a new conversation starts

### Requirement: No start during a switch
No scheduler pass SHALL start an agent on the seats of the request, task or goal
until a cross-agent or gateway-model switch ends.

#### Scenario: A pass during a switch
- **GIVEN** a cross-agent switch that runs
- **WHEN** a scheduler pass runs
- **THEN** it starts no second agent on the seat and relaunches no silent
  orchestrator

### Requirement: Wake at the end of a switch
The end of a cross-agent or gateway-model switch SHALL wake a scheduler pass.

#### Scenario: The end
- **WHEN** a cross-agent switch ends
- **THEN** a pass runs

### Requirement: Refused session switch
A cancelled-goal session, a model turned off, or an already switched session
SHALL refuse switching.

#### Scenario: A second switch
- **GIVEN** a session that was switched
- **WHEN** it is switched again
- **THEN** it is refused

### Requirement: Daemon log in the telemetry
The daemon's own log SHALL be read as `telemetry` gives it: from the telemetry
store, through its snapshot and stream routes.

#### Scenario: The log
- **WHEN** a client reads the daemon log
- **THEN** it reads the telemetry routes

### Requirement: Cancel of a subagent turn by its id
`POST /v1/sessions/{id}/console/cancel` SHALL take an optional body,
`{"subagent_id"}`. Named, it cancels that subagent's turn (`acp-runtime`,
"Cancel of a subagent").

#### Scenario: A named subagent
- **GIVEN** a running cancellable subagent
- **WHEN** the route is posted with its `subagent_id`
- **THEN** that subagent is cancelled with its own session id

### Requirement: Session turn kept on a subagent cancel
A cancel that names a subagent SHALL leave the session's own turn as it is.

#### Scenario: The parent turn
- **GIVEN** a session turn and a subagent turn
- **WHEN** the route is posted with a `subagent_id`
- **THEN** the session's turn stays

### Requirement: Cancel with no subagent id
With the body omitted, or `subagent_id` omitted, the cancel route SHALL cancel
the session's own turn.

#### Scenario: No body
- **WHEN** the cancel route is posted with no body
- **THEN** the session's turn is cancelled

### Requirement: Refused subagent cancel on the route
The cancel route SHALL refuse with `409` a subagent that is unknown, has already
ended, or was never said to be cancellable.

#### Scenario: An ended subagent
- **WHEN** the cancel route names an ended subagent
- **THEN** the answer is `409`

### Requirement: One question for each form step
An agent form SHALL use one question per step inside its transcript message.

#### Scenario: A form of two fields
- **WHEN** an agent asks a form of two fields
- **THEN** its message has two steps, with the option text as written

### Requirement: Form picker of the live question
In the terminal console, the live question SHALL draw the existing form picker
below its message text.

#### Scenario: A live question
- **WHEN** a question is live
- **THEN** its picker draws below its text

### Requirement: Choices of the picker
The terminal picker of the live question SHALL show the choices once, including
the own-answer entry and dim descriptions.

#### Scenario: A choice form
- **WHEN** the picker draws
- **THEN** each choice shows once, with its description dim

### Requirement: Top rule of a question picker
The picker's top rule SHALL show `◇ question`.

#### Scenario: The rule
- **WHEN** the picker draws
- **THEN** its top rule reads `◇ question`

### Requirement: Rule of a form of several questions
In the terminal picker of the live question, the rule of a form of several
questions SHALL show the title, position and answer marks.

#### Scenario: Three questions
- **WHEN** a form of three questions draws in the picker
- **THEN** the rule shows the title and the position

### Requirement: Text field of a form
In the terminal picker of the live question, a text field SHALL show "Type your
answer in the box.".

#### Scenario: A text field
- **WHEN** a text field step draws in the picker
- **THEN** it says where to type

### Requirement: Form that is still read
While the host reads the form, the terminal picker of the live question SHALL
show "reading the question…".

#### Scenario: A slow read
- **GIVEN** a question whose form is not read yet
- **WHEN** the picker draws
- **THEN** it shows "reading the question…"

### Requirement: Default live item
The oldest pending permission SHALL be live by default; with none, the oldest
open question is live.

#### Scenario: A permission and a question
- **GIVEN** a pending permission and an open question
- **WHEN** nothing is selected
- **THEN** the permission is live

### Requirement: Live question by cursor or click
The transcript cursor or a click on an open question SHALL make it live.

#### Scenario: A click
- **GIVEN** two open questions
- **WHEN** the user clicks the second
- **THEN** it is live

### Requirement: Live question with the input keys
A live question SHALL stay live when the input zone takes the keys.

#### Scenario: Back to the input
- **GIVEN** a question made live
- **WHEN** the keys go to the input
- **THEN** the question stays live

### Requirement: Answers kept on a question switch
Switching live questions SHALL keep each form's answers and position.

#### Scenario: Two forms
- **GIVEN** a partly answered form
- **WHEN** the user switches to another and back
- **THEN** its answers and position stay

### Requirement: Next live item after a close
When the live item closes, the default of the live item (see "Default live
item") SHALL select the next live item.

#### Scenario: A closed question
- **GIVEN** a live question, another open one and no pending permission
- **WHEN** the live one closes
- **THEN** the oldest open one is live

### Requirement: Desktop forms of the open questions
The desktop console SHALL draw the form of every open question (`desktop-app`,
"Form of each open question").

#### Scenario: Two open questions
- **WHEN** the desktop console draws them
- **THEN** each has its form

### Requirement: Answer keys of the desktop forms
In the desktop console, the live question SHALL be only the one that takes the
answer keys (`desktop-app`, "Live question of the turn console").

#### Scenario: The keys
- **GIVEN** two open questions
- **WHEN** the user presses an answer key
- **THEN** the live question takes it

### Requirement: Other open questions in the terminal
In the terminal console, open questions that are not live SHALL show their
choices as plain numbered lists.

#### Scenario: A second open question
- **GIVEN** two open questions
- **WHEN** the terminal console draws
- **THEN** the one that is not live shows a numbered list

### Requirement: Question answers with a pending permission
A pending permission SHALL NOT block question selection or answers.

#### Scenario: A permission and a question
- **GIVEN** a pending permission and an open question
- **WHEN** the user selects and answers the question
- **THEN** the answer is sent

### Requirement: Recommended suffix of a choice
A case-insensitive "(Recommended)" suffix SHALL become an accent "recommended"
tag.

#### Scenario: A suffix
- **WHEN** a choice title ends with "(recommended)"
- **THEN** the tag shows in place of the suffix

### Requirement: Companion field of a choice
An Other companion SHALL be a plain string field directly after its choice
field.

#### Scenario: A companion
- **GIVEN** a choice field and then a string field with the companion key
- **WHEN** the form is read
- **THEN** the second is the companion of the first

### Requirement: Key of a companion field
The key of a companion SHALL be `<choice key>_custom` or `<choice key>_other`.

#### Scenario: Both keys
- **WHEN** a companion has one of these keys
- **THEN** it counts as the companion of the choice

### Requirement: Companion fields of Claude
Claude SHALL be read as sending `question_N` and `question_N_custom`.

#### Scenario: A Claude form
- **GIVEN** a Claude form with `question_0` and `question_0_custom`
- **WHEN** it is drawn
- **THEN** the pair is one step

### Requirement: Companion fields of Antigravity
Antigravity SHALL be read as sending `qN` and `qN_other`.

#### Scenario: An Antigravity form
- **GIVEN** a form with `q1` and `q1_other`
- **WHEN** it is drawn
- **THEN** the pair is one step

### Requirement: Agents with no companion field
Codex and OpenCode SHALL be read as sending no companion.

#### Scenario: A Codex form
- **GIVEN** a Codex form
- **WHEN** it is drawn
- **THEN** each field is its own step

### Requirement: Question of a companion pair
A question SHALL combine a choice field and its companion, or contain one field.

#### Scenario: An Antigravity pair
- **GIVEN** `q1` and `q1_other`
- **WHEN** the form is drawn
- **THEN** they are one step

### Requirement: Key of the picks
Picks SHALL remain in `content[key]`.

#### Scenario: A pick
- **WHEN** the user picks a choice
- **THEN** it goes in `content[key]`

### Requirement: Key of a typed answer
Typed answers of a choice field with a companion SHALL remain in the companion
key, `content[key_custom]` or `content[key_other]`.

#### Scenario: A typed answer
- **WHEN** the user types an own answer
- **THEN** it goes in the companion key

### Requirement: Typed single answer
A typed single answer SHALL send only its companion key.

#### Scenario: A single choice
- **WHEN** the user types an own answer to a single choice
- **THEN** the content has no choice key

### Requirement: Typed multi-select answer with no checks
A typed multi-select answer with no checked choices SHALL also send only its
companion key.

#### Scenario: No checks
- **GIVEN** a required multi-select
- **WHEN** the user answers it with text alone
- **THEN** the content has no unchecked choice

### Requirement: Answer endpoint of a question
The answer endpoint of a question SHALL remain `POST
/v1/sessions/{id}/questions/{question_id}/answer`.

#### Scenario: An answer
- **WHEN** the console sends a form
- **THEN** it posts to that route

### Requirement: Companion as the last choice
The companion SHALL appear as the last choice, "Type your own answer…".

#### Scenario: A choice step
- **WHEN** a step with a companion draws
- **THEN** its last choice is "Type your own answer…"

### Requirement: Text of the own answer
Enter on the own-answer choice SHALL take the text from the input.

#### Scenario: Enter with text
- **GIVEN** text in the box and the own-answer choice picked
- **WHEN** the user presses Enter
- **THEN** the text is the answer

### Requirement: No step for a companion
The companion SHALL have no separate step.

#### Scenario: A form with a companion
- **WHEN** the form is drawn
- **THEN** the companion adds no step

### Requirement: Move between choices
In a question form, Up and Down SHALL move between choices.

#### Scenario: Down
- **WHEN** the user presses Down in a form
- **THEN** the next choice is picked

### Requirement: Keys of a single-select
On a single-select, numbers 1–9 or Enter SHALL answer and advance.

#### Scenario: A number
- **WHEN** the user presses `2`
- **THEN** the second choice is answered and the form advances

### Requirement: Keys of a multi-select
On a multi-select, Space SHALL check a choice, and Enter advances.

#### Scenario: Space and Enter
- **WHEN** the user presses Space, then Enter
- **THEN** the choice is checked and the form advances

### Requirement: Send of the last step
The last step SHALL send the form only when every required question has an
answer.

#### Scenario: A full form
- **GIVEN** each required question answered
- **WHEN** the user presses Enter on the last step
- **THEN** the form is sent

### Requirement: Missing required answer
On a send at the last step with a required question unanswered, the form SHALL
return to the first missing required question.

#### Scenario: A missing answer
- **GIVEN** a required question left unanswered
- **WHEN** the user sends on the last step
- **THEN** the form goes back to it

### Requirement: Message of a missing required answer
On a send at the last step with a required question unanswered, the form SHALL
show "<title> needs an answer.".

#### Scenario: A missing answer
- **GIVEN** a required question left unanswered
- **WHEN** the user sends on the last step
- **THEN** the form says that the question needs an answer

### Requirement: Companion answer of a required question
A companion answer SHALL satisfy its required choice question.

#### Scenario: A typed required answer
- **WHEN** a required choice gets a typed answer
- **THEN** the question counts as answered

### Requirement: Keys between the questions
In the input zone, Tab and Left/Right SHALL move between the questions of a form
only while the input box is empty; with text in it they belong to the box.

#### Scenario: Two questions
- **GIVEN** a form of two questions and an empty box
- **WHEN** the user presses Tab
- **THEN** the next question shows

#### Scenario: Text in the box
- **GIVEN** text in the box
- **WHEN** the user presses Left or Tab
- **THEN** the question does not change

### Requirement: Escape on a form
Esc SHALL decline the form.

#### Scenario: Escape
- **GIVEN** an open question
- **WHEN** the user presses Esc
- **THEN** the question is declined

### Requirement: Click on a choice of the live picker
With the box empty, a click on a choice of the live picker SHALL do what its
keys do. It answers a single choice and advances, checks or unchecks a
multi-select choice, and picks the own-answer entry.

#### Scenario: A single choice
- **GIVEN** an empty box
- **WHEN** the user clicks a choice of a single-select
- **THEN** it is answered and the form advances

#### Scenario: A multi-select choice
- **GIVEN** an empty box
- **WHEN** the user clicks a choice of a multi-select
- **THEN** it is checked or unchecked

### Requirement: Keys after a click on a choice
A click on a choice of the live picker SHALL give the keys to the input.

#### Scenario: A click
- **WHEN** the user clicks a choice
- **THEN** the input has the keys

### Requirement: Click on a choice with typed text
With text in the box, a click on a choice SHALL only pick the choice.

#### Scenario: Text in the box
- **GIVEN** text in the box
- **WHEN** the user clicks a choice
- **THEN** it is picked and nothing is answered

### Requirement: Click on a question with a pending permission
A click on the picker SHALL answer its question while a permission is pending.

#### Scenario: A click past a permission
- **GIVEN** a pending permission and a live question
- **WHEN** the user clicks a choice of the question
- **THEN** the question is answered

### Requirement: Steps of the other field types
Field types other than the choice and its companion SHALL retain one step per
field and their existing validation.

#### Scenario: A number field
- **WHEN** a form has a number field
- **THEN** it is one step and sends its value

#### Scenario: A required choice with no companion
- **GIVEN** a required field with no choice
- **WHEN** the user presses Enter
- **THEN** it is not taken empty

#### Scenario: Text on a choice field
- **GIVEN** a choice field without a companion
- **WHEN** the user types text and presses Enter
- **THEN** the text is a prompt and answers nothing

### Requirement: Empty form
An empty form SHALL accept Enter.

#### Scenario: No fields
- **GIVEN** a form without fields
- **WHEN** the user presses Enter
- **THEN** it is accepted with empty content

### Requirement: Keys of a pending permission over a question
A pending permission SHALL keep its keys until the user selects an open question
with the cursor or a click.

#### Scenario: No selection
- **GIVEN** a pending permission and an open question
- **WHEN** the user presses a number
- **THEN** the permission takes it

### Requirement: Keys of a selected question
Only the selected question SHALL take answer keys before the permission,
including the waiting-row scroll key.

#### Scenario: A selected question
- **GIVEN** a selected question over a pending permission
- **WHEN** the user presses an answer key
- **THEN** the question takes it

### Requirement: Keys back to the permission
When the selected question closes, the permission SHALL take its keys again.

#### Scenario: A closed question
- **GIVEN** a selected question over a pending permission
- **WHEN** the question closes
- **THEN** the permission takes the keys

### Requirement: Compact summaries of closed forms
Closed forms SHALL show compact summaries in the console and transcript output.

#### Scenario: A closed form
- **WHEN** a form is answered
- **THEN** the console and the transcript show its summary

### Requirement: Summary line of a closed question
Each question of a closed form SHALL show "<field title, else the message> →
<answer>", with custom text merged.

#### Scenario: A custom answer
- **GIVEN** an answered question with a custom text
- **WHEN** its summary draws
- **THEN** the line merges the text into the answer

### Requirement: Summary of a form with no answer
Declined, withdrawn and cancelled forms SHALL show one line.

#### Scenario: A declined form
- **WHEN** a form is declined
- **THEN** it shows one line

### Requirement: Close of a question in followed logs
Followed logs SHALL draw the close of a question when it arrives.

#### Scenario: A followed log
- **GIVEN** `ariadne session logs -f` with an open question
- **WHEN** the question closes
- **THEN** the close draws under it

#### Scenario: An open question in the logs
- **WHEN** `ariadne session logs` prints an open question
- **THEN** it shows its options as written

### Requirement: Attach on a terminal
On a terminal, `ariadne attach` SHALL open only the full-screen console, with no
flag.

#### Scenario: A terminal
- **WHEN** the user runs `ariadne attach` on a terminal
- **THEN** the full-screen console opens

### Requirement: Terminal modes of the console
The full-screen console SHALL take the alternate screen, raw mode, the mouse and
bracketed paste.

#### Scenario: A terminal
- **WHEN** the console opens
- **THEN** it takes the alternate screen and the mouse

### Requirement: Terminal given back
The console SHALL give the terminal back on each way out: a leave, an error, a
panic and Ctrl-C.

#### Scenario: A panic
- **WHEN** the console panics
- **THEN** the terminal is given back

#### Scenario: Leave
- **WHEN** the console leaves
- **THEN** the alternate screen and the mouse are given back, also after a
  failed write

### Requirement: Line protocol without a terminal
Without a terminal on both ends, `attach` SHALL print the line protocol.

#### Scenario: A pipe
- **WHEN** the output of `attach` is a pipe
- **THEN** it prints lines

### Requirement: No full-screen flag
`attach` SHALL have no `--full-screen` flag.

#### Scenario: The flag
- **WHEN** the user passes `--full-screen`
- **THEN** the CLI knows no such flag

### Requirement: Stream of the console
The console SHALL read the trajectory stream (`trajectory`) and draw the client
view of the trajectory.

#### Scenario: A session
- **WHEN** the console opens
- **THEN** it draws from the trajectory stream

### Requirement: Reconnecting note on a stream drop
A drop, a `resync`, or an update that skips a revision SHALL show
`reconnecting`.

#### Scenario: A drop
- **WHEN** the stream drops
- **THEN** `reconnecting` shows

### Requirement: Redial of the console stream
A drop, a `resync`, or an update that skips a revision SHALL dial the stream
again.

#### Scenario: A skipped revision
- **WHEN** an update skips a revision
- **THEN** the console dials the stream again

### Requirement: Snapshot after a redial
After a redial, the next snapshot SHALL replace the view. Thus a reconnect shows
no item two times.

#### Scenario: A reconnect
- **GIVEN** a console that redials
- **WHEN** the snapshot arrives
- **THEN** no item shows two times

### Requirement: Start time on a turn divider
The interactive transcript SHALL start each turn with a divider that shows its
start as the local time of day, `HH:MM`, as the desktop console does.

#### Scenario: A turn
- **WHEN** a turn draws
- **THEN** its divider shows the local clock time

### Requirement: Duration on a turn divider
An ended turn's divider SHALL also show its duration.

#### Scenario: An ended turn
- **WHEN** a turn ends
- **THEN** its divider shows the duration

### Requirement: Bad end on a turn divider
A turn that failed, was cancelled or was interrupted SHALL show how it ended
after the duration: `✗ failed`, `⊘ cancelled` or `⊘ interrupted`.

#### Scenario: A failed turn
- **WHEN** a failed turn draws
- **THEN** its divider shows `✗ failed`

### Requirement: Stop reason on a turn divider
The divider of a completed turn whose stop reason is not `end_turn` SHALL show,
after the duration, `⚠` and the reason: `⚠ refusal`, `⚠ max_tokens` or `⚠
max_turn_requests`.

#### Scenario: A refusal
- **WHEN** a turn stops for `refusal`
- **THEN** its divider shows `⚠ refusal`

#### Scenario: The printed form
- **WHEN** `ariadne session logs` prints such a turn
- **THEN** its line says the reason

### Requirement: Contrast of a turn divider
The divider SHALL draw at full contrast.

#### Scenario: A divider
- **WHEN** a divider draws
- **THEN** it is not dim

### Requirement: Blank line between blocks
One blank line SHALL separate each two blocks: dividers, messages, questions,
run handles and notices.

#### Scenario: Two messages
- **WHEN** two blocks draw
- **THEN** one blank line is between them

### Requirement: Margin of the transcript
The transcript SHALL have a margin of one column on each side.

#### Scenario: A margin
- **WHEN** the transcript draws
- **THEN** one column is free on each side

### Requirement: Indent of message bodies
All message bodies SHALL share one indent of two columns.

#### Scenario: Bodies
- **WHEN** a prompt and an agent message draw
- **THEN** both bodies are indented two columns

### Requirement: Markdown message
Each message SHALL show whole as rendered Markdown, except a folded long prompt
(see "Fold of a long prompt").

#### Scenario: A long answer
- **WHEN** an agent message draws
- **THEN** it shows whole, as Markdown

### Requirement: Speaker of a message
The first column of a message SHALL say who speaks.

#### Scenario: Two speakers
- **WHEN** a prompt and an agent message draw
- **THEN** the first column tells them apart

### Requirement: Mark of a typed prompt
A typed prompt SHALL be a User message: the bar `▎` down its left edge in the
accent colour, and no label.

#### Scenario: A typed prompt
- **WHEN** it draws
- **THEN** it has the accent bar and no label

### Requirement: Mark of a daemon prompt
A daemon prompt SHALL be a Developer message: the bar `▎` down its left edge in
the information colour, under a head row `▎ Developer`.

#### Scenario: A daemon prompt
- **WHEN** it draws
- **THEN** it has a head row `▎ Developer`

### Requirement: Fold of a long prompt
A prompt longer than 12 rows SHALL show its first 8 rows and a row `… N more
lines`.

#### Scenario: A long prompt
- **WHEN** a prompt of 20 rows draws
- **THEN** it shows 8 rows and `… 12 more lines`

### Requirement: Open of a folded prompt
Enter or a click on the `… N more lines` row of a prompt SHALL show it whole.

#### Scenario: Enter
- **WHEN** the user presses Enter on the row
- **THEN** the prompt shows whole

### Requirement: Fold again of a long prompt
Left SHALL fold an opened prompt again, whether Enter or a click showed it.

#### Scenario: A click and then Left
- **GIVEN** a long prompt that a click showed whole
- **WHEN** the user presses Left
- **THEN** it folds again

### Requirement: Row of the seat brief
A prompt's seat brief SHALL be one folded row above the prompt, `▸ System
instructions · N lines`, with the line count of its text.

#### Scenario: A brief
- **WHEN** a prompt with a brief draws
- **THEN** one folded row is above it

### Requirement: Open of the seat brief
Enter or a click SHALL open the seat brief row to its whole text as Markdown.

#### Scenario: Enter
- **WHEN** the user presses Enter on the row
- **THEN** the whole brief shows, and Left closes it

### Requirement: Agent message with no head row
Each agent message SHALL be an Assistant message, also while text arrives. It
has no head row: its text reads as a document under the run that came before it.

#### Scenario: A streaming answer
- **WHEN** an agent message streams
- **THEN** it has no head row

### Requirement: One meaning for each glyph
Each glyph of the console SHALL have one meaning.

#### Scenario: The whole transcript
- **WHEN** a transcript draws
- **THEN** no glyph means two things

### Requirement: Untrusted highlight of a message
Each message SHALL keep its untrusted highlight (see "Highlight of untrusted
text").

#### Scenario: Untrusted text
- **WHEN** a message holds untrusted text
- **THEN** it keeps the highlight

### Requirement: Turn order of messages and runs
Messages and questions SHALL stay in turn order, with each run between them as
one collapsible.

#### Scenario: A turn of messages and calls
- **WHEN** it draws
- **THEN** each run is one handle between the messages

### Requirement: Head of an open question
An open question SHALL be a message with the head `◇ Question` in the warning
colour and the body indent of the other messages.

#### Scenario: An open question
- **WHEN** it draws
- **THEN** its head is `◇ Question`

### Requirement: Body of an open question
The body of an open question SHALL be the question text as Markdown, then the
field title of the step where it differs.

#### Scenario: A field title
- **GIVEN** a step whose title differs from the question
- **WHEN** it draws
- **THEN** the title follows the text

### Requirement: Description of a choice
Each choice SHALL keep its description under it in the dim style.

#### Scenario: A described choice
- **WHEN** a choice with a description draws
- **THEN** the description is under it, dim

### Requirement: Recommended tag of a choice
The recommended choice SHALL have an accent `recommended` tag, and the agent's
reason under it where the agent gave one.

#### Scenario: A reason
- **GIVEN** a recommended choice with a reason
- **WHEN** the live picker draws it
- **THEN** the tag and the reason show

### Requirement: Place of the recommended tag
The `recommended` tag SHALL follow the last row of the label where it fits, else
it takes a row of its own.

#### Scenario: A label that fills its row
- **WHEN** the label leaves no room
- **THEN** the whole tag takes its own row

### Requirement: Marks of a recommended choice
The step's recommended option and a "(Recommended)" suffix (see "Recommended
suffix of a choice") SHALL both mark a choice as recommended.

#### Scenario: A recommended option of the step
- **WHEN** the step names a recommended option
- **THEN** that choice has the tag

### Requirement: Folded row of a closed question
In the console, a question that is over SHALL be one folded row of what came of
it: `▸ ✓ Answered · <header>: <answer>`, with each field of an accepted form
after a separator, or `▸ ⊘ Declined` or `▸ ⊘ Cancelled`.

#### Scenario: An answered form
- **WHEN** a form of two fields is answered
- **THEN** one row shows each field's header and answer

#### Scenario: A cancelled question
- **WHEN** a question is cancelled
- **THEN** its row reads `▸ ⊘ Cancelled`

### Requirement: Header of a closed question row
In a closed question row, the header SHALL be the field's title, and where the
question has no header or its title is empty, the question's first line. A field
id such as `question_0` never shows in the row.

#### Scenario: No title
- **GIVEN** a field with an empty title
- **WHEN** its row draws
- **THEN** the header is the question's first line

### Requirement: Multi-select picks in a closed row
In a closed question row, a multi-select field SHALL keep its picks beside its
custom text.

#### Scenario: Picks and text
- **WHEN** a multi-select with picks and custom text closes
- **THEN** the row shows both

### Requirement: Headers of a legacy answer
In a closed question row, a legacy answer with no structured values SHALL take
the headers of its fields (see "Header of a closed question row"): a line that
starts with a field's key or id takes that field's header in place of the key,
and any other line takes the one field's header, else the question's first line.

#### Scenario: A legacy line with a key
- **GIVEN** a legacy answer line that starts with a field key
- **WHEN** its row draws
- **THEN** the header replaces the key

### Requirement: Open of a closed question
Enter or a click on a closed question row SHALL open it to the whole question
and its choices, and an opened question shows every field again.

#### Scenario: An opened row
- **WHEN** the user presses Enter on a closed question
- **THEN** the question, its choices and every field show
- **AND** an `_other` field is part of its choice question

### Requirement: Answer in an opened question
An opened answered question SHALL show its answer as a User message.

#### Scenario: An answered question
- **WHEN** it is opened
- **THEN** its answer shows as a User message

### Requirement: Status line of an opened question
An opened declined or cancelled question SHALL show one status line, `declined`
or `cancelled`, in its body.

#### Scenario: A declined question
- **WHEN** it is opened
- **THEN** its body has the line `declined` and no answer

### Requirement: Live question in its transcript picker
The live question SHALL take answers in its transcript picker.

#### Scenario: A live question
- **WHEN** the user answers in the picker
- **THEN** the answer is sent

### Requirement: Content of a run handle
Each run's handle SHALL show its fold mark, what the run did, its failed,
cancelled and running counts, and, in one column at the right edge, the added
and removed lines of its edits and its elapsed time.

#### Scenario: A run with edits
- **WHEN** a run with an edit and a failed call draws
- **THEN** its handle has the counts, the lines and the time

### Requirement: Label of a run that the console holds
What the run did SHALL come from the kinds of its calls, where the console holds
every step of the run: `Explored 3 files · 1 search` for reads and searches
alone, else the verbs in order, such as `Read 2 files · edited 1 file · ran 2
commands`.

#### Scenario: Reads and edits
- **WHEN** a run reads two files and edits one
- **THEN** the handle names the verbs in order

### Requirement: Distinct paths of reads
The label of a run SHALL count the distinct paths of its reads.

#### Scenario: One file two times
- **WHEN** a run reads one path two times
- **THEN** the label counts one file

### Requirement: Label of a run not wholly held
Where the console does not hold every step, the handle SHALL count the calls,
such as `4 tools`.

#### Scenario: An unread run
- **GIVEN** a run whose steps are not read
- **WHEN** its handle draws
- **THEN** it counts the calls

### Requirement: Label of a run with no tool call
A run that has no tool call SHALL be `Thinking`, unless the console holds its
steps and none is a thought: then it counts its steps, such as `1 step`.

#### Scenario: Thoughts alone
- **WHEN** a run holds only thoughts
- **THEN** it is labelled `Thinking`

#### Scenario: A note alone
- **WHEN** a run holds one note and no thought
- **THEN** it counts `1 step`

### Requirement: Dim label of a run handle
The fold glyph and the label of the handle SHALL draw dim, as the `… N more
lines` hint does.

#### Scenario: A handle
- **WHEN** a handle draws
- **THEN** its label is dim

### Requirement: Colors of the figures of a run handle
The failed, cancelled and running counts, the line counts and the time of a run
handle SHALL keep their own colors.

#### Scenario: A handle
- **WHEN** a handle draws
- **THEN** its counts are not dim

### Requirement: Color of the failed count
The failed count SHALL be in the danger colour.

#### Scenario: A failed call
- **WHEN** the handle draws
- **THEN** the count is in the danger colour

### Requirement: Color of the running count
The running count SHALL be in the colour of work in progress.

#### Scenario: A running call
- **WHEN** the handle draws
- **THEN** the count is in that colour

### Requirement: Narrow run handle
A narrow handle SHALL cut its text before it drops the tail.

#### Scenario: A narrow screen
- **WHEN** the handle does not fit
- **THEN** its text is cut and the tail stays

### Requirement: Blank lines around an open detail
An open detail SHALL have one blank line before it and one after it.

#### Scenario: An open step
- **WHEN** a step detail opens
- **THEN** a blank line is on each side

### Requirement: Interrupted calls counted as cancelled
On a run handle, interrupted calls SHALL count as cancelled.

#### Scenario: An interrupted call
- **WHEN** a run has an interrupted call
- **THEN** the handle shows one cancelled

### Requirement: No zero count on a run handle
On a run handle, zero counts SHALL NOT show.

#### Scenario: No failure
- **WHEN** a run has no failed call
- **THEN** the handle shows no failed count

### Requirement: Toggle of a run
Enter and a click on the head SHALL toggle a run.

#### Scenario: Enter twice
- **WHEN** the user presses Enter two times
- **THEN** the run opens and then closes

### Requirement: Right on a run
Right SHALL open a run.

#### Scenario: Right
- **WHEN** the user presses Right on a closed run
- **THEN** it opens

### Requirement: Left on a run
Left SHALL close a run.

#### Scenario: Left
- **WHEN** the user presses Left on an open run
- **THEN** it closes

### Requirement: Newest run by Ctrl-O
Ctrl-O SHALL toggle the newest run in the active lane.

#### Scenario: Ctrl-O
- **WHEN** the user presses Ctrl-O
- **THEN** the newest run opens, and a second press closes it

### Requirement: Read of an open run
An open run SHALL read its steps through the steps route (`trajectory`),
starting at its `before` cursor.

#### Scenario: A run before a message
- **WHEN** the user opens it
- **THEN** it reads from the run's `before`

### Requirement: End of the read of a run
The read of a run SHALL stop at the page that holds the run's first step.

#### Scenario: A long run
- **GIVEN** a run longer than one page
- **WHEN** it is opened
- **THEN** the read stops at the first step

### Requirement: Rows of an open run
An open run SHALL show step rows and read and search groups (see "Group of read
and search steps").

#### Scenario: Three reads
- **WHEN** a run of three reads opens
- **THEN** they show as one group row

### Requirement: Steps of a run by position
A run SHALL hold the steps from its first step to the step before its `before`
step, in the order the steps route and the trajectory give them.

#### Scenario: A run
- **WHEN** a run is read
- **THEN** it holds those steps in the order given

### Requirement: No order by step ids
No code SHALL decide which steps a run holds, or their order, by a text
comparison of step ids: a message step id `<id>:output:<n>` does not sort by
time against the other ids.

#### Scenario: Message step ids
- **GIVEN** steps with ids that do not sort by time
- **WHEN** the run opens
- **THEN** the order is the order given

### Requirement: All steps of an open run
A run SHALL open to all its steps, whatever follows it: an assistant message, a
question or the end of the turn, in main and in a subagent tab.

#### Scenario: A run before a message
- **WHEN** it is opened by a click or by Enter
- **THEN** all its steps show

### Requirement: Late update of an older tool
A late update of a tool that the live snapshot lacks SHALL stay out of the
newest run when the console has read the older run that holds it.

#### Scenario: A late update
- **GIVEN** an older run that the console read
- **WHEN** a late update of its tool arrives
- **THEN** the newest run does not take it

### Requirement: Late tool by its place
A late tool SHALL go in its original run by its `place` (`trajectory`, "Place of
a step"), before any read.

#### Scenario: An unread old run
- **GIVEN** an old run that is not read
- **WHEN** a late update of its tool arrives
- **THEN** the old run keeps it, by its place

#### Scenario: A new tool
- **WHEN** a new tool arrives
- **THEN** it enters the newest run

### Requirement: Closed run shows only its handle
A closed run SHALL show only its handle: its running steps, its failed calls and
its calls that wait on a permission are in its fold, with every other step.

#### Scenario: A failed call
- **WHEN** a closed run holds a failed call
- **THEN** only the handle shows

### Requirement: No row outside a closed run
A call that starts, ends or fails SHALL add no row outside the fold and remove
none, so the transcript changes height only where the reader opens or closes a
fold.

#### Scenario: A new call
- **GIVEN** a folded running turn
- **WHEN** a call starts
- **THEN** no row is added

### Requirement: No read of a closed run
A closed run SHALL read no step when it shows, other than a run with a message
and no failed call (see "Read of a shown run with a message"): also where it
holds a failed call and a message or a question, it reads its steps once it
opens.

#### Scenario: A finished run with a failure
- **WHEN** it shows
- **THEN** it reads no step until it opens

### Requirement: Read of a shown run with a message
A run with a message and no failed call SHALL read once it shows.

#### Scenario: A run with a message
- **GIVEN** a run with a message and no failed call
- **WHEN** it shows
- **THEN** its steps are read

### Requirement: Failed calls on a closed run handle
The handle of a closed run SHALL say its failed calls.

#### Scenario: A failure
- **WHEN** a closed run holds a failed call
- **THEN** the handle says the failed count

### Requirement: Waiting call in a fold
A call that waits on a permission SHALL be in the fold with its picker, also
under a folded turn.

#### Scenario: A waiting call
- **GIVEN** a closed run with a waiting call
- **WHEN** the transcript draws
- **THEN** the call and its picker are in the fold

### Requirement: Run opened by a shown request
Showing the permission request, by the waiting row or the first answer key,
SHALL open the fold that holds the call, a closed run or a folded turn (see
"Waiting row of a live permission"). Where the console has not read the lane of
the call yet, the run opens when the read arrives.

#### Scenario: An unread lane
- **GIVEN** a waiting call in a lane that is not read
- **WHEN** the request is shown
- **THEN** the run opens when the lane arrives

### Requirement: Folded turn with no runs
A folded turn that has no runs SHALL show no step, whether it runs or not: its
running steps add no row, and the status row says them (see "Two status rows").

#### Scenario: A folded running turn
- **WHEN** a call runs in a folded turn
- **THEN** no row shows for it, and the status row says it

### Requirement: Failed and running reads in a group
Inside an open run, a failed read and a running read SHALL fold into one group
row as any two reads do (see "Group of read and search steps").

#### Scenario: Two reads
- **WHEN** an open run holds a failed read and a running read
- **THEN** they are one group row

### Requirement: Updates in closed runs
Item updates SHALL also change cached steps in closed runs, in main and subagent
lanes.

#### Scenario: A closed run
- **GIVEN** a cached running step in a closed run
- **WHEN** it completes
- **THEN** the cached step changes

### Requirement: No stale running call
A completed turn SHALL keep no stale running call outside its fold.

#### Scenario: A finished turn
- **GIVEN** a cached running call
- **WHEN** its turn finishes
- **THEN** the call enters its closed fold

### Requirement: Rows that show whatever the fold
Errors, warning notes and compactions SHALL show whatever the fold (see "Notice
rows of a turn").

#### Scenario: A warning in a folded turn
- **WHEN** a folded turn has a warning
- **THEN** the warning shows

### Requirement: Older part of a long turn
When the older part of a turn comes into view, the console SHALL read it and
show its messages and questions whole between their runs.

#### Scenario: Scroll up
- **GIVEN** a turn with an older part not read
- **WHEN** its run comes into view
- **THEN** the console reads it and shows its messages whole, in order

### Requirement: Loading line of the older part
A loading line SHALL show during the read of the older part.

#### Scenario: A slow read
- **WHEN** the older part is read
- **THEN** a loading line shows

### Requirement: Failed read of the older part
A failed read of the older part SHALL show its error.

#### Scenario: A failed read
- **WHEN** the read fails
- **THEN** the error shows

### Requirement: Subagent tab with the same design
A subagent tab SHALL show its lane with the same messages, questions and run
folds as the main lane.

#### Scenario: A subagent tab
- **WHEN** it opens
- **THEN** it shows whole messages, questions and run folds, also new messages
  with no new tool steps

### Requirement: Two zones of the screen
The screen SHALL have two zones: the transcript and the input.

#### Scenario: An open
- **WHEN** the console opens
- **THEN** it shows both zones

### Requirement: Keys at the start
The input zone SHALL have the keys at the start.

#### Scenario: The start
- **WHEN** the console opens
- **THEN** the input zone has the keys

### Requirement: Tab to the transcript
Tab SHALL give the keys to the transcript, with the cursor on its newest
selectable item.

#### Scenario: Tab
- **WHEN** the user presses Tab in the input
- **THEN** the cursor is on the newest item

### Requirement: Back to the input
In the transcript, Tab, Escape or a typed character SHALL give the keys back to
the input.

#### Scenario: Escape
- **GIVEN** the keys in the transcript
- **WHEN** the user presses Escape
- **THEN** the input has the keys

### Requirement: Typed character in the box
A typed character that gives the keys back from the transcript SHALL go into the
input box.

#### Scenario: A letter in the transcript
- **GIVEN** the keys in the transcript
- **WHEN** the user types `a`
- **THEN** `a` is in the input box

### Requirement: Enter in the input zone
In the input zone, Enter SHALL send the box.

#### Scenario: Enter
- **WHEN** the user presses Enter with text
- **THEN** the prompt is sent

### Requirement: Up and Down in the box
In the input zone, Up and Down SHALL move through the rows of the box, then
through the prompt history.

#### Scenario: At the top row
- **GIVEN** the cursor on the top row of the box
- **WHEN** the user presses Up
- **THEN** the older prompt of the history shows

### Requirement: Page keys of the input zone
In the input zone, PgUp and PgDn SHALL scroll the transcript.

#### Scenario: PgUp
- **GIVEN** the keys in the input zone
- **WHEN** the user presses PgUp
- **THEN** the transcript scrolls up

### Requirement: Escape on a running turn
In the input zone, in `main`, Escape SHALL cancel the running turn, after error
notices are dismissed (see "Escape on error notices").

#### Scenario: A running turn
- **GIVEN** the keys in the input zone in `main`, a running turn and no error
  notice
- **WHEN** the user presses Escape
- **THEN** the turn is cancelled

### Requirement: Tab on suggestions
In the input zone, Tab SHALL complete the pick while the suggestion list is
open.

#### Scenario: A slash command
- **GIVEN** an open suggestion list
- **WHEN** the user presses Tab
- **THEN** the pick is completed

### Requirement: Cursor keys of the transcript
In the transcript zone, Up, Down, `j` and `k` SHALL move the cursor between
messages, questions, runs and open steps.

#### Scenario: j and k
- **WHEN** the user presses `j`
- **THEN** the cursor moves to the next item

### Requirement: Cursor mark
The cursor SHALL mark the whole block, head and body, with a background across
the full width.

#### Scenario: A message
- **WHEN** the cursor is on a message
- **THEN** its head and body are marked

### Requirement: Colours under the cursor
Text under the cursor SHALL keep its colours and untrusted highlights.

#### Scenario: A marked block
- **WHEN** the cursor marks a block
- **THEN** its colours stay

### Requirement: Open from the cursor
In the transcript zone, Enter and Right SHALL open the item in place. An open
step shows its detail under its row (see "Detail of an open call step").

#### Scenario: Enter on a step
- **WHEN** the user presses Enter
- **THEN** the detail shows under the row

### Requirement: Left on an open item
In the transcript zone, Left SHALL close an open item.

#### Scenario: An open detail
- **WHEN** the user presses Left
- **THEN** it closes

### Requirement: Left key in the transcript
In the transcript zone, Left SHALL move the cursor from a step that is not open
to its run.

#### Scenario: Left on a step
- **GIVEN** the cursor on a step of an open run, which is not open
- **WHEN** the user presses Left
- **THEN** the cursor is on the run

### Requirement: Left never to a hidden item
In the transcript zone, Left SHALL never put the cursor on an item that is not
drawn: with no run or turn drawn above the step, the cursor stays on the step.

#### Scenario: No run above
- **GIVEN** a step with no run drawn above it
- **WHEN** the user presses Left
- **THEN** the cursor stays on the step

### Requirement: Cursor on changed items
The cursor SHALL stay on its item when the stream changes the items.

#### Scenario: A changed item
- **WHEN** the stream changes the items
- **THEN** the cursor stays on its item

### Requirement: Cursor of a removed item
When the item of the cursor is gone, the cursor SHALL go to the nearest drawn
item, first the item above it.

#### Scenario: A removed item
- **GIVEN** the cursor on an item
- **WHEN** the stream removes it
- **THEN** the cursor goes to the item above

### Requirement: Home and End of the cursor
In the transcript zone, Home and End SHALL move the cursor to the first and the
newest selectable item.

#### Scenario: Home
- **WHEN** the user presses Home
- **THEN** the cursor is on the first item

### Requirement: Copy of the item at the cursor
In the transcript zone, `y` SHALL copy the item at the cursor as `ariadne
session logs` prints it. The CLI sends it to the clipboard with OSC 52.

#### Scenario: Copy
- **WHEN** the user presses `y` on a step
- **THEN** the clipboard gets its log text through OSC 52

### Requirement: Copy of a message or a question
In the transcript zone, `y` on a message or a question SHALL copy its text.

#### Scenario: A message
- **WHEN** the user presses `y` on a message
- **THEN** its text is copied

### Requirement: Wheel scroll of the transcript
The wheel SHALL scroll the transcript three lines in both zones.

#### Scenario: Wheel in the input zone
- **WHEN** the wheel turns in the input zone
- **THEN** the transcript scrolls three lines

### Requirement: Click on a head
A click on a head SHALL open or close its block.

#### Scenario: A head
- **WHEN** the user clicks a run handle
- **THEN** the run opens

### Requirement: Cursor of a click on a head
A click on a head SHALL move the cursor to it.

#### Scenario: A head
- **WHEN** the user clicks a run handle
- **THEN** the cursor is there

### Requirement: Click in an open body
A click in an open body SHALL select its block.

#### Scenario: A body
- **WHEN** the user clicks inside an open detail
- **THEN** the block is selected

### Requirement: No close by a click in a body
A click in an open body SHALL close nothing.

#### Scenario: A body
- **WHEN** the user clicks inside an open detail
- **THEN** it stays open

### Requirement: Click on a message or a question
A click on a message or question SHALL select it.

#### Scenario: A message
- **WHEN** the user clicks a message
- **THEN** it is selected

### Requirement: Click on blank lines and dividers
A click on a blank line or a turn divider SHALL do nothing.

#### Scenario: A divider
- **WHEN** the user clicks a turn divider
- **THEN** nothing changes

### Requirement: Transcript rules on the terminal route
The daemon terminal route SHALL follow the wheel and click rules of the
transcript.

#### Scenario: A click message
- **WHEN** a `click` message lands in an open body
- **THEN** the step stays open

### Requirement: Moves of the transcript
The transcript SHALL move only when the reader moves it, or when the view
follows the newest lines.

#### Scenario: A read of older steps
- **GIVEN** a view that does not follow
- **WHEN** older steps arrive above
- **THEN** the view does not move

### Requirement: Following view
A transcript scrolled to its end SHALL follow the new lines.

#### Scenario: At the end
- **GIVEN** a view at the end
- **WHEN** new lines arrive
- **THEN** the view shows them

### Requirement: Held rows of a view that does not follow
A view that does not follow SHALL keep the blocks on its screen at their rows.
Lines that come or go above the view do not move it: a read of older steps, and
a step that goes into a closed run.

#### Scenario: A step into a closed run
- **GIVEN** a closed run above the view
- **WHEN** a step goes into it
- **THEN** the view stays

### Requirement: Wheel and page from the seen screen
Each wheel notch and page key SHALL move the view from the screen that the
reader sees, also after a block closes.

#### Scenario: After a close
- **GIVEN** a block that closed
- **WHEN** the wheel turns one notch
- **THEN** the view moves from the seen screen at once

### Requirement: Head row of an opened block
A block that the reader opens SHALL keep its head row on its screen row when its
body fits below that row in the view.

#### Scenario: A fitting body
- **GIVEN** a body that fits below the head
- **WHEN** the block opens
- **THEN** the head stays on its row

### Requirement: Opened block with a tall body
When the body does not fit, the view SHALL move up until the last body row
shows, and stop when the head row is on the first row of the view.

#### Scenario: A tall body
- **WHEN** a block with a body taller than the room opens
- **THEN** the view moves up, at most until the head is on the first row

### Requirement: Body that arrives after the open
The head row rules SHALL also hold where the body arrives after the open, for
example after `reading the steps…` or `reading the detail…`, unless the reader
moved the view first.

#### Scenario: A moved view
- **GIVEN** a block whose body is read
- **WHEN** the reader scrolls before it arrives
- **THEN** the view does not move

### Requirement: Ways to open a block
The head row rules SHALL hold for Enter, Right, a click on the head, Ctrl-O,
`r`, and a click on the `N more lines` row.

#### Scenario: Each way
- **WHEN** a step is opened in each of these ways
- **THEN** its detail shows by the same rules

### Requirement: New lines sign below an opened block
The sign `↓ new lines below` SHALL NOT hide the last body row of the block.

#### Scenario: A sign and a body
- **WHEN** an opened body ends at the bottom with new lines below
- **THEN** its last row stays visible

### Requirement: Head row of a closed block
A block that the reader closes SHALL keep its head row on its screen row, also
while the view follows.

#### Scenario: A close
- **WHEN** the reader closes a block in a following view
- **THEN** its head stays on its row

### Requirement: Sign of new lines below
When new lines come at the end below a view that does not follow, the last row
of the transcript SHALL show a sign.

#### Scenario: New lines
- **GIVEN** a view that does not follow
- **WHEN** new lines arrive
- **THEN** the sign shows, and the cursor stays above it as Down moves

### Requirement: Return to the newest line
End, or a click on the sign, SHALL return to the newest line. End does this in
the transcript zone, and in the input zone while the box is empty.

#### Scenario: End in the empty box
- **GIVEN** an empty box and a view that does not follow
- **WHEN** the user presses End
- **THEN** the view returns to the newest line and drops a pending open

### Requirement: Redraw at a resize
A resize SHALL draw the whole screen again from the view, at the new size.

#### Scenario: A resize
- **WHEN** the terminal size changes
- **THEN** the screen is drawn again

### Requirement: No line lost at a resize
No line SHALL be lost at a resize.

#### Scenario: A narrower terminal
- **WHEN** the width shrinks
- **THEN** every line is still there

### Requirement: Top item at a resize
The top item of the view SHALL stay at the top after a resize.

#### Scenario: A scrolled view
- **GIVEN** a view scrolled to an item
- **WHEN** a resize happens
- **THEN** that item stays at the top

### Requirement: Margin at each size
The margin of the transcript (see "Margin of the transcript") SHALL hold at each
size.

#### Scenario: A narrow screen
- **WHEN** the screen is narrow
- **THEN** the margin stays

### Requirement: Smallest screen
The screen SHALL still fit 60 columns by 24 rows.

#### Scenario: A small terminal
- **WHEN** the terminal is 60 by 24
- **THEN** the screen fits

### Requirement: Same screen on ANSI
The screen on an ANSI terminal SHALL be the screen that the console draws with
no terminal.

#### Scenario: Two screens
- **WHEN** one view is drawn to ANSI and to a screen with no terminal
- **THEN** both read the same

### Requirement: Permission picker under its call
A pending permission SHALL draw its picker under its tool call row in the
transcript.

#### Scenario: A pending permission
- **WHEN** a permission waits
- **THEN** the picker is under its call, before later transcript text

#### Scenario: The inline block
- **WHEN** a permission waits
- **THEN** its inline picker shows

### Requirement: Block of a permission
The block of a permission SHALL keep the call text and numbered options in turn
order.

#### Scenario: A block
- **WHEN** it draws
- **THEN** the call text comes before the options

### Requirement: Auto-approved call
An auto-approved call SHALL remain an ordinary tool step and fold with its run.

#### Scenario: An auto call
- **WHEN** `auto` approves a call
- **THEN** the call is a normal step in its run

### Requirement: Live permission by cursor or click
The transcript cursor or a click on a pending permission's call SHALL make that
permission live.

#### Scenario: Two permissions
- **WHEN** the user clicks the second call
- **THEN** its permission is live

### Requirement: Live permission with the input keys
Input focus SHALL keep the permission live.

#### Scenario: Back to input
- **GIVEN** a permission made live
- **WHEN** the keys go to the input
- **THEN** it stays live

### Requirement: Other pending permissions
Other pending permissions SHALL show plain options without a pick.

#### Scenario: Two permissions
- **WHEN** two permissions wait
- **THEN** only the live one has a pick

### Requirement: No permission above the input
Nothing above the input SHALL repeat the permission or its options.

#### Scenario: A pending permission
- **WHEN** it draws
- **THEN** no row above the input repeats it

### Requirement: Waiting row of a live permission
While the live permission is off screen, the shared waiting row SHALL show `◇
permission waiting`.

#### Scenario: Off screen
- **GIVEN** a live permission scrolled away
- **WHEN** the screen draws
- **THEN** the waiting row shows

### Requirement: First answer key of a hidden permission
The first answer key for an off-screen permission SHALL scroll its block into
view without changing or sending the answer.

#### Scenario: A number key
- **GIVEN** an off-screen permission
- **WHEN** the user presses `1`
- **THEN** the block scrolls into view and nothing is sent

### Requirement: Click on the permission waiting row
A click on the waiting row of a permission SHALL scroll to that block.

#### Scenario: A click
- **WHEN** the user clicks the waiting row
- **THEN** the permission block shows

### Requirement: Enter with two pending permissions
With two or more pending permissions Enter SHALL send no answer: the daemon
holds one receiver per session and an answer names no request.

#### Scenario: Two permissions
- **WHEN** the user presses Enter
- **THEN** nothing is sent

### Requirement: Click on a permission option
A click on an option of a pending permission, with its call in view and shown
whole and no other permission pending, SHALL make it live and answer with that
option.

#### Scenario: One pending permission
- **GIVEN** one pending permission, with its call in view and shown whole
- **WHEN** the user clicks an option
- **THEN** it is answered with that option

### Requirement: Click that only picks an option
With two or more pending, or where the bar cannot show the whole call, a click
on an option SHALL only pick the option.

#### Scenario: Two pending
- **WHEN** the user clicks an option while two wait
- **THEN** the option is picked and nothing is sent

### Requirement: Click with the call out of view
With the call of the permission out of view, a click on an option SHALL scroll
back to it.

#### Scenario: An offscreen call
- **WHEN** the user clicks an option
- **THEN** the view scrolls to the call

### Requirement: No answer with the call out of view
With the call of the permission out of view, a click on an option SHALL answer
nothing.

#### Scenario: An offscreen call
- **WHEN** the user clicks an option
- **THEN** nothing is sent

### Requirement: Drag on a permission option
A drag that starts on an option SHALL answer nothing (see "Click at the
release").

#### Scenario: A drag
- **WHEN** the user drags from an option
- **THEN** nothing is answered

### Requirement: Reveal of a subagent call
A call in a subagent lane SHALL reveal in that lane, not in the lane of its
permission.

#### Scenario: A child's call
- **WHEN** its permission is shown
- **THEN** the view opens the lane of the call

### Requirement: Waiting row of a live question
While a row of the live question is out of view, a waiting row SHALL show `◇
question waiting`.

#### Scenario: A partly hidden question
- **GIVEN** one row of the live question is out of view
- **WHEN** the screen draws
- **THEN** the waiting row shows

### Requirement: Waiting row of a hidden permission row
While a row of the live permission is out of view, a waiting row SHALL show for
it too.

#### Scenario: A partly hidden permission
- **GIVEN** one row of the live permission is out of view
- **WHEN** the screen draws
- **THEN** the waiting row shows

### Requirement: Waiting row in the terminal console
In the terminal console, the waiting row SHALL be a row above the input.

#### Scenario: Place
- **WHEN** a waiting row shows
- **THEN** it is above the input

### Requirement: Waiting row in the desktop console
The desktop console SHALL show the waiting row in row 1 of its status rows,
under the input, and not over the transcript (`desktop-app`, "Waiting row of the
live request", "Waiting row in status row 1").

#### Scenario: Desktop
- **WHEN** the desktop console has a hidden live item
- **THEN** row 1 shows the waiting row

### Requirement: No waiting row for an item in view
While the whole live question or permission is in view, no waiting row SHALL
show.

#### Scenario: All in view
- **GIVEN** a live question wholly in view
- **WHEN** the screen draws
- **THEN** no waiting row shows

### Requirement: Item taller than the transcript
An item taller than the transcript is never whole in view. Its first row in view
SHALL end the waiting row, so the key that scrolls to it is not asked twice.

#### Scenario: A tall question
- **GIVEN** a question taller than the screen
- **WHEN** its first row is in view
- **THEN** the waiting row goes

### Requirement: Terminal waiting row on the last row
In the terminal console, the waiting row SHALL take the last row of the
transcript.

#### Scenario: A waiting row
- **WHEN** it shows
- **THEN** it is on the last transcript row

### Requirement: No doubled row above the waiting row
In the terminal console, the rows above the waiting row SHALL be drawn one time:
no row shows twice, and no row holds characters of two lines.

#### Scenario: A waiting row
- **WHEN** it shows
- **THEN** each transcript line is drawn one time

### Requirement: Waiting row after a sent answer
The waiting row SHALL go when the answer is sent, before the daemon holds the
answer.

#### Scenario: A sent answer
- **WHEN** the answer is sent
- **THEN** the waiting row and the input hint go at once

### Requirement: Keys of a sent question
A sent question SHALL take no more keys.

#### Scenario: A second key
- **GIVEN** a sent question
- **WHEN** the user presses a key
- **THEN** the question does not take it

### Requirement: Sent permission drawn until marked
A sent permission SHALL stay drawn with its pick until the daemon marks it.

#### Scenario: A sent permission
- **GIVEN** a sent permission that scrolls out of view
- **WHEN** the screen draws
- **THEN** it stays quiet and drawn with its pick

### Requirement: Refused answer waits again
A question whose answer was refused SHALL wait again.

#### Scenario: A refusal
- **WHEN** the daemon refuses an answer
- **THEN** the question waits again

### Requirement: Live item in no tab row
A live question or permission with no row in the open tab, as on a subagent tab,
SHALL count as out of view.

#### Scenario: A subagent tab
- **GIVEN** a live question and an open subagent tab
- **WHEN** the screen draws
- **THEN** the waiting row shows

### Requirement: First answer key of a hidden question
For a question that owns the keys and is out of view, the first answer key SHALL
scroll it into view.

#### Scenario: A number key
- **GIVEN** an off-screen question
- **WHEN** the user presses a number
- **THEN** the question scrolls into view

### Requirement: Answer kept by the first key of a hidden question
The first answer key of a hidden question SHALL NOT change the answer.

#### Scenario: A number key
- **GIVEN** an off-screen question
- **WHEN** the user presses a number
- **THEN** the answer is unchanged

### Requirement: Next key of a shown question
After the key that scrolls a question into view, the next key SHALL act on the
question.

#### Scenario: The second key
- **GIVEN** a question that the first key scrolled into view
- **WHEN** the user presses a number
- **THEN** it picks a choice

### Requirement: Typed text of a shown question
Typed text SHALL still come from the input box.

#### Scenario: An own answer
- **WHEN** the user answers with typed text
- **THEN** the text comes from the box

### Requirement: Typed prompt past a hidden question
Enter with typed text on a field that takes no text SHALL be a prompt: it is
sent.

#### Scenario: A prompt
- **GIVEN** a hidden question of a choice field with no companion field, and
  text in the box
- **WHEN** the user presses Enter
- **THEN** the prompt is sent

### Requirement: No scroll for a typed prompt
A typed prompt past a hidden question SHALL NOT scroll the view.

#### Scenario: A prompt
- **GIVEN** a hidden question and text in the box
- **WHEN** the user presses Enter
- **THEN** the view does not move

### Requirement: Click on the question waiting row
A click on the waiting row SHALL also scroll the live question into view.

#### Scenario: A click
- **WHEN** the user clicks `◇ question waiting`
- **THEN** the question scrolls into view

### Requirement: Permission picker on a resize
The permission picker SHALL keep its call and selected choice visible after a
resize and on a short screen.

#### Scenario: A short screen
- **WHEN** the screen shrinks
- **THEN** the call and the picked option stay visible

### Requirement: Top rule of a permission
The top rule of a permission SHALL have the mark `◇` and the label `permission`
in the warning colour.

#### Scenario: The rule
- **WHEN** a permission draws
- **THEN** its rule reads `◇ permission`

### Requirement: Content of a permission picker
Under the top rule of a permission SHALL be the question, then the exact call it
allows, bold and whole: the icon of its kind and its subject, never cut. Then
the reason of the AI, where it gave one, and the numbered options.

#### Scenario: An AI reason
- **GIVEN** a request with a reason of the AI
- **WHEN** it draws
- **THEN** the question, the call, the reason and the options show in order

### Requirement: Tag of a lasting answer
An option whose answer lasts after this call, `allow_always` or `reject_always`,
SHALL have a ` · remembered` tag in the warning colour.

#### Scenario: Allow always
- **WHEN** an `allow_always` option draws
- **THEN** it has ` · remembered`

### Requirement: Place of the lasting tag
The ` · remembered` tag SHALL follow the last row of the label where it fits.
Otherwise the whole tag takes its own row, as the recommended tag does (see
"Place of the recommended tag"). Only a tag wider than that row wraps.

#### Scenario: A label that fills its row
- **WHEN** the label leaves no room for the tag
- **THEN** the whole tag is on its own row inside the width

### Requirement: Picked option rows in the fit
The picked option's rows, its tag included, SHALL count toward the fit that lets
Enter answer.

#### Scenario: A wrapped tag
- **WHEN** the picked option's tag wraps
- **THEN** its rows count in the fit

### Requirement: Recommendation in the live picker
The live picker SHALL keep the recommendation tag and the agent's reason (see
"Recommended tag of a choice").

#### Scenario: A recommended option
- **WHEN** the live picker draws
- **THEN** the tag and the reason show

### Requirement: Start pick of a new permission
A new permission SHALL start on its first `allow_once` option, else on its first
option that is not `allow_always`.

#### Scenario: An allow once option
- **WHEN** a permission with `allow_always` then `allow_once` arrives
- **THEN** `allow_once` is picked

### Requirement: No pick of all-lasting options
Where every option is `allow_always`, no option SHALL be picked.

#### Scenario: All lasting
- **GIVEN** a permission whose every option lasts
- **WHEN** the permission draws
- **THEN** no option is picked

### Requirement: Enter on all-lasting options
Where every option is `allow_always`, Enter SHALL send nothing until Up, Down or
a number picks one.

#### Scenario: Enter with no pick
- **GIVEN** a permission whose every option lasts
- **WHEN** the user presses Enter
- **THEN** nothing is sent

### Requirement: No lasting allow by Enter alone
Enter on a new request SHALL never give a lasting allow by itself.

#### Scenario: A new request
- **WHEN** the user presses Enter at once
- **THEN** no `allow_always` is sent

### Requirement: Picker that does not fit
Where the picker does not fit, its top rule, the call and the picked option
SHALL take the rows first. The question, the reason and the other options take
the rows left.

#### Scenario: A short terminal
- **WHEN** the picker does not fit
- **THEN** the rule, call and pick show first

### Requirement: Enter on a hidden call
Enter SHALL never answer a call that the picker does not show.

#### Scenario: A hidden call
- **WHEN** the picker cannot show the call
- **THEN** Enter sends nothing

### Requirement: Call that does not fit
Where the rule, the whole call and the picked option do not fit, the picker
SHALL show the rule, the start of the call and `the call does not fit · a taller
terminal answers it` in the warning colour.

#### Scenario: A very short terminal
- **WHEN** the call does not fit
- **THEN** the warning shows

### Requirement: No send of a call that does not fit
Where the rule, the whole call and the picked option of a permission picker do
not fit, Enter SHALL send nothing.

#### Scenario: Enter
- **GIVEN** a call that does not fit
- **WHEN** the user presses Enter
- **THEN** nothing is sent

### Requirement: Keys of a permission
The permission SHALL take the keys of console input's permission answer (see
"Permission answer by console input"): Up, Down and a number pick, and Enter
sends the option.

#### Scenario: A number and Enter
- **WHEN** the user presses `2` and Enter
- **THEN** the second option is sent

### Requirement: Retries of question reads
Failed question reads SHALL retry at most three times per snapshot; a reconnect
permits another attempt.

#### Scenario: A failing read
- **GIVEN** a question read that fails
- **WHEN** it fails three times
- **THEN** it retries no more until a reconnect

### Requirement: Question placeholder of the input
With a loaded question that owns the keys, the input placeholder SHALL say
`Enter answers the question`. It shows only while a question waits for an
answer: once the answer is sent, the placeholder is the ordinary one.

#### Scenario: A waiting question
- **WHEN** a question owns the keys
- **THEN** the placeholder says `Enter answers the question`

### Requirement: Read of a question form
The console SHALL read a question's form from `GET /v1/sessions/{id}/questions`.

#### Scenario: A question
- **WHEN** a question arrives
- **THEN** the console reads its form from that route

### Requirement: Content of the input zone
The input zone SHALL hold the input box, the prompt history, the slash commands,
the queued prompts and Ctrl-C.

#### Scenario: An input zone
- **WHEN** the console draws
- **THEN** the zone holds them

### Requirement: Prompt history past a truncated trajectory
On a truncated trajectory, the host SHALL read the prompt history through the
pages of older turns of the trajectory (`trajectory`), at most four pages of 50
turns.

#### Scenario: A long session
- **GIVEN** a truncated trajectory
- **WHEN** the user walks the history
- **THEN** it reaches back through older pages, oldest first

#### Scenario: A page that cannot be read
- **WHEN** an older page read fails
- **THEN** the history ends with what it has

### Requirement: Prompt history on the terminal route
The terminal route SHALL read the prompt history through the pages of older
turns, at most four pages of 50 turns, on a truncated trajectory.

#### Scenario: The terminal
- **WHEN** the user walks the history on the terminal route
- **THEN** it reaches the older pages

### Requirement: Slash commands of the input
The slash commands SHALL be the commands of the session in the trajectory.

#### Scenario: A slash
- **WHEN** the user types `/`
- **THEN** the session's commands show, and Tab completes the pick

### Requirement: Queued mark of a sent prompt
A sent prompt SHALL show `○ queued` under it until a new console turn holds its
text, or a message of a turn that the user sent (see "Steered message in the
transcript").

#### Scenario: A prompt behind a turn
- **WHEN** a prompt is sent during a turn
- **THEN** it shows `○ queued` until its turn

### Requirement: Row of a daemon queued message
A message of the daemon's queue SHALL show as a `○ queued` row above the input
box, also in a console that did not send it (`acp-runtime`, "Queued entries in a
console").

#### Scenario: Another console
- **GIVEN** a message queued by one console
- **WHEN** another console draws the session
- **THEN** it shows the `○ queued` row

### Requirement: Pending block of a queued message
Once a message of the daemon's queue shows as a `○ queued` row, its pending
block SHALL show no more (see "List of the queued messages").

#### Scenario: Once only
- **GIVEN** a sent prompt that the daemon queues
- **WHEN** it shows
- **THEN** it shows one time

### Requirement: Empty transcript
A transcript with no turn SHALL say what the box does and where the keys are, in
two dim rows.

#### Scenario: A new session
- **WHEN** a session with no turn opens
- **THEN** two dim rows explain the box and the keys

### Requirement: Box with the keys
The box that has the keys SHALL show the accent colour on its top rule and its
prompt `❯`.

#### Scenario: Input keys
- **WHEN** the input has the keys
- **THEN** its rule and prompt are in the accent colour

### Requirement: Box without the keys
The box without the keys SHALL be dim.

#### Scenario: Transcript keys
- **WHEN** the transcript has the keys
- **THEN** the box is dim

### Requirement: Refused prompt
A refused prompt SHALL leave the queue and go back to the input box.

#### Scenario: A refusal
- **WHEN** the daemon refuses a prompt
- **THEN** it is back in the box

### Requirement: Refusal of a prompt shown
The console SHALL show the refusal of a prompt, with its reason, under the
transcript.

#### Scenario: A refusal
- **WHEN** the daemon refuses a prompt
- **THEN** the reason shows under the transcript

#### Scenario: A refusal with attachments
- **WHEN** a prompt with attachments is refused
- **THEN** the reason shows

### Requirement: First Ctrl-C arms the leave
One Ctrl-C SHALL arm the leave and row 1 says so (see "Notes that replace the
left side of row 1").

#### Scenario: One press
- **WHEN** the user presses Ctrl-C
- **THEN** row 1 says so and the console stays

### Requirement: Leave by Ctrl-C
A second Ctrl-C SHALL leave.

#### Scenario: Two presses
- **WHEN** the user presses Ctrl-C two times
- **THEN** the console leaves

### Requirement: Leave by Ctrl-D
Ctrl-D SHALL leave only with an empty input box.

#### Scenario: Text in the box
- **GIVEN** text in the box
- **WHEN** the user presses Ctrl-D
- **THEN** the console stays and the text is kept

### Requirement: Escape on error notices
Escape SHALL dismiss error notices before its other actions.

#### Scenario: A notice and a running turn
- **GIVEN** an error notice and a running turn
- **WHEN** the user presses Escape
- **THEN** the notice goes and the turn runs on
- **AND** the typed text stays

### Requirement: Printed format on leaving
On leaving, the console SHALL keep the existing printed format, distinct from
the interactive transcript.

#### Scenario: A leave
- **WHEN** the user leaves
- **THEN** the printed turns have the log format

### Requirement: Turns printed on leaving
On leaving, the console SHALL print the turns that this attach showed, folded,
as `ariadne session logs` prints them.

#### Scenario: A leave
- **WHEN** the user leaves after two turns
- **THEN** both print folded

#### Scenario: The closing words
- **WHEN** the console closes
- **THEN** it says whether the session still runs

### Requirement: Limit of the printed turns
The console SHALL print the newest 20 turns at most on leaving, then a hint to
`ariadne session logs <id> --steps`.

#### Scenario: Many turns
- **GIVEN** more than 20 turns shown
- **WHEN** the user leaves
- **THEN** 20 print, then the hint

### Requirement: Questions in the printed format
The question message and the answer bar SHALL NOT change the printed format on
leaving.

#### Scenario: A question in a shown turn
- **WHEN** the user leaves
- **THEN** it prints in the log format

### Requirement: Leave of an ended session
A session that ended before the attach SHALL leave after its snapshot.

#### Scenario: An ended session
- **WHEN** the user attaches to it
- **THEN** the console shows its snapshot and leaves

### Requirement: Detail of an open call step
An open tool call step SHALL read its detail from the detail route
(`trajectory`) and show it by its kind.

#### Scenario: An open call
- **WHEN** a step opens
- **THEN** its detail is read and shown by its kind

### Requirement: Command detail rows
A command SHALL show its command only when the text of its row does not hold the
whole command, then its working directory, its output, its exit code and the
signal that ended it.

#### Scenario: A short command
- **GIVEN** a row that holds the whole command
- **WHEN** it opens
- **THEN** the command does not repeat

#### Scenario: A multiline title
- **GIVEN** a title whose lines the row lost
- **WHEN** it opens
- **THEN** the whole command shows

#### Scenario: A second title line
- **GIVEN** an unrelated second line of the title
- **WHEN** a whole command opens
- **THEN** it does not repeat

### Requirement: Cut command output
Where the output was cut, a line above it SHALL say so.

#### Scenario: A cut output
- **WHEN** a cut output opens
- **THEN** a line above it says it was cut, and a signal shows where one ended
  it

### Requirement: Terminal of another call
A call of a kind other than a command that ran in a terminal SHALL show its
detail, then its terminal as a command shows.

#### Scenario: An edit in a terminal
- **WHEN** it opens
- **THEN** the diff shows, then the terminal

### Requirement: Permission answer in a detail
The detail of a call that had a permission SHALL end with the answer and who
decided, also in the raw view and where the detail failed to read: the answer
and its decider, the reason of the AI and the learned rule, each where it
exists.

#### Scenario: A learned allow
- **WHEN** the detail of an allowed call opens
- **THEN** it ends with the answer and each decider

#### Scenario: A failed read
- **WHEN** the detail read fails
- **THEN** the answer and deciders still show

#### Scenario: A raw view
- **GIVEN** a call that had a permission
- **WHEN** `r` is pressed
- **THEN** the answer and deciders show

### Requirement: Edit detail
The open detail of an edit SHALL show each file as a coloured diff.

#### Scenario: Two files
- **WHEN** an edit of two files opens
- **THEN** two coloured diffs show

### Requirement: Read detail
The open detail of a read SHALL show the path and the line, then the file text
coloured by the grammar of its language.

#### Scenario: A Rust file
- **WHEN** a read opens
- **THEN** the path, line and coloured text show

### Requirement: Search and fetch details
The open detail of a search and of a fetch SHALL show what they looked for and
what they found.

#### Scenario: A search
- **WHEN** a search opens
- **THEN** its pattern and results show

### Requirement: Detail of another call
The open detail of a call other than a command, an edit, a read, a search and a
fetch SHALL show its content, under its raw input as coloured JSON.

#### Scenario: A generic call
- **WHEN** it opens
- **THEN** its raw input shows as coloured JSON above its content

### Requirement: Input and output labels of a detail
A generic, command, search or fetch detail that shows an input and an output
SHALL have a dim `input` row above the input and a dim `output` row above the
output.

#### Scenario: Both
- **WHEN** a detail with both opens
- **THEN** each has its label

### Requirement: Detail with no label row
A detail that shows only one of input and output SHALL have no label row, and a
diff and a file detail have no label row.

#### Scenario: Output alone
- **WHEN** a detail with only an output opens
- **THEN** it has no label

### Requirement: Raw payload of an empty detail
A call whose typed or generic detail draws no lines SHALL show its raw input and
raw output as coloured JSON in its place.

#### Scenario: A command with nothing but its command
- **WHEN** it opens
- **THEN** its raw payload shows

### Requirement: Raw output of a generic call with no content
A generic call with no content SHALL show its raw output under its input.

#### Scenario: Output only in the raw output
- **GIVEN** a call whose output is only in its raw output
- **WHEN** it opens
- **THEN** the output shows

### Requirement: Raw output of a drawn detail
A detail that draws lines SHALL stay as it is, and its raw output stays out.

#### Scenario: A typed detail with content
- **WHEN** it opens
- **THEN** its raw output does not show

### Requirement: Call with no detail
Where the detail of a call draws no lines and there is no raw payload, the call
SHALL show one line that says it has no detail.

#### Scenario: No payload
- **WHEN** an empty call opens
- **THEN** one line says it has no detail

### Requirement: JSON text of a detail
Text that parses whole as JSON, in a call's content, a fetch or the raw view,
SHALL draw indented and coloured as a `json` block is, with the keys of each
object in the order of the source text.

#### Scenario: A JSON fetch
- **WHEN** a fetch with JSON text opens
- **THEN** it is indented and coloured, keys in source order

#### Scenario: Untrusted markers in JSON text
- **GIVEN** JSON text with an escaped untrusted marker and a plain `<<<`
- **WHEN** it opens
- **THEN** the untrusted text keeps the highlight
- **AND** the JSON colour stays around the plain `<<<`

### Requirement: Markdown text of a detail
Any other text of a generic call or a fetch, one that does not parse whole as
JSON, and a note, an error, other open steps, the question of a permission and
the text of a question form SHALL draw as Markdown.

#### Scenario: A note
- **WHEN** a note opens
- **THEN** it draws as Markdown

#### Scenario: Untrusted text in a detail
- **GIVEN** a generic call or a fetch whose text is not JSON and holds an
  untrusted region
- **WHEN** it opens
- **THEN** it draws as Markdown with the highlight

### Requirement: Plain command output and search results
A command's output and a search's results SHALL stay plain and exact.

#### Scenario: Output that is JSON
- **GIVEN** command output that parses as JSON
- **WHEN** it opens
- **THEN** it stays plain

### Requirement: Escapes of a command output
A command's output SHALL draw without the escape sequences and the control
characters of its source, before it wraps and folds, so no row the fold keeps
starts inside a sequence.

#### Scenario: A colored output
- **GIVEN** command output with escape sequences
- **WHEN** it draws and folds
- **THEN** no part of a sequence shows

### Requirement: Extent of an escape sequence
An escape sequence of a command's output SHALL go as ECMA-48 bounds it: a CSI
sequence to its final byte, and a control string (DCS, OSC, SOS, PM, APC), in
its 7-bit or its 8-bit form, to BEL, `ESC \` or `ST`.

#### Scenario: A DCS string
- **WHEN** command output holds a device control string
- **THEN** it draws and copies nothing of it

### Requirement: Kept lines of a folded output
A folded output SHALL keep its last 12 lines.

#### Scenario: A long output
- **WHEN** an output of 100 lines opens
- **THEN** its last 12 lines show

### Requirement: Kept lines of a folded diff, file or JSON
A folded diff, file or raw JSON SHALL keep its first 24 lines.

#### Scenario: A long diff
- **WHEN** a diff of 40 lines opens
- **THEN** its first 24 lines show

### Requirement: Count of the left-out lines
Each fold SHALL show a count of the lines it left out, JSON and Markdown
included.

#### Scenario: A folded diff
- **WHEN** a diff of 40 lines opens
- **THEN** it counts the 16 lines left out

### Requirement: Whole step on demand
A second Enter or a click on the `N more lines` row SHALL show the step whole.

#### Scenario: A second Enter
- **GIVEN** a folded output
- **WHEN** the user presses Enter again
- **THEN** the whole output shows

### Requirement: New detail revision
A change of `detail_rev` SHALL read the detail again.

#### Scenario: A completion
- **GIVEN** an open running call
- **WHEN** its `detail_rev` changes
- **THEN** the detail is read again

### Requirement: Failed detail read
A detail read that fails, also on a host that cannot read the detail, SHALL show
the text of the step and the reason.

#### Scenario: A failed read
- **WHEN** the read of a detail fails
- **THEN** the step text and the reason show

#### Scenario: The terminal route
- **WHEN** the detail read of an open step fails on the terminal route
- **THEN** the step text and the reason show

### Requirement: Other open step
Any other open step, one that is no tool call, SHALL show its whole text under
its row.

#### Scenario: A thought
- **WHEN** a thought step opens
- **THEN** its whole text shows under it

### Requirement: Raw view of a call
In the transcript zone, `r` SHALL show the raw input and the raw output of the
tool call at the cursor, as indented, coloured JSON, with the keys in the order
of the source text, also where a terminal `key` message sends it.

#### Scenario: r on a call
- **WHEN** the user presses `r`
- **THEN** the raw input and output show

#### Scenario: The terminal route
- **WHEN** a `key` message of `r` arrives
- **THEN** the raw input and output of the call at the cursor show

### Requirement: Read of the raw view
The console SHALL read the raw view with `raw=true`.

#### Scenario: The request
- **WHEN** `r` is pressed
- **THEN** the detail is read with `raw=true`

### Requirement: Second raw key
A second `r` SHALL show the detail again.

#### Scenario: Twice
- **WHEN** `r` is pressed two times
- **THEN** the detail shows again

### Requirement: Strip of subagent links
A strip of links SHALL open the subagents of the session.

#### Scenario: A session with a subagent
- **WHEN** the console draws
- **THEN** a strip links it

### Requirement: No tab bar
The strip of links SHALL replace the tab bar.

#### Scenario: Tabs
- **WHEN** the console draws
- **THEN** there is no tab bar

### Requirement: Place of the strip
The strip SHALL be the first row of the area above the input, so the plan line
(see "Plan line above the input") follows it, then the input.

#### Scenario: A plan and a strip
- **GIVEN** a session with a plan and a subagent
- **WHEN** the console draws
- **THEN** the strip comes first, then the plan line, then the input

### Requirement: Permissions and questions in the transcript
Permissions and questions SHALL stay in the transcript.

#### Scenario: A permission and a strip
- **WHEN** a permission waits and subagents run
- **THEN** the permission is in the transcript

### Requirement: Top row of the screen
The top row of the screen SHALL belong to the transcript.

#### Scenario: A strip
- **WHEN** the console draws
- **THEN** the top row is transcript

### Requirement: Links of the strip
The strip SHALL link `main` first, then each subagent that runs now and each
subagent of the newest turn, in start order.

#### Scenario: Running and newest
- **GIVEN** an older done subagent, a running one and one of the newest turn
- **WHEN** the strip draws
- **THEN** it links `main`, then the last two in start order

### Requirement: Width of the strip
The strip SHALL show at every width where the session has a subagent.

#### Scenario: A narrow screen
- **WHEN** the screen is narrow
- **THEN** the strip still shows

### Requirement: Strip with no current subagent
Where no subagent runs or is of the newest turn, the strip SHALL link `main` and
the newest subagent, so a subagent stays in reach.

#### Scenario: All done long ago
- **GIVEN** no subagent runs or belongs to the newest turn
- **WHEN** the strip draws
- **THEN** it links `main` and the newest subagent

### Requirement: Session with no subagent
A session with no subagent SHALL show no strip, and the transcript uses the row.

#### Scenario: No subagent
- **WHEN** the console draws
- **THEN** no strip shows

### Requirement: Content of a subagent link
A link SHALL show the state mark of the subagent and its title.

#### Scenario: A link
- **WHEN** a link draws
- **THEN** it has the state mark and title

### Requirement: Open subagent in the strip
The open subagent SHALL stay in the strip even when it neither runs now nor is
of the newest turn.

#### Scenario: An older open subagent
- **GIVEN** an open older subagent
- **WHEN** the strip draws
- **THEN** it shows after `main`

### Requirement: Open tab mark
The open tab, `main` included, SHALL be in brackets and reversed, so it is clear
without colour.

#### Scenario: The open tab
- **WHEN** a tab is open
- **THEN** it is bracketed and reversed

### Requirement: Narrow strip
A narrow strip SHALL cut the titles to four columns and keep the marks.

#### Scenario: Many subagents
- **WHEN** the strip does not fit
- **THEN** the titles are cut and the marks stay

### Requirement: Links round the open tab
A narrow strip SHALL then show the links round the open tab, with `‹` and `›`
where links are past an edge.

#### Scenario: Hidden links
- **WHEN** the cut links still do not fit
- **THEN** `‹` `›` mark the hidden links

### Requirement: Open tab of a narrow strip
In a narrow strip, from five columns, the open tab SHALL cut its own title
further, so its brackets, its state mark and the edge marks fit whole.

#### Scenario: Five columns
- **WHEN** the strip is five columns wide
- **THEN** the brackets, mark and edge marks fit

### Requirement: Summary row of a subagent
In `main`, a subagent SHALL be one summary row: the state mark, the subagent
icon `↳`, the name, the step count and the time.

#### Scenario: A subagent in main
- **WHEN** `main` draws
- **THEN** the subagent is one row

### Requirement: Summary row that does not open in place
The summary row SHALL NOT open in place.

#### Scenario: In place
- **WHEN** the user presses Right on a summary row
- **THEN** no steps show under it

### Requirement: Open of a subagent tab
Enter or a click on a summary row SHALL open the tab of that subagent.

#### Scenario: Enter
- **WHEN** the user presses Enter on a summary row
- **THEN** its tab opens

### Requirement: Subagent tab
A subagent tab SHALL show its task, then its steps with the rows of an open turn
(see "Rows of an open run", "Detail of an open call step" and "Tool step row").

#### Scenario: A tab
- **WHEN** a subagent tab opens
- **THEN** its task and steps show

### Requirement: Lane not named on steps
The steps of a subagent tab SHALL NOT name their lane.

#### Scenario: Rows
- **WHEN** the tab draws
- **THEN** no step names the subagent

### Requirement: Read of a subagent's steps
The console SHALL read a subagent's steps with `subagent=<id>` (`trajectory`,
"Steps of a subagent").

#### Scenario: A read
- **WHEN** a tab opens
- **THEN** the steps route is asked with `subagent`
- **AND** the tab is read again when its turn completes

### Requirement: Live steps of a running subagent
While the turn runs, the live steps of its lane SHALL join the steps of the tab.

#### Scenario: A live step
- **GIVEN** an open tab of a running subagent
- **WHEN** a step runs
- **THEN** it shows in the tab

### Requirement: Click on a strip link
A click on a link SHALL open its tab.

#### Scenario: A click
- **WHEN** the user clicks a link
- **THEN** its tab opens

### Requirement: Older subagent in reach
An older subagent SHALL stay reachable from its summary row in `main`.

#### Scenario: An old subagent
- **WHEN** it is not in the strip
- **THEN** its summary row still opens it

### Requirement: Keys between tabs
Ctrl-N SHALL move to the next tab and Ctrl-P to the tab before; the ends wrap.

#### Scenario: The last tab
- **GIVEN** the last tab
- **WHEN** the user presses Ctrl-N
- **THEN** the first tab opens

### Requirement: Escape in a subagent tab
Esc in a subagent tab SHALL return to `main`.

#### Scenario: Escape
- **WHEN** the user presses Esc in a tab
- **THEN** `main` shows

### Requirement: Tab key between zones in a tab
Tab SHALL still move between the zones in a subagent tab.

#### Scenario: Tab
- **WHEN** the user presses Tab in a subagent tab
- **THEN** the keys move to the other zone

### Requirement: View of each tab
Each tab SHALL keep its own view, as the transcript keeps it (see "Moves of the
transcript"), and its cursor row.

#### Scenario: Two tabs
- **GIVEN** a scrolled tab
- **WHEN** the user leaves and returns
- **THEN** the view and cursor stay

### Requirement: Input from every tab
The input SHALL send to the session from every tab.

#### Scenario: A prompt in a tab
- **WHEN** the user sends a prompt in a subagent tab
- **THEN** the session gets it

### Requirement: Plan line above the input
While a plan of entries has an entry that is not completed, or a `markdown` plan
has text, one plan line SHALL show above the input.

#### Scenario: An open entry
- **WHEN** a plan with an open entry exists
- **THEN** one plan line shows

#### Scenario: A markdown plan
- **WHEN** a `markdown` plan has text
- **THEN** one plan line shows

### Requirement: Width of the plan line
The plan line and its Ctrl-T view SHALL show at every width where the plan is
open.

#### Scenario: A narrow screen
- **WHEN** the screen is narrow
- **THEN** the plan line still shows

### Requirement: Line of an entries plan
The line of an entries plan SHALL have the count of the completed entries and
the entry in progress, else the next one.

#### Scenario: Two of five done
- **WHEN** the plan line draws
- **THEN** it shows the count and the entry in progress

### Requirement: Line of a markdown plan
The line of a `markdown` plan SHALL have no count: it has the first line of the
text, without its heading marks.

#### Scenario: A heading
- **WHEN** the first line is `## Plan`
- **THEN** the line shows `Plan`

#### Scenario: Trust delimiters
- **GIVEN** a title inside untrusted delimiters
- **WHEN** the line draws
- **THEN** it skips the delimiters, and an empty title has no separator

### Requirement: Open of the plan view
Ctrl-T, or a click on the plan line, SHALL open the line to the checklist, or
for a `markdown` plan to its text, and closes it again.

#### Scenario: Ctrl-T
- **WHEN** the user presses Ctrl-T two times
- **THEN** the view opens and closes

### Requirement: Checklist taller than its room
A checklist taller than its room SHALL show a part of its entries and a row with
the counts above and below.

#### Scenario: Thirty entries
- **WHEN** a long checklist opens
- **THEN** a part and the counts show

### Requirement: Later plan version
A later version of a plan SHALL replace its line and its view.

#### Scenario: An update
- **WHEN** a new plan version arrives
- **THEN** the line and view change

### Requirement: Removed plan
A removed plan SHALL show nowhere.

#### Scenario: A removal
- **WHEN** a plan is removed
- **THEN** no line or view shows it

### Requirement: Wheel over the checklist
The wheel over the open checklist SHALL scroll it. One notch moves three lines
at most, and no more than the checklist shows, so each entry can show, also on a
short terminal.

#### Scenario: A short terminal
- **WHEN** the wheel turns over a long checklist
- **THEN** every entry can be reached

### Requirement: Wheel outside the checklist
The wheel elsewhere than over the open checklist SHALL scroll the transcript.

#### Scenario: Over the transcript
- **GIVEN** an open checklist
- **WHEN** the wheel turns over the transcript
- **THEN** the transcript scrolls

### Requirement: Notice rows of a turn
A turn SHALL show a row for each warning note and each compaction in its
`notices` field (`trajectory`, "Notices of a turn"), open or folded.

#### Scenario: A folded turn
- **WHEN** a folded turn has a warning and a compaction
- **THEN** each has a row

### Requirement: Notices with no step read
The console SHALL read the notices from the turn and reads no steps for them.

#### Scenario: A closed turn
- **WHEN** its notices draw
- **THEN** no steps route is called

### Requirement: Notice as a cursor item
Each notice row SHALL be an item of the cursor.

#### Scenario: Down
- **WHEN** the cursor moves
- **THEN** it can rest on a notice row

### Requirement: Open of a notice
Enter SHALL open a notice row in place to its whole text.

#### Scenario: Enter on a notice
- **WHEN** the user presses Enter
- **THEN** its whole text shows

### Requirement: Count of the hidden notices
Where `notices_more` is above zero, one row SHALL give the count.

#### Scenario: More notices
- **WHEN** `notices_more` is 3
- **THEN** one row says 3

### Requirement: Notices of an unreadable open turn
An open turn SHALL show its notices also where its steps cannot be read.

#### Scenario: A failed step read
- **WHEN** an open turn's steps fail to read
- **THEN** its notices and count still show

### Requirement: No second row for a notice step
A step row of an open turn that is one of these notices SHALL NOT show again.

#### Scenario: A notice step
- **WHEN** an open turn reads its steps
- **THEN** each notice shows once

### Requirement: Info note rows
An info note SHALL show only in an open turn, as a step row.

#### Scenario: A folded turn
- **WHEN** a folded turn has an info note
- **THEN** no row shows it

### Requirement: Permission mark on a call row
An answered permission SHALL be a mark in the tail of the row of its call (see
"Tool step row").

#### Scenario: An answered permission
- **WHEN** it is answered
- **THEN** the row of its call has the mark

### Requirement: No mark for an automatic allow
An allow that `auto` or a learned permission gave SHALL show no mark.

#### Scenario: A learned allow
- **WHEN** the learned permission allows
- **THEN** the call row has no mark

### Requirement: Mark of an allow by the AI or the user
An allow by the AI or by the user SHALL show a dim mark.

#### Scenario: A user allow
- **WHEN** the user allows
- **THEN** the call row has a dim mark

### Requirement: Mark of a rejection
A rejection SHALL show a red mark.

#### Scenario: A learned rejection
- **WHEN** a `learn` mode rejection with an id of the agent arrives
- **THEN** the mark is red

#### Scenario: An ask rejection with a shared name
- **WHEN** an `ask` rejection's option shares a name
- **THEN** the mark is red

### Requirement: No permission row of its own
An answered permission SHALL have no row of its own where the row of its call
shows.

#### Scenario: A shown call
- **WHEN** the call row shows
- **THEN** no permission row shows

### Requirement: Mark in place of the picker
The answered mark SHALL replace the picker.

#### Scenario: An answer
- **GIVEN** a pending picker
- **WHEN** it is answered
- **THEN** the mark replaces the picker

### Requirement: Two status rows
Two status rows under the input box SHALL replace the status row and the footer.

#### Scenario: The screen
- **WHEN** the console draws
- **THEN** two rows are under the input and no footer

### Requirement: Status rows at every width
The two status rows SHALL show at every width.

#### Scenario: A narrow screen
- **WHEN** the console draws
- **THEN** both rows show

### Requirement: Order of row 1
Row 1, directly under the input, SHALL show in this order: the mark of the
session state, the state word with the count of the running tools and the title
of the newest, the clock of the running turn, the failed calls of the running
turn (`2 failed`) and the count of the subagents that run now (`2 agents
running`).

#### Scenario: A running turn
- **WHEN** two tools run and one failed
- **THEN** row 1 has these facts in order

### Requirement: Left side of row 2
Row 2, under row 1, SHALL show on its left the seat with its step (`agent ·
develop`), the host, the model and the mode, in this order, with ` · ` between
them.

#### Scenario: A column agent
- **WHEN** row 2 draws
- **THEN** it reads seat, host, model and mode

### Requirement: Host fact of row 2
The host of row 2 SHALL be the host of the task of the session, and `local` for
a task on this daemon and for a session with no task.

#### Scenario: An orchestrator
- **WHEN** row 2 draws
- **THEN** the host is `local`

### Requirement: Host in the terminal console
The terminal console SHALL print the host as `on <host>`.

#### Scenario: A remote task
- **WHEN** the terminal draws row 2
- **THEN** it reads `on <host>`

### Requirement: Host in the desktop console
The desktop console SHALL show the host icon (`desktop-app`, "Host icon in the
console status row").

#### Scenario: Desktop
- **WHEN** the desktop draws row 2
- **THEN** the host has its icon

### Requirement: Seat and host in both console hosts
Both hosts of the console SHALL read the seat and the host as they read the name
of the window.

#### Scenario: Two hosts
- **WHEN** attach and the terminal route draw
- **THEN** both show the same seat and host

### Requirement: Right side of row 2
The right side of row 2 SHALL touch the right edge.

#### Scenario: A full row
- **WHEN** row 2 draws
- **THEN** the right side ends at the right edge

### Requirement: Facts on the right side of row 2
The right side of row 2 SHALL show the context meter, the session tokens and the
cost, for example `▰▰▰▱▱▱▱▱ 42% 84k/200k · ↑1.2M 89.1% ↓45k · $1.42`.

#### Scenario: A full row
- **WHEN** row 2 draws
- **THEN** the meter, tokens and cost show

### Requirement: Context meter
The meter SHALL be a bar of 8 cells, the share of the context window and its
tokens.

#### Scenario: 42 percent
- **WHEN** the context is 84k of 200k
- **THEN** the bar, `42%` and `84k/200k` show

### Requirement: Session tokens of row 2
The session tokens SHALL be the input, the share of it that the cache served,
and the output, in the format of the desktop app figure and of the CLI usage
cell.

#### Scenario: A spend
- **WHEN** tokens are shown
- **THEN** they read input, cached share and output

### Requirement: Cache share with no input
The cache share SHALL be `0.0%` with no input.

#### Scenario: No input
- **WHEN** the input is zero
- **THEN** the share reads `0.0%`

### Requirement: Cost on row 2
The cost SHALL be the `usage.cost_usd` of the session
(`http-api-event-stream-and-usage`), not the total that the agent reports.

#### Scenario: A cost
- **WHEN** the session has a cost
- **THEN** row 2 shows the session's cost

### Requirement: Spelling of the cost
The console SHALL spell the cost as "Mark of an estimated cost" in
`command-line-interface` gives it, as `~$1.42 est.` for an estimate.

#### Scenario: An estimate
- **WHEN** the cost is an estimate
- **THEN** it reads `~$1.42 est.`

### Requirement: Empty cost
An empty cost SHALL show no fact.

#### Scenario: No cost
- **WHEN** the session has no cost
- **THEN** no cost shows

### Requirement: Gap between the sides of row 2
At least two blank columns SHALL separate the two sides of row 2.

#### Scenario: A full row
- **WHEN** both sides fit
- **THEN** two blank columns are between them

### Requirement: Colour of the context share
The context share and its bar SHALL show in the warning colour from 80% and in
the danger colour from 95%.

#### Scenario: 80 and 95 percent
- **WHEN** the share is 80% or 95%
- **THEN** it takes the warning or the danger colour, also in the status row

### Requirement: Session with no context size
A session with no context size SHALL show no bar and no share.

#### Scenario: No size
- **WHEN** the agent reports no window
- **THEN** no bar and no share show

### Requirement: Tokens with no context size
A session with no context size SHALL still show its session tokens.

#### Scenario: No size
- **WHEN** the agent reports no window
- **THEN** the tokens show

### Requirement: Fact not reported by the agent
A fact that the agent does not report SHALL NOT show.

#### Scenario: No mode
- **WHEN** the agent reports no mode
- **THEN** row 2 has no mode

### Requirement: Drop order of row 2
Where row 2 does not fit, it SHALL remove whole facts in this order: the session
tokens, the mode, the context size `84k/200k`, the bar, the seat and step, the
host, the cost, the model. The context share goes last.

#### Scenario: A narrowing screen
- **WHEN** the width shrinks
- **THEN** facts go in this order

### Requirement: Context share without its bar
Without the bar, the share SHALL show as `ctx 42%`.

#### Scenario: No bar
- **WHEN** the bar is dropped
- **THEN** the share reads `ctx 42%`

### Requirement: Short screen without row 2
Where row 2 leaves the transcript fewer than 6 rows, or holds no fact, row 2
SHALL NOT show, and the transcript keeps its row.

#### Scenario: A short screen
- **WHEN** the transcript would get 5 rows
- **THEN** row 2 does not show

### Requirement: Row 1 without row 2
Where row 2 does not show, row 1 SHALL also show the model, the context share
(`context 42%`) and the cost, after the count of the subagents.

#### Scenario: A short screen
- **WHEN** row 2 is hidden
- **THEN** row 1 has model, context and cost

### Requirement: Row 1 while row 2 shows
While row 2 shows, row 1 SHALL show no model, context or cost.

#### Scenario: Both rows
- **WHEN** both show
- **THEN** row 1 has no model, context or cost

### Requirement: No overlap in the status rows
No status row SHALL overlap another text, cut a wide glyph in half or go past
the right edge, at any width from 1 column up.

#### Scenario: Each width
- **WHEN** widths from 1 to 200 columns draw
- **THEN** each fact is whole, inside the edge and apart

### Requirement: State word of row 1
The state word SHALL be one of `starting`, `idle`, `thinking`, `running <N tools
· title of the newest>`, `waiting for you`, `failed` and `ended`.

#### Scenario: An idle session
- **WHEN** no turn runs
- **THEN** the word is `idle`

### Requirement: Running tools in the state word
The console SHALL derive `thinking` and `running <N tools · title>` from the
tool calls of the running turn that have not ended, as the web status row does
(`desktop-app`, "State word while calls run"): `running 2 tools · Run the
tests`, and `running 1 tool · Run the tests` for one.

#### Scenario: One tool
- **WHEN** one call runs
- **THEN** it reads `running 1 tool · <title>`

### Requirement: Title of the newest running tool
The tool title in the state word SHALL be the first line of the newest active
tool title that the trajectory supplies. It includes a call before the live step
window without a transcript page read.

#### Scenario: A call before the window
- **GIVEN** a running call older than the steps window
- **WHEN** row 1 draws
- **THEN** its title shows

### Requirement: Count of the running tools
The counts of the running tools SHALL be the larger of the calls in the live
window and the calls its runs count.

#### Scenario: Calls before the window
- **WHEN** the turn has calls before its steps
- **THEN** they are counted

### Requirement: Failed count of row 1
The failed fact SHALL count the failed tool calls of the running turn, and shows
only where there is one.

#### Scenario: No failure
- **WHEN** no call failed
- **THEN** no failed fact shows

### Requirement: Same text in both consoles
Both consoles SHALL say the same state word text.

#### Scenario: Two consoles
- **WHEN** one turn draws in both
- **THEN** the words are the same

### Requirement: State word only with a running turn
The `running` and `thinking` text SHALL show only while
`session.running_turn_id` names a turn.

#### Scenario: No running turn
- **WHEN** `running_turn_id` is null
- **THEN** no running text shows

### Requirement: Waiting state of row 1
`waiting for you` SHALL show in the warning colour, after the mark `◇`, while a
permission is pending or a question is open.

#### Scenario: A question
- **WHEN** a question is open
- **THEN** row 1 reads `◇ waiting for you`

### Requirement: Drop order of row 1
A narrow row 1 SHALL cut the text of the tools with an ellipsis first. Then it
drops whole facts, the lowest rank first: the cost, the model and the context
where row 1 shows them, then `? keys`, then the count of the subagents and the
failed fact, the clock, the state word and the mark.

#### Scenario: A narrow row
- **WHEN** the width shrinks
- **THEN** facts go in this order

#### Scenario: Drop of the keys hint
- **WHEN** the row narrows
- **THEN** `? keys` drops after the context and before the subagent count

### Requirement: Source of the model and the context
The model and the context SHALL come from the session state (`trajectory`).

#### Scenario: A change
- **WHEN** the session state changes
- **THEN** the rows show the new values

### Requirement: Model of the status row
The model of the status row SHALL be the model config option of the agent. Where
the agent sends none, it is the model of the session state, then the stored
model of the session row.

#### Scenario: No model option
- **GIVEN** an agent with no model option
- **WHEN** row 1 or 2 draws
- **THEN** it names the stored model

### Requirement: No title in the rows
The title of the session SHALL show in no row.

#### Scenario: Rows
- **WHEN** the console draws
- **THEN** no row has the title

### Requirement: Same rows and strip on both routes
The console of `ariadne attach` and the console of the daemon's terminal route
SHALL show the same two rows and the same strip.

#### Scenario: Both routes
- **WHEN** one session is open on both
- **THEN** the rows and strip are the same

### Requirement: Window title of the session
While the console is open it SHALL set the title of the terminal window to the
name of the session, `<title> · <seat> · <step>`.

#### Scenario: An open
- **WHEN** the console opens
- **THEN** the window is titled with the session name

#### Scenario: The window
- **WHEN** the console draws
- **THEN** the window title has them

### Requirement: Window title on leaving
The console SHALL set the window title back when the user leaves.

#### Scenario: A leave
- **WHEN** the user leaves
- **THEN** the old title is back

### Requirement: Title in the session name
The title in the session name SHALL be the one the listing shows: the pull
request's title with its URL beside it, `Fix the lint
(https://forge.test/r/pull/7)`, for a session that has a pull request the daemon
can read; else the title of its task; else of its goal; else the title the agent
gave the session.

#### Scenario: A pull request session
- **WHEN** its name is made
- **THEN** it has the pull request title and URL

#### Scenario: A lost task
- **WHEN** the task is gone
- **THEN** the goal's title is used

### Requirement: No key hints in the rows
The status rows SHALL show no key-hint string for a zone.

#### Scenario: A zone
- **WHEN** a zone has the keys
- **THEN** the rows show no hint for it

### Requirement: Line of a block with no text
An image, an audio block, a resource without text and a resource link SHALL show
as one line: `[<type>] <name>`.

#### Scenario: An image
- **WHEN** a message holds an image
- **THEN** it shows `[image] <name>`

### Requirement: Name of a block line
The name SHALL be the last part of the URI, else the MIME type, else the title
of a link, else its name.

#### Scenario: A URI
- **WHEN** a block has a URI
- **THEN** the name is its last part

### Requirement: Redraw of a changed block line
A change of a shown field SHALL draw the line again, also when the text of the
turn stays the same.

#### Scenario: A new link title
- **WHEN** only a link title changes
- **THEN** the line draws again

### Requirement: Tool step row
A tool step row SHALL have its state mark, then the icon of its kind from the
icons of the kinds, then its subject.

#### Scenario: A read row
- **WHEN** a read step draws
- **THEN** it has the mark, the read icon and the subject, and no kind word

### Requirement: Fallback icon
A kind with no icon SHALL have one fallback icon, `⋄`.

#### Scenario: An unknown kind
- **WHEN** a step of a kind with no icon draws
- **THEN** it has `⋄`

### Requirement: Group of read and search steps
Consecutive tool steps of kind `read` or `search` in one run SHALL fold into one
group row, which shows the subject of each step, cut to the width.

#### Scenario: Read, search, read
- **WHEN** three such steps are consecutive
- **THEN** one group row shows their subjects

### Requirement: Icon of a group
A group of one kind SHALL have the icon of that kind, and a group of both kinds
has the group glyph `☰`.

#### Scenario: Both kinds
- **WHEN** a group holds a read and a search
- **THEN** its icon is `☰`

### Requirement: Groups inside run folds
Each run SHALL group its read and search steps inside its fold, whatever their
status.

#### Scenario: A failed read in a run
- **WHEN** the run opens
- **THEN** it is in the group

### Requirement: End of a group
A step of a kind other than `read` or `search` SHALL end a group.

#### Scenario: An edit between reads
- **WHEN** an edit comes between two reads
- **THEN** the reads are in two places

### Requirement: Group of one step
A group of one step SHALL be a normal row.

#### Scenario: One read
- **WHEN** one read stands alone
- **THEN** it is a normal row

### Requirement: State of a group
The state mark of a group SHALL be running while a step in it runs, else failed
if a step failed, else completed.

#### Scenario: A failed step
- **WHEN** a group has a failed step and no running one
- **THEN** its mark is failed

### Requirement: Open of a group row
Enter on a group row SHALL open it and show its steps as rows.

#### Scenario: Enter
- **WHEN** the user opens a group
- **THEN** its steps show as rows

### Requirement: Detail of a step in a group
Each step row of an open group SHALL open its detail (see "Detail of an open
call step").

#### Scenario: A step of a group
- **WHEN** the user opens a row of the group
- **THEN** its detail shows

### Requirement: Diff counts of an edit row
An edit row SHALL show `+N -N` from its `diff_stat`, when it has one.

#### Scenario: An edit
- **WHEN** an edit with a `diff_stat` draws
- **THEN** the row shows the added and removed lines

### Requirement: Title and subject of a row
A tool step row SHALL show the first line of the title, and the subject after it
only when the title does not contain the subject.

#### Scenario: A subject in the title
- **WHEN** the title holds the subject
- **THEN** the subject does not repeat

### Requirement: Tail column of a row
The tail of each tool step row SHALL be in one column at the right edge: the
permission mark, the diff counts, then the duration.

#### Scenario: A long subject
- **WHEN** the subject has no room
- **THEN** the whole tail stays at the right edge

### Requirement: Keys hint of row 1
The right side of row 1 SHALL show `? keys`, which ends in the last column.

#### Scenario: Row 1
- **WHEN** row 1 draws
- **THEN** `? keys` ends in the last column

### Requirement: Notes that replace the left side of row 1
`reconnecting` and `ctrl-c again to leave` SHALL replace the left side of row 1
while they apply.

#### Scenario: Reconnecting
- **WHEN** the stream is down
- **THEN** row 1's left side reads `reconnecting`

### Requirement: Drop of the keys hint after a note
While `reconnecting` or `ctrl-c again to leave` shows, `? keys` SHALL drop after
it.

#### Scenario: A narrow row with a note
- **WHEN** the row narrows
- **THEN** the note is dropped first, and `? keys` drops after it

### Requirement: Keys overlay
`?` SHALL open an overlay that lists every key of the console, in a group for
each zone: the input, its box editing, a permission, a login, a question, the
transcript, the tabs, and the keys of every zone.

#### Scenario: An overlay
- **WHEN** the user presses `?`
- **THEN** every key shows in its group

### Requirement: Where the keys overlay opens
`?` SHALL open the overlay in the transcript zone and in an empty input box.

#### Scenario: Transcript zone
- **WHEN** `?` is pressed there
- **THEN** the overlay opens

### Requirement: Question mark typed in a box
`?` in a box that holds text SHALL type the character.

#### Scenario: Text in the box
- **WHEN** the user types `?`
- **THEN** the box gets `?`

### Requirement: Ctrl-B does nothing
Ctrl-B SHALL do nothing.

#### Scenario: Ctrl-B
- **WHEN** the user presses Ctrl-B
- **THEN** nothing changes

### Requirement: No Ctrl-B in the overlay
The overlay SHALL NOT list Ctrl-B.

#### Scenario: The list
- **WHEN** the overlay opens
- **THEN** it has no Ctrl-B

### Requirement: First row of the overlay
The first row of the keys overlay SHALL name the close and all keyboard scroll
keys.

#### Scenario: The first row
- **WHEN** the overlay opens
- **THEN** it names close and the scroll keys

### Requirement: Scroll of the overlay
While the keys overlay is open, Up, Down, `j`, `k`, PgUp, PgDn, Home and End
SHALL scroll its list where it is taller than the screen, so every key shows on
a 60 by 24 terminal.

#### Scenario: A small terminal
- **WHEN** the overlay is on 60 by 24
- **THEN** every key can be reached

### Requirement: Columns of the overlay
The groups of the keys overlay SHALL stand in columns where the width holds two
or more: a column takes 3 columns of indent, 14 of key, the longest description
and a gap of 2, and there are as many columns as fit across the width, and one
where fewer than two fit.

#### Scenario: A wide terminal
- **WHEN** the width holds three columns
- **THEN** three columns show

#### Scenario: A narrow terminal
- **WHEN** the width holds one
- **THEN** one column shows

### Requirement: Whole groups in the columns
Each group SHALL stay whole in one column with its keys under its heading, and
the groups keep their order down each column, then across.

#### Scenario: Columns
- **WHEN** the overlay has columns
- **THEN** no group is split and the order holds

### Requirement: Short overlay columns
The columns of the keys overlay SHALL be as short as the order of the groups
allows, so every key shows with no scroll on a 160 by 50 terminal.

#### Scenario: 160 by 50
- **WHEN** the overlay opens
- **THEN** every key shows with no scroll

### Requirement: No cursor under the overlay
While the overlay is open the screen SHALL show no text cursor. The cursor
returns to the input box when it closes.

#### Scenario: Open and close
- **WHEN** the overlay opens and closes
- **THEN** the cursor hides and comes back

### Requirement: Items the key list describes
The list of the keys overlay SHALL describe messages, questions, runs and steps.

#### Scenario: The list
- **WHEN** the overlay is read
- **THEN** it describes each

### Requirement: Drag in the key list
The keys overlay SHALL name the drag that selects text and copies it, and name
no Shift with a drag.

#### Scenario: The drag
- **WHEN** the overlay is read
- **THEN** it names the drag and no Shift

### Requirement: Close of the overlay
`?` or Esc SHALL close the overlay.

#### Scenario: Escape
- **WHEN** the user presses Esc
- **THEN** the overlay closes

### Requirement: Screen after the overlay
After the overlay closes, the transcript position and the input text SHALL stay
as they were.

#### Scenario: A scrolled view
- **WHEN** the overlay closes
- **THEN** the position and the text are as before

### Requirement: Hidden untrusted markers
Displayed prose SHALL hide `<<<untrusted>>>` and `<<<end untrusted>>>`.

#### Scenario: Markers
- **WHEN** a message has an untrusted region
- **THEN** the markers are hidden

### Requirement: Highlight of untrusted text
Displayed prose SHALL give the enclosed text a dark gray background.

#### Scenario: Enclosed text
- **WHEN** a message has an untrusted region
- **THEN** the text has the background

#### Scenario: The input of a generic call
- **GIVEN** the input of a generic call with untrusted text
- **WHEN** its detail opens
- **THEN** the text has the background

### Requirement: No dim untrusted text
Enclosed text SHALL never be dim, so it reads on a dark terminal.

#### Scenario: A dim block
- **WHEN** untrusted text is inside a dim block
- **THEN** it draws with no dim

### Requirement: Markdown under the highlight
Existing Markdown formatting SHALL stay visible where the TUI renders Markdown.

#### Scenario: A heading in a region
- **WHEN** untrusted text holds a heading, a list or a table
- **THEN** they keep their format

### Requirement: Plain details under the highlight
Plain tool details (a command's output and a search's results) SHALL keep their
line breaks, indentation and literal syntax.

#### Scenario: A search result
- **WHEN** a result holds untrusted text
- **THEN** its lines and syntax stay

### Requirement: Literal markers in code
Inline and fenced code SHALL keep literal markers.

#### Scenario: A code example
- **WHEN** a fenced block holds the markers
- **THEN** they show literally

### Requirement: Open marker to the end of the text
An opening marker SHALL apply through the current text end until its closing
marker arrives.

#### Scenario: A stream
- **WHEN** an opening marker streams before its closing one
- **THEN** the highlight runs to the end until the close

### Requirement: Highlight through wraps and redraws
Wrapping, shortened prompts and streamed redraws SHALL keep the highlight.

#### Scenario: A wrapped region
- **WHEN** a region wraps
- **THEN** each row keeps the highlight

### Requirement: Trust legend in the overlay
The keys overlay SHALL include a styled trust legend that identifies highlighted
text as untrusted data.

#### Scenario: The legend
- **WHEN** the overlay opens
- **THEN** it shows the trust legend

### Requirement: Presentation only
The untrusted highlight SHALL change presentation only; stored text, agent
input, raw views, copying and exports keep their existing contracts.

#### Scenario: A copy
- **WHEN** the user copies untrusted prose
- **THEN** the copy keeps the original delimiters

### Requirement: Events during a read
The console SHALL take each key, click and frame at once, also during a read and
on a long transcript.

#### Scenario: A slow read
- **GIVEN** a read under way
- **WHEN** the user presses a key or clicks
- **THEN** it takes effect at once

### Requirement: Reads beside the loop
A read of steps, a lane, a detail or the questions SHALL run beside the loop.
The loop does not wait for it.

#### Scenario: A detail read
- **WHEN** a detail is read
- **THEN** the loop keeps drawing

### Requirement: End of a read as an event
A read that ends SHALL be one event of the loop.

#### Scenario: A finished read
- **WHEN** a read ends
- **THEN** the loop takes it as one event

### Requirement: Ended read before keys and frames
A read that has ended SHALL go before a key or a frame.

#### Scenario: A finished read
- **GIVEN** a finished read and a waiting key
- **WHEN** the loop runs
- **THEN** the read is taken first

### Requirement: Frames and terminal events in turn
The loop SHALL take a frame and a terminal event in turn. A stream that sends
with no pause leaves room for each key.

#### Scenario: A busy stream
- **WHEN** frames arrive with no pause
- **THEN** keys still take effect

### Requirement: One draw for each event
The loop SHALL draw the screen one time for each event.

#### Scenario: An event
- **WHEN** one event arrives
- **THEN** the screen draws once

### Requirement: Cache of rendered Markdown
The console SHALL keep the rendered Markdown of each block by its text and its
width, including a pending permission and the form of an open question.

#### Scenario: A permission
- **WHEN** a pending permission draws again
- **THEN** its Markdown is not rendered again

### Requirement: Render of a changed block
A draw SHALL render the Markdown of a block again only where its text or its
width changed. A new pick of an option is not a change of text.

#### Scenario: A new pick
- **WHEN** the user picks another option
- **THEN** no Markdown is rendered again

### Requirement: Newest read of a place
A read SHALL change the view only while it is the newest read of its place.

#### Scenario: Two reads of one place
- **WHEN** the older one ends last
- **THEN** it changes nothing

### Requirement: Raw and plain reads side by side
A detail read without raw and a raw read of the same call SHALL run side by
side.

#### Scenario: Both
- **WHEN** a raw read starts during a detail read
- **THEN** both run

### Requirement: Read of an older revision
A detail read of an older revision SHALL change nothing.

#### Scenario: An old revision
- **WHEN** an older revision's read ends last
- **THEN** the view stays

### Requirement: Raw kept by a plain read
A read without raw SHALL keep the raw input and output of its revision.

#### Scenario: A late plain read
- **GIVEN** a raw view
- **WHEN** the plain read of the same revision ends
- **THEN** the raw view stays

### Requirement: Reads from before a reconnect
After a reconnect, a read of a run, a lane or the questions that started before
it SHALL change nothing.

#### Scenario: A late read
- **WHEN** a read ends after a reconnect
- **THEN** the new view stays as it is

### Requirement: Error of a failed read
A failed read SHALL still show its error.

#### Scenario: A raw read that fails first
- **WHEN** the raw read fails before the detail read ends
- **THEN** its error shows

### Requirement: Terminal route with the same loop
The daemon terminal route SHALL draw the same console.

#### Scenario: The route
- **WHEN** a click arrives during a read
- **THEN** it behaves as attach does

### Requirement: No sidebar
The console SHALL have no sidebar: the status rows (see "Two status rows") show
its facts.

#### Scenario: A wide screen
- **WHEN** the console draws
- **THEN** no sidebar shows

### Requirement: Width of message prose
The prose of a message SHALL wrap at 100 columns at most, also on a wider
transcript.

#### Scenario: A wide terminal
- **WHEN** a long line draws on 200 columns
- **THEN** it wraps at 100

### Requirement: Six roles of the palette
The palette SHALL have six roles, each one of the sixteen colours of the
terminal, so a light and a dark theme both read: the accent (magenta) for focus,
the selection and the user's own voice; work in progress (cyan); success
(green); a decision or a limit (yellow); a failure (red); and dim for routine
metadata.

#### Scenario: A light theme
- **WHEN** the console draws on a light theme
- **THEN** each role reads

### Requirement: Colour beside a glyph or a word
A colour SHALL always be next to a glyph or a word that says the same thing. The
design, its research and its known gaps are in the design document of the
console.

#### Scenario: A failure
- **WHEN** a failed state draws
- **THEN** a glyph or word says it with the colour

### Requirement: Underlined terminal links
A Markdown link and a bare URL in the transcript SHALL draw underlined, in
prose, in a table cell, in plain text such as a prompt, and in the output of a
command.

#### Scenario: A link in a table
- **WHEN** a link and a URL draw
- **THEN** both are underlined

### Requirement: Hyperlinks on both screens
Each Markdown link and bare URL SHALL be an OSC 8 hyperlink on the screen of
`ariadne attach` and on the ANSI screen of the daemon terminal route.

#### Scenario: Both screens
- **WHEN** a link and a URL draw on each screen
- **THEN** both are OSC 8 links

### Requirement: Target of a Markdown link
A Markdown link SHALL link its text and its destination to the destination.

#### Scenario: A link
- **WHEN** `[docs](https://x.test)` draws
- **THEN** the text and the destination link to it

### Requirement: Extent of a bare URL
A bare URL SHALL start with `https://` or `http://` at the start of a word, and
end at a space or a control character. A stop, a comma and a closing bracket
that opened before it are not part of it.

#### Scenario: The end of a sentence
- **WHEN** `see https://x.test.` draws
- **THEN** the stop is not in the link

### Requirement: Target with a control character
A target that holds a control character or a space SHALL be no link: its text
stays underlined, and the console writes no OSC 8 sequence for it.

#### Scenario: A bad target
- **WHEN** a link target holds a control character
- **THEN** no OSC 8 is written

### Requirement: Width of a link cell
Each cell of a link SHALL keep the width of its text, so the wrap and the layout
do not move.

#### Scenario: A link in a table
- **WHEN** a table holds a link
- **THEN** its columns keep their widths and target

### Requirement: Writes of a link target
The backend SHALL write the links of the cells it draws: each contiguous set of
drawn cells of one link, on one row, writes its target once, opening before the
first cell and closing after the last.

#### Scenario: A long URL
- **WHEN** a long URL draws on one row
- **THEN** its target is written once on each screen

### Requirement: Redraw of part of a link
A cell of a link that a redraw touches alone SHALL be a whole link.

#### Scenario: One cell redrawn
- **WHEN** one cell of a link redraws
- **THEN** it opens and closes its own link

### Requirement: No open link at a skipped cell
A cell that a redraw skips SHALL leave no link open.

#### Scenario: A skipped cell
- **WHEN** a redraw skips a cell of a link
- **THEN** no link stays open

### Requirement: URL with an entity
A bare URL that the Markdown parser splits at an entity, as `&amp;`, SHALL keep
its whole target.

#### Scenario: An entity
- **WHEN** a URL with `&amp;` draws
- **THEN** the whole URL is the target

### Requirement: Link wrapped with its touching text
A link and the text that touches it with no space between, such as the stop that
ends a sentence, SHALL wrap as one word.

#### Scenario: A URL that ends a sentence
- **WHEN** it wraps
- **THEN** the stop stays with it

### Requirement: Wrapped URL
A URL that wraps over two or more rows SHALL be one link on each row, with the
whole URL as its target.

#### Scenario: Two rows
- **WHEN** a URL wraps
- **THEN** each row links to the whole URL

### Requirement: Click on a link
The console SHALL handle no click on a link: a click on it acts as a click on
its text. The console opens no link itself.

#### Scenario: A click
- **WHEN** the user clicks a link in a message
- **THEN** the message is selected and nothing opens

### Requirement: Drag selection
A left drag in the transcript SHALL select its text and show the selection
reversed.

#### Scenario: A drag
- **WHEN** the user drags over text
- **THEN** it shows reversed

### Requirement: Copy on release
The release SHALL put the selected text on the clipboard of the host, which the
CLI sends with OSC 52.

#### Scenario: A release
- **WHEN** the drag ends
- **THEN** the text is on the clipboard

### Requirement: Joined rows of a copy
In the copy, rows that the wrap split SHALL join into one line: prose, plain
text, the output and the command of a tool call, and the answer of a permission.

#### Scenario: Wrapped output
- **WHEN** a selection spans a wrapped output line
- **THEN** the copy has one line

### Requirement: Trailing spaces of a copied row
Each copied row SHALL lose its trailing spaces.

#### Scenario: A padded row
- **WHEN** a selection is copied
- **THEN** no row ends in spaces

### Requirement: Left margin of a copied line
A copied row that starts a line SHALL keep no blank columns left of the column
where the selection started.

#### Scenario: An indented body
- **WHEN** a selection starts inside an indented body
- **THEN** the copy has no blank margin

### Requirement: No escape codes in a copy
The copy SHALL hold no escape code, also where the selection covers a link, and
no escape sequence that the source text holds, also where the sequence goes on
over the rows of a wrap and the selection starts in one of them.

#### Scenario: A sequence over two rows
- **WHEN** a selection starts inside a wrapped escape sequence
- **THEN** the copy holds no part of it

### Requirement: Fold count in a copy
The first row after the count of a folded output SHALL NOT join the count.

#### Scenario: From the count
- **WHEN** a selection starts on the fold count
- **THEN** the count stays on its own line

### Requirement: No cut escape sequence in a fold
A fold SHALL keep no part of an escape sequence that it cut.

#### Scenario: A cut sequence
- **WHEN** a fold cuts inside a sequence
- **THEN** no part of it stays

### Requirement: Space after a long word
A space after a long word whose last part fills its row SHALL stay in the copy,
also where the next word is wider than a row, so the two words stay apart.

#### Scenario: Two long words
- **WHEN** two words each fill more than a row
- **THEN** the copy keeps the space between them

### Requirement: Table cells in a copy
The cells of a table SHALL NOT join in a copy.

#### Scenario: A table
- **WHEN** a selection covers a table
- **THEN** each row stays its own

### Requirement: Wide character in a selection
A selection that starts or ends inside a wide character SHALL hold the whole
character, in the highlight and in the copy.

#### Scenario: A wide glyph
- **WHEN** a drag starts inside it
- **THEN** the whole glyph is selected

### Requirement: Rewrap during a selection
A transcript that wraps anew, at another width, before the release SHALL cancel
the selection, and the release copies nothing.

#### Scenario: A resize mid-drag
- **WHEN** the width changes before the release
- **THEN** nothing is copied

### Requirement: Scroll during a drag
A drag at the top or the bottom row of the transcript SHALL scroll it one line.

#### Scenario: At the bottom
- **WHEN** the drag reaches the bottom row
- **THEN** the transcript scrolls one line

### Requirement: Click at the release
A click on the transcript SHALL act at the release, where no drag came between
the press and the release, and copies nothing (see "Click on a head").

#### Scenario: A click
- **WHEN** the user clicks with no drag
- **THEN** it acts and copies nothing

### Requirement: Drag from a head opens nothing
A drag that starts on a head SHALL open and close nothing.

#### Scenario: A drag from a head
- **WHEN** a drag starts on a run handle
- **THEN** the run does not change and the rows are copied

### Requirement: Drag from a subagent row opens nothing
A drag that starts on a summary row of a subagent SHALL open no tab.

#### Scenario: A drag from a summary row
- **WHEN** a drag starts on the row
- **THEN** no tab opens

### Requirement: Clear of a selection
A new click or a key SHALL clear the selection.

#### Scenario: A key
- **GIVEN** a selection
- **WHEN** the user presses a key
- **THEN** the selection goes

### Requirement: No selection outside the transcript
The input box and the status rows SHALL have no selection.

#### Scenario: A drag on the status rows
- **WHEN** the user drags there
- **THEN** nothing is selected

### Requirement: Selection by the terminal client
The client of the terminal route SHALL select text itself.

#### Scenario: A selection
- **WHEN** a user selects text in the client
- **THEN** the client makes the selection

### Requirement: Explainer session
An `explainer` session SHALL belong to one explanation of a task or a pull
request (`explanations`).

#### Scenario: An explanation
- **WHEN** an explainer starts
- **THEN** its session belongs to that explanation

### Requirement: Explainer session that runs once
An `explainer` session SHALL run once.

#### Scenario: A dead explainer
- **WHEN** the session dies
- **THEN** the explanation fails and it is not resumed

### Requirement: Refused resume of an explainer
A resume of an `explainer` session SHALL be refused.

#### Scenario: A resume
- **WHEN** the user resumes it
- **THEN** it is refused

### Requirement: Refused model switch of an explainer
A model switch of an `explainer` session SHALL be refused.

#### Scenario: A switch
- **WHEN** the user switches its model
- **THEN** it is refused

### Requirement: Subagent cancel by Ctrl-X
In a subagent tab of the terminal console, `ctrl-x` SHALL cancel that subagent's
turn.

#### Scenario: A running subagent
- **WHEN** the user presses `ctrl-x` in its tab
- **THEN** that subagent is cancelled

### Requirement: Session turn kept on Ctrl-X
`ctrl-x` in a subagent tab SHALL leave the session's own turn as it is.

#### Scenario: The parent turn
- **WHEN** the user presses `ctrl-x` in a tab
- **THEN** the session's turn stays

### Requirement: Ctrl-X on the daemon terminal console
In the daemon terminal console, `ctrl-x` in a subagent tab SHALL send the cancel
of that subagent's turn.

#### Scenario: The terminal route
- **WHEN** the user presses `ctrl-x` there
- **THEN** the same cancel is sent

### Requirement: Ctrl-X with nothing to cancel
`ctrl-x` SHALL do nothing where the subagent has ended, or does not permit
cancel, and in `main`.

#### Scenario: In main
- **WHEN** `ctrl-x` is pressed in `main`
- **THEN** no subagent is cancelled

### Requirement: Ctrl-X row of the key list
The `?` list SHALL show the `ctrl-x` row only in a subagent tab whose subagent
runs and permits cancel.

#### Scenario: An ended subagent
- **WHEN** the list opens in its tab
- **THEN** it has no `ctrl-x` row

### Requirement: Picker of modes and options
`Ctrl-G` SHALL open a picker of the mode and the config options of the session
(`acp-runtime`, "Change of a live session setting"), over the screen.

#### Scenario: Ctrl-G
- **WHEN** the user presses `Ctrl-G`
- **THEN** the picker opens over the screen

### Requirement: List of the picker
The picker SHALL list the mode first, then each option that has values, each
with its current value.

#### Scenario: Two options
- **WHEN** the picker opens
- **THEN** the mode is first, then each option with its value

### Requirement: Values of the mode in the picker
The mode SHALL take its values from the option of category `mode`, else from the
ACP session modes.

#### Scenario: Modes only
- **GIVEN** an agent with session modes and no mode option
- **WHEN** the mode is opened
- **THEN** the session modes are the values

### Requirement: Values of a boolean option
A boolean option SHALL take the values On and Off.

#### Scenario: A boolean
- **WHEN** it is opened
- **THEN** it offers On and Off

### Requirement: Move in the picker
In the picker, `↑↓` and `j k` SHALL move.

#### Scenario: Move
- **WHEN** the user presses `j` in the picker
- **THEN** the pick moves down

### Requirement: Open of a setting in the picker
In the picker, Enter SHALL open the values of a setting.

#### Scenario: A setting
- **WHEN** the user presses Enter on a setting
- **THEN** its values show

### Requirement: Choice of a value in the picker
Enter on a value SHALL choose it and close the picker.

#### Scenario: A value
- **WHEN** the user presses Enter on a value
- **THEN** the value is chosen and the picker closes

### Requirement: Escape in the picker
In the picker, Escape SHALL go back, then close.

#### Scenario: Escape twice
- **WHEN** the user presses Escape two times in the values
- **THEN** the picker goes back and then closes

### Requirement: Rows of pending and refused choices
A row above the input SHALL show each pending choice, and each refused one with
its reason and the value that stays.

#### Scenario: A refused choice
- **WHEN** the agent refuses a choice
- **THEN** a row says why and what stays

### Requirement: Escape on a refused choice
Escape SHALL put a refused choice away.

#### Scenario: Escape
- **GIVEN** a refused choice row
- **WHEN** the user presses Escape
- **THEN** the row goes

### Requirement: Current value after confirmation
A value SHALL show as current when the agent confirms it.

#### Scenario: A pending value
- **WHEN** the choice is not confirmed yet
- **THEN** the old value shows as current

### Requirement: Login view
While the session state holds a `login` (`acp-runtime`, "Login in the session
state"), the console SHALL show the login view at the end of the transcript, in
`main` and in a subagent tab.

#### Scenario: A waiting session
- **WHEN** the state holds `login`
- **THEN** the view shows with the agent's methods

### Requirement: Top rule of the login view
The top rule of the login view SHALL have the mark `◇` and the label `login`.

#### Scenario: The rule
- **WHEN** the view draws
- **THEN** it reads `◇ login`

### Requirement: Text of the login view
Under the top rule of the login view SHALL be `The agent needs you to log in.`,
then the reason of the newest `session.login_required` event since the last
`session.login_resolved`.

#### Scenario: A resolved login
- **GIVEN** a login report from before a resolved login
- **WHEN** the view draws
- **THEN** that reason does not show

### Requirement: Read of the login reason
The console SHALL read the reason from `GET /v1/events`
(`http-api-event-stream-and-usage`) about each second while the view shows.

#### Scenario: A shown view
- **WHEN** a second passes
- **THEN** the console reads the events

### Requirement: Terminal method in the login view
Each terminal method SHALL show its name, its description, the host of the
session and its whole command.

#### Scenario: A terminal method
- **WHEN** the view draws
- **THEN** it shows name, description, host and command

### Requirement: Terminal method that nothing runs
No key and no click SHALL run a terminal method.

#### Scenario: A key on it
- **WHEN** the user presses Enter or clicks near a terminal method
- **THEN** it is not run

### Requirement: Numbered options of the login view
The numbered options SHALL be the last rows: each agent method, then `Retry`.

#### Scenario: Two methods
- **WHEN** the view draws
- **THEN** they are numbered, then `Retry`

### Requirement: First pick of the login view
The first option SHALL be picked at the start.

#### Scenario: A new view
- **WHEN** it opens
- **THEN** the first option is picked

### Requirement: Keys of the login options
While the login view shows and the input box is empty, Up, Down and a number
SHALL pick an option.

#### Scenario: A number
- **WHEN** the user presses `2`
- **THEN** the second option is picked

### Requirement: Start of a login option
While the login view shows and the input box is empty, Enter SHALL start the
picked option.

#### Scenario: Enter
- **WHEN** the user presses Enter
- **THEN** its login starts

#### Scenario: Fewer methods
- **GIVEN** a pick past the end after the methods shrink
- **WHEN** Enter is pressed
- **THEN** the shown option starts

### Requirement: Click on a login option
A click on a login option SHALL start it.

#### Scenario: A click
- **WHEN** the user clicks an agent method
- **THEN** its login starts

### Requirement: Login keys with typed text
While the login view shows, with text in the box, the keys SHALL keep their
input meaning.

#### Scenario: Enter with text
- **GIVEN** text in the box
- **WHEN** the user presses Enter
- **THEN** the prompt is sent and no login starts

### Requirement: Permission or question before the login
A pending permission or a question SHALL take its keys before the login view
does.

#### Scenario: A question
- **GIVEN** an open question and a login view
- **WHEN** digits and Enter are pressed
- **THEN** the question takes them and no login starts

### Requirement: Login option out of view
A key SHALL act on a login option only while the picked option is in view. Else
the key only returns the transcript to its end.

#### Scenario: A hidden pick
- **WHEN** a key is pressed with the pick out of view, also under the new lines
  sign
- **THEN** the view goes to the end and nothing starts

### Requirement: Login request of an agent method
An agent method SHALL send `POST /v1/sessions/{id}/console/login` with its
`method_id`.

#### Scenario: A pick
- **WHEN** an agent method is started
- **THEN** the request has its `method_id`

#### Scenario: The hosts
- **WHEN** the CLI host or the daemon terminal starts it
- **THEN** the host posts the login and reads the newest report

### Requirement: Retry of the login
`Retry` SHALL send a null `method_id`.

#### Scenario: Retry
- **WHEN** the user picks `Retry`
- **THEN** the request has no method

### Requirement: Sent login notice
After the daemon accepts a login request, the login view SHALL say `the login
request is sent` until a newer report comes.

#### Scenario: Before the first report
- **WHEN** a login is sent before the first report
- **THEN** the notice stays until a newer report

### Requirement: Refused second request
A refused login request SHALL keep the sent notice of an earlier one.

#### Scenario: A second login
- **GIVEN** a sent login
- **WHEN** a second one is refused
- **THEN** the notice of the first stays

### Requirement: Reason of a failed login
A failed login SHALL show the new reason.

#### Scenario: A failure
- **WHEN** a login fails
- **THEN** the new reason shows

### Requirement: Notice of a refused login request
A refused login request SHALL show its error as a notice.

#### Scenario: A refusal
- **WHEN** a request is refused
- **THEN** its error shows as a notice

### Requirement: Methods kept after a failure
The methods SHALL stay on the screen after a failed login or a refused request.

#### Scenario: A refusal
- **WHEN** a request is refused
- **THEN** the methods stay

### Requirement: Close of the login view
The login view SHALL close when the session state has no login.

#### Scenario: A logged-in agent
- **WHEN** the state has no `login`
- **THEN** the view closes

### Requirement: Login view in both consoles
The CLI console and the daemon terminal console SHALL both show the login view.

#### Scenario: The terminal
- **WHEN** the terminal route picks a method
- **THEN** the agent logs in with it

### Requirement: Enter during a turn
Enter during a turn SHALL queue the prompt.

#### Scenario: Enter
- **GIVEN** a running turn
- **WHEN** the user presses Enter
- **THEN** the prompt is queued

### Requirement: Send now key
During a turn, Ctrl-S SHALL send the prompt now, with `delivery: "now"`, from
both zones.

#### Scenario: From the transcript
- **GIVEN** a running turn, a draft and the keys in the transcript
- **WHEN** the user presses Ctrl-S
- **THEN** the draft is sent now

### Requirement: Ctrl-S with an empty box
With an empty input box, and no permission or question waiting, Ctrl-S SHALL
send the first queued message now (see "Send from the queue list").

#### Scenario: A queued message
- **GIVEN** an empty box and a queued message
- **WHEN** the user presses Ctrl-S
- **THEN** the first queued message is sent now

### Requirement: Ctrl-S with nothing queued
With no queued message, and no permission or question waiting, Ctrl-S on an
empty box SHALL send no input and cancel no turn.

#### Scenario: Nothing
- **GIVEN** an empty box, no queued message, and no permission or question
  waiting
- **WHEN** the user presses Ctrl-S
- **THEN** nothing is sent and the turn runs on

### Requirement: Ctrl-S as Enter
Ctrl-S SHALL do all that Enter does in the input zone. A pending permission and
an open question take it as they take Enter.

#### Scenario: A pending permission
- **WHEN** the user presses Ctrl-S
- **THEN** the permission is answered and no hint shows

### Requirement: Ctrl-S on the login view
On the login view, unlike Enter, Ctrl-S SHALL start no login.

#### Scenario: A login view
- **WHEN** the user presses Ctrl-S on an empty box
- **THEN** no login starts

### Requirement: Ctrl-S between turns
Between turns Ctrl-S SHALL send as Enter does.

#### Scenario: No turn
- **WHEN** the user presses Ctrl-S with a draft
- **THEN** it is a normal prompt, also of a queued text

### Requirement: Send now hint
While a turn runs, the bottom rule of the input box SHALL name the action at its
right end: `ctrl-s steer` where the `send_now` of the session is `steer`, else
`ctrl-s interrupt and send`.

#### Scenario: A steering agent
- **GIVEN** a running turn and `send_now` `steer`
- **WHEN** the box draws
- **THEN** it says `ctrl-s steer`

### Requirement: Hidden send now hint
The send now hint SHALL NOT show between turns, while the stream is down, or
while a permission or a question waits.

#### Scenario: Between turns
- **WHEN** no turn runs
- **THEN** no hint shows

### Requirement: Send now hint with no room
A bottom rule of the input box with no room for the whole send now hint SHALL
show none of it.

#### Scenario: A narrow box
- **WHEN** the hint does not fit
- **THEN** no part of it shows

### Requirement: Steered message in the transcript
A `message` step with the `source` `console` (`trajectory`, "Step of a user
message") SHALL draw as a user message at its place in the turn.

#### Scenario: A steered message
- **WHEN** the agent takes a message into its turn
- **THEN** it draws where it was taken

### Requirement: No pending prompt for a steered message
Once the `message` step of a steered message draws, its pending prompt SHALL
show no more.

#### Scenario: A steered message
- **WHEN** its step arrives
- **THEN** it is no longer queued

### Requirement: Ctrl-S in the key list
The key list SHALL name Ctrl-S.

#### Scenario: The list
- **WHEN** the overlay opens
- **THEN** it names Ctrl-S

### Requirement: List of the queued messages
The console SHALL list the queued messages of the user (`acp-runtime`, "Change
of a queued message") above the input box, in order, one row each.

#### Scenario: Three messages
- **WHEN** three messages are queued
- **THEN** three rows show above the box in order

### Requirement: Length of the queue list
The list SHALL show at most 5 rows, then a row that names Ctrl-Q.

#### Scenario: Seven messages
- **WHEN** seven are queued
- **THEN** 5 rows show, then the Ctrl-Q row

### Requirement: Keys of the queue list
Ctrl-Q SHALL give the queue list the keys, and give them back.

#### Scenario: Ctrl-Q twice
- **WHEN** the user presses Ctrl-Q two times
- **THEN** the list takes the keys and gives them back

### Requirement: Ctrl-Q with an empty queue
Ctrl-Q SHALL do nothing with an empty queue.

#### Scenario: Empty
- **WHEN** no message is queued
- **THEN** the keys stay in the box

### Requirement: Select in the queue list
In the queue list, Up, Down, `j` and `k` SHALL select a message.

#### Scenario: Down
- **WHEN** the user presses `j`
- **THEN** the next message is selected

### Requirement: Move in the queue list
In the queue list, Shift+Up, Shift+Down, `K` and `J` SHALL move the selected
message.

#### Scenario: A move
- **WHEN** the user presses `K` on the second message
- **THEN** it moves up

### Requirement: Edit of a queued message
In the queue list, Enter or `e` SHALL take the selected message back into the
input box, ahead of a draft. The message leaves the queue.

#### Scenario: A take back
- **GIVEN** a draft and a queued message
- **WHEN** the user presses `e`
- **THEN** the message is in the box before the draft

### Requirement: Removal from the queue list
In the queue list, `d`, Delete or Backspace SHALL remove the selected message.

#### Scenario: Delete
- **WHEN** the user presses Delete in the list
- **THEN** the message is removed

### Requirement: Send from the queue list
In the queue list, Ctrl-S SHALL send the selected message now.

#### Scenario: Ctrl-S
- **WHEN** the user presses Ctrl-S in the list
- **THEN** the message is sent now

### Requirement: Leave of the queue list
In the queue list, Escape or Tab SHALL give the keys back to the input.

#### Scenario: Escape
- **WHEN** the user presses Escape in the list
- **THEN** the input has the keys

### Requirement: Reason of a refused queue change
A refused queue change SHALL show the reason under the transcript.

#### Scenario: A refusal
- **WHEN** a change is refused
- **THEN** the reason shows

### Requirement: Read again after a refused queue change
After a refused queue change the console SHALL read the queue again.

#### Scenario: A refusal
- **WHEN** a change is refused
- **THEN** the queue is read again

### Requirement: Queue keys on both consoles
The terminal route and `ariadne attach` SHALL have the same keys for the queue.

#### Scenario: Both
- **WHEN** the terminal route shows a queue
- **THEN** its keys are those of attach

### Requirement: Attachments from attach
`ariadne attach` SHALL add images and files to the draft.

#### Scenario: Attach
- **WHEN** the user attaches a file in `attach`
- **THEN** the draft holds it

### Requirement: No attachments on the terminal route
The terminal route SHALL add no attachment: there `@`, a paste and Ctrl-V act as
in a plain box.

#### Scenario: An at sign
- **WHEN** the user types `@x` and pastes a path on the terminal route
- **THEN** they are text

### Requirement: Path list of an at word
In `ariadne attach`, a `@` word at the cursor SHALL open a list of the paths of
the files route (see "Files route for completion"), with the text after `@` as
the query.

#### Scenario: An at sign
- **WHEN** the user types `@sr`
- **THEN** the paths matching `sr` list

### Requirement: No path list while waiting
The path list SHALL stay closed while a permission or a question waits.

#### Scenario: A permission
- **GIVEN** a pending permission
- **WHEN** the user types `@`
- **THEN** no list opens

### Requirement: No Ctrl-V while waiting
Ctrl-V SHALL do nothing while a permission or a question waits.

#### Scenario: A permission
- **GIVEN** a pending permission
- **WHEN** the user presses Ctrl-V
- **THEN** nothing is attached

### Requirement: Paths of the query in the box
The list SHALL show only the paths of the query in the box.

#### Scenario: Late paths
- **WHEN** paths come after their word ended
- **THEN** they are not listed for the next word

### Requirement: Enter before the paths come
Before the paths of the query come, Enter SHALL send the box.

#### Scenario: Enter early
- **GIVEN** a new query whose paths are not read
- **WHEN** the user presses Enter
- **THEN** no path of the old query is picked

### Requirement: Select in the path list
While the path list is open, Up and Down SHALL select a path.

#### Scenario: Down
- **WHEN** the user presses Down
- **THEN** the next path is selected

### Requirement: Close of the path list
While the path list is open, Escape SHALL close it until the cursor leaves the
`@` word or its `@` goes.

#### Scenario: Escape and a new at sign
- **GIVEN** a closed list
- **WHEN** the user types a new `@`
- **THEN** the list opens again

### Requirement: Attach of a listed path
Enter SHALL attach the selected path as a file.

#### Scenario: Enter
- **WHEN** the user picks a file
- **THEN** it goes with the message as a file

### Requirement: Word of an attached path
Enter on a listed path SHALL write `@<path> ` in the box.

#### Scenario: Enter
- **WHEN** the user picks a file
- **THEN** the box holds `@<path> `

### Requirement: Tab on a listed file
Tab on a listed file SHALL attach it as a file and write `@<path> ` in the box.

#### Scenario: A file
- **WHEN** the user presses Tab on a file
- **THEN** it is attached

### Requirement: Tab on a listed directory
Tab SHALL write a directory in the box to list what it holds.

#### Scenario: A directory
- **WHEN** the user presses Tab on a directory
- **THEN** the box holds it and its contents list

### Requirement: Spaces of a listed directory
Tab SHALL write each space of a listed directory with a backslash before it, and
such a space does not end the `@` word.

#### Scenario: A directory with a space
- **WHEN** the user presses Tab on it
- **THEN** what it holds lists

### Requirement: List with no path
A path list with no path SHALL say `no matching path`.

#### Scenario: No match
- **WHEN** the query matches nothing
- **THEN** the list says `no matching path`

### Requirement: Enter on a list with no path
With no matching path, Enter SHALL send the box.

#### Scenario: Enter
- **GIVEN** a list with no path
- **WHEN** the user presses Enter
- **THEN** the box is sent

### Requirement: Pasted image path
In `ariadne attach`, a paste that is only the path of a `png`, `jpg`, `jpeg`,
`gif` or `webp` file SHALL attach that image and write no text.

#### Scenario: A dragged image
- **WHEN** the path of an image is pasted
- **THEN** the image goes with the message and no text is written

### Requirement: Form of a pasted path
Such a path SHALL have a backslash before each space, or be quoted and start
with `/` or `~`, as a terminal writes a dragged file.

#### Scenario: A quoted text that is no path
- **WHEN** a paste with quotes is no path
- **THEN** it is text

### Requirement: Quotes of a pasted path
Quotes SHALL count only at both ends, with no quote of that kind between them.

#### Scenario: A quote inside
- **WHEN** a quoted paste has that quote inside
- **THEN** it is text

### Requirement: Image by Ctrl-V
In `ariadne attach`, Ctrl-V SHALL attach the image whose path ends at the
cursor.

#### Scenario: A typed path
- **GIVEN** an image path typed before the cursor
- **WHEN** the user presses Ctrl-V
- **THEN** the image is attached

### Requirement: Path taken out by Ctrl-V
Ctrl-V SHALL take the path of the attached image out of the box.

#### Scenario: A typed path
- **GIVEN** an image path typed before the cursor
- **WHEN** the user presses Ctrl-V
- **THEN** the path leaves the box

### Requirement: Large image file
The console SHALL refuse an image file over 768 KiB.

#### Scenario: A big image
- **WHEN** a 1 MiB image path is pasted
- **THEN** it is refused

### Requirement: Image read from the terminal machine
The console SHALL read the image from the machine of the terminal.

#### Scenario: A remote session
- **WHEN** an image path is pasted
- **THEN** the file is read on the terminal machine

### Requirement: Unreadable pasted image
A paste that the console cannot read SHALL be text.

#### Scenario: An unreadable path
- **WHEN** a pasted image path cannot be read
- **THEN** it is text

### Requirement: Reason of an unreadable image
For a paste that it cannot read, the console SHALL show the reason.

#### Scenario: An unreadable path
- **WHEN** a pasted image path cannot be read
- **THEN** the reason shows

### Requirement: Pasted image for an agent without images
Where `prompt_capabilities.image` is false, a pasted image path SHALL be text.

#### Scenario: A paste
- **WHEN** an image path is pasted to such a session
- **THEN** it is text

### Requirement: Ctrl-V for an agent without images
Where `prompt_capabilities.image` is false, Ctrl-V SHALL attach nothing.

#### Scenario: Ctrl-V
- **WHEN** the user presses Ctrl-V
- **THEN** nothing is attached

### Requirement: Message of an agent without images
A paste and Ctrl-V for an agent without images SHALL show `the agent of this
session takes no images`.

#### Scenario: A paste
- **WHEN** an image path is pasted
- **THEN** the message shows

### Requirement: Key list without images
The key list of a session without images SHALL show no Ctrl-V.

#### Scenario: The list
- **WHEN** the overlay opens
- **THEN** it has no Ctrl-V row

### Requirement: Images note in the key list
The key list of a session without images SHALL say that the agent takes no
images.

#### Scenario: The list
- **WHEN** the overlay opens
- **THEN** it says that the agent takes no images

### Requirement: Rows of the draft attachments
Each attachment of the draft SHALL have a row above the input box, `image
<name>` or `file <path>`.

#### Scenario: Two attachments
- **WHEN** the draft holds an image and a file
- **THEN** two rows show them

### Requirement: More draft rows than fit
Where the screen does not hold every row, a row SHALL say how many more there
are.

#### Scenario: A short screen
- **WHEN** the rows do not fit
- **THEN** a count shows

### Requirement: Selected draft row in sight
The selected draft row SHALL stay in sight.

#### Scenario: A short screen
- **WHEN** the user selects a row past the room
- **THEN** it is visible

### Requirement: Keys of the draft rows
Ctrl-R SHALL give the attachment rows the keys, and give them back.

#### Scenario: Ctrl-R twice
- **WHEN** the user presses Ctrl-R two times
- **THEN** the rows take the keys and give them back

### Requirement: Select of a draft row
While the draft rows have the keys, Up and Down SHALL select a draft row.

#### Scenario: Down
- **WHEN** the user presses Down
- **THEN** the next row is selected

### Requirement: Removal of a draft attachment
In the draft rows, `d`, Delete or Backspace SHALL remove the selected
attachment.

#### Scenario: Remove
- **WHEN** the user presses `d` on the rows
- **THEN** the attachment is removed

### Requirement: Leave of the draft rows
In the draft rows, Escape or Tab SHALL give the keys back to the input.

#### Scenario: Escape
- **WHEN** the user presses Escape on the rows
- **THEN** the input has the keys

### Requirement: Text for attachments
A prompt with attachments SHALL need text. Enter on attachments with no text
sends nothing and says so.

#### Scenario: No text
- **WHEN** the user presses Enter on attachments alone
- **THEN** nothing is sent and the console asks for text

### Requirement: Prompt with attachments
A prompt with attachments SHALL go with its `attachments` (see "Attachments of a
console input").

#### Scenario: A prompt with a file
- **WHEN** it is sent
- **THEN** the input has `attachments`

### Requirement: Prompt without attachments
A prompt without attachments SHALL go as before.

#### Scenario: A plain prompt
- **WHEN** it is sent
- **THEN** the input has no `attachments`

### Requirement: Refused prompt with attachments
A refused prompt SHALL go back to the input box with its attachments.

#### Scenario: A refusal
- **WHEN** a prompt with attachments is refused
- **THEN** the text and attachments are back

### Requirement: Taken-back message without attachments
A queued message that the user takes back SHALL bring no attachment.

#### Scenario: A take back
- **WHEN** a queued message with attachments is taken back
- **THEN** the draft gets its text alone

### Requirement: Stored relay frame
The daemon SHALL store each output frame of a relay (`agent-relay`).

#### Scenario: A frame
- **WHEN** a relay frame arrives
- **THEN** it is stored

### Requirement: Processed mark of a relay frame
The daemon SHALL mark a relay frame processed after it stores what the frame
did.

#### Scenario: A frame
- **WHEN** its effects are stored
- **THEN** it is marked processed

### Requirement: Frames of a live session
A live session SHALL keep all its frames, because a reconnect reads them.

#### Scenario: A live session
- **WHEN** frames are processed
- **THEN** they stay

### Requirement: Frames of an ended session
The write that ends a session (`exited` or `failed`) SHALL delete its processed
frames.

#### Scenario: The end
- **WHEN** a session ends
- **THEN** its processed frames are deleted and no other session's
- **AND** its turns are the same

### Requirement: Unprocessed frame of an ended session
A frame that is not processed SHALL stay until it is processed.

#### Scenario: An unprocessed frame
- **GIVEN** a live session with a frame that is not processed
- **WHEN** the session ends
- **THEN** the frame stays

### Requirement: Late processed frame of an ended session
A frame processed after the end of its session SHALL be deleted then.

#### Scenario: A late frame
- **GIVEN** an ended session with an unprocessed frame
- **WHEN** it is processed
- **THEN** it is deleted then

### Requirement: Views of an ended session
The session views and the trajectory of an ended session SHALL NOT read the
relay frames.

#### Scenario: An ended session
- **WHEN** its trajectory is read
- **THEN** no relay frame is read

### Requirement: Cleanup at the start
At each start, the daemon SHALL delete the processed frames that ended sessions
still have, for example from an earlier version.

#### Scenario: An earlier version
- **GIVEN** ended sessions with processed frames
- **WHEN** the daemon starts
- **THEN** they are deleted, over more than one batch

#### Scenario: Only unprocessed frames
- **GIVEN** a cleaned session that keeps only unprocessed frames
- **WHEN** the daemon starts
- **THEN** the cleanup writes nothing

### Requirement: Cleanup beside the start
The start cleanup of processed relay frames SHALL run beside the start, in
bounded batches.

#### Scenario: A start
- **GIVEN** many frames to delete
- **WHEN** the daemon starts
- **THEN** it does not wait for the cleanup

### Requirement: Place of a notice in its turn
The terminal console and the desktop console SHALL show each warning note and
each compaction of a turn with segments where it came in the turn: under the
handle of its run while the run is closed, and between the steps of the run once
the run is open and its steps are read.

#### Scenario: A closed run
- **GIVEN** a turn with a run, a message and a second run, and a compaction that
  came in the first run
- **WHEN** the turn shows with its runs closed
- **THEN** the compaction is under the handle of the first run and above the
  message

#### Scenario: An open run
- **GIVEN** a run with a compaction between its two calls
- **WHEN** the reader opens the run
- **THEN** the compaction shows once, between the rows of the two calls

#### Scenario: Two notices in one closed run
- **GIVEN** a closed run with a compaction and then a warning
- **WHEN** the turn shows
- **THEN** both are under the handle of the run, the compaction first

### Requirement: Tool step row of a command that the agent still writes
While the agent still writes the command of a running call (`trajectory`,
"Command that the agent still writes"), its row in the terminal console SHALL
read `Writing the command…` with the mark of a pending call.

#### Scenario: A command that is not written yet
- **GIVEN** a running call with the title `Terminal`, whose command the agent
  still writes
- **WHEN** its row draws
- **THEN** it has the mark of a pending call, the icon of a command and
  `Writing the command…`
