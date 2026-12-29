/**
 * Both sessions tables in real layout, in Chromium and WebKit (spec 015, rule
 * 138): in a narrow window the row menu stays at the right edge and opens.
 */

import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { render, screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { MemoryRouter } from "react-router-dom"
import { expect, it } from "vitest"

import { TooltipProvider } from "@/components/ui/tooltip"
import { daemonFetch } from "@/test/browser-setup"
import { aSession, aSessionPage } from "@/test/fixtures"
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
