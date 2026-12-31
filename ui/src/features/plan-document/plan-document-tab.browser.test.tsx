/**
 * The Plan tab in real layout: the document and the editor scroll inside the
 * pane, a long line wraps, and the mark of a problem is drawn on its line.
 */

import { QueryClientProvider } from "@tanstack/react-query"
import { render, screen } from "@testing-library/react"
import { MemoryRouter } from "react-router-dom"
import { beforeEach, expect, it } from "vitest"

import { createQueryClient } from "@/api"
import { TooltipProvider } from "@/components/ui/tooltip"
import { SessionDetailView } from "@/features/sessions/session-detail-view"
import { useSettingsStore } from "@/stores/settings"
import { frames } from "@/test/browser-frames"
import { daemonFetch } from "@/test/browser-setup"
import { stubEventSource } from "@/test/event-source"
import { aGoal, aPlanDocument, aSession, GOAL_ID } from "@/test/fixtures"

import { usePlanDrafts } from "./drafts"

const LONG = `A brief ${"that goes on ".repeat(40)}`
const LINES = Array.from({ length: 120 }, (_, index) => `Line ${index + 1}\n`).join("\n")
const plan = aPlanDocument({
  text: `# Plan: Ship it\n\n${LONG}\n\n${LINES}`,
  problems: [{ line: 3, message: "the text is before the Summary section" }],
})
const session = aSession({ seat: "orchestrator", goal_id: GOAL_ID, task_id: null, status: "idle" })

beforeEach(() => {
  localStorage.clear()
  stubEventSource()
  usePlanDrafts.setState({ drafts: {} })
  useSettingsStore.setState({ sessionFactsOpen: false })
  daemonFetch.mockImplementation(async (input) => {
    const { pathname } = new URL(input instanceof Request ? input.url : String(input))
    const answers: Record<string, unknown> = {
      [`/v1/goals/${GOAL_ID}`]: aGoal({ status: "planning" }),
      [`/v1/goals/${GOAL_ID}/plan`]: plan,
    }
    return Response.json(answers[pathname] ?? [])
  })
})

it("scrolls the document and the editor inside the pane, with each long line wrapped", async () => {
  render(
    <MemoryRouter initialEntries={["/sessions?tab=plan"]}>
      <QueryClientProvider client={createQueryClient()}>
        <TooltipProvider>
          <div data-testid="pane" style={{ width: 384, height: 480, overflow: "auto" }}>
            <SessionDetailView host="local" session={session} />
          </div>
        </TooltipProvider>
      </QueryClientProvider>
    </MemoryRouter>,
  )
  const pane = screen.getByTestId("pane")
  const still = () => {
    expect(pane.scrollHeight).toBe(pane.clientHeight)
    expect(pane.scrollWidth).toBe(pane.clientWidth)
  }

  const heading = await screen.findByRole("heading", { name: "Plan: Ship it" })
  await frames()
  const body = heading.closest(".overflow-y-auto") as HTMLElement
  expect(body.clientHeight).toBeGreaterThan(150)
  expect(body.scrollHeight).toBeGreaterThan(body.clientHeight)
  still()

  ;(await screen.findByRole("button", { name: "Edit" })).click()
  const editor = await screen.findByRole("textbox", { name: "Plan document" })
  await frames()
  const scroller = editor.closest(".cm-scroller") as HTMLElement
  expect(scroller.clientHeight).toBeGreaterThan(150)
  expect(scroller.scrollHeight).toBeGreaterThan(scroller.clientHeight)
  expect(scroller.scrollWidth).toBe(scroller.clientWidth)
  const mark = document.querySelector(".cm-lintRange-error") as HTMLElement
  expect(mark.textContent).toBe(LONG)
  expect(mark.getClientRects().length).toBeGreaterThan(1)
  still()
})
