---
id: 037
status: current
updated: 2026-12-30
areas: [api, daemon, client, cli, store, docs, ui]
commits: []
tests:
  - crates/ariadne-daemon/tests/it/fleet_state.rs
  - crates/ariadne-daemon/tests/it/titles.rs
  - crates/ariadne-daemon/tests/it/task_moves.rs
  - crates/ariadne-daemon/src/http/placement.rs
  - crates/ariadne-daemon/tests/it/placement.rs
  - crates/ariadne-cli/tests/update.rs
  - crates/ariadne-daemon/tests/it/far_tasks/source_references.rs
  - crates/ariadne-daemon/tests/it/remote_tasks.rs
  - crates/ariadne-store/tests/store.rs
  - ui/scripts/host-events.test.mjs
  - crates/ariadne-client/src/endpoint.rs
  - crates/ariadne-daemon/tests/it/hosts.rs
  - crates/ariadne-daemon/tests/it/agent_set_sync.rs
  - crates/ariadne-daemon/src/hosts/clone.rs
  - crates/ariadne-daemon/tests/it/ssh_forward.rs
  - crates/ariadne-daemon/tests/it/portable_config.rs
  - crates/ariadne-daemon/tests/it/acp_console.rs
  - crates/ariadne-daemon/tests/it/host_sync.rs
  - crates/ariadne-daemon/tests/it/tunnel.rs
  - crates/ariadne-daemon/tests/it/host_health.rs
  - crates/ariadne-daemon/tests/it/host_load.rs
  - crates/ariadne-daemon/tests/it/agent_starts.rs
  - crates/ariadne-daemon/tests/it/pull_request_babysit.rs
  - crates/ariadne-daemon/src/host_load.rs
  - crates/ariadne-cli/src/commands/mcp/tools.rs
  - crates/ariadne-daemon/tests/it/host_reconnect.rs
  - crates/ariadne-daemon/tests/it/learned_permissions.rs
  - crates/ariadne-daemon/tests/it/host_queries.rs
  - crates/ariadne-daemon/src/http/query/promql.rs
  - crates/ariadne-daemon/tests/it/far_tasks.rs
  - crates/ariadne-cli/tests/hosts.rs
  - crates/ariadne-cli/src/commands/events.rs
  - crates/ariadne-cli/src/commands/query.rs
  - crates/ariadne-daemon/src/hosts.rs
  - crates/ariadne-daemon/src/hosts/sync.rs
  - ui/src/features/hosts/host-setups.test.tsx
  - ui/src/features/hosts/add-machine.test.tsx
  - ui/src/features/hosts/setup-progress.test.tsx
---

# Hosts

## Scope

In: database host connections, their validation, the
`GET /v1/hosts` route, the `POST /v1/hosts/{name}/reconnect` route, the
`POST /v1/hosts/{name}/sync` route,
`HostDto`, the `host_updated` event, `ssh_bin`, the
SSH forward the daemon keeps for each `ssh://` host, the push of the local
catalogs and settings to each host, and the query routes under
`/v1/hosts/{host}`, the placement of a task that names no host, and the move of a task
with no running agent to another host. Out: a Rust SSH library, a move of a
task whose agent runs, the agent conversation of a moved task, a reverse forward from the far
daemon, a reconnect of every host in one request, and any write from a host back to this
daemon. CLI selection follows spec 014 (rules 43 to 50). The transports and the
event stream are spec 012's. The desktop app's reading of the hosts — the host
picker, the Hosts screen and one stream per host — is spec
015's (rules 51 to 60).

## Behavior

1. The settings daemon database stores each named host's `name`, `endpoint`,
   optional `remote`, `color` and `icon`. It stores the colour and icon for `local` too.
   An additive migration preserves existing data. Stored hosts start when the daemon starts.
   Startup and `ariadned --check-config` refuse any `[hosts]` table with the same error.
   The error tells users to add each host again on the Hosts screen or with `ariadne host add`.
   The daemon never imports configuration hosts. `ssh_bin` remains in `config.toml`.
2. `endpoint` accepts `ssh://[user@]host[:port]`, `http://host:port`, or an absolute socket path.
   `remote` accepts an absolute socket path or loopback `host:port`, only with an SSH endpoint.
   Schemes must be lowercase. API validation errors name the invalid field.
3. Host names contain only letters, digits, `-`, and `_`, and cannot be empty.
   The names `local` and `all` are reserved. Hosts cannot be renamed.
4. `GET /v1/hosts` returns `HostDto[]`. The first row is `local`; the others
   follow in database insertion order.
   Reconnecting a host preserves its position before and after restart.
   `HostDto` has `name`; `kind` (`local`, `direct`,
   `ssh`); `endpoint` (the address a client on this machine uses: for `local`
   the `tcp_listen` URL when set, else the socket path; for `direct` the
   configured value; for `ssh` null until a forward is up); `status` (`ready`,
   `connecting`, `down`); `error`; `remote`; `sync` (rule 22); nullable `color` and `icon` (rule 56);
   and `stats`, `pressure`, `held` and `held_reason` (rules 112 to 116).
5. An `ssh` host is `down`, with a null `endpoint` and the error
   `ssh forward not started`, until its forward starts. A `direct` host is
   `connecting` until its first health check (rule 30).
6. `host_updated` carries the full `HostDto` after each add or change.
   Runtime changes of status, endpoint, error, sync, stats, pressure, or hold also publish
   `host_updated`.
   Removal publishes `host_deleted` with the full removed `HostDto`.
7. OpenAPI carries the routes, DTOs, colour enum, and both host events.
8. `ariadned --help` lists `ssh_bin` and does not list the retired hosts table.
9. `ssh_bin` names the `ssh` program (default: `ssh` on the daemon's PATH).
   `ariadned --check-config` prints `ssh_bin = <value>`.
10. At startup, for each `ssh` host, the daemon picks a free loopback port and
    runs `<ssh_bin> -N -L 127.0.0.1:<port>:<remote> -o ServerAliveInterval=15
    -o ServerAliveCountMax=3 -o ExitOnForwardFailure=yes -o BatchMode=yes
    [-p <port>] [user@]host`. A socket path forwards to a unix socket; a
    `host:port` forwards to TCP. A host with no `remote` forwards to
    `<far $HOME>/.ariadne/ariadne.sock`. Before each forward starts, one call
    `<ssh_bin> -o BatchMode=yes [-p <port>] [user@]host 'printf %s "$HOME"'`
    gets the far user's `$HOME`. The stored `remote` stays empty and
    `HostDto.remote` stays `null`, so a host saved without a `remote` needs no
    edit. A call that fails, prints an empty or a non-absolute path, or runs
    past `ssh_home` makes the host `down` with the error `the far home lookup
    failed: <reason>`, plus SSH's last stderr line if any. The restart of rule
    12 follows. The call's process ends with the call, also on a reconnect and on
    an idle restart of the daemon, as a forward's does. A
    host with a `remote` makes no such call.
11. The host is `connecting` while the process starts. The daemon probes
    `GET /v1/health` through the port every `ssh_probe_interval`, each probe
    bounded by `ssh_probe`. On the first good answer the host is `ready` and
    its `endpoint` is `http://127.0.0.1:<port>`. When no good answer comes in
    `host_connect`, the daemon kills the process and the host is `down`
    with the error `the far daemon does not answer through the forward:
    <reason>`, followed by `: <line>` when SSH wrote a last stderr line. The
    restart of rule 12 follows.
    Forward cleanup waits until every process in its group is gone, including zombies,
    before publishing `down` or starting a replacement. This includes reconnect requests.
    Each cleanup attempt has a five-second deadline (`Timeouts::ssh_forward_end`).
    A zombie-only group can return `EPERM` on macOS; continue polling without an error until this deadline.
    Group disappearance is polled every ten milliseconds (`ssh_forward_poll`).
    Failure keeps the host `connecting` with an explicit cleanup error and attempt number.
    The daemon retains the old child and group, retries cleanup, and blocks replacement until the group disappears.
12. When the process exits, the host is `down`, `endpoint` is null and `error`
    is the last non-empty stderr line of the process (else its exit status).
    Guard and lifetime-watcher diagnostics never enter the SSH stderr pipe.
    The daemon starts it again after `ssh_retry`, doubled after each exit up
    to 60 seconds and reset by a `ready`; the host goes back to `connecting`.
13. Daemon shutdown ends every ssh child process and every health check
    (rule 30).
14. One forward carries requests, event streams and answers both ways. The
    forward is the user's own `ssh`: their keys, agent and `~/.ssh/config`
    apply.
15. CLI host selection follows spec 014.

### Health

30. The daemon checks `GET /v1/health` of each `ready` host every
    `host_check`, `ssh` and `direct` alike, each check bounded by
    `ssh_probe`. A good answer is a success with `status` `ok`. A `ready`
    host with no good answer for `host_unanswered` is `down`, and `error` is
    `<endpoint> has not answered for <host_unanswered>: <reason>`. An `ssh`
    host then loses its forward: the daemon kills the process, and rule 12
    starts a new one with its backoff. A `direct` host keeps its configured
    `endpoint`.
31. A `direct` host starts `connecting`. The daemon checks it every
    `ssh_probe_interval`. Its first good answer makes it `ready`. With no
    good answer in `host_connect` it is `down`, and `error` is
    `<endpoint> does not answer: <reason>`.
32. The daemon goes on to check a `direct` host that is `down`, every
    `host_check`. Its first good answer makes it `ready` again.
33. A `direct` host with a socket path is checked through that socket.
34. Each change of status publishes one `host_updated` (rule 6). The sync of
    the host stops when it leaves `ready`, and starts again on its next
    `ready` (rule 25).

### Reconnect

35. `POST /v1/hosts/{name}/reconnect` takes no body. It answers `200` with
    the `HostDto` of the host once the host has acted on the reconnect. The
    name `local` answers `400`, and an unknown name answers `404`, both in
    the error envelope.
36. A `down` `ssh` host starts a new forward at once. Its backoff goes back
    to `ssh_retry`, so a forward that then exits waits `ssh_retry` (rule 12).
37. A `connecting` `ssh` host loses its current try: the daemon kills the
    process and starts a new forward at once, with the backoff of rule 36.
38. A `ready` `ssh` host takes one health check at once. A good answer
    changes nothing: the forward and every open stream through it stay up.
39. A `ready` `ssh` host whose check fails is `down`, with the error
    `<endpoint> does not answer: <reason>`. The daemon kills the process
    and starts a new forward at once, with the backoff of rule 36.
40. A `direct` host takes one health check at once, and its status follows
    the answer: a good answer makes it `ready`, and a failed one makes it
    `down` with the error `<endpoint> does not answer: <reason>`.
41. Each change of the host publishes one `host_updated` (rule 6).
42. The OpenAPI document carries the route.

### Queries on a host

16. Every Prometheus and Loki route of spec 034 is also served under
    `/v1/hosts/{host}/<same path>`, with the same methods and parameters.
    `{host}` is a host name or `all`.
17. A host name sends the request, with its method, query string, form body
    and content type, to that host's endpoint (an `http://` URL or a socket
    path) and returns its status, content type and body. `local` is answered
    by this daemon's own query routes. An unknown host answers `404`, and a
    host whose status is not `ready` answers `503`, both in the error
    envelope; the `503` message names the status. A host that cannot be
    reached answers `502`. A path that is not a query route answers `404`,
    and a method it does not take answers `405`.
18. `all` answers `{"status": "success", "data": …}` in the shape of one
    daemon. It evaluates a PromQL query once, on `local`, and runs any other
    request on every ready host at once and merges the answers:
    - `query` and `query_range` first check the query and its parameters on
      `local`, so a bad one is a `400` before a host is read. `local` then
      loads the series the selectors name from itself, and from each ready
      remote host with `POST /v1/telemetry/series-data`. It puts a `host`
      label on each series (an attribute already named `host` becomes
      `exported_host`, with another `exported_` added while that key is
      taken), and evaluates the query over all of them. `host` is
      then a label like any other: an aggregation combines the hosts unless
      it keeps `host`, with a `by` that names it or a `without` that does
      not. A scalar stays a scalar;
    - a `host` matcher picks the hosts a selector reads, and a host that no
      selector takes gets no request. The request to a host leaves out the
      matchers on `host` and on its `exported_` names, and the evaluation
      applies them;
    - `POST /v1/telemetry/series-data` takes
      `{"selectors": string[], "from_ms": i64, "to_ms": i64}` and answers
      `{"series": [{"labels", "points": [[ms, value]], "rollups", "money"}]}`:
      each series that a selector names, with its raw samples and the rollups
      of the hours with none (034, rule 13). `money` marks a counter in USD
      (034, rule 11). A counter with quarter rows (033, rule 4b) also has
      `quartered`: the rows `xincrease` reads in place of `rollups`, each
      quarter with its `width` in ms. A rollup with no `width` is an hour. A
      daemon with no quarter rows sends no `quartered`, so `xincrease` reads
      its hours (034, rule 11a). A value is a JSON number that reads back as the same
      `f64`; an infinity or `NaN` is the string `"+Inf"`, `"-Inf"` or
      `"NaN"`. A bad selector answers `400`, and so does a selector with a
      bound before the year 0 or after the year 9999. The OpenAPI document does not carry this
      route: only daemons call it;
    - a Loki vector, matrix or stream result is the concatenation of every
      host's, each series or stream with the same `host` label;
    - `series` answers every label set with `host`; `labels` adds `host`;
      the values of the label `host` are the host names; other label values
      are the union;
    - `metadata` is the union by metric, and `index/stats` keeps its flat
      fields (no envelope) and sums them;
    - `-/healthy` and `parse_query` answer as the first host does, and
      `parse_query` and `index/stats` carry `warnings` like any other.
19. A host that is not ready, cannot be reached, or answers a failure is
    skipped, and `warnings` lists it as `<host>: <reason>`. `warnings` is
    absent when every host answered. A daemon too old to have
    `series-data` answers `404`, and is skipped the same way. A PromQL query
    always has the answer of `local`. For any other request, when no host
    answered: a `4xx` answer of a host is returned as it came, so a bad query
    is a `400`; otherwise the answer is `502`.
20. `ariadne query --host NAME|all` sends its route under
    `/v1/hosts/{host}` to the local daemon, and prints each warning on
    stderr as `warning: <host>: <reason>`. With `all` the table has `HOST`
    as its first column, from the label, when the result keeps that label. A
    host name that is unknown or not `ready` ends the command with the usage
    exit code, before the query; the message names the configured hosts, or
    gives the status. Without `--host` the route is unchanged.
21. The OpenAPI document carries the routes of rule 16.

### Sync

22. `sync` is `state` (`in_sync`, `pending`, `pending_restart`, `failed`), `error` (string or
    null) and `missing_repositories` (`MissingRepositoryDto[]`: the local
    repository's `id`, and `forge`, its `owner/repo`, or null for a
    repository with no forge), `skipped_permissions` (rule 27), `problems`,
    `last_in_sync_at` and `next_retry_at` (rule 143). `local` is always
    `in_sync` with empty lists, no skipped permission and null times. A
    configured host starts `pending`.
23. When a host becomes `ready`, the daemon pushes, in order: every skill
    (`PUT /v1/skills/{name}`, else `POST /v1/skills` on a 404; a built-in
    skill at its shipped default instead takes `POST /v1/skills/{name}/document/reset`,
    then `PUT` of its supporting files with no document, and a 404 or 409 on the
    reset falls back to the document push), every workflow
    (the same with the workflow routes), the repositories (rule 26), every
    learned permission (rule 27), the model ranks and disabled models
    (rule 120), every dashboard (rule 121), the tunnel switch (rule 123),
    every AI gateway (rule 145), the default decision model (rule 146),
    the set of installed agents (043, rule 58),
    the AI permission settings (rule 28) and the portable configuration
    (rule 64).
    Each item is a push of its own (rule 25). A host item with the same name
    or key is overwritten. An item that only the host has stays as it is.
    The host is `in_sync` when every push has landed.
24. After that, each local domain event of those items is pushed as it
    happens: a created or updated skill or workflow as in rule 23, a deleted
    one with `DELETE` (a 404 counts as done), and any repository event
    with rule 26. A dashboard event is pushed as rule 121 states, and a
    `forge_settings_updated` event as rule 123, and an AI gateway event as
    rule 145. The default decision model follows rule 146. An
    `acp_agent_updated` event pushes the set of installed agents when it
    changes (043, rule 58). Each host check reads the
    model ranks and disabled models again, and pushes them where they moved
    (rule 120). The host is `pending` while a push runs. A bus that lags
    is answered with the whole push of rule 23 again.
25. A failed push makes the host `failed`, with the reason of the last
    failure in `error`, while any push stays failed. A failed push holds back
    no other one: the later pushes run, and the failed ones are tried again,
    each on its own, after `host_sync_retry`. The wait is doubled after each
    round that leaves one failed, up to 60 seconds, and reset once none is.
    A later push of the same item ends its failed push, both when it is
    queued and when it runs, so no retry writes an older version over a
    newer one. A skill that is deleted before its push ends is no failed
    push: the push of its deletion follows. When the host leaves `ready`, the
    tries stop and the host is `pending` with a null `error`. Its status and
    its sync change in one `host_updated`, so no read shows a host that is
    not `ready` as `failed`. Its `problems` stay (rule 143). Its next
    `ready` starts the push of rule 23 again. Queued or interrupted deletions remain pending across recovery.
    A later change of the same item supersedes its pending deletion.
26. A local repository matches a host repository on the same forge
    repository (kind, host, owner, name). One on the same base branch is
    taken first, else the first one left; each host repository matches once.
    For each match the daemon sends `PUT /v1/repositories/{id}` with the
    local `default_workflow`, `description` (empty for none),
    `permission_mode`, and `base_branch` and `forge.enabled` where they
    differ, and the forge `webhook` switch and `poll_interval_minutes` where
    they differ (spec 027, rule 22). The host keeps its own `path`. A local
    repository with no match is in `missing_repositories` until its
    registration is complete. A local repository with a forge remote gets a
    match through rule 119. One with no forge remote stays in
    `missing_repositories` and leaves `state` as it is.
27. A learned permission is pushed with `POST /v1/permissions/learned` on
    the host repository its repository matches (rule 26). The route writes
    the whole row; a row with the same repository, tool name, level and key
    keeps its id and `created_at`. An unknown repository is a 404. A deleted
    row deletes the host row with the same repository, tool name, level and
    key. A row whose repository has no match is not pushed: it is counted in
    `skipped_permissions`, recounted on each push of a repository or a
    learned permission, and leaves `state` as it is.
28. The AI permission settings are pushed with `PUT /v1/permissions/ai`:
    `enabled`, `allow_threshold`, `deny_threshold`, `gateway` and `model`,
    with a `null` for a gateway or a model that is not selected. They go after
    the AI gateways (rule 145), so the host has the gateway that they name. A
    status event that changes none of the five pushes nothing. A host that is
    on already is sent no `enabled: true`. It takes the rest, and it is
    `unavailable` where the model cannot answer there. A host that is off and
    cannot reach the model refuses `enabled: true` with a 422 (spec 022, rule
    9). That is a failed push: its reason is a problem of the host, the host
    keeps the settings it had, and the push is tried again as rule 25 states.
29. Writes go to the local daemon. Nothing is read back from a host into
    this daemon.
120. The model ranks and the disabled models are pushed with
    `PUT /v1/models/sync`, whose body is `{ models: [{ id, rank?, enabled? }] }`.
    A `rank` of `null` clears the rank; an absent field changes nothing. A full
    push sends each rank and each disabled model of the local daemon. After
    that, each host check compares both with what the host last took, and sends
    each entry that moved: a changed rank, a cleared rank, a model turned off,
    and a model turned on again. The route stores an id that the host's catalog
    does not carry, so the entry takes effect when the model appears, and the
    host's `GET /v1/models` lists only its own catalog, as before. It still
    refuses (409) a body that turns off the last model of that catalog. A rank
    or a disabled entry that only the host has stays.
    What the host last took outlives a recovery: when the host is `ready` again,
    the full push sends each local entry and each clear made while it was away.
    A successful `PUT /v1/models/enabled`, `PUT /v1/models/rank` or
    `PUT /v1/models/batch` on `local` queues the model push at once, without
    waiting for the next host check (rule 127).
121. Each dashboard is pushed with `PUT /v1/dashboards/{name}`, else
    `POST /v1/dashboards` on a 404, from its document. A shipped dashboard
    whose document is the default is pushed as `POST /v1/dashboards/{name}/reset`.
    A deleted dashboard is `DELETE` (a 404 counts as done), and stays pending
    across recovery as rule 25 states. A dashboard that only the host has stays.
122. The forge `webhook` switch and `poll_interval_minutes` of a repository
    go with the repository push of rule 26, and so with each repository event.
123. The local tunnel switch is pushed with `PUT /v1/forge/tunnel { enabled }`
    on the full push and on each change of the switch. A `forge_settings_updated`
    that changes no switch pushes nothing. The host then opens or closes its
    own tunnel (spec 027, rule 18).
124. A push of rules 120 to 123 and 145 that the host refuses is a failed push
    with its reason in `error`, and rule 25 retries it. The reasons start with
    `model settings`, `dashboard NAME`, `tunnel switch` and `AI gateway NAME`.
125. No smee channel name and no hook secret leaves the local daemon. A host
    whose switch is on uses its own channel (`tunnel_channel` of its own
    `forge_settings`) and registers its own hook for each enabled repository.
    `webhook_public_url`, `webhook_listen`, `tunnel_host` and `tunnel_channel`
    stay the settings of the host.
126. The CLI refuses `models rank`, `models enable`, `models disable`,
    `dashboard set`, `dashboard rm`, `dashboard reset`,
    `ai-gateway add`, `ai-gateway edit`, `ai-gateway rm`,
    `ai-gateway coding ls|add|rm`,
    `ai-gateway default GATEWAY MODEL`, `ai-gateway default --clear` and
    `forge tunnel on|off` with `--host NAME` or `--host all`: `local` writes
    them and syncs them (spec 014, rule 45).
127. `local` writes the model settings and the agent flags of a model or an
    agent that only a host knows. `PUT /v1/models/enabled`,
    `PUT /v1/models/rank` and `PUT /v1/models/batch` store the id (the first
    two when a `ready` host's `GET /v1/models` lists it; the batch takes any
    valid id), and `PUT /v1/agents/{id}` stores the flags when the local
    registry or a `ready` host's `GET /v1/acp-agents` lists the id with a
    status other than `not_installed` (043, rule 44). An id that
    neither lists is still `404` (models) or `400` (agent). Each such write
    wakes the pusher of its item at once: the model push for the three model routes, the
    configuration push for the agent route.
145. Each AI gateway (spec 042) is pushed with `PUT /v1/ai-gateways/{name}`,
    with its `base_url` and its `api_key`. A gateway with no key sends an empty
    one, which clears the host's. A deleted gateway is `DELETE` (a 404 counts
    as done), and stays pending across recovery as rule 25 states. A gateway
    that only the host has stays. The gateways go after the tunnel switch and
    before the AI permission settings. A host with no gateway route is a failed
    push whose reason says to update the host.
145a. After the push of a gateway, the source reads `coding_models` in the
    answer. Where it differs, it sends `PUT
    /v1/ai-gateways/{name}/coding-models` with the list and `synced: true`. The
    host stores the list with no read of its own gateway, because the address
    can mean another machine there. A 404 from an older host skips this write,
    and the other pushes continue.
146. The source sends `PUT /v1/decision-model` after the gateway pushes on
    initial sync, and sends the current pair on `decision_model_updated`.
    The digest covers the pair and the clear value (041, rule 33).
    A supported digest without `decision_model` skips this item (041,
    rule 34). A 404 from an older host also skips the write. Other pushes continue.
    A refusal from a host that has the route follows the retry rules in rule 25.

43. Skill pushes include the registered document and a complete supporting-file snapshot.
    Paths stay within the destination skill directory. Nested paths and executable bits survive transfer.
    Matching names take source contents; worker-only skills remain unchanged.
    The daemon checks supporting files at each `host_check`, including file removals.
    A transfer rechecks its source before it reports success.
    Scans skip failed skills; only the backoff of rule 25 retries them.
    A remote rejection of the `files` field reports an incompatible skill API,
    names the host and skill, and instructs the user to upgrade the remote daemon.
    Complete transfers remain mandatory and retries recover when the daemon is upgraded.
44. Escaping symbolic links fail that skill push and name the offending path.
    Other skills continue. Failed staging or replacement preserves recoverable previous worker contents.
    Explicit Markdown local-file links outside the skill directory produce warnings in `sync.error`,
    and each warning is a problem of kind `warning` (rule 143).
    Such warnings leave successful transfers `in_sync`; web links produce no warning.
    External files are not transferred. Prose and shell examples are not dependency detection inputs.

### SSH worker setup

45. `POST /v1/hosts/{name}/setup` starts or retries setup and returns `202` with `SetupDto`.
    `GET` on the same path returns progress, or `404` for an unknown operation.
    Reserved or invalid names and invalid requests return `400`.
46. A request contains `ssh`, optional absolute socket `remote`, and optional `source`.
    An omitted source defaults to `{ "kind": "daemon" }`, the version of the settings daemon.
    A release daemon resolves this kind to its recorded repository and its own version tag.
    A source daemon builds its recorded commit on the worker, as rule 46a states.
    Inspection includes `binaries: {method, version, tag, commit, uncommitted}` for the inspected machine.
    The method is `release` or `source_build`; tag and commit can be null.
    Review has one Ariadne programs item that names the method and version.
    SSH-only request files work with both `ariadne host review` and `ariadne host setup`.
    SSH uses `ssh://[user@]host[:port]`, BatchMode, and the daemon user's existing SSH authentication.
    Passwords in URLs are refused. No credential values are accepted or returned.
    A local source contains `kind: local`, `cli`, and `daemon`.
    Both paths refer to files on the source daemon machine that runs the settings daemon.
    A release source contains `kind: release`, `repository`, and an explicit `tag`.
    Optional `tools` selects the agents that the worker is prepared for (043, rule 62) and GitHub tooling.
    Optional `credentials` contains source references only. Repository installation remains outside this operation.
46a. A source build packs its build commit with `git archive` from the recorded checkout on this machine.
    It sends the archive through SSH stdin to `~/.ariadne/worker-source` on the worker.
    Uncommitted edits and untracked files are never sent. No Git remote is cloned on the worker.
    Setup and update refuse in `validate`, before any transfer, when the checkout or the commit is missing.
    The reason names the missing checkout or commit. Its manual action carries that reason.
    When the daemon's build had uncommitted edits, review says that the worker gets the commit only.
    The steps after `validate` are `prerequisite:compiler`, `prerequisite:curl`, `source`, `rust`, and `build`.
    They replace `transfer`. Each step has a title.
    `prerequisite:compiler` compiles and links a small C program with `cc` and the standard C headers.
    The program uses a temporary directory, which the check removes. On macOS it also needs the Xcode developer directory.
    A missing compiler, linker, C library headers, or startup files make this check fail.
    `prerequisite:curl` needs `curl`, a `rustup`, or a Cargo that runs.
    A missing prerequisite is manual work. Setup records it, continues its independent selections, and stays `incomplete`.
    Resume checks the prerequisite again and continues. Setup runs no administrator command.
    The manual command is `xcode-select --install` on macOS.
    On Linux it uses the first of `apt-get`, `dnf`, `yum`, `zypper`, `pacman`, and `apk` on the worker, else null.
    The Linux compiler packages include the C library headers: `build-essential`, `gcc glibc-devel`, `base-devel`, or `build-base`.
    Inspection, the prerequisite check, and `rust` treat Cargo as present only when `cargo --version` succeeds.
    They use the build PATH, with `~/.cargo/bin` first.
    `rust` reuses a Cargo that runs. A `rustup` without a toolchain installs and selects the stable toolchain.
    Otherwise, `rust` runs the rustup installer with `-y --no-modify-path --profile minimal` in the user's home.
    `build` runs `cargo build --release --locked --bin ariadne --bin ariadned` in the source.
    `CARGO_TARGET_DIR` is `~/.ariadne/worker-build`, and `ARIADNE_SOURCE_COMMIT` names the commit.
    The build writes its output to `build.log` in that directory.
    A completed build of the same commit is reused on retry, and is not built again.
    `install` installs the built programs as it installs transferred programs.
    `Timeouts::worker_source_build` bounds the source transfer, the Rust installation, and the build.
    The worker needs network access to crates.io, and to rustup when Rust is missing.
47. Setup probes the remote OS, architecture, and home before transfer.
    Setup finds tools that the user installed by hand on the PATH of rule 48.
    A runtime is present when its command runs: `node --version`, `npm --version`, `uv --version`.
    A provider CLI is present when its command runs on that PATH (`<command> --version` with stdin from `/dev/null`): `claude` for `claude-acp`, `codex` for `codex-acp`.
    An npm package in `~/.local` also counts.
    A command that exists but does not run is missing.
    A present item is reused, is not installed again, and shows in `already_present`; a missing item is installed.
    Setup installs no ACP agent package. The sync installs the agents (043, rule 61).
    An update upgrades the provider CLIs that setup installed, and leaves one that the user installed by hand.
    An update upgrades a runtime, Git or GitHub CLI with user-owned Homebrew only where Homebrew installed it.
    An update reuses one that runs and that Homebrew does not own, with or without Homebrew, and installs none beside it.
    After an update upgrades or installs it, the command must run on the PATH, whatever Homebrew reported; if it does not, the step names the missing runtime.
    A failed agent step names what is missing: Node.js and npm, uv, or the provider CLI.
    For an agent that is not installed on the source daemon, it says to install the agent there first.
    The runtime presence check is one shell function, `runtime`, in `setup/populate.rs`.
    Setup installs a missing Node.js or uv in this order, for an agent step that needs it.
    First, a user-owned Homebrew installs it, as before.
    Without one, setup installs it into the worker user's home, with no administrator command.
    For Node.js, setup downloads the current LTS archive for the worker's OS and architecture from `https://nodejs.org/dist`.
    It checks the archive against the `SHASUMS256.txt` of that release, and extracts it under `~/.local`, so `node`, `npm` and `npx` are in `~/.local/bin`.
    A failed download, a missing checksum line or a checksum mismatch installs nothing, and the step error names the cause.
    For uv, setup downloads the standalone installer from `https://astral.sh/uv/install.sh` and runs it with `UV_UNMANAGED_INSTALL=~/.local/bin`.
    `Timeouts::worker_runtime_install` bounds each runtime download and install. The bound ends the SSH command. The install script runs each download in a process group of its own and ends it when the SSH connection ends, so no download outlives its step. The script also ends it 120 seconds after that bound, in case it never noticed.
    The runtime supervisor uses `/bin/bash` for noninteractive job control, including when the worker login shell is `sh`.
    A worker without executable `/bin/bash` gets a Bash prerequisite error before any download starts.
    The error tells the user to install Bash at that path and resume setup.
    Completed runtime work stops and reaps its watchdogs before the step returns.
    The worker needs `/bin/bash`, `curl` and, for Node.js, `tar`, and network access to nodejs.org for Node.js and to astral.sh for uv.
    A runtime that setup installed this way shows as installed by Ariadne; a runtime that was present shows as already present.
    Setup records it in `~/.local/share/ariadne/installed-<command>`. An update upgrades a runtime with that record, and leaves one without it.
    A failed runtime install shows a manual action that names the network access and the manual install command.
    macOS and Linux support ARM64 and x86_64.
    Both local binaries must have matching executable headers before either transfers.
    macOS accepts thin binaries and universal binaries with a compatible executable slice.
    Release assets use `ariadne-<target>.tar.gz`.
    GitHub CLI 2.102.0 or later verifies the selected repository's release workflow and exact tag before extraction.
48. Setup installs binaries under the remote user's `~/.local/bin`.
    It registers `dev.ariadne.daemon` with launchd or `ariadned.service` with systemd user services.
    New Linux service definitions preserve relay processes on daemon stop (016, rule 12).
    New service definitions use the PATH of the remote user's terminal, with `~/.local/bin` first.
    Setup reads it from `"$SHELL" -ilc`, an interactive login shell that reads stdin from `/dev/null`.
    Setup uses only PATH text between unique probe markers, ignoring login-profile banners, job-control warnings and other output.
    If the shell fails, markers are missing, or the marked PATH is empty, setup reads the login-shell PATH (`-lc`) in the same way.
    If that also fails, setup uses the SSH session's PATH.
    Inspection, the setup steps and the service definition all use that one PATH.
    Setup rejects PATH values with control characters before transfer, including newline and NUL.
    Systemd values escape backslashes, quotes, and percent specifiers; dollar signs stay literal in `Environment=`.
    Launchd stores the XML-escaped PATH in its `EnvironmentVariables` dictionary.
    Existing service definitions, including PATH and machine-specific settings, remain unchanged through retries.
    Configuration and worker data remain intact.
    Inspection reports missing Git, tar, user services, and Linux lingering without administrator commands.
    An existing custom socket must be supplied through `remote`.
49. Progress states are `pending`, `running`, `incomplete`, `failed`, and `complete`.
    Base steps are probe, validate, transfer, install, service, health, and register.
    A source build replaces transfer with the steps of rule 46a.
    Selected tools, credential transfers, and authentication checks have individual results.
    Failure retains completed steps and records the failing step's error.
    No successful step means `failed`; otherwise failure means `incomplete`.
    Completion requires a successful daemon status check and local connection registration.
    Before the service step restarts the user service, it stops a daemon that answers on the worker socket
    but is not the service's own process: SIGTERM, then SIGKILL after 30 seconds.
    The service's process is systemd's `MainPID` or the pid in `launchctl print`.
    The health step passes only when the daemon that answers reports the service's own pid (016, rule 21).
    Another pid, a service with no process, or a daemon that reports no pid fails the step and names the pids.
    The user can skip a failed external-software step of a stopped setup or update.
    `POST /v1/hosts/{name}/setup/steps/{step}/skip` marks the step `skipped` and returns the full `SetupDto`.
    The route acts on an update of the machine that is not `complete`, else on its setup.
    These steps can be skipped: `tool:github`, `tool:<agent>`, `credential:<id>`, and `authentication:<id>`.
    Any other step, or a step that has not failed, returns `400`. An unknown setup or step returns `404`.
    A `pending` or `running` setup returns `409`. All refusals use the daemon's error envelope.
    A skipped step keeps its error and its manual action, and its `group` is `skipped`.
    Resume and update retries never run a skipped step again. This includes the authentication checks.
    Setup goes on to registration when its only failed steps are skipped, and then ends `complete`.
    No route undoes a skip. A new setup or a later update installs the item.
50. The settings daemon stores operations atomically in `worker-setup.json` under its home.
    Restart converts interrupted operations to `incomplete`. The register step writes the host into the database.
    Setup records hold operations only. Restart never restores connections from `worker-setup.json`.
    The same request resumes setup without transferring installed binaries again.
    Retry rechecks access and binaries, preserves completed package installations, restarts the service, and checks health.
    Concurrent repeats return the existing operation. Changed requests are refused while setup is incomplete.
    After completion, repository selections can change with the same SSH access and binary source.
    A complete request stays complete on repetition.
51. `ariadne host setup NAME --request FILE` starts or retries an operation.
    `ariadne host setup-status NAME` shows progress and per-step errors.
    Both use the local daemon; JSON output uses the operation DTO.
    A failed or incomplete result exits unsuccessfully.
52. The Desktop Hosts screen installs a worker through the install method of its "Add machine" dialog (spec 015, rule 52a).
    It sends no `source` unless the user fills local program paths or a verified release under "Advanced".
    Its Install step shows each step by its title and its failure, and polls active setup.
    "Check again" resumes a stopped setup with the same request (rule 78).

53. Tool selections install Git and optional `gh`, plus what each selected agent needs (043, rule 62): its runtime and its provider CLI.
    User-configured commands override registry IDs and receive manual installation guidance.
    An agent that is not installed on the source daemon, or that has no kind for the worker, receives guidance without generated commands.
    npm installs the provider CLIs in the worker user's `.local` prefix.
    Setup verifies them with `npm list --global` in that prefix after installation and during retries.
    Missing Git and gh use existing user-owned Homebrew without administrator commands.
    Missing Node/npm or uv use it too, else the user-home install of rule 47.
    Without those installation paths, progress reports the prerequisite and remains incomplete.
54. Credential references accept `codex`, `github`, `claude`, `opencode`, and `ssh`.
    Unknown references are refused before persistence. Values are never request fields.
    Only selected `codex` and `github` transfers are supported.
    Codex uses the source native home's `.codex/auth.json`, transferred atomically with mode 0600.
    GitHub uses `gh auth token --hostname github.com` and remote `gh auth login --with-token` through SSH stdin.
    Command arguments, progress, persisted descriptions, and responses contain no transferred credential values.
    Other references report unsupported transfer and separate worker login.
    Successful transfers survive retries without another source read or write.
55. Selected GitHub tooling requires successful `gh auth status` and `gh auth setup-git` for github.com.
    The prepare step of the Codex and Claude agents installs their provider CLIs, and their sign-in checks require successful provider authentication status.
    Other agent authentication checks remain unsupported and leave setup incomplete with worker login guidance.
    Retries check required tools and authentication again. Daemon health alone does not complete selected tool setup.

56. `HostColor` has snake_case values `red`, `orange`, `amber`, `green`, `teal`, `blue`, `violet`, and `pink`.
    `HostDto.color` is the selected value or null. Null means no override; the daemon computes no default.
    `HostDto.icon` and `FleetHostDto.icon` carry the selected Lucide name or null.
    The daemon accepts 1 to 64 ASCII characters in segments of lowercase
    letters or digits separated by single hyphens. It has no Lucide catalog.
    Every `host_updated` event carries the colour and icon, including local
    load samples. Setup keeps both when it registers an existing host.
57. `POST /v1/hosts` accepts `{name, endpoint, remote?, color?, icon?}` and returns 201 with the full `HostDto`.
    The daemon persists and starts the host immediately. Invalid names or addresses return 400 with the field named.
    An existing name returns 409.
58. `PATCH /v1/hosts/{name}` accepts `{endpoint?, remote?, color?, icon?}` and returns 200 with the full `HostDto`.
    Present fields replace stored values. Null clears `remote`, `color` or `icon`. Omitted fields keep their values.
    Endpoint or remote changes stop the old connection and start its replacement.
    Colour and icon changes keep the connection. For `local`, only `color` and `icon`
    are accepted. The refusal for connection fields names both.
59. `DELETE /v1/hosts/{name}` removes the database row and stops forwarding, health checks, and sync.
    It returns 204 with no body and leaves the remote daemon untouched. Deleting `local` returns 400.
60. PATCH and DELETE return 404 with code `unknown_host` for an unknown name.
61. The UI accepts host changes and deletions only from the `local` event stream.
    Deletion removes the cached host row, closes its stream through the host provider, and drops `qk.host(name)`.
    Host configuration, colours and icons never enter catalog sync.
62. `ariadne host add`, `edit` and `rm` call rules 57 to 59 on the local daemon
    (014, rules 52 to 57).


63. Repository population extends setup with an optional `repositories` map from source IDs to worker destinations.
    Destinations accept absolute paths or `~/` paths resolved against the probed worker home.
    Desktop proposes `~/workspace/<repository>` and permits each destination to change.
    Setup clones Git remote history without source edits or untracked files.
    Registered checkout reuse follows rule 26, including base branch preference and preservation of worker paths.
    Each selection records `clone:<id>` and `repository:<id>` progress.
    Their titles name the repository as Desktop does, by its forge name or its folder, not by its id.
    Review names it the same way.
    For an SSH remote, setup copies the `known_hosts` lines that this machine's `ssh` trusts for the Git host
    to the worker's `~/.ssh/known_hosts`, unless the worker already knows that host.
    Appending keys preserves existing entries, including a last line without a newline.
    Host-key errors do not assume that this machine has no trusted key.
    Missing remotes, worker authentication failures, and inaccessible destinations leave setup incomplete.
    A failed clone names its cause: an existing destination, missing Git, an untrusted host key with the command
    that checks it, refused authentication, or a missing branch. It names the remote's host, never its URL or Git's output.
    Setup refuses unrelated existing destination directories.
    Completed clone and registration checkpoints survive retries.
    Registration invokes the normal host synchronization for settings and learned permissions.
    The sync registers later repositories by rule 119. Movement of existing checkouts remains outside scope.

### Portable daemon configuration

64. Each ready host receives portable daemon settings through `PUT /v1/config/sync`.
    `GET` on that path returns `ConfigSyncDto`, with `state`, `error`, and `configuration`.
    The portable fields are `delete_merged_branches`, `delete_merged_worktrees`, `auto_switch`,
    `exhausted_patterns`, `log_filter`, the three `telemetry_*_days` values, `acp_registry_url`,
    `acp_agents`, explicitly stored `agent_flags`, and `ai_failure_diagnosis`.
    The host applies `ai_failure_diagnosis` live: its next failed session
    reads the pushed value, with no restart. A body without the field reads
    as `false`.
    Source defaults participate. Worker-only agents and flag entries remain.
    Paths, listeners, origins, webhook addresses, hardware choices, sleep prevention,
    executable locations, hosts, and other settings remain the worker's.
65. This rule is about custom agents. The host reports a registry agent apart from `skipped_agents` (043, rules 56 and 59).
    Custom agents match by identifier. An existing worker command takes precedence over the source command.
    Without a mapping, the worker skips an agent whose command is absent from its PATH.
    It reports the identifier and command in `skipped_agents` and applies the other settings
    (`portable_config::missing_agent_is_skipped_while_other_settings_apply`).
    The report survives a worker restart (`portable_config::skipped_agents_survive_worker_restart`).
    The source copies the report to the host sync (`host_sync::the_source_reports_each_agent_skipped_by_the_worker`).
    A later push accepts an installed command and clears the report
    (`portable_config::installing_a_missing_command_makes_the_next_push_accept_the_agent`).
    Explicit filesystem paths in commands or arguments require a worker mapping and otherwise fail synchronization.
    These are absolute paths, `~/`, `./`, `../`, and Windows paths.
    Other slash tokens remain portable, including provider/model identifiers and scoped package names.
    Path-bearing flags fail instead of silently installing unusable source paths.
    Matching portable flag lists take the source list. Worker-only flag lists remain.
66. The worker saves accepted settings in `portable-config.json` under its own home.
    Startup overlays these settings without rewriting `config.toml` or changing worker locations.
    Worker commands configured in `config.toml` retain precedence by identifier.
    Cleanup policies, model switching, logging, and retention update live.
    Existing retention jobs use the updated cutoffs on their next pass.
    `RUST_LOG` keeps precedence over the synchronized logging filter.
    Registry additions and index changes require an idle restart.
67. Maintenance snapshots admitted tasks under the same lock that guards admission.
    Admitted tasks continue through all remaining columns, including review and CI waits.
    New tasks remain queued. New review and babysit operations receive a maintenance conflict.
    Existing operations and their coordinating sessions can continue.
    The worker waits for admitted tasks and active turns before replacing its process.
    A session holds the drain while it is starting, or while its runtime owes a turn.
    The runtime owes a turn from a startup prompt it accepts or a turn it starts.
    It owes the turn until the turn's `stop` and usage are written, or until the launch fails.
    The session row is no answer: it reads `running` from the agent's start on (009 rule 11).
    An agent resumed by hand with no prompt is between turns, and does not hold the drain.
    Process replacement supports directly launched macOS and Linux workers.
    It preserves the PID, inherited environment, and service supervision for installed workers.
    Open event streams do not delay replacement.
    SSH forward guards close their process groups when replacement closes the daemon lifetime pipe.
68. Host synchronization reports `pending_restart` while registry changes wait for maintenance.
    Successful replacement restores normal scheduling and reports `in_sync`.
    A replacement failure reports `failed` with its reason and restores admission.
    A later configuration transfer retries maintenance. CLI and desktop expose the state and error.
    On the desktop, the hosts drop down is the one place for sync problems (spec 015, rule 65).
69. Host checks detect source configuration and explicit agent-flag changes.
    Configuration failures use the existing independent retry queue from rule 25.
    They do not block catalog, repository, learned permission, or AI permission synchronization.

### Explicit worker updates

70. POST /v1/hosts/{name}/update starts or retries an explicit update and returns 202 with SetupDto.
    GET returns its durable progress, or 404 for an unknown update.
    UpdateRequest accepts optional source and tools selections. At least one section is required.
    Binary-only, tools-only, and combined updates are supported.
    An omitted source updates no programs. An explicit `daemon` source selects this daemon's version.
    The worker name selects its saved SSH address and socket. Requests accept no SSH overrides.
    Credentials and repositories are refused. Setup records and update records remain separate.
    Active repeats return the existing operation. Changed selections are refused while running or pending.
    Failed or incomplete updates accept revised selections.
    Unchanged work retains its completed checkpoints. A changed binary source invalidates binary installation checkpoints.
    Removed tool steps disappear. New tool steps start incomplete.
    A new request after completion starts another update.
71. Updates reuse binary compatibility checks, release verification, installation, service restart, and health checks from setup.
    An explicit `daemon` source on a source daemon uses the build of rule 46a, before maintenance.
    Before installation, the worker closes admission and waits for admitted tasks and active sessions.
    New tasks stay queued. Existing tasks can finish every column.
    GET /v1/maintenance reports the explicit hold and drain status.
    POST /v1/maintenance with active true acquires this hold and reports ready after draining.
    The internal CLI daemon maintenance command reads status. Its --active true or false option changes the hold.
    Updates use the worker CLI for these requests, without curl.
    The hold survives worker restart in worker-maintenance.json.
    Automatic configuration synchronization cannot release the hold or upgrade programs.
72. Selected tools upgrade only during an explicit update.
    User-owned Homebrew upgrades selected Git, GitHub CLI, and required Node or uv runtimes.
    npm reinstalls the provider CLIs of the selected agents in the user prefix.
    An update upgrades and removes no ACP agent package that an earlier setup installed (043, rule 64).
    Unsupported tools and unavailable user-owned prerequisites report per-step failures without administrator commands.
    Successful tool steps survive retries without another upgrade.
73. After successful service restart and health checks, the update releases maintenance and restores scheduling.
    Failures preserve completed steps and report the primary error.
    After failure, the controller checks worker health and releases maintenance when the worker is healthy.
    Release preserves any pending configuration drain and its admitted tasks.
    Failed health checks or release requests retain maintenance and report a separate resume-step error.
    Retries reacquire maintenance before changing installed programs.
    The current worker must answer maintenance status before any binary transfer.
    Staged replacement CLI binaries must support daemon maintenance.
    Staged replacement daemons must report protocol 1 with --maintenance-protocol.
    These capability checks finish before maintenance or installation.
    An unsupported current worker or replacement receives guidance while installed binaries remain unchanged.
74. CLI commands host update NAME --request FILE and host update-status NAME use the local daemon.
    Each host row of the Desktop Hosts screen with a saved setup offers "Update", with independent program and tool selections (spec 015, rule 52b).
    It uses saved SSH settings and permits revised selections after failure.
    Both interfaces show individual steps and retained failures.

74a. `GET /v1/hosts/{name}/version` reads release metadata through the saved
    connection. Release upgrades reuse the binary-only update flow. They match
    the target's current version, release repository, platform, binary prefix,
    and answering process before transfer. They replace binaries at the
    reported managed prefix and restart the existing service. Direct endpoints
    provide version checks and manual upgrade guidance. Release selection
    follows spec 016, rules 22–24.

### Inspection, review, and resume

75. `POST /v1/hosts/{name}/setup/inspect` accepts only an SSH address and changes no worker files.
    Inspection requires an account with configured noninteractive SSH authentication and host trust.
    It reports supported platform targets, command availability, credential-file presence, and user-service prerequisites.
    Provider authentication remains unverified until application because provider commands can create files.
    Each check includes an identifier, satisfaction state, missing capability, resolution, and recheck instructions.
    Supported transfers remain Codex file credentials and GitHub tokens.
76. `POST /v1/hosts/{name}/setup/review` accepts the existing setup request and starts no durable operation.
    Review uses the same inspection result as CLI and Desktop.
    It lists installations, selected transfers, repository destinations, preserved machine settings, and prerequisites.
    Local executable compatibility appears before application. Release verification retains rule 47.
    Credential values and provider command output never enter inspection or review responses.
77. Setup continues independent selected tool and credential actions after prerequisite failures.
    It also continues independent repository selections after clone or registration failures.
    A failed selection keeps its error and prevents setup completion and initial host registration.
    Requests without tool selections check worker Git without installing it.
    Missing or unusable Git prevents initial registration; resume rechecks it after manual installation.
    Successful installation and credential checkpoints prevent repeated work.
    Authentication checks run again on retry, except a skipped one (rule 49). Explicit worker-update policy remains unchanged.
78. `POST /v1/hosts/{name}/setup/resume` retries the exact durable request without new selections.
    Existing setup POST and GET routes retain their request and progress formats.
    CLI provides `host inspect`, `host review`, and `host resume` through the local settings daemon.
    These commands reject other host selections with a worker setup reason and `--host local` guidance.
    Desktop requires inspection and review before application, and reviews again after a selection changes.
    Desktop resumes a stopped setup from the "Check again" of its Install step.

### Saved setups

79. `GET /v1/host-setups` lists each saved setup and update as `{ name, operation, ssh, state, steps, tools }`.
    `operation` is `setup` or `update`; `tools` is the saved selection or null.
    The list holds no credential reference or value. Clients poll it while an operation is `pending` or `running`.
80. `DELETE /v1/hosts/{name}/setup` deletes the saved record of a setup in state `incomplete` or `failed`, and returns `204`.
    It contacts no worker and leaves every worker file untouched.
    A setup in state `pending`, `running` or `complete` returns `409` with its state.
    An unknown name returns `404`. Update records are never discarded.
    A new setup with the same name then starts from its first step.
81. `ariadne host setups` prints the list, and `ariadne host discard NAME` discards one setup.
    Both use the local daemon, and JSON output uses the route DTOs.

### Setup groups

82. `SetupGroup` is `ariadne_installs`, `already_present`, `manual`, or `skipped`. It says who installs an item on the worker.
    For an agent, the item is its preparation (043, rule 62), not the agent.
    Only a progress step is `skipped` (rule 49). A plan item never is.
    `ManualAction` is `{reason, command}`. `reason` is plain words. `command` is the exact worker command, or null.
    No manual action contains a credential value or provider command output.
83. `InspectionDto.agents` lists the agents that are installed on this daemon, then its custom entries (043, rule 63).
    Each entry has `id`, display `name`, `on_this_machine`, `group`, `manual`, and `sign_in`.
    `on_this_machine` is true when this daemon's agent registry reports the agent ready.
    An agent is `already_present` when the worker has its runtime and its provider CLI (rule 47).
    Else it is `ariadne_installs` when the worker has user-owned Homebrew, or `curl` for the user-home install of rule 47.
    For a missing provider CLI alone, Node.js and npm are sufficient too. The probe prints only fixed package markers.
    An agent with no kind for the worker, and a configured command, are `manual`.
    `supported_agents` has the installed agents that have a kind for the worker.
    `sign_in` names the `sign_ins` entry of the agent: `codex`, `claude`, `opencode`, or null.
84. `InspectionDto.github` is `{group, manual}`. GitHub CLI on the worker is `already_present`.
    Without it, user-owned Homebrew makes it `ariadne_installs`; otherwise it is `manual`.
85. `InspectionDto.sign_ins` lists `codex`, `github`, `claude`, `opencode`, and `ssh` with `name`, `copy_supported`, and `command`.
    Only `codex` and `github` support copying (rule 54). `command` signs in on the worker, or is null for `ssh`.
86. `SetupReviewDto.plan` has one `{id, title, group, detail, manual}` item for each thing that the request causes.
    The order is the setup order: `install`, the source build items, Git, GitHub CLI, agents, credentials,
    authentication checks, repositories, `service`, and `register`. Each `id` is the name of the progress step that does the item.
    The source build items are `prerequisite:compiler`, `prerequisite:curl`, `source`, `rust`, and `build` (rule 46a).
    Rust is `already_present` when the worker has `cargo`, else `ariadne_installs`.
    A missing compiler, linker, or curl is `manual`, with the command of rule 46a.
    Git is `prerequisite:git` without tool selections and `tool:git` with them.
    The item of an agent is `tool:<agent>`, with the title `Prepare <name>` (043, rule 62).
    `manual` is set exactly for items in the `manual` group.
87. `SetupStep.title` is a plain-words title for every step. `SetupStep.manual` is set when a failed step needs manual work.
    `SetupStep.skipped` is true for a step that the user skipped (rule 49). Its `group` is then `skipped`.
    Otherwise `SetupStep.group` is `manual` when `manual` is set. It is `already_present` for a complete step that installed nothing:
    a found Git, GitHub CLI, or everything that an agent needs, and a sign-in check that no copy preceded. Otherwise it is `ariadne_installs`.
    Updates always install, so their steps are never `already_present`.
    It equals the `manual` of the plan item with the same id. `validate` uses the `install` item.
    A failed `validate` step of a release source has no manual action.
88. All new fields are additive. Existing request formats are unchanged.
    The CLI reads responses without the new fields. A step without `group` is `manual` when it has `manual`.
    Stored operations without the new fields gain titles and groups when read.
89. `host inspect`, `host review`, and `host setup-status` print items under "Ariadne installs", "Already present", and "Manual".
    Each manual item prints its reason and its command. `--format json` prints the DTO.

### Far tasks

95. `POST /v1/goals/{id}/tasks` with a `host` other than `local` (001 rule 17) checks the host
    before it creates the far task:
    - An unknown host answers `400`, and the message names it as unknown.
    - A host that is not `ready` answers `409`, and the message names the host status.
    - A host with no checkout of the task's repository by rule 26 answers `409`. The message
      names the repository by its forge name or folder, the host, and the setup step that
      adds the repository: `repository:<id>` of `ariadne host setup <host>` (rule 63).
    - A model that the host's `GET /v1/models` does not list answers `400`. The message
      names the model and the host. The local catalog does not decide the models of a far task.
    - A model that the host lists with `enabled` false answers `400` for the orchestrator,
      and the message names the model and the host. It stays the user's choice (011 rule 19):
      a request with no session header takes it.
    - A host that does not answer these reads answers `502`.
96. Existing legacy mirrors retain their local execution records and linked goals.
    The goal's daemon keeps each legacy far task in its own task list. The store keeps its host, the
    id of the linked goal on the host and the id of the task on the host. The goal's daemon
    never starts an agent for a far task.
97. A legacy far task is free to start when it is `pending`, it has not gone to its host, its goal is
    `active`, and every task in its `depends_on` has merged (001 rule 19). Then the goal's
    daemon sends it to its host. A send whose answer was lost makes no second goal or task
    when it is sent again (001 rules 14 and 15):
    - `GET /v1/tasks?origin_task_id=<id>` asks first what the host made of the far task, in
      whatever goal and status. The answer is a page of short rows (012), so
      `GET /v1/tasks/{id}` then reads the whole task. A host with an older Ariadne answers a
      bare list, which is read the same way. A task found is recorded, with the goal it is
      in, and the send ends.
    - `POST /v1/goals` with `linked: { origin_goal_id }`, the goal's workflow, title,
      description and issue URL, and the host's id of each goal repository that the host has,
      the task's own first. The model is the one of the task's first agent. The host has one
      linked goal for the goal, and a repository set up on the host since the first send
      joins it.
    - `POST /v1/goals/{id}/tasks` in that linked goal, with no session header, the host's
      repository id, the same title, description and agents, no `depends_on`, and the far
      task's own id as `origin_task_id`. The goal's daemon records the task the host
      answers, with the goal it is in.
    - A refusal of the host fails the far task with the reason
      `host <name> refused the task: <message>`. A linked goal that ended on the host is
      such a refusal, also when it ends between the two creates (001 rules 14 and 15). A host that does not answer gets the task again after
      `far_retry`.
    - Each of these requests runs only while the host stays in the `ready` the send started
      in. A host that leaves it ends the send at once: the request is dropped, nothing that
      it answers is written, and the far task is not failed. The send starts again on the
      host's next `ready`.
98. For legacy mirrors, the goal's daemon follows `GET /v1/events/stream` of each `ready` host. Each
    `task_updated` of a far task writes its status, step, branch, request URL and merge
    commit on the far task. A changed status writes a transition by the daemon, with the
    host's reason. A far task that the host reports `finished` has merged. A far task whose
    state is final here is never written: one that is `finished` or `cancelled`, and one whose
    goal is over (001 rules 3 and 4).
99. When the host leaves `ready`, each far task on it keeps its last known state, and
    `host_unreachable` is true, whatever the status of its goal. A send, a read or the open
    of the event stream under way does not hold this back: each call to the host runs only
    while the host stays in its `ready` (rules 97 and 100). Each call waits `far_call` at most
    for the headers of its answer. A lost event stream of a
    `ready` host is the same, and the goal's daemon opens the stream again after `far_retry`.
100. On the next `ready`, the goal's daemon opens the event stream of the host. Then it reads
    again each far task that went to the host, whatever its state and its goal
    (`GET /v1/tasks/{id}` on the host), and sets `host_unreachable` to false on each far task
    of the host. A far task whose state is final keeps it (rule 98). A host that leaves
    `ready` and comes back at the same endpoint while the daemon still works on an earlier
    answer of it counts as a next `ready` too. An answer that arrives after the host left
    `ready` writes nothing, and clears no `host_unreachable`.

101. `GET /v1/remote-tasks/protocol` explicitly publishes `remote-tasks-v1` support and the worker's durable daemon ID.
     Connection aliases and tunnel addresses do not identify execution ownership.
     A database retains its daemon ID across restarts.
     New remote execution uses the worker draft protocol (012), independently of legacy linked goals.
     Authorized execution requires no source connection.

### Source references for new tasks

102. New remote creation uses the worker protocol from rule 101 during source planning.
     The source requires the source-dependency-controls-v1 capability before reserving a stable task ID.
     Incompatible workers receive an explicit upgrade instruction. No legacy fallback creates duplicate records.
     The source reserves its reference and creation request before the first worker write.
     The approval of a plan document records the draft in that place (046, rule 51).
     A lost response replays the same ID and request. Acknowledgment removes the creation request.
     The worker owns the task and staffing. The source creates no task or staffing rows.
     The source retains a disposable worker snapshot and source dependency and control records.
103. Source authorization requires an active source goal and completed dependencies on every host.
     Dependency validation and cycle detection include local tasks and source references.
     A durable authorization claim prevents dependency changes after admission begins.
     Authorization names the worker's current draft revision. Repeated authorization never restarts execution.
104. A failed dependency queues a repeatable failure request for an unauthorized worker draft revision.
     The worker owns the failure, reason, and audit under the dependency control contract in 012.
     Source status remains the last acknowledged worker status until that operation resolves.
     Explicit source retry uses the worker dependency retry operation on the same task identity.
     Worker execution failures retain their existing retry path. Queued retries wait for completed dependencies.
105. Source task lists, details, and events include referenced worker tasks with their stable task IDs.
     Projections retain worker execution context, staffing IDs, usage, and acknowledged execution progress.
     They replace host aliases, repository IDs, and dependencies with source values.
     Session IDs use `far~TASK_ID~WORKER_SESSION_ID` at the source. Worker reads retain worker session IDs.
     `GET /v1/sessions` with a `goal` or `task` filter adds the worker sessions of each far task in scope.
     The source reads every session of the task from its worker, ended sessions included.
     It applies its own filters to those rows, and sorts and pages them with its own rows.
     `total` and the cursor cover the merged rows. A `pull_request` filter adds no far rows.
     Each far row has the `far~` session ID, the source goal and task, and the host of the task.
     `SessionDto` and the session list entry carry `host`. A session of this daemon has `local`.
     `TaskDto`, `SessionDto` and the session list entry also carry `host_daemon_id`, the durable
     ID of the daemon that runs the work. A row of this daemon has its own ID, which a
     `TaskRowDto` leaves out (012). A far task row and
     a far session row have the worker's ID, the `execution_owner` and protocol `daemon_id` of the worker.
     A far session read, resume, kill, switch or event names the host of its task.
     A worker that does not answer does not fail the list. The source keeps its own rows.
     `GET /v1/events` with `session=far~TASK_ID~WORKER_SESSION_ID`, or with `task` of a far task and no
     `session`, reads the events from the worker. The source checks the task scope, the source goal
     scope and the worker (`execution_owner` is the recorded worker ID) first. For a session it checks
     that the worker session belongs to the task. A `task` or `goal` that names another task or goal
     answers an empty list. The source sends `after`, `before`, `limit`, `order`, `task` and the worker
     `session`, and never `goal`: the worker holds no source goal row. Each event answers
     `session_id` as `far~TASK_ID~WORKER_SESSION_ID`. An unreachable or different worker gives the far-call error.
     A `goal` read with no `task` or `session` does not reach any worker.
     The source reads the hosts at the same time. Each host has `far_call` to send all its answers, bodies included.
     A host that fails a read or passes that limit gives no rows.
     `unreachable_hosts` of the page names each host that did not answer.
106. Source task controls, worker history, and diffs resolve the worker by its persistent daemon ID.
     Worker history includes authoritative dependency failure and recovery audits.
     Session aliases route session controls, console reads, streams, input, and terminal connections to the worker.
     A session must belong to its referenced task. Source sessions cannot control another source goal.
     Worker endpoints can change without changing task ownership. Only an explicit move (rule 135) can replace the
     recorded owner. A follower of the old host writes nothing of the task once the move names another worker.
107. Rules 99 and 100 also govern reference freshness. Stream loss marks cached source progress stale.
     Reconnection reads the worker before clearing `host_unreachable` in the current connection.
     Delayed responses from previous connections cannot refresh the source snapshot.
     Older worker snapshots cannot overwrite newer acknowledged progress.
108. Removed: source and worker agents store no message and relay none. Posts between them follow 039.
109. Source cancellation records intent until the worker acknowledges its authoritative outcome.
     A worker completion that wins cancellation remains finished at the source.
     Source goal cancellation requests worker cancellation. Goal completion requires terminal referenced tasks.
     Source deletion retains references and pending cancellation until worker actions resolve.
     Worker worktrees and branches receive no source cleanup operations.
110. Goal usage adds each referenced worker task's cached usage once.
     Worker sessions create no source session rows. Existing local and legacy usage remains unchanged.

111. `POST /v1/tasks` accepts a ready host for goal-less work, with or without a workflow.
     Existing host checks refuse unavailable hosts and name the cause.
     The source reserves a reference and authorizes its worker draft without goal planning.
     The worker saves no source goal. The protocol advertises `goal-less-tasks-v1`.
     Goal-less requests and execution contexts carry null `source_goal` and a separate `source_daemon_id`.
     An empty workflow name and empty columns represent no workflow in the remote protocol.
     The source reports worker status, step, and reason through the existing reference cache.
     Source cancel and retry use the existing worker controls. Goal tasks retain their rules.
     A goal-less reference wakes no goal reconciliation when its cache refreshes.

### Load and hold

112. Each daemon samples its own machine at each `host_check`, off the async
     runtime. `HostStatsDto` is `sampled_at` (RFC 3339), `cpu_percent` (the
     CPU use since the previous sample; the first sample measures from a
     reading taken at least 200 ms before it, never from boot),
     `load_per_core` (the 1-minute load divided by `cores`), `cores` (logical),
     `memory_used_percent` (`100 × (total − available) / total`),
     `memory_total_bytes`, `memory_available_bytes`, `swap_used_bytes`, and
     `disk_free_bytes` and `disk_total_bytes` of the volume that holds the
     Ariadne home. After a sample that fails, the next check samples again.
113. `GET /v1/health` gives the latest sample in `stats`, and its levels in
     `pressure`. Both are null before the first sample, and absent from a
     daemon of an older version.
114. The settings file holds one global `[host_limits]` section. It has
     `cpu_percent`, `load_per_core`, `memory_percent`, `swap_used_gb` and
     `disk_free_gb`, each a table of an optional `warn` and `hold` level. A
     metric that the section does not name keeps its defaults. A level that
     its table does not name is not checked. A level that is not a finite
     number of zero or more refuses the start and the push, and names the key.
     The defaults are:

     | Metric | Reaches a level when | Warn | Hold |
     | --- | --- | --- | --- |
     | `memory_percent` | at or over | 85 | 95 |
     | `cpu_percent` | at or over | 80 | 90 |
     | `load_per_core` | at or over | none | none |
     | `disk_free_gb` | under | 20 | 5 |
     | `swap_used_gb` | over | 1 | none |

     The load has no default level. On macOS it also counts threads that
     wait on the disk, so a machine can show a high load while its CPU is
     mostly idle.

     The daemon pushes the limits to each host in `PortableConfigDto.host_limits`
     with the other settings (rule 64). Every push sends the field, the
     default limits too. A worker of an older version refuses the field. Where
     the limits are the defaults, the daemon pushes the settings to it again
     without the field. Other limits fail the push, so the host shows
     `failed`. A push without the field gives the defaults.
115. `HostPressureDto` gives `cpu`, `load`, `memory`, `swap` and `disk`, each
     `ok`, `warn` or `hold`, and `level`, the worst of them. A CPU hold starts
     when the mean `cpu_percent` of the samples of the last 30 seconds reaches
     its hold level. Those samples must cover 30 seconds, and be more than one.
     A sample covers the time since the sample before it. The first sample of a
     daemon covers 5 seconds, one sample interval. So one high sample among low
     ones starts no hold, and neither do the first samples of a daemon. Each
     other hold starts on one sample, and `warn` follows the latest sample. A
     metric at `hold` stays at `hold` until it has been below its hold level for
     `Timeouts::host_hold_settle` (60 seconds). A return to its hold level
     starts that wait again, for the CPU too: the latest sample decides, not the
     mean. The daemon logs each start and each lift of a hold, with the settings
     key of the metric, its value and its hold level. The value of a CPU start
     is the mean.
116. `HostDto.stats` and `HostDto.pressure` are what the host reported last:
     for `local` the latest sample, and for another host the `stats` and
     `pressure` of its last good health answer (rule 30). Both are null for
     a host that is not `ready` and for a host that sends no stats. `held` is
     true while `pressure.level` is `hold`. `held_reason` names each metric at
     `hold` with its value, for example `memory 92 %` or
     `memory 92 %, cpu 93 %`, and is null while the host is not held.
     The row that says `ready` carries the answer that made it so, after the
     first probe, a recovery and a reconnect. A worker's wait reason on a
     far task is kept for the task, also where its status does not change.
117. A host that is held starts no new task and no next column (spec 009,
     rules 46 to 49). This includes the session of a review or babysit
     operation (029, 032). Each worker applies its own hold to the work it starts.
     After a lift, the waiting work starts one agent at a time (spec 009, rule 53).
147. The settings key `host_agent_limit` is the most agents at work on one
     host (spec 009, rule 54). 0 is no limit. Without the key, each host uses
     half of its logical cores, and at least 2: 16 cores give 8. A host with
     no load sample has no default limit.
     One build of one agent can use every core. On a machine with 16 cores,
     7 sessions gave no overload, and 10 worktrees that compiled at once
     raised the load above 130. At least 2 lets a small machine run two
     tasks side by side.
     The daemon pushes the key to each host in
     `PortableConfigDto.host_agent_limit` with the other settings (rule 64).
     A push sends the field only where the key is set. So a worker of an
     older version accepts the push without the key. It refuses a set limit,
     and the host shows `failed`, as for the limits of rule 114. A push
     without the field gives the default.
118. `ariadne host ls` has the columns `cpu`, `load`, `memory`, `swap`, `disk`,
     `pressure` (the worst level) and `held` (the hold reason). A host with no
     stats shows `-` in each. The MCP tool `list_hosts` gives `stats`,
     `pressure` (the worst level), `held` and `held_reason` of each host.

### Clone of a missing repository

119. The push of the repositories (rule 26) clones each local repository that has a forge remote and no match.
     The local daemon reads the URL of the forge remote as spec 025 rule 3 does: the first configured URL.
     It sends nothing when that URL does not name the forge repository of the row.
     It sends `POST /v1/repositories/clone` to the host, with the URL, the base branch and the forge repository.
     It also sends the `known_hosts` lines of rule 63 for an SSH remote.
     The host runs the clone with its own Git, for an `ssh` host and for a `direct` host alike.
     The host refuses with `400`, before any clone, a URL that does not name the forge repository of the request
     over the network (spec 025, rule 3): another repository, a local path or a `file://` URL.
     A forge host other than `github.com` needs `gh` signed in to it on the host, or the route answers `409`
     with the code `forge_signed_out` and clones nothing. Without that sign-in, each later read of the forge
     (spec 025) would drop the forge of the checkout, and no repository could pair with it.
     The destination is `~/workspace/<name>` in the home of the host user. `<name>` is the forge repository name.
     `~/workspace` must be a real directory. A symbolic link answers `409`, and nothing is written through it.
     The host opens `~/workspace` once, and each later step acts on that directory through its descriptor.
     Git clones into a private staging directory of its own under the daemon's `run/clones`, never in the
     workspace. `run/clones` must be a real directory, or the clone fails with `502` and writes nothing in the
     workspace. The attempt holds its staging directory open, and writes its own files through that
     descriptor. Child processes reach it through the descriptor on Linux, and by its path in `run/clones`
     elsewhere. Where the rename of the finished clone into the workspace answers `EXDEV`, the clone is copied
     into a staging directory of its own made in the verified workspace, through descriptors only: no link is
     followed, a link is copied as a link, and each file and directory takes the exact mode of its source, so
     Git sees a clean checkout. The copy is then published as below, and its staging directory goes in each case.
     One blocking operation owns the staging directory of the clone from its publication on: it renames or
     copies, publishes, and removes both staging directories. A request cut off meanwhile leaves that operation
     to end; nothing else removes its source.
     Publication checks that the workspace path still names the verified directory before the rename, after a
     copy, and after the rename. A changed path answers `409`, and nothing is registered.
     A staging directory is a slot `.<name>.ariadne-clone-<n>`: in `run/clones`, and for a copy in
     `~/workspace/.ariadne+clones`. No repository name has a `+`, so that directory never takes a destination.
     An attempt takes the first slot that is a real directory, is free of another attempt's exclusive `flock`,
     and holds only what an attempt leaves: an empty `checkout` directory and an empty `keys` directory. It
     makes the slot and those two directories where they are absent, holds the lock until it ends, and holds
     both directories open. Git clones into that `checkout`. The `known_hosts` lines go to `keys/known_hosts`,
     a new file that the attempt makes with `O_EXCL`. Cleanup acts only through the two held directories: it
     empties `keys`, and `checkout` unless it was published. It unlinks their entries and never truncates a
     file, so a file that another name links to keeps its data. No name of the slot is removed, and no other
     entry of it is touched. A slot with anything else in it, such as what an ended daemon or another process
     left, stays as it is, and a later attempt takes another slot.
     Publication renames `checkout` only while that name still names the attempt's own directory.
     The clone is published with a rename that never replaces what is at the destination (`renameat2` with
     `RENAME_NOREPLACE`, `renameatx_np` with `RENAME_EXCL` on macOS). Content that appeared there meanwhile answers `409`.
     A workspace path that names another directory once the clone ends answers `409`. Nothing is published.
     Git runs in a process group of its own, bounded by `Timeouts::repository_clone`. The group is killed when the
     clone ends, runs past its bound, or its request is cut off. Its leader is reaped, and the attempt waits
     `Timeouts::repository_clone_end` for the group to be gone, once. The attempt keeps the group until that
     wait is over, so a request cut off during the wait still ends the group before the staging directory goes.
     A group still there then fails the attempt, the error says so after any timeout, and the staging
     directory stays.
     The default SSH command of the clone is the daemon's `ssh_bin` with `BatchMode=yes`,
     `StrictHostKeyChecking=yes` and `UpdateHostKeys=no`: it refuses an unknown host key and writes no
     `known_hosts` file. The `known_hosts` lines of the request are trusted only by the clone and the later
     fetches of its checkout: they go to `.git/ariadne-known-hosts`, which `core.sshCommand` of the checkout names,
     with the same policy. A `GIT_SSH_COMMAND` of the host daemon is kept as it is.
     A destination that holds a checkout of the same forge repository is registered. Nothing is cloned there.
     The remote that names it must be the remote the forge is read from: `origin`, else the only remote.
     A destination that holds other content answers `409`. Nothing in that directory changes.
     A failed clone answers `502` and names its cause as rule 63 does.
     Before it publishes a clone, the host checks that the forge read from the clone names the repository.
     It registers the checkout on the base branch with that forge, and answers `201` with the `RepositoryDto`.
     A checkout it already registered on that branch reads its forge again and answers `200`.
     The new checkout then pairs by rule 26, and takes its settings and learned permissions (rule 27).
     A refused clone fails the push of the repositories (rule 25). The error names `repository <owner>/<name>` and the reason.
     The push is tried again as rule 25 says. The other repositories still take their clone and their settings.
     A host that does not know the route answers `404` or `405`. The error then tells the user to update the host.
     A local repository created while the host is `ready` reaches it through rule 24, with no restart.
     The sync never deletes a checkout or a registration on a host.
     The push of rule 63 after setup clones nothing: the sync task of the host clones what is still missing.

## Acceptance criteria

- Rule 127: `host_sync.rs::a_model_only_a_ready_host_carries_is_written_and_synced_at_once`
  proves that `local` ranks, turns off and batch-updates a model only the host
  carries, and that each write reaches the host with `host_check` set far longer
  than the test waits. `::an_id_no_daemon_carries_is_still_refused` proves the
  `404` and `400` for an id nobody carries.
  `::an_agent_only_a_ready_host_lists_takes_flags` proves the agent route.
- Rule 74a: `crates/ariadne-cli/tests/update.rs::named_install_requests_only_the_selected_ssh_hosts_release_binaries`
  proves the selected host, installation prefix, repository, version, tag, and binary-only request.
  `hosts.rs::a_release_update_rejects_a_changed_ssh_installation_before_maintenance`
  proves that a stale target selection stops before transfer or maintenance.

- Rule 119: `host_sync.rs::a_missing_forge_repository_is_cloned_into_the_host_workspace_with_its_settings`
  proves the clone on a `direct` host, its destination, the remote history with no local edit or untracked file,
  and the settings and learned permission after it.
  `ssh_forward.rs::an_ssh_host_clones_a_missing_forge_repository_through_the_forward` proves the clone on an `ssh` host.
  `host_sync.rs::a_new_local_repository_reaches_the_ready_host_with_no_restart` proves a later repository.
  `host_sync.rs::a_checkout_of_the_same_repository_at_the_destination_is_registered_and_not_cloned` proves the reuse.
  `host_sync.rs::other_content_at_the_destination_fails_the_push_and_holds_back_no_other_clone` proves the refusal,
  the unchanged directory, and the clone of another repository.
  `host_sync.rs::a_failed_clone_names_its_repository_and_is_tried_again` proves the error, the listed repository and the retry.
  `host_sync.rs::a_repository_takes_the_local_settings_by_forge_and_a_missing_one_is_listed` proves that a
  repository with no forge remote stays listed while the host is `in_sync`.
  `hosts/clone.rs::tests::a_name_that_leaves_the_workspace_is_refused` proves the destination name check.
  `host_sync.rs::a_host_whose_forge_cli_is_signed_out_of_an_enterprise_host_clones_nothing` proves the sign-in check.
  `host_sync.rs::a_symbolic_link_for_the_workspace_fails_the_push_and_nothing_is_written_through_it` proves the link refusal.
  `host_sync.rs::a_checkout_whose_origin_names_another_repository_is_not_taken` proves the remote rule of a reused checkout.
  `host_sync.rs::the_keys_of_a_clone_are_trusted_by_its_checkout_and_not_by_the_user` proves the scoped trust.
  `host_sync.rs::a_clone_cut_off_by_its_bound_ends_its_processes_and_is_tried_again` proves the end of the process group,
  no staging left, and the retry. The first clone test proves that host files at a staging-like name stay.
  `hosts/clone.rs::tests::a_failed_clone_reads_as_its_cause` proves the cause of a failed clone.
  `host_sync.rs::a_clone_whose_url_names_another_source_is_refused_before_it_starts` proves the URL check.
  `host_sync.rs::a_checkout_whose_git_rewrites_its_url_to_a_mirror_keeps_its_forge` proves the forge through a rewrite.
  `host_sync.rs::the_ssh_of_a_clone_refuses_unknown_keys_and_writes_no_known_hosts` proves the SSH policy.
  `host_sync.rs::a_workspace_replaced_during_the_clone_is_not_followed` and
  `::an_empty_directory_made_at_the_destination_during_the_clone_is_not_replaced` prove the anchored publication.
  `hosts/clone.rs::tests::an_attempt_cut_off_ends_its_processes_and_removes_its_staging` proves the cut-off request.
  `hosts/clone.rs::tests::a_staging_directory_replaced_meanwhile_is_not_removed` proves the bound removal.
  `hosts/clone.rs::tests::a_staging_slot_is_taken_only_when_free_and_empty_and_never_removed` proves the slots.
  `hosts/clone.rs::tests::a_file_put_in_a_slot_by_another_process_stays_after_cleanup` proves the cleanup bound.
  `hosts/clone.rs::tests::a_key_file_the_attempt_did_not_make_keeps_its_data` proves the exclusive key file.
  `hosts/clone.rs::tests::a_repository_named_like_a_slot_directory_is_published_across_file_systems` proves
  that the copy's directory of slots takes no destination.
  `hosts/clone.rs::tests::a_rename_across_file_systems_falls_back_to_a_copy_with_a_clean_checkout` proves the
  fallback on `EXDEV`, exact modes, links and a clean Git status, through a rename seam that answers `EXDEV`.
  `hosts/clone.rs::tests::a_workspace_moved_during_the_copy_is_not_published` proves the check after a copy.
  `hosts/clone.rs::tests::a_publication_cut_off_during_the_copy_still_publishes_whole` proves the ownership.
  `host_sync.rs::a_staging_root_that_cannot_hold_the_clone_refuses_it_and_writes_nothing` proves the staging root rule.
  `host_sync.rs::a_remote_with_several_urls_is_cloned_from_its_first` and
  `::a_checkout_whose_first_url_names_another_repository_is_not_taken` prove the first URL.

- Rules 112 and 113: `host_load::the_health_and_the_local_host_carry_the_latest_sample_of_the_machine`
  and `host_load::a_daemon_with_no_sample_gives_null_stats_and_no_hold`.
  The sample itself: `host_load::tests::a_sample_reads_the_cores_the_memory_and_the_disk_of_the_home`
  in `crates/ariadne-daemon/src/host_load.rs`. The CPU baseline of the first sample:
  `host_load::tests::the_first_sample_measures_the_cpu_from_the_baseline_not_from_boot`.
- Rule 114: `host_load::the_settings_file_holds_the_limits_and_their_defaults`,
  `host_load::tests::swap_warns_only_over_1_gb`, and
  `host_load::tests::the_default_warn_levels_are_memory_85_cpu_80_disk_20_gb_and_swap_1_gb`
  and `::the_default_hold_levels_are_memory_95_cpu_90_and_disk_5_gb`.
  The push: `host_load::a_host_reports_its_stats_and_holds_on_the_pushed_limits`,
  `hosts::sync::tests::a_push_sends_the_default_host_limits` and
  `hosts::sync::tests::only_the_default_limits_are_sent_again_without_the_field`.
- Rule 115: `host_load::tests::a_metric_leaves_hold_only_after_the_settle_time_below_its_level`.
  The CPU mean: `host_load::tests::a_cpu_hold_starts_on_the_mean_of_30_seconds_not_on_one_sample`
  `::uneven_samples_cover_30_seconds_by_their_own_intervals`
  and `::a_sample_after_a_gap_starts_no_cpu_hold`.
  The log: `host_load::tests::each_start_and_lift_of_a_hold_is_logged_with_its_metric_and_value`.
- Rule 147: `host_load::tests::the_default_agent_limit_is_half_of_the_cores_and_at_least_2`,
  `agent_starts::the_default_limit_follows_the_cores_and_0_is_no_limit` and
  `agent_starts::the_settings_file_holds_the_agent_limit`.
  The push: `host_load::a_host_reports_its_stats_and_holds_on_the_pushed_limits` and
  `hosts::sync::tests::an_older_worker_accepts_a_push_with_the_default_agent_limit`.
- Rule 116: `far_tasks::a_far_task_mirrors_the_wait_reason_its_host_reports`,
  `host_load::the_first_ready_row_carries_the_hold_of_the_answer` and
  `host_load::a_host_reports_its_stats_and_holds_on_the_pushed_limits`, which also
  proves null stats for a host that sends none and for a host that is down.
- Rule 117: `host_load::a_held_host_starts_no_new_task_until_the_hold_lifts`,
  `host_load::a_hold_between_columns_waits_without_the_watchdog_and_lifts`,
  `pull_request_babysit::a_held_host_starts_no_keeper_until_the_hold_lifts` and
  `pull_request_babysit::a_held_host_starts_no_reviewer_until_the_hold_lifts`.
- Rule 118: `crates/ariadne-cli/tests/hosts.rs::host_ls_shows_the_stats_the_worst_level_and_the_hold_of_each_host`
  and `commands::mcp::tools::tests::the_hosts_and_the_models_of_a_host_reach_the_orchestrator`.

- Admission: `far_tasks::source_references::goal_less_admission_checks_the_host_and_saves_its_workflow`.
- Rule 111: `far_tasks::source_references::a_goal_less_far_task_has_no_source_goal_and_accepts_cancel_and_retry`.
  Worker columns and gates: `remote_tasks::goal_less_remote_columns_keep_their_gates_and_can_retry`.
  No goal wake: `far_tasks::source_references::a_goal_less_far_task_wakes_no_goal_reconciliation`.
  No workflow: `remote_tasks::a_remote_task_without_a_workflow_finishes_or_fails_at_its_agent_call`.

- Rules 102 and 105: `far_tasks::source_references::new_remote_tasks_are_worker_drafts_during_source_planning`.
- Rule 102 restart: `far_tasks::source_references::reopening_the_source_store_recovers_an_unacknowledged_creation_without_a_second_worker_task`.
- Rule 102 recovery: `far_tasks::source_references::a_lost_worker_creation_response_replays_one_task_identity`.
- Rule 102 capability negotiation: `far_tasks::source_references::a_worker_with_creation_only_v1_requires_a_dependency_control_upgrade`.
- Rule 102 compatibility: `far_tasks::source_references::incompatible_workers_require_an_upgrade_without_creating_records`.
- Rule 103: `far_tasks::source_references::source_dependencies_hold_worker_authorization_until_the_plan_and_dependencies_finish`.
- Rule 103 source edits: `far_tasks::source_references::source_dependency_edits_need_no_worker_connection_or_local_staffing`.
- Rule 103 revisions and cycles: `far_tasks::source_references::source_draft_edits_advance_worker_revision_and_reject_dependency_cycles`.
- Rule 104: `far_tasks::source_references::dependency_failure_and_retry_preserve_one_authoritative_worker_draft`.
- Rules 105, 106, and 110: `far_tasks::source_references::source_sessions_history_diffs_and_usage_resolve_the_worker_identity`.
- Rule 105 session list: `far_tasks::source_references::a_goal_or_task_filter_lists_the_worker_sessions_of_far_tasks`.
- Rule 105 `host_daemon_id` of a far task row and a local task row: `far_tasks::source_references::a_far_task_row_names_the_worker_daemon_and_a_local_task_row_its_own`.
- Rule 105 `host_daemon_id` of a local session row (list entry and `SessionDto`) and of far session rows: `far_tasks::source_references::a_goal_or_task_filter_lists_the_worker_sessions_of_far_tasks`, `far_tasks::source_references::a_listed_far_session_opens_through_its_far_route_on_its_host`.
- Rule 105 far session host: `far_tasks::source_references::a_listed_far_session_opens_through_its_far_route_on_its_host`.
- Rule 105 far events: `far_tasks::source_references::far_session_and_task_events_come_from_the_worker_under_far_ids`, `far_tasks::source_references::far_events_of_another_task_goal_or_session_answer_nothing`, `far_tasks::source_references::far_events_keep_the_scope_of_the_source_task_and_goal`, `far_tasks::source_references::a_worker_session_of_another_task_is_no_far_event_source`, `far_tasks::source_references::far_events_name_a_different_worker_or_an_unreachable_one_by_error`.
- Rule 105 paging: `far_tasks::source_references::pages_and_total_cover_the_merged_local_and_far_rows`.
- Rule 105 unreachable worker: `far_tasks::source_references::a_worker_that_does_not_answer_keeps_the_local_rows_and_names_its_host`.
- Rule 105 stalled worker: `far_tasks::source_references::a_worker_that_stalls_its_answer_body_keeps_the_local_rows_and_names_its_host`.
- Rule 106 endpoint changes: `far_tasks::source_references::an_endpoint_change_preserves_the_worker_identity_and_task_reference`.
- Rule 106 ownership: `far_tasks::source_references::changing_the_host_endpoint_cannot_replace_the_recorded_execution_owner`.
- Rule 106 explicit move: `task_moves::a_far_task_moves_to_another_far_host`.
- Rule 106 retired console routes: `far_tasks::source_references::the_retired_console_routes_of_a_worker_session_are_not_forwarded`.
- Rule 106 console routing: `far_tasks::source_references::source_trajectory_stream_and_terminal_connections_reach_the_worker_session`.
- Rule 107 session updates: `far_tasks::source_references::worker_session_creation_refreshes_source_progress_without_a_usage_report`.
- Rule 107: `far_tasks::source_references::stream_loss_marks_progress_stale_until_the_current_worker_is_reconciled`.
- Rule 109 completion: `far_tasks::source_references::goal_completion_includes_referenced_remote_work`.
- Rule 109 cleanup: `far_tasks::source_references::source_cleanup_preserves_local_branches_that_share_a_worker_task_name`.
- Rule 109: `far_tasks::source_references::source_cancellation_waits_for_worker_acknowledgment_after_reconnection`,
  `::a_finished_worker_outcome_wins_a_source_cancellation_race`, and
  `::deleting_a_source_goal_keeps_coordination_until_worker_cancellation_is_acknowledged`.


- Rule 101: `remote_tasks.rs::a_remote_draft_has_context_without_a_worker_goal` proves durable worker identity.
  `::authorization_starts_one_saved_workflow_without_a_source_connection` proves execution.


- Rule 95: `far_tasks.rs::a_far_task_is_refused_on_a_host_that_is_unknown_or_not_ready`,
  `::a_far_task_is_refused_on_a_host_that_lacks_its_repository`,
  `::a_far_task_is_refused_a_model_its_host_does_not_list` and
  `::a_model_its_host_turned_off_is_the_users_choice_alone`.
- Rules 96 and 97: `far_tasks.rs::one_linked_goal_on_a_host_takes_every_far_task_of_a_goal`
  proves that nothing goes to the host while the goal plans, and that two far tasks share one
  linked goal on the host's repository. `::a_far_task_waits_until_its_dependencies_merge_on_any_host`
  proves the wait for a far and a local dependency.
  `::a_lost_answer_of_the_host_makes_no_second_goal_or_task` proves the repeated send,
  `::a_task_the_host_made_is_found_again_after_its_linked_goal_ended` proves the question
  first, and `::a_repository_set_up_later_joins_the_same_linked_goal` proves the repository
  that joins. `::a_lost_goal_answer_after_its_goal_ended_fails_the_far_task` proves the refusal
  of an ended linked goal, and `::a_linked_goal_that_ends_between_the_two_creates_fails_the_far_task`
  proves the goal that ends between the creates. `::a_send_under_way_when_the_host_leaves_writes_nothing`
  proves the send that the host leaves, and the flag that does not wait for it.
  `::a_stream_that_opens_when_the_host_leaves_does_not_hold_the_flag` proves the same for the open
  of the event stream.
- Rule 98: `far_tasks.rs::a_far_task_mirrors_the_state_its_host_reports` proves the column,
  branch, request URL, merge commit and status.
  `::a_far_task_cancelled_here_stays_cancelled_whatever_its_host_reports` proves the final state,
  live and on the read after a return.
- Rules 99 and 100: `far_tasks.rs::a_far_task_keeps_its_state_while_its_host_is_away` proves the
  kept state, `host_unreachable`, and the read on the next `ready`.
  `::a_far_task_of_a_completed_goal_is_unreachable_while_its_host_is_away` proves the flag on a
  goal that is over, the read of its final task and the kept state.
  `::a_far_task_cancelled_here_stays_cancelled_whatever_its_host_reports` proves the read of a
  cancelled task. `::a_host_back_at_the_same_endpoint_is_read_again_while_its_worker_is_busy`
  proves the return at the same endpoint, and
  `::a_read_that_answers_after_the_host_left_writes_nothing` proves the late answer.

### Discovery by the orchestrator

90. The orchestrator seat has the MCP tool `list_hosts`. It takes no parameter and gives, for each host in
    the order of `GET /v1/hosts`, the fields that spec 013 names.
    No other seat has it. The orchestrator seat's `orchestration` supplement (006 rule 21) tells the orchestrator
    to call it once for the goal.
91. `GET /v1/hosts/{host}/models` answers the model catalog of that host, as `GET /v1/models` does.
    `local` answers this daemon's catalog. A `ready` host answers its own daemon's catalog.
    An unknown name answers `404`. A host that is not `ready` answers `503`, and the message names its status.
    The MCP tool `list_models` with `host` reads this route, and the `orchestration` supplement tells the
    orchestrator to call it once for each ready host, to staff models that at least one ready host
    lists, and to omit the `host` of `create_task` unless the task must run on one host.
92. [The manual](../docs/hosts.md) tells users how a goal sends tasks to other hosts.

### Placement

128. The daemon chooses the host of a task that names none: a task of
     `POST /v1/goals/{id}/tasks`, in a linked goal too, and of `POST /v1/tasks`. It chooses
     when the task can start, not when the task is created: once the goal is `active` and the
     dependencies let the task start, the scheduler makes the task `ready` and asks for its
     host. Until then the task is a record of this daemon with `host_pending`. `local` or a
     host name pins the task at its create, with the checks of rules 95 and 111. A create with
     `origin_task_id` takes no host but `local` (001 rule 15), so it is not placed: it
     stays on the daemon that gets it. One task is placed at a time, the oldest first, and each
     placement lasts until the task has its host, so tasks that can start together count
     each other and spread over the free hosts.
     - On `local`, the task starts as any other local task.
     - On a far host, the task goes there by the handoff of a move (rules 138 and 140), with
       its id and branch. A host that does not take it is left out, and the next best one is
       tried.
     - A task that starts on the branches of its unfinished upstreams (001 rule 10) is placed
       on `local` only, where those branches are. While it waits for `local`, an upstream that
       fails or is cancelled fails it, an upstream that leaves its request column returns it to
       `pending`, and once every upstream finished it can go to any host.
     - Once a task has its host, a retry does not choose again. Rule 135 moves it.
     - An edit of the staffing gets the checks of rule 132 while the task has no host. An edit
       and a placement run one at a time. An edit that waits while the task goes to a far host
       answers `409` and changes neither copy. Each other edit makes the daemon look at the
       hosts again.
129. A host is eligible only when all of these are true: its `status` is `ready`; it is not
     `held`; it holds a checkout of the task's repository by rule 26; and it lists every
     staffed model, turned on. A far host also speaks the protocol of rule 101: it is a
     distinct `remote-tasks-v1` worker with `source-dependency-controls-v1` and
     `task-moves-v1`, and, for a task with no goal, `goal-less-tasks-v1`. For a task with
     title provenance, it also lists `task-titles-v1` (rule 145). `local` holds its
     own repositories, and lists the models of its own catalog. A model written by hand that
     no catalog lists runs only on a pinned host. A host that does not answer these reads is
     not eligible.
130. The eligible hosts rank in this order: the fewest active tasks per core; then pressure
     `ok` before `warn`; then the lowest `cpu_percent`; then the name. A host with no
     `stats` counts as one core, with a CPU use after every measured one, and a host with
     no `pressure` counts as `ok`.
131. The active tasks of a host are the tasks of this daemon that run there or are free to
     start there, pinned or not: `ready`, `in_progress`, or `pending` in an `active` goal, or
     in none, with every dependency finished. A far task is `pending` until its worker takes
     the authorization. A task that waits for its dependencies or for its plan is not one, nor
     is a task with no host yet. A task that another daemon sent here, as a worker draft or in
     a linked goal, is not one.
132. A create that no host could ever run answers `409` and makes no task: a host is left out
     for each reason of rule 129 but its hold. The message gives each host and the reason. A
     model that is not written `<agent>:<model>` answers `400` first. A held host counts,
     since its hold lifts. A task that can start while no host is eligible stays `ready` with
     `host_pending` and the reason `Waiting: no host is free for this task.`, then each host
     with its reason. A held host is named with its metrics and no values. The daemon looks
     again when a host reports that it is `ready` and not held, and on each pass of the
     scheduler. A daemon in maintenance places no new task.
133. `TaskDto.host_pending` is true while the task has no host, and `host` is then `local`
     (001 rule 18). `task_updated` publishes the task with the host it gets.
134. The daemon's `place_task` takes the repository, the staffed models, whether the task
     has no goal, its title provenance, and the hosts to leave out. It gives the chosen host, or the reason for
     each host that is not eligible.

### Moving a task

135. `POST /v1/tasks/{id}/move` with `MoveTaskRequest { host }` moves a task to another
     host and answers its `TaskDto`. `host` is `local` or a host name. An omitted `host`
     calls `place_task` (rule 134) with the task's current host left out. A task with no host
     yet is on none, so a move to any host, `local` too, pins it there. A far host that it
     gives can be another name of the task's worker. The daemon then
     leaves that host out too, and calls `place_task` again. The orchestrator
     and the user can move a task. An orchestrator session moves only a task of its own goal.
     Moves and placements run one at a time, and each move reads the task under that lock.
136. A task moves only where it has no running agent session, and only in the status
     `pending`, `ready` or `failed`. A `ready` task that waits on a held host moves too. The
     daemon refuses every other task with `409` and a reason. It also refuses with `409`: a
     task that another daemon owns, a legacy far task, a task with an `origin_task_id`, the
     task of a pull request operation, a task whose cancel waits for its worker, a task that
     moves already (before the daemon places it or
     sends a draft), a move to the host the task is on or to another host name of its worker,
     and a task of a goal that is not `planning` or `active`.
137. The new host must pass the checks of a pinned create (rules 95 and 111). An unknown host
     or model answers `400`. A host that is not eligible answers `409`. A far host must also
     list `task-moves-v1` in its protocol (rule 101), else `409` names the upgrade. A refused
     move changes nothing: the task stays on its old host, and no copy on the new host can start.
     A `409` with the error code `move_pending` is no refusal: the move waits for the old host
     (rule 139). Every refusal has another code.
138. A move to a far host sends a worker draft with `moved` in `CreateRemoteTaskRequest`: a
     new move id, the start column (009 rule 51), the task's branch and the daemon ID of the
     worker that the endpoint named. Another worker refuses the draft with `409` and makes no
     copy, and the source takes the draft only where its answer names that worker as owner. The branch is the
     stored one; a create that its worker has not acknowledged takes the branch that its
     worker names it with. The draft has no authorization, so it cannot start. The source
     records it before it sends it. A move that does not finish gives the record up, and
     the host's follower revokes the draft. A daemon start gives up the drafts of local moves
     that a stop ended. Before it sends a draft, the move revokes each copy of the task that
     the new worker still holds from an earlier move, under any host name of that worker. A
     move runs to its end also where its caller hangs up.
139. A move off a worker hands the old copy off first. In one write, the source marks the
     reference as moving, with the move's plan, and reads its authorization state as the
     mark finds it. While marked, no worker answer is cached on it, no authorization is
     claimed for it, and its controls answer `409`. Then the old worker revokes its copy with
     `POST /v1/remote-tasks/{id}/revoke`. The revoke names the worker's daemon ID, the move
     id of the copy, the move that revokes it, and the copy's `updated_at` as the source read
     it. Another worker behind the endpoint answers `409`, and the source takes an answer
     only from the worker it named. Another worker's answer refuses the first revoke of a
     move. It does not end a move that waits: that move waits for the named worker. In one write the
     worker cancels the copy, so the copy never starts after this, and the same revoke again
     answers the same. The worker leaves the copy as it is, and the move is refused, where the
     copy started, has a running agent, ended, or changed since that `updated_at`.
     - A copy with authorization, or whose authorization the source claimed, moves only where
       its worker answers the revoke. Where the revoke cannot go out, the move answers `409`.
     - A worker that answers and does not list `task-moves-v1` cannot check which worker a
       request is for, nor record a revoke of a copy it does not hold. A move off it answers
       `409` and names the upgrade.
     - A copy with none cannot start, so a move off a worker that does not answer records the
       copy as revoked. The host's follower revokes it when the host is `ready` again (rule
       100), where the host still names that worker, and ends it also where it started. A
       worker without `task-moves-v1` gets no request for the copy, not even a plain cancel:
       such a worker cannot check which worker a request is for, so a plain cancel could
       reach the task's current copy on another worker behind the endpoint. Its record stays,
       and the copy, which has no authorization, cannot start. Once the worker lists
       `task-moves-v1`, the named revoke cancels the copy. Until then the copy stays on the
       older worker, and no two hosts run the task.
     - Each record of a copy to revoke wakes the followers of the hosts when it is due. A
       follower whose revoke fails, or whose record stays, tries again after `far_retry`, on
       a link that stays open too.
     - A revoke that went out and got no answer leaves the move waiting, whatever the copy's
       authorization: the move answers `409` with the code `move_pending` and the reason, and
       the task keeps its mark and takes no change. The follower of the old host asks again when the
       host answers, and finishes or ends the move by the answer. A move of a source reference
       that a daemon stop ended waits the same way.
     A create whose send the old worker refuses after its task moved keeps the task. The
     source removes only the unacknowledged reservation of that host and worker.
     The worker records each copy that a source revoked, by its move id, also a copy it does
     not hold yet. A create of that copy that arrives late makes no copy. A revoke that names
     another move id leaves a later copy as it is.
140. Then one store write records the new owner and ends the mark. It refuses a task that
     changed since the move read it: an edit, a status or a worker answer.
     - Local to remote: a source reference replaces the local task record. The sessions,
       transitions and posts of the local record go.
     - Remote to local: a local task with the same id replaces the reference.
     - Remote to remote: the reference names the new host, its worker and the move id.
     The task keeps its id, title and its provenance, description, branch, agents, dependencies and goal. A task
     of no goal keeps its workflow. The write publishes `task_updated` with the new `host`, so
     `task ls` and the app show it. A move that does not finish ends the mark, and the task
     stays with its old worker. A swap that a cancel or a deleted goal refuses ends the move
     too, and gives its draft up; nothing waits on that refusal. From then on, the source caches only answers about the copy of
     the reference's move id, and its authorization names that move id.
141. A move back to a worker that held the task before revokes the old copy there first.
     `PUT /v1/remote-tasks/{id}` with `moved` replaces a copy from the same source that is
     `cancelled`, or `pending` with no authorization. The copy becomes a new draft with a new
     revision and new agent rows, so no session of the old copy resumes and no launch it
     spent counts. It keeps its transitions. A copy in any other status answers `409`. On the
     new host, the task is `pending` in its goal, or `ready` with no goal, and it starts by
     spec 009 rule 51.
142. The orchestrator seat has the MCP tool `move_task` (spec 013).

### Sync problems and the sync request

143. `sync.problems` lists each push that failed and that no push has
     repaired yet, not only the last one, in the order they first failed.
     Each problem has `kind`, `item`, `message`, `at` and `attempts`:
     - `kind` is `failure`.
     - `item` is the prefix of the reason, before the first `: `, for
       example `skill coding` or `repository owner/name`. A reason with no
       prefix takes the item of its push, and the whole reason is the
       message.
     - `message` is the reason after the prefix.
     - `at` is the RFC 3339 time of the last failure of the item.
     - `attempts` counts the failed pushes of the item since it last landed.
     A push of the item that lands removes its problem, and so does a push of
     the repositories for each repository it repairs, even when another
     repository in the batch fails. Refused clones each have their own problem.
     The next `host_updated` carries the shorter list, also where a sync request
     or a lost `ready` cuts the retry round of the repair. When the host is
     `in_sync`, no failure is left.
     The problems stay when the host leaves `ready` (rule 25), until a push
     repairs them. While the host is `in_sync` or `pending_restart`, each
     skill warning of rule 44 is a problem too: `kind` `warning`, `item`
     `skill NAME`, the warning as `message`, the time the warning appeared as
     `at`, and `attempts` 0. Each `blocked` agent (043, rule 59) is such a
     problem too, with the item `agent ID` and the cause as `message`. A sync
     request keeps warnings for matching skills
     and preserves their times. `last_in_sync_at` is the RFC 3339 time of the
     last change of `state` to `in_sync`, or null where none occurred. It
     stays when the host leaves `ready`. `next_retry_at` is the RFC 3339 time
     of the next retry of rule 25 while `state` is `failed`, else null.
     `error` keeps its value of rule 25, so `ariadne host ls` and the MCP tool
     `list_hosts` do not change.
144. `POST /v1/hosts/{name}/sync` takes no body. For a `ready` host it stops
     the push under way, starts the push of rule 23 at once and puts the
     wait of rule 25 back to `host_sync_retry`. It answers `202` with the
     `HostDto` once that push has started. The name `local` answers `400`,
     an unknown name `404`, and a host that is not `ready` answers `409` with
     the code `host_not_ready` and a message that names its status, each in
     the error envelope. A sync makes no change to `problems`: a push of the
     item repairs it as rule 143 states. The OpenAPI document carries the
     route and the error envelope for each refusal.

145. A source daemon sends the provisional title and its provenance in the
     standalone task draft. A worker advertises support as `task-titles-v1`.
     Moves preserve the session that received the first briefing. The
     new host can then skip the naming instruction. The worker owns title
     replacement. Its `task_updated` event updates the source reference
     and publishes the change on the source daemon too.

## Acceptance criteria

- Rule 145: `titles.rs::a_worker_agent_title_reaches_both_daemons_without_changing_the_branch`,
  `titles.rs::moving_a_briefed_task_home_preserves_its_naming_session`.
- Rule 143, every failure with its item, message, time and attempts, the
  repair in the next `host_updated`, `error` unchanged and the two times
  (`host_sync.rs::every_failed_push_is_a_problem_until_a_push_repairs_it`).
- Rule 143, the problems of a host that leaves `ready`
  (`host_sync.rs::the_problems_of_a_host_that_leaves_ready_stay_until_a_push_repairs_them`).
- Rule 143, a skill warning as a problem
  (`host_sync.rs::external_markdown_links_warn_without_copying_external_files`).
- Rule 143, a repair in a retry round that a sync request cuts
  (`host_sync.rs::a_sync_request_during_a_retry_drops_the_problem_the_retry_repaired`).
- Rule 143, one problem per refused clone
  (`host_sync.rs::each_refused_clone_has_its_own_problem`).
- Rule 143, an individual repair in a repository batch
  (`host_sync.rs::a_repository_batch_clears_a_repaired_problem_while_another_stays`).
- Rule 143, warnings for matching skills after a sync request
  (`host_sync.rs::a_sync_request_keeps_warnings_for_matching_skills`).
- Rule 143, no warning on a host that left `ready`, and no new
  `last_in_sync_at` from a late publish
  (`host_sync.rs::a_host_that_leaves_ready_lists_no_warning`,
  `hosts.rs::tests::a_late_sync_publish_leaves_a_host_that_is_down_pending`).
- Rule 143, a blocked agent as a problem
  (`agent_set_sync.rs::a_blocked_agent_warns_and_a_failed_one_fails_the_host`).
- Rule 144, the push at once
  (`host_sync.rs::a_sync_request_pushes_everything_at_once`).
- Rule 144, the backoff reset
  (`host_sync.rs::a_sync_request_resets_the_retry_backoff`).
- Rule 144, the refusals
  (`host_sync.rs::the_sync_route_refuses_local_an_unknown_host_and_one_not_ready`).
- Rules 143 and 144, the OpenAPI document
  (`host_sync.rs::openapi_carries_the_sync_route_and_the_problems`,
  `hosts.rs::openapi_carries_the_route_the_dto_and_the_event`).
- Rule 90: `crates/ariadne-cli/src/commands/mcp/tools.rs::the_hosts_and_the_models_of_a_host_reach_the_orchestrator`
  proves the fields and the order, and `mcp.rs::every_seat_has_the_tools_its_playbook_names_and_no_others` proves the seat.
  `crates/ariadne-store/src/skill_tests/operate.rs::the_orchestration_skill_leaves_the_host_of_a_task_to_the_daemon` proves the supplement text.
- Rule 91: `host_queries.rs::a_host_serves_its_models_and_an_unknown_or_unready_one_is_refused` proves the three answers.
  `tools.rs::the_hosts_and_the_models_of_a_host_reach_the_orchestrator` proves the tool reads the route.
- Rule 92: `docs/hosts.md` is the page.
- Rule 128: `placement.rs::a_task_with_no_host_goes_to_the_host_with_the_fewest_active_tasks`,
  `::a_batch_made_while_a_host_settles_spreads_once_both_are_free`,
  `::a_task_gets_its_host_when_its_dependencies_finish`,
  `::a_task_that_starts_on_an_upstream_branch_runs_where_the_branch_is`,
  `::a_named_host_pins_the_task`, `::a_task_with_no_goal_and_no_host_is_placed_too`,
  `::a_linked_goal_places_each_task_but_the_one_with_an_origin_task`,
  `::creates_that_arrive_together_spread_over_the_hosts`,
  `::an_edit_to_a_model_that_no_host_runs_is_refused_before_the_task_has_a_host`,
  `::an_edit_that_meets_the_send_of_its_task_never_changes_one_copy_alone`,
  `::an_edit_of_a_task_that_waits_for_a_host_looks_at_the_hosts_again`,
  `::a_task_that_waits_for_its_host_fails_when_its_upstream_is_cancelled`,
  `::a_task_that_waits_for_its_host_looks_again_when_its_upstream_finishes`,
  `::a_task_whose_upstream_went_back_waits_again_and_gets_no_host`.
- Rule 129: `placement.rs::a_held_host_gets_no_task`,
  `::a_host_with_no_checkout_of_the_repository_gets_no_task`,
  `::a_host_that_turned_a_staffed_model_off_gets_no_task`,
  `::a_task_that_no_host_can_run_is_refused_with_each_reason`,
  `::a_host_without_the_remote_task_protocol_gets_no_task`,
  `::a_host_that_takes_no_goal_less_task_gets_only_tasks_of_a_goal`,
  `::a_host_that_takes_no_daemon_title_gets_only_titled_tasks`.
- Rule 130: `placement.rs::a_host_under_pressure_still_gets_a_task_with_fewer_per_core`,
  `crates/ariadne-daemon/src/http/placement.rs::a_host_that_warns_with_fewer_tasks_per_core_ranks_before_a_calm_one`,
  `::a_calm_host_ranks_before_a_warning_one_with_equal_tasks_per_core`,
  `::the_fewest_active_tasks_per_core_rank_before_the_cpu_use`,
  `::the_lowest_cpu_use_breaks_a_tie_and_then_the_name`.
- Rule 131: `placement.rs::a_task_with_no_host_goes_to_the_host_with_the_fewest_active_tasks`,
  `::a_task_that_waits_for_dependencies_does_not_count_on_its_host`.
- Rule 132: `placement.rs::a_task_that_no_host_can_run_is_refused_with_each_reason`,
  `::a_refusal_names_the_host_whose_own_error_does_not`,
  `::a_task_waits_with_a_reason_while_every_host_is_held`.
- Rule 133: `placement.rs::a_task_with_no_goal_and_no_host_is_placed_too`,
  `crates/ariadne-cli/src/commands/mcp/tools.rs::a_created_task_answers_its_standing_and_its_staffing`.
- Rule 134: `placement.rs::placement_leaves_out_the_excluded_hosts`.
- Rule 135: `task_moves.rs::a_local_task_moves_to_a_far_host_with_its_id_ticket_agents_and_dependencies`,
  `::an_omitted_host_places_the_task_on_another_host`,
  `placement.rs::a_move_gives_a_task_with_no_host_the_host_it_names`.
  `task_moves.rs::an_omitted_host_skips_a_worker_without_task_moves`,
  `::an_omitted_host_skips_a_worker_without_task_titles` and
  `::an_omitted_host_skips_another_name_of_the_same_worker` prove the hosts that placement skips.
- Rule 136: `task_moves.rs::a_task_in_another_status_cannot_move`,
  `::a_ready_task_that_waits_on_a_held_host_moves`,
  `::a_move_to_another_name_of_the_same_worker_is_refused`.
  `task_moves.rs::a_task_that_moves_already_takes_no_second_move` proves the waiting move.
- Rule 137: `task_moves.rs::a_move_the_new_host_cannot_take_is_refused_and_changes_nothing`,
  `::an_authorized_copy_does_not_move_off_a_host_that_does_not_answer` (code `conflict`) and
  `::a_lost_revoke_answer_waits_also_for_a_copy_with_no_authorization` (code `move_pending`).
- Rule 138: `task_moves.rs::a_draft_whose_answer_is_lost_is_revoked`,
  `::a_renamed_task_keeps_its_branch_on_every_host`,
  `::an_unacknowledged_create_moves_with_its_branch`,
  `::a_draft_for_another_worker_than_the_endpoint_holds_makes_no_copy`,
  `::an_abandoned_draft_is_revoked_before_a_draft_under_another_name`,
  `crates/ariadne-store/tests/store.rs::a_move_that_a_stop_ended_waits_for_its_host_or_gives_up_its_draft`.
- Rule 139: `task_moves.rs::a_far_task_moves_to_this_daemon_and_its_copy_on_the_host_is_cancelled`,
  `::a_move_off_an_unreachable_host_revokes_its_copy_until_the_host_answers`,
  `::an_authorized_copy_does_not_move_off_a_host_that_does_not_answer`,
  `::a_copy_that_started_on_its_worker_is_not_revoked_and_does_not_move`,
  `::an_authorization_under_way_never_starts_a_revoked_copy`,
  `::a_claimed_authorization_keeps_the_copy_on_a_host_that_does_not_answer`,
  `::a_lost_revoke_answer_leaves_the_move_to_the_follower_of_the_host`,
  `::a_change_on_the_worker_during_the_move_refuses_it`,
  `::a_late_create_of_a_revoked_copy_makes_no_copy`,
  `::a_lost_revoke_answer_waits_also_for_a_copy_with_no_authorization`,
  `::a_lost_changed_answer_ends_the_move_and_keeps_the_change`,
  `::an_older_worker_keeps_the_record_until_it_can_revoke`,
  `::a_revoke_for_another_worker_is_refused`,
  `::a_draft_is_revoked_when_its_first_cleanup_fails`,
  `crates/ariadne-store/tests/store.rs::a_revoked_copy_of_a_moved_task_never_gets_authorization`.
  `task_moves.rs::a_refused_create_that_arrives_after_a_move_keeps_the_moved_task` proves the late refusal.
  `task_moves.rs::another_workers_refusal_keeps_a_waiting_move` proves the other worker.
- Rule 140: `task_moves.rs::a_local_task_moves_to_a_far_host_with_its_id_ticket_agents_and_dependencies`,
  `::a_far_task_moves_to_another_far_host`, `::an_edit_during_the_move_refuses_the_move`,
  `::a_goal_deleted_during_the_move_ends_it`.
- Rule 141: `task_moves.rs::a_task_moves_back_to_a_host_that_ran_it_before`,
  `::a_late_revoke_of_an_earlier_copy_leaves_the_copy_of_a_return_alone`,
  `::a_task_moved_twice_before_it_starts_keeps_its_start_column`.
- Rule 142: `crates/ariadne-cli/src/commands/mcp/tools.rs::a_moved_task_answers_its_new_host`,
  `mcp.rs::every_seat_has_the_tools_its_playbook_names_and_no_others`.

- Rule 46: `hosts.rs::daemon_version_installs_the_recorded_release_of_a_release_daemon` proves SSH-only review and setup.
  Release builds verify their own repository and version tag before installation.
  `hosts.rs::release_setup_requires_workflow_and_tag_verification_before_transfer` preserves explicit release checks.
  `hosts.rs::tools_only_updates_preserve_worker_binaries` proves that omitted update sources preserve programs.
- Rule 46a: `hosts.rs::a_source_build_daemon_builds_its_commit_on_the_new_machine` proves the packed commit,
  the plan groups, rustup in the home, the release build, the titled steps, and no administrator command.
  `hosts.rs::a_source_build_is_refused_before_transfer_without_its_checkout_or_commit` proves both refusals.
  `hosts.rs::a_missing_compiler_is_manual_and_a_retry_does_not_build_the_same_commit_again` proves
  the manual compiler, the `incomplete` state, the resume, and the reused build.
  `hosts.rs::flaky::an_update_from_a_source_build_daemon_builds_before_it_holds_maintenance` proves rule 71's build path.
  The shared SSH log reader failed and passed on e8fb8850.
  Its cause remains unresolved, so the existing marker permits two retries.
  `hosts.rs::a_compiler_that_cannot_build_with_the_c_headers_is_a_manual_item` proves the compile and link check.
  `hosts.rs::an_unusable_cargo_without_curl_needs_curl_and_a_resume_installs_rust` proves the Cargo check,
  the manual curl item, and the resume.


- Rules 79 and 80: hosts.rs::saved_setups_are_listed_without_credentials_and_only_a_stopped_one_is_discarded proves the list, the refusals, the untouched worker and the fresh restart.
- Rule 81: crates/ariadne-cli/tests/hosts.rs::host_setups_lists_saved_operations_and_host_discard_deletes_one proves both commands.

- Rules 70 and 73: hosts.rs::unsupported_tools_can_be_removed_on_retry_without_reinstalling_binaries and
  hosts.rs::invalid_binary_sources_can_change_on_retry prove both review recovery cases.
- Rule 70: hosts.rs::revised_binary_sources_invalidate_the_install_checkpoint proves source-dependent checkpoint invalidation.
- Rule 72: hosts.rs::an_update_leaves_the_agent_packages_of_an_earlier_setup proves that an update upgrades the provider CLI alone.
- Rule 70: hosts.rs::tools_only_updates_preserve_worker_binaries proves independent tool selection.
- Rules 70 and 74: hosts.rs::updates_use_saved_ssh_and_allow_binary_only_selection proves saved SSH and binary-only updates.
- Rule 73: hosts.rs::failed_updates_keep_maintenance_when_worker_health_fails proves failed health recovery.
- Rule 49: hosts.rs::an_update_stops_a_daemon_outside_the_service_before_it_restarts_the_service proves the stray stop.
- Rule 49: hosts.rs::an_update_fails_its_health_check_while_a_daemon_outside_the_service_answers proves the pid check.
- Rule 49: `ariadne-cli` hosts.rs::daemon_status_gives_the_pid_of_the_daemon_that_answered proves the status pid.
- Rule 73: hosts.rs::unsupported_current_workers_fail_before_binary_transfer and
  hosts.rs::unsupported_replacements_fail_before_installation_or_maintenance prove compatibility refusal.
- Rule 71: crates/ariadne-cli/tests/hosts.rs::maintenance_cli_reads_and_changes_the_selected_worker_hold proves maintenance without curl.
- Rule 74: host-setups.test.tsx::sends tools alone when the programs are not selected, and says why it waits when nothing is proves desktop independence.
- Rules 70–73: hosts.rs::updates_wait_for_idle_and_retry_without_replacing_installed_binaries proves idle waiting, selected upgrades, checkpoints, failure, and retry.
- Rules 71–73: portable_config.rs::explicit_updates_hold_new_tasks_until_maintenance_ends proves admission and continuing tasks.
- Rule 71: portable_config.rs::explicit_maintenance_survives_restart_and_restores_admission proves the durable hold.
- Rules 71 and 73: portable_config.rs::releasing_update_maintenance_preserves_a_pending_configuration_drain proves safe release during configuration changes.
- Rule 74: crates/ariadne-cli/tests/hosts.rs::worker_update_and_status_show_each_completed_step_and_failure proves command routing and progress.
- Rule 74: host-setups.test.tsx::updates a machine with no name or SSH input, the programs of this machine and the saved tools selected proves desktop selection.

- Rule 63: `hosts.rs::setup_accepts_selected_repository_destinations` and
  `hosts.rs::selected_repositories_clone_only_committed_files_and_retry_registration` prove clone and retry;
  the SSH fixture runs ordinary setup and clone commands directly in its shell;
  the registration test waits on setup states;
  `hosts.rs::selected_repositories_reuse_an_existing_worker_checkout` proves checkout reuse independently;
  `hosts.rs::setup_rejects_unsafe_repository_destinations_before_starting` proves request validation.
  `hosts.rs::repository_setup_preserves_an_unrelated_existing_destination` and `::repository_setup_preserves_an_empty_existing_destination` prove preservation of unrelated directories, including empty directories.
  `hosts.rs::repository_setup_reports_a_missing_source_remote` proves the missing-remote step failure.
  `hosts.rs::repository_setup_reports_worker_git_authentication_failure` proves failure after a worker receives an HTTP authentication challenge.
  `hosts.rs::repository_setup_copies_this_machines_host_key_to_the_worker` proves the host key copy, the untrusted-key failure, the retry and the repository name in step titles.
  `hosts/clone.rs::tests` proves which remotes are SSH, the `known_hosts` lookup name, and that a failure never shows URL credentials.
  `add-machine.test.tsx` proves selection and destination editing.
  `hosts.rs::worker_setup_and_status_show_each_completed_step_and_failure` proves CLI selection and progress.

- Rules 1 and 56, persistence: `crates/ariadne-store/tests/store.rs::host_rows_survive_reopening_and_keep_local_color`.
- Rule 56, the event of a load sample: `host_load.rs::a_sample_publishes_the_local_host_with_its_color`.
- Rules 1–3, 6, and 56–60: `hosts.rs::host_routes_persist_nullable_overrides_and_publish_full_rows`,
  `::host_routes_refuse_invalid_fields_duplicates_and_unknown_names`,
  `::local_rejects_an_endpoint_even_when_null`,
  `::host_routes_refuse_invalid_icon_names`.
- Rule 56, setup and fleet:
  `hosts.rs::skipped_failed_tool_and_sign_in_steps_let_setup_complete_and_connect_the_machine`,
  `fleet_state.rs::a_ready_host_gets_the_fleet_state_of_its_source`.
- Rule 1, configuration: `hosts.rs::a_bad_host_is_refused_by_name_at_startup_and_by_check_config`,
  `::even_an_empty_hosts_table_is_refused`.
- Rules 4 and 5: `hosts.rs::a_daemon_without_hosts_lists_only_local`,
  `::stored_hosts_follow_local_in_insertion_order`,
  `::reconnecting_the_first_host_preserves_database_insertion_order`.
- Rules 58 and 59: `host_health.rs::editing_and_deleting_a_host_stop_its_old_health_checks`,
  `ssh_forward.rs::changing_a_remote_replaces_the_forward_and_keeps_its_colour`,
  `::deleting_a_host_ends_its_forward`.
- Rule 62: `crates/ariadne-cli/tests/hosts.rs::host_add_posts_the_host_and_prints_its_row`,
  `::host_edit_patches_only_the_given_fields_and_null_clears`,
  `::host_rm_deletes_the_host_and_prints_its_name`.
- Rule 61: `ui/scripts/host-events.test.mjs::closes a deleted host stream and removes its cache only from local events`.
- A default built-in skill resets the host document
  (`host_sync.rs::a_default_built_in_skill_resets_the_host_document`); a refused
  reset falls back to the document push
  (`host_sync.rs::a_refused_skill_reset_falls_back_to_the_document_push`); an edited
  built-in pushes its document (`host_sync.rs::an_edited_built_in_skill_pushes_its_document`).
- An incompatible skill API reports the upgrade and recovers: `host_sync.rs::incompatible_skill_api_reports_upgrade_and_recovers`.

- Hosts keep file order and an unknown key is refused by name
  (`endpoint.rs::hosts_keep_the_order_of_the_file`,
  `::an_unknown_key_in_a_host_is_refused_by_name`,
  `::a_host_without_an_endpoint_is_refused`).
- Rules 2 and 3 hold at startup and in `--check-config`
  (`hosts.rs::a_bad_host_is_refused_by_name_at_startup_and_by_check_config`,
  `::good_hosts_pass_check_config`).
- Rules 4 and 5
  (`hosts.rs::a_daemon_without_hosts_lists_only_local`,
  `::configured_hosts_follow_local_in_file_order`).
- Rule 11, no answer through the forward
  (`host_health.rs::a_forward_whose_far_daemon_does_not_answer_is_down_and_starts_again`).
- Rules 13 and 30, shutdown
  (`host_health.rs::shutdown_ends_the_checks_of_a_direct_host`,
  `ssh_forward.rs::shutdown_ends_every_ssh_child`).
- Rule 30
  (`host_health.rs::a_direct_host_is_ready_while_it_answers_and_down_while_it_does_not`,
  `::a_ready_forward_that_stops_answering_loses_its_forward_and_starts_again`).
- Rules 31 and 32
  (`host_health.rs::a_direct_host_that_does_not_answer_is_down_and_ready_once_it_answers`,
  `::a_direct_host_is_ready_while_it_answers_and_down_while_it_does_not`).
- Rule 33
  (`host_health.rs::a_direct_host_on_a_socket_path_is_checked_through_the_socket`).
- Rule 34
  (`host_health.rs::a_direct_host_is_ready_while_it_answers_and_down_while_it_does_not`,
  `host_sync.rs::each_change_of_the_sync_publishes_one_host_updated`,
  `host_sync.rs::sync_stops_blocked_and_queued_pushes_until_the_host_recovers`).
- Rule 6, CLI event display: `commands/events.rs::a_deleted_host_frame_names_the_removed_host`.
- Rule 7 (`hosts.rs::openapi_carries_the_route_the_dto_and_the_event`).
- Rules 8 and 9 (`ssh_forward.rs::help_and_check_config_list_ssh_bin`).
- Rule 10 (`ssh_forward.rs::a_host_with_no_remote_forwards_to_the_far_users_own_socket`,
  `::a_host_with_a_remote_forwards_to_it_and_asks_for_no_home`,
  `::a_home_call_that_fails_makes_the_host_down_with_its_last_stderr_line`,
  `::an_empty_home_makes_the_host_down`,
  `::a_relative_home_makes_the_host_down`,
  `::a_home_call_past_its_bound_is_down_and_its_process_ends`,
  `::a_reconnect_ends_a_home_call_under_way`,
  `::shutdown_ends_a_home_call_under_way`,
  `portable_config.rs::an_idle_worker_restarts_with_an_open_event_stream`,
  `::a_home_call_that_exits_keeps_a_long_last_stderr_line_whole`,
  `::a_home_call_past_its_bound_keeps_a_long_unended_stderr_line_whole`,
  `src/hosts.rs::a_forward_names_the_user_the_port_and_the_remote`,
  `::a_forward_without_user_or_port_names_the_host_alone`,
  `ssh_forward.rs::a_forward_to_a_socket_path_comes_up_and_goes_down`,
  `::a_forward_to_a_tcp_port_comes_up_and_goes_down`).
- Rules 6, 11 and 12
  (`ssh_forward.rs::a_forward_to_a_socket_path_comes_up_and_goes_down`,
  `::an_exited_forward_is_down_with_its_last_stderr_line_and_starts_again`,
  `::a_signalled_forward_reports_ssh_stderr_without_guard_diagnostics`,
  `::an_unanswered_forward_names_the_far_daemon_and_ssh_last_line`).
- Rule 13 (`ssh_forward.rs::shutdown_ends_every_ssh_child`).
- Rule 14 (`ssh_forward.rs::an_event_stream_and_a_post_both_cross_a_ready_forward`).
- Rules 4, 7 and 22 (`hosts.rs::a_daemon_without_hosts_lists_only_local`,
  `::stored_hosts_follow_local_in_insertion_order`,
  `::openapi_carries_the_route_the_dto_and_the_event`).
- Rules 23, 27 and 28
  (`host_sync.rs::a_ready_host_takes_every_item_and_keeps_its_own`).
- Rule 24
  (`host_sync.rs::each_later_change_reaches_the_host_and_a_delete_removes_it`).
- Rule 25
  (`host_sync.rs::a_queued_skill_deletion_reaches_the_host_after_recovery`,
  `::an_interrupted_skill_deletion_reaches_the_host_after_recovery`,
  `::a_recreated_skill_supersedes_its_queued_deletion_after_recovery`,
  `::a_refused_push_holds_back_no_later_change`,
  `::a_refused_repository_holds_back_no_other_repository`,
  `::a_newer_push_of_an_item_ends_its_older_failed_push`,
  `ssh_forward.rs::a_forward_to_a_socket_path_comes_up_and_goes_down`).
- Rule 25, a skill deleted before its push ends
  (`host_sync.rs::a_skill_deleted_during_its_push_is_no_problem`).
- Rule 25, the status and the sync of a host that leaves `ready`
  (`host_sync.rs::the_problems_of_a_host_that_leaves_ready_stay_until_a_push_repairs_them`,
  `crates/ariadne-daemon/src/hosts.rs::a_late_sync_publish_leaves_a_host_that_is_down_pending`).
- Rules 120 and 124
  (`host_sync.rs::model_ranks_and_disabled_models_follow_local_and_leave_host_only_ones`,
  `::a_refused_model_push_fails_the_host_and_is_tried_again`,
  `::a_cleared_rank_and_an_enabled_model_reach_the_host_after_recovery`).
- Rule 121
  (`host_sync.rs::dashboards_follow_local_and_leave_host_only_ones`).
- Rule 64, `ai_failure_diagnosis`
  (`host_sync.rs::ai_failure_diagnosis_reaches_the_host_and_applies_there`).
- Rules 26 and 122
  (`host_sync.rs::a_repository_takes_the_webhook_switch_and_the_poll_interval`).
- Rule 123
  (`host_sync.rs::the_tunnel_switch_reaches_the_host_without_a_channel`).
- Rule 146: `host_sync.rs::the_full_push_sends_the_settings_in_the_stated_order`,
  `::a_host_without_the_decision_model_route_takes_the_other_settings`,
  `::a_host_with_a_digest_that_predates_the_default_reaches_in_sync`,
  and `::the_default_reaches_the_host_and_the_digest_repairs_its_drift`.
- Rule 145: `host_sync.rs::ai_gateways_follow_local_with_their_keys_and_leave_host_only_ones`
  and `::a_gateway_key_changed_on_the_host_is_repaired_from_the_digest`.
- Rule 145a: `host_sync.rs::the_coding_models_reach_the_host_and_the_digest_repairs_their_drift`
  and `::a_host_that_lacks_the_coding_models_route_takes_the_other_settings`.
- Rule 125: the host opens its own channel and registers its own hook and secret,
  and the payload holds the switch alone
  (`tunnel.rs::a_host_with_the_tunnel_on_opens_its_own_channel_and_registers_its_own_hook`).
- Rule 23, the order of the full push
  (`host_sync.rs::the_full_push_sends_the_settings_in_the_stated_order`).
- Rule 126 (`hosts.rs::tests::every_command_declares_one_kind`,
  `::a_tunnel_switch_is_a_synced_setting_and_the_bare_tunnel_a_read`).
- Rule 26
  (`host_sync.rs::a_repository_takes_the_local_settings_by_forge_and_a_missing_one_is_listed`,
  `src/hosts/sync.rs::a_repository_pairs_by_forge_and_prefers_its_own_base_branch`,
  `::a_forge_repository_on_another_branch_pairs_once`).
- Rule 27
  (`host_sync.rs::a_ready_host_takes_every_item_and_keeps_its_own`,
  `::each_later_change_reaches_the_host_and_a_delete_removes_it`,
  `::a_learned_permission_without_a_checkout_on_the_host_is_counted_as_skipped`;
  the route is spec 022, rule 21).
- Rules 6 and 22
  (`host_sync.rs::each_change_of_the_sync_publishes_one_host_updated`,
  `host_sync.rs::sync_stops_blocked_and_queued_pushes_until_the_host_recovers`).
- Rule 28: the five values reach the host after the gateway, a cleared model
  too (`host_sync.rs::the_whole_ai_choice_reaches_the_host_after_its_gateway`),
  and a refused choice is reported and tried again
  (`host_sync.rs::a_host_that_refuses_the_ai_choice_reports_it_and_is_tried_again`).
  A host that is on takes a choice that cannot answer there
  (`host_sync.rs::a_host_that_is_on_takes_a_selection_cleared_with_no_default`,
  `::a_host_that_is_on_takes_a_clear_to_a_default_that_cannot_answer`).

- Rule 17
  (`host_queries.rs::a_named_host_answers_from_its_own_daemon_and_local_from_this_one`,
  `::an_unknown_host_is_404_and_a_host_that_is_not_ready_is_503`).
- Rules 18 and 19
  (`host_queries.rs::all_merges_every_ready_host_with_a_host_label_and_lists_failures`,
  `::all_labels_streams_series_and_label_values_with_the_host`,
  `::a_query_every_host_refuses_answers_its_400`,
  `::all_keeps_the_flat_shape_of_the_index_stats`,
  `::all_keeps_the_warnings_on_a_parsed_query`). For PromQL: one evaluation
  over every host, `by` and `without`, a scalar and money
  (`::all_evaluates_a_query_once_over_the_series_of_every_host`), a range
  (`::all_evaluates_a_form_posted_range_query_over_every_host`), the `host`
  matchers
  (`::a_host_matcher_picks_the_hosts_to_read_and_stays_off_the_request`), the
  moved label
  (`::all_moves_a_host_label_to_exported_host_before_it_evaluates`), the check
  before a read (`::a_bad_query_on_all_is_refused_before_a_host_is_read`), an
  older daemon (`::all_skips_a_daemon_without_series_data_and_warns`), and the
  series route
  (`::series_data_answers_the_points_and_rollups_of_the_named_series`) with
  infinite values
  (`::an_infinite_sample_or_rollup_of_a_host_reaches_the_query`), exact ones
  (`::a_host_sends_each_value_exactly_as_it_stores_it`) and its bounds
  (`::all_reads_the_samples_before_the_epoch_and_no_later_one`), the quarter
  rows of a host
  (`::xincrease_on_all_reads_the_quarter_rows_of_another_host`) and a series
  from a daemon with none
  (`promql.rs::tests::a_series_from_a_daemon_with_no_quarter_rows_still_reads`). A series
  with no quarter rows sends no `quartered`
  (`promql.rs::tests::a_series_with_no_quarter_rows_sends_no_quartered`). A step past
  the end ends the range
  (`::all_ends_a_range_whose_step_is_longer_than_time_itself`).
- Rule 20 (`tests/hosts.rs::query_host_all_reads_the_merged_answer_and_prints_a_host_column`,
  `commands/query.rs::tests::a_host_moves_the_route_under_the_hosts_prefix`,
  `::host_all_puts_the_host_column_first`,
  `tests/hosts.rs::query_on_an_unknown_or_unready_host_is_a_usage_error`).
- Rule 21 (`host_queries.rs::openapi_carries_the_host_query_routes`).
- Rule 35
  (`host_reconnect.rs::local_is_400_and_an_unknown_name_is_404_in_the_error_envelope`,
  `::a_direct_host_takes_one_check_and_its_status_follows_the_answer`).
- Rules 36 and 41
  (`host_reconnect.rs::a_down_forward_starts_again_at_once_and_waits_the_first_backoff_after`,
  `hosts.rs::tests::a_reset_backoff_waits_the_first_value_again_and_the_cap_holds`,
  `hosts.rs::tests::a_reconnect_cuts_the_backoff_and_the_wait_after_it_is_the_first_again`).
- Rules 11 and 37
  (`host_reconnect.rs::a_connecting_forward_loses_its_try_and_starts_a_new_one_at_once`,
  `::each_reconnect_reaps_the_previous_forward_before_answering`,
  `host_health.rs::cleanup_retries_keep_a_zombie_group_owned_until_it_disappears`,
  `::a_zombie_reaped_before_the_deadline_reports_only_down`).
- Rule 38
  (`host_reconnect.rs::a_ready_forward_takes_one_check_and_a_good_answer_cuts_no_stream`).
- Rules 39 and 41
  (`host_reconnect.rs::a_ready_forward_whose_check_fails_is_down_and_starts_again_at_once`).
- Rules 40 and 41
  (`host_reconnect.rs::a_direct_host_takes_one_check_and_its_status_follows_the_answer`).
- Rule 42 (`host_reconnect.rs::openapi_carries_the_reconnect_route`).

- Rules 43 and 44: `hosts.rs::setup_rejects_reserved_names_and_keeps_unknown_operations_absent`.
- Rules 45 and 46: `hosts.rs::setup_checks_linux_x86_64_before_it_transfers_a_binary`,
  `hosts.rs::setup_checks_linux_arm64_before_it_transfers_a_binary`,
  `hosts.rs::setup_checks_macos_x86_64_before_it_transfers_a_binary`,
  `hosts.rs::setup_checks_macos_arm64_before_it_transfers_a_binary`.
- Rule 45: `hosts.rs::release_setup_requires_workflow_and_tag_verification_before_transfer`.
- Rules 46–48: `hosts.rs::setup_preserves_installation_after_service_failure_and_retries_safely`.
- Rule 46, relay persistence: `hosts.rs::setup_uses_the_ssh_path_when_the_login_shell_fails_or_returns_no_path`.
- Rule 46, banners: `hosts.rs::setup_ignores_login_banners_with_a_newline_in_service_paths`,
  `hosts.rs::setup_ignores_login_banners_without_a_newline_in_service_paths`.
- Rule 46, control characters: `hosts.rs::setup_rejects_control_characters_in_remote_path_before_transfer`.
- Rule 46, shell fallback: `hosts.rs::setup_uses_the_ssh_path_when_the_login_shell_fails_or_returns_no_path`.
- Rules 47 and 48, PATH order: `hosts.rs::setup_reads_the_interactive_shell_path_first_and_falls_back_in_order`.
- Rule 48, real bash, zsh and sh without a terminal: `setup.rs::tests::the_path_probe_reads_the_path_of_real_shells_without_a_terminal`.
- Rule 47, a command that exists but does not run: `hosts.rs::inspection_lists_the_installed_agents_of_the_source` and the last case of `hosts.rs::a_failed_agent_step_names_what_is_missing`.
- Rule 48, control characters of the interactive PATH: `hosts.rs::setup_rejects_a_control_character_in_the_interactive_shell_path`.
- Rule 47, runtimes and provider CLIs on the PATH: `hosts.rs::inspection_finds_runtimes_and_provider_clis_on_the_interactive_shell_path`.
- Rule 47, reuse of items installed by hand: `hosts.rs::a_runtime_that_was_present_shows_as_already_present`.
- Rule 47, what a failed agent step names: `hosts.rs::a_failed_agent_step_names_what_is_missing`.
- Rule 47, an update reuses runtimes without Homebrew: `hosts.rs::an_update_reuses_hand_installed_node_and_npm_without_homebrew`, `hosts.rs::an_update_reuses_a_hand_installed_uv_without_homebrew` `hosts.rs::an_update_installs_no_second_runtime_beside_a_hand_installed_one` and `hosts.rs::an_update_names_the_runtime_that_homebrew_did_not_provide`.
- Rule 47, Node.js installs from the nodejs.org LTS archive into `~/.local` without Homebrew (criteria 2, 6): `hosts.rs::setup_installs_the_node_js_lts_archive_into_the_home_when_no_homebrew_exists`.
  The fixture serves a tar archive with links to shared programs. The worker
  still downloads, checks and extracts the archive.
- Rule 47, a bad checksum leaves no file under `~/.local` (criterion 3): `hosts.rs::a_node_js_archive_that_fails_its_checksum_installs_nothing`.
- Rule 47, a failed download installs nothing and names the download (criterion 3): `hosts.rs::a_failed_node_js_download_installs_nothing_and_names_the_download` and `hosts.rs::a_failed_uv_download_names_astral_sh`.
- Rule 47, uv installs with the astral.sh installer into `~/.local/bin` (criterion 4): `hosts.rs::setup_installs_uv_with_the_standalone_installer_when_no_homebrew_exists`.
- Rule 47, a user-owned Homebrew comes first (criterion 1): `hosts.rs::setup_uses_a_user_owned_homebrew_before_it_downloads_a_runtime`.
- Rule 47, a download that runs past `Timeouts::worker_runtime_install` ends with its step (criterion 5): `hosts.rs::a_runtime_install_that_runs_past_its_timeout_stops_the_step`.
  `hosts.rs::a_disconnected_runtime_install_ends_the_download_process` verifies cleanup after observing an active download.
- Rule 47, a missing Bash supervisor names the prerequisite before downloading: `hosts.rs::a_worker_without_bash_names_the_missing_runtime_supervisor`.
- Rule 47, a present runtime shows as already present (criterion 6): `hosts.rs::a_runtime_that_was_present_shows_as_already_present`.
- Rule 47, an update upgrades what setup installed and leaves the user's runtime (criterion 7, Node.js and uv, owned and user-installed): `hosts.rs::an_update_upgrades_a_runtime_that_setup_installed_and_leaves_one_the_user_installed`.
- Rule 83, the manual action of a failed uv install names astral.sh and the command (criterion 8): `hosts.rs::inspection_names_who_installs_each_agent_github_and_each_sign_in`.
- Rule 83, the manual action of a failed Node.js install names nodejs.org and the command (criterion 8): `hosts.rs::the_manual_action_of_a_failed_node_js_install_names_nodejs_org_and_the_command`.
- Rule 49: `crates/ariadne-cli/tests/hosts.rs::worker_setup_and_status_show_each_completed_step_and_failure`.
- Rule 49, skip: `hosts.rs::skipped_failed_tool_and_sign_in_steps_let_setup_complete_and_connect_the_machine` proves
  the `409` while setup runs, each refusal, the kept error and manual action, no second sign-in check, and the connected machine.
  `hosts.rs::a_skipped_failed_step_of_an_update_lets_the_update_complete` proves the same rules for an update.
- Rule 50: `hosts.rs::setup_preserves_installation_after_service_failure_and_retries_safely`.
- Rule 50: `ui/src/features/hosts/setup-progress.test.tsx::shows each step by its title, and a manual action with its reason, its command and a copy control`.
- Rule 52: `ui/src/features/hosts/add-machine.test.tsx::sends a source only when the Advanced inputs name the programs, and says why Next waits`
  and `ui/src/features/hosts/setup-progress.test.tsx::resumes the setup from Check again and shows the progress it answers with`.

The tests run a stub `ssh` (`tests/it/common/ssh.rs`) that relays its `-L`
port to its remote, with a second harness daemon as the far machine. The sync
and query tests serve the second harness daemon on a loopback port, and give
the local one a `direct` host that points at it. The health tests serve the
second harness daemon behind a switch that turns its `GET /v1/health` off and
on, and shorten `host_connect`, `host_unanswered` and `host_check` through
`Timeouts`. A test that needs a forward to come up keeps `host_connect` long.

- Failed skill pushes wait for backoff despite supporting-file scans
  (`host_sync.rs::a_failed_skill_waits_for_backoff_despite_bundle_scans`).
- Skill bundles retain layout, executable bits, updates and removals
  (`host_sync.rs::supporting_files_reach_the_worker_and_later_changes_replace_them`).
- Unsafe paths preserve the worker document (`host_sync.rs::an_invalid_bundle_preserves_the_worker_skill`).
- Failed staging preserves previous binary files
  (`host_sync.rs::failed_staging_preserves_the_previous_worker_files`).
- Escaping links preserve the worker and allow unrelated skills
  (`host_sync.rs::an_escaping_link_preserves_the_worker_and_does_not_block_other_skills`).
- External Markdown links warn without copying dependencies
  (`host_sync.rs::external_markdown_links_warn_without_copying_external_files`).

- Rules 53–55: `hosts.rs::setup_reports_custom_tools_without_executing_install_commands`,
  `::selected_credentials_cross_ssh_without_entering_progress_and_retry_skips_the_copy`,
  `::credential_values_are_rejected_before_an_operation_is_persisted`,
  `::selected_github_credentials_enable_git_without_entering_command_arguments`.
- Desktop selections: `ui/src/features/hosts/add-machine.test.tsx::asks one sign-in choice per needed sign-in, and copies only where inspection permits it`.

- Portable live settings preserve worker locations and survive reload
  (`portable_config.rs::portable_settings_apply_without_changing_worker_paths`).
- Worker commands and worker-only entries survive matching source updates
  (`portable_config.rs::worker_commands_and_worker_only_agents_survive_source_replacement`).
- Provider/model flags and scoped package arguments remain portable
  (`portable_config.rs::provider_model_flags_remain_portable_with_live_policy_updates`,
  `::scoped_npx_package_arguments_remain_portable`).
- Unmapped paths and invalid retention fail before installation
  (`portable_config.rs::an_unmapped_source_path_fails_without_applying_settings`,
  `::invalid_retention_fails_before_any_setting_changes`).
- Maintenance lets admitted tasks continue and holds new work
  (`portable_config.rs::maintenance_keeps_admitted_tasks_running_and_holds_new_tasks`).
- Maintenance waits on a turn in flight and on a startup prompt not yet sent.
  It does not wait on an agent between turns whose row reads `running`
  (`acp_console.rs::a_turn_in_flight_holds_maintenance_until_it_ends`,
  `acp_console.rs::a_startup_prompt_holds_maintenance_until_its_turn_ends`,
  `portable_config.rs::an_agent_resumed_by_hand_between_turns_does_not_hold_maintenance`).
- Process replacement keeps the worker PID and works with an open event stream
  (`portable_config.rs::an_idle_worker_restarts_with_an_open_event_stream`).
- A failed replacement retains service availability and permits retry
  (`portable_config.rs::a_failed_process_replacement_keeps_the_worker_available_and_can_retry`).
- Existing retention and cleanup consumers use live policies
  (`portable_config.rs::a_running_retention_job_uses_the_new_cutoff`,
  `::a_live_cleanup_policy_keeps_the_finished_worktree`,
  `::the_logging_filter_changes_without_a_restart`,
  `::an_existing_runtime_classifies_errors_with_the_new_patterns`).
- Source file and flag changes reach workers; configuration errors leave catalog transfers working
  (`host_sync.rs::portable_policies_and_flags_reach_the_worker_after_source_changes`,
  `::unmapped_configuration_fails_without_blocking_catalogs_and_can_retry`).
- CLI listings expose pending restart (`crates/ariadne-cli/tests/hosts.rs::named_hosts_and_guards_use_the_local_registry`).
  The desktop hosts drop down exposes pending restart and sync failures
  (`ui/src/features/hosts/host-picker.test.tsx::says the state of each host in one line of plain words, with its own icon and colour`,
  `::shows each failure and warning with its item, message, relative time and attempt count`).

Inspection and review proof: `hosts.rs::inspection_needs_only_ssh_and_does_not_install_or_register`
and `hosts.rs::review_lists_transfers_and_manual_actions_without_changing_the_worker`.
Git prerequisite proof: `hosts.rs::binary_only_setup_requires_git_and_resumes_after_manual_installation`.
CLI host guard proof: `onboarding_commands_refuse_other_hosts_with_a_setup_reason`.
Partial setup proof: `hosts.rs::setup_reports_custom_tools_without_executing_install_commands`.
Resume proof: `hosts.rs::setup_preserves_installation_after_service_failure_and_retries_safely`.
Desktop proof: `ui/src/features/hosts/add-machine.test.tsx::reviews the plan in three groups, keeps the inputs on Back, and reviews a changed selection again`.

- Rules 79–82: `hosts.rs::inspection_names_who_installs_each_agent_github_and_each_sign_in`.
- Rules 79 and 83: `hosts.rs::review_plans_each_requested_item_in_one_of_three_groups`.
- Rule 84: `hosts.rs::a_step_that_waits_for_manual_work_says_what_its_plan_item_says`.
- Rules 53 and 83: `hosts.rs::setup_prepares_an_agent_and_installs_no_agent_package`
  and `hosts.rs::inspection_lists_the_installed_agents_of_the_source`.
- Rules 80, 83 and 84, a present provider CLI:
  `hosts.rs::progress_puts_a_step_that_reused_a_present_item_in_already_present`.
- Rules 85 and 86: `crates/ariadne-cli/tests/hosts.rs::worker_inspection_review_and_status_print_three_groups_with_manual_commands`
  and `::worker_inspection_review_and_resume_use_the_local_setup_contract`, which reads responses without the new fields.

- SSH invocation observation waits for atomic publication, including UTF-8 boundaries.
  Malformed completed records still fail.
  (`common/ssh.rs::tests::an_unpublished_record_waits_without_hiding_completed_runs`,
  `common/ssh.rs::tests::a_malformed_completed_record_still_fails`).

## Sources

`crates/ariadne-client/src/endpoint.rs`, `crates/ariadne-api/src/hosts.rs`,
`crates/ariadne-daemon/src/config.rs`,
`crates/ariadne-daemon/src/hosts.rs`, `crates/ariadne-daemon/src/hosts/sync.rs`,
`crates/ariadne-daemon/src/hosts/clone.rs`, `crates/ariadne-daemon/src/http/repositories.rs`,
`crates/ariadne-daemon/src/host_load.rs`,
`crates/ariadne-daemon/src/timeouts.rs`,
`crates/ariadne-daemon/src/http/hosts.rs`,
`crates/ariadne-daemon/src/http/permissions.rs`,
`crates/ariadne-daemon/src/http/query/fan.rs`, `docs/configuration.md`,
`docs/telemetry.md`.

SSH setup sources: `crates/ariadne-daemon/src/hosts/setup.rs`, `crates/ariadne-daemon/src/hosts/setup/plan.rs`, `ui/src/features/hosts/add-machine-dialog.tsx`, `ui/src/features/hosts/machine-setup.ts`,
`ui/src/features/hosts/setup-progress.tsx`, `ui/src/features/hosts/update-machine-dialog.tsx`.
