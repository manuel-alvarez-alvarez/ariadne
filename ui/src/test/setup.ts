/**
 * What every test in the app is given before its module is imported.
 *
 * Two of these have to happen *first*, which is why they are here and not in a
 * helper the test imports: `openapi-fetch` takes its `fetch` when the client is
 * built, which is when `@/api` is first imported, so a stub installed after
 * that is one the daemon client never sees — the test would go looking for a
 * real daemon. The jsdom shims are here for the same reason in reverse: they
 * are what a browser has and jsdom does not, and a component that measures
 * itself on mount would throw before any test body ran.
 *
 * Nothing here decides anything: the fetch stub answers nothing until a test
 * says what the daemon should say, and both shims are no-ops a test is free to
 * replace with `vi.stubGlobal`.
 *
 * The teardown below is what every test file was writing for itself, and what
 * one of them forgetting leaves the *next* file to trip over: a rendered tree
 * still in the document, a daemon still answering the last test's questions, a
 * global still stubbed.
 */

import { cleanup } from "@testing-library/react"
import { afterEach, beforeEach, vi } from "vitest"

/** The daemon, as every test sees it. Configured per test, reset between them. */
export const daemonFetch = vi.fn()
globalThis.fetch = daemonFetch as unknown as typeof fetch

beforeEach(() => {
  // Until a test says what the daemon answers, it answers nothing at all: a
  // request that never settles, which is a screen that stays loading. That is
  // what the tests of a screen's chrome want, and it is a far better default
  // than a client throwing on an undefined response.
  daemonFetch.mockImplementation(() => new Promise(() => {}))
})

// jsdom lays nothing out, so it implements neither of these — and it gives
// neither web storage: `localStorage`, which `zustand/middleware` takes hold of
// the moment `@/stores/settings` is imported, and `sessionStorage`. A test
// that cares what is in one of them clears it itself; both survive between
// the tests of a file, exactly as they survive between screens in the app.
if (typeof window !== "undefined") {
  Object.defineProperty(globalThis, "localStorage", {
    value: webStorage(),
    writable: false,
    configurable: true,
  })
  Object.defineProperty(globalThis, "sessionStorage", {
    value: webStorage(),
    writable: false,
    configurable: true,
  })

  // Assigned rather than stubbed: a test that calls `vi.unstubAllGlobals` in
  // its teardown would otherwise take this with it and leave the next one
  // without one at all.
  globalThis.ResizeObserver = class {
    observe() {}
    unobserve() {}
    disconnect() {}
  }
  Element.prototype.scrollIntoView = vi.fn()
  // Nor a media-query engine, which anything that adapts to a preference asks
  // for on mount — sonner reads `prefers-reduced-motion` as it renders. It
  // answers "no" to everything and never changes its mind, which is the
  // reading a test wants: no reduced motion, no dark mode, no coarse pointer.
  window.matchMedia = (query: string) =>
    ({
      matches: false,
      media: query,
      onchange: null,
      addListener: () => {},
      removeListener: () => {},
      addEventListener: () => {},
      removeEventListener: () => {},
      dispatchEvent: () => false,
    }) as MediaQueryList
}

// A `popstate` listener belongs to the router that added it. The window outlives
// the test file (`isolate: false`), and a data router from a finished test —
// `createBrowserRouter` never removes its own — would answer the next file's
// history change against routes that no longer exist. So the ones a test adds
// are taken off again when it ends.
//
// The set lives on `window`, not in this module: the module is evaluated afresh
// for every file, while the wrapper that fills the set is installed once.
const popstate = Symbol.for("ariadne.test.popstateListeners")
interface PopstateListener {
  listener: EventListenerOrEventListenerObject
  capture: boolean
}
type Tracked = Window & { [popstate]?: Set<PopstateListener> }
if (typeof window !== "undefined" && !(popstate in window)) {
  const listeners = new Set<PopstateListener>()
  const add = window.addEventListener.bind(window)
  ;(window as Tracked)[popstate] = listeners
  window.addEventListener = ((
    type: string,
    listener: EventListenerOrEventListenerObject | null,
    options?: boolean | AddEventListenerOptions,
  ) => {
    if (type === "popstate" && listener) {
      // Removal matches the capture flag it was added with, `true` or `{ capture: true }`.
      const capture = typeof options === "boolean" ? options : (options?.capture ?? false)
      listeners.add({ listener, capture })
    }
    add(type, listener as EventListener, options)
  }) as typeof window.addEventListener
}

afterEach(() => {
  if (typeof window !== "undefined") cleanup()
  const listeners = typeof window === "undefined" ? undefined : (window as Tracked)[popstate]
  for (const { listener, capture } of listeners ?? [])
    window.removeEventListener("popstate", listener, capture)
  listeners?.clear()
  daemonFetch.mockReset()
  vi.unstubAllGlobals()
  // The worker outlives the file (`isolate: false`): a test that leaves fake
  // timers on would hand them to every file that follows it.
  vi.useRealTimers()
})

/** As much of the `Storage` interface as anything in the app asks for. */
function webStorage(): Storage {
  const entries = new Map<string, string>()
  return {
    get length() {
      return entries.size
    },
    key: (index: number) => [...entries.keys()][index] ?? null,
    getItem: (key: string) => entries.get(key) ?? null,
    setItem: (key: string, value: string) => void entries.set(key, value),
    removeItem: (key: string) => void entries.delete(key),
    clear: () => entries.clear(),
  } as Storage
}
