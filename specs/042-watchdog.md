---
id: watchdog
status: current
updated: 2026-12-05
areas: [api, cli, core, daemon, mcp, store, ui]
commits: []
tests:
  - crates/ariadne-daemon/tests/it/watchdog.rs
  - crates/ariadne-daemon/tests/it/watchdog_session.rs
  - crates/ariadne-daemon/tests/it/watchdog_chat.rs
  - crates/ariadne-daemon/tests/it/watchdog_policy.rs
  - crates/ariadne-daemon/tests/it/watchdog_recovery.rs
  - crates/ariadne-daemon/tests/it/watchdog_read.rs
  - crates/ariadne-daemon/tests/it/watchdog_actions.rs
  - crates/ariadne-daemon/tests/it/scheduler_attention.rs
  - crates/ariadne-daemon/tests/it/watchdog_questions.rs
  - crates/ariadne-daemon/tests/it/far_tasks/watchdog.rs
  - crates/ariadne-daemon/tests/it/watchdog_incidents.rs
  - crates/ariadne-daemon/tests/it/watchdog_moves.rs
  - crates/ariadne-daemon/src/telemetry/retention.rs
  - crates/ariadne-daemon/src/watchdog/typed.rs
  - crates/ariadne-daemon/src/watchdog/limits.rs
  - crates/ariadne-store/tests/store.rs
  - crates/ariadne-cli/src/commands/watchdog.rs
  - crates/ariadne-cli/tests/watchdog.rs
  - crates/ariadne-cli/src/commands/mcp.rs
  - crates/ariadne-cli/src/commands/mcp/tools.rs
  - crates/ariadne-cli/src/commands/doctor/watchdog.rs
  - ui/src/features/goals/attention-alerts.test.tsx
  - ui/src/features/goals/attention-watchdog.test.tsx
  - ui/src/features/watchdog/watchdog-page.test.tsx
  - ui/src/events/watchdog.test.ts
---

# Watchdog

One agent session on each daemon watches the work of that daemon. The daemon
detects each problem and records it as an incident. The watchdog decides
what the incident needs and acts, inside fixed limits. The user gets each
incident that the watchdog does not settle in time.

## Scope

In: the setting of each daemon; the `watchdog` seat and its one session;
the incident record; the delivery of incidents to the watchdog; the
backstop to the user; the actions of the watchdog and their limits; the
questions and permission requests that go to the watchdog first; the
watchdog of a worker and the source orchestrator; the typed incidents and
the catch-all of log lines; the notes; and the surface: routes, commands,
tools, events, metrics, the desktop page and the `doctor` check.

Out:

- The present rules of a quiet session, when the switch is off. They are
  spec 009's, and rule 4 keeps them.
- The goal whose tasks are all done. 009 rule 30 does not change.
- How an agent asks a question over ACP (021 rule 21), and how an item
  reads (031 rule 2).
- A sync of the setting between hosts. Each daemon keeps its own (rule 1),
  and the host sync (037 rule 23) does not push it.
- The user manual is `docs/watchdog.md`. It explains these rules and restates
  none.

### Build tasks

Each later task of the goal builds one group of rules, and removes the
unbuilt mark of each test of its group. Task 11 lands last and sets
`status: current`. Task 2 writes one migration with every table of this
spec, and the rebuilds of `agent_sessions` and `task_transitions` (rule 27).

| Task | Builds | Rules |
| --- | --- | --- |
| 2 | setting, schema, incident record, every route and command, backstop, the forge fetch failure | 1 to 26 |
| 3 | watchdog session, chat and read tools | 27 to 37; the read tools of 42 and 45 |
| 4 | delivery, incident tools and action tools | 38 to 55 |
| 5 | renewal and notes tools | 56 to 60 |
| 6 | quiet sessions and failures | 61 to 68; session exclusions of 69 |
| 7 | questions and permissions | 70 to 84 |
| 8 | worker watchdog to source orchestrator | 85 to 90 |
| 9a | Typed incidents | 91 to 93; incident-code failures of 69 |
| 9b | Log capture and hourly delivery limit | 94 to 96; shared hourly store guard and delivery integration |
| 9c | Mute tool, atomic incident closure, and durable reasons | 97 and 98; `mute_location`; capture suppression belongs to 9b |
| 10 | desktop page | 99 to 104 |
| 11 | `doctor` check, manual and `status: current` | 105 |
| 12 | moves off held and down hosts | 50a, 91a and the parts of 1, 3, 21, 42, 46a, 51, 52, 91, 100 and 106 that name them |

### Rules of other specs that change

The build task in the column "Task" changes the rule in its own spec, in the
same commit as its code. This spec does not restate those rules.

| Rule | Task | What changes |
| --- | --- | --- |
| 001 rule 5 | 4 | The table names a fifth actor, `watchdog`, with the moves of rule 50. |
| 001 rule 6 | 4 | The watchdog also cancels and fails a task (rule 50). |
| 007 rule 10 | 3 | A watchdog launch of `codex-acp` carries `read-only`, and of OpenCode a `permission` block (rule 32a). |
| 009 rule 4 | 6 | While the switch is on, the daemon does not tell the orchestrator of a failed or a quiet task (rules 61 and 64). A goal with nothing left running still wakes it. |
| 009 rule 9 | 6 | While the switch is on, the nudge, the flag and the relaunch act only on the watchdog session (rules 61 and 65). |
| 009 rules 11 and 12 | 6 | The same: the nudge goes only to the watchdog session. |
| 009 rule 14 | 6 | While the switch is on, no task fails because its agent wedged (rule 61). |
| 009 rules 22 and 23 | 6 | While a `session_disconnected` incident is open, the daemon does not raise the `disconnected` flag (rule 64b). |
| 009 rules 26 and 29 | 6 | While the switch is on, a spent launch budget fails no task. It records an incident (rule 64). |
| 009 rule 17 | 7 | A permission request that waits on the watchdog is a wait on a person (rule 80). |
| 009 rules 36 to 39 | 6 | While the switch is on, they act only on the watchdog session (rules 61 and 67). |
| 009 rule 40 | 6 | A switch of the watchdog session tells the user, not an orchestrator (rule 67). |
| 009 rule 41 | 3 | An idle watchdog session is never nudged, flagged or relaunched (rule 36). |
| 012 rule 29 | 7 | The answer route refuses a request with a session header (rule 76). |
| 013 rule 1 | 3 | A watchdog session carries no goal, task or pull request (rule 33). |
| 013 rule 4 | 3, 4, 5, 7, 8, 9c, 12 | A fifth seat, `Watchdog`, with the tools of rule 42. The orchestrator gains `answer_question` (task 7, rule 75). |
| 014 rule 2 | 2 | The tree gains `watchdog` (rules 21 to 25). |
| 014 rule 19 | 11 | `doctor` reports the watchdog (rule 105). |
| 014 rule 45 | 2 | `KINDS` gives the kind of each `watchdog` command (rule 25). |
| 021 rule 9 | 3, 7 | The watchdog session has its own policy (rule 32). In `ai`, a request between the thresholds goes to the watchdog (rule 79). |
| 021 rule 21 | 7 | `closed_by` also takes `watchdog` and `orchestrator` (rules 72 and 75). |
| 022 rule 14 | 7 | The console fallback of a request between the thresholds goes to the watchdog first (rule 79). |
| 022 rule 15 | 7 | A decision records `decided_by: watchdog` (rule 81). |
| 027 rule 3 | 9a | Refused deliveries keep their acceptance rules. Incident recording follows rules 91 to 93. |
| 031 rule 10 | 9a | The watchdog producer also exposes incident-code failures of rule 69. |
| 031 rule 2 | 2 | `producer` also takes `watchdog`, and `target` also takes `watchdog` (rule 17). |
| 031 rule 4 | 6 | While a `task_failed` incident of a task is open, the recovery producer raises no item for that task (rule 64). |
| 031 rule 10 | 2 | `watchdog` is a complete producer (rule 17). |
| 031 rule 11 | 6, 7 | While a `session_error` incident is open, the error item does not stand (task 6, rule 64a). A permission request that waits on the watchdog raises no item (task 7, rule 80). |
| 031 rule 18 | 7 | A question that waits on the watchdog raises no item (rule 70). |
| 035, the table of Group 3 | 2, 4, 9b | It gains the instruments of rules 26, 55 and 95. |
| 041 rule 2 | 8 | The source adds `watchdog=v1` to the link stream (rule 85). |
| 041 rule 3 | 8 | A link stream also sends `watchdog_post` and `watchdog_question` (rule 85). |
| 041 rule 9 | 8 | The ring never holds the two frames (rule 90). |
| 037 rule 135 | 12 | The watchdog also moves a task, as the actor `watchdog` (rule 50a). |
| 037 rule 142 | 12 | The watchdog seat also has `move_task` (rule 50a). |

Only rules 135 and 142 of 037 change, and 039 gains its rule 21. A watchdog text is not a post (rule 47), and
the watchdog acts only on its own daemon (rule 51).

## Behavior

### Setting (task 2)

1. Each daemon stores one watchdog setting in its own database: `enabled`,
   `model` (`<agent>:<model>`, 011), `effort` and `held_wait_secs` (rule
   91a). A fresh database has `enabled` false, `model` and `effort` null, and
   `held_wait_secs` 600. No other daemon reads or writes it.
2. `GET /v1/watchdog` answers `WatchdogDto`: the four settings; `state`
   (`off`, `starting`, `running`, `exhausted` or `given_up`); `session_id`,
   the watchdog session or null; and `open_incidents`, the count of
   incidents that are not `closed`. The daemon publishes `watchdog_updated`
   with the `WatchdogDto` on each change of a setting, of `state` or of
   `session_id`: a start, an end, a renewal (rule 56), an automatic switch
   (rule 67), an exhaustion (rule 68) and a give-up (rule 66) among them.
   A change of `open_incidents` alone rides on `watchdog_incident` (rule
   14), and a client reads the count again.
3. `PUT /v1/watchdog` takes `{enabled?, model?, effort?, held_wait_secs?}` and changes only
   the fields it holds. An omitted effort stays unchanged; a null effort
   selects the model's automatic effort. It refuses with `422`, and writes nothing:
   - `enabled: true` while the model is null, with the code
     `watchdog_model_required`;
   - a model that the catalog of this daemon does not list, or lists with
     `enabled` false (011);
   - an effort that the model does not list.

   - a model whose agent has no launch restriction of rule 32a, with the
     code `watchdog_agent_unsupported`;
   - a `held_wait_secs` below 60 or above 86400, with the code
     `watchdog_held_wait_invalid`.

   The daemon serializes the read, validation and write of each patch.
   Concurrent patches cannot store an unlisted model and effort pair.

   A request with a session header gets `403`, so no agent changes the
   setting. A change answers `200` with the `WatchdogDto`.
4. While `enabled` is false, the daemon records no incident and runs no
   watchdog session. Each rule of 009, 021, 022 and 031 then acts as it
   does without this spec. The routes of rules 13, 19 and 20 still answer
   the stored rows.

### Incident record (task 2)

5. An incident is one row of `watchdog_incidents`: `id`; `kind` (rule 6);
   `subject` (`type`, `id` and `label`), where `type` is `session`, `task`,
   `goal`, `pull_request`, `repository`, `host`, `daemon` or `location`;
   `fold_key`; `count`; `first_seen_at`; `last_seen_at`; `evidence` (JSON);
   `state`; `disposition`; `deadline_at`; `told_at`; `closed_at`;
   `close_reason`; and `answered_by`. `IncidentDto` carries these fields.
6. The kinds, with the subject, the fold key, the time limit (rule 15) and
   the end of each (rule 10):

   | Kind | Rule | Subject | Fold key | Limit | Ends when |
   | --- | --- | --- | --- | --- | --- |
   | `forge_fetch_failed` | 18 | repository | kind, repository id | 10 min | a fetch of the repository ends `ok` |
   | `session_quiet` | 62 | session | kind, session id | 10 min | rule 62 |
   | `session_exhausted` | 63 | session | kind, session id | 10 min | rule 63 |
   | `task_failed` | 64 | task | kind, task id | 10 min | rule 64 |
   | `launch_failed` | 64 | task | kind, task id | 10 min | rule 64 |
   | `session_error` | 64a | session | kind, session id | 10 min | rule 64a |
   | `session_disconnected` | 64b | session | kind, session id | 10 min | rule 64b |
   | `question` | 70 | session | kind, question id | 10 min | the question closes |
   | `permission` | 79 | session | kind, permission request id | 2 min | the request is answered |
   | the typed kinds of rule 91 | 91 | rule 91 | kind, subject id | 10 min | rule 91 |
   | `log` | 94 | location | kind, code location | 10 min | rule 96 |

7. An observation whose fold key matches a row that is not `closed` folds
   into that row: `count` grows by one, and `last_seen_at` and `evidence`
   take the new values. A fold opens no row, tells the watchdog nothing and
   moves no deadline. An observation with no such row opens a new row with
   `count` 1.
8. The states are `open` (not told), `told` (a prompt to the watchdog held
   it), `with_user` (an item stands for it: rule 16, 44, 73, 77 or 83) and
   `closed`. No row goes back to `open`.
9. The disposition is the one decision on a row, by the watchdog or by
   the backstop: `handled` (the watchdog acted, and says the work is done),
   `dismissed` (the watchdog says that nothing is to be done), `raised`
   (the watchdog gave it to the user), `answered` (the watchdog answered the
   question or the permission request) or `backstop` (rule 16). A row
   starts with none. The first decision is final: a later one is refused
   (rule 46a) or, from the daemon, does nothing. A disposition does not
   close a row: a handled incident stays open until its cause ends, so a
   repeat folds into it and is not told again.
10. A row closes when its cause ends, by the column "Ends when" of rule 6.
    Scheduler incidents also close when their task or session no longer exists;
    the sweep continues with the remaining incidents
    (`scheduler_attention.rs::watchdog_closes_missing_subjects_and_continues_the_failure_sweep`).
    `closed_at` is set, and `close_reason` says why, whatever the
    disposition: `cause_ended`, `answered` (the question or the request got
    an answer from anyone, and `answered_by` names `user`, `watchdog`,
    `orchestrator` or `agent`), `switched_off` (rule 37) or `muted` (rule
    98). A kind that rule 91 marks as an event kind has no state that ends:
    its cause ends one hour after its last observation. So a question that
    the watchdog raised and the user then answered has the disposition
    `raised` and the close reason `answered` by `user`.
11. Each action of the watchdog (rules 43, 44, 47 to 50, 59, 72 to 74, 81,
    86, 87 and 97) writes one row of `watchdog_actions`: `id`; `incident_id` or
    null; `action`; `subject`; `arguments`; `outcome` (`done` or
    `refused`); the `reason` of a refusal; and `at`.
12. A daily pass deletes each incident 30 days after its `closed_at`, with
    its actions.
13. `GET /v1/watchdog/incidents` answers `{incidents: [IncidentDto]}`,
    newest first. It takes `state`, `kind` and `limit` (default 100).
    `state=all` includes closed rows. With no `state`, it answers each row that is not `closed`.
    `GET /v1/watchdog/incidents/{id}` answers one `IncidentDto` with its
    `actions`, or `404`. The OpenAPI document carries each route of this
    spec.
14. The daemon publishes `watchdog_incident` with the `IncidentDto` on each
    new row and on each change of `state`, `disposition` or
    `close_reason`. A fold
    publishes nothing, because a log line can repeat many times each second
    (rule 94).

### Backstop (task 2)

15. Each row has `deadline_at`: `first_seen_at` plus the limit of its kind
    (rule 6).
16. A row whose deadline passes with no disposition goes to `with_user`,
    with the disposition `backstop`. This holds whether a watchdog session
    runs or not. A `question`, `permission` or `session_error` row raises
    no item of rule 17: the item of today stands for it (rules 64a, 77
    and 83).
17. The producer `watchdog` (`crate::attention::watchdog`) raises one item
    for each row in `with_user` other than a `question`, `permission` or
    `session_error` row. Its id is `watchdog:<incident id>`, its reason `unknown`, and its
    `since` the moment the row went to `with_user`.
    - Its summary is the summary of the watchdog for `raised` (rule 44).
      For `backstop` it names the kind and the subject, and says that the
      watchdog did not handle it in the limit.
    - Its `required_action` is the action of the watchdog for `raised`. For
      `backstop` it is "Read the incident on the Watchdog page and act on
      its subject."
    - Its `target` is the subject's own: a session's console, a task, a
      goal or a pull request. Every other subject has the target
      `watchdog` with the incident id.

    Each change that adds or removes this item publishes `attention_changed`.
    The desktop shows the summary, the required action and Dismiss for a
    watchdog target. Its link opens the Watchdog page on the host of the
    item, with the incident open (rule 104).

    The item goes when the row closes. The producer also raises the items
    of rules 66, 67, 68 and 69.

### The first producer (task 2)

18. Each fetch of the requests of a repository (025) that ends `failed`
    records a `forge_fetch_failed` incident on the repository. Its evidence
    is the outcome and the error of the fetch, as text from the forge.
    The item of 031 rule 4 for a missing CLI or a signed-out forge does not
    change.

### Notes and mutes, the user's routes (task 2)

19. Each daemon stores one notes document: `body` (text, 32 KiB at most),
    `updated_at` and `updated_by` (`user` or `watchdog`).
    `GET /v1/watchdog/notes` answers it, with an empty body where nothing
    was written. `PUT /v1/watchdog/notes` takes `{body}`, from the user (no
    session header) or from the live watchdog session of this daemon. It
    refuses another session with `403`, and a body over the limit with
    `422`. Each write publishes `watchdog_notes_updated`.
20. `GET /v1/watchdog/mutes` answers `{mutes: [MuteDto]}`: `id`,
    `location`, `reason` and `created_at`. `DELETE /v1/watchdog/mutes/{id}`
    clears one mute and answers `204`, or `404`. A request with a session
    header gets `403`. A change publishes `watchdog_mutes_updated`.

### Commands (task 2)

21. `ariadne watchdog show` prints the `WatchdogDto` as a key-value block,
    and `--format json` prints it unchanged. `ariadne watchdog set` takes
    `--on` or `--off`, `--model AGENT:MODEL`, `--effort EFFORT` and
    `--held-wait-secs SECS`. It needs
    one flag at least, and sends only the flags it is given. The daemon's
    refusal prints whole.
22. `ariadne watchdog incidents [--all] [--kind KIND] [--state STATE]`
    lists the incidents with the columns `id`, `kind`, `subject`, `count`,
    `state`, `disposition` and `age`. `--all` adds the closed rows.
    `ariadne watchdog incident ID` prints one incident with its evidence
    and its actions.
23. `ariadne watchdog notes` prints the body. `ariadne watchdog notes set
    --file FILE` writes it. `ariadne watchdog mutes` lists the mutes, and
    `ariadne watchdog unmute ID` clears one.
24. `ariadne watchdog attach` opens the console of the watchdog session
    (008). With no watchdog session, it fails and names the `state`.
25. `KINDS` (014 rule 45) gives these kinds: `watchdog show` and
    `watchdog notes` are reads that every host answers; `watchdog
    incidents` and `watchdog mutes` are lists; `watchdog incident` is a
    read of one ID; `watchdog set`, `watchdog notes set` and `watchdog
    unmute` are host-owned writes; `watchdog attach` is a write. So `--host
    NAME` sets the watchdog of that host from the source, and `--host all`
    is refused for a write (014 rule 46).

### Metrics (task 2)

26. The daemon records these instruments (035):

    | Instrument | Type | Unit | Attributes | Recorded at |
    | --- | --- | --- | --- | --- |
    | `ariadne.watchdog.incidents` | counter | | `kind` | each new row |
    | `ariadne.watchdog.folds` | counter | | `kind` | each fold |
    | `ariadne.watchdog.backstops` | counter | | `kind` | each row that rule 16, 77 or 83 gives to the user |
    | `ariadne.watchdog.incidents.open` | gauge | | `kind`, `state` | the rows that are not `closed`, read on collection |
    | `ariadne.watchdog.handle_time` | histogram | s | `kind`, `disposition` | each first disposition, from `first_seen_at` |

### Session (task 3)

27. `watchdog` is a fifth seat. The migration of task 2 rebuilds
    `agent_sessions` with `watchdog` in the `CHECK` of `seat`, and keeps
    every row, as `0021_remote_tasks.sql` did. The same migration adds
    `watchdog` to the actor check of `task_transitions` for rule 50.
28. While `enabled` is true, the daemon keeps one live session of seat
    `watchdog`, with no goal, task, repository or pull request. It starts
    the session when `enabled` becomes true, and at its own start.
29. A watchdog session whose agent went away is resumed in its own row, on
    its conversation, as 009 rule 3 says of an orchestrator. A fresh
    session starts where there is no conversation to resume.
30. The session works in `<home>/watchdog`, an empty directory that the
    daemon makes. Its launch carries no repository, branch or worktree.
31. The session runs on the model and the effort of the setting, except
    after an automatic switch (rule 67). A change of either switches the
    live session, between turns, as a user switch does (014 rule 31a).
32. The daemon answers each permission request of the watchdog session by
    one policy, whatever the mode of any repository:
    - It allows a tool of Ariadne's MCP server (the name form of 021 rule
      9), with the agent's allowing option.
    - It allows a call whose ACP `kind` is `read` or `search` only where
      each path of the call is under the Ariadne home, a registered
      repository or a worktree of one. The paths are the call's
      `locations`, and its input fields `file_path` and `path`, with `..`
      resolved. A call that names no path acts in the working directory
      (rule 30), which is under the home.
    - It rejects each other call with the agent's rejecting option, or
      cancels the request where the agent offers none.

    The request and the reply record `decided_by: watchdog_policy`. The
    answer writes no learned row and raises no attention.

32a. Rule 32 sees only a call that asks. So the daemon also restricts the
    client at launch, and the setting takes only an agent that it can
    restrict (rule 3):
    - `claude-acp`: the daemon writes `<home>/watchdog/.claude/settings.json`
      with `permissions.deny` set to `Bash`, `Edit`, `Write`, `MultiEdit`,
      `NotebookEdit`, `WebFetch`, `WebSearch` and `Task`. The agent keeps a
      deny rule in each of its permission modes.
    - `codex-acp`: the process carries `INITIAL_AGENT_MODE` set to
      `read-only` in place of the `agent-full-access` of 007 rule 10. Codex
      runs each command in its read-only sandbox, which reads and does not
      write (Known gap).
    - `opencode` and `opencode-v2`: `OPENCODE_CONFIG_CONTENT` also holds
      `permission` with `edit`, `bash` and `webfetch` set to `deny`.

    The daemon also checks each tool call that the session reports. A call
    whose ACP `kind` is not `read`, `search` or `think`, that is not an
    Ariadne tool, and that rule 32 did not allow, ends the watchdog: the
    daemon cancels the turn and kills the session, `state` is `given_up`,
    and the item of rule 66 names the agent and the tool. A call of kind
    `execute` of a `codex-acp` watchdog is the exception: its read-only
    sandbox ran it.
33. The MCP server of the session carries the seat `watchdog`, and no goal,
    task or pull request id. Its instructions open with "Ariadne tools for
    this watchdog session." and carry the watchdog seat text.
34. The user talks to the watchdog through its console (008), as to any
    session.
35. No agent can send text to the watchdog session. `post_to_session` (039)
    has no address for it, and no other tool or route takes text for it
    from a session. Its only inputs are the prompts of the daemon and the
    user's console.
36. An idle watchdog session between turns waits on the daemon, as an idle
    review session waits on the forge (009 rule 41). It is never nudged,
    flagged or relaunched for sitting idle. Rule 65 applies to a turn that
    never ends.
37. When `enabled` becomes false, the daemon ends the watchdog session.
    Each row that is not `closed` closes with the close reason
    `switched_off`, and keeps its disposition. A question or a permission request that waits on the
    watchdog goes to the user at once, as rules 77 and 83 say.

### Delivery (task 4)

38. The daemon tells the watchdog each `open` row once. While the watchdog
    is between turns, one prompt carries the `open` rows, oldest first, 20
    at most. The rest wait for the next prompt. While it is in a turn, the
    rows wait.
39. A row is `told` only once its prompt went out, and `told_at` is that
    moment. A prompt that the runtime refuses leaves its rows `open`.
40. The prompt gives, for each row, its id, kind, subject, count, first and
    last observation, deadline and evidence. It fences as data each text
    that comes from an agent, a log or the forge (006 rules 18 and 19).
41. A fold of a `told` row tells nothing again. The watchdog reads the new
    count with `get_incident`.

### Tools (task 4)

42. The seat `watchdog` lists these tools, and each task adds its own:
    - task 3: `get_task` and `get_session`;
    - task 4: `list_incidents`, `get_incident`, `resolve_incident`,
      `raise_user_item`, `send_to_session`,
      `relaunch_session`, `switch_session`, `fail_task`, `retry_task` and
      `cancel_task`;
    - task 5: `read_notes` and `write_notes`;
    - task 7: `answer_question`, `route_question` and `answer_permission`;
    - task 8: `send_to_source`;
    - task 9c: `mute_location`;
    - task 12: `list_hosts`, `list_models` and `move_task`.

    It lists no other tool. Each action tool takes an optional
    `incident_id`, which its row of rule 11 keeps.
43. `resolve_incident` takes `incident_id`, a `disposition` (`handled` or
    `dismissed`) and a `note`. It refuses a row that has a disposition.
    An unanswered question or permission refuses generic resolution with `409`
    `request_action_required`. Use its answer or route tool to keep an owner.
    A permission also refuses `raise_user_item`; use `answer_permission` with `raise`.

44. `raise_user_item` takes `incident_id`, a `summary` and a
    `required_action`. The row goes to `with_user` with the disposition
    `raised`, and rule 17 raises its item.
45. `get_task` reads any task of this daemon by its `task_id`. `get_session`
    reads one session by its `session_id`: its seat, status, model, goal,
    task, column, attention, last activity, context window, and the text of
    its last turn, cut at 2,000 characters and fenced as data.
46. Each action tool calls a route under `/v1/watchdog/`. Such a route takes
    only the session header of the live watchdog session of this daemon,
    and refuses each other caller with `403` and the code `watchdog_only`.
    The answer route of rule 76 is the one exception: it also takes the
    orchestrator of rule 75. The user acts through the routes that exist. Each refusal is the error
    envelope of 012 with its code and one sentence, and the tool gives it
    to the agent as bad parameters (013 rule 7). Each route names its
    subject in the refusal.

46a. The routes of the tools. Each request body below may also hold
    `incident_id`. Each route refuses an unknown subject with `404`, a far
    subject with `422` `far_subject` (rule 51), and a call over its limit
    with `409` `watchdog_limit` (rule 54).

    | Tool | Method and path | Request | Answer | Other refusals |
    | --- | --- | --- | --- | --- |
    | `list_incidents` | `GET /v1/watchdog/incidents` | rule 13 | rule 13 | none |
    | `get_incident` | `GET /v1/watchdog/incidents/{id}` | none | `IncidentDto` with `actions` | none |
    | `resolve_incident` | `POST /v1/watchdog/incidents/{id}/resolve` | `{disposition, note}` | `200` `IncidentDto` | `409` `incident_decided` where it has a disposition, `409` `incident_closed` |
    | `raise_user_item` | `POST /v1/watchdog/incidents/{id}/raise` | `{summary, required_action}` | `200` `IncidentDto` | `409` `incident_decided`, `409` `incident_closed`, `422` for an empty field |
    | `get_task` | `GET /v1/tasks/{id}` | none | `TaskDto` | none |
    | `get_session` | `GET /v1/watchdog/sessions/{id}` | none | `WatchdogSessionDto`: the fields of rule 45 | none |
    | `send_to_session` | `POST /v1/watchdog/sessions/{id}/send` | `{body}` | `202` `{session_id}` | `409` `session_not_live`, `422` `watchdog_session` for the watchdog's own, `422` for an empty body |
    | `relaunch_session` | `POST /v1/watchdog/sessions/{id}/relaunch` | `{}` | `202` `{session_id, launch_id}` | `409` `work_not_active`, `422` `watchdog_session` |
    | `switch_session` | `POST /v1/watchdog/sessions/{id}/switch` | `{model, effort}` | `200` `SessionDto` | `422` for `default` or a model the catalog does not list, `422` `watchdog_session` |
    | `fail_task` | `POST /v1/watchdog/tasks/{id}/fail` | `{reason}` | `200` `{id, status, step}` | `409` with the sentence of 001 rule 7 |
    | `retry_task` | `POST /v1/watchdog/tasks/{id}/retry` | `{}` | `200` `{id, status, step}` | `409` with the sentence of 001 rule 7 |
    | `cancel_task` | `POST /v1/watchdog/tasks/{id}/cancel` | `{reason}` | `200` `{id, status, step}` | `409` with the sentence of 001 rule 7 |
    | `move_task` | `POST /v1/watchdog/tasks/{id}/move` | `{host?}` | `200` `{id, host, status, step}` | `409` with the reason of 037 rules 136 and 137, `409` `move_pending` (037 rule 139) |
    | `list_hosts`, `list_models` | `GET /v1/hosts`, `GET /v1/models` and `GET /v1/hosts/{host}/models` | 037 | 037 | none |
    | `read_notes`, `write_notes` | `GET` and `PUT /v1/watchdog/notes` | rule 19 | rule 19 | rule 19 |
    | `answer_question` | `POST /v1/watchdog/questions/{question_id}/answer` | `{session_id, action, content}` | `204` | rule 76 |
    | `route_question` | `POST /v1/watchdog/questions/{question_id}/route` | `{session_id, to}` | `200` `IncidentDto` | `409` `no_route` with the reason of rule 74, `409` `incident_decided` |
    | `answer_permission` | `POST /v1/watchdog/permissions/{session_id}/answer` | `{decision}` | `200` `IncidentDto` | `404` where no request of the session waits on the watchdog, `409` `incident_decided` |
    | `send_to_source` | `POST /v1/watchdog/source-posts` | `{task_id, body}` | `202` `{task_id}` | `409` `source_too_old` (rule 89), `409` `no_source_goal` |
    | `mute_location` | `POST /v1/watchdog/mutes` | `{location, reason}` | `201` `MuteDto` | `422` `not_a_log_location`, `409` `already_muted` |

    A `GET` route under `/v1/watchdog/` takes the watchdog session and the
    user, and refuses each other session with `403`. `GET /v1/tasks/{id}`
    keeps its own rules (012).
47. `send_to_session` takes `session_id` and `body`. It puts the body into a
    live session of this daemon, of any seat but `watchdog`, as a prompt
    that waits behind a running turn. The prompt names the watchdog as the
    sender, fences the body as data, and says that no reply is possible.
    The daemon refuses a session that is not live.
48. `relaunch_session` kills the agent of a session, where one runs, and
    resumes the session on its conversation, as the relaunch of 009 rule 9
    does. Where the last launch died on arrival, it starts a fresh agent
    instead (009 rule 23). A task whose launch budget is spent (rule 64)
    gets its budget back with the relaunch, so the limit of rule 52 bounds
    it.
49. `switch_session` moves a session to a `model` and an `effort`, as the
    orchestrator's tool does (013 rule 4). It refuses `default` as a model.
50. `fail_task` (with a `reason`), `retry_task` and `cancel_task` (with a
    `reason`) move a task as the actor `watchdog`. The watchdog makes the
    moves that the orchestrator makes (001 rules 5 and 6), and it also
    fails a task that is `in_progress`. A reason starts with "The watchdog
    failed the task: " or "The watchdog cancelled the task: ".
50a. `move_task` takes `task_id` and an optional `host`, and moves the task
    as the actor `watchdog` by the rules of 037 rules 135 to 139. With no
    host, the daemon places the task on the best other host (037 rule 134).
    A `409` with the code `move_pending` is no refusal: the move waits for
    the old host. Its action keeps its slot (rule 52), and reads `refused`
    with "The action did not finish." until the move ends. A move that then
    moves the task ends the action as `done`. A move that ends without it
    ends the action as `refused` with the reason, which frees the slot. The
    daemon records the metric of rule 55 then. Every other `409` is a
    refusal, and the task stays. The
    watchdog session reads the hosts with `list_hosts` and their models with
    `list_models`, as the orchestrator does (013 rule 4).
51. The watchdog acts only on the sessions and tasks of its own daemon. A
    tool refuses a far task, a source reference and a far session (037
    rules 96 and 105), and names the host whose watchdog acts on it.
    `move_task` is the one exception: it moves a task whose worker reference
    this daemon holds, its own task or a source reference. It refuses a
    worker's copy of another daemon's task with `422` `far_subject`, and
    names the source daemon, whose watchdog moves it.

### Limits (task 4)

52. The daemon counts the `done` calls of each tool on its subject, and
    each `move_task` call that waits (rule 50a). It refuses a call that the
    limit of rule 106 does not leave room for:
    - `send_to_session`, `relaunch_session` and `switch_session` count on
      the session, `fail_task`, `retry_task`, `cancel_task` and `move_task`
      on the task,
      `send_to_source` on the task, and `raise_user_item` on the subject of
      its incident. These counts start again at each progress of the
      subject (rule 53). A subject that is not a session or a task makes no
      progress, so its count of `raise_user_item` starts again only when
      its incident closes.
    - `resolve_incident`, `answer_question`, `route_question` and
      `answer_permission` count on the incident. Rule
      9 already allows one decision; `route_question` with `to:
      orchestrator` sets none, so its limit is what stops a loop. These
      counts never start again.
    - `write_notes` counts on the daemon, and `mute_location` on the
      daemon, in a window of one hour.
    - `list_incidents`, `get_incident`, `get_task`, `get_session`,
      `read_notes`, `list_hosts` and `list_models` change nothing, and have
      no limit.
53. A session reports progress when its agent is heard from after the
    action (009 rule 28). A task reports progress when its status or its
    column changes by another actor than the watchdog, or when its current
    session reports progress. Each progress starts the count again.
54. A refused call answers `409` with the code `watchdog_limit`, and names
    the limit: "The watchdog used N of N TOOL calls on SUBJECT since its
    last progress.", or "in the last hour." for a count of a window. It
    writes a `refused` row of rule 11.
55. The daemon records `ariadne.watchdog.actions` (counter, attributes
    `action` and `outcome`) for each row of rule 11.

### Renewal and notes (task 5)

56. The context use of a session is `used` divided by `size` of its last
    context window report (021). When an idle watchdog session uses 70 %
    of its window or more, the daemon renews it: it kills the session,
    retires its row and starts a new session with a fresh conversation. It
    never renews a session in a turn. A persisted retirement is completed
    before the daemon starts its replacement.
57. A watchdog session whose launch reported no window size is renewed
    when it is idle after 100 turns of that launch.
58. The first prompt of each new watchdog session carries the notes,
    fenced as data, and the list of every `told` row. Open rows enter
    through rule 38, including at most 20 in that first prompt. This keeps
    each open row in one prompt. A row told to the old session stays
    `told`.
59. `read_notes` reads the notes, and `write_notes` replaces the whole body
    through the route of rule 19.
60. A user write of the notes while a session runs is told to it once, in
    its next prompt of rule 38, as the sentence "The user changed the
    notes."

### Quiet sessions and failures (task 6)

61. While `enabled` is true, these rules of 009 detect and do not act, for
    each session but the watchdog's own:
    - rule 9: the nudge, the `stalled` flag and the relaunch;
    - rules 11 and 12: the nudge of an idle agent, once for a situation;
    - rule 14: the failure of a task whose agent wedges after every
      relaunch;
    - rule 4, for a failed task and for a quiet task: the daemon does not
      tell the orchestrator;
    - rules 26 and 29: the failure of a task whose launch budget is spent.
      The daemon counts the attempts and starts no more, and the task stays
      in its status;
    - rules 36 to 40: the automatic switch of an exhausted session;
    - rule 50: the automatic retry of a failed task. A retry that is due is
      not run; the task stands as its `task_failed` incident (rule 64).

    Each situation in which one of them would act records an incident of
    rule 62, 63 or 64. Every other rule of 009 acts as before: the resume,
    the reconnect, the start grace, the count of launch attempts, and rules
    4 and 30 for a goal with nothing left running.
62. A session that 009 would nudge, flag or relaunch records a
    `session_quiet` incident once it is quiet for the quiet time: 180 s for
    an agent between turns, and 600 s for an agent inside a turn. Its
    evidence is the seat, the task, the column, whether a turn runs, the
    seconds of quiet and the attention reason. It ends when the agent is
    heard from, when the session ends, or when its work is no longer active
    (009 rule 15). It also ends when a quiet exemption of 009 applies.
63. A session that 009 rule 36 would switch records a `session_exhausted`
    incident, whatever `auto_switch` holds. Its evidence is the model and
    the exhausted reason (021 rule 14). It ends when the session moves to
    another model or is resumed, or when its work is no longer active.
64. A task that moves to `failed` records a `task_failed` incident, with
    its reason as evidence. It ends when the task leaves `failed`. A task
    whose launch budget is spent (009 rules 26 and 29) records a
    `launch_failed` incident, with the last launch error as evidence. It
    ends when an agent of the task is heard from, or when the task ends.
    While a `task_failed` row of a task is not `closed`, the recovery
    producer raises no item for that task (031 rule 4): rule 16 stands for
    it.

64a. A session that reports an error, the `agent_error` attention of 009
    rule 19, records a `session_error` incident, with the error as
    evidence, while the work remains active (009 rule 15). It ends when
    the agent is heard from again (009 rule 28), when the session ends,
    or when its work becomes inactive. While the row is `open` or
    `told`, the item of 031 rule 11 for that session does not stand. The
    session keeps its attention reason, so 009 rule 19 still leaves it
    alone. At the deadline, the row goes to `with_user` and the item of 031
    rule 11 stands (rule 16).

64b. A session whose agent went away while its work is active (009 rules
    22 and 23) records a `session_disconnected` incident. The liveness
    sweep still marks the row `exited` at once (009 rule 22). That exit is
    the cause, not its end. The row ends only when:
    - the work runs again: the session is live again, or a session that
      took its work over is live (a resume, a relaunch or a switch, 009
      rules 3 and 23, rules 48 and 49); or
    - the work no longer needs the session: its task, goal or request is
      no longer active (009 rule 15).

    A resume that fails leaves the row open. While the row is `open` or
    `told`, the daemon does not raise the `disconnected` flag on the
    session, and no user item stands for it. At the deadline, the row goes
    to `with_user`, the daemon raises the flag, and the item of rule 17
    stands.

    Rules 64, 64a and 64b record nothing for the watchdog session.
65. 009 rules 9 and 14 apply to a turn of the watchdog session that never
    ends, whatever the switch: the flag at 600 s, and the relaunch at
    1800 s, with the spawn-retry budget of 3. 009 rules 11 and 12 act on
    no turn of it: an agent in a turn is never nudged (009 rule 11).
    Rules 62 to 64 record nothing for the watchdog session.
66. When the watchdog session wedges after every relaunch, or cannot start
    after the budget (009 rules 26 and 27), the daemon stops it and keeps
    its row, and `state` is `given_up`. The producer raises one item,
    `watchdog:session`, that says which of the two happened, with the
    target of the session's console. A resume from the console, or the
    switch turned off and on, clears it. While no watchdog runs, rule 16
    gives each row to the user at its deadline.
67. When the watchdog session is exhausted and `auto_switch` is true, the
    daemon moves it by 009 rules 37 and 38, with one more exclusion: a
    candidate whose agent has no launch restriction of rule 32a is never
    selected. Where no candidate remains, rule 68 applies. The producer raises one item,
    `watchdog:switched:<session id>`, that names both models. The item goes
    when the user dismisses it, or when a new session starts on the model
    of the setting. The setting keeps the user's model, and each new
    session (rules 28, 29 and 56) tries it again.
68. When the watchdog session is exhausted and 009 rule 39 or rule 67
    leaves it flagged, `state` is `exhausted`, and the producer raises one
    item, `watchdog:session`, that names the model and the reason. With no
    supported candidate, the reason says so.
69. A failure of the watchdog session or of the incident code never records
    an incident. The catch-all skips each log line whose target is under
    `ariadne_daemon::watchdog` (rule 94). A failed write of an incident, or
    a failed pass of a detector, raises one item, `watchdog:incident_code`,
    with the last error. The item goes after the next successful write.

### Questions (task 7)

70. While `enabled` is true, a question (021 rule 21) of a session of seat
    `agent`, `reviewer` or `keeper`, or of the orchestrator of an `active`
    goal, records a `question` incident. Its evidence is the asking seat,
    task and column, the message and the schema, fenced as data. While the
    row is `open` or `told`, the item of 031 rule 18 does not stand. The
    console still shows the question, and the user can answer it there.
71. A question of the orchestrator of a `planning` goal records no
    incident. Its item stands at once (031 rule 18).
72. `answer_question` takes `session_id`, `question_id`, `action` and
    `content`, as the route of 012 rule 29 does. The daemon answers the
    agent's request, and `question.resolved` carries `closed_by:
    watchdog`. The row takes the disposition `answered`.
73. `route_question` takes `session_id`, `question_id` and `to`. With `to:
    user`, the row goes to `with_user` with the disposition `raised`, and
    the item of 031 rule 18 stands.
74. With `to: orchestrator`, the daemon puts a prompt into the live
    orchestrator session of the goal of the asking task. The prompt names
    the column, the task id and the title, fences the message and the
    schema as data, and tells the orchestrator to answer with
    `answer_question`. The row stays `told`, and its evidence records the
    route. The daemon refuses the route, and names `user` as the address
    that works, where:
    - the asker is that orchestrator;
    - the asker is a reviewer or a keeper, or its task has no goal;
    - the goal has no live orchestrator session.
75. The orchestrator seat lists `answer_question`, with the parameters of
    rule 72. The daemon takes it only for a question routed to that
    orchestrator that is still open, and `question.resolved` carries
    `closed_by: orchestrator`.
76. Both tools call `POST /v1/watchdog/questions/{question_id}/answer` with
    `{session_id, action, content}`. The route takes the watchdog session
    and the orchestrator of rule 75, and refuses each other caller with
    `403`. The route of 012 rule 29 refuses a request with a session
    header with `403`, so it answers only for the user, and `closed_by:
    user` holds.
77. A `question` row past its deadline with no disposition, routed to the
    orchestrator or not, goes to `with_user` with the disposition
    `backstop`, and the item of 031 rule 18 stands. The question stays
    open. A row that the watchdog already raised keeps `raised`.
78. A question that closes ends its row, whatever its disposition. An
    answer gives the close reason `answered`, with `answered_by` `user`,
    `watchdog` or `orchestrator`. The agent's cancel gives `answered` with
    `agent`. The end of the session gives `cause_ended`.

### Permissions (task 7)

79. While `enabled` is true, a request of 021 rule 9 in mode `ai` records a
    `permission` incident in place of the console question, where:
    - the model gave a danger score above the allow threshold and below the
      deny threshold;
    - no cap applies (022 rule 14);
    - no learned row answers it (021 rule 9).

    Its evidence is the tool, the input, the score and the thresholds, the
    input fenced as data.
    Recovery reads the persisted incident before scoring the replayed request.
    An expired wait or a request that no longer qualifies transfers to the user.
    Recovery explicitly restores its attention even when the request event was already ingested.
    After scoring, recovery reloads the incident and preserves a concurrent
    backstop or switch-off. A competing ownership transfer never aborts the wait.
80. While the row is `open` or `told`, the session has no attention reason
    for it. So no item of 031 rule 11 stands, and the quiet clock treats
    the session as a session waiting on a person (009 rule 17). The user
    can still answer at the console.
81. `answer_permission` takes `session_id` and a `decision`:
    - `allow` selects the agent's first `allow_once`, else its first
      `allow_always`;
    - `deny` selects its first `reject_once`, else its first
      `reject_always`, else cancels;
    - `raise` gives the request to the user as the console question of 021
      rule 9, with its attention and its item.

    An `allow` or a `deny` records `decided_by: watchdog`, writes no
    learned row, and takes the disposition `answered`. A `raise` takes
    `raised`.
    The permission slot binds watchdog authority to its active incident and current eligibility.
    A stale incident cannot authorize another request or a replay that no longer qualifies.
    Registration publishes its slot binding before rechecking the switch and incident ownership.
    Switch-off therefore either delivers to the bound slot or the registration restores the user itself.
82. A confident deny of the model stays final. A capped request, and a
    request with no score (the model off, unavailable or wrong), go to the
    console as before. The modes `ask` and `learn` do not change.
83. A `permission` row past its deadline with no disposition is raised to
    the user as `raise` does, with the disposition `backstop`. A request
    that closes ends its row as rule 78 says of a question.
84. The watchdog seat text says: answer a question only where the task,
    the goal, the rules of the repository or an earlier answer of the user
    settle it; route each other question; allow a call only where the task
    needs it.

### Across hosts (task 8)

85. A source that has task 8 opens each link stream (041 rule 2) with
    `watchdog=v1` too. On such a stream, a worker also sends the frames
    `watchdog_post` and `watchdog_question` (041 rule 3).
86. `send_to_source` takes `task_id` and `body`, for a task of this worker
    whose remote context names a source (037 rule 101). The worker sends
    `watchdog_post` (`{id, task_id, column, body}`) on the newest open
    stream of that source with `watchdog=v1`. The source puts it into the
    live orchestrator session of the source goal as the next turn. The
    prompt names the watchdog of the host, as the source names the host,
    and the task id and title as the source goal knows them (037 rule 105).
    It fences the body as data, and says that no reply is possible. A task
    with no source goal is refused.
87. `route_question` with `to: orchestrator`, for a question of a session
    of such a task, sends `watchdog_question` (`{id, task_id, column,
    session_id, question_id, message, schema}`) the same way. The source
    puts it into the live orchestrator session of the source goal, with
    the session id `far~TASK_ID~SESSION_ID` (037 rule 105) and the
    question id to answer with.
88. The source orchestrator's `answer_question` on such a session sends
    `POST /v1/remote-tasks/{id}/questions/{question_id}/answer` with
    `{source_daemon_id, session_id, action, content}` to the worker. The
    worker takes it only from the source of the task, for a question routed
    to the source orchestrator that is still open, and `question.resolved`
    carries `closed_by: orchestrator`. The row's evidence records
    `routed_to` as `source:` and the daemon ID of the source.
89. An older peer:
    - With no open stream of the source with `watchdog=v1`, the worker
      refuses `send_to_source` with `409` `source_too_old`, and the route to
      `orchestrator` with `409` `no_route`. The refusal says that the source
      daemon takes no watchdog text, and names `user` as the address that
      works. A task with no remote context is refused with `409`
      `no_source_goal`.
    - A worker that answers `404` or `405` to the route of rule 88 makes
      the orchestrator's tool refuse, with "Host NAME takes no answer.
      Update the host." (`409` `host_takes_no_answer`)
    - A worker without task 8 sends no frame, and its questions never reach
      the source.
90. A frame goes one time at most. The ring of 041 rule 8 never holds it,
    and a replay never sends it (041 rule 9). A frame for a source goal
    with no live orchestrator session is dropped, and its row stays with
    the watchdog until its deadline.

### Typed incidents (task 9a)

91. The typed kinds. An event kind has no state that ends (rule 10).

    | Kind | Subject | Opens when | Ends when |
    | --- | --- | --- | --- |
    | `host_down` | host | a configured host is not `ready` for 60 s (037 rule 4) | the host is `ready`, or is removed |
    | `task_held_wait` | task | rule 91a | rule 91a |
    | `host_sync_failed` | host | `sync.state` is `failed` (037 rule 25) | `sync.state` is not `failed` |
    | `far_host_unreachable` | host | a far task or a source reference of the host has `host_unreachable` true (037 rule 99) | no task of the host has it |
    | `forge_rate_limited` | repository | a fetch of the requests ends `rate_limited` (035) | a fetch of the repository ends `ok` |
    | `webhook_refused` | repository, else `daemon` | a webhook delivery is refused (027) | event kind |
    | `hook_reconcile_error` | repository | the hook reconcile of the repository fails (027) | its next reconcile succeeds |
    | `tunnel_down` | `daemon` | the tunnel switch is on and the tunnel is not up for 60 s (027) | the tunnel is up, or the switch is off |
    | `api_internal_error` | `location`, the route template | an HTTP answer has the status 500 | event kind |
    | `background_loop_failed` | `daemon`, the loop name | a pass of a loop that the daemon starts at its start ends with an error, or the loop ends | the next pass of the loop succeeds |
    | `relay_failed` | session | a relay reconnect fails (021 rule 19) | the session is live again, or is retired |

91a. A task records `task_held_wait` when it waits on a held host (037 rule
    117) for longer than `held_wait_secs` (rule 1). The wait is the task's
    own on this daemon, or the wait that the worker of a source reference
    reports. Only the daemon that holds the task's worker reference records
    it, so a worker records nothing for its copy of another daemon's task.
    The evidence is the host, the wait text, the status and the seconds of
    the wait. The incident ends when the task no longer waits on that host:
    it starts, moves or ends, or the hold lifts. The scheduler's full pass
    detects it. A restart of the daemon starts each wait again.
    The evidence of `host_down` also has `tasks`: the id, title and status
    of each source reference on the host that has not ended.
91b. The watchdog seat text says: on `task_held_wait`, move the task with
    `move_task` and no host; on `host_down`, move each movable task of the
    host the same way; on `move_pending`, leave the incident open and give
    it to nobody; on a refusal, leave the task and raise the incident to
    the user with the reason.
92. `host_down` and `tunnel_down` wait 60 s before they record, so one
    forward that the backoff starts again (037 rule 12) records nothing.
    Every other kind records at its first observation.
93. Each typed detector writes its log line with the attribute `incident`
    set to its kind.

### Log capture and hourly delivery limit (task 9b)

94. Each log record of the daemon at `warn` or `error` records a `log`
    incident, except a record with the attribute `incident` (rule 93) and
    a record whose target is under `ariadne_daemon::watchdog` (rule 69).
    The subject id is the code location of the record, `<file>:<line>`,
    else its target. The evidence is the level, the target and the
    message, as text from a log.
95. The catch-all reads each record where the log exporter writes it (033),
    and hands it to the incident writer through a queue of 1024 records.
    It never waits: a full queue drops the record and counts it in
    `ariadne.watchdog.dropped` (counter, attribute `kind` `log`).
96. A `log` row ends one hour after its `told_at`, or one hour after it
    went to `with_user` where it was never told. A repeat in that hour
    folds. The daemon also keeps the last `told_at` of each location, and
    tells no row of that location before one hour after it. So two tells of
    one location are one hour apart at least, however late a tell went
    out. Task 9b owns the shared store guard and its delivery integration.
    A persistent claim serializes concurrent submissions for each location.
    An explicit refusal releases the claim immediately.
    Cancellation before complete transmission also releases the claim.
    A release affects only the submitting attempt's claims.
    An uncertain submission keeps its claim across restart.
    Recovery blocks its location for one hour from recovery detection.
    This hold changes neither `told_at` nor the existing user-attention deadline.
### Mute tool (task 9c)

97. `mute_location` takes a `location` of a `log` row and a `reason`. It
    stores a mute of rule 20 through `POST /v1/watchdog/mutes`, which takes
    only the watchdog session (rule 46). It refuses a location of another
    kind.
98. A muted location records no incident. Its row that is not `closed`
    closes with the close reason `muted`, and keeps its disposition. A mute
    lasts until the user clears it (rule 20).

### Desktop (task 10)

99. The sidebar has a page "Watchdog" at `#/watchdog`, before Dashboards,
    with a host picker. Each read and write goes to the chosen host
    directly (`ui/AGENTS.md`).
100. The page shows the setting: the switch, the model from the catalog of
     that host, the effort, and the held wait in seconds. A save sends only the changed fields. A
     refusal shows the daemon's message and puts the old values back.
101. It shows the `state` and the model, and opens the console of the
     watchdog session in the session pane (015 rule 2).
102. It lists the incidents of rule 13: the open rows first, the closed rows
     on request, with the columns of rule 22. A row opens its evidence, as
     plain text and never as markdown, and its actions.
103. It shows the notes in an editor that saves through rule 19, and the
     mutes with a button that clears one.
104. The page reads again on `watchdog_updated`, `watchdog_incident`,
     `watchdog_notes_updated` and `watchdog_mutes_updated` of the chosen
     host, and polls nothing. An item with the target `watchdog` (rule 17)
     opens the page on its incident.

### Doctor (task 11)

105. `ariadne doctor` reports a `watchdog` line. It reads the setting
     (`GET /v1/watchdog`), the model catalog (`GET /v1/models`) and the
     attention list of the daemon. It is `ok` with "off", or with the state
     and the model. It is a warning, with the reason and the command that
     fixes it, for a setting or catalog that the daemon does not answer,
     for a switch that is on with no model, for a model that the
     catalog no longer lists or lists off, for the state `given_up` (the
     session cannot start) and `exhausted`, and while the item of rule 69
     stands. It never fails the report.

## Numbers

106. The fixed numbers, each with the reason for its value:

     | Number | Value | Rule | Reason |
     | --- | --- | --- | --- |
     | quiet time between turns | 180 s | 62 | It is `QUIET_NUDGE_SECS`, the first moment 009 acts on an idle agent today, so the watchdog hears no later than the nudge went out. |
     | quiet time inside a turn | 600 s | 62 | It is `QUIET_FLAG_SECS`. 009 never nudges an agent in a turn (rule 11), and the flag is the first moment it acts on one today. |
     | limit of `send_to_session` | 3 for a subject | 52 | Three texts give an agent three turns to answer before a stronger action. |
     | limit of `relaunch_session` | 3 for a subject | 52 | It is the spawn-retry budget of 009 rule 14. |
     | limit of `switch_session` | 3 for a subject | 52 | Three models cover the steps of the ladder of 009 rule 38: another agent at the same rank, a rank above and a rank below. |
     | limit of `fail_task`, `retry_task`, `cancel_task` and `move_task` | 1 each for a subject | 52 | Each one ends or starts the work again. A second one with no progress is a loop. |
     | default of `held_wait_secs` | 600 s | 1, 91a | It is `QUIET_FLAG_SECS`: a task held as long as a stalled agent is worth a move. |
     | bounds of `held_wait_secs` | 60 s to 86400 s | 3 | Below the 60 s settle time of a hold (037 rule 115) a short hold moves work. Above one day the incident tells nobody in time. |
     | limit of `raise_user_item` | 1 for a subject | 52 | The user needs one item for one subject. |
     | limit of `resolve_incident`, `answer_question` and `answer_permission` | 1 each for an incident | 52 | Rule 9 allows one decision, and a question or a request takes one answer. |
     | limit of `route_question` | 2 for an incident | 52 | One route to the orchestrator, then one to the user. |
     | limit of `send_to_source` | 3 for a task | 52 | As `send_to_session`. |
     | limit of `write_notes` | 30 in one hour | 52 | One write for each prompt of incidents is enough; a loop of writes stops within the hour. |
     | limit of `mute_location` | 10 in one hour | 52 | Each location is told once in one hour (rule 96), so ten mutes cover a burst of new lines and stop a mass mute. |
     | time limit of `permission` | 2 min | 6, 83 | The turn of the agent is blocked, so the wait stays under the quiet time between turns. |
     | time limit of each other kind | 10 min | 6, 16, 77 | It is `QUIET_FLAG_SECS`: the user hears no later than of a stalled agent today. |
     | context limit | 70 % of the window | 56 | The daemon renews the session before the agent compacts by itself (021), so the notes carry the memory, not a summary. |
     | fallback of the context limit | 100 turns | 57 | At about 1,500 tokens for each turn of incidents, 100 turns stay under a window of 200k tokens. |
     | hourly limit | 1 tell for a location in one hour | 96 | The goal sets it: a noisy line costs one turn each hour at most. |
     | wait of `host_down` and `tunnel_down` | 60 s | 92 | It is the cap of the forward backoff (037 rule 12), so one reconnect records nothing. |
     | rows in one prompt | 20 | 38 | One prompt stays near 10 KB. |
     | size of the notes | 32 KiB | 19 | About 8k tokens, 4 % of a window of 200k, sent to each new session. |
     | queue of the catch-all | 1024 records | 95 | It is the capacity of the bus (012). |
     | text of the last turn | 2,000 characters | 45 | The cut of the AI permission input (022 rule 13). |
     | life of a closed incident | 30 days | 12 | The user can read a month of history. |

## Surface

Each item is stated in the rule it names.

- Routes: `GET` and `PUT /v1/watchdog` (rules 2, 3);
  `GET /v1/watchdog/incidents` and `/{id}` (13); `GET` and `PUT
  /v1/watchdog/notes` (19); `GET /v1/watchdog/mutes`, `DELETE
  /v1/watchdog/mutes/{id}` (20) and `POST /v1/watchdog/mutes` (97); the
  route of each tool (46a); `POST
  /v1/remote-tasks/{id}/questions/{question_id}/answer` (88).
- Commands: `ariadne watchdog show`, `set`, `incidents`, `incident`,
  `notes`, `notes set`, `mutes`, `unmute` and `attach` (21 to 25).
- Tools of the seat `watchdog`: rules 42 and 50a. The orchestrator's
  `answer_question`: rule 75.
- Events: `watchdog_updated` (2), `watchdog_incident` (14),
  `watchdog_notes_updated` (19) and `watchdog_mutes_updated` (20). The
  values `closed_by: watchdog | orchestrator` (72, 75) and `decided_by:
  watchdog | watchdog_policy` (32, 81).
- Link frames: `watchdog_post` and `watchdog_question` (85 to 87).
- Metrics: rules 26, 55 and 95.
- Desktop page: rules 99 to 104.
- `doctor` check: rule 105.

## Acceptance criteria

Every test below exists (specs/AGENTS.md). Each group belongs to one build task.

### Task 2

- Rule 1: `store.rs::the_watchdog_setting_is_one_row_that_starts_off`.
- Rules 2 and 3: `watchdog.rs::null_effort_resets_to_auto_while_an_omitted_effort_stays`,
  `watchdog.rs::the_setting_is_read_and_changed_field_by_field`,
  `::turning_the_watchdog_on_with_no_model_is_refused`,
  `::an_agent_cannot_change_the_setting`,
  `::a_model_of_an_agent_with_no_launch_restriction_is_refused`,
  `::concurrent_setting_updates_never_store_an_unlisted_pair`
  and `::openapi_carries_the_watchdog_routes`.
- Rules 4 to 7: `store.rs::watchdog_observations_fold_until_the_cause_ends`.
- Rules 8 to 10: `watchdog.rs::a_second_decision_is_refused_and_the_first_stays`
  and `::an_event_kind_ends_one_hour_after_its_last_observation`.
- Rules 11 and 12: `store.rs::an_action_row_names_its_incident_and_goes_with_it`.
- Rules 13 and 14: `watchdog.rs::the_incident_routes_filter_by_state_and_kind`,
  `::watchdog_items_publish_attention_changes_when_they_appear_and_clear`
  and `::a_fold_publishes_nothing`.
- Rules 15 to 17: `watchdog.rs::an_incident_past_its_deadline_becomes_a_watchdog_item`,
  `::with_no_watchdog_session_each_incident_becomes_an_item_at_its_limit`
  and `::the_item_targets_the_subject_or_the_watchdog_page`.
- Rule 17, the desktop item: `attention-watchdog.test.tsx::opens a watchdog incident and keeps it dismissible (expanded=%s)`.
  `attention-alerts.test.tsx::opens a watchdog item from its alert` proves that the alert opens the Watchdog page.
- Rule 18: `watchdog.rs::a_failed_forge_fetch_records_an_incident_that_a_good_fetch_ends`.
- Rules 19 and 20: `watchdog.rs::the_notes_take_the_user_and_refuse_another_session`,
  `::notes_over_the_size_limit_are_refused` and `::the_user_reads_and_clears_the_mutes`.
- Rules 21 to 24: `commands/watchdog.rs::tests::set_sends_only_the_flags_it_is_given`,
  `crates/ariadne-cli/tests/watchdog.rs::incidents_prints_the_columns_and_all_adds_the_closed_rows`,
  `::notes_set_reads_the_file` and `::attach_names_the_state_when_no_session_runs`.
- Rule 25: `commands/watchdog.rs::tests::each_watchdog_command_has_its_kind`.
- Rule 26: `watchdog.rs::incidents_folds_and_backstops_are_counted`.
- Rule 27 (the migration): `store.rs::the_seat_rebuild_keeps_every_session_row`
  and `::the_watchdog_actor_can_record_a_task_transition`.

### Task 3

- Rules 28 and 29: `watchdog_session.rs::turning_the_switch_on_starts_one_session_with_no_goal_or_task`,
  `::a_daemon_start_starts_the_watchdog_session`
  and `::a_watchdog_whose_agent_went_away_is_resumed_in_its_row`.
- Rules 30 and 31: `watchdog_session.rs::the_session_works_in_its_own_directory_on_the_setting_model`
  and `::a_model_change_switches_the_live_session`.
- Rule 32: `watchdog_policy.rs::the_watchdog_may_read_and_call_ariadne_and_nothing_else`
  and `::a_read_outside_the_home_and_the_repositories_is_rejected`.
- Rule 32a: `acp.rs::tests::each_supported_agent_is_launched_with_its_restriction`,
  `watchdog_policy.rs::a_client_that_runs_a_command_without_asking_ends_the_watchdog`
  and `::a_codex_command_in_the_read_only_sandbox_does_not_end_the_watchdog`.
- Rule 33: `mcp.rs::the_watchdog_seat_is_told_its_seat_and_no_id`.
- Rules 42 and 45: `tools.rs::tests::the_watchdog_read_tools_call_their_routes`,
  `watchdog_read.rs::only_the_live_watchdog_and_user_read_session_evidence`
  and `::a_far_session_is_refused_with_its_host`.
  Task 4 takes these read tools as existing interfaces.
- Rules 34 and 35: `watchdog_chat.rs::console_input_reaches_the_watchdog_and_its_trajectory`
  and `posts.rs::no_post_reaches_the_watchdog_session`.
- Rule 35 also rejects agent console routes: `watchdog_chat.rs::an_agent_cannot_send_console_input_to_the_watchdog`
  and `::an_agent_cannot_open_the_watchdogs_terminal`.
- Rule 36: `watchdog_session.rs::an_idle_watchdog_is_never_nudged`.
- Rule 2, the events of the session: `watchdog_session.rs::a_start_and_an_end_publish_watchdog_updated`.
- Rule 37: `watchdog_session.rs::turning_the_switch_off_closes_each_incident_as_switched_off_and_keeps_its_disposition`.

- A pending pin keeps quiet recovery active: `watchdog_recovery.rs::a_pending_model_change_does_not_suspend_quiet_recovery`
  and `::a_pending_effort_change_does_not_suspend_quiet_recovery`.
- The fixed recovery rules: `watchdog_recovery.rs::a_wedged_watchdog_is_relaunched_three_times_then_one_item`
  and `::an_exhausted_watchdog_moves_by_the_ladder_and_names_both_models`.
- Named-host attach: `crates/ariadne-cli/tests/watchdog.rs::attach_reads_the_selected_hosts_watchdog`.

### Task 4

- Rules 38 to 41: `watchdog_actions.rs::untold_incidents_go_out_in_one_prompt_when_the_watchdog_is_idle`
  proves batching, untrusted evidence and no repeat on a fold.
  `::a_prompt_carries_twenty_incidents_at_most` proves the batch limit.
  `acp.rs::tests::a_refused_prompt_leaves_its_incidents_open` proves a refused hand-off keeps the rows available.
- Rule 42: `mcp.rs::the_watchdog_seat_is_told_its_seat_and_no_id` checks the complete tool list.
- Rules 43 to 45: `watchdog_actions.rs::a_raised_incident_becomes_one_item`
  and `::each_tool_route_answers_its_contract_and_its_refusals`.
- Rules 46 to 49: `watchdog_actions.rs::an_action_route_refuses_every_caller_but_the_watchdog`,
  `::a_sent_text_names_the_watchdog_and_says_no_reply_is_possible`,
  `::a_relaunch_resumes_the_session_on_its_conversation`
  and `::a_switch_moves_the_session_and_refuses_default`.
- Rule 46a: `watchdog_actions.rs::each_tool_route_answers_its_contract_and_its_refusals`,
  `watchdog_actions.rs::mute_limit_counts_ten_successful_calls_per_daemon_hour`, and `tools.rs::tests::each_watchdog_tool_calls_its_route`.
- Rule 50: `watchdog_actions.rs::the_watchdog_fails_retries_and_cancels_a_task_as_its_own_actor`.
- Rule 51: `watchdog_actions.rs::a_far_task_is_refused_with_its_host` covers tasks and sessions.
- Rules 52 to 54: `watchdog_actions.rs::a_call_past_the_limit_is_refused_and_names_it`,
  `::progress_starts_the_count_again`, `::each_limit_counts_on_its_subject`,
  `::the_action_limit_survives_a_restart_and_two_store_handles`
  and `::the_read_tools_have_no_limit`.
- Rule 106, the action limits of this task: `watchdog/limits.rs::tests::each_fixed_number_has_its_value`.
  The tests of later tasks prove their own numbers and window limits.
- Rule 11: `watchdog_actions.rs::a_refused_incident_action_keeps_the_incident_subject`.
- Rule 55: `watchdog_actions.rs::each_action_is_counted_by_its_outcome`.

### Task 5

- Rule 56: `watchdog_session.rs::an_idle_watchdog_at_the_context_limit_is_renewed`
  and `::a_watchdog_in_a_turn_is_not_renewed`.
  `watchdog_session.rs::an_interrupted_renewal_retires_the_live_row_before_replacement` proves retirement recovery.
- Rule 57: `watchdog_session.rs::a_watchdog_with_no_window_size_is_renewed_after_a_hundred_turns`.
- Rule 58: `watchdog_session.rs::a_new_session_gets_the_notes_and_open_incidents`
  and `::renewal_delivers_twenty_one_open_incidents_once_in_batches`.
- Rule 2, a renewal: `watchdog_session.rs::an_idle_watchdog_at_the_context_limit_is_renewed`.
- Rules 59 and 60: `tools.rs::tests::the_notes_tools_read_and_replace_the_body`
  and `watchdog_session.rs::a_user_edit_of_the_notes_is_told_once`.

- Rules 52 and 106, notes writes: `watchdog.rs::the_watchdog_can_write_notes_thirty_times_per_hour`.

### Task 6

- Rules 61 and 62: `scheduler_attention.rs::watchdog_reports_quiet_without_nudging_or_relaunching`,
  `::a_running_turn_becomes_an_incident_at_the_flag_threshold`,
  `::watchdog_closes_quiet_incidents_when_the_agent_reports`,
  `::watchdog_leaves_sessions_waiting_on_people_alone`,
  `::idle_planning_and_obsolete_column_sessions_record_no_quiet_incident`
  and `::a_held_host_records_no_quiet_incident`.
  Transitions into exemptions close existing incidents:
  `::a_host_hold_closes_an_existing_quiet_incident` and
  `::an_idle_planning_orchestrator_closes_its_existing_quiet_incident`.
- Rule 63: `scheduler_attention.rs::watchdog_reports_exhaustion_without_switching`.
- Rule 64: `scheduler_attention.rs::watchdog_reports_failed_tasks_without_telling_the_orchestrator`
  and `::watchdog_keeps_a_task_with_a_spent_launch_budget_active`.
  The unchanged all-done notice is `::the_watchdog_gate_keeps_the_all_done_notice`.
- Rule 64a: `scheduler_attention.rs::an_agent_error_is_an_incident_before_any_user_item`
  and `::an_obsolete_columns_error_incident_closes_and_does_not_reopen`.
- Rule 64b: `scheduler_attention.rs::watchdog_reports_disconnection_without_a_flag_before_the_deadline`.
  The test proves the incident stays open when a resume fails.
  It also proves the flag waits for the deadline, and a resume closes the incident.
- Rule 65: `scheduler_attention.rs::the_watchdog_turn_keeps_the_fixed_relaunch_rule`.
- Rule 66: `watchdog_session.rs::a_watchdog_that_cannot_start_gives_one_item_after_three_attempts`.
- Rules 67 and 68: `watchdog_recovery.rs::an_exhausted_watchdog_moves_by_the_ladder_and_names_both_models`,
  `::an_exhausted_watchdog_with_only_unsupported_candidates_gives_one_item`
  and `::an_exhausted_watchdog_with_no_candidate_gives_one_item`.
  A new session tries the setting's model again:
  `watchdog_session.rs::turning_the_switch_off_and_on_starts_on_the_users_pin_again`.
- Rule 2, a give-up and an exhaustion: `watchdog_session.rs::a_watchdog_that_cannot_start_gives_one_item_after_three_attempts`
  and `watchdog_recovery.rs::an_exhausted_watchdog_with_no_candidate_gives_one_item`
  each wait for `watchdog_updated`.
- Rule 69, incident-code failures: Task 9a gives the proof.

### Task 7

- Rules 80 and 83: `watchdog_questions.rs::switch_off_between_ownership_read_and_binding_restores_the_user` proves the binding-time switch-off handoff.

- Rules 79 to 83: `watchdog_questions.rs::recovery_keeps_user_ownership_when_the_deadline_changes_during_scoring`
  and `::recovery_keeps_user_ownership_when_switched_off_during_scoring` prove concurrent recovery ownership.

- Rules 79 to 83: `watchdog_questions.rs::replay_without_a_score_restores_user_ownership`,
  `::an_expired_replayed_permission_restores_user_ownership` and
  `::a_stale_incident_cannot_allow_an_unscored_replay`.

- Rules 43 and 77: `watchdog_questions.rs::generic_resolution_cannot_abandon_an_unanswered_question`.

- Rules 70 and 71: `watchdog_questions.rs::a_task_agents_question_goes_to_the_watchdog_with_no_item`
  and `::a_planning_orchestrators_question_goes_to_the_user`.
- Rule 72: `watchdog_questions.rs::the_watchdog_answers_a_question_and_is_recorded`.
- Rules 73 and 74: `watchdog_questions.rs::a_question_routed_to_the_user_raises_its_item`,
  `::the_orchestrator_answers_a_routed_question`
  and `::an_orchestrators_own_question_is_never_routed_to_it`.
- Rules 75 and 76: `watchdog_questions.rs::the_orchestrator_answers_a_routed_question`,
  `::an_agent_cannot_answer_a_question`
  and `mcp.rs::the_orchestrator_seat_lists_answer_question`.
- Rules 77 and 78: `watchdog_questions.rs::an_unanswered_question_reaches_the_user_at_its_limit`
  and `::a_raised_question_that_the_user_answers_keeps_raised_and_closes_answered`.
- Rules 9, 73 and 78: `watchdog_questions.rs::a_raised_question_that_the_user_answers_keeps_raised_and_closes_answered`.
- Rules 79 and 80: `watchdog_questions.rs::a_gray_zone_request_goes_to_the_watchdog_with_no_item_and_no_stall`.
- Rule 81: `watchdog_questions.rs::the_watchdog_allows_denies_or_raises_a_request_and_learns_nothing`.
- Rule 82: `watchdog_questions.rs::a_model_deny_a_cap_and_no_score_stay_as_before`.
- Rule 83: `watchdog_questions.rs::an_unanswered_request_reaches_the_console_at_its_limit`.
- Rule 84: `mcp.rs::the_watchdog_seat_text_says_what_it_may_answer`.

### Task 8

- Rules 85 and 86: `far_tasks::watchdog::a_worker_watchdog_text_reaches_the_source_orchestrator`.
- Rules 87 and 88: `far_tasks::watchdog::a_worker_question_is_answered_by_the_source_orchestrator`.
- Rule 89: `far_tasks::watchdog::an_older_source_takes_no_watchdog_text`
  and `::an_older_worker_takes_no_answer`.
- Rule 90: `far_tasks::watchdog::a_replay_never_sends_a_watchdog_frame_again`
  and, for a route that the source never answers (rule 77),
  `::a_route_the_source_never_answers_becomes_the_user_item`.

### Task 9a: Typed incidents

- Rule 91, refused webhooks: `watchdog_incidents.rs::a_refused_webhook_records_its_repository_or_the_daemon`
  and `::an_encoded_webhook_repository_keeps_its_subject_before_extraction`.
- Rule 91, forge rate limits: `watchdog_incidents.rs::a_forge_rate_limit_opens_and_a_good_fetch_ends_it`.
- Rules 91 to 93, host and tunnel states: `watchdog_incidents.rs::host_and_tunnel_incidents_follow_their_states`
  and `::a_short_host_reconnect_records_nothing`.
- Rule 91, far hosts: `watchdog_incidents.rs::a_far_host_incident_waits_for_every_task_to_be_reachable`,
  `::existing_far_failures_open_at_detector_startup`, `::existing_far_failures_open_when_the_watchdog_is_enabled`
  and `::a_queued_unreachable_update_records_after_a_quick_recovery`.
- Rule 91, hooks: `watchdog_incidents.rs::a_hook_reconcile_error_ends_after_the_next_good_reconcile`.
- Rule 93, hook callers: `watchdog_incidents.rs::a_hook_failure_caller_marks_its_warning_as_typed`.
- Rule 91, HTTP failures: `watchdog_incidents.rs::an_api_internal_error_names_the_route_template`
  and `::body_limit_refusals_before_extraction_record_the_subject`.
- Rule 91, loop termination: `watchdog/typed.rs::tests::a_loop_that_ends_or_panics_records_its_failure`.
- Rule 91, closure while the switch is off: `watchdog/typed.rs::tests::recovery_closes_an_incident_while_watchdog_is_disabled`.
- Rule 91, shared scheduler loops: `scheduler/mod.rs::tests::a_loop_incident_stays_while_any_target_still_fails`.
- Rule 91, closure with nothing open: `store.rs::ending_a_cause_with_no_open_incident_takes_no_writer`.
- Rule 91, telemetry maintenance: `telemetry/retention.rs::tests::a_failed_retention_pass_ends_after_a_successful_pass`.
- Rule 91, background passes: `watchdog_incidents.rs::a_background_pass_failure_ends_after_a_successful_pass`
  and `::a_forge_reconcile_pass_failure_ends_after_recovery` (including loop termination).
- Rule 91, relays: `watchdog_incidents.rs::a_relay_reconnect_failure_ends_when_the_session_is_retired`.
- Rule 69, incident recording: `watchdog_incidents.rs::a_failed_incident_write_is_an_item_and_never_an_incident`
  and `watchdog_questions.rs::a_refused_question_write_is_an_item_and_never_an_incident`.
- Rule 4: `watchdog_incidents.rs::webhook_failures_record_nothing_while_the_switch_is_off`.
- Typed observations bypass generic capture: `watchdog_incidents.rs::typed_incidents_survive_a_log_burst`.

### Task 9b: Log capture and hourly delivery limit

- Rules 94, 95 and 98: `watchdog_incidents.rs::generic_capture_filters_folds_and_honors_mutes_and_the_switch`, `watchdog_incidents.rs::ordinary_tracing_events_keep_distinct_source_locations`, and `watchdog_recovery.rs::a_failed_watchdog_session_does_not_create_a_generic_incident`.
- Rule 95: `watchdog_incidents.rs::a_full_generic_queue_keeps_telemetry_and_counts_dropped_records`.
- Rules 39 and 96: `watchdog_session.rs::cancelling_an_unwritten_incident_prompt_releases_its_location_for_delivery`.
- Rule 96, concurrent release: `ariadne-store/src/watchdog.rs::delivery_release_tests::a_refused_delivery_cannot_release_another_attempts_claim`.
- Rules 37 and 94, enablement during cleanup: `ariadne-store/src/watchdog.rs::switch_off_cleanup_tests::stale_switch_off_cleanup_preserves_incidents_observed_after_enable`.
  `watchdog_session.rs::a_new_session_gets_the_notes_and_open_incidents` proves startup delivery.
- Rule 96: `watchdog_session.rs::generic_delivery_keeps_a_reopened_location_out_of_the_next_prompt`,
  `ariadne-store/src/watchdog.rs::generic_log_tests::log_closure_uses_delivery_or_undelivered_user_raise_time`,
  `::an_expired_location_hold_allows_a_new_claim`,
  `watchdog_incidents.rs::delivery_claims_serialize_refusals_retry_and_restart_holds_without_a_told_mark`
  and `::confirmed_delivery_blocks_a_new_row_at_the_same_location_after_restart`.

### Task 9c: Mute tool

- Rules 42, 97 and 98: `watchdog_actions.rs::the_watchdog_mcp_mute_and_user_clear_restore_generic_capture`
  builds the current CLI through Nextest setup, invokes its watchdog MCP seat
  against one daemon, checks suppression,
  clears through its user route, and checks restored generic capture.

- Rules 97 and 98: `watchdog_actions.rs::a_log_mute_closes_without_changing_disposition_and_clear_restores_capture`, `watchdog_actions.rs::mute_refuses_other_callers_unknown_and_typed_locations_and_duplicates`, `watchdog_actions.rs::mute_limit_counts_ten_successful_calls_per_daemon_hour`,
  and `tools.rs::tests::each_watchdog_tool_calls_its_route`.

### Task 10

- Rules 99 and 100: `watchdog-page.test.tsx::sends a switch change to the selected host`,
  `::sends only the changed effort from the host model picker`
  and `::puts the old values back and shows the daemon's message on a refusal`.
- Rule 101: `watchdog-page.test.tsx::opens the mocked watchdog session and sends a message to it`
  and `::follows a renewed session while its console is open`.
- Rule 102: `watchdog-page.test.tsx::shows incident facts, evidence, and recorded actions`
  and `::requests closed incidents and opens a linked incident on the same host`.
- Rule 103: `watchdog-page.test.tsx::saves notes and clears a mute on the selected daemon`.
- Rule 104 and rule 2: `events/watchdog.test.ts::%s refreshes watchdog data on the emitting host only`
  and `watchdog-page.test.tsx::updates notes when another client changes them`.

### Task 11

- Rule 105: `doctor/watchdog.rs::tests::the_watchdog_line_warns_and_never_fails`.

### Task 12: Moves off held and down hosts

- Rules 1 and 3, the key: `store.rs::the_held_wait_limit_starts_at_ten_minutes_and_changes_alone`
  and `watchdog.rs::the_held_wait_limit_is_read_and_changed_alone`.
- Rule 21, the key: `commands/watchdog.rs::tests::set_sends_only_the_flags_it_is_given`
  and `crates/ariadne-cli/tests/watchdog.rs::the_held_wait_limit_is_set_alone_and_shown`.
- Rule 42: `mcp.rs::the_watchdog_seat_is_told_its_seat_and_no_id` checks the complete tool list.
- Rules 46a and 50a: `tools.rs::tests::a_watchdog_move_posts_its_own_route_with_the_incident`.
- Rules 50a, 51, 52 and 106, the move: `far_tasks::watchdog::only_the_source_watchdog_moves_a_far_task`
  proves the worker's refusal, the source's move with no host, its `done` row and the limit.
  `watchdog/limits.rs::tests::each_fixed_number_has_its_value` proves the limit of `move_task`.
- Rules 50a and 52, a waiting move:
  `far_tasks::watchdog::a_pending_watchdog_move_keeps_its_slot_until_it_finishes`
  and `::a_pending_watchdog_move_that_ends_frees_its_slot`.
- Rule 91a: `watchdog_moves.rs::a_task_held_past_the_limit_is_one_incident_until_it_starts`,
  `::a_held_task_records_nothing_while_the_switch_is_off`
  and `far_tasks::watchdog::a_task_held_on_its_worker_is_an_incident_of_the_source_until_it_moves`.
  The kind reaches the user at its limit: `watchdog.rs::with_no_watchdog_session_each_incident_becomes_an_item_at_its_limit`.
  The rebuild of the kind check: `store.rs::the_held_wait_rebuild_keeps_every_incident_and_its_actions`.
- Rule 91a, `host_down`: `far_tasks::watchdog::a_down_host_incident_names_the_tasks_on_the_host`.
- Rule 91b: `mcp.rs::the_watchdog_seat_text_says_how_to_move_tasks`.
- Rule 100, the key: `watchdog-page.test.tsx::shows the held wait and sends only its change`
  and `::puts the old held wait back and shows the daemon's message on a refusal`.

## Known gap

- The path check of rule 32 covers only a client that asks before a read
  or a search. A client that reads with no permission request reads any
  path.
- For `claude-acp` and OpenCode, the daemon trusts the deny rules of the
  client (rule 32a). The suite runs a stub agent, so its tests prove only
  that each launch carries its restriction.
- A `codex-acp` watchdog can run a command that reads each file that the
  daemon user can read, and cannot write. The read limit of rule 32 to the
  Ariadne home and the repositories does not hold for it. The daemon sees
  such a call only after it ran. The user accepted this gap on
  2026-12-03.
- A `watchdog_post` that the source drops reaches nobody, and nothing tells
  the worker watchdog (rule 90).

## Sources

`crates/ariadne-daemon/src/watchdog/typed.rs` (lossless state observations),
`crates/ariadne-daemon/src/webhooks.rs` (refusals outside body extraction),
`crates/ariadne-store/src/watchdog.rs` (incident recording and its failure item),
`crates/ariadne-daemon/src/launcher.rs` (`spawn_ctx_with`, `launch`,
`resume_in_place`: no session without a goal, a task or a request, and the
permission mode of a repository), `crates/ariadne-store/migrations/0021_remote_tasks.sql`
(the rebuild of `agent_sessions`), `crates/ariadne-core/src/state_machine.rs`
(`Actor`), `crates/ariadne-daemon/src/http/caller.rs`,
`crates/ariadne-daemon/src/http/source_sessions.rs` and `source_tasks.rs`
(the user and the orchestrator only), `crates/ariadne-daemon/src/acp.rs`
(`answer_question`, `closed_by`, the one permission slot of a session),
`crates/ariadne-daemon/src/http/questions.rs` (no caller check),
`crates/ariadne-daemon/src/scheduler/quiet.rs` (the shelter of
`waiting_permission`), `crates/ariadne-daemon/src/telemetry/logs_exporter.rs`
(the log record on its own runtime), `crates/ariadne-cli/src/hosts.rs`
(`KINDS`), `crates/ariadne-daemon/src/source_posts.rs` (the `source_post`
frame), `crates/ariadne-daemon/src/config.rs` (`auto_switch`).
