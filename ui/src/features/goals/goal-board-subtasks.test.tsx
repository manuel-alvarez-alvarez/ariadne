// @vitest-environment jsdom

/**
 * The subtasks of the board (desktop-app, "Row of a parent" and the
 * requirements after it): each one below its parent, the chevron that folds
 * them, the count on the mark of the fan-out step and the usage of the tree.
 * The widths are in the browser tests.
 */

import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, beforeEach, expect, it } from "vitest"

import type { GoalDto, TaskDto } from "@/api"
import { aGoal, aSessionPage, aStep, aTask, aTaskPage, aTokenUsage } from "@/test/fixtures"
import { renderScreen } from "@/test/harness"
import { forgetHosts, LOCAL, stubHosts } from "@/test/hosts"
import { pagedTasks } from "@/test/paged-tasks"
import { GoalBoard } from "./goal-board"

beforeEach(() => localStorage.clear())
afterEach(() => forgetHosts())

/** A workflow whose second step makes the subtasks. */
const STEPS = [aStep({ id: "plan", title: "Plan" }), aStep({ id: "fan", title: "Fan out" })]
const counted = (all: number, done = 0, failed = 0) => [{ step: "fan", all, done, failed }]

/** A task with no goal and no parent, which waits on its fan-out step. */
const parent = (id: string, title: string, rest: Partial<TaskDto> = {}) =>
  aTask({
    id,
    title,
    goal_id: null,
    status: "in_progress",
    step: "fan",
    wait: "subtasks",
    steps: STEPS,
    subtasks: counted(2),
    ...rest,
  })

/** A subtask; the id is its age, and the daemon lists the newest first. */
const subtask = (id: string, title: string, of: string, rest: Partial<TaskDto> = {}) =>
  aTask({
    id,
    title,
    goal_id: null,
    parent_id: of,
    parent_step: "fan",
    status: "in_progress",
    steps: [],
    ...rest,
  })

const SHIP = parent("t1", "Ship the board")
const TREE = [subtask("t3", "Newer part", "t1"), subtask("t2", "Older part", "t1"), SHIP]

type BoardProps = Partial<Parameters<typeof GoalBoard>[0]>

const DAEMON = {
  "/v1/sessions": aSessionPage([]),
  "/v1/attention": { items: [], complete: true },
  "/v1/remote-tasks/protocol": { protocol: "remote-tasks-v1", daemon_id: "local-daemon" },
}

/** The board over these tasks: the daemon answers each of them, whatever the view. */
async function board(tasks: TaskDto[], props: BoardProps = {}, goals: GoalDto[] = []) {
  stubHosts({ local: { ...DAEMON, ...pagedTasks(tasks), "/v1/tasks": aTaskPage(tasks) } }, [LOCAL])
  renderScreen(
    <GoalBoard
      hosts={["local"]}
      goals={goals.map((goal) => ({ ...goal, host: "local" }))}
      {...props}
    />,
  )
  await screen.findByRole("heading", { name: /Tasks \(\d+\)/ })
}

const user = () => userEvent.setup({ delay: null })
const titles = (root: ParentNode = document) =>
  [...root.querySelectorAll("[data-row-title]")].map((title) => title.textContent)
const rowOf = (title: string) => screen.getByText(title).closest("[data-task-row]") as HTMLElement
const group = (title: string) => screen.getByRole("group", { name: `${title}: Subtasks` })
const chevron = (title: string) =>
  within(rowOf(title)).queryByRole("button", { name: new RegExp(`^(Expand|Collapse) ${title}$`) })
const folded = (title: string) => chevron(title)?.getAttribute("aria-expanded") === "false"
const cell = (title: string, column: string) =>
  rowOf(title).querySelector(`[data-column=${column}]`) as HTMLElement
/** Where the state icon of a row starts, in rem. */
const indent = (title: string) => Number.parseFloat(cell(title, "title").style.paddingLeft)
/** The count beside the mark of the fan-out step; null where the mark has none. */
const count = (title: string) =>
  rowOf(title).querySelector("[data-step-count=fan]")?.textContent ?? null

async function tooltipOf(node: Element): Promise<HTMLElement> {
  await user().hover(node)
  return waitFor(() => {
    const open = document.querySelector<HTMLElement>("[data-slot=tooltip-content]")
    if (!open) throw new Error("no tooltip is open")
    return open
  })
}

it("shows each subtask under its parent", async () => {
  await board([aTask({ id: "t9", title: "Alone", goal_id: null, steps: [] }), ...TREE])

  // The three rows are adjacent in one named group, the older subtask first.
  expect(titles(group("Ship the board"))).toEqual(["Ship the board", "Older part", "Newer part"])
  expect(group("Ship the board").contains(rowOf("Alone"))).toBe(false)
  expect(screen.getByRole("heading", { name: "Tasks (4)" })).toBeTruthy()
  // The row of the parent starts with its chevron, then its state icon and its title.
  const toggle = chevron("Ship the board") as HTMLElement
  expect(toggle.getAttribute("aria-expanded")).toBe("true")
  expect(toggle.closest("a")).toBeNull()
  expect(cell("Ship the board", "state").querySelector("svg")).toBeTruthy()
  // A task with no subtask has no chevron, and keeps no room for one.
  expect(chevron("Alone")).toBeNull()
  expect(chevron("Older part")).toBeNull()
  expect(indent("Alone")).toBeLessThan(indent("Ship the board"))
  // Each subtask stands one level after the icon of its parent, with no link to it.
  expect(indent("Older part") - indent("Ship the board")).toBe(1)
  expect(indent("Newer part")).toBe(indent("Older part"))
  expect(document.querySelector("[data-parent]")).toBeNull()
})

it("gives a subtask that is a parent its own chevron and its own level", async () => {
  await board([
    subtask("t4", "Leaf", "t2"),
    subtask("t3", "Newer part", "t1"),
    subtask("t2", "Older part", "t1", { steps: STEPS, subtasks: counted(1) }),
    SHIP,
  ])

  expect(titles()).toEqual(["Ship the board", "Older part", "Leaf", "Newer part"])
  expect(chevron("Older part")).toBeTruthy()
  expect(group("Ship the board").contains(group("Older part"))).toBe(true)
  expect(titles(group("Older part"))).toEqual(["Older part", "Leaf"])
  // The last row of the three levels is indented two levels.
  expect(indent("Leaf") - indent("Ship the board")).toBe(2)
  expect(indent("Older part")).toBe(indent("Newer part"))
})

it("folds a parent", async () => {
  const usage = aTokenUsage({ input_tokens: 3_000_000, output_tokens: 100_000, cost_usd: 2 })
  await board([
    ...TREE.slice(0, 2),
    parent("t1", "Ship the board", { tree_usage: usage, subtasks: counted(2, 1) }),
  ])

  await user().click(chevron("Ship the board") as HTMLElement)
  // The row of the parent stands alone, with its mark, its tokens and its cost.
  expect(titles()).toEqual(["Ship the board"])
  expect(folded("Ship the board")).toBe(true)
  expect(count("Ship the board")).toBe("1/2")
  expect(cell("Ship the board", "tokens").textContent).toBe("3M in, 0.0% cached, 100k out")
  expect(cell("Ship the board", "cost").textContent).toBe("cost $2.00")
  // The heading counts the subtasks of a folded parent too.
  expect(screen.getByRole("heading", { name: "Tasks (3)" })).toBeTruthy()

  await user().click(chevron("Ship the board") as HTMLElement)
  expect(titles()).toEqual(["Ship the board", "Older part", "Newer part"])
})

it("starts a finished and a cancelled parent folded, and each other parent open", async () => {
  await board([
    subtask("t6", "Dropped part", "t5", { status: "cancelled" }),
    parent("t5", "Dropped", { status: "cancelled", step: null, wait: null }),
    subtask("t4", "Landed part", "t3", { status: "finished" }),
    parent("t3", "Landed", {
      status: "finished",
      step: null,
      wait: null,
      subtasks: counted(1, 1),
    }),
    subtask("t2", "Broken part", "t1", { status: "failed" }),
    parent("t1", "Broken", { status: "failed", step: null, wait: null }),
  ])

  expect([folded("Landed"), folded("Dropped"), folded("Broken")]).toEqual([true, true, false])
  // A folded parent is its own row alone, and its mark keeps the count.
  expect(titles(group("Landed"))).toEqual(["Landed"])
  expect(count("Landed")).toBe("1/1")
  expect(screen.queryByText("Landed part")).toBeNull()
  expect(titles(group("Broken"))).toEqual(["Broken", "Broken part"])
})

it("counts the ended subtasks", async () => {
  // No subtask is on the board: the count is the one of the daemon.
  await board([
    parent("t2", "Counted", { subtasks: counted(5, 2, 1) }),
    parent("t1", "Not there yet", { step: "plan", wait: null, subtasks: counted(0) }),
  ])

  // One finished and one cancelled of five, beside the mark of the fan-out step.
  expect(count("Counted")).toBe("2/5")
  const marks = rowOf("Counted").querySelectorAll("[data-step-state]")
  expect(marks[1]?.contains(rowOf("Counted").querySelector("[data-step-count]"))).toBe(true)
  expect(marks[0]?.querySelector("[data-step-count]")).toBeNull()
  // A step with no subtask has no count.
  expect(count("Not there yet")).toBeNull()
  // The tooltip of the mark, and the hints of the row, give the failed ones too.
  const tooltip = await tooltipOf(within(rowOf("Counted")).getByLabelText("Fan out"))
  expect(tooltip.textContent).toContain("Subtasks: 2 of 5 done, 1 failed")
  expect(rowOf("Counted").querySelector("p.sr-only")?.textContent).toContain(
    "Fan out: 2 of 5 subtasks done, 1 failed",
  )
})

it("puts the count after the marks of a workflow that stands on several lines", async () => {
  const steps = Array.from({ length: 20 }, (_, index) =>
    aStep({ id: index === 3 ? "fan" : `s${index}`, title: `Step ${index}` }),
  )
  await board([parent("t1", "Long", { steps, subtasks: counted(5, 2) })])

  expect(count("Long")).toBe("2/5")
  const marks = rowOf("Long").querySelector("ol") as HTMLElement
  const shown = rowOf("Long").querySelector("[data-step-count]") as HTMLElement
  expect(marks.contains(shown)).toBe(false)
  expect(marks.nextElementSibling).toBe(shown)
})

it("shows the count and no chevron on a parent whose subtasks Active hides", async () => {
  const done = ["t2", "t3", "t4", "t5", "t6"].map((id) =>
    subtask(id, `Part ${id}`, "t1", { status: "finished" }),
  )
  await board([...done, parent("t1", "Ship the board", { subtasks: counted(5, 5) })], {
    activeOnly: true,
  })

  expect(titles()).toEqual(["Ship the board"])
  expect(chevron("Ship the board")).toBeNull()
  expect(screen.queryByRole("group", { name: "Ship the board: Subtasks" })).toBeNull()
  expect(count("Ship the board")).toBe("5/5")
})

it("shows a subtask whose parent is not loaded", async () => {
  const tasks = [subtask("t2", "Part", "t1"), parent("t1", "Ship the board", {})]
  // The daemon gives one task on each page: the subtask is the newer one.
  stubHosts({ local: { ...DAEMON, ...pagedTasks(tasks, 1) } }, [LOCAL])
  renderScreen(<GoalBoard hosts={["local"]} goals={[]} />)
  await screen.findByRole("heading", { name: "Tasks (1 loaded)" })

  // It stands on its own, with a link to the panel of its parent outside its own link.
  expect(titles()).toEqual(["Part"])
  expect(screen.queryByRole("group", { name: /Subtasks$/ })).toBeNull()
  const link = within(rowOf("Part")).getByRole("link", { name: "Parent" })
  expect(link.getAttribute("href")).toBe("/?task=t1")
  expect(link.parentElement?.closest("a")).toBeNull()

  fireEvent.click(screen.getByRole("button", { name: "Load more tasks" }))
  // Once the page of the parent loads, the subtask stands below it, with no such link.
  await waitFor(() => expect(titles()).toEqual(["Ship the board", "Part"]))
  expect(group("Ship the board").contains(rowOf("Part"))).toBe(true)
  expect(within(rowOf("Part")).queryByRole("link", { name: "Parent" })).toBeNull()
})

it("shows the tokens and the cost of the tree on the row of each parent, and no total of the board", async () => {
  const tree = aTokenUsage({ input_tokens: 8_000_000, output_tokens: 400_000, cost_usd: 12.8 })
  const own = { total: aTokenUsage({ input_tokens: 1000, cost_usd: 0.5 }), agents: [] }
  const part = { total: aTokenUsage({ input_tokens: 1000 }), agents: [] }
  await board([
    subtask("t5", "Other part", "t4", { usage: part, tree_usage: part.total }),
    parent("t4", "Other", { usage: own, tree_usage: tree, subtasks: counted(1) }),
    subtask("t3", "Newer part", "t1", { usage: part, tree_usage: part.total }),
    subtask("t2", "Older part", "t1", { usage: part, tree_usage: part.total }),
    parent("t1", "Ship the board", { usage: own, tree_usage: tree }),
  ])

  // Each parent has the total that the daemon gives, which is more than its rows.
  for (const title of ["Ship the board", "Other"]) {
    expect(cell(title, "tokens").textContent).toBe("8M in, 0.0% cached, 400k out")
    expect(cell(title, "cost").textContent).toBe("cost $12.80")
  }
  expect(cell("Older part", "tokens").textContent).toBe("1k in, 0.0% cached, 0 out")
  // The app adds up nothing: no figure of the two parents together shows.
  expect(document.body.textContent).not.toContain("16M")
  expect(document.body.textContent).not.toContain("$25.60")

  // The tooltip has the usage of the task and of its tree, over the lines of its steps.
  const tooltip = await tooltipOf(cell("Ship the board", "tokens").firstElementChild as Element)
  const lines = [...tooltip.querySelectorAll("dt")].map((name) => [
    name.textContent,
    name.nextElementSibling?.textContent,
  ])
  expect(lines.slice(0, 2)).toEqual([
    ["This task", "1k in, 0.0% cached, 0 out, cost $0.50"],
    ["With subtasks", "8M in, 0.0% cached, 400k out, cost $12.80"],
  ])
  await within(tooltip).findByText("Plan")
  expect([...tooltip.querySelectorAll("dt")].map((name) => name.textContent)).toEqual([
    "This task",
    "With subtasks",
    "Plan",
    "Fan out",
  ])
})

it("brings the keyboard to the chevron of a parent, and then to the link of its task", async () => {
  await board(TREE)
  const keys = user()

  screen.getByLabelText("Goals board").focus()
  await keys.tab()
  expect(document.activeElement).toBe(chevron("Ship the board"))
  // The chevron folds with the keyboard, and keeps the focus.
  await keys.keyboard("{Enter}")
  expect(titles()).toEqual(["Ship the board"])
  expect(document.activeElement).toBe(chevron("Ship the board"))

  await keys.tab()
  const link = rowOf("Ship the board").querySelector("a") as HTMLElement
  expect(document.activeElement).toBe(link)
  expect(link.getAttribute("href")).toBe("/?task=t1")
})

it("keeps the folds of two parents after a restart", async () => {
  const tasks = [
    subtask("t4", "Beta part", "t3", { status: "finished" }),
    parent("t3", "Beta", { status: "finished", step: null, wait: null }),
    subtask("t2", "Alpha part", "t1"),
    parent("t1", "Alpha"),
  ]
  await board(tasks)
  await user().click(chevron("Alpha") as HTMLElement)
  await user().click(chevron("Beta") as HTMLElement)
  cleanup()

  await board(tasks)
  expect([folded("Alpha"), folded("Beta")]).toEqual([true, false])
  expect(titles()).toEqual(["Alpha", "Beta", "Beta part"])
})

it("draws a subtask under a task of a goal, and keeps the icons of the goal in one column", async () => {
  const goal = aGoal({ id: "g1", title: "Alpha", status: "active", steps: STEPS })
  const of = (id: string, title: string, rest: Partial<TaskDto> = {}) =>
    aTask({ id, title, goal_id: goal.id, status: "in_progress", step: "plan", ...rest })
  await board(
    [
      subtask("t3", "Part", "t1"),
      of("t2", "Other"),
      of("t1", "Build", { step: "fan", wait: "subtasks", subtasks: counted(1) }),
    ],
    // The search narrows the goals, and not the subtasks of their tasks.
    { query: "alpha" },
    [goal],
  )

  const tasks = screen.getByRole("group", { name: "Alpha: Tasks" })
  expect(titles(tasks)).toEqual(["Other", "Build", "Part"])
  expect(tasks.contains(group("Build"))).toBe(true)
  expect(count("Build")).toBe("0/1")
  // The row with no chevron keeps its room, as one row of the list has one.
  expect(indent("Other")).toBe(indent("Build"))
  expect(indent("Part") - indent("Build")).toBe(1)
})

it("keeps the task above a subtask that the search finds, and no other subtask", async () => {
  await board(
    [
      aTask({ id: "t9", title: "Alone", goal_id: null, steps: [] }),
      subtask("t3", "Lexer", "t1"),
      subtask("t2", "Parser", "t1"),
      SHIP,
    ],
    { query: " PARSER " },
  )

  expect(titles()).toEqual(["Ship the board", "Parser"])
})

it.each(["state", "none"])(
  "draws each subtask as a row of the list under %s, with no chevron and a link to its parent",
  async (form) => {
    localStorage.setItem("ariadne.goals.board-group", form)
    await board(TREE)

    expect(titles().sort()).toEqual(["Newer part", "Older part", "Ship the board"])
    expect(document.querySelector("[data-fold]")).toBeNull()
    expect(screen.queryByRole("group", { name: /Subtasks$/ })).toBeNull()
    expect(new Set(["Ship the board", "Older part", "Newer part"].map(indent)).size).toBe(1)
    const link = within(rowOf("Older part")).getByRole("link", { name: "Parent" })
    expect(link.getAttribute("href")).toBe("/?task=t1")
    expect(within(rowOf("Ship the board")).queryByRole("link", { name: "Parent" })).toBeNull()
  },
)
