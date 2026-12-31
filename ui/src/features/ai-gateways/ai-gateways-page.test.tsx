// @vitest-environment jsdom

/** The AI Gateways screen (ai-gateways, "AI Gateways page"), over `/v1/ai-gateways` of `local`. */

import { act, fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { expect, it } from "vitest"
import type { AiGatewayDto, AiGatewayModelDto } from "@/api"
import { Toaster } from "@/components/ui/sonner"
import { dispatchDomainEvent } from "@/events/dispatch"
import { daemonFetch, errorResponse, jsonResponse, renderScreen } from "@/test/harness"
import { LOCAL } from "@/test/hosts"
import { openRowMenu } from "@/test/row-menu"
import { AiGatewaysPage } from "./ai-gateways-page"

const OMLX: AiGatewayDto = {
  name: "omlx",
  base_url: "http://127.0.0.1:8000/v1",
  api_key_set: false,
  coding_models: [],
  created_at: "2026-12-28T00:00:00Z",
  updated_at: "2026-12-28T00:00:00Z",
}
const OFFICE: AiGatewayDto = {
  ...OMLX,
  name: "office",
  base_url: "https://ai.example.com/v1",
  api_key_set: true,
}

interface Sent {
  method: string
  path: string
  body: unknown
}

/**
 * The daemon: the list of `gateways` on GET, and `answer` for every other
 * request. Returns each request it saw.
 */
function stubDaemon(
  gateways: AiGatewayDto[],
  answer: (sent: Sent) => Response = () => fail(),
  readDefault = () => jsonResponse({ gateway: null, model: null }),
) {
  const seen: Sent[] = []
  daemonFetch.mockImplementation(async (input: Request) => {
    const raw = await input.text()
    const path = new URL(input.url).pathname
    if (path === "/v1/hosts") return jsonResponse([LOCAL])
    const sent = {
      method: input.method,
      path,
      body: raw ? JSON.parse(raw) : null,
    }
    seen.push(sent)
    if (sent.method === "GET" && sent.path === "/v1/ai-gateways") return jsonResponse(gateways)
    if (sent.method === "GET" && sent.path === "/v1/decision-model") {
      return readDefault()
    }
    return answer(sent)
  })
  return seen
}

function fail(): Response {
  throw new Error("unexpected request")
}

/** `answer` for a write, and an empty model list for each read of a section. */
function withModels(answer: (sent: Sent) => Response) {
  return (sent: Sent) => (sent.method === "GET" ? jsonResponse({ items: [] }) : answer(sent))
}

function mount() {
  return renderScreen(
    <>
      <Toaster />
      <AiGatewaysPage />
    </>,
  )
}

/** The name of each gateway section, in order. */
function names(): (string | null)[] {
  return screen.queryAllByRole("heading", { level: 2 }).map((heading) => heading.textContent)
}

/** The section of gateway `name`. */
async function section(name: string) {
  return await screen.findByRole("region", { name })
}

/** The accessible names of the pills in `element`, in order. */
function pillNames(element: Element): (string | null)[] {
  return [...element.querySelectorAll('[role="group"][aria-label]')].map((pill) =>
    pill.getAttribute("aria-label"),
  )
}

/** The header of gateway `name`. */
async function headerOf(name: string): Promise<HTMLElement> {
  return (await section(name)).querySelector("header") as HTMLElement
}

/** The pills in the header of gateway `name`. */
async function headerPills(name: string): Promise<(string | null)[]> {
  return pillNames(await headerOf(name))
}

/** The header's "Add gateway", which the empty state repeats below. */
function addButton(): HTMLElement {
  return screen.getAllByRole("button", { name: "Add gateway" })[0] as HTMLElement
}

function type(label: string, value: string) {
  fireEvent.change(screen.getByLabelText(label), { target: { value } })
}

function writes(seen: Sent[]): Sent[] {
  return seen.filter((one) => one.method !== "GET")
}

it("shows a skeleton while the gateways load", async () => {
  stubDaemon([OMLX], () => jsonResponse({ items: [] }))
  mount()
  expect(screen.getByRole("status", { name: "Loading AI gateways" })).toBeTruthy()
  expect(screen.queryByText("No AI gateways")).toBeNull()

  await section("omlx")
  expect(screen.queryByRole("status", { name: "Loading AI gateways" })).toBeNull()
})

it("shows one section for each gateway, with its base URL, key state and counts", async () => {
  stubDaemon([{ ...OFFICE, coding_models: ["qwen", "plain"] }, OMLX], ({ path }) =>
    jsonResponse({ items: path.includes("/office/") ? MODELS : MODELS.slice(0, 1) }),
  )
  mount()

  await waitFor(async () =>
    expect(await headerPills("office")).toEqual(["Key: Set", "Models: 3", "Coding models: 2"]),
  )
  await waitFor(async () =>
    expect(await headerPills("omlx")).toEqual(["Key: None", "Models: 1", "Coding models: 0"]),
  )
  // A header has no column headings, so a word stands before each pill.
  const words = (await headerOf("office")).querySelectorAll("[data-pill-word]")
  expect([...words].map((word) => word.textContent)).toEqual(["Key", "Models", "Coding"])
  expect(names()).toEqual(["office", "omlx"])
  expect(within(await section("office")).getByText("https://ai.example.com/v1")).toBeTruthy()
  expect(within(await section("omlx")).getByText("http://127.0.0.1:8000/v1")).toBeTruthy()
  // Each section holds the table of its own models, and no table holds another.
  for (const name of ["office", "omlx"]) {
    expect(
      within(await section(name)).getByRole("table", { name: `Models of ${name}` }),
    ).toBeTruthy()
  }
  expect(screen.getAllByRole("table")).toHaveLength(2)
  expect(document.querySelector("table table")).toBeNull()
})

it("shows an empty state with Add gateway when there is no gateway", async () => {
  const user = userEvent.setup({ delay: null })
  stubDaemon([])
  mount()

  const empty = (await screen.findByText("No AI gateways")).parentElement as HTMLElement
  const add = within(empty).getByRole("button", { name: "Add gateway" })
  await user.click(add)
  await screen.findByRole("dialog", { name: "Add gateway" })
  await user.keyboard("{Escape}")
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
  await waitFor(() => expect(document.activeElement).toBe(add))
})

it("says why the gateways do not load, and reads them again on Retry", async () => {
  const user = userEvent.setup({ delay: null })
  let down = true
  daemonFetch.mockImplementation(async (input: Request) => {
    const { pathname } = new URL(input.url)
    if (pathname === "/v1/hosts") return jsonResponse([LOCAL])
    if (pathname === "/v1/decision-model") return jsonResponse({ gateway: null, model: null })
    if (pathname !== "/v1/ai-gateways") return jsonResponse({ items: [] })
    return down ? errorResponse(500, "internal", "the store is locked") : jsonResponse([OMLX])
  })
  mount()

  const alert = await screen.findByRole("alert")
  // `local` alone is read, so the title names no host.
  expect(within(alert).getByText("Could not load the AI gateways")).toBeTruthy()
  expect(alert.textContent).toContain("the store is locked")
  expect(screen.queryByText("No AI gateways")).toBeNull()

  down = false
  await user.click(within(alert).getByRole("button", { name: "Retry" }))
  await section("omlx")
  expect(screen.queryByRole("alert")).toBeNull()
})

it("keeps the sections under a warning when a later read of the gateways fails", async () => {
  let down = false
  daemonFetch.mockImplementation(async (input: Request) => {
    const { pathname } = new URL(input.url)
    if (pathname === "/v1/hosts") return jsonResponse([LOCAL])
    if (pathname === "/v1/decision-model") return jsonResponse({ gateway: null, model: null })
    if (pathname !== "/v1/ai-gateways") return jsonResponse({ items: [] })
    return down ? errorResponse(500, "internal", "the store is locked") : jsonResponse([OMLX])
  })
  const { queryClient } = mount()
  await section("omlx")

  down = true
  act(() => {
    dispatchDomainEvent(queryClient, "local", { event: "ai_gateway_updated", data: OMLX })
  })
  expect(await screen.findByText("Could not refresh the AI gateways")).toBeTruthy()
  expect(names()).toEqual(["omlx"])
})

it("says once that the default decision model does not load", async () => {
  stubDaemon(
    [OFFICE, OMLX],
    () => jsonResponse({ items: MODELS }),
    () => errorResponse(500, "internal", "the store is locked"),
  )
  mount()

  const alerts = await screen.findAllByRole("alert")
  expect(alerts.map((alert) => alert.textContent)).toEqual([
    "Could not load the default decision model: the store is locked (internal)",
  ])
  // Neither value is known, so the menu offers no default and the cell no pill.
  const table = await screen.findByRole("table", { name: "Models of omlx" })
  await within(table).findByRole("row", { name: "d3-ultra" })
  await waitFor(() => expect(ariadneUse(table, "d3-ultra")).toBe("—"))
  expect(await headerPills("omlx")).not.toContain("Default decision model: d3-ultra")
})

it("folds and opens a section, and reads its models again when it opens", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = stubDaemon([OMLX], () => jsonResponse({ items: MODELS }))
  mount()
  await findModels()
  const reads = () => seen.filter((one) => one.path === "/v1/ai-gateways/omlx/models").length
  expect(reads()).toBe(1)

  const collapse = screen.getByRole("button", { name: "Collapse omlx" })
  expect(collapse.getAttribute("aria-expanded")).toBe("true")
  await user.click(collapse)
  expect(screen.queryByRole("table")).toBeNull()
  const expand = screen.getByRole("button", { name: "Expand omlx" })
  expect(expand.getAttribute("aria-expanded")).toBe("false")
  expect(document.activeElement).toBe(expand)
  // A folded section still says what its gateway lists.
  expect(await headerPills("omlx")).toEqual(["Key: None", "Models: 3", "Coding models: 0"])

  await user.keyboard("{Enter}")
  await findModels()
  await waitFor(() => expect(reads()).toBe(2))
})

it("follows ai_gateway_updated and ai_gateway_deleted", async () => {
  const gateways = [OFFICE]
  stubDaemon(gateways, () => jsonResponse({ items: [] }))
  const { queryClient } = mount()
  await waitFor(() => expect(names()).toEqual(["office"]))

  gateways.push(OMLX)
  act(() => {
    dispatchDomainEvent(queryClient, "local", { event: "ai_gateway_updated", data: OMLX })
  })
  await waitFor(() => expect(names()).toEqual(["office", "omlx"]))

  const moved = { ...OMLX, base_url: "http://10.0.0.2:8000/v1", api_key_set: true }
  gateways[1] = moved
  act(() => {
    dispatchDomainEvent(queryClient, "local", { event: "ai_gateway_updated", data: moved })
  })
  await within(await section("omlx")).findByText("http://10.0.0.2:8000/v1")
  expect(await headerPills("omlx")).toContain("Key: Set")

  gateways.shift()
  act(() => {
    dispatchDomainEvent(queryClient, "local", { event: "ai_gateway_deleted", data: OFFICE })
  })
  await waitFor(() => expect(names()).toEqual(["omlx"]))
})

it("adds a gateway with its name, base URL and key", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = stubDaemon([], () => jsonResponse(OFFICE, 201))
  mount()

  await user.click(addButton())
  const dialog = await screen.findByRole("dialog")
  type("Name", "office")
  type("Base URL", "https://ai.example.com/v1")
  type("API key", "s3cret")
  await user.click(within(dialog).getByRole("button", { name: "Add gateway" }))

  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
  expect(writes(seen)).toEqual([
    {
      method: "POST",
      path: "/v1/ai-gateways",
      body: { name: "office", base_url: "https://ai.example.com/v1", api_key: "s3cret" },
    },
  ])
})

it("sends no api_key for a new gateway with an empty one", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = stubDaemon([], () => jsonResponse(OMLX, 201))
  mount()

  await user.click(addButton())
  const dialog = await screen.findByRole("dialog")
  type("Name", "omlx")
  type("Base URL", OMLX.base_url)
  await user.click(within(dialog).getByRole("button", { name: "Add gateway" }))

  await waitFor(() => expect(writes(seen)).toHaveLength(1))
  expect(writes(seen)[0]?.body).toEqual({ name: "omlx", base_url: OMLX.base_url })
})

it.each([
  ["name", "Name"],
  ["base_url", "Base URL"],
  ["api_key", "API key"],
])("shows a 400 that names %s under that field", async (field, label) => {
  const user = userEvent.setup({ delay: null })
  // The gateway name is "key_url": only the field after it may decide.
  const message = `ai_gateways.key_url.${field}: is not valid`
  stubDaemon([], () => errorResponse(400, "bad_request", message))
  mount()

  await user.click(addButton())
  const dialog = await screen.findByRole("dialog")
  type("Name", "key_url")
  await user.click(within(dialog).getByRole("button", { name: "Add gateway" }))

  const input = screen.getByLabelText(label)
  await waitFor(() => expect(input.getAttribute("aria-invalid")).toBe("true"))
  const group = input.closest('[data-slot="field"]') as HTMLElement
  expect(within(group).getByRole("alert").textContent).toContain(message)
  expect(dialog.querySelectorAll('[aria-invalid="true"]')).toHaveLength(1)
})

it("shows a taken name under the name field", async () => {
  const user = userEvent.setup({ delay: null })
  stubDaemon([], () => errorResponse(409, "conflict", "AI gateway omlx already exists"))
  mount()

  await user.click(addButton())
  const dialog = await screen.findByRole("dialog")
  await user.click(within(dialog).getByRole("button", { name: "Add gateway" }))

  await waitFor(() =>
    expect(screen.getByLabelText("Name").getAttribute("aria-invalid")).toBe("true"),
  )
  expect(within(dialog).getByText(/already exists/)).toBeTruthy()
})

it.each(["my.gateway", "http://127.0.0.1:8000/v1"])(
  "shows the 400 of the refused name %s under the name field",
  async (name) => {
    const user = userEvent.setup({ delay: null })
    const message = `ai_gateways.${name}.name: is not valid`
    stubDaemon([], () => errorResponse(400, "bad_request", message))
    mount()

    await user.click(addButton())
    const dialog = await screen.findByRole("dialog")
    type("Name", name)
    await user.click(within(dialog).getByRole("button", { name: "Add gateway" }))

    await waitFor(() =>
      expect(screen.getByLabelText("Name").getAttribute("aria-invalid")).toBe("true"),
    )
  },
)

/** Opens the edit dialog of `name`. */
async function openEdit(user: ReturnType<typeof userEvent.setup>, name: string) {
  await user.click(await screen.findByRole("button", { name: `Edit ${name}` }))
  return await screen.findByRole("dialog")
}

async function save(user: ReturnType<typeof userEvent.setup>, dialog: HTMLElement) {
  await user.click(within(dialog).getByRole("button", { name: "Save changes" }))
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
}

it("edits a gateway and sends only the changed fields", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = stubDaemon(
    [OFFICE],
    withModels(() => jsonResponse(OFFICE)),
  )
  mount()

  const dialog = await openEdit(user, "office")
  expect((screen.getByLabelText("Name") as HTMLInputElement).readOnly).toBe(true)
  const key = screen.getByLabelText("API key") as HTMLInputElement
  expect([key.value, key.placeholder]).toEqual(["", "unchanged"])
  type("Base URL", "https://other.example.com/v1")
  await save(user, dialog)

  const again = await openEdit(user, "office")
  type("API key", "n3w")
  await save(user, again)

  // `PUT` writes the whole row, so the base URL goes with a new key.
  expect(writes(seen)).toEqual([
    {
      method: "PUT",
      path: "/v1/ai-gateways/office",
      body: { base_url: "https://other.example.com/v1" },
    },
    {
      method: "PUT",
      path: "/v1/ai-gateways/office",
      body: { base_url: "https://ai.example.com/v1", api_key: "n3w" },
    },
  ])
})

it("writes nothing when an edit changes nothing", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = stubDaemon(
    [OFFICE],
    withModels(() => fail()),
  )
  mount()

  await save(user, await openEdit(user, "office"))
  expect(writes(seen)).toEqual([])
})

it('clears the key with api_key ""', async () => {
  const user = userEvent.setup({ delay: null })
  const seen = stubDaemon(
    [OFFICE],
    withModels(() => jsonResponse({ ...OFFICE, api_key_set: false })),
  )
  mount()

  const dialog = await openEdit(user, "office")
  await user.click(within(dialog).getByRole("checkbox", { name: "Clear key" }))
  expect((screen.getByLabelText("API key") as HTMLInputElement).disabled).toBe(true)
  await save(user, dialog)

  expect(writes(seen).map((one) => one.body)).toEqual([{ base_url: OFFICE.base_url, api_key: "" }])
})

it("offers no Clear key for a gateway with no key", async () => {
  const user = userEvent.setup({ delay: null })
  stubDaemon(
    [OMLX],
    withModels(() => fail()),
  )
  mount()

  const dialog = await openEdit(user, "omlx")
  expect(within(dialog).queryByRole("checkbox")).toBeNull()
  expect((screen.getByLabelText("API key") as HTMLInputElement).placeholder).not.toBe("unchanged")
})

it("removes a gateway after a confirmation", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = stubDaemon(
    [OFFICE],
    withModels(() => new Response(null, { status: 204 })),
  )
  mount()

  await user.click((await openRowMenu("office")).getByRole("menuitem", { name: "Remove" }))
  const dialog = await screen.findByRole("dialog")
  expect(writes(seen)).toEqual([])
  await user.click(within(dialog).getByRole("button", { name: "Remove gateway" }))

  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
  expect(writes(seen)).toEqual([{ method: "DELETE", path: "/v1/ai-gateways/office", body: null }])
})

it("gives the focus back to the control that opened each dialog", async () => {
  const user = userEvent.setup({ delay: null })
  stubDaemon(
    [OFFICE],
    withModels(() => fail()),
  )
  mount()
  const edit = await screen.findByRole("button", { name: "Edit office" })
  const menu = screen.getByRole("button", { name: "Actions for office" })

  async function dismiss(opener: HTMLElement) {
    await screen.findByRole("dialog")
    await user.keyboard("{Escape}")
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
    await waitFor(() => expect(document.activeElement).toBe(opener))
  }
  await user.click(edit)
  await dismiss(edit)
  const items = await openRowMenu("office")
  expect(items.getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Remove"])
  await user.click(items.getByRole("menuitem", { name: "Remove" }))
  await dismiss(menu)
  const add = addButton()
  await user.click(add)
  await dismiss(add)
})

it("focuses Add gateway when the section of an open dialog goes away before it closes", async () => {
  const user = userEvent.setup({ delay: null })
  const gateways = [OFFICE]
  stubDaemon(
    gateways,
    withModels(() => fail()),
  )
  const { queryClient } = mount()
  const add = addButton()
  await openEdit(user, "office")

  gateways.shift()
  act(() => {
    dispatchDomainEvent(queryClient, "local", { event: "ai_gateway_deleted", data: OFFICE })
  })
  await waitFor(() => expect(screen.queryByText(OFFICE.base_url)).toBeNull())
  await user.keyboard("{Escape}")
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
  await waitFor(() => expect(document.activeElement).toBe(add))
})

it("shows the error of a failed removal in a toast", async () => {
  const user = userEvent.setup({ delay: null })
  stubDaemon(
    [OFFICE],
    withModels(() => errorResponse(404, "unknown_ai_gateway", "unknown AI gateway")),
  )
  mount()

  await user.click((await openRowMenu("office")).getByRole("menuitem", { name: "Remove" }))
  const dialog = await screen.findByRole("dialog")
  await user.click(within(dialog).getByRole("button", { name: "Remove gateway" }))

  expect(await screen.findByText("Could not remove office")).toBeTruthy()
})

const MODELS: AiGatewayModelDto[] = [
  {
    id: "d3-ultra",
    model_type: "decision",
    decision: true,
    details: {
      object: "model",
      owned_by: "omlx",
      created: 1_767_225_600,
      max_model_len: 262_144,
      loaded: false,
      pricing: { prompt: "0.1" },
    },
  },
  { id: "qwen", model_type: "llm", decision: false, details: { context_length: 8_192 } },
  {
    id: "plain",
    model_type: null,
    decision: false,
    details: { note: "", parent: null, downloads: 0 },
  },
]

/** One model of each type the coding selection tells apart. */
const TYPED: AiGatewayModelDto[] = [
  { id: "qwen", model_type: "llm", decision: false, details: {} },
  { id: "llava", model_type: "vlm", decision: false, details: {} },
  { id: "plain", model_type: null, decision: false, details: {} },
  { id: "d3-ultra", model_type: "decision", decision: true, details: {} },
  { id: "bge", model_type: "embedding", decision: false, details: {} },
]

/** The models table of omlx, once it holds the models. */
async function findModels() {
  const table = await screen.findByRole("table", { name: "Models of omlx" })
  await waitFor(() => expect(table.querySelector("[data-table-loading]")).toBeNull())
  return table
}

/** What each cell of a row says: its pills by name, else its text without the folded words. */
function cellsOf(row: Element): string[] {
  return [...row.children].map((cell) => {
    const pills = pillNames(cell)
    if (pills.length) return pills.join(", ")
    const copy = cell.cloneNode(true) as Element
    for (const word of copy.querySelectorAll("[data-pill-word]")) word.remove()
    return copy.textContent ?? ""
  })
}

/** The row of model `id` in the open table. */
function modelRow(table: HTMLElement, id: string): HTMLElement {
  return within(table).getByRole("row", { name: id })
}

/** The pill `name` in the row of model `id`, or null. */
function pillOf(table: HTMLElement, id: string, name: string): HTMLElement | null {
  return within(modelRow(table, id)).queryByRole("group", { name })
}

/** The hint that `pill` shows under the pointer. */
async function hintOf(user: ReturnType<typeof userEvent.setup>, pill: HTMLElement) {
  await user.hover(pill)
  const hint = await waitFor(() => {
    const found = document.querySelector('[data-slot="tooltip-content"]')
    if (!found) throw new Error("no hint")
    return found
  })
  const text = hint.textContent
  await user.unhover(pill)
  await waitFor(() => expect(document.querySelector('[data-slot="tooltip-content"]')).toBeNull())
  return text
}

it("shows the type, the use and the facts of each model in its row", async () => {
  stubDaemon([OMLX], () => jsonResponse({ items: MODELS }))
  mount()
  const table = await findModels()

  await waitFor(() => expect(pillOf(table, "d3-ultra", "Ariadne use: Not default")).toBeTruthy())
  const [head, ...body] = within(table).getAllByRole("row")
  expect([...(head?.children ?? [])].map((cell) => cell.textContent)).toEqual([
    "Model",
    "Type",
    "Context",
    "Owner",
    "Ariadne use",
    "Actions",
  ])
  expect(body.map(cellsOf)).toEqual([
    ["d3-ultra", "Type: Decision", "262k", "omlx", "Ariadne use: Not default", ""],
    ["qwen", "Type: Chat", "8.2k", "—", "Ariadne use: Not used", ""],
    ["plain", "Type: Chat", "—", "—", "Ariadne use: Not used", ""],
  ])
})

it("says in the hint of a Chat pill the type that the gateway gives", async () => {
  const user = userEvent.setup({ delay: null })
  stubDaemon([OMLX], () => jsonResponse({ items: TYPED }))
  mount()
  const table = await findModels()

  const types = TYPED.map(({ id }) => pillNames(modelRow(table, id))[0])
  expect(types).toEqual([
    "Type: Chat",
    "Type: Chat",
    "Type: Chat",
    "Type: Decision",
    "Type: embedding",
  ])
  const hints: (string | null)[] = []
  for (const [index, { id }] of TYPED.entries())
    hints.push(await hintOf(user, pillOf(table, id, types[index] as string) as HTMLElement))
  expect(hints).toEqual([
    "Type: ChatGateway type: llm",
    "Type: ChatGateway type: vlm",
    "Type: Chat",
    "Type: Decision",
    "Type: embedding",
  ])
})

/** The Ariadne use cell of the row of model `id`. */
function ariadneUse(table: HTMLElement, id: string): string | undefined {
  return cellsOf(modelRow(table, id))[4]
}

/** The labels of the menu of model `id` that change what Ariadne uses it for. */
async function selections(
  user: ReturnType<typeof userEvent.setup>,
  table: HTMLElement,
  id: string,
) {
  const menu = await openRowMenu(id, table)
  const items = menu.getAllByRole("menuitem").map((item) => item.textContent)
  await user.keyboard("{Escape}")
  await waitFor(() => expect(screen.queryByRole("menu")).toBeNull())
  return items.slice(1)
}

it.each([
  [
    "a chat model that is the stored default",
    "qwen",
    [
      [
        "qwen",
        "Ariadne use: Coding, Ariadne use: Default",
        ["Clear default", "Remove from coding"],
      ],
      ["llava", "Ariadne use: Not used", ["Use for coding"]],
      ["d3-ultra", "Ariadne use: Not default", ["Set as default"]],
      ["bge", "—", []],
    ],
  ],
  [
    "a model of another kind that is the stored default",
    "bge",
    [
      ["qwen", "Ariadne use: Coding", ["Remove from coding"]],
      ["llava", "Ariadne use: Not used", ["Use for coding"]],
      ["d3-ultra", "Ariadne use: Not default", ["Set as default"]],
      ["bge", "Ariadne use: Default", ["Clear default"]],
    ],
  ],
  [
    "a decision model that is the stored default",
    "d3-ultra",
    [
      ["qwen", "Ariadne use: Coding", ["Remove from coding"]],
      ["llava", "Ariadne use: Not used", ["Use for coding"]],
      ["d3-ultra", "Ariadne use: Default", ["Clear default"]],
      ["bge", "—", []],
    ],
  ],
] as const)(
  "shows one Ariadne use pill for each selection of the row menu, with %s",
  async (_what, model, expected) => {
    const user = userEvent.setup({ delay: null })
    stubDaemon(
      [{ ...OMLX, coding_models: ["qwen"] }],
      () => jsonResponse({ items: TYPED }),
      () => jsonResponse({ gateway: "omlx", model }),
    )
    mount()
    const table = await findModels()
    await within(table).findByRole("group", { name: "Ariadne use: Default" })

    for (const [id, cell, items] of expected) {
      expect([id, ariadneUse(table, id)]).toEqual([id, cell])
      expect([id, await selections(user, table, id)]).toEqual([id, items])
    }
  },
)

it("tints a selected value, mutes the others, and gives each value its own icon", async () => {
  stubDaemon(
    [{ ...OMLX, coding_models: ["qwen"] }],
    () => jsonResponse({ items: TYPED }),
    () => jsonResponse({ gateway: "omlx", model: "qwen" }),
  )
  mount()
  const table = await findModels()
  await within(table).findByRole("group", { name: "Ariadne use: Default" })

  const pills = [
    pillOf(table, "qwen", "Ariadne use: Coding"),
    pillOf(table, "qwen", "Ariadne use: Default"),
    pillOf(table, "llava", "Ariadne use: Not used"),
    pillOf(table, "d3-ultra", "Ariadne use: Not default"),
  ] as HTMLElement[]
  expect(pills.map((pill) => pill.classList.contains("bg-muted"))).toEqual([
    false,
    false,
    true,
    true,
  ])
  expect(pills[0]?.classList.contains("bg-status-done-soft")).toBe(true)
  expect(pills[1]?.classList.contains("bg-status-ready-soft")).toBe(true)
  const icons = pills.map((pill) => pill.querySelector("svg")?.getAttribute("class"))
  expect(new Set(icons).size).toBe(4)
})

it("states the fact and the value of each pill in its name and its hint", async () => {
  const user = userEvent.setup({ delay: null })
  stubDaemon(
    [{ ...OFFICE, coding_models: ["qwen"] }],
    () => jsonResponse({ items: TYPED }),
    () => jsonResponse({ gateway: "office", model: "d3-ultra" }),
  )
  mount()
  const table = await screen.findByRole("table", { name: "Models of office" })
  await within(table).findByRole("group", { name: "Ariadne use: Default" })

  const header = await headerOf("office")
  const names = ["Key: Set", "Models: 5", "Coding models: 1", "Default decision model: d3-ultra"]
  expect(pillNames(header)).toEqual(names)
  const pills = [
    ...names.map((name) => within(header).getByRole("group", { name })),
    pillOf(table, "qwen", "Ariadne use: Coding") as HTMLElement,
    pillOf(table, "llava", "Ariadne use: Not used") as HTMLElement,
    pillOf(table, "d3-ultra", "Ariadne use: Default") as HTMLElement,
  ]
  for (const pill of pills) expect(await hintOf(user, pill)).toBe(pill.getAttribute("aria-label"))
})

it("shows the Default pill in the header of the gateway that holds the default, folded or not", async () => {
  const user = userEvent.setup({ delay: null })
  stubDaemon(
    [OFFICE, OMLX],
    () => jsonResponse({ items: MODELS }),
    () => jsonResponse({ gateway: "office", model: "d3-ultra" }),
  )
  mount()
  const pill = "Default decision model: d3-ultra"
  await waitFor(async () => expect(await headerPills("office")).toContain(pill))
  await waitFor(async () => expect(await headerPills("omlx")).toContain("Models: 3"))
  expect(await headerPills("omlx")).not.toContain(pill)

  await user.click(screen.getByRole("button", { name: "Collapse office" }))
  expect(await headerPills("office")).toContain(pill)
})

it("holds the use of a decision model back until the default loads", async () => {
  daemonFetch.mockImplementation(async (input: Request) => {
    const { pathname } = new URL(input.url)
    if (pathname === "/v1/hosts") return jsonResponse([LOCAL])
    if (pathname === "/v1/ai-gateways") return jsonResponse([OMLX])
    if (pathname === "/v1/decision-model") return await new Promise<Response>(() => {})
    return jsonResponse({ items: MODELS })
  })
  mount()
  const table = await findModels()

  expect(within(table).getByLabelText("Loading the default of d3-ultra")).toBeTruthy()
  expect(ariadneUse(table, "d3-ultra")).toBe("")
  expect(ariadneUse(table, "qwen")).toBe("Ariadne use: Not used")
})

/** Each label of the open panel with its value. */
function facts(panel: HTMLElement): Record<string, string | null> {
  return Object.fromEntries(
    [...panel.querySelectorAll("dt")].map((label) => [
      label.textContent,
      label.nextElementSibling?.textContent ?? null,
    ]),
  )
}

it("shows the details of a model in a side panel", async () => {
  const user = userEvent.setup({ delay: null })
  stubDaemon([OMLX], () => jsonResponse({ items: MODELS }))
  mount()
  const table = await findModels()

  const opener = await within(table).findByRole("row", { name: "d3-ultra" })
  opener.focus()
  await user.keyboard("{Enter}")

  const panel = await screen.findByRole("dialog", { name: "d3-ultra" })
  const shown = facts(panel)
  expect(shown).toMatchObject({
    "Model ID": "d3-ultra",
    Gateway: "omlx",
    Type: "decision",
    "Decision model": "Yes",
    "Coding model": "No",
    "Context window": "262,144 tokens",
    Owner: "omlx",
    object: "model",
    loaded: "false",
  })
  expect(panel.querySelector("time")?.getAttribute("datetime")).toBe("2026-01-01T00:00:00.000Z")
  expect(JSON.parse(shown.pricing ?? "")).toEqual({ prompt: "0.1" })
  // A field with a fact of its own is not listed again under its raw name.
  expect(Object.keys(shown)).not.toContain("max_model_len")

  // The panel opens on its copy button, whose tooltip must not take the Escape.
  await waitFor(() =>
    expect(document.querySelector('[data-slot="tooltip-content"]')?.textContent).toBe(
      "Copy model id",
    ),
  )
  await user.keyboard("{Escape}")
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
  await waitFor(() => expect(document.activeElement).toBe(opener))
})

it("opens the panel from any cell of a model, and leaves out what the gateway does not say", async () => {
  const user = userEvent.setup({ delay: null })
  stubDaemon([OMLX], () => jsonResponse({ items: MODELS }))
  mount()
  const table = await findModels()

  const opener = await within(table).findByRole("row", { name: "plain" })
  await user.click(within(opener).getAllByRole("cell")[3] as HTMLElement)

  const panel = await screen.findByRole("dialog", { name: "plain" })
  expect(facts(panel)).toEqual({
    "Model ID": "plain",
    Gateway: "omlx",
    "Decision model": "No",
    "Coding model": "No",
    // A count of zero is a value; the empty fields beside it are not.
    downloads: "0",
  })

  await user.keyboard("{Escape}")
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
  await waitFor(() => expect(document.activeElement).toBe(opener))
})

it("says why a gateway does not answer", async () => {
  const user = userEvent.setup({ delay: null })
  let down = true
  stubDaemon([{ ...OMLX, coding_models: ["qwen"] }], () =>
    down
      ? errorResponse(502, "ai_gateway_unreachable", "AI gateway omlx: connection refused")
      : jsonResponse({ items: MODELS }),
  )
  mount()

  const alert = await within(await section("omlx")).findByRole("alert")
  expect(alert.textContent).toContain("AI gateway omlx: connection refused")
  expect(screen.queryByRole("table", { name: "Models of omlx" })).toBeNull()
  const header = await headerOf("omlx")
  // The gateway listed no models, but its coding models are stored here.
  expect(pillNames(header)).toEqual(["Key: None", "Models: Not answering", "Coding models: 1"])

  down = false
  await user.click(within(alert).getByRole("button", { name: "Retry" }))
  await findModels()
  expect(pillNames(header)).toEqual(["Key: None", "Models: 3", "Coding models: 1"])
})

it("shows the count of the coding models while the models load", async () => {
  const gateway = { ...OMLX, coding_models: ["qwen", "plain"] }
  daemonFetch.mockImplementation(async (input: Request) => {
    const { pathname } = new URL(input.url)
    if (pathname === "/v1/hosts") return jsonResponse([LOCAL])
    if (pathname === "/v1/ai-gateways") return jsonResponse([gateway])
    return await new Promise<Response>(() => {})
  })
  mount()

  expect(await headerPills("omlx")).toEqual(["Key: None", "Coding models: 2"])
  expect(screen.getByLabelText("Loading models of omlx")).toBeTruthy()
})

it("says that the models did not load when the daemon, not the gateway, fails", async () => {
  stubDaemon([OMLX], () => errorResponse(500, "internal", "the store is locked"))
  mount()

  const omlx = within(await section("omlx"))
  expect(await omlx.findByRole("group", { name: "Models: Not loaded" })).toBeTruthy()
  expect(omlx.queryByText("Not answering")).toBeNull()
})

it("sets and clears the default from the decision model row", async () => {
  const user = userEvent.setup({ delay: null })
  const empty = { gateway: null, model: null }
  let selection: unknown = empty
  const seen = stubDaemon(
    [OMLX],
    (sent) => {
      if (sent.method === "PUT") {
        selection = sent.body
        return jsonResponse(selection)
      }
      return jsonResponse({ items: MODELS })
    },
    () => jsonResponse(selection),
  )
  mount()
  const table = await findModels()
  const menu = await openRowMenu("d3-ultra", table)
  expect(menu.getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
    "Open",
    "Set as default",
  ])
  await user.click(menu.getByRole("menuitem", { name: "Set as default" }))
  await within(table).findByRole("group", { name: "Ariadne use: Default" })
  expect(screen.queryByRole("dialog")).toBeNull()
  const clearMenu = await openRowMenu("d3-ultra", table)
  await user.click(clearMenu.getByRole("menuitem", { name: "Clear default" }))
  await within(table).findByRole("group", { name: "Ariadne use: Not default" })
  expect(writes(seen)).toEqual([
    { method: "PUT", path: "/v1/decision-model", body: { gateway: "omlx", model: "d3-ultra" } },
    { method: "PUT", path: "/v1/decision-model", body: empty },
  ])
})

it("updates the matching row and header when decision_model_updated arrives", async () => {
  const seen = stubDaemon([OMLX, OFFICE], () => jsonResponse({ items: MODELS }))
  const { queryClient } = mount()
  const omlx = await findModels()
  const office = await screen.findByRole("table", { name: "Models of office" })
  await within(omlx).findByRole("row", { name: "d3-ultra" })
  await within(office).findByRole("row", { name: "d3-ultra" })

  act(() => {
    dispatchDomainEvent(queryClient, "local", {
      event: "decision_model_updated",
      data: { gateway: "office", model: "d3-ultra" },
    })
  })
  const pill = "Default decision model: d3-ultra"
  await within(office).findByRole("group", { name: "Ariadne use: Default" })
  expect(within(omlx).queryByRole("group", { name: "Ariadne use: Default" })).toBeNull()
  expect(await headerPills("office")).toContain(pill)
  expect(await headerPills("omlx")).not.toContain(pill)

  act(() => {
    dispatchDomainEvent(queryClient, "local", {
      event: "decision_model_updated",
      data: { gateway: null, model: null },
    })
  })
  await within(office).findByRole("group", { name: "Ariadne use: Not default" })
  expect(await headerPills("office")).not.toContain(pill)
  expect(writes(seen)).toEqual([])
})

it("can clear a stored default when its model stops being a decision model", async () => {
  const user = userEvent.setup({ delay: null })
  const empty = { gateway: null, model: null }
  let selection: unknown = { gateway: "omlx", model: "d3-ultra" }
  const seen = stubDaemon(
    [OMLX],
    (sent) => {
      if (sent.method === "PUT") {
        selection = sent.body
        return jsonResponse(selection)
      }
      return jsonResponse({
        items: [{ id: "d3-ultra", model_type: "llm", decision: false, details: {} }],
      })
    },
    () => jsonResponse(selection),
  )

  mount()
  const table = await findModels()
  await within(table).findByRole("group", { name: "Ariadne use: Default" })
  await user.click(
    (await openRowMenu("d3-ultra", table)).getByRole("menuitem", { name: "Clear default" }),
  )
  await waitFor(() =>
    expect(within(table).queryByRole("group", { name: "Ariadne use: Default" })).toBeNull(),
  )
  expect(
    (await openRowMenu("d3-ultra", table)).getAllByRole("menuitem").map((item) => item.textContent),
  ).toEqual(["Open", "Use for coding"])
  expect(writes(seen)).toEqual([{ method: "PUT", path: "/v1/decision-model", body: empty }])
})

/** The daemon over one gateway, which keeps the coding models written to it. */
function stubCoding(coding_models: string[], refuse?: () => Response) {
  const gateway = { ...OMLX, coding_models }
  const gateways = [gateway]
  const seen = stubDaemon(gateways, (sent) => {
    if (sent.method !== "PUT") return jsonResponse({ items: TYPED })
    if (refuse) return refuse()
    gateways[0] = { ...gateway, coding_models: (sent.body as { models: string[] }).models }
    return jsonResponse(gateways[0])
  })
  return seen
}

/** The models that the table shows as coding models. */
function codingModels(table: HTMLElement): string[] {
  return TYPED.map((model) => model.id).filter((id) => pillOf(table, id, "Ariadne use: Coding"))
}

/** Pick `name` in the row menu of model `id`. */
async function pickItem(
  user: ReturnType<typeof userEvent.setup>,
  table: HTMLElement,
  id: string,
  name: string,
) {
  await user.click((await openRowMenu(id, table)).getByRole("menuitem", { name }))
}

it("offers the coding control on chat models alone", async () => {
  const user = userEvent.setup({ delay: null })
  stubCoding([])
  mount()
  const table = await findModels()

  const offered: string[] = []
  for (const { id } of TYPED) {
    const menu = await openRowMenu(id, table)
    if (menu.queryByRole("menuitem", { name: /coding/ })) offered.push(id)
    await user.keyboard("{Escape}")
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull())
  }
  expect(offered).toEqual(["qwen", "llava", "plain"])
})

it("adds a model to the coding models and removes it, writing the whole list", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = stubCoding(["llava"])
  mount()
  const table = await findModels()
  expect(codingModels(table)).toEqual(["llava"])

  await pickItem(user, table, "qwen", "Use for coding")
  await waitFor(() => expect(codingModels(table)).toEqual(["qwen", "llava"]))

  await pickItem(user, table, "llava", "Remove from coding")
  await waitFor(() => expect(codingModels(table)).toEqual(["qwen"]))

  const path = "/v1/ai-gateways/omlx/coding-models"
  expect(writes(seen)).toEqual([
    { method: "PUT", path, body: { models: ["llava", "qwen"] } },
    { method: "PUT", path, body: { models: ["qwen"] } },
  ])
  // The control is its own action: it opens no side panel.
  expect(screen.queryByRole("dialog")).toBeNull()
})

it("leaves a stored model that is no longer a chat model out of a write", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = stubCoding(["gone", "bge", "llava"])
  mount()
  const table = await findModels()

  await pickItem(user, table, "qwen", "Use for coding")

  await waitFor(() => expect(writes(seen)).toHaveLength(1))
  expect(writes(seen)[0]?.body).toEqual({ models: ["llava", "qwen"] })
})

it("says why a write of the coding models is refused", async () => {
  const user = userEvent.setup({ delay: null })
  stubCoding([], () => errorResponse(400, "bad_request", "qwen is not a chat model of omlx"))
  mount()
  const table = await findModels()

  await pickItem(user, table, "qwen", "Use for coding")

  expect(await screen.findByText("qwen is not a chat model of omlx (bad_request)")).toBeTruthy()
  expect(codingModels(table)).toEqual([])
})

it("follows the coding models of ai_gateway_updated", async () => {
  const gateways = [OMLX]
  stubDaemon(gateways, () => jsonResponse({ items: TYPED }))
  const { queryClient } = mount()
  const table = await findModels()
  expect(codingModels(table)).toEqual([])

  const updated = { ...OMLX, coding_models: ["plain"] }
  gateways[0] = updated
  act(() => {
    dispatchDomainEvent(queryClient, "local", { event: "ai_gateway_updated", data: updated })
  })

  await waitFor(() => expect(codingModels(table)).toEqual(["plain"]))
  expect(await headerPills("omlx")).toContain("Coding models: 1")
})

it("says in the side panel that a model is a coding model", async () => {
  const user = userEvent.setup({ delay: null })
  stubCoding(["qwen"])
  mount()
  const table = await findModels()

  await user.click(modelRow(table, "qwen"))

  const panel = await screen.findByRole("dialog", { name: "qwen" })
  expect(facts(panel)["Coding model"]).toBe("Yes")
})
