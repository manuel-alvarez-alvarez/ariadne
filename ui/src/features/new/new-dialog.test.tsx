// @vitest-environment jsdom

/**
 * The New dialog as a form: its kinds, what each kind shows and sends, what
 * stops a create, and its keys.
 */

import { fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { beforeEach, expect, it } from "vitest"

import {
  aGoal,
  aModel,
  anEffort,
  aParallelStep,
  aRepository,
  aSkill,
  aStep,
  aTask,
  aWorkflow,
} from "@/test/fixtures"
import { errorResponse, jsonResponse } from "@/test/harness"
import { BOX, LOCAL, type SeenRequest, stubHosts } from "@/test/hosts"
import {
  choose,
  closed,
  describeWork,
  dialog,
  forgetChoices,
  openNewDialog,
  pickModel,
  pickRepository,
  shown,
  submit,
} from "@/test/new-dialog-kit"

const REPO = aRepository({ path: "/work/ariadne", default_workflow: "build-test" })
const WORKFLOW = aWorkflow({
  name: "build-test",
  steps: [
    aStep({ id: "build", title: "Build", description: "", skills: ["coding"], ranks: [] }),
    aStep({ id: "test", title: "Test", description: "", skills: ["testing"], ranks: [] }),
    aStep({ id: "fix", title: "Fix", description: "", skills: [], ranks: [], session: "build" }),
  ],
})
const MODEL = aModel({
  id: "codex-acp:gpt-5.5",
  agent_id: "codex-acp",
  efforts: [anEffort({ id: "low" }), anEffort({ id: "high", default: true })],
})

const refuse = () => errorResponse(409, "conflict", "host lacks repository acme/ariadne")
const created = (row: unknown) => (_url: URL, request: Request) =>
  request.method === "POST" ? jsonResponse(row, 201) : undefined

function stubDaemon(answers: Record<string, unknown> = {}) {
  return stubHosts(
    {
      local: {
        "/v1/repositories": [REPO, aRepository({ id: "other", path: "/work/website" })],
        "/v1/workflows": [WORKFLOW],
        "/v1/models": [MODEL],
        "/v1/skills": [aSkill({ name: "coding", seat: "task" })],
        "/v1/acp-agents": [],
        "/v1/goals": created(aGoal()),
        "/v1/tasks": created(aTask({ goal_id: null })),
        ...answers,
      },
    },
    [LOCAL, BOX],
  )
}

const posted = (seen: SeenRequest[]) => seen.filter((one) => one.method === "POST")
const sent = (seen: SeenRequest[]) => JSON.parse(posted(seen)[0]?.body ?? "null")
const settings = () =>
  [...document.querySelectorAll('[data-slot="new-settings"] label')].map((one) => one.textContent)

beforeEach(forgetChoices)

it("has a switch of the three kinds, no title field, and the focus in the description", async () => {
  stubDaemon()
  openNewDialog()

  const box = await dialog("goal")
  const kinds = within(box).getByRole("tablist", { name: "What to start" })
  expect(
    within(kinds)
      .getAllByRole("tab")
      .map((tab) => tab.getAttribute("aria-label")),
  ).toEqual(["Session", "Task", "Goal"])
  expect(within(box).queryByRole("textbox", { name: "Title" })).toBeNull()
  await waitFor(() =>
    expect(document.activeElement).toBe(within(box).getByRole("textbox", { name: "Description" })),
  )
})

it("offers orchestration in the skill box of a fan-out step alone", async () => {
  stubDaemon({
    "/v1/workflows": [
      aWorkflow({
        name: "fan-out",
        steps: [
          aStep({ id: "specify", title: "Specify" }),
          aStep({ id: "implement", title: "Implement", subflow: [aStep()] }),
        ],
      }),
    ],
    "/v1/skills": [
      aSkill({ name: "coding", seat: "task" }),
      aSkill({ name: "orchestration", seat: "orchestrator" }),
    ],
  })
  openNewDialog({ kind: "task" })
  await choose("Workflow", "fan-out")

  const offered = async (label: string) =>
    [...((await screen.findByLabelText<HTMLInputElement>(label)).list?.options ?? [])].map(
      (option) => option.value,
    )
  expect(await offered("Implement skills")).toEqual(["coding", "orchestration"])
  expect(await offered("Specify skills")).toEqual(["coding"])
})

it("shows the settings of each kind in its row", async () => {
  stubDaemon()
  openNewDialog({ kind: "session" })
  await dialog("session")
  expect(settings()).toEqual(["Repository", "Model", "Host"])

  fireEvent.click(screen.getByRole("tab", { name: "Task" }))
  await dialog("task")
  expect(settings()).toEqual(["Repository", "Workflow", "Host"])

  fireEvent.click(screen.getByRole("tab", { name: "Goal" }))
  await dialog("goal")
  expect(settings()).toEqual(["Repository", "Workflow", "Model", "Host"])
})

it("staffs a task with no workflow with one agent, and one agent for each column of a workflow", async () => {
  stubDaemon()
  openNewDialog({ kind: "task" })

  expect(await shown("combobox", "Workflow")).toContain("No workflow")
  expect(await screen.findByRole("button", { name: "Agent runs on" })).toBeTruthy()
  expect(screen.getAllByRole("button", { name: /runs on$/ })).toHaveLength(1)

  await choose("Workflow", "build-test")
  expect(await screen.findByRole("button", { name: "Build runs on" })).toBeTruthy()
  expect(screen.getByRole("button", { name: "Test runs on" })).toBeTruthy()
  expect(screen.getAllByRole("button", { name: /runs on$/ })).toHaveLength(2)
  expect(screen.getByText("Worked by the agent of Build.")).toBeTruthy()
})

it("creates a session as a task with no goal, no workflow and no skills", async () => {
  const seen = stubDaemon()
  openNewDialog({ kind: "session" })
  await pickRepository(/^\/work\/ariadne/)
  await pickModel(MODEL.id, "high")
  describeWork("Look at the logs")
  submit("session")

  await waitFor(() => expect(posted(seen)).toHaveLength(1))
  await closed()
  expect(posted(seen)[0]?.url.pathname).toBe("/v1/tasks")
  expect(sent(seen)).toEqual({
    description: "Look at the logs",
    repo_id: REPO.id,
    agents: [{ skills: [], model: MODEL.id, effort: "high" }],
  })
})

it("creates a task with an agent for each column that has its own", async () => {
  const seen = stubDaemon()
  openNewDialog({ kind: "task" })
  await pickRepository(/^\/work\/ariadne/)
  await choose("Workflow", "build-test")
  await pickModel(MODEL.id, "low", "Build runs on")
  await pickModel(MODEL.id, undefined, "Test runs on")
  describeWork("Fix the typo")
  submit("task")

  await waitFor(() => expect(posted(seen)).toHaveLength(1))
  await closed()
  expect(sent(seen)).toEqual({
    description: "Fix the typo",
    repo_id: REPO.id,
    workflow: "build-test",
    agents: [
      { step: "build", skills: ["coding"], model: MODEL.id, effort: "low" },
      { step: "test", skills: ["testing"], model: MODEL.id },
    ],
  })
})

it("takes one repository for a goal, and sends its id", async () => {
  const seen = stubDaemon()
  openNewDialog({ kind: "goal" })
  await pickRepository(/work\/ariadne/)
  await pickRepository(/work\/website/)
  expect(screen.queryByTitle("/work/ariadne")).toBeNull()
  expect(screen.getByTitle("/work/website")).toBeTruthy()
  await pickModel(MODEL.id)
  describeWork("Ship it")
  submit("goal")
  await waitFor(() => expect(posted(seen)).toHaveLength(1))
  expect(sent(seen)).toMatchObject({ repository_id: "other" })
})

it("creates a goal with the repository's default workflow, and no title", async () => {
  const seen = stubDaemon()
  openNewDialog({ kind: "goal" })
  await pickRepository(/^\/work\/ariadne/)
  await waitFor(async () => expect(await shown("combobox", "Workflow")).toContain("build-test"))
  await pickModel(MODEL.id)
  describeWork("Ship it")
  submit("goal")

  await waitFor(() => expect(posted(seen)).toHaveLength(1))
  await closed()
  expect(posted(seen)[0]?.url.pathname).toBe("/v1/goals")
  expect(sent(seen)).toEqual({
    description: "Ship it",
    model: MODEL.id,
    repository_id: REPO.id,
    workflow: "build-test",
  })
})

it("names each required setting with no value, and creates nothing", async () => {
  const seen = stubDaemon()
  const user = userEvent.setup({ delay: null })
  openNewDialog({ kind: "session" })
  const create = await screen.findByRole("button", { name: "Create session" })
  await screen.findByText("Write a description. Pick a repository. Choose a model.")
  expect((create as HTMLButtonElement).disabled).toBe(true)

  await user.type(screen.getByRole("textbox", { name: "Description" }), "Look")
  await user.keyboard("{Meta>}{Enter}{/Meta}")
  expect(screen.getByText("Pick a repository. Choose a model.")).toBeTruthy()

  fireEvent.click(screen.getByRole("tab", { name: "Task" }))
  await choose("Workflow", "build-test")
  expect(await screen.findByText(/Choose a model for Build and Test\.$/)).toBeTruthy()
  expect(posted(seen)).toEqual([])
})

it.each([
  ["session", "/v1/tasks"],
  ["goal", "/v1/goals"],
] as const)("keeps a refused %s open with all its values", async (kind, path) => {
  stubDaemon({
    [path]: (_url: URL, one: Request) => (one.method === "POST" ? refuse() : undefined),
  })
  openNewDialog({ kind })
  await pickRepository(/^\/work\/ariadne/)
  await pickModel(MODEL.id, "high")
  describeWork("Far work")
  submit(kind)

  expect(await screen.findByText(/host lacks repository acme\/ariadne/)).toBeTruthy()
  const box = await dialog(kind)
  expect(within(box).getByRole("textbox", { name: "Description" })).toHaveProperty(
    "value",
    "Far work",
  )
  expect(within(box).getByTitle("/work/ariadne")).toBeTruthy()
  expect(await shown("button", "Model")).toContain("gpt-5.5 · high")
  // The next edit takes the refusal down.
  describeWork("Far work, again")
  expect(screen.queryByText(/host lacks repository/)).toBeNull()
})

it("picks the kind with Cmd or Ctrl and a digit, from the description and from a picker", async () => {
  stubDaemon()
  const user = userEvent.setup({ delay: null })
  openNewDialog({ kind: "goal" })
  await dialog("goal")
  await user.click(screen.getByRole("textbox", { name: "Description" }))
  await user.keyboard("{Meta>}1{/Meta}")
  await dialog("session")
  await user.keyboard("{Control>}2{/Control}")
  await dialog("task")

  await user.click(await screen.findByRole("button", { name: "Agent runs on" }))
  await user.click(await screen.findByRole("searchbox", { name: "Search models" }))
  await user.keyboard("{Meta>}3{/Meta}")
  await dialog("goal")
})

it("leaves the kind alone while it asks about a draft", async () => {
  stubDaemon()
  const user = userEvent.setup({ delay: null })
  openNewDialog({ kind: "goal" })
  await dialog("goal")
  await user.type(screen.getByRole("textbox", { name: "Description" }), "Draft")
  await user.keyboard("{Escape}")
  await screen.findByRole("dialog", { name: "Discard changes?" })
  await user.keyboard("{Meta>}1{/Meta}")
  await user.click(screen.getByRole("button", { name: "Keep editing" }))
  expect(await dialog("goal")).toBeTruthy()
})

it("creates with Cmd+Enter", async () => {
  const seen = stubDaemon()
  const user = userEvent.setup({ delay: null })
  openNewDialog({ kind: "session" })
  await pickRepository(/^\/work\/ariadne/)
  await pickModel(MODEL.id)
  await user.type(screen.getByRole("textbox", { name: "Description" }), "Go")
  await user.keyboard("{Meta>}{Enter}{/Meta}")
  await waitFor(() => expect(posted(seen)).toHaveLength(1))
  await closed()
})

it("picks the one repository of a task by search", async () => {
  stubDaemon()
  const user = userEvent.setup({ delay: null })
  openNewDialog({ kind: "task" })

  const field = await screen.findByRole("combobox", { name: "Repository" })
  expect(field.textContent).toContain("Select a repository…")
  await user.click(field)
  await user.type(await screen.findByPlaceholderText("Search repositories…"), "website")
  expect(screen.queryByRole("option", { name: /^\/work\/ariadne/ })).toBeNull()
  await user.click(screen.getByRole("option", { name: /^\/work\/website/ }))

  // One pick closes the search and leaves the folder in the field.
  expect(screen.queryByPlaceholderText("Search repositories…")).toBeNull()
  expect(screen.getByTitle("/work/website").textContent).toBe("website")
})

it("says a list that did not load, and reads it again", async () => {
  let answers = 0
  stubDaemon({
    "/v1/models": () =>
      ++answers === 1 ? errorResponse(500, "boom", "no catalog") : jsonResponse([MODEL]),
  })
  openNewDialog({ kind: "session" })

  expect(await screen.findByText(/no catalog/)).toBeTruthy()
  fireEvent.click(screen.getByRole("button", { name: /retry/i }))
  await pickModel(MODEL.id)
  expect(screen.queryByText(/no catalog/)).toBeNull()
})

const baseField = () => screen.getByRole("textbox", { name: "Base branch" })
const typeBase = (value: string) => fireEvent.change(baseField(), { target: { value } })

/** A dialog on `kind` with each setting and a description. */
async function filled(kind: "task" | "goal") {
  openNewDialog({ kind })
  await pickRepository(/^\/work\/ariadne/)
  if (kind === "goal") await pickModel(MODEL.id)
  else await pickModel(MODEL.id, undefined, "Agent runs on")
  describeWork("Ship it")
}

it.each([
  ["goal", "/v1/goals", "feature/search"],
  ["task", "/v1/tasks", "release/2.1"],
] as const)("sends the base of a goal and of a task: %s", async (kind, path, base) => {
  const seen = stubDaemon()
  await filled(kind)
  typeBase(base)
  submit(kind)

  await waitFor(() => expect(posted(seen)).toHaveLength(1))
  await closed()
  expect(posted(seen)[0]?.url.pathname).toBe(path)
  expect(sent(seen).base_branch).toBe(base)
})

it("has no base field on Session", async () => {
  const seen = stubDaemon()
  await filled("goal")
  typeBase("feature/search")
  fireEvent.click(screen.getByRole("tab", { name: "Session" }))
  await dialog("session")
  expect(screen.queryByRole("textbox", { name: "Base branch" })).toBeNull()
  submit("session")

  await waitFor(() => expect(posted(seen)).toHaveLength(1))
  expect(sent(seen)).not.toHaveProperty("base_branch")
})

it.each(["", "   "])("sends no base for an empty field: %j", async (text) => {
  const seen = stubDaemon()
  await filled("goal")
  typeBase("x")
  typeBase(text)
  submit("goal")

  await waitFor(() => expect(posted(seen)).toHaveLength(1))
  expect(sent(seen)).not.toHaveProperty("base_branch")
})

it("trims the base", async () => {
  const seen = stubDaemon()
  await filled("goal")
  typeBase(" feature/search ")
  submit("goal")

  await waitFor(() => expect(posted(seen)).toHaveLength(1))
  expect(sent(seen).base_branch).toBe("feature/search")
})

it("shows the base of the picked repository as the placeholder", async () => {
  stubDaemon({
    "/v1/repositories": [REPO, aRepository({ id: "t", path: "/work/trunk", base_branch: "trunk" })],
  })
  openNewDialog({ kind: "goal" })
  await dialog("goal")
  expect(baseField().getAttribute("placeholder") ?? "").toBe("")
  await pickRepository(/^\/work\/ariadne/)
  expect(baseField().getAttribute("placeholder")).toBe("main")
  await pickRepository(/work\/trunk/)
  expect(baseField().getAttribute("placeholder")).toBe("trunk")
})

it("keeps the base through a change of repository, host and kind", async () => {
  stubDaemon()
  openNewDialog({ kind: "goal" })
  await pickRepository(/^\/work\/ariadne/)
  typeBase("feature/search")

  await pickRepository(/work\/website/)
  expect(baseField()).toHaveProperty("value", "feature/search")
  await choose("Host", /box/)
  expect(baseField()).toHaveProperty("value", "feature/search")
  fireEvent.click(screen.getByRole("tab", { name: "Task" }))
  await dialog("task")
  expect(baseField()).toHaveProperty("value", "feature/search")
})

it("shows the reason of a refused base and keeps the text", async () => {
  stubDaemon({
    "/v1/goals": (_url: URL, one: Request) =>
      one.method === "POST"
        ? errorResponse(400, "bad_request", "main~1 is no branch name")
        : undefined,
  })
  await filled("goal")
  typeBase("main~1")
  submit("goal")

  expect(await screen.findByText(/main~1 is no branch name/)).toBeTruthy()
  expect(baseField()).toHaveProperty("value", "main~1")
})

it("has a row for each member of a parallel step and for each step of an include", async () => {
  const seen = stubDaemon({
    "/v1/workflows": [
      WORKFLOW,
      aWorkflow({
        name: "checked",
        steps: [
          aParallelStep(["Code", "Security"]),
          { form: "include", workflow: "build-test" },
          aStep({ id: "land", title: "Land" }),
        ],
      }),
    ],
  })
  openNewDialog({ kind: "task" })
  await pickRepository(/^\/work\/ariadne/)
  await choose("Workflow", "checked")

  await screen.findByRole("button", { name: "Code runs on" })
  const rows = screen.getAllByRole("button", { name: / runs on$/ })
  const titles = ["Code", "Security", "Build", "Test", "Land"]
  expect(rows.map((row) => row.getAttribute("aria-label"))).toEqual(
    titles.map((title) => `${title} runs on`),
  )
  // The include has the steps of its workflow, the shared one too.
  expect(screen.getByText("Worked by the agent of Build.")).toBeTruthy()

  for (const title of titles) await pickModel(MODEL.id, undefined, `${title} runs on`)
  describeWork("Check the typo")
  submit("task")
  await waitFor(() => expect(posted(seen)).toHaveLength(1))
  await closed()
  expect(sent(seen).workflow).toBe("checked")
  expect(sent(seen).agents.map(({ step }: { step: string }) => step)).toEqual([
    "code",
    "security",
    "build",
    "test",
    "land",
  ])
})
