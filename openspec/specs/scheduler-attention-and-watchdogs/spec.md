# Scheduler, attention and watchdogs Specification

## Purpose

The loop that keeps the world matching the plan, and the one clock that decides
an agent has stopped working. A task runs through its saved steps (`workflows`):
what the scheduler wants for a task is the agent of its current step, and for a
task on a fan-out step, its orchestrator.

In scope:

- the reconciliation loop
- what each entity wants by status
- how the scheduler hands an agent a prompt
- the quiet watchdog and its timeline
- attention reasons
- the quiet wait for an approval, and the orchestrator that the daemon gave up
- the sweeps over every session
- what a launch that dies on arrival costs

Out of scope:

- what a resumed agent is told (`prompts-and-simplified-technical-english`)
- how a post is carried (`posts-to-a-session`)
- the ACP runtime that takes a prompt (`acp-runtime`)

Known gaps:

- No test pins that a prompt which the runtime refuses gives its nudge back.
- OpenCode retries limits internally and sends no failed prompt that the daemon
  can classify, so it cannot trigger an automatic switch.
- An automatic-switch notice waits in memory when no orchestrator is live. A
  daemon restart before delivery loses that notice.
- An automatic-retry notice (see "Automatic retry") is claimed before its prompt
  goes out and goes out at most once. A daemon crash between the claim and the
  delivery loses that notice. The retry itself stays scheduled.

## Requirements

### Requirement: Event-driven reconciliation
The scheduler SHALL be an event-driven reconciliation loop, and HTTP handlers
send events after their writes.

#### Scenario: A write
- **WHEN** a handler writes to the store
- **THEN** it sends an event that wakes the scheduler

### Requirement: Periodic full reconcile
A tick every 5 s SHALL reconcile everything, so crashes, missed events and dead
agent processes self-heal.

#### Scenario: A missed event
- **GIVEN** a state that no event told the scheduler about
- **WHEN** the next tick comes
- **THEN** the scheduler reconciles it

### Requirement: Idempotent rules
Every rule of the scheduler SHALL be idempotent: read the state, compare it with
what is wanted, and act. A pass that arrives late does what the state says now,
never a replay of what it missed.

#### Scenario: A late pass
- **WHEN** a pass runs late after several changes
- **THEN** it acts on the current state only

### Requirement: Resume of an orchestrator
An orchestrator whose agent went away SHALL be resumed in its own row, on the
conversation that it left behind.

#### Scenario: An agent that went away
- **GIVEN** an orchestrator with a conversation whose last launch was heard from
- **WHEN** its agent goes away
- **THEN** the daemon resumes it in the same row, with no new row beside it

### Requirement: No second process for a live relay
A live relay SHALL reconnect (see "Reconnect before the scheduler starts")
instead of starting another process.

#### Scenario: A live relay at startup
- **WHEN** the daemon starts and an orchestrator's relay is live
- **THEN** it reconnects to the relay and starts no process

### Requirement: Fresh orchestrator
A fresh orchestrator SHALL be spawned only where there is no conversation to
resume, or where the last launch died on arrival (see "Death on arrival").

#### Scenario: No conversation
- **WHEN** the orchestrator has no conversation to resume
- **THEN** the daemon spawns a fresh one

### Requirement: Conversation of a seat
For every seat, a conversation SHALL be the internal id of a session whose agent
is still up or that a prompt went out on.

#### Scenario: A session with a prompt
- **WHEN** a prompt went out on a session
- **THEN** its internal id counts as a conversation

### Requirement: Resume past a launch with no prompt
A launch that died before its first prompt named a conversation that the agent
never saved, so a resume SHALL pass over it to the older session of the seat
that holds the work.

#### Scenario: A newer launch with no prompt
- **GIVEN** a newer launch that never had a prompt
- **WHEN** the daemon resumes the seat
- **THEN** it reopens the session that holds the work

### Requirement: Orchestrator of decisions
The orchestrator SHALL be the agent that the daemon tells when a subtask needs a
decision: a subtask that failed or went quiet. The daemon tells it nothing when
each subtask ended (`workflows`, "End of a fan-out step").

#### Scenario: A failed task
- **GIVEN** a live idle orchestrator
- **WHEN** a subtask fails
- **THEN** the daemon wakes the orchestrator

#### Scenario: Nothing left running
- **GIVEN** a live idle orchestrator
- **WHEN** all subtasks of its task have landed
- **THEN** the daemon moves the task to its next step, and sends the
  orchestrator no prompt

### Requirement: Once for each situation
The orchestrator SHALL be told once per situation.

#### Scenario: One failure
- **GIVEN** a live idle orchestrator
- **WHEN** a task fails
- **THEN** the orchestrator is woken one time, also by the pass that its own
  answering turn's stop wakes

#### Scenario: A failed hand-off
- **GIVEN** a hand-off that failed
- **WHEN** a later pass can reach the same agent
- **THEN** the situation is told then and is not lost

### Requirement: Running work
The orchestrator SHALL NOT be woken for running work, which is what it
delegated.

#### Scenario: Tasks that run
- **WHEN** the subtasks of a task are running
- **THEN** the daemon leaves the orchestrator alone

### Requirement: Held message
The daemon SHALL hold the message back while no live orchestrator is idle, and
while the orchestrator was already told the same situation.

#### Scenario: A busy orchestrator
- **WHEN** a situation comes while the orchestrator is busy
- **THEN** the daemon holds the message back

### Requirement: Log of a held situation
Each time the daemon holds back a situation, it SHALL log the reason, one line
for each reason and situation and not one line on each pass.

#### Scenario: Many passes
- **WHEN** many passes find one held situation
- **THEN** its reason is logged one time

#### Scenario: A reason that returns
- **WHEN** a reason that was logged for the current situation returns
- **THEN** it is not logged again

### Requirement: Agent of the current column
A task SHALL want the agent of its current column from `ready` to `finished`,
briefed on entry to the column and resumed where it went away, and the cleanup
that its ending owes (`goal-and-task-lifecycle`, `workflows`).

#### Scenario: A task under way
- **GIVEN** a host that is not held
- **WHEN** a task is `in_progress`
- **THEN** the daemon keeps the current column's agent up

### Requirement: Idle columns
The agents of the other columns SHALL be left idle until their column is
current: nothing is wanted of them, so nothing is sent to them and no clock
watches them.

#### Scenario: A quiet agent of another column
- **WHEN** only the current column runs
- **THEN** the daemon sends nothing to the other agents
- **AND** no quiet clock watches them

### Requirement: Agents until the task is over
Every agent of a task SHALL stay up until the task is over.

#### Scenario: A move to the next column
- **WHEN** a task moves on
- **THEN** the agent of the column that it left stays up until the task ends

### Requirement: Agent of a column that the task left
The agent of a column that the task has left SHALL sit idle and not be killed,
since the current column's agent may still post to it (`posts-to-a-session`).

#### Scenario: A post to the left column
- **WHEN** the current column's agent posts to the column that the task left
- **THEN** that agent is there to take it

### Requirement: Delivery of a prompt
Everything that the scheduler says to an agent, a nudge, a step briefing or the
attention prompt of an orchestrator, SHALL be handed to the session's ACP agent
as a `session/prompt` (`acp-runtime`).

#### Scenario: A nudge
- **WHEN** the scheduler nudges an idle agent
- **THEN** the nudge arrives at the agent as a `session/prompt`

### Requirement: Time of a delivery
The runtime SHALL send a prompt at once to an agent between turns and queue it
behind a running turn.

#### Scenario: A busy agent
- **WHEN** a prompt comes while a turn runs
- **THEN** it is queued behind the turn

### Requirement: Delivery mark of a step entry
A step entry SHALL be handed the same way: the transition that moved the task
owns its delivery mark, and the runtime claims it right before the prompt is
written (`workflows`). The entry into a parallel step has one mark for each
member, and the delivery to each member claims its own (`workflows`, "Delivery
mark of an entry").

#### Scenario: A step entry
- **WHEN** a task enters a column
- **THEN** the entry is delivered once, by its mark

#### Scenario: A parallel step
- **GIVEN** a parallel step with the members `review-code` and `review-security`
- **WHEN** a task enters it, and the hand-off to `review-security` fails one
  time
- **THEN** `review-code` gets its briefing once
- **AND** `review-security` gets its briefing once, at the next pass

### Requirement: Wording of a nudge
The wording of a nudge SHALL be that of the template of a nudge alone
(`prompts-and-simplified-technical-english`, "Quiet nudge of a column agent",
"Resume of the orchestrator"): a turn that a nudge buys for narration is a turn
the task did not need.

#### Scenario: The nudge text
- **WHEN** a reader checks the quiet nudge
- **THEN** it says what the template says and nothing else

### Requirement: Pass and deliveries
A pass SHALL never wait on a delivery: the runtime queues each prompt, so a pass
with several agents to nudge hands them all their prompt at once.

#### Scenario: Three agents to nudge
- **WHEN** one pass nudges three agents
- **THEN** all three get their prompt without a wait for one another

### Requirement: Refused prompt
A prompt that the runtime refuses, because no agent runs for the session, SHALL
give back the nudge that it was spent on, so the next pass sends it again.

#### Scenario: No agent for the session
- **WHEN** the runtime refuses a nudge
- **THEN** the next pass sends it again

### Requirement: One quiet clock
One clock SHALL govern a quiet agent: how long since the session was heard from
at all.

#### Scenario: A report of the agent
- **WHEN** an agent reports
- **THEN** its quiet clock starts again

### Requirement: Nudge threshold
On the quiet clock, a nudge SHALL come at 180 s.

#### Scenario: A silent idle agent
- **GIVEN** the current column's agent of a task with active work, that waits on
  nobody
- **WHEN** an idle agent is silent for 180 s
- **THEN** the daemon nudges it

### Requirement: User flag threshold
On the quiet clock, the user SHALL be flagged at 600 s. The threshold clears 600
s because it is spent whatever the agent is doing, and the agent in a merge
column waits on a suite that runs for minutes.

#### Scenario: A stalled column agent
- **GIVEN** the current column's agent of a task with active work, that waits on
  nobody
- **WHEN** an idle column agent is silent past 600 s
- **THEN** attention is raised on its session and its task

### Requirement: Relaunch threshold
On the quiet clock, the agent SHALL be killed and put back on its feet at 1800
s.

#### Scenario: A silent agent
- **GIVEN** the current column's agent of a task with active work, that waits on
  nobody
- **WHEN** an agent reports nothing
- **THEN** it is flagged and then relaunched

#### Scenario: A talking agent
- **GIVEN** the current column's agent of a task with active work, that waits on
  nobody
- **WHEN** an agent keeps reporting
- **THEN** it is left alone

### Requirement: Order of the thresholds
The build SHALL fail if the three thresholds of the quiet clock fall out of
order.

#### Scenario: A wrong order
- **WHEN** a threshold is set past the next one
- **THEN** the build fails

### Requirement: Nudge only when idle
Only an idle agent SHALL be nudged. An agent inside a turn is left to the
thresholds behind the nudge, since a nudge would only queue behind the turn.

#### Scenario: Mid-turn
- **GIVEN** the current column's agent of a task with active work, that waits on
  nobody
- **WHEN** an agent is inside a turn past the nudge threshold
- **THEN** it is not nudged

### Requirement: Turn in flight
The row reads `running` from the agent's `session_start` on, so the runtime that
drives the agent SHALL say whether a turn is in flight.

#### Scenario: A running row
- **GIVEN** an agent whose row reads `running`
- **WHEN** the scheduler looks whether to nudge it
- **THEN** the runtime says whether a turn is in flight

### Requirement: Agent that was never prompted
An agent that came up and was never prompted SHALL count as between turns, and
be nudged like any idle agent.

#### Scenario: An agent that was never prompted
- **GIVEN** an agent that is up and was never prompted
- **WHEN** the nudge threshold passes
- **THEN** it is between turns and is nudged like any idle agent

### Requirement: Once for a quiet situation
An agent SHALL be nudged once for the situation that it went quiet in, not once
per pass.

#### Scenario: Many passes
- **GIVEN** the current column's agent of a task with active work, that waits on
  nobody
- **WHEN** many passes find one quiet agent
- **THEN** it gets one nudge

### Requirement: New situation
A new task status or a new column entry SHALL be a new situation for the nudge.

#### Scenario: A new column
- **GIVEN** an agent that was nudged
- **WHEN** the task enters a new column
- **THEN** the new situation can be nudged again

### Requirement: Briefing before the quiet clock
The briefing of a column entry SHALL be delivered before the quiet clock watches
the entry.

#### Scenario: A new entry
- **WHEN** a task enters a column
- **THEN** the briefing goes out before the clock watches the agent

### Requirement: Relaunched agent of a row
The agent that comes back from a relaunch SHALL be the one that the row belongs
to from then on: the exit that the killed one still has to report changes
nothing (`sessions-terminals-and-logs`, `http-api-event-stream-and-usage`).

#### Scenario: A late exit report
- **WHEN** the killed agent reports its exit after the relaunch
- **THEN** the row does not change

### Requirement: Budget of relaunches
Relaunches of one session SHALL be bounded by the spawn-retry budget of 3.

#### Scenario: A fourth relaunch
- **GIVEN** the current column's agent of a task with active work, that waits on
  nobody
- **WHEN** an agent wedges again after three relaunches
- **THEN** no further relaunch comes

### Requirement: Task whose agent wedges
A task whose agent wedges again after every relaunch SHALL fail, with the reason
"its agent reported nothing after every relaunch".

#### Scenario: Every relaunch silent
- **GIVEN** the current column's agent of a task with active work, that waits on
  nobody
- **WHEN** the agent is silent after every relaunch
- **THEN** the task fails with that reason

### Requirement: Relaunches after the failure
The failure of a wedged agent SHALL give the relaunches back, so a retry of the
task starts with the whole budget.

#### Scenario: A retry of the task
- **GIVEN** a task that failed for a wedged agent
- **WHEN** it is retried
- **THEN** the same session is resumed with its relaunches back
- **AND** its next silence is relaunched, not failed

### Requirement: Meaning of attention
Attention on a session SHALL mean that a human must act, and it is raised only
while the work that the session was started for is still its own to do.

#### Scenario: Work that moved on
- **WHEN** the work of a blocked session moves on
- **THEN** the sweep lets go of it

### Requirement: Session that waits on a person
A session that waits on a person SHALL never be nudged and never relaunched: the
quiet is the point. An agent between turns with a pending question is one (see
"No shelter from a request").

#### Scenario: A waiting session
- **WHEN** a session waits on a person past every threshold
- **THEN** it is not nudged and not relaunched

### Requirement: Flag for the user on a wedged agent
A flag raised for the user (`waiting_user`) SHALL NOT count as an agent that
waits on one: a wedged agent that carries it is still relaunched.

#### Scenario: A wedged flagged agent
- **WHEN** an agent with `waiting_user` wedges
- **THEN** it is relaunched

#### Scenario: A ready request at a restart
- **GIVEN** the agent of a `pr` column whose open request reads ready
- **WHEN** it is restarted
- **THEN** no `waiting_user` is raised of its own
- **AND** the pull-request attention producer makes that call, read fresh from
  the forge (`needs-attention`)

### Requirement: Flag kept through a relaunch
A wedged agent that carries `waiting_user` SHALL keep the flag.

#### Scenario: After the relaunch
- **WHEN** a flagged agent is relaunched
- **THEN** it still has the flag

### Requirement: Agent that reported an error
An agent that reported an error SHALL be left alone rather than nudged over it.

#### Scenario: An error
- **WHEN** an agent reported an error and is quiet
- **THEN** it is not nudged

### Requirement: Reconnect before the scheduler starts
Before it starts the scheduler, the daemon SHALL reconnect each stored live
relay session.

#### Scenario: A restart
- **WHEN** the daemon starts with stored live relay sessions
- **THEN** it reconnects them before the first liveness sweep

### Requirement: Place of a reconnect
A reconnect SHALL use the stored place (`acp-runtime`, "Stored place on a
reconnect"), without running the selection again.

#### Scenario: A changed forced setting
- **WHEN** the forced setting changed while the daemon was down
- **THEN** the live agent is not replaced

### Requirement: Liveness sweep after the reconnects
The liveness sweep SHALL then ask the ACP runtime whether the agent of each live
session runs.

#### Scenario: After the reconnects
- **WHEN** the reconnects are done
- **THEN** the sweep asks the runtime about each live session

### Requirement: Reconnected session
A reconnected session SHALL stay live with its existing launch and conversation.

#### Scenario: A reconnect
- **WHEN** a session reconnects
- **THEN** it keeps its launch and its conversation

### Requirement: Status of a reconnected session
A reconnected session SHALL keep its status: a replayed effect moves no session
status (`acp-runtime`, "Replayed effect on the session").

```
An orchestrator that was idle before the restart is idle after it, and it hears
the next situation of its subtasks (see "Orchestrator of decisions").
```

#### Scenario: An idle orchestrator over a restart
- **GIVEN** an idle orchestrator in a relay
- **WHEN** the daemon restarts and a subtask then fails
- **THEN** the orchestrator stays idle until then, and it hears of that failure

#### Scenario: A replayed effect
- **WHEN** the daemon replays a relay effect
- **THEN** the session status does not move again

#### Scenario: A relay event
- **WHEN** the daemon takes a relay event
- **THEN** it marks the event applied once every update that it moves is written

#### Scenario: A replay of an event not marked applied
- **WHEN** the daemon replays an event that it had not marked applied
- **THEN** it writes every update of the event
- **AND** the activity clock does not move

#### Scenario: A stop left half applied
- **WHEN** the daemon replays a stop that it had not marked applied
- **THEN** the row moves to idle, with its usage, whatever follows it

#### Scenario: A usage write behind the stored one
- **GIVEN** a usage source that holds a write with a later durable position
- **WHEN** a write of the same source with an earlier position arrives
- **THEN** it is dropped, so a replay never replaces a newer write
- **AND** a position does not depend on the deletion of events or on the wall
  clock

#### Scenario: An applied event
- **WHEN** the daemon replays an applied event
- **THEN** it writes nothing and the activity clock does not move

### Requirement: Session whose agent is gone
A session whose agent is gone SHALL be retired.

#### Scenario: A dead agent
- **WHEN** the sweep finds an agent that is gone
- **THEN** the agent is reaped and its session is retired

### Requirement: Failed reconnect
One failed reconnect SHALL NOT stop the reconnects and the sweep (`acp-runtime`,
"Other sessions after a failed reconnect").

#### Scenario: A stale relay socket
- **WHEN** one relay socket is stale
- **THEN** startup, the other reconnects and the liveness sweep go on

#### Scenario: No tmux server
- **WHEN** a stale socket has no tmux server
- **THEN** the session still reaches the liveness sweep

### Requirement: Grace of a starting session
A session that is still `starting` SHALL be left alone for 30 s, since its row
exists before its agent does.

#### Scenario: A new session
- **WHEN** a session has been starting for less than 30 s
- **THEN** the sweep leaves it

### Requirement: Start that is not coming
A start older than 30 s is a launch that is not coming, and it SHALL be swept.

#### Scenario: An old start
- **WHEN** a session is `starting` past the grace window
- **THEN** it is swept

### Requirement: Agent that vanished
An agent that vanished while its work is still active SHALL be flagged
`disconnected`.

#### Scenario: Active work
- **WHEN** the agent of active work vanishes
- **THEN** its session is flagged `disconnected`

### Requirement: Vanished agent that nobody waits on
A vanished agent that nobody is waiting on SHALL be retired and not raised.

#### Scenario: No waiting work
- **WHEN** an agent that nobody waits on vanishes
- **THEN** it is retired with no attention

### Requirement: Resume of a column agent
The current column's agent of an active task with no live session SHALL be
resumed. For a column with `session:`, that is the agent of the column that it
names (`workflows`, "Dead shared session").

#### Scenario: No live session
- **GIVEN** an active task whose current agent has no live session, after a
  launch that did not die on arrival
- **WHEN** the scheduler reconciles
- **THEN** it resumes that agent

### Requirement: Fresh column agent after a death on arrival
Where the last launch of the column agent died on arrival (see "Death on
arrival"), a fresh agent SHALL be spawned instead, briefed on the task and the
column and then told what the resume would have said: an agent that would not
reopen a conversation will not reopen it the next time either.

#### Scenario: A dead-on-arrival resume
- **WHEN** the last launch ended before the agent was heard from
- **THEN** the daemon spawns a fresh agent with the briefing and the resume
  message

### Requirement: Column agent that cannot start
When even a fresh column agent cannot start, its session SHALL be flagged
`disconnected`.

#### Scenario: A spawn that fails
- **WHEN** the fresh agent does not start
- **THEN** the session is flagged `disconnected`

### Requirement: Answer that clears attention
Attention SHALL be cleared by the thing that answers it: a resume of the
session, input on its console (`sessions-terminals-and-logs`), or the work
moving on.

#### Scenario: A resumed session
- **GIVEN** a session with attention other than `waiting_user`
- **WHEN** the daemon resumes it
- **THEN** the attention is cleared

### Requirement: Superseded session
A superseded session SHALL drop its attention when its replacement starts.

#### Scenario: A replacement
- **WHEN** the replacement of a session starts
- **THEN** the old session has no attention

### Requirement: Prompt flag and its session
A prompt flag SHALL never outlive the session that it was raised on.

#### Scenario: An ended session
- **WHEN** a session with a prompt flag ends
- **THEN** the flag goes

### Requirement: Stale prompt flag at startup
A stale prompt flag from before the daemon started SHALL be swept up on the
first pass.

#### Scenario: An old flag
- **GIVEN** a flag from before the daemon started
- **WHEN** the first pass runs
- **THEN** the flag is gone

### Requirement: Task that could never start
A task that could never be started SHALL fail with the reason on it after the
spawn-retry budget.

#### Scenario: Every start fails
- **WHEN** a task's agent never starts
- **THEN** the task fails and carries the reason

### Requirement: Orchestrator that can never start
An orchestrator that can never be started SHALL give up with exactly one alarm
(see "Given-up orchestrator of a waiting task").

#### Scenario: Every start fails
- **WHEN** an orchestrator never starts
- **THEN** there is one alarm and no further start

### Requirement: Alarm taken down
When the alarm of a given-up orchestrator is taken down, the count SHALL start
again.

#### Scenario: A cleared alarm
- **WHEN** the user takes the alarm down
- **THEN** the daemon counts the attempts from the start

### Requirement: Budget for the agent
The budget SHALL be spent on the agent, never on the store: a reconciliation
that fails because the database would not answer is waited out for the next
tick, since it says nothing about whether an agent can be started.

```
Under load the write pool hands out a timeout rather than a connection, and every
task's reconciliation fails together. Counted as spawn attempts, that fails a
task whose agent was never asked for.
```

#### Scenario: A database timeout
- **WHEN** a reconciliation fails on a timeout of the database
- **THEN** it spends no attempt

#### Scenario: A failed read in a shortage
- **GIVEN** a shortage of open files
- **WHEN** a read of the store fails
- **THEN** the failed read spends no attempt, since no agent was asked for

### Requirement: Death on arrival
A launch that works and an agent that runs are not the same thing. A launch that
ends before its agent was ever heard from died on arrival, and it SHALL spend an
attempt like a launch that never came up.

#### Scenario: A silent death
- **WHEN** a launch ends before the agent reports anything
- **THEN** one attempt is spent

### Requirement: End report of the runtime
The runtime's own report of the agent's end (`session_end`, `session.error`) is
not word from the agent, so it SHALL NOT stamp the session's activity. Otherwise
a death on arrival would read as an agent that spoke.

#### Scenario: A death report
- **WHEN** the runtime reports the end of a silent launch
- **THEN** the session's activity is not stamped
- **AND** the launch is still a death on arrival

### Requirement: Stored progress and stored end
The stored progress of a running call, and the end that the daemon stores for a
call that a turn left open (`acp-runtime`, "No activity stamp from progress or
abandonment"), SHALL NOT stamp the activity either, so a call that reports only
progress stalls as soon as before.

#### Scenario: Progress alone
- **WHEN** a call reports only progress
- **THEN** the quiet clock does not start again

### Requirement: Attempts given back
The attempts SHALL be given back when an agent reports, not when a launch
returns, and once per launch that reported.

#### Scenario: A launch that reports
- **WHEN** an agent of a new launch reports
- **THEN** the attempts are given back once

### Requirement: Shared budget of a task
The agents of a task SHALL share one budget, so an agent that keeps reporting,
or one that reported before it went away, does not give back what another agent
of the task keeps failing.

#### Scenario: One agent fails while another reports
- **WHEN** one column agent reports while another keeps dying
- **THEN** the reports do not give back the failed attempts

### Requirement: Orchestrator that dies on arrival
A task whose orchestrator dies on arrival every time SHALL be left with one
alarm and nothing started again.

#### Scenario: A dying orchestrator
- **WHEN** the orchestrator dies the moment that it starts, every time
- **THEN** there is one alarm and no further start
- **AND** one alarm stays also where a sweep had raised its own for a late death

### Requirement: Column agent that dies on arrival
A task whose column agent dies on arrival every time SHALL fail, saying that its
agent stopped as soon as it started.

#### Scenario: A dying column agent
- **GIVEN** neither a tick nor a window end is in reach
- **WHEN** a task's agent dies the moment that it starts, every time
- **THEN** the task fails with that reason
- **AND** each death after the first is noticed by its end wake alone

#### Scenario: An agent heard from once
- **WHEN** a column agent that was heard from once cannot be started again
- **THEN** the task fails rather than be tried for ever

### Requirement: One alarm however deaths were noticed
The one alarm SHALL stand however the deaths were noticed.

```
Each of those rows is a dead agent, so the liveness sweep raises `disconnected`
on any it reaches before the runtime's own retirement, which is this same trouble
seen a moment earlier rather than news of its own.
```

#### Scenario: A lagging retirement
- **WHEN** a sweep raises `disconnected` before the runtime retires the row
- **THEN** the task still has one alarm

### Requirement: Rows of a held-off pass
Every pass that finds the daemon holding off SHALL leave one row that carries
the alarm and take the rest down: a row that never launched, and a row that came
up and died without a word (see "Death on arrival"). The count that cleared the
others is never spent again after the give-up.

#### Scenario: Several dead rows
- **WHEN** a pass finds the daemon holding off with several rows that never
  launched or died without a word
- **THEN** one row keeps the alarm and the others lose theirs

### Requirement: Alarm of a heard session
A session that was heard from and then lost its agent SHALL keep an alarm of its
own.

#### Scenario: A heard session
- **WHEN** a session that reported loses its agent during a give-up
- **THEN** it keeps its alarm

### Requirement: Situation counted as told
A situation SHALL be counted as told only once the prompt has actually gone out.

```
The orchestrator's runtime entry can be gone in the moment between the liveness
check and the hand-off. A situation counted as told at the attempt regardless
would never be said again.
```

#### Scenario: A refused hand-off
- **WHEN** the hand-off of a situation fails
- **THEN** the next pass that can hear it tells it

### Requirement: Folding of session wakes
The wakes that the events of an agent send SHALL be folded per session over a
window of 250 ms, since an agent reports far more often than its task changes.

#### Scenario: A burst
- **WHEN** 100 events of one session come in one burst
- **THEN** they cost 2 reconciles rather than 100
- **AND** a longer burst costs no more

#### Scenario: Two sessions
- **WHEN** one session sends a burst
- **THEN** the first wake of another session is not delayed

### Requirement: First wake of a burst
The first wake of a burst SHALL be reconciled where it lands, so nothing that a
user waits for waits for a window.

#### Scenario: One event
- **WHEN** one event comes on its own
- **THEN** it is reconciled at once

#### Scenario: After a burst has settled
- **WHEN** a turn ends after the burst before it settled
- **THEN** it is reconciled at once

### Requirement: Wakes inside a window
The wakes inside a window SHALL cost one more reconcile, at the end of it, so no
wake is lost: the last one of a burst is what that reconcile is for.

#### Scenario: The last wake
- **WHEN** a burst ends inside a window
- **THEN** its last wake is reconciled when the window ends

#### Scenario: A session that keeps reporting
- **WHEN** a session reports without pause
- **THEN** it is reconciled every window

#### Scenario: A flush
- **WHEN** a wake is still folded into an open window at a flush
- **THEN** the flush takes it

### Requirement: Start of a window
A window SHALL run from the end of a pass, not from the wake that asked for it.

```
A pass is at its slowest under the load that this folding is for, and a window
measured from the wake is already over when a slow pass returns: the wakes that
queued behind it would each run a pass of their own.
```

#### Scenario: A slow pass
- **WHEN** a burst waits behind a pass slower than a window
- **THEN** the burst still costs 2 reconciles

### Requirement: Batches of the event channel
The loop SHALL take its channel in batches: one event, then whatever the channel
already holds, and no more.

```
Taken one event per turn, a window could end while the rest of a burst still sat
in the channel, on a loop held off the CPU for longer than the window, and the
wakes behind it would cost a pass of their own.
```

#### Scenario: A queued burst
- **WHEN** events queue while a slow pass runs
- **THEN** the loop takes them in one batch

### Requirement: Settling of ended windows
The windows that have ended SHALL be settled after each batch, which is bounded
by what was queued when it began, so a stream of wakes that never pauses still
lets every window end and the full reconcile tick come round between batches.

#### Scenario: An endless stream
- **WHEN** wakes never let the channel empty
- **THEN** each window still ends

### Requirement: Descriptor limit in the failure reason
A task launch that fails because the daemon reached its open-file limit SHALL
name that limit in the task's failure reason.

#### Scenario: The limit at a launch
- **WHEN** a launch fails at the open-file limit
- **THEN** the failure reason names the limit

### Requirement: Spacing after a descriptor shortage
Attempts after that error SHALL be at least 30 seconds apart, so adjacent wakes
cannot spend the whole retry budget before another task can release descriptors.

#### Scenario: Adjacent wakes
- **WHEN** wakes come right after a shortage
- **THEN** they buy no further attempt, whether or not the first one left a
  session row

### Requirement: Question to the machine
A shortage SHALL be asked of the machine rather than read off the error: a
failed pass asks the operating system for one descriptor.

```
Only the spawn says "too many open files": the store answers "unable to open
database file", and a file that the adapter could not write says neither.
```

#### Scenario: A failed pass
- **WHEN** a pass fails
- **THEN** the daemon asks the operating system for one descriptor

### Requirement: Failure that met the shortage
A failure that met the shortage SHALL carry the 30-second wait and the limit as
its reason, whichever layer reported it.

#### Scenario: A store error in a shortage
- **WHEN** the store fails during a shortage
- **THEN** the failure has the wait and the limit as its reason

### Requirement: Switch of an exhausted session
A pass SHALL switch an ended exhausted session when its work remains active and
`auto_switch` is enabled.

#### Scenario: An exhausted session
- **GIVEN** an ended exhausted session with active work, `auto_switch` on, a
  candidate model and budget left
- **WHEN** a pass runs
- **THEN** the session is switched

#### Scenario: A limit in a successful answer
- **GIVEN** `auto_switch` on, a candidate model and budget left
- **WHEN** a prompt response succeeds with limit metadata
- **THEN** it also triggers a switch

### Requirement: Candidates of a switch
The candidates of a switch SHALL be enabled catalog models, without the
exhausted model and every model already left in the switch chain.

#### Scenario: A second switch
- **GIVEN** a chain that left one model
- **WHEN** the next model is exhausted
- **THEN** no earlier model of the chain is chosen

### Requirement: Order of the candidates
The candidate order SHALL be another agent at the same rank, the same agent at
that rank, then those steps one rank above, then one rank below. Catalog order
breaks ties.

#### Scenario: A Codex exhaustion
- **WHEN** a model of one agent is exhausted
- **THEN** the switch prefers another agent at the same rank
- **AND** then the same agent at that rank, then the rank above, then the rank
  below

### Requirement: Ladder of the ranks
The ladder SHALL be `fast`, `balanced`, `frontier`. `local` is never selected.
`flagship` is above `frontier`, and no switch goes up into it: a `flagship`
model steps down to `frontier`, and a `frontier` model to `balanced`.

#### Scenario: A flagship model
- **WHEN** a `flagship` model is exhausted
- **THEN** it can step down to `frontier`

#### Scenario: No switch up to flagship
- **WHEN** a `frontier` model is exhausted
- **THEN** no switch goes up to `flagship`

### Requirement: Disabled automatic switching
Disabled automatic switching SHALL leave the session flagged `exhausted`.

#### Scenario: Switching off
- **WHEN** a session is exhausted with `auto_switch` off
- **THEN** it stays flagged and the task stays in progress

### Requirement: No model left to switch to
With automatic switching enabled, an unranked model, no candidate, or a spent
spawn-retry budget SHALL instead fail the task of a column agent's session, with
the reason "its session ran out of its model limit and no model is left to
switch to".

#### Scenario: No candidate
- **GIVEN** `auto_switch` is on
- **WHEN** a column agent's session is exhausted with no candidate
- **THEN** the task fails with that reason

### Requirement: Effort of an automatic switch
An automatic switch SHALL use the target agent's default effort.

#### Scenario: A switch
- **WHEN** the daemon switches a session
- **THEN** the new pin has no carried effort

### Requirement: Reason of an automatic switch
An automatic switch SHALL record `exhausted` as its reason.

#### Scenario: A switch
- **WHEN** the daemon switches a session
- **THEN** the recorded reason is `exhausted`

### Requirement: Notice of an automatic switch
An automatic switch SHALL tell the task's orchestrator once and name both
models.

#### Scenario: A switch
- **WHEN** a session is switched
- **THEN** the orchestrator gets one notice with both models
- **AND** the attention of the session is cleared, and the chain stops at the
  budget

### Requirement: Idle review session
A review session (`reviewing-a-request`) idle between turns is waiting on the
forge, as the orchestrator of a waiting task waits on its subtasks (see "Agent
of a passed fan-out step"): it SHALL never be nudged, never flagged stalled and
never relaunched for sitting idle.

#### Scenario: A long idle review
- **WHEN** an idle review session passes the nudge threshold
- **THEN** it is not nudged and not relaunched

### Requirement: Stuck review turn
A turn of a review session that never ends SHALL still be flagged and
relaunched, and the relaunch briefs it on its request again.

#### Scenario: A wedged review turn
- **WHEN** a review turn passes the relaunch threshold
- **THEN** the session is relaunched and briefed on its request

### Requirement: Idle agent of an open request
The idle agent of a `pr` column whose request is open SHALL never be nudged,
never flagged stalled and never relaunched for sitting idle: it keeps that
request until a human merges it (`workflows`).

#### Scenario: An idle keeping agent
- **WHEN** the `pr` agent is idle with its request open
- **THEN** it is never nudged, flagged stalled or relaunched

### Requirement: News of a request
The news of a request SHALL be handed as any other prompt is (see "Once for each
situation" and "Time of a delivery"): once, and queued behind a running turn.

#### Scenario: News during a turn
- **WHEN** news comes while the agent is in a turn
- **THEN** it is queued once

### Requirement: End wake of an agent
An agent that ends by itself SHALL wake the scheduler once more, after the
runtime has let it go.

```
The wakes that its last events send can each be answered by a pass that still
finds the agent registered and leaves the seat alone.
```

#### Scenario: An agent that ends
- **WHEN** an agent ends by itself
- **THEN** one more wake comes after the runtime let it go

### Requirement: Launch of an end wake
The end wake SHALL name its launch, so an old event cannot retire a session that
a new launch already resumed.

#### Scenario: An old end event
- **GIVEN** a successor launch is live
- **WHEN** the end event of the old launch comes
- **THEN** the successor stays running

### Requirement: End wake outside the window
The end wake SHALL be reconciled at once, outside the session's window (see
"Folding of session wakes"), so its session is retired and the seat is filled,
or the death counted, without a tick or a window end.

#### Scenario: No tick in reach
- **WHEN** neither a tick nor a window end is near
- **THEN** the ended session is still retired

### Requirement: No end wake after a kill
An agent that a kill or a relaunch took down SHALL send no end wake: the daemon
did that itself.

#### Scenario: A relaunch
- **WHEN** the daemon relaunches an agent
- **THEN** the old agent sends no end wake

### Requirement: No shelter from a request
No pending `wait_for_user` request SHALL shelter an agent from the quiet clock:
Ariadne holds none (`needs-attention`, "No request of the user"). The rule of
"Agent that waits on a question" answers for an agent that waits on its own open
question.

#### Scenario: No request shelter
- **WHEN** an agent with no open question stays silent
- **THEN** the quiet clock measures it

### Requirement: No shelter from a message
No message to the orchestrator SHALL shelter an agent from the quiet clock:
Ariadne stores none (`posts-to-a-session`). An agent that waits for an answer is
measured by the quiet clock alone.

#### Scenario: An agent that posted
- **WHEN** an agent posted to the orchestrator and waits
- **THEN** the quiet clock measures it

### Requirement: Agent that waits on a question
An agent that waits on its own open question (`acp-runtime`, "Held question")
waits on a person, inside its turn or not. It SHALL never be nudged, never
flagged stalled and never relaunched.

#### Scenario: A long silence on a question
- **WHEN** an agent with an open question is silent for long
- **THEN** it is not nudged, flagged or relaunched

### Requirement: Question asked of the runtime
The watchdog SHALL ask the runtime about an open question, since the question
sets no attention reason.

#### Scenario: An open question
- **WHEN** the watchdog looks at a silent agent
- **THEN** it asks the runtime for an open question

### Requirement: Clock after the question
Once the question closes, the quiet clock SHALL apply again.

#### Scenario: A closed question
- **WHEN** the question closes and the agent stays silent
- **THEN** the quiet clock measures it again

### Requirement: No new task on a held host
While the host's `pressure.level` is `hold` (`hosts`, "Host limits section",
"Levels of HostPressureDto", "Held flag of a host"), the scheduler SHALL start
no new task on the host: a `ready` task stays `ready`.

#### Scenario: A held host
- **WHEN** the host is at `hold`
- **THEN** a `ready` task on that host does not start until the hold lifts

### Requirement: No next column on a held host
While the host is held, the scheduler SHALL start no next column of a task under
way either: a column whose agent is not up, or whose agent has not had its
briefing, waits.

#### Scenario: A hold between columns
- **WHEN** a task completes a column during a hold
- **THEN** the next column waits

### Requirement: No operation session on a held host
While the host is held, a review or babysit operation (`reviewing-a-request`,
`babysitting-a-request-by-hand`) SHALL start no session, and restart none for a
new pin, skills or task.

#### Scenario: An operation on a held host
- **WHEN** a review or babysit operation is due during a hold
- **THEN** no keeper and no reviewer starts until the hold lifts

### Requirement: Agent at work during a hold
An agent already at work SHALL go on during a hold, and its step calls move the
task as before.

#### Scenario: A working agent
- **WHEN** the hold starts during a turn
- **THEN** the agent goes on and its step call moves the task

### Requirement: Ready task with no host
A `ready` task with no host yet SHALL NOT be held by this host: the daemon
places it on a free one, or it waits with the reason of "Wait for an eligible
host" in `hosts`.

#### Scenario: A task with no host
- **WHEN** this host is held
- **THEN** the daemon places the task on a free host or gives that reason

### Requirement: Reason of a task on a held host
A task that waits on a held host SHALL have the reason
`Waiting: host NAME is over capacity (HELD)`, where NAME is the short name of
the machine and HELD is the host's `held_reason`.

#### Scenario: A memory hold
- **WHEN** the host `malvarez` is held for memory at 92 %
- **THEN** the reason is `Waiting: host malvarez is over capacity (memory 92 %)`

### Requirement: Event of a reason change
Each change of the reason of a task on a held host SHALL publish `task_updated`.

#### Scenario: A new reason
- **WHEN** the reason of a task on a held host changes
- **THEN** the daemon publishes `task_updated`

### Requirement: End of a waiting reason
The waiting reason SHALL clear when the task starts its work.

#### Scenario: A start
- **WHEN** a waiting task starts its work
- **THEN** it has no waiting reason

### Requirement: Budget and watchdog of a held task
A pass that holds a task back SHALL spend nothing of its launch budget (see
"Budget for the agent") and run no quiet watchdog for its column (see "One quiet
clock"), so the watchdog fails no task that waits. This applies to the hold, to
the pacing (see "One agent start at a time") and to the agent limit (see "Agents
at work").

#### Scenario: A long hold
- **WHEN** a task waits longer than its relaunch time and more passes than its
  budget
- **THEN** it is not failed
- **AND** it spent none of its budget on the wait

### Requirement: Full pass at a hold change
Each start and each lift of the hold SHALL wake a full pass of the scheduler, so
the first held work starts with no user action and no wait for the periodic
tick, and the reason of each held task is set at once. The rest follows one
start at a time (see "One agent start at a time").

#### Scenario: A lift
- **GIVEN** held work that the pacing and the agent limit allow
- **WHEN** the hold lifts
- **THEN** a full pass starts the first held work at once

### Requirement: First load sample
The daemon SHALL take its first load sample before the scheduler starts, so no
pass reads a machine that has not been measured.

#### Scenario: Startup
- **WHEN** the daemon starts
- **THEN** the first sample is in before the first pass

### Requirement: No relaunch on a held host
While the host is held, the quiet watchdog SHALL relaunch no agent (see
"Relaunch threshold"): the relaunch starts a process, and it waits for the lift.

#### Scenario: A quiet agent during a hold
- **WHEN** a quiet agent passes its relaunch time during a hold
- **THEN** it is relaunched after the lift

### Requirement: Switch on a held host
The switch of an exhausted session (see "Switch of an exhausted session") SHALL
wait for the lift too.

#### Scenario: An exhausted session during a hold
- **WHEN** the host is held
- **THEN** the switch waits for the lift

### Requirement: Automatic retry
A task that the daemon fails for its agent that reported nothing after every
relaunch (see "Task whose agent wedges"), or for its exhausted session with no
switch left (see "No model left to switch to"), SHALL get an automatic retry.

#### Scenario: A quiet agent
- **WHEN** a task fails for a quiet agent
- **THEN** an automatic retry is scheduled

#### Scenario: An exhausted session
- **WHEN** a task fails for an exhausted session with no switch left
- **THEN** an automatic retry is scheduled

### Requirement: No retry for another failure
No other failure SHALL get an automatic retry: not a failed gate, a review
verdict or a closed pull request.

#### Scenario: A failed gate
- **WHEN** a task fails for another cause
- **THEN** no automatic retry is scheduled

### Requirement: Times of the automatic retries
The retries SHALL come 15, 30 and 60 minutes after the failures, at most 3 for
one task.

#### Scenario: Repeated failures
- **WHEN** the task fails after each retry
- **THEN** the retries come after 15, 30 and 60 minutes
- **AND** after the third one it stays failed

### Requirement: Notices of a retry
Each scheduled retry and each retry that runs SHALL tell the task's orchestrator
once. The scheduled one gives the reason and the time of the retry. The one for
a retry that runs gives the reason and the earliest time of the next retry.

#### Scenario: A scheduled retry
- **WHEN** a retry is scheduled
- **THEN** the orchestrator gets one notice with the reason and the time, in
  Simplified Technical English

### Requirement: Notice kept until told
The notice SHALL stay in the store until the turn of its prompt ends, and a
cancel or a retry of the task keeps it, so a busy orchestrator or a refused
prompt loses none.

#### Scenario: A busy orchestrator
- **WHEN** the orchestrator cannot take the notice at once
- **THEN** the notice stays until a turn carries it

### Requirement: One send of a notice
Each notice SHALL have an id of its own and be claimed as its prompt goes out,
so one notice goes out at most once.

#### Scenario: A manual retry then a new notice
- **WHEN** a notice of the same attempt follows a manual retry
- **THEN** it is a new notice with its own id

### Requirement: Move of a retry
The retry SHALL put the task back on its first column as the daemon's own
`failed → ready` move (`goal-and-task-lifecycle`, "Retry of a failed task").

#### Scenario: A due retry
- **WHEN** the time of the retry comes
- **THEN** the task is `ready` on its first column

### Requirement: One write for a retry
The failure and the schedule of its retry SHALL be one store write, and so are
the claim of the retry and the move back to `ready`.

#### Scenario: A stop between
- **WHEN** the daemon stops during a failure or a claim
- **THEN** the store never holds one half without the other

### Requirement: Retry kept in the store
The retry SHALL be kept in the store, so a daemon restart keeps it and its
count.

#### Scenario: A restart
- **WHEN** the daemon restarts with a scheduled retry
- **THEN** the retry and its count are there

### Requirement: Dependents during a retry
While a retry is scheduled, a task that depends on the failed one SHALL wait and
not fail (`goal-and-task-lifecycle`, "Dependency that waits for a retry").

#### Scenario: A dependent
- **WHEN** an upstream task has a scheduled retry
- **THEN** the dependent waits and does not fail

### Requirement: Failure after the last retry
After the last retry fails, the task SHALL stay failed and its dependents fail.

#### Scenario: The third retry fails
- **WHEN** the last retry fails
- **THEN** the task stays failed and its dependents fail

### Requirement: Removal of a scheduled retry
A manual `retry_task`, a cancel or an update of the task SHALL remove the
scheduled retry and its count.

#### Scenario: A manual retry
- **WHEN** the user retries, cancels or updates the task
- **THEN** no automatic retry remains

### Requirement: Silence during a scheduled retry
While a retry is scheduled, the task SHALL NOT be in an attention prompt of its
orchestrator nor in a recovery item of Needs Attention.

#### Scenario: A scheduled retry
- **WHEN** the list is read while a retry waits
- **THEN** the task has no recovery item

### Requirement: Exhausted flag at the failure
The exhausted flag of the failed session SHALL be cleared with the failure.

#### Scenario: A switch that has no model
- **WHEN** the task fails for its exhausted session
- **THEN** the session has no `exhausted` flag

### Requirement: Start of a moved task
A task that moved here (`hosts`, "Move route") SHALL start once, at its next
`ready → in_progress` move, on its start column: the column that it was in on
its old host, or the start column that it still waited on there.

#### Scenario: A failed task that moved
- **WHEN** a moved failed task starts here
- **THEN** it starts on its current column of the old host

#### Scenario: A task moved twice
- **WHEN** a task moves two times before it starts
- **THEN** it keeps its start column

### Requirement: Column that the workflow does not hold
A start column that the task's workflow does not hold SHALL start the first
column.

#### Scenario: A lost column
- **WHEN** the workflow has no such column
- **THEN** the task starts in the first column

### Requirement: First worktree of a moved task
The first worktree of a moved task here SHALL start its branch afresh: the tree
and the branch of an earlier run on this host go, and the branch starts at the
forge's copy of it where the branch was pushed, else at the base in
effect of the task (`goal-and-task-lifecycle`, "Base of a linked task branch").

#### Scenario: A pushed branch
- **WHEN** the moved branch was pushed
- **THEN** it restarts at the pushed tip

#### Scenario: A branch never pushed
- **WHEN** the moved branch was never pushed
- **THEN** it restarts from the base

#### Scenario: A named base and a branch never pushed
- **GIVEN** a moved task with the named base `feature/search`
- **WHEN** its branch was never pushed
- **THEN** it restarts from `feature/search`

### Requirement: Later starts of a moved task
A later start or retry of a moved task SHALL keep the usual rules.

#### Scenario: A retry after the start
- **WHEN** a moved task is retried
- **THEN** it follows the usual rules

### Requirement: No watchdog for an explainer
No watchdog SHALL act on an `explainer` session (`explanations`): no relaunch,
no automatic switch and no quiet clock. The scheduler acts on its end alone.

#### Scenario: A silent explainer
- **WHEN** an explainer is silent for long
- **THEN** no watchdog acts on it

### Requirement: End with no submission
A turn or a process of an explainer that ends with no submission SHALL fail its
explanation.

#### Scenario: A turn that ends
- **WHEN** an explainer's turn ends with no submission
- **THEN** the explanation fails and nothing starts

#### Scenario: A process that is gone
- **WHEN** the explainer's process dies before a submission
- **THEN** the explanation fails at the next pass and the explainer is not
  resumed

### Requirement: Daemon stop with an explainer
A stop of the daemon SHALL be healed for an explanation by the next full pass.

#### Scenario: A restart
- **WHEN** the daemon stops while an explanation runs
- **THEN** the next full pass handles it

### Requirement: Attention of an explanation
The attention of an explanation SHALL last while the explanation runs, and a
pass over its task does not clear it.

#### Scenario: A pass over the task
- **WHEN** a pass runs over the task of a running explanation
- **THEN** what the explainer raised stays

### Requirement: One agent start at a time
The daemon SHALL start one agent at a time on its host. After each start, the
next one waits for two things:

```
- the agent start settle interval (30 seconds) ends
- a load sample is newer than the last start, and the host is not at `hold`

The load shows a new agent only after some time. In 30 seconds the daemon takes
six samples, and nine tasks start over about 4 minutes. So the load of the first
builds can hold the last starts.
```

#### Scenario: A lift with several tasks
- **WHEN** the hold lifts with several ready tasks
- **THEN** one starts, and the next after the interval and a newer sample

#### Scenario: Nine tasks
- **WHEN** nine tasks are ready at once
- **THEN** they start one at a time over some minutes

#### Scenario: A new hold between two starts
- **WHEN** a new hold comes between two starts
- **THEN** the rest keep waiting

### Requirement: Starts that are paced
The pacing SHALL apply to every start of the agent of a column, a reviewer or a
keeper, not only to those after a hold:

```
- a new process, which includes a resume, the relaunch of a quiet agent and the
  switch of an exhausted session
- the briefing of the next column to an agent that is already up
```

#### Scenario: A relaunch
- **WHEN** the relaunch of a quiet agent is due during the interval
- **THEN** it waits for the pacing

### Requirement: Starts that are not paced
The start of an orchestrator or of an explainer SHALL NOT wait and SHALL pace
nothing.

#### Scenario: An orchestrator start
- **WHEN** an orchestrator starts during the interval
- **THEN** it starts at once and does not delay the next start

### Requirement: Revived session
A session that a user revives SHALL NOT wait, but the next start waits for it.

#### Scenario: A revive
- **WHEN** the user revives a session
- **THEN** it starts at once, and the next start waits for the interval

### Requirement: Host with no load sample
A host with no load sample SHALL pace nothing.

#### Scenario: No sample
- **WHEN** the host has no load sample
- **THEN** starts are not paced

### Requirement: Agents at work
A host has a limit on its agents at work (`hosts`, "Agent limit of a host"). An
agent SHALL be at work while its session starts or owes a turn. An agent with an
open question owes its turn, so it counts. An idle agent does not count, and
neither does a revived agent that has no turn yet. Only the agent of a column, a
reviewer and a keeper count.

#### Scenario: An agent with a question
- **WHEN** an agent waits on its open question
- **THEN** it counts against the limit

### Requirement: No start at the limit
At the limit, no paced start SHALL occur (see "Starts that are paced").

#### Scenario: A full host
- **WHEN** the host is at its agent limit
- **THEN** no new column or operation starts until an agent stops or is killed

### Requirement: No turn at the limit
At the limit, an agent with no turn SHALL get none from the scheduler: no
column, no news of its request, no review round and no nudge.

#### Scenario: News for an idle keeper
- **WHEN** news comes for an idle keeper at the limit
- **THEN** it waits for a place

#### Scenario: A revived keeper
- **WHEN** news or a nudge is due for a revived agent at the limit
- **THEN** it waits for a place

### Requirement: Agent whose nudge waits
While its nudge waits for a place, an agent SHALL NOT be flagged stalled and
SHALL NOT be relaunched.

#### Scenario: A wait past the relaunch time
- **WHEN** a nudge waits past the relaunch time
- **THEN** the agent is not stalled or relaunched

### Requirement: Nudge after the wait
Once there is a place, a waiting agent SHALL get that nudge first, however long
it waited, and the quiet clock (see "One quiet clock") then starts again from
the nudge.

#### Scenario: A free place
- **WHEN** a place comes free
- **THEN** the waiting agent gets its nudge and its clock restarts

### Requirement: Replacement of its own session
An agent that takes the place of its own earlier session SHALL need no second
place.

#### Scenario: A relaunch at the limit
- **WHEN** an agent is relaunched at the limit
- **THEN** it takes its own place

### Requirement: Turn from a person or a post
A turn that a person or a post gives SHALL NOT wait, but it counts.

#### Scenario: A post at the limit
- **WHEN** a user or a post gives a turn at the limit
- **THEN** the turn starts and counts

### Requirement: No stop below the limit
The daemon SHALL never stop or pause an agent to come below the limit.

#### Scenario: More agents than the limit
- **WHEN** the count is above the limit
- **THEN** the daemon stops none of them

### Requirement: Order of waiting work
Waiting work SHALL start in one order: work under way first (the next column of
a task, a relaunch, and an operation whose task had a session before), then new
tasks and new operations. In each group, the oldest goes first, by the age of
its id.

#### Scenario: A next column and a new task
- **WHEN** a place comes free for a next column and an older new task
- **THEN** the next column starts first

#### Scenario: Two new tasks
- **WHEN** two new tasks wait
- **THEN** the older one starts first

### Requirement: Pass woken by one event
A pass that one event woke SHALL start no work ahead of work that waits with a
better place: it asks for a full pass.

#### Scenario: A new task wakes the scheduler
- **WHEN** an event for a new task wakes a pass while an older one waits
- **THEN** the new task gives way

### Requirement: Turn for an idle agent in the order
A turn for an idle agent (see "No turn at the limit") SHALL give way only to
work that waits for a place.

#### Scenario: Work that waits for the pacing
- **WHEN** a turn is due and other work waits for another reason
- **THEN** the turn does not give way to it

### Requirement: New work after older work
New work SHALL never pass older work, so all of it starts in the end.

#### Scenario: A stream of new tasks
- **WHEN** new tasks keep coming
- **THEN** each older task still starts

### Requirement: Reason of a waiting task
The reason of a waiting task SHALL name what it waits for. Where more than one
applies, the first of this list shows:

```
the hold         Waiting: host NAME is over capacity (HELD)
                 (see "Reason of a task on a held host")
the agent limit  Waiting: host NAME is at its agent limit (N)
the pacing       Waiting: host NAME starts one agent at a time
```

#### Scenario: A pacing wait
- **WHEN** a task waits for the pacing only
- **THEN** its reason is `Waiting: host NAME starts one agent at a time`

### Requirement: Wake of waiting work
A full pass SHALL run when the start interval ends, when the newer load sample
comes, and when an agent stops work, so waiting work does not wait for the
periodic tick.

#### Scenario: The end of the interval
- **GIVEN** a task that waits for the pacing, a newer load sample, no hold and a
  free place
- **WHEN** the interval ends
- **THEN** the next task starts

### Requirement: Queue of an ended task
A full pass SHALL queue an ended task, with a parent or with none, only while it
has work left: a live session, or a cleanup (`workflows`) that the daemon has
not recorded as complete. So a pass after that cleanup starts no `git` process
and reads no task list for the task.

#### Scenario: After the cleanup
- **WHEN** a pass runs after the cleanup of an ended task
- **THEN** it starts no `git` and reads no task list

#### Scenario: An ended subtask
- **GIVEN** a parent that waits for its subtasks, and a `finished` subtask whose
  cleanup is recorded
- **WHEN** a full pass runs
- **THEN** the subtask is not queued

### Requirement: Complete cleanup
A cleanup SHALL be complete when everything that it was asked to take down is
gone. A failed kill or a failed removal of a worktree or a branch records
nothing, so the next pass tries again.

#### Scenario: A failed removal
- **WHEN** the removal of a worktree fails
- **THEN** the cleanup stays queued until it succeeds

### Requirement: Repository with no directory
A repository whose directory is missing has no branch to delete: the daemon
SHALL start no `git` for that branch, and the cleanup is complete once no
worktree is left.

```
A branch of a directory that comes back stays. A worktree that the daemon cannot
remove stays queued.
```

#### Scenario: A missing directory
- **WHEN** the repository directory is missing
- **THEN** no branch is left to delete

### Requirement: Branch held by a clean worktree
A branch that another worktree has checked out cannot be deleted. With the
task's worktrees gone, the daemon SHALL remove such a worktree when it is under
the daemon's worktree root, no live session works in it, and
`git worktree remove` without `--force` accepts it: it has no changed file and
no untracked file, and is not locked.

#### Scenario: A clean worktree of the daemon
- **GIVEN** a branch checked out in a worktree under the daemon's worktree root
- **AND** no live session works in that worktree
- **WHEN** the cleanup, with the task's worktrees gone, comes to delete the
  branch
- **AND** `git worktree remove` without `--force` accepts the worktree
- **THEN** the daemon removes that worktree before it deletes the branch

#### Scenario: A worktree on a branch
- **WHEN** the daemon looks for the worktrees on a branch
- **THEN** it finds the ones that have the branch checked out

### Requirement: Delete of a freed branch
After it removes such a worktree, the daemon SHALL delete the branch.

#### Scenario: A removed worktree
- **GIVEN** a clean worktree that held the branch
- **WHEN** the daemon removed it
- **THEN** the branch is deleted

### Requirement: Worktree that keeps a branch
Any other worktree that has the branch checked out SHALL stay, with the branch.

#### Scenario: A worktree that is not clean
- **GIVEN** a branch checked out in a worktree that the daemon does not remove
- **WHEN** the cleanup runs
- **THEN** the worktree and the branch stay

### Requirement: Log of a kept branch
The daemon SHALL log a branch that stays for such a worktree once.

#### Scenario: A kept branch
- **GIVEN** a branch that another worktree keeps
- **WHEN** later passes run
- **THEN** it is logged one time

### Requirement: Cleanup with a kept branch
The cleanup SHALL be complete where a branch stays for such a worktree.

#### Scenario: A kept branch
- **GIVEN** a branch that another worktree keeps
- **WHEN** the cleanup runs
- **THEN** the cleanup is complete

### Requirement: Main checkout on a task branch
The main checkout that has the branch checked out SHALL stay.

#### Scenario: The main checkout
- **GIVEN** the main checkout on the branch of an ended task
- **WHEN** the cleanup runs
- **THEN** the checkout and the branch stay

### Requirement: Locked worktree that is gone
A locked worktree that has the branch checked out and whose directory is gone
SHALL stay.

#### Scenario: A locked missing worktree
- **GIVEN** a locked worktree that has the branch checked out, with its
  directory gone
- **WHEN** the cleanup runs
- **THEN** the worktree and the branch stay

### Requirement: Record of a cleanup
The record of a cleanup SHALL say what was taken down. A finished task whose
worktree and branch were kept is queued again when the settings ask for their
removal.

#### Scenario: A changed setting
- **WHEN** the settings ask to remove a kept worktree
- **THEN** the finished task is queued again

### Requirement: Removal of a cleanup record
A new status, a new worktree or a new or revived session SHALL remove the record
of the cleanup. An explainer session (`explanations`) does not, since it leaves
nothing to clean.

#### Scenario: A revived session
- **WHEN** a session of a cleaned task is revived
- **THEN** the task is queued again

### Requirement: Tasks with no cleanup here
A far task, the task of a pull request operation and a draft that no source
authorized SHALL owe no cleanup here.

#### Scenario: A far task
- **WHEN** a far task ends
- **THEN** no cleanup of this daemon is queued for it

### Requirement: Dependents of a task
The dependents of a task SHALL be read from its dependencies, not from the list
of every task.

#### Scenario: The dependents
- **WHEN** the daemon looks for the dependents of an ended task
- **THEN** it reads its dependencies and no full task list

### Requirement: Agent of a passed fan-out step
While a task waits for its subtasks, the session of its orchestrator SHALL be
kept. It is resumed to deliver the news of a subtask, and it is never nudged,
never flagged stalled and never relaunched for sitting idle.

#### Scenario: A long wait
- **GIVEN** a task that waits for its subtasks, whose orchestrator is idle
- **WHEN** the orchestrator passes the nudge threshold
- **THEN** it is not nudged, not flagged stalled and not relaunched

#### Scenario: A failed subtask and a dead session
- **GIVEN** a task that waits for its subtasks, whose orchestrator session is
  gone
- **WHEN** a subtask fails
- **THEN** the daemon resumes the orchestrator in its own row, and tells it the
  failure

#### Scenario: A failure that the orchestrator leaves
- **GIVEN** an orchestrator that ended its turn on a failed subtask and did
  nothing
- **WHEN** a client reads the attention list
- **THEN** the failed subtask has its item, and the orchestrator gets no nudge

### Requirement: Given-up orchestrator of a waiting task
Where the orchestrator of a task that waits for its subtasks cannot be started,
the daemon SHALL keep the wait of the task and start that orchestrator no more.
Each subtask runs on, and one item tells the user (`needs-attention`, "Item for
a given-up orchestrator of a waiting task"). Before the pass of its step, the
task fails instead, as for each other step agent.

#### Scenario: After the pass
- **GIVEN** a task that waits for two `in_progress` subtasks
- **WHEN** its orchestrator cannot start, until the spawn-retry budget runs out
- **THEN** the task still waits, and the two subtasks still run
- **AND** the step ends when both subtasks finish

#### Scenario: Before the pass
- **GIVEN** a task on `plan` whose orchestrator has not passed the step
- **WHEN** its orchestrator cannot start, until the spawn-retry budget runs out
- **THEN** the task is `failed`

### Requirement: Quiet wait for an approval
While a task waits for its approval, no agent of it SHALL be nudged, flagged
stalled or relaunched, and the task is not told to an orchestrator as quiet: it
waits on the user (`workflows`, "Wait for the approval").

#### Scenario: A long wait for the user
- **GIVEN** a task that waits on `review-spec` for its approval
- **WHEN** a day passes
- **THEN** no agent of it is nudged or relaunched, and no stall is raised

### Requirement: Agents that nobody waits for
The agent of a column that is not current, and an orchestrator of a task that is
`finished`, `cancelled` or `failed`, SHALL raise no attention: nobody is waiting
on them. A pass ends a session that outlived such a task.

#### Scenario: A finished task
- **WHEN** an orchestrator of a finished task goes silent
- **THEN** it raises no attention

#### Scenario: A session of a cancelled task
- **WHEN** a session of the orchestrator of a cancelled task still runs
- **THEN** a pass ends it

### Requirement: Retry of an ended task
A task that is `finished` or `cancelled` SHALL keep no retry, and a retry never
runs for one. The cancellation of a task takes the scheduled retry of each of
its subtasks with it (`goal-and-task-lifecycle`, "Cancellation of a task with
subtasks").

#### Scenario: A cancelled parent
- **GIVEN** a subtask with a scheduled retry
- **WHEN** its parent is cancelled
- **THEN** the retry is gone, and the subtask is `cancelled`
