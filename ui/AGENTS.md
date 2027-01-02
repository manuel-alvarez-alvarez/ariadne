# ui/AGENTS.md

Conventions for changing the desktop app under `ui/`. Commit-message and
history rules live in the root [`AGENTS.md`](../AGENTS.md).

This file holds what applies to every change here. Each area keeps its own
rules in a file beside its code. **Read the file of an area before you change
it**: only some agent CLIs load a nested file by themselves.

| Before you change | Read |
| --- | --- |
| A test, or a component you must test | [`TESTING.md`](TESTING.md) |
| A dependency, an override or the audit allowlist | [`DEPENDENCIES.md`](DEPENDENCIES.md) |
| A query, a query key, a list with pages, or which host a screen reads | [`src/api/AGENTS.md`](src/api/AGENTS.md) |
| The event stream, or how an event moves the cache | [`src/events/AGENTS.md`](src/events/AGENTS.md) |
| A route, a link, a URL parameter or the floating pane | [`src/routes/AGENTS.md`](src/routes/AGENTS.md) |
| A header, a facts block, a table, a host label, a code block or a shadcn primitive | [`src/components/AGENTS.md`](src/components/AGENTS.md) |
| The session console or a sessions table | [`src/features/sessions/AGENTS.md`](src/features/sessions/AGENTS.md) |
| The command palette | [`src/features/command-palette/AGENTS.md`](src/features/command-palette/AGENTS.md) |
| `ui/dashboard/`, or the screen that opens it | [`dashboard/AGENTS.md`](dashboard/AGENTS.md) |

What a screen does is in [`desktop-app`](../openspec/specs/desktop-app/spec.md).
That file is over 1 MB: find a requirement by its title and read that part
alone.

Keep this file short. A rule of one area goes in the file of that area, and
what a module does goes in the comment at its head.

## Checks

On a task branch, run the checks of what you changed, and only those:

```sh
npx vitest run <path>          # the test files of the change
npm run test:browser           # the browser tests, for a change they cover
npx biome check <paths>        # the files of the change
npm run typecheck              # the project's types, always whole
npm run check:unused           # dependency, export and source reachability
npm run check:audit            # dependency advisories, always whole
```

Judge the advisories with `npm run check:audit`, never with the bare `npm
audit`, which fails on an allowlisted one.

`ui/dashboard/` is a separate npm package with its own copy of these commands,
except `test:browser`. Run them from inside it.

`ui/src-tauri` is excluded from the root cargo workspace, so the cargo commands
of [`crates/AGENTS.md`](../crates/AGENTS.md) never reach it, except `cargo
machete .`. Run `cargo fmt --all -- --check` and `cargo check` from inside
`ui/src-tauri`.

The hooks run the checks of each area that a commit or a push touches, with
`npm run lint` for the whole package. Main pushes and CI also run `npm test`,
`npm run test:browser` and `npm run build`. The root
[`AGENTS.md`](../AGENTS.md#checks) says how to install them and run one by hand.

## Tests

[`TESTING.md`](TESTING.md) has the reasons and the rest. A reviewer fails each
of these:

- A sleep, a real timer or a raised timeout. Wait for the element or the state.
- A heavy mock in `src/test/setup.ts`, or a stub that a test leaves behind.
- A test that depends on another test, or that passes only on a second run.

### Browser tests

jsdom lays nothing out. Prove a claim about layout or scroll in a
`*.browser.test.tsx` file, which `npm run test:browser` runs in headless
Chromium and WebKit.

## Layout

```
src/
  api/          typed HTTP client, generated types, query keys, shared queries
  events/       one SSE connection per host, and the dispatcher into the cache
  telemetry/    OTLP logs and metrics of the app
  stores/       zustand: settings and stream status
  hooks/, lib/  shared hooks and helpers
  routes/       the route table, and the URL and panel helpers
  components/   the app shell and the shared parts; ui/ holds the shadcn primitives
  features/     one folder for each screen or subject
  test/         setup, render harness, fixtures and browser stand-ins
src-tauri/      the Tauri shell
dashboard/      the Perses dashboard package
```

Three places the names do not give away:

- The Diff tab of a task and the Changes tab of a pull request are one worktree
  browser, `features/tasks/worktree-browser.tsx`.
- `features/new/` is the one New dialog for a session, a task and a goal. Open
  it with `useOpenNew`. Never write a filled value of it into its edits: a
  derived value must follow a change of list, host or kind, and an untouched
  dialog closes with no question (`desktop-app`, "Edits through a change of
  kind").
- `features/plan-document/` is the plan of a goal. The checklist of an agent is
  `features/sessions/trajectory/plan.tsx`.

## Conventions

- Show a Skeleton until remote data resolves, never a local default
  (`desktop-app`, "Skeleton until remote data resolves").
- Write an external link as a plain `<a href>`. The app-root handler
  (`src/hooks/use-open-external-links.ts`) opens it. Do not use `window.open`
  or rely on `target="_blank"` alone: the Tauri webview ignores it.
- Use the shared parts of `src/components/` for each header, facts block, table
  and host label. Do not build one by hand.

### Calling the daemon

```ts
import { api, qk, unwrap } from "@/api"

const task = useQuery({
  queryKey: qk.tasks.detail(host, taskId),
  queryFn: () => unwrap(api(host).GET("/v1/tasks/{id}", { params: { path: { id: taskId } } })),
})
```

- `api(host)` is the typed client of one host, and `local` is the settings
  daemon. A screen that is not host-aware yet passes `"local"` explicitly.
- `unwrap` returns the body or throws an `ApiError`. Branch on `error.code`, not
  on the message. `error.isNetworkError` says the daemon was never reached.
- Take each key from `qk` (`src/api/query-keys.ts`), host first. Never write a
  key literal.
- Never open an `EventSource` in a screen. Read the query cache: the event
  stream keeps it live, and `src/events/dispatch.ts` is the only place where
  events meet it.

### Regenerating the API types

Regenerate when the daemon's API changes, and commit both `openapi.json` and
`src/api/schema.d.ts`:

```sh
npm run gen:api                            # live daemon on 127.0.0.1:7676
npm run gen:api -- http://host:7676        # live daemon elsewhere
npm run gen:api -- ../some-spec-dump.json  # a spec dump on disk
```

### Keyboard

The shell binds the app's chords once, in `src/hooks/use-global-shortcuts.ts`,
and skips them where a text field, an editor or the console input takes the key.
The typed chords are skipped inside a dialog or a menu too.

- Do not bind `Escape` globally. It belongs to whatever is on top, and a global
  handler would close two layers at once.
- `?` needs `matchesHelpKey`, not `isBareKey`: most layouts type it with Shift.
- The New dialog binds ⌘1, ⌘2 and ⌘3 itself, because the shell's chords do not
  fire over a dialog.
- When a chord changes, match the keyboard table of `ui/README.md` to
  `SHORTCUT_HELP`, row for row, in the same order.
