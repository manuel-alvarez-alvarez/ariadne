## Why

Each request to `GET /v1/sessions` loads every session, task, goal and pull
request of the daemon, and then cuts one page. The daemon keeps its ended
sessions, so each request costs more than the one before it. The Sessions screen
is about to read the listing in pages and send every filter, which multiplies
those requests.

## What Changes

- A page is read as a page: the rows that the daemon loads for it no longer grow
  with the sessions, tasks, goals and requests that it holds.
- What the rows of a page are shown with is read in one batch, in a fixed number
  of queries.
- In scope: the cost of `GET /v1/sessions`. Out of scope: its parameters, its
  response, its order and its cursor, which stay as they are, the retention of
  old sessions, and the task and goal lists.

## Capabilities

### New Capabilities

### Modified Capabilities

- `http-api-event-stream-and-usage`: adds the batched read of a session page and
  the bound on the rows that a page loads.

## Impact

A migration of `ariadne-store` with two generated columns and two indexes on
`agent_sessions`, the page read of the store, and the listing of the daemon.
