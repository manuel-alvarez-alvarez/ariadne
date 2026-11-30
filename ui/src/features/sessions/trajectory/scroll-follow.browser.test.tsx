/**
 * The view follows the end, and the reader's scroll leaves and takes the follow
 * (spec 015, rules 96a and 96b). Proven with real layout in Chromium and
 * WebKit: each test mounts the console in a box of 560 by 480 CSS pixels
 * (`@/test/browser-console`).
 */

import { expect, it } from "vitest"
import { userEvent } from "vitest/browser"

import type { TurnDto } from "@/api"
import {
  article,
  expectNear,
  frames,
  fromEnd,
  jump,
  lines,
  offset,
  runningSession,
  scrollBy,
  stream,
  streamStep,
  transcript,
  turnAtTop,
} from "@/test/browser-console"
import { text } from "@/test/trajectory"

import { ScrollEngine } from "./scroll-engine"

it("follows the end while output streams", async () => {
  const { running } = await runningSession()
  expect(fromEnd()).toBeLessThan(1)

  for (let index = 0; index < 4; index += 1) {
    await streamStep(running)
    expect(fromEnd()).toBeLessThan(1)
  }
  expect(jump()).toBeNull()
})

it("holds the block at the top while output arrives under it and a turn above it grows", async () => {
  const { earlier, running } = await runningSession()
  await scrollBy(-200)
  const held = turnAtTop(earlier)
  const top = transcript().scrollTop

  await streamStep(running)
  await streamStep(running)
  expectNear(offset(article(held.turn)), held.at)
  expectNear(transcript().scrollTop, top)

  // The first turn, above the view, grows by thirty lines.
  const first = earlier[0] as TurnDto
  await stream([{ op: "turn_upsert", turn: { ...first, answer: text(lines(30)) } }])
  expectNear(offset(article(held.turn)), held.at)
})

it("leaves follow when the reader scrolls up by two pixels", async () => {
  const { running } = await runningSession()
  await scrollBy(-2)
  expect(jump()).not.toBeNull()
  const top = transcript().scrollTop

  await streamStep(running)
  expectNear(transcript().scrollTop, top)
})

it("leaves follow when the wheel turns up", async () => {
  await runningSession()
  await userEvent.wheel(transcript(), { delta: { y: -120 } })
  await expect.poll(() => jump()).not.toBeNull()
})

it("keeps following at a fractional scroll position at the end", async () => {
  const { running } = await runningSession()
  const box = transcript()
  box.scrollTop = box.scrollHeight - box.clientHeight - 0.5
  await frames()
  expect(jump()).toBeNull()

  await streamStep(running)
  expect(fromEnd()).toBeLessThan(1)
})

it("follows again once the reader scrolls back to the end", async () => {
  const { running } = await runningSession()
  await scrollBy(-300)
  expect(jump()).not.toBeNull()

  transcript().scrollTop = transcript().scrollHeight
  await frames()
  expect(jump()).toBeNull()
  await streamStep(running)
  expect(fromEnd()).toBeLessThan(1)
})

it("keeps the place of a reader whose scroll the box has not told of when output arrives", async () => {
  const { running } = await runningSession()
  const box = transcript()
  box.scrollTop -= 100
  const top = box.scrollTop
  // The stream comes before the box tells of the scroll, which a frame brings.
  await streamStep(running)

  expectNear(box.scrollTop, top)
  expect(jump()).not.toBeNull()
})

it("moves by one view height, and follows once a move reaches the end", async () => {
  const { running } = await runningSession()
  const engine = new ScrollEngine("a page test")
  // The engine of a test watches the same box as the console's own.
  const box = transcript()
  engine.attach(box, box.firstElementChild as HTMLElement, box.lastElementChild as HTMLElement)
  const end = box.scrollTop

  engine.page(false)
  expect(end - box.scrollTop).toBeGreaterThan(box.clientHeight / 2)
  expect(end - box.scrollTop).toBeLessThan(box.clientHeight)
  expect(engine.state().following).toBe(false)

  engine.page(true)
  await frames()
  expect(engine.state().following).toBe(true)
  await streamStep(running)
  expect(fromEnd()).toBeLessThan(1)
  engine.attach(null, null, null)
})
