# Configuration

`~/.ariadne/config.toml` (all optional):

```toml
socket_path = "/Users/me/.ariadne/ariadne.sock"   # (default: <home>/ariadne.sock)
db_path = "/Users/me/.ariadne/ariadne.db"         # (default: <home>/ariadne.db)
telemetry_db_path = "/Users/me/.ariadne/telemetry.db"
                                   # (default: <home>/telemetry.db); see Telemetry
telemetry_samples_days = 7        # days a raw metric sample is kept before
                                   # retention deletes it (default shown)
telemetry_logs_days = 14          # days a log record is kept before retention
                                   # deletes it (default shown)
telemetry_rollups_days = 365      # days an hourly metric rollup is kept before
                                   # retention deletes it (default shown)
worktree_root = "/Users/me/.ariadne/worktrees"    # (default: <home>/worktrees)
run_dir = "/Users/me/.ariadne/run"                # (default: <home>/run)
skills_dir = "/Users/me/.ariadne/skills"          # (default: <home>/skills)
tcp_listen = "127.0.0.1:7676"     # enables the TCP listener (for web/desktop UIs)
                                   # (default: unix socket only, no TCP listener)
tcp_allowed_origins = ["https://console.example"]
                                   # extra browser origins allowed on the TCP listener
log_filter = "info,ariadne_daemon=debug"
                                   # the tracing filter the daemon logs at
                                   # (default: "info"); RUST_LOG overrides it
cli_bin = "/usr/local/bin/ariadne" # runs the Ariadne MCP server for ACP sessions
                                   # (default: sibling of ariadned, else
                                   # `ariadne` on the daemon's own PATH)
delete_merged_worktrees = true     # remove task worktrees after merge, and every
                                   # task's worktree once its goal is cancelled or
                                   # completed (default); false keeps them all for
                                   # inspecting the work
delete_merged_branches = true      # only applies to a merged task's branch, when
                                   # worktrees are deleted too: a kept task worktree
                                   # pins its branch, and cancelling or completing a
                                   # goal never deletes a branch
                                   # another worktree on the branch goes too when it
                                   # is under ~/.ariadne/worktrees and has nothing to
                                   # lose; any other keeps the branch
# session_place = "tmux"           # force none, tmux, or herdr; omit for automatic selection
                                   # automatic order: herdr, tmux, then a direct child
                                   # a missing forced place fails launch
prevent_sleep = true               # hold a system sleep inhibition while any agent
                                   # session is live, so the box does not idle-sleep
                                   # out from under a working agent (default)
acp_registry_url = "https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json"
                                   # download the index only on an explicit refresh
auto_switch = true                 # automatically switch to a different agent
                                   # or model when the current one is exhausted
                                   # (default); false keeps waiting for input
exhausted_patterns = [             # case-insensitive text that marks a model
  "quota exceeded",                # exhausted; replaces the shipped list of
  "rate limited",                  # eight if set. Each one is matched as
]                                  # plain text, never a regex, against the
                                   # error message (default: "hit your usage
                                   # limit", "usage limit reached", "usage
                                   # limit", "session limit", "weekly limit",
                                   # "rate limit", "quota", "try again at")
ai_failure_diagnosis = true        # ask the AI permission model, on its
                                    # AI gateway, for an advisory opinion on a
                                    # failed session's error (default false).
                                    # Never changes auto_switch or
                                    # exhausted_patterns; see Failure diagnosis.
host_agent_limit = 8               # the most agents at work on one host; 0 is no
                                   # limit (default: half the logical cores of
                                   # each host, at least 2); see Host limits
gh_bin = "/opt/homebrew/bin/gh"    # the `gh` the GitHub integration runs
                                   # (default: gh on this daemon's PATH)
ssh_bin = "/usr/bin/ssh"           # the `ssh` each ssh:// host's forward runs
                                   # (default: ssh on this daemon's PATH)
webhook_listen = "127.0.0.1:7677"  # the signed webhook listener's address
                                   # (default: 127.0.0.1:0, a random free port)
webhook_public_url = "https://hooks.example.com"
                                   # the public URL forwarded to the webhook
                                   # listener; set, the daemon opens no tunnel
tunnel_host = "https://smee.io"    # the smee.io server the webhook tunnel
                                   # listens on when webhook_public_url is
                                   # unset (default shown)
tunnel_channel = "Tl13s4JZbHs6Ww60eXq7Ab"
                                   # the channel the tunnel listens on
                                   # (default: the one already stored, else a
                                   # random one kept on first use)

[[acp_agents]]                     # an agent of your own, or one of the
id = "my-agent"                    # registry with your command (default: [])
command = ["my-agent", "acp"]      # program followed by its arguments
icon = "https://cdn.agentclientprotocol.com/registry/v1/latest/antigravity-acp.svg"
                                   # optional icon URL (default: the registry
                                   # index's icon for this id, if any)

[host_limits]                      # the warn and hold levels of each host
                                   # metric (defaults shown); see below
memory_percent = { warn = 85, hold = 95 }
cpu_percent = { warn = 80, hold = 90 }
disk_free_gb = { warn = 20, hold = 5 }
swap_used_gb = { warn = 1 }
load_per_core = {}

```

### Host limits

Each daemon samples its own machine at each host check, every 5 seconds.
The sample has these metrics:

- `memory_percent`: the memory in use, from the available memory.
- `load_per_core`: the 1-minute load average, divided by the logical cores.
- `disk_free_gb`: the free space of the volume that holds the Ariadne home.
- `swap_used_gb`: the swap in use.
- `cpu_percent`: the CPU use of all cores, since the last sample.

`[host_limits]` gives each metric a `warn` level and a `hold` level. A metric
reaches a level at or over it. `swap_used_gb` reaches a level over it, and
`disk_free_gb` reaches a level under it. A
metric that you leave out keeps its defaults. A level that you leave out of a
metric's table is not checked. Thus `swap_used_gb = { warn = 1 }` has no hold
level, and `load_per_core = {}` has no level at all. The load has no level
by default: on macOS it also counts threads that wait on the disk, so it can
be high while the CPU is idle. A negative level stops the
daemon at startup and names the key.

A CPU hold starts when the mean CPU use of the last 30 seconds reaches its
hold level. So one high sample holds nothing, and a new daemon holds on the CPU
only after 30 seconds of samples. The other holds start on one sample.

While a metric is held, the host is held:

- The host starts no new task and no next column of a task. It starts no
  review or babysit session either.
- The agents that already run on it continue their work.
- A task that waits shows why, for example "Waiting: host malvarez is over
  capacity (memory 92 %)".

A metric leaves `hold` only after it stays below its hold level for 60
seconds. The waiting work then starts by itself, one agent at a time.

After each start of an agent, a host waits 30 seconds and takes a new load
sample before it starts the next one. So the load of the first agents can
hold the later starts. This applies to every start, not only to those after
a hold. A task that waits for this says "Waiting: host malvarez starts one
agent at a time".

`host_agent_limit` sets the most agents at work on one host. An agent that is
idle does not count, and neither do orchestrators. The default is half of the
logical cores of each host, and at least 2, because one build can use every
core. Set it to `0` for no limit. A task that waits for a place says
"Waiting: host malvarez is at its agent limit (8)". It starts when an agent
stops work. An agent that already runs is never stopped or paused.

A turn that you give an idle agent does not wait, so it can bring a host
above the limit.

Waiting work starts in one order: first the next column of a task under way,
then new tasks. In each group, the oldest starts first. The rules are in
[`scheduler-attention-and-watchdogs`](../openspec/specs/scheduler-attention-and-watchdogs/spec.md).

The local daemon pushes its limits to each host with the other settings
below. So one set of limits applies to every machine, and each machine holds
the work that it starts. See [Sending tasks to other hosts](hosts.md).

Omit `session_place` to select herdr, then tmux, then a direct child.
Herdr is found when `herdr` is on the daemon's `PATH` and its server answers on its socket.
The daemon looks for that socket in `HERDR_SOCKET_PATH`, then in the session named by `HERDR_SESSION`,
then at `~/.config/herdr/herdr.sock`.
A herdr server that does not answer counts as not found.
Set `session_place = "none"` to use direct children.
Set it to `"tmux"` or `"herdr"` to require that multiplexer.
A missing forced multiplexer fails the launch with a clear reason.
`ariadne doctor` reports the selected place and its reason.

With herdr or tmux, agents continue while the daemon stops or restarts.
Herdr shows each agent as a workspace with one pane. To stop an agent, kill its session. Closing the pane by hand does not stop the agent.
The new daemon reconnects and stores output collected during the stop.
Reconnect keeps each running session's place, even when this setting changes.
Resume starts a new process and selects its place again.
The installer does not install tmux or herdr.
See [`acp-runtime`](../openspec/specs/acp-runtime/spec.md) for the lifecycle rules.

Hosts live in the settings daemon database. Add them on the app's Hosts screen or through `POST /v1/hosts`.
Each named host has an endpoint, an optional SSH remote address, and optional colour and icon overrides.
Use `PATCH /v1/hosts/{name}` to change these values, or `DELETE /v1/hosts/{name}` to remove the connection.
Set `color` or `icon` to null to clear that override. The `local` host accepts both overrides.
Use a lowercase Lucide name such as `cloud` or `hard-drive` for `icon`. Names can be up to 64 characters.
The daemon keeps hosts after restart and starts their connections automatically.
Old `[hosts]` tables cause a configuration error. Remove them and add each host again.
See [`hosts`](../openspec/specs/hosts/spec.md) for accepted addresses and API errors.

To provision a new worker, use [SSH worker setup](cli.md#install-an-ssh-worker) from the CLI or Desktop Settings.
The settings daemon stores setup progress in `worker-setup.json` under its home.
The register step saves the connection in its database. Setup records never restore deleted connections.

For each `ssh://` host the daemon keeps a local port forward open. At
startup it picks a free loopback port and runs:

```sh
ssh -N -L 127.0.0.1:<port>:<remote> -o ServerAliveInterval=15 \
    -o ServerAliveCountMax=3 -o ExitOnForwardFailure=yes -o BatchMode=yes \
    [-p <port>] [user@]host
```

- `ssh` is `ssh_bin`. The forward is your own `ssh`, so your SSH keys, your
  agent and your `~/.ssh/config` apply. `BatchMode=yes` means it never asks
  for a password: set up key or agent login to the host first.
- `remote` defaults to the far daemon's own socket,
  `<far $HOME>/.ariadne/ariadne.sock`. The daemon asks the far machine for
  `$HOME` through `ssh` before each forward. Set `remote` for a far daemon with
  a custom `ARIADNE_HOME` or `socket_path`. A socket path forwards to a unix socket; a `host:port`
  forwards to TCP on the far machine.
- The host is `connecting` while `ssh` starts. The daemon then asks the far
  daemon for `/v1/health` through the port. On the first good answer the
  host is `ready`, and its `endpoint` is `http://127.0.0.1:<port>`. When no
  good answer comes in 15 seconds, the daemon stops `ssh`, and the host is
  `down` with the error `the far daemon does not answer through the
  forward`, and the last line `ssh` wrote to stderr, if any.
- When `ssh` exits, the host is `down` and its `error` is the last line
  `ssh` wrote to stderr. The daemon starts `ssh` again after 1 second, and
  doubles the wait after each exit, up to 60 seconds.

The daemon checks the status of each host again and again, so
`GET /v1/hosts` stays true:

- A `ready` host is asked for `/v1/health` every 5 seconds. When it gives no
  good answer for 15 seconds, it is `down`, and its `error` says why. An
  `ssh://` host then loses its forward, and the daemon starts a new one with
  the wait above.
- A host of this version or later sends a link stream with its own load and
  a frame at least every 5 seconds. While that stream is open, the daemon
  does not ask the host for `/v1/health`. When the stream sends no frame for
  15 seconds, the host is `down` with the error `the event stream is
  silent`. When the stream closes, the health checks start again.
- An `http://` host or a socket path host is `connecting` at startup. It is
  `ready` on its first good answer. When no good answer comes in 15
  seconds, it is `down` with the reason. A socket path host is checked
  through its socket.
- The daemon goes on to check such a host while it is `down`, every 5
  seconds. The host is `ready` again when it answers.
- Each change of a host's `status`, `endpoint` or `error` publishes one
  `host_updated` event. Stopping the daemon ends every check and every `ssh`
  it started.

An SSH host reports `down` after every process in its forward's process group has ended and been reaped.
Each cleanup attempt can take up to five seconds.
Unreaped processes within this deadline do not produce a cleanup error.
If cleanup fails, the host stays `connecting` with a cleanup error while the daemon retries.
The daemon retains the old group and blocks replacement until cleanup completes.
When SSH exits, the host error shows its last stderr line, without shell job notices.

To try one host again at once, send `POST /v1/hosts/<name>/reconnect`.
The daemon does not wait for the next check or the next start of `ssh`:

- A `down` or `connecting` `ssh://` host starts a new forward now, and the
  wait after it goes back to 1 second.
- A `ready` `ssh://` host is checked now. A good answer changes nothing and
  keeps every open stream. A failed check makes it `down`, and a new forward
  starts now.
- An `http://` host or a socket path host is checked now, and its status
  follows the answer.

The route answers the host as it stands after that. The name `local` is a
`400`, and an unknown name is a `404`.

One forward carries everything both ways: requests, event streams and
answers. A client on this machine uses the `endpoint` as if the far daemon
were local.

## Options of a repository

Each repository has two options:

| Option | Values | Default | What it says |
| --- | --- | --- | --- |
| `landing` | `merge`, `pr` | `merge` | How the work of a task lands: a merge, or a pull request. |
| `specification` | `openspec` | `openspec` | The tool that holds the specification of the repository. |

Set them when you register the repository, or change them later:

```sh
ariadne repo add ~/projects/api --landing pr --specification openspec
ariadne repo update <repo-id> --landing merge
```

The repository dialog of the desktop app has the selects **Landing** (**Merge**
or **Request**) and **Specification**. The daemon refuses each other value, and
the refusal names the permitted values.

The daemon adds the skill of the specification tool to each agent that needs it.
It adds the skill `openspec` to each agent of the repository that has one of
the skills `spec-writing`, `spec-review`, `validation` or `orchestration`. No
workflow names it. You can edit the skill as each other skill.

The agent runs one pinned version of OpenSpec through `npx`, which needs Node.js.
Ariadne installs no OpenSpec, and turns its telemetry off in these sessions.
Where the rules of your repository name an OpenSpec command, such as a script,
the agent uses that command. Where the repository has no `openspec/` folder, the
agent makes it on the branch of the task.

At the upgrade, a repository whose default workflow is `develop-review-pr` gets
the landing `pr`. Each other repository gets `merge`. Each repository gets
`openspec`. The upgrade removes `develop-review-merge` and `develop-review-pr`:
see [The develop-review-land workflow](workflows.md#the-develop-review-land-workflow).
A repository whose default workflow was one of the two gets `specification`.

The landing is read when a task is created. A change of it reaches no task that
exists.

## What this daemon pushes to each host

Make your changes on the local daemon. It pushes them to every host, and a
host never writes back. A change made on a host directly stays there until
the local daemon pushes the same item again.

When a host becomes `ready`, the daemon pushes all of these through the
host's own API:

- every skill and every workflow, matched by name;
- every learned permission, on the host's checkout of its repository. A row
  whose repository has no checkout there is not pushed, and
  `sync.skipped_permissions` counts it.
- the AI permission settings: on or off, the thresholds, the gateway and the
  model. They go after the AI gateways. A host that is off and cannot reach the
  model refuses them and shows the reason, and the daemon tries again. A host
  that is on takes them, and shows `unavailable`.
- the settings of each repository the host has a checkout of: the default
  workflow, the landing, the specification tool, the base branch, the
  description, the permission mode and whether the forge integration is on.

Skills include their registered document and supporting files under their skill directory.
The transfer preserves nested paths and executable scripts. File changes and removals
reach workers after the next host check. Matching skills take the local contents.
A failed skill waits for its retry; file checks do not restart it.
Skills that exist only on the worker remain there.

A symbolic link that escapes its skill directory fails that skill transfer.
The error names its path. The worker keeps its previous skill, and other transfers continue.
Explicit Markdown links to external local files produce warnings without blocking transfer.
Web links produce no warning. External files and dependencies are never copied.
A host that cannot install an agent of `local` gives a warning too.
Warnings appear in `sync.error` while the state remains `in_sync`.
The desktop and `ariadne host ls` show these messages.

An item with the same name on the host is overwritten. An item that only the
host has stays as it is. After that, each local create, change or delete is
pushed as it happens.

The push also carries these settings of `local`, with no restart of the host:

- The model ranks and the disabled models. The host stores an entry for a
  model it does not list. Its model list does not change, and the entry takes
  effect when the model appears. A rank that you clear on `local` is cleared
  on the host. A rank or a disabled model that only the host has stays.
- Each dashboard. A dashboard that you delete on `local` is deleted on the host.
  A dashboard that only the host has stays.
- For each repository the host has, the webhook switch and the poll interval.
- The tunnel switch (`ariadne forge tunnel on|off`). The host then opens or
  closes its own smee.io channel and registers its own hooks. The channel name
  and the hook secrets never leave `local`. `webhook_public_url`,
  `webhook_listen`, `tunnel_host` and `tunnel_channel` stay the settings of
  each host.
- Each AI gateway, with its address, its key and its coding models. A host that
  lacks coding models still takes the other settings. A gateway that you remove on
  `local` is removed on the host. A gateway that only the host has stays. See
  [AI gateways](ai-gateways.md).
- The default decision model, after the AI gateways. A clear on `local` also
  clears the host's default. Hosts that lack the route still sync the other
  settings. See [Choose the default decision model](ai-gateways.md#choose-the-default-decision-model).
- `ai_failure_diagnosis`, as part of the portable configuration below.
- The agents that are installed on `local`, with their versions. Each host
  installs the same versions for its own system, and removes a registry agent
  that `local` does not have. See
  [The agents of a host](hosts.md#the-agents-of-a-host).

A host that refuses one of these pushes is `failed`, with the reason in
`error`. The daemon tries the push again as for any other failed push.

A host of an earlier release does not list `task-tree-v1` in the capabilities of
`GET /v1/remote-tasks/protocol`. The daemon pushes no workflow to it, and no
default workflow, landing or specification tool of a repository. It pushes each
other item. The host is `failed`, with one problem that says to update Ariadne
on that host. The Hosts screen and `ariadne host ls` show this problem. After
the update, the host gets the workflows and the options.

A repository matches by its forge: the same `owner/repo` on the same forge.
The host keeps its own checkout path.

When a host has no checkout of a local repository with a forge remote, the
host clones it and registers it. You do not do a manual step:

- The clone goes to `~/workspace/<repository>` in the home of the host user.
  `~/workspace` must be a real directory, not a symbolic link.
- The host prepares each clone in its own `run/clones` directory under the
  Ariadne home, then moves it into `~/workspace`. If the two are on different
  file systems, the host copies the clone into `~/workspace/.ariadne+clones`
  first. Ariadne keeps the empty directories it prepares clones in, and
  reuses them.
- For a forge host other than `github.com`, sign in `gh` to that host on the
  host first. Until then the host clones nothing, and the error says so.
- The host clones from the Git remote with its own Git. The clone gets the
  history of the remote. It gets no local edit, untracked file or worktree.
- If that directory already holds a checkout of the same forge repository,
  the host registers it and clones nothing. Its `origin` remote, or its only
  remote, must name that repository.
- For an SSH remote, the host trusts the keys that this machine trusts for the
  Git host. Only the new checkout trusts them, through its `core.sshCommand`.
  The clone refuses a host key that nothing trusts, and the host's
  `~/.ssh/known_hosts` does not change.
- The host clones from the first URL of the forge remote, the one Git
  fetches from. The clone URL must name the forge repository. A Git `insteadOf` rewrite on
  the host, for example to a mirror, keeps the forge of the checkout.
- If that directory holds other content, the push fails and the directory
  does not change. Move or remove the directory, or add the repository to a
  different destination with `ariadne host setup`.
- A failed clone makes the host `failed`. The error names the repository and
  the reason. The daemon tries the clone again, and the other pushes continue.
- After the registration, the repository gets its settings and its learned
  permissions.

The repository stays under `sync.missing_repositories` until its registration
is complete. A local repository with no forge remote stays there, and the host
stays `in_sync`. The sync never deletes a checkout or a registration on a host.
The rules are in "Clone of a missing repository" and the requirements
after it in [`hosts`](../openspec/specs/hosts/spec.md).

`GET /v1/hosts` shows the push on each host's `sync`:

- `in_sync`: the host holds every local change.
- `pending`: a change waits for the host, or a push is under way.
- `pending_restart`: configuration is saved and waits for an idle worker restart.
- `failed`: a push failed, and `error` says why. Your later changes still
  reach the host. The daemon tries each failed push again after 1 second,
  and doubles the wait after each failure, up to 60 seconds, while the host
  stays `ready`. A host refuses a push it would refuse from you: for example,
  it keeps a skill that one of its own workflows still names.

A host that has `GET /v1/sync/digest` gets only the items that differ from
the source, and a setting that someone changes on the host by hand gets the
source value again within 60 seconds. A host that has no digest gets every
item when it becomes `ready`. The rules are in
[`daemon-link`](../openspec/specs/daemon-link/spec.md).

The daemon also sends portable configuration from its `config.toml` and explicit agent flags.
This includes `[host_limits]`, `host_agent_limit` and `ai_failure_diagnosis`.
A host of an older version refuses a `host_agent_limit` that you set, and its sync shows `failed`. Update that host, or remove the key.
Host checks detect later changes automatically.
Cleanup policies, model switching, logging, and telemetry retention update on the worker immediately.
An existing retention job uses the new cutoff on its next pass.
The worker's `RUST_LOG` environment variable still takes precedence.

The installed agents of the registry are not part of this configuration. They go to each host as
[a set of their own](hosts.md#the-agents-of-a-host).

Custom agents match by identifier. The worker keeps its existing command for a matching agent.
New commands must use executable names available on the worker PATH.
Explicit source paths require a worker command mapping.
These include absolute paths, `~/`, `./`, `../`, and Windows paths.
Relative slash tokens remain portable, including `anthropic/claude-sonnet` and `@scope/pkg`.
Configure that identifier under the worker's `[[acp_agents]]` table, then restart the worker and retry synchronization.
Unmapped paths and path-bearing agent flags report synchronization failures.
Keep path-bearing flags inside the worker command mapping instead of shared extra flags.
Matching portable flags take the source values. Worker-only agents and flags remain.

Registry changes wait for an automatic restart.
The worker blocks new task admission while existing tasks finish all their columns.
This includes time spent waiting for review or CI.
New review and babysit operations receive a maintenance conflict.
Scheduling resumes after replacement or after a reported replacement failure.
The CLI and desktop show `pending_restart`, successful synchronization, or the failure reason.

The worker saves these settings in `portable-config.json` under its own home.
Its `config.toml` retains worker command mappings and machine-specific settings.
Worker paths, listeners, webhook addresses, hardware choices, and executable locations stay local.
Process replacement supports macOS and Linux, including workers started directly from a shell.
Installed services keep their supervision. Open event streams do not delay the restart.

`local` is always `in_sync`. Each change of `sync` publishes one
`host_updated` event. See [`hosts`](../openspec/specs/hosts/spec.md).

An `[[acp_agents]]` entry adds an ACP agent that the registry does not name,
or replaces one that it does name, command and all, by reusing its id. Ariadne
starts the command of the entry as it is, and never installs, upgrades or
removes its program. The agents of the registry need no entry: [`ariadne agent
install`](install.md#connect-an-agent) puts them under `agents/` in the
Ariadne home. Its optional `icon` sets the icon URL returned on `GET /v1/acp-agents`;
when omitted, an entry whose id appears in the registry index inherits that
entry's icon. See [Installing Ariadne](install.md) for how the daemon discovers and
probes agents, and [Permission modes](permissions.md) to choose, per
repository, how it handles tool requests.

The daemon keeps the synchronized skill documents in `skills_dir`. It also
links each individual skill folder into `~/.claude/skills` for Claude Code
and OpenCode, and `~/.agents/skills` for Codex and OpenCode. Those native
directories are created when absent. An existing file, folder, or unrelated
link with the same skill name is left untouched and reported in the daemon
log; the skill remains available through Ariadne's normal index path.

`POST /v1/acp-agents/refresh` downloads the index from `acp_registry_url`,
then probes every installed and configured agent. It installs nothing. An
installed agent that the index has a newer version of gets an
`upgrade_version`, which `ariadne agent ls` shows. The download has a
30-second timeout. The database keeps the last accepted document, its URL,
and its fetch time in one row. A failed download or refused document logs a
warning and keeps that row. Refresh still probes the agents and returns the
agent list.

On `local`, with a [default decision
model](ai-gateways.md#choose-the-default-decision-model), the refresh then
starts to rank each model that has no rank. It does not wait for the ranking,
which runs in the background:

- It asks about the models of `local` and of each ready host.
- It never asks about a [model of an AI
  gateway](ai-gateways.md#run-claude-code-on-a-model), whose rank is always
  `local`.
- The answer is `fast`, `balanced` or `frontier`. Only you can set `flagship`
  and `local`.
- Three questions run at a time, and each has 60 seconds to answer.
- A model stays unranked when its call fails, its answer is invalid or its
  time runs out. Refresh again to ask about it once more.
- Each rank is stored as soon as its answer arrives.

`GET /v1/models/ranking` says how far the ranking is and which models got no
rank, and the Agents page of the desktop app shows the same beside
**Refresh**. The hosts receive the new ranks. A new rank replaces a host's own rank that
`local` could not read. A refresh on another host and a daemon start rank
nothing.

Startup downloads nothing. It uses the kept index only when its fetch time
is after the snapshot date at midnight UTC. Otherwise, it uses the shipped
snapshot. Changing the URL does not discard the last good copy.

The daemon refuses to start on `python_bin` or `nvidia_smi_bin`. The AI
permission model now runs on an AI gateway, so remove both keys and [choose
the gateway and the model](permissions.md#choose-the-gateway-and-the-model).

`ai_failure_diagnosis` asks the AI permission model, once it is on, to
read a failed session's error and suggest which of five categories it falls
into — quota exhaustion, a temporary failure, an authentication or
configuration problem, a task failure, or insufficient evidence. It is
advisory only: on or off, it never changes whether a session retries,
switches models, or needs you, which stays exactly what `auto_switch` and
`exhausted_patterns` above decide. See [Following what happens](following-events.md)
for where the result shows up.

`gh_bin` is a path taken as it stands, or a bare name
looked up on the daemon's own `PATH` — the `gh`
the daemon itself runs for a repository's forge integration; no agent
ever runs it. `webhook_listen` is the address the signed webhook listener
binds; left unset, the daemon binds a random free loopback port. With no
`webhook_public_url` configured, Ariadne opens a tunnel to that listener on
`tunnel_host`, listening on `tunnel_channel` where one is set. Anyone who
knows a channel can read what passes through it, so set one only to a long
random name. `tunnel_subdomain`, the key of the localtunnel tunnel before it,
is still accepted and no longer read. See [The forge
integration](forge.md) for enabling a repository's integration and what each
of these keys is for.

`tcp_listen` must use a loopback address: `127.0.0.1` or `[::1]`. The daemon
refuses a wildcard or LAN address at startup, and `ariadned --check-config`
reports the same refusal. Use an SSH tunnel to reach the daemon from another
host.

The TCP listener accepts only `Host` values for `localhost`, `127.0.0.1`, or
`[::1]`, with an optional port. It also accepts a request without an `Origin`
header, or one from the packaged Tauri app, the development server, or an
exact serialized origin in `tcp_allowed_origins`: `scheme://host[:port]`,
without a path or trailing slash. Other Host and Origin values receive a `403
forbidden` envelope, including event streams and terminal WebSockets. The unix
socket applies the same `Origin` check and CORS. Its `Host` can be absent,
a loopback address, or a hex-encoded absolute socket path with an optional `:0` suffix. Thus the
desktop app can reach a worker's socket through its SSH forward, and the CLI
reaches it as before.

`ariadned --check-config` reads that file and exits: a key the daemon would
refuse is named where it stands, without starting anything or touching the
daemon that is already running. `ariadned --help` lists every key above but
`ai_failure_diagnosis`, and the environment variables (`ARIADNE_HOME`,
`RUST_LOG`, `ARIADNE_PRICE_FETCH`) with a line each.

`telemetry_samples_days`, `telemetry_logs_days` and `telemetry_rollups_days`
each have to be a positive number of days; a non-positive value is refused
at startup and by `--check-config`, by name, the same way a non-loopback
`tcp_listen` is. See [Telemetry](telemetry.md) for what each retention
window keeps, and for `ariadne daemon logs`'s own `--service` and `--level`
flags.

## Model prices

The daemon knows the token price of each model that claude, codex and
antigravity run. It ships a snapshot of the prices of
[models.dev](https://models.dev). One time each day, it downloads
`https://models.dev/api.json` and keeps the prices in its database. The request
sends nothing about you. With no network, the daemon uses the last prices it
has, and tries again one day later. To stop the download, set
`ARIADNE_PRICE_FETCH=off` in the environment of the daemon.

`GET /v1/prices` gives the table, in USD for each million tokens. See
[`model-prices`](../openspec/specs/model-prices/spec.md).

The API gives the cost of each session, task and goal as `usage.cost_usd`. It is
the cost that the agent reports, or a cost from the tokens and these prices. A
later price does not change a stored cost. See
[`http-api-event-stream-and-usage`](../openspec/specs/http-api-event-stream-and-usage/spec.md).

### Where the cost shows

Ariadne shows the cost in USD beside the tokens, such as `$1.42`:

- in the `tokens` column of `ariadne goal ls`, `task ls` and `session ls`;
- in the usage block of `ariadne goal inspect`, `task inspect` and
  `session inspect`, whose JSON output carries `usage.cost_usd`;
- in the status row of the console;
- on the goal line, the task row, the task card, the goal and task panels and
  the sessions of the desktop app;
- in the cost panels of the [dashboard](metrics.md#the-dashboard).

A cost below one cent reads `<$0.01`, a cost from $1000 reads as `$1.2k`, and a
cost past `$999T` reads `>$999T`.

### An estimate

A cost that starts with `~`, such as `~$1.42`, is an estimate. The CLI and the
console also write `est.` after it: `~$1.42 est.`. A part of it is
for usage from before Ariadne kept costs. The daemon computed that part one
time, after the upgrade, from the stored tokens and the price of the session's
model. `usage.cost_estimated` is true for such a cost.

An empty cost shows nothing, not `$0.00`. No model of that usage has a price,
and no agent reported a cost.

A developer makes the shipped snapshot again with
`cargo run -p ariadne-daemon --example price-snapshot`.

## The database of an earlier release

`db_path` has to be deleted before this version is started for the first time.
This release squashed the earlier migrations into one shipped migration: a
database written by an earlier release records migrations this one no longer
ships and cannot be opened. There is no upgrade from it, and that loss of
history is accepted. From here on, shipped migrations never change, with no
exception, and a schema change ships as a new migration file — see "No
edit of a shipped migration" in
[`install-service-and-release`](../openspec/specs/install-service-and-release/spec.md).

Delete the old database (with its `-wal` and `-shm` files) and the daemon
writes a fresh one on its next start; `ariadned` and `ariadne doctor` both say
so, by name, if it is still there.

## Keys the daemon refuses

The file is read strictly — an unknown key stops the daemon rather than being
ignored — so a `config.toml` naming `running_quiet_flag_secs` or
`running_quiet_resume_secs` has to drop them: the one watchdog that reads how
long a session has reported nothing keeps its own timeline (a nudge at three
minutes, the flag at ten, a relaunch at thirty) and takes neither key.

## Addressing another daemon

`ARIADNE_HOME` moves the whole home directory: daemon and CLI alike resolve
the socket from it (`--home` > `ARIADNE_HOME` > `~/.ariadne`, then that home's
`socket_path` > `<home>/ariadne.sock`), so every command addresses the daemon
of the home it runs in. `--endpoint` overrides that with a socket path
or `http://host:port`, and so does
`ARIADNE_ENDPOINT` — read after the flag and before the home, with the older
`ARIADNE_SOCKET`, which every agent session is still spawned with, honoured
after it.

To select a configured host, use `--host NAME`.
The daemon selected by `--endpoint` supplies the host registry.
Use `--host all` to read across hosts, or `--host local` to address that daemon.
See [Selecting a host](cli.md#selecting-a-host) for the flag reference and command restrictions.

`ARIADNE_COMPLETE_DEBUG`, set to anything, makes `ariadne`'s shell-completion
code print diagnostics to stderr: a round that timed out, a failed daemon
request, or a failure writing the model cache. It says nothing of a
request that succeeded.

## What a session's environment carries

Most of these are never yours to set: the daemon writes them into the
environment of the `ariadne mcp serve` process it launches for each
session, so that session's tool calls scope themselves to the right task
without asking. `ARIADNE_SESSION_ID` names the session. `ARIADNE_SEAT` is
`orchestrator`, `agent`, `explainer`, or — beside a pull request session —
`reviewer` or `keeper`.
An orchestrator's session gets `ARIADNE_GOAL_ID` alone; a task's column
agent gets `ARIADNE_GOAL_ID` and `ARIADNE_TASK_ID` both.
`ARIADNE_PULL_REQUEST_ID` is set instead, on a session reviewing or keeping a
pull request. `ARIADNE_EXPLANATION_ID` names the explanation of an
`explainer` session. `ARIADNE_STEP` is the odd one out: the MCP server reads it as the
task's current column if it is set, but no launcher sets it today.
