# Webhooks and tunnel Specification

## Purpose

Signed forge deliveries wake the repository fetch of `pull-requests`.

The listener is the first surface the daemon exposes beyond the machine. A port of
its own keeps that surface narrow: one signed route and nothing of `/v1`. The
transport is the daemon's alone. The session task's tests prove for a prompt that
an agent is handed the same news either way.

In scope:

- the listener
- authentication
- hook registration
- the public URL handle
- fetch modes
- visible hook status
- the smee.io client that writes the public URL at run time, with its switch

Out of scope:

- Node
- the `smee` binary
- a tunnel server of Ariadne's own

## Requirements

### Requirement: API on a port of its own
The API MUST use a different port from the listener, since a tunnel forwards every
request to its target port.

#### Scenario: A tunnel target
- **WHEN** the listener binds its address
- **THEN** it is apart from the port of the API, and serves no API and no docs

### Requirement: Same rows for both transports
A fetch SHALL record the same pull request rows whether a delivery or the timer
brought it.

#### Scenario: A delivery and a timer fetch
- **WHEN** a delivery and a timer fetch read the same forge state
- **THEN** they record the same pull request rows

### Requirement: News routing reads the rows
Later news routing SHALL read those rows and nothing else (`pull-requests`,
"Count from the forge and the marks"), so an agent is handed the same news
either way.

#### Scenario: News after a delivery
- **WHEN** news is routed after a fetch of either kind
- **THEN** it comes from the recorded rows

### Requirement: Listener of every daemon
Every daemon SHALL start a webhook listener, including a daemon with no
`tcp_listen`.

#### Scenario: A daemon with no TCP address
- **WHEN** a daemon has no `tcp_listen`
- **THEN** it still starts the webhook listener

### Requirement: Address of the listener
`webhook_listen` SHALL be an optional socket address in `config.toml`. When absent,
the listener binds `127.0.0.1:0`, and the operating system chooses a free port,
avoiding collisions between daemon instances.

#### Scenario: No address
- **WHEN** `config.toml` has no `webhook_listen`
- **THEN** the listener binds a random loopback port

#### Scenario: A fixed address
- **WHEN** `config.toml` sets `webhook_listen`
- **THEN** the listener binds it, apart from the API

#### Scenario: Both keys
- **WHEN** `config.toml` sets the webhook keys
- **THEN** the daemon reads both

### Requirement: Bound address for the tunnel
The tunnel SHALL need only the actual bound address, which the listener supplies.

#### Scenario: A random port
- **WHEN** the listener binds a random port
- **THEN** the tunnel takes the bound address

### Requirement: Logged address of the listener
The daemon SHALL log that address.

#### Scenario: A started listener
- **WHEN** the listener binds
- **THEN** the daemon logs its address

### Requirement: Address for a reverse proxy
A reverse proxy MAY use a fixed configured address, and SHALL NOT be required to.

#### Scenario: A proxy
- **WHEN** a reverse proxy points at a fixed configured address
- **THEN** that is no error

### Requirement: Initial public URL
`webhook_public_url` SHALL supply the initial public URL.

#### Scenario: A configured URL
- **WHEN** `config.toml` sets `webhook_public_url`
- **THEN** it is the public URL at start

### Requirement: Handle of the public URL
The forge poll SHALL hand out a cloned handle of the public URL over a watch
channel.

#### Scenario: Two holders
- **WHEN** two parts of the daemon take the handle
- **THEN** both see the same URL

### Requirement: Set and withdraw of the public URL
Setting a URL on the handle SHALL publish a changed URL; setting none withdraws
it.

#### Scenario: A withdrawal
- **WHEN** none is set on the handle
- **THEN** the URL is withdrawn

### Requirement: Reconciliation on a URL change
The poll SHALL follow that channel and reconcile each integration.

#### Scenario: A changed URL
- **WHEN** the public URL changes
- **THEN** each integration is reconciled, and the hooks are updated

### Requirement: One route of the listener
The listener SHALL serve only `POST /webhooks/github/{repository_id}`. It has no
API, documentation, or CORS middleware.

#### Scenario: Another route
- **WHEN** a request asks the listener for the API or the docs
- **THEN** it does not serve them

### Requirement: Cap on a delivery body
Bodies larger than 1 MiB SHALL receive 413.

#### Scenario: A large body
- **WHEN** a delivery has more than 1 MiB
- **THEN** the answer is 413

### Requirement: Integration of a delivery
The named integration MUST exist, be enabled, match the route's forge, and have a
secret.

#### Scenario: A disabled integration
- **WHEN** a delivery names a disabled integration
- **THEN** it is refused

### Requirement: GitHub signature check
For GitHub, the listener SHALL check `X-Hub-Signature-256`, with `sha256=` and
HMAC-SHA256 over the raw bytes, by constant-time verification.

#### Scenario: A signed delivery
- **WHEN** a delivery has the correct signature of its raw bytes
- **THEN** it is accepted

### Requirement: Refused credentials
Missing or incorrect credentials SHALL receive 401 and cause no write or fetch.

#### Scenario: A bad signature
- **WHEN** a delivery has a bad signature
- **THEN** the answer is 401 with no write and no fetch

### Requirement: Accepted delivery
An authenticated delivery SHALL record `webhook_last_delivery_at` and receive 202.

#### Scenario: A signed delivery
- **WHEN** a signed delivery arrives
- **THEN** its time is recorded, and the answer is 202

### Requirement: Fetch of a delivery
An authenticated delivery SHALL wake the repository's fetch unless `X-Github-Event`
says `ping`: an authenticated ping records its timestamp but causes no fetch.

#### Scenario: A push delivery
- **WHEN** a signed delivery of another event arrives
- **THEN** one fetch is woken

#### Scenario: A ping
- **WHEN** a signed ping arrives
- **THEN** its time is recorded, and no fetch runs

### Requirement: Fetch instead of the payload
A delivery that wakes the fetch SHALL trigger one fetch instead of applying its
payload. A missed delivery costs nothing more than the next one.

#### Scenario: A missed delivery
- **WHEN** a delivery is missed and the next one arrives
- **THEN** one fetch reads all the changes

### Requirement: Burst of deliveries
Concurrent wakes SHALL follow the coalescing rule of "Wakes during a fetch" in
`pull-requests`; a burst of deliveries for one push — `check_run`, `check_suite`
and `status` events alike — folds into its one fixed debounce window, so it
costs one fetch, not one per delivery.

#### Scenario: A burst of wakes
- **WHEN** a burst of wakes arrives
- **THEN** one debounce fetch runs, and continued deliveries do not move its
  deadline

### Requirement: Webhook fields of an integration
The forge integration record SHALL hold `webhook_id`, `webhook_secret`,
`webhook_url`, `webhook_state`, `webhook_error`, `webhook_last_delivery_at`, and
`webhook_rights_refused` (0 or 1, default 0).

#### Scenario: A rights refusal stored
- **WHEN** the forge refuses a hook for rights
- **THEN** the row stores it, and a new forge identity clears it

### Requirement: Defaults of the webhook fields
`webhook_state` SHALL default to `polling`, and `webhook_rights_refused` is never
null; the rest are nullable.

#### Scenario: A new integration
- **WHEN** an integration is new
- **THEN** its `webhook_state` is `polling`

### Requirement: Secret of an integration
Each integration SHALL receive 32 cryptographically random bytes, encoded as 64
hexadecimal characters.

#### Scenario: A generated secret
- **WHEN** a secret is generated
- **THEN** it has 64 hexadecimal characters

### Requirement: Secret stored before the hook
The secret SHALL be stored before the hook is created, because the forge can
immediately send a ping.

#### Scenario: A ping at once
- **WHEN** the forge sends a ping as soon as the hook exists
- **THEN** the secret is already stored

### Requirement: Secret kept private
Public DTOs SHALL exclude the secret, and hook errors redact it.

#### Scenario: A refused hook
- **WHEN** a hook error names the secret
- **THEN** the error has the secret redacted

### Requirement: Hook of an integration
An enabled integration with a public URL SHALL want one hook at
`<url>/webhooks/<kind>/<repository_id>`.

#### Scenario: A public URL
- **WHEN** an enabled integration has a public URL
- **THEN** its hook is at that URL with the path of its repository

### Requirement: Hook URL through the tunnel
A smee.io channel URL serves its own path only, so through the tunnel the route
SHALL go in the query instead:
`<channel url>?route=/webhooks/<kind>/<repository_id>`.

#### Scenario: A channel URL
- **WHEN** the public URL is a channel of the tunnel
- **THEN** the hook URL has the route in the `route` query

### Requirement: Reconciliation of a hook
Reconciliation SHALL create a missing hook, check a stored hook at startup, and
update a changed URL.

#### Scenario: A changed URL
- **WHEN** the public URL changes
- **THEN** the hook is updated

#### Scenario: A stored hook at startup
- **WHEN** the daemon starts with a stored hook
- **THEN** it checks the hook without another creation, and fetches once

### Requirement: Events of a GitHub hook
A GitHub hook SHALL request `pull_request`, `pull_request_review`,
`pull_request_review_comment`, `issue_comment`, `check_suite`, `check_run`,
`status`, and `issues` events, with TLS verification enabled.

#### Scenario: A new hook
- **WHEN** a GitHub hook is created
- **THEN** it has those events with TLS verification

### Requirement: Secret kept by a URL update
A GitHub URL update SHALL use the configuration endpoint to preserve the secret.

#### Scenario: A URL update
- **WHEN** a GitHub hook gets a new URL
- **THEN** its secret stays

### Requirement: Hook body on standard input
Every hook request — creation and the configuration update alike — SHALL send its
JSON body to `gh api` on standard input (`--input -`), the secret included, never
as a command-line argument a process list could read.

#### Scenario: A creation
- **WHEN** a hook is created
- **THEN** the secret and the rest of the body reach `gh` on standard input

### Requirement: Live hook
A successful registration or update SHALL store the hook ID and URL and enter
`live`.

#### Scenario: A registered hook
- **WHEN** the registration works
- **THEN** the state is `live`

### Requirement: Fetch of a live hook
On a live hook, the worker SHALL enter `WakeOnly` and fetch once to catch earlier
changes.

#### Scenario: Activation
- **WHEN** a hook enters `live`
- **THEN** one fetch runs, and no timer fetch runs while it is live

### Requirement: No duplicate registration fetch
Startup and enable SHALL also fetch once, without a duplicate registration fetch.

#### Scenario: Enable with a public URL
- **WHEN** an integration with a public URL is enabled
- **THEN** it fetches once

### Requirement: Events that do not recreate the hook
Delivery timestamps and other repository events SHALL NOT recreate the hook.

#### Scenario: A delivery
- **WHEN** a delivery records its time
- **THEN** the hook is not created again

### Requirement: Refused hook creation
A creation refusal SHALL enter `polling` and preserve the forge's message in
`webhook_error`, with the secret redacted.

#### Scenario: A refusal with no rights named
- **WHEN** a creation is refused for a reason that names no rights
- **THEN** the forge's message is kept, the timer fetches, and there is no retry

### Requirement: Rights refusal
A creation refusal SHALL be a rights refusal when the forge answers 404 or names a
missing scope or admin rights. `gh` gives "Not Found (HTTP 404)" with a hint about
the `admin:repo_hook` scope.

#### Scenario: A 404 or a missing scope
- **WHEN** the refusal is a 404, or names a missing scope or admin rights
- **THEN** it is a rights refusal

### Requirement: Invalid scope is no rights refusal
A scope the request gets wrong, such as "invalid scope", SHALL be no rights
refusal.

#### Scenario: An invalid scope
- **WHEN** the refusal says "invalid scope"
- **THEN** it is no rights refusal

### Requirement: Flag of a rights refusal
A rights refusal SHALL also set `webhook_rights_refused`, and every other
reconcile result clears it.

#### Scenario: Another result
- **WHEN** a later reconcile has another result
- **THEN** `webhook_rights_refused` is cleared

### Requirement: Retry of a rights refusal
While `webhook_rights_refused` holds with the integration enabled and its switch on
(see "Switch and interval fields"), each timer fetch SHALL first retry the registration
through the same reconcile.

#### Scenario: Timer retries
- **WHEN** a rights refusal holds
- **THEN** it polls with the redacted message and `rights_refused`, and each timer
  fetch retries the registration

### Requirement: Successful retry
A retry that succeeds SHALL enter `live` and `WakeOnly` with no restart, and that
timer fetch is its catch-up fetch.

#### Scenario: A retry that works
- **WHEN** a retry works
- **THEN** the hook is `live` and `WakeOnly` with no restart

### Requirement: Retry with no URL
A retry with the URL withdrawn SHALL create no hook.

#### Scenario: A withdrawn URL, a switch off or a disable
- **WHEN** the URL is withdrawn, the switch is off or the integration is disabled
- **THEN** a rights refusal retries no hook

### Requirement: No retry of other refusals
Other refusals SHALL get no retry.

#### Scenario: Another refusal
- **WHEN** a creation is refused for another reason
- **THEN** no timer fetch retries it

### Requirement: Polling with no public URL
No public URL SHALL mean `polling`, with the reason the URL was withdrawn as the
error, or no error.

#### Scenario: A withdrawn URL with a reason
- **WHEN** the URL is withdrawn with a reason
- **THEN** the state is `polling` with that error

### Requirement: Withdrawal of the public URL
A withdrawn URL SHALL clear the public address, restore `Timer`, and wake one
fetch.

#### Scenario: A withdrawal
- **WHEN** the URL is withdrawn
- **THEN** the repository is on the timer, and one fetch runs

### Requirement: Hook ID kept through a withdrawal
The hook ID SHALL remain stored for an update when a public URL returns.

#### Scenario: A URL that returns
- **WHEN** a public URL returns
- **THEN** the stored hook is updated

### Requirement: Stored hook that is gone
A stored hook returning 404 during reconciliation SHALL clear its ID and URL and
enter `polling`.

#### Scenario: A missing hook
- **WHEN** reconciliation gets 404 for a stored hook
- **THEN** its ID and URL are cleared, and the state is `polling`

### Requirement: Fetch after a lost hook
That transition to `polling` for a lost hook SHALL also restore `Timer` and wake
one fetch.

#### Scenario: A lost hook
- **WHEN** a stored hook is found missing
- **THEN** the timer is restored, and one fetch runs

### Requirement: Failed hook state
Another update or deletion failure SHALL enter `failed`, retaining the hook ID and
error for recovery.

#### Scenario: A failed update
- **WHEN** a hook update fails for another reason
- **THEN** the ID stays, the error has the secret redacted, and the timer fetches

### Requirement: Timer of a failed hook
`failed` SHALL also use `Timer`.

#### Scenario: A failed state
- **WHEN** the state is `failed`
- **THEN** the repository is on the timer

### Requirement: Recovery of a failed hook
URL changes or a subsequent enable SHALL retry reconciliation; only a rights
refusal is retried on the timer.

#### Scenario: A new URL after a failure
- **WHEN** the URL changes after a failed update
- **THEN** reconciliation runs again

### Requirement: Disable deletes the hook
Disabling SHALL cancel the worker and delete the stored hook. A missing hook counts
as a successful deletion.

#### Scenario: A disable
- **WHEN** an integration with a hook is disabled
- **THEN** its worker stops and its hook is deleted

### Requirement: Disabled integration and deliveries
The secret SHALL stay private, and a disabled integration rejects deliveries.

#### Scenario: A delivery to a disabled integration
- **WHEN** a delivery arrives for a disabled integration
- **THEN** it is rejected

### Requirement: Replaced forge identity
Replacing the forge identity SHALL clear its hook metadata and secret atomically.

#### Scenario: A changed remote
- **WHEN** the remote of an integration changes
- **THEN** the old hook is deleted, and enabling uses a new secret and ID

### Requirement: Old hook removed with its own coordinates
Replacement or repository deletion SHALL remove the old hook using its original
forge coordinates.

#### Scenario: Replace and enable in one edit
- **WHEN** one edit replaces a remote and enables it
- **THEN** the new remote gets its own hook

### Requirement: Failed hook cleanup
A cleanup failure SHALL log an error; it cannot authorize old deliveries against
the new identity.

#### Scenario: A cleanup that fails
- **WHEN** the old hook cannot be removed
- **THEN** an error is logged, and its deliveries are not accepted

### Requirement: Event of a hook status change
Each changed hook status or delivery timestamp SHALL emit `repository_updated`
under `http-api-event-stream-and-usage`.

#### Scenario: A delivery
- **WHEN** the delivery timestamp changes
- **THEN** `repository_updated` is emitted

### Requirement: Webhook block of a forge DTO
`ForgeDto.webhook` SHALL contain `state`, `url`, `error`, `last_delivery_at`,
`fetch_error`, and `rights_refused`.

#### Scenario: A repository read
- **WHEN** a repository with a forge is read
- **THEN** its webhook block has those fields

### Requirement: Rights refused in the DTO
`rights_refused` SHALL be true while the last registration was a rights refusal
(see "Rights refusal").

#### Scenario: A refused registration
- **WHEN** the last registration was a rights refusal
- **THEN** `rights_refused` is true

### Requirement: Fetch error of the DTO
`fetch_error` SHALL be why the last fetch of the repository's requests failed, and
null once one works.

#### Scenario: A fetch that works
- **WHEN** a fetch works after a failed one
- **THEN** `fetch_error` is null

### Requirement: Fetch error during a rate limit
While a rate limit pauses the worker (`pull-requests`, "Fetch error of a paused
worker"), `fetch_error` SHALL read `rate limited until <RFC 3339 time>` instead,
whatever delivered the wake that found it.

#### Scenario: A rate limit
- **WHEN** a rate limit pauses the worker
- **THEN** `fetch_error` reads the pause

#### Scenario: A rate-limited fetch
- **WHEN** a fetch of a wake is rate limited
- **THEN** `fetch_error` shows it until a Timer or WakeOnly recovery fetch works

### Requirement: Fetch error written by the worker
The poll worker SHALL write `fetch_error` after every fetch, and only a change
publishes `repository_updated`.

#### Scenario: The same error again
- **WHEN** a fetch fails with the same error
- **THEN** it is not written again, and no event is published

### Requirement: Webhook fields in repo inspect
`repo inspect` SHALL print the same fields, and missing values appear as `-`.

#### Scenario: A forge block
- **WHEN** `repo inspect` reads a repository with a forge
- **THEN** it prints the webhook block with the login

### Requirement: Webhook pill of the repositories table
The repositories table's Forge column SHALL show one webhook pill per enabled
integration, under `owner/name`.

#### Scenario: Two integrations
- **WHEN** a repository has enabled integrations
- **THEN** each has one pill under `owner/name`

### Requirement: Icon and name of the webhook pill
The pill's icon SHALL be a check while green, a triangle while amber and a cross
while red. Its accessible name and the first line of its tooltip give the mode and
whether it works, such as `Webhook: smee, working`.

#### Scenario: A working pill
- **WHEN** the pill is green
- **THEN** it has a check, and its name says that it works

### Requirement: Pill while the tunnel cannot be read
While the tunnel cannot be read, the pill SHALL read `Unknown`.

#### Scenario: An unreadable tunnel
- **WHEN** the tunnel cannot be read
- **THEN** the pill reads `Unknown`

### Requirement: Pill with the tunnel on
With the tunnel switched on the pill SHALL read `smee`: green while the hook is
`live` and the last fetch worked, red otherwise, with the tunnel, hook and fetch
errors in its tooltip, or the hook URL while green.

#### Scenario: A live hook
- **WHEN** the hook is `live` and the last fetch worked
- **THEN** the pill shows green `smee` with the URL

#### Scenario: A hook that is not live
- **WHEN** the hook is not live
- **THEN** the pill shows red `smee` with the error

### Requirement: Pill with the tunnel off
With the tunnel switched off the pill SHALL read `polling`: green while the last
fetch worked, with how to turn the tunnel on in Settings in its tooltip, and red
with the fetch error otherwise.

#### Scenario: Tunnel off and fetch works
- **WHEN** the tunnel is off and the last fetch worked
- **THEN** the pill is green, and its tooltip says how to turn the tunnel on

#### Scenario: Tunnel off and fetch fails
- **WHEN** the tunnel is off and the last fetch failed
- **THEN** the pill is red with the fetch error

### Requirement: Disabled integration in the table
A disabled integration SHALL show `-` in place of the pill.

#### Scenario: A disabled integration
- **WHEN** an integration is disabled
- **THEN** the column shows `-`

### Requirement: Pill with the webhook off
A repository whose webhook is off (see "Switch and interval fields") SHALL read `polling`
whatever the tunnel does: green while the last fetch worked, with a tooltip that
says the webhook is off for this repository and gives its interval.

#### Scenario: A webhook off
- **WHEN** the webhook of a repository is off and its fetch works
- **THEN** the pill shows green `polling`, and its tooltip says so with the
  interval

### Requirement: Pill of a rights refusal
A rights refusal with the switch on SHALL read `polling` whatever the tunnel does:
amber while the last fetch worked, red otherwise.

#### Scenario: A refused hook
- **WHEN** the forge refused the hook for rights and the fetch works
- **THEN** the pill shows amber `polling`

### Requirement: Tooltip of a rights refusal
The tooltip of a rights refusal SHALL say a webhook needs admin rights on the
repository and the `admin:repo_hook` scope on the gh token, give
`gh auth refresh -h <host> -s admin:repo_hook`, and say to turn off the webhook for
this repository to stop the retries.

#### Scenario: The tooltip
- **WHEN** the user reads the tooltip of a rights refusal
- **THEN** it has both causes, the refresh command and the switch

### Requirement: Switch and interval in the repository form
The repository form SHALL show the switch and the interval for an enabled
integration only.

#### Scenario: An enabled integration
- **WHEN** the form edits an enabled integration
- **THEN** it shows both, sends what changed, and refuses an interval outside 1 to
  60

#### Scenario: A disabled integration
- **WHEN** the form edits a disabled integration
- **THEN** it shows no webhook fields

### Requirement: Fetch mode of each hook state
The hook state SHALL set the fetch mode of an enabled repository as this table
says:

```
State    Enabled repository fetch mode
live     WakeOnly: activation fetch, then explicit wakes
polling  Timer: immediate fetch and fallback timer
failed   Timer: immediate fetch and fallback timer
```

#### Scenario: Live and polling
- **WHEN** a hook is `live`
- **THEN** the mode is `WakeOnly`, and `Timer` for `polling` and `failed`

### Requirement: No worker for a disabled integration
A disabled integration SHALL have no worker, regardless of its retained hook
status.

#### Scenario: A disabled integration with a hook
- **WHEN** an integration is disabled
- **THEN** it has no worker

### Requirement: Switch and interval fields
The forge integration record SHALL also hold `webhook_enabled` (0 or 1, default 1,
so an existing row keeps its hook) and `poll_interval_minutes` (whole minutes from
1 to 60, NULL for the default of 5). `ForgeDto` carries both.

#### Scenario: An existing row
- **WHEN** an existing row is read after the upgrade
- **THEN** its webhook is on with no interval, and the column refuses an interval
  outside 1 to 60

### Requirement: Update of the switch and interval
`ForgeUpdate` SHALL carry `webhook` and `poll_interval_minutes`; an absent field
is unchanged, and a null interval clears it.

#### Scenario: A null interval
- **WHEN** an update has a null interval
- **THEN** the interval is cleared, and the default applies

### Requirement: Bounds of the interval
An interval outside 1 to 60 SHALL be refused with 400 `invalid_request`, and
nothing is written.

#### Scenario: An interval of 0 or 61
- **WHEN** an update sets an interval outside 1 to 60
- **THEN** the answer is 400 `invalid_request`, and nothing changes

### Requirement: New forge identity keeps no switch or interval
A forge change of identity SHALL keep neither value.

#### Scenario: A changed identity
- **WHEN** the forge identity changes
- **THEN** both values are the defaults

### Requirement: Webhook switch off
With the switch off, an enabled integration SHALL want no hook, whatever the public
URL.

#### Scenario: A switch off
- **WHEN** the webhook is switched off
- **THEN** the hook is deleted, the integration stays enabled, and it polls with
  no error

#### Scenario: A new repository with the switch off
- **WHEN** a repository is created with the switch off
- **THEN** no hook is created

### Requirement: Hook removed by the switch
With the switch off, reconciliation SHALL delete a hook it registered (a missing
hook counts as deleted), clear the hook ID and URL, and enter `polling` with no
`webhook_error`. The worker uses `Timer`.

#### Scenario: A registered hook
- **WHEN** the switch goes off with a registered hook
- **THEN** the hook is deleted and its ID and URL are cleared

### Requirement: Failed deletion by the switch
A failed deletion with the switch off SHALL enter `failed` with the error, as in
"Failed hook state".

#### Scenario: A deletion that fails
- **WHEN** the deletion fails
- **THEN** the state is `failed` with the error

### Requirement: Switch on again
With the switch on again, reconciliation SHALL register the hook as for a new
enable (see "Hook of an integration" and "Live hook").

#### Scenario: A switch on
- **WHEN** the switch goes on again
- **THEN** a hook is registered again

### Requirement: Timer wait of a repository
The `Timer` wait of a repository SHALL be its `poll_interval_minutes`, else 5
minutes. It applies while the integration is `polling` or `failed`; a `live` hook
has no timer.

#### Scenario: A stored interval
- **WHEN** an interval is stored
- **THEN** the running timer moves to it, and a reset restores the default

### Requirement: Backoff and pause from the wait
The failure backoff SHALL double from the `Timer` wait of the repository, and a
rate-limit pause is never shorter than it.

#### Scenario: A failure with a long interval
- **WHEN** a fetch fails on a repository with an interval
- **THEN** the backoff starts at that interval

#### Scenario: A reset time that has passed
- **WHEN** the reset time of a rate limit has passed
- **THEN** the pause waits for the poll interval

### Requirement: Live write of the switch and interval
A write of the switch or the interval SHALL reach the running worker with the
repository update event, so it needs no restart. A new interval restarts the wait
in progress.

#### Scenario: A new interval during a wait
- **WHEN** the interval changes during a wait
- **THEN** the wait starts again with no restart of the daemon

### Requirement: Webhook flags of the repo commands
`ariadne repo add` and `repo update` SHALL take `--webhook on|off`,
`--poll-interval MINUTES` (1 to 60) and `--reset-poll-interval`.

#### Scenario: A CLI update
- **WHEN** `repo update` sets the switch and the interval, or resets the interval
- **THEN** the daemon gets those values, and an interval outside 1 to 60 is
  refused

### Requirement: Switch and interval in repo inspect
`repo inspect` SHALL print `webhook` (`on` or `off`) and `poll interval`.

#### Scenario: An inspected repository
- **WHEN** `repo inspect` reads a repository
- **THEN** it prints both

### Requirement: Settings row of the tunnel
The one forge settings row SHALL hold `tunnel_enabled` (0 or 1, default 0) and
`tunnel_channel` (NULL until first use).

#### Scenario: A fresh database
- **WHEN** a database is fresh
- **THEN** the tunnel is off with no channel

### Requirement: Tunnel off on a fresh installation
The first migration's seed SHALL write the row with the tunnel off, and that seed
runs exactly once, ever, so every fresh installation starts polling, by default.

#### Scenario: A reopened database
- **WHEN** a database with either choice is opened again
- **THEN** the choice stays, since the seed does not run again

#### Scenario: A killed first run
- **WHEN** a database has an empty migrations table from a run killed before the
  first migration committed
- **THEN** that migration runs, tunnel-off seed included

#### Scenario: A fresh installation
- **WHEN** a fresh installation polls by default
- **THEN** its enabled repositories are fetched by timer

### Requirement: Writers of the tunnel switch
`PUT /v1/forge/tunnel` SHALL be the only other place that writes the
`tunnel_enabled` column.

#### Scenario: A switch write
- **WHEN** the switch is written
- **THEN** it is by this route

### Requirement: Upgrade of the tunnel subdomain
The upgrade SHALL rename `tunnel_subdomain` to `tunnel_channel` and clear it: a
guessable localtunnel subdomain must not become a public channel.

#### Scenario: An old subdomain
- **WHEN** a database with a subdomain is upgraded
- **THEN** `tunnel_channel` is empty

### Requirement: Tunnel keys of the config
`config.toml` SHALL add `tunnel_host` (default `https://smee.io`) and
`tunnel_channel`. The configured channel wins over the stored one.

#### Scenario: Read of the keys
- **WHEN** the config sets the tunnel keys, or none
- **THEN** they are read with their defaults

### Requirement: Old subdomain key of the config
`tunnel_subdomain` SHALL still be accepted in `config.toml`, so an old
configuration loads, and nothing reads it.

#### Scenario: An old config
- **WHEN** `config.toml` has `tunnel_subdomain`
- **THEN** it loads, and nothing reads the value

### Requirement: When the tunnel runs
The tunnel SHALL run when `tunnel_enabled` holds, at least one integration is
enabled, and `webhook_public_url` is unset.

#### Scenario: No enabled integration
- **WHEN** no integration is enabled
- **THEN** no tunnel opens

### Requirement: Public URL without a tunnel
A set `webhook_public_url` SHALL open no tunnel, whatever the switch, and the
tunnel never touches that URL.

#### Scenario: A configured public URL
- **WHEN** `webhook_public_url` is set
- **THEN** no tunnel opens

### Requirement: Listener on a smee.io channel
The daemon SHALL listen on a smee.io channel itself, with an HTTP client and the
SSE parser of the client, without Node or `smee`. It reads the bound listener
address from the listener.

#### Scenario: A tunnel to the listener
- **WHEN** the tunnel opens with one enabled integration and no public URL
- **THEN** it forwards to the random port of the listener, and the hook is created
  with the channel URL and its query route

### Requirement: Channel of the tunnel
The tunnel SHALL listen on the configured channel, else the stored one.

#### Scenario: A configured channel
- **WHEN** a channel is configured
- **THEN** it is listened on

#### Scenario: A stored channel after a restart
- **WHEN** the daemon restarts
- **THEN** the stored channel is listened on again

### Requirement: New random channel
Else it SHALL pick 22 random letters and digits and store them before the request,
so the URL survives a restart.

#### Scenario: A first tunnel
- **WHEN** no channel is configured or stored
- **THEN** a random one is stored before the request

### Requirement: Secrecy of a channel
A channel is public to anyone who knows it, so the name SHALL be its only secret.

#### Scenario: Another reader
- **WHEN** someone knows the channel name
- **THEN** they can read its deliveries

### Requirement: Events of the channel stream
The channel SHALL stream each delivery as one event: the forge's headers,
lowercased, beside `body` and `query`.

#### Scenario: A delivery through the channel
- **WHEN** the forge posts to the channel
- **THEN** the stream has one event with the headers, `body` and `query`

### Requirement: Post to the bound listener
The tunnel SHALL post each delivery on to the bound listener address and nowhere
else, at the `query.route` the hook URL named.

#### Scenario: A delivery with a route
- **WHEN** an event has a `query.route`
- **THEN** it is posted to that route of the listener, and causes one fetch

### Requirement: No proxy on the loopback post
That post SHALL never go through a proxy: `HTTP_PROXY` and its kin carry the
channel's stream, not the loopback post.

#### Scenario: A dead proxy in the environment
- **WHEN** `HTTP_PROXY` names a dead proxy and the channel host is in `NO_PROXY`
- **THEN** a delivery still reaches the listener

### Requirement: Route outside the webhooks
A route that does not start with `/webhooks/` SHALL be dropped with a warning.

#### Scenario: Another route
- **WHEN** an event names a route outside `/webhooks/`
- **THEN** it is dropped with a warning

### Requirement: Headers passed on
The tunnel SHALL pass on `Content-Type`, `X-Github-Event`, `X-Github-Delivery` and
`X-Hub-Signature-256`.

#### Scenario: The headers of a delivery
- **WHEN** a delivery is posted to the listener
- **THEN** it has those headers

### Requirement: Body passed unparsed
The body SHALL be the event's `body` text as smee.io wrote it, unparsed.

#### Scenario: A compact body with non-ASCII text
- **WHEN** a signed compact delivery with non-ASCII text goes through the tunnel
- **THEN** it reaches the listener and triggers one fetch

### Requirement: Signature through smee.io
smee.io parsed the forge's body and wrote it back compact, so the signature SHALL
hold only where that reproduces the forge's bytes.

```
GitHub sends compact JSON, so it does. A body that comes back different fails the
check of "GitHub signature check", and that delivery is lost.
```

#### Scenario: A spaced body
- **WHEN** a spaced body comes back compact from smee.io
- **THEN** the signature fails, and no delivery and no fetch are recorded

### Requirement: Refusal of a lost delivery logged
The tunnel SHALL log the listener's refusal of a lost delivery.

#### Scenario: A refused post
- **WHEN** the listener refuses a posted delivery
- **THEN** the tunnel logs the refusal

### Requirement: One connection attempt
One connection attempt SHALL open the channel's event stream at
`<tunnel_host>/<channel>` and wait for its `ready` event.

#### Scenario: A ready channel
- **WHEN** the stream sends `ready`
- **THEN** the attempt succeeds

### Requirement: Time limit of a connection
The connection attempt SHALL be bounded, by 15 s by default.

#### Scenario: A server that does not answer
- **WHEN** no `ready` event comes in that time
- **THEN** the attempt fails

### Requirement: Tunnel up
A success SHALL write the channel URL into the public URL handle, with the query
route of "Hook URL through the tunnel", and the tunnel is `up`.

#### Scenario: A successful attempt
- **WHEN** an attempt succeeds
- **THEN** the tunnel is `up` with the channel URL

### Requirement: Hooks of an up tunnel
The hook reconcile (see "Hook of an integration" and "Live hook") SHALL then
create or update each hook, enter `live` and `WakeOnly`, and fetch once.

#### Scenario: Hooks after an up tunnel
- **WHEN** the tunnel goes up
- **THEN** each hook is `live`, and one fetch runs

### Requirement: Tunnel down
The tunnel SHALL be `down` when an attempt fails, when the stream ends or fails, or
when an `up` stream carries no event, not even smee.io's `ping`, for 90 s by
default.

#### Scenario: A silent server
- **WHEN** an up stream stops its pings for that time
- **THEN** the tunnel is `down`

### Requirement: Withdrawal by a down tunnel
Down SHALL withdraw the URL with the reason "tunnel down since <time>".

#### Scenario: A down tunnel
- **WHEN** the tunnel goes down
- **THEN** the URL is withdrawn with that reason

### Requirement: Hooks of a down tunnel
The hook reconcile SHALL then set each integration to `polling` with that
`webhook_error`, restore `Timer`, and fetch once.

#### Scenario: A server that goes away
- **WHEN** the server closes
- **THEN** each integration is `polling` with the error on the `Timer`

#### Scenario: Edits during an outage
- **WHEN** another repository is edited during the outage
- **THEN** it does not hold off the flip

### Requirement: Time of a down tunnel
The time of the reason SHALL be the moment the tunnel went down, and it stays the
same across retries.

#### Scenario: Retries
- **WHEN** the tunnel retries while down
- **THEN** the time in the reason does not move

### Requirement: One silence clock
One silence clock SHALL run for the whole time the tunnel is up: an unrelated
repository event does not restart it.

#### Scenario: A repository event
- **WHEN** an unrelated repository event comes
- **THEN** the silence clock keeps running

### Requirement: Reconnect with backoff
A down tunnel SHALL reconnect with a capped backoff, forever. The first wait is
1 s by default, and each failed attempt doubles it, up to 60 s. A good attempt
resets the wait.

#### Scenario: Failed attempts
- **WHEN** attempts fail one after the other
- **THEN** the wait doubles up to 60 s

### Requirement: Tunnel back up
Back up, the URL SHALL return; the reconcile updates a changed hook URL, enters
`live` and `WakeOnly`, and fetches once to catch the deliveries lost while down.

#### Scenario: A server that returns
- **WHEN** the server answers again
- **THEN** the integration is `live` and `WakeOnly` with one catch-up fetch and no
  fetch after it

#### Scenario: A fetch that runs when the hook goes live
- **WHEN** a fetch runs as the hook goes live
- **THEN** the catch-up wake coalesces into one more fetch (`pull-requests`)

### Requirement: Switch route of the tunnel
`PUT /v1/forge/tunnel { enabled }` SHALL write the switch and answer the
`ForgeTunnelDto`.

#### Scenario: A switch write
- **WHEN** the switch is written
- **THEN** the answer is the `ForgeTunnelDto`

### Requirement: Switch off
Off SHALL close the tunnel and withdraw the URL with the reason "tunnel off". Each
integration then reads `polling` with that error and runs on `Timer`.

#### Scenario: A switch off
- **WHEN** the switch goes off
- **THEN** the integrations are `polling` with "tunnel off" on the `Timer`

### Requirement: Switch makes no forge change
The hooks SHALL stay registered with the old URL, so a switch creates or deletes
nothing on the forge.

#### Scenario: Off and on
- **WHEN** the switch goes off
- **THEN** no hook call is made

### Requirement: Switch on
On SHALL open the tunnel, and the reconcile updates each hook's URL.

#### Scenario: A switch on
- **WHEN** the switch goes on
- **THEN** each hook returns to `live` and `WakeOnly`

### Requirement: Switch off during a connection
A switch off SHALL cancel a pending connection attempt.

#### Scenario: A held registration
- **WHEN** the switch goes off during a held registration
- **THEN** it is cancelled, and no URL or hook follows its release

### Requirement: Late success after a switch off
An attempt that succeeds after the switch went off SHALL publish no URL, so no
hook moves.

#### Scenario: A late success
- **WHEN** an attempt succeeds after the switch went off
- **THEN** no URL is published

### Requirement: Switch survives a restart
The switch SHALL survive a restart.

#### Scenario: A restart
- **WHEN** the daemon restarts
- **THEN** the switch keeps its value

### Requirement: Read of the tunnel
`GET /v1/forge/tunnel` SHALL answer `{ enabled, state, url, listen, since, error
}`. `state` is `up`, `down` or `off`, and `listen` is the bound listener address.

#### Scenario: A read
- **WHEN** the tunnel is read
- **THEN** the answer has those fields

### Requirement: Off state of the tunnel
`off` SHALL cover the switch off, a set `webhook_public_url`, and no enabled
integration.

#### Scenario: No tunnel
- **WHEN** a public URL is set or no integration is enabled
- **THEN** the state is `off`

### Requirement: Event of the forge settings
Each switch write and each state change SHALL publish `forge_settings_updated`
with the same DTO (`http-api-event-stream-and-usage`).

#### Scenario: A switch off
- **WHEN** the switch goes off
- **THEN** `forge_settings_updated` is published

#### Scenario: The cached tunnel
- **WHEN** the desktop receives `forge_settings_updated`
- **THEN** it replaces the cached tunnel whole

### Requirement: Tunnel print command
`ariadne forge tunnel` SHALL print the tunnel.

#### Scenario: The command
- **WHEN** `ariadne forge tunnel` runs
- **THEN** it prints the state, the URL and the bound address

### Requirement: Tunnel switch commands
`ariadne forge tunnel on` and `off` SHALL set the switch.

#### Scenario: On and off
- **WHEN** `ariadne forge tunnel on` or `off` runs
- **THEN** the switch is set

### Requirement: Tunnel line of repo inspect
`repo inspect` SHALL print a `tunnel` line under the webhook block.

#### Scenario: An inspected repository
- **WHEN** `repo inspect` reads a repository with a forge
- **THEN** it has the `tunnel` line

### Requirement: Tunnel in the settings dialog
The desktop settings dialog SHALL show the switch, a description of what the tunnel
does, and its state: up with the URL, down with the error, or off.

#### Scenario: The dialog
- **WHEN** the settings dialog is open
- **THEN** it says what the tunnel is for and shows its state

#### Scenario: A tunnel that is down
- **WHEN** a switched-on tunnel is down
- **THEN** the dialog says why

### Requirement: Switch written when flipped
The tunnel switch of the dialog SHALL be written when flipped, not on the daemon
URL field's Save.

#### Scenario: A flip
- **WHEN** the user flips the switch
- **THEN** it turns the tunnel off and on at once

### Requirement: Tunnel switch pushed to hosts
A daemon that holds hosts SHALL push its tunnel switch to each ready host
(`hosts`, "Tunnel switch push").

#### Scenario: A switch with a ready host
- **WHEN** the local switch changes
- **THEN** it reaches the host, and no channel goes with it

### Requirement: Host channel of its own
The host's switch SHALL be written as "Switch route of the tunnel" states, and the
host opens or closes its own channel and registers its own hooks.

#### Scenario: A host with the tunnel on
- **WHEN** a host has the tunnel on
- **THEN** it opens its own channel and registers its own hook

### Requirement: Values that stay with the daemon
`tunnel_channel`, `tunnel_host`, `webhook_public_url`, `webhook_listen` and every
hook secret SHALL stay with the daemon that holds them.

#### Scenario: A push to a host
- **WHEN** the switch is pushed to a host
- **THEN** none of these values goes with it

### Requirement: Shutdown of the tunnel and listener
The shutdown signal SHALL close the tunnel and the webhook listener at once. The
HTTP drain comes after.

#### Scenario: SIGTERM
- **WHEN** the daemon gets SIGTERM
- **THEN** the tunnel and the listener close

### Requirement: Event streams at shutdown
Open event streams SHALL end with the shutdown, so they do not hold it
(`install-service-and-release`, "Event streams on shutdown").

#### Scenario: An open event stream
- **WHEN** the daemon shuts down with an open event stream
- **THEN** the stream ends

### Requirement: Modes of each tunnel state
The tunnel state SHALL set the hook state and fetch mode of each enabled
integration as this table says:

```
Tunnel state       Hook state of each enabled integration   Fetch mode
up                 live once the reconcile succeeds         WakeOnly
down               polling, "tunnel down since <time>"      Timer
off by the switch  polling, error "tunnel off"              Timer
```

#### Scenario: Each state
- **WHEN** the tunnel is in one of these states
- **THEN** each enabled integration has the hook state and mode of that row
