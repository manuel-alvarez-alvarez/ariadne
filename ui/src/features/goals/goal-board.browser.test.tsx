/**
 * The goals board in real layout, in Chromium and WebKit: jsdom has no scroll,
 * no widths and no `IntersectionObserver`. The board reads its next page of
 * tasks when the reader scrolls to its end, and not before (spec 015, rule
 * 57b), and it cuts no figure at its narrowest width (rule 39).
 */

import { QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, render, screen } from "@testing-library/react"
import { MemoryRouter } from "react-router-dom"
import { expect, it } from "vitest"
import { page, userEvent } from "vitest/browser"

import { createQueryClient, type WorkflowStepDto } from "@/api"
import { TooltipProvider } from "@/components/ui/tooltip"
import { daemonFetch } from "@/test/browser-setup"
import { aGoal, aSession, aSessionPage, aTask, aTokenUsage, aWorkflow } from "@/test/fixtures"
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

/** The widest figure the board draws: three figures of each unit, and an estimate in cents. */
const WIDEST = aTokenUsage({
  input_tokens: 999_000_000,
  cached_input_tokens: 999_000_000,
  output_tokens: 999_000_000,
  cost_usd: 999.99,
  cost_estimated: true,
})

/** A board of `width` with one goal and one waiting task, each on the widest figure. */
async function mountWidest(width: string, usage = WIDEST) {
  await page.viewport(1200, 600)
  const step = (id: string) => ({ ...(aWorkflow().steps[0] as WorkflowStepDto), id, title: id })
  const goal = aGoal({
    status: "active",
    steps: ["a", "b", "c", "d", "e"].map(step),
    usage: { total: usage, orchestrator: usage, agents: [] },
  })
  const task = aTask({
    id: "t1",
    goal_id: goal.id,
    title: "A task with a title too long for the narrowest board",
    status: "in_progress",
    stalled: true,
    step: "c",
    usage: { total: usage, agents: [] },
  })
  const waiting = aSession({ task_id: "t1", attention_reason: "waiting_permission" })
  const attention = {
    complete: true,
    items: [
      {
        id: "request",
        occurrence: "o-1",
        producer: "agent_request",
        reason: "unknown",
        summary: "Permission approval needed",
        required_action: "Answer in the console.",
        since: "2026-01-01T00:00:00Z",
        affected: [{ kind: "session", id: waiting.id, label: "agent" }],
        target: { kind: "console", session_id: waiting.id },
      },
    ],
  }
  const tasks = pagedTasks([task])
  daemonFetch.mockImplementation(async (input: RequestInfo | URL) => {
    const url = new URL(input instanceof Request ? input.url : String(input))
    const { pathname } = url
    const answer = tasks[pathname]
    if (answer) return answer(url)
    if (pathname === "/v1/sessions") return Response.json(aSessionPage([waiting]))
    if (pathname === "/v1/attention") return Response.json(attention)
    return Response.json([])
  })
  render(
    <QueryClientProvider client={createQueryClient()}>
      <TooltipProvider>
        <MemoryRouter>
          <div className={`flex h-[400px] flex-col ${width}`}>
            <GoalBoard hosts={["local"]} goals={[{ ...goal, host: "local" }]} />
          </div>
        </MemoryRouter>
      </TooltipProvider>
    </QueryClientProvider>,
  )
  await screen.findAllByText("Waiting for permission")
  // The row reads its whole task under the pointer, which an earlier test can leave there.
  fireEvent.pointerEnter(document.querySelector("[data-task-row]") as HTMLElement)
  await screen.findAllByText(/none staffed/)
}

it.each([
  ["~$999.99", WIDEST],
  // An amount no work costs: its spelling stays short.
  ["~>$999T", { ...WIDEST, cost_usd: 1e100 }],
])(
  "keeps each figure whole at its narrowest width, with a cost of %s and badges",
  async (text, usage) => {
    await mountWidest("w-[33.9rem]", usage)

    const board = screen.getByLabelText("Goals board")
    const edge = board.getBoundingClientRect().right
    expect(board.scrollWidth).toBeLessThanOrEqual(board.clientWidth)
    const figures = [...document.querySelectorAll<HTMLElement>("[data-column=tokens]")]
    // The goal line and its one task row.
    expect(figures).toHaveLength(2)
    for (const cell of figures) {
      expect(cell.textContent).toContain(text)
      // Nothing of the figure is cut, wraps or passes the edge of its cell.
      expect(cell.scrollWidth).toBeLessThanOrEqual(cell.clientWidth)
      const box = cell.getBoundingClientRect()
      const figure = (cell.firstElementChild as HTMLElement).getBoundingClientRect()
      // The cost takes a second line, inside the height of a task row.
      expect(figure.height).toBeLessThanOrEqual(32)
      const cost = (cell.querySelector("[data-cost]") as HTMLElement).getBoundingClientRect()
      expect(cost.left).toBeGreaterThanOrEqual(figure.left)
      expect(cost.right).toBeLessThanOrEqual(figure.right + 0.5)
      expect(figure.left).toBeGreaterThanOrEqual(box.left)
      expect(figure.right).toBeLessThanOrEqual(box.right + 0.5)
      expect(box.right).toBeLessThanOrEqual(edge)
    }
    // The menu of the row stands beside the figure, not over it.
    const row = document.querySelector("[data-task-row]") as HTMLElement
    const menu = screen.getByRole("button", { name: /actions/i }).getBoundingClientRect()
    const tokens = row.querySelector("[data-column=tokens]") as HTMLElement
    expect(menu.left).toBeGreaterThanOrEqual(tokens.getBoundingClientRect().right - 0.5)
    expect(menu.right).toBeLessThanOrEqual(edge)

    // The row keeps its height, and its title still has room on a wider board.
    expect(row.getBoundingClientRect().height).toBeLessThanOrEqual(33)
  },
)

it("draws the cost on the line of the tokens where the board has room", async () => {
  await mountWidest("w-[60rem]")

  for (const cell of document.querySelectorAll<HTMLElement>("[data-column=tokens]")) {
    const figure = cell.firstElementChild as HTMLElement
    const cost = (cell.querySelector("[data-cost]") as HTMLElement).getBoundingClientRect()
    const sent = (figure.firstElementChild as HTMLElement).getBoundingClientRect()
    expect(Math.abs(cost.top - sent.top)).toBeLessThan(4)
    expect(cost.left).toBeGreaterThan(sent.right)
  }
})
