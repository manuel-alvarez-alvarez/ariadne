// @vitest-environment jsdom
import { fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, expect, it, vi } from "vitest"

import type { TaskDto } from "@/api"
import {
  aGoal,
  aModel,
  anEffort,
  aParallelStep,
  aRepository,
  aSkill,
  aStep,
  aTask,
} from "@/test/fixtures"
import { daemonFetch, jsonResponse, renderScreen } from "@/test/harness"
import { forgetHosts, LOCAL, stubHosts } from "@/test/hosts"
import { pagedTasks } from "@/test/paged-tasks"
import type { SubtaskPlace } from "./subtasks"
import { CreateSubtaskDialog, CreateTaskDialog, EditTaskDialog } from "./task-form-dialog"

afterEach(() => forgetHosts())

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

/**
 * A task in progress on its fan-out step `plan`, and that step. Each subtask of
 * it runs Build and Test, and Fix in the session of Build.
 */
function aPlace(overrides: Partial<TaskDto> = {}): SubtaskPlace {
  const step = aStep({
    id: "plan",
    title: "Plan",
    skills: ["orchestration"],
    subflow: [
      aStep({ id: "build", title: "Build", skills: ["coding"] }),
      aStep({ id: "test", title: "Test", skills: ["testing"] }),
      aStep({ id: "fix", title: "Fix", session: "build" }),
    ],
  })
  const task = aTask({
    id: "01JPARENT0000000000000001",
    goal_id: null,
    title: "Ship the widget",
    status: "in_progress",
    step: "plan",
    steps: [aStep({ id: "specify", title: "Specify" }), step],
    agents: [],
    subtasks: [{ step: "plan", all: 0, done: 0, failed: 0 }],
    ...overrides,
  })
  return { task, step }
}

/** The lists that the form reads, each empty. */
const EMPTY = {
  "/v1/models": [],
  "/v1/skills": [],
  "/v1/acp-agents": [],
  "/v1/repositories": [],
}

it("staffs the steps of the subflow", async () => {
  const model = aModel({
    id: "codex-acp:gpt-5.5",
    agent_id: "codex-acp",
    efforts: [anEffort({ id: "high", default: true })],
  })
  const place = aPlace()
  const created = aTask({
    id: "01JSUBTASK000000000000001",
    goal_id: null,
    parent_id: place.task.id,
    parent_step: "plan",
    title: "Build the parser",
  })
  const seen = stubHosts(
    {
      local: {
        ...EMPTY,
        "/v1/models": [model],
        "/v1/tasks": (_url: URL, request: Request) =>
          request.method === "POST" ? jsonResponse(created, 201) : jsonResponse({ ...pageOf([]) }),
      },
    },
    [LOCAL],
  )
  const onCreated = vi.fn()
  const user = userEvent.setup({ delay: null })
  renderScreen(
    <CreateSubtaskDialog
      host="local"
      parent={place}
      open
      onOpenChange={vi.fn()}
      onCreated={onCreated}
    />,
  )

  // One row for each step of the subflow that has an agent of its own, with
  // the skills of the step, and none for a step of the parent.
  const skills = (label: string) => (screen.getByLabelText(label) as HTMLInputElement).value
  expect(await screen.findByRole("heading", { name: "New subtask" })).toBeTruthy()
  expect(skills("Build skills")).toBe("coding")
  expect(skills("Test skills")).toBe("testing")
  expect(screen.getByText("Worked by the agent of Build.")).toBeTruthy()
  expect(screen.queryByLabelText("Fix skills")).toBeNull()
  expect(screen.queryByLabelText("Plan skills")).toBeNull()
  expect(screen.queryByLabelText("Specify skills")).toBeNull()

  for (const step of ["Build", "Test"]) {
    fireEvent.click(screen.getByRole("button", { name: `${step} runs on` }))
    fireEvent.click(
      within(await screen.findByRole("listbox", { name: "Models" })).getByText(model.id),
    )
    fireEvent.click(within(screen.getByRole("listbox", { name: "Efforts" })).getByText("high"))
    await waitFor(() => expect(screen.queryByRole("listbox", { name: "Efforts" })).toBeNull())
  }
  fireEvent.change(screen.getByLabelText("Title"), { target: { value: "Build the parser" } })
  await user.click(screen.getByRole("button", { name: "Create subtask" }))

  await waitFor(() => expect(onCreated).toHaveBeenCalledWith(created))
  const posts = seen.filter((one) => one.method === "POST")
  expect(posts.map((one) => one.url.pathname)).toEqual(["/v1/tasks"])
  // The parent gives the repository, the workflow, the base and the host.
  expect(JSON.parse(posts[0]?.body ?? "")).toEqual({
    title: "Build the parser",
    description: "",
    parent_id: place.task.id,
    parent_step: "plan",
    depends_on: [],
    agents: [
      { step: "build", skills: ["coding"], model: "codex-acp:gpt-5.5", effort: "high" },
      { step: "test", skills: ["testing"], model: "codex-acp:gpt-5.5", effort: "high" },
    ],
  })
})

/** One page of `GET /v1/tasks` with these tasks. */
function pageOf(tasks: TaskDto[]) {
  return { tasks, daemon_id: "", next_cursor: null, total: tasks.length }
}

it("shows the refusal of the daemon when the parent left its fan-out step", async () => {
  const model = aModel({ id: "codex-acp:gpt-5.5", agent_id: "codex-acp" })
  const place = aPlace()
  const single = {
    ...place,
    step: { ...place.step, subflow: [aStep({ id: "build", title: "Build" })] },
  }
  stubHosts(
    {
      local: {
        ...EMPTY,
        "/v1/models": [model],
        "/v1/tasks": (_url: URL, request: Request) =>
          request.method === "POST"
            ? new Response(
                JSON.stringify({
                  error: { code: "conflict", message: "the task is on the step verify" },
                }),
                { status: 409, headers: { "content-type": "application/json" } },
              )
            : jsonResponse(pageOf([])),
      },
    },
    [LOCAL],
  )
  const onOpenChange = vi.fn()
  renderScreen(
    <CreateSubtaskDialog host="local" parent={single} open onOpenChange={onOpenChange} />,
  )

  fireEvent.click(await screen.findByRole("button", { name: "Build runs on" }))
  fireEvent.click(
    within(await screen.findByRole("listbox", { name: "Models" })).getByText(model.id),
  )
  fireEvent.change(screen.getByLabelText("Title"), { target: { value: "Build the parser" } })
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "Create subtask" }).hasAttribute("disabled")).toBe(
      false,
    ),
  )
  await userEvent
    .setup({ delay: null })
    .click(screen.getByRole("button", { name: "Create subtask" }))

  expect(await screen.findByText("Could not create subtask")).toBeTruthy()
  expect(screen.getByText(/the task is on the step verify/)).toBeTruthy()
  expect(onOpenChange).not.toHaveBeenCalledWith(false)
})

it("shows the repository of the parent of a new subtask, and allows no change", async () => {
  const repository = aRepository({ id: "first", path: "/first" })
  const other = aRepository({ id: "second", path: "/second" })
  stubHosts(
    {
      local: {
        ...EMPTY,
        "/v1/repositories": [other, repository],
        "/v1/tasks": pageOf([]),
      },
    },
    [LOCAL],
  )
  renderScreen(
    <CreateSubtaskDialog
      host="local"
      parent={aPlace({ repo_id: repository.id })}
      open
      onOpenChange={vi.fn()}
    />,
  )

  expect(screen.getByLabelText("Loading repository").getAttribute("data-slot")).toBe("skeleton")
  const picker = await screen.findByRole("combobox", { name: "Repository" })
  expect(picker.hasAttribute("disabled")).toBe(true)
  expect(screen.getByText("/first")).toBeTruthy()
  expect(screen.queryByText("/second")).toBeNull()
})

it("offers the subtasks of every page as dependencies of a new subtask", async () => {
  const place = aPlace()
  // Five subtasks of the parent and one of another task, on a daemon that
  // gives two rows a page: three pages.
  const subtasks = [1, 2, 3, 4, 5].map((number) =>
    aTask({
      id: `subtask-${number}`,
      goal_id: null,
      parent_id: place.task.id,
      parent_step: "plan",
      title: `Subtask ${number}`,
    }),
  )
  const stranger = aTask({ id: "subtask-9", goal_id: null, parent_id: "other", title: "Stranger" })
  const seen = stubHosts({ local: { ...EMPTY, ...pagedTasks([...subtasks, stranger], 2) } }, [
    LOCAL,
  ])
  renderScreen(<CreateSubtaskDialog host="local" parent={place} open onOpenChange={vi.fn()} />)

  const add = await screen.findByRole("button", { name: "Add dependency" })
  const reads = () => seen.filter((one) => one.method === "GET" && one.url.pathname === "/v1/tasks")
  await waitFor(() =>
    expect(reads().map((one) => one.url.searchParams.get("cursor"))).toEqual([
      null,
      "subtask-4",
      "subtask-2",
    ]),
  )
  expect(reads().map((one) => one.url.searchParams.get("parent"))).toEqual(
    Array(3).fill(place.task.id),
  )

  fireEvent.click(add)
  await userEvent
    .setup({ delay: null })
    .click(screen.getByRole("combobox", { name: "Dependency 1" }))
  // By the name: the skills field of an agent row has a list of options too.
  const offered = await screen.findAllByRole("option", { name: /^Subtask / })
  expect(screen.queryByRole("option", { name: "Stranger" })).toBeNull()
  expect(offered.map((option) => option.textContent)).toEqual([
    "Subtask 5",
    "Subtask 4",
    "Subtask 3",
    "Subtask 2",
    "Subtask 1",
  ])
})

it("has a row for each member of a parallel step, and saves each one", async () => {
  const agent = (step: string, skills: string[]) => ({
    id: `agent-${step}`,
    step,
    skills,
    model: "codex-acp:gpt-5.5",
  })
  const task = aTask({
    goal_id: null,
    title: "Check the parser",
    status: "pending",
    step: null,
    steps: [aStep({ id: "build", title: "Build" }), aParallelStep(["Code", "Security"])],
    agents: [
      agent("build", ["coding"]),
      agent("code", ["code-review"]),
      agent("security", ["security-review"]),
    ],
  })
  const seen = stubHosts(
    { local: { ...EMPTY, "/v1/tasks": pageOf([]), [`/v1/tasks/${task.id}`]: task } },
    [LOCAL],
  )
  renderScreen(<EditTaskDialog host="local" taskId={task.id} open onOpenChange={vi.fn()} />)

  const skills = await screen.findAllByLabelText<HTMLInputElement>(/ skills$/)
  expect(skills.map((field) => [field.getAttribute("aria-label"), field.value])).toEqual([
    ["Build skills", "coding"],
    ["Code skills", "code-review"],
    ["Security skills", "security-review"],
  ])
  // The parallel step has no agent of its own.
  expect(screen.queryByRole("button", { name: "Checks runs on" })).toBeNull()

  fireEvent.change(screen.getByLabelText("Title"), { target: { value: "Check the lexer" } })
  fireEvent.click(screen.getByRole("button", { name: "Save changes" }))
  await waitFor(() => expect(seen.some((one) => one.method === "PATCH")).toBe(true))
  const body = JSON.parse(seen.find((one) => one.method === "PATCH")?.body ?? "")
  expect(body.agents.map((one: { step: string }) => one.step)).toEqual([
    "build",
    "code",
    "security",
  ])
})
