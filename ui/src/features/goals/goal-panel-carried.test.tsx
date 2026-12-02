// @vitest-environment jsdom

/**
 * A goal panel carried onto the sessions screen, where `?task=` is the list's
 * filter and not a panel.
 */

import { fireEvent, screen } from "@testing-library/react"
import { expect, it, vi } from "vitest"

import { qk } from "@/api"
import { aGoal, aTask } from "@/test/fixtures"
import { renderScreen } from "@/test/harness"

import { GoalPanel } from "./goal-panel"

// The dialog is not what is proven here, only where the task it creates opens.
vi.mock("@/features/tasks/task-form-dialog", () => ({
  CreateTaskDialog: ({ onCreated }: { onCreated: (task: { id: string }) => void }) => (
    <button type="button" onClick={() => onCreated(aTask({ id: "t9" }))}>
      Finish the new task
    </button>
  ),
}))

it("opens a task made in a goal panel on Sessions on the board, filtering nothing", () => {
  const goal = aGoal({ id: "g1", status: "active" })
  const { location } = renderScreen(
    <GoalPanel host="local" goalId={goal.id} onClose={() => {}} />,
    {
      route: "/sessions?panel_goal=g1",
      seed: (client) => client.setQueryData(qk.goals.detail("local", goal.id), goal),
    },
  )

  fireEvent.click(screen.getByRole("button", { name: "Finish the new task" }))

  expect(location.url).toBe("/goals?task=t9")
})
