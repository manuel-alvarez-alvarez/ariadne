---
id: 041
status: current
updated: 2026-12-29
areas: [api, client, daemon, store]
commits: []
tests:
  - crates/ariadne-daemon/tests/it/link_stream.rs
  - crates/ariadne-daemon/src/link.rs
  - crates/ariadne-daemon/tests/it/host_sync.rs
  - crates/ariadne-daemon/tests/it/fleet_state.rs
  - crates/ariadne-daemon/tests/it/portable_config.rs
  - crates/ariadne-client/src/lib.rs
  - crates/ariadne-daemon/src/hosts.rs
  - crates/ariadne-daemon/src/hosts/scan.rs
  - crates/ariadne-daemon/src/hosts/fleet.rs
  - crates/ariadne-daemon/src/sync_digest.rs
---

# Daemon link

How the local daemon and each host daemon talk: one filtered, resumable
event stream from each host, targeted requests to each host, pushes of only
the changed setting, a digest that finds drift, and a read-only fleet state on
each host.

## Scope

In: the link between the local daemon (the **source**) and each configured
host daemon (the **host**). The spec has three parts. Each part is built by
its own task, and no part uses code that another part adds:

- Part A, stream and dispatch (rules 1 to 22).
- Part B, pushes and drift repair (rules 23 to 41).
- Part C, fleet state (rules 42 to 57).

Each part works where the other two are absent, on the source and on the
host (rules 22, 24 and 50). Each part finds out by itself whether the host
has it (rules 1, 23 and 42).

The link keeps these properties of spec 037:

- The topology is a star. The source talks to each host. Hosts do not talk
  to each other.
- The sync goes one way. The source pushes, and its value wins. Nothing is
  read back from a host into a source setting (037 rule 29).
- SSH is the carrier of an `ssh` host (037 rule 12). A `direct` host keeps
  its endpoint.
- The link adds no credential. Access to the host's socket through the
  carrier is the only access, as before.

Out: links between hosts, a sync in two directions, a new credential, the
settings that a sync adds, the clone of a missing repository, HTTP/2 on
the link (the user chose HTTP/1.1 with pooled connections), the desktop
app's own streams (015), and the CLI. The transports, the envelope and the
general stream are spec 012's. Hosts, their setup and the far task rules
that this spec does not replace are spec 037's. Posts across hosts are spec
039's.

### Rules this spec replaces

This spec replaces these rules. The column "Toward" says which hosts each
replacement applies to. A host with part A lists `link-stream-v1` (rule 1).
A host with the digest answers `GET /v1/sync/digest` (rule 23). A change
that is only in the source applies toward every host, also an older one
(rule 23). The text of 037 and 012 stays as it is. Toward any other host,
the replaced rule holds.

| Replaced rule | Replaced by | Toward | What changes |
| --- | --- | --- | --- |
| 037 rule 30, for a `ready` host with an open link stream | rules 12 to 14 | a host with part A | No health check while the link stream is open. Silence of the stream makes the host `down`. |
| 037 rule 116, the sentence "for another host the `stats` and `pressure` of its last good health answer" | rule 12 | a host with part A | The stats and pressure come from the link stream. |
| 037 rule 98, the sentence "the goal's daemon follows `GET /v1/events/stream` of each `ready` host" | rules 2 to 6 | a host with part A | The source follows a filtered link stream. |
| 037 rule 100, the sentence "Then it reads again each far task that went to the host" | rules 7 to 11 | a host with part A | A replay, else one batched read. |
| 037 rule 107, the sentence "Reconnection reads the worker before clearing `host_unreachable` in the current connection" | rules 7 to 11 | a host with part A | The replay or the batched read is the read of the worker. |
| 037 rule 23, the full push on each `ready` | rules 35 and 36 | a host with the digest | Only the items whose digests differ are pushed. |
| 037 rule 25, the sentence "Its next `ready` starts the push of rule 23 again" | rule 36 | a host with the digest | The next `ready` reads the digest first. |
| 037 rule 24, "any repository event with rule 26" | rules 28 and 29 | every host (source only) | Only the changed repository is pushed, and each repository whose pair moved. |
| 037 rule 43, the sentence "The daemon checks supporting files at each `host_check`" | rules 30 and 31 | every host (source only) | One check for each daemon, not for each host, from file stamps. |
| 037 rule 69, the sentence "Host checks detect source configuration and explicit agent-flag changes" | rules 30 and 31 | every host (source only) | A stamp check of `config.toml` for each daemon, and a push on each agent-flag write. |

012 rule 5 is not replaced. A link stream that lags gets `resync` and closes,
as before. What the source does next is rules 7 to 10.

These behaviors of the present code have no rule in 037 or 012. This spec
changes them, toward a host that has the part:

| Code | Present behavior | Rule |
| --- | --- | --- |
| `far.rs`, `supervise` | Each local task or goal event wakes the worker of every host. | 15 |
| `far.rs`, `close_goals` | Each wake reads `GET /v1/goals` of the host. | 16 and 18 |
| `far.rs`, `dispatch_all` and `source_references` | Each wake reads each source reference again. | 16 and 17 |
| `far.rs`, `on_frame` | Each `task_updated` of a reference, and each session frame of one, reads the task again. | 6 |
| `far.rs`, `on_frame` on `resync` | A `resync` reads each far task again. | 7 to 10 |
| `far.rs`, `source_references` | A `409` of a cancel reads the task again. | 20 |
| `http/tasks.rs` `far_client`, `http/query/fan.rs` | A new client for each request. | 24 |
| `hosts/sync.rs`, `scan` | Each host reads every skill file each `host_check`. | 30 |

## Behavior

### Part A: stream and dispatch

#### Agreement

1. `GET /v1/remote-tasks/protocol` lists `link-stream-v1` in
   `capabilities` on a host that has part A. Part A is the only part that
   adds to this list, except `fleet-state-v1` (rule 42). The source reads
   the route once for each `ready`. A
   host that answers `404`, or that does not list the capability, gets the
   stream, the health checks and the dispatch of spec 037 as they were.

#### The link stream

2. The source opens `GET /v1/events/stream?source=<daemon id>&link=v1`, with
   `after=<cursor>` where it holds a cursor of this host (rule 7). An older
   host ignores the unknown parameters (012 rule 3 refuses unknown fields
   only in request bodies). Rule 1 keeps a source from relying on them.
3. A link stream sends these frames, and no other:
   - `heartbeat`, `resync` and `source_post` (012 rule 5, 039 rule 15);
   - `task_created`, `task_updated` and `task_branch_updated` of a **source
     task**;
   - `session_created` and `session_updated` of a session of a source task;
   - `explanation_updated` of an explanation of a source task (044);
   - `host_updated` and `host_deleted` whose host is `local`, which is the
     host itself;
   - `link` (rule 8).
4. A source task is a task whose remote execution context names the
   source's daemon ID (`source_goal.daemon_id`, else `source_daemon_id`),
   or a legacy mirror task, which has an `origin_task_id`. A legacy task
   records no source, so it goes on every link stream.
5. A link stream sends no `agent_event`, no goal event, no catalog,
   repository, permission, forge, issue, request, dashboard or attention
   event, and no `host_updated` of another host. It sends no event of a task
   of another source or of a task that has no source.
6. When the host records a session event of a source task in its ring (rule
   8), it records next a `task_updated` entry of that task, as the host reads
   it then, with a null `transition`. The two entries have their own
   positions, so a replay sends both (rule 8). The source writes the task
   from the frame, and sends no `GET /v1/tasks/{id}` for a frame.

#### Cursor and resume

7. Each ring entry has a position `<boot>-<seq>`. `boot` is a ULID that the
   host makes when it starts. `seq` grows by one with each entry, for all
   sources together, so positions are in order. A frame sent from an entry
   has its position as `id`. The source keeps, for each host name, the
   position of the last frame it applied as its cursor. A new worker of the
   same host uses it. A restart of the source loses it.
8. The host keeps the last 2048 entries in a ring: its bus events without
   `agent_event`, and the entries of rule 6. Reason: 2048 is twice the bus
   capacity of 1024 (012), so a stream that lags off the bus can still
   resume. At the rate measured on one busy daemon (1.45 frames each
   second), the ring holds about 23 minutes, far over the 60-second cap of
   the forward backoff (037 rule 12). The host follows the ring before it
   reads it. After the `heartbeat`, it sends:
   - when `after` names its current `boot` and the ring still holds the
     entry after it: each later entry that rule 3 passes, in order, then
     `link` with `{"resumed": true, "cursor": <position>}`;
   - else: `link` with `{"resumed": false, "cursor": <position>}`.
   `cursor` is the position of the newest entry when the host followed the
   ring. Then the host sends each newer entry that rule 3 passes, live. It
   sends no position twice, and leaves out none between the replay and the
   live entries. The opening `heartbeat` carries no `cursor`.
9. The ring never holds a `source_post`. A post is sent one time at most
   (039 rule 18), and a replay does not send it again.
10. On `{"resumed": false}`, the source makes one batched read:
    `POST /v1/remote-tasks/read` with `{"ids": [...]}`. The ids are those of
    each far task and source reference of the host whose state is not final
    at the source (037 rule 98). The host answers `{"tasks": [TaskDto],
    "missing": [id]}` in the order of `ids`. A request takes 500 ids at most,
    and more ids take more requests. Reason: 500 tasks of 4.3 KB (the
    measured size of one task) is about 2 MB. A missing id is logged, as a
    `404` is today (037 rule 100). The OpenAPI document carries the route.
    The source keeps the frames that arrive during the read, and applies
    them after the answer, in order. A snapshot older than the one the
    source holds writes nothing (037 rule 107).
11. The source's cursor only grows. It names a position up to which the
    source has applied every entry that rule 3 passes:
    - an applied frame moves the cursor to its `id`;
    - after `{"resumed": true}`, the cursor moves to the `cursor` of `link`,
      once every replayed frame is applied;
    - after `{"resumed": false}`, the cursor moves to the `cursor` of `link`
      only once the read of rule 10 and the frames kept during it are
      applied;
    - after `link`, each idle `heartbeat` carries `cursor`: the newest
      position that the host has sent or left out for this stream. The
      cursor moves to it once every frame before it is applied. So a host
      with no frame for this source does not let the cursor fall out of the
      ring.
    A move to a lower position than the cursor holds changes nothing. A
    connection that drops before the replay or the read is done leaves the
    cursor where it was, so the next connection asks again from there.
    When resume fails, the source discards the held snapshots from the
    lost replay. A send still under way stays stale until its recovery
    records the host's current task. An obsolete wait with the same
    `updated_at` cannot reject that recovery. Frames received during the
    batched read can establish new holds.
    After the replay or the read, the source clears `host_unreachable` on
    the far tasks of the host, in the same `ready`. An answer of an earlier
    `ready` writes nothing (037 rules 99 and 100).

#### Load and liveness

12. The source writes the `stats` and `pressure` of each `host_updated` frame
    of the host's `local` into the host's own `HostDto` (037 rules 112 to
    116), and publishes the host where they changed. The host publishes
    `local` at each sample where its load changed (037 rule 112).
13. While the link stream of a `ready` host is open, the source sends no
    `GET /v1/health` to it. Any frame counts as an answer.
14. On a link stream, the host sends a `heartbeat` after each `host_check`
    (5 seconds) with no other frame, not after 15 seconds. Reason: the
    source then sees a frame at least each 5 seconds, as it sees a health
    answer today. A link stream with no frame for `host_unanswered` makes the
    host `down`, with the error `<endpoint> has not answered for
    <host_unanswered>: the event stream is silent`. An `ssh` host then loses
    its forward, as in 037 rule 30. When the link stream closes for another
    reason, the health checks of 037 rule 30 start again until a link stream
    is open.

#### Dispatch

15. A local event of a task goes to the worker of the host of that task, and
    to the worker of the host of each task that depends on it. A local event
    of a goal goes to the worker of each host that has a far task or a
    source reference in that goal. No other worker gets it.
16. A worker that gets an event acts on that task or goal alone. It reads no
    list from the host: no `GET /v1/goals`, and no read of other far tasks or
    references.
17. A worker sends a request to the host only when an action is due: a send
    of a free far task (037 rule 97), a cancel, an authorization, a
    dependency failure, a dependency retry, a retry, or the end of a legacy
    linked goal. It decides from the source's own store and the cached worker
    snapshot (037 rule 105). It sends no read to decide.
18. A legacy linked goal ends with `POST /v1/goals/{id}/complete` or
    `/cancel` on the linked goal id that the source recorded on its far
    tasks (037 rule 96).
19. A write that a worker makes from a host frame causes no request to that
    host, unless rule 17 finds an action due.
20. An action that answers `409` reads its one object by its id, and no
    list: a task with `GET /v1/tasks/{id}`, a linked goal with
    `GET /v1/goals/{id}`. A linked goal that is `completed` or `cancelled`
    ends the action of rule 18, also where the answer of the first request
    was lost. A task read writes the snapshot as rule 6 does.
21. On each open of the link stream, the worker makes one pass over every far
    task and source reference of the host, with rules 16 to 20. A request
    that is not answered is tried again after `far_retry`, for its own task
    or goal alone.
22. Part A needs no other part. Its follower keeps its own HTTP client for
    each `ready`, and the batched read and the actions go through it. Where
    part B is absent, the answers are not compressed.

### Part B: pushes and drift repair

#### Agreement

23. Rules 32 to 41 need `GET /v1/sync/digest` on the host. The pusher reads
    it on each `ready` (rule 35). The route never answers `404` itself, so a
    `404` means a host without it, and that host gets the full push of 037
    rule 23. A host with the digest also lists `sync-digest-v1` in the
    `capabilities` of `GET /v1/remote-tasks/protocol`, for a client that
    reads the list. The pusher does not read it: the `404` is its check.
    Rules 24 to 31 need no agreement: they change only what the source sends
    and how.

#### Connection and compression

24. Part B keeps one HTTP client for each `ready` host endpoint. These calls
    go through it: the routes that act on far tasks, sessions and posts, the
    query routes (037 rule 17), the model route (037 rule 91) and the
    pusher. The client keeps its connections open, so a call opens no new
    SSH channel. A changed endpoint replaces the client. The follower of
    part A and the pusher of part C keep their own clients, and part B needs
    neither.
25. Each `ariadne-client` client sends `Accept-Encoding: gzip`, and decodes a
    `gzip` answer. So the clients of parts A and C gain it too.
26. The daemon answers with `Content-Encoding: gzip` when the request accepts
    it, the body is JSON, and the body is 1 KiB or more. Reason: below 1 KiB
    the gain is small. The measured health answer goes from 441 B to 288 B.
    Event streams are not compressed.
27. The SSH forward does not set `Compression`. Reason: the OpenSSH manual
    advises against compression on a connection that carries trusted and
    untrusted traffic, and the forward also carries the desktop app and
    agent text. Request bodies are not compressed: a push sends one changed
    item, and the large bodies are answers.

#### Changed items

28. A `repository_updated` event pushes that one repository: one
    `PUT /v1/repositories/{id}` to the host repository of its pair (037 rule
    26). The pusher uses the pair of the last read where the repository's
    forge repository (kind, host, owner, name) and base branch are the same
    as at that read. Else it applies rule 29.
29. A `repository_created` or `repository_deleted` event, an update that
    changes the forge repository or the base branch, and a pusher with no
    pairs yet read `GET /v1/repositories` of the host one time, and pair
    again. A repository that the host clones (037 rule 119) joins the list
    of that read with the registration that the clone answers, so the push
    takes no second read. The pusher then pushes the changed repository and
    each other repository whose pair moved, and counts
    `missing_repositories` and `skipped_permissions` again (037 rules 22 and
    27).
30. One scan runs for each daemon at each `host_check`, not one for each
    host. It reads the stamp of each file of each skill directory and of
    `config.toml`: the size, the modification time, the inode and the mode.
    It reads the content of a file only where its stamp changed.
31. A skill whose files changed is queued on the pusher of each `ready` host.
    A changed `config.toml` queues the configuration push (037 rule 64) on
    each `ready` host. A write of an agent's extra flags
    (`PUT /v1/agents/{id}`) changes only the store, so it queues the
    configuration push on each `ready` host itself. A scan that finds no
    change queues nothing and reads no content.

#### Digest and drift repair

32. `GET /v1/sync/digest` on the host answers `SyncDigestDto`: `format` (2; a host answering another format gets the full push),
    `digest`, and `items`, a map from an item key to a digest. The answer has
    `ETag` set to `digest`. A request with `If-None-Match` equal to `digest`
    gets `304` with no body. The OpenAPI document carries the route.
33. The item keys and what each digest covers:
    - `skill:<name>`: the document and each supporting file (path, bytes,
      executable bit), as a skill push sends them (037 rule 43); a built-in
      skill at its shipped default digests as default plus its files, so a host
      copy that is not default drifts and a reset repairs it (037 rule 23);
    - `workflow:<name>`: the document;
    - `repository:<host repository id>`: `default_workflow`, `description`,
      `permission_mode`, `base_branch`, `forge.enabled`, `forge.webhook_enabled`
      and `forge.poll_interval_minutes` (037 rules 26 and 122);
    - `learned:<host repository id>:<tool name>:<level>:<key>`: the fields
      that `POST /v1/permissions/learned` writes (037 rule 27);
    - `ai`: `enabled`, both thresholds, and the `gateway` and `model` of the
      AI permission model (037 rule 28);
    - `model_rank:<model id>` and `model_disabled:<model id>`: the rank of a
      model that has one, and a model that is turned off. A key exists only
      where the setting does, so a rank or a flag that only the host has is
      never compared (037 rule 120);
    - `dashboard:<name>`: the document, or `default` for a shipped dashboard
      at its default, so a reset agrees with the host whatever its default
      is (037 rule 121);
    - `tunnel`: the switch (037 rule 123);
    - `ai_gateway:<name>`: `base_url` and `api_key` (037 rule 145);
    - `coding_models:<name>`: the coding models of the gateway, in order. A
      host with the route has this key for each gateway, also for an empty
      list (037 rule 145a);
    - `decision_model`: the gateway and model, or two nulls (037 rule 146);
    - `acp_agents`: the id and the version of each agent of the installed set.
      The host digests the set that it saved. A host that saved none has no
      such key (043, rules 58 and 60a);
    - `config`: the values that the host applies now for the fields that
      the source manages. These are each portable field (037 rule 64), each
      agent of the last accepted `PUT /v1/config/sync` body without its
      `command`, and the flag list that the host applies now for each agent
      id in that body's `agent_flags`. An agent's `command` and each
      worker-only agent and flag list are left out. Reason: the host keeps
      those by design (037 rule 65), so a digest with them would push again
      for ever. A host edit of a managed value, for example a flag list
      written with `PUT /v1/agents/{id}`, changes the digest. The host keeps
      the applied agent ids, flag ids and skipped agent metadata of the last
      accepted body in `portable-managed.json` beside `portable-config.json`. A host that
      has accepted no body has no `config` key, so the source pushes it.
      For each skipped agent, the host keeps its id, command and icon in
      sync metadata. While the command is absent from PATH, the digest
      includes its id and icon while the host has no mapping for that id.
      Once the command is available or the host has a mapping, the host
      omits it from the digest, so the next digest read pushes the agent
      (`host_sync::flaky::installing_a_command_makes_source_sync_the_skipped_agent`,
      `host_sync::a_worker_mapping_clears_a_skip_after_restart`). A status
      read excludes skipped agents that now have a live worker mapping.
      On a new connection, the source reads the configuration status even
      when the digest agrees, so it reports the skipped agents without a
      redundant push (`host_sync::a_restarted_source_reads_the_existing_skip_without_pushing`).
      If that status names a skipped command that the source no longer
      names, the source pushes its configuration
      (`host_sync::a_restarted_source_pushes_a_changed_command_of_a_skipped_agent`).
      It also pushes where the command of a skipped agent now holds an
      explicit path, so the host refuses it (037 rule 65,
      `host_sync::a_restarted_source_fails_on_a_path_added_to_a_skipped_agent`).
      A failed first digest scan does not lose that read on its retry
      (`host_sync::a_failed_first_digest_read_still_reports_skips_after_retry`).
      After a status arrives, a failed restart keeps its next transfer as a PUT
      (`host_sync::a_failed_restart_is_retried_after_a_digest_read`).
    A digest is the lowercase hex SHA-256 of the canonical JSON of those
    fields: object keys sorted, no white space. `digest` is the SHA-256 of
    the keys and digests in key order.
34. The source computes the same map for each item it pushes, with the host
    ids of its pairs. For `config`, it digests the same fields of the body it
    would send, with no `command`. An item whose key is absent on the host,
    or whose digest differs, is pushed again with the source's value. A key
    that only the host has is not touched (037 rule 23). A digest with no
    `decision_model` key identifies a host that predates the route, so the
    source skips this item (037 rule 146). A gateway that the host has with no
    `coding_models:<name>` key does the same for that item (037 rule 145a). A push that a digest starts always
    sends its request, also where the body is the same
    as the last push: for `config`, a `PUT /v1/config/sync`, not a
    `GET /v1/config/sync`.
35. On each `ready`, the pusher reads the digest before it pushes.
36. It then pushes only the items that rule 34 finds. Queued deletions still
    run (037 rule 25).
37. The pusher reads the digest again when its queue is empty after a push,
    and each `sync_digest_interval` (60 seconds) while the host is `ready`,
    with `If-None-Match`. Reason: a change made by hand on the host lives 60
    seconds at most, for one small request each minute.
38. The host is `in_sync` when rule 34 finds no item to push, no push has
    failed, and no restart waits. A push that rule 34 starts fails and
    retries as in 037 rule 25.
39. A digest does not change 037 rule 68. A configuration push answered with
    `pending_restart` keeps that state. While it lasts, the pusher reads
    `GET /v1/config/sync` with each digest read, until the host reports
    `in_sync` or `failed`.
40. A digest `format` that the source does not know falls back to the full
    push of 037 rule 23.
41. A digest finds no deletion made at the source: the key of a deleted item
    is then only on the host, and stays. Deletions keep the queue of 037 rule
    25. An item that the source holds and the host lost, also by a deletion
    on the host, is pushed again (rule 34).

### Part C: fleet state

#### Agreement

42. A host with part C lists `fleet-state-v1` in `capabilities` of
    `GET /v1/remote-tasks/protocol`. The source reads the route before it
    pushes, and pushes the fleet state only to a host that lists the
    capability (rule 47). A host that does not list it, or that answers
    `404` to the route or to `PUT /v1/fleet`, gets no fleet state until its
    next `ready`.

#### Content

43. `FleetStateDto` is:
    - `source`: the source's `daemon_id` and `version`;
    - `revision`: a counter that the source keeps in its store. It grows by
      one with each new content, and the source writes it before the push.
      Reason: it survives a restart of the source and a change of its
      clock, so a newer state always has a higher revision;
    - `you`: the name that the source gives the receiving host;
    - `hosts`: one entry for each host of `GET /v1/hosts` of the source, in
      that order. An entry has `name`, `kind`, `status`, `color`, `held`,
      `held_reason` (the names of the metrics that hold the host, such as
      `memory, disk`, with no value: rule 44), `pressure` (the worst level,
      or null) and `sync_state`.
      The source's own entry has the name `local`, as the source names it;
    - `goals`: one entry for each goal of rule 45. An entry has `id`,
      `title` and `status`;
    - `tasks`: one entry for each task of rule 45. An entry has `id`,
      `goal_id` (null for a task with no goal), `title`, `status` and
      `host`, the host that runs the task as the source names it (`local`
      for the source);
    - `truncated`: true where rule 46 left out a goal or a task.
44. The fleet state has no other field. It has no raw stats, no
    description, no reason, no branch, no request URL, no path, no
    repository, no session, no transcript and no setting. Reason: stats
    change at each sample, so a push of them would send each host's load to
    every host each 5 seconds. The other fields can carry secrets, local
    paths or session content.
45. The goals are the goals of the source whose status is `planning` or
    `active`. The tasks are each task of those goals, and each task with no
    goal whose status is not final. A `completed` or `cancelled` goal leaves
    the fleet state, with its tasks.
46. The fleet state has 100 goals and 500 tasks at most: the goals and the
    tasks that changed last. A goal or a task (a mirror of a far task too) changed when it was created or moved
    to another status (a dependency failure is one), so an edit of a field that the state does not hold
    never moves it in or out. The lists are sorted by ID. A title is cut at 120 characters. Reason: an
    entry is about 200 B, against 4.4 KB for a whole task (measured), so a
    push stays near 120 KB at most.

#### Push

47. The source sends `PUT /v1/fleet` with the whole `FleetStateDto` to each
    `ready` host on its `ready`, and after each change of the content of
    rules 43 to 46. A change of a field that the fleet state does not hold
    sends no push.
48. The source sends at most one push to a host each `fleet_settle` (1
    second), with the newest content. Reason: a restart of the source moves
    every host at once, and one push then carries all of the moves. The
    traffic stays small: this daemon's store shows 447 task status changes
    in 9.5 days, 12 in its busiest minute. At the size limit of rule 46,
    that minute costs about 24 KB/s for each host. A state with one active
    goal is about 2 KB.
49. A push that fails is tried again after `host_sync_retry`, doubled after
    each failure up to 60 seconds, as in 037 rule 25. A newer content
    replaces the failed one. A failed fleet push holds back no other push and
    does not change `sync.state`.
50. Part C needs no other part. Its pusher keeps its own HTTP client for each
    `ready`, and follows the local bus for the changes of rule 47.

#### On the host

51. The host keeps one fleet state for each source daemon ID: the one with
    the highest `revision`. A push with a lower or equal `revision` changes
    nothing and answers `200` with the state the host keeps. So a late push
    never writes over a newer one.
52. The host writes the fleet states to `fleet.json` under its home, so a
    restarted host keeps them.
53. `GET /v1/fleet` answers `{"states": [ReceivedFleetStateDto]}`, sorted by
    source daemon ID. It answers an empty list where no source has pushed.
    The OpenAPI document carries `GET` and `PUT /v1/fleet`.
54. The host never changes a fleet state. `PUT /v1/fleet` refuses a request
    with a session header with `403`, so no agent writes it. No other route
    writes it.
55. A changed fleet state publishes `fleet_updated` with the
    `FleetStateDto`. It has no goal or task scope. The link stream does not
    send it (rule 5).
56. A host without part A or part B takes the fleet state all the same:
    rules 51 to 55 need only part C on the host.
57. A `ReceivedFleetStateDto` is a `FleetStateDto` with one more field,
    `received_at`: the time, as RFC 3339, at which the host received this
    revision. The host sets it when it keeps a state. The source never
    sends it, and a push of the same revision does not move it. Reason: the
    host's own clock tells how old a state is, whatever the source's clock.

## Acceptance criteria

Every test of the three parts is built. No `(unbuilt)` mark is left.

### Part A

- Rule 1: `link_stream.rs::an_old_host_keeps_the_health_checks_and_the_full_reads`,
  `::a_stream_that_opens_again_in_the_same_ready_agrees_once`
  and `::an_old_host_send_ends_at_its_answer_with_no_read`.
- Rules 2 to 5: `link_stream.rs::a_link_stream_sends_only_the_frames_of_its_source`
  proves the kinds that pass and the kinds that do not, a task of another source,
  and a legacy task on every link stream.
- Rule 6: `link_stream.rs::a_session_frame_is_followed_by_its_task_and_no_read`
  and `::a_break_between_a_session_frame_and_its_task_frame_resumes_with_the_task`.
- Rules 7 and 8: `link_stream.rs::a_reconnect_replays_the_missed_frames_from_the_cursor`,
  `::a_cursor_of_another_boot_or_out_of_the_ring_is_not_resumed`,
  `::a_change_during_the_replay_is_sent_once_and_in_order`,
  `::a_burst_past_the_bus_capacity_keeps_the_ring`,
  `::a_frame_before_a_held_send_answer_is_kept`,
  `::a_held_frame_holds_the_cursor_and_its_task_stale_until_the_replay`,
  `::a_held_send_stays_stale_across_a_stream_that_did_not_resume`,
  `::an_evicted_wait_does_not_make_a_recovered_send_stale`,
  `::a_deleted_task_releases_its_hold`,
  `::a_wait_changed_as_the_answer_was_made_is_replayed`,
  `::a_frame_held_during_the_batched_read_holds_the_cursor`,
  `::a_frame_during_the_look_for_what_the_host_made_is_held`
  and `::a_refused_send_with_an_active_goal_holds_nothing_back`. The ring:
  `link::tests::a_cursor_resumes_only_in_its_boot_and_inside_the_ring`, in
  `crates/ariadne-daemon/src/link.rs`.
- Rule 7, a new worker: `link_stream.rs::a_new_worker_of_the_same_host_resumes_from_the_cursor`.
- Rule 9: `link_stream.rs::a_replay_never_sends_a_post_again`.
- Rule 10: `link_stream.rs::a_reconnect_that_is_not_resumed_reads_the_open_tasks_in_one_request`,
  `::a_change_during_the_batched_read_is_applied_after_it`,
  `::the_batched_read_takes_at_most_500_ids`,
  `::an_older_snapshot_of_a_legacy_task_writes_nothing`,
  `::concurrent_writes_of_a_legacy_task_keep_the_newest_snapshot`
  and `::an_answer_and_its_mapping_commit_together`.
  The route in OpenAPI: `link_stream.rs::openapi_carries_the_batched_read`.
- Rule 11: `link_stream.rs::host_unreachable_clears_after_the_replay_or_the_batched_read`
  and `::a_heartbeat_moves_the_cursor_of_a_quiet_source`.
  The cursor: `link_stream.rs::a_drop_before_the_replay_is_done_keeps_the_cursor`,
  `::a_drop_before_the_batched_read_is_done_keeps_the_cursor`,
  `::the_opening_heartbeat_does_not_move_the_cursor`
  and `::the_cursor_never_moves_back_after_kept_frames`.
- Rules 12 and 13: `link_stream.rs::the_load_of_a_host_comes_from_its_stream_with_no_health_check`.
- Rule 14: `link_stream.rs::a_silent_link_stream_makes_the_host_down`,
  `::the_health_checks_start_again_when_the_link_stream_closes`
  and `::a_request_longer_than_the_silence_bound_keeps_the_host_ready`.
- Rules 15 and 16: `link_stream.rs::a_local_task_change_reaches_only_its_host_with_no_list`
  and `::a_merged_dependency_reaches_the_host_of_the_task_that_waits`.
- Rules 17 and 19: `link_stream.rs::a_routed_event_sends_only_a_due_action`,
  `::a_mirror_write_sends_nothing_back_to_its_host`,
  `::a_cancel_during_a_send_reaches_the_task_the_host_made`,
  `::a_cancel_after_a_lost_send_answer_reaches_the_task_the_host_made`,
  `::a_local_cancel_after_the_record_reaches_the_host`,
  `::a_cancel_of_a_task_the_host_lost_is_sent_once`
  and `::a_cancelled_task_is_fresh_after_its_send_recovers`.
- Rule 18: `link_stream.rs::a_legacy_linked_goal_ends_by_its_recorded_id`
  and `::a_lost_send_of_an_ended_goal_is_recorded_and_its_goal_ended`.
- Rule 20: `link_stream.rs::a_conflict_reads_that_one_task_again`,
  `::an_action_conflict_reads_that_one_task_again`
  and `::a_lost_goal_end_is_confirmed_by_the_goal_id`.
- Rule 21: `link_stream.rs::each_open_of_the_stream_makes_one_pass_over_the_host`
  and `link_stream.rs::a_reservation_without_a_goal_is_tried_again`.
- Rule 22: `link_stream.rs::part_a_works_on_a_host_without_the_digest_and_the_fleet_routes`.

### Part B

- Rules 23 and 40: `host_sync.rs::a_host_without_the_digest_gets_the_full_push`,
  `::an_unknown_digest_format_falls_back_to_the_full_push`, `::a_previous_digest_format_falls_back_to_the_full_push` and
  `::the_full_push_sends_the_settings_in_the_stated_order`.
- Rule 24: `host_sync.rs::calls_to_a_host_reuse_one_connection`. Every other
  test of the file runs part B on a host with no link stream and no fleet
  route.
- Rule 25: `ariadne-client/src/lib.rs::tests::a_gzip_answer_is_decoded`.
- Rule 26: `host_sync.rs::a_large_json_answer_is_gzip_and_a_stream_is_not`.
- Rule 27: `hosts::tests::a_forward_does_not_set_compression`, in
  `crates/ariadne-daemon/src/hosts.rs`.
- Rule 28: `host_sync.rs::an_updated_repository_pushes_only_itself`.
- Rule 29: `host_sync.rs::a_created_repository_pairs_once_and_recounts_the_missing`,
  `::a_created_repository_that_the_host_clones_reads_the_list_once`
  and `::a_changed_base_branch_pairs_again_before_its_push`.
- Rule 30: `hosts::scan::tests::a_pass_reads_a_file_only_where_its_stamp_moved`
  and `::a_touch_is_no_change_but_a_new_file_and_a_mode_are`. One scan runs
  for each daemon: `host_sync.rs::one_scan_for_each_daemon_not_for_each_host`.
- Rule 31: `host_sync.rs::a_changed_config_file_queues_the_configuration_push`,
  `::an_agent_flag_write_queues_the_configuration_push` and
  `::supporting_files_reach_the_worker_and_later_changes_replace_them`.
- Rules 32 and 33: `host_sync.rs::the_digest_covers_each_synced_item_and_answers_304_unchanged`
  and `::openapi_carries_the_digest_route`.
- Rule 33, `config`: `host_sync.rs::a_worker_command_or_worker_only_flag_list_causes_no_push_again`,
  `::a_host_edit_of_a_managed_flag_is_repaired_with_a_put`,
  `sync_digest::tests::config_digest_changes_when_only_an_agent_icon_changes`
  and `portable_config.rs::changing_only_a_managed_agent_icon_changes_the_sync_digest`.
- Rule 33, `decision_model`: `host_sync.rs::the_default_reaches_the_host_and_the_digest_repairs_its_drift`.
- Rule 33, `ai_gateway`: `host_sync.rs::a_gateway_key_changed_on_the_host_is_repaired_from_the_digest`.
- Rule 33, `coding_models`: `host_sync.rs::the_coding_models_reach_the_host_and_the_digest_repairs_their_drift`
  and `::the_digest_covers_each_synced_item_and_answers_304_unchanged`.
- Rule 34, a host with no coding models: `host_sync.rs::a_host_that_lacks_the_coding_models_route_takes_the_other_settings`.
- Rule 34, legacy decision model support: `host_sync.rs::a_host_with_a_digest_that_predates_the_default_reaches_in_sync`.
- Rules 34 to 36: `host_sync.rs::a_ready_host_gets_only_the_items_whose_digest_differs`
  and `::a_host_only_item_is_not_touched`.
  The workflow fixture waits for setup events to reach the bus before host startup.
  This separates initial digest selection from later event pushes under 037 rule 24.
- Rule 37: `host_sync.rs::a_change_made_on_the_host_is_pushed_again_within_the_interval`,
  `::a_repair_after_a_differing_digest_is_read_again_and_holds`,
  `::a_repair_that_does_not_hold_waits_for_the_timed_read`,
  `::a_push_is_checked_while_a_restart_waits`,
  `::a_push_is_checked_while_another_push_has_failed`,
  `::a_configuration_push_that_leaves_a_restart_waiting_is_checked`,
  `::a_failed_repository_push_waits_for_its_retry` and
  `::a_refused_repository_holds_back_no_repair_of_another`.
- Rule 38: `host_sync.rs::matching_digests_are_in_sync`.
- Rule 33, a default built-in skill digests as default, so a non-default host copy is repaired:
  `host_sync.rs::a_default_built_in_skill_resets_the_host_document`.
- Rule 39: `portable_config.rs` and `host_sync.rs` keep the tests of
  `pending_restart`: the read of `GET /v1/config/sync` with each digest
  read is in `Pusher::drift_pushes`.
- 037 rule 25 for a retry of part B: `host_sync.rs::a_repository_retry_that_cannot_read_the_store_stays_failed`.
- Rule 41: `host_sync.rs::a_queued_skill_deletion_reaches_the_host_after_recovery`,
  `::a_workflow_made_again_supersedes_its_queued_deletion`,
  `::a_deletion_retry_after_the_item_is_made_again_writes_the_item`
  and `::a_change_made_on_the_host_is_pushed_again_within_the_interval`
  (a workflow deleted on the host is pushed again).

### Part C

- Rule 42: `fleet_state.rs::an_old_host_gets_no_fleet_push`.
- Rule 43: `fleet_state.rs::a_ready_host_gets_the_fleet_state_of_its_source`
  proves the hosts, the goals and the tasks with the host of each, and
  rule 57 with them, and
  `::a_restarted_source_with_an_earlier_clock_sends_a_higher_revision`.
- Rule 44: `fleet_state.rs::the_fleet_state_carries_no_raw_stats_paths_or_session_content`
  and `hosts::fleet::tests::a_held_reason_names_the_metrics_and_no_value`.
- Rule 45: `fleet_state.rs::an_ended_goal_leaves_the_fleet_state_with_its_tasks`
  `::a_removed_task_leaves_the_fleet_state`
  and `::a_reserved_task_of_no_goal_is_pushed_while_its_worker_has_not_answered`.
- Rule 46: `fleet_state.rs::the_fleet_state_keeps_the_latest_goals_and_tasks_and_cuts_titles`
  `::an_edit_of_an_excluded_goal_does_not_move_it_into_the_state`
  `::an_edit_of_an_excluded_mirrored_task_does_not_move_it_into_the_state`
  and `::a_dependency_failure_of_an_excluded_mirrored_task_moves_it_into_the_state`.
- Rules 47 and 48: `fleet_state.rs::a_fleet_change_is_pushed_once_for_each_settle`
  `::a_slow_push_does_not_mark_a_newer_revision_as_sent`,
  `::a_host_that_returns_to_ready_gets_a_push_for_that_ready`,
  `::a_lag_with_no_ready_or_content_change_sends_no_push`,
  `::a_host_that_stays_unsupported_through_a_lag_is_not_asked_again`,
  `::a_reconnect_that_the_pusher_missed_in_a_lag_gets_a_push`,
  `::an_edit_of_a_field_outside_the_state_does_not_reorder_or_push`,
  and `::a_change_outside_the_fleet_state_sends_no_push`.
- Rule 49: `fleet_state.rs::a_failed_fleet_push_retries_with_the_newest_content`.
- Rule 50: `fleet_state.rs::the_fleet_push_works_on_a_host_without_a_link_stream_or_a_digest`.
- Rule 51: `fleet_state.rs::an_older_revision_changes_nothing`.
- Rule 52: `fleet_state.rs::a_restarted_host_keeps_its_fleet_state`.
- Rules 53 and 54: `fleet_state.rs::the_fleet_route_is_read_only_for_agents`
  and `::openapi_carries_the_fleet_routes`.
- Rule 55: `fleet_state.rs::a_changed_fleet_state_publishes_fleet_updated`.
- Rule 56: the test of rule 50.
- Rule 57: the first test of rule 43.

- Worker dispatch observation excludes independent settings digest reads while retaining actions and task reads.
  (`link_stream.rs::worker_request_observation_excludes_digest_but_keeps_actions_and_reads`).

## Known gap

This spec is current. All three parts are built.

The ring of rule 8 is memory. A host restart loses it, and the next
reconnect takes the batched read of rule 10.

A deletion at the source that the host never received, for example across a
restart of the source, is not repaired. The item then looks host-only to the
digest (rule 41).

## Sources

`crates/ariadne-daemon/src/far.rs` (the follower, `refresh`, `on_frame`,
`dispatch_all`, `close_goals`, `source_references`),
`crates/ariadne-daemon/src/hosts.rs` (the forward, `until_silent`,
`start_load`, `client_for`), `crates/ariadne-daemon/src/hosts/sync.rs` (the
pushes, `scan`, `repositories`, `config`), `crates/ariadne-daemon/src/portable.rs`
(`apply`: the host keeps its commands and agents),
`crates/ariadne-daemon/src/http/stream.rs`,
`crates/ariadne-daemon/src/http/sse.rs`, `crates/ariadne-daemon/src/bus.rs`,
`crates/ariadne-client/src/lib.rs`, `crates/ariadne-daemon/src/http/tasks.rs`
(`far_client`), `crates/ariadne-daemon/src/http/query/fan.rs`,
`crates/ariadne-daemon/src/http/goals.rs` (`409` on an ended goal),
`crates/ariadne-store/src/source_tasks.rs`, `crates/ariadne-daemon/src/timeouts.rs`.
Measurements: a 120-second capture of this daemon's event stream, gzip and
deflate of its answers, and a read-only count of `task_transitions` in its
store.
External: the WHATWG HTML standard, server-sent events (the `id` field and
`Last-Event-ID`); RFC 4254 sections 5.1 and 7.2 (a channel for each forwarded
connection); the OpenSSH `ssh_config` manual, `Compression`; tower-http 0.7
`DefaultPredicate` (no compression of `text/event-stream`); RFC 9113 section
5; RFC 7692; the Kubernetes API concepts, efficient detection of changes.
