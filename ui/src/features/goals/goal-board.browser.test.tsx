/**
 * The end of the goals board in real layout, in Chromium and WebKit (spec 015,
 * rule 57b): jsdom has no scroll and no `IntersectionObserver`. The board reads
 * its next page of tasks when the reader scrolls to its end, and not before.
 */

import { QueryClientProvider } from "@tanstack/react-query"
import { render, screen } from "@testing-library/react"
import { MemoryRouter } from "react-router-dom"
import { expect, it } from "vitest"
import { page, userEvent } from "vitest/browser"

import { createQueryClient } from "@/api"
import { TooltipProvider } from "@/components/ui/tooltip"
import { daemonFetch } from "@/test/browser-setup"
import { aGoal, aTask } from "@/test/fixtures"
import { pagedTasks } from "@/test/paged-tasks"
import { GoalBoard } from "./goal-board"

const EMPTY = { "/v1/sessions": { sessions: [], next_cursor: null, total: 0 } }

/** A board 400 px high with `shown` rows on each page, and the cursors it asked for. */
function mount(goalStatus: "active" | "completed") {
  const goal = aGoal({ status: goalStatus })
  const tasks = pagedTasks(
    Array.from({ length: 90 }, (_, index) =>
      aTask({ id: `task-${String(index).padStart(2, "0")}`, goal_id: goal.id }),
    ),
    30,
  )
  const cursors: (string | null)[] = []
  daemonFetch.mockImplementation(async (input: RequestInfo | URL) => {
    const url = new URL(input instanceof Request ? input.url : String(input))
    if (url.pathname === "/v1/tasks") cursors.push(url.searchParams.get("cursor"))
    const answer = tasks[url.pathname]
    if (answer) return answer(url)
    return Response.json(EMPTY[url.pathname as keyof typeof EMPTY] ?? [])
  })
  render(
    <QueryClientProvider client={createQueryClient()}>
      <TooltipProvider>
        <MemoryRouter>
          <div className="flex h-[400px] flex-col">
            <GoalBoard hosts={["local"]} goals={[{ ...goal, host: "local" }]} />
          </div>
        </MemoryRouter>
      </TooltipProvider>
    </QueryClientProvider>,
  )
  return cursors
}

/** What the board says of its tasks. A role query would lay out every row to answer. */
function count(): string | undefined {
  return document.querySelector("h2 [data-slot=badge]")?.textContent ?? undefined
}

it("reads the next page of tasks when the reader scrolls to the end", async () => {
  await page.viewport(1200, 600)
  const cursors = mount("active")
  await expect.poll(count).toBe("30 loaded")
  expect(cursors).toEqual([null])

  const board = screen.getByLabelText("Goals board")
  await userEvent.wheel(board, { delta: { y: 5000 } })
  await expect.poll(count).toBe("60 loaded")
  expect(cursors).toEqual([null, "task-60"])
})

it("reads no page on its own when the end is in view, and one for each press of the button", async () => {
  await page.viewport(1200, 600)
  // A completed goal opens folded, so the whole board is one line.
  const cursors = mount("completed")
  const more = await screen.findByText("Load more tasks")
  expect(more.getBoundingClientRect().bottom).toBeLessThan(400)
  expect(cursors).toEqual([null])

  await userEvent.click(more)
  await expect.poll(count).toBe("60 loaded")
  expect(cursors).toEqual([null, "task-60"])
})
