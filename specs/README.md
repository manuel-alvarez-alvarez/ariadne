# Specs

What Ariadne does, one subsystem at a time. These describe the system **as it
stands**, not the order it was built in: a design that was later reversed is
gone from here and lives only in the git history the `commits:` field points
at.

They are written to be referenced: an orchestrator names the spec a task works
from, and an author reads it in its own worktree. So each one is short, states
its rules as numbered sentences, and ties every acceptance criterion to the
test that proves it. Conventions for writing and changing one are in
[`AGENTS.md`](AGENTS.md).

| # | Spec | What it settles |
| --- | --- | --- |
| 001 | [Goal and task lifecycle](001-goal-and-task-lifecycle.md) | statuses, dependencies, remote worker authorization, far task writes, and linked goal endings |
| 002 | [Repositories, branches and worktrees](002-repositories-branches-and-worktrees.md) | checkouts, base branches, branch naming, the worktree per seat |
| 003 | [Planning a goal](003-planning-a-goal.md) | planning, the orchestrator's lifetime, and linked goal task admission |
| 004 | [Authoring and review](004-authoring-and-review.md) | superseded by 030: the author, the reviewers and the verdicts are the develop and review columns |
| 005 | [How a task ends](005-how-a-task-ends.md) | superseded by 030: the landings are the gate of a workflow's last column |
| 006 | [Prompts and Simplified Technical English](006-prompts-and-simplified-technical-english.md) | the layers of text, who owns each, the English all of it is in |
| 007 | [Agent launch](007-agent-cli-adapters.md) | how a registry agent is launched over ACP: the launch record, flags, skills, resume |
| 008 | [Sessions and the console](008-sessions-terminals-and-logs.md) | session rows, the console, kill and resume |
| 009 | [Scheduler, attention and watchdogs](009-scheduler-attention-and-watchdogs.md) | the reconciliation loop, the quiet clock, what needs a human |
| 011 | [Models, effort and pins](011-models-effort-and-pins.md) | the catalog, `<agent>:<model>`, effort, and where a pin is set |
| 012 | [HTTP API, event stream and usage](012-http-api-events-and-usage.md) | transports, the envelope, SSE, token and cost accounting, and remote task contracts |
| 013 | [MCP tool surface](013-mcp-tool-surface.md) | the tools each seat sees, remote task context, and writes to far tasks |
| 014 | [Command-line interface](014-command-line-interface.md) | the command tree, flags, failures, completions, `doctor` |
| 015 | [Desktop app](015-desktop-app.md) | Ariadne Desktop, reusable workload views, its complete ordered message and tool transcript, and CLI parity, remote task inspection and host identity |
| 016 | [Install, service and release](016-install-service-and-release.md) | the installer, the service, how the daemon starts and stops, release-please, Dependabot, CI build caches, the migration policy |
| 017 | [Skills and staffed agents](017-skills-and-staffed-agents.md) | the one agent type, the skill catalog, and the agent of each column; twelve skills and one document template |
| 018 | [Agent messages](018-agent-messages.md) | superseded by 039: agents post to each other's live sessions, and no message is stored |
| 021 | [ACP runtime](021-acp-runtime.md) | ACP agents in direct children or relay panes: selection, protocol, events, kill |
| 022 | [The `ai` permission mode](022-ai-permission-mode.md) | the fourth mode, the gateway and the decision model that answer it, the thresholds, and what the status says when the model cannot answer |
| 023 | [Stats](023-stats.md) | superseded by 035 |
| 024 | [Advisory failure diagnosis](024-advisory-failure-diagnosis.md) | the optional classifier beside a failed session's error, and why it never changes recovery |
| 025 | [Forge integration](025-forge-integration.md) | the forge a repository's remote is on, enabling it, and the `gh` client |
| 026 | [Pull requests](026-pull-requests.md) | request identity, draft task requests, held fetch lists, ledger, the request session and its news, CLI, and screen |
| 027 | [Webhooks and tunnel](027-webhooks-and-tunnel.md) | separate signed ingress, hook lifecycle, public URL handle, fetch modes, the per-repository webhook switch and poll interval, the retry of a hook refused for rights, and the tunnel with its switch |
| 028 | [Issues and goals](028-issues-and-goals.md) | live forge issues and goals created from them |
| 029 | [Reviewing a request](029-reviewing-a-request.md) | the reviewer session on any explicitly requested PR, its detached worktree, its news, one review by priority, asking by hand regardless of authorship or review assignment, no Ariadne approval of its own, and no forge approval |
| 030 | [Workflows](030-workflows.md) | the workflow every goal runs on: the document, the catalog, the routes, one agent per column, step moves and gates, and the `pr` column; saved remote task workflows |
| 031 | [Needs attention](031-needs-attention.md) | persistent individual dismissal with independent cause revisions, daemon-only partial reads, valid recovery targets, the shared item shape, `GET /v1/attention`, the producer registry, the recovery producer, the session producer (a pending permission, input, a wait or an error), the question producer, the removal of the `wait_for_user` request, and the pull-request producer: an unassigned review request and each escalated review thread |
| 032 | [Babysitting a request by hand](032-babysitting-a-request-by-hand.md) | the `keeper` seat, its goal-less task, its worktree and branch, asking by hand on any open request, ending it on the merge or the close, and the desktop panel |
| 033 | [Telemetry](033-telemetry.md) | operational log and metric sources, their OpenTelemetry pipeline, retention, and log routes |
| 034 | [Telemetry query APIs](034-telemetry-query.md) | the Prometheus and Loki routes over the telemetry store, the name translation, the supported PromQL and LogQL, and `ariadne query` |
| 035 | [Metrics](035-metrics.md) | the metric catalog the daemon records: every instrument, its unit, attributes and where it is recorded |
| 036 | [Dashboards](036-dashboards.md) | editable Perses dashboard documents, their catalog routes, events and CLI |
| 037 | [Hosts](037-hosts.md) | database hosts, colours and icons, CRUD routes and events, SSH worker inspection and review in three setup groups, resumable setup, explicit idle updates and repository population, catalog and portable configuration synchronization with its problems and a sync on request, the clone of each missing forge repository, idle maintenance restarts, host query routes, new remote task references, legacy mirrors, durable worker identity, source coordination, the load of each host and its hold of new work, the placement of a task that names no host once it can start, and the move of a task with no running agent to another host |
| 038 | [Agent relay](038-agent-relay.md) | `ariadned relay`, session paths, versioned durable replay, acknowledgments, stop, exit reporting, upgrades, and terminal status |
| 039 | [Posts to a session](039-posts-to-a-session.md) | `post_to_session`: text put straight into the live session of the orchestrator or of the current column's agent, on one host or across hosts, with no stored row |
| 040 | [Trajectory](040-trajectory.md) | a session folded into typed turns, their segments and steps: the snapshot, its update stream, the pages of older turns and of a turn's steps, subagent lanes, attention, and the bounded read |
| 041 | [Daemon link](041-daemon-link.md) | The filtered, resumable link stream from each host with its load, targeted dispatch, pushes of only the changed setting, compression, a digest that repairs drift, and the read-only fleet state of hosts, open goals and their tasks on each host |
| 042 | [AI gateways](042-ai-gateways.md) | the OpenAI-compatible gateways the user names, their write-only key, their models, the default decision model, the coding models and the sessions of Claude Code on them, their push to each host, `ariadne ai-gateway` and the desktop page |
| 043 | [Agent install](043-agent-install.md) | how Ariadne installs, upgrades and removes the agents of the ACP registry under its own home, on a user command alone, and how each host gets the installed set of the source |
| 044 | [Explanations](044-explanations.md) | a guided walkthrough of a task's or a request's change: the fresh `explainer` session that reads it on the shipped skill, the model the user picks, the kept explanations, the routes and shapes, the check of its anchors, and how it ends |
| 045 | [Model prices](045-model-prices.md) | the token prices of the models of claude, codex and antigravity: the shipped snapshot of models.dev, the daily fetch, the price lookup by agent and model, and `GET /v1/prices` |
| 046 | [Plan documents](046-plan-documents.md) | the one Markdown plan of a goal in planning: its format, its numbered revisions, the check that finds what a task creation refuses, `GET` and `PUT /v1/goals/{id}/plan`, the approval that creates its tasks and starts the goal, its event, and the Plan tab of the orchestrator's session |
