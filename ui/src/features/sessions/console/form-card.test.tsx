// @vitest-environment jsdom

/**
 * The form of a question an agent asks with its own tool, drawn in the
 * question's message from `GET .../questions`, and answered on the question's
 * own route.
 */

import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react"
import { afterEach, beforeEach, expect, it } from "vitest"

import { latestSource, stubEventSource } from "@/test/event-source"
import { daemonFetch, errorResponse, renderScreen } from "@/test/harness"
import { aQuestionStep, aSnapshot, aTurn } from "@/test/trajectory"

import { TrajectoryConsole } from "../trajectory/trajectory-console"

const SESSION_ID = "01JSESS0000000000000000002"
const ANSWER_PATH = `/v1/sessions/${SESSION_ID}/questions/Q1/answer`

const SCHEMA = {
  type: "object",
  properties: {
    db: {
      type: "string",
      title: "Database",
      oneOf: [
        { const: "pg", title: "Postgres", description: "The server one" },
        { const: "lite", title: "SQLite" },
      ],
    },
    extras: {
      type: "array",
      title: "Extras",
      items: {
        anyOf: [
          { const: "ci", title: "CI" },
          { const: "docs", title: "Docs" },
        ],
      },
    },
    note: { type: "string", title: "Note" },
  },
  required: ["db"],
}

const posts: { path: string; body: unknown }[] = []
let listed: unknown[] = []
/** Holds the first session's question read open until a test lets it go. */
let held: Promise<void> | undefined
let reply: () => Response = () => new Response(null, { status: 204 })

beforeEach(() => {
  posts.length = 0
  // The daemon lists the question the snapshots below ask, while it is open.
  listed = [
    {
      id: "Q1",
      session_id: SESSION_ID,
      message: "Which database should I use?",
      schema: SCHEMA,
      created_at: "2026-11-25T10:00:00Z",
    },
  ]
  held = undefined
  reply = () => new Response(null, { status: 204 })
  stubEventSource()
  daemonFetch.mockImplementation(async (input: Request | string | URL) => {
    const request = input instanceof Request ? input : new Request(input)
    const path = new URL(request.url).pathname
    if (request.method === "GET" && path.endsWith(`${SESSION_ID}/questions`) && held)
      return held.then(() => Response.json(listed))
    if (request.method === "GET")
      return Response.json(
        path.endsWith("/questions") ? (path.includes(SESSION_ID) ? listed : []) : [],
      )
    posts.push({ path, body: JSON.parse((await request.text()) || "null") })
    return reply()
  })
})

afterEach(cleanup)

/** The console with a running turn whose open question `Q1` is the one `listed` holds. */
function renderConsole(attention = true) {
  const turn = aTurn({ state: "running", ended_at: null })
  const question = aQuestionStep(turn.id, { request_id: "Q1" })
  const turns = [{ ...turn, attention: attention ? [question] : [] }]
  renderScreen(<TrajectoryConsole host="local" sessionId={SESSION_ID} status="running" />)
  const source = latestSource()
  act(() => {
    source.succeed()
    source.emit("snapshot", aSnapshot(turns))
  })
  return source
}

const card = () => screen.getByRole("region", { name: "Question form" })
const opened = () => screen.findByRole("region", { name: "Question form" })

it("draws an open question once in the transcript, and holds its form in its message", async () => {
  renderConsole()
  const form = await opened()
  const transcript = screen.getByRole("log", { name: "Console transcript" })

  const message = within(transcript).getByRole("region", { name: "Question message" })
  expect(message.contains(form)).toBe(true)
  // The form does not take the keys from the input when it opens.
  expect(form.contains(document.activeElement)).toBe(false)
  expect(screen.getAllByText("Which database?")).toHaveLength(1)
  expect(within(form).queryByText("Which database should I use?")).toBeNull()
  expect(form.querySelector("time")).toBeNull()
  expect(
    within(form)
      .getAllByRole("button")
      .map((one) => one.textContent),
  ).toEqual(["1Postgres The server one", "2SQLite ", "Skip", "Dismiss"])
  // No dock and no bar above the input repeat the question.
  expect(screen.queryByRole("region", { name: "Console dock" })).toBeNull()
  expect(screen.queryByRole("region", { name: "Answer bar" })).toBeNull()
})

it("shows the position and the short title of a question in a form of several", async () => {
  renderConsole()
  await opened()

  expect(card().firstElementChild?.nextElementSibling?.textContent).toBe("1 of 3Database")
  fireEvent.click(within(card()).getByRole("button", { name: /SQLite/ }))
  expect(card().firstElementChild?.nextElementSibling?.textContent).toBe("2 of 3Extras")
})

it("marks the recommended choice apart from a selected one", async () => {
  listed = [
    {
      id: "Q1",
      session_id: SESSION_ID,
      message: "Which extras?",
      schema: {
        type: "object",
        properties: {
          extras: {
            type: "array",
            title: "Extras",
            items: {
              anyOf: [
                { const: "ci", title: "CI (Recommended)" },
                { const: "docs", title: "Docs" },
              ],
            },
          },
        },
      },
      created_at: "2026-11-25T10:00:00Z",
    },
  ]
  renderConsole()
  await opened()
  fireEvent.click(within(card()).getByRole("checkbox", { name: /Docs/ }))

  const recommended = within(card()).getByRole("checkbox", { name: /CI/ })
  const selected = within(card()).getByRole("checkbox", { name: /Docs/ })
  within(recommended).getByText("Recommended")
  expect(recommended.getAttribute("aria-checked")).toBe("false")
  expect(selected.getAttribute("aria-checked")).toBe("true")
  expect(recommended.className).not.toBe(selected.className)
})

it("draws one question at a time with large choice rows", async () => {
  renderConsole()
  await opened()
  const form = within(card())
  form.getByText("1 of 3")
  form.getByRole("button", { name: /Postgres/ })
  form.getByText("The server one")
  expect(form.queryByRole("textbox", { name: /Note/ })).toBeNull()
})

it("numbers each single choice with a keycap and keeps check boxes on a multi choice", async () => {
  renderConsole()
  await opened()
  const form = within(card())
  const keys = Array.from(card().querySelectorAll("[data-choice-key]")).map((k) => k.textContent)
  expect(keys).toEqual(["1", "2"])
  fireEvent.click(form.getByRole("button", { name: /SQLite/ }))
  const box = form.getByRole("checkbox", { name: /CI/ })
  expect(box.querySelector("[data-choice-key]")).toBeNull()
  expect(box.textContent).toContain("☐")
})

it("sends the answers as accept with the content of the form", async () => {
  renderConsole()
  await opened()
  const form = within(card())
  fireEvent.click(form.getByRole("button", { name: /SQLite/ }))
  fireEvent.click(form.getByRole("checkbox", { name: /CI/ }))
  fireEvent.click(form.getByRole("checkbox", { name: /Docs/ }))
  fireEvent.click(form.getByRole("button", { name: "Next" }))
  fireEvent.change(form.getByRole("textbox", { name: /Note/ }), { target: { value: "soon" } })
  fireEvent.click(form.getByRole("button", { name: "Send" }))
  await waitFor(() =>
    expect(posts).toEqual([
      {
        path: ANSWER_PATH,
        body: { action: "accept", content: { db: "lite", extras: ["ci", "docs"], note: "soon" } },
      },
    ]),
  )
})

it("sends decline when the user dismisses the question", async () => {
  renderConsole()
  await opened()

  fireEvent.click(within(card()).getByRole("button", { name: "Dismiss" }))

  await waitFor(() => expect(posts).toEqual([{ path: ANSWER_PATH, body: { action: "decline" } }]))
})

it("shows a failed answer on the card and lets the user try again", async () => {
  reply = () => errorResponse(409, "question_closed", "question Q1 is closed")
  renderConsole()
  await opened()
  fireEvent.click(within(card()).getByRole("button", { name: /Postgres/ }))
  fireEvent.click(within(card()).getByRole("button", { name: "Skip" }))
  fireEvent.click(within(card()).getByRole("button", { name: "Skip" }))

  const alert = await within(card()).findByRole("alert")
  expect(alert.className).toContain("text-status-danger-fg")
  expect((within(card()).getByRole("button", { name: "Send" }) as HTMLButtonElement).disabled).toBe(
    false,
  )
})

it("draws no card of the session it left when its question read lands late", async () => {
  let release = () => {}
  held = new Promise<void>((resolve) => {
    release = resolve
  })
  listed = [
    {
      id: "QOLD",
      session_id: SESSION_ID,
      message: "A question of the first session",
      schema: SCHEMA,
      created_at: "2026-11-25T09:00:00Z",
    },
  ]
  const { rerender } = renderScreen(
    <TrajectoryConsole host="local" sessionId={SESSION_ID} status="idle" />,
  )
  act(() => {
    latestSource().succeed()
    latestSource().emit("snapshot", aSnapshot([]))
  })
  // The other session has sent no snapshot yet, so it has read nothing of its own.
  rerender(<TrajectoryConsole host="local" sessionId="01JOTHER00000000000000000" status="idle" />)
  await act(async () => {
    release()
    await held
  })

  expect(screen.queryByText("A question of the first session")).toBeNull()
})

it("keeps composer number and Enter keys outside the question shortcuts", async () => {
  renderConsole()
  await opened()
  const composer = screen.getByRole("textbox", { name: "Message the agent" })
  fireEvent.focus(composer)
  fireEvent.keyDown(composer, { key: "2" })
  expect(within(card()).getByText("1 of 3")).toBeTruthy()
  expect(posts).toEqual([])
})

it("says the session waits for the user while a question is open", async () => {
  renderConsole()
  await opened()

  expect(screen.getByRole("region", { name: "Session status" }).textContent).toContain(
    "waiting for you",
  )
})

// The shape claude-agent-acp sends: the question text is in each field's
// description, the recommendation is a title suffix, and each choice field has
// an own-answer companion. The daemon's step lists the first choice field alone.
const CLAUDE = {
  type: "object",
  properties: {
    question_0: {
      type: "string",
      title: "Database",
      description: "Choose **storage**",
      oneOf: [
        { const: "Postgres (Recommended)", title: "Postgres (Recommended)", description: "Shared" },
        { const: "SQLite", title: "SQLite" },
      ],
    },
    question_0_custom: { type: "string", title: "Other" },
    question_1: {
      type: "array",
      title: "Extras",
      description: "Choose _extras_",
      items: { anyOf: [{ const: "CI", title: "CI", description: "Runs the checks" }] },
    },
    question_1_custom: { type: "string", title: "Other" },
  },
}

it("answers a form in its message, and folds it to one row that opens to every question of the form", async () => {
  listed = [
    {
      id: "Q1",
      session_id: SESSION_ID,
      message: "Please answer the following questions.",
      schema: CLAUDE,
      created_at: "2026-11-25T10:00:00Z",
    },
  ]
  const turn = aTurn({ state: "running", ended_at: null })
  const step = aQuestionStep(turn.id, {
    request_id: "Q1",
    hint: "Database",
    question: "Please answer the following questions.",
    options: [
      { id: "Postgres (Recommended)", label: "Postgres (Recommended)", description: "Shared" },
      { id: "SQLite", label: "SQLite" },
    ],
  })
  const segmented = {
    ...turn,
    shown: [step],
    segments: [{ type: "question" as const, id: step.id }],
  }
  renderScreen(<TrajectoryConsole host="local" sessionId={SESSION_ID} status="running" />)
  const source = latestSource()
  act(() => {
    source.succeed()
    source.emit("snapshot", aSnapshot([{ ...segmented, attention: [step] }]))
  })
  const transcript = () => screen.getByRole("log", { name: "Console transcript" })
  const message = () => within(transcript()).getByRole("region", { name: "Question message" })
  const form = within(await opened())
  expect(message().contains(card())).toBe(true)

  fireEvent.change(form.getByRole("textbox"), { target: { value: "Redis" } })
  fireEvent.keyDown(form.getByRole("textbox"), { key: "Enter" })
  fireEvent.click(form.getByRole("checkbox", { name: /CI/ }))
  fireEvent.click(form.getByRole("button", { name: "Send" }))
  await waitFor(() =>
    expect(posts).toEqual([
      {
        path: ANSWER_PATH,
        body: { action: "accept", content: { question_0_custom: "Redis", question_1: ["CI"] } },
      },
    ]),
  )

  // The daemon closes the question, and the list no longer holds it.
  listed = []
  const answered = { ...step, state: "answered" as const, answer: "question_0_custom: Redis" }
  act(() => {
    source.emit("snapshot", aSnapshot([{ ...segmented, shown: [answered] }], { rev: 2 }))
  })
  await waitFor(() => expect(screen.queryByRole("region", { name: "Question form" })).toBeNull())
  const row = within(transcript()).getByRole("button", { name: /Answered/ })
  expect(row.textContent).toContain("question_0_custom: Redis")
  fireEvent.click(row)
  const box = within(message())
  expect(box.getByText("storage").tagName).toBe("STRONG")
  expect(box.getByText("extras").tagName).toBe("EM")
  expect(box.getAllByRole("listitem").map((one) => one.textContent)).toEqual([
    "1Postgres recommendedShared",
    "2SQLite",
    "1CIRuns the checks",
  ])
  expect(message().textContent).not.toContain("(Recommended)")
  expect(
    within(transcript()).getAllByRole("region", { name: "User message" }).at(-1)?.textContent,
  ).toBe("question_0_custom: Redis")
})

it("keeps the step and the answers of each form when another question is live, and back", async () => {
  listed = [
    {
      id: "Q1",
      session_id: SESSION_ID,
      message: "First?",
      schema: SCHEMA,
      created_at: "2026-11-25T10:00:00Z",
    },
    {
      id: "Q2",
      session_id: SESSION_ID,
      message: "Second?",
      schema: SCHEMA,
      created_at: "2026-11-25T10:00:01Z",
    },
  ]
  const turn = aTurn({ state: "running", ended_at: null })
  const first = aQuestionStep(turn.id, { request_id: "Q1", question: "First question" })
  const second = aQuestionStep(turn.id, { request_id: "Q2", question: "Second question" })
  renderScreen(<TrajectoryConsole host="local" sessionId={SESSION_ID} status="running" />)
  act(() => {
    latestSource().succeed()
    latestSource().emit("snapshot", aSnapshot([{ ...turn, attention: [second, first] }]))
  })
  const transcript = () => screen.getByRole("log", { name: "Console transcript" })
  const message = (text: string) =>
    within(transcript()).getByText(text).closest('[data-item^="question:"]') as HTMLElement
  const form = (text: string) =>
    within(message(text)).getByRole("region", { name: "Question form" })
  const head = (text: string) => form(text).firstElementChild?.nextElementSibling?.textContent

  // The oldest question is live: its form moves to its second step.
  await screen.findAllByRole("region", { name: "Question form" })
  expect(message("First question").hasAttribute("data-live")).toBe(true)
  fireEvent.click(within(form("First question")).getByRole("button", { name: /SQLite/ }))
  expect(head("First question")).toBe("2 of 3Extras")
  fireEvent.click(within(form("First question")).getByRole("checkbox", { name: /Docs/ }))

  // The second question is live, and holds its own form from its start.
  fireEvent.click(within(message("Second question")).getByText("Second question"))
  expect(message("Second question").hasAttribute("data-live")).toBe(true)
  expect(message("First question").hasAttribute("data-live")).toBe(false)
  expect(head("Second question")).toBe("1 of 3Database")

  // The first stays where it was, with its answers, and comes back live so.
  expect(head("First question")).toBe("2 of 3Extras")
  fireEvent.click(within(message("First question")).getByText("First question"))
  expect(message("First question").hasAttribute("data-live")).toBe(true)
  expect(head("First question")).toBe("2 of 3Extras")
  expect(
    within(form("First question"))
      .getByRole("checkbox", { name: /Docs/ })
      .getAttribute("aria-checked"),
  ).toBe("true")
  expect(posts).toEqual([])
})
