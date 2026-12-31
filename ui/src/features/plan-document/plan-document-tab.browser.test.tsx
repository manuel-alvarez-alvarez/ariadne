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
const LONG_OLD = `An earlier brief ${"from the orchestrator ".repeat(35)}`
const LONG_NEW = `An edited brief ${"from the user that wraps cleanly ".repeat(30)}`
const LINES = Array.from({ length: 120 }, (_, index) => `Line ${index + 1}\n`).join("\n")
const olderPlan = aPlanDocument({
  revision: 1,
  author: "orchestrator",
  text: `# Plan: Ship it\n\n${LONG_OLD}\n\n${LINES}`,
})
const plan = aPlanDocument({
  revision: 2,
  author: "user",
  text: `# Plan: Ship it\n\n${LONG}\n\n${LONG_NEW}\n\n${LINES}`,
  problems: [{ line: 3, message: "the text is before the Summary section" }],
  other_author_revision: 1,
})
const session = aSession({ seat: "orchestrator", goal_id: GOAL_ID, task_id: null, status: "idle" })

beforeEach(() => {
  localStorage.clear()
  stubEventSource()
  usePlanDrafts.setState({ drafts: {} })
  useSettingsStore.setState({ sessionFactsOpen: false })
  daemonFetch.mockImplementation(async (input) => {
    const url = new URL(input instanceof Request ? input.url : String(input))
    if (url.pathname === `/v1/goals/${GOAL_ID}/plan`) {
      return Response.json(url.searchParams.get("revision") === "1" ? olderPlan : plan)
    }
    const answers: Record<string, unknown> = {
      [`/v1/goals/${GOAL_ID}`]: aGoal({ status: "planning" }),
    }
    return Response.json(answers[url.pathname] ?? [])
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

it("fits the Changes view in a 34 rem panel with long added and deleted lines wrapped", async () => {
  render(
    <MemoryRouter initialEntries={["/sessions?tab=plan"]}>
      <QueryClientProvider client={createQueryClient()}>
        <TooltipProvider>
          <div data-testid="pane" style={{ width: "34rem", height: 480, overflow: "auto" }}>
            <SessionDetailView host="local" session={session} />
          </div>
        </TooltipProvider>
      </QueryClientProvider>
    </MemoryRouter>,
  )
  const pane = screen.getByTestId("pane")

  await screen.findByRole("heading", { name: "Plan: Ship it" })
  ;(await screen.findByRole("button", { name: "Changes" })).click()
  await screen.findByText("Revision 1 (Orchestrator) → Revision 2 (You)")

  await expect
    .poll(() => {
      const deleted = document.querySelector(".cm-deletedChunk")
      const added = document.querySelector(".cm-changedLine")
      return Boolean(deleted && added)
    })
    .toBe(true)
  await frames()

  // The panel itself does not overflow horizontally or vertically.
  expect(pane.scrollWidth).toBe(pane.clientWidth)
  expect(pane.scrollHeight).toBe(pane.clientHeight)

  // Every toolbar action fits within the 34 rem panel width.
  const paneRect = pane.getBoundingClientRect()
  for (const name of ["Changes", "Edit", "Send back", "Approve"]) {
    const rect = screen.getByRole("button", { name }).getBoundingClientRect()
    expect(rect.right).toBeLessThanOrEqual(paneRect.right + 1)
  }

  // The CodeMirror merge view scrolls vertically and never overflows sideways.
  const scroller = document.querySelector(".cm-scroller") as HTMLElement
  expect(scroller.clientHeight).toBeGreaterThan(150)
  expect(scroller.scrollHeight).toBeGreaterThan(scroller.clientHeight)
  expect(scroller.scrollWidth).toBeLessThanOrEqual(scroller.clientWidth + 1)

  // Both the long deleted line and the long added line wrap across multiple lines.
  const deleted = document.querySelector(".cm-deletedChunk .cm-deletedLine") as HTMLElement
  const added = [...document.querySelectorAll<HTMLElement>(".cm-changedLine")].find((line) =>
    line.textContent?.includes("An edited brief"),
  ) as HTMLElement
  expect(deleted.getBoundingClientRect().height).toBeGreaterThan(30)
  expect(added.getBoundingClientRect().height).toBeGreaterThan(30)
})
