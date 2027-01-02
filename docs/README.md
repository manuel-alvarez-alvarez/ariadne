# The Ariadne manual

What Ariadne is and what it looks like is [`README.md`](../README.md). These
pages are the manual: how to install it, how to drive it, and every key it
reads.

| Page | What it covers |
| --- | --- |
| [Installing Ariadne](install.md) | `scripts/install.sh`, ACP agents, the release assets, the desktop app, and the daemon service |
| [Shell completion](shell-completion.md) | dynamic completions for bash, zsh and fish, and the static fallback |
| [Using the CLI](cli.md) | the command tour, the reference, `ariadne doctor`, and how tables and colour are printed |
| [Workflows](workflows.md) | the document syntax, the two shipped workflows, every gate, subtasks, and the default of a repository and a task's override |
| [Following what happens](following-events.md) | `ariadne events`, the log streams and the `--watch` tables |
| [Configuration](configuration.md) | every key of `~/.ariadne/config.toml`, and the environment that addresses a daemon |
| [Telemetry](telemetry.md) | the telemetry database, what it keeps and for how long, and reading the daemon's log |
| [Permission modes](permissions.md) | automatic, prompted, remembered, and AI-judged ACP permission answers |
| [AI gateways](ai-gateways.md) | naming an OpenAI-compatible API, its key, its models and the decision models, and `ariadne ai-gateway` |
| [Metrics](metrics.md) | daemon metrics, Prometheus names, queries, and the dashboard |
| [Dashboards](dashboards.md) | the Dashboards screen's Perses dashboard: editing a panel, saving, resetting, and `ariadne dashboard` |
| [Resuming a session](resuming-sessions.md) | listing Ariadne sessions and continuing a live or ended session |
| [How Ariadne works](how-it-works.md) | a task through its workflow's columns, subtasks, skills and their Ariadne rules, task lifecycle, and ACP sessions |
| [Sending tasks to other hosts](hosts.md) | how the orchestrator picks a host and its models for each task |
| [The forge integration](forge.md) | enabling GitHub, the pull request and review sessions, webhooks and the tunnel, issues |
| [Ariadne Desktop](../ui/README.md) | running the desktop app |
