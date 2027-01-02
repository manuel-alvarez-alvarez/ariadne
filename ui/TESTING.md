# Testing `ui/`

Read this before you write, change or review a test. The commands are in
[`AGENTS.md`](AGENTS.md#checks).

The suite needs no daemon and no agent. The daemon is a stubbed `fetch` and a
stubbed `EventSource` (`src/test/`), and a console is fed the trajectory
snapshots and updates that a test emits on that stand-in.

## What a reviewer fails

- A `setTimeout`, a real timer or a sleep. Use fake timers only for a timer
  under test, and advance them by hand. Keep the timers of Testing Library and
  `userEvent` real.
- An added or raised `waitFor` or `findBy*` timeout without a comment that names
  what is slow and why.
- A test that passes only on a second run. Repeat `npx vitest run <file>` under
  the bounded busy loop of the root
  [`AGENTS.md`](../AGENTS.md#processes-you-leave-behind).
- A changed test above one second, or a changed file above ten seconds.
- A mock in `src/test/setup.ts`, which slows every file, or a global stub that a
  test leaves behind. Use local mocks and `vi.stubGlobal`.
- A test that depends on another test's render or state.
- A context, hook or type that a test can reach only by importing the large
  component that defines it. Give it its own module, as
  `page-header-context.ts` is apart from `app-shell.tsx`.
- A `userEvent` interaction for a step that the test's claim does not cover,
  such as clearing a field first. Use `fireEvent` there.

## Keeping the suite fast

`testTimeout` and `hookTimeout` are 15 s, and a test takes well under a second
alone. Do not raise either for one slow test.

The suite runs with `isolate: false`, so a worker keeps the large libraries
loaded from one file to the next. Do not undo what makes that safe:

- `src/test/fresh-modules.ts` empties the module registry before each file. Keep
  no state for a later file in a module of `src/test/` or on `globalThis`.
- `src/test/setup.ts` resets after each test the rendered tree, the `fetch`
  stub, `vi.stubGlobal` values, fake timers and the `popstate` listeners of a
  router. Change `window`, `document` or a prototype only through
  `vi.stubGlobal` or `vi.spyOn`, and restore it in the file.
- Keep `jsdom`. Most test files name it in an `@vitest-environment` docblock.

To write a fast test:

- Call `userEvent.setup({ delay: null })`, never the direct
  `userEvent.click(…)`. The default waits one real timer tick between steps.
- With no delay, the app gets no tick to settle in. Wait for what the step
  causes, with `findBy*` or `waitFor`, not for time.

`npx vitest run <file>` prints where the time goes in its `Duration` line. Break
the import time down with `npx vitest run
--experimental.importDurations.print --experimental.importDurations.limit 20
<file>`.

## Browser tests

`npm run test:browser` runs the `src/**/*.browser.test.{ts,tsx}` files under
`vitest.browser.config.ts`: Vitest's browser mode with Playwright, in headless
Chromium and headless WebKit, the engine of the macOS webview. `npm test` leaves
them out. Install the browsers once:

```sh
npx playwright install --with-deps chromium webkit
```

`--with-deps` installs the system libraries with `sudo`. Without it, a browser
that misses a library names it when it starts.

- `src/test/browser-setup.ts` takes the place of `setup.ts`. It loads the app's
  CSS, keeps the browser's own `ResizeObserver` and web storage, empties the
  storage before each file, and fails a test on a `ResizeObserver` loop error.
- `src/test/browser-console.tsx` mounts the turn console in a box of 560 by 480
  CSS pixels and answers it as the daemon.
- Wait for `frames()` (`src/test/browser-frames.ts`) or for `expect.poll`, never
  for a timer.
- WebKit keeps a whole-pixel scroll offset, so compare places to 1 px.

## Flaky tests

Follow the evidence rule of the root
[`AGENTS.md`](../AGENTS.md#intermittent-tests) before you mark a test. Then
import `flaky` from `src/test/flaky.ts` of the same package:

```ts
import { expect } from "vitest"
import { flaky } from "./flaky"

flaky("reports the result", () => {
  expect(2 + 2).toBe(4)
})
```

It retries twice, then fails under the test's own name.
