## Why

The Sessions screen reads every session of every host before its first row, and
draws them all again for each session event. With thousands of sessions the app
hangs.

## What Changes

- The Sessions screen reads and draws pages of 50 sessions, and reads the next
  page at the end of the table.
- Every filter goes to the daemon in the request. A directory matches whole path
  parts, and a relative path shows the error of the daemon.
- The count line gives the total of the daemon.
- Under a goal chip or a task chip, the screen shows the sessions of every host,
  so that its rows agree with that total.
- A session event patches the loaded pages with no read, also during a read, and
  draws one row again. A kill, a resume and a switch do the same.
- The table mounts only the rows near the window, and a gap in the stream reads
  one page again. So neither they nor the work of an event grow with the pages
  that the reader loaded.
- In scope: the Sessions screen, and the event patch of the cached sessions
  lists.
- Out of scope: the session tables of the panels, the reads of the goals board
  and the command palette, and every change to the daemon, the CLI and the store.

## Capabilities

### New Capabilities

### Modified Capabilities

- `desktop-app`: the read, the filters, the count line, the states and the event
  patch of the Sessions screen.

## Impact

`ui/src/features/sessions/`, `ui/src/events/dispatch.ts`, `ui/src/api/`,
`ui/src/components/` and `ui/AGENTS.md`. `GET /v1/sessions` does not change.
