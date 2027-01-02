// @vitest-environment jsdom

/** What the New dialog remembers of the last create, and what it drops of it. */

import { fireEvent, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, beforeEach, expect, it } from "vitest"

import type { HostDto } from "@/api"
import { useSettingsStore } from "@/stores/settings"
import {
  aForge,
  aModel,
  anEffort,
  aRepository,
  aSkill,
  aStep,
  aTask,
  aWorkflow,
} from "@/test/fixtures"
import { errorResponse, jsonResponse } from "@/test/harness"
import { BOX, forgetHosts, LOCAL, type SeenRequest, stubHosts } from "@/test/hosts"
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
import type { SavedChoices } from "./choices"

const efforts = [anEffort({ id: "low" }), anEffort({ id: "high" })]
const MODEL = aModel({ id: "codex-acp:gpt-5.5", agent_id: "codex-acp", efforts })
const OTHER = aModel({ id: "codex-acp:gpt-5.5-mini", agent_id: "codex-acp", efforts })
const BOX_MODEL = aModel({ id: "claude-acp:opus", agent_id: "claude-acp", efforts })
const REPO = aRepository({
  id: "r-local",
  path: "/src/widgets",
  forge: aForge({ name: "widgets" }),
  default_workflow: "ship",
})
const SITE = aRepository({ id: "r-site", path: "/src/site", default_workflow: "fast" })
const SHIP = aWorkflow({
  name: "ship",
  steps: [aStep({ id: "build", title: "Build", skills: ["coding"] })],
})
const FAST = aWorkflow({ name: "fast", steps: [aStep({ id: "work", title: "Work" })] })

/** `local` and `box`; `local` replaces an answer, and `hosts` the rows. */
function stub(local: Record<string, unknown> = {}, hosts: HostDto[] = [LOCAL, BOX]) {
  return stubHosts(
    {
      local: {
        "/v1/repositories": [REPO, SITE],
        "/v1/workflows": [SHIP, FAST],
        "/v1/models": [MODEL, OTHER],
        "/v1/skills": ["coding", "testing"].map((name) => aSkill({ name, seat: "task" })),
        "/v1/acp-agents": [],
        "/v1/tasks": (_url: URL, request: Request) =>
          request.method === "POST" ? jsonResponse(aTask({ goal_id: null }), 201) : undefined,
        ...local,
      },
      box: { "/v1/models": [BOX_MODEL], "/v1/acp-agents": [] },
    },
    hosts,
  )
}

/** The rows of a create on `ship`, with `model` on `host`. */
const onShip = (host: string, model: string, effort = "", skills: string | null = null) => ({
  "ship/build": { pin: { host, model, effort }, skills },
})
function remember(overrides: Partial<SavedChoices> = {}) {
  useSettingsStore.setState({
    newChoices: {
      host: "local",
      repository: "r-local",
      agents: onShip("local", MODEL.id, "high"),
      ...overrides,
    },
  })
}

const posted = (seen: SeenRequest[]) => seen.filter((one) => one.method === "POST")
const body = (seen: SeenRequest[]) => JSON.parse(posted(seen).at(-1)?.body ?? "null")
const skillsOf = (title: string) => screen.findByRole("combobox", { name: `${title} skills` })

beforeEach(forgetChoices)
afterEach(() => {
  forgetHosts()
  forgetChoices()
})

it("opens on the choices of the last task", async () => {
  const seen = stub()
  const user = userEvent.setup({ delay: null })
  openNewDialog()
  await pickRepository(/src\/widgets/)
  await pickModel("Build", MODEL.id, "high")
  describeWork("First")
  submit()
  await closed()

  openAgain()
  await waitFor(async () =>
    expect(await shown("button", "Build runs on")).toContain("gpt-5.5 · high"),
  )
  // Only the description and the chord.
  await user.type(screen.getByRole("textbox", { name: "Description" }), "Second")
  await user.keyboard("{Meta>}{Enter}{/Meta}")
  await waitFor(() => expect(posted(seen)).toHaveLength(2))
  await closed()
  expect(body(seen)).toEqual({
    description: "Second",
    repo_id: "r-local",
    workflow: "ship",
    agents: [{ step: "build", skills: ["coding"], model: MODEL.id, effort: "high" }],
  })
})

it("keeps the choices in the app's settings across a restart", async () => {
  stub()
  openNewDialog()
  await pickRepository(/src\/widgets/)
  await pickModel("Build", MODEL.id, "low")
  describeWork("Keep")
  submit()
  await closed()
  const stored = localStorage.getItem("ariadne.settings") ?? ""

  useSettingsStore.setState({ newChoices: null })
  localStorage.setItem("ariadne.settings", stored)
  await useSettingsStore.persist.rehydrate()
  expect(useSettingsStore.getState().newChoices).toEqual({
    host: "local",
    repository: "r-local",
    agents: onShip("local", MODEL.id, "low"),
  })
})

it("drops the choices of an earlier release", async () => {
  stub()
  const goal = {
    host: "box",
    repositories: [{ host: "box", id: "r-local" }],
    workflow: "fast",
    agents: { "-/": { pin: { host: "box", model: BOX_MODEL.id, effort: "" }, skills: null } },
  }
  localStorage.setItem(
    "ariadne.settings",
    JSON.stringify({ state: { lastNewKind: "goal", newChoices: { goal } }, version: 2 }),
  )
  await useSettingsStore.persist.rehydrate()

  openNewDialog()
  expect(await shown("combobox", "Host")).toContain("local")
  expect(await shown("combobox", "Workflow")).toContain("Pick a workflow")
  expect(await screen.findByText("Write a description. Pick a repository.")).toBeTruthy()
})

it("saves nothing of a create the daemon refuses", async () => {
  stub({
    "/v1/tasks": (_url: URL, request: Request) =>
      request.method === "POST" ? errorResponse(409, "conflict", "not now") : undefined,
  })
  openNewDialog()
  await pickRepository(/src\/widgets/)
  await pickModel("Build", MODEL.id)
  describeWork("Refused")
  submit()
  await screen.findByText(/not now/)
  expect(useSettingsStore.getState().newChoices).toBeNull()
})

it("remembers the agent rows of each workflow", async () => {
  stub()
  openNewDialog()
  await pickRepository(/src\/widgets/)
  await pickModel("Build", MODEL.id, "high")
  fireEvent.change(await skillsOf("Build"), { target: { value: "coding, testing" } })
  describeWork("With ship")
  submit()
  await closed()

  openAgain()
  await choose("Workflow", /^fast/)
  expect(await shown("button", "Work runs on")).toBe("Choose a model")
  await pickModel("Work", OTHER.id, "low")
  describeWork("With fast")
  submit()
  await closed()

  openAgain()
  // The default of the repository, and not the workflow of the last create.
  expect(await shown("combobox", "Workflow")).toContain("ship")
  expect(await shown("button", "Build runs on")).toContain("gpt-5.5 · high")
  expect(await skillsOf("Build")).toHaveProperty("value", "coding, testing")
  await choose("Workflow", /^fast/)
  expect(await shown("button", "Work runs on")).toContain("gpt-5.5-mini · low")
  // An edit wins over a saved choice.
  await pickModel("Work", MODEL.id)
  expect(await shown("button", "Work runs on")).not.toContain("mini")
})

const DOWN: HostDto = { ...BOX, status: "down", error: "no route" }
it.each<[string, Partial<SavedChoices>, HostDto[], string]>([
  ["a deleted repository", { repository: "gone" }, [LOCAL, BOX], "Pick a repository."],
  [
    "a model that is gone",
    { agents: onShip("local", "x:gone") },
    [LOCAL, BOX],
    "Choose a model for Build.",
  ],
  [
    "a host that is gone, with its model",
    { host: "old", agents: onShip("old", MODEL.id) },
    [LOCAL, BOX],
    "Choose a model for Build.",
  ],
  [
    "a host that is down, with its model",
    { host: "box", agents: onShip("box", BOX_MODEL.id) },
    [LOCAL, DOWN],
    "Choose a model for Build.",
  ],
])("drops %s, and does not create with it", async (_, choices, hosts, named) => {
  const seen = stub({}, hosts)
  remember(choices)
  openNewDialog()
  expect(await shown("combobox", "Host")).toContain("local")
  describeWork("Go")
  expect(await screen.findByText(named)).toBeTruthy()
  submit()
  expect(posted(seen)).toEqual([])
})

it("drops a saved model that is turned off", async () => {
  stub({ "/v1/models": [{ ...MODEL, enabled: false }, OTHER] })
  remember()
  openNewDialog()
  expect(await shown("button", "Build runs on")).toBe("Choose a model")
})

it("drops a saved effort that its model no longer has", async () => {
  stub({ "/v1/models": [{ ...MODEL, efforts: [efforts[0]] }] })
  remember()
  openNewDialog()
  expect(await shown("button", "Build runs on")).toContain("gpt-5.5")
  expect(await shown("button", "Build runs on")).not.toContain("high")
})

it("puts a saved skill that is gone back on the skills of the step", async () => {
  stub()
  remember({ agents: onShip("local", MODEL.id, "", "retired") })
  openNewDialog()
  expect(await skillsOf("Build")).toHaveProperty("value", "coding")
})

it("opens on the saved host under All, and on the host pick where there is one", async () => {
  stub()
  remember({ host: "box", agents: onShip("box", BOX_MODEL.id, "low") })
  const view = openNewDialog()
  expect(await shown("combobox", "Host")).toContain("box")
  await waitFor(async () => expect(await shown("button", "Build runs on")).toContain("opus · low"))

  // The model of the other host does not follow to the picked one.
  view.rerender(null)
  useSettingsStore.setState({ hostFilter: "local" })
  openNewDialog()
  expect(await shown("combobox", "Host")).toContain("local")
  expect(await screen.findByTitle("/src/widgets")).toBeTruthy()
  expect(await shown("button", "Build runs on")).toBe("Choose a model")
})

const ISSUE = {
  title: "Fix the widget",
  description: "It fails.\n\nIssue: https://github.com/acme/widgets/issues/12",
  repository_id: "r-local",
  issue_url: "https://github.com/acme/widgets/issues/12",
  host: "local",
}

it("fills a task from an issue, with the saved models alone", async () => {
  const seen = stub()
  remember({ repository: "r-site", agents: onShip("local", MODEL.id, "high", "testing") })
  openNewDialog({ issue: ISSUE })

  expect(await screen.findByTitle("/src/widgets")).toBeTruthy()
  expect(await shown("combobox", "Workflow")).toContain("ship")
  await waitFor(async () =>
    expect(await shown("button", "Build runs on")).toContain("gpt-5.5 · high"),
  )
  submit()
  await closed()
  expect(body(seen)).toEqual({
    title: ISSUE.title,
    issue_url: ISSUE.issue_url,
    description: ISSUE.description,
    repo_id: "r-local",
    workflow: "ship",
    agents: [{ step: "build", skills: ["coding"], model: MODEL.id, effort: "high" }],
  })
})

it("leaves the models of an issue's task empty where its host does not have them", async () => {
  stub()
  remember()
  openNewDialog({ issue: { ...ISSUE, host: "box" } })
  expect(await shown("combobox", "Host")).toContain("box")
  expect(await shown("button", "Build runs on")).toBe("Choose a model")
})

it("closes an untouched dialog with no question, and asks about a changed setting", async () => {
  stub()
  const user = userEvent.setup({ delay: null })
  remember()
  openNewDialog()
  await waitFor(async () => expect(await shown("button", "Build runs on")).toContain("gpt-5.5"))
  await user.keyboard("{Escape}")
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())

  openAgain()
  await pickModel("Build", OTHER.id)
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }))
  expect(await screen.findByRole("dialog", { name: "Discard changes?" })).toBeTruthy()
})

it("does not keep the base of the last task", async () => {
  stub()
  remember()
  openNewDialog()
  await waitFor(async () => expect(await shown("button", "Build runs on")).toContain("gpt-5.5"))
  describeWork("Ship it")
  fireEvent.change(screen.getByRole("textbox", { name: "Base branch" }), {
    target: { value: "feature/search" },
  })
  submit()
  await closed()

  openAgain()
  await dialog()
  expect(await screen.findByTitle("/src/widgets")).toBeTruthy()
  expect(screen.getByRole("textbox", { name: "Base branch" })).toHaveProperty("value", "")
})
