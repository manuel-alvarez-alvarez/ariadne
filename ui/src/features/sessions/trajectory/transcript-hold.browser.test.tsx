/**
 * The hold of the transcript (desktop-app, "Pages of older
 * turns", "Held block at the top edge", "Head of a block that opens or closes",
 * "Selection of transcript text", "Open step detail at the end of its step"): the
 * block at the top keeps its offset, the head of a block that opens or
 * closes keeps its place, older turns load near the top, and a selection
 * stops the follow. Proven with real layout in Chromium and WebKit, with
 * real wheel and mouse input (`@/test/browser-console`).
 */

import { act, screen, within } from "@testing-library/react"
import { expect, it, onTestFinished, vi } from "vitest"
import { userEvent } from "vitest/browser"

import type { StepDto, TurnDto } from "@/api"
import {
  aRun,
  article,
  dragOver,
  expectNear,
  filler,
  frames,
  fromEnd,
  holdBack,
  jump,
  lines,
  mountConsole,
  offset,
  pointer,
  type Replies,
  row,
  runningSession,
  scrollBy,
  section,
  stream,
  streamStep,
  stubDaemon,
  transcript,
  turnAtTop,
  turnWheel,
} from "@/test/browser-console"
import { anId, aSnapshot, aToolStep, aTurn, text } from "@/test/trajectory"

/** A turn with one run of `count` ended steps, whose steps the daemon reads by the turn. */
function aTurnWithRun(replies: Replies, count: number, overrides: Partial<TurnDto> = {}) {
  const base = aTurn(overrides)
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

/** The bottom of `element`, in CSS pixels from the top of the transcript box. */
function bottom(element: Element): number {
  return element.getBoundingClientRect().bottom - transcript().getBoundingClientRect().top
}

const steps = (turn: TurnDto) => article(turn).querySelectorAll("[data-step-id]").length

it("holds the block at the top while output arrives below and a turn above grows and shrinks", async () => {
  const { earlier, running } = await runningSession()
  await turnWheel(-200, 1)
  const held = turnAtTop(earlier)

  await streamStep(running)
  await streamStep(running)
  expectNear(offset(article(held.turn)), held.at)

  // The first turn, above the view, grows by thirty lines, then shrinks to one.
  const first = earlier[0] as TurnDto
  await stream([{ op: "turn_upsert", turn: { ...first, answer: text(lines(30)) } }])
  expectNear(offset(article(held.turn)), held.at)
  await stream([{ op: "turn_upsert", turn: { ...first, answer: text("One line") } }])
  expectNear(offset(article(held.turn)), held.at)
})

it("holds the block at the top while a block above shrinks and one under grows by as much", async () => {
  stubDaemon()
  // Made in order: each id sorts after the ones made before it.
  const first = filler(3)
  const above = aTurn({ answer: text(lines(12)) })
  const held = aTurn({ answer: text(`Held\n\n${lines(6)}`) })
  const below = aTurn({ answer: text(lines(4)) })
  mountConsole(aSnapshot([...first, above, held, below, ...filler(3, 10)]))
  await frames()
  // The reader puts the top of the held turn just above the top edge.
  await turnWheel(Math.round(offset(article(held))) + 25, 1)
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

it("holds the block at the top when the view height changes", async () => {
  const { earlier } = await runningSession()
  await turnWheel(-300, 1)
  const held = turnAtTop(earlier)
  const frame = transcript().closest("[data-console]")?.parentElement as HTMLElement

  frame.style.height = "360px"
  await frames()
  expectNear(offset(article(held.turn)), held.at)
  frame.style.height = "480px"
  await frames()
  expectNear(offset(article(held.turn)), held.at)
  expect(jump()).not.toBeNull()
})

it("loads a page of older turns once the reader's scroll comes within one view height of the top, and holds the top block as it arrives", async () => {
  const replies = stubDaemon()
  const older = filler(4, 1)
  const turns = filler(10, 5)
  replies.older.push(aSnapshot(older, { rev: 0, has_older: false }))
  const read = holdBack()
  replies.held["/trajectory"] = read.wait
  mountConsole(aSnapshot(turns, { has_older: true }))
  await frames()
  const box = transcript()
  expect(box.scrollTop).toBeGreaterThan(box.clientHeight * 2)

  // More than one view height from the top: no page.
  await turnWheel(-(box.scrollTop - box.clientHeight - 40), 1)
  await frames()
  expect(screen.queryByText(/Loading older events/)).toBeNull()

  // Within one view height of the top: the page loads.
  await turnWheel(-80, 1)
  await expect.poll(() => screen.queryByText(/Loading older events/)).not.toBeNull()
  const held = turnAtTop(turns)
  read.release()
  await expect.poll(() => box.querySelector(`[data-turn-id="${older[0]?.id}"]`)).not.toBeNull()
  await frames()

  expectNear(offset(article(held.turn)), held.at)
  expect(jump()?.textContent).not.toContain("New output")
})

it("loads pages of older turns while the loaded turns do not fill the view", async () => {
  const replies = stubDaemon()
  const oldest = filler(1, 1)
  const older = [aTurn({ answer: text("Short") })]
  const newest = aTurn({ answer: text("Short") })
  replies.older.push(
    aSnapshot(older, { rev: 0, has_older: true }),
    aSnapshot(oldest, { rev: 0, has_older: false }),
  )
  mountConsole(aSnapshot([newest], { has_older: true }))

  await expect
    .poll(() => transcript().querySelector(`[data-turn-id="${oldest[0]?.id}"]`))
    .not.toBeNull()
})

it("keeps the head of a run in place as it opens, and makes no move to show its body", async () => {
  const replies = stubDaemon()
  // Made in order: each id sorts after the ones made before it.
  const before = filler(3)
  const turn = aTurnWithRun(replies, 8)
  mountConsole(aSnapshot([...before, turn, ...filler(4, 10)]))
  await frames()
  // The reader brings the run to the lower part of the box.
  await scrollBy(offset(runHandle(turn)) - transcript().clientHeight + 60)
  const head = runHandle(turn)
  const at = offset(head)
  const top = transcript().scrollTop

  await userEvent.click(head)
  await expect.poll(() => steps(turn)).toBe(8)
  await frames()

  expectNear(offset(head), at)
  expectNear(transcript().scrollTop, top)
  expect(bottom(article(turn))).toBeGreaterThan(transcript().clientHeight + 100)
})

it("keeps the head of a run in place as it closes", async () => {
  const replies = stubDaemon()
  const before = filler(3)
  const turn = aTurnWithRun(replies, 8)
  mountConsole(aSnapshot([...before, turn, ...filler(4, 10)]))
  await frames()
  await scrollBy(offset(runHandle(turn)) - 60)
  await userEvent.click(runHandle(turn))
  await expect.poll(() => steps(turn)).toBe(8)
  await frames()
  const head = runHandle(turn)
  const at = offset(head)

  await userEvent.click(head)
  await frames()

  expect(steps(turn)).toBe(0)
  expectNear(offset(head), at)
})

it("keeps the section of a folded output in place as its lines show", async () => {
  const replies = stubDaemon()
  const before = filler(3)
  const base = aTurn()
  const tool = aToolStep(base.id)
  const turn = { ...base, steps: [tool], segments: [aRun(tool)] }
  replies.steps[turn.id] = [tool]
  replies.details[tool.id] = {
    type: "command",
    command: "make",
    output: lines(40, "out"),
    truncated: false,
  }
  mountConsole(aSnapshot([...before, turn, ...filler(4, 10)]))
  await frames()
  await scrollBy(offset(runHandle(turn)) - 40)
  await userEvent.click(runHandle(turn))
  await expect.poll(() => steps(turn)).toBeGreaterThan(0)
  await userEvent.click(row(tool))
  const show = () => within(section(tool, "output")).getByRole("button", { name: /^Show 28 lines/ })
  await expect.poll(show).toBeTruthy()
  await frames()
  const at = offset(section(tool, "output"))

  await userEvent.click(show())
  await frames()

  expect(section(tool, "output").textContent).toContain("out 1\n")
  expectNear(offset(section(tool, "output")), at)
})

it("rests at the end and follows where a close leaves the transcript too short to hold the head", async () => {
  const replies = stubDaemon()
  const before = filler(2)
  const turn = aTurnWithRun(replies, 16)
  const running = aTurn({ state: "running", ended_at: null, answer: [] })
  mountConsole(aSnapshot([...before, turn, running]), "running")
  await frames()
  await userEvent.click(runHandle(turn))
  await expect.poll(() => steps(turn)).toBe(16)
  await frames()
  // The reader brings the head near the top: the open steps fill the view under it.
  await scrollBy(offset(runHandle(turn)) - 20)
  expect(jump()).not.toBeNull()

  await userEvent.click(runHandle(turn))
  await frames()

  expect(steps(turn)).toBe(0)
  expect(fromEnd()).toBeLessThan(1)
  expect(jump()).toBeNull()
  await streamStep(running)
  expect(fromEnd()).toBeLessThan(1)
})

it("stops the follow on a pointer drag of more than 4 px that selects text, and not on a click", async () => {
  const { earlier, running } = await runningSession()
  const answerOf = (turn: TurnDto) => within(article(turn)).getByText(/^Answer/)

  // A press and a release 3 px apart is a click: the view still follows.
  await dragOver(answerOf(earlier.at(-2) as TurnDto), 3)
  await frames()
  expect(jump()).toBeNull()
  await streamStep(running)
  expect(fromEnd()).toBeLessThan(1)

  // A drag of 40 px over the text of another turn selects it, and stops the follow.
  await dragOver(answerOf(earlier.at(-1) as TurnDto), 40)
  await frames()
  expect(String(window.getSelection()).length).toBeGreaterThan(0)
  expect(jump()).not.toBeNull()
  const top = transcript().scrollTop
  await streamStep(running)
  expectNear(transcript().scrollTop, top)
  await pointer([{ type: "move", x: 0, y: 0 }])
})

it("keeps the view and a selection of highlighted prose while the clock of the turn counts on", async () => {
  // The test moves the clock of the turn by hand; frames and input stay real.
  vi.useFakeTimers({ toFake: ["Date", "setInterval", "clearInterval"] })
  onTestFinished(() => {
    vi.useRealTimers()
  })
  stubDaemon()
  const earlier = filler()
  const startedAt = new Date(Date.now() - 60_000).toISOString()
  const prose = Array.from({ length: 6 }, (_, at) => `Paragraph ${at + 1} of a post`)
  const base = aTurn({
    state: "running",
    started_at: startedAt,
    ended_at: null,
    answer: [],
    prompt: {
      brief: null,
      id: anId(),
      content: text(`<<<untrusted>>>${prose.join("\n\n")}<<<end untrusted>>>`),
      source: "console",
    },
  })
  const tool = aToolStep(base.id, { status: "running", ended_at: null })
  const turn = {
    ...base,
    steps: [tool],
    segments: [
      { ...aRun(tool), completed: 0, running: 1, started_at: startedAt, ended_at: null },
    ] as TurnDto["segments"],
  }
  mountConsole(aSnapshot([...earlier, turn]), "running")
  await frames()
  expect(fromEnd()).toBeLessThan(1)

  const at = within(article(turn)).getByText("Paragraph 6 of a post").getBoundingClientRect()
  const x = at.left + 2
  const y = at.top + at.height / 2
  await pointer([
    { type: "move", x, y },
    { type: "down", x, y },
    { type: "move", x: x + 60, y },
  ])
  const top = transcript().scrollTop
  const selected = String(window.getSelection())
  expect(selected.length).toBeGreaterThan(0)

  // The mouse is still down while the clock of the run counts two seconds.
  const clock = () => runHandle(turn).querySelector("[data-run-tail]")?.textContent
  for (let second = 0; second < 2; second += 1) {
    const before = clock()
    act(() => {
      vi.advanceTimersByTime(1000)
    })
    expect(clock()).not.toBe(before)
    await frames()
  }
  expectNear(transcript().scrollTop, top)
  expect(String(window.getSelection())).toBe(selected)
  await pointer([
    { type: "up", x: x + 60, y },
    { type: "move", x: 0, y: 0 },
  ])
})

it("shows a Find match in view once its run reads the row", async () => {
  const replies = stubDaemon()
  const base = aTurn()
  const needle = aToolStep(base.id, { title: "Needle operation" })
  const turn = { ...base, steps: [needle], segments: [aRun(needle)] }
  replies.steps[turn.id] = [needle]
  const read = holdBack()
  replies.held[`/turns/${turn.id}/steps`] = read.wait
  mountConsole(aSnapshot([turn, ...filler(8)]))
  await frames()
  expect(fromEnd()).toBeLessThan(1)

  await userEvent.click(screen.getByRole("button", { name: "Find in transcript" }))
  await userEvent.type(screen.getByRole("textbox", { name: "Find in transcript" }), "Needle")
  await frames()
  expect(transcript().querySelector(`button[data-step-id="${needle.id}"]`)).toBeNull()

  read.release()
  await expect
    .poll(() => transcript().querySelector(`[data-step-id="${needle.id}"][data-find-match]`))
    .not.toBeNull()
  await frames()
  const at = offset(row(needle))
  expect(at).toBeGreaterThanOrEqual(0)
  expect(at).toBeLessThan(transcript().clientHeight - 20)
  expect(jump()).not.toBeNull()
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
  // The call runs in the fold of its closed run: the reader opens the run, then its detail.
  await userEvent.click(runHandle(turn))
  await expect.poll(() => transcript().querySelector(`[data-step-id="${tool.id}"]`)).not.toBeNull()
  await userEvent.click(row(tool))
  await expect.poll(() => section(tool, "output")).toBeTruthy()
  await frames()
  const at = offset(row(tool))

  await stream([{ op: "item_upsert", step: { ...tool, status: "completed" } }])

  expect(row(tool).getAttribute("aria-expanded")).toBe("true")
  expectNear(offset(row(tool)), at)
})
