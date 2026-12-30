import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, render, screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, expect, it } from "vitest"
import { page } from "vitest/browser"

import type { AiGatewayDto, AiGatewayModelDto } from "@/api"
import { TooltipProvider } from "@/components/ui/tooltip"
import { frames } from "@/test/browser-console"
import { daemonFetch } from "@/test/browser-setup"
import { AiGatewaysPage } from "./ai-gateways-page"

/** The overview beside a pinned pane at the narrowest window (015 rule 2). */
const NARROWEST = 33.9 * 16

type Gateway = Pick<AiGatewayDto, "name" | "base_url" | "api_key_set" | "coding_models">

afterEach(() => document.documentElement.classList.remove("dark"))

/**
 * The screen in a frame of `width`, over `gateways` that each list `models`, or
 * refuse. A POST adds a gateway and a DELETE removes one. `failing` is what a
 * path answers instead, and a test can change it between two reads.
 */
function mount(
  gateways: Gateway[],
  models: AiGatewayModelDto[] | Response,
  width = NARROWEST,
  failing: Record<string, Response> = {},
) {
  daemonFetch.mockImplementation(async (input) => {
    const request = input as Request
    const { pathname } = new URL(request.url)
    const failure = failing[pathname]
    if (failure) return failure.clone()
    if (request.method === "POST") {
      const { name, base_url } = await request.json()
      gateways.push({ name, base_url, api_key_set: false, coding_models: [] })
      return Response.json(gateways.at(-1), { status: 201 })
    }
    if (request.method === "DELETE") {
      gateways.splice(0, 1)
      return new Response(null, { status: 204 })
    }
    if (pathname === "/v1/ai-gateways") return Response.json(gateways)
    if (pathname === "/v1/decision-model") return Response.json({ gateway: null, model: null })
    if (!pathname.startsWith("/v1/ai-gateways/")) return Response.json([])
    return models instanceof Response ? models.clone() : Response.json({ items: models })
  })
  const client = new QueryClient({ defaultOptions: { queries: { retry: false, gcTime: 0 } } })
  render(
    <QueryClientProvider client={client}>
      <TooltipProvider delay={0}>
        <div data-testid="frame" className="bg-background" style={{ width }}>
          <AiGatewaysPage />
        </div>
      </TooltipProvider>
    </QueryClientProvider>,
  )
  return client
}

/** Fails for each element of `root` that ends past the frame, outside a table's own scrollport. */
function expectInsideFrame(root: Element) {
  const right = screen.getByTestId("frame").getBoundingClientRect().right
  for (const element of root.querySelectorAll("*")) {
    if (element.closest("table")) continue
    expect(element.getBoundingClientRect().right, element.outerHTML).toBeLessThanOrEqual(right + 1)
  }
}

function expectNoSidewaysScroll() {
  const frame = screen.getByTestId("frame")
  expect(frame.scrollWidth).toBeLessThanOrEqual(frame.clientWidth)
}

it("pins the menu of a model while the models of its gateway scroll in their section", async () => {
  mount(
    [{ name: "office", base_url: "https://office.example", api_key_set: true, coding_models: [] }],
    [{ id: "example", model_type: "decision", decision: true, details: {} }],
    320,
  )
  const user = userEvent.setup({ delay: null })
  const button = await screen.findByRole("button", { name: "Actions for example" })
  const port = screen.getByRole("table", { name: "Models of office" }).parentElement as HTMLElement
  expect(port.scrollWidth).toBeGreaterThan(port.clientWidth)
  port.scrollLeft = 0
  const right = button.getBoundingClientRect().right
  port.scrollLeft = port.scrollWidth
  expect(Math.abs(button.getBoundingClientRect().right - right)).toBeLessThan(1)
  const { left, top, width, height } = button.getBoundingClientRect()
  expect(button.contains(document.elementFromPoint(left + width / 2, top + height / 2))).toBe(true)

  await user.click(button)
  await user.click(await screen.findByRole("menuitem", { name: "Open" }))
  expect(await screen.findByRole("dialog", { name: "example" })).toBeTruthy()
  await user.keyboard("{Escape}")
  await expect.poll(() => document.activeElement).toBe(button)
})

it("keeps the coding controls of a gateway's models inside the narrowest screen", async () => {
  await page.viewport(800, 600)
  const id = "mlx-community/Qwen3-Coder-480B-A35B-Instruct-MLX-DWQ-4bit-with-a-long-suffix"
  mount(
    [{ name: "omlx", base_url: "http://omlx", api_key_set: true, coding_models: [id] }],
    [{ id, model_type: "llm", decision: false, details: { owned_by: "omlx" } }],
  )
  const user = userEvent.setup({ delay: null })

  const trigger = await screen.findByRole("button", { name: `Actions for ${id}` })
  const right = screen.getByTestId("frame").getBoundingClientRect().right
  for (const element of [trigger, screen.getByText("coding", { exact: true })]) {
    expect(element.getBoundingClientRect().right).toBeLessThanOrEqual(right)
  }
  // WebKit holds the frames back after a viewport change, and the menu opens in
  // a frame: on a slow machine it opened later than `findByRole` waits.
  await frames()
  await user.click(trigger)
  const remove = await screen.findByRole("menuitem", { name: "Remove from coding" })
  await expect.poll(() => remove.getBoundingClientRect().right).toBeLessThanOrEqual(right)
})

// No hyphen, slash or space, so only a wrap inside the word keeps it in.
const LONG = "unbroken".repeat(25)

it("wraps a long name, base URL and model ID inside the narrowest screen", async () => {
  await page.viewport(800, 600)
  mount(
    [
      {
        name: LONG,
        base_url: `https://ai.example.com/${LONG}`,
        api_key_set: true,
        coding_models: [],
      },
    ],
    [{ id: LONG, model_type: "llm", decision: false, details: { owned_by: "omlx" } }],
  )
  const section = await screen.findByRole("region", { name: LONG })
  await within(section).findByRole("row", { name: LONG })

  expectInsideFrame(section)
  expectNoSidewaysScroll()
  // The section is the only frame: its table draws no second border in it.
  const table = section.querySelector('[data-slot="table-container"]')?.parentElement as Element
  expect(getComputedStyle(table).borderTopWidth).toBe("0px")
})

it("wraps a long reason of a gateway that does not answer, clear of its Retry", async () => {
  await page.viewport(800, 600)
  mount(
    [{ name: LONG, base_url: "http://omlx", api_key_set: false, coding_models: [] }],
    Response.json({ error: { code: "ai_gateway_unreachable", message: LONG } }, { status: 502 }),
  )
  const alert = await screen.findByRole("alert")
  expectInsideFrame(screen.getByRole("region", { name: LONG }))
  const reason = document.createRange()
  reason.selectNodeContents(within(alert).getByText(/ai_gateway_unreachable/))
  const retry = within(alert).getByRole("button", { name: "Retry" })
  expect(reason.getBoundingClientRect().right).toBeLessThanOrEqual(
    retry.getBoundingClientRect().left,
  )
})

it.each([
  ["the gateway list", "/v1/ai-gateways", /^Could not load the AI gateways/],
  ["the default decision model", "/v1/decision-model", /^Could not load the default decision/],
])("wraps a long reason of a failed read of %s", async (_what, path, title) => {
  await page.viewport(800, 600)
  mount(
    [{ name: "omlx", base_url: "http://omlx", api_key_set: false, coding_models: [] }],
    [],
    NARROWEST,
    {
      [path]: Response.json({ error: { code: "internal", message: LONG } }, { status: 500 }),
    },
  )
  await screen.findByText(title)
  expectInsideFrame(screen.getByTestId("frame"))
  expectNoSidewaysScroll()
})

it("wraps a long reason of a failed later read of the gateways", async () => {
  await page.viewport(800, 600)
  const failing: Record<string, Response> = {}
  const client = mount(
    [{ name: "omlx", base_url: "http://omlx", api_key_set: false, coding_models: [] }],
    [],
    NARROWEST,
    failing,
  )
  await screen.findByRole("region", { name: "omlx" })
  failing["/v1/ai-gateways"] = Response.json(
    { error: { code: "internal", message: LONG } },
    { status: 500 },
  )
  void client.invalidateQueries()
  await screen.findByText("Could not refresh the AI gateways")
  expectInsideFrame(screen.getByTestId("frame"))
  expectNoSidewaysScroll()
})

it("focuses Add gateway when the first gateway replaces the empty state that added it", async () => {
  mount([], [])
  const user = userEvent.setup({ delay: null })
  const empty = (await screen.findByText("No AI gateways")).parentElement as HTMLElement
  await user.click(within(empty).getByRole("button", { name: "Add gateway" }))
  const dialog = await screen.findByRole("dialog")
  fireEvent.change(within(dialog).getByLabelText("Name"), { target: { value: "omlx" } })
  fireEvent.change(within(dialog).getByLabelText("Base URL"), { target: { value: "http://omlx" } })
  await user.click(within(dialog).getByRole("button", { name: "Add gateway" }))

  await screen.findByRole("region", { name: "omlx" })
  await expect.poll(() => screen.queryByRole("dialog")).toBeNull()
  await expect
    .poll(() => document.activeElement)
    .toBe(screen.getByRole("button", { name: "Add gateway" }))
})

it("focuses Add gateway when the section of a removed gateway goes away", async () => {
  mount(
    [
      { name: "office", base_url: "https://office", api_key_set: true, coding_models: [] },
      { name: "omlx", base_url: "http://omlx", api_key_set: false, coding_models: [] },
    ],
    [],
  )
  const user = userEvent.setup({ delay: null })
  await user.click(await screen.findByRole("button", { name: "Actions for office" }))
  await user.click(await screen.findByRole("menuitem", { name: "Remove" }))
  const dialog = await screen.findByRole("dialog")
  await user.click(within(dialog).getByRole("button", { name: "Remove gateway" }))

  await expect.poll(() => screen.queryByRole("region", { name: "office" })).toBeNull()
  await expect.poll(() => screen.queryByRole("dialog")).toBeNull()
  await expect
    .poll(() => document.activeElement)
    .toBe(screen.getByRole("button", { name: "Add gateway" }))
})

it.each(["light", "dark"])(
  "reaches each control in order with the keyboard, in the %s theme",
  async (theme) => {
    document.documentElement.classList.toggle("dark", theme === "dark")
    mount(
      [
        { name: "office", base_url: "https://office", api_key_set: true, coding_models: [] },
        { name: "omlx", base_url: "http://omlx", api_key_set: false, coding_models: [] },
      ],
      [{ id: "qwen", model_type: "llm", decision: false, details: {} }],
    )
    await expect.poll(() => screen.queryAllByRole("row", { name: "qwen" })).toHaveLength(2)
    const user = userEvent.setup({ delay: null })
    const section = (name: string) => [
      `Collapse ${name}`,
      `Edit ${name}`,
      `Actions for ${name}`,
      "qwen",
      "Actions for qwen",
    ]
    for (const name of ["Add gateway", ...section("office"), ...section("omlx")]) {
      await user.tab()
      const focused = document.activeElement as HTMLElement
      expect(focused.getAttribute("aria-label") ?? focused.textContent).toBe(name)
      // The focus ring is a shadow, and it is drawn.
      await expect.poll(() => getComputedStyle(focused).boxShadow).toMatch(/ [1-9][\d.]*px(,|$)/)
    }
  },
)
