// @vitest-environment jsdom
import { screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { expect, it, vi } from "vitest"

import { aGoal, aModel, anEffort, aRepository, aSkill, aStep } from "@/test/fixtures"
import { daemonFetch, jsonResponse, renderScreen } from "@/test/harness"
import { CreateTaskDialog } from "./task-form-dialog"

it("renders one staffing row for each workflow column", async () => {
  daemonFetch.mockImplementation(async (input) => {
    const request = input instanceof Request ? input : new Request(String(input))
    const path = new URL(request.url).pathname
    if (path === "/v1/skills" || path === "/v1/models" || path === "/v1/tasks")
      return jsonResponse([])
    return new Response("not found", { status: 404 })
  })
  const goal = aGoal({
    steps: [
      aStep({ id: "build", title: "Build", description: "", skills: ["coding"], ranks: [] }),
      aStep({ id: "test", title: "Test", description: "", skills: ["testing"], ranks: [] }),
    ],
  })
  renderScreen(<CreateTaskDialog host="local" goal={goal} open onOpenChange={vi.fn()} />)
  expect(await screen.findByText("Build")).toBeTruthy()
  expect(screen.getByText("Test")).toBeTruthy()
  expect(screen.queryByText("Author skills")).toBeNull()
  expect(screen.queryByText("Reviewers")).toBeNull()
})

it("offers orchestration in the skill box of a fan-out step alone", async () => {
  daemonFetch.mockImplementation(async (input) => {
    const request = input instanceof Request ? input : new Request(String(input))
    const path = new URL(request.url).pathname
    if (path === "/v1/skills")
      return jsonResponse([
        aSkill({ name: "coding", seat: "task" }),
        aSkill({ name: "orchestration", seat: "orchestrator" }),
      ])
    if (path === "/v1/models" || path === "/v1/tasks") return jsonResponse([])
    return new Response("not found", { status: 404 })
  })
  const goal = aGoal({
    steps: [
      aStep({ id: "specify", title: "Specify" }),
      aStep({ id: "implement", title: "Implement", subflow: [aStep()] }),
    ],
  })
  renderScreen(<CreateTaskDialog host="local" goal={goal} open onOpenChange={vi.fn()} />)

  const offered = (label: string) =>
    [...((screen.getByLabelText(label) as HTMLInputElement).list?.options ?? [])].map(
      (option) => option.value,
    )
  await waitFor(() => expect(offered("Implement skills")).toEqual(["coding", "orchestration"]))
  expect(offered("Specify skills")).toEqual(["coding"])
})

it("pins a column's model and effort through the three-column picker", async () => {
  const model = aModel({
    id: "codex-acp:gpt-5.5",
    agent_id: "codex-acp",
    efforts: [anEffort({ id: "high", default: true })],
  })
  daemonFetch.mockImplementation(async (input) => {
    const request = input instanceof Request ? input : new Request(String(input))
    const path = new URL(request.url).pathname
    if (path === "/v1/models") return jsonResponse([model])
    if (path === "/v1/skills" || path === "/v1/tasks" || path === "/v1/acp-agents")
      return jsonResponse([])
    return new Response("not found", { status: 404 })
  })
  const goal = aGoal({
    steps: [aStep({ id: "build", title: "Build", description: "", skills: ["coding"], ranks: [] })],
  })
  const user = userEvent.setup({ delay: null })
  renderScreen(<CreateTaskDialog host="local" goal={goal} open onOpenChange={vi.fn()} />)

  const trigger = await screen.findByRole("button", { name: "Build runs on" })
  await user.click(trigger)
  await user.click(
    within(await screen.findByRole("listbox", { name: "Models" })).getByText(model.id),
  )
  await user.click(within(screen.getByRole("listbox", { name: "Efforts" })).getByText("high"))

  await waitFor(() => expect(screen.queryByRole("listbox", { name: "Efforts" })).toBeNull())
  expect(trigger.textContent).toContain("gpt-5.5 · high")
  expect(screen.getByRole("dialog")).toBeDefined()
})

it("shows the sole repository and names agents that need models", async () => {
  daemonFetch.mockImplementation(async () => jsonResponse([]))
  const goal = aGoal({
    repository: aRepository(),
    steps: [aStep({ id: "build", title: "Build", description: "", skills: [], ranks: [] })],
  })
  renderScreen(<CreateTaskDialog host="local" goal={goal} open onOpenChange={vi.fn()} />)
  expect(await screen.findByRole("combobox", { name: "Repository" })).toBeTruthy()
  expect(screen.getByText("Choose a model for Build.")).toBeTruthy()
  expect(screen.getByRole("button", { name: "Create task" }).hasAttribute("disabled")).toBe(true)
})

it("shows the repository of the goal, and allows no change", async () => {
  daemonFetch.mockImplementation(async () => jsonResponse([]))
  const repository = aRepository({ id: "first", path: "/first" })
  const goal = aGoal({ repository })
  renderScreen(<CreateTaskDialog host="local" goal={goal} open onOpenChange={vi.fn()} />)
  const picker = await screen.findByRole("combobox", { name: "Repository" })
  expect(picker.hasAttribute("disabled")).toBe(true)
  expect(screen.getByText(repository.path)).toBeTruthy()
})

it("shows no inputs for a column with session, and names the column whose agent works it", async () => {
  daemonFetch.mockImplementation(async () => jsonResponse([]))
  const goal = aGoal({
    steps: [
      aStep({ id: "build", title: "Build", description: "", skills: ["coding"], ranks: [] }),
      aStep({ id: "fix", title: "Fix", description: "", skills: [], ranks: [], session: "build" }),
    ],
  })
  renderScreen(<CreateTaskDialog host="local" goal={goal} open onOpenChange={vi.fn()} />)
  expect(await screen.findByText("Worked by the agent of Build.")).toBeTruthy()
  expect(screen.getByRole("button", { name: "Build runs on" })).toBeTruthy()
  expect(screen.queryByRole("button", { name: "Fix runs on" })).toBeNull()
  expect(screen.queryByLabelText("Fix skills")).toBeNull()
})
