// @vitest-environment jsdom

/**
 * The Hosts screen and the host picker, over the
 * settings daemon's `GET /v1/hosts`.
 */

import { act, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { createBrowserRouter, RouterProvider } from "react-router-dom"
import { afterEach, beforeEach, expect, it, vi } from "vitest"
import { qk, useHosts } from "@/api"
import { AppShell, type PageHandle } from "@/components/app-shell"
import { HostPicker } from "@/components/host-picker"
import { Toaster } from "@/components/ui/sonner"
import { dispatchDomainEvent } from "@/events/dispatch"
import { useHostFilter } from "@/hooks/use-host-filter"
import { useSettingsStore } from "@/stores/settings"
import { useHostStreamStore, useStreamStore } from "@/stores/stream"
import { errorResponse, jsonResponse, renderScreen, startAt } from "@/test/harness"
import { hostRow } from "@/test/host-row"
import { BOX, forgetHosts, LOCAL, LOCAL_ORIGIN, stubHosts as stubHostAnswers } from "@/test/hosts"
import { openRowMenu } from "@/test/row-menu"
import { daemonFetch } from "@/test/setup"
import { HostsPage } from "./hosts-page"

function stubHosts(
  answers: Parameters<typeof stubHostAnswers>[0],
  hosts?: Parameters<typeof stubHostAnswers>[1],
) {
  return stubHostAnswers({ ...answers, local: { "/v1/host-setups": [], ...answers.local } }, hosts)
}

const FAR = {
  ...BOX,
  name: "far",
  kind: "ssh" as const,
  endpoint: null,
  status: "down" as const,
  error: "ssh forward not started",
}

beforeEach(() => {
  localStorage.clear()
  useSettingsStore.setState({ hostFilter: "" })
})

afterEach(() => {
  forgetHosts()
})

/** The cells of the Hosts table's row for one host. */
function cellsOf(name: string) {
  const [host, state, load, daemon, problem] = within(hostRow(name)).getAllByRole("cell")
  return { host, state, load, daemon, problem } as Record<
    "host" | "state" | "load" | "daemon" | "problem",
    HTMLElement
  >
}

/** The accessible names of a host's pills, in order. */
function pillsOf(name: string): (string | null)[] {
  return within(cellsOf(name).state)
    .getAllByRole("group")
    .map((pill) => pill.getAttribute("aria-label"))
}

/** The value of a cell without the word that only the folded layout draws. */
function textOf(cell: HTMLElement): string {
  const word = cell.querySelector("[data-pill-word]")?.textContent ?? ""
  return (cell.textContent ?? "").slice(word.length)
}

it("lists every host with its name, kind, status, endpoint and error, live through host_updated", async () => {
  const hosts = [LOCAL, BOX, FAR]
  stubHosts({ local: { "/v1/forge/tunnel": { enabled: false, state: "off" } } }, hosts)
  const { queryClient } = renderScreen(<HostsPage />)

  await waitFor(() => expect(hostRow("local")).toBeTruthy())
  await waitFor(() => expect(screen.getAllByRole("row")).toHaveLength(4))
  expect(screen.getAllByRole("columnheader").map((head) => head.textContent)).toEqual([
    "Host",
    "State",
    "Load",
    "Daemon",
    "Problem",
    "Actions",
  ])
  const facts = (name: string) => {
    const { host, load, daemon, problem } = cellsOf(name)
    return [host.textContent, pillsOf(name), textOf(load), textOf(daemon), problem.textContent]
  }
  expect(facts("local")).toEqual([
    "locallocal · http://127.0.0.1:7676",
    ["Status: ready"],
    "No data",
    "-",
    "-",
  ])
  expect(facts("box")).toEqual([
    "boxdirect · http://box.test:7676",
    ["Status: ready", "Sync: In sync"],
    "No data",
    "-",
    "-",
  ])
  expect(facts("far")).toEqual([
    "farssh",
    ["Status: down", "Sync: Not reachable"],
    "No data",
    "-",
    "ssh forward not started",
  ])
  expect(within(cellsOf("box").problem).getByText("-").className).toContain("text-muted-foreground")

  // The daemon's own row moves first, as it does in production — the event
  // only ever follows a change the GET would already answer the same way.
  const up = { ...FAR, status: "ready" as const, endpoint: "http://127.0.0.1:7701", error: null }
  hosts[2] = up
  act(() => {
    dispatchDomainEvent(queryClient, "local", { event: "host_updated", data: up })
  })

  await waitFor(() =>
    expect(facts("far")).toEqual([
      "farssh · http://127.0.0.1:7701",
      ["Status: ready", "Sync: In sync"],
      "No data",
      "-",
      "-",
    ]),
  )
})

it("shows a Status pill for each host, each state with its own tint and icon", async () => {
  const at = (name: string, status: "ready" | "connecting" | "down") => ({ ...BOX, name, status })
  stubHosts({}, [
    LOCAL,
    at("up", "ready"),
    at("soon", "connecting"),
    at("gone", "down"),
    // The app reaches no socket path, whatever the status says.
    { ...at("socket", "ready"), endpoint: "/run/ariadned.sock" },
  ])
  renderScreen(<HostsPage />)
  await waitFor(() => expect(screen.getAllByRole("row")).toHaveLength(6))

  const pill = (name: string) =>
    within(cellsOf(name).state).getByRole("group", { name: /^Status: / })
  const names = ["up", "soon", "gone", "socket"]
  expect(names.map((name) => pill(name).textContent)).toEqual([
    "ready",
    "connecting",
    "down",
    "not reachable",
  ])
  const tints = names.map((name) => pill(name).className.match(/\bbg-[\w-]+/)?.[0])
  const icons = names.map((name) => pill(name).querySelector("svg")?.innerHTML)
  expect(new Set(tints).size).toBe(4)
  expect(new Set(icons).size).toBe(4)
  expect(pillsOf("local")).toEqual(["Status: ready"])
})

/** What `useHostFilter` says, beside the picker. */
function Selected() {
  return <p data-testid="selected">{useHostFilter().join(",")}</p>
}

/** Says when the hosts list has answered. */
function Answered() {
  return <p data-testid="answered">{useHosts().isPending ? "" : "yes"}</p>
}

it("shows no host picker while the daemon lists local alone", async () => {
  stubHosts({}, [LOCAL])
  renderScreen(
    <>
      <HostPicker />
      <Answered />
    </>,
  )
  await waitFor(() => expect(screen.getByTestId("answered").textContent).toBe("yes"))
  expect(screen.queryByRole("button", { name: "Host" })).toBeNull()
})

it("shows the host picker for a named host that is down", async () => {
  stubHosts({}, [LOCAL, FAR])
  renderScreen(<HostPicker />)
  expect(await screen.findByRole("button", { name: "Host" })).toBeTruthy()
})

it("reads a saved pick the daemon no longer lists as All hosts", async () => {
  useSettingsStore.setState({ hostFilter: "gone" })
  stubHosts({}, [LOCAL, BOX])
  renderScreen(
    <>
      <HostPicker />
      <Selected />
    </>,
  )

  await waitFor(() => expect(screen.getByTestId("selected").textContent).toBe("local,box"))
  expect(screen.getByRole("button", { name: "Host" }).textContent).toBe("All hosts")
})

it("shows the reach of a socket-path host and its reason in the words of the picker", async () => {
  stubHosts({}, [LOCAL, { ...FAR, status: "ready", endpoint: "/run/ariadned.sock", error: null }])
  renderScreen(<HostsPage />)

  await waitFor(() => expect(screen.getAllByRole("row")).toHaveLength(3))
  expect(pillsOf("far")).toEqual(["Status: not reachable", "Sync: Not reachable"])
  expect(cellsOf("far").host.textContent).toBe("farssh · /run/ariadned.sock")
  expect(cellsOf("far").problem.textContent).toBe(
    "/run/ariadned.sock is not an http:// or https:// endpoint",
  )
})

it("shows the daemon version and uptime of each reachable host, from its stream's heartbeat", async () => {
  vi.useFakeTimers({ toFake: ["Date"] })
  vi.setSystemTime(new Date("2026-01-01T01:10:00Z"))
  stubHosts({}, [LOCAL, BOX, FAR])
  try {
    renderScreen(<HostsPage />)
    await waitFor(() => expect(hostRow("local")).toBeTruthy())
    await waitFor(() => expect(screen.getAllByRole("row")).toHaveLength(4))
    act(() => {
      useStreamStore
        .getState()
        .markHeartbeat({ version: "0.9.0", started_at: "2026-01-01T00:00:00Z" })
      useStreamStore.getState().setStatus("open")
      const hostStreams = useHostStreamStore.getState()
      hostStreams.markHeartbeat("box", { version: "0.8.1", started_at: "2026-01-01T00:10:00Z" })
      hostStreams.markOpen("box")
      // A stale beat of a host the app cannot reach says nothing.
      hostStreams.markHeartbeat("far", { version: "0.7.0", started_at: "2026-01-01T00:00:00Z" })
    })

    await waitFor(() => expect(textOf(cellsOf("box").daemon)).toBe("0.8.1 · up 1h"))
    expect(textOf(cellsOf("local").daemon)).toBe("0.9.0 · up 1h")
    expect(textOf(cellsOf("far").daemon)).toBe("-")
  } finally {
    vi.useRealTimers()
    useHostStreamStore.setState({ streams: {} })
    useStreamStore.getState().reset()
  }
})

const RECONNECT = (name: string) => `/v1/hosts/${name}/reconnect`

it("reconnects a host from its Hosts row, disabled while it runs, and shows the new status", async () => {
  const user = userEvent.setup({ delay: null })
  const hosts = [LOCAL, BOX, FAR]
  const seen = stubHosts(
    {
      local: {
        [RECONNECT("far")]: () => undefined,
      },
    },
    hosts,
  )
  const { queryClient } = renderScreen(<HostsPage />)
  await waitFor(() => expect(hostRow("local")).toBeTruthy())
  await waitFor(() => expect(screen.getAllByRole("row")).toHaveLength(4))

  await user.click((await openRowMenu("far")).getByRole("menuitem", { name: "Reconnect" }))
  const pending = (await openRowMenu("far")).getByRole("menuitem", { name: "Reconnect" })
  expect(pending.getAttribute("aria-disabled")).toBe("true")
  expect(seen.filter((one) => one.method === "POST")).toHaveLength(1)

  const up = { ...FAR, status: "ready" as const, endpoint: "http://127.0.0.1:7701", error: null }
  hosts[2] = up
  act(() => {
    dispatchDomainEvent(queryClient, "local", { event: "host_updated", data: up })
  })
  await waitFor(() => expect(pillsOf("far")[0]).toBe("Status: ready"))
})

it("shows the error of a reconnect that fails", async () => {
  const user = userEvent.setup({ delay: null })
  stubHosts(
    {
      local: {
        [RECONNECT("box")]: () => errorResponse(404, "host_not_found", "no host named box"),
      },
    },
    [LOCAL, BOX],
  )
  renderScreen(
    <>
      <Toaster />
      <HostsPage />
    </>,
  )
  await user.click((await openRowMenu("box")).getByRole("menuitem", { name: "Reconnect" }))

  expect(await screen.findByText(/no host named box/)).toBeTruthy()
  expect(
    (await openRowMenu("box"))
      .getByRole("menuitem", { name: "Reconnect" })
      .getAttribute("aria-disabled"),
  ).not.toBe("true")
})

it("shows neither Reconnect nor Sync now in the local menu", async () => {
  stubHosts({}, [LOCAL])
  renderScreen(
    <>
      <HostPicker />
      <HostsPage />
    </>,
  )
  await waitFor(() => expect(screen.getAllByRole("row")).toHaveLength(2))
  const menu = await openRowMenu("local")
  expect(menu.queryByRole("menuitem", { name: "Reconnect" })).toBeNull()
  expect(menu.queryByRole("menuitem", { name: "Sync now" })).toBeNull()
})

it("titles the screen Hosts and opens the machine dialog from its Add machine action", async () => {
  const user = userEvent.setup({ delay: null })
  stubHosts({}, [LOCAL, BOX])
  startAt("/hosts")
  const router = createBrowserRouter([
    {
      path: "/",
      element: <AppShell />,
      children: [
        { path: "hosts", element: <HostsPage />, handle: { title: "Hosts" } satisfies PageHandle },
      ],
    },
  ])
  renderScreen(<RouterProvider router={router} />, { route: null })

  expect(screen.getByRole("heading", { level: 1, name: "Hosts" })).toBeTruthy()
  await waitFor(() => expect(screen.getAllByRole("row")).toHaveLength(3))
  expect(screen.queryByRole("dialog")).toBeNull()
  expect(screen.queryByRole("button", { name: "Set up worker" })).toBeNull()
  expect(screen.queryByRole("button", { name: "Add host" })).toBeNull()

  await user.click(screen.getByRole("button", { name: "Add machine" }))

  const dialog = await screen.findByRole("dialog")
  expect(within(dialog).getByRole("heading", { name: "Add machine" })).toBeTruthy()
  expect(within(dialog).getAllByRole("radio")).toHaveLength(2)
})

it("shows the hosts of local whatever the host picker selects", async () => {
  stubHosts({}, [LOCAL, BOX])
  useSettingsStore.setState({ hostFilter: "box" })
  renderScreen(<HostsPage />)

  await waitFor(() => expect(screen.getAllByRole("row")).toHaveLength(3))
  expect(hostRow("local")).toBeTruthy()
  expect(hostRow("box")).toBeTruthy()
})

type Sync = (typeof BOX)["sync"]
type Problem = NonNullable<Sync["problems"]>[number]

/** One problem of a host's sync. */
function aProblem(kind: Problem["kind"], item: string): Problem {
  return { kind, item, message: "connection reset", at: "2026-01-01T00:00:00Z", attempts: 1 }
}

it("shows the sync state of each named host as a pill with the state word alone, and none for local", async () => {
  const at = (name: string, sync: Partial<Sync>, rest = {}) => ({
    ...BOX,
    name,
    ...rest,
    sync: { ...BOX.sync, ...sync },
  })
  const off = { status: "down" as const, endpoint: null }
  const problems = [aProblem("failure", "skill coding")]
  const hosts = [
    LOCAL,
    at("synced", { last_in_sync_at: "2026-01-01T00:00:00Z" }),
    at("warned", { problems: [aProblem("warning", "agent py")] }),
    at("pushing", { state: "pending" }),
    at("restarting", { state: "pending_restart" }),
    at("waiting", { state: "pending" }, off),
    at("away", {}, off),
    at("broken", { state: "failed", problems, next_retry_at: "2099-01-01T00:00:00Z" }),
  ]
  stubHosts({}, hosts)
  const { queryClient } = renderScreen(<HostsPage />)
  await waitFor(() => expect(screen.getAllByRole("row")).toHaveLength(9))

  const pill = (name: string) => within(cellsOf(name).state).getByRole("group", { name: /^Sync: / })
  for (const [name, word] of [
    ["synced", "In sync"],
    ["warned", "Warnings"],
    ["pushing", "Syncing"],
    ["restarting", "Restart pending"],
    ["waiting", "Waiting for host"],
    ["away", "Not reachable"],
    ["broken", "Sync failed"],
  ] as const) {
    expect(pill(name).textContent).toBe(word)
    expect(pill(name).getAttribute("aria-label")).toBe(`Sync: ${word}`)
  }
  expect(pillsOf("local")).toEqual(["Status: ready"])

  const pending = at("broken", { state: "pending" })
  hosts[7] = pending
  act(() => {
    dispatchDomainEvent(queryClient, "local", { event: "host_updated", data: pending })
  })
  await waitFor(() => expect(pill("broken").textContent).toBe("Syncing"))
})

it("adds the last sync, the counts and a current retry countdown to the hint of the Sync pill", async () => {
  vi.useFakeTimers({ toFake: ["Date", "setInterval", "clearInterval"] })
  vi.setSystemTime(new Date("2026-01-01T00:02:00Z"))
  try {
    stubHosts({}, [
      LOCAL,
      {
        ...BOX,
        sync: {
          ...BOX.sync,
          state: "failed",
          last_in_sync_at: "2026-01-01T00:00:00Z",
          next_retry_at: "2026-01-01T00:02:40Z",
          problems: [
            aProblem("failure", "skill coding"),
            aProblem("failure", "skill merge"),
            aProblem("warning", "agent py"),
          ],
        },
      },
    ])
    renderScreen(<HostsPage />)
    const pill = await screen.findByRole("group", { name: "Sync: Sync failed" })
    act(() => pill.focus())
    const retry = await screen.findByText("Next retry in 40 s")
    const hint = retry.closest("[data-slot=tooltip-content]") as HTMLElement
    for (const line of ["Sync: Sync failed", "Last in sync 2 min ago", "2 problems", "1 warning"])
      expect(within(hint).getByText(line)).toBeTruthy()

    await act(() => vi.advanceTimersByTimeAsync(5_000))
    expect(within(hint).getByText("Next retry in 35 s")).toBeTruthy()
  } finally {
    vi.useRealTimers()
  }
})

const SYNC_NOW = (name: string) => `/v1/hosts/${name}/sync`

it("asks the daemon for a full sync of a host, and shows progress while the request runs", async () => {
  const user = userEvent.setup({ delay: null })
  let answer: (response: Response) => void = () => {}
  const seen = stubHosts({}, [LOCAL, BOX])
  const others = daemonFetch.getMockImplementation() as typeof fetch
  daemonFetch.mockImplementation((input, init) => {
    const request = input as Request
    if (new URL(request.url).pathname !== SYNC_NOW("box")) return others(input, init)
    void others(input, init)
    return new Promise((resolve) => {
      answer = resolve
    })
  })
  renderScreen(<HostsPage />)
  await user.click((await openRowMenu("box")).getByRole("menuitem", { name: "Sync now" }))
  const trigger = screen.getByRole("button", { name: "Actions for box" })
  await waitFor(() => expect(trigger.getAttribute("aria-describedby")).toBeTruthy())
  const sync = (await openRowMenu("box")).getByRole("menuitem", { name: "Sync now" })
  expect(sync.getAttribute("aria-busy")).toBe("true")
  await user.click(sync)
  const posts = seen.filter((one) => one.method === "POST")
  expect(posts.map((one) => [one.origin, one.url.pathname, one.body])).toEqual([
    [LOCAL_ORIGIN, SYNC_NOW("box"), ""],
  ])

  await act(async () => answer(jsonResponse(BOX, 202)))
  await waitFor(() => expect(trigger.getAttribute("aria-describedby")).toBeNull())
})

it("shows the error of a sync request that fails", async () => {
  const user = userEvent.setup({ delay: null })
  stubHosts(
    {
      local: {
        [SYNC_NOW("box")]: () => errorResponse(409, "host_not_ready", "host box is down"),
      },
    },
    [LOCAL, BOX],
  )
  renderScreen(
    <>
      <Toaster />
      <HostsPage />
    </>,
  )
  await user.click((await openRowMenu("box")).getByRole("menuitem", { name: "Sync now" }))

  expect(await screen.findByText("Could not sync box")).toBeTruthy()
  expect(screen.getByText(/host box is down/)).toBeTruthy()
})

it("disables Sync now with its reason while the host is not ready", async () => {
  const user = userEvent.setup({ delay: null })
  const hosts = [LOCAL, FAR]
  const seen = stubHosts({}, hosts)
  const { queryClient } = renderScreen(<HostsPage />)
  const sync = (await openRowMenu("far")).getByRole("menuitem", { name: "Sync now" })
  expect(sync.getAttribute("aria-disabled")).toBe("true")
  const reason = "Sync now needs a ready host. This host is down."
  expect(document.getElementById(sync.getAttribute("aria-describedby") ?? "")?.textContent).toBe(
    reason,
  )
  await user.click(sync)
  expect(seen.filter((one) => one.method === "POST")).toHaveLength(0)
  const up = { ...FAR, status: "ready" as const, endpoint: "http://127.0.0.1:7701", error: null }
  hosts[1] = up
  act(() => {
    dispatchDomainEvent(queryClient, "local", { event: "host_updated", data: up })
  })
  await waitFor(() => expect(sync.getAttribute("aria-disabled")).not.toBe("true"))
  expect(sync.getAttribute("aria-describedby")).toBeNull()
})

it("shows the agents that a host is blocked on, failed to install or cannot take", async () => {
  const blocked = "agent py: py needs uv, and this machine does not have it"
  const failed = "agent goose: Checksum mismatch for goose"
  const older = "installed agents: the host cannot install agents; update the host"
  const at = "2026-12-28T10:00:00Z"
  const host = (name: string, state: "in_sync" | "failed", error: string) => {
    const [item = "", message = ""] = error.split(/: (.*)/)
    const kind = state === "failed" ? ("failure" as const) : ("warning" as const)
    const problems = [{ kind, item, message, at, attempts: 1 }]
    return { ...BOX, name, sync: { ...BOX.sync, state, error, problems } }
  }
  stubHosts({}, [
    LOCAL,
    host("warned", "in_sync", blocked),
    host("broken", "failed", failed),
    host("older", "failed", older),
  ])
  renderScreen(<HostsPage />)

  await waitFor(() => expect(cellsOf("warned").problem.textContent).toBe(blocked))
  expect(pillsOf("warned")).toContain("Sync: Warnings")
  expect(pillsOf("broken")).toContain("Sync: Sync failed")
  expect(cellsOf("broken").problem.textContent).toBe(failed)
  expect(cellsOf("older").problem.textContent).toBe(older)
})

it("shows the one problem of a host to update", async () => {
  const message = "update Ariadne on host box: it takes no workflow and neither repository option"
  const error = `workflows: ${message}`
  const problems = [
    {
      kind: "failure" as const,
      item: "workflows",
      message,
      at: "2027-01-02T10:00:00Z",
      attempts: 3,
    },
  ]
  stubHosts({}, [LOCAL, { ...BOX, sync: { ...BOX.sync, state: "failed", error, problems } }])
  renderScreen(<HostsPage />)

  await waitFor(() => expect(cellsOf("box").problem.textContent).toBe(error))
  expect(pillsOf("box")).toContain("Sync: Sync failed")
  // The screen adds no second message of its own.
  expect(screen.getAllByText(/update/i)).toHaveLength(1)
})

it("says the hosts did not load after a failed first read, and keeps local and the saved setups usable", async () => {
  const setup = {
    name: "builder",
    operation: "setup",
    ssh: "me@builder",
    state: "failed",
    steps: [],
  }
  let down = true
  const seen = stubHosts({
    local: {
      "/v1/host-setups": [setup],
      "/v1/hosts": () =>
        down
          ? errorResponse(500, "internal", "the registry is locked")
          : jsonResponse([LOCAL, BOX]),
    },
  })
  const user = userEvent.setup({ delay: null })
  renderScreen(<HostsPage />)

  const alert = await screen.findByRole("alert")
  expect(alert.textContent).toContain("Could not load the hosts")
  expect(alert.textContent).toContain("the registry is locked")
  expect(alert.textContent).not.toMatch(/refresh|outdated/)
  const reads = () => seen.filter((request) => request.url.pathname === "/v1/hosts").length
  expect(reads()).toBe(1)

  const local = await openRowMenu("local")
  await user.click(local.getByRole("menuitem", { name: "View logs" }))
  await waitFor(() => expect(screen.queryByRole("menu")).toBeNull())
  const builder = await openRowMenu("builder setup")
  await user.click(builder.getByRole("menuitem", { name: "Discard setup" }))
  const dialog = within(await screen.findByRole("dialog"))
  await user.click(dialog.getByRole("button", { name: "Cancel" }))
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
  expect(reads()).toBe(1)

  down = false
  await user.click(within(alert).getByRole("button", { name: "Retry" }))
  await waitFor(() => expect(hostRow("box")).toBeTruthy())
  expect(screen.queryByRole("alert")).toBeNull()
})

it("keeps the hosts it read under a warning when a refresh fails", async () => {
  let down = false
  stubHosts({
    local: {
      "/v1/hosts": () =>
        down
          ? errorResponse(500, "internal", "the registry is locked")
          : jsonResponse([LOCAL, BOX]),
    },
  })
  const { queryClient } = renderScreen(<HostsPage />)
  await waitFor(() => expect(hostRow("box")).toBeTruthy())

  down = true
  await act(() => queryClient.refetchQueries({ queryKey: qk.hosts.list("local") }))

  const alert = await screen.findByRole("alert")
  expect(alert.textContent).toContain("Could not refresh the hosts")
  expect(alert.textContent).toContain("may be outdated")
  expect(alert.textContent).toContain("the registry is locked")
  expect(hostRow("box")).toBeTruthy()
})
