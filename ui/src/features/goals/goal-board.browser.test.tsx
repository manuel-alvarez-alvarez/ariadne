/**
 * The goals board in real layout, in Chromium and WebKit: jsdom has no scroll,
 * no widths and no `IntersectionObserver`. The board reads its next page of
 * tasks when the reader scrolls to its end, and not before (desktop-app,
 * "Pages of a task list"). Its rows, its columns, its sticky line and its tree are
 * those of "Board list as a dense table", "One grid of the goals board" and
 * "Place of the Tree toggle".
 */

import { QueryClientProvider } from "@tanstack/react-query"
import { render, screen, within } from "@testing-library/react"
import { MemoryRouter } from "react-router-dom"
import { beforeEach, expect, it } from "vitest"
import { page, userEvent } from "vitest/browser"

import { createQueryClient, type GoalDto, type TaskDto, type WorkflowStepDto } from "@/api"
import { TooltipProvider } from "@/components/ui/tooltip"
import { daemonFetch } from "@/test/browser-setup"
import {
  aGoal,
  aParallelStep,
  aSession,
  aSessionPage,
  aTask,
  aTokenUsage,
  aWorkflow,
} from "@/test/fixtures"
import { pagedTasks } from "@/test/paged-tasks"
import { GoalBoard } from "./goal-board"

// The browser keeps its storage from one test to the next.
beforeEach(() => localStorage.clear())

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

const stepsOf = (count: number): WorkflowStepDto[] =>
  Array.from({ length: count }, (_, index) => ({
    ...(aWorkflow().steps[0] as WorkflowStepDto),
    id: `s${index}`,
    title: `Step ${index}`,
  }))

/** A session of `task` that waits for a permission, and the item that says so. */
function waitingOn(task: string) {
  const session = aSession({ task_id: task, attention_reason: "waiting_permission" })
  const item = {
    id: "request",
    occurrence: "o-1",
    producer: "agent_request",
    reason: "unknown",
    summary: "Permission approval needed",
    required_action: "Answer in the console.",
    since: "2026-01-01T00:00:00Z",
    affected: [{ kind: "session", id: session.id, label: "agent" }],
    target: { kind: "console", session_id: session.id },
  }
  return { session, attention: { complete: true, items: [item] } }
}

/** A board of `rem` on these goals and tasks, 400 px high. */
async function mountBoard({
  rem,
  goals,
  tasks,
  waiting,
  showHost,
}: {
  rem: number
  goals: GoalDto[]
  tasks: TaskDto[]
  /** The task whose session waits for a permission. */
  waiting?: string
  showHost?: boolean
}) {
  await page.viewport(1400, 600)
  const flagged = waiting ? waitingOn(waiting) : undefined
  const answers = pagedTasks(tasks)
  daemonFetch.mockImplementation(async (input: RequestInfo | URL) => {
    const url = new URL(input instanceof Request ? input.url : String(input))
    const answer = answers[url.pathname]
    if (answer) return answer(url)
    if (url.pathname === "/v1/sessions")
      return Response.json(aSessionPage(flagged ? [flagged.session] : []))
    if (url.pathname === "/v1/attention" && flagged) return Response.json(flagged.attention)
    return Response.json([])
  })
  render(
    <QueryClientProvider client={createQueryClient()}>
      <TooltipProvider>
        <MemoryRouter>
          <div className="flex h-[400px] flex-col" style={{ width: `${rem}rem` }}>
            <GoalBoard
              hosts={["local"]}
              goals={goals.map((goal) => ({ ...goal, host: "local" }))}
              showHost={showHost}
            />
          </div>
        </MemoryRouter>
      </TooltipProvider>
    </QueryClientProvider>,
  )
  await expect.poll(() => document.querySelectorAll("[data-task-row]").length).toBe(tasks.length)
  if (waiting) await screen.findAllByText("Waiting for permission")
  return screen.getByLabelText("Goals board")
}

/** A goal on five steps, and its one task: every column full, each at its widest. */
function fullBoard(cost = WIDEST.cost_usd, steps = 5) {
  const usage = { ...WIDEST, cost_usd: cost }
  const goal = aGoal({
    title: "A goal with a title too long for the narrowest board of them all",
    status: "active",
    steps: stepsOf(steps),
    usage: { total: usage, orchestrator: usage, agents: [] },
  })
  const task = aTask({
    id: "t1",
    goal_id: goal.id,
    title: "A task with a title too long for the narrowest board",
    status: "in_progress",
    stalled: true,
    step: `s${Math.min(2, steps - 1)}`,
    pr_url: "https://github.com/acme/app/pull/71234",
    usage: { total: usage, agents: [] },
  })
  return { goals: [goal], tasks: [task], waiting: "t1", showHost: true }
}

/** The names of the columns that are drawn, each with nothing of it cut. */
function headNames(): string[] {
  const heads = [...document.querySelectorAll<HTMLElement>("[data-board-head] > *")]
  const named = heads.filter((head) => head.getClientRects().length > 0)
  for (const head of named) expect(head.scrollWidth).toBeLessThanOrEqual(head.clientWidth)
  return named.map((head) => head.textContent ?? "")
}
const rowsOf = () => [...document.querySelectorAll<HTMLElement>("[data-task-row]")]
const boxOf = (node: Element | null | undefined) => (node as Element).getBoundingClientRect()
const cellOf = (line: Element, column: string) => line.querySelector(`[data-column=${column}]`)
/** Whether the column is drawn, and not hidden whole. */
const drawn = (line: Element, column: string) =>
  (cellOf(line, column)?.getClientRects().length ?? 0) > 0

const ALWAYS = ["title", "state", "steps", "tokens", "cost", "menu"]

it.each([
  [33.9, []],
  [40, ["pr"]],
  [46, ["pr", "updated"]],
  [50, ["pr", "updated", "host"]],
  [75, ["pr", "updated", "host"]],
])(
  "keeps a row on one line of 28 px, with nothing cut or scrolled, at %srem",
  async (rem, more) => {
    const board = await mountBoard({ rem, ...fullBoard() })
    const [row] = rowsOf() as [HTMLElement]

    expect(board.scrollWidth).toBeLessThanOrEqual(board.clientWidth)
    expect(boxOf(row).height).toBe(28)
    // A narrower board hides whole columns, and never one of these.
    const columns = [...ALWAYS, "pr", "updated", "host"]
    expect(columns.filter((column) => drawn(row, column))).toEqual(
      columns.filter((column) => ALWAYS.includes(column) || more.includes(column)),
    )
    // The name of the column goes with its cells.
    expect(headNames()).toEqual(
      [
        ["Task", "title"],
        ["Host", "host"],
        ["Workflow", "steps"],
        ["Tokens", "tokens"],
        ["Cost", "cost"],
        ["Updated", "updated"],
        ["PR", "pr"],
      ]
        .filter(([, column]) => drawn(row, column as string))
        .map(([name]) => name),
    )

    // From left to right, no cell stands on the next one or passes the edge.
    const inOrder = ["title", "host", "steps", "tokens", "cost", "updated", "pr", "menu"]
      .filter((column) => drawn(row, column))
      .map((column) => boxOf(cellOf(row, column)))
    inOrder.reduce((before, box) => {
      expect(box.left).toBeGreaterThanOrEqual(before.right - 0.5)
      return box
    })
    expect(inOrder.at(-1)?.right).toBeLessThanOrEqual(boxOf(board).right)
    // The title keeps room for some words, and every mark and figure is whole.
    expect(boxOf(row.querySelector("[data-row-title]")).width).toBeGreaterThan(80)
    const steps = boxOf(cellOf(row, "steps"))
    const marks = [...row.querySelectorAll("[data-step-state]")].map(boxOf)
    expect(marks).toHaveLength(5)
    expect(marks.at(-1)?.right).toBeLessThanOrEqual(steps.right + 0.5)
    for (const column of ["tokens", "cost"]) {
      for (const line of [row, document.querySelector("[data-goal-line]") as Element]) {
        const cell = cellOf(line, column) as HTMLElement
        expect(cell.scrollWidth).toBeLessThanOrEqual(cell.clientWidth)
      }
    }
  },
)

it.each([
  ["none", 33.9, false],
  ["none", 54, true],
  ["state", 54, true],
  ["state", 75, true],
])("shows the goal of each row in its column, with %s and %srem: %s", async (group, rem, shown) => {
  localStorage.setItem("ariadne.goals.board-group", group)
  const board = await mountBoard({ rem, ...fullBoard() })
  const [row] = rowsOf() as [HTMLElement]

  expect(board.scrollWidth).toBeLessThanOrEqual(board.clientWidth)
  expect(boxOf(row).height).toBe(28)
  expect(drawn(row, "goal")).toBe(shown)
  expect(boxOf(row.querySelector("[data-row-title]")).width).toBeGreaterThan(80)
  if (!shown) return
  // Between the task and the workflow, over neither of them.
  const goal = boxOf(cellOf(row, "goal"))
  expect(goal.left).toBeGreaterThanOrEqual(boxOf(cellOf(row, "title")).right - 0.5)
  expect(goal.right).toBeLessThanOrEqual(boxOf(cellOf(row, "steps")).left + 0.5)
  // A click on the title of the goal reaches its own link, not the row's.
  const link = cellOf(row, "goal")?.querySelector("a") as HTMLElement
  const { left, top, height } = boxOf(link)
  expect(link.contains(document.elementFromPoint(left + 4, top + height / 2))).toBe(true)
})

it.each([
  [1, 33.9, "goal"],
  [1, 75, "goal"],
  [12, 33.9, "goal"],
  [40, 33.9, "goal"],
  [40, 50, "goal"],
  [40, 60, "state"],
  [80, 33.9, "goal"],
  [80, 54, "state"],
  [80, 60, "state"],
  [80, 75, "none"],
  [200, 33.9, "goal"],
  [200, 40, "goal"],
  [200, 44, "goal"],
  [200, 46, "goal"],
  [200, 50, "goal"],
  [200, 54, "state"],
  [200, 60, "state"],
])(
  "keeps the title, every mark and the figures of a workflow of %s steps at %srem under %s",
  async (count, rem, group) => {
    localStorage.setItem("ariadne.goals.board-group", group)
    // The tree takes the most room from the title.
    localStorage.setItem("ariadne.goals.board-tree", "on")
    const board = await mountBoard({ rem, ...fullBoard(WIDEST.cost_usd, count) })
    const [row] = rowsOf() as [HTMLElement]

    expect(board.scrollWidth).toBeLessThanOrEqual(board.clientWidth)
    expect(boxOf(row).height).toBe(28)
    expect(headNames()).toContain("Workflow")
    expect(boxOf(row.querySelector("[data-row-title]")).width).toBeGreaterThan(80)
    const steps = boxOf(cellOf(row, "steps"))
    const nodes = [...row.querySelectorAll("[data-step-state] > span")]
    const marks = nodes.map(boxOf)
    expect(marks).toHaveLength(count)
    // Each mark is round, whole in its cell, and big enough to see.
    for (const mark of marks) {
      // A ring of 1 px inside a mark is still open at 3 px.
      expect(mark.width).toBeGreaterThan(count > 100 ? 3 : 4)
      expect(Math.abs(mark.height - mark.width)).toBeLessThan(0.1)
      expect(mark.left).toBeGreaterThanOrEqual(steps.left)
      expect(mark.right).toBeLessThanOrEqual(steps.right + 0.1)
      expect(mark.top).toBeGreaterThanOrEqual(boxOf(row).top)
      expect(mark.bottom).toBeLessThanOrEqual(boxOf(row).bottom)
    }
    // A line joins each two steps that follow each other, also where the marks
    // go on in the next line of the row: there it goes down from one to the other.
    const links = [...row.querySelectorAll("[data-step-link]")].map(boxOf)
    expect(links).toHaveLength(count - 1)
    const joined = (link: DOMRect, from: DOMRect, to: DOMRect) => {
      const near = (a: number, b: number) => Math.abs(a - b) < 0.6
      const [left, right] = from.left < to.left ? [from, to] : [to, from]
      return near(middle(from).y, middle(to).y)
        ? link.width > 0.3 && near(link.left, left.right) && near(link.right, right.left)
        : link.height > 0.3 &&
            near(link.top, from.bottom) &&
            near(link.bottom, to.top) &&
            near(middle(link).x, middle(from).x) &&
            near(middle(link).x, middle(to).x)
    }
    const broken = links.filter(
      (link, index) => !joined(link, marks[index] as DOMRect, marks[index + 1] as DOMRect),
    )
    expect(broken).toEqual([])
    // No mark touches another one, and a pointer on its middle reaches it.
    const apart = (a: DOMRect, b: DOMRect) =>
      a.right < b.left || b.right < a.left || a.bottom < b.top || b.bottom < a.top
    const touching = marks.filter((mark, at) =>
      marks.slice(at + 1).some((other) => !apart(mark, other)),
    )
    expect(touching).toEqual([])
    const missed = nodes.filter((node) => {
      const { x, y } = middle(boxOf(node))
      return !node.contains(document.elementFromPoint(x, y))
    })
    expect(missed).toEqual([])
    const name = row.querySelector("[data-step-name]") as HTMLElement
    expect(name.getClientRects().length > 0).toBe(rem >= 60)
    if (rem >= 60) expect(name.scrollWidth).toBeLessThanOrEqual(name.clientWidth)
    for (const column of ["tokens", "cost"]) {
      const cell = cellOf(row, column) as HTMLElement
      expect(cell.scrollWidth).toBeLessThanOrEqual(cell.clientWidth)
    }
  },
)

it.each([
  [59.9, false],
  [60, true],
])("shows the name of the current step from 60rem wide up: %srem, %s", async (rem, shown) => {
  await mountBoard({ rem, ...fullBoard() })

  const name = document.querySelector("[data-step-name]") as HTMLElement
  expect(name.textContent).toBe("Step 2")
  expect(name.getClientRects().length > 0).toBe(shown)
  if (shown) expect(name.scrollWidth).toBeLessThanOrEqual(name.clientWidth)
})

it("keeps the longest spelling of a cost whole on the narrowest board", async () => {
  const board = await mountBoard({ rem: 33.9, ...fullBoard(1e100) })

  const cost = cellOf(rowsOf()[0] as HTMLElement, "cost") as HTMLElement
  expect(cost.textContent).toContain("~>$999T")
  expect(cost.scrollWidth).toBeLessThanOrEqual(cost.clientWidth)
  expect(board.scrollWidth).toBeLessThanOrEqual(board.clientWidth)
})

it.each([
  [33.9, true],
  [43.9, true],
  [44, false],
])(
  "puts the output of a token figure under its input below 44rem: %srem, %s",
  async (rem, under) => {
    await mountBoard({ rem, ...fullBoard() })
    for (const line of [rowsOf()[0], document.querySelector("[data-goal-line]")]) {
      const figure = cellOf(line as Element, "tokens")?.firstElementChild as HTMLElement
      const [input, output] = [...figure.children].map(boxOf) as [DOMRect, DOMRect]
      expect(input.height).toBeGreaterThan(0)
      expect(output.top >= input.bottom - 0.5).toBe(under)
      expect(output.bottom).toBeLessThanOrEqual(boxOf(line as Element).bottom)
    }
  },
)

it("scrolls sideways below 33.9rem, and cuts no column more", async () => {
  const board = await mountBoard({ rem: 28, ...fullBoard() })

  expect(board.scrollWidth).toBeGreaterThan(board.clientWidth)
  for (const column of ALWAYS) expect(drawn(rowsOf()[0] as HTMLElement, column)).toBe(true)
})

it("starts a row with its state icon, then the title and the attention badge, and ends the figures at the right of their columns", async () => {
  await mountBoard({ rem: 75, ...fullBoard() })
  const [row] = rowsOf() as [HTMLElement]

  const icon = boxOf(cellOf(row, "state"))
  const title = boxOf(row.querySelector("[data-row-title]"))
  const badge = boxOf(within(row).getAllByText("Waiting for permission")[0]?.closest("[data-slot]"))
  expect(icon.left).toBeLessThan(title.left)
  expect(title.right).toBeLessThanOrEqual(badge.left)

  const line = document.querySelector("[data-goal-line]") as HTMLElement
  const head = document.querySelectorAll("[data-board-head] > *")
  for (const [column, name] of [
    ["tokens", 3],
    ["cost", 4],
  ] as const) {
    const right = boxOf(cellOf(row, column)?.firstElementChild).right
    expect(boxOf(cellOf(line, column)?.firstElementChild).right).toBeCloseTo(right, 0)
    expect(boxOf(head[name]).right).toBeCloseTo(right, 0)
  }
})

it("joins the marks of a pipeline with a line, and keeps all nine of a long workflow", async () => {
  const goal = aGoal({ status: "active", steps: stepsOf(9) })
  const task = aTask({ id: "t1", goal_id: goal.id, status: "in_progress", step: "s4" })
  const board = await mountBoard({ rem: 33.9, goals: [goal], tasks: [task] })

  const marks = [...document.querySelectorAll("[data-step-state]")].map(boxOf)
  const links = [...document.querySelectorAll("[data-step-link]")].map(boxOf)
  expect(marks).toHaveLength(9)
  expect(links).toHaveLength(8)
  links.forEach((link, index) => {
    expect(link.width).toBeGreaterThan(0)
    expect(link.left).toBeCloseTo((marks[index] as DOMRect).right, 0)
    expect(link.right).toBeCloseTo((marks[index + 1] as DOMRect).left, 0)
  })
  expect(board.scrollWidth).toBeLessThanOrEqual(board.clientWidth)
})

it("keeps the names of the columns at the top of the board while the rows scroll under them", async () => {
  const goal = aGoal({ status: "active", steps: stepsOf(3) })
  const tasks = Array.from({ length: 40 }, (_, index) =>
    aTask({ id: `task-${String(index).padStart(2, "0")}`, goal_id: goal.id }),
  )
  const board = await mountBoard({ rem: 60, goals: [goal], tasks })
  const head = document.querySelector("[data-board-head]") as HTMLElement
  const at = boxOf(head).top
  // No line of the count is over them: the screen header has it.
  expect(board.contains(screen.getByRole("heading", { name: /^Tasks/ }))).toBe(false)
  expect(at).toBeCloseTo(boxOf(board).top, 0)

  await userEvent.wheel(board, { delta: { y: 500 } })
  await expect.poll(() => board.scrollTop).toBeGreaterThan(400)
  expect(boxOf(head).top).toBeCloseTo(at, 0)
  // They are drawn over the row that is under them.
  const { left, top, height } = boxOf(head)
  expect(head.contains(document.elementFromPoint(left + 8, top + height / 2))).toBe(true)
})

/** A chain of six tasks, each on the one before, and a second task on the first. */
function treeBoard() {
  const goal = aGoal({ status: "active", steps: stepsOf(3) })
  const task = (id: string, depends_on: string[]) =>
    aTask({ id, title: `Task ${id}`, goal_id: goal.id, status: "pending", depends_on })
  const chain = ["c1", "c2", "c3", "c4", "c5", "c6"]
  return {
    goals: [goal],
    // Newest first, as the daemon lists them: `d1` stands over `c2`, both on `c1`.
    tasks: [
      task("d1", ["c1"]),
      ...chain
        .map((id, index) => task(id, index > 0 ? [chain[index - 1] as string] : []))
        .reverse(),
    ],
  }
}

const middle = (box: DOMRect) => ({ x: box.left + box.width / 2, y: box.top + box.height / 2 })
const rowNamed = (title: string) =>
  screen.getByText(title).closest("[data-task-row]") as HTMLElement
const iconOf = (row: Element) => boxOf(cellOf(row, "state")?.querySelector("svg"))

it.each([undefined, "c1"])(
  "joins a task to the one it stands under with lines, past the blocks of %s",
  async (waiting) => {
    localStorage.setItem("ariadne.goals.board-tree", "on")
    await mountBoard({ rem: 75, ...treeBoard(), waiting })
    if (waiting)
      await expect.poll(() => document.querySelectorAll("[data-attention-blocks]").length).toBe(1)

    expect(rowsOf().map((row) => row.querySelector("[data-row-title]")?.textContent)).toEqual(
      ["c1", "d1", "c2", "c3", "c4", "c5", "c6"].map((id) => `Task ${id}`),
    )
    const top = iconOf(rowNamed("Task c1"))
    const last = iconOf(rowNamed("Task c2"))
    // One level is one step to the right of the task above.
    expect(last.left - top.left).toBeCloseTo(16, 0)
    // A turn ends at the icon of each task under it, at its middle.
    for (const title of ["Task d1", "Task c2"]) {
      const turn = boxOf(rowNamed(title).querySelector("[data-tree-turn]"))
      expect(turn.left).toBeCloseTo(middle(top).x, 0)
      expect(turn.right).toBeCloseTo(iconOf(rowNamed(title)).left, 0)
      expect(Math.abs(turn.top - middle(iconOf(rowNamed(title))).y)).toBeLessThanOrEqual(1)
    }
    // The upright pieces make one line, from under the icon to the last turn.
    const pieces = [...document.querySelectorAll("[data-tree-stem], [data-tree-line]")]
      .map(boxOf)
      .filter((box) => Math.abs(box.left - middle(top).x) <= 1 && box.top < last.bottom)
      .sort((a, b) => a.top - b.top)
    expect(pieces[0]?.top).toBeCloseTo(top.bottom, 0)
    pieces.reduce((above, piece) => {
      expect(Math.abs(piece.top - above.bottom)).toBeLessThanOrEqual(1)
      return piece
    })
    expect(Math.abs((pieces.at(-1) as DOMRect).bottom - middle(last).y)).toBeLessThanOrEqual(1)
  },
)

const PR = "https://github.com/acme/app/pull/712"

/** A review or babysit task: no goal, one column, the URL of its request. */
function operation(kind: "review" | "babysit", title: string) {
  const column = { ...(aWorkflow().steps[0] as WorkflowStepDto), id: kind, title: kind }
  return aTask({
    id: kind,
    title,
    goal_id: null,
    operation: kind,
    pr_url: PR,
    status: "in_progress",
    step: kind,
    steps: [column],
  })
}

/** A task that opened a request, its review and babysit, and a task on it. */
function pairBoard() {
  // One step: no other workflow on the board makes the Workflow column wider
  // than a review or babysit needs.
  const goal = aGoal({ status: "active", steps: stepsOf(1) })
  const task = (id: string, depends_on: string[], rest: Partial<TaskDto> = {}) =>
    aTask({ id, title: `Task ${id}`, goal_id: goal.id, status: "pending", depends_on, ...rest })
  return {
    goals: [goal],
    tasks: [
      operation("babysit", "Babysit: Task a"),
      operation("review", "Review: Task a"),
      task("b", ["a"]),
      task("a", [], { pr_url: PR }),
    ],
  }
}

const PAIR = ["Review: Task a", "Babysit: Task a"]

it.each([
  ["off", "goal", 75, undefined],
  ["off", "goal", 75, "a"],
  ["on", "goal", 33.9, undefined],
  ["off", "none", 33.9, undefined],
  ["on", "state", 75, undefined],
])(
  "indents a review and a babysit one level under their original task, with lines, with Tree %s under %s at %srem, past the blocks of %s",
  async (tree, group, rem, waiting) => {
    localStorage.setItem("ariadne.goals.board-tree", tree)
    localStorage.setItem("ariadne.goals.board-group", group)
    const { goals, tasks } = pairBoard()
    // Under State the original and its review and babysit are in one section.
    const together = tasks.map((task) =>
      task.id === "a" ? { ...task, status: "in_progress" as const } : task,
    )
    const board = await mountBoard({ rem, goals, tasks: together, waiting })
    if (waiting)
      await expect.poll(() => document.querySelectorAll("[data-attention-blocks]").length).toBe(1)

    const original = iconOf(rowNamed("Task a"))
    const rows = rowsOf()
    const at = rows.indexOf(rowNamed("Task a"))
    expect(rows.slice(at + 1, at + 3)).toEqual(PAIR.map(rowNamed))
    for (const title of PAIR) {
      const icon = iconOf(rowNamed(title))
      expect(icon.left - original.left).toBeCloseTo(16, 0)
      const turn = boxOf(rowNamed(title).querySelector("[data-tree-turn]"))
      expect(turn.left).toBeCloseTo(middle(original).x, 0)
      expect(turn.right).toBeCloseTo(icon.left, 0)
      expect(Math.abs(turn.top - middle(icon).y)).toBeLessThanOrEqual(1)
    }
    // One line goes from under the original task's icon to the babysit's turn.
    const last = iconOf(rowNamed("Babysit: Task a"))
    const pieces = [...document.querySelectorAll("[data-tree-stem], [data-tree-line]")]
      .map(boxOf)
      .filter((box) => Math.abs(box.left - middle(original).x) <= 1 && box.top < last.bottom)
      .sort((x, y) => x.top - y.top)
    expect(pieces[0]?.top).toBeCloseTo(original.bottom, 0)
    pieces.reduce((above, piece) => {
      expect(Math.abs(piece.top - above.bottom)).toBeLessThanOrEqual(1)
      return piece
    })
    expect((pieces.at(-1) as DOMRect).bottom).toBeGreaterThanOrEqual(middle(last).y - 1)
    // The operation is named whole, on a row of 28 px with the title in view.
    expect(board.scrollWidth).toBeLessThanOrEqual(board.clientWidth)
    for (const [index, title] of PAIR.entries()) {
      const row = rowNamed(title)
      const name = row.querySelector("[data-step-name]") as HTMLElement
      expect(name.textContent).toBe(["Review", "Babysit"][index])
      expect(name.getClientRects().length).toBeGreaterThan(0)
      expect(name.scrollWidth).toBeLessThanOrEqual(name.clientWidth)
      expect(boxOf(name).right).toBeLessThanOrEqual(boxOf(cellOf(row, "steps")).right + 0.5)
      expect(boxOf(row).height).toBe(28)
      expect(boxOf(row.querySelector("[data-row-title]")).width).toBeGreaterThan(60)
    }
  },
)

it.each([33.9, 75])(
  "keeps the mark of an original task in the Task column, over a link of its own, at %srem",
  async (rem) => {
    localStorage.setItem("ariadne.goals.board-group", "state")
    const { goals, tasks } = pairBoard()
    const flagged = tasks.map((task) =>
      task.id === "review" ? { ...task, title: `${task.title}, ${"long ".repeat(30)}` } : task,
    )
    // The review waits for a person, the original task for its turn: two sections.
    await mountBoard({ rem, goals, tasks: flagged, waiting: "review" })

    const row = screen.getByText(/^Review: Task a/).closest("[data-task-row]") as HTMLElement
    const link = row.querySelector("a[data-original]") as HTMLElement
    const mark = boxOf(link)
    const title = boxOf(cellOf(row, "title"))
    expect(mark.right).toBeLessThanOrEqual(title.right + 0.5)
    expect(mark.left).toBeGreaterThanOrEqual(title.left)
    // Nothing that the cell draws stands under the mark.
    for (const part of (cellOf(row, "title") as HTMLElement).children)
      expect(boxOf(part).right).toBeLessThanOrEqual(mark.left + 0.5)
    expect(boxOf(row).height).toBe(28)
    // A click on the mark reaches its own link, not the row's.
    expect(link.contains(document.elementFromPoint(middle(mark).x, middle(mark).y))).toBe(true)
  },
)

it("indents a review one level past the fourth, under an original task that stands there", async () => {
  localStorage.setItem("ariadne.goals.board-tree", "on")
  const { goals, tasks } = treeBoard()
  const deep = tasks.map((task) => (task.id === "c5" ? { ...task, pr_url: PR } : task))
  const board = await mountBoard({
    rem: 33.9,
    goals,
    tasks: [operation("review", "Review: Task c5"), ...deep],
  })

  const [fifth, review, sixth] = ["Task c5", "Review: Task c5", "Task c6"].map(rowNamed) as [
    HTMLElement,
    HTMLElement,
    HTMLElement,
  ]
  expect(iconOf(review).left - iconOf(fifth).left).toBeCloseTo(16, 0)
  // A line goes from under the fifth task's icon and turns to the review's.
  const stem = boxOf(fifth.querySelector("[data-tree-stem]"))
  const turn = boxOf(review.querySelector("[data-tree-turn]"))
  expect(stem.left).toBeCloseTo(middle(iconOf(fifth)).x, 0)
  expect(stem.top).toBeCloseTo(iconOf(fifth).bottom, 0)
  expect(turn.left).toBeCloseTo(stem.left, 0)
  expect(turn.right).toBeCloseTo(iconOf(review).left, 0)
  expect(Math.abs(turn.top - middle(iconOf(review)).y)).toBeLessThanOrEqual(1)
  expect(boxOf(review.querySelector('[data-tree-line="5"]')).top).toBeCloseTo(stem.bottom, 0)
  // The line to the task that depends on the fifth goes on past the review.
  const straight = boxOf(sixth.querySelector("[data-tree-straight]"))
  const past = boxOf(review.querySelector('[data-tree-line="5"]'))
  expect(past.left).toBeCloseTo(straight.left, 0)
  expect(past.bottom).toBeCloseTo(straight.top, 0)
  expect(board.scrollWidth).toBeLessThanOrEqual(board.clientWidth)
  expect(boxOf(review.querySelector("[data-row-title]")).width).toBeGreaterThan(40)
})

it("indents four levels at most, and keeps each row whole on the narrowest board", async () => {
  localStorage.setItem("ariadne.goals.board-tree", "on")
  const { goals, tasks } = treeBoard()
  // The deepest task has a second dependency to count, and a badge beside it.
  const deep = tasks.map((task) => ({
    ...task,
    // The widest figures leave the Task column its least width.
    usage: { total: WIDEST, agents: [] },
    ...(task.id === "c6" && { depends_on: ["c5", "d1"], status: "in_progress" as const }),
  }))
  const board = await mountBoard({ rem: 33.9, goals, tasks: deep, waiting: "c6" })

  const lefts = ["c1", "c2", "c3", "c4", "c5", "c6"].map(
    (id) => iconOf(rowNamed(`Task ${id}`)).left,
  )
  const levels = lefts.map((left) => Math.round((left - (lefts[0] as number)) / 16))
  expect(levels).toEqual([0, 1, 2, 3, 4, 4])
  // The deepest task stands under the icon of the one it depends on, and a
  // straight line joins the two; it has no turn to the line of the level before.
  const [fifth, sixth] = [rowNamed("Task c5"), rowNamed("Task c6")]
  const stem = boxOf(fifth.querySelector("[data-tree-stem]"))
  const straight = boxOf(sixth.querySelector("[data-tree-straight]"))
  expect(stem.left).toBeCloseTo(middle(iconOf(fifth)).x, 0)
  expect(stem.top).toBeCloseTo(iconOf(fifth).bottom, 0)
  expect(straight.left).toBeCloseTo(stem.left, 0)
  expect(straight.top).toBeCloseTo(stem.bottom, 0)
  expect(straight.bottom).toBeCloseTo(iconOf(sixth).top, 0)
  expect(sixth.querySelector("[data-tree-turn]")).toBeNull()
  expect(board.scrollWidth).toBeLessThanOrEqual(board.clientWidth)
  for (const row of rowsOf()) expect(boxOf(row).height).toBe(28)
  const row = rowNamed("Task c6")
  const mark = boxOf(row.querySelector("[data-dependencies]"))
  expect(mark.width).toBeGreaterThan(0)
  expect(mark.right).toBeLessThanOrEqual(boxOf(cellOf(row, "title")).right + 0.5)
  expect(boxOf(row.querySelector("[data-row-title]")).width).toBeGreaterThan(40)
})

it("keeps the columns of a third level at 33.9rem", async () => {
  const steps = stepsOf(3)
  // The widest figures leave the Task column its least width.
  const row = (id: string, title: string, rest: Partial<TaskDto> = {}) =>
    aTask({
      id,
      title,
      goal_id: null,
      status: "in_progress",
      step: "s1",
      steps,
      usage: { total: WIDEST, agents: [] },
      tree_usage: WIDEST,
      ...rest,
    })
  const under = (parent: string) => ({ parent_id: parent, parent_step: "s1" })
  const counted = (all: number, done: number) => [{ step: "s1", all, done, failed: 0 }]
  const board = await mountBoard({
    rem: 33.9,
    goals: [],
    tasks: [
      row("t4", "A task with no subtask and a title too long for the narrowest board"),
      row("t3", "Third level, with a title too long for the narrowest board", under("t2")),
      row("t2", "Second level", { ...under("t1"), subtasks: counted(1, 0) }),
      row("t1", "First level", { subtasks: counted(120, 100) }),
    ],
  })
  const [first, second, third, alone] = [/^First/, /^Second/, /^Third/, /^A task/].map(
    (title) => screen.getByText(title).closest("[data-task-row]") as HTMLElement,
  ) as [HTMLElement, HTMLElement, HTMLElement, HTMLElement]

  expect(board.scrollWidth).toBeLessThanOrEqual(board.clientWidth)
  // Each level is one step to the right of the icon of its parent.
  expect(iconOf(second).left - iconOf(first).left).toBeCloseTo(16, 0)
  expect(iconOf(third).left - iconOf(first).left).toBeCloseTo(32, 0)
  // A chevron stands before the icon of its row, and a pointer on it reaches it.
  for (const line of [first, second]) {
    const chevron = line.querySelector("[data-fold] button") as HTMLElement
    const box = boxOf(chevron)
    expect(box.right).toBeLessThanOrEqual(iconOf(line).left + 0.5)
    expect(box.left).toBeGreaterThanOrEqual(boxOf(line).left)
    expect(chevron.contains(document.elementFromPoint(middle(box).x, middle(box).y))).toBe(true)
  }
  expect(third.querySelector("[data-fold]")).toBeNull()
  // The indentation takes its width from the title alone: the marks, the
  // tokens, the cost and the menu stand in the columns of the other rows.
  for (const line of [first, second, third]) {
    expect(boxOf(line).height).toBe(28)
    for (const column of ["steps", "tokens", "cost", "menu"]) {
      const [cell, other] = [boxOf(cellOf(line, column)), boxOf(cellOf(alone, column))]
      expect(cell.left).toBeCloseTo(other.left, 0)
      expect(cell.right).toBeCloseTo(other.right, 0)
    }
    for (const column of ["tokens", "cost"]) {
      const cell = cellOf(line, column) as HTMLElement
      expect(cell.scrollWidth).toBeLessThanOrEqual(cell.clientWidth)
    }
    // Every mark is whole in its cell, and big enough to see.
    const steps = boxOf(cellOf(line, "steps"))
    const marks = [...line.querySelectorAll("[data-step-state] > span:first-child")].map(boxOf)
    expect(marks).toHaveLength(3)
    for (const mark of marks) {
      expect(mark.width).toBeGreaterThan(4)
      expect(Math.abs(mark.height - mark.width)).toBeLessThan(0.1)
      expect(mark.left).toBeGreaterThanOrEqual(steps.left)
      expect(mark.right).toBeLessThanOrEqual(steps.right + 0.1)
    }
  }
  // The title of the deepest row keeps room for some words.
  expect(boxOf(third.querySelector("[data-row-title]")).width).toBeGreaterThan(60)
  expect(boxOf(third.querySelector("[data-row-title]")).right).toBeLessThanOrEqual(
    boxOf(cellOf(third, "steps")).left + 0.5,
  )
  // The count stands whole beside its mark, before the line to the next one.
  const count = first.querySelector("[data-step-count=s1]") as HTMLElement
  expect(count.textContent).toBe("100/120")
  expect(count.scrollWidth).toBeLessThanOrEqual(count.clientWidth)
  const [, mark, next] = [...first.querySelectorAll("[data-step-state] > span:first-child")].map(
    boxOf,
  ) as [DOMRect, DOMRect, DOMRect]
  expect(boxOf(count).left).toBeGreaterThanOrEqual(mark.right - 0.5)
  expect(boxOf(count).right).toBeLessThanOrEqual(next.left + 0.5)
  expect(boxOf(count).right).toBeLessThanOrEqual(boxOf(cellOf(first, "steps")).right + 0.5)
})

it("keeps a parallel mark in the width of one", async () => {
  const row = (id: string, title: string, steps: WorkflowStepDto[], rest: Partial<TaskDto> = {}) =>
    aTask({ id, title, goal_id: null, status: "in_progress", step: "s1", steps, ...rest })
  const names = (count: number) => Array.from({ length: count }, (_, index) => `Part ${index}`)
  const parallel = (count: number, members: number) => {
    const steps = stepsOf(count)
    steps[1] = aParallelStep(names(members), { id: "s1", title: "Checks" })
    return steps
  }
  await mountBoard({
    rem: 33.9,
    goals: [],
    tasks: [
      row("t4", "Plain row", stepsOf(3)),
      row("t3", "Three members", parallel(3, 3), {
        members: [
          { id: "part-0", title: "Part 0", status: "completed", report: "Good." },
          { id: "part-1", title: "Part 1", status: "running", report: null },
          { id: "part-2", title: "Part 2", status: "failed", report: "Bad." },
        ],
      }),
      row("t2", "Nine members", parallel(3, 9)),
      row("t1", "Long workflow", parallel(12, 3)),
    ],
  })
  const rowOf = (title: string) => screen.getByText(title).closest("[data-task-row]") as HTMLElement
  const marksOf = (title: string) => [
    ...rowOf(title).querySelectorAll<HTMLElement>("[data-step-state] > span:first-child"),
  ]
  const plain = marksOf("Plain row").map(boxOf)

  for (const title of ["Three members", "Nine members", "Long workflow"]) {
    const marks = marksOf(title)
    const [usual, stack] = [boxOf(marks[0] ?? null), boxOf(marks[1] ?? null)]
    expect(boxOf(rowOf(title)).height).toBe(28)
    expect(stack.width).toBeCloseTo(usual.width, 1)
    expect(stack.height).toBeCloseTo(usual.height, 1)
    // Each small mark is whole inside the one mark, and none covers another.
    const small = [...(marks[1]?.querySelectorAll("[data-member-state]") ?? [])].map(boxOf)
    expect(small).toHaveLength(title === "Nine members" ? 9 : 3)
    for (const [index, one] of small.entries()) {
      expect(one.width).toBeGreaterThan(1)
      expect(one.height).toBeGreaterThan(1)
      expect(one.left).toBeGreaterThanOrEqual(stack.left - 0.1)
      expect(one.right).toBeLessThanOrEqual(stack.right + 0.1)
      expect(one.top).toBeGreaterThanOrEqual(stack.top - 0.1)
      expect(one.bottom).toBeLessThanOrEqual(stack.bottom + 0.1)
      const before = small[index - 1]
      if (before) expect(one.top >= before.bottom || one.left >= before.right).toBe(true)
    }
  }
  // The marks stand where those of a workflow with no parallel step stand.
  expect(marksOf("Three members").map((mark) => Math.round(boxOf(mark).left))).toEqual(
    plain.map((box) => Math.round(box.left)),
  )
})
