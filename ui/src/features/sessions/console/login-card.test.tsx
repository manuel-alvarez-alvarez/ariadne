// @vitest-environment jsdom

/**
 * The login card of a session that waits for a login (desktop-app, "Login card of the console"),
 * driven from the daemon's side: the trajectory stream and the fetch stub.
 */

import { act, fireEvent, screen, waitFor, within } from "@testing-library/react"
import { afterEach, beforeEach, expect, it, vi } from "vitest"

import { rememberHosts, type TrajectorySnapshotDto } from "@/api"
import { type FakeEventSource, latestSource, stubEventSource } from "@/test/event-source"
import { anAgentEvent } from "@/test/fixtures"
import { daemonFetch, errorResponse, renderScreen } from "@/test/harness"
import { BOX, forgetHosts, LOCAL } from "@/test/hosts"
import { anUpdate, aSnapshot, aTurn } from "@/test/trajectory"

import { TrajectoryConsole } from "../trajectory/trajectory-console"

const SESSION_ID = "01JSESS0000000000000000001"
const COMMAND = "env -- 'AUTH_MODE=interactive' 'agent' '--login'"

const LOGIN: NonNullable<TrajectorySnapshotDto["session"]["login"]> = {
  methods: [
    {
      id: "browser",
      name: "Browser",
      description: "Sign in with your browser",
      kind: "agent",
      command: null,
    },
    { id: "terminal", name: "Terminal", description: null, kind: "terminal", command: COMMAND },
  ],
}

const posts: unknown[] = []
const eventReads: URLSearchParams[] = []
let events: ReturnType<typeof anAgentEvent>[] = []
let loginReply: () => Response

beforeEach(() => {
  stubEventSource()
  posts.length = 0
  eventReads.length = 0
  events = []
  loginReply = () => new Response(null, { status: 204 })
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(input, init)
    const { pathname, searchParams } = new URL(request.url)
    if (pathname === `/v1/sessions/${SESSION_ID}/console/login`) {
      posts.push(JSON.parse(await request.text()))
      return loginReply()
    }
    if (pathname === "/v1/events") {
      eventReads.push(searchParams)
      return Response.json(events)
    }
    return Response.json([])
  })
})

afterEach(() => forgetHosts())

/** A snapshot of a waiting session whose daemon says `sessionHost` runs it. */
function waiting(sessionHost = "builder") {
  const snapshot = aSnapshot([aTurn()])
  return { ...snapshot, session: { ...snapshot.session, login: LOGIN, host: sessionHost } }
}

function renderConsole(snapshot = waiting(), host = "local") {
  const view = renderScreen(
    <TrajectoryConsole host={host} sessionId={SESSION_ID} status="running" />,
  )
  const source: FakeEventSource = latestSource()
  act(() => {
    source.succeed()
    source.emit("snapshot", snapshot)
  })
  return { ...view, source, snapshot }
}

function card() {
  return screen.getByRole("region", { name: "Agent login" })
}

it("shows the login methods of the agent", () => {
  renderConsole()

  within(card()).getByRole("button", { name: "Log in with Browser" })
  within(card()).getByText("Sign in with your browser")
  within(card()).getByText("Terminal")
})

it("sends the login request for the picked agent method", async () => {
  renderConsole()

  fireEvent.click(within(card()).getByRole("button", { name: "Log in with Browser" }))

  await waitFor(() => expect(posts).toEqual([{ method_id: "browser" }]))
})

it("shows the command and the host of a terminal method, copies it, and runs nothing", async () => {
  const writeText = vi.fn(async () => {})
  vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText } })
  renderConsole()

  expect(card().textContent).toContain(COMMAND)
  expect(within(card()).getByRole("img", { name: "builder" })).toBeTruthy()
  expect(within(card()).queryByRole("button", { name: "Log in with Terminal" })).toBeNull()
  fireEvent.click(within(card()).getByRole("button", { name: "Copy command" }))

  await waitFor(() => expect(writeText).toHaveBeenCalledWith(COMMAND))
  expect(posts).toEqual([])
})

it("names the host of a session opened on a named host, which its daemon calls local", () => {
  rememberHosts([LOCAL, BOX])
  renderConsole(waiting("local"), "box")

  expect(within(card()).getByRole("img", { name: "box" })).toBeTruthy()
})

it("sends a null method on retry", async () => {
  renderConsole()

  fireEvent.click(within(card()).getByRole("button", { name: "Retry" }))

  await waitFor(() => expect(posts).toEqual([{ method_id: null }]))
})

it("shows the reason of a failed login and keeps the methods", async () => {
  events = [
    anAgentEvent({
      kind: "session.login_required",
      payload: { reason: "the browser sign-in was declined" },
    }),
  ]
  renderConsole()

  await within(card()).findByText("the browser sign-in was declined")
  within(card()).getByRole("button", { name: "Log in with Browser" })
  // The newest events of this session: the reason is read from the first one.
  expect(Object.fromEntries(eventReads[0] ?? [])).toMatchObject({
    session: SESSION_ID,
    order: "desc",
  })
})

it("shows no reason of a login that is resolved", async () => {
  // Newest first, as `order=desc` answers.
  events = [
    anAgentEvent({ kind: "session.login_resolved", payload: {} }),
    anAgentEvent({ kind: "session.login_required", payload: { reason: "an old refusal" } }),
  ]
  const { queryClient } = renderConsole()

  await waitFor(() => expect(queryClient.isFetching()).toBe(0))

  expect(eventReads).toHaveLength(1)
  expect(screen.queryByText("an old refusal")).toBeNull()
})

it("shows why the daemon refused a login request and keeps the methods", async () => {
  loginReply = () => errorResponse(409, "conflict", "a login attempt is in progress")
  renderConsole()

  fireEvent.click(within(card()).getByRole("button", { name: "Log in with Browser" }))

  expect((await within(card()).findByRole("alert")).textContent).toContain(
    "a login attempt is in progress",
  )
  within(card()).getByRole("button", { name: "Log in with Browser" })
})

it("closes when the session state has no login", () => {
  const { source, snapshot } = renderConsole()
  card()

  act(() => {
    source.emit(
      "update",
      anUpdate(snapshot.rev + 1, [
        { op: "session_patch", session: { ...snapshot.session, login: null } },
      ]),
    )
  })

  expect(screen.queryByRole("region", { name: "Agent login" })).toBeNull()
})
