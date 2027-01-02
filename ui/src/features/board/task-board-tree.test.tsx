// @vitest-environment jsdom

/**
 * The `Tree` switch of the tasks board (desktop-app, "Place of the Tree toggle"): a task under a
 * task it depends on, and the mark that counts the other dependencies. The
 * order itself is in `task-tree.test.ts`, the lines in the browser tests.
 */

import { cleanup, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, beforeEach, expect, it } from "vitest"

import type { TaskDto } from "@/api"
import { aFanOutStep, aSessionPage, aTask } from "@/test/fixtures"
import { errorResponse, renderScreen } from "@/test/harness"
import { forgetHosts, LOCAL, stubHosts } from "@/test/hosts"
import { pagedTasks } from "@/test/paged-tasks"
import { ACTIVE_FILTER } from "./filters"
import { TaskBoard } from "./task-board"

beforeEach(() => localStorage.clear())
afterEach(() => forgetHosts())

const ALPHA = aTask({ id: "p1", title: "Alpha", step: "deliver", steps: [aFanOutStep()] })
/** A subtask of Alpha. The id is its age: the board has the oldest, `t1`, first. */
const task = (id: string, title: string, depends_on: string[], rest: Partial<TaskDto> = {}) =>
  aTask({
    id,
    title,
    depends_on,
    status: "pending",
    parent_id: ALPHA.id,
    parent_step: "deliver",
    ...rest,
  })

const TASKS = [
  ALPHA,
  task("t1", "Ship", ["t2", "t3"]),
  task("t2", "Paint", ["t4"]),
  task("t3", "Wire", [], { status: "in_progress" }),
  task("t4", "Design", [], { status: "finished" }),
]

/** The switch as a reader left it. */
const keptOn = () => localStorage.setItem("ariadne.board.tree", "on")

async function board(
  tasks = TASKS,
  props: Partial<Parameters<typeof TaskBoard>[0]> = {},
  answers: Record<string, unknown> = {},
) {
  const seen = stubHosts(
    {
      local: {
        "/v1/sessions": aSessionPage([]),
        "/v1/attention": { items: [], complete: true },
        "/v1/remote-tasks/protocol": { protocol: "remote-tasks-v1", daemon_id: "local-daemon" },
        ...pagedTasks(tasks),
        ...answers,
      },
    },
    [LOCAL],
  )
  renderScreen(<TaskBoard hosts={["local"]} {...props} />)
  await screen.findByRole("heading", { name: /Tasks \(\d+\)/ })
  return seen
}

const toggle = () => screen.getByRole("button", { name: "Tree" })
const click = (node: Element) => userEvent.setup({ delay: null }).click(node)
const titles = () =>
  [...document.querySelectorAll("[data-row-title]")].map((title) => title.textContent)
const rowOf = (title: string) => screen.getByText(title).closest("[data-task-row]") as HTMLElement
/** The number on the dependency mark of a row; null where it has none. */
const mark = (title: string) =>
  rowOf(title).querySelector("[data-dependencies]")?.textContent ?? null
const hints = (title: string) => rowOf(title).querySelector("p.sr-only")?.textContent ?? ""

async function markTooltip(title: string): Promise<HTMLElement> {
  const node = rowOf(title).querySelector("[data-dependencies]") as Element
  await userEvent.setup({ delay: null }).hover(node)
  return waitFor(() => {
    const open = document.querySelector<HTMLElement>("[data-slot=tooltip-content]")
    if (!open) throw new Error("no tooltip is open")
    return open
  })
}

it("draws no tree until the toggle is on, and counts every dependency of a task", async () => {
  await board()

  expect(toggle().textContent).toBe("Tree")
  expect(toggle().getAttribute("aria-pressed")).toBe("false")
  expect(titles()).toEqual(["Alpha", "Ship", "Paint", "Wire", "Design"])
  expect(document.querySelector("[data-tree-lines]")).toBeNull()
  expect([mark("Ship"), mark("Paint"), mark("Wire")]).toEqual(["2", "1", null])
})

it("puts a task under the lowest of its dependencies, and counts only the others", async () => {
  await board()
  await click(toggle())

  // Paint goes under Design, which is lower than Wire, so Ship goes under Paint.
  expect(titles()).toEqual(["Alpha", "Wire", "Design", "Paint", "Ship"])
  expect([mark("Ship"), mark("Paint")]).toEqual(["1", null])
  const others = await markTooltip("Ship")
  expect(within(others).getByText("Wire")).toBeTruthy()
  expect(within(others).queryByText("Paint")).toBeNull()
  // A reader without a pointer has the same from the link's description.
  expect(hints("Ship")).toContain("Under Paint, which it depends on. Depends on Wire")
  expect(rowOf("Ship").querySelectorAll('a:not([tabindex="-1"])')).toHaveLength(1)
})

it("names each counted task in the tooltip of the mark", async () => {
  await board()

  const tooltip = await markTooltip("Ship")
  expect(within(tooltip).getByText("Paint")).toBeTruthy()
  expect(within(tooltip).getByText("Wire")).toBeTruthy()
})

it("reads the title of a dependency that is not loaded when the tooltip opens", async () => {
  const seen = await board(
    [task("t2", "Ship", ["t1", "gone"])],
    {},
    {
      "/v1/tasks/t1": task("t1", "Elsewhere", []),
      "/v1/tasks/gone": () => errorResponse(404, "task_not_found", "no such task"),
    },
  )
  const reads = () => seen.filter((one) => one.url.pathname === "/v1/tasks/t1").length
  expect(reads()).toBe(0)

  const tooltip = await markTooltip("Ship")
  expect(await within(tooltip).findByText("Elsewhere")).toBeTruthy()
  expect(reads()).toBe(1)
  // A task that cannot be read is named by its id.
  expect(await within(tooltip).findByText("gone")).toBeTruthy()
})

it("counts a dependency that the board hides, and draws no line to it", async () => {
  keptOn()
  await board(TASKS, { statuses: ACTIVE_FILTER })

  // Design is finished, so Active hides it: Paint stands at the top and counts it.
  expect(titles()).toEqual(["Alpha", "Paint", "Wire", "Ship"])
  expect(hints("Ship")).toContain("Under Wire")
  expect(mark("Paint")).toBe("1")
  expect(within(await markTooltip("Paint")).getByText("Design")).toBeTruthy()
})

it("draws a dependency inside one parent, and none to a subtask of another", async () => {
  keptOn()
  const beta = { ...ALPHA, id: "p2", title: "Beta" }
  await board([
    ALPHA,
    task("t1", "Design", []),
    task("t2", "Paint", ["t1"]),
    beta,
    task("t3", "Ship", ["t1"], { parent_id: beta.id }),
  ])

  expect(hints("Paint")).toContain("Under Design, which it depends on")
  expect(mark("Paint")).toBeNull()
  // Design stands under Alpha, so Ship keeps its place under Beta and counts it.
  expect(hints("Ship")).not.toContain("Under")
  expect(mark("Ship")).toBe("1")
  const group = screen.getByRole("group", { name: "Beta: Subtasks" })
  expect(group.contains(rowOf("Ship"))).toBe(true)
  expect(group.contains(rowOf("Design"))).toBe(false)
})

it("joins only tasks of the same group", async () => {
  keptOn()
  localStorage.setItem("ariadne.board.group", "state")
  await board()

  // Wire works and Design is done: under State, Ship has only Paint beside it.
  const waiting = screen.getByRole("group", { name: "Waiting: Tasks" })
  const rows = [...waiting.querySelectorAll("[data-row-title]")].map((title) => title.textContent)
  expect(rows).toEqual(["Paint", "Ship"])
  expect([mark("Paint"), mark("Ship")]).toEqual(["1", "1"])
  expect(hints("Ship")).toContain("Under Paint")
  expect(hints("Paint")).not.toContain("Under")
})

it("counts the dependency of a task that no line can join to it at the deepest level", async () => {
  const chain = ["a", "b", "c", "d", "e"].map((id, index, all) =>
    task(id, `Deep ${id}`, index > 0 ? [all[index - 1] as string] : []),
  )
  keptOn()
  // Two tasks depend on the one at the fourth level: only one can stand under it.
  await board([ALPHA, ...chain, task("f", "First", ["e"]), task("g", "Second", ["e"])])

  expect(titles().slice(-3)).toEqual(["Deep e", "First", "Second"])
  expect([mark("Deep e"), mark("First"), mark("Second")]).toEqual([null, null, "1"])
  expect(hints("First")).toContain("Under Deep e")
  expect(hints("Second")).not.toContain("Under")
  expect(within(await markTooltip("Second")).getByText("Deep e")).toBeTruthy()
})

it("keeps the toggle on after a restart", async () => {
  await board()
  await click(toggle())
  cleanup()

  await board()
  expect(toggle().getAttribute("aria-pressed")).toBe("true")
  expect(titles()).toEqual(["Alpha", "Wire", "Design", "Paint", "Ship"])
})
