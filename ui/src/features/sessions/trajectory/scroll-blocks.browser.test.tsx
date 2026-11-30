/**
 * A block that opens shows its body with the least move of the view, and a
 * block that closes keeps its head row in place (spec 015, rule 96d). Proven
 * with real layout in Chromium and WebKit: each test mounts the console in a
 * box of 560 by 480 CSS pixels (`@/test/browser-console`).
 */

import { within } from "@testing-library/react"
import { expect, it } from "vitest"
import { userEvent } from "vitest/browser"

import type { StepDto, TurnDto } from "@/api"
import {
  aRun,
  article,
  expectNear,
  filler,
  frames,
  fromEnd,
  holdBack,
  jump,
  largestMoveBack,
  lines,
  mountConsole,
  offset,
  type Replies,
  row,
  scrollBy,
  section,
  stream,
  stubDaemon,
  transcript,
  turnAtTop,
  turnWheel,
  watchScroll,
} from "@/test/browser-console"
import { aSnapshot, aToolStep, aTurn, text } from "@/test/trajectory"

/** The handle of the first run of a turn. */
function runHandle(turn: TurnDto): HTMLElement {
  const found = article(turn).querySelector<HTMLElement>("[data-run-handle]")
  if (!found) throw new Error(`turn ${turn.id} has no run`)
  return found
}

function showLines(step: StepDto): HTMLElement {
  return within(section(step, "output")).getByRole("button", { name: /^Show 28 lines/ })
}

/** The bottom of `element`, in CSS pixels from the top of the transcript box. */
function bottom(element: Element): number {
  return element.getBoundingClientRect().bottom - transcript().getBoundingClientRect().top
}

/** The run of a turn: its handle with the steps it opens. */
function run(turn: TurnDto): HTMLElement {
  return article(turn).querySelector<HTMLElement>("[data-run-id]") as HTMLElement
}

/** A turn with one run of `count` ended steps, whose steps the daemon reads by the turn. */
function aTurnWithRun(replies: Replies, count: number, overrides: Partial<TurnDto> = {}) {
  const base = aTurn(overrides)
  const tools = Array.from({ length: count }, () => aToolStep(base.id))
  const turn = { ...base, segments: [aRun(tools[0] as StepDto, tools.length)] }
  replies.steps[turn.id] = tools
  return turn
}

/** The height the sticky prompt covers at the top of the box, or 0. */
function covered(): number {
  const sticky = transcript().parentElement?.querySelector("[data-sticky-prompt]")
  return sticky?.getBoundingClientRect().height ?? 0
}

const steps = (turn: TurnDto) => article(turn).querySelectorAll("[data-step-id]").length

it("keeps the head of a run in place as it opens when its steps fit under it", async () => {
  const replies = stubDaemon()
  const before = filler(3)
  const turn = aTurnWithRun(replies, 3)
  mountConsole(aSnapshot([...before, turn, ...filler(4, 10)]))
  await frames()
  // The reader brings the run to the upper part of the box.
  await scrollBy(offset(runHandle(turn)) - 60)
  const head = runHandle(turn)
  const at = offset(head)

  await userEvent.click(head)
  await expect.poll(() => steps(turn)).toBe(3)
  await frames()

  expectNear(offset(head), at)
  expect(bottom(run(turn))).toBeLessThan(transcript().clientHeight)
})

it("moves the view up by the least that shows the last step of a run whose steps load after it opens", async () => {
  const replies = stubDaemon()
  const earlier = filler()
  const turn = aTurnWithRun(replies, 6)
  const read = holdBack()
  replies.held[`/turns/${turn.id}/steps`] = read.wait
  mountConsole(aSnapshot([...earlier, turn]))
  await frames()
  expect(fromEnd()).toBeLessThan(1)
  const head = runHandle(turn)
  const at = offset(head)

  await userEvent.click(head)
  await frames()
  // The open shows the line that loads the steps: the view moves up to show it.
  expect(offset(head)).toBeLessThanOrEqual(at + 1)
  read.release()
  await expect.poll(() => steps(turn)).toBe(6)
  await frames()

  expect(offset(head)).toBeLessThan(at - 100)
  expect(offset(head)).toBeGreaterThan(1)
  expectNear(bottom(run(turn)), transcript().clientHeight)

  // Closed again, the head stays where the open put it.
  const open = offset(head)
  await userEvent.click(head)
  await frames()
  expect(steps(turn)).toBe(0)
  expectNear(offset(head), open)
})

it("stops the move with the head on the first row of the view when the steps do not fit", async () => {
  const replies = stubDaemon()
  const turn = aTurnWithRun(replies, 16, { answer: text("Short") })
  const read = holdBack()
  replies.held[`/turns/${turn.id}/steps`] = read.wait
  mountConsole(aSnapshot([turn]))
  await frames()
  expect(transcript().scrollHeight).toBeLessThanOrEqual(transcript().clientHeight)
  const head = runHandle(turn)
  expect(offset(head)).toBeGreaterThan(10)

  await userEvent.click(head)
  await frames()
  read.release()
  await expect.poll(() => steps(turn)).toBe(16)
  await frames()

  expectNear(offset(head), covered())
  expect(bottom(run(turn))).toBeGreaterThan(transcript().clientHeight + 100)
})

it("does not move the view when the steps arrive after the reader moved it", async () => {
  const replies = stubDaemon()
  const earlier = filler()
  const turn = aTurnWithRun(replies, 6)
  const read = holdBack()
  replies.held[`/turns/${turn.id}/steps`] = read.wait
  mountConsole(aSnapshot([...earlier, turn]))
  await frames()

  await userEvent.click(runHandle(turn))
  await frames()
  await turnWheel(-40, 2)
  const held = turnAtTop([...earlier, turn])
  const top = transcript().scrollTop
  read.release()
  await expect.poll(() => steps(turn)).toBe(6)
  await frames()

  expectNear(transcript().scrollTop, top)
  expectNear(offset(article(held.turn)), held.at)
})

it("keeps the head of an open run in place when the reader closes it while the view follows", async () => {
  const replies = stubDaemon()
  const earlier = filler()
  const turn = aTurnWithRun(replies, 8)
  mountConsole(aSnapshot([...earlier, turn]))
  await frames()
  const head = runHandle(turn)
  await userEvent.click(head)
  await expect.poll(() => steps(turn)).toBe(8)
  // The reader goes back to the end: the view follows, with the run open.
  transcript().scrollTop = transcript().scrollHeight
  await frames()
  expect(jump()).toBeNull()
  const at = offset(head)

  // At the top of a following view the sticky prompt covers the head: the
  // reader closes it with Enter, as a click would.
  head.focus()
  await userEvent.keyboard("{Enter}")
  await frames()

  expect(head.getAttribute("aria-expanded")).toBe("false")
  expect(steps(turn)).toBe(0)
  expectNear(offset(head), at)
})

it("keeps the view where the reader left the end after a close, as the wheel goes back down to the end", async () => {
  const replies = stubDaemon()
  const earlier = filler()
  const turn = aTurnWithRun(replies, 8)
  mountConsole(aSnapshot([...earlier, turn]))
  await frames()
  const head = runHandle(turn)
  await userEvent.click(head)
  await expect.poll(() => steps(turn)).toBe(8)
  transcript().scrollTop = transcript().scrollHeight
  await frames()
  // The close at the end leaves room under the rows, so the head stays.
  await userEvent.click(head)
  await frames()
  await turnWheel(-40, 2)

  const down = watchScroll()
  await turnWheel(40, 4)

  expect(largestMoveBack(down(), false)).toBe(0)
  expect(jump()).toBeNull()
})

it("keeps the head of a turn's activity in place as it closes in a held view", async () => {
  const replies = stubDaemon()
  const turns = filler(14)
  const turn = turns[5] as TurnDto
  replies.steps[turn.id] = Array.from({ length: 6 }, () => aToolStep(turn.id))
  mountConsole(aSnapshot(turns))
  await frames()
  const head = within(article(turn)).getAllByRole("button")[0] as HTMLElement
  // The reader brings the activity line near the top of the box.
  await scrollBy(offset(head) - 40)
  const at = offset(head)
  expect(at).toBeGreaterThan(30)

  await userEvent.click(head)
  await expect.poll(() => steps(turn)).toBeGreaterThan(0)
  await frames()
  const open = offset(head)
  expect(open).toBeLessThanOrEqual(at + 1)

  await userEvent.click(head)
  await frames()
  expect(steps(turn)).toBe(0)
  expectNear(offset(head), open)
})

it("puts the head of a folded output on the first row of the view when its lines do not fit, at the end and held", async () => {
  const replies = stubDaemon()
  const earlier = filler()
  const turn = aTurn({ state: "running", ended_at: null, answer: [] })
  const tools = [aToolStep(turn.id), aToolStep(turn.id)] as const
  for (const tool of tools)
    replies.details[tool.id] = {
      type: "command",
      command: "make",
      output: lines(40, "out"),
      truncated: false,
    }
  mountConsole(aSnapshot([...earlier, { ...turn, steps: [...tools] }]), "running")
  // The finished calls are in their run's fold: the reader opens it.
  await userEvent.click(runHandle(turn))
  for (const tool of tools) {
    await userEvent.click(row(tool))
    await expect.poll(() => showLines(tool)).toBeTruthy()
  }
  const [held, last] = tools

  // At the end, the view follows.
  transcript().scrollTop = transcript().scrollHeight
  await frames()
  expect(fromEnd()).toBeLessThan(1)
  expect(offset(section(last, "output"))).toBeGreaterThan(10)
  await userEvent.click(showLines(last))
  await frames()
  expect(section(last, "output").textContent).toContain("out 1\n")
  expectNear(offset(section(last, "output")), covered())

  // Held, with the first output in the middle of the box.
  await scrollBy(offset(section(held, "output")) - 150)
  await userEvent.click(showLines(held))
  await frames()
  expect(section(held, "output").textContent).toContain("out 1\n")
  expectNear(offset(section(held, "output")), covered())
})

it("keeps a step detail the reader opened open and in place when its step ends", async () => {
  const replies = stubDaemon()
  const earlier = filler()
  const base = aTurn({ state: "running", ended_at: null, answer: [] })
  const tool = aToolStep(base.id, { status: "running", ended_at: null })
  const turn = {
    ...base,
    steps: [tool],
    segments: [{ ...aRun(tool), completed: 0, running: 1, ended_at: null }] as TurnDto["segments"],
  }
  replies.details[tool.id] = {
    type: "command",
    command: "make",
    output: lines(6),
    truncated: false,
  }
  mountConsole(aSnapshot([...earlier, turn]), "running")
  await frames()
  await userEvent.click(row(tool))
  await expect.poll(() => section(tool, "output")).toBeTruthy()
  await frames()
  const at = offset(row(tool))

  await stream([{ op: "item_upsert", step: { ...tool, status: "completed" } }])

  expect(row(tool).getAttribute("aria-expanded")).toBe("true")
  expectNear(offset(row(tool)), at)
})
