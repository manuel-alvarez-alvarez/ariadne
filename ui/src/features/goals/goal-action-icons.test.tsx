// @vitest-environment jsdom

import { screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { expect, it } from "vitest"

import { qk } from "@/api"
import { SessionActions } from "@/features/sessions/session-actions"
import { TaskMenu } from "@/features/tasks/task-actions"
import { aGoal, aSession, aTaskRow } from "@/test/fixtures"
import { daemonFetch, jsonResponse, renderScreen } from "@/test/harness"
import { headerMenuItem } from "@/test/header-menu"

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

it("draws every action of an active goal in the menu, and none as an icon", async () => {
  renderScreen(<GoalActions host="local" goal={aGoal({ status: "active" })} onNewTask={() => {}} />)

  expect(screen.getAllByRole("button")).toHaveLength(1)
  expect(await menuItems("More goal actions")).toEqual(["New task", "Complete goal", "Cancel goal"])
})

it("draws Delete goal in the menu of a stopped goal", async () => {
  renderScreen(<GoalActions host="local" goal={aGoal({ status: "cancelled" })} />)

  expect(screen.queryByRole("button", { name: "Delete goal" })).toBeNull()
  expect(await menuItems("More goal actions")).toEqual(["Delete goal"])
})

it("opens the new task form from the menu of the goal panel, and gives the focus back to it", async () => {
  const goal = aGoal({ status: "active" })
  daemonFetch.mockImplementation(async () => jsonResponse([]))
  renderScreen(<GoalPanel host="local" goalId={goal.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.goals.detail("local", goal.id), goal),
  })
  const user = userEvent.setup({ delay: null })

  await user.click(await headerMenuItem("More goal actions", "New task"))
  const dialog = await screen.findByRole("dialog", { name: "New task" })
  // The closing menu still moves the focus, so an earlier Escape can miss the dialog.
  await waitFor(() => expect(dialog.contains(document.activeElement)).toBe(true))
  await user.keyboard("{Escape}")

  await waitFor(() =>
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "More goal actions" })),
  )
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

it.each([
  ["running", ["Open console", "Switch", "Collapse session facts", "Kill session"]],
  ["exited", ["Open console", "Switch", "Resume session", "Collapse session facts"]],
] as const)(
  "draws every action of a session that is %s in the menu, and none as an icon",
  async (status, items) => {
    renderScreen(<SessionActions host="local" session={aSession({ status })} />)

    expect(screen.getAllByRole("button")).toHaveLength(1)
    expect(await menuItems("More session actions")).toEqual(items)
  },
)
