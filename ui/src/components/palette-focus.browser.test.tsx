import { QueryClientProvider } from "@tanstack/react-query"
import { render, screen } from "@testing-library/react"
import { createMemoryRouter, RouterProvider } from "react-router-dom"
import { expect, it } from "vitest"
import { page, userEvent } from "vitest/browser"

import { createQueryClient } from "@/api"
import { AppShell } from "@/components/app-shell"
import { TooltipProvider } from "@/components/ui/tooltip"
import { TasksPage } from "@/features/board/tasks-page"
import { daemonFetch } from "@/test/browser-setup"
import { aSessionPage, aTask, aTaskPage } from "@/test/fixtures"

/** The focus after a pick of the palette over an open panel, which needs a real focus order. */
it("keeps the focus in the pane when a pick of the palette replaces its task", async () => {
  await page.viewport(1400, 800)
  const [first, second] = [
    aTask({ id: "t1", title: "First task" }),
    aTask({ id: "t2", title: "Second task" }),
  ]
  const answers: Record<string, unknown> = {
    "/v1/tasks": aTaskPage([first, second]),
    "/v1/tasks/t1": first,
    "/v1/tasks/t2": second,
    "/v1/sessions": aSessionPage([]),
    "/v1/attention": { complete: true, items: [] },
  }
  daemonFetch.mockImplementation(async (input) => {
    const { pathname } = new URL(input instanceof Request ? input.url : String(input))
    return Response.json(answers[pathname] ?? [])
  })
  const router = createMemoryRouter(
    [
      {
        path: "/",
        element: <AppShell />,
        children: [{ path: "tasks", element: <TasksPage />, handle: { title: "Tasks" } }],
      },
    ],
    { initialEntries: ["/tasks?task=t1"] },
  )
  render(
    <QueryClientProvider client={createQueryClient()}>
      <TooltipProvider>
        <RouterProvider router={router} />
      </TooltipProvider>
    </QueryClientProvider>,
  )
  await screen.findByRole("heading", { level: 2, name: "First task" })

  const held = /Mac/.test(navigator.platform) ? "Meta" : "Control"
  await userEvent.keyboard(`{${held}>}k{/${held}}`)
  await userEvent.fill(await screen.findByPlaceholderText(/^Search tasks/), "second")
  await userEvent.click(await screen.findByRole("option", { name: /Second task/ }))
  await screen.findByRole("heading", { level: 2, name: "Second task" })

  const pane = () => document.querySelector('[data-slot="docked-pane"]')
  await expect.poll(() => pane()?.contains(document.activeElement)).toBe(true)
  await userEvent.keyboard("{Escape}")
  await expect.poll(pane).toBeNull()
  expect(router.state.location.search).not.toContain("task=")
})
