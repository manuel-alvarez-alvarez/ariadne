# Tool deferral for Ariadne in Claude sessions

Question: can the launcher make a Claude session load the Ariadne tools,
with their schemas, at its start? This answers the second half of `PA-01`
in [`SUMMARY.md`](SUMMARY.md).

## Answer

Yes. Two changes do it. The best one is on the MCP server, not the
launcher. Neither gives a hard guarantee of schemas at the first prompt if
a server is slow to connect; see "Startup limit".

## Evidence

Measured. Claude Code 2.1.334 started with `claude -p`, model `sonnet`, one
stdio server `ariadne mcp serve` for the agent seat (12 tools), a temporary
`ARIADNE_HOME`, no daemon, and no user settings. The real daemon was not
touched. Each row is one run.

| Setting | Ariadne tools at start | Input tokens of turn 1 | Change |
|---|---|---|---|
| none (default) | names only; `ToolSearch` present | 19,922 | base |
| server `alwaysLoad: true` | with schemas | 22,305 | +2,383 |
| `ENABLE_TOOL_SEARCH=false` | with schemas | 39,398 | +19,476 |
| `ENABLE_TOOL_SEARCH=auto` | not deferred (under 10% of context) | 39,808 | +19,886 |

- With `ENABLE_TOOL_SEARCH=false` the built-in deferred tools also load.
  That is most of the +19,476.
- A prompt "call `get_task`" made the default run call
  `ToolSearch select:mcp__ariadne__get_task` first. The `alwaysLoad` run
  called `get_task` at once, with no search.
- A stub MCP server that sets `_meta["anthropic/alwaysLoad"] = true` on its
  tool gave the same result: the first call needed no search. With the field
  absent, the run searched first.
- Single runs; cache state changes the totals by some hundreds of tokens.
  The agent seat only. The orchestrator seat has more tools and costs more.

Read in code, on this machine:

- The launcher gives the Claude adapter (`claude-agent-acp` 0.99.1-preview.4)
  each MCP server as an ACP entry. The adapter copies only `name`,
  `command`, `args` and `env` of a stdio entry into the SDK options. It
  drops any `alwaysLoad` key. A server of the same name in
  `_meta.claudeCode.options.mcpServers` is overwritten by the ACP entry.
- The adapter starts Claude Code with `process.env` plus the session
  `env`, so an environment variable set by the daemon reaches it.
  `apply_agent_launch_environment` in `crates/ariadne-daemon/src/acp.rs`
  already sets variables for Codex and opencode only.

## Settings that control the deferral

Sources: the
[Agent SDK tool search page](https://code.claude.com/docs/en/agent-sdk/tool-search),
the [MCP page](https://code.claude.com/docs/en/mcp), the
[environment variables page](https://code.claude.com/docs/en/env-vars) and
the [CLI reference](https://code.claude.com/docs/en/cli-reference).

| Control | Effect | Reachable by the launcher |
|---|---|---|
| `ENABLE_TOOL_SEARCH` unset or `true` | deferral on (default) | yes, an env var |
| `ENABLE_TOOL_SEARCH=false` | no deferral for any tool | yes, an env var |
| `ENABLE_TOOL_SEARCH=auto`, `auto:N` | no deferral until deferrable definitions reach 10% (or N%) of context | yes, an env var |
| `CLAUDE_CODE_DISABLE_EXPERIMENTAL_BETAS` | keeps tool search off; `ENABLE_TOOL_SEARCH` cannot override it. From v2.1.227 an organization can keep tool search on under this variable with managed settings. A session with the HIPAA configuration has tool search off, and nothing turns it back on. | yes, an env var, but managed settings can overrule it |
| Server `alwaysLoad: true` (MCP config) | all tools of that server load at start, whatever `ENABLE_TOOL_SEARCH` says; startup waits for the server | no: the ACP adapter drops the key |
| Server `alwaysLoad: false` (v2.1.287 or later) | all tools of that server stay deferred | no: same |
| Tool `_meta["anthropic/alwaysLoad"]` | `true`: that tool loads at start; `false`: stays deferred when the server sets `alwaysLoad: true` (v2.1.285 or later). Startup does not wait for it. | yes, the MCP server sets it in `tools/list` |
| `--tools` without `ToolSearch` | MCP tools load at start. Measured. It also removes every built-in tool not in the list. | no: the launcher sends no options |
| `permissions.deny: ["ToolSearch"]` | tools load at start (from the MCP page) | only through a settings file |
| `MCP_CONNECTION_NONBLOCKING=0` | startup waits for MCP servers up to the connection deadline before the first query | yes, an env var |
| `MCP_CONNECT_TIMEOUT_MS` (default 5000) | how long that blocking wait lasts; also bounds the wait for `alwaysLoad: true` servers | yes, an env var |
| `MCP_TIMEOUT` (default 30000) | limit for one server connect attempt | yes, an env var |
| Model | Claude Code forces upfront loading on models without tool search | no |

## Startup limit

MCP startup is non-blocking by default. The environment variables page says
that servers connect in the background and their tools become available as
they finish. It lists two exceptions: a server with `alwaysLoad: true`, and
the case `MCP_CONNECTION_NONBLOCKING=0`. For the first, it says startup waits
"since their tools must be present when the first prompt is built". The
per-tool `_meta` is not in that list, and no page says that it makes startup
wait. So the per-tool field gives schemas at the first prompt only if the
server has connected by then. It is not a guarantee.

Measured, with the stub server that sets the per-tool field, input over
`--input-format stream-json` as the ACP adapter uses, and a start delay in
the server:

| Server start delay | `MCP_CONNECTION_NONBLOCKING` | Result |
|---|---|---|
| 3 s | default | tool present at start; called with no search |
| 8 s | default | tool present at start; called with no search |
| 8 s | `0` | same |
| 40 s (over `MCP_TIMEOUT`) | default | server `failed`; no tool |

With `--mcp-config`, Claude Code also waits for pending servers before the
first turn (CLI reference). So these runs do not show what happens when the
adapter starts the server another way. `ariadne mcp serve` answers
`initialize` in 6 ms (measured), so a slow start is not the normal case.

Is `MCP_CONNECTION_NONBLOCKING=0` necessary? No, not in any run here. It is
a documented control that waits for every server up to
`MCP_CONNECT_TIMEOUT_MS` (5 s) at each session start. Servers still pending
at the deadline continue connecting in the background and can miss the first
prompt. Ariadne has one server, so the cost is the same as one connect,
6 ms when the server is up. Use it with the per-tool field to reduce the
chance of missing the first prompt, not to guarantee it. The adapter run was not
tested, so keep it off until a run through the adapter shows a session that
searched anyway.

Not tested: `CLAUDE_CODE_DISABLE_EXPERIMENTAL_BETAS`, managed settings, the
deny rule, and the run through the ACP adapter. The adapter was read, not
run.

## Change and cost

| Change | Where | Cost in context tokens |
|---|---|---|
| Set `_meta: {"anthropic/alwaysLoad": true}` on each tool in `tools/list` | `crates/ariadne-cli/src/commands/mcp/tools.rs` | about 2,400 tokens a session for the agent seat; removes the `ToolSearch` round trip and its result |
| Add `MCP_CONNECTION_NONBLOCKING=0` for the Claude agent in `apply_agent_launch_environment` | `crates/ariadne-daemon/src/acp.rs` | none in tokens; a wait of up to 5 s at start if a server is slow |
| Set `ENABLE_TOOL_SEARCH=false` for the Claude agent in the same function | same | about 19,500 tokens a session, as it also loads the built-in deferred tools |

The field and the variables are Claude Code only. Codex and opencode do not
read them. The per-tool `_meta` is smaller and stays in the server that
owns the tools. The server lists only the tools of the seat, so a seat sees
only its own schemas.

The strongest case against: 2,400 tokens a session is paid by every Claude
session, also by those that never fail a call. The audit found 79 refused
calls in 66 sessions, mostly Sonnet. A schema in context makes a wrong key
less likely but does not prove it. The fix of `PA-01` that names the key in
the text costs nothing in context. Measure the refusals after the change
before you keep it.

## Recommendation

Set `_meta["anthropic/alwaysLoad"] = true` on each Ariadne tool in the MCP
server. Ship it with the text fix of `PA-01`. After the change, count the
sessions that still call `ToolSearch` before an Ariadne tool. If any do,
add `MCP_CONNECTION_NONBLOCKING=0` for the Claude agent. Do not use
`ENABLE_TOOL_SEARCH=false`. Compare the refused-call count over one week.
