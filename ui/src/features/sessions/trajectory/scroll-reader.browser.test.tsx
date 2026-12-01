/**
 * The view moves only with the reader's scroll (spec 015, rule 96b), by real
 * wheel and key input, in the real height chain of the session panel: the
 * docked pane, its body, the session view, its tabs and the console
 * (`mountDocked`). Proven with real layout in Chromium and WebKit.
 *
 * The stream of these tests writes on each frame, before the engine pins the
 * end in the same frame: a test reads the end with `expect.poll`, which reads
 * between frames.
 */

import { expect, it, onTestFinished } from "vitest"
import { userEvent } from "vitest/browser"

import type { TurnDto } from "@/api"
import {
  article,
  expectNear,
  filler,
  frames,
  fromEnd,
  holdBack,
  jump,
  largestMoveBack,
  mountAgain,
  mountConsole,
  mountDocked,
  moved,
  offset,
  scrollBy,
  scrollToShow,
  streamEachFrame,
  stubDaemon,
  transcript,
  turnAtTop,
  turnWheel,
  watchScroll,
} from "@/test/browser-console"
import { aSnapshot, aToolStep, aTurn } from "@/test/trajectory"

/** A running session in the docked panel: turns that fill the box, and the running turn at the end. */
async function dockedSession() {
  stubDaemon()
  const earlier = filler()
  const running = aTurn({ state: "running", ended_at: null, answer: [] })
  mountDocked(aSnapshot([...earlier, running]), "running")
  await frames()
  return { earlier, running }
}

/** The agent writes a paragraph on each frame until the test ends, and the view follows it. */
async function streaming(running: TurnDto) {
  onTestFinished(streamEachFrame(running))
  await frames(3)
  // A read in a frame comes before that frame's pin: poll often, between frames.
  await expect.poll(fromEnd, { interval: 5 }).toBeLessThan(1)
  expect(jump()).toBeNull()
}

it("moves the view only with the wheel in the docked panel while output streams", async () => {
  const { running } = await dockedSession()
  await streaming(running)

  const up = watchScroll()
  await turnWheel(-8, 3, 2)
  const upward = up()
  expect(largestMoveBack(upward, true)).toBe(0)
  // The first turn can move the box before the first frame the watch reads.
  expect(moved(upward)).toBeLessThanOrEqual(-15)
  expect(moved(upward)).toBeGreaterThanOrEqual(-25)
  expect(jump()).not.toBeNull()

  const down = watchScroll()
  await turnWheel(6, 2, 2)
  const downward = down()
  expect(largestMoveBack(downward, false)).toBe(0)
  expect(moved(downward)).toBeGreaterThanOrEqual(5)
  expect(moved(downward)).toBeLessThanOrEqual(13)
})

it("moves the view only with the wheel in the docked panel in a quiet session", async () => {
  await dockedSession()
  const start = transcript().scrollTop

  const up = watchScroll()
  await turnWheel(-6, 4)
  expect(largestMoveBack(up(), true)).toBe(0)
  expectNear(transcript().scrollTop, start - 24)
  expect(jump()).not.toBeNull()

  const down = watchScroll()
  await turnWheel(6, 4)
  expect(largestMoveBack(down(), false)).toBe(0)
  expectNear(transcript().scrollTop, start)
  expect(jump()).toBeNull()
})

it("holds the place once the wheel stops while output streams, in the docked panel", async () => {
  const { earlier, running } = await dockedSession()
  await streaming(running)

  await turnWheel(-40, 3)
  const held = turnAtTop([...earlier, running])
  const top = transcript().scrollTop
  await frames(10)

  expect(fromEnd()).toBeGreaterThan(100)
  expectNear(transcript().scrollTop, top)
  expectNear(offset(article(held.turn)), held.at)
})

it("leaves follow on a wheel turn of less than one pixel while output streams", async () => {
  // At 110% zoom a turn of the wheel by 1 px moves the offset by 0.9 px.
  document.documentElement.style.zoom = "1.1"
  onTestFinished(() => {
    document.documentElement.style.zoom = ""
  })
  const { running } = await dockedSession()
  await streaming(running)

  const up = watchScroll()
  await turnWheel(-1, 6)
  const upward = up()

  expect(largestMoveBack(upward, true)).toBe(0)
  expect(moved(upward)).toBeLessThan(-2)
  expect(jump()).not.toBeNull()
})

it("leaves follow when a key scrolls the box up while output streams", async () => {
  const { running } = await dockedSession()
  await streaming(running)
  transcript().focus()

  const up = watchScroll()
  await userEvent.keyboard("{PageUp}")
  await frames(4)

  expect(largestMoveBack(up(), true)).toBe(0)
  expect(jump()).not.toBeNull()
  expect(fromEnd()).toBeGreaterThan(200)
})

it("keeps the reader's place when the kept place still waits for its rows", async () => {
  const replies = stubDaemon()
  const turns = filler(8)
  const turn = turns[2] as TurnDto
  replies.steps[turn.id] = Array.from({ length: 6 }, () => aToolStep(turn.id))
  mountConsole(aSnapshot(turns))
  await frames()
  await scrollToShow(article(turn))
  await userEvent.click(article(turn).querySelector("button") as HTMLElement)
  await expect.poll(() => article(turn).querySelectorAll("[data-step-id]").length).toBe(6)
  await scrollBy(-300)
  // The pane is mounted again: its kept place waits for the open run to read its steps.
  const read = holdBack()
  replies.held[`/turns/${turn.id}/steps`] = read.wait
  mountAgain(aSnapshot(turns))
  await frames()
  const start = transcript().scrollTop

  await turnWheel(50, 3)
  expectNear(transcript().scrollTop, start + 150)
  const held = turnAtTop(turns)
  read.release()
  await expect.poll(() => article(turn).querySelectorAll("[data-step-id]").length).toBe(6)
  await frames()

  expectNear(offset(article(held.turn)), held.at)
})
