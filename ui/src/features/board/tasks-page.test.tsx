// @vitest-environment jsdom

/**
 * The board's status filter and title search, end to end: what the URL says,
 * what the menu shows, which rows stay, and what a second visit to the board
 * opens on.
 *
 * Rendered rather than unit-tested because the part worth pinning is not the
 * parsing (`filters.test.ts` has that) — it is that a click on a checkbox item
 * lands back in the URL and narrows the rows, and that leaving the board and
 * coming back to a bare `/tasks` puts the filter back. Only the mounted board
 * shows any of it.
 */

import { cleanup, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, beforeEach, expect, it } from "vitest"

import { qk, type TaskDto } from "@/api"
import { NewDialogProvider } from "@/features/new/new-dialog-provider"
import { useSettingsStore } from "@/stores/settings"
import { aRepository, aSessionPage, aTask } from "@/test/fixtures"
import { errorResponse, renderScreen } from "@/test/harness"
import { forgetHosts, LOCAL, stubHosts } from "@/test/hosts"
import { pagedTasks } from "@/test/paged-tasks"
import { TasksPage } from "./tasks-page"

/** One task of each status, which its title names. */
const TASKS = (["pending", "ready", "in_progress", "finished", "cancelled", "failed"] as const).map(
  (status) => aTask({ id: `t-${status}`, title: `A ${status} task`, status }),
)

/** What the settings daemon answers; `answers` replaces some of it. */
function stubDaemon(tasks: TaskDto[] = TASKS, answers: Record<string, unknown> = {}) {
  return stubHosts(
    {
      local: {
        "/v1/sessions": aSessionPage([]),
        "/v1/attention": { items: [], complete: true },
        "/v1/remote-tasks/protocol": { protocol: "remote-tasks-v1", daemon_id: "local-daemon" },
        "/v1/repositories": [],
        "/v1/workflows": [],
        ...pagedTasks(tasks),
        ...answers,
      },
    },
    [LOCAL],
  )
}

function renderBoard(entry: string) {
  return renderScreen(
    <NewDialogProvider>
      <TasksPage />
    </NewDialogProvider>,
    { route: entry },
  ).location
}

/** The statuses of the rows the board shows, in the order of `TASKS`. */
function shown(): string[] {
  const titles = [...document.querySelectorAll("[data-row-title]")].map((row) => row.textContent)
  return TASKS.filter((task) => titles.includes(task.title)).map((task) => task.status)
}
const everything = TASKS.map((task) => task.status)

/** The icon button opens the menu for a selection no segment names. */
function statusMenu() {
  return screen.getByRole("button", { name: "Filter by status" })
}
const isSelected = (tab: string) =>
  screen.getByRole("tab", { name: tab }).getAttribute("aria-selected") === "true"

beforeEach(() => {
  stubDaemon()
  localStorage.clear()
  useSettingsStore.setState({ taskStatusFilter: "" })
})
afterEach(() => forgetHosts())

it("leaves every status tab unselected for a custom selection", async () => {
  renderBoard("/tasks?status=finished,in_progress")

  await waitFor(() => expect(shown()).toEqual(["in_progress", "finished"]))
  expect(["Active", "All", "Finished"].map(isSelected)).toEqual([false, false, false])
  expect(statusMenu().getAttribute("aria-pressed")).toBe("true")
})

it("sets each named segment in the URL and remembered filter", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = renderBoard("/tasks")
  await waitFor(() => expect(shown()).toEqual(everything))

  await user.click(screen.getByRole("tab", { name: "Finished" }))
  await waitFor(() => expect(shown()).toEqual(["finished", "cancelled", "failed"]))
  expect(new URLSearchParams(seen.url.split("?")[1]).get("status")?.split(",").sort()).toEqual([
    "cancelled",
    "failed",
    "finished",
  ])

  await user.click(screen.getByRole("tab", { name: "All" }))
  await waitFor(() => expect(seen.url).toBe("/tasks"))
  expect(statusMenu().getAttribute("aria-pressed")).toBe("false")

  await user.click(screen.getByRole("tab", { name: "Active" }))
  await waitFor(() => expect(seen.url).toBe("/tasks?status=pending%2Cready%2Cin_progress"))
  await waitFor(() => expect(shown()).toEqual(["pending", "ready", "in_progress"]))
  expect(JSON.parse(localStorage.getItem("ariadne.settings") ?? "{}")).toMatchObject({
    state: { taskStatusFilter: "pending,ready,in_progress" },
  })
})

it("ignores a status the daemon does not define", async () => {
  renderBoard("/tasks?status=nonsense")

  await waitFor(() => expect(shown()).toEqual(everything))
  expect(isSelected("All")).toBe(true)
})

it("puts a checked status in the URL and narrows the rows", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = renderBoard("/tasks")
  await waitFor(() => expect(shown()).toEqual(everything))

  await user.click(statusMenu())
  await user.click(await screen.findByRole("menuitemcheckbox", { name: "In progress" }))
  await waitFor(() => expect(seen.url).toBe("/tasks?status=in_progress"))
  expect(shown()).toEqual(["in_progress"])

  // The menu stays open, so a second status is one click away.
  await user.click(await screen.findByRole("menuitemcheckbox", { name: "Finished" }))
  await waitFor(() => expect(seen.url).toBe("/tasks?status=in_progress%2Cfinished"))
  expect(shown()).toEqual(["in_progress", "finished"])
})

it("clears back to all statuses, dropping the param", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = renderBoard("/tasks?status=in_progress,finished")
  await waitFor(() => expect(shown()).toHaveLength(2))

  await user.click(statusMenu())
  await user.click(await screen.findByRole("menuitemcheckbox", { name: "All statuses" }))

  await waitFor(() => expect(seen.url).toBe("/tasks"))
  expect(isSelected("All")).toBe(true)
  expect(shown()).toEqual(everything)
})

it("opens and toggles from the keyboard", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = renderBoard("/tasks")
  await waitFor(() => expect(shown()).toEqual(everything))

  statusMenu().focus()
  await user.keyboard("{Enter}")
  // Opening highlights the first item; the statuses are one arrow below it.
  const all = await screen.findByRole("menuitemcheckbox", { name: "All statuses" })
  await waitFor(() => expect(document.activeElement).toBe(all))
  await user.keyboard("{ArrowDown}")
  await waitFor(() =>
    expect(document.activeElement).toBe(screen.getByRole("menuitemcheckbox", { name: "Pending" })),
  )
  await user.keyboard("{Enter}")

  await waitFor(() => expect(seen.url).toBe("/tasks?status=pending"))
})

it("says that no task has the picked status, and not that there is no task", async () => {
  stubDaemon([aTask({ title: "Landed", status: "finished" })])
  renderBoard("/tasks?status=in_progress")

  expect(await screen.findByText("No tasks")).toBeTruthy()
  expect(screen.queryByText("No tasks yet")).toBeNull()
})

/** Leaving the board for another screen, and coming back to the sidebar's `/tasks`. */
function leaveAndComeBack() {
  cleanup()
  return renderBoard("/tasks")
}

it("comes back to the filter the board was left with", async () => {
  const user = userEvent.setup({ delay: null })
  renderBoard("/tasks")
  await waitFor(() => expect(shown()).toEqual(everything))
  await user.click(statusMenu())
  await user.click(await screen.findByRole("menuitemcheckbox", { name: "In progress" }))
  await waitFor(() => expect(shown()).toEqual(["in_progress"]))

  const seen = leaveAndComeBack()

  await waitFor(() => expect(seen.url).toBe("/tasks?status=in_progress"))
  // The board is narrowed again, not just the URL.
  await waitFor(() => expect(shown()).toEqual(["in_progress"]))
  expect(statusMenu().getAttribute("aria-pressed")).toBe("true")
})

it("leaves a cleared filter cleared", async () => {
  const user = userEvent.setup({ delay: null })
  renderBoard("/tasks?status=in_progress")
  await waitFor(() => expect(shown()).toEqual(["in_progress"]))
  await user.click(statusMenu())
  await user.click(await screen.findByRole("menuitemcheckbox", { name: "All statuses" }))
  await waitFor(() => expect(shown()).toEqual(everything))

  const seen = leaveAndComeBack()

  await waitFor(() => expect(shown()).toEqual(everything))
  expect(seen.url).toBe("/tasks")
  expect(isSelected("All")).toBe(true)
})

it("shows what an explicit ?status= asks for, not what is remembered", async () => {
  useSettingsStore.setState({ taskStatusFilter: "in_progress" })
  const seen = renderBoard("/tasks?status=pending")

  await waitFor(() => expect(shown()).toEqual(["pending"]))
  expect(seen.url).toBe("/tasks?status=pending")

  // ...and that is the filter the next visit opens on: the board remembers
  // what it is showing, however it was asked to show it.
  const back = leaveAndComeBack()
  await waitFor(() => expect(back.url).toBe("/tasks?status=pending"))
})

it("restores the filter under a panel the entry opened", async () => {
  useSettingsStore.setState({ taskStatusFilter: "finished" })
  const seen = renderBoard("/tasks?task=t-failed")

  await waitFor(() => expect(shown()).toEqual(["finished"]))
  expect(seen.url).toBe("/tasks?task=t-failed&status=finished")
})

/** How many task lists the board read, by whether each asked for the live trees alone. */
const taskReads = (seen: ReturnType<typeof stubHosts>, live: boolean) =>
  seen.filter(
    ({ url }) => url.pathname === "/v1/tasks" && (url.searchParams.get("live") === "true") === live,
  ).length

it("asks for the live trees alone under Active, and for no list of another kind", async () => {
  const seen = stubDaemon()
  renderBoard("/tasks?status=pending,ready,in_progress")

  await waitFor(() => expect(shown()).toEqual(["pending", "ready", "in_progress"]))
  expect([taskReads(seen, true), taskReads(seen, false)]).toEqual([1, 0])
})

const broken = () => errorResponse(503, "unavailable", "daemon is busy")

it("keeps the cached tasks under a retryable warning when a refresh fails, and clears it on success", async () => {
  const user = userEvent.setup({ delay: null })
  const { queryClient } = renderScreen(<TasksPage />, { route: "/tasks" })
  await waitFor(() => expect(shown()).toEqual(everything))

  stubDaemon(TASKS, { "/v1/tasks": broken })
  await queryClient.invalidateQueries({ queryKey: qk.tasks.lists("local") })

  const warning = await screen.findByText(/which may be outdated/)
  expect(warning.closest("[role=alert]")?.textContent).toContain("Could not refresh tasks")
  expect(shown()).toEqual(everything)

  stubDaemon()
  await user.click(screen.getByRole("button", { name: "Retry" }))
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull())
  expect(shown()).toEqual(everything)
})

it("keeps the outdated notice when the cached tasks were an empty list", async () => {
  stubDaemon([])
  const { queryClient } = renderScreen(<TasksPage />, { route: "/tasks" })
  await screen.findByText("No tasks yet")

  stubDaemon([], { "/v1/tasks": broken })
  await queryClient.invalidateQueries({ queryKey: qk.tasks.lists("local") })

  expect(await screen.findByText(/which may be outdated/)).toBeTruthy()
})

it("shows a load failure, not a refresh warning, when nothing was ever cached", async () => {
  stubDaemon([], { "/v1/tasks": broken })
  renderBoard("/tasks")

  const alert = await screen.findByRole("alert")
  // The load error of the app, with no host named while `local` is the only one.
  expect(alert.querySelector('[data-slot="alert-title"]')?.textContent).toBe("Could not load tasks")
  expect(alert.className).toContain("destructive")
  expect(alert.textContent).toContain("daemon is busy")
  expect(alert.textContent).not.toContain("outdated")
  expect(screen.queryByText("No tasks yet")).toBeNull()
})

const rows = () =>
  [...document.querySelectorAll("[data-row-title]")].map((row) => row.textContent).sort()

it("narrows the board by title, and names only the search when nothing matches", async () => {
  stubDaemon([
    aTask({ id: "t1", title: "Fix login" }),
    aTask({ id: "t2", title: "Fix billing" }),
    aTask({ id: "t3", title: "Write docs" }),
  ])
  const user = userEvent.setup({ delay: null })
  renderBoard("/tasks")

  await screen.findByText("Write docs")
  await user.type(screen.getByLabelText("Search tasks by title"), "fix")
  expect(rows()).toEqual(["Fix billing", "Fix login"])

  await user.type(screen.getByLabelText("Search tasks by title"), "zzz")
  await screen.findByText("No task matches this search. Clear it to see more.")
})

it("matches the title alone, not a repository path", async () => {
  const web = aRepository({ id: "repo-web", path: "/dev/webshop" })
  stubDaemon([aTask({ id: "t1", title: "Fix login", repo_id: web.id })], {
    "/v1/repositories": [web],
  })
  renderBoard("/tasks?q=webshop")

  await screen.findByText("No task matches this search. Clear it to see more.")
  expect(rows()).toEqual([])
})

it("narrows by the title search within the selected statuses", async () => {
  stubDaemon([
    aTask({ id: "t1", title: "Fix login", status: "in_progress" }),
    aTask({ id: "t2", title: "Fix billing", status: "finished" }),
    aTask({ id: "t3", title: "Write docs", status: "in_progress" }),
  ])
  const user = userEvent.setup({ delay: null })
  renderBoard("/tasks?status=in_progress&q=fix")
  await waitFor(() => expect(rows()).toEqual(["Fix login"]))

  await user.click(screen.getByRole("tab", { name: "All" }))
  await waitFor(() => expect(rows()).toEqual(["Fix billing", "Fix login"]))
})

it("has no Board/List toggle and no repository filter", async () => {
  renderBoard("/tasks")

  await screen.findByRole("region", { name: "Tasks board" })
  for (const name of ["List", "Board", "Filter by repository"])
    expect(screen.queryByRole("button", { name })).toBeNull()
})

it("opens the New dialog from the one New button, which shows the N chord", async () => {
  const user = userEvent.setup({ delay: null })
  renderBoard("/tasks")

  const button = await screen.findByRole("button", { name: "New" })
  expect(button.getAttribute("aria-keyshortcuts")).toBe("n")
  expect(button.textContent).toBe("NewN")
  await user.click(button)
  expect(await screen.findByRole("dialog", { name: "New task" })).toBeTruthy()
  expect(screen.queryByRole("menu")).toBeNull()
})

it("shows the empty board, with the way to make the first task", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = stubDaemon([])
  renderBoard("/tasks?status=pending,ready,in_progress")

  expect(await screen.findByText("No tasks yet")).toBeTruthy()
  expect(screen.queryByRole("heading", { name: /^Tasks/ })).toBeNull()
  expect(screen.queryByRole("region", { name: "Tasks board" })).toBeNull()
  // No live task is not no task: the board asked for every status too.
  expect(taskReads(seen, false)).toBeGreaterThan(0)

  const create = screen.getAllByRole("button", { name: /^New/ }).at(-1) as HTMLElement
  await user.click(create)
  expect(await screen.findByRole("dialog", { name: "New task" })).toBeTruthy()
})

it("keeps the board where every task has ended, and Active shows none", async () => {
  stubDaemon([aTask({ title: "Landed", status: "finished" })])
  renderBoard("/tasks?status=pending,ready,in_progress")

  expect(await screen.findByText("No active tasks")).toBeTruthy()
  expect(screen.queryByText("No tasks yet")).toBeNull()
  await userEvent.setup({ delay: null }).click(screen.getByRole("tab", { name: "All" }))
  expect(await screen.findByText("Landed")).toBeTruthy()
})
