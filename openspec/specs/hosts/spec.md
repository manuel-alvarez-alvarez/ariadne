# Hosts Specification

## Purpose

In scope:

- database host connections and their validation
- the `GET /v1/hosts` route
- the `POST /v1/hosts/{name}/reconnect` route
- the `POST /v1/hosts/{name}/sync` route
- `HostDto`
- the `host_updated` event
- `ssh_bin`
- the SSH forward that the daemon keeps for each `ssh://` host
- the push of the local catalogs and settings to each host
- the query routes under `/v1/hosts/{host}`
- the placement of a task that names no host
- the move of a task with no running agent to another host
- the subtasks of a task on another host, and the branch of the parent that they
  start from
- the approval of a task that runs on another host
- a host of the release before: what the daemon sends it and says about it

Out of scope:

- a Rust SSH library
- a move of a task whose agent runs
- the agent conversation of a moved task
- a reverse forward from the far daemon
- a reconnect of every host in one request
- any write from a host back to this daemon
- the CLI selection, which follows "Host selection", "Endpoint of local", "Kind
  of each command path", "List on all hosts", "Local-only command with a host",
  "Host-owned writes on a named host", "Query on a host" and "Host list columns"
  in `command-line-interface`
- the transports and the event stream, which belong to
  `http-api-event-stream-and-usage`
- the reading of the hosts by the desktop app, with the host picker, the Hosts
  screen and one stream for each host: it belongs to "Hosts that the app
  reads", "Hosts screen", "Typed client of a host", "Host at the start of each
  query key", "Host picker in the settings", "Host param of a panel link", "One
  list query for each selected host", "Tasks board of the selected hosts",
  "Hosts that the attention surfaces read" and "Host of the task panel
  requests" in `desktop-app`

## Requirements

### Requirement: Stored host fields
The settings daemon database SHALL store the `name`, `endpoint`, optional
`remote`, `color` and `icon` of each named host.

#### Scenario: A stored host
- **WHEN** the user adds a host with a colour and an icon
- **THEN** its row is still there after the daemon opens its database again

### Requirement: Stored colour and icon of local
The settings daemon database SHALL store the colour and icon for `local` too.

#### Scenario: A colour for local
- **WHEN** the user sets a colour on `local` and the daemon opens its database
  again
- **THEN** `local` keeps the colour

### Requirement: Additive host migration
The database migration for the hosts SHALL be additive.

#### Scenario: An older database
- **GIVEN** a database with data from before the migration
- **WHEN** the daemon opens it
- **THEN** the migration only adds to the database

### Requirement: Data through the host migration
The database migration for the hosts SHALL preserve existing data.

#### Scenario: An older database
- **GIVEN** a database with data from before the migration
- **WHEN** the daemon opens it
- **THEN** the existing data is still there

### Requirement: Start of stored hosts
Stored hosts SHALL start when the daemon starts.

#### Scenario: A restart with a stored host
- **GIVEN** a database with a stored host
- **WHEN** the daemon starts
- **THEN** the host starts

### Requirement: Hosts table at startup
Startup SHALL refuse any `[hosts]` table.

#### Scenario: A bad host in the config file
- **WHEN** the daemon starts with a `[hosts.box]` table in `config.toml`
- **THEN** the start is refused

#### Scenario: An empty hosts table
- **WHEN** the daemon starts with an empty `[hosts]` table
- **THEN** the start is refused

### Requirement: Hosts table in a configuration check
`ariadned --check-config` SHALL refuse any `[hosts]` table with the same error
as the startup.

#### Scenario: A check of a config with hosts
- **WHEN** the user runs `ariadned --check-config` with a `[hosts]` table
- **THEN** the check refuses it with the error of the startup

#### Scenario: A check of an empty table
- **WHEN** the user runs `ariadned --check-config` with an empty `[hosts]` table
- **THEN** the check gives the same error as the startup

### Requirement: Error for a hosts table
The error for a `[hosts]` table SHALL tell users to add each host again on the
Hosts screen or with `ariadne host add`.

#### Scenario: The text of the refusal
- **WHEN** the daemon refuses a `[hosts]` table
- **THEN** the error names the Hosts screen and `ariadne host add`

### Requirement: No import of configuration hosts
The daemon SHALL NOT import configuration hosts.

#### Scenario: A config file with hosts
- **WHEN** the daemon reads a `config.toml` with a `[hosts]` table
- **THEN** it stores no host from that table

### Requirement: Place of ssh_bin
`ssh_bin` SHALL remain in `config.toml`.

#### Scenario: A named ssh program
- **WHEN** `config.toml` sets `ssh_bin`
- **THEN** the daemon takes that value

### Requirement: Forms of an endpoint
`endpoint` SHALL accept `ssh://[user@]host[:port]`, `http://host:port`, or an
absolute socket path.

#### Scenario: An SSH endpoint
- **WHEN** the user adds a host with the endpoint `ssh://me@box:2222`
- **THEN** the host is accepted

#### Scenario: A relative socket path
- **WHEN** the user adds a host with the endpoint `relative.sock`
- **THEN** the host is refused

#### Scenario: Good hosts
- **WHEN** the user adds hosts with an SSH, an HTTP and a socket endpoint
- **THEN** each one is accepted

### Requirement: Forms of a remote
`remote` SHALL accept an absolute socket path or a loopback `host:port`, only
with an SSH endpoint.

#### Scenario: A remote on an HTTP endpoint
- **WHEN** a host has an `http://` endpoint and a `remote`
- **THEN** the host is refused

#### Scenario: A remote that is not loopback
- **WHEN** an SSH host has the remote `10.0.0.1:7676`
- **THEN** the host is refused

### Requirement: Lowercase schemes
Schemes MUST be lowercase.

#### Scenario: An uppercase scheme
- **WHEN** the user adds a host with the endpoint `HTTP://box:1`
- **THEN** the host is refused

### Requirement: Field names in validation errors
API validation errors SHALL name the invalid field.

#### Scenario: A bad endpoint
- **WHEN** a request has an invalid `endpoint`
- **THEN** the error names the field `endpoint`

### Requirement: Characters of a host name
A host name SHALL be a non-empty name of only letters, digits, `-`, and `_`.

#### Scenario: A name with a space
- **WHEN** a client adds a host with the name `a b`
- **THEN** the add is refused

#### Scenario: An empty name
- **WHEN** a client adds a host with an empty name
- **THEN** the add is refused

### Requirement: Reserved host names
The names `local` and `all` SHALL be reserved.

#### Scenario: A host with the name all
- **WHEN** the user adds a host with the name `all`
- **THEN** the host is refused

### Requirement: No rename of a host
A host SHALL NOT be renamed.

#### Scenario: A change of a host
- **WHEN** the user changes a host with `PATCH /v1/hosts/{name}`
- **THEN** the host keeps its name

### Requirement: Host list route
`GET /v1/hosts` SHALL return `HostDto[]`.

#### Scenario: A daemon with no stored host
- **WHEN** a client reads `GET /v1/hosts`
- **THEN** the answer lists only `local`

### Requirement: Order of the host list
The first row of the host list SHALL be `local`.

#### Scenario: Stored hosts
- **GIVEN** the hosts `zeta` and then `alpha` were added
- **WHEN** a client reads `GET /v1/hosts`
- **THEN** the first row is `local`

### Requirement: Order of the other hosts
The rows of the host list after `local` SHALL follow in database insertion
order.

#### Scenario: Stored hosts
- **GIVEN** the hosts `zeta` and then `alpha` were added
- **WHEN** a client reads `GET /v1/hosts`
- **THEN** the other rows are `zeta`, then `alpha`

### Requirement: Position after a reconnect
A reconnect of a host SHALL preserve its position in the list, before and after
a restart.

#### Scenario: A reconnect of the first host
- **GIVEN** two stored hosts
- **WHEN** the user reconnects the first one and restarts the daemon
- **THEN** the hosts are in database insertion order

### Requirement: Fields of HostDto
`HostDto` SHALL have `name`; `kind` (`local`, `direct`, `ssh`); `endpoint`;
`status` (`ready`, `connecting`, `down`); `error`; `remote`; `sync` (see "Fields
of the sync state"); nullable `color` and `icon` (see "Colour of a host", "Icon
of a host"); and `stats`, `pressure`, `held` and `held_reason` (see "Fields of
HostStatsDto", "Levels of HostPressureDto", "Load of a host in HostDto").

#### Scenario: A row of the host list
- **WHEN** a client reads `GET /v1/hosts`
- **THEN** each row has these fields

### Requirement: Endpoint in HostDto
`HostDto.endpoint` SHALL be the address a client on this machine uses: for
`local` the `tcp_listen` URL when set, else the socket path; for `direct` the
configured value; for `ssh` null until a forward is up.

#### Scenario: Local with a TCP listener
- **GIVEN** `tcp_listen` is set
- **WHEN** a client reads the row of `local`
- **THEN** `endpoint` is the `tcp_listen` URL

#### Scenario: An HTTP host on the default port
- **GIVEN** a `direct` host with the endpoint `http://example.com:80`
- **WHEN** a client reads the hosts
- **THEN** `endpoint` is `http://example.com:80`

### Requirement: SSH host before its forward
An `ssh` host SHALL be `down`, with a null `endpoint` and the error `ssh forward
not started`, until its forward starts.

#### Scenario: A forward not started
- **WHEN** a client reads an `ssh` host before its forward starts
- **THEN** its status is `down`, its `endpoint` null and its error `ssh forward
  not started`

### Requirement: Direct host before its first check
A `direct` host SHALL start `connecting` and stay `connecting` until its first
health check (see "Health check of a ready host").

#### Scenario: A new direct host
- **WHEN** the daemon starts a `direct` host
- **THEN** its status is `connecting` until a health check decides it

### Requirement: Event for an added or changed host
`host_updated` SHALL carry the full `HostDto` after each add or change.

#### Scenario: A new host
- **WHEN** the user adds a host
- **THEN** `host_updated` carries its full `HostDto`

### Requirement: Event for a runtime change
Runtime changes of status, endpoint, error, sync, stats, pressure, or hold SHALL
also publish `host_updated`.

#### Scenario: A sync change
- **WHEN** the sync of a host changes
- **THEN** one `host_updated` is published for the change

### Requirement: Event for a removed host
A removal of a host SHALL publish `host_deleted` with the full removed
`HostDto`.

#### Scenario: A removal in the CLI event display
- **WHEN** the user removes a host
- **THEN** the `host_deleted` frame names the removed host

### Requirement: Hosts in OpenAPI
OpenAPI SHALL carry the host routes, the host DTOs, the colour enum, and both
host events.

#### Scenario: The OpenAPI document
- **WHEN** a client reads the OpenAPI document
- **THEN** it carries the route, the DTO and the events

### Requirement: ssh_bin in the daemon help
`ariadned --help` SHALL list `ssh_bin`.

#### Scenario: The help text
- **WHEN** the user runs `ariadned --help`
- **THEN** the text lists `ssh_bin`

### Requirement: No hosts table in the daemon help
`ariadned --help` SHALL NOT list the retired hosts table.

#### Scenario: The help text with no hosts table
- **WHEN** the user runs `ariadned --help`
- **THEN** the text does not list the hosts table

### Requirement: Program of ssh_bin
`ssh_bin` SHALL name the `ssh` program. The default is `ssh` on the daemon's
PATH.

#### Scenario: No ssh_bin
- **WHEN** `config.toml` sets no `ssh_bin`
- **THEN** the daemon runs `ssh` from its PATH

### Requirement: ssh_bin in the configuration check
`ariadned --check-config` SHALL print `ssh_bin = <value>`.

#### Scenario: A check of the configuration
- **WHEN** the user runs `ariadned --check-config`
- **THEN** the output has a `ssh_bin = <value>` line

### Requirement: Command of an SSH forward
At startup, for each `ssh` host, the daemon SHALL pick a free loopback port and
run this command:

```
<ssh_bin> -N -L 127.0.0.1:<port>:<remote> -o ServerAliveInterval=15
-o ServerAliveCountMax=3 -o ExitOnForwardFailure=yes -o BatchMode=yes
[-p <port>] [user@]host
```

#### Scenario: An endpoint with a user and a port
- **WHEN** the daemon starts the host `ssh://me@box:2222`
- **THEN** the command names the user `me`, the port 2222 and the remote

#### Scenario: An endpoint with no user and no port
- **WHEN** the daemon starts the host `ssh://box`
- **THEN** the command names the host alone

### Requirement: Target of an SSH forward
A forward with a socket path SHALL go to a unix socket, and a forward with a
`host:port` SHALL go to TCP.

#### Scenario: A socket path
- **WHEN** the remote of a host is a socket path
- **THEN** the forward comes up to the unix socket

#### Scenario: A TCP remote
- **WHEN** the remote of a host is `127.0.0.1:7676`
- **THEN** the forward comes up to TCP

### Requirement: Forward of a host with no remote
A host with no `remote` SHALL forward to `<far $HOME>/.ariadne/ariadne.sock`.

#### Scenario: No remote
- **GIVEN** an `ssh` host with no `remote`
- **WHEN** the daemon starts its forward
- **THEN** the forward goes to the socket in the home of the far user

### Requirement: Far home lookup
Before each forward of a host with no `remote` starts, one call `<ssh_bin> -o
BatchMode=yes [-p <port>] [user@]host 'printf %s "$HOME"'` SHALL get the `$HOME`
of the far user.

#### Scenario: A forward start
- **WHEN** the daemon starts the forward of a host with no `remote`
- **THEN** it first runs one call that gets `$HOME`

### Requirement: Empty stored remote
For a host saved without a `remote`, the stored `remote` SHALL stay empty and
`HostDto.remote` SHALL stay `null`, so the host needs no edit.

#### Scenario: A host after its home lookup
- **GIVEN** a host saved without a `remote`
- **WHEN** its forward is up
- **THEN** `HostDto.remote` is `null`

### Requirement: Failed far home lookup
A far home call that fails, prints an empty or a non-absolute path, or runs past
its limit SHALL make the host `down` with the error `the far home lookup failed:
<reason>`, plus the last stderr line of SSH if any.

#### Scenario: A call that fails
- **WHEN** the home call fails and SSH writes a stderr line
- **THEN** the host is `down` and the error ends with that line

#### Scenario: An empty home
- **WHEN** the home call prints nothing
- **THEN** the host is `down`

#### Scenario: A relative home
- **WHEN** the home call prints a relative path
- **THEN** the host is `down`

#### Scenario: A call past its bound
- **WHEN** the home call runs past its limit
- **THEN** the host is `down`

#### Scenario: A long stderr line
- **WHEN** the call writes a long last stderr line, ended or not, and exits or
  passes its bound
- **THEN** the error keeps the line whole

### Requirement: Restart after a failed home lookup
After a failed far home call, the restart of a forward SHALL follow (see
"Restart of an exited forward").

#### Scenario: A lookup that failed
- **WHEN** the home call of a host fails
- **THEN** the daemon tries again after its backoff

### Requirement: End of the home lookup process
The process of the far home call SHALL end with the call, also on a reconnect
and on an idle restart of the daemon, as the process of a forward does.

#### Scenario: A call past its bound
- **WHEN** the home call runs past its limit
- **THEN** its process ends

#### Scenario: A reconnect during the call
- **WHEN** the user reconnects the host while the call runs
- **THEN** the process of the call ends

#### Scenario: A shutdown during the call
- **WHEN** the daemon shuts down while the call runs
- **THEN** the process of the call ends

### Requirement: No home lookup with a remote
A host with a `remote` SHALL make no far home call.

#### Scenario: A configured remote
- **WHEN** the daemon starts a host that has a `remote`
- **THEN** the forward goes to that remote and no call asks for the home

### Requirement: Connecting status of a forward
The host SHALL be `connecting` while the forward process starts.

#### Scenario: A process that starts
- **WHEN** the daemon starts the forward of a host
- **THEN** the host is `connecting`

### Requirement: Health probe of a new forward
The daemon SHALL probe `GET /v1/health` through the port at each probe interval,
each probe bounded by the probe limit.

#### Scenario: A far daemon that is slow to answer
- **WHEN** the far daemon does not answer yet
- **THEN** the daemon probes again after the probe interval

### Requirement: Ready forward
On the first good answer through a new forward, the host SHALL be `ready`, with
the `endpoint` `http://127.0.0.1:<port>`.

#### Scenario: A first good answer
- **WHEN** a new forward gives its first good answer
- **THEN** the host is `ready` with that endpoint

### Requirement: Kill of an unanswered forward
When no good answer comes in the connect limit, the daemon SHALL kill the
forward process.

#### Scenario: No answer in time
- **WHEN** no good answer comes in the connect limit
- **THEN** the daemon kills the process

### Requirement: Error of an unanswered forward
When no good answer comes in the connect limit, the host SHALL be `down` with
the error `the far daemon does not answer through the forward: <reason>`,
followed by `: <line>` when SSH wrote a last stderr line.

#### Scenario: A far daemon that does not answer
- **WHEN** no good answer comes and SSH wrote a last line
- **THEN** the error names the far daemon and that line

### Requirement: Restart after an unanswered forward
After an unanswered forward, the restart of a forward SHALL follow (see "Restart
of an exited forward").

#### Scenario: A forward that never answered
- **WHEN** the daemon killed a forward that did not answer
- **THEN** it starts the forward again

### Requirement: Cleanup before the next forward
Forward cleanup SHALL wait until every process in its group is gone, including
zombies, before the daemon publishes `down` or starts a replacement. This
includes reconnect requests.

#### Scenario: A reconnect
- **WHEN** the user reconnects a host
- **THEN** the daemon reaps the previous forward before it answers

#### Scenario: A zombie in the group
- **WHEN** a zombie of the group is reaped before the deadline
- **THEN** the host reports only `down`

### Requirement: Deadline of a cleanup attempt
Each cleanup attempt SHALL have a five-second deadline.

#### Scenario: A group that stays
- **WHEN** the group of a forward is still there after five seconds
- **THEN** the cleanup attempt fails

### Requirement: Zombie group on macOS
A zombie-only group can return `EPERM` on macOS; the daemon SHALL continue
polling without an error until the cleanup deadline.

#### Scenario: EPERM from a zombie group
- **WHEN** a zombie-only group returns `EPERM`
- **THEN** the daemon polls on and reports no error before the deadline

### Requirement: Poll of a process group
The daemon SHALL poll for the disappearance of the group every ten milliseconds.

#### Scenario: A group that ends
- **WHEN** the group disappears
- **THEN** the daemon sees it at its next poll

### Requirement: Failed cleanup
A failed cleanup SHALL keep the host `connecting` with an explicit cleanup error
and attempt number.

#### Scenario: A group that survives
- **WHEN** a cleanup attempt fails
- **THEN** the host is `connecting` with the cleanup error and the attempt
  number

### Requirement: Ownership after a failed cleanup
After a failed cleanup, the daemon SHALL retain the old child and group.

#### Scenario: A zombie group that stays
- **WHEN** a cleanup attempt fails
- **THEN** the daemon keeps the ownership of the group until it disappears

### Requirement: Retry of a failed cleanup
After a failed cleanup, the daemon SHALL retry the cleanup.

#### Scenario: A second attempt
- **WHEN** a cleanup attempt fails
- **THEN** the daemon makes another one

### Requirement: No replacement before the group ends
The daemon SHALL block the replacement forward until the old group disappears.

#### Scenario: A group that is still there
- **WHEN** the old group has not disappeared
- **THEN** no new forward starts

### Requirement: Status of an exited forward
When the forward process exits, the host SHALL be `down`, with a null `endpoint`
and, as `error`, the last non-empty stderr line of the process, else its exit
status.

#### Scenario: An exit with a stderr line
- **WHEN** the forward process exits after a stderr line
- **THEN** the host is `down`, `endpoint` is null and `error` is that line

#### Scenario: An exit with no stderr line
- **WHEN** the forward process exits and wrote no stderr line
- **THEN** `error` is its exit status

### Requirement: No guard diagnostics in SSH stderr
Guard and lifetime-watcher diagnostics SHALL NOT enter the SSH stderr pipe.

#### Scenario: A signalled forward
- **WHEN** a signal ends the forward
- **THEN** the error holds the stderr of SSH with no guard diagnostics

### Requirement: Restart of an exited forward
The daemon SHALL start an exited forward again after the forward retry delay,
doubled after each exit up to 60 seconds and reset by a `ready`.

#### Scenario: An exit
- **WHEN** the forward exits
- **THEN** the daemon starts it again after the forward retry delay

#### Scenario: Several exits
- **WHEN** the forward exits again and again
- **THEN** the wait doubles and stops at 60 seconds

### Requirement: Connecting status after a restart
A host whose forward starts again SHALL go back to `connecting`.

#### Scenario: A new try
- **WHEN** the daemon starts an exited forward again
- **THEN** the host is `connecting`

### Requirement: Shutdown of SSH processes
Daemon shutdown SHALL end every ssh child process.

#### Scenario: A shutdown with forwards
- **WHEN** the daemon shuts down
- **THEN** every ssh child ends

### Requirement: Shutdown of health checks
Daemon shutdown SHALL end every health check (see "Health check of a ready
host").

#### Scenario: A shutdown with a direct host
- **WHEN** the daemon shuts down
- **THEN** the checks of the `direct` host end

### Requirement: Traffic of a forward
One forward SHALL carry requests, event streams and answers both ways.

#### Scenario: A stream and a request
- **GIVEN** a `ready` forward
- **WHEN** a client opens an event stream and sends a POST through it
- **THEN** both cross the forward

### Requirement: User SSH configuration
The forward SHALL be the user's own `ssh`: their keys, agent and `~/.ssh/config`
apply.

#### Scenario: A key in the SSH config
- **WHEN** `~/.ssh/config` names a key for the host
- **THEN** the forward uses that configuration

### Requirement: Host selection of the CLI
CLI host selection SHALL follow `command-line-interface`.

#### Scenario: A hosts file of the client
- **GIVEN** a client configuration with the hosts `zeta` and then `alpha`
- **WHEN** the client reads it
- **THEN** the hosts keep the order of the file

#### Scenario: An unknown key of a client host
- **WHEN** a client host has the unknown key `remot`
- **THEN** the client refuses it by name

#### Scenario: A client host with no endpoint
- **WHEN** a client host has no `endpoint`
- **THEN** the client refuses it

### Requirement: Health check of a ready host
The daemon SHALL check `GET /v1/health` of each `ready` host every host check,
`ssh` and `direct` alike, each check bounded by the probe limit.

#### Scenario: A ready host
- **WHEN** a host is `ready`
- **THEN** the daemon checks its health every host check

### Requirement: Good health answer
A good answer of a health check SHALL be a success with `status` `ok`.

#### Scenario: An answer that is not ok
- **WHEN** a check gets an answer with no `status` `ok`
- **THEN** it is not a good answer

### Requirement: Unanswered ready host
A `ready` host with no good answer for the unanswered limit SHALL be `down`, and
`error` SHALL be `<endpoint> has not answered for <unanswered limit>: <reason>`.

#### Scenario: A direct host that stops
- **WHEN** a `ready` `direct` host gives no good answer for the unanswered limit
- **THEN** it is `down` with that error

### Requirement: Kill of an unanswered ssh forward
An `ssh` host that is `down` for no answer SHALL lose its forward: the daemon
kills the process.

#### Scenario: A forward that stops answering
- **WHEN** a `ready` forward stops answering
- **THEN** the daemon kills its process

### Requirement: New forward after an unanswered host
After the daemon kills the forward of an unanswered host, a new forward SHALL
start with its backoff (see "Restart of an exited forward").

#### Scenario: A forward that stops answering
- **WHEN** the daemon killed the forward of an unanswered host
- **THEN** a new forward starts after the backoff

### Requirement: Endpoint of an unanswered direct host
A `direct` host that is `down` for no answer SHALL keep its configured
`endpoint`.

#### Scenario: A direct host that is down
- **WHEN** a `direct` host goes `down`
- **THEN** its `endpoint` is the configured one

### Requirement: Check interval of a connecting direct host
The daemon SHALL check a `connecting` `direct` host at each probe interval.

#### Scenario: A connecting direct host
- **WHEN** a `direct` host is `connecting`
- **THEN** the daemon checks it at each probe interval

### Requirement: First good answer of a direct host
The first good answer of a `direct` host SHALL make it `ready`.

#### Scenario: An answer in time
- **WHEN** a `direct` host answers
- **THEN** it is `ready`

### Requirement: Direct host that does not answer
A `direct` host with no good answer in the connect limit SHALL be `down`, and
`error` SHALL be `<endpoint> does not answer: <reason>`.

#### Scenario: No answer in time
- **WHEN** a `direct` host gives no good answer in the connect limit
- **THEN** it is `down` with that error

### Requirement: Check of a direct host that is down
The daemon SHALL go on to check a `direct` host that is `down`, every host
check.

#### Scenario: A down direct host
- **WHEN** a `direct` host is `down`
- **THEN** the daemon still checks it

### Requirement: Recovery of a direct host
The first good answer of a `down` `direct` host SHALL make it `ready` again.

#### Scenario: A host that comes back
- **GIVEN** a `direct` host that did not answer and is `down`
- **WHEN** it answers
- **THEN** it is `ready`

### Requirement: Check through a socket
A `direct` host with a socket path SHALL be checked through that socket.

#### Scenario: A socket host
- **WHEN** a `direct` host has a socket path as its endpoint
- **THEN** the health check goes through the socket

### Requirement: One event for each change of status
Each change of status SHALL publish one `host_updated`.

#### Scenario: A forward that comes up
- **WHEN** an `ssh` host goes from `connecting` to `ready`
- **THEN** one `host_updated` carries the change

### Requirement: Answer of a reconnect
`POST /v1/hosts/{name}/reconnect` SHALL answer `200` with the `HostDto` of the
host once the host has acted on the reconnect.

#### Scenario: A reconnect of a direct host
- **WHEN** the user reconnects a `direct` host
- **THEN** the answer is `200` with its `HostDto` after the check

### Requirement: Body of a reconnect
`POST /v1/hosts/{name}/reconnect` SHALL take no body.

#### Scenario: A request with no body
- **WHEN** a client sends the request with no body
- **THEN** the daemon accepts it

### Requirement: Reconnect of local
A reconnect of the name `local` SHALL answer `400` in the error envelope.

#### Scenario: Local
- **WHEN** a client reconnects `local`
- **THEN** the answer is `400` in the error envelope

### Requirement: Reconnect of an unknown name
A reconnect of an unknown name SHALL answer `404` in the error envelope.

#### Scenario: An unknown name
- **WHEN** a client reconnects a name that no host has
- **THEN** the answer is `404` in the error envelope

### Requirement: Reconnect of a down ssh host
On a reconnect, a `down` `ssh` host SHALL start a new forward at once.

#### Scenario: A host in its backoff
- **WHEN** the user reconnects a `down` `ssh` host
- **THEN** a new forward starts at once

### Requirement: Backoff after a reconnect
On a reconnect of a `down` `ssh` host, its backoff SHALL go back to the forward
retry delay, so a forward that then exits waits the forward retry delay (see
"Restart of an exited forward").

#### Scenario: An exit after a reconnect
- **GIVEN** a `down` host with a long backoff
- **WHEN** the user reconnects it and the new forward exits
- **THEN** the next wait is the forward retry delay

### Requirement: Kill of a connecting try on reconnect
On a reconnect, a `connecting` `ssh` host SHALL lose its current try: the daemon
kills the process.

#### Scenario: A try in progress
- **WHEN** the user reconnects a `connecting` host
- **THEN** the daemon kills the process of the try

### Requirement: New forward for a connecting host
On a reconnect of a `connecting` `ssh` host, the daemon SHALL start a new
forward at once, with the backoff of a reconnect (see "Backoff after a
reconnect").

#### Scenario: A try in progress
- **WHEN** the user reconnects a `connecting` host
- **THEN** a new forward starts at once

### Requirement: Check on the reconnect of a ready ssh host
On a reconnect, a `ready` `ssh` host SHALL take one health check at once.

#### Scenario: A ready host
- **WHEN** the user reconnects a `ready` `ssh` host
- **THEN** the daemon checks its health once at once

### Requirement: Good check on reconnect
A good answer of the reconnect check of a `ready` `ssh` host SHALL change
nothing: the forward and every open stream through it stay up.

#### Scenario: A healthy forward with a stream
- **GIVEN** a `ready` forward with an open event stream
- **WHEN** the user reconnects the host and the check is good
- **THEN** the stream stays open

### Requirement: Failed check on reconnect
A `ready` `ssh` host whose reconnect check fails SHALL be `down`, with the error
`<endpoint> does not answer: <reason>`.

#### Scenario: A check that fails
- **WHEN** the reconnect check of a `ready` `ssh` host fails
- **THEN** the host is `down` with that error

### Requirement: Kill after a failed reconnect check
When the reconnect check of a `ready` `ssh` host fails, the daemon SHALL kill
the forward process.

#### Scenario: A check that fails
- **WHEN** the reconnect check fails
- **THEN** the daemon kills the process

### Requirement: New forward after a failed reconnect check
When the reconnect check of a `ready` `ssh` host fails, the daemon SHALL start a
new forward at once, with the backoff of a reconnect (see "Backoff after a
reconnect").

#### Scenario: A check that fails
- **WHEN** the reconnect check fails
- **THEN** a new forward starts at once

### Requirement: Check on the reconnect of a direct host
On a reconnect, a `direct` host SHALL take one health check at once.

#### Scenario: A direct host
- **WHEN** the user reconnects a `direct` host
- **THEN** the daemon checks its health once at once

### Requirement: Status after a reconnect of a direct host
A good answer to the check of a reconnected `direct` host SHALL make it `ready`.

#### Scenario: A good answer
- **WHEN** the check of a reconnected `direct` host is good
- **THEN** the host is `ready`

### Requirement: Failed check after a reconnect of a direct host
A failed answer to the check of a reconnected `direct` host SHALL make it `down`
with the error `<endpoint> does not answer: <reason>`.

#### Scenario: A failed answer
- **WHEN** the check fails
- **THEN** the host is `down` with that error

### Requirement: Event for a change by a reconnect
Each change of the host by a reconnect SHALL publish one `host_updated`.

#### Scenario: A reconnect
- **WHEN** a reconnect changes the host
- **THEN** one `host_updated` carries the change

### Requirement: Reconnect route in OpenAPI
The OpenAPI document SHALL carry the reconnect route.

#### Scenario: The document
- **WHEN** a client reads the OpenAPI document
- **THEN** it has the reconnect route

### Requirement: Query routes under a host
Every Prometheus and Loki route of `telemetry-query-apis` SHALL also be served
under `/v1/hosts/{host}/<same path>`, with the same methods and parameters.
`{host}` is a host name or `all`.

#### Scenario: A query on one host
- **WHEN** a client sends a query route under `/v1/hosts/{host}`
- **THEN** the daemon serves it with the same methods and parameters

### Requirement: Forward of a query to a host
A host name SHALL send the request, with its method, query string, form body and
content type, to the endpoint of that host (an `http://` URL or a socket path).

#### Scenario: A named host
- **WHEN** a client sends a query under the name of a `ready` host
- **THEN** that host's own daemon gets the request

### Requirement: Answer of a named host
A query under a host name SHALL return the status, content type and body of that
host.

#### Scenario: A named host
- **WHEN** the host answers
- **THEN** the client gets its status, content type and body

### Requirement: Query on local
`local` SHALL be answered by the own query routes of this daemon.

#### Scenario: Local
- **WHEN** a client queries `/v1/hosts/local/...`
- **THEN** this daemon answers

### Requirement: Query on an unknown host
A query on an unknown host SHALL answer `404` in the error envelope.

#### Scenario: An unknown name
- **WHEN** a client queries a name that no host has
- **THEN** the answer is `404`

### Requirement: Query on a host that is not ready
A query on a host whose status is not `ready` SHALL answer `503` in the error
envelope, and the message SHALL name the status.

#### Scenario: A down host
- **WHEN** a client queries a `down` host
- **THEN** the answer is `503` and the message names the status

### Requirement: Query on an unreachable host
A query on a host that cannot be reached SHALL answer `502`.

#### Scenario: No connection
- **WHEN** the daemon cannot reach the host
- **THEN** the answer is `502`

### Requirement: Path that is no query route
A path under a host that is not a query route SHALL answer `404`.

#### Scenario: Another path
- **WHEN** a client asks a path that is no query route
- **THEN** the answer is `404`

### Requirement: Method that a query route does not take
A method that a query route does not take SHALL answer `405`.

#### Scenario: A wrong method
- **WHEN** a client uses a method that the route does not take
- **THEN** the answer is `405`

### Requirement: Shape of an all answer
`all` SHALL answer `{"status": "success", "data": …}` in the shape of one
daemon.

#### Scenario: A query on all
- **WHEN** a client queries under `all`
- **THEN** the answer has `status` `success` and `data`

### Requirement: One evaluation of PromQL on all
`all` SHALL evaluate a PromQL query once, on `local`.

#### Scenario: One evaluation
- **WHEN** a client sends a PromQL query or range query on `all`
- **THEN** `local` evaluates it once over the series of every host

#### Scenario: A form-posted range query
- **WHEN** a client posts a range query as a form
- **THEN** it is evaluated over every host

### Requirement: Fan-out of other requests on all
`all` SHALL run any request that is not a PromQL query on every ready host at
once and merge the answers.

#### Scenario: A Loki query
- **WHEN** a client queries Loki under `all`
- **THEN** every ready host gets it and the answers are merged

### Requirement: Query check before a host read
`query` and `query_range` on `all` SHALL first check the query and its
parameters on `local`, so a bad one is a `400` before a host is read.

#### Scenario: A bad query
- **WHEN** a client sends a bad query on `all`
- **THEN** the answer is `400` and no host is read

#### Scenario: A step past the end
- **WHEN** the step of a range is longer than the range
- **THEN** the step ends the range

### Requirement: Series load for a query on all
For a query on `all`, `local` SHALL load the series that the selectors name from
itself, and from each ready remote host with `POST /v1/telemetry/series-data`.

#### Scenario: A query over two hosts
- **WHEN** a client sends a query on `all`
- **THEN** `local` reads the series of each ready host

#### Scenario: Samples before the epoch
- **WHEN** the query reads samples before the epoch
- **THEN** `local` reads them, and no later one

### Requirement: Host label on a series
`local` SHALL put a `host` label on each series.

#### Scenario: A series of a host
- **WHEN** `local` loads the series of a host
- **THEN** each series has the label `host`

### Requirement: Attribute that is already named host
An attribute of a series that is already named `host` SHALL become
`exported_host`, with another `exported_` added while that key is taken.

#### Scenario: A series with its own host attribute
- **WHEN** a series has an attribute `host`
- **THEN** the attribute moves to `exported_host` before the evaluation

### Requirement: Evaluation over all hosts
`local` SHALL evaluate the query over the series of all the hosts.

#### Scenario: Two hosts
- **WHEN** two hosts give series of one metric
- **THEN** the query is evaluated over both

#### Scenario: A series with no quarter rows
- **WHEN** a host sends a series with no quarter rows
- **THEN** the series still reads

#### Scenario: Infinite values
- **WHEN** a sample or a rollup of a host is infinite
- **THEN** it reaches the query

#### Scenario: Quarter rows of another host
- **WHEN** a client evaluates `xincrease` on `all` and another host has quarter
  rows
- **THEN** `xincrease` reads those rows

### Requirement: Host label in an aggregation
`host` SHALL then be a label like any other: an aggregation combines the hosts
unless it keeps `host`, with a `by` that names it or a `without` that does not.

#### Scenario: By and without
- **WHEN** a query aggregates with `by` or `without`
- **THEN** `host` is kept only by a `by` that names it or a `without` that does
  not

### Requirement: Scalar result on all
A scalar SHALL stay a scalar.

#### Scenario: A scalar query
- **WHEN** a client evaluates a scalar on `all`
- **THEN** the result is a scalar

### Requirement: Hosts that a matcher picks
A `host` matcher SHALL pick the hosts that a selector reads.

#### Scenario: A matcher on one host
- **WHEN** a selector matches one `host` only
- **THEN** the selector reads that host

### Requirement: Host that no selector takes
A host that no selector takes SHALL get no request.

#### Scenario: A matcher on one host
- **WHEN** a selector matches one `host` only
- **THEN** the other hosts get no request

### Requirement: Host matchers in the request to a host
The request to a host SHALL leave out the matchers on `host` and on its
`exported_` names.

#### Scenario: A host matcher
- **WHEN** a selector has a `host` matcher
- **THEN** the request to the host has no such matcher

### Requirement: Evaluation of host matchers
The evaluation SHALL apply the matchers on `host` and on its `exported_` names.

#### Scenario: A host matcher
- **WHEN** a selector has a `host` matcher
- **THEN** the result obeys the matcher

### Requirement: Series data route
`POST /v1/telemetry/series-data` SHALL take `{"selectors": string[], "from_ms":
i64, "to_ms": i64}` and answer `{"series": [{"labels", "points": [[ms, value]],
"rollups", "money"}]}`.

#### Scenario: A read of named series
- **WHEN** a daemon posts selectors and a time range
- **THEN** the answer has one entry for each series

### Requirement: Samples and rollups of a series
The series data answer SHALL give each series that a selector names, with its
raw samples and the rollups of the hours with none (`telemetry-query-apis`,
"Retention of rollups and quarters").

#### Scenario: Hours with no raw samples
- **WHEN** a named series has hours with rollups only
- **THEN** the answer has the points and those rollups

### Requirement: Money mark of a series
`money` SHALL mark a counter in USD (`telemetry-query-apis`, "Charges of a USD
counter").

#### Scenario: A cost counter
- **WHEN** a series is a counter in USD
- **THEN** `money` marks it

### Requirement: Quarter rows of a series
A counter with quarter rows (`telemetry`, "Quarter rows of expired counter
samples") SHALL also have `quartered`: the rows that `xincrease` reads in place
of `rollups`, each quarter with its `width` in ms.

#### Scenario: A counter with quarter rows
- **WHEN** a named counter has quarter rows
- **THEN** its entry has `quartered` with the width of each quarter

### Requirement: Rollup with no width
A rollup with no `width` SHALL be an hour.

#### Scenario: An hour rollup
- **WHEN** a row of a counter has no `width`
- **THEN** it counts as an hour

### Requirement: No quarter rows
A daemon with no quarter rows SHALL send no `quartered`, so `xincrease` reads
its hours (`telemetry-query-apis`, "Hour with no quarter row").

#### Scenario: A series with no quarter rows
- **WHEN** a daemon sends such a series
- **THEN** the entry has no `quartered`

### Requirement: Values of the series data
A value SHALL be a JSON number that reads back as the same `f64`. An infinity or
`NaN` is the string `"+Inf"`, `"-Inf"` or `"NaN"`.

#### Scenario: An exact value
- **WHEN** a host sends a stored value
- **THEN** it reads back as the same number

#### Scenario: An infinite value
- **WHEN** a sample is infinite
- **THEN** it is the string `"+Inf"` or `"-Inf"`

### Requirement: Refused series data request
A selector that is bad, or that has a bound before the year 0 or after the year
9999, SHALL answer `400`.

#### Scenario: A bad selector
- **WHEN** a client posts a bad selector
- **THEN** the answer is `400`

#### Scenario: A bound out of range
- **WHEN** a selector has a bound after the year 9999
- **THEN** the answer is `400`

### Requirement: Series data route not in OpenAPI
The OpenAPI document SHALL NOT carry the series data route: only daemons call
it.

#### Scenario: The document
- **WHEN** a client reads the OpenAPI document
- **THEN** `POST /v1/telemetry/series-data` is not in it

### Requirement: Loki results on all
A Loki vector, matrix or stream result on `all` SHALL be the concatenation of
the results of every host, each series or stream with the same `host` label.

#### Scenario: Streams of two hosts
- **WHEN** two hosts answer a Loki query
- **THEN** the result has the streams of both with a `host` label

### Requirement: Series request on all
`series` on `all` SHALL answer every label set with `host`.

#### Scenario: Label sets
- **WHEN** a client asks `series` on `all`
- **THEN** each label set has `host`

### Requirement: Labels request on all
`labels` on `all` SHALL add `host`.

#### Scenario: Label names
- **WHEN** a client asks `labels` on `all`
- **THEN** the names include `host`

### Requirement: Values of the host label
The values of the label `host` on `all` SHALL be the host names.

#### Scenario: Values of host
- **WHEN** a client asks the values of `host`
- **THEN** it gets the host names

### Requirement: Values of other labels
The values of other labels on `all` SHALL be the union of the values of the
hosts.

#### Scenario: Another label
- **WHEN** two hosts have different values of a label
- **THEN** the answer has both

### Requirement: Metadata on all
`metadata` on `all` SHALL be the union by metric.

#### Scenario: Metadata of two hosts
- **WHEN** a client asks `metadata` on `all`
- **THEN** each metric is there one time from the union

### Requirement: Index stats on all
`index/stats` on `all` SHALL keep its flat fields, with no envelope.

#### Scenario: Stats of two hosts
- **WHEN** a client asks `index/stats` on `all`
- **THEN** the answer is flat

### Requirement: Sum of index stats on all
`index/stats` on `all` SHALL sum its fields over the hosts.

#### Scenario: Stats of two hosts
- **WHEN** a client asks `index/stats` on `all`
- **THEN** each field is the sum

### Requirement: Health request on all
`-/healthy` on `all` SHALL answer as the first host does.

#### Scenario: A health request
- **WHEN** a client asks `-/healthy` on `all`
- **THEN** the answer is that of the first host

### Requirement: Parse query request on all
`parse_query` on `all` SHALL answer as the first host does.

#### Scenario: A parse request
- **WHEN** a client asks `parse_query` on `all`
- **THEN** the answer is that of the first host

### Requirement: Warnings on parse query requests
`parse_query` on `all` SHALL carry `warnings` like any other request.

#### Scenario: A parsed query with a failed host
- **WHEN** a client asks `parse_query` on `all` and one host fails
- **THEN** the answer keeps the warnings

### Requirement: Warnings on index stats requests
`index/stats` on `all` SHALL carry `warnings` like any other request.

#### Scenario: A failed host
- **WHEN** a client asks `index/stats` on `all` and one host fails
- **THEN** the answer keeps the warnings

### Requirement: Skip of a failed host
A host that is not ready, cannot be reached, or answers a failure SHALL be
skipped.

#### Scenario: One host fails
- **WHEN** a client queries `all` and one host answers a failure
- **THEN** the other answers are merged without it

### Requirement: Warning for a skipped host
`warnings` SHALL list a skipped host as `<host>: <reason>`.

#### Scenario: A skipped host
- **WHEN** a host is skipped
- **THEN** `warnings` has `<host>: <reason>`

### Requirement: No warnings field
`warnings` SHALL be absent when every host answered.

#### Scenario: All answers
- **WHEN** every host answers
- **THEN** the answer has no `warnings`

### Requirement: Daemon without series data
A daemon too old to have `series-data` answers `404`, and SHALL be skipped the
same way as a failed host.

#### Scenario: An older daemon
- **WHEN** a host has no `series-data` route
- **THEN** it is skipped with a warning

### Requirement: Local answer of a PromQL query
A PromQL query on `all` SHALL always have the answer of `local`.

#### Scenario: No remote host answers
- **WHEN** no remote host answers a PromQL query
- **THEN** the answer has the series of `local`

### Requirement: Answer when no host answered
For a request that is not a PromQL query, when no host answered, a `4xx` answer
of a host SHALL be returned as it came, so a bad query is a `400`.

#### Scenario: Every host refuses the query
- **WHEN** every host answers `400`
- **THEN** the answer is that `400`

### Requirement: Answer with no 4xx when no host answered
For a request that is not a PromQL query, when no host answered and no host gave
a `4xx` answer, the answer SHALL be `502`.

#### Scenario: No host answers
- **WHEN** no host can be reached
- **THEN** the answer is `502`

### Requirement: Query command on a host
`ariadne query --host NAME|all` SHALL send its route under `/v1/hosts/{host}` to
the local daemon.

#### Scenario: A query on all
- **WHEN** the user runs `ariadne query --host all`
- **THEN** the CLI sends the route under `/v1/hosts/all` and prints the merged
  answer

### Requirement: Warnings of the query command
`ariadne query --host` SHALL print each warning on stderr as `warning: <host>:
<reason>`.

#### Scenario: A skipped host
- **WHEN** the answer has a warning
- **THEN** stderr has `warning: <host>: <reason>`

### Requirement: Host column of the query command
With `all`, the table of `ariadne query` SHALL have `HOST` as its first column,
from the label, when the result keeps that label.

#### Scenario: A result with host
- **WHEN** the result of `--host all` keeps `host`
- **THEN** the first column is `HOST`

### Requirement: Query command on an unknown or unready host
A host name that is unknown or not `ready` SHALL end the query command with the
usage exit code, before the query. The message names the configured hosts, or
gives the status.

#### Scenario: An unknown name
- **WHEN** the user names a host that is not configured
- **THEN** the command ends with the usage exit code and names the configured
  hosts

#### Scenario: A host that is not ready
- **WHEN** the user names a `down` host
- **THEN** the command ends with the usage exit code and gives the status

### Requirement: Query command without a host
Without `--host`, the route of `ariadne query` SHALL be unchanged.

#### Scenario: No host flag
- **WHEN** the user runs `ariadne query` with no `--host`
- **THEN** the CLI sends the route with no `/v1/hosts` prefix

### Requirement: Query routes in OpenAPI
The OpenAPI document SHALL carry the query routes under a host (see "Query
routes under a host").

#### Scenario: The document
- **WHEN** a client reads the OpenAPI document
- **THEN** it has the routes under `/v1/hosts/{host}`

### Requirement: Fields of the sync state
`sync` SHALL be `state` (`in_sync`, `pending`, `pending_restart`, `failed`),
`error` (string or null) and `missing_repositories` (`MissingRepositoryDto[]`:
the `id` of the local repository, and `forge`, its `owner/repo`, or null for a
repository with no forge), `skipped_permissions` (see "Count of skipped
permissions"), `problems`, `last_in_sync_at` and `next_retry_at` (see "List of
sync problems").

#### Scenario: The sync of a host
- **WHEN** a client reads a host
- **THEN** `sync` has these fields

### Requirement: Sync state of local
`local` SHALL always be `in_sync`, with empty lists, no skipped permission and
null times.

#### Scenario: Local
- **WHEN** a client reads the row of `local`
- **THEN** its sync is `in_sync` with empty lists and null times

### Requirement: Initial sync state
A configured host SHALL start `pending`.

#### Scenario: A new host
- **WHEN** a host is added
- **THEN** its sync state is `pending`

### Requirement: Push on ready
When a host becomes `ready`, the daemon SHALL push these items, in this order:

```
every skill
every workflow
the repositories
every learned permission
the model ranks and disabled models
every dashboard
the tunnel switch
every AI gateway
the default decision model
the set of installed agents (agent-install, "Order of the set push")
the AI permission settings
the portable configuration
```

#### Scenario: A new ready host
- **WHEN** a host becomes `ready`
- **THEN** it takes every item and keeps its own items

#### Scenario: The order of the full push
- **WHEN** the full push runs
- **THEN** the items arrive in the stated order

### Requirement: Skill push route
A skill SHALL be pushed with `PUT /v1/skills/{name}`, else `POST /v1/skills` on
a 404.

#### Scenario: A skill that the host lacks
- **WHEN** the `PUT` of a skill answers 404
- **THEN** the daemon sends `POST /v1/skills`

#### Scenario: An edited built-in skill
- **WHEN** a built-in skill was edited
- **THEN** its document is pushed

### Requirement: Push of a default built-in skill
A built-in skill at its shipped default SHALL instead take `POST
/v1/skills/{name}/document/reset`, then `PUT` of its supporting files with no
document.

#### Scenario: A default built-in
- **WHEN** the source has a built-in skill at its shipped default
- **THEN** the daemon resets the document of the host

### Requirement: Refused skill reset
A 404 or 409 on the reset of a built-in skill SHALL fall back to the document
push.

#### Scenario: A refused reset
- **WHEN** the reset answers 409
- **THEN** the daemon pushes the document

### Requirement: Workflow push route
A workflow SHALL be pushed the same way as a skill, with the workflow routes.
The push carries the YAML document whole, with its comments.

#### Scenario: A workflow that the host lacks
- **WHEN** the `PUT` of a workflow answers 404
- **THEN** the daemon creates it with a `POST`

#### Scenario: A YAML document
- **GIVEN** a local workflow with a fan-out step and a comment
- **WHEN** it is pushed to a host of this release
- **THEN** a read of the workflow on the host gives the same text

### Requirement: One push for each item
Each item of the full push SHALL be a push of its own (see "Failed push").

#### Scenario: One item fails
- **WHEN** one item of the full push fails
- **THEN** the other items are still pushed

### Requirement: Overwrite of a host item
A host item with the same name or key as a pushed item SHALL be overwritten.

#### Scenario: A host item with the same name
- **WHEN** the host has a skill with the name of a local skill
- **THEN** the local one replaces it

### Requirement: Items that only the host has
An item that only the host has SHALL stay as it is.

#### Scenario: A skill of the host
- **WHEN** the host has a skill that the source does not have
- **THEN** the push leaves it

### Requirement: In sync after every push
The host SHALL be `in_sync` when every push has landed.

#### Scenario: All pushes land
- **WHEN** every push of the host has landed
- **THEN** its sync state is `in_sync`

### Requirement: Push of local events
After the full push, each local domain event of the pushed items SHALL be pushed
as it happens.

#### Scenario: A change after the full push
- **WHEN** an item changes on `local`
- **THEN** the change reaches the host

### Requirement: Push of a created or updated item
A created or updated skill or workflow SHALL be pushed with the routes of the
full push.

#### Scenario: A new skill
- **WHEN** a skill is created on `local`
- **THEN** the daemon pushes it to the host

### Requirement: Push of a deleted item
A deleted skill or workflow SHALL be pushed with `DELETE`.

#### Scenario: A deleted skill
- **WHEN** a skill is deleted on `local`
- **THEN** the daemon removes it from the host

### Requirement: Delete of a skill or workflow that the host lacks
A `404` on the push of a deleted skill or workflow SHALL count as done.

#### Scenario: A missing item
- **WHEN** the host answers `404` to the delete
- **THEN** the push is done

### Requirement: Push of a repository event
Any repository event SHALL be pushed with the repository push (see "Forge
repository match").

#### Scenario: A repository change
- **WHEN** a repository changes on `local`
- **THEN** the daemon pushes the repositories

### Requirement: Push of a dashboard event
A dashboard event SHALL be pushed as the dashboard push states (see "Dashboard
push route").

#### Scenario: A dashboard change
- **WHEN** a dashboard changes on `local`
- **THEN** the daemon pushes it

### Requirement: Push of an AI gateway event
An AI gateway event SHALL be pushed as the AI gateway push states (see "AI
gateway push route").

#### Scenario: A gateway change
- **WHEN** an AI gateway changes on `local`
- **THEN** the daemon pushes it

### Requirement: Push of the installed agents on a change
An `acp_agent_updated` event SHALL push the set of installed agents when it
changes (`agent-install`, "Set push on a record change").

#### Scenario: A new installed agent
- **WHEN** `acp_agent_updated` changes the set of installed agents
- **THEN** the daemon pushes the set

### Requirement: Pending sync during a push
The host SHALL be `pending` while a push runs.

#### Scenario: A push in progress
- **WHEN** a push runs
- **THEN** the sync state of the host is `pending`

### Requirement: Full push after a lagged bus
A bus that lags SHALL be answered with the whole full push again (see "Push on
ready").

#### Scenario: Lost events
- **WHEN** the event bus of the sync lags
- **THEN** the daemon pushes every item again

### Requirement: Failed push
A failed push SHALL make the host `failed`, with the reason of the last failure
in `error`, while any push stays failed.

#### Scenario: A refused push
- **WHEN** a push fails
- **THEN** the host is `failed` and `error` has the reason

### Requirement: No hold on later pushes
A failed push SHALL hold back no other one: the later pushes run.

#### Scenario: A refused change
- **WHEN** one push is refused
- **THEN** a later change still reaches the host

#### Scenario: A refused repository
- **WHEN** the push of one repository is refused
- **THEN** the other repositories still take their settings

### Requirement: Retry of a failed push
The failed pushes SHALL be tried again, each on its own, after the sync retry
delay.

#### Scenario: Two failed pushes
- **WHEN** two pushes failed
- **THEN** each one is tried again after the sync retry delay

#### Scenario: A failed skill and file scans
- **WHEN** a skill push failed and a scan of supporting files runs
- **THEN** the skill waits for the backoff

### Requirement: Backoff of failed pushes
The retry wait SHALL be doubled after each round that leaves one push failed, up
to 60 seconds, and reset once none is failed.

#### Scenario: Rounds that fail
- **WHEN** round after round leaves a push failed
- **THEN** the wait doubles up to 60 seconds

### Requirement: Later push of the same item
A later push of the same item SHALL end its failed push, both when it is queued
and when it runs, so no retry writes an older version over a newer one.

#### Scenario: A newer version
- **GIVEN** a failed push of an item
- **WHEN** a newer push of that item is queued
- **THEN** no retry writes the older version

### Requirement: Skill deleted during its push
A skill that is deleted before its push ends SHALL be no failed push.

#### Scenario: A deletion during the push
- **WHEN** a skill is deleted while its push runs
- **THEN** the host lists no problem for it

### Requirement: Deletion push after a deleted skill
For a skill that is deleted before its push ends, the push of its deletion SHALL
follow.

#### Scenario: A deletion during the push
- **WHEN** a skill is deleted while its push runs
- **THEN** the daemon then pushes the deletion

### Requirement: Sync stop of a host that leaves ready
When the host leaves `ready`, the sync of the host SHALL stop, and the tries
stop.

#### Scenario: Blocked and queued pushes
- **GIVEN** a host with blocked and queued pushes
- **WHEN** it leaves `ready`
- **THEN** the pushes stop until it recovers

### Requirement: Pending sync of a host that leaves ready
When the host leaves `ready`, the host SHALL be `pending` with a null `error`.

#### Scenario: A failed host that goes down
- **WHEN** a `failed` host leaves `ready`
- **THEN** its sync is `pending` with no error

### Requirement: One event for status and sync
The status and the sync of a host that leaves `ready` SHALL change in one
`host_updated`, so no read shows a host that is not `ready` as `failed`.

#### Scenario: A late sync publish
- **WHEN** a sync result arrives after the host is `down`
- **THEN** the sync of the host stays `pending`

### Requirement: Full push on the next ready
The next `ready` of a host SHALL start the full push again (see "Push on
ready").

#### Scenario: A host that recovers
- **WHEN** a host is `ready` again
- **THEN** the full push runs

### Requirement: Deletions across a recovery
Queued or interrupted deletions SHALL remain pending across a recovery.

#### Scenario: A queued deletion
- **WHEN** a skill deletion is queued and the host recovers
- **THEN** the deletion reaches the host

#### Scenario: An interrupted deletion
- **WHEN** a host leaves `ready` during a deletion and recovers
- **THEN** the deletion reaches the host

### Requirement: Change that supersedes a deletion
A later change of the same item SHALL supersede its pending deletion.

#### Scenario: A skill made again
- **GIVEN** a queued skill deletion
- **WHEN** the skill is created again before the host recovers
- **THEN** the host gets the new skill

### Requirement: Forge repository match
A local repository SHALL match a host repository on the same forge repository
(kind, host, owner, name).

#### Scenario: The same forge repository
- **WHEN** the host has a repository on the same forge repository
- **THEN** the two match

### Requirement: Base branch preference of a match
A host repository on the same base branch SHALL be taken first, else the first
one left.

#### Scenario: Two checkouts
- **WHEN** the host has two checkouts and one is on the local base branch
- **THEN** that one is matched

#### Scenario: Another branch
- **WHEN** the only checkout is on another branch
- **THEN** it is matched

### Requirement: One match for each host repository
Each host repository SHALL match one time only.

#### Scenario: Two local repositories
- **WHEN** two local repositories name the forge repository of one host checkout
- **THEN** the host checkout is matched once

### Requirement: Settings of a matched repository
For each match the daemon SHALL send `PUT /v1/repositories/{id}` with the local
`default_workflow`, `description` (empty for none), `permission_mode`,
`landing`, `specification`, and `base_branch` and `forge.enabled` where they
differ.

#### Scenario: A matched repository
- **WHEN** a match exists
- **THEN** the host repository takes the local settings

#### Scenario: A changed landing
- **GIVEN** a matched repository whose `landing` is `merge` on both hosts
- **WHEN** its `landing` changes to `pr` here
- **THEN** the host repository has the `landing` `pr`
- **AND** each task that the host has keeps its own landing

### Requirement: Webhook settings of a matched repository
The repository push SHALL also send the forge `webhook` switch and
`poll_interval_minutes` where they differ (`webhooks-and-tunnel`, "Switch and
interval fields").

#### Scenario: A changed poll interval
- **WHEN** the local webhook switch or poll interval differs
- **THEN** the host takes the local value

### Requirement: Path of a matched repository
The host SHALL keep its own `path` for a matched repository.

#### Scenario: Different paths
- **WHEN** the local and host checkouts have different paths
- **THEN** the host keeps its path

### Requirement: Missing repositories
A local repository with no match SHALL be in `missing_repositories` until its
registration is complete.

#### Scenario: No checkout on the host
- **WHEN** the host has no match for a repository
- **THEN** `missing_repositories` lists it

### Requirement: Missing repository with no forge remote
A local repository with no forge remote SHALL stay in `missing_repositories`.

#### Scenario: A local-only repository
- **WHEN** a repository has no forge remote and no match
- **THEN** `missing_repositories` lists it

### Requirement: Sync state with no forge remote
A local repository with no forge remote SHALL leave the sync `state` as it is.

#### Scenario: An in sync host
- **WHEN** only a repository with no forge remote is missing
- **THEN** the host is `in_sync`

### Requirement: Learned permission push
A learned permission SHALL be pushed with `POST /v1/permissions/learned` on the
host repository that its repository matches (see "Forge repository match").

#### Scenario: A learned permission
- **WHEN** a ready host has a match for the repository of the permission
- **THEN** the host takes the permission

#### Scenario: A later permission
- **WHEN** a permission is learned on `local`
- **THEN** it reaches the host

### Requirement: Row that the learned route writes
The learned permission route SHALL write the whole row.

#### Scenario: A written row
- **WHEN** the route writes a row
- **THEN** the host has every field of it

### Requirement: Id of an existing learned row
A row with the same repository, tool name, level and key SHALL keep its id and
`created_at` through the learned permission route.

#### Scenario: A second write
- **WHEN** the route gets a row that exists
- **THEN** the id and `created_at` stay

### Requirement: Learned permission for an unknown repository
The learned permission route SHALL answer 404 for an unknown repository.

#### Scenario: An unknown repository
- **WHEN** the route gets an unknown repository
- **THEN** the answer is 404

### Requirement: Deleted learned permission
A deleted row SHALL delete the host row with the same repository, tool name,
level and key.

#### Scenario: A deletion
- **WHEN** a learned permission is deleted on `local`
- **THEN** the daemon removes the host row

### Requirement: Learned permission with no match
A row whose repository has no match SHALL NOT be pushed.

#### Scenario: No checkout
- **WHEN** the repository of a permission has no match
- **THEN** the daemon does not push it

### Requirement: Count of skipped permissions
A learned permission row that has no match SHALL be counted in
`skipped_permissions`.

#### Scenario: A permission without a checkout
- **WHEN** a permission has no checkout on the host
- **THEN** `skipped_permissions` counts it

### Requirement: Recount of skipped permissions
The rows with no match SHALL be recounted on each push of a repository or a
learned permission.

#### Scenario: A later repository push
- **WHEN** a push adds the checkout that a skipped row needs
- **THEN** `skipped_permissions` counts it no more

### Requirement: Sync state with skipped permissions
A skipped learned permission SHALL leave the sync `state` as it is.

#### Scenario: One skipped permission
- **WHEN** only skipped permissions remain
- **THEN** the state does not change for them

### Requirement: AI permission settings push
The AI permission settings SHALL be pushed with `PUT /v1/permissions/ai`:
`enabled`, `allow_threshold`, `deny_threshold`, `gateway` and `model`, with a
`null` for a gateway or a model that is not selected.

#### Scenario: The whole choice
- **WHEN** the daemon pushes the AI permission settings
- **THEN** the host has the five values

#### Scenario: A cleared model
- **WHEN** no model is selected
- **THEN** the push sends `null` for the model

### Requirement: AI settings after the gateways
The AI permission settings SHALL go after the AI gateways (see "Order of the AI
gateway push"), so the host has the gateway that they name.

#### Scenario: A new gateway and its choice
- **WHEN** the full push runs
- **THEN** the gateway arrives before the AI permission settings

### Requirement: AI status event with no change
A status event that changes none of the five AI permission values SHALL push
nothing.

#### Scenario: A status event
- **WHEN** a status event changes none of the values
- **THEN** no push is sent

### Requirement: No enable for a host that is on
A host that is on already SHALL be sent no `enabled: true`.

#### Scenario: A host that is on
- **WHEN** the host has AI permissions on
- **THEN** the push has no `enabled: true`

### Requirement: Rest of the choice for a host that is on
A host that is on already SHALL take the rest of the AI permission settings.

#### Scenario: A selection cleared with no default
- **WHEN** a host is on and the selection is cleared with no default
- **THEN** the host takes the choice

#### Scenario: A clear to a default that cannot answer
- **WHEN** a host is on and the clear leads to a default that cannot answer
- **THEN** the host takes the choice

### Requirement: Unavailable model on a host that is on
A host that is on SHALL be `unavailable` where the model cannot answer there.

#### Scenario: A model that cannot answer
- **WHEN** the model cannot answer on the host
- **THEN** the host is `unavailable`

### Requirement: Refused enable on a host that is off
A host that is off and cannot reach the model SHALL refuse `enabled: true` with
a 422 (`the-ai-permission-mode`, "Refused enable").

#### Scenario: An unreachable model
- **WHEN** a host that is off cannot reach the model
- **THEN** it answers 422 to `enabled: true`

### Requirement: Refused AI settings as a problem
A refused AI permission push SHALL be a failed push.

#### Scenario: A refusal
- **WHEN** the host refuses the choice
- **THEN** the push counts as failed

### Requirement: Problem of a refused AI permission push
The reason of a refused AI permission push SHALL be a problem of the host.

#### Scenario: A refusal
- **WHEN** the host refuses the choice
- **THEN** the problems of the host have the reason

### Requirement: Settings of a host that refuses
A host that refuses the AI permission push SHALL keep the settings that it had.

#### Scenario: A refusal
- **WHEN** the host refuses the choice
- **THEN** its settings do not change

### Requirement: Retry of refused AI settings
A refused AI permission push SHALL be tried again as a failed push is (see
"Retry of a failed push").

#### Scenario: A refusal
- **WHEN** the host refuses the choice
- **THEN** the daemon tries the push again

### Requirement: Writes go to local
Writes SHALL go to the local daemon.

#### Scenario: A change of a synced setting
- **WHEN** the user changes a setting that hosts take
- **THEN** the local daemon takes the write and pushes it

### Requirement: No read back from a host
Nothing SHALL be read back from a host into this daemon.

#### Scenario: A host item
- **WHEN** a host has an item that `local` does not have
- **THEN** `local` does not take it

### Requirement: Model settings push route
The model ranks and the disabled models SHALL be pushed with `PUT
/v1/models/sync`, whose body is `{ models: [{ id, rank?, enabled? }] }`.

#### Scenario: A ranked and a disabled model
- **WHEN** `local` has a rank and a disabled model
- **THEN** the host takes both through `PUT /v1/models/sync`

### Requirement: Null rank
A `rank` of `null` in a model push SHALL clear the rank.

#### Scenario: A cleared rank
- **WHEN** `local` clears a rank
- **THEN** the host clears that rank

### Requirement: Absent field of a model push
An absent field in a model push SHALL change nothing.

#### Scenario: No rank field
- **WHEN** an entry has `enabled` and no `rank`
- **THEN** the rank stays

### Requirement: Models in a full push
A full push SHALL send each rank and each disabled model of the local daemon.

#### Scenario: A new ready host
- **WHEN** a full push runs
- **THEN** each local rank and disabled model is sent

### Requirement: Model settings on each host check
After the full push, each host check SHALL read the model ranks and disabled
models again, compare both with what the host last took, and send each entry
that moved: a changed rank, a cleared rank, a model turned off, and a model
turned on again.

#### Scenario: A changed rank
- **WHEN** a local rank changes
- **THEN** the next host check sends it

#### Scenario: A model turned on again
- **WHEN** a disabled model is turned on
- **THEN** the next host check sends it

### Requirement: Model id that the host catalog lacks
The model sync route SHALL store an id that the catalog of the host does not
carry, so the entry takes effect when the model appears.

#### Scenario: A model the host does not list
- **WHEN** the push has an id that the host does not know
- **THEN** the host stores the entry

### Requirement: Host model list after a push
`GET /v1/models` of a host SHALL list only its own catalog, as before.

#### Scenario: A stored foreign id
- **WHEN** a host stored an entry for an id it does not list
- **THEN** its `GET /v1/models` does not list the id

### Requirement: Push that turns off the last model
The model sync route SHALL still refuse (409) a body that turns off the last
model of the catalog.

#### Scenario: The last model
- **WHEN** a push turns off the last model that is on
- **THEN** the answer is 409

### Requirement: Model entries that only the host has
A rank or a disabled entry that only the host has SHALL stay.

#### Scenario: A rank of the host
- **WHEN** the host has a rank that `local` does not have
- **THEN** the push leaves it

### Requirement: Model settings after a recovery
What the host last took SHALL outlive a recovery: when the host is `ready`
again, the full push sends each local entry and each clear made while it was
away.

#### Scenario: A clear while away
- **GIVEN** a host that left `ready`
- **WHEN** `local` clears a rank and enables a model, and the host recovers
- **THEN** the host takes both changes

### Requirement: Model push at once
A successful `PUT /v1/models/enabled`, `PUT /v1/models/rank` or `PUT
/v1/models/batch` on `local` SHALL queue the model push at once, without the
wait for the next host check.

#### Scenario: A long host check
- **GIVEN** the host check interval is very long
- **WHEN** the user ranks, turns off or batch-updates a model on `local`
- **THEN** the write reaches the host at once

### Requirement: Dashboard push route
Each dashboard SHALL be pushed with `PUT /v1/dashboards/{name}`, else `POST
/v1/dashboards` on a 404, from its document.

#### Scenario: A local dashboard
- **WHEN** `local` has a dashboard
- **THEN** the host takes its document

### Requirement: Push of a default shipped dashboard
A shipped dashboard whose document is the default SHALL be pushed as `POST
/v1/dashboards/{name}/reset`.

#### Scenario: A default dashboard
- **WHEN** a shipped dashboard has its default document
- **THEN** the daemon sends the reset

### Requirement: Deleted dashboard push
A deleted dashboard SHALL be pushed as `DELETE`.

#### Scenario: A deletion
- **WHEN** a dashboard is deleted on `local`
- **THEN** the daemon removes it from the host

### Requirement: Delete of a dashboard that the host lacks
A `404` on the push of a deleted dashboard SHALL count as done.

#### Scenario: A missing dashboard
- **WHEN** the host answers `404` to the delete
- **THEN** the push is done

### Requirement: Pending dashboard deletion
A deleted dashboard SHALL stay pending across a recovery, as deletions do (see
"Deletions across a recovery").

#### Scenario: A deletion while away
- **WHEN** a dashboard is deleted while the host is not `ready`
- **THEN** the deletion reaches the host after it recovers

### Requirement: Dashboards that only the host has
A dashboard that only the host has SHALL stay.

#### Scenario: A dashboard of the host
- **WHEN** the host has a dashboard that `local` does not have
- **THEN** the push leaves it

### Requirement: Tunnel switch push
The local tunnel switch SHALL be pushed with `PUT /v1/forge/tunnel { enabled }`
on the full push and on each change of the switch.

#### Scenario: A change of the switch
- **WHEN** the user turns the tunnel on
- **THEN** the host gets the switch with no channel

### Requirement: Forge settings event with no switch change
A `forge_settings_updated` event that changes no switch SHALL push nothing.

#### Scenario: Another forge setting
- **WHEN** `forge_settings_updated` changes no switch
- **THEN** no push is sent

### Requirement: Own tunnel of a host
The host SHALL then open or close its own tunnel (`webhooks-and-tunnel`, "Switch
off", "Switch on").

#### Scenario: A switch push
- **WHEN** the host takes the switch
- **THEN** it opens or closes its own tunnel

### Requirement: Refused settings push
A push of the model settings, of a dashboard, of the webhook settings, of the
tunnel switch or of an AI gateway that the host refuses SHALL be a failed push
with its reason in `error`.

#### Scenario: A refused model push
- **WHEN** the host refuses a model push
- **THEN** the host is `failed` with the reason

### Requirement: Retry of a refused settings push
A refused push of these settings SHALL be retried as a failed push is (see
"Retry of a failed push").

#### Scenario: A refused model push
- **WHEN** the host refuses a model push
- **THEN** the daemon tries it again

### Requirement: Reasons of a refused settings push
The reasons of these failed pushes SHALL start with `model settings`, `dashboard
NAME`, `tunnel switch` and `AI gateway NAME`.

#### Scenario: A refused dashboard
- **WHEN** the host refuses the dashboard `NAME`
- **THEN** the reason starts with `dashboard NAME`

### Requirement: No smee channel name leaves local
No smee channel name SHALL leave the local daemon.

#### Scenario: A tunnel push
- **WHEN** the daemon pushes the tunnel switch
- **THEN** the payload holds the switch alone

### Requirement: No hook secret leaves local
No hook secret SHALL leave the local daemon.

#### Scenario: A tunnel push
- **WHEN** the daemon pushes the tunnel switch
- **THEN** the payload has no hook secret

### Requirement: Own channel of a host
A host whose switch is on SHALL use its own channel (`tunnel_channel` of its own
`forge_settings`).

#### Scenario: A host with the tunnel on
- **WHEN** the switch of the host is on
- **THEN** it opens its own channel

### Requirement: Own hook of a host
A host whose switch is on SHALL register its own hook for each enabled
repository.

#### Scenario: A host with the tunnel on
- **WHEN** the switch of the host is on
- **THEN** it registers its own hook with its own secret

### Requirement: Webhook settings of a host
`webhook_public_url`, `webhook_listen`, `tunnel_host` and `tunnel_channel` SHALL
stay the settings of the host.

#### Scenario: A push to a host with its own webhook settings
- **WHEN** the daemon pushes to that host
- **THEN** these four settings do not change

### Requirement: Refused synced-setting commands on a host
The CLI SHALL refuse each command of this list with `--host NAME` or `--host
all`: `local` writes them and syncs them (`command-line-interface`, "Synced
settings that are local only").

```
models rank
models enable
models disable
dashboard set
dashboard rm
dashboard reset
ai-gateway add
ai-gateway edit
ai-gateway rm
ai-gateway coding ls|add|rm
ai-gateway default GATEWAY MODEL
ai-gateway default --clear
forge tunnel on|off
```

#### Scenario: A tunnel switch with a host
- **WHEN** the user runs `ariadne forge tunnel on --host box`
- **THEN** the CLI refuses the command

#### Scenario: The bare tunnel command
- **WHEN** the CLI classifies `forge tunnel` with no `on` or `off`
- **THEN** it is a read and not a synced setting

### Requirement: Writes for a model or agent of a host
`local` SHALL write the model settings and the agent flags of a model or an
agent that only a host knows.

#### Scenario: A model only a ready host carries
- **WHEN** the user writes its settings on `local`
- **THEN** the write is accepted

### Requirement: Model id of a host
`PUT /v1/models/enabled` and `PUT /v1/models/rank` SHALL store an id when the
`GET /v1/models` of a `ready` host lists it.

#### Scenario: A rank for a host model
- **WHEN** only a `ready` host lists the id
- **THEN** `local` stores the rank

### Requirement: Ids of the model batch route
`PUT /v1/models/batch` SHALL store any valid id.

#### Scenario: An unlisted id
- **WHEN** a batch names a valid id that no host lists
- **THEN** `local` stores it

### Requirement: Agent flags of a host
`PUT /v1/agents/{id}` SHALL store the flags when the local registry or a `ready`
host's `GET /v1/acp-agents` lists the id with a status other than
`not_installed` (`agent-install`, "Agents that lists and pins know").

#### Scenario: An agent only a ready host lists
- **WHEN** the user writes its flags on `local`
- **THEN** `local` stores them

### Requirement: Model id that no daemon lists
A model id that neither the local daemon nor a `ready` host lists SHALL still be
`404` on `PUT /v1/models/enabled` and `PUT /v1/models/rank`.

#### Scenario: An unknown model
- **WHEN** the user writes an id that nobody carries
- **THEN** the answer is `404`

### Requirement: Agent id that no daemon lists
An agent id that neither the local daemon nor a `ready` host lists SHALL still
be `400` on the agent route.

#### Scenario: An unknown agent
- **WHEN** the user writes flags for an id that nobody carries
- **THEN** the answer is `400`

### Requirement: Configuration push at once
Each such write SHALL wake the pusher of its item at once: the configuration
push for the agent route.

#### Scenario: A write of agent flags
- **WHEN** the user writes flags on `local`
- **THEN** the configuration push starts at once

### Requirement: AI gateway push route
Each AI gateway (`ai-gateways`) SHALL be pushed with `PUT
/v1/ai-gateways/{name}`, with its `base_url` and its `api_key`.

#### Scenario: A local gateway
- **WHEN** `local` has a gateway with a key
- **THEN** the host takes its URL and key

#### Scenario: A key changed on the host
- **WHEN** the key of a gateway changes on the host
- **THEN** the digest makes the source push the gateway again

### Requirement: Gateway with no key
A gateway with no key SHALL send an empty key, which clears the key of the host.

#### Scenario: No key
- **WHEN** a gateway has no key
- **THEN** the host has no key after the push

### Requirement: Deleted gateway push
A deleted gateway SHALL be pushed as `DELETE`.

#### Scenario: A deletion
- **WHEN** a gateway is deleted on `local`
- **THEN** the daemon removes it from the host

### Requirement: Delete of a gateway that the host lacks
A `404` on the push of a deleted gateway SHALL count as done.

#### Scenario: A missing gateway
- **WHEN** the host answers `404` to the delete
- **THEN** the push is done

### Requirement: Pending gateway deletion
A deleted gateway SHALL stay pending across a recovery, as deletions do (see
"Deletions across a recovery").

#### Scenario: A deletion while away
- **WHEN** a gateway is deleted while the host is not `ready`
- **THEN** the deletion reaches the host after it recovers

### Requirement: Gateways that only the host has
A gateway that only the host has SHALL stay.

#### Scenario: A gateway of the host
- **WHEN** the host has a gateway that `local` does not have
- **THEN** the push leaves it

### Requirement: Order of the AI gateway push
The gateways SHALL go after the tunnel switch and before the AI permission
settings.

#### Scenario: The full push
- **WHEN** the full push runs
- **THEN** the gateways arrive after the tunnel switch and before the AI
  permission settings

### Requirement: Host with no gateway route
A host with no gateway route SHALL give a failed push whose reason says to
update the host.

#### Scenario: An older host
- **WHEN** the host has no gateway route
- **THEN** the reason says to update the host

### Requirement: Coding models push
After the push of a gateway, the source SHALL read `coding_models` in the
answer. Where it differs, it sends `PUT /v1/ai-gateways/{name}/coding-models`
with the list and `synced: true`.

#### Scenario: A different list
- **WHEN** the host answers another list
- **THEN** the source sends its list with `synced: true`

#### Scenario: A drift on the host
- **WHEN** the coding models of the host drift
- **THEN** the digest repairs them

### Requirement: Store of pushed coding models
The host SHALL store the pushed coding models with no read of its own gateway,
because the address can mean another machine there.

#### Scenario: A push of the list
- **WHEN** the host takes the list
- **THEN** it reads no gateway

### Requirement: Older host without the coding models route
A 404 from an older host SHALL skip the coding models write.

#### Scenario: An older host
- **WHEN** the route answers 404
- **THEN** the source skips the write

### Requirement: Other pushes after a skipped coding models write
After a skipped coding models write, the other pushes SHALL continue.

#### Scenario: An older host
- **WHEN** the host lacks the coding models route
- **THEN** it takes the other settings

### Requirement: Decision model on the initial sync
The source SHALL send `PUT /v1/decision-model` after the gateway pushes on the
initial sync.

#### Scenario: The initial sync
- **WHEN** a host is `ready`
- **THEN** the default decision model arrives after the gateways

### Requirement: Decision model on a change
The source SHALL send the current decision model pair on
`decision_model_updated`.

#### Scenario: A new default
- **WHEN** the default decision model changes
- **THEN** the host takes the pair

### Requirement: Digest of the decision model
The digest SHALL cover the decision model pair and the clear value
(`daemon-link`, "Digest of the decision model item").

#### Scenario: A drift of the default
- **WHEN** the default of the host drifts
- **THEN** the digest repairs it

### Requirement: Digest without a decision model
A supported digest without `decision_model` SHALL skip the decision model item
(`daemon-link`, "Digest with no decision model key").

#### Scenario: A host with an older digest
- **WHEN** the digest of the host predates the default
- **THEN** the host reaches `in_sync`

### Requirement: Older host without the decision model route
A 404 from an older host SHALL also skip the decision model write.

#### Scenario: No route
- **WHEN** the host has no decision model route
- **THEN** the write is skipped

### Requirement: Other pushes after a skipped decision model
After a skipped decision model write, the other pushes SHALL continue.

#### Scenario: No route
- **WHEN** the host has no decision model route
- **THEN** it takes the other settings

### Requirement: Refused decision model
A refusal from a host that has the decision model route SHALL follow the retry
rules of a failed push (see "Retry of a failed push").

#### Scenario: A refusal
- **WHEN** a host with the route refuses the write
- **THEN** the push is retried

### Requirement: Content of a skill push
Skill pushes SHALL include the registered document and a complete
supporting-file snapshot.

#### Scenario: A skill with supporting files
- **WHEN** the daemon pushes it
- **THEN** the host has the document and the files

#### Scenario: A change and a removal
- **WHEN** a supporting file changes or goes away
- **THEN** the worker copy follows

### Requirement: Paths of supporting files
The paths of supporting files SHALL stay within the destination skill directory.

#### Scenario: An unsafe path
- **WHEN** a bundle has a path that leaves the skill directory
- **THEN** the worker skill is preserved

### Requirement: Layout and modes of supporting files
Nested paths SHALL survive the transfer.

#### Scenario: A nested executable
- **WHEN** a skill has a nested executable file
- **THEN** the worker has the same layout

### Requirement: Executable bits through a transfer
Executable bits SHALL survive the transfer.

#### Scenario: A nested executable
- **WHEN** a skill has a nested executable file
- **THEN** the worker has the same bit

### Requirement: Skills with matching names
A worker skill with a matching name SHALL take the source contents.

#### Scenario: A matching name
- **WHEN** the worker has a skill with the name of a source skill
- **THEN** it has the source contents after the push

### Requirement: Skills that only the worker has
Skills that only the worker has SHALL remain unchanged.

#### Scenario: A worker-only skill
- **WHEN** the source pushes its skills
- **THEN** the worker-only skill does not change

### Requirement: Check of supporting files
The daemon SHALL check the supporting files at each host check, including file
removals.

#### Scenario: A removed file
- **WHEN** a supporting file is removed on the source
- **THEN** the next check sees it

### Requirement: Source recheck of a transfer
A transfer SHALL recheck its source before it reports success.

#### Scenario: A source that changes during the transfer
- **WHEN** the source skill changes while it transfers
- **THEN** the transfer rechecks before it reports success

### Requirement: Scans of failed skills
Scans SHALL skip failed skills; only the backoff of a failed push retries them.

#### Scenario: A failed skill
- **WHEN** a scan runs and a skill push failed
- **THEN** the skill waits for the backoff

### Requirement: Incompatible skill API
A remote rejection of the `files` field SHALL report an incompatible skill API,
name the host and skill, and instruct the user to upgrade the remote daemon.

#### Scenario: An older daemon
- **WHEN** the remote daemon rejects `files`
- **THEN** the report names the host and the skill and says to upgrade it

### Requirement: Mandatory complete transfers
Complete transfers SHALL remain mandatory.

#### Scenario: An older daemon
- **WHEN** the remote daemon rejects `files`
- **THEN** no partial skill counts as pushed

### Requirement: Recovery after an upgrade
Retries SHALL recover when the daemon is upgraded.

#### Scenario: An upgraded daemon
- **WHEN** the remote daemon is upgraded
- **THEN** a retry succeeds

### Requirement: Escaping symbolic link
An escaping symbolic link SHALL fail that skill push and name the offending
path.

#### Scenario: A link out of the skill
- **WHEN** a skill has a symbolic link that leaves it
- **THEN** the push fails, names the path and preserves the worker copy

### Requirement: Other skills after an escaping link
Other skills SHALL continue after one skill fails for an escaping link.

#### Scenario: An unrelated skill
- **WHEN** one skill has an escaping link
- **THEN** the other skills are pushed

### Requirement: Failed staging of a skill
Failed staging or replacement SHALL preserve the recoverable previous worker
contents.

#### Scenario: A failed staging
- **WHEN** the staging of a skill fails
- **THEN** the previous worker files stay

### Requirement: Warning for an external Markdown link
Explicit Markdown local-file links outside the skill directory SHALL produce
warnings in `sync.error`.

#### Scenario: A link to an external file
- **WHEN** a skill document links a local file outside the skill
- **THEN** `sync.error` has a warning

### Requirement: Sync state with link warnings
Such link warnings SHALL leave successful transfers `in_sync`.

#### Scenario: A warned skill
- **WHEN** a transfer succeeds with a link warning
- **THEN** the host is `in_sync`

### Requirement: No warning for web links
Web links SHALL produce no warning.

#### Scenario: A web link
- **WHEN** a skill document links a web page
- **THEN** there is no warning

### Requirement: External files not transferred
External files SHALL NOT be transferred.

#### Scenario: A linked external file
- **WHEN** a skill links a file outside its directory
- **THEN** the worker does not get the file

### Requirement: Inputs of dependency detection
Prose and shell examples SHALL NOT be dependency detection inputs.

#### Scenario: A path in a shell example
- **WHEN** a shell example names a local file
- **THEN** it gives no dependency warning

### Requirement: Start of a worker setup
`POST /v1/hosts/{name}/setup` SHALL start or retry a setup and return `202` with
`SetupDto`.

#### Scenario: A new setup
- **WHEN** a client posts a setup request for a host name
- **THEN** the answer is `202` with `SetupDto`

### Requirement: Progress of a worker setup
`GET /v1/hosts/{name}/setup` SHALL return the progress of the setup, or `404`
for an unknown operation.

#### Scenario: An unknown operation
- **WHEN** a client reads the setup of a name with no operation
- **THEN** the answer is `404`

### Requirement: Refused setup request
A reserved or invalid name and an invalid setup request SHALL return `400`.

#### Scenario: A reserved name
- **WHEN** a client posts a setup for a reserved name
- **THEN** the answer is `400` and no operation is made

### Requirement: Fields of a setup request
A setup request SHALL contain `ssh`, optional absolute socket `remote`, and
optional `source`.

#### Scenario: SSH only
- **WHEN** a request has `ssh` alone
- **THEN** it is a valid request

### Requirement: Default source of a setup
An omitted `source` SHALL default to `{ "kind": "daemon" }`, the version of the
settings daemon.

#### Scenario: No source
- **WHEN** a request has no `source`
- **THEN** the worker gets the version of the settings daemon

### Requirement: Daemon source of a release daemon
A release daemon SHALL resolve the `daemon` source to its recorded repository
and its own version tag.

#### Scenario: A release daemon
- **WHEN** a release daemon sets up a worker with no source
- **THEN** it installs its own recorded release, after it verifies its
  repository and tag

### Requirement: Daemon source of a source daemon
A source daemon SHALL build its recorded commit on the worker, as the source
build states (see "Archive of a source build").

#### Scenario: A source daemon
- **WHEN** a source daemon sets up a worker with no source
- **THEN** the worker builds the recorded commit

### Requirement: Binaries in an inspection
An inspection SHALL include `binaries: {method, version, tag, commit,
uncommitted}` for the inspected machine. The method is `release` or
`source_build`; tag and commit can be null.

#### Scenario: An inspection
- **WHEN** a client inspects a machine
- **THEN** the answer has `binaries` with these fields

### Requirement: Programs item of a review
A review SHALL have one Ariadne programs item that names the method and version.

#### Scenario: A review
- **WHEN** a client reviews a setup request
- **THEN** one item names the method and the version of the programs

### Requirement: SSH-only request files
An SSH-only request file SHALL work with both `ariadne host review` and `ariadne
host setup`.

#### Scenario: A file with ssh alone
- **WHEN** the user runs `ariadne host review` and `ariadne host setup` with it
- **THEN** both accept it

### Requirement: SSH access of a setup
SSH SHALL use `ssh://[user@]host[:port]`, BatchMode, and the existing SSH
authentication of the daemon user.

#### Scenario: A port in the address
- **WHEN** the request has `ssh://me@box:2222`
- **THEN** setup reaches the worker with that user and port in BatchMode

### Requirement: Password in an SSH URL
Passwords in URLs SHALL be refused.

#### Scenario: A URL with a password
- **WHEN** a request has an SSH URL with a password
- **THEN** it is refused

### Requirement: No credential values in setup
No credential values SHALL be accepted. Values are never request fields.

#### Scenario: A value in a request
- **WHEN** a request holds a credential value
- **THEN** it is rejected before an operation is persisted

### Requirement: No credential values in an answer
No credential values SHALL be returned.

#### Scenario: A setup answer
- **WHEN** a client reads a setup
- **THEN** it holds no credential value

### Requirement: Fields of a local source
A local source SHALL contain `kind: local`, `cli`, and `daemon`. Both paths
refer to files on the source daemon machine that runs the settings daemon.

#### Scenario: A local source
- **WHEN** a request has a local source
- **THEN** both paths are read on the settings daemon machine

### Requirement: Fields of a release source
A release source SHALL contain `kind: release`, `repository`, and an explicit
`tag`.

#### Scenario: A release source
- **WHEN** a request has a release source
- **THEN** it names a repository and a tag

### Requirement: Tools of a setup request
The optional `tools` of a setup request SHALL select the agents that the worker
is prepared for (`agent-install`, "Selected agents of setup") and GitHub
tooling.

#### Scenario: Selected tools
- **WHEN** a request selects an agent and GitHub
- **THEN** the setup prepares the worker for both

### Requirement: Credentials of a setup request
The optional `credentials` of a setup request SHALL contain source references
only.

#### Scenario: Credential references
- **WHEN** a request names `codex` in `credentials`
- **THEN** it holds the reference and no value

### Requirement: Repository installation outside tools and credentials
Repository installation SHALL remain outside this operation.

#### Scenario: A request with tools and credentials
- **WHEN** a setup runs with `tools` and `credentials` only
- **THEN** it installs no repository

### Requirement: Archive of a source build
A source build SHALL pack its build commit with `git archive` from the recorded
checkout on this machine.

#### Scenario: A source build
- **WHEN** a source daemon sets up a worker
- **THEN** it packs the recorded commit

### Requirement: Transfer of a source archive
A source build SHALL send the archive through SSH stdin to
`~/.ariadne/worker-source` on the worker.

#### Scenario: A source build
- **WHEN** the archive is sent
- **THEN** it lands in `~/.ariadne/worker-source`

### Requirement: No uncommitted files in a source build
Uncommitted edits and untracked files SHALL NOT be sent.

#### Scenario: A dirty checkout
- **WHEN** the recorded checkout has an uncommitted edit and an untracked file
- **THEN** the worker gets neither

### Requirement: No Git clone in a source build
A source build SHALL NOT clone a Git remote on the worker.

#### Scenario: A source build
- **WHEN** the worker gets the source
- **THEN** no Git remote is cloned there

### Requirement: Missing checkout or commit of a source build
Setup and update SHALL refuse in `validate`, before any transfer, when the
checkout or the commit is missing.

#### Scenario: A missing checkout
- **WHEN** the recorded checkout is gone
- **THEN** `validate` fails and nothing is transferred

#### Scenario: A missing commit
- **WHEN** the recorded commit is gone
- **THEN** `validate` fails and nothing is transferred

### Requirement: Reason of a missing checkout or commit
The reason of a refusal for a missing checkout or commit SHALL name the missing
checkout or commit.

#### Scenario: A missing commit
- **WHEN** `validate` refuses for a missing commit
- **THEN** the reason names it

### Requirement: Manual action of a missing checkout or commit
The manual action of a refusal for a missing checkout or commit SHALL carry its
reason.

#### Scenario: A missing commit
- **WHEN** `validate` refuses for a missing commit
- **THEN** the manual action names it

### Requirement: Review of a build with uncommitted edits
When the build of the daemon had uncommitted edits, review SHALL say that the
worker gets the commit only.

#### Scenario: A dirty build
- **WHEN** the daemon was built with uncommitted edits
- **THEN** the review says that the worker gets the commit only

### Requirement: Steps of a source build
The steps of a source build after `validate` SHALL be `prerequisite:compiler`,
`prerequisite:curl`, `source`, `rust`, and `build`. They replace `transfer`.

#### Scenario: A source build
- **WHEN** a source build runs
- **THEN** its progress has these steps and no `transfer`

### Requirement: Compile check of a source build
`prerequisite:compiler` SHALL compile and link a small C program with `cc` and
the standard C headers.

#### Scenario: A compiler without the C headers
- **WHEN** `cc` cannot build with the C headers
- **THEN** the compiler item is manual

### Requirement: Temporary directory of the compile check
The compile check SHALL use a temporary directory, which the check removes.

#### Scenario: A check that ends
- **WHEN** the compile check ends
- **THEN** its temporary directory is gone

### Requirement: Compile check on macOS
On macOS the compile check SHALL also need the Xcode developer directory.

#### Scenario: No developer directory
- **WHEN** a macOS worker has no Xcode developer directory
- **THEN** the compiler check fails

### Requirement: Failed compile check
A missing compiler, linker, C library headers, or startup files SHALL make the
compile check fail.

#### Scenario: A missing linker
- **WHEN** the worker has no linker
- **THEN** `prerequisite:compiler` fails

### Requirement: Curl prerequisite
`prerequisite:curl` SHALL need `curl`, a `rustup`, or a Cargo that runs.

#### Scenario: An unusable Cargo and no curl
- **WHEN** the worker has a Cargo that does not run, no `rustup` and no `curl`
- **THEN** the curl item is manual

### Requirement: Missing prerequisite as manual work
A missing prerequisite SHALL be manual work.

#### Scenario: No compiler
- **WHEN** the worker has no compiler
- **THEN** the item is manual

### Requirement: Record of a missing prerequisite
Setup SHALL record a missing prerequisite.

#### Scenario: No compiler
- **WHEN** the worker has no compiler
- **THEN** the setup record has the missing item

### Requirement: State with a missing prerequisite
A setup with a missing prerequisite SHALL stay `incomplete`.

#### Scenario: No compiler
- **WHEN** the other steps end
- **THEN** the state is `incomplete`

### Requirement: Resume after a missing prerequisite
Resume SHALL check the prerequisite again and continue.

#### Scenario: A compiler installed by hand
- **WHEN** the user installs the compiler and resumes
- **THEN** setup continues

### Requirement: No administrator command in setup
Setup SHALL run no administrator command.

#### Scenario: A source build with a missing compiler
- **WHEN** setup runs
- **THEN** it runs no administrator command

### Requirement: Manual command of a missing prerequisite
The manual command SHALL be `xcode-select --install` on macOS. On Linux it uses
the first of `apt-get`, `dnf`, `yum`, `zypper`, `pacman`, and `apk` on the
worker, else null.

#### Scenario: macOS
- **WHEN** a macOS worker has no compiler
- **THEN** the command is `xcode-select --install`

#### Scenario: Linux with apt-get
- **WHEN** a Linux worker has `apt-get`
- **THEN** the command uses `apt-get`

#### Scenario: Linux with none of them
- **WHEN** a Linux worker has none of these tools
- **THEN** the command is null

### Requirement: Linux compiler packages
The Linux compiler packages SHALL include the C library headers:
`build-essential`, `gcc glibc-devel`, `base-devel`, or `build-base`.

#### Scenario: A Debian worker
- **WHEN** the manual command uses `apt-get`
- **THEN** it names `build-essential`

### Requirement: Cargo presence
Cargo SHALL count as present, at inspection, at the prerequisite check and in
`rust`, only when `cargo --version` succeeds.

#### Scenario: A Cargo that does not run
- **WHEN** `cargo --version` fails
- **THEN** Cargo is absent

### Requirement: Path of the Cargo check
The Cargo check SHALL use the build PATH, with `~/.cargo/bin` first.

#### Scenario: A Cargo in the home
- **WHEN** `~/.cargo/bin` has a Cargo
- **THEN** the check finds it first

### Requirement: Reuse of a running Cargo
`rust` SHALL reuse a Cargo that runs.

#### Scenario: A worker with Cargo
- **WHEN** Cargo runs on the worker
- **THEN** `rust` installs nothing

### Requirement: Rustup without a toolchain
A `rustup` without a toolchain SHALL install and select the stable toolchain.

#### Scenario: A rustup with no toolchain
- **WHEN** `rustup` has no toolchain
- **THEN** `rust` installs and selects stable

### Requirement: Rustup installer
Without a Cargo that runs or a `rustup`, `rust` SHALL run the rustup installer
with `-y --no-modify-path --profile minimal` in the home of the user.

#### Scenario: No Rust
- **WHEN** the worker has no Rust
- **THEN** rustup is installed in the home with no change to the PATH

### Requirement: Build command of a source build
`build` SHALL run `cargo build --release --locked --bin ariadne --bin ariadned`
in the source.

#### Scenario: The build step
- **WHEN** `build` runs
- **THEN** it builds both programs in release mode

### Requirement: Build directory and commit of a source build
For the build, `CARGO_TARGET_DIR` SHALL be `~/.ariadne/worker-build`, and
`ARIADNE_SOURCE_COMMIT` names the commit.

#### Scenario: The build environment
- **WHEN** `build` runs
- **THEN** these two variables are set

### Requirement: Build log
The build SHALL write its output to `build.log` in the build directory.

#### Scenario: A failed build
- **WHEN** the build fails
- **THEN** `~/.ariadne/worker-build/build.log` has its output

### Requirement: Reuse of a completed build
A completed build of the same commit SHALL be reused on retry, and is not built
again.

#### Scenario: A retry
- **WHEN** a setup is retried after a completed build of the commit
- **THEN** the worker does not build again

### Requirement: Install of built programs
`install` SHALL install the built programs as it installs transferred programs.

#### Scenario: After a build
- **WHEN** the build ends
- **THEN** `install` puts the programs where transferred programs go

### Requirement: Bound of a source build
A time limit SHALL bound the source transfer, the Rust installation, and the
build.

#### Scenario: A build that runs too long
- **WHEN** the build runs past its time limit
- **THEN** it is ended

### Requirement: Network access of a source build
The worker MUST have network access to crates.io, and to rustup when Rust is
missing.

#### Scenario: A source build
- **WHEN** `build` runs on the worker
- **THEN** the worker reaches crates.io

### Requirement: Probe before a transfer
Setup SHALL probe the remote OS, architecture, and home before a transfer.

#### Scenario: A Linux worker
- **WHEN** setup starts on a Linux or macOS worker of a supported architecture
- **THEN** it checks the platform before it transfers a binary

### Requirement: Tools installed by hand
Setup SHALL find tools that the user installed by hand on the PATH of the
service (see "PATH of a new service definition").

#### Scenario: Tools on the shell PATH
- **WHEN** a runtime and a provider CLI are on the interactive shell PATH
- **THEN** inspection finds them

### Requirement: Presence of a runtime
A runtime SHALL be present when its command runs: `node --version`, `npm
--version`, `uv --version`.

#### Scenario: A runtime that does not run
- **WHEN** `node` exists and `node --version` fails
- **THEN** Node.js is missing

### Requirement: Presence of a provider CLI
A provider CLI SHALL be present when its command runs on that PATH (`<command>
--version` with stdin from `/dev/null`): `claude` for `claude-acp`, `codex` for
`codex-acp`.

#### Scenario: A CLI on the PATH
- **WHEN** `codex --version` runs on the PATH
- **THEN** the provider CLI of `codex-acp` is present

### Requirement: npm package in the local prefix
An npm package in `~/.local` SHALL also count as present.

#### Scenario: A package in the prefix
- **WHEN** `~/.local` has the npm package of a provider CLI
- **THEN** it counts

### Requirement: Command that does not run
A command that exists but does not run SHALL be missing.

#### Scenario: A broken command
- **WHEN** a command exists and fails
- **THEN** it is missing

### Requirement: Reuse of a present item
A present item SHALL be reused and is not installed again.

#### Scenario: A runtime installed by hand
- **WHEN** the runtime is present
- **THEN** setup installs nothing for it

### Requirement: Group of a present item
A present item SHALL show in `already_present`.

#### Scenario: A runtime that was present
- **WHEN** setup finds a present runtime
- **THEN** it shows as `already_present`

#### Scenario: A present runtime
- **WHEN** the runtime was present before setup
- **THEN** it shows as already present

### Requirement: Install of a missing item
A missing item SHALL be installed.

#### Scenario: A missing provider CLI
- **WHEN** the provider CLI of a selected agent is missing
- **THEN** setup installs it

### Requirement: No ACP agent package in setup
Setup SHALL install no ACP agent package. The sync installs the agents
(`agent-install`, "Sync installs the agents").

#### Scenario: A selected agent
- **WHEN** setup prepares an agent
- **THEN** it installs no agent package

### Requirement: Update of a provider CLI that setup installed
An update SHALL upgrade the provider CLIs that setup installed.

#### Scenario: A CLI of setup
- **WHEN** setup installed a provider CLI and the user updates
- **THEN** the update upgrades it

### Requirement: Provider CLI that the user installed
An update SHALL leave a provider CLI that the user installed by hand.

#### Scenario: A CLI of the user
- **WHEN** the user installed a provider CLI by hand
- **THEN** the update does not change it

### Requirement: Homebrew upgrade of selected tools
An update SHALL upgrade selected Git, GitHub CLI, and a required Node or uv
runtime with user-owned Homebrew only where Homebrew installed it.

#### Scenario: A tool of Homebrew
- **WHEN** user-owned Homebrew installed a selected tool
- **THEN** the update upgrades it

### Requirement: Update of a tool that Homebrew does not own
An update SHALL reuse a runtime, Git or GitHub CLI that runs and that Homebrew
does not own, with or without Homebrew, and install none beside it.

#### Scenario: Hand-installed Node without Homebrew
- **WHEN** Node.js and npm were installed by hand and there is no Homebrew
- **THEN** the update reuses them

#### Scenario: Hand-installed uv beside Homebrew
- **WHEN** uv was installed by hand and Homebrew is there
- **THEN** the update installs no second uv

### Requirement: Command on the PATH after an upgrade
After an update upgrades or installs a tool, its command MUST run on the PATH,
whatever Homebrew reported.

#### Scenario: A runtime that Homebrew did not provide
- **WHEN** Homebrew reports success and the command does not run
- **THEN** the command runs on the PATH, or the step does not succeed

### Requirement: Step with a command that does not run
If a command does not run on the PATH after an update upgraded or installed it,
the step SHALL name the missing runtime.

#### Scenario: A runtime that Homebrew did not provide
- **WHEN** Homebrew reports success and the command does not run
- **THEN** the step names the missing runtime

### Requirement: Failed agent step
A failed agent step SHALL name what is missing: Node.js and npm, uv, or the
provider CLI.

#### Scenario: A missing runtime
- **WHEN** an agent step fails for want of uv
- **THEN** the step names uv

### Requirement: Agent not installed on the source
For an agent that is not installed on the source daemon, a failed agent step
SHALL say to install the agent there first.

#### Scenario: An agent the source lacks
- **WHEN** the selected agent is not installed on the source daemon
- **THEN** the step says to install it there first

### Requirement: One runtime presence check
Setup SHALL use one runtime presence check.

#### Scenario: Two places that look for a runtime
- **WHEN** setup looks for a runtime
- **THEN** it uses the one presence check

### Requirement: Order of a runtime install
Setup SHALL install a missing Node.js or uv, for an agent step that needs it,
with a user-owned Homebrew first.

#### Scenario: A worker with Homebrew
- **WHEN** the worker has a user-owned Homebrew and no Node.js
- **THEN** Homebrew installs Node.js and nothing is downloaded

### Requirement: Runtime install with no Homebrew
Without a user-owned Homebrew, setup SHALL install a missing Node.js or uv into
the home of the worker user, with no administrator command.

#### Scenario: A worker without Homebrew
- **WHEN** the worker has no Homebrew
- **THEN** setup installs the runtime into the home

### Requirement: Node.js download
To install Node.js into the home, setup SHALL download the current LTS archive
for the OS and architecture of the worker from `https://nodejs.org/dist`.

#### Scenario: No Homebrew
- **WHEN** setup needs Node.js on a worker with no Homebrew
- **THEN** it downloads the LTS archive

### Requirement: Node.js checksum check
Setup SHALL check the Node.js archive against the `SHASUMS256.txt` of that
release.

#### Scenario: A bad checksum
- **WHEN** the archive fails its checksum
- **THEN** nothing is installed

### Requirement: Node.js extraction
Setup SHALL extract the Node.js archive under `~/.local`, so `node`, `npm` and
`npx` are in `~/.local/bin`.

#### Scenario: A good archive
- **WHEN** the archive passes its checksum
- **THEN** `node`, `npm` and `npx` are in `~/.local/bin`

### Requirement: No install after a failed Node.js download
A failed download, a missing checksum line or a checksum mismatch SHALL install
nothing.

#### Scenario: A failed download
- **WHEN** the download of Node.js fails
- **THEN** no file is under `~/.local`

#### Scenario: A missing checksum line
- **WHEN** `SHASUMS256.txt` has no line for the archive
- **THEN** nothing is installed

### Requirement: Cause of a failed Node.js install
The step error of a failed Node.js install SHALL name the cause.

#### Scenario: A failed download
- **WHEN** the download of Node.js fails
- **THEN** the error names the download

### Requirement: uv install
To install uv into the home, setup SHALL download the standalone installer from
`https://astral.sh/uv/install.sh` and run it with
`UV_UNMANAGED_INSTALL=~/.local/bin`.

#### Scenario: No Homebrew
- **WHEN** setup needs uv on a worker with no Homebrew
- **THEN** uv lands in `~/.local/bin`

#### Scenario: A failed download
- **WHEN** the download of the installer fails
- **THEN** the step names astral.sh

### Requirement: Bound of a runtime install
A time limit SHALL bound each runtime download and install.

#### Scenario: A slow install
- **WHEN** a runtime install runs past the bound
- **THEN** the step stops

### Requirement: End of the SSH command at the bound
The bound of a runtime install SHALL end the SSH command.

#### Scenario: The bound passes
- **WHEN** the bound passes
- **THEN** the SSH command ends

### Requirement: No download that outlives its step
The install script SHALL run each download in a process group of its own and end
it when the SSH connection ends, so no download outlives its step.

#### Scenario: A lost connection
- **WHEN** the SSH connection ends during a download
- **THEN** the download process ends

### Requirement: Script bound of a download
The install script SHALL also end a download 120 seconds after the bound of a
runtime install, in case it never noticed the end of the connection.

#### Scenario: A connection end that the script misses
- **WHEN** the script does not notice the end of the connection
- **THEN** it ends the download 120 seconds after the bound

### Requirement: Bash supervisor of a runtime install
The runtime supervisor SHALL use `/bin/bash` for noninteractive job control,
including when the login shell of the worker is `sh`.

#### Scenario: A worker with sh
- **WHEN** the login shell is `sh`
- **THEN** the supervisor runs with `/bin/bash`

### Requirement: Missing Bash
A worker without executable `/bin/bash` SHALL get a Bash prerequisite error
before any download starts.

#### Scenario: No Bash
- **WHEN** the worker has no executable `/bin/bash`
- **THEN** the step fails before a download

### Requirement: Bash prerequisite message
The Bash prerequisite error SHALL tell the user to install Bash at that path and
resume setup.

#### Scenario: No Bash
- **WHEN** the step fails for Bash
- **THEN** the error says to install it at `/bin/bash` and resume

### Requirement: Watchdogs of a runtime install
Completed runtime work SHALL stop and reap its watchdogs before the step
returns.

#### Scenario: A completed install
- **WHEN** a runtime install completes
- **THEN** no watchdog is left when the step returns

### Requirement: Needs of a runtime install
The worker MUST have `/bin/bash`, `curl` and, for Node.js, `tar`, and network
access to nodejs.org for Node.js and to astral.sh for uv.

#### Scenario: A Node.js install
- **WHEN** setup installs Node.js into the home
- **THEN** it uses `/bin/bash`, `curl` and `tar` and reaches nodejs.org

### Requirement: Runtime installed by Ariadne
A runtime that setup installed into the home SHALL show as installed by Ariadne.

#### Scenario: A runtime that setup installed
- **WHEN** setup installs a runtime
- **THEN** it shows as installed by Ariadne

### Requirement: Record of an installed runtime
Setup SHALL record a runtime that it installed in
`~/.local/share/ariadne/installed-<command>`.

#### Scenario: An installed runtime
- **WHEN** setup installs `uv` into the home
- **THEN** `installed-uv` records it

### Requirement: Update of a recorded runtime
An update SHALL upgrade a runtime with that record.

#### Scenario: A runtime of setup
- **WHEN** a runtime has the record and the user updates
- **THEN** the update upgrades it

### Requirement: Update of a runtime with no record
An update SHALL leave a runtime without that record.

#### Scenario: A runtime of the user
- **WHEN** a runtime has no record
- **THEN** the update does not change it

### Requirement: Manual action of a failed runtime install
A failed runtime install SHALL show a manual action that names the network
access and the manual install command.

#### Scenario: A failed uv install
- **WHEN** the uv install fails
- **THEN** the manual action names astral.sh and the command

#### Scenario: A failed Node.js install
- **WHEN** the Node.js install fails
- **THEN** the manual action names nodejs.org and the command

### Requirement: Supported worker platforms
macOS and Linux SHALL support ARM64 and x86_64.

#### Scenario: Four platforms
- **WHEN** a worker is macOS or Linux on ARM64 or x86_64
- **THEN** setup accepts it

### Requirement: Executable headers of local binaries
Both local binaries MUST have matching executable headers before either
transfers.

#### Scenario: A wrong architecture
- **WHEN** one local binary does not match the worker
- **THEN** neither binary transfers

### Requirement: Universal binaries on macOS
macOS SHALL accept thin binaries and universal binaries with a compatible
executable slice.

#### Scenario: A universal binary
- **WHEN** a universal binary has a slice for the worker
- **THEN** it is accepted

### Requirement: Name of a release asset
Release assets SHALL use `ariadne-<target>.tar.gz`.

#### Scenario: A release source
- **WHEN** setup takes a release for a target
- **THEN** it takes `ariadne-<target>.tar.gz`

### Requirement: Verification of a release asset
GitHub CLI 2.102.0 or later SHALL verify the release workflow of the selected
repository and the exact tag before extraction.

#### Scenario: A release source
- **WHEN** setup gets a release asset
- **THEN** it verifies the workflow and the tag before it extracts the asset

### Requirement: Install place of the binaries
Setup SHALL install binaries under `~/.local/bin` of the remote user.

#### Scenario: A new worker
- **WHEN** setup installs the programs
- **THEN** they are under `~/.local/bin`

### Requirement: Service registration
Setup SHALL register `dev.ariadne.daemon` with launchd or `ariadned.service`
with systemd user services.

#### Scenario: A macOS worker
- **WHEN** setup reaches the `service` step
- **THEN** launchd has `dev.ariadne.daemon`

#### Scenario: A Linux worker
- **WHEN** setup reaches the `service` step
- **THEN** systemd has `ariadned.service`

#### Scenario: A service failure
- **WHEN** the service step fails and the user retries
- **THEN** the installation is preserved and the retry is safe

### Requirement: Relay processes of a new Linux service
New Linux service definitions SHALL preserve relay processes on daemon stop
(`install-service-and-release`, "Kill mode of the systemd unit").

#### Scenario: A daemon stop
- **WHEN** a new Linux service stops
- **THEN** its relay processes stay

### Requirement: PATH of a new service definition
New service definitions SHALL use the PATH of the terminal of the remote user,
with `~/.local/bin` first.

#### Scenario: A new service
- **WHEN** setup writes a service definition
- **THEN** its PATH is the terminal PATH with `~/.local/bin` first

### Requirement: Interactive shell probe of the PATH
Setup SHALL read the PATH from `"$SHELL" -ilc`, an interactive login shell that
reads stdin from `/dev/null`.

#### Scenario: A real shell without a terminal
- **WHEN** the shell is bash, zsh or sh and there is no terminal
- **THEN** setup reads its PATH

### Requirement: Markers of the PATH probe
Setup SHALL use only the PATH text between unique probe markers, and ignore
login-profile banners, job-control warnings and other output.

#### Scenario: A login banner
- **WHEN** the profile prints a banner, with or without a newline
- **THEN** the service PATH holds no banner text

### Requirement: Login shell fallback of the PATH
If the shell fails, markers are missing, or the marked PATH is empty, setup
SHALL read the login-shell PATH (`-lc`) in the same way.

#### Scenario: A failed interactive shell
- **WHEN** the interactive shell fails
- **THEN** setup reads the PATH with `-lc`

### Requirement: SSH session fallback of the PATH
If the login-shell PATH also fails, setup SHALL use the PATH of the SSH session.

#### Scenario: Both shells fail
- **WHEN** the login shell fails or gives no PATH
- **THEN** setup uses the SSH PATH

### Requirement: One PATH for setup
Inspection, the setup steps and the service definition SHALL all use that one
PATH.

#### Scenario: A setup
- **WHEN** setup reads the PATH
- **THEN** inspection, the steps and the service use it

### Requirement: Control characters in the PATH
Setup SHALL reject PATH values with control characters before a transfer,
including newline and NUL.

#### Scenario: A newline in the remote PATH
- **WHEN** the remote PATH has a newline
- **THEN** setup refuses before a transfer

#### Scenario: A control character in the interactive PATH
- **WHEN** the interactive shell PATH has a control character
- **THEN** setup refuses it

### Requirement: Escaping in systemd values
Systemd values SHALL escape backslashes, quotes, and percent specifiers; dollar
signs stay literal in `Environment=`.

#### Scenario: A percent sign in the PATH
- **WHEN** the PATH has `%`
- **THEN** the unit escapes it

#### Scenario: A dollar sign in the PATH
- **WHEN** the PATH has `$`
- **THEN** it stays literal

### Requirement: PATH in launchd
Launchd SHALL store the XML-escaped PATH in its `EnvironmentVariables`
dictionary.

#### Scenario: An ampersand in the PATH
- **WHEN** the PATH has `&`
- **THEN** the plist has it XML-escaped

### Requirement: Existing service definitions
Existing service definitions, including PATH and machine-specific settings,
SHALL remain unchanged through retries.

#### Scenario: A retry
- **WHEN** setup is retried on a worker with a service definition
- **THEN** the definition does not change

### Requirement: Configuration of a worker
Configuration of a worker SHALL remain intact.

#### Scenario: A setup of a worker with data
- **WHEN** setup runs
- **THEN** its configuration stays

### Requirement: Data of a worker
Worker data SHALL remain intact.

#### Scenario: A setup of a worker with data
- **WHEN** setup runs
- **THEN** its data stays

### Requirement: Inspection of missing prerequisites
Inspection SHALL report missing Git, tar, user services, and Linux lingering
without administrator commands.

#### Scenario: No lingering
- **WHEN** a Linux worker has no lingering
- **THEN** inspection reports it without running an administrator command

### Requirement: Existing custom socket
An existing custom socket MUST be supplied through `remote`.

#### Scenario: A worker on its own socket
- **WHEN** the worker daemon uses a custom socket
- **THEN** the request names it in `remote`

### Requirement: Progress states
Progress states SHALL be `pending`, `running`, `incomplete`, `failed`, and
`complete`.

#### Scenario: A setup
- **WHEN** a client reads its progress
- **THEN** the state is one of these

### Requirement: Base steps
The base steps of a setup SHALL be probe, validate, transfer, install, service,
health, and register.

#### Scenario: A release setup
- **WHEN** a client reads its progress
- **THEN** it has these steps

### Requirement: Results of selected items
Selected tools, credential transfers, and authentication checks SHALL have
individual results.

#### Scenario: Two selected tools
- **WHEN** one fails and one succeeds
- **THEN** each has its own result

### Requirement: Completed steps after a failure
A failure SHALL retain completed steps.

#### Scenario: A failed step
- **WHEN** a later step fails
- **THEN** the completed steps stay complete

### Requirement: Error of a failed step
A failure SHALL record the error of the failing step.

#### Scenario: A failed step
- **WHEN** a step fails
- **THEN** the step has its error

### Requirement: State after a failure
After a failure, a setup with no successful step SHALL be `failed`; otherwise it
is `incomplete`.

#### Scenario: The first step fails
- **WHEN** no step succeeded
- **THEN** the state is `failed`

#### Scenario: A later step fails
- **WHEN** a step succeeded before
- **THEN** the state is `incomplete`

### Requirement: Completion of a setup
Completion SHALL require a successful daemon status check and local connection
registration.

#### Scenario: All steps succeed
- **WHEN** the health step and the registration succeed
- **THEN** the setup is `complete`

### Requirement: Stray daemon before a service restart
Before the service step restarts the user service, it SHALL stop a daemon that
answers on the worker socket but is not the own process of the service: SIGTERM,
then SIGKILL after 30 seconds.

#### Scenario: A daemon outside the service
- **WHEN** a daemon outside the service answers on the socket during an update
- **THEN** the update stops it before it restarts the service

### Requirement: Process of the service
The process of the service SHALL be the `MainPID` of systemd or the pid in
`launchctl print`.

#### Scenario: A systemd worker
- **WHEN** the service step looks for the process of the service
- **THEN** it takes `MainPID`

### Requirement: Pid of the health answer
The health step SHALL pass only when the daemon that answers reports the pid of
the service (`install-service-and-release`, "Pid in health").

#### Scenario: A daemon outside the service answers
- **WHEN** the answering daemon is not the service process
- **THEN** the health step fails

#### Scenario: The status of the CLI
- **WHEN** the user reads the daemon status
- **THEN** it gives the pid of the daemon that answered

### Requirement: Refused health answer
Another pid, a service with no process, or a daemon that reports no pid SHALL
fail the health step and name the pids.

#### Scenario: Another pid
- **WHEN** the daemon that answers reports another pid
- **THEN** the step fails and names the pids

### Requirement: Skip of a failed step
The user MAY skip a failed external-software step of a stopped setup or update,
and SHALL NOT be required to skip one.

#### Scenario: A failed tool step
- **WHEN** the user skips it
- **THEN** the daemon accepts the skip

### Requirement: Skip route
`POST /v1/hosts/{name}/setup/steps/{step}/skip` SHALL mark the step `skipped`.

#### Scenario: A skip
- **WHEN** a client posts a skip of a failed tool step
- **THEN** the step is `skipped`

### Requirement: Answer of the skip route
`POST /v1/hosts/{name}/setup/steps/{step}/skip` SHALL return the full
`SetupDto`.

#### Scenario: A skip
- **WHEN** a client posts a skip of a failed tool step
- **THEN** the answer is the `SetupDto`

### Requirement: Target of a skip
The skip route SHALL act on an update of the machine that is not `complete`,
else on its setup.

#### Scenario: An update that is not complete
- **WHEN** a client skips a step while the machine has an incomplete update
- **THEN** the step of the update is skipped

### Requirement: Steps that can be skipped
These steps SHALL be skippable: `tool:github`, `tool:<agent>`,
`credential:<id>`, and `authentication:<id>`.

#### Scenario: A failed sign-in check
- **WHEN** an `authentication:<id>` step failed
- **THEN** the user can skip it

### Requirement: Refused skip of a step
A skip of any other step, or of a step that has not failed, SHALL return `400`.

#### Scenario: A base step
- **WHEN** a client skips `install`
- **THEN** the answer is `400`

#### Scenario: A step that did not fail
- **WHEN** a client skips a completed tool step
- **THEN** the answer is `400`

### Requirement: Skip of an unknown setup or step
A skip of an unknown setup or step SHALL return `404`.

#### Scenario: An unknown step
- **WHEN** a client skips a step that the setup does not have
- **THEN** the answer is `404`

### Requirement: Skip during a running setup
A skip on a `pending` or `running` setup SHALL return `409`.

#### Scenario: A running setup
- **WHEN** a client skips a step while setup runs
- **THEN** the answer is `409`

### Requirement: Envelope of skip refusals
All refusals of the skip route SHALL use the error envelope of the daemon.

#### Scenario: A refusal
- **WHEN** the skip route refuses
- **THEN** the answer is the error envelope

### Requirement: Skipped step
A skipped step SHALL keep its error and its manual action, and its `group` is
`skipped`.

#### Scenario: A skipped step
- **WHEN** a client reads it
- **THEN** it has its error, its manual action and the group `skipped`

### Requirement: No retry of a skipped step
Resume and update retries SHALL NOT run a skipped step again. This includes the
authentication checks.

#### Scenario: A skipped sign-in check
- **WHEN** the user resumes
- **THEN** the check does not run again

### Requirement: Completion with skipped steps
Setup SHALL go on to registration when its only failed steps are skipped.

#### Scenario: Every failed step skipped
- **WHEN** the user skips the failed tool and sign-in steps
- **THEN** setup registers the machine

### Requirement: End state with skipped steps
A setup whose only failed steps are skipped SHALL end `complete`.

#### Scenario: Every failed step skipped
- **WHEN** the user skips the failed tool and sign-in steps
- **THEN** setup ends `complete`

#### Scenario: An update
- **WHEN** the user skips the failed step of an update
- **THEN** the update completes

### Requirement: No undo of a skip
No route SHALL undo a skip.

#### Scenario: A skipped step
- **WHEN** the user wants the item
- **THEN** no route changes the step back

### Requirement: Install of a skipped item
A new setup or a later update SHALL install a skipped item.

#### Scenario: A later update
- **WHEN** an item was skipped and the user updates
- **THEN** the update installs it

### Requirement: Storage of setup operations
The settings daemon SHALL store operations atomically in `worker-setup.json`
under its home.

#### Scenario: An operation
- **WHEN** a setup starts
- **THEN** `worker-setup.json` holds it

### Requirement: Interrupted operations after a restart
A restart SHALL convert interrupted operations to `incomplete`.

#### Scenario: A restart during a setup
- **WHEN** the daemon restarts while a setup runs
- **THEN** the operation is `incomplete`

### Requirement: Host row of the register step
The register step SHALL write the host into the database.

#### Scenario: A completed setup
- **WHEN** the register step succeeds
- **THEN** the database has the host

### Requirement: Content of setup records
Setup records SHALL hold operations only.

#### Scenario: A record
- **WHEN** a client reads the record file
- **THEN** it holds operations only

### Requirement: No connections from setup records
A restart SHALL NOT restore connections from `worker-setup.json`.

#### Scenario: A restart
- **WHEN** the daemon restarts
- **THEN** it takes its hosts from the database and not from the file

### Requirement: Resume with the same request
The same request SHALL resume a setup without a second transfer of installed
binaries.

#### Scenario: A repeat after a failure
- **WHEN** the user posts the same request
- **THEN** the installed binaries are not transferred again

### Requirement: Recheck on a retry
A retry SHALL recheck access and binaries.

#### Scenario: A retry
- **WHEN** a setup is retried
- **THEN** it checks the access and the binaries

### Requirement: Package installations on a retry
A retry SHALL preserve completed package installations.

#### Scenario: A retry
- **WHEN** packages were installed before the failure
- **THEN** they are not installed again

### Requirement: Service restart and health on a retry
A retry SHALL restart the service.

#### Scenario: A retry
- **WHEN** a setup is retried
- **THEN** the service restarts

### Requirement: Health check of a retry
A retry SHALL check health.

#### Scenario: A retry
- **WHEN** a setup is retried
- **THEN** the health is checked

### Requirement: Concurrent repeated requests
Concurrent repeats of a request SHALL return the existing operation.

#### Scenario: Two posts at once
- **WHEN** two equal requests arrive together
- **THEN** both get the one operation

### Requirement: Changed request of an incomplete setup
Changed requests SHALL be refused while a setup is incomplete.

#### Scenario: Another request
- **WHEN** a setup is incomplete and a different request arrives
- **THEN** it is refused

### Requirement: Repository selections after completion
After completion, a request MAY change the repository selections with the same
SSH access and binary source, and SHALL NOT be required to change them.

#### Scenario: A new repository selection
- **GIVEN** a complete setup
- **WHEN** a request with the same SSH access and source selects other
  repositories
- **THEN** it is accepted

### Requirement: Repeat of a complete request
A complete request SHALL stay complete on repetition.

#### Scenario: The same request again
- **WHEN** a complete request is posted again
- **THEN** the setup is `complete`

### Requirement: Setup command
`ariadne host setup NAME --request FILE` SHALL start or retry an operation.

#### Scenario: A request file
- **WHEN** the user runs the command
- **THEN** the operation starts

### Requirement: Setup status command
`ariadne host setup-status NAME` SHALL show progress and per-step errors.

#### Scenario: A setup with a failed step
- **WHEN** the user runs the command
- **THEN** it shows each completed step and the failure

### Requirement: Daemon of the setup commands
The setup commands SHALL use the local daemon.

#### Scenario: A named request
- **WHEN** the user runs `host setup`
- **THEN** the CLI calls the local daemon

### Requirement: JSON of the setup commands
The JSON output of the setup commands SHALL use the operation DTO.

#### Scenario: JSON output
- **WHEN** the user asks for JSON
- **THEN** the output is the operation DTO

### Requirement: Exit of the setup commands
A failed or incomplete result SHALL exit unsuccessfully.

#### Scenario: An incomplete setup
- **WHEN** the result is `incomplete`
- **THEN** the command exits with a failure

### Requirement: Install from the Add machine dialog
The Desktop Hosts screen SHALL install a worker through the install method of
its "Add machine" dialog (`desktop-app`, "Add machine dialog").

#### Scenario: An install
- **WHEN** the user takes the install method of "Add machine"
- **THEN** Desktop sets up a worker

### Requirement: Source that the dialog sends
The dialog SHALL send no `source` unless the user fills local program paths or a
verified release under "Advanced".

#### Scenario: Empty Advanced inputs
- **WHEN** the user leaves "Advanced" empty
- **THEN** the request has no `source`

#### Scenario: Half-filled paths
- **WHEN** the Advanced inputs name the programs only in part
- **THEN** "Next" waits and says why

### Requirement: Steps of the Install step
The Install step of the dialog SHALL show each step by its title and its
failure.

#### Scenario: A failed step
- **WHEN** a step needs manual work
- **THEN** the dialog shows its title, the reason, the command and a copy
  control

### Requirement: Poll of an active setup
The Install step of the dialog SHALL poll an active setup.

#### Scenario: A running setup
- **WHEN** the setup is running
- **THEN** the dialog polls its progress

### Requirement: Check again of a stopped setup
"Check again" in the Install step SHALL resume a stopped setup with the same
request.

#### Scenario: Check again
- **WHEN** the user presses "Check again"
- **THEN** Desktop resumes the setup and shows the progress of the answer

### Requirement: Tools that selections install
Tool selections SHALL install Git and optional `gh`, plus what each selected
agent needs (`agent-install`, "Install of what an agent lacks"): its runtime and
its provider CLI.

#### Scenario: A selected agent
- **WHEN** the user selects an agent
- **THEN** setup installs its runtime and provider CLI

### Requirement: Override of a user-configured command
User-configured commands SHALL override registry IDs.

#### Scenario: A configured command
- **WHEN** an agent has a user-configured command
- **THEN** the registry ID does not give its install

### Requirement: Guidance for a user-configured command
A user-configured command SHALL receive manual installation guidance.

#### Scenario: A custom tool
- **WHEN** a setup selects a configured command
- **THEN** setup reports guidance and runs no install command

### Requirement: Guidance for an agent with no generated command
An agent that is not installed on the source daemon, or that has no kind for the
worker, SHALL receive guidance without generated commands.

#### Scenario: An agent with no kind for the worker
- **WHEN** setup selects it
- **THEN** it gets guidance and no generated command

### Requirement: Prefix of the provider CLIs
npm SHALL install the provider CLIs in the `.local` prefix of the worker user.

#### Scenario: A provider CLI
- **WHEN** setup installs it
- **THEN** npm uses the `.local` prefix

### Requirement: Verification of the provider CLIs
Setup SHALL verify the provider CLIs with `npm list --global` in that prefix
after installation and during retries.

#### Scenario: A retry
- **WHEN** a setup is retried
- **THEN** it verifies the CLIs again

### Requirement: Install of Git and gh
A missing Git or `gh` SHALL use existing user-owned Homebrew without
administrator commands.

#### Scenario: Missing gh
- **WHEN** the worker has Homebrew and no `gh`
- **THEN** Homebrew installs it

### Requirement: No installation path
Without those installation paths, progress SHALL report the prerequisite.

#### Scenario: No Homebrew for Git
- **WHEN** Git is missing and there is no Homebrew
- **THEN** progress reports it

### Requirement: Setup with no installation path
Without those installation paths, the setup SHALL remain incomplete.

#### Scenario: No Homebrew for Git
- **WHEN** Git is missing and there is no Homebrew
- **THEN** the setup stays incomplete

### Requirement: Credential references
Credential references SHALL accept `codex`, `github`, `claude`, `opencode`, and
`ssh`.

#### Scenario: Known references
- **WHEN** a request names one of these
- **THEN** it is accepted

### Requirement: Unknown credential reference
Unknown references SHALL be refused before persistence.

#### Scenario: An unknown reference
- **WHEN** a request names another reference
- **THEN** it is refused and no operation is saved

### Requirement: Supported credential transfers
Only selected `codex` and `github` transfers SHALL be supported.

#### Scenario: The sign-in list
- **WHEN** a client reads `sign_ins`
- **THEN** only `codex` and `github` have `copy_supported`

#### Scenario: Sign-in choices in Desktop
- **WHEN** the user selects agents and tools in Desktop
- **THEN** Desktop asks one sign-in choice for each needed sign-in
- **AND** it copies a sign-in only where the inspection permits it

### Requirement: Codex credential transfer
Codex SHALL use `.codex/auth.json` of the source native home, transferred
atomically with mode 0600.

#### Scenario: A Codex transfer
- **WHEN** the user selects `codex`
- **THEN** the worker file has mode 0600

### Requirement: GitHub credential transfer
GitHub SHALL use `gh auth token --hostname github.com` and remote `gh auth login
--with-token` through SSH stdin.

#### Scenario: A GitHub transfer
- **WHEN** the user selects `github`
- **THEN** the token goes through SSH stdin

### Requirement: No credential values in outputs
Command arguments, progress, persisted descriptions, and responses SHALL contain
no transferred credential values.

#### Scenario: A transfer
- **WHEN** a credential is transferred
- **THEN** no argument, progress line, record or response holds it

### Requirement: Unsupported credential reference
Other references SHALL report unsupported transfer and separate worker login.

#### Scenario: A claude reference
- **WHEN** a request selects `claude`
- **THEN** the step reports that the transfer is unsupported and asks for a
  login on the worker

### Requirement: Retry of a successful transfer
Successful transfers SHALL survive retries without another source read or write.

#### Scenario: A retry
- **WHEN** a transfer succeeded and the setup is retried
- **THEN** the transfer does not run again

### Requirement: GitHub authentication of selected tooling
Selected GitHub tooling SHALL require successful `gh auth status` and `gh auth
setup-git` for github.com.

#### Scenario: Selected GitHub
- **WHEN** the user selects GitHub tooling
- **THEN** setup is incomplete until both succeed

### Requirement: Provider CLI of the Codex and Claude agents
The prepare step of the Codex and Claude agents SHALL install their provider
CLIs.

#### Scenario: A Codex agent
- **WHEN** setup prepares it
- **THEN** its provider CLI is installed

### Requirement: Provider authentication check
The sign-in check of the Codex and Claude agents SHALL require successful
provider authentication status.

#### Scenario: A provider that is not signed in
- **WHEN** the status of the provider fails
- **THEN** the check fails

### Requirement: Unsupported authentication checks
Other agent authentication checks SHALL remain unsupported.

#### Scenario: Another agent
- **WHEN** setup selects an agent with no sign-in check
- **THEN** the check of that agent is unsupported

### Requirement: Setup with an unsupported authentication check
An unsupported agent authentication check SHALL leave setup incomplete with
worker login guidance.

#### Scenario: Another agent
- **WHEN** setup selects an agent with no sign-in check
- **THEN** setup is incomplete with login guidance

### Requirement: Checks again on a retry
Retries SHALL check required tools and authentication again, except a skipped
check.

#### Scenario: A retry
- **WHEN** a setup is retried
- **THEN** the required tools and sign-ins are checked again

### Requirement: Daemon health and tool setup
Daemon health alone SHALL NOT complete selected tool setup.

#### Scenario: A healthy daemon with a failed tool
- **WHEN** the daemon is healthy and a selected tool failed
- **THEN** the setup is not complete

### Requirement: Values of HostColor
`HostColor` SHALL have the snake_case values `red`, `orange`, `amber`, `green`,
`teal`, `blue`, `violet`, and `pink`.

#### Scenario: A colour value
- **WHEN** a client sets the colour `teal`
- **THEN** the daemon accepts it

### Requirement: Colour of a host
`HostDto.color` SHALL be the selected value or null. Null means no override; the
daemon computes no default.

#### Scenario: A host with no colour
- **WHEN** a client reads a host with no selected colour
- **THEN** `color` is null

### Requirement: Icon of a host
`HostDto.icon` and `FleetHostDto.icon` SHALL carry the selected Lucide name or
null.

#### Scenario: A selected icon
- **WHEN** a host has an icon
- **THEN** the host row and the fleet row carry its name

### Requirement: Form of an icon name
The daemon SHALL accept 1 to 64 ASCII characters in segments of lowercase
letters or digits separated by single hyphens. It has no Lucide catalog.

#### Scenario: A double hyphen
- **WHEN** a client sets the icon `a--b`
- **THEN** it is refused

#### Scenario: A name no catalog has
- **WHEN** a client sets a well-formed name that Lucide does not have
- **THEN** it is accepted

### Requirement: Colour and icon in events
Every `host_updated` event SHALL carry the colour and icon, including local load
samples.

#### Scenario: A load sample of local
- **WHEN** a load sample publishes `local`
- **THEN** the event has its colour

### Requirement: Colour and icon after setup
Setup SHALL keep the colour and the icon when it registers an existing host.

#### Scenario: Setup of a coloured host
- **WHEN** setup registers a host that has a colour
- **THEN** the colour and the icon stay

### Requirement: Host creation route
`POST /v1/hosts` SHALL accept `{name, endpoint, remote?, color?, icon?}` and
return 201 with the full `HostDto`.

#### Scenario: A new host
- **WHEN** a client posts a name and an endpoint
- **THEN** the answer is 201 with the `HostDto`

### Requirement: Storage of a new host
The daemon SHALL persist a new host immediately.

#### Scenario: A new host
- **WHEN** a client adds a host
- **THEN** it is stored

### Requirement: Start of an added host
The daemon SHALL start a new host immediately.

#### Scenario: A new host
- **WHEN** a client adds a host
- **THEN** its connection starts

### Requirement: Invalid host request
Invalid names or addresses SHALL return 400 with the field named.

#### Scenario: An invalid endpoint
- **WHEN** a client posts a bad endpoint
- **THEN** the answer is 400 and names the field

### Requirement: Existing host name
A creation with an existing name SHALL return 409.

#### Scenario: A duplicate
- **WHEN** a client posts the name of a host that exists
- **THEN** the answer is 409

### Requirement: Host change route
`PATCH /v1/hosts/{name}` SHALL accept `{endpoint?, remote?, color?, icon?}` and
return 200 with the full `HostDto`.

#### Scenario: A change
- **WHEN** a client patches a host
- **THEN** the answer is 200 with the `HostDto`

### Requirement: Present fields of a change
Present fields of a host change SHALL replace stored values.

#### Scenario: A new colour
- **WHEN** a client patches `color`
- **THEN** the stored colour is the new one

### Requirement: Null fields of a change
A null in a host change SHALL clear `remote`, `color` or `icon`.

#### Scenario: A null colour
- **WHEN** a client patches `color` with null
- **THEN** the colour is cleared

### Requirement: Omitted fields of a change
Omitted fields of a host change SHALL keep their values.

#### Scenario: An omitted icon
- **WHEN** a client patches only `color`
- **THEN** the icon stays

### Requirement: Connection change
Endpoint or remote changes SHALL stop the old connection and start its
replacement.

#### Scenario: A new remote
- **WHEN** a client changes `remote`
- **THEN** the forward is replaced and the colour stays

#### Scenario: A new endpoint
- **WHEN** a client changes the endpoint of a host
- **THEN** the old health checks stop

### Requirement: Colour and icon change
Colour and icon changes SHALL keep the connection.

#### Scenario: A new colour
- **WHEN** a client changes only `color`
- **THEN** the connection stays up

### Requirement: Fields that local accepts
For `local`, only `color` and `icon` SHALL be accepted. The refusal for
connection fields names both.

#### Scenario: An endpoint on local
- **WHEN** a client patches `endpoint` on `local`, also with null
- **THEN** it is refused and the refusal names `color` and `icon`

### Requirement: Host removal route
`DELETE /v1/hosts/{name}` SHALL remove the database row.

#### Scenario: A removal
- **WHEN** a client deletes a host
- **THEN** its row is gone

### Requirement: End of the work of a removed host
`DELETE /v1/hosts/{name}` SHALL stop forwarding, health checks, and sync.

#### Scenario: A removal
- **WHEN** a client deletes an `ssh` host
- **THEN** its forward and checks end

### Requirement: Answer of a removal
`DELETE /v1/hosts/{name}` SHALL return 204 with no body.

#### Scenario: A removal
- **WHEN** a client deletes a host
- **THEN** the answer is 204 with no body

### Requirement: Remote daemon after a removal
A removal of a host SHALL leave the remote daemon untouched.

#### Scenario: A removal
- **WHEN** a client deletes a host
- **THEN** the daemon on it goes on

### Requirement: Removal of local
A removal of `local` SHALL return 400.

#### Scenario: Local
- **WHEN** a client deletes `local`
- **THEN** the answer is 400

### Requirement: Change of an unknown host
A PATCH for an unknown name SHALL return 404 with code `unknown_host`.

#### Scenario: An unknown name
- **WHEN** a client patches a name that no host has
- **THEN** the answer is 404 `unknown_host`

### Requirement: Removal of an unknown host
A DELETE for an unknown name SHALL return 404 with code `unknown_host`.

#### Scenario: An unknown name
- **WHEN** a client deletes a name that no host has
- **THEN** the answer is 404 `unknown_host`

### Requirement: Source of host changes in the UI
The UI SHALL accept host changes and deletions only from the `local` event
stream.

#### Scenario: A deletion from another stream
- **WHEN** a host stream other than `local` reports a deletion
- **THEN** the UI does not remove the host

### Requirement: Removal of a host in the UI
A deletion SHALL remove the cached host row.

#### Scenario: A deletion on local
- **WHEN** `local` reports `host_deleted`
- **THEN** the UI removes the row of the host

### Requirement: Stream of a deleted host
A deletion of a host SHALL close its stream.

#### Scenario: A deletion on local
- **WHEN** `local` reports `host_deleted`
- **THEN** the UI closes the stream of the host

### Requirement: Cached data of a deleted host
A deletion of a host SHALL drop the cached data of that host.

#### Scenario: A deletion on local
- **WHEN** `local` reports `host_deleted`
- **THEN** the UI removes its cache

### Requirement: No sync of host configuration
Host configuration, colours and icons SHALL never enter catalog sync.

#### Scenario: A coloured host
- **WHEN** the catalog sync runs
- **THEN** it sends no host, colour or icon

### Requirement: Host add command
`ariadne host add` SHALL call the host creation route (see "Host creation
route") on the local daemon (`command-line-interface`, "Host add", "Colors of a
host", "Daemon errors of host commands", "Daemon of host writes").

#### Scenario: An add
- **WHEN** the user runs `ariadne host add`
- **THEN** the CLI posts the host and prints its row

### Requirement: Host edit command
`ariadne host edit` SHALL call the host change route (see "Host change route")
on the local daemon (`command-line-interface`, "Host edit", "Colors of a host",
"Daemon errors of host commands", "Daemon of host writes").

#### Scenario: An edit
- **WHEN** the user edits one field, or gives `null`
- **THEN** the CLI patches only the given fields, and `null` clears

### Requirement: Host rm command
`ariadne host rm` SHALL call the host removal route (see "Host removal route")
on the local daemon (`command-line-interface`, "Host removal", "Daemon errors of
host commands", "Daemon of host writes").

#### Scenario: A removal
- **WHEN** the user runs `ariadne host rm`
- **THEN** the CLI deletes the host and prints its name

### Requirement: Repository map of a setup
Repository population SHALL extend setup with an optional `repositories` map
from source IDs to worker destinations.

#### Scenario: A selection
- **WHEN** a request maps a source repository to a destination
- **THEN** the setup accepts it

#### Scenario: An unsafe destination
- **WHEN** a destination is unsafe
- **THEN** the request is refused before setup starts

### Requirement: Form of a repository destination
Destinations SHALL accept absolute paths or `~/` paths resolved against the
probed worker home.

#### Scenario: A home path
- **WHEN** a destination is `~/workspace/app`
- **THEN** it resolves against the home of the worker

### Requirement: Proposed destination in Desktop
Desktop SHALL propose `~/workspace/<repository>` as the destination.

#### Scenario: A selection in the dialog
- **WHEN** the user selects a repository
- **THEN** Desktop proposes its destination

### Requirement: Change of a proposed destination
Desktop SHALL permit each destination to change.

#### Scenario: A selection in the dialog
- **WHEN** the user selects a repository
- **THEN** Desktop lets the user edit it

### Requirement: Content of a setup clone
Setup SHALL clone Git remote history without source edits or untracked files.

#### Scenario: A dirty source checkout
- **WHEN** the source has an uncommitted edit
- **THEN** the clone has committed files only

### Requirement: Reuse of a registered checkout
Reuse of a registered checkout SHALL follow the repository match (see "Forge
repository match"), including base branch preference and preservation of worker
paths.

#### Scenario: An existing worker checkout
- **WHEN** the worker has a registered checkout of the repository
- **THEN** setup reuses it

### Requirement: Progress of a repository selection
Each repository selection SHALL record `clone:<id>` and `repository:<id>`
progress.

#### Scenario: One selection
- **WHEN** setup handles a repository
- **THEN** its progress has both steps

### Requirement: Titles of repository steps
The titles of the repository steps SHALL name the repository as Desktop does, by
its forge name or its folder, not by its id.

#### Scenario: A forge repository
- **WHEN** a client reads the step title
- **THEN** it has the forge name

### Requirement: Repository names in a review
Review SHALL name a repository the same way as the step titles.

#### Scenario: A review
- **WHEN** a review lists a repository
- **THEN** it names it by its forge name or folder

### Requirement: Known hosts of an SSH remote
For an SSH remote, setup SHALL copy the `known_hosts` lines that the `ssh` of
this machine trusts for the Git host to `~/.ssh/known_hosts` of the worker,
unless the worker already knows that host.

#### Scenario: A host the worker does not know
- **WHEN** setup clones an SSH remote
- **THEN** the worker gets the key of this machine

### Requirement: Append to known hosts
An append of keys SHALL preserve existing entries, including a last line without
a newline.

#### Scenario: No final newline
- **WHEN** the worker `known_hosts` ends with no newline
- **THEN** the old last entry stays whole

### Requirement: Host key errors
Host-key errors SHALL NOT assume that this machine has no trusted key.

#### Scenario: An untrusted host key
- **WHEN** the clone fails on a host key
- **THEN** the error does not say that this machine has no key

### Requirement: Incomplete setup on repository failures
Missing remotes, worker authentication failures, and inaccessible destinations
SHALL leave setup incomplete.

#### Scenario: A missing remote
- **WHEN** a source repository has no remote
- **THEN** the step fails and setup is incomplete

#### Scenario: An authentication challenge
- **WHEN** the worker gets an HTTP authentication challenge
- **THEN** the clone fails

### Requirement: Cause of a failed setup clone
A failed clone SHALL name its cause: an existing destination, missing Git, an
untrusted host key with the command that checks it, refused authentication, or a
missing branch.

#### Scenario: An untrusted host key
- **WHEN** the host key is not trusted
- **THEN** the error gives the command that checks it

#### Scenario: A failed clone
- **WHEN** a clone fails
- **THEN** the message reads as its cause

### Requirement: Remote in a failed clone message
A failed clone message SHALL name the host of the remote, never its URL or the
output of Git.

#### Scenario: A URL with credentials
- **WHEN** a clone of such a URL fails
- **THEN** the message shows no credential

### Requirement: Unrelated destination directory
Setup SHALL refuse unrelated existing destination directories.

#### Scenario: A directory with other content
- **WHEN** the destination holds other content
- **THEN** setup refuses it and preserves it

#### Scenario: An empty directory
- **WHEN** the destination is an empty directory
- **THEN** setup preserves it and refuses it

### Requirement: Checkpoints of repositories
Completed clone and registration checkpoints SHALL survive retries.

#### Scenario: A retry after a clone
- **WHEN** a clone succeeded and the registration failed
- **THEN** the retry does not clone again

### Requirement: Sync on a setup registration
Registration of a setup repository SHALL invoke the normal host synchronization
for settings and learned permissions.

#### Scenario: A registered repository
- **WHEN** setup registers it
- **THEN** the host takes its settings and learned permissions

### Requirement: Later repository through the sync
The sync SHALL register later repositories with its clone of a missing
repository (see "Clone of a missing repository").

#### Scenario: A new local repository
- **WHEN** a repository is created while the host is `ready`
- **THEN** the sync clones and registers it

### Requirement: No move of existing checkouts
Movement of existing checkouts SHALL remain outside scope.

#### Scenario: A checkout in another place
- **WHEN** the worker has a checkout at another path
- **THEN** setup does not move it

### Requirement: Portable settings push
Each ready host SHALL receive portable daemon settings through `PUT
/v1/config/sync`.

#### Scenario: A ready host
- **WHEN** a host is `ready`
- **THEN** it takes the portable settings

### Requirement: Read of the portable configuration
`GET /v1/config/sync` SHALL return `ConfigSyncDto`, with `state`, `error`, and
`configuration`.

#### Scenario: A read
- **WHEN** a client reads `GET /v1/config/sync`
- **THEN** the answer has these three fields

### Requirement: Portable fields
The portable fields SHALL be these:

```
delete_merged_branches
delete_merged_worktrees
auto_switch
exhausted_patterns
log_filter
the three telemetry_*_days values
acp_registry_url
acp_agents
explicitly stored agent_flags
ai_failure_diagnosis
```

#### Scenario: A change of a portable field
- **WHEN** the source changes a cleanup policy or an agent flag
- **THEN** the worker takes it with no change of its paths

### Requirement: Live failure diagnosis
The host SHALL apply `ai_failure_diagnosis` live: its next failed session reads
the pushed value, with no restart.

#### Scenario: A pushed value
- **WHEN** the source turns diagnosis on
- **THEN** the next failed session of the host uses it

### Requirement: Absent failure diagnosis
A portable body without `ai_failure_diagnosis` SHALL read as `false`.

#### Scenario: No field
- **WHEN** a body has no `ai_failure_diagnosis`
- **THEN** the value is `false`

### Requirement: Source defaults
Source defaults SHALL participate in the portable settings.

#### Scenario: A default value
- **WHEN** the source keeps a default
- **THEN** the worker gets the default of the source

### Requirement: Worker-only agents
Worker-only agents SHALL remain.

#### Scenario: A worker-only agent
- **WHEN** the source pushes its settings
- **THEN** the agent that only the worker has stays

### Requirement: Worker-only flag entries
Worker-only flag entries SHALL remain.

#### Scenario: A worker-only flag list
- **WHEN** the worker has a flag list that the source lacks
- **THEN** it stays

### Requirement: Worker-local settings
Paths, listeners, origins, webhook addresses, hardware choices, sleep
prevention, executable locations, hosts, and other settings SHALL remain those
of the worker.

#### Scenario: A push
- **WHEN** the source pushes its settings
- **THEN** the paths and listeners of the worker do not change

### Requirement: Skipped custom agents apart from registry agents
`skipped_agents` is about custom agents. The host SHALL report a registry agent
apart from it (`agent-install`, "Status route of a set", "Status in the host
sync").

#### Scenario: A registry agent that does not install
- **WHEN** the host cannot use a registry agent
- **THEN** it is not in `skipped_agents`

### Requirement: Match of custom agents
Custom agents SHALL match by identifier.

#### Scenario: Same identifier
- **WHEN** source and worker have a custom agent with one identifier
- **THEN** they are the same agent

### Requirement: Precedence of a worker command
An existing worker command SHALL take precedence over the source command, by
identifier. A worker command configured in `config.toml` keeps that precedence.

#### Scenario: A worker command
- **WHEN** the worker has its own command for an agent of the source
- **THEN** the worker command stays after the source update

### Requirement: Skip of an agent with no command
Without a mapping, the worker SHALL skip an agent whose command is absent from
its PATH.

#### Scenario: A missing command
- **WHEN** the source agent command is not on the worker PATH
- **THEN** the worker skips the agent

### Requirement: Report of skipped agents
The worker SHALL report the identifier and command of each skipped agent in
`skipped_agents`.

#### Scenario: A skipped agent
- **WHEN** an agent is skipped
- **THEN** `skipped_agents` has its identifier and command

### Requirement: Skipped report after a restart
The report of skipped agents SHALL survive a worker restart.

#### Scenario: A restart of the worker
- **WHEN** the worker restarts
- **THEN** the report is still there

### Requirement: Settings beside a skipped agent
The worker SHALL apply the other settings when it skips an agent.

#### Scenario: One agent is missing
- **WHEN** an agent is skipped
- **THEN** the other settings apply

### Requirement: Copy of the skipped report
The source SHALL copy the report of skipped agents to the host sync.

#### Scenario: A skipped agent
- **WHEN** the worker reports it
- **THEN** the sync of the host shows it

### Requirement: Accept of an installed command
A later push SHALL accept an installed command.

#### Scenario: The command is installed
- **WHEN** the user installs the command and a push runs
- **THEN** the agent is accepted

### Requirement: Clear of a skipped agent report
A later push that accepts an installed command SHALL clear the report.

#### Scenario: The command is installed
- **WHEN** the user installs the command and a push runs
- **THEN** the report is empty

### Requirement: Explicit paths in commands
Explicit filesystem paths in commands or arguments SHALL require a worker
mapping and otherwise fail synchronization. These are absolute paths, `~/`,
`./`, `../`, and Windows paths.

#### Scenario: A source path with no mapping
- **WHEN** a source command names `/opt/tool`
- **THEN** synchronization fails and no setting is applied

### Requirement: Other slash tokens
Other slash tokens SHALL remain portable, including provider/model identifiers
and scoped package names.

#### Scenario: A model identifier
- **WHEN** an argument is a `provider/model` identifier
- **THEN** it is portable

#### Scenario: A scoped package
- **WHEN** an argument is a scoped npx package
- **THEN** it is portable

### Requirement: Path-bearing flags
Path-bearing flags SHALL fail instead of a silent install of unusable source
paths.

#### Scenario: A flag with a path
- **WHEN** a flag holds a source path
- **THEN** synchronization fails

### Requirement: Matching flag lists
Matching portable flag lists SHALL take the source list.

#### Scenario: A matching agent
- **WHEN** source and worker have flags for one agent
- **THEN** the worker takes the source list

### Requirement: File of accepted settings
The worker SHALL save accepted settings in `portable-config.json` under its own
home.

#### Scenario: A push
- **WHEN** the worker accepts settings
- **THEN** its home has `portable-config.json`

### Requirement: Overlay at startup
Startup SHALL overlay the accepted settings without a rewrite of `config.toml`
or a change of worker locations.

#### Scenario: A restart of the worker
- **WHEN** the worker restarts
- **THEN** the settings are back and `config.toml` is unchanged

### Requirement: Live update of policies
Cleanup policies SHALL update live.

#### Scenario: A new cleanup policy
- **WHEN** the source changes a cleanup policy
- **THEN** the worker applies it with no restart

### Requirement: Live update of model switching
Model switching SHALL update live.

#### Scenario: A switching change
- **WHEN** the source changes `exhausted_patterns`
- **THEN** a running runtime classifies errors with them

### Requirement: Live update of logging
Logging SHALL update live.

#### Scenario: A new logging filter
- **WHEN** the source changes `log_filter`
- **THEN** the filter changes with no restart

### Requirement: Live update of retention
Retention SHALL update live.

#### Scenario: A retention change
- **WHEN** the source changes a retention setting
- **THEN** the worker applies it with no restart

### Requirement: Cutoffs of retention jobs
Existing retention jobs SHALL use the updated cutoffs on their next pass.

#### Scenario: A new retention
- **WHEN** the source changes a retention value
- **THEN** the next pass of a running job uses it

### Requirement: Precedence of RUST_LOG
`RUST_LOG` SHALL keep precedence over the synchronized logging filter.

#### Scenario: A worker with RUST_LOG
- **WHEN** the worker has `RUST_LOG` set
- **THEN** it wins over the pushed filter

### Requirement: Registry changes and restarts
Registry additions SHALL require an idle restart.

#### Scenario: A new registry entry
- **WHEN** a push adds a registry agent
- **THEN** the worker restarts when it is idle

### Requirement: Index changes and restarts
Index changes SHALL require an idle restart.

#### Scenario: An index change
- **WHEN** a push changes the registry index
- **THEN** the worker restarts when it is idle

### Requirement: Snapshot of admitted tasks
Maintenance SHALL snapshot the admitted tasks under the same lock that guards
admission.

#### Scenario: Maintenance starts
- **WHEN** maintenance starts
- **THEN** each task is admitted before the snapshot or held

### Requirement: Admitted tasks during maintenance
Admitted tasks SHALL continue through all remaining columns, including review
and CI waits. Existing tasks can finish every column.

#### Scenario: A task in review
- **WHEN** maintenance starts while a task is in review
- **THEN** it goes on to its end

### Requirement: New tasks during maintenance
New tasks SHALL remain queued.

#### Scenario: A new task
- **WHEN** a task is made during maintenance
- **THEN** it stays queued

### Requirement: New review and babysit operations
New review and babysit operations SHALL receive a maintenance conflict.

#### Scenario: A new review
- **WHEN** a user asks for a review during maintenance
- **THEN** the answer is a maintenance conflict

### Requirement: Existing operations during maintenance
Maintenance SHALL let existing operations and their coordinating sessions
continue.

#### Scenario: A running review
- **WHEN** maintenance starts during a review
- **THEN** the review goes on

### Requirement: Wait before process replacement
The worker SHALL wait for admitted tasks and active turns before it replaces its
process. A task that waits for its subtasks or for its approval runs no agent
(see "Tasks that are not active"), and SHALL NOT hold the drain. Each subtask of
it that runs holds the drain, and so does each active turn.

#### Scenario: A turn in flight
- **WHEN** a turn runs
- **THEN** the worker does not replace its process yet

#### Scenario: A parent with a queued subtask
- **GIVEN** a parent that waits for its subtasks, with one subtask that
  maintenance keeps queued and none that runs
- **WHEN** no turn is active
- **THEN** the drain is ready

#### Scenario: A parent with a running subtask
- **GIVEN** a parent that waits for its subtasks
- **WHEN** maintenance starts while one of its subtasks is `in_progress`
- **THEN** the worker waits for that subtask

#### Scenario: A task at its approval
- **GIVEN** a task that waits on an `approved` gate
- **WHEN** maintenance starts and no turn is active
- **THEN** the drain is ready

### Requirement: Sessions that hold the drain
A session SHALL hold the drain while it is starting, or while its runtime owes a
turn.

#### Scenario: A startup prompt not yet sent
- **WHEN** a session has a startup prompt that is not sent
- **THEN** maintenance waits

### Requirement: Start of an owed turn
The runtime SHALL owe a turn from a startup prompt that it accepts or a turn
that it starts.

#### Scenario: An accepted prompt
- **WHEN** the runtime accepts a startup prompt
- **THEN** it owes a turn

### Requirement: End of an owed turn
The runtime SHALL owe the turn until the `stop` and usage of the turn are
written, or until the launch fails.

#### Scenario: A turn that ends
- **WHEN** the `stop` and the usage are written
- **THEN** the turn no longer holds the drain

#### Scenario: A failed launch
- **WHEN** the launch fails
- **THEN** no turn is owed

### Requirement: Session row and the drain
The session row SHALL NOT decide the drain: it reads `running` from the start of
the agent on (`scheduler-attention-and-watchdogs`, "Turn in flight").

#### Scenario: A running row between turns
- **WHEN** a session row reads `running` and no turn is owed
- **THEN** maintenance does not wait for it

### Requirement: Resumed agent with no prompt
An agent resumed by hand with no prompt is between turns, and SHALL NOT hold the
drain.

#### Scenario: A resume by hand
- **WHEN** an agent is resumed by hand between turns
- **THEN** maintenance does not wait for it

### Requirement: Workers that replace their process
Process replacement SHALL support directly launched macOS and Linux workers.

#### Scenario: A worker launched directly
- **WHEN** maintenance replaces its process
- **THEN** the worker restarts

### Requirement: Preserved process state
Process replacement SHALL preserve the PID, inherited environment, and service
supervision for installed workers.

#### Scenario: An installed worker
- **WHEN** its process is replaced
- **THEN** the PID stays and the service still supervises it

### Requirement: Event streams and replacement
Open event streams SHALL NOT delay replacement.

#### Scenario: An open event stream
- **WHEN** an idle worker with an open event stream replaces itself
- **THEN** it restarts

### Requirement: Forward guards at replacement
SSH forward guards SHALL close their process groups when replacement closes the
lifetime pipe of the daemon.

#### Scenario: A replacement with forwards
- **WHEN** the daemon replaces its process
- **THEN** the forward process groups close

### Requirement: Pending restart state
Host synchronization SHALL report `pending_restart` while registry changes wait
for maintenance.

#### Scenario: A registry change on a busy worker
- **WHEN** the change waits for admitted tasks
- **THEN** the sync state is `pending_restart`

### Requirement: Scheduling after a replacement
A successful replacement SHALL restore normal scheduling.

#### Scenario: A good restart
- **WHEN** the replacement succeeds
- **THEN** new tasks are admitted again

### Requirement: Sync state after a replacement
A successful replacement SHALL report `in_sync`.

#### Scenario: A good restart
- **WHEN** the replacement succeeds
- **THEN** the host is `in_sync`

### Requirement: Failed replacement
A replacement failure SHALL report `failed` with its reason.

#### Scenario: A failed restart
- **WHEN** the replacement fails
- **THEN** the sync state is `failed` with the reason

### Requirement: Admission after a failed replacement
A replacement failure SHALL restore admission.

#### Scenario: A failed restart
- **WHEN** the replacement fails
- **THEN** the worker stays available and takes tasks

### Requirement: Retry of maintenance
A later configuration transfer SHALL retry maintenance.

#### Scenario: A second push
- **WHEN** a replacement failed and a later configuration transfer arrives
- **THEN** maintenance runs again

### Requirement: Pending restart in the CLI and desktop
CLI and desktop SHALL expose the state and error.

#### Scenario: A pending restart
- **WHEN** a host is `pending_restart`
- **THEN** the CLI listing and the desktop show it

### Requirement: Sync problems on the desktop
On the desktop, the hosts drop down SHALL be the one place for sync problems
(`desktop-app`, "No sync on the screens that write local").

#### Scenario: A failure
- **WHEN** a host has a sync failure
- **THEN** the hosts drop down shows it with its item, message, time and
  attempts

### Requirement: Detection of configuration changes
Host checks SHALL detect source configuration and explicit agent-flag changes.

#### Scenario: A changed flag
- **WHEN** the user changes an agent flag
- **THEN** the next host check pushes the configuration

### Requirement: Retry of configuration failures
Configuration failures SHALL use the existing independent retry queue of failed
pushes (see "Retry of a failed push").

#### Scenario: A refused configuration
- **WHEN** a worker refuses the configuration
- **THEN** it is tried again on its own

### Requirement: Other syncs beside a configuration failure
Configuration failures SHALL NOT block catalog, repository, learned permission,
or AI permission synchronization.

#### Scenario: An unmapped path
- **WHEN** the configuration push fails
- **THEN** the catalogs still reach the worker

### Requirement: Update route
`POST /v1/hosts/{name}/update` SHALL start or retry an explicit update and
return 202 with `SetupDto`.

#### Scenario: An update
- **WHEN** a client posts an update
- **THEN** the answer is 202 with `SetupDto`

### Requirement: Progress of an update
`GET /v1/hosts/{name}/update` SHALL return the durable progress of the update,
or 404 for an unknown update.

#### Scenario: An unknown update
- **WHEN** a client reads an update that does not exist
- **THEN** the answer is 404

### Requirement: Sections of an update request
`UpdateRequest` SHALL accept optional source and tools selections.

#### Scenario: One section
- **WHEN** a request has only the tools selection
- **THEN** it is accepted

### Requirement: Required section of an update request
`UpdateRequest` MUST have at least one of the source and tools sections.

#### Scenario: An empty request
- **WHEN** a request has neither section
- **THEN** it is refused

### Requirement: Kinds of update
Binary-only, tools-only, and combined updates SHALL be supported.

#### Scenario: Tools only
- **WHEN** a request selects tools only
- **THEN** the worker binaries stay

### Requirement: Omitted update source
An omitted source SHALL update no programs.

#### Scenario: No source
- **WHEN** an update has tools and no source
- **THEN** no program changes

### Requirement: Daemon source of an update
An explicit `daemon` source SHALL select the version of this daemon.

#### Scenario: The daemon source
- **WHEN** a request names `daemon` as its source
- **THEN** the worker gets the version of this daemon

### Requirement: SSH address of an update
The worker name SHALL select its saved SSH address and socket.

#### Scenario: An update by name
- **WHEN** the user updates a saved host
- **THEN** the update uses its saved SSH address

### Requirement: No SSH overrides
Update requests SHALL accept no SSH overrides.

#### Scenario: An address in the request
- **WHEN** a request names an SSH address
- **THEN** it is not accepted

### Requirement: Refused update selections
Credentials and repositories SHALL be refused in an update.

#### Scenario: A credential in an update
- **WHEN** a request selects a credential
- **THEN** it is refused

### Requirement: Separate records
Setup records and update records SHALL remain separate.

#### Scenario: An update after a setup
- **WHEN** a host has a setup record and gets an update
- **THEN** both records exist

### Requirement: Active update repeats
Active repeats of an update SHALL return the existing operation.

#### Scenario: A second post
- **WHEN** the same update is posted while it runs
- **THEN** the existing operation is returned

### Requirement: Changed update while running
Changed selections SHALL be refused while an update is running or pending.

#### Scenario: Another selection
- **WHEN** a different selection arrives for a running update
- **THEN** it is refused

### Requirement: Revised selections
Failed or incomplete updates SHALL accept revised selections.

#### Scenario: An invalid source
- **GIVEN** a failed update with an invalid source
- **WHEN** the user changes the source and retries
- **THEN** the retry is accepted

#### Scenario: A tool to remove
- **WHEN** the user removes an unsupported tool and retries
- **THEN** the binaries are not installed again

### Requirement: Checkpoints of unchanged work
Unchanged work SHALL retain its completed checkpoints.

#### Scenario: A retry
- **WHEN** an update is retried with the same selections
- **THEN** the completed steps stay complete

### Requirement: Checkpoints of a changed source
A changed binary source SHALL invalidate binary installation checkpoints.

#### Scenario: Another source
- **WHEN** the retry names another binary source
- **THEN** the binaries are installed again

### Requirement: Removed tool steps
Removed tool steps SHALL disappear.

#### Scenario: A removed tool
- **WHEN** the retry drops a tool
- **THEN** its step is gone

### Requirement: New tool steps
New tool steps SHALL start incomplete.

#### Scenario: An added tool
- **WHEN** the retry adds a tool
- **THEN** its step is incomplete

### Requirement: Request after completion
A new request after completion SHALL start another update.

#### Scenario: A second update
- **WHEN** an update is complete and a request arrives
- **THEN** a new update starts

### Requirement: Reuse of setup parts in updates
Updates SHALL reuse binary compatibility checks, release verification,
installation, service restart, and health checks from setup.

#### Scenario: A binary update
- **WHEN** an update replaces binaries
- **THEN** it runs these setup steps

### Requirement: Source build in an update
An explicit `daemon` source on a source daemon SHALL use the source build (see
"Archive of a source build"), before maintenance.

#### Scenario: A source daemon update
- **WHEN** a source daemon updates a worker
- **THEN** the build ends before maintenance is held

### Requirement: Drain before an update install
Before installation, the worker SHALL close admission.

#### Scenario: A busy worker
- **WHEN** an update reaches installation
- **THEN** the worker admits no new work

### Requirement: Wait before an update install
Before installation, the worker SHALL wait for admitted tasks and active
sessions.

#### Scenario: A busy worker
- **WHEN** an update reaches installation
- **THEN** it waits for the admitted tasks and sessions

### Requirement: Maintenance status
`GET /v1/maintenance` SHALL report the explicit hold and drain status.

#### Scenario: A hold
- **WHEN** a client reads `GET /v1/maintenance`
- **THEN** it shows the hold and the drain

### Requirement: Maintenance hold
`POST /v1/maintenance` with `active` true SHALL acquire this hold.

#### Scenario: A drain
- **WHEN** a client posts `active` true on a busy worker
- **THEN** the worker takes the hold

### Requirement: Ready report of a maintenance hold
`POST /v1/maintenance` with `active` true SHALL report ready after draining.

#### Scenario: A drain
- **WHEN** a client posts `active` true on a busy worker
- **THEN** the answer reports ready when the work is done

### Requirement: Maintenance command
The internal CLI daemon maintenance command SHALL read the status.

#### Scenario: A read
- **WHEN** the command runs with no option
- **THEN** it prints the status

### Requirement: Maintenance hold change
The `--active true` or `false` option of the maintenance command SHALL change
the hold.

#### Scenario: A release
- **WHEN** the command runs with `--active false`
- **THEN** the hold is released

### Requirement: Updates through the worker CLI
Updates SHALL use the worker CLI for maintenance requests, without curl.

#### Scenario: An update
- **WHEN** it holds maintenance on the worker
- **THEN** it runs the worker CLI and no curl

### Requirement: Hold across a restart
The hold SHALL survive a worker restart in `worker-maintenance.json`.

#### Scenario: A restart under a hold
- **WHEN** the worker restarts
- **THEN** it is still held

### Requirement: Sync and the hold
Automatic configuration synchronization SHALL NOT release the hold.

#### Scenario: A push during an update
- **WHEN** a configuration push arrives under a hold
- **THEN** the hold stays

### Requirement: Sync and program upgrades
Automatic configuration synchronization SHALL NOT upgrade programs.

#### Scenario: A push
- **WHEN** a configuration push arrives
- **THEN** no program changes

### Requirement: Upgrade only in an explicit update
Selected tools SHALL upgrade only during an explicit update.

#### Scenario: A retry of a setup
- **WHEN** a setup is retried
- **THEN** no tool is upgraded

### Requirement: npm reinstall of provider CLIs
npm SHALL reinstall the provider CLIs of the selected agents in the user prefix.

#### Scenario: An agent update
- **WHEN** an update selects an agent
- **THEN** npm reinstalls its provider CLI

### Requirement: Agent packages of an earlier setup
An update SHALL upgrade and remove no ACP agent package that an earlier setup
installed (`agent-install`, "Agent packages of an earlier setup").

#### Scenario: An earlier agent package
- **WHEN** an update runs
- **THEN** the package stays and only the provider CLI is upgraded

### Requirement: Per-step tool failures
Unsupported tools and unavailable user-owned prerequisites SHALL report per-step
failures without administrator commands.

#### Scenario: An unsupported tool
- **WHEN** an update selects one
- **THEN** its step fails and no administrator command runs

### Requirement: Retry of successful tool steps
Successful tool steps SHALL survive retries without another upgrade.

#### Scenario: A retry
- **WHEN** one tool was upgraded and another failed
- **THEN** the upgraded one is not upgraded again

### Requirement: Release after a successful update
After successful service restart and health checks, the update SHALL release
maintenance and restore scheduling.

#### Scenario: A good update
- **WHEN** the health check passes
- **THEN** the hold is released and tasks are admitted

### Requirement: Completed steps of a failed update
Update failures SHALL preserve completed steps.

#### Scenario: A failed step
- **WHEN** an update step fails
- **THEN** the completed steps stay

### Requirement: Primary error of a failed update
Update failures SHALL report the primary error.

#### Scenario: A failed step
- **WHEN** an update step fails
- **THEN** the report has that error

### Requirement: Release after a failed update
After a failure, the controller SHALL check worker health and release
maintenance when the worker is healthy.

#### Scenario: A healthy worker
- **WHEN** an update fails and the worker is healthy
- **THEN** the hold is released

### Requirement: Configuration drain at release
A release of the hold SHALL preserve any pending configuration drain and its
admitted tasks.

#### Scenario: A pending configuration change
- **WHEN** the update releases its hold
- **THEN** the configuration drain goes on with its tasks

### Requirement: Hold after a failed health or release
Failed health checks or release requests SHALL retain maintenance.

#### Scenario: A dead worker
- **WHEN** the health check after a failure fails
- **THEN** the hold stays

### Requirement: Error of a failed release
Failed health checks or release requests SHALL report a separate resume-step
error.

#### Scenario: A failed release
- **WHEN** the release request fails
- **THEN** a separate resume step has the error

### Requirement: Hold on a retry
Retries SHALL reacquire maintenance before they change installed programs.

#### Scenario: A retry
- **WHEN** an update is retried
- **THEN** it holds maintenance before an install

### Requirement: Maintenance status before a transfer
The current worker MUST answer maintenance status before any binary transfer.

#### Scenario: A worker with no maintenance
- **WHEN** the current worker cannot answer the status
- **THEN** no binary is transferred

### Requirement: Maintenance support of staged CLI binaries
Staged replacement CLI binaries MUST support daemon maintenance.

#### Scenario: An old CLI replacement
- **WHEN** the staged CLI lacks the command
- **THEN** the update fails before maintenance

### Requirement: Maintenance protocol of staged daemons
Staged replacement daemons MUST report protocol 1 with `--maintenance-protocol`.

#### Scenario: An old daemon replacement
- **WHEN** the staged daemon does not report protocol 1
- **THEN** the update fails before maintenance

### Requirement: Time of the capability checks
The capability checks SHALL finish before maintenance or installation.

#### Scenario: An update
- **WHEN** the checks run
- **THEN** no hold is taken and nothing is installed until they pass

### Requirement: Unsupported worker or replacement
An unsupported current worker or replacement SHALL receive guidance while
installed binaries remain unchanged.

#### Scenario: An unsupported replacement
- **WHEN** the replacement fails its checks
- **THEN** the guidance shows and the binaries stay

### Requirement: Update commands
The CLI commands `host update NAME --request FILE` and `host update-status NAME`
SHALL use the local daemon.

#### Scenario: An update command
- **WHEN** the user runs `host update` and `host update-status`
- **THEN** both go to the local daemon and show each step and failure

### Requirement: Update button on the desktop
Each host row of the Desktop Hosts screen with a saved setup SHALL offer
"Update", with independent program and tool selections (`desktop-app`, "Machine
actions in a host row").

#### Scenario: Tools alone
- **WHEN** the user selects tools and not programs
- **THEN** Desktop sends tools alone

#### Scenario: Nothing selected
- **WHEN** the user selects nothing
- **THEN** Desktop says why it waits

### Requirement: Saved settings of a desktop update
The desktop update SHALL use the saved SSH settings.

#### Scenario: No name or SSH input
- **WHEN** the user updates a machine
- **THEN** Desktop asks no name and no SSH address

### Requirement: Revised selections after a failed desktop update
The desktop update SHALL permit revised selections after failure.

#### Scenario: A failed update
- **WHEN** an update of the user failed
- **THEN** the user can change the selections and apply them

### Requirement: Steps in both interfaces
Both interfaces SHALL show individual steps and retained failures.

#### Scenario: A failed update
- **WHEN** a step failed
- **THEN** the CLI and Desktop show it

### Requirement: Version route
`GET /v1/hosts/{name}/version` SHALL read release metadata through the saved
connection.

#### Scenario: A version check
- **WHEN** a client reads the version of a host
- **THEN** the daemon reads it through the saved connection

### Requirement: Flow of a release upgrade
Release upgrades SHALL reuse the binary-only update flow.

#### Scenario: A named install
- **WHEN** the user upgrades a release on one host
- **THEN** the request selects binaries only, for that SSH host

### Requirement: Match of an upgrade target
A release upgrade SHALL match the current version, release repository, platform,
binary prefix, and answering process of the target before a transfer.

#### Scenario: A changed installation
- **WHEN** the target changed since it was selected
- **THEN** the upgrade stops before transfer or maintenance

### Requirement: Replacement of release binaries
A release upgrade SHALL replace binaries at the reported managed prefix.

#### Scenario: A managed prefix
- **WHEN** an upgrade runs
- **THEN** the binaries at that prefix are replaced

### Requirement: Service restart of a release upgrade
A release upgrade SHALL restart the existing service.

#### Scenario: A managed prefix
- **WHEN** an upgrade runs
- **THEN** the service restarts

### Requirement: Direct endpoints
Direct endpoints SHALL provide version checks.

#### Scenario: A direct host
- **WHEN** a user upgrades a `direct` host
- **THEN** Ariadne shows its version

### Requirement: Upgrade guidance of a direct host
Direct endpoints SHALL provide manual upgrade guidance.

#### Scenario: A direct host
- **WHEN** a user upgrades a `direct` host
- **THEN** Ariadne shows manual guidance

### Requirement: Release selection
Release selection SHALL follow "Update check report", "Update install" and
"Staging before replacement" in `install-service-and-release`.

#### Scenario: A newer release
- **WHEN** a release upgrade selects a version
- **THEN** it follows these release rules

### Requirement: Inspection route
`POST /v1/hosts/{name}/setup/inspect` SHALL accept only an SSH address.

#### Scenario: An inspection
- **WHEN** a client posts an SSH address
- **THEN** the daemon inspects the machine

### Requirement: Inspection changes nothing
An inspection SHALL change no worker files.

#### Scenario: An inspection
- **WHEN** a client inspects a machine
- **THEN** nothing is installed or registered

### Requirement: Access that inspection requires
Inspection SHALL require an account with configured noninteractive SSH
authentication and host trust.

#### Scenario: A password prompt
- **WHEN** the account needs a password
- **THEN** the inspection fails

### Requirement: Content of an inspection
Inspection SHALL report supported platform targets, command availability,
credential-file presence, and user-service prerequisites.

#### Scenario: A machine
- **WHEN** a client inspects it
- **THEN** the answer has these reports

### Requirement: Provider authentication in inspection
Provider authentication SHALL remain unverified until application, because
provider commands can create files.

#### Scenario: An inspection
- **WHEN** a provider CLI is present
- **THEN** the inspection does not verify its sign-in

### Requirement: Fields of an inspection check
Each inspection check SHALL include an identifier, satisfaction state, missing
capability, resolution, and recheck instructions.

#### Scenario: A missing item
- **WHEN** a check is not satisfied
- **THEN** it says what is missing, how to resolve it and how to recheck

### Requirement: Review route
`POST /v1/hosts/{name}/setup/review` SHALL accept the existing setup request.

#### Scenario: A review
- **WHEN** a client posts a setup request to review
- **THEN** it gets a review

### Requirement: No operation from a review
A review SHALL start no durable operation.

#### Scenario: A review
- **WHEN** a client reviews a request
- **THEN** no setup is saved and the worker does not change

### Requirement: Inspection of a review
Review SHALL use the same inspection result as CLI and Desktop.

#### Scenario: One inspection
- **WHEN** the CLI and Desktop review a machine
- **THEN** both use the same inspection result

### Requirement: Content of a review
A review SHALL list installations, selected transfers, repository destinations,
preserved machine settings, and prerequisites.

#### Scenario: A review with a transfer
- **WHEN** the request selects a credential and a repository
- **THEN** the review lists the transfer and the destination, and its manual
  actions

### Requirement: Executable compatibility in a review
Local executable compatibility SHALL appear before application.

#### Scenario: A local source
- **WHEN** a review checks local binaries
- **THEN** it shows their compatibility before setup

### Requirement: Release verification of a review
Release verification of a review SHALL be as in setup (see "Verification of a
release asset").

#### Scenario: A release source
- **WHEN** a review checks a release source
- **THEN** the release is verified as in setup

### Requirement: No secrets in inspection and review
Credential values and provider command output SHALL never enter inspection or
review responses.

#### Scenario: A response
- **WHEN** a client reads an inspection or a review
- **THEN** it holds no credential value or provider output

### Requirement: Independent actions after prerequisite failures
Setup SHALL continue independent selected tool and credential actions after
prerequisite failures.

#### Scenario: A missing compiler
- **WHEN** a prerequisite is missing
- **THEN** the independent selections still run

### Requirement: Independent repositories after failures
Setup SHALL also continue independent repository selections after clone or
registration failures.

#### Scenario: One clone fails
- **WHEN** two repositories are selected and one clone fails
- **THEN** the other one is cloned

### Requirement: Error of a failed selection
A failed selection SHALL keep its error.

#### Scenario: A failed tool
- **WHEN** a selected tool fails
- **THEN** its step keeps the error

### Requirement: Completion with a failed selection
A failed selection SHALL prevent setup completion.

#### Scenario: A failed tool
- **WHEN** a selected tool fails
- **THEN** the setup is not complete

### Requirement: Registration after a failed selection
A failed selection SHALL prevent initial host registration.

#### Scenario: A failed tool
- **WHEN** a selected tool fails
- **THEN** the host is not registered

### Requirement: Git check without tool selections
Requests without tool selections SHALL check worker Git without an install of
it.

#### Scenario: No tools
- **WHEN** a binary-only setup runs
- **THEN** it checks Git and installs none

### Requirement: Registration without Git
Missing or unusable Git SHALL prevent initial registration.

#### Scenario: No Git
- **WHEN** the worker has no Git
- **THEN** the host is not registered

### Requirement: Git recheck on resume
Resume SHALL recheck Git after manual installation.

#### Scenario: Git installed by hand
- **WHEN** the user installs Git and resumes
- **THEN** setup continues and registers the host

### Requirement: No repeated work after checkpoints
Successful installation and credential checkpoints SHALL prevent repeated work.

#### Scenario: A retry
- **WHEN** installs and transfers succeeded before
- **THEN** they do not run again

### Requirement: Worker-update policy
The explicit worker-update policy SHALL remain unchanged.

#### Scenario: An update
- **WHEN** a user updates a worker
- **THEN** the update rules apply

### Requirement: Resume route
`POST /v1/hosts/{name}/setup/resume` SHALL retry the exact durable request
without new selections.

#### Scenario: A resume
- **WHEN** a client posts a resume of a stopped setup
- **THEN** the saved request runs again

### Requirement: Formats of the setup routes
The existing setup POST and GET routes SHALL retain their request and progress
formats.

#### Scenario: An older client
- **WHEN** it uses the setup routes
- **THEN** the formats are the same

### Requirement: Inspect, review and resume commands
The CLI SHALL provide `host inspect`, `host review`, and `host resume` through
the local settings daemon.

#### Scenario: The commands
- **WHEN** the user runs them
- **THEN** each one uses the local daemon

### Requirement: Host selection of the onboarding commands
These commands SHALL reject other host selections with a worker setup reason and
`--host local` guidance.

#### Scenario: A named host
- **WHEN** the user runs `host inspect` with `--host box`
- **THEN** it refuses and says to use `--host local`

### Requirement: Inspection and review before application
Desktop SHALL require inspection and review before application.

#### Scenario: An install
- **WHEN** the user wants to apply a setup
- **THEN** Desktop first inspects and shows the review

### Requirement: Review after a changed selection
Desktop SHALL review again after a selection changes.

#### Scenario: A changed selection
- **GIVEN** a review in three groups
- **WHEN** the user goes back and changes a selection
- **THEN** Desktop keeps the inputs and reviews again

### Requirement: Saved setups route
`GET /v1/host-setups` SHALL list each saved setup and update as `{ name,
operation, ssh, state, steps, tools }`. `operation` is `setup` or `update`;
`tools` is the saved selection or null.

#### Scenario: A saved setup and update
- **WHEN** a client reads the list
- **THEN** each entry has these fields

### Requirement: No credentials in the saved list
The list of saved setups SHALL hold no credential reference or value.

#### Scenario: A setup with credentials
- **WHEN** a client reads the list
- **THEN** it shows no credential

### Requirement: Poll of the saved list
Clients SHALL poll the list while an operation is `pending` or `running`.

#### Scenario: A running operation
- **WHEN** an operation is `running`
- **THEN** the client reads the list again

### Requirement: Discard of a stopped setup
`DELETE /v1/hosts/{name}/setup` SHALL delete the saved record of a setup in
state `incomplete` or `failed`, and return `204`.

#### Scenario: A failed setup
- **WHEN** a client discards it
- **THEN** the answer is `204` and the record is gone

### Requirement: No worker change on a discard
A discard SHALL contact no worker.

#### Scenario: A discard
- **WHEN** a client discards a setup
- **THEN** the worker is not contacted

### Requirement: Worker files at a discard
A discard SHALL leave every worker file untouched.

#### Scenario: A discard
- **WHEN** a client discards a setup
- **THEN** the worker files are unchanged

### Requirement: Discard of an active or complete setup
A discard of a setup in state `pending`, `running` or `complete` SHALL return
`409` with its state.

#### Scenario: A running setup
- **WHEN** a client discards it
- **THEN** the answer is `409` with `running`

### Requirement: Discard of an unknown name
A discard of an unknown name SHALL return `404`.

#### Scenario: An unknown name
- **WHEN** a client discards a name with no setup
- **THEN** the answer is `404`

### Requirement: Update records stay
Update records SHALL never be discarded.

#### Scenario: An update record
- **WHEN** a client discards the setup of a name
- **THEN** the update record stays

### Requirement: Setup after a discard
A new setup with the same name SHALL then start from its first step.

#### Scenario: A fresh restart
- **WHEN** a setup is discarded and posted again
- **THEN** it starts from its first step

### Requirement: Setups list command
`ariadne host setups` SHALL print the list of saved setups.

#### Scenario: The list
- **WHEN** the user runs `ariadne host setups`
- **THEN** it prints the saved operations

### Requirement: Discard command
`ariadne host discard NAME` SHALL discard one setup.

#### Scenario: One discard
- **WHEN** the user runs `ariadne host discard NAME`
- **THEN** that setup is deleted

### Requirement: Daemon of the saved setup commands
Both saved setup commands SHALL use the local daemon.

#### Scenario: A discard
- **WHEN** the user runs `host discard`
- **THEN** the CLI calls the local daemon

### Requirement: JSON of the saved setup commands
The JSON output of the saved setup commands SHALL use the route DTOs.

#### Scenario: JSON
- **WHEN** the user asks for JSON
- **THEN** the output is the route DTO

### Requirement: Values of SetupGroup
`SetupGroup` SHALL be `ariadne_installs`, `already_present`, `manual`, or
`skipped`. It says who installs an item on the worker.

#### Scenario: A plan item
- **WHEN** a client reads a group
- **THEN** it is one of these values

### Requirement: Item of an agent group
For an agent, the item of a group SHALL be its preparation (`agent-install`,
"Kind of the preparation"), not the agent.

#### Scenario: An agent
- **WHEN** an inspection groups an agent
- **THEN** the group says who prepares it

### Requirement: Skipped group of plan items
Only a progress step SHALL be `skipped` (see "Skip route"). A plan item never
is.

#### Scenario: A plan
- **WHEN** a client reads a review plan
- **THEN** no item is `skipped`

### Requirement: Fields of ManualAction
`ManualAction` SHALL be `{reason, command}`. `reason` is plain words. `command`
is the exact worker command, or null.

#### Scenario: A manual item
- **WHEN** a client reads it
- **THEN** it has a reason and a command or null

### Requirement: No secrets in a manual action
No manual action SHALL contain a credential value or provider command output.

#### Scenario: A failed sign-in
- **WHEN** a manual action describes it
- **THEN** it has no credential value and no output of the provider

### Requirement: Agents of an inspection
`InspectionDto.agents` SHALL list the agents that are installed on this daemon,
then its custom entries (`agent-install`, "Agents of an inspection").

#### Scenario: Installed and custom agents
- **WHEN** a client inspects a machine
- **THEN** the installed agents of the source come before its custom entries

### Requirement: Fields of an inspection agent
Each agent entry of an inspection SHALL have `id`, display `name`,
`on_this_machine`, `group`, `manual`, and `sign_in`.

#### Scenario: An entry
- **WHEN** a client reads an agent entry
- **THEN** it has these fields

### Requirement: Agent on this machine
`on_this_machine` SHALL be true when the agent registry of this daemon reports
the agent ready.

#### Scenario: A ready agent
- **WHEN** the registry reports the agent ready
- **THEN** `on_this_machine` is true

### Requirement: Agent already present
An agent SHALL be `already_present` when the worker has its runtime and its
provider CLI (see "Presence of a provider CLI").

#### Scenario: Runtime and CLI present
- **WHEN** the worker has both
- **THEN** the agent is `already_present`

### Requirement: Agent that Ariadne installs
Else an agent SHALL be `ariadne_installs` when the worker has user-owned
Homebrew, or `curl` for the user-home install of a runtime.

#### Scenario: Homebrew
- **WHEN** the worker lacks the runtime and has Homebrew
- **THEN** the agent is `ariadne_installs`

#### Scenario: Curl
- **WHEN** the worker lacks the runtime and has `curl`
- **THEN** the agent is `ariadne_installs`

### Requirement: Missing provider CLI alone
For a missing provider CLI alone, Node.js and npm SHALL also be sufficient.

#### Scenario: Node and npm with no CLI
- **WHEN** the worker has Node.js and npm and lacks only the provider CLI
- **THEN** the agent is `ariadne_installs`

### Requirement: Output of the presence probe
The presence probe SHALL print only fixed package markers.

#### Scenario: A probe
- **WHEN** setup probes an npm package of the worker
- **THEN** the probe prints only its fixed markers

### Requirement: Manual agent
An agent with no kind for the worker SHALL be `manual`.

#### Scenario: An agent with no kind
- **WHEN** an agent has no kind for the worker
- **THEN** it is `manual`

### Requirement: Group of a configured command
A configured command SHALL be `manual`.

#### Scenario: A configured command
- **WHEN** an agent has a configured command
- **THEN** it is `manual`

### Requirement: Supported agents
`supported_agents` SHALL have the installed agents that have a kind for the
worker.

#### Scenario: An agent with no kind
- **WHEN** an installed agent has no kind for the worker
- **THEN** `supported_agents` leaves it out

### Requirement: Sign-in of an agent
`sign_in` SHALL name the `sign_ins` entry of the agent: `codex`, `claude`,
`opencode`, or null.

#### Scenario: A Codex agent
- **WHEN** a client reads its entry
- **THEN** `sign_in` is `codex`

### Requirement: GitHub fields of an inspection
`InspectionDto.github` SHALL be `{group, manual}`.

#### Scenario: An inspection
- **WHEN** a client reads `github`
- **THEN** it has `group` and `manual`

### Requirement: GitHub group
GitHub CLI on the worker SHALL be `already_present`. Without it, user-owned
Homebrew makes it `ariadne_installs`; otherwise it is `manual`.

#### Scenario: gh on the worker
- **WHEN** the worker has `gh`
- **THEN** the group is `already_present`

#### Scenario: Homebrew with no gh
- **WHEN** the worker has Homebrew and no `gh`
- **THEN** the group is `ariadne_installs`

#### Scenario: Neither
- **WHEN** the worker has neither
- **THEN** the group is `manual`

### Requirement: Sign-ins of an inspection
`InspectionDto.sign_ins` SHALL list `codex`, `github`, `claude`, `opencode`, and
`ssh` with `name`, `copy_supported`, and `command`.

#### Scenario: An inspection
- **WHEN** a client reads `sign_ins`
- **THEN** it has five entries with these fields

### Requirement: Sign-in command
The `command` of a sign-in SHALL sign in on the worker, or be null for `ssh`.

#### Scenario: The ssh sign-in
- **WHEN** a client reads the `ssh` entry
- **THEN** `command` is null

### Requirement: Items of a review plan
`SetupReviewDto.plan` SHALL have one `{id, title, group, detail, manual}` item
for each thing that the request causes.

#### Scenario: A review plan
- **WHEN** a request causes installs, transfers and clones
- **THEN** each has one item in one of three groups

### Requirement: Order of a review plan
The order of the plan SHALL be the setup order:

```
install
the source build items
Git
GitHub CLI
agents
credentials
authentication checks
repositories
service
register
```

#### Scenario: A full request
- **WHEN** a client reads the plan
- **THEN** the items are in this order

### Requirement: Ids of plan items
Each `id` of a plan item SHALL be the name of the progress step that does the
item.

#### Scenario: A plan and its setup
- **WHEN** the setup runs after the review
- **THEN** each step has the id of its plan item

### Requirement: Source build plan items
The source build items of a plan SHALL be `prerequisite:compiler`,
`prerequisite:curl`, `source`, `rust`, and `build` (see "Steps of a source
build").

#### Scenario: A source daemon review
- **WHEN** a source daemon reviews a setup
- **THEN** the plan has these items

### Requirement: Group of the Rust item
Rust SHALL be `already_present` when the worker has `cargo`, else
`ariadne_installs`.

#### Scenario: A worker with cargo
- **WHEN** the worker has `cargo`
- **THEN** Rust is `already_present`

### Requirement: Manual prerequisite items
A missing compiler, linker, or curl SHALL be `manual`, with the command of the
missing prerequisite (see "Manual command of a missing prerequisite").

#### Scenario: No compiler
- **WHEN** the worker has no compiler
- **THEN** its item is `manual` with the command

### Requirement: Id of the Git item
Git SHALL be `prerequisite:git` without tool selections and `tool:git` with
them.

#### Scenario: No tools
- **WHEN** a request selects no tool
- **THEN** the item is `prerequisite:git`

#### Scenario: Tools
- **WHEN** a request selects tools
- **THEN** the item is `tool:git`

### Requirement: Agent plan item
The item of an agent SHALL be `tool:<agent>`, with the title `Prepare <name>`
(`agent-install`, "Title of the preparation step").

#### Scenario: A selected agent
- **WHEN** a request selects an agent
- **THEN** its item is `tool:<agent>` with the title `Prepare <name>`

### Requirement: Manual field of a plan item
`manual` SHALL be set exactly for items in the `manual` group.

#### Scenario: An installed item
- **WHEN** an item is `ariadne_installs`
- **THEN** it has no `manual`

### Requirement: Title of a setup step
`SetupStep.title` SHALL be a plain-words title for every step.

#### Scenario: A setup
- **WHEN** a client reads its steps
- **THEN** each step has a title

### Requirement: Manual action of a setup step
`SetupStep.manual` SHALL be set when a failed step needs manual work.

#### Scenario: A step that needs manual work
- **WHEN** it fails
- **THEN** it has `manual`

### Requirement: Skipped flag of a setup step
`SetupStep.skipped` SHALL be true for a step that the user skipped (see "Skip
route").

#### Scenario: A skipped step
- **WHEN** a client reads it
- **THEN** `skipped` is true

### Requirement: Manual group of a setup step
A step that is not skipped SHALL have the group `manual` when `manual` is set.

#### Scenario: A step with a manual action
- **WHEN** a client reads it
- **THEN** its group is `manual`

### Requirement: Already present group of a setup step
A step SHALL be `already_present` when it is complete and installed nothing: a
found Git, GitHub CLI, or everything that an agent needs, and a sign-in check
that no copy preceded.

#### Scenario: A found Git
- **WHEN** a step finds Git and installs nothing
- **THEN** its group is `already_present`

#### Scenario: A sign-in with no copy
- **WHEN** a sign-in check passes with no credential copy
- **THEN** its group is `already_present`

### Requirement: Installs group of a setup step
Every other setup step SHALL be `ariadne_installs`.

#### Scenario: An installed tool
- **WHEN** a step installs a tool
- **THEN** its group is `ariadne_installs`

### Requirement: Group of update steps
Updates always install, so their steps SHALL never be `already_present`.

#### Scenario: An update
- **WHEN** a client reads its steps
- **THEN** no step is `already_present`

### Requirement: Manual action of a plan item and its step
`SetupStep.manual` SHALL equal the `manual` of the plan item with the same id.

#### Scenario: A step that waits for manual work
- **WHEN** a step fails that the plan marked manual
- **THEN** it says what its plan item says

### Requirement: Plan item of the validate step
The `validate` step SHALL use the `install` item.

#### Scenario: A failed validate step
- **WHEN** `validate` fails
- **THEN** its manual action is that of the `install` item

### Requirement: Failed validation of a release source
A failed `validate` step of a release source SHALL have no manual action.

#### Scenario: A release source that fails validation
- **WHEN** `validate` fails
- **THEN** it has no `manual`

### Requirement: Step without a group
A step without `group` SHALL be `manual` when it has `manual`.

#### Scenario: No group
- **WHEN** a step has `manual` and no `group`
- **THEN** it reads as `manual`

### Requirement: Stored operations without the new fields
Stored operations without the new fields SHALL gain titles and groups when read.

#### Scenario: An old record
- **WHEN** the daemon reads it
- **THEN** its steps have titles and groups

### Requirement: Headings of the CLI groups
`host inspect`, `host review`, and `host setup-status` SHALL print items under
"Ariadne installs", "Already present", and "Manual".

#### Scenario: A review on the CLI
- **WHEN** the user runs `host review`
- **THEN** the items are under the three headings

### Requirement: Manual items on the CLI
Each manual item SHALL print its reason and its command.

#### Scenario: A manual item
- **WHEN** the CLI prints it
- **THEN** the reason and the command show

### Requirement: JSON of the group commands
`--format json` SHALL print the DTO.

#### Scenario: JSON
- **WHEN** the user asks for JSON
- **THEN** the output is the DTO

### Requirement: Host check before a far task
A create of a task or of a subtask with a `host` other than `local`
(`goal-and-task-lifecycle`, "Far task on a named host") SHALL check the host
before it creates the far task. The checks are those of this capability: the
state, the protocol, the checkout, the skills, the models and the efforts.

#### Scenario: A far create
- **WHEN** a client creates a task with a far host
- **THEN** the daemon checks the host first

#### Scenario: A refused subtask
- **GIVEN** a parent on this daemon
- **WHEN** the agent of its fan-out step creates a subtask on a host that fails
  one check
- **THEN** the create is refused with the reason, and no subtask is made on
  either daemon

### Requirement: Far task on an unknown host
A far task on an unknown host SHALL answer `400`, and the message names it as
unknown.

#### Scenario: An unknown host
- **WHEN** a task names a host that does not exist
- **THEN** the answer is `400`

### Requirement: Far task on a host that is not ready
A far task on a host that is not `ready` SHALL answer `409`, and the message
names the host status.

#### Scenario: A down host
- **WHEN** a task names a `down` host
- **THEN** the answer is `409` with the status

### Requirement: Far task on a host with no checkout
A far task on a host with no checkout of the repository of the task (see "Forge
repository match") SHALL answer `409`. The message names the repository by its
forge name or folder, the host, and the setup step that adds it:
`repository:<id>` of `ariadne host setup <host>`.

#### Scenario: A host that lacks the repository
- **WHEN** the host has no checkout of the task repository
- **THEN** the answer is `409` and names the setup step

### Requirement: Model that the far host does not list
A model that the `GET /v1/models` of the host does not list SHALL answer `400`.
The message names the model and the host.

#### Scenario: An unlisted model
- **WHEN** a far task names a model that the host does not list
- **THEN** the answer is `400`

### Requirement: Catalog of a far model
The local catalog SHALL NOT decide the models of a far task.

#### Scenario: A model only the host lists
- **WHEN** a far task names it
- **THEN** the daemon accepts it

### Requirement: Disabled model of a far task
A model that the host lists with `enabled` false SHALL answer `400` for the
orchestrator, and the message names the model and the host.

#### Scenario: The orchestrator
- **WHEN** an orchestrator session names a turned-off model
- **THEN** the answer is `400`

### Requirement: User choice of a disabled model
A disabled model SHALL stay the choice of the user (`models-effort-and-pins`,
"Manual pin of a turned-off model"): a request with no session header takes it.

#### Scenario: The user
- **WHEN** a request with no session header names a turned-off model
- **THEN** the daemon accepts it

### Requirement: Far host that does not answer
A host that does not answer these reads SHALL answer `502`.

#### Scenario: No answer
- **WHEN** the host does not answer a read
- **THEN** the answer is `502`

### Requirement: Records of legacy mirrors
A legacy mirror is a far task from before the worker draft protocol, which its
host already has. An existing one SHALL retain its local execution records
through the upgrade (`goal-and-task-lifecycle`, "Linked task after the
upgrade").

#### Scenario: A legacy far task
- **WHEN** the daemon is upgraded
- **THEN** its records stay, and it is a subtask of the task that the upgrade
  made from its goal

### Requirement: Task list of legacy far tasks
The source SHALL keep each legacy far task in its own task list.

#### Scenario: A legacy far task
- **WHEN** a client lists the subtasks of its parent
- **THEN** the far task is there

### Requirement: Stored fields of a legacy far task
The store SHALL keep the host of a legacy far task and the id of the task on the
host.

#### Scenario: A sent task
- **WHEN** a legacy far task has gone to its host
- **THEN** the store has these two values

### Requirement: No agent for a far task
The source SHALL never start an agent for a far task.

#### Scenario: A far task
- **WHEN** the scheduler runs
- **THEN** it starts no agent for it here

### Requirement: Refusal of the host
A refusal of the host SHALL fail the far task with the reason `host <name>
refused the task: <message>`.

#### Scenario: A refused create
- **WHEN** the host refuses the task
- **THEN** the far task fails with that reason

### Requirement: Retry on a host that does not answer
A host that does not answer SHALL get the task again after the far retry delay.

#### Scenario: No answer
- **WHEN** the host does not answer a send
- **THEN** the daemon sends again after the far retry delay

### Requirement: Send bound to the ready state
Each of these send requests SHALL run only while the host stays in the `ready`
that the send started in.

#### Scenario: A host that leaves ready
- **WHEN** the host leaves `ready` during a send
- **THEN** no more request of the send runs

### Requirement: End of a send when the host leaves
A host that leaves that `ready` SHALL end the send at once, and the request is
dropped.

#### Scenario: A send under way
- **WHEN** the host leaves during the send
- **THEN** the request is dropped

### Requirement: Answer of a dropped send
Nothing that the dropped request of an ended send answers SHALL be written.

#### Scenario: A send under way
- **WHEN** the host leaves during the send
- **THEN** the send writes nothing

### Requirement: Far task of a dropped send
The far task of a send that ended because the host left `ready` SHALL NOT be
failed.

#### Scenario: A send under way
- **WHEN** the host leaves during the send
- **THEN** the task stays `pending`

### Requirement: Send again on the next ready
The send SHALL start again on the next `ready` of the host.

#### Scenario: A host that returns
- **WHEN** the host is `ready` again
- **THEN** the send starts again

### Requirement: Event stream of a ready host
For legacy mirrors, the source SHALL follow `GET /v1/events/stream` of each
`ready` host.

#### Scenario: A ready host
- **WHEN** a host with a far task is `ready`
- **THEN** the source follows its event stream

### Requirement: Mirror of a far task
Each `task_updated` of a far task SHALL write its status, step, branch, request
URL and merge commit on the far task. For a far subtask whose parent runs on
this daemon and has a branch, a report of `finished` waits for the squash (see
"Finish of a far subtask").

#### Scenario: A far task that moves on
- **WHEN** the host publishes `task_updated`
- **THEN** the far task here has the same column, branch, request URL, merge
  commit and status

### Requirement: Transition of a far status
A changed status of a far task SHALL write a transition by the daemon, with the
reason of the host.

#### Scenario: A changed status
- **WHEN** the host reports a new status
- **THEN** a transition records it with its reason

### Requirement: Finished far task
A far task that the host reports `finished` SHALL have merged. A far subtask
whose parent runs on this daemon and has a branch has merged only after that
parent has the squash (see "Finish of a far subtask").

#### Scenario: A finished far task
- **WHEN** the host reports `finished`
- **THEN** the far task here is merged

#### Scenario: A finished far subtask
- **GIVEN** a far subtask whose parent is on the branch `add-search-x1` on this
  daemon
- **WHEN** the host reports it `finished`, and `add-search-x1` lacks its squash
  here
- **THEN** the far task here is not merged yet

#### Scenario: A finished subtask of a far parent
- **GIVEN** a subtask that `box` made for a far task
- **WHEN** `box` reports it `finished`
- **THEN** the far task here is merged

### Requirement: Final far task
A far task whose state is final here SHALL never be written: one that is
`finished` or `cancelled`, and one whose parent is `finished` or `cancelled`
(`goal-and-task-lifecycle`, "Terminal task statuses", "Cancellation of a task
with subtasks"; `workflows`, "End of a fan-out step").

#### Scenario: A cancelled far task
- **WHEN** the host reports another state for it
- **THEN** it stays cancelled, live and on the read after a return

### Requirement: Last known state
When the host leaves `ready`, each far task on it SHALL keep its last known
state.

#### Scenario: A host that goes away
- **WHEN** the host leaves `ready`
- **THEN** the far task keeps its state

### Requirement: Calls under way and the flag
A send, a read or the open of the event stream under way SHALL NOT hold back the
unreachable flag: each call to the host runs only while the host stays in its
`ready`.

#### Scenario: A send under way
- **WHEN** the host leaves during a send or a stream open
- **THEN** the flag does not wait for it

### Requirement: Bound of a call to the host
Each call to the host SHALL wait the far call limit at most for the headers of
its answer.

#### Scenario: A slow host
- **WHEN** a call gets no headers within the far call limit
- **THEN** the call ends

### Requirement: Lost event stream
A lost event stream of a `ready` host SHALL be the same as a host that leaves
`ready`.

#### Scenario: A dropped stream
- **WHEN** the event stream of a `ready` host ends
- **THEN** its far tasks are `host_unreachable`

### Requirement: Reopen of the event stream
The source SHALL open a lost event stream again after the far retry delay.

#### Scenario: A dropped stream
- **WHEN** the stream ends
- **THEN** it opens again after the far retry delay

### Requirement: Stream on the next ready
On the next `ready`, the source SHALL open the event stream of the host.

#### Scenario: A host that returns
- **WHEN** the host is `ready` again
- **THEN** the daemon opens its stream

### Requirement: Read of far tasks on the next ready
On the next `ready`, after it opens the stream, the daemon SHALL read again each
far task that went to the host, whatever its state and its parent (`GET
/v1/tasks/{id}` on the host).

#### Scenario: A cancelled far task
- **WHEN** the host returns
- **THEN** the daemon reads also the cancelled far task

### Requirement: Flag clear on the next ready
On the next `ready`, the daemon SHALL set `host_unreachable` to false on each
far task of the host. A far task whose state is final keeps it (see "Final far
task").

#### Scenario: A host that returns
- **WHEN** the reads are done
- **THEN** `host_unreachable` is false

### Requirement: Return at the same endpoint
A host that leaves `ready` and comes back at the same endpoint while the daemon
still works on an earlier answer of it SHALL count as a next `ready` too.

#### Scenario: A busy worker of the daemon
- **WHEN** the host returns at the same endpoint during that work
- **THEN** its far tasks are read again

### Requirement: Late answer
An answer that arrives after the host left `ready` SHALL write nothing, and
clear no `host_unreachable`.

#### Scenario: A late read
- **WHEN** a read answers after the host left
- **THEN** nothing is written and the flag stays

### Requirement: Remote task protocol
`GET /v1/remote-tasks/protocol` SHALL explicitly publish `remote-tasks-v1`
support and the durable daemon ID of the worker.

#### Scenario: A remote draft
- **WHEN** a client reads the protocol and makes a draft
- **THEN** the worker has a durable identity and holds no record of the parent

### Requirement: Aliases and execution ownership
Connection aliases and tunnel addresses SHALL NOT identify execution ownership.

#### Scenario: Two names of one worker
- **WHEN** two hosts point at one daemon
- **THEN** they are one execution owner

### Requirement: Durable daemon ID
A database SHALL retain its daemon ID across restarts.

#### Scenario: A restart
- **WHEN** the daemon restarts
- **THEN** it publishes the same ID

### Requirement: Protocol of new remote tasks
New remote creation and execution SHALL use the worker draft protocol
(`http-api-event-stream-and-usage`), for a subtask and for a task with no
parent.

#### Scenario: A new far task
- **WHEN** a source creates one
- **THEN** the worker holds one task with the same id, and no other record of
  the source

### Requirement: Authorized execution without a source
Authorized execution SHALL require no source connection.

#### Scenario: A source that goes away
- **WHEN** an authorized draft starts and the source is offline
- **THEN** the workflow runs

### Requirement: Required dependency capability
The source SHALL require the `source-dependency-controls-v1` capability before
it reserves a stable task ID.

#### Scenario: A worker with creation-only v1
- **WHEN** the worker lacks the capability
- **THEN** the source asks for an upgrade

### Requirement: Upgrade instruction for an old worker
Incompatible workers SHALL receive an explicit upgrade instruction.

#### Scenario: An incompatible worker
- **WHEN** a create names it
- **THEN** the answer says to upgrade it and no record is made

### Requirement: No legacy fallback
No legacy fallback SHALL create duplicate records.

#### Scenario: An incompatible worker
- **WHEN** a create fails
- **THEN** no task is made in another way

### Requirement: Reservation before the worker write
The source SHALL reserve its reference and creation request before the first
worker write.

#### Scenario: A restart of the source
- **GIVEN** a creation that the worker did not acknowledge
- **WHEN** the source store opens again
- **THEN** the creation is recovered with no second worker task

### Requirement: Replay of a lost creation response
A lost response SHALL replay the same ID and request.

#### Scenario: A lost creation response
- **WHEN** the response is lost
- **THEN** the retry makes one task identity

### Requirement: Acknowledged creation
An acknowledgment SHALL remove the creation request.

#### Scenario: An acknowledged create
- **WHEN** the worker answers
- **THEN** the creation request is gone

### Requirement: Ownership of a remote task
The worker SHALL own the task and staffing.

#### Scenario: A remote task
- **WHEN** it runs
- **THEN** the worker keeps the task and its agents

### Requirement: No source task rows
The source SHALL create no task or staffing rows.

#### Scenario: A new far task
- **WHEN** the source creates it
- **THEN** it has a reference and no task row

### Requirement: Source records of a remote task
The source SHALL retain a disposable worker snapshot and source dependency and
control records.

#### Scenario: A far task
- **WHEN** the source reads it
- **THEN** it has the snapshot and its dependency and control records

### Requirement: Conditions of an authorization
Source authorization of a subtask SHALL require a parent that lets it start
(`goal-and-task-lifecycle`, "Start of a subtask"), completed dependencies on
every host, and the branch of its parent on the remote (see "Push of the branch
of a parent"). A task with no parent has none of these conditions.

#### Scenario: A plan that is not finished
- **WHEN** the agent of the fan-out step of the parent has not passed it, or a
  dependency is not finished
- **THEN** the worker draft is not authorized

#### Scenario: A plan that passes
- **GIVEN** a draft of a subtask with no dependency
- **WHEN** the agent of the fan-out step passes it, and the branch of the parent
  is on the remote
- **THEN** the source authorizes the draft, and its first agent starts on the
  worker

#### Scenario: A parent that left its step
- **GIVEN** a draft that was not authorized
- **WHEN** the parent moves to another step
- **THEN** the source does not authorize it until the parent passes the fan-out
  step again

### Requirement: Scope of dependency validation
Dependency validation and cycle detection SHALL include local tasks and source
references.

#### Scenario: A cycle across hosts
- **WHEN** an edit makes a cycle of a local task and a reference
- **THEN** it is rejected

### Requirement: Authorization claim
A durable authorization claim SHALL prevent dependency changes after admission
begins.

#### Scenario: An edit after admission
- **WHEN** an authorization is claimed
- **THEN** dependencies cannot change

### Requirement: Revision of an authorization
An authorization SHALL name the current draft revision of the worker.

#### Scenario: An edited draft
- **WHEN** the draft changed
- **THEN** the authorization names the new revision

### Requirement: Repeated authorization
A repeated authorization SHALL never restart execution.

#### Scenario: A repeat
- **WHEN** authorization arrives a second time
- **THEN** execution does not start again

### Requirement: Failure request for a failed dependency
A failed dependency SHALL queue a repeatable failure request for an unauthorized
worker draft revision.

#### Scenario: A failed upstream
- **WHEN** a dependency fails
- **THEN** a failure request is queued for the draft

### Requirement: Owner of a dependency failure
The worker SHALL own the failure, reason, and audit under the dependency control
contract (`http-api-event-stream-and-usage`).

#### Scenario: A recorded failure
- **WHEN** the worker takes the request
- **THEN** its records hold the failure and reason

### Requirement: Source status during the failure request
The source status SHALL remain the last acknowledged worker status until the
failure operation resolves.

#### Scenario: An unanswered request
- **WHEN** the worker has not answered
- **THEN** the source shows the last acknowledged status

### Requirement: Retry of a dependency failure
An explicit source retry SHALL use the worker dependency retry operation on the
same task identity.

#### Scenario: A retry
- **WHEN** the user retries a task that failed for a dependency
- **THEN** the one worker draft is retried

### Requirement: Retry of execution failures
Worker execution failures SHALL retain their existing retry path.

#### Scenario: A failed run
- **WHEN** execution fails on the worker
- **THEN** the existing retry applies

### Requirement: Queued retries and dependencies
Queued retries SHALL wait for completed dependencies.

#### Scenario: A queued retry
- **WHEN** a dependency is not complete
- **THEN** the retry waits

### Requirement: Referenced tasks in source views
Source task lists, details, and events SHALL include referenced worker tasks
with their stable task IDs.

#### Scenario: A new far task
- **WHEN** a client lists the tasks
- **THEN** the referenced task is there with its stable ID

### Requirement: Fields that a projection retains
Projections SHALL retain worker execution context, staffing IDs, usage, and
acknowledged execution progress.

#### Scenario: A projected task
- **WHEN** a client reads it
- **THEN** it has these worker values

### Requirement: Fields that a projection replaces
Projections SHALL replace host aliases, repository IDs, and dependencies with
source values.

#### Scenario: A projected task
- **WHEN** a client reads it
- **THEN** its host, repository and dependencies are the source values

### Requirement: Far session IDs
Session IDs SHALL use `far~TASK_ID~WORKER_SESSION_ID` at the source.

#### Scenario: A worker session
- **WHEN** the source lists it
- **THEN** its ID has the `far~` form

### Requirement: Worker session IDs
Worker reads SHALL retain worker session IDs.

#### Scenario: A worker read
- **WHEN** the source asks the worker for a session
- **THEN** it uses the worker session ID

### Requirement: Every session of a far task
The source SHALL read every session of the task from its worker, ended sessions
included.

#### Scenario: An ended session
- **WHEN** the worker task has an ended session
- **THEN** the list has it

### Requirement: Filter and page of far session rows
The source SHALL apply its own filters to the worker rows, and sort and page
them with its own rows.

#### Scenario: A filtered list
- **WHEN** a filter or a sort is given
- **THEN** it covers the far rows too

### Requirement: Total and cursor of merged rows
`total` and the cursor SHALL cover the merged rows.

#### Scenario: Pages of local and far rows
- **WHEN** a client pages the list
- **THEN** `total` counts both and the pages follow one order

### Requirement: Pull request filter and far rows
A `pull_request` filter SHALL add no far rows.

#### Scenario: A pull request filter
- **WHEN** a client filters by `pull_request`
- **THEN** no far row is added

### Requirement: Fields of a far session row
Each far row SHALL have the `far~` session ID, the task as the source knows it,
and the host of the task.

#### Scenario: A far row
- **WHEN** a client reads it
- **THEN** it has these values

### Requirement: Host of a session
`SessionDto` and the session list entry SHALL carry `host`. A session of this
daemon has `local`.

#### Scenario: A local session
- **WHEN** a client reads it
- **THEN** `host` is `local`

### Requirement: Daemon ID of work
`TaskDto`, `SessionDto` and the session list entry SHALL also carry
`host_daemon_id`, the durable ID of the daemon that runs the work.

#### Scenario: A far session
- **WHEN** a client reads it
- **THEN** `host_daemon_id` names the worker

### Requirement: Daemon ID of own rows
A row of this daemon SHALL have its own ID in `host_daemon_id`, which a
`TaskRowDto` leaves out (`http-api-event-stream-and-usage`).

#### Scenario: A local task row
- **WHEN** a client reads the task list
- **THEN** the row has no `host_daemon_id`

#### Scenario: A local session row
- **WHEN** a client reads a local session
- **THEN** it has the ID of this daemon

### Requirement: Daemon ID of far rows
A far task row and a far session row SHALL have the ID of the worker, the
`execution_owner` and protocol `daemon_id` of the worker.

#### Scenario: A far task row
- **WHEN** a client reads it
- **THEN** it names the worker daemon

### Requirement: Host in far session operations
A far session read, resume, kill, switch or event SHALL name the host of its
task.

#### Scenario: A far session opened from the list
- **WHEN** a client opens it
- **THEN** it goes through its far route on its host

### Requirement: Worker that does not answer a list
A worker that does not answer SHALL NOT fail the list. The source keeps its own
rows.

#### Scenario: A silent worker
- **WHEN** a worker does not answer
- **THEN** the list has the local rows

### Requirement: Events of a far session
`GET /v1/events` with `session=far~TASK_ID~WORKER_SESSION_ID`, or with `task` of
a far task and no `session`, SHALL read the events from the worker.

#### Scenario: A far session
- **WHEN** a client asks its events
- **THEN** they come from the worker

### Requirement: Session check of far events
For a session, the source SHALL check that the worker session belongs to the
task.

#### Scenario: A session of another task
- **WHEN** the worker session is of another task
- **THEN** it is no event source

### Requirement: Far events of another scope
A `task` that names another task than that of the session SHALL answer an empty
list.

#### Scenario: Another task
- **WHEN** the query names another task
- **THEN** the answer is empty

### Requirement: Parameters of a far events read
The source SHALL send `after`, `before`, `limit`, `order`, `task` and the worker
`session`, and never the parent of the task: the worker holds no record of it.

#### Scenario: A scoped read
- **WHEN** the source reads far events
- **THEN** its request names no parent

### Requirement: Session ID of far events
Each far event SHALL answer `session_id` as `far~TASK_ID~WORKER_SESSION_ID`.

#### Scenario: A far event
- **WHEN** the source returns it
- **THEN** its `session_id` has the `far~` form

### Requirement: Error of an unreachable worker for events
An unreachable or different worker SHALL give the far-call error.

#### Scenario: Another worker behind the endpoint
- **WHEN** the source reads far events
- **THEN** the answer is the far-call error

### Requirement: Parallel reads of hosts
The source SHALL read the hosts at the same time.

#### Scenario: Two workers
- **WHEN** the list needs both
- **THEN** both are read at once

### Requirement: Bound of a host read
Each host SHALL have the far call limit to send all its answers, bodies
included.

#### Scenario: A read within the limit
- **WHEN** a worker sends its whole answer within the limit
- **THEN** its rows are in the list

### Requirement: Rows of a failed or slow host
A host that fails a read or passes the far call limit SHALL give no rows.

#### Scenario: A stalled answer body
- **WHEN** a worker stalls its answer body
- **THEN** the local rows stay and the host gives none

### Requirement: Unreachable hosts of a page
`unreachable_hosts` of the page SHALL name each host that did not answer.

#### Scenario: A silent worker
- **WHEN** it does not answer
- **THEN** `unreachable_hosts` names its host

### Requirement: Worker resolution by daemon ID
Source task controls, worker history, and diffs SHALL resolve the worker by its
persistent daemon ID.

#### Scenario: Controls and diffs
- **WHEN** the user controls a far task or reads its diff
- **THEN** the source finds the worker by its ID

### Requirement: Audits in worker history
Worker history SHALL include authoritative dependency failure and recovery
audits.

#### Scenario: A failed dependency
- **WHEN** a client reads the history
- **THEN** it shows the failure and the recovery

### Requirement: Routes of session aliases
Session aliases SHALL route session controls, console reads, streams, input, and
terminal connections to the worker.

#### Scenario: A terminal of a far session
- **WHEN** a client connects to it
- **THEN** the connection reaches the worker session

#### Scenario: A retired console route
- **WHEN** a client uses a retired console route of a worker session
- **THEN** it is not forwarded

### Requirement: Session and task of a route
A session MUST belong to its referenced task.

#### Scenario: A session of another task
- **WHEN** an alias names a session of another task
- **THEN** it is refused

### Requirement: Endpoint changes and ownership
Worker endpoints MAY change. Such a change SHALL NOT change task ownership.

#### Scenario: A new address
- **WHEN** the endpoint of the worker changes
- **THEN** the task reference keeps its worker identity

### Requirement: Replacement of the recorded owner
Only an explicit move (see "Move route") SHALL replace the recorded owner.

#### Scenario: Another daemon at the endpoint
- **WHEN** the endpoint now holds another daemon
- **THEN** it cannot replace the recorded owner

### Requirement: Follower of the old host
A follower of the old host SHALL write nothing of the task once the move names
another worker.

#### Scenario: A late event from the old worker
- **WHEN** the task moved
- **THEN** the follower of the old host writes nothing

### Requirement: Freshness of references
The freshness rules of far tasks SHALL also govern reference freshness (see
"Last known state", "Read of far tasks on the next ready").

#### Scenario: A host that leaves ready
- **WHEN** a worker host leaves `ready`
- **THEN** the reference keeps its last known progress

### Requirement: Stale cached progress
Stream loss SHALL mark cached source progress stale.

#### Scenario: A lost stream
- **WHEN** the worker stream ends
- **THEN** the source progress is stale

### Requirement: Read before the flag clears
Reconnection SHALL read the worker before it clears `host_unreachable` in the
current connection.

#### Scenario: A reconnection
- **WHEN** the worker returns
- **THEN** the flag clears after the read

### Requirement: Delayed responses of a connection
Delayed responses from previous connections SHALL NOT refresh the source
snapshot.

#### Scenario: A late response
- **WHEN** an answer of an old connection arrives
- **THEN** the snapshot does not change

### Requirement: Older worker snapshots
Older worker snapshots SHALL NOT overwrite newer acknowledged progress.

#### Scenario: An older snapshot
- **WHEN** it arrives after newer progress
- **THEN** the newer progress stays

### Requirement: No stored agent messages
Source and worker agents SHALL store no message.

#### Scenario: A post to another host
- **WHEN** an agent posts to a session on another host
- **THEN** no message is stored

### Requirement: No relay of agent messages
Source and worker agents SHALL relay no message.

#### Scenario: A post across hosts
- **WHEN** an agent posts to another host
- **THEN** no agent relays a stored message

### Requirement: Posts across hosts
Posts between source and worker agents SHALL follow `posts-to-a-session`.

#### Scenario: A post across hosts
- **WHEN** an agent posts to a session on another host
- **THEN** it follows the post rules

### Requirement: Cancel intent
Source cancellation SHALL record intent until the worker acknowledges its
authoritative outcome.

#### Scenario: A cancel while offline
- **WHEN** the user cancels while the worker is away
- **THEN** the cancel waits for the worker to acknowledge it after it returns

### Requirement: Worker completion that wins
A worker completion that wins the cancellation SHALL remain finished at the
source.

#### Scenario: A race
- **WHEN** the worker finishes before the cancel arrives
- **THEN** the source shows finished

### Requirement: No source cleanup of worker worktrees
Worker worktrees and branches SHALL receive no source cleanup operations.

#### Scenario: A local branch with the same name
- **WHEN** the source cleans a finished task
- **THEN** branches that share a worker task name stay

### Requirement: No source session rows
Worker sessions SHALL create no source session rows.

#### Scenario: A worker session
- **WHEN** it runs
- **THEN** the source stores no session row for it

### Requirement: Existing usage
Existing local usage SHALL remain unchanged.

#### Scenario: A local task
- **WHEN** the usage of its parent is read
- **THEN** local usage counts as before

### Requirement: Existing legacy usage
Existing legacy usage SHALL remain unchanged.

#### Scenario: A local task
- **WHEN** the usage of its parent is read
- **THEN** legacy usage counts as before

### Requirement: Unavailable host for a task with no parent
The existing host checks SHALL refuse unavailable hosts and name the cause.

#### Scenario: A down host
- **WHEN** a create of a task with no parent names it
- **THEN** it is refused with the cause

### Requirement: No workflow in the remote protocol
An empty workflow name and empty columns SHALL represent no workflow in the
remote protocol.

#### Scenario: No workflow
- **WHEN** a remote task has no workflow
- **THEN** it finishes or fails at its agent call

### Requirement: Controls of a far task with no parent
Source cancel SHALL use the existing worker controls.

#### Scenario: A cancel
- **WHEN** the user cancels a far task with no parent
- **THEN** the worker control takes it

### Requirement: Retry of a far task with no parent
Source retry SHALL use the existing worker controls.

#### Scenario: Columns and gates
- **WHEN** a remote task with no parent has columns
- **THEN** they keep their gates and can retry

### Requirement: No wake of another task
The reference of a task with no parent SHALL wake no other task when its cache
refreshes.

#### Scenario: A refresh
- **WHEN** the cache of the reference of a task with no parent refreshes
- **THEN** no other task is reconciled

### Requirement: Load sample
Each daemon SHALL sample its own machine at each host check, off the async
runtime.

#### Scenario: A running daemon
- **WHEN** the host check interval passes
- **THEN** the daemon takes a new sample

### Requirement: Fields of HostStatsDto
`HostStatsDto` SHALL have these fields:

```
sampled_at              RFC 3339
cpu_percent             the CPU use since the previous sample
load_per_core           the 1-minute load divided by `cores`
cores                   logical
memory_used_percent     100 × (total − available) / total
memory_total_bytes
memory_available_bytes
swap_used_bytes
disk_free_bytes         of the volume that holds the Ariadne home
disk_total_bytes        of the volume that holds the Ariadne home
```

#### Scenario: A sample
- **WHEN** a daemon samples its machine
- **THEN** it reads the cores, the memory and the disk of the home

### Requirement: First CPU sample
The first sample SHALL measure the CPU use from a reading taken at least 200 ms
before it, never from boot.

#### Scenario: The first sample
- **WHEN** a daemon takes its first sample
- **THEN** `cpu_percent` is measured from the baseline

### Requirement: Sample after a failed sample
After a sample that fails, the next check SHALL sample again.

#### Scenario: A failed sample
- **WHEN** a sample fails
- **THEN** the next check samples

### Requirement: Load in the health answer
`GET /v1/health` SHALL give the latest sample in `stats`, and its levels in
`pressure`.

#### Scenario: A health read
- **WHEN** a client reads the health
- **THEN** it has the latest `stats` and `pressure`

### Requirement: Load before the first sample
`stats` and `pressure` SHALL both be null before the first sample.

#### Scenario: No sample yet
- **WHEN** a daemon has no sample
- **THEN** both are null and nothing is held

### Requirement: Load of a daemon of an older version
`stats` and `pressure` SHALL be absent from a daemon of an older version.

#### Scenario: An older daemon
- **WHEN** a client reads `GET /v1/health` of an older daemon
- **THEN** it has no `stats` and no `pressure`

### Requirement: Host limits section
The settings file SHALL hold one global `[host_limits]` section with
`cpu_percent`, `load_per_core`, `memory_percent`, `swap_used_gb` and
`disk_free_gb`, each a table of an optional `warn` and `hold` level.

#### Scenario: A settings file
- **WHEN** it sets a hold level
- **THEN** the daemon takes it

### Requirement: Metric that the section does not name
A metric that the `[host_limits]` section does not name SHALL keep its defaults.

#### Scenario: Only memory set
- **WHEN** the section names only `memory_percent`
- **THEN** the other metrics have their defaults

### Requirement: Level that a table does not name
A level that the table of a metric does not name SHALL NOT be checked.

#### Scenario: A table with warn only
- **WHEN** a table names only `warn`
- **THEN** no hold level is checked for it

### Requirement: Invalid limit level
A level that is not a finite number of zero or more SHALL refuse the start, and
name the key.

#### Scenario: A negative level
- **WHEN** the settings file has a negative level
- **THEN** the daemon refuses to start and names the key

### Requirement: Invalid limit level in a push
A level that is not a finite number of zero or more SHALL refuse the push, and
name the key.

#### Scenario: A bad push
- **WHEN** a push has a negative level
- **THEN** it is refused and the answer names the key

### Requirement: Default limits
The default levels SHALL be these. The load has no default level: on macOS it
also counts threads that wait on the disk, so a machine can show a high load
while its CPU is mostly idle.

```
Metric            Reaches a level when   Warn   Hold
memory_percent    at or over             85     95
cpu_percent       at or over             80     90
load_per_core     at or over             none   none
disk_free_gb      under                  20     5
swap_used_gb      over                   1      none
```

#### Scenario: Default warn levels
- **WHEN** no limit is set
- **THEN** memory warns at 85, CPU at 80, disk under 20 GB and swap over 1 GB

#### Scenario: Default hold levels
- **WHEN** no limit is set
- **THEN** memory holds at 95, CPU at 90 and disk under 5 GB

#### Scenario: Swap at its warn level
- **WHEN** swap use is exactly 1 GB
- **THEN** it is not a warning

### Requirement: Push of the host limits
The daemon SHALL push the limits to each host in `PortableConfigDto.host_limits`
with the other settings (see "Portable settings push").

#### Scenario: A limit change
- **WHEN** a limit is set on the source
- **THEN** the host holds on it

### Requirement: Limits field in every push
Every push SHALL send the `host_limits` field, the default limits too.

#### Scenario: Default limits
- **WHEN** no limit is set
- **THEN** the push sends the defaults

### Requirement: Older worker and the limits field
A worker of an older version SHALL refuse the `host_limits` field.

#### Scenario: An older worker
- **WHEN** it gets the field
- **THEN** it refuses the push

### Requirement: Resend without default limits
Where the limits are the defaults, the daemon SHALL push the settings to an
older worker again without the field.

#### Scenario: An older worker with default limits
- **WHEN** it refused the push
- **THEN** the daemon pushes again without `host_limits`

### Requirement: Other limits on an older worker
Limits that are not the defaults SHALL fail the push to an older worker, so the
host shows `failed`.

#### Scenario: A set limit on an older worker
- **WHEN** it refuses the field
- **THEN** the host shows `failed`

### Requirement: Push without the limits field
A push without the `host_limits` field SHALL give the default limits.

#### Scenario: No field
- **WHEN** a worker takes a push with no `host_limits`
- **THEN** it uses the defaults

### Requirement: Levels of HostPressureDto
`HostPressureDto` SHALL give `cpu`, `load`, `memory`, `swap` and `disk`, each
`ok`, `warn` or `hold`, and `level`, the worst of them.

#### Scenario: One warning
- **WHEN** memory warns and the others are ok
- **THEN** `level` is `warn`

### Requirement: Start of a CPU hold
A CPU hold SHALL start when the mean `cpu_percent` of the samples of the last 30
seconds reaches its hold level.

#### Scenario: A high mean
- **WHEN** the mean of the last 30 seconds reaches the hold level
- **THEN** the CPU is at `hold`

#### Scenario: One high sample
- **WHEN** one high sample comes among low ones
- **THEN** no hold starts

### Requirement: Cover of the CPU samples
The samples of the CPU mean MUST cover 30 seconds, and be more than one.

#### Scenario: The first samples of a daemon
- **WHEN** the samples cover less than 30 seconds
- **THEN** no CPU hold starts

#### Scenario: A gap
- **WHEN** one sample comes after a long gap
- **THEN** it starts no CPU hold alone

### Requirement: Time that a sample covers
A sample SHALL cover the time since the sample before it.

#### Scenario: Uneven samples
- **WHEN** samples come at uneven intervals
- **THEN** their own intervals cover the 30 seconds

### Requirement: Time of the first sample
The first sample of a daemon SHALL cover 5 seconds, one sample interval.

#### Scenario: A new daemon
- **WHEN** it takes its first sample
- **THEN** that sample counts 5 seconds

### Requirement: Holds of the other metrics
Each hold other than the CPU hold SHALL start on one sample.

#### Scenario: Memory at its hold level
- **WHEN** one sample reaches the memory hold level
- **THEN** memory is at `hold`

### Requirement: Warn level of the latest sample
`warn` SHALL follow the latest sample.

#### Scenario: A level that falls
- **WHEN** the latest sample is below the warn level
- **THEN** the warning goes

### Requirement: Settle time of a hold
A metric at `hold` SHALL stay at `hold` until it has been below its hold level
for a settle time of 60 seconds.

#### Scenario: A short drop
- **WHEN** a metric falls below its hold level for 10 seconds
- **THEN** it stays at `hold`

### Requirement: Restart of the settle time
A return to the hold level SHALL start the settle wait again, for the CPU too:
the latest sample decides, not the mean.

#### Scenario: A return
- **WHEN** a held metric returns to its hold level during the wait
- **THEN** the wait starts again

### Requirement: Log of holds
The daemon SHALL log each start and each lift of a hold, with the settings key
of the metric, its value and its hold level.

#### Scenario: A hold that starts and lifts
- **WHEN** a hold starts and later lifts
- **THEN** each is logged with the key, value and level

### Requirement: Value in the log of a CPU start
The value of a CPU start SHALL be the mean.

#### Scenario: A CPU start
- **WHEN** a CPU hold starts
- **THEN** the log has the mean

### Requirement: Load of a host in HostDto
`HostDto.stats` and `HostDto.pressure` SHALL be what the host reported last: for
`local` the latest sample, and for another host the `stats` and `pressure` of
its last good health answer (see "Health check of a ready host").

#### Scenario: A remote host
- **WHEN** a host answers a health check
- **THEN** its row has its `stats` and `pressure`

### Requirement: Null load of a host
Both `stats` and `pressure` SHALL be null for a host that is not `ready` and for
a host that sends no stats.

#### Scenario: A down host
- **WHEN** a host is down
- **THEN** both are null

#### Scenario: An older host
- **WHEN** a host sends no stats
- **THEN** both are null

### Requirement: Held flag of a host
`held` SHALL be true while `pressure.level` is `hold`.

#### Scenario: A hold level
- **WHEN** the pressure level is `hold`
- **THEN** `held` is true

### Requirement: Held reason of a host
`held_reason` SHALL name each metric at `hold` with its value, for example
`memory 92 %` or `memory 92 %, cpu 93 %`, and be null while the host is not
held.

#### Scenario: Two metrics
- **WHEN** memory and CPU are at `hold`
- **THEN** the reason names both with their values

### Requirement: Load of the first ready row
The row that says `ready` SHALL carry the answer that made it so, after the
first probe, a recovery and a reconnect.

#### Scenario: A first probe
- **WHEN** a host becomes `ready`
- **THEN** that row has the hold of the answer

### Requirement: Wait reason of a far task
The wait reason of a worker on a far task SHALL be kept for the task, also where
its status does not change.

#### Scenario: A new wait reason
- **WHEN** the host reports one with the same status
- **THEN** the far task mirrors it

### Requirement: Held host
A host that is held SHALL start no new task and no next column
(`scheduler-attention-and-watchdogs`, "No new task on a held host", "Reason of a
task on a held host", "Budget and watchdog of a held task", "Full pass at a hold
change").

#### Scenario: A new task
- **WHEN** the host is held
- **THEN** no new task starts until the hold lifts

#### Scenario: A column change under a hold
- **WHEN** a hold starts between columns
- **THEN** the task waits without the watchdog and goes on after the lift

### Requirement: Held review and babysit sessions
A held host SHALL also start no session of a review or babysit operation
(`reviewing-a-request`, `babysitting-a-request-by-hand`).

#### Scenario: A held host with a keeper
- **WHEN** the host is held
- **THEN** no keeper or reviewer starts until the hold lifts

### Requirement: Hold of each worker
Each worker SHALL apply its own hold to the work it starts.

#### Scenario: Two hosts
- **WHEN** one is held
- **THEN** only its own work waits

### Requirement: One start at a time after a lift
After a lift, the waiting work SHALL start one agent at a time
(`scheduler-attention-and-watchdogs`, "One agent start at a time").

#### Scenario: Several waiting tasks
- **WHEN** a hold lifts
- **THEN** they start one by one

### Requirement: Agent limit of a host
The settings key `host_agent_limit` SHALL be the most agents at work on one host
(`scheduler-attention-and-watchdogs`, "No start at the limit").

#### Scenario: A limit in the settings file
- **WHEN** the file sets `host_agent_limit`
- **THEN** the daemon takes it

### Requirement: Zero agent limit
A `host_agent_limit` of 0 SHALL be no limit.

#### Scenario: Zero
- **WHEN** the key is 0
- **THEN** there is no limit

### Requirement: Default agent limit
Without the key, each host SHALL use half of its logical cores, and at least 2:
16 cores give 8. One build of one agent can use every core. On 16 cores, 7
sessions gave no overload, and 10 worktrees that compiled at once raised the
load above 130. At least 2 lets a small machine run two tasks.

#### Scenario: Sixteen cores
- **WHEN** a host has 16 cores and no key
- **THEN** its limit is 8

#### Scenario: Two cores
- **WHEN** a host has 2 cores and no key
- **THEN** its limit is 2

### Requirement: No default limit with no sample
A host with no load sample SHALL have no default limit.

#### Scenario: No sample
- **WHEN** a host has no load sample and no key
- **THEN** it has no limit

### Requirement: Push of the agent limit
The daemon SHALL push the key to each host in
`PortableConfigDto.host_agent_limit` with the other settings (see "Portable
settings push").

#### Scenario: A set limit
- **WHEN** the source sets the key
- **THEN** the host takes it

### Requirement: Agent limit field only when set
A push SHALL send the `host_agent_limit` field only where the key is set.

#### Scenario: An unset key
- **WHEN** the key is not set
- **THEN** the push has no field

### Requirement: Older worker and an unset agent limit
A worker of an older version SHALL accept a push without the `host_agent_limit`
key.

#### Scenario: An older worker with no limit
- **WHEN** it gets the push
- **THEN** it accepts it

### Requirement: Older worker and a set agent limit
A worker of an older version SHALL refuse a set limit, as for the limits of the
host.

#### Scenario: A set limit on an older worker
- **WHEN** it gets the field
- **THEN** it refuses the field

### Requirement: Sync state after a refused agent limit
The host of a worker that refuses a set limit SHALL show `failed`.

#### Scenario: A set limit on an older worker
- **WHEN** it gets the field
- **THEN** the host shows `failed`

### Requirement: Push without the agent limit
A push without the `host_agent_limit` field SHALL give the default.

#### Scenario: No field
- **WHEN** a worker takes such a push
- **THEN** it uses the default limit

### Requirement: Load columns of host ls
`ariadne host ls` SHALL have the columns `cpu`, `load`, `memory`, `swap`,
`disk`, `pressure` (the worst level) and `held` (the hold reason).

#### Scenario: A held host
- **WHEN** the user runs `ariadne host ls`
- **THEN** the row shows the stats, the worst level and the hold reason

### Requirement: Load columns of a host with no stats
A host with no stats SHALL show `-` in each load column of `ariadne host ls`.

#### Scenario: No stats
- **WHEN** a host has no stats
- **THEN** each column shows `-`

### Requirement: Load in list_hosts
The MCP tool `list_hosts` SHALL give `stats`, `pressure` (the worst level),
`held` and `held_reason` of each host.

#### Scenario: The orchestrator
- **WHEN** it calls `list_hosts`
- **THEN** each host has these values

### Requirement: Clone of a missing repository
The push of the repositories (see "Forge repository match") SHALL clone each
local repository that has a forge remote and no match.

#### Scenario: A missing forge repository
- **WHEN** the host has no match for a repository with a forge remote
- **THEN** the host clones it, and it takes the settings and learned permissions

#### Scenario: An SSH host
- **WHEN** an `ssh` host lacks a forge repository
- **THEN** it clones it through the forward

### Requirement: URL of a clone
The local daemon SHALL read the URL of the forge remote as the forge is read
(`forge-integration`, "URL that the daemon reads"): the first configured URL.

#### Scenario: Several URLs
- **WHEN** a remote has several URLs
- **THEN** the clone takes the first

### Requirement: No clone for another URL
The local daemon SHALL send nothing when that URL does not name the forge
repository of the row.

#### Scenario: Another repository first
- **WHEN** the first URL names another repository
- **THEN** no clone request is sent

### Requirement: Clone request
The local daemon SHALL send `POST /v1/repositories/clone` to the host, with the
URL, the base branch and the forge repository.

#### Scenario: A clone
- **WHEN** a repository is missing on the host
- **THEN** the host gets the request with these three values

### Requirement: Known hosts of a clone
The local daemon SHALL also send the `known_hosts` lines of the setup clone (see
"Known hosts of an SSH remote") for an SSH remote.

#### Scenario: An SSH remote
- **WHEN** the clone URL is SSH
- **THEN** the request has the trusted `known_hosts` lines

### Requirement: Git of the clone host
The host SHALL run the clone with its own Git, for an `ssh` host and for a
`direct` host alike.

#### Scenario: A direct host
- **WHEN** a `direct` host takes a clone request
- **THEN** it clones with its own Git

### Requirement: Refused clone URL
The host SHALL refuse with `400`, before any clone, a URL that does not name the
forge repository of the request over the network (`forge-integration`, "URL
forms"): another repository, a local path or a `file://` URL.

#### Scenario: A local path
- **WHEN** a request has a local path as its URL
- **THEN** the answer is `400` and nothing is cloned

### Requirement: Clone from a signed-out forge
A forge host other than `github.com` needs `gh` signed in to it on the host, or
the clone route SHALL answer `409` with the code `forge_signed_out`. Without
that sign-in, each later read of the forge (`forge-integration`) would drop the
forge of the checkout, and no repository could pair with it.

#### Scenario: A signed-out enterprise host
- **WHEN** `gh` is not signed in to the forge host
- **THEN** the answer is `409` `forge_signed_out`

### Requirement: No clone from a signed-out forge
The clone route SHALL clone nothing for a forge host other than `github.com`
with no `gh` sign-in on the host.

#### Scenario: A signed-out enterprise host
- **WHEN** `gh` is not signed in to the forge host
- **THEN** nothing is cloned

### Requirement: Clone destination
The destination of a clone SHALL be `~/workspace/<name>` in the home of the host
user. `<name>` is the forge repository name.

#### Scenario: A clone
- **WHEN** the host clones `owner/app`
- **THEN** it is at `~/workspace/app`

#### Scenario: A name that leaves the workspace
- **WHEN** a repository name would leave the workspace
- **THEN** it is refused

### Requirement: Workspace as a real directory
`~/workspace` MUST be a real directory. A symbolic link answers `409`.

#### Scenario: A link
- **WHEN** `~/workspace` is a symbolic link
- **THEN** the push fails with `409`

### Requirement: No write through a workspace link
Nothing SHALL be written through a `~/workspace` that is a symbolic link.

#### Scenario: A link
- **WHEN** `~/workspace` is a symbolic link
- **THEN** nothing is written through the link

### Requirement: Workspace held by descriptor
The host SHALL open `~/workspace` once, and each later step acts on that
directory through its descriptor.

#### Scenario: A replaced workspace
- **WHEN** `~/workspace` is replaced during the clone
- **THEN** the new path is not followed

### Requirement: Private staging directory
Git SHALL clone into a private staging directory of its own under the
`run/clones` of the daemon, never in the workspace.

#### Scenario: A clone under way
- **WHEN** Git clones
- **THEN** nothing is in the workspace yet

### Requirement: Staging root
`run/clones` MUST be a real directory, or the clone fails with `502`.

#### Scenario: A staging root that cannot hold the clone
- **WHEN** `run/clones` is not a real directory
- **THEN** the answer is `502`

### Requirement: Workspace at a bad staging root
A clone whose `run/clones` is not a real directory SHALL write nothing in the
workspace.

#### Scenario: A staging root that cannot hold the clone
- **WHEN** `run/clones` is not a real directory
- **THEN** nothing is written

### Requirement: Descriptor of the staging directory
The attempt SHALL hold its staging directory open.

#### Scenario: An attempt
- **WHEN** an attempt runs
- **THEN** its staging directory is open

### Requirement: Writes into the staging directory
The attempt SHALL write its own files through the open descriptor of its staging
directory.

#### Scenario: An attempt
- **WHEN** it writes a file in its staging directory
- **THEN** it uses the open descriptor

### Requirement: Staging directory for child processes
Child processes SHALL reach the staging directory through the descriptor on
Linux, and by its path in `run/clones` elsewhere.

#### Scenario: A clone on macOS
- **WHEN** Git runs on macOS
- **THEN** it reaches the staging directory by its path

### Requirement: Copy across file systems
Where the rename of the finished clone into the workspace answers `EXDEV`, the
clone SHALL be copied into a staging directory of its own made in the verified
workspace, through descriptors only.

#### Scenario: Two file systems
- **WHEN** the rename answers `EXDEV`
- **THEN** the clone is copied through descriptors

### Requirement: Links and modes of a copy
In that copy no link SHALL be followed, and a link is copied as a link.

#### Scenario: A copied clone
- **WHEN** a clone is copied
- **THEN** links are the same

### Requirement: Modes of a copy
In that copy each file and directory SHALL take the exact mode of its source, so
Git sees a clean checkout.

#### Scenario: A copied clone
- **WHEN** a clone is copied
- **THEN** modes are the same and Git status is clean

### Requirement: Publication of a copy
The copy SHALL then be published as a renamed clone is.

#### Scenario: A copy
- **WHEN** the copy is complete
- **THEN** it is published as a renamed clone is

### Requirement: Staging directory of a copy
The staging directory of a copy SHALL go in each case.

#### Scenario: A failed publication
- **WHEN** the publication of a copy fails
- **THEN** its staging directory is removed

### Requirement: One owner of the staging directory
One blocking operation SHALL own the staging directory of the clone from its
publication on: it renames or copies, publishes, and removes both staging
directories.

#### Scenario: Publication
- **WHEN** a clone is published
- **THEN** one operation renames or copies and removes both staging directories

### Requirement: Request cut off during publication
A request cut off during the publication SHALL leave that operation to end;
nothing else removes its source.

#### Scenario: A cut off during a copy
- **WHEN** the request is cut off during the copy
- **THEN** the publication still ends whole

### Requirement: Check of the workspace path
Publication SHALL check that the workspace path still names the verified
directory before the rename, after a copy, and after the rename.

#### Scenario: A workspace moved during the copy
- **WHEN** the workspace moves during a copy
- **THEN** the clone is not published

### Requirement: Changed workspace path
A changed workspace path SHALL answer `409`. This also covers a path that names
another directory once the clone ends.

#### Scenario: Another directory at the end
- **WHEN** the workspace path names another directory once the clone ends
- **THEN** the answer is `409`

### Requirement: No publication to a changed path
Nothing SHALL be published or registered where the workspace path changed.

#### Scenario: Another directory at the end
- **WHEN** the workspace path names another directory once the clone ends
- **THEN** nothing is published

### Requirement: Staging slot
A staging directory SHALL be a slot `.<name>.ariadne-clone-<n>`: in
`run/clones`, and for a copy in `~/workspace/.ariadne+clones`.

#### Scenario: A copy slot
- **WHEN** a clone is copied
- **THEN** its slot is in `~/workspace/.ariadne+clones`

### Requirement: Copy slot directory and destinations
No repository name has a `+`, so the copy slot directory SHALL never take a
destination.

#### Scenario: A name like a slot directory
- **WHEN** a repository has a name like the slot directory
- **THEN** it is published across file systems

### Requirement: Choice of a staging slot
An attempt SHALL take the first slot that is a real directory, is free of
another attempt's exclusive `flock`, and holds only what an attempt leaves: an
empty `checkout` directory and an empty `keys` directory.

#### Scenario: A locked slot
- **WHEN** another attempt holds the first slot
- **THEN** the attempt takes the next one

### Requirement: Creation and lock of a slot
An attempt SHALL make the slot and its two directories where they are absent.

#### Scenario: A new slot
- **WHEN** no slot exists
- **THEN** the attempt makes it with `checkout` and `keys`

### Requirement: Lock of a slot
An attempt SHALL hold the lock of its slot until it ends.

#### Scenario: A running attempt
- **WHEN** an attempt runs
- **THEN** it holds the lock of its slot

### Requirement: Open directories of a slot
An attempt SHALL hold both directories of its slot open.

#### Scenario: A running attempt
- **WHEN** an attempt runs
- **THEN** `checkout` and `keys` are open

### Requirement: Files of an attempt
Git SHALL clone into that `checkout`.

#### Scenario: A clone
- **WHEN** an attempt runs Git
- **THEN** Git clones into the `checkout` of the slot

### Requirement: Known hosts file of an attempt
The `known_hosts` lines SHALL go to `keys/known_hosts`, a new file that the
attempt makes with `O_EXCL`.

#### Scenario: A key file that exists
- **WHEN** `keys/known_hosts` exists already
- **THEN** the attempt does not write over its data

### Requirement: Cleanup of an attempt
Cleanup SHALL act only through the two held directories: it empties `keys`, and
`checkout` unless it was published.

#### Scenario: An unpublished attempt
- **WHEN** an attempt ends without publication
- **THEN** `keys` and `checkout` are empty

### Requirement: No truncation in cleanup
Cleanup SHALL unlink the entries and never truncate a file, so a file that
another name links to keeps its data.

#### Scenario: A linked file
- **WHEN** another name links to a file of the slot
- **THEN** that file keeps its data

### Requirement: Other entries of a slot
No name of the slot SHALL be removed, and no other entry of it is touched.

#### Scenario: A file of another process
- **WHEN** another process put a file in the slot
- **THEN** it stays after the cleanup

### Requirement: Slot with other content
A slot with anything else in it, such as what an ended daemon or another process
left, SHALL stay as it is.

#### Scenario: A dirty slot
- **WHEN** a slot holds other content
- **THEN** the attempt leaves it

### Requirement: Next slot for an attempt
An attempt that finds a slot with other content SHALL take another slot.

#### Scenario: A dirty slot
- **WHEN** a slot holds other content
- **THEN** the attempt takes another slot

### Requirement: Publication of its own checkout
Publication SHALL rename `checkout` only while that name still names the
attempt's own directory.

#### Scenario: A replaced staging directory
- **WHEN** the staging directory was replaced
- **THEN** it is not published or removed

### Requirement: No replacement at the destination
The clone SHALL be published with a rename that never replaces what is at the
destination (`renameat2` with `RENAME_NOREPLACE`, `renameatx_np` with
`RENAME_EXCL` on macOS).

#### Scenario: A clone
- **WHEN** it is published
- **THEN** the rename replaces nothing

### Requirement: Content that appeared at the destination
Content that appeared at the destination meanwhile SHALL answer `409`.

#### Scenario: An empty directory
- **WHEN** an empty directory appears at the destination during the clone
- **THEN** the answer is `409` and it is not replaced

### Requirement: Process group of a clone
Git SHALL run in a process group of its own, with a time limit.

#### Scenario: A clone that runs too long
- **WHEN** the clone runs past its bound
- **THEN** its processes end and the push is tried again

### Requirement: End of the clone group
The group SHALL be killed when the clone ends, runs past its bound, or its
request is cut off.

#### Scenario: A cut off request
- **WHEN** the request is cut off
- **THEN** the processes end and the staging goes

### Requirement: Wait for the clone group
The leader of the group SHALL be reaped.

#### Scenario: An ended clone
- **WHEN** the clone ends
- **THEN** the leader is reaped

### Requirement: Wait for the group of a clone
The attempt SHALL wait a bounded time for the group to be gone, once.

#### Scenario: An ended clone
- **WHEN** the clone ends
- **THEN** the attempt waits for the group once before it goes on

### Requirement: Group held through the wait
The attempt SHALL keep the group until that wait is over, so a request cut off
during the wait still ends the group before the staging directory goes.

#### Scenario: A cut off during the wait
- **WHEN** the request is cut off during the wait
- **THEN** the group ends before the staging directory goes

### Requirement: Clone group that stays
A group still there after the wait SHALL fail the attempt, and the error says so
after any timeout.

#### Scenario: A group that does not end
- **WHEN** the group is still there
- **THEN** the attempt fails and its error says so

### Requirement: Staging directory of a group that stays
The staging directory SHALL stay where a group is still there after the wait.

#### Scenario: A group that does not end
- **WHEN** the group is still there
- **THEN** the staging directory stays

### Requirement: SSH command of a clone
The default SSH command of the clone SHALL be the `ssh_bin` of the daemon with
`BatchMode=yes`, `StrictHostKeyChecking=yes` and `UpdateHostKeys=no`: it refuses
an unknown host key and writes no `known_hosts` file.

#### Scenario: An unknown host key
- **WHEN** the Git host key is unknown
- **THEN** the clone fails and no `known_hosts` file is written

### Requirement: Scope of the clone keys
The `known_hosts` lines of the request SHALL be trusted only by the clone and
the later fetches of its checkout: they go to `.git/ariadne-known-hosts`, which
`core.sshCommand` of the checkout names, with the same policy.

#### Scenario: A later fetch
- **WHEN** the checkout fetches later
- **THEN** it trusts these keys and the user keys file is unchanged

### Requirement: GIT_SSH_COMMAND of the host
A `GIT_SSH_COMMAND` of the host daemon SHALL be kept as it is.

#### Scenario: A set command
- **WHEN** the host daemon has `GIT_SSH_COMMAND`
- **THEN** the clone uses it

### Requirement: Existing checkout at the destination
A destination that holds a checkout of the same forge repository SHALL be
registered.

#### Scenario: A checkout of the repository
- **WHEN** the destination holds a checkout of the same repository
- **THEN** it is registered

### Requirement: No clone over an existing checkout
Nothing SHALL be cloned at a destination that holds a checkout of the same forge
repository.

#### Scenario: A checkout of the repository
- **WHEN** the destination holds a checkout of the same repository
- **THEN** nothing is cloned there

### Requirement: Remote of an existing checkout
The remote that names the forge repository of an existing checkout MUST be the
remote the forge is read from: `origin`, else the only remote.

#### Scenario: Another origin
- **WHEN** `origin` of the checkout names another repository
- **THEN** it is not taken

#### Scenario: Another first URL
- **WHEN** the first URL of the remote names another repository
- **THEN** the checkout is not taken

### Requirement: Other content at the destination
A destination that holds other content SHALL answer `409`.

#### Scenario: Other content
- **WHEN** the destination holds other files
- **THEN** the answer is `409` and other clones still run

### Requirement: Content of a refused destination
Nothing in a destination that holds other content SHALL change.

#### Scenario: Other content
- **WHEN** the destination holds other files
- **THEN** the directory is unchanged

### Requirement: Answer of a failed clone
A failed clone SHALL answer `502` and name its cause as a setup clone does (see
"Cause of a failed setup clone").

#### Scenario: A missing branch
- **WHEN** the base branch is not there
- **THEN** the answer is `502` with that cause

### Requirement: Forge check before publication
Before it publishes a clone, the host SHALL check that the forge read from the
clone names the repository.

#### Scenario: A rewritten URL
- **WHEN** the Git of the host rewrites the URL to a mirror
- **THEN** the checkout keeps its forge

### Requirement: Registration of a clone
The host SHALL register the checkout on the base branch with that forge.

#### Scenario: A new clone
- **WHEN** the clone is published
- **THEN** the repository is registered

### Requirement: Answer of a new clone
The host SHALL answer `201` with the `RepositoryDto` after it registers a clone.

#### Scenario: A new clone
- **WHEN** the clone is published
- **THEN** the answer is `201` with the repository

### Requirement: Clone of a registered checkout
A checkout that the host already registered on that branch SHALL read its forge
again.

#### Scenario: A second clone request
- **WHEN** the checkout is registered
- **THEN** the host reads its forge again

### Requirement: Answer for a registered checkout
The clone route SHALL answer `200` for a checkout that the host already
registered on that branch.

#### Scenario: A second clone request
- **WHEN** the checkout is registered
- **THEN** the answer is `200`

### Requirement: Pairing of a new checkout
The new checkout SHALL then pair by the repository match (see "Forge repository
match").

#### Scenario: A cloned repository
- **WHEN** the clone is registered
- **THEN** the checkout pairs with the local repository

### Requirement: Settings of a new checkout
The new checkout SHALL take its settings and learned permissions (see "Learned
permission push").

#### Scenario: A cloned repository
- **WHEN** the clone is registered
- **THEN** the settings and learned permissions follow

### Requirement: Refused clone
A refused clone SHALL fail the push of the repositories (see "Failed push").

#### Scenario: A refused clone
- **WHEN** the host refuses a clone
- **THEN** the host is `failed`

### Requirement: Error of a refused clone
The error of a refused clone SHALL name `repository <owner>/<name>` and the
reason.

#### Scenario: A failed clone
- **WHEN** the clone of `owner/app` fails
- **THEN** the error names `repository owner/app` and the reason

### Requirement: Retry of a refused clone
The push of a refused clone SHALL be tried again as a failed push is (see "Retry
of a failed push").

#### Scenario: A failed clone
- **WHEN** a clone fails
- **THEN** the daemon tries again

### Requirement: Other repositories beside a refused clone
The other repositories SHALL still take their clone and their settings.

#### Scenario: One refused clone
- **WHEN** one clone is refused
- **THEN** the others are cloned and set

### Requirement: Host with no clone route
A host that does not know the clone route answers `404` or `405`. The error
SHALL then tell the user to update the host.

#### Scenario: An older host
- **WHEN** the route answers `404`
- **THEN** the error says to update the host

### Requirement: Repository created while a host is ready
A local repository created while the host is `ready` SHALL reach it through the
push of local events, with no restart.

#### Scenario: A new local repository
- **WHEN** a repository is created while the host is `ready`
- **THEN** the host gets it with no restart

### Requirement: No deletion on a host
The sync SHALL never delete a checkout or a registration on a host.

#### Scenario: A deleted local repository
- **WHEN** a repository is deleted on `local`
- **THEN** the host keeps its checkout and registration

### Requirement: Clone after setup
The repository push after setup SHALL clone nothing: the sync task of the host
clones what is still missing.

#### Scenario: After a setup
- **WHEN** setup pushes the repository settings
- **THEN** the push clones nothing and the sync clones later

### Requirement: list_hosts tool
The orchestrator seat SHALL have the MCP tool `list_hosts`. It takes no
parameter and gives, for each host in the order of `GET /v1/hosts`, the fields
that `mcp-tool-surface` names.

#### Scenario: A call
- **WHEN** the orchestrator calls `list_hosts`
- **THEN** the hosts come in the order of the host list with those fields

### Requirement: Seats with list_hosts
No other seat SHALL have `list_hosts`.

#### Scenario: Another seat
- **WHEN** a develop agent lists its tools
- **THEN** `list_hosts` is not there

### Requirement: Supplement about list_hosts
The `orchestration` supplement of the orchestrator seat
(`prompts-and-simplified-technical-english`, "Calls of the orchestration
phases") SHALL tell the orchestrator to call `list_hosts` once, before it staffs
its subtasks.

#### Scenario: The supplement
- **WHEN** an orchestrator reads its skill
- **THEN** it says to call `list_hosts` once

### Requirement: Host models route
`GET /v1/hosts/{host}/models` SHALL answer the model catalog of that host, as
`GET /v1/models` does.

#### Scenario: A host catalog
- **WHEN** a client reads the models of a ready host
- **THEN** it has the catalog of that host

### Requirement: Models of local
The models route SHALL answer the catalog of this daemon for `local`.

#### Scenario: Local
- **WHEN** a client reads the models of `local`
- **THEN** it gets this daemon's catalog

### Requirement: Models of a ready host
For a `ready` host, the models route SHALL answer the catalog of its own daemon.

#### Scenario: A ready host
- **WHEN** a client reads its models
- **THEN** the host daemon's catalog comes back

### Requirement: Models of an unknown host
The models route SHALL answer `404` for an unknown name.

#### Scenario: An unknown name
- **WHEN** a client reads models of it
- **THEN** the answer is `404`

### Requirement: Models of a host that is not ready
The models route SHALL answer `503` for a host that is not `ready`, and the
message names its status.

#### Scenario: A down host
- **WHEN** a client reads its models
- **THEN** the answer is `503` and names the status

### Requirement: list_models with a host
The MCP tool `list_models` with `host` SHALL read the host models route.

#### Scenario: A tool call
- **WHEN** the orchestrator calls `list_models` with a host
- **THEN** it reads `/v1/hosts/{host}/models`

### Requirement: Supplement about host models
The `orchestration` supplement SHALL tell the orchestrator to call `list_models`
once for each ready host.

#### Scenario: Two ready hosts
- **WHEN** the orchestrator staffs its subtasks
- **THEN** its skill says to read each ready host once

### Requirement: Staffing with host models
The supplement SHALL tell the orchestrator to staff models that at least one
ready host lists.

#### Scenario: A model no host lists
- **WHEN** the orchestrator picks models
- **THEN** its skill says to take one that a ready host lists

### Requirement: No host on a created task
The supplement SHALL tell the orchestrator to omit the `host` of `create_task`
unless the task must run on one host.

#### Scenario: A task that can run anywhere
- **WHEN** the orchestrator creates it
- **THEN** its skill says to give no `host`

### Requirement: Manual of far hosts
The manual at `docs/hosts.md` SHALL tell users how a task sends its subtasks to
other hosts, and how to put a whole task on one host.

#### Scenario: The page
- **WHEN** a user reads `docs/hosts.md`
- **THEN** it explains both

### Requirement: Time of the placement
The daemon SHALL choose the host when the task can start, not when the task is
created: once its parent, where it has one, and its dependencies let the task
start, the scheduler makes the task `ready` and asks for its host.

#### Scenario: Dependencies
- **WHEN** the dependencies of a task finish
- **THEN** then the task gets its host

### Requirement: Task before its placement
Until it gets a host, a task SHALL be a record of this daemon with
`host_pending`.

#### Scenario: A waiting task
- **WHEN** a task waits for its dependencies
- **THEN** it has `host_pending`

### Requirement: Pinned task
`local` or a host name SHALL pin the task at its create, with the checks of a
pinned create (see "Host check before a far task", "Task with no parent on a
named host").

#### Scenario: A named host
- **WHEN** a create names a host
- **THEN** the task is pinned to it

### Requirement: Order of placements
One task SHALL be placed at a time, the oldest first, so tasks that can start
together count each other and spread over the free hosts.

#### Scenario: Creates that arrive together
- **WHEN** several tasks can start together
- **THEN** they spread over the hosts

### Requirement: Duration of a placement
Each placement SHALL last until the task has its host.

#### Scenario: A placement
- **WHEN** a placement runs
- **THEN** no other placement starts until the task has its host

### Requirement: Placement on local
A task that the placement puts on `local` SHALL start as any other local task.

#### Scenario: Local chosen
- **WHEN** the daemon picks `local`
- **THEN** the task starts here

### Requirement: Placement on a far host
A task that the placement puts on a far host SHALL go there by the handoff of a
move (see "Worker draft of a move", "Swap of the owner"), with its id and
branch.

#### Scenario: A far host chosen
- **WHEN** the daemon picks a far host
- **THEN** the task goes there with its id and branch

### Requirement: Host that does not take a task
A host that does not take a placed task SHALL be left out, and the next best one
is tried.

#### Scenario: A refused handoff
- **WHEN** the chosen host does not take the task
- **THEN** the next best host is tried

### Requirement: Task on the branches of unfinished upstreams
A task that starts on the branches of its unfinished upstreams
(`goal-and-task-lifecycle`, "Start on the upstream branches") SHALL be placed on
`local` only, where those branches are.

#### Scenario: A stacked task
- **WHEN** a task starts on an upstream branch
- **THEN** it runs where the branch is

### Requirement: Upstream that fails while a task waits for local
While such a task waits for `local`, an upstream that fails or is cancelled
SHALL fail it.

#### Scenario: A cancelled upstream
- **WHEN** an upstream of the waiting task is cancelled
- **THEN** the task fails

### Requirement: Upstream that leaves its request column
While such a task waits for `local`, an upstream that leaves its request column
SHALL return it to `pending`.

#### Scenario: An upstream that goes back
- **WHEN** an upstream leaves its request column
- **THEN** the task waits again and gets no host

### Requirement: Finished upstreams of a waiting task
Once every upstream of such a task finished, the daemon SHALL be able to place
it on any host.

#### Scenario: All upstreams finished
- **WHEN** the last upstream finishes
- **THEN** the daemon can choose a host other than `local`

### Requirement: Retry of a placed task
Once a task has its host, a retry SHALL NOT choose again. The move route moves
it (see "Move route").

#### Scenario: A retry
- **WHEN** a placed task is retried
- **THEN** it stays on its host

### Requirement: Staffing edit of a task with no host
An edit of the staffing SHALL get the checks of a create that no host could run
(see "Create that no host can run") while the task has no host.

#### Scenario: A model that no host runs
- **WHEN** an edit staffs a model that no host runs
- **THEN** it is refused

### Requirement: Edit and placement order
An edit and a placement SHALL run one at a time.

#### Scenario: An edit during a placement
- **WHEN** an edit arrives during a placement
- **THEN** it waits for the placement

### Requirement: Edit during the send to a far host
An edit that waits while the task goes to a far host SHALL answer `409`.

#### Scenario: An edit that meets the send
- **WHEN** the task goes to a far host
- **THEN** the edit answers `409`

### Requirement: Copies under an edit during a send
An edit that waits while the task goes to a far host SHALL change neither copy.

#### Scenario: An edit that meets the send
- **WHEN** the task goes to a far host
- **THEN** no copy changes

### Requirement: Other edits of a waiting task
Each other edit of a task with no host SHALL make the daemon look at the hosts
again.

#### Scenario: An edit of a waiting task
- **WHEN** a task that waits for a host is edited
- **THEN** the daemon looks at the hosts again

### Requirement: Eligible host
A host SHALL be eligible only when all of these are true: its `status` is
`ready`; it is not `held`; it holds a checkout of the repository of the task by
the repository match; and it lists every staffed model, turned on.

#### Scenario: A held host
- **WHEN** a host is held
- **THEN** it gets no task

#### Scenario: No checkout
- **WHEN** a host has no checkout of the repository
- **THEN** it gets no task

#### Scenario: A model turned off
- **WHEN** a host turned a staffed model off
- **THEN** it gets no task

### Requirement: Title support of an eligible far host
For a task with title provenance, a far host MUST also list `task-titles-v1`
(see "Title capability").

#### Scenario: No title support
- **WHEN** a host lacks `task-titles-v1`
- **THEN** it gets only titled tasks

### Requirement: Repositories and models of local
`local` SHALL hold its own repositories.

#### Scenario: Local
- **WHEN** the daemon checks `local`
- **THEN** it takes its own repositories

### Requirement: Model list of local
`local` SHALL list the models of its own catalog.

#### Scenario: Local
- **WHEN** the daemon checks `local`
- **THEN** it takes its own catalog

### Requirement: Model that no catalog lists
A model written by hand that no catalog lists SHALL run only on a pinned host.

#### Scenario: A hand-written model
- **WHEN** no catalog lists the model and no host is named
- **THEN** no host is eligible

### Requirement: Host that does not answer reads
A host that does not answer the eligibility reads SHALL NOT be eligible.

#### Scenario: A silent host
- **WHEN** a host does not answer
- **THEN** it gets no task

### Requirement: Ranking of eligible hosts
The eligible hosts SHALL rank in this order: the fewest active tasks per core;
then pressure `ok` before `warn`; then the lowest `cpu_percent`; then the name.

#### Scenario: Fewer tasks per core
- **WHEN** a warning host has fewer tasks per core than a calm one
- **THEN** the warning host ranks first

#### Scenario: Equal tasks per core
- **WHEN** a calm and a warning host have equal tasks per core
- **THEN** the calm one ranks first

#### Scenario: A tie
- **WHEN** two hosts tie on tasks and pressure
- **THEN** the lower CPU use wins, and then the name

### Requirement: Ranking of a host with no stats
A host with no `stats` SHALL count as one core, with a CPU use after every
measured one.

#### Scenario: No stats
- **WHEN** a host has no `stats`
- **THEN** it counts as one core

### Requirement: Ranking of a host with no pressure
A host with no `pressure` SHALL count as `ok`.

#### Scenario: No pressure
- **WHEN** a host has no `pressure`
- **THEN** it ranks as `ok`

### Requirement: Active tasks of a host
The active tasks of a host SHALL be the tasks of this daemon that run there or
are free to start there, pinned or not: `ready`, `in_progress`, or `pending`
with every dependency finished, with no parent or under a parent that lets it
start.

#### Scenario: A pinned ready task
- **WHEN** a pinned task is `ready` on a host
- **THEN** it counts for that host

### Requirement: Far task before authorization
A far task SHALL be `pending` until its worker takes the authorization.

#### Scenario: An unauthorized draft
- **WHEN** the worker has not taken the authorization
- **THEN** the far task is `pending`

### Requirement: Tasks that are not active
A task that waits for its dependencies or for the pass of the fan-out step of
its parent SHALL NOT be active, and neither is a task with no host yet. A task
that waits for its approval or for its subtasks runs no agent, and is not active
either.

#### Scenario: A waiting task
- **WHEN** a task waits for dependencies
- **THEN** it does not count on its host

#### Scenario: A parent that waits for its subtasks
- **GIVEN** two hosts with the same cores, and a parent on this daemon that
  waits for two subtasks
- **WHEN** the daemon ranks the hosts
- **THEN** the parent does not count for this daemon

### Requirement: Tasks sent by another daemon
A task that another daemon sent here SHALL NOT be active, and neither is a
subtask that this daemon made for it.

#### Scenario: A worker draft
- **WHEN** another daemon sent a draft here
- **THEN** it does not count

### Requirement: Create that no host can run
A create that no host could ever run SHALL answer `409`: a host is left out for
each reason of eligibility but its hold.

#### Scenario: No host for the task
- **WHEN** no host could ever run the task
- **THEN** the answer is `409`

### Requirement: No task from a create that no host can run
A create that no host could ever run SHALL make no task.

#### Scenario: No host for the task
- **WHEN** no host could ever run the task
- **THEN** no task is made

### Requirement: Message of a refused create
The message of that refusal SHALL give each host and the reason.

#### Scenario: Two refusals
- **WHEN** two hosts cannot run the task
- **THEN** the message names each one with its reason

#### Scenario: A host with no error of its own
- **WHEN** the error of a host does not name it
- **THEN** the refusal names it

### Requirement: Model not in agent:model form
A model that is not written `<agent>:<model>` SHALL answer `400` first.

#### Scenario: A bare model
- **WHEN** a create names a model with no agent
- **THEN** the answer is `400`

### Requirement: Held host at a create
A held host SHALL count at a create, since its hold lifts.

#### Scenario: Every host held
- **WHEN** every host is held
- **THEN** the create makes the task

### Requirement: Wait for an eligible host
A task that can start while no host is eligible SHALL stay `ready` with
`host_pending` and the reason `Waiting: no host is free for this task.`, then
each host with its reason.

#### Scenario: Every host held
- **WHEN** a task can start and every host is held
- **THEN** it waits with that reason

### Requirement: Held host in the wait reason
A held host SHALL be named in the wait reason with its metrics and no values.

#### Scenario: A memory hold
- **WHEN** a host is held for memory
- **THEN** the reason names memory with no value

### Requirement: Next look for a host
The daemon SHALL look again for a host when a host reports that it is `ready`
and not held, and on each pass of the scheduler.

#### Scenario: A hold that lifts
- **WHEN** a host reports `ready` and not held
- **THEN** the daemon places the waiting task

### Requirement: Placement in maintenance
A daemon in maintenance SHALL place no new task.

#### Scenario: Maintenance
- **WHEN** the daemon is in maintenance
- **THEN** waiting tasks get no host

### Requirement: Host pending flag
`TaskDto.host_pending` SHALL be true while the task has no host, and `host` is
then `local` (`goal-and-task-lifecycle`, "Pending host of a task").

#### Scenario: No host yet
- **WHEN** a task has no host
- **THEN** `host_pending` is true and `host` is `local`

#### Scenario: A created task answer
- **WHEN** a tool answers a created task
- **THEN** it says its standing

### Requirement: Event of the placement
`task_updated` SHALL publish the task with the host it gets.

#### Scenario: A placement
- **WHEN** the task gets its host
- **THEN** `task_updated` has the host

### Requirement: Inputs of a placement
The placement of a task SHALL take the repository, the staffed models, whether
its steps hold a fan-out step, its title provenance, and the hosts to leave out.

#### Scenario: Excluded hosts
- **WHEN** a placement leaves out hosts
- **THEN** none of them is chosen

### Requirement: Result of a placement
The placement of a task SHALL give the chosen host, or the reason for each host
that is not eligible.

#### Scenario: No eligible host
- **WHEN** no host is eligible
- **THEN** the result has a reason for each

### Requirement: Move route
`POST /v1/tasks/{id}/move` with `MoveTaskRequest { host }` SHALL move a task to
another host and answer its `TaskDto`. `host` is `local` or a host name.

#### Scenario: A move to a far host
- **WHEN** a client moves a local task to a far host
- **THEN** the answer is its `TaskDto` with the new host, and its id, ticket,
  agents and dependencies stay

### Requirement: Move with no host
An omitted `host` SHALL place the task with its current host left out (see
"Inputs of a placement").

#### Scenario: No host named
- **WHEN** a move has no `host`
- **THEN** the task goes to another eligible host

#### Scenario: Hosts that placement skips
- **WHEN** a worker lacks `task-moves-v1` or `task-titles-v1`, or is another
  name of the current worker
- **THEN** placement skips it

### Requirement: Move of a task with no host
A task with no host yet is on none, so a move to any host, `local` too, SHALL
pin it there.

#### Scenario: A pin by a move
- **WHEN** a user moves a task with no host
- **THEN** the task is on the host that the move names

### Requirement: Other name of the worker of a task
A far host that a placement gives can be another name of the worker of the task.
The daemon SHALL then leave that host out too, and place the task again.

#### Scenario: A second name
- **WHEN** placement gives another name of the worker
- **THEN** the daemon places again without it

### Requirement: Who can move a task
The orchestrator and the user MAY move a task, and SHALL NOT be required to move
one.

#### Scenario: The user
- **WHEN** the user moves a task
- **THEN** the daemon accepts the request

### Requirement: One move or placement at a time
Moves and placements SHALL run one at a time.

#### Scenario: Two moves
- **WHEN** two moves arrive together
- **THEN** the second runs after the first ends

### Requirement: Read of a task under the move lock
Each move SHALL read the task under the lock that lets moves and placements run
one at a time.

#### Scenario: Two moves
- **WHEN** two moves arrive together
- **THEN** the second reads the task after the first ends

### Requirement: Movable tasks
A task SHALL move only where it has no running agent session, and only in the
status `pending`, `ready` or `failed`.

#### Scenario: Another status
- **WHEN** a task is in another status
- **THEN** it does not move

### Requirement: Move of a task on a held host
A `ready` task that waits on a held host SHALL move too.

#### Scenario: A held host
- **WHEN** a `ready` task waits on a held host
- **THEN** it can move

### Requirement: Refused move of a task
The daemon SHALL refuse every other task with `409` and a reason.

#### Scenario: A running agent
- **WHEN** a task with a running agent is moved
- **THEN** the answer is `409` with a reason

### Requirement: Other refused moves
The daemon SHALL also refuse with `409` each case of this list:

```
a task that another daemon owns, and a subtask of it
a far task that its worker made for a far parent
a task that has a subtask
a legacy mirror, and the task that runs it on its host
the task of a pull request operation
a task whose cancel waits for its worker
a task that moves already (before the daemon places it or sends a draft)
a move to the host the task is on or to another host name of its worker
a subtask whose parent is finished or cancelled
```

#### Scenario: Another name of the worker
- **WHEN** a move names another host name of the task's worker
- **THEN** the answer is `409`

#### Scenario: A task that moves already
- **WHEN** a move waits and another arrives
- **THEN** the second is refused

#### Scenario: A task with a subtask
- **GIVEN** a `failed` task with one `finished` subtask
- **WHEN** a move of the task arrives
- **THEN** it is refused, and the reason says that the task has a subtask

#### Scenario: A subtask of a far task
- **GIVEN** a subtask that `box` made for a far task
- **WHEN** a move takes the subtask to this daemon
- **THEN** it is refused, and the subtask stays on `box`

### Requirement: Checks of the new host
The new host of a move MUST pass the checks of a pinned create (see "Host check
before a far task", "Task with no parent on a named host").

#### Scenario: A host that cannot take it
- **WHEN** a move names a host that fails a check
- **THEN** the move is refused and nothing changes

### Requirement: Unknown host or model of a move
A move with an unknown host or model SHALL answer `400`.

#### Scenario: An unknown host
- **WHEN** a move names a host that does not exist
- **THEN** the answer is `400`

### Requirement: Ineligible host of a move
A move to a host that is not eligible SHALL answer `409`.

#### Scenario: A down host
- **WHEN** a move names a down host
- **THEN** the answer is `409`

### Requirement: Far host of a move
A far host of a move MUST also list `task-moves-v1` in its protocol (see "Remote
task protocol"), else `409` names the upgrade.

#### Scenario: No move support
- **WHEN** the far host lacks `task-moves-v1`
- **THEN** the answer is `409` and names the upgrade

### Requirement: Effect of a refused move
A refused move SHALL change nothing: the task stays on its old host, and no copy
on the new host can start.

#### Scenario: A refused move
- **WHEN** a move is refused
- **THEN** the task is as before and no new copy can start

### Requirement: Waiting move code
A `409` with the error code `move_pending` SHALL be no refusal: the move waits
for the old host (see "Unanswered revoke").

#### Scenario: A waiting move
- **WHEN** an answer has `move_pending`
- **THEN** the move waits for the old host

#### Scenario: A lost revoke answer
- **WHEN** a revoke of a copy with no authorization gets no answer
- **THEN** the code is `move_pending`

### Requirement: Codes of a refused move
Every refusal of a move SHALL have another code than `move_pending`.

#### Scenario: An authorized copy on a silent host
- **WHEN** the host does not answer and the copy has authorization
- **THEN** the code is `conflict`

### Requirement: Worker draft of a move
A move to a far host SHALL send a worker draft with `moved` in
`CreateRemoteTaskRequest`: a new move id, the start column
(`scheduler-attention-and-watchdogs`, "Start of a moved task"), the branch of
the task and the daemon ID of the worker that the endpoint named.

#### Scenario: A move
- **WHEN** the daemon sends the draft
- **THEN** it has a move id, the start column, the branch and the worker ID

### Requirement: Draft for another worker
Another worker SHALL refuse the draft of a move with `409`.

#### Scenario: Another worker behind the endpoint
- **WHEN** another daemon gets the draft
- **THEN** it answers `409`

### Requirement: No copy on another worker
Another worker SHALL make no copy of the draft of a move.

#### Scenario: Another worker behind the endpoint
- **WHEN** another daemon gets the draft
- **THEN** it makes no copy

### Requirement: Owner of an accepted draft
The source SHALL take the draft of a move only where its answer names the worker
of the move as owner.

#### Scenario: An answer of another owner
- **WHEN** the answer to a draft names another owner
- **THEN** the source does not take the draft

### Requirement: Branch of a draft
The branch of a draft SHALL be the stored one; a create that its worker has not
acknowledged takes the branch that its worker names it with.

#### Scenario: A renamed task
- **WHEN** a task was renamed
- **THEN** it keeps its branch on every host

#### Scenario: An unacknowledged create
- **WHEN** a create with no acknowledgment moves
- **THEN** it takes the branch that the worker names it with

### Requirement: Draft without authorization
The draft of a move SHALL have no authorization, so it cannot start.

#### Scenario: A draft
- **WHEN** the worker holds it
- **THEN** it does not start

### Requirement: Record before the draft
The source SHALL record the draft before it sends it.

#### Scenario: A lost answer
- **WHEN** the answer of the draft is lost
- **THEN** the record lets the draft be revoked

### Requirement: Draft of an unfinished move
A move that does not finish SHALL give the record of its draft up.

#### Scenario: A draft whose answer is lost
- **WHEN** the move cannot finish
- **THEN** the record is given up

### Requirement: Revoke of an unfinished draft
The follower of the host SHALL revoke the draft of a move that does not finish.

#### Scenario: A draft whose answer is lost
- **WHEN** the move cannot finish
- **THEN** the draft is revoked

### Requirement: Drafts of moves that a stop ended
A daemon start SHALL give up the drafts of local moves that a stop ended.

#### Scenario: A restart during a move
- **WHEN** the daemon starts after a stop during a local move
- **THEN** the move waits for its host or gives up its draft

### Requirement: Revoke of earlier copies before a draft
Before it sends a draft, the move SHALL revoke each copy of the task that the
new worker still holds from an earlier move, under any host name of that worker.

#### Scenario: A draft under another name
- **WHEN** an abandoned draft exists under another host name of the worker
- **THEN** it is revoked before the new draft

### Requirement: Move after a caller hangs up
A move SHALL run to its end also where its caller hangs up.

#### Scenario: A hung-up caller
- **WHEN** the client closes the request
- **THEN** the move goes on to its end

### Requirement: Mark of a move off a worker
A move off a worker SHALL hand the old copy off first: in one write, the source
marks the reference as moving, with the plan of the move, and reads its
authorization state as the mark finds it.

#### Scenario: A move to local
- **WHEN** a far task moves to this daemon
- **THEN** its copy on the host is cancelled

### Requirement: Reference while marked
While a reference is marked as moving, no worker answer SHALL be cached on it.

#### Scenario: A late answer
- **WHEN** a worker answers about a moving task
- **THEN** the reference does not take the answer

### Requirement: Authorization of a moving reference
While a reference is marked as moving, no authorization SHALL be claimed for it.

#### Scenario: A moving task
- **WHEN** the scheduler looks at a moving task
- **THEN** it claims no authorization for it

### Requirement: Controls of a moving reference
While a reference is marked as moving, its controls SHALL answer `409`.

#### Scenario: A control during a move
- **WHEN** a user controls a moving task
- **THEN** the answer is `409`

### Requirement: Revoke of the old copy
The old worker SHALL revoke its copy with `POST /v1/remote-tasks/{id}/revoke`.

#### Scenario: A move off a worker
- **WHEN** the source revokes the old copy
- **THEN** it posts the revoke

### Requirement: Fields of a revoke
The revoke SHALL name the daemon ID of the worker, the move id of the copy, the
move that revokes it, and the `updated_at` of the copy as the source read it.

#### Scenario: A revoke
- **WHEN** the source posts it
- **THEN** it has these four values

### Requirement: Revoke by another worker
Another worker behind the endpoint SHALL answer a revoke with `409`.

#### Scenario: A revoke for another worker
- **WHEN** another daemon gets the revoke
- **THEN** it answers `409`

### Requirement: Worker of a revoke answer
The source SHALL take an answer to a revoke only from the worker it named.

#### Scenario: An answer of another worker
- **WHEN** another worker answers the revoke
- **THEN** the source does not take the answer

### Requirement: First revoke answered by another worker
The answer of another worker SHALL refuse the first revoke of a move.

#### Scenario: Another worker on the first try
- **WHEN** another worker answers the first revoke
- **THEN** the move is refused

### Requirement: Waiting move and another worker
The answer of another worker SHALL NOT end a move that waits: that move waits
for the named worker.

#### Scenario: A waiting move
- **WHEN** another worker refuses the revoke of a waiting move
- **THEN** the move keeps waiting

### Requirement: Cancel of the copy on the worker
In one write the worker SHALL cancel the copy, so the copy never starts after
this.

#### Scenario: An authorization under way
- **WHEN** an authorization of the copy is under way at the revoke
- **THEN** the revoked copy never starts

### Requirement: Repeated revoke
The same revoke again SHALL answer the same.

#### Scenario: A second revoke
- **WHEN** the same revoke arrives again
- **THEN** the answer is the same

### Requirement: Copy that refuses the revoke
The worker SHALL leave the copy as it is where the copy started, has a running
agent, ended, or changed since that `updated_at`.

#### Scenario: A started copy
- **WHEN** the copy started on its worker
- **THEN** it is not revoked

#### Scenario: A lost changed answer
- **WHEN** the answer about a change is lost
- **THEN** the worker keeps the change

### Requirement: Move of a copy that cannot be revoked
The move SHALL be refused where the copy started, has a running agent, ended, or
changed since that `updated_at`.

#### Scenario: A started copy
- **WHEN** the copy started on its worker
- **THEN** it does not move

#### Scenario: A change during the move
- **WHEN** the copy changed on the worker
- **THEN** the move is refused

#### Scenario: A lost changed answer
- **WHEN** the answer about a change is lost
- **THEN** the move ends

### Requirement: Move of an authorized copy
A copy with authorization, or whose authorization the source claimed, SHALL move
only where its worker answers the revoke. Where the revoke cannot go out, the
move answers `409`.

#### Scenario: An unreachable worker
- **WHEN** an authorized copy is on a host that does not answer
- **THEN** the move answers `409`

#### Scenario: A claimed authorization
- **WHEN** the source claimed the authorization
- **THEN** the copy stays on that host

### Requirement: Move off a worker without move support
A move off a worker that answers and does not list `task-moves-v1` SHALL answer
`409` and name the upgrade. Such a worker cannot check which worker a request is
for, nor record a revoke of a copy it does not hold.

#### Scenario: An older worker
- **WHEN** the worker lacks `task-moves-v1`
- **THEN** the move answers `409` with the upgrade

### Requirement: Unauthorized copy on a silent worker
A copy with no authorization cannot start, so a move off a worker that does not
answer SHALL record the copy as revoked.

#### Scenario: An unreachable host
- **WHEN** an unauthorized copy moves off a host that does not answer
- **THEN** the move records the revoke

### Requirement: Revoke by the follower
The follower of the host SHALL revoke a recorded copy when the host is `ready`
again (see "Read of far tasks on the next ready"), where the host still names
that worker, and end it also where it started.

#### Scenario: The host returns
- **WHEN** the host is `ready` again and names the worker
- **THEN** the follower revokes the copy

### Requirement: No request to an old worker
A worker without `task-moves-v1` SHALL get no request for the copy, not even a
plain cancel: such a worker cannot check which worker a request is for, so a
plain cancel could reach the current copy of the task on another worker behind
the endpoint.

#### Scenario: An older worker
- **WHEN** a recorded copy is on a worker without `task-moves-v1`
- **THEN** no request is sent

### Requirement: Record for an old worker
The record of a copy on a worker without `task-moves-v1` SHALL stay.

#### Scenario: A record for an older worker
- **WHEN** the worker of a recorded copy does not list `task-moves-v1`
- **THEN** the record stays

### Requirement: Unauthorized copy on an old worker
The copy on a worker without `task-moves-v1`, which has no authorization, SHALL
NOT be able to start.

#### Scenario: A copy on an older worker
- **WHEN** the source holds a record for a copy on an older worker
- **THEN** the copy does not start

### Requirement: Upgrade of an old worker
Once the worker lists `task-moves-v1`, the named revoke SHALL cancel the copy.

#### Scenario: An upgrade
- **WHEN** the worker lists `task-moves-v1` later
- **THEN** the revoke cancels the copy

### Requirement: Copy on an older worker until the upgrade
Until the older worker lists `task-moves-v1`, the copy SHALL stay on it.

#### Scenario: Before the upgrade
- **WHEN** the older worker still does not list `task-moves-v1`
- **THEN** it still has the copy

### Requirement: One host runs the task
Until the named revoke cancels the copy, no two hosts SHALL run the task.

#### Scenario: A moved task with an older copy
- **WHEN** the task moved off an older worker
- **THEN** the old copy and the new one do not both run

### Requirement: Wake of the followers
Each record of a copy to revoke SHALL wake the followers of the hosts when it is
due.

#### Scenario: A new record
- **WHEN** a record is due
- **THEN** the followers wake

### Requirement: Retry of a follower revoke
A follower whose revoke fails, or whose record stays, SHALL try again after the
far retry delay, on a link that stays open too.

#### Scenario: A failed cleanup
- **WHEN** the first cleanup of a draft fails
- **THEN** the follower revokes it later

### Requirement: Unanswered revoke
A revoke that went out and got no answer SHALL leave the move waiting, whatever
the authorization of the copy.

#### Scenario: A lost revoke answer
- **WHEN** the revoke goes out and no answer comes
- **THEN** the move waits

### Requirement: Answer of a waiting move
A move that waits for the answer to its revoke SHALL answer `409` with the code
`move_pending` and the reason.

#### Scenario: A lost revoke answer
- **WHEN** the revoke goes out and no answer comes
- **THEN** the answer is `409` `move_pending`

### Requirement: Task of a waiting move
The task of a waiting move SHALL keep its mark.

#### Scenario: A waiting move
- **WHEN** a move waits for its revoke answer
- **THEN** the task stays marked as moving

### Requirement: Changes of a waiting task
The task of a waiting move SHALL take no change.

#### Scenario: A waiting move
- **WHEN** a user edits the task
- **THEN** it takes no change

### Requirement: Resolution of a waiting move
The follower of the old host SHALL ask again when the host answers, and finish
or end the move by the answer.

#### Scenario: The host answers
- **WHEN** the old host answers after a lost revoke
- **THEN** the follower finishes or ends the move

### Requirement: Reference move that a stop ended
A move of a source reference that a daemon stop ended SHALL wait the same way.

#### Scenario: A restart
- **WHEN** the daemon stops during such a move and starts again
- **THEN** the move waits for the old host

### Requirement: Refused create after a move
A create whose send the old worker refuses after its task moved SHALL keep the
task.

#### Scenario: A late refusal
- **WHEN** the old worker refuses a create after the move
- **THEN** the moved task stays

### Requirement: Reservation of a refused create after a move
The source SHALL remove only the unacknowledged reservation of that host and
worker for a create that the old worker refuses after its task moved.

#### Scenario: A late refusal
- **WHEN** the old worker refuses a create after the move
- **THEN** only the reservation of the old host is removed

### Requirement: Record of revoked copies on the worker
The worker SHALL record each copy that a source revoked, by its move id, also a
copy it does not hold yet.

#### Scenario: A revoke of an absent copy
- **WHEN** the worker gets a revoke of a copy it does not hold
- **THEN** it records it

### Requirement: Late create of a revoked copy
A create of a revoked copy that arrives late SHALL make no copy.

#### Scenario: A late create
- **WHEN** the create arrives after the revoke
- **THEN** no copy is made

### Requirement: Revoke of another move id
A revoke that names another move id SHALL leave a later copy as it is.

#### Scenario: A late revoke
- **WHEN** a revoke of an earlier copy arrives after a return
- **THEN** the copy of the return stays

### Requirement: Swap of the owner
After the hand-off, one store write SHALL record the new owner and end the mark.

#### Scenario: A finished move
- **WHEN** the old copy is handed off
- **THEN** one write names the new owner and ends the mark

### Requirement: Task changed since the move read it
That write SHALL refuse a task that changed since the move read it: an edit, a
status or a worker answer.

#### Scenario: An edit during the move
- **WHEN** the task is edited during the move
- **THEN** the move is refused

### Requirement: Local to remote swap
In a move from local to remote, a source reference SHALL replace the local task
record.

#### Scenario: A local task moves away
- **WHEN** the move ends
- **THEN** the task has a reference

### Requirement: Local records after a move to a host
In a move from local to remote, the sessions, transitions and posts of the local
record SHALL go.

#### Scenario: A local task moves away
- **WHEN** the move ends
- **THEN** the task has no local sessions

### Requirement: Remote to local swap
In a move from remote to local, a local task with the same id SHALL replace the
reference.

#### Scenario: A far task comes home
- **WHEN** the move ends
- **THEN** a local task with the same id exists

### Requirement: Remote to remote swap
In a move from remote to remote, the reference SHALL name the new host, its
worker and the move id.

#### Scenario: Between two workers
- **WHEN** the move ends
- **THEN** the reference names the new host, worker and move id

### Requirement: Fields that a move keeps
The task SHALL keep its id, title and its provenance, description, branch, named
base, landing, saved steps, agents, dependencies and parent.

#### Scenario: A moved task
- **WHEN** a task moves
- **THEN** these fields are the same

#### Scenario: A named base on each host
- **GIVEN** a task with no parent, with the named base `release/2.1`
- **WHEN** it moves from `local` to a worker, to a second worker and back to
  `local`
- **THEN** its base in effect is `release/2.1` on each of them

#### Scenario: A subtask that comes home
- **GIVEN** a far subtask whose parent is on `add-search-x1` on this daemon
- **WHEN** it moves to this daemon
- **THEN** its parent is the same, and its base in effect is the local
  `add-search-x1`

### Requirement: Event of a move
The swap write SHALL publish `task_updated` with the new `host`, so `task ls`
and the app show it.

#### Scenario: A move
- **WHEN** it ends
- **THEN** `task_updated` has the new host

### Requirement: Unfinished move
A move that does not finish SHALL end the mark, and the task stays with its old
worker.

#### Scenario: A failed move
- **WHEN** the move fails
- **THEN** the mark ends and the old worker keeps the task

### Requirement: Cached answers after a move
From then on, the source SHALL cache only answers about the copy of the move id
of the reference.

#### Scenario: An answer of an older copy
- **WHEN** an answer names another move id
- **THEN** the source does not cache it

### Requirement: Move id of an authorization
From then on, the authorization of a reference SHALL name its move id.

#### Scenario: An authorization after a move
- **WHEN** the source authorizes a moved task
- **THEN** the authorization names the move id of the reference

### Requirement: Move back to an earlier worker
A move back to a worker that held the task before SHALL revoke the old copy
there first.

#### Scenario: A return
- **WHEN** a task returns to a host that ran it
- **THEN** the old copy there is revoked first

#### Scenario: Two moves before the start
- **WHEN** a task moves two times before it starts
- **THEN** it keeps its start column

### Requirement: Replacement of an old copy
`PUT /v1/remote-tasks/{id}` with `moved` SHALL replace a copy from the same
source that is `cancelled`, or `pending` with no authorization.

#### Scenario: A cancelled copy
- **WHEN** the worker has a cancelled copy from the source
- **THEN** the draft replaces it

### Requirement: New draft of a replaced copy
The replaced copy SHALL become a new draft with a new revision and new agent
rows, so no session of the old copy resumes and no launch it spent counts.

#### Scenario: A replaced copy
- **WHEN** the new draft starts
- **THEN** it has new agents and no old session

### Requirement: Transitions of a replaced copy
A replaced copy SHALL keep its transitions.

#### Scenario: A replaced copy
- **WHEN** a client reads its history
- **THEN** the old transitions are there

### Requirement: Refused replacement of a copy
A copy in any other status SHALL answer `409`.

#### Scenario: A running copy
- **WHEN** the copy is `in_progress`
- **THEN** the answer is `409`

### Requirement: Start of a moved task
On the new host, the task SHALL start by the start column rule
(`scheduler-attention-and-watchdogs`, "Start of a moved task").

#### Scenario: A moved task
- **WHEN** a moved task starts on its new host
- **THEN** it starts at the column of the start column rule

### Requirement: move_task tool
The orchestrator seat SHALL have the MCP tool `move_task` (`mcp-tool-surface`).

#### Scenario: A move by the tool
- **WHEN** the orchestrator calls `move_task`
- **THEN** the answer has the new host

### Requirement: List of sync problems
`sync.problems` SHALL list each push that failed and that no push has repaired
yet, not only the last one, in the order they first failed.

#### Scenario: Every failure
- **WHEN** several pushes fail
- **THEN** each one is a problem until a push repairs it, in the order they
  first failed

### Requirement: Fields of a sync problem
Each problem SHALL have these fields:

```
kind      failure
item      the prefix of the reason, before the first `: `, for example
          `skill coding` or `repository owner/name`
message   the reason after the prefix
at        the RFC 3339 time of the last failure of the item
attempts  counts the failed pushes of the item since it last landed
```
A reason with no prefix takes the item of its push, and the whole reason is the
message.

#### Scenario: A prefixed reason
- **WHEN** a push of the skill `coding` fails
- **THEN** the problem has `item` `skill coding` and the rest as `message`

#### Scenario: A reason with no prefix
- **WHEN** a reason has no `: `
- **THEN** the item is that of the push and the message is the whole reason

### Requirement: Repair of a problem
A push of the item that lands SHALL remove its problem.

#### Scenario: A landed retry
- **WHEN** a failed item lands
- **THEN** its problem is gone

### Requirement: Repair of a repository batch
A push of the repositories SHALL remove the problem of each repository it
repairs, even when another repository in the batch fails.

#### Scenario: One repaired and one failed
- **WHEN** a batch repairs one repository and fails another
- **THEN** only the repaired problem goes

### Requirement: Problems of refused clones
Refused clones SHALL each have their own problem.

#### Scenario: Two refused clones
- **WHEN** two clones are refused
- **THEN** there are two problems

### Requirement: Shorter problem list
The next `host_updated` SHALL carry the shorter list, also where a sync request
or a lost `ready` cuts the retry round of the repair.

#### Scenario: A sync request during a retry
- **WHEN** a sync request cuts the retry that repaired a problem
- **THEN** the next `host_updated` drops it

### Requirement: No failure in sync
When the host is `in_sync`, no failure SHALL be left.

#### Scenario: In sync
- **WHEN** the host is `in_sync`
- **THEN** `problems` has no `failure`

### Requirement: Problems of a host that leaves ready
The problems SHALL stay when the host leaves `ready`, until a push repairs them.

#### Scenario: A host that goes away
- **WHEN** a host with problems leaves `ready`
- **THEN** the problems stay until a push repairs them

### Requirement: Skill warnings as problems
While the host is `in_sync` or `pending_restart`, each skill link warning (see
"Warning for an external Markdown link") SHALL be a problem too: `kind`
`warning`, `item` `skill NAME`, the warning as `message`, the time the warning
appeared as `at`, and `attempts` 0.

#### Scenario: An external link warning
- **WHEN** a skill has a link warning
- **THEN** `problems` has a warning with `attempts` 0

#### Scenario: A host that left ready
- **WHEN** the host leaves `ready`
- **THEN** no warning is listed and `last_in_sync_at` does not change

### Requirement: Blocked agents as problems
Each `blocked` agent (`agent-install`, "Blocked agent in the sync") SHALL be
such a warning problem too, with the item `agent ID` and the cause as `message`.

#### Scenario: A blocked agent
- **WHEN** an agent is `blocked`
- **THEN** `problems` names `agent ID` with the cause

### Requirement: Warnings across a sync request
A sync request SHALL keep the warnings for matching skills and preserve their
times.

#### Scenario: A sync request
- **WHEN** the user asks for a sync
- **THEN** the warnings and their times stay

### Requirement: Last time in sync
`last_in_sync_at` SHALL be the RFC 3339 time of the last change of `state` to
`in_sync`, or null where none occurred.

#### Scenario: Never in sync
- **WHEN** the host was never `in_sync`
- **THEN** `last_in_sync_at` is null

### Requirement: Last time in sync after ready
`last_in_sync_at` SHALL stay when the host leaves `ready`.

#### Scenario: A host that goes down
- **WHEN** the host leaves `ready`
- **THEN** the time stays

### Requirement: Next retry time
`next_retry_at` SHALL be the RFC 3339 time of the next retry of a failed push
while `state` is `failed`, else null.

#### Scenario: A failed host
- **WHEN** `state` is `failed`
- **THEN** `next_retry_at` has the time of the retry

### Requirement: Error beside problems
`error` SHALL keep its value of a failed push, so `ariadne host ls` and the MCP
tool `list_hosts` do not change.

#### Scenario: A failure
- **WHEN** a push fails
- **THEN** `error` has the reason of the last failure

### Requirement: Sync request
`POST /v1/hosts/{name}/sync` SHALL take no body.

#### Scenario: A request
- **WHEN** a client posts the sync request with no body
- **THEN** the daemon takes it

### Requirement: Full push of a sync request
For a `ready` host, a sync request SHALL stop the push under way and start the
full push at once.

#### Scenario: A push at once
- **WHEN** the user asks for a sync
- **THEN** everything is pushed at once

### Requirement: Retry wait of a sync request
For a `ready` host, a sync request SHALL put the retry wait back to the sync
retry delay.

#### Scenario: A reset backoff
- **WHEN** a host has a long retry wait and gets a sync request
- **THEN** the wait is the sync retry delay again

### Requirement: Answer of a sync request
The sync route SHALL answer `202` with the `HostDto` once that push has started.

#### Scenario: An accepted request
- **WHEN** the push starts
- **THEN** the answer is `202` with the `HostDto`

### Requirement: Refusals of a sync request
A sync request for the name `local` SHALL answer `400` in the error envelope.

#### Scenario: Local
- **WHEN** a client syncs `local`
- **THEN** the answer is `400`

### Requirement: Sync request for an unknown host
A sync request for an unknown name SHALL answer `404` in the error envelope.

#### Scenario: An unknown name
- **WHEN** a client syncs an unknown name
- **THEN** the answer is `404`

### Requirement: Sync request for a host that is not ready
A sync request for a host that is not `ready` SHALL answer `409` with the code
`host_not_ready` and a message that names its status, in the error envelope.

#### Scenario: A host that is not ready
- **WHEN** a client syncs a `down` host
- **THEN** the answer is `409` `host_not_ready`

### Requirement: Problems across a sync request
A sync SHALL make no change to `problems`: a push of the item repairs it.

#### Scenario: A sync with a problem
- **WHEN** a sync request arrives
- **THEN** the problem stays until its push lands

### Requirement: Sync route in OpenAPI
The OpenAPI document SHALL carry the sync route and the error envelope for each
refusal.

#### Scenario: The document
- **WHEN** a client reads the OpenAPI document
- **THEN** it has the sync route, its refusals and the problems

### Requirement: Title in a standalone task draft
A source daemon SHALL send the provisional title and its provenance in the
standalone task draft.

#### Scenario: A standalone task
- **WHEN** the source sends its draft
- **THEN** the draft has the title and its provenance

### Requirement: Title capability
A worker SHALL advertise title support as `task-titles-v1`.

#### Scenario: A protocol read
- **WHEN** a client reads the protocol of a worker
- **THEN** it lists `task-titles-v1`

### Requirement: Naming session across a move
Moves SHALL preserve the session that received the first briefing. The new host
can then skip the naming instruction.

#### Scenario: A briefed task that comes home
- **WHEN** a briefed task moves home
- **THEN** its naming session is preserved

### Requirement: Title replacement by the worker
The worker SHALL own title replacement.

#### Scenario: A title from the worker agent
- **WHEN** the worker agent gives a title
- **THEN** the branch does not change

### Requirement: Title update on the source
The `task_updated` event of the worker SHALL update the source reference and
publish the change on the source daemon too.

#### Scenario: A title from the worker agent
- **WHEN** the worker agent gives a title
- **THEN** both daemons have the title

### Requirement: Deletion of a far task
The deletion of a far task SHALL delete its copy on its worker first, and then
the record of the source.

#### Scenario: A failed far task
- **GIVEN** a far task that failed on its worker
- **WHEN** the user deletes it on the source
- **THEN** neither the source nor the worker has the task

### Requirement: Deletion of a far task while its host is away
The deletion of a far task SHALL be refused while its configured host is not
`ready`, and change nothing. A task whose host is no longer configured is
deleted on the source alone.

#### Scenario: A host that does not answer
- **GIVEN** a failed far task whose host is not `ready`
- **WHEN** the user deletes it
- **THEN** the deletion is refused
- **AND** the source and the worker keep the task

### Requirement: Deletion of a copy on its worker
A worker SHALL refuse the deletion of a copy by anyone but its source, and say
that the source owns the task.

#### Scenario: A user of the worker
- **WHEN** the user sends `DELETE /v1/tasks/{id}` to the worker of a far task
- **THEN** the answer is 409 and the copy stays

### Requirement: Named base capability
A worker that takes a named base SHALL advertise it as `named-base-v1` in the
capabilities of its protocol (see "Remote task protocol").

#### Scenario: A protocol read
- **WHEN** a client reads the protocol of a worker
- **THEN** it lists `named-base-v1`

### Requirement: Named base on the worker
The worker SHALL take the `base_branch` of a draft as the named base of that
work, and never the base branch of its own repository in its place.

#### Scenario: A worker repository on another base
- **GIVEN** a worker whose repository is on `main`, and a draft with the
  `base_branch` `feature/search`
- **WHEN** the task runs there
- **THEN** its branch starts at `feature/search` of the remote
- **AND** its gates, its diff and its request use `feature/search`

#### Scenario: A source of an older release
- **GIVEN** a draft with no `base_branch` that a source of an older release sent
  before the worker was updated
- **WHEN** the task runs
- **THEN** the base in effect of the task is the base branch of the worker's
  repository, as before

#### Scenario: A far subtask
- **GIVEN** a draft of a subtask with the `base_branch` `add-search-x1`, in a
  worker repository on `main`
- **WHEN** the subtask runs there
- **THEN** its branch starts at `add-search-x1` of the remote
- **AND** its gates, its diff and its landing use `add-search-x1`, and `main` is
  as before

### Requirement: No creation of a base on a worker
A worker SHALL make and push no base branch for a draft. The source made a named
base at its own create (`repositories-branches-and-worktrees`, "Absent named
base"), and it pushes the branch of a parent (see "Push of the branch of a
parent").

#### Scenario: A base that the worker lacks
- **GIVEN** a worker checkout with no `feature/search`
- **WHEN** it gets a draft with that `base_branch`
- **THEN** it takes the draft and makes no branch `feature/search`

### Requirement: Named base that the remote of a worker lacks
The start of a task on a worker SHALL fail where the remote lacks the named base,
and its error names the branch (`repositories-branches-and-worktrees`, "Visible
start error").

#### Scenario: A base that was not pushed
- **GIVEN** a base that the source made with the forge integration off
- **WHEN** a task on it starts on a worker
- **THEN** the start fails, and the error names the branch
- **AND** the task does not start on the base branch of the worker's repository

### Requirement: Named base support of an eligible far host
For a task with a named base, a far host MUST also list `named-base-v1` (see
"Named base capability").

#### Scenario: No support
- **GIVEN** a far host that lacks `named-base-v1`
- **WHEN** the daemon places a task with a named base
- **THEN** that host does not get the task, and the reason that it gives for the
  host names `named-base-v1`

#### Scenario: A task with no named base
- **WHEN** the daemon places a task with no named base
- **THEN** that host can get the task

### Requirement: Named host with no named base support
A create or a move that names a far host SHALL answer `409` where the task has a
named base and the host lacks `named-base-v1`. The message names the host and
asks for its upgrade.

#### Scenario: A create
- **WHEN** a create with a named base names a host that lacks `named-base-v1`
- **THEN** the answer is `409` with the host and the upgrade, and no task is made

#### Scenario: A move
- **WHEN** a move takes a task with a named base to such a host
- **THEN** the answer is `409`, and the task stays where it is

### Requirement: Base branch of a projected task
A projection SHALL give the `base_branch` that the worker gives. Where the worker
gives none or has not answered yet, the source gives the base in effect by its own
records.

#### Scenario: A named base before the first answer
- **GIVEN** a far task with the named base `feature/search` and no answer of its
  worker
- **WHEN** a client reads the task on the source
- **THEN** `base_branch` is `feature/search`

#### Scenario: A worker of an older release
- **GIVEN** a far task with no named base, in a source repository on `main`, on a
  worker of an older release
- **WHEN** a client reads the task on the source
- **THEN** `base_branch` is `main`

### Requirement: New fields of a setup answer
Each new field of a setup, inspection or review answer SHALL be additive: no
present field changes its name or its form.

#### Scenario: An older reader
- **WHEN** an older reader reads a setup answer with new fields
- **THEN** the fields that it knows keep their form

### Requirement: Format of the setup requests
The format of each existing setup, inspection and review request SHALL be
unchanged.

#### Scenario: An older request
- **WHEN** a client sends a setup request of an earlier release
- **THEN** the daemon accepts it

### Requirement: CLI and a setup answer with no new field
The CLI SHALL read a setup answer that lacks the new fields.

#### Scenario: An older daemon
- **WHEN** a setup answer of an older daemon has no new field
- **THEN** the CLI reads it

### Requirement: Task tree capability
A worker that takes the saved steps, the landing and the parent of a task (see
"Content of a worker draft") SHALL list `task-tree-v1` in the capabilities of
its protocol (see "Remote task protocol").

#### Scenario: A protocol read
- **WHEN** a client reads the protocol of a worker
- **THEN** it lists `task-tree-v1`

### Requirement: Named host with no task tree support
A create or a move that names a far host SHALL be refused where the host lacks
`task-tree-v1`. The refusal names the host and asks for its update. Nothing is
recorded, and nothing changes.

#### Scenario: A create
- **GIVEN** a host `box` that runs the release before
- **WHEN** a create of a subtask names `box`
- **THEN** it is refused, and the refusal names `box` and its update
- **AND** no subtask is made on either daemon

#### Scenario: A move
- **WHEN** a move takes a task to such a host
- **THEN** it is refused, and the task stays where it is

### Requirement: Draft of a source of an older release
A worker SHALL refuse a new draft that has no landing and no saved steps in the
form of this release (see "Content of a worker draft"), as a source of the
release before sends it. The refusal says to update the source, and the worker
makes no task.

#### Scenario: An older source
- **GIVEN** a worker of this release, and a source of the release before
- **WHEN** the source sends a new draft
- **THEN** the worker refuses it, and the refusal says to update the source
- **AND** the worker holds no task of it

### Requirement: Capabilities kept for an older source
The protocol SHALL still list each capability that a source of the release
before needs to send a draft, `goal-less-tasks-v1` too, so that its create
reaches the refusal that names the right daemon to update (see "Draft of a
source of an older release").

#### Scenario: A create on an older source
- **GIVEN** a source of the release before, which checks `goal-less-tasks-v1`
- **WHEN** a create on it names a worker of this release
- **THEN** the create is refused with the sentence of the worker, and not with a
  request to update the worker

### Requirement: Work under way between two releases
A far task that its worker accepted before either daemon was updated SHALL go on
to its end: its reports, its authorization, its cancel and its retry work as
before while the source and the worker run different releases.

#### Scenario: An updated source
- **GIVEN** a far task that runs on a worker of the release before
- **WHEN** the source is updated
- **THEN** the task is still a far task of the source, and its reports arrive
- **AND** the user can cancel or retry it

#### Scenario: A draft that waits
- **GIVEN** a worker draft that waits for its dependency on a worker of the
  release before
- **WHEN** the source is updated, and then the dependency finishes
- **THEN** the draft is authorized, and it runs on its columns

#### Scenario: An updated worker
- **GIVEN** a far task that runs on a worker, and a source of the release before
- **WHEN** the worker is updated
- **THEN** the task keeps its id, and its reports still reach the source

### Requirement: Content of a worker draft
A draft SHALL carry the title, the description, the agents with their skills,
the workflow name, the landing and the saved steps of the task, as the source
saved them: each gate, each member of a parallel step and each subflow
(`workflows`, "Saved steps of a task"). It names the source by its daemon ID,
and for a subtask its parent by id and title. It names the base as "Base of a
worker draft" says.

#### Scenario: A subtask
- **GIVEN** a subtask of the task `Add search`, with the steps `develop`,
  `review` and `land`
- **WHEN** the source sends its draft
- **THEN** the draft has those three steps with their gates, a squash merge as
  its landing, and `Add search` as the title of the parent

#### Scenario: A task with a fan-out step
- **GIVEN** a task with no parent on `specification`, whose landing is a request
- **WHEN** a create names a far host
- **THEN** its draft has the steps of `specification`, with the subflow of
  `plan`, and a request as its landing

#### Scenario: A workflow that the worker lacks
- **GIVEN** a workflow that the catalog of the worker does not have
- **WHEN** a draft of a task on it arrives
- **THEN** the worker takes it: the steps come from the draft

### Requirement: Steps of a far task
A worker SHALL walk the steps of a far task by the rules of `workflows`, as it
walks those of a task of its own: the gates, the approval, the members of a
parallel step, the failure target and the fan-out.

#### Scenario: A failed review
- **GIVEN** a far subtask on `review`
- **WHEN** its reviewer fails the step
- **THEN** the worker moves it to `develop`, and the source shows it on
  `develop`

#### Scenario: A parallel step
- **GIVEN** a far task on a parallel step with two members
- **WHEN** one member completes
- **THEN** the task stays on that step on both daemons until the second member
  ends

### Requirement: Subtasks of a far task
A subtask of a task that runs on a worker SHALL be a task of that worker: the
worker holds it, starts it and lands it on the branch of its parent there. It
needs no draft and no authorization of the source, and it goes to no other host.

#### Scenario: A plan on a worker
- **GIVEN** a task on `specification` that runs on `box`, on its step `plan`
- **WHEN** the agent of `plan` creates two subtasks and passes the step
- **THEN** both run on `box`, and each is cut from the branch of their parent
  there
- **AND** `plan` ends on `box` when both are `finished` or `cancelled`

#### Scenario: A source that is away
- **GIVEN** that task, and a source that is offline
- **WHEN** the agent of `plan` passes the step
- **THEN** the subtasks start

#### Scenario: A tree of three levels
- **GIVEN** a far subtask whose steps hold a fan-out step
- **WHEN** its agent creates a subtask
- **THEN** that subtask runs on the same worker

### Requirement: Named host under a far task
A create of a subtask of a far task SHALL take no host but the one of its
parent. Each other name is refused, and the refusal names the host of the
parent.

#### Scenario: Another host
- **GIVEN** a task that runs on `box`
- **WHEN** a create of a subtask of it names another host
- **THEN** it is refused, and the refusal names `box`

#### Scenario: No host
- **WHEN** a create of a subtask of it names no host
- **THEN** the subtask runs on `box`

### Requirement: Create of a subtask of a far task at the source
A create of a subtask that the user sends to the source for a far parent SHALL
go to the worker of that parent, which applies the rules of a create
(`goal-and-task-lifecycle`, "Creation of a subtask"). The source refuses it
while that host is not `ready`.

#### Scenario: A user create
- **GIVEN** a far task on `box` that waits for the subtasks of `plan`
- **WHEN** the user creates a subtask for it on the source
- **THEN** the worker makes the subtask, and the source shows it under its
  parent

#### Scenario: A host that is down
- **GIVEN** that task, while `box` is `down`
- **WHEN** the user creates a subtask for it
- **THEN** the create is refused and names `box` with its status, and no subtask
  is made

### Requirement: Subtasks of a far task in source views
The source SHALL show each subtask that a worker made for a far task, with its
stable id, its parent and the host, and keep its last known progress, as for
each other far task (see "Referenced tasks in source views", "Last known
state"). It writes the record when the first report of the subtask arrives.

#### Scenario: A new subtask on the worker
- **GIVEN** a far task on `box`
- **WHEN** its agent creates a subtask there
- **THEN** a client of the source sees the subtask under that task, with the
  host `box`

#### Scenario: A subtask made while the link was down
- **GIVEN** a far task on `box`, and a link that is down
- **WHEN** its agent creates a subtask, and then the link returns
- **THEN** the source shows the subtask

### Requirement: Controls of a subtask of a far task
The user SHALL be able to cancel and retry each subtask of a far task at the
source, through the controls of each other far task (see "Worker resolution by
daemon ID", "Cancel intent").

#### Scenario: A cancel
- **GIVEN** a subtask that a worker made for a far task
- **WHEN** the user cancels it at the source
- **THEN** it is `cancelled` on the worker, and then on the source

#### Scenario: A retry
- **GIVEN** such a subtask that failed
- **WHEN** the user retries it at the source
- **THEN** the worker retries it

### Requirement: Task with a fan-out step and no host
A task that names no host and whose saved steps hold a fan-out step SHALL be
placed on `local`, so that each of its subtasks can go to each eligible host.

#### Scenario: A task on specification
- **GIVEN** two ready hosts with no active task
- **WHEN** a create of a task on `specification` names no host
- **THEN** the task runs on this daemon
- **AND** a subtask of it that names no host can go to either host

#### Scenario: A task with no fan-out step
- **WHEN** a create of a task on `develop-review-land` names no host
- **THEN** the daemon can choose any eligible host

#### Scenario: A model that local lacks
- **GIVEN** a model that `box` alone lists
- **WHEN** a create of a task on `specification` staffs it and names no host
- **THEN** it is refused (see "Create that no host can run"), and the refusal
  says that this task runs on a far host only where the create names one

#### Scenario: A local that is held
- **GIVEN** that `local` is held, and a far host that is free
- **WHEN** a task on `specification` that names no host can start
- **THEN** it waits for `local`, and its reason names the hold

### Requirement: Tree on a named host
A create of a task with a fan-out step that names a far host SHALL put the task
there, and with it each subtask (see "Subtasks of a far task").

#### Scenario: A pinned tree
- **WHEN** a create of a task on `specification` names `box`
- **THEN** the task and each of its subtasks run on `box`

### Requirement: Placement of a subtask
A subtask that names no host, of a parent on this daemon, SHALL be placed when
it can start, as each other task that names no host (see "Time of the
placement", "Eligible host").

#### Scenario: Two subtasks
- **GIVEN** a parent on this daemon that passes `plan`, with two subtasks that
  name no host, and two eligible hosts
- **WHEN** both can start
- **THEN** each host gets one

### Requirement: Wait of a far task
The report of a far task SHALL say what the task waits for: the approval of the
user, its subtasks, or nothing. The source shows that wait.

#### Scenario: An approval
- **GIVEN** a task on `specification` that runs on `box`
- **WHEN** its agent of `review-spec` completes the step
- **THEN** a client of the source sees that the task waits for its approval

### Requirement: Approval of a far task
The approval and the send back of a far task SHALL go from the source to its
worker, as the word of the user, and the worker applies the rules of each
(`workflows`, "Approval of a step", "Send back of a step"). A refusal of the
worker returns with its sentence.

#### Scenario: An approval
- **GIVEN** a far task that waits for its approval on `review-spec`
- **WHEN** the user approves it at the source
- **THEN** the task is on `plan` on the worker, by the actor `user`, and the
  source shows it there

#### Scenario: A send back
- **WHEN** the user sends it back at the source with a note
- **THEN** the task is on `specify` on the worker, and its agent gets the note

#### Scenario: A gate that no longer holds
- **GIVEN** a far task whose second gate no longer holds
- **WHEN** the user approves it at the source
- **THEN** the approval is refused with the reason of that gate, and the task
  still waits

### Requirement: Approval while the host is away
The source SHALL refuse an approval or a send back of a far task while its host
is not `ready`. It names the host and its status, and records nothing for later.

#### Scenario: A down host
- **GIVEN** a far task that waits for its approval, on a host that is `down`
- **WHEN** the user approves it
- **THEN** the approval is refused and names the host
- **AND** the task still waits after the host returns

### Requirement: Attention item of a far approval
The source SHALL raise the item of a far task that waits for its approval
(`needs-attention`, "Item for a task that waits for its approval"), and the
worker SHALL raise none for a task that another daemon owns. So the user has one
item for it.

#### Scenario: One item
- **GIVEN** a far task of this daemon that waits for its approval on `box`
- **WHEN** a client reads the attention lists of both daemons
- **THEN** the list of this daemon has one item for the task, and the list of
  `box` has none

#### Scenario: A host that went away
- **GIVEN** that item
- **WHEN** `box` leaves `ready`
- **THEN** the item stays, as the last known state of the task

### Requirement: Skill that the far host lacks
A create of a far task SHALL be refused where an agent of it holds a skill that
the catalog of the host does not have. The refusal names the skill and the host.
The local catalog does not decide.

#### Scenario: A skill that the host lacks
- **WHEN** a create names `box` and the skill `juggling`, which `box` does not
  have
- **THEN** it is refused, and the refusal names `juggling` and `box`

#### Scenario: A skill that only the host has
- **GIVEN** the skill `juggling`, which `box` has and this daemon does not have
- **WHEN** a create names `box` and that skill
- **THEN** it is accepted

### Requirement: Effort that the far host lacks
A create of a far task SHALL be refused where an agent of it has an effort that
its model does not have on the host. The refusal names the effort, the model and
the host.

#### Scenario: An unknown effort
- **GIVEN** a model that has no effort `max` on `box`
- **WHEN** a create names `box` and that model with the effort `max`
- **THEN** it is refused, and the refusal names the effort, the model and `box`

### Requirement: Effort of a task that was placed
Where a create names no host, the host that the placement chooses SHALL check
the efforts when it gets the task. A host that refuses one is left out, as "Host
that does not take a task" says.

#### Scenario: An effort that one host lacks
- **GIVEN** two far hosts that list a model, of which one lacks the effort
  `high`
- **WHEN** the placement sends a task with that model and effort to that host
- **THEN** the host refuses it, and the task goes to the other one

### Requirement: Unreachable flag of a far task
When the host leaves `ready`, `host_unreachable` of each far task on it SHALL be
true, whatever the status of the task and of its parent.

#### Scenario: A finished parent
- **GIVEN** a far subtask of a `finished` task
- **WHEN** its host leaves `ready`
- **THEN** its `host_unreachable` is true

#### Scenario: A subtask that the worker made
- **GIVEN** a far task with a subtask that its worker made
- **WHEN** the host leaves `ready`
- **THEN** `host_unreachable` of both is true

### Requirement: Draft of a subtask with a named host
A subtask of a parent on this daemon that names a far host SHALL be a draft on
the worker of that host from its creation, before the agent of the fan-out step
passes the step. The draft waits, `pending`, for its authorization (see
"Conditions of an authorization"). A subtask of a far parent needs no draft (see
"Subtasks of a far task").

#### Scenario: A subtask of a plan under way
- **GIVEN** a parent on this daemon whose agent of `plan` works
- **WHEN** that agent creates a subtask on `box`
- **THEN** `box` holds the subtask as a draft, and no agent of it starts

#### Scenario: A lost answer
- **GIVEN** a worker that takes the draft and whose answer is lost
- **WHEN** the create ends
- **THEN** the source keeps the subtask, and its follower of `box` sends the
  same draft again
- **AND** `box` has one task

#### Scenario: A refusal of the worker
- **WHEN** the worker refuses the draft
- **THEN** the create is refused with the sentence of the worker, and the source
  has no such subtask

### Requirement: Worker that a create draft names
The draft of a create SHALL name the daemon ID of the worker that the endpoint
of the host named at the checks of the create (see "Host check before a far task").
Each later send of the draft names the same worker.

#### Scenario: A create
- **GIVEN** a host `box` whose endpoint names the worker `worker-a`
- **WHEN** a create names `box`
- **THEN** the draft names `worker-a`

#### Scenario: A later send
- **GIVEN** a draft that names `worker-a` and whose answer was lost
- **WHEN** the endpoint of `box` leads to `worker-b`
- **THEN** the source sends no draft to `worker-b`, and the far task keeps
  `worker-a` as its owner (see "Replacement of the recorded owner")

### Requirement: Create draft at another worker
A worker that the draft of a create does not name SHALL refuse the draft with
`409` and make no copy. The source then refuses the create, names the host and
the worker that it expected, and has no such task.

#### Scenario: Another worker behind the endpoint
- **GIVEN** a draft of a create that names `worker-a`
- **WHEN** the endpoint leads to `worker-b`, which gets the draft
- **THEN** `worker-b` answers `409` and has no copy
- **AND** the create is refused, and the source has no such task

### Requirement: Create draft that another worker took
Where the answer to the draft of a create names another owner than the worker of
the draft, the source SHALL refuse the create and revoke the copy at the worker
that answered. It tries a failed revoke again (see "Retry of a follower
revoke"). The copy has no authorization, so it never starts.

#### Scenario: A worker that does not check the name
- **GIVEN** a draft of a create that names `worker-a`
- **WHEN** `worker-b` takes the draft and answers as its owner
- **THEN** the create is refused, and the source has no such task
- **AND** the copy on `worker-b` is `cancelled`, and no agent of it started

#### Scenario: A revoke that fails
- **GIVEN** that copy
- **WHEN** the first revoke at `worker-b` fails
- **THEN** the source sends it to `worker-b` again after the far retry delay

### Requirement: Push of the branch of a parent
Before the source authorizes a far subtask, it SHALL push the local branch of
the parent to the forge remote of the repository, `origin` by default, so that
the remote branch holds each commit of the local one. It does so also where the
forge integration of the repository is off, and it never forces the push. A
parent with no branch gets no push.

#### Scenario: The first far subtask
- **GIVEN** a parent on the branch `add-search-x1` with the commits of its
  specification, which the remote lacks
- **WHEN** a far subtask of it can start
- **THEN** the remote has `add-search-x1` at the local tip before the worker
  starts the subtask

#### Scenario: The forge integration off
- **GIVEN** a repository with the forge integration off and a remote
- **WHEN** a far subtask can start
- **THEN** the branch of the parent is pushed all the same

#### Scenario: A local subtask that landed before
- **GIVEN** a subtask that landed on `add-search-x1` on this daemon
- **WHEN** a far subtask that depends on it can start
- **THEN** the worktree of the far subtask holds the squash of the first one

#### Scenario: A parent from a goal
- **GIVEN** a task that the upgrade made from a goal, which has no branch
- **WHEN** a far subtask of it can start
- **THEN** nothing is pushed for it, and the subtask starts at the named base of
  that task, or at the base branch of the repository

#### Scenario: A remote branch that is ahead
- **GIVEN** a remote branch of the parent with the squash of a far subtask that
  the local one lacks
- **WHEN** a second far subtask can start
- **THEN** the source first takes that squash (see "Squash of a far subtask in
  the worktree of its parent"), and then pushes

### Requirement: Failed push for a subtask with a named host
Where the push of the branch of the parent fails, a subtask that names its host
SHALL wait, and its reason names the branch and the words of git. The source
tries again after the far retry delay, and the subtask spends no launch.

#### Scenario: A remote that refuses
- **GIVEN** a subtask pinned to `box`, and a remote that refuses `add-search-x1`
- **WHEN** the subtask can start
- **THEN** it does not start, and its reason names `add-search-x1` with the
  words of git
- **AND** it starts on `box` after a later push succeeds

### Requirement: Failed push for a subtask with no named host
Where the push of the branch of the parent fails while the placement of a
subtask has chosen a far host, each far host SHALL be left out, and the subtask
runs on this daemon.

#### Scenario: A remote that does not answer
- **GIVEN** a subtask that names no host, and a remote that does not answer
- **WHEN** the placement chooses `box`
- **THEN** the subtask runs on this daemon, and `box` holds no copy of it that
  can start

### Requirement: Base of a worker draft
The draft of a subtask SHALL carry the branch of its parent as `base_branch`.
The draft of each other task, and of a subtask whose parent has no branch,
carries the named base in effect, and none where no base is named.

#### Scenario: A subtask
- **GIVEN** a parent on the branch `add-search-x1`, with the named base
  `feature/search`
- **WHEN** the source sends the draft of a subtask
- **THEN** the draft has `base_branch` `add-search-x1`, and not `feature/search`

#### Scenario: A task with no parent
- **GIVEN** a task with no parent, with the named base `release/2.1`
- **WHEN** the source sends its draft
- **THEN** the draft has `base_branch` `release/2.1`

#### Scenario: A subtask of a task from a goal
- **GIVEN** a task that the upgrade made from a goal with the named base
  `feature/search`
- **WHEN** the source sends the draft of a subtask of it
- **THEN** the draft has `base_branch` `feature/search`

#### Scenario: No named base
- **WHEN** the source sends the draft of a task with no parent and no named base
- **THEN** the draft has no `base_branch`

### Requirement: Landing of a far subtask
A subtask that runs on another host than its parent, where the parent has a
branch, SHALL land by a squash that its agent pushes to the branch of the parent
on the remote. The gate of the landing reads that branch as it is fetched there.
The worker holds no branch and no worktree of the parent, so no local branch of
it is a condition on the worker (`workflows`, "Local branch of the parent at a
landing gate").

#### Scenario: A landed subtask
- **GIVEN** a far subtask whose parent is on `add-search-x1` on the source
- **WHEN** its agent pushes the squash to `add-search-x1` and completes `land`
- **THEN** the gate passes on the worker, and the worker reports the subtask
  `finished`
- **AND** the base branch of the repository has no commit of it on the remote

#### Scenario: A squash on the wrong branch
- **GIVEN** that subtask
- **WHEN** its agent pushes the squash to `main` and completes `land`
- **THEN** the gate refuses, and the refusal says to push to `add-search-x1`

#### Scenario: Two far subtasks that land at once
- **GIVEN** two far subtasks of one parent on two hosts
- **WHEN** the second push is refused because the first squash is on the remote
- **THEN** the agent of the second one starts again from the fetch, and the
  remote branch gets both squashes

### Requirement: Landing of a far subtask of a parent with no branch
A far subtask of a parent with no branch SHALL land on the worker as a far task
with no parent does: on its base in effect, by its own landing, a squash merge
or a request.

#### Scenario: A squash merge
- **GIVEN** a far subtask of a task that the upgrade made from a goal with the
  named base `feature/search`, whose landing is a squash merge
- **WHEN** its agent pushes the squash to `feature/search` and completes its
  landing step
- **THEN** the gate passes on the worker, and the worker reports the subtask
  `finished`

#### Scenario: A request
- **GIVEN** a far subtask of a task that the upgrade made from a goal with no
  named base, in a repository on `main`, whose landing is a request
- **WHEN** the request to `main` is merged
- **THEN** the gate passes on the worker, and no squash is pushed to a branch of
  the parent

### Requirement: Squash of a far subtask in the worktree of its parent
When a worker reports a far subtask `finished` whose parent runs on this daemon,
the source SHALL fetch the branch of that parent from the remote and merge it
into the local branch in the worktree of the parent: a fast-forward where one is
possible, and else a merge commit, which the source pushes. A change of the
parent to a file that the merge does not touch stays. A parent with no branch
gets neither, and nor does a far parent (see "Finished subtask of a far
parent").

#### Scenario: A fast-forward
- **GIVEN** a parent on `add-search-x1` with a clean worktree, at the commit
  from which a far subtask started
- **WHEN** the worker reports that subtask `finished`
- **THEN** the local `add-search-x1` is at the tip of the remote one, and the
  worktree has the files of the squash

#### Scenario: A commit that the remote lacks
- **GIVEN** a parent whose agent committed on `add-search-x1` while a far
  subtask ran
- **WHEN** the worker reports that subtask `finished`
- **THEN** the local branch has a merge of both, and the remote branch is at the
  same commit

#### Scenario: An uncommitted change to another file
- **GIVEN** a parent whose worktree has an uncommitted change to `notes.md`
- **WHEN** a far subtask that changed `search.rs` alone is reported `finished`
- **THEN** the local branch has the squash, and `notes.md` has its change, still
  uncommitted

#### Scenario: A parent from a goal
- **GIVEN** a far subtask of a task that the upgrade made from a goal
- **WHEN** the worker reports it `finished`
- **THEN** the subtask is `finished`, and the primary checkout is as before

### Requirement: Finish of a far subtask
A far subtask whose parent runs on this daemon and has a branch SHALL be
`finished` at the source only after the local branch of that parent has its
squash. Until then it stays `in_progress` on its landing step. So no dependent
of it starts and the fan-out step of its parent does not end before that.

#### Scenario: The last subtask
- **GIVEN** a parent that waits for one far subtask
- **WHEN** the worker reports it `finished`, and the merge in the worktree of
  the parent succeeds
- **THEN** the subtask is `finished`, and then the parent is on its next step,
  whose agent sees the files of the squash

#### Scenario: A dependent on this daemon
- **GIVEN** a local subtask that depends on a far one
- **WHEN** the far one is reported `finished`
- **THEN** the local subtask starts only after the branch of the parent has that
  squash, and its worktree holds it

### Requirement: Finished subtask of a far parent
The source SHALL mark a subtask of a far parent `finished` at the report of the
worker, with no fetch, no merge and no push. Its squash is on the branch of the
parent on that worker, where it landed (see "Subtasks of a far task").

#### Scenario: A subtask that the worker made
- **GIVEN** a far parent on `box`, with a subtask that `box` made
- **WHEN** `box` reports the subtask `finished`
- **THEN** the source shows it `finished`, and the source fetched, merged and
  pushed nothing for it

#### Scenario: A remote that does not answer
- **GIVEN** that subtask, and a remote that the source cannot reach
- **WHEN** `box` reports the subtask `finished`
- **THEN** the source shows it `finished`

### Requirement: Blocked merge of a far squash
Where a file of the worktree of the parent blocks the merge, or the merge stops
on a conflict, the source SHALL leave that branch and each file as they were.
The subtask stays `in_progress`, and its reason names the blocking paths. Where
the fetch or the push fails, the reason has the words of git.

#### Scenario: An uncommitted change to the same file
- **GIVEN** a parent whose worktree has an uncommitted change to `search.rs`
- **WHEN** a far subtask that changed `search.rs` is reported `finished`
- **THEN** the subtask is `in_progress`, and its reason names `search.rs`
- **AND** the local branch lacks the squash, and `search.rs` has the change of
  the parent

#### Scenario: A conflict
- **GIVEN** a parent with a commit of its own that conflicts with the squash of
  a far subtask
- **WHEN** the worker reports that subtask `finished`
- **THEN** the merge is undone, no conflict marker is in the worktree, and the
  reason names each path in conflict

### Requirement: News of a blocked merge
The source SHALL tell the orchestrator of the subtask once of a blocked merge,
with the title of the subtask and the paths, at the times at which it tells a
failed subtask (`workflows`, "Failed subtask of a fan-out step").

#### Scenario: One message
- **GIVEN** a parent that waits for its subtasks
- **WHEN** the merge of a far squash is blocked, and each later try is blocked
  too
- **THEN** the agent of `plan` gets one message with the title and the paths

### Requirement: Retry of a blocked merge
The source SHALL try a blocked merge again after the far retry delay, and at the
next pass after a restart, until it succeeds or the subtask is `cancelled`.

#### Scenario: A clear worktree
- **GIVEN** a far subtask whose squash `search.rs` blocks
- **WHEN** the change to `search.rs` is committed or gone
- **THEN** a later try succeeds, and the subtask is `finished`

#### Scenario: A restart
- **GIVEN** that subtask
- **WHEN** the source restarts
- **THEN** the subtask still has its reason, and the source tries again

#### Scenario: A cancel
- **GIVEN** that subtask
- **WHEN** the user cancels it
- **THEN** it is `cancelled` at the source, the source tries no more for it, and
  its squash stays on the remote branch

### Requirement: Worker sessions in a list of a task
A session list that a client narrows to one task, or to one task with its
subtasks, SHALL add the worker sessions of each far task in that scope.

#### Scenario: A parent with a far subtask
- **WHEN** a client lists the sessions of a task with its subtasks, one of which
  is far
- **THEN** the worker sessions of that subtask are in the list

#### Scenario: A far task alone
- **WHEN** a client lists the sessions of a far task
- **THEN** its worker sessions are in the list

### Requirement: Checks before a read of far events
Before it reads far events, the source SHALL check that the task of the request
is the far task, and that the worker is the recorded owner (`execution_owner` is
the recorded worker ID).

#### Scenario: Another task
- **WHEN** the scope of the request does not match the far task
- **THEN** the source does not read from the worker

#### Scenario: Another worker
- **WHEN** another daemon answers at the endpoint
- **THEN** the source reads no events from it

### Requirement: Events read of a parent
A read of the events of a task on this daemon SHALL reach no worker, also where
that task has far subtasks.

#### Scenario: A parent with a far subtask
- **WHEN** a client asks the events of a parent on this daemon
- **THEN** no worker is read

### Requirement: Parent of session control
A session of the source SHALL control a far session only where its own task is
the parent of the far task and it is the orchestrator of it.

#### Scenario: The orchestrator
- **WHEN** the orchestrator of a far subtask switches its session
- **THEN** the worker switches it

#### Scenario: Another task
- **WHEN** a session of another task names that far session
- **THEN** it is refused

### Requirement: Cancellation of a parent with far subtasks
The cancellation of a parent SHALL ask the worker of each far subtask that is
not `finished` or `cancelled` to cancel it, and for a worker that is away the
request waits (see "Cancel intent").

#### Scenario: A far subtask that runs
- **GIVEN** a parent with an `in_progress` subtask on `box`
- **WHEN** the user cancels the parent
- **THEN** `box` is asked to cancel the subtask, and its agents stop there

#### Scenario: A host that is away
- **GIVEN** that parent, while `box` is away
- **WHEN** the user cancels the parent
- **THEN** the parent is `cancelled`, and `box` is asked when it returns

#### Scenario: A far tree
- **GIVEN** a far task with two subtasks on its worker
- **WHEN** the user cancels the far task at the source
- **THEN** the worker cancels the task and both subtasks

### Requirement: End of a fan-out step with far subtasks
A far subtask of a parent on this daemon SHALL count for the end of the fan-out
step of that parent by its status at the source (`workflows`, "End of a fan-out
step"), as "Finish of a far subtask" gives it. The fan-out step of a far parent
ends on its worker (see "Subtasks of a far task").

#### Scenario: A running far subtask
- **GIVEN** a parent that waits for its subtasks
- **WHEN** its local subtasks are `finished` and a far one runs
- **THEN** the parent stays on the fan-out step

### Requirement: Deletion of a parent with far subtasks
The deletion of a parent SHALL delete the copy of each far subtask on its worker
first, as "Deletion of a far task" says. Where the configured host of one is not
`ready`, the deletion is refused and changes nothing (see "Deletion of a far
task while its host is away").

#### Scenario: A finished parent
- **GIVEN** a `finished` parent with a `finished` subtask on `box`
- **WHEN** the user deletes the parent
- **THEN** neither daemon has the subtask, and the source has no parent

#### Scenario: A host that is away
- **GIVEN** that parent, while `box` is not `ready`
- **WHEN** the user deletes the parent
- **THEN** the deletion is refused and names `box`, and both tasks stay

#### Scenario: A far tree
- **WHEN** the user deletes a far task that has subtasks on its worker
- **THEN** the worker and the source have none of them

### Requirement: Usage of far subtasks
The usage of a task with its subtasks SHALL add the cached usage of each far
subtask once.

#### Scenario: A parent with a far subtask
- **WHEN** a client reads the usage of a parent with its subtasks, one of which
  is far
- **THEN** the far usage counts once

### Requirement: Task with no parent on a named host
A create of a task with no parent SHALL accept each ready host that passes the
checks of "Host check before a far task".

#### Scenario: A ready host
- **WHEN** a user creates a task with no parent on a ready host
- **THEN** the worker runs it, and the source shows it

### Requirement: Authorization of a task with no parent
The source SHALL authorize the draft of a task with no parent at its create,
with no further condition.

#### Scenario: A new task
- **WHEN** a user creates a task with no parent on a ready host
- **THEN** the source holds a reference, and the draft is authorized at once

### Requirement: No record of the parent on a worker
A worker SHALL hold the id and the title of the parent of a far subtask with
that subtask, and no task for it.

#### Scenario: A far subtask
- **WHEN** a worker takes the draft of a subtask
- **THEN** its list of tasks has the subtask, and not the parent

### Requirement: Progress of a far task
The source SHALL report the status, the step, the reason, the wait, the state of
each member of a parallel step, the branch, the request URL and the merge commit
of each far task from the cached report of its worker, but for what "Finish of a
far subtask" holds back.

#### Scenario: A step move
- **WHEN** the worker moves a far task
- **THEN** the source shows its status, its step and its reason

#### Scenario: A member that ended
- **GIVEN** a far task on a parallel step
- **WHEN** one member completes
- **THEN** the source shows that member as completed, and the other one as
  running

### Requirement: Placement of a task that names no host
The daemon SHALL choose the host of each task that names none, a subtask or a
task with no parent (but see "Task with a fan-out step and no host", "Subtasks
of a far task").

#### Scenario: Two hosts
- **WHEN** a subtask names no host
- **THEN** it goes to the host with the fewest active tasks per core

#### Scenario: A task with no parent
- **WHEN** a task with no parent and no fan-out step names no host
- **THEN** it is placed too

### Requirement: Capabilities of an eligible far host
A far host MUST also speak the worker protocol of new remote tasks (see "Remote
task protocol"): it is a distinct `remote-tasks-v1` worker with
`source-dependency-controls-v1`, `task-moves-v1` and `task-tree-v1`.

#### Scenario: A host without the protocol
- **WHEN** a host lacks the protocol
- **THEN** it gets no task

#### Scenario: A host of the release before
- **GIVEN** a host that lacks `task-tree-v1`
- **WHEN** the daemon places a task
- **THEN** that host does not get it, and the reason that it gives for the host
  says to update it

### Requirement: Tasks that an orchestrator moves
An orchestrator session SHALL move only a subtask of its own task.

#### Scenario: Another parent
- **WHEN** an orchestrator moves a subtask of another task
- **THEN** it is refused

### Requirement: Branch of the parent before a move
A move of a subtask to a far host SHALL leave its start to the rules of each far
subtask: the source pushes the branch of the parent before it authorizes the
moved draft (see "Push of the branch of a parent").

#### Scenario: A failed local subtask
- **GIVEN** a `failed` subtask on this daemon, whose parent waits for its
  subtasks on a branch that the remote lacks
- **WHEN** the user moves the subtask to `box` and retries it
- **THEN** the remote has the branch of the parent before the subtask starts on
  `box`

### Requirement: End of a move at a refused swap
A swap that a cancel of the task or a deletion of it or of its parent refuses
SHALL end the move too.

#### Scenario: A cancel during the move
- **WHEN** the task is cancelled during the move
- **THEN** the move ends

### Requirement: Draft after a refused swap
A move that ends at a refused swap SHALL give its draft up, and nothing waits on
that refusal.

#### Scenario: A cancel during the move
- **WHEN** the task is cancelled during the move
- **THEN** the draft is given up, and its worker cancels it

### Requirement: Status after a move
On the new host, a subtask SHALL be `pending`, and a task with no parent
`ready`.

#### Scenario: A subtask
- **WHEN** a subtask arrives on the new host
- **THEN** it is `pending`

#### Scenario: A task with no parent
- **WHEN** it arrives
- **THEN** it is `ready`

### Requirement: Order of the workflow push
The push of the workflows SHALL send an included workflow before each workflow
that includes it (`workflows`, "Include entry"), and the deletion of an
including one before that of the included one. So no push is refused for an
include that the host gets later.

#### Scenario: A workflow with an include
- **GIVEN** the new workflows `ship` and `finish`, of which `ship` includes
  `finish`, and a host that has neither
- **WHEN** the full push runs
- **THEN** `finish` arrives first, and both are on the host

#### Scenario: Two deletions
- **WHEN** both are deleted here while the host is away, and then it returns
- **THEN** the host deletes `ship`, and then `finish`

### Requirement: Workflow that the host refuses for its own one
A pushed workflow that the host refuses, because a workflow that only the host
has would then break a rule (`workflows`, "Save of an included workflow"), SHALL
be a failed push with the refusal of the host as its reason.

#### Scenario: A workflow of the host
- **GIVEN** a workflow on `box` alone that includes `develop-review-land` and
  has a step `prepare`
- **WHEN** the push of `develop-review-land` with a new step `prepare` arrives
- **THEN** the problems of `box` have that refusal, and the document on `box` is
  as before

### Requirement: Workflows and options of a host of the release before
To a host that lacks `task-tree-v1`, the source SHALL push no workflow, and a
repository without its `landing`, its `specification` and its default workflow,
which names a workflow that the host can lack. Each other setting goes there as
before.

#### Scenario: A new source and an older host
- **GIVEN** a host of the release before with a matched repository
- **WHEN** the full push runs
- **THEN** the host gets the skills, the description and the permission mode of
  the repository, and each other setting
- **AND** its workflows and the default workflow of its repository stay as they
  were

### Requirement: Problem of a host of the release before
A host that lacks `task-tree-v1` SHALL have one sync problem for the workflows
and the two options, whatever their number: a failed push of the item
`workflows`, whose message says to update Ariadne on that host.

#### Scenario: One problem
- **GIVEN** ten local workflows and a host of the release before
- **WHEN** the full push ends
- **THEN** the host is `failed`, and its problems have one entry for the
  workflows, which says to update it

#### Scenario: After the update
- **GIVEN** that host
- **WHEN** it is updated and is `ready` again
- **THEN** it gets each workflow and the two options, and that problem is gone

### Requirement: Workflow from a source of the release before
Where a worker refuses a workflow document in the old format (`workflows`, "Old
format after the upgrade"), the refusal SHALL also say to update the daemon that
sent it. The document of the worker stays.

#### Scenario: An older source
- **GIVEN** a source of the release before, and a worker of this release
- **WHEN** the source pushes `develop-review-merge` in the text form
- **THEN** the worker refuses it, and the problem that the source shows says to
  update the source
- **AND** each workflow of the worker is as before
