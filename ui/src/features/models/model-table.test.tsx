// @vitest-environment jsdom

/**
 * The model table over the selected hosts: the filter bar, the checkbox
 * selection and the bulk actions.
 *
 * It takes its rows as props, so the daemon here is only the one that answers
 * a write, and keeps what it was sent.
 */

import { screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { toast } from "sonner"
import { beforeEach, describe, expect, it, vi } from "vitest"
import type { HostRow, ModelDto } from "@/api"
import { aModel, anEffort } from "@/test/fixtures"
import { daemonFetch, errorResponse, jsonResponse, renderScreen } from "@/test/harness"
import { heldBox, LOCAL } from "@/test/hosts"
import { openRowMenu } from "@/test/row-menu"
import { ModelTable } from "./model-table"

const ALPHA = "claude-agent-acp:alpha"
const BETA = "claude-agent-acp:beta"
const GAMMA = "claude-agent-acp:gamma"
const DELTA = "claude-agent-acp:delta"

const CATALOG: HostRow<ModelDto>[] = [
  { ...aModel({ id: ALPHA, description: "Deep reasoning", rank: "frontier" }), host: "local" },
  { ...aModel({ id: BETA, description: "Everyday work", rank: "balanced" }), host: "local" },
  { ...aModel({ id: GAMMA, enabled: false }), host: "local" },
  { ...aModel({ id: DELTA, rank: "fast" }), host: "local" },
]

interface Write {
  method: string
  path: string
  body: unknown
}

let writes: Write[] = []

beforeEach(() => {
  writes = []
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(String(input), init)
    const { pathname } = new URL(request.url)
    if (request.method === "GET") return jsonResponse([])
    const body = JSON.parse(await request.text())
    writes.push({ method: request.method, path: pathname, body })
    if (pathname === "/v1/models/batch") {
      return jsonResponse({
        models: body.models.map(
          (entry: { id: string; enabled?: boolean; rank?: string | null }) => ({
            id: entry.id,
            enabled: entry.enabled ?? true,
            rank: entry.rank ?? null,
          }),
        ),
      })
    }
    return jsonResponse(aModel(body))
  })
})

function table(
  props: {
    hosts?: string[]
    models?: HostRow<ModelDto>[]
    loading?: string[]
    localLoading?: boolean
  } = {},
) {
  const hosts = props.hosts ?? ["local"]
  return renderScreen(
    <ModelTable
      hosts={hosts}
      models={props.models ?? CATALOG}
      loading={props.loading ?? []}
      localLoading={props.localLoading ?? false}
      errors={[]}
    />,
  )
}

const user = () => userEvent.setup({ delay: null })
const rowCheckbox = (id: string) => screen.getByRole("checkbox", { name: `Select ${id}` })
const headerCheckbox = () => screen.getByRole("checkbox", { name: "Select all models" })
const shown = () =>
  screen
    .getAllByRole("checkbox", { name: /^Select claude-agent-acp:/ })
    .map((box) => box.getAttribute("aria-label")?.replace("Select ", ""))

it("shows the efforts of a model and marks the default one", () => {
  table({
    models: [
      {
        ...aModel({
          id: ALPHA,
          efforts: [anEffort({ id: "low" }), anEffort({ id: "high", default: true })],
        }),
        host: "local",
      },
    ],
  })

  expect(screen.getByRole("columnheader", { name: "Efforts" })).toBeDefined()
  expect(screen.getByText("low")).toBeDefined()
  expect(screen.getByText("high (default)")).toBeDefined()
})

it("has no Hosts column where one host is read", () => {
  table()

  expect(screen.queryByRole("columnheader", { name: "Hosts" })).toBeNull()
})

it("has a Hosts column where several hosts are read", () => {
  table({
    hosts: ["local", "box"],
    models: [...CATALOG, { ...aModel({ id: ALPHA, rank: "frontier" }), host: "box" }],
  })
  expect(screen.getByRole("columnheader", { name: "Hosts" })).toBeDefined()
})

it("names the host whose rank is not local's yet", () => {
  table({
    hosts: ["local", "box"],
    models: [
      { ...aModel({ id: ALPHA, rank: "frontier" }), host: "local" },
      { ...aModel({ id: ALPHA, rank: "fast" }), host: "box" },
    ],
  })

  expect(screen.getByText("rank differs from the settings daemon")).toBeDefined()
})

it("shows Rank and Available as values and marks the current rank in the submenu", async () => {
  table()
  const row = rowCheckbox(ALPHA).closest("tr") as HTMLElement
  const cells = within(row)
  expect(cells.getByRole("cell", { name: "Frontier" })).toBeTruthy()
  expect(cells.getByRole("cell", { name: "Available" })).toBeTruthy()
  expect(cells.getAllByRole("button")).toEqual([
    cells.getByRole("button", { name: `Actions for ${ALPHA}` }),
  ])

  const menu = await openRowMenu(ALPHA)
  expect(menu.getByRole("menuitem", { name: "Turn off" })).toBeTruthy()
  menu.getByRole("menuitem", { name: "Rank" }).focus()
  await user().keyboard("{ArrowRight}")
  const rank = await screen.findByRole("menuitemradio", { name: "Frontier" })
  expect(rank.getAttribute("aria-checked")).toBe("true")
  expect(rank.textContent).toContain("a highly capable model, for hard work")
  expect(
    screen.getAllByRole("menuitemradio").map((item) => item.getAttribute("aria-label")),
  ).toEqual(["Unranked", "Flagship", "Frontier", "Balanced", "Fast", "Local"])
  await user().click(screen.getByRole("menuitemradio", { name: "Unranked" }))
  await waitFor(() =>
    expect(writes).toEqual([
      { method: "PUT", path: "/v1/models/rank", body: { id: ALPHA, rank: null } },
    ]),
  )
})

it("shows a Skeleton, not a host's rank and switch, while local's catalog loads", () => {
  table({
    hosts: ["box"],
    models: [{ ...aModel({ id: ALPHA, rank: "fast", enabled: false }), host: "box" }],
    localLoading: true,
  })

  expect(screen.getByText(ALPHA)).toBeDefined()
  expect(screen.getByLabelText(`Loading ${ALPHA} rank`)).toBeDefined()
  expect(screen.getByLabelText(`Loading ${ALPHA} available`)).toBeDefined()
  expect(screen.queryByRole("button", { name: `Actions for ${ALPHA}` })).toBeNull()
})

it.each([
  ["off", false],
  ["on", true],
])("mutes no row for a host's %s switch while local's catalog loads", (_state, enabled) => {
  table({
    hosts: ["box"],
    models: [{ ...aModel({ id: ALPHA, enabled }), host: "box" }],
    localLoading: true,
  })

  expect((screen.getByText(ALPHA).closest("tr") as HTMLElement).className).not.toContain(
    "text-muted-foreground",
  )
})

it("mutes a row local turned off once its catalog answers", () => {
  table({
    hosts: ["box"],
    models: [
      { ...aModel({ id: ALPHA, enabled: true }), host: "box" },
      { ...aModel({ id: ALPHA, enabled: false }), host: "local" },
    ],
  })

  expect((screen.getByText(ALPHA).closest("tr") as HTMLElement).className).toContain(
    "text-muted-foreground",
  )
})

it("filters on no rank or switch while local's catalog loads", () => {
  table({ localLoading: true })

  expect(
    (screen.getByRole("combobox", { name: "Filter by rank" }) as HTMLButtonElement).disabled,
  ).toBe(true)
  expect(
    (screen.getByRole("combobox", { name: "Filter by available" }) as HTMLButtonElement).disabled,
  ).toBe(true)
})

describe("filtering", () => {
  it("says what each filter holds in the filter itself, with no label beside it", () => {
    table({
      hosts: ["local", "box"],
      models: [...CATALOG, { ...aModel({ id: "claude-agent-acp:remote" }), host: "box" }],
    })

    const filter = (name: string) => within(screen.getByRole("combobox", { name }))
    expect(filter("Filter by rank").getByText("All ranks")).toBeTruthy()
    expect(filter("Filter by available").getByText("Any availability")).toBeTruthy()
    expect(filter("Filter by host").getByText("All hosts")).toBeTruthy()
    expect(screen.queryByText("Host", { selector: "span" })).toBeNull()
    expect(screen.queryByText("Rank", { selector: "span" })).toBeNull()
  })

  it("narrows the rows by text over the id and the description", async () => {
    table()

    await user().type(screen.getByRole("searchbox", { name: "Search models" }), "reasoning")
    expect(shown()).toEqual([ALPHA])

    await user().clear(screen.getByRole("searchbox", { name: "Search models" }))
    await user().type(screen.getByRole("searchbox", { name: "Search models" }), "gamma")
    expect(shown()).toEqual([GAMMA])
  })

  it("narrows the rows by rank, unranked included", async () => {
    table()

    await user().click(screen.getByRole("combobox", { name: "Filter by rank" }))
    await user().click(await screen.findByRole("option", { name: "Fast rank" }))
    expect(shown()).toEqual([DELTA])

    await user().click(screen.getByRole("combobox", { name: "Filter by rank" }))
    await user().click(await screen.findByRole("option", { name: "Unranked" }))
    expect(shown()).toEqual([GAMMA])
  })

  it("narrows the rows by whether they are available", async () => {
    table()

    await user().click(screen.getByRole("combobox", { name: "Filter by available" }))
    await user().click(await screen.findByRole("option", { name: "Turned off" }))
    expect(shown()).toEqual([GAMMA])
  })

  it("offers no host filter where one host is read", () => {
    table()

    expect(screen.queryByRole("combobox", { name: "Filter by host" })).toBeNull()
  })

  it("narrows the rows by host over several hosts", async () => {
    table({
      hosts: ["local", "box"],
      models: [...CATALOG, { ...aModel({ id: "claude-agent-acp:remote" }), host: "box" }],
    })
    await user().click(screen.getByRole("combobox", { name: "Filter by host" }))
    await user().click(await screen.findByRole("option", { name: "box" }))
    expect(shown()).toEqual(["claude-agent-acp:remote"])
  })

  it("shows the load of each host of the host filter, and that one is held", async () => {
    daemonFetch.mockImplementation(async () => jsonResponse([LOCAL, heldBox()]))
    table({ hosts: ["local", "box"] })
    await user().click(screen.getByRole("combobox", { name: "Filter by host" }))
    const box = await screen.findByRole("option", { name: /box.*CPU/ })
    expect(within(box).getByRole("img", { name: "Load over limit" })).toBeTruthy()
    expect(within(box).getByText("Held")).toBeTruthy()
    expect(within(box).getByText("CPU 40% · Mem 92% · Disk 120 GB free")).toBeTruthy()
    expect(within(box).getByText("New work waits: memory 92 %")).toBeTruthy()
  })

  it("clears every filter at once, and offers that only while one is on", async () => {
    table()
    expect(screen.queryByRole("button", { name: "Clear filters" })).toBeNull()

    await user().type(screen.getByRole("searchbox", { name: "Search models" }), "gamma")
    expect(shown()).toHaveLength(1)
    await user().click(screen.getByRole("button", { name: "Clear filters" }))

    expect(shown()).toHaveLength(4)
    expect(
      (screen.getByRole("searchbox", { name: "Search models" }) as HTMLInputElement).value,
    ).toBe("")
  })

  it("says so when no row matches", async () => {
    table()

    await user().type(screen.getByRole("searchbox", { name: "Search models" }), "zzz")
    expect(screen.getByText("No model matches the filters.")).toBeDefined()
  })
})

describe("selecting rows", () => {
  it("shows the bulk bar with the count only while a row is selected", async () => {
    table()
    expect(screen.queryByRole("toolbar", { name: "Bulk actions" })).toBeNull()

    await user().click(rowCheckbox(ALPHA))
    const bar = screen.getByRole("toolbar", { name: "Bulk actions" })
    expect(within(bar).getByText("1 model selected")).toBeDefined()

    await user().click(rowCheckbox(BETA))
    expect(within(bar).getByText("2 models selected")).toBeDefined()
  })

  it("selects the rows from the last one clicked to a Shift-clicked one, among the rows shown", async () => {
    table()
    const u = user()

    await u.click(rowCheckbox(ALPHA))
    await u.keyboard("{Shift>}")
    await u.click(rowCheckbox(DELTA))
    await u.keyboard("{/Shift}")

    for (const id of [ALPHA, BETA, GAMMA, DELTA]) {
      expect(rowCheckbox(id).getAttribute("aria-checked")).toBe("true")
    }
  })

  it("ranges only over the rows the filters show", async () => {
    table()
    const u = user()
    await u.click(screen.getByRole("combobox", { name: "Filter by available" }))
    await u.click(await screen.findByRole("option", { name: "Available" }))
    expect(shown()).toEqual([ALPHA, BETA, DELTA])

    await u.click(rowCheckbox(ALPHA))
    await u.keyboard("{Shift>}")
    await u.click(rowCheckbox(DELTA))
    await u.keyboard("{/Shift}")

    expect(screen.getByRole("toolbar", { name: "Bulk actions" }).textContent).toContain(
      "3 models selected",
    )
  })

  it("shows the header checkbox unchecked, indeterminate or checked for the rows shown", async () => {
    table()
    const u = user()
    expect(headerCheckbox().getAttribute("aria-checked")).toBe("false")

    await u.click(rowCheckbox(ALPHA))
    expect(headerCheckbox().getAttribute("aria-checked")).toBe("mixed")

    await u.click(headerCheckbox())
    expect(headerCheckbox().getAttribute("aria-checked")).toBe("true")
    expect(screen.getByText("4 models selected")).toBeDefined()

    await u.click(headerCheckbox())
    expect(headerCheckbox().getAttribute("aria-checked")).toBe("false")
    expect(screen.queryByRole("toolbar", { name: "Bulk actions" })).toBeNull()
  })

  it("selects only the rows the filters show with the header checkbox", async () => {
    table()
    const u = user()

    await u.type(screen.getByRole("searchbox", { name: "Search models" }), "gamma")
    await u.click(headerCheckbox())
    expect(screen.getByText("1 model selected")).toBeDefined()
    await u.click(screen.getByRole("button", { name: "Clear filters" }))

    expect(rowCheckbox(GAMMA).getAttribute("aria-checked")).toBe("true")
    expect(rowCheckbox(ALPHA).getAttribute("aria-checked")).toBe("false")
  })

  it("lets go of a row a filter hides", async () => {
    table()
    const u = user()

    await u.click(rowCheckbox(ALPHA))
    await u.click(rowCheckbox(BETA))
    await u.type(screen.getByRole("searchbox", { name: "Search models" }), "beta")

    expect(screen.getByText("1 model selected")).toBeDefined()
    await u.click(screen.getByRole("button", { name: "Clear filters" }))
    expect(rowCheckbox(ALPHA).getAttribute("aria-checked")).toBe("false")
  })

  it("clears the selection with Clear", async () => {
    table()
    const u = user()

    await u.click(rowCheckbox(ALPHA))
    await u.click(screen.getByRole("button", { name: "Clear" }))

    expect(screen.queryByRole("toolbar", { name: "Bulk actions" })).toBeNull()
    expect(rowCheckbox(ALPHA).getAttribute("aria-checked")).toBe("false")
  })
})

describe("editing the selected rows", () => {
  async function select(...ids: string[]) {
    for (const id of ids) await user().click(rowCheckbox(id))
  }

  it("ranks every selected model in one batch, in the order of the rows", async () => {
    const success = vi.spyOn(toast, "success").mockImplementation(() => "")
    table()
    await select(BETA, ALPHA)

    await user().click(screen.getByRole("combobox", { name: "Rank" }))
    await user().click(await screen.findByRole("option", { name: "Fast" }))

    await waitFor(() => expect(writes).toHaveLength(1))
    expect(writes[0]).toEqual({
      method: "PUT",
      path: "/v1/models/batch",
      body: {
        models: [
          { id: ALPHA, rank: "fast" },
          { id: BETA, rank: "fast" },
        ],
      },
    })
    await waitFor(() => expect(success).toHaveBeenCalledWith("Ranked 2 models Fast"))
  })

  it("clears the rank of the selected models with Unranked, sending null", async () => {
    table()
    await select(ALPHA)

    await user().click(screen.getByRole("combobox", { name: "Rank" }))
    await user().click(await screen.findByRole("option", { name: "Unranked" }))

    await waitFor(() => expect(writes).toHaveLength(1))
    expect(writes[0]?.body).toEqual({ models: [{ id: ALPHA, rank: null }] })
  })

  it("turns the selected models on and off, and says how many", async () => {
    const success = vi.spyOn(toast, "success").mockImplementation(() => "")
    table()
    await select(ALPHA, GAMMA)

    await user().click(screen.getByRole("button", { name: "Turn off" }))
    await waitFor(() => expect(writes).toHaveLength(1))
    expect(writes[0]?.body).toEqual({
      models: [
        { id: ALPHA, enabled: false },
        { id: GAMMA, enabled: false },
      ],
    })
    await waitFor(() => expect(success).toHaveBeenCalledWith("Turned off 2 models"))

    await user().click(screen.getByRole("button", { name: "Turn on" }))
    await waitFor(() => expect(writes).toHaveLength(2))
    expect(writes[1]?.body).toEqual({
      models: [
        { id: ALPHA, enabled: true },
        { id: GAMMA, enabled: true },
      ],
    })
  })

  it("writes to local alone, for a model only a remote host offers", async () => {
    table({
      hosts: ["box"],
      models: [{ ...aModel({ id: "claude-agent-acp:remote" }), host: "box" }],
    })
    await select("claude-agent-acp:remote")

    await user().click(screen.getByRole("button", { name: "Turn off" }))

    await waitFor(() => expect(writes).toHaveLength(1))
    const request = daemonFetch.mock.calls.find((call) => {
      const one = call[0] instanceof Request ? call[0] : new Request(String(call[0]))
      return one.method === "PUT"
    })
    const url = new URL(request?.[0] instanceof Request ? request[0].url : String(request?.[0]))
    expect(url.origin).toBe("http://127.0.0.1:7676")
  })

  it("says the daemon's refusal, and keeps the selection", async () => {
    const refusal = "this would leave no model enabled"
    const failure = vi.spyOn(toast, "error").mockImplementation(() => "")
    daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
      const request = input instanceof Request ? input : new Request(String(input), init)
      if (request.method === "GET") return jsonResponse([])
      return errorResponse(409, "conflict", refusal)
    })
    table()
    await select(ALPHA, BETA)

    await user().click(screen.getByRole("button", { name: "Turn off" }))

    await waitFor(() =>
      expect(failure).toHaveBeenCalledWith("Could not change the models", {
        description: expect.stringContaining(refusal),
      }),
    )
    expect(screen.getByText("2 models selected")).toBeDefined()
    expect(rowCheckbox(ALPHA).getAttribute("aria-checked")).toBe("true")
  })
})

describe("gateway rows", () => {
  const GATEWAY = "claude-agent-acp:omlx/qwen"
  const rows: HostRow<ModelDto>[] = [
    ...CATALOG,
    { ...aModel({ id: GATEWAY, rank: "local", gateway: "omlx" }), host: "local" },
  ]

  it("shows the rank local on a locked control, with the reason", async () => {
    table({ models: rows })

    const row = rowCheckbox(GATEWAY).closest("tr") as HTMLElement
    expect(within(row).getByRole("cell", { name: "Local" })).toBeDefined()
    const rank = (await openRowMenu(GATEWAY)).getByRole("menuitem", { name: "Rank" })
    expect(rank.getAttribute("aria-disabled")).toBe("true")
    expect(rank.getAttribute("aria-haspopup")).toBeNull()
    const reason = document.getElementById(rank.getAttribute("aria-describedby") ?? "")
    expect(reason?.textContent).toBe("A gateway model is always local")
  })

  it("leaves gateway rows out of a bulk rank edit", async () => {
    table({ models: rows })
    await user().click(headerCheckbox())

    await user().click(screen.getByRole("combobox", { name: "Rank" }))
    await user().click(await screen.findByRole("option", { name: "Fast" }))

    await waitFor(() => expect(writes).toHaveLength(1))
    expect(writes[0]?.body).toEqual({
      models: [ALPHA, BETA, GAMMA, DELTA].map((id) => ({ id, rank: "fast" })),
    })
  })

  it("offers no bulk rank for gateway rows alone, and keeps their switch", async () => {
    table({ models: rows })
    await user().click(rowCheckbox(GATEWAY))

    const bulk = screen.getByRole("toolbar", { name: "Bulk actions" })
    const rank = within(bulk).getByRole("combobox", { name: "Rank" })
    expect((rank as HTMLButtonElement).disabled).toBe(true)
    expect(within(bulk).getByText("The rank of a gateway model stays local")).toBeDefined()
    await user().click(within(bulk).getByRole("button", { name: "Turn off" }))

    await waitFor(() => expect(writes).toHaveLength(1))
    expect(writes[0]?.body).toEqual({ models: [{ id: GATEWAY, enabled: false }] })
  })
})
