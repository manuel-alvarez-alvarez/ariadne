/**
 * The Hosts table in real layout, in Chromium and WebKit (spec 015, rule 52):
 * what jsdom cannot lay out. In the narrowest window, with the sidebar open,
 * and in the narrowest board, every row action stays in view and takes a
 * click, before and after the table scrolls sideways.
 */

import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { render, screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { expect, it } from "vitest"
import { page } from "vitest/browser"

import { TooltipProvider } from "@/components/ui/tooltip"
import { daemonFetch } from "@/test/browser-setup"
import { HostsPage } from "./hosts-page"

/** The narrowest window (900px) less the open sidebar and the screen's padding. */
const NARROWEST_WINDOW = 900 - 12 * 16 - 2 * 16
/** The narrowest board (015 rule 2): the screen beside a pinned pane. */
const NARROWEST_BOARD = Math.round(33.9 * 16)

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
/** A saved setup that is complete, so the worker's row also has Update. */
const SETUP = {
  name: "build-worker",
  ssh: "ariadne@build-worker.example.com",
  state: "complete",
  operation: "setup",
  steps: [],
}

const ACTIONS = [
  "Update",
  "Reconnect build-worker",
  "Sync now build-worker",
  "View logs of build-worker",
  "Edit build-worker",
  "Remove build-worker",
]

/** Whether a pointer at the middle of `element` reaches it. */
function takesClick(element: Element): boolean {
  const { left, top, width, height } = element.getBoundingClientRect()
  return element.contains(document.elementFromPoint(left + width / 2, top + height / 2))
}

for (const [name, width] of [
  ["the narrowest window", NARROWEST_WINDOW],
  ["the narrowest board", NARROWEST_BOARD],
] as const) {
  it(`keeps every row action in view and usable at ${name}`, async () => {
    await page.viewport(900, 600)
    const posted: string[] = []
    daemonFetch.mockImplementation(async (input: RequestInfo | URL, init?: RequestInit) => {
      const request = input instanceof Request ? input : new Request(input, init)
      const path = new URL(request.url).pathname
      if (request.method === "POST") posted.push(path)
      if (path === "/v1/hosts") return Response.json([LOCAL, WORKER])
      if (path === "/v1/host-setups") return Response.json([SETUP])
      if (request.method === "POST") return Response.json(WORKER, { status: 202 })
      return Response.json([])
    })
    const client = new QueryClient({ defaultOptions: { queries: { retry: false, gcTime: 0 } } })
    render(
      <QueryClientProvider client={client}>
        <TooltipProvider delay={0}>
          <div data-testid="overview" className="bg-background" style={{ width: `${width}px` }}>
            <HostsPage />
          </div>
        </TooltipProvider>
      </QueryClientProvider>,
    )
    await screen.findByRole("button", { name: "Update" })
    const overview = screen.getByTestId("overview").getBoundingClientRect()
    const table = screen.getByRole("table")
    const scroller = table.parentElement as HTMLElement
    const row = within(table).getByRole("button", { name: "Update" }).closest("tr") as HTMLElement

    for (const scrolled of [0, scroller.scrollWidth]) {
      scroller.scrollLeft = scrolled
      for (const action of ACTIONS) {
        const button = within(row).getByRole("button", { name: action })
        const drawn = button.getBoundingClientRect()
        expect(drawn.left, action).toBeGreaterThanOrEqual(overview.left)
        expect(drawn.right, action).toBeLessThanOrEqual(overview.right + 1)
        expect(takesClick(button), `${action} takes a click`).toBe(true)
      }
    }
    // The pinned actions leave room to read the rest of the row beside them.
    const actions = row.lastElementChild as HTMLElement
    expect(actions.getBoundingClientRect().width).toBeLessThan(width / 2)

    await userEvent
      .setup({ delay: null })
      .click(within(row).getByRole("button", { name: "Sync now build-worker" }))
    await expect.poll(() => posted).toEqual(["/v1/hosts/build-worker/sync"])
  })
}
