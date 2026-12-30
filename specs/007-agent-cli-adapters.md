---
id: agent-cli-adapters
status: current
updated: 2026-12-30
areas: [daemon, core]
commits: [ed1c40d3, 03fbf02d, 090c5158, e94647fd, a69b953f, 03f9c8b7]
tests:
  - crates/ariadne-daemon/tests/it/adapters.rs
  - crates/ariadne-daemon/tests/it/agents.rs
  - crates/ariadne-daemon/tests/it/acp_discovery.rs
  - crates/ariadne-daemon/tests/it/agent_install.rs
  - crates/ariadne-daemon/tests/it/acp_runtime.rs
  - crates/ariadne-daemon/tests/it/resume.rs
  - crates/ariadne-daemon/tests/it/skill_documents.rs
  - crates/ariadne-daemon/src/acp.rs
---

# Agent launch

How Ariadne launches an agent: which agents there are, what discovery learns
about each, and what one launch is made of — the command, the environment,
the launch file, and the resume.

Every agent is an ACP agent in the daemon's registry. A launch runs the
registry command of the agent the session's pin names, as a child of the
daemon, and the ACP runtime (021) drives it from the launch file this spec
describes. What Ariadne installs, and how, is 043.

## Scope

In: the agent registry, discovery and the capabilities it caches, the flags
each agent is launched with, the launch plan and its launch file, the session
context in the environment, the skill documents on disk, and resuming or
reviving a session.

Out: the process and the protocol conversation (021), the model catalog and
where a pin is set (011), what the session is briefed with (006), and what a
skill says (017).

## Behavior

1. The registry holds the agents of the ACP registry index that Ariadne
   installed (043, rules 1 to 5), and every `[[acp_agents]]` entry of the
   daemon config, each an `id`, a `command`, and an optional `icon`. A program
   on `PATH` is never a registry agent. `GET /v1/acp-agents` lists the
   installed agents first, then the configured ones, then each other entry of
   the index (043, rule 38), each with the `source` it came from — `registry`
   or `config`. Each also carries an optional `icon`: the `icon`
   configured on an `[[acp_agents]]` entry, else the URL the index gives its
   id, and null where neither names one. `GET /v1/acp-agents/{id}/icon`
   proxies only the HTTP(S) icon URL recorded for a known agent, verifying an
   `image/*` response within 1 MiB and isolating it with a sandbox CSP and
   `nosniff`. The index is vendored as a snapshot
   (`crates/ariadne-daemon/acp-registry/`).
2. The id of a configured entry is any non-empty word without `:`, the
   delimiter that splits a pin into its agent and its model. A configured
   entry whose id an installed agent already holds replaces that agent, where
   it stands: the configured command is the one that is probed and launched.
   Between configured entries the first holder of an id keeps it, in
   configuration order. A configured entry with a taken id, an empty id, or an
   id with `:` is listed as rejected with the reason on it, is never probed,
   and never answers for its id. An entry of the index with an id outside 043
   rule 3 is skipped.
3. Discovery probes every installed and configured agent at once: it starts
   the command — for an installed agent, the program of its record (043, rule
   23) — runs `initialize`, and caches what it measured. An agent's catalog — its
   models and efforts — comes off a `session/new`, and the store keeps it
   under the command and the version the agent reported in `initialize`
   (`agentInfo.version`). A daemon start opens a session only on an agent
   whose command and version have no kept catalog, or whose catalog lacks a
   default model. The store keeps the repaired catalog. An agent that reports
   no version is read on every start. So is a kept catalog that no longer
   reads, such as one without the option names that 045 needs.

   Startup downloads nothing. It takes the stored index only when its fetch
   time is after the shipped snapshot's date at midnight UTC. Otherwise,
   it takes the snapshot. `POST /v1/acp-agents/refresh` downloads the index
   from `acp_registry_url`, then reads every catalog again. It installs
   nothing. The default URL is
   `https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json`.
   `Timeouts::registry_download` bounds the download to 30 seconds.
   The store keeps one row: the URL, accepted document, and fetch time.
   Each good download replaces it. A failed download or refused document
   logs a warning and keeps the last good copy. Refresh still probes
   every agent, and returns the agent list.

   Discovery replaces the cache as one snapshot. The session a read
   opens is closed (`session/close`) where the agent advertises it. No
   prompt is ever sent, since a prompt is a model turn the agent bills. A
   probe has five seconds; one that runs out is rejected with every
   capability it measured before it did, and carries the catalog the store
   kept for its command — the agent's last word on its models, which
   silence does not take back. The models it offers are replaced by an
   answer or by nothing at all.
4. An agent is `ready` only when it negotiates ACP version 1, opens a
   session — now, or at the version its kept catalog was read from — and
   offers a model option with at least one choice. Anything short of that is
   `rejected`, with the reason on the entry.
5. A ready agent that lacks an optional capability is degraded, one flag per
   gap: `no_efforts` for no effort option and `no_restart_resume` for no `session_load`.
6. `GET /v1/models` lists the models of every agent whose catalog the
   registry knows: what a ready agent has just answered, and what a kept
   catalog holds for an agent whose probe ran out of time. An agent that
   answered and was rejected has no catalog and offers no model.
7. Each installed or configured agent has one list of extra flags. `GET
   /v1/agents` lists every such agent with its flags and an empty
   `default_flags`.
   `PUT /v1/agents/{id}` replaces the list whole, an empty list included, and
   refuses an id the registry does not hold by name.
8. A launch runs the command of the agent the pin names, with that agent's
   flags behind it: the program of the record of an installed agent (043,
   rules 23 to 25), or the `command` of a configured entry. The flags are read
   on every launch, spawn and
   resume alike, and the launch adds no flag of its own.
9. The pin is `<agent>:<model>` (011). The agent is told only the model half,
   and the effort only where the session pinned one. Both come off the
   session row, so no launch of a session moves either.
10. A staffed launch carries the session context in its environment —
   `ARIADNE_SESSION_ID`, `ARIADNE_LAUNCH_ID`, `ARIADNE_GOAL_ID`,
   `ARIADNE_SEAT`, `ARIADNE_SOCKET`, and `ARIADNE_TASK_ID` for a task seat —
   and runs in the seat's worktree, or the repository for the orchestrator.
   Every `codex-acp` process also carries `INITIAL_AGENT_MODE` set to
   `agent-full-access`, so its sessions never hand an approval to Codex's
   guardian sub-agent. It also carries `CODEX_CONFIG` with the feature
   `default_mode_request_user_input` on, so Codex asks the user with its own
   tool in its default mode (021, rule 21). A `CODEX_CONFIG` the daemon was
   given is kept, with the feature added. The settings apply to that process
   only and do not edit the user's Codex configuration. Every staffed `opencode`, `opencode-v2` and legacy
   `opencode-acp` process also carries `OPENCODE_CONFIG_CONTENT`. Its JSON has
   one `mcp.ariadne` local entry; its command array holds the launch file's
   command and arguments, and its environment equals that MCP server's
   environment. Spawn and resume use the same launch plan, and other agents
   do not receive this variable. The setting applies to that process and does
   not edit the user's OpenCode configuration. A pull-request session
   carries `ARIADNE_PULL_REQUEST_ID` and no goal id.
11. The launch id is fresh for every process started under a session row,
    and the row is told it before the process starts. That is what tells the
    events of a replaced agent from those of the agent that replaces it.
12. A staffed launch writes `acp.json` into the session's run directory: the
    system prompt, the first prompt, the model, the effort, whether both must
    land (true for an explainer alone, 044 rule 5), the session it
    resumes, and one MCP server, `ariadne` — the `ariadne` CLI with the
    arguments `mcp serve` and the session context as its environment. The
    runtime sends the agent exactly what this file says. OpenCode's process setting derives
    from this launch record.
13. Orchestrator spawns carry their briefing as the first prompt; a column-agent spawn has no initial prompt and receives its column prompt afterwards. A resume names the agent session it continues and carries its
    instruction once, as the next prompt; an empty instruction resumes an
    agent that is told nothing.
14. A briefing has no size limit on its way to the agent: it travels in the
    launch file and the protocol, never on a command line.
15. Before the launch is planned, the agent's run directory gets a `skills`
    folder linked onto the daemon's shared home copy (017), never a copy of
    its own and never anything under the worktree. On macOS and Linux this is
    a symlink; on Windows it is a symlink where the platform grants one, or
    else a copy of the whole home folder. The index in the system prompt
    names each skill the agent was staffed with by its path under that link
    (006), though the agent can open any skill the link carries. The link is
    a live path to the home copy: a later sync can change a document a
    running agent reads, and a write through the path changes the home copy.
    A second launch of the same session replaces the link or copy, leaving
    the home copy untouched.
16. A resume is gated on discovery: an agent whose cached capabilities lack
    `session_load` is refused as not resumable, and no process starts.
17. A session with no agent session id is not revived, and the next launch of
    its seat is a fresh spawn. A session of a cancelled goal is not revived.
    A completed goal permits revival without changing the goal (008).
    A revive brings back the very row it names, on the same agent and model.
18. The daemon asks no agent to compact, and does not listen for one. An
    agent that compacts near its context limit carries on afterwards, and
    what it does next moves its session as any other work does.

## Acceptance criteria

- OpenCode gets one process MCP entry equal to the ACP server on spawn and
  resume, and other agents get no such setting
  (`acp.rs::opencode_config_content_matches_the_acp_mcp_entry`, which covers
  `opencode`, `opencode-acp` and `opencode-v2`).
- A launch of `claude-acp`, `codex-acp`, `opencode` and `opencode-v2` sends
  the `ariadne` MCP server in `session/new`, `session/resume` and
  `session/load`, with the skill index in its system prompt and its MCP
  instructions, and the run directory's `skills` link
  (`acp_runtime.rs::every_supported_agent_launches_with_the_mcp_server_and_the_skills`).

- A registry agent carries the `icon` URL of the index, and a configured
  agent without an icon or index entry has a null `icon`
  (`acp_discovery.rs::the_api_lists_an_installed_index_agent_and_one_user_agent`).
- A configured agent carries its own `icon` when set, falls back to the index
  `icon` when its id appears in the index, and has a null `icon` for a blank
  value on an unlisted id
  (`acp_discovery.rs::a_configured_agent_carries_its_own_icon_and_falls_back_to_the_index_icon`).
- `GET /v1/acp-agents/{id}/icon` proxies configured agent image bytes with a
  sandbox CSP and `nosniff`, follows safe redirects, and refuses non-HTTP(S)
  schemes, non-image responses, oversized bodies and unknown agents
  (`acp_discovery.rs::the_icon_proxy_serves_configured_images_and_blocks_unsafe_upstreams`).

- Refresh downloads the configured index and lists its agents
  (`acp_discovery.rs::refresh_downloads_the_configured_index_and_lists_its_agents`).
- A newer stored index survives a restart without a download
  (`::a_newer_kept_index_survives_a_restart_without_a_download`). An older
  index or one fetched at the snapshot date leaves the snapshot in use
  (`::a_kept_index_no_newer_than_the_snapshot_does_not_replace_it`).
- Failed downloads and refused documents keep the index, log a warning,
  and still probe agents
  (`::a_failed_download_keeps_the_index_and_still_reprobes`,
  `::a_refused_document_keeps_the_index_and_still_reprobes`).
- Each good download replaces the single stored row
  (`::each_good_download_replaces_the_single_kept_index`,
  `store.rs::one_acp_index_survives_reopen_and_each_download_replaces_it`).
- A stalled response body times out without replacing the kept index
  (`acp_discovery.rs::a_stalled_index_body_times_out_and_keeps_the_last_good_copy`).

- The registry lists an installed agent of the index, under the program that
  Ariadne installed, beside a configured agent, each with its source
  (`acp_discovery.rs::the_api_lists_an_installed_index_agent_and_one_user_agent`).
- A program on `PATH` that Ariadne did not install is not an agent
  (`agent_install.rs::a_registry_program_on_the_path_is_not_an_agent`).
- A configured entry replaces the installed agent of its id, and a launch
  runs the configured command
  (`acp_discovery.rs::a_configured_agent_replaces_the_installed_agent_of_its_id`).
- An id that spells a CLI name is an agent like any other
  (`acp_discovery.rs::a_registry_id_that_spells_a_cli_name_is_an_agent_like_any_other`),
  a taken id is rejected and its first holder keeps it
  (`::a_registry_id_already_taken_is_rejected`), and an id with `:` is
  rejected
  (`::a_registry_id_with_the_catalog_delimiter_is_rejected`). An index entry
  with an unsafe id is skipped
  (`agent_install.rs::an_entry_with_an_unsafe_id_or_version_is_skipped`).
- Discovery refreshes on demand and replaces the cache
  (`acp_discovery.rs::discovery_refreshes_on_demand`), sends no prompt
  (`::discovery_sends_no_prompt`), and a probe that runs out its time keeps
  what it measured (`::a_timed_out_probe_keeps_what_it_measured`) and the
  models the store kept for its command
  (`::a_timed_out_probe_keeps_the_models_the_store_kept`).
- A start reads a catalog once per agent version, closes the session it
  opened, and reads again on a new version or an explicit refresh
  (`acp_discovery.rs::a_catalog_is_read_once_per_agent_version`). An agent
  with no version is read on every start
  (`::an_agent_without_a_version_is_read_on_every_start`), and the store
  keeps one catalog per agent
  (`store.rs::an_acp_catalog_is_kept_per_agent_and_replaced_by_a_newer_read`).
- Every required capability is enforced
  (`acp_discovery.rs::every_required_acp_capability_is_enforced`), and an agent
  with no model option is rejected with the reason shown
  (`::an_agent_without_a_model_option_is_rejected_and_doctor_shows_why`).
- Every optional gap sets its own degradation flag
  (`acp_discovery.rs::every_optional_capability_gap_sets_its_degraded_flag`).
- Every registry agent is listed with its flags
  (`agents.rs::every_registry_agent_is_listed_with_its_flags_and_its_defaults`),
  the flags are replaced whole
  (`::flags_are_replaced_whole_and_the_defaults_stay_readable`), and an
  unknown agent is refused by name (`::an_unknown_agent_is_refused_by_name`).
- A launch takes its flags from the agent config, on spawn and resume
  (`agents.rs::a_launch_takes_its_flags_from_the_agent_config`), and the
  plan adds none of its own
  (`adapters.rs::the_configured_flags_are_passed_once_and_the_adapter_adds_none`).
- A seat runs the registry command its pin names, with the bare model half
  pinned (`acp_runtime.rs::an_orchestrator_runs_on_the_registry_agent`).
- The model and effort of a session never move across its launches
  (`resume.rs::a_relaunched_agent_stays_on_the_model_its_session_started_on`,
  `::an_orchestrator_respawn_stays_on_the_goals_pin`).
- Every launch carries the session context, in the agent's environment and
  the MCP server's (`adapters.rs::every_launch_carries_the_session_context`).
- Every Codex launch starts in full-access mode, with no guardian review
  (`acp_runtime.rs::a_codex_launch_disables_guardian_approval`).
- Every Codex launch runs with the question feature on, and keeps the
  configuration the daemon was given
  (`acp_runtime.rs::a_codex_launch_lets_the_agent_ask_the_user`,
  `ariadne-daemon::acp::tests::codex_runs_with_the_question_feature_on`).
- Every launch of a session reports under a new launch id
  (`resume.rs::every_launch_of_a_session_reports_under_a_new_id`).
- A spawn writes the launch file with the briefing, the pins and the
  `ariadne` MCP server, and the plan carries what the file says
  (`adapters.rs::a_spawn_plans_a_new_session_briefed_and_pinned`).
- A resume names its session and delivers its instruction once, and an empty
  one delivers nothing
  (`adapters.rs::a_resume_names_its_session_and_delivers_its_instruction_once`).
- A briefing of any size reaches the agent whole
  (`resume.rs::a_briefing_of_any_size_reaches_the_agent_whole`).
- The skill documents are on disk where the index names them
  (`skill_documents.rs::an_orchestrator_session_indexes_the_orchestration_skill`),
  a launch links the run directory's `skills` folder to the home copy
  (`adapters.rs::a_launch_links_the_run_dirs_skills_folder_to_the_home_copy`),
  a second launch replaces that link without touching the home copy
  (`adapters.rs::a_second_launch_replaces_the_link_and_leaves_the_home_copy_whole`),
  and the Windows copy fallback copies every skill's document
  (`adapters.rs::the_copy_fallback_copies_every_skills_md_into_the_run_dir`).
- A session of an agent without `session_load` is refused as not resumable
  (`acp_runtime.rs::a_session_of_an_agent_without_session_load_is_not_resumable`).
- A session without an agent session id is not revived
  (`resume.rs::a_session_without_an_agent_id_is_not_resumed_and_a_fresh_one_is_spawned`), an agent
  without one is spawned afresh
  (the same test), a session of a
  completed goal revives without reopening the goal
  (`::a_session_of_a_completed_goal_revives_and_the_goal_stays_completed`), and a revive brings back
  the row it names (`::reviving_a_session_revives_it_in_place`).
- The daemon advertises no compaction support on `initialize`
  (`acp.rs::initialize_tells_the_agent_what_the_daemon_supports`).

## Known gap

Discovery also runs once when the daemon starts. No test starts the daemon
binary, so the suite proves that probe only through the refresh endpoint.

## Sources

`crates/ariadne-daemon/src/acp_discovery.rs` (the registry and discovery),
`crates/ariadne-daemon/src/acp_index.rs` (the index and what it accepts),
`crates/ariadne-daemon/acp-registry/` (the vendored snapshot and its date),
`crates/ariadne-daemon/src/agents/` (the launch plan and the launch file),
`crates/ariadne-core/src/acp.rs` (the launch-file format),
`crates/ariadne-daemon/src/launcher.rs` (the launch, the flags, the resume
gate), `crates/ariadne-daemon/src/http/catalog.rs` (the agent endpoints),
`crates/ariadne-store/src/agents.rs` (the flags).
