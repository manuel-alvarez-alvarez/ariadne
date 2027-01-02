// @vitest-environment jsdom
import { render, screen } from "@testing-library/react"
import { expect, it } from "vitest"
import { aMessageStep, anErrorStep, aQuestionStep, aTurn, text } from "@/test/trajectory"
import { TurnView } from "./turn-view"

it("shows whole messages and answered questions between tool runs", () => {
  const turn = aTurn()
  const message = aMessageStep(turn.id, { content: text("## Whole message\n\nLast paragraph") })
  const question = aQuestionStep(turn.id, {
    state: "answered",
    answer: "Use blue",
    question: "Which colour?",
  })
  turn.shown = [message, question]
  turn.segments = [
    { type: "message", id: message.id },
    { type: "question", id: question.id },
  ]
  render(
    <TurnView
      host="local"
      sessionId="session"
      turn={turn}
      load={{ state: "idle" }}
      open={false}
      now={turn.ended_at ?? turn.started_at}
      plans={[]}
      folds={{}}
      onToggle={() => {}}
      onEarlier={() => {}}
    />,
  )
  expect(screen.getByRole("article").querySelector("time")?.getAttribute("datetime")).toBe(
    turn.started_at,
  )
  screen.getByText("· 1m 04s")
  expect(screen.getByRole("heading", { name: "Whole message" })).toBeTruthy()
  expect(screen.getByText("Last paragraph")).toBeTruthy()
  // The answered question is one folded row of its answer, and opens to the whole question.
  const row = screen.getByRole("button", { expanded: false })
  expect(row.textContent).toContain("Use blue")
  fireEvent.click(row)
  expect(screen.getByText("Which colour?")).toBeTruthy()
  expect(screen.getAllByRole("region", { name: "User message" })[1]?.textContent).toBe("Use blue")
})

it("shows the seat brief as one folded row above the whole prompt, and keeps the untrusted highlights", () => {
  const turn = aTurn({
    prompt: {
      id: "prompt",
      source: "daemon",
      brief: "## Seat facts\n\n<<<untrusted>>>brief data<<<end untrusted>>>",
      text: "# Request\n\na\nb\nc\nd\n<<<untrusted>>>prompt data<<<end untrusted>>>",
      content: [],
    },
  })
  const message = aMessageStep(turn.id, {
    content: text("<<<untrusted>>>agent data<<<end untrusted>>>"),
  })
  turn.segments = [{ type: "message", id: message.id }]
  turn.shown = [message]
  const { container, update } = renderTurn(turn)
  expect(
    [...container.querySelectorAll("[data-actor]")].map((element) =>
      element.getAttribute("data-actor"),
    ),
  ).toEqual(["Developer", "Assistant"])
  const brief = screen.getByRole("button", { name: "System instructions · 3 lines" })
  expect(brief.getAttribute("aria-expanded")).toBe("false")
  expect(container.querySelectorAll("mark")).toHaveLength(2)
  screen.getByRole("heading", { name: "Request" })
  // A prompt of 12 lines or fewer shows whole, with no fold.
  expect(screen.queryByRole("button", { name: /more lines/ })).toBeNull()
  update({ folds: { [`brief:${turn.id}`]: true } })
  screen.getByRole("heading", { name: "Seat facts" })
  expect(container.querySelectorAll("mark")).toHaveLength(3)
})

import { act, fireEvent, waitFor } from "@testing-library/react"
import { beforeEach, vi } from "vitest"
import type { StepDto, TurnDto } from "@/api"
import { daemonFetch } from "@/test/harness"
import { anId, aToolStep } from "@/test/trajectory"

beforeEach(() => {
  daemonFetch.mockReset()
})
function renderTurn(turn: TurnDto, overrides: Partial<React.ComponentProps<typeof TurnView>> = {}) {
  const props = {
    host: "local",
    sessionId: "session",
    turn,
    load: { state: "idle" },
    open: false,
    now: turn.ended_at ?? turn.started_at,
    plans: [],
    folds: {},
    onToggle: vi.fn(),
    onEarlier: vi.fn(),
    ...overrides,
  } as React.ComponentProps<typeof TurnView>
  const view = render(<TurnView {...props} />)
  return {
    ...view,
    props,
    update: (next: Partial<typeof props>) => view.rerender(<TurnView {...props} {...next} />),
  }
}
function run(
  id: string,
  before: string | null = null,
): Extract<TurnDto["segments"][number], { type: "run" }> {
  return {
    type: "run",
    id,
    before,
    steps: 3,
    completed: 2,
    failed: 1,
    cancelled: 0,
    interrupted: 0,
    running: 0,
    messages: 0,
    questions: 0,
    started_at: "2026-11-14T10:00:00Z",
    ended_at: "2026-11-14T10:00:17Z",
  }
}

it("pages one open run by its cursor and keeps messages between run handles", async () => {
  const turn = aTurn()
  const first = aToolStep(turn.id, { kind: "read", title: "Read a" })
  const second = aToolStep(turn.id, { kind: "search", title: "Search b" })
  const message = aMessageStep(turn.id, { content: text("Between tools") })
  const last = aToolStep(turn.id, { title: "Later tool" })
  turn.segments = [
    run(first.id, message.id),
    { type: "message", id: message.id },
    { ...run(last.id), completed: 3, failed: 0 },
  ]
  turn.shown = [message]
  const cursors: (string | null)[] = []
  daemonFetch.mockImplementation(async (input) => {
    const url = new URL(input instanceof Request ? input.url : String(input))
    cursors.push(url.searchParams.get("before"))
    return Response.json(
      cursors.length === 1
        ? { steps: [second], earlier_steps: 1 }
        : { steps: [first], earlier_steps: 0 },
    )
  })
  const { container, update } = renderTurn(turn)
  const handles = screen.getAllByRole("button", { expanded: false })
  expect(handles[0]?.textContent).toBe("3 tools· 1 failed17s")
  expect(handles[0]?.textContent).not.toContain("0 cancelled")
  expect(
    [...container.querySelectorAll("[data-run-id], [data-step-id]")].map(
      (element) => element.getAttribute("data-run-id") ?? element.getAttribute("data-step-id"),
    ),
  ).toEqual([first.id, message.id, last.id])
  update({ folds: { [first.id]: true } })
  await waitFor(() => expect(cursors).toEqual([message.id, second.id]))
  const group = await screen.findByRole("button", { name: /read and search/ })
  expect(group.querySelector("svg")).toBeTruthy()
  fireEvent.click(group)
  expect(
    screen.getByRole("button", { name: /Read a/ }).querySelectorAll("svg").length,
  ).toBeGreaterThanOrEqual(3)
  expect(screen.getAllByRole("button", { name: /3 tools/ })[0]?.getAttribute("aria-expanded")).toBe(
    "true",
  )
})

it("keeps a running step in the fold of a closed run, and adds no row outside it when it ends", async () => {
  const turn = aTurn({ state: "running", ended_at: null })
  const tool = aToolStep(turn.id, { status: "running", ended_at: null })
  turn.steps = [tool]
  turn.segments = [{ ...run(tool.id), running: 1, completed: 0, failed: 0, ended_at: null }]
  const view = renderTurn(turn)
  const handle = screen.getByRole("button", { name: /running/ })
  expect(handle.getAttribute("aria-expanded")).toBe("false")
  expect(screen.queryByRole("button", { name: /execute Run the tests/ })).toBeNull()
  expect(screen.queryAllByRole("list")).toHaveLength(0)
  const ended = { ...turn, steps: [{ ...tool, status: "completed" as const }] }
  view.update({ turn: ended })
  expect(screen.queryByRole("button", { name: /execute Run the tests/ })).toBeNull()
  expect(screen.queryAllByRole("list")).toHaveLength(0)
  daemonFetch.mockResolvedValue(Response.json({ steps: ended.steps, earlier_steps: 0 }))
  view.update({ turn: ended, folds: { [tool.id]: true } })
  await screen.findByRole("button", { name: /completed execute Run the tests/ })
})

it("keeps a running step in the fold when its run starts outside the snapshot", () => {
  const turn = aTurn({ state: "running", ended_at: null })
  const first = aToolStep(turn.id, { title: "Outside the window" })
  const tail = aToolStep(turn.id, { status: "running", ended_at: null })
  turn.steps = [tail]
  turn.segments = [{ ...run(first.id), steps: 2, running: 1, completed: 1, failed: 0 }]
  renderTurn(turn)
  expect(screen.queryByRole("button", { name: /running execute Run the tests/ })).toBeNull()
})

it("keeps a failed call in the fold, and reads no step of a closed run that holds one", async () => {
  const turn = aTurn()
  const tool = aToolStep(turn.id, { status: "failed" })
  turn.steps = [tool]
  turn.segments = [{ ...run(tool.id), completed: 0, failed: 1 }]
  renderTurn(turn)
  await act(async () => {})
  screen.getByRole("button", { name: /1 failed/ })
  expect(screen.queryByRole("button", { name: /failed execute Run the tests/ })).toBeNull()
  expect(daemonFetch).not.toHaveBeenCalled()
})

it("says that a command is being written until it arrives", async () => {
  const turn = aTurn({ state: "running", ended_at: null })
  const tool = aToolStep(turn.id, {
    status: "running",
    title: "Terminal",
    subject: null,
    ended_at: null,
    writing_command: true,
  })
  turn.steps = [tool]
  turn.segments = [{ ...run(tool.id), steps: 1, completed: 0, failed: 0, running: 1 }]
  daemonFetch.mockImplementation(async () => Response.json({ steps: [tool], earlier_steps: 0 }))
  const view = renderTurn(turn, { folds: { [tool.id]: true } })
  await screen.findByRole("button", { name: /^pending execute Writing the command…/ })
  const written = { ...tool, title: "npm test", subject: "npm test", writing_command: false }
  view.update({ turn: { ...turn, steps: [written] } })
  screen.getByRole("button", { name: /^running execute npm test/ })
  expect(screen.queryByText("Writing the command…")).toBeNull()
})

it("reads nothing more, with no loading line, once every step before a run is read", async () => {
  const turn = aTurn()
  const leading = { ...run("first", "end"), messages: 1 }
  turn.segments = [leading]
  const onEarlier = vi.fn()
  renderTurn(turn, { onEarlier, page: { steps: [], earlier: 0, next: { end: null } } })
  await act(async () => {})
  expect(onEarlier).not.toHaveBeenCalled()
  expect(screen.queryByText("Loading the steps…")).toBeNull()
})

it("reads missing older messages when the turn enters view and shows a loading line", async () => {
  const turn = aTurn()
  const older = aMessageStep(turn.id, { id: anId(), content: text("Older whole message") })
  const question = aQuestionStep(turn.id, {
    question: "Older question",
    answer: "Older answer",
    state: "answered",
  })
  turn.segments = [
    { type: "message", id: older.id },
    { type: "question", id: question.id },
  ]
  const onEarlier = vi.fn()
  const view = renderTurn(turn, { onEarlier })
  await waitFor(() => expect(onEarlier).toHaveBeenCalledWith(turn.id))
  screen.getByText("Loading the steps…")
  view.update({ page: { steps: [older, question], earlier: 0 } })
  screen.getByText("Older whole message")
  fireEvent.click(screen.getByRole("button", { name: /Older answer/ }))
  screen.getByText("Older question")
  expect(screen.queryByText("Loading the steps…")).toBeNull()
})

import { TrajectoryFind } from "./find-slot"

it("finds shown messages, seat briefs, question options and answers", () => {
  const turn = aTurn({
    answer: [],
    prompt: { id: "prompt", source: "console", brief: "Seat zebra", content: text("Request") },
  })
  const message = aMessageStep(turn.id, { content: text("Message zebra") })
  const question = aQuestionStep(turn.id, {
    question: "Question zebra",
    options: [{ id: "blue", label: "Option zebra" }],
    answer: "Answer zebra",
  })
  turn.shown = [message, question]
  render(
    <TrajectoryFind turns={[turn]} pages={{}} older={false} loading={false} loadOlder={() => {}} />,
  )
  fireEvent.click(screen.getByRole("button", { name: "Find in transcript" }))
  const field = screen.getByRole("textbox", { name: "Find in transcript" })
  for (const term of [
    "Seat zebra",
    "Message zebra",
    "Question zebra",
    "Option zebra",
    "Answer zebra",
  ]) {
    fireEvent.change(field, { target: { value: term } })
    expect(screen.getByRole("status").textContent).toBe("1 of 1")
  }
})

it("keeps errors, warnings and compactions visible when a run closes", async () => {
  const turn = aTurn()
  const tool = aToolStep(turn.id)
  const error = anErrorStep(turn.id, { text: "Run error" })
  const note: StepDto = {
    type: "note",
    id: anId(),
    turn_id: turn.id,
    lane: "main",
    created_at: turn.started_at,
    severity: "warning",
    origin: "agent",
    text: "Run warning",
  }
  const compaction: StepDto = {
    type: "compaction",
    id: anId(),
    turn_id: turn.id,
    lane: "main",
    created_at: turn.started_at,
    status: "completed",
    compaction_id: "compact",
    summary: text("Run compaction"),
  }
  turn.segments = [run(tool.id)]
  daemonFetch.mockResolvedValue(
    Response.json({ steps: [tool, error, note, compaction], earlier_steps: 0 }),
  )
  const view = renderTurn(turn, { folds: { [tool.id]: true } })
  await screen.findByText("Run error")
  view.update({ folds: {} })
  screen.getByText("Run error")
  screen.getByText("Run warning")
  screen.getByText("Compacted the context")
})

/** Two runs with a message between them, and a compaction between the two calls of the first. */
function aCompactedTurn() {
  const turn = aTurn()
  const at = (second: number) => `2026-11-14T10:00:${String(second).padStart(2, "0")}Z`
  const first = aToolStep(turn.id, { title: "Run first", created_at: at(1), started_at: at(1) })
  const compaction: StepDto = {
    type: "compaction",
    id: anId(),
    turn_id: turn.id,
    lane: "main",
    created_at: at(2),
    status: "completed",
    compaction_id: "compact",
    summary: [],
  }
  const second = aToolStep(turn.id, { title: "Run second", created_at: at(3), started_at: at(3) })
  const message = aMessageStep(turn.id, { content: text("Between the runs"), created_at: at(4) })
  const third = aToolStep(turn.id, { title: "Run third", created_at: at(5), started_at: at(5) })
  turn.segments = [
    { ...run(first.id, message.id), steps: 3, started_at: at(1) },
    { type: "message", id: message.id },
    { ...run(third.id), started_at: at(5) },
  ]
  turn.shown = [message]
  turn.notices = [compaction]
  return { turn, first, compaction, second, third }
}

/** Whether each element comes before the next one in the document. */
function inOrder(...elements: (Element | null)[]) {
  return elements.every((element, at) => {
    const next = elements[at + 1]
    if (!element) return false
    return (
      at === elements.length - 1 ||
      Boolean(next && element.compareDocumentPosition(next) & Node.DOCUMENT_POSITION_FOLLOWING)
    )
  })
}

it("shows a compaction under the closed run it came in, before the message after it", () => {
  const { turn, first, third } = aCompactedTurn()
  const { container } = renderTurn(turn)
  expect(
    inOrder(
      container.querySelector(`[data-run-id="${first.id}"] [data-run-handle]`),
      screen.getByText("Compacted the context"),
      screen.getByText("Between the runs"),
      container.querySelector(`[data-run-id="${third.id}"]`),
    ),
  ).toBe(true)
  expect(daemonFetch).not.toHaveBeenCalled()
})

it("shows a compaction between the steps of an open run, once", async () => {
  const { turn, first, compaction, second } = aCompactedTurn()
  daemonFetch.mockResolvedValue(
    Response.json({ steps: [first, compaction, second], earlier_steps: 0 }),
  )
  const { container } = renderTurn(turn, { folds: { [first.id]: true } })
  await waitFor(() =>
    expect(container.querySelector(`[data-step-id="${second.id}"]`)).not.toBeNull(),
  )
  expect(
    inOrder(
      container.querySelector(`[data-step-id="${first.id}"]`),
      screen.getByText("Compacted the context"),
      container.querySelector(`[data-step-id="${second.id}"]`),
      screen.getByText("Between the runs"),
    ),
  ).toBe(true)
})

/** The compacted turn with places, its compaction in the millisecond that the second run began. */
function aTurnCompactedAsTheNextRunBegan() {
  const made = aCompactedTurn()
  const { turn, first, compaction, second, third } = made
  compaction.created_at = third.created_at
  const steps = [first, compaction, second, ...turn.shown, third]
  steps.forEach((step, place) => {
    step.place = place
  })
  return made
}

it("shows a compaction under its own closed run when the next run began in the same millisecond", () => {
  const { turn, first, third } = aTurnCompactedAsTheNextRunBegan()
  const { container } = renderTurn(turn)
  expect(
    inOrder(
      container.querySelector(`[data-run-id="${first.id}"] [data-run-handle]`),
      screen.getByText("Compacted the context"),
      screen.getByText("Between the runs"),
      container.querySelector(`[data-run-id="${third.id}"]`),
    ),
  ).toBe(true)
})

it("shows a compaction once in its open run when the next run began in the same millisecond", async () => {
  const { turn, first, compaction, second } = aTurnCompactedAsTheNextRunBegan()
  daemonFetch.mockResolvedValue(
    Response.json({ steps: [first, compaction, second], earlier_steps: 0 }),
  )
  const { container } = renderTurn(turn, { folds: { [first.id]: true } })
  await waitFor(() =>
    expect(container.querySelector(`[data-step-id="${second.id}"]`)).not.toBeNull(),
  )
  expect(
    inOrder(
      container.querySelector(`[data-step-id="${first.id}"]`),
      screen.getByText("Compacted the context"),
      container.querySelector(`[data-step-id="${second.id}"]`),
    ),
  ).toBe(true)
})

// A message step id is `<id>:output:<n>`: it sorts by text against no other step id.
const LATE_RUN = "01m8j2773fb0ft5khqytg9sa79"
const EARLY_MESSAGE = "01m8j275d71p1zbxwyatjdch3h:output:79"

async function openRunBefore(follower: "message" | "question" | "none") {
  const turn = aTurn()
  const first = aToolStep(turn.id, { id: LATE_RUN, kind: "execute", title: "Run first" })
  const second = aToolStep(turn.id, { id: "01m8j2770aaaaaaaaaaaaaaaaa", title: "Run second" })
  const third = aToolStep(turn.id, { id: "01m8j2775zzzzzzzzzzzzzzzzz", title: "Run third" })
  const message = aMessageStep(turn.id, { id: EARLY_MESSAGE, content: text("After the run") })
  const question = aQuestionStep(turn.id, { id: EARLY_MESSAGE, question: "After the run?" })
  const steps = [first, second, third]
  const after = follower === "message" ? message : question
  turn.segments = [
    { ...run(first.id, follower === "none" ? null : after.id), steps: 3 },
    ...(follower === "none" ? [] : [{ type: follower, id: after.id } as const]),
  ]
  turn.shown = follower === "none" ? [] : [after]
  const requests: (string | null)[] = []
  daemonFetch.mockImplementation(async (input) => {
    const url = new URL(input instanceof Request ? input.url : String(input))
    requests.push(url.searchParams.get("before"))
    return Response.json({ steps, earlier_steps: 0 })
  })
  renderTurn(turn, { folds: { [first.id]: true } })
  return requests
}

const FOLLOWERS = {
  message: "an assistant message follows it",
  question: "a question follows it",
  none: "it is the last run of the turn",
} as const

for (const follower of ["message", "question", "none"] as const) {
  it(`opens a run to its steps in the daemon's order when ${FOLLOWERS[follower]}`, async () => {
    const requests = await openRunBefore(follower)
    await screen.findByRole("button", { name: /Run first/ })
    const rows = screen.getAllByRole("button", { name: /Run (first|second|third)/ })
    expect(rows.map((row) => /Run (first|second|third)/.exec(row.textContent ?? "")?.[0])).toEqual([
      "Run first",
      "Run second",
      "Run third",
    ])
    expect(requests).toHaveLength(1)
  })
}

it("keeps a run to its own steps when the follower is shown and later runs are streamed", async () => {
  const turn = aTurn({ state: "running", ended_at: null })
  const a1 = aToolStep(turn.id, { id: "01m8j2773fb0ft5khqytg9sa79", title: "Run a1" })
  const a2 = aToolStep(turn.id, { id: "01m8j2770aaaaaaaaaaaaaaaaa", title: "Run a2" })
  const follower = aMessageStep(turn.id, { id: EARLY_MESSAGE, content: text("Between runs") })
  const b1 = aToolStep(turn.id, { id: "01m8j2775bbbbbbbbbbbbbbbbb", title: "Run b1" })
  const b2 = aToolStep(turn.id, { id: "01m8j2771ccccccccccccccccc", title: "Run b2" })
  turn.shown = [follower]
  turn.steps = [a1, a2, b1, b2]
  turn.segments = [run(a1.id, follower.id), { type: "message", id: follower.id }, run(b1.id)]
  daemonFetch.mockResolvedValue(Response.json({ steps: [a1, a2], earlier_steps: 0 }))
  const { container } = renderTurn(turn, { folds: { [a1.id]: true } })
  await screen.findByRole("button", { name: /Run a1/ })
  const own = container.querySelector(`[data-run-id="${a1.id}"]`) as HTMLElement
  expect(own.textContent).toContain("Run a2")
  expect(own.textContent).not.toContain("Run b1")
  expect(own.textContent).not.toContain("Run b2")
})
