// @vitest-environment jsdom

/**
 * What `setup.ts` takes off the window between tests. The window outlives the
 * test file, so a listener left on it would answer the next file's events.
 */

import { queryByRole } from "@testing-library/react"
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
  try {
    const styled = document.createElement("div")
    styled.className = "custom-hide"
    document.body.appendChild(styled)
    expect(window.getComputedStyle(styled).display).toBe("none")
  } finally {
    style.remove()
  }
})

it("resolves CSS-wide keywords so inherited hidden controls stay out of role queries", () => {
  const container = document.createElement("div")
  container.style.visibility = "hidden"
  container.style.display = "flex"
  const button = document.createElement("button")
  button.textContent = "Hidden action"
  button.style.visibility = "inherit"
  button.style.display = "inherit"
  container.appendChild(button)
  document.body.appendChild(container)

  try {
    expect(window.getComputedStyle(button).visibility).toBe("hidden")
    expect(window.getComputedStyle(button).display).toBe("flex")
    expect(queryByRole(document.body, "button")).toBeNull()

    button.style.visibility = "unset"
    expect(window.getComputedStyle(button).visibility).toBe("hidden")
    expect(queryByRole(document.body, "button")).toBeNull()

    button.style.visibility = "initial"
    expect(window.getComputedStyle(button).visibility).toBe("visible")
    expect(queryByRole(document.body, "button")).toBe(button)
  } finally {
    container.remove()
  }
})

it("returns a read-only computed style that never mutates the element", () => {
  const div = document.createElement("div")
  document.body.appendChild(div)

  try {
    const computed = window.getComputedStyle(div)
    expect(computed).toBeInstanceOf(window.CSSStyleDeclaration)
    const expectReadOnly = (fn: () => void) => {
      try {
        fn()
        expect.unreachable("expected NoModificationAllowedError")
      } catch (error) {
        expect(error).toBeInstanceOf(window.DOMException)
        expect((error as DOMException).name).toBe("NoModificationAllowedError")
      }
    }
    expectReadOnly(() => computed.setProperty("display", "none"))
    expectReadOnly(() => computed.removeProperty("display"))
    expectReadOnly(() => {
      computed.cssText = "display: none"
    })
    computed.display = "none"
    expect(div.style.display).toBe("")
    expect(window.getComputedStyle(div).display).toBe("block")
  } finally {
    div.remove()
  }
})

it("falls back to native CSS matching for custom stylesheets mentioning [data-sonner-toaster]", async () => {
  const target = document.createElement("div")
  target.id = "target"
  document.body.appendChild(target)

  const style = document.createElement("style")
  style.textContent = "[data-sonner-toaster] { color: red } #target { visibility: hidden }"
  document.head.appendChild(style)

  try {
    expect(window.getComputedStyle(target).visibility).toBe("hidden")
  } finally {
    style.remove()
    target.remove()
  }

  // Sonner's own injected stylesheet stays tagged and exempted until mutated.
  await import("sonner")
  const sonnerTag = document.head.querySelector("style")
  expect(sonnerTag).not.toBeNull()
  const injected = sonnerTag as (Element & Record<symbol, unknown>) | null
  expect(typeof injected?.[Symbol.for("ariadne.test.sonnerStyle")]).toBe("string")

  const probe = document.createElement("div")
  probe.id = "mutated-sonner-target"
  document.body.appendChild(probe)
  const originalText = sonnerTag?.textContent ?? ""
  try {
    expect(window.getComputedStyle(probe).visibility).toBe("visible")
    if (sonnerTag) {
      sonnerTag.textContent = `${originalText} #mutated-sonner-target { visibility: hidden }`
    }
    expect(window.getComputedStyle(probe).visibility).toBe("hidden")
  } finally {
    if (sonnerTag) sonnerTag.textContent = originalText
    probe.remove()
  }

  // CSSOM edits through the injected stylesheet's API also invalidate the exemption.
  const cssomTarget = document.createElement("div")
  cssomTarget.id = "cssom-sonner-target"
  document.body.appendChild(cssomTarget)
  const sheet = sonnerTag?.sheet
  expect(sheet).not.toBeNull()
  try {
    expect(window.getComputedStyle(cssomTarget).visibility).toBe("visible")
    const index = sheet?.insertRule(
      "#cssom-sonner-target { visibility: hidden }",
      sheet.cssRules.length,
    )
    expect(window.getComputedStyle(cssomTarget).visibility).toBe("hidden")
    if (sheet && typeof index === "number") sheet.deleteRule(index)
  } finally {
    cssomTarget.remove()
  }
})
