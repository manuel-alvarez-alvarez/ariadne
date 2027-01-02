// @vitest-environment jsdom
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { useSearchParams } from "react-router-dom"
import { expect, it, onTestFinished, vi } from "vitest"

import { qk, type TaskDto } from "@/api"
import { EventStreamProvider } from "@/events/provider"
import { latestSource, stubEventSource } from "@/test/event-source"
import { factLabels, factsOf, isWide } from "@/test/facts"
import {
  aModel,
  aRepository,
  aSession,
  aSessionPage,
  aStep,
  aTask,
  aTokenUsage,
} from "@/test/fixtures"
import { daemonFetch, errorResponse, jsonResponse, renderScreen } from "@/test/harness"
import { headerMenuItem } from "@/test/header-menu"
import { BOX, LOCAL, stubHosts } from "@/test/hosts"
import { pagedTasks } from "@/test/paged-tasks"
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
    route: "/tasks?tab=messages",
    seed: (client) => {
      client.setQueryData(qk.tasks.detail("local", task.id), task)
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
  // request. The seeded task stays as it is.
  daemonFetch.mockImplementation((input: Request | string | URL) => {
    const path = new URL(input instanceof Request ? input.url : String(input)).pathname
    if (path === `/v1/tasks/${task.id}`) {
      return new Promise(() => {})
    }
    return Promise.resolve(jsonResponse(path === "/v1/sessions" ? aSessionPage([]) : []))
  })
  const { queryClient } = renderScreen(
    <EventStreamProvider>
      <TaskPanel host="local" taskId={task.id} onClose={() => {}} />
    </EventStreamProvider>,
    {
      seed: (client) => {
        client.setQueryData(qk.tasks.detail("local", task.id), task)
      },
    },
  )
  await screen.findByRole("heading", { name: task.title })
  await waitFor(() => {
    expect(screen.getByRole("tab", { name: /Sessions/ }).textContent).toMatch(/0/)
    // The read of the task itself stays open.
    expect(queryClient.isFetching()).toBeLessThanOrEqual(1)
  })
  const stream = latestSource()
  act(() => {
    stream.succeed()
    stream.beat()
  })
  // The tooltip of the focused control stands outside the pane and still opens.
  const drawn = () => [
    document.querySelector('[data-slot="docked-pane"]')?.innerHTML,
    document.body.textContent,
  ]
  const before = { view: drawn(), requests: requestedPaths() }

  act(() =>
    stream.emit("message_sent", {
      id: "01JMESSAGE0000000000000001",
      task_id: task.id,
      body: "Said by an agent.",
      created_at: "2026-01-01T00:00:00Z",
    }),
  )
  await act(async () => {})

  expect(drawn()).toEqual(before.view)
  expect(requestedPaths()).toEqual(before.requests)
  expect(warn).not.toHaveBeenCalled()
  expect(error).not.toHaveBeenCalled()
})

it("shows workflow agents by column", async () => {
  const task = aTask({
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
    step: "build",
    agents: [
      { id: "agent-build", step: "build", skills: ["coding"], model: "codex-acp:o3" },
      { id: "agent-test", step: "test", skills: ["testing"], model: "codex-acp:o3" },
    ],
  })
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => {
      client.setQueryData(qk.tasks.detail("local", task.id), task)
    },
  })
  expect(await screen.findByText("Build")).toBeTruthy()
  expect(screen.getByText("Test")).toBeTruthy()
  expect(screen.queryByText("Agents")).toBeNull()
})

it("draws a task with no parent by its own columns, with no breadcrumb", async () => {
  const task = aTask({
    workflow: "solo",
    step: "build",
    steps: [aStep({ id: "build", title: "Saved build", description: "", skills: [], ranks: [] })],
    agents: [{ id: "agent-build", step: "build", skills: ["coding"], model: "codex-acp:o3" }],
  })
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
  })
  expect(await screen.findByText("Saved build")).toBeTruthy()
  expect(screen.queryByRole("navigation", { name: "Breadcrumb" })).toBeNull()
})

it("shows no columns for a task with no workflow", async () => {
  const task = aTask({ workflow: null, step: null, steps: [], agents: [] })
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
  })
  await screen.findByRole("tab", { name: "Description" })
  expect(screen.queryByText("Build")).toBeNull()
  expect(screen.queryByRole("list", { name: /column|step/i })).toBeNull()
})

it("shows the issue and the repository", async () => {
  const url = "https://github.com/acme/widgets/issues/12"
  openTask({ issue_url: url })
  expect((await screen.findByRole("link", { name: "#12" })).getAttribute("href")).toBe(url)
  const repository = factsOf().get("Repository") as HTMLElement
  expect(repository.textContent).toBe("ariadne")
  expect(within(repository).getByRole("button", { name: "Copy repository path" })).toBeTruthy()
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

/** The worker's copy of a subtask that `source` dispatched to it, whose parent it does not have. */
function aWorkerCopy(overrides: Partial<TaskDto> = {}): TaskDto {
  return aTask({
    parent_id: "parent-1",
    parent_step: "plan",
    step: "build",
    execution_context: {
      source_parent: null,
      source_daemon_id: "source",
      execution_owner: "worker",
      workflow: { name: "saved", steps: [aStep({ id: "build", title: "Saved build" })] },
      revision: 1,
      authorized: true,
      authorized_revision: 1,
    },
    ...overrides,
  })
}

it("says that the source of a worker's copy is unavailable, and keeps the saved workflow", async () => {
  const protocol = { protocol: "remote-tasks-v1", daemon_id: "worker" }
  stubHosts({ local: { "/v1/remote-tasks/protocol": protocol } }, [LOCAL])
  const task = aWorkerCopy()
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
  })
  expect(await screen.findByText("source source unavailable")).toBeTruthy()
  expect(screen.getByText("Saved build")).toBeTruthy()
  const breadcrumb = screen.getByRole("navigation", { name: "Breadcrumb" })
  expect(breadcrumb.textContent).toContain("Parent task")
})

it("reads the parent of a worker's copy from its source, and opens it there", async () => {
  const protocol = (daemon_id: string) => ({ protocol: "remote-tasks-v1", daemon_id })
  const task = aWorkerCopy()
  const parent = aTask({ id: "parent-1", title: "Ship the widget" })
  stubHosts(
    {
      local: { "/v1/remote-tasks/protocol": protocol("source"), "/v1/tasks/parent-1": parent },
      box: { "/v1/remote-tasks/protocol": protocol("worker"), [`/v1/tasks/${task.id}`]: task },
    },
    [LOCAL, BOX],
  )
  const { location } = renderScreen(<TaskPanel host="box" taskId={task.id} onClose={() => {}} />, {
    route: `/tasks?task=${task.id}&host=box`,
  })
  const open = await screen.findByRole("button", { name: "Ship the widget" })
  await userEvent.setup({ delay: null }).click(open)
  expect(location.url).toBe("/tasks?task=parent-1")
})

it("names the parent of a worker's copy by its saved title, beside the saved workflow", async () => {
  stubHosts(
    {
      local: { "/v1/remote-tasks/protocol": { protocol: "remote-tasks-v1", daemon_id: "worker" } },
    },
    [LOCAL],
  )
  const task = aWorkerCopy({ parent_title: "Source parent" })
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
  })
  const breadcrumb = await screen.findByRole("navigation", { name: "Breadcrumb" })
  expect(breadcrumb.textContent).toContain("Source parent")
  expect(await screen.findByText("Saved build")).toBeTruthy()
})

it.each([
  ["a task with subtasks", 2, true],
  ["a task whose count is zero", 0, false],
])("shows the usage with subtasks for %s alone", async (_, all, shown) => {
  const task = aTask({
    subtasks: [{ step: "deliver", all, done: 0, failed: 0 }],
    tree_usage: aTokenUsage({ input_tokens: 5_000_000 }),
  })
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
  })
  const tokens = (await screen.findByText("Tokens")).closest("div") as HTMLElement
  expect(within(tokens).queryByText("with subtasks") !== null).toBe(shown)
  expect(tokens.textContent?.includes("5M")).toBe(shown)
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
      source_parent: null,
      source_daemon_id: "source",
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
    },
  })
  await screen.findByRole("heading", { name: task.title })
  expect(screen.queryByText(/Stacked on/)).toBeNull()
})

function renderPanel(task = aTask()) {
  renderScreen(<TaskPanel host="box" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => {
      client.setQueryData(qk.tasks.detail("box", task.id), task)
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
      client.setQueryData(qk.repositories.list("local"), [aRepository()])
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
    "Repository",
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

  expect(factLabels()).toEqual(["Branch", "Base", "Landing", "Repository", "Tokens"])
  expect(factsOf().get("Tokens")?.textContent).toContain("0 in")
})

it("shows the base of the task after its branch", async () => {
  openTask({ base_branch: "release/2.1" })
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

/** The steps that each subtask of `Plan` runs. */
const SUBFLOW = [aStep({ id: "build", title: "Build" }), aStep({ id: "test", title: "Test" })]
/** A workflow whose second step is the fan-out step `Plan`. */
const FAN_OUT = [
  aStep({ id: "design", title: "Design" }),
  aStep({ id: "plan", title: "Plan", subflow: SUBFLOW }),
  aStep({ id: "land", title: "Land" }),
]
const PARENT_ID = "01JPARENT0000000000000001"

/** A task in progress on its fan-out step, but for the overrides. */
function aParent(overrides: Partial<TaskDto> = {}): TaskDto {
  return aTask({
    id: PARENT_ID,
    title: "Ship the widget",
    status: "in_progress",
    workflow: "fan-out",
    step: "plan",
    steps: FAN_OUT,
    agents: [],
    ...overrides,
  })
}

/** The subtask `number` of {@link aParent}: a higher number is a newer one. */
function aSubtask(number: number, overrides: Partial<TaskDto> = {}): TaskDto {
  return aTask({
    id: `01JSUBTASK00000000000000${number}`,
    parent_id: PARENT_ID,
    parent_step: "plan",
    title: `Subtask ${number}`,
    status: "in_progress",
    step: "build",
    steps: SUBFLOW,
    agents: [],
    ...overrides,
  })
}

/** The pane: the panel of the task that the URL names. */
function Pane() {
  const [search] = useSearchParams()
  return <TaskPanel host="local" taskId={search.get("task") ?? ""} onClose={() => {}} />
}

/**
 * The pane over a daemon with `tasks`, open on `open`. `most` is the most rows
 * of one page of its lists.
 */
function openPane(tasks: TaskDto[], open: TaskDto, most?: number) {
  const seen = stubHosts({ local: pagedTasks(tasks, most) }, [LOCAL])
  return { seen, ...renderScreen(<Pane />, { route: `/tasks?task=${open.id}` }) }
}

/** The titles of the subtask cards, in the order of the list. */
function subtaskCards(): HTMLElement[] {
  return within(screen.getByRole("list", { name: "Subtasks" })).getAllByRole("link")
}

it("lists the subtasks of the task", async () => {
  const user = userEvent.setup({ delay: null })
  const parent = aParent({ subtasks: [{ step: "plan", all: 2, done: 0, failed: 0 }] })
  const first = aSubtask(1, { title: "Build the parser" })
  const second = aSubtask(2, { title: "Build the printer" })
  // The daemon gives the newest subtask first.
  const { location } = openPane([parent, second, first], parent)

  const tab = await screen.findByRole("tab", { name: /^Subtasks/ })
  expect(await within(tab).findByLabelText("2 subtasks")).toBeTruthy()
  await user.click(tab)
  await screen.findByRole("list", { name: "Subtasks" })
  expect(subtaskCards().map((card) => card.textContent)).toEqual([
    expect.stringContaining("Build the parser"),
    expect.stringContaining("Build the printer"),
  ])

  await user.click(subtaskCards()[1] as HTMLElement)

  expect(await screen.findByRole("heading", { name: "Build the printer" })).toBeTruthy()
  expect(location.url).toBe(`/tasks?task=${second.id}`)
})

it("offers a new subtask only on the fan-out step", async () => {
  const user = userEvent.setup({ delay: null })
  const parent = aParent({ step: "design" })
  const { queryClient } = openPane([parent], parent)

  // On the step before the fan-out step: the tab, and no New subtask.
  await user.click(await screen.findByRole("tab", { name: /^Subtasks/ }))
  expect(await screen.findByText("No subtasks yet")).toBeTruthy()
  expect(screen.queryByRole("button", { name: "New subtask" })).toBeNull()
  await headerMenuItem("More task actions", "Open console")
  expect(screen.queryByRole("menuitem", { name: "New subtask" })).toBeNull()
  fireEvent.keyDown(screen.getByRole("menu"), { key: "Escape" })
  await waitFor(() => expect(screen.queryByRole("menu")).toBeNull())

  // The task moves to its fan-out step, as its event writes it.
  act(() => queryClient.setQueryData(qk.tasks.detail("local", parent.id), aParent()))

  expect(await screen.findByRole("button", { name: "New subtask" })).toBeTruthy()
  expect(screen.getByText("No subtasks yet")).toBeTruthy()
  expect(await headerMenuItem("More task actions", "New subtask")).toBeTruthy()
})

it.each<[string, Partial<TaskDto>]>([
  ["finished", { status: "finished", step: null }],
  ["failed on its fan-out step", { status: "failed" }],
  ["pending", { status: "pending", step: null }],
])("offers no new subtask on a task that is %s", async (_, overrides) => {
  const parent = aParent(overrides)
  openPane([parent], parent)

  fireEvent.click(await screen.findByRole("tab", { name: /^Subtasks/ }))
  expect(await screen.findByText("No subtasks yet")).toBeTruthy()
  expect(screen.queryByRole("button", { name: "New subtask" })).toBeNull()
  await headerMenuItem("More task actions", "Open console")
  expect(screen.queryByRole("menuitem", { name: "New subtask" })).toBeNull()
})

it("has no Subtasks tab on a task with no fan-out step", async () => {
  const task = aTask({ workflow: "solo", step: "build", steps: SUBFLOW, agents: [] })
  stubHosts({ local: pagedTasks([task]) }, [LOCAL])
  // A link to the tab opens the panel on its first tab.
  renderScreen(<Pane />, { route: `/tasks?task=${task.id}&tab=subtasks` })

  const description = await screen.findByRole("tab", { name: "Description" })
  expect(description.getAttribute("aria-selected")).toBe("true")
  expect(screen.queryByRole("tab", { name: /^Subtasks/ })).toBeNull()
})

it("opens the form of a new subtask from the empty list, and the new subtask in the place of its parent", async () => {
  const user = userEvent.setup({ delay: null })
  const parent = aParent({
    steps: [
      aStep({ id: "plan", title: "Plan", subflow: [aStep({ id: "build", title: "Build" })] }),
    ],
  })
  const created = aSubtask(1, { title: "Build the parser" })
  const model = aModel({ id: "codex-acp:gpt-5.5", agent_id: "codex-acp" })
  const paged = pagedTasks([parent])
  const seen = stubHosts(
    {
      local: {
        ...paged,
        "/v1/models": [model],
        "/v1/skills": [],
        "/v1/acp-agents": [],
        "/v1/repositories": [],
        [`/v1/tasks/${created.id}`]: created,
        "/v1/tasks": (url: URL, request: Request) =>
          request.method === "POST" ? jsonResponse(created, 201) : paged["/v1/tasks"]?.(url),
      },
    },
    [LOCAL],
  )
  const { location } = renderScreen(<Pane />, { route: `/tasks?task=${parent.id}&tab=subtasks` })

  await user.click(await screen.findByRole("button", { name: "New subtask" }))
  expect(await screen.findByRole("heading", { name: "New subtask" })).toBeTruthy()
  fireEvent.click(await screen.findByRole("button", { name: "Build runs on" }))
  fireEvent.click(
    within(await screen.findByRole("listbox", { name: "Models" })).getByText(model.id),
  )
  fireEvent.change(screen.getByLabelText("Title"), { target: { value: "Build the parser" } })
  await user.click(screen.getByRole("button", { name: "Create subtask" }))

  expect(await screen.findByRole("button", { name: "Ship the widget" })).toBeTruthy()
  expect(screen.getByRole("heading", { name: "Build the parser" })).toBeTruthy()
  expect(location.url).toBe(`/tasks?task=${created.id}`)
  const posts = seen.filter((one) => one.method === "POST")
  expect(posts.map((one) => one.url.pathname)).toEqual(["/v1/tasks"])
  expect(JSON.parse(posts[0]?.body ?? "")).toMatchObject({
    parent_id: parent.id,
    parent_step: "plan",
  })
})

it("opens the parent of a subtask in its place from the breadcrumb", async () => {
  const user = userEvent.setup({ delay: null })
  const parent = aParent()
  const subtask = aSubtask(1, { title: "Build the parser" })
  const { location } = openPane([parent, subtask], subtask)

  const breadcrumb = await screen.findByRole("navigation", { name: "Breadcrumb" })
  await user.click(await within(breadcrumb).findByRole("button", { name: "Ship the widget" }))

  expect(await screen.findByRole("heading", { name: "Ship the widget" })).toBeTruthy()
  expect(screen.queryByRole("navigation", { name: "Breadcrumb" })).toBeNull()
  expect(location.url).toBe(`/tasks?task=${parent.id}`)
})

it("names the parent of a subtask of a subtask alone in its breadcrumb", async () => {
  const top = aParent()
  const middle = aSubtask(1, {
    title: "Build the parser",
    step: "plan",
    steps: [aStep({ id: "plan", title: "Plan", subflow: SUBFLOW })],
  })
  const leaf = aSubtask(2, { title: "Read the tokens", parent_id: middle.id })
  openPane([top, middle, leaf], leaf)

  const breadcrumb = await screen.findByRole("navigation", { name: "Breadcrumb" })
  expect(await within(breadcrumb).findByRole("button", { name: "Build the parser" })).toBeTruthy()
  expect(within(breadcrumb).getAllByRole("button")).toHaveLength(1)
  expect(breadcrumb.textContent).not.toContain("Ship the widget")
})

it("shows a Skeleton in the breadcrumb of a subtask, and no button, while its parent loads", async () => {
  const subtask = aSubtask(1)
  // The daemon never answers for the parent.
  openPane([subtask], subtask)

  const breadcrumb = await screen.findByRole("navigation", { name: "Breadcrumb" })
  expect(within(breadcrumb).getByLabelText("Loading parent")).toBeTruthy()
  expect(within(breadcrumb).queryByRole("button")).toBeNull()
})

it("says the wait for the subtasks beside the status in the pill", async () => {
  const parent = aParent({
    wait: "subtasks",
    subtasks: [{ step: "plan", all: 5, done: 2, failed: 0 }],
  })
  openPane([parent], parent)

  expect(await screen.findByText("In progress · waits for 3 subtasks")).toBeTruthy()
  // No failed subtask, and so no count of them on the node.
  expect(screen.getByText("2/5 subtasks")).toBeTruthy()
})

it("says the subtasks of the fan-out step on its node", async () => {
  const parent = aParent({
    wait: "subtasks",
    subtasks: [{ step: "plan", all: 5, done: 2, failed: 1 }],
  })
  openPane([parent], parent)

  expect(await screen.findByText("2/5 subtasks · 1 failed")).toBeTruthy()
  expect(screen.getByText("In progress · waits for 2 subtasks")).toBeTruthy()
})

/** A parent with five subtasks, on a daemon that gives three on a page. */
function openFiveInPagesOfThree() {
  const parent = aParent({ subtasks: [{ step: "plan", all: 5, done: 0, failed: 0 }] })
  const subtasks = [1, 2, 3, 4, 5].map((number) => aSubtask(number))
  // A read with no answer holds one of the two places of a slow read.
  const local = { ...pagedTasks([parent, ...subtasks], 3), "/v1/sessions": aSessionPage([]) }
  stubHosts({ local }, [LOCAL])
  renderScreen(<Pane />, { route: `/tasks?task=${parent.id}&tab=subtasks` })
}

it("shows the total of the subtasks on the tab, with one page of them loaded", async () => {
  openFiveInPagesOfThree()

  await screen.findByRole("list", { name: "Subtasks" })
  expect(subtaskCards()).toHaveLength(3)
  const tab = screen.getByRole("tab", { name: /^Subtasks/ })
  expect(within(tab).getByLabelText("5 subtasks").textContent).toBe("5")
})

it("loads the next page of subtasks from Load more subtasks", async () => {
  const user = userEvent.setup({ delay: null })
  openFiveInPagesOfThree()

  await user.click(await screen.findByRole("button", { name: "Load more subtasks" }))

  await waitFor(() => expect(subtaskCards()).toHaveLength(5))
  expect(subtaskCards().map((card) => card.textContent)).toEqual(
    [1, 2, 3, 4, 5].map((number) => expect.stringContaining(`Subtask ${number}`)),
  )
  expect(screen.queryByRole("button", { name: "Load more subtasks" })).toBeNull()
})

it.each<[string, TaskDto["subtasks"], string | null]>([
  ["two open subtasks", [{ step: "plan", all: 3, done: 1, failed: 0 }], "2 subtasks of it are"],
  ["one open subtask", [{ step: "plan", all: 3, done: 2, failed: 0 }], "1 subtask of it is"],
  ["no open subtask", [{ step: "plan", all: 3, done: 3, failed: 0 }], null],
])("says in the cancel dialog what a cancel ends too: %s", async (_, subtasks, said) => {
  const parent = aParent({ subtasks })
  openPane([parent], parent)

  fireEvent.click(await headerMenuItem("More task actions", "Cancel task"))

  const dialog = await screen.findByRole("dialog")
  if (said) expect(dialog.textContent).toContain(`${said} cancelled too.`)
  else expect(dialog.textContent).not.toContain("cancelled too")
})
