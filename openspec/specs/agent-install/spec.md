# Agent install Specification

## Purpose

Ariadne installs the agents of the ACP registry index itself, under its own
home, at the exact version of the index. The user starts each install, upgrade
and uninstall. The source daemon sends its installed set to each host.

Terms:

- The **index** is the ACP registry index that "Default registry URL" in
  `agent-launch` selects.
- An **entry** is one agent object of the index.
- A **custom entry** is one `[[acp_agents]]` table of `config.toml`.
- An **installed agent** is a registry agent with a record (see "Record of
  installed agents").
- The **version directory** is `<ariadne home>/agents/<id>/<version>/`.
- The **source** and the **host** are the two daemons of `daemon-link`.
- An **operation** is one install, upgrade or uninstall that runs.

In scope:

- the registry agents that exist
- the choice of a kind
- the install of each kind
- the upgrade
- the uninstall
- their routes, event, records, CLI commands and Desktop controls
- the sync of the installed set
- what host setup does for an agent

Out of scope:

- the probe, the capabilities and the catalog of an agent: `agent-launch`
- the process of a session: `acp-runtime`. The relay that keeps it:
  `agent-relay`
- the order and the retry of the other host pushes: `hosts` and `daemon-link`
- a consent file, a quarantine list, a setting for the order of the kinds, and
  Windows. Ariadne has none of them.
- the cancel of an operation by the user, and the choice of a version by the
  user

## Requirements

### Requirement: Registry agent by install only
A registry agent SHALL exist only when Ariadne installed it.

#### Scenario: A program on the PATH
- **WHEN** a registry program is on `PATH` and Ariadne did not install it
- **THEN** it is not an agent

### Requirement: No search of PATH for registry agents
No rule SHALL search `PATH` for a registry agent.

#### Scenario: A program on the PATH
- **WHEN** the daemon looks for its agents
- **THEN** it reads no `PATH` for a registry agent

### Requirement: Program on PATH as a registry agent
A program on `PATH` SHALL never become a registry agent.

#### Scenario: A program on the PATH
- **WHEN** a registry program is on `PATH`
- **THEN** it does not become a registry agent

### Requirement: Custom entry as an agent
A custom entry SHALL stay an agent, as `agent-launch` states.

#### Scenario: A custom entry
- **WHEN** `config.toml` has a `[[acp_agents]]` table
- **THEN** it is an agent

### Requirement: Custom entry with a registry id
A custom entry with a registry id SHALL replace the registry agent.

#### Scenario: Same id
- **GIVEN** an installed agent
- **WHEN** a custom entry has its id
- **THEN** the custom entry replaces it

### Requirement: Program of a custom entry
Ariadne SHALL NOT install, upgrade or remove the program of a custom entry.

#### Scenario: An install of a custom id
- **WHEN** the user installs an id that a custom entry holds
- **THEN** the program is never installed

### Requirement: Skipped entries of the index
Ariadne SHALL skip an entry whose `id` does not match `^[a-z][a-z0-9-]*$`, or
whose `version` does not match `^[0-9]+\.[0-9]+\.[0-9]+$`. Both are parts of a
directory path.

#### Scenario: An unsafe id
- **WHEN** an entry has the id `../x`
- **THEN** it is skipped

#### Scenario: An unsafe version
- **WHEN** an entry has the version `1.0`
- **THEN** it is skipped

### Requirement: Second entry with one id
Ariadne SHALL skip a second entry with the same `id`.

#### Scenario: Two entries
- **WHEN** the index has two entries with one id
- **THEN** the second one is skipped

### Requirement: Other entries of the index
Each other entry SHALL load.

#### Scenario: A good entry
- **WHEN** an entry has a safe id and version and no earlier entry has its id
- **THEN** it loads

### Requirement: Unknown keys of an entry
Unknown keys of an entry SHALL be ignored.

#### Scenario: An unknown key
- **WHEN** an entry has a key that Ariadne does not know
- **THEN** the key is ignored

### Requirement: Refused program of an entry
The refusal of shells and of `env -S` (`http-api-event-stream-and-usage`, "Index
entry that names a shell") SHALL apply to the program and the arguments of an
entry.

#### Scenario: A shell
- **WHEN** an entry names a shell
- **THEN** Ariadne refuses it

### Requirement: Install of a refused entry
A refused entry SHALL NOT be installable.

#### Scenario: A shell entry
- **WHEN** the user installs an entry that names a shell
- **THEN** the install is refused

### Requirement: Agent that left the index
An installed agent that leaves the index SHALL stay installed.

#### Scenario: A removed entry
- **WHEN** the index no longer has an installed agent
- **THEN** it stays installed

### Requirement: Start of an agent that left the index
An installed agent that leaves the index SHALL start from its record.

#### Scenario: A removed entry
- **WHEN** the user starts an installed agent that left the index
- **THEN** it still starts

### Requirement: Choice of a kind
The kind of an entry SHALL be `binary` where the index has a target for the
platform key of the daemon. Else it is `npx` where the entry has an `npx`
package. Else it is `uvx` where the entry has a `uvx` package.

#### Scenario: Binary first
- **WHEN** an entry has a target for the platform and an `npx` package
- **THEN** its kind is `binary`

#### Scenario: Package
- **WHEN** an entry has no target and has an `npx` package
- **THEN** its kind is `npx`

#### Scenario: uv package
- **WHEN** an entry has only a `uvx` package
- **THEN** its kind is `uvx`

### Requirement: Kind and the runners of the machine
The choice of a kind SHALL NOT depend on the runners that the machine has.

#### Scenario: No Node.js
- **WHEN** the machine has no `npm`
- **THEN** an entry with `npx` still has the kind `npx`

### Requirement: Target without archive or cmd
A target without a string `archive` and a string `cmd` SHALL NOT count.

#### Scenario: A target with no cmd
- **WHEN** a target has an `archive` and no `cmd`
- **THEN** the kind comes from the packages

### Requirement: Entry with no kind
An entry with no target, no `npx` package and no `uvx` package SHALL have no
kind.

#### Scenario: Nothing for the platform
- **WHEN** an entry has none of the three
- **THEN** its kind is null

### Requirement: Install of an entry with no kind
The install of an entry with no kind SHALL fail with the cause `<id> has no
build for <platform key>`.

#### Scenario: No build
- **WHEN** the user installs such an entry
- **THEN** the install fails with that cause and names the platform

### Requirement: Platform keys
The platform keys SHALL be these:

| System | Platform key | | --- | --- | | macOS on ARM 64 | `darwin-aarch64` | |
macOS on x86-64 | `darwin-x86_64` | | Linux on ARM 64, not musl |
`linux-aarch64` | | Linux on x86-64, not musl | `linux-x86_64` | | Linux on ARM
64, musl | `linux-aarch64-musl` | | Linux on x86-64, musl | `linux-x86_64-musl`
|

#### Scenario: Each system
- **WHEN** the daemon runs on a system of the table
- **THEN** it takes the platform key of that row

### Requirement: Test for a musl system
A Linux system SHALL be musl when `/lib/ld-musl-x86_64.so.1` or
`/lib/ld-musl-aarch64.so.1` exists.

#### Scenario: A musl system
- **WHEN** one of the two loaders exists
- **THEN** the key ends in `-musl`

### Requirement: Targets of a musl system
A musl system SHALL never use a target without `-musl`. It is the rule of the
registry.

#### Scenario: No musl target
- **WHEN** the index has only a glibc target for a musl system
- **THEN** the system does not use it

### Requirement: Temporary install directory
An install SHALL work in a temporary directory inside `agents/<id>/`.

#### Scenario: A running install
- **WHEN** an install runs
- **THEN** it writes in a temporary directory of `agents/<id>/`

### Requirement: Name of a passed install
Ariadne SHALL give the temporary directory the name `<version>` only after each
check of the install passed: the download, extraction, program and package
checks.

#### Scenario: A passed install
- **WHEN** each check passes
- **THEN** the directory gets the version name

### Requirement: Failed install directory
A failed install SHALL remove the temporary directory.

#### Scenario: A failed check
- **WHEN** a check fails
- **THEN** no directory stays

### Requirement: No dependency on the temporary name
No installed file SHALL depend on the temporary name, because a Python
environment can hold its own path, and would not start after the rename.

#### Scenario: A uvx agent
- **WHEN** a `uvx` agent is installed and renamed
- **THEN** it starts

### Requirement: Temporary directories at startup
At startup, the daemon SHALL remove each temporary directory.

#### Scenario: A stopped install
- **WHEN** the daemon starts after a stop during an install
- **THEN** the temporary directory is removed

### Requirement: Unrecorded version directories at startup
At startup, the daemon SHALL also remove each version directory that no record
names and that no live session uses.

#### Scenario: An unrecorded directory
- **WHEN** a version directory has no record and no live session
- **THEN** the start removes it

### Requirement: HTTPS downloads
Ariadne SHALL download the `archive` of the target over HTTPS only. 37 of the
150 targets of the shipped index have no checksum, so the transport is their
only protection.

#### Scenario: A plain HTTP archive
- **WHEN** the archive URL is `http://`
- **THEN** the download is refused

### Requirement: Check of each redirect
Ariadne SHALL check each redirect of a download in the same way as its first
URL.

#### Scenario: A redirect to HTTP
- **WHEN** a redirect points at plain HTTP
- **THEN** the redirect is refused

### Requirement: Redirect to another scheme
A redirect to another scheme SHALL fail with the cause `download needs HTTPS`.

#### Scenario: A redirect to HTTP
- **WHEN** a redirect points at plain HTTP
- **THEN** the cause is `download needs HTTPS`

### Requirement: Redirect limit
Ariadne SHALL follow 10 redirects at most. One more fails with the cause `too
many redirects`. 10 is the common limit of HTTP clients.

#### Scenario: Ten redirects
- **WHEN** a download has ten redirects
- **THEN** it installs

#### Scenario: Eleven redirects
- **WHEN** a download has eleven redirects
- **THEN** it fails with `too many redirects`

### Requirement: Archive size limit
An archive SHALL have a limit of 500 MiB. The cause is `archive is larger than
500 MiB`. Registry archives have tens of megabytes, and a much larger body is a
fault.

#### Scenario: A large archive
- **WHEN** the archive is over 500 MiB
- **THEN** the install fails with that cause

### Requirement: Stalled download
A download SHALL fail with the cause `download stopped` when no byte arrives for
30 seconds. A dead connection must not hold the operation.

#### Scenario: A silent server
- **WHEN** no byte arrives for 30 seconds
- **THEN** the cause is `download stopped`

### Requirement: No other download time limit
A download SHALL have no other time limit.

#### Scenario: A slow download
- **WHEN** bytes keep arriving
- **THEN** the download goes on

### Requirement: Checksum of a target
Where the target has `sha256`, Ariadne SHALL compare it with the SHA-256 of the
downloaded bytes before it extracts them, without regard to letter case.

#### Scenario: An uppercase checksum
- **WHEN** the `sha256` is in uppercase and matches
- **THEN** the install goes on

### Requirement: Checksum mismatch
A checksum difference SHALL fail with the cause `Checksum mismatch for <id>`.

#### Scenario: A wrong checksum
- **WHEN** the bytes do not match
- **THEN** the cause is `Checksum mismatch for <id>`

### Requirement: Target without a checksum
A target without `sha256` SHALL install without the checksum check.

#### Scenario: No checksum
- **WHEN** a target has no `sha256`
- **THEN** it installs

### Requirement: Archive format by URL
The end of the URL path, without the query, SHALL select the format: `.zip` is a
zip archive; `.tar.gz` and `.tgz` are tar with gzip; `.tar.bz2` and `.tbz2` are
tar with bzip2.

#### Scenario: Each format
- **WHEN** a target has a `.zip`, `.tar.gz`, `.tgz`, `.tar.bz2` or `.tbz2` URL
- **THEN** Ariadne extracts it in that format

#### Scenario: A query
- **WHEN** the URL has a query
- **THEN** the path alone selects the format

### Requirement: Raw binary download
Each other download SHALL be a raw binary, which Ariadne stores at the path of
`cmd`.

#### Scenario: A raw binary
- **WHEN** the URL ends in none of the archive names
- **THEN** the bytes are stored at `cmd`

### Requirement: Extraction inside the temporary directory
Extraction SHALL write only inside the temporary directory.

#### Scenario: An unsafe archive
- **WHEN** an archive has an entry that leaves the directory
- **THEN** nothing is written outside it

### Requirement: Unsafe archive
An absolute path, a `..` part, or a link that points outside SHALL fail with the
cause `unsafe archive`.

#### Scenario: A parent path
- **WHEN** an entry has a `..` part
- **THEN** the cause is `unsafe archive`

#### Scenario: A link outside
- **WHEN** a link points outside the directory
- **THEN** the cause is `unsafe archive`

### Requirement: Other archive items
An item that is not a file, a directory or a link SHALL be skipped.

#### Scenario: A device item
- **WHEN** an archive has a device item
- **THEN** it is skipped

### Requirement: Extracted size limit
The extracted files SHALL have a limit of 2 GiB in total. The cause is `archive
is too large`. A small archive can expand without limit.

#### Scenario: A bomb
- **WHEN** the files expand past 2 GiB
- **THEN** the cause is `archive is too large`

### Requirement: Size count of a tar archive
The 2 GiB limit SHALL also apply to a tar archive once it is decompressed, with
its headers and its skipped items.

#### Scenario: Skipped items
- **WHEN** a tar holds large skipped items
- **THEN** they count against the limit

### Requirement: Sparse items
The hole of a sparse item SHALL count in full.

#### Scenario: A sparse item
- **WHEN** a tar has a sparse file with a large hole
- **THEN** the hole counts in full

### Requirement: Memory limits of an archive
An archive SHALL fail with the cause `archive is too large` where one of these
passes its limit of 16 MiB: the headers and names of one tar item, the directory
of a zip archive, or the paths of all links. Ariadne holds them in memory.

#### Scenario: A large zip directory
- **WHEN** the zip directory is over 16 MiB
- **THEN** the cause is `archive is too large`

#### Scenario: Large tar headers
- **WHEN** the headers and names of one tar item are over 16 MiB
- **THEN** the cause is `archive is too large`

#### Scenario: Long link paths
- **WHEN** the paths of all links are over 16 MiB
- **THEN** the cause is `archive is too large`

### Requirement: Program of a target
The program SHALL be `cmd` with each `\` read as `/` and one leading `./`
removed.

#### Scenario: A Windows form
- **WHEN** `cmd` is `.\bin\agent`
- **THEN** the program is `bin/agent`

### Requirement: Unsafe cmd
An absolute path or a `..` part in `cmd` SHALL fail with the cause `unsafe cmd`.

#### Scenario: A parent part
- **WHEN** `cmd` has a `..` part
- **THEN** the cause is `unsafe cmd`

### Requirement: cmd with no file
A `cmd` path with no file SHALL fail with the cause `cmd not found: <cmd>`.

#### Scenario: A missing file
- **WHEN** the archive has no file at `cmd`
- **THEN** the cause is `cmd not found: <cmd>`

### Requirement: Execute permission of the program
The program SHALL get the execute permission.

#### Scenario: A file without the bit
- **WHEN** the program has no execute bit
- **THEN** it gets it

### Requirement: Runner of an npx package
An `npx` package SHALL install with `npm`, into the version directory alone.

#### Scenario: An npx package
- **WHEN** an `npx` entry is installed
- **THEN** `npm` installs it into the version directory

### Requirement: Runner of a uvx package
A `uvx` package SHALL install with `uv`, into the version directory alone.

#### Scenario: A uvx package
- **WHEN** a `uvx` entry is installed
- **THEN** `uv` installs it into the version directory

### Requirement: No change to global packages
Ariadne SHALL change no global prefix and no uv tool of the user.

#### Scenario: An install
- **WHEN** a package installs
- **THEN** the global prefix and the uv tools stay

### Requirement: Exact version of a package
A package MUST name one exact version, `name@1.2.3` or `name==1.2.3`. Else the
install fails with the cause `<package> names no exact version`.

#### Scenario: A range
- **WHEN** a package names no exact version
- **THEN** the install fails with that cause

#### Scenario: An exact version
- **WHEN** a package names `name@1.2.3`
- **THEN** it installs into the version directory

### Requirement: Search for a runner
The runner SHALL be found on the daemon's `PATH`.

#### Scenario: A runner on PATH
- **WHEN** `npm` is on the daemon's `PATH`
- **THEN** the install uses it

### Requirement: Missing Node.js or npm
Without `node` or `npm`, the cause SHALL be `<id> needs Node.js and npm, and
this machine does not have them`.

#### Scenario: No Node.js
- **WHEN** the machine has no `node`
- **THEN** the install fails with that cause

### Requirement: Missing uv
Without `uv`, the cause SHALL be `<id> needs uv, and this machine does not have
it`.

#### Scenario: No uv
- **WHEN** the machine has no `uv`
- **THEN** the install fails with that cause

### Requirement: Program of a package
The program SHALL be the executable that the package declares: the `bin` of its
`package.json`, or its console script.

#### Scenario: One bin
- **WHEN** a package declares one `bin`
- **THEN** it is the program

### Requirement: Package with several programs
With more than one declared executable, the program SHALL be the one with the
name of the package without its scope.

#### Scenario: A scoped package
- **WHEN** `@scope/agent` declares `agent` and `helper`
- **THEN** the program is `agent`

### Requirement: Package with no program
With no such program, the cause SHALL be `<package> has no program to start`.

#### Scenario: No bin
- **WHEN** a package declares no program
- **THEN** the install fails with that cause

### Requirement: No program table
No table in Ariadne SHALL name the program.

#### Scenario: A new package
- **WHEN** a package is installed for the first time
- **THEN** its program comes from the package alone

### Requirement: Time limit of a runner
The runner SHALL have 10 minutes, then its process group ends and the cause is
`<runner> ran out of time`. A package can have a hundred dependencies, and a
stopped registry must not hold the operation.

#### Scenario: A runner past its limit
- **WHEN** the runner passes 10 minutes
- **THEN** its group ends and the cause is `<runner> ran out of time`

### Requirement: Cause of a failed runner
A failed runner SHALL give its last non-empty stderr line as the cause.

#### Scenario: A failed npm
- **WHEN** `npm` fails with a line on stderr
- **THEN** the cause is that line

### Requirement: Install scripts of npm packages
npm SHALL run the install scripts of the package, because some agents get their
program from one.

#### Scenario: A postinstall script
- **WHEN** a package gets its program from an install script
- **THEN** the script runs

### Requirement: Start of an installed program
Each start of an installed agent, at a probe or at a launch, SHALL run the
program of the record in its version directory, with the arguments of the entry,
then the flags of the user (`agent-launch`, "Command of a launch").

#### Scenario: A launch
- **WHEN** a session launches an installed agent
- **THEN** it starts the program with the arguments and then the flags

#### Scenario: A probe
- **WHEN** the daemon probes an installed agent
- **THEN** it starts the same program with the arguments and the flags

### Requirement: No download at a start
A start of an installed agent, at a probe or at a launch, SHALL need no
download.

#### Scenario: No network
- **WHEN** a launch runs with no network
- **THEN** it starts

### Requirement: No package runner at a start
A start of an installed agent, at a probe or at a launch, SHALL start no package
runner.

#### Scenario: A package agent
- **WHEN** an installed `npx` agent launches
- **THEN** no package runner starts

### Requirement: Interpreter of a program
A program that has an interpreter, such as Node.js, SHALL need it on `PATH`.

#### Scenario: A Node.js program
- **WHEN** the program needs `node`
- **THEN** `node` must be on `PATH`

### Requirement: Environment of a process
The process SHALL get the `env` of the target or of the package.

#### Scenario: A package env
- **WHEN** an entry has an `env`
- **THEN** the agent sees it

### Requirement: Variables that Ariadne sets
A variable that Ariadne sets itself (`agent-launch`, "Session context in the
environment") SHALL replace one of the same name.

#### Scenario: A clash
- **WHEN** the entry and Ariadne set one variable
- **THEN** the value of Ariadne wins

### Requirement: Launch of an agent with no record
A launch of a registry agent with no record SHALL fail with `agent <id> is not
installed; run "ariadne agent install <id>"`.

#### Scenario: Not installed
- **WHEN** a launch names a registry agent with no record
- **THEN** it fails with that message

### Requirement: Missing files of an installed agent
Where the record exists and the program does not, the agent SHALL be `rejected`
with `the files of <id> <version> are missing; run "ariadne agent install
<id>"`.

#### Scenario: Files removed
- **WHEN** the program of a record is gone
- **THEN** the agent is `rejected` with that reason, and an install restores it

### Requirement: Record of installed agents
The daemon SHALL store one record for each installed agent, with the columns of
this table:

```
| Column | Content |
| --- | --- |
| `id` | the registry id, the key |
| `version` | the version of the entry |
| `kind` | `binary`, `npx` or `uvx` |
| `entry` | the JSON of the entry, with the distributions of all platforms |
| `program` | the program path, relative to the version directory |
| `args` | JSON array of the arguments |
| `env` | JSON object of the environment |
| `installed_at` | RFC 3339 time |
```

#### Scenario: A reopened database
- **WHEN** the daemon opens its database again
- **THEN** each installed agent record is still there

### Requirement: Agent version of a session
A session SHALL have the nullable field `agent_version`: the version that its
process runs.

#### Scenario: A launch
- **WHEN** a session launches an installed agent
- **THEN** `agent_version` is its version

#### Scenario: A reopened database
- **WHEN** the daemon opens its database again
- **THEN** the session still has its `agent_version`

### Requirement: Write of the agent version
Each launch SHALL write `agent_version`.

#### Scenario: A launch after an upgrade
- **WHEN** a session launches again after an upgrade
- **THEN** the launch writes the new version

### Requirement: Agent version of a custom entry
`agent_version` SHALL be null for a custom entry.

#### Scenario: A custom agent
- **WHEN** a session launches a custom entry
- **THEN** `agent_version` is null

### Requirement: Record of the synced set
A host SHALL store at most one accepted set: `id` (always 1), `agents` (the JSON
of the last accepted set, see "Set route of a host") and `accepted_at`.

#### Scenario: A second set
- **WHEN** a host accepts another set
- **THEN** the one record has the new set

#### Scenario: A reopened database
- **WHEN** the daemon opens its database again
- **THEN** the accepted set is still there

### Requirement: Operation on a user command
An operation SHALL start only on a user command: an install, upgrade or
uninstall route, a CLI command of the agent, or a Desktop control of the Agents
page.

#### Scenario: A user install
- **WHEN** the user installs an agent
- **THEN** an operation starts

### Requirement: No operation from other events
A daemon start, a refresh, a launch and a host setup SHALL start no operation.

#### Scenario: A refresh
- **WHEN** the daemon starts, refreshes or launches
- **THEN** nothing is installed

### Requirement: Sync of the user's command
The sync SHALL apply on a host what the user commanded on the source.

#### Scenario: A source install
- **WHEN** the user installs an agent on the source
- **THEN** the host installs it through the sync

### Requirement: One operation for each agent
One agent SHALL have one operation at a time.

#### Scenario: A second operation
- **WHEN** an operation of the agent runs and another is asked
- **THEN** only one runs

### Requirement: Operations of different agents
Operations of different agents SHALL run at the same time.

#### Scenario: Two agents
- **WHEN** the user installs two agents
- **THEN** both operations run together

### Requirement: Operations at a daemon stop
A daemon that stops SHALL end its operations.

#### Scenario: A stop during an install
- **WHEN** the daemon stops
- **THEN** the operation ends

### Requirement: No resumed operation
The next start of a daemon SHALL NOT continue an operation that its stop ended.

#### Scenario: A start after a stop
- **WHEN** the daemon starts after a stop during an install
- **THEN** the operation does not continue

### Requirement: Wait of a stop for operations
The stop SHALL wait for the operations.

#### Scenario: A stop during an operation
- **WHEN** the daemon stops while an operation runs
- **THEN** the stop waits for it

### Requirement: Operation that starts during a stop
No operation that starts during the stop SHALL be able to hold it.

#### Scenario: A stop while a command starts
- **WHEN** an operation starts as the daemon stops
- **THEN** the stop ends

#### Scenario: A stop while a host applies a set
- **WHEN** the daemon stops during the work of a set
- **THEN** the stop ends

### Requirement: Probe at the end of an install
An install SHALL end with a probe that has 60 seconds. The first start of a
program can unpack files, which takes more than the five seconds of "Time limit
of a probe" in `agent-launch`.

#### Scenario: A slow first start
- **WHEN** the program takes more than five seconds
- **THEN** the probe waits up to 60 seconds

### Requirement: Record before the install probe
The record of an install SHALL be written before this probe.

#### Scenario: An install
- **WHEN** the probe starts
- **THEN** the record exists

### Requirement: Rejected first probe
An agent whose first probe is rejected SHALL stay installed. Many agents are
rejected until the user signs in.

#### Scenario: No sign-in
- **WHEN** the first probe is rejected
- **THEN** the agent stays installed

### Requirement: Reason of a rejected first probe
The list SHALL show the reason of a rejected first probe.

#### Scenario: No sign-in
- **WHEN** the first probe is rejected
- **THEN** the list shows why

### Requirement: Stop during the install probe
An install whose daemon stops during this probe SHALL stay installed, for the
same reason: many agents are rejected until the user signs in.

#### Scenario: A stop during the probe
- **WHEN** the daemon stops during the probe
- **THEN** the agent is installed

### Requirement: Upgrade beside the old version
An upgrade SHALL install the version of the index beside the old one, and probe
it with the limit of the install probe (see "Probe at the end of an install").

#### Scenario: An upgrade
- **WHEN** the user upgrades an agent
- **THEN** both versions exist until the probe ends

### Requirement: Pass of an upgrade probe
The new version SHALL pass when it is `ready`. Where the old version is
`rejected` at that time, the new version also passes when it negotiates ACP
version 1, so an agent without a sign-in can upgrade.

#### Scenario: A ready new version
- **WHEN** the new version is `ready`
- **THEN** the upgrade passes

#### Scenario: A rejected old version
- **WHEN** the old version is `rejected` and the new one negotiates ACP 1
- **THEN** the upgrade passes

### Requirement: Record of a passed upgrade
A pass SHALL replace the record in one write.

#### Scenario: A passed upgrade
- **WHEN** the probe passes
- **THEN** the record names the new version

### Requirement: Version after a passed upgrade
The next launch or resume after a pass SHALL use the new version.

#### Scenario: A resume
- **WHEN** a session resumes after a passed upgrade
- **THEN** it uses the new version

### Requirement: Failed upgrade probe
A failure of the upgrade probe SHALL remove the new version directory.

#### Scenario: A failed probe
- **WHEN** the new version fails its probe
- **THEN** its directory is removed

### Requirement: Record after a failed upgrade
A failure of the upgrade probe SHALL keep the record.

#### Scenario: A failed probe
- **WHEN** the new version fails its probe
- **THEN** the old version stays

### Requirement: Operation of a failed upgrade
A failure of the upgrade probe SHALL fail the operation with the reason of the
probe.

#### Scenario: A failed probe
- **WHEN** the new version fails its probe
- **THEN** the operation fails with the reason

### Requirement: Session through an upgrade
A running session SHALL keep its process through an upgrade.

#### Scenario: A live session
- **WHEN** its agent is upgraded
- **THEN** its process goes on

#### Scenario: Its directory
- **WHEN** its agent is upgraded while it runs
- **THEN** its version directory stays

### Requirement: Removal of an old version directory
Ariadne SHALL delete an old version directory when no live session has its
version in `agent_version`. An agent can load files late.

#### Scenario: The last session ends
- **WHEN** no live session runs the old version
- **THEN** its directory is deleted

### Requirement: Lock of a launch and a deletion
A launch and a deletion SHALL take the same lock, so no launch starts in a
directory that goes.

#### Scenario: A launch during a deletion
- **WHEN** a launch meets a deletion
- **THEN** one runs after the other

### Requirement: Install route
`POST /v1/acp-agents/{id}/install` SHALL have no body.

#### Scenario: A new install
- **WHEN** a client posts an install
- **THEN** the request has no body

### Requirement: Answer of the install route
The install route SHALL answer `202` with the `AcpAgentDto` when the operation
starts.

#### Scenario: A new install
- **WHEN** a client posts an install and the operation starts
- **THEN** the answer is `202` with the agent

### Requirement: Install of an installed version
Where the version of the index is installed and its program exists, the install
route SHALL answer `200`.

#### Scenario: Already installed
- **WHEN** the current version is installed
- **THEN** the answer is `200`

### Requirement: No work for an installed version
Where the version of the index is installed and its program exists, the install
route SHALL do nothing.

#### Scenario: Already installed
- **WHEN** the current version is installed
- **THEN** no operation starts

### Requirement: Install of missing files
Where the files are missing, the install route SHALL install the version of the
record again.

#### Scenario: Removed files
- **WHEN** the program of the record is gone
- **THEN** the install restores that version

### Requirement: Upgrade route
`POST /v1/acp-agents/{id}/upgrade` SHALL have no body.

#### Scenario: An upgrade
- **WHEN** a client posts an upgrade
- **THEN** the request has no body

### Requirement: Answer of the upgrade route
The upgrade route SHALL answer `202` with the `AcpAgentDto`.

#### Scenario: An upgrade
- **WHEN** a client posts an upgrade
- **THEN** the answer is `202` with the agent

### Requirement: Uninstall route
`DELETE /v1/acp-agents/{id}/install` SHALL remove the record, the kept catalog
and the version directories.

#### Scenario: An uninstall
- **WHEN** a client deletes the install
- **THEN** the record and directories are gone

### Requirement: Answer of the uninstall route
The uninstall route SHALL answer `200` with the `AcpAgentDto`.

#### Scenario: An uninstall
- **WHEN** a client deletes the install
- **THEN** the answer is `200` with the agent

### Requirement: Settings after an uninstall
The flags, the pins and the model settings of an uninstalled agent SHALL stay.

#### Scenario: An agent with flags
- **WHEN** it is uninstalled
- **THEN** its flags, pins and model settings stay

### Requirement: Uninstall of a replaced agent
The uninstall route SHALL also work for an installed agent that a custom entry
replaces.

#### Scenario: A replaced agent
- **WHEN** a custom entry replaces an installed agent
- **THEN** the uninstall removes the installed one

### Requirement: Error envelope of agent refusals
The refusals of agent operations SHALL use the error envelope.

#### Scenario: A refusal
- **WHEN** the daemon refuses an install, upgrade or uninstall
- **THEN** the answer uses the error envelope

### Requirement: Unknown agent
Where neither the index, a record nor a custom entry has the id, the answer
SHALL be `404 unknown_agent`.

#### Scenario: An operation on an id that nothing has
- **WHEN** a request meets this case
- **THEN** the answer is `404 unknown_agent`

### Requirement: Agent that is not installed
The answer SHALL be `404 agent_not_installed` for an upgrade or an uninstall of
an agent with no record.

#### Scenario: An uninstall of an agent with no record
- **WHEN** a request meets this case
- **THEN** the answer is `404 agent_not_installed`

### Requirement: Operation on a custom id
The answer SHALL be `409 custom_agent` for an install or an upgrade of an id
that a custom entry holds.

#### Scenario: An install of a custom id
- **WHEN** a request meets this case
- **THEN** the answer is `409 custom_agent`

### Requirement: Install over an older version
The answer SHALL be `409 agent_installed` for an install where an older version
is installed. The message names the upgrade.

#### Scenario: An install where an older version is installed
- **WHEN** a request meets this case
- **THEN** the answer is `409 agent_installed`
- **AND** the message names the upgrade

### Requirement: Upgrade of the newest version
The answer SHALL be `409 agent_current` for an upgrade where the index has no
newer version.

#### Scenario: An upgrade with no newer version
- **WHEN** a request meets this case
- **THEN** the answer is `409 agent_current`

### Requirement: Busy agent
The answer SHALL be `409 agent_busy` while an operation of the agent runs.

#### Scenario: A second operation
- **WHEN** a request meets this case
- **THEN** the answer is `409 agent_busy`

### Requirement: Agent in use
The answer SHALL be `409 agent_in_use` for an uninstall while a live session
runs the agent. The message names the sessions.

#### Scenario: An uninstall with a live session
- **WHEN** a request meets this case
- **THEN** the answer is `409 agent_in_use`
- **AND** the message names the sessions

### Requirement: Operation on a managed host
The answer SHALL be `409 agent_managed` for an install, upgrade or uninstall on
a managed host (see "Managed host").

#### Scenario: An install on a managed host
- **WHEN** a request meets this case
- **THEN** the answer is `409 agent_managed`

### Requirement: Fault after an accepted operation
A fault found after the `202`, such as a missing runner, SHALL be the `error` of
the operation.

#### Scenario: A missing runner
- **WHEN** the runner is missing after the `202`
- **THEN** the operation has the `error`

### Requirement: Order of the agent list
`GET /v1/acp-agents` SHALL list each installed agent and each custom entry in
the order of `agent-launch`, then each other entry of the index in index order.

#### Scenario: Installed, custom and available
- **WHEN** a client reads the list
- **THEN** installed and custom agents come first, then the other entries of the
  index

### Requirement: List of a refresh
`POST /v1/acp-agents/refresh` SHALL answer the same list as `GET
/v1/acp-agents`.

#### Scenario: A refresh
- **WHEN** a client refreshes
- **THEN** the answer is the same kind of list

### Requirement: not_installed status
`AcpAgentStatus` SHALL get the value `not_installed`.

#### Scenario: An available agent
- **WHEN** a client reads an agent that is not installed
- **THEN** its status is `not_installed`

### Requirement: Fields of an agent that is not installed
An agent with the status `not_installed` SHALL have an empty `command`, no
capability, no degradation and a null `rejection_reason`.

#### Scenario: An available agent
- **WHEN** a client reads it
- **THEN** it has these empty values

### Requirement: New fields of AcpAgentDto
`AcpAgentDto` SHALL get the fields of this table:

```
| Field | Content |
| --- | --- |
| `name` | the `name` of the entry, else the id |
| `description` | the `description` of the entry, or null |
| `kind` | the kind of the entry for this machine (see "Choice of a kind"), or null |
| `index_version` | the version of the index, or null |
| `install` | null, or `{version, kind, installed_at}` of the record |
| `upgrade_version` | the version of the index where it is newer than the installed one, else null |
| `pinned` | true when an unfinished goal or task pins a model of the agent |
| `operation` | null, or the `AgentOperationDto` that runs or that failed last |
```

#### Scenario: An installed agent
- **WHEN** a client reads it
- **THEN** it has these fields

### Requirement: Fields of a custom entry
A custom entry SHALL have null in `kind`, `index_version`, `install` and
`upgrade_version`.

#### Scenario: A custom entry
- **WHEN** a client reads it
- **THEN** these four fields are null

### Requirement: Fields of AgentOperationDto
`AgentOperationDto` SHALL have `action` (`install` or `upgrade`), `version`,
`state` (`running` or `failed`), `phase` (`downloading`, `installing` or
`probing`), `received_bytes`, `total_bytes`, `error`, `started_at` and
`finished_at`.

#### Scenario: A running operation
- **WHEN** a client reads it
- **THEN** it has these fields

### Requirement: Bytes of an operation
The bytes of an operation SHALL be null outside an archive download.

#### Scenario: A probing operation
- **WHEN** the phase is `probing`
- **THEN** the bytes are null

### Requirement: Total bytes with no length
`total_bytes` SHALL be null where the server gives no length.

#### Scenario: No length
- **WHEN** the server gives no length
- **THEN** `total_bytes` is null

### Requirement: Operation after a success
A success SHALL clear `operation`.

#### Scenario: A success
- **WHEN** an operation succeeds
- **THEN** `operation` is null

### Requirement: Operation after a failure
A failure SHALL stay in `operation` until the next operation of the agent or the
next daemon start.

#### Scenario: A failure
- **WHEN** an operation fails
- **THEN** `operation` keeps the failure until the next one or a restart

### Requirement: Record of an answer with no operation
An answer with a null `operation` SHALL never show the record from before an
operation that ended while the daemon made the answer.

#### Scenario: An upgrade ends during a read
- **WHEN** an upgrade ends while the list is read
- **THEN** the answer has the new version

### Requirement: Reread around an operation
Where an operation starts or ends during a read, the daemon SHALL read again.

#### Scenario: A change during a read
- **WHEN** an operation starts during a read
- **THEN** the daemon reads once more

### Requirement: Newer version
A version SHALL be newer when its three numbers, compared in order as numbers,
are higher.

#### Scenario: Numeric order
- **WHEN** `1.10.0` and `1.9.0` are compared
- **THEN** `1.10.0` is newer

### Requirement: Refresh of the index
A refresh SHALL download the index (`agent-launch`, "Refresh download").

#### Scenario: A refresh
- **WHEN** the user refreshes
- **THEN** the index is downloaded

### Requirement: Upgrade version at a refresh
A refresh SHALL set `upgrade_version`.

#### Scenario: A newer version
- **WHEN** a refresh finds a newer version
- **THEN** `upgrade_version` marks it

### Requirement: Probes of a refresh
A refresh SHALL probe the installed agents and the custom entries.

#### Scenario: A refresh
- **WHEN** the user refreshes
- **THEN** each installed agent and custom entry is probed

### Requirement: No install in a refresh
A refresh SHALL install nothing.

#### Scenario: A refresh
- **WHEN** a refresh runs
- **THEN** no agent is installed

### Requirement: Ranking after a refresh
On `local`, a refresh SHALL then rank the unranked models
(`models-effort-and-pins`, "Ranking after a refresh").

#### Scenario: Unranked models
- **WHEN** a refresh on `local` ends
- **THEN** the unranked models are ranked

### Requirement: acp_agent_updated event
The event `acp_agent_updated` SHALL carry the full `AcpAgentDto` after each
change of an operation, a record or `upgrade_version`.

#### Scenario: A change
- **WHEN** an operation changes
- **THEN** the event carries the agent

### Requirement: Rate of download progress events
Download progress SHALL send at most one event each second, because each open
client gets every event.

#### Scenario: A fast download
- **WHEN** bytes arrive many times a second
- **THEN** at most one event goes each second

### Requirement: Agents that lists and pins know
`GET /v1/agents`, `GET /v1/models` and a new pin SHALL know installed agents and
custom entries only.

#### Scenario: An available agent
- **WHEN** an agent is `not_installed`
- **THEN** it has no flags, no models and no pin

### Requirement: Flags of an agent
`PUT /v1/agents/{id}` SHALL accept an id that is one of these on `local` or on a
`ready` host.

#### Scenario: A host-only agent
- **WHEN** only a `ready` host has the agent
- **THEN** `local` accepts its flags

### Requirement: Install routes in OpenAPI
The OpenAPI document SHALL carry the routes, the fields and the event of the
agent install.

#### Scenario: The document
- **WHEN** a client reads the OpenAPI document
- **THEN** it has them

### Requirement: Install command
`ariadne agent install <id>` SHALL call the install route.

#### Scenario: An install
- **WHEN** the user runs `ariadne agent install <id>`
- **THEN** the CLI calls the install route

### Requirement: Upgrade command
`ariadne agent upgrade <id>` SHALL call the upgrade route.

#### Scenario: An upgrade
- **WHEN** the user runs `ariadne agent upgrade <id>`
- **THEN** the CLI calls the upgrade route

### Requirement: Uninstall command
`ariadne agent uninstall <id>` SHALL call the uninstall route.

#### Scenario: An uninstall
- **WHEN** the user runs `ariadne agent uninstall <id>`
- **THEN** the CLI calls the route and prints the id

### Requirement: Follow of an operation on the CLI
The install and upgrade commands SHALL follow the operation to its end.

#### Scenario: An install
- **WHEN** the user runs `agent install`
- **THEN** the command ends when the operation ends

### Requirement: Progress on a terminal
The install and upgrade commands SHALL show the phase and the received bytes on
a terminal.

#### Scenario: A terminal
- **WHEN** a download runs
- **THEN** the command shows the phase and bytes

### Requirement: Cause of a failed agent command
A failure of an install or upgrade command SHALL print the cause.

#### Scenario: A failed operation
- **WHEN** the operation fails
- **THEN** the CLI prints the cause

### Requirement: Exit of a failed agent command
A failure of an install or upgrade command SHALL exit unsuccessfully.

#### Scenario: A failed operation
- **WHEN** the operation fails
- **THEN** the CLI exits with a failure

### Requirement: Columns of agent ls
`ariadne agent ls` SHALL add the columns `version` and `upgrade`.

#### Scenario: A list
- **WHEN** the user runs `agent ls`
- **THEN** it has `version` and `upgrade`

### Requirement: Available agents on the CLI
`ariadne agent ls --available` SHALL list the agents with the status
`not_installed`, with id, name, kind and version.

#### Scenario: The other agents
- **WHEN** the user runs `agent ls --available`
- **THEN** it lists the agents that are not installed

### Requirement: Agents of a CLI refresh
`ariadne agent refresh` SHALL list installed agents and custom entries.

#### Scenario: A refresh
- **WHEN** the user runs `agent refresh`
- **THEN** it lists installed agents and custom entries

### Requirement: Local-only agent commands
The three agent operation commands SHALL be local only
(`command-line-interface`, "Synced settings that are local only").

#### Scenario: A local command
- **WHEN** the user runs one with no `--host`
- **THEN** it acts on `local`

### Requirement: Refusal of a host for agent commands
With `--host`, the refusal SHALL say that `local` syncs the agents to every
host.

#### Scenario: A host flag
- **WHEN** the user runs `agent install` with `--host`
- **THEN** the CLI refuses and says that `local` syncs

### Requirement: Doctor on pinned agents
`ariadne doctor` SHALL name each agent that is `pinned` and `not_installed`,
with its install command.

#### Scenario: A pinned agent
- **WHEN** a pinned agent is not installed
- **THEN** doctor names it with its install command

### Requirement: Doctor with no ready agent
With no ready agent, `ariadne doctor` SHALL name `ariadne agent ls --available`.

#### Scenario: No ready agent
- **WHEN** no agent is ready
- **THEN** doctor names the command

### Requirement: Tabs of the Agents page
An installed agent and a custom entry SHALL have a tab.

#### Scenario: An installed agent
- **WHEN** the Agents page opens
- **THEN** each installed agent and custom entry has a tab

### Requirement: No tab for a missing agent
An agent that each selected host reports as `not_installed` SHALL have no tab.

#### Scenario: An available agent
- **WHEN** every selected host reports it `not_installed`
- **THEN** it has no tab

### Requirement: Named missing agents on the page
The Agents page SHALL name each agent of `local` that is `not_installed` and is
`pinned` or has an `operation`, with Install.

#### Scenario: A pinned agent
- **WHEN** a pinned agent of `local` is not installed
- **THEN** the page names it with Install

### Requirement: Add agent dialog
"Add agent" SHALL open a dialog with the `not_installed` agents of `local`, a
text search over id, name and description, and Install on each row.

#### Scenario: A search
- **WHEN** the user types part of a description
- **THEN** the matching agents show

#### Scenario: First agent
- **WHEN** the first agent appears while the dialog is open
- **THEN** the dialog stays open

### Requirement: Row with no kind
A row of the dialog with a null `kind` SHALL have a disabled Install.

#### Scenario: No build
- **WHEN** a row has no kind
- **THEN** Install is disabled

### Requirement: Reason of a disabled Install
A row of the dialog with a null `kind` SHALL say why its Install is disabled.

#### Scenario: No build
- **WHEN** a row has no kind
- **THEN** the row gives the reason

### Requirement: Tab of an installed agent
A tab of an installed agent SHALL show its version and kind, Uninstall, and
"Upgrade to <version>" where `upgrade_version` is set.

#### Scenario: A newer version
- **WHEN** `upgrade_version` is set
- **THEN** the tab has "Upgrade to <version>"

#### Scenario: No newer version
- **WHEN** `upgrade_version` is null
- **THEN** the tab has no upgrade control

#### Scenario: A custom agent
- **WHEN** a custom agent has a tab
- **THEN** it has no install, upgrade or uninstall control

### Requirement: Uninstall confirmation
Uninstall SHALL ask first.

#### Scenario: An uninstall
- **WHEN** the user presses Uninstall
- **THEN** the page asks before it uninstalls

### Requirement: Target of the page writes
Each write of the Agents page SHALL go to `local`.

#### Scenario: An install from the dialog
- **WHEN** the user presses Install
- **THEN** the write goes to `local`

### Requirement: Update mark of a tab
A tab whose agent has an `upgrade_version` on `local` SHALL be marked "update".

#### Scenario: A newer version on local
- **WHEN** a refresh finds a newer version
- **THEN** the tab is marked "update"

#### Scenario: A refresh with a named host selected
- **WHEN** only a named host is selected
- **THEN** a refresh also refreshes `local`

### Requirement: Running operation on the page
A running operation SHALL show its phase and its bytes.

#### Scenario: A running install
- **WHEN** an install runs
- **THEN** the tab shows the phase and bytes

#### Scenario: Two hosts in one operation
- **WHEN** the operation of `local` joins a selected host
- **THEN** the page names both hosts

### Requirement: Controls during an operation
A running operation SHALL disable the controls of its agent.

#### Scenario: A running install
- **WHEN** an install runs
- **THEN** the controls of the agent are disabled

### Requirement: Failed operation on the page
A failed operation SHALL show its `error`.

#### Scenario: A failed install
- **WHEN** an operation fails
- **THEN** the page shows the error

### Requirement: Version on each host
The header line of each host (`desktop-app`, "Version and operation in a
discovery line") SHALL show the version on that host.

#### Scenario: Two hosts
- **WHEN** two hosts have different versions
- **THEN** each header shows its version

### Requirement: Agent events on the page
`acp_agent_updated` SHALL patch the agent of its host.

#### Scenario: An event
- **WHEN** an `acp_agent_updated` event arrives
- **THEN** the agent of that host is patched

#### Scenario: An uninstalled agent out of the index
- **WHEN** the event is of an uninstalled agent that left the index
- **THEN** the page drops it

### Requirement: Flags and models after an operation
When `operation` is null, `acp_agent_updated` SHALL also read the flags and the
models again.

#### Scenario: An ended operation
- **WHEN** an event with a null `operation` arrives
- **THEN** the flags and the models are read again

### Requirement: Set route of a host
`PUT /v1/acp-agents/installed` SHALL take `AgentSetDto`: `{agents: [{id,
version, entry}]}`.

#### Scenario: A set
- **WHEN** the source puts its set
- **THEN** the host takes it

### Requirement: Content of the source set
The set SHALL have each installed agent of the source that no custom entry of
the source replaces.

#### Scenario: A replaced agent
- **WHEN** a custom entry of the source replaces an installed agent
- **THEN** the set leaves it out

### Requirement: Entry of a set agent
`entry` of a set agent SHALL be the JSON of the record, because the index of the
host can have another version.

#### Scenario: Another index
- **WHEN** the host index has another version
- **THEN** the host takes the entry of the set

### Requirement: Check of a whole set
The host SHALL check the whole set before it saves anything.

#### Scenario: One bad agent
- **WHEN** one agent of the set is bad
- **THEN** nothing changes

### Requirement: Refused set
The host SHALL answer `400` and name the agent in each of these cases:

```
An id or a version does not match the pattern of an index entry.
Two agents have the same id. Two agents can have the same version.
entry.id is not id, or entry.version is not version.
The refusal of shells and of env -S refuses the entry.
```

#### Scenario: A duplicate id
- **WHEN** two agents have the same id
- **THEN** the answer is `400` and names the agent

#### Scenario: Two agents with one version
- **WHEN** two agents have the same version
- **THEN** the set is accepted

#### Scenario: Another id in the entry
- **WHEN** `entry.id` is not `id`
- **THEN** the set is refused

### Requirement: No change by a refused set
A refused set SHALL change nothing on the host.

#### Scenario: A duplicate id
- **WHEN** two agents have the same id
- **THEN** nothing changes

### Requirement: Accepted set
Else the host SHALL save the set (see "Record of the synced set").

#### Scenario: A good set
- **WHEN** the set passes the checks
- **THEN** the host saves it

### Requirement: Answer of an accepted set
The host SHALL answer an accepted set with `202` and `AgentSetStatusDto`. A long
download must not hold the later pushes.

#### Scenario: A good set
- **WHEN** the set passes the checks
- **THEN** the answer is `202` at once

### Requirement: Work of an accepted set
The host SHALL do the work of an accepted set in the background.

#### Scenario: A long download
- **WHEN** a set needs a long download
- **THEN** the answer does not wait for it

### Requirement: Equal registry agents
The host SHALL make its registry agents equal to the set.

#### Scenario: A new set
- **WHEN** the host works on a set
- **THEN** its registry agents match the set

### Requirement: Install of a missing set agent
The host SHALL install a missing agent, with the kind for its own platform.

#### Scenario: A missing agent
- **WHEN** the set has an agent that the host lacks
- **THEN** the host installs it for its platform

### Requirement: Version move of a set agent
The host SHALL move an agent at another version to the version of the set, by
the upgrade behavior (see "Upgrade beside the old version", "Session through an
upgrade").

#### Scenario: Another version
- **WHEN** the host has an older version
- **THEN** it moves to the version of the set

### Requirement: Removal of an agent outside the set
The host SHALL remove a registry agent that is not in the set. The removal waits
until the last live session of the agent ends.

#### Scenario: A live session
- **WHEN** a removed agent runs a session
- **THEN** it is removed after the session ends

### Requirement: Custom entry of a host
The host SHALL leave an id that its own custom entry holds.

#### Scenario: A custom entry
- **WHEN** the host has a custom entry with an id of the set
- **THEN** it stays

### Requirement: Status route of a set
`GET /v1/acp-agents/installed` SHALL answer `AgentSetStatusDto`: `{agents: [{id,
version, state, error}]}`, with one row for each agent of the set and for each
removal that waits.

#### Scenario: A status read
- **WHEN** a client reads the status
- **THEN** it has one row for each agent and removal

### Requirement: States of a set agent
The `state` of a set status row SHALL be one of these:

| State | Meaning | | --- | --- | | `installed` | the version of the set is
installed | | `custom` | a custom entry of the host holds the id | | `pending` |
the work runs or waits to run | | `removing` | the removal waits for a live
session | | `blocked` | the agent has no kind here, or its runner is missing;
`error` says which | | `failed` | a download, a check, a runner or an upgrade
probe failed; `error` has the cause |

#### Scenario: Each state
- **WHEN** the host has an agent in each case
- **THEN** the status names each state

### Requirement: Status with no saved set
A daemon with no saved set SHALL answer an empty list.

#### Scenario: No set
- **WHEN** a daemon saved no set
- **THEN** the list is empty

### Requirement: Search for a missing runner
The host SHALL look for the missing runner of a `blocked` agent at each host
check.

#### Scenario: A blocked agent
- **WHEN** a host check comes
- **THEN** the host looks for the runner

### Requirement: Install of a blocked agent
The host SHALL install a `blocked` agent when its missing runner is there.

#### Scenario: A runner appears
- **WHEN** the user installs `uv` on the host
- **THEN** the blocked agent installs

### Requirement: Retry of failed agents by a new set
The same set in a new `PUT` SHALL try each `failed` agent again.

#### Scenario: A second put
- **WHEN** the source puts the same set
- **THEN** each failed agent is tried again

### Requirement: Set work after a host start
A host start SHALL continue the work of its saved set.

#### Scenario: A restart
- **WHEN** the host restarts with a saved set
- **THEN** it continues the work

### Requirement: Last saved set
The set that the host saved last SHALL be the only one that counts.

#### Scenario: A newer set
- **WHEN** a second set arrives
- **THEN** only the second counts

### Requirement: Order of saved sets
The host SHALL save the sets one at a time, in the order in which it takes the
requests.

#### Scenario: Two puts
- **WHEN** two sets arrive together
- **THEN** they are saved one after the other

### Requirement: Running operation that a new set keeps
When the host saves a set that differs from the one before it, a running
operation SHALL continue where the new set has the same id and version.

#### Scenario: The same version
- **WHEN** the new set keeps an agent's id and version
- **THEN** its operation goes on

### Requirement: Running operation that a new set stops
Else the host SHALL stop the running operation, as a failed install or upgrade
(see "Failed install directory", "Failed upgrade probe"), but with no `error`.

#### Scenario: A dropped agent
- **WHEN** a new set replaces an install that runs
- **THEN** the operation stops with no error

### Requirement: Work of the new set after a stop
The host SHALL then start the work of the new set for that agent.

#### Scenario: A new version
- **WHEN** the old operation stops
- **THEN** the work for the new version starts

### Requirement: Record write under the set lock
The write of a record SHALL check the saved set under the lock of the save.

#### Scenario: A write during a save
- **WHEN** a record write meets a save
- **THEN** it checks the saved set under the same lock

### Requirement: Late result of an old set
A result for a version that the set does not have SHALL write no record.

#### Scenario: A late install
- **WHEN** an install of an old version ends late
- **THEN** no record is written

### Requirement: Directory of a late result
The version directory of a result that the set does not have SHALL be removed.

#### Scenario: A late install
- **WHEN** an install of an old version ends late
- **THEN** its directory is removed

### Requirement: Removal that a new set ends
A removal that waits SHALL end where the new set has the agent. The versions are
then compared as for any set agent (see "Version move of a set agent").

#### Scenario: An agent back in the set
- **WHEN** a new set has an agent whose removal waits
- **THEN** the removal ends

### Requirement: Agent that a new set lacks
An agent that the new set does not have SHALL get a removal, or no row where it
has no record.

#### Scenario: Never installed
- **WHEN** a dropped agent has no record
- **THEN** it has no status row

### Requirement: Status after an accepted set
From the `202` on, each status answer SHALL be about the new set.

#### Scenario: A read after the put
- **WHEN** a client reads the status after the `202`
- **THEN** it is about the new set

### Requirement: Pending agent of a new set
An agent whose version is not yet installed SHALL be `pending` at the new
version, also while the host stops the old operation.

#### Scenario: During a stop
- **WHEN** the host still stops the old operation
- **THEN** the status says `pending` at the new version

### Requirement: Order of the set push
The source SHALL push the set after the AI gateways and before the AI permission
settings (`hosts`, "Push on ready").

#### Scenario: The full push
- **WHEN** the full push runs
- **THEN** the set goes after the gateways and before the AI permission settings

### Requirement: Set push on a record change
The source SHALL push the set after each change of its records.

#### Scenario: A record change
- **WHEN** the source installs an agent
- **THEN** it pushes the set

### Requirement: Digest item of the set
The digest item `acp_agents` (`daemon-link`, "Set that the host digests") SHALL
cover the ids and versions of the last accepted set.

#### Scenario: A drifted digest
- **WHEN** the host's set differs
- **THEN** the source pushes the set

### Requirement: Host with no saved set in the digest
A host with no saved set SHALL have no `acp_agents` item, so the source pushes.

#### Scenario: No set
- **WHEN** a host saved no set
- **THEN** the source pushes its set

### Requirement: Empty set
The empty set SHALL be a set.

#### Scenario: No installed agents
- **WHEN** the source has no installed agent
- **THEN** it pushes an empty set and the host saves it

### Requirement: Status read of the source
The source SHALL read the status with each digest read, and at each host check
while an agent is `pending`.

#### Scenario: A pending agent
- **WHEN** an agent is `pending`
- **THEN** the source reads the status at each host check

### Requirement: Status in the host sync
The `HostDto.sync` of the host SHALL show the agent status.

#### Scenario: A host read
- **WHEN** a client reads the host
- **THEN** `sync` shows the agent status

### Requirement: Pending agent in the sync
A `pending` agent SHALL keep the host `pending`.

#### Scenario: Work under way
- **WHEN** an agent is `pending`
- **THEN** the host is `pending`

### Requirement: Failed agent in the sync
A `failed` agent SHALL make the host `failed`, with a problem of kind `failure`
and the item `agent <id>`.

#### Scenario: A failed install
- **WHEN** an agent is `failed`
- **THEN** the host is `failed` with the problem `agent <id>`

### Requirement: Retry of a failed agent
The set of a failed agent SHALL be pushed again as a failed push is (`hosts`,
"Retry of a failed push").

#### Scenario: A failed agent
- **WHEN** the backoff ends
- **THEN** the set is pushed again

### Requirement: Set push while an agent fails
Each full push (`hosts`, "Push on ready") SHALL send the set again while an
agent is failed, also where the digest does not differ. So a sync request
(`hosts`, "Full push of a sync request") tries the agent again at once.

#### Scenario: A sync request
- **WHEN** the user asks for a sync with a failed agent
- **THEN** the agent is tried again at once

### Requirement: Failed agents in the sync error
`HostSyncDto.error` SHALL name each failed agent.

#### Scenario: Two failed agents
- **WHEN** two agents are `failed`
- **THEN** `error` names both

### Requirement: Agent that fails while a push waits
An agent that fails while the set waits for that push SHALL be in both the
problems and the `error` at the next read.

#### Scenario: A later failure
- **WHEN** another agent fails while the set waits
- **THEN** it is a problem at once and in `error`

### Requirement: Blocked agent in the sync
A `blocked` agent SHALL be a problem of kind `warning` with the item `agent
<id>` and the `error` as its message.

#### Scenario: No kind here
- **WHEN** an agent is `blocked`
- **THEN** the problem is a `warning` with its cause

### Requirement: Host state with a blocked agent
The host with a `blocked` agent SHALL stay `in_sync`, because a retry does not
help.

#### Scenario: A blocked agent
- **WHEN** only a blocked agent remains
- **THEN** the host is `in_sync`

### Requirement: Other agent states in the sync
`removing`, `installed` and `custom` SHALL change nothing in the sync.

#### Scenario: A removal that waits
- **WHEN** an agent is `removing`
- **THEN** the sync state does not change for it

### Requirement: Older host and the set
A host that answers `404` to the `PUT` SHALL give a failed push whose reason
says to update the host.

#### Scenario: An older host
- **WHEN** the set route answers `404`
- **THEN** the reason says to update the host

### Requirement: Other pushes to an older host
For a host that answers `404` to the set `PUT`, the other pushes SHALL continue.

#### Scenario: An older host
- **WHEN** the set route answers `404`
- **THEN** it takes its other settings

### Requirement: Managed host
A host SHALL be managed while a source read its digest or pushed a set in the
last 5 minutes. The source reads the digest each 60 seconds, so this is five
missed reads.

#### Scenario: A live source
- **WHEN** the source read the digest a minute ago
- **THEN** the host is managed

### Requirement: Managed state at a start
A daemon that starts with a saved set SHALL be managed for its first 5 minutes.

#### Scenario: A restart
- **WHEN** a host with a saved set starts
- **THEN** it is managed for 5 minutes

### Requirement: Refusals of a managed host
A managed host SHALL refuse the install, upgrade and uninstall routes, and the
message says to use the source.

#### Scenario: A managed host
- **WHEN** a user installs an agent on it
- **THEN** it refuses and says to use the source

### Requirement: Host without a source
A host that lost its source SHALL accept the install, upgrade and uninstall
routes.

#### Scenario: No source
- **WHEN** the source has not read for 5 minutes
- **THEN** the host accepts an install

### Requirement: Unmanaged host owns its agents
A host that is not managed SHALL own its agents.

#### Scenario: No source
- **WHEN** no source manages the host
- **THEN** the user decides its agents

### Requirement: Deletion of the saved set
When a host that is not managed starts an operation or an uninstall, it SHALL
first delete its saved set.

#### Scenario: A local change
- **WHEN** the user installs an agent on an unmanaged host
- **THEN** the saved set is deleted first

### Requirement: Work of a deleted set
A host that deletes its saved set SHALL stop the work of that set as a new set
does (see "Running operation that a new set stops").

#### Scenario: Work under way
- **WHEN** the user starts an operation while the work of the set runs
- **THEN** that work stops

### Requirement: Requests that keep the set
A refused request, and an install that does nothing, SHALL keep the set.

#### Scenario: A refused request
- **WHEN** an operation is refused
- **THEN** the saved set stays

### Requirement: Host with no saved set
Without a saved set, the host SHALL do no work of a set, also after a restart,
so nothing undoes the command of the user.

#### Scenario: A restart after a local change
- **WHEN** the host restarts after a local change
- **THEN** the change stays until the source connects

### Requirement: Digest after a deleted set
The digest of a host with a deleted set SHALL have no item `acp_agents`.

#### Scenario: A deleted set
- **WHEN** the source reads the digest
- **THEN** it has no `acp_agents`

### Requirement: Source push after a local change
When the source connects again, its first digest read finds no item, and the
source SHALL push its set, also where the set did not change.

#### Scenario: An unchanged source
- **WHEN** the source connects after a local change
- **THEN** it pushes its set

### Requirement: Source versions after a local change
After that push, the versions of the source SHALL win.

#### Scenario: A local change of a version
- **WHEN** the source connects after a local change
- **THEN** the host takes the versions of the source

### Requirement: No ACP agent package in setup
Host setup and host update SHALL install no ACP agent package.

#### Scenario: A setup with an agent
- **WHEN** a setup prepares an agent
- **THEN** it installs no agent package

### Requirement: Kept parts of setup
Host setup and host update SHALL keep the install of Node.js and uv, the
provider CLIs, the sign-in copy and the sign-in checks.

#### Scenario: A provider CLI
- **WHEN** setup prepares a Codex agent
- **THEN** it still installs the provider CLI

### Requirement: Sync installs the agents
The sync SHALL install the agents after setup connects the host.

#### Scenario: A new host
- **WHEN** setup connects it
- **THEN** the sync installs the agents

### Requirement: Selected agents of setup
`tools.agents` SHALL select the agents that the host is prepared for.

#### Scenario: A selection
- **WHEN** a request lists an agent in `tools.agents`
- **THEN** the setup prepares that agent

### Requirement: Title of the preparation step
The step `tool:<agent>` SHALL have the title `Prepare <name>`.

#### Scenario: A step
- **WHEN** a client reads it
- **THEN** its title is `Prepare <name>`

### Requirement: Install of what an agent lacks
The preparation step SHALL install what is missing: Node.js for the kind `npx`,
uv for the kind `uvx`, and the provider CLI with the Node.js that it needs.

#### Scenario: A missing provider CLI
- **WHEN** an agent lacks its provider CLI
- **THEN** the review names the Node.js that it needs

### Requirement: Kind of the preparation
The kind of a preparation SHALL be the kind of the entry for the platform of the
host (see "Choice of a kind").

#### Scenario: Another platform
- **WHEN** the host platform differs from the source
- **THEN** the preparation takes the kind of the host

### Requirement: Preparation with nothing to install
A step with nothing to install SHALL be complete.

#### Scenario: Nothing missing
- **WHEN** an agent has all that it needs
- **THEN** its step is complete and needs no Bash

### Requirement: Agents of an inspection
`InspectionDto.agents` SHALL list the installed agents of the source, then its
custom entries.

#### Scenario: An inspection
- **WHEN** a client inspects a machine
- **THEN** the installed agents come before the custom entries

### Requirement: on_this_machine
`on_this_machine` SHALL keep its meaning: it is true when the agent registry of
the daemon reports the agent ready (`hosts`, "Agent on this machine").

#### Scenario: A ready agent
- **GIVEN** the agent registry of the daemon reports an agent ready
- **WHEN** a client reads the inspection
- **THEN** its `on_this_machine` is true

### Requirement: Agent already present
An agent SHALL be `already_present` when nothing that its preparation installs
is missing.

#### Scenario: All present
- **WHEN** the machine has all that the agent needs
- **THEN** it is `already_present`

### Requirement: Agent that setup installs
An agent SHALL be `ariadne_installs` when setup can install what is missing.

#### Scenario: A missing runtime
- **WHEN** setup can install it
- **THEN** the agent is `ariadne_installs`

### Requirement: Manual agent
An agent SHALL be `manual` when setup cannot install what is missing, when the
entry has no kind for the host, or when it is a custom entry.

#### Scenario: A custom entry
- **WHEN** a custom entry is inspected
- **THEN** it is `manual`

### Requirement: Upgrades of an update
An update SHALL upgrade the selected runtimes and provider CLIs as before.

#### Scenario: A selected CLI
- **WHEN** an update selects an agent
- **THEN** its provider CLI is upgraded

### Requirement: Agent packages of an earlier setup
An update SHALL leave each ACP agent package that an earlier setup installed as
it is: no upgrade and no removal.

#### Scenario: An earlier package
- **WHEN** an update runs
- **THEN** the package stays as it is

### Requirement: The set is not a portable setting
The set SHALL NOT be a portable setting (`hosts`, "Portable fields", "File of
accepted settings" do not name it), because `PortableConfigDto` refuses an
unknown field, so a new field would stop every setting of an older host.

#### Scenario: An older host
- **WHEN** the source pushes its portable settings
- **THEN** they have no agent set field

### Requirement: Agent that ran from PATH
An agent that ran from `PATH` before this change SHALL stop until the user
installs it (see "Launch of an agent with no record", "Doctor on pinned agents",
"Named missing agents on the page").

#### Scenario: A PATH agent
- **WHEN** the daemon is upgraded and the agent was on `PATH` only
- **THEN** it does not start until it is installed
