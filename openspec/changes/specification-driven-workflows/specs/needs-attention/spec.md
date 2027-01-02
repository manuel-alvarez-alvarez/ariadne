# Spec Delta

## RENAMED Requirements

- FROM: `### Requirement: Claim of a goal attention delivery`
- TO: `### Requirement: Claim of an attention delivery`

## ADDED Requirements

### Requirement: Item for a task that waits for its approval
The approval producer SHALL raise one item for each task that waits for the
approval of the user (`workflows`, "Wait for the approval"). The item names the
task and its step, and it targets the task. Its summary is the first line of the
report of the agent that completed the step.

#### Scenario: A passed review of a specification
- **GIVEN** a task whose agent of `review-spec` completed the step with the
  report `The specification holds`
- **WHEN** a client reads the list
- **THEN** one item names the task and `review-spec`, with that line as its
  summary

#### Scenario: An approval
- **GIVEN** a task with that item
- **WHEN** the user approves the step
- **THEN** the item goes away

#### Scenario: A send back
- **GIVEN** a task with that item
- **WHEN** the user sends the step back with a note
- **THEN** the item goes away

#### Scenario: A cancelled task
- **WHEN** the user cancels a task that waits for its approval
- **THEN** it raises no item

### Requirement: Records that the approval producer reads
The approval producer SHALL read the tasks and their transitions alone
(`workflows`, "Record of an approval"), so its items are the same after a
restart of the daemon, and no mark of a session decides them.

#### Scenario: A restart
- **GIVEN** a task that waits for its approval
- **WHEN** the daemon restarts and a client reads the list
- **THEN** the item is there, with the same summary

### Requirement: No item for a task that waits for its subtasks
A task that waits for its subtasks SHALL raise no item by itself. Each subtask
raises its own items, and the daemon moves the task when each subtask is
`finished` or `cancelled`.

#### Scenario: Subtasks under way
- **GIVEN** a task that waits for three `in_progress` subtasks
- **WHEN** a client reads the list
- **THEN** the task has no item

#### Scenario: The last subtask lands
- **WHEN** the last subtask of a task finishes
- **THEN** no item asks the user to close anything, and the task is on its next
  step

### Requirement: Failed task with no automatic answer
A failed task with no parent, and a failed subtask whose parent does not wait
for its subtasks on the fan-out step of that subtask, SHALL count as answered
outright, because nothing automatic is coming either way.

#### Scenario: A task with no parent
- **GIVEN** a failed task with no parent
- **WHEN** a client reads the list
- **THEN** the task has an item

#### Scenario: A parent on another step
- **GIVEN** a failed subtask whose parent went from `plan` back to `review-spec`
- **WHEN** a client reads the list
- **THEN** the subtask has an item

#### Scenario: A failed parent
- **GIVEN** a failed subtask of a `failed` task
- **WHEN** a client reads the list
- **THEN** the subtask has an item, and so has its parent

### Requirement: Give-up mark of an orchestrator
For every other failed subtask, the producer SHALL read the give-up mark that
the parent task holds for its orchestrator. The mark alone counts as answered,
with or without an orchestrator session at that moment. A subtask whose
orchestrator can still be relaunched does not count as answered.

#### Scenario: A dead orchestrator that is not given up
- **GIVEN** a failed subtask whose failure is not confirmed, and a dead
  orchestrator that the daemon can still relaunch
- **WHEN** a client reads the list
- **THEN** the failed subtask raises no item

#### Scenario: A given-up orchestrator
- **GIVEN** a task that waits for its subtasks, with a failed subtask, whose
  give-up mark is set
- **WHEN** a client reads the list
- **THEN** the failed subtask raises its item
- **AND** the give-up of the orchestrator raises a second, independent item
  beside it

### Requirement: Item for a given-up orchestrator of a waiting task
Every task that waits for its subtasks and whose orchestrator has been given up
on SHALL raise one item. The task keeps its wait, and each subtask runs on. A
task that no longer waits for its subtasks raises none, whatever the mark still
says.

#### Scenario: A waiting task
- **GIVEN** a task that waits for its subtasks, with no failed subtask, whose
  orchestrator was given up on
- **WHEN** a client reads the list
- **THEN** the task has its own `unknown` item, also where `disconnected` is
  raised on the alarm row
- **AND** the task still waits, and its `in_progress` subtasks still run

#### Scenario: The subtasks end
- **GIVEN** that task
- **WHEN** its last subtask finishes
- **THEN** the task is on its next step, and the item goes away

#### Scenario: A cancelled task
- **GIVEN** a cancelled task with a give-up mark
- **WHEN** a client reads the list
- **THEN** it raises nothing
- **AND** the mark stays as history

### Requirement: Queue key after the confirmation of an attention delivery
A confirmation of an attention delivery SHALL still take its key off the
launch's queue of messages, as for every other kind of delivery, whether or not
the store write succeeds. The key's only job was the one attempt in flight, and
after the turn no attempt is left for it to protect.

```
A key kept past its confirmation would suppress a second stall warning with the
same empty list of failed tasks, or the same task that stalls again.
```

#### Scenario: Two stall warnings
- **GIVEN** a stall warning of one subtask that was confirmed
- **WHEN** another subtask of the same parent stalls
- **THEN** the second warning still goes to the orchestrator

#### Scenario: A second stall of one task
- **GIVEN** a task whose first stall cleared
- **WHEN** the task stalls again
- **THEN** the orchestrator is told again

## MODIFIED Requirements

### Requirement: Item for a failed task
Every `failed` subtask whose orchestrator has already had its say SHALL raise an
item, and so does every `failed` task that no orchestrator will answer (see
"Failed task with no automatic answer"). `failed` is terminal: nothing in the
scheduler starts the agent of a failed task again. The orchestrator is told of
the failure (`scheduler-attention-and-watchdogs`, "Orchestrator of decisions").

#### Scenario: A failed task with an answered orchestrator
- **GIVEN** a failed subtask whose failure the orchestrator has answered
- **WHEN** a client reads the list
- **THEN** the subtask has an item

### Requirement: Evidence of the orchestrator's answer
Whether the orchestrator has answered SHALL be read from evidence tied to
exactly this occurrence of this subtask's failure: its id and the id of the
record of the status change that most recently moved it to `failed`. It has
answered once this exact pair is in the confirmed list of the parent task.

#### Scenario: Another failure was confirmed
- **GIVEN** a parent task with a confirmed turn about a different failure
- **WHEN** a client reads the list
- **THEN** the failed subtask still waits and raises no item

### Requirement: Record of a confirmed failure
The daemon SHALL write that exact pair into the parent task's list of answered
failures only once that one prompt's own `session/prompt` call returns: the turn
that carried it, confirmed from the delivery that completed, not inferred from
any session that reaches `stop`.

#### Scenario: A turn that still runs
- **GIVEN** a turn of the orchestrator on the failure that is still under way
- **WHEN** a client reads the list between the delivery and the end of the turn
- **THEN** the failed task raises no item

### Requirement: Turn that carried no failure
An unrelated turn that lands on the same session first, whatever it carried,
SHALL write nothing here. Only a completed delivery of the attention prompt of
the orchestrator ever does.

#### Scenario: An unrelated turn ends
- **WHEN** a turn that carried no attention prompt ends
- **THEN** the confirmed list does not change

### Requirement: Claim of an attention delivery
A delivery of the attention prompt of an orchestrator SHALL claim nothing in the
store ahead of its write, so a write that fails leaves it nothing of its own to
release there.

#### Scenario: A write that fails
- **GIVEN** a delivery of that attention prompt whose write fails
- **WHEN** the connection releases the claims that it did not write
- **THEN** it releases nothing in the store for that delivery
- **AND** no failure counts as confirmed

### Requirement: Condition to skip a resend
The scheduler SHALL skip a resend only where its in-memory record and the
persisted confirmed list agree: the pair of every task that is failed now is
already in the list of the parent task.

#### Scenario: A told failure that is not confirmed
- **GIVEN** a situation in the in-memory record whose pair is not in the
  confirmed list
- **WHEN** the scheduler reconciles
- **THEN** it sends the failure again

### Requirement: Fresh read of the confirmed list
The scheduler SHALL read the confirmed list fresh every time that it checks it,
never from the task record that it read at the start of its pass. That copy is
older than awaits long enough, under load, for the turn to confirm in the
meantime. A stale answer would hand off the same failure a second time.

#### Scenario: A pass that started before the confirmation
- **GIVEN** a pass that read the parent task before the turn confirmed the
  failure
- **WHEN** the confirmation lands before the pass reads the list
- **THEN** it does not tell the orchestrator that failure again

### Requirement: Stamp of the give-up mark
The give-up mark of an orchestrator SHALL be stamped on its task only while that
task waits for its subtasks: once the spawn-retry budget of the orchestrator
runs out, or by the watchdog's exhausted-relaunch decision for it. The task does
not fail for it. Before the pass of its step, an orchestrator that cannot start
fails its task, as each other step agent does, and no mark is stamped.

#### Scenario: An orchestrator that dies at each start
- **GIVEN** a task that waits for its subtasks
- **WHEN** its orchestrator dies the moment that it starts, until its
  spawn-retry budget runs out
- **THEN** the task gets the give-up mark, and it still waits

#### Scenario: An orchestrator that stays silent
- **GIVEN** a task that waits for its subtasks
- **WHEN** its orchestrator stays silent through every relaunch
- **THEN** the task gets the give-up mark

#### Scenario: An orchestrator before the pass
- **GIVEN** a task on `plan` whose orchestrator has not passed the step
- **WHEN** the spawn-retry budget of the orchestrator runs out
- **THEN** the task is `failed`, and it has no give-up mark

### Requirement: Wedged process of a given-up session
The watchdog's exhausted-relaunch decision for a taskless session, and for the
orchestrator of a task that waits for its subtasks, SHALL leave the wedged
process alive rather than kill it.

#### Scenario: The last relaunch is spent
- **WHEN** the watchdog gives up on a wedged orchestrator of a task that waits
  for its subtasks
- **THEN** the process of the session stays alive

### Requirement: Give-up item beside a failed task
The item of a given-up orchestrator SHALL be raised beside the item of a failed
subtask, not instead of it. They are two problems with two different required
actions: each names its own subject, the subtask or its parent, and its own
action. The subtask's item carries no "resume it" action for this one to be
dropped for.

#### Scenario: A failed task and a given-up orchestrator
- **GIVEN** a failed subtask of a task whose orchestrator was given up on
- **WHEN** a client reads the list
- **THEN** the list has both items

### Requirement: Content of an orchestrator give-up item
The item of a given-up orchestrator SHALL name the task that waits and target
that task. Its summary carries the spawn-retry budget spent and the alarm
session's own last `session.error`, where it reported one.

#### Scenario: A session with an error
- **GIVEN** a given-up orchestrator whose session reported a `session.error`
- **WHEN** a client reads the item
- **THEN** the target is the task
- **AND** the summary has the spent budget and that error

### Requirement: Complete producers
The session producer, the approval producer and the pull-request producer SHALL
be complete producers.

#### Scenario: A read of the list
- **WHEN** a session needs a permission, a task waits for its approval and a
  thread is escalated
- **THEN** the list has an item of each of the three

### Requirement: No request of the user
Ariadne SHALL hold no `wait_for_user` request. An agent asks the user with its
own question tool (`acp-runtime`, "Question of an agent", see "Item for an open
question").

#### Scenario: The MCP tools
- **WHEN** a seat reads its MCP tools and session texts
- **THEN** no tool raises a request (`mcp-tool-surface`, "No shipped text names
  a removed tool") and no text names one
- **AND** a call of a tool that left is refused
- **AND** each seat is told when to ask by its session rules
  (`mcp-tool-surface`, "Question rule by seat")

## REMOVED Requirements

### Requirement: Item after a planning turn
**Reason**: No planning turn exists. The agent of `specify` asks the user with
its question tool, and the task then waits for the approval of the user at the
gate of `review-spec`.
**Migration**: An open question raises its own item (see "Item for an open
question"), and a task that waits for its approval raises one (see "Item for a
task that waits for its approval").

### Requirement: Turn that raises no planning item
**Reason**: No planning turn exists. The agent of `specify` asks the user with
its question tool, and the task then waits for the approval of the user at the
gate of `review-spec`.
**Migration**: An open question raises its own item (see "Item for an open
question"), and a task that waits for its approval raises one (see "Item for a
task that waits for its approval").

### Requirement: End of a planning item
**Reason**: No planning turn exists. The agent of `specify` asks the user with
its question tool, and the task then waits for the approval of the user at the
gate of `review-spec`.
**Migration**: An open question raises its own item (see "Item for an open
question"), and a task that waits for its approval raises one (see "Item for a
task that waits for its approval").

### Requirement: Plan-ready item
**Reason**: No planning turn exists. The agent of `specify` asks the user with
its question tool, and the task then waits for the approval of the user at the
gate of `review-spec`.
**Migration**: An open question raises its own item (see "Item for an open
question"), and a task that waits for its approval raises one (see "Item for a
task that waits for its approval").

### Requirement: Question in a plan-ready turn
**Reason**: No planning turn exists. The agent of `specify` asks the user with
its question tool, and the task then waits for the approval of the user at the
gate of `review-spec`.
**Migration**: An open question raises its own item (see "Item for an open
question"), and a task that waits for its approval raises one (see "Item for a
task that waits for its approval").

### Requirement: User save after a plan-ready turn
**Reason**: No planning turn exists. The agent of `specify` asks the user with
its question tool, and the task then waits for the approval of the user at the
gate of `review-spec`.
**Migration**: An open question raises its own item (see "Item for an open
question"), and a task that waits for its approval raises one (see "Item for a
task that waits for its approval").

### Requirement: Planning-input item
**Reason**: No planning turn exists. The agent of `specify` asks the user with
its question tool, and the task then waits for the approval of the user at the
gate of `review-spec`.
**Migration**: An open question raises its own item (see "Item for an open
question"), and a task that waits for its approval raises one (see "Item for a
task that waits for its approval").

### Requirement: Records that the planning producer reads
**Reason**: No planning turn exists. The agent of `specify` asks the user with
its question tool, and the task then waits for the approval of the user at the
gate of `review-spec`.
**Migration**: An open question raises its own item (see "Item for an open
question"), and a task that waits for its approval raises one (see "Item for a
task that waits for its approval").

### Requirement: Text of a planning turn
**Reason**: No planning turn exists. The agent of `specify` asks the user with
its question tool, and the task then waits for the approval of the user at the
gate of `review-spec`.
**Migration**: An open question raises its own item (see "Item for an open
question"), and a task that waits for its approval raises one (see "Item for a
task that waits for its approval").

### Requirement: Automatic prompt of planning
**Reason**: No planning turn exists. The agent of `specify` asks the user with
its question tool, and the task then waits for the approval of the user at the
gate of `review-spec`.
**Migration**: An open question raises its own item (see "Item for an open
question"), and a task that waits for its approval raises one (see "Item for a
task that waits for its approval").

### Requirement: Goal-done item
**Reason**: No goal is left open. The daemon ends a fan-out step when each
subtask is `finished` or `cancelled`, so nobody has to close anything.
**Migration**: See "No item for a task that waits for its subtasks", and
`workflows`, "End of a fan-out step".

### Requirement: Content of the goal-done item
**Reason**: No goal is left open. The daemon ends a fan-out step when each
subtask is `finished` or `cancelled`, so nobody has to close anything.
**Migration**: See "No item for a task that waits for its subtasks", and
`workflows`, "End of a fan-out step".

### Requirement: End of the goal-done item
**Reason**: No goal is left open. The daemon ends a fan-out step when each
subtask is `finished` or `cancelled`, so nobody has to close anything.
**Migration**: See "No item for a task that waits for its subtasks", and
`workflows`, "End of a fan-out step".

### Requirement: Goal-done mark after a restart
**Reason**: No goal is left open. The daemon ends a fan-out step when each
subtask is `finished` or `cancelled`, so nobody has to close anything.
**Migration**: See "No item for a task that waits for its subtasks", and
`workflows`, "End of a fan-out step".

### Requirement: Queue key after a confirmation
**Reason**: The rule stays, under a title and with scenarios that name no goal
and no done notice, which no longer exists.
**Migration**: See "Queue key after the confirmation of an attention delivery".

### Requirement: Goal with no automatic answer
**Reason**: No goal exists. The rule stays for a failed task that no
orchestrator will answer.
**Migration**: See "Failed task with no automatic answer".

### Requirement: Give-up mark of a goal
**Reason**: No goal exists. The mark belongs to a task that waits for its
subtasks, for its orchestrator.
**Migration**: See "Give-up mark of an orchestrator".

### Requirement: Item for a given-up orchestrator
**Reason**: No goal exists. The item belongs to a task that waits for its
subtasks.
**Migration**: See "Item for a given-up orchestrator of a waiting task".
