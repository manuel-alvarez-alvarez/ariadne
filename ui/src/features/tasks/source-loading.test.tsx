// @vitest-environment jsdom
import { screen } from "@testing-library/react"
import { expect, it } from "vitest"
import { qk, taskRow } from "@/api"
import { aTask } from "@/test/fixtures"
import { renderScreen } from "@/test/harness"
import { stubHosts } from "@/test/hosts"
import { TaskCard } from "./task-card"
import { TaskPanel } from "./task-panel"

it("shows a skeleton while the worker identity loads", () => {
  stubHosts({})
  const task = aTask({
    execution_context: {
      execution_owner: "worker",
      source_parent: null,
      source_daemon_id: "source",
      workflow: { name: "saved", steps: [] },
      revision: 1,
      authorized: true,
      authorized_revision: 1,
    },
  })
  renderScreen(<TaskCard host="local" task={taskRow(task)} steps={[]} />)
  expect(document.querySelector('[aria-label="Loading worker"][data-slot="skeleton"]')).toBeTruthy()
  expect(screen.queryByText("Unconfigured worker")).toBeNull()
})

it("shows a skeleton while the parent of a subtask loads", () => {
  stubHosts({})
  const task = aTask({ parent_id: "parent", parent_step: "deliver" })
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
  })
  expect(document.querySelector('[aria-label="Loading parent"][data-slot="skeleton"]')).toBeTruthy()
})

it("shows a skeleton while the source of a worker's copy loads", () => {
  stubHosts({})
  const task = aTask({
    parent_id: "parent",
    parent_step: "deliver",
    execution_context: {
      execution_owner: "worker",
      source_parent: null,
      source_daemon_id: "source",
      workflow: { name: "saved", steps: [] },
      revision: 1,
      authorized: true,
      authorized_revision: 1,
    },
  })
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
  })
  expect(screen.getByLabelText("Loading parent").getAttribute("data-slot")).toBe("skeleton")
  expect(screen.queryByText(/source.*unavailable/)).toBeNull()
})
