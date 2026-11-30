/**
 * The New output mark, Find, and what the engine measures (spec 015, rules 96e,
 * 96g and 99f). Proven with real layout in Chromium and WebKit: each test
 * mounts the console in a box of 560 by 480 CSS pixels
 * (`@/test/browser-console`).
 */

import { act, screen } from "@testing-library/react"
import { expect, it, vi } from "vitest"
import { userEvent } from "vitest/browser"

import type { StepDto, TurnDto } from "@/api"
import {
  aRun,
  filler,
  frames,
  fromEnd,
  holdBack,
  jump,
  lines,
  mountConsole,
  offset,
  row,
  runningSession,
  scrollBy,
  section,
  stream,
  streamStep,
  stubDaemon,
  transcript,
} from "@/test/browser-console"
import { aSnapshot, aToolStep, aTurn, text } from "@/test/trajectory"

it("shows New output under a held view, and a click on it follows again", async () => {
  const { earlier, running } = await runningSession()
  await scrollBy(-300)
  expect(jump()?.textContent).not.toContain("New output")

  // A change above the view is not new output.
  const first = earlier[0] as TurnDto
  await stream([{ op: "turn_upsert", turn: { ...first, answer: text(lines(10)) } }])
  expect(jump()?.textContent).not.toContain("New output")

  await streamStep(running)
  expect(jump()?.textContent).toContain("New output")

  await userEvent.click(jump() as HTMLElement)
  await frames()
  expect(jump()).toBeNull()
  expect(fromEnd()).toBeLessThan(1)
})

/** A running step whose detail the test reads by revision, formatted and raw. */
function readByRevision(raw: (rev: number) => string | Promise<string>) {
  const replies = stubDaemon()
  const earlier = filler()
  const base = aTurn({ state: "running", ended_at: null, answer: [] })
  const tool = aToolStep(base.id, { status: "running", ended_at: null })
  let current = 1
  replies.items[tool.id] = async (isRaw) =>
    Response.json({
      id: tool.id,
      tool_call_id: tool.tool_call_id,
      title: tool.title,
      status: "running",
      detail_rev: current,
      detail: {
        type: "command",
        command: "npm test",
        truncated: false,
        output: isRaw ? "same" : `rev ${current}`,
      },
      ...(isRaw ? { raw: { input: { command: "npm test" }, output: await raw(current) } } : {}),
    })
  mountConsole(aSnapshot([...earlier, { ...base, steps: [tool] }]), "running")
  return {
    tool,
    /** The stream moves the step to the next revision. */
    async next() {
      current += 1
      await stream([{ op: "item_upsert", step: { ...tool, detail_rev: current } }])
    },
  }
}

/** The reader brings the open detail under the view. */
async function putUnderTheView(step: StepDto) {
  const detail = transcript().querySelector(`[data-step-detail="${step.id}"]`) as HTMLElement
  await scrollBy(offset(detail) - transcript().clientHeight + 40)
  expect(offset(detail)).toBeGreaterThan(transcript().clientHeight - 60)
  expect(jump()?.textContent).not.toContain("New output")
}

it("marks New output when an open step detail under the view grows from a late read", async () => {
  const late = holdBack()
  const replies = stubDaemon()
  const earlier = filler()
  const base = aTurn({ state: "running", ended_at: null, answer: [] })
  const tool = aToolStep(base.id, { status: "running", ended_at: null })
  let current = 1
  replies.items[tool.id] = async () => {
    const rev = current
    if (rev === 2) await late.wait
    return Response.json({
      id: tool.id,
      tool_call_id: tool.tool_call_id,
      title: tool.title,
      status: "running",
      detail_rev: rev,
      detail: { type: "command", command: "npm test", truncated: false, output: lines(rev * 8) },
    })
  }
  mountConsole(aSnapshot([...earlier, { ...base, steps: [tool] }]), "running")
  await userEvent.click(row(tool))
  await expect.poll(() => section(tool, "output").textContent).toContain("line 8")
  await frames()
  await putUnderTheView(tool)

  current = 2
  await stream([{ op: "item_upsert", step: { ...tool, detail_rev: 2 } }])
  expect(jump()?.textContent).not.toContain("New output")

  late.release()
  await expect.poll(() => section(tool, "output").textContent).toContain("line 16")
  await frames()
  expect(jump()?.textContent).toContain("New output")
})

it("marks New output when a raw result open under the view grows from a new revision", async () => {
  const late = holdBack()
  const { tool, next } = readByRevision(async (rev) => {
    if (rev === 2) await late.wait
    return lines(rev * 8, "raw")
  })
  await userEvent.click(row(tool))
  await userEvent.click(await screen.findByRole("button", { name: "Raw" }))
  await expect.poll(() => transcript().textContent).toContain("raw 8")
  await frames()
  await putUnderTheView(tool)

  await next()
  expect(jump()?.textContent).not.toContain("New output")
  late.release()
  await expect.poll(() => transcript().textContent).toContain("raw 16")
  await frames()
  expect(jump()?.textContent).toContain("New output")
})

it("does not mark New output when the reader opens Raw again at a new revision", async () => {
  const { tool, next } = readByRevision((rev) => lines(rev * 8, "raw"))
  await userEvent.click(row(tool))
  const raw = await screen.findByRole("button", { name: "Raw" })
  await userEvent.click(raw)
  await expect.poll(() => transcript().textContent).toContain("raw 8")
  await userEvent.click(raw)
  await frames()
  await putUnderTheView(tool)

  await next()
  // The reader's own click, with the detail under the view.
  act(() => raw.click())
  await expect.poll(() => transcript().textContent).toContain("raw 16")
  await frames()
  expect(jump()?.textContent).not.toContain("New output")
})

it("does not mark New output when the stream's read of a step and the reader's Raw read answer together", async () => {
  const replies = stubDaemon()
  // Made in order: each id sorts after the ones made before it.
  const earlier = filler()
  const base = aTurn({ state: "running", ended_at: null, answer: [] })
  const tool = aToolStep(base.id, { status: "running", ended_at: null })
  // The reads of the second revision wait, so both answer in the same moment.
  const both = holdBack()
  let current = 1
  replies.items[tool.id] = async (isRaw) => {
    const rev = current
    if (rev === 2) await both.wait
    return Response.json({
      id: tool.id,
      tool_call_id: tool.tool_call_id,
      title: tool.title,
      status: "running",
      detail_rev: rev,
      detail: { type: "command", command: "npm test", truncated: false, output: `rev ${rev}` },
      ...(isRaw ? { raw: { input: { command: "npm test" }, output: lines(rev * 8, "raw") } } : {}),
    })
  }
  mountConsole(aSnapshot([...earlier, { ...base, steps: [tool] }]), "running")
  await userEvent.click(row(tool))
  const raw = await screen.findByRole("button", { name: "Raw" })
  await userEvent.click(raw)
  await expect.poll(() => transcript().textContent).toContain("raw 8")
  await userEvent.click(raw)
  await frames()
  await putUnderTheView(tool)

  current = 2
  await stream([{ op: "item_upsert", step: { ...tool, detail_rev: 2 } }])
  // The reader opens Raw at the new revision, before either read answers.
  act(() => raw.click())
  await frames()
  both.release()
  await expect.poll(() => transcript().textContent).toContain("raw 16")
  await frames()
  expect(jump()?.textContent).not.toContain("New output")
})

it("marks New output when the stream grows the rows under the view in the frames the reader's Raw read draws", async () => {
  const replies = stubDaemon()
  // Made in order: each id sorts after the ones made before it.
  const earlier = filler()
  const base = aTurn({ state: "running", ended_at: null, answer: [] })
  const tool = aToolStep(base.id, { status: "running", ended_at: null })
  // The raw read of the second revision waits for the test.
  const rawRead = holdBack()
  let current = 1
  replies.items[tool.id] = async (isRaw) => {
    const rev = current
    if (rev === 2 && isRaw) await rawRead.wait
    return Response.json({
      id: tool.id,
      tool_call_id: tool.tool_call_id,
      title: tool.title,
      status: "running",
      detail_rev: rev,
      detail: { type: "command", command: "npm test", truncated: false, output: "same" },
      ...(isRaw ? { raw: { input: { command: "npm test" }, output: lines(rev * 8, "raw") } } : {}),
    })
  }
  mountConsole(aSnapshot([...earlier, { ...base, steps: [tool] }]), "running")
  await userEvent.click(row(tool))
  const raw = await screen.findByRole("button", { name: "Raw" })
  await userEvent.click(raw)
  await expect.poll(() => transcript().textContent).toContain("raw 8")
  await userEvent.click(raw)
  await frames()
  await putUnderTheView(tool)
  current = 2
  await stream([{ op: "item_upsert", step: { ...tool, detail_rev: 2 } }])
  act(() => raw.click())
  await frames()
  expect(jump()?.textContent).not.toContain("New output")

  // The reader's Raw read draws, and before the frame lays out, the stream
  // grows the turn's answer under the view: both grow in the same frame.
  const drawn = new Promise<void>((resolve) => {
    const watch = new MutationObserver(() => {
      if (!transcript().textContent?.includes("raw 16")) return
      watch.disconnect()
      resolve()
    })
    watch.observe(transcript(), { childList: true, subtree: true, characterData: true })
  })
  rawRead.release()
  await drawn
  await stream([
    {
      op: "turn_upsert",
      turn: { ...base, steps: [{ ...tool, detail_rev: 2 }], answer: text(lines(6, "answer")) },
    },
  ])
  await expect.poll(() => transcript().textContent).toContain("raw 16")
  await frames()
  expect(jump()?.textContent).toContain("New output")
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
})

it("measures no row on a render, and a few on a scroll", async () => {
  const { running } = await runningSession()
  const box = transcript()
  const original = Element.prototype.getBoundingClientRect
  /** The transcript's own reads of its box and its rows. */
  let reads = 0
  const rects = vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (
    this: Element,
  ) {
    if (box.contains(this)) reads += 1
    return original.call(this)
  })
  // A stream update that changes no height draws the console again.
  await stream([{ op: "turn_upsert", turn: running }])
  expect(reads).toBe(0)

  await scrollBy(-150)
  // The box, the block at the top and the block with its key: never each row.
  expect(reads).toBeGreaterThan(0)
  expect(reads).toBeLessThanOrEqual(6)
  rects.mockRestore()
})
