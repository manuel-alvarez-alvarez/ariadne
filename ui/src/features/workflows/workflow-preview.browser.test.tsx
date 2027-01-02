/**
 * The workflow preview in real layout, in Chromium and WebKit (desktop-app,
 * "Parallel step in the workflow preview"): what jsdom cannot lay out. The
 * members of a parallel step stand side by side, and one below the other where
 * the preview is too narrow.
 */

import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { render, screen, within } from "@testing-library/react"
import { expect, it } from "vitest"
import { page } from "vitest/browser"

import { TooltipProvider } from "@/components/ui/tooltip"
import { daemonFetch } from "@/test/browser-setup"
import { aStep } from "@/test/fixtures"

import { useWorkflowParse } from "./use-workflow-parse"
import { WorkflowPreview } from "./workflow-preview"

const member = (id: string, title: string) => ({
  id,
  title,
  description: "Read the whole change, and say what is wrong with it.",
  skills: ["code-review", "architecture-review"],
  ranks: ["balanced", "frontier", "flagship"] as const,
})
const CHECKS = aStep({
  form: "parallel",
  id: "checks",
  title: "Checks",
  members: [member("code", "Review code"), member("security", "Review security")].map((one) => ({
    ...one,
    ranks: [...one.ranks],
  })),
})
const STEPS = [
  aStep({ gates: ["committed", "approved"] }),
  CHECKS,
  aStep({ id: "plan", title: "Plan", subflow: [aStep(), { ...CHECKS, id: "inner" }] }),
]

function Preview() {
  return <WorkflowPreview parsed={useWorkflowParse("name: demo")} />
}

async function drawnAt(width: number): Promise<HTMLElement> {
  await page.viewport(Math.max(width + 40, 640), 1200)
  daemonFetch.mockImplementation(async (input) => {
    const url = input instanceof Request ? input.url : String(input)
    const body = url.endsWith("/parse") ? { name: "demo", steps: STEPS } : []
    return new Response(JSON.stringify(body), { headers: { "content-type": "application/json" } })
  })
  render(
    <QueryClientProvider client={new QueryClient()}>
      <TooltipProvider>
        <div style={{ width }}>
          <Preview />
        </div>
      </TooltipProvider>
    </QueryClientProvider>,
  )
  await screen.findByRole("heading", { name: "Plan" })
  return screen.getByRole("region", { name: "Workflow preview" })
}

/** The boxes of the two members of the first parallel step. */
function members(): [DOMRect, DOMRect] {
  const [list] = screen.getAllByRole("list", { name: "Members of Checks" })
  const [code, security] = within(list as HTMLElement).getAllByRole("listitem")
  return [
    (code as HTMLElement).getBoundingClientRect(),
    (security as HTMLElement).getBoundingClientRect(),
  ]
}

it("stands the members side by side where the preview is wide", async () => {
  const preview = await drawnAt(620)
  const [code, security] = members()
  expect(security.left).toBeGreaterThanOrEqual(code.right)
  expect(Math.abs(security.top - code.top)).toBeLessThanOrEqual(1)
  expect(preview.scrollWidth).toBeLessThanOrEqual(preview.clientWidth)
})

it("stands the members one below the other where the preview is narrow", async () => {
  const preview = await drawnAt(380)
  const [code, security] = members()
  expect(security.top).toBeGreaterThanOrEqual(code.bottom)
  expect(Math.abs(security.left - code.left)).toBeLessThanOrEqual(1)
  expect(preview.scrollWidth).toBeLessThanOrEqual(preview.clientWidth)
})
