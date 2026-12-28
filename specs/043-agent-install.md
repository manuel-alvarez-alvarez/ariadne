---
id: 043
status: draft
updated: 2026-12-28
areas: [store, api, daemon, cli, docs, ui]
commits: []
tests:
  - crates/ariadne-store/tests/store.rs (unbuilt)
  - crates/ariadne-daemon/tests/it/agent_install.rs (unbuilt)
  - crates/ariadne-daemon/tests/it/agent_set_sync.rs (unbuilt)
  - crates/ariadne-daemon/tests/it/hosts.rs (unbuilt)
  - crates/ariadne-cli/tests/agent_install.rs (unbuilt)
  - ui/src/features/agents/agent-install.test.tsx (unbuilt)
---

# Agent install

Ariadne installs the agents of the ACP registry index itself, under its own
home, at the exact version of the index. The user starts each install, upgrade
and uninstall. The source daemon sends its installed set to each host.

## Scope

In: the registry agents that exist, the choice of a kind, the install of each
kind, the upgrade, the uninstall, their routes, event, records, CLI commands
and Desktop controls, the sync of the installed set, and what host setup does
for an agent.

Out:

- The probe, the capabilities and the catalog of an agent: 007.
- The process of a session: 021. The relay that keeps it: 038.
- The order and the retry of the other host pushes: 037 and 041.
- A consent file, a quarantine list, a setting for the order of the kinds,
  and Windows. Ariadne has none of them.
- The cancel of an operation by the user, and the choice of a version by the
  user.

## Terms

- The **index** is the ACP registry index that 007 rule 3 selects.
- An **entry** is one agent object of the index.
- A **custom entry** is one `[[acp_agents]]` table of `config.toml`.
- An **installed agent** is a registry agent with a record (rule 26).
- The **version directory** is `<ariadne home>/agents/<id>/<version>/`.
- The **source** and the **host** are the two daemons of 041.
- An **operation** is one install, upgrade or uninstall that runs.

## Behavior

### Which agents exist

1. A registry agent exists only when Ariadne installed it. No rule searches
   `PATH` for a registry agent, and a program on `PATH` never becomes one.
2. A custom entry stays an agent, as 007 states. A custom entry with a
   registry id replaces the registry agent. Ariadne does not install, upgrade
   or remove the program of a custom entry.
3. Ariadne skips an entry whose `id` does not match `^[a-z][a-z0-9-]*$`, or
   whose `version` does not match `^[0-9]+\.[0-9]+\.[0-9]+$`. Reason: both are
   parts of a directory path. It also skips a second entry with the same `id`.
   Each other entry loads, and unknown keys are ignored.
4. The refusal of shells and of `env -S` in 012 rule 20 applies to the program
   and the arguments of an entry. A refused entry cannot be installed.
5. An installed agent that leaves the index stays installed and starts from
   its record.

### Kind and platform

6. The kind of an entry is `binary` where the index has a target for the
   platform key of the daemon. Else it is `npx` where the entry has an `npx`
   package. Else it is `uvx` where the entry has a `uvx` package. The choice
   does not depend on the runners that the machine has. A target without a
   string `archive` and a string `cmd` does not count.
7. An entry with none of the three has no kind. Its install fails with the
   cause `<id> has no build for <platform key>`.
8. The platform keys are:

   | System | Platform key |
   | --- | --- |
   | macOS on ARM 64 | `darwin-aarch64` |
   | macOS on x86-64 | `darwin-x86_64` |
   | Linux on ARM 64, not musl | `linux-aarch64` |
   | Linux on x86-64, not musl | `linux-x86_64` |
   | Linux on ARM 64, musl | `linux-aarch64-musl` |
   | Linux on x86-64, musl | `linux-x86_64-musl` |

   A Linux system is musl when `/lib/ld-musl-x86_64.so.1` or
   `/lib/ld-musl-aarch64.so.1` exists. A musl system never uses a target
   without `-musl`. Reason: it is the rule of the registry.

### Complete install or no install

9. An install works in a temporary directory inside `agents/<id>/`. Ariadne
   gives that directory the name `<version>` only after each check of rules 11
   to 22 passed. A failed install removes the temporary directory. No
   installed file depends on the temporary name. Reason: a Python environment
   can hold its own path, and would not start after the rename.
10. At startup, the daemon removes each temporary directory. It also removes
    each version directory that no record names and that no live session uses.

### Binary install

11. Ariadne downloads the `archive` of the target over HTTPS only, and checks
    each redirect in the same way. Reason: 37 of the 150 targets of the
    shipped index have no checksum, so the transport is their only protection.
    A redirect to another scheme fails with the cause `download needs HTTPS`.
    Ariadne follows 10 redirects at most. One more fails with the cause `too
    many redirects`. Reason: 10 is the common limit of HTTP clients.
12. An archive has a limit of 500 MiB. The cause is `archive is larger than
    500 MiB`. Reason: registry archives have tens of megabytes, and a much
    larger body is a fault.
13. A download fails with the cause `download stopped` when no byte arrives
    for 30 seconds (`Timeouts::agent_download_stall`). Reason: a dead
    connection must not hold the operation. It has no other time limit.
14. Where the target has `sha256`, Ariadne compares it with the SHA-256 of the
    downloaded bytes before it extracts them, without regard to letter case. A
    difference fails with the cause `Checksum mismatch for <id>`. A target
    without `sha256` installs without this check.
15. The end of the URL path, without the query, selects the format. `.zip` is
    a zip archive. `.tar.gz` and `.tgz` are tar with gzip. `.tar.bz2` and
    `.tbz2` are tar with bzip2. Each other download is a raw binary, which
    Ariadne stores at the path of `cmd`.
16. Extraction writes only inside the temporary directory. An absolute path, a
    `..` part, or a link that points outside fails with the cause `unsafe
    archive`. An item that is not a file, a directory or a link is skipped.
17. The extracted files have a limit of 2 GiB in total. The cause is `archive
    is too large`. Reason: a small archive can expand without limit.
18. The program is `cmd` with each `\` read as `/` and one leading `./`
    removed. An absolute path or a `..` part fails with the cause `unsafe
    cmd`. A path with no file fails with the cause `cmd not found: <cmd>`. The
    program gets the execute permission.

### Package install

19. An `npx` package installs with `npm`, and a `uvx` package with `uv`, into
    the version directory alone. Ariadne changes no global prefix and no uv
    tool of the user. The package must name one exact version, `name@1.2.3` or
    `name==1.2.3`. Else the install fails with the cause `<package> names no
    exact version`.
20. The runner is found on the daemon's `PATH`. Without `node` or `npm`, the
    cause is `<id> needs Node.js and npm, and this machine does not have
    them`. Without `uv`, it is `<id> needs uv, and this machine does not have
    it`.
21. The program is the executable that the package declares: the `bin` of its
    `package.json`, or its console script. With more than one, it is the one
    with the name of the package without its scope. With no such program, the
    cause is `<package> has no program to start`. No table in Ariadne names
    the program.
22. The runner has 10 minutes (`Timeouts::agent_package_install`), then its
    process group ends and the cause is `<runner> ran out of time`. Reason: a
    package can have a hundred dependencies, and a stopped registry must not
    hold the operation. A failed runner gives its last non-empty stderr line
    as the cause. npm runs the install scripts of the package, because some
    agents get their program from one.

### Launch

23. A probe and a launch start the program of the record in its version
    directory, with the arguments of the entry, then the flags of the user
    (007 rule 8). They need no download and start no package runner. A
    program that has an interpreter, such as Node.js, needs it on `PATH`.
24. The process gets the `env` of the target or of the package. A variable
    that Ariadne sets itself (007 rule 10) replaces one of the same name.
25. A launch of a registry agent with no record fails with `agent <id> is not
    installed; run "ariadne agent install <id>"`. Where the record exists and
    the program does not, the agent is `rejected` with `the files of <id>
    <version> are missing; run "ariadne agent install <id>"`.

### Records

26. The table `installed_agents` has one row for each installed agent:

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

27. The session row gets the nullable column `agent_version`: the version that
    its process runs. Each launch writes it. It is null for a custom entry.
28. The table `synced_agent_set` has at most one row, on a host: `id` (always
    1), `agents` (the JSON of the last accepted set, rule 53) and
    `accepted_at`.

### Operations

29. An operation starts only on a user command: a route of rules 34 to 36, a
    CLI command of rule 46, or a Desktop control of rule 51. A daemon start, a
    refresh, a launch and a host setup start none. The sync applies on a host
    what the user commanded on the source.
30. One agent has one operation at a time. Operations of different agents run
    at the same time. A daemon that stops ends its operations, and the next
    start does not continue them.
31. An install ends with a probe that has 60 seconds
    (`Timeouts::agent_install_probe`). Reason: the first start of a program
    can unpack files, which takes more than the five seconds of 007 rule 3.
    The record is written before this probe. An agent whose first probe is
    rejected stays installed, and the list shows the reason. Reason: many
    agents are rejected until the user signs in.
32. An upgrade installs the version of the index beside the old one, and
    probes it with the limit of rule 31. The new version passes when it is
    `ready`. Where the old version is `rejected` at that time, the new version
    also passes when it negotiates ACP version 1. Reason: an agent without a
    sign-in could never upgrade.
    - A pass replaces the record in one write. The next launch or resume uses
      the new version.
    - A failure removes the new version directory, keeps the record, and
      fails the operation with the reason of the probe.
33. A running session keeps its process through an upgrade. Ariadne deletes an
    old version directory when no live session has its version in
    `agent_version`. Reason: an agent can load files late. A launch and a
    deletion take the same lock, so no launch starts in a directory that goes.

### Routes

34. `POST /v1/acp-agents/{id}/install` has no body. It answers `202` with the
    `AcpAgentDto` when the operation starts. Where the version of the index is
    installed and its program exists, it answers `200` and does nothing. Where
    the files are missing, it installs the version of the record again.
35. `POST /v1/acp-agents/{id}/upgrade` has no body, and answers `202` with the
    `AcpAgentDto`.
36. `DELETE /v1/acp-agents/{id}/install` removes the record, the kept catalog
    and the version directories, and answers `200` with the `AcpAgentDto`. The
    flags, the pins and the model settings of the agent stay. It also works
    for an installed agent that a custom entry replaces.
37. The refusals use the error envelope:

    | Status and code | When |
    | --- | --- |
    | `404 unknown_agent` | neither the index, a record nor a custom entry has the id |
    | `404 agent_not_installed` | an upgrade or an uninstall of an agent with no record |
    | `409 custom_agent` | an install or an upgrade of an id that a custom entry holds |
    | `409 agent_installed` | an install where an older version is installed; the message names the upgrade |
    | `409 agent_current` | an upgrade where the index has no newer version |
    | `409 agent_busy` | an operation of the agent runs |
    | `409 agent_in_use` | an uninstall while a live session runs the agent; the message names the sessions |
    | `409 agent_managed` | any of the three on a managed host (rule 60) |

    A fault found after the `202`, such as a missing runner, is the `error` of
    the operation.
38. `GET /v1/acp-agents` lists each installed agent and each custom entry in
    the order of 007, then each other entry of the index in index order.
    `POST /v1/acp-agents/refresh` answers the same list.
39. `AcpAgentStatus` gets the value `not_installed`. Such an agent has an
    empty `command`, no capability, no degradation and a null
    `rejection_reason`.
40. `AcpAgentDto` gets these fields:

    | Field | Content |
    | --- | --- |
    | `name` | the `name` of the entry, else the id |
    | `description` | the `description` of the entry, or null |
    | `kind` | the kind of rule 6 for this machine, or null |
    | `index_version` | the version of the index, or null |
    | `install` | null, or `{version, kind, installed_at}` of the record |
    | `upgrade_version` | the version of the index where it is newer than the installed one, else null |
    | `pinned` | true when an unfinished goal or task pins a model of the agent |
    | `operation` | null, or the `AgentOperationDto` that runs or that failed last |

    A custom entry has null in `kind`, `index_version`, `install` and
    `upgrade_version`.
41. `AgentOperationDto` has `action` (`install` or `upgrade`), `version`,
    `state` (`running` or `failed`), `phase` (`downloading`, `installing` or
    `probing`), `received_bytes`, `total_bytes`, `error`, `started_at` and
    `finished_at`. The bytes are null outside an archive
    download, and `total_bytes` is null where the server gives no length. A
    success clears `operation`. A failure stays until the next operation of
    the agent or the next daemon start.
42. A version is newer when its three numbers, compared in order as numbers,
    are higher. A refresh downloads the index (007 rule 3), sets
    `upgrade_version`, and probes the installed agents and the custom entries.
    It installs nothing.
43. The event `acp_agent_updated` carries the full `AcpAgentDto` after each
    change of an operation, a record or `upgrade_version`. Download progress
    sends at most one event each second. Reason: each open client gets every
    event.
44. `GET /v1/agents`, `GET /v1/models` and a new pin know installed agents and
    custom entries only. `PUT /v1/agents/{id}` accepts an id that is one of
    these on `local` or on a `ready` host.
45. The OpenAPI document carries the routes, the fields and the event.

### Command line

46. `ariadne agent install <id>`, `ariadne agent upgrade <id>` and `ariadne
    agent uninstall <id>` call the routes of rules 34 to 36. The first two
    follow the operation to its end. They show the phase and the received
    bytes on a terminal. A failure prints the cause and exits unsuccessfully.
47. `ariadne agent ls` adds the columns `version` and `upgrade`. `ariadne
    agent ls --available` lists the agents with the status `not_installed`,
    with id, name, kind and version. `ariadne agent refresh` lists installed
    agents and custom entries.
48. The three commands are local only (014 rule 45). With `--host`, the
    refusal says that `local` syncs the agents to every host.
49. `ariadne doctor` names each agent that is `pinned` and `not_installed`,
    with its install command. With no ready agent, it names `ariadne agent ls
    --available`.

### Desktop Agents page

50. An installed agent and a custom entry have a tab. An agent that each
    selected host reports as `not_installed` has none. The page names each
    agent that is `pinned` and `not_installed` on `local`, with Install.
51. "Add agent" opens a dialog with the `not_installed` agents of `local`, a
    text search over id, name and description, and Install on each row. A row
    with a null `kind` has a disabled Install and says why. A tab of an
    installed agent shows its version and kind, Uninstall, and "Upgrade to
    <version>" where `upgrade_version` is set. Uninstall asks first. Each
    write goes to `local`.
52. A running operation shows its phase and its bytes, and disables the
    controls of that agent. A failed one shows its `error`. The header line of
    each host (015 rule 30a) shows the version on that host.
    `acp_agent_updated` patches the agent of its host, and reads the flags and
    the models again when `operation` is null.

### Hosts

53. `PUT /v1/acp-agents/installed` takes `AgentSetDto`: `{agents: [{id,
    version, entry}]}`. The set has each installed agent of the source that no
    custom entry of the source replaces. `entry` is the JSON of the record.
    Reason: the index of the host can have another version.
54. The host checks the whole set before it saves anything. It answers `400`,
    names the agent and changes nothing in each of these cases:
    - An `id` or a `version` does not match rule 3.
    - Two agents have the same `id`. Two agents can have the same `version`.
    - `entry.id` is not `id`, or `entry.version` is not `version`.
    - Rule 4 refuses the entry.

    Else it saves the set (rule 28), answers `202` with `AgentSetStatusDto`,
    and works in the background. Reason: a long download must not hold the
    later pushes.
55. The host makes its registry agents equal to the set:
    - It installs a missing agent, with the kind for its own platform.
    - It moves an agent at another version to the version of the set, by
      rules 32 and 33.
    - It removes a registry agent that is not in the set. The removal waits
      until the last live session of the agent ends.
    - It leaves an id that its own custom entry holds.
56. `GET /v1/acp-agents/installed` answers `AgentSetStatusDto`: `{agents:
    [{id, version, state, error}]}`, with one row for each agent of the set
    and for each removal that waits. `state` is:

    | State | Meaning |
    | --- | --- |
    | `installed` | the version of the set is installed |
    | `custom` | a custom entry of the host holds the id |
    | `pending` | the work runs or waits to run |
    | `removing` | the removal waits for a live session |
    | `blocked` | the agent has no kind here, or its runner is missing; `error` says which |
    | `failed` | a download, a check, a runner or an upgrade probe failed; `error` has the cause |

    A daemon with no saved set answers an empty list.
57. The host looks for the missing runner of a `blocked` agent at each
    `host_check`, and installs the agent when the runner is there. The same
    set in a new `PUT` tries each `failed` agent again. A host start continues
    the work of its saved set.
57a. The set that the host saved last is the only one that counts. The host
    saves the sets one at a time, in the order in which it takes the requests.
    When it saves a set that differs from the one before it:
    - A running operation continues where the new set has the same id and
      version. Else the host stops it, as a failed install or upgrade (rules 9
      and 32), but with no `error`. The host then starts the work of the new
      set for that agent.
    - The write of a record checks the saved set under the lock of the save. A
      result for a version that the set does not have writes no record, and
      its version directory goes.
    - A removal that waits ends where the new set has the agent. Rule 55 then
      compares the versions. An agent that the new set does not have gets a
      removal, or no row where it has no record.

    From the `202` on, each answer of rule 56 is about the new set. An agent
    whose version is not yet installed is `pending` at the new version, also
    while the host stops the old operation.
58. The source pushes the set after the AI gateways and before the AI
    permission settings (037 rule 23), and after each change of its records.
    The digest item `acp_agents` (041 rule 33) covers the ids and versions of
    the last accepted set. A host with no saved set has no such item, so the
    source pushes. The empty set is a set.
59. The source reads the status with each digest read, and at each
    `host_check` while an agent is `pending`. Its `HostDto.sync` shows it:
    - `pending` keeps the host `pending`.
    - `failed` makes the host `failed`, with a problem of kind `failure` and
      the item `agent <id>`. The set is pushed again as 037 rule 25 states.
    - `blocked` is a problem of kind `warning` with the item `agent <id>` and
      the `error` as its message. The host stays `in_sync`. Reason: a retry
      does not help.
    - `removing`, `installed` and `custom` change nothing.
    A host that answers `404` to the `PUT` is a failed push whose reason says
    to update the host. The other pushes continue.
60. A host is managed while a source read its digest or pushed a set in the
    last 5 minutes (`Timeouts::agent_managed`). Reason: the source reads the
    digest each 60 seconds, so this is five missed reads. A daemon that starts
    with a saved set is managed for its first 5 minutes. A managed host
    refuses rules 34 to 36, and the message says to use the source. A host
    that lost its source accepts them.
60a. A host that is not managed owns its agents. When it starts an operation
    or an uninstall of rules 34 to 36, it first deletes its saved set, and
    stops the work of that set as rule 57a states. A refused request, and an
    install that does nothing, keep the set. Without a saved set, the host
    does no work of a set, also after a restart, so nothing undoes the command
    of the user. The digest then has no item `acp_agents`. When the source
    connects again, its first digest read finds no item, and the source pushes
    its set, also where the set did not change. The versions of the source
    then win.

### Host setup and host update

61. Host setup and host update install no ACP agent package. They keep the
    install of Node.js and uv, the provider CLIs, the sign-in copy and the
    sign-in checks. The sync installs the agents after setup connects the host.
62. `tools.agents` selects the agents that the host is prepared for. The step
    `tool:<agent>` has the title `Prepare <name>`. It installs what is
    missing: Node.js for the kind `npx`, uv for the kind `uvx`, and the
    provider CLI with the Node.js that it needs. The kind is the one of rule 6
    for the platform of the host. A step with nothing to install is complete.
63. `InspectionDto.agents` lists the installed agents of the source, then its
    custom entries. `on_this_machine` keeps its meaning. An agent is
    `already_present` when nothing of rule 62 is missing. It is
    `ariadne_installs` when setup can install what is missing. It is `manual`
    when setup cannot, when the entry has no kind for the host, or when it is
    a custom entry.
64. An update upgrades the selected runtimes and provider CLIs as before. It
    upgrades and removes no ACP agent package that an earlier setup installed.

## Rules this spec replaces

The task that builds the replacement changes the other spec in the same
commit. Until then, the old text describes the code.

| Rule | Change | Replaced by | Task |
| --- | --- | --- | --- |
| 007 rule 1 | The registry on `PATH`, the names of an agent and the three proofs go. The custom entries, `source` and the icon stay. | 1 to 5, 21, 38 | daemon and CLI |
| 007 rule 2 | "A configured entry replaces that agent" stays. An id outside rule 3 is skipped, not listed as rejected. | 2, 3 | daemon and CLI |
| 007 rule 3 | "The very file the `PATH` search found" and each `PATH` search of a refresh go. | 23, 42 | daemon and CLI |
| 007 rule 4 | The two exceptions for a package name, proven and unproven, go. | 1 | daemon and CLI |
| 007 rule 7 | The registry agents of the flags are the installed agents and the custom entries. | 44 | daemon and CLI |
| 007 rule 8 | "The registry command" of a registry agent is the program of its record. | 23, 24 | daemon and CLI |
| 011 rules 12 and 14 | The agents on `PATH` go. | 1, 38 | daemon and CLI |
| 012 rule 17 | As 007 rule 7. | 44 | daemon and CLI |
| 012 rule 19 | `doctor` adds the pinned agents that are not installed. | 49 | daemon and CLI |
| 012 rule 20 | The `PATH` search of a refresh goes. The list gets the new agents and fields. The HTTPS rule and the refusal of shells stay. | 4, 38 to 42 | daemon and CLI |
| 014 rule 19 | The failure with no ready agent names the install. | 49 | daemon and CLI |
| 014 rule 25 | `agent` gets three commands, and `ls` gets columns and `--available`. | 46, 47 | daemon and CLI |
| 014 rule 45 | The three commands join the local-only list. | 48 | daemon and CLI |
| 015 rules 30 and 68 | A tab for every agent of `GET /v1/acp-agents` goes, and so does "picks up one installed since the daemon started". | 50, 51 | Desktop |
| 015 rule 30a | The header line gets the version and the operation. | 52 | Desktop |
| 015 rules 52a and 52b | The agent selection prepares the host, and installs no agent. | 61 to 63 | hosts |
| 016, "Worker program installation" | "For selected agent packages" goes. No numbered rule of 016 changes. | 61 | hosts |
| 037 rule 23 | The order of the pushes gets the set. | 58 | hosts |
| 037 rule 47 | The presence, the reuse, the upgrade and the failure text of an ACP agent package go, and so does the registry command. The runtimes and the provider CLIs stay. | 21, 61 to 64 | hosts |
| 037 rule 53 | The npm and uv distributions of the registry go. The provider CLIs still use the `.local` prefix. | 61, 62 | hosts |
| 037 rule 55 | "Install their provider CLIs" stays, as part of the prepare step. | 62 | hosts |
| 037 rule 65 | A custom entry keeps its rule. The report of a registry agent is separate from `skipped_agents`. | 55, 56, 59 | hosts |
| 037 rule 72 | "npm reinstalls selected registry packages" and the upgrade of uv tools go. | 64 | hosts |
| 037 rule 82 | The groups stay. For an agent, they are about its preparation. | 63 | hosts |
| 037 rule 83 | The list of the shipped registry, the package checks and "binary distributions are `manual`" go. | 63 | hosts |
| 037 rules 86 and 87 | The agent item and its step are the prepare step. | 62 | hosts |
| 037 rule 127 | "The local registry or a host lists the id" excludes `not_installed`. | 44 | daemon and CLI |
| 037 rule 143 | A `blocked` agent is a second source of a `warning`. | 59 | hosts |
| 041 rule 33 | The digest gets the item `acp_agents`. | 58 | hosts |

037 rules 64 and 66 stay: the set is not a portable setting. Reason:
`PortableConfigDto` refuses an unknown field, so a new field would stop every
setting of an older host.

An agent that ran from `PATH` before this change stops until the user installs
it. Rules 25, 49 and 50 name it. The daemon and CLI task lands as a breaking
change.

## Acceptance criteria

In `crates/ariadne-daemon/tests/it/agent_install.rs`:

- Rule 1: `a_registry_program_on_the_path_is_not_an_agent` (unbuilt).
- Rule 2: `a_custom_entry_replaces_the_installed_agent_and_is_never_installed` (unbuilt).
- Rule 3: `an_entry_with_an_unsafe_id_or_version_is_skipped` (unbuilt).
- Rule 4: `an_entry_that_names_a_shell_cannot_be_installed` (unbuilt).
- Rule 5: `an_agent_that_left_the_index_still_starts` (unbuilt).
- Rules 6 and 7: `the_kind_is_binary_then_npx_then_uvx` (unbuilt) and
  `an_entry_with_no_kind_fails_and_names_the_platform` (unbuilt).
- Rule 8: `each_system_has_its_platform_key_and_musl_uses_only_musl` (unbuilt).
- Rule 9: `a_failed_install_leaves_no_directory` (unbuilt) and
  `a_uvx_agent_starts_after_the_rename_of_its_directory` (unbuilt).
- Rule 10: `a_start_removes_temporary_and_unrecorded_directories` (unbuilt).
- Rule 11: `an_archive_or_a_redirect_over_plain_http_is_refused` (unbuilt) and
  `ten_redirects_install_and_the_eleventh_fails` (unbuilt).
- Rules 12 and 17: `an_archive_over_a_size_limit_fails` (unbuilt).
- Rule 13: `a_download_with_no_byte_for_the_limit_stops` (unbuilt).
- Rule 14: `a_checksum_is_compared_without_case_and_a_wrong_one_fails` (unbuilt)
  and `a_target_without_a_checksum_installs` (unbuilt).
- Rule 15: `each_archive_format_and_a_raw_binary_install` (unbuilt).
- Rule 16: `an_unsafe_archive_writes_nothing_outside` (unbuilt).
- Rule 18: `the_program_of_a_target_is_checked_and_executable` (unbuilt).
- Rule 19: `a_package_installs_at_its_exact_version_in_the_version_directory` (unbuilt)
  and `a_package_without_an_exact_version_fails` (unbuilt).
- Rule 20: `a_missing_runner_names_node_and_npm_or_uv` (unbuilt).
- Rule 21: `the_program_of_a_package_comes_from_the_package` (unbuilt).
- Rule 22: `a_package_runner_past_its_limit_ends_with_its_group` (unbuilt)
  and `a_failed_runner_gives_its_last_error_line` (unbuilt).
- Rules 23 and 24: `a_launch_uses_the_record_with_no_network_and_no_runner` (unbuilt)
  and `the_environment_of_the_entry_reaches_the_agent` (unbuilt).
- Rule 25: `a_launch_of_an_agent_that_is_not_installed_names_the_command` (unbuilt)
  and `an_installed_agent_with_missing_files_is_rejected_and_installs_again` (unbuilt).
- Rule 27: `a_launch_records_the_agent_version_of_its_session` (unbuilt).
- Rules 29 and 42: `a_start_a_refresh_and_a_launch_install_nothing` (unbuilt)
  and `a_refresh_marks_an_agent_with_a_newer_version` (unbuilt).
- Rule 30: `one_agent_has_one_operation_and_two_agents_run_together` (unbuilt).
- Rule 31: `a_first_install_stays_when_its_probe_is_rejected` (unbuilt).
- Rule 32: `an_upgrade_replaces_the_record_after_its_probe_passes` (unbuilt),
  `a_failed_upgrade_probe_keeps_the_old_version` (unbuilt) and
  `a_rejected_agent_upgrades_when_the_new_version_speaks_acp` (unbuilt).
- Rule 33: `a_running_session_keeps_its_process_and_its_directory` (unbuilt).
- Rules 34 to 36: `install_upgrade_and_uninstall_answer_the_agent` (unbuilt) and
  `an_uninstall_keeps_the_flags_the_pins_and_the_model_settings` (unbuilt).
- Rule 37: `each_refusal_has_its_status_and_code` (unbuilt).
- Rules 38 to 40: `the_list_holds_installed_custom_and_available_agents` (unbuilt).
- Rule 41: `an_operation_reports_its_phase_its_bytes_and_its_error` (unbuilt).
- Rule 43: `each_change_publishes_the_agent_and_progress_is_limited` (unbuilt).
- Rule 44: `an_available_agent_has_no_flags_no_models_and_no_pin` (unbuilt).
- Rule 45: `openapi_carries_the_install_routes_fields_and_event` (unbuilt).

In `crates/ariadne-store/tests/store.rs`:

- Rules 26 to 28: `agent_install_records_survive_reopening` (unbuilt).

In `crates/ariadne-cli/tests/agent_install.rs`:

- Rule 46: `install_and_upgrade_follow_the_operation_to_its_end` (unbuilt),
  `a_failed_operation_prints_its_cause_and_fails` (unbuilt) and
  `uninstall_calls_the_route_and_prints_the_id` (unbuilt).
- Rule 47: `ls_shows_versions_and_available_lists_the_rest` (unbuilt).
- Rule 48: `the_install_commands_refuse_a_host` (unbuilt).
- Rule 49: `doctor_names_each_pinned_agent_that_is_not_installed` (unbuilt).

In `ui/src/features/agents/agent-install.test.tsx`:

- Rule 50: `gives no tab to an available agent and names a pinned one` (unbuilt).
- Rule 51: `installs from the add agent dialog on local` (unbuilt),
  `upgrades to the version of the index` (unbuilt) and
  `asks before an uninstall` (unbuilt).
- Rule 52: `shows the progress and the error of an operation` (unbuilt),
  `shows the version on each host` (unbuilt) and
  `patches the agent of the host from the event` (unbuilt).

In `crates/ariadne-daemon/tests/it/agent_set_sync.rs`:

- Rule 53: `the_source_sends_its_set_without_replaced_agents` (unbuilt).
- Rule 54: `a_bad_set_changes_nothing_and_a_good_one_answers_at_once` (unbuilt),
  `two_agents_of_a_set_can_share_a_version` (unbuilt) and
  `a_set_whose_entry_names_another_id_or_version_is_refused` (unbuilt).
- Rule 55: `a_host_installs_the_versions_of_the_set_for_its_platform` (unbuilt),
  `a_host_removes_an_agent_outside_the_set_after_its_session` (unbuilt) and
  `a_custom_entry_of_the_host_stays` (unbuilt).
- Rules 56 and 57: `the_status_names_each_state` (unbuilt),
  `a_blocked_agent_installs_when_its_runner_appears` (unbuilt) and
  `a_restarted_host_continues_its_set` (unbuilt).
- Rule 57a: `a_new_set_replaces_an_install_that_runs` (unbuilt),
  `a_late_result_of_an_old_set_writes_no_record` (unbuilt) and
  `a_new_set_ends_a_removal_that_waits` (unbuilt).
- Rule 58: `each_change_and_a_drifted_digest_push_the_set` (unbuilt).
- Rule 59: `a_blocked_agent_warns_and_a_failed_one_fails_the_host` (unbuilt) and
  `an_older_host_is_told_to_update_and_takes_its_other_settings` (unbuilt).
- Rule 60: `a_managed_host_refuses_and_a_host_without_a_source_accepts` (unbuilt).
- Rule 60a: `a_local_change_survives_a_restart_until_the_source_connects` (unbuilt) and
  `an_unchanged_source_restores_its_set_after_a_local_change` (unbuilt).

In `crates/ariadne-daemon/tests/it/hosts.rs`:

- Rules 61 and 62: `setup_prepares_an_agent_and_installs_no_agent_package` (unbuilt).
- Rule 63: `inspection_lists_the_installed_agents_of_the_source` (unbuilt).
- Rule 64: `an_update_leaves_the_agent_packages_of_an_earlier_setup` (unbuilt).

## Known gap

No rule of this spec is built, and no test that it cites exists. Three tasks
remain:

- Install, upgrade and remove agents in the daemon and the CLI: rules 1 to 49,
  without the refusal `agent_managed` and the table `synced_agent_set`.
- Replicate the installed agents to each host: rules 53 to 64, that refusal
  and that table.
- Install, upgrade and remove agents on the Desktop Agents page: rules 50 to
  52.

Each task removes the mark of the tests that it writes. The last one to land
sets `status: current` and removes this account.

## Sources

`crates/ariadne-daemon/src/acp_discovery.rs` and `acp_index.rs` (the registry
and the index today), `crates/ariadne-daemon/src/portable.rs`,
`crates/ariadne-daemon/src/sync_digest.rs` and
`crates/ariadne-daemon/src/hosts/` (the sync and the setup),
`crates/ariadne-api/src/agents.rs` (`AcpAgentDto`),
`crates/ariadne-daemon/acp-registry/` (the shipped index). Rules 6, 8, 9 and 12
to 18 come from the `agent-catalog` spec of
[lott](https://github.com/manuel-alvarez-alvarez/lott),
`openspec/specs/agent-catalog/spec.md`.
