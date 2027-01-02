// @vitest-environment jsdom

/**
 * The `Group` control of the tasks board (desktop-app, "Group control in the
 * header"): the same tasks under their parents, in sections by state, or as one
 * flat list.
 */

import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, beforeEach, expect, it } from "vitest"

import type { AttentionListDto, SessionDto, TaskDto } from "@/api"
import { aFanOutStep, aSession, aSessionPage, aTask, aTaskPage } from "@/test/fixtures"
import { errorResponse, jsonResponse, renderScreen } from "@/test/harness"
import { BOX, forgetHosts, LOCAL, stubHosts } from "@/test/hosts"
import { pagedTasks } from "@/test/paged-tasks"
import { ACTIVE_FILTER } from "./filters"
import { TaskBoard } from "./task-board"

beforeEach(() => localStorage.clear())
afterEach(() => forgetHosts())

const protocol = (daemon_id: string) => ({ protocol: "remote-tasks-v1", daemon_id })
const at = (hour: number) => `2026-01-02T${String(hour).padStart(2, "0")}:00:00Z`

const parent = (id: string, title: string, rest: Partial<TaskDto>) =>
  aTask({ id, title, step: "deliver", steps: [aFanOutStep()], ...rest })
const ALPHA = parent("g-alpha", "Alpha", { status: "in_progress", updated_at: at(1) })
const BETA = parent("g-beta", "Beta", { status: "finished", step: null, updated_at: at(2) })
const task = (title: string, of: TaskDto | null, hour: number, rest: Partial<TaskDto>): TaskDto =>
  aTask({
    id: title,
    title,
    parent_id: of?.id ?? null,
    parent_step: of ? "deliver" : null,
    updated_at: at(hour),
    ...rest,
  })

/** One task of each kind, in no order of state or of activity. */
const TASKS = [
  ALPHA,
  BETA,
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

type BoardProps = Partial<Parameters<typeof TaskBoard>[0]>
type Form = "Parent" | "State" | "None"
const FORMS: Form[] = ["Parent", "State", "None"]
/** What the control calls each form. */
const LABELS: Record<Form, string> = {
  Parent: "Subtasks under their task",
  State: "Group by status",
  None: "No group",
}

/** The board as a reader left it, in one form of `Group`. */
function kept(form: Form) {
  localStorage.setItem("ariadne.board.group", form.toLowerCase())
}

async function board(props: BoardProps = {}) {
  renderScreen(<TaskBoard hosts={["local"]} {...props} />)
  await screen.findByRole("heading", { name: /Tasks \(\d+( loaded)?\)/ })
}

async function groupBy(name: Form) {
  const user = userEvent.setup({ delay: null })
  await user.click(screen.getByRole("combobox", { name: "Group" }))
  await user.click(await screen.findByRole("option", { name: LABELS[name] }))
}

const titles = (root: ParentNode = document) =>
  [...root.querySelectorAll("[data-row-title]")].map((title) => title.textContent)
/** The groups of a parent with its subtasks. */
const parents = () => screen.queryAllByRole("group", { name: /: Subtasks$/ }).length
const sections = () =>
  [...document.querySelectorAll("[data-section-line]")].map((line) => line.textContent)
const section = (name: string) => screen.getByRole("group", { name: `${name}: Tasks` })

it("starts on the subtasks under their task, and says each form in full with no label beside it", async () => {
  stubHosts({ local: daemon(TASKS, [ASKING]) })
  await board()

  const control = screen.getByRole("combobox", { name: "Group" })
  expect(within(control).getByText("Subtasks under their task")).toBeTruthy()
  expect(screen.queryByText("Group")).toBeNull()
  expect(parents()).toBe(2)
  const alpha = screen.getByRole("group", { name: "Alpha: Subtasks" })
  expect(titles(alpha)).toEqual(["Alpha", "asks", "broke", "next", "queued", "runs"])
  await userEvent.setup({ delay: null }).click(control)
  const offered = await screen.findAllByRole("option")
  expect(offered.map((option) => option.textContent)).toEqual([
    "Subtasks under their task",
    "Group by status",
    "No group",
  ])
})

it("shows the same tasks as one flat list under None, in three bands, each by newest activity", async () => {
  stubHosts({ local: daemon(TASKS, [ASKING]) })
  await board()
  await screen.findByText("Permission approval needed")
  await groupBy("None")

  expect(parents()).toBe(0)
  expect(sections()).toEqual([])
  expect(titles()).toEqual([
    // What needs the user: a flagged, a failed and a stalled task.
    ...["broke", "idle", "asks"],
    // The live tasks.
    ...["runs later", "next", "queued", "runs", "Alpha"],
    // The ended ones, those of a folded parent too.
    ...["dropped", "landed", "Beta"],
  ])
  expect(screen.getByRole("heading", { name: "Tasks (11)" })).toBeTruthy()
})

it("sorts by the activity of a task's session where that is newer than the task", async () => {
  const local = daemon(TASKS, [], { complete: true, items: [] })
  const page = local["/v1/tasks"]
  page.tasks = page.tasks.map((row) =>
    row.id === "runs" ? { ...row, last_activity_at: at(11) } : row,
  )
  stubHosts({ local })
  kept("None")
  await board({ statuses: ACTIVE_FILTER })

  await waitFor(() =>
    expect(titles()).toEqual(["idle", "runs", "runs later", "next", "queued", "asks", "Alpha"]),
  )
})

it("shows four sections under State, each with its name, its count and its tasks by newest activity", async () => {
  stubHosts({ local: daemon(TASKS, [ASKING]) })
  await board()
  await screen.findByText("Permission approval needed")
  await groupBy("State")

  expect(parents()).toBe(0)
  expect(sections()).toEqual(["Needs you3", "Working3", "Waiting2", "Done3"])
  expect(titles(section("Needs you"))).toEqual(["broke", "idle", "asks"])
  expect(titles(section("Working"))).toEqual(["runs later", "runs", "Alpha"])
  expect(titles(section("Waiting"))).toEqual(["next", "queued"])

  // Done starts folded, and opens from its chevron.
  expect(titles(section("Done"))).toEqual([])
  const expand = within(section("Done")).getByRole("button", { name: "Expand Done" })
  await userEvent.setup({ delay: null }).click(expand)
  expect(titles(section("Done"))).toEqual(["dropped", "landed", "Beta"])
  // The keyboard stays on the chevron that replaced the pressed one.
  expect(document.activeElement).toBe(
    within(section("Done")).getByRole("button", { name: "Collapse Done" }),
  )
})

it("shows no section that has no task", async () => {
  stubHosts({ local: daemon([task("runs", null, 1, { status: "in_progress" })]) })
  kept("State")
  await board()

  await waitFor(() => expect(sections()).toEqual(["Working1"]))
})

/** `local` answers its task list with `tasks`; `box` is a named host beside it. */
function twoHosts(tasks: unknown, onBox: TaskDto[] = []) {
  stubHosts(
    {
      local: { ...daemon([], [], { complete: true, items: [] }), "/v1/tasks": tasks },
      box: {
        ...daemon([], [], { complete: true, items: [] }),
        "/v1/tasks": aTaskPage(onBox),
        "/v1/remote-tasks/protocol": protocol("box-daemon"),
      },
    },
    [LOCAL, BOX],
  )
}
const failing = () => errorResponse(500, "internal", "tasks broke")
const FAR: Partial<TaskDto> = {
  host_daemon_id: "box-daemon",
  execution_context: {
    source_parent: null,
    source_daemon_id: "local-daemon",
    execution_owner: "box-daemon",
    workflow: { name: "saved", steps: [] },
    revision: 1,
    authorized: true,
    authorized_revision: 1,
  },
}

it.each(FORMS)("says what is loaded and loads the next page under %s", async (form) => {
  const tasks = Array.from({ length: 5 }, (_, index) => task(`t${index}`, null, index, {}))
  stubHosts({ local: { ...daemon([]), ...pagedTasks(tasks, 3) } }, [LOCAL])
  kept(form)
  await board()

  expect(screen.getByRole("heading", { name: "Tasks (3 loaded)" })).toBeTruthy()
  expect(titles().sort()).toEqual(["t2", "t3", "t4"])
  if (form === "State") expect(sections()).toEqual(["Working3 loaded"])

  fireEvent.click(screen.getByRole("button", { name: "Load more tasks" }))
  expect(await screen.findByRole("heading", { name: "Tasks (5)" })).toBeTruthy()
  expect(titles().sort()).toEqual(["t0", "t1", "t2", "t3", "t4"])
  if (form === "State") expect(sections()).toEqual(["Working5"])
})

it.each(FORMS)("calls no partial page empty under %s", async (form) => {
  const tasks = [
    ...["t2", "t1", "t0"].map((id) => task(id, ALPHA, 1, { status: "finished" })),
    ALPHA,
  ]
  stubHosts({ local: { ...daemon([]), ...pagedTasks(tasks, 2) } }, [LOCAL])
  kept(form)
  await board({ statuses: ACTIVE_FILTER })

  expect(screen.getByRole("heading", { name: "Tasks (0 loaded)" })).toBeTruthy()
  expect(screen.getByText("No active tasks loaded")).toBeTruthy()
})

it.each(FORMS)(
  "says that tasks are not loaded, and not that there are none, while a host is unread under %s",
  async (form) => {
    // The one task that did load is finished, so Active hides it.
    twoHosts(failing, [task("landed", null, 1, { status: "finished" })])
    kept(form)
    await board({
      hosts: ["local", "box"],
      statuses: ACTIVE_FILTER,
    })

    expect(await screen.findByText("Tasks are not loaded")).toBeTruthy()
    expect(screen.queryByText(/No (active )?tasks/)).toBeNull()
  },
)

it.each(FORMS)(
  "says that tasks are not loaded while their first read is pending, under %s",
  async (form) => {
    let answer: (response: Response) => void = () => {}
    const held = new Promise<Response>((resolve) => {
      answer = resolve
    })
    twoHosts(() => held)
    kept(form)
    renderScreen(<TaskBoard hosts={["local"]} />)

    expect(await screen.findByText("Tasks are not loaded")).toBeTruthy()
    expect(screen.queryByText("No tasks")).toBeNull()
    // The text leaves with the answer.
    await act(async () => answer(jsonResponse(aTaskPage([]))))
    expect(await screen.findByText("No tasks")).toBeTruthy()
    expect(screen.queryByText("Tasks are not loaded")).toBeNull()
  },
)

it.each(FORMS)("shows a far task once, and not its worker's copy, under %s", async (form) => {
  const far = task("far", null, 1, { ...FAR, steps: [] })
  twoHosts(aTaskPage([far]), [far])
  kept(form)
  await board({ hosts: ["local", "box"], showHost: true })

  await waitFor(() => expect(titles()).toEqual(["far"]))
  expect(screen.getByRole("heading", { name: "Tasks (1)" })).toBeTruthy()
  // The row is the source's, and names the host the task runs on.
  const row = screen.getByText("far").closest("[data-task-row]") as HTMLElement
  expect(within(row).getByRole("link", { name: /far/ }).getAttribute("href")).not.toContain("host=")
  expect(
    row
      .querySelector("[data-column=host]")
      ?.querySelector("[aria-label]")
      ?.getAttribute("aria-label"),
  ).toBe("box")
})

it.each(FORMS)("names no host on a far task under a picked host, under %s", async (form) => {
  twoHosts(
    aTaskPage([
      task("far", null, 1, FAR),
      task("near", null, 2, { host_daemon_id: "local-daemon" }),
    ]),
  )
  kept(form)
  await board({ hosts: ["local", "box"], selected: new Set(["box"]) })

  await waitFor(() => expect(titles()).toEqual(["far"]))
  expect(document.querySelector("[data-column=host]")?.textContent).toBe("")
  const heads = [...document.querySelectorAll("[data-board-head] > *")]
  expect(heads.map((name) => name.textContent)).not.toContain("Host")
})

it("links a subtask to its parent in a Parent column under State and None, outside the row's link", async () => {
  stubHosts({
    local: daemon([ALPHA, task("runs", ALPHA, 1, {}), task("alone", null, 2, { steps: [] })]),
  })
  await board()
  const heads = () =>
    [...document.querySelectorAll("[data-board-head] > *")].map((name) => name.textContent)
  await screen.findByText("runs")
  expect(heads()).not.toContain("Parent")

  for (const form of ["State", "None"] as const) {
    cleanup()
    kept(form)
    await board()
    await screen.findByText("runs")
    expect(heads().slice(0, 2)).toEqual(["Task", "Parent"])
    const row = screen.getByText("runs").closest("[data-task-row]") as HTMLElement
    const link = within(row).getByRole("link", { name: "Alpha" })
    expect(link.getAttribute("href")).toContain("task=g-alpha")
    const stops = [...row.querySelectorAll<HTMLElement>("a, button, [tabindex]")].filter(
      (node) => node.tabIndex >= 0,
    )
    expect(stops).toHaveLength(1)
    expect(stops[0]?.contains(link)).toBe(false)
    // A task with no parent has an empty cell there.
    const alone = screen.getByText("alone").closest("[data-task-row]")
    expect(alone?.querySelector("[data-column=parent]")?.textContent ?? "").toBe("")
  }
})

it.each<[string, BoardProps, string[]]>([
  [
    "the Active filter",
    { statuses: ACTIVE_FILTER },
    ["Alpha", "asks", "idle", "runs", "runs later", "queued", "next"],
  ],
  ["the title search", { query: "landed" }, ["Beta", "landed"]],
])("gives the same tasks in each form of Group under %s", async (_name, props, expected) => {
  stubHosts({ local: daemon(TASKS) })
  // Every fold open, so that each form draws all of its rows.
  localStorage.setItem(
    "ariadne.board.collapsed-lanes",
    JSON.stringify({ collapsed: [], expanded: [`task:${BETA.id}`, "state:done"] }),
  )

  for (const form of FORMS) {
    kept(form)
    await board(props)
    expect(titles().sort()).toEqual([...expected].sort())
    cleanup()
  }
})

it("gives the same tasks in each form of Group under a picked host", async () => {
  const far = { host_daemon_id: "box-daemon" }
  const near = { host_daemon_id: "local-daemon" }
  stubHosts(
    {
      local: daemon([
        { ...ALPHA, ...near },
        task("here", ALPHA, 1, near),
        task("there", ALPHA, 2, far),
        task("alone there", null, 3, { ...far, steps: [] }),
      ]),
      box: { ...daemon([]), "/v1/remote-tasks/protocol": protocol("box-daemon") },
    },
    [LOCAL, BOX],
  )

  for (const form of FORMS) {
    cleanup()
    kept(form)
    await board({ hosts: ["local", "box"], selected: new Set(["box"]) })
    await waitFor(() => expect(titles().sort()).toEqual(["Alpha", "alone there", "there"]))
  }
})

it("shows the attention blocks of a task below its row in each form of Group", async () => {
  stubHosts({ local: daemon(TASKS, [ASKING]) })

  for (const form of FORMS) {
    cleanup()
    kept(form)
    await board()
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
  expect(
    within(screen.getByRole("combobox", { name: "Group" })).getByText("Group by status"),
  ).toBeTruthy()
  expect(titles(section("Done"))).toEqual(["dropped", "landed", "Beta"])
  expect(titles(section("Waiting"))).toEqual([])
})

it("keeps the fold of a parent after a restart", async () => {
  stubHosts({ local: daemon(TASKS) })
  await board()
  const user = userEvent.setup({ delay: null })
  await user.click(screen.getByRole("button", { name: "Collapse Alpha" }))
  await user.click(screen.getByRole("button", { name: "Expand Beta" }))
  cleanup()

  await board()
  expect(screen.getByRole("button", { name: "Expand Alpha" })).toBeTruthy()
  expect(screen.getByRole("button", { name: "Collapse Beta" })).toBeTruthy()
  expect(titles().sort()).toEqual(["Alpha", "Beta", "dropped", "idle", "landed", "runs later"])
})

it("says that there is no task in each form of Group", async () => {
  stubHosts({ local: daemon([]) })
  for (const form of FORMS) {
    cleanup()
    kept(form)
    await board()
    expect(screen.getByText("No tasks")).toBeTruthy()
  }
})
