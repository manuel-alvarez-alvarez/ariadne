// @vitest-environment jsdom

/** The AI Gateways screen (042, rule 23), over `/v1/ai-gateways` of `local`. */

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

function mount() {
  return renderScreen(
    <>
      <Toaster />
      <AiGatewaysPage />
    </>,
  )
}

/** The name, base URL and key cells of each gateway row. */
function rows(): string[][] {
  return within(screen.getByRole("table"))
    .getAllByRole("row")
    .slice(1)
    .map((row) =>
      within(row)
        .getAllByRole("cell")
        .slice(0, 3)
        .map((cell) => cell.textContent ?? ""),
    )
}

function type(label: string, value: string) {
  fireEvent.change(screen.getByLabelText(label), { target: { value } })
}

function writes(seen: Sent[]): Sent[] {
  return seen.filter((one) => one.method !== "GET")
}

it("shows a skeleton while the gateways load", () => {
  renderScreen(<AiGatewaysPage />)
  expect(
    screen.getByRole("table", { name: "AI Gateways" }).querySelectorAll("[data-table-loading]")
      .length,
  ).toBeGreaterThan(0)
})

it("lists each gateway and whether it has a key", async () => {
  stubDaemon([OFFICE, OMLX])
  mount()

  await waitFor(() =>
    expect(rows()).toEqual([
      ["office", "https://ai.example.com/v1", "set"],
      ["omlx", "http://127.0.0.1:8000/v1", "—"],
    ]),
  )
  expect(
    screen.getByRole("table", { name: "AI Gateways" }).querySelector("[data-table-loading]"),
  ).toBeNull()
})

it("follows ai_gateway_updated and ai_gateway_deleted", async () => {
  const gateways = [OFFICE]
  stubDaemon(gateways)
  const { queryClient } = mount()
  await waitFor(() => expect(rows()).toHaveLength(1))

  gateways.push(OMLX)
  act(() => {
    dispatchDomainEvent(queryClient, "local", { event: "ai_gateway_updated", data: OMLX })
  })
  await waitFor(() => expect(rows().map((row) => row[0])).toEqual(["office", "omlx"]))

  gateways.shift()
  act(() => {
    dispatchDomainEvent(queryClient, "local", { event: "ai_gateway_deleted", data: OFFICE })
  })
  await waitFor(() => expect(rows().map((row) => row[0])).toEqual(["omlx"]))
})

it("adds a gateway with its name, base URL and key", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = stubDaemon([], () => jsonResponse(OFFICE, 201))
  mount()

  await user.click(screen.getByRole("button", { name: "Add gateway" }))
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

  await user.click(screen.getByRole("button", { name: "Add gateway" }))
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

  await user.click(screen.getByRole("button", { name: "Add gateway" }))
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

  await user.click(screen.getByRole("button", { name: "Add gateway" }))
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

    await user.click(screen.getByRole("button", { name: "Add gateway" }))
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
  await user.click((await openRowMenu(name)).getByRole("menuitem", { name: "Edit" }))
  return await screen.findByRole("dialog")
}

async function save(user: ReturnType<typeof userEvent.setup>, dialog: HTMLElement) {
  await user.click(within(dialog).getByRole("button", { name: "Save changes" }))
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
}

it("edits a gateway and sends only the changed fields", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = stubDaemon([OFFICE], () => jsonResponse(OFFICE))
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
  const seen = stubDaemon([OFFICE])
  mount()

  await save(user, await openEdit(user, "office"))
  expect(writes(seen)).toEqual([])
})

it('clears the key with api_key ""', async () => {
  const user = userEvent.setup({ delay: null })
  const seen = stubDaemon([OFFICE], () => jsonResponse({ ...OFFICE, api_key_set: false }))
  mount()

  const dialog = await openEdit(user, "office")
  await user.click(within(dialog).getByRole("checkbox", { name: "Clear key" }))
  expect((screen.getByLabelText("API key") as HTMLInputElement).disabled).toBe(true)
  await save(user, dialog)

  expect(writes(seen).map((one) => one.body)).toEqual([{ base_url: OFFICE.base_url, api_key: "" }])
})

it("offers no Clear key for a gateway with no key", async () => {
  const user = userEvent.setup({ delay: null })
  stubDaemon([OMLX])
  mount()

  const dialog = await openEdit(user, "omlx")
  expect(within(dialog).queryByRole("checkbox")).toBeNull()
  expect((screen.getByLabelText("API key") as HTMLInputElement).placeholder).not.toBe("unchanged")
})

it("removes a gateway after a confirmation", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = stubDaemon([OFFICE], () => new Response(null, { status: 204 }))
  mount()

  await user.click((await openRowMenu("office")).getByRole("menuitem", { name: "Remove" }))
  const dialog = await screen.findByRole("dialog")
  expect(writes(seen)).toEqual([])
  await user.click(within(dialog).getByRole("button", { name: "Remove gateway" }))

  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
  expect(writes(seen)).toEqual([{ method: "DELETE", path: "/v1/ai-gateways/office", body: null }])
})

it("shows the error of a failed removal in a toast", async () => {
  const user = userEvent.setup({ delay: null })
  stubDaemon([OFFICE], () => errorResponse(404, "unknown_ai_gateway", "unknown AI gateway"))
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
  { id: "plain", model_type: null, decision: false, details: {} },
]

/** Opens the models of omlx, and answers their table. */
async function openModels(user: ReturnType<typeof userEvent.setup>) {
  await user.click((await openRowMenu("omlx")).getByRole("menuitem", { name: "Show models" }))
  return await screen.findByRole("table", { name: "Models of omlx" })
}

it("marks the decision models of a gateway", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = stubDaemon([OMLX], () => jsonResponse({ items: MODELS }))
  mount()
  await screen.findByRole("button", { name: "Actions for omlx" })
  expect(seen.map((one) => one.path)).toEqual(["/v1/ai-gateways"])

  const table = await openModels(user)

  await within(table).findByRole("row", { name: "d3-ultra" })
  const [head, ...body] = within(table).getAllByRole("row")
  expect([...(head?.children ?? [])].map((cell) => cell.textContent)).toEqual([
    "Model",
    "Type",
    "Context",
    "Owner",
    "Actions",
  ])
  expect(body.map((row) => [...row.children].map((cell) => cell.textContent))).toEqual([
    ["d3-ultra", "decision", "262k", "omlx", ""],
    ["qwen", "llm", "8.2k", "—", ""],
    ["plain", "—", "—", "—", ""],
  ])
  expect(body.map((row) => row.querySelector('[data-slot="badge"]')?.textContent ?? null)).toEqual([
    "decision",
    null,
    null,
  ])
  expect(seen.map((one) => one.path)).toContain("/v1/ai-gateways/omlx/models")

  await user.click((await openRowMenu("omlx")).getByRole("menuitem", { name: "Hide models" }))
  expect(screen.queryByRole("table", { name: "Models of omlx" })).toBeNull()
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
  const table = await openModels(user)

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

it("opens the panel from any cell of a model, and marks what the gateway does not say", async () => {
  const user = userEvent.setup({ delay: null })
  stubDaemon([OMLX], () => jsonResponse({ items: MODELS }))
  mount()
  const table = await openModels(user)

  const opener = await within(table).findByRole("row", { name: "plain" })
  await user.click(within(opener).getAllByRole("cell")[3] as HTMLElement)

  const panel = await screen.findByRole("dialog", { name: "plain" })
  expect(facts(panel)).toEqual({
    "Model ID": "plain",
    Gateway: "omlx",
    Type: "—",
    "Decision model": "No",
    "Context window": "—",
    Owner: "—",
    Created: "—",
  })

  await user.keyboard("{Escape}")
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
  await waitFor(() => expect(document.activeElement).toBe(opener))
})

it("says why a gateway does not answer", async () => {
  const user = userEvent.setup({ delay: null })
  stubDaemon([OMLX], () =>
    errorResponse(502, "ai_gateway_unreachable", "AI gateway omlx: connection refused"),
  )
  mount()

  await user.click((await openRowMenu("omlx")).getByRole("menuitem", { name: "Show models" }))

  const alert = await screen.findByRole("alert")
  expect(alert.textContent).toContain("AI gateway omlx: connection refused")
  expect(screen.queryByRole("table", { name: "Models of omlx" })).toBeNull()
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
  const table = await openModels(user)
  const menu = await openRowMenu("d3-ultra", table)
  expect(menu.getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
    "Open",
    "Set as default",
  ])
  await user.click(menu.getByRole("menuitem", { name: "Set as default" }))
  await within(table).findByText("default", { exact: true })
  expect(screen.queryByRole("dialog")).toBeNull()
  const clearMenu = await openRowMenu("d3-ultra", table)
  await user.click(clearMenu.getByRole("menuitem", { name: "Clear default" }))
  await waitFor(() => expect(within(table).queryByText("default", { exact: true })).toBeNull())
  expect(writes(seen)).toEqual([
    { method: "PUT", path: "/v1/decision-model", body: { gateway: "omlx", model: "d3-ultra" } },
    { method: "PUT", path: "/v1/decision-model", body: empty },
  ])
})

it("updates the matching gateway row when decision_model_updated arrives", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = stubDaemon([OMLX, OFFICE], () => jsonResponse({ items: MODELS }))
  const { queryClient } = mount()
  const omlx = await openModels(user)
  await user.click((await openRowMenu("office")).getByRole("menuitem", { name: "Show models" }))
  const office = await screen.findByRole("table", { name: "Models of office" })
  await within(omlx).findByRole("row", { name: "d3-ultra" })
  await within(office).findByRole("row", { name: "d3-ultra" })

  act(() => {
    dispatchDomainEvent(queryClient, "local", {
      event: "decision_model_updated",
      data: { gateway: "office", model: "d3-ultra" },
    })
  })
  await within(office).findByText("default", { exact: true })
  expect(within(omlx).queryByText("default", { exact: true })).toBeNull()

  act(() => {
    dispatchDomainEvent(queryClient, "local", {
      event: "decision_model_updated",
      data: { gateway: null, model: null },
    })
  })
  await waitFor(() => expect(within(office).queryByText("default", { exact: true })).toBeNull())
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
  const table = await openModels(user)
  await within(table).findByText("default", { exact: true })
  await user.click(
    (await openRowMenu("d3-ultra", table)).getByRole("menuitem", { name: "Clear default" }),
  )
  await waitFor(() => expect(within(table).queryByText("default", { exact: true })).toBeNull())
  expect(
    (await openRowMenu("d3-ultra", table)).getAllByRole("menuitem").map((item) => item.textContent),
  ).toEqual(["Open"])
  expect(writes(seen)).toEqual([{ method: "PUT", path: "/v1/decision-model", body: empty }])
})
