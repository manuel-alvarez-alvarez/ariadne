/**
 * The layout of the console with real layout, in Chromium and WebKit (spec
 * 015, rules 89, 89a and 99a): the regions in their order at every width
 * and in a short console, one scroll box with the plan checklist open, and
 * every entry of a long checklist in reach within half of the free height.
 * Each test mounts the console in a box of 560 by 480 CSS pixels
 * (`@/test/browser-console`).
 */

import { screen, within } from "@testing-library/react"
import { expect, it } from "vitest"
import { userEvent } from "vitest/browser"

import {
  consoleRoot,
  frames,
  fullSession,
  mountConsole,
  planLine,
  scrollers,
  stubDaemon,
  transcript,
} from "@/test/browser-console"

/** The regions of the console, from top to bottom. */
function regions(): HTMLElement[] {
  return [
    consoleRoot().firstElementChild as HTMLElement,
    transcript(),
    screen.getByRole("navigation", { name: "Subagents" }),
    planLine(),
    screen.getByRole("textbox", { name: "Message the agent" }),
    screen.getByRole("region", { name: "Session status" }),
    screen.getByRole("region", { name: "Session details" }),
  ]
}

it("draws the header, the transcript, the strip, the plan line, the input and two status rows in this order, and only the transcript scrolls, at every width", async () => {
  stubDaemon()
  mountConsole(fullSession(40).snapshot)
  // The checklist of 40 entries is open: it is no scroll box either.
  await userEvent.click(within(planLine()).getByRole("button", { expanded: false }))
  const frame = consoleRoot().parentElement as HTMLElement

  for (const [width, height] of [
    [560, 480],
    [360, 480],
    [240, 480],
    [560, 260],
  ] as const) {
    frame.style.width = `${width}px`
    frame.style.height = `${height}px`
    await frames(2)
    const at = `at ${width} by ${height} px`
    const boxes = regions().map((region) => region.getBoundingClientRect())
    for (const [index, box] of boxes.entries()) {
      // A short console leaves the transcript a little room, and row 2 still shows.
      if (index !== 1) expect(box.height, `region ${index} ${at}`).toBeGreaterThan(0)
      const next = boxes[index + 1]
      if (next) expect(box.bottom, `region ${index} ${at}`).toBeLessThanOrEqual(next.top + 1)
    }
    expect(boxes.at(-1)?.bottom).toBeLessThanOrEqual(
      consoleRoot().getBoundingClientRect().bottom + 1,
    )
    expect(scrollers(), at).toEqual([transcript()])
    expect(consoleRoot().scrollHeight).toBeLessThanOrEqual(consoleRoot().clientHeight + 1)
  }
})

it("keeps every entry of a long checklist in reach within half of the free height, with no scroll box of its own", async () => {
  stubDaemon()
  mountConsole(fullSession(24).snapshot)
  await userEvent.click(within(planLine()).getByRole("button", { expanded: false }))
  await frames(2)

  const free = (planLine().parentElement as HTMLElement).getBoundingClientRect().height
  expect(planLine().getBoundingClientRect().height).toBeLessThanOrEqual(free / 2 + 1)
  const shown = () =>
    within(within(planLine()).getByRole("list", { name: "Plan entries" }))
      .getAllByRole("listitem")
      .map((one) => one.textContent?.slice(1))
  expect(shown().length).toBeLessThan(24)
  expect(shown()).toContain("Entry 2")

  // The count rows move the window to the last entry and back to the first.
  const more = (sign: string) =>
    within(planLine()).queryByRole("button", { name: new RegExp(`^${sign} \\d+ more$`) })
  // React draws a click's change in a microtask, before the next click.
  for (let step = 0; more("↓") && step < 24; step += 1) {
    more("↓")?.click()
    await Promise.resolve()
  }
  expect(shown().at(-1)).toBe("Entry 24")
  expect(planLine().getBoundingClientRect().height).toBeLessThanOrEqual(free / 2 + 1)
  // The wheel over the checklist moves it three entries at most.
  const before = shown()[0]
  planLine()
    .querySelector("ul")
    ?.parentElement?.dispatchEvent(new WheelEvent("wheel", { deltaY: -100, bubbles: true }))
  await expect.poll(() => shown()[0]).not.toBe(before)
  for (let step = 0; more("↑") && step < 24; step += 1) {
    more("↑")?.click()
    await Promise.resolve()
  }
  expect(shown()[0]).toBe("Entry 1")
  expect(scrollers()).toEqual([transcript()])
})
