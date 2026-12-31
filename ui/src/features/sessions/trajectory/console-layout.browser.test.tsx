/**
 * The layout of the console with real layout, in Chromium and WebKit (desktop-app,
 * "Console of every session", "One scroll box of the turn console", "Plan line
 * above the input"): the regions in their order at every width
 * and in a short console, one scroll box with the plan checklist open, and
 * every entry of a long checklist in reach within half of the free height,
 * and an open markdown plan cut at that height with the prose font.
 * Each test mounts the console in a box of 560 by 480 CSS pixels
 * (`@/test/browser-console`).
 */

import { act, fireEvent, screen, within } from "@testing-library/react"
import { expect, it } from "vitest"
import { userEvent } from "vitest/browser"

import {
  consoleRoot,
  frames,
  fullSession,
  mountConsole,
  planLine,
  posted,
  scrollers,
  stubDaemon,
  transcript,
} from "@/test/browser-console"
import { latestSource } from "@/test/event-source"
import { aSnapshot, aTurn } from "@/test/trajectory"

/**
 * Wait until a closed menu left the page. It leaves after its exit animation,
 * and WebKit draws the frames of that late on a busy CI runner: there it took
 * more than the default second.
 */
async function menuGone() {
  await expect.poll(() => screen.queryByRole("menu"), { timeout: 5000 }).toBeNull()
}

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

it("keeps the host icon inside the session details row", async () => {
  stubDaemon()
  const snapshot = aSnapshot([aTurn()])
  snapshot.session.host = "build-1"
  mountConsole(snapshot)
  const details = screen.getByRole("region", { name: "Session details" })
  const fact = within(details).getByRole("listitem", { name: "Host: build-1" })
  const icon = within(fact).getByRole("img", { name: "build-1" })
  await frames(2)

  expect(fact.textContent).not.toContain("build-1")
  const bounds = icon.getBoundingClientRect()
  const row = fact.getBoundingClientRect()
  expect(bounds.width).toBeGreaterThan(0)
  expect(bounds.top).toBeGreaterThanOrEqual(row.top)
  expect(bounds.bottom).toBeLessThanOrEqual(row.bottom)
})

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

it("draws the console bar as one row of equal icon buttons with tooltips, at every width", async () => {
  stubDaemon()
  const { snapshot } = fullSession(2)
  mountConsole({
    ...snapshot,
    session: { ...snapshot.session, title: "A session title that no narrow bar has room for" },
  })
  const frame = consoleRoot().parentElement as HTMLElement
  const bar = consoleRoot().querySelector<HTMLElement>('[data-slot="console-bar"]') as HTMLElement
  const buttons = within(bar).getAllByRole("button")
  expect(buttons.map((button) => button.getAttribute("aria-label"))).toEqual([
    "Find in transcript",
    "Previous prompt",
    "Next prompt",
    "Expand the console",
  ])

  for (const width of [560, 360, 240]) {
    frame.style.width = `${width}px`
    await frames(2)
    expect(bar.getBoundingClientRect().height, `at ${width} px`).toBe(36)
    expect(bar.scrollWidth, `at ${width} px`).toBeLessThanOrEqual(bar.clientWidth)
    const row = [
      within(bar).getByRole("status"),
      within(bar).getByRole("note", { name: "Session title" }),
      ...buttons,
    ].map((each) => each.getBoundingClientRect())
    for (const [index, box] of row.entries()) {
      const centre = (box.top + box.bottom) / 2 - bar.getBoundingClientRect().top
      expect(Math.abs(centre - 18), `part ${index} at ${width} px`).toBeLessThan(2)
      if (index > 0) expect(box.left).toBeGreaterThanOrEqual((row[index - 1] as DOMRect).right)
    }
    for (const box of row.slice(2)) expect([box.width, box.height]).toEqual([28, 28])
  }

  for (const button of buttons) {
    await userEvent.hover(button)
    const name = button.getAttribute("aria-label") as string
    expect(await screen.findByText(name, { selector: "[data-slot=tooltip-content]" })).toBeVisible()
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

/**
 * Every entry of the open checklist, read through its window: from the first
 * window, a click on the count below moves it, until no count is left below.
 */
async function everyEntry(): Promise<string[]> {
  const seen = new Set<string>()
  const read = () => {
    for (const one of within(planLine()).getAllByRole("listitem"))
      seen.add(one.querySelector("[title]")?.getAttribute("title") ?? "")
  }
  const down = () => within(planLine()).queryByRole("button", { name: /^↓ \d+ more$/ })
  const up = () => within(planLine()).queryByRole("button", { name: /^↑ \d+ more$/ })
  for (let step = 0; up() && step < 40; step += 1) {
    up()?.click()
    await Promise.resolve()
  }
  read()
  for (let step = 0; down() && step < 40; step += 1) {
    down()?.click()
    await Promise.resolve()
    read()
  }
  return [...seen]
}

/** Each control and row of the open checklist is whole inside the plan line, and the line inside its half. */
function expectWholeInHalf() {
  const box = planLine().getBoundingClientRect()
  const free = (planLine().parentElement as HTMLElement).getBoundingClientRect().height
  expect(box.height).toBeLessThanOrEqual(free / 2 + 1)
  for (const one of planLine().querySelectorAll("li, button")) {
    const at = one.getBoundingClientRect()
    expect(at.bottom, one.textContent ?? "").toBeLessThanOrEqual(box.bottom + 1)
    expect(at.top, one.textContent ?? "").toBeGreaterThanOrEqual(box.top - 1)
  }
}

it("shows a long open markdown plan in half of the free height, with one scroller, the prose font and the paragraphs cut", async () => {
  stubDaemon()
  const { snapshot } = fullSession(3)
  const plan = snapshot.plans[0]
  if (!plan) throw new Error("a plan")
  const paragraphs = Array.from({ length: 20 }, (_, at) => `Paragraph ${at + 1} of the plan.`)
  Object.assign(plan, {
    variant: "markdown",
    entries: [],
    markdown: `# Long plan\n\n${paragraphs.join("\n\n")}`,
    path: "/w/P.md",
  })
  mountConsole(snapshot)
  await userEvent.click(within(planLine()).getByRole("button", { expanded: false }))
  await frames(2)

  const free = (planLine().parentElement as HTMLElement).getBoundingClientRect().height
  expect(planLine().getBoundingClientRect().height).toBeLessThanOrEqual(free / 2 + 1)
  expect(scrollers(), "the transcript is the one scroller").toEqual([transcript()])

  const first = within(planLine()).getByText("Paragraph 1 of the plan.")
  expect(getComputedStyle(first).fontFamily).not.toMatch(/mono/i)
  const last = within(planLine()).getByText("Paragraph 20 of the plan.")
  expect(last.getBoundingClientRect().top).toBeGreaterThanOrEqual(
    planLine().getBoundingClientRect().bottom - 1,
  )
})

it("keeps each entry of a checklist to one row at a narrow width, and every entry in reach", async () => {
  stubDaemon()
  const { snapshot } = fullSession(5)
  const long = (at: number) => `Entry ${at} ${"with a long reason that wraps ".repeat(6)}`.trim()
  const plan = snapshot.plans[0]
  if (plan) plan.entries = plan.entries.map((entry, at) => ({ ...entry, content: long(at + 1) }))
  mountConsole(snapshot)
  ;(consoleRoot().parentElement as HTMLElement).style.width = "240px"
  await userEvent.click(within(planLine()).getByRole("button", { expanded: false }))
  await frames(2)

  for (const one of within(planLine()).getAllByRole("listitem"))
    expect(one.getBoundingClientRect().height).toBeLessThanOrEqual(21)
  expectWholeInHalf()
  expect((await everyEntry()).sort()).toEqual([1, 2, 3, 4, 5].map(long).sort())
  expectWholeInHalf()
})

it("keeps the counts of a checklist in reach in a very short pane, and every entry with them", async () => {
  stubDaemon()
  mountConsole(fullSession(6).snapshot)
  ;(consoleRoot().parentElement as HTMLElement).style.height = "250px"
  await userEvent.click(within(planLine()).getByRole("button", { expanded: false }))
  await frames(2)

  // No more than one row fits: one entry and its counts share it.
  expect(within(planLine()).getAllByRole("listitem")).toHaveLength(1)
  expectWholeInHalf()
  expect((await everyEntry()).sort()).toEqual(
    Array.from({ length: 6 }, (_, at) => `Entry ${at + 1}`).sort(),
  )
  expectWholeInHalf()
})

it("keeps the composer's controls inside the console during a turn, at every width", async () => {
  stubDaemon()
  mountConsole(aSnapshot([aTurn({ state: "running", ended_at: null })]), "running")
  const frame = consoleRoot().parentElement as HTMLElement

  for (const width of [560, 360, 240]) {
    frame.style.width = `${width}px`
    await frames(2)
    const at = `at ${width} px`
    const right = consoleRoot().getBoundingClientRect().right
    for (const name of ["Commands and session actions", "Send options"]) {
      const box = screen.getByRole("button", { name }).getBoundingClientRect()
      expect(box.right, `${name} ${at}`).toBeLessThanOrEqual(right)
      expect(box.width, `${name} ${at}`).toBeGreaterThanOrEqual(24)
    }
    const field = screen.getByRole("textbox", { name: "Message the agent" })
    expect(field.getBoundingClientRect().width, `input ${at}`).toBeGreaterThanOrEqual(40)
  }
})

it("gives the input the keyboard after a pick in the send options, and the button on Escape", async () => {
  stubDaemon()
  mountConsole(aSnapshot([aTurn({ state: "running", ended_at: null })]), "running")
  const field = screen.getByRole("textbox", { name: "Message the agent" })
  const send = screen.getByRole("button", { name: "Send options" })
  await userEvent.type(field, "after this")

  await userEvent.click(send)
  const menu = await screen.findByRole("menu")
  await expect.poll(() => menu.contains(document.activeElement)).toBe(true)
  await userEvent.keyboard("{Escape}")
  await menuGone()
  await expect.poll(() => document.activeElement).toBe(send)

  await userEvent.click(send)
  await userEvent.click(await screen.findByRole("menuitem", { name: "Queue" }))
  await menuGone()
  await expect.poll(() => document.activeElement).toBe(field)
  expect(field).toHaveProperty("value", "")
})

it.each([
  ["Send", "with a draft", "next"],
  ["Message the agent", "with no draft", ""],
])(
  "gives %s the keyboard on Escape in send options that outlive the turn, %s",
  async (name, _with, draft) => {
    stubDaemon()
    mountConsole(aSnapshot([aTurn({ state: "running", ended_at: null })]), "running")
    if (draft) await userEvent.type(screen.getByRole("textbox"), draft)
    await userEvent.click(screen.getByRole("button", { name: "Send options" }))
    const menu = await screen.findByRole("menu")
    await expect.poll(() => menu.contains(document.activeElement)).toBe(true)

    act(() => latestSource().emit("snapshot", aSnapshot([aTurn()], { rev: 2 })))
    await expect.poll(() => screen.queryByRole("menuitem", { name: "Send" })).not.toBeNull()
    await userEvent.keyboard("{Escape}")

    await menuGone()
    await frames(5)
    expect(document.activeElement?.getAttribute("aria-label")).toBe(name)
  },
)

it.each([
  ["Send", "after the menu closed", "next", true],
  ["Message the agent", "after the menu closed, with no draft", "", true],
  ["Send", "while the menu closes", "next", false],
  ["Message the agent", "while the menu closes, with no draft", "", false],
])("gives %s the keyboard when the turn ends %s", async (name, _when, draft, closed) => {
  stubDaemon()
  mountConsole(aSnapshot([aTurn({ state: "running", ended_at: null })]), "running")
  if (draft) await userEvent.type(screen.getByRole("textbox"), draft)
  const send = screen.getByRole("button", { name: "Send options" })
  await userEvent.click(send)
  const menu = await screen.findByRole("menu")
  await expect.poll(() => menu.contains(document.activeElement)).toBe(true)
  if (closed) {
    await userEvent.keyboard("{Escape}")
    await menuGone()
    await expect.poll(() => document.activeElement).toBe(send)
  } else {
    // In one task, so the turn ends before the exit animation does.
    fireEvent.keyDown(document.activeElement as Element, { key: "Escape" })
    expect(menu.isConnected).toBe(true)
  }

  act(() => latestSource().emit("snapshot", aSnapshot([aTurn()], { rev: 2 })))

  await menuGone()
  await frames(5)
  expect(document.activeElement?.getAttribute("aria-label")).toBe(name)
})

it("keeps the keyboard on the send button when a turn starts", async () => {
  stubDaemon()
  mountConsole(aSnapshot([aTurn()]))
  await userEvent.type(screen.getByRole("textbox"), "next")
  const send = screen.getByRole("button", { name: "Send" })
  expect(send.hasAttribute("aria-haspopup")).toBe(false)
  send.focus()

  const running = aTurn({ state: "running", ended_at: null })
  act(() => latestSource().emit("snapshot", aSnapshot([running], { rev: 2 })))
  await frames(5)

  expect(document.activeElement?.getAttribute("aria-label")).toBe("Send options")
  expect(document.activeElement?.getAttribute("aria-haspopup")).toBe("menu")
})

it.each(["{Enter}", " "])(
  "sends from the button between turns with the key '%s', and opens no menu",
  async (key) => {
    const replies = stubDaemon()
    mountConsole(aSnapshot([aTurn()]))
    await userEvent.type(screen.getByRole("textbox"), "next")
    screen.getByRole("button", { name: "Send" }).focus()

    await userEvent.keyboard("{ArrowDown}")
    await userEvent.keyboard(key)

    await expect.poll(() => posted(replies, "/console/input")).toEqual([{ text: "next" }])
    await frames(5)
    expect(screen.queryByRole("menu")).toBeNull()
  },
)

it("names the send options in a tooltip", async () => {
  stubDaemon()
  mountConsole(aSnapshot([aTurn({ state: "running", ended_at: null })]), "running")

  await userEvent.hover(screen.getByRole("button", { name: "Send options" }))

  await expect
    .poll(() => document.querySelector('[data-slot="tooltip-content"]')?.textContent)
    .toBe("Send options")
})

it("scrolls a long list of paths inside itself, and keeps the console in place", async () => {
  const replies = stubDaemon()
  replies.files = Array.from({ length: 50 }, (_, index) => `src/file-${index}.rs`)
  mountConsole(aSnapshot([]))
  await frames(2)

  await userEvent.type(screen.getByRole("textbox", { name: "Message the agent" }), "@")
  const list = await screen.findByRole("listbox", { name: "Files" })
  await userEvent.keyboard("{ArrowDown>30/}")
  await frames(2)

  expect(list.getBoundingClientRect().height).toBeLessThanOrEqual(160)
  expect(list.scrollTop).toBeGreaterThan(0)
  expect(consoleRoot().scrollTop).toBe(0)
  const bottom = consoleRoot().getBoundingClientRect().bottom
  const keys = screen.getByRole("button", { name: /keys/ })
  expect(keys.getBoundingClientRect().bottom).toBeLessThanOrEqual(bottom)
})
