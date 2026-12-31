// @vitest-environment jsdom
import { screen, within } from "@testing-library/react"
import { expect, it } from "vitest"

import { type GoalDto, qk } from "@/api"
import { factLabels, factsOf, isWide } from "@/test/facts"
import { aGoal, aRepository, GOAL_ID } from "@/test/fixtures"
import { renderScreen } from "@/test/harness"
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

function openGoal(overrides: Partial<GoalDto>) {
  const goal = aGoal({ id: GOAL_ID, ...overrides })
  renderScreen(<GoalPanel host="local" goalId={goal.id} onClose={() => {}} />, {
    seed: (client) => client.setQueryData(qk.goals.detail("local", goal.id), goal),
  })
}

it("lists the facts of the goal, with a short issue link and each repository on the full width", async () => {
  openGoal({
    effort: "high",
    issue_url: "https://github.com/acme/widgets/issues/12",
    repos: [aRepository({ path: "/home/me/dev/ariadne", base_branch: "main" })],
  })
  await screen.findByText("Repositories")

  expect(factLabels()).toEqual(["Orchestrator", "Tokens", "Issue", "Repositories"])
  const facts = factsOf()
  expect(facts.get("Orchestrator")?.textContent).toBe("claude-agent-acp:claude-sonnet-5 @ high")
  // A count of zero is a value.
  expect(facts.get("Tokens")?.textContent).toContain("0 in")

  const issue = within(facts.get("Issue") as HTMLElement).getByRole("link", { name: "#12" })
  expect(issue.getAttribute("href")).toBe("https://github.com/acme/widgets/issues/12")
  expect(issue.className).toContain("hover:underline")

  const repositories = facts.get("Repositories") as HTMLElement
  expect(isWide(repositories)).toBe(true)
  expect(within(repositories).getByText("ariadne").className).toContain("font-mono")
  expect(within(repositories).getByRole("button", { name: "Copy repository path" })).toBeTruthy()
  expect(within(repositories).getByRole("button", { name: "Copy base branch" })).toBeTruthy()
  expect(repositories.querySelector(".lucide-git-branch")).toBeTruthy()
})

it("shows no goal fact that has no value", async () => {
  openGoal({ orchestrated: false })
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
