// @vitest-environment jsdom

/**
 * The host picker's drop down (desktop-app, "Rows of the host picker"): the pick, the state line
 * of each host, the problem list of a host, the trigger's count and the
 * footer, over the settings daemon's `GET /v1/hosts`. The layout claims are
 * in `host-picker.browser.test.tsx`.
 */

import { act, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, beforeEach, expect, it, vi } from "vitest"
import { type HostDto, qk } from "@/api"
import { HostPicker } from "@/components/host-picker"
import { useHostFilter } from "@/hooks/use-host-filter"
import { useSettingsStore } from "@/stores/settings"
import { useHostStreamStore } from "@/stores/stream"
import { renderScreen } from "@/test/harness"
import { BOX, forgetHosts, heldBox, LOCAL, stubHosts as stubHostAnswers } from "@/test/hosts"

function stubHosts(hosts: HostDto[]) {
  return stubHostAnswers({}, hosts)
}

/** The time of every test that reads a relative time. */
const NOW = new Date("2026-12-05T10:00:00Z")

type Sync = HostDto["sync"]

function sync(fields: Partial<Sync>): Sync {
  return {
    state: "in_sync",
    error: null,
    missing_repositories: [],
    skipped_permissions: 0,
    ...fields,
  }
}

/** A named host the app can reach at its own address. */
function reachable(name: string, fields: Partial<Sync>): HostDto {
  return { ...BOX, name, endpoint: `http://${name}.test:7676`, sync: sync(fields) }
}

/** A named host the app cannot reach. */
function unreachable(name: string, fields: Partial<Sync>): HostDto {
  return {
    ...BOX,
    name,
    kind: "ssh",
    endpoint: null,
    status: "down",
    error: "ssh forward not started",
    sync: sync(fields),
  }
}

/** A host whose sync failed: three failures, a warning, and every other group. */
const FAILED = reachable("box", {
  state: "failed",
  error: "connection reset by peer",
  last_in_sync_at: "2026-12-05T08:00:00Z",
  next_retry_at: "2026-12-05T10:00:40Z",
  problems: [
    {
      kind: "failure",
      item: "skill coding",
      message: "connection reset by peer",
      at: "2026-12-05T09:57:00Z",
      attempts: 4,
    },
    {
      kind: "failure",
      item: "repository acme/widgets",
      message: "the host refused the checkout",
      at: "2026-12-05T09:58:00Z",
      attempts: 1,
    },
    {
      kind: "failure",
      item: "workflow develop",
      message: "timed out",
      at: "2026-12-05T09:59:00Z",
      attempts: 2,
    },
    {
      kind: "warning",
      item: "skill review",
      message: "the description is empty",
      at: "2026-12-05T09:00:00Z",
      attempts: 0,
    },
  ],
  missing_repositories: [{ id: "repo-1", forge: "acme/gadgets" }],
  skipped_agents: [{ id: "gemini", command: "gemini-cli" }],
  skipped_permissions: 2,
})

/** An in-sync host with a skill warning, closed at the start. */
const WARNED = reachable("calm", {
  last_in_sync_at: "2026-12-05T09:58:00Z",
  problems: [
    {
      kind: "warning",
      item: "skill review",
      message: "the description is empty",
      at: "2026-12-05T09:30:00Z",
      attempts: 0,
    },
  ],
})

beforeEach(() => {
  localStorage.clear()
  useSettingsStore.setState({ hostFilter: "" })
})

afterEach(() => {
  forgetHosts()
  vi.useRealTimers()
  useHostStreamStore.setState({ streams: {} })
})

/** Freeze the clock at {@link NOW}; `setInterval` too where a test moves time. */
function freeze(intervals = false) {
  vi.useFakeTimers({
    toFake: intervals ? ["Date", "setInterval", "clearInterval"] : ["Date"],
  })
  vi.setSystemTime(NOW)
}

/** Open the drop down and wait for its rows. */
async function open(user = userEvent.setup({ delay: null })) {
  await user.click(await screen.findByRole("button", { name: "Host" }))
  await screen.findAllByRole("menuitemradio")
  return user
}

/** The row that picks `name`. */
function row(name: string): HTMLElement {
  return screen.getByRole("menuitemradio", { name: new RegExp(`^${name}`) })
}

/** What `useHostFilter` says, beside the picker. */
function Selected() {
  return <p data-testid="selected">{useHostFilter().join(",")}</p>
}

it("picks All, local or a named host from its row, and keeps the pick", async () => {
  stubHosts([LOCAL, BOX, unreachable("far", {})])
  renderScreen(
    <>
      <HostPicker />
      <Selected />
    </>,
  )
  // All reads every host the app can reach; the one that is down is left out.
  await waitFor(() => expect(screen.getByTestId("selected").textContent).toBe("local,box"))

  const user = await open()
  const rows = screen.getAllByRole("menuitemradio")
  expect(rows.map((one) => one.textContent?.split(/(?=Source|In sync|Not reachable)/)[0])).toEqual([
    "All hosts",
    "local",
    "box",
    "far",
  ])
  await user.click(row("box"))

  await waitFor(() => expect(screen.getByTestId("selected").textContent).toBe("box"))
  expect(useSettingsStore.getState().hostFilter).toBe("box")
  expect(JSON.parse(localStorage.getItem("ariadne.settings") ?? "{}").state.hostFilter).toBe("box")
})

it("says the state of each host in one line of plain words, with its own icon and colour", async () => {
  freeze()
  stubHosts([
    LOCAL,
    reachable("fresh", { last_in_sync_at: "2026-12-05T09:58:00Z" }),
    reachable("busy", { state: "pending" }),
    FAILED,
    unreachable("far", {}),
    reachable("later", { state: "pending_restart" }),
    unreachable("away", { state: "pending" }),
    WARNED,
  ])
  renderScreen(<HostPicker />)
  await open()

  const states: Record<string, [string, string]> = {
    local: ["Source of settings", "muted"],
    fresh: ["In sync · 2 min ago", "done"],
    busy: ["Syncing…", "active"],
    box: ["Sync failed · 3 problems · next retry in 40 s", "danger"],
    far: ["Not reachable", "danger"],
    later: ["Restart pending", "warn"],
    away: ["Waiting for host", "warn"],
    calm: ["In sync · 1 warning", "warn"],
  }
  const icons = new Set<string>()
  for (const [name, [words, tone]] of Object.entries(states)) {
    const line = within(row(name)).getByText(words).parentElement as HTMLElement
    // The words are in the row's name, so a screen reader hears the state.
    expect(row(name).textContent).toContain(words)
    expect(line.dataset.tone, name).toBe(tone)
    const icon = line.querySelector("svg")
    expect(icon?.getAttribute("aria-hidden"), name).toBe("true")
    icons.add(icon?.getAttribute("class")?.split(" ")[1] ?? "")
  }
  // One icon for each state.
  expect(icons.size).toBe(Object.keys(states).length)
})

it("shows a host with a socket path as not reachable with its reason, never as ready", async () => {
  stubHosts([
    LOCAL,
    { ...unreachable("far", {}), status: "ready", endpoint: "/run/ariadned.sock", error: null },
  ])
  renderScreen(<HostPicker />)
  await open()

  expect(within(row("far")).getByText("Not reachable")).toBeTruthy()
  expect(
    within(row("far")).getByText("/run/ariadned.sock is not an http:// or https:// endpoint"),
  ).toBeTruthy()
  expect(row("far").textContent).not.toMatch(/ready/i)
})

it("shows the state of a picked named host in the trigger", async () => {
  useSettingsStore.setState({ hostFilter: "far" })
  stubHosts([LOCAL, BOX, unreachable("far", {})])
  renderScreen(<HostPicker />)

  const trigger = await screen.findByRole("button", { name: "Host" })
  await waitFor(() =>
    expect(within(trigger).getByRole("img", { name: "Not reachable" })).toBeTruthy(),
  )
  expect(trigger.textContent).toContain("far")
})

it("shows the app's stream note in a named host's row while the stream is not connected", async () => {
  stubHosts([LOCAL, BOX])
  renderScreen(<HostPicker />)
  await open()
  expect(row("box").querySelector("[data-stream-note]")).toBeNull()

  act(() => useHostStreamStore.getState().setStatus("box", "reconnecting", "stream dropped"))
  await waitFor(() => expect(within(row("box")).getByText("Stream reconnecting")).toBeTruthy())
  const note = row("box").querySelector("[data-stream-note]") as HTMLElement
  expect(note.querySelector("svg")?.getAttribute("aria-hidden")).toBe("true")

  act(() => useHostStreamStore.getState().markOpen("box"))
  await waitFor(() => expect(row("box").querySelector("[data-stream-note]")).toBeNull())
})

it("keeps the load line and the held note of a row", async () => {
  stubHosts([LOCAL, heldBox()])
  renderScreen(<HostPicker />)
  await open()

  expect(within(row("box")).getByText("CPU 40% · Mem 92% · Disk 120 GB free")).toBeTruthy()
  expect(within(row("box")).getByText("New work waits: memory 92 %")).toBeTruthy()
})

it("opens a failed host's problems at the start, keeps the others closed, and toggles in place without a pick", async () => {
  stubHosts([
    LOCAL,
    FAILED,
    WARNED,
    { ...BOX, name: "steady", endpoint: "http://steady.test:7676" },
  ])
  renderScreen(
    <>
      <HostPicker />
      <Selected />
    </>,
  )
  await waitFor(() =>
    expect(screen.getByTestId("selected").textContent).toBe("local,box,calm,steady"),
  )
  const user = await open()

  const hideBox = screen.getByRole("menuitem", { name: "Hide sync problems of box" })
  expect(hideBox.getAttribute("aria-expanded")).toBe("true")
  expect(screen.getByRole("region", { name: "Sync problems of box" })).toBeTruthy()
  const showCalm = screen.getByRole("menuitem", { name: "Show sync problems of calm" })
  expect(showCalm.getAttribute("aria-expanded")).toBe("false")
  expect(screen.queryByRole("region", { name: "Sync problems of calm" })).toBeNull()
  // A host with no problem has no control, and local has none.
  expect(screen.queryByRole("menuitem", { name: /sync problems of (local|steady)$/ })).toBeNull()
  expect(screen.getAllByRole("menuitem", { name: /sync problems of/ })).toHaveLength(2)

  await user.click(showCalm)
  expect(await screen.findByRole("region", { name: "Sync problems of calm" })).toBeTruthy()
  await user.click(hideBox)
  await waitFor(() =>
    expect(screen.queryByRole("region", { name: "Sync problems of box" })).toBeNull(),
  )

  // The drop down stays open, and the pick stays All.
  expect(screen.getByRole("menu")).toBeTruthy()
  expect(useSettingsStore.getState().hostFilter).toBe("")
  expect(screen.getByTestId("selected").textContent).toBe("local,box,calm,steady")
})

it("groups the problems in order, shows no empty group, and shows the last in-sync time", async () => {
  freeze()
  stubHosts([LOCAL, FAILED, WARNED])
  const user = userEvent.setup({ delay: null, advanceTimers: vi.advanceTimersByTime })
  renderScreen(<HostPicker />)
  await open(user)

  const box = screen.getByRole("region", { name: "Sync problems of box" })
  const groups = within(box).getAllByRole("heading", { level: 3 })
  expect(groups.map((group) => group.textContent)).toEqual([
    "Failures3",
    "Warnings1",
    "Missing repositories1",
    "Skipped agents1",
    "Skipped permissions2",
  ])
  expect(within(box).getByText(/^Last in sync/).textContent).toBe("Last in sync 2 h ago")
  // A missing repository by its forge name; a skipped agent by its id and command, with the fix.
  const missing = within(box).getByRole("region", { name: /Missing repositories/ })
  expect(within(missing).getByRole("listitem").textContent).toBe("acme/gadgets")
  const agents = within(box).getByRole("region", { name: /Skipped agents/ })
  expect(within(agents).getByRole("listitem").textContent).toBe(
    "gemini · gemini-cliInstall gemini-cli on this host.",
  )
  const permissions = within(box).getByRole("region", { name: /Skipped permissions/ })
  expect(within(permissions).getByRole("listitem").textContent).toBe(
    "2 learned permissions not pushed: no checkout of their repository on this host.",
  )

  await user.click(screen.getByRole("menuitem", { name: "Show sync problems of calm" }))
  const calm = await screen.findByRole("region", { name: "Sync problems of calm" })
  expect(
    within(calm)
      .getAllByRole("heading", { level: 3 })
      .map((group) => group.textContent),
  ).toEqual(["Warnings1"])
})

it("shows each failure and warning with its item, message, relative time and attempt count", async () => {
  freeze()
  stubHosts([LOCAL, FAILED])
  const user = userEvent.setup({ delay: null, advanceTimers: vi.advanceTimersByTime })
  renderScreen(<HostPicker />)
  await open(user)

  const box = screen.getByRole("region", { name: "Sync problems of box" })
  const entries = within(box)
    .getAllByRole("listitem")
    .filter((entry) => entry.dataset.problem)
  expect(entries.map((entry) => entry.textContent)).toEqual([
    "skill codingconnection reset by peer3 min ago · 4 attempts",
    "repository acme/widgetsthe host refused the checkout2 min ago · 1 attempt",
    "workflow developtimed out1 min ago · 2 attempts",
    "skill reviewthe description is empty1 h ago · 0 attempts",
  ])
  const time = entries[0]?.querySelector("time")
  expect(time?.getAttribute("dateTime")).toBe("2026-12-05T09:57:00Z")
})

it("copies the item and the full message of a failure and of a warning, and stays open", async () => {
  stubHosts([LOCAL, FAILED])
  const user = userEvent.setup({ delay: null })
  renderScreen(<HostPicker />)
  await open(user)

  await user.click(screen.getByRole("menuitem", { name: "Copy skill coding" }))
  expect(await navigator.clipboard.readText()).toBe("skill coding: connection reset by peer")
  await user.click(screen.getByRole("menuitem", { name: "Copy skill review" }))
  expect(await navigator.clipboard.readText()).toBe("skill review: the description is empty")
  expect(screen.getByRole("menu")).toBeTruthy()
  expect(useSettingsStore.getState().hostFilter).toBe("")
})

// Each push makes its host `pending` for a moment: the trigger shows it only
// once it has lasted, and never for one that ended first.
it("shows a pending host on the trigger only once it has lasted three seconds", async () => {
  freeze(true)
  const count = () =>
    within(screen.getByRole("button", { name: "Host" })).queryByRole("img", {
      name: /^\d+ hosts? with/,
    })
  const busy = reachable("busy", { state: "pending" })
  stubHosts([LOCAL, busy])
  useSettingsStore.setState({ hostFilter: "busy" })
  renderScreen(<HostPicker />)
  const trigger = await screen.findByRole("button", { name: "Host" })
  await within(trigger).findByRole("img", { name: /^In sync/ })
  expect(count()).toBeNull()

  act(() => vi.advanceTimersByTime(2_999))
  expect(count()).toBeNull()

  act(() => vi.advanceTimersByTime(1))
  expect(count()?.getAttribute("aria-label")).toBe("1 host with warnings or pending work")
  expect(within(trigger).getByRole("img", { name: /^Syncing/ })).toBeTruthy()
})

it("starts the three seconds again for a push that follows one that ended first", async () => {
  freeze(true)
  useSettingsStore.setState({ hostFilter: "busy" })
  stubHosts([LOCAL, reachable("busy", { state: "pending" })])
  const { queryClient } = renderScreen(<HostPicker />)
  const trigger = await screen.findByRole("button", { name: "Host" })
  const count = () => within(trigger).queryByRole("img", { name: /^\d+ hosts? with/ })
  await within(trigger).findByRole("img", { name: "In sync" })
  // The last sync time of each update is its own, so the icon's name says it is drawn.
  const update = (fields: Partial<Sync>) =>
    act(() => queryClient.setQueryData(qk.hosts.list(), [LOCAL, reachable("busy", fields)]))

  act(() => vi.advanceTimersByTime(2_000))
  update({ last_in_sync_at: "2026-12-05T09:58:00Z" })
  await within(trigger).findByRole("img", { name: "In sync · 2 min ago" })
  act(() => vi.advanceTimersByTime(2_000))
  expect(count()).toBeNull()

  update({ state: "pending", last_in_sync_at: "2026-12-05T09:50:00Z" })
  await within(trigger).findByRole("img", { name: "In sync · 10 min ago" })
  act(() => vi.advanceTimersByTime(2_999))
  expect(count()).toBeNull()
  act(() => vi.advanceTimersByTime(1))
  expect(count()?.getAttribute("aria-label")).toBe("1 host with warnings or pending work")
})

it("shows a pending host that keeps a failure, or that the app cannot reach, on the trigger at once", async () => {
  freeze(true)
  const retrying = reachable("retrying", {
    state: "pending",
    problems: [
      {
        kind: "failure",
        item: "skill coding",
        message: "timed out",
        at: NOW.toISOString(),
        attempts: 2,
      },
    ],
  })
  stubHosts([LOCAL, retrying])
  useSettingsStore.setState({ hostFilter: "retrying" })
  const { queryClient } = renderScreen(<HostPicker />)
  const trigger = await screen.findByRole("button", { name: "Host" })
  expect(await within(trigger).findByRole("img", { name: "Syncing…" })).toBeTruthy()
  expect(within(trigger).getByRole("img", { name: "1 host with failures" })).toBeTruthy()

  act(() => {
    useSettingsStore.setState({ hostFilter: "away" })
    queryClient.setQueryData(qk.hosts.list(), [LOCAL, unreachable("away", { state: "pending" })])
  })
  expect(await within(trigger).findByRole("img", { name: "Waiting for host" })).toBeTruthy()
  expect(
    within(trigger).getByRole("img", { name: "1 host with warnings or pending work" }),
  ).toBeTruthy()
})

it("counts the hosts with failures in red on the trigger, or else the hosts with warnings or pending work in amber", async () => {
  const count = async () => {
    const trigger = await screen.findByRole("button", { name: "Host" })
    return within(trigger).queryByRole("img", { name: /^\d+ hosts? with/ })
  }
  const { rerender } = renderScreen(<p />)
  const show = async (hosts: HostDto[]) => {
    forgetHosts()
    stubHosts(hosts)
    rerender(<p />)
    rerender(<HostPicker key={hosts.map((host) => host.name).join()} />)
    await screen.findByRole("button", { name: "Host" })
  }

  await show([LOCAL, BOX])
  await waitFor(async () => expect(await count()).toBeNull())

  await show([LOCAL, BOX, WARNED, reachable("later", { state: "pending_restart" })])
  await waitFor(async () =>
    expect((await count())?.getAttribute("aria-label")).toBe(
      "2 hosts with warnings or pending work",
    ),
  )
  expect((await count())?.dataset.tone).toBe("warn")
  expect((await count())?.textContent).toBe("2")

  // A host the app cannot reach, with no failure and no pending work, is not counted.
  await show([LOCAL, BOX, unreachable("far", {})])
  await waitFor(async () => expect(await count()).toBeNull())

  // A failure counts whatever the state: a pending host that keeps one is red;
  // a host the app cannot reach is not.
  const retrying = reachable("retrying", {
    state: "pending",
    problems: [
      {
        kind: "failure",
        item: "skill coding",
        message: "timed out",
        at: NOW.toISOString(),
        attempts: 2,
      },
    ],
  })
  await show([LOCAL, FAILED, WARNED, unreachable("far", {}), retrying])
  await waitFor(async () =>
    expect((await count())?.getAttribute("aria-label")).toBe("2 hosts with failures"),
  )
  expect((await count())?.dataset.tone).toBe("danger")
  expect((await count())?.textContent).toBe("2")
})

it("has no reconnect or other management action, and opens the Hosts page from Manage hosts", async () => {
  stubHosts([LOCAL, FAILED, unreachable("far", {})])
  const { location } = renderScreen(<HostPicker />)
  const user = await open()

  const menu = screen.getByRole("menu")
  expect(within(menu).queryAllByRole("button")).toEqual([])
  const actions = within(menu)
    .getAllByRole("menuitem")
    .map((item) => item.getAttribute("aria-label") ?? item.textContent)
  expect(actions).toEqual([
    "Hide sync problems of box",
    "Copy skill coding",
    "Copy repository acme/widgets",
    "Copy workflow develop",
    "Copy skill review",
    "Manage hosts",
  ])

  await user.click(within(menu).getByRole("menuitem", { name: "Manage hosts" }))
  await waitFor(() => expect(location.url).toBe("/hosts"))
})

it("reaches each row, each open control and each copy control by the keyboard", async () => {
  stubHosts([LOCAL, FAILED, WARNED])
  const user = userEvent.setup({ delay: null })
  renderScreen(<HostPicker />)
  ;(await screen.findByRole("button", { name: "Host" })).focus()
  await user.keyboard("{ArrowDown}")
  await screen.findAllByRole("menuitemradio")

  const reached: string[] = []
  const name = () => {
    const at = document.activeElement as HTMLElement
    return (
      at.getAttribute("aria-label") ??
      at.textContent?.match(/^(All hosts|local|box|calm|Manage hosts)/)?.[0] ??
      ""
    )
  }
  await waitFor(() => expect(name()).toBe("All hosts"))
  for (let step = 0; step < 11; step += 1) {
    reached.push(name())
    await user.keyboard("{ArrowDown}")
  }
  expect(reached).toEqual([
    "All hosts",
    "local",
    "box",
    "Hide sync problems of box",
    "Copy skill coding",
    "Copy repository acme/widgets",
    "Copy workflow develop",
    "Copy skill review",
    "calm",
    "Show sync problems of calm",
    "Manage hosts",
  ])
})

it("keeps the relative times and the retry countdown current while the drop down is open", async () => {
  freeze(true)
  stubHosts([LOCAL, FAILED])
  const user = userEvent.setup({ delay: null, advanceTimers: vi.advanceTimersByTime })
  renderScreen(<HostPicker />)
  const trigger = await screen.findByRole("button", { name: "Host" })
  trigger.focus()
  await user.keyboard("{ArrowDown}")
  await screen.findAllByRole("menuitemradio")

  expect(within(row("box")).getByText("Sync failed · 3 problems · next retry in 40 s")).toBeTruthy()
  const box = screen.getByRole("region", { name: "Sync problems of box" })
  expect(within(box).getByText("3 min ago")).toBeTruthy()

  act(() => vi.advanceTimersByTime(10_000))
  expect(within(row("box")).getByText("Sync failed · 3 problems · next retry in 30 s")).toBeTruthy()

  act(() => vi.advanceTimersByTime(50_000))
  expect(within(row("box")).getByText("Sync failed · 3 problems · retrying now")).toBeTruthy()
  expect(within(box).getByText("4 min ago")).toBeTruthy()
})
