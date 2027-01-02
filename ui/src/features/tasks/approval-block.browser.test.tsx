/**
 * The approval block in real layout, in Chromium and WebKit: what jsdom cannot
 * lay out. The report and the changes scroll, and the two actions do not.
 */

import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { cleanup, render, screen, within } from "@testing-library/react"
import { MemoryRouter } from "react-router-dom"
import { afterEach, expect, it } from "vitest"
import { page } from "vitest/browser"

import { TooltipProvider } from "@/components/ui/tooltip"
import { daemonFetch } from "@/test/browser-setup"
import { aStep, aTask } from "@/test/fixtures"
import { TaskPanel } from "./task-panel"

afterEach(cleanup)

const TASK = aTask({
  goal_id: null,
  status: "in_progress",
  step: "review-spec",
  wait: "approval",
  reason: Array.from({ length: 60 }, (_, index) => `Claim ${index + 1} holds.`).join("\n\n"),
  steps: [aStep({ id: "review-spec", title: "Review specification", gates: ["approved"] })],
})
const PATH = "openspec/changes/notes/proposal.md"
const LINES = Array.from({ length: 300 }, (_, index) => `+Line ${index + 1} of the proposal.`)
const DIFF = [
  `diff --git a/${PATH} b/${PATH}`,
  "new file mode 100644",
  "--- /dev/null",
  `+++ b/${PATH}`,
  `@@ -0,0 +1,${LINES.length} @@`,
  ...LINES,
  "",
].join("\n")

const json = (body: unknown) =>
  new Response(JSON.stringify(body), { headers: { "content-type": "application/json" } })

/** What the daemon answers for the panel of {@link TASK} and its Diff tab. */
function answer(url: URL): Response | undefined {
  const sha = { base_sha: "b".repeat(40), head_sha: "a".repeat(40) }
  switch (url.pathname) {
    case `/v1/tasks/${TASK.id}`:
      return json(TASK)
    case `/v1/tasks/${TASK.id}/tree`:
      return json({ ...sha, entries: [{ path: PATH, kind: "file", change: "added" }] })
    case `/v1/tasks/${TASK.id}/diff`:
      return new Response(url.searchParams.has("stat") ? "" : DIFF, {
        headers: { "content-type": "text/plain" },
      })
    case `/v1/tasks/${TASK.id}/explanation`:
      return new Response("{}", { status: 404 })
    case "/v1/pull-requests":
      return json({ pull_requests: [], next_cursor: null })
  }
}

it.each([1200, 640])("keeps the actions in view over a long diff at %i px", async (width) => {
  await page.viewport(width, 700)
  daemonFetch.mockImplementation((input) => {
    const response = answer(new URL((input as Request).url))
    return response ? Promise.resolve(response) : new Promise(() => {})
  })
  render(
    <QueryClientProvider client={new QueryClient()}>
      <TooltipProvider>
        <MemoryRouter initialEntries={["/goals?tab=diff"]}>
          <div className="flex h-screen">
            <TaskPanel host="local" taskId={TASK.id} onClose={() => {}} />
          </div>
        </MemoryRouter>
      </TooltipProvider>
    </QueryClientProvider>,
  )
  await expect
    .poll(() => document.querySelector('[data-slot="pane-body"]')?.textContent)
    .toContain("Line 1 of the proposal.")

  const body = document.querySelector('[data-slot="pane-body"]') as HTMLElement
  const approval = screen.getByRole("region", { name: "Approval" })
  const inView = () =>
    ["Approve", "Send back", "Changes"].map((name) => {
      const at = within(approval).getByRole("button", { name }).getBoundingClientRect()
      const top = document.elementFromPoint(at.left + at.width / 2, at.top + at.height / 2)
      return at.bottom <= window.innerHeight && approval.contains(top)
    })
  // The panel slides in first.
  await expect.poll(inView).toEqual([true, true, true])
  body.scrollTop = body.scrollHeight
  await expect.poll(() => body.scrollTop).toBeGreaterThan(100)
  expect(inView()).toEqual([true, true, true])

  // The report scrolls in its own box, and the changes keep room below it.
  const report = approval.querySelector("[data-approval-report]") as HTMLElement
  expect(report.scrollHeight).toBeGreaterThan(report.clientHeight)
  expect(report.clientHeight).toBeGreaterThan(40)
  expect(body.clientHeight).toBeGreaterThan(200)
})
