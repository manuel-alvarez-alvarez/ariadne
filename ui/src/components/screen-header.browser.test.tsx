/**
 * The header of each screen that puts tabs, a count or its own actions in it:
 * one row, no control cut, and one style of title over the whole app.
 */

import { QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, render, screen, within } from "@testing-library/react"
import { createMemoryRouter, Navigate, RouterProvider } from "react-router-dom"
import { beforeEach, expect, it } from "vitest"
import { page, userEvent } from "vitest/browser"

import { type AttentionItemDto, createQueryClient, type HostDto } from "@/api"
import { AppShell } from "@/components/app-shell"
import { TooltipProvider } from "@/components/ui/tooltip"
import { ForgePage } from "@/features/forge/forge-page"
import { GoalsListPage } from "@/features/goals/goals-list-page"
import { PermissionsPage } from "@/features/permissions/permissions-page"
import { PullRequestsPage } from "@/features/pull-requests/pull-requests-page"
import { SkillsPage } from "@/features/skills/skills-page"
import { WorkflowsPage } from "@/features/workflows/workflows-page"
import { DashboardsPage } from "@/routes/dashboards"
import { useSettingsStore } from "@/stores/settings"
import { frames } from "@/test/browser-frames"
import { daemonFetch } from "@/test/browser-setup"
import { aGoal, aSessionPage, aSkill, aTask, aTaskPage, aWorkflow } from "@/test/fixtures"

const HOST = "build-machine-in-the-office"
const goal = aGoal({ id: "g1", title: "Header goal" })
const host: HostDto = {
  name: HOST,
  kind: "direct",
  status: "down",
  endpoint: null,
  error: null,
  remote: null,
  sync: { state: "failed", error: "down", missing_repositories: [], skipped_permissions: 0 },
}
const blockers: AttentionItemDto[] = Array.from({ length: 12 }, (_, index) => ({
  id: `b${index}`,
  producer: "recovery",
  reason: "access",
  summary: "The agent has no access",
  required_action: "Sign in again",
  since: "2026-12-30T10:00:00Z",
  affected: [{ kind: "goal", id: goal.id, label: goal.title }],
  target: { kind: "goal", goal_id: goal.id },
}))

beforeEach(() => {
  localStorage.clear()
  useSettingsStore.setState({ sidebarCollapsed: false, panelWidth: 576, hostFilter: HOST })
  daemonFetch.mockImplementation(async (input) => {
    const { pathname } = new URL(input instanceof Request ? input.url : String(input))
    const workflow = aWorkflow()
    const answers: Record<string, unknown> = {
      "/v1/hosts": [host],
      "/v1/goals": [goal],
      "/v1/goals/g1": goal,
      "/v1/tasks": aTaskPage([aTask({ id: "t1", goal_id: "g1" })]),
      "/v1/sessions": aSessionPage([]),
      "/v1/attention": { complete: true, items: blockers },
      "/v1/skills": [aSkill({ name: "coding", builtin: false })],
      "/v1/workflows": [workflow],
      "/v1/workflows/parse": { name: workflow.name, steps: workflow.steps },
      "/v1/forge/tunnel": { enabled: false, state: "off", since: "2026-12-30T10:00:00Z" },
      // No dashboard: its frame would load the whole app, out of reach of this stub.
      "/v1/dashboards": [],
    }
    return Response.json(answers[pathname] ?? [])
  })
})

function mount(entry: string) {
  const router = createMemoryRouter(
    [
      {
        path: "/",
        element: <AppShell />,
        children: [
          { path: "goals", element: <GoalsListPage />, handle: { title: "Goals" } },
          { path: "permissions", element: <PermissionsPage />, handle: { title: "Permissions" } },
          { path: "skills", element: <SkillsPage />, handle: { title: "Skills" } },
          { path: "workflows", element: <WorkflowsPage />, handle: { title: "Workflows" } },
          { path: "dashboards", element: <DashboardsPage />, handle: { title: "Dashboards" } },
          {
            path: "forge",
            element: <ForgePage />,
            handle: { title: "Forge" },
            children: [
              { index: true, element: <Navigate to="/forge/pull-requests" replace /> },
              { path: "pull-requests", element: <PullRequestsPage /> },
            ],
          },
        ],
      },
    ],
    { initialEntries: [entry] },
  )
  render(
    <QueryClientProvider client={createQueryClient()}>
      <TooltipProvider>
        <RouterProvider router={router} />
      </TooltipProvider>
    </QueryClientProvider>,
  )
  return document.querySelector("header") as HTMLElement
}

/** Change the document, so that Save and Discard join the header. */
async function edit() {
  await userEvent.click(await screen.findByRole("textbox", { name: "Document" }))
  await userEvent.keyboard("x")
}

const SCREENS = [
  { name: "Goals", route: "/goals", control: { role: "button", name: "New" } },
  { name: "Forge", route: "/forge/pull-requests", control: { role: "tab", name: /Issues/ } },
  { name: "Permissions", route: "/permissions", control: { role: "tab", name: "AI" } },
  {
    name: "Skills",
    route: "/skills?skill=coding",
    control: { role: "button", name: "Discard" },
    prepare: edit,
  },
  {
    name: "Workflows",
    route: `/workflows?workflow=${aWorkflow().name}`,
    control: { role: "button", name: "Discard" },
    prepare: edit,
  },
  {
    name: "Dashboards",
    route: "/dashboards",
    control: { role: "button", name: "More dashboard actions" },
  },
]

it.each(SCREENS)(
  "keeps the $name header one row high with its whole title and every control, at each width",
  async ({ name, route, control, prepare }) => {
    await page.viewport(1400, 800)
    const header = mount(route)
    const bar = within(header)
    await prepare?.()
    const own = await bar.findByRole(control.role, { name: control.name })
    await bar.findByRole("button", { name: "Host" })
    await bar.findByRole("button", { name: "Needs attention, 12 items" })
    const title = bar.getByRole("heading", { level: 1, name })

    // The sidebar takes 192px: the narrowest header is 576px, beside a pinned inspector.
    for (const width of [576, 767, 768, 1151, 1152, 1280]) {
      await page.viewport(width + 192, 800)
      await expect.poll(() => header.clientWidth).toBe(width)
      await frames()
      const at = `${width}px header`
      expect.soft(header.getBoundingClientRect().height, at).toBe(48)
      expect.soft(header.scrollWidth, at).toBe(header.clientWidth)
      expect.soft(title.scrollWidth, `title in a ${at}`).toBe(title.clientWidth)
      const box = own.getBoundingClientRect()
      expect.soft(box.left, at).toBeGreaterThanOrEqual(title.getBoundingClientRect().right)
      expect.soft(box.bottom, at).toBeLessThanOrEqual(48)
    }
  },
)

/** Mount the screen in the narrowest header, where the most controls are icons. */
async function mountNarrow({ route, control, prepare }: (typeof SCREENS)[number]) {
  await page.viewport(576 + 192, 800)
  const header = mount(route)
  await prepare?.()
  await within(header).findByRole(control.role, { name: control.name })
  await within(header).findByRole("button", { name: "Host" })
  await within(header).findByRole("button", { name: /^Needs attention/ })
  await expect.poll(() => header.clientWidth).toBe(576)
  await frames()
  return header
}

it.each(SCREENS)("gives each icon button of the $name header one size and a name", async (each) => {
  const header = await mountNarrow(each)
  const icons = [...header.querySelectorAll<HTMLElement>("button:not([role=tab])")].filter(
    (button) =>
      button.querySelector("svg") &&
      button.checkVisibility({ visibilityProperty: true }) &&
      button.getBoundingClientRect().width <= 40,
  )
  expect(icons.length).toBeGreaterThan(5)
  for (const button of icons) {
    const box = button.getBoundingClientRect()
    const name = button.getAttribute("aria-label") ?? button.textContent
    expect.soft(name).toBeTruthy()
    expect.soft([box.width, box.height], name ?? "").toEqual([32, 32])
  }
})

it.each([
  { on: 0, names: ["Collapse sidebar", "Filter by status", "Needs attention, 12 items"] },
  { on: 0, names: ["Host", "Search", "Change theme", "Settings"] },
  { on: 3, names: ["New skill", "Save", "Discard", "More skill actions"] },
  { on: 5, names: ["New dashboard", "More dashboard actions"] },
])("shows a tooltip on $names", async ({ on, names }) => {
  const header = await mountNarrow(SCREENS[on] as (typeof SCREENS)[number])
  for (const name of names) {
    await userEvent.hover(within(header).getByRole("button", { name }))
    await expect
      .poll(() => document.querySelector('[data-slot="tooltip-content"]')?.textContent)
      .toContain(name.split(",")[0])
  }
})

it("keeps the tabs of Forge and Permissions out of the body", async () => {
  await page.viewport(1400, 800)
  for (const route of ["/forge/pull-requests", "/permissions"]) {
    const header = mount(route)
    const tabs = await within(header).findByRole("tablist")
    const main = screen.getByRole("main", { name: "Overview" })
    expect(header.contains(tabs)).toBe(true)
    expect(main.contains(tabs)).toBe(false)
    document.body.replaceChildren()
  }
})

it("gives the pane, a dialog and the logs drawer the style of the screen title", async () => {
  await page.viewport(1400, 800)
  const header = mount("/goals?goal=g1")
  const style = (element: Element) => {
    const { fontFamily, fontSize, fontWeight, lineHeight } = getComputedStyle(element)
    return { fontFamily, fontSize, fontWeight, lineHeight }
  }
  const screenTitle = style(within(header).getByRole("heading", { level: 1 }))
  expect(style(await screen.findByRole("heading", { level: 2, name: "Header goal" }))).toEqual(
    screenTitle,
  )

  fireEvent.click(within(header).getByRole("button", { name: "Settings" }))
  const settings = await screen.findByRole("dialog", { name: "Settings" })
  expect(style(within(settings).getByRole("heading", { name: "Settings" }))).toEqual(screenTitle)
  fireEvent.click(within(settings).getAllByRole("button", { name: "Close" })[0] as HTMLElement)

  fireEvent.click(await screen.findByRole("button", { name: /logs/i }))
  const logs = await screen.findByRole("dialog", { name: /logs/i })
  expect(style(within(logs).getByRole("heading", { name: /logs/i }))).toEqual(screenTitle)
})
