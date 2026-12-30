// @vitest-environment jsdom

import { screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { expect, it } from "vitest"

import { qk } from "@/api"
import { SessionActions } from "@/features/sessions/session-actions"
import { TaskMenu } from "@/features/tasks/task-actions"
import { aGoal, aSession, aTaskRow } from "@/test/fixtures"
import { daemonFetch, jsonResponse, renderScreen } from "@/test/harness"

import { GoalActions } from "./goal-actions"
import { GoalPanel } from "./goal-panel"
import { GoalTasks } from "./goal-tasks"

function iconOnly(name: string) {
  const button = screen.getByRole("button", { name })
  expect(button.textContent).toBe("")
  expect(button.querySelector("svg")).not.toBeNull()
}

async function menuItems(menu: string) {
  iconOnly(menu)
  await userEvent.setup({ delay: null }).click(screen.getByRole("button", { name: menu }))
  return (await screen.findAllByRole("menuitem")).map((item) => item.getAttribute("aria-label"))
}

it("draws Complete goal as an icon and Cancel goal in the menu of an active goal", async () => {
  renderScreen(<GoalActions host="local" goal={aGoal({ status: "active" })} />)

  iconOnly("Complete goal")
  expect(screen.queryByRole("button", { name: "Cancel goal" })).toBeNull()
  expect(await menuItems("More goal actions")).toEqual(["Cancel goal"])
})

it("draws Delete goal in the menu of a stopped goal", async () => {
  renderScreen(<GoalActions host="local" goal={aGoal({ status: "cancelled" })} />)

  expect(screen.queryByRole("button", { name: "Delete goal" })).toBeNull()
  expect(await menuItems("More goal actions")).toEqual(["Delete goal"])
})

it("draws New task as an icon-only button in the goal panel header", async () => {
  const goal = aGoal({ status: "active" })
  daemonFetch.mockImplementation(async () => jsonResponse([]))
  renderScreen(<GoalPanel host="local" goalId={goal.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.goals.detail("local", goal.id), goal),
  })

  await screen.findByRole("button", { name: "New task" })
  iconOnly("New task")
})

it("draws New task as an icon-only button in the empty task list", async () => {
  daemonFetch.mockImplementation(async () => jsonResponse([]))
  renderScreen(<GoalTasks host="local" goalId={aGoal().id} steps={[]} onNewTask={() => {}} />)

  await screen.findByRole("button", { name: "New task" })
  iconOnly("New task")
})

it("draws More task actions as an icon-only button", () => {
  renderScreen(<TaskMenu host="local" task={aTaskRow({ status: "ready" })} />)

  iconOnly("More task actions")
})

it("draws Resume session as an icon-only button on a session that ended", () => {
  renderScreen(<SessionActions host="local" session={aSession({ status: "exited" })} />)

  iconOnly("Resume session")
  expect(screen.queryByRole("button", { name: "Kill session" })).toBeNull()
})
