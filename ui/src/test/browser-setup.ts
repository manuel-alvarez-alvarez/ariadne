/**
 * What every browser test is given before its module is imported
 * (`vitest.browser.config.ts`). It is the browser's own counterpart of
 * `setup.ts`, which a browser test must not load: that file puts no-op
 * stand-ins in place of `ResizeObserver` and the web storage, which a real
 * browser has.
 *
 * The daemon is a `fetch` stub, as in `setup.ts`: `openapi-fetch` takes its
 * `fetch` when the client is built, so the stub is in place before `@/api` is
 * imported. Only a request to the daemon reaches it; the test page's own
 * requests, such as a module or a font the dev server serves, go on to the
 * browser's `fetch`.
 *
 * The web storage is empty when the file starts. One page runs many files, so
 * they share its storage, and the settings store reads it on import.
 */

import "@/index.css"

import { cleanup } from "@testing-library/react"
import { afterEach, beforeEach, expect, vi } from "vitest"

localStorage.clear()
sessionStorage.clear()

/** The daemon, as every browser test sees it. Configured per test, reset between them. */
export const daemonFetch = vi.fn<typeof fetch>()

const DAEMON = "http://127.0.0.1:7676"
const browserFetch = globalThis.fetch.bind(globalThis)
globalThis.fetch = ((input: RequestInfo | URL, init?: RequestInit) => {
  const url = input instanceof Request ? input.url : String(input)
  return url.startsWith(DAEMON) ? daemonFetch(input, init) : browserFetch(input, init)
}) as typeof fetch

/**
 * The errors a `ResizeObserver` loop reports to the window. A browser drops
 * the notifications of such a loop, so each test fails on one.
 */
const loops: string[] = []
window.addEventListener("error", (event) => {
  if (/ResizeObserver loop/.test(event.message)) loops.push(event.message)
})

beforeEach(() => {
  loops.length = 0
  // A request the test did not answer never settles, as in `setup.ts`.
  daemonFetch.mockImplementation(() => new Promise(() => {}))
})

afterEach(() => {
  expect(loops, "a ResizeObserver loop error").toEqual([])
  cleanup()
  daemonFetch.mockReset()
  vi.unstubAllGlobals()
})
