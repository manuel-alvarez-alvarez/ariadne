## Context

The listing sorts by the moment of the last activity, else of the creation, then
by the registry agent in the model text, then by the session id. Neither the
moment nor the agent is a column, so the daemon sorted in memory.

## Goals / Non-Goals

**Goals:** the same rows, order, cursor and total as before, cut by the store.

**Non-Goals:** a constant cost of `total`. The response keeps an exact `total`
for any mix of filters, so a count visits an index entry of each row that it
counts. It loads none of them. The default page counts live sessions alone, from
one index: about 5 ms for 100,000 of them.

Nor an index for each mix of filters. `agent`, `seat`, `dir`, `attention` and `q`
are checked along the index of the order, so a page that few sessions match
visits the entries between them. It loads only the sessions that match. Each
more index would cost every write of the activity.

## Decisions

- **Virtual generated columns for the activity and the agent.** The text of a time
  does not sort by its moment: `10Z` sorts above `10.5Z`. `activity_key` has one
  form for each moment that RFC 3339 can write, to the nanosecond, with leap
  seconds, and an empty form for a text that is no such time. The daemon writes
  the same key for a bound and a cursor. A test holds the two together over ten
  thousand texts. A stored column would need each writer to keep it.
- **One index for each order that a page reads:** all sessions, the live ones, one
  status and one goal. SQLite has no statistics here and takes the index of the
  status alone for the default page, so that query names its index.
- **The rows after a cursor are three ranges**, read in turn until the page is
  full: the same activity and agent, the same activity, an older activity. An
  index seeks each one. A single condition would scan every row that shares the
  activity of the cursor.
- **The page, its titles and `total` come from one read transaction**, so a write
  between them does not make them disagree. A row that `q` kept shows the title
  that `q` matched, for a request too.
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
- Each write of the activity also updates four indexes → they are narrow, and the
  write stays far below a millisecond.
