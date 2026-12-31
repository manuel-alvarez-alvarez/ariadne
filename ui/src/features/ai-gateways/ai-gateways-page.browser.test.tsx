import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, render, screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, expect, it } from "vitest"
import { page } from "vitest/browser"

import type { AiGatewayDto, AiGatewayModelDto } from "@/api"
import { TooltipProvider } from "@/components/ui/tooltip"
import { frames } from "@/test/browser-frames"
import { daemonFetch } from "@/test/browser-setup"
import { AiGatewaysPage } from "./ai-gateways-page"

/**
 * The overview beside a pinned pane at the narrowest window (desktop-app,
 * "Width limit of the pinned inspector").
 */
const NARROWEST = 33.9 * 16
/**
 * The frame whose table is 60rem wide, inside the 1px border of its section:
 * from here the columns lie side by side.
 */
const THRESHOLD = 60 * 16 + 2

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

// No hyphen, slash or space, so only a wrap inside the word keeps it in.
const LONG = "unbroken".repeat(25)

/** A long ID with the hyphens and the slash that real ones have. */
const LONG_ID = "mlx-community/Qwen3-Coder-480B-A35B-Instruct-MLX-DWQ-4bit-with-a-long-suffix"

/** Every value at its longest, and the stored default on a chat model, so its row has two uses. */
const LONGEST: AiGatewayModelDto[] = [
  {
    id: LONG_ID,
    model_type: "llm",
    decision: false,
    details: { context_length: 262_144, owned_by: "omlx" },
  },
  { id: LONG, model_type: "decision", decision: true, details: { owned_by: LONG } },
  { id: "bge", model_type: LONG, decision: false, details: {} },
]

/** The screen of one gateway over `LONGEST`, in a frame of `width`, once each row is whole. */
async function mountLongest(width: number) {
  await page.viewport(Math.max(width + 40, 640), 900)
  mount(
    [{ name: "omlx", base_url: "http://omlx", api_key_set: true, coding_models: [LONG_ID] }],
    LONGEST,
    width,
    { "/v1/decision-model": Response.json({ gateway: "omlx", model: LONG_ID }) },
  )
  await screen.findByRole("group", { name: "Ariadne use: Default" })
  await screen.findByRole("group", { name: "Models: 3" })
}

const box = (element: Element) => element.getBoundingClientRect()

/** The cells of the row of `id`: Model, Type, Context, Owner, Ariadne use, Actions. */
function cellsOf(id: string): DOMRect[] {
  const cells = [...screen.getByRole("row", { name: id }).querySelectorAll("td")]
  expect(cells).toHaveLength(6)
  return cells.map(box)
}

/** Nothing scrolls sideways, and no part leaves its cell. */
function expectNothingCut() {
  const port = document.querySelector("[data-slot=table-container]") as HTMLElement
  expect(port.scrollWidth).toBeLessThanOrEqual(port.clientWidth)
  expectNoSidewaysScroll()
  for (const row of document.querySelectorAll("tr[data-table-row]")) {
    const outer = box(row)
    for (const cell of row.querySelectorAll("td")) {
      const edge = box(cell)
      expect(edge.left).toBeGreaterThanOrEqual(outer.left - 1)
      expect(edge.right).toBeLessThanOrEqual(outer.right + 1)
      // A range measures a cell's bare text. A pill cuts its own, so its box counts.
      const content = document.createRange()
      content.selectNodeContents(cell)
      const pills = [...cell.querySelectorAll("[role=group]")]
      const parts = pills.length ? pills : [content, ...cell.querySelectorAll("button")]
      for (const part of parts) {
        const drawn = part.getBoundingClientRect()
        expect(drawn.left, `"${cell.textContent}" starts in its cell`).toBeGreaterThanOrEqual(
          edge.left - 1,
        )
        expect(drawn.right, `"${cell.textContent}" ends in its cell`).toBeLessThanOrEqual(
          edge.right + 1,
        )
      }
    }
  }
  // A raw type and a model ID can be too long for a pill, which its hint then holds.
  for (const pill of document.querySelectorAll("[role=group][aria-label]")) {
    const name = pill.getAttribute("aria-label") as string
    if (name.includes(LONG) || name.startsWith("Default decision model: ")) continue
    const word = pill.querySelector("span.truncate") as HTMLElement
    expect(word.scrollWidth, `${pill.ariaLabel} is whole`).toBeLessThanOrEqual(word.clientWidth)
  }
}

/** The word drawn on the line of `pill`, before it. */
function wordBefore(pill: Element): string | null {
  const around = pill.closest("td, header") as HTMLElement
  const words = [...around.querySelectorAll("[data-pill-word]")].filter((word) => {
    const [a, b] = [box(word), box(pill)]
    return a.width > 0 && a.right <= b.left && a.top < b.bottom && a.bottom > b.top
  })
  return words.at(-1)?.textContent ?? null
}

/** Each pill of `element` with the word before it. */
const wordsAndPills = (element: Element) =>
  [...element.querySelectorAll("[role=group][aria-label]")].map((pill) => [
    wordBefore(pill),
    pill.textContent,
  ])

/** The words of the narrow layout that the row of `id` draws. */
const drawnWords = (id: string) =>
  [...screen.getByRole("row", { name: id }).querySelectorAll("[data-pill-word]")]
    .filter((word) => box(word).width > 0)
    .map((word) => word.textContent)

it.each([
  [NARROWEST, "light"],
  [NARROWEST, "dark"],
  [THRESHOLD - 1, "light"],
] as const)(
  "folds each model row at %s pixels in the %s theme, with a word before each pill and nothing scrolled or cut",
  async (width, theme) => {
    document.documentElement.classList.toggle("dark", theme === "dark")
    await mountLongest(width)
    // No headings: they are for screen readers alone.
    expect(box(document.querySelector("thead") as Element).height).toBeLessThanOrEqual(1)
    for (const { id } of LONGEST) {
      const [model, type, context, owner, use, actions] = cellsOf(id) as [
        DOMRect,
        DOMRect,
        DOMRect,
        DOMRect,
        DOMRect,
        DOMRect,
      ]
      for (const [above, below] of [
        [model, type],
        [type, context],
        [context, owner],
        [owner, use],
      ] as const) {
        expect(below.top).toBeGreaterThanOrEqual(above.bottom)
        expect(below.left).toBe(above.left)
      }
      // The menu ends the last line.
      expect(actions.left).toBeGreaterThanOrEqual(use.right)
      expect(actions.top).toBeLessThan(use.bottom)
      expect(drawnWords(id)).toEqual(["Type", "Context", "Owner", "Ariadne"])
    }
    expectNothingCut()
    const row = screen.getByRole("row", { name: LONG_ID })
    expect(wordsAndPills(row)).toEqual([
      ["Type", "Chat"],
      ["Ariadne", "Coding"],
      ["Ariadne", "Default"],
    ])
    expect(wordsAndPills(document.querySelector("section header") as Element)).toEqual([
      ["Key", "Set"],
      ["Models", "3"],
      ["Coding", "1"],
      ["Default", LONG_ID],
    ])
  },
)

it.each([THRESHOLD, 1300])(
  "fits the model columns side by side in %s pixels, with the longest values",
  async (width) => {
    await mountLongest(width)
    const heads = [...document.querySelectorAll("th")]
    expect(heads.map((head) => head.textContent)).toEqual([
      "Model",
      "Type",
      "Context",
      "Owner",
      "Ariadne use",
      "Actions",
    ])
    for (const head of heads.slice(0, 5)) expect(box(head).height).toBeGreaterThan(20)
    for (const { id } of LONGEST) {
      const cells = cellsOf(id)
      for (const [index, cell] of cells.entries())
        if (index > 0) {
          expect(cell.left).toBeGreaterThanOrEqual((cells[index - 1] as DOMRect).right - 1)
          expect(cell.top).toBe(cells[0]?.top)
        }
      // The headings name the columns, so no word is drawn before a value.
      expect(drawnWords(id)).toEqual([])
    }
    expectNothingCut()
  },
)

it("opens a model from the menu of its folded row, and gives the focus back to the menu", async () => {
  await mountLongest(NARROWEST)
  const user = userEvent.setup({ delay: null })
  const button = screen.getByRole("button", { name: `Actions for ${LONG_ID}` })
  // WebKit holds the frames back after a viewport change, and the menu opens in one.
  await frames()
  await user.click(button)
  await user.click(await screen.findByRole("menuitem", { name: "Open" }))
  expect(await screen.findByRole("dialog", { name: LONG_ID })).toBeTruthy()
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
  for (const element of [trigger, screen.getByRole("group", { name: "Ariadne use: Coding" })]) {
    expect(element.getBoundingClientRect().right).toBeLessThanOrEqual(right)
  }
  // WebKit holds the frames back after a viewport change, and the menu opens in
  // a frame: on a slow machine it opened later than `findByRole` waits.
  await frames()
  await user.click(trigger)
  const remove = await screen.findByRole("menuitem", { name: "Remove from coding" })
  await expect.poll(() => remove.getBoundingClientRect().right).toBeLessThanOrEqual(right)
})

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
    NARROWEST,
    { "/v1/decision-model": Response.json({ gateway: LONG, model: LONG }) },
  )
  const section = await screen.findByRole("region", { name: LONG })
  await within(section).findByRole("row", { name: LONG })
  // The default pill of the header holds a long model ID too.
  await within(section).findByRole("group", { name: `Default decision model: ${LONG}` })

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
    const section = (name: string, key: string) => [
      `Collapse ${name}`,
      `Key: ${key}`,
      "Models: 1",
      "Coding models: 0",
      `Edit ${name}`,
      `Actions for ${name}`,
      "qwen",
      "Actions for qwen",
    ]
    const order = ["Add gateway", ...section("office", "Set"), ...section("omlx", "None")]
    for (const name of order) {
      await user.tab()
      const focused = document.activeElement as HTMLElement
      expect(focused.getAttribute("aria-label") ?? focused.textContent).toBe(name)
      // A pill draws the browser's outline. A control draws its ring as a shadow.
      if (focused.getAttribute("role") === "group")
        expect(getComputedStyle(focused).outlineStyle).not.toBe("none")
      else
        await expect.poll(() => getComputedStyle(focused).boxShadow).toMatch(/ [1-9][\d.]*px(,|$)/)
    }
  },
)
