# Posts to a session Specification

## Purpose

One agent, or the orchestrator, puts text straight into the live session of
another, on one host or across hosts, and nothing is stored.

In scope:

- what a post is
- who may send and receive one
- what the recipient reads
- each refusal
- posts between the source orchestrator and the agent of a worker-protocol task
  on another host (`hosts`, "Remote task protocol")

Out of scope:

- the stored message channel and its relay across hosts, which are gone
  (`posts-to-a-session`)
- a forward for legacy mirror tasks (`hosts`, "Records of legacy mirrors",
  "Event stream of a ready host", "Last known state", "Stream on the next
  ready")
- questions to the user across hosts
- the session rules, prompts and skills

Known gaps:

- The source drops a notice that the worker refuses, for instance when the
  sender has no live session any more, and holds no notice for a later
  reconnect.

## Requirements

### Requirement: Post
A **post** SHALL be text for the live session of one recipient.

#### Scenario: A post
- **WHEN** a sender posts
- **THEN** the text is for the live session of that recipient alone

#### Scenario: The orchestrator
- **WHEN** the orchestrator sends a post and receives one
- **THEN** both posts arrive

### Requirement: Post as a queued prompt
The daemon SHALL queue a post as a prompt in the session of its recipient.

#### Scenario: A post to a live session
- **WHEN** a sender posts to a live session
- **THEN** the text arrives as a prompt

### Requirement: No stored message of a post
The daemon SHALL write no row for a post. Ariadne stores no agent message
(`posts-to-a-session`).

#### Scenario: A post
- **WHEN** a post is delivered
- **THEN** no row is written

### Requirement: post_to_session tool
The MCP tool of a post SHALL be `post_to_session` (`mcp-tool-surface`).

#### Scenario: The tool
- **WHEN** a session lists its tools
- **THEN** the post tool is `post_to_session`

### Requirement: Seats that list the post tool
The orchestrator seat and the agent seat SHALL list `post_to_session`.

#### Scenario: An agent seat
- **WHEN** an agent seat lists its tools
- **THEN** it has `post_to_session`

### Requirement: Seats without the post tool
The reviewer and keeper seats SHALL NOT list `post_to_session`.

#### Scenario: A reviewer seat
- **WHEN** a reviewer or keeper seat lists its tools
- **THEN** it has no `post_to_session`

### Requirement: Parameters of a post
The tool SHALL take `to` (`orchestrator` or a column id), an optional `task_id`
and a `body`.

#### Scenario: A post
- **WHEN** a sender calls the tool with `to` and `body`
- **THEN** the post goes to that address

### Requirement: Task of a post
With no `task_id`, the tool SHALL take the task of the session.

#### Scenario: No task id
- **WHEN** a sender gives no `task_id`
- **THEN** the post is for the task of the session

### Requirement: Post route
The daemon route of a post SHALL be `POST /v1/tasks/{id}/posts` with `{"to",
"body"}`.

#### Scenario: A tool call
- **WHEN** the tool posts
- **THEN** it calls the route of the task

### Requirement: Sender header
The header `x-ariadne-session` SHALL name the sender of a post.

#### Scenario: A post
- **WHEN** a session posts
- **THEN** the header names that session

### Requirement: Sender in the prompt
The prompt SHALL name the sender: `your orchestrator`, or the column, the task
id and the task title.

#### Scenario: An agent sender
- **WHEN** an agent of a column posts
- **THEN** the prompt names the column, the task id and the title

#### Scenario: The orchestrator
- **WHEN** the orchestrator posts
- **THEN** the prompt names `your orchestrator`

### Requirement: Fenced body of a post
The prompt SHALL fence the body as data
(`prompts-and-simplified-technical-english`, "Fence of outside values", "Plain
task text").

#### Scenario: A body
- **WHEN** a post arrives
- **THEN** its body is fenced as data

### Requirement: Answer address of a post
The prompt SHALL tell the recipient to answer a question with `post_to_session`
to the address of the sender.

#### Scenario: A question
- **WHEN** the recipient reads a post
- **THEN** the prompt names the address to answer

### Requirement: Post to a recipient in a turn
A post to a recipient in a turn SHALL wait behind that turn and arrive as the
next turn.

#### Scenario: A busy recipient
- **WHEN** the recipient is in a turn
- **THEN** the post arrives once, as the next turn

### Requirement: Post and a pending permission or question
A post SHALL never answer a pending permission or a pending question of the
recipient.

#### Scenario: A pending permission
- **GIVEN** the recipient waits for a permission
- **WHEN** a post arrives
- **THEN** the permission stays pending and the post waits behind the blocked
  turn
- **AND** the post arrives after the console answer

#### Scenario: A pending question
- **GIVEN** the recipient waits for the answer to its own question
- **WHEN** a post arrives
- **THEN** the question stays open
- **AND** the post arrives once, after the answer

### Requirement: Post and the attention of the recipient
A post SHALL NOT clear the attention of the recipient.

#### Scenario: A recipient with attention
- **WHEN** a post arrives
- **THEN** its attention stays

### Requirement: Post to a column that is not current
The daemon SHALL refuse a post when the recipient's column is not the current
column of the task, and say so.

#### Scenario: An old column
- **WHEN** a sender posts to a column that is not current
- **THEN** the post is refused with its reason

### Requirement: Post to a recipient with no live session
The daemon SHALL refuse a post when the recipient has no live session, and say
so.

#### Scenario: No session
- **WHEN** the recipient has no live session
- **THEN** the post is refused with its reason

### Requirement: Addresses in a refusal
A refusal for a wrong address SHALL name each address that works: the
orchestrator and the current column, each only while its session is live. It
says so where none works, and never names an address that cannot receive.

#### Scenario: A column with no live session
- **WHEN** a post goes to a column with no live session while the orchestrator
  has one
- **THEN** the refusal names `orchestrator` as the address that works

#### Scenario: An orchestrator with no live session
- **WHEN** a post goes to an orchestrator with no live session while the current
  column has one
- **THEN** the refusal names that column as the address that works

#### Scenario: No address
- **WHEN** no address works
- **THEN** the refusal says so

### Requirement: Refusal as a bad request
Each refusal of a post SHALL be a bad request.

#### Scenario: A refused post
- **WHEN** the daemon refuses a post
- **THEN** the answer is a bad request

### Requirement: Refusal as bad parameters
The tool SHALL return a refusal of a post as bad parameters with the sentence of
the daemon (`mcp-tool-surface`, "Refusal of the daemon").

#### Scenario: A refused post
- **WHEN** the daemon refuses a post
- **THEN** the tool returns bad parameters with that sentence

### Requirement: Post to the sender itself
The daemon SHALL refuse a post to the own session of the sender, and say so.

#### Scenario: Own session
- **WHEN** a sender posts to itself
- **THEN** the post is refused with its reason

### Requirement: Purpose of the post tool
The tool description SHALL permit a question, an answer or a blocker report
only.

#### Scenario: The description
- **WHEN** an agent reads the tool description
- **THEN** it permits these three uses alone

### Requirement: End of turn after a question
The tool description SHALL tell the sender to end its turn after a question,
because the answer arrives as a new turn.

#### Scenario: The description
- **WHEN** an agent reads the tool description
- **THEN** it says to end the turn after a question

### Requirement: Post to a worker column
A post of the source orchestrator to a column of a worker-protocol task SHALL go
to the worker, at `POST /v1/remote-tasks/{id}/posts` with `{"source_daemon_id",
"to", "body"}` and no session header.

#### Scenario: A far column
- **WHEN** the source orchestrator posts to a worker column
- **THEN** it reaches the column as a turn and writes no row

### Requirement: Post while the host is not ready
The source SHALL refuse the post while the host of the task is not `ready`, and
say so.

#### Scenario: A host that is down
- **WHEN** the host of the task is not `ready`
- **THEN** the source refuses the post with its reason

### Requirement: Rules of a post on the worker
The worker SHALL apply "Post" through "No stored message of a post" to that
post, and "Sender in the prompt" through "Refusal as bad parameters", with the
source orchestrator as the sender.

#### Scenario: A refused column
- **WHEN** the column is not current, not staffed or not live
- **THEN** the worker refuses with its sentence

### Requirement: Names in the worker prompt
The worker prompt SHALL name `your orchestrator` and the answer address
`orchestrator`.

#### Scenario: A post from the source
- **WHEN** the post reaches the worker column
- **THEN** the prompt names `your orchestrator` and `orchestrator`

### Requirement: Refusal of the worker to the orchestrator
A refusal of the worker SHALL return to the orchestrator as a bad request with
the sentence of the worker.

#### Scenario: A refused post
- **WHEN** the worker refuses
- **THEN** the orchestrator gets a bad request with that sentence

### Requirement: Event stream of a ready host
The source SHALL open the event stream of each `ready` host with `source` set to
its persistent daemon ID (`http-api-event-stream-and-usage`, "Posts of a source
daemon").

#### Scenario: A ready host
- **WHEN** a host is `ready`
- **THEN** the source opens its stream with `source`

### Requirement: source_post frame
While that stream is open, the worker SHALL send each post of an agent of a
linked subtask to `orchestrator` as a `source_post` frame (`{"id", "task_id",
"column", "body"}`) on the newest open stream of the source, and on no other.

#### Scenario: A worker agent post
- **WHEN** a worker agent posts to `orchestrator`
- **THEN** one frame goes on the newest open stream of the source

### Requirement: Post with no open source stream
The worker SHALL refuse a post of an agent of a linked subtask to `orchestrator`
when no stream of the source is open, and say so. A post of an agent of a
subtask that the worker made needs no stream (see "Post in a tree on a worker").

#### Scenario: No stream
- **WHEN** no stream of the source is open
- **THEN** the worker refuses and does not hold the post

#### Scenario: A subtask that the worker made
- **GIVEN** a far task with a subtask that the worker made, and no open stream
  of the source
- **WHEN** an agent of the subtask posts to `orchestrator`
- **THEN** the worker accepts the post

### Requirement: orchestrator in worker refusals
For an agent of a linked subtask, the refusals of the worker SHALL name
`orchestrator` as an address only while a stream of the source is open. For an
agent of a subtask that the worker made, they name it as on one host (see
"Addresses in a refusal").

#### Scenario: No stream
- **WHEN** the worker refuses a post with no stream open
- **THEN** its sentence does not name `orchestrator`

#### Scenario: A subtask that the worker made
- **GIVEN** a far task with a subtask that the worker made, whose orchestrator
  has a live session, and no open stream of the source
- **WHEN** the worker refuses a post of an agent of the subtask to a column that
  is not staffed
- **THEN** its sentence names `orchestrator`

### Requirement: Delivery of a source_post frame
The source SHALL put each `source_post` frame into the live orchestrator session
of the task on the source as the next turn.

#### Scenario: A worker agent post
- **WHEN** the source reads a `source_post` frame
- **THEN** it arrives in the orchestrator session as a turn and writes no row

### Requirement: Prompt of a source_post
The prompt of a `source_post` SHALL name the column of the sender, and the id
and the title of the task as the source knows it (`hosts`, "Referenced tasks in
source views").

#### Scenario: A frame
- **WHEN** the source queues it
- **THEN** the prompt names the column, the task id and the title

### Requirement: Answer address of a source_post
The answer address of a `source_post` SHALL be the column and the task of the
sender.

#### Scenario: An answer
- **WHEN** the orchestrator answers
- **THEN** it addresses that column and task

### Requirement: No held post
No daemon SHALL hold a post for a later stream or a later `ready`.

#### Scenario: A later stream
- **WHEN** a post is refused and a stream opens later
- **THEN** the post does not arrive

### Requirement: Single delivery of a post
A post SHALL arrive one time at most: a reconnect or a `resync` of the stream
does not deliver it again.

#### Scenario: A reconnect
- **WHEN** the stream reconnects
- **THEN** the post is not delivered again

### Requirement: Frame with no live orchestrator
A frame for an orchestrator with no live session SHALL be dropped, and "Dropped
post notice" tells the sender.

#### Scenario: No orchestrator
- **WHEN** the task on the source has no live orchestrator session
- **THEN** the frame is dropped

### Requirement: Post from a legacy mirror task
The host of a legacy mirror task SHALL refuse a post of its agent to
`orchestrator`.

#### Scenario: From the mirror
- **WHEN** its agent posts to `orchestrator`
- **THEN** its host refuses it

### Requirement: Words of a mirror refusal
Each refusal of a mirror post SHALL say that a post does not cross to a mirror,
and name no other tool.

#### Scenario: A refusal
- **WHEN** a mirror post is refused
- **THEN** the sentence says that a post does not cross to a mirror

### Requirement: Dropped post notice
When the source drops a `source_post` frame because the orchestrator of the task
on the source has no live session, it SHALL send one notice to the worker, at
`POST /v1/remote-tasks/{id}/posts` with `dropped` set to the reason and `body`
set to the dropped body.

#### Scenario: A dropped post
- **WHEN** the source drops a frame for this reason
- **THEN** it sends one notice to the worker

### Requirement: Delivery of a dropped notice
The worker SHALL put the notice into the live session of the column of the
sender as the next turn.

#### Scenario: A notice
- **WHEN** the worker takes it
- **THEN** the sender session gets it as the next turn

### Requirement: Content of a dropped notice
The notice SHALL say that the post did not reach `orchestrator`, give the
reason, quote the dropped body as data, and ask for no answer.

#### Scenario: A notice
- **WHEN** the sender reads it
- **THEN** it has the reason and the quoted body and asks for no answer

### Requirement: No stored notice
A dropped notice SHALL write no row.

#### Scenario: A notice
- **WHEN** it is delivered
- **THEN** no row is written

### Requirement: No held notice
The source SHALL hold no notice: a refusal of the worker drops it, and a
reconnect or a `resync` makes no second one.

#### Scenario: A refused notice
- **WHEN** the worker refuses the notice
- **THEN** the source drops it

#### Scenario: A reconnect
- **WHEN** the stream reconnects
- **THEN** no second notice is made

### Requirement: No notice for a delivered post
A post that reaches the orchestrator SHALL make no notice.

#### Scenario: A delivered post
- **WHEN** a post reaches the orchestrator
- **THEN** no notice is made

### Requirement: Receipt of a post
The daemon that queues a post SHALL answer a receipt (`PostReceiptDto`), read
off the recipient just before the post is queued.

#### Scenario: A post
- **WHEN** the daemon queues it
- **THEN** the answer is a receipt

### Requirement: arrives of a receipt
`arrives` SHALL be `now` for a recipient between turns, and `after_turn` for one
in a turn or one that owes a turn, such as its startup prompt.

#### Scenario: Between turns
- **WHEN** the recipient is between turns
- **THEN** `arrives` is `now`

#### Scenario: In a turn
- **WHEN** the recipient is in a turn
- **THEN** `arrives` is `after_turn`

### Requirement: waits_on of a receipt
`waits_on` SHALL name what holds that turn open until someone answers it:
`question` for an open question of the recipient to the user, `permission` for a
permission request that waits for an answer.

#### Scenario: A held question
- **WHEN** the recipient is held by its own question
- **THEN** `waits_on` is `question`
- **AND** the sender is told not to post it again
- **AND** the post arrives once, after the answer

#### Scenario: A held permission
- **WHEN** a permission request waits
- **THEN** `waits_on` is `permission`
- **AND** the post arrives after the answer to the permission

### Requirement: note of a receipt
`note` SHALL say the same in one sentence, and for a post that waits it tells
the sender not to post it again.

#### Scenario: A waiting post
- **WHEN** the post waits
- **THEN** `note` says not to post it again

### Requirement: Receipt of the post tool
The tool SHALL return the receipt with `posted`.

#### Scenario: A post
- **WHEN** the tool posts
- **THEN** it returns the receipt with `posted`

### Requirement: Receipt of a worker post
The source SHALL pass on the receipt of the worker for a post to a worker
column.

#### Scenario: A far column
- **WHEN** the source orchestrator posts to a worker column
- **THEN** the receipt is the worker's

### Requirement: Unknown arrival
`arrives` SHALL be `unknown` for a post that goes to the orchestrator of the
source as a `source_post` frame, and for a worker of an older build that answers
no body.

#### Scenario: A source_post
- **WHEN** a worker agent posts to `orchestrator`
- **THEN** `arrives` is `unknown`

#### Scenario: An older worker
- **WHEN** the worker answers no body
- **THEN** `arrives` is `unknown`

### Requirement: Tool on an older daemon
A tool that reaches a daemon of an older build that answers no body SHALL return
`posted` alone.

#### Scenario: No body
- **WHEN** the daemon answers no body
- **THEN** the tool returns `posted` alone

### Requirement: Targets that a post refuses
The daemon SHALL refuse a post to a column that the task does not staff, to a
task of another tree, and to a legacy mirror task. The tree of a task is the
task with no parent above it and each task below that one. Each refusal says
why.

#### Scenario: An unstaffed column
- **WHEN** a sender posts to a column that the task does not staff
- **THEN** the post is refused and says why

#### Scenario: Another tree
- **WHEN** a sender posts to a subtask of a task that is not above the sender
- **THEN** the post is refused and says why

#### Scenario: A sibling
- **WHEN** an agent of a subtask posts to a column of another subtask of the
  same parent
- **THEN** the post is accepted

#### Scenario: A legacy mirror task
- **WHEN** a sender posts to a legacy mirror task
- **THEN** the post is refused and says why

### Requirement: Orchestrator of a post
The address `orchestrator` SHALL be the orchestrator of the task of the post:
the agent of the fan-out step that the task belongs to, in its parent
(`goal-and-task-lifecycle`, "Orchestrator of a subtask"). A task with no parent
has no such address (`mcp-tool-surface`, "Posts of a task with no parent").

#### Scenario: A post of a subtask
- **GIVEN** a subtask of the `plan` step of a task
- **WHEN** its develop agent posts to `orchestrator`
- **THEN** the agent of `plan` of that task gets the post as a turn

#### Scenario: A post of the orchestrator
- **WHEN** the agent of `plan` posts to `develop` with the `task_id` of one of
  its subtasks
- **THEN** the develop agent of that subtask gets the post

### Requirement: Post in a tree on a worker
A post between an orchestrator and an agent of its subtask that run on one
worker SHALL stay on that worker, as each post on one host, and make no
`source_post` frame (`hosts`, "Subtasks of a far task").

#### Scenario: A subtask that the worker made
- **GIVEN** a far task on `box`, with a subtask that `box` made
- **WHEN** an agent of the subtask posts to `orchestrator`
- **THEN** the agent of `plan` on `box` gets it as a turn, also while the source
  is offline
