# ui/AGENTS.md

Conventions for changing the desktop app under `ui/`. Read this before editing
anything here; commit-message and history rules live in the root
[`AGENTS.md`](../AGENTS.md).

On a task branch, run the checks of what you changed, and only those:

```sh
npx vitest run <path>          # the test files of the change
npm run test:browser           # the browser tests, for a change they cover
npx biome check <paths>        # the files of the change
npm run typecheck              # the project's types, always whole
npm run check:unused           # dependency, export and source reachability
npm run check:audit            # dependency advisories, always whole
```

`ui/dashboard/` is a separate npm package (see
[The dashboard package](#the-dashboard-package)) with its own copy of every
command above, run from inside it rather than from `ui/`.

For a confirmed intermittent test, import `flaky` from `src/test/flaky.ts` in
this package, or from the same path in `ui/dashboard/`. In a test beside that
helper, use this form:

```ts
import { expect } from "vitest"
import { flaky } from "./flaky"

flaky("reports the result", () => {
  expect(2 + 2).toBe(4)
})
```

Adjust the relative import for another directory. The marker retries twice,
then fails under its original test name. Follow the evidence rule in the root
[`AGENTS.md`](../AGENTS.md#intermittent-tests) before adding one.

The pre-commit hook (`.githooks/pre-commit`) runs, for a staged source file
under `ui/` (outside `ui/src-tauri` and `ui/dashboard`): `npx biome check
<staged files>` and `npm run typecheck`, both from inside `ui/` (`npm ci` first
when `ui/node_modules` is missing). It runs typecheck alone for a staged
`package-lock.json`, `openapi.json` or `src/api/schema.d.ts`. For a staged
file under `ui/src-tauri`: `cargo
fmt --all -- --check` from inside `ui/src-tauri`. For a staged file under
`ui/dashboard`: the same two commands, from inside `ui/dashboard` (`npm ci`
first when `ui/dashboard/node_modules` is missing).

For task branches, the pre-push hook runs checks without the test
suite, for a push that touches `ui/` (outside `ui/dashboard`): `npm run
check:audit`, `npm run lint`, `npm run typecheck` and `npm run check:unused`,
each in `ui/` (`npm ci` first when `ui/node_modules` is missing). `npm test`
and `npm run test:browser` run automatically for main pushes. On a task
branch, run the test files of the change, and the browser tests for a change
they cover, as "On a task branch" above lists. For a push that touches `ui/src-tauri`:
`cargo fmt --all -- --check` and `cargo check`, both from inside
`ui/src-tauri`. For a push that touches `ui/dashboard`: the same four `npm
run` commands as `ui/`'s own, from inside `ui/dashboard` instead.

### Dependency advisories

The bar for `ui/` is `npm run check:audit` exiting 0, not the bare `npm
audit --audit-level=high` — that still exits 1 on the one allowlisted
advisory below, by design, so run the wrapper, never the bare command, to
judge whether a change is clean.

`npm run check:audit` (`scripts/check-audit.mjs`) wraps `npm audit
--audit-level=high`, which reads `package-lock.json` alone, against the
GitHub Advisory Database; nothing here raises or lowers that threshold.
`overrides` in `package.json` forces a transitive dependency past an
advisory a direct dependency alone cannot clear, each pinned to the lowest
release that does, so a direct dependency's own declared range still picks
the newest version its author intended wherever that is enough on its own:

| Override | Why |
| --- | --- |
| `@modelcontextprotocol/sdk` | pulled in by `shadcn`'s own MCP server; GHSA-6qxp-vccf-f47h |
| `@ts-morph/common` | its `minimatch`, pulled in by `shadcn`'s own `ts-morph`; GHSA-g3hv-75wg-m249, fixed in 11.0.9 |
| `brace-expansion` | pulled in at two different majors, by `shadcn` and by `shadcn`'s own `ts-morph`; GHSA-q2hr-2g5m-vwhr, GHSA-qhr7-859c-m2p7, GHSA-6j4f-fj2g-mc7p |
| `fast-uri` | pulled in by `@redocly/openapi-core`, itself pulled in by `openapi-typescript`; six GHSA ids, all fixed in 3.1.8 |
| `js-yaml` | pulled in by the same `@redocly/openapi-core`; GHSA-2883-xcg3-v3hh |
| `proxy-addr` | pulled in by `shadcn`'s own MCP server; GHSA-jqcg-44mw-7w3h |
| `source-map-js` | pulled in by `tailwindcss`; GHSA-68fv-2mgg-jv7q |
| `undici` | pulled in by `shadcn`'s own MCP server, and again by `jsdom`; six GHSA ids, all fixed in 8.12.2 |

One high finding has no override: `picomatch` (GHSA-fc5q-39xc-vjpf, a ReDoS
through single-branch repeated extglobs), reached through `vite`, `vitest`,
`tinyglobby` and `shadcn`'s own `fast-glob`. Every release of `picomatch` up
to and including its latest, `4.0.7`, is listed vulnerable, so there is no
fixed version to pin an override to. `picomatch` runs only inside build and
dev tools, never in the shipped app, so the realistic exposure is far below
the advisory's own severity.

Plain `npm audit` has no per-advisory ignore list the way `.cargo/audit.toml`
does for Rust, so `scripts/check-audit.mjs` is one: it runs the bare command,
and where that fails, parses its JSON report and passes anyway only when
every high or critical finding in it carries an advisory id in its
`ALLOWLIST` — a high finding on any other id, anywhere in the tree, still
fails the same way the bare command would. Each `ALLOWLIST` entry carries
the advisory id, the package, the reason, and the date it was added:

```js
{
  id: "GHSA-fc5q-39xc-vjpf",
  package: "picomatch",
  reason: "a ReDoS through single-branch repeated extglobs; every " +
    "published picomatch release is listed vulnerable, so there is no " +
    "version to pin an override to, and it is reached only by build " +
    "and dev tools, never by the shipped app",
  added: "2026-11-17",
}
```

`scripts/check-audit.test.mjs` drives that decision directly, against a
fixed, made-up report, so it needs no live advisory data and does not change
behavior if the real one ever does. Revisit (narrow or drop the entry) when
`picomatch` ships a fix.

`ui/src-tauri` is excluded from the root cargo workspace (see
[Layout](#layout)), so [`crates/AGENTS.md`](../crates/AGENTS.md)'s cargo
commands never reach it. One root-level step does reach it: `cargo machete
.`, run from the repository root, reads source and descends into
`ui/src-tauri` too.

See the root [`AGENTS.md`](../AGENTS.md#checks) for installing the hooks and
running one by hand.

The suite needs no daemon and no agent. The daemon is a stubbed `fetch` and a
stubbed `EventSource` (`src/test/`), and a session's console is fed the
trajectory snapshots and updates a test emits on that stand-in. Do not put a heavy mock in
`src/test/setup.ts`: a mock there slows every file, and the dialog tests then
time out.

## Browser tests

jsdom lays nothing out, so a claim about layout, such as the transcript's
scroll place, is proven in real browsers. `npm run test:browser` runs the
`src/**/*.browser.test.{ts,tsx}` files under `vitest.browser.config.ts`:
Vitest's browser mode with Playwright, in headless Chromium and headless
WebKit, the engine of the macOS webview. `npm test` leaves them out.

Install the two browsers once, with the system libraries they load:

```sh
npx playwright install --with-deps chromium webkit
```

`--with-deps` installs the libraries with `sudo`. Without it, `npx
playwright install chromium webkit` installs the browsers alone, and a
browser that misses a library names it when it starts.

`src/test/browser-setup.ts` is the setup of the browser tests, in place of
`src/test/setup.ts`: it loads the app's CSS and stubs the daemon's `fetch`,
and keeps the browser's own `ResizeObserver` and web storage. It empties the
web storage before each file, because the files that one page runs share it.
It fails a test on a `ResizeObserver` loop error. `src/test/browser-console.tsx` mounts the
turn console in a box of 560 by 480 CSS pixels and answers it as the daemon.
`src/test/browser-frames.ts` waits for drawn frames; a test without the console
imports `frames` from there. The rules of the next section apply, with one
addition: a browser test waits for `frames()` or for `expect.poll`, never for
a timer. WebKit keeps a whole-pixel scroll offset, so compare places to 1 px.

## Review UI tests

- Fail `setTimeout`, real timers, or sleeps; use fake timers only for timers under test and advance them by hand.
- Keep Testing Library and `userEvent` timers real.
- Fail an added or raised `waitFor` or `findBy*` timeout without a comment that names what is slow and why.
- Fail a test that passes only on a second run; repeat `npx vitest run <file>` under the root bounded busy loop.
- Fail a changed test above one second or a changed file above ten seconds; make it faster.
- Fail a mock in `src/test/setup.ts` or a global stub a test leaves behind; use local mocks and `vi.stubGlobal`.
- Fail a test that depends on another test's render or state; render and reset its own state.
- Fail a context, hook or type a test needs that is only reachable by importing
  the large component that defines it; give it its own module (`page-header.tsx`
  reaches `AppShell`'s `PageHeaderContext` through `page-header-context.ts`, not
  `app-shell.tsx` itself) so a test that needs the value is not charged for
  importing the component tree around it.
- Fail a `userEvent` interaction that simulates typing or clicking for a step a
  test's claim does not cover — clearing a field before picking a value, say;
  use `fireEvent` there and keep `userEvent` for the interaction under test.

## Keeping the suite fast

`vite.config.ts` sets `testTimeout` and `hookTimeout` to 15 s. A test or hook
that has not settled by then is hung, and Vitest fails it under its own name;
do not raise either for one slow test, make the test faster. A test takes
well under a second alone.

The suite runs with `isolate: false`, so a worker keeps `react`,
`lucide-react` and the DOM libraries loaded from one file to the next. Three
things make that safe, and a test must not undo them:

- `src/test/fresh-modules.ts` empties the module registry before each file, so
  the stores, the host registry and every other module under `src/` start new.
  Do not keep state for a later file in a module of `src/test/` or on
  `globalThis`.
- `src/test/setup.ts` resets after each test what a test may leave: the
  rendered tree, the `fetch` stub, `vi.stubGlobal` values, fake timers and the
  `popstate` listeners of a router. Change `window`, `document` or a
  prototype only through `vi.stubGlobal` or `vi.spyOn` and restore it in the
  file; the next file runs in the same window.
- Keep `jsdom`. Most test files name it in an `@vitest-environment` docblock,
  and a switch to `happy-dom` would edit each of them.

Rules a test follows to stay fast:

- Make every `userEvent` call with `userEvent.setup({ delay: null })`, and call
  `userEvent.setup({ delay: null }).click(…)` in place of the direct
  `userEvent.click(…)`. The default waits one real timer tick between steps.
- A step that has no delay between it and the next one gives the app no tick
  to settle in. Wait for what the step causes — `findBy*` or `waitFor` on the
  element or the state the next step needs — not for time.
- Never wait on a real delay: no `setTimeout`, no sleep. Await the promise or
  the element, or use fake timers for a timer that is under test and advance
  them by hand.
- Do not add an import that pulls in a large module tree for one value; see the
  rule on `page-header-context.ts` above.

Find where a slow file's time goes — module import, environment, or the tests
themselves — in the `Duration` line `npx vitest run <file>` already prints
(`transform`, `setup`, `import`, `tests`, `environment`), then break the
import time down further with `npx vitest run --experimental.importDurations.print
--experimental.importDurations.limit 20 <file>`, which prints each imported
module's own and cumulative time.

## Layout

```
src/
  api/             typed HTTP client, generated types, the query-key convention,
                   and the query building blocks the features share
  events/          one SSE connection per host, its dispatcher, the reconnect machinery
  telemetry/       OTLP logs and metrics emitted by the desktop app
  stores/          zustand: settings (daemon URL, host filter), stream status
  hooks/           shared hooks (connection state, global shortcuts, focus return)
  lib/             format, clipboard, keyboard chords, design tokens
  routes/          the route table, URL/panel helpers, the Dashboards page, panel
                   history, and the error and 404 pages
  components/      app shell, sidebar, settings (theme and host pick included) + connection, and the
                   table / form dialog / delete dialog / panel pieces features reuse
    ui/            shadcn/ui primitives
  features/
    command-palette/ ⌘K: search over every entity, plus the actions
    goals/         the goals board (its `Group` control, goal lines and sections,
                   the order of its `Tree` in `task-tree.ts`, and the subtasks
                   under their parent in `subtasks.ts`;
                   the row and its columns are `task-row.tsx` and
                   `board-columns.tsx` of tasks/), the attention strip, the goal panel,
                   and the attention count the shell shows everywhere else
    tasks/         the task panel: facts, steps, diff, sessions, history, and
                   the subtasks of a task with a fan-out step
                   (`task-subtasks.tsx`, the rules in `subtasks.ts`). Its
                   Diff tab and the pull request panel's Changes tab are one
                   worktree browser (`worktree-browser.tsx`, its reads in
                   `worktree-queries.ts`): a tree of the change's files and one
                   file's diff or contents beside it. One
                   control of its toolbar starts an explanation and moves over
                   its steps (`explain-control.tsx`). The steps of an
                   explanation (`walkthrough.tsx`) and the forge's review
                   threads (`review-threads.tsx`) are inline blocks of the diff
                   (`InlineBlock` in `diff-editor.tsx`), and `keep-place.tsx`
                   keeps the reader's place as one arrives
    dashboard/     the Dashboards screen's data layer: the dashboard picker's list,
                   and the reset mutation — the iframe itself is `ui/dashboard/`
                   (see "The dashboard package")
    forge/         the Forge screen: one sidebar entry, its two tabs the
                   pull requests and issues routes below it
    pull-requests/ the Forge tab of the open pull requests — every one, the
                   user's own, or the ones that ask for their review — and the
                   pane over one
    issues/        the Forge tab of open issues from an enabled repository's
                   forge, and starting a goal from one
    new/           the New dialog, which starts a session, a task or a goal:
                   `choices.ts` derives each value (the user's edit, else the
                   saved choice, else the default), `use-new-form.ts` reads the
                   lists, `new-dialog-provider.tsx` mounts the one dialog in the
                   shell, and `starting.tsx` waits for the console. Open it
                   with `useOpenNew` (`open-new-context.ts`)
    sessions/      the sessions screen, the session panel and its console: the
                   turns of the daemon's trajectory
    plan-document/ the Plan tab of the orchestrator's session: the plan document
                   of a goal (`plan-documents`), its editor, and the drafts that stay
                   while the tab is closed (`drafts.ts`). It is not the agent's
                   checklist, `sessions/trajectory/plan.tsx`
    models/        the pin picker, the model catalog and the agent summary
    skills/        skills screen: the catalog, and the document each one is
    workflows/     the Workflows screen: the catalog, the document editor, and
                   its parsed kanban preview
    repositories/  the registered checkouts goals are created against, their
                   forge integration, and the webhook tunnel switch
                   the settings dialog shows
    hosts/         the Hosts screen: the folding hosts table with its fact pills and
                   row actions ("Sync now", "View logs"), the edit and remove
                   dialogs, the "Update" dialog of a host row, the "Continue setup" and "Discard setup"
                   actions of a saved setup, and "Add machine": one
                   step-by-step dialog that installs Ariadne through SSH
                   (Connect, Select, Review, Install) or connects to a daemon
                   that already runs. `setup-progress.tsx` is its Install step,
                   which takes a setup name and, for an update, its own retry;
                   `machine-setup.ts` holds the
                   selection defaults and the setup request they make
    agents/        agents screen: the install, upgrade and uninstall of the
                   registry agents, the flags each agent is launched with,
                   and the model catalog each may be staffed on (what
                   `#/models` redirects onto)
    permissions/   the Permissions screen: Learned (every approval a `learn`
                   or `ai` repository has kept, and one added by hand) and AI
                   (the model's settings behind the `ai` permission mode)
    ai-gateways/   the AI Gateways screen: one section for each gateway of
                   `local` with its models table, the add, edit and remove
                   dialogs, and the side panel of one model
    system/        the daemon-logs drawer and the log stream behind it
  test/            setup, fresh modules per file, render harness, DTO fixtures
                   and the browser stand-ins the suite shares
src-tauri/         the Tauri shell: the per-OS webview setup it needs before it
                   opens (`lib.rs`), `release_update` (`update.rs`),
                   `open_console` (`console.rs`), the terminal setting it reads
                   (`terminal.rs`) and the installed-CLI lookup (`cli.rs`)
```

Every screen renders under one header bar (`components/app-shell.tsx`).
The route's `handle.title` supplies its only `h1`. Use `PageHeader` for the
title tooltip, the screen's `filters` and its fixed `actions`. Put primary
buttons such as New and Add machine in `actions`. Use `PageHeaderFilters`
when a selected tab supplies the controls. Give each control a stable ID.
Set `active` for a filter whose value differs from its default.
Put no label beside a control. Name what a select filters in its choices
("All ranks", "Group by goal") and in its `aria-label`, and draw an on/off
control with `HeaderToggle` (`components/header-toggle.tsx`).
Put the tabs or the count of a screen in `PageHeaderLead`, which follows the
title. Give the tabs `HEADER_TABS`. A part of the screen, such as an editor,
adds its actions with `PageHeaderActions`. A labelled action that folds to its
icon is a `HeaderButton`. Do not add a body row that holds only tabs, a count or
Save and Discard (`desktop-app`, "No row of tabs alone in a body").

The header stays 3rem high. It measures the available space and the actual
control widths, including when a pinned inspector reduces that space.
When all controls fit, it shows them inline. Otherwise it reserves space
for one Filters button, keeps the controls that fit in order, and puts
the rest in that popover. The button counts only folded, active filters.
A control does not move while its own popup is open. Below 72rem of header,
the fixed controls hide their labels with `@max-[72rem]/header:`. Use the
same width for a new fixed control. Below 48rem, the header also tightens its
gaps and shows counts as badges on the icon buttons. The title must fit at
each width from 36rem up.
A screen mounted without the shell renders its controls in place. Use
`PageHeaderContext` in screen tests and real layout in browser tests.
See "Measure of the header space" and the requirements around it in
[`desktop-app`](../openspec/specs/desktop-app/spec.md).

`ui/src-tauri` is **excluded from the root cargo workspace** (see `exclude` in
the repository's `Cargo.toml`), so `cargo build --workspace` never builds the
desktop shell and the UI's dependency tree stays out of `Cargo.lock`.

Write an external link as a plain `<a href>`. The app-root handler
(`src/hooks/use-open-external-links.ts`) opens it through the opener plugin.
Do not use `window.open` or rely on `target="_blank"` alone: the Tauri
webview ignores it.

### Calling the daemon

```ts
import { api, qk, unwrap } from "@/api"

const task = useQuery({
  queryKey: qk.tasks.detail(host, taskId),
  queryFn: () => unwrap(api(host).GET("/v1/tasks/{id}", { params: { path: { id: taskId } } })),
})
```

`api(host)` is the typed client of one host. `local` is the settings daemon,
at the settings store's base URL. A named host is the settings daemon's
`GET /v1/hosts` row, reached at its endpoint only when that is `http://` or
`https://` and its `status` is `ready` (`src/api/hosts.ts`). A call to any
other host fails as a network error with the host's own `error`. The hosts
query (`qk.hosts.list()`, `useHosts()`) writes those addresses, and so does
the dispatcher on `host_updated`. A screen that is not host-aware yet passes
`"local"` explicitly.

A new read that reaches `git` or the forge, or reads a full list, goes into
`src/api/slow-reads.ts`, and its query passes `signal` to the call (`desktop-app`,
"Routes of the slow reads").

Paths, query parameters, bodies and responses are all typed from the generated
schema. `unwrap` returns the response body and throws an `ApiError` carrying the
daemon's `{error: {code, message, details}}` envelope — branch on `error.code`
(`task_not_found`, `illegal_transition`, …) rather than parsing messages.
`error.isNetworkError` is the "never reached the daemon" case.

`src/api/types.ts` holds only the schema aliases the app actually reads: it is
not a complete mapping of the document, and `npm run check:unused` fails on an
alias nothing imports. Add one when a screen needs it.

### Regenerating the API types

`src/api/schema.d.ts` is generated from the daemon's OpenAPI document by
[openapi-typescript](https://openapi-ts.dev). **Both it and the `openapi.json`
snapshot it was generated from are committed**, so nothing here needs a running
daemon to build. Regenerate whenever the daemon's API changes:

```sh
npm run gen:api                            # live daemon on 127.0.0.1:7676
npm run gen:api -- http://host:7676        # live daemon elsewhere
npm run gen:api -- ../some-spec-dump.json  # a spec dump on disk
```

and commit both files. `openapi.json` is the daemon's verbatim document; one
normalization happens on the script's own copy before generating: utoipa derives `operationId`
from the handler function name, so ids collide across tags (`goals::list` and
`tasks::list` are both `list`), and `scripts/gen-api.mjs` qualifies them with
their tag — `goals_list`, `tasks_list` — which is what the generated
`operations` map is keyed by. The `paths` types, which is what the client uses,
are unaffected.

## Conventions

### Query keys

Defined once in `src/api/query-keys.ts` and used through the `qk` helper — never
write a key literal. Every key is `[host, entity, "list" | "detail", ...]`,
the host first; below, the host is left out of each key for brevity:

```
["goals",        "list", filters]   ["goals",    "detail", id]
["goals",        "detail", id, "plan"]  (the last revision of the plan document)
["goals",        "detail", id, "plan", { revision }]  (one immutable revision of the plan document)
["tasks",        "list", filters]   ["tasks",    "detail", id]
["tasks",        "detail", id, "transitions" | "diff" | "tree" | "file" | "explanation"]
["tasks",        "detail", id, "diff" | "file", { path }]
["tasks",        "detail", id, "diff", "stat"]  (the counts of each changed file)
["tasks",        "detail", id, "farActivity"]  (activity from relayed worker session events)
["sessions",     "list", filters]   ["sessions", "detail", id]
["sessions",     "list", filters, "pages"]  (the pages of a list that the daemon filters)
["sessions",     "detail", id, "questions"]
["sessions",     "detail", id, "questions", { stamp }]
["sessions",     "detail", id, "pending-permission", { stamp }]
["sessions",     "detail", id, "login", { since }]
["sessions",     "detail", id, "files", { query }]
["sessions",     "detail", id, "permission-answer"]  (a mutation key)
["sessions",     "detail", id, "trajectory-item", itemId, { rev, raw }]
["sessions",     "detail", id, "trajectory-steps", turnId, { subagentId, steps }]
["hosts",        "list", {}]         (the app's hosts under "local")
["skills",       "list", filters]   ["skills",   "detail", name]
["workflows",    "list", {}]        ["workflows", "detail", name]
["workflows",    "parse", document]
["repositories", "list", filters]   ["repositories", "detail", id]
["agents",       "list", {}]        ["models",   "list", {}]
["models",       "ranking"]
["attention",    "list", {}]
["acp-agents",   "list", {}]
["agent-events", "list", filters]
["permissions",  "detail", "ai"]  ["forge",    "detail", "tunnel"]
["issues",       "list", repository, { assigned }]
["pull-requests", "list", filters]  ["pull-requests", "detail", id | "repository:number"]
["pull-requests", "search", { repo, q }]
["pull-requests", "comments", id]
["pull-requests", "detail", id, "diff" | "tree" | "file" | "explanation"]  ["pull-requests", "detail", id, "diff" | "file", { path }]
["learned-permissions", "list", filters] ["learned-permissions", "detail", id]
["dashboards",   "list", {}]       ["dashboards", "detail", name]
["ai-gateways",  "list", {}]       ["ai-gateways", "detail", name]
["ai-gateways",  "detail", name, "models"]
["ai-gateways",  "default-model"]
["remote-task-protocol", endpoint]  (the daemon identity behind a connection)
```

Every `qk` helper takes the host first: `qk.goals.lists(host)` invalidates
one host's goal lists and no other's, and `qk.host(host)` is one host's whole
cache. Ids are a daemon's own, so two hosts never share an entry.
`qk.hosts.list()` takes no host for the app's hosts, which are the settings
daemon's. `qk.hosts.list(host)` is what a named host's daemon lists
(`useDaemonHosts`), for a request that names one of its hosts.

`workflows.parse`, `pullRequests.search` and `pullRequests.comments` are the
keys outside the `list`/`detail` convention. The first two each cache one
derived read — a parsed document, a repository's matching requests — that is
neither a list nor a detail. The comments stay out of the request's detail
because each read asks the forge, and each move of a session invalidates the
detail.

`dashboards` is keyed by name rather than id, the same as `skills` and
`workflows`: `DashboardDto` carries no id of its own.

`permissions.ai()` and `forge.tunnel()` are the keys with no list beside
them: each is one settings row (`GET /v1/permissions/ai`,
`GET /v1/forge/tunnel`), not a collection.

Several keys have no `detail` beside their list: `agents`,
`models`, `acpAgents`, `agentEvents` and `issues` are each read whole or
filtered, with nothing the app opens on one id alone.

The pull-requests list, the task list and `qk.sessions.pages` are keys the daemon
pages: the cursor stays out of the key, because the pages of one filter are the
pages of one infinite query.

A sessions list has two forms. `qk.sessions.list` (`sessionsQueryOptions`) holds
all rows of its request as one array. The board and goal panel use
`attention=true` for their badges. The session panels also use this form.
`qk.sessions.pages` holds pages of 50, and each filter of its key
(`SessionPageFilters`) goes to `GET /v1/sessions`. Read it with `useSessionPages`
(`features/sessions/queries.ts`), which merges the hosts in one order and gives
the total of the daemons, the hosts whose next page failed (`pageErrors`) and
`retryPages`. It holds back a row that is older than the last page of a host with
pages left. When pages add no row, it reads three more on its own and then waits
for the reader. A new read of such a list takes its first page alone (`pages: 1`).
Its rows are blocks (`features/sessions/row-blocks.ts`): an event changes one or two
of them, and every other block stays the same array. Do not go through all the rows
in a render. Keep what you work out of a block in a `WeakMap` by the block. Both forms are under `qk.sessions.lists`. Put `MoreRows`
(`components/more-rows.tsx`) at the end of a list with pages, as `MoreTasks` does.

A task list holds short rows (`TaskRowDto`), newest first, 200 on a page. Read
it with `useTaskLists` (`features/tasks/queries.ts`), and read a field that the
row does not have from `taskQueryOptions`. Its `partial` names the hosts with
pages left: do not count their tasks or call their list empty. A view that hides
the work of ended goals passes `live`, so no page holds only hidden tasks. Put `MoreTasks`
at the end of a list, and call `useEveryTaskPage` only in a view that needs
every task (`desktop-app`, "Pages of a task list").

Sub-resources hang off their detail key: `["tasks", "detail", id, "transitions"]`,
`… "diff"`, `… "tree"`, `… "file"`; a read narrowed to one `path` adds `{ path }`
after its sub-resource, so the whole read's key reaches each one. Two consequences the event dispatcher
depends on: invalidating `qk.tasks.lists()` refetches every task list without
disturbing an open detail view, and invalidating a detail key also invalidates
that entity's sub-resources.

`src/api/queries.ts` holds what the features would otherwise each spell out:
`cacheRow` / `dropRow` (write the detail entry, refetch the lists),
`useRowAction` (a confirmed action, optimistic where the landing status is
knowable), each with the host it writes under, and `useHostLists` (one list
query per host, its rows tagged with `host`, one error per host that failed).
`useHostPages` is the same for a list the daemon pages: one infinite query per
host. A screen that reads the host pick runs `useHostLists` over
`useHostFilter()` (`src/hooks/use-host-filter.ts`).

Which host a screen reads follows who owns what it shows:

- The skills, workflows, learned permissions, AI settings and repositories are
  `local`'s and are pushed to every host (`hosts`). Their screens read and write
  `local`, and `components/local-note.tsx` says so on them. None of them shows a
  host's `HostDto.sync` state or problems. The host picker's drop down
  (`components/host-picker.tsx`) lists the sync problems, and the Hosts table
  shows the state as a pill (`HostSyncPill`) and the error as text. The
  repositories table reads `sync.missing_repositories` for its checkout marks
  alone. The AI tab has a card per host: `local`'s holds the settings, and
  another host's shows only its own state and choice.
- The Forge tabs read the selected hosts. A repository id is a host's own, so
  a repository filter and the hosts a request can be reviewed on go through
  the forge name (`features/forge/forge-hosts.ts`). `usePullRequestLists`
  merges one infinite query per host.
- The agents screen is both. A tab is one agent over every selected host, with
  `local` read beside them, because the agents' flags, ranks and availability are
  `local`'s and are pushed (`hosts`). `ModelTable` merges each model into one row
  (`features/models/merge-models.ts`): `local`'s `rank` and `enabled` where
  `local` lists the model, else the host's, with the Efforts and Hosts columns
  and a filter bar over the rows. The Rank and Available cells show values,
  and the row menu changes them. The checkboxes select rows for a bulk change. Every write — `PUT /v1/agents/{id}`, `/v1/models/enabled`,
  `/v1/models/rank` and `/v1/models/batch` — goes to `local`, even for an agent
  or a model only a remote host offers. Until `local` answers, the flags, the
  Rank and Available cells show a Skeleton and the row has no menu, never a host's value (`desktop-app`, "Skeleton until remote data resolves"). A model write patches every read host's
  `qk.models.list(host)` and refetches `local`'s alone; a host's list is read again when its sync ends. `RankingNote` shows `qk.models.ranking` of `local` beside Refresh, and the screen shows
  `LocalNote` and each host's ACP discovery status (`HostLabel` per host).
- The logs drawer carries a host select of its own, which defaults to the
  picker. The dashboards screen follows the picker alone. Its iframe takes `host=` and its
  datasources use `/v1/hosts/{host}/` of the settings daemon.

Show a host with `HostLabel` or `HostDot` (`desktop-app`, "Icon and name of a host"). Both draw
the icon in the host's colour. The tooltip and accessible label give the name.
Use `HostName` or `HostOption` wherever the name must also be visible, such as
the Hosts table, host pickers, host selects and errors. Keep names as text in
tooltips, accessible labels and toasts. Use `hostColor` (`lib/host-color.ts`)
for the colour and the `--host-<name>` tokens in `index.css` to draw it.
Load each Lucide icon on demand. The picker and the first custom icon share a
lazy index of names and loaders.

A list of hosts in a dialog, a drawer or a popover shows each host's load and
hold in one format (`desktop-app`, "One format of a host in a list"). Use `HostSelect`
(`components/host-select.tsx`) for a select over hosts, and `HostOption`
(`components/host-option.tsx`) for a list that is no select. Do not write a host
row by hand.

A row or a panel shows the icon only where `useRowsShowHost()` or
`usePanelShowsHost()` (`hooks/use-host-label.ts`) says so. `desktop-app`,
"Host on a row under All hosts" and the requirements after it, define when. The goals board and sessions screen also read
`useHostSelection()` (`hooks/use-host-filter.ts`). `HostCoverage` shows absent
hosts (`desktop-app`, "Hosts that a screen does not show").

### The event stream

`GET /v1/events/stream` is opened **once per reachable host** for the whole
app, by `EventStreamProvider`: `local`'s, and one for each named host that
`GET /v1/hosts` lists as reachable. Screens must not open their own
`EventSource`: they read the query cache and it stays live. Each stream
dispatches under its own host's keys, `dispatchDomainEvent(queryClient,
host, event)`. Only `local`'s stream writes `useStreamStore` and answers the
connection banner's Retry: the connection banner and status stay about
`local`. A named host's stream state and heartbeat go to `useHostStreamStore`,
which its row in the host picker and the Hosts screen's table read.

`src/events/dispatch.ts` is the only place events meet the cache. Events are fat
— each carries the full updated DTO — so for every kind the rule is the same:

- **patch the detail** with `setQueryData(qk.<entity>.detail(host, id), dto)`,
  so open detail screens update with no round trip;
- **invalidate the lists** with `qk.<entity>.lists(host)`, because list
  responses are filtered and paginated and cannot be patched blind.

The sessions lists and `task_updated` are the exceptions. Their lists are
large, and their rows move often while agents work. Their filters are fields
on the row itself, or the title of a session, so `patchSessionLists` (newest activity first) and
`patchTaskLists` (newest task first) write the event's row into each cached
list it belongs in, and take it out of each list whose filter it left.
`patchTaskLists` writes the short row (`taskRow`) on the loaded page that the
task's id belongs to (`patchTaskPages` in `src/api/task-rows.ts`), and leaves a
task of a page that is not loaded to that page. Session events also advance the
activity of loaded task rows. The client keeps a far task's relayed stamp for
the lifetime of its cache because the source daemon cannot supply it on a read.

`patchSessionLists` follows these rules (`desktop-app`, "Session event in the
cached sessions lists" and the requirements after it):

- `sessionBelongs` (`src/api/session-rows.ts`) applies each filter as the daemon
  does. Change it with the filters of `GET /v1/sessions`. A far session belongs
  only in a list of its goal or its task.
- `patchSessionPages` puts the row in the order of the daemon
  (`compareSessions`). The `end` of the last page is where the next page starts:
  a session after it is left to its page. The total moves with the filter.
- An event has no `title`. It comes from a cached list, else from the cached
  task, goal or pull request. After a read it comes from the answer.
- A list in a read takes the events after the read ends (`afterSessionRead`).
  Never start a read for an event: with agents at work it would not end.
  `totalAfterRead` says which total holds then.
- A patch splits a page of more than 100 rows and joins a short one to the next.
  `pages` is not what was read: count `pageParams` for that.
- `heldRow` finds a row of a cached list by an index, and the order finds its place
  by halves (`firstPlace` in `src/lib/first-place.ts`). The index moves on to the list
  that a patch or a new page makes: ask the older list first. Do not go through a
  list, its pages or its blocks for each event.
- An action on a session writes its answer with `cacheSession`, not `cacheRow`: a
  new read would take the reader back to the first page. A kill writes `exited` with
  it before the answer. Never write only the detail of a session: the lists then
  cannot tell what it was, and their totals go wrong.
- The patch writes the data alone, with `query.setState`, and keeps each other
  row the same object. So the error of a failed page stays, and a memoized row is
  not drawn again. Give a row of the Sessions screen the session itself and plain
  values, and no new object or function.

| event | effect |
|---|---|
| `goal_created` | patch `goals.detail`, invalidate `goals.lists` |
| `goal_updated` | patch `goals.detail`, invalidate `goals.lists`; a completed or cancelled goal also invalidates the `live` entry of `tasks.lists`, which leaves out its tasks |
| `goal_deleted` | remove `goals.detail`, invalidate `goals.lists`, every task and session key, and `attention.lists` |
| `plan_document_updated` | write the document into `goals.plan`, unless a newer revision is there; a read under way is started again instead |
| `task_created` | patch `tasks.detail`, invalidate `tasks.lists` |
| `task_updated` | patch `tasks.detail`, patch the short row into the loaded pages of every cached `tasks.lists` entry it belongs in (the `live` entry takes no task whose cached `goals.detail` is completed or cancelled, and a subtask only while the cached task with no parent of its tree has not ended; refetch one in a read or marked stale), invalidate `attention.lists`; the end of a task with no parent, and a new start of an ended one that has subtasks, also invalidates the `live` entries, which leave out its subtasks; a transition on the event also invalidates `tasks.transitions`, `tasks.diff`, `tasks.tree` and `tasks.file` — a transition can be the task landing, and the diff answers for the merge commit once there is one |
| `task_deleted` | `dropTask`: remove `tasks.detail`, invalidate `tasks.lists`, `goals.lists`, every session key and `attention.lists` |
| `task_branch_updated` | invalidate `tasks.diff`, `tasks.tree` and `tasks.file` for the task — a commit in the author's worktree, with nothing about the task row itself changed |
| `explanation_updated` | write the explanation into `tasks.explanation` or `pullRequests.explanation` of its subject; a read under way is started again instead |
| `message_sent` | nothing: no view reads a message |
| `session_created` | patch `sessions.detail` and every cached `sessions.lists` entry the row belongs in. A read under way takes the patch when it ends. Advance the task's activity in loaded task pages and keep its relayed stamp in `tasks.farActivity` when it runs on a worker. A session carrying a `pull_request_id` also invalidates that request's `pullRequests.detail` and `pullRequests.lists`, excluding answered trees, stats, diffs and files. |
| `session_updated` | patch session and task rows as on `session_created` and invalidate `attention.lists`. Invalidate the same pull request keys. For a relayed worker session, also invalidate the `agentEvents` list of that session. |
| `agent_event` | invalidate `agentEvents.lists` |
| `skill_created`, `skill_updated` | patch `skills.detail`, invalidate `skills.lists` |
| `skill_deleted` | remove `skills.detail`, invalidate `skills.lists` |
| `workflow_created`, `workflow_updated` | patch `workflows.detail`, invalidate `workflows.lists` |
| `workflow_deleted` | remove `workflows.detail`, invalidate `workflows.lists` |
| `repository_created` | patch `repositories.detail`, invalidate `repositories.lists` |
| `repository_updated` | the same, plus every goal key — each goal carries its repository inline — every task key — a task with no named base has the base of its repository — and `attention.lists`, a forge fetch error being a configuration recovery item's own evidence |
| `repository_deleted` | remove `repositories.detail`, invalidate `repositories.lists` and `attention.lists` |
| `ai_permissions_updated` | patch `permissions.ai()` whole — the one settings row, no list beside it |
| `forge_settings_updated` | patch `forge.tunnel()` whole — the tunnel switch and state, no list beside it |
| `pull_requests_changed` | invalidate every `pullRequests` key but an answered tree, stat, diff or file — requests are read live off the forge, so the event carries none. The Changes tab reads those again when it opens and when the head or the base moves |
| `issues_changed` | invalidate `issues.ofRepository(id)` — both assignment filters of the repository whose open issues moved; issues are read off the forge, so the event carries none |
| `learned_permission_created`, `learned_permission_updated` | patch `learnedPermissions.detail`, invalidate `learnedPermissions.lists` |
| `learned_permission_deleted` | remove `learnedPermissions.detail`, invalidate `learnedPermissions.lists` |
| `dashboard_created`, `dashboard_updated` | patch `dashboards.detail`, invalidate `dashboards.lists` |
| `dashboard_deleted` | remove `dashboards.detail`, invalidate `dashboards.lists` |
| `acp_agent_updated` | patch the agent into `acpAgents.list` (refetch one whose read is under way; drop one `not_installed` with no `index_version`); with no `operation`, also invalidate `agents.lists` and `models.lists` |
| `decision_model_updated` | patch `aiGateways.defaultModel(host)` with the gateway and model pair |
| `model_ranking_updated` | patch `models.ranking(host)` whole, and invalidate `models.lists`: each answer stores a rank |
| `ai_gateway_updated` | patch `aiGateways.detail`, invalidate `aiGateways.lists`, `aiGateways.models`, `models.lists` and `permissions.ai()`, whose state is what the gateway answers |
| `ai_gateway_deleted` | remove `aiGateways.detail` with its models, invalidate `aiGateways.lists`, `models.lists` and `permissions.ai()` |
| `host_updated` | from `local`'s stream: add or replace the row in `hosts.list()`, point `api(host)` at the new address, and invalidate `qk.host(name)` when the host came up or moved. Where its `sync.last_in_sync_at` moved, also invalidate `models.lists` of that host: the push of `local`'s ranks and switches landed. From a named host's stream: add or replace the row in a cached `hosts.list(host)`, and leave `api(host)` as it is |
| `host_deleted` | from `local`'s stream: remove the row from `hosts.list()`, close its stream through the host provider, and drop `qk.host(name)`. From a named host's stream: remove the row from a cached `hosts.list(host)` only |

`dashboard_deleted` and `ai_gateway_deleted` are fat, like their own
`*_updated`: each carries the whole DTO rather than the generic `DeletedDto`.
A dashboard and a gateway have no id for `DeletedDto.id` to carry, only
`name`, which the whole DTO already has.

The daemon has **no replay**: anything that happened while the stream was down
is gone. So a reconnect — any open that follows a gap, a first connection that
only came up after failed attempts included — and the daemon's `resync`
control event (sent just before it hangs up on a client that fell behind)
invalidate *everything* of that stream's host, `qk.host(host)`
(`src/events/stream.test.ts` pins both). Reconnection
itself — capped exponential backoff with jitter — is
`src/events/reconnecting-stream.ts`, shared with the daemon-log stream and a
session's trajectory stream; `DomainEventStream` adds the
protocol and publishes its state through `useStreamStore`.

An `EventSource` can sit `OPEN` with no `error` while the daemon is gone, so
the stream keeps the one timer the client has: an **idle budget**, re-armed by
every frame including the daemon's own `heartbeat` (sent on open and every 15
idle seconds), that calls `forceReconnect` after 2.5 missed beats. The Retry
button in the connection banner makes the same call by hand.

The heartbeat is also who the UI is talking to: `useStreamStore` keeps what the
last one said, and that is where the footer's daemon version and uptime come
from — a changed `started_at` is a daemon that restarted.

`src/events/stream.ts` declares the event kinds as a total record over the
generated `DomainEventKind`, and `dispatchDomainEvent` ends in a `never`
exhaustiveness check — a new event kind in the daemon fails to compile in both
places until it is handled.

### The session console

A session's console is drawn by the app, in React, from the daemon's
trajectory (`trajectory`), in the layout and the blocks of the terminal console
(`sessions-terminals-and-logs`; `desktop-app`, "Layout and blocks of the turn
console"). From top to bottom it has the header, the transcript, the strip of subagent links, the
plan line, the input and two status rows, and only the transcript scrolls.
The daemon folds the events, so write no fold of events here. The session
view mounts it in the session panel, a task, a goal and a pull request, with
no switch and no URL parameter. It lives in
`src/features/sessions/trajectory/`, with the parts it shares in
`src/features/sessions/console/`:

- `trajectory-stream.ts` reads `GET /v1/sessions/{id}/trajectory/stream`, a
  `ReconnectingEventStream`: a `snapshot`, then an `update` per revision.
- `store.ts` is the pure state. `applySnapshot` replaces it and
  `applyUpdate` applies the ops of one revision by id. It also keeps the step
  pages of an open fold, the prompts sent that no turn holds yet, the turns
  that took a queued prompt, so each echo takes one prompt once, and the
  cursor of the history read whole: `shownTurns` is what the reader sees.
  `children` holds the live steps of the subagents' lanes, which no turn
  holds, for a subagent tab.
- `turn-view.tsx` draws a turn: the divider, the seat brief as one folded
  row, the prompt, the messages and the questions whole in turn order with
  each run between them as one handle, the steps of a run, a pending
  permission's picker under the row of its call, and the turn's `attention`
  and `notices`. A turn with no segments splits its steps at each message
  and question (`run-summary.ts`), and one row reads the steps it does not
  hold. `run-summary.ts` also says what a run did, as the terminal's run
  handle does. Each block that the terminal's cursor selects has one stable
  key, `data-item` (`prompt:`, `brief:`, `message:`, `question:`,
  `permission:`, `run:`, `step:`, `group:`, `notice:`, `plan:`). The console
  reads no page of steps to find a notice.
- `permission-block.tsx` draws the picker of a pending permission, and
  `question-message.tsx` a question: each open one holds its form, and one
  that is over folds to one row. A click or the focus in an open question
  makes it live, and the first click on a choice also picks it.
- `live-request.ts` names the live request, the one that takes the answer
  keys: the oldest pending permission, else the oldest open question,
  unless a click made another one live. `trajectory-console.tsx` applies the
  guards of "First answer key of a hidden permission"
  (`sessions-terminals-and-logs`) to a click and a key on it. While it is out of
  view, `status-slot.tsx` shows the waiting row in status row 1, under the
  input: it covers no transcript row and moves none. `REQUEST_OPTIONS` names
  the options of the open requests, and no button of the transcript region
  shows over one. Change the answer path only with a test for each guard: a
  wrong answer can allow a call.
- `run-order.ts` holds the order of a turn's steps: `mergeInOrder` joins lists
  that each keep the daemon's order, and `runSteps` cuts a run from them by its
  first step and its `before` cursor. Compare no step ids as text there or in
  `turn-view.tsx`: a message step id, `<id>:output:<n>`, does not sort by time.
- `step-detail.tsx` draws a step: its row (`step-row.tsx`), and the detail
  that the row opens in place, by the step's kind, from the detail route
  (`desktop-app`, "Step detail under its row"). It reads a call's detail again at each new
  `detail_rev`, and with `raw=true` only behind `Raw`. `content-blocks.tsx`
  draws the content blocks that are not text. A subagent's row opens its tab
  through `lane-context.ts`. `status-slot.tsx` and `find-slot.tsx` are the
  mount points of the two status rows and the find control.
- `transcript-box.tsx` is one tab of the transcript region: a scroll box and
  its `TranscriptScroll`, under a transcript key of its own. The main
  transcript is one, and `lane-transcript.tsx` makes one for each subagent
  that a link of `subagent-strip.tsx`, or the subagent's row, opened. A
  hidden tab stays drawn and lets its box go, and puts its place back when
  it shows.
  The route answers `?subagent=<id>` with the main turn's header around the
  lane's steps (`trajectory`): `laneTurn` gives each turn the lane and drops the main
  header's prompt, answer, attention and notices. Write a lane fixture in that
  envelope, with the main lane in its header.
  `Jump to latest` does not show while its corner lies over an option of
  an open request, so a click there goes to the option.
  `drag-guard.ts` makes a drag in the box no click: a press and a release
  more than 4 CSS pixels apart, or a release that leaves text selected,
  answers no option and opens no head row.
- `step-row.tsx` draws a step row and the group row of consecutive read and
  search calls. `step-groups.ts` holds the group rule, which the terminal
  console shares (`sessions-terminals-and-logs`, "Group of read and search
  steps"), and `step-icons.tsx` the state and kind
  icons. A state takes the board's icon and colour
  (`desktop-app`, "Icon and colour of a step state").
- `plan.tsx` draws a plan line and its checklist, and `notices.tsx` the
  warning and compaction lines and the mark of an answered permission.
- `trajectory-console.tsx` holds the pane: the stream, the regions, the tabs,
  the live request, the keys and the composer. `transcript-scroll.ts` moves
  the transcript (`desktop-app`, "One writer of the transcript scroll offset"). It is the only code
  that writes the offset of a transcript box and the only owner of the
  follow state; call its operations, never the box's `scrollTop`: `follow`
  with its cause, `hold` the head of a block that opens or closes, `reveal`
  a block, `page` by one view height, `noteOutput` for the agent's output,
  `state` and `subscribe`. The view follows the end, or holds the deepest
  block with a key at its top edge at its offset. It measures on each change
  of the rows (a `MutationObserver`) and each resize, before the frame
  paints. Only the reader's input stops or starts the follow: a wheel turn
  or a key up stops it before the box moves, as its wheel listener is not
  passive. A move with no input of the reader changes no follow state: in
  follow the end comes back. A press or a touch on the box makes a move the
  reader's while it lasts. For 500 ms after it, a wheel turn or a scroll key
  grants a move in its own direction only; `Tab` into the box, and a touch
  or a press that moved more than 4 px or under which the box moved, grant
  either direction. A plain click and a tap grant nothing. A native touch scroll cancels its pointer, so
  the module follows the touch events, not the pointer. `New output` comes from the
  stream's updates, never from measured pixels. The place of each transcript
  key stays in `console-view-state.ts`. WKWebView has no CSS scroll
  anchoring, so do not rely on `overflow-anchor`. The UI takes no scroll
  library and no virtual list library.
- The browser tests of the scroll are `trajectory/transcript-follow`,
  `transcript-hold`, `transcript-restore` and `transcript-requests`
  (`.browser.test.tsx`); the last holds the scroll around a question and a
  permission. `request-clicks.browser.test.tsx` proves the first click on an
  option of an open request and the place of the waiting row. They move
  the view with real input: the wheel (`turnWheel`), keys, and the mouse
  through the `pointer` command of `vitest.browser.config.ts` (`pointer`,
  `clickAt`, `clickOn`, `dragScrollBar` and `dragOver` in
  `src/test/browser-console.tsx`), and
  native touch through its `touch` command (`touchDrag`), in Chromium alone. The
  headless browsers draw no scroll bar, so `dragScrollBar` presses and
  releases the real mouse on the edge of the box and moves the box between
  the two. A bare write of `scrollTop` in a test is the box's own move.
  `mountDocked` mounts the console in the real height chain of the session
  panel. A green browser test is not proof of the Tauri window
  (`desktop-app`, "Primary surface of the app"):
  check a scroll change there too.
- `row-folds.ts` keeps the open groups, step details and folded questions in
  the view state, so a row that moves between lists, or a pane mounted again,
  keeps them.

The parts in `console/` are:

- `console-view-state.ts` retains, in memory and per host and session (`local`
  also per daemon address), what a console keeps while it is off screen: the
  draft, the scroll position and the row at the top, whether it follows,
  the folds of turns, runs, briefs, prompts, plans, groups and step details,
  the steps each open run read, the refused prompts, the answer of a
  permission on its way, and each permission the session showed. Write to it through
  `updateViewState`; a pane mounted again reads it back, so expand, collapse
  and a change of tab, which each mount a new pane, keep them.
- `composer.tsx` is the composer row (the input box, suggestions and
  the send button, whose menu holds Queue, send now and Stop during a turn),
  and `composer-menu.tsx` the plus menu: Attach image, the mode and the
  options (`trajectory/session-settings.tsx`), the session actions and the
  agent's commands. The row has those two buttons: put a new action in one of
  the two menus. Switch and Resume are `SwitchSessionDialog` and
  `useResumeAction` from `../session-actions.tsx`, the same ones the session
  panel uses.
- `status.tsx` draws the two status rows (`StatusRow` and `FactRow`, which
  drop whole facts in rank order), the stream and history lines and a failed
  send. `blocks.tsx` draws the message blocks and the prompt box.
  `transcript-find.tsx` is the find control.
- `form-card.tsx` draws the form of a question the agent asks with its own
  tool (an ACP form elicitation), in the message of each open question.
  `form-questions.ts` reads its schema, lists the open questions with
  `GET /v1/sessions/{id}/questions`, and posts to
  `POST /v1/sessions/{id}/questions/{question_id}/answer`. An attention block
  draws the same `FormCard` for each open question of any form shape, and
  reads the list under the `{ stamp }` key, which moves with the host's
  attention list.

A prompt and a permission pick both post `{"text"}` to
`POST /v1/sessions/{id}/console/input`. A cancel posts
`POST /v1/sessions/{id}/console/cancel` with no body. A failed post is kept in
the console with Retry and Edit. The UI reads a session through the trajectory
routes alone.

Escape inside the console cancels a running turn and never reaches the pane
or the modal; in a subagent tab it shows main instead, and in the transcript
zone it gives the keys back to the input. ⌘Escape moves the
keyboard to the panel's Close button or the modal's Collapse button. Ctrl-O
has no handler in the browser and desktop console.

The console has the terminal's keys in the form a browser gives them
(`desktop-app`, "Two key zones of the console"). The pane claims them on its own element, so the
shell's chords never hear them:

- `console-keys.ts` lists every key by zone, and `keys-overlay.tsx` draws the
  list that `?` and the `? keys` label of status row 1 open. `SHORTCUT_HELP`
  adds the same rows, with their zone, after the app's chords, and the cheat
  sheet draws one heading for each zone. `ui/README.md` holds the same rows
  in the same order, and `console-keys-docs.test.ts` fails when they differ.
  Change a key in `console-keys.ts` and in `ui/README.md`.
- `use-transcript-cursor.ts` and `transcript-cursor.ts` move the cursor over
  the `data-item` keys of the tab that shows, mark it with `data-cursor`, and
  show its item through the scroll's `reveal`. `item-text.ts` gives the
  source text that `y` copies.
- `prompt-history.ts` holds the prompt history of the input and the caret
  rows that decide when Up and Down leave the box's rows.
- `side-diff.tsx` draws an edit side by side on a pane at least 48rem wide;
  a narrower pane keeps `DiffEditor`. `content-blocks.tsx` opens an image at
  full size in a dialog.

The browser tests of these keys are in
`trajectory/console-keys.browser.test.tsx`.

The shared parts of `console/` keep their own look. Where one draws a fixed
colour, the console recolours it on a wrapper, as
`[&_.text-purple-500]:text-question-fg` does for the question form. The tests
build turns and steps with `src/test/trajectory.ts`, drive the console
through the `EventSource` stand-in in `src/test/event-source.ts`, and
`drawnColours` in `src/test/colours.ts` finds a fixed colour that is drawn and
not recoloured. The browser tests of the layout, the tabs and the answer
guards that need real geometry are in
`trajectory/console-layout.browser.test.tsx`, `console-tabs.browser.test.tsx`
and `console-answers.browser.test.tsx`. While a permission waits, the
daemon takes any input as its answer, so the console sends no text then.

### Routes

Every route is in `src/routes/router.tsx`, and that is where a screen is added.
There is no per-feature route file: there are a handful of routes, half of them
one line, and a file that mounted one said less about its feature than the line
it held. What the header calls a screen rides on the route's own `handle`.

Screens with URLs of their own — `#/goals`, `#/sessions`, `#/skills`,
`#/workflows`, `#/agents`, `#/hosts`, `#/permissions`, `#/repositories`, `#/dashboards`,
and the Forge screen's two tabs, `#/forge/pull-requests` and `#/forge/issues`
(`#/forge` opens the first) — and `#/` redirects onto the board. `#/models`
redirects onto `#/agents`, which folded the model catalog in; `#/tasks`
redirects the same way onto the board. The Dashboards screen is
`src/routes/dashboards.tsx`: a picker and a Reset action over `GET /v1/dashboards`
(`src/features/dashboard/queries.ts`), and an iframe over the `ui/dashboard`
package's own build (or, in development, its own dev server — see "The
dashboard package"), which renders the picked Perses dashboard.
Goals, tasks and sessions have no pages: their details occupy one **floating pane** driven by
search params (`?goal=` on the board, `?task=` over any screen, `?session=` for
a session's own panel, `?tab=sessions&session=` for a session inside a goal's or
a task's panel, `?pr=` for a pull request's panel, `?host=` beside any of
those four for the host the entity lives on, `?skill=` and `?workflow=`
for the selected row on their own screens, `?focus=` for a control a link asks
the panel it opens to hand the keyboard to), which `src/components/detail-panels.tsx`
reads. The old `#/goals/:goalId` and `#/tasks/:taskId` deep links survive as
redirects onto the board with the panel open.

The pane defaults to an overlay. Explicit pinning reserves its width through
`InspectorLayoutContext` in the shell without moving or remounting its content.
Pinned mode removes the scrim and Tab trap; nested dialogs remain modal.

Keep these pin rules (`desktop-app`). Each test path is under `src/`.

- Keep the pin in the shell, in `InspectorLayoutContext`. Store it with
  `useInspectorPin` (`components/inspector-prefs.ts`). Clear it from the Unpin
  control only, never on a close
  (`components/pinned-navigation.test.tsx::closes a carried panel in place, and
  opens the next one pinned`, `::opens the next pane as an overlay once the user
  unpins`, `::keeps the pin, and its removal, across an app restart`).
- Move focus to the pane only when it leaves the split layout. A pane that
  opens narrow with the pin on keeps its opener
  (`components/pinned-navigation.test.tsx::returns focus to the opener of a pane
  opened in a narrow window with the pin on`).
- Build a link that keeps a pinned panel with `carriedPanelSearch`. The sidebar
  and the Forge tabs use it (`components/pinned-navigation.test.tsx::carries a
  pinned goal panel to every entry of the sidebar`, `::carries a pinned task
  panel to each screen the sidebar opens, on the same tab`).
- Return each panel bare from `DetailPanels`, so a carried one stays mounted
  (`components/pinned-navigation.test.tsx::keeps a console draft and the
  focus-return target of a pinned session panel`).
- Read the open panel with `shownPanel`, not with a param name of your own
  (`routes/paths.test.ts::reads no panel from the sessions screen's filters`,
  `features/command-palette/command-palette.test.tsx::acts on the goal and the
  task of a panel carried onto the sessions screen`).
- Send a `?goal=` link from another screen to the board, also with the pin on.
  Keep it there only where a pinned goal pane is open, or the pane already
  holds that goal (`components/pinned-navigation.test.tsx::keeps a pinned
  goal panel open on every screen, and keeps it there once unpinned`, `::still
  sends an unpinned goal link followed from another screen to the board`,
  `::sends a goal link to the board when no pane is open, with the pin on`,
  `::sends a goal link followed beside a pinned %s pane to the board`).
- Rewrite the entry on close where it was pushed over a pinned pane
  (`useCloseOutright`; `components/pinned-navigation.test.tsx::still closes a
  carried panel in place once it is unpinned`,
  `routes/panel-history.test.ts::rewrites the entry in place where the one behind
  holds a panel too`).
- Give a screen's own tab a param other than `?tab=`, which is a panel's. The
  Permissions screen uses `?section=`
  (`components/pinned-navigation.test.tsx::keeps a carried panel's tab apart from
  the Permissions screen's tab`).

The pane floats over the screen at the window's right edge by default, so `<main>` keeps
its full width and layout behind it; the shell mounts `DetailPanels` outside
its row, and a scrim's click closes it the same as the close button does. See
`desktop-app` for the exact width range, defaults and motion a change
here must keep. `PanelSheet` owns close decisions and focus return, over
`ui/docked-pane.tsx`, and opens a panel on its own first control, never on
Pin, Expand or Close (`[data-pane-control]`). `PanelHeader` draws those three at
the end of its title row, with Close last in tab order. Do not add a row for
them. The pane holds one panel at a time: a task opened from a goal
replaces the goal's panel rather than stacking on it, carrying a breadcrumb
back that reopens the goal in its place, and session drill-downs replace the
panel outright, header and tabs included. Escape within the pane closes it
outright — never back to a goal a task replaced — and does nothing on the
board; modal portals own their own Escape. Keep `ui/sheet.tsx` for modal
drawers, the learned-permission detail and the AI gateway model detail.

**The sessions screen is the one exception**, and the only place a param means
two things: there `?goal=` and `?task=` are what the *list* is narrowed to — the
daemon's own filters on `GET /v1/sessions`, shown as a chip above the table —
so `#/sessions?goal=<id>` is every agent that has run for one goal rather than
a redirect to that goal's panel. Nothing but the session panel opens over that
screen from its own params, and the Context column links to those filters
instead of to a panel; the work itself is one step further on, from the session
panel's own Goal and Task links. See `src/features/sessions/filters.ts`.

A pinned goal or task panel that the sidebar carries there also shows. Name it
with `?panel_goal=` or `?panel_task=`, which filter nothing
(`components/pinned-navigation.test.tsx::shows a carried goal panel on Sessions
without filtering the list by it`, `routes/paths.test.ts::names a goal or task
panel apart from the sessions screen's filters, both ways`). Keep the filter
links as they are (`components/pinned-navigation.test.tsx::narrows Sessions by
the filter in its own link, opening no panel`). Open a task from there with
`taskPanelFrom`
(`features/goals/goal-panel-carried.test.tsx::opens a task made in a goal panel
on Sessions on the board, filtering nothing`). Close such a panel as `carried`,
which leaves the filters (`routes/panel-history.test.ts::takes a panel off the
sessions screen and leaves its filters`).

That exception is why the helpers that open a panel take the screen they are
opened **from**: `taskPanelFrom(pathname, …)` lands on the board from the
sessions screen, where `?task=` would otherwise narrow the list instead of
opening what was picked, and `sessionPanelFrom` leaves that screen's `?goal=`
and `?task=` alone where every other screen has them cleared away. Everything
built on them — `sessionTerminalFrom`, `taskSessionPanelFrom`, and
`attentionTarget` above all — inherits the rule, so the attention list answers
correctly from every screen it is carried onto.

Link with the helpers in `src/routes/paths.ts` (`paths.goal`, `taskPanelFrom`,
`sessionPanelFrom`, `usePanelSessionTo`, `usePanelSessionNavigation`, …) rather
than hand-written paths, so a panel opened from a list keeps the screen and
the filters behind it. Each helper that opens a panel takes the host last, and
writes `?host=` for a named host only: a link without `?host=` resolves to
`local` (`hostOf`). Closing a panel drops its `?host=` with it.

`DetailPanels` hands the `?host=` to `TaskPanel` and `SessionPanel`. A component
inside the task panel reads it with `usePanelHost()`; the session detail view,
console and actions take a `host` prop. A console opens its stream at
`hostBaseUrl(host)` and posts input, cancel and answers with `api(host)`. The
sessions screen reads the picked hosts with `useSessionPages`, or the host of its
goal or task chip alone. The palette reads its sessions with
`usePaletteSessions`, and both read tasks with `useTaskLists`; the palette's
skills, workflows and repositories stay `local`.

A **hash router** is used on purpose: in a packaged build the frontend is served
straight off Tauri's asset protocol with no history fallback, so a reload on a
deep link has to resolve client-side.

### Keyboard

Chords are bound once, by the shell, in `src/hooks/use-global-shortcuts.ts` —
`window`, bubble phase, skipped when the keystroke was already handled or is
going into a text field, an editor, or a session console's input box. The typed
chords are skipped inside a dialog or a menu too, where a bare letter belongs
to whatever is on top. `Escape` is deliberately *not* bound:
it belongs to whatever is on top. `PanelSheet` handles it inside the docked
pane, and Base UI handles it inside dialogs. A global handler would close
two layers at once.

`?` is the one typed chord `isBareKey` cannot guard, since Shift is how the
character is typed on most layouts: `matchesHelpKey` matches the character the
keyboard produced instead. It opens `src/components/keyboard-shortcuts-dialog.tsx`,
whose rows are `SHORTCUT_HELP` — built from `SCREEN_SHORTCUTS` and the other
chords the shell binds, in the order it declares them, so the sheet cannot
fall behind them. `ui/README.md`'s keyboard table is kept by hand: match it to
`SHORTCUT_HELP`, row for row, in the same order, when a chord changes.
"Keyboard shortcuts" in the palette opens the same sheet.

The New dialog (`src/features/new/new-dialog.tsx`) binds ⌘1, ⌘2 and ⌘3 itself,
while it is the top dialog: the shell's chords do not fire over a dialog. Their
rows in `SHORTCUT_HELP` come from `NEW_KIND_SHORTCUTS`.

Never write a filled value of the New dialog into its edits. A value that is
derived stays valid when a list, the host or the kind changes, and an untouched
dialog closes with no question (`desktop-app`, "Edits through a change of kind").

The palette (`src/features/command-palette/`) leads with **Needs attention** —
the attention list's own rows (`features/goals/attention.ts`), which decide
where a pick lands through the same `attentionTarget` the strip and the alerts
ask, so a prompt opens the console it is waiting in and anything else opens
wherever it is otherwise read — and then the actions, including the ones that only
exist for what the screen underneath has open: a new task in the goal whose
panel is up, beside New session, New task and New goal, `ariadne attach <id>` for the task or session that is. It searches
the goal, task and skill lists that are **already in the query
cache** — the same keys their own screens read, fetched only while it is open,
and every page of the task lists once a search is typed. It never reads every
session: `palette-sessions.ts` reads one page of the newest from each host and,
after a pause in the typing, one page that the daemon matches by title
(`desktop-app`, "Session search of the command palette"). Its rows
navigate through `src/routes/paths.ts`, so a task opens on whatever screen it was opened over, replacing a goal already open there. Two
notes on the matching, both in `score.ts`:

- ulids live in an entry's `keywords`, matched literally, never fuzzily: 26
  characters of random letters answer to almost any subsequence query, so
  leaving them in the scored text let `orchestrator` find a task called
  "Keyboard support";
- cmdk sorts the rows *inside* a group and leaves the groups where they were
  written, so the palette orders the groups itself, by their best match.

### Code highlighting

`CodeBlock` (`src/components/code-block.tsx`) is the one entry point for code
in the console and the Markdown renderer. `src/lib/highlight.ts` holds the
highlighter it calls:

- `knownLanguage`, `languageLabel` and `languageForPath` resolve a fence's
  name or a file's extension through `@codemirror/language-data`. A small
  alias table adds names the data does not have (`console`, `golang`,
  `jsonc`), and `text`-like fences stay plain.
- `loadGrammar` loads a language's CodeMirror grammar, a chunk of its own,
  the first time a block shows that language. Until it loads, the block
  shows plain text.
- `highlight` parses the text with the grammar and splits it by
  `@lezer/highlight`'s `highlightTree` into runs classed by the styles it
  is given. It mounts the styles' CSS with `style-mod`, as an editor view
  does.

`src/lib/highlight-style.ts` holds `HIGHLIGHT_STYLES`, the one colour scheme:
the light and dark highlight styles of both the task diff viewer
(`src/features/tasks/diff-editor.tsx`) and `CodeBlock`. Change the colours
there, so the two keep one colour scheme.

`CodeBlock` keeps the newest highlighted texts in a small cache, keyed by
language, theme and text, so the console does not parse a text again on a
render or a remount. A diff keeps its line tints and is not parsed.

### UI components

Build each header and each facts block from the shared parts (`desktop-app`, "One
layout and action model for each header" and "One design of the facts blocks").
Each path is under `src/components/`.

| Part | Use |
| --- | --- |
| `HeaderActions` (`header-actions.tsx`) | The actions of a panel, a section, a card or a screen header. In a panel of the pane, mark no action `primary`: each one goes in the menu. In another header, mark at most two. Mark each destructive one `destructive`: it goes in the menu. Pass `controlRef` to the `finalFocus` of the dialog an action opens. Use `size="icon"` in the screen header alone. |
| `PanelHeader` (`panel-header.tsx`) | The header of a panel in the pane: the breadcrumb with the ancestor alone, the title, the menu (`actions`) and the frame controls. Add no other icon to its title row. |
| `PaneTabsList` (`pane-tabs.tsx`) | The tabs of a panel. They stay in view while the body scrolls. |
| `OverlayHeader` (`ui/overlay-header.tsx`) | The header of each sheet and each dialog, with its Close. Put a control of the header in `actions`. `DialogContent` and `SheetContent` draw no Close. |
| `EditorActions` (`editor-actions.tsx`) | Save, Discard and the overflow menu of a document editor, in the screen header. |
| `HEADER_TITLE` (`title-style.ts`) | The style of a screen, pane, sheet or dialog title. The parts above set it. |
| `FactList`, `Fact` (`fact-list.tsx`) | The facts block of a panel or a sheet (`desktop-app`, "One design of the facts blocks"). It has one design: pass no class, size or column count. Leave out a fact with no value, and draw no dash; a zero is a value. Set `wide` on a path, a branch, a key or a list, and pass each free text as `text`: over 40 characters it takes the full width. Draw an identifier and a path with `CopyableId`, a branch with `BranchValue` and a commit with `CommitValue` (`git-value.tsx`), a pull request with `PrLink`, a model with `ModelPin`, and give another link `FACT_LINK`. |
| `SectionTitle` (`section-title.tsx`) | Each `h2` to `h4` inside a screen, a pane or a dialog. A bare heading fails `section-title.test.ts`. |

In a test, open an overflow menu with `headerMenuItem` (`src/test/header-menu.ts`).

Use `DataTable` in `src/components/data-table.tsx` for every application
table and `RowMenu` in `src/components/row-menu.tsx` for its row actions.
The table supplies the frame, typography, cell spacing, row hover and list
states. Choose folding or horizontal scrolling for the available space.
Omit the last column's heading to give it the screen-reader label **Actions**.
Put all row actions inside the menu, name the row in its trigger, and use the
trigger ref as the final focus target for dialogs opened from the menu.
Learned permissions, agent models and both sessions tables use horizontal
scrolling with `pinnedEnd`. The two Forge tables, Repositories, Hosts and
the models of an AI gateway use `fold`. Draw a fact of a row there with
`FactPill` (`src/components/fact-pill.tsx`), which names the fact and its value
for a screen reader and in its hint. Put `PillWord`
(`features/forge/forge-table.tsx`) before a pill that no column heading names.
A gateway section folds from the chevron in its header. An interactive detail
row uses `OpenTableRow` for pointer, Enter and Space, and its first menu item
is **Open**. A model's Rank and Available cells show values. Its menu changes
availability or opens the Rank submenu, and the select-all checkbox, row
checkboxes and bulk actions keep their places.
The Sessions screen gives its rows as `blocks`: `WindowBody` (`src/components/window-body.tsx`)
mounts only the rows near the window and the row that last had the focus. Give
each column of such a table a width, and draw one `<tr>` for each row. jsdom has
no layout, so there it mounts every row: prove the window in a browser test.
Both sessions tables use `SessionRowMenu`. The table holds its
`SessionRowDialogs`, so a dialog stays open when its row leaves the list. The
items of the menu hold its reads, so a closed menu has none.

shadcn/ui in the `base-nova` style, which is built on
[Base UI](https://base-ui.com) rather than Radix — composition uses the `render`
prop, not `asChild`. Note that this style ships `field` (`Field`, `FieldLabel`,
`FieldError`, …) instead of the older `form` wrapper; `react-hook-form` and
`zod` are installed to go with it.

Add components with `npx shadcn@latest add <name>`. Three known snags: it may
write to a literal `@/` directory (move the files into `src/`), its output
occasionally trips `noUnusedLocals` or a Biome rule (fix the file, or add an
override under `src/components/ui/**` in `biome.json`), and `npm run
check:unused` fails on a primitive nothing renders — so use what you scaffold,
or delete it.

`shadcn` itself stays in `dependencies` rather than `devDependencies`:
`src/index.css` imports `shadcn/tailwind.css`, so it is a runtime dependency and
not only the scaffolding CLI.

### The dashboard package overrides

`ui/dashboard/package.json` has two nested overrides to fix high-severity advisories in transitive dependencies. The top-level `zod` override (`^4.6.7`) stays; the `@perses-dev/*` 0.55.1 set no longer needs nested `zod` overrides:

| Package | Override | Advisory IDs | Reason |
| --- | --- | --- | --- |
| `@module-federation/dts-plugin` | `undici` → `^7.30.1` | GHSA-xjj6-f33q-929c, GHSA-4qv8-2p9j-2685, GHSA-f72v-6w45-q472 | `dts-plugin` pins undici to 7.29.1; override forces 7.30.1 in that chain only; `jsdom`'s undici stays on 8.x |
| `@module-federation/dts-plugin` | `ws` → `^8.23.4` | GHSA-37g9-w4hg-h9qr, GHSA-8862-65x6-997w, GHSA-25qv-j4h4-x525 | `dts-plugin` pins ws to 8.21.3; override forces 8.23.4 or later in that chain only |

## The dashboard package

`ui/dashboard/` is the Perses dashboard the Dashboards screen opens in an iframe
(`src/routes/dashboards.tsx`) — its own npm package, on React 18 and
`@tanstack/react-query` v4, because [`@perses-dev/dashboards`](https://www.npmjs.com/package/@perses-dev/dashboards)
and its plugins peer-depend on those, a major and a line behind what `ui/`
itself runs. It shares nothing with `ui/`'s own `src/api` — two endpoints are
not worth a second copy of that codegen pipeline — so its calls to the daemon
are hand-rolled (`src/dashboard-client.ts`).

```
dashboard/
  src/
    main.tsx            mounts Page
    page.tsx            the provider tree (query client, MUI theme, Perses
                         charts theme, snackbar host, query-param provider,
                         plugin registry) and ViewDashboard itself
    theme-tokens.ts      the app's light and dark tokens as sRGB, and the font
    theme.ts             the MUI and charts themes built from them over
                         Perses's own `getTheme` and `generateChartsTheme`;
                         `main.tsx` bundles the Geist font
    theme.test.ts        the drift test: reads `ui/src/index.css` and fails
                         when a `:root` or `.dark` token there differs from
                         `theme-tokens.ts`
    page-params.ts       reads `daemon`, `host`, `dashboard` and `theme` off this
                         page's own query string
    use-host-messages.ts listens for the host's `postMessage`s
    datasource-api.ts    the app's one `DatasourceApi`: a global Prometheus
                         and a global Loki datasource, `directUrl` the daemon's `/v1/hosts/{host}`
    dashboard-client.ts   `GET`/`PUT /v1/dashboards/{name}`
    plugins.ts            the plugin loader: every datasource, panel and
                         variable kind the task names, through
                         `dynamicImportPluginLoader`
    calendar-periods.ts   wraps the Prometheus query: a query marked
                         `calendarPeriods` asks one window for each local
                         hour, six hours or day (`dashboards`, "Bar of each
                         calendar period")
    test/setup.ts          its own daemon-fetch stub, parallel to `ui/`'s
  patches/                `patch-package` fix for a packaging bug (below)
  scripts/                its own copies of `check-unused.mjs` and
                         `check-audit.mjs`, scoped to this tree
```

**The theme.** `src/theme.ts` extends Perses's theme and does not replace it,
and leaves the chart series colours to the Perses palette. When a colour or the
radius in `ui/src/index.css` changes, change the same value in `theme-tokens.ts` as
sRGB: the drift test names the token that differs. Keep the alpha of the dark
border and input.

**Build and dev wiring.** `vite.config.ts` sets `base: "/dashboard/"` and
builds into `../dist/dashboard` — under the app's own `dist/`, so the
packaged webview serves it from the same origin as everything else. `npm run
build` in `ui/` builds the app first and this package second (`npm --prefix
dashboard run build`): building this package first would be wiped by Vite's
own `emptyOutDir` on the app's default `dist`, which contains it. In
development, `ui/vite.config.ts`'s dev server proxies `/dashboard` to this
package's own dev server (port 1421, `ui/`'s own is 1420), so the iframe is
same-origin in both the packaged app and `npm run dev` alike, matching rule 1
of the task that added this package.

**The message protocol**, between `src/routes/dashboards.tsx` (the host) and this
package's `page.tsx` — see its own docstring for the fuller rationale:

- the iframe opens on `?daemon=<url>&host=<name|all>&dashboard=<name>&theme=<light|dark>`;
- the host posts `{type: "theme", theme}` on every theme change after the
  first paint — the first is already on the query string;
- the host posts `{type: "reload"}` when the shown dashboard's own
  `updated_at` moves under it without the iframe's own `src` changing — an
  edit saved from another window or the CLI, landing here as a
  `dashboard_updated` event the dispatcher already patched into the row; the
  package re-reads `GET /v1/dashboards/{name}` and re-renders rather than
  reloading the document in the literal sense.

**The calendar bars.** The Prometheus plugin aligns a range query to whole
steps with the sign of the time zone turned round, so `calendar-periods.ts`
replaces the daemon client's `rangeQuery` for a marked query. It marks each
series of the answer with `calendarPeriods`. Two patches of `patches/` act only
on a marked series: `@perses-dev/components` keeps its sample times
(`src/time-series-values.test.ts`), and
`@perses-dev/timeseries-chart-plugin` gives its stacked bar tooltip the date and
time (`src/bar-tooltip.test.tsx`). Run `npm ci` and restart the dev server after
a patch changes.

**The peer dependency override.** None needed for any `@perses-dev/*`
package itself: every plugin's `peerDependencies` (checked against the
published packages, not assumed) resolves cleanly against `dashboards`,
`plugin-system`, `components` and `client` all at `^0.55.1` and `spec` at
`^0.3.0`; the plugins also need `@hookform/resolvers` `^5.9.1`. *Patches*
are needed instead, not an override. Besides those of the calendar bars:
`@perses-dev/logs-table-plugin@0.4.1`'s `LogRow.js` and `LogDetailsTable.js`
import `./ansiColors.css`, a file still missing from the published tarball.
`patches/` adds the missing file back — the standard 16-colour ANSI palette
`ansi_up` (this plugin's own dependency) defines its class names from — as a
`postinstall: patch-package` script reapplies on every `npm ci`. Drop it
once a release ships the file.

The 0.55 Perses packages are ESM that import CommonJS and extensionless paths
(`lodash`, `mdi-material-ui/Circle`) that Node's own loader rejects, so
`vite.config.ts` sets `test.server.deps.inline` for `@perses-dev/`: Vitest then
resolves them through Vite. The same packages are `"type": "module"`, so Vite
reads their default import of a CommonJS `mdi-material-ui/<Icon>` file
Node-style: the icon arrives as an object and React fails with error 130 in
the browser. `resolve.alias` in `vite.config.ts` points those imports at the
package's own `esm/` copy. Tests do not see this failure; only a browser does.

`@perses-dev/components@0.55.1`'s `formatValue` — the one function every
panel kind (stat, gauge, pie, bar, table, time series) formats its numbers
through — stringifies a `NaN` query result as the literal `"NaN"`, straight
off `Intl.NumberFormat`. Every panel's number, including one a user wrote
their own dashboard's query to produce, must show Perses's own "No data"
state instead (`dashboards`). The components patch makes `formatValue` answer `"No data"`
for a `NaN` value before it reaches a unit formatter, so this holds for
every dashboard the app opens, not only the shipped one.
`src/format-value.test.ts` proves it through a deep import
(`@perses-dev/components/dist/model/units`): the package's own barrel pulls
in its MUI theme, which `require()`s raw `.css` files that only Vite's build
step, never a plain Vitest module load, knows how to read.

**Checks.** The same five commands as `ui/`'s own
(`npx biome check`/`npm run typecheck`/`npm test`/`npm run check:unused`/`npm
run check:audit`), run from inside `ui/dashboard` rather than `ui/` — see
"On a task branch" above, the pre-commit and pre-push hooks, and `ci.yml`'s
`dashboard` job. `check:unused`'s `PEER_ONLY` set is this package's own
`TOOLING`-shaped list for packages nothing here imports by name because a
Perses package peer-depends on them instead; a missing peer is an
install-time error, not a reachable import.

A second `biome.json` next to an existing one, each the default `root: true`,
is a configuration error the moment anything scans across the boundary — not
a lint finding, a refusal to run at all — so `ui/biome.json`'s own
`files.includes` carries `"!dashboard"` to stay out of this package's tree
entirely, the same way it already stays out of the generated API files; a
plain `biome check .` run from inside `ui/dashboard` itself needs nothing
extra; the (unfixed, Biome 2.2–2.5) bug behind writing that exclusion as
`"!dashboard/**"` instead — silently matching nothing, so the boundary is
never actually drawn — is why it is spelled without the trailing `/**`.

Tests cover the glue — reading the page's own query string, the host-message
listener, the datasource lookup, and the load/save calls, each with a
stubbed `fetch` — and `page.tsx`'s own lifecycle with `ViewDashboard` itself
mocked to a component that only records its own mount count and the document
it was given (`page.test.tsx`): real `ViewDashboard` is Perses's own
integration surface, not this package's, and far too heavy for jsdom, but
two of this package's own bugs lived in exactly how `page.tsx` drives it —
`mounted.current` never came back up after React's StrictMode development
remount, silently dropping every later `load()`, and a `{type: "reload"}`
message updated `dashboardResource` as a prop into the same `ViewDashboard`
instance, which only ever reads it once, as its internal store's initial
value, and so never picked up the fresh document. `key={version}`, bumped on
every successful load, is what makes a reload remount the component instead.

Main pushes run full checks in the pushing worktree, with HEAD at the outgoing commit.
The hook refuses tracked changes before checks and removes untracked paths with `git clean -fd`.
It prints removed paths and keeps ignored artifacts.
If untracked nested repositories remain, it names each directory and refuses the push.
Move or remove each directory by hand. The hook never forces their deletion.
It refuses the push if HEAD or tracked files change during checks.
This includes `cargo nextest run --workspace --profile ci`, doctests, both `npm test` suites, `npm run test:browser` in `ui/`, and `npm run build`.
Run the frontend build from `ui/`; it also builds the dashboard.
Include audits, lint, unused checks, Rust builds, and Tauri formatting and compilation.
Other branch pushes retain scoped checks. Only those pushes omit the slow test suites.
Require GitHub CI on the current PR head before GitHub squash merges.

Loading convention: follow `desktop-app`, "Skeleton until remote data resolves"; show a Skeleton until remote data resolves, never a local default.
