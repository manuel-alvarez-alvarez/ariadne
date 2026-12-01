/**
 * The follow of the transcript (spec 015, rules 96a to 96d and 96f): what
 * keeps it, what stops it, and what starts it again. Proven with real layout
 * in Chromium and WebKit, with real wheel, key and mouse input
 * (`@/test/browser-console`).
 */

import { screen } from "@testing-library/react"
import { expect, it, onTestFinished } from "vitest"
import { userEvent } from "vitest/browser"

import type { StepDto, TurnDto } from "@/api"
import {
  aRun,
  article,
  dragScrollBar,
  expectNear,
  filler,
  frames,
  fromEnd,
  jump,
  mountConsole,
  mountDocked,
  offset,
  type Replies,
  runningSession,
  streamEachFrame,
  streamNow,
  streamStep,
  stubDaemon,
  transcript,
  turnAtTop,
  turnWheel,
} from "@/test/browser-console"
import { aSnapshot, aToolStep, aTurn } from "@/test/trajectory"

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

  for (let frame = 0; frame < 20; frame += 1) {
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
  await frames(30)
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

it("starts the follow again on a scroll down to within 2 px of the end, and not 3 px from it", async () => {
  const { running } = await runningSession()
  await turnWheel(-100, 1)
  expect(jump()).not.toBeNull()

  await turnWheel(Math.round(fromEnd()) - 3, 1)
  expectNear(fromEnd(), 3)
  expect(jump()).not.toBeNull()
  // New output does not start the follow.
  const top = transcript().scrollTop
  await streamStep(running)
  expectNear(transcript().scrollTop, top)
  expect(jump()).not.toBeNull()

  await turnWheel(Math.round(fromEnd()) - 1, 1)
  expect(fromEnd()).toBeLessThan(2)
  expect(jump()).toBeNull()
  await streamStep(running)
  expect(fromEnd()).toBeLessThan(1)
})

it("starts the follow again on Jump to latest and on End, and not on new output", async () => {
  const { running } = await runningSession()
  await turnWheel(-200, 1)
  for (let index = 0; index < 3; index += 1) await streamStep(running)
  await frames(20)
  expect(jump()).not.toBeNull()
  expect(fromEnd()).toBeGreaterThan(100)

  await userEvent.click(jump() as HTMLElement)
  await frames()
  expect(jump()).toBeNull()
  expect(fromEnd()).toBeLessThan(1)

  await turnWheel(-200, 1)
  expect(jump()).not.toBeNull()
  input().focus()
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
