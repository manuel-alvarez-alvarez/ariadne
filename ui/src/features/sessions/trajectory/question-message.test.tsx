// @vitest-environment jsdom

/**
 * A question of a turn is a message of the transcript (sessions-terminals-and-logs,
 * "Head of an open question", "Folded row of a closed question"): the
 * head `◇ Question`, the text and the numbered choices while it is open, and
 * one folded row of what came of it once it is over, which opens to the
 * whole question and its answer as a User message.
 */

import { cleanup, fireEvent, render, screen, within } from "@testing-library/react"
import { afterEach, expect, it, vi } from "vitest"

import type { QuestionDto, TurnDto } from "@/api"
import { aMessageStep, aQuestionStep, aTurn, text } from "@/test/trajectory"

import { TurnView } from "./turn-view"

afterEach(cleanup)

function renderTurn(turn: TurnDto) {
  return render(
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
  )
}

/** The messages of the transcript, in the order they are drawn: their actor labels. */
function actors(container: HTMLElement) {
  return Array.from(container.querySelectorAll("[data-actor]")).map((one) =>
    one.getAttribute("data-actor"),
  )
}

/** Open each question that is over, from its folded row. */
function openEnded() {
  for (const row of document.querySelectorAll<HTMLElement>(
    '[data-item^="question:"] > button[aria-expanded="false"]',
  ))
    fireEvent.click(row)
}

const OPTIONS = [
  { id: "pg", label: "Postgres", description: "The server one" },
  { id: "lite", label: "SQLite" },
]

it("draws an open question in turn order as a message with the head ◇ Question, its numbered choices and the recommended tag", () => {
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
  expect(message.firstElementChild?.textContent).toBe("◇ Question")
  expect(message.firstElementChild?.className).toContain("text-status-warn-fg")
  expect(within(message).getByText("database").tagName).toBe("STRONG")
  const choices = within(message).getAllByRole("listitem")
  expect(choices.map((one) => one.textContent)).toEqual([
    "1Postgres recommendedThe server oneIt holds the load",
    "2SQLite",
  ])
  expect(
    within(message)
      .getAllByText(/^[12]$/)
      .map((k) => k.tagName),
  ).toEqual(["KBD", "KBD"])
  // An open question is drawn once.
  expect(screen.getAllByText("database")).toHaveLength(1)
})

it("folds an answered question to one row of its answer, which opens to the question and the answer as a User message", () => {
  const turn = aTurn()
  const question = aQuestionStep(turn.id, {
    options: OPTIONS,
    state: "answered",
    answer: "Use **Postgres**\nnow",
  })
  turn.shown = [question]
  turn.segments = [{ type: "question", id: question.id }]
  const { container } = renderTurn(turn)

  const row = screen.getByRole("button", { expanded: false })
  expect(row.textContent).toBe("✓Answered· Use **Postgres** · now")
  expect(actors(container)).toEqual(["User"])

  fireEvent.click(row)
  expect(actors(container)).toEqual(["User", "Question", "User"])
  const answer = screen.getAllByRole("region", { name: "User message" })[1] as HTMLElement
  expect(within(answer).getByText("Postgres").tagName).toBe("STRONG")
  expect(screen.getByRole("region", { name: "Question message" }).nextElementSibling).toBe(answer)
})

it("folds a declined or a cancelled question to one row, which opens to one status line", () => {
  for (const [state, word] of [
    ["declined", "Declined"],
    ["cancelled", "Cancelled"],
  ] as const) {
    const turn = aTurn()
    const question = aQuestionStep(turn.id, { state })
    turn.shown = [question]
    turn.segments = [{ type: "question", id: question.id }]
    const { container } = renderTurn(turn)

    expect(screen.getByRole("button", { expanded: false }).textContent).toBe(`⊘${word}`)
    openEnded()
    const message = screen.getByRole("region", { name: "Question message" })
    expect(
      within(message)
        .getAllByRole("status")
        .map((one) => one.textContent),
    ).toEqual([state])
    expect(actors(container)).toEqual(["User", "Question"])
    cleanup()
  }
})

it("draws the questions of a turn without segments in their order, before the answer", () => {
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

  expect(actors(container)).toEqual(["User", "Question", "Assistant"])
  openEnded()
  expect(actors(container)).toEqual(["User", "Question", "User", "Question", "Assistant"])
  const [first, second] = screen.getAllByRole("region", { name: "Question message" })
  within(first as HTMLElement).getByText("First question")
  const choices = within(second as HTMLElement).getAllByRole("listitem")
  expect(choices.map((one) => one.textContent)).toEqual([
    "1PostgresThe server one",
    "2SQLite recommended",
  ])
  expect(screen.getAllByText("Second question")).toHaveLength(1)
})

it("keeps the step order of questions in a turn without segments, whatever their ids", () => {
  const turn = aTurn()
  turn.segments = []
  turn.steps = [
    aQuestionStep(turn.id, { id: "z", question: "First question", state: "declined" }),
    aQuestionStep(turn.id, { id: "a", question: "Second question", state: "declined" }),
  ]
  renderTurn(turn)
  openEnded()

  const messages = screen.getAllByRole("region", { name: "Question message" })
  expect(messages.map((one) => one.textContent)).toEqual([
    expect.stringContaining("First question"),
    expect.stringContaining("Second question"),
  ])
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
  expect(choices.map((one) => one.textContent)).toEqual(["1Postgres recommended", "2SQLite"])
})

const GENERIC_FORM = {
  id: "01QUESTION0000000000000001",
  session_id: "session",
  created_at: "2026-11-14T10:00:40Z",
  message: "Please answer the following questions.",
  schema: {
    type: "object",
    properties: {
      q: {
        type: "string",
        title: "Enable telemetry?",
        oneOf: [
          { const: "Yes", title: "Yes" },
          { const: "No", title: "No" },
        ],
      },
    },
  },
}

it("shows the title of the only field when it adds text to the form message", () => {
  const turn = aTurn()
  const question = aQuestionStep(turn.id, { question: GENERIC_FORM.message, options: [] })
  turn.shown = [question]
  turn.segments = [{ type: "question", id: question.id }]
  render(
    <TurnView
      host="local"
      sessionId="session"
      turn={turn}
      load={{ state: "idle" }}
      open={false}
      now={turn.started_at}
      plans={[]}
      folds={{}}
      forms={{ [question.request_id]: GENERIC_FORM as unknown as QuestionDto }}
      onToggle={vi.fn()}
      onEarlier={vi.fn()}
    />,
  )
  const message = screen.getByRole("region", { name: "Question message" })
  within(message).getByText("Enable telemetry?")
})

it("draws every field of a closed form from the trajectory alone", () => {
  const turn = aTurn()
  const question = aQuestionStep(turn.id, {
    state: "answered",
    answer: "color: blue\ncount: 3",
    form: {
      type: "object",
      properties: {
        color: {
          type: "string",
          title: "Color",
          description: "Pick a color",
          enum: ["red", "blue"],
        },
        count: { type: "integer", title: "Count", description: "How many" },
      },
    },
    answers: { color: "blue", count: 3 },
  })
  turn.shown = [question]
  turn.segments = [{ type: "question", id: question.id }]
  renderTurn(turn)
  openEnded()
  for (const text of ["Color", "Pick a color", "red", "blue", "Count", "How many"]) {
    expect(screen.getByText(text)).toBeTruthy()
  }
  expect(screen.getAllByRole("region", { name: "User message" })[1]?.textContent).toContain(
    "count: 3",
  )
})

it.each(["answered", "declined", "cancelled"] as const)(
  "reopens a %s form with multiple choices and its custom field",
  (state) => {
    const turn = aTurn()
    const question = aQuestionStep(turn.id, {
      state,
      answer: state === "answered" ? "pick: red, blue\npick_custom: Green" : null,
      form: {
        properties: {
          pick: { type: "array", title: "Colors", items: { enum: ["Red", "Blue"] } },
          pick_custom: { type: "string", title: "Own color", description: "Add another color" },
        },
      },
    })
    turn.shown = [question]
    turn.segments = [{ type: "question", id: question.id }]
    for (let attempt = 0; attempt < 2; attempt++) {
      renderTurn(JSON.parse(JSON.stringify(turn)))
      openEnded()
      for (const text of ["Colors", "Red", "Blue", "Own color", "Add another color"]) {
        expect(screen.getByText(text)).toBeTruthy()
      }
      if (state === "answered")
        expect(screen.getAllByRole("region", { name: "User message" })[1]?.textContent).toContain(
          "Green",
        )
      else expect(screen.getByRole("status").textContent).toBe(state)
      cleanup()
    }
  },
)

it("names each field of a closed form that has no titles by its key", () => {
  const turn = aTurn()
  const question = aQuestionStep(turn.id, {
    state: "declined",
    question: "Configure limits",
    options: [],
    form: { properties: { cpu: { type: "integer" }, memory: { type: "integer" } } },
  })
  turn.shown = [question]
  turn.segments = [{ type: "question", id: question.id }]
  renderTurn(turn)
  openEnded()
  expect(screen.getByText("cpu")).toBeTruthy()
  expect(screen.getByText("memory")).toBeTruthy()
})

it("draws an untitled _other field of an expanded form in its choice question", () => {
  const turn = aTurn()
  const question = aQuestionStep(turn.id, {
    state: "declined",
    question: "Pick a base",
    options: [],
    form: {
      properties: { q1: { type: "string", enum: ["Main"] }, q1_other: { type: "string" } },
    },
  })
  turn.shown = [question]
  turn.segments = [{ type: "question", id: question.id }]
  renderTurn(turn)
  openEnded()
  screen.getByText("Main")
  expect(screen.queryByText("q1_other")).toBeNull()
  expect(screen.queryByText("q1")).toBeNull()
})
