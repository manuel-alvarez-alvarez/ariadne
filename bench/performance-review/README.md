# Performance review

This report ranks the performance problems of the daemon and the desktop UI.
Each finding has a cause, a measurement, a confidence, a fix, a risk and a size.
The review changes no product code. The date of the measurements is 2026-12-29.

- [Results in short](#results-in-short)
- [Ranked findings](#ranked-findings)
- [The items of the request](#the-items-of-the-request)
- [What is healthy](#what-is-healthy)
- [What stays unknown](#what-stays-unknown)
- [Leftover processes](#leftover-processes)
- [Where the numbers come from](#where-the-numbers-come-from)
- [How the copy was kept inactive](#how-the-copy-was-kept-inactive)
- [Repeat the measurements](#repeat-the-measurements)
- [Report checks](#report-checks)

## Results in short

- The UI reads the complete task list again after each task event, on every screen.
- Each open pull request panel waits about 2 s for GitHub.
- The scheduler works again on each ended task without a goal, every 5 s.
  This work grows with the square of the number of those tasks.
- The connection hypothesis is **confirmed**. The browser allows 6 connections for each host.
  Each event stream uses one of them.
- Fix findings 1, 2 and 3 first. They also remove most of the slow reads behind finding 4.

Two causes are known, and other tasks fix them. This report does not rank them:

- The `git fetch` in `change_base` (`crates/ariadne-daemon/src/http/pull_requests.rs:1148`).
- The diff reloads that `ui/src/events/dispatch.ts` starts.
  The diff route took 1.8 s on average over 398 calls.

## Ranked findings

The rank is by what the user feels. The first finding is the most important.
"Real" is the daemon of the user on the test host. "Copy" is the isolated daemon.
A size **S** changes one or two functions. A size **M** changes some files in one area.
A size **L** changes a contract between the daemon and the UI.

| # | Finding | What the user feels | Confidence | Size |
| --- | --- | --- | --- | --- |
| 1 | [The task list is read whole after each task event](#1-the-task-list-is-read-whole-after-each-task-event) | The UI stops for 0.2 s, many times | High | M, then L |
| 2 | [A pull request panel waits for GitHub](#2-a-pull-request-panel-waits-for-github) | 2 s on each open and each change | High | M |
| 3 | [The scheduler works on ended tasks for ever](#3-the-scheduler-works-on-ended-tasks-for-ever) | CPU bursts, a slow daemon, a hot machine | High | S |
| 4 | [Slow reads use all the browser connections](#4-slow-reads-use-all-the-browser-connections) | The full UI waits for one slow group | High | M |
| 5 | [One CPU sample holds the host](#5-one-cpu-sample-holds-the-host) | Work does not start for a minute or more | High | S |
| 6 | [An ended session can keep its agent](#6-an-ended-session-can-keep-its-agent) | An agent works after its end; memory is lost | High for the fact, low for the cause | M |
| 7 | [The UI reads every session, page after page](#7-the-ui-reads-every-session-page-after-page) | A slower first screen, more each week | High | M |
| 8 | [Agent output stays in the database](#8-agent-output-stays-in-the-database-and-each-start-checks-it) | Slower starts, more disk use | High for growth, medium for the 4 s | S and M |
| 9 | [Telemetry grows by 570 MB each day](#9-telemetry-grows-by-570-mb-each-day) | Disk use, one CPU burst each hour | High | M |
| 10 | [Writes to GitHub block their request](#10-writes-to-github-block-their-request) | Agents wait 2 s to 6 s for each step | High | M |
| 11 | [Tests leave processes](#11-tests-leave-processes) | Little: about 0.3 GB, no CPU | High | S |
| 12 | [Long lists are drawn whole](#12-long-lists-are-drawn-whole) | A part of the stops in finding 1 | Medium | M |
| 13 | [Completed goals and `/v1/goals`](#13-completed-goals-and-v1goals) | Little today | Medium | S |
| 14 | [File work on async threads](#14-file-work-on-async-threads) | Little on 16 cores; a slower start after a large leftover | High | S |

### 1. The task list is read whole after each task event

**Cause**

- `ui/src/events/dispatch.ts:113` invalidates every task list on each `task_updated`.
- `ui/src/features/goals/attention.ts:169` (`useAttention`) keeps the full task list active.
  It uses the goals, tasks and sessions only for their loading state and errors.
- `ui/src/components/app-shell.tsx:290` mounts that hook on every screen.
- `crates/ariadne-daemon/src/http/tasks.rs:383` makes each row with its own queries.
  `crates/ariadne-daemon/src/http/convert.rs:289` runs about 14 queries for each task (N+1).
- `crates/ariadne-daemon/src/http/tasks.rs:354` has no page and no short form.
- `crates/ariadne-store/src/task_agents.rs:279` loads whole skill documents to get their names.

**Measurement**

| Case | Tasks | Size | Time |
| --- | --- | --- | --- |
| Real, one read | 60 | 226 KB | 38 ms |
| Real, 2,327 reads in 22 h | up to 60 | | 31 ms on average, 35 reads in the busiest minute |
| Copy, tasks with goals | 1,200 | 5.2 MB | 0.7 s to 0.9 s |
| Copy, mixed tasks, with finding 3 active | 1,200 | 4.5 MB | 1.9 s to 3.6 s |

- One `task_updated` event reads the full list again in 0.7 s to 0.9 s.
  This occurs on `/`, on `/settings` and on `/skills`.
- The main thread then stops 3 or 4 times, for 67 ms to 251 ms each time (Chromium).
  WebKit gave stops of 113 ms to 369 ms.
- SQLite needs only 145 ms of that time. The other time is round trips and decoding.
- Four readers at the same time wait 2.0 s each. Six readers wait 3.3 s each.

**Repeat:** [the UI and the task list](#the-ui-and-the-task-list-findings-1-4-7-and-12).

**Confidence:** high. The code and two browser engines agree.

**Fix**

1. Stop the full reads in `useAttention`. The attention route already gives the items.
2. Put the changed task into the cached lists, as `patchSessionLists` does for sessions.
3. Read the parts of all tasks in groups, as `/v1/goals` does in `goal_parts.rs`.
4. Then add a short row and pages to `/v1/tasks`.

**Risk:** low for steps 1 to 3. A filtered list can keep a task that left its filter.
Step 4 changes a public contract, so its risk is medium.

**Size:** M for steps 1 to 3. L for step 4.

### 2. A pull request panel waits for GitHub

**Cause**

- The panel reads `GET /v1/repositories/{id}/pull-requests/{number}`
  (`ui/src/features/pull-requests/queries.ts:47`).
- `crates/ariadne-daemon/src/http/pull_requests.rs:440` calls `read_now` (`:124`) in the handler.
  It does this also when the daemon holds a recent read.
- `crates/ariadne-daemon/src/forge/github/details.rs:190` makes `gh` calls in sequence:
  the request, then its checks and its comparison. Four other groups run beside them.
- Each `pull_requests_changed` event reads the panel again.
- The comments route (`crates/ariadne-daemon/src/http/pull_requests.rs:616`) also calls `read_now`.

**Measurement**

- Real, 22 h: 475 calls, 1.96 s on average. 100% took more than 1 s.
- `GET /v1/pull-requests/{id}` answers from the held read. It took 2 ms over 1,811 calls.
- `GET /v1/pull-requests/{id}/comments` took 2.04 s on average over 96 calls.
  So the sample of 2.0 s in the request is the normal time. Only agents call this route.

**Repeat:** [the real daemon](#the-real-daemon-findings-2-5-6-9-10-and-11). The review sent no forge call of its own.

**Confidence:** high.

**Fix**

1. Answer the panel at once from the held read (`crates/ariadne-daemon/src/http/pull_requests.rs:205`).
2. Refresh in the background, and send `pull_requests_changed` only when the data changes.
3. Join identical forge reads that run at the same time.
4. Keep the direct read for agents until a freshness rule exists.

**Risk:** medium. The user can see data that is some seconds old. Show its age.
The capability `pull-requests` says that a session never gets an earlier read.

**Size:** M.

### 3. The scheduler works on ended tasks for ever

**Cause**

- `crates/ariadne-daemon/src/scheduler/mod.rs:582` queues all tasks without a local goal.
  The pass runs every 5 s (`crates/ariadne-daemon/src/timeouts.rs:272`).
- `crates/ariadne-store/src/remote_tasks.rs:316` returns the ended tasks too.
  The path for tasks with a goal removes them (`scheduler/mod.rs:631`). This path does not.
- Each finished task then runs `cleanup_task` (`scheduler/tasks.rs:122`).
  That starts one `git rev-parse` (`crates/ariadne-daemon/src/launcher.rs:1578`).
- Each finished task also calls `dependents_of` (`scheduler/tasks.rs:780`).
  Without a goal, this reads the complete `task_index` view.
- So N ended tasks cause N reads of N rows, and N processes, every 5 s.

**Measurement**

| Copy, no work to do | Mean CPU | Highest CPU |
| --- | --- | --- |
| 60 tasks | 0.9% | 5% |
| 300 tasks, no goal | 26% | 106% to 111%, 1 s in each 5 s |
| 600 tasks, no goal | 94% | 140% to 153% |
| 1,200 tasks, with and without a goal | 155% to 167% | continuous |
| 1,200 tasks, all with a goal | 5.9% | 24% |

- A second run with 300 tasks had the same burst in each 5 s. Another build used the full host then.
  The bursts were 49% to 59% high and 1 s to 3 s long.
- The copy ran 669 `git` calls in about 12 s, with 246 such tasks.
- During one task list read, the full `task_index` query ran 179 times.
  Its mean was 17 ms and its total was 3.1 s.
- Real: one pass took 0.8 ms after the first start. It took 33 ms in a quiet night,
  with about 30 such tasks. It took 39 ms to 124 ms in the busy hours.

This finding is the probable cause of the CPU bursts of 60% to 108%.
The height agrees, and it changes with the load of the host.
It is also the probable cause of the 1.13 s `task_index` query.
Many full reads then compete for 4 read connections (`crates/ariadne-store/src/lib.rs:286`).

**Repeat:** [the scheduler](#the-scheduler-findings-3-and-13). It counts the CPU, the `git` calls and the queries.

**Confidence:** high for the cause. Medium for its share on the other daemon of the user.

**Fix**

1. Queue an ended task only while it has a worktree, a branch to delete or a live session.
2. Record the completed cleanup, so that the `git` check does not run again.
3. Select the dependents with a query on the dependency table.

**Risk:** low to medium. A failed cleanup must stay in the queue, or its worktree stays.

**Size:** S.

### 4. Slow reads use all the browser connections

**Verdict: the hypothesis is confirmed.** The limit is in the browser and not in the daemon.

**Cause**

- The daemon speaks HTTP/1.1, so WebKit and Chromium open 6 connections for each host.
- `ui/src/events/stream.ts:21` keeps one connection for the events of each host.
- The session view (`ui/src/features/sessions/trajectory/trajectory-stream.ts:12`)
  and the log view (`ui/src/features/system/daemon-log-stream.ts:26`) each add one.
- Findings 1 and 2 supply the slow reads.

**Measurement** (WebKit; Chromium gave the same limits)

| Open streams | Slow reads (2 s) | Fast read waits |
| --- | --- | --- |
| 0 | 5 | 4 ms |
| 0 | 6 | 1,904 ms |
| 1 | 4 | 4 ms |
| 1 | 5 | 1,906 ms |
| 2 | 4 | 1,904 ms |
| 3 | 3 | 1,907 ms |
| 1 | 5 reads of `/v1/tasks` | 2,480 ms |

Without a browser, `/v1/health` stayed at 1 ms beside 6 task list readers.
`/v1/repositories` had a median of 2.3 ms and a maximum of 64 ms.

**Repeat:** [the UI and the task list](#the-ui-and-the-task-list-findings-1-4-7-and-12).

**Confidence:** high for the limit. How often the real UI reaches it was not measured.

**Fix**

1. Do findings 1 and 2 first.
2. Send all the live data of a host through one stream.
3. Limit the slow reads of the UI to 2 at a time for each host.
4. As an alternative, serve HTTP/2. Browsers require TLS for it, so this is a larger change.

**Risk:** low for steps 1 and 3. Medium for step 2, because the replay rules differ.

**Size:** M.

### 5. One CPU sample holds the host

**Cause**

- `crates/ariadne-daemon/src/timeouts.rs:288` samples the host every 5 s.
- `crates/ariadne-daemon/src/host_load.rs:297` starts a hold on one sample at the limit.
  No average and no second sample is necessary.
- The hold ends 60 s after the load falls (`timeouts.rs:291`).
- A build uses all the cores for some seconds. The agents of Ariadne run such builds.

**Measurement**

- Real log: 5 holds in 24 minutes, 490 s in total. So work was held for about a third of that time.

  | Start (UTC) | CPU at the start | Duration |
  | --- | --- | --- |
  | 14:39:23 | 99.8% | 80 s |
  | 14:44:43 | 99.9% | 65 s |
  | 14:47:48 | 91.4% | 110 s |
  | 14:57:03 | 100.0% | 170 s |
  | 15:02:13 | 95.7% | 65 s |

- No load test of this review ran at the start of the first and the last hold.
  A test of this review ran during the third and the fourth.
- The sampler recorded 13 minutes. The host had a median of 21% and was at 90% or more for 59 s.
- A replay with 5 s samples gives 2 holds, as in the real log for that time.
  A replay with an average of 30 s gives 1 hold.

**Repeat:** [the real daemon](#the-real-daemon-findings-2-5-6-9-10-and-11). It lists each hold with its duration.

**Confidence:** high.

**Fix:** use an average of 30 s to 60 s for the CPU, or ask for some samples in sequence.
Keep the immediate hold for memory and disk.

**Risk:** low. The host can start one more agent before a real overload is seen.

**Size:** S.

### 6. An ended session can keep its agent

**Cause**

- `crates/ariadne-daemon/src/launcher.rs:1597` marks the session as ended before its agent stops.
- `crates/ariadne-daemon/src/acp.rs:2961` writes a warning when the relay does not stop.
  No code tries again.
- `crates/ariadne-daemon/src/acp.rs:1127` reads only live sessions at a start.
  So no pass looks for a relay whose session has ended.
- The reason that this stop did not work is not known. The log has no warning about it.

**Measurement**

- Real: one relay and its agent were alive 15.8 h after the end of their session.
  The task of the session is finished.
- The log has the kill at 23:01:31 UTC. The agent then sent events until 23:03:58 UTC.
- The agent process holds 118 MB. The `relays` directory holds the files of old sessions too.

**Repeat:** `leftovers.py` lists the relay with its children, because its directory was deleted.
Then read the row of its session in `agent_sessions`. Open the database with `mode=ro`.

**Confidence:** high for the fact, from one case. Low for the cause of the failed stop.

**Fix:** at the start and every some minutes, compare the relay panes with the live sessions.
Stop each relay that has no live session. Log each stop that fails.

**Risk:** medium. A wrong comparison stops an agent that works. Check the launch id.

**Size:** M.

### 7. The UI reads every session, page after page

**Cause:** `ui/src/features/sessions/queries.ts:99` reads all sessions, 200 at a time, in sequence.
The hook of finding 1 starts this read on every screen, and does not use its rows.

**Measurement**

- Copy, 2,628 sessions: 14 reads in sequence for the first screen.
  One page took 67 ms to 158 ms, so the full read takes 1 s to 2 s.
- The user made 93 sessions in 22 h. At that rate, 2,628 sessions are about 4 weeks of work.

**Repeat:** [the UI and the task list](#the-ui-and-the-task-list-findings-1-4-7-and-12).

**Confidence:** high.

**Fix:** read the live sessions first. Read ended sessions only on the screen that shows them, by page.

**Risk:** low to medium. A task view must ask for its own ended sessions.

**Size:** M.

### 8. Agent output stays in the database, and each start checks it

**Cause**

- `crates/ariadne-store/src/sessions.rs:84` stores each output frame of a relay.
  `:101` marks it as processed. No code deletes it while its session exists.
- `agent_events` also has no limit.
- `crates/ariadne-store/src/lib.rs:270` runs `PRAGMA foreign_key_check` on each start.
  It does this also when no migration ran. The check reads every row with a reference.

**Measurement**

- Real, after about 22 h: the database had 194 MB. `relay_outputs` had 123 MB and `agent_events` 56 MB.
- 107.6 MB of that was processed output of ended sessions. That is about 55% of the file.
- Copy, 221 MB on the NVMe disk: the check took 333 ms to 349 ms with a cold file cache.
  It took 69 ms to 76 ms with a warm cache. It found no violation.
- With a cold cache, `agent_events` took 175 ms and `relay_outputs` 93 ms.
- The copy on the disk was ready 657 ms after its start. Copies in memory needed 350 ms to 530 ms.

The delay of 4 s was **not** reproduced. The check grows with these two tables.
At the cold rate of this disk, 4 s is a database of about 2.5 GB. This is an estimate.
A slower disk needs less data for the same delay. The review did not have that database.

**Repeat:** [the start](#the-start-finding-8).

**Confidence:** high for the growth and for the unnecessary check. Medium for the 4 s.

**Fix**

1. Run the check only after a migration ran.
2. Delete the processed frames when their session ends.
3. Then decide a limit for the age of `agent_events`.

**Risk:** low for step 1. Step 2 must keep the frames that a reconnect needs.
Step 3 removes history, so the user must decide.

**Size:** S for step 1. M for steps 2 and 3.

### 9. Telemetry grows by 570 MB each day

**Cause**

- `crates/ariadne-daemon/src/telemetry/mod.rs:70` exports every series each 60 s, changed or not.
- `ui/src/telemetry/telemetry.ts:11` exports each 5 s when the desktop diagnostics are on.
- `crates/ariadne-daemon/src/config.rs:133` keeps the samples for 7 days.
- `crates/ariadne-store/src/telemetry/metrics.rs:390` reads the old samples without a fitting index.
  SQLite walks the full `idx_metric_samples_series_ts` index.
- `:469` then updates each row alone, in one transaction.

**Measurement**

- Real, 0.92 days: 524 MB, 2.1 million samples and 3,689 series.
- At this rate, 7 days give about 4 GB and 16 million samples. This is an estimate.
- The hourly read took more than 1 s in 9 hours, and 3.3 s at most, for 133,534 rows.
- The busiest minute of the daemon (46% CPU on average) was this pass.

**Repeat:** [the real daemon](#the-real-daemon-findings-2-5-6-9-10-and-11).

**Confidence:** high. The size after 7 days is an estimate.

**Fix**

1. Do not store a sample when its value did not change.
2. Add a partial index on the samples with `rolled_up = 0`.
3. Update the rows with one statement for each group.

**Risk:** low to medium. A query must read a missing sample as "no change".

**Size:** M.

### 10. Writes to GitHub block their request

**Cause:** these handlers wait for `gh` or `git` before they answer:

- `crates/ariadne-daemon/src/http/channel.rs:45` opens a request.
- `crates/ariadne-daemon/src/http/pull_requests.rs:691` replies to a comment.
- `:1190` sends a review, and `:1460` asks for a review.
- `:646` reads all the details to return one comment.

**Measurement** (real, 22 h)

| Request | Calls | Average |
| --- | --- | --- |
| Open a pull request | 25 | 6.2 s |
| Reply to a comment | 38 | 3.3 s |
| Read one comment | 4 | 2.0 s |
| Send a review | 57 | 1.8 s |
| Ask Ariadne for a review | 24 | 1.3 s |
| Resolve a comment | 41 | 0.8 s |

**Repeat:** [the real daemon](#the-real-daemon-findings-2-5-6-9-10-and-11).

**Confidence:** high for the times. The part of each `gh` call was not measured.

**Fix:** after a write, use its answer and do not read all the details again.
Read one comment with one call. Show the progress in the UI.

**Risk:** medium. A retry must not send the same comment two times.

**Size:** M.

### 11. Tests leave processes

**Cause**

- `crates/ariadne-daemon/tests/it/common/mod.rs:128` stops the tmux server in a `Drop`.
  A test that is killed does not run it. Three servers came from such homes.
- 18 servers came from reproduction scripts of pull request reviews.
  Those scripts start a daemon with tmux and do not stop the relays.
- A relay continues when its home is deleted. All 21 homes are gone.

**Measurement:** 21 tmux servers and 27 relays, 2.8 h to 5.8 h old. They use no CPU.
With their 16 stand-in agents, they hold about 320 MB. See [the list](#leftover-processes).

**Repeat:** [the real daemon](#the-real-daemon-findings-2-5-6-9-10-and-11).

**Confidence:** high for the list. Medium for the killed tests, which no log proves.

**Fix**

1. End a relay when its home does not exist for some seconds.
2. Tell reviewers to stop the tmux server of each reproduction.
3. Set `session_place = "none"` in reproductions that do not test tmux.

**Risk:** low. A short disk error must not end a relay.

**Size:** S.

### 12. Long lists are drawn whole

**Cause:** the board draws a card for each shown task (`ui/src/features/goals/goal-board.tsx:416`).
The UI has no virtual list.

**Measurement:** the first screen had about 7,000 DOM nodes with 1,200 tasks.
It stopped the main thread for 132 ms to 220 ms, 5 times (Chromium). WebKit stopped for 241 ms to 632 ms.
The review did not separate the drawing from the JSON decoding.

**Repeat:** [the UI and the task list](#the-ui-and-the-task-list-findings-1-4-7-and-12).

**Confidence:** medium.

**Fix:** do finding 1 first and measure again. Then draw only the rows in view.

**Risk:** medium. Keyboard movement and text search need the rows.

**Size:** M.

### 13. Completed goals and `/v1/goals`

**Cause**

- `crates/ariadne-daemon/src/scheduler/goals.rs:125` reads the tasks and sessions of each
  completed goal, every 5 s.
- `/v1/goals` has no page. The UI reads all goals on every screen (finding 1).

**Measurement**

- Copy, 205 goals: `/v1/goals` gave 617 KB in 31 ms to 35 ms, and 923 KB in 54 ms to 63 ms.
- The complete idle cost with 205 goals and 1,200 tasks was 5.9% CPU.

**Repeat:** [the scheduler](#the-scheduler-findings-3-and-13), with the home that has goals.

**Confidence:** medium. The share of the goals in the 5.9% was not measured.

**Fix:** skip a completed goal that has no worktree and no live session. Give the lists a short row.

**Risk:** low.

**Size:** S.

### 14. File work on async threads

**Cause**

- `crates/ariadne-daemon/src/skill_bundle.rs:107` writes each file of a skill with `std::fs`.
  The skill update calls it in the handler, and `crates/ariadne-daemon/src/http/skills.rs:186`
  then deletes the old files. One lock makes the updates run in sequence.
- `crates/ariadne-daemon/src/launcher.rs:2482` deletes a cut worktree with `std::fs`
  when `git` cannot. At a start, this occurs before the daemon answers (`:2420`).

**Measurement** (copy, on the NVMe disk, 5 updates for each row)

| Files in the skill | Update, median | Slowest `/v1/health`, 1 async thread | Slowest `/v1/health`, 16 async threads |
| --- | --- | --- | --- |
| 0 | 6 ms | 4.5 ms | 1.6 ms |
| 100 | 10 ms to 12 ms | 8.6 ms | 1.9 ms |
| 1,000 | 59 ms to 63 ms | 56 ms | 1.9 ms |
| 10,000 | 580 ms to 592 ms | 479 ms | 1.4 ms |

With one async thread, a health read waits as long as the thread is blocked.
So an update with 10,000 files blocks its thread for about 0.5 s.
With the default of 16 threads, the other requests did not wait.

| Files in a cut worktree at the start | Daemon ready after |
| --- | --- |
| none | 341 ms to 351 ms |
| 20,000 | 891 ms |
| 100,000 | 3,024 ms |

A cut worktree holds only the files of the repository. This repository has about 1,500 files.

**Repeat:** [the file work](#the-file-work-finding-14).

**Confidence:** high for the block and its size. High that the user feels little on 16 cores.

**Fix:** move the file work of the skill update to `spawn_blocking`.
Delete stale cut worktrees in the background, after the daemon answers.

**Risk:** low. The skill lock must stay held until the file work ends.

**Size:** S.

## The items of the request

| Item | Answer | Finding |
| --- | --- | --- |
| Slow reads use the connections of the web view | Confirmed: 6 for each host, streams included | 4 |
| `/v1/tasks` gives 4.5 MB in 0.47 s | Reproduced in size with 1,200 tasks: 0.7 s to 3.6 s | 1 |
| `/v1/goals` gives 820 KB | Reproduced: 617 KB to 923 KB in 31 ms to 63 ms | 13 |
| `task_index` took 1.13 s | Probable cause: hundreds of full reads in each pass. Not seen again | 3 |
| `foreign_key_check` delays the start by 4 s | Not reproduced: 0.35 s cold and 0.07 s warm on 221 MB. It runs without need and grows | 8 |
| Pull request comments took 2.0 s | It is the normal time: 2.04 s over 96 calls | 2 |
| CPU bursts of 60% to 108% | Reproduced: 49% to 111% with 300 ended tasks | 3 |
| The host hold starts and lifts | Seen: 5 holds in 24 minutes, of 65 s to 170 s | 5 |
| Tests leave tmux servers and relays | Seen: 21 servers and 27 relays | 11 |

Other problems that the review found:

| Type | Findings |
| --- | --- |
| Network calls in handlers | 2, 10 |
| Broad invalidations | 1 |
| N+1 queries | 1, 3, 13 |
| Blocking work on async threads | 14 |
| Slow rendering | 1, 12 |
| Growth without limit | 3, 7, 8, 9 |

## What is healthy

- The daemon answers fast reads in 1 ms to 3 ms beside 6 slow readers.
- `/v1/attention` took 4 ms on average over 43,709 calls.
- `/v1/pull-requests` took 6 ms and `/v1/goals` 1 ms on average.
- The task diff took 14 ms on average. The steps of a turn took 14 ms.
- `/v1/goals` reads its parts in groups. It has no N+1 query.
- `/v1/tasks?status=in_progress` took less than 1 ms on the copy.
- The host sample and the transcript reads already run in `spawn_blocking`.
- The usual delete of a worktree runs in an asynchronous `git` process (`crates/ariadne-daemon/src/gitwt.rs:682`).
- Session events change the cached session lists in place.
- The daemon used 1% of one core as a median over 1,327 minutes.
- The real log has 10 slow statements in 22 h. All are from telemetry.
- The start of the daemon took 0.35 s to 0.66 s on a copy of about 200 MB.

`GET /v1/events?limit=100` gave 1.5 MB in 10 ms, because the payloads are large.
The UI filters this read, so it is not a finding.

## What stays unknown

- **The other daemon.** The figures of 4.5 MB, 820 KB, 1.13 s and 4 s come from a different daemon.
  Nothing listened on `127.0.0.1:7676` on the test host, so the review could not read that daemon.
  Run `telemetry_report.py` there to get its scheduler time, its holds and its CPU.
- **The 4 s start.** The size and the disk of that database are not known.
- **The 1.13 s query.** This host has no such statement in its log.
- **The failed stop of finding 6.** One case is not sufficient to find the reason.
- **Real connection use.** The review did not record how many reads the real UI has open.
- **The parts of a forge read.** The time of each `gh` call was not measured.
- **The macOS web view.** The test used the WebKit of Playwright on Linux.
- **Long sessions.** The review did not measure the drawing of a very long session.

## Leftover processes

A snapshot at 15:38, before any work, has all these processes. This task started none of them.
This task stopped none of them. The age is the age at 15:52. The parent of each server is `systemd --user`.

| tmux server | Relays | Age | Home (deleted) |
| --- | --- | --- | --- |
| 495499 | 495500 | 5.8 h | `/tmp/repro-pr658-lpvuapp_` |
| 507845 | 507849 | 5.7 h | `/tmp/pr653-repro-b5it5ivz` |
| 514525 | 514526 | 5.7 h | `/tmp/repro-pr658-4avwyqsy` |
| 515763 | 515764 | 5.7 h | `/tmp/repro-pr658-g3bixz24` |
| 516214 | 516215 | 5.7 h | `/tmp/pr653-env-2chj__nq` |
| 519442 | 519443 | 5.7 h | `/tmp/repro-pr658-s50oy1a_` |
| 522381 | 522383 | 5.7 h | `/tmp/repro-pr658-7jw3tzi9` |
| 525573 | 525574 | 5.7 h | `/tmp/repro-pr658-5ygbbd6o` |
| 620504 | 620505 | 5.6 h | `/tmp/repro-pr661-4ra0g37a` |
| 695596 | 695597 | 5.4 h | `/tmp/pr653-repro-fx80pfa4` |
| 695741 | 695742 | 5.4 h | `/tmp/pr653-env-dcbb9b0w` |
| 755986 | 755989 | 5.4 h | `/tmp/pr663-repro-a80c2qws` |
| 768340 | 768341, 768371, 768405, 768443 | 5.4 h | `/tmp/pr663-burst-8_cdgzf1` |
| 776612 | 776613 | 5.4 h | `/tmp/pr663-stacked-gw53_p5n` |
| 777126 | 777127 | 5.4 h | `/tmp/pr663-stacked-rzud2af7` |
| 777712 | 777713 | 5.4 h | `/tmp/pr663-stacked-vz2ewegw` |
| 778264 | 778265, 778295, 778329, 778365 | 5.4 h | `/tmp/pr663-burst-4sl3x2zd` |
| 847979 | 847980 | 5.3 h | `/tmp/repro-pr661-zblpat96` |
| 1347747 | 1347750 | 4.7 h | `/tmp/.tmpRUSMMT` |
| 1621858 | 1621859 | 4.2 h | `/tmp/.tmpvlewjU` |
| 2047276 | 2047277 | 2.8 h | `/tmp/.tmpEe1GrF` |

Sixteen stand-in agents (`python3`) run under those relays: 507914, 516235, 695619, 695765, 756015,
768361, 768392, 768427, 768467, 776636, 777148, 777733, 778285, 778316, 778351 and 778391.

One more group is in the real home. Its relay was 15.8 h old, and its session has ended.
See [finding 6](#6-an-ended-session-can-keep-its-agent). All its processes are leftovers:

| Process | Parent | What it is |
| --- | --- | --- |
| 2539881 | 2032305 | the relay |
| 2539925 | 2539881 | the agent adapter (`node`) |
| 2539984 | 2539925 | the agent (`claude`), 118 MB |
| 2540015 | 2539984 | its `ariadne mcp serve` |

The parent 2032305 is the tmux server of the user. Live sessions use it, so it is not a leftover.

The total is 68 processes: 21 servers, 27 relays, 16 stand-in agents and the 4 processes above.
A second search looked at every process of the user that started before the work.
It looked for deleted directories, builds, tests and agents. It found no other leftover.

## Where the numbers come from

- **Host:** Linux, 16 logical cores, 62 GB of memory, NVMe disk. Other agents and builds ran beside the tests.
- **Real daemon:** a worker daemon of the user, on its unix socket. It got single `GET` requests alone.
- **Real history:** its `telemetry.db` and `ariadne.db`, opened with `mode=ro`.
- **Copy:** a separate daemon with a temporary `ARIADNE_HOME`. All load tests and all profiling ran there.
- **Binary:** the installed build of commit `3f35f837`, copied to `/tmp`.
- **Line numbers:** commit `600e504c`. The two commits have the same code for findings 1 and 3.
  In the store crate, they differ by 4 lines in `display_state.rs`.
- **Task count:** 1,200 tasks give the 4.5 MB of the request. The clones copy real rows with new ids.

## How the copy was kept inactive

The copy must start no agent and must not contact GitHub. Two layers make sure of this.

**The data.** `make_home.py` copies with `mode=ro` and the backup function of SQLite. Then it:

- disables each forge integration and deletes the webhook secrets
- disables the tunnel and deletes the other hosts
- deletes the gateways, the decision model, the installed agents and the retries
- ends each live session, open task and open goal
- stops when any of that work is left

**The sandbox.** `sandbox.sh` runs the daemon in `bwrap`:

- Its network namespace has only `lo`. It has no route.
- Its process table is its own. All its processes end with the script.
- It cannot see the real home, an agent CLI or the credentials of `gh`.
- Its `gh` is a script that always fails.

**The proof.** `check_sandbox.py` looked at the running sandbox for 20 s:

- The network namespace was different from the host. The devices were `lo` alone, and the routes were 0.
- The only processes were `ariadned` and `bwrap`.
- In a separate run with `LOG_GIT=1`, the `git` log had only `rev-parse` calls.
- `make_home.py` printed 0 for integrations, tunnel, hosts, goals, tasks and sessions.

The first start tried to install one agent from the copied settings. The sandbox blocked the download.
`make_home.py` now deletes that setting too.

## Repeat the measurements

You need Linux, `bwrap`, Python 3, `curl`, `git`, Node and the packages of `ui/`.
Copies hold session text. Keep them outside Git, and delete them after the test.

| Script | What it does |
| --- | --- |
| `make_home.py` | Makes a temporary home from a read-only copy, and adds tasks and goals |
| `sandbox.sh`, `start.sh` | Run one daemon on that home in the sandbox. They refuse a home in use |
| `guard.sh` | Makes those scripts refuse the real home and each home that `make_home.py` did not make |
| `stop.sh` | Ends that daemon, and returns only when it has ended |
| `check_sandbox.py` | Proves the isolation of a running sandbox |
| `sample_cpu.py` | Records the CPU of a process and of the host, and replays the hold rule |
| `load.py` | Reads one route in parallel, with fast reads beside it |
| `browser_bench.mjs` | Tests the connection limit and the app in WebKit or Chromium |
| `task_list_queries.py` | Times each query behind `/v1/tasks` on a copy |
| `startup_check.py` | Times `PRAGMA foreign_key_check` on a copy |
| `statements.py` | Adds up the statements in a sandbox log |
| `telemetry_report.py` | Reports routes, passes, CPU, holds and growth from `telemetry.db` |
| `file_work.py` | Measures how long file work blocks an async thread or a start |
| `leftovers.py` | Lists each leftover process with all its children, and stops none |

Each part below is complete. It makes its own home, stops each daemon and deletes the home.
Run the parts one after the other, from this directory. Parallel runs change the results.
`start.sh` prints the number of async threads that the new daemon has.

### Prepare

Copy the daemon and build the UI, both outside the source tree:

```sh
cp "$(command -v ariadned)" /tmp/perf-ariadned
(cd ../../ui && npm ci && npx vite build --outDir /tmp/perf-ui --emptyOutDir)
```

Prove the isolation before the first test:

```sh
./make_home.py --home /tmp/perf-proof
./start.sh /tmp/perf-proof /tmp/perf-ariadned 120
./check_sandbox.py /tmp/perf-proof/sandbox.json --watch 20
./stop.sh /tmp/perf-proof
rm -r /tmp/perf-proof
```

### The UI and the task list (findings 1, 4, 7 and 12)

Use `chromium` in place of `webkit` for the other engine.

```sh
./make_home.py --home /tmp/perf-tasks --tasks 1200 --goals 200 --kind goal --failed-task
./start.sh /tmp/perf-tasks /tmp/perf-ariadned 600
./load.py /tmp/perf-tasks
UI_DIST=/tmp/perf-ui node browser_bench.mjs connections /tmp/perf-tasks ../../ui webkit
UI_DIST=/tmp/perf-ui node browser_bench.mjs app /tmp/perf-tasks ../../ui webkit
./stop.sh /tmp/perf-tasks
./task_list_queries.py /tmp/perf-tasks/ariadne.db
rm -r /tmp/perf-tasks
```

### The scheduler (findings 3 and 13)

Record the CPU of a daemon with no work. The last home has goals, for comparison:

```sh
for load in "goalless 300 0" "goalless 600 0" "mixed 1200 0" "goal 1200 200"; do
  read -r kind tasks goals <<< "$load"
  ./make_home.py --home /tmp/perf-idle --kind "$kind" --tasks "$tasks" --goals "$goals"
  ./start.sh /tmp/perf-idle /tmp/perf-ariadned 120
  ./sample_cpu.py record --pid "$(cat /tmp/perf-idle/daemon.pid)" --seconds 30 --out /tmp/perf-idle.csv
  ./stop.sh /tmp/perf-idle
  echo "== $load"
  ./sample_cpu.py report /tmp/perf-idle.csv
  rm -r /tmp/perf-idle /tmp/perf-idle.csv
done
```

Count the `git` calls of 12 s:

```sh
./make_home.py --home /tmp/perf-git --kind goalless --tasks 300
LOG_GIT=1 ./start.sh /tmp/perf-git /tmp/perf-ariadned 60
sleep 12
./stop.sh /tmp/perf-git
grep -c rev-parse /tmp/perf-git/git-calls.log
rm -r /tmp/perf-git
```

Add up the queries that run during one task list read:

```sh
./make_home.py --home /tmp/perf-queries --kind mixed --tasks 1200
RUST_LOG=info,sqlx::query=debug ./start.sh /tmp/perf-queries /tmp/perf-ariadned 60
curl -s -o /dev/null --unix-socket /tmp/perf-queries/ariadne.sock http://localhost/v1/tasks
./stop.sh /tmp/perf-queries
./statements.py /tmp/perf-queries/daemon.log
rm -r /tmp/perf-queries
```

### The start (finding 8)

```sh
./make_home.py --home /var/tmp/perf-start
./startup_check.py /var/tmp/perf-start/ariadne.db
./start.sh /var/tmp/perf-start /tmp/perf-ariadned 60
./stop.sh /var/tmp/perf-start
rm -r /var/tmp/perf-start
```

### The file work (finding 14)

`/var/tmp` is on the disk. `/tmp` can be in memory, which makes the file work faster.
The two loops start a new daemon for each case, after the old one has ended:

```sh
./make_home.py --home /var/tmp/perf-files
for workers in 1 ""; do
  WORKERS=$workers ./start.sh /var/tmp/perf-files /tmp/perf-ariadned 90
  ./file_work.py update /var/tmp/perf-files
  ./stop.sh /var/tmp/perf-files
done
for files in 0 20000 100000; do
  ./file_work.py plant /var/tmp/perf-files "$files"
  sync -f /var/tmp/perf-files
  echo "== $files files in a cut worktree"
  ./start.sh /var/tmp/perf-files /tmp/perf-ariadned 60
  ./stop.sh /var/tmp/perf-files
done
rm -r /var/tmp/perf-files
```

### The real daemon (findings 2, 5, 6, 9, 10 and 11)

These commands only read. The sampler reads `/proc` for 10 minutes:

```sh
./telemetry_report.py
./leftovers.py
./sample_cpu.py record --pid "$(systemctl --user show -p MainPID --value ariadned)" --seconds 600 --out /tmp/perf-real.csv
./sample_cpu.py report /tmp/perf-real.csv
```

### Clean up

```sh
rm -r /tmp/perf-ui /tmp/perf-ariadned /tmp/perf-real.csv
```

## Report checks

Run these checks from the repository root:

```sh
python3 -m py_compile bench/performance-review/*.py
for script in guard sandbox start stop; do bash -n bench/performance-review/$script.sh; done
node --check bench/performance-review/browser_bench.mjs
git diff --check
```

Also make sure that each relative Markdown link has a target.
