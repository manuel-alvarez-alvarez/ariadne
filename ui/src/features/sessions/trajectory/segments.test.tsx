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
  renderScreen(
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
    { route: null },
  )
  expect(screen.getByRole("article").querySelector("time")?.getAttribute("datetime")).toBe(
    turn.started_at,
  )
  screen.getByText("1m 04s")
  expect(screen.getByRole("heading", { name: "Whole message" })).toBeTruthy()
  expect(screen.getByText("Last paragraph")).toBeTruthy()
  expect(screen.getByText("Which colour?")).toBeTruthy()
  expect(screen.getByText("Use blue")).toBeTruthy()
})

it("shows the seat brief above the whole prompt with actor labels and untrusted highlights", () => {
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
  const { container } = renderTurn(turn)
  expect(
    [...container.querySelectorAll("[data-actor]")].map((element) =>
      element.getAttribute("data-actor"),
    ),
  ).toEqual(["System", "Developer", "Assistant"])
  for (const actor of ["System", "Developer", "Assistant"]) {
    screen.getByText(actor)
    screen.getByRole("img", { name: actor })
  }
  expect(container.querySelectorAll("mark")).toHaveLength(3)
  screen.getByRole("heading", { name: "Request" })
  expect(screen.queryByRole("button", { name: "Show more" })).toBeNull()
})

import { fireEvent, waitFor } from "@testing-library/react"
import { beforeEach, vi } from "vitest"
import type { StepDto, TurnDto } from "@/api"
import { daemonFetch, renderScreen } from "@/test/harness"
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
  const view = renderScreen(<TurnView {...props} />, { route: null })
  return {
    container: document.body,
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
  turn.segments = [run(first.id, message.id), { type: "message", id: message.id }, run(last.id)]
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
  expect(handles[0]?.textContent).toBe("Tools2 done1 failed17s")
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
  expect(
    screen.getAllByRole("button", { name: /Tools2 done/ })[0]?.getAttribute("aria-expanded"),
  ).toBe("true")
})

it("keeps a running step outside a closed run and moves it into the fold when it ends", async () => {
  const turn = aTurn({ state: "running", ended_at: null })
  const tool = aToolStep(turn.id, { status: "running", ended_at: null })
  turn.steps = [tool]
  turn.segments = [{ ...run(tool.id), running: 1, completed: 0, failed: 0, ended_at: null }]
  const view = renderTurn(turn)
  screen.getByRole("button", { name: /running execute Run the tests/ })
  const ended = { ...turn, steps: [{ ...tool, status: "completed" as const }] }
  view.update({ turn: ended })
  expect(screen.queryByRole("button", { name: /execute Run the tests/ })).toBeNull()
  daemonFetch.mockResolvedValue(Response.json({ steps: ended.steps, earlier_steps: 0 }))
  view.update({ turn: ended, folds: { [tool.id]: true } })
  await screen.findByRole("button", { name: /completed execute Run the tests/ })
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
  screen.getByText("Older question")
  screen.getByText("Older answer")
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
