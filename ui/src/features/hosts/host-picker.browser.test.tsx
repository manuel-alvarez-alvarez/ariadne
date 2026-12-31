/**
 * The host picker's drop down in real layout, in Chromium and WebKit (desktop-app,
 * "Width of the host picker"): what jsdom cannot lay out. In a window as narrow as the
 * narrowest board, in the light and the dark theme, the drop down stays in
 * the window, a long message wraps inside its entry and does not widen the
 * drop down, a long list scrolls inside the drop down with the footer in
 * view, and the words of each state line read against the drop down.
 */

import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { render, screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { MemoryRouter } from "react-router-dom"
import { afterEach, expect, it } from "vitest"
import { page } from "vitest/browser"

import { HostPicker } from "@/components/host-picker"
import { TooltipProvider } from "@/components/ui/tooltip"
import { daemonFetch } from "@/test/browser-setup"

/** The narrowest board (desktop-app, "Narrowest board of the app"), in CSS pixels. */
const NARROWEST = Math.round(33.9 * 16)
/** The widest the drop down is drawn: 26rem. */
const WIDEST = 26 * 16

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

/** A message with no break in it, longer than any line of the drop down. */
const UNBROKEN = `/home/ariadne/.ariadne/skills/${"very-long-path-segment-".repeat(8)}SKILL.md`
/** A message of many words, several lines long. */
const LONG = `the host refused the push because ${"the checkout is busy and ".repeat(12)}it gave up`

function failure(item: string, message: string, minute: number) {
  return {
    kind: "failure",
    item,
    message,
    at: `2026-12-05T09:${String(minute).padStart(2, "0")}:00Z`,
    attempts: 3,
  }
}

/** A failed host with many problems, so its list is longer than the window. */
const FAILED = {
  ...LOCAL,
  name: "build-worker",
  kind: "direct",
  endpoint: "http://127.0.0.1:7676/worker",
  sync: {
    ...SYNC,
    state: "failed",
    error: "connection reset",
    last_in_sync_at: "2026-12-05T08:00:00Z",
    next_retry_at: "2099-01-01T00:00:00Z",
    problems: [
      failure(`skill ${UNBROKEN}`, UNBROKEN, 10),
      failure("repository acme/widgets", LONG, 11),
      ...Array.from({ length: 12 }, (_, index) => failure(`skill s${index}`, LONG, 20 + index)),
    ],
    missing_repositories: [{ id: "r", forge: "acme/gadgets" }],
    skipped_agents: [{ id: "gemini", command: "gemini-cli" }],
    skipped_permissions: 2,
  },
}

/** Hosts in the other states, each with its own words. */
const OTHERS = [
  {
    ...LOCAL,
    name: "fresh",
    kind: "direct",
    sync: { ...SYNC, last_in_sync_at: "2026-12-05T09:58:00Z" },
  },
  { ...LOCAL, name: "busy", kind: "direct", sync: { ...SYNC, state: "pending" } },
  { ...LOCAL, name: "later", kind: "direct", sync: { ...SYNC, state: "pending_restart" } },
  {
    ...LOCAL,
    name: "far",
    kind: "ssh",
    endpoint: null,
    status: "down",
    error: "ssh forward not started",
  },
]

afterEach(() => {
  document.documentElement.classList.remove("dark")
})

/** Mount the picker at the right end of a header as wide as the window, and open it. */
async function openAt(
  width: number,
  height: number,
  theme: "light" | "dark",
  others: object[] = OTHERS,
) {
  await page.viewport(width, height)
  if (theme === "dark") document.documentElement.classList.add("dark")
  daemonFetch.mockImplementation(async (input: RequestInfo | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(input, init)
    const path = new URL(request.url).pathname
    if (path === "/v1/hosts") return Response.json([LOCAL, FAILED, ...others])
    return Response.json([])
  })
  const client = new QueryClient({ defaultOptions: { queries: { retry: false, gcTime: 0 } } })
  render(
    <QueryClientProvider client={client}>
      <TooltipProvider delay={0}>
        <MemoryRouter>
          <header className="flex w-full justify-end bg-background p-2">
            <HostPicker />
          </header>
        </MemoryRouter>
      </TooltipProvider>
    </QueryClientProvider>,
  )
  await userEvent.click(await screen.findByRole("button", { name: "Host" }))
  await screen.findByRole("region", { name: "Sync problems of build-worker" })
  const menu = screen.getByRole("menu")
  // The popup zooms in: wait until it is drawn at its full size.
  await expect.poll(() => getComputedStyle(menu).transform).toMatch(/^(none|matrix\(1, 0, 0, 1,)/)
  return menu
}

function box(element: Element) {
  return element.getBoundingClientRect()
}

/** A CSS colour as sRGB, through a canvas, whatever space the browser computed it in. */
function rgb(color: string): [number, number, number] {
  const canvas = document.createElement("canvas")
  canvas.width = 1
  canvas.height = 1
  const context = canvas.getContext("2d") as CanvasRenderingContext2D
  context.fillStyle = color
  context.fillRect(0, 0, 1, 1)
  const [r, g, b] = context.getImageData(0, 0, 1, 1).data
  return [r ?? 0, g ?? 0, b ?? 0]
}

/** The WCAG contrast of two colours. */
function contrast(a: string, b: string): number {
  const luminance = (color: string) => {
    const [r, g, b] = rgb(color).map((channel) => {
      const c = channel / 255
      return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4
    })
    return 0.2126 * (r ?? 0) + 0.7152 * (g ?? 0) + 0.0722 * (b ?? 0)
  }
  const [light, dark] = [luminance(a), luminance(b)].sort((x, y) => y - x)
  return ((light ?? 0) + 0.05) / ((dark ?? 0) + 0.05)
}

for (const theme of ["light", "dark"] as const) {
  it(`stays in a window as narrow as the narrowest board, and wraps a long message, in the ${theme} theme`, async () => {
    const menu = await openAt(NARROWEST, 720, theme)
    const drawn = box(menu)
    expect(drawn.width).toBeLessThanOrEqual(WIDEST + 1)
    expect(drawn.left).toBeGreaterThanOrEqual(0)
    expect(drawn.right).toBeLessThanOrEqual(NARROWEST + 1)
    // Nothing scrolls sideways.
    for (const each of [menu, ...menu.querySelectorAll<HTMLElement>("*")]) {
      if (getComputedStyle(each).overflowX === "visible") continue
      expect(each.scrollWidth, "nothing scrolls sideways").toBeLessThanOrEqual(each.clientWidth + 1)
    }

    // The unbroken message and the long one wrap inside their entry.
    const region = screen.getByRole("region", { name: "Sync problems of build-worker" })
    for (const text of [UNBROKEN, LONG]) {
      const message = [...region.querySelectorAll("li[data-problem] > span")].find(
        (span) => span.textContent === text,
      ) as HTMLElement
      const lineHeight = Number.parseFloat(getComputedStyle(message).lineHeight)
      expect(box(message).height, "the message wraps").toBeGreaterThan(lineHeight * 1.5)
      const entry = box(message.closest("li") as Element)
      expect(box(message).right).toBeLessThanOrEqual(entry.right + 1)
      expect(entry.right).toBeLessThanOrEqual(box(region).right + 1)
    }
  })

  it(`scrolls a long list inside the drop down with the footer in view, in the ${theme} theme`, async () => {
    const menu = await openAt(NARROWEST, 600, theme)
    const drawn = box(menu)
    expect(drawn.bottom).toBeLessThanOrEqual(600 + 1)
    const scroller = menu.firstElementChild as HTMLElement
    expect(scroller.scrollHeight).toBeGreaterThan(scroller.clientHeight)
    expect(getComputedStyle(scroller).overflowY).toBe("auto")

    const footer = screen.getByRole("menuitem", { name: "Manage hosts" })
    expect(box(footer).bottom).toBeLessThanOrEqual(drawn.bottom + 1)
    expect(box(footer).top).toBeGreaterThanOrEqual(box(scroller).bottom - 1)

    // The last entry comes into view by the scroll of the list alone.
    const last = [...menu.querySelectorAll("li[data-problem]")].at(-1) as HTMLElement
    scroller.scrollTop = scroller.scrollHeight
    await expect.poll(() => box(last).bottom <= box(scroller).bottom + 1).toBe(true)
    expect(box(menu).top).toBe(drawn.top)
  })

  it(`draws the words of each state line legibly on the drop down, in the ${theme} theme`, async () => {
    const menu = await openAt(1100, 900, theme)
    const background = getComputedStyle(menu).backgroundColor
    const lines = [...menu.querySelectorAll<HTMLElement>("[data-sync-state]")]
    expect(lines.map((line) => line.dataset.syncState)).toEqual([
      "source",
      "failed",
      "in_sync",
      "syncing",
      "restart",
      "unreachable",
    ])
    for (const line of lines) {
      const words = line.lastElementChild as HTMLElement
      expect(
        contrast(getComputedStyle(words).color, background),
        `${line.dataset.syncState} reads`,
      ).toBeGreaterThanOrEqual(4.5)
      const icon = line.querySelector("svg") as SVGElement
      expect(box(icon).width).toBeGreaterThan(0)
      // The icon sits on the line of the words.
      expect(
        Math.abs(box(icon).top + box(icon).height / 2 - (box(words).top + box(words).height / 2)),
      ).toBeLessThan(4)
    }
  })
}

it("shows a long host name, its Held badge and its wait reason whole, at the narrowest board", async () => {
  const name = "desktop-build-worker-west-".repeat(3)
  const held = {
    ...LOCAL,
    name,
    kind: "direct",
    pressure: { level: "hold", cpu: "ok", load: "ok", memory: "hold", swap: "ok", disk: "ok" },
    held: true,
    held_reason: "memory 92 %",
  }
  const menu = await openAt(NARROWEST, 720, "light", [held])
  const row = menu.querySelector(`[data-host-row="${name}"] [role="menuitemradio"]`) as HTMLElement
  for (const text of [name, "Held", "New work waits: memory 92 %"]) {
    const line = within(row).getByText(text)
    expect(line.scrollWidth, `${text} is not cut`).toBeLessThanOrEqual(line.clientWidth + 1)
    expect(line.scrollHeight, `${text} is not cut`).toBeLessThanOrEqual(line.clientHeight + 1)
    expect(box(line).left).toBeGreaterThanOrEqual(box(row).left)
    expect(box(line).right).toBeLessThanOrEqual(box(row).right + 1)
  }
})
