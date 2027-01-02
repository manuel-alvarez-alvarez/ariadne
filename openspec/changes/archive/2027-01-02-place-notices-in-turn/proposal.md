# Proposal

## Why

The terminal console and the desktop console draw each compaction and each
warning note of a turn after all its messages and runs. In a long turn they
collect at the bottom, so a reader cannot see when the context was compacted,
and two compactions ten minutes apart look like a burst.

## What Changes

- A compaction or a warning note shows where it came in its turn: under the
  handle of its run while the run is closed, and between the steps of the run
  once it is open.

In scope: the turns of the terminal console and of the desktop console, and the
tabs of their subagents. Out of scope: the place of an error, the count of the
notices that a turn leaves out, and a turn of an older daemon that has no
segments in the terminal console.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `sessions-terminals-and-logs`: a notice has a place in its turn.
- `desktop-app`: the key of a notice comes after the key of its run.

## Impact

- The terminal console and the desktop console.
- No change of the HTTP API or the database.
