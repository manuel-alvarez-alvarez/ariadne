# Rules of scheduler-attention-and-watchdogs

Each row maps a rule of `specs/009-scheduler-attention-and-watchdogs.md` to the
requirements of `openspec/specs/scheduler-attention-and-watchdogs/spec.md` that
hold it. The main requirement of the rule comes first.
A requirement that two rules state is in the row of each one.

| Old rule | Requirements |
| --- | --- |
| 1 | Event-driven reconciliation<br>Periodic full reconcile |
| 2 | Idempotent rules |
| 3 | One orchestrator for a goal<br>Approval of the plan and the orchestrator<br>Resume of an orchestrator<br>No second process for a live relay<br>Fresh orchestrator<br>Conversation of a seat<br>Resume past a launch with no prompt |
| 4 | Orchestrator of decisions<br>Once for each situation<br>Running work<br>Held message<br>Log of a held situation |
| 5 | Agent of the current column<br>Idle columns<br>Agents until the task is over<br>Agent of a column that the task left |
| 6 | Delivery of a prompt<br>Time of a delivery<br>Delivery mark of a step entry<br>Wording of a nudge |
| 7 | Pass and deliveries |
| 8 | Refused prompt |
| 9 | One quiet clock<br>Nudge threshold<br>User flag threshold<br>Relaunch threshold |
| 10 | User flag threshold<br>Order of the thresholds |
| 11 | Nudge only when idle<br>Turn in flight<br>Agent that was never prompted |
| 12 | Once for a quiet situation<br>New situation<br>Briefing before the quiet clock |
| 13 | Relaunched agent of a row |
| 14 | Budget of relaunches<br>Task whose agent wedges<br>Relaunches after the failure<br>Automatic retry |
| 15 | Meaning of attention |
| 16 | Agents that nobody waits on |
| 17 | Session that waits on a person |
| 18 | Flag for the user on a wedged agent<br>Flag kept through a relaunch |
| 19 | Agent that reported an error |
| 20 | Reconnect before the scheduler starts<br>Place of a reconnect<br>Liveness sweep after the reconnects<br>Reconnected session<br>Status of a reconnected session<br>Session whose agent is gone<br>Failed reconnect |
| 21 | Grace of a starting session<br>Start that is not coming |
| 22 | Agent that vanished<br>Vanished agent that nobody waits on |
| 23 | Resume of a column agent<br>Fresh column agent after a death on arrival<br>Column agent that cannot start |
| 24 | Answer that clears attention<br>Superseded session |
| 25 | Prompt flag and its session<br>Stale prompt flag at startup |
| 26 | Task that could never start<br>Orchestrator that can never start<br>Alarm taken down<br>Budget for the agent |
| 27 | Death on arrival |
| 28 | End report of the runtime<br>Stored progress and stored end |
| 29 | Attempts given back<br>Shared budget of a task<br>Orchestrator that dies on arrival<br>Column agent that dies on arrival<br>One alarm however deaths were noticed<br>Rows of a held-off pass<br>Alarm of a heard session |
| 30 | Goal with all tasks landed<br>Session after its completed goal<br>Situation counted as told<br>Repeat of the done message<br>Repeat and a busy orchestrator<br>Item after the third repeat<br>No completion by the daemon<br>Failed and quiet tasks |
| 31 | Idle planning orchestrator<br>Items of a planning turn<br>Cancelled and failed planning turns<br>Planning turn that never ends |
| 32 | Folding of session wakes<br>First wake of a burst<br>Wakes inside a window |
| 33 | Start of a window<br>Batches of the event channel<br>Settling of ended windows |
| 34 | Descriptor limit in the failure reason<br>Spacing after a descriptor shortage |
| 35 | Question to the machine<br>Failure that met the shortage<br>Budget for the agent |
| 36 | Switch of an exhausted session |
| 37 | Candidates of a switch |
| 38 | Order of the candidates<br>Ladder of the ranks |
| 39 | Disabled automatic switching<br>No model left to switch to<br>Automatic retry |
| 40 | Effort of an automatic switch<br>Reason of an automatic switch<br>Notice of an automatic switch |
| 41 | Idle review session<br>Stuck review turn<br>Idle agent of an open request<br>News of a request |
| 42 | End wake of an agent<br>Launch of an end wake<br>End wake outside the window<br>No end wake after a kill |
| 43 | No shelter from a request |
| 44 | No shelter from a message |
| 45 | Agent that waits on a question<br>Question asked of the runtime<br>Clock after the question |
| 46 | No new task on a held host<br>No next column on a held host<br>No operation session on a held host<br>Agent at work during a hold<br>Ready task with no host |
| 47 | Reason of a task on a held host<br>Event of a reason change<br>End of a waiting reason |
| 48 | Budget and watchdog of a held task<br>Idle columns<br>Agents that nobody waits on |
| 49 | Full pass at a hold change<br>First load sample<br>No relaunch on a held host<br>Switch on a held host |
| 50 | Automatic retry<br>No retry for another failure<br>Times of the automatic retries<br>Notices of a retry<br>Notice kept until told<br>One send of a notice<br>Move of a retry<br>One write for a retry<br>Retry kept in the store<br>Dependents during a retry<br>Failure after the last retry<br>Removal of a scheduled retry<br>Silence during a scheduled retry<br>Retry of an ended goal<br>Exhausted flag at the failure |
| 51 | Start of a moved task<br>Column that the workflow does not hold<br>First worktree of a moved task<br>Later starts of a moved task |
| 52 | No watchdog for an explainer<br>End with no submission<br>Daemon stop with an explainer<br>Attention of an explanation |
| 53 | One agent start at a time<br>Starts that are paced<br>Starts that are not paced<br>Revived session<br>Host with no load sample<br>Load of a new agent |
| 54 | Agents at work<br>No start at the limit<br>No turn at the limit<br>Agent whose nudge waits<br>Nudge after the wait<br>Replacement of its own session<br>Turn from a person or a post<br>No stop below the limit |
| 55 | Order of waiting work<br>Pass woken by one event<br>Turn for an idle agent in the order<br>New work after older work |
| 56 | Reason of a waiting task<br>Wake of waiting work<br>End of a waiting reason |
| 57 | Queue of an ended task<br>Complete cleanup<br>Repository with no directory<br>Branch held by a clean worktree<br>Delete of a freed branch<br>Worktree that keeps a branch<br>Log of a kept branch<br>Cleanup with a kept branch<br>Main checkout on a task branch<br>Locked worktree that is gone<br>Record of a cleanup<br>Removal of a cleanup record<br>Tasks with no cleanup here<br>Dependents of a task |
