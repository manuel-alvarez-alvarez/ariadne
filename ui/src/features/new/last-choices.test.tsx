// @vitest-environment jsdom

/**
 * What the New dialog remembers of the last create of each kind, what it drops
 * of it, and what a change of kind keeps.
 */

import { fireEvent, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, beforeEach, expect, it } from "vitest"

import type { HostDto } from "@/api"
import { useSettingsStore } from "@/stores/settings"
import {
  aForge,
  aGoal,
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
import type { NewKind, SavedChoices } from "./choices"

const efforts = [anEffort({ id: "low" }), anEffort({ id: "high" })]
const MODEL = aModel({ id: "codex-acp:gpt-5.5", agent_id: "codex-acp", efforts })
const OTHER = aModel({ id: "codex-acp:gpt-5.5-mini", agent_id: "codex-acp", efforts })
const BOX_MODEL = aModel({ id: "claude-acp:opus", agent_id: "claude-acp", efforts })
const forge = aForge({ name: "widgets" })
const REPO = aRepository({ id: "r-local", path: "/src/widgets", forge, default_workflow: "ship" })
const SITE = aRepository({ id: "r-site", path: "/src/site", default_workflow: undefined })
const SHIP = aWorkflow({
  name: "ship",
  steps: [aStep({ id: "build", title: "Build", description: "", skills: ["coding"], ranks: [] })],
})
const FAST = aWorkflow({ name: "fast" })

const created = (row: unknown) => (_url: URL, request: Request) =>
  request.method === "POST" ? jsonResponse(row, 201) : undefined

/** Both hosts; `local` and `box` replace an answer, and `hosts` the rows. */
function stub(
  local: Record<string, unknown> = {},
  { box = {}, hosts = [LOCAL, BOX] }: { box?: Record<string, unknown>; hosts?: HostDto[] } = {},
) {
  return stubHosts(
    {
      local: {
        "/v1/repositories": [REPO, SITE],
        "/v1/workflows": [SHIP, FAST],
        "/v1/models": [MODEL, OTHER],
        "/v1/skills": ["coding", "testing"].map((name) => aSkill({ name, seat: "task" })),
        "/v1/acp-agents": [],
        "/v1/goals": created(aGoal()),
        "/v1/tasks": created(aTask({ goal_id: null })),
        ...local,
      },
      box: {
        "/v1/repositories": [{ ...REPO, id: "r-box", path: "/box/widgets" }],
        "/v1/workflows": [SHIP, FAST],
        "/v1/models": [BOX_MODEL],
        "/v1/acp-agents": [],
        "/v1/goals": created(aGoal()),
        ...box,
      },
    },
    hosts,
  )
}

/** Choices of a create on `local`, each part replaceable. */
function saved(overrides: Partial<SavedChoices> = {}): SavedChoices {
  return {
    host: "local",
    repositories: [{ host: "local", id: "r-local" }],
    workflow: "-",
    agents: { "-/": { pin: { host: "local", model: MODEL.id, effort: "high" }, skills: null } },
    ...overrides,
  }
}
function remember(choices: Partial<Record<NewKind, SavedChoices>>) {
  useSettingsStore.setState({ newChoices: choices })
}

const posted = (seen: SeenRequest[]) => seen.filter((one) => one.method === "POST")
const body = (seen: SeenRequest[]) => JSON.parse(posted(seen).at(-1)?.body ?? "null")

beforeEach(forgetChoices)
afterEach(() => {
  forgetHosts()
  forgetChoices()
})

it("opens on Goal at first, then on the kind of the last create, with its choices", async () => {
  const seen = stub()
  const user = userEvent.setup({ delay: null })
  openNewDialog({})
  await dialog("goal")
  await user.keyboard("{Meta>}1{/Meta}")
  await pickRepository(/src\/widgets/)
  await pickModel(MODEL.id, "high")
  describeWork("First")
  submit("session")
  await waitFor(() => expect(posted(seen)).toHaveLength(1))
  await closed()

  openAgain()
  await dialog("session")
  await waitFor(async () => expect(await shown("button", "Model")).toContain("gpt-5.5 · high"))
  // Only the description and the chord.
  await user.type(screen.getByRole("textbox", { name: "Description" }), "Second")
  await screen.findByTitle("/src/widgets")
  await user.keyboard("{Meta>}{Enter}{/Meta}")
  await waitFor(() => expect(posted(seen)).toHaveLength(2))
  await closed()
  expect(body(seen)).toEqual({
    description: "Second",
    repo_id: "r-local",
    agents: [{ skills: [], model: MODEL.id, effort: "high" }],
  })
})

it("keeps the choices in the app's settings across a restart", async () => {
  const seen = stub()
  openNewDialog({ kind: "goal" })
  await pickRepository(/src\/widgets/)
  await pickModel(MODEL.id, "low")
  describeWork("Keep")
  submit("goal")
  await waitFor(() => expect(posted(seen)).toHaveLength(1))
  await closed()
  await waitFor(() => expect(useSettingsStore.getState().newChoices.goal).toBeDefined())
  const stored = JSON.parse(localStorage.getItem("ariadne.settings") ?? "{}").state

  useSettingsStore.setState({ lastNewKind: "task", newChoices: {} })
  localStorage.setItem("ariadne.settings", JSON.stringify({ state: stored, version: 1 }))
  await useSettingsStore.persist.rehydrate()

  expect(useSettingsStore.getState().lastNewKind).toBe("goal")
  expect(useSettingsStore.getState().newChoices.goal).toEqual({
    host: "local",
    repositories: [{ host: "local", id: "r-local" }],
    workflow: "ship",
    agents: { "-/": { pin: { host: "local", model: MODEL.id, effort: "low" }, skills: null } },
  })
})

it("saves nothing of a create the daemon refuses", async () => {
  stub({
    "/v1/tasks": (_url: URL, request: Request) =>
      request.method === "POST" ? errorResponse(409, "conflict", "not now") : undefined,
  })
  openNewDialog({ kind: "session" })
  await pickRepository(/src\/widgets/)
  await pickModel(MODEL.id)
  describeWork("Refused")
  submit("session")
  await screen.findByText(/not now/)
  expect(useSettingsStore.getState()).toMatchObject({ lastNewKind: "goal", newChoices: {} })
})

it("remembers the agent rows of a task for each workflow", async () => {
  const seen = stub()
  const user = userEvent.setup({ delay: null })
  openNewDialog({ kind: "task" })
  await pickRepository(/src\/widgets/)
  await choose("Workflow", "ship")
  await pickModel(MODEL.id, "high", "Build runs on")
  const skills = screen.getByRole("combobox", { name: "Build skills" })
  fireEvent.change(skills, { target: { value: "coding, testing" } })
  describeWork("With ship")
  submit("task")
  await waitFor(() => expect(posted(seen)).toHaveLength(1))
  await closed()

  openAgain()
  await choose("Workflow", "No workflow")
  await pickModel(OTHER.id, "low", "Agent runs on")
  describeWork("With none")
  submit("task")
  await waitFor(() => expect(posted(seen)).toHaveLength(2))
  await closed()

  openAgain()
  expect(await shown("combobox", "Workflow")).toContain("No workflow")
  expect(await shown("button", "Agent runs on")).toContain("gpt-5.5-mini · low")
  await choose("Workflow", "ship")
  expect(await shown("button", "Build runs on")).toContain("gpt-5.5 · high")
  expect(screen.getByRole("combobox", { name: "Build skills" })).toHaveProperty(
    "value",
    "coding, testing",
  )
  await user.keyboard("{Escape}")
})

it.each<[string, Partial<SavedChoices>, HostDto[], string]>([
  ["a deleted repository", { repositories: [{ host: "local", id: "gone" }] }, [LOCAL, BOX], "Pick"],
  [
    "a model that is gone",
    { agents: { "-/": { pin: { host: "local", model: "x:gone", effort: "" }, skills: null } } },
    [LOCAL, BOX],
    "Choose a model.",
  ],
  [
    "a host that is gone, with its model",
    {
      host: "old",
      agents: { "-/": { pin: { host: "old", model: MODEL.id, effort: "" }, skills: null } },
    },
    [LOCAL, BOX],
    "Choose a model.",
  ],
  [
    "a host that is down, with its model",
    {
      host: "box",
      agents: { "-/": { pin: { host: "box", model: BOX_MODEL.id, effort: "" }, skills: null } },
    },
    [LOCAL, { ...BOX, status: "down", error: "no route" }],
    "Choose a model.",
  ],
])("drops %s, and does not create with it", async (_, choices, hosts, named) => {
  const seen = stub({}, { hosts })
  remember({ session: saved(choices) })
  openNewDialog({ kind: "session" })

  expect(await shown("combobox", "Host")).toContain("local")
  await screen.findByRole("button", { name: "Model" })
  await screen.findByRole("combobox", { name: "Repository" })
  describeWork("Go")
  expect(await screen.findByText(new RegExp(`^${named}`))).toBeTruthy()
  submit("session")
  expect(posted(seen)).toEqual([])
})

it("drops a saved model that is turned off, and an effort its model no longer has", async () => {
  stub({
    "/v1/models": [
      { ...MODEL, enabled: false },
      { ...OTHER, efforts: [efforts[0]] },
    ],
  })
  const pin = (model: string) => ({ pin: { host: "local", model, effort: "high" }, skills: null })
  remember({
    session: saved({ agents: { "-/": pin(MODEL.id) } }),
    goal: saved({ agents: { "-/": pin(OTHER.id) } }),
  })
  openNewDialog({ kind: "session" })
  expect(await shown("button", "Model")).toBe("Choose a model")
  fireEvent.click(screen.getByRole("tab", { name: "Goal" }))
  await waitFor(async () => expect(await shown("button", "Model")).toContain("gpt-5.5-mini"))
  expect(await shown("button", "Model")).not.toContain("high")
})

it("puts a saved workflow that is gone back on its default, and a saved skill that is gone on the column's", async () => {
  stub()
  remember({
    goal: saved({ workflow: "retired" }),
    task: saved({
      workflow: "ship",
      agents: {
        "ship/build": { pin: { host: "local", model: MODEL.id, effort: "" }, skills: "retired" },
      },
    }),
  })
  openNewDialog({ kind: "goal" })
  // The repository's default.
  await waitFor(async () => expect(await shown("combobox", "Workflow")).toContain("ship"))
  fireEvent.click(screen.getByRole("tab", { name: "Task" }))
  expect(await screen.findByRole("combobox", { name: "Build skills" })).toHaveProperty(
    "value",
    "coding",
  )
  useSettingsStore.setState({ newChoices: { task: saved({ workflow: "retired" }) } })
  await waitFor(async () => expect(await shown("combobox", "Workflow")).toContain("No workflow"))
})

it("opens on the first repository of a goal that an older app saved", async () => {
  stub()
  remember({
    goal: saved({
      repositories: [
        { host: "local", id: REPO.id },
        { host: "local", id: SITE.id },
      ],
    }),
  })
  openNewDialog({ kind: "goal" })
  expect(await screen.findByTitle(REPO.path)).toBeTruthy()
  expect(screen.queryByTitle(SITE.path)).toBeNull()
})

it("opens on the saved host under All, and on the host pick where there is one", async () => {
  stub()
  const onBox = saved({
    host: "box",
    repositories: [{ host: "box", id: "r-box" }],
    agents: { "-/": { pin: { host: "box", model: BOX_MODEL.id, effort: "low" }, skills: null } },
  })
  remember({ goal: onBox })
  const view = openNewDialog({ kind: "goal" })
  expect(await shown("combobox", "Host")).toContain("box")
  await waitFor(async () => expect(await shown("button", "Model")).toContain("opus · low"))
  expect(await screen.findByTitle("/box/widgets")).toBeTruthy()

  // The repository follows to the picked host. The model of the other host does not.
  view.rerender(null)
  useSettingsStore.setState({ hostFilter: "local" })
  openNewDialog({ kind: "goal" })
  expect(await shown("combobox", "Host")).toContain("local")
  expect(await screen.findByTitle("/src/widgets")).toBeTruthy()
  expect(await shown("button", "Model")).toBe("Choose a model")
})

const ISSUE = {
  title: "Fix the widget",
  description: "It fails.\n\nIssue: https://github.com/acme/widgets/issues/12",
  repository_id: "r-local",
  issue_url: "https://github.com/acme/widgets/issues/12",
  host: "local",
}

it("fills a goal from an issue, with the saved model alone, and sends its title and URL", async () => {
  const seen = stub()
  remember({
    goal: saved({ workflow: "fast", repositories: [{ host: "local", id: "r-site" }] }),
  })
  openNewDialog({ kind: "goal", issue: ISSUE })

  await dialog("goal")
  expect(await screen.findByTitle("/src/widgets")).toBeTruthy()
  expect(screen.queryByTitle("/src/site")).toBeNull()
  await waitFor(async () => expect(await shown("combobox", "Workflow")).toContain("ship"))
  await waitFor(async () => expect(await shown("button", "Model")).toContain("gpt-5.5 · high"))
  submit("goal")
  await waitFor(() => expect(posted(seen)).toHaveLength(1))
  await closed()
  expect(body(seen)).toEqual({
    title: ISSUE.title,
    issue_url: ISSUE.issue_url,
    description: ISSUE.description,
    model: MODEL.id,
    effort: "high",
    repository_id: "r-local",
    workflow: "ship",
  })
})

it("leaves the model of an issue's goal empty where its host does not have the saved one", async () => {
  stub()
  remember({ goal: saved() })
  openNewDialog({ kind: "goal", issue: { ...ISSUE, host: "box", repository_id: "r-box" } })
  expect(await shown("combobox", "Host")).toContain("box")
  expect(await shown("button", "Model")).toBe("Choose a model")
})

it("keeps the description and the changed settings through a change of kind, and fills the others", async () => {
  stub()
  remember({
    session: saved({ repositories: [{ host: "local", id: "r-site" }] }),
    goal: saved({
      repositories: [{ host: "local", id: "r-site" }],
      workflow: "fast",
      agents: { "-/": { pin: { host: "local", model: OTHER.id, effort: "low" }, skills: null } },
    }),
  })
  openNewDialog({ kind: "session" })
  describeWork("Same words")
  await screen.findByTitle("/src/site")
  await pickRepository(/src\/widgets/)

  fireEvent.click(screen.getByRole("tab", { name: "Goal" }))
  await dialog("goal")
  expect(screen.getByRole("textbox", { name: "Description" })).toHaveProperty("value", "Same words")
  // The repository was changed. The workflow and the model come from the last goal.
  expect(await screen.findByTitle("/src/widgets")).toBeTruthy()
  expect(screen.queryByTitle("/src/site")).toBeNull()
  await waitFor(async () => expect(await shown("combobox", "Workflow")).toContain("fast"))
  expect(await shown("button", "Model")).toContain("gpt-5.5-mini · low")

  await choose("Workflow", "ship")
  await pickModel(MODEL.id, "high")
  fireEvent.click(screen.getByRole("tab", { name: "Task" }))
  await dialog("task")
  expect(await shown("combobox", "Workflow")).toContain("ship")
  fireEvent.click(screen.getByRole("tab", { name: "Session" }))
  await dialog("session")
  expect(await shown("button", "Model")).toContain("gpt-5.5 · high")
  expect(await screen.findByTitle("/src/widgets")).toBeTruthy()
})

it("keeps the skills of a task's agent out of a session, and shows them again on Task", async () => {
  const seen = stub()
  const user = userEvent.setup({ delay: null })
  const hidden = saved()
  // Choices that hold skills a session never showed.
  hidden.agents["-/"] = { pin: { host: "local", model: MODEL.id, effort: "" }, skills: "testing" }
  remember({ session: hidden, task: saved() })
  openNewDialog({ kind: "task" })
  const skills = await screen.findByRole("combobox", { name: "Agent skills" })
  fireEvent.change(skills, { target: { value: "coding" } })
  await user.keyboard("{Meta>}1{/Meta}")
  await dialog("session")
  await user.keyboard("{Meta>}2{/Meta}")
  await dialog("task")
  expect(await screen.findByRole("combobox", { name: "Agent skills" })).toHaveProperty(
    "value",
    "coding",
  )

  await user.keyboard("{Meta>}1{/Meta}")
  await dialog("session")
  expect(await shown("button", "Model")).toContain("gpt-5.5")
  describeWork("Look")
  submit("session")
  await waitFor(() => expect(posted(seen)).toHaveLength(1))
  expect(body(seen).agents).toHaveLength(1)
  expect(body(seen).agents[0].skills ?? []).toEqual([])
  await closed()
  expect(useSettingsStore.getState().newChoices.session?.agents["-/"]?.skills).toBeNull()
})

it("keeps a changed model on its own host through a change of kind", async () => {
  const seen = stub()
  remember({ goal: saved() })
  openNewDialog({ kind: "session" })
  await pickRepository(/src\/widgets/)
  await choose("Host", "box")
  await pickModel(BOX_MODEL.id, "high")
  describeWork("On box")

  fireEvent.click(screen.getByRole("tab", { name: "Goal" }))
  await dialog("goal")
  expect(await shown("combobox", "Host")).toContain("box")
  expect(await shown("button", "Model")).toContain("opus · high")
  // `local`'s repository is the checkout of it that the goal's host has.
  expect(await screen.findByTitle("/box/widgets")).toBeTruthy()
  submit("goal")
  await waitFor(() => expect(posted(seen)).toHaveLength(1))
  await closed()
  expect(body(seen)).toMatchObject({ model: BOX_MODEL.id, repository_id: "r-box" })
})

it("does not take No workflow of a task for a goal's own choice", async () => {
  stub()
  remember({ goal: saved({ workflow: "fast" }), task: saved({ workflow: "ship", agents: {} }) })
  openNewDialog({ kind: "task" })
  await choose("Workflow", "No workflow")
  fireEvent.click(screen.getByRole("tab", { name: "Goal" }))
  await dialog("goal")
  await waitFor(async () => expect(await shown("combobox", "Workflow")).toContain("fast"))
})

it("closes an untouched dialog with no question, and asks about a changed setting", async () => {
  stub()
  const user = userEvent.setup({ delay: null })
  remember({ goal: saved(), session: saved() })
  openNewDialog({ kind: "goal" })
  await waitFor(async () => expect(await shown("button", "Model")).toContain("gpt-5.5"))
  fireEvent.click(screen.getByRole("tab", { name: "Session" }))
  await waitFor(async () => expect(await shown("button", "Model")).toContain("gpt-5.5"))
  await user.keyboard("{Escape}")
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())

  openAgain()
  await pickModel(OTHER.id)
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }))
  expect(await screen.findByRole("dialog", { name: "Discard changes?" })).toBeTruthy()
})

it("does not keep the base of the last goal", async () => {
  stub()
  openNewDialog({ kind: "goal" })
  await pickRepository(/^\/src\/widgets/)
  await pickModel(MODEL.id)
  describeWork("Ship it")
  fireEvent.change(screen.getByRole("textbox", { name: "Base branch" }), {
    target: { value: "feature/search" },
  })
  submit("goal")
  await closed()

  openAgain()
  await dialog("goal")
  expect(await screen.findByTitle("/src/widgets")).toBeTruthy()
  expect(screen.getByRole("textbox", { name: "Base branch" })).toHaveProperty("value", "")
})
