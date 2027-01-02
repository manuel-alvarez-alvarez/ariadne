# Proposal

## Why

An agent can open a command call before it has written the command. The row then
reads `Terminal` and `running` for as long as the agent writes, which took 20
seconds for one long command. It looks as if a command runs and its input is
lost.

## What Changes

- The step of a command call says while the agent still writes its command.
- The row of that call reads `Writing the command…` as a pending call in the
  desktop app and in the terminal console. It shows the command, as a running
  call, once the command arrives.

In scope: calls of the kind `execute`. Out of scope: the input of other kinds of
call, a part of a command before it is whole, the duration of a call, and the
counts and the titles of the running calls in a status row.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `trajectory`: a step says that the agent still writes its command.
- `desktop-app`: the row of such a call.
- `sessions-terminals-and-logs`: the row of such a call in the terminal console.

## Impact

- One new optional field on the tool call step of the HTTP API. A client of an
  older daemon reads it as false.
- The daemon, the desktop app and the terminal console.
