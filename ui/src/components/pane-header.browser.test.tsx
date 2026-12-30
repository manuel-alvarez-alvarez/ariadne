/**
 * The header and the tabs of the panels in real layout: the title row holds the
 * actions and the controls of the frame, and the tabs stay in view.
 */

import { QueryClientProvider } from "@tanstack/react-query"
import { render, screen, within } from "@testing-library/react"
import { MemoryRouter } from "react-router-dom"
import { beforeEach, expect, it } from "vitest"
import { page } from "vitest/browser"

import { createQueryClient } from "@/api"
import { DetailPanels } from "@/components/detail-panels"
import { InspectorLayoutContext } from "@/components/inspector-layout-context"
import { TooltipProvider } from "@/components/ui/tooltip"
import { useSettingsStore } from "@/stores/settings"
import { frames } from "@/test/browser-frames"
import { daemonFetch } from "@/test/browser-setup"
import { stubEventSource } from "@/test/event-source"
import { aGoal, anAgentEvent, aSession, aSessionPage, aTask, aTaskPage } from "@/test/fixtures"
import { pull } from "@/test/pull-request"

const LONG = Array.from({ length: 80 }, (_, index) => `Paragraph ${index + 1}`).join("\n\n")
const TITLE = "A title that is far too long for the title row of a narrow panel to show"
const goal = aGoal({ id: "g1", title: TITLE, status: "active", description: LONG })
const task = aTask({ id: "t1", title: TITLE, goal_id: "g1", description: LONG })
const session = aSession({
  id: "s1",
  goal_id: "g1",
  task_id: "t1",
  pull_request_id: "p1",
  status: "running",
})
const request = { ...pull, id: "p1", title: TITLE, body: LONG }

beforeEach(() => {
  localStorage.clear()
  stubEventSource()
  useSettingsStore.setState({ panelWidth: 384, sessionFactsOpen: true })
  const events = Array.from({ length: 80 }, (_, index) =>
    // Two events of one kind in a row fold into one row.
    anAgentEvent({ id: `e${index}`, session_id: "s1", kind: index % 2 ? "stop" : "post_tool_use" }),
  )
  daemonFetch.mockImplementation(async (input) => {
    const { pathname } = new URL(input instanceof Request ? input.url : String(input))
    const answers: Record<string, unknown> = {
      "/v1/goals/g1": goal,
      "/v1/tasks/t1": task,
      "/v1/tasks": aTaskPage([]),
      "/v1/sessions": aSessionPage([session]),
      "/v1/sessions/s1": session,
      "/v1/events": events,
      "/v1/repositories": [],
    }
    if (pathname.includes("/pull-requests/")) return Response.json(request)
    return Response.json(answers[pathname] ?? [])
  })
})

/** Mount the pane of `route` in a shell that lets it pin. */
function mount(route: string) {
  const layout = { reserve: () => {}, pinned: false, setPinned: () => {} }
  render(
    <QueryClientProvider client={createQueryClient()}>
      <TooltipProvider>
        <MemoryRouter initialEntries={[route]}>
          <InspectorLayoutContext.Provider value={layout}>
            <DetailPanels />
          </InspectorLayoutContext.Provider>
        </MemoryRouter>
      </TooltipProvider>
    </QueryClientProvider>,
  )
}

async function openPane(): Promise<HTMLElement> {
  await screen.findByRole("heading", { level: 2 })
  const pane = document.querySelector<HTMLElement>('[data-slot="docked-pane"]') as HTMLElement
  // The pane slides in: its place counts only once it stands.
  await Promise.all(pane.getAnimations().map((each) => each.finished))
  return pane
}

const PANELS = [
  { name: "goal", route: "/goals?goal=g1&tab=description", menu: "More goal actions" },
  { name: "task", route: "/goals?task=t1&tab=description", menu: "More task actions" },
  { name: "session", route: "/goals?session=s1&tab=activity", menu: "More session actions" },
  {
    name: "pull request",
    route: "/forge/pull-requests?pr=repo:42",
    menu: "More pull request actions",
  },
  {
    name: "session of a goal",
    route: "/goals?goal=g1&session=s1&tab=activity",
    menu: "More session actions",
  },
  {
    name: "session of a task",
    route: "/goals?task=t1&session=s1&tab=activity",
    menu: "More session actions",
  },
  {
    name: "session of a pull request",
    route: "/forge/pull-requests?pr=repo:42&session=s1&tab=activity",
    menu: "More session actions",
  },
]

it.each(PANELS.flatMap((each) => [384, 768].map((width) => ({ ...each, width }))))(
  "draws the menu, Pin, Expand and Close, and no other icon, on the title row of the $name panel at $width px",
  async ({ route, menu, width }) => {
    useSettingsStore.setState({ panelWidth: width })
    await page.viewport(1280, 720)
    mount(route)
    const frame = await openPane()
    expect(frame.getBoundingClientRect().width).toBe(width)
    const pane = within(frame)
    const first = await pane.findByRole("button", { name: menu })
    await frames()

    const title = pane.getByRole("heading", { level: 2 })
    const row = [
      title,
      first,
      ...["Pin inspector", "Expand the panel", "Close"].map((name) =>
        pane.getByRole("button", { name }),
      ),
    ].map((each) => each.getBoundingClientRect())
    const centre = (box: DOMRect) => Math.round((box.top + box.bottom) / 2)
    for (const box of row) expect(Math.abs(centre(box) - centre(row[1] as DOMRect))).toBeLessThan(2)
    // Left to right in the order of the row, and none over the one before it.
    for (const [index, box] of row.entries())
      if (index > 0) expect(box.left).toBeGreaterThanOrEqual((row[index - 1] as DOMRect).right)
    // One size, and the title keeps some room in the narrowest panel.
    for (const box of row.slice(1)) expect([box.width, box.height]).toEqual([28, 28])
    expect((row[0] as DOMRect).width).toBeGreaterThan(80)

    // Every button on the line of the title, by its place and not by its markup.
    const onRow = [...frame.querySelectorAll('[data-slot="pane-header"] button')].filter(
      (each) => Math.abs(centre(each.getBoundingClientRect()) - centre(row[1] as DOMRect)) < 2,
    )
    expect(onRow.map((each) => each.getAttribute("aria-label"))).toEqual([
      menu,
      "Pin inspector",
      "Expand the panel",
      "Close",
    ])

    // Nothing is above the header but the padding of the pane and its breadcrumb.
    const header = frame.querySelector('[data-slot="pane-header"]')
    expect(header).toBe(frame.firstElementChild)
    const close = pane.getByRole("button", { name: "Close" })
    expect([...(header as Element).querySelectorAll("button, a[href]")].at(-1)).toBe(close)
  },
)

it.each(PANELS)(
  "keeps the tabs of the $name panel in view as its body scrolls",
  async ({ route }) => {
    await page.viewport(1280, 720)
    mount(route)
    const pane = await openPane()
    const tabs = await within(pane).findByRole("tablist")
    const body = pane.querySelector<HTMLElement>('[data-slot="pane-body"]') as HTMLElement
    await expect.poll(() => body.scrollHeight - body.clientHeight).toBeGreaterThan(400)

    body.scrollTop = body.scrollHeight
    await frames()

    expect(body.scrollTop).toBeGreaterThan(400)
    const at = tabs.getBoundingClientRect()
    const top = body.getBoundingClientRect().top
    expect(at.top).toBeGreaterThanOrEqual(top)
    expect(at.bottom).toBeLessThan(top + 60)
    // In view, not under the content: the tab is what a click there hits.
    const tab = within(tabs).getAllByRole("tab")[0] as HTMLElement
    const box = tab.getBoundingClientRect()
    expect(tab.contains(document.elementFromPoint(box.left + 8, box.top + 8))).toBe(true)
  },
)
