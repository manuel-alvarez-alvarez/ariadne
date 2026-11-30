// @vitest-environment jsdom

/**
 * The live state of a session in the turn console, outside the activity
 * fold: the plan, the status row, the notices, the marks of answered
 * permissions, the title and find. And the view the console keeps for each
 * session through expand, collapse and a change of tab.
 */

import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, beforeEach, expect, it, vi } from "vitest"

import type { StepDto, TrajectorySnapshotDto, TurnDto } from "@/api"
import { latestSource, stubEventSource } from "@/test/event-source"
import { aSession } from "@/test/fixtures"
import { daemonFetch, renderScreen } from "@/test/harness"
import {
  aMessageStep,
  anErrorStep,
  anId,
  anUpdate,
  aPermissionStep,
  aQuestionStep,
  aSnapshot,
  aSubagentStep,
  aToolStep,
  aTurn,
  text,
} from "@/test/trajectory"

import { consoleViewKey, updateViewState } from "../console/console-view-state"
import { SessionDetailView } from "../session-detail-view"
import { TrajectoryConsole } from "./trajectory-console"

const SESSION_ID = "01JSESS0000000000000000101"

type Plan = TrajectorySnapshotDto["plans"][number]
type NoteStep = Extract<StepDto, { type: "note" }>
type CompactionStep = Extract<StepDto, { type: "compaction" }>

/** Each request the console made, with its path and query. */
const requests: { method: string; path: string; query: URLSearchParams }[] = []
/** Replies by `GET path`, else the steps of no turn, else the open questions, else an empty 204. */
let replies: Record<string, (Response | (() => Promise<Response>))[]> = {}

afterEach(() => {
  vi.restoreAllMocks()
})

beforeEach(() => {
  updateViewState(consoleViewKey("local", "http://127.0.0.1:7676", SESSION_ID), {
    draft: "",
    failed: [],
    scrollTop: 0,
    following: true,
    oldest: undefined,
    blockFolds: {},
    rowFolds: {},
    runReads: {},
    anchor: undefined,
    turnEarlier: {},
  })
  stubEventSource()
  requests.length = 0
  replies = {}
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(input, init)
    const url = new URL(request.url)
    requests.push({ method: request.method, path: url.pathname, query: url.searchParams })
    const reply = replies[`${request.method} ${url.pathname}`]?.shift()
    if (reply) return typeof reply === "function" ? reply() : reply
    if (url.pathname.endsWith("/steps")) return Response.json({ steps: [], earlier_steps: 0 })
    if (url.pathname.endsWith("/questions")) return Response.json([])
    return new Response(null, { status: 204 })
  })
})

function reply(path: string, ...answers: (Response | (() => Promise<Response>))[]) {
  replies[`GET /v1/sessions/${SESSION_ID}${path}`] = answers
}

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

function input() {
  return screen.getByRole("textbox", { name: "Message the agent" }) as HTMLTextAreaElement
}

function article(turn: TurnDto) {
  const found = transcript().querySelector<HTMLElement>(`[data-turn-id="${turn.id}"]`)
  if (!found) throw new Error(`turn ${turn.id} is not drawn`)
  return found
}

/** The activity line of a turn: its first disclosure. */
function activityLine(turn: TurnDto) {
  const line = within(article(turn)).getAllByRole("button")[0]
  if (!line) throw new Error(`turn ${turn.id} has no activity line`)
  return line
}

function sizeLog(log: HTMLElement, state: { height: () => number; top: number }) {
  Object.defineProperty(log, "scrollHeight", { configurable: true, get: state.height })
  Object.defineProperty(log, "clientHeight", { configurable: true, get: () => 200 })
  Object.defineProperty(log, "scrollTop", {
    configurable: true,
    get: () => state.top,
    // A browser clamps the offset to the scroll range.
    set: (value: number) => {
      state.top = Math.max(0, Math.min(value, state.height() - 200))
    },
  })
}

function aPlan(turnId: string, statuses: string[], overrides: Partial<Plan> = {}): Plan {
  return {
    plan_id: anId(),
    variant: "entries",
    entries: statuses.map((status, index) => ({
      content: ["Read the code", "Write the test", "Make it pass"][index] ?? `Entry ${index}`,
      status,
    })),
    turn_id: turnId,
    removed: false,
    updated_at: "2026-11-14T10:00:30Z",
    ...overrides,
  }
}

function aNote(turnId: string, severity: "info" | "warning", value: string): NoteStep {
  return {
    type: "note",
    id: anId(),
    turn_id: turnId,
    lane: "main",
    created_at: "2026-11-14T10:00:10Z",
    origin: "notice",
    severity,
    text: value,
  }
}

function aCompaction(turnId: string): CompactionStep {
  return {
    type: "compaction",
    id: anId(),
    turn_id: turnId,
    lane: "main",
    created_at: "2026-11-14T10:00:12Z",
    compaction_id: "c1",
    status: "completed",
    summary: text("The summary"),
  }
}

it("shows one plan line above the composer while a plan has an open entry, and a finished plan in its turn", async () => {
  const user = userEvent.setup({ delay: null })
  const turn = aTurn()
  const plan = aPlan(turn.id, ["completed", "in_progress", "pending"])
  const { source } = renderConsole(aSnapshot([turn], { plans: [plan] }))

  const dock = screen.getByRole("region", { name: "Console dock" })
  const line = within(dock).getByRole("button", { expanded: false })
  expect(line.textContent).toBe("Plan 1/3·Write the test")
  expect(within(article(turn)).queryByRole("region", { name: "Plan" })).toBeNull()

  await user.click(line)
  const entries = within(dock).getByRole("list", { name: "Plan entries" })
  expect(
    within(entries)
      .getAllByRole("listitem")
      .map((one) => one.textContent),
  ).toEqual(["✓Read the code", "●Write the test", "○Make it pass"])

  act(() =>
    source.emit(
      "update",
      anUpdate(2, [
        {
          op: "plan_upsert",
          plan: aPlan(turn.id, ["completed", "completed", "completed"], {
            plan_id: plan.plan_id,
          }),
        },
      ]),
    ),
  )
  expect(screen.queryByRole("region", { name: "Console dock" })).toBeNull()
  const finished = within(article(turn)).getByRole("region", { name: "Plan" })
  expect(within(finished).getByRole("button").textContent).toBe("Plan 3/3·done")
})

it("shows the state, the tool, the clock, the model, the context and the cost in one row, named", () => {
  const turn = aTurn({ state: "running", ended_at: null, answer: [] })
  const snapshot = aSnapshot([
    { ...turn, steps: [aToolStep(turn.id, { status: "running", subject: "npm test" })] },
  ])
  snapshot.session = {
    ...snapshot.session,
    running_turn_id: turn.id,
    seat: "reviewer",
    step: "review",
    host: "build-1",
    agent: "codex-acp",
    model: "opus",
    effort: "high",
    mode: { current_id: "code", available: [{ id: "code", name: "Code" }] },
    config_options: [
      {
        id: "model",
        name: "Model",
        category: "model",
        current_value: "opus",
        values: [{ value: "opus", name: "Opus 5.5" }],
      },
    ],
    context: { used: 50_000, size: 200_000 },
    cost: { amount: 0.42, currency: "USD" },
    usage: { input_tokens: 1200, output_tokens: 340, cached_input_tokens: 0 },
  }
  renderConsole(snapshot, "running")

  const rows = screen.getAllByRole("region", { name: "Session status" })
  expect(rows).toHaveLength(1)
  const row = rows[0] as HTMLElement
  expect(row.querySelectorAll("[data-row=line]")).toHaveLength(1)
  const state = row.querySelector("[data-row=state]") as HTMLElement
  expect(state.textContent).toMatch(/^running npm test\d+s$|^running npm test.*\d+m \d+s$/)
  const facts = within(row).getByRole("list", { name: "Session facts" })
  expect(
    within(facts)
      .getAllByRole("listitem")
      .map((fact) => fact.getAttribute("aria-label")),
  ).toEqual(["Model: Opus 5.5", "Context used: 25%", "Cost: $0.42"])
  // No other fact shows: the seat, the step, the host, the agent, the effort, the mode and the tokens are the panel's.
  expect(facts.textContent).toBe("Opus 5.5context 25%$0.42")
  expect(row.textContent).not.toMatch(/reviewer|review\b|build-1|codex-acp|high|mode|↑/)
  // jsdom lays nothing out: the classes keep the row to one line of whole facts,
  // and the browser proof of spec 015 rule 99b measures them.
  expect(facts.className).toContain("whitespace-nowrap")
  expect(facts.className).toContain("overflow-hidden")
  expect(facts.className).toContain("h-4")
})

it("follows a session_patch in the model of the row", () => {
  const snapshot = aSnapshot([aTurn()])
  snapshot.session = { ...snapshot.session, model: "opus" }
  const { source } = renderConsole(snapshot)
  expect(screen.getByLabelText("Model: opus")).toBeTruthy()

  act(() => {
    source.emit(
      "update",
      anUpdate(2, [{ op: "session_patch", session: { ...snapshot.session, model: "sonnet" } }]),
    )
  })
  expect(screen.getByLabelText("Model: sonnet")).toBeTruthy()
  expect(screen.queryByLabelText("Model: opus")).toBeNull()
})

it("shows the context in the warning colour from 80% and in the danger colour from 95%", () => {
  const colourOf = (used: number) => {
    cleanup()
    const snapshot = aSnapshot([aTurn()])
    snapshot.session = { ...snapshot.session, context: { used, size: 100 } }
    renderConsole(snapshot)
    return screen.getByLabelText(/^Context used/).className
  }
  expect(colourOf(79)).not.toMatch(/status-warn|status-danger/)
  expect(colourOf(80)).toContain("text-status-warn")
  expect(colourOf(94)).toContain("text-status-warn")
  expect(colourOf(95)).toContain("text-status-danger-fg")
  // The share is not rounded before it meets a threshold.
  expect(colourOf(79.5)).not.toMatch(/status-warn|status-danger/)
  expect(colourOf(94.5)).not.toContain("text-status-danger-fg")
})

/** Lay the row out: it is `room` px wide, and each fact is as wide as `widthOf` says. */
function layOut(room: number, widthOf: (text: string) => number) {
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockImplementation(function (
    this: HTMLElement,
  ) {
    return this.getAttribute("data-row") === "line" ? room : 0
  })
  vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockImplementation(function (
    this: HTMLElement,
  ) {
    return this.parentElement?.getAttribute("aria-hidden") === "true"
      ? widthOf(this.textContent ?? "")
      : 0
  })
}

function allFacts(): TrajectorySnapshotDto {
  const snapshot = aSnapshot([aTurn()])
  snapshot.session = {
    ...snapshot.session,
    model: "opus",
    context: { used: 10, size: 100 },
    cost: { amount: 1, currency: "USD" },
  }
  return snapshot
}

const shownFacts = () =>
  within(screen.getByRole("region", { name: "Session status" }))
    .queryAllByRole("listitem")
    .map((fact) => fact.getAttribute("aria-label")?.split(":")[0])

it("drops whole facts of a narrow row in rank order: the cost, the model, then the context", () => {
  // Three facts of 100 px and two gaps of 12 px need 324 px. The row keeps a gap of 12 px after
  // the state, and the icon and the word are 0 px wide here, with the gap of 6 px between them.
  const need = 3 * 100 + 2 * 12 + 12 + 6
  const order = [
    [need, ["Model", "Context used", "Cost"]],
    [need - 1, ["Model", "Context used"]],
    [need - 112 - 1, ["Context used"]],
    [need - 224 - 1, []],
  ] as const
  for (const [room, left] of order) {
    layOut(room, () => 100)
    renderConsole(allFacts())
    expect(shownFacts()).toEqual(left)
    cleanup()
    vi.restoreAllMocks()
  }
})

it("drops a model that is wider than the row whole, never cut", () => {
  layOut(300, (text) => (text === "opus" ? 585 : 100))
  renderConsole(allFacts())

  expect(shownFacts()).not.toContain("Model")
  expect(shownFacts()).toEqual(["Context used"])
})

it("limits the dock to a share of the window and scrolls it, so a long question keeps its answers in reach", () => {
  const turn = aTurn({ state: "running", ended_at: null })
  renderConsole(aSnapshot([{ ...turn, attention: [aPermissionStep(turn.id)] }]), "running")

  const dock = screen.getByRole("region", { name: "Console dock" })
  expect(dock.className).toContain("max-h-[45vh]")
  expect(dock.className).toContain("overflow-y-auto")
  // jsdom lays out nothing: the dock may shrink, so a short console keeps the
  // composer and the status row. A browser probe of the built app measured it.
  expect(dock.className).not.toContain("shrink-0")
})

it("shows waiting for you in the warning colour while a permission or a question is open", () => {
  const turn = aTurn({ state: "running", ended_at: null, answer: [] })
  const first = aSnapshot([{ ...turn, attention: [aPermissionStep(turn.id)] }])
  renderConsole(first, "running")
  const state = () =>
    screen
      .getByRole("region", { name: "Session status" })
      .querySelector("[data-row=state]") as HTMLElement
  expect(state().textContent).toContain("waiting for you")
  expect(state().className).toContain("text-status-warn")
  cleanup()

  renderConsole(aSnapshot([{ ...turn, attention: [aQuestionStep(turn.id)] }]), "running")
  expect(state().textContent).toContain("waiting for you")
  expect(state().className).toContain("text-status-warn")
})

it("shows waiting for you for an open question while no turn runs", () => {
  const turn = aTurn()
  renderConsole(aSnapshot([{ ...turn, attention: [aQuestionStep(turn.id)] }]), "running")

  const state = screen
    .getByRole("region", { name: "Session status" })
    .querySelector("[data-row=state]") as HTMLElement
  expect(state.textContent).toBe("waiting for you")
  expect(state.className).toContain("text-status-warn")
})

it("words the state as starting, idle, thinking, running with the tool, failed or ended", () => {
  const word = (
    status: "starting" | "idle" | "failed" | "exited",
    turns: TurnDto[] = [aTurn()],
  ) => {
    cleanup()
    const snapshot = aSnapshot(turns)
    snapshot.session.status = status
    renderConsole(snapshot)
    return (
      screen
        .getByRole("region", { name: "Session status" })
        .querySelector("[data-row=state]") as HTMLElement
    ).textContent
  }
  expect(word("starting")).toBe("starting")
  expect(word("idle")).toBe("idle")
  expect(word("failed")).toBe("failed")
  expect(word("exited")).toBe("ended")

  cleanup()
  const turn = aTurn({ state: "running", ended_at: null, answer: [] })
  const tool = aToolStep(turn.id, { status: "running", subject: "npm test" })
  const snapshot = aSnapshot([{ ...turn, steps: [tool] }])
  snapshot.session.status = "running"
  renderConsole(snapshot, "running")
  const row = screen.getByRole("region", { name: "Session status" })
  expect(row.querySelector("[data-row=state]")?.textContent).toMatch(/^running npm test\d/)
})

it("links each running subagent and each subagent of the newest turn above the composer, and opens one in the transcript", async () => {
  const user = userEvent.setup()
  const older = aTurn()
  const newest = aTurn({ state: "running", ended_at: null, answer: [] })
  const stillRunning = aSubagentStep(older.id, { title: "Watch the build", state: "running" })
  const finishedOld = aSubagentStep(older.id, { title: "Old survey", state: "completed" })
  const ofNewest = aSubagentStep(newest.id, { title: "Explore the tests", state: "failed" })
  const permission = aPermissionStep(newest.id)
  renderConsole(
    aSnapshot(
      [
        { ...older, steps: [stillRunning, finishedOld] },
        { ...newest, steps: [ofNewest], attention: [permission] },
      ],
      { subagents: [stillRunning, finishedOld, ofNewest] },
    ),
    "running",
  )

  const dock = screen.getByRole("region", { name: "Console dock" })
  const strip = within(dock).getByRole("navigation", { name: "Subagents" })
  expect(
    within(strip)
      .getAllByRole("button")
      .map((link) => link.getAttribute("aria-label")),
  ).toEqual(["Open subagent Watch the build", "Open subagent Explore the tests"])
  within(strip).getByRole("img", { name: "running" })
  within(strip).getByRole("img", { name: "failed" })
  // The permission stays the block nearest to the composer.
  expect(dock.lastElementChild?.getAttribute("aria-label")).toBe("Pending permission")
  expect(strip.compareDocumentPosition(dock.lastElementChild as Element)).toBe(
    Node.DOCUMENT_POSITION_FOLLOWING,
  )
  expect(within(strip).queryByRole("button", { name: "main" })).toBeNull()

  await user.click(within(strip).getByRole("button", { name: "Open subagent Explore the tests" }))
  expect(screen.queryByRole("dialog")).toBeNull()
  expect(screen.queryByRole("complementary", { name: "Full view" })).toBeNull()
  expect(screen.getByRole("log", { name: "Subagent transcript" })).toBeTruthy()
  const back = within(strip).getByRole("button", { name: "main" })
  expect(back).toBe(strip.firstElementChild)
  expect(
    within(strip)
      .getByRole("button", { name: "Open subagent Explore the tests" })
      .getAttribute("aria-current"),
  ).toBe("true")
  expect(screen.queryByRole("log", { name: "Console transcript" })).toBeNull()
  fireEvent.keyDown(input(), { key: "Escape" })
  expect(screen.getByRole("log", { name: "Console transcript" })).toBeTruthy()
  expect(requests.filter((request) => request.path.endsWith("/cancel"))).toHaveLength(0)
  await user.click(within(strip).getByRole("button", { name: "Open subagent Explore the tests" }))
  await user.click(within(strip).getByRole("button", { name: "main" }))
  expect(within(strip).queryByRole("button", { name: "main" })).toBeNull()
})

it("opens a subagent row in the transcript and keeps its content during a live read", async () => {
  const user = userEvent.setup()
  const turn = aTurn({ state: "running", ended_at: null, answer: [] })
  const child = aSubagentStep(turn.id)
  const laneTurn = aTurn({
    lane: child.subagent_id,
    prompt: { id: anId(), content: text("Child prompt"), brief: null, source: "console" },
  })
  reply("/trajectory", Response.json(aSnapshot([laneTurn])))
  const { source } = renderConsole(
    aSnapshot([{ ...turn, steps: [child] }], { subagents: [child] }),
    "running",
  )
  const composer = input()
  const status = screen.getByRole("region", { name: "Session status" })
  await user.click(
    within(article(turn)).getByRole("button", { name: /Explore the tests.*Find the flaky test/ }),
  )
  const lane = screen.getByRole("log", { name: "Subagent transcript" })
  await within(lane).findByText("Child prompt")
  let finish!: (value: Response) => void
  reply(
    "/trajectory",
    () =>
      new Promise<Response>((resolve) => {
        finish = resolve
      }),
  )
  act(() =>
    source.emit(
      "update",
      anUpdate(2, [
        { op: "item_upsert", step: aToolStep(laneTurn.id, { lane: child.subagent_id }) },
      ]),
    ),
  )
  await waitFor(() => expect(finish).toBeTypeOf("function"))
  expect(within(lane).getByText("Child prompt")).toBeTruthy()
  fireEvent.change(composer, { target: { value: "Continue the session" } })
  fireEvent.keyDown(composer, { key: "Enter" })
  await waitFor(() =>
    expect(
      requests.some(
        (request) =>
          request.method === "POST" && request.path === `/v1/sessions/${SESSION_ID}/console/input`,
      ),
    ).toBe(true),
  )
  expect(input()).toBe(composer)
  expect(screen.getByRole("region", { name: "Session status" })).toBe(status)
  await act(async () => finish(Response.json(aSnapshot([laneTurn]))))
  const strip = screen.getByRole("navigation", { name: "Subagents" })
  await user.click(within(strip).getByRole("button", { name: "main" }))
  await user.click(within(strip).getByRole("button", { name: "Open subagent Explore the tests" }))
  expect(screen.getByRole("log", { name: "Subagent transcript" })).toBe(lane)
  expect(within(lane).getByText("Child prompt")).toBeTruthy()
})

it("keeps a separate scroll place for main and each subagent lane", async () => {
  const user = userEvent.setup()
  const turn = aTurn()
  const first = aSubagentStep(turn.id)
  const second = aSubagentStep(turn.id, {
    id: anId(),
    subagent_id: anId(),
    title: "Check the build",
  })
  reply(
    "/trajectory",
    Response.json(aSnapshot([aTurn({ lane: first.subagent_id })])),
    Response.json(aSnapshot([aTurn({ lane: second.subagent_id })])),
  )
  const { source } = renderConsole(aSnapshot([turn], { subagents: [first, second] }))
  const main = transcript()
  // Hidden browser boxes have no scroll range. Model that range without claiming layout proof.
  sizeLog(main, { height: () => (main.closest("[hidden]") ? 0 : 1000), top: 0 })
  main.scrollTop = 200
  fireEvent.scroll(main)
  const strip = screen.getByRole("navigation", { name: "Subagents" })
  const openFirst = () =>
    user.click(within(strip).getByRole("button", { name: "Open subagent Explore the tests" }))
  const openSecond = () =>
    user.click(within(strip).getByRole("button", { name: "Open subagent Check the build" }))
  const back = () => user.click(within(strip).getByRole("button", { name: "main" }))
  await openFirst()
  const firstLog = screen.getByRole("log", { name: "Subagent transcript" })
  await within(firstLog).findByText("Fixed it")
  sizeLog(firstLog, { height: () => (firstLog.hidden ? 0 : 1000), top: 0 })
  firstLog.scrollTop = 180
  fireEvent.scroll(firstLog)
  act(() => source.emit("update", anUpdate(2, [{ op: "item_upsert", step: aToolStep(turn.id) }])))
  await back()
  expect(transcript().scrollTop).toBe(200)
  await openSecond()
  const secondLog = screen.getByRole("log", { name: "Subagent transcript" })
  await within(secondLog).findByText("Fixed it")
  sizeLog(secondLog, { height: () => (secondLog.hidden ? 0 : 1000), top: 0 })
  secondLog.scrollTop = 320
  fireEvent.scroll(secondLog)
  await back()
  expect(transcript().scrollTop).toBe(200)
  await openFirst()
  expect(screen.getByRole("log", { name: "Subagent transcript" }).scrollTop).toBe(180)
  await back()
  expect(transcript().scrollTop).toBe(200)
  await openSecond()
  expect(screen.getByRole("log", { name: "Subagent transcript" }).scrollTop).toBe(320)
  await back()
  expect(transcript().scrollTop).toBe(200)
})

it("shows no strip when no subagent runs or belongs to the newest turn, and keeps an older one in its row", async () => {
  const older = aTurn()
  const newest = aTurn()
  const old = aSubagentStep(older.id, { title: "Old survey", state: "completed" })
  reply(`/trajectory/turns/${older.id}/steps`, Response.json({ steps: [old], earlier_steps: 0 }))
  renderConsole(aSnapshot([{ ...older, steps: [old] }, newest], { subagents: [old] }))

  expect(screen.queryByRole("navigation", { name: "Subagents" })).toBeNull()
  expect(screen.queryByRole("region", { name: "Console dock" })).toBeNull()
  await userEvent.setup().click(activityLine(older))
  await within(article(older)).findByText("Old survey")
})

it("counts no running subagent in the status row, and draws no bar of views for one", () => {
  const turn = aTurn({ state: "running", ended_at: null, answer: [] })
  const child = aSubagentStep(turn.id)
  renderConsole(aSnapshot([{ ...turn, steps: [child] }], { subagents: [child] }), "running")

  const row = screen.getByRole("region", { name: "Session status" })
  expect(row.textContent).not.toMatch(/subagent/)
  expect(screen.queryByRole("tablist", { name: "Console views" })).toBeNull()
  expect(within(article(turn)).getByText("Explore the tests")).toBeTruthy()
})

it("always shows a warning, an error and a compaction in their turn, and an info notice in the fold alone", async () => {
  const user = userEvent.setup({ delay: null })
  const turn = aTurn({ state: "running", ended_at: null, answer: [] })
  const info = aNote(turn.id, "info", "Session started")
  const warning = aNote(turn.id, "warning", "Rate limited · retrying")
  const compaction = aCompaction(turn.id)
  const error = anErrorStep(turn.id)
  const steps = [info, warning, compaction]
  reply(`/trajectory/turns/${turn.id}/steps`, Response.json({ steps, earlier_steps: 0 }))
  renderConsole(
    aSnapshot([{ ...turn, steps, notices: [warning, compaction], attention: [error] }]),
    "running",
  )

  const drawn = article(turn)
  within(drawn).getByText("Rate limited · retrying")
  within(drawn).getByText("Compacted the context")
  within(drawn).getByText("The agent crashed")
  expect(within(drawn).queryByText("Session started")).toBeNull()

  await user.click(activityLine(turn))

  const rows = await within(drawn).findByRole("list", { name: "Steps of the turn" })
  await waitFor(() => within(rows).getByText("Session started"))
  expect(within(drawn).getAllByText("Rate limited · retrying")).toHaveLength(1)
  expect(within(drawn).getAllByText("Compacted the context")).toHaveLength(1)
})

it("marks an answered permission on the row of its call, with who decided", async () => {
  const user = userEvent.setup({ delay: null })
  const turn = aTurn()
  const allowed = aPermissionStep(turn.id, {
    state: "answered",
    answer: { option_id: "allow", label: "Allow once", decided_by: "ai" },
  })
  const rejected = aPermissionStep(turn.id, {
    state: "answered",
    answer: { option_id: "reject", label: "Reject", decided_by: "console" },
  })
  const first = aToolStep(turn.id, {
    title: "Remove the build",
    subject: null,
    tool_call_id: allowed.tool_call_id,
    permission: allowed.id,
  })
  const second = aToolStep(turn.id, {
    title: "Push the branch",
    subject: null,
    tool_call_id: rejected.tool_call_id,
  })
  reply(
    `/trajectory/turns/${turn.id}/steps`,
    Response.json({ steps: [allowed, first, rejected, second], earlier_steps: 0 }),
  )
  renderConsole(aSnapshot([turn]))

  await user.click(activityLine(turn))

  const rows = await within(article(turn)).findAllByRole("listitem")
  expect(rows.map((row) => row.textContent?.trim())).toEqual([
    "Remove the build ✓ Allow once · AI 12s",
    "Push the branch ✗ Reject · you 12s",
  ])
})

it("shows the title that the agent gives as the subtitle of the console", () => {
  const snapshot = aSnapshot([aTurn()])
  snapshot.session = { ...snapshot.session, title: "Fix the login bug" }
  const { source } = renderConsole(snapshot)

  expect(screen.getByLabelText("Session title").textContent).toBe("Fix the login bug")

  act(() =>
    source.emit(
      "update",
      anUpdate(2, [
        { op: "session_patch", session: { ...snapshot.session, title: "Fix the logout bug" } },
      ]),
    ),
  )
  expect(screen.getByLabelText("Session title").textContent).toBe("Fix the logout bug")
})

it("finds the text of the loaded turns and the loaded steps", async () => {
  const user = userEvent.setup({ delay: null })
  const older = aTurn({ answer: text("Fixed it first") })
  const turn = aTurn()
  const tool = aToolStep(turn.id, { subject: "npm test -- login" })
  let release: () => void = () => {}
  const late = new Promise<void>((resolve) => {
    release = resolve
  })
  reply(`/trajectory/turns/${turn.id}/steps`, () =>
    late.then(() => Response.json({ steps: [tool], earlier_steps: 0 })),
  )
  renderConsole(aSnapshot([older, turn], { has_older: true }))

  await user.click(screen.getByRole("button", { name: "Find in transcript" }))
  const field = screen.getByRole("textbox", { name: "Find in transcript" })
  const find = field.closest("search") as HTMLElement
  await user.type(field, "fixed")
  expect(within(find).getByRole("status").textContent).toBe("1 of 2")
  within(find).getByText("Older history remains unloaded.", { exact: false })

  // A step is found once the console loaded it, and not before: an open fold loads it.
  fireEvent.change(field, { target: { value: "-- login" } })
  expect(within(find).getByRole("status").textContent).toBe("No matches in loaded messages")
  fireEvent.click(activityLine(turn))
  expect(within(find).getByRole("status").textContent).toBe("No matches in loaded messages")
  await act(async () => release())
  await waitFor(() => expect(within(find).getByRole("status").textContent).toBe("1 of 1"))
})

it("counts a displayed final answer once", () => {
  const turn = aTurn()
  const message = aMessageStep(turn.id, { content: text("Unique final answer") })
  renderConsole(
    aSnapshot([{ ...turn, shown: [message], answer: message.content, answer_step_id: message.id }]),
  )

  fireEvent.click(screen.getByRole("button", { name: "Find in transcript" }))
  const field = screen.getByRole("textbox", { name: "Find in transcript" })
  fireEvent.change(field, { target: { value: "Unique final answer" } })
  expect(within(field.closest("search") as HTMLElement).getByRole("status").textContent).toBe(
    "1 of 1",
  )
})

it("finds the shown prompt of a daemon turn, not its seat brief", async () => {
  const user = userEvent.setup({ delay: null })
  const turn = aTurn({
    prompt: {
      brief: null,
      id: anId(),
      content: text("Seat brief zebra\n\nFix the bug"),
      text: "Fix the bug",
      source: "daemon",
    },
  })
  renderConsole(aSnapshot([turn]))

  await user.click(screen.getByRole("button", { name: "Find in transcript" }))
  const field = screen.getByRole("textbox", { name: "Find in transcript" })
  const find = field.closest("search") as HTMLElement
  await user.type(field, "zebra")
  expect(within(find).getByRole("status").textContent).toBe("No matches in loaded messages")
  fireEvent.change(field, { target: { value: "fix the" } })
  expect(within(find).getByRole("status").textContent).toBe("1 of 1")
})

/**
 * A session view with the turn console, a draft, an open fold and a place
 * away from the bottom, and the check that a new pane keeps all three.
 */
async function keptView(mount: "console" | "session view") {
  const turn = aTurn()
  const snapshot = { ...aSnapshot([turn]), rev: 0 }
  if (mount === "console")
    renderScreen(<TrajectoryConsole host="local" sessionId={SESSION_ID} status="idle" />)
  else
    renderScreen(
      <SessionDetailView host="local" session={aSession({ id: SESSION_ID, status: "idle" })} />,
      { route: `/sessions?session=${SESSION_ID}` },
    )
  /** Open the stream of the pane on screen, with a box of its own. */
  const show = () => {
    const state = { height: () => 1000, top: 0 }
    sizeLog(transcript(), state)
    act(() => {
      latestSource().succeed()
      latestSource().emit("snapshot", snapshot)
    })
    return state
  }
  show()
  fireEvent.change(input(), { target: { value: "Half a thought", selectionStart: 14 } })
  fireEvent.click(activityLine(turn))
  const place = { height: () => 1000, top: 300 }
  sizeLog(transcript(), place)
  fireEvent.scroll(transcript())

  return async () => {
    const state = show()
    expect(input().value).toBe("Half a thought")
    expect(activityLine(turn).getAttribute("aria-expanded")).toBe("true")
    await waitFor(() => expect(state.top).toBe(300))
    expect(screen.queryByRole("button", { name: /Jump to latest/ })).not.toBeNull()
  }
}

it("keeps the draft, the scroll place and the open folds through expand and collapse", async () => {
  const user = userEvent.setup({ delay: null })
  const kept = await keptView("console")

  await user.click(screen.getByRole("button", { name: "Expand the console" }))
  await screen.findByRole("dialog", { name: "Session console" })
  await kept()

  await user.click(screen.getByRole("button", { name: "Collapse the console back into the panel" }))
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
  await kept()
})

it("keeps the draft, the scroll place and the open folds through a change of tab", async () => {
  const user = userEvent.setup({ delay: null })
  const kept = await keptView("session view")

  await user.click(screen.getByRole("tab", { name: "Agent activity" }))
  await user.click(screen.getByRole("tab", { name: "Console" }))
  await kept()
})

it("puts the place back once the open folds read their rows, not before", async () => {
  const turn = aTurn()
  const tool = aToolStep(turn.id)
  const older = aToolStep(turn.id, { title: "Read the older rows" })
  const page = () => Response.json({ steps: [tool], earlier_steps: 1 })
  const earlier = () => Response.json({ steps: [older], earlier_steps: 0 })
  let release: () => void = () => {}
  const late = new Promise<void>((resolve) => {
    release = resolve
  })
  reply(`/trajectory/turns/${turn.id}/steps`, page(), earlier(), page(), () => late.then(earlier))
  const view = renderConsole(aSnapshot([turn]))
  fireEvent.click(activityLine(turn))
  await within(article(turn)).findByText("Run the tests")
  fireEvent.click(within(article(turn)).getByRole("button", { name: "Show 1 earlier" }))
  await within(article(turn)).findByText("Read the older rows")
  // The open rows make the box tall enough for the place.
  const rows = () => within(transcript()).queryByText("Read the older rows") !== null
  const first = { height: () => (rows() ? 1000 : 300), top: 600 }
  sizeLog(transcript(), first)
  fireEvent.scroll(transcript())

  view.rerender(<div />)
  view.rerender(<TrajectoryConsole host="local" sessionId={SESSION_ID} status="idle" />)
  const again = { height: () => (rows() ? 1000 : 300), top: 0 }
  sizeLog(transcript(), again)
  act(() => {
    latestSource().succeed()
    latestSource().emit("snapshot", aSnapshot([turn]))
  })
  await within(article(turn)).findByText("Run the tests")
  expect(again.top).toBe(0)

  await act(async () => release())
  await within(article(turn)).findByText("Read the older rows")
  await waitFor(() => expect(again.top).toBe(600))
})

it("shows the warnings and the compaction of a closed turn from its notices, and reads no steps for them", async () => {
  const turn = aTurn()
  const warning = aNote(turn.id, "warning", "Rate limited · retrying")
  const compaction = aCompaction(turn.id)
  // A closed turn of a snapshot carries no steps (040, rule 13), only its notices.
  renderConsole(aSnapshot([{ ...turn, steps: [], notices: [warning, compaction] }]))

  const drawn = article(turn)
  within(drawn).getByText("Rate limited · retrying")
  within(drawn).getByText("Compacted the context")
  expect(activityLine(turn).getAttribute("aria-expanded")).toBe("false")
  expect(requests.filter((one) => one.path.endsWith(`/turns/${turn.id}/steps`))).toEqual([])

  fireEvent.click(screen.getByRole("button", { name: "Find in transcript" }))
  const field = screen.getByRole("textbox", { name: "Find in transcript" })
  const find = within(field.closest("search") as HTMLElement)
  fireEvent.change(field, { target: { value: "Rate limited" } })
  expect(find.getByRole("status").textContent).toBe("1 of 1")
})

it("counts the notices of a turn that its notices do not hold in one row, which opens the steps of the turn", async () => {
  const user = userEvent.setup({ delay: null })
  const turn = aTurn()
  const warning = aNote(turn.id, "warning", "Rate limited · retrying")
  const older = aNote(turn.id, "warning", "Pin fell back to sonnet")
  reply(
    `/trajectory/turns/${turn.id}/steps`,
    Response.json({ steps: [older, warning], earlier_steps: 0 }),
  )
  renderConsole(aSnapshot([{ ...turn, notices: [warning], notices_more: 2 }]))

  const drawn = article(turn)
  expect(requests.filter((one) => one.path.endsWith(`/turns/${turn.id}/steps`))).toEqual([])
  await user.click(within(drawn).getByRole("button", { name: "2 more notices" }))

  expect(activityLine(turn).getAttribute("aria-expanded")).toBe("true")
  await within(drawn).findByRole("list", { name: "Steps of the turn" })
  // The notice the turn's own list left out shows once its steps are read, once.
  await within(drawn).findByText("Pin fell back to sonnet")
  expect(within(drawn).getAllByText("Rate limited · retrying")).toHaveLength(1)
  expect(requests.filter((one) => one.path.endsWith(`/turns/${turn.id}/steps`))).toHaveLength(1)
})

it("loads back to the oldest turn it had loaded before it puts the reader's place back", async () => {
  const older = aTurn({ answer: text("older answer") })
  const newest = aTurn({ answer: text("newest answer") })
  const page = aSnapshot([older], { rev: 0, has_older: false })
  reply("/trajectory", Response.json(page), Response.json(page))
  const view = renderConsole(aSnapshot([newest], { has_older: true }))
  const first = {
    height: () => (screen.queryByText("older answer") ? 1400 : 1000),
    top: 300,
  }
  sizeLog(transcript(), first)
  first.top = 0
  fireEvent.scroll(transcript())
  await within(transcript()).findByText("older answer")
  first.top = 250
  fireEvent.scroll(transcript())
  // A change of tab unmounts the pane, and coming back mounts a new one.
  view.rerender(<div />)
  view.rerender(<TrajectoryConsole host="local" sessionId={SESSION_ID} status="idle" />)
  const again = {
    height: () => (screen.queryByText("older answer") ? 1400 : 1000),
    top: 0,
  }
  sizeLog(transcript(), again)
  act(() => {
    latestSource().succeed()
    latestSource().emit("snapshot", aSnapshot([newest], { has_older: true }))
  })

  await within(transcript()).findByText("older answer")
  const reads = requests.filter((one) => one.path === `/v1/sessions/${SESSION_ID}/trajectory`)
  expect(reads.map((one) => one.query.get("before"))).toEqual([newest.id, newest.id])
  await waitFor(() => expect(again.top).toBe(250))
})

it("shows no subtitle when the agent gives no title, so the console never repeats the panel title", () => {
  const snapshot = aSnapshot([aTurn()])
  snapshot.session = { ...snapshot.session, title: null }
  renderScreen(
    <TrajectoryConsole
      host="local"
      sessionId={SESSION_ID}
      status="idle"
      session={aSession({ id: SESSION_ID, status: "idle", seat: "reviewer" })}
    />,
  )
  const source = latestSource()
  act(() => {
    source.succeed()
    source.emit("snapshot", snapshot)
  })

  expect(screen.queryByLabelText("Session title")).toBeNull()
  expect(screen.queryByText("Reviewer session")).toBeNull()
})

it("puts the find icon in the header row and opens the find pane below it", () => {
  const snapshot = aSnapshot([aTurn()])
  snapshot.session = { ...snapshot.session, title: "Fix the login bug" }
  renderConsole(snapshot)

  const header = screen.getByLabelText("Session title").closest("div.border-b") as HTMLElement
  const trigger = within(header).getByRole("button", { name: "Find in transcript" })
  expect(trigger.textContent).toBe("")
  fireEvent.keyDown(transcript(), { key: "f", ctrlKey: true })
  const pane = screen.getByLabelText("Find loaded transcript")
  expect(header.contains(pane)).toBe(true)
  expect(pane.className).toContain("top-full")
  expect(header.className).toContain("relative")
})

it("marks only what a person or the AI allowed, or anything rejected, and says who in the detail", async () => {
  const user = userEvent.setup({ delay: null })
  const turn = aTurn()
  const answer = (option_id: string, label: string, decided_by: string) =>
    aPermissionStep(turn.id, { state: "answered", answer: { option_id, label, decided_by } })
  const permissions = [
    answer("allow", "Allow once", "auto"),
    answer("allow", "Allow once", "learned"),
    answer("allow", "Allow once", "ai"),
    answer("allow", "Allow once", "console"),
    answer("reject", "Reject", "auto"),
  ]
  const calls = permissions.map((one, at) =>
    aToolStep(turn.id, { title: `Call ${at}`, subject: null, tool_call_id: one.tool_call_id }),
  )
  reply(
    `/trajectory/turns/${turn.id}/steps`,
    Response.json({ steps: [...permissions, ...calls], earlier_steps: 0 }),
  )
  renderConsole(aSnapshot([turn]))

  await user.click(activityLine(turn))

  const rows = await within(article(turn)).findAllByRole("listitem")
  expect(rows.map((row) => row.textContent?.replace(/\s+/g, " ").trim())).toEqual([
    "Call 0 12s",
    "Call 1 12s",
    "Call 2 ✓ Allow once · AI 12s",
    "Call 3 ✓ Allow once · you 12s",
    "Call 4 ✗ Reject · auto 12s",
  ])
  const marks = article(turn).querySelectorAll("[data-permission-mark]")
  expect(marks[0]?.className).toContain("text-muted-foreground")
  expect(marks[2]?.className).toContain("text-status-danger-fg")

  await user.click(within(rows[0] as HTMLElement).getByRole("button"))
  const detail = article(turn).querySelector("[data-step-detail]") as HTMLElement
  expect(within(detail).getByText("Allow once · auto")).toBeTruthy()
})

it("lets only the transcript scroll while the Console tab shows, and the pane body scroll on the activity tab", async () => {
  const user = userEvent.setup()
  renderScreen(
    <SessionDetailView host="local" session={aSession({ id: SESSION_ID, status: "idle" })} />,
    { route: `/sessions?session=${SESSION_ID}` },
  )
  const view = document.querySelector("[data-session-detail]") as HTMLElement
  expect(view.className).toContain("overflow-hidden")

  await user.click(screen.getByRole("tab", { name: "Agent activity" }))
  expect(view.className).not.toContain("overflow-hidden")
})

it("opens the closed block and scrolls to the marked Find match", async () => {
  const turn = aTurn()
  const tool = aToolStep(turn.id, { title: "Needle operation" })
  turn.steps = [tool]
  renderConsole(aSnapshot([turn]))
  const log = transcript()
  const place = { top: 0, height: () => 2000 }
  sizeLog(log, place)
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (
    this: HTMLElement,
  ) {
    return {
      top: this.getAttribute("data-step-id") === tool.id ? 400 : 0,
      bottom: 450,
      height: 50,
      left: 0,
      right: 500,
      width: 500,
      x: 0,
      y: 0,
      toJSON() {},
    }
  })
  expect(log.querySelector(`[data-step-id="${tool.id}"]`)).toBeNull()
  fireEvent.click(screen.getByRole("button", { name: "Find in transcript" }))
  fireEvent.change(screen.getByRole("textbox", { name: "Find in transcript" }), {
    target: { value: "Needle" },
  })
  await waitFor(() =>
    expect(log.querySelector(`[data-step-id="${tool.id}"][data-find-match]`)).not.toBeNull(),
  )
  expect(place.top).toBeGreaterThan(0)
})

it("opens the group that the run draws when a running call splits it", async () => {
  const turn = aTurn()
  const running = aToolStep(turn.id, { kind: "read", status: "running", title: "Read A" })
  const first = aToolStep(turn.id, { kind: "read", title: "Read B" })
  const match = aToolStep(turn.id, { kind: "read", title: "Needle C" })
  turn.steps = [running, first, match]
  renderConsole(aSnapshot([turn]))
  const log = transcript()
  expect(log.querySelector(`[data-step-id="${match.id}"]`)).toBeNull()
  fireEvent.click(screen.getByRole("button", { name: "Find in transcript" }))
  fireEvent.change(screen.getByRole("textbox", { name: "Find in transcript" }), {
    target: { value: "Needle" },
  })
  await waitFor(() =>
    expect(log.querySelector(`[data-step-id="${match.id}"][data-find-match]`)).not.toBeNull(),
  )
})

/** A run segment that starts at `first`, ended unless `overrides` says otherwise. */
function aRun(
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

it("brings back each open run, group and step detail through expand and collapse", async () => {
  const turn = aTurn()
  const read = aToolStep(turn.id, { kind: "read", title: "Read a" })
  const search = aToolStep(turn.id, { kind: "search", title: "Search b" })
  const execute = aToolStep(turn.id, { title: "Run the suite" })
  turn.segments = [aRun(read)]
  reply(
    `/trajectory/turns/${turn.id}/steps`,
    Response.json({ steps: [read, search, execute], earlier_steps: 0 }),
  )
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

it("keeps a step detail the reader opened open when its step ends", () => {
  const turn = aTurn({ state: "running", ended_at: null })
  const tool = aToolStep(turn.id, { status: "running", ended_at: null })
  turn.steps = [tool]
  turn.segments = [aRun(tool, { steps: 1, completed: 0, running: 1, ended_at: null })]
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
