// @vitest-environment jsdom

/**
 * The New dialog across hosts. A goal lives on its host, so its repositories,
 * workflows and models are that host's; a session and a task are `local`'s and
 * run on their host, whose models they take. A change of host keeps the picked
 * repositories, as the new host's checkouts of them.
 */

import { act, fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, beforeEach, expect, it, vi } from "vitest"

import { type HostDto, qk } from "@/api"
import { useSettingsStore } from "@/stores/settings"
import { aForge, aGoal, aModel, anEffort, aRepository, aTask, aWorkflow } from "@/test/fixtures"
import { errorResponse, jsonResponse } from "@/test/harness"
import { BOX, forgetHosts, heldBox, LOCAL, type SeenRequest, stubHosts } from "@/test/hosts"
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
import { contentOf } from "@/test/text-content"

type ToastOptions = { description: string; action: { label: string; onClick: () => void } }
const toasted = vi.hoisted(() => vi.fn<(title: string, options?: ToastOptions) => void>())
vi.mock("sonner", () => ({
  toast: { success: toasted, warning: vi.fn(), error: vi.fn(), dismiss: vi.fn() },
}))

const WIDGETS = aForge({ name: "widgets" })
const MODEL = aModel({ efforts: [anEffort({ id: "low" }), anEffort({ id: "high" })] })
const BOX_MODEL = aModel({ id: "claude-acp:opus", agent_id: "claude-acp" })
const DOWN: HostDto = { ...BOX, status: "down", error: "ssh: connection refused" }
const BOX_ORIGIN = "http://box.test:7676"

const created = (row: unknown) => (_url: URL, request: Request) =>
  request.method === "POST" ? jsonResponse(row, 201) : undefined

const LOCAL_ANSWERS = {
  "/v1/repositories": [
    aRepository({
      id: "r-local",
      path: "/src/widgets",
      forge: WIDGETS,
      default_workflow: "wf-local",
    }),
  ],
  "/v1/workflows": [aWorkflow({ name: "wf-local" }), aWorkflow({ name: "wf-box" })],
  "/v1/models": [MODEL],
  "/v1/skills": [],
  "/v1/acp-agents": [],
  "/v1/goals": created(aGoal()),
  "/v1/tasks": created(aTask({ goal_id: null })),
}
const BOX_ANSWERS = {
  "/v1/repositories": [
    aRepository({ id: "r-dev", path: "/box/dev", forge: WIDGETS, base_branch: "dev" }),
    aRepository({
      id: "r-box",
      path: "/box/widgets",
      forge: WIDGETS,
      default_workflow: "wf-box",
    }),
  ],
  "/v1/workflows": LOCAL_ANSWERS["/v1/workflows"],
  "/v1/models": [BOX_MODEL],
  "/v1/acp-agents": [],
  "/v1/goals": created(aGoal({ title: "On box" })),
}

const posted = (seen: SeenRequest[]) => seen.filter((one) => one.method === "POST")
const body = (seen: SeenRequest[]) => JSON.parse(posted(seen)[0]?.body ?? "null")

/** The paths a host was asked to read, each once, sorted. */
function reads(seen: SeenRequest[], origin: string): string[] {
  const paths = seen
    .filter((one) => one.origin === origin && !/hosts|acp-agents/.test(one.url.pathname))
    .map((one) => one.url.pathname)
  return [...new Set(paths)].sort()
}

beforeEach(forgetChoices)
afterEach(() => {
  forgetHosts()
  forgetChoices()
})

it("opens on local under All", async () => {
  stubHosts({ local: LOCAL_ANSWERS, box: BOX_ANSWERS })
  openNewDialog({ kind: "goal" })
  expect(await shown("combobox", "Host")).toContain("local")
})

it("opens a goal on the header's pick, and reads that host only", async () => {
  useSettingsStore.setState({ hostFilter: "box" })
  const seen = stubHosts({ local: LOCAL_ANSWERS, box: BOX_ANSWERS })
  openNewDialog({ kind: "goal" })

  expect(await shown("combobox", "Host")).toContain("box")
  await waitFor(() =>
    expect(reads(seen, BOX_ORIGIN)).toEqual(["/v1/models", "/v1/repositories", "/v1/workflows"]),
  )
  expect(reads(seen, "http://127.0.0.1:7676")).toEqual([])
})

it.each(["session", "task", "goal"] as const)(
  "opens a %s on local where the picked host cannot be reached",
  async (kind) => {
    useSettingsStore.setState({ hostFilter: "box" })
    stubHosts({ local: LOCAL_ANSWERS }, [LOCAL, DOWN])
    openNewDialog({ kind })
    expect(await shown("combobox", "Host")).toContain("local")
  },
)

it("lists an unreachable host for a goal as a disabled row with its reason", async () => {
  const user = userEvent.setup({ delay: null })
  stubHosts({ local: LOCAL_ANSWERS }, [LOCAL, DOWN])
  openNewDialog({ kind: "goal" })

  await user.click(await screen.findByRole("combobox", { name: "Host" }))
  const box = await screen.findByRole("option", { name: /^box.*ssh: connection refused/ })
  expect(box.getAttribute("aria-disabled")).toBe("true")
  expect(screen.getByRole("option", { name: "local" }).getAttribute("aria-disabled")).not.toBe(
    "true",
  )
})

it("offers the ready hosts alone to a task", async () => {
  const user = userEvent.setup({ delay: null })
  stubHosts({ local: LOCAL_ANSWERS }, [LOCAL, BOX, { ...DOWN, name: "cold" }])
  openNewDialog({ kind: "task" })

  await user.click(await screen.findByRole("combobox", { name: "Host" }))
  const names = (await screen.findAllByRole("option")).map((option) => option.textContent)
  expect(names).toEqual(["local", "box"])
})

it("shows the load of each host in the list, and keeps a held host selectable", async () => {
  const user = userEvent.setup({ delay: null })
  stubHosts({ local: LOCAL_ANSWERS, box: BOX_ANSWERS }, [LOCAL, heldBox()])
  openNewDialog({ kind: "goal" })

  await user.click(await screen.findByRole("combobox", { name: "Host" }))
  const box = await screen.findByRole("option", { name: /box/ })
  expect(within(box).getByRole("img", { name: "Load over limit" })).toBeTruthy()
  expect(within(box).getByText("Held")).toBeTruthy()
  expect(within(box).getByText("CPU 40% · Mem 92% · Disk 120 GB free")).toBeTruthy()
  expect(within(box).getByText("New work waits: memory 92 %")).toBeTruthy()
  // `local` has no sample: no dot and no summary line.
  const local = screen.getByRole("option", { name: /local/ })
  expect(within(local).queryByRole("img")).toBeNull()
  expect(within(local).queryByText(/CPU/)).toBeNull()
  expect(within(local).queryByText("Held")).toBeNull()

  await user.click(box)
  // The trigger is one line: the name, and no load.
  await waitFor(() => {
    const trigger = screen.getByRole("combobox", { name: "Host" })
    expect(trigger.querySelector("[data-slot=select-value]")?.textContent).toBe("box")
  })
})

it("names a picked host that goes down or away, and creates nothing on another one", async () => {
  const hosts = [LOCAL, BOX]
  const seen = stubHosts({ local: LOCAL_ANSWERS, box: BOX_ANSWERS }, hosts)
  const { queryClient } = openNewDialog({ kind: "goal" })
  await pickRepository(/src\/widgets/)
  await choose("Host", "box")
  await pickModel(BOX_MODEL.id)
  describeWork("On box")

  hosts[1] = DOWN
  act(() => void queryClient.setQueryData(qk.hosts.list(), [...hosts]))

  const down = await screen.findByText(/cannot be reached: ssh: connection refused\./)
  expect(within(down).getByTitle("box").querySelector("svg")).toBeTruthy()
  expect(down.textContent).toContain("box cannot be reached")
  expect(await shown("combobox", "Host")).toContain("box")
  submit("goal")
  expect(posted(seen)).toEqual([])

  hosts.pop()
  act(() => void queryClient.setQueryData(qk.hosts.list(), [...hosts]))
  const missing = await screen.findByText(/cannot be reached: it is no longer listed\./)
  expect(within(missing).getByTitle("box").querySelector("svg")).toBeTruthy()
  expect(await shown("combobox", "Host")).toContain("box")
  submit("goal")
  expect(posted(seen)).toEqual([])
})

it("clears the model and the effort when the host changes, in each agent row", async () => {
  stubHosts({ local: LOCAL_ANSWERS, box: BOX_ANSWERS })
  openNewDialog({ kind: "task" })
  await choose("Workflow", "wf-local")
  await pickModel(MODEL.id, "high", "Develop runs on")
  expect(await shown("button", "Develop runs on")).toContain("high")

  await choose("Host", "box")

  await waitFor(async () =>
    expect(await shown("button", "Develop runs on")).toContain("Choose a model"),
  )
  expect(await shown("combobox", "Workflow")).toContain("wf-local")
  // The catalog is the new host's.
  await pickModel(BOX_MODEL.id, undefined, "Develop runs on")
})

it("runs a task of local's repository on the picked host", async () => {
  const seen = stubHosts({ local: LOCAL_ANSWERS, box: BOX_ANSWERS })
  openNewDialog({ kind: "session" })
  await pickRepository(/src\/widgets/)
  await choose("Host", "box")
  await pickModel(BOX_MODEL.id)
  expect(screen.getByTitle("/src/widgets")).toBeTruthy()
  describeWork("Far work")
  submit("session")

  await waitFor(() => expect(posted(seen)).toHaveLength(1))
  await closed()
  expect(posted(seen)[0]?.origin).toBe("http://127.0.0.1:7676")
  expect(body(seen)).toMatchObject({ repo_id: "r-local", host: "box" })
})

it("keeps the picked repository of a goal when the host changes, and creates on that host's checkout", async () => {
  const seen = stubHosts({ local: LOCAL_ANSWERS, box: BOX_ANSWERS })
  openNewDialog({ kind: "goal" })
  await pickRepository(/src\/widgets/)
  await waitFor(async () => expect(await shown("combobox", "Workflow")).toContain("wf-local"))

  await choose("Host", "box")

  expect(await screen.findByTitle("/box/widgets")).toBeTruthy()
  expect(screen.queryByTitle("/src/widgets")).toBeNull()
  // The workflow starts again, from the new host's repository.
  await waitFor(async () => expect(await shown("combobox", "Workflow")).toContain("wf-box"))
  await pickModel(BOX_MODEL.id)
  describeWork("On box")
  submit("goal")
  await waitFor(() => expect(posted(seen)).toHaveLength(1))
  await closed()
  expect(posted(seen)[0]?.origin).toBe(BOX_ORIGIN)
  expect(body(seen).repository_ids).toEqual(["r-box"])
})

it.each([
  [
    "another repository",
    [aRepository({ id: "r-other", path: "/box/other", forge: aForge({ name: "other" }) })],
  ],
  ["no repository", []],
])(
  "refuses a goal on a host with %s in place of the picked one, and keeps the pick",
  async (_, there) => {
    const user = userEvent.setup({ delay: null })
    const seen = stubHosts({
      local: LOCAL_ANSWERS,
      box: { ...BOX_ANSWERS, "/v1/repositories": there },
    })
    openNewDialog({ kind: "goal" })
    await pickRepository(/src\/widgets/)
    await choose("Host", "box")
    await pickModel(BOX_MODEL.id)

    const refusal = await screen.findByRole("alert")
    expect(refusal.textContent).toContain("box has no checkout of acme/widgets")
    expect(screen.getByTitle("/src/widgets")).toBeTruthy()
    await user.type(
      screen.getByRole("textbox", { name: "Description" }),
      "Go{Control>}{Enter}{/Control}",
    )
    expect(posted(seen)).toEqual([])

    // Back on the first host the pick is whole again.
    await choose("Host", "local")
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull())
    expect(screen.getByTitle("/src/widgets")).toBeTruthy()

    await choose("Host", "box")
    fireEvent.click(await screen.findByRole("button", { name: "Remove /src/widgets" }))
    expect(screen.queryByText(/has no checkout of/)).toBeNull()
    expect(screen.queryByTitle("/src/widgets")).toBeNull()
  },
)

it("starts the workflow of a goal again when the host changes from the saved one", async () => {
  const both = [aWorkflow({ name: "wf-local" }), aWorkflow({ name: "wf-box" })]
  stubHosts({
    local: { ...LOCAL_ANSWERS, "/v1/workflows": both },
    box: { ...BOX_ANSWERS, "/v1/workflows": both },
  })
  useSettingsStore.setState({
    newChoices: {
      goal: {
        host: "local",
        repositories: [{ host: "local", id: "r-local" }],
        workflow: "wf-local",
        agents: {},
      },
    },
  })
  openNewDialog({ kind: "goal" })
  await waitFor(async () => expect(await shown("combobox", "Workflow")).toContain("wf-local"))
  await choose("Host", "box")
  expect(await screen.findByTitle("/box/widgets")).toBeTruthy()
  await waitFor(async () => expect(await shown("combobox", "Workflow")).toContain("wf-box"))
})

it("keeps and names a saved repository that the new host lacks, and creates nothing until it is removed", async () => {
  const plain = aRepository({ id: "r-plain", path: "/src/plain", forge: null })
  const seen = stubHosts({
    local: {
      ...LOCAL_ANSWERS,
      "/v1/repositories": [...LOCAL_ANSWERS["/v1/repositories"], plain],
    },
    box: BOX_ANSWERS,
  })
  useSettingsStore.setState({
    newChoices: {
      goal: {
        host: "local",
        repositories: ["r-local", "r-plain", "r-gone"].map((id) => ({ host: "local", id })),
        workflow: "wf-local",
        agents: {},
      },
    },
  })
  openNewDialog({ kind: "goal" })
  expect(await screen.findByTitle("/src/plain")).toBeTruthy()
  await choose("Host", "box")
  await pickModel(BOX_MODEL.id)
  describeWork("Go")

  // The one that was gone before the change stays out.
  const refusal = await screen.findByRole("alert")
  expect(refusal.textContent).toContain("box has no checkout of /src/plain")
  expect(refusal.textContent).not.toContain("r-gone")
  submit("goal")
  expect(posted(seen)).toEqual([])

  fireEvent.click(screen.getByRole("button", { name: "Remove /src/plain" }))
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull())
  submit("goal")
  await waitFor(() => expect(posted(seen)).toHaveLength(1))
  await closed()
  expect(body(seen).repository_ids).toEqual(["r-box"])
})

it("matches a repository with no forge to none on another host, and names its path", async () => {
  const plain = { path: "/src/plain", forge: null }
  stubHosts({
    local: { ...LOCAL_ANSWERS, "/v1/repositories": [aRepository({ id: "r-local", ...plain })] },
    box: { ...BOX_ANSWERS, "/v1/repositories": [aRepository({ id: "r-box", ...plain })] },
  })
  openNewDialog({ kind: "goal" })
  await pickRepository(/src\/plain/)
  await choose("Host", "box")

  const refusal = await screen.findByRole("alert")
  expect(refusal.textContent).toContain("box has no checkout of /src/plain")
})

it("matches one checkout to one of two picks made on different hosts, and names the other", async () => {
  const lists = { "/v1/models": [MODEL], "/v1/workflows": [] }
  const checkout = (host: string, branch: string) =>
    aRepository({
      id: `${host}-${branch}`,
      path: `/${host}/${branch}`,
      base_branch: branch,
      forge: WIDGETS,
    })
  stubHosts(
    {
      local: { ...lists, "/v1/repositories": [checkout("local", "main")] },
      box: { ...lists, "/v1/repositories": [checkout("box", "main"), checkout("box", "dev")] },
      at: { "http://far.test:7676": { ...lists, "/v1/repositories": [checkout("far", "dev")] } },
    },
    [LOCAL, BOX, { ...BOX, name: "far", endpoint: "http://far.test:7676" }],
  )
  openNewDialog({ kind: "goal" })
  await pickRepository(/local\/main/)
  await choose("Host", "box")
  await screen.findByTitle("/box/main")
  await pickRepository(/box\/dev/)
  await choose("Host", "far")

  // The checkout goes to the pick on its own branch.
  expect(await screen.findByTitle("/far/dev")).toBeTruthy()
  expect(screen.getByTitle("/local/main")).toBeTruthy()
  expect(screen.getByRole("alert").textContent).toContain("far has no checkout of")
})

it("shows the daemon's reason when it refuses the host of a task", async () => {
  stubHosts({
    local: {
      ...LOCAL_ANSWERS,
      "/v1/tasks": (_url: URL, request: Request) =>
        request.method === "POST"
          ? errorResponse(409, "conflict", "host box lacks repository acme/widgets")
          : undefined,
    },
    box: BOX_ANSWERS,
  })
  openNewDialog({ kind: "task" })
  await pickRepository(/src\/widgets/)
  await choose("Host", "box")
  await pickModel(BOX_MODEL.id, undefined, "Agent runs on")
  describeWork("Far task")
  submit("task")

  expect(await screen.findByText(/host box lacks repository acme\/widgets/)).toBeTruthy()
  expect(await dialog("task")).toBeTruthy()
})

it("keeps the create disabled while the hosts load, and shows no host", async () => {
  const seen = stubHosts({ local: { ...LOCAL_ANSWERS, "/v1/hosts": () => undefined } })
  openNewDialog({ kind: "session" })
  await pickRepository(/src\/widgets/)
  describeWork("Fix the typo")

  expect(screen.getByLabelText("Loading hosts").getAttribute("data-slot")).toBe("skeleton")
  expect(screen.getByLabelText("Loading models").getAttribute("data-slot")).toBe("skeleton")
  const create = screen.getByRole("button", { name: "Create session" }) as HTMLButtonElement
  expect(create.disabled).toBe(true)
  expect(posted(seen)).toEqual([])
})

it("creates on a picked host whose sync failed, with no warning", async () => {
  useSettingsStore.setState({ hostFilter: "box" })
  const behind = { ...BOX, sync: { ...BOX.sync, state: "failed" as const, error: "disk full" } }
  const seen = stubHosts({ local: LOCAL_ANSWERS, box: BOX_ANSWERS }, [LOCAL, behind])
  openNewDialog({ kind: "goal" })
  await pickRepository(/box\/widgets/)
  await pickModel(BOX_MODEL.id)
  const box = await dialog("goal")
  expect(within(box).queryByRole("alert")).toBeNull()
  expect(box.textContent).not.toMatch(/sync|disk full/)
  describeWork("On box")
  submit("goal")
  await waitFor(() => expect(posted(seen)).toHaveLength(1))
  await closed()
})

it("names the host of a goal created on a named host, and offers all hosts when the pick leaves it out", async () => {
  toasted.mockClear()
  useSettingsStore.setState({ hostFilter: "local" })
  stubHosts({ local: LOCAL_ANSWERS, box: BOX_ANSWERS })
  openNewDialog({ kind: "goal" })
  await choose("Host", "box")
  await pickRepository(/box\/widgets/)
  await pickModel(BOX_MODEL.id)
  describeWork("Fresh")
  submit("goal")

  await waitFor(() => expect(toasted).toHaveBeenCalled())
  const [title, options] = toasted.mock.calls[0] ?? []
  expect(title).toBe("Goal created")
  expect(contentOf(options?.description)).toBe("On box on box")
  expect(options?.action.label).toBe("Show all hosts")
  act(() => options?.action.onClick())
  expect(useSettingsStore.getState().hostFilter).toBe("")
})
