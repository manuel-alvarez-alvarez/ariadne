---
id: 042
status: current
updated: 2026-12-31
areas: [store, api, daemon, cli, docs, ui]
commits: []
tests:
  - crates/ariadne-store/tests/store.rs
  - crates/ariadne-daemon/tests/it/ai_gateways.rs
  - crates/ariadne-daemon/tests/it/coding_models.rs
  - crates/ariadne-daemon/tests/it/host_sync.rs
  - crates/ariadne-cli/tests/ai_gateways.rs
  - crates/ariadne-cli/src/hosts.rs
  - crates/ariadne-cli/src/commands/events.rs
  - ui/src/events/dispatch.test.ts
  - ui/src/features/ai-gateways/queries.test.tsx
  - ui/src/features/ai-gateways/ai-gateways-page.test.tsx
  - ui/src/features/ai-gateways/ai-gateways-page.browser.test.tsx
---

# AI gateways

An AI gateway is an OpenAI-compatible API that the user names. The daemon
keeps its address and its key, lists its models, and marks the decision models.
Claude Code runs sessions on the chat models that the user selects.

## Scope

In: the stored gateways, their routes and events, the read of their models,
the default decision model, the coding models, the sync digest, `ariadne ai-gateway`, and the desktop app's data layer
and page. Out: what a decision model is used for, and the order of the host
pushes, which is spec 037's (rules 23, 145 and 146).

## Behavior

### Gateways

1. A gateway is a row of `ai_gateways`: `name` (the key), `base_url`,
   `api_key` (or none), `coding_models`, `created_at` and `updated_at`.
2. `GET /v1/ai-gateways` lists the gateways by name.
   `GET /v1/ai-gateways/{name}` reads one.
3. `POST /v1/ai-gateways` creates one and answers `201`. A name that exists
   is a `409`.
4. `PUT /v1/ai-gateways/{name}` writes the address and the key, and adds the
   row where no gateway has the name. It answers `200` in both cases. The
   coding models stay (rule 33).
5. `DELETE /v1/ai-gateways/{name}` answers `204`.
6. A name that no gateway has is a `404` with the code `unknown_ai_gateway`,
   on every route but the `PUT`.
7. A name follows the host name rule (037, rule 3): letters, digits, `-` and
   `_`, and neither `local` nor `all`.
8. `base_url` is an `http` or `https` URL with no user, query or fragment. It
   is stored without a trailing slash.
9. A bad field is a `400` whose message names `ai_gateways.{name}.{field}`.
   A key that an HTTP header cannot carry is a bad `api_key`.
10. Every create, update and delete publishes `ai_gateway_updated` or
    `ai_gateway_deleted` with the whole `AiGatewayDto`. The OpenAPI document
    carries the routes, the DTOs and both kinds.

### Key

11. No answer and no event carries `api_key`. They carry `api_key_set`, which
    says whether the gateway has one. Where a gateway repeats the key in an
    error or in the `details` of a model, the answer has `[key]` in its place.
12. An update with no `api_key` keeps the stored key. An empty `api_key`
    clears it.

### Models

13. `GET /v1/ai-gateways/{name}/models` reads `<base_url>/models` from the
    gateway at each request. It sends `Authorization: Bearer <api_key>` where
    the gateway has a key, and no `Authorization` where it has none.
14. The answer is `{items: [{id, model_type, decision, details}]}` in the
    order of the gateway. `model_type` is the gateway's own value, or null.
    `decision` is true only where `model_type` is `decision`. `details` is an
    object with every other field the gateway gives the model, unchanged but
    for the key.
15. A gateway that does not answer, refuses, or answers no model list is a
    `502` with the code `ai_gateway_unreachable`. The message has the reason:
    the gateway's own words where it answered, up to 500 characters. A
    redirect is a refusal: the daemon does not follow it.
16. The read ends after `Timeouts::ai_gateway_models`, 3 seconds.

### Hosts

17. The digest item `ai_gateway:<name>` covers `base_url` and `api_key`, on
    `local` and on the host (041, rule 33). A key that differs is a drift.
    Spec 037, rule 145 states the push.

### Command line

18. `ariadne ai-gateway` has `ls`, `add NAME --base-url URL [--api-key KEY]`,
    `edit NAME [--base-url URL] [--api-key KEY | --clear-api-key]`, `rm NAME`
    and `models NAME`.
19. `ls` prints the name, the base URL, and `set` or `—` for the key. `models`
    prints the ID, the type and a mark for a decision model.
20. `edit` changes only what a flag names, and needs one flag. It writes
    nothing for a name that no gateway has.
21. `add`, `edit` and `rm` run on `local` only, because `local` syncs them
    (014, rule 45).

### Desktop app

22. `ai_gateway_updated` patches the gateway, and reads the gateway lists, its
    models and the model catalog again. `ai_gateway_deleted` drops the gateway
    and its models, and reads the gateway lists and the catalog again. A write
    of the coding models and a removal read the catalog again too.
23. The AI Gateways page shows one section for each gateway of `local`. It
    adds, edits and removes the gateways, and never shows a key.
    - The header of a section shows the name, the base URL and a pill for each
      of its facts, with a word before each pill. **Key** reads **Set** or
      **None**. **Models** reads how many models the gateway lists. **Coding**
      reads how many coding models the gateway has (rule 33), and always shows,
      because the daemon stores them.
    - The header of the gateway that holds the default decision model (rule 27)
      also has a **Default** pill with the model ID. No other header has it.
    - The accessible name and the hint of each pill state its fact and its
      value. The pills follow `ai_gateway_updated` and `decision_model_updated`
      with no reload.
    - The models table (rule 25) is directly under the header, and inside no
      other table.
    - Where a gateway does not answer (rule 15), **Models** reads **Not
      answering** in place of the count. The section shows the reason, with a
      Retry. Where the read fails for another reason, **Models** reads **Not
      loaded**.
    - A section starts open. The chevron in its header folds and opens it, and
      `aria-expanded` gives its state. A folded section keeps its header. Each
      opening reads the models again.
    - The header has an **Edit** button and a menu with **Remove**. A dialog
      gives the focus back to the control that opened it. Where that control
      goes away, such as with a removed gateway or with the empty state, the
      **Add gateway** button of the page takes the focus.
    - With no gateway, the page shows an empty state with **Add gateway**. It
      shows a skeleton while it reads the gateways. A failed read shows its
      reason and a Retry. A failed later read keeps the sections under a
      warning. An error of the default decision model shows once, above the
      sections.
    - At 33.9rem, a long name, base URL or reason wraps, also in an error of
      the whole page. A pill cuts a long default model ID short, and its hint
      holds it whole. The table folds (rule 25c). The page never scrolls
      sideways.
24. An add or an edit shows a refusal at the field it names. An edit keeps the
    name. It writes nothing when nothing changes. It always sends `base_url`,
    which the `PUT` requires, and sends `api_key` only for a new key or `""`
    to clear it.
25. The models of a gateway are a table with the columns **Model**, **Type**,
    **Context**, **Owner** and **Ariadne use**. The context window is the first
    of `max_model_len`, `context_length`, `context_window` and
    `max_context_length` that is a positive number. The owner is `owned_by`.
    What the gateway does not give is `—`.
    - The Model cell holds the ID alone. A long ID wraps inside its cell.
    - Type is a pill. It reads **Decision** for a decision model and **Chat**
      for a chat model (rule 25a). The hint of a **Chat** pill also gives the
      raw type, where the gateway gives one. A model of another kind shows its
      raw type.
    - Ariadne use holds one pill for each selection that the row menu offers.
      The coding selection (rule 25a) reads **Coding** or **Not used**. The
      default selection (015, rule 134) reads **Default** or **Not default**.
      A row whose menu offers both shows both. A row whose menu offers neither
      shows `—`.
    - A selected value, **Coding** or **Default**, has a tint. A value that is
      not selected is muted. Each of the four values has its own icon.
    - While the default selection loads, a decision model shows a skeleton.
    - The accessible name and the hint of each pill state its fact and its
      value.
26. Click the model row or use the keyboard at its ID to open the side
    panel. The default action works independently (015, rule 134). The panel shows the ID, the gateway, the type, whether
    it is a decision model, whether it is a coding model, the context window,
    the owner and `created`, in the design of 015 rule 151. Every other field
    follows under **Other fields**, by the gateway's own name, with a list or
    an object as JSON. A field with no value does not show. Escape closes the panel and gives the focus back to the model.

25a. A chat model is one whose `model_type` is `llm`, `vlm` or none. The menu
     of each chat model row has **Use for coding** or **Remove from coding**,
     and no other menu has either. The control writes the whole list to
     `PUT /v1/ai-gateways/{name}/coding-models`, in stored order, with an
     added model last. The write leaves out a stored ID that the gateway no
     longer lists as a chat model. A refusal shows its reason.
25b. A model in the gateway's `coding_models` reads **Coding** in its row
     (rule 25). The side panel says whether the model is a coding model.
     `ai_gateway_updated` updates both with no reload (rule 22).
25c. From 60rem of table the columns lie side by side. Below 60rem the table
     folds as the Forge tables do (015, rule 138): it shows no headings, and
     each row stacks its cells with the model ID first. A word stands before
     each value: **Type**, **Context**, **Owner** and **Ariadne**. The menu
     ends the last line. The row and then its menu are the tab stops. The table
     does not scroll sideways down to a width of 33.9rem.

### Default decision model

27. The store holds one pair, a gateway name and a model ID, or no pair.
    `Store::default_decision_model()` reads it. Gateway deletion keeps the pair.
28. `GET /v1/decision-model` reads `{ gateway, model }`. Each field is a
    string, or both are null. `PUT /v1/decision-model` replaces that pair
    with the same shape. Send two nulls to clear it.
29. A set requires a gateway that exists and an ID that the gateway lists
    as a decision model. An unknown gateway, an ineligible model or a half
    pair gives a 400 with a reason. A failed model listing gives a 502.
30. Every successful write publishes `decision_model_updated` with the two
    fields, including when a write repeats the stored choice or clears it.
    The host pushes follow 037, rule 146.
31. `ariadne ai-gateway default GATEWAY MODEL` sets the pair. The command
    with `--clear` clears it. With no arguments it shows the pair or reports
    that there is no default. Only `local` accepts CLI writes (014, rule 45).
32. `ariadne ai-gateway models NAME` marks the row matching both fields.
    The desktop controls follow 015, rule 134.

### Coding models

33. A gateway has a list of coding models: the ids of the models that a
    coding agent can run on. The list is empty by default. Every
    `AiGatewayDto` carries it as `coding_models`, in stored order.
34. `PUT /v1/ai-gateways/{name}/coding-models` with `{"models": [...]}` writes
    the whole list, without its duplicates. It answers `200` with the
    `AiGatewayDto` and publishes `ai_gateway_updated`.
35. The gateway must list each model that is new to the list as a chat model:
    a `model_type` of `llm` or `vlm`, or none. Another model is a `400` that
    names it, and a gateway that does not answer is the `502` of rule 15. A
    write that only takes models away or moves them does not read the gateway.
36. `synced: true` in the body stores the list with no read of the gateway.
    Only a daemon that pushes its list to a host sends it (037, rule 145a).
37. `ariadne ai-gateway coding` has `ls NAME`, `add NAME MODEL...` and
    `rm NAME MODEL...`. Each one prints the list after its change. `rm`
    refuses a model that is not in the list. All three run on `local` only.
38. The catalog of `claude-acp` has the row `claude-acp:<gateway>/<model>` for
    each coding model that the gateway of this daemon lists as a chat model
    (011, rule 16a). The daemon reads the gateways when it starts and on
    each refresh of the agents. A write of rule 34 that adds a model uses the
    list that rule 35 read. Another write keeps the rows of the models that
    stay. A host that takes a push with a new model reads its gateway after
    the answer. A gateway that does not answer gives no row, and the refresh
    succeeds.

### Sessions on a gateway model

39. A pin is on a gateway where its agent can run on one, a stored gateway
    has the name before the first `/` of its model, and the agent's own
    catalog does not list the model. A coding model of the gateway is always
    on the gateway.
40. A session with such a pin starts `claude-acp` with the environment that
    `omlx launch claude` sets:
    - `ANTHROPIC_BASE_URL`: the `base_url` without its `/v1`.
    - `ANTHROPIC_AUTH_TOKEN`: the key, or a placeholder where the gateway has
      none. `ANTHROPIC_API_KEY` is empty.
    - `ANTHROPIC_MODEL`, `ANTHROPIC_DEFAULT_OPUS_MODEL`,
      `ANTHROPIC_DEFAULT_SONNET_MODEL`, `ANTHROPIC_DEFAULT_HAIKU_MODEL` and
      `CLAUDE_CODE_SUBAGENT_MODEL`: the model.
    - `CLAUDE_CODE_MAX_CONTEXT_TOKENS`: the context window (rule 25), where
      the gateway gives one. `CLAUDE_CODE_AUTO_COMPACT_WINDOW` has the same
      value where it is from 100,000 to 1,000,000.
    - `API_TIMEOUT_MS` is `3000000`, and
      `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC` is `1`.
    The daemon does not send the model or an effort as a configuration option
    (021, rule 3). A session on the agent's own model gets none of these.
41. The launch reads the model list of the gateway first. It fails with the
    reason where the gateway does not answer, does not list the chat model, or
    gives it a context window below 49,152 tokens.
42. A switch to a gateway model, from one, or between two starts a new session
    with the handoff of 008, rule 25. The environment of a running agent
    cannot change. The daemon reads the new gateway before it stops the old
    agent, so a refused switch leaves the session as it is.
43. The agent has the key in its environment. The daemon puts `[key]` in its
    place in all that a session on a gateway gives out: the events, the live
    updates, the snapshot of a running turn, the title, the commands and the
    login of the session, its open questions, and the log lines. A permission
    request is cleaned before the daemon judges it. The learned choice, its
    event and its push to the hosts therefore have `[key]` too, and a later
    request of the same call still matches the choice. The decision model
    gets the cleaned text of a permission request and of a session error.

## Known gap

A key that the agent prints in two parts, one in each of two live chunks, is
not replaced in those chunks. The stored message has `[key]`.

## Acceptance criteria

- Rules 4, 33 and 34:
  `store.rs::the_coding_models_of_a_gateway_are_an_ordered_list_an_update_keeps`,
  `coding_models.rs::the_selection_is_empty_by_default_and_an_update_keeps_it`
  and `::openapi_carries_the_selection_and_the_fixed_rank`.
- Rule 35: `coding_models.rs::only_a_chat_model_of_the_gateway_is_accepted`
  and `::a_write_reads_the_gateway_once_to_add_and_never_to_remove`.
- Rule 36: `host_sync.rs::the_coding_models_reach_the_host_and_the_digest_repairs_their_drift`.
- Rule 37: `tests/ai_gateways.rs::coding_shows_adds_and_removes_the_coding_models`
  and `::coding_writes_nothing_for_a_model_that_is_not_selected_or_another_host`.
- Rule 38: `coding_models.rs::a_refresh_lists_a_row_for_each_selected_model_the_gateway_lists`
  and `::a_write_reads_the_gateway_once_to_add_and_never_to_remove`.
- Rules 39 and 40:
  `coding_models.rs::a_session_on_a_gateway_row_starts_claude_code_against_the_gateway`,
  `::a_gateway_with_no_key_and_no_context_window_sends_a_token_and_no_window`
  and `::a_session_on_the_agents_own_model_gets_no_gateway_setting`.
- Rule 41: `coding_models.rs::a_launch_the_gateway_cannot_serve_fails_with_the_reason`.
- Rule 42: `coding_models.rs::a_switch_to_and_from_a_gateway_row_lands_on_the_new_model`
  and `::a_switch_to_a_gateway_that_is_down_leaves_the_session_as_it_is`.
- Rule 43: `coding_models.rs::no_event_answer_or_log_carries_the_key_the_agent_prints`,
  `::the_error_of_a_failed_session_carries_no_key`,
  `::a_permission_choice_carries_no_key_and_still_matches`,
  `::the_snapshot_of_a_running_turn_carries_no_key`
  and `::an_open_question_carries_no_key`.

- Rule 27: `store.rs::the_default_decision_model_is_one_persistent_pair`
  and `ai_gateways.rs::the_default_can_be_set_and_cleared_even_after_gateway_deletion`.
- Rules 28 and 30: `ai_gateways.rs::the_default_can_be_set_and_cleared_even_after_gateway_deletion`
  and `::openapi_carries_the_routes_the_dtos_and_the_events`.
- Rule 29: `ai_gateways.rs::only_a_complete_pair_from_the_gateways_decision_models_is_accepted`
  and `::a_refusal_is_a_502_with_the_gateways_own_words`.
- Rules 31 and 32, CLI: `tests/ai_gateways.rs::default_reads_sets_and_clears_the_pair`,
  `::default_refuses_writes_to_other_hosts` and `::models_marks_the_decision_models_and_the_default`.


- Rules 1, 2 and 12, in the store:
  `store.rs::ai_gateway_rows_survive_reopening_and_keep_or_clear_their_key`.
- Rules 2 to 6 and 8:
  `ai_gateways.rs::the_routes_create_read_replace_and_delete_a_gateway`.
- Rules 7 to 9: `ai_gateways.rs::a_bad_field_is_a_400_that_names_it`.
- Rule 10: `ai_gateways.rs::each_change_publishes_the_gateway_without_its_key`,
  `::openapi_carries_the_routes_the_dtos_and_the_events`
  and `commands/events.rs::an_ai_gateway_frame_names_the_gateway`.
- Rules 11 and 12:
  `ai_gateways.rs::an_update_keeps_or_clears_the_key_and_no_answer_carries_it`,
  `::a_gateway_error_never_repeats_the_key`
  and `::model_details_never_repeat_the_key`.
- Rules 13 and 14:
  `ai_gateways.rs::models_marks_the_decision_models_and_sends_the_key`.
- Rule 15: `ai_gateways.rs::a_refusal_is_a_502_with_the_gateways_own_words`
  and `::a_redirect_is_a_502_and_is_not_followed`.
- Rule 16: `ai_gateways.rs::a_gateway_that_hangs_is_a_502_when_the_timeout_runs_out`
  and `::a_model_list_is_bounded_by_three_seconds`.
- Rule 17: `host_sync.rs::the_digest_covers_each_synced_item_and_answers_304_unchanged`
  and `::a_gateway_key_changed_on_the_host_is_repaired_from_the_digest`.
- Rules 18 to 20, in `crates/ariadne-cli/tests/ai_gateways.rs`:
  `ls_prints_the_url_and_whether_a_key_is_set`,
  `models_marks_the_decision_models_and_the_default`,
  `add_posts_the_gateway_and_prints_its_row`,
  `edit_changes_only_what_a_flag_names`,
  `edit_writes_nothing_with_no_flag_two_key_flags_or_an_unknown_name`
  and `rm_deletes_the_gateway_and_prints_its_name`.
- Rule 21: `hosts.rs::tests::every_command_declares_one_kind`.
- Rule 22: `dispatch.test.ts::patches an updated gateway and rereads its models, then drops a deleted one`.
- Rule 23, the data layer, in `queries.test.tsx`:
  `reads the gateways and the models of one gateway`,
  `gives the reason of a gateway that does not answer`,
  `caches a created gateway and rereads the list`,
  `replaces a gateway with no key in the body, and rereads its models`,
  `writes the coding models, and rereads the model catalog`
  and `drops a deleted gateway and its models`.
- Rule 23, the page, in `ui/src/features/ai-gateways/ai-gateways-page.test.tsx`:
  `shows a skeleton while the gateways load`,
  `shows one section for each gateway, with its base URL, key state and counts`,
  `shows an empty state with Add gateway when there is no gateway`,
  `says why the gateways do not load, and reads them again on Retry`,
  `keeps the sections under a warning when a later read of the gateways fails`,
  `says once that the default decision model does not load`,
  `folds and opens a section, and reads its models again when it opens`,
  `follows ai_gateway_updated and ai_gateway_deleted`,
  `adds a gateway with its name, base URL and key`,
  `edits a gateway and sends only the changed fields`,
  `removes a gateway after a confirmation`,
  `gives the focus back to the control that opened each dialog`,
  `focuses Add gateway when the section of an open dialog goes away before it closes`,
  `shows the count of the coding models while the models load`,
  `shows the type, the use and the facts of each model in its row`,
  `shows the Default pill in the header of the gateway that holds the default, folded or not`,
  `states the fact and the value of each pill in its name and its hint`,
  `updates the matching row and header when decision_model_updated arrives`,
  `says why a gateway does not answer`
  and `says that the models did not load when the daemon, not the gateway, fails`.
- Rule 23, the layout and the keyboard, in
  `ui/src/features/ai-gateways/ai-gateways-page.browser.test.tsx`:
  `folds each model row at %s pixels in the %s theme, with a word before each pill and nothing scrolled or cut`,
  `wraps a long name, base URL and model ID inside the narrowest screen`,
  `wraps a long reason of a gateway that does not answer, clear of its Retry`,
  `wraps a long reason of a failed read of %s`,
  `wraps a long reason of a failed later read of the gateways`,
  `focuses Add gateway when the first gateway replaces the empty state that added it`,
  `focuses Add gateway when the section of a removed gateway goes away`
  and `reaches each control in order with the keyboard, in the %s theme`.
- Rule 24, in `ai-gateways-page.test.tsx`:
  `sends no api_key for a new gateway with an empty one`,
  `shows a 400 that names %s under that field`,
  `shows a taken name under the name field`,
  `shows the 400 of the refused name %s under the name field`,
  `writes nothing when an edit changes nothing`,
  `clears the key with api_key ""`
  and `offers no Clear key for a gateway with no key`.
- Rule 25, in `ai-gateways-page.test.tsx`:
  `shows the type, the use and the facts of each model in its row`,
  `says in the hint of a Chat pill the type that the gateway gives`,
  `shows one Ariadne use pill for each selection of the row menu, with %s`,
  `tints a selected value, mutes the others, and gives each value its own icon`,
  `states the fact and the value of each pill in its name and its hint`,
  `holds the use of a decision model back until the default loads`
  and `says once that the default decision model does not load`. In
  `ai-gateways-page.browser.test.tsx`:
  `folds each model row at %s pixels in the %s theme, with a word before each pill and nothing scrolled or cut`
  and `fits the model columns side by side in %s pixels, with the longest values`.
- Rule 25a, in `ai-gateways-page.test.tsx`:
  `offers the coding control on chat models alone`,
  `adds a model to the coding models and removes it, writing the whole list`,
  `leaves a stored model that is no longer a chat model out of a write`
  and `says why a write of the coding models is refused`.
- Rule 25b, in `ai-gateways-page.test.tsx`:
  `follows the coding models of ai_gateway_updated`
  and `says in the side panel that a model is a coding model`. In
  `ai-gateways-page.browser.test.tsx`:
  `keeps the coding controls of a gateway's models inside the narrowest screen`.
- Rule 25c, in `ai-gateways-page.browser.test.tsx`:
  `folds each model row at %s pixels in the %s theme, with a word before each pill and nothing scrolled or cut`,
  `fits the model columns side by side in %s pixels, with the longest values`,
  `opens a model from the menu of its folded row, and gives the focus back to the menu`
  and `reaches each control in order with the keyboard, in the %s theme`.
- Rule 26, in `ai-gateways-page.test.tsx`:
  `shows the details of a model in a side panel`
  and `opens the panel from any cell of a model, and leaves out what the gateway does not say`.

## Sources

`crates/ariadne-store/src/ai_gateways.rs`, `crates/ariadne-api/src/ai_gateways.rs`,
`crates/ariadne-daemon/src/ai_gateways.rs`,
`crates/ariadne-daemon/src/http/ai_gateways.rs`,
`crates/ariadne-daemon/src/hosts/sync.rs`, `crates/ariadne-daemon/src/sync_digest.rs`,
`crates/ariadne-cli/src/commands/ai_gateway.rs`,
`ui/src/features/ai-gateways/`.
External: the OpenAI API reference, `GET /v1/models`. The `model_type` field is
an extension of the gateway, for example oMLX. The environment of rule 40 is
that of `omlx launch claude`.
