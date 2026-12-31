/**
 * The Hosts table in real layout, in Chromium and WebKit (desktop-app, "Hosts screen"):
 * what jsdom cannot lay out. The wide columns fit with the longest values. Below
 * 60rem each row stacks its cells, with a word before each pill, the meters and
 * the daemon facts, and nothing scrolled or cut. Every row action takes a click.
 */

import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { act, render, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, expect, it } from "vitest"
import { page } from "vitest/browser"

import { TooltipProvider } from "@/components/ui/tooltip"
import { useHostStreamStore } from "@/stores/stream"
import { daemonFetch } from "@/test/browser-setup"
import { hostRow } from "@/test/host-row"
import { HostsPage } from "./hosts-page"

/** The narrowest window (900px) less the open sidebar and the screen's padding. */
const NARROWEST_WINDOW = 900 - 12 * 16 - 2 * 16
/**
 * The narrowest board (desktop-app, "Narrowest board of the app"): the screen beside a pinned pane.
 */
const NARROWEST_BOARD = 33.9 * 16
/** The widest table that still folds is under 60rem; from here the columns lie side by side. */
const THRESHOLD = 60 * 16
const WIDE = 1300

const SYNC = { state: "in_sync", error: null, missing_repositories: [], skipped_permissions: 0 }
const LOCAL = {
  name: "local",
  kind: "local",
  status: "ready",
  endpoint: "http://127.0.0.1:7676",
  error: null,
  remote: null,
  sync: SYNC,
}
const WORKER = {
  ...LOCAL,
  name: "build-worker",
  kind: "ssh",
  endpoint: "http://127.0.0.1:7676/worker",
  sync: { ...SYNC, state: "failed", next_retry_at: "2099-01-01T00:00:00Z" },
}
/** Every value at its longest, with no break in the name, the address or the error. */
const LONG_NAME = `desktop-build-worker-${"x".repeat(43)}`
const LONG = {
  ...WORKER,
  name: LONG_NAME,
  endpoint: `http://127.0.0.1:7676/${"worker".repeat(14)}`,
  error: `The daemon refused the request: https://docs.example.com/${"refused".repeat(20)}`,
  held: true,
  held_reason: "memory 92 %",
  stats: {
    sampled_at: "2026-11-29T10:15:30Z",
    cpu_percent: 100,
    load_per_core: 0.85,
    cores: 8,
    memory_used_percent: 92,
    memory_total_bytes: 16e9,
    memory_available_bytes: 1e9,
    swap_used_bytes: 0,
    disk_free_bytes: 1e9,
    disk_total_bytes: 5e11,
  },
  pressure: { level: "hold", cpu: "ok", load: "ok", memory: "hold", swap: "ok", disk: "ok" },
}
/** The longest words of the two states that no reachable host has. */
const AWAY = {
  ...WORKER,
  name: "away",
  endpoint: "/run/ariadned.sock",
  sync: { ...SYNC, state: "pending" },
}
/** A saved setup that is complete, so the worker's row also has Update. */
const SETUP = {
  name: "build-worker",
  ssh: "ariadne@build-worker.example.com",
  state: "complete",
  operation: "setup",
  steps: [],
}
const STOPPED = {
  name: "builder",
  ssh: "ssh://ariadne@builder.example.com:2222",
  state: "incomplete",
  operation: "update",
  steps: [{ name: "service", title: "Start", complete: false, skipped: false, error: "no health" }],
}

const ACTIONS = ["Update", "Reconnect", "Sync now", "View logs", "Edit", "Remove"]

/** The path of each request that writes, in order. */
let posted: string[] = []

async function mount(width: number, theme = "light") {
  await page.viewport(Math.max(width + 40, 640), 900)
  if (theme === "dark") document.documentElement.classList.add("dark")
  posted = []
  daemonFetch.mockImplementation(async (input: RequestInfo | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(input, init)
    const path = new URL(request.url).pathname
    if (request.method === "POST") posted.push(path)
    if (path === "/v1/hosts") return Response.json([LOCAL, WORKER, LONG, AWAY])
    if (path === "/v1/host-setups") return Response.json([SETUP, STOPPED])
    if (request.method === "POST") return Response.json(WORKER, { status: 202 })
    return Response.json([])
  })
  const client = new QueryClient({ defaultOptions: { queries: { retry: false, gcTime: 0 } } })
  render(
    <QueryClientProvider client={client}>
      <TooltipProvider delay={0}>
        <div className="bg-background" style={{ width: `${width}px` }}>
          <HostsPage />
        </div>
      </TooltipProvider>
    </QueryClientProvider>,
  )
  await waitFor(() => expect(hostRow("builder")).toBeTruthy())
  act(() => {
    const streams = useHostStreamStore.getState()
    streams.markHeartbeat(LONG_NAME, {
      version: "0.10.12-rc.1+20261231.abcdef0",
      started_at: "2026-01-01T00:00:00Z",
    })
    streams.markOpen(LONG_NAME)
  })
}

afterEach(() => {
  document.documentElement.classList.remove("dark")
  useHostStreamStore.setState({ streams: {} })
})

const box = (element: Element) => element.getBoundingClientRect()

type Cells = [HTMLElement, HTMLElement, HTMLElement, HTMLElement, HTMLElement, HTMLElement]

/** The cells of a row: Host, State, Load, Daemon, Problem, Actions. */
function cellsOf(name: string): Cells {
  const cells = [...hostRow(name).querySelectorAll("td")]
  expect(cells).toHaveLength(6)
  return cells as HTMLElement[] as Cells
}

/** Whether a pointer at the middle of `element` reaches it. */
function takesClick(element: Element): boolean {
  const { left, top, width, height } = box(element)
  return element.contains(document.elementFromPoint(left + width / 2, top + height / 2))
}

/** Nothing scrolls sideways, and every text and part is whole inside its cell. */
function expectNothingCut() {
  const port = document.querySelector("[data-slot=table-container]") as HTMLElement
  expect(port.scrollWidth).toBeLessThanOrEqual(port.clientWidth)
  for (const row of document.querySelectorAll("tr[data-table-row]")) {
    const outer = box(row)
    for (const cell of row.querySelectorAll("td")) {
      const edge = box(cell)
      expect(edge.left).toBeGreaterThanOrEqual(outer.left - 1)
      expect(edge.right).toBeLessThanOrEqual(outer.right + 1)
      for (const part of cell.querySelectorAll<HTMLElement>("*")) {
        const drawn = box(part)
        if (drawn.width === 0 || part.closest("svg, .sr-only")) continue
        expect(drawn.left, `"${part.textContent}" starts in its cell`).toBeGreaterThanOrEqual(
          edge.left - 1,
        )
        expect(drawn.right, `"${part.textContent}" ends in its cell`).toBeLessThanOrEqual(
          edge.right + 1,
        )
        // An inline part has no client width of its own.
        if (part.clientWidth > 0)
          expect(part.scrollWidth, `"${part.textContent}" is whole`).toBeLessThanOrEqual(
            part.clientWidth + 1,
          )
      }
    }
  }
}

/** The word drawn on the line of `part`, before it. */
function wordBefore(part: Element): string | null {
  const cell = part.closest("td") as HTMLElement
  const words = [...cell.querySelectorAll("[data-pill-word]")].filter((word) => {
    const [a, b] = [box(word), box(part)]
    return a.width > 0 && a.right <= b.left && a.top < b.bottom && a.bottom > b.top
  })
  return words.at(-1)?.textContent ?? null
}

const NAMES = ["local", "build-worker", LONG_NAME, "away", "builder"]

for (const width of [THRESHOLD, WIDE])
  it(`fits the columns side by side in ${width} pixels, with the longest values`, async () => {
    await mount(width)
    const heads = [...document.querySelectorAll("th")]
    expect(heads.map((head) => head.textContent)).toEqual([
      "Host",
      "State",
      "Load",
      "Daemon",
      "Problem",
      "Actions",
    ])
    for (const head of heads.slice(0, 5)) expect(box(head).height).toBeGreaterThan(20)
    for (const name of NAMES) {
      const cells = cellsOf(name)
      for (const [index, cell] of cells.map(box).entries())
        if (index > 0) {
          const before = box(cells[index - 1] as Element)
          expect(cell.left).toBeGreaterThanOrEqual(before.right - 1)
          expect(cell.top).toBe(before.top)
        }
      // Wide enough to be a sentence rather than a word per line.
      expect(box(cells[4]).width).toBeGreaterThanOrEqual(160)
      for (const word of hostRow(name).querySelectorAll("[data-pill-word]"))
        expect(box(word).width).toBe(0)
    }
    expect(cellsOf("local")[4].textContent).toBe("-")
    expect(box(cellsOf("local")[4]).width).toBeGreaterThan(0)
    expectNothingCut()
  })

for (const [place, width] of [
  ["the narrowest window", NARROWEST_WINDOW],
  ["the narrowest board", NARROWEST_BOARD],
  ["one pixel under 60rem", THRESHOLD - 1],
] as const)
  for (const theme of ["light", "dark"])
    it(`folds each host row at ${place}, in the ${theme} theme, with a word before each fact and nothing scrolled or cut`, async () => {
      await mount(width, theme)
      // No headings: they are for screen readers alone.
      expect(box(document.querySelector("thead") as Element).height).toBeLessThanOrEqual(1)
      for (const name of NAMES) {
        const [host, state, load, daemon, problem, actions] = cellsOf(name).map(box) as [
          DOMRect,
          DOMRect,
          DOMRect,
          DOMRect,
          DOMRect,
          DOMRect,
        ]
        const drawn = [host, state, load, daemon, ...(problem.height > 0 ? [problem] : [])]
        for (const [index, below] of drawn.entries())
          if (index > 0) {
            const above = drawn[index - 1] as DOMRect
            expect(below.top).toBeGreaterThanOrEqual(above.bottom)
            expect(below.left).toBe(above.left)
          }
        // The menu ends the row, on the line of the last cell.
        const last = drawn.at(-1) as DOMRect
        expect(actions.left).toBeGreaterThanOrEqual(last.right)
        expect(actions.top).toBeLessThan(last.bottom)
        expect(actions.bottom).toBeGreaterThan(last.top)
      }
      const problemHeight = (name: string) => box(cellsOf(name)[4]).height
      expect(problemHeight("local")).toBe(0)
      expect(problemHeight("build-worker")).toBe(0)
      expect(problemHeight(LONG_NAME)).toBeGreaterThan(0)
      expectNothingCut()

      const words = (name: string) =>
        [...cellsOf(name)[1].querySelectorAll("[role=group]")].map((pill) => [
          wordBefore(pill),
          pill.textContent,
        ])
      expect(words(LONG_NAME)).toEqual([
        ["Status", "ready"],
        ["Hold", "Held"],
        ["Sync", "Sync failed"],
      ])
      expect(words("away")).toEqual([
        ["Status", "not reachable"],
        ["Sync", "Waiting for host"],
      ])
      expect(words("builder")).toEqual([["Status", "Update incomplete"]])
      const [, , load, daemon] = cellsOf(LONG_NAME)
      expect(wordBefore(load.querySelector("[data-meter=Memory]") as Element)).toBe("Load")
      const facts = within(daemon).getByText(/^0\.10\.12-rc\.1.* · up /)
      expect(wordBefore(facts)).toBe("Daemon")
    })

for (const [name, width] of [
  ["the narrowest window", NARROWEST_WINDOW],
  ["the narrowest board", NARROWEST_BOARD],
] as const) {
  it(`keeps every row action in view and usable at ${name}`, async () => {
    await mount(width)
    const trigger = screen.getByRole("button", { name: "Actions for build-worker" })
    expect(takesClick(trigger)).toBe(true)

    const user = userEvent.setup({ delay: null })
    await user.click(trigger)
    const menu = await screen.findByRole("menu")
    expect(
      within(menu)
        .getAllByRole("menuitem")
        .map((item) => item.textContent),
    ).toEqual(ACTIONS)
    await user.click(within(menu).getByRole("menuitem", { name: "Sync now" }))
    await expect.poll(() => posted).toEqual(["/v1/hosts/build-worker/sync"])
  })
}
