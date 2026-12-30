// @vitest-environment jsdom

/**
 * The Dashboards screen against a stubbed daemon.
 *
 * The screen itself renders no chart: it opens the `ui/dashboard` package in
 * an iframe and leaves the dashboard to it. What is pinned here is the glue —
 * the picker over `GET /v1/dashboards`, the iframe's own query string
 * (`daemon`, `dashboard`, `theme`), the Reset action's confirm flow and its
 * `document_is_default` gate — not anything Perses draws.
 */

import { act, fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import { type DashboardDto, type HostDto, qk } from "@/api"
import { useSettingsStore } from "@/stores/settings"
import { aDashboard } from "@/test/fixtures"
import { daemonFetch, jsonResponse, renderScreen } from "@/test/harness"
import { headerMenuItem } from "@/test/header-menu"
import { BOX, forgetHosts, LOCAL } from "@/test/hosts"
import { DashboardsPage } from "./dashboards"

/**
 * `next-themes` outside its own provider (which this harness never mounts)
 * answers a fixed, empty context, so a test that cares about a theme
 * *change* needs the hook itself under its control.
 */
const mockTheme = vi.hoisted(() => ({ resolvedTheme: "light" as string | undefined }))
vi.mock("next-themes", () => ({
  useTheme: () => ({ resolvedTheme: mockTheme.resolvedTheme, setTheme: vi.fn() }),
}))

const DEFAULT_DASHBOARD: DashboardDto = aDashboard({
  name: "default",
  builtin: true,
  document_is_default: true,
  document: {
    kind: "Dashboard",
    metadata: { name: "default" },
    spec: { display: { name: "Default" } },
  },
})
const CUSTOM: DashboardDto = aDashboard({
  name: "custom",
  builtin: false,
  document_is_default: false,
  updated_at: "2026-01-02T00:00:00Z",
})

/** Every request the screen made, by path. */
let requests: { method: string; path: string }[] = []

/**
 * Every dashboard the stub daemon knows, mutated by create and delete so a
 * list refetch after either — which the Dashboards screen's picker depends on to
 * show the right dashboard — reflects what was just done.
 */
let dashboards: DashboardDto[] = []

/** What `GET /v1/hosts` answers; empty reads as `local` alone. */
let hostRows: HostDto[] = []

afterEach(() => {
  forgetHosts()
  useSettingsStore.setState({ hostFilter: "" })
})

beforeEach(() => {
  requests = []
  hostRows = []
  // `custom` sorts before `default` — the daemon lists dashboards by name —
  // so a test that opens with no `?dashboard=` and still lands on `default`
  // is proof the screen picks the shipped dashboard by name, not by position.
  dashboards = [CUSTOM, DEFAULT_DASHBOARD]
  mockTheme.resolvedTheme = "light"
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(String(input), init)
    const url = new URL(request.url)
    requests.push({ method: request.method, path: url.pathname })
    if (url.pathname === "/v1/hosts") return jsonResponse(hostRows)
    if (request.method === "GET" && url.pathname === "/v1/dashboards") {
      return jsonResponse(dashboards)
    }
    if (url.pathname === "/v1/dashboards/custom/reset") {
      return jsonResponse({ ...CUSTOM, document_is_default: true })
    }
    if (request.method === "POST" && url.pathname === "/v1/dashboards") {
      const body = (await request.json()) as { name: string; document: unknown }
      const created = aDashboard({ name: body.name, builtin: false, document: body.document })
      dashboards = [...dashboards, created]
      return jsonResponse(created, 201)
    }
    const deleteMatch = url.pathname.match(/^\/v1\/dashboards\/([^/]+)$/)
    if (request.method === "DELETE" && deleteMatch) {
      dashboards = dashboards.filter((one) => one.name !== deleteMatch[1])
      return new Response(null, { status: 204 })
    }
    return jsonResponse({})
  })
})

const MENU = "More dashboard actions"

/** Whether the overflow menu holds the action out of reach; closes the menu again. */
async function disabled(name: string): Promise<boolean> {
  const item = await headerMenuItem(MENU, name)
  const off = item.getAttribute("aria-disabled") === "true"
  fireEvent.keyDown(item, { key: "Escape" })
  await waitFor(() => expect(screen.queryByRole("menu")).toBeNull())
  return off
}

describe("DashboardsPage", () => {
  it("keeps the picker and New dashboard inline, and the other actions in one menu", async () => {
    renderScreen(<DashboardsPage />, { route: "/dashboards?dashboard=custom" })
    await screen.findByTitle("custom dashboard")
    expect(screen.getByRole("combobox", { name: "Dashboard" })).toBeDefined()
    expect(
      screen
        .getAllByRole("button")
        .map((button) => button.getAttribute("aria-label") ?? button.textContent),
    ).toEqual(["New dashboard", MENU])
    await headerMenuItem(MENU, "Reset")
    expect(screen.getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Reset",
      "Rename",
      "Delete",
    ])
  })

  it("returns the focus to the menu trigger when a dialog of the menu closes", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<DashboardsPage />, { route: "/dashboards?dashboard=custom" })
    await screen.findByTitle("custom dashboard")
    await user.click(await headerMenuItem(MENU, "Rename"))
    await user.click(await screen.findByRole("button", { name: "Cancel" }))
    await waitFor(() =>
      expect(document.activeElement).toBe(screen.getByRole("button", { name: MENU })),
    )
  })

  it("opens the iframe on the shipped default dashboard when the URL names none, even though custom sorts before it, with the daemon, its name and the theme on its own query string", async () => {
    renderScreen(<DashboardsPage />, { route: "/dashboards" })

    const iframe = (await screen.findByTitle("Default dashboard")) as HTMLIFrameElement
    const src = new URL(iframe.getAttribute("src") ?? "", "http://localhost")
    expect(src.pathname).toBe("/dashboard/")
    expect(src.searchParams.get("daemon")).toBe("http://127.0.0.1:7676")
    expect(src.searchParams.get("dashboard")).toBe("default")
    expect(src.searchParams.get("theme")).toBe("light")
  })

  it("falls back to the first dashboard the list answers with where none is named default", async () => {
    dashboards = [CUSTOM]
    renderScreen(<DashboardsPage />, { route: "/dashboards" })

    expect(await screen.findByTitle("custom dashboard")).toBeDefined()
  })

  it("treats an empty dashboard parameter as naming none, and opens the default dashboard", async () => {
    renderScreen(<DashboardsPage />, { route: "/dashboards?dashboard=" })

    expect(await screen.findByTitle("Default dashboard")).toBeDefined()
  })

  it("opens the dashboard the URL names", async () => {
    renderScreen(<DashboardsPage />, { route: "/dashboards?dashboard=custom" })

    const iframe = (await screen.findByTitle("custom dashboard")) as HTMLIFrameElement
    const src = new URL(iframe.getAttribute("src") ?? "", "http://localhost")
    expect(src.searchParams.get("dashboard")).toBe("custom")
  })

  it("lists display names in the picker, falls back to metadata names, and keeps the id in the iframe", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<DashboardsPage />, { route: "/dashboards" })
    await screen.findByTitle("Default dashboard")

    await user.click(screen.getByRole("combobox", { name: "Dashboard" }))
    expect(await screen.findByRole("option", { name: "Default" })).toBeDefined()
    await user.click(await screen.findByRole("option", { name: "custom" }))

    expect(await screen.findByTitle("custom dashboard")).toBeDefined()
  })

  it("disables Reset on the shipped document, and enables it once something was saved over it", async () => {
    renderScreen(<DashboardsPage />, { route: "/dashboards" })
    await screen.findByTitle("Default dashboard")
    expect(await disabled("Reset")).toBe(true)

    const user = userEvent.setup({ delay: null })
    await user.click(screen.getByRole("combobox", { name: "Dashboard" }))
    await user.click(await screen.findByRole("option", { name: "custom" }))
    await screen.findByTitle("custom dashboard")

    expect(await disabled("Reset")).toBe(false)
  })

  it("asks before it resets a dashboard, then sends the reset", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<DashboardsPage />, { route: "/dashboards?dashboard=custom" })
    await screen.findByTitle("custom dashboard")

    await user.click(await headerMenuItem(MENU, "Reset"))
    const dialog = await screen.findByRole("dialog", { name: "Reset custom?" })
    await user.click(within(dialog).getByRole("button", { name: "Reset" }))

    expect(requests).toContainEqual({ method: "POST", path: "/v1/dashboards/custom/reset" })
  })

  it("uses the selected dashboard's display name in Reset and Delete confirmations", async () => {
    dashboards = [
      DEFAULT_DASHBOARD,
      {
        ...CUSTOM,
        document: {
          kind: "Dashboard",
          metadata: { name: "custom" },
          spec: { display: { name: "On call" } },
        },
      },
    ]
    const user = userEvent.setup({ delay: null })
    renderScreen(<DashboardsPage />, { route: "/dashboards?dashboard=custom" })
    await screen.findByTitle("On call dashboard")

    await user.click(await headerMenuItem(MENU, "Reset"))
    expect(await screen.findByRole("dialog", { name: "Reset On call?" })).toBeDefined()
    await user.click(screen.getByRole("button", { name: "Cancel" }))

    await user.click(await headerMenuItem(MENU, "Delete"))
    expect(await screen.findByRole("dialog", { name: "Delete On call?" })).toBeDefined()
  })

  it("tells the iframe to load the document again once the shown dashboard is edited elsewhere", async () => {
    const { queryClient } = renderScreen(<DashboardsPage />, {
      route: "/dashboards?dashboard=custom",
    })
    const iframe = (await screen.findByTitle("custom dashboard")) as HTMLIFrameElement
    const post = vi.spyOn(iframe.contentWindow as Window, "postMessage")

    // The SSE dispatcher patches exactly this on a `dashboard_updated` event
    // (`src/events/dispatch.ts`); the screen reacts to the row changing, not
    // to the event itself.
    queryClient.setQueryData(qk.dashboards.list("local"), [
      DEFAULT_DASHBOARD,
      { ...CUSTOM, updated_at: "2026-01-03T00:00:00Z" },
    ])

    await vi.waitFor(() => {
      expect(post).toHaveBeenCalledWith({ type: "reload" }, window.location.origin)
    })
  })

  it("keeps the iframe's src unchanged across a theme change, and posts the new theme instead", async () => {
    const { rerender } = renderScreen(<DashboardsPage />, { route: "/dashboards" })
    const iframe = (await screen.findByTitle("Default dashboard")) as HTMLIFrameElement
    const initialSrc = iframe.getAttribute("src")
    const post = vi.spyOn(iframe.contentWindow as Window, "postMessage")

    mockTheme.resolvedTheme = "dark"
    rerender(<DashboardsPage />)

    expect(iframe.getAttribute("src")).toBe(initialSrc)
    await vi.waitFor(() => {
      expect(post).toHaveBeenCalledWith({ type: "theme", theme: "dark" }, window.location.origin)
    })
  })

  const hostOf = (iframe: HTMLElement) =>
    new URL(iframe.getAttribute("src") ?? "", "http://localhost").searchParams.get("host")

  it("shows no host select of its own, and queries the host of each header pick", async () => {
    hostRows = [LOCAL, BOX]
    renderScreen(<DashboardsPage />, { route: "/dashboards" })
    expect(hostOf(await screen.findByTitle("Default dashboard"))).toBe("all")
    expect(screen.queryByRole("combobox", { name: "Host" })).toBeNull()

    for (const [pick, host] of [
      ["box", "box"],
      ["local", "local"],
      ["", "all"],
    ]) {
      act(() => useSettingsStore.setState({ hostFilter: pick }))
      expect(hostOf(screen.getByTitle("Default dashboard"))).toBe(host)
    }
  })

  it("opens no iframe before the hosts answer, then opens on the header's host", async () => {
    let answer = () => {}
    const answered = new Promise<void>((resolve) => {
      answer = resolve
    })
    const daemon = daemonFetch.getMockImplementation() as typeof fetch
    daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
      const url = new URL(input instanceof Request ? input.url : String(input))
      if (url.pathname === "/v1/hosts") await answered
      return daemon(input, init)
    })
    hostRows = [LOCAL, BOX]
    useSettingsStore.setState({ hostFilter: "box" })
    renderScreen(<DashboardsPage />, { route: "/dashboards?dashboard=custom" })
    // The picker names `custom` once the dashboard list is in: only the hosts hold the iframe back.
    await vi.waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Dashboard" }).textContent).toContain("custom"),
    )
    expect(screen.queryByTitle("custom dashboard")).toBeNull()

    answer()
    expect(hostOf(await screen.findByTitle("custom dashboard"))).toBe("box")
  })

  it("stays on All when the header's host leaves the list and returns unreachable", async () => {
    hostRows = [LOCAL, BOX]
    useSettingsStore.setState({ hostFilter: "box" })
    const { queryClient, rerender } = renderScreen(<DashboardsPage />, { route: "/dashboards" })
    expect(hostOf(await screen.findByTitle("Default dashboard"))).toBe("box")

    act(() => queryClient.setQueryData(qk.hosts.list(), [LOCAL]))
    await vi.waitFor(() => expect(hostOf(screen.getByTitle("Default dashboard"))).toBe("all"))

    act(() => {
      queryClient.setQueryData(qk.hosts.list(), [
        LOCAL,
        { ...BOX, status: "down", endpoint: null, error: "ssh closed" },
      ])
    })
    // All shows before and after, so nothing to wait for: render the new list now.
    rerender(<DashboardsPage />)
    expect(hostOf(screen.getByTitle("Default dashboard"))).toBe("all")
    expect(screen.queryByText(/is not reachable/)).toBeNull()
  })

  it("drops the unreachable reason when the iframe leaves the screen", async () => {
    hostRows = [LOCAL, BOX]
    useSettingsStore.setState({ hostFilter: "box" })
    const { queryClient } = renderScreen(<DashboardsPage />, { route: "/dashboards" })
    await screen.findByTitle("Default dashboard")
    act(() =>
      queryClient.setQueryData(qk.hosts.list(), [
        LOCAL,
        { ...BOX, status: "down", endpoint: null, error: "ssh closed" },
      ]),
    )
    expect(await screen.findByText("Host box is not reachable: ssh closed")).toBeTruthy()

    act(() => queryClient.setQueryData(qk.dashboards.list("local"), []))
    expect(await screen.findByText("No dashboard to show.")).toBeTruthy()
    expect(screen.queryByText(/is not reachable/)).toBeNull()
  })

  it("opens on All when the header's host drops before the iframe opens", async () => {
    let answer = () => {}
    const answered = new Promise<void>((resolve) => {
      answer = resolve
    })
    const daemon = daemonFetch.getMockImplementation() as typeof fetch
    daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
      const url = new URL(input instanceof Request ? input.url : String(input))
      if (url.pathname === "/v1/dashboards") await answered
      return daemon(input, init)
    })
    hostRows = [LOCAL, BOX]
    useSettingsStore.setState({ hostFilter: "box" })
    const { queryClient } = renderScreen(<DashboardsPage />, { route: "/dashboards" })
    await vi.waitFor(() => expect(queryClient.getQueryData(qk.hosts.list())).toBeDefined())

    await act(async () => {
      queryClient.setQueryData(qk.hosts.list(), [
        LOCAL,
        { ...BOX, status: "down", endpoint: null, error: "ssh closed" },
      ])
    })
    answer()
    expect(hostOf(await screen.findByTitle("Default dashboard"))).toBe("all")
  })

  it("opens no iframe when the hosts cannot be read, and opens it once a retry reads them", async () => {
    let fail = true
    const daemon = daemonFetch.getMockImplementation() as typeof fetch
    daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
      const url = new URL(input instanceof Request ? input.url : String(input))
      if (url.pathname === "/v1/hosts" && fail) {
        return jsonResponse({ error: { code: "internal", message: "hosts broke" } }, 500)
      }
      return daemon(input, init)
    })
    hostRows = [LOCAL, BOX]
    useSettingsStore.setState({ hostFilter: "box" })
    renderScreen(<DashboardsPage />, { route: "/dashboards" })
    expect(await screen.findByText("Could not load hosts")).toBeTruthy()
    expect(screen.queryByTitle("Default dashboard")).toBeNull()

    fail = false
    fireEvent.click(screen.getByRole("button", { name: "Retry" }))
    expect(hostOf(await screen.findByTitle("Default dashboard"))).toBe("box")
  })

  it("opens on All over a header pick it cannot reach", async () => {
    hostRows = [LOCAL, { ...BOX, status: "down", endpoint: null, error: "ssh closed" }]
    useSettingsStore.setState({ hostFilter: "box" })
    renderScreen(<DashboardsPage />, { route: "/dashboards" })
    expect(hostOf(await screen.findByTitle("Default dashboard"))).toBe("all")
  })

  it("keeps the header's host when it drops and returns, says why, and neither switches the iframe nor reloads it", async () => {
    hostRows = [LOCAL, BOX]
    useSettingsStore.setState({ hostFilter: "box" })
    const { queryClient } = renderScreen(<DashboardsPage />, { route: "/dashboards" })
    const iframe = (await screen.findByTitle("Default dashboard")) as HTMLIFrameElement
    const src = iframe.getAttribute("src")
    expect(src).toContain("host=box")
    const post = vi.spyOn(iframe.contentWindow as Window, "postMessage")
    const listed = requests.filter((one) => one.path === "/v1/dashboards").length

    act(() =>
      queryClient.setQueryData(qk.hosts.list(), [
        LOCAL,
        { ...BOX, status: "down", endpoint: null, error: "ssh closed" },
      ]),
    )
    expect(await screen.findByText("Host box is not reachable: ssh closed")).toBeTruthy()
    expect(screen.getByTitle("Default dashboard")).toBe(iframe)
    expect(iframe.getAttribute("src")).toBe(src)

    act(() => queryClient.setQueryData(qk.hosts.list(), [LOCAL, BOX]))
    await vi.waitFor(() => expect(screen.queryByText(/is not reachable/)).toBeNull())
    expect(screen.getByTitle("Default dashboard")).toBe(iframe)
    expect(iframe.getAttribute("src")).toBe(src)
    expect(post).not.toHaveBeenCalled()
    expect(requests.filter((one) => one.path === "/v1/dashboards")).toHaveLength(listed)
  })

  it("sends no stale host when the saved pick is no longer listed", async () => {
    hostRows = [LOCAL, BOX]
    useSettingsStore.setState({ hostFilter: "gone" })
    renderScreen(<DashboardsPage />, { route: "/dashboards" })
    const iframe = await screen.findByTitle("Default dashboard")
    expect(
      new URL(iframe.getAttribute("src") ?? "", "http://localhost").searchParams.get("host"),
    ).toBe("all")
  })

  it("disables Rename and Delete on the built-in dashboard, and enables them on one of your own", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<DashboardsPage />, { route: "/dashboards" })
    await screen.findByTitle("Default dashboard")

    expect(await disabled("Rename")).toBe(true)
    expect(await disabled("Delete")).toBe(true)

    await user.click(screen.getByRole("combobox", { name: "Dashboard" }))
    await user.click(await screen.findByRole("option", { name: "custom" }))
    await screen.findByTitle("custom dashboard")

    expect(await disabled("Rename")).toBe(false)
    expect(await disabled("Delete")).toBe(false)
  })

  it("creates a dashboard and opens the picker on it", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<DashboardsPage />, { route: "/dashboards" })
    await screen.findByTitle("Default dashboard")

    await user.click(screen.getByRole("button", { name: "New dashboard" }))
    const createDialog = screen.getByRole("dialog", { name: "New dashboard" })
    await user.type(within(createDialog).getByLabelText("Name"), "on-call")
    await user.click(within(createDialog).getByRole("button", { name: "Create dashboard" }))

    expect(await screen.findByTitle("on-call dashboard")).toBeDefined()
  })

  it("renames a dashboard and opens the picker on the new name", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<DashboardsPage />, { route: "/dashboards?dashboard=custom" })
    await screen.findByTitle("custom dashboard")

    await user.click(await headerMenuItem(MENU, "Rename"))
    const renameDialog = screen.getByRole("dialog", { name: "Rename custom" })
    fireEvent.change(within(renameDialog).getByLabelText("Name"), { target: { value: "" } })
    await user.type(within(renameDialog).getByLabelText("Name"), "on-call")
    await user.click(within(renameDialog).getByRole("button", { name: "Rename" }))

    expect(await screen.findByTitle("on-call dashboard")).toBeDefined()
    expect(requests).toContainEqual({ method: "DELETE", path: "/v1/dashboards/custom" })
  })

  it("asks before it deletes a dashboard, then opens the picker on a remaining one", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<DashboardsPage />, { route: "/dashboards?dashboard=custom" })
    await screen.findByTitle("custom dashboard")

    await user.click(await headerMenuItem(MENU, "Delete"))
    const confirm = await screen.findByRole("dialog", { name: "Delete custom?" })
    await user.click(within(confirm).getByRole("button", { name: "Delete" }))

    expect(await screen.findByTitle("Default dashboard")).toBeDefined()
    expect(requests).toContainEqual({ method: "DELETE", path: "/v1/dashboards/custom" })
  })
})
