# Sending tasks to other hosts

A host is another machine that runs its own Ariadne daemon. A goal can send
some of its tasks to a host. That host runs the agents of the task with its own
repositories, its own agents and its own models.

Add and set up a host first. See [Using the CLI](cli.md) for `ariadne host`.
The rules are in [the host specification](../specs/037-hosts.md).

When a host cannot be reached, the desktop marks its cached task progress as
potentially stale. A worker task panel shows the saved source title and workflow.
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
2. It calls `list_models` with no `host`. It staffs each task only on models
   of this machine.

The `create_task` tool has no `host` parameter yet. Every task runs on this
machine, so the orchestrator picks no host for a task.

## Why the models are those of the host

Each host finds its own agents and models. A model of this machine can be
missing on a far host. For this reason, the orchestrator reads the models of
the host that runs the task.

You can read the same list yourself. The daemon serves it at
`GET /v1/hosts/{host}/models`:

- `local` answers the models of this daemon.
- An unknown host answers `404`.
- A host that is not `ready` answers `503`. The message names its status.

## The load of a host

Each host samples its own machine: CPU, load per core, memory, swap and free
disk. `ariadne host ls` shows the latest sample.

A host whose sample is over a hold level is held. A held host starts no new
task and no next column. The agents that already run on it continue. A task
that waits on a held host says so in its reason, for example "Waiting: host
malvarez is over capacity (memory 92 %)". The task starts by itself when the
load drops. No action from you is necessary.

The levels are in the `[host_limits]` section of the local daemon's
`config.toml`. The local daemon pushes them to each host. See
[Host limits](configuration.md#host-limits).

## What you do

- Check that each host is `ready` in `ariadne host ls` before you start a goal.
- Wait until `sync.state` is `in_sync`, or the host can lack a skill or a setting.
- Wait for the host to clone a repository that is in `sync.missing_repositories`.
  If `sync.error` names the repository, correct the reason. A repository with
  no forge remote is not cloned: register it on the host yourself.
