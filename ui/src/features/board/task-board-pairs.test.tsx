// @vitest-environment jsdom

/**
 * A review or babysit row of the tasks board under the task that opened its
 * pull request (desktop-app, "Review or babysit row under its original task"). The tree lines are
 * in the browser tests.
 */

import { act, screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, beforeEach, expect, it } from "vitest"

import type { TaskDto, WorkflowStepDto } from "@/api"
import { dispatchDomainEvent } from "@/events/dispatch"
import { aFanOutStep, aSessionPage, aTask, aWorkflow } from "@/test/fixtures"
import { renderScreen } from "@/test/harness"
import { forgetHosts, LOCAL, stubHosts } from "@/test/hosts"
import { pagedTasks } from "@/test/paged-tasks"
import { ACTIVE_FILTER } from "./filters"
import { TaskBoard } from "./task-board"

beforeEach(() => localStorage.clear())
afterEach(() => forgetHosts())

const PR = "https://github.com/acme/app/pull/712"
const at = (hour: number) => `2026-01-02T${String(hour).padStart(2, "0")}:00:00Z`

/** The id is the place in the daemon's list: the newest, the highest, first. */
const task = (id: string, title: string, rest: Partial<TaskDto> = {}) =>
  aTask({ id, title, status: "in_progress", updated_at: at(1), ...rest })

/** A review or babysit task: no parent, one column, the URL of its request. */
function operation(
  id: string,
  title: string,
  kind: "review" | "babysit",
  rest: Partial<TaskDto> = {},
) {
  const column = {
    ...(aWorkflow().steps[0] as WorkflowStepDto),
    id: kind,
    title: kind === "review" ? "Review" : "Babysit",
  }
  return task(id, title, {
    operation: kind,
    pr_url: PR,
    steps: [column],
    step: kind,
    ...rest,
  })
}

const ALPHA = task("p1", "Alpha", { step: "deliver", steps: [aFanOutStep()], updated_at: at(0) })
const ofAlpha = { parent_id: ALPHA.id, parent_step: "deliver" }
const DENSE = task("t1", "Dense", { ...ofAlpha, pr_url: PR, updated_at: at(2) })
const GROUP = task("t2", "Group", {
  ...ofAlpha,
  depends_on: ["t1"],
  status: "pending",
  updated_at: at(3),
})
const LOOSE = task("t3", "Loose", { steps: [], updated_at: at(4) })
// The babysit is the newer of the two, so the list has it first.
const REVIEW = operation("t4", "Review of Dense", "review", { updated_at: at(5) })
const BABYSIT = operation("t5", "Babysit of Dense", "babysit", { updated_at: at(6) })
const TASKS = [BABYSIT, REVIEW, LOOSE, GROUP, DENSE, ALPHA]

type Form = "parent" | "state" | "none"

function kept(group: Form, tree: boolean) {
  localStorage.setItem("ariadne.board.group", group)
  if (tree) localStorage.setItem("ariadne.board.tree", "on")
}

async function board(tasks = TASKS, props: Partial<Parameters<typeof TaskBoard>[0]> = {}) {
  stubHosts(
    {
      local: {
        "/v1/sessions": aSessionPage([]),
        "/v1/attention": { items: [], complete: true },
        "/v1/remote-tasks/protocol": { protocol: "remote-tasks-v1", daemon_id: "local-daemon" },
        ...pagedTasks(tasks),
      },
    },
    [LOCAL],
  )
  const screenOf = renderScreen(<TaskBoard hosts={["local"]} {...props} />)
  await screen.findByRole("heading", { name: /Tasks \(\d+\)/ })
  return screenOf
}

const titles = (root: ParentNode = document) =>
  [...root.querySelectorAll("[data-row-title]")].map((title) => title.textContent)
const rowOf = (title: string) => screen.getByText(title).closest("[data-task-row]") as HTMLElement
const hints = (title: string) => rowOf(title).querySelector("p.sr-only")?.textContent ?? ""
const originalMark = (title: string) =>
  rowOf(title).querySelector<HTMLAnchorElement>("a[data-original]")
const alpha = () => screen.getByRole("group", { name: "Alpha: Subtasks" })
const section = (name: string) => screen.getByRole("group", { name: `${name}: Tasks` })

it.each([false, true])(
  "keeps a review under a subtask, then its babysit, with Tree %s",
  async (tree) => {
    kept("parent", tree)
    await board()

    // Both stand before the task that depends on the original.
    expect(titles(alpha())).toEqual([
      "Alpha",
      "Dense",
      "Review of Dense",
      "Babysit of Dense",
      "Group",
    ])
    expect(titles()).toHaveLength(6)
    expect(screen.getByRole("heading", { name: "Tasks (6)" })).toBeTruthy()
    for (const title of ["Review of Dense", "Babysit of Dense"]) {
      expect(hints(title)).toContain("Original task Dense")
      expect(hints(title)).not.toContain("depends on")
      expect(originalMark(title)).toBeNull()
    }
  },
)

it.each([false, true])(
  "shows them directly under their original task in the flat list, with Tree %s",
  async (tree) => {
    kept("none", tree)
    await board()

    expect(titles()).toEqual(
      tree
        ? ["Loose", "Dense", "Review of Dense", "Babysit of Dense", "Group", "Alpha"]
        : ["Loose", "Group", "Dense", "Review of Dense", "Babysit of Dense", "Alpha"],
    )
  },
)

it.each([false, true])(
  "shows them under their original task where the two are in one section of State, with Tree %s",
  async (tree) => {
    kept("state", tree)
    await board()

    expect(titles(section("Working"))).toEqual([
      "Loose",
      "Dense",
      "Review of Dense",
      "Babysit of Dense",
      "Alpha",
    ])
    expect(originalMark("Review of Dense")).toBeNull()
  },
)

it.each([false, true])(
  "leaves a row in its own section of State, with a mark that links to its original task, with Tree %s",
  async (tree) => {
    kept("state", tree)
    await board([BABYSIT, { ...REVIEW, status: "pending" }, LOOSE, DENSE])

    expect(titles(section("Working"))).toEqual(["Loose", "Dense", "Babysit of Dense"])
    expect(titles(section("Waiting"))).toEqual(["Review of Dense"])
    const mark = originalMark("Review of Dense") as HTMLAnchorElement
    expect(mark.getAttribute("aria-label")).toBe("Original task: Dense")
    expect(mark.getAttribute("href")).toBe("/?task=t1")
    // It is a link of its own, outside the row's link, and takes no tab stop.
    expect(mark.parentElement?.closest("a")).toBeNull()
    expect(mark.tabIndex).toBe(-1)
    expect(hints("Review of Dense")).toContain("Original task Dense")
    // The babysit is in the section of its original task.
    expect(originalMark("Babysit of Dense")).toBeNull()

    await userEvent.setup({ delay: null }).hover(mark)
    const open = await screen.findByText("Original task")
    expect(within(open.parentElement as HTMLElement).getByText("Dense")).toBeTruthy()
  },
)

it("keeps the place of a row that has no shown original task", async () => {
  kept("parent", false)
  const other = operation("t6", "Review of another", "review", {
    pr_url: "https://github.com/acme/app/pull/9",
    updated_at: at(7),
  })
  // Two operations of one request are no original task of each other.
  const lone = operation("t7", "Babysit of another", "babysit", {
    pr_url: other.pr_url,
    updated_at: at(8),
  })
  await board([lone, other, DENSE])

  expect(titles()).toEqual(["Babysit of another", "Review of another", "Dense"])
  for (const title of ["Babysit of another", "Review of another"]) {
    expect(rowOf(title).closest("[role=group]")).toBeNull()
    expect(originalMark(title)).toBeNull()
    expect(hints(title)).not.toContain("Original task")
    expect(rowOf(title).querySelector("[data-tree-lines]")).toBeNull()
  }
})

it("keeps the place of a row whose original task the board hides", async () => {
  kept("none", false)
  await board([BABYSIT, { ...DENSE, status: "finished" }, LOOSE], { statuses: ACTIVE_FILTER })

  expect(titles()).toEqual(["Babysit of Dense", "Loose"])
  expect(originalMark("Babysit of Dense")).toBeNull()
  expect(hints("Babysit of Dense")).not.toContain("Original task")
})

it("folds a review and a babysit with the parent of their original task", async () => {
  await board([BABYSIT, { ...REVIEW, status: "finished" }, { ...DENSE, status: "finished" }, ALPHA])
  expect(titles()).toEqual(["Alpha", "Dense", "Review of Dense", "Babysit of Dense"])

  await userEvent
    .setup({ delay: null })
    .click(screen.getByRole("button", { name: "Collapse Alpha" }))
  expect(titles()).toEqual(["Alpha"])
  expect(screen.getByRole("heading", { name: "Tasks (4)" })).toBeTruthy()
})

it.each(["in_progress", "finished"] as const)(
  "names the operation in the Workflow cell of a %s review or babysit",
  async (status) => {
    const step = status === "finished" ? { status, step: null } : {}
    await board([{ ...BABYSIT, ...step }, { ...REVIEW, ...step }, DENSE])

    const named = (title: string) =>
      rowOf(title).querySelector("[data-column=steps] [data-step-name]")?.textContent
    expect(named("Review of Dense")).toBe("Review")
    expect(named("Babysit of Dense")).toBe("Babysit")
  },
)

it("sorts a parent first when a review under one of its subtasks needs the user", async () => {
  const failed = { ...REVIEW, status: "failed" as const, step: null }
  await board([failed, LOOSE, DENSE, ALPHA])

  // Without the review, the newer task Loose stands over Alpha.
  expect(titles()).toEqual(["Alpha", "Dense", "Review of Dense", "Loose"])
})

it.each([
  ["parent", false],
  ["parent", true],
  ["state", false],
  ["state", true],
  ["none", false],
  ["none", true],
] as const)("shows each task in one row under %s, with Tree %s", async (group, tree) => {
  kept(group, tree)
  // A second task with the request, and a review apart from its original task.
  const second = task("t0", "Second", { steps: [], pr_url: PR })
  await board([BABYSIT, { ...REVIEW, status: "pending" }, LOOSE, GROUP, DENSE, ALPHA, second])

  expect(titles().sort()).toEqual([
    "Alpha",
    "Babysit of Dense",
    "Dense",
    "Group",
    "Loose",
    "Review of Dense",
    "Second",
  ])
})

it("puts the row that it builds from a task event under its original task", async () => {
  const { queryClient } = await board([LOOSE, DENSE, ALPHA])

  // The daemon's list has no review: the row is the one built from the event.
  act(() =>
    dispatchDomainEvent(queryClient, "local", { event: "task_updated", data: { task: REVIEW } }),
  )

  expect(await screen.findByText("Review of Dense")).toBeTruthy()
  expect(titles(alpha())).toEqual(["Alpha", "Dense", "Review of Dense"])
  expect(hints("Review of Dense")).toContain("Original task Dense")
})
