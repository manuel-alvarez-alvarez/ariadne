# Daemon link Specification

## Purpose

How the local daemon and each host daemon talk: one filtered, resumable event
stream from each host, targeted requests to each host, pushes of only the
changed setting, a digest that finds drift, and a read-only fleet state on each
host.

In scope:

- the link between the local daemon (the **source**) and each configured host
  daemon (the **host**)
- part A, stream and dispatch
- part B, pushes and drift repair
- part C, fleet state

Out of scope:

- links between hosts
- a sync in two directions
- a new credential
- the settings that a sync adds
- the clone of a missing repository
- HTTP/2 on the link: the user chose HTTP/1.1 with pooled connections
- the own streams of the desktop app (`desktop-app`)
- the CLI
- the transports, the envelope and the general stream, which belong to
  `http-api-event-stream-and-usage`
- hosts, their setup and the far task behavior that this spec does not replace,
  which belong to `hosts`
- posts across hosts, which belong to `posts-to-a-session`

Known gaps:

- A deletion at the source that the host never received, for example across a
  restart of the source, is not repaired. The item then looks host-only to the
  digest (see "Deletions and the digest").

## Requirements

### Requirement: Parts built apart
Each part of the link SHALL be built by its own task, with no code that another
part adds.

#### Scenario: One part built
- **WHEN** a task builds one part of the link
- **THEN** the part uses no code that another part adds

### Requirement: Parts that work alone
Each part of the link SHALL work where the other two are absent, on the source
and on the host (see "Part A alone", "Connection pool of a host", "Part C
alone").

#### Scenario: A host with part C only
- **WHEN** a host has no part A and no part B
- **THEN** part C still works

### Requirement: Discovery of each part
Each part of the link SHALL find out by itself whether the host has it (see
"Capability of part A", "Agreement on the digest", "Capability of part C").

#### Scenario: A host with some parts
- **WHEN** a host has one part and not another
- **THEN** each part decides for itself

### Requirement: Star topology of the link
The topology SHALL be a star: the source talks to each host.

#### Scenario: Two hosts
- **WHEN** the source has two hosts
- **THEN** it talks to each one

### Requirement: No talk between hosts
Hosts SHALL NOT talk to each other.

#### Scenario: Two hosts
- **WHEN** the source has two hosts
- **THEN** neither host talks to the other

### Requirement: One-way sync of the link
The sync SHALL go one way: the source pushes.

#### Scenario: A push
- **WHEN** a pushed setting changes on the source
- **THEN** the source pushes it to the host

### Requirement: Value of the source
In the sync, the value of the source SHALL win.

#### Scenario: A changed value on a host
- **WHEN** a host holds another value of a pushed setting
- **THEN** the source value wins

### Requirement: No read back from a host
Nothing SHALL be read back from a host into a source setting (`hosts`, "No read
back from a host").

#### Scenario: A changed value on a host
- **WHEN** a host holds another value of a pushed setting
- **THEN** the source setting stays

### Requirement: Carrier of the link
SSH SHALL be the carrier of an `ssh` host (`hosts`, "Traffic of a forward").

#### Scenario: An ssh host
- **WHEN** the host is `ssh`
- **THEN** the link goes over SSH

### Requirement: Endpoint of a direct host
A `direct` host SHALL keep its endpoint.

#### Scenario: A direct host
- **WHEN** the host is `direct`
- **THEN** the link goes to its endpoint

### Requirement: No new credential for the link
The link SHALL add no credential.

#### Scenario: A link
- **WHEN** the source links to a host
- **THEN** it uses no new credential

### Requirement: Access through the carrier
Access to the socket of the host through the carrier SHALL be the only access,
as before.

#### Scenario: A link
- **WHEN** the source reaches a host
- **THEN** it reaches the socket of the host through the carrier alone

### Requirement: Replaced rule toward other hosts
Toward a host to which a replacement of this spec does not apply, the replaced
rule of `hosts` SHALL hold.

#### Scenario: An older host
- **WHEN** the host has neither part A nor the digest
- **THEN** the source keeps the health check and the full push toward it

### Requirement: Replacements in the source alone
A replacement that changes only the source SHALL apply toward every host, also
an older one (see "No agreement for the source-side behavior").

#### Scenario: An older host
- **WHEN** the host has no digest and one repository is updated
- **THEN** the source pushes only that repository

### Requirement: Replacement of the health check
Toward a host with part A, for a `ready` host with an open link stream, the
behavior of "No health check with an open link stream" and "Silent link stream"
SHALL replace the health check of "Health check of a ready host" in `hosts`.

#### Scenario: Open link stream
- **GIVEN** a `ready` host with part A and an open link stream
- **WHEN** a host check comes
- **THEN** no health check is sent, and silence of the stream alone makes the
  host `down`

### Requirement: Replacement of the load source
Toward a host with part A, the link stream (see "Load from the link stream")
SHALL replace the last good health answer of "Load of a host in HostDto" in
`hosts` as the source of the `stats` and `pressure` of another host.

#### Scenario: A host with part A
- **WHEN** the source shows the load of the host
- **THEN** the `stats` and `pressure` come from the link stream

### Requirement: Replacement of the followed stream
Toward a host with part A, the filtered link stream (see "Open of the link
stream", "Frames of a link stream") SHALL replace the follow of `GET
/v1/events/stream` of "Event stream of a ready host" in `hosts`.

#### Scenario: A host with part A
- **WHEN** the source follows the host
- **THEN** it follows the filtered link stream

### Requirement: Replacement of the reads after a reconnect
Toward a host with part A, a replay, else one batched read (see "Replay after a
resume", "Batched read when not resumed") SHALL replace the read again of each
far task of "Read of far tasks on the next ready" in `hosts`.

#### Scenario: A reconnect
- **WHEN** the stream of a host with part A opens again
- **THEN** the source takes a replay or one batched read, not one read of each
  far task

### Requirement: Replacement of the worker read
Toward a host with part A, the replay or the batched read SHALL be the read of
the worker that "Read before the flag clears" in `hosts` asks before
`host_unreachable` clears.

#### Scenario: A reconnect
- **WHEN** the replay or the batched read is applied
- **THEN** `host_unreachable` clears with no other read of the worker

### Requirement: Replacement of the full push
Toward a host with the digest, "Digest read before the push" and "Push of the
found items only" SHALL replace the full push on each `ready` of "Push on ready"
in `hosts`.

#### Scenario: A ready host with the digest
- **WHEN** it becomes `ready`
- **THEN** only the items whose digests differ are pushed

### Requirement: Replacement of the push after a recovery
Toward a host with the digest, the digest read on the next `ready` (see "Digest
read before the push") SHALL replace the push of "Push on ready" in `hosts` that
"Full push on the next ready" in `hosts` starts again.

#### Scenario: A recovery
- **WHEN** a host with a failed push is `ready` again
- **THEN** the source reads the digest first

### Requirement: Replacement of the push on a repository event
Toward every host, "Push of an updated repository" and "Events that pair again"
SHALL replace the push on any repository event of "Push of a repository event"
in `hosts`.

#### Scenario: One updated repository
- **WHEN** one repository is updated
- **THEN** only that repository is pushed, and each repository whose pair moved

### Requirement: Replacement of the supporting file check
Toward every host, one scan from file stamps (see "One scan for each daemon",
"Queue of a changed skill") SHALL replace the check of the supporting files of
"Check of supporting files" in `hosts` at each host check.

#### Scenario: Two hosts
- **WHEN** a host check comes
- **THEN** one check runs for the daemon, from file stamps

### Requirement: Replacement of the configuration detection
Toward every host, a stamp check of `config.toml` and a push on each agent-flag
write (see "Queue of a changed config file", "Queue of an agent flag write")
SHALL replace the detection of "Detection of configuration changes" in `hosts`
at host checks.

#### Scenario: A changed flag
- **WHEN** an agent flag is written
- **THEN** the configuration push is queued with no wait for a host check

### Requirement: Resync on a lagged link stream
A link stream that lags SHALL get `resync`, as before
(`http-api-event-stream-and-usage`, "Resync of a client that lags").

#### Scenario: A lag
- **WHEN** a link stream lags off the bus
- **THEN** it gets `resync`

### Requirement: Close of a lagged link stream
A link stream that lags SHALL close, as before. What the source does next is the
cursor and resume behavior (see "Host ring", "Batched read when not resumed").

#### Scenario: A lag
- **WHEN** a link stream lags off the bus
- **THEN** it closes

### Requirement: Capability of part A
`GET /v1/remote-tasks/protocol` SHALL list `link-stream-v1` in `capabilities` on
a host that has part A.

#### Scenario: A host with part A
- **WHEN** a client reads the protocol
- **THEN** `capabilities` has `link-stream-v1`

### Requirement: Only additions of part A to the capabilities
Part A SHALL be the only part that adds to this list, except `fleet-state-v1`
(see "Capability of part C").

#### Scenario: The list
- **WHEN** a client reads the capabilities of a host
- **THEN** the link adds only `link-stream-v1` and `fleet-state-v1`

### Requirement: One read of the protocol for each ready
The source SHALL read the protocol route once for each `ready`.

#### Scenario: A stream that opens again
- **WHEN** a stream opens again in the same `ready`
- **THEN** the source agrees once

### Requirement: Host without part A
A host that answers `404`, or that does not list `link-stream-v1`, SHALL get the
stream, the health checks and the dispatch of `hosts` as they were.

#### Scenario: An old host
- **WHEN** a host does not list the capability
- **THEN** it keeps the health checks and the full reads

#### Scenario: A send to an old host
- **WHEN** a send to an old host ends
- **THEN** it ends at its answer with no read

### Requirement: Open of the link stream
The source SHALL open `GET /v1/events/stream?source=<daemon id>&link=v1`, with
`after=<cursor>` where it holds a cursor of this host (see "Ring positions").

#### Scenario: A first open
- **WHEN** the source has no cursor of a host
- **THEN** it opens the stream with no `after`

### Requirement: Unknown parameters on an older host
An older host SHALL ignore the unknown parameters of the link stream
(`http-api-event-stream-and-usage`, "Unknown field in a request body" refuses
unknown fields only in request bodies). The agreement on part A keeps a source
from a reliance on them.

#### Scenario: An older host
- **WHEN** it gets `link=v1`
- **THEN** it ignores the parameter

### Requirement: Frames of a link stream
A link stream SHALL send these frames, and no other:

```
heartbeat, resync and source_post (http-api-event-stream-and-usage, "Heartbeat
  at the start of the stream", "Resync of a client that lags",
  posts-to-a-session, "source_post frame")
task_created, task_updated and task_branch_updated of a source task
session_created and session_updated of a session of a source task
explanation_updated of an explanation of a source task (explanations)
host_updated and host_deleted whose host is local, which is the host itself
link (see "Replay after a resume")
```

#### Scenario: The kinds that pass
- **WHEN** the host publishes events of many kinds
- **THEN** only these kinds reach the link stream

#### Scenario: A task of another source
- **WHEN** a task belongs to another source
- **THEN** its events do not reach this link stream

### Requirement: Source task
A source task SHALL be a task whose remote execution context names the daemon ID
of the source (`source_goal.daemon_id`, else `source_daemon_id`), or a legacy
mirror task, which has an `origin_task_id`.

#### Scenario: A task of this source
- **WHEN** the context of a task names the source
- **THEN** it is a source task

### Requirement: Legacy task on every link stream
A legacy task records no source, so it SHALL go on every link stream.

#### Scenario: Two sources
- **WHEN** a host has a legacy task and two link streams
- **THEN** both streams send its events

### Requirement: Events that a link stream does not send
A link stream SHALL send no `agent_event`, no goal event, no catalog,
repository, permission, forge, issue, request, dashboard or attention event, and
no `host_updated` of another host.

#### Scenario: A repository event
- **WHEN** the host publishes a repository event
- **THEN** the link stream does not send it

### Requirement: Tasks of other sources on a link stream
A link stream SHALL send no event of a task of another source or of a task that
has no source.

#### Scenario: A local task of the host
- **WHEN** a task of the host has no source
- **THEN** the link stream does not send its events

### Requirement: Task entry after a session event
When the host records a session event of a source task in its ring, it SHALL
record next a `task_updated` entry of that task, as the host reads it then, with
a null `transition`.

#### Scenario: A session event
- **WHEN** a session of a source task changes
- **THEN** a `task_updated` entry follows it

### Requirement: Positions of a session entry and its task entry
The session entry and the task entry after it SHALL have their own positions, so
a replay sends both (see "Replay after a resume").

#### Scenario: A break between the two
- **WHEN** the stream breaks between a session frame and its task frame
- **THEN** the resume sends the task frame

### Requirement: Task write from a frame
The source SHALL write the task from the frame.

#### Scenario: A task frame
- **WHEN** the source gets a task frame
- **THEN** it writes the task

### Requirement: No task read for a frame
The source SHALL send no `GET /v1/tasks/{id}` for a frame.

#### Scenario: A task frame
- **WHEN** the source gets a task frame
- **THEN** it reads nothing from the host

### Requirement: Ring positions
Each ring entry SHALL have a position `<boot>-<seq>`. `boot` is a ULID that the
host makes when it starts. `seq` grows by one with each entry, for all sources
together, so positions are in order.

#### Scenario: Two entries
- **WHEN** the host records two entries
- **THEN** the second has the next `seq`

#### Scenario: A restart of the host
- **WHEN** the host restarts
- **THEN** `boot` changes

### Requirement: Frame id of a ring entry
A frame sent from a ring entry SHALL have the position of the entry as `id`.

#### Scenario: A frame
- **WHEN** the host sends a frame from the ring
- **THEN** its `id` is the position

### Requirement: Cursor of the source
The source SHALL keep, for each host name, the position of the last frame it
applied as its cursor.

#### Scenario: An applied frame
- **WHEN** the source applies a frame
- **THEN** its cursor is that position

### Requirement: Cursor of a new worker
A new worker of the same host SHALL use the cursor.

#### Scenario: A new worker
- **WHEN** a new worker of a host starts
- **THEN** it resumes from the cursor

### Requirement: Cursor across a source restart
A restart of the source SHALL lose the cursor.

#### Scenario: A restart
- **WHEN** the source restarts
- **THEN** it has no cursor

### Requirement: Host ring
The host SHALL keep the last 2048 entries in a ring: its bus events without
`agent_event`, and the task entries after session events. 2048 is twice the bus
capacity of 1024 (`http-api-event-stream-and-usage`), so a stream that lags off
the bus can still resume.

#### Scenario: A burst past the bus capacity
- **WHEN** a burst exceeds the bus capacity
- **THEN** the ring keeps the entries

#### Scenario: One busy daemon
- **GIVEN** the rate measured on one busy daemon, 1.45 frames each second
- **WHEN** a stream breaks
- **THEN** the ring holds about 23 minutes, far over the 60-second cap of the
  forward backoff (`hosts`, "Restart of an exited forward")

### Requirement: Follow before read of the ring
The host SHALL follow the ring before it reads it.

#### Scenario: A change during the replay
- **WHEN** an entry arrives during the replay
- **THEN** it is sent once and in order

### Requirement: Replay after a resume
After the `heartbeat`, when `after` names the current `boot` of the host and the
ring still holds the entry after it, the host SHALL send each later entry that a
link stream passes, in order.

#### Scenario: A cursor in the ring
- **WHEN** the source reconnects with a cursor in the ring
- **THEN** it gets the missed frames in order

### Requirement: Link frame of a resume
After the replay, the host SHALL send `link` with `{"resumed": true, "cursor":
<position>}`.

#### Scenario: A cursor in the ring
- **WHEN** the replay ends
- **THEN** the host sends `link` with `resumed` true

### Requirement: No resume
Else the host SHALL send `link` with `{"resumed": false, "cursor": <position>}`.

#### Scenario: A cursor of another boot
- **WHEN** the cursor names another `boot`
- **THEN** `resumed` is false

#### Scenario: A cursor out of the ring
- **WHEN** the ring no longer holds the entry after the cursor
- **THEN** `resumed` is false

### Requirement: Cursor of the link frame
The `cursor` of `link` SHALL be the position of the newest entry when the host
followed the ring.

#### Scenario: A link frame
- **WHEN** the host sends `link`
- **THEN** `cursor` is the newest position at the follow

### Requirement: Live entries after the replay
The host SHALL then send each newer entry that a link stream passes, live.

#### Scenario: A new entry
- **WHEN** an entry arrives after the replay
- **THEN** the host sends it live

### Requirement: No duplicate between replay and live
The host SHALL send no position twice between the replay and the live entries.

#### Scenario: Entries during a replay
- **WHEN** entries arrive while the replay runs
- **THEN** no one arrives two times

### Requirement: No gap between replay and live
The host SHALL leave out no position between the replay and the live entries.

#### Scenario: Entries during a replay
- **WHEN** entries arrive while the replay runs
- **THEN** each one arrives

### Requirement: No cursor on the opening heartbeat
The opening `heartbeat` SHALL carry no `cursor`.

#### Scenario: An open
- **WHEN** the host sends the opening `heartbeat`
- **THEN** it has no `cursor`

#### Scenario: Cursor at the opening
- **WHEN** the source gets the opening `heartbeat`
- **THEN** its cursor does not move

### Requirement: No source_post in the ring
The ring SHALL never hold a `source_post`. A post is sent one time at most
(`posts-to-a-session`, "Single delivery of a post"), and a replay does not send
it again.

#### Scenario: A reconnect after a post
- **WHEN** the source reconnects after a post
- **THEN** the replay does not send the post

### Requirement: Batched read when not resumed
On `{"resumed": false}`, the source SHALL make one batched read: `POST
/v1/remote-tasks/read` with `{"ids": [...]}`.

#### Scenario: A stream that did not resume
- **WHEN** `link` says `resumed` false
- **THEN** the source reads the open tasks in one request

### Requirement: Ids of the batched read
The ids of the batched read SHALL be those of each far task and source reference
of the host whose state is not final at the source (`hosts`, "Final far task").

#### Scenario: A final far task
- **WHEN** a far task is final at the source
- **THEN** the batched read leaves it out

### Requirement: Answer of the batched read
The host SHALL answer `{"tasks": [TaskDto], "missing": [id]}` in the order of
`ids`.

#### Scenario: A missing task
- **WHEN** the host does not have an id
- **THEN** `missing` lists it

### Requirement: Size of the batched read
A batched read SHALL take 500 ids at most, and more ids take more requests. 500
tasks of 4.3 KB (the measured size of one task) is about 2 MB.

#### Scenario: Many tasks
- **WHEN** the host has more than 500 open tasks
- **THEN** the source makes more requests

### Requirement: Missing id of the batched read
A missing id SHALL be logged, as a `404` is today (`hosts`, "Read of far tasks
on the next ready").

#### Scenario: A lost task
- **WHEN** the answer lists a missing id
- **THEN** the source logs it

### Requirement: Batched read route in OpenAPI
The OpenAPI document SHALL carry the batched read route.

#### Scenario: The document
- **WHEN** a client reads the OpenAPI document
- **THEN** it has `POST /v1/remote-tasks/read`

### Requirement: Frames during the batched read
The source SHALL keep the frames that arrive during the batched read.

#### Scenario: A frame during the read
- **WHEN** a frame arrives during the read
- **THEN** the source keeps it

### Requirement: Kept frames after the batched read
The source SHALL apply the kept frames after the answer of the batched read, in
order.

#### Scenario: A frame during the read
- **WHEN** the answer of the read is applied
- **THEN** the kept frames are applied after it, in order

### Requirement: Older snapshot after the batched read
A snapshot older than the one the source holds SHALL write nothing (`hosts`,
"Older worker snapshots").

#### Scenario: An older snapshot of a legacy task
- **WHEN** an older snapshot arrives
- **THEN** nothing is written

#### Scenario: Concurrent writes
- **WHEN** two writes of one task race
- **THEN** the newest snapshot stays

#### Scenario: An answer and its mapping
- **WHEN** the source writes an answer
- **THEN** the answer and its mapping commit together

### Requirement: Cursor that only grows
The cursor of the source SHALL only grow. It names a position up to which the
source has applied every entry that a link stream passes.

#### Scenario: Kept frames
- **WHEN** kept frames are applied after a read
- **THEN** the cursor never moves back

### Requirement: Cursor after an applied frame
An applied frame SHALL move the cursor to its `id`.

#### Scenario: A frame
- **WHEN** the source applies a frame
- **THEN** the cursor is its `id`

### Requirement: Cursor after a resume
After `{"resumed": true}`, the cursor SHALL move to the `cursor` of `link`, once
every replayed frame is applied.

#### Scenario: A finished replay
- **WHEN** each replayed frame is applied
- **THEN** the cursor is that of `link`

### Requirement: Cursor without a resume
After `{"resumed": false}`, the cursor SHALL move to the `cursor` of `link` only
once the batched read and the frames kept during it are applied.

#### Scenario: A read under way
- **WHEN** the read is not done
- **THEN** the cursor does not move

### Requirement: Cursor of an idle heartbeat
After `link`, each idle `heartbeat` SHALL carry `cursor`: the newest position
that the host has sent or left out for this stream.

#### Scenario: A quiet source
- **WHEN** no frame for the source comes
- **THEN** the heartbeat carries the newest position

### Requirement: Cursor from an idle heartbeat
The cursor SHALL move to the `cursor` of a `heartbeat` once every frame before
it is applied. So a host with no frame for this source does not let the cursor
fall out of the ring.

#### Scenario: A held frame
- **WHEN** a frame before the heartbeat is not applied yet
- **THEN** the cursor waits for it

#### Scenario: A quiet source
- **WHEN** no frame for the source comes and a `heartbeat` carries `cursor`
- **THEN** the cursor of the source moves to it

### Requirement: No move to a lower position
A move to a lower position than the cursor holds SHALL change nothing.

#### Scenario: A lower position
- **WHEN** a lower position arrives
- **THEN** the cursor stays

### Requirement: Cursor of a dropped connection
A connection that drops before the replay or the read is done SHALL leave the
cursor where it was, so the next connection asks again from there.

#### Scenario: A drop before the replay ends
- **WHEN** the connection drops during the replay
- **THEN** the cursor stays

#### Scenario: A drop before the read ends
- **WHEN** the connection drops during the batched read
- **THEN** the cursor stays

### Requirement: Held snapshots after a failed resume
When resume fails, the source SHALL discard the held snapshots from the lost
replay.

#### Scenario: A held frame and no resume
- **WHEN** the stream opens again and does not resume
- **THEN** the held snapshots are gone

#### Scenario: A deleted task
- **WHEN** a held task is deleted
- **THEN** its hold is released

### Requirement: Send under way at a failed resume
A send still under way SHALL stay stale until its recovery records the current
task of the host.

#### Scenario: A send under way
- **WHEN** the stream does not resume during a send
- **THEN** the task stays stale until the recovery

#### Scenario: A refused send with an active goal
- **WHEN** a send is refused while the goal is active
- **THEN** it holds nothing back

#### Scenario: A held frame
- **WHEN** a frame of a task is held
- **THEN** the cursor holds and the task stays stale until the replay

### Requirement: Obsolete wait at a recovery
An obsolete wait with the same `updated_at` SHALL NOT reject that recovery.

#### Scenario: An evicted wait
- **WHEN** a wait that left the ring has the same `updated_at`
- **THEN** the recovered send is not stale

#### Scenario: A wait changed during the answer
- **WHEN** a wait changes as the answer is made
- **THEN** the replay sends it

### Requirement: Holds from frames during the batched read
Frames received during the batched read SHALL be able to establish new holds.

#### Scenario: A frame during the read
- **WHEN** a frame holds a task during the read
- **THEN** the cursor waits for it

#### Scenario: A frame during the look for a made task
- **WHEN** a frame arrives while the source asks what the host made
- **THEN** the task is held

### Requirement: Unreachable flag after a resume
After the replay or the read, the source SHALL clear `host_unreachable` on the
far tasks of the host, in the same `ready`.

#### Scenario: After the replay
- **WHEN** the replay is applied
- **THEN** `host_unreachable` is false

#### Scenario: A cancelled task after recovery
- **WHEN** a cancelled task's send recovers
- **THEN** the task is fresh

### Requirement: Answer of an earlier ready
An answer of an earlier `ready` SHALL write nothing (`hosts`, "Calls under way
and the flag", "Late answer").

#### Scenario: A late answer
- **WHEN** an answer of an earlier `ready` arrives
- **THEN** it writes nothing

### Requirement: Load from the link stream
The source SHALL write the `stats` and `pressure` of each `host_updated` frame
of the `local` host of the host into the own `HostDto` of the host (`hosts`,
"Load sample", "Load in the health answer", "Host limits section", "Levels of
HostPressureDto", "Load of a host in HostDto").

#### Scenario: A load frame
- **WHEN** the host publishes its load
- **THEN** the `HostDto` of the source has it

### Requirement: Publication of a changed host load
The source SHALL publish the host where that write changed its `stats` or
`pressure`.

#### Scenario: A changed load
- **WHEN** a frame changes the load of the host
- **THEN** the source publishes the host

#### Scenario: The same load
- **WHEN** a frame has the same load
- **THEN** the source publishes nothing

### Requirement: Publication of local load
The host SHALL publish `local` at each sample where its load changed (`hosts`,
"Load sample").

#### Scenario: A changed load
- **WHEN** a sample changes the load
- **THEN** the host publishes `local`

### Requirement: No health check with an open link stream
While the link stream of a `ready` host is open, the source SHALL send no `GET
/v1/health` to it.

#### Scenario: An open stream
- **WHEN** the link stream is open
- **THEN** no health check is sent

### Requirement: Frame as an answer
Any frame of the link stream SHALL count as an answer.

#### Scenario: Any frame
- **WHEN** a frame arrives
- **THEN** the host has answered

### Requirement: Heartbeat of a link stream
On a link stream, the host SHALL send a `heartbeat` after each host check (5
seconds) with no other frame, not after 15 seconds. The source then sees a frame
at least each 5 seconds, as it sees a health answer today.

#### Scenario: A quiet stream
- **WHEN** no frame goes for 5 seconds
- **THEN** the host sends a `heartbeat`

### Requirement: Silent link stream
A link stream with no frame for the unanswered limit SHALL make the host `down`,
with the error `<endpoint> has not answered for <unanswered limit>: the event
stream is silent`.

#### Scenario: A silent stream
- **WHEN** no frame comes for the unanswered limit
- **THEN** the host is `down` with that error

#### Scenario: A slow request on a live stream
- **GIVEN** a link stream whose heartbeats continue
- **WHEN** a request to the host stays unanswered for longer than the unanswered
  limit
- **THEN** the host stays `ready`

### Requirement: Forward of a silent ssh host
An `ssh` host that is `down` for a silent stream SHALL lose its forward, as for
an unanswered health check (`hosts`, "Kill of an unanswered ssh forward").

#### Scenario: A silent ssh host
- **WHEN** its stream goes silent
- **THEN** its forward is ended

### Requirement: Health checks after a closed link stream
When the link stream closes for another reason, the health checks (`hosts`,
"Health check of a ready host") SHALL start again until a link stream is open.

#### Scenario: A closed stream
- **WHEN** the link stream closes
- **THEN** the health checks start again

### Requirement: Dispatch of a task event
A local event of a task SHALL go to the worker of the host of that task, and to
the worker of the host of each task that depends on it.

#### Scenario: A task change
- **WHEN** a local task changes
- **THEN** only the worker of its host gets it

#### Scenario: A merged dependency
- **WHEN** a dependency merges
- **THEN** the worker of the waiting task gets it

### Requirement: Dispatch of a goal event
A local event of a goal SHALL go to the worker of each host that has a far task
or a source reference in that goal.

#### Scenario: A goal change
- **WHEN** a goal with far tasks on two hosts changes
- **THEN** both workers get it

### Requirement: No other worker of an event
No other worker SHALL get a local task or goal event.

#### Scenario: An unrelated host
- **WHEN** a host has no task or reference of the change
- **THEN** its worker does not get the event

### Requirement: Worker acts on one object
A worker that gets an event SHALL act on that task or goal alone.

#### Scenario: One event
- **WHEN** a worker gets an event of one task
- **THEN** it acts on that task only

### Requirement: No list read on an event
A worker SHALL read no list from the host on an event: no `GET /v1/goals`, and
no read of other far tasks or references.

#### Scenario: A task change
- **WHEN** a local task changes
- **THEN** the worker sends no list read

### Requirement: Requests only for due actions
A worker SHALL send a request to the host only when an action is due: a send of
a free far task (`hosts`, "Free legacy far task"), a cancel, an authorization, a
dependency failure, a dependency retry, a retry, or the end of a legacy linked
goal.

#### Scenario: A routed event with nothing due
- **WHEN** an event needs no action
- **THEN** the worker sends no request

#### Scenario: A local cancel after the record
- **WHEN** the user cancels a recorded task
- **THEN** the cancel reaches the host

#### Scenario: A cancel during a send
- **WHEN** the user cancels during a send
- **THEN** the cancel reaches the task the host made

#### Scenario: A cancel after a lost send answer
- **WHEN** the send answer was lost and the user cancels
- **THEN** the cancel reaches the task the host made

#### Scenario: A cancel of a task the host lost
- **WHEN** the host lost the task
- **THEN** the cancel is sent once

### Requirement: Decision from the source store
The worker SHALL decide a due action from the own store of the source and the
cached worker snapshot (`hosts`, "Referenced tasks in source views").

#### Scenario: A decision
- **WHEN** a worker checks for a due action
- **THEN** it reads the source store

### Requirement: No read to decide
The worker SHALL send no read to decide.

#### Scenario: A decision
- **WHEN** a worker checks for a due action
- **THEN** it sends no read

### Requirement: End of a legacy linked goal
A legacy linked goal SHALL end with `POST /v1/goals/{id}/complete` or `/cancel`
on the linked goal id that the source recorded on its far tasks (`hosts`,
"Stored fields of a legacy far task").

#### Scenario: A completed goal
- **WHEN** a source goal with a legacy linked goal completes
- **THEN** the source posts to the recorded id

#### Scenario: A lost send of an ended goal
- **WHEN** the send answer of an ended goal is lost
- **THEN** the task is recorded and its goal ended

### Requirement: No request for a mirrored write
A write that a worker makes from a host frame SHALL cause no request to that
host, unless a due action is found (see "Requests only for due actions").

#### Scenario: A mirror write
- **WHEN** the worker writes a frame of the host
- **THEN** it sends nothing back to the host

### Requirement: Conflict reads one object
An action that answers `409` SHALL read its one object by its id, and no list: a
task with `GET /v1/tasks/{id}`, a linked goal with `GET /v1/goals/{id}`.

#### Scenario: A conflict
- **WHEN** an action gets `409`
- **THEN** the worker reads that one task or goal

### Requirement: Ended linked goal and its end action
A linked goal that is `completed` or `cancelled` SHALL end the action of a
linked goal end, also where the answer of the first request was lost.

#### Scenario: A lost goal end
- **WHEN** the answer of the end was lost
- **THEN** the read by id confirms the end

### Requirement: Snapshot of a conflict read
A task read after a conflict SHALL write the snapshot as a task frame does (see
"Task write from a frame").

#### Scenario: A read after a conflict
- **WHEN** the worker reads the task
- **THEN** it writes the snapshot

### Requirement: Pass at each open of the link stream
On each open of the link stream, the worker SHALL make one pass over every far
task and source reference of the host, with the dispatch behavior (see "Worker
acts on one object", "Requests only for due actions", "Conflict reads one
object").

#### Scenario: An open
- **WHEN** the link stream opens
- **THEN** the worker makes one pass

### Requirement: Retry of an unanswered request
A request that is not answered SHALL be tried again after the far retry delay,
for its own task or goal alone.

#### Scenario: A reservation without a goal
- **WHEN** a request for it is not answered
- **THEN** only that item is tried again after the far retry delay

#### Scenario: A reservation with no goal
- **WHEN** a reservation of a task with no goal gets no answer
- **THEN** it is tried again

### Requirement: Part A alone
Part A SHALL need no other part.

#### Scenario: No digest and no fleet
- **WHEN** the host has no digest and no fleet routes
- **THEN** part A works

### Requirement: Client of the part A follower
The follower of part A SHALL keep its own HTTP client for each `ready`.

#### Scenario: A batched read
- **WHEN** the source follows a host
- **THEN** the follower has its own client

### Requirement: Calls of the part A follower
The batched read and the actions SHALL go through the client of the part A
follower.

#### Scenario: A batched read
- **WHEN** the source reads in one batch
- **THEN** it uses the follower's client

### Requirement: No compression without part B
Where part B is absent, the answers SHALL NOT be compressed.

#### Scenario: A host without part B
- **WHEN** it answers the follower
- **THEN** the answer is not compressed

### Requirement: Agreement on the digest
The behavior from the digest route to the source deletions (see "Digest route",
"Deletions and the digest") SHALL need `GET /v1/sync/digest` on the host.

#### Scenario: A host with the route
- **WHEN** a host answers the digest route
- **THEN** the source repairs drift on it

### Requirement: No 404 from the digest route
The digest route SHALL never answer `404` itself.

#### Scenario: A host with the route
- **WHEN** the route has nothing to report
- **THEN** it does not answer `404`

### Requirement: Host without the digest route
A host that answers `404` to the digest read is a host without the route, and
SHALL get the full push (`hosts`, "Push on ready").

#### Scenario: An older host
- **WHEN** the digest read answers `404`
- **THEN** the host gets the full push

#### Scenario: Order of the full push
- **WHEN** the full push runs
- **THEN** it sends the settings in the stated order

### Requirement: Digest capability
A host with the digest SHALL also list `sync-digest-v1` in the `capabilities` of
`GET /v1/remote-tasks/protocol`, for a client that reads the list.

#### Scenario: A protocol read
- **WHEN** a client reads the protocol of a host with the digest
- **THEN** it lists `sync-digest-v1`

### Requirement: Pusher check of the digest
The pusher SHALL NOT read the `sync-digest-v1` capability: the `404` is its
check.

#### Scenario: A push
- **WHEN** the pusher agrees on the digest
- **THEN** it reads no capability

### Requirement: No agreement for the source-side behavior
The behavior of the connections, compression and changed items SHALL need no
agreement: it changes only what the source sends and how.

#### Scenario: An older host
- **WHEN** a host has no digest
- **THEN** the source still reuses connections and pushes only changed items

### Requirement: Connection pool of a host
Part B SHALL keep one HTTP client for each `ready` host endpoint.

#### Scenario: Two calls
- **WHEN** the source makes two calls to a host
- **THEN** they use one connection

### Requirement: Calls through the host client
These calls SHALL go through the client of the host endpoint: the routes that
act on far tasks, sessions and posts, the query routes (`hosts`, "Forward of a
query to a host"), the model route (`hosts`, "Host models route") and the
pusher.

#### Scenario: A query and a push
- **WHEN** the source queries and pushes to one host
- **THEN** both use the one client

### Requirement: Open connections of the client
The client of a host SHALL keep its connections open, so a call opens no new SSH
channel.

#### Scenario: Repeated calls
- **WHEN** the source calls a host again and again
- **THEN** it opens no new SSH channel

### Requirement: Client of a changed endpoint
A changed endpoint SHALL replace the client.

#### Scenario: A new endpoint
- **WHEN** the endpoint of a host changes
- **THEN** the source makes a new client

### Requirement: No shared client for part B
Part B SHALL need neither the client of the part A follower nor that of the part
C pusher.

#### Scenario: A host with part B alone
- **WHEN** a host has no link stream and no fleet route
- **THEN** part B works

### Requirement: Accept-Encoding of clients
Each `ariadne-client` client SHALL send `Accept-Encoding: gzip`. So the clients
of parts A and C gain it too.

#### Scenario: A request
- **WHEN** a client sends a request
- **THEN** it has `Accept-Encoding: gzip`

### Requirement: Decoding of a gzip answer
Each `ariadne-client` client SHALL decode a `gzip` answer.

#### Scenario: A gzip answer
- **WHEN** a client gets a `gzip` answer
- **THEN** it decodes it

### Requirement: Compressed answers
The daemon SHALL answer with `Content-Encoding: gzip` when the request accepts
it, the body is JSON, and the body is 1 KiB or more. Below 1 KiB the gain is
small: the measured health answer goes from 441 B to 288 B.

#### Scenario: A large JSON answer
- **WHEN** a client accepts gzip and the JSON body is 1 KiB or more
- **THEN** the answer is `gzip`

#### Scenario: A small answer
- **WHEN** the body is below 1 KiB
- **THEN** it is not compressed

### Requirement: Event streams uncompressed
Event streams SHALL NOT be compressed.

#### Scenario: A stream
- **WHEN** a client accepts gzip on an event stream
- **THEN** the stream is not compressed

### Requirement: No Compression on the forward
The SSH forward SHALL NOT set `Compression`. The OpenSSH manual advises against
compression on a connection that carries trusted and untrusted traffic, and the
forward also carries the desktop app and agent text.

#### Scenario: A forward command
- **WHEN** the daemon starts a forward
- **THEN** the command sets no `Compression`

### Requirement: Uncompressed request bodies
Request bodies SHALL NOT be compressed: a push sends one changed item, and the
large bodies are answers.

#### Scenario: A push
- **WHEN** the source pushes an item
- **THEN** its request body is not compressed

### Requirement: Push of an updated repository
A `repository_updated` event SHALL push that one repository: one `PUT
/v1/repositories/{id}` to the host repository of its pair (`hosts`, "Settings of
a matched repository").

#### Scenario: One updated repository
- **WHEN** one repository is updated
- **THEN** only that one is pushed

### Requirement: Pair of the last read
The pusher SHALL use the pair of the last read where the forge repository (kind,
host, owner, name) and base branch of the repository are the same as at that
read. Else it pairs again (see "Events that pair again").

#### Scenario: Unchanged identity
- **WHEN** the update changes a setting only
- **THEN** the pusher uses the known pair

### Requirement: Events that pair again
A `repository_created` or `repository_deleted` event, an update that changes the
forge repository or the base branch, and a pusher with no pairs yet SHALL read
`GET /v1/repositories` of the host one time.

#### Scenario: A created repository
- **WHEN** a repository is created
- **THEN** the pusher reads the list once

### Requirement: Pairing again
After that read of the list, the pusher SHALL pair again.

#### Scenario: A changed base branch
- **WHEN** an update changes the base branch
- **THEN** the pusher pairs again before its push

### Requirement: Cloned repository in the list
A repository that the host clones (`hosts`, "Clone of a missing repository")
SHALL join the list of that read with the registration that the clone answers,
so the push takes no second read.

#### Scenario: A clone during the pairing
- **WHEN** the host clones a repository
- **THEN** the list is read once

### Requirement: Pushes after a new pairing
The pusher SHALL then push the changed repository and each other repository
whose pair moved.

#### Scenario: A moved pair
- **WHEN** the pairing moves another repository's pair
- **THEN** both are pushed

### Requirement: Counts after a new pairing
The pusher SHALL count `missing_repositories` and `skipped_permissions` again
after it pairs (`hosts`, "Fields of the sync state", "Recount of skipped
permissions").

#### Scenario: A recount
- **WHEN** the pusher pairs again
- **THEN** both counts are up to date

### Requirement: One scan for each daemon
One scan SHALL run for each daemon at each host check, not one for each host.

#### Scenario: Two hosts
- **WHEN** a daemon has two hosts
- **THEN** one scan runs

### Requirement: Stamps of the scan
The scan SHALL read the stamp of each file of each skill directory and of
`config.toml`: the size, the modification time, the inode and the mode.

#### Scenario: A new file and a mode change
- **WHEN** a file appears or its mode changes
- **THEN** the scan sees a change

### Requirement: Content reads of the scan
The scan SHALL read the content of a file only where its stamp changed.

#### Scenario: A touch
- **WHEN** a file is touched with the same content
- **THEN** it is read and found unchanged

#### Scenario: An unchanged stamp
- **WHEN** a stamp did not move
- **THEN** the file is not read

### Requirement: Queue of a changed skill
A skill whose files changed SHALL be queued on the pusher of each `ready` host.

#### Scenario: Changed supporting files
- **WHEN** a supporting file of a skill changes
- **THEN** each `ready` host takes the skill

#### Scenario: Later changes
- **WHEN** a supporting file of a skill changes again
- **THEN** the change replaces the copy on each `ready` host

### Requirement: Queue of a changed config file
A changed `config.toml` SHALL queue the configuration push (`hosts`, "Portable
settings push") on each `ready` host.

#### Scenario: A changed file
- **WHEN** `config.toml` changes
- **THEN** the configuration push is queued

### Requirement: Queue of an agent flag write
A write of the extra flags of an agent (`PUT /v1/agents/{id}`) changes only the
store, so it SHALL queue the configuration push on each `ready` host itself.

#### Scenario: A flag write
- **WHEN** the user writes agent flags
- **THEN** the configuration push is queued

### Requirement: Scan with no change
A scan that finds no change SHALL queue nothing.

#### Scenario: No change
- **WHEN** no stamp moved
- **THEN** nothing is queued

### Requirement: No content read with no change
A scan that finds no change SHALL read no content.

#### Scenario: No change
- **WHEN** no stamp moved
- **THEN** no content is read

### Requirement: Digest route
`GET /v1/sync/digest` on the host SHALL answer `SyncDigestDto`: `format` (2),
`digest`, and `items`, a map from an item key to a digest.

#### Scenario: A digest
- **WHEN** a client reads the digest
- **THEN** it has `format`, `digest` and `items`

### Requirement: ETag of the digest
The digest answer SHALL have `ETag` set to `digest`.

#### Scenario: A digest answer
- **WHEN** the route answers
- **THEN** `ETag` equals `digest`

### Requirement: Unchanged digest
A request with `If-None-Match` equal to `digest` SHALL get `304` with no body.

#### Scenario: No change
- **WHEN** the digest did not move
- **THEN** the answer is `304`

### Requirement: Digest route in OpenAPI
The OpenAPI document SHALL carry the digest route.

#### Scenario: The document
- **WHEN** a client reads the OpenAPI document
- **THEN** it has `GET /v1/sync/digest`

### Requirement: Digest of a skill
The `skill:<name>` item SHALL cover the document and each supporting file (path,
bytes, executable bit), as a skill push sends them (`hosts`, "Content of a skill
push").

#### Scenario: A changed supporting file
- **WHEN** a supporting file changes
- **THEN** the digest of the skill changes

### Requirement: Digest of a default built-in skill
A built-in skill at its shipped default SHALL digest as default plus its files,
so a host copy that is not default drifts and a reset repairs it (`hosts`, "Push
of a default built-in skill").

#### Scenario: A host copy that is not default
- **WHEN** the host's copy of a default built-in differs
- **THEN** the digest differs and a reset repairs it

### Requirement: Digest of a workflow
The `workflow:<name>` item SHALL cover the document.

#### Scenario: A changed workflow
- **WHEN** the document changes
- **THEN** the digest changes

### Requirement: Digest of a repository
The `repository:<host repository id>` item SHALL cover `default_workflow`,
`description`, `permission_mode`, `base_branch`, `forge.enabled`,
`forge.webhook_enabled` and `forge.poll_interval_minutes` (`hosts`, "Settings of
a matched repository", "Webhook settings of a matched repository").

#### Scenario: A changed permission mode
- **WHEN** the permission mode changes
- **THEN** the digest changes

### Requirement: Digest of a learned permission
The `learned:<host repository id>:<tool name>:<level>:<key>` item SHALL cover
the fields that `POST /v1/permissions/learned` writes (`hosts`, "Row that the
learned route writes").

#### Scenario: A learned row
- **WHEN** a learned row changes
- **THEN** the digest of that key changes

### Requirement: Digest of the AI settings
The `ai` item SHALL cover `enabled`, both thresholds, and the `gateway` and
`model` of the AI permission model (`hosts`, "AI permission settings push").

#### Scenario: A changed threshold
- **WHEN** a threshold changes
- **THEN** the `ai` digest changes

### Requirement: Digest of a model rank
The `model_rank:<model id>` item SHALL cover the rank of a model that has one.

#### Scenario: A ranked model
- **WHEN** a model has a rank
- **THEN** the key `model_rank:<model id>` exists

### Requirement: Digest of a disabled model
The `model_disabled:<model id>` item SHALL cover a model that is turned off.

#### Scenario: A turned-off model
- **WHEN** a model is turned off
- **THEN** the key `model_disabled:<model id>` exists

### Requirement: Model keys only where the setting is
A model key SHALL exist only where the setting does, so a rank or a flag that
only the host has is never compared (`hosts`, "Model entries that only the host
has").

#### Scenario: A rank of the host
- **WHEN** only the host ranks a model
- **THEN** the source does not compare it

### Requirement: Digest of a dashboard
The `dashboard:<name>` item SHALL cover the document, or `default` for a shipped
dashboard at its default, so a reset agrees with the host whatever its default
is (`hosts`, "Push of a default shipped dashboard").

#### Scenario: A default dashboard
- **WHEN** a shipped dashboard is at its default
- **THEN** its digest covers `default`

### Requirement: Digest of the tunnel switch
The `tunnel` item SHALL cover the switch (`hosts`, "Tunnel switch push").

#### Scenario: A changed switch
- **WHEN** the switch changes
- **THEN** the `tunnel` digest changes

### Requirement: Digest of an AI gateway
The `ai_gateway:<name>` item SHALL cover `base_url` and `api_key` (`hosts`, "AI
gateway push route").

#### Scenario: A key changed on the host
- **WHEN** the key on the host changes
- **THEN** the digest differs and the source repairs it

### Requirement: Digest of coding models
The `coding_models:<name>` item SHALL cover the coding models of the gateway, in
order.

#### Scenario: A drift
- **WHEN** the coding models of a gateway differ on the host
- **THEN** the digest differs and the source repairs it

### Requirement: Coding models key of each gateway
A host with the digest route SHALL have the `coding_models:<name>` key for each
gateway, also for an empty list (`hosts`, "Store of pushed coding models").

#### Scenario: An empty list
- **WHEN** a gateway has no coding models
- **THEN** the key still exists

### Requirement: Digest of the decision model item
The `decision_model` item SHALL cover the gateway and model, or two nulls
(`hosts`, "Digest of the decision model").

#### Scenario: No default model
- **WHEN** no decision model is set
- **THEN** the item covers two nulls

#### Scenario: A drift
- **WHEN** the default decision model differs on the host
- **THEN** the digest differs and the source repairs it

### Requirement: Digest of the installed agents
The `acp_agents` item SHALL cover the id and the version of each agent of the
installed set.

#### Scenario: A new version
- **WHEN** an installed agent gets a new version
- **THEN** the digest changes

### Requirement: Set that the host digests
The host SHALL digest the set of installed agents that it saved
(`agent-install`, "Digest item of the set").

#### Scenario: A saved set
- **WHEN** a host saved a set
- **THEN** `acp_agents` covers that set

### Requirement: No installed set key
A host that saved no set of installed agents SHALL have no `acp_agents` key
(`agent-install`, "Host with no saved set").

#### Scenario: No saved set
- **WHEN** a host saved no set
- **THEN** its digest has no `acp_agents` key

### Requirement: Digest of the configuration
The `config` item SHALL cover the values that the host applies now for the
fields that the source manages. These are each portable field (`hosts`,
"Portable fields"), each agent of the last accepted `PUT /v1/config/sync` body
without its `command`, and the flag list that the host applies now for each
agent id in the `agent_flags` of that body.

#### Scenario: An agent icon
- **WHEN** only an agent icon changes
- **THEN** the digest changes

### Requirement: Values left out of the configuration digest
The `config` item SHALL leave out the `command` of an agent and each worker-only
agent and flag list. The host keeps those by design (`hosts`, "Worker-only
agents and flags"), so a digest with them would push again for ever.

#### Scenario: A worker command
- **WHEN** the worker has its own command or flag list
- **THEN** no push repeats

### Requirement: Host edit of a managed value
A host edit of a managed value SHALL change the digest, for example a flag list
written with `PUT /v1/agents/{id}`.

#### Scenario: A managed flag list
- **WHEN** a user writes a managed flag list on the host with `PUT
  /v1/agents/{id}`
- **THEN** the digest changes and the source repairs it with a `PUT`

### Requirement: Record of the managed values
The host SHALL keep the applied agent ids, flag ids and skipped agent metadata
of the last accepted body in `portable-managed.json` beside
`portable-config.json`.

#### Scenario: A restart of the host
- **WHEN** the host restarts after an accepted body
- **THEN** it still digests the managed values

### Requirement: Configuration key before a body
A host that has accepted no body SHALL have no `config` key, so the source
pushes it.

#### Scenario: A new host
- **WHEN** it accepted no configuration
- **THEN** the source pushes the configuration

### Requirement: Metadata of a skipped agent
For each skipped agent, the host SHALL keep its id, command and icon in sync
metadata.

#### Scenario: A skipped agent
- **WHEN** an agent is skipped
- **THEN** the metadata has its id, command and icon

### Requirement: Skipped agent in the digest
While the command of a skipped agent is absent from PATH, the digest SHALL
include its id and icon while the host has no mapping for that id.

#### Scenario: An absent command
- **WHEN** the command is absent and there is no mapping
- **THEN** the digest has the id and icon

### Requirement: Skipped agent that becomes available
Once the command of a skipped agent is available or the host has a mapping, the
host SHALL omit it from the digest, so the next digest read pushes the agent.

#### Scenario: A command installed
- **WHEN** the user installs the command
- **THEN** the source pushes the agent at the next digest read

#### Scenario: A mapping after a restart
- **WHEN** a worker mapping is added and the host restarts
- **THEN** the skip clears

### Requirement: Skipped agents with a worker mapping in status
A status read SHALL exclude skipped agents that now have a live worker mapping.

#### Scenario: A mapped agent
- **WHEN** a status read finds a live mapping
- **THEN** the agent is not listed as skipped

### Requirement: Configuration status on a new connection
On a new connection, the source SHALL read the configuration status even when
the digest agrees, so it reports the skipped agents without a redundant push.

#### Scenario: A restarted source
- **WHEN** the source restarts and the digest agrees
- **THEN** it reads the status and pushes nothing

### Requirement: Push of a skipped command that the source no longer names
If that status names a skipped command that the source no longer names, the
source SHALL push its configuration.

#### Scenario: A changed command
- **WHEN** the source changed the command of a skipped agent
- **THEN** it pushes the configuration

### Requirement: Push of an explicit path on a skipped agent
The source SHALL also push where the command of a skipped agent now holds an
explicit path, so the host refuses it (`hosts`, "Explicit paths in commands").

#### Scenario: A path added
- **WHEN** the command of a skipped agent gets a path
- **THEN** the source pushes and the push fails

### Requirement: Status read after a failed first digest scan
A failed first digest scan SHALL NOT lose that status read on its retry.

#### Scenario: A failed first read
- **WHEN** the first digest read fails and is retried
- **THEN** the skips are still reported

### Requirement: Transfer after a failed restart
After a status arrives, a failed restart SHALL keep its next transfer as a PUT.

#### Scenario: A failed restart
- **WHEN** a restart fails after the status
- **THEN** the next transfer is a `PUT`

### Requirement: Form of a digest
A digest SHALL be the lowercase hex SHA-256 of the canonical JSON of the covered
fields: object keys sorted, no white space.

#### Scenario: Key order
- **WHEN** two objects have the same fields in another order
- **THEN** their digests are the same

### Requirement: Digest of all items
The `digest` of the answer SHALL be the SHA-256 of the keys and digests in key
order.

#### Scenario: One changed item
- **WHEN** one item changes
- **THEN** `digest` changes

### Requirement: Source digest map
The source SHALL compute the same map for each item it pushes, with the host ids
of its pairs.

#### Scenario: A paired repository
- **WHEN** the source computes a repository digest
- **THEN** its key has the host repository id

### Requirement: Source digest of the configuration
For `config`, the source SHALL digest the same fields of the body it would send,
with no `command`.

#### Scenario: A source command
- **WHEN** only a command differs
- **THEN** the `config` digest agrees

### Requirement: Push of a differing item
An item whose key is absent on the host, or whose digest differs, SHALL be
pushed again with the value of the source.

#### Scenario: A ready host with drift
- **WHEN** some items differ
- **THEN** only those items are pushed

### Requirement: Key that only the host has
A key that only the host has SHALL NOT be touched (`hosts`, "Items that only the
host has").

#### Scenario: A host item
- **WHEN** the host has an item that the source lacks
- **THEN** it is not touched

### Requirement: Digest with no decision model key
A digest with no `decision_model` key identifies a host that predates the route,
so the source SHALL skip this item (`hosts`, "Digest without a decision model").

#### Scenario: A legacy host
- **WHEN** the digest has no `decision_model`
- **THEN** the host reaches `in_sync`

### Requirement: Gateway with no coding models key
A gateway that the host has with no `coding_models:<name>` key SHALL make the
source skip that coding models item (`hosts`, "Older host without the coding
models route").

#### Scenario: A host without the coding models route
- **WHEN** the digest has no `coding_models` key for a gateway
- **THEN** the host takes the other settings

### Requirement: Request of a digest push
A push that a digest starts SHALL always send its request, also where the body
is the same as the last push: for `config`, a `PUT /v1/config/sync`, not a `GET
/v1/config/sync`.

#### Scenario: A repair of an unchanged body
- **WHEN** a digest starts a configuration push
- **THEN** it sends a `PUT`

### Requirement: Digest read before the push
On each `ready`, the pusher SHALL read the digest before it pushes.

#### Scenario: A ready host
- **WHEN** a host becomes `ready`
- **THEN** the digest is read first

### Requirement: Push of the found items only
The pusher SHALL then push only the items that the digest comparison finds (see
"Push of a differing item").

#### Scenario: A ready host with one drifted item
- **WHEN** a host becomes `ready`
- **THEN** only that item is pushed

### Requirement: Queued deletions with a digest
Queued deletions SHALL still run (`hosts`, "Deletions across a recovery").

#### Scenario: A queued deletion
- **WHEN** a deletion is queued and the digest agrees
- **THEN** the deletion runs

### Requirement: Digest read after the queue empties
The pusher SHALL read the digest again when its queue is empty after a push.

#### Scenario: A repair
- **WHEN** a push repairs a differing item
- **THEN** the digest is read again

#### Scenario: A repair that does not hold
- **WHEN** a repair does not change the digest
- **THEN** the next read is the timed one

### Requirement: Timed digest read
While the host is `ready`, the pusher SHALL read the digest each 60 seconds,
with `If-None-Match`. A change made by hand on the host lives 60 seconds at
most, for one small request each minute.

#### Scenario: A change made on the host
- **WHEN** the host changes a pushed item by hand
- **THEN** the source pushes it again within the interval

#### Scenario: While a push has failed
- **WHEN** another push has failed or a restart waits
- **THEN** the digest is still checked

#### Scenario: A refused repository
- **WHEN** one repository push is refused
- **THEN** repairs of the other items go on

#### Scenario: A failed repository push
- **WHEN** a repository push has failed
- **THEN** it waits for its retry

### Requirement: In sync with digests
The host SHALL be `in_sync` when the digest comparison finds no item to push, no
push has failed, and no restart waits.

#### Scenario: Matching digests
- **WHEN** all digests match
- **THEN** the host is `in_sync`

### Requirement: Failure of a digest push
A push that the digest comparison starts SHALL fail and retry as a failed push
does (`hosts`, "Retry of a failed push").

#### Scenario: A refused digest push
- **WHEN** the host refuses it
- **THEN** it retries with backoff

#### Scenario: A repository retry with no store
- **WHEN** a retry cannot read the store
- **THEN** the push stays failed

### Requirement: Pending restart with a digest
A digest SHALL NOT change the pending restart behavior (`hosts`, "Pending
restart state"). A configuration push answered with `pending_restart` keeps that
state.

#### Scenario: A pending restart
- **WHEN** a configuration push waits for a restart
- **THEN** the state stays `pending_restart`

### Requirement: Configuration status read while pending
While `pending_restart` lasts, the pusher SHALL read `GET /v1/config/sync` with
each digest read, until the host reports `in_sync` or `failed`.

#### Scenario: A pending restart
- **WHEN** each digest read runs
- **THEN** the pusher also reads the configuration status

### Requirement: Unknown digest format
A digest `format` that the source does not know SHALL fall back to the full push
(`hosts`, "Push on ready").

#### Scenario: An unknown format
- **WHEN** the format is unknown
- **THEN** the full push runs

#### Scenario: A previous format
- **WHEN** the host answers an earlier format
- **THEN** the full push runs

### Requirement: Deletions and the digest
A digest SHALL NOT find a deletion made at the source: the key of a deleted item
is then only on the host, and stays.

#### Scenario: A deletion at the source
- **WHEN** an item is deleted on the source
- **THEN** the digest does not remove it from the host

### Requirement: Queue of deletions beside the digest
Deletions SHALL keep the queue of failed and queued pushes (`hosts`, "Deletions
across a recovery").

#### Scenario: A queued deletion
- **WHEN** a queued skill deletion waits and the host recovers
- **THEN** the deletion reaches the host

#### Scenario: A workflow made again
- **WHEN** a workflow is made again before its deletion runs
- **THEN** the new workflow supersedes the deletion

#### Scenario: An item made again
- **WHEN** the item is made again before a deletion retry
- **THEN** the retry writes the item

### Requirement: Item that the host lost
An item that the source holds and the host lost, also by a deletion on the host,
SHALL be pushed again (see "Push of a differing item").

#### Scenario: A workflow deleted on the host
- **WHEN** a user deletes a workflow on the host
- **THEN** the source pushes it again

### Requirement: Capability of part C
A host with part C SHALL list `fleet-state-v1` in `capabilities` of `GET
/v1/remote-tasks/protocol`.

#### Scenario: A protocol read
- **WHEN** a client reads the protocol
- **THEN** it lists `fleet-state-v1`

### Requirement: Capability read before a fleet push
The source SHALL read the protocol route before it pushes.

#### Scenario: A ready host
- **WHEN** a host becomes `ready`
- **THEN** the source reads the route before any push

### Requirement: Fleet state for listed hosts alone
The source SHALL push the fleet state only to a host that lists the capability
(see "Fleet push on ready and on change").

#### Scenario: A host without the capability
- **WHEN** a host does not list it
- **THEN** no fleet state is pushed to it

### Requirement: Host that refuses fleet state
A host that does not list the capability, or that answers `404` to the route or
to `PUT /v1/fleet`, SHALL get no fleet state until its next `ready`.

#### Scenario: An old host
- **WHEN** a host answers `404`
- **THEN** it gets no fleet push until its next `ready`

#### Scenario: A lag on an unsupported host
- **WHEN** the fleet pusher lags
- **THEN** the host is not asked again

### Requirement: Source of FleetStateDto
The `source` of `FleetStateDto` SHALL be the `daemon_id` and `version` of the
source.

#### Scenario: A fleet state
- **WHEN** a host reads it
- **THEN** `source` names the source daemon

### Requirement: Revision of the fleet state
`revision` SHALL be a counter that the source keeps in its store. It grows by
one with each new content. It survives a restart of the source and a change of
its clock, so a newer state always has a higher revision.

#### Scenario: A restart with an earlier clock
- **WHEN** the source restarts with an earlier clock
- **THEN** it sends a higher revision

### Requirement: Revision written before the push
The source SHALL write the `revision` before the push.

#### Scenario: A new content
- **WHEN** the fleet content changes
- **THEN** the store has the new revision before the push goes

### Requirement: Name of the receiving host
`you` SHALL be the name that the source gives the receiving host.

#### Scenario: A push to a host
- **WHEN** the source pushes to `box`
- **THEN** `you` is `box`

### Requirement: Host entries of the fleet state
`hosts` SHALL have one entry for each host of `GET /v1/hosts` of the source, in
that order. An entry has `name`, `kind`, `status`, `color`, `held`,
`held_reason`, `pressure` (the worst level, or null) and `sync_state`.

#### Scenario: Three hosts
- **WHEN** the source has three hosts
- **THEN** `hosts` has them in the order of its list

### Requirement: Held reason of a fleet host
The `held_reason` of a fleet host entry SHALL be the names of the metrics that
hold the host, such as `memory, disk`, with no value (see "Fields that the fleet
state never has").

#### Scenario: A held host
- **WHEN** memory and disk hold a host
- **THEN** the reason names both with no value

### Requirement: Own entry of the source
The entry of the source itself SHALL have the name `local`, as the source names
it.

#### Scenario: The source
- **WHEN** a host reads the fleet state
- **THEN** one entry is named `local`

### Requirement: Goal entries of the fleet state
`goals` SHALL have one entry for each goal of the fleet (see "Goals of the fleet
state"), with `id`, `title` and `status`.

#### Scenario: One goal
- **WHEN** the source has an active goal
- **THEN** it has one entry

### Requirement: Task entries of the fleet state
`tasks` SHALL have one entry for each task of the fleet, with `id`, `goal_id`
(null for a task with no goal), `title`, `status` and `host`, the host that runs
the task as the source names it (`local` for the source).

#### Scenario: A far task
- **WHEN** a task runs on `box`
- **THEN** its entry has the host `box`

### Requirement: Truncated flag
`truncated` SHALL be true where a size limit left out a goal or a task (see
"Goal limit of the fleet state", "Task limit of the fleet state").

#### Scenario: More than the limit
- **WHEN** the source has more than 500 tasks
- **THEN** `truncated` is true

### Requirement: Fields that the fleet state never has
The fleet state SHALL have no other field: no raw stats, description, reason,
branch, request URL, path, repository, session, transcript or setting. Stats
change at each sample, so a push of them would send the load of each host to
every host each 5 seconds. The other fields can carry secrets, local paths or
session content.

#### Scenario: A push
- **WHEN** the source builds a fleet state
- **THEN** it carries no raw stats, path or session content

### Requirement: Goals of the fleet state
The goals of the fleet state SHALL be the goals of the source whose status is
`planning` or `active`.

#### Scenario: An active goal
- **WHEN** the source has an active goal
- **THEN** the fleet state has it

### Requirement: Tasks of the fleet state
The tasks of the fleet state SHALL be each task of those goals, and each task
with no goal whose status is not final.

#### Scenario: A task with no goal
- **WHEN** a worker has not answered for a task with no goal
- **THEN** the fleet state still has it

#### Scenario: A removed task
- **WHEN** a task is removed
- **THEN** it leaves the fleet state

### Requirement: Ended goal in the fleet state
A `completed` or `cancelled` goal SHALL leave the fleet state, with its tasks.

#### Scenario: An ended goal
- **WHEN** a goal completes
- **THEN** it leaves with its tasks

### Requirement: Goal limit of the fleet state
The fleet state SHALL have 100 goals at most: the goals that changed last.

#### Scenario: Many goals
- **WHEN** the source has more than 100 open goals
- **THEN** the latest changed ones stay

### Requirement: Task limit of the fleet state
The fleet state SHALL have 500 tasks at most: the tasks that changed last. An
entry is about 200 B, against 4.4 KB for a whole task (measured), so a push
stays near 120 KB at most.

#### Scenario: Many tasks
- **WHEN** the source has more than 500 open tasks
- **THEN** the latest changed ones stay

### Requirement: Change that orders the fleet state
A goal or a task (a mirror of a far task too) SHALL have changed when it was
created or moved to another status (a dependency failure is one), so an edit of
a field that the state does not hold never moves it in or out.

#### Scenario: An edit of an excluded goal
- **WHEN** an excluded goal is edited
- **THEN** it stays out

#### Scenario: A dependency failure of an excluded mirror
- **WHEN** an excluded mirrored task fails for a dependency
- **THEN** it moves into the state

### Requirement: Sort of the fleet lists
The lists of the fleet state SHALL be sorted by ID.

#### Scenario: A push
- **WHEN** the source builds the lists
- **THEN** they are in ID order

### Requirement: Title length in the fleet state
A title SHALL be cut at 120 characters.

#### Scenario: A long title
- **WHEN** a title has 200 characters
- **THEN** the fleet state has 120

### Requirement: Fleet push on ready and on change
The source SHALL send `PUT /v1/fleet` with the whole `FleetStateDto` to each
`ready` host on its `ready`, and after each change of the content of the fleet
state.

#### Scenario: A host that returns
- **WHEN** a host returns to `ready`
- **THEN** it gets a push

#### Scenario: A reconnect missed in a lag
- **WHEN** the pusher lags and misses a reconnect
- **THEN** the host gets a push

### Requirement: No push for an unchanged content
A change of a field that the fleet state does not hold SHALL send no push.

#### Scenario: An outside field
- **WHEN** a task description changes
- **THEN** no push is sent and the order does not change

#### Scenario: A lag with no change
- **WHEN** the bus lags with no `ready` or content change
- **THEN** no push is sent

### Requirement: One push for each settle
The source SHALL send at most one push to a host each settle time of 1 second,
with the newest content.

#### Scenario: Many changes
- **WHEN** many changes come within a second
- **THEN** one push carries them

#### Scenario: A slow push
- **WHEN** a push is slow and a newer revision exists
- **THEN** the newer one is not marked as sent

#### Scenario: A restart of the source
- **GIVEN** a source that restarts and moves every host at once
- **WHEN** the moves come
- **THEN** one push carries them all

#### Scenario: The traffic of a busy minute
- **GIVEN** the store of this daemon shows 447 task status changes in 9.5 days,
  12 in its busiest minute
- **WHEN** that minute runs at the size limit of the fleet state
- **THEN** it costs about 24 KB/s for each host, and a state with one active
  goal is about 2 KB

### Requirement: Retry of a failed fleet push
A fleet push that fails SHALL be tried again after the sync retry delay, doubled
after each failure up to 60 seconds, as a failed push is (`hosts`, "Backoff of
failed pushes").

#### Scenario: A refused push
- **WHEN** a fleet push fails
- **THEN** it retries with a longer wait

### Requirement: Newer content replaces a failed push
A newer content SHALL replace the failed one.

#### Scenario: A change during a retry
- **WHEN** the content changes after a failure
- **THEN** the retry sends the newest

### Requirement: Failed fleet push beside other pushes
A failed fleet push SHALL hold back no other push.

#### Scenario: A failed fleet push
- **WHEN** it fails
- **THEN** the other pushes run

### Requirement: Sync state after a failed fleet push
A failed fleet push SHALL NOT change `sync.state`.

#### Scenario: A failed fleet push
- **WHEN** it fails
- **THEN** `sync.state` stays

### Requirement: Part C alone
Part C SHALL need no other part.

#### Scenario: No stream or digest
- **WHEN** a host has no link stream and no digest
- **THEN** the fleet push works

### Requirement: Own client of the fleet pusher
The part C pusher SHALL keep its own HTTP client for each `ready`.

#### Scenario: A fleet push
- **WHEN** the source pushes a fleet state
- **THEN** it uses its own client

### Requirement: Bus follow of the fleet pusher
The part C pusher SHALL follow the local bus for the changes of the fleet
content.

#### Scenario: A local change
- **WHEN** a goal changes
- **THEN** the fleet pusher sees it

### Requirement: One fleet state for each source
The host SHALL keep one fleet state for each source daemon ID: the one with the
highest `revision`.

#### Scenario: Two sources
- **WHEN** two sources push
- **THEN** the host keeps one state for each

### Requirement: Older or equal revision
A push with a lower or equal `revision` SHALL change nothing. So a late push
never writes over a newer one.

#### Scenario: An older revision
- **WHEN** an older revision arrives
- **THEN** the host keeps its state

### Requirement: Answer to an older revision
A push with a lower or equal `revision` SHALL answer `200` with the state the
host keeps.

#### Scenario: An older revision
- **WHEN** an older revision arrives
- **THEN** the answer is `200` with the kept state

### Requirement: File of the fleet states
The host SHALL write the fleet states to `fleet.json` under its home, so a
restarted host keeps them.

#### Scenario: A restart
- **WHEN** the host restarts
- **THEN** it has the fleet states

### Requirement: Read of the fleet states
`GET /v1/fleet` SHALL answer `{"states": [ReceivedFleetStateDto]}`, sorted by
source daemon ID. It answers an empty list where no source has pushed.

#### Scenario: No push yet
- **WHEN** no source has pushed
- **THEN** the list is empty

### Requirement: Fleet routes in OpenAPI
The OpenAPI document SHALL carry `GET` and `PUT /v1/fleet`.

#### Scenario: The document
- **WHEN** a client reads the OpenAPI document
- **THEN** it has both routes

### Requirement: Read-only fleet state on the host
The host SHALL never change a fleet state.

#### Scenario: Time passes
- **WHEN** time passes on the host
- **THEN** the host does not change the state

### Requirement: Only route that writes a fleet state
No route other than `PUT /v1/fleet` SHALL write a fleet state.

#### Scenario: Another route
- **WHEN** a client calls another route of the host
- **THEN** no fleet state is written

### Requirement: Fleet push with a session header
`PUT /v1/fleet` SHALL refuse a request with a session header with `403`, so no
agent writes it.

#### Scenario: An agent
- **WHEN** a request has a session header
- **THEN** the answer is `403`

### Requirement: Event of a changed fleet state
A changed fleet state SHALL publish `fleet_updated` with the `FleetStateDto`.

#### Scenario: A new revision
- **WHEN** a push changes the state
- **THEN** `fleet_updated` is published

### Requirement: Scope of fleet_updated
`fleet_updated` SHALL have no goal or task scope.

#### Scenario: A scoped client
- **WHEN** a client filters by a goal
- **THEN** the event has no goal scope

### Requirement: No fleet event on the link stream
The link stream SHALL NOT send `fleet_updated` (see "Events that a link stream
does not send").

#### Scenario: A link stream
- **WHEN** the host publishes `fleet_updated`
- **THEN** the link stream does not send it

### Requirement: Fleet state without parts A and B
A host without part A or part B SHALL take the fleet state all the same: the
host behavior of the fleet state (see "One fleet state for each source", "Event
of a changed fleet state") needs only part C on the host.

#### Scenario: A host with part C only
- **WHEN** a host lacks parts A and B
- **THEN** it takes the fleet state

### Requirement: Fields of ReceivedFleetStateDto
A `ReceivedFleetStateDto` SHALL be a `FleetStateDto` with one more field,
`received_at`: the time, as RFC 3339, at which the host received this revision.

#### Scenario: A kept state
- **WHEN** a client reads it
- **THEN** it has `received_at`

### Requirement: Time of received_at
The host SHALL set `received_at` when it keeps a state. So the own clock of the
host tells how old a state is, whatever the clock of the source.

#### Scenario: A kept state
- **WHEN** the host keeps a new revision
- **THEN** `received_at` is the time of the host

### Requirement: received_at from the source
The source SHALL never send `received_at`.

#### Scenario: A push
- **WHEN** the source pushes a fleet state
- **THEN** it has no `received_at`

### Requirement: received_at of a repeated revision
A push of the same revision SHALL NOT move `received_at`.

#### Scenario: The same revision
- **WHEN** the source sends the same revision
- **THEN** `received_at` does not move

### Requirement: Ring in memory
The ring SHALL be in memory, so a host restart loses it.

#### Scenario: A restart
- **WHEN** the host restarts
- **THEN** the ring is empty

### Requirement: Read after a host restart
The next reconnect after a host restart SHALL take the batched read (see
"Batched read when not resumed").

#### Scenario: A reconnect
- **WHEN** the source reconnects to a restarted host
- **THEN** it reads in one batch
