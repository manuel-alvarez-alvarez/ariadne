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

it("resolves display and inherited visibility without stylesheets, and falls back when a stylesheet is added", () => {
  const outer = document.createElement("div")
  const inner = document.createElement("span")
  const hidden = document.createElement("div")
  hidden.hidden = true
  outer.appendChild(inner)
  document.body.append(outer, hidden)

  expect(window.getComputedStyle(outer).display).toBe("block")
  expect(window.getComputedStyle(inner).display).toBe("inline")
  expect(window.getComputedStyle(hidden).display).toBe("none")

  outer.style.visibility = "hidden"
  expect(window.getComputedStyle(inner).visibility).toBe("hidden")

  const style = document.createElement("style")
  style.textContent = ".custom-hide { display: none; }"
  document.head.appendChild(style)
  const styled = document.createElement("div")
  styled.className = "custom-hide"
  document.body.appendChild(styled)
  expect(window.getComputedStyle(styled).display).toBe("none")
  style.remove()
})
