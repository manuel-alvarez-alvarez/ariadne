// @vitest-environment jsdom

/**
 * The New dialog across hosts. Every task is created on `local`, which owns its
 * repository and its workflow, and runs on the picked host, whose models it
 * takes.
 */

import { act, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, beforeEach, expect, it, vi } from "vitest"

import { type HostDto, qk } from "@/api"
import { useSettingsStore } from "@/stores/settings"
import { aModel, anEffort, aRepository, aStep, aTask, aWorkflow } from "@/test/fixtures"
import { errorResponse, jsonResponse } from "@/test/harness"
import {
  BOX,
  forgetHosts,
  heldBox,
  LOCAL,
  LOCAL_ORIGIN,
  type SeenRequest,
  stubHosts,
} from "@/test/hosts"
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

const toasted = vi.hoisted(() => vi.fn())
vi.mock("sonner", () => ({
  toast: { success: toasted, warning: vi.fn(), error: vi.fn(), dismiss: vi.fn() },
}))

const MODEL = aModel({ efforts: [anEffort({ id: "low" }), anEffort({ id: "high" })] })
const BOX_MODEL = aModel({ id: "claude-acp:opus", agent_id: "claude-acp" })
const DOWN: HostDto = { ...BOX, status: "down", error: "ssh: connection refused" }

const LOCAL_ANSWERS = {
  "/v1/repositories": [
    aRepository({ id: "r-local", path: "/src/widgets", default_workflow: "ship" }),
  ],
  "/v1/workflows": [aWorkflow({ name: "ship", steps: [aStep({ id: "build", title: "Build" })] })],
  "/v1/models": [MODEL],
  "/v1/skills": [],
  "/v1/acp-agents": [],
  "/v1/tasks": (_url: URL, request: Request) =>
    request.method === "POST"
      ? jsonResponse(aTask({ goal_id: null, title: "On box" }), 201)
      : undefined,
}
const BOX_ANSWERS = { "/v1/models": [BOX_MODEL], "/v1/acp-agents": [] }
const both = { local: LOCAL_ANSWERS, box: BOX_ANSWERS }

const posted = (seen: SeenRequest[]) => seen.filter((one) => one.method === "POST")
const body = (seen: SeenRequest[]) => JSON.parse(posted(seen)[0]?.body ?? "null")

/** The dialog with each setting, on `box`. */
async function filledOnBox() {
  const view = openNewDialog()
  await pickRepository(/src\/widgets/)
  await choose("Host", "box")
  await pickModel("Build", BOX_MODEL.id)
  describeWork("Far work")
  return view
}

beforeEach(() => {
  forgetChoices()
  toasted.mockClear()
})
afterEach(() => {
  forgetHosts()
  forgetChoices()
})

it("posts to the settings daemon with the host", async () => {
  const seen = stubHosts(both)
  await filledOnBox()
  submit()

  await closed()
  expect(posted(seen).map(({ origin, url }) => [origin, url.pathname])).toEqual([
    [LOCAL_ORIGIN, "/v1/tasks"],
  ])
  expect(body(seen)).toMatchObject({ repo_id: "r-local", host: "box", workflow: "ship" })
  expect(toasted).toHaveBeenCalledWith("Task created", { description: "On box on box" })
  // `box` was asked for its models and its agents alone.
  const reads = seen.filter(({ origin, url }) => origin !== LOCAL_ORIGIN && url.pathname)
  expect([...new Set(reads.map(({ url }) => url.pathname))].sort()).toEqual([
    "/v1/acp-agents",
    "/v1/models",
  ])
})

it("offers all hosts after a create on a host that the pick leaves out", async () => {
  useSettingsStore.setState({ hostFilter: "local" })
  stubHosts(both)
  await filledOnBox()
  submit()

  await closed()
  const [title, options] = toasted.mock.calls[0] ?? []
  expect(title).toBe("Task created")
  expect(options?.action.label).toBe("Show all hosts")
  act(() => options?.action.onClick())
  expect(useSettingsStore.getState().hostFilter).toBe("")
})

it("sends no host for a task on local", async () => {
  const seen = stubHosts(both)
  openNewDialog()
  expect(await shown("combobox", "Host")).toContain("local")
  await pickRepository(/src\/widgets/)
  await pickModel("Build", MODEL.id)
  describeWork("Near work")
  submit()
  await closed()
  expect(body(seen)).not.toHaveProperty("host")
  expect(toasted).toHaveBeenCalledWith("Task created", { description: "On box" })
})

it("sends nothing to a host that is down", async () => {
  const hosts = [LOCAL, BOX]
  const seen = stubHosts(both, hosts)
  const { queryClient } = await filledOnBox()

  hosts[1] = DOWN
  act(() => void queryClient.setQueryData(qk.hosts.list(), [...hosts]))
  const down = await screen.findByText(/cannot be reached: ssh: connection refused\./)
  expect(within(down).getByTitle("box").querySelector("svg")).toBeTruthy()
  expect(down.textContent).toContain("box cannot be reached")
  expect(await shown("combobox", "Host")).toContain("box")
  submit()
  expect(posted(seen)).toEqual([])

  hosts.pop()
  act(() => void queryClient.setQueryData(qk.hosts.list(), [...hosts]))
  await screen.findByText(/cannot be reached: it is no longer listed\./)
  expect(await shown("combobox", "Host")).toContain("box")
  submit()
  expect(posted(seen)).toEqual([])
})

it("creates on a picked host whose sync failed, with no warning", async () => {
  useSettingsStore.setState({ hostFilter: "box" })
  const behind = { ...BOX, sync: { ...BOX.sync, state: "failed" as const, error: "disk full" } }
  const seen = stubHosts(both, [LOCAL, behind])
  await filledOnBox()
  const box = await dialog()
  expect(within(box).queryByRole("alert")).toBeNull()
  expect(box.textContent).not.toMatch(/sync|disk full/)
  submit()
  await closed()
  expect(body(seen)).toMatchObject({ host: "box" })
})

it("opens on the host pick, and on local where that host cannot be reached", async () => {
  useSettingsStore.setState({ hostFilter: "box" })
  stubHosts(both)
  const view = openNewDialog()
  expect(await shown("combobox", "Host")).toContain("box")

  view.rerender(null)
  forgetHosts()
  stubHosts(both, [LOCAL, DOWN])
  openNewDialog()
  expect(await shown("combobox", "Host")).toContain("local")
})

it("offers the ready hosts alone", async () => {
  const user = userEvent.setup({ delay: null })
  stubHosts(both, [LOCAL, BOX, { ...DOWN, name: "cold" }])
  openNewDialog()

  await user.click(await screen.findByRole("combobox", { name: "Host" }))
  const names = (await screen.findAllByRole("option")).map((option) => option.textContent)
  expect(names).toEqual(["local", "box"])
})

it("shows the load of each host in the list, and keeps a held host selectable", async () => {
  const user = userEvent.setup({ delay: null })
  stubHosts(both, [LOCAL, heldBox()])
  openNewDialog()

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

it("clears the model and the effort of each row when the host changes", async () => {
  stubHosts(both)
  openNewDialog()
  await pickRepository(/src\/widgets/)
  await pickModel("Build", MODEL.id, "high")
  expect(await shown("button", "Build runs on")).toContain("high")

  await choose("Host", "box")
  await waitFor(async () =>
    expect(await shown("button", "Build runs on")).toContain("Choose a model"),
  )
  // The repository and the workflow stay those of `local`, and the catalog is the host's.
  expect(screen.getByTitle("/src/widgets")).toBeTruthy()
  expect(await shown("combobox", "Workflow")).toContain("ship")
  await pickModel("Build", BOX_MODEL.id)
})

it("shows the daemon's reason when it refuses the host", async () => {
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
  await filledOnBox()
  submit()
  expect(await screen.findByText(/host box lacks repository acme\/widgets/)).toBeTruthy()
  expect(await dialog()).toBeTruthy()
})

it("keeps the create disabled while the hosts load, and shows no host", async () => {
  const seen = stubHosts({ local: { ...LOCAL_ANSWERS, "/v1/hosts": () => undefined } })
  openNewDialog()
  await pickRepository(/src\/widgets/)
  describeWork("Fix the typo")

  expect(screen.getByLabelText("Loading hosts").getAttribute("data-slot")).toBe("skeleton")
  expect(screen.getByLabelText("Loading agents").getAttribute("data-slot")).toBe("skeleton")
  const create = screen.getByRole("button", { name: "Create task" }) as HTMLButtonElement
  expect(create.disabled).toBe(true)
  submit()
  expect(posted(seen)).toEqual([])
})
