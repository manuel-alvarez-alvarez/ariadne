// @vitest-environment jsdom

/**
 * The Permissions screen against a stubbed daemon.
 *
 * The AI tab: one card, one settings row. What is worth pinning is that every
 * fact of `GET /v1/permissions/ai` reaches the screen, that each control sends
 * only what it changed the moment it changed, that only decision models are
 * offered, and that a refusal is toasted with the daemon's own words rather
 * than swallowed.
 *
 * The Learned tab has its own test file (`learned-tab.test.tsx`); what belongs
 * here is only which tab the screen opens on and how the URL follows a switch
 * between them.
 */

import { fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { beforeEach, describe, expect, it } from "vitest"

import type { AiPermissionsStatusDto } from "@/api"
import { Toaster } from "@/components/ui/sonner"
import { anAiPermissionsStatus } from "@/test/fixtures"
import { daemonFetch, errorResponse, jsonResponse, renderScreen } from "@/test/harness"
import { TestPageHeader } from "@/test/page-header"
import { PermissionsPage } from "./permissions-page"

interface Recorded {
  method: string
  path: string
  body: Record<string, unknown> | null
}

let requests: Recorded[] = []
/** What the stub answers a write with: the row as it stands after that write. */
let current: AiPermissionsStatusDto = anAiPermissionsStatus()
/** The gateways the daemon has, each with what it answers its models with. */
let gateways: Record<string, () => Response> = {}

function lists(...models: { id: string; decision: boolean }[]) {
  return () =>
    jsonResponse({
      items: models.map(({ id, decision }) => ({
        id,
        decision,
        model_type: decision ? "decision" : "llm",
        details: {},
      })),
    })
}

const SELECTED = { gateway: "omlx", model: "d3-27b" } as const

/** The last write that went out, whatever it was. */
function lastWrite(): Recorded | undefined {
  return requests.filter((one) => one.method !== "GET").at(-1)
}

/**
 * The daemon: `GET /v1/permissions/ai` always answers the current row, so
 * the screen loads. A write merges its body into that row and answers the
 * result — or is refused, as `failure` says, which only ever applies to a
 * write: the screen has to be on the card before a write can be tried against
 * it.
 *
 * The Learned tab has its own test file and its own stub; this one only has to
 * answer its two reads with nothing, so switching onto that tab from here does
 * not throw.
 */
function stubDaemon(failure?: { status: number; code: string; message: string }) {
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(String(input), init)
    const { pathname } = new URL(request.url)
    const raw = await request.text()
    const body = raw.length > 0 ? (JSON.parse(raw) as Record<string, unknown>) : null
    requests.push({ method: request.method, path: pathname, body })

    if (pathname === "/v1/repositories") return new Response(JSON.stringify([]), { status: 200 })
    if (pathname === "/v1/permissions/learned") {
      return new Response(JSON.stringify({ items: [] }), { status: 200 })
    }

    if (pathname === "/v1/ai-gateways") {
      return jsonResponse(
        Object.keys(gateways).map((name) => ({
          name,
          base_url: `http://${name}.test/v1`,
          api_key_set: true,
          coding_models: [],
          created_at: "2026-12-28T00:00:00Z",
          updated_at: "2026-12-28T00:00:00Z",
        })),
      )
    }
    const models = /^\/v1\/ai-gateways\/([^/]+)\/models$/.exec(pathname)
    if (models) {
      const answer = gateways[models[1] ?? ""]
      return answer ? answer() : errorResponse(404, "not_found", "no such AI gateway")
    }

    if (failure && request.method !== "GET") {
      const { status, code, message } = failure
      return errorResponse(status, code, message)
    }
    if (request.method !== "GET") {
      current = { ...current, ...body }
    }
    return new Response(JSON.stringify(current), {
      status: 200,
      headers: { "content-type": "application/json" },
    })
  })
}

beforeEach(() => {
  requests = []
  current = anAiPermissionsStatus()
  gateways = {
    omlx: lists(
      { id: "d3-27b", decision: true },
      { id: "qwen-chat", decision: false },
      { id: "d3-4b", decision: true },
    ),
    spare: lists({ id: "spare-d3", decision: true }),
  }
  stubDaemon()
})

it("renders the switch, the gateway and model pickers and the thresholds, and nothing of an install", async () => {
  renderScreen(<PermissionsPage />, { route: "/permissions?section=ai" })

  expect(
    await screen.findByRole("switch", { name: "Enable the AI permission model" }),
  ).toBeDefined()
  const allowThreshold = screen.getByRole("spinbutton", {
    name: "Allow threshold",
  }) as HTMLInputElement
  const denyThreshold = screen.getByRole("spinbutton", {
    name: "Deny threshold",
  }) as HTMLInputElement
  expect(allowThreshold.value).toBe("0.2000")
  expect(denyThreshold.value).toBe("0.8000")
  expect(await screen.findByRole("combobox", { name: "Gateway" })).toBeDefined()
  expect(screen.getByRole("combobox", { name: "Model" })).toBeDefined()

  for (const name of ["Flavour", "Device"]) {
    expect(screen.queryByRole("combobox", { name })).toBeNull()
  }
  expect(screen.queryByRole("button", { name: "Refresh" })).toBeNull()
  expect(screen.queryByText(/Python|Weights|Memory|GPU/)).toBeNull()
})

it("shows the Model and Thresholds section headings", async () => {
  renderScreen(<PermissionsPage />, { route: "/permissions?section=ai" })

  expect(await screen.findByRole("heading", { name: "Thresholds" })).toBeDefined()
  expect(screen.getByRole("heading", { name: "Model" })).toBeDefined()
})

it("opens the test dialog from the header's Test a request button", async () => {
  const user = userEvent.setup({ delay: null })
  renderScreen(<PermissionsPage />, { route: "/permissions?section=ai" })

  await user.click(await screen.findByRole("button", { name: "Test a request" }))

  expect(await screen.findByRole("dialog")).toBeDefined()
})

it("puts the title, the badge, the switch and the test button in one header row", async () => {
  renderScreen(<PermissionsPage />, { route: "/permissions?section=ai" })

  const header = (await screen.findByRole("heading", { name: "AI" })).closest("header")
  expect(header).not.toBeNull()
  expect(header?.contains(screen.getByText("Disabled"))).toBe(true)
  expect(
    header?.contains(screen.getByRole("switch", { name: "Enable the AI permission model" })),
  ).toBe(true)
  expect(header?.contains(screen.getByRole("button", { name: "Test a request" }))).toBe(true)
})

it("drops the old description line under the title", async () => {
  renderScreen(<PermissionsPage />, { route: "/permissions?section=ai" })

  await screen.findByRole("switch", { name: "Enable the AI permission model" })
  expect(screen.queryByText(/A model that runs on this machine/)).toBeNull()
})

describe("the state", () => {
  function stateLine() {
    return document.body.querySelector('[data-slot="ai-state"]')?.textContent
  }

  it("says the model is off", async () => {
    renderScreen(<PermissionsPage />, { route: "/permissions?section=ai" })

    expect(await screen.findByText("Disabled")).toBeDefined()
    expect(stateLine()).toBe("The model is off.")
  })

  it("names the model and the gateway that answer", async () => {
    current = anAiPermissionsStatus({ enabled: true, state: "ready", ...SELECTED })
    renderScreen(<PermissionsPage />, { route: "/permissions?section=ai" })

    expect(await screen.findByText("Ready")).toBeDefined()
    expect(stateLine()).toBe("d3-27b on omlx answers permission requests.")
  })

  it("gives the daemon's reason for a model that cannot answer", async () => {
    current = anAiPermissionsStatus({
      enabled: true,
      state: "unavailable",
      unavailable_reason: "AI gateway omlx does not exist",
      ...SELECTED,
    })
    renderScreen(<PermissionsPage />, { route: "/permissions?section=ai" })

    expect(await screen.findByText("Unavailable")).toBeDefined()
    expect(stateLine()).toBe("Requests go to the console: AI gateway omlx does not exist.")
  })
})

describe("the enabled switch", () => {
  it("sends enabled: true the moment it is turned on", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<PermissionsPage />, { route: "/permissions?section=ai" })

    await user.click(await screen.findByRole("switch", { name: "Enable the AI permission model" }))

    await waitFor(() => expect(lastWrite()?.body).toEqual({ enabled: true }))
  })

  it("toasts the daemon's own message on a refusal, and stays off", async () => {
    stubDaemon({ status: 422, code: "invalid_request", message: "no AI gateway is selected" })
    const user = userEvent.setup({ delay: null })
    renderScreen(
      <>
        <Toaster />
        <PermissionsPage />
      </>,
      { route: "/permissions?section=ai" },
    )

    const toggle = await screen.findByRole("switch", { name: "Enable the AI permission model" })
    await user.click(toggle)

    expect(await screen.findByText(/no AI gateway is selected/)).toBeDefined()
    expect(toggle.getAttribute("aria-checked")).toBe("false")
  })
})

it("sends the allow threshold typed, once the field is left", async () => {
  const user = userEvent.setup({ delay: null })
  renderScreen(<PermissionsPage />, { route: "/permissions?section=ai" })

  const allowThreshold = await screen.findByRole("spinbutton", { name: "Allow threshold" })
  await user.clear(allowThreshold)
  await user.type(allowThreshold, "0.3")
  await user.tab()

  await waitFor(() => expect(lastWrite()?.body).toEqual({ allow_threshold: 0.3 }))
})

it("sends the deny threshold typed, once the field is left", async () => {
  const user = userEvent.setup({ delay: null })
  renderScreen(<PermissionsPage />, { route: "/permissions?section=ai" })

  const denyThreshold = await screen.findByRole("spinbutton", { name: "Deny threshold" })
  await user.clear(denyThreshold)
  await user.type(denyThreshold, "0.9")
  await user.tab()

  await waitFor(() => expect(lastWrite()?.body).toEqual({ deny_threshold: 0.9 }))
})

it("toasts the daemon's own message on a refused threshold, and puts the value back", async () => {
  stubDaemon({
    status: 422,
    code: "invalid_request",
    message: "the allow threshold must stay under the deny threshold",
  })
  renderScreen(
    <>
      <Toaster />
      <PermissionsPage />
    </>,
    { route: "/permissions?section=ai" },
  )

  const allowThreshold = (await screen.findByRole("spinbutton", {
    name: "Allow threshold",
  })) as HTMLInputElement
  // user-event rewrites the value of a number input to String(Number(v)) after its first focus.
  fireEvent.change(allowThreshold, { target: { value: "0.95" } })
  fireEvent.blur(allowThreshold)

  expect(
    await screen.findByText(/the allow threshold must stay under the deny threshold/),
  ).toBeDefined()
  await waitFor(() => expect(allowThreshold.value).toBe("0.2000"))
})

describe("the gateway and model pickers", () => {
  it("sends the gateway picked, and clears the model of the one before", async () => {
    current = anAiPermissionsStatus(SELECTED)
    const user = userEvent.setup({ delay: null })
    renderScreen(<PermissionsPage />, { route: "/permissions?section=ai" })

    await user.click(await screen.findByRole("combobox", { name: "Gateway" }))
    await user.click(await screen.findByRole("option", { name: "spare" }))

    await waitFor(() => expect(lastWrite()?.body).toEqual({ gateway: "spare", model: null }))
  })

  it("offers the decision models of the gateway alone, and sends the one picked", async () => {
    current = anAiPermissionsStatus({ gateway: "omlx" })
    const user = userEvent.setup({ delay: null })
    renderScreen(<PermissionsPage />, { route: "/permissions?section=ai" })

    await user.click(await screen.findByRole("combobox", { name: "Model" }))
    await screen.findByRole("option", { name: "d3-27b" })
    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual([
      "d3-27b",
      "d3-4b",
    ])
    await user.click(screen.getByRole("option", { name: "d3-4b" }))

    await waitFor(() => expect(lastWrite()?.body).toEqual({ model: "d3-4b" }))
  })

  it("asks for a gateway first, and says where none is registered", async () => {
    gateways = {}
    renderScreen(<PermissionsPage />, { route: "/permissions?section=ai" })

    expect(await screen.findByText("No AI gateway is registered.")).toBeDefined()
    const model = screen.getByRole("combobox", { name: "Model" })
    expect(model.textContent).toContain("Select a gateway first")
    expect(model.hasAttribute("disabled")).toBe(true)
  })

  it("keeps the selected model on screen and says why the gateway lists none", async () => {
    current = anAiPermissionsStatus(SELECTED)
    gateways = {
      omlx: () => errorResponse(502, "ai_gateway_unreachable", "no answer within 5 s"),
    }
    renderScreen(<PermissionsPage />, { route: "/permissions?section=ai" })

    expect(await screen.findByText(/no answer within 5 s/)).toBeDefined()
    expect(screen.getByRole("combobox", { name: "Model" }).textContent).toContain("d3-27b")
  })

  it("says that a gateway lists no decision model", async () => {
    current = anAiPermissionsStatus({ gateway: "omlx" })
    gateways = { omlx: lists({ id: "qwen-chat", decision: false }) }
    renderScreen(<PermissionsPage />, { route: "/permissions?section=ai" })

    expect(await screen.findByText("omlx lists no decision model.")).toBeDefined()
  })
})

describe("the default decision model", () => {
  const DEFAULT = { gateway: "omlx", model: "d3-4b", source: "default" } as const

  function card() {
    return document.body.textContent
  }

  it("names the model in use and says that it is the default", async () => {
    current = anAiPermissionsStatus({ enabled: true, state: "ready", in_use: DEFAULT })
    renderScreen(<PermissionsPage />, { route: "/permissions?section=ai" })

    expect(
      await screen.findByText("In use: d3-4b on omlx, the default decision model."),
    ).toBeDefined()
    expect(card()).toContain(
      "d3-4b on omlx, the default decision model, answers permission requests.",
    )
    expect(screen.getByRole("button", { name: "Use the default" }).hasAttribute("disabled")).toBe(
      true,
    )
  })

  it("names its own model, and clears the selection on Use the default", async () => {
    current = anAiPermissionsStatus({
      ...SELECTED,
      in_use: { gateway: "omlx", model: "d3-27b", source: "own" },
    })
    const user = userEvent.setup({ delay: null })
    renderScreen(<PermissionsPage />, { route: "/permissions?section=ai" })

    expect(await screen.findByText("In use: d3-27b on omlx.")).toBeDefined()
    await user.click(screen.getByRole("button", { name: "Use the default" }))

    await waitFor(() => expect(lastWrite()?.body).toEqual({ gateway: null, model: null }))
  })

  it("names its own model for a daemon that sends no model in use", async () => {
    current = anAiPermissionsStatus({ ...SELECTED, in_use: undefined })
    renderScreen(<PermissionsPage />, { route: "/permissions?section=ai" })

    expect(await screen.findByText("In use: d3-27b on omlx.")).toBeDefined()
  })

  it("says that no model is in use without a selection and a default", async () => {
    renderScreen(<PermissionsPage />, { route: "/permissions?section=ai" })

    expect(await screen.findByText("No model is in use.")).toBeDefined()
  })
})

describe("tabs", () => {
  it("opens the Learned tab when the URL says nothing", async () => {
    renderScreen(<PermissionsPage />, { route: "/permissions" })

    expect(await screen.findByRole("tab", { name: "Learned", selected: true })).toBeDefined()
  })

  it("opens the Learned tab the URL asks for", async () => {
    renderScreen(<PermissionsPage />, { route: "/permissions?section=learned" })

    expect(await screen.findByRole("tab", { name: "Learned", selected: true })).toBeDefined()
  })

  it("puts the picked tab on the URL", async () => {
    const user = userEvent.setup({ delay: null })
    const { location } = renderScreen(<PermissionsPage />, { route: "/permissions" })

    await user.click(await screen.findByRole("tab", { name: "AI" }))

    expect(location.url).toBe("/permissions?section=ai")
  })
})

it("places the loading repository filter and its select in the header only on Learned", async () => {
  stubDaemon()
  renderScreen(
    <TestPageHeader>
      <PermissionsPage />
    </TestPageHeader>,
    { route: "/permissions" },
  )

  const header = within(screen.getByRole("banner"))
  expect(header.getByLabelText("Loading repository filter")).toBeTruthy()
  expect(await header.findByRole("combobox", { name: "Filter by repository" })).toBeTruthy()
  await userEvent.setup({ delay: null }).click(screen.getByRole("tab", { name: "AI" }))
  expect(header.queryByRole("combobox", { name: "Filter by repository" })).toBeNull()
})
