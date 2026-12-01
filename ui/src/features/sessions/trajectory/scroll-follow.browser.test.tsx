/**
 * The view follows the end, and the reader's scroll leaves and takes the follow
 * (spec 015, rules 96a and 96b). Proven with real layout in Chromium and
 * WebKit: each test mounts the console in a box of 560 by 480 CSS pixels
 * (`@/test/browser-console`).
 */

import { expect, it, onTestFinished } from "vitest"
import { userEvent } from "vitest/browser"

import type { TurnDto } from "@/api"
import {
  article,
  dragScrollBar,
  expectNear,
  filler,
  frames,
  fromEnd,
  jump,
  lines,
  mountConsole,
  offset,
  runningSession,
  scrollBy,
  stream,
  streamStep,
  stubDaemon,
  transcript,
  turnAtTop,
} from "@/test/browser-console"
import { aSnapshot, aToolStep, aTurn, text } from "@/test/trajectory"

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

it("holds the block at the top while a block above it shrinks and one under it grows by as much", async () => {
  stubDaemon()
  // Made in order: each id sorts after the ones made before it.
  const first = filler(3)
  const above = aTurn({ answer: text(lines(12)) })
  const held = aTurn({ answer: text(`Held\n\n${lines(6)}`) })
  const below = aTurn({ answer: text(lines(4)) })
  mountConsole(aSnapshot([...first, above, held, below, ...filler(3, 10)]))
  await frames()
  // The reader puts the top of the held turn just above the top edge.
  await scrollBy(offset(article(held)) + 25)
  const at = offset(article(held))
  const height = transcript().scrollHeight

  // One update: the turn above loses eight lines, and the turn under gains eight.
  await stream([
    { op: "turn_upsert", turn: { ...above, answer: text(lines(4)) } },
    { op: "turn_upsert", turn: { ...below, answer: text(lines(12)) } },
  ])

  expect(transcript().scrollHeight).toBe(height)
  expectNear(offset(article(held)), at)
})

it("leaves follow when the reader scrolls up as the rows under the view shrink", async () => {
  stubDaemon()
  const earlier = filler()
  const last = aTurn({ answer: text(`Last\n\n${lines(10)}`) })
  mountConsole(aSnapshot([...earlier, last]))
  await frames()
  expect(fromEnd()).toBeLessThan(1)
  const box = transcript()
  const height = box.scrollHeight
  dragScrollBar(box, box.scrollTop - 100)
  const top = box.scrollTop
  const held = turnAtTop([...earlier, last])

  // The stream shortens the last turn before the box tells of the scroll.
  await stream([{ op: "turn_upsert", turn: { ...last, answer: text(`Last\n\n${lines(8)}`) } }])

  expect(box.scrollHeight).toBeLessThan(height - 20)
  expect(jump()).not.toBeNull()
  expectNear(box.scrollTop, top)
  expectNear(offset(article(held.turn)), held.at)
  expect(fromEnd()).toBeGreaterThan(20)
})

it("keeps following when the box moves its offset up by itself, with no input of the reader", async () => {
  const { running } = await runningSession()
  const box = transcript()

  // WebKit moves the offset of the box up as rows are drawn, and tells of it
  // as a scroll: no wheel turn, key or press made it.
  box.scrollTop -= 200
  await frames()
  expect(fromEnd()).toBeLessThan(1)
  expect(jump()).toBeNull()

  // The same move in the frame where output grows the rows.
  box.scrollTop -= 200
  await streamStep(running)
  expect(fromEnd()).toBeLessThan(1)
  expect(jump()).toBeNull()

  // The view still follows the next output.
  await streamStep(running)
  expect(fromEnd()).toBeLessThan(1)
})

it("leaves follow when the keyboard moves the focus to a row above the view", async () => {
  stubDaemon()
  const turns = filler()
  const first = turns[0] as TurnDto
  const step = aToolStep(first.id)
  mountConsole(aSnapshot([{ ...first, steps: [step], segments: [] }, ...turns.slice(1)]))
  await frames()
  expect(fromEnd()).toBeLessThan(1)
  const target = transcript().querySelector<HTMLElement>("button")
  if (!target) throw new Error("no row to focus")
  expect(offset(target)).toBeLessThan(0)

  target.focus()
  await frames()

  expect(jump()).not.toBeNull()
  expect(offset(target)).toBeGreaterThanOrEqual(-1)
  expect(offset(target)).toBeLessThan(transcript().clientHeight)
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

it("leaves follow when the reader scrolls up by one whole pixel", async () => {
  const { running } = await runningSession()
  const box = transcript()
  const end = box.scrollTop
  dragScrollBar(box, end - 1)
  await frames()
  expect(box.scrollTop).toBe(end - 1)
  expect(jump()).not.toBeNull()

  await streamStep(running)
  expect(box.scrollTop).toBe(end - 1)
})

it("keeps following where a zoom rounds the end of the box", async () => {
  // At 90% zoom, the end of the box falls between whole pixels of its offset.
  document.documentElement.style.zoom = "0.9"
  onTestFinished(() => {
    document.documentElement.style.zoom = ""
  })
  const { running } = await runningSession()
  const frame = transcript().closest("[data-console]")?.parentElement as HTMLElement
  for (let height = 480; height < 490 && Math.abs(fromEnd()) < 0.01; height += 0.5) {
    frame.style.height = `${height}px`
    await frames()
  }
  // The box is at its end, and that end is not a whole pixel from the top.
  expect(Math.abs(fromEnd())).toBeGreaterThan(0.01)
  expect(jump()).toBeNull()

  for (let index = 0; index < 3; index += 1) {
    await streamStep(running)
    expect(jump()).toBeNull()
    expect(Math.abs(fromEnd())).toBeLessThan(2)
  }

  await scrollBy(-100)
  expect(jump()).not.toBeNull()
  dragScrollBar(transcript(), transcript().scrollHeight)
  await frames()
  expect(jump()).toBeNull()
})
it("follows again once the reader scrolls back to the end", async () => {
  const { running } = await runningSession()
  await scrollBy(-300)
  expect(jump()).not.toBeNull()

  dragScrollBar(transcript(), transcript().scrollHeight)
  await frames()
  expect(jump()).toBeNull()
  await streamStep(running)
  expect(fromEnd()).toBeLessThan(1)
})

it("follows again when the reader reaches the end as a running tool adds a row", async () => {
  const { running } = await runningSession()
  await scrollBy(-300)
  expect(jump()).not.toBeNull()

  // The reader reaches the end, and a step of the running tool arrives before
  // the box tells of the scroll: the end moves past where the reader stopped.
  const box = transcript()
  dragScrollBar(box, box.scrollHeight)
  await streamStep(running)
  expect(jump()).toBeNull()
  expect(fromEnd()).toBeLessThan(1)

  for (let index = 0; index < 3; index += 1) {
    await streamStep(running)
    expect(jump()).toBeNull()
    expect(fromEnd()).toBeLessThan(1)
  }
})

it("keeps the place of a reader whose scroll the box has not told of when output arrives", async () => {
  const { running } = await runningSession()
  const box = transcript()
  dragScrollBar(box, box.scrollTop - 100)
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
