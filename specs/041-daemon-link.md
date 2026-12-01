---
id: 041
status: draft
updated: 2026-12-01
areas: [api, client, daemon, store]
commits: []
tests:
  - crates/ariadne-daemon/tests/it/link_stream.rs
  - crates/ariadne-daemon/tests/it/host_sync.rs
  - crates/ariadne-daemon/tests/it/fleet_state.rs
  - crates/ariadne-client/src/lib.rs
---

# Daemon link

How the local daemon and each host daemon talk: one filtered, resumable
event stream from each host, targeted requests to each host, pushes of only
the changed setting, a digest that finds drift, and a read-only fleet state on
each host.

## Scope

In: the link between the local daemon (the **source**) and each configured
host daemon (the **host**). The spec has three parts. No part uses code of
another part, and each part is built by its own task:

- Part A, stream and dispatch (rules 1 to 21).
- Part B, pushes and drift repair (rules 22 to 38).
- Part C, fleet state (rules 39 to 51).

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

This spec replaces these rules where both daemons list the capability of the
part (rules 1, 22 and 39). The text of 037 and 012 stays as it is. A host
without the capability keeps the replaced rule.

| Replaced rule | Replaced by | What changes |
| --- | --- | --- |
| 037 rule 30, for a `ready` host with an open link stream | rules 12 to 14 | No health check while the link stream is open. Silence of the stream makes the host `down`. |
| 037 rule 116, the sentence on the stats of another host | rule 12 | The stats and pressure come from the link stream, not from the last health answer. |
| 037 rule 98, the stream that is followed | rules 2 to 6 | The source follows a filtered link stream. |
| 037 rule 100, the read of each far task on the next `ready` | rules 7 to 11 | A replay, else one batched read. |
| 037 rule 107, the sentence "Reconnection reads the worker before clearing `host_unreachable`" | rules 7 to 11 | The replay or the batched read is the read of the worker. |
| 037 rule 23, the full push on each `ready` | rules 33 and 34 | Only the items whose digests differ are pushed. |
| 037 rule 24, "any repository event with rule 26" | rules 27 and 28 | Only the changed repository is pushed. |
| 037 rule 43, the sentence "The daemon checks supporting files at each `host_check`" | rules 29 and 30 | One check for each daemon, not for each host, from file stamps. |
| 037 rule 69, the sentence "Host checks detect source configuration … changes" | rules 29 and 30 | The same check for each daemon, from the stamp of `config.toml`. |
| 012 rule 5, the reconnect after a `resync` | rules 7 to 9 | A link stream resumes from its cursor. Other streams keep rule 5. |

## Behavior

### Part A: stream and dispatch

#### Agreement

1. `GET /v1/remote-tasks/protocol` lists `link-stream-v1` in
   `capabilities` on a host that has part A. The source reads the route once
   for each `ready`. A host that answers `404`, or that does not list the
   capability, gets the stream, the health checks and the dispatch of spec
   037 as they were.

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
6. After each `session_created` or `session_updated` frame of a source task,
   the host sends a `task_updated` frame of that task as the host reads it
   then, with a null `transition`. The source writes the task from the
   frame. It sends no `GET /v1/tasks/{id}` for a frame.

#### Cursor and resume

7. Each frame of a link stream except `heartbeat`, `resync`, `source_post`
   and `link` has the `id` `<boot>-<seq>`. `boot` is a ULID that the host
   makes when it starts. `seq` is a number that grows by one with each bus
   event of the host. The source keeps the last `id` it applied for each
   host, in memory, as its cursor.
8. The host keeps the last 2048 bus events in a ring, without
   `agent_event`. Reason: 2048 is twice the bus capacity of 1024 (012), so a
   stream that lags off the bus can still resume. At the rate measured on
   one busy daemon (1.45 frames each second), the ring holds about 23
   minutes, far over the 60-second cap of the forward backoff (037 rule 12).
   After the `heartbeat`, the host sends:
   - when `after` names its current `boot` and the ring holds every event
     after it: each such event that rule 3 passes, in order, then `link`
     with `{"resumed": true}`;
   - else: `link` with `{"resumed": false}`.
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
11. The source clears `host_unreachable` on the far tasks of the host after
    the replay of rule 8 or the read of rule 10, in the same `ready`. An
    answer of an earlier `ready` writes nothing (037 rules 99 and 100).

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
20. An action that answers `409` reads that one task again
    (`GET /v1/tasks/{id}`), as today (037 rule 109).
21. On each open of the link stream, the worker makes one pass over every far
    task and source reference of the host, with rules 16 to 20. A request
    that is not answered is tried again after `far_retry`, for its own task
    alone.

### Part B: pushes and drift repair

#### Agreement

22. `GET /v1/remote-tasks/protocol` lists `sync-digest-v1` on a host that has
    rules 31 to 36. The pusher reads the route once for each `ready`. A host
    without it gets the full push of 037 rule 23. Rules 23 to 30 need no
    capability: they change only what the source sends.

#### Connection and compression

23. The source keeps one HTTP client for each `ready` host endpoint. Every
    call of the source to the host goes through it: the routes that act on
    far tasks, sessions and posts, the query routes (037 rule 17), the model
    route (037 rule 91) and the pusher. The client keeps its connections
    open, so a call opens no new SSH channel. A changed endpoint replaces the
    client. The follower of part A keeps its own client.
24. The client sends `Accept-Encoding: gzip` and decodes a `gzip` answer.
25. The daemon answers with `Content-Encoding: gzip` when the request accepts
    it, the body is JSON, and the body is 1 KiB or more. Reason: below 1 KiB
    the gain is small. The measured health answer goes from 441 B to 288 B.
    Event streams are not compressed.
26. The SSH forward does not set `Compression`. Reason: the OpenSSH manual
    advises against compression on a connection that carries trusted and
    untrusted traffic, and the forward also carries the desktop app and
    agent text. Request bodies are not compressed: a push sends one changed
    item, and the large bodies are answers.

#### Changed items

27. A `repository_updated` event pushes that one repository: one
    `PUT /v1/repositories/{id}` to the host repository that it is paired
    with (037 rule 26), from the pairs of the last read. Where the pairs are
    not known yet, the pusher reads `GET /v1/repositories` of the host one
    time first.
28. A `repository_created` or `repository_deleted` event reads
    `GET /v1/repositories` of the host one time. It pushes the created
    repository alone, where it has a pair, and it counts
    `missing_repositories` and `skipped_permissions` again (037 rules 22 and
    27).
29. One scan runs for each daemon at each `host_check`, not one for each
    host. It reads the stamp of each file of each skill directory and of
    `config.toml`: the size, the modification time, the inode and the mode.
    It reads the content of a file only where its stamp changed.
30. A skill whose files changed is queued on the pusher of each `ready` host.
    A changed `config.toml` queues the configuration push (037 rule 64) on
    each `ready` host. A scan that finds no change queues nothing and reads
    no content.

#### Digest and drift repair

31. `GET /v1/sync/digest` on the host answers `SyncDigestDto`: `format` (1),
    `digest`, and `items`, a map from an item key to a digest. The answer has
    `ETag` set to `digest`. A request with `If-None-Match` equal to `digest`
    gets `304` with no body. The OpenAPI document carries the route.
32. The item keys and what each digest covers:
    - `skill:<name>`: the document and each supporting file (path, bytes,
      executable bit), as a skill push sends them (037 rule 43);
    - `workflow:<name>`: the document;
    - `repository:<host repository id>`: `default_workflow`, `description`,
      `permission_mode`, `base_branch` and `forge.enabled` (037 rule 26);
    - `learned:<host repository id>:<tool name>:<level>:<key>`: the fields
      that `POST /v1/permissions/learned` writes (037 rule 27);
    - `ai`: `enabled`, the thresholds or `default_thresholds`, and `flavour`
      (037 rule 28);
    - `config`: the portable configuration that the host accepted (037 rule
      64).
    A digest is the lowercase hex SHA-256 of the canonical JSON of those
    fields: object keys sorted, no white space. `digest` is the SHA-256 of
    the keys and digests in key order.
33. The source computes the same map for each item it pushes, with the host
    ids of its pairs. An item whose key is absent on the host, or whose
    digest differs, is pushed again with the source's value. A key that only
    the host has is not touched (037 rule 23).
34. On each `ready`, the pusher reads the digest before it pushes, and
    pushes only the items that rule 33 finds. Queued deletions still run
    (037 rule 25).
35. The pusher reads the digest again when its queue is empty after a push,
    and each `sync_digest_interval` (60 seconds) while the host is `ready`,
    with `If-None-Match`. Reason: a change made by hand on the host lives 60
    seconds at most, for one small request each minute.
36. The host is `in_sync` when rule 33 finds no item to push and no push has
    failed. A push that rule 33 starts fails and retries as in 037 rule 25.
37. A digest `format` that the source does not know falls back to the full
    push of 037 rule 23.
38. A deletion is not found by a digest: a key only the host has stays.
    Deletions keep the queue of 037 rule 25.

### Part C: fleet state

#### Agreement

39. `GET /v1/remote-tasks/protocol` lists `fleet-state-v1` on a host that
    has part C. The source pushes the fleet state only to such a host.

#### Content

40. `FleetStateDto` is:
    - `source`: the source's `daemon_id` and `version`;
    - `revision`: a number that grows with each change at the source. It
      starts at the Unix time in milliseconds when the source starts, so a
      restarted source never sends a lower one;
    - `you`: the name that the source gives the receiving host;
    - `hosts`: one entry for each host of `GET /v1/hosts` of the source, in
      that order. An entry has `name`, `kind`, `status`, `color`, `held`,
      `held_reason`, `pressure` (the worst level, or null) and `sync_state`.
      The source's own entry has the name `local`, as the source names it;
    - `goals`: one entry for each goal of rule 42. An entry has `id`,
      `title` and `status`;
    - `tasks`: one entry for each task of rule 42. An entry has `id`,
      `goal_id` (null for a task with no goal), `title`, `status` and
      `host`, the host that runs the task as the source names it (`local`
      for the source);
    - `truncated`: true where rule 43 left out a goal or a task.
41. The fleet state has no other field. It has no raw stats, no
    description, no reason, no branch, no request URL, no path, no
    repository, no session, no transcript and no setting. Reason: stats
    change at each sample, so a push of them would send each host's load to
    every host each 5 seconds. The other fields can carry secrets, local
    paths or session content.
42. The goals are the goals of the source whose status is `planning` or
    `active`. The tasks are each task of those goals, and each task with no
    goal whose status is not final. A `completed` or `cancelled` goal leaves
    the fleet state, with its tasks.
43. The fleet state has 100 goals and 500 tasks at most: the goals and the
    tasks that changed last. A title is cut at 120 characters. Reason: an
    entry is about 200 B, against 4.4 KB for a whole task (measured), so a
    push stays near 100 KB at most.

#### Push

44. The source sends `PUT /v1/fleet` with the whole `FleetStateDto` to each
    `ready` host on its `ready`, and after each change of the content of
    rules 40 to 43. A change of a field that the fleet state does not hold
    sends no push.
45. The source sends at most one push to a host each `fleet_settle` (1
    second), with the newest content. Reason: a restart of the source moves
    every host at once, and one push then carries all of the moves.
46. A push that fails is tried again after `host_sync_retry`, doubled after
    each failure up to 60 seconds, as in 037 rule 25. A newer content
    replaces the failed one. A failed fleet push holds back no other push and
    does not change `sync.state`.

#### On the host

47. The host keeps one fleet state for each source daemon ID: the one with
    the highest `revision`. A push with a lower or equal `revision` changes
    nothing and answers `200` with the state the host keeps.
48. The host writes the fleet states to `fleet.json` under its home, so a
    restarted host keeps them.
49. `GET /v1/fleet` answers `{"states": [FleetStateDto]}`, sorted by source
    daemon ID. It answers an empty list where no source has pushed. The
    OpenAPI document carries `GET` and `PUT /v1/fleet`.
50. The host never changes a fleet state. `PUT /v1/fleet` refuses a request
    with a session header with `403`, so no agent writes it. No other route
    writes it.
51. A changed fleet state publishes `fleet_updated` with the
    `FleetStateDto`. It has no goal or task scope. The link stream does not
    send it (rule 5).

## Acceptance criteria

Every test named here is unbuilt, and is marked `(unbuilt)` (specs/AGENTS.md).
The build task of each part writes the tests of its part, and removes the
marks of its part.

### Part A

- Rule 1: `link_stream.rs::an_old_host_keeps_the_health_checks_and_the_full_reads` (unbuilt).
- Rules 2 to 5: `link_stream.rs::a_link_stream_sends_only_the_frames_of_its_source` (unbuilt)
  proves the kinds that pass and the kinds that do not, a task of another source,
  and a legacy task on every link stream.
- Rule 6: `link_stream.rs::a_session_frame_is_followed_by_its_task_and_no_read` (unbuilt).
- Rules 7 and 8: `link_stream.rs::a_reconnect_replays_the_missed_frames_from_the_cursor` (unbuilt)
  and `::a_cursor_of_another_boot_or_out_of_the_ring_is_not_resumed` (unbuilt).
- Rule 9: `link_stream.rs::a_replay_never_sends_a_post_again` (unbuilt).
- Rule 10: `link_stream.rs::a_reconnect_that_is_not_resumed_reads_the_open_tasks_in_one_request` (unbuilt)
  and `::the_batched_read_takes_at_most_500_ids` (unbuilt).
  The route in OpenAPI: `link_stream.rs::openapi_carries_the_batched_read` (unbuilt).
- Rule 11: `link_stream.rs::host_unreachable_clears_after_the_replay_or_the_batched_read` (unbuilt).
- Rules 12 and 13: `link_stream.rs::the_load_of_a_host_comes_from_its_stream_with_no_health_check` (unbuilt).
- Rule 14: `link_stream.rs::a_silent_link_stream_makes_the_host_down` (unbuilt)
  and `::the_health_checks_start_again_when_the_link_stream_closes` (unbuilt).
- Rules 15 and 16: `link_stream.rs::a_local_task_change_reaches_only_its_host_with_no_list` (unbuilt)
  and `::a_merged_dependency_reaches_the_host_of_the_task_that_waits` (unbuilt).
- Rules 17 to 19: `link_stream.rs::a_routed_event_sends_only_a_due_action` (unbuilt)
  and `::a_mirror_write_sends_nothing_back_to_its_host` (unbuilt).
- Rule 18: `link_stream.rs::a_legacy_linked_goal_ends_by_its_recorded_id` (unbuilt).
- Rule 20: `link_stream.rs::a_conflict_reads_that_one_task_again` (unbuilt).
- Rule 21: `link_stream.rs::each_open_of_the_stream_makes_one_pass_over_the_host` (unbuilt).

### Part B

- Rule 22: `host_sync.rs::a_host_without_the_digest_gets_the_full_push` (unbuilt).
- Rule 23: `host_sync.rs::calls_to_a_host_reuse_one_connection` (unbuilt).
- Rules 24 and 25: `ariadne-client/src/lib.rs::tests::a_gzip_answer_is_decoded` (unbuilt)
  and `host_sync.rs::a_large_json_answer_is_gzip_and_a_stream_is_not` (unbuilt).
- Rule 26: `hosts::tests::a_forward_does_not_set_compression` (unbuilt), in
  `crates/ariadne-daemon/src/hosts.rs`.
- Rule 27: `host_sync.rs::an_updated_repository_pushes_only_itself` (unbuilt).
- Rule 28: `host_sync.rs::a_created_repository_pairs_once_and_recounts_the_missing` (unbuilt).
- Rules 29 and 30: `host_sync.rs::one_scan_for_each_daemon_reads_only_changed_files` (unbuilt)
  and `::a_changed_config_file_queues_the_configuration_push` (unbuilt).
- Rules 31 and 32: `host_sync.rs::the_digest_covers_each_synced_item_and_answers_304_unchanged` (unbuilt)
  and `::openapi_carries_the_digest_route` (unbuilt).
- Rules 33 and 34: `host_sync.rs::a_ready_host_gets_only_the_items_whose_digest_differs` (unbuilt)
  and `::a_host_only_item_is_not_touched` (unbuilt).
- Rule 35: `host_sync.rs::a_change_made_on_the_host_is_pushed_again_within_the_interval` (unbuilt).
- Rule 36: `host_sync.rs::matching_digests_are_in_sync` (unbuilt).
- Rule 37: `host_sync.rs::an_unknown_digest_format_falls_back_to_the_full_push` (unbuilt).
- Rule 38: `host_sync.rs::a_deletion_waiting_over_a_reconnect_still_runs` (unbuilt).

### Part C

- Rules 39 and 40: `fleet_state.rs::a_ready_host_gets_the_fleet_state_of_its_source` (unbuilt)
  proves the hosts, the goals and the tasks with the host of each,
  and `::an_old_host_gets_no_fleet_push` (unbuilt).
- Rule 41: `fleet_state.rs::the_fleet_state_carries_no_raw_stats_paths_or_session_content` (unbuilt).
- Rule 42: `fleet_state.rs::an_ended_goal_leaves_the_fleet_state_with_its_tasks` (unbuilt).
- Rule 43: `fleet_state.rs::the_fleet_state_keeps_the_latest_goals_and_tasks_and_cuts_titles` (unbuilt).
- Rules 44 and 45: `fleet_state.rs::a_fleet_change_is_pushed_once_for_each_settle` (unbuilt)
  and `::a_change_outside_the_fleet_state_sends_no_push` (unbuilt).
- Rule 46: `fleet_state.rs::a_failed_fleet_push_retries_with_the_newest_content` (unbuilt).
- Rule 47: `fleet_state.rs::an_older_revision_changes_nothing` (unbuilt).
- Rule 48: `fleet_state.rs::a_restarted_host_keeps_its_fleet_state` (unbuilt).
- Rules 49 and 50: `fleet_state.rs::the_fleet_route_is_read_only_for_agents` (unbuilt)
  and `::openapi_carries_the_fleet_routes` (unbuilt).
- Rule 51: `fleet_state.rs::a_changed_fleet_state_publishes_fleet_updated` (unbuilt).

## Known gap

This spec is a draft. No rule is built yet. The last of the three build
tasks to land sets `status: current`.

The ring of rule 8 is memory. A host restart loses it, and the next
reconnect takes the batched read of rule 10.

A deletion made by hand on the host is not repaired: a digest cannot tell it
from a host-only item (rule 38).

## Sources

`crates/ariadne-daemon/src/far.rs` (the follower, `refresh`, `on_frame`,
`dispatch_all`, `close_goals`, `source_references`),
`crates/ariadne-daemon/src/hosts.rs` (the forward, `until_silent`,
`start_load`, `client_for`), `crates/ariadne-daemon/src/hosts/sync.rs` (the
pushes, `scan`, `repositories`), `crates/ariadne-daemon/src/http/stream.rs`,
`crates/ariadne-daemon/src/http/sse.rs`, `crates/ariadne-daemon/src/bus.rs`,
`crates/ariadne-client/src/lib.rs`, `crates/ariadne-daemon/src/http/tasks.rs`
(`far_client`), `crates/ariadne-daemon/src/http/query/fan.rs`,
`crates/ariadne-store/src/source_tasks.rs`, `crates/ariadne-daemon/src/timeouts.rs`.
External: the WHATWG HTML standard, server-sent events (the `id` field and
`Last-Event-ID`); RFC 4254 sections 5.1 and 7.2 (a channel for each forwarded
connection); the OpenSSH `ssh_config` manual, `Compression`; tower-http 0.7
`DefaultPredicate` (no compression of `text/event-stream`); RFC 9113 section
5; RFC 7692; the Kubernetes API concepts, efficient detection of changes.
