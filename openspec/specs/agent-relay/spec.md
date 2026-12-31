# Agent relay Specification

## Purpose

In scope:

- the relay of one agent's stdio

Out of scope:

- the daemon runtime in [[acp-runtime]], which remains unchanged
- daemon launch integration, tmux, and herdr

Known gaps:

- Relay process crashes and machine restarts do not restart the child or restore
  journal ownership. Existing journal files prevent accidental reuse of a
  session ID. Operators can inspect and remove those files after they confirm no
  relay owns the session.
- Frame size and journal retention limits are not implemented.

## Requirements

### Requirement: Ownership of the agent stdio
The relay SHALL own one agent's stdio independently of daemon connections.

#### Scenario: No daemon
- **WHEN** no daemon is connected to a relay
- **THEN** the relay keeps the stdio of its agent

### Requirement: Relay command
The relay SHALL start as `ariadned relay --session ID --agent NAME --task ID
[--home PATH] -- PROGRAM [ARG ...]`. The relay runs as a subcommand of the
shipped daemon binary.

#### Scenario: A start
- **WHEN** a caller runs the relay command with a program
- **THEN** the relay starts it

### Requirement: Dispatch before daemon startup
The binary SHALL dispatch the relay subcommand before daemon configuration,
telemetry, or database startup.

#### Scenario: A relay run
- **WHEN** the relay subcommand runs
- **THEN** no daemon configuration, telemetry or database starts

### Requirement: Child process of the relay
The relay SHALL start exactly one child.

#### Scenario: A start
- **WHEN** the relay starts
- **THEN** one child runs

### Requirement: Environment and directory of the child
The child SHALL start with the inherited environment and working directory.

#### Scenario: A start
- **WHEN** the relay starts its child
- **THEN** the child has the environment and directory of the relay

### Requirement: Pipes of the child
The relay SHALL pipe stdin, stdout, and stderr of the child.

#### Scenario: A child
- **WHEN** the child runs
- **THEN** its three streams are pipes of the relay

### Requirement: Process group of the child
The child SHALL lead a separate process group.

#### Scenario: A child
- **WHEN** the child starts
- **THEN** it leads its own process group

### Requirement: No shell for the arguments
No shell SHALL interpret the command arguments.

#### Scenario: A shell character
- **WHEN** an argument has a shell character
- **THEN** the program gets it unchanged

### Requirement: Exit code of a Clap error
Clap errors SHALL exit 2.

#### Scenario: A bad argument
- **WHEN** a caller gives a bad argument
- **THEN** the command exits 2

### Requirement: Exit code of a relay failure
Relay failures SHALL exit 1.

#### Scenario: A failed relay
- **WHEN** the relay fails
- **THEN** it exits 1

### Requirement: Exit code of a completed operation
Completed relay operations SHALL exit 0.

#### Scenario: A completed operation
- **WHEN** a relay operation completes
- **THEN** the relay exits 0

### Requirement: Agent failure as an exit frame
An agent failure SHALL be an exit frame, rather than a relay failure.

#### Scenario: A failed agent
- **WHEN** the agent exits with an error
- **THEN** the relay sends an exit frame

### Requirement: Relay home
The relay SHALL resolve home through `--home`, `ARIADNE_HOME`, then
`~/.ariadne`, as the client does.

#### Scenario: The flag
- **WHEN** `--home` is given
- **THEN** it wins over `ARIADNE_HOME`

### Requirement: Relay session files
The relay SHALL use `HOME/relays/ID.sock` and `HOME/relays/ID.jsonl`.

#### Scenario: A session
- **WHEN** a relay starts for a session
- **THEN** it has that socket and that journal

### Requirement: Session ID of a relay
The session ID SHALL contain 1–64 ASCII letters, digits, hyphens, or
underscores.

#### Scenario: A bad ID
- **WHEN** the ID has a slash
- **THEN** the relay refuses it

### Requirement: Mode of the relay directory
The relay SHALL create the relay directory with mode 0700. The socket's parent
directory restricts access to the home owner.

#### Scenario: The directory
- **WHEN** the relay creates its files
- **THEN** the directory has 0700

### Requirement: Mode of the journal
The relay SHALL create the journal with mode 0600.

#### Scenario: The journal
- **WHEN** the relay creates its files
- **THEN** the journal has 0600

### Requirement: No overwrite of session files
The relay SHALL never overwrite existing session files.

#### Scenario: A second relay
- **WHEN** a second relay takes the same ID
- **THEN** it fails and the files stay

### Requirement: No unlink of an occupied socket
The relay SHALL never unlink an occupied socket.

#### Scenario: An occupied socket
- **WHEN** a relay starts while another relay holds the socket of its ID
- **THEN** the socket stays

### Requirement: Framing of the socket
The socket SHALL use UTF-8 JSON objects separated by newlines in both
directions.

#### Scenario: A frame
- **WHEN** the relay or the daemon sends a frame
- **THEN** it is one JSON object on one line

### Requirement: Greeting of a connection
The relay SHALL first send
`{"type":"hello","protocol_version":1,"last_input_seq":0}` on every connection.
This greeting precedes input and replay requests.

#### Scenario: A connection
- **WHEN** a client connects
- **THEN** the first frame is the greeting with the protocol version

### Requirement: last_input_seq of the greeting
`last_input_seq` SHALL report the last durably accepted daemon input number,
initially zero. It contains no output journal sequence.

#### Scenario: No input yet
- **WHEN** no input was accepted
- **THEN** `last_input_seq` is zero

### Requirement: Version check of a client
Clients MUST check the greeting's version before they send replay,
acknowledgments, or ACP input.

#### Scenario: A connection
- **WHEN** a client reads the greeting
- **THEN** it checks the version before it sends

### Requirement: Unsupported protocol version
A client SHALL disconnect without acknowledgment when it cannot support the
advertised version.

#### Scenario: An unknown version
- **WHEN** the greeting names a version that the client does not know
- **THEN** the client disconnects with no acknowledgment

### Requirement: Greeting outside the journal
The greeting SHALL NOT be journaled.

#### Scenario: A connection
- **WHEN** the relay sends the greeting
- **THEN** the journal does not have it

### Requirement: No acknowledgment of the greeting
The greeting SHALL NOT be acknowledged.

#### Scenario: A client with the greeting
- **WHEN** a client gets the greeting
- **THEN** it sends no acknowledgment for it

### Requirement: Agent transport
The agent transport SHALL remain ACP JSON lines.

#### Scenario: The child
- **WHEN** the relay talks to the agent
- **THEN** it uses ACP JSON lines

### Requirement: Output frame of a line
Each complete stdout or stderr line SHALL become one output frame. An
unterminated final line also becomes a frame.

#### Scenario: A final line
- **WHEN** the output ends with no newline
- **THEN** that line becomes a frame

### Requirement: Line terminator of an output frame
The relay SHALL remove the line terminator of a line.

#### Scenario: A line
- **WHEN** the agent writes a line
- **THEN** the frame data does not have its terminator

### Requirement: Content of an output frame
The relay SHALL preserve the other contents of a line without parsing ACP.

#### Scenario: A line
- **WHEN** the agent writes a line
- **THEN** the frame data is the line as written

### Requirement: Sequence of output frames
Output frames SHALL have increasing `seq` values starting at 1.

#### Scenario: First frame
- **WHEN** the agent writes its first line
- **THEN** its `seq` is 1

### Requirement: Order within one pipe
Stdout order and stderr order SHALL each match their source pipe.

#### Scenario: Two lines
- **WHEN** the agent writes two lines to stdout
- **THEN** the frames keep their order

### Requirement: Order across the pipes
Across pipes, the order of output frames SHALL follow observation by the relay.

#### Scenario: Both pipes
- **WHEN** the relay observes a stderr line before a stdout line
- **THEN** the stderr frame has the lower `seq`

### Requirement: Form of an output frame
An output frame SHALL have the form
`{"type":"message","seq":1,"stream":"stdout","data":"{\"id\":1}"}`.

#### Scenario: A stdout line
- **WHEN** the agent writes to stdout
- **THEN** the frame has that form

### Requirement: Stderr frames
Stderr SHALL use `"stream":"stderr"`.

#### Scenario: A line on stderr
- **WHEN** the agent writes to stderr
- **THEN** the frame has the stream `stderr`

### Requirement: Stderr outside agent stdin
Stderr SHALL never enter agent stdin.

#### Scenario: A line on stderr
- **WHEN** the agent writes to stderr
- **THEN** agent stdin does not get it

### Requirement: Journal before delivery
The relay SHALL append every output frame to the journal and synchronize it
before delivery.

#### Scenario: A frame
- **WHEN** the agent writes a line
- **THEN** the journal has it before the socket sends it

### Requirement: Format of the journal
The journal SHALL use the same JSON lines as the socket, plus acknowledgment
records.

#### Scenario: A journal
- **WHEN** a user reads the journal
- **THEN** it has the frames and acknowledgment records

### Requirement: Retention of frames
The relay SHALL retain all frames until explicit stop or manual removal after
completion.

#### Scenario: An acknowledged frame
- **WHEN** a frame is acknowledged
- **THEN** the journal still has it

### Requirement: Collection without a daemon
A disconnected or slow daemon SHALL NOT block journal collection.

#### Scenario: No daemon
- **WHEN** no daemon is connected and the agent writes
- **THEN** the journal takes each line

#### Scenario: A slow daemon
- **WHEN** the daemon does not read
- **THEN** a stop still works

### Requirement: Frames in memory
The relay SHALL buffer frame indexes and payloads in memory for replay.

#### Scenario: A replay
- **WHEN** a client asks for replay
- **THEN** the relay sends the buffered frames

### Requirement: Replay request
A connection SHALL start with `{"type":"replay","after":0}`.

#### Scenario: A new connection
- **WHEN** a client wants frames
- **THEN** it sends the replay request first

### Requirement: Bound of the replay cursor
`after` MUST NOT exceed the relay's durable acknowledgment.

#### Scenario: A cursor too high
- **WHEN** `after` exceeds the acknowledgment
- **THEN** the cursor is invalid

### Requirement: Start of delivery
The relay SHALL start delivery after the durable acknowledgment, even when
`after` is older. Zero is therefore a safe reconnect cursor when the caller
lacks acknowledgment confirmation.

#### Scenario: An old cursor
- **WHEN** a client replays after zero
- **THEN** it gets only the frames after the acknowledgment

### Requirement: Order of delivery
The relay SHALL send all remaining frames in order, then stream new frames.

#### Scenario: A reconnect
- **WHEN** frames wait and new ones arrive
- **THEN** the waiting frames come first, in order

### Requirement: Cumulative acknowledgment
The relay SHALL accept a cumulative `{"type":"ack","seq":N}` only for frames
delivered on this connection.

#### Scenario: An undelivered frame
- **WHEN** a client acknowledges a frame it did not get
- **THEN** the acknowledgment is invalid

### Requirement: Backward acknowledgment
The relay SHALL reject backward acknowledgments.

#### Scenario: A lower number
- **WHEN** a client acknowledges a lower `seq` than before
- **THEN** the relay rejects it

### Requirement: Durable acknowledgment
The relay SHALL synchronize each acknowledgment before it advances the replay
checkpoint.

#### Scenario: An acknowledgment
- **WHEN** a client acknowledges
- **THEN** the checkpoint moves after the journal has it

### Requirement: Disconnect before acknowledgment
A disconnect before acknowledgment MAY give duplicate delivery, but SHALL never
skip a frame.

#### Scenario: A lost connection
- **WHEN** a client disconnects before it acknowledges
- **THEN** the next connection gets the frames again

### Requirement: Drain of the previous connection
A new connection SHALL drain available complete frames from the previous
connection before it takes ownership.

#### Scenario: A new client
- **GIVEN** the previous connection has complete frames available
- **WHEN** a new client connects
- **THEN** the relay takes those frames before the new connection takes
  ownership

### Requirement: Close of the previous handler
After the drain, a new connection SHALL close the previous handler.

#### Scenario: A new client
- **WHEN** a new client connects
- **THEN** the old handler closes

### Requirement: Report of acceptance
A new connection SHALL report acceptance in its greeting.

#### Scenario: A new client
- **WHEN** a new client connects
- **THEN** its greeting reports acceptance

### Requirement: Malformed connection
Malformed frames, invalid cursors, or invalid acknowledgments SHALL close that
connection only.

#### Scenario: A bad acknowledgment
- **WHEN** a client sends an invalid acknowledgment
- **THEN** that connection closes and the agent goes on

### Requirement: Input numbers
The daemon SHALL assign increasing input numbers within one session.

#### Scenario: Two inputs
- **WHEN** the daemon sends two inputs
- **THEN** the second has a higher number

### Requirement: Input to agent stdin
The relay SHALL forward
`{"type":"message","seq":1,"data":"{\"id\":1,\"result\":{}}"}` to agent stdin
with one newline.

#### Scenario: An input
- **WHEN** the daemon sends an input frame
- **THEN** the agent reads its data with one newline

### Requirement: Replay before input
The relay SHALL require replay first.

#### Scenario: Input first
- **WHEN** a client sends input before replay
- **THEN** the relay does not take it

### Requirement: Line breaks in an input
The relay SHALL reject an input with embedded CR or LF characters.

#### Scenario: A newline
- **WHEN** the data has a newline
- **THEN** the input is rejected and `last_input_seq` stays

### Requirement: Duplicate input
The relay SHALL drop input numbers at or below `last_input_seq` without
forwarding them again.

#### Scenario: A resent input
- **WHEN** the daemon sends an accepted number again
- **THEN** the agent does not get it again

### Requirement: Queue capacity of an input
The relay SHALL reserve stdin queue capacity before it accepts a new input.

#### Scenario: A new input
- **WHEN** the relay takes an input
- **THEN** it has queue capacity for it first

### Requirement: Journal of an input
The relay SHALL append `{"type":"input","seq":1}` to the journal and synchronize
it before it queues that input.

#### Scenario: An input
- **WHEN** the relay accepts an input
- **THEN** the journal has its record before the agent gets it

### Requirement: Input records outside replay
Input records SHALL NOT enter output replay or its sequence space.

#### Scenario: A replay
- **WHEN** a client replays after an input
- **THEN** it gets output frames only

### Requirement: Advance of last_input_seq
The relay SHALL advance `last_input_seq` only after successful persistence.

#### Scenario: A failed write
- **WHEN** the input record is not persisted
- **THEN** `last_input_seq` stays

### Requirement: Full or closed stdin queue
A full or closed stdin queue SHALL close the connection.

#### Scenario: A full queue
- **WHEN** the queue is full
- **THEN** the connection closes

### Requirement: Input at a full or closed queue
A full or closed stdin queue SHALL NOT accept the input.

#### Scenario: A full queue
- **WHEN** the queue is full and an input arrives
- **THEN** the input is not accepted

### Requirement: Retry of a rejected input
The next greeting SHALL exclude rejected input, so the daemon can retry it
safely.

#### Scenario: A retry
- **WHEN** an input was rejected
- **THEN** the next greeting does not count it and a retry is accepted

### Requirement: Accepted input through a disconnect
Accepted queued input SHALL survive disconnection and immediate connection
replacement.

#### Scenario: A replacement
- **WHEN** a new connection replaces the old one at once
- **THEN** the accepted input still reaches the agent

### Requirement: Resend after a reconnect
A reconnecting daemon SHALL resend only input numbers above the greeting's
accepted number.

#### Scenario: A reconnect
- **WHEN** the greeting reports an accepted number
- **THEN** the daemon resends only higher numbers

### Requirement: Messages without ACP changes
The relay SHALL forward messages without ACP changes.

#### Scenario: A message
- **WHEN** a message passes the relay
- **THEN** its ACP content is unchanged

### Requirement: Permission requests in the journal
Permission requests SHALL remain journaled like any stdout message.

#### Scenario: A request with no daemon
- **WHEN** the agent asks for a permission while no daemon is connected
- **THEN** the next connection replays the request

### Requirement: Agent stdin after a disconnection
Disconnection SHALL never close agent stdin.

#### Scenario: A lost daemon
- **WHEN** the daemon disconnects
- **THEN** stdin stays open

### Requirement: Permission answer after a disconnection
Disconnection SHALL never supply a permission answer.

#### Scenario: A lost daemon
- **GIVEN** a permission request waits
- **WHEN** the daemon disconnects
- **THEN** no answer is made

### Requirement: Detection of agent exit
The relay SHALL detect agent exit without reaping the agent.

#### Scenario: An exit
- **WHEN** the agent exits
- **THEN** the relay sees it before it reaps it

### Requirement: Kill of the group after exit
The relay SHALL send SIGKILL to the full process group before it reaps, even
when descendants have redirected output.

#### Scenario: Redirected descendants
- **WHEN** the agent exits and a descendant redirected its output
- **THEN** the descendant is killed

### Requirement: Reap after the kill
The relay SHALL reap the direct child after the kill.

#### Scenario: A killed group
- **WHEN** the group is killed
- **THEN** the relay reaps the child

### Requirement: Disarm of the group cleanup
The relay SHALL disarm process group cleanup after it reaps the child.

#### Scenario: A reaped child
- **WHEN** the relay reaped the child
- **THEN** the cleanup of the process group is disarmed

### Requirement: No kill after the reap
The relay SHALL send no kill after that reap, including during terminal
reporting or shutdown.

#### Scenario: A stop after the reap
- **WHEN** the relay stops after it reaped the agent
- **THEN** it sends no kill

### Requirement: Drain of the output pipes
The relay SHALL drain both output pipes.

#### Scenario: Last output
- **WHEN** the agent exits with output in its pipes
- **THEN** the relay takes all of it

### Requirement: Exit frame
The relay SHALL journal `{"type":"exit","seq":N,"code":7,"signal":null}` after
all output.

#### Scenario: An exit
- **WHEN** the agent exits with code 7
- **THEN** the exit frame follows the last output

### Requirement: Signal exit
A signal exit SHALL have `code:null` and the numeric Unix `signal`.

#### Scenario: A killed agent
- **WHEN** a signal ends the agent
- **THEN** `code` is null and `signal` is its number

### Requirement: Stop of agent execution
The relay SHALL stop agent execution immediately.

#### Scenario: An exit
- **WHEN** the agent exits
- **THEN** agent execution stops at once

### Requirement: Exited state
The relay SHALL retain the socket in the `exited` state.

#### Scenario: No daemon
- **WHEN** the agent exits with no daemon connected
- **THEN** the socket stays in the `exited` state

### Requirement: Acknowledgment of the exit frame
The terminal reporter SHALL wait for an acknowledgment of the exit frame, then
exit 0. A later connection therefore receives outstanding output and the exit
status.

#### Scenario: A later connection
- **WHEN** a daemon connects after the agent exit
- **THEN** it gets the outstanding output and the exit frame
- **AND** after its acknowledgment the relay exits 0

### Requirement: Socket after the exit
The relay SHALL remove the socket when it exits.

#### Scenario: After the exit frame
- **WHEN** the relay exits after the exit frame
- **THEN** the socket is gone

### Requirement: Journal after the exit
The relay SHALL retain the completed journal for inspection.

#### Scenario: After the exit frame
- **WHEN** the relay exits after the exit frame
- **THEN** the journal stays

### Requirement: Stop frame
The relay SHALL accept `{"type":"stop"}` with or without replay in every
protocol version.

#### Scenario: Stop without replay
- **WHEN** a client sends stop first
- **THEN** the relay stops

### Requirement: Kill at a stop
If the agent is unreaped, the relay SHALL send SIGKILL to its full process group
first.

#### Scenario: A live agent
- **WHEN** a stop arrives while the agent runs
- **THEN** the full process group is killed

### Requirement: Reap after a stop kill
At a stop, the relay SHALL reap the direct child after the kill.

#### Scenario: A stop
- **WHEN** the group is killed at a stop
- **THEN** the relay reaps the child

### Requirement: Disarm of the cleanup at a stop
At a stop, the relay SHALL disarm process group cleanup after it reaps the
child.

#### Scenario: A stop
- **WHEN** the relay reaped the child at a stop
- **THEN** the cleanup of the process group is disarmed

### Requirement: Stop of a reaped agent
If the relay already reaped the agent, it SHALL send no further kill.

#### Scenario: A stop after the exit
- **WHEN** a stop arrives after the reap
- **THEN** no kill is sent and the descendants stay stopped

### Requirement: Files at a stop
At a stop, the relay SHALL remove the socket and journal.

#### Scenario: A stop
- **WHEN** the relay stops
- **THEN** both files are gone

### Requirement: Exit code of a stop
After a stop removed its files, the relay SHALL exit 0.

#### Scenario: A stop
- **WHEN** the relay stops
- **THEN** it exits 0

### Requirement: Ctrl-C of the relay
Ctrl-C SHALL use the same stop behavior.

#### Scenario: Ctrl-C
- **WHEN** the user presses Ctrl-C
- **THEN** the relay stops as for a stop frame

### Requirement: Interrupt listener before readiness
The relay SHALL register its interrupt listener before readiness.

#### Scenario: An early interrupt
- **WHEN** Ctrl-C comes as soon as the relay is ready
- **THEN** the relay stops

### Requirement: Retention of the interrupt listener
The relay SHALL retain its interrupt listener across transport loop iterations.

#### Scenario: A late interrupt
- **WHEN** Ctrl-C comes after the transport loop ran many times
- **THEN** the relay stops

### Requirement: Status line
The relay SHALL print a status line at startup and once per second on stdout.

#### Scenario: Each second
- **WHEN** the relay runs with no daemon
- **THEN** it prints a status line each second

### Requirement: Fields of the status line
The status line SHALL include session, agent, task, state, last activity time,
agent PID, and `ariadne attach ID`.

#### Scenario: A line
- **WHEN** the user reads it
- **THEN** it has these fields

### Requirement: States of the status line
The states of the status line SHALL be `offline`, `connected`, and `exited`.

#### Scenario: No daemon
- **WHEN** no daemon is connected
- **THEN** the state is `offline`

### Requirement: Activity time
Activity SHALL track agent output and exit using UTC timestamps.

#### Scenario: Output
- **WHEN** the agent writes a line
- **THEN** the last activity time moves

### Requirement: Status without a daemon
The status SHALL require no daemon or terminal escape support.

#### Scenario: A plain pipe
- **WHEN** stdout is a pipe and no daemon runs
- **THEN** the status is printed

### Requirement: Status thread
A thread of its own SHALL write the status.

#### Scenario: A slow reader
- **WHEN** the reader of stdout does not read
- **THEN** the transport goes on, as another thread writes the status

### Requirement: Transport with a full or closed stdout
A full or closed stdout SHALL never stop the transport.

#### Scenario: A closed pipe
- **WHEN** the status pipe is closed
- **THEN** input forwarding and stop still work

#### Scenario: A full pipe
- **WHEN** the status pipe is full
- **THEN** input forwarding and stop still work

### Requirement: Upgrade of the daemon executable
An upgrade replaces the daemon executable. Each running relay SHALL keep its
existing code until its session stops.

#### Scenario: An upgrade
- **WHEN** the executable is replaced
- **THEN** the running relay keeps its code

### Requirement: No restart for a new daemon
The daemon SHALL never restart an agent or relay merely because a new daemon
connects.

#### Scenario: A new daemon
- **WHEN** a new daemon connects to a running relay
- **THEN** neither the relay nor the agent restarts

### Requirement: Older protocol versions
A new daemon MUST support socket protocol versions from older relays that can
still be running.

#### Scenario: An older relay
- **WHEN** a new daemon meets an older relay
- **THEN** it speaks the version of that relay

### Requirement: Protocol version 1
The protocol version SHALL remain 1, because no daemon uses this protocol yet.

#### Scenario: A greeting
- **WHEN** the relay greets
- **THEN** the version is 1

### Requirement: Semantics of version 1
Subsequent executable upgrades SHALL preserve version 1 semantics.

#### Scenario: A reconnect after a replacement
- **WHEN** the executable is replaced and the daemon reconnects
- **THEN** the version 1 behavior holds

### Requirement: Incompatible change
An incompatible change SHALL introduce a new protocol version.

#### Scenario: An incompatible change
- **WHEN** a change breaks version 1
- **THEN** it gets a new version number
