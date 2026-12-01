/**
 * The keys, the transcript top, and a diff or an image that opens, with real
 * layout (spec 015, rules 120, 121 and 125 to 127). Proven in
 * Chromium and WebKit: each test mounts the console in a box of 560 by 480
 * CSS pixels (`@/test/browser-console`).
 */

import { screen } from "@testing-library/react"
import { expect, it, onTestFinished } from "vitest"
import { page, userEvent } from "vitest/browser"

import type { StepDto, TurnDto } from "@/api"
import {
  aRun,
  article,
  expectNear,
  frames,
  fromEnd,
  lines,
  mountConsole,
  offset,
  row,
  scrollBy,
  scrollToShow,
  stubDaemon,
  transcript,
} from "@/test/browser-console"
import { aSnapshot, aToolStep, aTurn, text } from "@/test/trajectory"

/** Turns with a prompt of their own and an answer taller than the box. */
function tallTurns(count: number): TurnDto[] {
  return Array.from({ length: count }, (_, index) =>
    aTurn({
      prompt: {
        brief: null,
        id: `p${index}`,
        content: text(`Prompt ${index + 1}`),
        source: "console",
      },
      answer: text(`Answer ${index + 1}\n\n${lines(30)}`),
    }),
  )
}

function input(): HTMLElement {
  return screen.getByRole("textbox", { name: "Message the agent" })
}

function cursor(): HTMLElement {
  const found = transcript().querySelector<HTMLElement>("[data-cursor]")
  if (!found) throw new Error("no item has the cursor")
  return found
}

function prompt(turn: TurnDto): HTMLElement {
  const found = article(turn).querySelector<HTMLElement>(`[data-item="prompt:${turn.id}"]`)
  if (!found) throw new Error(`turn ${turn.id} has no prompt row`)
  return found
}

/** Whether `element` shows whole or in part in the box. */
function inView(element: Element): boolean {
  const top = offset(element)
  const bottom = top + element.getBoundingClientRect().height
  return bottom > 0 && top < transcript().clientHeight
}

it("shows in view each item a cursor move lands on", async () => {
  stubDaemon()
  const turns = tallTurns(4)
  mountConsole(aSnapshot(turns))
  await frames()
  transcript().focus()
  await frames()

  await userEvent.keyboard("{Home}")
  await frames()
  expect(cursor().getAttribute("data-item")).toBe(`prompt:${turns[0]?.id}`)
  expect(inView(cursor())).toBe(true)

  for (let step = 0; step < 3; step += 1) {
    await userEvent.keyboard("{ArrowDown}")
    await frames()
    expect(inView(cursor())).toBe(true)
  }

  await userEvent.keyboard("{End}")
  await frames()
  expect(inView(cursor())).toBe(true)
  expect(fromEnd()).toBeLessThan(1)

  // Going up, each item shows from its top row.
  for (let step = 0; step < 6; step += 1) {
    await userEvent.keyboard("{ArrowUp}")
    await frames()
    expect(offset(cursor())).toBeGreaterThanOrEqual(-1)
    expect(inView(cursor())).toBe(true)
  }
})

it("moves the transcript by one view height with PgUp and PgDn from the input and from the transcript", async () => {
  stubDaemon()
  mountConsole(aSnapshot(tallTurns(4)))
  await frames()
  const box = transcript()

  for (const zone of [input, transcript]) {
    zone().focus()
    const end = box.scrollTop
    await userEvent.keyboard("{PageUp}")
    await frames()
    expect(end - box.scrollTop).toBeGreaterThan(box.clientHeight / 2)
    expect(end - box.scrollTop).toBeLessThanOrEqual(box.clientHeight)
    await userEvent.keyboard("{PageDown}")
    await frames()
    expect(fromEnd()).toBeLessThan(1)
  }
})

it("returns the view to follow on End in an empty input, and moves the caret only in an input with text", async () => {
  stubDaemon()
  mountConsole(aSnapshot(tallTurns(4)))
  await frames()
  input().focus()

  await userEvent.keyboard("{PageUp}")
  await frames()
  expect(fromEnd()).toBeGreaterThan(100)
  await userEvent.keyboard("{End}")
  await frames()
  expect(fromEnd()).toBeLessThan(1)

  await userEvent.keyboard("draft{Home}{PageUp}")
  await frames()
  const held = fromEnd()
  expect(held).toBeGreaterThan(100)
  await userEvent.keyboard("{End}")
  await frames()
  expectNear(fromEnd(), held)
  expect((input() as HTMLTextAreaElement).selectionStart).toBe("draft".length)
})

it("draws nothing over the top of the transcript: a turn's prompt row scrolls away with its turn", async () => {
  stubDaemon()
  const turns = tallTurns(4)
  mountConsole(aSnapshot(turns))
  await frames()
  const second = turns[1] as TurnDto

  // The prompt of the second turn scrolls above the top; its answer fills the view.
  await scrollBy(offset(prompt(second)) + 200)
  await frames()
  expect(offset(prompt(second))).toBeLessThan(0)

  // The first row of the view is the turn's own answer, not a copy of its prompt.
  const box = transcript().getBoundingClientRect()
  const top = document.elementFromPoint(box.left + box.width / 2, box.top + 2)
  expect(top && article(second).contains(top)).toBe(true)
  expect(screen.queryByRole("button", { name: /Show the start of the turn/ })).toBeNull()
})

it("jumps to the previous prompt and the next prompt with Alt+PgUp, Alt+PgDn and the header controls", async () => {
  stubDaemon()
  const turns = tallTurns(4)
  mountConsole(aSnapshot(turns))
  await frames()
  const [, second, third, fourth] = turns as [TurnDto, TurnDto, TurnDto, TurnDto]
  transcript().focus()

  await userEvent.keyboard("{Alt>}{PageUp}{/Alt}")
  await frames()
  expect(inView(prompt(fourth))).toBe(true)
  expect(offset(prompt(fourth))).toBeLessThan(transcript().clientHeight / 4)

  await userEvent.click(screen.getByRole("button", { name: "Previous prompt" }))
  await frames()
  expect(inView(prompt(third))).toBe(true)
  expect(offset(prompt(third))).toBeLessThan(transcript().clientHeight / 4)

  transcript().focus()
  await userEvent.keyboard("{Alt>}{PageUp}{/Alt}")
  await frames()
  expect(offset(prompt(second))).toBeLessThan(transcript().clientHeight / 4)
  expect(inView(prompt(second))).toBe(true)

  await userEvent.click(screen.getByRole("button", { name: "Next prompt" }))
  await frames()
  expect(inView(prompt(third))).toBe(true)
  expect(offset(prompt(third))).toBeLessThan(transcript().clientHeight / 4)
})

it("keeps the scroll place when an image opens at full size and closes", async () => {
  stubDaemon()
  const image =
    "data:image/svg+xml;utf8," +
    encodeURIComponent(
      '<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><rect width="40" height="40"/></svg>',
    )
  const turns = tallTurns(3)
  const middle = aTurn({ answer: [{ type: "image", uri: image }] })
  mountConsole(aSnapshot([turns[0] as TurnDto, middle, turns[1] as TurnDto, turns[2] as TurnDto]))
  await frames()
  await scrollBy(offset(article(middle)) - 100)
  await frames()
  // An open dialog hides the console from the accessibility tree: keep the box itself.
  const box = transcript()
  const drawn = article(middle)
  const place = () => drawn.getBoundingClientRect().top - box.getBoundingClientRect().top
  const top = box.scrollTop
  const at = place()

  await userEvent.click(screen.getByRole("button", { name: /Open image/ }))
  await expect.poll(() => screen.queryByRole("dialog", { name: "Full-size image" })).not.toBeNull()
  await frames()
  expectNear(box.scrollTop, top)
  expectNear(place(), at)

  await userEvent.keyboard("{Escape}")
  await expect.poll(() => screen.queryByRole("dialog", { name: "Full-size image" })).toBeNull()
  await frames()
  expectNear(box.scrollTop, top)
  expectNear(place(), at)
})

it("shows an edit's diff from the first row of the view when it does not fit, in a held view", async () => {
  const replies = stubDaemon()
  const turns = tallTurns(3)
  const base = aTurn()
  const edit = aToolStep(base.id, { kind: "edit", title: "Edit src/app.ts" })
  const middle = { ...base, steps: [edit], segments: [aRun(edit as StepDto)] }
  replies.details[edit.id] = {
    type: "diff",
    files: [
      {
        path: "src/app.ts",
        language: "typescript",
        old_text: null,
        new_text: null,
        unified: `--- src/app.ts\n+++ src/app.ts\n@@ -1,12 +1,12 @@\n${lines(12)
          .split("\n")
          .map((line) => `-${line}\n+${line} changed`)
          .join("\n")}\n`,
      },
    ],
  }
  replies.steps[middle.id] = [edit]
  mountConsole(aSnapshot([turns[0] as TurnDto, middle, turns[1] as TurnDto, turns[2] as TurnDto]))
  await frames()
  const handle = article(middle).querySelector<HTMLElement>("[data-run-handle]")
  if (!handle) throw new Error("the turn has no run")
  await scrollToShow(handle)
  await userEvent.click(handle)
  await expect
    .poll(() => transcript().querySelector(`button[data-step-id="${edit.id}"]`))
    .not.toBeNull()
  await frames()
  await scrollBy(offset(row(edit)) - 150)
  await frames()
  const top = transcript().scrollTop
  const at = offset(row(edit))

  await userEvent.click(row(edit))
  await expect
    .poll(() => transcript().querySelector(`[data-step-detail="${edit.id}"] .cm-content`))
    .not.toBeNull()
  await frames()
  // The diff is taller than the view: the head moves up to the first row of the view.
  expectNear(offset(row(edit)), 0)
  expect(transcript().scrollTop).toBeGreaterThan(top)
  expect(at).toBeGreaterThan(1)
})

it("shows an edit in one column on a narrow pane, and its two sides next to each other on a wide one", async () => {
  const replies = stubDaemon()
  const base = aTurn()
  const edit = aToolStep(base.id, { kind: "edit", title: "Edit src/app.ts" })
  const turn = { ...base, steps: [edit], segments: [aRun(edit as StepDto)] }
  replies.steps[turn.id] = [edit]
  replies.details[edit.id] = {
    type: "diff",
    files: [
      {
        path: "src/app.ts",
        language: "typescript",
        old_text: null,
        new_text: null,
        unified: "--- src/app.ts\n+++ src/app.ts\n@@ -1,2 +1,2 @@\n keep\n-before\n+after\n",
      },
    ],
  }
  mountConsole(aSnapshot([turn]))
  await frames()
  const handle = article(turn).querySelector<HTMLElement>("[data-run-handle]")
  if (!handle) throw new Error("the turn has no run")
  await userEvent.click(handle)
  await expect
    .poll(() => transcript().querySelector(`button[data-step-id="${edit.id}"]`))
    .not.toBeNull()
  await userEvent.click(row(edit))
  const detail = () => transcript().querySelector(`[data-step-detail="${edit.id}"]`) as HTMLElement
  await expect.poll(() => detail()?.querySelector(".cm-content")).not.toBeNull()
  const shows = (selector: string) => {
    const found = detail().querySelector(selector)
    return found !== null && found.getBoundingClientRect().height > 0
  }

  // The console of a session panel, 560 CSS pixels wide: the one-column diff.
  expect(shows(".cm-content")).toBe(true)
  expect(shows("[data-side-diff]")).toBe(false)

  // A wide pane: the old and the new lines, side by side.
  await page.viewport(1200, 720)
  onTestFinished(() => page.viewport(640, 720))
  const frame = transcript().closest<HTMLElement>('[style*="width: 560px"]')
  if (!frame) throw new Error("no frame around the console")
  frame.style.width = "1100px"
  await frames()
  expect(shows("[data-side-diff]")).toBe(true)
  expect(shows(".cm-content")).toBe(false)
  const before = detail().querySelector('[data-side-diff] [data-diff-side="old"]:not(:empty)')
  const after = detail().querySelector('[data-side-diff] [data-diff-side="new"]:not(:empty)')
  expect(before?.textContent).toBe("keep")
  // The changed row pairs the removed line with the line that replaces it, on one row.
  const rowOf = (text: string, side: "old" | "new") =>
    [...detail().querySelectorAll(`[data-side-diff] [data-diff-side="${side}"]`)].find(
      (cell) => cell.textContent === text,
    ) as HTMLElement
  expect(after?.textContent).toBe("keep")
  expectNear(
    rowOf("before", "old").getBoundingClientRect().top,
    rowOf("after", "new").getBoundingClientRect().top,
  )
  expect(
    rowOf("after", "new").getBoundingClientRect().left -
      rowOf("before", "old").getBoundingClientRect().left,
  ).toBeGreaterThan(300)
})

it("keeps the browser's focus order: Shift+Tab reaches the transcript, Tab walks on to the input, and Escape moves between the zones", async () => {
  stubDaemon()
  mountConsole(aSnapshot(tallTurns(2)))
  await frames()
  input().focus()

  // Shift+Tab walks back from the input to the transcript, one tab stop at a time.
  let steps = 0
  while (document.activeElement !== transcript() && steps < 20) {
    await userEvent.keyboard("{Shift>}{Tab}{/Shift}")
    steps += 1
  }
  expect(document.activeElement).toBe(transcript())
  // Tab is never trapped: it walks on through the rows of the transcript and reaches the input.
  steps = 0
  while (document.activeElement !== input() && steps < 60) {
    await userEvent.keyboard("{Tab}")
    steps += 1
  }
  expect(document.activeElement).toBe(input())
  transcript().focus()

  // Escape gives the keys to the input, and Escape from the idle empty input gives them back.
  await userEvent.keyboard("{Escape}")
  expect(document.activeElement).toBe(input())
  await userEvent.keyboard("{Escape}")
  expect(document.activeElement).toBe(transcript())
})
