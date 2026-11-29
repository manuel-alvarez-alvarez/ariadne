// @vitest-environment jsdom

/**
 * The reader's place in the turn console (spec 015, rules 96a to 96f). jsdom
 * lays out nothing, so each test lays the transcript out itself: a box 200 px
 * tall at the top of the window, over content whose height and rows the test
 * gives, clamped as a browser clamps it.
 */

import { act, fireEvent, screen, waitFor, within } from "@testing-library/react"
import { beforeEach, expect, it, onTestFinished, vi } from "vitest"

import type { StepDto, TrajectorySnapshotDto, TurnDto } from "@/api"
import { latestSource, stubEventSource } from "@/test/event-source"
import { daemonFetch, renderScreen } from "@/test/harness"
import { aMessageStep, anUpdate, aSnapshot, aToolStep, aTurn, text } from "@/test/trajectory"

import { consoleViewKey, updateViewState } from "../console/console-view-state"
import { TrajectoryConsole } from "./trajectory-console"

const SESSION_ID = "01JSESS0000000000000000003"
const BOX = 200

/** Replies by path: a function answers every read, a list one read each. */
let replies: Record<string, (() => Response | Promise<Response>) | Response[]> = {}

beforeEach(() => {
  updateViewState(consoleViewKey("local", "http://127.0.0.1:7676", SESSION_ID), {
    draft: "",
    failed: [],
    scrollTop: 0,
    following: true,
    oldest: undefined,
    anchor: undefined,
    blockFolds: {},
    rowFolds: {},
    runReads: {},
    turnEarlier: {},
  })
  stubEventSource()
  replies = {}
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(input, init)
    const path = new URL(request.url).pathname.replace(`/v1/sessions/${SESSION_ID}`, "")
    const reply = replies[path]
    if (typeof reply === "function") return reply()
    const next = reply?.shift()
    if (next) return next
    if (path === "/questions") return Response.json([])
    return new Response(null, { status: 204 })
  })
})

function renderConsole(snapshot: TrajectorySnapshotDto, status: "running" | "idle" = "idle") {
  const view = renderScreen(
    <TrajectoryConsole host="local" sessionId={SESSION_ID} status={status} />,
  )
  const source = latestSource()
  act(() => {
    source.succeed()
    source.emit("snapshot", snapshot)
  })
  return { ...view, source }
}

function transcript() {
  return screen.getByRole("log", { name: "Console transcript" })
}

function rect(top: number, height: number): DOMRect {
  return {
    top,
    bottom: top + height,
    left: 0,
    right: 400,
    width: 400,
    height,
    x: 0,
    y: top,
    toJSON: () => ({}),
  }
}

/** The padding the console adds under the rows, in pixels. */
function padding(log: HTMLElement): number {
  const added = log.style.paddingBottom.match(/([\d.]+)px\)$/)
  return added ? Number(added[1]) : 0
}

/**
 * Lay the transcript out: `content()` is the height of its rows, and
 * `rowAt(element)` the top and the height of an element in them. An element
 * with no place lies far above the box.
 */
function layOut(
  content: () => number,
  rowAt: (element: Element) => [number, number] | undefined,
  log = transcript(),
) {
  let top = 0
  const height = () => content() + padding(log)
  const max = () => Math.max(0, height() - BOX)
  Object.defineProperty(log, "scrollHeight", { configurable: true, get: height })
  Object.defineProperty(log, "clientHeight", { configurable: true, get: () => BOX })
  Object.defineProperty(log, "scrollTop", {
    configurable: true,
    get: () => Math.min(top, max()),
    set: (value: number) => {
      top = Math.max(0, Math.min(value, max()))
    },
  })
  const spy = vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (
    this: Element,
  ) {
    if (this === log) return rect(0, BOX)
    const at = rowAt(this)
    return at ? rect(at[0] - log.scrollTop, at[1]) : rect(-1e6, 0)
  })
  onTestFinished(() => spy.mockRestore())
  return {
    /** Where `element` shows, from the top of the box. */
    offset: (element: Element) => (rowAt(element)?.[0] ?? 0) - log.scrollTop,
    /** The reader scrolls the box to `to`. */
    scroll(to: number) {
      log.scrollTop = to
      fireEvent.scroll(log)
    },
  }
}

function run(
  first: StepDto,
  overrides: Partial<Extract<TurnDto["segments"][number], { type: "run" }>> = {},
): Extract<TurnDto["segments"][number], { type: "run" }> {
  return {
    type: "run",
    id: first.id,
    before: null,
    steps: 3,
    completed: 3,
    failed: 0,
    cancelled: 0,
    interrupted: 0,
    running: 0,
    messages: 0,
    questions: 0,
    started_at: "2026-11-14T10:00:00Z",
    ended_at: "2026-11-14T10:00:17Z",
    ...overrides,
  }
}

function runHead(): HTMLElement {
  return within(transcript()).getByRole("button", { name: /^Tools/ })
}

function isRunHead(element: Element): boolean {
  return element.hasAttribute("aria-expanded") && /^Tools/.test(element.textContent ?? "")
}

function stepRows(): number {
  return transcript().querySelectorAll("[data-step-id]").length
}

it("keeps the place of a reader who scrolls up by two pixels while output arrives", () => {
  const turn = aTurn({ state: "running", ended_at: null })
  const { source } = renderConsole(aSnapshot([turn]), "running")
  const box = layOut(
    () => 1000 + 20 * stepRows(),
    () => undefined,
  )
  act(() => source.emit("update", anUpdate(2, [{ op: "item_upsert", step: aToolStep(turn.id) }])))
  expect(transcript().scrollTop).toBe(820)

  box.scroll(818)
  act(() => source.emit("update", anUpdate(3, [{ op: "item_upsert", step: aToolStep(turn.id) }])))

  expect(transcript().scrollTop).toBe(818)
  screen.getByRole("button", { name: /Jump to latest/ })
})

it("keeps the place of a reader whose scroll the box has not told of when output arrives", () => {
  const turn = aTurn({ state: "running", ended_at: null })
  const { source } = renderConsole(aSnapshot([turn]), "running")
  layOut(
    () => 1000 + 20 * stepRows(),
    () => undefined,
  )
  act(() => source.emit("update", anUpdate(2, [{ op: "item_upsert", step: aToolStep(turn.id) }])))
  expect(transcript().scrollTop).toBe(820)

  // The wheel moved the box, and its scroll event is still to come.
  transcript().scrollTop = 817
  act(() => source.emit("update", anUpdate(3, [{ op: "item_upsert", step: aToolStep(turn.id) }])))

  expect(transcript().scrollTop).toBe(817)
})

it("keeps the head row of a run in place when the reader opens it at the end", async () => {
  const turn = aTurn()
  const steps = [aToolStep(turn.id), aToolStep(turn.id), aToolStep(turn.id)]
  turn.segments = [run(steps[0] as StepDto)]
  replies[`/trajectory/turns/${turn.id}/steps`] = () => Response.json({ steps, earlier_steps: 0 })
  renderConsole(aSnapshot([turn]))
  const open = () => runHead().getAttribute("aria-expanded") === "true"
  const box = layOut(
    () => (open() ? 1300 : 1000),
    (element) => (isRunHead(element) ? [900, 20] : undefined),
  )
  box.scroll(800)
  expect(box.offset(runHead())).toBe(100)

  fireEvent.click(runHead())
  await within(transcript()).findByRole("list", { name: "Steps of the run" })

  expect(transcript().scrollTop).toBe(800)
  expect(box.offset(runHead())).toBe(100)
})

it("keeps the head row of a run in place when the reader closes it at the end", async () => {
  const turn = aTurn()
  const steps = [aToolStep(turn.id), aToolStep(turn.id), aToolStep(turn.id)]
  turn.segments = [run(steps[0] as StepDto)]
  replies[`/trajectory/turns/${turn.id}/steps`] = () => Response.json({ steps, earlier_steps: 0 })
  updateViewState(consoleViewKey("local", "http://127.0.0.1:7676", SESSION_ID), {
    blockFolds: { [turn.segments[0]?.id ?? ""]: false },
  })
  renderConsole(aSnapshot([turn]))
  await within(transcript()).findByRole("list", { name: "Steps of the run" })
  const open = () => runHead().getAttribute("aria-expanded") === "true"
  const box = layOut(
    () => (open() ? 1300 : 1170),
    (element) => (isRunHead(element) ? [1150, 20] : undefined),
  )
  box.scroll(1100)
  expect(box.offset(runHead())).toBe(50)

  fireEvent.click(runHead())

  expect(open()).toBe(false)
  expect(box.offset(runHead())).toBe(50)
  // The padding under the rows holds the place the shorter rows cannot.
  expect(padding(transcript())).toBe(130)
})

it("keeps the rows in view when earlier messages load in a turn above them", async () => {
  vi.stubGlobal(
    "IntersectionObserver",
    class {
      callback: IntersectionObserverCallback
      constructor(callback: IntersectionObserverCallback) {
        this.callback = callback
      }
      observe() {
        this.callback(
          [{ isIntersecting: true } as IntersectionObserverEntry],
          this as unknown as IntersectionObserver,
        )
      }
      disconnect() {}
    },
  )
  onTestFinished(() => {
    vi.unstubAllGlobals()
  })
  const above = aTurn()
  const message = aMessageStep(above.id, { content: text("Older whole message") })
  above.segments = [{ type: "message", id: message.id }]
  const reading = aTurn()
  let release: () => void = () => {}
  const late = new Promise<void>((resolve) => {
    release = resolve
  })
  replies[`/trajectory/turns/${above.id}/steps`] = () =>
    late.then(() => Response.json({ steps: [message], earlier_steps: 0 }))
  renderConsole(aSnapshot([above, reading]))
  const loaded = () => within(transcript()).queryByText("Older whole message") !== null
  const grown = () => (loaded() ? 300 : 0)
  const box = layOut(
    () => 1000 + grown(),
    (element) => {
      const turn = (element as HTMLElement).dataset?.turnId
      if (turn === above.id) return [0, 500 + grown()]
      if (turn === reading.id) return [500 + grown(), 500]
      return undefined
    },
  )
  const article = () => transcript().querySelector(`[data-turn-id="${reading.id}"]`) as HTMLElement
  box.scroll(550)
  expect(box.offset(article())).toBe(-50)

  await act(async () => release())
  await within(transcript()).findByText("Older whole message")

  expect(transcript().scrollTop).toBe(850)
  expect(box.offset(article())).toBe(-50)
})

it("marks New output only when new content arrives under the view", async () => {
  const older = aTurn({ answer: text("older answer") })
  const turn = aTurn({ state: "running", ended_at: null })
  const tool = aToolStep(turn.id, { status: "running", ended_at: null })
  replies["/trajectory"] = [Response.json(aSnapshot([older], { rev: 0, has_older: false }))]
  const { source } = renderConsole(
    aSnapshot([{ ...turn, steps: [tool] }], { has_older: true }),
    "running",
  )
  const turns = () => transcript().querySelectorAll("[data-turn-id]").length
  const box = layOut(
    () => 600 + 300 * turns() + 20 * stepRows(),
    () => undefined,
  )
  box.scroll(300)
  const jump = () => screen.getByRole("button", { name: /Jump to latest/ })

  act(() =>
    source.emit("update", anUpdate(2, [{ op: "item_upsert", step: { ...tool, detail_rev: 2 } }])),
  )
  expect(jump().textContent).toBe("")

  box.scroll(0)
  await within(transcript()).findByText("older answer")
  expect(jump().textContent).toBe("")

  act(() => source.emit("update", anUpdate(3, [{ op: "item_upsert", step: aToolStep(turn.id) }])))
  expect(jump().textContent).toBe("New output")
})

it("brings back each open run, group and step detail through expand and collapse", async () => {
  const turn = aTurn()
  const read = aToolStep(turn.id, { kind: "read", title: "Read a" })
  const search = aToolStep(turn.id, { kind: "search", title: "Search b" })
  const execute = aToolStep(turn.id, { title: "Run the suite" })
  turn.segments = [run(read)]
  replies[`/trajectory/turns/${turn.id}/steps`] = () =>
    Response.json({ steps: [read, search, execute], earlier_steps: 0 })
  renderConsole(aSnapshot([turn]))
  fireEvent.click(runHead())
  fireEvent.click(await within(transcript()).findByRole("button", { name: /read and search/ }))
  fireEvent.click(within(transcript()).getByRole("button", { name: /execute Run the suite/ }))
  const opened = () => ({
    run: runHead().getAttribute("aria-expanded"),
    group: within(transcript())
      .getByRole("button", { name: /read and search/ })
      .getAttribute("aria-expanded"),
    detail: transcript().querySelector(`[data-step-detail="${execute.id}"]`) !== null,
  })
  expect(opened()).toEqual({ run: "true", group: "true", detail: true })

  // Each pane opens its own stream, which starts with a snapshot.
  const snapshot = () =>
    act(() => {
      latestSource().succeed()
      latestSource().emit("snapshot", aSnapshot([turn]))
    })
  fireEvent.click(screen.getByRole("button", { name: "Expand the console" }))
  await screen.findByRole("dialog", { name: "Session console" })
  snapshot()
  expect(opened()).toEqual({ run: "true", group: "true", detail: true })

  fireEvent.click(screen.getByRole("button", { name: "Collapse the console back into the panel" }))
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
  snapshot()
  expect(opened()).toEqual({ run: "true", group: "true", detail: true })
})

it("keeps a step detail the reader opened open and in view when its step ends", () => {
  const turn = aTurn({ state: "running", ended_at: null })
  const tool = aToolStep(turn.id, { status: "running", ended_at: null })
  turn.steps = [tool]
  turn.segments = [run(tool, { steps: 1, completed: 0, running: 1, ended_at: null })]
  const { source } = renderConsole(aSnapshot([turn]), "running")
  fireEvent.click(within(transcript()).getByRole("button", { name: /running execute/ }))
  expect(transcript().querySelector(`[data-step-detail="${tool.id}"]`)).not.toBeNull()

  act(() =>
    source.emit(
      "update",
      anUpdate(2, [{ op: "item_upsert", step: { ...tool, status: "completed" } }]),
    ),
  )

  expect(runHead().getAttribute("aria-expanded")).toBe("false")
  const row = within(transcript()).getByRole("button", { name: /completed execute/ })
  expect(row.getAttribute("aria-expanded")).toBe("true")
  expect(transcript().querySelector(`[data-step-detail="${tool.id}"]`)).not.toBeNull()
})

it("brings back the row at the top, by its share above the box, in a box of another width", async () => {
  const turn = aTurn()
  const message = aMessageStep(turn.id, { content: text("A long answer") })
  turn.segments = [{ type: "message", id: message.id }]
  turn.shown = [message]
  renderConsole(aSnapshot([turn]))
  const isMessage = (element: Element) => element.getAttribute("data-step-id") === message.id
  // In the panel the message is 500 px tall; in the wider modal it wraps to 250 px.
  const panel = layOut(
    () => 2000,
    (element) => (isMessage(element) ? [600, 500] : undefined),
  )
  panel.scroll(930)
  const row = () => transcript().querySelector(`[data-step-id="${message.id}"]`) as Element
  expect(panel.offset(row())).toBe(-330)

  fireEvent.click(screen.getByRole("button", { name: "Expand the console" }))
  await screen.findByRole("dialog", { name: "Session console" })
  const modal = layOut(
    () => 1500,
    (element) => (isMessage(element) ? [600, 250] : undefined),
    transcript(),
  )
  act(() => {
    latestSource().succeed()
    latestSource().emit("snapshot", aSnapshot([turn]))
  })

  expect(modal.offset(row())).toBe(-165)
})

/** A `ResizeObserver` stand-in whose callbacks the test runs, as a browser does after a layout. */
function captureResizes() {
  const callbacks: ResizeObserverCallback[] = []
  vi.stubGlobal(
    "ResizeObserver",
    class {
      constructor(callback: ResizeObserverCallback) {
        callbacks.push(callback)
      }
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  )
  onTestFinished(() => {
    vi.unstubAllGlobals()
  })
  return () =>
    act(() => {
      for (const callback of callbacks) callback([], {} as ResizeObserver)
    })
}

it("keeps a restored row at its offset while output grows its content", async () => {
  const resized = captureResizes()
  const turn = aTurn()
  const message = aMessageStep(turn.id, { content: text("A long answer") })
  turn.segments = [{ type: "message", id: message.id }]
  turn.shown = [message]
  renderConsole(aSnapshot([turn]))
  const isMessage = (element: Element) => element.getAttribute("data-step-id") === message.id
  const panel = layOut(
    () => 2000,
    (element) => (isMessage(element) ? [600, 500] : undefined),
  )
  panel.scroll(930)
  fireEvent.click(screen.getByRole("button", { name: "Expand the console" }))
  await screen.findByRole("dialog", { name: "Session console" })
  // The layout settles after the pane is drawn: the message reflows once more.
  let height = 250
  const modal = layOut(
    () => 1250 + height,
    (element) => (isMessage(element) ? [600, height] : undefined),
    transcript(),
  )
  act(() => {
    latestSource().succeed()
    latestSource().emit("snapshot", aSnapshot([turn]))
  })
  const row = () => transcript().querySelector(`[data-step-id="${message.id}"]`) as Element
  expect(modal.offset(row())).toBe(-165)
  height = 200
  resized()
  expect(modal.offset(row())).toBe(-132)

  // Output grows the message under the top edge.
  height = 400
  act(() =>
    latestSource().emit(
      "update",
      anUpdate(2, [{ op: "text_append", turn_id: turn.id, item_id: message.id, text: " more" }]),
    ),
  )
  resized()

  expect(modal.offset(row())).toBe(-132)
})

it("marks New output when an open step detail below the view grows from a new detail_rev", async () => {
  const resized = captureResizes()
  const turn = aTurn({ state: "running", ended_at: null })
  const tool = aToolStep(turn.id, { status: "running", ended_at: null })
  turn.steps = [tool]
  turn.segments = [run(tool, { steps: 1, completed: 0, running: 1, ended_at: null })]
  const reads = [
    { output: "line 1", rev: 1 },
    { output: "line 1\nline 2\nline 3", rev: 2 },
  ]
  let release: () => void = () => {}
  const late = new Promise<void>((resolve) => {
    release = resolve
  })
  replies[`/trajectory/items/${tool.id}`] = () => {
    const read = reads.shift() ?? { output: "", rev: 0 }
    const answer = () =>
      Response.json({
        id: tool.id,
        tool_call_id: tool.tool_call_id,
        title: tool.title,
        status: "running",
        detail_rev: read.rev,
        detail: { type: "command", command: "npm test", truncated: false, output: read.output },
      })
    return read.rev === 2 ? late.then(answer) : answer()
  }
  const { source } = renderConsole(aSnapshot([turn]), "running")
  fireEvent.click(within(transcript()).getByRole("button", { name: /running execute/ }))
  await within(transcript()).findByText(/line 1/)
  const lines = () => (transcript().textContent?.includes("line 3") ? 200 : 0)
  const box = layOut(
    () => 1000 + lines(),
    () => undefined,
  )
  box.scroll(300)
  const jump = () => screen.getByRole("button", { name: /Jump to latest/ })

  act(() =>
    source.emit("update", anUpdate(2, [{ op: "item_upsert", step: { ...tool, detail_rev: 2 } }])),
  )
  expect(jump().textContent).toBe("")

  await act(async () => release())
  await within(transcript()).findByText(/line 3/)
  resized()

  expect(jump().textContent).toBe("New output")
})

it("keeps the head row of an opened run in place while its steps load and fill the box", async () => {
  const resized = captureResizes()
  const turn = aTurn()
  const steps = [aToolStep(turn.id), aToolStep(turn.id), aToolStep(turn.id)]
  turn.segments = [run(steps[0] as StepDto)]
  let release: () => void = () => {}
  const late = new Promise<void>((resolve) => {
    release = resolve
  })
  replies[`/trajectory/turns/${turn.id}/steps`] = () =>
    late.then(() => Response.json({ steps, earlier_steps: 0 }))
  renderConsole(aSnapshot([turn]))
  // The transcript just fits the box until the steps arrive and overflow it.
  const box = layOut(
    () => (stepRows() > 0 ? 400 : 200),
    (element) => (isRunHead(element) ? [90, 20] : undefined),
  )
  expect(box.offset(runHead())).toBe(90)

  fireEvent.click(runHead())
  await within(transcript()).findByText(/Loading/)
  resized()
  await act(async () => release())
  await waitFor(() => expect(stepRows()).toBeGreaterThan(0))
  resized()

  expect(box.offset(runHead())).toBe(90)
})

it("marks New output when a visible raw result below the view grows from a new detail_rev", async () => {
  const resized = captureResizes()
  const turn = aTurn({ state: "running", ended_at: null })
  const tool = aToolStep(turn.id, { status: "running", ended_at: null })
  turn.steps = [tool]
  turn.segments = [run(tool, { steps: 1, completed: 0, running: 1, ended_at: null })]
  let release: () => void = () => {}
  const late = new Promise<void>((resolve) => {
    release = resolve
  })
  const answer = (rev: number, output: string, raw: string) =>
    Response.json({
      id: tool.id,
      tool_call_id: tool.tool_call_id,
      title: tool.title,
      status: "running",
      detail_rev: rev,
      detail: { type: "command", command: "npm test", truncated: false, output },
      raw: { input: { command: "npm test" }, output: raw },
    })
  let current = 1
  const formatted: number[] = []
  const rest = daemonFetch.getMockImplementation()
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(input, init)
    const url = new URL(request.url)
    if (!url.pathname.endsWith(`/trajectory/items/${tool.id}`)) return rest?.(input, init) as never
    if (url.searchParams.get("raw") !== "true") {
      formatted.push(current)
      return answer(current, "same", "")
    }
    return current === 2
      ? late.then(() => answer(2, "same", "r1\nr2\nr3"))
      : answer(1, "same", "r1")
  })
  const { source } = renderConsole(aSnapshot([turn]), "running")
  fireEvent.click(within(transcript()).getByRole("button", { name: /running execute/ }))
  await within(transcript()).findByText(/same/)
  fireEvent.click(within(transcript()).getByRole("button", { name: "Raw" }))
  await within(transcript()).findByText(/r1/)
  const lines = () => (transcript().textContent?.includes("r3") ? 200 : 0)
  const box = layOut(
    () => 1000 + lines(),
    () => undefined,
  )
  box.scroll(300)
  const jump = () => screen.getByRole("button", { name: /Jump to latest/ })

  current = 2
  act(() =>
    source.emit("update", anUpdate(2, [{ op: "item_upsert", step: { ...tool, detail_rev: 2 } }])),
  )
  // The formatted read settles first, with the same layout.
  await waitFor(() => expect(formatted).toContain(2))
  await act(async () => {})
  resized()
  expect(jump().textContent).toBe("")

  await act(async () => release())
  await within(transcript()).findByText(/r3/)
  resized()

  expect(jump().textContent).toBe("New output")
})

it("does not mark New output when the reader opens Raw again at a new detail_rev", async () => {
  const resized = captureResizes()
  const turn = aTurn({ state: "running", ended_at: null })
  const tool = aToolStep(turn.id, { status: "running", ended_at: null })
  turn.steps = [tool]
  turn.segments = [run(tool, { steps: 1, completed: 0, running: 1, ended_at: null })]
  let current = 1
  const formatted: number[] = []
  const rest = daemonFetch.getMockImplementation()
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(input, init)
    const url = new URL(request.url)
    if (!url.pathname.endsWith(`/trajectory/items/${tool.id}`)) return rest?.(input, init) as never
    if (url.searchParams.get("raw") !== "true") formatted.push(current)
    return Response.json({
      id: tool.id,
      tool_call_id: tool.tool_call_id,
      title: tool.title,
      status: "running",
      detail_rev: current,
      detail: { type: "command", command: "npm test", truncated: false, output: "same" },
      raw: { input: { command: "npm test" }, output: current === 1 ? "r1" : "r1\nr2\nr3" },
    })
  })
  const { source } = renderConsole(aSnapshot([turn]), "running")
  fireEvent.click(within(transcript()).getByRole("button", { name: /running execute/ }))
  await within(transcript()).findByText(/same/)
  fireEvent.click(within(transcript()).getByRole("button", { name: "Raw" }))
  await within(transcript()).findByText(/r1/)
  fireEvent.click(within(transcript()).getByRole("button", { name: "Raw" }))
  const lines = () => (transcript().textContent?.includes("r3") ? 200 : 0)
  const box = layOut(
    () => 1000 + lines(),
    () => undefined,
  )
  box.scroll(300)
  current = 2
  act(() =>
    source.emit("update", anUpdate(2, [{ op: "item_upsert", step: { ...tool, detail_rev: 2 } }])),
  )
  await waitFor(() => expect(formatted).toContain(2))
  await act(async () => {})
  resized()

  fireEvent.click(within(transcript()).getByRole("button", { name: "Raw" }))
  await within(transcript()).findByText(/r3/)
  resized()

  expect(screen.getByRole("button", { name: /Jump to latest/ }).textContent).toBe("")
})

it("marks New output when a visible raw result grows from a revision that came before its first read", async () => {
  const resized = captureResizes()
  const turn = aTurn({ state: "running", ended_at: null })
  const tool = aToolStep(turn.id, { status: "running", ended_at: null })
  turn.steps = [tool]
  turn.segments = [run(tool, { steps: 1, completed: 0, running: 1, ended_at: null })]
  let release: () => void = () => {}
  const late = new Promise<void>((resolve) => {
    release = resolve
  })
  let current = 1
  const formatted: number[] = []
  const rest = daemonFetch.getMockImplementation()
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(input, init)
    const url = new URL(request.url)
    if (!url.pathname.endsWith(`/trajectory/items/${tool.id}`)) return rest?.(input, init) as never
    const isRaw = url.searchParams.get("raw") === "true"
    if (!isRaw) formatted.push(current)
    // The first raw read never answers before the revision after it.
    if (isRaw && current === 1) return new Promise<Response>(() => {})
    if (isRaw) await late
    return Response.json({
      id: tool.id,
      tool_call_id: tool.tool_call_id,
      title: tool.title,
      status: "running",
      detail_rev: current,
      detail: { type: "command", command: "npm test", truncated: false, output: "same" },
      raw: { input: { command: "npm test" }, output: "r1\nr2\nr3" },
    })
  })
  const { source } = renderConsole(aSnapshot([turn]), "running")
  fireEvent.click(within(transcript()).getByRole("button", { name: /running execute/ }))
  await within(transcript()).findByText(/same/)
  fireEvent.click(within(transcript()).getByRole("button", { name: "Raw" }))
  const lines = () => (transcript().textContent?.includes("r3") ? 200 : 0)
  const box = layOut(
    () => 1000 + lines(),
    () => undefined,
  )
  box.scroll(300)

  current = 2
  act(() =>
    source.emit("update", anUpdate(2, [{ op: "item_upsert", step: { ...tool, detail_rev: 2 } }])),
  )
  await waitFor(() => expect(formatted).toContain(2))
  await act(async () => {})
  resized()
  await act(async () => release())
  await within(transcript()).findByText(/r3/)
  resized()

  expect(screen.getByRole("button", { name: /Jump to latest/ }).textContent).toBe("New output")
})
