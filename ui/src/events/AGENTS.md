# ui/src/events/AGENTS.md

`EventStreamProvider` opens `GET /v1/events/stream` once per reachable host for
the whole app. Each stream dispatches under its own host's keys. Only `local`'s
stream writes `useStreamStore` and answers the connection banner's Retry. A
named host's stream writes `useHostStreamStore`.

## The dispatcher

`dispatch.ts` is the only place where events meet the cache, and its `switch` is
the list of what each event does. An event carries the full DTO, so the rule is:

- **Patch the detail** with `setQueryData`.
- **Invalidate the lists**, which are filtered and paged and cannot be patched
  blind.

`task_updated` and the session events patch the lists too, because those lists
are large and their rows move often. Say why in a comment at the `case` when an
event reaches outside its own entity.

`stream.ts` declares the kinds as a total record over the generated
`DomainEventKind`, and the `switch` ends in a `never` check. So a new kind fails
to compile in both places until you handle it.

## Patching the sessions lists

(`desktop-app`, "Session event in the cached sessions lists" and the
requirements after it.)

- Never start a read for an event: with agents at work it would not end. A list
  in a read takes the events after the read ends (`afterSessionRead`), and
  `totalAfterRead` says which total holds then.
- `sessionBelongs` (`src/api/session-rows.ts`) applies each filter as the daemon
  does. Change it with the filters of `GET /v1/sessions`. A far session belongs
  only in a list of its goal or its task.
- `patchSessionPages` uses the daemon's order (`compareSessions`). A session
  after the `end` of the last page is left to its page.
- An event has no `title`. It comes from a cached list, else from the cached
  task, goal or pull request.
- A patch splits a page of more than 100 rows and joins a short one to the next.
  `pages` is not what was read: count `pageParams` for that.
- Do not go through a list, its pages or its blocks for each event. `heldRow`
  finds a row by an index, and `firstPlace` (`src/lib/first-place.ts`) finds its
  place by halves. The index moves on to the list that a patch or a new page
  makes: ask the older list first.
- Write the answer of an action on a session with `cacheSession`, not
  `cacheRow`: a new read would take the reader back to the first page. A kill
  writes `exited` with it before the answer. Never write only the detail of a
  session: the totals of the lists then go wrong.
- Write the data alone, with `query.setState`, and keep each other row the same
  object. So the error of a failed page stays, and a memoized row is not drawn
  again. Give a row of the Sessions screen the session itself and plain values,
  and no new object or function.

## Patching the task lists

`patchTaskLists` writes the short row on the loaded page that the task's id
belongs to (`src/api/task-rows.ts`), and leaves a task of a page that is not
loaded. Session events also advance the activity of the loaded task rows. The
client keeps a far task's relayed stamp for the lifetime of its cache, because
the source daemon cannot supply it on a read.

## Gaps and reconnects

The daemon has **no replay**. Each open that follows a gap, and the daemon's
`resync`, invalidate everything of that stream's host, `qk.host(host)`
(`stream.test.ts` pins both).

`reconnecting-stream.ts` is the one backoff, shared with the daemon-log stream
and the trajectory stream. An `EventSource` can sit `OPEN` with no `error` while
the daemon is gone, so the domain stream keeps an idle budget. Every frame
re-arms it, and it calls `forceReconnect` after 2.5 missed heartbeats.

The footer's daemon version and uptime come from the last heartbeat. A changed
`started_at` is a daemon that restarted.
