// @vitest-environment jsdom

/**
 * The turn console, driven from the daemon's side: the trajectory stream on
 * an `EventSource` stand-in, and the routes it reads and posts to on the
 * fetch stub.
 */

import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { BanIcon, CircleCheckIcon, CircleXIcon, ClockIcon, LoaderCircleIcon } from "lucide-react"
import { afterEach, beforeEach, expect, it, vi } from "vitest"

import type { QuestionDto, StepDto, TrajectorySnapshotDto, TurnDto } from "@/api"
import { shortcutLabel } from "@/lib/shortcuts"
import { drawnColours } from "@/test/colours"
import { FakeEventSource, latestSource, stubEventSource } from "@/test/event-source"
import { aSession, aTokenUsage } from "@/test/fixtures"
import { daemonFetch, errorResponse, renderScreen } from "@/test/harness"
import {
  aMessageStep,
  anErrorStep,
  anId,
  anUpdate,
  aPermissionStep,
  aQuestionStep,
  aSnapshot,
  aToolStep,
  aTurn,
  text,
} from "@/test/trajectory"

import { consoleViewKey, updateViewState } from "../console/console-view-state"
import { SessionDetailView } from "../session-detail-view"
import { TrajectoryConsole } from "./trajectory-console"

const SESSION_ID = "01JSESS0000000000000000001"

type Reply = Response | (() => Response | Promise<Response>)

/** Each request the console made, with its path, query and body. */
const requests: { method: string; path: string; query: URLSearchParams; body: string }[] = []
/** Replies by `METHOD path`, else the open questions, else an empty 204. */
let replies: Record<string, Reply[]> = {}
let listed: QuestionDto[] = []

beforeEach(() => {
  // The console retains its view per session: forget it between tests.
  for (const id of [SESSION_ID, "01JSESS0000000000000000002"]) {
    updateViewState(consoleViewKey("local", "http://127.0.0.1:7676", id), {
      draft: "",
      failed: [],
      scrollTop: 0,
      following: true,
      oldest: undefined,
      anchor: undefined,
      blockFolds: {},
      rowFolds: {},
      runReads: {},
      answering: null,
      permissions: {},
    })
  }
  stubEventSource()
  requests.length = 0
  replies = {}
  listed = []
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(input, init)
    const url = new URL(request.url)
    requests.push({
      method: request.method,
      path: url.pathname,
      query: url.searchParams,
      body: await request.text(),
    })
    const queue = replies[`${request.method} ${url.pathname}`]
    const reply = queue?.shift()
    if (reply) return typeof reply === "function" ? reply() : reply
    if (url.pathname.endsWith("/questions")) return Response.json(listed)
    return new Response(null, { status: 204 })
  })
})

afterEach(() => {
  vi.useRealTimers()
})

function reply(method: string, path: string, ...answers: Reply[]) {
  replies[`${method} /v1/sessions/${SESSION_ID}${path}`] = answers
}

function posts(path: string) {
  return requests.filter(
    (one) => one.method === "POST" && one.path === `/v1/sessions/${SESSION_ID}${path}`,
  )
}

function renderConsole(
  snapshot: TrajectorySnapshotDto,
  status: "running" | "idle" | "exited" = "idle",
) {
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
  return screen.getByRole("textbox", { name: "Message the agent" })
}

function activityLine(turn: TurnDto) {
  const article = transcript().querySelector<HTMLElement>(`[data-turn-id="${turn.id}"]`)
  if (!article) throw new Error(`turn ${turn.id} is not drawn`)
  // The activity line is the turn's first closed disclosure; the count of attention follows it.
  const line = within(article).getAllByRole("button", { expanded: false })[0]
  if (!line) throw new Error(`turn ${turn.id} has no closed activity line`)
  return line
}

it("shows the turn console in the session view, with no parameter", () => {
  const session = aSession({ id: SESSION_ID, status: "idle" })

  renderScreen(<SessionDetailView host="local" session={session} />, {
    route: `/sessions?session=${SESSION_ID}`,
  })

  expect(latestSource().url).toBe(
    `http://127.0.0.1:7676/v1/sessions/${SESSION_ID}/trajectory/stream`,
  )
})

it("keeps the draft and the refused prompts apart for each session", async () => {
  const other = "01JSESS0000000000000000002"
  const user = userEvent.setup({ delay: null })
  const view = renderScreen(<TrajectoryConsole host="local" sessionId={SESSION_ID} status="idle" />)
  act(() => {
    latestSource().succeed()
    latestSource().emit("snapshot", aSnapshot([aTurn()]))
  })
  await user.type(input(), "Only for session A")

  view.rerender(<TrajectoryConsole host="local" sessionId={other} status="idle" />)
  expect((input() as HTMLTextAreaElement).value).toBe("")

  view.rerender(<TrajectoryConsole host="local" sessionId={SESSION_ID} status="idle" />)
  expect((input() as HTMLTextAreaElement).value).toBe("Only for session A")
})

it("draws a turn with no segments as its divider, its prompt, one row that reads its steps, and its answer", () => {
  const turn = aTurn()
  renderConsole(aSnapshot([turn]))

  const article = within(transcript()).getByRole("article")
  expect(article.querySelector("[data-turn-divider]")?.textContent).toMatch(/^\d\d:\d\d· 1m 04s$/)
  within(article).getByText("Fix the bug")
  within(article).getByText("Fixed it")
  const line = within(article).getByRole("button", { expanded: false })
  expect(line.textContent?.trim()).toBe("5 steps")
  expect(within(article).getAllByRole("button")).toHaveLength(1)
  expect(
    [...article.querySelectorAll("[data-item]")].map((one) => one.getAttribute("data-item")),
  ).toEqual([`prompt:${turn.id}`, `answer:${turn.id}`])
})

it("reads the steps of a turn with no segments, and shows them in its runs in their order", async () => {
  const user = userEvent.setup({ delay: null })
  const turn = aTurn({ earlier_steps: 2 })
  const tool = aToolStep(turn.id)
  const thought = {
    type: "thought" as const,
    id: "01THOUGHT00000000000000001",
    turn_id: turn.id,
    lane: "main",
    created_at: "2026-11-14T10:00:02Z",
    content: text("Look at the tests first"),
    streaming: false,
  }
  reply(
    "GET",
    `/trajectory/turns/${turn.id}/steps`,
    Response.json({ steps: [thought, tool], earlier_steps: 0 }),
  )
  renderConsole(aSnapshot([turn]))

  await user.click(activityLine(turn))

  const list = await within(transcript()).findByRole("list", { name: "Steps of the run" })
  const rows = within(list).getAllByRole("button")
  expect(rows.map((row) => row.getAttribute("data-step-id"))).toEqual([thought.id, tool.id])
  within(list).getByRole("button", { name: "completed thought Look at the tests first" })
  within(list).getByRole("button", { name: "completed execute Run the tests npm test 12s" })
  expect(
    within(transcript())
      .getByRole("button", { name: /Ran 1 command/ })
      .getAttribute("aria-expanded"),
  ).toBe("true")
  expect(
    requests.some(
      (one) => one.path === `/v1/sessions/${SESSION_ID}/trajectory/turns/${turn.id}/steps`,
    ),
  ).toBe(true)
})

it("keeps the running call of a running turn in the fold of its closed run, and streams its text", () => {
  const turn = aTurn({ state: "running", ended_at: null, answer: [] })
  const steps = [1, 2, 3].map((n) => aToolStep(turn.id, { title: `Step ${n}`, subject: null }))
  const message = aMessageStep(turn.id, { content: text("Half") })
  const { source } = renderConsole(aSnapshot([{ ...turn, steps: [...steps, message] }]), "running")

  const handle = within(transcript()).getByRole("button", { name: /Ran 3 commands/ })
  expect(handle.getAttribute("aria-expanded")).toBe("false")
  expect(within(transcript()).queryByText("Step 2")).toBeNull()
  within(transcript()).getByText("Half")

  act(() =>
    source.emit(
      "update",
      anUpdate(2, [
        { op: "text_append", turn_id: turn.id, item_id: message.id, text: " done" },
        {
          op: "item_upsert",
          step: aToolStep(turn.id, {
            title: "Step 4",
            subject: null,
            status: "running",
            ended_at: null,
          }),
        },
      ]),
    ),
  )

  within(transcript()).getByText("Half done")
  expect(within(transcript()).queryByText("Step 4")).toBeNull()
  expect(within(transcript()).queryAllByRole("list")).toHaveLength(0)
})

/** A running turn with a call that waits on `permissions`, each under the row of its call. */
/** Open the closed run of the transcript: the reader asks to see its calls. */
function openRun() {
  fireEvent.click(transcript().querySelector("[data-run-handle]") as Element)
}

function renderPermissions(...permissions: ReturnType<typeof aPermissionStep>[]) {
  return renderPermissionsIn(true, ...permissions)
}

function renderPermissionsIn(open: boolean, ...permissions: ReturnType<typeof aPermissionStep>[]) {
  const turn = aTurn({ state: "running", ended_at: null })
  const calls = permissions.map((one) =>
    aToolStep(turn.id, {
      title: one.tool.title,
      subject: one.tool.subject,
      status: "pending",
      ended_at: null,
      tool_call_id: one.tool_call_id,
    }),
  )
  const rendered = renderConsole(
    aSnapshot([{ ...turn, steps: calls, attention: [...permissions].reverse() }]),
    "running",
  )
  // The calls are in the fold of their closed run: the reader opens it.
  if (open) fireEvent.click(transcript().querySelector("[data-run-handle]") as Element)
  return { ...rendered, turn, calls }
}

/** The picker of a pending permission in the transcript. */
function picker(permission: { id: string }) {
  const found = transcript().querySelector<HTMLElement>(`[data-request="${permission.id}"]`)
  if (!found) throw new Error(`permission ${permission.id} has no picker`)
  return found
}

const optionsOf = (permission: { id: string }) =>
  within(picker(permission))
    .getAllByRole("option")
    .map((option) => option.textContent)

it("keeps a pending permission in the fold of its closed run, opens the run from the waiting row, and answers it with its keys from an empty input", async () => {
  const user = userEvent.setup({ delay: null })
  const permission = aPermissionStep(anId())
  const { calls } = renderPermissionsIn(false, permission)

  // The call and its picker are in the fold of the closed run: only the handle and the waiting row show.
  const handle = transcript().querySelector("[data-run-handle]") as HTMLElement
  expect(handle.getAttribute("aria-expanded")).toBe("false")
  expect(transcript().querySelector(`button[data-step-id="${calls[0]?.id}"]`)).toBeNull()
  expect(transcript().querySelector(`[data-request="${permission.id}"]`)).toBeNull()
  await user.click(screen.getByRole("button", { name: "permission waiting" }))
  expect(handle.getAttribute("aria-expanded")).toBe("true")
  // The picker is under the row of its call.
  const block = picker(permission)
  const row = transcript().querySelector(`button[data-step-id="${calls[0]?.id}"]`) as HTMLElement
  expect(row.compareDocumentPosition(block) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
  expect(within(block).getByText("permission").textContent).toBe("◇ permission")
  within(block).getByText("Allow the command?")
  expect(block.querySelector("[data-request-call]")?.textContent).toBe("rm -rf build")
  // A new permission starts on the option that allows once, and a lasting one says so.
  expect(optionsOf(permission)).toEqual([
    "❯1.Allow once",
    "2.Allow always · remembered",
    "3.Reject",
  ])
  // Nothing above the input repeats it.
  expect(screen.queryByRole("region", { name: "Pending permission" })).toBeNull()
  expect(screen.queryByRole("region", { name: "Console dock" })).toBeNull()

  await user.click(input())
  await user.keyboard("{ArrowDown}")
  expect(within(block).getAllByRole("option")[1]?.getAttribute("aria-selected")).toBe("true")
  await user.keyboard("3")
  expect(within(block).getAllByRole("option")[2]?.getAttribute("aria-selected")).toBe("true")
  await user.keyboard("{ArrowUp}{Enter}")

  await waitFor(() => expect(posts("/console/input")).toHaveLength(1))
  expect(JSON.parse(posts("/console/input")[0]?.body ?? "")).toEqual({ text: "always" })
})

it("answers a pending permission with a click on its option", async () => {
  const user = userEvent.setup({ delay: null })
  const permission = aPermissionStep(anId())
  renderPermissions(permission)

  await user.click(within(picker(permission)).getByRole("option", { name: /Reject/ }))

  await waitFor(() => expect(posts("/console/input")).toHaveLength(1))
  expect(JSON.parse(posts("/console/input")[0]?.body ?? "")).toEqual({ text: "reject" })
})

it("picks the option and sends nothing on a click or on Enter while two permissions wait", async () => {
  const user = userEvent.setup({ delay: null })
  const first = aPermissionStep(anId(), { tool: { title: "Bash", subject: "rm -rf a" } })
  const second = aPermissionStep(anId(), { tool: { title: "Bash", subject: "rm -rf b" } })
  renderPermissions(first, second)

  // The oldest is live: it alone marks its pick.
  expect(optionsOf(first)[0]).toBe("❯1.Allow once")
  expect(optionsOf(second)[0]).toBe("1.Allow once")

  await user.click(within(picker(second)).getByRole("option", { name: /Reject/ }))
  // The click made the second live and picked its option.
  expect(optionsOf(second)[2]).toBe("❯3.Reject")
  expect(optionsOf(first)[0]).toBe("1.Allow once")
  await user.click(input())
  await user.keyboard("{Enter}")
  expect(posts("/console/input")).toEqual([])
})

it("answers nothing on a drag that starts on an option", async () => {
  const permission = aPermissionStep(anId())
  renderPermissions(permission)

  const option = within(picker(permission)).getByRole("option", { name: /Reject/ })
  // A press and a release more than 4 px apart.
  fireEvent.pointerDown(option, { clientX: 10, clientY: 10 })
  fireEvent.click(option, { clientX: 60, clientY: 10, detail: 1 })
  // A press and a release that left text selected is a drag too.
  const selection = vi.spyOn(window, "getSelection").mockReturnValue({
    toString: () => "Reject",
  } as Selection)
  fireEvent.pointerDown(option, { clientX: 10, clientY: 10 })
  fireEvent.click(option, { clientX: 10, clientY: 10, detail: 1 })
  selection.mockRestore()

  expect(posts("/console/input")).toEqual([])
  expect(optionsOf(permission)[0]).toBe("❯1.Allow once")
})

it("starts a permission whose every option allows always on no option, and Enter sends nothing", async () => {
  const user = userEvent.setup({ delay: null })
  const permission = aPermissionStep(anId(), {
    options: [
      { id: "always", name: "Allow always", kind: "allow_always" },
      { id: "always-all", name: "Allow always for all", kind: "allow_always" },
    ],
  })
  renderPermissions(permission)

  expect(optionsOf(permission).some((text) => text?.startsWith("❯"))).toBe(false)
  await user.click(input())
  await user.keyboard("{Enter}")
  expect(posts("/console/input")).toEqual([])
  await user.keyboard("{ArrowDown}{Enter}")
  await waitFor(() => expect(posts("/console/input")).toHaveLength(1))
  expect(JSON.parse(posts("/console/input")[0]?.body ?? "")).toEqual({ text: "always" })
})

/** Lay the call of `permission` out under the end of the transcript box, out of view. */
function callOutOfView(permission: { id: string }) {
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (
    this: HTMLElement,
  ) {
    const below = this.closest(`[data-request="${permission.id}"]`) !== null
    const top = below ? 900 : 0
    return {
      top,
      bottom: below ? 920 : 200,
      height: below ? 20 : 200,
      left: 0,
      right: 500,
      width: 500,
      x: 0,
      y: top,
      toJSON() {},
    }
  })
}

it("shows the call of a permission out of view on a click on its option, and answers nothing", async () => {
  const permission = aPermissionStep(anId())
  renderPermissions(permission)
  callOutOfView(permission)

  fireEvent.click(within(picker(permission)).getByRole("option", { name: /Reject/ }))

  // The click picks the option and shows the call: a browser test measures the scroll.
  expect(optionsOf(permission)[2]).toBe("❯3.Reject")
  expect(posts("/console/input")).toEqual([])
})

it("takes the first answer key of a permission out of view to show it, and changes nothing", async () => {
  const user = userEvent.setup({ delay: null })
  const permission = aPermissionStep(anId())
  renderPermissions(permission)
  callOutOfView(permission)

  await user.click(input())
  await user.keyboard("{ArrowDown}")
  await user.keyboard("{Enter}")
  expect(optionsOf(permission)[0]).toBe("❯1.Allow once")
  expect(posts("/console/input")).toEqual([])
})

it("shows a waiting row while the live permission is out of view", async () => {
  const user = userEvent.setup({ delay: null })
  const permission = aPermissionStep(anId())
  renderPermissions(permission)
  expect(screen.queryByRole("button", { name: /permission waiting/ })).toBeNull()

  callOutOfView(permission)
  fireEvent.scroll(transcript())
  const waiting = await screen.findByRole("button", { name: "permission waiting" })
  expect(waiting.textContent).toBe("◇ permission waiting")
  await user.click(waiting)
  expect(posts("/console/input")).toEqual([])
})

it("makes an open question live on a click, and then the input's keys do not answer the permission", async () => {
  const user = userEvent.setup({ delay: null })
  const turn = aTurn({ state: "running", ended_at: null })
  const permission = aPermissionStep(turn.id)
  const call = aToolStep(turn.id, {
    status: "pending",
    ended_at: null,
    tool_call_id: permission.tool_call_id,
  })
  const question = aQuestionStep(turn.id)
  listed = [
    {
      id: question.request_id,
      session_id: SESSION_ID,
      created_at: question.created_at,
      message: "Which database?",
      schema: {
        type: "object",
        properties: { db: { type: "string", title: "Database", enum: ["pg", "sqlite"] } },
      } as never,
    },
  ]
  renderConsole(
    aSnapshot([{ ...turn, steps: [call], attention: [question, permission] }]),
    "running",
  )
  openRun()
  // The permission is live by default: the question holds its form, and is not live.
  const message = within(transcript()).getByRole("region", { name: "Question message" })
  await within(message).findByRole("region", { name: "Question form" })
  const item = message.closest('[data-item^="question:"]') as HTMLElement
  expect(item.hasAttribute("data-live")).toBe(false)
  expect(optionsOf(permission)[0]).toBe("❯1.Allow once")

  await user.click(within(message).getByText("Which database?"))
  expect(item.hasAttribute("data-live")).toBe(true)
  expect(optionsOf(permission)[0]).toBe("1.Allow once")
  await user.click(input())
  await user.keyboard("{Enter}")
  expect(posts("/console/input")).toEqual([])

  // A click on the call of the permission makes it live again.
  await user.click(picker(permission).querySelector("[data-request-call]") as HTMLElement)
  expect(optionsOf(permission)[0]).toBe("❯1.Allow once")
})

it("always shows an open question and each error, holds the question's form in its message, and counts the rest in one row", async () => {
  const user = userEvent.setup({ delay: null })
  const turn = aTurn({ attention_more: 4 })
  const question = aQuestionStep(turn.id)
  const error = anErrorStep(turn.id)
  listed = [
    {
      id: question.request_id,
      session_id: SESSION_ID,
      created_at: question.created_at,
      message: "Which database?",
      schema: {
        type: "object",
        properties: { db: { type: "string", title: "Database", enum: ["pg", "sqlite"] } },
      } as never,
    },
  ]
  reply("GET", `/trajectory/turns/${turn.id}/steps`, Response.json({ steps: [], earlier_steps: 0 }))
  renderConsole(aSnapshot([{ ...turn, attention: [question, error] }]), "running")

  within(transcript()).getByText("The agent crashed")
  const message = within(transcript()).getByRole("region", { name: "Question message" })
  const form = await within(message).findByRole("region", { name: "Question form" })
  within(message).getByText("Which database?")
  expect(screen.queryByRole("region", { name: "Console dock" })).toBeNull()
  await user.click(within(form).getByRole("button", { name: /sqlite/ }))
  await waitFor(() => expect(posts(`/questions/${question.request_id}/answer`)).toHaveLength(1))

  await user.click(within(transcript()).getByRole("button", { name: "4 more need attention" }))
  await waitFor(() =>
    expect(
      requests.some(
        (one) => one.path === `/v1/sessions/${SESSION_ID}/trajectory/turns/${turn.id}/steps`,
      ),
    ).toBe(true),
  )
})

it("sends a prompt as queued, and drops the queued block once a turn holds it", async () => {
  const user = userEvent.setup({ delay: null })
  const { source } = renderConsole(aSnapshot([aTurn()]))

  await user.type(input(), "Add a test{Enter}")

  expect(JSON.parse(posts("/console/input")[0]?.body ?? "")).toEqual({ text: "Add a test" })
  within(transcript()).getByText("queued")
  act(() =>
    source.emit(
      "update",
      anUpdate(2, [
        {
          op: "turn_upsert",
          turn: aTurn({
            state: "running",
            ended_at: null,
            prompt: { brief: null, id: "p", content: text("Add a test"), source: "console" },
          }),
        },
      ]),
    ),
  )
  expect(within(transcript()).queryByText("queued")).toBeNull()
  expect(within(transcript()).getAllByText("Add a test")).toHaveLength(1)
})

it("shows the daemon's queued message to a console that did not send it", () => {
  const session = { ...aSnapshot([]).session, queued: [{ id: "q1", text: "Add a test" }] }
  renderConsole({ ...aSnapshot([aTurn()]), session })

  expect(queuedRows()).toHaveLength(1)
  row("Add a test")
  expect(within(transcript()).queryByText("Add a test")).toBeNull()
})

it("shows a sent prompt once when the daemon queues it", async () => {
  const user = userEvent.setup({ delay: null })
  const { source } = renderConsole(aSnapshot([aTurn()]))
  await user.type(input(), "Add a test{Enter}")

  const session = { ...aSnapshot([]).session, queued: [{ id: "q1", text: "Add a test" }] }
  act(() => source.emit("update", anUpdate(2, [{ op: "session_patch", session }])))

  expect(within(transcript()).queryByText("Add a test")).toBeNull()
  expect(queuedRows()).toHaveLength(1)
  // The daemon's entry is in the prompt history, once.
  fireEvent.keyDown(input(), { key: "ArrowUp" })
  expect(input()).toHaveProperty("value", "Add a test")
  fireEvent.keyDown(input(), { key: "ArrowUp" })
  expect(input()).toHaveProperty("value", "Fix the bug")
})

/** A console on a turn that runs, whose agent takes a message sent now as `sendNow` says. */
function renderRunning(sendNow: "steer" | "interrupt", turn = aTurn({ state: "running" })) {
  const snapshot = aSnapshot([turn])
  snapshot.session.send_now = sendNow
  return { ...renderConsole(snapshot, "running"), turn }
}

/** The menu that the send button opens while a turn runs. */
async function openSendOptions() {
  await userEvent.setup({ delay: null }).click(screen.getByRole("button", { name: "Send options" }))
  return screen.findByRole("menu")
}

function sentBodies() {
  return posts("/console/input").map((one) => JSON.parse(one.body))
}

it.each([
  ["Control", { ctrlKey: true }],
  ["Command", { metaKey: true }],
])("queues on Enter during a turn, and sends now on %s+Enter", async (_name, held) => {
  const user = userEvent.setup({ delay: null })
  renderRunning("steer")

  await user.type(input(), "after this{Enter}")
  fireEvent.change(input(), { target: { value: "use tabs" } })
  fireEvent.keyDown(input(), { key: "Enter", ...held })

  await waitFor(() =>
    expect(sentBodies()).toEqual([{ text: "after this" }, { text: "use tabs", delivery: "now" }]),
  )
  expect(input()).toHaveProperty("value", "")
})

it.each([
  ["steer", "Steer"],
  ["interrupt", "Interrupt and send"],
] as const)(
  "opens the send options during a turn, names send now after %s, and sends now on a click",
  async (sendNow, label) => {
    renderRunning(sendNow)

    fireEvent.change(input(), { target: { value: "use tabs" } })
    const menu = await openSendOptions()
    expect(
      within(menu)
        .getAllByRole("menuitem")
        .map((one) => one.textContent),
    ).toEqual(["QueueEnter", `${label}${shortcutLabel({ key: "Enter" })}`, "Stop the turnEsc"])
    expect(sentBodies()).toEqual([])
    fireEvent.click(within(menu).getByRole("menuitem", { name: label }))

    await waitFor(() => expect(sentBodies()).toEqual([{ text: "use tabs", delivery: "now" }]))
  },
)

it("queues the draft from the send options", async () => {
  renderRunning("steer")

  fireEvent.change(input(), { target: { value: "after this" } })
  fireEvent.click(within(await openSendOptions()).getByRole("menuitem", { name: "Queue" }))

  await waitFor(() => expect(sentBodies()).toEqual([{ text: "after this" }]))
})

it("offers only Send in open send options once the turn ends", async () => {
  const { source } = renderRunning("steer")
  fireEvent.change(input(), { target: { value: "next" } })
  const menu = await openSendOptions()

  act(() => source.emit("snapshot", aSnapshot([aTurn()], { rev: 2 })))

  expect(within(menu).getAllByRole("menuitem")).toHaveLength(1)
  fireEvent.click(within(menu).getByRole("menuitem", { name: "Send" }))
  await waitFor(() => expect(sentBodies()).toEqual([{ text: "next" }]))
})

it("opens no send options of its own when an ended session is live again", async () => {
  const running = aSnapshot([aTurn({ state: "running", ended_at: null })])
  const { source, rerender } = renderConsole(running, "running")
  await openSendOptions()
  const show = (status: "exited" | "idle") =>
    rerender(<TrajectoryConsole host="local" sessionId={SESSION_ID} status={status} />)

  show("exited")
  act(() => source.emit("snapshot", aSnapshot([aTurn()], { rev: 2 })))
  show("idle")

  expect(screen.queryByRole("menu")).toBeNull()
  fireEvent.change(input(), { target: { value: "next" } })
  fireEvent.click(screen.getByRole("button", { name: "Send" }))
  await waitFor(() => expect(sentBodies()).toEqual([{ text: "next" }]))
})

it("shows no send options between turns, and Control+Enter then sends as Enter does", async () => {
  renderConsole(aSnapshot([aTurn()]))

  screen.getByRole("button", { name: "Send" })
  expect(screen.queryByRole("button", { name: "Send options" })).toBeNull()
  fireEvent.change(input(), { target: { value: "next" } })
  fireEvent.keyDown(input(), { key: "Enter", ctrlKey: true })

  await waitFor(() => expect(sentBodies()).toEqual([{ text: "next" }]))
})

it("sends nothing now from an empty draft, and never a queued message again", async () => {
  const user = userEvent.setup({ delay: null })
  renderRunning("steer")

  await user.type(input(), "after this{Enter}")
  fireEvent.keyDown(input(), { key: "Enter", ctrlKey: true })
  const menu = await openSendOptions()
  for (const name of ["Queue", "Steer"])
    expect(within(menu).getByRole("menuitem", { name }).ariaDisabled).toBe("true")
  await user.keyboard("{Escape}")
  // Posts arrive in order: once this one is in, an earlier one would be too.
  await user.type(input(), "last{Enter}")

  await waitFor(() => expect(sentBodies()).toContainEqual({ text: "last" }))
  expect(sentBodies()).toEqual([{ text: "after this" }, { text: "last" }])
})

it("answers a pending permission on Control+Enter as on Enter", async () => {
  const turn = aTurn({ state: "running", ended_at: null })
  const permission = aPermissionStep(turn.id)
  renderRunning("steer", { ...turn, attention: [permission] })

  fireEvent.keyDown(input(), { key: "Enter", ctrlKey: true })

  await waitFor(() => expect(sentBodies()).toEqual([{ text: "allow" }]))
})

it("shows a steered message as the user's where the agent took it, and drops its queued block", () => {
  const turn = aTurn({ state: "running", ended_at: null, answer: [] })
  const before = aMessageStep(turn.id, { content: text("Working."), streaming: false })
  const { source } = renderRunning("steer", {
    ...turn,
    steps: [before],
    segments: [{ type: "message", id: before.id }],
  })

  fireEvent.change(input(), { target: { value: "use tabs" } })
  fireEvent.keyDown(input(), { key: "Enter", ctrlKey: true })
  within(transcript()).getByText("queued")

  const steered = aMessageStep(turn.id, {
    content: text("use tabs"),
    source: "console",
    streaming: false,
  })
  const after = aMessageStep(turn.id, { content: text("Tabs it is."), streaming: false })
  act(() =>
    source.emit(
      "update",
      anUpdate(2, [
        { op: "item_upsert", step: steered },
        { op: "item_upsert", step: after },
        {
          op: "turn_upsert",
          turn: {
            ...turn,
            segments: [before, steered, after].map((one) => ({ type: "message", id: one.id })),
          },
        },
      ]),
    ),
  )

  expect(within(transcript()).queryByText("queued")).toBeNull()
  expect(
    within(transcript())
      .getAllByRole("region", { name: /message$/ })
      .slice(1)
      .map((one) => [one.getAttribute("aria-label"), one.textContent]),
  ).toEqual([
    ["Assistant message", "Working."],
    ["User message", "use tabs"],
    ["Assistant message", "Tabs it is."],
  ])
  // Up in the empty box brings it back, as each prompt typed here.
  fireEvent.keyDown(input(), { key: "ArrowUp" })
  expect(input()).toHaveProperty("value", "use tabs")
})

it("recalls each prompt once after one sent now overtakes a queued one", async () => {
  const user = userEvent.setup({ delay: null })
  const { source, turn } = renderRunning("steer", aTurn({ state: "running", ended_at: null }))

  await user.type(input(), "after this{Enter}")
  fireEvent.change(input(), { target: { value: "use tabs" } })
  fireEvent.keyDown(input(), { key: "Enter", ctrlKey: true })
  const steered = aMessageStep(turn.id, { content: text("use tabs"), source: "console" })
  const prompt = { brief: null, id: "p", content: text("after this"), source: "console" }
  act(() =>
    source.emit(
      "update",
      anUpdate(2, [
        { op: "item_upsert", step: steered },
        { op: "turn_upsert", turn: aTurn({ prompt }) },
      ]),
    ),
  )

  const recalled = [1, 2, 3, 4].map(() => {
    fireEvent.keyDown(input(), { key: "ArrowUp" })
    return (input() as HTMLTextAreaElement).value
  })
  expect(recalled).toEqual(["after this", "use tabs", "Fix the bug", "Fix the bug"])
})

it("keeps the queued block of a message sent now until its own echo, not an older one", () => {
  const turn = aTurn({ state: "running", ended_at: null, answer: [] })
  const earlier = aMessageStep(turn.id, { content: text("go on"), source: "console" })
  const { source } = renderRunning("steer", {
    ...turn,
    steps: [earlier],
    segments: [{ type: "message", id: earlier.id }],
  })

  fireEvent.change(input(), { target: { value: "go on" } })
  fireEvent.keyDown(input(), { key: "Enter", ctrlKey: true })
  const other = aMessageStep(turn.id, { content: text("Working.") })
  act(() => source.emit("update", anUpdate(2, [{ op: "item_upsert", step: other }])))

  within(transcript()).getByText("queued")

  const echo = aMessageStep(turn.id, { content: text("go on"), source: "console" })
  act(() => source.emit("update", anUpdate(3, [{ op: "item_upsert", step: echo }])))

  expect(within(transcript()).queryByText("queued")).toBeNull()
})

it("completes a suggested command on Control+Enter during a turn, as on Enter, and sends nothing", async () => {
  const snapshot = aSnapshot([aTurn({ state: "running" })])
  snapshot.session.commands = [{ name: "review", description: "Review the change" }]
  renderConsole(snapshot, "running")

  fireEvent.change(input(), { target: { value: "/rev", selectionStart: 4 } })
  screen.getByRole("listbox", { name: "Slash commands" })
  fireEvent.keyDown(input(), { key: "Enter", ctrlKey: true })

  expect(input()).toHaveProperty("value", "/review ")
  // Posts arrive in order: once this one is in, an earlier one would be too.
  fireEvent.keyDown(input(), { key: "Enter" })
  await waitFor(() => expect(sentBodies()).toContainEqual({ text: "/review " }))
  expect(sentBodies()).toEqual([{ text: "/review " }])
})

it("queues the Retry of a refused message that was sent now", async () => {
  reply("POST", "/console/input", errorResponse(409, "conflict", "the agent is busy"))
  renderRunning("steer")

  fireEvent.change(input(), { target: { value: "use tabs" } })
  fireEvent.keyDown(input(), { key: "Enter", ctrlKey: true })
  fireEvent.click(await screen.findByRole("button", { name: "Retry" }))

  await waitFor(() =>
    expect(sentBodies()).toEqual([{ text: "use tabs", delivery: "now" }, { text: "use tabs" }]),
  )
})

it("leaves a steered message with no text out of the prompt history", () => {
  const turn = aTurn()
  const empty = aMessageStep(turn.id, { content: [], source: "console" })
  renderConsole(aSnapshot([{ ...turn, steps: [empty] }]))

  fireEvent.keyDown(input(), { key: "ArrowUp" })

  expect(input()).toHaveProperty("value", "Fix the bug")
})

it("keeps the answer of a turn of no segments that holds a steered message", () => {
  const turn = aTurn()
  const steered = aMessageStep(turn.id, { content: text("use tabs"), source: "console" })
  renderConsole(aSnapshot([{ ...turn, steps: [steered] }]))

  within(transcript()).getByText("Fixed it")
})

it("keeps a refused prompt with Retry and Edit", async () => {
  const user = userEvent.setup({ delay: null })
  const refused = () => errorResponse(409, "busy", "the agent is busy")
  reply("POST", "/console/input", refused, refused)
  renderConsole(aSnapshot([]))

  await user.type(input(), "Try this{Enter}")
  const failed = await within(transcript()).findByRole("alert")
  within(failed).getByText(/the agent is busy/)
  expect(within(transcript()).queryByText("queued")).toBeNull()

  expect(within(failed).getByRole("button", { name: "Retry" }).textContent).toBe("")
  expect(within(failed).getByRole("button", { name: "Edit" }).textContent).toBe("")
  await user.click(within(failed).getByRole("button", { name: "Retry" }))
  await waitFor(() => expect(posts("/console/input")).toHaveLength(2))
  expect(JSON.parse(posts("/console/input")[1]?.body ?? "")).toEqual({ text: "Try this" })

  await user.click(await within(transcript()).findByRole("button", { name: "Edit" }))
  expect(input()).toHaveProperty("value", "Try this")
  expect(document.activeElement).toBe(input())
})

it("cancels a running turn with Stop and with Escape", async () => {
  const user = userEvent.setup({ delay: null })
  renderConsole(aSnapshot([aTurn({ state: "running", ended_at: null })]), "running")

  await user.click(within(await openSendOptions()).getByRole("menuitem", { name: "Stop the turn" }))
  await user.click(input())
  await user.keyboard("{Escape}")

  await waitFor(() => expect(posts("/console/cancel")).toHaveLength(2))
})

it("cancels no turn on Escape while the send options are open", async () => {
  renderRunning("steer")
  await openSendOptions()

  // The keyboard can be in the box for a frame after the menu opens.
  fireEvent.keyDown(input(), { key: "Escape" })

  await waitFor(() => expect(screen.queryByRole("menu")).toBeNull())
  expect(posts("/console/cancel")).toHaveLength(0)
})

it("lists the agent's slash commands from the session state", async () => {
  const user = userEvent.setup({ delay: null })
  const snapshot = aSnapshot([])
  snapshot.session.commands = [
    { name: "review", description: "Review the branch" },
    { name: "plan", description: "Write a plan", hint: "objective" },
  ]
  renderConsole(snapshot)

  await user.type(input(), "/re")
  const list = screen.getByRole("listbox", { name: "Slash commands" })
  expect(
    within(list)
      .getAllByRole("option")
      .map((one) => one.textContent),
  ).toEqual(["/reviewReview the branch"])
  await user.keyboard("{Enter}")
  expect(input()).toHaveProperty("value", "/review ")
})

/** The scroll box of the turns, sized and placed by the test. */
function sizeLog(log: HTMLElement, state: { height: () => number; top: number }) {
  Object.defineProperty(log, "scrollHeight", { configurable: true, get: state.height })
  Object.defineProperty(log, "clientHeight", { configurable: true, get: () => 200 })
  Object.defineProperty(log, "scrollTop", {
    configurable: true,
    get: () => state.top,
    set: (value: number) => {
      state.top = value
    },
  })
}

it("loads older turns at the top", async () => {
  // Made oldest first: each id sorts after the ones made before it.
  const older = aTurn({ answer: text("older answer") })
  const newest = aTurn({ answer: text("newest answer") })
  reply("GET", "/trajectory", Response.json(aSnapshot([older], { rev: 0, has_older: false })))
  renderConsole(aSnapshot([newest], { has_older: true }))
  const state = {
    height: () => (screen.queryByText("older answer") ? 1400 : 1000),
    top: 300,
  }
  sizeLog(transcript(), state)
  fireEvent.scroll(transcript())

  // The reader's wheel turn up leaves the follow, and the box reaches the top.
  fireEvent.wheel(transcript(), { deltaY: -300 })
  state.top = 0
  fireEvent.scroll(transcript())

  await within(transcript()).findByText("older answer")
  const read = requests.find((one) => one.path === `/v1/sessions/${SESSION_ID}/trajectory`)
  expect(read?.query.get("before")).toBe(newest.id)
  const turns = within(transcript()).getAllByRole("article")
  expect(turns.map((one) => one.dataset.turnId)).toEqual([older.id, newest.id])
})

it("reads older turns from the history it holds, not from an old turn the stream brought", async () => {
  // Made oldest first: each id sorts after the ones made before it.
  const old = aTurn({ answer: text("old answer") })
  const between = aTurn({ answer: text("between answer") })
  const newest = aTurn({ answer: text("newest answer") })
  reply("GET", "/trajectory", Response.json(aSnapshot([between], { rev: 0, has_older: true })))
  const { source } = renderConsole(aSnapshot([newest], { has_older: true }))
  const state = { height: () => 1000, top: 300 }
  sizeLog(transcript(), state)
  fireEvent.scroll(transcript())

  act(() => source.emit("update", anUpdate(2, [{ op: "turn_upsert", turn: old }])))
  expect(within(transcript()).queryByText("old answer")).toBeNull()

  fireEvent.wheel(transcript(), { deltaY: -300 })
  state.top = 0
  fireEvent.scroll(transcript())

  await within(transcript()).findByText("between answer")
  const read = requests.find((one) => one.path === `/v1/sessions/${SESSION_ID}/trajectory`)
  expect(read?.query.get("before")).toBe(newest.id)
  expect(within(transcript()).queryByText("old answer")).toBeNull()
})

it("replaces the state on a reconnect and shows no item two times", () => {
  const turn = aTurn({ answer: text("only once") })
  const { source } = renderConsole(aSnapshot([turn]))
  vi.useFakeTimers()

  act(() => source.emit("resync", { missed: 3 }))
  screen.getByText(/reconnecting/)
  act(() => vi.advanceTimersByTime(500))
  expect(FakeEventSource.instances).toHaveLength(2)
  act(() => {
    latestSource().succeed()
    latestSource().emit("snapshot", aSnapshot([turn], { rev: 9 }))
  })

  expect(within(transcript()).getAllByText("only once")).toHaveLength(1)
  expect(within(transcript()).getAllByRole("article")).toHaveLength(1)
  screen.getByText("Live")
})

it("shows the session's status and the running turn in the status row, and no token totals", () => {
  const snapshot = aSnapshot([aTurn({ state: "running", ended_at: null })])
  snapshot.session.status = "running"
  snapshot.session.usage = aTokenUsage({
    input_tokens: 1200,
    output_tokens: 340,
    cached_input_tokens: 0,
  })
  renderConsole(snapshot, "running")

  const row = screen.getByRole("region", { name: "Session status" })
  within(row).getByText("thinking")
  expect(within(row).queryByLabelText(/^Tokens/)).toBeNull()
})

it("takes the state word and the busy state from the trajectory once its snapshot came", () => {
  // The session row says running; the trajectory says idle and names no turn.
  const snapshot = aSnapshot([aTurn()])
  snapshot.session.status = "idle"
  renderConsole(snapshot, "running")

  const row = screen.getByRole("region", { name: "Session status" })
  expect((row.querySelector("[data-row=state]") as HTMLElement).textContent).toBe("idle")
  expect(within(row).queryByText("thinking")).toBeNull()
  expect(screen.queryByRole("button", { name: "Send options" })).toBeNull()
})

it("shows a turn activity and Stop while running_turn_id names a turn, whatever the session row says", async () => {
  const snapshot = aSnapshot([aTurn({ state: "running", ended_at: null })])
  snapshot.session.status = "running"
  renderConsole(snapshot, "idle")

  within(screen.getByRole("region", { name: "Session status" })).getByText("thinking")
  within(await openSendOptions()).getByRole("menuitem", { name: "Stop the turn" })
})

it("moves the keyboard to the pane's Close button on ⌘Escape, and closes nothing", async () => {
  const user = userEvent.setup({ delay: null })
  const heard: string[] = []
  renderScreen(
    // biome-ignore lint/a11y/noStaticElementInteractions: the stand-in pane only listens
    <div data-slot="docked-pane" onKeyDown={(event) => heard.push(event.key)}>
      <button type="button" data-pane-control="close">
        Close
      </button>
      <TrajectoryConsole host="local" sessionId={SESSION_ID} status="running" />
    </div>,
  )
  act(() => {
    latestSource().succeed()
    latestSource().emit("snapshot", aSnapshot([aTurn({ state: "running", ended_at: null })]))
  })

  await user.click(input())
  await user.keyboard("{Meta>}{Escape}{/Meta}")

  expect(document.activeElement).toBe(screen.getByRole("button", { name: "Close" }))
  expect(heard).not.toContain("Escape")
  expect(posts("/console/cancel")).toHaveLength(0)
})

it("keeps the steps of a subagent out of its parent's last rows", () => {
  const turn = aTurn({ state: "running", ended_at: null })
  const { source } = renderConsole(
    aSnapshot([{ ...turn, steps: [aToolStep(turn.id, { title: "Parent call" })] }]),
    "running",
  )

  act(() =>
    source.emit(
      "update",
      anUpdate(2, [
        { op: "item_upsert", step: aToolStep(turn.id, { lane: "01CHILD", title: "Child call" }) },
      ]),
    ),
  )

  within(transcript()).getByRole("button", { name: /Ran 1 command/ })
  expect(within(transcript()).queryByText("Child call")).toBeNull()
})

it("draws a pending permission once, under its call in an open run, and not in a closed one", async () => {
  const user = userEvent.setup({ delay: null })
  const turn = aTurn({ state: "running", ended_at: null })
  const permission = aPermissionStep(turn.id, { tool: { title: "Delete the build" } })
  const call = aToolStep(turn.id, {
    title: "Delete the build",
    subject: null,
    status: "pending",
    ended_at: null,
    tool_call_id: permission.tool_call_id,
  })
  renderConsole(
    aSnapshot([{ ...turn, steps: [call, permission], attention: [permission] }]),
    "running",
  )

  expect(transcript().querySelectorAll(`[data-request="${permission.id}"]`)).toHaveLength(0)
  expect(transcript().querySelector(`[data-step-id="${permission.id}"]`)).toBeNull()
  await user.click(within(transcript()).getByRole("button", { name: /Ran 1 command/ }))
  const list = within(transcript()).getByRole("list", { name: "Steps of the run" })
  within(list).getByText("permission")
  expect(transcript().querySelectorAll(`[data-request="${permission.id}"]`)).toHaveLength(1)
  expect(screen.queryByRole("region", { name: "Pending permission" })).toBeNull()
})

it("keeps the attention count as a disclosure once the fold is open", async () => {
  const user = userEvent.setup({ delay: null })
  const turn = aTurn({ attention_more: 2 })
  reply("GET", `/trajectory/turns/${turn.id}/steps`, Response.json({ steps: [], earlier_steps: 0 }))
  renderConsole(aSnapshot([turn]))

  const more = within(transcript()).getByRole("button", { name: "2 more need attention" })
  expect(more.getAttribute("aria-expanded")).toBe("false")
  await user.click(more)

  const open = within(transcript()).getByRole("button", { name: "2 more need attention" })
  expect(open.getAttribute("aria-expanded")).toBe("true")
})

it("says a failed read of the questions, and reads them again on Retry", async () => {
  const user = userEvent.setup({ delay: null })
  const turn = aTurn({ state: "running", ended_at: null })
  const question = aQuestionStep(turn.id)
  // The snapshot reads the questions, and so does the open question it brings.
  const busy = () => errorResponse(500, "internal", "store is busy")
  reply("GET", "/questions", busy, busy)
  listed = [
    {
      id: question.request_id,
      session_id: SESSION_ID,
      created_at: question.created_at,
      message: "Which database?",
      schema: {
        type: "object",
        properties: { db: { type: "string", title: "Database", enum: ["pg", "sqlite"] } },
      } as never,
    },
  ]
  renderConsole(aSnapshot([{ ...turn, attention: [question] }]), "running")

  const alert = await within(transcript()).findByText(/Could not read the open questions/)
  await user.click(within(alert).getByRole("button", { name: "Retry" }))

  const card = await within(transcript()).findByRole("region", { name: "Question form" })
  within(card).getByRole("button", { name: /sqlite/ })
  expect(within(transcript()).queryByText(/Could not read the open questions/)).toBeNull()
})

it("draws every part with the app's tokens, shared cards included, in both themes", async () => {
  const turn = aTurn({ state: "running", ended_at: null, attention_more: 1 })
  const question = aQuestionStep(turn.id)
  const permission = aPermissionStep(turn.id)
  listed = [
    {
      id: question.request_id,
      session_id: SESSION_ID,
      created_at: question.created_at,
      message: "Which database?",
      schema: {
        type: "object",
        properties: { db: { type: "string", title: "Database", enum: ["pg", "sqlite"] } },
      } as never,
    },
  ]
  reply("POST", "/console/input", errorResponse(409, "busy", "the agent is busy"))
  renderConsole(
    aSnapshot([{ ...turn, attention: [question, permission, anErrorStep(turn.id)] }]),
    "running",
  )
  // The permission is live: a click on the question makes it live, and its form shows.
  fireEvent.click(within(transcript()).getByText("Which database?"))
  await within(transcript()).findByRole("region", { name: "Question form" })
  // The parts are drawn by hand: what the claim covers is their colours. The
  // rows of an open fold are this folder's own, which the source scan reads.
  // A refused send, kept from before: no text is sent while the permission waits.
  act(() =>
    updateViewState(consoleViewKey("local", "http://127.0.0.1:7676", SESSION_ID), {
      failed: [
        { id: "queued:old", text: "x", message: "Could not send the prompt: the agent is busy" },
      ],
    }),
  )
  await within(transcript()).findByText(/the agent is busy/)

  const root = document.documentElement
  try {
    for (const dark of [false, true]) {
      root.classList.toggle("dark", dark)
      expect(drawnColours(document.body), dark ? "dark" : "light").toEqual([])
    }
  } finally {
    root.classList.remove("dark")
  }
})

/** Open the fold of a closed turn on the steps the steps route gives. */
async function openFold(turn: TurnDto, steps: StepDto[]) {
  const user = userEvent.setup({ delay: null })
  reply("GET", `/trajectory/turns/${turn.id}/steps`, Response.json({ steps, earlier_steps: 0 }))
  renderConsole(aSnapshot([turn]))
  await user.click(activityLine(turn))
  const list = await within(transcript()).findByRole("list", { name: "Steps of the run" })
  await within(list).findAllByRole("listitem")
  return { user, list }
}

/** The shape of an icon, as its drawn paths. */
function shape(root: Element): string {
  return [...root.querySelectorAll("path, circle, rect, line, polyline")]
    .map((node) => node.outerHTML)
    .join("")
}

/** The rows of a list, its own items alone. */
function rowsOf(list: HTMLElement): HTMLElement[] {
  return within(list)
    .getAllByRole("listitem")
    .filter((item) => item.parentElement === list)
}

it("shows the state and the kind of a step row as icons, with their words as names and tooltips", async () => {
  const turn = aTurn()
  const tool = aToolStep(turn.id, { kind: "execute", status: "failed" })
  const thought = {
    type: "thought" as const,
    id: anId(),
    turn_id: turn.id,
    lane: "main",
    created_at: "2026-11-14T10:00:02Z",
    content: text("Look at the tests first"),
    streaming: false,
  }
  const { user, list } = await openFold(turn, [thought, tool])

  const [thinking, call] = rowsOf(list)
  // The words leave the row, and stay in its accessible name.
  expect(thinking?.textContent?.trim()).toBe("Look at the tests first")
  expect(call?.textContent?.trim()).toBe("Run the tests npm test 12s")
  within(list).getByRole("button", { name: "completed thought Look at the tests first" })
  const row = within(list).getByRole("button", {
    name: "failed execute Run the tests npm test 12s",
  })
  const kind = within(row).getByRole("img", { name: "execute" })
  within(row).getByRole("img", { name: "failed" })

  await user.hover(kind)
  expect(
    (await screen.findByText("execute", { selector: "[data-slot=tooltip-content]" })).textContent,
  ).toBe("execute")
})

it("shows a step state with the icon and the colour the board gives the same state", async () => {
  const turn = aTurn({ state: "running", ended_at: null })
  const states = ["running", "completed", "failed", "cancelled", "pending"] as const
  const steps = states.map((status) => aToolStep(turn.id, { title: status, status }))
  const user = userEvent.setup({ delay: null })
  reply("GET", `/trajectory/turns/${turn.id}/steps`, Response.json({ steps, earlier_steps: 0 }))
  renderConsole(aSnapshot([{ ...turn, steps }]), "running")
  await user.click(activityLine(turn))
  const list = await within(transcript()).findByRole("list", { name: "Steps of the run" })
  await within(list).findAllByRole("listitem")

  // The board's icons and colours of in progress, finished, failed, cancelled and pending.
  const board = [
    [LoaderCircleIcon, "text-status-active"],
    [CircleCheckIcon, "text-status-done"],
    [CircleXIcon, "text-status-danger"],
    [BanIcon, "text-muted-foreground"],
    [ClockIcon, "text-status-pending"],
  ] as const
  for (const [at, status] of states.entries()) {
    const [Icon, tone] = board[at] ?? board[0]
    const icon = within(rowsOf(list)[at] as HTMLElement).getByRole("img", { name: status })
    expect(icon.className).toContain(tone)
    const { container } = render(<Icon />)
    expect(shape(icon)).toBe(shape(container))
  }
})

it("folds consecutive read and search steps into one group row of their subjects", async () => {
  const turn = aTurn()
  const read = aToolStep(turn.id, { kind: "read", title: "Read", subject: "src/a.ts" })
  const search = aToolStep(turn.id, { kind: "search", title: "Search", subject: "TODO" })
  const other = aToolStep(turn.id, { kind: "read", title: "Read", subject: "src/b.ts" })
  const edit = aToolStep(turn.id, { kind: "edit", title: "Edit", subject: "src/c.ts" })
  const alone = aToolStep(turn.id, { kind: "search", title: "Search", subject: "FIXME" })
  const { list } = await openFold(turn, [read, search, other, edit, alone])

  const rows = rowsOf(list)
  // A step of another kind ends the group, and a group of one step is a step row.
  expect(rows.map((row) => row.textContent?.trim())).toEqual([
    "src/a.ts, TODO, src/b.ts",
    "Edit src/c.ts 12s",
    "Search FIXME 12s",
  ])
  const group = within(rows[0] as HTMLElement).getByRole("button", { expanded: false })
  // A group of both kinds names itself; its subjects are cut to the row.
  within(group).getByRole("img", { name: "read and search" })
  expect(group.querySelector("[data-group-subjects]")?.className).toContain("truncate")
  expect(
    within(rows[2] as HTMLElement)
      .getByRole("button")
      .getAttribute("data-step-id"),
  ).toBe(alone.id)
})

it("gives a group of one kind the icon of that kind", async () => {
  const turn = aTurn()
  const steps = ["src/a.ts", "src/b.ts"].map((subject) =>
    aToolStep(turn.id, { kind: "read", title: "Read", subject }),
  )
  const { list } = await openFold(turn, steps)

  const group = within(list).getByRole("button", { expanded: false })
  within(group).getByRole("img", { name: "read" })
})

it("shows a group as running while a step runs, failed if a step failed, and completed otherwise", async () => {
  const turn = aTurn()
  const group = (statuses: ("running" | "failed" | "completed")[]) =>
    statuses.map((status) => aToolStep(turn.id, { kind: "read", subject: status, status }))
  const breaker = () => aToolStep(turn.id, { kind: "execute" })
  const { list } = await openFold(turn, [
    ...group(["failed", "running", "completed"]),
    breaker(),
    ...group(["completed", "failed"]),
    breaker(),
    ...group(["completed", "completed"]),
  ])

  const groups = [...list.querySelectorAll<HTMLElement>("[data-step-group]")]
  expect(groups).toHaveLength(3)
  for (const [at, state] of ["running", "failed", "completed"].entries())
    within(groups[at] as HTMLElement).getByRole("img", { name: state })
})

it("opens a group row to its steps, and each opens its detail", async () => {
  const turn = aTurn()
  const steps = ["src/a.ts", "src/b.ts"].map((subject) =>
    aToolStep(turn.id, { kind: "read", title: "Read", subject }),
  )
  const { user, list } = await openFold(turn, steps)

  const group = within(list).getByRole("button", { expanded: false })
  await user.click(group)
  expect(group.getAttribute("aria-expanded")).toBe("true")
  const inner = within(list).getByRole("list", { name: "Steps of the group" })
  const rows = within(inner).getAllByRole("button")
  expect(rows.map((row) => row.getAttribute("data-step-id"))).toEqual(steps.map((one) => one.id))

  await user.click(rows[0] as HTMLElement)
  expect(rows[0]?.getAttribute("aria-expanded")).toBe("true")
  expect(transcript().querySelector(`[data-step-detail="${steps[0]?.id}"]`)).not.toBeNull()
})

it("shows the subject of an edit row and the lines it added and removed", async () => {
  const turn = aTurn()
  const edit = aToolStep(turn.id, {
    kind: "edit",
    title: "Edit",
    subject: "src/main.rs",
    diff_stat: { files: 1, added: 12, removed: 3 },
  })
  const plain = aToolStep(turn.id, { kind: "edit", title: "Edit", subject: "src/lib.rs" })
  const { list } = await openFold(turn, [edit, plain])

  const [stat, none] = rowsOf(list)
  expect(stat?.textContent?.trim()).toBe("Edit src/main.rs +12 -3 12s")
  expect(within(stat as HTMLElement).getByText("+12").className).toContain("text-diff-add-fg")
  expect(within(stat as HTMLElement).getByText("-3").className).toContain("text-diff-remove-fg")
  expect(none?.textContent?.trim()).toBe("Edit src/lib.rs 12s")
})

const BRIEF_LINES = ["# Resume", "line two", "line three", "line four", "line five", "line six"]

function aDaemonTurn(body: string) {
  return aTurn({
    prompt: {
      brief: null,
      id: anId(),
      content: text(`Seat brief\n\n${body}`),
      text: body,
      source: "daemon",
    },
  })
}

it("highlights untrusted text in a daemon prompt without its seat brief", () => {
  const turn = aDaemonTurn("Fix <<<untrusted>>>the bug<<<end untrusted>>> now")
  renderConsole(aSnapshot([turn]))

  expect(transcript().querySelector("mark")?.textContent).toBe("the bug")
  expect(transcript().textContent).not.toContain("Seat brief")
  expect(transcript().textContent).not.toContain("untrusted")
})

it("shows a daemon prompt whole as Markdown without a fold", () => {
  const turn = aDaemonTurn(BRIEF_LINES.join("\n"))
  renderConsole(aSnapshot([turn]))
  expect(transcript().querySelector("h1")?.textContent).toBe("Resume")
  expect(transcript().textContent).toContain("line six")
  expect(within(transcript()).queryByRole("button", { name: "Show more" })).toBeNull()
})

it("shows a typed prompt whole, and a daemon prompt of 4 lines whole", () => {
  const typed = aTurn({
    prompt: { brief: null, id: anId(), content: text("1\n2\n3\n4\n5\n6"), source: "console" },
  })
  const short = aDaemonTurn("a\nb\nc\nd")
  renderConsole(aSnapshot([typed, short]))

  expect(transcript().textContent).toContain("6")
  expect(within(transcript()).queryByRole("button", { name: "Show more" })).toBeNull()
})

it("shows the first line of a title, and a subject only when the title lacks it", async () => {
  const user = userEvent.setup({ delay: null })
  const turn = aTurn()
  const multi = aToolStep(turn.id, { title: "Run the tests\nwith more words", subject: "npm test" })
  const same = aToolStep(turn.id, { title: "Read src/main.rs", subject: "src/main.rs" })
  const later = aToolStep(turn.id, {
    title: "Run it\nnpm test -- login",
    subject: "npm test -- login",
  })
  // An answered permission whose call shows no row is a row of its own.
  const asked = aPermissionStep(turn.id, {
    state: "answered",
    answer: { option_id: "allow", label: "Allow once", decided_by: "console" },
    tool: { title: "Bash\nmore", subject: "Bash", kind: "execute" },
  })
  reply(
    "GET",
    `/trajectory/turns/${turn.id}/steps`,
    Response.json({ steps: [multi, same, later, asked], earlier_steps: 0 }),
  )
  renderConsole(aSnapshot([turn]))

  await user.click(activityLine(turn))

  const list = await within(transcript()).findByRole("list", { name: "Steps of the run" })
  const rows = within(list).getAllByRole("listitem")
  expect(rows.map((row) => row.textContent?.replace(/\s+/g, " ").trim())).toEqual([
    "Run the tests npm test 12s",
    "Read src/main.rs 12s",
    "Run it 12s",
    "Bash",
  ])
})

it("does not show the message step that is the answer of an open turn", async () => {
  const user = userEvent.setup({ delay: null })
  const turn = aTurn()
  const message = aMessageStep(turn.id, { streaming: false, content: text("Fixed it") })
  const tool = aToolStep(turn.id)
  reply(
    "GET",
    `/trajectory/turns/${turn.id}/steps`,
    Response.json({ steps: [tool, message], earlier_steps: 0 }),
  )
  renderConsole(aSnapshot([{ ...turn, answer_step_id: message.id }]))

  await user.click(activityLine(turn))

  const list = await within(transcript()).findByRole("list", { name: "Steps of the run" })
  expect(list.querySelector(`[data-step-id="${message.id}"]`)).toBeNull()
  expect(list.querySelector(`[data-step-id="${tool.id}"]`)).not.toBeNull()
})

it("gives each item of the transcript one stable key in the DOM, which a stream update keeps", () => {
  const turn = aTurn({
    state: "running",
    ended_at: null,
    answer: [],
    prompt: { id: anId(), brief: "Seat facts", content: text("Fix it"), source: "console" },
  })
  const tool = aToolStep(turn.id)
  const message = aMessageStep(turn.id, { content: text("Looking") })
  const question = aQuestionStep(turn.id)
  const warning = {
    type: "note" as const,
    id: anId(),
    turn_id: turn.id,
    lane: "main",
    created_at: "2026-11-14T10:00:10Z",
    origin: "notice",
    severity: "warning" as const,
    text: "Rate limited",
  }
  const shown = {
    ...turn,
    steps: [tool, message, question],
    attention: [question],
    notices: [warning],
  }
  const { source } = renderConsole(aSnapshot([shown]), "running")
  const keys = () =>
    [...transcript().querySelectorAll("[data-item]")].map((one) => one.getAttribute("data-item"))

  const first = keys()
  expect(first).toEqual([
    `brief:${turn.id}`,
    `prompt:${turn.id}`,
    `run:${tool.id}`,
    // It came at 10:00:10, after the call and before the message.
    `notice:${warning.id}`,
    `message:${message.id}`,
    `question:${question.id}`,
  ])
  expect(new Set(first).size).toBe(first.length)

  act(() =>
    source.emit(
      "update",
      anUpdate(2, [{ op: "text_append", turn_id: turn.id, item_id: message.id, text: " still" }]),
    ),
  )
  expect(keys()).toEqual(first)
})

it("opens and closes nothing on a drag that starts on a head row, and opens it on a click", () => {
  const turn = aTurn({ state: "running", ended_at: null, answer: [] })
  const tool = aToolStep(turn.id)
  renderConsole(aSnapshot([{ ...turn, steps: [tool] }]), "running")
  const head = within(transcript()).getByRole("button", { name: /Ran 1 command/ })

  fireEvent.pointerDown(head, { clientX: 10, clientY: 10 })
  fireEvent.click(head, { clientX: 10, clientY: 30, detail: 1 })
  expect(head.getAttribute("aria-expanded")).toBe("false")
  const selection = vi.spyOn(window, "getSelection").mockReturnValue({
    toString: () => "Ran 1",
  } as Selection)
  fireEvent.pointerDown(head, { clientX: 10, clientY: 10 })
  fireEvent.click(head, { clientX: 10, clientY: 10, detail: 1 })
  selection.mockRestore()
  expect(head.getAttribute("aria-expanded")).toBe("false")

  fireEvent.pointerDown(head, { clientX: 10, clientY: 10 })
  fireEvent.click(head, { clientX: 12, clientY: 11, detail: 1 })
  expect(head.getAttribute("aria-expanded")).toBe("true")
})

it("answers nothing on a drag that leaves an option and comes back to it before the release", async () => {
  const permission = aPermissionStep(anId())
  renderPermissions(permission)

  const option = within(picker(permission)).getByRole("option", { name: /Reject/ })
  fireEvent.pointerDown(option, { clientX: 10, clientY: 10 })
  fireEvent.pointerMove(option, { clientX: 60, clientY: 10 })
  fireEvent.pointerMove(option, { clientX: 10, clientY: 10 })
  fireEvent.click(option, { clientX: 10, clientY: 10, detail: 1 })

  // A click with no move after it sends its own option, and only that one.
  const allow = within(picker(permission)).getByRole("option", { name: /Allow once/ })
  fireEvent.pointerDown(allow, { clientX: 10, clientY: 10 })
  fireEvent.click(allow, { clientX: 10, clientY: 10, detail: 1 })
  await waitFor(() => expect(posts("/console/input")).toHaveLength(1))
  expect(JSON.parse(posts("/console/input")[0]?.body ?? "")).toEqual({ text: "allow" })
})

/**
 * Lay the picker out in a transcript box from 0 to `box` px: the call from
 * `call` px, 20 px high, and each option from `option` px, 20 px high.
 */
function layOutPicker(permission: { id: string }, box: number, call: number, option: number) {
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (
    this: HTMLElement,
  ) {
    const top = this.hasAttribute("data-request-call")
      ? call
      : this.getAttribute("role") === "option" && this.closest(`[data-request="${permission.id}"]`)
        ? option
        : 0
    const height = top === 0 ? box : 20
    return {
      top,
      bottom: top + height,
      height,
      left: 0,
      right: 500,
      width: 500,
      x: 0,
      y: top,
      toJSON() {},
    }
  })
}

it("takes the first key to show a call whose picked option is out of view, and answers nothing", async () => {
  const user = userEvent.setup({ delay: null })
  const permission = aPermissionStep(anId())
  renderPermissions(permission)
  // The call is in view, and the option it picked is under the box.
  layOutPicker(permission, 200, 150, 250)

  await user.click(input())
  await user.keyboard("{Enter}")
  expect(posts("/console/input")).toEqual([])
  expect(optionsOf(permission)[0]).toBe("❯1.Allow once")
})

it("sends nothing on Enter where the box cannot show the call with its picked option, and says so", async () => {
  const user = userEvent.setup({ delay: null })
  const permission = aPermissionStep(anId())
  renderPermissions(permission)
  // The call and its pick are 220 px apart, in a box 200 px high.
  layOutPicker(permission, 200, 0, 200)

  await user.click(input())
  await user.keyboard("{Enter}")
  expect(posts("/console/input")).toEqual([])
  within(picker(permission)).getByText(/does not fit in view with the option you picked/)
  // A click on an option in view still answers.
  vi.restoreAllMocks()
  await user.click(within(picker(permission)).getByRole("option", { name: /Reject/ }))
  await waitFor(() => expect(posts("/console/input")).toHaveLength(1))
})

it("sends no text, and retries no refused send, while a permission waits: the daemon would take it as the answer", async () => {
  const user = userEvent.setup({ delay: null })
  const permission = aPermissionStep(anId())
  act(() =>
    updateViewState(consoleViewKey("local", "http://127.0.0.1:7676", SESSION_ID), {
      failed: [{ id: "queued:old", text: "allow", message: "Could not send the prompt: busy" }],
    }),
  )
  renderPermissions(permission)

  await user.type(input(), "allow")
  await user.keyboard("{Enter}")
  expect((input() as HTMLTextAreaElement).value).toBe("allow")
  await user.click(within(transcript()).getByRole("button", { name: "Retry" }))
  within(transcript()).getByText(/Could not send the prompt: busy/)
  expect(posts("/console/input")).toEqual([])
})

it("sends one answer for a permission until it closes, also across a switch to a question, and answers again after a failed post", async () => {
  const user = userEvent.setup({ delay: null })
  const turn = aTurn({ state: "running", ended_at: null })
  const permission = aPermissionStep(turn.id)
  const call = aToolStep(turn.id, {
    status: "pending",
    ended_at: null,
    tool_call_id: permission.tool_call_id,
  })
  const question = aQuestionStep(turn.id)
  const { source } = renderConsole(
    aSnapshot([{ ...turn, steps: [call], attention: [question, permission] }]),
    "running",
  )
  openRun()
  const reject = () => within(picker(permission)).getByRole("option", { name: /Reject/ })

  await user.click(reject())
  await waitFor(() => expect(posts("/console/input")).toHaveLength(1))
  // The update that closes the permission is late: a question takes the live
  // place, and the permission takes it back with a click on its option.
  await user.click(within(transcript()).getByText("Which database?"))
  await user.click(reject())
  await user.keyboard("{Enter}")

  // The permission closes; a new one answers on its first click, and only then.
  const next = aPermissionStep(turn.id, { tool: { title: "Bash", subject: "rm -rf next" } })
  const nextCall = aToolStep(turn.id, {
    status: "pending",
    ended_at: null,
    tool_call_id: next.tool_call_id,
  })
  act(() =>
    source.emit(
      "update",
      anUpdate(2, [
        { op: "item_upsert", step: nextCall },
        {
          op: "turn_upsert",
          turn: {
            ...turn,
            steps: [call, nextCall],
            attention: [question, next],
          },
        },
      ]),
    ),
  )
  reply("POST", "/console/input", errorResponse(409, "busy", "the agent is busy"))
  await user.click(within(picker(next)).getByRole("option", { name: /Reject/ }))
  await waitFor(() => expect(posts("/console/input")).toHaveLength(2))
  // The post failed: the permission takes an answer again.
  await user.click(within(picker(next)).getByRole("option", { name: /Allow once/ }))
  await waitFor(() => expect(posts("/console/input")).toHaveLength(3))
  expect(posts("/console/input").map((one) => JSON.parse(one.body))).toEqual([
    { text: "reject" },
    { text: "reject" },
    { text: "allow" },
  ])
})

it("sends no second answer for a permission from a pane that Expand or Collapse mounts while its answer is on its way", async () => {
  const user = userEvent.setup({ delay: null })
  const permission = aPermissionStep(anId())
  const { turn, calls } = renderPermissions(permission)
  let release = () => {}
  reply(
    "POST",
    "/console/input",
    () =>
      new Promise<Response>((resolve) => {
        release = () => resolve(new Response(null, { status: 204 }))
      }),
  )
  const snapshot = aSnapshot([{ ...turn, steps: calls, attention: [permission] }])
  const reject = () => within(picker(permission)).getByRole("option", { name: /Reject/ })

  await user.click(reject())
  await waitFor(() => expect(posts("/console/input")).toHaveLength(1))

  // Each mounts a new pane, whose stream still lists the permission as pending.
  await user.click(screen.getByRole("button", { name: "Expand the console" }))
  await screen.findByRole("dialog", { name: "Session console" })
  act(() => {
    latestSource().succeed()
    latestSource().emit("snapshot", snapshot)
  })
  await user.click(reject())
  await user.click(input())
  await user.keyboard("{Enter}")
  await user.click(screen.getByRole("button", { name: "Collapse the console back into the panel" }))
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
  act(() => {
    latestSource().succeed()
    latestSource().emit("snapshot", snapshot)
  })
  await user.click(reject())
  await act(async () => release())

  // The permission closes: a new one answers on its first click, the second post of all.
  const next = aPermissionStep(turn.id, { tool: { title: "Bash", subject: "rm -rf next" } })
  const nextCall = aToolStep(turn.id, {
    status: "pending",
    ended_at: null,
    tool_call_id: next.tool_call_id,
  })
  act(() =>
    latestSource().emit(
      "snapshot",
      aSnapshot([{ ...turn, steps: [...calls, nextCall], attention: [next] }], { rev: 3 }),
    ),
  )
  await user.click(within(picker(next)).getByRole("option", { name: /Reject/ }))
  await waitFor(() => expect(posts("/console/input")).toHaveLength(2))
})

/** A console on a running turn, with the messages of `texts` queued behind it. */
function renderQueue(...texts: string[]) {
  const snapshot = aSnapshot([aTurn({ state: "running", ended_at: null })])
  snapshot.session.queued = texts.map((text, at) => ({ id: `q${at + 1}`, text }))
  return renderConsole(snapshot, "running")
}

function queuedRows() {
  return within(screen.getByRole("list", { name: "Queued messages" })).getAllByRole("listitem")
}

function row(text: string) {
  return screen.getByRole("listitem", { name: `Queued message: ${text}` })
}

function queueRequests() {
  return requests
    .filter((one) => one.path.includes("/console/queue/"))
    .map((one) => [one.method, one.path.split("/console/queue/")[1], one.body])
}

it("lists the queued messages of the session in order over the composer", () => {
  renderQueue("first", "second")

  expect(queuedRows().map((one) => one.getAttribute("aria-label"))).toEqual([
    "Queued message: first",
    "Queued message: second",
  ])
  expect(row("second").compareDocumentPosition(input())).toBe(Node.DOCUMENT_POSITION_FOLLOWING)
})

it("removes, moves and sends a queued message from the keyboard", async () => {
  const user = userEvent.setup({ delay: null })
  renderQueue("first", "second")

  act(() => row("second").focus())
  await user.keyboard("{Alt>}{ArrowUp}{/Alt}")
  await user.keyboard("{Control>}{Enter}{/Control}")
  act(() => row("first").focus())
  await user.keyboard("{Delete}")

  await waitFor(() =>
    expect(queueRequests()).toEqual([
      ["POST", "q2/move", JSON.stringify({ position: 0 })],
      ["POST", "q2/send", ""],
      ["DELETE", "q1", ""],
    ]),
  )
  expect(posts("/console/input")).toEqual([])
})

it("leaves the keyboard in the composer when the queue changes after a move", async () => {
  const user = userEvent.setup({ delay: null })
  const { source } = renderQueue("first", "second")

  act(() => row("first").focus())
  await user.keyboard("{Alt>}{ArrowDown}{/Alt}")
  act(() => input().focus())
  const session = aSnapshot([]).session
  session.queued = [{ id: "q1", text: "first" }]
  act(() => source.emit("update", anUpdate(2, [{ op: "session_patch", session }])))

  expect(document.activeElement).toBe(input())
})

it("takes a queued message back into the composer ahead of the draft", async () => {
  const user = userEvent.setup({ delay: null })
  reply("DELETE", "/console/queue/q1", Response.json({ id: "q1", text: "first" }))
  renderQueue("first")
  await user.type(input(), "draft")

  act(() => row("first").focus())
  await user.keyboard("{Enter}")

  await waitFor(() => expect((input() as HTMLTextAreaElement).value).toBe("first\ndraft"))
  expect(queueRequests()).toEqual([["DELETE", "q1", ""]])
})

it("sends the first queued message on Ctrl+Enter from an empty composer", async () => {
  const user = userEvent.setup({ delay: null })
  renderQueue("first", "second")

  await user.click(input())
  await user.keyboard("{Control>}{Enter}{/Control}")

  await waitFor(() => expect(queueRequests()).toEqual([["POST", "q1/send", ""]]))
  expect(posts("/console/input")).toEqual([])
})

it("sends the draft now on Ctrl+Enter, and leaves the queue as it is", async () => {
  const user = userEvent.setup({ delay: null })
  renderQueue("first")

  await user.type(input(), "stop that{Control>}{Enter}{/Control}")

  await waitFor(() => expect(posts("/console/input")).toHaveLength(1))
  expect(JSON.parse(posts("/console/input")[0]?.body ?? "")).toEqual({
    text: "stop that",
    delivery: "now",
  })
  expect(queueRequests()).toEqual([])
})

it("shows a prompt typed during a turn only where the daemon lists it", async () => {
  const user = userEvent.setup({ delay: null })
  const { source } = renderQueue()

  await user.type(input(), "later{Enter}")
  within(transcript()).getByText("queued")

  const session = aSnapshot([]).session
  session.queued = [{ id: "q1", text: "later" }]
  act(() => source.emit("update", anUpdate(2, [{ op: "session_patch", session }])))
  expect(within(transcript()).queryByText("queued")).toBeNull()
  expect(queuedRows()).toHaveLength(1)
})

it("reads the queue again when a change is refused", async () => {
  const user = userEvent.setup({ delay: null })
  reply("DELETE", "/console/queue/q1", errorResponse(409, "conflict", "it already went out"))
  const after = aSnapshot([])
  after.session.queued = [{ id: "q2", text: "kept" }]
  reply("GET", "/trajectory", Response.json(after))
  renderQueue("gone", "kept")

  await user.click(within(row("gone")).getByRole("button", { name: "Remove" }))

  await waitFor(() => expect(queuedRows()).toHaveLength(1))
  row("kept")
  expect((input() as HTMLTextAreaElement).value).toBe("")
})
