---
id: models-effort-and-pins
status: current
updated: 2026-12-29
areas: [core, api, store, daemon, cli, ui, specs]
commits: [090c5158, e94647fd, d94042f4, c42ebeee, 305ad2fb, a69b953f, 03f9c8b7]
tests:
  - crates/ariadne-daemon/tests/it/host_sync.rs
  - crates/ariadne-core/src/models.rs
  - crates/ariadne-daemon/tests/it/models.rs
  - crates/ariadne-daemon/tests/it/model_ranking.rs
  - crates/ariadne-daemon/tests/it/coding_models.rs
  - crates/ariadne-daemon/tests/it/auto_switch.rs
  - crates/ariadne-daemon/tests/it/acp_discovery.rs
  - crates/ariadne-daemon/tests/it/pins.rs
  - crates/ariadne-daemon/tests/it/resume.rs
  - crates/ariadne-daemon/tests/it/switch.rs
  - crates/ariadne-store/tests/store.rs
  - crates/ariadne-cli/src/commands/mcp/tools.rs
  - ui/src/features/agents/agents-page.test.tsx
  - ui/src/features/models/model-ref.test.ts
  - ui/src/features/models/pin-picker.test.tsx
  - ui/src/features/models/pin-picker-effort.test.tsx
---

# Models, effort and pins

What an agent runs on: which registry agent, which model of it, how hard it
reasons, and who gets to choose at each level.

## Scope

In: the ACP agent registry and what discovery reads off each agent, the model
catalog, which of it the user allows, the `<agent>:<model>` spelling, effort
levels, where a pin may be set (the goal's orchestrator, each agent a task
staffs), and how a running session keeps what it started on.

Out: how a launch hands the pin to the agent (007, 021), and how the
orchestrator decides (003).

## Behavior

1. A model is spelled `<agent>:<model>`: the id of an agent in the ACP
   registry, and one model of that agent. The first `:` splits the two, so a
   model id with colons of its own survives whole.
2. Both halves are required. A model is required wherever an agent is
   pinned, and no agent default stands in for one. A bare agent, a string
   with no `:`, an empty agent half, and an empty or whitespace-only model
   half are each refused; a missing or blank model says a model is required.
3. A request with no model, an empty or whitespace-only one, or the word
   `default` as a model is refused, and the refusal says a model is required.
4. The agent half must name an agent the registry holds. Any other agent is
   refused by name, and the refusal points at the ACP registry.
5. A pin is stored whole, as typed, in the row's `model` column. The launch
   splits it again at the first `:`, and hands the agent the model half.
6. An effort says how deeply a model reasons, and belongs to the model it
   runs at. A pin naming a model and no effort runs at the agent's own
   default. An effort set on its own is run at the model already pinned.
7. `default` is a word for efforts alone: `--effort default` clears the effort
   back to the agent's own. `default` written as a model is refused.
8. An effort is checked against the model it would run at. A model the
   catalog lists takes its listed efforts and nothing else; one that lists
   none takes none. A model the catalog does not list takes any effort that
   is not blank, since only its agent knows the list.
9. An edit that moves the model moves the pin whole: an effort that belonged
   to the model left behind does not travel with it.
10. A goal carries the orchestrator's pin. Every other pin sits on the agent
    the task staffs (017), one per column. A column with `session:` has no
    pin of its own: it runs on the pin of the agent of the column it names,
    and a switch of that session moves that pin (030 rule 15).
11. A session freezes its pin at its first launch: a re-pin steers the next
    spawn, never the conversation already running. A column's agent whose
    pin an edit moved gets a session of its own at its next entry — the
    retry of a failed task — on the new pin, and the session that ran on
    the old pin stays as history (030). A switch moves the
    seat's pin. A switch to or from a gateway model is a cross-agent switch
    here (042, rule 42). A same-agent switch moves the pin of the running session and
    keeps its conversation. A session there with no turn running or owed
    gets its seat's resume, so it goes on with its work (021 rule 4). A
    cross-agent switch starts a new session (008).
12. The registry holds the agents of the ACP registry index that Ariadne
    installed (043) — `claude-acp`, `codex-acp` and `opencode` among those it
    can install — plus every entry configured under `acp_agents` (007). Each
    entry's id is the agent half of every pin on it. A pin names no agent that
    is not installed.
13. A registry id is any word without the `:` delimiter. An id that spells a
    CLI's own name is an agent like any other. A configured entry replaces
    the installed agent of its id; between configured entries the first
    with an id keeps it, in configuration order. A later entry with a taken
    id, or an entry whose id carries `:`, stays listed, rejected with the
    reason, and is never resolved.
14. The daemon probes every installed and configured agent at startup and
    caches the result.
    `POST /v1/acp-agents/refresh` replaces that cache on demand. A probe
    speaks ACP version 1 over standard input and output. It creates a
    session only to read a catalog the store does not keep for the agent's
    version, or on a refresh, and closes it again. It sends no prompt, which
    would be a billed model turn (007).
15. An agent without version 1, `session/new`, or a usable model option is
    rejected with its reason. A missing thought level,
    session listing or session loading marks the agent degraded — no
    efforts, no adoption, or no restart resume respectively.
16. The catalog is what discovery found, and nothing else: no model is listed
    by code. An accepted agent's model option becomes its models, each listed
    as `<agent>:<model>` with `agent_id` beside it; a model option with no
    choices offers the one value it holds. The choices of its thought-level
    option become each model's efforts, in the order offered, with the one it
    runs at flagged as the default. An option whose id or name says model or
    effort counts as one when its category does not.
16a. The catalog also has a row for each coding model of an AI gateway (042,
    rule 38). Its id is `<agent>:<gateway>/<model>`, and its `gateway` field
    names the gateway. No other row has that field. The row has no efforts, so
    its pin takes none. It replaces a row of the agent with the same id.
    Its rank is always `local`: a stored rank has no effect, and a rank write
    for it is `409` with the code `model_rank_fixed`. A batch (rule 24) that
    ranks one is refused whole. Both hold for a row that only a `ready` host
    lists, because the gateway is only there. `PUT /v1/models/sync` (rule 23) still stores
    the rank it is given. The ranking of rule 17a never asks about the row, and
    no automatic switch moves a session to it or from it. Its enabled switch
    works as on any row.
17. Discovery supplies a model's description and efforts. The user can set
    its rank to `flagship`, `frontier`, `balanced`, `fast` or `local`.
    `fast`, `balanced`, `frontier` and `flagship` are a ladder of capability
    and cost, from `fast` up; `local` is off it and says where a model runs.
    Each rank has one sentence of meaning (`ModelRank::meaning`): `flagship`
    is the most capable and most costly model of its vendor, for the hardest
    work only; `frontier` is a highly capable model, for hard work that a
    balanced model would get wrong; `balanced` is an everyday model; `fast`
    is small, quick and cheap, for simple and well-defined work; `local` runs
    on the user's own machine at no usage cost. That sentence is what
    `list_models` gives with each model (013) and what the ranking of rule
    17a asks by.
    `GET /v1/models` returns that rank, or `null` for an unranked model.
    `PUT /v1/models/rank` takes the model `id` and `rank` in its body.
    A `null` rank clears the stored rank. An unknown id is refused by name.
    An unknown rank is refused with the allowed words.
    The store keeps ranks separately from discovery and the enabled flag.
    Turning a model off and on preserves its rank. A newly discovered model
    arrives unranked, until a refresh ranks it (rule 17a). Rank does not
    change how the orchestrator chooses models.
    An agent discovery has not accepted offers no model. No agent is listed bare.
17a. A `POST /v1/acp-agents/refresh` on `local` starts a ranking after its
    probe, when a default decision model is set (spec 042). The refresh
    answers without waiting for it: the ranking runs in the background until
    its last question ends or the daemon stops. It asks that model about each
    model with no rank, of `local` and of each `ready` host. The ranking
    skips a model that `local` ranks, or that an answering host lists with a
    rank. A rank that the user sets on `local` while the ranking runs stays.
    The push of a new rank replaces a host's rank that `local` did not read,
    as the push of a user rank does (037, rule 120): a host whose models were
    not read, a rank that the host got after the read, or a rank of a model
    that the host does not list. Each question is a `choice` of `fast`, `balanced` or
    `frontier`, each with its meaning as its criterion, never `flagship` or
    `local`, which are the user's to give, about the model id, its agent and its
    description. At most three questions wait at the gateway together, and
    each has its own time limit (`Timeouts::model_ranking_question`, 60
    seconds), so a slow answer costs only its own model. A failed call, an
    invalid answer or a question past its limit leaves that model unranked.
    A host that is not `ready`, or does not answer for its models in
    `Timeouts::model_ranking_hosts` (10 seconds), adds no model. Each rank is
    stored when its answer arrives, and `local` then pushes it as it pushes a
    user rank (rule 25). One ranking runs at a time: a refresh during it
    starts no second one, and the ranking runs once more when it ends, for the
    models that refresh found.
    `GET /v1/models/ranking` answers how far the ranking is, or how the last
    one ended: `running`, the `total` of models that had no rank, how many are
    `ranked`, and the ids that `failed`. A daemon that ran no ranking answers
    zeros. Each change of it is the event `model_ranking_updated`, with the
    same body. With no default
    decision model, a refresh ranks nothing and calls no gateway. A host that
    a source manages (043, rule 60) ranks nothing, and so does a daemon start.
    The switch of the `ai` permission mode has no effect on the ranking.
18. Each entry of the catalog can be turned off, and every model is on until
    it is. What is stored is the subtraction from discovery, so a model an
    agent gains arrives usable.
19. A model turned off stays in the catalog, marked off, and is manual-only:
    a user may pin it through the desktop app or CLI without changing its
    enabled state, but automatic staffing and MCP `list_models` leave it out.
    The desktop picker lists it, muted and marked off, while its "Show
    disabled" switch is on, and in every search. The switch alone decides
    the columns, for the pinned model too. The picker turns the switch on
    when it opens on a turned-off pin, or when a search picks a turned-off
    model. The app keeps that switch across opens, pickers and restarts.
20. Work already staffed on a model turned off is not disturbed: a task keeps
    running, and an effort moved on its own still moves.
21. An id the catalog does not carry cannot be turned off, and the last entry
    left on cannot be turned off either.
22. The desktop app checks the shape of a pin before a submit, and leaves
    which agents exist to the daemon.
23. `PUT /v1/models/sync` takes the ranks and disabled flags that another
    daemon pushes (spec 037, rule 120). Unlike rules 17 and 21, it stores an
    id that the catalog does not carry. The catalog list is unchanged by it.
    It refuses a body that turns off the last catalog entry left on.
24. `PUT /v1/models/batch` takes `{ models: [{ id, rank?, enabled? }] }` and
    applies every rank and every enabled flag in one transaction. A `rank` of
    `null` clears it; an absent field changes nothing. Like rule 23 it takes an
    id that the local catalog does not carry. It answers `200` with
    `{ models: [{ id, enabled, rank }] }`, one per requested entry, in request
    order, as stored. An empty `models` or an id that is not `<agent>:<model>`
    (rule 1) is `400`; an unknown rank is `422`; a batch that leaves a
    non-empty local catalog with no model enabled is `409` and stores nothing.
    The check and the write of every route that turns models on or off are
    one critical section, so concurrent writes run one after the other and
    each is checked against the result of the one before. Two writes that
    together would leave the catalog with nothing enabled cannot both land:
    the second is `409`. Two writes that enable models, or that leave one
    on, both land.
    `rank` is always present in each answered entry, `null` when unranked.
25. `PUT /v1/models/enabled` and `PUT /v1/models/rank` take an id that the
    local catalog carries or that the `GET /v1/models` of any `ready` host
    carries (spec 037, rule 127); an id that neither carries is `404`. The
    last-model rule of rule 21 reads the local catalog only. Each successful
    write of rules 17, 18 and 24 pushes the model settings to the hosts at
    once (spec 037, rule 120).

## Acceptance criteria

- Rule 16a: the row, its fields and its absence where the gateway does not list the model
  (`coding_models.rs::a_refresh_lists_a_row_for_each_selected_model_the_gateway_lists`),
  the fixed rank and the switch
  (`coding_models.rs::a_gateway_row_keeps_the_rank_local_and_takes_the_switch`,
  `::a_batch_gives_the_rank_local_for_a_gateway_model_that_is_not_listed`,
  `host_sync.rs::a_gateway_row_that_only_a_ready_host_lists_takes_no_rank`),
  the effort (`coding_models.rs::a_gateway_model_takes_no_effort`), the
  ranking (`model_ranking.rs::the_decision_model_is_never_asked_about_a_model_of_a_gateway`)
  and the automatic switch
  (`auto_switch.rs::an_exhausted_model_never_switches_to_a_model_of_a_gateway`).
- Rule 23: a pushed rank or disabled entry for an unlisted model is stored and leaves the list as it was
  (`host_sync.rs::model_ranks_and_disabled_models_follow_local_and_leave_host_only_ones`).

- The catalog lists user ranks and explicit nulls for unranked models
  (`models.rs::the_catalog_lists_user_ranks_and_null_for_unranked_models`).
- The rank endpoint sets each of the ranks
  (`models.rs::each_of_the_ranks_can_be_set`).
- A null rank clears the stored rank
  (`models.rs::a_null_rank_clears_the_stored_rank`).
- A model outside the catalog cannot be ranked or cleared, and the refusal names its id
  (`models.rs::a_model_outside_the_catalog_cannot_be_ranked`).
- An unknown rank is refused with the allowed words
  (`models.rs::an_unknown_rank_is_refused_with_the_allowed_words`).
- A rank survives turning a model off and on; setting rank preserves enabled
  (`models.rs::a_rank_survives_turning_a_model_off_and_on`).
- Rule 17a: a model gained on refresh gets a rank from the default decision
  model, with the AI permission mode off; existing ranks survive refresh
  (`model_ranking.rs::a_model_gained_on_refresh_gets_a_rank_from_the_decision_model`).
- Rule 17a: with no default decision model, a gained model arrives unranked
  and no gateway is asked
  (`models.rs::with_no_decision_model_a_model_gained_on_refresh_arrives_unranked`,
  `model_ranking.rs::a_refresh_with_no_default_decision_model_ranks_nothing`).
- Rule 17a: a failed call, `local` and any other invalid answer leave the
  model unranked, and the refresh succeeds
  (`model_ranking.rs::a_failed_or_invalid_answer_leaves_the_model_unranked`).
- Rule 17a: the refresh answers before the ranking ends, and each rank
  shows when its answer arrives
  (`model_ranking.rs::the_refresh_answers_first_and_each_rank_shows_as_it_arrives`).
  At most three questions wait together
  (`model_ranking.rs::a_few_questions_wait_at_the_gateway_together`), and a
  question past its time limit leaves only its own model unranked
  (`model_ranking.rs::a_question_that_runs_out_of_time_costs_only_its_own_model`).
- Rule 17a: a refresh during the ranking ranks its models next, with no
  second ranking
  (`model_ranking.rs::a_refresh_during_the_ranking_ranks_its_models_next`).
- Rule 17a: the status names the models that failed
  (`model_ranking.rs::a_failed_or_invalid_answer_leaves_the_model_unranked`),
  and the route and the event are in the OpenAPI document
  (`model_ranking.rs::openapi_carries_the_ranking_route_and_its_event`).
- Rule 17a: the push of a new rank replaces a host's rank that `local` did not
  read
  (`model_ranking.rs::a_new_rank_replaces_a_host_rank_that_local_did_not_read`).
- Rule 17a: the models of ready hosts are ranked and pushed, a rank a host has
  stays, and a silent or down host does not fail the refresh
  (`model_ranking.rs::a_refresh_ranks_the_models_of_ready_hosts_and_pushes_the_ranks`).
- Rule 17a: a rank the user sets during the ranking stays
  (`model_ranking.rs::a_rank_the_user_sets_during_the_ranking_stays`), and a
  managed host ranks nothing
  (`model_ranking.rs::a_refresh_on_a_managed_host_ranks_nothing`).
- OpenAPI describes the rank endpoint, nullable fields and five rank words
  (`models.rs::the_rank_contract_is_in_the_openapi_document`).
- Stored ranks survive reopening and clear independently of enabled
  (`store.rs::model_ranks_survive_reopen_and_clear_independently_of_enabled`).
- A model is the agent and then the model, split at the first colon
  (`models.rs (core)::a_model_is_the_agent_and_then_the_model`).
- A model naming no agent, one with no agent before the colon, and one with
  no model after it are each refused
  (`models.rs (core)::a_model_naming_no_agent_is_refused_with_the_form_it_wanted`,
  `::a_colon_with_no_agent_before_it_is_refused`,
  `::a_colon_with_no_model_after_it_is_refused`).
- A request with no model, an empty or whitespace-only one, or `default` as a
  model is refused, and the refusal says a model is required
  (`pins.rs::a_request_with_no_model_is_refused_because_a_model_is_required`).
- A bare agent parses nowhere
  (`pins.rs::a_bare_agent_is_refused_wherever_a_model_is_written`).
- A model naming no agent, or an agent the registry does not hold, is refused
  by name (`pins.rs::a_model_naming_no_agent_is_refused_by_name`).
- A model is stored as typed, and the launch hands the agent its model half
  (`pins.rs::a_model_is_stored_as_typed_whatever_the_catalogs_list`,
  `::a_goal_created_with_a_model_plans_on_it`), and the schema names agents
  by registry id alone
  (`store.rs::the_schema_names_agents_by_registry_id_alone`,
  `::an_agent_is_written_on_the_pin_it_was_given_whole`).
- An effort is checked against the model it runs at
  (`pins.rs::an_effort_is_checked_against_the_model_it_runs_at`,
  `models.rs (core)::a_known_model_takes_its_own_efforts_and_nothing_else`,
  `::a_model_with_no_effort_control_takes_none`), and a model the catalog
  does not list takes any effort but a blank one
  (`models.rs (core)::an_unlisted_model_takes_any_effort_but_a_blank_one`,
  `pins.rs::a_discovered_models_effort_choices_bound_its_pin`).
- An edit that names the model a column already runs with another effort
  runs it at that effort, and `default` clears it
  (`pins.rs::an_edit_runs_the_same_model_at_another_effort_and_default_clears_it`).
- An edit moves the pin whole (`pins.rs::an_edit_moves_the_pin_whole`).
- A task staffs each agent on its own pin
  (`pins.rs::a_task_staffs_each_agent_on_its_own_pin`), and a discovered
  catalog id pins agents through the API and reaches the registry command
  (`pins.rs::a_discovered_catalog_id_pins_agents_through_the_api`).
- A session keeps what it started on for every seat, and a moved pin gets a
  session of its own at the next entry of the column
  (`resume.rs::a_relaunched_agent_stays_on_the_model_its_session_started_on`,
  `::a_retry_after_a_staffing_edit_starts_a_new_session_on_the_new_pin`,
  `::an_orchestrator_respawn_stays_on_the_goals_pin`).
- A switch moves the seat's pin: the staffed agent's for a column's agent,
  the goal's for an orchestrator
  (`switch.rs::a_switched_agent_starts_a_new_session_briefed_on_its_column`,
  `::a_switched_orchestrator_moves_the_goals_pin`).
- A same-agent switch moves the running row's pin, including its effort
  (`switch.rs::a_same_agent_switch_keeps_the_row_and_conversation`,
  `::a_same_agent_switch_sets_effort_and_clears_the_old_pin`), and an idle
  agent there gets its column's resume
  (`::a_same_agent_switch_tells_an_idle_agent_to_go_on`).
- The registry lists an installed index agent and a configured agent
  (`acp_discovery.rs::the_api_lists_an_installed_index_agent_and_one_user_agent`),
  and refreshes its cache on demand (`::discovery_refreshes_on_demand`).
- A registry id that spells a CLI's name is an agent like any other
  (`acp_discovery.rs::a_registry_id_that_spells_a_cli_name_is_an_agent_like_any_other`);
  a taken id is rejected and the first holder keeps the command
  (`::a_registry_id_already_taken_is_rejected`), and so is an id with the
  catalog delimiter (`::a_registry_id_with_the_catalog_delimiter_is_rejected`).
- Discovery rejects every missing required capability
  (`acp_discovery.rs::every_required_acp_capability_is_enforced`,
  `::an_agent_without_a_model_option_is_rejected_and_doctor_shows_why`), and
  every optional gap has its own degradation flag
  (`::every_optional_capability_gap_sets_its_degraded_flag`).
- Every discovered model is listed as its agent runs it, with its efforts and
  default (`models.rs::every_discovered_model_is_listed_as_its_agent_runs_it`,
  `acp_discovery.rs::model_and_effort_name_fallbacks_enter_the_discovered_catalog`),
  a model option with no choices offers its current value
  (`models.rs::a_model_option_with_no_choices_offers_its_current_value`), an
  agent discovery has not accepted offers nothing
  (`::an_agent_discovery_has_not_accepted_offers_no_model`), and no bare-agent
  entry is listed (`::no_bare_agent_entry_is_listed`).
- A model turned off stays in the catalog and is manual-only
  (`models.rs::a_model_turned_off_stays_in_the_catalog_and_out_of_use`,
  `store.rs::a_model_is_available_until_it_is_turned_off`).
- A user can pin it manually without turning it on, while automatic staffing
  cannot and work already on it keeps running
  (`pins.rs::a_model_that_is_turned_off_is_manual_only`), and the
  orchestrator is not offered it
  (`tools.rs::the_catalog_an_agent_sees_holds_only_the_models_it_can_be_staffed_on`).
- An id the catalog does not carry cannot be turned off
  (`models.rs::a_model_the_catalog_does_not_carry_cannot_be_turned_off`), and
  neither can the last one left on
  (`::the_last_model_left_on_cannot_be_turned_off`).
- A batch sets and clears ranks and flags together, ids outside the local
  catalog included, and answers in request order
  (`models.rs::a_batch_updates_ranks_and_flags_together_and_answers_in_request_order`).
  An empty list or a malformed id is `400`
  (`::a_batch_with_no_models_or_a_malformed_id_is_refused`), a batch that turns
  off the whole catalog is `409` and stores nothing
  (`::a_batch_that_disables_the_whole_catalog_is_refused_and_stores_nothing`),
  and an unknown rank is `422` (`::a_batch_with_an_unknown_rank_is_refused`).
- Two concurrent writes that each turn off a different model of the catalog
  cannot both land: one is `409`
  (`models.rs::concurrent_writes_cannot_turn_off_the_whole_catalog`).
- A model only a ready host carries is written on `local` and reaches the host
  at once (`host_sync.rs::a_model_only_a_ready_host_carries_is_written_and_synced_at_once`);
  an id that no daemon carries stays `404`
  (`host_sync.rs::an_id_no_daemon_carries_is_still_refused`).
- The desktop app lists each agent's models in its tab, sends the id in the
  body, and says why where the daemon refuses
  (`agents-page.test.tsx::puts each model in the tab of the agent that runs it`,
  `::sends the id in the body, so a model named with a slash still travels`,
  `::says why, where the daemon refuses to turn a model off`); the picker
  lists a turned-off model only while "Show disabled" is on, muted, marked
  off and in catalog order among the rest, with no section of its own
  (`pin-picker.test.tsx::shows turned-off models only with the switch on, muted and marked off`),
  turns the switch on for a turned-off pin and hides that pin once the switch
  is off
  (`::opens a turned-off pin with the switch turned on, and hides it once the switch is off`,
  `::clears the search on a pick and shows the columns on that agent and model`),
  keeps that switch across opens, pickers and restarts
  (`::keeps the switch across opens, pickers and restarts`), lists every
  matching model in a search whatever the switch says
  (`::replaces the agent and model columns with one list of every matching model, on and off`),
  and takes a free-text effort for a model the catalog does not list
  (`pin-picker-effort.test.tsx::takes free text for a model of a known agent the catalog does not list`);
  and the pin's shape is checked on the field
  (`model-ref.test.ts::refuses one half on its own by showing where the other goes`).

## Sources

`crates/ariadne-core/src/models.rs`,
`crates/ariadne-daemon/src/acp_discovery.rs`,
`crates/ariadne-daemon/src/http/catalog.rs`,
`crates/ariadne-daemon/src/http/pins.rs`,
`crates/ariadne-store/src/models.rs`,
`crates/ariadne-store/src/task_agents.rs`,
`ui/src/features/models/`, `ui/src/features/agents/`.
