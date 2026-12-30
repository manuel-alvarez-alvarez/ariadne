// @vitest-environment jsdom

/**
 * The task lists by page: which screens read one page, which read them all,
 * what a list says while pages are left, and what reads the whole task.
 */

import { act, fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, beforeEach, expect, it, vi } from "vitest"

import { type GoalDto, qk, rememberHosts, type TaskDto } from "@/api"
import { dispatchDomainEvent } from "@/events/dispatch"
import { CommandPalette } from "@/features/command-palette/command-palette"
import { GoalActions } from "@/features/goals/goal-actions"
import { GoalBoard } from "@/features/goals/goal-board"
import { GoalPanel } from "@/features/goals/goal-panel"
import { GoalTasks } from "@/features/goals/goal-tasks"
import { GoalsListPage } from "@/features/goals/goals-list-page"
import { SessionsPage } from "@/features/sessions/sessions-page"
import { aGoal, aSession, aSessionPage, aTask, aTaskRow } from "@/test/fixtures"
import { errorResponse, renderScreen } from "@/test/harness"
import { headerMenuItem } from "@/test/header-menu"
import { BOX, forgetHosts, LOCAL, type SeenRequest, stubHosts } from "@/test/hosts"
import { stubObserver } from "@/test/near-end"
import { pagedTasks } from "@/test/paged-tasks"
import { TaskCard } from "./task-card"
import { CreateTaskDialog, EditTaskDialog } from "./task-form-dialog"
import { TaskRow } from "./task-row"

const EMPTY = {
  "/v1/attention": { items: [], complete: true },
  "/v1/sessions": aSessionPage([]),
  "/v1/goals": [],
  "/v1/repositories": [],
  "/v1/models": [],
  "/v1/skills": [],
  "/v1/workflows": [],
}

beforeEach(() => localStorage.clear())
afterEach(() => forgetHosts())

/** `count` tasks of `goal`, the ids in the order they were created. */
function tasksOf(goal: GoalDto, count: number, first = 0): TaskDto[] {
  return Array.from({ length: count }, (_, index) => {
    const number = String(first + index).padStart(5, "0")
    return aTask({ id: `task-${number}`, goal_id: goal.id, title: `Task ${number}` })
  })
}

/** The cursor of each `GET /v1/tasks` sent, null for a first page. */
function pagesRead(seen: SeenRequest[], origin?: string): (string | null)[] {
  return seen
    .filter((one) => one.method === "GET" && one.url.pathname === "/v1/tasks")
    .filter((one) => !origin || one.origin === origin)
    .map((one) => one.url.searchParams.get("cursor"))
}

/** The reads of whole tasks, `GET /v1/tasks/{id}`. */
function wholeReads(seen: SeenRequest[]): string[] {
  return seen
    .filter((one) => one.method === "GET" && one.url.pathname.startsWith("/v1/tasks/"))
    .map((one) => one.url.pathname)
}

/** The reader scrolls the box around the task list. */
function scroll() {
  fireEvent.scroll(screen.getByRole("region", { name: "Goals board" }))
}

it("reads one page of each host's tasks for the first screen, with 1,200 tasks on each", async () => {
  const observer = stubObserver()
  const goals = Array.from({ length: 12 }, (_, index) =>
    aGoal({ id: `goal-${index}`, title: `Goal ${index}`, status: "completed" }),
  )
  const tasks = goals.flatMap((goal, index) => tasksOf(goal, 100, index * 100))
  const answers = { ...EMPTY, "/v1/goals": goals, ...pagedTasks(tasks) }
  const seen = stubHosts({ local: answers, box: answers }, [LOCAL, BOX])
  // A seed gives the client the app's own rule: a cached list is not stale.
  renderScreen(<GoalsListPage />, { route: "/goals", seed: () => {} })

  expect(await screen.findByRole("heading", { name: "Tasks (400 loaded)" })).toBeTruthy()
  // The end of a folded board is in view at once. Nothing watches for it yet.
  expect(observer.count()).toBe(0)
  expect(pagesRead(seen, new URL(LOCAL.endpoint ?? "").origin)).toEqual([null])
  expect(pagesRead(seen, new URL(BOX.endpoint ?? "").origin)).toEqual([null])
  expect(seen.every((one) => !one.url.pathname.startsWith("/v1/tasks/"))).toBe(true)
})

it("asks for 200 rows and loads the next page when the reader scrolls to the end", async () => {
  const observer = stubObserver()
  const goal = aGoal({ status: "completed" })
  const seen = stubHosts(
    { local: { ...EMPTY, "/v1/goals": [goal], ...pagedTasks(tasksOf(goal, 450)) } },
    [LOCAL],
  )
  renderScreen(<GoalsListPage />, { route: "/goals" })
  await screen.findByRole("heading", { name: "Tasks (200 loaded)" })
  expect(seen.find((one) => one.url.pathname === "/v1/tasks")?.url.searchParams.get("limit")).toBe(
    "200",
  )

  scroll()
  observer.reach()
  await screen.findByRole("heading", { name: "Tasks (400 loaded)" })
  // One scroll loads one page.
  observer.reach()
  expect(pagesRead(seen)).toEqual([null, "task-00250"])

  await userEvent
    .setup({ delay: null })
    .click(screen.getByRole("button", { name: "Load more tasks" }))
  await screen.findByRole("heading", { name: "Tasks (450)" })
  expect(pagesRead(seen)).toEqual([null, "task-00250", "task-00050"])
  expect(screen.queryByRole("button", { name: "Load more tasks" })).toBeNull()
})

it("shows an old task of a live goal on the Active board, with no page left for the ended goals", async () => {
  const live = aGoal({ id: "g-live", title: "Live goal", status: "active" })
  const done = aGoal({ id: "g-done", title: "Done goal", status: "completed" })
  const tasks = [
    ...tasksOf(live, 1),
    ...tasksOf(done, 650, 1).map((task) => ({ ...task, status: "finished" as const })),
    aTask({ id: "task-00700", goal_id: null, title: "Alone", status: "finished" }),
  ]
  const seen = stubHosts(
    {
      local: {
        ...EMPTY,
        "/v1/goals": (url: URL) =>
          Response.json(url.searchParams.get("status")?.includes("completed") ? [done] : [live]),
        ...pagedTasks(tasks, 200, [done]),
      },
    },
    [LOCAL],
  )
  renderScreen(<GoalsListPage />, { route: "/goals?status=planning,active" })

  expect(await screen.findByRole("heading", { name: "Tasks (1)" })).toBeTruthy()
  expect(screen.getByText("Task 00000")).toBeTruthy()
  expect(screen.queryByRole("button", { name: "Load more tasks" })).toBeNull()
  expect(pagesRead(seen)).toEqual([null])

  // The other views show the ended goals, so their pages are there to load.
  fireEvent.click(screen.getByRole("tab", { name: "Finished" }))
  expect(await screen.findByRole("button", { name: "Load more tasks" })).toBeTruthy()
})

it("takes the pages of a goal that ends off the Active board, and shows the older goal", async () => {
  const old = aGoal({ id: "g-old", title: "Old goal", status: "active" })
  const ending = aGoal({ id: "g-ending", title: "Ending goal", status: "active" })
  const ended: GoalDto[] = []
  const tasks = [...tasksOf(old, 1), ...tasksOf(ending, 5, 1)]
  stubHosts(
    {
      local: {
        ...EMPTY,
        "/v1/goals": () => Response.json([old, ending].filter((goal) => !ended.includes(goal))),
        ...pagedTasks(tasks, 3, ended),
      },
    },
    [LOCAL],
  )
  const { queryClient } = renderScreen(<GoalsListPage />, {
    route: "/goals?status=planning,active",
    seed: () => {},
  })
  await screen.findByRole("heading", { name: "Tasks (3 loaded)" })

  ended.push(ending)
  const data: GoalDto = { ...ending, status: "completed" }
  act(() => dispatchDomainEvent(queryClient, "local", { event: "goal_updated", data }))

  expect(await screen.findByRole("heading", { name: "Tasks (1)" })).toBeTruthy()
  expect(screen.getByText("Task 00000")).toBeTruthy()
  expect(screen.queryByRole("button", { name: "Load more tasks" })).toBeNull()
})

it("reads the Active board again when the reader completes a goal, before its event comes", async () => {
  const old = aGoal({ id: "g-old", title: "Old goal", status: "active" })
  const ending = aGoal({ id: "g-ending", title: "Ending goal", status: "active" })
  const ended: GoalDto[] = []
  stubHosts(
    {
      local: {
        ...EMPTY,
        "/v1/goals": () => Response.json([old, ending].filter((goal) => !ended.includes(goal))),
        [`/v1/goals/${ending.id}/complete`]: () => {
          ended.push(ending)
          return Response.json({ ...ending, status: "completed" })
        },
        ...pagedTasks([...tasksOf(old, 1), ...tasksOf(ending, 5, 1)], 3, ended),
      },
    },
    [LOCAL],
  )
  renderScreen(
    <>
      <GoalsListPage />
      <GoalActions host="local" goal={ending} />
    </>,
    { route: "/goals?status=planning,active", seed: () => {} },
  )
  await screen.findByRole("heading", { name: "Tasks (3 loaded)" })

  fireEvent.click(await headerMenuItem("More goal actions", "Complete goal"))
  const dialog = within(await screen.findByRole("dialog"))
  fireEvent.click(dialog.getByRole("button", { name: "Complete goal" }))

  expect(await screen.findByRole("heading", { name: "Tasks (1)" })).toBeTruthy()
  expect(screen.getByText("Task 00000")).toBeTruthy()
  expect(screen.queryByRole("button", { name: "Load more tasks" })).toBeNull()
})

it("drops a press that waits for a read when the reader opens another view", async () => {
  const live = aGoal({ id: "g-live", title: "Live goal", status: "active" })
  const done = aGoal({ id: "g-done", title: "Done goal", status: "completed" })
  const answers = pagedTasks([...tasksOf(live, 5), ...tasksOf(done, 5, 5)], 3, [done])
  const list = answers["/v1/tasks"] as (url: URL) => Response
  let hold = false
  const seen = stubHosts(
    {
      local: {
        ...EMPTY,
        "/v1/goals": [live, done],
        ...answers,
        "/v1/tasks": (url: URL) =>
          hold ? (new Promise<Response>(() => {}) as unknown as Response) : list(url),
      },
    },
    [LOCAL],
  )
  const { queryClient } = renderScreen(<GoalsListPage />, {
    route: "/goals?status=planning,active",
    // The app keeps the list of a view that the reader left.
    seed: (client) =>
      client.setDefaultOptions({
        queries: { retry: false, gcTime: 60_000, staleTime: Number.POSITIVE_INFINITY },
      }),
  })
  await screen.findByRole("button", { name: "Load more tasks" })
  fireEvent.click(screen.getByRole("tab", { name: "All" }))
  await waitFor(() => expect(pagesRead(seen)).toEqual([null, null]))
  await screen.findByRole("button", { name: "Load more tasks" })

  hold = true
  const queryKey = qk.tasks.list("local", {})
  act(() => void queryClient.invalidateQueries({ queryKey, exact: true }))
  await waitFor(() => expect(pagesRead(seen)).toHaveLength(3))
  fireEvent.click(screen.getByRole("button", { name: "Load more tasks" }))
  await screen.findByRole("button", { name: "Loading more tasks…" })

  hold = false
  fireEvent.click(screen.getByRole("tab", { name: "Active" }))
  expect(await screen.findByRole("button", { name: "Load more tasks" })).toBeTruthy()
  expect(pagesRead(seen)).toEqual([null, null, null])
  queryClient.clear()
})

it("loads the page of a press that came during a read of the list, once that read ends", async () => {
  const goal = aGoal()
  const answers = pagedTasks(tasksOf(goal, 5), 3)
  const list = answers["/v1/tasks"] as (url: URL) => Response
  let held: (() => void) | undefined
  let hold = false
  const seen = stubHosts(
    {
      local: {
        ...EMPTY,
        ...answers,
        "/v1/tasks": (url: URL) => {
          if (!hold) return list(url)
          hold = false
          return new Promise<Response>((resolve) => {
            held = () => resolve(list(url))
          }) as unknown as Response
        },
      },
    },
    [LOCAL],
  )
  const board = <GoalBoard hosts={["local"]} goals={[{ ...goal, host: "local" }]} />
  const { queryClient } = renderScreen(board, { route: "/goals" })
  await screen.findByRole("heading", { name: "Tasks (3 loaded)" })

  hold = true
  act(() => void queryClient.invalidateQueries({ queryKey: qk.tasks.lists("local") }))
  await waitFor(() => expect(held).toBeDefined())
  fireEvent.click(screen.getByRole("button", { name: "Load more tasks" }))
  expect(await screen.findByRole("button", { name: "Loading more tasks…" })).toBeTruthy()
  expect(pagesRead(seen)).toEqual([null, null])

  await act(async () => held?.())
  expect(await screen.findByRole("heading", { name: "Tasks (5)" })).toBeTruthy()
  expect(pagesRead(seen)).toEqual([null, null, "task-00002"])
})

it("gives no finished count and calls no goal empty while pages are left", async () => {
  const old = aGoal({ id: "g-old", title: "Old goal" })
  const recent = aGoal({ id: "g-new", title: "New goal" })
  const folded = aGoal({ id: "g-done", title: "Done goal", status: "completed" })
  const tasks = [
    ...tasksOf(old, 1),
    ...tasksOf(recent, 2, 1),
    ...tasksOf(folded, 198, 3).map((task) => ({ ...task, status: "finished" as const })),
  ]
  stubHosts({ local: { ...EMPTY, "/v1/goals": [old, recent, folded], ...pagedTasks(tasks) } }, [
    LOCAL,
  ])
  renderScreen(<GoalsListPage />, { route: "/goals?status=planning,active,completed" })
  const group = (goal: GoalDto) => screen.getByRole("group", { name: `${goal.title}: Tasks` })

  await screen.findByRole("heading", { name: "Tasks (200 loaded)" })
  expect(within(group(old)).getByText("Tasks are not loaded")).toBeTruthy()
  expect(within(group(recent)).queryByText("0/2")).toBeNull()
  expect(within(group(folded)).getByText("198 tasks loaded")).toBeTruthy()
  expect(screen.queryByText(/finished/)).toBeNull()

  await userEvent
    .setup({ delay: null })
    .click(screen.getByRole("button", { name: "Load more tasks" }))
  await screen.findByRole("heading", { name: "Tasks (201)" })
  expect(within(group(old)).getByText("0/1")).toBeTruthy()
  expect(within(group(recent)).getByText("0/2")).toBeTruthy()
  expect(within(group(folded)).getByText("198 tasks finished")).toBeTruthy()
})

it("counts every task of a goal on its panel tab, and loads more on its list", async () => {
  const goal = aGoal()
  const seen = stubHosts(
    { local: { ...EMPTY, [`/v1/goals/${goal.id}`]: goal, ...pagedTasks(tasksOf(goal, 5), 3) } },
    [LOCAL],
  )
  renderScreen(<GoalPanel host="local" goalId={goal.id} onClose={() => {}} />, { route: "/goals" })

  await waitFor(() => expect(screen.getByRole("tab", { name: /Tasks/ }).textContent).toBe("Tasks5"))
  expect(screen.queryByText("Task 00000")).toBeNull()
  fireEvent.click(await screen.findByRole("button", { name: "Load more tasks" }))
  expect(await screen.findByText("Task 00000")).toBeTruthy()
  expect(pagesRead(seen)).toEqual([null, "task-00002"])
})

it.each([
  ["card", TaskCard],
  ["row", TaskRow],
] as const)(
  "reads the whole task of a %s once it is looked at, for its agents",
  async (_, Surface) => {
    const task = aTask({ status: "in_progress", step: "build" })
    const steps = [{ id: "build", title: "Build" }]
    const seen = stubHosts({ local: pagedTasks([task]) }, [LOCAL])
    renderScreen(<Surface host="local" task={aTaskRow(task)} steps={steps} />)
    const link = screen.getByRole("link")
    const described = () =>
      document.getElementById(link.getAttribute("aria-describedby") ?? "")?.textContent ?? ""
    expect(wholeReads(seen)).toEqual([])
    expect(described()).toContain("Current step Build")
    expect(described()).not.toContain("none staffed")

    act(() => link.focus())
    await waitFor(() =>
      expect(described()).toContain("Current model claude-agent-acp:claude-sonnet-5"),
    )
    expect(wholeReads(seen)).toEqual([`/v1/tasks/${task.id}`])

    await userEvent.setup({ delay: null }).hover(screen.getByLabelText("Build"))
    expect(await screen.findByText("claude-agent-acp:claude-sonnet-5")).toBeTruthy()
    expect(wholeReads(seen)).toHaveLength(1)
  },
)

it("shows a skeleton for a step's agent until the whole task answers, and says when it does not", async () => {
  const task = aTask({ step: "build" })
  let answer: (response: Response) => void = () => {}
  stubHosts(
    {
      local: {
        [`/v1/tasks/${task.id}`]: () =>
          new Promise<Response>((resolve) => {
            answer = resolve
          }) as unknown as Response,
      },
    },
    [LOCAL],
  )
  renderScreen(
    <TaskCard host="local" task={aTaskRow(task)} steps={[{ id: "build", title: "Build" }]} />,
  )
  await userEvent.setup({ delay: null }).hover(screen.getByLabelText("Build"))
  expect((await screen.findByLabelText("Loading agent")).getAttribute("data-slot")).toBe("skeleton")
  await act(async () => answer(errorResponse(404, "task_not_found", "gone")))
  expect(await screen.findByText("agent not loaded")).toBeTruthy()
})

it("opens the edit form over the whole task, which the row does not hold", async () => {
  const task = aTask({ status: "ready", description: "The whole description", depends_on: [] })
  const seen = stubHosts({ local: { ...EMPTY, ...pagedTasks([task]) } }, [LOCAL])
  const { rerender } = renderScreen(
    <EditTaskDialog host="local" taskId={task.id} open onOpenChange={() => {}} />,
  )
  expect(screen.getByLabelText("Loading task").getAttribute("data-slot")).toBe("skeleton")
  expect(await screen.findByDisplayValue(task.title)).toBeTruthy()
  expect(screen.getByText("The whole description")).toBeTruthy()
  expect(wholeReads(seen)).toEqual([`/v1/tasks/${task.id}`])

  rerender(<EditTaskDialog key="gone" host="local" taskId="gone" open onOpenChange={() => {}} />)
  expect(screen.getByLabelText("Loading task")).toBeTruthy()
})

it("says that the task of the edit form could not be read, with a retry", async () => {
  stubHosts(
    { local: { ...EMPTY, "/v1/tasks/t1": () => errorResponse(404, "task_not_found", "no task") } },
    [LOCAL],
  )
  renderScreen(<EditTaskDialog host="local" taskId="t1" open onOpenChange={() => {}} />)
  expect(await screen.findByText("Could not load task")).toBeTruthy()
  expect(screen.getByRole("button", { name: "Retry" })).toBeTruthy()
  expect(screen.getByRole("button", { name: "Save changes" }).hasAttribute("disabled")).toBe(true)
})

it("offers the tasks of every page as dependencies of a new task", async () => {
  const goal = aGoal({ steps: [] })
  const seen = stubHosts({ local: { ...EMPTY, ...pagedTasks(tasksOf(goal, 401)) } }, [LOCAL])
  renderScreen(<CreateTaskDialog host="local" goal={goal} open onOpenChange={vi.fn()} />)
  expect(await screen.findByLabelText("Loading dependencies")).toBeTruthy()
  await waitFor(() => expect(screen.queryByLabelText("Loading dependencies")).toBeNull())
  expect(pagesRead(seen)).toEqual([null, "task-00201", "task-00001"])
})

it("reads one page for the palette, and every page once a search is typed, past a host that fails", async () => {
  const goal = aGoal()
  const tasks = tasksOf(goal, 401)
  const oldest = { ...(tasks[0] as TaskDto), title: "Wire the oldest one", branch: "oldest" }
  const down = () => errorResponse(400, "bad", "down")
  const seen = stubHosts(
    {
      local: { ...EMPTY, ...pagedTasks([oldest, ...tasks.slice(1)]) },
      box: { ...EMPTY, "/v1/tasks": down },
    },
    [LOCAL, BOX],
  )
  const local = new URL(LOCAL.endpoint ?? "").origin
  rememberHosts([LOCAL, BOX])
  const nothing = vi.fn()
  renderScreen(
    <CommandPalette
      open
      onOpenChange={nothing}
      onOpenSettings={nothing}
      onOpenLogs={nothing}
      onOpenShortcuts={nothing}
      onToggleSidebar={nothing}
    />,
    { route: "/goals", seed: (client) => client.setQueryData(qk.hosts.list(), [LOCAL, BOX]) },
  )
  await waitFor(() => expect(pagesRead(seen)).toEqual([null, null]))
  await userEvent.setup({ delay: null }).click(screen.getByRole("combobox"))
  fireEvent.change(screen.getByRole("combobox"), { target: { value: "wire the oldest" } })
  expect(await screen.findByRole("option", { name: /Wire the oldest one/ })).toBeTruthy()
  expect(pagesRead(seen, local)).toEqual([null, "task-00201", "task-00001"])
})

it("names a session of a task that no loaded page has by the title of its own row", async () => {
  const goal = aGoal({ title: "The goal" })
  const tasks = tasksOf(goal, 201)
  const session = aSession({ goal_id: goal.id, task_id: "task-00000", step: "develop" })
  const seen = stubHosts(
    {
      local: {
        ...EMPTY,
        "/v1/goals": [goal],
        "/v1/sessions": aSessionPage([{ ...session, title: "Task 00000" }]),
        ...pagedTasks(tasks),
      },
    },
    [LOCAL],
  )
  const { queryClient } = renderScreen(<SessionsPage />, { route: "/sessions" })
  expect(await screen.findByRole("row", { name: "Task 00000" })).toBeTruthy()
  expect(wholeReads(seen)).toEqual([])

  // The event of a started session has no title: its task is read on its own.
  const started = aSession({ id: "started", goal_id: goal.id, task_id: "task-00000" })
  act(() => dispatchDomainEvent(queryClient, "local", { event: "session_created", data: started }))
  await waitFor(() => expect(screen.getAllByRole("row", { name: "Task 00000" })).toHaveLength(2))
  expect(wholeReads(seen)).toEqual(["/v1/tasks/task-00000"])
  expect(pagesRead(seen)).toEqual([null])
})

it("keeps the title of a session row through an event, which has none", async () => {
  const session = aSession({ goal_id: null, task_id: "task-00000" })
  const goal = aGoal()
  stubHosts(
    {
      local: {
        ...EMPTY,
        "/v1/sessions": aSessionPage([{ ...session, title: "Kept title" }]),
        ...pagedTasks(tasksOf(goal, 201)),
      },
    },
    [LOCAL],
  )
  const { queryClient } = renderScreen(<SessionsPage />, { route: "/sessions" })
  await screen.findByRole("row", { name: "Kept title" })
  act(() =>
    dispatchDomainEvent(queryClient, "local", {
      event: "session_updated",
      data: { ...session, status: "failed" },
    }),
  )
  expect(await screen.findByText("Failed")).toBeTruthy()
  expect(screen.getByRole("row", { name: "Kept title" })).toBeTruthy()
})

it("names the task of a sessions filter from the single task route", async () => {
  const goal = aGoal()
  const seen = stubHosts({ local: { ...EMPTY, ...pagedTasks(tasksOf(goal, 201)) } }, [LOCAL])
  renderScreen(<SessionsPage />, { route: "/sessions?task=task-00000" })
  expect(await screen.findByTitle("Task 00000")).toBeTruthy()
  expect(wholeReads(seen)).toEqual(["/v1/tasks/task-00000"])
})

it("shows a confirmed cancel on its row at once, and puts the row back on a refusal", async () => {
  const goal = aGoal()
  const task = aTask({ goal_id: goal.id, status: "ready" })
  let refuse: () => void = () => {}
  stubHosts(
    {
      local: {
        ...EMPTY,
        ...pagedTasks([task]),
        [`/v1/tasks/${task.id}/cancel`]: () =>
          new Promise<Response>((resolve) => {
            refuse = () => resolve(errorResponse(409, "illegal_transition", "it moved"))
          }) as unknown as Response,
      },
    },
    [LOCAL],
  )
  renderScreen(<GoalTasks host="local" goalId={goal.id} steps={[]} />)
  const user = userEvent.setup({ delay: null })
  await user.click(await screen.findByRole("button", { name: "More task actions" }))
  await user.click(await screen.findByRole("menuitem", { name: "Cancel task" }))
  await user.click(
    within(await screen.findByRole("dialog")).getByRole("button", { name: "Cancel task" }),
  )
  // The dialog hides the list from a role query while it is open.
  const row = () => document.querySelector("li")?.textContent
  await waitFor(() => expect(row()).toContain("Cancelled"))
  await act(async () => refuse())
  await waitFor(() => expect(row()).not.toContain("Cancelled"))
})

it("reads a host with an older Ariadne, which answers every whole task at once", async () => {
  const goal = aGoal({ title: "The goal" })
  stubHosts({ local: { ...EMPTY, "/v1/goals": [goal], "/v1/tasks": tasksOf(goal, 2) } }, [LOCAL])
  renderScreen(<GoalsListPage />, { route: "/goals" })
  expect(await screen.findByRole("heading", { name: "Tasks (2)" })).toBeTruthy()
  expect(screen.getByText("Task 00001")).toBeTruthy()
})
