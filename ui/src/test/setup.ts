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

// `sonner` is inlined so `vi.resetModules()` reloads its toast store per file,
// which also re-runs its top-level `__insertCSS` and appends another `<style>`
// tag to `document.head`. Because the jsdom window outlives the file
// (`isolate: false`), those stylesheets otherwise accumulate across every file
// in the worker and make jsdom's CSS selector matching progressively slower.
if (typeof document !== "undefined") {
  for (const style of document.head.querySelectorAll("style")) style.remove()
}

// jsdom runs a full CSS cascade over its built-in UA stylesheet and any
// injected `<style>` tags on every `getComputedStyle` call (`css-tree` +
// `@asamuzakjp/dom-selector`), which `@testing-library/dom` (`*ByRole`) and
// `@floating-ui` call across the entire tree even though unit tests load no
// app CSS (`test.css: false`). When no non-sonner stylesheets are attached and
// no pseudo-element is queried, resolve directly from inline styles and
// standard initial values, falling back to jsdom's own implementation whenever
// a test adds its own stylesheet.
function hasCustomStylesheets(): boolean {
  const sheets = document.styleSheets
  for (let index = 0; index < sheets.length; index += 1) {
    const owner = sheets[index]?.ownerNode
    if (!owner?.textContent?.includes("[data-sonner-toaster]")) return true
  }
  return false
}
const fastComputedStyle = Symbol.for("ariadne.test.fastComputedStyle")
type FastStyleWindow = Window & { [fastComputedStyle]?: boolean }
const HIDDEN_TAGS = new Set([
  "HEAD",
  "LINK",
  "META",
  "NOSCRIPT",
  "SCRIPT",
  "STYLE",
  "TEMPLATE",
  "TITLE",
])
const BLOCK_TAGS = new Set([
  "ADDRESS",
  "ARTICLE",
  "ASIDE",
  "BLOCKQUOTE",
  "BODY",
  "DD",
  "DETAILS",
  "DIALOG",
  "DIV",
  "DL",
  "DT",
  "FIELDSET",
  "FIGCAPTION",
  "FIGURE",
  "FOOTER",
  "FORM",
  "H1",
  "H2",
  "H3",
  "H4",
  "H5",
  "H6",
  "HEADER",
  "HGROUP",
  "HR",
  "HTML",
  "LEGEND",
  "MAIN",
  "MENU",
  "NAV",
  "OL",
  "P",
  "PRE",
  "SEARCH",
  "SECTION",
  "SUMMARY",
  "UL",
])
const SPECIAL_DISPLAY: Record<string, string> = {
  LI: "list-item",
  TABLE: "table",
  THEAD: "table-header-group",
  TBODY: "table-row-group",
  TFOOT: "table-footer-group",
  TR: "table-row",
  TD: "table-cell",
  TH: "table-cell",
  CAPTION: "table-caption",
}
function defaultDisplayOf(element: Element): string {
  if (element.hasAttribute("hidden")) return "none"
  const tag = element.tagName
  if (HIDDEN_TAGS.has(tag)) return "none"
  if (BLOCK_TAGS.has(tag)) return "block"
  return SPECIAL_DISPLAY[tag] ?? "inline"
}
const STYLE_DEFAULTS: Record<string, string> = {
  display: "block",
  visibility: "visible",
  opacity: "1",
  position: "static",
  pointerEvents: "auto",
  "pointer-events": "auto",
  fontSize: "16px",
  "font-size": "16px",
  overflow: "visible",
  overflowX: "visible",
  "overflow-x": "visible",
  overflowY: "visible",
  "overflow-y": "visible",
  direction: "ltr",
  boxSizing: "content-box",
  "box-sizing": "content-box",
  transform: "none",
  filter: "none",
  backdropFilter: "none",
  "backdrop-filter": "none",
  perspective: "none",
  contain: "none",
  willChange: "auto",
  "will-change": "auto",
  transitionDuration: "0s",
  "transition-duration": "0s",
  animationDuration: "0s",
  "animation-duration": "0s",
  borderTopWidth: "0px",
  "border-top-width": "0px",
  borderRightWidth: "0px",
  "border-right-width": "0px",
  borderBottomWidth: "0px",
  "border-bottom-width": "0px",
  borderLeftWidth: "0px",
  "border-left-width": "0px",
}
function inheritedVisibility(element: Element): string {
  for (let cur: Element | null = element; cur; cur = cur.parentElement) {
    const value = (cur as HTMLElement).style?.visibility
    if (value) return value
  }
  return "visible"
}
if (typeof window !== "undefined" && !(fastComputedStyle in window)) {
  ;(window as FastStyleWindow)[fastComputedStyle] = true
  const nativeGetComputedStyle = window.getComputedStyle.bind(window)
  const fastGetComputedStyle = (
    element: Element,
    pseudoElt?: string | null,
  ): CSSStyleDeclaration => {
    if (
      pseudoElt ||
      hasCustomStylesheets() ||
      !(element instanceof Element) ||
      !(element as HTMLElement).style
    ) {
      return nativeGetComputedStyle(element, pseudoElt)
    }
    const style = (element as HTMLElement).style
    const resolveProp = (prop: string): string => {
      if (prop === "display") return style.display || defaultDisplayOf(element)
      if (prop === "visibility") return inheritedVisibility(element)
      const direct = style.getPropertyValue(prop)
      if (direct) return direct
      const camel = (style as unknown as Record<string, unknown>)[prop]
      if (typeof camel === "string" && camel !== "") return camel
      return STYLE_DEFAULTS[prop] ?? ""
    }
    return new Proxy(style, {
      get(target, prop) {
        if (prop === "getPropertyValue") return (name: string) => resolveProp(name)
        if (typeof prop === "string") {
          if (prop === "display" || prop === "visibility" || prop in STYLE_DEFAULTS) {
            return resolveProp(prop)
          }
          const val = Reflect.get(target, prop, target)
          return typeof val === "function" ? val.bind(target) : val
        }
        return Reflect.get(target, prop, target)
      },
      set(target, prop, value) {
        return Reflect.set(target, prop, value, target)
      },
    })
  }
  window.getComputedStyle = fastGetComputedStyle
  globalThis.getComputedStyle = fastGetComputedStyle
  if (document.defaultView && document.defaultView !== window) {
    document.defaultView.getComputedStyle = fastGetComputedStyle
  }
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
