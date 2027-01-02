# Sending tasks to other hosts

A host is another machine that runs its own Ariadne daemon. A goal can send
some of its tasks to a host. That host runs the agents of the task with its own
repositories, its own agents and its own models.

Add and set up a host first. See [Using the CLI](cli.md) for `ariadne host`.
The rules are in [`hosts`](../openspec/specs/hosts/spec.md).

Choose an icon when you connect an existing daemon or edit a host on the
desktop Hosts screen. Search the Lucide catalog by name. Select **Use default
icon** to clear your choice. The desktop uses a laptop for `local` and a server
for other hosts when the icon is unset or unavailable. The Hosts table, host
pickers, host selects and error messages show the name beside the icon.

## The Hosts screen

The desktop Hosts screen shows one row for each host:

| Column | What it shows |
| --- | --- |
| Host | The icon and the name, with the kind and the endpoint below. |
| State | A pill for each fact. **Status** is `ready`, `connecting`, `down` or `not reachable`. **Held** shows only while the host takes no new work. **Sync** shows how the settings of this machine arrived, and `local` has none. |
| Load | The CPU, the memory and the disk in use. Point at the meters for the exact values. |
| Daemon | The version and the uptime of the Ariadne daemon on the host. |
| Problem | The whole error of the host, or "-" with none. |

Point at a pill, or move the keyboard focus to it, for more. The Held pill gives
the reason. The Sync pill gives the time of the last sync, the count of warnings
and problems, and the time to the next retry.

A machine whose setup or update is not complete has a row of its own. Its State
gives the state of the setup, and its Problem gives the error of the failed step.

In a narrow window, each row stacks its facts, with a word before each one. The
menu at the end of the row holds the actions of the host.

## Hosts that cannot be reached

When a host cannot be reached, the desktop marks its cached task progress as
potentially stale. A worker task panel shows the saved source title and workflow.
For a standalone task created without a title, a title set by its agent
appears on both the source and the worker.
A source goal link uses the configured host whose daemon identity matches the
saved source. If none matches, the panel shows the source identity as unavailable.
The desktop resolves the execution worker by daemon identity as well. It labels
a worker that has no matching configured host as unconfigured. Cancellation and
retry feedback follows the status returned by the daemon.

## How the orchestrator chooses

While it plans, the orchestrator does these steps:

1. It calls `list_hosts`. Each host has a `name`, a `status`, a `sync.state`
   and the `sync.missing_repositories` of the host. Each host also has its
   `stats`, its worst `pressure` level, `held` and `held_reason`.
2. It calls `list_models` once for each ready host. It staffs only models that
   at least one ready host lists.
3. It calls `create_task` with no `host`, unless the task must run on one host.
   The daemon then picks the host when the task can start. The answer of
   `create_task` gives no host for such a task.

## How the daemon places a task

The daemon picks the host of a task that names no host. This applies to a task
of a goal and to a task with no goal. It happens when the task can start: the
goal runs and the dependencies of the task are done. So the choice uses the
load of that moment, not of the plan. A host that you or the orchestrator name
stays fixed.

A host is eligible only when all of these are true:

- Its status is `ready`.
- It is not held.
- It has a checkout of the repository of the task.
- It lists every model of the task, and each model is on there.
- Its daemon can take a task from this daemon. An old daemon cannot, so
  upgrade it.
- For a task with a [named base](#a-named-base-on-another-host), it supports
  named bases.

The daemon ranks the eligible hosts in this order:

1. Fewer active tasks per core is better. An active task is a task of this
   daemon that runs on the host or is free to start there. A task that waits
   for its dependencies, for its subtasks or for your approval is not active.
2. A host with pressure `ok` comes before a host with pressure `warn`.
3. A lower CPU use is better.
4. The host name decides a tie.

When no host can take the task now, for example because every host is held, the
task waits. Its reason starts with "Waiting: no host is free for this task" and
gives each host with the reason. The task gets a host when one is free. No
action from you is necessary.

The daemon refuses a new task that no host could run even with no hold, for
example because no host has the repository or lists the model. The message gives
each host and the reason. To run a model that no host lists, name the host, for
example `local`.

Tasks that can start together are placed one after another. Each placement
counts the tasks placed before it, so a batch spreads over the free hosts.

A task that starts on the branches of its unfinished dependencies runs on this
daemon, because those branches are here.

Until the task has a host, `ariadne task inspect` shows `not chosen` as its
host. A move to a host, `local` too, names the host of such a task.

One task is not placed: the task that runs a far task of another daemon, which
names an `origin_task_id`. It stays on the daemon that gets it.

## Subtasks on other hosts

A task with a [step that has subtasks](workflows.md#a-step-with-subtasks) runs
on this daemon when it names no host. Its subtasks go to the free hosts, one by
one, as each other task does. The daemon picks the host of a subtask when the
subtask can start: its parent passed the step, and its dependencies are done.

The agent of the step can name a host for one subtask. The daemon then checks
that host at once: its state, its checkout, and the skills, the models and the
efforts of the agents. A refusal makes no subtask. The subtask waits on that
host until it can start.

### The branch of the parent

A subtask starts from the branch of its parent. The daemon pushes that branch to
the remote before the subtask starts on another host. It does this also when the
forge integration is off, so the repository needs a remote that the host reads.

When the push fails:

- A subtask that names a host waits. Its reason gives the failure, and the
  daemon tries the push again.
- A subtask that names no host runs on this daemon.

When the subtask lands, its host pushes one squash to the branch of the parent
on the remote. The daemon fetches the branch and merges it in the worktree of
the parent. Only then is the subtask `finished`, and only then do the subtasks
that depend on it start.

A file in the worktree of the parent can block that merge. The subtask then
stays `in_progress` with that reason. The agent of the step gets one message
that names the file, and the daemon tries the merge again. Commit or move the
file to free it.

### A whole tree on one host

To put a task and all its subtasks on one host, name the host when you create
the task:

```sh
ariadne --host <host> task create --repo <repo> --workflow <workflow> \
    --title "Add the search" --agent plan=claude-acp:<model-id>
```

That host makes, starts and lands each subtask itself, and sends none to another
host. This machine shows each subtask, and you can cancel, retry or open it from
here. A subtask that you create for such a task here goes to that host too.

A task that has a subtask does not move to another host. A subtask moves as each
other task does.

### Work between two releases

A host needs an Ariadne with the capability `task-tree-v1` to take a new task,
with or without a subtask. Update this machine and each host to the same
release.

- A host of the release before gets no new task and no moved task. The refusal
  names `task-tree-v1` and asks for the update. A task that names no host goes to
  another host or to `local`. Update the host with
  `ariadne host update <host> --request <file>`. The request file says what to
  update. See [Update an SSH worker](cli.md#update-an-ssh-worker).
- The work that such a host has goes on to its end, and this machine reads its
  reports.
- A host of this release refuses a new task from a machine of the release
  before. The refusal says to update that machine. The work that the host has
  from it goes on.

## Moving a task to another host

A task can move to another host after it is created. Move a task when its host
is held, cannot be reached, or does not suit the task. The orchestrator calls
`move_task` with the task id and an optional host. The daemon serves the same
move at `POST /v1/tasks/{id}/move`, with the body `{ "host": "<name>" }`.

These tasks can move:

- A task that is `pending`.
- A task that is `ready`, also a task that waits on a held host.
- A task that is `failed`.

The task must have no running agent. The daemon refuses any other task, and the
message gives the reason.

The new host must pass the same checks as a host that a new task names. With no
host, the daemon places the task (see above) on a host other than the one it is
on. A far host must run an Ariadne that takes moved tasks, so upgrade an old
one. A refused move changes nothing.

A move works from this daemon to a host, from a host to this daemon, and from
one host to another. The task keeps its id, title, description, branch, agents,
dependencies and goal. The agent conversation does not move. A task that moves
off this daemon loses its local sessions and posts.

On the new host, the task waits for its dependencies again and then starts on
the column it was in. Its branch starts from the copy on the forge if the
branch was pushed, otherwise from the base branch of the task. A task keeps its
named base through each move. `ariadne task ls` and the
app show the new host at once.

The move hands the task off in this order, so two copies never run:

1. The new host gets a copy that cannot start yet.
2. The old host cancels its copy. If that copy started or changed meanwhile,
   the move is refused, and the task stays where it is.
3. The daemon records the new host as the owner. An edit of the task during
   the move makes the move refuse. Read the task again, and move it again.

If the old host cancels its copy but its answer is lost, the move answers
`409` with the error code `move_pending` and waits. Every refused move has
another code, and leaves the task as it was. The task cannot be changed meanwhile. The daemon asks the old
host again when it answers, and then finishes the move, or ends it and keeps
the task where it was. A daemon restart during a move waits the same way.

If the old host cannot be reached, the move succeeds only for a copy that
cannot start by itself: a copy that has not had permission to start. The
daemon cancels that copy when the host answers again. A copy that can start,
for example a `ready` copy on a held host or a failed copy that the host can
retry, moves only while its host answers. A task can move back to a host that
ran it before. It then starts there with new agent sessions.

A task moves off a host that answers only if that host runs an Ariadne that
takes moved tasks. Upgrade an older host first. A copy left on an older host
that did not answer cannot start. An older host cannot check which worker a
cancel is for, so the daemon cancels that copy only after you upgrade the host.

Delete a far task on the machine that made it. Its copy on the host goes too, so
the host must answer. If you removed the host, only the record here goes.

## A named base on another host

A goal or a task with no goal can [name its base branch](how-it-works.md#name-a-base-branch).
This machine sends that name to the host with the task. The host starts the task
branch at the named base of its remote, also when its own repository is on
another base.

The host makes and pushes no base branch. The remote must hold the base before
the task starts there. If the forge integration was off at the create, push the
branch yourself. Else the start fails on the host and names the branch.

An older Ariadne on a host cannot take a task with a named base, or any other
new task. See [Work between two releases](#work-between-two-releases).

## The agents of a host

Each host gets the agents that are installed on this machine, at the same
versions. You install, upgrade and remove an agent on this machine only:

```sh
ariadne agent install codex-acp
ariadne agent upgrade codex-acp
ariadne agent uninstall codex-acp
```

The daemon then sends the list to each host, and the host does the work:

- It downloads each agent for its own system. No agent file comes from this
  machine. The versions of this machine win, also when a host had a newer one.
- It keeps the old version of an agent until the new version answers and the
  last session of the old version ends.
- It removes a registry agent that this machine does not have. The removal
  waits until the last session of that agent ends.
- It keeps an agent of its own `[[acp_agents]]` table.

An `npx` agent needs Node.js and npm on the host, and a `uvx` agent needs uv.
Host setup and `ariadne host update` install them, with the provider CLI of the
agent, when you select the agent. They install no agent. Sign in to each agent
on the host yourself, or let setup copy the sign-in.

`ariadne host ls` shows the reports in `sync_error`, and the desktop shows them
on the Hosts screen and in the hosts drop down:

| Report | `sync.state` | What to do |
| --- | --- | --- |
| `agent <id>: <id> has no build for <system>` | `in_sync`, with a warning | Nothing. The agent cannot run on that host. |
| `agent <id>: <id> needs uv, and this machine does not have it` | `in_sync`, with a warning | Install the runner on the host. The host installs the agent when it finds the runner. |
| `agent <id>: <cause>` | `failed` | Correct the cause. The daemon tries again by itself. |
| `installed agents: the host cannot install agents; update the host` | `failed` | Update Ariadne on the host. Its other settings still arrive. |

A host that this machine manages refuses `install`, `upgrade` and `uninstall`
with `409 agent_managed`. When no source has contacted the host for five
minutes, it accepts them. The agents of this machine come back when the source
connects again.

The rules are in [`agent-install`](../openspec/specs/agent-install/spec.md).

## Why the models are those of the host

Each host reads its own models from its agents. A model of this machine can be
missing on a far host. For this reason, the orchestrator reads the models of
each ready host, and the daemon places a task only on a host that lists its
models.

You can read the same list yourself. The daemon serves it at
`GET /v1/hosts/{host}/models`:

- `local` answers the models of this daemon.
- An unknown host answers `404`.
- A host that is not `ready` answers `503`. The message names its status.

## The load of a host

Each host samples its own machine: CPU, load per core, memory, swap and free
disk. `ariadne host ls` shows the latest sample.

A host whose sample is over a hold level is held. For the CPU, the mean of the
last 30 seconds must be over the level. A held host starts no new
task and no next column. The agents that already run on it continue. A task
that waits on a held host says so in its reason, for example "Waiting: host
malvarez is over capacity (memory 92 %)". The task starts by itself when the
load drops. No action from you is necessary.

A host starts one agent at a time, and it has a limit on the agents at work.
A task that waits for one of these says so in its reason too.

The levels are in the `[host_limits]` section of the local daemon's
`config.toml`, and the agent limit is its `host_agent_limit` key. The local daemon pushes them to each host. See
[Host limits](configuration.md#host-limits).

## What a host knows of the fleet

A `ready` host that has the feature gets a read-only copy of the state of the
daemon that sends tasks to it (the source). The copy lists:

- the hosts of the source, with their status, colour, load level and sync
  state;
- each goal of the source that is `planning` or `active`;
- each task of those goals, and each task with no goal that has not ended,
  with the host that runs it.

The copy has no raw load figure, no description, no path, no repository and no
session content. It keeps at most 100 goals and 500 tasks, the ones that
changed last, and cuts a title at 120 characters. A goal that ended leaves the
copy with its tasks.

The source sends the copy when the host becomes `ready`, and after each change
of what it lists. It sends one copy each second at most. A failed send is
tried again, and it does not change `sync.state`. A host that does not have
the feature gets nothing.

Read the copies on a host with `GET /v1/fleet`. The answer has one state for
each source, with `received_at`: the time at which the host received it. A
host keeps its copies when it restarts. Nothing on the host changes a copy:
`PUT /v1/fleet` is for the source, and refuses a request from an agent
session. A changed copy publishes the `fleet_updated` event on
`/v1/events/stream`.

The rules are in [`daemon-link`](../openspec/specs/daemon-link/spec.md).

## What you do

- Check that each host is `ready` in `ariadne host ls` before you start a goal.
- In the desktop app, open the hosts drop down to read the sync state and the
  sync problems of each host. The drop down is the one place for sync problems.
- Wait until `sync.state` is `in_sync`, or the host can lack a skill or a setting.
- Wait for the host to clone a repository that is in `sync.missing_repositories`.
  If `sync.error` names the repository, correct the reason. A repository with
  no forge remote is not cloned: register it on the host yourself.
- Read `sync.problems` for each push that failed and is not repaired yet, with
  its item, its message, the time of its last failure and its attempt count.
  `sync.next_retry_at` gives the time of the next retry, and
  `sync.last_in_sync_at` the last time the host was `in_sync`.
- After you correct a reason, send `POST /v1/hosts/{name}/sync` to push
  everything to the host at once, with no wait for the next retry.
  The rules are in "List of sync problems" and "Sync request" in
  [`hosts`](../openspec/specs/hosts/spec.md).
