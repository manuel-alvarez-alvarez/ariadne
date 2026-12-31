// @vitest-environment jsdom
import { screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { expect, it } from "vitest"

import { qk } from "@/api"
import { aGoal, aSession, aSessionPage, aTaskPage, GOAL_ID } from "@/test/fixtures"
import { daemonFetch, jsonResponse, renderScreen } from "@/test/harness"
import { GoalPanel } from "./goal-panel"

it("shows the goal's state in the pane as a pill with its word", async () => {
  const goal = aGoal({ id: GOAL_ID, status: "active" })
  renderScreen(<GoalPanel host="local" goalId={goal.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.goals.detail("local", goal.id), goal),
  })

  const pill = await screen.findByText("Active")
  expect(pill.className).toContain("rounded-full")
  expect(screen.queryByRole("img", { name: "Active" })).toBeNull()
})

it("leads from planning to the plan document, and takes no task", async () => {
  const goal = aGoal({ id: GOAL_ID, status: "planning" })
  const session = aSession({ id: "orch", seat: "orchestrator", task_id: null })
  daemonFetch.mockImplementation(async (input) => {
    const { pathname } = new URL(typeof input === "string" ? input : (input as Request).url)
    if (pathname === "/v1/sessions") return jsonResponse(aSessionPage([session]))
    if (pathname === "/v1/attention") return jsonResponse({ items: [], complete: true })
    if (pathname === "/v1/tasks") return jsonResponse(aTaskPage([]))
    if (pathname === `/v1/goals/${GOAL_ID}`) return jsonResponse(goal)
    return jsonResponse([])
  })
  const { location } = renderScreen(
    <GoalPanel host="local" goalId={GOAL_ID} onClose={() => {}} />,
    { route: `/goals?goal=${GOAL_ID}` },
  )

  const plan = await screen.findByRole("button", { name: "Open plan" })
  expect(screen.queryByRole("button", { name: /new task|create task/i })).toBeNull()

  await userEvent.setup({ delay: null }).click(plan)

  const params = new URL(location.url, "http://ui").searchParams
  expect(params.get("goal")).toBe(GOAL_ID)
  expect(params.get("session")).toBe("orch")
  expect(params.get("tab")).toBe("plan")
})
