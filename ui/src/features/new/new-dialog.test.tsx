// @vitest-environment jsdom

/**
 * The New dialog as a form: its one set of settings, what it shows and sends,
 * what stops a create, its keys, and the panel that opens after it.
 */

import { fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { beforeEach, expect, it } from "vitest"

import {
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
  openAgain,
  openNewDialog,
  pickModel,
  pickRepository,
  shown,
  submit,
} from "@/test/new-dialog-kit"

const REPO = aRepository({ path: "/work/ariadne", default_workflow: "build-test" })
const OTHER = aRepository({ id: "other", path: "/work/website", default_workflow: "quick" })
const WORKFLOW = aWorkflow({
  name: "build-test",
  description: "Build it, then test it.",
  steps: [
    aStep({ id: "build", title: "Build", skills: ["coding"] }),
    aStep({ id: "test", title: "Test", skills: ["testing"] }),
    aStep({ id: "fix", title: "Fix", session: "build" }),
  ],
})
/** A workflow of the user with one step, and no description. */
const QUICK = aWorkflow({
  name: "quick",
  description: null,
  steps: [aStep({ id: "work", title: "Work" })],
})
const MODEL = aModel({
  id: "codex-acp:gpt-5.5",
  agent_id: "codex-acp",
  rank: "flagship",
  efforts: [anEffort({ id: "low" }), anEffort({ id: "high", default: true })],
})

const refuse = (status: number, reason: string) => (_url: URL, request: Request) =>
  request.method === "POST" ? errorResponse(status, "refused", reason) : undefined

function stubDaemon(answers: Record<string, unknown> = {}) {
  return stubHosts(
    {
      local: {
        "/v1/repositories": [REPO, OTHER],
        "/v1/workflows": [WORKFLOW, QUICK],
        "/v1/models": [MODEL],
        "/v1/skills": ["coding", "testing"].map((name) => aSkill({ name, seat: "task" })),
        "/v1/acp-agents": [],
        "/v1/tasks": (_url: URL, request: Request) =>
          request.method === "POST"
            ? jsonResponse(aTask({ id: "t-new", goal_id: null }), 201)
            : undefined,
        ...answers,
      },
    },
    [LOCAL, BOX],
  )
}

const posted = (seen: SeenRequest[]) => seen.filter((one) => one.method === "POST")
const sent = (seen: SeenRequest[]) => JSON.parse(posted(seen)[0]?.body ?? "null")
const rows = () =>
  screen
    .getAllByRole("button", { name: / runs on$/ })
    .map((row) => row.getAttribute("aria-label")?.replace(/ runs on$/, ""))

beforeEach(forgetChoices)

it("has one form and no kinds", async () => {
  stubDaemon()
  openNewDialog()

  const box = await dialog()
  expect(within(box).queryByRole("tablist", { name: "What to start" })).toBeNull()
  expect(
    [...box.querySelectorAll('[data-slot="new-settings"] label')].map((one) => one.textContent),
  ).toEqual(["Repository", "Workflow", "Host"])
  for (const name of ["Title", "Landing", "Model", "Depends on"])
    expect(within(box).queryByLabelText(name)).toBeNull()
  await waitFor(() =>
    expect(document.activeElement).toBe(within(box).getByRole("textbox", { name: "Description" })),
  )
})

it("shows the description of each workflow", async () => {
  stubDaemon({
    "/v1/workflows": [
      WORKFLOW,
      QUICK,
      aWorkflow({
        name: "wrapped",
        description: "All of it.",
        steps: [{ form: "include", workflow: "build-test" }, aStep({ id: "land", title: "Land" })],
      }),
      aWorkflow({
        name: "broken",
        steps: [],
        invalid: { line: 3, message: "a step needs a title" },
      }),
    ],
  })
  const user = userEvent.setup({ delay: null })
  openNewDialog()
  await user.click(await screen.findByRole("combobox", { name: "Workflow" }))

  const options = await screen.findAllByRole("option")
  const lines = (option: HTMLElement) =>
    [...option.querySelectorAll("[data-slot=option-label], .text-xs")].map((one) => one.textContent)
  // No entry stands for no workflow, or for a default.
  expect(options.map(lines)).toEqual([
    ["build-test", "Build it, then test it.", "Build · Test · Fix"],
    ["quick", "Work"],
    ["wrapped", "All of it.", "Build · Test · Fix · Land"],
    ["broken", "Line 3: a step needs a title"],
  ])
  expect(options.map((one) => one.getAttribute("aria-disabled") === "true")).toEqual([
    false,
    false,
    false,
    true,
  ])
})

it("starts on the default workflow of the repository, also after a create on another one", async () => {
  const seen = stubDaemon()
  openNewDialog()
  expect(await shown("combobox", "Workflow")).toContain("Pick a workflow")
  await pickRepository(/^\/work\/ariadne/)
  expect(await shown("combobox", "Workflow")).toContain("build-test")
  await pickRepository(/^\/work\/website/)
  expect(await shown("combobox", "Workflow")).toContain("quick")
  await pickRepository(/^\/work\/ariadne/)

  await choose("Workflow", /^quick/)
  await pickModel("Work", MODEL.id)
  describeWork("Look")
  submit()
  await closed()
  expect(sent(seen).workflow).toBe("quick")

  openAgain()
  expect(await screen.findByTitle("/work/ariadne")).toBeTruthy()
  expect(await shown("combobox", "Workflow")).toContain("build-test")
})

it("shows a row for each step with an agent", async () => {
  const seen = stubDaemon({
    "/v1/workflows": [
      WORKFLOW,
      QUICK,
      aWorkflow({
        name: "checked",
        steps: [
          aParallelStep(["Code", "Security"]),
          { form: "include", workflow: "build-test" },
          aStep({
            id: "implement",
            title: "Implement",
            subflow: [aStep({ id: "inner", title: "Inner" })],
          }),
        ],
      }),
    ],
  })
  openNewDialog()
  await pickRepository(/^\/work\/ariadne/)
  await choose("Workflow", /^checked/)

  await screen.findByRole("button", { name: "Code runs on" })
  const titles = ["Code", "Security", "Build", "Test", "Implement"]
  expect(rows()).toEqual(titles)
  // The shared step says whose agent works it. The subflow has no row.
  expect(screen.getByText("Worked by the agent of Build.")).toBeTruthy()
  expect(await shown("button", "Build runs on")).toBe("Choose a model")
  expect(screen.getByRole("combobox", { name: "Build skills" })).toHaveProperty("value", "coding")

  await pickModel("Code", MODEL.id, "low")
  fireEvent.click(screen.getByRole("button", { name: "Use for all steps: the model of Code" }))
  describeWork("Check the typo")
  submit()
  await closed()
  expect(sent(seen).workflow).toBe("checked")
  expect(sent(seen).agents).toEqual(
    [
      ["code", ["code-review"]],
      ["security", ["code-review"]],
      ["build", ["coding"]],
      ["test", ["testing"]],
      ["implement", []],
    ].map(([step, skills]) => ({ step, skills, model: MODEL.id, effort: "low" })),
  )
})

it("copies a model to the steps that permit its rank", async () => {
  const user = userEvent.setup({ delay: null })
  stubDaemon({
    "/v1/workflows": [
      aWorkflow({
        name: "build-test",
        steps: [
          aStep({ id: "build", title: "Build", ranks: ["flagship"] }),
          aStep({ id: "test", title: "Test", ranks: ["balanced"] }),
          aStep({ id: "check", title: "Check", ranks: ["balanced", "flagship"] }),
          aStep({ id: "land", title: "Land", ranks: ["fast"] }),
        ],
      }),
    ],
  })
  openNewDialog()
  await pickRepository(/^\/work\/ariadne/)
  await screen.findByRole("button", { name: "Build runs on" })
  // A row with no model has nothing to copy.
  expect(screen.queryByRole("button", { name: /^Use for all steps/ })).toBeNull()

  await pickModel("Build", MODEL.id, "high")
  await user.click(screen.getByRole("button", { name: "Use for all steps: the model of Build" }))
  expect(await shown("button", "Check runs on")).toContain("gpt-5.5 · high")
  expect(await shown("button", "Test runs on")).toBe("Choose a model")
  expect(await shown("button", "Land runs on")).toBe("Choose a model")
  expect(
    screen.getByText(/is not permitted for Test and Land\. The model there did not change\./),
  ).toBeTruthy()

  // The note is about that copy alone.
  await pickModel("Test", MODEL.id)
  expect(screen.queryByText(/is not permitted for/)).toBeNull()
})

it("offers orchestration in the skill box of a fan-out step alone", async () => {
  stubDaemon({
    "/v1/workflows": [
      aWorkflow({
        name: "build-test",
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
  openNewDialog()
  await pickRepository(/^\/work\/ariadne/)

  const offered = async (label: string) =>
    [...((await screen.findByLabelText<HTMLInputElement>(label)).list?.options ?? [])].map(
      (option) => option.value,
    )
  expect(await offered("Implement skills")).toEqual(["coding", "orchestration"])
  expect(await offered("Specify skills")).toEqual(["coding"])
})

it("creates a job for one agent on a workflow of one step", async () => {
  const seen = stubDaemon()
  openNewDialog()
  await pickRepository(/^\/work\/website/)
  await pickModel("Work", MODEL.id)
  describeWork("Look at the logs")
  submit()

  await closed()
  expect(posted(seen)[0]?.url.pathname).toBe("/v1/tasks")
  expect(sent(seen)).toEqual({
    description: "Look at the logs",
    repo_id: "other",
    workflow: "quick",
    agents: [{ step: "work", skills: [], model: MODEL.id }],
  })
})

it("opens the panel of the new task", async () => {
  stubDaemon()
  const { location } = openNewDialog({}, "/skills")
  await pickRepository(/^\/work\/website/)
  await pickModel("Work", MODEL.id)
  describeWork("Go")
  submit()
  await waitFor(() => expect(location.url).toBe("/skills?task=t-new"))
  expect(screen.queryByRole("dialog")).toBeNull()
})

it("names each required setting with no value, and creates nothing", async () => {
  const seen = stubDaemon()
  const user = userEvent.setup({ delay: null })
  openNewDialog()
  const create = await screen.findByRole("button", { name: "Create task" })
  await screen.findByText("Write a description. Pick a repository.")
  expect((create as HTMLButtonElement).disabled).toBe(true)

  await user.type(screen.getByRole("textbox", { name: "Description" }), "Look")
  await user.keyboard("{Meta>}{Enter}{/Meta}")
  expect(screen.getByText("Pick a repository.")).toBeTruthy()

  await pickRepository(/^\/work\/ariadne/)
  expect(await screen.findByText("Choose a model for Build and Test.")).toBeTruthy()
  await pickModel("Build", MODEL.id)
  expect(screen.getByText("Choose a model for Test.")).toBeTruthy()
  await user.click(screen.getByRole("textbox", { name: "Description" }))
  await user.keyboard("{Meta>}{Enter}{/Meta}")
  expect(posted(seen)).toEqual([])
})

it.each([
  [undefined, "Pick a workflow."],
  ["retired", "There is no workflow retired. Pick another."],
  ["broken", "The document of broken is not valid. Pick another workflow."],
])("asks for a workflow where the default of the repository is %j", async (name, problem) => {
  stubDaemon({
    "/v1/repositories": [aRepository({ path: "/work/ariadne", default_workflow: name })],
    "/v1/workflows": [
      QUICK,
      aWorkflow({ name: "broken", steps: [], invalid: { line: 1, message: "no steps" } }),
    ],
  })
  openNewDialog()
  await pickRepository(/^\/work\/ariadne/)
  describeWork("Go")
  expect(await screen.findByText(problem)).toBeTruthy()
  await choose("Workflow", /^quick/)
  expect(await screen.findByText("Choose a model for Work.")).toBeTruthy()
})

/** A dialog on `build-test` with each setting and a description. */
async function filled() {
  openNewDialog()
  await pickRepository(/^\/work\/ariadne/)
  await pickModel("Build", MODEL.id, "high")
  await pickModel("Test", MODEL.id)
  describeWork("Ship it")
}
const baseField = () => screen.getByRole("textbox", { name: "Base branch" })
const typeBase = (value: string) => fireEvent.change(baseField(), { target: { value } })

it("keeps a refused task open with all its values", async () => {
  stubDaemon({ "/v1/tasks": refuse(409, "host lacks repository acme/ariadne") })
  await filled()
  submit()

  expect(await screen.findByText(/host lacks repository acme\/ariadne/)).toBeTruthy()
  const box = await dialog()
  expect(within(box).getByRole("textbox", { name: "Description" })).toHaveProperty(
    "value",
    "Ship it",
  )
  expect(within(box).getByTitle("/work/ariadne")).toBeTruthy()
  expect(await shown("combobox", "Workflow")).toContain("build-test")
  expect(await shown("button", "Build runs on")).toContain("gpt-5.5 · high")
  // The next edit takes the refusal down.
  describeWork("Ship it, again")
  expect(screen.queryByText(/host lacks repository/)).toBeNull()
})

it("creates with Cmd+Enter", async () => {
  const seen = stubDaemon()
  const user = userEvent.setup({ delay: null })
  await filled()
  await user.type(screen.getByRole("textbox", { name: "Description" }), ".")
  await user.keyboard("{Meta>}{Enter}{/Meta}")
  await closed()
  expect(posted(seen)).toHaveLength(1)
})

it("picks the one repository of a task by search", async () => {
  stubDaemon()
  const user = userEvent.setup({ delay: null })
  openNewDialog()

  const field = await screen.findByRole("combobox", { name: "Repository" })
  expect(field.textContent).toContain("Select a repository…")
  await user.click(field)
  await user.type(await screen.findByPlaceholderText("Search repositories…"), "website")
  expect(screen.queryByRole("option", { name: /^\/work\/ariadne/ })).toBeNull()
  await user.click(screen.getByRole("option", { name: /^\/work\/website/ }))

  // One pick closes the search and leaves the folder in the field.
  expect(screen.queryByPlaceholderText("Search repositories…")).toBeNull()
  expect(screen.getByTitle("/work/website").textContent).toBe("website")
  await pickRepository(/^\/work\/ariadne/)
  expect(screen.queryByTitle("/work/website")).toBeNull()
})

it("says a list that did not load, and reads it again", async () => {
  let answers = 0
  stubDaemon({
    "/v1/models": () =>
      ++answers === 1 ? errorResponse(500, "boom", "no catalog") : jsonResponse([MODEL]),
  })
  openNewDialog()

  expect(await screen.findByText(/no catalog/)).toBeTruthy()
  fireEvent.click(screen.getByRole("button", { name: /retry/i }))
  await pickRepository(/^\/work\/ariadne/)
  await pickModel("Build", MODEL.id)
  expect(screen.queryByText(/no catalog/)).toBeNull()
})

it("sends the base, trimmed", async () => {
  const seen = stubDaemon()
  await filled()
  typeBase(" release/2.1 ")
  submit()
  await closed()
  expect(sent(seen).base_branch).toBe("release/2.1")
})

it.each(["", "   "])("sends no base for an empty field: %j", async (text) => {
  const seen = stubDaemon()
  await filled()
  typeBase("x")
  typeBase(text)
  submit()
  await closed()
  expect(sent(seen)).not.toHaveProperty("base_branch")
})

it("shows the base of the picked repository as the placeholder", async () => {
  stubDaemon({
    "/v1/repositories": [REPO, aRepository({ id: "t", path: "/work/trunk", base_branch: "trunk" })],
  })
  openNewDialog()
  await dialog()
  expect(baseField().getAttribute("placeholder") ?? "").toBe("")
  await pickRepository(/^\/work\/ariadne/)
  expect(baseField().getAttribute("placeholder")).toBe("main")
  await pickRepository(/work\/trunk/)
  expect(baseField().getAttribute("placeholder")).toBe("trunk")
})

it("keeps the base through a change of repository and host", async () => {
  stubDaemon()
  openNewDialog()
  await pickRepository(/^\/work\/ariadne/)
  typeBase("feature/search")
  await pickRepository(/work\/website/)
  expect(baseField()).toHaveProperty("value", "feature/search")
  await choose("Host", /box/)
  expect(baseField()).toHaveProperty("value", "feature/search")
})

it("shows the reason of a refused base and keeps the text", async () => {
  stubDaemon({ "/v1/tasks": refuse(400, "main~1 is no branch name") })
  await filled()
  typeBase("main~1")
  submit()
  expect(await screen.findByText(/main~1 is no branch name/)).toBeTruthy()
  expect(baseField()).toHaveProperty("value", "main~1")
})
