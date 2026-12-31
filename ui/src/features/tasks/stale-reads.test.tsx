// @vitest-environment jsdom

/**
 * A refresh that fails with content cached keeps that content, empty lists
 * included, under one retryable "Could not refresh" warning (desktop-app).
 */

import { screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { beforeEach, expect, it } from "vitest"

import { qk } from "@/api"
import { DataTable } from "@/components/data-table"
import { GoalTasks } from "@/features/goals/goal-tasks"
import { stubEventSource } from "@/test/event-source"
import { aGoal, aTask, aTaskList, aTaskPage, GOAL_ID } from "@/test/fixtures"
import { daemonFetch, errorResponse, jsonResponse, renderScreen } from "@/test/harness"

import { taskListQueryOptions } from "./queries"
import { TaskPanel } from "./task-panel"

const TASK = aTask()

beforeEach(() => {
  stubEventSource()
})

function failEveryRead(): void {
  daemonFetch.mockImplementation(() =>
    Promise.resolve(errorResponse(503, "unavailable", "daemon is busy")),
  )
}

function answerEveryRead(body: unknown): void {
  daemonFetch.mockImplementation(() => Promise.resolve(jsonResponse(body)))
}

it("keeps an empty goal task list under the warning, and clears it on a successful retry", async () => {
  const user = userEvent.setup({ delay: null })
  const { queryClient } = renderScreen(<GoalTasks host="local" goalId={GOAL_ID} steps={[]} />, {
    seed: (client) =>
      client.setQueryData(
        taskListQueryOptions("local", { goal: GOAL_ID }).queryKey,
        aTaskList(aTaskPage([])),
      ),
  })
  await screen.findByText("No tasks yet")

  failEveryRead()
  await queryClient.refetchQueries({ queryKey: qk.tasks.lists("local") })
  await screen.findByText("Could not refresh tasks")
  expect(screen.getByText("No tasks yet")).toBeTruthy()

  answerEveryRead(aTaskPage([]))
  await user.click(screen.getByRole("button", { name: "Retry" }))
  await waitFor(() => expect(screen.queryByText("Could not refresh tasks")).toBeNull())
  expect(screen.getByText("No tasks yet")).toBeTruthy()
})

it("keeps the cached task and its empty history under warnings, and a retry clears them", async () => {
  const empty = "The task has not moved yet"
  const user = userEvent.setup({ delay: null })
  const goal = aGoal({ id: GOAL_ID })
  const { queryClient } = renderScreen(
    <TaskPanel host="local" taskId={TASK.id} onClose={() => {}} />,
    {
      route: "/goals?tab=history",
      seed: (client) => {
        client.setQueryData(qk.tasks.detail("local", TASK.id), TASK)
        client.setQueryData(qk.goals.detail("local", goal.id), goal)
        client.setQueryData(qk.tasks.transitions("local", TASK.id), [])
      },
    },
  )
  await screen.findByText(empty)

  failEveryRead()
  await queryClient.refetchQueries({ queryKey: qk.tasks.detail("local", TASK.id) })

  await screen.findByText("Could not refresh this task")
  await screen.findByText("Could not refresh history")
  expect(screen.getByText(empty)).toBeTruthy()
  expect(screen.queryByText(/Could not load/)).toBeNull()

  daemonFetch.mockImplementation((input: Request | string | URL) => {
    const url = new URL(input instanceof Request ? input.url : String(input))
    return Promise.resolve(jsonResponse(url.pathname === `/v1/tasks/${TASK.id}` ? TASK : []))
  })
  for (const retry of screen.getAllByRole("button", { name: "Retry" })) await user.click(retry)
  await waitFor(() => expect(screen.queryByText(/Could not refresh/)).toBeNull())
  expect(screen.getByText(empty)).toBeTruthy()
})

it("keeps cached table rows under the warning, and shows a load error with none", async () => {
  const query = (over: object) => ({
    data: ["alpha"] as string[] | undefined,
    isPending: false,
    isError: true,
    error: new Error("boom"),
    refetch: () => {},
    ...over,
  })
  const table = (q: ReturnType<typeof query>) => (
    <DataTable
      query={q}
      errorTitle="Could not load profiles"
      columns={[{ header: "Name" }]}
      empty="none"
      rowKey={(row) => row}
      renderRow={(row) => (
        <tr>
          <td>{row}</td>
        </tr>
      )}
    />
  )
  const view = renderScreen(table(query({})), { route: null })
  expect(screen.getByText("Could not refresh profiles")).toBeTruthy()
  expect(screen.getByText("alpha")).toBeTruthy()

  view.rerender(table(query({ data: [] })))
  expect(screen.getByText("Could not refresh profiles")).toBeTruthy()
  expect(screen.getByText("none")).toBeTruthy()

  view.rerender(table(query({ data: undefined })))
  expect(screen.getByText("Could not load profiles")).toBeTruthy()
  expect(screen.queryByText("Could not refresh profiles")).toBeNull()

  view.rerender(table(query({ isError: false, error: null })))
  expect(screen.queryByText("Could not refresh profiles")).toBeNull()
  expect(screen.getByText("alpha")).toBeTruthy()
})
