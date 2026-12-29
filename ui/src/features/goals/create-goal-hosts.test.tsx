// @vitest-environment jsdom

/**
 * The goal dialog across hosts: it reads the host it creates on, the model
 * picker's host column picks that host, and a change of host reloads the
 * repositories, the workflows and the models of the new host. The picked
 * repositories stay, as the new host's checkouts of them.
 */

import { act, fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, beforeEach, expect, it, vi } from "vitest"
import { useSettingsStore } from "@/stores/settings"
import { aForge, aGoal, aModel, anEffort, aRepository, aWorkflow } from "@/test/fixtures"
import { jsonResponse, renderScreen } from "@/test/harness"
import { BOX, forgetHosts, heldBox, LOCAL, stubHosts } from "@/test/hosts"
import { contentOf } from "@/test/text-content"
import { CreateGoalDialog } from "./create-goal-dialog"

type ToastOptions = { description: string; action: { label: string; onClick: () => void } }
const toasted = vi.hoisted(() => vi.fn<(title: string, options?: ToastOptions) => void>())
vi.mock("sonner", () => ({ toast: { success: toasted, error: vi.fn(), dismiss: vi.fn() } }))

beforeEach(() => {
  localStorage.clear()
  useSettingsStore.setState({ goalStatusFilter: "", hostFilter: "" })
})

afterEach(() => {
  forgetHosts()
  useSettingsStore.setState({ hostFilter: "" })
})

it("opens the goal dialog on local under All", async () => {
  stubHosts({ box: {} })
  renderScreen(<CreateGoalDialog open onOpenChange={vi.fn()} />)

  const pin = await screen.findByRole("button", { name: "Orchestrator runs on" })
  await waitFor(() => expect(pin.textContent).toContain("local"))
  expect(screen.queryByRole("combobox", { name: "Host" })).toBeNull()
})

it("defaults the goal dialog to the picked host, and reads that host only", async () => {
  useSettingsStore.setState({ hostFilter: "box" })
  const seen = stubHosts({
    local: {
      "/v1/repositories": [aRepository({ id: "r-local", path: "/src/local-repo" })],
      "/v1/models": [aModel()],
      "/v1/workflows": [],
    },
    box: {
      "/v1/repositories": [aRepository({ id: "r-box", path: "/src/box-repo" })],
      "/v1/models": [aModel()],
      "/v1/workflows": [],
    },
  })
  renderScreen(<CreateGoalDialog open onOpenChange={vi.fn()} />)

  const pin = await screen.findByRole("button", { name: "Orchestrator runs on" })
  await waitFor(() => expect(pin.textContent).toContain("box"))
  await waitFor(() =>
    expect(reads(seen, "box")).toEqual(["/v1/models", "/v1/repositories", "/v1/workflows"]),
  )
  expect(reads(seen, "local")).toEqual([])
})

it("reloads the lists of the new host when the goal dialog's host changes", async () => {
  const user = userEvent.setup({ delay: null })
  useSettingsStore.setState({ hostFilter: "box" })
  const seen = stubHosts({
    local: { "/v1/repositories": [], "/v1/models": [], "/v1/workflows": [] },
    box: { "/v1/repositories": [], "/v1/models": [], "/v1/workflows": [] },
  })
  renderScreen(<CreateGoalDialog open onOpenChange={vi.fn()} />)

  await pickHost(user, "local")

  await waitFor(() =>
    expect(reads(seen, "local")).toEqual(["/v1/models", "/v1/repositories", "/v1/workflows"]),
  )
})

/** Pick `name` in the host column of the open goal dialog's pin picker. */
async function pickHost(user: ReturnType<typeof userEvent.setup>, name: string) {
  const dialog = await screen.findByRole("dialog", { name: "New goal" })
  await user.click(await within(dialog).findByRole("button", { name: "Orchestrator runs on" }))
  const hostsColumn = await screen.findByRole("listbox", { name: "Hosts" })
  await user.click(within(hostsColumn).getByText(name))
  await user.keyboard("{Escape}")
}

/** Pick `model` in the open goal dialog's pin picker. */
async function pickModel(user: ReturnType<typeof userEvent.setup>, id: string) {
  const dialog = await screen.findByRole("dialog", { name: "New goal" })
  await user.click(await within(dialog).findByRole("button", { name: "Orchestrator runs on" }))
  const models = await screen.findByRole("listbox", { name: "Models" })
  await user.click(within(models).getByText(id))
  await user.keyboard("{Escape}")
  return dialog
}

/** A model that can be run at `low` or `high`. */
const EFFORT_MODEL = aModel({ efforts: [anEffort({ id: "low" }), anEffort({ id: "high" })] })

it("clears the model and the effort when the goal dialog's host changes", async () => {
  const user = userEvent.setup({ delay: null })
  const answers = {
    "/v1/repositories": [aRepository({ id: "r-box", path: "/src/box-repo" })],
    "/v1/models": [EFFORT_MODEL],
    "/v1/workflows": [],
    "/v1/goals": (_url: URL, request: Request) =>
      request.method === "POST" ? jsonResponse(aGoal({ title: "On box" }), 201) : undefined,
  }
  stubHosts({ local: answers, box: answers })
  renderScreen(<CreateGoalDialog open onOpenChange={vi.fn()} />)
  const dialog = await screen.findByRole("dialog", { name: "New goal" })
  const pin = await within(dialog).findByRole("button", { name: "Orchestrator runs on" })

  // A model and an effort of it, on local.
  await user.click(pin)
  await user.click(
    within(await screen.findByRole("listbox", { name: "Models" })).getByText(EFFORT_MODEL.id),
  )
  await user.click(
    within(await screen.findByRole("listbox", { name: "Efforts" })).getByText("high", {
      selector: "[data-slot=option-label]",
    }),
  )
  await waitFor(() => expect(pin.textContent).toContain("high"))
  if (screen.queryByRole("listbox", { name: "Efforts" })) await user.keyboard("{Escape}")

  await pickHost(user, "box")

  await waitFor(() => expect(pin.textContent).not.toContain("claude-sonnet-5"))
  expect(pin.textContent).not.toContain("high")
  expect(within(dialog).getByRole("button", { name: "Create goal" }).hasAttribute("disabled")).toBe(
    true,
  )
})

it("sends no effort for a model picked again after the goal dialog's host changes", async () => {
  const user = userEvent.setup({ delay: null })
  const answers = {
    "/v1/repositories": [aRepository({ id: "r-box", path: "/src/box-repo" })],
    "/v1/models": [EFFORT_MODEL],
    "/v1/workflows": [],
    "/v1/goals": (_url: URL, request: Request) =>
      request.method === "POST" ? jsonResponse(aGoal({ title: "On box" }), 201) : undefined,
  }
  const seen = stubHosts({ local: answers, box: answers })
  renderScreen(<CreateGoalDialog open onOpenChange={vi.fn()} />)
  const dialog = await screen.findByRole("dialog", { name: "New goal" })
  await pickHost(user, "box")
  const pin = await within(dialog).findByRole("button", { name: "Orchestrator runs on" })
  await user.click(pin)
  await user.click(
    within(await screen.findByRole("listbox", { name: "Models" })).getByText(EFFORT_MODEL.id),
  )
  await user.keyboard("{Escape}")
  await user.click(await within(dialog).findByRole("combobox", { name: "Repositories" }))
  await user.click(await screen.findByText(/box-repo/))
  await user.keyboard("{Escape}")
  await user.type(within(dialog).getByRole("textbox", { name: "Title" }), "On box")
  await user.click(within(dialog).getByRole("button", { name: "Create goal" }))
  await waitFor(() => expect(seen.some((one) => one.method === "POST")).toBe(true))
  const body = JSON.parse(seen.find((one) => one.method === "POST")?.body ?? "{}")
  expect(body).toMatchObject({ model: EFFORT_MODEL.id })
  expect(body).not.toHaveProperty("effort")
})

async function createsWithNoWarning(state: "failed" | "pending", error: string | null) {
  const user = userEvent.setup({ delay: null })
  useSettingsStore.setState({ hostFilter: "box" })
  const behind = { ...BOX, sync: { ...BOX.sync, state, error } }
  let created = false
  stubHosts(
    {
      local: { "/v1/repositories": [], "/v1/models": [], "/v1/workflows": [] },
      box: {
        "/v1/repositories": [aRepository({ id: "r-box", path: "/src/box-repo" })],
        "/v1/models": [aModel()],
        "/v1/workflows": [],
        "/v1/goals": (_url: URL, request: Request) => {
          if (request.method !== "POST") return undefined
          created = true
          return jsonResponse(aGoal({ title: "On box" }), 201)
        },
      },
    },
    [LOCAL, behind],
  )
  renderScreen(<CreateGoalDialog open onOpenChange={vi.fn()} />)

  const dialog = await pickModel(user, aModel().id)
  expect(within(dialog).queryByRole("alert")).toBeNull()
  expect(dialog.textContent).not.toMatch(/sync|disk full/)
  await user.click(await within(dialog).findByRole("combobox", { name: "Repositories" }))
  await user.click(await screen.findByText(/box-repo/))
  await user.keyboard("{Escape}")
  await user.type(within(dialog).getByRole("textbox", { name: "Title" }), "On box")
  await user.click(within(dialog).getByRole("button", { name: "Create goal" }))
  await waitFor(() => expect(created).toBe(true))
}

it("shows no sync warning for a picked host whose sync is failed, and creates", () =>
  createsWithNoWarning("failed", "push refused: disk full"))

it("shows no sync warning for a picked host whose sync is pending, and creates", () =>
  createsWithNoWarning("pending", null))

it("names the host in the toast of a goal created on a named host, and offers all hosts when the pick leaves it out", async () => {
  const user = userEvent.setup({ delay: null })
  toasted.mockClear()
  useSettingsStore.setState({ hostFilter: "local" })
  stubHosts({
    local: { "/v1/repositories": [], "/v1/models": [], "/v1/workflows": [] },
    box: {
      "/v1/repositories": [aRepository({ id: "r-box", path: "/src/box-repo" })],
      "/v1/models": [aModel()],
      "/v1/workflows": [],
      "/v1/goals": (_url: URL, request: Request) =>
        request.method === "POST" ? jsonResponse(aGoal({ title: "Fresh goal" }), 201) : undefined,
    },
  })
  renderScreen(<CreateGoalDialog open onOpenChange={vi.fn()} />)
  const dialog = await screen.findByRole("dialog", { name: "New goal" })
  await pickHost(user, "box")
  await user.click(await within(dialog).findByRole("combobox", { name: "Repositories" }))
  await user.click(await screen.findByText(/box-repo/))
  await user.keyboard("{Escape}")
  await pickModel(user, aModel().id)
  await user.type(within(dialog).getByRole("textbox", { name: "Title" }), "Fresh goal")
  await user.click(within(dialog).getByRole("button", { name: "Create goal" }))

  await waitFor(() => expect(toasted).toHaveBeenCalled())
  const [title, options] = toasted.mock.calls[0] ?? []
  expect(title).toBe("Goal created")
  expect(contentOf(options?.description)).toBe("Fresh goal on box")
  expect(options?.action.label).toBe("Show all hosts")
  act(() => options?.action.onClick())
  expect(useSettingsStore.getState().hostFilter).toBe("")
})

/** Pick the repository whose path matches `path` in the open goal dialog. */
async function pickRepository(
  user: ReturnType<typeof userEvent.setup>,
  dialog: HTMLElement,
  path: RegExp,
) {
  await user.click(await within(dialog).findByRole("combobox", { name: "Repositories" }))
  await user.click(await screen.findByRole("option", { name: path }))
  await user.keyboard("{Escape}")
}

const WIDGETS = aForge({ name: "widgets" })

/** The dialog open on `local` with its one repository, `/src/widgets`, picked. */
async function withWidgetsPicked(boxRepositories: unknown[]) {
  const user = userEvent.setup({ delay: null })
  const lists = {
    "/v1/models": [aModel()],
    "/v1/workflows": [aWorkflow({ name: "wf-local" }), aWorkflow({ name: "wf-box" })],
  }
  const seen = stubHosts({
    local: {
      ...lists,
      "/v1/repositories": [
        aRepository({
          id: "r-local",
          path: "/src/widgets",
          forge: WIDGETS,
          default_workflow: "wf-local",
        }),
      ],
    },
    box: {
      ...lists,
      "/v1/repositories": boxRepositories,
      "/v1/goals": (_url: URL, request: Request) =>
        request.method === "POST" ? jsonResponse(aGoal({ title: "On box" }), 201) : undefined,
    },
  })
  renderScreen(<CreateGoalDialog open onOpenChange={vi.fn()} />)
  const dialog = await screen.findByRole("dialog", { name: "New goal" })
  await pickRepository(user, dialog, /src\/widgets/)
  await waitFor(() =>
    expect(within(dialog).getByRole("combobox", { name: "Workflow" }).textContent).toContain(
      "wf-local",
    ),
  )
  fireEvent.change(within(dialog).getByRole("textbox", { name: "Title" }), {
    target: { value: "On box" },
  })
  return { user, seen, dialog }
}

it("keeps the picked repository when the host changes, and creates on the new host's checkout of it", async () => {
  const { user, seen, dialog } = await withWidgetsPicked([
    aRepository({ id: "r-dev", path: "/box/dev", forge: WIDGETS, base_branch: "dev" }),
    aRepository({
      id: "r-box",
      path: "/box/widgets",
      forge: WIDGETS,
      default_workflow: "wf-box",
    }),
  ])

  await pickHost(user, "box")

  expect(await within(dialog).findByText("/box/widgets")).toBeTruthy()
  expect(within(dialog).queryByText("/src/widgets")).toBeNull()
  // The workflow starts again, from the new host's repository.
  await waitFor(() =>
    expect(within(dialog).getByRole("combobox", { name: "Workflow" }).textContent).toContain(
      "wf-box",
    ),
  )
  const fields = [...dialog.querySelectorAll("label")].map((label) => label.textContent)
  expect(fields.at(-1)).toBe("Orchestrator runs on")

  await pickModel(user, aModel().id)
  await user.click(within(dialog).getByRole("button", { name: "Create goal" }))
  await waitFor(() => expect(seen.some((one) => one.method === "POST")).toBe(true))
  const post = seen.find((one) => one.method === "POST")
  expect(post?.origin).toBe("http://box.test:7676")
  expect(JSON.parse(post?.body ?? "{}").repository_ids).toEqual(["r-box"])
})

it.each([
  [
    "another repository",
    [aRepository({ id: "r-other", path: "/box/other", forge: aForge({ name: "other" }) })],
  ],
  ["no repository", []],
])(
  "refuses to create on a host with %s in place of the picked one, and keeps the pick",
  async (_, there) => {
    const { user, seen, dialog } = await withWidgetsPicked(there)

    await pickHost(user, "box")
    await pickModel(user, aModel().id)

    const refusal = await within(dialog).findByRole("alert")
    expect(refusal.textContent).toContain("box has no checkout of acme/widgets")
    expect(within(dialog).getByText("/src/widgets")).toBeTruthy()
    const create = within(dialog).getByRole("button", { name: "Create goal" })
    expect(create.hasAttribute("disabled")).toBe(true)
    await user.type(
      within(dialog).getByRole("textbox", { name: "Title" }),
      "{Control>}{Enter}{/Control}",
    )
    expect(seen.some((one) => one.method === "POST")).toBe(false)

    // Back on the first host the pick is whole again.
    await pickHost(user, "local")
    await waitFor(() => expect(within(dialog).queryByRole("alert")).toBeNull())
    expect(within(dialog).getByText("/src/widgets")).toBeTruthy()
  },
)

it("matches a repository with no forge to none on another host, and names its path", async () => {
  const user = userEvent.setup({ delay: null })
  const lists = { "/v1/models": [aModel()], "/v1/workflows": [] }
  const plain = { path: "/src/plain", forge: null }
  stubHosts({
    local: { ...lists, "/v1/repositories": [aRepository({ id: "r-local", ...plain })] },
    box: { ...lists, "/v1/repositories": [aRepository({ id: "r-box", ...plain })] },
  })
  renderScreen(<CreateGoalDialog open onOpenChange={vi.fn()} />)
  const dialog = await screen.findByRole("dialog", { name: "New goal" })
  await pickRepository(user, dialog, /src\/plain/)

  await pickHost(user, "box")

  const refusal = await within(dialog).findByRole("alert")
  expect(refusal.textContent).toContain("box has no checkout of /src/plain")
})

it("matches one checkout to one of two picks made on different hosts, and names the other", async () => {
  const user = userEvent.setup({ delay: null })
  const lists = { "/v1/models": [aModel()], "/v1/workflows": [] }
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
      at: {
        "http://far.test:7676": { ...lists, "/v1/repositories": [checkout("far", "dev")] },
      },
    },
    [LOCAL, BOX, { ...BOX, name: "far", endpoint: "http://far.test:7676" }],
  )
  renderScreen(<CreateGoalDialog open onOpenChange={vi.fn()} />)
  const dialog = await screen.findByRole("dialog", { name: "New goal" })
  await pickRepository(user, dialog, /local\/main/)
  await pickHost(user, "box")
  await within(dialog).findByText("/box/main")
  await pickRepository(user, dialog, /box\/dev/)

  await pickHost(user, "far")

  // The checkout goes to the pick on its own branch.
  expect(await within(dialog).findByText("/far/dev")).toBeTruthy()
  expect(within(dialog).getByText("/local/main")).toBeTruthy()
  expect(within(dialog).getByRole("alert").textContent).toContain("far has no checkout of")
})

it("removes a picked repository that the new host lacks", async () => {
  const { user, dialog } = await withWidgetsPicked([])
  await pickHost(user, "box")

  await user.click(await within(dialog).findByRole("button", { name: "Remove /src/widgets" }))

  expect(within(dialog).queryByText("/src/widgets")).toBeNull()
  expect(within(dialog).queryByText(/has no checkout of/)).toBeNull()
})

/** The paths a host was asked to read, each once, sorted. */
function reads(seen: ReturnType<typeof stubHosts>, host: "local" | "box"): string[] {
  const origin = host === "box" ? "http://box.test:7676" : "http://127.0.0.1:7676"
  return [
    ...new Set(
      seen
        .filter((request) => request.origin === origin && request.url.pathname !== "/v1/hosts")
        .filter((request) => request.url.pathname !== "/v1/acp-agents")
        .map((request) => request.url.pathname),
    ),
  ].sort()
}

it("shows each host of the goal dialog's host column with its dot and summary line, and keeps a held host selectable", async () => {
  const user = userEvent.setup({ delay: null })
  const answers = { "/v1/repositories": [], "/v1/models": [aModel()], "/v1/workflows": [] }
  stubHosts({ local: answers, box: answers }, [LOCAL, heldBox()])
  renderScreen(<CreateGoalDialog open onOpenChange={vi.fn()} />)

  const dialog = await screen.findByRole("dialog", { name: "New goal" })
  await user.click(await within(dialog).findByRole("button", { name: "Orchestrator runs on" }))
  const hostsColumn = await screen.findByRole("listbox", { name: "Hosts" })
  const box = within(hostsColumn).getByRole("option", { name: /box/ })

  expect(within(box).getByRole("img", { name: "Load over limit" })).toBeTruthy()
  expect(within(box).getByText("CPU 40% · Mem 92% · Disk 120 GB free")).toBeTruthy()
  expect(within(box).getByText("New work waits: memory 92 %")).toBeTruthy()
  expect(box.getAttribute("aria-disabled")).not.toBe("true")
  // `local` has no sample: no dot and no summary line.
  const local = within(hostsColumn).getByRole("option", { name: /local/ })
  expect(within(local).queryByRole("img")).toBeNull()
  expect(within(local).queryByText(/CPU/)).toBeNull()

  await user.click(box)
  await waitFor(() =>
    expect(
      within(dialog).getByRole("button", { name: "Orchestrator runs on" }).textContent,
    ).toContain("box"),
  )
})
