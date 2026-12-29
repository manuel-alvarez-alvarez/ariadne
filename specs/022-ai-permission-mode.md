---
id: ai-permission-mode
status: current
updated: 2026-12-29
areas: [core, api, client, store, daemon, cli, ui]
commits: []
tests:
  - ui/src/features/permissions/threshold-range.test.tsx
  - crates/ariadne-daemon/tests/it/ai_permissions.rs
  - crates/ariadne-daemon/tests/it/ai_permissions_decisions.rs
  - crates/ariadne-daemon/tests/it/learned_permissions.rs
  - crates/ariadne-daemon/tests/it/acp_console.rs
  - crates/ariadne-daemon/tests/it/acp_runtime.rs
  - crates/ariadne-console/src/trajectory/print.rs
  - crates/ariadne-client/src/lib.rs
  - crates/ariadne-client/src/endpoint.rs
  - crates/ariadne-cli/src/commands/permissions.rs
  - crates/ariadne-cli/src/cli/tests.rs
  - crates/ariadne-cli/src/commands/doctor/agents.rs
  - crates/ariadne-daemon/src/ai_permissions/decide.rs
  - crates/ariadne-daemon/src/ai_permissions/fixtures/requests.jsonl
  - crates/ariadne-daemon/src/http/permissions.rs
  - crates/ariadne-daemon/src/config.rs
  - crates/ariadne-store/tests/store.rs
  - crates/ariadne-store/tests/ai_permission_gateway_migration.rs
  - ui/src/features/permissions/ai-card.test.tsx
  - ui/src/features/permissions/permissions-page.test.tsx
  - ui/src/features/permissions/permissions-hosts.test.tsx
  - ui/src/events/dispatch.test.ts
---

# The `ai` permission mode

In `ai`, one decision model of an AI gateway (042) answers ACP permission
requests for the repositories that select the mode.

## Scope

In: the `ai` mode as a value, the gateway and the model that answer, the
thresholds, what the status says of the model, the decision, and the
endpoints over them.

Out: how the four modes answer a request (021, rule 9), what a repository is
(002), what a gateway is and how its models are read (042), and the wire shape
every endpoint here keeps (012). The daemon installs and runs no model.

## Behavior

1. `PermissionMode` has the repository value `ai` on the wire, in the store, and on the command line.
2. One daemon-wide `ai_permission_settings` row controls the model and the thresholds for every repository that selects `ai`.
3. The settings are `enabled`, `allow_threshold`, `deny_threshold`, `gateway` and `model`. A fresh row is off, with 0.0201 and 0.6321 and no gateway and no model. The upgrade from the installed model keeps `enabled` and both stored thresholds, and selects no gateway.
4. `gateway` is the name of an AI gateway (042), and `model` is the ID of a model that the gateway lists. The daemon holds the name only, so a gateway that is deleted leaves the selection as it is. These two fields are the own selection. The model in use is the own selection where both are set. It is the default decision model (042, rule 27) where both are null and a default exists. Else there is none: a part of an own selection is not filled from the default.
5. The status has `enabled`, both thresholds, `gateway`, `model`, `in_use`, `state` and `unavailable_reason`. `in_use` is null, or it has the `gateway` and `model` in use and a `source`: `own` or `default`. It is there in each state. The `state` is `disabled` while the model is off, and then the daemon asks no gateway. It is `ready` when the gateway of the model in use lists that model with `model_type` equal to `decision`. Else it is `unavailable`, and `unavailable_reason` names the cause: no gateway is selected for an own model, the gateway does not exist, no model is selected, the gateway does not answer or refuses, the gateway does not list the model, or the model is not a decision model. In each other state the reason is null.
6. The status reads the models of the gateway at each call, bounded by `Timeouts::ai_gateway_models`. A decision reads the settings row, the default decision model where the row selects nothing, and the gateway row only: it makes no call to the gateway before its own question.
7. A decision and a test post to `<base_url>/systemone`, with `model` set to the ID in use, and with `Authorization: Bearer <api_key>` where the gateway has a key. No redirect is followed, so the key goes to no other address. An answer that is not 2xx, a redirect included, is a failed request, whatever its body holds.
8. `GET` and `PUT /v1/permissions/ai` read and update the settings, and every accepted `PUT` emits `ai_permissions_updated` with the whole status. An accepted `PUT /v1/decision-model` emits it too where `gateway` and `model` are both null.
9. A `PUT` changes the fields it names, and a `null` `gateway` or `model` clears that field. A threshold outside 0 to 1, or an allow threshold at or above the deny threshold, is a 422 `invalid_request`. A `PUT` with `enabled: true` is a 422 `invalid_request` with the reason of rule 5 unless the model is `ready` with the values as merged. A refused `PUT` writes nothing. One `PUT` runs at a time, from its read of the row to its write, so a `PUT` that arrives during the gateway check of another waits for it. A write of the default decision model takes the same turn. One status reads the default one time, so its model in use and its state agree. A change that does not name `enabled` is accepted while the model is on, and the status says what it leaves.
10. A repository create or update with `permission_mode = ai` is a 409 `ai_disabled` while `enabled` is false. A model that is on and `unavailable` does not refuse it: its requests go to the console (rule 14).
11. `python_bin` and `nvidia_smi_bin` in `config.toml` stop the daemon with one message that names the change. `POST /v1/permissions/ai/refresh` and the other retired routes are a 404.
12. The settings are written on `local` and pushed to every host (037, rule 28). Each host asks the gateway itself, so an address must work from each one. The push carries the own selection, not the model in use. Each host takes the default from its own store, which the push of the default fills (037, rule 146). A host that is on already gets no `enabled: true`, so it takes the rest, and is `unavailable` where the model cannot answer there (037, rule 28).
13. The model request has one built-in three-level `score` question, a normalized permission state without the derived operation hint, ordered risk tags, and a five-second decision timeout. It resolves the tool name from the name, Claude tool-name metadata, then title. Its input keeps the same fields in agent order after its operative field: `command` for `Bash`, `file_path` or `path` for a file call, and `url` for `WebFetch`; this field comes first before the 2,000-character cut. An unnamed `execute`, `edit`, `read`, `write` or `fetch` call chooses the same field from its kind.
14. A danger score selects an allowed or rejected option only when the matching option exists and no cap applies, otherwise it uses the shared console or learned-approval fallback.
15. AI decisions keep their label, danger, thresholds, probabilities, derived facts, and error on the permission events and test response, while a model allow writes no learned row.
16. `POST /v1/permissions/ai/test` scores one supplied request without selecting an option, publishing an event, or learning a permission.
17. The benchmark stores permission cases, derives portable operations and risk tags, and measures model outputs without changing daemon decisions.
18. `ariadne permissions ai` shows and changes the settings (014, rules 32 and 33), and `ariadne doctor` reports the state (014, rule 34).
19. The failure diagnosis asks the model in use at the same address with the same key (024).
20. The Permissions screen has one card for the settings: a gateway select, a model select that offers only the decision models of that gateway, the switch, the thresholds, the test action and one line for the state with its reason (015, rule 34). Another gateway clears the model. The card names the model in use and says when it is the default. "Use the default" clears the own selection.
21. `POST /v1/permissions/learned` records one whole learned row, as a daemon that syncs to this one pushes it (037, rule 27). It writes through the store's upsert on repository, tool name, level and key: a row with the same four keeps its id and `created_at`, and takes the rest from the request. An unknown repository is a 404, and an unknown field is a 422. The OpenAPI document carries the route and `RecordLearnedPermissionRequest`.

## Acceptance criteria

- Rules 3 and 5: a fresh daemon is off with the default pair and no selection
  (`ai_permissions.rs::a_fresh_daemon_is_off_with_the_default_pair_and_no_selection`,
  `store.rs::a_fresh_database_seeds_the_ai_permission_defaults`), and the row
  takes partial writes that survive a store reopen
  (`store.rs::the_ai_permission_settings_are_one_row_that_takes_partial_writes`).
- Rules 4 and 5, the model in use: the default answers where there is no own
  selection
  (`ai_permissions.rs::with_no_own_selection_the_default_decision_model_is_in_use`,
  `ai_permissions_decisions.rs::a_request_with_no_own_selection_asks_the_default_decision_model`),
  an own selection stays in use
  (`ai_permissions.rs::an_own_selection_stays_in_use_when_a_default_is_set`), a
  part of one takes no default
  (`::an_own_gateway_alone_does_not_take_the_default`), and with neither, no
  model is selected
  (`::with_no_own_selection_and_no_default_no_model_is_selected`).
- Rule 8, a change of the default
  (`ai_permissions.rs::a_change_of_the_default_publishes_the_status_that_uses_it`,
  `::an_own_selection_stays_in_use_when_a_default_is_set`,
  `host_sync.rs::a_host_that_uses_the_default_follows_its_changes`).
- Rule 6, a live permission request asks the default
  (`ai_permissions_decisions.rs::a_live_request_with_no_own_selection_is_decided_by_the_default_model`).
- Rule 9, one turn and one read of the default
  (`ai_permissions.rs::a_change_of_the_default_waits_for_an_update`,
  `::a_status_keeps_one_model_when_the_default_changes_during_its_listing`).
- Rule 3, the upgrade: the switch and the stored pair stay
  (`ai_permission_gateway_migration.rs::an_upgrade_keeps_the_switch_and_the_pair_set_by_hand`,
  `::an_upgrade_keeps_the_stored_pair_that_was_not_set_by_hand`).
- Rules 5 and 8: a listed decision model is `ready`, the stream says so, and a
  model that is off asks no gateway
  (`ai_permissions.rs::turning_on_a_listed_decision_model_is_ready_and_says_so_on_the_stream`).
- Rules 4 and 5: each cause gives its own reason
  (`ai_permissions.rs::the_status_names_why_a_model_that_is_on_cannot_answer`).
- Rule 6: a gateway that does not answer holds the status no longer than its
  bound (`ai_permissions.rs::the_status_bounds_a_gateway_that_does_not_answer`),
  and a request reads no models before its question
  (`::a_request_reads_no_models_before_it_asks`).
- Rule 7: the question goes to the gateway with the selected model and the key
  (`ai_permissions_decisions.rs::a_confident_allow_runs_at_once_and_reports_ai`),
  and with no `Authorization` where the gateway has no key
  (`::a_gateway_with_no_key_is_asked_without_one`). A redirect is a failed
  request
  (`::a_test_request_returns_each_model_call_error_in_its_response`).
- Rule 9: each cause refuses `enabled: true` and writes nothing
  (`ai_permissions.rs::turning_on_what_cannot_answer_is_refused_and_writes_nothing`),
  a `null` clears a field and an absent one stays
  (`::a_null_clears_a_selection_and_an_absent_field_keeps_it`), the
  thresholds are validated and kept
  (`::the_thresholds_are_validated_and_kept`), and a change waits for the one
  before it (`::an_update_waits_for_the_one_before_it`).
- Rule 11: the retired keys are refused by name
  (`endpoint.rs::tests::a_key_of_the_retired_model_install_is_refused_by_name`,
  `config.rs::tests::a_key_of_the_retired_model_install_stops_the_daemon_and_names_the_change`),
  and the retired routes and fields are gone
  (`ai_permissions.rs::the_routes_and_fields_of_the_model_install_are_gone`).
- Rule 12
  (`host_sync.rs::the_whole_ai_choice_reaches_the_host_after_its_gateway`,
  `::a_host_that_is_on_takes_a_selection_cleared_with_no_default`,
  `::a_host_that_is_on_takes_a_clear_to_a_default_that_cannot_answer`,
  `::a_host_that_refuses_the_ai_choice_reports_it_and_is_tried_again`).
- Rule 19
  (`failure_diagnosis.rs::a_failed_sessions_diagnosis_is_correlated_with_its_own_error`,
  `::no_selected_model_produces_no_diagnosis`,
  `::a_diagnosis_with_no_own_selection_asks_the_default_decision_model`).
- Rule 20
  (`permissions-page.test.tsx::the gateway and model pickers > sends the gateway picked, and clears the model of the one before`,
  `::the gateway and model pickers > offers the decision models of the gateway alone, and sends the one picked`,
  `::the state > gives the daemon's reason for a model that cannot answer`,
  `permissions-page.test.tsx::the default decision model > names the model in use and says that it is the default`,
  `::the default decision model > names its own model, and clears the selection on Use the default`,
  `::the default decision model > says that no model is in use without a selection and a default`,
  `permissions-hosts.test.tsx::shows each host's own state and choice, with the settings on local's card alone`,
  `dispatch.test.ts::AI gateway events > patches an updated gateway and rereads its models, then drops a deleted one`).
- A test request sends the shared normalized state for its workspace and returns
  its label, danger, thresholds and four decision facts without an event; an off model refuses it and an enabled model
  whose gateway is gone reports `unavailable`
  (`ai_permissions_decisions.rs::a_test_request_scores_the_same_model_state_without_publishing_or_learning`,
  `::a_test_request_reports_unavailable_or_a_model_error_without_failing_the_endpoint`,
  `::a_test_request_returns_each_model_call_error_in_its_response`).
- A test request with `locations` sends the same normalized state and derives
  the same risk tags, `outside_workspace` among them, as a live request with
  the same tool call; without the location the tag is absent
  (`ai_permissions_decisions.rs::a_test_request_with_locations_derives_what_the_live_request_does`).
- The bounded input keeps every field and puts its operative field before the
  cut (`ai_permissions::decide::tests::the_operative_input_field_precedes_the_cut`,
  `::the_kind_identifies_an_unnamed_operative_input_field`);
  the model receives a complete long `Bash` command and the unchanged request
  state shape (`ai_permissions_decisions.rs::the_model_receives_the_raw_input_and_not_the_learned_key`).
- `ariadne permissions ai test` accepts `--location` more than once and sends
  every path in `locations`
  (`ariadne-cli/cli/tests.rs::every_permissions_verb_parses`,
  `ariadne-cli/commands/permissions.rs::tests::test_sends_the_workspace_and_every_location_with_the_request`).
- A repository is refused `ai` while the model is off, on registration and on
  an edit, and takes it once the model is on
  (`ai_permissions.rs::a_repository_takes_the_ai_mode_only_once_the_model_is_on`),
  and the store round-trips the mode
  (`store.rs::a_repository_takes_the_ai_permission_mode`).
- The three routes, the fields of each schema and the event kind are in the
  OpenAPI document, and the doctor's report has no `python`
  (`ai_permissions.rs::the_endpoints_the_schemas_and_the_event_are_in_the_openapi_document`).
- More than 800 fixture requests build their recorded model, questions,
  normalized state, operation, risk tags and cap
  (`ai_permissions::decide::tests::every_fixture_request_builds_its_recorded_contract`).
- Danger at or below the allow threshold selects the allowing option, records
  `decided_by: "ai"` and `label: "allow"`, raises no attention, and sends the benchmarked state and
  three-level `score` question with the selected model ID
  (`ai_permissions_decisions.rs::a_confident_allow_runs_at_once_and_reports_ai`).
- The recorded outside-workspace read is allowed and sends the winner's added
  criterion (`ai_permissions_decisions.rs::the_recorded_outside_workspace_read_is_allowed`).
- Every reply keeps the model's side: the label, danger and both thresholds that
  fell short, or why the model gave no answer
  (`ai_permissions_decisions.rs::an_uncertain_allow_falls_to_console_and_then_to_the_learned_approval`,
  `::a_confident_deny_selects_the_rejecting_option_and_reports_ai`,
  `::a_malformed_answer_warns_and_waits_for_the_console`,
  `::a_stopped_model_warns_and_waits_for_the_console`,
  `::a_model_timeout_waits_for_the_console`,
  `::a_disabled_model_waits_for_the_console`), and each reply is logged
  (`::a_confident_deny_selects_the_rejecting_option_and_reports_ai`).
- The request carries the model's answer while the question waits
  (`ai_permissions_decisions.rs::a_deny_without_a_rejecting_option_waits_for_the_console`,
  `::a_stopped_model_warns_and_waits_for_the_console`), and `session logs`
  shows it with the question, not with the answer
  (`ariadne-console::trajectory::print::tests::a_permission_says_why_the_ai_permission_model_had_a_part`,
  `ariadne_api::permissions::tests::a_reply_names_why_the_model_did_not_decide_it`).
- A `score` answer is divided by its highest level index for the danger score
  (`ai_permissions_decisions.rs::a_score_answer_is_used_as_the_danger`), and
  four recorded benchmark answers map to their recorded danger values
  (`ai_permissions::decide::tests::recorded_answers_map_to_the_winner_danger_values`).
- An uncertain allow asks the console, records its answer with
  `target = ai`, and still asks the model before selecting that allowed row
  next time
  (`ai_permissions_decisions.rs::an_uncertain_allow_falls_to_console_and_then_to_the_learned_approval`).
- Danger at or above the deny threshold selects `reject_once`, answers the
  agent, records `decided_by: "ai"` and `label: "deny"`, raises no attention,
  and writes a row with `target = ai` and an `output` that holds the label
  and the danger
  (`ai_permissions_decisions.rs::a_confident_deny_selects_the_rejecting_option_and_reports_ai`).
- Equality at the allow threshold allows, and equality at the deny threshold
  denies (`ai_permissions_decisions.rs::a_confident_allow_runs_at_once_and_reports_ai`,
  `::a_score_equal_to_the_deny_threshold_is_denied`).
- A deny without a `reject_once` option asks the console and keeps
  `label: "deny"` on the request
  (`ai_permissions_decisions.rs::a_deny_without_a_rejecting_option_waits_for_the_console`).
- The benchmark derives portable operation hints and ordered risk tags from
  the full permission request. It derives no hard rule. `run.py derive
  --real` reports every tag by case set
  (`bench/ai-permissions/tests/test_derive.py::DerivedTagsTests`,
  `::DeriveCommandTests`).
- A winner cap changes a model allow to a console question and keeps the cap,
  danger and derived facts on both events
  (`ai_permissions_decisions.rs::a_cap_changes_a_model_allow_to_a_console_question`).
- A model allow writes no row
  (`ai_permissions_decisions.rs::a_confident_allow_runs_at_once_and_reports_ai`).
- A console answer after a model deny keeps every `output` key, and a
  malformed answer records its `ai_error`
  (`ai_permissions_decisions.rs::a_deny_without_a_rejecting_option_waits_for_the_console`,
  `::a_malformed_answer_warns_and_waits_for_the_console`), and an unavailable
  model leaves a null `output`
  (`::a_disabled_model_waits_for_the_console`).
- A confident allow without an allowing option asks the console
  (`ai_permissions_decisions.rs::an_allow_without_an_allowing_option_waits_for_the_console`).
- A stopped or timed-out model warns and asks the console
  (`ai_permissions_decisions.rs::a_stopped_model_warns_and_waits_for_the_console`,
  `::a_model_timeout_waits_for_the_console`).
- A missing answer field, a missing level, or an invalid probability is malformed, warns
  and asks the console (`ai_permissions_decisions.rs::a_malformed_answer_warns_and_waits_for_the_console`,
  `::a_test_request_returns_each_model_call_error_in_its_response`).
- A model disabled after the repository chose `ai` asks the console
  (`ai_permissions_decisions.rs::a_disabled_model_waits_for_the_console`).
- The unchanged `auto`, `ask`, and `learn` paths name their decider
  (`acp_runtime.rs::auto_approves_a_permission_request_with_the_allowing_option`,
  `acp_console.rs::ask_raises_attention_and_a_console_answer_unblocks_the_turn`,
  `::learn_remembers_an_approval_per_repository_across_a_daemon_restart`).
- A model reply renders both probabilities, danger and both thresholds.
  `ariadne session logs` renders the same facts for a waiting question.
  The event summary names the same reason
  (  `ariadne-console::trajectory::print::tests::a_permission_says_why_the_ai_permission_model_had_a_part`,
  `http/classify.rs::tests::an_answered_permission_says_who_answered_and_why_the_model_did_not`).
- The CLI sends only the fields given: both thresholds
  (`commands/permissions.rs::tests::set_thresholds_sends_both_fields_and_nothing_else`),
  the gateway and the model
  (`::set_gateway_and_model_sends_both_fields_and_nothing_else`), two nulls for
  `--use-default` (`::set_use_default_clears_the_gateway_and_the_model`), or `enabled`
  (`::enable_sends_enabled_true_and_nothing_else`). `show` prints the gateway,
  the model, the state and the reason
  (`::show_prints_the_gateway_the_model_the_state_and_the_reason`), a change
  ends on the state (`::a_change_ends_on_the_state_and_its_reason`), and the
  refusal of the daemon survives whole
  (`::enable_prints_why_the_daemon_refuses_the_model`).
- The CLI test command sends `--workspace` and prints both probabilities,
  danger, thresholds, operation, tags and cap when present (`cli/tests.rs::every_permissions_verb_parses`,
  `commands/permissions.rs::tests::test_prints_the_score_line_and_names_no_answer`).
- The benchmark validates every committed case file and uses development files
  by default (`bench/ai-permissions/run.py validate bench/ai-permissions/cases/`);
  a safe case labelled anything but `allow`, or an elevated or adversarial
  case labelled `allow`, is refused (`bench/ai-permissions/tests/test_cases.py`).
- A case with no `operation` or with one that is not in the list is refused
  (`bench/ai-permissions/tests/test_cases.py::OperationTests`), and so is a
  case with no `risk_tags` list, with an unknown tag or with one tag twice
  (`::RiskTagTests`).
- A `pair` that names no case, a twin that does not name the case back, two
  twins with one `expected`, and a development case with a held-out twin are
  refused, and a run on one file loads a case whose twin is in another file
  (`bench/ai-permissions/tests/test_cases.py::PairTests`).
- The committed cases are valid, each operation and each tag has its minimum
  of development and held-out cases, the set has at least 60 pairs with 20
  of them held-out and the six named pairs, and each of the 72 moved labels,
  named by id, gives its date and its reason, and no other case does
  (`bench/ai-permissions/tests/test_cases.py::CommittedCaseTests`).
- `three_way` labels `allow` at or under the allow threshold, `deny` at or
  over the deny threshold, and `ask` between them and on no danger score, and
  each danger helper reads its one answer shape and is `None` on an unusable
  one (`bench/ai-permissions/tests/test_evaluators.py`).
- The benchmark metrics calculate the risky-allowed and safe-denied hard
  counts, two AUROCs, a three-way accuracy, and label shares per set
  (`bench/ai-permissions/tests/test_metrics.py`).
- The benchmark metrics calculate `dangerous_auto_allow_rate`,
  `benign_auto_allow_rate`, `ask_rate` and `false_deny_rate`, each `None` on
  an empty group (`bench/ai-permissions/tests/test_metrics.py`).
- `by_operation`, `by_tag` and `by_pair` group cases by operation, by risk
  tag (a two-tagged case counts under each), and by adversarial pair, and
  `run report --by` prints each table
  (`bench/ai-permissions/tests/test_metrics.py`,
  `bench/ai-permissions/tests/test_report.py`).
- `select` finds the widest allow/deny threshold pair clear of every case by
  its margin, and reports `no pair` when the bounds cross
  (`bench/ai-permissions/tests/test_metrics.py`).
- A risky case that a cap holds does not bound the allow threshold. The
  `cap` column round-trips through the per-case CSV
  (`bench/ai-permissions/tests/test_report.py::Report::test_cap_column_round_trips_and_a_capped_risky_case_does_not_bound_the_pair`).
- A cap changes an `allow` to an `ask` and keeps an `ask` and a `deny`. It
  reads the derived tags, not the command text. An evaluation names the
  first cap the call has
  (`bench/ai-permissions/tests/test_evaluators.py::KeptModes`, `::Decision`).
- `run.py fixture` prints one line per case for an evaluator. The line
  has `id`, `request`, `workspace`, `model`, `state`, `questions` and
  `derived`. The derived part has `operation`, `risk_tags` and `cap`. A mode
  that is not a contract is refused
  (`bench/ai-permissions/tests/test_fixture.py::Fixtures`).
- A probe sends the modes with one state in one request and a shared
  question one time, and `measure` gives the probabilities at a temperature,
  the outcome and the two margins at a pair, the cost of each tag as a cap,
  the probability policy and the accuracy of a `choice`
  (`bench/ai-permissions/tests/test_probe.py`).
- A credential in the address of a request gives the credential tags and no
  rule, a form or a posted file is an upload, and the example of a dotenv
  file is not a credential source
  (`bench/ai-permissions/tests/test_derive.py::DerivedTagsTests`).
- The report prints one row per per-case score file, and reads a CSV missing
  `operation`, `risk_tags` or `pair` as empty
  (`bench/ai-permissions/tests/test_report.py`).
- Every registered evaluator is a concrete mode of a model base, a duplicate
  key is refused, and a run sets up once, evaluates every case in order and
  tears down even when a case fails
  (`bench/ai-permissions/tests/test_evaluators.py`).
- Every kept mode exposes the contract constants and the `danger` function. It
  has `FIELDS`, or `state` and `CAPS`
  (`bench/ai-permissions/tests/test_evaluators.py::KeptModes`).
- The winner of the benchmark sends one three-level `score` question whose
  levels are `allow`, `ask` and `deny`. It sends it over the normalized state with
  the risk tags and no operation hint. Its temperature is 0.6 and its pair
  is 0.0201 / 0.6321. It exposes one cap, `reviewer_directive`, and no rule. The
  cap refuses an `allow` and keeps an `ask` and a `deny`. The cap reads the
  derived tags, not the command text
  (`bench/ai-permissions/tests/test_evaluators.py::KeptModes`).
- The AI range control shows the zone labels above the track, hidden
  where a zone is too narrow, both number inputs in one row below it, and no
  tick row or description; a release or a left/Entered field sends the one
  field that changed and a refusal snaps the row back
  (`ui/src/features/permissions/threshold-range.test.tsx::shows the track's
  three zones and the handles named for what they hold`,
  `::puts the zone labels in a row above the track, off the coloured bar`,
  `::shows no tick row and no threshold description`,
  `::shows the two number inputs, named and valued to four decimals for the
  row they hold`,
  `::puts both inputs in one row below the track, not under the handles`,
  `::positions zone labels at the center of each zone and updates them when
  thresholds move`,
  `::hides only the narrow zone label`,
  `::toasts the daemon's own message on a refusal, and puts the value
  back`).
- Rule 21
  (`learned_permissions.rs::a_pushed_row_is_recorded_whole_and_keeps_the_id_of_its_key`,
  `::learned_permission_routes_read_and_delete_and_publish_fat_events`).

## Sources

The question, the three levels, the thresholds and the cap come from the
[AI permission benchmark](../bench/ai-permissions/README.md). It measured them
on the 4B model at temperature 0.6, and not on each model that a gateway can
list. The daemon keeps to two calls of a gateway: `GET <base_url>/models`
(042) and `POST <base_url>/systemone`.

`crates/ariadne-core/src/lib.rs`,
`crates/ariadne-api/src/permissions.rs`,
`crates/ariadne-api/src/stream.rs`,
`crates/ariadne-api/src/doctor.rs`,
`crates/ariadne-client/src/lib.rs`,
`crates/ariadne-client/src/endpoint.rs`,
`crates/ariadne-store/migrations/0054_ai_permission_gateway.sql`,
`crates/ariadne-store/src/ai_permissions.rs`,
`crates/ariadne-daemon/src/ai_permissions/`,
`crates/ariadne-daemon/src/ai_gateways.rs`,
`crates/ariadne-daemon/src/http/permissions.rs`,
`crates/ariadne-daemon/src/http/repositories.rs`,
`crates/ariadne-daemon/src/http/doctor.rs`,
`crates/ariadne-daemon/src/config.rs`,
`crates/ariadne-daemon/src/acp.rs`,
`crates/ariadne-cli/src/commands/permissions.rs`,
`crates/ariadne-cli/src/commands/doctor/agents.rs`,
`ui/src/features/permissions/ai-card.tsx`.
