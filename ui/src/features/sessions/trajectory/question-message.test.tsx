// @vitest-environment jsdom

/**
 * A question of a turn is a message of the transcript: the frame and the
 * header of the other messages, the label `Question`, the text, the choices,
 * and the answer as a User message after it.
 */

import { cleanup, screen, waitFor, within } from "@testing-library/react"
import { afterEach, expect, it, vi } from "vitest"

import type { TurnDto } from "@/api"
import { anAgentEvent } from "@/test/fixtures"
import { daemonFetch, renderScreen } from "@/test/harness"
import { aMessageStep, aQuestionStep, aSnapshot, aTurn, text } from "@/test/trajectory"

import { LaneTranscript } from "./lane-transcript"
import { TurnView } from "./turn-view"

afterEach(cleanup)

function renderTurn(turn: TurnDto) {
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
      onToggle={vi.fn()}
      onEarlier={vi.fn()}
    />,
    { route: null },
  )
  return { container: document.body }
}

/** The messages of the transcript, in the order they are drawn: their actor labels. */
function actors(container: HTMLElement) {
  return Array.from(container.querySelectorAll("[data-actor]")).map((one) =>
    one.getAttribute("data-actor"),
  )
}

const OPTIONS = [
  { id: "pg", label: "Postgres", description: "The server one" },
  { id: "lite", label: "SQLite" },
]

it("draws a question in turn order as a message with the header Question, its choices and the Recommended mark", () => {
  const turn = aTurn()
  const before = aMessageStep(turn.id, { content: text("Before the question") })
  const question = aQuestionStep(turn.id, {
    question: "Which **database** should I use?",
    options: OPTIONS,
    recommended: "pg",
    recommendation_reason: "It holds the load",
  })
  const after = aMessageStep(turn.id, { content: text("After the question") })
  turn.shown = [before, question, after]
  turn.attention = [question]
  turn.segments = [
    { type: "message", id: before.id },
    { type: "question", id: question.id },
    { type: "message", id: after.id },
  ]
  const { container } = renderTurn(turn)

  expect(actors(container)).toEqual(["User", "Assistant", "Question", "Assistant"])
  const message = screen.getByRole("region", { name: "Question message" })
  const assistant = screen.getAllByRole("region", { name: "Assistant message" })[0] as HTMLElement
  // The frame and the header are the ones of the other messages.
  expect(message.className.split(" ").slice(0, 2)).toEqual(
    assistant.className.split(" ").slice(0, 2),
  )
  expect(message.firstElementChild?.className).toBe(assistant.firstElementChild?.className)
  expect(message.firstElementChild?.textContent).toBe("Question")
  expect(within(message).getByText("database").tagName).toBe("STRONG")
  const choices = within(message).getAllByRole("listitem")
  expect(choices.map((one) => one.textContent)).toEqual([
    "PostgresRecommendedThe server oneIt holds the load",
    "SQLite",
  ])
  within(choices[0] as HTMLElement).getByText("Recommended")
  // An open question is drawn once.
  expect(screen.getAllByText("database")).toHaveLength(1)
})

it("draws the answer as a User message after its question", () => {
  const turn = aTurn()
  const question = aQuestionStep(turn.id, {
    options: OPTIONS,
    state: "answered",
    answer: "Use **Postgres**",
  })
  turn.shown = [question]
  turn.segments = [{ type: "question", id: question.id }]
  const { container } = renderTurn(turn)

  expect(actors(container)).toEqual(["User", "Question", "User"])
  const answer = screen.getAllByRole("region", { name: "User message" })[1] as HTMLElement
  expect(within(answer).getByText("Postgres").tagName).toBe("STRONG")
  expect(screen.getByRole("region", { name: "Question message" }).nextElementSibling).toBe(answer)
})

it("shows one status line in a declined or a cancelled question", () => {
  for (const [state, line] of [
    ["declined", "Dismissed"],
    ["cancelled", "Cancelled"],
  ] as const) {
    const turn = aTurn()
    const question = aQuestionStep(turn.id, { state })
    turn.shown = [question]
    turn.segments = [{ type: "question", id: question.id }]
    const { container } = renderTurn(turn)

    const message = screen.getByRole("region", { name: "Question message" })
    expect(
      within(message)
        .getAllByRole("status")
        .map((one) => one.textContent),
    ).toEqual([line])
    expect(actors(container)).toEqual(["User", "Question"])
    cleanup()
  }
})

it("draws a question of a turn without segments the same way, before the answer", () => {
  const turn = aTurn({ answer: text("The answer of the turn") })
  const answered = aQuestionStep(turn.id, {
    id: "01QSTEP0000000000000000001",
    question: "First question",
    state: "answered",
    answer: "Blue",
  })
  const open = aQuestionStep(turn.id, {
    id: "01QSTEP0000000000000000002",
    question: "Second question",
    options: OPTIONS,
    recommended: "lite",
  })
  turn.segments = []
  turn.steps = [answered, open]
  turn.attention = [open]
  const { container } = renderTurn(turn)

  expect(actors(container)).toEqual(["User", "Question", "User", "Question", "Assistant"])
  const [first, second] = screen.getAllByRole("region", { name: "Question message" })
  within(first as HTMLElement).getByText("First question")
  expect(first?.nextElementSibling?.textContent).toContain("Blue")
  const choices = within(second as HTMLElement).getAllByRole("listitem")
  expect(choices.map((one) => one.textContent)).toEqual([
    "PostgresThe server one",
    "SQLiteRecommended",
  ])
  expect(screen.getAllByText("Second question")).toHaveLength(1)
})

it("marks a choice whose label ends with (Recommended) where the step names no recommendation", () => {
  const turn = aTurn()
  const question = aQuestionStep(turn.id, {
    options: [
      { id: "Postgres (Recommended)", label: "Postgres (Recommended)" },
      { id: "SQLite", label: "SQLite" },
    ],
    recommended: null,
  })
  turn.shown = [question]
  turn.segments = [{ type: "question", id: question.id }]
  renderTurn(turn)

  const choices = within(screen.getByRole("region", { name: "Question message" })).getAllByRole(
    "listitem",
  )
  expect(choices.map((one) => one.textContent)).toEqual(["PostgresRecommended", "SQLite"])
})

it("draws the whole form of a closed question after a reopen, read from the question's own event", async () => {
  for (const [state, answer] of [
    ["answered", "question_0: SQLite"],
    ["declined", null],
    ["cancelled", null],
  ] as const) {
    const turn = aTurn()
    // An ACP form as the daemon folds it: the message, and the first choice field alone.
    const question = formStep(turn, { state, answer })
    const asked: URL[] = []
    daemonFetch.mockImplementation(async (input: Request) => {
      const url = new URL(input.url)
      asked.push(url)
      return Response.json([formEvent(question.id)])
    })
    renderTurn(turn)

    await wholeForm(screen.getByRole("region", { name: "Question message" }))
    expect(asked.map((url) => url.pathname)).toEqual(["/v1/events"])
    expect(Object.fromEntries(asked[0]?.searchParams ?? [])).toEqual({
      session: "session",
      after: "01QSTEP000000000000000000Z",
      limit: "1",
    })
    cleanup()
  }
})

it("draws the whole form of a question in a subagent's transcript", async () => {
  const turn = aTurn({ lane: "sub1" })
  const question = formStep(turn, { lane: "sub1", state: "answered", answer: "question_0: SQLite" })
  daemonFetch.mockImplementation(async (input: Request) =>
    new URL(input.url).pathname === "/v1/events"
      ? Response.json([formEvent(question.id)])
      : Response.json(aSnapshot([turn])),
  )
  renderScreen(
    <LaneTranscript host="local" sessionId="session" lane="sub1" live={{}} now={turn.started_at} />,
    { route: null },
  )

  await wholeForm(await screen.findByRole("region", { name: "Question message" }))
})

/** The question step of an ACP form as the daemon folds it, shown in its turn. */
function formStep(turn: TurnDto, overrides: Partial<ReturnType<typeof aQuestionStep>>) {
  const question = aQuestionStep(turn.id, {
    id: "01QSTEP0000000000000000010",
    request_id: "Q1",
    question: "Please answer the following questions.",
    options: [{ id: "SQLite", label: "SQLite" }],
    ...overrides,
  })
  turn.shown = [question]
  turn.segments = [{ type: "question", id: question.id }]
  return question
}

/** The `question` event of an ACP form of two questions, as `GET /v1/events` gives it. */
function formEvent(id: string) {
  return anAgentEvent({
    id,
    session_id: "session",
    kind: "question",
    payload: {
      question: {
        id: "Q1",
        session_id: "session",
        message: "Please answer the following questions.",
        created_at: "2026-11-25T10:00:00Z",
        schema: {
          type: "object",
          properties: {
            question_0: {
              type: "string",
              title: "Database",
              description: "Choose **storage**",
              oneOf: [{ const: "SQLite", title: "SQLite (Recommended)" }],
            },
            question_0_custom: { type: "string", title: "Other" },
            question_1: {
              type: "array",
              title: "Extras",
              description: "Choose _extras_",
              items: { anyOf: [{ const: "CI", title: "CI", description: "Runs the checks" }] },
            },
          },
        },
      },
    },
  })
}

/** Each question of the form, its description and its choices, drawn in the message. */
async function wholeForm(message: HTMLElement) {
  await waitFor(() => expect(within(message).getByText("extras").tagName).toBe("EM"))
  expect(within(message).getByText("storage").tagName).toBe("STRONG")
  expect(
    within(message)
      .getAllByRole("listitem")
      .map((one) => one.textContent),
  ).toEqual(["SQLiteRecommended", "CIRuns the checks"])
}
