// @vitest-environment jsdom

import { act, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import type { ComponentProps } from "react"
import { beforeEach, expect, it, vi } from "vitest"

import { qk, type SessionRowDto } from "@/api"
import type { TokenFigure } from "@/components/token-figure"
import { dispatchDomainEvent, invalidateEverything } from "@/events/dispatch"
import { useSettingsStore } from "@/stores/settings"
import { aSession, aSessionList, aSessionPage, aTask, aTokenUsage } from "@/test/fixtures"
import { daemonFetch, errorResponse, jsonResponse, renderScreen } from "@/test/harness"
import { LOCAL } from "@/test/hosts"
import { TestPageHeader } from "@/test/page-header"
import { openRowMenu } from "@/test/row-menu"

import { SessionsPage } from "./sessions-page"

const AGENT_A = "claude-agent-acp:claude-sonnet-5"
const AGENT_B = "codex-acp:gpt-6"

const BUILD = aSession({
  id: "01JSESS0000000000000000001",
  task_id: "01JTASK0000000000000000001",
  model: AGENT_A,
  worktree_path: "/work/alpha/build",
  last_activity_at: "2026-11-10T12:00:00Z",
  usage: aTokenUsage({ cost_usd: 1.42, cost_estimated: true }),
})
const DOCS = aSession({
  id: "01JSESS0000000000000000002",
  task_id: "01JTASK0000000000000000002",
  model: AGENT_B,
  worktree_path: "/work/beta/docs",
  last_activity_at: "2026-11-01T12:00:00Z",
})

/** The usage each drawn row was given, one entry for each time a row was drawn. */
const drawn = vi.hoisted(() => [] as unknown[])
vi.mock("@/components/token-figure", async (original) => {
  const real = await original<{ TokenFigure: typeof TokenFigure }>()
  return {
    ...real,
    TokenFigure: (props: ComponentProps<typeof TokenFigure>) => {
      drawn.push(props.usage)
      return real.TokenFigure(props)
    },
  }
})

const TASKS = [
  aTask({ id: BUILD.task_id ?? "", title: "Build the parser" }),
  aTask({ id: DOCS.task_id ?? "", title: "Write the docs" }),
]

/** Answers `GET /v1/sessions` with `sessions`, and keeps the query of each request. */
function stubSessions(sessions: (query: URLSearchParams) => Response | Promise<Response>) {
  const asked: URLSearchParams[] = []
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(input, init)
    const { pathname, searchParams } = new URL(request.url)
    if (pathname === "/v1/tasks") return jsonResponse(TASKS)
    if (pathname !== "/v1/sessions") return jsonResponse([])
    asked.push(searchParams)
    return sessions(searchParams)
  })
  return asked
}

/** `count` sessions, the newest first, named by their place: "Session 0" is the newest. */
function manySessions(count: number): SessionRowDto[] {
  return Array.from({ length: count }, (_, index) => ({
    ...aSession({
      id: `01JMANY${String(index).padStart(19, "0")}`,
      task_id: null,
      last_activity_at: new Date(Date.UTC(2026, 10, 10) - index * 60_000).toISOString(),
    }),
    title: `Session ${index}`,
  }))
}

/** One page of `sessions`, cut as the daemon cuts it. The cursor is a place in the list. */
function pageOf(sessions: SessionRowDto[], query: URLSearchParams): Response {
  const start = Number(query.get("cursor") ?? 0)
  const end = start + Number(query.get("limit"))
  return jsonResponse(
    aSessionPage(sessions.slice(start, end), {
      total: sessions.length,
      next_cursor: end < sessions.length ? String(end) : null,
    }),
  )
}

const rowNames = () =>
  screen
    .getAllByRole("row")
    .map((row) => row.getAttribute("aria-label"))
    .filter((name) => name !== null)

beforeEach(() => {
  localStorage.clear()
  useSettingsStore.setState({
    sessionStatusFilter: "",
    sessionSeatFilter: "",
    sessionTreeFilter: "",
    sessionTaskFilter: "",
  })
  stubSessions(() => jsonResponse(aSessionPage([BUILD, DOCS])))
})

it("lists every Ariadne session when no filter is set", async () => {
  renderScreen(<SessionsPage />, { route: "/sessions" })
  await screen.findByText("2 of 2 sessions")
  expect(rowNames()).toEqual(["Build the parser", "Write the docs"])
})

it("shows the cost beside the tokens of a session, and no figure for an empty one", async () => {
  renderScreen(<SessionsPage />, { route: "/sessions" })
  const build = await screen.findByRole("row", { name: "Build the parser" })
  expect(within(build).getByText("~$1.42")).toBeTruthy()
  expect(build.textContent).toContain("out, estimated cost ~$1.42")
  const docs = screen.getByRole("row", { name: "Write the docs" })
  expect(docs.textContent).not.toContain("$")
  expect(docs.textContent).not.toContain("cost")
})

const EVERY = { all: "true", limit: "50" }

it.each([
  ["no filter", "", EVERY],
  ["a status", "status=failed", { ...EVERY, status: "failed" }],
  // Without `all`, the daemon lists the live sessions, and a bound lifts its default week.
  ["the live sessions", "status=live", { limit: "50", since: "1970-01-01T00:00:00Z" }],
  [
    "the live sessions since a day",
    "status=live&since=2026-11-05",
    { limit: "50", since: "2026-11-05T00:00:00Z" },
  ],
  [
    "the live sessions until a day",
    "status=live&until=2026-11-05",
    { limit: "50", until: "2026-11-05T23:59:59.999999999Z" },
  ],
  ["the sessions that need attention", "status=attention", { ...EVERY, attention: "true" }],
  ["a seat", "seat=orchestrator", { ...EVERY, seat: "orchestrator" }],
  ["a task with its subtasks", "tree=t1", { ...EVERY, tree: "t1" }],
  ["a task", "task=t1", { ...EVERY, task: "t1" }],
  ["an agent", "agent=codex-acp", { ...EVERY, agent: "codex-acp" }],
  ["a directory", "dir=/work/alpha", { ...EVERY, dir: "/work/alpha" }],
  ["a since day", "since=2026-11-05", { ...EVERY, since: "2026-11-05T00:00:00Z" }],
  ["an until day", "until=2026-11-02", { ...EVERY, until: "2026-11-02T23:59:59.999999999Z" }],
  ["a search", "q=PARSER", { ...EVERY, q: "PARSER" }],
])("asks the daemon for %s, in one request", async (_name, search, query) => {
  const asked = stubSessions(() => jsonResponse(aSessionPage([])))
  renderScreen(<SessionsPage />, { route: `/sessions?${search}` })

  await screen.findByText("0 of 0 sessions")
  expect(asked.map((one) => Object.fromEntries(one))).toEqual([query])
})

it("filters by a task with its subtasks", async () => {
  const user = userEvent.setup({ delay: null })
  const asked = stubSessions((query) =>
    jsonResponse(aSessionPage(query.has("tree") ? [BUILD, DOCS] : [BUILD])),
  )
  const { location } = renderScreen(<SessionsPage />, {
    route: `/sessions?task=${BUILD.task_id}`,
  })
  await screen.findByText("1 of 1 sessions")
  expect(screen.queryByText("with subtasks")).toBeNull()

  await user.click(screen.getByRole("button", { name: "With subtasks" }))
  expect(location.url).toBe(`/sessions?tree=${BUILD.task_id}`)
  await screen.findByText("2 of 2 sessions")
  expect(screen.getByText("with subtasks")).toBeTruthy()

  await user.click(screen.getByRole("button", { name: "With subtasks" }))
  expect(location.url).toBe(`/sessions?task=${BUILD.task_id}`)
  expect(asked.slice(0, 2).map((query) => [query.get("task"), query.get("tree")])).toEqual([
    [BUILD.task_id, null],
    [null, BUILD.task_id],
  ])
})

it("opens on one page of the newest sessions, and counts them against the daemon's total", async () => {
  const sessions = manySessions(120)
  const asked = stubSessions((query) => pageOf(sessions, query))
  renderScreen(<SessionsPage />, { route: "/sessions" })

  await screen.findByText("50 of 120 sessions")
  expect(rowNames()).toEqual(sessions.slice(0, 50).map(({ title }) => title))
  expect(asked).toHaveLength(1)
})

it("reads the next page from the end of the last one, and says that it loads", async () => {
  const sessions = manySessions(120)
  let answer = () => {}
  const asked = stubSessions((query) => {
    if (!query.has("cursor")) return pageOf(sessions, query)
    return new Promise((resolve) => {
      answer = () => resolve(pageOf(sessions, query))
    })
  })
  renderScreen(<SessionsPage />, { route: "/sessions" })

  await userEvent
    .setup({ delay: null })
    .click(await screen.findByRole("button", { name: "Load more sessions" }))
  expect(await screen.findByRole("button", { name: "Loading more sessions…" })).toBeTruthy()
  await waitFor(() => expect(asked).toHaveLength(2))
  await act(async () => answer())

  await screen.findByText("100 of 120 sessions")
  expect(rowNames()).toEqual(sessions.slice(0, 100).map(({ title }) => title))
  expect(asked.map((query) => query.get("cursor"))).toEqual([null, "50"])
})

it("says at the end of the table that a page failed, keeps the rows, and reads it again on Retry", async () => {
  const user = userEvent.setup({ delay: null })
  const sessions = manySessions(120)
  let broken = true
  const asked = stubSessions((query) =>
    broken && query.has("cursor")
      ? errorResponse(500, "internal", "the disk is slow")
      : pageOf(sessions, query),
  )
  const { queryClient } = renderScreen(<SessionsPage />, { route: "/sessions" })
  await user.click(await screen.findByRole("button", { name: "Load more sessions" }))

  const alert = await screen.findByRole("alert")
  expect(alert.textContent).toContain("Could not load more sessions")
  expect(alert.textContent).toContain("the disk is slow")
  expect(
    screen.getByRole("table").compareDocumentPosition(alert) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
  expect(rowNames()).toHaveLength(50)
  expect(screen.queryByRole("button", { name: "Load more sessions" })).toBeNull()

  // An event of a session patches the rows, and does not hide the failure.
  const [first] = sessions
  if (!first) throw new Error("no session")
  act(() =>
    dispatchDomainEvent(queryClient, "local", {
      event: "session_updated",
      data: { ...first, status: "failed" },
    }),
  )
  expect(await screen.findByText("Failed")).toBeTruthy()
  expect(screen.getByRole("alert")).toBeTruthy()

  broken = false
  await user.click(within(screen.getByRole("alert")).getByRole("button", { name: "Retry" }))
  await screen.findByText("100 of 120 sessions")
  expect(screen.queryByRole("alert")).toBeNull()
  // The page that failed alone is read again, not the first one.
  expect(asked.map((query) => query.get("cursor"))).toEqual([null, "50", "50"])
})

it("shows the daemon's error for a relative directory, and not an empty list", async () => {
  stubSessions(() => errorResponse(400, "bad_request", "dir is not an absolute path: alpha"))
  renderScreen(<SessionsPage />, { route: "/sessions?dir=alpha" })

  expect(await screen.findByText(/dir is not an absolute path: alpha/)).toBeTruthy()
  expect(screen.queryByText("No sessions found.")).toBeNull()
})

it("hides the sessions that only wait for the user, and reads past a page with no other", async () => {
  const waiting = manySessions(120).map((session, index) => ({
    ...session,
    attention_reason: index === 110 ? ("agent_error" as const) : ("waiting_user" as const),
  }))
  const asked = stubSessions((query) => pageOf(waiting, query))
  renderScreen(<SessionsPage />, { route: "/sessions?status=attention" })

  await screen.findByText("1 of 120 sessions")
  expect(rowNames()).toEqual(["Session 110"])
  expect(asked.map((query) => query.get("cursor"))).toEqual([null, "50", "100"])
})

it("stops after three more pages that show nothing, and reads on when the reader asks", async () => {
  const waiting = manySessions(1000).map((session) => ({
    ...session,
    attention_reason: "waiting_user" as const,
  }))
  const asked = stubSessions((query) => pageOf(waiting, query))
  renderScreen(<SessionsPage />, { route: "/sessions?status=attention" })

  await screen.findByText("No session to show in the pages read so far.")
  expect(asked.map((query) => query.get("cursor"))).toEqual([null, "50", "100", "150"])
  expect(screen.getByText("0 of 1000 sessions")).toBeTruthy()

  await userEvent
    .setup({ delay: null })
    .click(screen.getByRole("button", { name: "Load more sessions" }))
  await waitFor(() => expect(asked).toHaveLength(8))
  await screen.findByText("No session to show in the pages read so far.")
  expect(asked).toHaveLength(8)
})

it("reads one page after a gap in the stream, whatever was loaded before it", async () => {
  const sessions = manySessions(200)
  const asked = stubSessions((query) => pageOf(sessions, query))
  // Three short pages: each row that jsdom draws costs time.
  const pages = [0, 5, 10].map((start) => sessions.slice(start, start + 5))
  const { queryClient } = renderScreen(<SessionsPage />, {
    route: "/sessions",
    seed: (client) => {
      // The page reads the list once it knows the hosts, and the harness drops
      // an entry that nothing reads.
      client.setQueryData(qk.hosts.list(), [LOCAL])
      client.setQueryData(qk.sessions.pages("local", {}), aSessionList(200, ...pages))
    },
  })
  await screen.findByText("15 of 200 sessions")
  expect(asked).toHaveLength(0)

  act(() => invalidateEverything(queryClient, "local"))

  await screen.findByText("50 of 200 sessions")
  expect(asked.map((query) => query.get("cursor"))).toEqual([null])
})

it("keeps the loaded pages after a kill, and reads no list again", async () => {
  const user = userEvent.setup({ delay: null })
  const sessions = manySessions(120).map((session) => ({ ...session, status: "running" as const }))
  const asked = stubSessions((query) => pageOf(sessions, query))
  renderScreen(<SessionsPage />, { route: "/sessions" })
  await user.click(await screen.findByRole("button", { name: "Load more sessions" }))
  await screen.findByText("100 of 120 sessions")
  const killed = sessions[80]
  if (!killed) throw new Error("no session")
  const pages = daemonFetch.getMockImplementation()
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(input, init)
    if (request.method === "POST") return jsonResponse({ ...killed, status: "exited" })
    return pages?.(input, init) ?? jsonResponse([])
  })

  await user.click((await openRowMenu(killed.id)).getByRole("menuitem", { name: "Kill" }))
  await user.click(await screen.findByRole("button", { name: /^Kill/ }))

  const row = screen.getByRole("row", { name: "Session 80", hidden: true })
  await waitFor(() => expect(row.textContent).toContain("Exited"))
  await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull())
  expect(screen.getByText("100 of 120 sessions")).toBeTruthy()
  expect(asked).toHaveLength(2)
})

it("reads the title of the task of a session that an event added", async () => {
  const { queryClient } = renderScreen(<SessionsPage />, { route: "/sessions" })
  await screen.findByText("2 of 2 sessions")
  const lists = daemonFetch.getMockImplementation()
  const reads: string[] = []
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const { pathname } = new URL(input instanceof Request ? input.url : input)
    if (pathname !== "/v1/tasks/t1") return lists?.(input, init) ?? jsonResponse([])
    reads.push(pathname)
    return jsonResponse(aTask({ id: "t1", title: "Tune the cache" }))
  })

  act(() =>
    dispatchDomainEvent(queryClient, "local", {
      event: "session_created",
      data: aSession({
        id: "01JSESS0000000000000000003",
        task_id: "t1",
        last_activity_at: "2026-11-12T12:00:00Z",
      }),
    }),
  )

  expect(await screen.findByRole("row", { name: "Tune the cache" })).toBeTruthy()
  expect(rowNames()[0]).toBe("Tune the cache")
  expect(reads).toEqual(["/v1/tasks/t1"])
})

it("draws only the row of a session that an event moves", async () => {
  const sessions = manySessions(120)
  const asked = stubSessions((query) => pageOf(sessions, query))
  const { queryClient } = renderScreen(<SessionsPage />, { route: "/sessions" })
  await screen.findByText("50 of 120 sessions")
  const moved = sessions[30]
  if (!moved) throw new Error("no session")
  const usage = aTokenUsage({ input_tokens: 4242 })
  drawn.length = 0

  act(() =>
    dispatchDomainEvent(queryClient, "local", {
      event: "session_updated",
      data: { ...moved, usage, last_activity_at: "2026-11-11T00:00:00Z" },
    }),
  )

  await waitFor(() => expect(rowNames()[0]).toBe("Session 30"))
  expect(new Set(drawn)).toEqual(new Set([usage]))
  expect(rowNames()).toHaveLength(50)
  expect(screen.getByText("50 of 120 sessions")).toBeTruthy()
  expect(asked).toHaveLength(1)
})

it("reads the task of a row's menu only once the menu opens", async () => {
  const { queryClient } = renderScreen(<SessionsPage />, { route: "/sessions" })
  await screen.findByRole("row", { name: "Build the parser" })
  const read = () =>
    queryClient.getQueryCache().find({ queryKey: qk.tasks.detail("local", BUILD.task_id ?? "") })
  expect(read()).toBeUndefined()

  await openRowMenu(BUILD.id)
  expect(read()).toBeDefined()
})

it("starts no session of its own", async () => {
  renderScreen(<SessionsPage />, { route: "/sessions" })
  await screen.findByText("2 of 2 sessions")
  expect(screen.queryByRole("button", { name: /new session/i })).toBeNull()
})

it("places the Sessions search, filters, clear button and count in the header", async () => {
  const titled = [
    { ...BUILD, title: "Build the parser" },
    { ...DOCS, title: "Write the docs" },
  ]
  stubSessions((query) =>
    jsonResponse(
      aSessionPage(
        titled.filter(({ title }) => title.toLowerCase().includes(query.get("q") ?? "")),
      ),
    ),
  )
  renderScreen(
    <TestPageHeader>
      <SessionsPage />
    </TestPageHeader>,
    { route: "/sessions?q=build" },
  )

  const header = within(screen.getByRole("banner"))
  expect(header.getByRole("textbox", { name: "Search titles" })).toHaveProperty("value", "build")
  for (const name of ["agent", "status", "seat", "directory", "activity"]) {
    expect(header.getByRole("button", { name: `Filter by ${name}` })).toBeTruthy()
  }
  expect(header.getByRole("button", { name: "Clear filters" })).toBeTruthy()
  expect(header.getByLabelText("Loading session count")).toBeTruthy()
  expect(await header.findByText("1 of 1 sessions")).toBeTruthy()
  expect(rowNames()).toEqual(["Build the parser"])
})
