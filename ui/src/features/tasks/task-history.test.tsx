// @vitest-environment jsdom

import { screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { beforeEach, expect, it } from "vitest"

import { type GoalDto, qk, type TaskTransitionDto } from "@/api"
import { stubEventSource } from "@/test/event-source"
import { aGoal, aStep, aTask, GOAL_ID } from "@/test/fixtures"
import { daemonFetch, jsonResponse, renderScreen } from "@/test/harness"

import { TaskPanel } from "./task-panel"

const TASK = aTask()

function aTransition(overrides: Partial<TaskTransitionDto> = {}): TaskTransitionDto {
  return {
    id: "01JTRANSITION000000000001",
    actor: "agent",
    from_status: "ready",
    to_status: "in_progress",
    reason: null,
    created_at: "2026-01-01T00:00:00Z",
    ...overrides,
  }
}

function stubTransitions(transitions: TaskTransitionDto[]): void {
  daemonFetch.mockImplementation((input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(input, init)
    if (
      request.method === "GET" &&
      new URL(request.url).pathname === `/v1/tasks/${TASK.id}/transitions`
    ) {
      return Promise.resolve(jsonResponse(transitions))
    }
    return new Promise(() => {})
  })
}

function renderHistory(steps: GoalDto["steps"] = []): void {
  const goal = aGoal({ id: GOAL_ID, steps })
  renderScreen(<TaskPanel host="local" taskId={TASK.id} onClose={() => {}} />, {
    route: "/goals?tab=history",
    seed: (client) => {
      client.setQueryData(qk.tasks.detail("local", TASK.id), TASK)
      client.setQueryData(qk.goals.detail("local", goal.id), goal)
    },
  })
}

beforeEach(() => stubEventSource())

it("renders a transition's reason as Markdown", async () => {
  stubTransitions([
    aTransition({
      reason: "Changes requested:\n\n- run `cargo fmt`\n- see [the guide](https://example.com)",
    }),
  ])

  renderHistory()

  const code = await screen.findByText("cargo fmt")
  expect(code.tagName).toBe("CODE")
  expect(code.closest("li")?.parentElement?.tagName).toBe("UL")
  const link = screen.getByRole("link", { name: "the guide" })
  expect(link.getAttribute("href")).toBe("https://example.com")
  expect(link.getAttribute("target")).toBe("_blank")
  expect(screen.queryByText(/`cargo fmt`/)).toBeNull()
})

it("lists the most recent transition first", async () => {
  stubTransitions([
    aTransition({
      id: "01JTRANSITION000000000001",
      from_status: "pending",
      to_status: "ready",
      reason: "first move",
      created_at: "2026-01-01T00:00:00Z",
    }),
    aTransition({
      id: "01JTRANSITION000000000002",
      from_status: "ready",
      to_status: "in_progress",
      reason: "second move",
      created_at: "2026-01-02T00:00:00Z",
    }),
    aTransition({
      id: "01JTRANSITION000000000003",
      from_status: "in_progress",
      to_status: "done",
      reason: "third move",
      created_at: "2026-01-03T00:00:00Z",
    }),
  ])

  renderHistory()

  await screen.findByText("third move")
  const reasons = screen.getAllByText(/^(first|second|third) move$/).map((node) => node.textContent)
  expect(reasons).toEqual(["third move", "second move", "first move"])
})

const STEPS: GoalDto["steps"] = [
  aStep({
    id: "develop",
    title: "Develop",
    description: "Build the task.",
    skills: ["coding"],
    ranks: ["balanced"],
  }),
  aStep({
    id: "review",
    title: "Review",
    description: "Judge the change.",
    skills: ["code-review"],
    ranks: ["balanced"],
  }),
]

it("folds an older report of several lines to its first line, and opens it on a click", async () => {
  stubTransitions([
    aTransition({
      id: "01JTRANSITION000000000001",
      reason: "fail at abc1234\n## Findings\n- older detail",
      created_at: "2026-01-01T00:00:00Z",
    }),
    aTransition({
      id: "01JTRANSITION000000000002",
      reason: "Commit def5678 fixes the findings.\n\n- newest detail",
      created_at: "2026-01-02T00:00:00Z",
    }),
  ])

  renderHistory()

  expect(await screen.findByText("newest detail")).toBeTruthy()
  expect(screen.getByText("fail at abc1234")).toBeTruthy()
  expect(screen.queryByText("older detail")).toBeNull()
  expect(screen.queryByRole("heading", { name: "Findings" })).toBeNull()

  const toggle = screen.getByRole("button", { name: "Show the full report" })
  expect(toggle.getAttribute("aria-expanded")).toBe("false")
  await userEvent.setup({ delay: null }).click(toggle)

  expect(screen.getByText("older detail")).toBeTruthy()
  expect(screen.getByRole("heading", { name: "Findings" })).toBeTruthy()
  expect(toggle.textContent).toBe("Hide the full report")
  expect(toggle.getAttribute("aria-expanded")).toBe("true")
})

it("names the new status of a task that changes status inside one column", async () => {
  stubTransitions([
    aTransition({
      from_status: "in_progress",
      to_status: "finished",
      from_step: "review",
      to_step: "review",
      reason: "landed",
    }),
  ])

  renderHistory(STEPS)

  const row = (await screen.findByText("landed")).closest("li")
  if (!row) throw new Error("each transition is a list item")
  expect(within(row).getByText("Review")).toBeTruthy()
  expect(within(row).getByText("Finished")).toBeTruthy()
})

it("marks a move back to an earlier column as sent back, and a move forward as not", async () => {
  stubTransitions([
    aTransition({
      id: "01JTRANSITION000000000001",
      from_status: "in_progress",
      to_status: "in_progress",
      from_step: "develop",
      to_step: "review",
      reason: "submitted for review",
      created_at: "2026-01-01T00:00:00Z",
    }),
    aTransition({
      id: "01JTRANSITION000000000002",
      from_status: "in_progress",
      to_status: "in_progress",
      from_step: "review",
      to_step: "develop",
      reason: "changes asked for",
      created_at: "2026-01-02T00:00:00Z",
    }),
  ])

  renderHistory(STEPS)

  const back = (await screen.findByText("changes asked for")).closest("li")
  const forward = screen.getByText("submitted for review").closest("li")
  if (!back || !forward) throw new Error("each transition is a list item")
  expect(within(back).getByText("Sent back")).toBeTruthy()
  expect(within(forward).queryByText("Sent back")).toBeNull()
})
