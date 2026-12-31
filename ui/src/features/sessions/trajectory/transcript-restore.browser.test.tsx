/**
 * `Jump to latest` and its `New output` mark, and the place that a return
 * puts back (desktop-app, "Jump to latest", "First open of a
 * console"). Proven with real layout in
 * Chromium and WebKit, with real wheel and mouse input
 * (`@/test/browser-console`).
 */

import { screen } from "@testing-library/react"
import { expect, it } from "vitest"
import { userEvent } from "vitest/browser"

import type { TurnDto } from "@/api"
import {
  expectNear,
  filler,
  frames,
  fromEnd,
  holdBack,
  jump,
  lines,
  mountAgain,
  mountConsole,
  OTHER_SESSION_ID,
  offset,
  open,
  row,
  runningSession,
  SESSION_ID,
  scrollBy,
  section,
  showSession,
  stream,
  streamStep,
  stubDaemon,
  transcript,
  turnWheel,
} from "@/test/browser-console"
import { aSnapshot, aToolStep, aTurn, text } from "@/test/trajectory"

/** The item of a turn's answer. */
function answer(turn: TurnDto): HTMLElement {
  const found = transcript().querySelector<HTMLElement>(`[data-item="answer:${turn.id}"]`)
  if (!found) throw new Error(`turn ${turn.id} has no answer`)
  return found
}

/** Turns with a long answer each, and the one whose answer the reader puts at the top. */
function longTurns() {
  const turns = Array.from({ length: 8 }, (_, at) =>
    aTurn({ answer: text(`Answer ${at + 1}\n\n${lines(12)}`) }),
  )
  return { turns, top: turns[4] as TurnDto }
}

it("shows Jump to latest while the view does not follow, and New output once the agent writes", async () => {
  const { running } = await runningSession()
  expect(jump()).toBeNull()

  await turnWheel(-300, 1)
  expect(jump()).not.toBeNull()
  expect(jump()?.textContent).not.toContain("New output")
  await frames(10)
  expect(jump()?.textContent).not.toContain("New output")

  // An event of the agent that grows no row marks it too: the mark is no measure of pixels.
  const height = transcript().scrollHeight
  await stream([{ op: "turn_upsert", turn: running }])
  expect(transcript().scrollHeight).toBe(height)
  expect(jump()?.textContent).toContain("New output")

  await userEvent.click(jump() as HTMLElement)
  await frames()
  expect(jump()).toBeNull()
  expect(fromEnd()).toBeLessThan(1)
})

it("gives no New output mark for a late read of a step detail or a page of older turns", async () => {
  const replies = stubDaemon()
  const older = filler(3, 1)
  const before = filler(6, 10)
  const base = aTurn({ state: "running", ended_at: null, answer: [] })
  const tool = aToolStep(base.id, { status: "running", ended_at: null })
  const turn = { ...base, steps: [tool] }
  const detail = holdBack()
  replies.held[`/items/${tool.id}`] = detail.wait
  replies.details[tool.id] = {
    type: "command",
    command: "make",
    output: lines(30),
    truncated: false,
  }
  const page = holdBack()
  replies.held["/trajectory"] = page.wait
  replies.older.push(aSnapshot(older, { rev: 0, has_older: false }))
  mountConsole(aSnapshot([...before, turn], { has_older: true }), "running")
  await frames()
  // The running call is in the fold of its closed run: the reader opens the run.
  const handle = transcript().querySelector(`[data-turn-id="${turn.id}"] [data-run-handle]`)
  await userEvent.click(handle as Element)
  await expect.poll(() => transcript().querySelector(`[data-step-id="${tool.id}"]`)).not.toBeNull()
  await scrollBy(offset(row(tool)) - 100)
  await userEvent.click(row(tool))
  expect(jump()?.textContent).not.toContain("New output")

  // The detail answers late, and grows the rows.
  detail.release()
  await expect.poll(() => section(tool, "output").textContent).toContain("line 30")
  await frames()
  expect(jump()?.textContent).not.toContain("New output")

  // A page of older turns loads above the view.
  await turnWheel(-Math.round(transcript().scrollTop), 1)
  page.release()
  await expect
    .poll(() => transcript().querySelector(`[data-turn-id="${older[0]?.id}"]`))
    .not.toBeNull()
  await frames()
  expect(jump()).not.toBeNull()
  expect(jump()?.textContent).not.toContain("New output")
})

it("shows the end and follows on the first open of a console", async () => {
  const { running } = await runningSession()
  expect(fromEnd()).toBeLessThan(1)
  expect(jump()).toBeNull()

  await streamStep(running)
  expect(fromEnd()).toBeLessThan(1)
})

it("puts back the follow at the end in a pane mounted again", async () => {
  stubDaemon()
  const turns = filler(8)
  mountConsole(aSnapshot(turns))
  await frames()
  expect(fromEnd()).toBeLessThan(1)

  // The panel shows another tab, and the console again, with more turns.
  mountAgain(aSnapshot([...turns, ...filler(2, 20)]))
  await frames()
  expect(fromEnd()).toBeLessThan(1)
  expect(jump()).toBeNull()
})

it("puts back the top block at its offset, Jump to latest and New output in a pane mounted again, through Expand and Collapse", async () => {
  stubDaemon()
  const { turns, top } = longTurns()
  const running = aTurn({ state: "running", ended_at: null, answer: [] })
  const all = [...turns, running]
  mountConsole(aSnapshot(all), "running")
  await frames()
  // The reader puts the top of the answer 40 px above the top edge.
  await turnWheel(Math.round(offset(answer(top))) + 40, 1)
  const at = offset(answer(top))
  expect(at).toBeLessThan(-20)
  await streamStep(running)
  expect(jump()?.textContent).toContain("New output")

  // The panel shows another tab, and the console again.
  mountAgain(aSnapshot(all))
  await frames()
  expectNear(offset(answer(top)), at)
  expect(jump()?.textContent).toContain("New output")

  // Expand: the modal is wider, and the same block keeps its offset.
  await userEvent.click(screen.getByRole("button", { name: "Expand the console" }))
  await screen.findByRole("dialog", { name: "Session console" })
  open(aSnapshot(all))
  // The modal zooms in as it opens: read the places once it stands still.
  const ends = document
    .getAnimations()
    .filter((animation) => animation.effect?.getTiming().iterations !== Infinity)
  await Promise.all(ends.map((animation) => animation.finished))
  await frames()
  expectNear(offset(answer(top)), at)
  expect(jump()?.textContent).toContain("New output")

  await userEvent.click(
    screen.getByRole("button", { name: "Collapse the console back into the panel" }),
  )
  await expect.poll(() => screen.queryByRole("dialog")).toBeNull()
  open(aSnapshot(all))
  await frames()
  expectNear(offset(answer(top)), at)
  expect(jump()?.textContent).toContain("New output")
})

it("keeps the place of each session through a change of session in the same pane", async () => {
  stubDaemon()
  const { turns, top } = longTurns()
  mountConsole(aSnapshot(turns))
  await frames()
  await scrollBy(offset(answer(top)) + 40)
  const at = offset(answer(top))

  // The other session opens for the first time: it shows its end and follows.
  const others = filler(8, 30)
  showSession(OTHER_SESSION_ID, aSnapshot(others))
  await frames()
  expect(fromEnd()).toBeLessThan(1)
  expect(jump()).toBeNull()

  showSession(SESSION_ID, aSnapshot(turns))
  await frames()
  expectNear(offset(answer(top)), at)
  expect(jump()).not.toBeNull()

  // The other session still follows its end.
  showSession(OTHER_SESSION_ID, aSnapshot(others))
  await frames()
  expect(fromEnd()).toBeLessThan(1)
  await stream([
    { op: "turn_upsert", turn: { ...(others.at(-1) as TurnDto), answer: text(lines(20)) } },
  ])
  expect(fromEnd()).toBeLessThan(1)
})
