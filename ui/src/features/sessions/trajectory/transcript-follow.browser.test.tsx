/**
 * The follow of the transcript (desktop-app, "One writer
 * of the transcript scroll offset", "Scroll up that stops the follow", "Causes that
 * stop the follow", "Causes that resume the follow", "Send of a prompt moves the view
 * to the end"): what
 * keeps it, what stops it, and what starts it again. Proven with real layout
 * in Chromium and WebKit, with real wheel, key and mouse input
 * (`@/test/browser-console`).
 */

import { screen } from "@testing-library/react"
import { expect, it, onTestFinished } from "vitest"
import { server, userEvent } from "vitest/browser"

import type { StepDto, TurnDto } from "@/api"
import {
  aRun,
  article,
  dragOver,
  dragScrollBar,
  expectNear,
  filler,
  frames,
  fromEnd,
  jump,
  lines,
  mountConsole,
  mountDocked,
  offset,
  type Replies,
  runningSession,
  stream,
  streamEachFrame,
  streamNow,
  streamStep,
  stubDaemon,
  touchDrag,
  touchTap,
  transcript,
  turnAtTop,
  turnWheel,
} from "@/test/browser-console"
import { aSnapshot, aToolStep, aTurn, text } from "@/test/trajectory"

function input(): HTMLElement {
  return screen.getByRole("textbox", { name: "Message the agent" })
}

/** A turn with one run of `count` ended steps, whose steps the daemon reads by the turn. */
function aTurnWithRun(replies: Replies, count: number) {
  const base = aTurn()
  const tools = Array.from({ length: count }, () => aToolStep(base.id))
  const turn = { ...base, segments: [aRun(tools[0] as StepDto, tools.length)] }
  replies.steps[turn.id] = tools
  return turn
}

function runHandle(turn: TurnDto): HTMLElement {
  const found = article(turn).querySelector<HTMLElement>("[data-run-handle]")
  if (!found) throw new Error(`turn ${turn.id} has no run`)
  return found
}

/** The view follows again, by End from an empty input. */
async function followAgain() {
  input().focus()
  await userEvent.keyboard("{End}")
  await frames()
  expect(jump()).toBeNull()
}

it("keeps the last line in view at once on each new output, with no animation", async () => {
  const { running } = await runningSession()
  expect(getComputedStyle(transcript()).scrollBehavior).toBe("auto")
  expect(fromEnd()).toBeLessThan(1)

  for (let index = 0; index < 4; index += 1) {
    streamNow([{ op: "item_upsert", step: aToolStep(running.id) }])
    // The move is made before the next frame: no frame shows the view off the end.
    await Promise.resolve()
    expect(fromEnd()).toBeLessThan(1)
  }
  await frames()
  expect(fromEnd()).toBeLessThan(1)
  expect(jump()).toBeNull()
})

it("follows the end in the docked panel while the agent writes on each frame", async () => {
  stubDaemon()
  const running = aTurn({ state: "running", ended_at: null, answer: [] })
  mountDocked(aSnapshot([...filler(), running]), "running")
  await frames()
  onTestFinished(streamEachFrame(running))

  for (let frame = 0; frame < 8; frame += 1) {
    await frames(1)
    expect(fromEnd()).toBeLessThan(1)
  }
  expect(jump()).toBeNull()
})

it("stops the follow at once on a wheel turn up of one pixel, and the view never returns to the end by itself", async () => {
  stubDaemon()
  const earlier = filler()
  const running = aTurn({ state: "running", ended_at: null, answer: [] })
  mountDocked(aSnapshot([...earlier, running]), "running")
  await frames()
  onTestFinished(streamEachFrame(running))
  await frames(3)

  await turnWheel(-1, 1)
  expect(jump()).not.toBeNull()
  const held = turnAtTop([...earlier, running])

  // The agent writes on each frame, and no timer brings the view back.
  await frames(6)
  expect(jump()).not.toBeNull()
  expect(fromEnd()).toBeGreaterThan(50)
  expectNear(offset(article(held.turn)), held.at)
})

it("stops the follow on PageUp, ArrowUp and Home", async () => {
  const { running } = await runningSession()

  for (const key of ["{PageUp}", "{ArrowUp}", "{Home}"]) {
    transcript().focus()
    await userEvent.keyboard(key)
    await frames()
    expect(jump()).not.toBeNull()
    const top = transcript().scrollTop
    await streamStep(running)
    expectNear(transcript().scrollTop, top)
    await followAgain()
  }
})

it("stops the follow when the reader moves the scroll bar up by one pixel", async () => {
  const { running } = await runningSession()
  const box = transcript()
  const end = box.scrollTop

  await dragScrollBar(box, end - 1)
  await frames()
  expect(jump()).not.toBeNull()
  expect(box.scrollTop).toBe(end - 1)

  await streamStep(running)
  expect(box.scrollTop).toBe(end - 1)
})

it.runIf(server.browser === "chromium")(
  "stops the follow when the reader moves the scroll bar up by less than one pixel",
  async () => {
    // At 110% zoom Chromium keeps a fractional offset; WebKit keeps whole pixels.
    document.documentElement.style.zoom = "1.1"
    onTestFinished(() => {
      document.documentElement.style.zoom = ""
    })
    const { running } = await runningSession()
    const box = transcript()
    const end = box.scrollTop

    await dragScrollBar(box, end - 0.5)
    await frames()
    const moved = end - box.scrollTop
    expect(moved).toBeGreaterThan(0)
    expect(moved).toBeLessThan(1)
    expect(jump()).not.toBeNull()

    const top = box.scrollTop
    await streamStep(running)
    expect(box.scrollTop).toBe(top)
  },
)

it.runIf(server.browser === "chromium")(
  "stops the follow on a touch that scrolls the view up",
  async () => {
    const { running } = await runningSession()

    // The native scroll takes the touch over and cancels its pointer before the box moves.
    await touchDrag(transcript(), 150)
    // The fling of the touch goes on after the finger lifts: wait for the box to rest.
    let rested = 0
    for (let frame = 0; frame < 90 && rested < 3; frame += 1) {
      const last = transcript().scrollTop
      await frames(1)
      rested = transcript().scrollTop === last ? rested + 1 : 0
    }
    expect(jump()).not.toBeNull()
    expect(fromEnd()).toBeGreaterThan(50)

    const top = transcript().scrollTop
    await streamStep(running)
    expectNear(transcript().scrollTop, top)
  },
)

it.runIf(server.browser === "chromium")(
  "keeps the follow when a row takes the focus by itself just after a tap on the text",
  async () => {
    const { earlier } = await runningSession()
    const box = transcript()

    // A tap does not move: it gives no move of the box to the reader.
    await touchTap(article(earlier.at(-1) as TurnDto).querySelector("p") as HTMLElement)
    expect(fromEnd()).toBeLessThan(1)
    const row = box.querySelector<HTMLElement>("article button")
    if (!row) throw new Error("no row to focus")
    row.focus()
    await frames()

    expect(fromEnd()).toBeLessThan(1)
    expect(jump()).toBeNull()
  },
)

it("stops the follow when the reader opens a block or moves the cursor", async () => {
  const replies = stubDaemon()
  // Made in order: each id sorts after the ones made before it.
  const before = filler()
  const turn = aTurnWithRun(replies, 3)
  const running = aTurn({ state: "running", ended_at: null, answer: [] })
  mountConsole(aSnapshot([...before, turn, running]), "running")
  await frames()
  expect(jump()).toBeNull()

  // An open.
  await userEvent.click(runHandle(turn))
  await expect.poll(() => article(turn).querySelectorAll("[data-step-id]").length).toBe(3)
  await frames()
  expect(jump()).not.toBeNull()
  await followAgain()

  // A cursor move on a row, with the item already in view.
  transcript().focus()
  await frames()
  await userEvent.keyboard("{ArrowUp}")
  await frames()
  expect(jump()).not.toBeNull()
  const top = transcript().scrollTop
  await streamStep(running)
  expectNear(transcript().scrollTop, top)
})

it("keeps the follow when the box moves with no input of the reader", async () => {
  const { running } = await runningSession()
  const box = transcript()

  // The box moves up by itself as rows are drawn, with no input of the reader.
  streamNow([{ op: "item_upsert", step: aToolStep(running.id) }])
  box.scrollTop -= 200
  await frames()
  expect(fromEnd()).toBeLessThan(1)
  expect(jump()).toBeNull()

  // A row above the view takes the focus from the page, and the box scrolls to it.
  const row = box.querySelector<HTMLElement>("article button")
  if (!row) throw new Error("no row to focus")
  expect(offset(row)).toBeLessThan(0)
  row.focus()
  await frames()
  expect(fromEnd()).toBeLessThan(1)
  expect(jump()).toBeNull()

  // The view gets shorter, and then taller.
  const frame = box.closest("[data-console]")?.parentElement as HTMLElement
  frame.style.height = "380px"
  await frames()
  expect(fromEnd()).toBeLessThan(1)
  frame.style.height = "480px"
  await frames()
  expect(fromEnd()).toBeLessThan(1)
  expect(jump()).toBeNull()

  await streamStep(running)
  expect(fromEnd()).toBeLessThan(1)
})

it("keeps the follow when the box moves up by itself just after a click on the text", async () => {
  const { earlier, running } = await runningSession()
  const box = transcript()
  const paragraph = article(earlier.at(-1) as TurnDto).querySelector("p") as HTMLElement

  // A plain click on the text moves no box: it is no scroll of the reader.
  await dragOver(paragraph, 0)
  streamNow([{ op: "item_upsert", step: aToolStep(running.id) }])
  box.scrollTop -= 200
  await frames()

  expect(fromEnd()).toBeLessThan(1)
  expect(jump()).toBeNull()
})

it("keeps the follow when a row takes the focus by itself just after a wheel turn down at the end", async () => {
  await runningSession()
  const box = transcript()

  // A turn down at the end moves nothing, and gives no move up to the reader.
  await turnWheel(100, 1, 2)
  expect(fromEnd()).toBeLessThan(1)
  const row = box.querySelector<HTMLElement>("article button")
  if (!row) throw new Error("no row to focus")
  row.focus()
  await frames()

  expect(fromEnd()).toBeLessThan(1)
  expect(jump()).toBeNull()
})

it("does not start the follow when the box moves down to the end by itself in a held view", async () => {
  const replies = stubDaemon()
  // Made in order: each id sorts after the ones made before it.
  const before = filler()
  const turn = aTurnWithRun(replies, 3)
  const running = aTurn({ state: "running", ended_at: null, answer: [] })
  mountConsole(aSnapshot([...before, turn, running]), "running")
  await frames()
  // An open holds the view, and moves no box.
  await userEvent.click(runHandle(turn))
  await expect.poll(() => article(turn).querySelectorAll("[data-step-id]").length).toBe(3)
  await frames()
  expect(jump()).not.toBeNull()

  const box = transcript()
  box.scrollTop = box.scrollHeight
  await frames()
  expect(jump()).not.toBeNull()
  await streamStep(running)
  expect(fromEnd()).toBeGreaterThan(1)
  expect(jump()).not.toBeNull()
})

it("does not start the follow on a scroll down to where the end was before new output", async () => {
  const { running } = await runningSession()
  await turnWheel(-100, 1)
  expect(jump()).not.toBeNull()
  const top = transcript().scrollTop
  const gap = fromEnd()

  // The agent writes twenty lines under the view.
  await stream([{ op: "turn_upsert", turn: { ...running, answer: text(lines(20)) } }])
  expect(fromEnd()).toBeGreaterThan(gap + 200)

  // The reader scrolls down by as much as the end was away before.
  await turnWheel(Math.round(gap), 1)
  expectNear(transcript().scrollTop, top + Math.round(gap))
  expect(jump()).not.toBeNull()
  expect(fromEnd()).toBeGreaterThan(200)
})

it("starts the follow again on a scroll down to within 2 px of the end, and not 3 px from it", async () => {
  const { running } = await runningSession()
  await turnWheel(-100, 1, 3)
  expect(jump()).not.toBeNull()

  await turnWheel(Math.round(fromEnd()) - 3, 1, 3)
  expectNear(fromEnd(), 3)
  expect(jump()).not.toBeNull()
  // New output does not start the follow.
  const top = transcript().scrollTop
  await streamStep(running)
  expectNear(transcript().scrollTop, top)
  expect(jump()).not.toBeNull()

  await turnWheel(Math.round(fromEnd()) - 1, 1, 3)
  expect(fromEnd()).toBeLessThan(2)
  expect(jump()).toBeNull()
  await streamStep(running)
  expect(fromEnd()).toBeLessThan(1)
})

it("starts the follow again on Jump to latest and on End, and not on new output", async () => {
  const { running } = await runningSession()
  await turnWheel(-200, 1, 3)
  await streamStep(running)
  await frames(5)
  expect(jump()).not.toBeNull()
  expect(fromEnd()).toBeGreaterThan(100)

  await userEvent.click(jump() as HTMLElement)
  await frames()
  expect(jump()).toBeNull()
  expect(fromEnd()).toBeLessThan(1)

  input().focus()
  await userEvent.keyboard("{PageUp}")
  await frames()
  expect(jump()).not.toBeNull()
  await userEvent.keyboard("{End}")
  await frames()
  expect(jump()).toBeNull()
  await streamStep(running)
  expect(fromEnd()).toBeLessThan(1)
})

it("moves the view to the end and follows on a send of a prompt", async () => {
  const { running } = await runningSession()
  await turnWheel(-300, 1)
  expect(jump()).not.toBeNull()

  await userEvent.fill(input(), "Carry on")
  await userEvent.keyboard("{Enter}")
  await frames()
  expect(jump()).toBeNull()
  expect(fromEnd()).toBeLessThan(1)

  await streamStep(running)
  expect(fromEnd()).toBeLessThan(1)
})
