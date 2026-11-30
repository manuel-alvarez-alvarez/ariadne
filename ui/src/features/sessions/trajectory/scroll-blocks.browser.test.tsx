/**
 * A block that opens or closes keeps its head row in place (spec 015, rule
 * 96d). Proven with real layout in Chromium and WebKit: each test mounts the
 * console in a box of 560 by 480 CSS pixels (`@/test/browser-console`).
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
  lines,
  mountConsole,
  offset,
  row,
  scrollBy,
  section,
  stream,
  stubDaemon,
  transcript,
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

it("keeps the head of a run in place as it opens, loads and closes at the end", async () => {
  const replies = stubDaemon()
  const earlier = filler()
  const last = aTurn()
  const tools = Array.from({ length: 8 }, () => aToolStep(last.id))
  const turn = { ...last, segments: [aRun(tools[0] as StepDto, tools.length)] }
  replies.steps[turn.id] = tools
  const read = holdBack()
  replies.held[`/turns/${turn.id}/steps`] = read.wait
  mountConsole(aSnapshot([...earlier, turn]))
  await frames()
  expect(fromEnd()).toBeLessThan(1)
  const head = runHandle(turn)
  const at = offset(head)

  await userEvent.click(head)
  await frames()
  expectNear(offset(head), at)
  read.release()
  await expect.poll(() => article(turn).querySelectorAll("[data-step-id]").length).toBe(8)
  await frames()
  expectNear(offset(head), at)

  await userEvent.click(head)
  await frames()
  expect(head.getAttribute("aria-expanded")).toBe("false")
  expectNear(offset(head), at)
})

it("keeps the head of an open run in place when the reader closes it while the view follows", async () => {
  const replies = stubDaemon()
  const earlier = filler()
  const last = aTurn()
  const tools = Array.from({ length: 8 }, () => aToolStep(last.id))
  const turn = { ...last, segments: [aRun(tools[0] as StepDto, tools.length)] }
  replies.steps[turn.id] = tools
  mountConsole(aSnapshot([...earlier, turn]))
  await frames()
  const head = runHandle(turn)
  await userEvent.click(head)
  await expect.poll(() => article(turn).querySelectorAll("[data-step-id]").length).toBe(8)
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
  expect(article(turn).querySelectorAll("[data-step-id]")).toHaveLength(0)
  expectNear(offset(head), at)
})

it("keeps the head of a turn's activity in place as it opens and closes in a held view", async () => {
  const replies = stubDaemon()
  const turns = filler(8)
  const turn = turns[5] as TurnDto
  replies.steps[turn.id] = Array.from({ length: 6 }, () => aToolStep(turn.id))
  mountConsole(aSnapshot(turns))
  await frames()
  const head = within(article(turn)).getAllByRole("button")[0] as HTMLElement
  // The reader brings the activity line to the middle of the box.
  await scrollBy(offset(head) - 200)
  const at = offset(head)
  expect(at).toBeGreaterThan(150)

  await userEvent.click(head)
  await expect
    .poll(() => article(turn).querySelectorAll("[data-step-id]").length)
    .toBeGreaterThan(0)
  await frames()
  expectNear(offset(head), at)

  await userEvent.click(head)
  await frames()
  expectNear(offset(head), at)
})

it("keeps the head of a folded output in place when the reader shows its lines, at the end and held", async () => {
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
  const end = offset(section(last, "output"))
  await userEvent.click(showLines(last))
  await frames()
  expect(section(last, "output").textContent).toContain("out 1\n")
  expectNear(offset(section(last, "output")), end)

  // Held, with the first output in the middle of the box.
  await scrollBy(offset(section(held, "output")) - 150)
  const middle = offset(section(held, "output"))
  await userEvent.click(showLines(held))
  await frames()
  expect(section(held, "output").textContent).toContain("out 1\n")
  expectNear(offset(section(held, "output")), middle)
})

it("keeps the head of a run in place while its steps load and fill a box they did not fill", async () => {
  const replies = stubDaemon()
  const base = aTurn({ answer: text("Short") })
  const tools = Array.from({ length: 16 }, () => aToolStep(base.id))
  const turn = { ...base, segments: [aRun(tools[0] as StepDto, tools.length)] }
  replies.steps[turn.id] = tools
  const read = holdBack()
  replies.held[`/turns/${turn.id}/steps`] = read.wait
  mountConsole(aSnapshot([turn]))
  await frames()
  expect(transcript().scrollHeight).toBeLessThanOrEqual(transcript().clientHeight)
  const head = runHandle(turn)
  const at = offset(head)

  await userEvent.click(head)
  await frames()
  read.release()
  await expect.poll(() => article(turn).querySelectorAll("[data-step-id]").length).toBe(16)
  await frames()

  expect(transcript().scrollHeight).toBeGreaterThan(transcript().clientHeight)
  expectNear(offset(head), at)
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
