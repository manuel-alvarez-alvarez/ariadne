import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { render, screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, expect, it } from "vitest"
import { page } from "vitest/browser"

import type { AiGatewayDto, AiGatewayModelDto } from "@/api"
import { TooltipProvider } from "@/components/ui/tooltip"
import { daemonFetch } from "@/test/browser-setup"
import { AiGatewaysPage } from "./ai-gateways-page"

/** The overview beside a pinned pane at the narrowest window (015 rule 2). */
const NARROWEST = 33.9 * 16

type Gateway = Pick<AiGatewayDto, "name" | "base_url" | "api_key_set" | "coding_models">

afterEach(() => document.documentElement.classList.remove("dark"))

/** The screen in a frame of `width`, over `gateways` that each list `models`, or refuse. */
function mount(gateways: Gateway[], models: AiGatewayModelDto[] | Response, width = NARROWEST) {
  daemonFetch.mockImplementation(async (input) => {
    const { pathname } = new URL((input as Request).url)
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
}

/** Fails for each element of `root` that ends past the frame, outside a table's own scrollport. */
function expectInsideFrame(root: Element) {
  const right = screen.getByTestId("frame").getBoundingClientRect().right
  for (const element of root.querySelectorAll("*")) {
    if (element.closest("table")) continue
    expect(element.getBoundingClientRect().right, element.outerHTML).toBeLessThanOrEqual(right + 1)
  }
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
  const frame = screen.getByTestId("frame")
  expect(frame.scrollWidth).toBeLessThanOrEqual(frame.clientWidth)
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
