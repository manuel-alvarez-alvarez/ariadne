---
id: http-api-events-and-usage
status: current
updated: 2026-12-31
areas: [api, daemon, store]
commits: [d94042f4, 481a405d, 224370f4, a69b953f, 1b09ac10]
tests:
  - crates/ariadne-daemon/tests/it/titles.rs
  - crates/ariadne-daemon/tests/it/remote_tasks.rs
  - crates/ariadne-daemon/tests/it/task_browse.rs
  - crates/ariadne-daemon/tests/it/pull_request_reviews.rs
  - crates/ariadne-daemon/tests/it/pull_request_babysit.rs
  - crates/ariadne-daemon/tests/it/stacked_dependencies.rs
  - crates/ariadne-daemon/tests/it/docs.rs
  - crates/ariadne-daemon/tests/it/events.rs
  - crates/ariadne-daemon/tests/it/session_list.rs
  - crates/ariadne-daemon/tests/it/far_tasks/source_references.rs
  - crates/ariadne-daemon/tests/it/switch.rs
  - crates/ariadne-daemon/tests/it/unknown_fields.rs
  - crates/ariadne-daemon/tests/it/workflow_steps.rs
  - crates/ariadne-daemon/tests/it/doctor.rs
  - crates/ariadne-daemon/tests/it/ai_permissions.rs
  - crates/ariadne-daemon/tests/it/agents.rs
  - crates/ariadne-daemon/tests/it/models.rs
  - crates/ariadne-daemon/tests/it/acp_discovery.rs
  - crates/ariadne-daemon/tests/it/agent_install.rs
  - crates/ariadne-daemon/src/acp_discovery.rs
  - crates/ariadne-daemon/src/acp_index.rs
  - crates/ariadne-daemon/tests/it/task_failure.rs
  - crates/ariadne-daemon/tests/it/task_list.rs
  - crates/ariadne-daemon/src/http/classify.rs
  - crates/ariadne-daemon/src/config.rs
  - crates/ariadne-daemon/src/socket.rs
  - crates/ariadne-store/tests/store.rs
  - crates/ariadne-store/tests/session_migration.rs
  - crates/ariadne-store/src/events.rs
  - crates/ariadne-daemon/tests/it/acp_console.rs
  - crates/ariadne-daemon/tests/it/acp_terminal.rs
  - crates/ariadne-daemon/tests/it/hosts.rs
  - crates/ariadne-daemon/tests/it/transcript_usage.rs
  - crates/ariadne-daemon/src/transcript.rs
  - crates/ariadne-daemon/src/acp.rs
  - crates/ariadne-daemon/tests/it/usage_cost.rs
  - crates/ariadne-daemon/tests/it/coding_models.rs
  - crates/ariadne-store/tests/usage_cost.rs
  - crates/ariadne-core/src/models.rs
  - crates/ariadne-daemon/tests/it/trajectory.rs
  - crates/ariadne-daemon/tests/it/explanations.rs
---

# HTTP API, event stream and usage

The daemon's surface: what it listens on, the shape of a reply, the stream
clients follow, the agent events it records, and the token and cost accounting
behind every row.

## Scope

In: the transports, the DTO and error envelope, OpenAPI, the SSE stream and
its guarantees, how an agent event is ingested and summarized, the agent flag
and daemon log endpoints, and how token usage and its cost are rolled up.

Out: the CLI that consumes this (014), the desktop app that consumes it (015),
the ACP runtime that reports the agent events (021), and the price table (045).

## Behavior

1. The daemon listens on a unix socket (`~/.ariadne/ariadne.sock`) with mode
   `0600` from creation and, optionally, on a loopback TCP address for the
   desktop app. A non-loopback `tcp_listen` is refused at startup and by
   `ariadned --check-config`, directing the user to an SSH tunnel. TCP
   requests must carry a loopback Host (`localhost`, `127.0.0.1`, or `[::1]`,
   each optionally with a port), and may carry no Origin or only an allowed
   Origin. The allowed origins are the packaged app, the development server,
   and serialized `scheme://host[:port]` values in `tcp_allowed_origins`. The
   unix socket has the same Origin check and CORS. It accepts a missing Host,
   a loopback Host, or a hex-encoded absolute socket path (optionally suffixed with `:0`): an SSH
   forward (037) puts a worker's socket on a loopback port where the desktop
   app calls it, and the CLI's socket client sends no Origin and a Host that
   encodes the socket path.
2. DTOs and the error shape live in one crate (`ariadne-api`) and are the
   single source of truth for the OpenAPI document every client generates
   from. Every API endpoint appears in that document.
   `/docs` redirects to `/docs/`, which serves the embedded Swagger UI and
   its assets; its initializer loads `/api-docs/openapi.json` from the daemon.
   The separate forge webhook ingress follows [027](027-webhooks-and-tunnel.md).
3. A refusal is an envelope with a machine-readable code and one sentence a
   person can act on — the state machine's own explanation where a transition
   was refused (001). Request DTOs that opt into unknown-field denial refuse a body that
   carries a field its DTO does not declare is refused in that same envelope,
   and the refusal names the field. A response DTO denies nothing.
   `CreateGoalRequest` takes the goal's `workflow` and `GoalDto` carries it
   with the columns it snapshotted (030). The task requests take `agents`,
   one per column, and `TaskDto.step` is the column the task is in; neither
   carries a landing. A `merge_commit` a request carries — on
   `POST /v1/tasks/{id}/transitions` and on `POST /v1/tasks/{id}/step/complete`
   alike — is accepted only as a hex sha of 7 to 64 characters and refused
   otherwise with 422 `invalid_request`, since a later call hands it to git as
   the commit a `merged` or `request-merged` gate verifies (030).
   `TaskDto.pr_url` is the request the task's `pr` column opened. A task with
   an `operation` (029) that opened none carries its associated request URL
   instead, in the response only: the stored `tasks.pr_url` stays null, so no
   daemon reader of it changes
   (`pull_request_reviews.rs::a_review_is_one_goal_less_task_and_a_repeat_keeps_it`).
   `TaskDto.stacked_on` is a list of task ids, `serde(default)` so an older
   far host still decodes. It holds the dependencies the task started on
   before they finished (001 rule 10) that have not finished, and is empty
   for every other task
   (`stacked_dependencies.rs::a_stacked_start_lists_its_upstreams_and_names_them_in_its_reason`).
4. Every write emits a **fat event**: the changed entity, whole, so a client
   can apply it without a re-fetch. A task transition carries the transition
   that caused it, whether it came through HTTP or from the scheduler.
5. The stream is SSE. It opens with a heartbeat, honours per-client filters,
   and signals a resync and closes when a client lags rather than silently
   dropping events. A stream that names a `source` daemon also carries the
   `source_post` frames of that source (039 rule 15).
6. CORS, on TCP and on the socket, allows only the app's allowed origins, its HTTP methods, and its
   request headers. A refused Host or Origin answers `403` in the normal
   `forbidden` envelope and includes no CORS allow headers, for every route,
   event stream, and terminal WebSocket.
7. Session events reach the stream too: launches, ingested agent events,
   attention raised and cleared, and a task branch's head moving (002). An
   agent event on the domain stream is the exception to the fat event (rule
   4): a payload reaches 1 MB, and every client reads every frame, so its
   frame is an `AgentEventSummaryDto` — the id, the session id, the task id,
   the kind, the `summary` (rule 13) and the time — and carries no payload.
   The whole event, payload included, is what `GET /v1/events` answers.
8. A session is read and driven over HTTP through its row, its kill,
   resume and switch (`POST /v1/sessions/{id}/switch`, body
   `SwitchSessionRequest`, answer the new `SessionDto` with `switched_from`,
   008), and its console input, cancel, file paths and queue
   (`/v1/sessions/{id}/console/input`, `/console/cancel`,
   `/console/files` and `/console/queue/{message_id}`, 008, 021), and its trajectory
   (`GET /v1/sessions/{id}/trajectory`, `/trajectory/stream`,
   `/trajectory/turns/{turn_id}/steps`, `/trajectory/items/{item_id}` and
   `/trajectory/blobs/{event_id}/{index}`, 040). The one WebSocket,
   `/console/terminal` (008), serves the full-screen console drawn as
   terminal bytes for an emulator, and reads the emulator's keys, mouse and
   size; its
   messages are DTOs of `ariadne-api` like every other. No endpoint types
   into, resizes or reads an agent's own terminal, and no endpoint is one an
   agent reports events to: the daemon's own ACP runtime is the one
   reporter, and it ingests in process.
   `GET /v1/sessions` lists sessions of goals, tasks and PR reviews.
   A `goal` or `task` filter also lists the worker sessions of far tasks (037 rule 105).
   `SessionPageDto` carries `sessions`, `next_cursor`, `total` and `unreachable_hosts` after filters.
   Each entry carries its session fields and the title of its task, goal or request.
   The entry of an agent also carries `step`, the workflow column of that agent (030).
   Each entry and each `SessionDto` carries `host`: `local`, or the host of its far task.
   Each session entry, each `SessionDto` and each `TaskDto` carries `host_daemon_id`: the durable ID of the
   daemon that runs it, this daemon's own, or the worker's for a far task (037 rule 105).
   `SessionPageQuery` keeps `agent`, `dir`, `since`, `until`, `q`, `status`,
   `seat`, `goal`, `task`, `pull_request`, `attention`, `all`, `limit` and `cursor`.
   `dir` requires an absolute path and matches that path and its descendants.
   `q` matches a case-insensitive substring of the work's title.
   `since` and `until` are inclusive RFC 3339 activity bounds.
   Without either bound, the window covers seven days; `all` removes it.
   The default page includes live sessions; `all` or a named status includes ended sessions.
   Missing activity falls back to creation time.
   Entries sort by activity descending, then agent id and session id ascending.
   `limit` defaults to 50 and clamps to 1–200.
   The opaque cursor carries the last entry's exact activity, agent id and session id.
   It continues after that key, even when entries change between requests.
   An unreadable cursor returns 400 with code `invalid_cursor`.
   `GET /v1/tasks` lists tasks in pages, newest first, by descending task id.
   Its `limit` and `cursor` have the names, the default and the bounds of `GET /v1/sessions`,
   and an unreadable cursor gets the same answer.
   `goal`, `no_goal`, `live`, `status` and `origin_task_id` narrow the list before it is cut in pages.
   `live=true` keeps the tasks of the goals that are planning or active, ended tasks too, and the
   tasks with no goal that are neither finished nor cancelled.
   `TaskPageDto` carries `tasks`, `daemon_id`, `next_cursor` and `total`, the number of tasks
   on all pages. Each entry of `tasks` is a `TaskRowDto`, the short row of a task: `id`,
   `goal_id`, `title`, `status`, `step`, `stalled`, `running`, `reason`, `branch`, `pr_url`,
   `operation`, `depends_on`, `stacked_on`, `usage`, `created_at`, `updated_at`, `host`, `host_daemon_id`,
   `host_unreachable`, `host_pending` and `execution_context`.
   `running` says that an agent of the task has a live session. `usage` is the total alone.
   `operation` is `review` or `babysit` on the task of a pull request operation (029, 032).
   The row of an ordinary task has no such field.
   `execution_context` holds only the execution owner, the source goal and the source daemon.
   A task with no goal on this daemon also carries `steps`: the id, the title and the shared
   `session` of each column. A task with no workflow carries `agent` instead: the `model` and the
   `effort` of its one agent.
   A row leaves out each field that is null, false or empty. An absent `host` is `local`, and
   an absent `host_daemon_id` is the `daemon_id` of the page.
   `GET /v1/tasks/{id}` gives the full `TaskDto`: the row has no description, no other agents, no
   usage per agent and no workflow. A page of 200 rows is meant to stay below 100 KB.
   Session creation and resume routes for unowned conversations do not exist.
   Migration 0002 deletes sessions with no goal, task or seat and drops their stored title column.
   Goal, task and PR review sessions keep their data.
9. An ingested event is recorded whole, then read in the runtime's one
   vocabulary. `session_start`, `user_prompt_submit`, `pre_tool_use`,
   `post_tool_use` and `permission.replied` mark the session running; `stop`
   marks it idle; `session_end` marks it exited. `permission_request` raises
   `waiting_permission`; an exhausted `session.error` raises `exhausted`, and
   another `session.error` raises `agent_error`; neither
   reads as liveness. An event that matches nothing — `agent_thought`,
   `agent_message`, `user_message`, `plan`, a stored `tool_call_update`, `tool_call_abandoned`
   (021, rule 7) — is recorded and moves nothing. The live-only
   console events (021) — `agent_message_chunk`, `agent_thought_chunk`, and
   a `tool_call_update` inside its interval — are never ingested: they reach the session's
   trajectory alone (040), and neither `GET /v1/events` nor
   `/v1/events/stream` carries one. What an event moves lands in one order,
   with the status last: the agent's id, the attention and the activity clock
   are on the row before it says what the agent is doing, so a row a
   concurrent reader sees at some new status already carries everything that
   status implies. The status write itself is guarded against the row it
   touches, not the one this ingestion started on: a kill landing while it
   is still running must not have its retirement undone by a status this
   event decided before the kill (008), and a relaunch landing the same way
   must not have the new launch's `starting` moved by a status the old
   launch's own report decided before it (008).
10. An idle report clears the stall and the error and nothing else, so a
    permission request survives it. A permission reply hands control back to
    the agent and takes the wait down.
11. Attention is raised only on an agent somebody is still waiting on: the
    agent of a column the task has left, and an orchestrator of a finished
    goal, raise none. Their events are recorded, and the status still follows
    them.
12. An event is believed only where it comes from the launch the session is
    on (008): a relaunched agent shares its session id — and, on a resumed
    conversation, its internal id — with the process it replaced, whose exit
    is still to report. A report from the launch before is recorded and
    changes nothing but the usage it carries (rule 15) — the turn a relaunch
    cancelled reports what it spent only then (021) — except its
    `session_end`, which is not recorded: the session did not end, and a
    console closes on a `session_end` (008). An event that names no launch
    is believed.
13. Every agent event's DTO carries a `summary`: one line built from its
    payload when the DTO is built, never stored. A tool call reads as its
    action and its subject — `Bash: cargo nextest run` — off `tool_name` and
    the first field of `tool_input` it carries among `command`, `file_path`,
    `path`, `pattern`, `url`, `prompt` and `description`; a
    `tool_call_update`, which carries only the call under `acp`, reads its
    `title` and `rawInput` the same way. Where the payload
    carries the agent's own words instead — the prompt that began the turn,
    its `text` alone where the event carries it beside the whole `prompt`
    (021), the message or thought a turn produced, whole or as one chunk, a
    `session.error`'s message — those are shown
    verbatim.
    A `permission.replied` reads as who answered and, where the AI
    permission model had a part, why it did not decide (022, rule 31):
    `AI allowed · allow 99%, deny 0% · danger 1% (allow up to 5%, deny from 65%)`,
    `allow-once in the console — AI said ask · allow 62%, deny 5% · danger 21% (allow up to 5%, deny from 65%)`,
    `allow-once, learned · command`, or `allow-once, learned · family git rebase`.
    A path under the payload's `cwd` is printed relative to it, and the cwd
    itself is never printed. The summary is
    flattened to one line and cut at 200 characters with a trailing `…`,
    which is also what a payload nothing here can read summarizes to.
14. An event may carry an `ariadne_usage`: the cumulative totals of one
    transcript, named by its `source`. A report with a missing, fractional or
    negative counter, or an empty source, is dropped, and its event still
    lands. An absent `cache_write_input_tokens` reads as zero, because an event
    of an earlier release has none. The report of a `stop` also has `models`, the
    tokens and the price of each model, and `reported`, the last cost the agent
    reported in the turn (rule 15). The ACP runtime also writes a launch's totals straight to the
    store while a turn runs (rule 16), under the same source its `stop`
    uses.
15. Token usage is kept per session and per source, and a source replaces
    its own totals rather than adding to them. Usage rolls up to the task and
    the goal; every session of one column agent groups together; a session that
    has reported nothing reads as zeros; and usage goes when its session
    does. A session also carries its latest context-window `used` and `size`
    pair from an ACP `usage_update`; both stay null when no update arrived.

    The `usage` of each session, task and goal has these fields:

    | Field | What it holds |
    | --- | --- |
    | `input_tokens` | every prompt token: fresh, cache read and cache write |
    | `cached_input_tokens` | the cache reads, a part of the input |
    | `cache_write_input_tokens` | the cache writes, a part of the input |
    | `output_tokens` | every token the model wrote, its reasoning included |
    | `cost_usd` | the cost in USD, or null where no part has one |
    | `cost_estimated` | true where a part of the cost is a backfilled one |

    The cost of a source follows these rules:
    - **Computed.** Fresh input, cache reads, cache writes and output each take
      their own price (045). Fresh input is the input less the two cache counters,
      so no token is counted two times.
    - **Fixed.** The store keeps, for each model of a source, the tokens that have
      their price. A write adds the price of what each model gained since, at the
      price of that time. It never prices the earlier tokens again, so a later
      price change does not change a stored cost.
    - **Reported.** A cost in USD that an agent reports in a `usage_update`
      replaces the computed cost of its launch. The tokens that the launch adds
      after it are computed on top, until the next report replaces the cost again.
      A cost in another currency is not stored here.
    - **Carried on.** The agent reports the total of its conversation, and a
      resumed conversation can carry on that total or start again at zero. Claude
      Code writes a `cost-state` line with its `totalCostUSD` at the end of its
      transcript where its process ends in order. A resume takes the total up from
      the last such line, or from zero where there is none. The last line before
      the launch is thus what the total held when the launch began, and the cost
      of the launch is the total less that. A killed process leaves no line, so
      the total can hold less than the earlier launches spent.
    - **Carried on, by the figures.** Where the transcript has no such line, which
      an older Claude Code never writes, or is not found, the figures say what the
      total holds. The total carries on where it is not below the last total, and
      where the tokens it counts beyond those of this launch are more than half of
      the tokens of the last total. Where the agent names no token count, the same
      test uses USD. Where no usage of the launch was read, the total is the
      launch's own. Each write of the launch tests it again, and the end of the
      first turn with its usage settles the figures of the test. Tokens that
      arrive after a report that had no usage are the tokens of that report, and
      add no cost.
    - **Earlier spend.** The cost of a launch whose total carries on by the
      figures is the total less what the earlier launches spent of it. That is the
      last total they reported, the computed cost of what that launch spent after
      it, and the cost of each launch since that reported nothing. The cost of the
      session is then the total. Where the earlier computed cost was too high, the
      cost of the launch is below zero and corrects it. The store numbers the
      launches of a session as they are made (`session_launches`), and this is
      their order: the id of a launch follows the clock, which can go back. The
      last word of a launch can arrive after the first report of the launch that
      replaced it (rule 12), so each write settles the reported totals of the
      whole session again.
    - **No price.** A model with no price adds no cost. A source with no priced
      model and no reported cost has an empty cost, not zero.

    A total adds only the parts that have a cost. The store answers each usage
    write with the tokens and the cost that it added to the session. That cost is
    below zero where a reported cost is less than the computed one.

    At the first start after the upgrade, the daemon gives each source from
    before there were costs one cost. It uses the three stored counters and the
    price of the session's model, and it sets `cost_estimated`. A source whose
    model has no price keeps an empty cost. The backfill runs one time for each
    source, changes no token counter and deletes no row. Where the agent of the
    model does not answer that start, its aliases name no model, so its sources
    keep an empty cost.

    A launch that still runs after the upgrade keeps its estimate and
    `cost_estimated`, and only what it spends after the upgrade is computed. When
    the daemon takes the launch over, it reads the transcript, or the prompt
    responses that the relay kept, up to the first point that holds the past
    counters. A response that the daemon still has to process counts here too: the
    daemon before can have stored its usage. The lines of a Claude transcript and its subagents' files are in the
    order of their `timestamp`. What each model spent up to that point, by kind of
    token, is the past usage, and gets no other price. Where there is no such
    point, the totals of the first write after the upgrade are the past usage. A
    reported cost replaces the estimate of its launch.

    A goal's DTO, alone
    or in `GET /v1/goals`, is built from one batched read of every goal it
    answers (`Store::goal_parts`): its repositories, columns, seat usage and
    each task's agents, skills and usage, in a fixed number of queries
    whatever the number of goals, tasks and agents. A task's DTO, and the
    rows of a page of `GET /v1/tasks`, are built the same way
    (`Store::task_list_parts`): one batched read of every task the answer
    holds, in a fixed number of queries whatever the number of tasks and
    agents. It reads the skill names and no skill document.
16. The ACP runtime takes a launch's usage from the transcript its agent
    writes, found by the session's ACP session id
    (`internal_session_id`), and names the running launch as the source:
    - A Codex rollout, `$CODEX_HOME` (else `~/.codex`)
      `/sessions/**/rollout-*<id>.jsonl`: the last `token_count` line's
      `payload.info.total_token_usage`. Its `input_tokens` already holds the
      cache reads (`cached_input_tokens`) and any cache writes, and its
      `output_tokens` the reasoning, so nothing is added to either. A resume
      carries the running total on in the same file, or starts it again, by the
      version of Codex. A launch counts what each line adds to the total before
      it, the last total of the earlier launch included. A total starts again
      where it falls, or where it is the line's own `last_token_usage`. A total
      equal to the one before it repeats it and adds nothing, except where it is
      the line's own `last_token_usage` and the model answered in a turn that
      began since: it is then the first request of a new total. A repeat does not
      end the turn. Cache writes are
      `cache_write_input_tokens`. The tokens are of the model that the last
      `turn_context` line before them names, and take its price.
    - A Claude Code transcript, `$CLAUDE_CONFIG_DIR` (else `~/.claude`)
      `/projects/<slug>/<id>.jsonl` and its subagents'
      `<slug>/<id>/subagents/agent-*.jsonl`, where the slug is the worktree's
      real path with every character but an ASCII letter or digit made a
      `-`: each `assistant` request once by `message.id`, input as
      `input_tokens` + `cache_read_input_tokens` +
      `cache_creation_input_tokens`, cached input as the cache reads, and cache
      writes as `cache_creation_input_tokens`. Each request takes the price of its
      own `message.model`, a subagent's request included.
    - An Antigravity transcript, `~/.gemini/antigravity-cli/brain/<id>`
      `/.system_generated/logs/transcript.jsonl`: each `PLANNER_RESPONSE` line
      is one request, counted once by `step_index`. Its input is `input_tokens`
      + `cache_read_tokens`, its cached input the cache reads, and its output
      `output_tokens`, the reasoning included. Each request takes the price of
      its own `model` (045, rule 17).
      A line can reach the disk after the response of its turn. Its place is
      its `step_index`, and each prompt is a `USER_INPUT` line. The daemon
      takes the file to have one for each recorded prompt of the conversation,
      a message that went into a turn included. A new prompt is thus one that follows as many
      prompts as were recorded before it. So an earlier prompt that is written
      late is not taken for it, also in a transcript that was not there
      before. The line times are not used: they are whole seconds. When a turn
      ends, no counter is below what the prompt responses add up to. A running
      turn adds the requests after its prompt to that figure. What the launch
      spent beyond the lines names no model, and moves to a line's model when
      the line arrives. While lines are owed, the transcript is also read
      between turns, and it is read one more time when the agent ends. No
      counter is below the lines, which hold the requests of a turn whose
      response reports no usage. A resumed launch counts the requests after
      its first prompt. The reader stays where no transcript is found by the
      end of a turn. A daemon that takes a relayed launch over takes what the
      ended turns spent from the prompt responses that the relay kept. No line
      tells the cache writes apart, so the ones of the responses are counted in
      the input of one model each, and take no price twice. A launch that a daemon without this reader started keeps
      the figures of its prompt responses. A prompt that never gets a line
      delays the live figures (Known gap).
    A launch that resumes a conversation counts only what the file gains
    after the launch starts: the rest is an earlier launch's, under its own
    source. The transcript is read again every `Timeouts::transcript_poll`
    while a turn runs, and written to the store at once, and once more at
    the turn's end, onto its `stop` event.
    Where no transcript is found by the end of a turn, or where it holds nothing
    of the launch while the prompt responses do, the launch falls back to the
    prompt response for the rest of its life (an Antigravity launch keeps its
    reader, as above): its well-formed
    `_meta.quota.token_count`, or its `usage` where quota is absent or
    malformed, as what that one turn spent (ACP). It adds cache reads and
    cache writes to input, records only the cache reads as cached input (a
    cache write is a token the model read for the first time, not a cache
    hit), records the cache writes (`cachedWriteTokens`, or
    `cacheWriteInputTokens` in Codex's quota) as cache writes, adds the turn to the
    launch's earlier turns, and attaches the launch's totals to the turn's `stop`
    event. A launch never reports both.
    Tokens that name no model, such as those of a prompt response, take the
    price of the session's model. A session on an AI gateway takes no price of
    the table for any model (045, rule 24).
    The cached share that the web and the CLI show is cached input over
    input, to one decimal place, and the two spell it alike
    (`ui/src/lib/format.test.ts`,
    `ariadne-console/src/usage.rs::the_cached_share_is_a_percent_to_one_decimal_between_zero_and_a_hundred`).
17. `GET /v1/agents` lists the flags of every installed and configured agent,
    in registry order,
    as `AgentConfigDto{agent_id, extra_flags, default_flags}`. `PUT
    /v1/agents/{id}` replaces one agent's list whole, an empty one included,
    and refuses by name an agent that is not installed or configured here or
    on a `ready` host (037, rule 127). A launch passes the flags after the
    agent's command.
18. See [033](033-telemetry.md) for the daemon's own log: the telemetry
    store it is read from, and its snapshot and stream routes.
19. `doctor` reports the environment the daemon actually runs in: its own
    paths, every installed and configured agent with what discovery made of
    it, each agent that is pinned and not installed (043, rule 49), the tools a
    session and a published task need (`git`, `gh`), and a worktree root it
    cannot write.
20. `GET /v1/acp-agents` serves the cached ACP registry: the installed and
    configured agents, then the agents of the index that are not installed
    (043, rules 38 to 41). `POST /v1/acp-agents/refresh` downloads the
    configured registry index, probes every installed and configured agent,
    and replaces that cache. It installs nothing. A download
    failure or refused document logs a warning and keeps the last good
    index. Refresh still probes agents, and answers the agent list. Both
    responses include status, measured capabilities, degradation flags, and
    a rejection reason when discovery failed. `acp_registry_url` is fetched
    only over `https`, with no exception: a plain `http` URL is refused and
    logs a warning, the same as a download failure, before anything is
    fetched. A redirect is followed by hand rather than by the HTTP client,
    and each hop's `Location` is checked the same way the first URL was: a
    hop to `http` is refused there too, rather than silently taken. An index
    entry is refused by id, logged, and cannot be installed (043, rule 4)
    when any word of its command names a shell interpreter
    (`sh`, `bash`, `zsh`, `dash`, `fish`, `cmd`, `powershell`, `pwsh`),
    compared without case — a case-insensitive volume answers `SH` the same
    file `sh` names — or is a flag shaped like `-c` (bundled short options
    included, as `-lc` bundles `-l` with it). A word is read out of every
    element of the command, not only out of its own element, split and
    quote-removed the way a shell reads a line: `s''h -'c'` is the two words
    `sh` and `-c` to a shell, not the literal text a plain whitespace split
    would see. `env -S STRING` (and `env --split-string=STRING`) folds what
    would otherwise be two elements — `sh` and `-c` — into the one argument
    `-S` takes, but reads its own escapes doing it — `\_` a literal,
    non-splitting space among them — which are `env`'s own grammar, not a
    shell's. Rather than parse that grammar, the flag is refused outright,
    wherever `env` carries it and whatever it holds — spelled long, bare,
    short-option attached or bundled with another flag (`-Ssh -c '...'`,
    `-Ssh\_-c\_'...'`, `-vSsh\_-c\_'...'`), or long and abbreviated to any
    unambiguous prefix (`--s=...`, `--sp=...`): GNU `env` accepts any of
    these for `--split-string`, since no other long option of its starts
    with `s`. So the escape grammar, and the exact spelling, are never the
    thing deciding whether the flag was even seen. The rest of the index
    still loads.
21. `GET /v1/events` answers one page of the recorded events. `order=asc` is
    the default and answers the oldest of them, oldest first, which is what a
    client sweeping forward reads. `order=desc` answers the newest, newest
    first: a database that has recorded for months holds far more than one
    page, and the ascending page of it never moves.
22. Two cursors walk that listing: `after` takes the events above an id, and
    `before` the events below one. A descending page goes on from the id of
    its own last row.
23. The listing narrows by `session`, by `task` and by `goal`. A goal reaches
    an event through the goal of the session that reported it, or through the
    goal of the task it was on — an event carries a task and no session where
    nothing reported it, and is still its goal's.
24. An event goes with what it was reported against: a deleted session takes
    its events, a deleted task takes its own, and a deleted goal therefore
    leaves none of either. These rows are most of a database that has
    recorded for months, so a payload is stored packed, under a codec its own
    row names (`deflate`, or `none` where packing would not shrink it), and
    unpacked again in the store alone — every reader gets the JSON its
    reporter sent. The row is written and read back by one statement, which
    is all the lock that orders the ids covers: every live console chunk of
    every session waits behind that lock.
    On a source daemon, `session=far~TASK_ID~WORKER_SESSION_ID`, or a `task` that names a far task
    with no `session`, is read from the worker, and each `session_id` answers under its `far~` id
    (037 rule 105).
25. Three endpoints serve the AI permission model, the model the `ai`
    permission mode answers with (022): `GET /v1/permissions/ai` answers its
    settings and whether it can answer as an `AiPermissionsStatusDto`,
    `PUT /v1/permissions/ai` changes them, and
    `POST /v1/permissions/ai/test` tests one request.
    Every change of the settings is the domain event `ai_permissions_updated`,
    carrying the whole DTO. It is one of several events the pump does not
    fatten from a store row: the state is what the gateway lists at that
    moment, so only the daemon can build it.
    The event belongs to no goal or task, so a filtered stream carries none.
26. Learned permissions (021, rule 9) are exposed under
    `/v1/permissions/learned` for list, get and delete, and
    `PUT /v1/permissions/learned/{id}` for the one write a person makes on a
    row directly: widening it to every repository, or narrowing it back to
    its own. No route lets a person create a row: only a permission decision
    writes one. `POST /v1/permissions/learned` takes a whole row, as a daemon
    that syncs to this one pushes a decision made there (022, rule 21).
    Lists can filter
    by repository and return newest first. `LearnedPermissionDto` is `id`,
    `repository_id`, `tool_name`, `key` (the normalized input), `level`
    (`once`, `command` or `family`), `family`, `risk_tags` (an array of
    strings), `scope` (`repository` or `all`), `tool_call` (JSON, the raw
    input whole), `options` (JSON),
    `selected_option`, `target` (`auto`, `ask`, `learn` or `ai`), `output`
    (JSON or null), `created_at` and `updated_at`. `PUT`'s body is
    `UpdateLearnedPermissionRequest`, one field, `scope`: it answers 200 with
    the updated `LearnedPermissionDto`, 404 `learned_permission_not_found` for
    an id no row holds, and 422 `invalid_request` for a scope that is neither
    `repository` nor `all`. A new row publishes
    `learned_permission_created`, a write on an existing key or a `PUT`
    `learned_permission_updated`, and a delete `learned_permission_deleted`,
    each with the complete DTO.
    `permission.replied` carries nullable `learned_id`, `learned_level` and
    `learned_key`. A `permission_request` answered without the console carries
    the same row fields. They are null when no row answered. The reply schema
    names all three fields
    (`learned_permissions.rs::learned_permission_routes_read_and_delete_and_publish_fat_events`),
    and an ACP family answer publishes their values
    (`acp_console.rs::family_choice_answers_later_rebase_calls_but_not_other_families`).
27. `config.toml` accepts `auto_switch` and `exhausted_patterns`.
    `auto_switch` defaults to `true`. The shipped list is `hit your usage limit`, `session limit`,
    `weekly limit`, `usage limit reached`, `usage limit`, `rate limit`, `quota`, and `try again at`.
    A configured list replaces it whole.
28. Session attention also has `exhausted`, for active work whose current
    model accepts no more work.
29. Two routes serve the questions an agent asks with its own tool (021
    rule 21). They use no route under `/agent-requests`.
    `GET /v1/sessions/{id}/questions` answers the open questions of the
    session, oldest first, as `QuestionDto`: `id`, `session_id`, `message`,
    `schema` and `created_at`. `schema` is the agent's `requestedSchema`,
    unchanged. An unknown session is 404.
    `POST /v1/sessions/{id}/questions/{question_id}/answer` takes
    `AnswerQuestionRequest`, `{"action": "accept" | "decline" | "cancel",
    "content": {...}}`, and answers 204. `content` is present with `accept`
    only, else the answer is 400. The agent reads the answer as the result
    of its request. One answer closes one question: a second answer is 409
    `question_closed`. A question the session does not hold open is 404.
    The terminal console the daemon hosts answers through the same code.

## Pull request events (026)

| Event | Payload |
| --- | --- |
| `pull_requests_changed` | `{repository_id}`: the repository whose requests moved, on the forge since its fetch last read them, or in what Ariadne keeps of them. |

Requests are held in daemon memory from the last fetch and not stored, so the event carries no request: a client reads them again. It has no goal or task routing scope.
See [026](026-pull-requests.md) for identity, routes, and event tests.

## Forge settings events (027)

| Event | Payload |
| --- | --- |
| `forge_settings_updated` | The complete `ForgeTunnelDto`: the tunnel switch, its state, URL, bound listener address, `since` and `error`. |

The daemon publishes it on each switch write and each tunnel state change. It has no goal or task routing scope.
See [027](027-webhooks-and-tunnel.md) for the tunnel rules and the event test.

## Host events (037)

| Event | Payload |
| --- | --- |
| `host_updated` | The complete `HostDto`: `name`, `kind`, `endpoint`, `status`, `error` and `remote`. |

The daemon publishes it when a host's `status`, `endpoint` or `error` changes. It has no goal or task routing scope.
`GET /v1/hosts` lists the hosts. See [037](037-hosts.md) for the route, the DTO and the event test.

## AI gateway events (042)

| Event | Payload |
| --- | --- |
| `ai_gateway_updated` | The complete `AiGatewayDto` of a created or changed gateway, with `api_key_set` and never the key. |
| `ai_gateway_deleted` | The `AiGatewayDto` of the removed gateway. |

They have no goal or task routing scope. See [042](042-ai-gateways.md) for the routes and the tests.

## Explanation events (044)

| Event | Payload |
| --- | --- |
| `explanation_updated` | The complete `ExplanationDto`, with its `steps` once it is `done`. |

The daemon publishes it on the start and on the end of an explanation, and where a start answers a kept one (044 rule 23). An event of a task has the scope of the task and its goal.
An event of a pull request has no such scope. See [044](044-explanations.md) for the routes, the shapes and the tests.

## Plan document events (046)

| Event | Payload |
| --- | --- |
| `plan_document_updated` | The complete `PlanDocumentDto` of the revision that was saved or approved. |

It has the scope of its goal. See [046](046-plan-documents.md) for the routes, the shape and the tests.

## Issue events (028)

| Event | Payload |
| --- | --- |
| `issues_changed` | `{repository_id}`: the repository whose open issues moved on its forge since its fetch last read them. |

Issues are not stored, so the event carries no issue: a client reads them again. It has no goal or task routing scope.
See [028](028-issues-and-goals.md) for the rule and the event tests.

## Remote worker task protocol

1. `GET /v1/remote-tasks/protocol` returns `{protocol: "remote-tasks-v1", daemon_id}` (037 rule 101).
2. `PUT /v1/remote-tasks/{id}` accepts `CreateRemoteTaskRequest` from `ariadne-api/src/tasks.rs`.
   The source supplies the stable task ID and the worker repository ID.
   For goal tasks, `source_goal` contains `daemon_id`, `goal_id`, `title`, and `description`.
   `workflow` contains `name` and ordered `WorkflowStepDto` columns. `agents` uses `AgentAssignment`.
   `title` and `description` describe the task.
   New drafts return 201. An identical repeated request returns 200 with the existing task.
   A different request for that ID returns 409. Use the existing task PATCH route for draft edits.
3. `POST /v1/remote-tasks/{id}/authorize` accepts `{revision}` and returns the task.
   Stale or cancelled authorization returns 409 (001 rule 22).
   Agent sessions cannot create or authorize remote drafts.
4. `TaskDto.execution_context` is additive and nullable. Local and legacy tasks return null.
   Remote tasks return `source_goal`, `execution_owner`, `workflow`, `revision`, `authorized`, and `authorized_revision`.
   `execution_owner` is the durable worker daemon ID.
   `revision` describes draft freshness. `authorized_revision` retains the exact source authorization through retries.
   Existing task fields retain their meanings. Remote `goal_id` names the source goal.
   Existing task timestamps and events expose subsequent execution changes.
   Reads, transitions, usage, sessions, and diffs require no worker goal.

5. `RemoteTaskProtocol.capabilities` advertises `source-dependency-controls-v1` for both source dependency operations.
   New source creation requires this capability. Older `remote-tasks-v1` workers without it require an upgrade.
6. `POST /v1/remote-tasks/{id}/dependency-failure` takes `{revision, operation_id, reason}`.
   It fails only the matching pending, unauthorized draft revision and records a daemon failure audit.
   Success advances the draft revision. The worker returns the existing TaskDto failure and reason fields.
   Each operation ID binds the original revision and reason. Identical replays return current state without another transition.
   Reusing that ID with different arguments returns 409. New operations with stale revisions return 409.
   Authorized, cancelled, and newer attempts reject new failure delivery.
7. `POST /v1/remote-tasks/{id}/retry-dependency` takes `{revision, operation_id}` for the recorded dependency failure.
   It requires the current failed, unauthorized draft revision and the original failure operation ID.
   It records `failed -> pending`, advances revision, and leaves execution unauthorized.
   The source still requires approval and completed dependencies before authorizing that new revision.
   Identical retries return current state without another transition, including after a newer failure or authorization.
   Stale retry revisions return 409. Both operations reject every agent session header, as creation and authorization do.
   Generic User transition permissions and ordinary local and legacy retries remain unchanged.
8. Source routes project new remote tasks through references (037 rules 102 through 110).
   Existing task routes retain their established shapes. Source projections include the worker execution context.
   Source aliases scope session routes to the recorded worker and task.
   `host_unreachable` marks stale source snapshots. Direct worker task reads retain their existing meanings.

## Task read routes

The types are in `ariadne-api/src/browse.rs`. A caller with no session can read all three routes.
Each route reads a head commit against a base.

1. Before the merge, the head is the task branch. The base is the base of 001 rule 16.
   After the merge, the head is the merge commit. The base is its first parent.
   Where the head has no earlier commit, the base is Git's empty tree (002 rule 7).
   A task with no branch and no merge commit answers 409.
   The task of a review or a babysit (029, 032) has no branch of its own. It reads the change of its request:
   - While Ariadne has a row of the request, the reads are those of 029 rules 12 and 12a for a call with no session.
     They refuse no session.
   - After the row goes, the forge gives the head, the base branch and the merge commit.
     The reads fetch the base. They fetch `refs/pull/<number>/head` only where the repository lacks the head.
     The base of a merged request is the first parent of its merge commit.
   - A range that is not known answers the range error of 029 rule 12.
2. `GET /v1/tasks/{id}/diff` answers the unified diff as plain text.
   It takes `stat` and `path`, as `GET /v1/pull-requests/{id}/diff` does (029).
   An `explainer` session gets the diff of the two commits its explanation started on (044 rule 12).
3. `GET /v1/tasks/{id}/tree` answers `WorktreeTreeDto`: `head_sha`, `base_sha` and `entries`.
   `base_sha` is the merge base of the base and the head.
   `entries` holds one `TreeEntryDto` for each file at the head.
   It also holds one for each file deleted since the base, and the entries are sorted by `path`.
   An entry has `path`, `kind`, `change` and `from_path`.
   `kind` is `file`, `symlink` or `submodule`.
   `change` is `added`, `modified`, `deleted`, `renamed` or null.
   `from_path` is the old path of a renamed file, else null.
4. `GET /v1/tasks/{id}/files?path=` answers `FileContentsDto`.
   Its fields are `path`, `head_sha`, `size`, `binary`, `truncated` and `text`.
   A file above 1 MiB answers `truncated: true` and no text.
   A file with a NUL in its first 8000 bytes answers `binary: true` and no text.
   The text of a symlink is its target.
   A path that names no file at the head answers 404. A directory and a submodule are no file.
5. A `path` that is blank, absolute, or holds a `..` part or a NUL answers 400. A files read with no `path` answers 400.
6. The tree and file routes run Git plumbing on commits. They read no working file.
7. A path is served as it is. A path that is not UTF-8, or starts with `"`, is quoted as Git quotes it.
   The quoted form is between `"` marks. It escapes `"`, `\` and each byte outside printable ASCII.
   `path` and `from_path` use this form. A `path` query takes it, and rule 5 checks the unquoted path.

## Titles

1. `POST /v1/goals` and `POST /v1/tasks` take an optional `title`. The
   response always has `title`. The rules for a missing title are in
   [001](001-goal-and-task-lifecycle.md). `title_source` is absent for a
   supplied title. It is `daemon` for the provisional title and `agent`
   after its replacement.
2. `PUT /v1/goals/{id}/title` and `PUT /v1/tasks/{id}/title` take
   `{ "title": string }` and return `GoalDto` or `TaskDto`. Only the
   goal's live orchestrator or the standalone task's live agent on its
   execution daemon may call its route. A different caller or a task in
   a goal gets 403. A title that was supplied or already replaced gets
   409. A blank replacement title gets 400.
3. A replacement publishes the existing `goal_updated` or `task_updated`
   event with the new title.

## Acceptance criteria

- `titles.rs::omitted_and_blank_titles_use_description_text` proves title
  omission and validation. `titles.rs::only_the_owning_orchestrator_can_replace_a_provisional_goal_title_once`
  proves the owner check, refused replacements, and the goal event.
  `titles.rs::a_worker_agent_title_reaches_both_daemons_without_changing_the_branch`
  proves the worker route and its events.
  `titles.rs::openapi_exposes_optional_create_titles_and_the_agent_title_routes`
  proves the request and response contract.

- The tree lists each file at the head and each deleted file, against the merge base
  (`task_browse.rs::the_tree_lists_each_file_at_the_head_and_each_file_deleted_since_the_base`,
  `::the_tree_compares_the_head_with_the_merge_base`).
- A merged task reads its merge commit against the first parent
  (`task_browse.rs::a_merged_task_reads_its_merge_commit_against_its_first_parent`).
  A branch on an unborn base reads against the empty tree
  (`::a_task_on_an_unborn_base_reads_its_whole_branch_as_added`).
- A file read answers the committed contents, and no text for a large or binary file
  (`task_browse.rs::a_file_is_read_at_the_head_and_never_from_the_working_tree`,
  `::a_large_or_binary_file_answers_no_text`).
- A name that is not UTF-8 is listed quoted and reads back
  (`task_browse.rs::a_name_that_is_not_utf8_is_listed_quoted_and_reads_back`).
- The diff takes `stat` and `path` (`task_browse.rs::the_task_diff_takes_a_stat_and_a_path`).
  A bad path and an absent file are refused (`::a_path_that_is_no_file_at_the_head_is_refused`).
  A task with no branch answers 409 (`::a_task_with_no_branch_answers_a_conflict`).
- The task of a review or a babysit reads the change of its request
  (`pull_request_reviews.rs::the_reads_of_a_review_task_answer_the_change_of_its_request`,
  `pull_request_babysit.rs::the_reads_of_a_babysit_task_answer_the_change_of_its_request`),
  also after the request merged and its row went
  (`pull_request_reviews.rs::the_reads_of_a_finished_review_task_outlive_the_row_of_its_request`).
  With the row gone, a range that is not known answers the range error
  (`::a_review_task_whose_range_is_not_known_answers_the_range_error`).
- An explainer reads the change its explanation started on
  (`explanations.rs::a_commit_made_since_the_start_moves_neither_the_diff_nor_the_check`).
- The start of an explanation emits `explanation_updated` with the DTO
  (`explanations.rs::a_start_answers_running_with_its_session_and_a_second_one_is_refused`),
  and so does a start that answers a kept one
  (`explanations.rs::a_start_on_a_kept_key_answers_the_kept_explanation_and_starts_nothing`).
- The OpenAPI document names the routes and their types
  (`task_browse.rs::the_openapi_document_names_the_task_reads`).

- The question routes list the open questions with their forms, refuse a
  malformed, unknown or second answer, and answer 404 for an unknown session
  (`questions.rs::a_question_waits_for_a_person_in_every_permission_mode`,
  `::a_malformed_or_unknown_answer_is_refused`,
  `::the_questions_of_an_unknown_session_are_not_found`).
- Dependency controls: `remote_tasks.rs::source_dependency_controls_are_audited_repeatable_and_fenced_by_draft_revision`,
  `::dependency_controls_keep_agent_restrictions_and_generic_user_permissions`,
  `::failure_racing_authorization_admits_exactly_one_draft_outcome`, and
  `::old_dependency_operation_replays_cannot_reset_a_newer_failure`, and
  `::a_dependency_retry_remains_blocked_without_new_source_authorization`.


- `remote_tasks.rs::the_remote_protocol_and_context_are_in_the_published_schema` proves the additive API contract.
  `::authorization_starts_one_saved_workflow_without_a_source_connection` proves task reads, history, usage, and diffs.


- `POST /v1/sessions/{id}/switch` is in the OpenAPI document with
  `SwitchSessionRequest`, and answers a `SessionDto` that carries
  `switched_from`
  (`switch.rs::the_switch_endpoint_is_in_the_openapi_document`).
- A `merge_commit` that starts with `-` or holds a non-hex character is
  refused with 422 on the step-complete route
  (`workflow_steps.rs::a_task_walks_develop_review_merge_with_one_agent_per_column`)
  and on the transitions route
  (`task_failure.rs::a_malformed_merge_commit_is_refused_on_the_transitions_route`).

- Learned permission routes list, get, delete and widen or narrow by `PUT`,
  refuse `POST` with 405, publish complete events for a create, an update by
  key or by `PUT`, and a delete, and the OpenAPI document names `key`,
  `level`, `family`, `risk_tags`, `scope` and `UpdateLearnedPermissionRequest`,
  with `level` and `scope` as enums. `PUT` answers 404
  `learned_permission_not_found` for an unknown id and 422 `invalid_request`
  for a scope that is neither `repository` nor `all`
  (`learned_permissions.rs::learned_permission_routes_read_and_delete_and_publish_fat_events`).

- An HTTP mutation emits a fat event
  (`events.rs::http_mutation_emits_a_fat_event`), a transition carries its
  cause (`::http_transition_emits_task_updated_with_its_transition`), a
  scheduler transition emits without HTTP
  (`::scheduler_transition_emits_task_updated_without_http`), and the
  launcher's session writes emit session events
  (`::launcher_session_writes_emit_session_events`).
- The stream opens with a heartbeat, filters, and resyncs a lagging client
  (`events.rs::sse_stream_opens_with_a_heartbeat`,
  `::sse_stream_frames_events_and_honours_its_filters`,
  `::sse_stream_signals_resync_and_closes_when_a_client_lags`).
- Loopback TCP configuration, Host and Origin checks, CORS, streams, terminal
  upgrades, and the socket's Host and Origin checks and CORS are covered by
  (`config.rs::tcp_listener_requires_a_loopback_address_at_start_and_check`,
  `config.rs::tcp_allowed_origins_require_serialized_origins`,
  `socket.rs::socket_is_owner_only_when_created`, and
  `events.rs::cors_allows_preflight_and_cross_origin_calls`,
  `events.rs::the_socket_allows_the_app_origin_and_refuses_another`,
  `events.rs::the_real_socket_client_can_reach_the_socket_router`).
- A body with a field its DTO does not declare is refused, and the refusal
  names the field
  (`unknown_fields.rs::an_unknown_field_is_refused_and_named`).
- A goal is created with the `workflow` its request names, or its first
  repository's default, and `GoalDto` carries its columns
  (`workflow_steps.rs::a_goal_takes_the_repository_default_and_snapshots_its_workflow`);
  the OpenAPI document describes the step routes and every workflow field,
  and nothing of a landing
  (`workflow_steps.rs::openapi_describes_the_step_routes_and_workflow_fields`).
- The two AI permission paths, their schemas and the
  `ai_permissions_updated` kind are in the OpenAPI document
  (`ai_permissions.rs::the_endpoints_the_schemas_and_the_event_are_in_the_openapi_document`),
  and a change of the settings reaches the stream
  (`::turning_on_a_listed_decision_model_is_ready_and_says_so_on_the_stream`).
- The session query, the page DTO, the session `host` and `host_daemon_id` appear in OpenAPI
  (`session_list.rs::the_query_and_the_page_are_in_the_openapi_document`).
- A far task row and a far session row carry the worker's daemon ID, and a local row this daemon's
  (`far_tasks::source_references::a_far_task_row_names_the_worker_daemon_and_a_local_task_row_its_own`,
  `::a_goal_or_task_filter_lists_the_worker_sessions_of_far_tasks`).
- Removed creation routes refuse posts (`session_list.rs::removed_session_creation_routes_refuse_posts`).
- Five sessions at limit two produce three ordered pages
  (`session_list.rs::five_sessions_at_limit_two_are_three_pages_newest_first`).
- Agent, goal, directory and title filters select Ariadne work
  (`session_list.rs::agent_goal_directory_and_title_narrow_ariadne_sessions`).
- The default window covers seven days; explicit bounds and `all` replace it
  (`session_list.rs::the_default_page_holds_the_last_seven_days_and_all_widens_it`).
- Task, seat, status and attention filters select their session rows
  (`session_list.rs::task_narrows_the_listing_to_one_tasks_sessions`,
  `::seat_narrows_the_listing_to_one_seat`, `::status_narrows_the_listing_to_one_status`,
  `::attention_narrows_the_listing_to_the_sessions_waiting_on_somebody`).
- Cursors preserve submillisecond activity and break ties by agent, then session id.
  Directory boundaries and activity bounds are inclusive
  (`session_list.rs::cursor_preserves_precision_and_breaks_ties_by_agent_then_session`).
- Migrations 0002 and 0003 remove unowned sessions, the rows that reference
  them and the title column, preserving seated sessions and their rows
  (`crates/ariadne-store/tests/session_migration.rs::upgrade_removes_unowned_sessions_and_their_rows`).
- A database that already ran 0002 and kept the removed sessions' rows opens
  once 0003 clears them
  (`crates/ariadne-store/tests/session_migration.rs::upgrade_clears_rows_an_earlier_session_removal_left_behind`).
- Invalid cursors return `invalid_cursor` (`session_list.rs::an_unreadable_cursor_is_refused`).
- A goal or task filter lists far task sessions, ended ones too, with their host
  (`far_tasks::source_references::a_goal_or_task_filter_lists_the_worker_sessions_of_far_tasks`).
- Paging and `total` cover the merged rows
  (`far_tasks::source_references::pages_and_total_cover_the_merged_local_and_far_rows`).
- A worker that does not answer keeps the local rows and is named in `unreachable_hosts`
  (`far_tasks::source_references::a_worker_that_does_not_answer_keeps_the_local_rows_and_names_its_host`,
  `::a_worker_that_stalls_its_answer_body_keeps_the_local_rows_and_names_its_host`).
- Every event the runtime reports is acted on, a lifecycle event moves the
  status and raises nothing, and a wait on the user is raised and never
  reads as liveness
  (`http/classify.rs::every_event_the_runtime_reports_is_acted_on`,
  `::a_lifecycle_event_moves_the_status_and_raises_nothing`,
  `::a_wait_on_the_user_is_raised_and_never_reads_as_liveness`,
  `::an_answered_ask_hands_control_back_to_the_agent`), and an event's
  internal id is its session's
  (`::an_events_internal_id_is_its_sessions_and_nothing_elses`).
- Ingested events raise and clear session attention
  (`events.rs::ingested_events_raise_and_clear_session_attention`,
  `::an_idle_report_clears_the_stall_and_the_error_and_nothing_else`,
  `::a_permission_request_flags_the_session_as_blocked`), and not on an agent
  nobody waits on (`::the_agent_of_a_column_the_task_has_left_raises_no_attention`,
  `::an_orchestrator_of_a_finished_goal_raises_no_attention`).
- An event from a launch the session has moved past is recorded and changes
  nothing, all but its `session_end`, which is not recorded
  (`events.rs::an_event_from_a_launch_the_session_has_moved_past_changes_nothing`),
  and the usage it carries is kept
  (`acp_console.rs::a_relaunch_over_a_running_turn_keeps_what_the_old_launch_spent`).
- The trajectory routes answer the snapshot, its stream, the pages of
  turns and steps, a call's detail and a blob (040), and are in the OpenAPI
  document
  (`trajectory.rs::the_stream_sends_a_snapshot_then_updates_and_text_as_appends`,
  `trajectory.rs::a_call_detail_gives_its_command_its_progress_and_raw_data_on_demand`,
  `docs.rs::the_committed_api_pair_holds_every_trajectory_type`).
- The live-only console events reach neither the events listing nor the
  domain stream
  (`acp_console.rs::the_events_listing_and_the_domain_stream_carry_no_chunk`).
- What an event moves lands with the status last
  (`events.rs::an_events_status_is_the_last_thing_it_moves`), and the status
  write is guarded against a retirement racing it
  (`store.rs::a_status_is_only_ever_written_while_the_session_is_still_live`)
  and against a relaunch racing it
  (`store.rs::a_status_is_only_written_for_the_launch_it_was_decided_for`).
- An agent event's `summary` reads a tool call as its action and its subject,
  the agent's own words where the payload carries any, a path relative to the
  cwd and never the cwd itself, one flattened line cut at 200 characters, and
  `…` where nothing of it can be read
  (`http/classify.rs::a_tool_call_reads_as_its_action_and_its_subject`,
  `::the_agents_own_words_are_shown_where_the_payload_carries_them`,
  `::a_payload_with_nothing_readable_but_its_cwd_summarizes_to_an_ellipsis`,
  `::a_path_under_the_cwd_prints_relative_and_the_cwd_never_appears`,
  `::a_long_summary_is_cut_at_200_characters`), an answered permission says
  who answered and why the model did not
  (`::an_answered_permission_says_who_answered_and_why_the_model_did_not`), and it reaches both
  `GET /v1/events` and the SSE stream
  (`events.rs::an_events_summary_reaches_the_snapshot_and_the_stream_alike`).
- A domain stream frame for an agent event carries no payload
  (`events.rs::a_domain_stream_frame_for_an_agent_event_carries_no_payload`),
  while `GET /v1/events` carries the whole of it
  (`events.rs::the_events_listing_still_carries_the_whole_payload`). `ariadne events`
  prints an agent event the same read off the listing as off the stream
  (`commands/events.rs::an_agent_event_reads_the_same_recorded_as_it_does_live`),
  and the desktop app, which refetches on the frame, still shows a session's
  activity (`events/dispatch.test.ts::agent events`).
- A usage report is read whole, and a malformed one is dropped while its
  event still lands
  (`http/classify.rs::an_event_reports_the_totals_of_the_transcript_it_names`,
  `::an_absent_or_malformed_report_is_no_news`,
  `events.rs::a_malformed_report_is_dropped_and_its_event_still_lands`).
- Usage rolls up to the task and the goal
  (`events.rs::reported_usage_rolls_up_to_the_task_and_the_goal`,
  `store.rs::a_tasks_usage_groups_every_session_of_an_agent_together`,
  `::a_goals_usage_is_grouped_by_seat_and_counts_its_orchestrator`), many
  goals read in one batch read what each reads alone
  (`store.rs::the_parts_of_many_goals_are_what_each_goal_reads_alone`), a source
  replaces its own totals
  (`store.rs::a_source_replaces_its_own_totals_and_sources_add_up`), a
  session that reported nothing reads as zeros
  (`events.rs::a_session_that_has_reported_nothing_reads_as_zeros`), and
  usage goes with its session
  (`store.rs::usage_goes_when_the_session_it_belonged_to_does`).
- Each row of `GET /v1/tasks` holds the parts of its own task
  (`task_list.rs::each_row_of_the_list_holds_the_parts_of_its_own_task`), and
  the list runs as many queries for many tasks as for few
  (`task_list.rs::the_list_runs_as_many_queries_for_many_tasks_as_for_few`).
- A page of `GET /v1/tasks` holds 50 tasks by default and 200 at most, newest
  first, and its cursor continues the list
  (`task_list.rs::a_page_holds_50_tasks_by_default_and_200_at_most`). An
  unreadable cursor is refused
  (`::an_unreadable_cursor_of_the_task_list_is_refused`), and a row holds only
  what a list shows (`::a_row_holds_only_what_a_list_shows`). The row of a review
  or babysit task names its `operation`, and no other row has that field
  (`::the_row_of_a_review_or_babysit_task_names_its_operation`). The row of a task
  with no workflow names the model and the effort of its one agent
  (`::each_row_of_the_list_holds_the_parts_of_its_own_task`), and 200 such rows
  stay below 100 KB
  (`::a_full_page_of_tasks_with_no_workflow_stays_below_100_kb`). `live` leaves the
  work of ended goals out of every page
  (`::the_live_tasks_are_those_of_live_goals_and_the_unended_ones_with_no_goal`).
- The session entry of an agent names its column
  (`workflow_steps.rs::a_sessions_step_is_its_staffed_agents_column`).
- A context update changes the session DTO before its turn ends
  (`acp_console.rs::context_updates_keep_the_sessions_window_current_while_it_runs`).
- The ACP runtime maps standard and quota prompt usage, adds up one launch's
  turns, adds a resumed launch, leaves a silent response at zero, and rolls
  totals up (`acp_console.rs::standard_prompt_usage_adds_up_a_launchs_turns_and_rolls_up`,
  `::quota_prompt_usage_takes_precedence_over_standard_usage`,
  `::a_prompt_without_usage_keeps_zero_totals_and_records_stop`,
  `::resumed_prompt_usage_adds_a_new_launch_total`,
  `acp.rs::prompt_usage_maps_each_adapter_shape_and_prefers_quota`).
- The transcript readers and the prompt response fill the cache-write counter
  (`transcript_usage.rs::a_claude_session_counts_each_request_once_with_its_subagents`,
  `acp_console.rs::standard_prompt_usage_adds_up_a_launchs_turns_and_rolls_up`,
  `acp.rs::prompt_usage_maps_each_adapter_shape_and_prefers_quota`).
- A new session of each agent reads a cost: a claude request at the price of its
  own model, a subagent's included, and the task and the goal the sum
  (`it/usage_cost.rs::a_claude_session_costs_each_request_at_the_price_of_its_own_model`),
  a codex rollout at the price of the model it names
  (`::a_codex_session_costs_at_the_price_of_the_model_its_rollout_names`), and an
  antigravity response at the price of the session's model
  (`::an_antigravity_session_costs_its_responses_at_the_price_of_its_model`). A
  resumed codex session prices no token of the launch before
  (`::a_resumed_codex_session_prices_no_token_of_the_launch_before`).
- A cost that claude reports replaces the computed one
  (`it/usage_cost.rs::a_cost_that_claude_reports_replaces_the_computed_one`,
  `ariadne-store/tests/usage_cost.rs::a_reported_cost_replaces_the_computed_cost_of_its_launch`),
  leaves the counters
  (`::a_cost_reported_without_counters_leaves_the_counters`), counts one time
  where a resume carries its total on
  (`::a_total_that_carries_on_after_a_resume_counts_once`,
  `::a_total_carried_on_over_the_upgrade_counts_once`), and adds up where a
  resume starts it again
  (`::a_total_that_starts_again_after_a_resume_adds_up`). A total that carries on
  holds what was spent after the last report
  (`::a_total_that_carries_on_holds_what_was_spent_after_the_last_report`) and a
  launch that reported nothing
  (`::a_total_that_carries_on_holds_a_launch_that_reported_nothing`). A total
  reported before its usage keeps its amount until the usage arrives
  (`::a_total_reported_before_its_usage_keeps_its_amount_until_the_usage_tells`,
  `it/usage_cost.rs::a_restarted_total_reported_before_its_usage_adds_to_the_launch_before`),
  also where the turn is cut before it
  (`::a_total_of_an_interrupted_turn_with_no_usage_adds_to_the_launch_before`).
  The saved total of the conversation says what a total carries on, with no usage
  read (`::a_total_of_an_interrupted_turn_holds_what_the_conversation_saved`,
  `transcript.rs::a_resumed_claude_launch_carries_the_last_total_its_conversation_saved`,
  `ariadne-store/tests/usage_cost.rs::a_total_holds_what_the_agent_says_it_carried_on`).
  A launch with a lower id than the one it resumes comes after it
  (`::a_resumed_launch_with_a_lower_id_comes_after_the_one_it_resumes`), the late
  usage of an earlier launch counts one time
  (`ariadne-store/tests/usage_cost.rs::the_late_usage_of_an_earlier_launch_counts_once`),
  and the end of a turn settles it
  (`ariadne-store/tests/usage_cost.rs::the_end_of_a_turn_settles_what_earlier_launches_spent`).
  A report seen again
  changes no cost
  (`::a_report_seen_again_after_a_newer_one_changes_no_cost`).
- Each kind of token takes its own price, and no token counts two times
  (`ariadne-core/src/models.rs::each_token_is_priced_once_at_the_price_of_its_kind`).
  Each model of a launch takes its own price
  (`ariadne-store/tests/usage_cost.rs::each_model_of_a_launch_takes_its_own_price`).
- A write prices only what it adds, and a later price changes no stored cost
  (`ariadne-store/tests/usage_cost.rs::a_write_prices_what_it_adds_and_a_later_price_changes_no_stored_cost`).
- A model with no price has an empty cost
  (`it/usage_cost.rs::a_session_whose_model_has_no_price_has_an_empty_cost`,
  `coding_models.rs::a_model_of_a_gateway_takes_no_price_of_the_vendor_model_it_is_named_after`),
  and a total adds only the parts that have one
  (`ariadne-store/tests/usage_cost.rs::a_model_with_no_price_gets_no_cost_and_a_total_adds_the_rest`,
  `ariadne-core/src/models.rs::a_sum_has_the_cost_of_the_parts_that_have_one`).
- The upgrade gives past usage one estimated cost, one time, and changes no
  counter and no row
  (`ariadne-store/tests/usage_cost.rs::an_upgrade_gives_past_usage_one_estimated_cost_and_changes_no_counter`,
  `it/usage_cost.rs::the_daemon_gives_past_usage_its_cost_when_it_starts`), at the
  price of what the session's alias runs
  (`::past_usage_takes_the_price_of_what_the_alias_of_its_session_runs`). The
  first start settles all of it, also where an agent does not answer
  (`::the_first_start_settles_all_past_usage_when_an_agent_does_not_answer`), and
  the task and the goal that hold it have an estimated cost
  (`::a_task_and_a_goal_that_hold_past_usage_have_an_estimated_cost`).
- A launch that outlives the upgrade keeps its estimate and prices only the rest,
  until a report replaces it
  (`ariadne-store/tests/usage_cost.rs::a_launch_that_outlives_the_upgrade_keeps_its_estimate_and_prices_the_rest`,
  `::a_first_write_with_no_price_keeps_the_estimate_of_past_usage`,
  `::the_first_write_after_the_upgrade_prices_only_the_new_tokens`,
  `::past_usage_that_cannot_be_told_apart_is_never_priced_again`,
  `it/usage_cost.rs::a_launch_that_outlives_the_upgrade_pays_for_its_new_requests_alone`,
  `::an_antigravity_launch_that_outlives_the_upgrade_pays_for_its_new_turn_alone`,
  `transcript.rs::the_past_usage_of_a_codex_launch_is_what_its_total_was_spent_on`,
  `::the_past_usage_of_a_claude_launch_follows_the_times_of_its_files`).
- A resumed launch whose transcript holds nothing of it counts its prompt
  responses
  (`it/usage_cost.rs::a_resumed_launch_with_nothing_in_its_transcript_counts_its_prompt_responses`).
- A running Antigravity turn shows its tokens and its cost, at the price of
  its transcript's model without the effort
  (`it/usage_cost.rs::an_antigravity_session_shows_its_tokens_and_cost_while_its_turn_runs`).
  A line written after its turn takes its model's price with no next turn
  (`::an_antigravity_line_written_after_its_turn_takes_its_models_price`), or
  when the agent ends
  (`::an_antigravity_launch_reads_its_late_line_when_it_ends`). It leaves the
  running turn its own requests
  (`::an_antigravity_line_of_an_earlier_turn_leaves_the_running_turn_its_requests`).
  A transcript that appears after a turn keeps two prompts of one second apart
  (`::an_antigravity_transcript_that_appears_after_a_turn_keeps_prompts_of_one_second_apart`),
  a resumed launch counts only the requests it adds, also where a line of the
  earlier launch arrives late
  (`::a_resumed_antigravity_session_counts_only_the_requests_it_adds`). An
  earlier launch's transcript that appears after a resume adds nothing
  (`::a_resumed_antigravity_session_skips_a_late_earlier_prompt_of_the_same_second`,
  `transcript.rs::a_resumed_antigravity_launch_takes_no_earlier_prompt_of_the_same_second`).
  A transcript that appears between turns counts once
  (`::an_antigravity_transcript_that_appears_between_turns_counts_once`), and
  one that appears just before the agent ends is read then
  (`::an_antigravity_launch_finds_its_transcript_when_it_ends`), a
  transcript with no usage keeps the figures of the prompt responses
  (`::an_antigravity_transcript_with_no_usage_keeps_the_prompt_responses_figures`),
  a turn whose response reports no usage keeps its requests
  (`transcript.rs::an_antigravity_turn_with_no_reported_usage_keeps_its_requests`),
  and a launch saved without the Antigravity home reads no Antigravity
  transcript
  (`transcript.rs::a_launch_saved_before_the_antigravity_home_reads_no_antigravity_transcript`),
  and reads no file while idle
  (`transcript.rs::a_launch_with_no_antigravity_home_owes_no_lines`).
- A daemon that takes a relayed Antigravity launch over keeps the figures of
  its ended turns
  (`it/usage_cost.rs::a_reconnected_antigravity_launch_keeps_the_figures_of_its_ended_turns`),
  and a cache write is a part of one model's input
  (`transcript.rs::antigravity_cache_writes_are_a_part_of_one_models_input`).
- A prompt with no line delays the tokens of the next turn until it ends
  (`it/usage_cost.rs::an_antigravity_prompt_with_no_line_delays_the_tokens_of_the_next_turn`),
  and a resumed launch after it keeps the figures of its responses
  (`::a_resumed_antigravity_launch_after_a_prompt_with_no_line_keeps_its_response_figures`).
  The running turn's figure rises where its lines hold more than the ended
  turns spent
  (`::an_antigravity_request_above_the_ended_turns_raises_the_figure_after_a_prompt_with_no_line`).
- A Codex session stores its rollout's `total_token_usage`, not its prompt
  response (`transcript_usage.rs::a_codex_session_stores_its_rollouts_total_not_its_prompt_response`);
  a Claude session counts each request once, its subagents' included
  (`::a_claude_session_counts_each_request_once_with_its_subagents`); a
  running turn's figure moves before its `stop`
  (`::a_running_turns_figure_moves_before_its_stop`); two launches of one
  session add up (`::two_launches_of_one_codex_session_add_up`); and a
  session with no transcript keeps its prompt response's figure
  (`::a_session_without_a_transcript_keeps_its_prompt_responses_figure`).
  A restart inside one launch adds its segments, a resumed launch counts
  only what it appends, a file that first appears after a resumed launch
  starts is all new, a resumed Claude launch counts only the requests it
  adds, a line still being written waits for its end, no
  file reads as no figure, and the Claude project is named after the real path
  (`transcript.rs::a_codex_restart_inside_one_launch_adds_its_segments`,
  `::a_resumed_codex_total_that_carries_on_leaves_the_earlier_launch_out`,
  `::a_resumed_codex_total_that_starts_again_above_the_last_one_counts_whole`,
  `::a_resumed_codex_total_equal_to_the_last_one_is_a_new_request`,
  `::a_resumed_launch_counts_only_what_it_appends`,
  `::a_rollout_that_first_appears_after_a_resumed_launch_starts_is_all_new`,
  `::a_resumed_claude_launch_counts_only_the_requests_it_adds`,
  `::a_line_still_being_written_waits_for_its_end`,
  `::no_transcript_reads_as_none`,
  `::a_claude_project_is_named_after_the_real_path`).
- Every registry agent is listed with its flags
  (`agents.rs::every_registry_agent_is_listed_with_its_flags_and_its_defaults`),
  flags are replaced whole
  (`::flags_are_replaced_whole_and_the_defaults_stay_readable`), an unknown
  agent is refused by name (`::an_unknown_agent_is_refused_by_name`), and a
  launch takes its flags from the config
  (`::a_launch_takes_its_flags_from_the_agent_config`).
- `doctor` reports every registry agent, the tools, its own paths, and an
  unwritable worktree root
  (`doctor.rs::every_registry_agent_is_reported_with_what_discovery_made_of_it`,
  `::the_tools_a_session_and_a_published_task_need_are_reported`,
  `::the_paths_are_this_daemons_own_and_are_left_as_they_were`,
  `::a_worktree_root_the_daemon_cannot_write_is_reported_as_such`).
- The documentation page, its CSS and JavaScript assets, and the schema it
  loads are served by the daemon
  (`docs.rs::swagger_serves_its_page_assets_and_the_daemons_schema`).
- Every endpoint is in the OpenAPI document
  (`acp_console.rs::the_cancel_endpoint_is_in_the_openapi_document`,
  `acp_terminal.rs::the_terminal_endpoint_and_its_messages_are_in_the_openapi_document`,
  `doctor.rs::endpoint_is_in_the_openapi_document`,
  `models.rs::endpoint_is_in_the_openapi_document_with_nothing_to_filter_by`).
- A `config.toml` that names an unknown key stops the daemon
  (`config.rs::an_unknown_key_stops_the_daemon`).
- Automatic switching defaults on, and a configured exhausted-pattern list
  replaces the shipped list (`config.rs::a_config_file_that_says_nothing_keeps_every_default`,
  `config.rs::exhausted_settings_are_read_and_the_pattern_list_replaces_the_default`).
- ACP registry endpoints expose the cached result and refresh it on demand
  (`acp_discovery.rs::the_api_lists_an_installed_index_agent_and_one_user_agent`,
  `::discovery_refreshes_on_demand`). Refresh downloads the configured index
  (`::refresh_downloads_the_configured_index_and_lists_its_agents`)
  and still returns the agent list after failed downloads or refused documents
  (`::a_failed_download_keeps_the_index_and_still_reprobes`,
  `::a_refused_document_keeps_the_index_and_still_reprobes`). A
  plain `http` registry URL is refused, loopback included, and a redirect to
  `http` is refused the same way
  (`acp_discovery.rs::tests::a_plain_http_registry_url_is_refused`,
  `::http_to_a_loopback_host_is_still_refused`,
  `::https_fetch_refuses_a_redirect_to_a_plain_http_location`). An index
  entry naming a shell interpreter — directly, behind a launcher such as
  `env`, or in any case — or carrying a bundled `-c`-shaped flag such as
  `-lc`, cannot be installed, and the rest of the index still loads
  (`agent_install.rs::an_entry_that_names_a_shell_cannot_be_installed`,
  `acp_index.rs::tests::each_spelling_of_a_shell_is_refused`). `env -S`
  and `--split-string` are refused outright, a string this check cannot
  promise to parse correctly included, and the same whether `-S` stands on
  its own or is attached to or bundled with another short option (the same
  two tests).
- A descending page is the events recorded last, newest first
  (`events.rs::the_newest_page_is_the_events_recorded_last`,
  `store.rs::a_descending_page_answers_the_newest_events_newest_first`), and a
  page that asks for no order is still the oldest, oldest first
  (`events.rs::a_page_with_no_order_is_the_oldest_events_oldest_first`).
- `before` walks a descending page further back
  (`events.rs::a_before_page_walks_back_from_the_newest_page`,
  `store.rs::a_before_cursor_pages_back_past_the_newest_page`).
- A far session or far task read of `GET /v1/events` comes from its worker under `far~` ids
  (`far_tasks::source_references::far_session_and_task_events_come_from_the_worker_under_far_ids`,
  `::far_events_of_another_task_goal_or_session_answer_nothing`,
  `::far_events_keep_the_scope_of_the_source_task_and_goal`,
  `::a_worker_session_of_another_task_is_no_far_event_source`,
  `::far_events_name_a_different_worker_or_an_unreachable_one_by_error`).
- A goal's events are the ones its sessions and its tasks reported, an event
  with no session included
  (`events.rs::a_goals_events_are_what_its_sessions_and_its_tasks_reported`),
  and a deleted goal leaves none of them behind
  (`store.rs::deleting_a_goal_leaves_no_event_of_its_sessions_or_its_tasks`).
- A payload reads back word for word however long it is, a payload above a
  kilobyte is stored smaller than it reads, one too short to shrink is stored
  as it came, and the row is written and read back by one statement
  (`store.rs::a_hundred_kilobyte_payload_reads_back_word_for_word`,
  `::a_payload_above_a_kilobyte_is_stored_smaller_than_it_reads`,
  `events.rs::an_event_is_written_and_read_back_by_one_statement`,
  `::a_codec_this_build_does_not_know_is_a_decode_error`).

## Known gap

An agent with no transcript found falls back to its prompt responses. An
adapter that reports neither supported usage shape then leaves its session,
task and goal usage at zero, and that fallback is only as whole as the
adapter makes it: codex-acp answers a prompt with the usage of the turn's
last model request, not of the turn.

Claude Code shortens a project slug longer than 200 characters and adds a
hash; such a worktree's transcript is not found, and the launch falls back.
A Claude Code resume that writes a new file under a new id is not followed
either.

Claude bills a cache write that lives one hour at two times the input price.
The price table has only the price of a five-minute one, so the computed cost
of such a write is too low. The next cost that claude reports corrects it. A
backfilled cost stays too low, because the usage of an earlier release has no
cache-write counter and prices those tokens as fresh input.

Where the transcript of a resumed claude conversation is not found, its saved
total is not known. If such a launch reports a cost and ends before any of its
usage is read, all of that total is its cost.

Where claude does not answer the first start after the upgrade, the past
sessions on its aliases keep an empty cost.

An Antigravity prompt that never gets a `USER_INPUT` line makes the count of
rule 16 one too high. A later turn's line then reads as an earlier prompt's.
While that turn runs, its requests are not added to what the ended turns
spent. The figure rises only where the lines of the launch hold more than
that. Below it, a line can still move tokens to its model's price. A resumed launch
can lag like this for all of its turns, and it keeps the price of the
session's model for a request that it takes for an earlier launch's. The
tokens at the end of each turn still match the prompt responses. In 40 real
sessions, each recorded prompt that started a turn had its line. A message
that went into a running turn was not measured.

## Sources

`crates/ariadne-api/`, `crates/ariadne-daemon/src/http/`,
`crates/ariadne-daemon/src/http/classify.rs`,
`crates/ariadne-daemon/src/http/events.rs`,
`crates/ariadne-daemon/src/bus.rs`, `crates/ariadne-store/src/events.rs`,
`crates/ariadne-store/src/usage.rs`,
`crates/ariadne-daemon/src/transcript.rs`,
`crates/ariadne-daemon/src/prices.rs`.
