# ui/src/api/AGENTS.md

Rules for reading and writing the daemon. The short form is in
[`ui/AGENTS.md`](../../AGENTS.md#calling-the-daemon).

## The client

- A named host is reached only when its `GET /v1/hosts` row has an `http://` or
  `https://` endpoint and the status `ready` (`hosts.ts`). A call to any other
  host fails as a network error with the host's own `error`. The hosts query
  (`useHosts()`) and the dispatcher write those addresses.
- A new read that reaches `git` or the forge, or reads a full list, goes into
  `slow-reads.ts`, and its query passes `signal` to the call (`desktop-app`,
  "Routes of the slow reads").
- `types.ts` holds only the schema aliases the app reads. `npm run
  check:unused` fails on one that nothing imports.
- `schema.d.ts` and `openapi.json` are generated. `scripts/gen-api.mjs` puts the
  tag before each `operationId` (`goals_list`), because the daemon's own ids
  collide.

## Query keys

`query-keys.ts` is the list of the keys, and its head comment is the convention.
Each key is `[host, entity, "list" | "detail", …]`. Keep these properties:

- A sub-resource hangs off its detail key, so the detail's invalidation reaches
  it. A read narrowed to one `path` adds `{ path }` after its sub-resource.
- `workflows.parse`, `pullRequests.search` and `pullRequests.comments` are
  outside the `list`/`detail` form on purpose. The comments stay out of the
  detail because each read asks the forge, and each move of a session
  invalidates the detail.
- `qk.hosts.list()` is the app's hosts. `qk.hosts.list(host)` is what a named
  host's own daemon lists (`useDaemonHosts`).
- The cursor of a paged list stays out of the key: the pages of one filter are
  one infinite query.

`queries.ts` holds the shared blocks: `cacheRow` and `dropRow`, `useRowAction`
(a confirmed action, optimistic where the landing status is known),
`useHostLists` (one list query per host, one error per host) and `useHostPages`
(the same for a list with pages).

## Lists of sessions

- `qk.sessions.list` (`sessionsQueryOptions`) holds all rows of its request as
  one array. The board, the goal panel and the session panels use it.
- `qk.sessions.pages` holds pages of 50 that the daemon filters. Read it with
  `useSessionPages` (`features/sessions/queries.ts`), which merges the hosts in
  one order and gives the totals, `pageErrors` and `retryPages`.
- Both are under `qk.sessions.lists`.
- A new read of a paged list takes its first page alone (`pages: 1`).
- Its rows are blocks (`features/sessions/row-blocks.ts`): an event changes one
  or two of them, and every other block stays the same array. Do not go through
  all the rows in a render. Keep what you work out of a block in a `WeakMap` by
  the block.
- Put `MoreRows` (`components/more-rows.tsx`) at the end of a list with pages.

## Lists of tasks

- A list holds short rows (`TaskRowDto`), newest first, 200 on a page. Read it
  with `useTaskLists` (`features/tasks/queries.ts`), and a field that the row
  does not have with `taskQueryOptions`.
- `partial` names the hosts with pages left. Do not count their tasks or call
  their list empty.
- A view that hides the work of ended goals passes `live`, so no page holds only
  hidden tasks.
- Put `MoreTasks` at the end of a list. Call `useEveryTaskPage` only in a view
  that needs every task (`desktop-app`, "Pages of a task list").

## Which host a screen reads

A screen that reads the host pick runs `useHostLists` over `useHostFilter()`
(`src/hooks/use-host-filter.ts`). Who owns the data decides:

- **Skills, workflows, learned permissions, AI settings and repositories** are
  `local`'s and are pushed to every host (`hosts`). Their screens read and write
  `local`, and `components/local-note.tsx` says so. None of them shows a host's
  sync state or problems: the host picker and the Hosts table do. The
  repositories table reads `sync.missing_repositories` for its checkout marks
  alone. On the AI tab, `local`'s card holds the settings, and the card of
  another host shows only its own state and choice.
- **The Forge tabs** read the selected hosts. A repository id is a host's own,
  so a repository filter and the hosts of a review go through the forge name
  (`features/forge/forge-hosts.ts`).
- **The agents screen** is both. A tab is one agent over every selected host,
  with `local` read beside them, and `features/models/merge-models.ts` merges
  each model into one row: `local`'s `rank` and `enabled` where `local` lists
  the model, else the host's. Every write goes to `local`, even for an agent or
  a model that only a remote host offers. It patches every read host's
  `qk.models.list(host)` and refetches `local`'s alone. Until `local` answers,
  the flags and the Rank and Available cells show a Skeleton and the row has no
  menu, never a host's value.
- **The logs drawer** has a host select of its own, which defaults to the
  picker. The dashboards screen follows the picker alone.
