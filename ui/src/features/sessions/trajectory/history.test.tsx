// @vitest-environment jsdom
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react"
import { afterEach, beforeEach, expect, it, vi } from "vitest"
import type { StepDto, TurnDto } from "@/api"
import { latestSource, stubEventSource } from "@/test/event-source"
import { daemonFetch, renderScreen } from "@/test/harness"
import {
  aMessageStep,
  anUpdate,
  aQuestionStep,
  aSnapshot,
  aSubagentStep,
  aToolStep,
  aTurn,
  text,
} from "@/test/trajectory"
import { consoleViewKey, updateViewState } from "../console/console-view-state"
import { LaneTab } from "./lane-transcript"
import { TrajectoryConsole } from "./trajectory-console"

let enter: () => void
beforeEach(() => {
  stubEventSource()
  vi.stubGlobal(
    "IntersectionObserver",
    class {
      constructor(callback: IntersectionObserverCallback) {
        enter = () =>
          callback(
            [{ isIntersecting: true } as IntersectionObserverEntry],
            this as unknown as IntersectionObserver,
          )
      }
      observe() {}
      disconnect() {}
    },
  )
  updateViewState(consoleViewKey("local", "http://127.0.0.1:7676", "history"), {
    blockFolds: {},
    rowFolds: {},
    runReads: {},
    anchor: undefined,
    turnEarlier: {},
    oldest: undefined,
  })
})
afterEach(() => {
  vi.unstubAllGlobals()
})

async function checkLeadingHistory(lane: string) {
  const turn = aTurn({ lane, answer: [] })
  const id = (n: number) => `01HISTORY${String(n).padStart(17, "0")}`
  const tool = (n: number, title: string) =>
    aToolStep(turn.id, { lane, id: id(n), title, subject: null })
  const older: StepDto[] = [
    tool(1, "Before message"),
    aMessageStep(turn.id, {
      lane,
      id: id(2),
      content: text("## Older heading\n\n<<<untrusted>>>Older prose whole<<<end untrusted>>>"),
    }),
    tool(3, "Before question"),
    aQuestionStep(turn.id, {
      lane,
      id: id(4),
      question: "Older question whole",
      options: [{ id: "blue", label: "Older option" }],
      answer: "Older answer",
      state: "answered",
    }),
    tool(5, "Between older messages"),
    aMessageStep(turn.id, { lane, id: id(6), content: text("Older last paragraph") }),
    tool(7, "Before recent messages"),
  ]
  const recent = Array.from({ length: 20 }, (_, n) =>
    aMessageStep(turn.id, { lane, id: id(n + 8), content: text(`Recent message ${n + 1}`) }),
  )
  const leading: Extract<TurnDto["segments"][number], { type: "run" }> = {
    type: "run",
    id: id(1),
    before: id(8),
    steps: 7,
    messages: 2,
    questions: 1,
    completed: 4,
    failed: 0,
    cancelled: 0,
    interrupted: 0,
    running: 0,
    started_at: turn.started_at,
    ended_at: turn.ended_at,
  }
  turn.segments = [leading, ...recent.map((step) => ({ type: "message" as const, id: step.id }))]
  turn.shown = recent
  const cursors: (string | null)[] = []
  let release: (() => void) | undefined
  const delay = new Promise<void>((resolve) => {
    release = resolve
  })
  daemonFetch.mockImplementation(async (input) => {
    const url = new URL(input instanceof Request ? input.url : String(input))
    if (url.pathname.endsWith("/questions")) return Response.json([])
    // A lane's route answers with the header of the main turn around the lane (trajectory).
    if (url.pathname.endsWith("/trajectory"))
      return Response.json(aSnapshot([{ ...turn, lane: "main" }]))
    if (url.pathname.endsWith("/steps")) {
      expect(url.searchParams.get("subagent")).toBe(lane === "main" ? null : lane)
      const before = url.searchParams.get("before")
      cursors.push(before)
      await delay
      const eligible = older.filter((step) => before === null || step.id < before)
      const steps = eligible.slice(-3)
      return Response.json({ steps, earlier_steps: eligible.length - steps.length })
    }
    return new Response(null, { status: 204 })
  })
  if (lane === "main") {
    renderScreen(<TrajectoryConsole host="local" sessionId="history" status="idle" />)
    act(() => {
      latestSource().succeed()
      latestSource().emit("snapshot", aSnapshot([turn]))
    })
  } else {
    renderScreen(
      <LaneTab
        host="local"
        sessionId="history"
        viewKey="history"
        subagent={aSubagentStep(turn.id, { subagent_id: lane, task: null })}
        live={{}}
        active
      />,
    )
    await screen.findByText("Recent message 20")
  }
  expect(cursors).toEqual([])
  act(() => enter())
  await waitFor(() => expect(cursors).toEqual([id(8)]))
  screen.getByText("Loading the steps…")
  await act(async () => release?.())
  await screen.findByRole("heading", { name: "Older heading" })
  screen.getByText("Older prose whole")
  // The answered question is one folded row of its answer.
  expect(screen.getByRole("button", { name: /Answered/ }).textContent).toContain("Older answer")
  screen.getByText("Older last paragraph")
  expect(screen.queryByText("Loading the steps…")).toBeNull()
  expect(cursors).toEqual([id(8), id(5), id(2)])
  const article = screen.getByRole("article")
  expect(
    [...article.querySelectorAll("[data-run-id], [data-step-id]")].map(
      (element) => element.getAttribute("data-run-id") ?? element.getAttribute("data-step-id"),
    ),
  ).toEqual(Array.from({ length: 27 }, (_, n) => id(n + 1)))
  expect(article.querySelector("mark")?.textContent).toBe("Older prose whole")
  for (const button of within(article).getAllByRole("button", { expanded: false }))
    fireEvent.click(button)
  await screen.findByRole("button", { name: /Before message/ })
  screen.getByText("Older question whole")
  screen.getByText("Older option")
  expect(cursors).toEqual([id(8), id(5), id(2)])
  if (lane === "main") {
    fireEvent.click(screen.getByRole("button", { name: "Find in transcript" }))
    const field = screen.getByRole("textbox", { name: "Find in transcript" })
    for (const value of [
      "Older prose whole",
      "Older question whole",
      "Older option",
      "Older answer",
      "Recent message 20",
    ]) {
      fireEvent.change(field, { target: { value } })
      expect(within(field.closest("search") as HTMLElement).getByRole("status").textContent).toBe(
        "1 of 1",
      )
    }
  }
}

it("loads leading main history once per page with whole ordered content and Find", async () => {
  await checkLeadingHistory("main")
})

it("loads leading subagent history once per page with whole ordered content", async () => {
  await checkLeadingHistory("child")
})

it("keeps whole messages and ends the loading line while a running turn grows", async () => {
  const turn = aTurn({ state: "running", ended_at: null, answer: [] })
  const id = (n: number) => `01GROWS${String(n).padStart(19, "0")}`
  const all: StepDto[] = Array.from({ length: 8 }, (_, n) =>
    n % 2 === 0
      ? aToolStep(turn.id, { id: id(n), place: n })
      : aMessageStep(turn.id, { id: id(n), place: n, content: text(`Message ${n}`) }),
  )
  const leading = (end: number): TurnDto["segments"][number] => ({
    type: "run",
    id: id(0),
    before: id(end),
    steps: end,
    messages: Math.floor(end / 2),
    questions: 0,
    completed: Math.ceil(end / 2),
    failed: 0,
    cancelled: 0,
    interrupted: 0,
    running: 0,
    started_at: turn.started_at,
    ended_at: turn.started_at,
  })
  const run = (n: number): TurnDto["segments"][number] => ({
    ...(leading(n + 1) as Extract<TurnDto["segments"][number], { type: "run" }>),
    id: id(n),
    steps: 1,
    messages: 0,
    completed: 1,
  })
  const cursors: (string | null)[] = []
  daemonFetch.mockImplementation(async (input) => {
    const url = new URL(input instanceof Request ? input.url : String(input))
    if (url.pathname.endsWith("/questions")) return Response.json([])
    if (url.pathname.endsWith("/steps")) {
      const before = url.searchParams.get("before")
      cursors.push(before)
      const older = all.filter((step) => before === null || step.id < before)
      const steps = older.slice(-3)
      return Response.json({ steps, earlier_steps: older.length - steps.length })
    }
    return new Response(null, { status: 204 })
  })
  // The snapshot holds the two newest messages and the last step alone.
  turn.segments = [
    leading(5),
    { type: "message", id: id(5) },
    run(6),
    { type: "message", id: id(7) },
  ]
  turn.shown = [all[5] as StepDto, all[7] as StepDto] as TurnDto["shown"]
  turn.steps = [all[7] as StepDto]
  renderScreen(<TrajectoryConsole host="local" sessionId="history" status="running" />)
  act(() => {
    latestSource().succeed()
    latestSource().emit("snapshot", aSnapshot([turn]))
  })
  act(() => enter())
  await screen.findByText("Message 1")
  await waitFor(() => expect(screen.queryByText("Loading the steps…")).toBeNull())
  expect(cursors).toEqual([id(5), id(2)])

  // An upsert has no steps and no shown messages.
  const upsert = { ...turn, steps: [], shown: [] }
  act(() => latestSource().emit("update", anUpdate(2, [{ op: "turn_upsert", turn: upsert }])))
  screen.getByText("Message 5")
  expect(screen.queryByText("Loading the steps…")).toBeNull()

  // The leading run takes a message and a run that no page holds.
  const grown = { ...upsert, segments: [leading(7), { type: "message" as const, id: id(7) }] }
  act(() => latestSource().emit("update", anUpdate(3, [{ op: "turn_upsert", turn: grown }])))
  await waitFor(() => expect(cursors).toEqual([id(5), id(2), id(7)]))
  await waitFor(() => expect(screen.queryByText("Loading the steps…")).toBeNull())
  const shown = screen.getByRole("article").textContent ?? ""
  const places = [1, 3, 5, 7].map((n) => shown.indexOf(`Message ${n}`))
  expect(places).toEqual([...places].sort((a, b) => a - b))
  expect(places).not.toContain(-1)
  expect(cursors).toHaveLength(3)
})
