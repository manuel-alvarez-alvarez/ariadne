// @vitest-environment jsdom
import { screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { expect, it } from "vitest"

import { type GoalDto, qk } from "@/api"
import { factLabels, factsOf, isWide } from "@/test/facts"
import {
  aGoal,
  aRepository,
  aSession,
  aSessionPage,
  aTask,
  aTaskPage,
  aTaskRow,
  GOAL_ID,
} from "@/test/fixtures"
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

it("shows task row activity and requests only flagged sessions for its task badges", async () => {
  const goal = aGoal({ id: GOAL_ID, status: "active" })
  const task = aTask({ id: "task", goal_id: goal.id, updated_at: "2026-03-01T10:00:00Z" })
  const at = "2026-03-01T10:04:00Z"
  const taskPage = aTaskPage([task], { tasks: [{ ...aTaskRow(task), last_activity_at: at }] })
  const session = aSession({
    id: "flagged",
    task_id: task.id,
    goal_id: goal.id,
    attention_reason: "waiting_permission",
  })
  const reads: URLSearchParams[] = []
  daemonFetch.mockImplementation(async (input) => {
    const url = new URL(input instanceof Request ? input.url : input)
    if (url.pathname === `/v1/goals/${GOAL_ID}`) return jsonResponse(goal)
    if (url.pathname === "/v1/tasks") return jsonResponse(taskPage)
    if (url.pathname === "/v1/sessions") {
      reads.push(url.searchParams)
      return jsonResponse(aSessionPage(url.searchParams.has("attention") ? [session] : []))
    }
    if (url.pathname === "/v1/attention") {
      return jsonResponse({
        complete: true,
        items: [
          {
            id: "permission",
            occurrence: "one",
            producer: "agent_request",
            reason: "unknown",
            summary: "Permission",
            required_action: "Open the session",
            since: at,
            affected: [{ kind: "session", id: session.id, label: session.id }],
            target: { kind: "console", session_id: session.id },
          },
        ],
      })
    }
    return jsonResponse([])
  })
  renderScreen(<GoalPanel host="local" goalId={goal.id} onClose={() => {}} />)

  const badge = await screen.findByText("Waiting for permission")
  const card = badge.closest("a")
  expect(card?.querySelector("time")?.getAttribute("datetime")).toBe(at)
  expect(reads.some((params) => params.get("attention") === "true")).toBe(true)
  expect(
    reads.every((params) => params.get("attention") === "true" || params.get("goal") === goal.id),
  ).toBe(true)
})

function openGoal(overrides: Partial<GoalDto>) {
  const goal = aGoal({ id: GOAL_ID, ...overrides })
  renderScreen(<GoalPanel host="local" goalId={goal.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.goals.detail("local", goal.id), goal),
  })
}

it("shows the repository of the goal on the full width", async () => {
  openGoal({
    effort: "high",
    issue_url: "https://github.com/acme/widgets/issues/12",
    repository: aRepository({ path: "/home/me/dev/ariadne", base_branch: "main" }),
  })
  await screen.findByText("Repository")

  expect(factLabels()).toEqual(["Orchestrator", "Tokens", "Issue", "Repository"])
  const facts = factsOf()
  expect(facts.get("Orchestrator")?.textContent).toBe("claude-agent-acp:claude-sonnet-5 @ high")
  // A count of zero is a value.
  expect(facts.get("Tokens")?.textContent).toContain("0 in")

  const issue = within(facts.get("Issue") as HTMLElement).getByRole("link", { name: "#12" })
  expect(issue.getAttribute("href")).toBe("https://github.com/acme/widgets/issues/12")
  expect(issue.className).toContain("hover:underline")

  const repositories = facts.get("Repository") as HTMLElement
  expect(isWide(repositories)).toBe(true)
  expect(within(repositories).getByText("ariadne").className).toContain("font-mono")
  expect(within(repositories).getByRole("button", { name: "Copy repository path" })).toBeTruthy()
  expect(within(repositories).getByRole("button", { name: "Copy base branch" })).toBeTruthy()
  expect(repositories.querySelector(".lucide-git-branch")).toBeTruthy()
})

const baseOf = async () => {
  await screen.findByText("Repository")
  const fact = factsOf().get("Repository") as HTMLElement
  return within(fact).getByRole("button", { name: "Copy base branch" }).parentElement?.textContent
}

it("shows the named base of the goal", async () => {
  openGoal({ base_branch: "feature/search", repository: aRepository({ base_branch: "main" }) })
  expect(await baseOf()).toBe("feature/search")
})

it("shows the repository base of a goal of an older host", async () => {
  openGoal({ base_branch: undefined, repository: aRepository({ base_branch: "trunk" }) })
  expect(await baseOf()).toBe("trunk")
})

it("shows a goal of an older host without its repository", async () => {
  openGoal({ orchestrated: false, repository: undefined })
  await screen.findByText("Tokens")

  expect(factLabels()).toEqual(["Tokens"])
  expect(screen.queryByText("No orchestrator")).toBeNull()
})

it.each([
  ["stub:model", false],
  ["claude-agent-acp:claude-sonnet-5-with-a-long-name", true],
])("shows the orchestrator pin %s on the full width: %s", async (model, wide) => {
  openGoal({ model })
  await screen.findByText("Orchestrator")

  expect(isWide(factsOf().get("Orchestrator"))).toBe(wide)
})
