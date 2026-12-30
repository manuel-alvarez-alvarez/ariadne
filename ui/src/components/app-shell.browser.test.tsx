import { QueryClientProvider } from "@tanstack/react-query"
import { render, screen, within } from "@testing-library/react"
import { createMemoryRouter, RouterProvider } from "react-router-dom"
import { beforeEach, expect, it } from "vitest"
import { page, userEvent } from "vitest/browser"

import { type AttentionItemDto, createQueryClient, type HostDto } from "@/api"
import { AppShell } from "@/components/app-shell"
import { TooltipProvider } from "@/components/ui/tooltip"
import { AgentsPage } from "@/features/agents/agents-page"
import { GoalsListPage } from "@/features/goals/goals-list-page"
import { SessionsPage } from "@/features/sessions/sessions-page"
import { useSettingsStore } from "@/stores/settings"
import { frames } from "@/test/browser-frames"
import { daemonFetch } from "@/test/browser-setup"
import { aGoal, aSessionPage, aTaskPage } from "@/test/fixtures"

const goal = aGoal({ id: "header-goal", title: "Header goal" })

beforeEach(() => {
  localStorage.clear()
  useSettingsStore.setState({ sidebarCollapsed: false, panelWidth: 576, hostFilter: "" })
  daemonFetch.mockImplementation(async (input) => {
    const { pathname } = new URL(input instanceof Request ? input.url : String(input))
    const answers: Record<string, unknown> = {
      "/v1/goals": [goal],
      "/v1/goals/header-goal": goal,
      "/v1/tasks": aTaskPage([]),
      "/v1/sessions": aSessionPage([]),
      "/v1/attention": { complete: true, items: [] },
      "/v1/models/ranking": { running: false, total: 0, ranked: 0, failed: [] },
    }
    return Response.json(answers[pathname] ?? [])
  })
})

function mountShell(entry = "/goals") {
  const router = createMemoryRouter(
    [
      {
        path: "/",
        element: <AppShell />,
        children: [
          { path: "goals", element: <GoalsListPage />, handle: { title: "Goals" } },
          { path: "agents", element: <AgentsPage />, handle: { title: "Agents" } },
          { path: "sessions", element: <SessionsPage />, handle: { title: "Sessions" } },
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
  return { header: screen.getByRole("banner"), router }
}

it("places the Goals view controls inline and leaves the Tasks line clear", async () => {
  await page.viewport(1400, 800)
  const header = within(mountShell().header)
  const board = within(await screen.findByRole("region", { name: "Goals board" }))
  expect(await header.findByRole("combobox", { name: "Group" })).toBeVisible()
  expect(await header.findByRole("switch", { name: "Tree" })).toBeVisible()
  await expect.poll(() => header.queryByRole("button", { name: /Filters/ })).toBeNull()
  expect(board.queryByRole("combobox", { name: "Group" })).toBeNull()
  expect(board.queryByRole("switch", { name: "Tree" })).toBeNull()
})

it("folds the controls by available width and counts active folded filters", async () => {
  await page.viewport(900, 800)
  const header = within(mountShell().header)
  const filters = await header.findByRole("button", { name: "Filters" })
  expect(header.getByRole("button", { name: "New" })).toBeVisible()
  await userEvent.click(filters)
  const popup = within(await screen.findByRole("dialog", { name: "Filters" }))
  await userEvent.click(await popup.findByRole("switch", { name: "Tree" }))
  expect(header.getByRole("button", { name: "Filters, 1 set" })).toBeVisible()
  await userEvent.keyboard("{Escape}")
  await page.viewport(1400, 800)
  await expect.poll(() => header.queryByRole("button", { name: /Filters/ })).toBeNull()
  expect(header.getByRole("switch", { name: "Tree" })).toBeChecked()
})

/** The blockers the attention button counts. */
function blockers(count: number): AttentionItemDto[] {
  return Array.from({ length: count }, (_, index) => ({
    id: `blocker-${index}`,
    producer: "recovery",
    reason: "access",
    summary: "The agent has no access",
    required_action: "Sign in again",
    since: "2026-12-30T10:00:00Z",
    affected: [{ kind: "goal", id: goal.id, label: goal.title }],
    target: { kind: "goal", goal_id: goal.id },
  }))
}

function showNamedHost(showAttention = true, name = "office", items: AttentionItemDto[] = []) {
  const host: HostDto = {
    name,
    kind: "direct",
    status: "down",
    endpoint: null,
    error: null,
    remote: null,
    sync: {
      state: "failed",
      error: "Host unavailable",
      missing_repositories: [],
      skipped_permissions: 0,
    },
  }
  const answer = daemonFetch.getMockImplementation()
  daemonFetch.mockImplementation(async (input, init) => {
    const { pathname } = new URL(input instanceof Request ? input.url : String(input))
    if (pathname === "/v1/hosts") return Response.json([host])
    if (pathname === "/v1/attention" && showAttention) {
      return Response.json({ complete: false, items })
    }
    return answer?.(input, init) ?? Response.json([])
  })
}

it("keeps the header one row high as the window and pinned inspector change width", async () => {
  showNamedHost()
  await page.viewport(1400, 800)
  const { header } = mountShell()
  await within(header).findByRole("img", { name: "1 host with failures" })
  await within(header).findByRole("button", { name: "Needs attention, 0 items" })
  const height = header.getBoundingClientRect().height
  expect(height).toBe(48)
  await userEvent.click(await screen.findByRole("link", { name: "Header goal" }))
  await userEvent.click(await screen.findByRole("button", { name: "Pin inspector" }))
  await expect.poll(() => header.getBoundingClientRect().width).toBeLessThan(800)
  expect(header.getBoundingClientRect().height).toBe(height)
  await page.viewport(1152, 800)
  await expect.poll(() => header.getBoundingClientRect().width).toBe(576)
  expect(header.getBoundingClientRect().height).toBe(height)
  await expect.poll(() => header.scrollWidth).toBe(header.clientWidth)
  const title = within(header).getByRole("heading", { name: "Goals" })
  const filters = await within(header).findByRole("button", { name: "Filters" })
  await expect
    .poll(() => filters.getBoundingClientRect().left - title.getBoundingClientRect().right)
    .toBeGreaterThanOrEqual(0)
  await page.viewport(900, 800)
  await expect.poll(() => header.getBoundingClientRect().width).toBe(708)
  expect(header.getBoundingClientRect().height).toBe(height)
  await expect.poll(() => header.scrollWidth).toBe(header.clientWidth)
})

it("applies a nested Sessions filter from the fold and preserves the URL", async () => {
  await page.viewport(900, 800)
  const { header, router } = mountShell("/sessions?q=build")
  const bar = within(header)
  expect(await bar.findByRole("textbox", { name: "Search titles" })).toHaveValue("build")
  await userEvent.click(await bar.findByRole("button", { name: "Filters" }))
  const filters = within(await screen.findByRole("dialog", { name: "Filters" }))
  await userEvent.click(await filters.findByRole("button", { name: "Filter by activity" }))
  await userEvent.click(await screen.findByRole("button", { name: "Last 7 days" }))
  await expect.poll(() => new URLSearchParams(router.state.location.search).has("since")).toBe(true)
  expect(await bar.findByRole("button", { name: "Filters, 1 set" })).toBeVisible()
  expect(new URLSearchParams(router.state.location.search).get("q")).toBe("build")
})

it("keeps the open Directory filter anchored as its value settles", async () => {
  showNamedHost(false)
  await page.viewport(1210, 800)
  const { header, router } = mountShell("/sessions")
  const bar = within(header)
  await bar.findByRole("button", { name: "Host" })
  // Directory is the last control inline here, so its growth has to fold a control.
  await expect.poll(() => bar.queryByRole("button", { name: /^Filter by activity/ })).toBeNull()
  await frames()
  const trigger = bar.getByRole("button", { name: "Filter by directory" })
  await userEvent.click(trigger)
  const input = await screen.findByRole("textbox", { name: "Working directory" })
  const directory = "/Users/me/dev/workspace/ariadne"
  await userEvent.fill(input, directory)
  await expect
    .poll(() => new URLSearchParams(router.state.location.search).get("dir"))
    .toBe(directory)

  // The value settles and widens the trigger, and Clear filters joins the strip.
  await frames(10)

  expect(bar.getByRole("button", { name: "Filter by directory" })).toBe(trigger)
  expect(input).toHaveFocus()
  const popup = screen.getByRole("dialog").getBoundingClientRect()
  const anchor = trigger.getBoundingClientRect()
  expect(popup.left).toBeLessThan(anchor.right)
  expect(popup.right).toBeGreaterThan(anchor.left)
  expect(anchor.left).toBeGreaterThan(header.getBoundingClientRect().left)
  expect(header.scrollWidth).toBe(header.clientWidth)

  await userEvent.keyboard("{Escape}")
  await expect.poll(() => bar.queryByRole("button", { name: "Filter by directory" })).toBeNull()
  await userEvent.click(await bar.findByRole("button", { name: "Filters, 1 set" }))
  const folded = within(await screen.findByRole("dialog", { name: "Filters" }))
  expect(folded.getByRole("button", { name: "Filter by directory" }).textContent).toContain(
    "ariadne",
  )
})

it.each(["All hosts", "build-machine-in-the-office"])(
  "fits the Goals title and fixed controls at intermediate widths with %s picked",
  async (pick) => {
    const all = pick === "All hosts"
    showNamedHost(true, all ? "office" : pick)
    useSettingsStore.setState({ hostFilter: all ? "" : pick })
    await page.viewport(920, 800)
    const { header } = mountShell()
    const bar = within(header)
    await bar.findByRole("button", { name: "Host" })
    await bar.findByRole("button", { name: "Needs attention, 0 items" })

    for (const width of [920, 940, 1000, 1060, 1100, 1151, 1152, 1200, 1216, 1217, 1280]) {
      await page.viewport(width, 800)
      await expect.poll(() => header.clientWidth).toBe(width - 192)
      await frames()
      expect(header.scrollWidth, `header at ${width}px`).toBe(header.clientWidth)
      const title = bar.getByRole("heading", { name: "Goals" })
      expect(title.clientWidth, `title at ${width}px`).toBe(title.scrollWidth)
      expect(title.clientWidth).toBeGreaterThan(0)
      expect(
        bar.getByRole("button", { name: "Settings" }).getBoundingClientRect().right,
      ).toBeLessThanOrEqual(width)
    }
  },
)

it.each(
  ["Goals", "Agents"].flatMap((screenTitle) => [
    [screenTitle, 0],
    [screenTitle, 12],
  ]) as [string, number][],
)("shows the whole %s title from the narrowest header up with %i blockers", async (name, count) => {
  const host = "build-machine-in-the-office"
  showNamedHost(true, host, blockers(count))
  useSettingsStore.setState({ hostFilter: host })
  // The sidebar takes 192px: the narrowest header is 576px, beside a pinned inspector.
  await page.viewport(576 + 192, 800)
  const { header } = mountShell(`/${name.toLowerCase()}`)
  const bar = within(header)
  await bar.findByRole("button", { name: "Host" })
  await bar.findByRole("button", { name: `Needs attention, ${count} items` })
  const title = bar.getByRole("heading", { name })

  for (const width of [576, 600, 672, 673, 767, 768, 800, 900, 1088, 1089, 1151, 1152, 1200]) {
    await page.viewport(width + 192, 800)
    await expect.poll(() => header.clientWidth).toBe(width)
    await frames()
    expect.soft(title.clientWidth, `title in a ${width}px header`).toBe(title.scrollWidth)
    expect.soft(header.scrollWidth, `${width}px header`).toBe(header.clientWidth)
    expect.soft(header.getBoundingClientRect().height).toBe(48)
  }
})
