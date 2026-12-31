# Model prices Specification

## Purpose

The daemon has a table of token prices for the models of claude, codex and
antigravity. It gives the price of each model that one of these agents runs.

In scope:

- the source of the prices
- the shipped snapshot
- the daily fetch
- the price lookup and `GET /v1/prices`

Out of scope:

- the cost of a session, a task or a goal, and the stored token usage
  (`http-api-event-stream-and-usage`)
- the CLI, the desktop app and the metrics
- a second price source

Known gaps:

- `codex-auto-review`, the model of the Codex guardian subagent, is not on
  models.dev and has no price. Ariadne's sessions read no transcript of it.
- A claude alias is read off the claude-acp of the daemon that looks it up. For
  a session on another host, that host's daemon has the right one.

## Requirements

### Requirement: Source of the prices
The one source of the prices SHALL be `https://models.dev/api.json`.

#### Scenario: A fetch
- **WHEN** the daemon fetches prices
- **THEN** it reads that one file

### Requirement: Providers of the table
The table SHALL hold the models of the providers `anthropic`, `openai` and
`google` of the source.

#### Scenario: The snapshot
- **WHEN** a client reads the shipped table
- **THEN** it has only these three providers

### Requirement: Values of a price
A price SHALL have four values in USD for each million tokens: input, cache
read, cache write and output.

#### Scenario: A price
- **WHEN** a client reads a row
- **THEN** it has the four values

### Requirement: Cache price that the source leaves out
A cache price that models.dev leaves out SHALL be the input price.

#### Scenario: No cache price
- **WHEN** models.dev gives no cache price
- **THEN** the cache price is the input price

### Requirement: Base price of a model
The price SHALL be the base price of a model. A higher price for a long context
is not kept.

#### Scenario: A long context price
- **WHEN** a model has a higher price for a long context
- **THEN** the table keeps the base price

### Requirement: Model with no cost
A model with no cost SHALL NOT be in the table.

#### Scenario: No cost
- **WHEN** a model has no cost
- **THEN** the table does not have it

### Requirement: Malformed cost
A cost SHALL be malformed where it is not an object, where input or output is
absent, or where a value is not a number of zero or more.

#### Scenario: Not an object
- **WHEN** a cost is not an object
- **THEN** it is malformed

#### Scenario: No output value
- **WHEN** a cost has no output value
- **THEN** it is malformed

#### Scenario: Below zero
- **WHEN** a value is below zero
- **THEN** the cost is malformed

### Requirement: Explicit null cost or price
An explicit `null` cost or price SHALL be malformed, not absent.

#### Scenario: A null cost
- **WHEN** a cost is `null`
- **THEN** it is malformed

### Requirement: Snapshot in the binary
The daemon binary SHALL carry a snapshot,
`crates/ariadne-daemon/models-dev/prices.json`. It holds the time it was taken
and, for each model, only the cost fields of a price (see "Values of a price").

#### Scenario: The shipped snapshot
- **WHEN** the daemon reads its snapshot
- **THEN** each model has only the fields of a price

### Requirement: Snapshot command
`cargo run -p ariadne-daemon --example price-snapshot` SHALL write the snapshot
again from models.dev.

#### Scenario: A new snapshot
- **WHEN** a developer runs the command
- **THEN** it writes the shipped form

### Requirement: Prices without a network
The daemon SHALL give the prices of the snapshot where it is new, and where it
has no network.

#### Scenario: A new daemon
- **WHEN** a new daemon gives its prices
- **THEN** they are those of the snapshot

#### Scenario: A failed first fetch
- **WHEN** the fetch fails on a new daemon
- **THEN** the daemon gives the prices of the snapshot

### Requirement: Daily price fetch
The daemon SHALL fetch models.dev one time each day.

#### Scenario: Each interval
- **WHEN** a day passes
- **THEN** the daemon fetches again

### Requirement: Stored fetch
The daemon SHALL keep the reduced document and the time of the fetch in its
store.

#### Scenario: A fetch
- **WHEN** a fetch succeeds
- **THEN** the store holds the document and the time

### Requirement: Day of the fetch
The day SHALL be counted on the clock from the last attempt, which the store
keeps. So a restart within a day of a fetch, good or failed, does not fetch.

#### Scenario: A restart
- **WHEN** the daemon restarts within a day of a fetch
- **THEN** it does not fetch

#### Scenario: A failed attempt
- **WHEN** the daemon restarts within a day of a failed fetch
- **THEN** it does not fetch

### Requirement: Request of the price fetch
The request of the price fetch SHALL name the published file.

#### Scenario: A request
- **WHEN** the daemon asks models.dev
- **THEN** the request names the file

### Requirement: No user data in the price fetch
The request of the price fetch SHALL carry no data of the user.

#### Scenario: A request
- **WHEN** the daemon asks models.dev
- **THEN** the request has no user data

### Requirement: Last table after a failed fetch
A fetch that fails, or that gives a document that is not JSON, that has a
malformed model or cost, or in which one provider has no price, SHALL keep the
last table.

#### Scenario: A failed fetch
- **WHEN** a fetch fails
- **THEN** the table stays

#### Scenario: Not JSON
- **WHEN** the document is not JSON
- **THEN** the table stays

#### Scenario: A malformed cost
- **WHEN** a model has a malformed cost
- **THEN** the table stays

#### Scenario: An empty provider
- **WHEN** one provider has no price
- **THEN** the table stays

### Requirement: Warning of a failed fetch
A fetch that fails, or that gives a document that is not JSON, that has a
malformed model or cost, or in which one provider has no price, SHALL record a
warning.

#### Scenario: A failed fetch
- **WHEN** a fetch fails
- **THEN** a warning is recorded

#### Scenario: A bad document
- **WHEN** the document is not JSON
- **THEN** a warning is recorded

### Requirement: Fetched row over the snapshot
A fetched row SHALL go over the snapshot row of the same model.

#### Scenario: Both sources
- **WHEN** a model is in the snapshot and in the fetch
- **THEN** the fetched row counts, with the source `fetch`

### Requirement: Model of the snapshot alone
A model that only the snapshot has SHALL stay.

#### Scenario: A model the fetch lacks
- **WHEN** the fetch does not have a model of the snapshot
- **THEN** it stays in the table

### Requirement: Newer snapshot
A snapshot newer than the kept fetch SHALL go over it, as after an upgrade with
no network.

#### Scenario: An upgrade
- **WHEN** the snapshot is newer than the kept fetch
- **THEN** the snapshot rows count

### Requirement: Switch off of the price fetch
`ARIADNE_PRICE_FETCH=off` in the daemon's environment SHALL stop the daily
fetch.

#### Scenario: The variable
- **WHEN** a daemon has `ARIADNE_PRICE_FETCH=off`
- **THEN** it fetches nothing

### Requirement: Price fetch off in tests
Each test that starts a daemon SHALL set `ARIADNE_PRICE_FETCH=off`, over any
value it inherits.

#### Scenario: A test daemon
- **WHEN** a test starts a daemon binary
- **THEN** the daemon fetches nothing

### Requirement: Test of the price fetch
The one exception SHALL be the test of the fetch itself: its daemon has the
variable unset and a proxy of the test, so no request leaves the machine.

#### Scenario: The fetch test
- **WHEN** the test of the fetch starts a daemon
- **THEN** the request goes to the proxy of the test

### Requirement: Runs that start no daemon
A `relay` or `--help` run SHALL start no daemon.

#### Scenario: A help run
- **WHEN** a user runs the daemon with `--help`
- **THEN** no daemon starts

### Requirement: No fetch without a daemon
A `relay` or `--help` run SHALL fetch nothing.

#### Scenario: A help run
- **WHEN** a user runs the daemon with `--help`
- **THEN** nothing is fetched

### Requirement: Daemon without the variable
A daemon that `cargo run` or a user starts without the variable SHALL fetch.

#### Scenario: A user daemon
- **WHEN** the user starts the daemon without the variable
- **THEN** it fetches

### Requirement: Price lookup
The price lookup SHALL take an agent id and a model name, and give a price or
none.

#### Scenario: A lookup
- **WHEN** the daemon looks up a model of an agent
- **THEN** it gets a price or none

### Requirement: Model name of a lookup
The model name SHALL be a session's model, such as `claude-acp:sonnet`, or a
real model id of a transcript.

#### Scenario: A transcript id
- **WHEN** a lookup takes a real model id
- **THEN** it takes the price of that model

### Requirement: Suffix in brackets
A suffix in brackets of the model name, such as `[1m]`, SHALL NOT count.

#### Scenario: A context suffix
- **WHEN** the name ends in `[1m]`
- **THEN** the lookup ignores the suffix

### Requirement: Effort at the end of an antigravity model
For `antigravity-acp`, a model that the table does not list SHALL also lose an
effort at its end: `-minimal`, `-low`, `-medium` or `-high`.

#### Scenario: An effort suffix
- **WHEN** an `antigravity-acp` model ends in `-high` and the table does not
  list it
- **THEN** it takes the price of the name without it

### Requirement: Provider of claude-acp
`claude-acp` SHALL read `anthropic`.

#### Scenario: A claude lookup
- **WHEN** a lookup names `claude-acp`
- **THEN** it reads the models of `anthropic`

### Requirement: Provider of codex-acp
`codex-acp` SHALL read `openai`.

#### Scenario: A codex lookup
- **WHEN** a lookup names `codex-acp`
- **THEN** it reads the models of `openai`

### Requirement: Providers of antigravity-acp
`antigravity-acp` SHALL read `google`, then `anthropic`.

#### Scenario: An antigravity lookup
- **WHEN** a lookup names `antigravity-acp`
- **THEN** it reads the models of `google` first and those of `anthropic` second

### Requirement: Agent with no price
No other agent SHALL have a price.

#### Scenario: Another agent
- **WHEN** a lookup names another agent
- **THEN** it gives none

### Requirement: Claude aliases
The claude aliases `opus`, `sonnet`, `haiku` and `fable` SHALL be the model that
this daemon's claude-acp names on its model option (`agent-launch`): the name
`Opus 5.6` is `claude-opus-5-6`.

#### Scenario: An alias
- **WHEN** the option of `opus` names `Opus 5.6`
- **THEN** `opus` takes the price of `claude-opus-5-6`

#### Scenario: Each offered model
- **WHEN** the three agents offer their models
- **THEN** each one has a price in the snapshot

### Requirement: Default claude alias
The claude alias `default` SHALL be the model that the description of its option
names, in the same form.

#### Scenario: The default alias
- **WHEN** the description of `default` names a model
- **THEN** `default` takes its price

### Requirement: Uncertain claude alias
A claude alias SHALL have no price where the daemon has no claude-acp, where the
option names no version or another family, or where the table lacks the named
model.

#### Scenario: No claude-acp
- **WHEN** the daemon has no claude-acp
- **THEN** the alias has no price

#### Scenario: No version
- **WHEN** the option names no version
- **THEN** the alias has no price

#### Scenario: A model the table lacks
- **WHEN** the table lacks the named model
- **THEN** the alias has no price

### Requirement: Option names of discovery
Discovery SHALL keep the name of each option for the claude aliases (see "Claude
aliases", "Default claude alias").

#### Scenario: A discovery
- **WHEN** the daemon discovers the claude options
- **THEN** it keeps their names

### Requirement: Catalog without names
A kept catalog without names SHALL be read again (`agent-launch`, "Repaired
catalog").

#### Scenario: An old catalog
- **WHEN** a kept catalog has no names
- **THEN** the daemon reads it again

### Requirement: Price of the gemini-4-carbon preset
The antigravity preset `gemini-pro-orchestrator` SHALL take the price of
`gemini-4-carbon`, the model that its name gives.

#### Scenario: The preset
- **WHEN** a lookup names `gemini-pro-orchestrator`
- **THEN** it takes the price of `gemini-4-carbon`

### Requirement: Price of the gemini-4-neon preset
The antigravity preset `gemini-pro-orchestrator-neon` SHALL take the price of
`gemini-4-neon`, the model that its name gives.

#### Scenario: The preset
- **WHEN** a lookup names `gemini-pro-orchestrator-neon`
- **THEN** it takes the price of `gemini-4-neon`

### Requirement: Price of a gateway model
A model of an AI gateway (`ai-gateways`) SHALL have no price.

#### Scenario: A gateway model
- **WHEN** a lookup names a gateway model
- **THEN** it gives none

### Requirement: Price of a local model
A local model SHALL have no price.

#### Scenario: A local model
- **WHEN** a lookup names a local model
- **THEN** it gives none

### Requirement: Price route
`GET /v1/prices` SHALL give `fetched_at`, the time of the last successful fetch
or null, and the rows.

#### Scenario: Before a fetch
- **WHEN** no fetch succeeded
- **THEN** `fetched_at` is null and the rows are given

### Requirement: Fields of a price row
Each row of `GET /v1/prices` SHALL have its provider, its model, the four values
and its `source`: `snapshot` or `fetch`.

#### Scenario: A row
- **WHEN** a client reads the route
- **THEN** each row names its source
