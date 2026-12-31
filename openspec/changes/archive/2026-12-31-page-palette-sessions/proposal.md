## Why

The open command palette reads every session of every host before it can match
one. With thousands of sessions that read is slow, and the palette hangs.

## What Changes

- With no text, the palette reads one page of the 50 newest sessions from each
  reachable host.
- With text, the palette sends the text as `q` to each reachable host after a
  pause in the typing, and reads one page of the matches.
- The palette matches its newest page by every field that it matched before.
  An older session matches by its title only, because `q` matches the title
  alone.
- A session with no task title and no goal title shows its own title.
- A closed palette reads no session, also for the console entries.
- In scope: the sessions of the command palette.
- Out of scope: the Sessions screen, the goals board, the daemon, and the order
  and the look of the palette entries.

## Capabilities

### New Capabilities

### Modified Capabilities

- `desktop-app`: the read and the match of the sessions in the command palette.

## Impact

`ui/src/features/command-palette/`, `ui/src/features/sessions/queries.ts`,
`ui/AGENTS.md`. `GET /v1/sessions` does not change.
