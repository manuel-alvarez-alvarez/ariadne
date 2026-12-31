/**
 * Both sessions tables in real layout, in Chromium and WebKit (desktop-app,
 * "Shared look of the application tables"): in a narrow window the row menu stays at the right edge
 * and opens. The Sessions screen reads its next page at the end of a scroll.
 */

import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { render, screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { MemoryRouter } from "react-router-dom"
import { expect, it } from "vitest"
import { userEvent as realInput } from "vitest/browser"

import { DetailPanels } from "@/components/detail-panels"
import { TooltipProvider } from "@/components/ui/tooltip"
import { frames } from "@/test/browser-frames"
import { daemonFetch } from "@/test/browser-setup"
import { aSession, aSessionPage } from "@/test/fixtures"
import { aSnapshot } from "@/test/trajectory"
import { SessionsList } from "./sessions-list"
import { SessionsPage } from "./sessions-page"

const SESSION = aSession({ goal_id: null, task_id: null, status: "running" })

it.each([
  ["the Sessions screen", <SessionsPage key="screen" />],
  ["a panel", <SessionsList key="panel" host="local" filters={{}} onSelect={() => {}} />],
])("pins the row menu of %s while it scrolls sideways", async (_name, table) => {
  daemonFetch.mockImplementation(async (input) => {
    const url = input instanceof Request ? input.url : input
    return Response.json(new URL(url).pathname === "/v1/sessions" ? aSessionPage([SESSION]) : [])
  })
  const client = new QueryClient({ defaultOptions: { queries: { retry: false, gcTime: 0 } } })
  render(
    <QueryClientProvider client={client}>
      <TooltipProvider delay={0}>
        <MemoryRouter initialEntries={["/sessions"]}>
          <div className="bg-background" style={{ width: "320px" }}>
            {table}
          </div>
        </MemoryRouter>
      </TooltipProvider>
    </QueryClientProvider>,
  )
  const trigger = await screen.findByRole("button", { name: `Actions for ${SESSION.id}` })
  const scroller = screen.getByRole("table", { name: "Sessions" }).parentElement as HTMLElement
  const cell = trigger.closest("td") as HTMLElement
  expect(scroller.scrollWidth).toBeGreaterThan(scroller.clientWidth)

  for (const scrolled of [0, scroller.scrollWidth / 2, scroller.scrollWidth]) {
    scroller.scrollLeft = scrolled
    const edge = scroller.getBoundingClientRect().right
    expect(Math.abs(cell.getBoundingClientRect().right - edge)).toBeLessThan(1)
    const { left, top, width, height } = trigger.getBoundingClientRect()
    expect(trigger.contains(document.elementFromPoint(left + width / 2, top + height / 2))).toBe(
      true,
    )
  }

  await userEvent.setup({ delay: null }).click(trigger)
  expect(
    within(await screen.findByRole("menu"))
      .getAllByRole("menuitem")
      .map((item) => item.getAttribute("aria-label")),
  ).toEqual(["Open", "Copy session ID", "Open console", "Open web console", "Switch", "Kill"])
})

it("reads one more page each time the reader scrolls to the end of the Sessions screen", async () => {
  const sessions = Array.from({ length: 130 }, (_, index) => ({
    ...SESSION,
    id: `01JMANY${String(index).padStart(19, "0")}`,
    last_activity_at: new Date(Date.UTC(2026, 10, 10) - index * 60_000).toISOString(),
  }))
  const asked: (string | null)[] = []
  daemonFetch.mockImplementation(async (input) => {
    const url = new URL(input instanceof Request ? input.url : input)
    if (url.pathname !== "/v1/sessions") return Response.json([])
    asked.push(url.searchParams.get("cursor"))
    const start = Number(url.searchParams.get("cursor") ?? 0)
    const end = start + Number(url.searchParams.get("limit"))
    return Response.json(
      aSessionPage(sessions.slice(start, end), {
        total: sessions.length,
        next_cursor: end < sessions.length ? String(end) : null,
      }),
    )
  })
  const client = new QueryClient({ defaultOptions: { queries: { retry: false, gcTime: 0 } } })
  render(
    <QueryClientProvider client={client}>
      <TooltipProvider delay={0}>
        <MemoryRouter initialEntries={["/sessions"]}>
          <main style={{ height: "500px", overflowY: "auto" }}>
            <SessionsPage />
          </main>
        </MemoryRouter>
      </TooltipProvider>
    </QueryClientProvider>,
  )
  const main = screen.getByRole("main")
  const drawn = () => main.querySelectorAll("tr[data-table-row]").length

  await expect.poll(drawn).toBe(50)
  await frames(5)
  expect(asked).toEqual([null])

  main.scrollTop = main.scrollHeight / 3
  await frames(5)
  expect(asked).toEqual([null])

  main.scrollTop = main.scrollHeight
  await expect.poll(drawn).toBe(100)
  await frames(5)
  expect(asked).toEqual([null, "50"])

  main.scrollTop = main.scrollHeight
  await expect.poll(drawn).toBe(130)
  expect(asked).toEqual([null, "50", "100"])
  expect(screen.getByText("130 of 130 sessions")).toBeTruthy()
})

/** The menu moves focus in an animation frame, which a busy WebKit can delay past the default second. */
const FOCUS = { timeout: 10_000 }

const ENDED = { ...SESSION, status: "exited" as const }
const SUCCESSOR = { ...SESSION, id: "01JSESSNEXT0000000000000S9" }

it.each([
  ["Open", "pointer", SESSION],
  ["Open", "keyboard", SESSION],
  ["Open web console", "pointer", SESSION],
  ["Resume", "pointer", ENDED],
  ["Switch", "pointer", SESSION],
] as const)(
  "returns focus to the row menu from a session panel opened by %s with the %s",
  async (item, input, session) => {
    daemonFetch.mockImplementation(async (input, init) => {
      const request = input instanceof Request ? input : new Request(input, init)
      const { pathname } = new URL(request.url)
      if (pathname === "/v1/sessions") return Response.json(aSessionPage([session]))
      if (pathname.endsWith("/trajectory")) return Response.json(aSnapshot([]))
      if (pathname.endsWith("/switch") || pathname.endsWith(SUCCESSOR.id))
        return Response.json(SUCCESSOR)
      if (pathname.endsWith("/resume") || pathname.endsWith(SESSION.id))
        return Response.json(SESSION)
      return Response.json([])
    })
    const client = new QueryClient({ defaultOptions: { queries: { retry: false, gcTime: 0 } } })
    render(
      <QueryClientProvider client={client}>
        <TooltipProvider delay={0}>
          <MemoryRouter initialEntries={["/sessions"]}>
            <SessionsPage />
            <DetailPanels />
          </MemoryRouter>
        </TooltipProvider>
      </QueryClientProvider>,
    )
    const user = userEvent.setup({ delay: null })
    const trigger = await screen.findByRole("button", { name: `Actions for ${session.id}` })
    if (input === "keyboard") {
      trigger.focus()
      await realInput.keyboard("{Enter}")
      const open = await screen.findByRole("menuitem", { name: item })
      await expect.poll(() => document.activeElement, FOCUS).toBe(open)
      await realInput.keyboard("{Enter}")
    } else {
      await user.click(trigger)
      const menuItem = await screen.findByRole("menuitem", { name: item })
      await expect.poll(() => menuItem.getAttribute("aria-disabled")).not.toBe("true")
      await user.click(menuItem)
    }
    if (item === "Switch") {
      const dialog = within(await screen.findByRole("dialog", { name: "Switch session" }))
      await user.click(dialog.getByRole("button", { name: "Switch" }))
    }

    const pane = () => document.querySelector('[data-slot="docked-pane"]')
    await expect.poll(() => pane()?.contains(document.activeElement), FOCUS).toBe(true)
    await user.click(await screen.findByRole("button", { name: /^Close/ }))
    await expect.poll(pane, FOCUS).toBeNull()
    await expect.poll(() => document.activeElement, FOCUS).toBe(trigger)
  },
)
