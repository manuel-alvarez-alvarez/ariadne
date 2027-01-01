## Why

The stored usage of real sessions was compared with the files that each agent
writes. Antigravity agrees in all 121 sessions that were compared, but some
requests of the other agents are not counted:

- Claude Code writes a compaction request to a file of its own, which nothing
  reads. Each one is up to 380000 tokens.
- Codex writes each subagent to a rollout of its own, which nothing reads. In
  the three Ariadne sessions that used them, subagents spent 47 million input
  tokens.
- A turn that ends in an error loses its last requests, because only the end of
  a turn and the poll read the transcript.
- OpenCode reports its reasoning tokens apart from its output tokens, and the
  reasoning is dropped.

## What Changes

- A Claude Code launch counts the compaction requests of its session.
- A Codex launch counts the subagents of its session, at the price of their own
  model.
- The transcript of each agent is read one more time when the agent ends, and
  not only the one of Antigravity.
- The output of a prompt response includes reasoning that the agent reports
  apart from it.

In scope: the tokens that a launch counts from now on, and the cost that follows
from them.

Out of scope: the figures that are already stored, the price of a one-hour cache
write, and requests that an agent writes to no file.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `http-api-event-stream-and-usage`: the requests that count in a Claude Code
  and a Codex launch, the last read of a transcript, and the output of a prompt
  response.
