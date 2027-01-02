// @vitest-environment jsdom
import { act, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { expect, it, onTestFinished, vi } from "vitest"

import { qk, type TaskDto } from "@/api"
import { EventStreamProvider } from "@/events/provider"
import { latestSource, stubEventSource } from "@/test/event-source"
import { factLabels, factsOf, isWide } from "@/test/facts"
import { aGoal, aSession, aSessionPage, aStep, aTask, GOAL_ID } from "@/test/fixtures"
import { daemonFetch, errorResponse, jsonResponse, renderScreen } from "@/test/harness"
import { headerMenuItem } from "@/test/header-menu"
import { TaskPanel } from "./task-panel"

/** The paths of every request the panel made, in order. */
function requestedPaths(): string[] {
  return daemonFetch.mock.calls.map(([input]) => {
    const url = input instanceof Request ? input.url : String(input)
    return new URL(url).pathname
  })
}

it("offers no messages tab and no message input, and reads no message route", async () => {
  const task = aTask()
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    route: "/goals?tab=messages",
    seed: (client) => {
      client.setQueryData(qk.tasks.detail("local", task.id), task)
      client.setQueryData(qk.goals.detail("local", GOAL_ID), aGoal({ id: GOAL_ID }))
    },
  })

  const tabs = await screen.findAllByRole("tab")
  expect(tabs.map((tab) => tab.textContent)).toEqual(["Description", "History", "Diff", "Sessions"])
  expect(screen.getByRole("tab", { name: "Description" }).getAttribute("aria-selected")).toBe(
    "true",
  )
  expect(screen.queryByRole("textbox")).toBeNull()
  expect(requestedPaths().filter((path) => path.endsWith("/messages"))).toEqual([])
})

it("changes no view and logs no error when the stream carries a message_sent event", async () => {
  stubEventSource()
  const warn = vi.spyOn(console, "warn")
  const error = vi.spyOn(console, "error")
  onTestFinished(() => {
    warn.mockRestore()
    error.mockRestore()
  })
  const task = aTask()
  // Every list read settles, so a refetch the event caused would be a new
  // request. The seeded task and goal stay as they are.
  daemonFetch.mockImplementation((input: Request | string | URL) => {
    const path = new URL(input instanceof Request ? input.url : String(input)).pathname
    if (path === `/v1/tasks/${task.id}` || path === `/v1/goals/${task.goal_id}`) {
      return new Promise(() => {})
    }
    return Promise.resolve(jsonResponse(path === "/v1/sessions" ? aSessionPage([]) : []))
  })
  renderScreen(
    <EventStreamProvider>
      <TaskPanel host="local" taskId={task.id} onClose={() => {}} />
    </EventStreamProvider>,
    {
      seed: (client) => {
        client.setQueryData(qk.tasks.detail("local", task.id), task)
        client.setQueryData(qk.goals.detail("local", GOAL_ID), aGoal({ id: GOAL_ID }))
      },
    },
  )
  await screen.findByRole("heading", { name: task.title })
  await waitFor(() =>
    expect(screen.getByRole("tab", { name: /Sessions/ }).textContent).toMatch(/0/),
  )
  const stream = latestSource()
  act(() => {
    stream.succeed()
    stream.beat()
  })
  const before = { html: document.body.innerHTML, requests: requestedPaths() }

  act(() =>
    stream.emit("message_sent", {
      id: "01JMESSAGE0000000000000001",
      goal_id: GOAL_ID,
      task_id: task.id,
      body: "Said by an agent.",
      created_at: "2026-01-01T00:00:00Z",
    }),
  )
  await act(async () => {})

  expect(document.body.innerHTML).toBe(before.html)
  expect(requestedPaths()).toEqual(before.requests)
  expect(warn).not.toHaveBeenCalled()
  expect(error).not.toHaveBeenCalled()
})

it("shows workflow agents by column", async () => {
  const goal = aGoal({
    steps: [
      aStep({
        id: "build",
        title: "Build",
        description: "Build the change.",
        skills: ["coding"],
        ranks: [],
      }),
      aStep({
        id: "test",
        title: "Test",
        description: "Test the change.",
        skills: ["testing"],
        ranks: [],
      }),
    ],
  })
  const task = aTask({
    goal_id: goal.id,
    step: "build",
    agents: [
      { id: "agent-build", step: "build", skills: ["coding"], model: "codex-acp:o3" },
      { id: "agent-test", step: "test", skills: ["testing"], model: "codex-acp:o3" },
    ],
  })
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => {
      client.setQueryData(qk.tasks.detail("local", task.id), task)
      client.setQueryData(qk.goals.detail("local", goal.id), goal)
    },
  })
  expect(await screen.findByText("Build")).toBeTruthy()
  expect(screen.getByText("Test")).toBeTruthy()
  expect(screen.queryByText("Agents")).toBeNull()
})

it("draws a goal-less task by its own columns and reads no goal", async () => {
  const task = aTask({
    goal_id: null,
    workflow: "solo",
    step: "build",
    steps: [aStep({ id: "build", title: "Saved build", description: "", skills: [], ranks: [] })],
    agents: [{ id: "agent-build", step: "build", skills: ["coding"], model: "codex-acp:o3" }],
  })
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
  })
  expect(await screen.findByText("Saved build")).toBeTruthy()
  const requested = daemonFetch.mock.calls.map(
    ([input]: unknown[]) => new URL(input instanceof Request ? input.url : String(input)).pathname,
  )
  expect(requested.some((path) => path.startsWith("/v1/goals/"))).toBe(false)
  expect(screen.queryByRole("button", { name: /goal/i })).toBeNull()
})

it("shows no columns for a goal-less task with no workflow", async () => {
  const task = aTask({ goal_id: null, workflow: null, step: null, steps: [], agents: [] })
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
  })
  await screen.findByRole("tab", { name: "Description" })
  expect(screen.queryByText("Build")).toBeNull()
  expect(screen.queryByRole("list", { name: /column|step/i })).toBeNull()
})

it("explains a pending task by the dependencies it waits for", async () => {
  const dependency = aTask({ id: "dep-1", title: "Lay the schema", status: "in_progress" })
  const task = aTask({ status: "pending", step: null, depends_on: [dependency.id] })
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => {
      client.setQueryData(qk.tasks.detail("local", task.id), task)
      client.setQueryData(qk.tasks.detail("local", dependency.id), dependency)
    },
  })
  const summary = await screen.findByRole("region", { name: "Execution summary" })
  expect(summary.textContent).toContain("Waiting for a dependency")
  expect(within(summary).getByRole("listitem").textContent).toContain("In progress")
  expect(within(summary).getByRole("link", { name: "Lay the schema" })).toBeTruthy()
})

it("says the cause is unknown for a pending task with nothing recorded", async () => {
  const task = aTask({ status: "pending", step: null, depends_on: [] })
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
  })
  const summary = await screen.findByRole("region", { name: "Execution summary" })
  expect(summary.textContent).toContain("Cause unknown")
})

it("shows a skeleton while dependency status loads without claiming a blocker", async () => {
  const task = aTask({ status: "pending", step: null, depends_on: ["dep-unloaded"] })
  daemonFetch.mockImplementation(() => new Promise(() => {}))
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
  })
  const skeleton = await screen.findByLabelText("Loading dependencies")
  expect(skeleton.getAttribute("data-slot")).toBe("skeleton")
  expect(screen.queryByText("Cause unknown")).toBeNull()
  expect(screen.queryByText(/Waiting for/)).toBeNull()
  expect(screen.queryByText(/Dependency status is not loaded/)).toBeNull()
})

it("keeps the recorded reason of a failed task while its dependencies load", async () => {
  const task = aTask({
    status: "failed",
    step: null,
    reason: "Workflow failed",
    depends_on: ["dep-unloaded"],
  })
  daemonFetch.mockImplementation(() => new Promise(() => {}))
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
  })
  const summary = await screen.findByRole("region", { name: "Execution summary" })
  expect(summary.textContent).toContain("Workflow failed")
  expect(within(summary).getByLabelText("Loading dependencies")).toBeTruthy()
})

it("shows an unknown cause when dependency status fails to load", async () => {
  const task = aTask({ status: "pending", step: null, depends_on: ["dep-unloaded"] })
  daemonFetch.mockImplementation(async (input) => {
    const path = new URL((input as Request).url).pathname
    if (path === "/v1/tasks/dep-unloaded") {
      return errorResponse(500, "internal", "Could not read dependency")
    }
    return new Promise(() => {})
  })
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
  })
  const summary = await screen.findByRole("region", { name: "Execution summary" })
  expect(within(summary).getByText("Cause unknown")).toBeTruthy()
  expect(within(summary).getByText("Not loaded")).toBeTruthy()
  expect(summary.textContent).toContain("Dependency status is not loaded")
  expect(summary.textContent).not.toContain("Waiting for")
  expect(screen.queryByLabelText("Loading dependencies")).toBeNull()
})

it("lists unfinished dependencies of a failed task with its reason", async () => {
  const dependency = aTask({ id: "dep-2", title: "Lay the schema", status: "pending" })
  const task = aTask({
    status: "failed",
    step: null,
    reason: "dependency never landed",
    depends_on: [dependency.id],
  })
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => {
      client.setQueryData(qk.tasks.detail("local", task.id), task)
      client.setQueryData(qk.tasks.detail("local", dependency.id), dependency)
    },
  })
  const summary = await screen.findByRole("region", { name: "Execution summary" })
  expect(summary.textContent).toContain("dependency never landed")
  const row = within(summary).getByRole("listitem")
  expect(row.textContent).toContain("Unfinished dependency")
  expect(row.textContent).toContain("Pending")
  expect(within(summary).getByRole("link", { name: "Lay the schema" })).toBeTruthy()
})

it("links a live session that waits for permission", async () => {
  const task = aTask({ status: "in_progress", step: null })
  const session = aSession({ task_id: task.id, attention_reason: "waiting_permission" })
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => {
      client.setQueryData(qk.tasks.detail("local", task.id), task)
      client.setQueryData(qk.sessions.list("local", { task: task.id }), [session])
    },
  })
  const summary = await screen.findByRole("region", { name: "Execution summary" })
  expect(summary.textContent).toContain("A session is waiting for permission.")
  expect(within(summary).getByRole("link", { name: "Open the session" })).toBeTruthy()
})

it("shows the saved source and workflow when the worker has no goal", async () => {
  const { stubHosts, LOCAL } = await import("@/test/hosts")
  stubHosts(
    { local: { "/v1/remote-tasks/protocol": { protocol: "remote-tasks-v1", daemon_id: "other" } } },
    [LOCAL],
  )
  const task = aTask({
    goal_id: "source-goal",
    step: "build",
    execution_context: {
      source_goal: {
        daemon_id: "source",
        goal_id: "source-goal",
        title: "Source goal",
        description: "",
      },
      execution_owner: "worker",
      workflow: {
        name: "saved",
        steps: [
          aStep({ id: "build", title: "Saved build", description: "", skills: [], ranks: [] }),
        ],
      },
      revision: 1,
      authorized: true,
      authorized_revision: 1,
    },
  })
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
  })
  expect(await screen.findByText(/Source goal.*source.*unavailable/)).toBeTruthy()
  expect(screen.getByText("Saved build")).toBeTruthy()
})

it("links a projection to its source goal", async () => {
  const goal = aGoal({ title: "Source project" })
  const task = aTask({
    goal_id: goal.id,
    execution_context: {
      source_goal: { daemon_id: "source", goal_id: goal.id, title: goal.title, description: "" },
      execution_owner: "worker",
      workflow: { name: "saved", steps: [] },
      revision: 1,
      authorized: true,
      authorized_revision: 1,
    },
  })
  daemonFetch.mockImplementation(async (request) => {
    if (String(request.url).includes("/v1/remote-tasks/protocol"))
      return jsonResponse({ protocol: "remote-tasks-v1", daemon_id: "source" })
    return jsonResponse([])
  })
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
  })
  expect(await screen.findByRole("button", { name: "Source project" })).toBeTruthy()
})

it("marks cached remote task progress as stale", async () => {
  const task = aTask({ host: "worker", host_unreachable: true })
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
  })
  expect(await screen.findByText(/progress may be stale/i)).toBeTruthy()
})

it("keeps remote task progress while cancellation is pending", async () => {
  const user = userEvent.setup({ delay: null })
  const task = aTask({
    status: "in_progress",
    host: "worker",
    execution_context: {
      source_goal: { daemon_id: "source", goal_id: "goal", title: "Source", description: "" },
      execution_owner: "worker",
      workflow: { name: "saved", steps: [] },
      revision: 1,
      authorized: true,
      authorized_revision: 1,
    },
  })
  let requested = false
  daemonFetch.mockImplementation(async (request) => {
    if (request.url.endsWith("/cancel")) {
      requested = true
      return new Promise<Response>(() => {})
    }
    return jsonResponse([])
  })
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
  })
  await user.click(await screen.findByRole("button", { name: "More task actions" }))
  await user.click(await screen.findByRole("menuitem", { name: "Cancel task" }))
  await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Cancel task" }))
  await waitFor(() => expect(requested).toBe(true))
  expect(screen.getAllByText("Cancelled")).toHaveLength(1)
})

it("names the worker in a source task panel", async () => {
  const task = aTask({ host: "worker" })
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
  })
  expect(await screen.findByRole("img", { name: "worker" })).toBeTruthy()
})

it("shows the task's state in the pane as a pill with its word", async () => {
  const task = aTask({ status: "failed", reason: "boom" })
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => {
      client.setQueryData(qk.tasks.detail("local", task.id), task)
      client.setQueryData(qk.goals.detail("local", GOAL_ID), aGoal({ id: GOAL_ID }))
    },
  })

  const pills = await screen.findAllByText("Failed")
  expect(pills.some((pill) => pill.className.includes("rounded-full"))).toBe(true)
  expect(screen.queryByRole("img", { name: "Failed" })).toBeNull()
})

it("draws the task reason in the summary as Markdown", async () => {
  const task = aTask({ status: "failed", step: null, reason: "It **broke** here", depends_on: [] })
  daemonFetch.mockImplementation(() => new Promise(() => {}))
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
  })
  const summary = await screen.findByRole("region", { name: "Execution summary" })
  expect(summary.querySelector("strong")?.textContent).toBe("broke")
})

it("shows the stacked badge in the header with the first title and a count, each upstream a link", async () => {
  const task = aTask({ stacked_on: ["up-1", "up-2"] })
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => {
      client.setQueryData(qk.tasks.detail("local", task.id), task)
      client.setQueryData(qk.goals.detail("local", GOAL_ID), aGoal({ id: GOAL_ID }))
      client.setQueryData(qk.tasks.detail("local", "up-1"), aTask({ id: "up-1", title: "Lay it" }))
      client.setQueryData(
        qk.tasks.detail("local", "up-2"),
        aTask({ id: "up-2", title: "Route it" }),
      )
    },
  })
  const badge = await screen.findByRole("note", { name: "Stacked on Lay it, Route it" })
  expect(badge.textContent).toBe("Stacked onLay it+1")
  const first = within(badge).getByRole("link", { name: "Lay it" })
  expect(first.getAttribute("href")).toContain("up-1")
  await userEvent
    .setup({ delay: null })
    .click(within(badge).getByRole("button", { name: /1 more/ }))
  const second = await screen.findByRole("link", { name: "Route it" })
  expect(second.getAttribute("href")).toContain("up-2")
})

it("shows no stacked badge in the header when the task is stacked on nothing", async () => {
  const task = aTask({ stacked_on: [] })
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => {
      client.setQueryData(qk.tasks.detail("local", task.id), task)
      client.setQueryData(qk.goals.detail("local", GOAL_ID), aGoal({ id: GOAL_ID }))
    },
  })
  await screen.findByRole("heading", { name: task.title })
  expect(screen.queryByText(/Stacked on/)).toBeNull()
})

function renderPanel(task = aTask()) {
  renderScreen(<TaskPanel host="box" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => {
      client.setQueryData(qk.tasks.detail("box", task.id), task)
      client.setQueryData(qk.goals.detail("box", GOAL_ID), aGoal({ id: GOAL_ID }))
    },
  })
  return task
}

it("copies the task id from one button of the panel heading, with no menu", async () => {
  const user = userEvent.setup({ delay: null })
  const task = renderPanel()

  await user.click(screen.getByRole("button", { name: "Copy task id" }))

  expect(await navigator.clipboard.readText()).toBe(task.id)
  expect(screen.queryByRole("button", { name: "Actions" })).toBeNull()
})

it.each([
  ["Open console", "ariadne attach ID --host box"],
  ["Copy diff command", "ariadne task diff ID --host box"],
])("runs %s from the task menu, with no icon of its own", async (name, command) => {
  const user = userEvent.setup({ delay: null })
  const task = renderPanel()

  expect(screen.queryByRole("button", { name })).toBeNull()
  await user.click(await headerMenuItem("More task actions", name))

  expect(await navigator.clipboard.readText()).toBe(command.replace("ID", task.id))
})

function openTask(overrides: Partial<TaskDto>) {
  const task = aTask(overrides)
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => {
      client.setQueryData(qk.tasks.detail("local", task.id), task)
      client.setQueryData(qk.goals.detail("local", GOAL_ID), aGoal({ id: GOAL_ID }))
    },
  })
}

it("lists the facts of the task, each branch, commit and pull request with its icon", async () => {
  openTask({
    branch: "fix-the-board",
    worktree_path: "/home/me/.ariadne/worktrees/fix-the-board",
    merge_commit: "0123456789abcdef0123456789abcdef01234567",
    pr_url: "https://github.com/acme/widgets/pull/42",
    depends_on: ["01JTASK0000000000000000009"],
  })
  await screen.findByText("Worktree")

  expect(factLabels()).toEqual([
    "Branch",
    "Base",
    "Landing",
    "Worktree",
    "Tokens",
    "Merge commit",
    "Pull request",
  ])
  const facts = factsOf()
  const branch = facts.get("Branch") as HTMLElement
  expect(branch.textContent).toBe("fix-the-board")
  expect(branch.querySelector(".font-mono")).toBeTruthy()
  expect(branch.querySelector(".lucide-git-branch")).toBeTruthy()
  expect(within(branch).getByRole("button", { name: "Copy branch" })).toBeTruthy()

  const worktree = facts.get("Worktree") as HTMLElement
  expect(isWide(worktree)).toBe(true)
  expect(worktree.querySelector(".font-mono")?.textContent).toBe(
    "/home/me/.ariadne/worktrees/fix-the-board",
  )
  expect(within(worktree).getByRole("button", { name: "Copy worktree path" })).toBeTruthy()

  const commit = facts.get("Merge commit") as HTMLElement
  expect(commit.querySelector(".font-mono")?.textContent).toBe("0123456789")
  expect(commit.querySelector(".lucide-git-commit-horizontal")).toBeTruthy()
  expect(within(commit).getByRole("button", { name: "Copy merge commit" })).toBeTruthy()

  const request = facts.get("Pull request") as HTMLElement
  expect(request.querySelector(".lucide-git-pull-request")).toBeTruthy()
  expect(within(request).getByRole("link").className).toContain("hover:underline")
})

it("shows no task fact that has no value", async () => {
  openTask({ worktree_path: null, merge_commit: null, pr_url: null })
  await screen.findByText("Tokens")

  expect(factLabels()).toEqual(["Branch", "Base", "Landing", "Tokens"])
  expect(factsOf().get("Tokens")?.textContent).toContain("0 in")
})

it("shows the base of the task after its branch", async () => {
  openTask({ goal_id: null, base_branch: "release/2.1" })
  await screen.findByText("Base")

  expect(factLabels().slice(0, 2)).toEqual(["Branch", "Base"])
  const base = factsOf().get("Base") as HTMLElement
  expect(base.textContent).toBe("release/2.1")
  expect(within(base).getByRole("button", { name: "Copy base branch" })).toBeTruthy()
})

it.each([
  ["merge", "Merge"],
  ["pr", "Request"],
] as const)("shows the landing of the task: %s", async (landing, label) => {
  openTask({ landing })
  await screen.findByText("Landing")

  expect(factLabels().slice(0, 3)).toEqual(["Branch", "Base", "Landing"])
  expect(factsOf().get("Landing")?.textContent).toBe(label)
})

it.each<[string, Partial<TaskDto>]>([
  ["a review task", { operation: "review" }],
  ["a babysit task", { operation: "babysit" }],
  ["a task of an older host", { landing: undefined }],
])("shows no landing for a request operation or an older host: %s", async (_, overrides) => {
  openTask(overrides)
  await screen.findByText("Tokens")

  expect(factLabels()).not.toContain("Landing")
})

it.each<[string, Partial<TaskDto>]>([
  ["a review task", { operation: "review" }],
  ["a babysit task", { operation: "babysit" }],
  ["a task of an older host", { base_branch: undefined }],
])("shows no base for a request operation or an older host: %s", async (_, overrides) => {
  openTask(overrides)
  await screen.findByText("Tokens")

  expect(factLabels()).not.toContain("Base")
})
