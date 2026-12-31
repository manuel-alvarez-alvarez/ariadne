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
import { aSession, aTokenUsage } from "@/test/fixtures"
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
    if (url.pathname === "/v1/hosts") return Response.json([])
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

/** The row that reads the steps of a turn with no segments: its first disclosure. */
function activityLine(turn: TurnDto) {
  const line = within(article(turn)).getAllByRole("button")[0]
  if (!line) throw new Error(`turn ${turn.id} has no activity line`)
  return line
}

/** Read the steps of a turn with no segments: the runs they split into open with the turn. */
async function openTurn(turn: TurnDto) {
  fireEvent.click(within(article(turn)).getByRole("button", { name: /^\d+ steps?$/ }))
  await waitFor(() => expect(article(turn).querySelector("[data-run-handle]")).not.toBeNull())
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

/**
 * The reader scrolls `log` to `top` with the wheel: only the reader's input
 * leaves the follow (desktop-app, "Scroll up that stops the follow"), and a wheel turn makes a move
 * in its own direction the reader's ("Direction of a wheel turn or a scroll key"). jsdom moves no
 * box and pins no end, so the reader first turns up to leave the follow, as from the end,
 * then turns in the direction of the move, and the test sets the offset.
 */
function readerScroll(log: HTMLElement, top: number) {
  const from = log.scrollTop
  log.scrollTop = top
  fireEvent.wheel(log, { deltaY: -1 })
  fireEvent.wheel(log, { deltaY: top < from ? -1 : 1 })
  fireEvent.scroll(log)
}

/**
 * A turn of a subagent's lane as the route answers `?subagent=<id>` (trajectory):
 * the header of the main turn around one message of the lane, `said`.
 */
function aLaneTurn(subagentId: string, said: string): TurnDto {
  const turn = aTurn()
  const message = aMessageStep(turn.id, {
    lane: subagentId,
    streaming: false,
    content: text(said),
  })
  return {
    ...turn,
    steps: [message],
    shown: [message],
    segments: [{ type: "message", id: message.id }],
  }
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

it("shows one plan line above the input while a plan has an open entry, and a finished plan in its turn", async () => {
  const user = userEvent.setup({ delay: null })
  const turn = aTurn()
  const plan = aPlan(turn.id, ["completed", "in_progress", "pending"])
  const { source } = renderConsole(aSnapshot([turn], { plans: [plan] }))

  const above = () =>
    screen.queryAllByRole("region", { name: "Plan" }).filter((one) => !transcript().contains(one))
  const [section] = above()
  const line = within(section as HTMLElement).getByRole("button", { expanded: false })
  expect(line.textContent).toBe("Plan 1/3·Write the test")
  expect(within(article(turn)).queryByRole("region", { name: "Plan" })).toBeNull()
  // The plan line is under the transcript and above the input.
  expect(transcript().compareDocumentPosition(line) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
  expect(line.compareDocumentPosition(input()) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()

  await user.click(line)
  const entries = within(section as HTMLElement).getByRole("list", { name: "Plan entries" })
  expect(
    within(entries)
      .getAllByRole("listitem")
      .map((one) => one.textContent),
  ).toEqual(["☑Read the code", "◐Write the test", "☐Make it pass"])
  // The open checklist takes no more than half of the free height, and has no
  // scroll box of its own: a browser test moves its window.
  expect(section?.className).toContain("max-h-[50%]")
  expect(section?.className).toContain("overflow-hidden")
  expect(entries.parentElement?.className).toContain("overflow-hidden")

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
  expect(above()).toHaveLength(0)
  const finished = within(article(turn)).getByRole("region", { name: "Plan" })
  expect(within(finished).getByRole("button").textContent).toBe("Plan 3/3·done")
})

it("shows a markdown plan above the input as its text, replaces it by a later version, and drops it when removed", async () => {
  const user = userEvent.setup({ delay: null })
  const turn = aTurn()
  const plan = aPlan(turn.id, [], {
    variant: "markdown",
    markdown: "# Ship the parser\n\nRead the code first.",
    path: "/w/P.md",
  })
  const { source } = renderConsole(aSnapshot([turn], { plans: [plan] }))

  const above = () =>
    screen.queryAllByRole("region", { name: "Plan" }).filter((one) => !transcript().contains(one))
  const [section] = above()
  const line = within(section as HTMLElement).getByRole("button", { expanded: false })
  expect(line.textContent).toBe("Plan·Ship the parser")
  expect(screen.queryByText("Read the code first.")).toBeNull()

  await user.click(line)
  const text = within(section as HTMLElement).getByText("Read the code first.", { exact: false })
  expect(text).toBeTruthy()
  expect(within(section as HTMLElement).queryByRole("list", { name: "Plan entries" })).toBeNull()
  // The text has no scroll box of its own, is set in the prose font, and is no wider than 100 characters.
  const body = (section as HTMLElement).querySelector("div.font-sans") as HTMLElement
  expect(body.className).toContain("overflow-hidden")
  expect(body.className).not.toContain("overflow-y-auto")
  expect(body.querySelector(".max-w-\\[100ch\\]")).not.toBeNull()
  expect(section?.className).toContain("max-h-[50%]")

  act(() =>
    source.emit(
      "update",
      anUpdate(2, [
        {
          op: "plan_upsert",
          plan: aPlan(turn.id, [], {
            variant: "markdown",
            plan_id: plan.plan_id,
            markdown: "# Ship the lexer\n\nWrite the tests first.",
            path: "/w/P.md",
          }),
        },
      ]),
    ),
  )
  const [later] = above()
  expect(within(later as HTMLElement).getByRole("button").textContent).toBe("Plan·Ship the lexer")
  expect(screen.queryByText("Read the code first.")).toBeNull()
  expect(
    within(later as HTMLElement).getByText("Write the tests first.", { exact: false }),
  ).toBeTruthy()

  act(() =>
    source.emit(
      "update",
      anUpdate(3, [
        {
          op: "plan_upsert",
          plan: aPlan(turn.id, [], {
            variant: "markdown",
            plan_id: plan.plan_id,
            markdown: "# Ship the lexer",
            path: "/w/P.md",
            removed: true,
          }),
        },
      ]),
    ),
  )
  expect(above()).toHaveLength(0)
})

it("shows the state and the clock in row 1, and the seat, the host, the model, the mode, the context, the tokens and the cost in row 2", () => {
  const turn = aTurn({ state: "running", ended_at: null, answer: [] })
  const snapshot = aSnapshot([
    {
      ...turn,
      steps: [
        aToolStep(turn.id, { status: "running", title: "Run the tests", subject: "npm test" }),
      ],
    },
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
    cost: { amount: 7, currency: "USD" },
    usage: aTokenUsage({
      input_tokens: 1200,
      output_tokens: 340,
      cached_input_tokens: 600,
      cost_usd: 0.42,
    }),
  }
  renderConsole(snapshot, "running")

  const row = screen.getByRole("region", { name: "Session status" })
  const state = row.querySelector("[data-row=state]") as HTMLElement
  expect(state.textContent).toMatch(
    /^running 1 tool · Run the tests\d+s$|^running 1 tool · Run the tests.*\d+m \d+s$/,
  )
  // While row 2 shows, row 1 shows no model, context or cost: its one fact is `? keys`.
  expect(
    within(within(row).getByRole("list", { name: "Session facts" }))
      .getAllByRole("listitem")
      .map((fact) => fact.getAttribute("aria-label")),
  ).toEqual(["Keys"])

  const details = screen.getByRole("region", { name: "Session details" })
  const names = (list: string) =>
    within(within(details).getByRole("list", { name: list }))
      .getAllByRole("listitem")
      .map((fact) => fact.getAttribute("aria-label"))
  expect(names("Session")).toEqual([
    "Seat: reviewer · review",
    "Host: build-1",
    "Model: Opus 5.5",
    "Mode: Code",
  ])
  expect(names("Usage")).toEqual([
    "Context bar: 25%",
    "Context used: 25%",
    "Context: 50k of 200k tokens",
    "Session tokens: ↑1.2k 50.0% ↓340",
    "Cost: $0.42",
  ])
  const host = within(details).getByRole("listitem", { name: "Host: build-1" })
  const icon = within(host).getByRole("img", { name: "build-1" })
  expect(icon.textContent).toBe("")
  expect(icon.getAttribute("title")).toBe("build-1")
  // The separators keep their spaces: they are no-break spaces.
  expect(within(details).getByRole("list", { name: "Session" }).textContent).toBe(
    "reviewer · review\u00a0·\u00a0\u00a0·\u00a0Opus 5.5\u00a0·\u00a0Code",
  )
  expect(within(details).getByRole("list", { name: "Usage" }).textContent).toBe(
    "▰▰▱▱▱▱▱▱25%50k/200k↑1.2k 50.0% ↓340$0.42",
  )
  // Row 2 is under row 1, and its right side touches the right edge.
  expect(row.compareDocumentPosition(details) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
  expect(within(details).getByRole("list", { name: "Usage" }).className).toContain("ml-auto")
  // jsdom lays nothing out: the classes keep each row to one line of whole facts.
  const line = details.querySelector("[data-row=details]") as HTMLElement
  for (const name of ["whitespace-nowrap", "overflow-hidden", "h-4"])
    expect(line.className).toContain(name)
})

it("marks an estimated cost of the session as an estimate, and shows no figure for an empty one", () => {
  const facts = (cost_usd: number | null, cost_estimated: boolean) => {
    const snapshot = aSnapshot([aTurn()])
    snapshot.session = {
      ...snapshot.session,
      cost: { amount: 7, currency: "USD" },
      usage: aTokenUsage({ cost_usd, cost_estimated }),
    }
    renderConsole(snapshot)
    const shown = within(screen.getByRole("region", { name: "Session details" }))
      .queryAllByRole("listitem")
      .map((fact) => fact.getAttribute("aria-label"))
    cleanup()
    return shown.filter((name) => name?.startsWith("Cost"))
  }
  expect(facts(1.42, true)).toEqual(["Cost: ~$1.42, estimated"])
  expect(facts(null, false)).toEqual([])
})

it("counts the subagents that run now in row 1", () => {
  const turn = aTurn({ state: "running", ended_at: null, answer: [] })
  const one = aSubagentStep(turn.id)
  const two = aSubagentStep(turn.id, { id: anId(), subagent_id: anId(), title: "Check the build" })
  const done = aSubagentStep(turn.id, {
    id: anId(),
    subagent_id: anId(),
    title: "Old survey",
    state: "completed",
  })
  renderConsole(
    aSnapshot([{ ...turn, steps: [one, two, done] }], { subagents: [one, two, done] }),
    "running",
  )

  const row = screen.getByRole("region", { name: "Session status" })
  expect(within(row).getByLabelText("Subagents running: 2").textContent).toBe("2 agents running")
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

/** Lay the rows out: row `data-row` is `room` px wide, and each fact as wide as `widthOf` says. */
function layOut(row: "line" | "details", room: number, widthOf: (text: string) => number) {
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockImplementation(function (
    this: HTMLElement,
  ) {
    return this.getAttribute("data-row") === row ? room : 0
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
    usage: aTokenUsage({ cost_usd: 1 }),
  }
  return snapshot
}

const shownDetails = () =>
  within(screen.getByRole("region", { name: "Session details" }))
    .queryAllByRole("listitem")
    .map((fact) => fact.getAttribute("aria-label")?.split(":")[0])

it("drops whole facts of a narrow row 2 in rank order, and the context share last", () => {
  // Eight facts of 100 px: the seat, the host, the model, the bar, the share,
  // the size, the tokens and the cost. The right side has gaps of 8 px, and
  // the two sides keep 16 px apart.
  const need = 8 * 100 + 7 * 8 + 16
  const drop = 108
  const order = [
    [
      need,
      ["Seat", "Host", "Model", "Context bar", "Context used", "Context", "Session tokens", "Cost"],
    ],
    [need - 1, ["Seat", "Host", "Model", "Context bar", "Context used", "Context", "Cost"]],
    [need - drop - 1, ["Seat", "Host", "Model", "Context bar", "Context used", "Cost"]],
    [need - 2 * drop - 1, ["Seat", "Host", "Model", "Context used", "Cost"]],
    [need - 3 * drop - 1, ["Host", "Model", "Context used", "Cost"]],
    [need - 4 * drop - 1, ["Model", "Context used", "Cost"]],
    [need - 5 * drop - 1, ["Model", "Context used"]],
    [need - 6 * drop - 1, ["Context used"]],
  ] as const
  for (const [room, left] of order) {
    layOut("details", room, () => 100)
    renderConsole(allFacts())
    expect(shownDetails()).toEqual(left)
    cleanup()
    vi.restoreAllMocks()
  }
})

it("says the context share as ctx once its bar has dropped", () => {
  layOut("details", 400, () => 100)
  renderConsole(allFacts())
  expect(screen.getByLabelText("Context used: 10%").textContent).toBe("ctx 10%")
})

it("shows row 2 whatever the height of the transcript, keeps its facts out of row 1, and drops the count of the subagents of a narrow row 1 whole", () => {
  // A transcript of 100 CSS pixels, under 6 lines, that each observer measures at once.
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(100)
  vi.stubGlobal(
    "ResizeObserver",
    class {
      callback: ResizeObserverCallback
      constructor(callback: ResizeObserverCallback) {
        this.callback = callback
      }
      observe() {
        this.callback([], this as unknown as ResizeObserver)
      }
      unobserve() {}
      disconnect() {}
    },
  )
  const turn = aTurn()
  const child = aSubagentStep(turn.id)
  const snapshot = allFacts()
  snapshot.subagents = [child]
  const facts = () =>
    within(screen.getByRole("region", { name: "Session status" }))
      .queryAllByRole("listitem")
      .map((fact) => fact.getAttribute("aria-label")?.split(":")[0])
  // The count is 100 px wide, after a gap of 12 px from the state, whose icon and word are 0 px
  // wide here, with the gap of 6 px between them.
  const need = 100 + 12 + 6
  for (const [room, left] of [
    [need, ["Subagents running"]],
    [need - 1, []],
  ] as const) {
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockImplementation(function (
      this: HTMLElement,
    ) {
      return this.getAttribute("data-row") === "line" ? room : 0
    })
    vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockImplementation(function (
      this: HTMLElement,
    ) {
      return this.parentElement?.getAttribute("aria-hidden") === "true" ? 100 : 0
    })
    renderConsole(snapshot)
    expect(screen.getByRole("region", { name: "Session details" })).toBeTruthy()
    expect(facts()).toEqual(left)
    cleanup()
  }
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
  const tool = aToolStep(turn.id, {
    status: "running",
    title: "Run the tests",
    subject: "npm test",
  })
  const snapshot = aSnapshot([{ ...turn, steps: [tool] }])
  snapshot.session.status = "running"
  renderConsole(snapshot, "running")
  const row = screen.getByRole("region", { name: "Session status" })
  expect(row.querySelector("[data-row=state]")?.textContent).toMatch(
    /^running 1 tool · Run the tests\d/,
  )
})

it("says how many tools run and the title of the newest, and how many calls of the turn failed", () => {
  const turn = aTurn({ state: "running", ended_at: null, answer: [] })
  const steps = [
    aToolStep(turn.id, { status: "running", title: "Older run", ended_at: null }),
    aToolStep(turn.id, { status: "failed", title: "Broken call" }),
    aToolStep(turn.id, { status: "failed", title: "Broken again" }),
    aToolStep(turn.id, { status: "completed", title: "Done call" }),
    aToolStep(turn.id, { status: "running", title: "Newest run", ended_at: null }),
  ]
  const snapshot = aSnapshot([{ ...turn, steps }])
  snapshot.session.status = "running"
  renderConsole(snapshot, "running")
  const row = screen.getByRole("region", { name: "Session status" })
  expect(row.querySelector("[data-row=state]")?.textContent).toMatch(
    /^running 2 tools · Newest run\d/,
  )
  expect(within(row).getByRole("listitem", { name: "Failed calls: 2" }).textContent).toBe(
    "2 failed",
  )
})

it("counts the calls of the whole turn in the status row, also those before the window of its steps", () => {
  const turn = aTurn({ state: "running", ended_at: null, answer: [] })
  const newest = aToolStep(turn.id, { status: "running", title: "Newest run", ended_at: null })
  turn.steps = [newest]
  turn.segments = [aRun(newest, { steps: 9, completed: 4, failed: 2, running: 3, ended_at: null })]
  const snapshot = aSnapshot([turn])
  snapshot.session.status = "running"
  renderConsole(snapshot, "running")
  const row = screen.getByRole("region", { name: "Session status" })
  expect(row.querySelector("[data-row=state]")?.textContent).toMatch(
    /^running 3 tools · Newest run\d/,
  )
  expect(within(row).getByRole("listitem", { name: "Failed calls: 2" })).toBeTruthy()
})

it("uses the turn title for a running call before the steps window", () => {
  const turn = aTurn({
    state: "running",
    ended_at: null,
    answer: [],
    newest_running_tool_title: "Old long call",
  })
  const inside = aToolStep(turn.id, { status: "completed", title: "Window call" })
  turn.steps = [inside]
  const run = aRun(inside, { steps: 60, completed: 59, running: 1, ended_at: null })
  turn.segments = [run]
  updateViewState(consoleViewKey("local", "http://127.0.0.1:7676", SESSION_ID), {
    runReads: { [run.id]: [aToolStep(turn.id, { status: "running", title: "Stale title" })] },
  })
  const snapshot = aSnapshot([turn])
  snapshot.session.status = "running"
  renderConsole(snapshot, "running")
  const row = screen.getByRole("region", { name: "Session status" })
  expect(row.querySelector("[data-row=state]")?.textContent).toMatch(
    /^running 1 tool · Old long call\d/,
  )
})

it("links main, each running subagent and each subagent of the newest turn under the transcript, and opens one as a tab", async () => {
  const user = userEvent.setup({ delay: null })
  const older = aTurn()
  const newest = aTurn({ state: "running", ended_at: null, answer: [] })
  const stillRunning = aSubagentStep(older.id, { title: "Watch the build", state: "running" })
  const finishedOld = aSubagentStep(older.id, { title: "Old survey", state: "completed" })
  const ofNewest = aSubagentStep(newest.id, { title: "Explore the tests", state: "failed" })
  renderConsole(
    aSnapshot(
      [
        { ...older, steps: [stillRunning, finishedOld] },
        { ...newest, steps: [ofNewest] },
      ],
      { subagents: [stillRunning, finishedOld, ofNewest] },
    ),
    "running",
  )

  const strip = screen.getByRole("navigation", { name: "Subagents" })
  expect(
    within(strip)
      .getAllByRole("button")
      .map((link) => link.getAttribute("aria-label") ?? link.textContent),
  ).toEqual(["[main]", "Open subagent Watch the build", "Open subagent Explore the tests"])
  within(strip).getByRole("img", { name: "running" })
  within(strip).getByRole("img", { name: "failed" })
  // The strip is under the transcript and above the input, and no dock is left.
  expect(
    transcript().compareDocumentPosition(strip) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
  expect(strip.compareDocumentPosition(input()) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
  expect(screen.queryByRole("region", { name: "Console dock" })).toBeNull()
  expect(within(strip).getByRole("button", { name: "[main]" }).getAttribute("aria-current")).toBe(
    "true",
  )

  await user.click(within(strip).getByRole("button", { name: "Open subagent Explore the tests" }))
  expect(screen.queryByRole("dialog")).toBeNull()
  expect(screen.queryByRole("complementary", { name: "Full view" })).toBeNull()
  expect(screen.getByRole("log", { name: "Subagent transcript" })).toBeTruthy()
  const link = within(strip).getByRole("button", { name: "Open subagent Explore the tests" })
  expect(link.getAttribute("aria-current")).toBe("true")
  expect(link.textContent).toBe("[Explore the tests]")
  expect(within(strip).getByRole("button", { name: "main" })).toBe(strip.firstElementChild)
  expect(screen.queryByRole("log", { name: "Console transcript" })).toBeNull()
  // Escape in a subagent tab shows main, and cancels nothing.
  fireEvent.keyDown(input(), { key: "Escape" })
  expect(screen.getByRole("log", { name: "Console transcript" })).toBeTruthy()
  expect(requests.filter((request) => request.path.endsWith("/cancel"))).toHaveLength(0)
  await user.click(within(strip).getByRole("button", { name: "Open subagent Explore the tests" }))
  await user.click(within(strip).getByRole("button", { name: "main" }))
  expect(screen.getByRole("log", { name: "Console transcript" })).toBeTruthy()
})

it("opens a subagent row in the transcript and keeps its content during a live read", async () => {
  const user = userEvent.setup({ delay: null })
  const turn = aTurn({ state: "running", ended_at: null, answer: [] })
  const child = aSubagentStep(turn.id)
  const laneTurn = aLaneTurn(child.subagent_id, "Child prompt")
  reply("/trajectory", Response.json(aSnapshot([laneTurn])))
  const { source } = renderConsole(
    aSnapshot([{ ...turn, steps: [child] }], { subagents: [child] }),
    "running",
  )
  const composer = input()
  const status = screen.getByRole("region", { name: "Session status" })
  // The running subagent is in the fold of its closed run.
  await user.click(runHead())
  await user.click(
    await within(article(turn)).findByRole("button", { name: "Open subagent Explore the tests" }),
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

it("reads a subagent tab again after a new snapshot, not the read from before its first step", async () => {
  const user = userEvent.setup({ delay: null })
  const turn = aTurn({ state: "running", ended_at: null, answer: [] })
  const started = aSubagentStep(turn.id, {
    activity: { ...aSubagentStep(turn.id).activity, steps: 0, tool_calls: 0 },
  })
  const laneTurn = aLaneTurn(started.subagent_id, "The flaky test is in the scheduler")
  const message = laneTurn.steps[0] as StepDto
  // The tab opens before the lane has a step: the route holds no turn of it.
  reply(
    "/trajectory",
    Response.json(aSnapshot([])),
    Response.json(aSnapshot([laneTurn])),
    Response.json(aSnapshot([laneTurn])),
  )
  // As in the app (`createQueryClient`): a read does not go stale by itself,
  // and one that nothing observes is kept for five minutes.
  const { queryClient } = renderScreen(
    <TrajectoryConsole host="local" sessionId={SESSION_ID} status="running" />,
    {
      seed: (client) =>
        client.setDefaultOptions({
          queries: { retry: false, staleTime: Number.POSITIVE_INFINITY, gcTime: 5 * 60_000 },
        }),
    },
  )
  const source = latestSource()
  act(() => {
    source.succeed()
    source.emit("snapshot", aSnapshot([{ ...turn, steps: [started] }], { subagents: [started] }))
  })
  await user.click(runHead())
  await user.click(
    await within(article(turn)).findByRole("button", { name: "Open subagent Explore the tests" }),
  )
  const lane = screen.getByRole("log", { name: "Subagent transcript" })
  await within(lane).findByLabelText("Subagent turns")
  act(() => source.emit("update", anUpdate(2, [{ op: "item_upsert", step: message }])))
  await within(lane).findByText("The flaky test is in the scheduler")
  // The stream opens again on a snapshot, which holds the subagent as it
  // ended and no live step of its lane.
  const ended = { ...started, state: "completed", ended_at: "2026-11-14T10:01:00Z" }
  act(() =>
    source.emit(
      "snapshot",
      aSnapshot([{ ...turn, steps: [ended] }], { rev: 3, subagents: [ended] }),
    ),
  )
  await waitFor(() => expect(queryClient.isFetching()).toBe(0))
  expect(within(lane).getByText("The flaky test is in the scheduler")).toBeTruthy()
})

it("keeps a separate scroll place for main and each subagent lane", async () => {
  const user = userEvent.setup({ delay: null })
  const turn = aTurn()
  const first = aSubagentStep(turn.id)
  const second = aSubagentStep(turn.id, {
    id: anId(),
    subagent_id: anId(),
    title: "Check the build",
  })
  reply(
    "/trajectory",
    Response.json(aSnapshot([aLaneTurn(first.subagent_id, "Fixed it")])),
    Response.json(aSnapshot([aLaneTurn(second.subagent_id, "Fixed it")])),
  )
  const { source } = renderConsole(aSnapshot([turn], { subagents: [first, second] }))
  const main = transcript()
  // Hidden browser boxes have no scroll range. Model that range without claiming layout proof.
  sizeLog(main, { height: () => (main.closest("[hidden]") ? 0 : 1000), top: 0 })
  readerScroll(main, 200)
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
  readerScroll(firstLog, 180)
  act(() => source.emit("update", anUpdate(2, [{ op: "item_upsert", step: aToolStep(turn.id) }])))
  await back()
  expect(transcript().scrollTop).toBe(200)
  await openSecond()
  const secondLog = screen.getByRole("log", { name: "Subagent transcript" })
  await within(secondLog).findByText("Fixed it")
  sizeLog(secondLog, { height: () => (secondLog.hidden ? 0 : 1000), top: 0 })
  readerScroll(secondLog, 320)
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

it("links main and the newest subagent where none qualifies, and shows no strip in a session with no subagent", async () => {
  const older = aTurn()
  const newest = aTurn()
  const first = aSubagentStep(older.id, { title: "First survey", state: "completed" })
  const old = aSubagentStep(older.id, {
    id: anId(),
    subagent_id: anId(),
    title: "Old survey",
    state: "completed",
  })
  renderConsole(aSnapshot([{ ...older, steps: [first, old] }, newest], { subagents: [first, old] }))

  const strip = screen.getByRole("navigation", { name: "Subagents" })
  expect(
    within(strip)
      .getAllByRole("button")
      .map((link) => link.getAttribute("aria-label") ?? link.textContent),
  ).toEqual(["[main]", "Open subagent Old survey"])
  cleanup()

  renderConsole(aSnapshot([aTurn()]))
  expect(screen.queryByRole("navigation", { name: "Subagents" })).toBeNull()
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

  await user.click(within(drawn).getByRole("button", { name: /^\d+ steps?$/ }))

  const rows = await within(drawn).findByRole("list", { name: "Steps of the run" })
  await waitFor(() => within(rows).getByText("Session started"))
  expect(within(drawn).getAllByText("Rate limited · retrying")).toHaveLength(1)
  expect(within(drawn).getAllByText("Compacted the context")).toHaveLength(1)
})

it("marks an answered permission on the row of its call, with who decided", async () => {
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

  await openTurn(turn)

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
  readerScroll(transcript(), 300)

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

it("reads back the earlier rows of an open fold in a new pane, and puts the place back", async () => {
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
  await openTurn(turn)
  await within(article(turn)).findByText("Run the tests")
  fireEvent.click(within(article(turn)).getByRole("button", { name: "Show 1 earlier" }))
  await within(article(turn)).findByText("Read the older rows")
  // The open rows make the box tall enough for the place.
  const rows = () => within(transcript()).queryByText("Read the older rows") !== null
  sizeLog(transcript(), { height: () => (rows() ? 1000 : 300), top: 0 })
  readerScroll(transcript(), 600)

  view.rerender(<div />)
  view.rerender(<TrajectoryConsole host="local" sessionId={SESSION_ID} status="idle" />)
  const again = { height: () => (rows() ? 1000 : 300), top: 0 }
  sizeLog(transcript(), again)
  act(() => {
    latestSource().succeed()
    latestSource().emit("snapshot", aSnapshot([turn]))
  })
  await within(article(turn)).findByText("Run the tests")

  await act(async () => release())
  await within(article(turn)).findByText("Read the older rows")
  await waitFor(() => expect(again.top).toBe(600))
})

it("shows the warnings and the compaction of a closed turn from its notices, and reads no steps for them", async () => {
  const turn = aTurn()
  const warning = aNote(turn.id, "warning", "Rate limited · retrying")
  const compaction = aCompaction(turn.id)
  // A closed turn of a snapshot carries no steps (trajectory, "Content of a closed turn"), only its
  // notices.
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

it("opens the summary of a finished compaction from its line, and keeps a line with no summary plain", async () => {
  const turn = aTurn()
  const compaction = aCompaction(turn.id)
  renderConsole(aSnapshot([{ ...turn, steps: [], notices: [compaction] }]))

  const drawn = article(turn)
  const line = within(drawn).getByRole("button", { name: "Compacted the context" })
  expect(line.getAttribute("aria-expanded")).toBe("false")
  expect(line.querySelectorAll(".lucide-chevron-right")).toHaveLength(1)
  fireEvent.click(line)
  expect(line.getAttribute("aria-expanded")).toBe("true")
  expect(line.querySelectorAll(".lucide-chevron-down")).toHaveLength(1)
  within(drawn).getByText("The summary")
})

it("keeps the line of a compaction with no summary plain, with no button", async () => {
  const turn = aTurn()
  renderConsole(
    aSnapshot([{ ...turn, steps: [], notices: [{ ...aCompaction(turn.id), summary: [] }] }]),
  )

  const drawn = article(turn)
  within(drawn).getByText("Compacted the context")
  expect(within(drawn).queryByRole("button", { name: "Compacted the context" })).toBeNull()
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

  // The notice the turn's own list left out shows once its steps are read, once.
  await within(drawn).findByText("Pin fell back to sonnet")
  expect(within(drawn).getAllByText("Rate limited · retrying")).toHaveLength(1)
  expect(requests.filter((one) => one.path.endsWith(`/turns/${turn.id}/steps`))).toHaveLength(1)
})

it("loads back to the oldest turn it had loaded in a new pane, and puts the reader's place back", async () => {
  const older = aTurn({ answer: text("older answer") })
  const newest = aTurn({ answer: text("newest answer") })
  const page = aSnapshot([older], { rev: 0, has_older: false })
  reply("/trajectory", Response.json(page), Response.json(page))
  const view = renderConsole(aSnapshot([newest], { has_older: true }))
  sizeLog(transcript(), {
    height: () => (screen.queryByText("older answer") ? 1400 : 1000),
    top: 0,
  })
  // Within one view height of the top, a page of older turns loads.
  readerScroll(transcript(), 150)
  await within(transcript()).findByText("older answer")
  readerScroll(transcript(), 250)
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

  await openTurn(turn)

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
  const user = userEvent.setup({ delay: null })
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
  const head = transcript().querySelector<HTMLElement>("[data-run-handle]")
  if (!head) throw new Error("no run handle")
  return head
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

it("keeps a step detail the reader opened open, and in place, when its step ends", async () => {
  const turn = aTurn({ state: "running", ended_at: null })
  const tool = aToolStep(turn.id, { status: "running", ended_at: null })
  turn.steps = [tool]
  turn.segments = [aRun(tool, { steps: 1, completed: 0, running: 1, ended_at: null })]
  const { source } = renderConsole(aSnapshot([turn]), "running")
  fireEvent.click(runHead())
  fireEvent.click(await within(transcript()).findByRole("button", { name: /running execute/ }))
  expect(transcript().querySelector(`[data-step-detail="${tool.id}"]`)).not.toBeNull()
  const place = () =>
    [...transcript().querySelectorAll("[data-step-id]")].map((row) =>
      row.getAttribute("data-step-id"),
    )
  const before = place()

  act(() =>
    source.emit(
      "update",
      anUpdate(2, [{ op: "item_upsert", step: { ...tool, status: "completed" } }]),
    ),
  )

  expect(runHead().getAttribute("aria-expanded")).toBe("true")
  const row = within(transcript()).getByRole("button", { name: /completed execute/ })
  expect(row.getAttribute("aria-expanded")).toBe("true")
  expect(transcript().querySelector(`[data-step-detail="${tool.id}"]`)).not.toBeNull()
  expect(place()).toEqual(before)
})
