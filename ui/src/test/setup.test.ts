// @vitest-environment jsdom

/**
 * What `setup.ts` takes off the window between tests. The window outlives the
 * test file, so a listener left on it would answer the next file's events.
 */

import { expect, it } from "vitest"

const calls = { plain: 0, capturing: 0, captureOption: 0 }

it("leaves popstate listeners on the window, as a router does", () => {
  window.addEventListener("popstate", () => calls.plain++)
  window.addEventListener("popstate", () => calls.capturing++, true)
  window.addEventListener("popstate", () => calls.captureOption++, { capture: true })
  window.dispatchEvent(new PopStateEvent("popstate"))
  expect(calls).toEqual({ plain: 1, capturing: 1, captureOption: 1 })
})

it("starts the next test with none of them, capturing or not", () => {
  window.dispatchEvent(new PopStateEvent("popstate"))
  expect(calls).toEqual({ plain: 1, capturing: 1, captureOption: 1 })
})
