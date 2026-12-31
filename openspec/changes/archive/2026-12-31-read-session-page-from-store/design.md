## Context

The listing sorts by the moment of the last activity, else of the creation, then
by the registry agent in the model text, then by the session id. Neither the
moment nor the agent is a column, so the daemon sorted in memory.

## Goals / Non-Goals

**Goals:** the same rows, order, cursor and total as before, cut by the store.

**Non-Goals:** a constant cost of `total`. A count visits each row that it
counts, or an index entry of it, but loads none of them.

## Decisions

- **Two virtual generated columns, `activity_key` and `agent_key`, with an index
  on the order and one on the goal and the order.** The text of a time does not
  sort by its moment: `10Z` sorts above `10.5Z`. The key has one form for each
  moment, with the whole fraction, so the precision below a millisecond stays.
  An index on the bare expressions would need the same long expression in each
  query. A stored column would need each writer to keep it.
- **The page and `total` come from one read transaction**, so a write between
  the two does not make them disagree.
- **Far rows merge with the first local rows.** The store gives one row more than
  the page after the cursor. The first rows of the merged list are among those
  and the far rows, so no other local row is needed.
- **`q` is matched outside SQL.** SQLite folds only ASCII case. The store reads
  the titles of the tasks and goals behind the sessions that the other filters
  keep, and no others. The titles of requests are in the memory of the daemon,
  and are matched there with no query.

## Risks / Trade-offs

- A migration that rebuilds `agent_sessions` with `INSERT ... SELECT *` fails on
  the generated columns → it must name its columns. It fails when it is
  written, not on a user's machine.
- Each write of the activity also updates two indexes → both are narrow.
