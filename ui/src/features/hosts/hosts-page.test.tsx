// @vitest-environment jsdom

/**
 * The Hosts screen and the header's host picker, over the
 * settings daemon's `GET /v1/hosts`.
 */

import { act, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { createBrowserRouter, RouterProvider } from "react-router-dom"
import { afterEach, beforeEach, expect, it, vi } from "vitest"
import { useHosts } from "@/api"
import { AppShell, type PageHandle } from "@/components/app-shell"
import { HostPicker } from "@/components/host-picker"
import { Toaster } from "@/components/ui/sonner"
import { dispatchDomainEvent } from "@/events/dispatch"
import { useHostFilter } from "@/hooks/use-host-filter"
import { useSettingsStore } from "@/stores/settings"
import { useHostStreamStore, useStreamStore } from "@/stores/stream"
import { errorResponse, renderScreen, startAt } from "@/test/harness"
import { BOX, forgetHosts, LOCAL, stubHosts as stubHostAnswers } from "@/test/hosts"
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

/** The cells of the Hosts table's row for one host, in column order. */
function hostRow(name: string): string[] {
  const table = screen.getByRole("table")
  const row = within(table)
    .getAllByRole("row")
    .find((one) => within(one).queryAllByRole("cell")[0]?.textContent === name)
  if (!row) throw new Error(`no row for ${name}`)
  return within(row)
    .getAllByRole("cell")
    .map((cell) => cell.textContent ?? "")
}

it("lists every host with its name, kind, status, endpoint and error, live through host_updated", async () => {
  const hosts = [LOCAL, BOX, FAR]
  stubHosts({ local: { "/v1/forge/tunnel": { enabled: false, state: "off" } } }, hosts)
  const { queryClient } = renderScreen(<HostsPage />)

  await waitFor(() => expect(hostRow("local")[0]).toBe("local"))
  await waitFor(() => expect(screen.getAllByRole("row")).toHaveLength(4))
  expect(hostRow("local")).toEqual([
    "local",
    "local",
    "ready",
    "No data",
    "http://127.0.0.1:7676",
    "-",
    "-",
    "",
  ])
  expect(hostRow("box")).toEqual([
    "box",
    "direct",
    "ready",
    "No data",
    "http://box.test:7676",
    "-",
    "-",
    "",
  ])
  expect(hostRow("far")).toEqual([
    "far",
    "ssh",
    "not reachable",
    "No data",
    "-",
    "ssh forward not started",
    "-",
    "",
  ])

  // The daemon's own row moves first, as it does in production — the event
  // only ever follows a change the GET would already answer the same way.
  const up = { ...FAR, status: "ready" as const, endpoint: "http://127.0.0.1:7701", error: null }
  hosts[2] = up
  act(() => {
    dispatchDomainEvent(queryClient, "local", { event: "host_updated", data: up })
  })

  await waitFor(() =>
    expect(hostRow("far")).toEqual([
      "far",
      "ssh",
      "ready",
      "No data",
      "http://127.0.0.1:7701",
      "-",
      "-",
      "",
    ]),
  )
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
  expect(hostRow("far").slice(2, 6)).toEqual([
    "not reachable",
    "No data",
    "/run/ariadned.sock",
    "/run/ariadned.sock is not an http:// or https:// endpoint",
  ])
})

it("shows the daemon version and uptime of each reachable host, from its stream's heartbeat", async () => {
  vi.useFakeTimers({ toFake: ["Date"] })
  vi.setSystemTime(new Date("2026-01-01T01:10:00Z"))
  stubHosts({}, [LOCAL, BOX, FAR])
  try {
    renderScreen(<HostsPage />)
    await waitFor(() => expect(hostRow("local")[0]).toBe("local"))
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

    await waitFor(() => expect(hostRow("box")[6]).toBe("0.8.1 · up 1h"))
    expect(hostRow("local")[6]).toBe("0.9.0 · up 1h")
    expect(hostRow("far")[6]).toBe("-")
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
  await waitFor(() => expect(hostRow("local")[0]).toBe("local"))
  await waitFor(() => expect(screen.getAllByRole("row")).toHaveLength(4))

  expect(screen.queryByRole("button", { name: "Reconnect local" })).toBeNull()
  const button = screen.getByRole("button", { name: "Reconnect far" })
  await user.click(button)
  await waitFor(() => expect((button as HTMLButtonElement).disabled).toBe(true))
  expect(seen.filter((one) => one.method === "POST")).toHaveLength(1)

  const up = { ...FAR, status: "ready" as const, endpoint: "http://127.0.0.1:7701", error: null }
  hosts[2] = up
  act(() => {
    dispatchDomainEvent(queryClient, "local", { event: "host_updated", data: up })
  })
  await waitFor(() => expect(hostRow("far")[2]).toBe("ready"))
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
  await user.click(await screen.findByRole("button", { name: "Reconnect box" }))

  expect(await screen.findByText(/no host named box/)).toBeTruthy()
  expect(
    (screen.getByRole("button", { name: "Reconnect box" }) as HTMLButtonElement).disabled,
  ).toBe(false)
})

it("shows no reconnect button while the daemon lists local alone", async () => {
  stubHosts({}, [LOCAL])
  renderScreen(
    <>
      <HostPicker />
      <HostsPage />
    </>,
  )
  await waitFor(() => expect(screen.getAllByRole("row")).toHaveLength(2))
  expect(screen.queryByRole("button", { name: /Reconnect/ })).toBeNull()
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

it("shows the hosts of local whatever the header host picker selects", async () => {
  stubHosts({}, [LOCAL, BOX])
  useSettingsStore.setState({ hostFilter: "box" })
  renderScreen(<HostsPage />)

  await waitFor(() => expect(screen.getAllByRole("row")).toHaveLength(3))
  expect(hostRow("local")[0]).toBe("local")
  expect(hostRow("box")[0]).toBe("box")
})
