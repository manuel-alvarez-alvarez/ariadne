// @vitest-environment jsdom

/**
 * The `Group` control of the goals board (spec 015, rule 143): the same tasks
 * under their goals, in sections by state, or as one flat list.
 */

import { cleanup, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, beforeEach, expect, it } from "vitest"

import type { AttentionListDto, GoalDto, SessionDto, TaskDto } from "@/api"
import { aGoal, aSession, aSessionPage, aTask, aTaskPage } from "@/test/fixtures"
import { renderScreen } from "@/test/harness"
import { BOX, forgetHosts, LOCAL, stubHosts } from "@/test/hosts"
import { GoalBoard } from "./goal-board"

beforeEach(() => localStorage.clear())
afterEach(() => forgetHosts())

const protocol = (daemon_id: string) => ({ protocol: "remote-tasks-v1", daemon_id })
const at = (hour: number) => `2026-01-02T${String(hour).padStart(2, "0")}:00:00Z`

const ALPHA = aGoal({ id: "g-alpha", title: "Alpha", status: "active", updated_at: at(1) })
const BETA = aGoal({ id: "g-beta", title: "Beta", status: "completed", updated_at: at(2) })
const task = (title: string, goal: GoalDto | null, hour: number, rest: Partial<TaskDto>): TaskDto =>
  aTask({ id: title, title, goal_id: goal?.id ?? null, updated_at: at(hour), ...rest })

/** One task of each kind, in no order of state or of activity. */
const TASKS = [
  task("asks", ALPHA, 3, { status: "in_progress" }),
  task("broke", ALPHA, 5, { status: "failed", reason: "boom" }),
  task("idle", null, 4, { status: "in_progress", stalled: true, steps: [] }),
  task("runs", ALPHA, 2, { status: "in_progress" }),
  task("runs later", null, 9, { status: "in_progress", steps: [] }),
  task("queued", ALPHA, 6, { status: "pending" }),
  task("next", ALPHA, 7, { status: "ready" }),
  task("landed", BETA, 8, { status: "finished" }),
  task("dropped", BETA, 10, { status: "cancelled" }),
]
const ASKING = aSession({
  task_id: "asks",
  attention_reason: "waiting_permission",
  last_activity_at: at(3),
})
const ATTENTION: AttentionListDto = {
  complete: true,
  items: [
    {
      id: "request",
      occurrence: "o-1",
      producer: "agent_request",
      reason: "unknown",
      summary: "Permission approval needed",
      required_action: "Answer in the console.",
      since: at(3),
      affected: [{ kind: "session", id: ASKING.id, label: "agent" }],
      target: { kind: "console", session_id: ASKING.id },
    },
  ],
}

function daemon(tasks: TaskDto[], sessions: SessionDto[] = [], attention = ATTENTION) {
  return {
    "/v1/tasks": aTaskPage(tasks),
    "/v1/sessions": aSessionPage(sessions),
    "/v1/attention": attention,
    "/v1/remote-tasks/protocol": protocol("local-daemon"),
  }
}

type BoardProps = Partial<Parameters<typeof GoalBoard>[0]>

async function board(props: BoardProps = {}) {
  renderScreen(
    <GoalBoard
      hosts={["local"]}
      goals={[ALPHA, BETA].map((goal) => ({ ...goal, host: "local" }))}
      {...props}
    />,
  )
  await screen.findByRole("heading", { name: /Tasks \(\d+\)/ })
}

async function groupBy(name: "Goal" | "State" | "None") {
  const user = userEvent.setup({ delay: null })
  await user.click(screen.getByRole("combobox", { name: "Group" }))
  await user.click(await screen.findByRole("option", { name }))
}

const titles = (root: ParentNode = document) =>
  [...root.querySelectorAll("[data-row-title]")].map((title) => title.textContent)
const goalLines = () => document.querySelectorAll("[data-goal-line]").length
const sections = () =>
  [...document.querySelectorAll("[data-section-line]")].map((line) => line.textContent)
const section = (name: string) => screen.getByRole("group", { name: `${name}: Tasks` })

it("groups by goal at first, and offers Goal, State and None", async () => {
  stubHosts({ local: daemon(TASKS, [ASKING]) })
  await board()

  const control = screen.getByRole("combobox", { name: "Group" })
  expect(within(control).getByText("Goal")).toBeTruthy()
  expect(goalLines()).toBe(2)
  await userEvent.setup({ delay: null }).click(control)
  const offered = await screen.findAllByRole("option")
  expect(offered.map((option) => option.textContent)).toEqual(["Goal", "State", "None"])
})

it("shows the same tasks as one flat list under None, in three bands, each by newest activity", async () => {
  stubHosts({ local: daemon(TASKS, [ASKING]) })
  await board()
  await screen.findByText("Permission approval needed")
  await groupBy("None")

  expect(goalLines()).toBe(0)
  expect(sections()).toEqual([])
  expect(titles()).toEqual([
    // What needs the user: a flagged, a failed and a stalled task.
    ...["broke", "idle", "asks"],
    // The live tasks.
    ...["runs later", "next", "queued", "runs"],
    // The ended ones, those of a folded goal too.
    ...["dropped", "landed"],
  ])
  expect(screen.getByRole("heading", { name: "Tasks (9)" })).toBeTruthy()
})

it("sorts by the activity of a task's session where that is newer than the task", async () => {
  const session = aSession({ task_id: "runs", last_activity_at: at(11) })
  stubHosts({ local: daemon(TASKS, [session], { complete: true, items: [] }) })
  await board({ activeOnly: true })
  await groupBy("None")

  await waitFor(() =>
    expect(titles()).toEqual(["broke", "idle", "runs", "runs later", "next", "queued", "asks"]),
  )
})

it("shows four sections under State, each with its name, its count and its tasks by newest activity", async () => {
  stubHosts({ local: daemon(TASKS, [ASKING]) })
  await board()
  await screen.findByText("Permission approval needed")
  await groupBy("State")

  expect(goalLines()).toBe(0)
  expect(sections()).toEqual(["Needs you3", "Working2", "Waiting2", "Done2"])
  expect(titles(section("Needs you"))).toEqual(["broke", "idle", "asks"])
  expect(titles(section("Working"))).toEqual(["runs later", "runs"])
  expect(titles(section("Waiting"))).toEqual(["next", "queued"])

  // Done starts folded, and opens from its chevron.
  expect(titles(section("Done"))).toEqual([])
  const expand = within(section("Done")).getByRole("button", { name: "Expand Done" })
  await userEvent.setup({ delay: null }).click(expand)
  expect(titles(section("Done"))).toEqual(["dropped", "landed"])
  // The keyboard stays on the chevron that replaced the pressed one.
  expect(document.activeElement).toBe(
    within(section("Done")).getByRole("button", { name: "Collapse Done" }),
  )
})

it("shows no section that has no task", async () => {
  stubHosts({ local: daemon([task("runs", ALPHA, 1, { status: "in_progress" })]) })
  await board()
  await groupBy("State")

  expect(sections()).toEqual(["Working1"])
})

it("links each task to its goal in a Goal column under State and None, outside the row's link", async () => {
  stubHosts({ local: daemon([task("runs", ALPHA, 1, {}), task("alone", null, 2, { steps: [] })]) })
  await board()
  const heads = () =>
    [...document.querySelectorAll("[data-board-head] > *")].map((name) => name.textContent)
  await screen.findByText("runs")
  expect(heads()).not.toContain("Goal")

  for (const form of ["State", "None"] as const) {
    await groupBy(form)
    expect(heads().slice(0, 2)).toEqual(["Task", "Goal"])
    const row = screen.getByText("runs").closest("[data-task-row]") as HTMLElement
    const link = within(row).getByRole("link", { name: "Alpha" })
    expect(link.getAttribute("href")).toContain("goal=g-alpha")
    const stops = [...row.querySelectorAll<HTMLElement>("a, button, [tabindex]")].filter(
      (node) => node.tabIndex >= 0,
    )
    expect(stops).toHaveLength(1)
    expect(stops[0]?.contains(link)).toBe(false)
    const alone = screen.getByText("alone").closest("[data-task-row]")
    expect(alone?.querySelector("[data-column=goal]")).toBeNull()
  }
})

it.each<[string, BoardProps, string[]]>([
  ["the Active filter", { activeOnly: true }, TASKS.slice(0, 7).map((one) => one.title)],
  // The page searches the goals; the board narrows the tasks with no goal.
  [
    "the title search",
    { query: "later", goals: [{ ...BETA, host: "local" }] },
    ["runs later", "landed", "dropped"],
  ],
])("gives the same tasks in each form of Group under %s", async (_name, props, expected) => {
  stubHosts({ local: daemon(TASKS) })
  // Every fold open, so that each form draws all of its rows.
  localStorage.setItem(
    "ariadne.goals.collapsed-lanes",
    JSON.stringify({ collapsed: [], expanded: [BETA.id, "state:done"] }),
  )
  await board(props)

  for (const form of ["Goal", "State", "None"] as const) {
    await groupBy(form)
    expect(titles().sort()).toEqual([...expected].sort())
  }
})

it("gives the same tasks in each form of Group under a picked host", async () => {
  const far = { host_daemon_id: "box-daemon" }
  const near = { host_daemon_id: "local-daemon" }
  stubHosts(
    {
      local: daemon([
        task("here", ALPHA, 1, near),
        task("there", ALPHA, 2, far),
        task("alone there", null, 3, { ...far, steps: [] }),
      ]),
      box: { ...daemon([]), "/v1/remote-tasks/protocol": protocol("box-daemon") },
    },
    [LOCAL, BOX],
  )
  await board({ hosts: ["local", "box"], selected: new Set(["box"]) })

  for (const form of ["Goal", "State", "None"] as const) {
    await groupBy(form)
    await waitFor(() => expect(titles().sort()).toEqual(["alone there", "there"]))
  }
})

it("shows the attention blocks of a task below its row in each form of Group", async () => {
  stubHosts({ local: daemon(TASKS, [ASKING]) })
  await board()

  for (const form of ["Goal", "State", "None"] as const) {
    await groupBy(form)
    const block = (await screen.findByText("Permission approval needed")).closest(
      "[data-attention-blocks]",
    )
    expect(titles(block?.previousElementSibling as HTMLElement)).toEqual(["asks"])
    expect(document.querySelectorAll("[data-attention-blocks]")).toHaveLength(1)
  }
})

it("keeps the form of Group and the fold of a section after a restart", async () => {
  stubHosts({ local: daemon(TASKS) })
  await board()
  await groupBy("State")
  const user = userEvent.setup({ delay: null })
  await user.click(screen.getByRole("button", { name: "Expand Done" }))
  await user.click(screen.getByRole("button", { name: "Collapse Waiting" }))
  cleanup()

  await board()
  expect(within(screen.getByRole("combobox", { name: "Group" })).getByText("State")).toBeTruthy()
  expect(titles(section("Done"))).toEqual(["dropped", "landed"])
  expect(titles(section("Waiting"))).toEqual([])
})

it("says that there is no task under State and None on a board of goals alone", async () => {
  stubHosts({ local: daemon([]) })
  await board()
  for (const form of ["State", "None"] as const) {
    await groupBy(form)
    expect(screen.getByText("No tasks")).toBeTruthy()
  }
})
