// @vitest-environment jsdom

/** The AI Gateways screen (042, rule 23), over `/v1/ai-gateways` of `local`. */

import { act, fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { expect, it } from "vitest"

import type { AiGatewayDto } from "@/api"
import { Toaster } from "@/components/ui/sonner"
import { dispatchDomainEvent } from "@/events/dispatch"
import { daemonFetch, errorResponse, jsonResponse, renderScreen } from "@/test/harness"
import { LOCAL } from "@/test/hosts"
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
function stubDaemon(gateways: AiGatewayDto[], answer: (sent: Sent) => Response = () => fail()) {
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
  expect(screen.getAllByLabelText("Loading AI gateways").length).toBeGreaterThan(0)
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
  expect(screen.queryByLabelText("Loading AI gateways")).toBeNull()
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
  await user.click(await screen.findByRole("button", { name: `Edit ${name}` }))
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

  await user.click(await screen.findByRole("button", { name: "Remove office" }))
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

  await user.click(await screen.findByRole("button", { name: "Remove office" }))
  const dialog = await screen.findByRole("dialog")
  await user.click(within(dialog).getByRole("button", { name: "Remove gateway" }))

  expect(await screen.findByText("Could not remove office")).toBeTruthy()
})

it("marks the decision models of a gateway", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = stubDaemon([OMLX], () =>
    jsonResponse({
      items: [
        { id: "d3-ultra", model_type: "decision", decision: true },
        { id: "qwen", model_type: "llm", decision: false },
        { id: "plain", model_type: null, decision: false },
      ],
    }),
  )
  mount()
  const show = await screen.findByRole("button", { name: "Models of omlx" })
  expect(seen.map((one) => one.path)).toEqual(["/v1/ai-gateways"])

  await user.click(show)

  const panel = await screen.findByRole("list", { name: "Models of omlx" })
  expect(
    within(panel)
      .getAllByRole("listitem")
      .map((item) => [...item.children].map((part) => part.textContent)),
  ).toEqual([
    ["d3-ultra", "decision", "decision"],
    ["qwen", "llm"],
    ["plain", "—"],
  ])
  expect(seen.map((one) => one.path)).toContain("/v1/ai-gateways/omlx/models")

  await user.click(show)
  expect(screen.queryByRole("list", { name: "Models of omlx" })).toBeNull()
})

it("says why a gateway does not answer", async () => {
  const user = userEvent.setup({ delay: null })
  stubDaemon([OMLX], () =>
    errorResponse(502, "ai_gateway_unreachable", "AI gateway omlx: connection refused"),
  )
  mount()

  await user.click(await screen.findByRole("button", { name: "Models of omlx" }))

  const alert = await screen.findByRole("alert")
  expect(alert.textContent).toBe("AI gateway omlx: connection refused")
  expect(screen.queryByRole("list", { name: "Models of omlx" })).toBeNull()
})
