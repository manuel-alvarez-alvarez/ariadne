// @vitest-environment jsdom

/**
 * The board's status filter, end to end: what the URL says, what the menu
 * shows, what the daemon is asked for, and what a second visit to the board
 * opens on.
 *
 * Rendered rather than unit-tested because the part worth pinning is not the
 * parsing (`filters.test.ts` has that) — it is that the selection reaches
 * `GET /v1/goals` as one `?status=` and nothing is narrowed on the client,
 * that a click on a checkbox item lands back in the URL, and that leaving the
 * board and coming back to a bare `/goals` puts the filter back. Only the
 * mounted board shows any of it.
 */

import { cleanup, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { beforeEach, expect, it } from "vitest"

import { type GoalDto, qk } from "@/api"
import { useSettingsStore } from "@/stores/settings"
import { aGoal, aModel, aRepository, aTask, aTaskPage } from "@/test/fixtures"
import { daemonFetch, errorResponse, jsonResponse, renderScreen } from "@/test/harness"
import { GoalsListPage } from "./goals-list-page"

const GOAL: GoalDto = aGoal()

/** Every list the board and its attention strip read, each answering empty. */
function stubDaemon(goals: GoalDto[] = [GOAL]) {
  daemonFetch.mockImplementation((input: Request | string | URL) => {
    const url = new URL(
      typeof input === "string" ? input : input instanceof URL ? input : input.url,
    )
    const body = url.pathname === "/v1/goals" ? goals : []
    return Promise.resolve(jsonResponse(body))
  })
}

/** What `GET /v1/goals` was asked to filter by, oldest request first. */
function goalRequests(): (string | null)[] {
  return daemonFetch.mock.calls
    .map(([input]) => new URL(typeof input === "string" ? input : (input as Request).url))
    .filter((url) => url.pathname === "/v1/goals")
    .map((url) => url.searchParams.get("status"))
}

function renderBoard(entry: string) {
  return renderScreen(<GoalsListPage />, { route: entry }).location
}

/** The icon button opens the menu for a selection no segment names. */
function statusMenu() {
  return screen.getByRole("button", { name: "Filter by status" })
}

beforeEach(() => {
  stubDaemon()
  localStorage.clear()
  useSettingsStore.setState({ goalStatusFilter: "" })
})

it("leaves every status tab unselected for a custom selection", async () => {
  renderBoard("/goals?status=completed,active")

  await waitFor(() => expect(goalRequests()).toContain("active,completed"))
  expect(screen.getByRole("tab", { name: "Active" }).getAttribute("aria-selected")).toBe("false")
  expect(screen.getByRole("tab", { name: "All" }).getAttribute("aria-selected")).toBe("false")
  expect(screen.getByRole("tab", { name: "Finished" }).getAttribute("aria-selected")).toBe("false")
  expect(statusMenu().getAttribute("aria-pressed")).toBe("true")
})

it("sets each named segment in the URL and remembered filter", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = renderBoard("/goals")
  await waitFor(() => expect(goalRequests()).toContain(null))

  await user.click(screen.getByRole("tab", { name: "All" }))
  await waitFor(() => expect(seen.url).toBe("/goals"))
  expect(statusMenu().getAttribute("aria-pressed")).toBe("false")

  await user.click(screen.getByRole("tab", { name: "Finished" }))
  await waitFor(() => expect(seen.url).toBe("/goals?status=completed%2Ccancelled"))
  await waitFor(() => expect(goalRequests()).toContain("completed,cancelled"))

  await user.click(screen.getByRole("tab", { name: "Active" }))
  await waitFor(() => expect(seen.url).toBe("/goals?status=planning%2Cactive"))
  await waitFor(() =>
    expect(JSON.parse(localStorage.getItem("ariadne.settings") ?? "{}")).toMatchObject({
      state: { goalStatusFilter: "planning,active" },
    }),
  )
})

it("ignores a status the daemon does not define", async () => {
  renderBoard("/goals?status=nonsense")

  await waitFor(() => expect(goalRequests().length).toBeGreaterThan(0))
  expect(goalRequests()).not.toContain("nonsense")
  expect(goalRequests().every((status) => status === null)).toBe(true)
  expect(screen.getByRole("tab", { name: "All" }).getAttribute("aria-selected")).toBe("true")
})

it("puts a checked status in the URL and in the next request", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = renderBoard("/goals")
  await waitFor(() => expect(goalRequests().length).toBeGreaterThan(0))

  await user.click(statusMenu())
  await user.click(await screen.findByRole("menuitemcheckbox", { name: "Active" }))

  await waitFor(() => expect(seen.url).toBe("/goals?status=active"))
  await waitFor(() => expect(goalRequests()).toContain("active"))

  // The menu stays open, so a second status is one click away. The comma the
  // daemon reads is what `URLSearchParams` percent-encodes it to on the way out.
  await user.click(await screen.findByRole("menuitemcheckbox", { name: "Completed" }))
  await waitFor(() => expect(seen.url).toBe("/goals?status=active%2Ccompleted"))
})

it("clears back to all statuses, dropping the param", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = renderBoard("/goals?status=active,completed")
  await waitFor(() => expect(goalRequests().length).toBeGreaterThan(0))

  await user.click(statusMenu())
  await user.click(await screen.findByRole("menuitemcheckbox", { name: "All statuses" }))

  await waitFor(() => expect(seen.url).toBe("/goals"))
  expect(screen.getByRole("tab", { name: "All" }).getAttribute("aria-selected")).toBe("true")
})

it("opens and toggles from the keyboard", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = renderBoard("/goals")
  await waitFor(() => expect(goalRequests().length).toBeGreaterThan(0))

  statusMenu().focus()
  await user.keyboard("{Enter}")
  // Opening highlights the first item; the statuses are one arrow below it.
  const all = await screen.findByRole("menuitemcheckbox", { name: "All statuses" })
  await waitFor(() => expect(document.activeElement).toBe(all))
  await user.keyboard("{ArrowDown}")
  await waitFor(() =>
    expect(document.activeElement).toBe(screen.getByRole("menuitemcheckbox", { name: "Planning" })),
  )
  await user.keyboard("{Enter}")

  await waitFor(() => expect(seen.url).toBe("/goals?status=planning"))
})

it("says what the filter, not the board, came up empty on", async () => {
  stubDaemon([])
  renderBoard("/goals?status=active,completed")

  expect(await screen.findByText("No goals match this filter")).toBeDefined()
})

/** Leaving the board for another screen, and coming back to the sidebar's `/goals`. */
function leaveAndComeBack() {
  cleanup()
  daemonFetch.mockClear()
  return renderBoard("/goals")
}

it("comes back to the filter the board was left with", async () => {
  const user = userEvent.setup({ delay: null })
  renderBoard("/goals")
  await waitFor(() => expect(goalRequests().length).toBeGreaterThan(0))

  await user.click(statusMenu())
  await user.click(await screen.findByRole("menuitemcheckbox", { name: "Active" }))
  await waitFor(() => expect(goalRequests()).toContain("active"))

  const seen = leaveAndComeBack()

  await waitFor(() => expect(seen.url).toBe("/goals?status=active"))
  // The board is narrowed again, not just the URL. (The unfiltered request
  // alongside it is the attention strip's, which reads no filter.)
  await waitFor(() => expect(goalRequests()).toContain("active"))
  expect(statusMenu().getAttribute("aria-pressed")).toBe("true")
})

it("leaves a cleared filter cleared", async () => {
  const user = userEvent.setup({ delay: null })
  renderBoard("/goals?status=active")
  await waitFor(() => expect(goalRequests()).toContain("active"))

  await user.click(statusMenu())
  await user.click(await screen.findByRole("menuitemcheckbox", { name: "All statuses" }))
  await waitFor(() => expect(goalRequests()).toContain(null))

  const seen = leaveAndComeBack()

  await waitFor(() => expect(goalRequests().length).toBeGreaterThan(0))
  expect(seen.url).toBe("/goals")
  expect(goalRequests()).not.toContain("active")
  expect(screen.getByRole("tab", { name: "All" }).getAttribute("aria-selected")).toBe("true")
})

it("shows what an explicit ?status= asks for, not what is remembered", async () => {
  useSettingsStore.setState({ goalStatusFilter: "active" })
  const seen = renderBoard("/goals?status=planning")

  await waitFor(() => expect(goalRequests()).toContain("planning"))
  expect(seen.url).toBe("/goals?status=planning")
  expect(statusMenu().getAttribute("aria-pressed")).toBe("true")

  // ...and that is the filter the next visit opens on: the board remembers
  // what it is showing, however it was asked to show it.
  const back = leaveAndComeBack()
  await waitFor(() => expect(back.url).toBe("/goals?status=planning"))
})

it("restores the filter under a panel the entry opened", async () => {
  useSettingsStore.setState({ goalStatusFilter: "completed" })
  const seen = renderBoard("/goals?goal=01JGOAL0000000000000000001")

  await waitFor(() => expect(goalRequests()).toContain("completed"))
  expect(seen.url).toBe("/goals?goal=01JGOAL0000000000000000001&status=completed")
})

it("keeps the filter where a restart can find it", async () => {
  const user = userEvent.setup({ delay: null })
  renderBoard("/goals")
  await waitFor(() => expect(goalRequests().length).toBeGreaterThan(0))

  await user.click(statusMenu())
  await user.click(await screen.findByRole("menuitemcheckbox", { name: "Active" }))

  await waitFor(() =>
    expect(JSON.parse(localStorage.getItem("ariadne.settings") ?? "{}")).toMatchObject({
      state: { goalStatusFilter: "active" },
    }),
  )
})

it("keeps the cached goals under a retryable warning when a refresh fails, and clears it on success", async () => {
  const user = userEvent.setup({ delay: null })
  const { queryClient } = renderScreen(<GoalsListPage />, { route: "/goals" })
  await screen.findByText(GOAL.title)

  daemonFetch.mockImplementation((input: Request | string | URL) => {
    const url = new URL(
      typeof input === "string" ? input : input instanceof URL ? input : input.url,
    )
    return Promise.resolve(
      url.pathname === "/v1/goals"
        ? errorResponse(503, "unavailable", "daemon is busy")
        : jsonResponse([]),
    )
  })
  await queryClient.invalidateQueries({ queryKey: qk.goals.lists("local") })

  await screen.findByText("Could not load goals")
  expect(screen.getByText(/which may be outdated/)).toBeTruthy()
  expect(screen.getByText(GOAL.title)).toBeTruthy()

  stubDaemon()
  await user.click(screen.getByRole("button", { name: "Retry" }))
  await waitFor(() => expect(screen.queryByText("Could not load goals")).toBeNull())
  expect(screen.getByText(GOAL.title)).toBeTruthy()
})

it("keeps the outdated notice when the cached goals were an empty list", async () => {
  stubDaemon([])
  const { queryClient } = renderScreen(<GoalsListPage />, { route: "/goals" })
  await screen.findByText("No goals yet")

  daemonFetch.mockImplementation(() =>
    Promise.resolve(errorResponse(503, "unavailable", "daemon is busy")),
  )
  await queryClient.invalidateQueries({ queryKey: qk.goals.lists("local") })

  await screen.findByText(/which may be outdated/)
  expect(screen.getByText("Could not load goals")).toBeTruthy()
})

it("shows a load failure, not a refresh warning, when nothing was ever cached", async () => {
  daemonFetch.mockImplementation((input: Request | string | URL) =>
    Promise.resolve(
      new URL(typeof input === "string" ? input : input instanceof URL ? input : input.url)
        .pathname === "/v1/goals"
        ? errorResponse(503, "unavailable", "daemon is busy")
        : jsonResponse([]),
    ),
  )
  renderBoard("/goals")

  await screen.findByText("Could not load goals")
  expect(screen.getAllByRole("alert")).toHaveLength(1)
  expect(screen.getByText(/daemon is busy/)).toBeTruthy()
})

it("narrows the board by title, and names only the search when nothing matches", async () => {
  stubDaemon([
    aGoal({ id: "g1", title: "Fix login" }),
    aGoal({ id: "g2", title: "Fix billing" }),
    aGoal({ id: "g3", title: "Write docs" }),
  ])
  const user = userEvent.setup({ delay: null })
  renderBoard("/goals")

  await screen.findByRole("link", { name: "Write docs" })
  await user.type(screen.getByLabelText("Search goals by title"), "fix")
  expect(screen.getByRole("link", { name: "Fix login" })).toBeTruthy()
  expect(screen.getByRole("link", { name: "Fix billing" })).toBeTruthy()
  expect(screen.queryByRole("link", { name: "Write docs" })).toBeNull()

  await user.type(screen.getByLabelText("Search goals by title"), "zzz")
  await screen.findByText("No goal matches this search. Clear it to see more.")
})

it("matches the title alone, not a repository path", async () => {
  const web = aRepository({ id: "repo-web", path: "/dev/webshop" })
  stubDaemon([
    aGoal({ id: "g1", title: "Fix login", repos: [web] }),
    aGoal({ id: "g2", title: "Write docs", repos: [web] }),
  ])
  const user = userEvent.setup({ delay: null })
  renderBoard("/goals")

  await screen.findByRole("link", { name: "Fix login" })
  await user.type(screen.getByLabelText("Search goals by title"), "webshop")
  await screen.findByText("No goal matches this search. Clear it to see more.")
  expect(screen.queryByRole("link", { name: "Fix login" })).toBeNull()
})

it("narrows by the title search within the selected statuses", async () => {
  const goals = [
    aGoal({ id: "g1", title: "Fix login", status: "active" }),
    aGoal({ id: "g2", title: "Fix billing", status: "completed" }),
    aGoal({ id: "g3", title: "Write docs", status: "active" }),
  ]
  daemonFetch.mockImplementation((input: Request | string | URL) => {
    const url = new URL(
      typeof input === "string" ? input : input instanceof URL ? input : input.url,
    )
    const statuses = url.searchParams.get("status")?.split(",")
    const body =
      url.pathname === "/v1/goals"
        ? goals.filter((goal) => !statuses || statuses.includes(goal.status))
        : []
    return Promise.resolve(jsonResponse(body))
  })
  const user = userEvent.setup({ delay: null })
  renderBoard("/goals?status=active")

  await screen.findByRole("link", { name: "Write docs" })
  await user.type(screen.getByLabelText("Search goals by title"), "fix")
  expect(screen.getByRole("link", { name: "Fix login" })).toBeTruthy()
  expect(screen.queryByRole("link", { name: "Write docs" })).toBeNull()
  expect(screen.queryByRole("link", { name: "Fix billing" })).toBeNull()

  await user.click(screen.getByRole("tab", { name: "All" }))
  await screen.findByRole("link", { name: "Fix billing" })
  expect(screen.getByRole("link", { name: "Fix login" })).toBeTruthy()
  expect(screen.queryByRole("link", { name: "Write docs" })).toBeNull()
})

it("has no Board/List toggle and no repository filter", async () => {
  stubDaemon([aGoal({ id: "g1", repos: [aRepository({ id: "repo-web", path: "/dev/web" })] })])
  renderBoard("/goals")

  await screen.findByRole("region", { name: "Goals board" })
  expect(screen.queryByRole("button", { name: "List" })).toBeNull()
  expect(screen.queryByRole("button", { name: "Board" })).toBeNull()
  expect(screen.queryByRole("button", { name: "Filter by repository" })).toBeNull()
})

it("shows terminal tasks when leaving the Active filter", async () => {
  const goal = aGoal({ status: "active" })
  daemonFetch.mockImplementation((input: Request | string | URL) => {
    const url = new URL(
      typeof input === "string" ? input : input instanceof URL ? input : input.url,
    )
    return Promise.resolve(
      jsonResponse(
        url.pathname === "/v1/goals"
          ? [goal]
          : url.pathname === "/v1/tasks"
            ? aTaskPage([aTask({ goal_id: goal.id, title: "Completed task", status: "finished" })])
            : [],
      ),
    )
  })
  renderBoard("/goals?status=planning,active")
  expect(await screen.findByRole("heading", { name: "Tasks (0)" })).toBeTruthy()
  expect(screen.queryByText("Completed task")).toBeNull()
  await userEvent.setup({ delay: null }).click(screen.getByRole("tab", { name: "All" }))
  expect(await screen.findByText("Completed task")).toBeTruthy()
})

it("offers one New menu: Goal opens the goal dialog with its N hint, Task the goal-less task dialog", async () => {
  const user = userEvent.setup({ delay: null })
  renderBoard("/goals")

  expect(screen.queryByRole("button", { name: "New goal" })).toBeNull()
  expect(screen.queryByRole("button", { name: "New task" })).toBeNull()
  await user.click(await screen.findByRole("button", { name: "New" }))
  const goal = await screen.findByRole("menuitem", { name: "Goal" })
  expect(goal.getAttribute("aria-keyshortcuts")).toBe("n")
  expect(goal.textContent).toContain("N")
  expect(screen.getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["GoalN", "Task"])
  await user.click(goal)
  expect(await screen.findByRole("dialog", { name: "New goal" })).toBeTruthy()
})

it.each([
  ["a session of another goal", "goal=g-old&tab=sessions&session=s-old&host=box"],
  ["a task", "task=t-old&tab=diff"],
  ["a pull request", "pr=p-old"],
])("opens a created goal on itself over the panel of %s, and keeps the filter", async (_, open) => {
  const user = userEvent.setup({ delay: null })
  const model = aModel()
  const answers: Record<string, unknown> = {
    "/v1/repositories": [aRepository({ path: "/src/new-repo" })],
    "/v1/models": [model],
  }
  daemonFetch.mockImplementation(async (input, init) => {
    const { pathname } = new URL(input instanceof Request ? input.url : String(input))
    const method = input instanceof Request ? input.method : init?.method
    if (pathname === "/v1/goals" && method === "POST") {
      return jsonResponse(aGoal({ id: "g-new" }), 201)
    }
    return jsonResponse(answers[pathname] ?? [])
  })
  const seen = renderBoard(`/goals?status=active&${open}`)

  await user.click(await screen.findByRole("button", { name: "New" }))
  await user.click(await screen.findByRole("menuitem", { name: "Goal" }))
  const dialog = await screen.findByRole("dialog", { name: "New goal" })
  await user.click(await within(dialog).findByRole("button", { name: "Orchestrator runs on" }))
  await user.click(
    within(await screen.findByRole("listbox", { name: "Models" })).getByText(model.id),
  )
  await user.keyboard("{Escape}")
  await user.click(await within(dialog).findByRole("combobox", { name: "Repositories" }))
  await user.click(await screen.findByText(/new-repo/))
  await user.keyboard("{Escape}")
  await user.type(within(dialog).getByRole("textbox", { name: "Title" }), "New")
  await user.click(within(dialog).getByRole("button", { name: "Create goal" }))

  await waitFor(() => expect(seen.url).toBe("/goals?status=active&goal=g-new"))
})

it("opens the goal-less task dialog from the Task item of the New menu", async () => {
  const user = userEvent.setup({ delay: null })
  renderBoard("/goals")

  await user.click(await screen.findByRole("button", { name: "New" }))
  await user.click(await screen.findByRole("menuitem", { name: "Task" }))

  expect(await screen.findByRole("dialog", { name: "New task" })).toBeTruthy()
  expect(await screen.findByRole("combobox", { name: "Repository" })).toBeTruthy()
})

it("shows the rows of goal-less tasks on a board with no goals at all", async () => {
  daemonFetch.mockImplementation((input: Request | string | URL) => {
    const url = new URL(
      typeof input === "string" ? input : input instanceof URL ? input : input.url,
    )
    return Promise.resolve(
      jsonResponse(
        url.pathname === "/v1/tasks"
          ? aTaskPage([aTask({ goal_id: null, title: "Only a loose task", steps: [] })])
          : [],
      ),
    )
  })
  renderBoard("/goals")

  expect(await screen.findByText("Only a loose task")).toBeTruthy()
  expect(screen.getByRole("heading", { name: "Tasks (1)" })).toBeTruthy()
  expect(screen.queryByText("No goals yet")).toBeNull()
})

it("shows only the empty state on a board with no goals and no tasks", async () => {
  daemonFetch.mockImplementation(() => Promise.resolve(jsonResponse([])))
  renderBoard("/goals")

  expect(await screen.findByText("No goals yet")).toBeTruthy()
  expect(screen.getByRole("button", { name: "New goal" })).toBeTruthy()
  expect(screen.queryByRole("heading", { name: /^Tasks/ })).toBeNull()
  expect(screen.queryByRole("region", { name: "Goals board" })).toBeNull()
})

it("keeps the rows of goal-less tasks when the goals request fails", async () => {
  daemonFetch.mockImplementation((input: Request | string | URL) => {
    const url = new URL(
      typeof input === "string" ? input : input instanceof URL ? input : input.url,
    )
    return Promise.resolve(
      url.pathname === "/v1/goals"
        ? errorResponse(503, "unavailable", "daemon is busy")
        : jsonResponse(
            url.pathname === "/v1/tasks"
              ? aTaskPage([aTask({ goal_id: null, title: "Loose task", steps: [] })])
              : [],
          ),
    )
  })
  renderBoard("/goals")

  await screen.findByText("Could not load goals")
  expect(await screen.findByText("Loose task")).toBeTruthy()
})

it("shows a matching goal-less task beside the goal-only no-match notice", async () => {
  daemonFetch.mockImplementation((input: Request | string | URL) => {
    const url = new URL(
      typeof input === "string" ? input : input instanceof URL ? input : input.url,
    )
    return Promise.resolve(
      jsonResponse(
        url.pathname === "/v1/goals"
          ? [aGoal({ id: "g1", title: "Write docs" })]
          : url.pathname === "/v1/tasks"
            ? aTaskPage([aTask({ goal_id: null, title: "Repair printer", steps: [] })])
            : [],
      ),
    )
  })
  renderBoard("/goals?q=printer")

  expect(await screen.findByText("Repair printer")).toBeTruthy()
  expect(screen.getByText("No goal matches this search. Clear it to see more.")).toBeTruthy()
})
