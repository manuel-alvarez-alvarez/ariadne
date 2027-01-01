# Needs attention Specification

## Purpose

One list of what a person has something to do about right now, read off the
daemon rather than inferred by a client from a task's status or a session's bare
flag.

In scope:

- the shared item shape
- `GET /v1/attention`
- the producer registry of the daemon
- the first complete producer, recovery, which covers a model's quota, every
  task the daemon will never retry on its own and a forge CLI missing from the
  daemon's PATH
- a live session's own flag: a pending human permission request, input, a wait
  or an error (see "Item of a live session")
- the second complete producer, the pull-request producer, which covers a review
  request nobody is assigned to and an escalated review thread (see "Items of
  the pull-request producer")

Out of scope:

- the recovery semantics themselves: the auto-switch ladder, the spawn-retry
  budget and the watchdog thresholds (`scheduler-attention-and-watchdogs`)
- the review and readiness semantics themselves: which row wants a session and
  the verdict policy (`reviewing-a-request`)

## Requirements

### Requirement: No item for a posted review
The `waiting_user` rule of "No notification of a posted review" in
`reviewing-a-request` SHALL raise no item for a posted review.

#### Scenario: A submitted review
- **WHEN** an agent submits a review
- **THEN** no attention item is raised for it
- **AND** neither client shows a row, a toast or a badge increment for it, also
  after the agent is relaunched

### Requirement: No item for the viewer's pending review
The viewer's own pending review or draft notes SHALL raise no item at all. They
are the human's to find and finish directly on the forge, never Ariadne's to
surface a count of (`pull-requests`, "Pending review of the viewer dropped").

#### Scenario: A request with a pending review of the viewer
- **GIVEN** a pull request with a pending review of the viewer
- **WHEN** a client reads the list
- **THEN** no item names the pending review or its draft notes

### Requirement: Attention count in the header
The shared app header SHALL show the live attention count while any attention
read is pending, unavailable, or partial.

#### Scenario: A read that is partial
- **GIVEN** an attention read that is partial
- **WHEN** the user looks at the header of a route outside Goals
- **THEN** the header shows the live attention count

### Requirement: Hidden header indicator
The header SHALL hide the indicator only after a complete successful read
confirms an empty list.

#### Scenario: An empty complete read
- **WHEN** a complete successful read gives an empty list
- **THEN** the header hides the indicator

#### Scenario: A read that is pending
- **WHEN** the attention read is pending
- **THEN** the header does not hide the indicator

### Requirement: Retry for a pending or unavailable read
Pending and unavailable states of the header SHALL offer retry where applicable.

#### Scenario: An unavailable read
- **GIVEN** an attention read that is unavailable
- **WHEN** the user looks at the header
- **THEN** the header offers retry

### Requirement: Known items of a partial read
A partial read SHALL keep the known items visible.

#### Scenario: A partial read with items
- **WHEN** a partial read gives some items
- **THEN** the header keeps those items visible

### Requirement: Retry action of a partial read
A partial read SHALL show a retry action.

#### Scenario: A partial read
- **WHEN** the attention read is partial
- **THEN** the header shows a retry action

### Requirement: Popover of the header indicator
The indicator SHALL open a bounded, scrollable popover with each shared item,
its subject, reason, action, and affected-subject links.

#### Scenario: A populated list
- **GIVEN** a list with items
- **WHEN** the user selects the indicator
- **THEN** a popover shows each item with its subject, reason, action and
  affected-subject links
- **AND** the popover is bounded and scrolls

### Requirement: Popover after a selected target
Selecting a target SHALL close the popover.

#### Scenario: Selection of an item
- **GIVEN** an open popover
- **WHEN** the user selects a target
- **THEN** the popover closes

### Requirement: Meaning of a popover target
A target in the popover SHALL follow the existing attention target semantics.

#### Scenario: Navigation from an item
- **GIVEN** an open popover
- **WHEN** the user selects the target of an item
- **THEN** the app navigates to what the attention target names

### Requirement: Escape on the popover
Escape SHALL close the popover.

#### Scenario: Escape
- **GIVEN** an open popover
- **WHEN** the user presses Escape
- **THEN** the popover closes

### Requirement: Focus after Escape
Escape on the popover SHALL return focus to its trigger.

#### Scenario: Escape
- **GIVEN** an open popover
- **WHEN** the user presses Escape
- **THEN** the trigger of the popover has focus

### Requirement: Data of the popover
The popover SHALL use the shared attention query and event invalidations.

#### Scenario: A changed list
- **GIVEN** an open popover
- **WHEN** an event invalidates the shared attention query
- **THEN** the popover shows the new items

### Requirement: No poll by the popover
The popover SHALL add no polling or subscription.

#### Scenario: An open popover
- **WHEN** the popover is open
- **THEN** it starts no poll and no subscription of its own

### Requirement: Header during a scroll
The shell header SHALL remain available while page content scrolls: it is
outside the scrolling main area of the shell.

#### Scenario: A long page
- **GIVEN** a page with content taller than the window
- **WHEN** the user scrolls the page content
- **THEN** the header stays on screen, outside the scrolling main area

### Requirement: Attention blocks on the Goals board
The Goals board SHALL draw the shared items as blocks (`desktop-app`, "Attention
blocks of a goal line").

#### Scenario: Items on the board
- **GIVEN** a list with items on tasks and on goals
- **WHEN** the user opens the Goals board
- **THEN** each block stands under its task or its goal line with its content

#### Scenario: A single-select question on the board
- **GIVEN** a waiting item whose question block has one question with a single
  choice
- **WHEN** the user opens the Goals board
- **THEN** the block offers that single-select answer

#### Scenario: An incomplete read on the board
- **GIVEN** an attention read that is incomplete
- **WHEN** the user opens the Goals board
- **THEN** the blocks show the incomplete read

### Requirement: Attention route
`GET /v1/attention` SHALL answer `AttentionListDto { items, complete }`.

#### Scenario: Nothing is stuck
- **GIVEN** a daemon where nothing is stuck
- **WHEN** a client sends `GET /v1/attention`
- **THEN** the answer is an empty list with `complete` true

#### Scenario: The API document
- **WHEN** a client reads the API document
- **THEN** it has the route under the `attention` tag

### Requirement: Items of the list
`items` SHALL be every item that every registered producer currently finds.

#### Scenario: Items of two producers
- **GIVEN** two producers that each find an item
- **WHEN** a client reads the list
- **THEN** `items` has both items

### Requirement: Completeness of the list
`complete` SHALL be false where a producer's read failed, so a partial read
never answers as if nothing were wrong.

#### Scenario: A producer whose read fails
- **WHEN** the read of a producer fails
- **THEN** the answer has `complete` false

### Requirement: Failed producer
A failed producer SHALL cost the list its own items, and not the items of
another producer.

#### Scenario: One failed producer of two
- **GIVEN** one producer whose read fails and one that finds an item
- **WHEN** a client reads the list
- **THEN** the list still has the item of the other producer

### Requirement: Fields of an attention item
An item (`AttentionItemDto`) SHALL carry these fields:

```
id               a stable identifier
producer         which producer raised it: `recovery`, and not yet
                 `agent_request` or `pull_request` (see "Registration of a
                 producer")
reason           the shared contract's `reason`, why this blocker exists:
                 `access`, `quota`, `configuration`, `resource` or `unknown`
summary          a one-line summary
required_action  the one action that clears the item
since            RFC 3339, first observed
affected         every affected subject: `goal`, `task`, `session` or
                 `repository`, with an id and a label that identifies it on
                 its own
target           a typed target that a client opens the item onto: `console`,
                 `goal`, `task`, `pull_request` or `settings`
```

#### Scenario: An item of a waiting session
- **GIVEN** a session that waits for a human permission
- **WHEN** a client reads the list
- **THEN** the item has an `id`, a `producer`, a `reason`, a `summary`, a
  `required_action`, a `since`, its `affected` subjects and a `target`

### Requirement: Open of a target
Opening a target SHALL NOT resolve the item. Only the action that the item names
does that.

#### Scenario: The user opens a target
- **GIVEN** an item with a console target
- **WHEN** the user opens the target and does nothing more
- **THEN** the item stays in the list

### Requirement: Meaning of producer and reason
`producer` and `reason` SHALL answer different questions. A later producer MAY
share none of recovery's reasons, or raise `unknown` for one that a client still
has to tell apart from recovery's own.

#### Scenario: An unknown reason from two producers
- **GIVEN** an `unknown` item of recovery and an `unknown` item of a different
  producer
- **WHEN** a client reads the list
- **THEN** `producer` tells the two items apart

### Requirement: Grouping on a reliable cause
Items SHALL group only on reliable, already-computed evidence of a shared cause,
never on a guess at one.

#### Scenario: Three kinds of shared evidence
- **GIVEN** sessions exhausted on the same model, tasks failed on the exact
  descriptor-limit words, and repositories whose forge fetch failed on the same
  missing CLI
- **WHEN** a client reads the list
- **THEN** each kind of shared evidence can group its subjects into one item

### Requirement: Unknown items stay apart
An `unknown` item SHALL never be grouped with another, unknown or not. No
reliable evidence says that it shares a cause with anything, which is why it
reads `unknown`.

#### Scenario: Two unknown items
- **GIVEN** two `unknown` items
- **WHEN** a client reads the list
- **THEN** the two items stay separate

### Requirement: Id from the shared key
An item's id SHALL be derived from its shared key, not issued fresh, so the same
blocker is the same row across a restart and across the same cause that recurs
on a later poll.

#### Scenario: Two reads of one item
- **GIVEN** a recovery item
- **WHEN** a client reads the list two times
- **THEN** the item has the same id in both reads

#### Scenario: A new store connection
- **GIVEN** a recovery item
- **WHEN** a second, independent store connection on the same database file
  reads the list
- **THEN** the item has the same id

### Requirement: Parts of the recovery ids
The quota, resource and configuration ids SHALL each name the model, the fixed
reason, or the forge program that they stand for, and nothing that a process
keeps only in memory.

#### Scenario: The id of a shared cause
- **GIVEN** a `quota`, a `resource` and a `configuration` item
- **WHEN** a client reads their ids
- **THEN** the ids name the model, the fixed reason and the forge program
- **AND** no id has a value that only a process holds in memory

### Requirement: Evidence of the recovery producer
The recovery producer SHALL raise its items from evidence that the daemon
already keeps for its own retry loops, never from a guess.

#### Scenario: A forge error with a retry that continues
- **GIVEN** a fetch error that names no missing CLI and no signed-out marker,
  which the daemon retries with no budget
- **WHEN** a client reads the list
- **THEN** the recovery producer raises no item for it

### Requirement: Quota item
The recovery producer SHALL raise a `quota` item for a session flagged
`exhausted` (`scheduler-attention-and-watchdogs`), exited, whose work is still
active.

#### Scenario: A session on a model that the catalog does not rank
- **GIVEN** an exhausted session on a model that the catalog does not rank, so
  automatic switching has nothing to try
- **WHEN** a client reads the list
- **THEN** a `quota` item of the producer `recovery` names that session
- **AND** its target is the agent settings

#### Scenario: Work that nobody waits on
- **GIVEN** an exhausted session whose work nobody waits on
- **WHEN** a client reads the list
- **THEN** it raises no `quota` item

### Requirement: Grouping of quota items
A quota session SHALL be grouped with every other one that is exhausted on the
same model and blocked for the same reason. The grouping key is
`(model, reason)`, not the model alone, so two reasons never collapse into an
item that could report only one of them.

#### Scenario: Two reasons on one model
- **GIVEN** two sessions on the same model blocked for two different reasons
- **WHEN** a client reads the list
- **THEN** there are two items, each with the right session and the right action

### Requirement: Quota item after automatic recovery
A `quota` item SHALL be raised only once automatic recovery has spent its
options on the session. No item comes while a successor session already runs the
work, or while a candidate model remains to try. An item comes once switching is
disabled, the spawn-retry budget is spent, or no candidate model is left.

#### Scenario: A successor runs the work
- **GIVEN** an exhausted session that was already switched to a successor
- **WHEN** a client reads the list
- **THEN** it raises no `quota` item

#### Scenario: A candidate model remains
- **GIVEN** an exhausted session with a candidate model to try, switching
  enabled and the budget not spent
- **WHEN** a client reads the list
- **THEN** it raises no `quota` item

#### Scenario: Switching is disabled
- **GIVEN** an exhausted session with active work, and automatic switching
  disabled
- **WHEN** a client reads the list
- **THEN** it raises a `quota` item

### Requirement: Cause in a quota item
A `quota` item SHALL name, in its own summary and required action, which of
these spent the options of automatic recovery.

#### Scenario: A spent spawn-retry budget
- **GIVEN** a `quota` item raised because the spawn-retry budget is spent
- **WHEN** the user reads the item
- **THEN** its summary and its required action name that cause

### Requirement: Same candidates as automatic switching
The `quota` item and automatic switching SHALL ask the same question about
candidate models, the item as a fact and the switch before it acts, so the two
never disagree about which models are still candidates.

#### Scenario: A model that is still a candidate
- **GIVEN** a model that automatic switching can still try
- **WHEN** a client reads the list
- **THEN** the producer counts that model as a candidate too

### Requirement: Label of an affected quota session
The label of each affected session of a `quota` item SHALL name the task that it
ran, or its seat, such as `orchestrator` or `reviewer`, for one that ran none,
and its own switch count. It does not repeat the model that every session in the
group shares.

#### Scenario: A session with no task
- **GIVEN** an exhausted orchestrator session
- **WHEN** a client reads the item
- **THEN** its affected entry names the seat and not the model

#### Scenario: A session with a task
- **GIVEN** an exhausted session of a task
- **WHEN** a client reads the item
- **THEN** its affected entry names the task

#### Scenario: A reviewer session
- **GIVEN** an exhausted reviewer session
- **WHEN** a client reads the item
- **THEN** its affected entry names the seat `reviewer`

### Requirement: Id of each affected quota session
Each affected session of a `quota` item SHALL still carry its own id.

#### Scenario: A grouped quota item
- **GIVEN** a `quota` item with two sessions
- **WHEN** a client reads the item
- **THEN** each affected entry has the id of its session

### Requirement: Console links of a quota group
A client SHALL list every session of a `quota` item, each with its own link to
its own console, rather than only the single `target` of the item, which can
open only one of several.

#### Scenario: A grouped quota item
- **GIVEN** a `quota` item with two sessions
- **WHEN** a client shows the item
- **THEN** it lists both sessions, each with its own console link

### Requirement: Item for a failed task
Every `failed` task whose goal's orchestrator has already had its say SHALL
raise an item. `failed` is terminal: nothing in the scheduler starts the agent
of a failed task again. The orchestrator is told of the failure
(`scheduler-attention-and-watchdogs`, "Orchestrator of decisions").

#### Scenario: A failed task with an answered orchestrator
- **GIVEN** a failed task whose failure the orchestrator has answered
- **WHEN** a client reads the list
- **THEN** the task has an item

### Requirement: Retry of a failed task
The orchestrator MAY retry a failed task itself. A retry SHALL move the task off
`failed`, and so off this list, before a human ever needs to act.

#### Scenario: A retried task
- **GIVEN** a failed task with an item
- **WHEN** the task is retried
- **THEN** its item goes away
- **AND** the status change that recorded why it failed stays

### Requirement: Evidence of the orchestrator's answer
Whether the orchestrator has answered SHALL be read from evidence tied to
exactly this occurrence of this task's failure: its id and the id of the record
of the status change that most recently moved it to `failed`. It has answered
once this exact pair is in the confirmed list of the goal.

#### Scenario: Another failure was confirmed
- **GIVEN** a goal with a confirmed turn about a different failure
- **WHEN** a client reads the list
- **THEN** the failed task still waits and raises no item

### Requirement: Edit of a failed task
The evidence SHALL never be read from the update time of the task, which is
mutable metadata. An edit of the title, description or staffing of a failed task
moves it, and a confirmation keyed on it would vanish, with its recovery item,
the moment anyone edited the task.

#### Scenario: An edit of the description
- **GIVEN** a confirmed failed task with an item
- **WHEN** a person edits its description
- **THEN** the item stays

### Requirement: Tag of a failure prompt
The scheduler SHALL tag the queued prompt to the orchestrator with the pair of
task id and status-change id of every task that the prompt names.

#### Scenario: A prompt that names two failed tasks
- **WHEN** the scheduler queues a prompt that names two failed tasks
- **THEN** the delivery of the prompt carries the pair of each task

### Requirement: Record of a confirmed failure
The daemon SHALL write that exact pair into the goal's list of answered failures
only once that one prompt's own `session/prompt` call returns: the turn that
carried it, confirmed from the delivery that completed, not inferred from any
session that reaches `stop`.

#### Scenario: A turn that still runs
- **GIVEN** a turn of the orchestrator on the failure that is still under way
- **WHEN** a client reads the list between the delivery and the end of the turn
- **THEN** the failed task raises no item

### Requirement: Confirmation before the stop event
The pair SHALL be written before that turn's own `stop` event, which marks the
session idle and wakes the scheduler. A pass woken by the stop then reads the
session idle and the failure confirmed together, and has nothing to tell again.
Written after the `stop`, such a pass told the orchestrator the same failure
twice.

#### Scenario: One failure
- **WHEN** a task fails and the orchestrator ends its turn on it
- **THEN** the orchestrator is woken for that failure one time

### Requirement: Turn that carried no failure
An unrelated turn that lands on the same session first, whatever it carried,
SHALL write nothing here. Only a completed delivery of the goal attention prompt
ever does.

#### Scenario: An unrelated turn ends
- **WHEN** a turn that carried no goal attention ends
- **THEN** the confirmed list does not change

### Requirement: Second failure of a task
A task that is retried off `failed` and fails again SHALL get a new
status-change record that its old confirmation does not carry, so that
confirmation does not answer for the new occurrence.

#### Scenario: A retried task fails again
- **GIVEN** a confirmed failure of a task that was then retried
- **WHEN** the task fails again
- **THEN** the old confirmation does not answer for the second failure

### Requirement: Cache of told situations
The scheduler's own in-memory record of the situation texts that it told SHALL
NOT by itself skip a resend. Two failures of one task in a row render the same
text, which names only the title, id and `failed` status. A delivery whose write
failed, or whose turn did not finish before its connection ended, also leaves
the record saying told.

#### Scenario: A second failure between two passes
- **GIVEN** a second failure of a task that no pass saw between the two failures
- **WHEN** the scheduler reconciles
- **THEN** the orchestrator is told of the second failure

### Requirement: Claim of a goal attention delivery
A delivery of the goal attention prompt SHALL claim nothing in the store ahead
of its write, so a write that fails leaves it nothing of its own to release
there.

#### Scenario: A write that fails
- **GIVEN** a delivery of the goal attention prompt whose write fails
- **WHEN** the connection releases the claims that it did not write
- **THEN** it releases nothing in the store for that delivery
- **AND** no failure counts as confirmed

### Requirement: Condition to skip a resend
The scheduler SHALL skip a resend only where its in-memory record and the
persisted confirmed list agree: the pair of every task that is failed now is
already in the list of the goal.

#### Scenario: A told failure that is not confirmed
- **GIVEN** a situation in the in-memory record whose pair is not in the
  confirmed list
- **WHEN** the scheduler reconciles
- **THEN** it sends the failure again

### Requirement: Retry of an unconfirmed delivery
An unconfirmed or abandoned delivery SHALL be retried on every later pass,
through the session's next automatic resume, until a turn completes and confirms
it.

#### Scenario: A lost delivery
- **GIVEN** a delivery whose write never reached the agent before the connection
  ended
- **WHEN** the session resumes and the replacement turn ends
- **THEN** the failure is sent again and then confirmed

### Requirement: Fresh read of the confirmed list
The scheduler SHALL read the confirmed list fresh every time that it checks it,
never from the goal record that it read at the start of its pass. That copy is
older than awaits long enough, under load, for the turn to confirm in the
meantime. A stale answer would hand off the same failure a second time.

#### Scenario: A pass that started before the confirmation
- **GIVEN** a pass that read the goal before the turn confirmed the failure
- **WHEN** the confirmation lands before the pass reads the list
- **THEN** it does not tell the orchestrator that failure again

### Requirement: Last read before the hand-off
The fresh read SHALL also be the last thing that the scheduler does before the
hand-off, after it reads the live sessions. This narrows the window but does not
close it: the daemon's runtime is multi-threaded, so the driver can confirm the
failure on another worker between that read and the send, and no ordering inside
one task excludes a task on another core.

#### Scenario: The order of the last two reads
- **WHEN** the scheduler prepares a hand-off
- **THEN** it reads the live sessions first and the confirmed list last

### Requirement: Lock across the race
One lock SHALL be held across both sides of the race: the scheduler's own
read-and-send, and the driver's confirm-and-dequeue for the delivery that the
read is about. Whichever takes it first runs to completion before the other
starts its own read, so the read never lands in the middle of the write. This
holds for every interleaving of the two.

#### Scenario: A confirmation during a read-and-send
- **GIVEN** the scheduler holds the lock for its read-and-send
- **WHEN** the driver confirms the delivery
- **THEN** the confirmation waits until the read-and-send is done

### Requirement: Queue key after a confirmation
A confirmation of the goal attention delivery SHALL still take its key off the
launch's queue of messages, as for every other kind of delivery, whether or not
the store write succeeds. The key's only job was the one attempt in flight, and
after the turn no attempt is left for it to protect.

```
The key that names only the failed tasks of a goal cannot carry an identity
across the race. A stall warning and an unrelated "every task is done" notice can
both have an empty list of failed tasks. A key kept past its confirmation would
suppress whichever of the two came second, or the same task that stalls again
after its first stall cleared. The lock answers the race, so the key still comes
off at the confirmation.
```

#### Scenario: A stall warning and then the done notice
- **GIVEN** a stall warning of a task that was confirmed
- **WHEN** every task of the goal is done
- **THEN** the done notice still goes to the orchestrator

#### Scenario: A second stall of one task
- **GIVEN** a task whose first stall cleared
- **WHEN** the task stalls again
- **THEN** the orchestrator is told again

### Requirement: Retry after a failed confirmation write
Whether a later pass retries SHALL be answered by a fresh read of the store,
which a failed write leaves unconfirmed. A key still held over that failure
would refuse to queue the retry, and the failure would stay unconfirmed for the
rest of the launch.

#### Scenario: A confirmation write that fails
- **GIVEN** a confirmation write that fails at the end of a turn
- **WHEN** the store can write again and the scheduler reconciles
- **THEN** the failure is delivered again and confirmed

### Requirement: Goal with no automatic answer
A goal that is not `orchestrated`, or that is not `planning` or `active` any
more, SHALL count as answered outright, because nothing automatic is ever coming
either way.

#### Scenario: A goal that is not orchestrated
- **GIVEN** a failed task of a goal that is not `orchestrated`
- **WHEN** a client reads the list
- **THEN** the task has an item

### Requirement: Give-up mark of a goal
For every other goal, the producer SHALL read the give-up mark of its
orchestrator. The mark alone counts as answered, with or without an orchestrator
session at that moment. An orchestrated goal that still waits for its first
launch does not count as answered.

#### Scenario: A goal before its first launch
- **GIVEN** an orchestrated goal with no orchestrator session yet and no give-up
  mark
- **WHEN** one of its tasks is failed
- **THEN** the task raises no item

#### Scenario: A dead orchestrator that is not given up
- **GIVEN** a failed task whose failure is not confirmed, and a dead
  orchestrator that the daemon can still relaunch
- **WHEN** a client reads the list
- **THEN** the failed task raises no item

#### Scenario: A given-up orchestrator
- **GIVEN** a `planning` or `active` goal with a failed task, whose give-up mark
  is set
- **WHEN** a client reads the list
- **THEN** the failed task raises its item
- **AND** the orchestrator's give-up raises a second, independent item beside it

### Requirement: Stamp of the give-up mark
The give-up mark of a goal SHALL be stamped once the spawn-retry budget of the
orchestrator runs out, or by the watchdog's exhausted-relaunch decision for a
taskless session, which has no task of its own to fail onto.

#### Scenario: An orchestrator that dies at each start
- **WHEN** the orchestrator dies the moment that it starts, until its
  spawn-retry budget runs out
- **THEN** the goal gets the give-up mark

#### Scenario: An orchestrator that stays silent
- **WHEN** a taskless orchestrator stays silent through every relaunch
- **THEN** the goal gets the give-up mark

### Requirement: Wedged process of a given-up session
The watchdog's exhausted-relaunch decision for a taskless session SHALL leave
the wedged process alive rather than kill it.

#### Scenario: The last relaunch is spent
- **WHEN** the watchdog gives up on a wedged taskless orchestrator
- **THEN** the process of the session stays alive

### Requirement: Clear of the give-up mark
The give-up mark SHALL be cleared only on a real recovery, never merely because
a session is live: a resume or spawn succeeds, or the `last_activity_at` of a
live session moves past the moment of the mark, which proves that the session
reported something since.

```
A session that the watchdog left in place cannot move its `last_activity_at` on
its own. A clear for a session that is only found live would flap the mark, and
the item with it, on every pass: the next relaunch decision sets it again with a
fresh `since`, and both writes publish invalidations. A reader between them would
see no blocker, and a later reader would see a younger blocker that may have been
removed and announced again as the same item.
```

#### Scenario: A still-wedged, silent session
- **GIVEN** a give-up mark on a session that is live and silent
- **WHEN** later passes run
- **THEN** the mark and its `since` stay

#### Scenario: A successful resume
- **GIVEN** a give-up mark
- **WHEN** a resume of the session succeeds
- **THEN** the mark is cleared

### Requirement: Words of a taskless give-up
The summary SHALL tell the two ways that a taskless session gives up apart:
"stopped answering after N relaunches" for the exhausted relaunch, and "would
not start after N attempts" for the spawn-retry exhaustion of an orchestrator or
a reviewer.

#### Scenario: A wedged session
- **GIVEN** an orchestrator that was given up after relaunches
- **WHEN** the user reads the item
- **THEN** the summary says "stopped answering after N relaunches"

### Requirement: Wedged flag of a give-up mark
The choice of words SHALL be read from a wedged flag that is persisted beside
the give-up mark, written once with the mark and kept with its `since`, never
inferred from the `stalled` flag of the session.

```
The watchdog checks its relaunch threshold before its flag threshold. A pass that
first sees a session already past the relaunch threshold gives up without ever
raising the flag. A read of the `stalled` flag would then call a session that
started and went quiet one that "would not start".
```

#### Scenario: A give-up with no stalled flag
- **GIVEN** a session that the watchdog first sees past the relaunch threshold
- **WHEN** the watchdog gives up on it
- **THEN** the summary says "stopped answering", and not "would not start"

### Requirement: Count in a give-up summary
The summary SHALL report what was performed. A failed spawn is counted before
the budget check, so that give-up is itself the last attempt of the budget. A
watchdog gives up in place of a relaunch on the call where its count reaches the
budget, so it reports the relaunches that ran, one fewer than the budget.

#### Scenario: A reviewer that stays silent
- **GIVEN** a reviewer session that the watchdog gave up on
- **WHEN** the user reads the item
- **THEN** the summary names the relaunches that ran before it gave up

### Requirement: Disconnected flag and give-up
The `disconnected` flag SHALL NOT count as a give-up. The liveness sweep raises
it on every ordinary crash, well before any budget is spent and while a relaunch
may still be coming.

#### Scenario: A crash without a give-up
- **GIVEN** an orchestrator that merely crashed, with `disconnected` raised
- **WHEN** a client reads the list
- **THEN** the failed task raises no item

### Requirement: Item for a descriptor-limit failure
A task of those (see "Item for a failed task") that failed on the daemon's own
descriptor-limit words SHALL be `resource`, grouped into one item that names
every such task: one machine is out of descriptors, so there is not one item for
each task that it failed.

#### Scenario: One task
- **GIVEN** a task failed on the descriptor-limit words, whose orchestrator has
  had its say
- **WHEN** a client reads the list
- **THEN** a `resource` item names that task

#### Scenario: Two tasks with the same words
- **GIVEN** two tasks failed on the descriptor-limit words, whose orchestrators
  have had their say
- **WHEN** a client reads the list
- **THEN** one grouped item names both tasks

### Requirement: Item for another failed task
Every other failed task SHALL be its own `unknown` item that names that task
alone and carries its own ended reason as the summary, rather than a guess into
a group.

#### Scenario: A task failed for another reason
- **GIVEN** a task failed for an unrelated reason, whose orchestrator has had
  its say
- **WHEN** a client reads the list
- **THEN** an `unknown` item carries that reason

#### Scenario: Two different reasons
- **GIVEN** two tasks failed for different reasons, whose orchestrators have had
  their say
- **WHEN** a client reads the list
- **THEN** there are two separate `unknown` items

### Requirement: Since of a failed-task item
The `since` of both failed-task items, the oldest one for the grouped item,
SHALL be the time of the status change to `failed`, never the update time of the
task. An edit of a still-failed task moves the update time, and would reset the
waiting time for a reason that has nothing to do with the failure.

#### Scenario: An edit of a failed task
- **GIVEN** a failed task with an item
- **WHEN** a person edits its description
- **THEN** the `since` of the item does not change

### Requirement: Item for a given-up orchestrator
Every goal still `planning` or `active` whose orchestrator has been given up on
SHALL raise an item. A cancelled or completed goal no longer needs the recovery
that its mark names, whatever the mark still says.

#### Scenario: A taskless goal in planning
- **GIVEN** a goal in planning with no failed task whose orchestrator was given
  up on
- **WHEN** a client reads the list
- **THEN** the goal has its own `unknown` item, also where `disconnected` is
  raised on the alarm row

#### Scenario: A cancelled goal
- **GIVEN** a cancelled goal with a give-up mark
- **WHEN** a client reads the list
- **THEN** it raises nothing
- **AND** the mark stays as history

### Requirement: Give-up item beside a failed task
The item of a given-up orchestrator SHALL be raised beside the item of a failed
task, not instead of it. They are two problems with two different required
actions: each names its own subject, the task or the goal, and its own action.
The task's item carries no "resume it" action for this one to be dropped for.

#### Scenario: A failed task and a given-up orchestrator
- **GIVEN** a failed task of a goal whose orchestrator was given up on
- **WHEN** a client reads the list
- **THEN** the list has both items

### Requirement: Content of an orchestrator give-up item
The item of a given-up orchestrator SHALL name the goal and target that goal's
active panel. Its summary carries the spawn-retry budget spent and the alarm
session's own last `session.error`, where it reported one.

#### Scenario: A session with an error
- **GIVEN** a given-up orchestrator whose session reported a `session.error`
- **WHEN** a client reads the item
- **THEN** the target is the goal
- **AND** the summary has the spent budget and that error

### Requirement: Item for a given-up reviewer
Every pull request whose reviewer session has been given up on SHALL raise its
own item. The task of a reviewer session is the review's own, not a task that
fails, and it carries the same false-positive risk of `disconnected` that the
orchestrator's mark avoids.

#### Scenario: A wedged reviewer
- **GIVEN** a reviewer session that the watchdog gave up on
- **WHEN** a client reads the list
- **THEN** an item names the pull request

### Requirement: Stamp of the reviewer mark
The give-up mark of a reviewer SHALL be of the same kind, stamped once its
spawn-retry budget runs out, or by the same watchdog exhaustion that stamps the
mark of the orchestrator.

#### Scenario: A reviewer that spends its budget
- **WHEN** a reviewer session stays silent through every relaunch
- **THEN** the pull request gets a durable give-up mark with the wedged flag

### Requirement: Clear of the reviewer mark
The reviewer mark SHALL be cleared the same way: a resume or spawn succeeds, or
the `last_activity_at` of a live session moves past the mark in the review pass,
never merely because the session is live.

#### Scenario: A later pass over a silent reviewer
- **GIVEN** a marked reviewer session that is still silent
- **WHEN** a later pass runs
- **THEN** the mark, its `since` and the presentation of the item stay, with no
  flap

### Requirement: Request that wants no reviewer
The reviewer mark SHALL also be cleared the moment the request no longer wants a
reviewer session at all, for any reason: closed, no longer asking, back to
draft, or never asked for directly on its own row. A request that stopped asking
thus carries no stale blocker for work that nothing tries any more.

#### Scenario: A closed request
- **GIVEN** a request with a reviewer give-up mark
- **WHEN** the request closes
- **THEN** the mark is cleared

### Requirement: Content of a reviewer give-up item
The item of a given-up reviewer SHALL target the request itself, with the same
summary of the budget and the last error as the item of the orchestrator.

#### Scenario: A marked request with an error
- **GIVEN** a marked request whose session reported an error
- **WHEN** a client reads the item
- **THEN** its target is the request
- **AND** its summary has the spent budget and that error

### Requirement: Item for a missing forge CLI
Every enabled forge integration whose `fetch_error` names the fixed words for a
CLI missing from the daemon's PATH SHALL raise a `configuration` item, grouped
by the CLI name that the message itself names. The fix is the same install
wherever the CLI is missing from.

#### Scenario: A repository with no CLI
- **GIVEN** an enabled integration whose fetch failed on the "CLI not installed"
  words
- **WHEN** a client reads the list
- **THEN** a `configuration` item names the repository

### Requirement: Other forge fetch errors
A fetch error that names neither a missing CLI nor the sign-in marker of
`access` SHALL raise nothing. The forge poll retries it forever with no budget
to spend, so no evidence shows that recovery has given up. To raise every
retryable forge hiccup as a human blocker would be speculative classification.

#### Scenario: A different error
- **GIVEN** an enabled integration whose fetch failed on a different error
- **WHEN** a client reads the list
- **THEN** it raises nothing

### Requirement: Error of a disabled integration
The fetch error of a disabled integration SHALL raise nothing: turning the
integration off is itself the fix.

#### Scenario: A disabled integration
- **GIVEN** a disabled integration with a fetch error
- **WHEN** a client reads the list
- **THEN** it raises nothing

### Requirement: Item for a signed-out forge
Every enabled forge integration whose `fetch_error` carries the signed-out
marker of the daemon SHALL raise an `access` item, grouped by host. The fix, to
sign back in, is the same wherever the repositories of that host are.

#### Scenario: A confirmed sign-out
- **GIVEN** an enabled integration whose stored error has the sign-in
  confirmation of the daemon
- **WHEN** a client reads the list
- **THEN** an `access` item names the host

#### Scenario: A sign-out during a fetch
- **GIVEN** a forge CLI that fails both `pr list` and `api user` with a rejected
  credential
- **WHEN** the forge poll runs
- **THEN** the `access` item reaches the list

### Requirement: Write of the signed-out marker
The forge poll SHALL write the marker only after a fetch has already failed, and
only on a conclusive rejection. The check is one answer, read once, to the
question whether the forge rejected these credentials. It is no new watch over
the forge, so it adds no monitoring service.

#### Scenario: A fetch that succeeds
- **WHEN** a forge fetch succeeds
- **THEN** the daemon runs no sign-out check and writes no marker

### Requirement: Call of the sign-out check
The check SHALL read the same account call that the daemon already makes to read
who is signed in: `api user`, a real round trip to the forge. It does not read
`auth status`, a composite of config and SSO checks that can fail before it ever
reaches the forge.

#### Scenario: A check after a failed fetch
- **WHEN** a fetch fails
- **THEN** the check calls `api user`, and not `auth status`

### Requirement: Conclusive credential rejection
The check SHALL answer signed out only where the CLI reached an exit code and
the forge's answer carried `HTTP 401` or the words `Bad credentials`. The API
answers 401 for nothing else, and GitHub uses those words for a rejected or
revoked token. `access` is reserved for a forge that has conclusively said no.

#### Scenario: A rejected token
- **WHEN** the account call ends with `HTTP 401`
- **THEN** the check answers signed out

### Requirement: Forbidden answer
A bare `HTTP 403` SHALL NOT be read as a confirmed sign-out: a forbidden answer
is not positive evidence of a rejected credential.

```
GitHub answers the same `HTTP 403` for primary and secondary rate limiting as it
does for a rejected credential, with otherwise valid credentials (GitHub's REST
rate-limit documentation). It also answers it for a restriction that a valid
token can be caught by, such as an IP allow list or SAML enforcement (GitHub's
network access restriction documentation). No sign-in answers for either. A 403
that names either is inconclusive.
```

#### Scenario: A rate limit
- **WHEN** the account call ends with a rate-limited `HTTP 403`
- **THEN** the check does not answer signed out

#### Scenario: A generic forbidden answer
- **WHEN** the account call ends with an `HTTP 403` that names no credential
  problem
- **THEN** the check does not answer signed out

### Requirement: Check that proves nothing
A check that never ran SHALL answer not signed out, as does a check that ran and
named no credential rejection. The marker is then never written, and the
`configuration` cause, or nothing, says why the fetch failed.

```
Never ran:            a missing binary, a spawn or write failure, a timeout
Ran, no rejection:    a network failure, a server error of the forge
```

#### Scenario: A check that times out
- **WHEN** the sign-out check runs past its deadline
- **THEN** it counts as not run, and the answer is not signed out

#### Scenario: A missing binary
- **WHEN** the sign-out check cannot start the CLI
- **THEN** no marker is written

### Requirement: Guess of an access item
Recovery SHALL NOT name an `access` item from the free-text error of a forge CLI
alone, or from the advisory failure classifier (`advisory-failure-diagnosis`).
That would be the speculative classification that this list does not raise.

#### Scenario: An error text that mentions sign-in
- **GIVEN** a forge error whose free text mentions a sign-in, with no
  confirmation of the check
- **WHEN** a client reads the list
- **THEN** it has no `access` item

### Requirement: Events that invalidate the list
A client SHALL read this list live: it invalidates it on the same SSE events
that already carry its evidence, rather than on a dedicated event. A fresh
`GET /v1/attention` on each is simpler than a patch of a derived list by hand.

```
session_updated
task_updated
task_deleted
repository_updated
repository_deleted
goal_deleted
goal_updated           the orchestrator's confirmed-turn and give-up marks
pull_requests_changed  the reviewer's give-up mark
```

#### Scenario: Evidence of a goal
- **WHEN** a `goal_updated` event comes
- **THEN** Desktop reads the attention list again

#### Scenario: Evidence of a reviewer
- **WHEN** a `pull_requests_changed` event comes
- **THEN** Desktop reads the attention list again
- **AND** `--watch` of the CLI draws the list again on a `goal_updated` or a
  `pull_requests_changed` event

#### Scenario: A deleted failed task
- **GIVEN** a failed task with an item
- **WHEN** a `task_deleted` event names the task
- **THEN** Desktop reads the attention list again, and the item is gone

### Requirement: Events of a mark write
Every store write to one of these marks SHALL publish the same fat event as the
entity's own writes, before it returns. A client that reacted to the status
change and saw nothing yet then gets a second event, right behind it, once the
mark has committed.

#### Scenario: A give-up mark after a status change
- **WHEN** the store writes a give-up mark
- **THEN** it publishes the event of the entity before it returns

### Requirement: Source of the client items
The lists and counts of the CLI (`ariadne attention`) and Desktop SHALL follow
only the items that `GET /v1/attention` supplies, also during incomplete reads.

#### Scenario: An incomplete read with no items
- **GIVEN** an incomplete read with no items
- **WHEN** the CLI shows the list
- **THEN** it warns, and restores no rows from raw statuses

#### Scenario: A grouped quota item on Desktop
- **GIVEN** an exhausted session that recovery has not given up on
- **WHEN** Desktop shows the list
- **THEN** it has no row for that session
- **AND** it has a row once a `quota` item names the session

#### Scenario: An item with no goal or session
- **GIVEN** a `resource` or `configuration` item that names no goal or session
- **WHEN** Desktop counts the list
- **THEN** it counts that item

#### Scenario: A task that recovery already names
- **GIVEN** a task that a recovery item already names
- **WHEN** Desktop counts the list
- **THEN** it does not also count a row for the task

#### Scenario: A grouped quota item opens settings
- **WHEN** the user opens a grouped `quota` item on Desktop
- **THEN** Desktop opens the agent settings
- **AND** it gives no links to dead sessions

### Requirement: Raw statuses and flags
Raw task statuses and session flags SHALL never reconstruct dismissed items or
dead-session actions.

#### Scenario: A failed task with no item
- **GIVEN** a `failed` task and a complete recovery read that says nothing about
  it
- **WHEN** Desktop shows the list
- **THEN** it has no row for the task

#### Scenario: A flagged session with no item
- **GIVEN** a stalled or disconnected session, with or without a task
- **WHEN** Desktop shows the list
- **THEN** it has no row of its own for the session
- **AND** a taskless orchestrator gets a row only once a give-up item names its
  goal

### Requirement: Board badges
A board badge SHALL require an affected session in the shared list.

#### Scenario: A flag with no item
- **GIVEN** a session with a raw flag that no item names
- **WHEN** Desktop draws the board
- **THEN** the session has no badge

### Requirement: Facts of a shown item
Every item SHALL retain its summary, action, age, reason and affected subjects.

#### Scenario: A recovery item in the CLI
- **WHEN** the CLI prints a recovery item
- **THEN** it shows the cause, age, action and affected ids of the item

### Requirement: Default section of the CLI
Default CLI output SHALL print these facts in its `NEEDS ATTENTION` section.

#### Scenario: A default run
- **WHEN** the user runs `ariadne attention`
- **THEN** each item prints in the `NEEDS ATTENTION` section

### Requirement: Columns of the attention output
An explicit `--columns` SHALL select shared-item fields, as
`command-line-interface` specifies.

#### Scenario: A column selection
- **WHEN** the user runs `ariadne attention --columns` with fields of the shared
  item
- **THEN** the output shows those fields

### Requirement: Target on Desktop
Desktop SHALL render the own target of each item.

#### Scenario: A pull request target
- **GIVEN** an item with a `pull_request` target
- **WHEN** the user follows the item on Desktop
- **THEN** Desktop opens the panel of that request by its Ariadne pull request
  id

### Requirement: JSON output of the CLI
CLI JSON SHALL retain `goals` as an empty array, `count` as the number of daemon
items, `recovery` as those items, and `complete` as the daemon's completeness
value.

#### Scenario: An incomplete read
- **GIVEN** an incomplete read with two items
- **WHEN** the user runs `ariadne attention --format json`
- **THEN** `count` is 2 and `recovery` has the two items
- **AND** `complete` is false

### Requirement: Quiet output of the CLI
Quiet output SHALL contain only the item IDs of the daemon.

#### Scenario: A complete read
- **WHEN** the user runs `ariadne attention -q` and the read is complete
- **THEN** it prints the daemon item IDs and succeeds

### Requirement: Incomplete read is not all-clear
A client SHALL never read a partial or failed read as "nothing needs attention".
A query failure, or `complete: false` with no items, holds the list open rather
than letting it read as all-clear.

#### Scenario: A complete empty read
- **WHEN** a complete read gives no items
- **THEN** the client reports that nothing needs attention

#### Scenario: An incomplete empty read
- **WHEN** a read gives `complete: false` and no items
- **THEN** the client does not report that nothing needs attention

### Requirement: Table output of an incomplete read
For an incomplete read, the CLI SHALL print a note instead of the empty state
under `--format table`.

#### Scenario: An incomplete table
- **WHEN** the user runs `ariadne attention` and the read is incomplete
- **THEN** the output has a note and not the empty state
- **AND** it omits dismissed and dead rows

### Requirement: Quiet output of an incomplete read
For an incomplete read, the CLI SHALL fail the command under `-q`. A bare stream
of identifiers has no field to carry `complete`, so it says so by exit status
rather than succeed silently on the ids that it got.

#### Scenario: Incomplete read with ids
- **WHEN** the user runs `ariadne attention -q` and the read is incomplete
- **THEN** it prints only daemon item ids and fails

#### Scenario: Incomplete read with no ids
- **WHEN** the user runs `ariadne attention -q`, the read is incomplete and
  empty
- **THEN** it fails and prints no raw ids

### Requirement: Incomplete read on Desktop
Desktop SHALL fold `complete: false` into the same error or partial path that a
query failure takes, one code path and not two to keep in step.

#### Scenario: An incomplete read
- **WHEN** a read has `complete: false`
- **THEN** Desktop shows it as it shows a query failure

### Requirement: Title and badge of an unfinished read
The window title and the sidebar badge of the shell, and not only the strip,
SHALL read `(!)` or `!` rather than the quiet state while zero items sit under
an unfinished read.

#### Scenario: Zero items under an unfinished read
- **WHEN** the read is not finished and has zero items
- **THEN** the title and the badge read unavailable and not quiet

### Requirement: Store error in the recovery evidence
A store error that the recovery producer's evidence depends on SHALL propagate
into `complete: false` rather than be read as "nothing found" or "no candidate".
A producer that cannot tell a real exhaustion from a store that did not answer
must not raise a false item.

```
The sweeps of the scheduler collapse a failed read into a bool, and wait it out
for the next tick, since nothing else is owed on a miss
(scheduler-attention-and-watchdogs, "Task that could never start"). A producer
  that answers one HTTP read
is not owed a next tick, and must say so instead. The work-is-active read and the
reads of the candidate models each return an error of their own.
```

#### Scenario: The store does not answer
- **GIVEN** a store that fails while the producer reads the candidate models
- **WHEN** a client reads the list
- **THEN** the answer has `complete` false
- **AND** it raises no `quota` item from that failure

### Requirement: Pull request that is gone
A pull request that is really gone, not found in the store, SHALL count as "not
active" (`reviewing-a-request`). It is not a read that failed, and does not
propagate.

#### Scenario: A removed request
- **GIVEN** a session whose pull request the store no longer has
- **WHEN** a client reads the list
- **THEN** the session counts as not active
- **AND** the pull request causes no `complete: false`

### Requirement: Registration of a producer
A further producer SHALL be registered by its own module beside `recovery` and
one call to it from the collection of the items. Nothing about the route or the
DTO changes to add one.

#### Scenario: A new producer
- **WHEN** a producer is added
- **THEN** `GET /v1/attention` gives its items with the same route and the same
  DTO

### Requirement: Complete producers
The session producer, the goal-done producer and the pull-request producer SHALL
be complete producers.

#### Scenario: A read of the list
- **WHEN** a session needs a permission, a goal is left open and a thread is
  escalated
- **THEN** the list has an item of each of the three

### Requirement: Item of a live session
The session producer SHALL raise one item for a live session whose work is
active and whose attention reason is a pending human permission, input, a wait
for the user or an error.

#### Scenario: An agent error
- **GIVEN** a live session that reported an error
- **WHEN** a client reads the list
- **THEN** one item is on its console

#### Scenario: A permission flag of a dead session
- **GIVEN** a dead session with a permission flag
- **WHEN** a client shows the list
- **THEN** it has no reminder for that session

#### Scenario: A waiting permission
- **GIVEN** a session that waits for a permission of a person
- **WHEN** a client reads the list
- **THEN** an item targets the session console

### Requirement: Human permission only
A pending human permission SHALL be an item, and an automatic decision is not
one.

#### Scenario: An automatic permission
- **WHEN** a permission request is decided automatically
- **THEN** it raises no attention and no item

### Requirement: Idle turn
The session producer SHALL raise no item for an idle turn.

#### Scenario: A turn ends and the session is idle
- **WHEN** a session goes idle
- **THEN** the session producer raises no item for it

### Requirement: Target of a session item
Each item of the session producer SHALL target its session console.

#### Scenario: A session item
- **WHEN** a client reads an item of a session
- **THEN** its target is the console of that session

### Requirement: Permission block of an automatic allow
A permission that the daemon raised on one of Ariadne's own MCP tools and
allowed by itself, by its mode, the AI permission model or a learned rule, never
at the console, SHALL leave no permission block in the console. The call's own
block already says what the agent did.

```
A frame around every Ariadne tool call would read as a question that the person
never got.
```

#### Scenario: A tool allowed by a learned rule
- **WHEN** a learned rule allows a call of an Ariadne tool
- **THEN** the console has no permission block for the call

### Requirement: Permission block that stays
A permission on one of Ariadne's own MCP tools that a person answered at the
console SHALL keep its block and their choice. One that the daemon denied (an AI
`deny`, or the reject option of a learned rule) or cancelled (`option_id` null)
also keeps its block: the call fails, and the answer is the one line that says
why.

#### Scenario: An AI deny
- **WHEN** the AI denies a permission
- **THEN** the block stays, with the reason of the AI under the question
  (`the-ai-permission-mode`)

### Requirement: Answer of a permission in place
A client SHALL answer the pending permission of a waiting-permission item in
place.

#### Scenario: A waiting permission item
- **GIVEN** an item with a pending permission
- **WHEN** the user selects an option on the item
- **THEN** the permission is answered without a visit to the console

### Requirement: Id of a permission item
The id of the item SHALL be `agent_request:waiting_permission:<session id>`, and
its target is the session's console.

#### Scenario: A session that waits
- **GIVEN** a session that waits for a permission
- **WHEN** a client reads its item
- **THEN** the id has the session id in that form and the target is its console

### Requirement: Read of a pending permission
The client SHALL read the oldest pending permission of the session from
`GET /v1/sessions/{id}/trajectory` on the host of the item.

#### Scenario: Two pending permissions
- **GIVEN** a session with two pending permissions
- **WHEN** the client shows the item
- **THEN** it shows the oldest one

### Requirement: Display of a pending permission
The client SHALL show the tool, its subject, the question and one button for
each option, and SHALL name the subagent that asked.

#### Scenario: A permission with options
- **GIVEN** a pending permission
- **WHEN** the client shows the item
- **THEN** it has one button for each option

#### Scenario: A permission of a subagent
- **GIVEN** a permission that a subagent asked
- **WHEN** the client shows the item
- **THEN** it names that subagent

### Requirement: Click on an option
A click SHALL post the option id as `text` to
`POST /v1/sessions/{id}/console/input` on that host.

#### Scenario: A click
- **WHEN** the user clicks an option
- **THEN** the client posts the option id as `text` to the console input of the
  session

### Requirement: Session with no pending permission
A session with no pending permission in its trajectory SHALL show no button.

#### Scenario: Nothing is pending
- **GIVEN** a session whose trajectory has no pending permission
- **WHEN** the client shows the item
- **THEN** it has no option button
- **AND** it keeps the console link

### Requirement: New read of the trajectory
The client SHALL read the trajectory again after each change of the attention
list of the host.

#### Scenario: The list changes
- **WHEN** the attention list of the host changes
- **THEN** the client shows the permission that is pending now

### Requirement: No poll of the trajectory
The client SHALL poll nothing for the pending permission.

#### Scenario: No change
- **WHEN** the attention list does not change
- **THEN** the client does not read the trajectory again

### Requirement: Item of a session that waits for login
The session producer SHALL raise a console item for a live session with active
work whose agent waits for login (`acp-runtime`, "Login attention"). It uses the
`waiting_input` reason and names the login in the summary.

#### Scenario: A login during setup
- **GIVEN** a session whose setup waits for authentication
- **WHEN** a client reads the list
- **THEN** a console item names the login

### Requirement: Failed login
The login item SHALL stay through a failed login.

#### Scenario: A login that fails
- **GIVEN** a login item
- **WHEN** the login fails
- **THEN** the item and the attention flag stay

### Requirement: Clear of a login item
The daemon SHALL clear the login item when the blocked call can retry.

#### Scenario: A successful authentication
- **GIVEN** a login item
- **WHEN** the authentication succeeds
- **THEN** the item is cleared

### Requirement: No request of the user
Ariadne SHALL hold no `wait_for_user` request. An agent asks the user with its
own question tool (`acp-runtime`, "Question of an agent", see "Item for an open
question").

#### Scenario: The MCP tools
- **WHEN** a seat reads its MCP tools and session texts
- **THEN** no tool raises a request (`mcp-tool-surface`, "No shipped text names
  a removed tool") and no text names one
- **AND** a call of a tool that left is refused
- **AND** only the orchestrator is told to ask

### Requirement: Routes of the agent requests
No route SHALL live under `/v1/sessions/{id}/agent-requests`.

#### Scenario: A read of the API
- **WHEN** a client reads the API and its document
- **THEN** the request routes are gone
- **AND** the question routes stay

### Requirement: Migration that drops the requests
The database migration that removes the agent requests SHALL drop their table
and its indexes, and keep every other row of the database.

#### Scenario: An upgrade of the last release
- **GIVEN** a database of the last release with pending and closed requests
- **WHEN** the daemon migrates it
- **THEN** the table and its indexes are gone and no other row is lost

### Requirement: Typed console input
Typed console input SHALL go to a pending permission, or else wait as a prompt.

#### Scenario: No pending permission
- **GIVEN** a session with no pending permission
- **WHEN** the user types input in the console
- **THEN** the input waits as a prompt

### Requirement: End of a turn
The end of a turn SHALL close nothing.

#### Scenario: A turn that ends
- **WHEN** a turn ends
- **THEN** the daemon closes no request

### Requirement: Request id of a prompt
The `user_prompt_submit` event SHALL carry no `request_id`.

#### Scenario: A prompt event
- **WHEN** a prompt is submitted
- **THEN** its `user_prompt_submit` event has no `request_id`

### Requirement: Kind of a prompt
No prompt SHALL have the kind `answer_delivery`.

#### Scenario: The prompts of a session
- **WHEN** a client reads the prompts of a session
- **THEN** none has the kind `answer_delivery`

### Requirement: Turn file of the last release
A relay turn file of the last release, whose prompt names the request that it
answered, SHALL still load.

#### Scenario: An old turn file
- **WHEN** the daemon reads a turn file of the last release
- **THEN** it loads

### Requirement: Status after an old request event
An `agent_request` or `agent_request.resolved` event that an older release left
in a session's history SHALL move neither status nor attention.

#### Scenario: An old event and its close
- **WHEN** the daemon reads an old `agent_request` event and its close
- **THEN** neither status nor attention moves

### Requirement: Console block of an old request event
The terminal console SHALL draw no block for an old `agent_request` or
`agent_request.resolved` event.

#### Scenario: A history with an old event
- **WHEN** the console shows a history with such an event
- **THEN** it draws no block for it

### Requirement: Items of the pull-request producer
The pull-request producer SHALL raise two kinds of item, each read off the last
fetch of a request rather than from a guess: a review request that nobody is
assigned to, and a thread that its keeping agent escalated (see "Item for an
escalated thread").

#### Scenario: The two kinds
- **GIVEN** a review request that nobody is assigned to, and an escalated thread
- **WHEN** a client reads the list
- **THEN** each has an item

#### Scenario: An unassigned review request
- **WHEN** a client renders its item
- **THEN** a toast titled "Review needed" names the request, its repository and
  its required action

#### Scenario: An escalated thread
- **WHEN** a client renders its item
- **THEN** a toast titled "Thread escalated" names the request, its repository
  and its required action
- **AND** the item renders as a recovery item, not as a task or a session row

#### Scenario: A session with no producer item
- **GIVEN** a session with a bare `waiting_user`, such as of a completed
  automated review
- **WHEN** a client renders the session
- **THEN** it raises no notification and no badge

#### Scenario: Repeated reads of one item
- **WHEN** repeated reads return the same item
- **THEN** one toast is raised, and a withdrawal raises none
- **AND** a later, different item on the same request raises its own

### Requirement: Request without evidence
A review request item SHALL NOT be raised for a request that is closed, merged,
back in draft, or that the last fetch has not read yet. Missing evidence
withholds the item, as it withholds a recovery item.

#### Scenario: A request that was not read
- **GIVEN** a request that the last fetch has not read
- **WHEN** a client reads the list
- **THEN** it has no review request item

### Requirement: Review request item
A `configuration` item SHALL be raised for every `reviewer` row that still asks
for the user's review (`review_requested`) and has no asked review of its own.
No session starts for such a request on its own any more
(`reviewing-a-request`), so a human has something to start by hand.

#### Scenario: A request with no asked review
- **GIVEN** a review request with no asked review of its own
- **WHEN** a client reads the list
- **THEN** a manual-start item names its repository

### Requirement: Request that recovery already carries
A request that the reviewer give-up item of recovery already carries SHALL raise
nothing more here. It is the same request as a different kind of "nobody handles
it", and a second item would only repeat the first item's fix.

#### Scenario: A given-up review request
- **GIVEN** a review request that recovery has given up on
- **WHEN** a client reads the list
- **THEN** it has only the recovery item

### Requirement: Ask on the row
A direct ask on the row, through `PUT .../pull-requests/{number}/ariadne-review`
(`reviewing-a-request`, "The ask route"), SHALL clear the item the moment the
row wants a session. The route is open to a review request as to a request of
the user's own.

#### Scenario: The row is asked
- **GIVEN** a review request with an item
- **WHEN** the user asks for a review on the row
- **THEN** the item is gone

#### Scenario: Two clients of the route
- **WHEN** the user runs `ariadne pr review` or selects Start review in the
  desktop panel
- **THEN** both reach the same route, for a review request as for the user's own

#### Scenario: A manual ask with no assignment
- **GIVEN** a request that GitHub assigns to nobody
- **WHEN** the user asks for a review by hand
- **THEN** a review starts, and Ariadne invents no assignment
- **AND** a withdrawn assignment does not stop the manual session

### Requirement: Withdrawn ask
When that ask stops (`asked: false`) and the request still asks for the user's
review on the forge's side, the item SHALL come back, since nobody is assigned
to it again.

#### Scenario: The ask is stopped
- **GIVEN** a review request that was asked on its row
- **WHEN** the user stops the ask while the forge still asks for the review
- **THEN** the item is back

### Requirement: Since of a review request item
The `since` of the item SHALL be the row's own `created_at`. A review request
gets its row the moment the first fetch finds it (`reviewing-a-request`, "Review
request alone starts nothing"), which is also the moment that nobody was yet
assigned to it.

#### Scenario: A new review request
- **WHEN** a client reads the item of a review request
- **THEN** its `since` is the creation time of its row

### Requirement: Request that is ready to merge
A request that is ready to merge SHALL raise no item. The merge is the user's
step on the forge.

#### Scenario: A kept request that is ready
- **GIVEN** a kept request with successful checks, a clean merge state and no
  open comment
- **WHEN** a client reads the list
- **THEN** it has no item for the request

### Requirement: Use of the readiness evidence
The daemon SHALL read readiness evidence for draft promotion alone
(`pull-requests`, "Draft marked ready from evidence").

#### Scenario: A ready request that is no draft
- **WHEN** the daemon reads the readiness evidence of a request
- **THEN** it uses it only to promote a draft

### Requirement: Source of mergeable
`mergeable` SHALL be read off the forge's own mergeability for the head, never
derived from `checks` or `review_decision`, and each state is read by its own
documented meaning rather than guessed from its name.

#### Scenario: Only the mergeability changes
- **WHEN** a fetch changes only the mergeability of a request, in either
  direction
- **THEN** the daemon publishes `pull_requests_changed`
- **AND** an unchanged fetch after it publishes nothing

### Requirement: Merge state of GitHub
The reading of GitHub's `mergeStateStatus` SHALL follow this table:

```
CLEAN              clean
HAS_HOOKS          clean   "mergeable with passing commit status and
                           pre-receive hooks"
UNSTABLE           clean   "mergeable with non-passing commit status"
UNKNOWN, no field  unknown
BEHIND             behind  for the news of the keeper (pull-requests, "Behind
                   state on GitHub")
BLOCKED, DIRTY     blocked

`checks` is the daemon's own gate on a passing commit status, so to read
UNSTABLE as clean never lets a non-passing check through on its own.
https://docs.github.com/en/graphql/reference/enums#mergestatestatus
```

#### Scenario: Each documented state
- **WHEN** the daemon reads each `mergeStateStatus` value
- **THEN** it gives the value of the table by the documented meaning

#### Scenario: A read with no merge state
- **WHEN** a forge read names no `mergeStateStatus`
- **THEN** `mergeable` is `unknown`

### Requirement: Draft evidence
Draft evidence SHALL follow "Clean evidence of a draft" in `pull-requests`.

#### Scenario: A draft request
- **WHEN** the daemon reads the evidence of a draft request
- **THEN** it applies the rule of draft promotion

### Requirement: Unknown mergeability
`unknown` SHALL never be read as `clean`: draft promotion answers for a
confirmed mergeability, not for one that is not evaluated.

#### Scenario: An unevaluated request
- **GIVEN** a request whose mergeability is `unknown`
- **WHEN** draft promotion reads it
- **THEN** it does not count the request as clean

### Requirement: Item for an escalated thread
An `unknown` item SHALL be raised for each thread that the request's keeping
agent or its review session escalated with `escalate_comment` (`pull-requests`,
"Escalation tool", `reviewing-a-request`, "Comments a review session
escalates").

#### Scenario: Two escalated threads
- **GIVEN** a request with two escalated threads
- **WHEN** a client reads the list
- **THEN** each thread has its own item

### Requirement: Seat of an escalation
The escalation item SHALL be the same whichever seat escalated.

#### Scenario: A review session escalates
- **WHEN** a review session escalates a thread that its review opened
- **THEN** the item has the same summary, action, target and dating as for a
  keeper
- **AND** it clears the same way

### Requirement: One item for each thread
Two escalated comments of one thread SHALL be one item.

#### Scenario: Two comments at the same time
- **GIVEN** two escalated comments of one thread with the same time
- **WHEN** a client reads the list
- **THEN** the thread has one item

#### Scenario: A dismissal of the item
- **GIVEN** two escalated comments of one thread with the same time
- **WHEN** the user dismisses the item
- **THEN** the whole thread is hidden

### Requirement: Name of a thread item
The latest escalation of the thread SHALL name the item.

#### Scenario: A second escalation
- **GIVEN** a thread with an escalation item
- **WHEN** a later comment of the thread is escalated
- **THEN** the item names that latest escalation

### Requirement: Stamp of an escalation
The store SHALL stamp each escalation of a request later than every earlier one,
by a millisecond where the clock has not moved.

#### Scenario: Two escalations in one millisecond
- **WHEN** the store records two escalations while the clock has not moved
- **THEN** the second stamp is one millisecond later

### Requirement: Content of an escalation item
The escalation item SHALL have these fields:

```
id               pull_request:escalated:<request id>:<comment id> of the
                 latest escalation
summary          the request, then the thread by its path (or "the
                 conversation" for an `ic-` comment) and the first line of the
                 thread's first comment, then the agent's reason
required_action  "Answer or resolve the thread on the forge."
target           the request
since            the mark's `escalated_at`
```

#### Scenario: An escalated thread on a file
- **GIVEN** an escalated thread with a path
- **WHEN** a client reads its item
- **THEN** the summary names the request, the path, the first line of the first
  comment and the reason
- **AND** the target is the request and the `since` is the time of the
  escalation

### Requirement: Clear of an escalation item
The item SHALL clear when the forge reports the thread resolved, or when the
last read holds a comment in the thread later than the newest one that the
thread held at its latest escalation (the mark's `escalated_after`). A reply
made before the escalation does not clear it, and a comment at the same time is
not later.

#### Scenario: A later comment or a resolve
- **GIVEN** an escalation item
- **WHEN** a later comment comes in the thread, or the forge resolves it
- **THEN** the item clears

#### Scenario: A reply before the escalation
- **GIVEN** a reply that was made before the escalation
- **WHEN** a client reads the list
- **THEN** the item stays

### Requirement: Escalation of a closed request
A merged or closed request SHALL raise no escalation item, and nor does a
comment that the last read no longer holds.

#### Scenario: A closed request
- **GIVEN** a closed request with an escalated thread
- **WHEN** a client reads the list
- **THEN** it has no escalation item

### Requirement: Item for an open question
The question producer SHALL raise one item for each question that an agent asks
with its own tool (`acp-runtime`, "Question of an agent") and waits on.

#### Scenario: An open question
- **GIVEN** an agent that waits on a question
- **WHEN** a client reads the list
- **THEN** one item is on the console of its session

### Requirement: Source of the questions
The producer SHALL read the open questions of the runtime, not a table.

#### Scenario: A question of a live runtime
- **WHEN** the runtime holds an open question
- **THEN** the producer raises its item from the runtime

### Requirement: Content of a question item
A question item SHALL have these fields:

```
id               question:<question id>
producer         agent_request
reason           unknown
summary          the first line of the agent's message, cut at 200 characters
required_action  "Answer the question in the agent's console."
since            the question's `created_at`
target           the console of its session
```

#### Scenario: A long first line
- **GIVEN** a question whose first line has more than 200 characters
- **WHEN** a client reads the item
- **THEN** the summary is cut at 200 characters

### Requirement: End of a question item
The question item SHALL go when the question closes.

#### Scenario: A closed question
- **GIVEN** an item of an open question
- **WHEN** the question closes
- **THEN** the item goes

### Requirement: Question of a dead or inactive session
A session that is not live, or whose work is not active, SHALL raise no question
item.

#### Scenario: A dead session
- **GIVEN** an open question of a session that is not live
- **WHEN** a client reads the list
- **THEN** it has no item for the question

### Requirement: No second item for a question
A session with an open question SHALL raise no second item for it: a question
asks nothing that the attention reason of the session says.

#### Scenario: An open question
- **GIVEN** a session that waits on a question
- **WHEN** a client reads the list
- **THEN** the question has one item only

### Requirement: Dismissal of one occurrence
`POST /v1/attention/{id}/dismiss` SHALL hide the current occurrence of the item
and return 204.

#### Scenario: Dismissal of a permission
- **GIVEN** a waiting permission item
- **WHEN** the user dismisses it
- **THEN** the item is hidden
- **AND** a new prompt brings an item back

### Requirement: Dismissal of an absent item
`POST /v1/attention/{id}/dismiss` SHALL return 404 for an absent item.

#### Scenario: An unknown id
- **WHEN** a client dismisses an item that is not in the list
- **THEN** the daemon answers 404

### Requirement: Clients of the dismissal
`ariadne attention dismiss <item-id>` and each popover or drawer row SHALL use
this operation.

#### Scenario: A row of the popover
- **WHEN** the user dismisses a row in the popover or the drawer
- **THEN** the client calls the dismiss route for that item

### Requirement: Encoding of the item id
A client SHALL encode the item ID as one path segment, also a slash in the model
name of a quota item.

#### Scenario: A model name with a slash
- **WHEN** the user dismisses a quota item whose model name has a slash
- **THEN** the ID goes as one path segment and the dismissal works

### Requirement: Dismissal changes no work
Dismissal SHALL never answer a pending question, approve a permission, or change
work.

#### Scenario: A dismissed permission
- **GIVEN** a pending permission
- **WHEN** the user dismisses its item
- **THEN** the permission is still pending

### Requirement: Stored facts of a dismissal
SQLite SHALL store the source revisions and the sorted affected identities of a
dismissed occurrence.

#### Scenario: A dismissed group
- **WHEN** the user dismisses a grouped item
- **THEN** the store has its source revisions and its sorted affected identities

### Requirement: Dismissals after a restart
Dismissals SHALL survive daemon restarts.

#### Scenario: A reopened database
- **GIVEN** a dismissed item
- **WHEN** the daemon reopens the database
- **THEN** the item stays dismissed

### Requirement: Shrinking dismissed group
A shrinking group SHALL stay hidden while its remaining members retain their
dismissed source revisions.

#### Scenario: A member leaves
- **GIVEN** a dismissed group
- **WHEN** one member recovers and the daemon restarts
- **THEN** the group stays hidden

### Requirement: Return of a dismissed group
Returning recovered work SHALL have a new revision and resurface the group, as
does newly affected work.

#### Scenario: Another task joins
- **GIVEN** a dismissed group
- **WHEN** another task joins it
- **THEN** the group comes back

#### Scenario: A recovered member returns
- **GIVEN** a dismissed group whose member recovered, with no read of the list
  in between
- **WHEN** that member is affected again
- **THEN** the group comes back

### Requirement: Extent of a dismissal
The dismissal SHALL cover only the members and the revisions that the user
dismissed.

#### Scenario: A new member
- **GIVEN** a dismissed group
- **WHEN** a member comes that the user did not dismiss
- **THEN** the dismissal does not cover it

### Requirement: Missing items and dismissals
Missing items SHALL never erase dismissals: a cold forge cache or an incomplete
read cannot prove that a cause cleared.

#### Scenario: A cold forge cache
- **GIVEN** a dismissed review request
- **WHEN** the daemon reads the list with a cold forge cache
- **THEN** the dismissal stays

### Requirement: Collection during reconciliation
The scheduler SHALL also collect attention during reconciliation.

#### Scenario: No client read
- **WHEN** the scheduler reconciles and no client reads the list
- **THEN** the daemon collects the attention items

### Requirement: Change of the source revisions
Source revisions SHALL change transactionally with relevant source mutations.

#### Scenario: A source mutation
- **WHEN** a relevant source mutation commits
- **THEN** its source revision changes in the same transaction

### Requirement: Eligibility changes of forge reads
Forge reads SHALL record changes of attention eligibility.

#### Scenario: A request that stops being eligible
- **GIVEN** a dismissed review request
- **WHEN** a forge read finds it not eligible and a later one finds it eligible,
  with no client read in between
- **THEN** the reminder returns

### Requirement: Return without a client read
The clearing and the return of an occurrence SHALL require no client read in
between.

#### Scenario: Work that recovers and returns
- **GIVEN** a dismissed item
- **WHEN** its work recovers and returns with no read of the list in between
- **THEN** the item is in the list again

### Requirement: Occurrence identity
`occurrence` SHALL carry the identity of the occurrence to notification
consumers.

#### Scenario: A new occurrence
- **WHEN** an item clears and comes back
- **THEN** its `occurrence` differs, and Desktop can announce it

### Requirement: Separate pull-request revisions
Pull-request reviewer recovery, keeper recovery, review requests and each
escalated thread SHALL have separate source revisions.

#### Scenario: Two causes of one request
- **GIVEN** a request with a review request item and a keeper blocker
- **WHEN** one of the causes changes
- **THEN** only the revision of that cause moves

### Requirement: Change to another cause
A change to one cause SHALL NOT restore the dismissed reminder of another cause.

#### Scenario: A keeper failure
- **GIVEN** a dismissed reviewer blocker or a dismissed review request
- **WHEN** the keeper of the request fails
- **THEN** the dismissed reminder stays hidden

#### Scenario: A reviewer failure
- **GIVEN** a dismissed keeper blocker
- **WHEN** the reviewer of the request fails
- **THEN** the dismissed reminder stays hidden

### Requirement: Migration of the cause revisions
The database upgrade that splits the pull-request causes SHALL start each
revision at the previous shared value, so existing occurrences and dismissals
are preserved. A reversal of the addition on a populated database removes the
four new rules that move a revision, and the revision rows of the pull-request
causes.

#### Scenario: A populated database
- **GIVEN** a database with occurrences, dismissals and work
- **WHEN** the upgrade runs
- **THEN** the occurrences, dismissals and work are preserved

#### Scenario: A reversal of the addition
- **GIVEN** a populated database copy
- **WHEN** the addition is reversed
- **THEN** the four new rules and the revision rows of the pull-request causes
  are gone
- **AND** the existing work is preserved

### Requirement: Legacy revisions
The database upgrade that splits the pull-request causes SHALL retain the legacy
revisions, and the rule that moves them, for compatibility.

#### Scenario: The upgraded database
- **WHEN** the upgrade has run
- **THEN** the legacy revisions are still there and still move

### Requirement: Revision of an escalated comment
The database migration of the escalated comments SHALL keep the revision
`pull_request:escalated:<request id>:<comment id>` for each escalated comment.

#### Scenario: An escalated comment
- **WHEN** a comment is escalated
- **THEN** the store keeps a revision for that comment

### Requirement: Write that moves a comment revision
A write of the mark's `escalated_at` SHALL move the revision of its comment.

#### Scenario: A new escalation
- **WHEN** the store writes `escalated_at` of a comment
- **THEN** the revision of that comment moves

### Requirement: Dismissal of one thread
A dismissal of one escalated thread SHALL NOT hide another thread.

#### Scenario: Two escalated threads
- **GIVEN** two escalated threads
- **WHEN** the user dismisses one
- **THEN** the other stays in the list

### Requirement: Dismissal of another cause
No dismissal of another cause SHALL hide the item of an escalated thread.

#### Scenario: A dismissed review request
- **GIVEN** a request with a dismissed item of another cause
- **WHEN** a thread of it is escalated
- **THEN** the thread item is in the list

### Requirement: New escalation of a dismissed thread
A new escalation of a dismissed thread SHALL show it again.

#### Scenario: A dismissed thread
- **GIVEN** a dismissed thread that had two escalated comments
- **WHEN** the thread is escalated again
- **THEN** one item comes back

### Requirement: Attention change event
`attention_changed` SHALL invalidate attention queries and the watch output of
the CLI.

#### Scenario: A change event
- **WHEN** an `attention_changed` event comes
- **THEN** Desktop invalidates its attention queries of that host
- **AND** the CLI watch output updates

### Requirement: Warning of an incomplete read
During an incomplete read, Desktop SHALL show the existing warning.

#### Scenario: An incomplete read
- **WHEN** a read is incomplete
- **THEN** Desktop shows the warning

### Requirement: Rows of a missing read
A missing or failed read SHALL supply no additional rows or board badges.

#### Scenario: A failed read
- **WHEN** the attention read fails
- **THEN** Desktop adds no row and no badge
- **AND** dismissed items stay absent, also from task and goal badges
- **AND** items that a read returned stay, with the warning

### Requirement: Toast of a removed item
A removed item SHALL lose its toast, also during an incomplete read.

#### Scenario: An item that an incomplete read omits
- **GIVEN** a toast of an item
- **WHEN** an incomplete read omits the item
- **THEN** the toast is removed and its action with it

### Requirement: Notification history
The notification history SHALL wait for a complete read, so a temporary omission
cannot announce an old occurrence again.

#### Scenario: A temporary omission
- **GIVEN** an item that an incomplete read omits and a later read returns
- **WHEN** the later complete read comes
- **THEN** the old occurrence is not announced again

### Requirement: Targets of recovery rows
Recovery SHALL remain visible with goal, task, pull request or settings targets.

#### Scenario: Recovery of a dead orchestrator
- **GIVEN** a given-up goal with no alarm session
- **WHEN** a client reads the item
- **THEN** its target is the goal

### Requirement: Console links of recovery rows
Recovery rows SHALL offer no dead console links.

#### Scenario: A recovery row of a dead session
- **WHEN** a client shows a recovery row whose session is dead
- **THEN** the row has no console link to it

### Requirement: Item after a planning turn
The planning producer SHALL raise at most one item for the console of a planning
orchestrator after its normal completed turn.

#### Scenario: A normal turn in planning
- **GIVEN** a planning orchestrator
- **WHEN** its turn completes normally
- **THEN** the list has at most one item for its console

### Requirement: Turn that raises no planning item
A cancelled or failed turn SHALL raise no planning item, and nor does another
seat or an orchestrator outside planning.

#### Scenario: A failed turn
- **WHEN** a turn of a planning orchestrator fails or is cancelled
- **THEN** it raises no item

#### Scenario: Another seat
- **WHEN** a task agent ends its turn
- **THEN** it raises no planning item

### Requirement: End of a planning item
The start of the next turn SHALL clear the item, as does leaving planning.

#### Scenario: A new turn
- **GIVEN** a planning item
- **WHEN** the next turn starts
- **THEN** the item is gone

#### Scenario: Planning ends
- **GIVEN** a planning item
- **WHEN** the goal leaves planning
- **THEN** the item is gone

### Requirement: Plan-ready item
Where the last plan document that the orchestrator wrote has no problems
(`plan-documents`), the item SHALL be `plan_ready:<session>`. Its summary says
that the plan is ready for the user's review. Its action names the Plan tab and
the approval.

#### Scenario: A turn that wrote a good plan
- **GIVEN** a planning turn that wrote a plan with no problems
- **WHEN** the turn completes
- **THEN** the list asks for the review of the plan

#### Scenario: A plan with a problem
- **GIVEN** a planning turn that left a problem in the plan
- **WHEN** the turn completes
- **THEN** no item asks for the review: the last document of the orchestrator
  decides

### Requirement: Question in a plan-ready turn
A question in the turn SHALL NOT suppress the plan-ready item.

#### Scenario: A turn with a question
- **GIVEN** a plan with no problems and a turn that opened a question
- **WHEN** the turn completes
- **THEN** the plan-ready item is there

### Requirement: User save after a plan-ready turn
A later save of the user SHALL NOT change the plan-ready item.

#### Scenario: A save by the user
- **GIVEN** a plan-ready item
- **WHEN** the user saves the plan document
- **THEN** the item stays as it was

### Requirement: Planning-input item
Otherwise the item SHALL be `planning_input:<session>`, where the turn opened no
question. The summary says that the orchestrator may have asked in text. The
action tells the user to answer in its console.

#### Scenario: A turn with no question
- **GIVEN** a planning turn with no good plan and no question
- **WHEN** the turn completes
- **THEN** the list asks for console input

#### Scenario: A turn with a question
- **GIVEN** a planning turn with no good plan that opened a question
- **WHEN** the turn completes
- **THEN** it raises no planning-input item

### Requirement: Records that the planning producer reads
The producer SHALL read the recorded prompt, question and stop events, and the
plan document.

#### Scenario: A restart after a turn
- **GIVEN** a recorded planning turn
- **WHEN** the producer reads the list
- **THEN** it raises the item from the recorded events and the plan document

### Requirement: Text of a planning turn
The planning producer SHALL never inspect the text of a turn.

#### Scenario: A question in plain text
- **GIVEN** a turn whose text asks a question, with no question tool call
- **WHEN** the turn completes
- **THEN** the item does not depend on the text

### Requirement: Automatic prompt of planning
The planning producer SHALL never send an automatic prompt. "Idle planning
orchestrator" in `scheduler-attention-and-watchdogs` holds the separate
prohibition on a nudge of an idle planning orchestrator by the scheduler.

#### Scenario: An idle planning orchestrator
- **WHEN** a planning orchestrator goes idle
- **THEN** the producer sends it no prompt

### Requirement: Goal-done item
The goal-done producer SHALL raise one item for an active goal whose tasks are
all finished or cancelled, after the daemon sent "Every task is done" and its
three repeats (`scheduler-attention-and-watchdogs`, "Repeat of the done
message") and one more goal-done repeat interval passed.

#### Scenario: A goal left open
- **GIVEN** an active goal with every task done and the three repeats sent
- **WHEN** one more repeat interval passes
- **THEN** the goal has the item

#### Scenario: A running orchestrator
- **GIVEN** the same goal while its orchestrator runs
- **WHEN** the interval passes
- **THEN** the item appears, with no idle orchestrator

### Requirement: Content of the goal-done item
The item SHALL be produced by `recovery` with the cause `unknown` and target the
goal. It says that every task is done and the goal is still open. Its action
tells the user to write to the orchestrator console or to complete the goal.

#### Scenario: The text of the item
- **WHEN** a client reads the goal-done item
- **THEN** it has the producer `recovery`, the cause `unknown`, the goal target,
  that summary and that action

### Requirement: End of the goal-done item
The item SHALL go when the goal leaves `active`, or when a task of the goal is
no longer finished or cancelled.

#### Scenario: The goal is completed
- **GIVEN** a goal-done item
- **WHEN** the goal is completed
- **THEN** the item goes

#### Scenario: A task is open again
- **GIVEN** a goal-done item
- **WHEN** a task of the goal is open again
- **THEN** the item goes

### Requirement: Goal-done mark after a restart
The daemon SHALL keep the goal-done mark in memory, so a restart counts the
intervals again.

#### Scenario: A restart
- **GIVEN** a goal whose repeats ran before a restart
- **WHEN** the daemon restarts
- **THEN** it counts the intervals again

### Requirement: Work of an affected session
A session subject of an attention item SHALL identify its task with `task_id`, or its goal with `goal_id` where it belongs to a goal alone.

#### Scenario: An agent asks a question about a task
- **WHEN** the attention item for the question names the session
- **THEN** the affected session carries the ID of its task
