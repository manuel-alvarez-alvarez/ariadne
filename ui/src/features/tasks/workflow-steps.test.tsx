// @vitest-environment jsdom

import { screen, within } from "@testing-library/react"
import { expect, it } from "vitest"

import { aParallelStep, aStep, aTask } from "@/test/fixtures"
import { renderScreen } from "@/test/harness"
import { WorkflowSteps } from "./workflow-steps"

const STEPS = [
  aStep({
    id: "build",
    title: "Build",
    description: "Build the change.",
    skills: ["coding"],
    ranks: [],
  }),
  aStep({
    id: "test",
    title: "Test",
    description: "Test the change.",
    skills: ["testing"],
    ranks: [],
  }),
]

it("draws every column on the track with its agent's skills, model and session under it", () => {
  const task = aTask({
    status: "in_progress",
    step: "build",
    agents: [
      { id: "agent-build", step: "build", skills: ["coding"], model: "codex-acp:o3" },
      {
        id: "agent-test",
        step: "test",
        skills: ["testing"],
        model: "codex-acp:o4",
        session_id: "01JSESSION000000000000001",
      },
    ],
  })
  renderScreen(<WorkflowSteps task={task} steps={STEPS} />)
  const [build, test] = screen.getAllByRole("listitem")
  if (!build || !test) throw new Error("expected two columns")
  expect(build.getAttribute("aria-current")).toBe("step")
  expect(within(build).getByText("Build")).toBeTruthy()
  expect(within(build).getByText("coding")).toBeTruthy()
  expect(within(build).getByTitle("codex-acp:o3")).toBeTruthy()
  expect(within(build).queryByRole("link", { name: /session/ })).toBeNull()
  expect(test.getAttribute("aria-current")).toBeNull()
  expect(within(test).getByText("Test")).toBeTruthy()
  expect(within(test).getByText("testing")).toBeTruthy()
  expect(within(test).getByTitle("codex-acp:o4")).toBeTruthy()
  expect(within(test).getByRole("link", { name: /session/ })).toBeTruthy()
  // The description belongs to the workflow document, not this track.
  expect(screen.queryByText("Build the change.")).toBeNull()
  expect(screen.queryByText("Test the change.")).toBeNull()
})

it("marks every column pending for a task that has not started, in the pending colour", () => {
  const task = aTask({ status: "pending", step: null, agents: [] })
  renderScreen(<WorkflowSteps task={task} steps={STEPS} />)
  const columns = screen.getAllByRole("listitem")
  expect(columns).toHaveLength(2)
  for (const column of columns) {
    expect(column.getAttribute("data-step-state")).toBe("ahead")
    expect(within(column).getByText("Pending")).toBeTruthy()
    expect(within(column).getByText("none staffed")).toBeTruthy()
  }
})

it("marks the columns behind the current one done, and the rest ahead, in their own colours", () => {
  const task = aTask({
    status: "in_progress",
    step: "test",
    agents: [
      { id: "agent-build", step: "build", skills: ["coding"], model: "codex-acp:o3" },
      { id: "agent-test", step: "test", skills: ["testing"], model: "codex-acp:o3" },
    ],
  })
  renderScreen(<WorkflowSteps task={task} steps={STEPS} />)
  const [build, test] = screen.getAllByRole("listitem")
  if (!build || !test) throw new Error("expected two columns")
  expect(build.getAttribute("data-step-state")).toBe("done")
  expect(within(build).getByText("Done")).toBeTruthy()
  expect(test.getAttribute("data-step-state")).toBe("current")
  expect(within(test).getByText("Current")).toBeTruthy()
})

it("marks every column done for a finished task, in the completion colour", () => {
  const task = aTask({
    status: "finished",
    step: "test",
    agents: [
      { id: "agent-build", step: "build", skills: ["coding"], model: "codex-acp:o3" },
      { id: "agent-test", step: "test", skills: ["testing"], model: "codex-acp:o3" },
    ],
  })
  renderScreen(<WorkflowSteps task={task} steps={STEPS} />)
  for (const column of screen.getAllByRole("listitem")) {
    expect(column.getAttribute("data-step-state")).toBe("done")
    expect(within(column).getByText("Done")).toBeTruthy()
  }
})

it("shows the shared agent and its session on a column that names another column's session", () => {
  const steps = [
    ...STEPS,
    aStep({ id: "fix", title: "Fix", description: "", skills: [], ranks: [], session: "build" }),
  ]
  const task = aTask({
    status: "in_progress",
    step: "fix",
    agents: [
      {
        id: "agent-build",
        step: "build",
        skills: ["coding"],
        model: "codex-acp:o3",
        session_id: "01JSESSION000000000000009",
      },
      { id: "agent-test", step: "test", skills: ["testing"], model: "codex-acp:o4" },
    ],
  })
  renderScreen(<WorkflowSteps task={task} steps={steps} />)
  const fix = screen.getAllByRole("listitem")[2]
  if (!fix) throw new Error("expected three columns")
  expect(within(fix).getByText("shares Build")).toBeTruthy()
  expect(within(fix).getByTitle("codex-acp:o3")).toBeTruthy()
  expect(within(fix).getByRole("link", { name: /session/ })).toBeTruthy()
  expect(within(fix).queryByText("none staffed")).toBeNull()
})

/** A task on a parallel step of three members: one done, one that works, one failed. */
const PARALLEL = [
  aStep({ id: "build", title: "Build" }),
  aParallelStep(["Code", "Security", "Docs"]),
  aStep({ id: "land", title: "Land" }),
]
const onParallel = () =>
  aTask({
    status: "in_progress",
    step: "checks",
    members: [
      { id: "code", title: "Code", status: "completed", report: "No defect." },
      { id: "security", title: "Security", status: "running", report: null },
      { id: "docs", title: "Docs", status: "failed", report: "The manual has no page." },
    ],
    agents: [
      {
        id: "agent-code",
        step: "code",
        skills: ["code-review"],
        model: "codex-acp:o3",
        effort: "high",
        session_id: "01JSESSION00000000000CODE",
      },
      {
        id: "agent-security",
        step: "security",
        skills: ["security-review"],
        model: "codex-acp:o4",
        session_id: "01JSESSION000000000000SEC",
      },
    ],
  })

it("shows each member with its session", () => {
  renderScreen(<WorkflowSteps task={onParallel()} steps={PARALLEL} />)

  // One node for the step, which holds a row for each member.
  const track = screen.getByRole("list", { name: "Workflow steps" })
  expect([...track.children].map((node) => node.getAttribute("data-step-state"))).toEqual([
    "done",
    "current",
    "ahead",
  ])
  const rows = within(screen.getByRole("list", { name: "Members of Checks" })).getAllByRole(
    "listitem",
  )
  expect(rows.map((row) => row.getAttribute("data-member-state"))).toEqual([
    "done",
    "current",
    "failed",
  ])
  const [code, security, docs] = rows as [HTMLElement, HTMLElement, HTMLElement]
  expect(within(code).getByText("Done")).toBeTruthy()
  expect(within(code).getByText("code-review")).toBeTruthy()
  expect(within(code).getByTitle(/codex-acp:o3/)).toBeTruthy()
  expect(code.textContent).toContain("high")
  expect(
    within(code)
      .getByRole("link", { name: /session/ })
      .getAttribute("href"),
  ).toContain("01JSESSION00000000000CODE")
  expect(security.getAttribute("aria-current")).toBe("step")
  expect(within(security).getByText("security-review")).toBeTruthy()
  expect(
    within(security)
      .getByRole("link", { name: /session/ })
      .getAttribute("href"),
  ).toContain("01JSESSION000000000000SEC")
  // A member with no agent says so, and the failed one alone shows its report.
  expect(within(docs).getByText("none staffed")).toBeTruthy()
  expect(within(docs).getByText("Failed")).toBeTruthy()
  expect(within(docs).getByText("The manual has no page.")).toBeTruthy()
  expect(screen.queryByText("No defect.")).toBeNull()
})

it("gives the members of a step the task has left the state of the step", () => {
  const task = { ...onParallel(), step: "land", members: [] }
  renderScreen(<WorkflowSteps task={task} steps={PARALLEL} />)
  const rows = within(screen.getByRole("list", { name: "Members of Checks" })).getAllByRole(
    "listitem",
  )
  expect(rows.map((row) => row.getAttribute("data-member-state"))).toEqual(["done", "done", "done"])
})
