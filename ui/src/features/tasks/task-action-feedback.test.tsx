// @vitest-environment jsdom
import { screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { expect, it, vi } from "vitest"
import { qk, type TaskDto } from "@/api"
import { aTask } from "@/test/fixtures"
import { daemonFetch, jsonResponse, renderScreen } from "@/test/harness"
import { TaskPanel } from "./task-panel"

const feedback = vi.hoisted(() => vi.fn())
vi.mock("sonner", () => ({ toast: { success: feedback, error: vi.fn() } }))

function remote(status: TaskDto["status"]) {
  return aTask({
    status,
    execution_context: {
      source_goal: { daemon_id: "source", goal_id: "goal", title: "Source", description: "" },
      execution_owner: "worker",
      workflow: { name: "saved", steps: [] },
      revision: 1,
      authorized: false,
      authorized_revision: null,
    },
  })
}

it.each([
  ["pending", "Cancellation requested", "Pending"],
  ["in_progress", "Cancellation requested", "In progress"],
  ["finished", "Task finished before cancellation", "Finished"],
] as const)("reports cancellation response %s", async (status, message, label) => {
  feedback.mockClear()
  const user = userEvent.setup({ delay: null })
  const task = remote("in_progress")
  daemonFetch.mockImplementation(async (request: Request) =>
    request.url.endsWith("/cancel") ? jsonResponse({ ...task, status }) : jsonResponse([]),
  )
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
  })
  await user.click(await screen.findByRole("button", { name: "More task actions" }))
  await user.click(await screen.findByRole("menuitem", { name: "Cancel task" }))
  await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Cancel task" }))
  await waitFor(() =>
    expect(feedback).toHaveBeenCalledWith(message, {
      description: status === "finished" ? "The task completed." : `Status: ${label}`,
    }),
  )
  expect(screen.getAllByText(label).length).toBeGreaterThan(0)
})

it.each([
  ["pending", "Pending"],
  ["ready", "Ready"],
  ["in_progress", "In progress"],
] as const)("reports retry response %s", async (status, label) => {
  feedback.mockClear()
  const user = userEvent.setup({ delay: null })
  const task = remote("failed")
  daemonFetch.mockImplementation(async (request: Request) =>
    request.url.endsWith("/retry") ? jsonResponse({ ...task, status }) : jsonResponse([]),
  )
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
  })
  await user.click(await screen.findByRole("button", { name: "More task actions" }))
  await user.click(await screen.findByRole("menuitem", { name: "Retry task" }))
  await waitFor(() =>
    expect(feedback).toHaveBeenCalledWith("Task retried", {
      description: expect.stringContaining(label),
    }),
  )
  expect(screen.getAllByText(label).length).toBeGreaterThan(0)
})

it("reports a retry request awaiting worker acknowledgment", async () => {
  feedback.mockClear()
  const user = userEvent.setup({ delay: null })
  const task = remote("failed")
  daemonFetch.mockImplementation(async (request: Request) =>
    request.url.endsWith("/retry") ? jsonResponse(task) : jsonResponse([]),
  )
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
  })
  await user.click(await screen.findByRole("button", { name: "More task actions" }))
  await user.click(await screen.findByRole("menuitem", { name: "Retry task" }))
  await waitFor(() =>
    expect(feedback).toHaveBeenCalledWith("Retry requested", {
      description: "The task remains failed until the worker acknowledges recovery.",
    }),
  )
})

it("explains what Retry task keeps in the menu", async () => {
  const user = userEvent.setup({ delay: null })
  const task = remote("failed")
  daemonFetch.mockImplementation(async () => jsonResponse([]))
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
  })

  await user.click(screen.getByRole("button", { name: "More task actions" }))
  expect((await screen.findByRole("menuitem", { name: "Retry task" })).textContent).toContain(
    "Retry with the same branch and worktree",
  )
})

async function askToDelete(answer: () => Response) {
  feedback.mockClear()
  const user = userEvent.setup({ delay: null })
  const onClose = vi.fn()
  const task = aTask({ status: "failed" })
  const deleted: string[] = []
  daemonFetch.mockImplementation(async (request: Request) => {
    if (request.method !== "DELETE") return jsonResponse([])
    deleted.push(new URL(request.url).pathname)
    return answer()
  })
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={onClose} />, {
    seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
  })
  await user.click(await screen.findByRole("button", { name: "More task actions" }))
  await user.click(await screen.findByRole("menuitem", { name: "Delete task" }))
  await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Delete task" }))
  return { task, deleted, onClose }
}

it("deletes a failed task and closes its panel", async () => {
  const { task, deleted, onClose } = await askToDelete(() => new Response(null, { status: 204 }))
  await waitFor(() => expect(onClose).toHaveBeenCalled())
  expect(deleted).toEqual([`/v1/tasks/${task.id}`])
  expect(feedback).toHaveBeenCalledWith("Task deleted", { description: task.title })
})

it("shows why the daemon refuses a deletion, and keeps the panel", async () => {
  const message = "these tasks depend on it: Second; delete or cancel them first"
  const { onClose } = await askToDelete(() =>
    jsonResponse({ error: { code: "conflict", message } }, 409),
  )
  expect(await screen.findByText(message)).toBeTruthy()
  expect(onClose).not.toHaveBeenCalled()
})

it.each([
  ["pending", false],
  ["ready", false],
  ["in_progress", false],
  ["failed", true],
  ["finished", true],
  ["cancelled", true],
] as const)("offers Delete task for a %s task: %s", async (status, offered) => {
  const task = aTask({ status })
  daemonFetch.mockImplementation(async () => jsonResponse([]))
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
  })
  await userEvent
    .setup({ delay: null })
    .click(await screen.findByRole("button", { name: "More task actions" }))
  await screen.findByRole("menuitem", { name: "Move to host" })
  expect(screen.queryByRole("menuitem", { name: "Delete task" }) !== null).toBe(offered)
})
