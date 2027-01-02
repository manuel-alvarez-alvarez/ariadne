# Spec Delta

## ADDED Requirements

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

## MODIFIED Requirements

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

### Requirement: Running work
The orchestrator SHALL NOT be woken for running work, which is what it
delegated.

#### Scenario: Tasks that run
- **WHEN** the subtasks of a task are running
- **THEN** the daemon leaves the orchestrator alone

### Requirement: Delivery of a prompt
Everything that the scheduler says to an agent, a nudge, a step briefing or the
attention prompt of an orchestrator, SHALL be handed to the session's ACP agent
as a `session/prompt` (`acp-runtime`).

#### Scenario: A nudge
- **WHEN** the scheduler nudges an idle agent
- **THEN** the nudge arrives at the agent as a `session/prompt`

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

### Requirement: Orchestrator that can never start
An orchestrator that can never be started SHALL give up with exactly one alarm
(see "Given-up orchestrator of a waiting task").

#### Scenario: Every start fails
- **WHEN** an orchestrator never starts
- **THEN** there is one alarm and no further start

### Requirement: Orchestrator that dies on arrival
A task whose orchestrator dies on arrival every time SHALL be left with one
alarm and nothing started again.

#### Scenario: A dying orchestrator
- **WHEN** the orchestrator dies the moment that it starts, every time
- **THEN** there is one alarm and no further start
- **AND** one alarm stays also where a sweep had raised its own for a late death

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

### Requirement: Silence during a scheduled retry
While a retry is scheduled, the task SHALL NOT be in an attention prompt of its
orchestrator nor in a recovery item of Needs Attention.

#### Scenario: A scheduled retry
- **WHEN** the list is read while a retry waits
- **THEN** the task has no recovery item

### Requirement: Wording of a nudge
The wording of a nudge SHALL be that of the template of a nudge alone
(`prompts-and-simplified-technical-english`, "Quiet nudge of a column agent",
"Resume of the orchestrator"): a turn that a nudge buys for narration is a turn
the task did not need.

#### Scenario: The nudge text
- **WHEN** a reader checks the quiet nudge
- **THEN** it says what the template says and nothing else

### Requirement: Idle review session
A review session (`reviewing-a-request`) idle between turns is waiting on the
forge, as the orchestrator of a waiting task waits on its subtasks (see "Agent
of a passed fan-out step"): it SHALL never be nudged, never flagged stalled and
never relaunched for sitting idle.

#### Scenario: A long idle review
- **WHEN** an idle review session passes the nudge threshold
- **THEN** it is not nudged and not relaunched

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

## REMOVED Requirements

### Requirement: One orchestrator for a goal
**Reason**: No goal exists. An orchestrator is the agent of a fan-out step, and
it lives as long as its task needs that step.
**Migration**: See "Agent of a passed fan-out step", and `planning-a-goal`,
"Orchestrator after the pass".

### Requirement: Approval of the plan and the orchestrator
**Reason**: No plan is approved. The hand-off of an orchestrator is the pass of
its step.
**Migration**: See "Agent of a passed fan-out step", and `planning-a-goal`,
"Orchestrator after the pass".

### Requirement: Goal with all tasks landed
**Reason**: No goal is left for an agent to close. The daemon ends a fan-out
step when each subtask is `finished` or `cancelled`, and it tells the
orchestrator nothing for it.
**Migration**: See "Orchestrator of decisions", and `workflows`, "End of a
fan-out step".

### Requirement: Repeat of the done message
**Reason**: No goal is left for an agent to close. The daemon ends a fan-out
step when each subtask is `finished` or `cancelled`, and it tells the
orchestrator nothing for it.
**Migration**: See "Orchestrator of decisions", and `workflows`, "End of a
fan-out step".

### Requirement: Repeat and a busy orchestrator
**Reason**: No goal is left for an agent to close. The daemon ends a fan-out
step when each subtask is `finished` or `cancelled`, and it tells the
orchestrator nothing for it.
**Migration**: See "Orchestrator of decisions", and `workflows`, "End of a
fan-out step".

### Requirement: Item after the third repeat
**Reason**: No goal is left for an agent to close. The daemon ends a fan-out
step when each subtask is `finished` or `cancelled`, and it tells the
orchestrator nothing for it.
**Migration**: See "Orchestrator of decisions", and `workflows`, "End of a
fan-out step".

### Requirement: No completion by the daemon
**Reason**: No goal is left for an agent to close. The daemon ends a fan-out
step when each subtask is `finished` or `cancelled`, and it tells the
orchestrator nothing for it.
**Migration**: See "Orchestrator of decisions", and `workflows`, "End of a
fan-out step".

### Requirement: Failed and quiet tasks
**Reason**: No goal is left for an agent to close. The daemon ends a fan-out
step when each subtask is `finished` or `cancelled`, and it tells the
orchestrator nothing for it.
**Migration**: See "Orchestrator of decisions", and `workflows`, "End of a
fan-out step".

### Requirement: Session after its completed goal
**Reason**: No goal exists. The session of an orchestrator ends with its task,
as the session of each other step agent does.
**Migration**: See "Agents that nobody waits for".

### Requirement: Idle planning orchestrator
**Reason**: No planning turn exists. The agent of `specify` is a step agent, and
a task that waits for the user waits at a question or at its approval.
**Migration**: See "Quiet wait for an approval", `planning-a-goal`, "No nudge
while a question is open", and `needs-attention`, "Item for a task that waits
for its approval".

### Requirement: Items of a planning turn
**Reason**: No planning turn exists. The agent of `specify` is a step agent, and
a task that waits for the user waits at a question or at its approval.
**Migration**: See "Quiet wait for an approval", `planning-a-goal`, "No nudge
while a question is open", and `needs-attention`, "Item for a task that waits
for its approval".

### Requirement: Cancelled and failed planning turns
**Reason**: No planning turn exists. The agent of `specify` is a step agent, and
a task that waits for the user waits at a question or at its approval.
**Migration**: See "Quiet wait for an approval", `planning-a-goal`, "No nudge
while a question is open", and `needs-attention`, "Item for a task that waits
for its approval".

### Requirement: Planning turn that never ends
**Reason**: No planning turn exists. The agent of `specify` is a step agent, and
a task that waits for the user waits at a question or at its approval.
**Migration**: See "Quiet wait for an approval", `planning-a-goal`, "No nudge
while a question is open", and `needs-attention`, "Item for a task that waits
for its approval".

### Requirement: Agents that nobody waits on
**Reason**: The rule stays, under a title and with a scenario that name no goal.
**Migration**: See "Agents that nobody waits for".

### Requirement: Retry of an ended goal
**Reason**: No goal exists. The rule stays for a task that ends, and for the
subtasks of a cancelled task.
**Migration**: See "Retry of an ended task".
