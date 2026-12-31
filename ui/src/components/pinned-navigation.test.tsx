// @vitest-environment jsdom

/**
 * The pinned inspector across navigation, in the real shell: the sidebar, the
 * screen under it and the pane the URL names. See desktop-app.
 */

import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { createBrowserRouter, Link, RouterProvider, useLocation } from "react-router-dom"
import { beforeEach, expect, it, vi } from "vitest"

import { AppShell, type PageHandle } from "@/components/app-shell"
import { ForgeIndex, ForgePage } from "@/features/forge/forge-page"
import { PermissionsPage } from "@/features/permissions/permissions-page"
import { SessionsPage } from "@/features/sessions/sessions-page"
import { paths, useTaskPanelTo } from "@/routes/paths"
import { useSettingsStore } from "@/stores/settings"
import { FakeEventSource, stubEventSource } from "@/test/event-source"
import { aGoal, aSession, aSessionPage, aTask, aTaskPage } from "@/test/fixtures"
import { daemonFetch, jsonResponse, renderScreen, startAt } from "@/test/harness"
import { aSnapshot } from "@/test/trajectory"

const GOAL = aGoal({ id: "g1", title: "Pinned goal", status: "active" })
const TASK = aTask({ id: "t1", goal_id: GOAL.id, title: "First task" })
const OTHER = aTask({ id: "t2", goal_id: GOAL.id, title: "Second task" })
const SESSION = aSession({ id: "s1", goal_id: GOAL.id, task_id: TASK.id, status: "idle" })

/** Every `GET /v1/sessions` the app made, as its query string. */
let sessionQueries: URLSearchParams[] = []

beforeEach(() => {
  sessionQueries = []
  localStorage.clear()
  stubEventSource()
  vi.stubGlobal("innerWidth", 1440)
  useSettingsStore.setState({
    panelWidth: 576,
    sidebarCollapsed: false,
    sessionStatusFilter: "",
    sessionSeatFilter: "",
    sessionGoalFilter: "",
    sessionTaskFilter: "",
    sessionGoalHost: "",
    sessionTaskHost: "",
  })
  daemonFetch.mockImplementation((input: Request | string | URL) => {
    const request = input instanceof Request ? input : new Request(String(input))
    const url = new URL(request.url)
    const answer = (body: unknown) => Promise.resolve(jsonResponse(body))
    if (url.pathname === "/v1/hosts") return answer([])
    if (url.pathname === "/v1/goals") return answer([GOAL])
    if (url.pathname === "/v1/goals/g1") return answer(GOAL)
    if (url.pathname === "/v1/tasks/t1") return answer(TASK)
    if (url.pathname === "/v1/tasks/t2") return answer(OTHER)
    if (url.pathname === "/v1/tasks") return answer(aTaskPage([TASK, OTHER]))
    if (url.pathname === "/v1/sessions/s1") return answer(SESSION)
    if (url.pathname === "/v1/sessions") {
      sessionQueries.push(url.searchParams)
      return answer(aSessionPage([SESSION]))
    }
    return new Promise(() => {})
  })
})

/** A board stand-in: a link per row, built the way the board builds them. */
function Board() {
  const { search } = useLocation()
  return (
    <>
      <Link to={paths.goal(GOAL.id)}>Goal line</Link>
      <BoardRow id={TASK.id} title="First row" />
      <BoardRow id={OTHER.id} title="Second row" />
      <p>Board at {search}</p>
    </>
  )
}

function BoardRow({ id, title }: { id: string; title: string }) {
  const to = useTaskPanelTo(id)
  return (
    <Link to={to} replace={to.replace}>
      {title}
    </Link>
  )
}

const STUB_SCREENS = ["repositories", "workflows", "agents", "ai-gateways", "hosts", "dashboards"]

function handle(title: string) {
  return { title } satisfies PageHandle
}

function mount(route: string) {
  startAt(route)
  const router = createBrowserRouter([
    {
      path: "/",
      element: <AppShell />,
      children: [
        { path: "goals", element: <Board />, handle: handle("Goals") },
        { path: "sessions", element: <SessionsPage />, handle: handle("Sessions") },
        { path: "skills", element: <p>Skills screen</p>, handle: handle("Skills") },
        { path: "permissions", element: <PermissionsPage />, handle: handle("Permissions") },
        ...STUB_SCREENS.map((path) => ({ path, element: <p>{path} screen</p> })),
        {
          path: "forge",
          element: <ForgePage />,
          handle: handle("Forge"),
          children: [
            { index: true, element: <ForgeIndex /> },
            { path: "pull-requests", element: <p>Requests tab</p> },
            { path: "issues", element: <p>Issues tab</p> },
          ],
        },
      ],
    },
  ])
  renderScreen(<RouterProvider router={router} />, { route: null })
  const user = userEvent.setup({ delay: null })
  const url = () => `${router.state.location.pathname}${router.state.location.search}`
  return { router, user, url }
}

function pane(): HTMLElement {
  const found = document.querySelector<HTMLElement>('[data-slot="docked-pane"]')
  if (!found) throw new Error("no pane is open")
  return found
}

const noPane = () => document.querySelector('[data-slot="docked-pane"]') === null

function pin() {
  fireEvent.click(within(pane()).getByRole("button", { name: "Pin inspector" }))
}

/** Whether the open pane is pinned beside the screen: no scrim, and width kept for it. */
function expectPinned(node: HTMLElement) {
  expect(pane()).toBe(node)
  expect(node.getAttribute("data-pinned")).toBe("true")
  expect(
    within(node).getByRole("button", { name: "Unpin inspector" }).getAttribute("aria-pressed"),
  ).toBe("true")
  expect(document.querySelector('[data-slot="docked-pane-scrim"]')).toBeNull()
  const overview = screen.getByRole("main", { name: "Overview" })
  expect(overview.parentElement?.parentElement?.parentElement?.style.marginRight).toBe("576px")
}

function sidebar(name: string) {
  const nav = screen.getByRole("navigation", { name: "Main" })
  fireEvent.click(within(nav).getByRole("link", { name }))
}

function close() {
  fireEvent.click(within(pane()).getByRole("button", { name: "Close" }))
}

it("carries a pinned task panel to each screen the sidebar opens, on the same tab", async () => {
  const { url } = mount("/goals?task=t1&tab=history&host=local")
  await screen.findByRole("heading", { name: TASK.title })
  const node = pane()
  const heading = screen.getByRole("heading", { name: TASK.title })
  pin()

  sidebar("Skills")
  expect(url()).toBe("/skills?task=t1&tab=history&host=local")
  expectPinned(node)
  expect(screen.getByRole("heading", { name: TASK.title })).toBe(heading)

  sidebar("Forge")
  await screen.findByText("Requests tab")
  expect(url()).toBe("/forge/pull-requests?task=t1&tab=history&host=local")
  expectPinned(node)

  fireEvent.click(screen.getByRole("tab", { name: "Issues" }))
  await screen.findByText("Issues tab")
  expectPinned(node)

  sidebar("Goals")
  expect(url()).toBe("/goals?task=t1&tab=history&host=local")
  expectPinned(node)
})

it("carries a pinned goal panel to every entry of the sidebar", async () => {
  const { url } = mount("/goals?goal=g1")
  await screen.findByRole("heading", { name: GOAL.title })
  const node = pane()
  pin()
  const nav = screen.getByRole("navigation", { name: "Main" })
  const entries = within(nav)
    .getAllByRole("link")
    .map((link) => link.getAttribute("aria-label") ?? "")
  expect(entries).toHaveLength(11)

  for (const entry of entries) {
    sidebar(entry)
    // Forge's own address redirects onto its first tab.
    if (entry === "Forge") await screen.findByText("Requests tab")
    expectPinned(node)
    expect(url()).toContain(entry === "Sessions" ? "panel_goal=g1" : "goal=g1")
  }
})

it("keeps a console draft and the focus-return target of a pinned session panel", async () => {
  const { router, user, url } = mount("/skills")
  const opener = screen.getByRole("button", { name: "Settings" })
  opener.focus()
  await act(() => router.navigate("/skills?session=s1"))
  const stream = await waitFor(() => {
    const found = FakeEventSource.instances.find((one) => one.url.includes("/trajectory/"))
    if (!found) throw new Error("no console stream")
    return found
  })
  act(() => stream.emit("snapshot", aSnapshot([])))
  const draft = await screen.findByRole("textbox", { name: "Message the agent" })
  fireEvent.change(draft, { target: { value: "Keep my draft" } })
  const node = pane()
  pin()

  await user.click(screen.getByRole("link", { name: "Sessions" }))
  expect(url()).toBe("/sessions?session=s1")
  expectPinned(node)
  expect(screen.getByRole("textbox", { name: "Message the agent" })).toBe(draft)
  expect((draft as HTMLTextAreaElement).value).toBe("Keep my draft")

  await user.click(screen.getByRole("link", { name: "Permissions" }))
  expectPinned(node)
  expect(screen.getByRole("textbox", { name: "Message the agent" })).toBe(draft)

  close()
  await waitFor(() => expect(noPane()).toBe(true))
  await waitFor(() => expect(document.activeElement).toBe(opener))
})

it("keeps a pinned goal panel open on every screen, and keeps it there once unpinned", async () => {
  const { url } = mount("/goals?goal=g1")
  await screen.findByRole("heading", { name: GOAL.title })
  const node = pane()
  pin()

  sidebar("Skills")
  expect(url()).toBe("/skills?goal=g1")
  expectPinned(node)

  fireEvent.click(within(node).getByRole("button", { name: "Unpin inspector" }))
  expect(url()).toBe("/skills?goal=g1")
  expect(pane()).toBe(node)
  expect(document.querySelector('[data-slot="docked-pane-scrim"]')).toBeTruthy()
})

it("shows a carried goal panel on Sessions without filtering the list by it", async () => {
  const { url } = mount("/goals?goal=g1&tab=description")
  await screen.findByRole("heading", { name: GOAL.title })
  const node = pane()
  pin()
  sessionQueries = []

  sidebar("Sessions")
  expect(url()).toBe("/sessions?panel_goal=g1&tab=description")
  expectPinned(node)
  await screen.findByText(/1 of 1 sessions/)
  // The panel asks for the goal's own orchestrator; the list asks for no goal.
  const lists = sessionQueries.filter((query) => query.get("seat") !== "orchestrator")
  expect(lists.length).toBeGreaterThan(0)
  expect(lists.filter((query) => query.has("goal"))).toEqual([])
  expect(screen.queryByRole("button", { name: /Clear the goal filter/ })).toBeNull()

  sidebar("Skills")
  expect(url()).toBe("/skills?goal=g1&tab=description")
  expectPinned(node)
})

it("shows a carried task panel on Sessions beside the filter the screen remembers", async () => {
  useSettingsStore.setState({ sessionGoalFilter: "g9" })
  const { url } = mount("/goals?task=t1")
  await screen.findByRole("heading", { name: TASK.title })
  const node = pane()
  pin()

  sidebar("Sessions")
  expectPinned(node)
  await waitFor(() => expect(url()).toBe("/sessions?panel_task=t1&goal=g9"))
  expectPinned(node)
  await waitFor(() => expect(sessionQueries.some((query) => query.get("goal") === "g9")).toBe(true))
  expect(sessionQueries.filter((query) => query.get("task") === "t1" && query.has("goal"))).toEqual(
    [],
  )

  close()
  await waitFor(() => expect(noPane()).toBe(true))
  expect(url()).toBe("/sessions?goal=g9")
})

it("replaces a carried panel with the session picked from the list, still pinned", async () => {
  const { url } = mount("/goals?goal=g1")
  await screen.findByRole("heading", { name: GOAL.title })
  pin()
  sidebar("Sessions")
  const row = await screen.findByRole("row", { name: TASK.title })

  fireEvent.click(row)
  expect(url()).toBe("/sessions?session=s1")
  await waitFor(() => expect(pane().getAttribute("data-pinned")).toBe("true"))

  close()
  await waitFor(() => expect(noPane()).toBe(true))
  expect(url()).toBe("/sessions")
})

it("keeps the pin from goal to task, back by the breadcrumb, and from row to row", async () => {
  const { user, url } = mount("/goals")
  fireEvent.click(screen.getByRole("link", { name: "Goal line" }))
  await screen.findByRole("heading", { name: GOAL.title })
  pin()
  const pinned = () => expect(pane().getAttribute("data-pinned")).toBe("true")

  // Goal to task, from the goal panel's own task list.
  await user.click(await within(pane()).findByRole("link", { name: new RegExp(OTHER.title) }))
  await screen.findByRole("heading", { name: OTHER.title })
  pinned()

  // The breadcrumb back.
  await user.click(
    await within(screen.getByRole("navigation", { name: "Breadcrumb" })).findByRole("button", {
      name: GOAL.title,
    }),
  )
  await screen.findByRole("heading", { name: GOAL.title })
  pinned()

  // Row to row.
  fireEvent.click(screen.getByRole("link", { name: "First row" }))
  await screen.findByRole("heading", { name: TASK.title })
  pinned()
  fireEvent.click(screen.getByRole("link", { name: "Second row" }))
  await screen.findByRole("heading", { name: OTHER.title })
  pinned()
  fireEvent.click(screen.getByRole("link", { name: "Goal line" }))
  await screen.findByRole("heading", { name: GOAL.title })
  pinned()

  // Close closes the pane outright, not back onto a row it showed before.
  close()
  await waitFor(() => expect(noPane()).toBe(true))
  expect(url()).toBe("/goals")
})

async function openGoalFromBoard() {
  sidebar("Goals")
  fireEvent.click(screen.getByRole("link", { name: "Goal line" }))
  await screen.findByRole("heading", { name: GOAL.title })
}

function unpin() {
  fireEvent.click(within(pane()).getByRole("button", { name: "Unpin inspector" }))
}

it("closes a carried panel in place, and opens the next one pinned", async () => {
  const { url } = mount("/goals")
  await openGoalFromBoard()
  pin()
  sidebar("Skills")

  close()
  await waitFor(() => expect(noPane()).toBe(true))
  expect(url()).toBe("/skills")

  await openGoalFromBoard()
  expectPinned(pane())

  // A pane opened from a list with none open steps back on close, pinned or not.
  close()
  await waitFor(() => expect(noPane()).toBe(true))
  expect(url()).toBe("/goals")
  fireEvent.click(screen.getByRole("link", { name: "First row" }))
  await screen.findByRole("heading", { name: TASK.title })
  expectPinned(pane())
})

it("opens the next pane as an overlay once the user unpins", async () => {
  mount("/goals")
  await openGoalFromBoard()
  pin()
  unpin()
  close()
  await waitFor(() => expect(noPane()).toBe(true))

  await openGoalFromBoard()
  expect(pane().getAttribute("data-pinned")).toBeNull()
  expect(
    within(pane()).getByRole("button", { name: "Pin inspector" }).getAttribute("aria-pressed"),
  ).toBe("false")
})

it("keeps the pin, and its removal, across an app restart", async () => {
  mount("/goals")
  await openGoalFromBoard()
  pin()
  cleanup()

  mount("/goals")
  await openGoalFromBoard()
  expectPinned(pane())
  unpin()
  cleanup()

  mount("/goals")
  await openGoalFromBoard()
  expect(pane().getAttribute("data-pinned")).toBeNull()
})

it("sends a goal link to the board when no pane is open, with the pin on", async () => {
  const { router, url } = mount("/goals")
  await openGoalFromBoard()
  pin()
  close()
  await waitFor(() => expect(noPane()).toBe(true))
  sidebar("Skills")

  await act(() => router.navigate("/skills?goal=g1"))
  await screen.findByRole("heading", { name: GOAL.title })
  expect(url()).toBe("/goals?goal=g1")
  expectPinned(pane())

  // The same on the first screen of a restarted app.
  cleanup()
  const restarted = mount("/skills?goal=g1")
  await screen.findByRole("heading", { name: GOAL.title })
  expect(restarted.url()).toBe("/goals?goal=g1")
  expectPinned(pane())
})

it.each([
  ["task", "t1", TASK.title],
  ["session", "s1", null],
])("sends a goal link followed beside a pinned %s pane to the board", async (kind, id, title) => {
  const { router, url } = mount(`/goals?${kind}=${id}`)
  if (title) await screen.findByRole("heading", { name: title })
  else await waitFor(() => pane())
  pin()
  sidebar("Skills")
  expect(url()).toBe(`/skills?${kind}=${id}`)

  await act(() => router.navigate("/skills?goal=g1"))
  await screen.findByRole("heading", { name: GOAL.title })
  expect(url()).toBe("/goals?goal=g1")
  expectPinned(pane())
})

it("opens the bare screen from a sidebar link with no pane open, with the pin on", async () => {
  const { url } = mount("/goals")
  await openGoalFromBoard()
  pin()
  close()
  await waitFor(() => expect(noPane()).toBe(true))

  sidebar("Skills")
  expect(url()).toBe("/skills")
  expect(noPane()).toBe(true)
  sidebar("Forge")
  await screen.findByText("Requests tab")
  fireEvent.click(screen.getByRole("tab", { name: "Issues" }))
  await screen.findByText("Issues tab")
  expect(url()).toBe("/forge/issues")
  expect(noPane()).toBe(true)
})

it("returns focus to the opener of a pane opened in a narrow window with the pin on", async () => {
  const { router } = mount("/goals")
  await openGoalFromBoard()
  pin()
  close()
  await waitFor(() => expect(noPane()).toBe(true))
  vi.stubGlobal("innerWidth", 1000)
  const opener = screen.getByRole("button", { name: "Settings" })
  opener.focus()

  await act(() => router.navigate("/goals?goal=g1"))
  await screen.findByRole("heading", { name: GOAL.title })
  expect(pane().getAttribute("data-pinned")).toBeNull()
  close()
  await waitFor(() => expect(noPane()).toBe(true))
  await waitFor(() => expect(document.activeElement).toBe(opener))
})

it("still closes a carried panel in place once it is unpinned", async () => {
  const { url } = mount("/goals")
  fireEvent.click(screen.getByRole("link", { name: "Goal line" }))
  await screen.findByRole("heading", { name: GOAL.title })
  pin()
  sidebar("Skills")
  fireEvent.click(within(pane()).getByRole("button", { name: "Unpin inspector" }))

  close()
  await waitFor(() => expect(noPane()).toBe(true))
  expect(url()).toBe("/skills")
})

it("leaves an unpinned panel behind when the sidebar opens another screen", async () => {
  const { url } = mount("/goals?task=t1")
  await screen.findByRole("heading", { name: TASK.title })

  sidebar("Skills")
  expect(url()).toBe("/skills")
  expect(noPane()).toBe(true)
})

it("keeps a carried panel's tab apart from the Permissions screen's tab", async () => {
  const { url } = mount("/goals?goal=g1&tab=description")
  await screen.findByRole("heading", { name: GOAL.title })
  pin()
  sidebar("Permissions")

  fireEvent.click(screen.getByRole("tab", { name: "AI" }))
  expect(url()).toBe("/permissions?goal=g1&tab=description&section=ai")
  expect(
    within(pane()).getByRole("tab", { name: "Description" }).getAttribute("aria-selected"),
  ).toBe("true")
})

it("narrows Sessions by the filter in its own link, opening no panel", async () => {
  mount("/sessions?goal=g1")

  await screen.findByText("1 of 1 sessions")
  expect(sessionQueries.some((query) => query.get("goal") === "g1")).toBe(true)
  expect(noPane()).toBe(true)
})

it("still sends an unpinned goal link followed from another screen to the board", async () => {
  const { url } = mount("/skills?goal=g1")

  await screen.findByRole("heading", { name: GOAL.title })
  expect(url()).toBe("/goals?goal=g1")
})
