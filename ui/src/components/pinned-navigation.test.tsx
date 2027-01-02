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
import { useTaskPanelTo } from "@/routes/paths"
import { useSettingsStore } from "@/stores/settings"
import { FakeEventSource, stubEventSource } from "@/test/event-source"
import { aFanOutStep, aSession, aSessionPage, aTask, aTaskPage } from "@/test/fixtures"
import { daemonFetch, jsonResponse, renderScreen, startAt } from "@/test/harness"
import { aSnapshot } from "@/test/trajectory"

/** A task on its fan-out step, whose panel lists the two others. */
const PARENT = aTask({
  id: "t0",
  title: "Pinned task",
  step: "deliver",
  steps: [aFanOutStep()],
  subtasks: [{ step: "deliver", all: 2, done: 0, failed: 0 }],
})
const TASK = aTask({ id: "t1", title: "First task", parent_id: PARENT.id, parent_step: "deliver" })
const OTHER = aTask({
  id: "t2",
  title: "Second task",
  parent_id: PARENT.id,
  parent_step: "deliver",
})
const SESSION = aSession({ id: "s1", task_id: TASK.id, status: "idle" })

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
    sessionTreeFilter: "",
    sessionTaskFilter: "",
    sessionTaskHost: "",
  })
  daemonFetch.mockImplementation((input: Request | string | URL) => {
    const request = input instanceof Request ? input : new Request(String(input))
    const url = new URL(request.url)
    const answer = (body: unknown) => Promise.resolve(jsonResponse(body))
    if (url.pathname === "/v1/hosts") return answer([])
    if (url.pathname === "/v1/tasks/t0") return answer(PARENT)
    if (url.pathname === "/v1/tasks/t1") return answer(TASK)
    if (url.pathname === "/v1/tasks/t2") return answer(OTHER)
    if (url.pathname === "/v1/tasks") {
      const rows = [PARENT, TASK, OTHER]
      const parent = url.searchParams.get("parent")
      return answer(aTaskPage(parent ? rows.filter((row) => row.parent_id === parent) : rows))
    }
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
      <BoardRow id={PARENT.id} title="Parent row" />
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
        { path: "tasks", element: <Board />, handle: handle("Tasks") },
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
  const { url } = mount("/tasks?task=t1&tab=history&host=local")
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

  sidebar("Tasks")
  expect(url()).toBe("/tasks?task=t1&tab=history&host=local")
  expectPinned(node)
})

it("carries a pinned task panel to every entry of the sidebar", async () => {
  const { url } = mount("/tasks?task=t0")
  await screen.findByRole("heading", { name: PARENT.title })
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
    expect(url()).toContain(entry === "Sessions" ? "panel_task=t0" : "task=t0")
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

it("keeps a pinned task panel open on every screen, and keeps it there once unpinned", async () => {
  const { url } = mount("/tasks?task=t0")
  await screen.findByRole("heading", { name: PARENT.title })
  const node = pane()
  pin()

  sidebar("Skills")
  expect(url()).toBe("/skills?task=t0")
  expectPinned(node)

  fireEvent.click(within(node).getByRole("button", { name: "Unpin inspector" }))
  expect(url()).toBe("/skills?task=t0")
  expect(pane()).toBe(node)
  expect(document.querySelector('[data-slot="docked-pane-scrim"]')).toBeTruthy()
})

it("shows a carried task panel on Sessions without filtering the list by it", async () => {
  const { url } = mount("/tasks?task=t0&tab=description")
  await screen.findByRole("heading", { name: PARENT.title })
  const node = pane()
  pin()
  sessionQueries = []

  sidebar("Sessions")
  expect(url()).toBe("/sessions?panel_task=t0&tab=description")
  expectPinned(node)
  await screen.findByText(/1 of 1 sessions/)
  // The panel asks for the sessions of its task; the list asks for no task.
  const lists = sessionQueries.filter((query) => query.has("limit") && !query.has("task"))
  expect(lists.length).toBeGreaterThan(0)
  expect(screen.queryByRole("button", { name: "Show sessions for every task" })).toBeNull()

  sidebar("Skills")
  expect(url()).toBe("/skills?task=t0&tab=description")
  expectPinned(node)
})

it("shows a carried task panel on Sessions beside the filter the screen remembers", async () => {
  useSettingsStore.setState({ sessionTreeFilter: "g9" })
  const { url } = mount("/tasks?task=t1")
  await screen.findByRole("heading", { name: TASK.title })
  const node = pane()
  pin()

  sidebar("Sessions")
  expectPinned(node)
  await waitFor(() => expect(url()).toBe("/sessions?panel_task=t1&tree=g9"))
  expectPinned(node)
  await waitFor(() => expect(sessionQueries.some((query) => query.get("tree") === "g9")).toBe(true))
  expect(sessionQueries.filter((query) => query.get("task") === "t1" && query.has("tree"))).toEqual(
    [],
  )

  close()
  await waitFor(() => expect(noPane()).toBe(true))
  expect(url()).toBe("/sessions?tree=g9")
})

it("replaces a carried panel with the session picked from the list, still pinned", async () => {
  const { url } = mount("/tasks?task=t0")
  await screen.findByRole("heading", { name: PARENT.title })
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

it("keeps the pin from task to subtask, back by the breadcrumb, and from row to row", async () => {
  const { user, url } = mount("/tasks")
  fireEvent.click(screen.getByRole("link", { name: "Parent row" }))
  await screen.findByRole("heading", { name: PARENT.title })
  pin()
  const pinned = () => expect(pane().getAttribute("data-pinned")).toBe("true")

  // Task to subtask, from the list of the panel.
  await user.click(within(pane()).getByRole("tab", { name: "Subtasks" }))
  await user.click(await within(pane()).findByRole("link", { name: new RegExp(OTHER.title) }))
  await screen.findByRole("heading", { name: OTHER.title })
  pinned()

  // The breadcrumb back.
  await user.click(
    await within(screen.getByRole("navigation", { name: "Breadcrumb" })).findByRole("button", {
      name: PARENT.title,
    }),
  )
  await screen.findByRole("heading", { name: PARENT.title })
  pinned()

  // Row to row.
  fireEvent.click(screen.getByRole("link", { name: "First row" }))
  await screen.findByRole("heading", { name: TASK.title })
  pinned()
  fireEvent.click(screen.getByRole("link", { name: "Second row" }))
  await screen.findByRole("heading", { name: OTHER.title })
  pinned()
  fireEvent.click(screen.getByRole("link", { name: "Parent row" }))
  await screen.findByRole("heading", { name: PARENT.title })
  pinned()

  // Close closes the pane outright, not back onto a row it showed before.
  close()
  await waitFor(() => expect(noPane()).toBe(true))
  expect(url()).toBe("/tasks")
})

async function openTaskFromBoard() {
  sidebar("Tasks")
  fireEvent.click(screen.getByRole("link", { name: "Parent row" }))
  await screen.findByRole("heading", { name: PARENT.title })
}

function unpin() {
  fireEvent.click(within(pane()).getByRole("button", { name: "Unpin inspector" }))
}

it("closes a carried panel in place, and opens the next one pinned", async () => {
  const { url } = mount("/tasks")
  await openTaskFromBoard()
  pin()
  sidebar("Skills")

  close()
  await waitFor(() => expect(noPane()).toBe(true))
  expect(url()).toBe("/skills")

  await openTaskFromBoard()
  expectPinned(pane())

  // A pane opened from a list with none open steps back on close, pinned or not.
  close()
  await waitFor(() => expect(noPane()).toBe(true))
  expect(url()).toBe("/tasks")
  fireEvent.click(screen.getByRole("link", { name: "First row" }))
  await screen.findByRole("heading", { name: TASK.title })
  expectPinned(pane())
})

it("opens the next pane as an overlay once the user unpins", async () => {
  mount("/tasks")
  await openTaskFromBoard()
  pin()
  unpin()
  close()
  await waitFor(() => expect(noPane()).toBe(true))

  await openTaskFromBoard()
  expect(pane().getAttribute("data-pinned")).toBeNull()
  expect(
    within(pane()).getByRole("button", { name: "Pin inspector" }).getAttribute("aria-pressed"),
  ).toBe("false")
})

it("keeps the pin, and its removal, across an app restart", async () => {
  mount("/tasks")
  await openTaskFromBoard()
  pin()
  cleanup()

  mount("/tasks")
  await openTaskFromBoard()
  expectPinned(pane())
  unpin()
  cleanup()

  mount("/tasks")
  await openTaskFromBoard()
  expect(pane().getAttribute("data-pinned")).toBeNull()
})

it("opens the bare screen from a sidebar link with no pane open, with the pin on", async () => {
  const { url } = mount("/tasks")
  await openTaskFromBoard()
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
  const { router } = mount("/tasks")
  await openTaskFromBoard()
  pin()
  close()
  await waitFor(() => expect(noPane()).toBe(true))
  vi.stubGlobal("innerWidth", 1000)
  const opener = screen.getByRole("button", { name: "Settings" })
  opener.focus()

  await act(() => router.navigate("/tasks?task=t0"))
  await screen.findByRole("heading", { name: PARENT.title })
  expect(pane().getAttribute("data-pinned")).toBeNull()
  close()
  await waitFor(() => expect(noPane()).toBe(true))
  await waitFor(() => expect(document.activeElement).toBe(opener))
})

it("still closes a carried panel in place once it is unpinned", async () => {
  const { url } = mount("/tasks")
  fireEvent.click(screen.getByRole("link", { name: "Parent row" }))
  await screen.findByRole("heading", { name: PARENT.title })
  pin()
  sidebar("Skills")
  fireEvent.click(within(pane()).getByRole("button", { name: "Unpin inspector" }))

  close()
  await waitFor(() => expect(noPane()).toBe(true))
  expect(url()).toBe("/skills")
})

it("leaves an unpinned panel behind when the sidebar opens another screen", async () => {
  const { url } = mount("/tasks?task=t1")
  await screen.findByRole("heading", { name: TASK.title })

  sidebar("Skills")
  expect(url()).toBe("/skills")
  expect(noPane()).toBe(true)
})

it("keeps a carried panel's tab apart from the Permissions screen's tab", async () => {
  const { url } = mount("/tasks?task=t0&tab=description")
  await screen.findByRole("heading", { name: PARENT.title })
  pin()
  sidebar("Permissions")

  fireEvent.click(screen.getByRole("tab", { name: "AI" }))
  expect(url()).toBe("/permissions?task=t0&tab=description&section=ai")
  expect(
    within(pane()).getByRole("tab", { name: "Description" }).getAttribute("aria-selected"),
  ).toBe("true")
})

it("narrows Sessions by the filter in its own link, opening no panel", async () => {
  mount("/sessions?task=t0")

  await screen.findByText("1 of 1 sessions")
  expect(sessionQueries.some((query) => query.get("task") === "t0")).toBe(true)
  expect(noPane()).toBe(true)
})

it("carries a task to the Sessions screen", async () => {
  const { url } = mount("/tasks?task=t1&tab=history&host=box")
  await waitFor(() => pane())
  const node = pane()
  pin()

  sidebar("Sessions")
  expect(url()).toBe("/sessions?panel_task=t1&tab=history&host=box")
  expectPinned(node)

  sidebar("Tasks")
  expect(url()).toBe("/tasks?task=t1&tab=history&host=box")
  expectPinned(node)
})
