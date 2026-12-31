---
id: scheduler-attention-and-watchdogs
status: current
updated: 2026-12-31
areas: [daemon, store]
commits: [f68b8ec1, 506e9d76, 7add2a61, a69b953f, 29e6d84e]
tests:
  - crates/ariadne-daemon/tests/it/task_moves.rs
  - crates/ariadne-daemon/src/gitwt.rs
  - crates/ariadne-store/src/defaults.rs
  - crates/ariadne-daemon/tests/it/scheduler_attention.rs
  - crates/ariadne-daemon/src/scheduler/coalesce.rs
  - crates/ariadne-daemon/tests/it/events.rs
  - crates/ariadne-daemon/tests/it/acp_runtime.rs
  - crates/ariadne-daemon/tests/it/workflow_steps.rs
  - crates/ariadne-daemon/tests/it/workflow_pull_request.rs
  - crates/ariadne-daemon/tests/it/auto_switch.rs
  - crates/ariadne-daemon/src/scheduler/mod.rs
  - crates/ariadne-daemon/tests/it/acp_recovery.rs
  - crates/ariadne-daemon/tests/it/host_load.rs
  - crates/ariadne-daemon/src/host_load.rs
  - crates/ariadne-daemon/tests/it/agent_starts.rs
  - crates/ariadne-daemon/src/scheduler/starts.rs
  - crates/ariadne-store/tests/store.rs
  - crates/ariadne-daemon/src/timeouts.rs
  - crates/ariadne-daemon/src/scheduler/auto_retry.rs
  - crates/ariadne-daemon/tests/it/pull_request_babysit.rs
  - crates/ariadne-daemon/tests/it/explanations.rs
  - crates/ariadne-daemon/tests/it/ended_tasks.rs
---

# Scheduler, attention and watchdogs

The loop that keeps the world matching the plan, and the one clock that
decides an agent has stopped working.

A task runs through the columns of its goal's workflow (030): what the
scheduler wants for a task is the agent of its current column.

## Scope

In: the reconciliation loop, what each entity wants by status, how the
scheduler hands an agent a prompt, the quiet watchdog and its timeline,
attention reasons, the sweeps over every session, and what a launch that
dies on arrival costs.

Out: what a resumed agent is told (006), how a post is carried (039), and
the ACP runtime that takes a prompt (021).

## Behavior

1. The scheduler is an event-driven reconciliation loop. HTTP handlers send
   events after writes, and a tick every 5 s (`Timeouts::full_reconcile`)
   reconciles everything, so crashes, missed events and dead agent processes
   self-heal.
2. Every rule is idempotent — read the state, compare it with what is wanted,
   act — so a pass that arrives late does what the state says now, never a
   replay of what it missed.
3. A goal wants one live orchestrator for its whole life, `planning` and
   `active` alike. The approval of the plan is a hand-off, not an ending. An
   orchestrator whose agent went away is resumed in its own row, on the conversation it left behind.
   A live relay reconnects under rule 20 instead of starting another process. A
   fresh one is spawned only where there is no conversation to resume, or
   where the last launch died on arrival (rule 27). For every seat, a
   conversation is the internal id of a session whose agent is still up or
   that a prompt went out on. A launch that died before its first prompt
   named a conversation the agent never saved, so a resume passes over it
   to the older session of the seat that holds the work.
4. The orchestrator is the agent the daemon tells when a task needs a
   decision: a task that failed, went quiet, or a goal with nothing left running. It is
   told once per situation. Running work is what it delegated, and it is not
   woken for that.
   The daemon holds the message back while no live orchestrator is idle, and
   while the orchestrator was already told the same situation. Each time it
   holds back a situation, the daemon logs the reason. It logs one line for
   each reason and situation, not one line on each pass.
5. A task wants the agent of its current column from `ready` to `finished`,
   briefed on entry to the column and resumed where it went away, and the
   cleanup its ending owes (001, 030). The agents of the other columns are
   left idle until their column is current: nothing is wanted of them, so
   nothing is sent to them and no clock watches them. Every agent of a task
   stays up until the task is over. The agent of a column the task has left
   sits idle and is not killed, since the current column's agent may still
   post to it (039).
6. Everything the scheduler says to an agent — a nudge, a step briefing, a
   goal's attention — is handed to the session's ACP agent as a
   `session/prompt` (021). The runtime sends it at once to an agent between
   turns and queues it behind a running turn. A step entry is handed the same way: the
   transition that moved the task owns its delivery mark, and the runtime
   claims it right before the prompt is written (030). The nudge's wording
   is the `AgentResume` template's alone (006 rule 10): a turn a nudge buys
   for narration is a turn the task did not need.
7. A pass never waits on a delivery: the runtime queues each prompt, so a
   pass with several agents to nudge hands them all their prompt at once.
8. A prompt the runtime refuses, because no agent runs for the session, gives
   the nudge it was spent on back, so the next pass sends it again.
9. One clock governs a quiet agent: how long since the session was heard
   from at all. On that clock sit a nudge at 180 s, the user at 600 s, and at
   1800 s the agent killed and put back on its feet (`QUIET_NUDGE_SECS`,
   `QUIET_FLAG_SECS`, `QUIET_RELAUNCH_SECS`).
10. The flag clears 600 s because it is spent whatever the agent is doing,
    and the agent in a merge column waits on a suite that runs for minutes. The
    build fails if the three thresholds fall out of that order.
11. Only an idle agent is nudged. An agent inside a turn is left to the
    thresholds behind the nudge, since a nudge would only queue behind the
    turn it is in. The row reads `running` from the agent's `session_start`
    on, so the runtime driving the agent says whether a turn is in flight:
    an agent that came up and was never prompted is between turns, and is
    nudged like any idle agent.
12. An agent is nudged once for the situation it went quiet in, not once per
    pass. A new task status or a new column entry is a new situation. The
    entry's briefing is delivered before this quiet clock watches it.
13. The agent that comes back from a relaunch is the one the row belongs to
    from then on: the exit the killed one still has to report changes
    nothing (008, 012).
14. Relaunches of one session are bounded by the spawn-retry budget of 3
    (`SPAWN_RETRY_BUDGET`). A task whose agent wedges again after every
    relaunch fails, with the reason "its agent reported nothing after every
    relaunch". That failure gives the relaunches back, so a retry of the
    task starts with the whole budget. The failure gets an automatic retry
    (rule 50).
15. Attention on a session means a human must act. It is raised only while
    the work that session was started for is still its own to do.
16. The agent of a column that is not current, and an orchestrator of a
    finished goal, are agents nobody is waiting on, and neither raises
    attention.
17. A session waiting on a person is never nudged and never relaunched: the
    quiet is the point. An agent between turns with a pending question is
    one (rule 43).
18. A flag raised for the user (`waiting_user`) is not an agent waiting on
    one. A wedged agent carrying it keeps the flag and is still relaunched.
19. An agent that reported an error is left alone rather than nudged over
    it.
20. Before starting the scheduler, the daemon reconnects each stored live relay session.
    Reconnect uses the stored place under 021 rule 17, without running selection again.
    The liveness sweep then asks the ACP runtime whether each live session's agent runs.
    A reconnected session stays live with its existing launch and conversation.
    It also keeps its status: a replayed effect moves no session status (021, rule 19).
    So an orchestrator that was idle before the restart is idle after it, and
    it hears the goal's next situation (rule 4).
    A session whose agent is gone is retired.
    One failed reconnect does not stop this sequence (021, rule 19).
21. A session still `starting` is left alone for 30 s (`START_GRACE_SECS`),
    since its row exists before its agent does. A start older than that is a
    launch that is not coming, and it is swept.
22. An agent that vanished while its work is still active is flagged
    `disconnected`. One nobody is waiting on is retired and not raised.
23. The current column's agent of an active task with no live session is
    resumed. For a column with `session:`, that is the agent of the column
    it names (030 rule 15). Where its last launch died on arrival (rule 27), a fresh agent
    is spawned instead, briefed on the task and the column and then told
    what the resume would have said: an agent that would not reopen a
    conversation will not reopen it the next time either. When even that
    cannot start, its session is flagged `disconnected`.
24. Attention is cleared by the thing that answers it: resuming the session,
    input on its console (008), or the work moving on. A superseded session
    drops its attention when its replacement starts.
25. A prompt flag never outlives the session it was raised on, and a stale
    one from before the daemon started is swept up on the first pass.
26. A task that could never be started fails with the reason on it after the
    spawn-retry budget. An orchestrator that can never be started gives up
    with exactly one alarm, and taking the alarm down starts the count again.
    The budget is spent on the agent, never on the store: a reconciliation
    that fails because the database would not answer is waited out for the
    next tick, since it says nothing about whether an agent can be started.
    Under load the write pool hands out a timeout rather than a connection
    and every task's reconciliation fails together, which counted as spawn
    attempts fails a task whose agent was never asked for.
27. A launch that works and an agent that runs are not the same thing. A
    launch that ends before its agent was ever heard from died on arrival,
    and it spends an attempt like a launch that never came up.
28. The runtime's own report of the agent's end (`session_end`,
    `session.error`) is not word from the agent, so it does not stamp the
    session's activity. Otherwise a death on arrival would read as an agent
    that spoke. Neither does a running call's stored progress or the end the
    daemon stores for a call a turn left open (021, rule 7), so a call that
    reports only progress stalls as soon as it did before.
29. The attempts are given back when an agent reports, not when a launch
    returns, and once per launch that reported: a task's agents share one
    budget, so an agent that keeps reporting, or one that reported before it
    went away, does not give back what another agent of the task keeps
    failing. A goal whose orchestrator dies on arrival every time is left
    with one alarm and nothing started again. A task whose column agent does
    fails, saying its agent stopped as soon as it started. That one alarm
    stands however the deaths were noticed: each of those rows is a dead
    agent, so the liveness sweep raises `disconnected` on any it reaches
    before the runtime's own retirement, which is this same trouble seen a
    moment earlier rather than news of its own. So every pass that finds the
    daemon holding off leaves one row carrying the alarm and takes the rest
    down — a row that never launched, and a row that came up and died
    without a word (rule 27) — since the count that cleared the others is
    never spent again after the give-up. A session that was heard from and
    then lost its agent keeps an alarm of its own.
30. A goal whose tasks have all landed wakes its orchestrator, which decides
    whether the goal is met. A session that outlived its completed goal is
    killed on every pass. A situation is counted as told only once the
    prompt has actually gone out: the orchestrator's runtime entry can be
    gone in the moment between the liveness check and the hand-off, and
    told at the attempt regardless, that situation would never be said
    again. While the goal is active and every task is finished or
    cancelled, the daemon sends the same message again after each
    `Timeouts::goal_done_repeat` (10 minutes), at most three times after
    the first. A repeat goes only to an idle orchestrator and never
    interrupts a turn. One more interval after the third repeat, the goal
    has the needs-attention item of 031 rule 20, whatever the orchestrator is doing then. The daemon never completes
    the goal itself. Failed tasks and quiet tasks keep their rules.
31. An idle planning orchestrator is never nudged or flagged stalled.
    A normal turn after it wrote a plan document with no problems raises the
    plan-ready item of 031. Any other normal turn without an opened question
    raises the console-input item defined there. Cancelled and failed turns raise
    no such item. A turn that never ends remains subject to watchdogs.
32. An agent reports far more often than its task changes — one tool call is
    a start and an end — so the wakes its events send are folded per session
    over a window of 250 ms (`Timeouts::session_wake`). The first wake of a
    burst is reconciled where it lands, so nothing a user waits for waits for
    a window; the wakes inside the window cost one more reconcile, at the end
    of it. A burst of 100 events for one session therefore costs 2
    reconciles rather than 100, and no wake is lost: the last one of a burst
    is what the reconcile that closes the window is for.
33. A window runs from the end of a pass, not from the wake that asked for
    it. A pass is at its slowest under the load this folding is for, and a
    window measured from the wake is already over when a slow pass returns:
    the wakes that queued behind it would each run a pass of their own, which
    is the pass per event this removes. For the same reason the loop takes
    its channel in batches: one event, then whatever the channel already
    holds, and no more. Taken one event per turn, a window could end while
    the rest of a burst still sat in the channel — a loop held off the CPU
    for longer than the window, under exactly that load — and the wakes
    behind it would cost a pass of their own. A batch is bounded by what
    was queued when it began, and the windows that have ended are settled
    after each one, so a stream of wakes that never pauses still lets every
    window end, and the full reconcile tick come round between batches.
34. A task launch that fails because the daemon reached its open-file limit
    names that limit in the task's failure reason. Attempts after that error
    are at least 30 seconds apart, so adjacent wakes cannot spend the whole
    retry budget before another task can release descriptors.
35. A shortage is asked of the machine rather than read off the error. Only
    the spawn says "too many open files": the store answers "unable to open
    database file", and a file the adapter could not write says neither. So a
    failed pass asks the operating system for one descriptor, and a failure
    that met the shortage carries the 30-second wait and the limit as its
    reason, whichever layer reported it. A read that failed spends no attempt
    all the same, by rule 26, since no agent was asked for.
36. A pass switches an ended exhausted session when its work remains active
    and `auto_switch` is enabled.
37. Candidates are enabled catalog models. The exhausted model and every model
    already left in the switch chain are excluded.
38. Candidate order is another agent at the same rank, the same agent at that
    rank, then those steps one rank above, then one rank below. Catalog order
    breaks ties. The ladder is `fast`, `balanced`, `frontier`; `local` is never
    selected. `flagship` is above `frontier`, and no switch goes up into it:
    a `flagship` model steps down to `frontier`, and a `frontier` model to
    `balanced`.
39. Disabled automatic switching leaves the session flagged `exhausted`.
    An unranked model, no candidate, or a spent spawn-retry budget fails the
    task of a column agent's session instead, with the reason "its session
    ran out of its model limit and no model is left to switch to", and the
    task gets an automatic retry (rule 50).
40. An automatic switch uses the target agent's default effort and records
    `exhausted` as its reason. It tells the task's orchestrator once and names
    both models.
41. A review session (029), idle between turns, is waiting on the forge, as
    an idle planning orchestrator waits on the user (rule 31): it is never
    nudged, never flagged stalled and never relaunched for sitting idle. A
    turn that never ends is still flagged and relaunched, and the relaunch
    briefs it on its request again. So is the idle agent of a `pr` column
    whose request is open, which keeps that request until a human merges it
    (030). The news of a request is handed as any other prompt is (rules 4
    and 6): once, and queued behind a running turn.
42. An agent that ends by itself wakes the scheduler once more, after the
    runtime has let it go. The wake names its launch, so an old event cannot
    retire a session a new launch already resumed. The wakes its last events send can each be
    answered by a pass that still finds the agent registered and leaves the
    seat alone. This last wake is reconciled at once, outside the session's
    window (rule 32), so its session is retired and the seat is filled, or the
    death counted, without a tick or a window end. An agent that a kill or a
    relaunch took down sends no such wake: the daemon did that itself.
43. No pending `wait_for_user` request shelters an agent from the quiet
    clock: Ariadne holds none (031 rule 12). Rule 45 answers for an agent
    that waits on its own open question.
44. No message to the orchestrator shelters an agent from the quiet clock:
    Ariadne stores none (039). An agent that waits for an answer is
    measured by the quiet clock alone.
45. An agent that waits on its own open question (021 rule 21) waits on a
    person, inside its turn or not. It is never nudged, never flagged
    stalled and never relaunched. The watchdog asks the runtime, since the
    question sets no attention reason. Once the question closes, the quiet
    clock applies again.
46. While the host's `pressure.level` is `hold` (037 rules 114 to 116), the
    scheduler starts no new task on the host: a `ready` task stays `ready`.
    It starts no next column of a task under way either: a column whose
    agent is not up, or whose agent has not had its briefing, waits. A
    review or babysit operation (029, 032) starts no session, and restarts
    none for a new pin, skills or task. An agent already at work goes on,
    and its step calls move the task as before. A `ready` task with no host yet
    is not held by this host: the daemon places it on a free one, or it waits
    with the reason of 037 rule 132.
47. A task that waits on a held host has the reason `Waiting: host NAME is
    over capacity (HELD)`, where NAME is the short name of the machine and
    HELD is the host's `held_reason`, for example `Waiting: host malvarez is
    over capacity (memory 92 %)`. Each change of the reason publishes
    `task_updated`. The reason clears when the task starts its work.
48. A pass that holds a task back spends nothing of its launch budget (rule
    26), and runs no quiet watchdog for its column (rule 9). So the watchdog
    fails no task that waits. This applies to each kind of wait: the hold, the
    pacing (rule 53) and the agent limit (rule 54). The agent of a column that the
    task has left is not watched (rule 16).
49. Each start and each lift of the hold wakes a full pass of the scheduler.
    So the first held work starts with no user action and no wait for the
    periodic tick, and the reason of each held task is set at once. The rest
    follows one start at a time (rule 53). The daemon takes
    its first sample before the scheduler starts, so no pass reads a machine
    that has not been measured. While the host is held, the quiet watchdog
    relaunches no agent (rule 9): the relaunch starts a process, and it waits
    for the lift. The switch of an exhausted session (rule 39) waits too.
50. A task that the daemon fails for its agent that reported nothing after
    every relaunch (rule 14), or for its exhausted session with no switch
    left (rule 39), gets an automatic retry. No other failure gets one: not a
    failed gate, a review verdict or a closed pull request. The retries come
    15, 30 and 60 minutes after the failures, at most 3 for one task
    (`Timeouts::auto_retry_delays`). Each scheduled retry and each retry that
    runs tells the task's orchestrator once. The scheduled one gives the
    reason and the time of the retry. The one for a retry that runs gives the
    reason and the earliest time of the next retry. The notice stays in the
    store until the turn of its prompt ends, and a cancel or a retry of the
    task keeps it, so a busy orchestrator or a refused prompt loses none.
    Each notice has an id of its own, and it is claimed as its prompt goes
    out, so one notice goes out at most once. The retry puts the task
    back on its first column as the daemon's own `failed → ready` move
    (001 rule 5). The failure and the schedule are one store write, and so
    are the claim and the move back to `ready`. The retry is kept in the
    store, so a daemon restart keeps it and its count.
    While a retry is scheduled, a task that depends on the failed one waits
    and does not fail (001 rule 10). After the last retry fails, the task
    stays failed and its dependents fail. A manual `retry_task`, a cancel
    or an update of the task removes the scheduled retry and its count.
    While a retry is scheduled, the task is not in a `GoalAttention`
    prompt and not in a recovery item of Needs Attention. A goal that
    ends keeps no retry, and a retry never runs for an ended goal.
    The exhausted flag of the failed session is cleared with the failure.
51. A task that moved here (037 rule 135) starts once, at its next
    `ready → in_progress` move, on its start column: the column it was in on
    its old host, or the start column it still waited on there. A column its
    workflow does not hold starts the first column. Its first worktree here
    starts its branch afresh: the tree and the branch of an earlier run on
    this host go, and the branch starts at the forge's copy of it where the
    branch was pushed, else at the base branch. A later start or retry keeps
    the rules above.
52. No watchdog acts on an `explainer` session (044): no relaunch, no
    automatic switch and no quiet clock. The scheduler acts on its end alone.
    A turn or a process that ends with no submission fails its explanation.
    A stop of the daemon is healed by the next full pass. Its attention lasts
    while its explanation runs, and a pass over its task does not clear it.
53. The daemon starts one agent at a time on its host. After each start, the
    next one waits for two things:
    - `Timeouts::agent_start_settle` (30 seconds) ends;
    - a load sample is newer than the last start, and the host is not at
      `hold`.

    This applies to every start, not only to those after a hold. A start is
    one of these for the agent of a column, a reviewer or a keeper:
    - a new process, which includes a resume, the relaunch of a quiet agent
      and the switch of an exhausted session;
    - the briefing of the next column to an agent that is already up.

    The start of an orchestrator or an explainer does not wait and paces
    nothing. A session that a user revives does not wait, but the next start
    waits for it. A host with no load sample paces nothing.
    The load shows a new agent only after some time. In 30 seconds the daemon
    takes six samples, and nine tasks start over about 4 minutes. So the load
    of the first builds can hold the last starts.
54. A host has a limit on its agents at work (037, rule 147). An agent is at
    work while its session starts or owes a turn. An agent with an open
    question owes its turn, so it counts. An idle agent does not count, and
    neither does a revived agent that has no turn yet. Only
    the agent of a column, a reviewer and a keeper count.
    At the limit, no start of rule 53 occurs. An agent with no turn gets none
    from the scheduler: no column, no news of its request, no review round and
    no nudge. While its nudge waits for a place, it is not flagged stalled and
    not relaunched. Once there is a place, it gets that nudge first, however
    long it waited. The quiet clock (rule 9) then starts again from the nudge.
    An agent that takes the place of its own earlier session needs no second
    place. A turn that a person or a post gives does not wait, but it counts.
    The daemon never stops or pauses an agent to come below the limit.
55. Waiting work starts in one order. Work under way goes first: the next
    column of a task, a relaunch, and an operation whose task had a session
    before. New tasks and new operations follow. In each group, the oldest
    goes first, by the age of its id. A pass that one event woke starts no
    work ahead of work that waits with a better place: it asks for a full
    pass. A turn for an idle agent (rule 54) gives way only to work that waits
    for a place. New work never passes older work, so all of it starts in
    the end.
56. The reason of a waiting task names what it waits for:
    - the hold: `Waiting: host NAME is over capacity (HELD)` (rule 47);
    - the agent limit: `Waiting: host NAME is at its agent limit (N)`;
    - the pacing: `Waiting: host NAME starts one agent at a time`.

    Where more than one applies, the first of this list shows. The reason
    clears when the task starts its work. A full pass runs when the interval
    ends, when the newer sample comes, and when an agent stops work. So
    waiting work does not wait for the periodic tick.
57. A full pass queues an ended task without a local goal only while it has
    work left: a live session, or a cleanup (030) that the daemon has not
    recorded as complete. So a pass after that cleanup starts no `git`
    process and reads no task list for the task.
    - A cleanup is complete when everything it was asked to take down is
      gone. A failed kill or a failed removal of a worktree or a branch
      records nothing, so the next pass tries again.
    - A repository whose directory is missing has no branch to delete. The
      daemon starts no `git` for that branch, and the cleanup is complete
      once no worktree is left. A branch of a directory that comes back
      stays. A worktree that the daemon cannot remove stays queued.
    - A branch that another worktree has checked out cannot be deleted.
      With the worktrees of the task gone, the daemon removes such a
      worktree when it is under the worktree root of the daemon, no live
      session works in it, and `git worktree remove` without `--force`
      accepts it: it has no changed file and no untracked file, and is not
      locked. Then it deletes the branch. Any other such worktree stays with
      the branch, the daemon logs that once, and the cleanup is complete. The
      main checkout stays too, and so does a locked worktree whose directory
      is gone.
    - The record says what was taken down. A finished task whose worktree
      and branch were kept is queued again when the settings ask for their
      removal.
    - A new status, a new worktree or a new or revived session removes the
      record. An explainer session (044) does not, since it leaves nothing
      to clean.
    - A far task, the task of a pull request operation and a draft that no
      source authorized owe no cleanup here.

    The dependents of a task are read off its dependencies, not off the list
    of every task.

## Acceptance criteria

- Rule 57, no `git` and no task list after the cleanup:
  `ended_tasks::a_pass_after_the_cleanup_of_ended_tasks_starts_no_git_and_reads_no_task_list`.
  A failed removal: `ended_tasks::a_failed_cleanup_stays_queued_until_it_succeeds`.
  A branch checked out in another worktree:
  `ended_tasks::a_branch_checked_out_in_another_worktree_goes_only_with_a_clean_one_of_the_daemon`,
  `ended_tasks::a_branch_held_by_the_main_checkout_or_a_locked_missing_worktree_stays`,
  `crates/ariadne-daemon/src/gitwt.rs::the_worktrees_on_a_branch_are_the_ones_that_have_it_checked_out`.
  A missing repository: `ended_tasks::a_missing_repository_leaves_no_branch_to_delete`.
  What queues a cleaned task again:
  `ended_tasks::an_ended_task_is_queued_again_only_for_new_cleanup_work`.
- Rule 52: `explanations::a_turn_that_ends_with_no_submission_fails_the_explanation_and_starts_nothing`,
  `explanations::a_session_that_dies_fails_the_explanation_and_is_not_resumed`,
  `explanations::an_explainer_whose_process_is_gone_fails_at_the_next_pass`,
  `explanations::a_pass_over_the_task_leaves_what_the_explainer_raised`.
- Rule 50, a quiet agent: `scheduler_attention::a_task_failed_for_a_quiet_agent_is_retried_after_the_backoff`.
  Rule 50, an exhausted session: `auto_switch::an_exhausted_task_with_no_switch_left_fails_and_is_retried_later`.
  Rule 39, disabled switching: `auto_switch::disabled_auto_switch_stays_exhausted`.
  Rule 50, the 15, 30 and 60 minutes of the daemon: `timeouts::tests::a_daemon_retries_after_15_30_and_60_minutes`.
  Rule 50, each of the three delays and the cap of 3, on a fixed clock: `store::an_automatic_retry_runs_three_times_and_then_stays_failed`.
  Rule 50, a notice kept until told, claimed once: `store::a_retry_notice_stays_until_it_is_told`.
  Rule 50, a notice of its own after a manual retry: `store::a_notice_of_the_same_attempt_after_a_manual_retry_is_a_new_notice`.
  Rule 50, an ended goal: `store::a_cancelled_goal_keeps_no_automatic_retry`.
  Rule 50, the notice text: `scheduler/auto_retry.rs::tests::retry_notices_are_simplified_technical_english`.
  Rule 50, the wait of a dependent: `store::a_dependency_that_waits_for_an_automatic_retry_blocks_nothing`.
  Rule 50, a cancel, a manual retry or an edit: `store::a_manual_retry_a_cancel_or_an_edit_removes_the_automatic_retry` and `scheduler_attention::a_cancel_or_a_manual_retry_removes_the_scheduled_retry`.
- Rule 51, the column: `task_moves::a_failed_task_starts_on_its_current_column_on_the_new_host`,
  `::a_failed_local_task_starts_on_its_current_column_on_its_worker` and
  `::a_task_moved_twice_before_it_starts_keeps_its_start_column`. Rule 51,
  the branch: `crates/ariadne-daemon/src/gitwt.rs::a_moved_branch_restarts_at_its_pushed_tip`
  and `::a_moved_branch_that_was_never_pushed_restarts_from_the_base`.
- Rules 46, 47 and 49, a new task: `host_load::a_held_host_starts_no_new_task_until_the_hold_lifts`.
  Rules 46 to 49, a next column, with the quiet agent of the column before
  past its relaunch time and more passes than the launch budget:
  `host_load::a_hold_between_columns_waits_without_the_watchdog_and_lifts`.
  Rule 49, the first sample before the first pass:
  `host_load::the_first_sample_is_in_before_the_scheduler_starts`. Rule 49,
  the relaunch: `host_load::a_hold_defers_the_relaunch_of_a_quiet_agent`.
  Rules 46, 47 and 49, a review or babysit operation:
  `pull_request_babysit::a_held_host_starts_no_keeper_until_the_hold_lifts` and
  `pull_request_babysit::a_held_host_starts_no_reviewer_until_the_hold_lifts`.
  Rule 49, the switch: `auto_switch::the_switch_of_an_exhausted_agent_waits_for_the_hold`.
- Rule 53, the interval and the newer sample, and rules 48 and 56, the
  pacing: `agent_starts::a_lift_starts_one_task_and_the_next_after_the_interval_and_a_newer_sample`
  and `host_load::tests::a_start_waits_for_the_interval_and_a_newer_sample`.
  A hold between two starts:
  `agent_starts::a_new_hold_between_two_starts_keeps_the_rest_waiting`.
  The relaunch: `agent_starts::the_relaunch_of_a_quiet_agent_waits_for_the_pacing`.
- Rule 54, and rules 48 and 56, the limit:
  `agent_starts::an_agent_that_stops_frees_its_place_for_the_next_task`,
  `agent_starts::an_agent_that_is_killed_frees_its_place_for_the_next_task`,
  `pull_request_babysit::a_babysit_operation_waits_for_a_place_under_the_agent_limit`
  and `pull_request_babysit::a_review_operation_waits_for_a_place_under_the_agent_limit`.
  A turn for an idle agent:
  `pull_request_babysit::the_news_for_an_idle_keeper_waits_for_a_place_under_the_agent_limit`.
  A turn for a revived agent:
  `pull_request_babysit::the_news_for_a_revived_keeper_waits_for_a_place_under_the_agent_limit`
  and `agent_starts::the_nudge_of_a_revived_agent_waits_for_a_place_under_the_agent_limit`.
  A nudge that waits past the relaunch time:
  `agent_starts::a_nudge_that_waits_past_the_relaunch_time_under_the_agent_limit_is_still_sent`.
- Rule 55: `agent_starts::waiting_work_starts_with_the_next_column_and_then_the_oldest_task`,
  `agent_starts::a_new_task_that_wakes_the_scheduler_gives_way_to_one_that_waits`,
  `scheduler::starts::tests::work_under_way_ranks_before_older_new_work`,
  `scheduler::starts::tests::a_full_pass_defers_work_to_its_own_step` and
  `scheduler::starts::tests::a_turn_gives_way_only_to_work_that_waits_for_a_place`.
- Rule 56, the end of the interval:
  `agent_starts::the_end_of_the_interval_starts_the_next_task`.

- The orchestrator of a goal under way stays up
  (`scheduler_attention.rs::an_idle_orchestrator_stays_up_for_the_whole_goal`),
  is woken once for a failed task
  (`::a_failed_task_wakes_the_orchestrator_once`) — once, even by the
  pass its own answering turn's `stop` wakes, since the ACP driver
  confirms the failure before it emits that `stop` (spec 031) — and for a
  goal with nothing
  left running (`::a_goal_whose_tasks_all_landed_wakes_its_orchestrator`),
  and is left alone while its tasks run
  (`::a_goal_whose_tasks_are_running_leaves_its_orchestrator_alone`). A
  situation a failed hand-off could not deliver is told on the next pass
  that can hear it, not lost with the attempt that failed
  (`::a_situation_survives_a_failed_hand_off_and_is_told_on_the_next_pass`).
  The test restores the same agent's prompt channel after the refusal,
  so a concurrent relaunch cannot replace the agent under observation.
- A goal left open with every task done is told again after each interval,
  three times at most, and then listed
  (`scheduler_attention.rs::flaky::a_goal_left_open_with_every_task_done_is_repeated_three_times_then_listed`).
  A running orchestrator gets no repeat
  (`scheduler_attention.rs::flaky::a_repeat_does_not_interrupt_a_running_orchestrator`),
  and the item appears while it runs
  (`scheduler_attention.rs::the_goal_done_item_appears_while_the_orchestrator_runs`).
- An idle orchestrator that outlives a daemon restart in its relay stays
  idle, and hears that every task is done when the last task ends after the
  restart
  (`scheduler_attention.rs::an_orchestrator_that_outlives_a_daemon_restart_hears_every_task_is_done`).
  A replayed relay effect does not move the session status again
  (`acp_recovery.rs::a_replayed_relay_effect_does_not_move_the_session_status_again`).
  The daemon marks a relay event applied once every update it moves is
  written. A replay of an event not marked applied writes them all, a stop
  moving the row to idle and its usage included, whatever follows it
  (`acp_recovery.rs::a_replayed_stop_left_half_applied_still_moves_the_session_to_idle`,
  `acp_recovery.rs::a_replayed_stop_restores_its_usage_without_replacing_a_newer_write`).
  A replay of an applied event writes nothing. Each usage write carries its
  durable position, independent of event deletion and the wall clock, and
  one behind the position the source holds is dropped, so a replay never replaces a newer write of the same source
  (`acp_recovery.rs::a_replayed_unfinished_stop_keeps_a_newer_usage_write_of_the_same_source`,
  `store.rs::fresh_usage_survives_deletion_of_the_latest_event`).
  A replay never moves the activity clock, applied or not
  (`acp_recovery.rs::a_replayed_completed_event_keeps_the_activity_clock`,
  `acp_recovery.rs::a_replayed_unfinished_event_keeps_the_activity_clock`).
- A situation held back from a busy orchestrator is logged once with its
  reason, however many passes find it
  (`scheduler_attention.rs::a_held_back_goal_message_is_logged_once_with_its_reason`).
  The daemon keeps every reason it logged for the current situation, so a
  reason that returns is not logged again
  (`scheduler_attention.rs::a_reason_logged_for_a_situation_is_not_logged_again_when_it_returns`).
- A nudge to an idle agent arrives as a `session/prompt`
  (`acp_runtime.rs::a_scheduler_nudge_arrives_at_the_stub_agent_as_a_prompt`),
  with the wording 006 rule 10 owns
  (`defaults.rs::the_quiet_nudge_says_four_things_and_the_stop_rule_has_one_owner`).
- A pass with three agents to nudge hands all three their prompt at once
  (`scheduler_attention.rs::a_pass_with_three_agents_to_nudge_does_not_wait_on_the_deliveries`).
- An idle column agent past the threshold is raised on its session and its
  task (`scheduler_attention.rs::a_step_agent_stall_flags_the_task_and_its_session`).
- Only the current column is nudged, an idle column raises no attention,
  and the agent of a column the task has left stays up until the task ends
  (`workflow_steps.rs::only_the_current_column_is_nudged_and_idle_columns_raise_no_attention`).
- An idle orchestrator in planning is waiting on the user, not silent, so it
  is never nudged or flagged stalled, however long it sits idle
  (`scheduler_attention.rs::an_idle_planning_orchestrator_is_never_nudged_or_flagged_stalled`).
- A planning turn without a question raises console input
  (`attention.rs::a_planning_turn_without_a_question_needs_console_input`).
- An idle review session is not nudged past `QUIET_NUDGE_SECS` and not
  relaunched, and one mid-turn past the relaunch threshold is relaunched
  (`scheduler_attention.rs::an_idle_pull_request_session_is_waiting_on_the_forge_and_a_wedged_one_is_relaunched`).
  The news of a request reaches the `pr` column's agent once, and an idle
  agent keeping its open request is never nudged
  (`workflow_pull_request.rs::the_pr_column_opens_the_request_once_and_keeps_it`,
  `scheduler_attention.rs::an_idle_pr_agent_keeping_its_open_request_is_never_nudged`).
- An idle agent is nudged once for the situation it went quiet in
  (`::an_idle_agent_is_nudged_once_for_the_situation_it_went_quiet_in`), and
  an agent mid-turn is not nudged
  (`::an_agent_in_the_middle_of_a_turn_is_not_nudged`), while one up and
  never prompted is (`::an_agent_up_and_never_prompted_is_nudged`).
- An agent that reports nothing is flagged and then relaunched
  (`::an_agent_that_reports_nothing_is_flagged_and_then_relaunched`), one
  that keeps reporting is left alone
  (`::a_running_agent_that_keeps_reporting_is_left_alone`), and one that
  wedges after every relaunch fails its task
  (`::an_agent_that_wedges_after_every_relaunch_fails_its_task`). A retry
  of that task resumes the same session with its relaunches back, so its
  next silence is relaunched, not failed
  (`::a_retried_task_gets_its_relaunches_back`).
- An orchestrator of a finished goal raises no attention
  (`events.rs::an_orchestrator_of_a_finished_goal_raises_no_attention`).
- An agent that waits on its own question is not nudged, flagged or
  relaunched, however long it is silent
  (`scheduler_attention.rs::an_agent_waiting_on_its_question_is_left_alone`).
- A session waiting on a person is never nudged or relaunched
  (`scheduler_attention.rs::a_session_waiting_on_a_person_is_never_nudged`,
  `::a_running_agent_waiting_on_a_person_is_never_relaunched`), and an agent
  that reported an error is left alone
  (`::an_agent_that_reported_an_error_is_left_alone`).
- A wedged agent flagged for the user keeps the flag and is relaunched
  (`::a_wedged_agent_flagged_for_the_user_keeps_the_flag_and_is_relaunched`),
  and a `pr` agent whose open request reads ready raises no `waiting_user`
  of its own on its restart: that bare flag says nothing of a current
  approval, an open comment, a failing check or an unconfirmed
  mergeability, so it is the `pull_request` attention producer's own call
  (031), read fresh off the forge every time
  (`::a_pr_agent_whose_open_request_reads_ready_raises_no_waiting_user_on_its_restart`).
- A dead agent is reaped and its session retired
  (`acp_runtime.rs::a_dead_acp_agent_is_reaped_and_its_session_retired`), and
  a starting session is swept only once its grace window has run out
  (`scheduler_attention.rs::a_starting_session_is_swept_only_once_its_grace_window_has_run_out`).
- A vanished agent with work still active is flagged disconnected
  (`::a_vanished_agent_with_work_still_active_is_flagged_disconnected`), one
  nobody waits on is not raised
  (`::a_vanished_agent_nobody_is_waiting_on_is_not_raised`), and a column
  agent that cannot be resumed is flagged disconnected
  (`::a_step_agent_that_cannot_be_resumed_is_flagged_disconnected`).
- Resuming clears attention (`::resuming_a_session_clears_its_attention`), a
  superseded session drops it
  (`::a_superseded_session_drops_its_attention_when_the_replacement_starts`),
  and the sweep lets go of a blocked agent only once its work moved on
  (`::the_sweep_lets_go_of_a_blocked_agent_only_once_its_work_moved_on`).
- A prompt flag does not outlive its session
  (`::a_prompt_flag_does_not_outlive_the_session_it_was_raised_on`), and a
  stale one from before the daemon started is swept up
  (`::a_stale_prompt_flag_from_before_the_daemon_started_is_swept_up`).
- A task that could never be started fails with the reason on it
  (`::a_task_that_could_never_be_started_fails_with_the_reason_on_it`), and an
  orchestrator that can never be started gives up with one alarm
  (`::an_orchestrator_that_can_never_be_started_gives_up_with_one_alarm`).
- An open-file-limit launch failure names the descriptor limit and carries a
  30-second retry delay
  (`scheduler/mod.rs::an_open_file_limit_failure_names_the_limit_and_waits_before_retrying`),
  and a failure that met the shortage carries that same delay and the limit as
  its reason, whichever layer reported it — a read that failed spending no
  attempt
  (`::a_descriptor_shortage_is_waited_out_whichever_layer_noticed_it`).
- An open-file shortage buys one attempt at the agent, and the adjacent
  wakes add none, whether that attempt left a session row or not
  (`scheduler_attention.rs::a_descriptor_shortage_does_not_spend_adjacent_retry_attempts`).
- An orchestrator that dies the moment it starts is given up on, with one
  alarm and nothing started again — one alarm still after a sweep found a
  death whose retirement lagged behind it and raised its own
  (`::an_orchestrator_that_dies_the_moment_it_starts_is_given_up_on`), and a
  task whose agent does fails with the reason on it
  (`::a_task_whose_agent_dies_the_moment_it_starts_fails_with_the_reason_on_it`).
  The task test runs with neither a tick nor a window end in reach, so
  each death after the first is noticed by the end wake of rule 42 alone, and
  each ended session is retired without a tick. An end event from an old
  launch leaves a live successor running.
- A column agent heard from once that cannot be started again fails its task
  rather than being tried for ever
  (`::a_step_agent_heard_from_once_that_cannot_be_started_again_fails_its_task`).
- A session outliving its completed goal is killed
  (`::a_session_that_outlived_its_completed_goal_is_killed`).
- An orchestrator whose agent went away is resumed in its own row, on its
  conversation, with no new row beside it
  (`::an_orchestrator_whose_agent_went_away_is_resumed_in_its_own_row`).
- A resume passes over a newer launch that never had a prompt, and reopens
  the session that holds the work
  (`resume.rs::a_resume_passes_over_a_launch_that_never_had_a_prompt`).
- A burst of 100 events for one session costs a fixed 2 reconciles, whatever
  the size of the burst, and one event on its own is reconciled where it
  lands (`scheduler/coalesce.rs::a_burst_of_a_hundred_events_costs_two_reconciles`,
  `::the_number_of_reconciles_does_not_grow_with_the_burst`,
  `::a_single_event_is_reconciled_at_once`). Measured over the scheduler
  itself, the same burst fell from 106 reconciles to 4.
- The last wake of a burst is reconciled when the window ends
  (`::the_last_wake_of_a_burst_is_reconciled_when_the_window_ends`,
  `scheduler_attention.rs::the_wake_a_burst_of_events_ends_on_is_still_acted_on`),
  a session that keeps reporting is reconciled every window
  (`coalesce.rs::a_session_that_keeps_reporting_is_reconciled_every_window`),
  and one session's burst does not delay another session's first wake
  (`::each_session_has_a_window_of_its_own`).
- A turn that ends once the burst before it has settled is reconciled where
  it lands (`::a_wake_after_a_burst_has_settled_is_reconciled_at_once`), and
  a wake still folded into an open window is taken by a flush
  (`::a_flush_takes_every_wake_still_owed`,
  `scheduler_attention.rs::a_wake_folded_into_a_window_is_taken_by_a_flush`).
- A burst waiting behind a pass slower than a window still costs 2
  reconciles, where a window measured from the wake costs 100
  (`coalesce.rs::a_burst_behind_passes_slower_than_a_window_still_costs_two_reconciles`),
  and the same holds of the scheduler itself over the pass that starts a
  task's first column
  (`scheduler_attention.rs::a_burst_that_queues_behind_a_slow_reconcile_still_costs_two_reconciles`).
  A window still ends under a stream of wakes that never lets the channel
  empty, since a batch takes only what the channel held when it began
  (`scheduler_attention.rs::a_window_still_ends_under_a_stream_of_wakes_that_never_pauses`).
- Exhausted sessions prefer another agent at the same rank and keep no pinned
  effort
  (`auto_switch.rs::a_codex_exhaustion_switches_to_another_agent_at_the_same_rank`).
  A successful prompt response with limit metadata also triggers a switch
  (`auto_switch.rs::a_prompt_response_with_limit_metadata_switches_to_another_agent`).
  They prefer the same rank before moving up and then down
  (`scheduler/auto_switch.rs::tests::rank_ladder_prefers_another_agent_then_the_rank_above_then_below`).
  A chain avoids earlier models, notifies the orchestrator once per switch,
  clears attention after each successful switch, and stops at the budget
  (`auto_switch.rs::a_chain_never_revisits_a_model_and_stops_at_the_budget`,
  `::an_in_place_switch_does_not_return_to_the_exhausted_model`).
  Disabled switching stays flagged, and the task stays in progress
  (`auto_switch.rs::disabled_auto_switch_stays_exhausted`).

## Known gap

- No test pins that a prompt the runtime refuses gives its nudge back.
- OpenCode retries limits internally and sends no failed prompt the daemon can
  classify, so it cannot trigger an automatic switch.
- An automatic-switch notice waits in memory when no orchestrator is live. A
  daemon restart before delivery loses that notice.
- An automatic-retry notice (rule 50) is claimed before its prompt goes out
  and goes out at most once. A daemon crash between the claim and the
  delivery loses that notice. The retry itself stays scheduled.

- Startup reconnect precedes the first liveness sweep, and a changed forced setting does not replace the live agent
  (`acp_runtime.rs::reconnect_keeps_the_live_relay_place_when_the_forced_setting_changes`).
- A stale relay socket does not block startup, other reconnects, or the liveness sweep
  (`acp_runtime.rs::a_stale_relay_socket_does_not_block_other_reconnects_or_the_liveness_sweep`).
- A stale socket with no tmux server also reaches the liveness sweep
  (`acp_runtime.rs::a_stale_relay_socket_without_a_tmux_server_is_left_for_the_liveness_sweep`).

## Sources

`crates/ariadne-daemon/src/scheduler/` (`mod`, `goals`, `tasks`, `sweeps`,
`quiet`, `pull_requests`, `explanations`, `starts`),
`crates/ariadne-daemon/src/host_load.rs`, `crates/ariadne-daemon/src/attention.rs`,
`crates/ariadne-daemon/src/http/events.rs`.
