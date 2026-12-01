/**
 * Older turns load above the view, and a new pane puts the place back (spec
 * 015, rules 96, 96c and 99h). Proven with real layout in Chromium and WebKit:
 * each test mounts the console in a box of 560 by 480 CSS pixels
 * (`@/test/browser-console`).
 */

import { screen, within } from "@testing-library/react"
import { expect, it } from "vitest"
import { userEvent } from "vitest/browser"

import type { TurnDto } from "@/api"
import {
  article,
  dragScrollBar,
  expectNear,
  filler,
  frames,
  holdBack,
  jump,
  lines,
  mountAgain,
  mountConsole,
  OTHER_SESSION_ID,
  offset,
  open,
  SESSION_ID,
  scrollBy,
  shareAbove,
  showSession,
  stream,
  stubDaemon,
  transcript,
  turnAtTop,
} from "@/test/browser-console"
import { aSnapshot, aToolStep, aTurn, text } from "@/test/trajectory"

it("keeps the view in place while older turns load above it", async () => {
  const replies = stubDaemon()
  const older = filler(4, 1)
  const turns = filler(6, 5)
  replies.older.push(aSnapshot(older, { rev: 0, has_older: false }))
  const read = holdBack()
  replies.held["/trajectory"] = read.wait
  mountConsole(aSnapshot(turns, { has_older: true }))
  await frames()

  dragScrollBar(transcript(), 0)
  await frames()
  const first = turns[0] as TurnDto
  const at = offset(article(first))
  read.release()
  await expect
    .poll(() => transcript().querySelector(`[data-turn-id="${older[0]?.id}"]`))
    .not.toBeNull()
  await frames()

  expectNear(offset(article(first)), at)
  expect(transcript().scrollTop).toBeGreaterThan(0)
  // A page of older turns is not new output.
  expect(jump()?.textContent).not.toContain("New output")
})

it("loads older turns while the turns fit the box", async () => {
  const replies = stubDaemon()
  const older = filler(2, 1)
  const newest = aTurn({ answer: text("Short") })
  replies.older.push(aSnapshot(older, { rev: 0, has_older: false }))
  mountConsole(aSnapshot([newest], { has_older: true }))

  await expect
    .poll(() => transcript().querySelector(`[data-turn-id="${older[0]?.id}"]`))
    .not.toBeNull()
})

it("puts the place back after a change of tab and a return to the session", async () => {
  stubDaemon()
  const turns = filler(10)
  mountConsole(aSnapshot(turns))
  await frames()
  dragScrollBar(transcript(), 333)
  await frames()
  const held = turnAtTop(turns)

  mountAgain(aSnapshot(turns))
  await frames()
  expectNear(offset(article(held.turn)), held.at)
  expect(jump()).not.toBeNull()

  showSession(OTHER_SESSION_ID, aSnapshot(filler(3, 20)))
  await frames()
  showSession(SESSION_ID, aSnapshot(turns))
  await frames()
  expectNear(offset(article(held.turn)), held.at)
})

it("puts the same part of the block at the top through Expand and Collapse", async () => {
  stubDaemon()
  const turns = filler(10)
  mountConsole(aSnapshot(turns))
  await frames()
  dragScrollBar(transcript(), 333)
  await frames()
  const held = turnAtTop(turns)
  const share = shareAbove(held.turn)

  await userEvent.click(screen.getByRole("button", { name: "Expand the console" }))
  await screen.findByRole("dialog", { name: "Session console" })
  open(aSnapshot(turns))
  await frames()
  expect(shareAbove(held.turn)).toBeCloseTo(share, 1)

  await userEvent.click(
    screen.getByRole("button", { name: "Collapse the console back into the panel" }),
  )
  await expect.poll(() => screen.queryByRole("dialog")).toBeNull()
  open(aSnapshot(turns))
  await frames()
  expectNear(offset(article(held.turn)), held.at)
})

it("keeps a restored block at its offset while output grows it", async () => {
  stubDaemon()
  const turns = filler(10)
  mountConsole(aSnapshot(turns))
  await frames()
  dragScrollBar(transcript(), 333)
  await frames()
  const held = turnAtTop(turns)
  expect(held.at).toBeLessThan(0)

  mountAgain(aSnapshot(turns))
  await frames()
  expectNear(offset(article(held.turn)), held.at)
  await stream([
    { op: "turn_upsert", turn: { ...held.turn, answer: text(`Grown\n\n${lines(20)}`) } },
  ])

  expectNear(offset(article(held.turn)), held.at)
})

it("puts the place back once a new pane loads back the older turns", async () => {
  const replies = stubDaemon()
  const older = filler(4, 1)
  const turns = filler(6, 5)
  const page = aSnapshot(older, { rev: 0, has_older: false })
  replies.older.push(page, page)
  mountConsole(aSnapshot(turns, { has_older: true }))
  await frames()
  dragScrollBar(transcript(), 0)
  await expect
    .poll(() => transcript().querySelector(`[data-turn-id="${older[0]?.id}"]`))
    .not.toBeNull()
  await frames()
  dragScrollBar(transcript(), 120)
  await frames()
  const held = turnAtTop(older)

  mountAgain(aSnapshot(turns, { has_older: true }))
  await expect
    .poll(() => transcript().querySelector(`[data-turn-id="${older[0]?.id}"]`))
    .not.toBeNull()
  await frames()

  expectNear(offset(article(held.turn)), held.at)
})

it("puts the place back once the open folds of a new pane read their rows", async () => {
  const replies = stubDaemon()
  const turns = filler(8)
  const folded = turns[1] as TurnDto
  replies.steps[folded.id] = Array.from({ length: 10 }, () => aToolStep(folded.id))
  mountConsole(aSnapshot(turns))
  await frames()
  dragScrollBar(transcript(), 0)
  await frames()
  await userEvent.click(within(article(folded)).getAllByRole("button")[0] as HTMLElement)
  await expect.poll(() => article(folded).querySelectorAll("[data-step-id]").length).toBe(10)
  // The reader reads the turn under the open fold.
  const below = turns[3] as TurnDto
  await scrollBy(offset(article(below)) + 30)
  const at = offset(article(below))

  const read = holdBack()
  replies.held[`/turns/${folded.id}/steps`] = read.wait
  mountAgain(aSnapshot(turns))
  await frames()
  read.release()
  await expect.poll(() => article(folded).querySelectorAll("[data-step-id]").length).toBe(10)
  await frames()

  expectNear(offset(article(below)), at)
})
