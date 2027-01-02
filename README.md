<p align="center">
  <img src="assets/branding/banner.svg" alt="Ariadne" width="480">
</p>

<p align="center">
  <a href="https://github.com/manuel-alvarez-alvarez/ariadne/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/manuel-alvarez-alvarez/ariadne/ci.yml?branch=main&style=flat-square&label=CI&logo=githubactions&logoColor=white" alt="CI"></a>
  <a href="https://github.com/manuel-alvarez-alvarez/ariadne/releases/latest"><img src="https://img.shields.io/github/v/release/manuel-alvarez-alvarez/ariadne?style=flat-square&label=release&color=295984" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-295984?style=flat-square" alt="Apache-2.0 license"></a>
  <a href="https://www.rust-lang.org"><img src="https://img.shields.io/badge/built%20with-Rust-295984?style=flat-square&logo=rust&logoColor=white" alt="Built with Rust"></a>
</p>

<p align="center">
  <a href="docs/README.md"><b>Manual</b></a>
  &nbsp;·&nbsp;
  <a href="#quick-start"><b>Quick start</b></a>
  &nbsp;·&nbsp;
  <a href="docs/how-it-works.md"><b>How it works</b></a>
  &nbsp;·&nbsp;
  <a href="docs/install.md"><b>Install</b></a>
  &nbsp;·&nbsp;
  <a href="ui/README.md"><b>Desktop app</b></a>
</p>

<h3 align="center">A docker-style orchestrator for AI coding agents.</h3>

<p align="center">
  You describe a task. A daemon (<code>ariadned</code>) steps it through a <b>workflow</b>:<br>
  a kanban of columns, one agent per column, that builds, reviews and finishes the change in order.<br>
  A column can split the task into <b>subtasks</b>, which an orchestrator agent staffs and attends.
</p>

<p align="center">
  Every agent runs as an ACP session, and every task gets its own git worktree. Connect to an
  agent console at any moment to read events, send a prompt, or answer a permission question.
  Ariadne installs the agents of the ACP registry for you — <b>Claude Code ACP</b>,
  <b>Codex ACP</b>, <b>OpenCode</b>, <b>goose</b> and the rest — and you can add
  any compatible agent. Each task picks each agent's model and effort.
</p>

<table>
<tr>
<td width="50%" align="center">
<a href="assets/demo.gif"><img src="assets/demo.gif" alt="Starting a piece of work and watching its tasks run from the terminal"></a>
<br>
<sub>From the terminal — recorded with an earlier release.</sub>
</td>
<td width="50%" align="center">
<a href="assets/demo-ui.gif"><img src="assets/demo-ui.gif" alt="Starting the same work and opening one of its tasks in Ariadne Desktop"></a>
<br>
<sub>The same work in Ariadne Desktop — recorded with an earlier release.</sub>
</td>
</tr>
</table>

## Features

<table>
<tr>
<td width="50%" valign="top">
<h4>🧩 ACP agents, one interface</h4>
Every agent speaks ACP. Built-in entries run Claude Code ACP, Codex ACP, and OpenCode ACP; add
another command in the registry when it meets the protocol contract. A model is spelled
<code>&lt;agent-id&gt;:&lt;model&gt;</code>, and <code>--effort</code> beside it says how deeply it
reasons.
</td>
<td width="50%" valign="top">
<h4>📝 A specification you approve</h4>
For a change of behavior, an agent asks you each open point and writes the specification. A second
agent reviews it, and you approve it. No code is written until you do.
</td>
</tr>
<tr>
<td width="50%" valign="top">
<h4>✅ A workflow for every task</h4>
A task steps through its workflow's columns in order — build, review, finish — failing a step back for changes rather than passing broken work on. A column can split the task into subtasks that run side by side.
</td>
<td width="50%" valign="top">
<h4>🚢 Two shipped workflows, and your own</h4>
<code>specification</code> writes a specification that you approve, builds it with subtasks, and validates the result. <code>develop-review-land</code> is for a small change: the <code>develop</code> agent builds and lands the task, and the <code>review</code> agent judges it. Each one lands as the repository says: a squash merge onto
the base branch, or a request that it keeps until a human merges it. Write your own in a plain-text document, column by column.
</td>
</tr>
<tr>
<td width="50%" valign="top">
<h4>🌱 A worktree and a branch per task</h4>
Tasks and subtasks run in parallel without touching each other's checkout, and the daemon verifies
every merge before it accepts the sha.
</td>
<td width="50%" valign="top">
<h4>📚 Skills, not personas</h4>
An agent is its skills, its model and its brief — one document per kind of work, from the catalog
Ariadne ships and the ones you write. A shipped skill holds craft only and works in a session outside
Ariadne; the daemon adds the Ariadne rules to the system prompt, where you cannot edit them, and
a skill of your own needs no Ariadne word.
</td>
</tr>
<tr>
<td width="50%" valign="top">
<h4>🖥️ Connect whenever you want</h4>
Every session has a console. <code>ariadne attach</code> takes your whole terminal:
each turn and its steps, the detail of each call, a picker for permissions, Escape to cancel a turn.
<code>ariadne attention</code> says who is waiting for you.
</td>
<td width="50%" valign="top">
<h4>⚡ Nothing polls</h4>
The daemon streams: events, agent consoles and its own log, over a REST API with OpenAPI at
<code>/api-docs/openapi.json</code> and SSE at <code>/v1/events/stream</code>. A session's
console is also served as terminal bytes over a WebSocket, for a terminal emulator. A signed
forge webhook wakes the same way, and a fallback timer is the one thing that still polls.
</td>
</tr>
<tr>
<td width="50%" valign="top">
<h4>🔄 Switch agents or models live</h4>
<code>ariadne session switch</code> moves to another agent or model mid-conversation: stop, start fresh with
what the old session knew, and the seat follows. When a model exhausts its quota, the daemon switches
automatically.
</td>
<td width="50%" valign="top">
<h4>🔀 GitHub, hands off</h4>
Enable a registered repository's forge and Ariadne reads <code>gh</code> for
you: the agent of a task's landing column keeps the request it opened with
<code>pr-babysit</code>, answering every comment and clearing every check until you merge it, a
<code>pr-reviewer</code> session posts findings by priority on the ones you are asked to review,
and none ever approves or merges in your name.
</td>
</tr>
</table>

## Ariadne Desktop

The same daemon, in a window: tasks, diffs, agent consoles and the live
event stream. It is a pure REST/SSE client of the daemon's TCP listener — the
same code runs in a browser tab and in the packaged [Tauri
2](https://v2.tauri.app) app — and `scripts/install.sh` installs it beside the
CLI.

> [!NOTE]
> The daemon's TCP listener is off by default. Set `tcp_listen` in
> `~/.ariadne/config.toml` before the app can reach it — see
> [Configuration](docs/configuration.md).

## Quick start

```sh
scripts/install.sh                     # CLI, daemon service, completions, desktop app
ariadne daemon start                   # unix socket at ~/.ariadne/ariadne.sock

ariadne models ls                      # choose an available <agent-id>:<model-id>

ariadne repo add ~/projects/api --description "the public API"
ariadne task create -d "Add rate limiting" --repo ~/projects/api \
    --model codex-acp:<model-id>
ariadne task attach <task-id>          # answer the questions of its first agent
ariadne task approve <task-id>         # accept the specification it wrote

ariadne attention                      # what is waiting for you, across every task
ariadne task ls                        # what is going on
```

> [!TIP]
> Every command takes `--help`, and [`ariadne doctor`](docs/cli.md) is what to
> run when something is not working: it reports what your shell sees *and* what
> the daemon sees.

The [manual](docs/README.md) has the rest.

## Overview

```
┌─────────┐   REST (unix socket / TCP)   ┌──────────────────────────────┐
│ ariadne │ ───────────────────────────► │           ariadned           │
│  (CLI)  │                              │  scheduler · ACP · git · db  │
└─────────┘                              └──────┬───────────────────────┘
     ▲                                          │ spawns (ACP agents, worktree per task)
     │ MCP (stdio)                              ▼
     │        ┌──────────────┐   ┌───────────────────────────┐
     └─────── │ orchestrator │   │ one agent per workflow step │  · ACP events report progress
              └──────────────┘   └───────────────────────────┘  · tools via `ariadne mcp serve`
```

[How Ariadne works](docs/how-it-works.md) follows one task from its description
to the last column of its workflow.

<details>
<summary><b>The top-level tree</b></summary>

```
.github/         CI, release-please and the release-assets workflows — see
                 .github/AGENTS.md and .github/RELEASING.md
assets/          branding and the two demo GIFs — see assets/AGENTS.md
bench/           reproducible experiments that select production defaults — see
                 bench/README.md
crates/          the Rust workspace: ariadned, the ariadne CLI and the libraries
                 they share — crate by crate in crates/AGENTS.md
docs/            the manual: install, the CLI, events, configuration
openspec/        what Ariadne does, one capability at a time, and the open changes
                 to it — see The work loop in AGENTS.md
scripts/         install.sh / uninstall.sh + lib.sh, their shared step output
ui/              Ariadne Desktop (Tauri 2 + React): a REST/SSE client of the daemon's
                 TCP listener, outside the cargo workspace — see ui/AGENTS.md and
                 ui/README.md
```

</details>

## Documentation

| Page | What it covers |
| --- | --- |
| [Installing Ariadne](docs/install.md) | `scripts/install.sh`, ACP agents, the release assets, the desktop app, and the daemon service |
| [Shell completion](docs/shell-completion.md) | dynamic completions for bash, zsh and fish, and the static fallback |
| [Using the CLI](docs/cli.md) | the command tour, the reference, `ariadne doctor`, and how tables and colour are printed |
| [Workflows](docs/workflows.md) | the document syntax, the two shipped workflows, every gate, subtasks, and the default of a repository and a task's override |
| [Following what happens](docs/following-events.md) | `ariadne events`, the log streams and the `--watch` tables |
| [Configuration](docs/configuration.md) | every key of `~/.ariadne/config.toml`, and the environment that addresses a daemon |
| [Telemetry](docs/telemetry.md) | the telemetry database, what it keeps and for how long, and reading the daemon's log |
| [Permission modes](docs/permissions.md) | automatic, prompted, remembered, and AI-judged ACP permission answers |
| [AI gateways](docs/ai-gateways.md) | naming an OpenAI-compatible API, its key, its models and the decision models, and `ariadne ai-gateway` |
| [Metrics](docs/metrics.md) | daemon metrics, Prometheus names, queries, and the dashboard |
| [Dashboards](docs/dashboards.md) | the Dashboards screen's Perses dashboard: editing a panel, saving, resetting, and `ariadne dashboard` |
| [Resuming a session](docs/resuming-sessions.md) | listing every session and continuing one, live, ended, or started outside Ariadne |
| [How Ariadne works](docs/how-it-works.md) | a task through its workflow's columns, subtasks, task lifecycle, and ACP sessions |
| [Sending tasks to other hosts](docs/hosts.md) | how the orchestrator picks a host and its models for each task |
| [The forge integration](docs/forge.md) | enabling GitHub, the pull request and review sessions, webhooks and the tunnel, issues |
| [Ariadne Desktop](ui/README.md) | running the desktop app |

## Development

[`AGENTS.md`](AGENTS.md) holds the conventions for changing this repository,
the commit types included — they are written down there and nowhere else — and
points at the file each area keeps: [`crates/AGENTS.md`](crates/AGENTS.md) for
the Rust workspace and its cargo commands,
[`ui/AGENTS.md`](ui/AGENTS.md) for the desktop app. [`bench/`](bench/README.md)
holds reproducible experiments that select production defaults. The release loop is in
[`.github/RELEASING.md`](.github/RELEASING.md).

[OpenSpec](https://github.com/Fission-AI/OpenSpec) is the source of what Ariadne
does. Each capability has its requirements and scenarios in
[`openspec/specs/`](openspec/specs). A behavior changes in this loop:

1. **Propose.** Write a change in `openspec/changes/<name>/`: why, the
   requirements that change, the design where it needs one, and the tasks.
2. **Validate.** Run `scripts/openspec.sh validate <name> --strict`.
3. **Apply.** Write the code and its tests, and check off the tasks.
4. **Archive.** Run `scripts/openspec.sh archive <name> --yes`. It writes the
   change into `openspec/specs/` and keeps its folder in the archive.

`scripts/openspec.sh list --specs` lists every capability.
[The work loop](AGENTS.md#the-work-loop) has each step and its commands.

## License

Apache-2.0. See [`LICENSE`](LICENSE).
