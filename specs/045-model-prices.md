---
id: model-prices
status: current
updated: 2026-12-29
areas: [api, store, daemon]
commits: []
tests:
  - crates/ariadne-daemon/tests/it/prices.rs
  - crates/ariadne-daemon/src/timeouts.rs
---

# Model prices

The daemon has a table of token prices for the models of claude, codex and antigravity.
It gives the price of each model that one of these agents runs.

## Scope

In: the source of the prices, the shipped snapshot, the daily fetch, the price
lookup and `GET /v1/prices`.

Out: the cost of a session, a task or a goal. The stored token usage (012). The
CLI, the desktop app and the metrics. A second price source.

## Behavior

### The table

1. The one source is `https://models.dev/api.json`. The table holds the models
   of its providers `anthropic`, `openai` and `google`.
2. A price has four values in USD for each million tokens: input, cache read,
   cache write and output.
3. A cache price that models.dev leaves out is the input price.
4. The price is the base price of a model. A higher price for a long context is
   not kept.
5. A model with no readable input and output cost is not in the table. So is a
   model with a negative cost or a cache cost that is not a number.

### Snapshot and fetch

6. The daemon binary carries a snapshot,
   `crates/ariadne-daemon/models-dev/prices.json`. It holds the time it was
   taken and, for each model, only the cost fields of rule 2.
7. `cargo run -p ariadne-daemon --example price-snapshot` writes the snapshot
   again from models.dev.
8. A new daemon, and a daemon with no network, gives the prices of the snapshot.
9. The daemon fetches models.dev one time each day. It keeps the reduced
   document and the time of the fetch in its store.
10. The day is counted on the clock from the last kept fetch or the last
    attempt. So a restart within a day of a good fetch does not fetch.
11. The request names the published file and carries no data of the user.
12. A fetch that fails keeps the last table and records a warning. So does a
    document that is not JSON, or in which one provider has no price.
13. A fetched row goes over the snapshot row of the same model. A model that
    only the snapshot has stays.
14. A snapshot newer than the kept fetch goes over it, as after an upgrade with
    no network.

### The lookup

15. The lookup takes an agent id and a model name, and gives a price or none.
16. The model name is a session's model, such as `claude-acp:sonnet`, or a real
    model id of a transcript. A suffix in brackets, such as `[1m]`, does not count.
17. `claude-acp` reads `anthropic`, and `codex-acp` reads `openai`.
    `antigravity-acp` reads `google`, then `anthropic`. No other agent has a price.
18. The claude aliases `opus`, `sonnet`, `haiku` and `fable` take the price of
    the highest version of that family in the table.
19. The claude alias `default` takes the price of `opus`: claude-acp describes it
    as the current Opus.
20. The antigravity presets `gemini-pro-orchestrator` and
    `gemini-pro-orchestrator-neon` take the price of `gemini-4-carbon` and
    `gemini-4-neon`, the models that their names give.
21. A model of an AI gateway (042) and a local model have no price.

### The route

22. `GET /v1/prices` gives `fetched_at`, the time of the last successful fetch or
    null, and the rows. Each row has its provider, its model, the four values and
    its `source`: `snapshot` or `fetch`.

## Acceptance criteria

- The binary carries the three providers (rules 1, 6):
  `crates/ariadne-daemon/tests/it/prices.rs::the_snapshot_holds_only_the_three_providers_and_the_fields_of_a_price`.
- The snapshot holds only the fields of a price (rules 4, 6):
  `crates/ariadne-daemon/tests/it/prices.rs::the_snapshot_command_keeps_only_what_a_price_needs`.
- The daemon fetches one time each day (rules 9, 10):
  `crates/ariadne-daemon/src/timeouts.rs::a_daemon_fetches_the_model_prices_once_a_day`,
  `crates/ariadne-daemon/tests/it/prices.rs::the_daemon_fetches_again_after_each_interval`,
  `crates/ariadne-daemon/tests/it/prices.rs::the_daemon_fetches_once_in_an_interval_and_not_again_after_a_restart`.
- The fetch is kept in the store (rules 9, 13):
  `crates/ariadne-daemon/tests/it/prices.rs::a_fetch_is_kept_in_the_store_and_each_row_names_its_source`.
- A newer snapshot wins (rule 14):
  `crates/ariadne-daemon/tests/it/prices.rs::a_snapshot_newer_than_the_kept_fetch_wins`.
- A new daemon gives the snapshot (rule 8):
  `crates/ariadne-daemon/tests/it/prices.rs::a_new_daemon_gives_the_prices_of_the_snapshot`.
- A failed or malformed fetch keeps the table and warns (rules 8, 12):
  `crates/ariadne-daemon/tests/it/prices.rs::a_failed_or_malformed_fetch_keeps_the_last_table_and_warns`.
- The fetch sends no data of the user (rule 11):
  `crates/ariadne-daemon/tests/it/prices.rs::the_fetch_sends_no_data_of_the_user`,
  `crates/ariadne-daemon/tests/it/prices.rs::the_daemon_asks_models_dev_for_its_published_file`.
- A price has four values (rules 2, 3):
  `crates/ariadne-daemon/tests/it/prices.rs::a_cache_price_that_models_dev_leaves_out_is_the_input_price`.
- The lookup takes a real model id with a suffix (rules 15, 16, 17):
  `crates/ariadne-daemon/tests/it/prices.rs::a_real_model_id_takes_its_own_price_and_a_suffix_does_not_count`.
- The lookup takes an alias (rules 18, 19):
  `crates/ariadne-daemon/tests/it/prices.rs::a_claude_alias_takes_the_price_of_the_highest_version_of_its_family`.
- An antigravity preset has a price (rule 20):
  `crates/ariadne-daemon/tests/it/prices.rs::an_antigravity_orchestrator_takes_the_price_of_the_model_it_names`.
- Each offered model of the three agents has a price (rules 17 to 20):
  `crates/ariadne-daemon/tests/it/prices.rs::each_model_that_the_three_agents_offer_has_a_price_in_the_snapshot`.
- A gateway model and a local model have none (rules 17, 21):
  `crates/ariadne-daemon/tests/it/prices.rs::a_gateway_model_and_a_local_model_have_no_price`.
- The route gives the table, the fetch time and each source (rule 22):
  `crates/ariadne-daemon/tests/it/prices.rs::a_fetch_is_kept_in_the_store_and_each_row_names_its_source`,
  `crates/ariadne-daemon/tests/it/prices.rs::a_new_daemon_gives_the_prices_of_the_snapshot`.
- The snapshot command writes the shipped form (rule 7):
  `crates/ariadne-daemon/tests/it/prices.rs::the_snapshot_command_keeps_only_what_a_price_needs`.

## Known gap

`codex-auto-review`, the model of the Codex guardian subagent, is not on
models.dev and has no price. Ariadne's sessions read no transcript of it.

## Sources

- `https://models.dev/api.json`
- `crates/ariadne-daemon/src/prices.rs`
- `crates/ariadne-daemon/examples/price-snapshot.rs`
- `crates/ariadne-daemon/src/http/prices.rs`
- `crates/ariadne-store/src/model_prices.rs`
