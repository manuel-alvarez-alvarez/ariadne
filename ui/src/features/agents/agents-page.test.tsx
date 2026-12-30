// @vitest-environment jsdom

/**
 * The agents screen and its dialog against a stubbed daemon.
 *
 * The screen is three rows off a DTO, so what is worth pinning is the round
 * trip: `PUT /v1/agents/{id}` replaces the flag list *whole*, which means a
 * dropped row has to leave as a shorter list rather than as an empty string,
 * and restoring the defaults has to send the daemon's own `default_flags`
 * back — there is no reset endpoint, and a list hand-copied from anywhere else
 * would silently drift from what Ariadne ships.
 *
 * The rest is what the screen says about a list before it is touched: how many
 * agents there are, whether each list is still the default — the only thing a
 * flag list on its own does not tell a reader — and what a daemon that answers
 * with no agents at all leaves on screen.
 */

import { screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { beforeEach, describe, expect, it, vi } from "vitest"
import { type AgentConfigDto, type ModelDto, qk } from "@/api"
import { Toaster } from "@/components/ui/sonner"
import { aModel, anAcpAgent, anAgentConfig } from "@/test/fixtures"
import { daemonFetch, errorResponse, jsonResponse, renderScreen } from "@/test/harness"
import { TestPageHeader } from "@/test/page-header"
import { openRowMenu } from "@/test/row-menu"
import { AgentsPage } from "./agents-page"

/** Customized: the default is there, with one flag added after it. */
const CLAUDE_CODE = anAgentConfig({
  extra_flags: ["--dangerously-skip-permissions", "--verbose"],
  default_flags: ["--dangerously-skip-permissions"],
})

/** Untouched: exactly what Ariadne ships. */
const CODEX = anAgentConfig({
  agent_id: "codex-acp",
  extra_flags: ["--dangerously-bypass-approvals-and-sandbox"],
  default_flags: ["--dangerously-bypass-approvals-and-sandbox"],
})

/** Emptied: the default dropped, which is a legitimate answer of its own. */
const OPENCODE = anAgentConfig({ agent_id: "opencode-acp", default_flags: ["--auto"] })

const OPUS = aModel({
  id: "claude-agent-acp:claude-opus-5",
  description: "the frontier model",
  rank: "frontier",
})
/** Offered by opencode-acp, so its id carries a `/` of its own. */
const LOCAL = aModel({
  id: "opencode-acp:anthropic/claude-sonnet-4",
  agent_id: "opencode-acp",
  enabled: false,
})

/** No ranking ran: what a daemon answers before its first refresh. */
const NO_RANKING = { running: false, total: 0, ranked: 0, failed: [] }

interface Recorded {
  method: string
  path: string
  body: {
    extra_flags?: string[]
    id?: string
    enabled?: boolean
    rank?: string | null
  } | null
}

let requests: Recorded[] = []

/** The last write that went out, whatever it was. */
function lastWrite(): Recorded | undefined {
  return requests.filter((one) => one.method !== "GET").at(-1)
}

/**
 * The daemon, storing what it is sent.
 *
 * A write is kept rather than only echoed, so the refetch the mutation
 * triggers answers with the new list — which is what makes "the row shows what
 * was saved" a test of the round trip rather than of the optimistic patch.
 */
function stubDaemon(
  configs: AgentConfigDto[] = [CLAUDE_CODE, CODEX, OPENCODE],
  models: ModelDto[] = [OPUS, LOCAL],
  /** Stands in for the one refusal there is: the last model left on. */
  refuse?: string,
  /** The one refusal a rank write can get: no such model in the catalog. */
  refuseRank?: string,
  acpAgents: ReturnType<typeof anAcpAgent>[] = [],
) {
  const stored = configs.map((config) => ({ ...config }))
  const catalog = models.map((model) => ({ ...model }))
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(String(input), init)
    const { pathname } = new URL(request.url)
    const raw = await request.text()
    const body = raw.length > 0 ? JSON.parse(raw) : null
    requests.push({ method: request.method, path: pathname, body })

    if (pathname === "/v1/models/ranking") return jsonResponse(NO_RANKING)
    if (pathname === "/v1/hosts") return jsonResponse([])
    if (pathname === "/v1/models/enabled") {
      if (refuse !== undefined) return errorResponse(409, "conflict", refuse)
      const model = catalog.find((one) => one.id === body?.id)
      if (!model) return jsonResponse({})
      model.enabled = body?.enabled ?? true
      return jsonResponse(model)
    }
    if (pathname === "/v1/models/batch") {
      const entries: { id: string; enabled?: boolean; rank?: ModelDto["rank"] }[] = body.models
      for (const entry of entries) {
        const model = catalog.find((one) => one.id === entry.id)
        if (model && entry.enabled !== undefined) model.enabled = entry.enabled
        if (model && entry.rank !== undefined) model.rank = entry.rank
      }
      return jsonResponse({
        models: entries.map((entry) => {
          const model = catalog.find((one) => one.id === entry.id)
          return { id: entry.id, enabled: model?.enabled ?? true, rank: model?.rank ?? null }
        }),
      })
    }
    if (pathname === "/v1/models/rank" && request.method === "PUT") {
      if (refuseRank !== undefined) return errorResponse(409, "conflict", refuseRank)
      const model = catalog.find((one) => one.id === body?.id)
      if (!model) return jsonResponse({})
      model.rank = (body?.rank ?? null) as ModelDto["rank"]
      return jsonResponse(model)
    }
    if (pathname === "/v1/models") return jsonResponse(catalog)
    if (pathname === "/v1/acp-agents") return jsonResponse(acpAgents)

    if (request.method === "PUT") {
      const kind = pathname.split("/").at(-1)
      const config = stored.find((one) => one.agent_id === kind)
      if (!config) return jsonResponse({})
      config.extra_flags = body?.extra_flags ?? []
      return jsonResponse(config)
    }
    return jsonResponse(stored)
  })
}

async function modelCell(id: string, value: string) {
  const row = (await screen.findByRole("cell", { name: id })).closest("tr") as HTMLElement
  return within(row).findByRole("cell", { name: value })
}

async function toggle(id: string, name: "Turn on" | "Turn off") {
  return (await openRowMenu(id)).getByRole("menuitem", { name })
}

async function openRank(user: ReturnType<typeof userEvent.setup>, id: string) {
  const menu = await openRowMenu(id)
  menu.getByRole("menuitem", { name: "Rank" }).focus()
  await user.keyboard("{ArrowRight}")
}

async function pickRank(user: ReturnType<typeof userEvent.setup>, id: string, label: string) {
  await openRank(user, id)
  await user.click(await screen.findByRole("menuitemradio", { name: label }))
}

/**
 * Brings one agent's tab to the front. Only the open tab is rendered, so every
 * assertion about an agent other than the first has to come through here.
 */
async function selectAgent(user: ReturnType<typeof userEvent.setup>, label: string) {
  await user.click(await screen.findByRole("tab", { name: new RegExp(`^${label}`) }))
  return screen.findByRole("tabpanel")
}

/** Opens the dialog on one agent, by its own edit button. */
async function openFlags(user: ReturnType<typeof userEvent.setup>, label: string) {
  await selectAgent(user, label)
  await user.click(await screen.findByRole("button", { name: `Edit ${label} flags` }))
  await screen.findByRole("dialog")
}

beforeEach(() => {
  requests = []
  stubDaemon()
})

// Testing Library only unmounts by itself under `globals: true`, which this
// project does not use — without this every screen stays in the document.

describe("AgentsPage", () => {
  it("gives every agent a tab, and opens on the daemon's first", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<AgentsPage />)

    // The strip is the list of agents there are, whichever one is open.
    expect(await screen.findByRole("tab", { name: /^claude-agent-acp/ })).toBeDefined()
    expect(screen.getByRole("tab", { name: /^codex-acp/ })).toBeDefined()
    expect(screen.getByRole("tab", { name: /^opencode-acp/ })).toBeDefined()

    // The first is open, so its flags are the ones on screen.
    expect(screen.getByText("--dangerously-skip-permissions")).toBeDefined()
    expect(screen.getByText("--verbose")).toBeDefined()
    expect(screen.queryByText("--dangerously-bypass-approvals-and-sandbox")).toBeNull()

    await selectAgent(user, "codex-acp")
    expect(await screen.findByText("--dangerously-bypass-approvals-and-sandbox")).toBeDefined()
    expect(screen.queryByText("--dangerously-skip-permissions")).toBeNull()
  })

  it("draws each agent's icon beside its tab, from the registry URL where nothing is bundled", async () => {
    const url = "https://cdn.agentclientprotocol.com/registry/v1/latest/opencode-acp.svg"
    stubDaemon([CLAUDE_CODE, CODEX, OPENCODE], [OPUS, LOCAL], undefined, undefined, [
      anAcpAgent({ id: "opencode-acp", icon: url }),
    ])
    renderScreen(<AgentsPage />)

    const opencode = await screen.findByRole("tab", { name: /^opencode-acp/ })
    await waitFor(() => expect(opencode.querySelector("img")?.getAttribute("src")).toBe(url))
    // Without an icon the tab shows the first letter of its id.
    expect(screen.getByRole("tab", { name: /^codex-acp/ }).textContent).toContain("c")
  })

  it("says whether the open tab's list has been moved off the defaults", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<AgentsPage />)

    // claude-agent-acp has a flag added, opencode-acp has the default dropped; only
    // codex-acp is still exactly what Ariadne ships.
    expect(await screen.findByText("Customized")).toBeDefined()

    await selectAgent(user, "codex-acp")
    // The same word the prompt sections use for a text nobody has moved.
    expect(await screen.findByText("Default")).toBeDefined()

    await selectAgent(user, "opencode-acp")
    expect(await screen.findByText("Customized")).toBeDefined()
    expect(screen.getByText(/none — Ariadne's own arguments only/)).toBeDefined()
  })

  it("puts the turned-off model count and ranking in the Refresh hint", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<AgentsPage />)

    await screen.findByRole("tablist")
    const refresh = screen.getByRole("button", { name: "Refresh" })
    expect(screen.queryByText("3 agents, 2 models, 1 turned off")).toBeNull()

    await user.hover(refresh)
    expect(await screen.findByText(/1 model turned off/)).toBeDefined()
    expect(screen.getByText(/it ranks each unranked model/)).toBeDefined()
  })

  it("shows only concrete model ids in the agent tables", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<AgentsPage />)

    const claude = await screen.findByRole("tabpanel")
    expect(await within(claude).findByText("claude-agent-acp:claude-opus-5")).toBeDefined()
    expect(within(claude).queryByText(/^claude-agent-acp$/)).toBeNull()
    const opencode = await selectAgent(user, "opencode-acp")
    expect(
      await within(opencode).findByText("opencode-acp:anthropic/claude-sonnet-4"),
    ).toBeDefined()
    expect(within(opencode).queryByText(/^opencode-acp$/)).toBeNull()
  })

  /**
   * The list is the daemon's, and a daemon that answers with none leaves a
   * headed table over nothing — so the table says it is empty rather than
   * looking like it is still loading.
   */
  it("says the list is empty rather than showing a bare table", async () => {
    stubDaemon([], [])
    renderScreen(<AgentsPage />)

    expect(await screen.findByText("No agents")).toBeDefined()
    expect(screen.queryByText("0 agents, 0 models")).toBeNull()
    expect(screen.getByRole("button", { name: "Refresh" })).toBeDefined()
    expect(screen.queryByRole("button", { name: /Edit .* flags/ })).toBeNull()
  })

  it("opens the dialog on the agent of the row it was clicked in", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<AgentsPage />)

    await openFlags(user, "codex-acp")

    expect(screen.getByRole("heading", { name: "codex-acp flags" })).toBeDefined()
    expect((screen.getByLabelText("Flag 1") as HTMLInputElement).value).toBe(
      "--dangerously-bypass-approvals-and-sandbox",
    )
  })
})

describe("editing an agent's flags", () => {
  it("sends the whole list, added row included, to that agent's endpoint", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<AgentsPage />)

    await openFlags(user, "codex-acp")
    await user.click(screen.getByRole("button", { name: "Add flag" }))
    await user.type(screen.getByLabelText("Flag 2"), "  --search  ")
    await user.click(screen.getByRole("button", { name: "Save flags" }))

    await waitFor(() => {
      expect(lastWrite()).toBeDefined()
    })
    expect(lastWrite()).toMatchObject({ method: "PUT", path: "/v1/agents/codex-acp" })
    // Trimmed, and the row that was already there kept its place.
    expect(lastWrite()?.body).toEqual({
      extra_flags: ["--dangerously-bypass-approvals-and-sandbox", "--search"],
    })
  })

  it("sends the shorter list when a row is removed, and the empty one when all are", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<AgentsPage />)

    await openFlags(user, "claude-agent-acp")
    await user.click(screen.getByRole("button", { name: "Remove flag 2" }))
    await user.click(screen.getByRole("button", { name: "Remove flag 1" }))
    await user.click(screen.getByRole("button", { name: "Save flags" }))

    await waitFor(() => {
      expect(lastWrite()).toBeDefined()
    })
    expect(lastWrite()?.body).toEqual({ extra_flags: [] })
  })

  it("closes once the write lands, and shows the daemon's answer in the row", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<AgentsPage />)

    await openFlags(user, "claude-agent-acp")
    await user.clear(screen.getByLabelText("Flag 2"))
    await user.type(screen.getByLabelText("Flag 2"), "--debug")
    await user.click(screen.getByRole("button", { name: "Save flags" }))

    await waitFor(() => {
      expect(screen.queryByRole("dialog")).toBeNull()
    })
    expect(await screen.findByText("--debug")).toBeDefined()
  })

  it("keeps a refused write on screen instead of closing on it", async () => {
    const user = userEvent.setup({ delay: null })
    daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
      const request = input instanceof Request ? input : new Request(String(input), init)
      // The catalog is a separate request and not what this is about; answering
      // it with the agent list would hand the models table agent configs.
      const { pathname } = new URL(request.url)
      if (pathname === "/v1/models/ranking") return jsonResponse(NO_RANKING)
      if (pathname === "/v1/models" || pathname === "/v1/hosts" || pathname === "/v1/acp-agents") {
        return jsonResponse([])
      }
      if (request.method !== "PUT") return jsonResponse([CLAUDE_CODE, CODEX, OPENCODE])
      return new Response(
        JSON.stringify({ error: { code: "bad_request", message: "unknown agent: codex-acp" } }),
        { status: 400, headers: { "content-type": "application/json" } },
      )
    })
    renderScreen(<AgentsPage />)

    await openFlags(user, "codex-acp")
    await user.click(screen.getByRole("button", { name: "Save flags" }))

    const alert = await screen.findByRole("alert")
    expect(alert.textContent).toContain("unknown agent")
    expect(screen.getByRole("dialog")).toBeDefined()
  })
})

describe("restoring the defaults", () => {
  it("fills the rows with the daemon's own default_flags and sends those back", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<AgentsPage />)

    // opencode-acp's default was dropped, so it has no rows to start from.
    await openFlags(user, "opencode-acp")
    await user.click(screen.getByRole("button", { name: "Restore defaults" }))

    expect((screen.getByLabelText("Flag 1") as HTMLInputElement).value).toBe("--auto")

    await user.click(screen.getByRole("button", { name: "Save flags" }))

    await waitFor(() => {
      expect(lastWrite()).toBeDefined()
    })
    expect(lastWrite()).toMatchObject({ method: "PUT", path: "/v1/agents/opencode-acp" })
    expect(lastWrite()?.body).toEqual({ extra_flags: ["--auto"] })
  })

  it("writes nothing on its own — the restore is a form edit like any other", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<AgentsPage />)

    await openFlags(user, "claude-agent-acp")
    await user.click(screen.getByRole("button", { name: "Restore defaults" }))

    expect(lastWrite()).toBeUndefined()
    expect(screen.getByRole("dialog")).toBeDefined()
  })

  it("is not offered on a list that is already the default", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<AgentsPage />)

    await openFlags(user, "codex-acp")

    expect(screen.queryByRole("button", { name: "Restore defaults" })).toBeNull()
  })
})

/**
 * The catalog, now that it is part of this screen rather than one of its own.
 *
 * The rows sit under the agent that runs them, so what is worth pinning beyond
 * the round trip is that they land in the right section — and that the id
 * still travels in the *body*, because a model id carries both `:` and, for
 * the ids some agents offer, `/`, which no path segment holds.
 */
describe("the models under each agent", () => {
  it("puts each model in the tab of the agent that runs it", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<AgentsPage />)

    // claude-agent-acp's tab holds the Claude model and not opencode-acp's.
    const claude = (await screen.findByRole("tabpanel")) as HTMLElement
    expect(within(claude).getByText(OPUS.id)).toBeDefined()
    expect(within(claude).getByText("the frontier model")).toBeDefined()
    expect(within(claude).queryByText(LOCAL.id)).toBeNull()

    const opencode = (await selectAgent(user, "opencode-acp")) as HTMLElement
    expect(within(opencode).getByText(LOCAL.id)).toBeDefined()
    expect(within(opencode).queryByText(OPUS.id)).toBeNull()
  })

  /** Each tab carries the size of the catalog behind it, loaded or not. */
  it("counts each agent's catalog on its tab", async () => {
    renderScreen(<AgentsPage />)

    // A tab's name is its word alone; the pill beside it carries the count.
    const count = async (agent: string) =>
      within(await screen.findByRole("tab", { name: agent }))
        .getByLabelText(/models?$/)
        .getAttribute("aria-label")
    expect(await count("claude-agent-acp")).toBe("1 model")
    expect(await count("opencode-acp")).toBe("1 model")
    // An agent the catalog has nothing for still says so, rather than nothing.
    expect(await count("codex-acp")).toBe("0 models")
  })

  it("shows whether each one can be staffed on", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<AgentsPage />)

    expect(await modelCell(OPUS.id, "Available")).toBeDefined()
    await selectAgent(user, "opencode-acp")
    expect(await modelCell(LOCAL.id, "Off")).toBeDefined()
  })

  it("sends the id in the body, so a model named with a slash still travels", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<AgentsPage />)

    await selectAgent(user, "opencode-acp")
    await user.click(await toggle(LOCAL.id, "Turn on"))

    await waitFor(() => expect(lastWrite()).toBeDefined())
    const write = lastWrite()
    expect(write?.method).toBe("PUT")
    // Not `/v1/models/opencode-acp:anthropic/claude-sonnet-4`, which is two
    // segments and matches no route.
    expect(write?.path).toBe("/v1/models/enabled")
    expect(write?.body).toEqual({ id: LOCAL.id, enabled: true })

    await waitFor(async () => expect(await modelCell(LOCAL.id, "Available")).toBeDefined())
  })

  it("turns a model off", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<AgentsPage />)

    await user.click(await toggle(OPUS.id, "Turn off"))

    await waitFor(() => expect(lastWrite()?.body).toEqual({ id: OPUS.id, enabled: false }))
    await waitFor(async () => expect(await modelCell(OPUS.id, "Off")).toBeDefined())
  })

  /**
   * The daemon refuses the last model left on. A switch that springs back with
   * nothing said reads as a click that never registered, so the reason it gave
   * is what the screen shows — and the row goes back to what the daemon still
   * says rather than to what was asked for.
   */
  it("says why, where the daemon refuses to turn a model off", async () => {
    const refusal = "`claude-agent-acp:claude-opus-5` is the last model left enabled"
    stubDaemon([CLAUDE_CODE], [{ ...OPUS, enabled: true }], refusal)
    const user = userEvent.setup({ delay: null })
    renderScreen(
      <>
        <Toaster />
        <AgentsPage />
      </>,
    )

    await user.click(await toggle(OPUS.id, "Turn off"))

    expect(await screen.findByText(refusal)).toBeDefined()
    expect(await modelCell(OPUS.id, "Available")).toBeDefined()
  })

  /**
   * An agent the daemon knows but reported no catalog for still gets its section:
   * the flags are the other half of it, and a headed table over nothing looks
   * like one that is still loading.
   */
  it("says which agent has no catalog rather than leaving a bare table", async () => {
    stubDaemon([CLAUDE_CODE], [])
    renderScreen(<AgentsPage />)

    expect(await screen.findByText(/the daemon reported none for this agent/i)).toBeDefined()
    expect(screen.getByText("ariadne models ls")).toBeDefined()
    // The flags are still there: only the catalog was empty.
    expect(screen.getByText("--verbose")).toBeDefined()
  })
})

/**
 * The rank beside the switch: the user's own ordering of a model against the
 * others its agent offers, so the orchestrator staffs the smallest one a task
 * earns. `PUT /v1/models/rank` mirrors the enabled write in every way that
 * matters here — the id in the body, the row patched from the daemon's
 * answer, a refusal shown rather than swallowed — so these tests are the same
 * shape as "the models under each agent" above, for the picker instead of the
 * switch.
 */
describe("ranking a model", () => {
  it("shows the rank of a ranked model, and an unranked model as unranked", async () => {
    renderScreen(<AgentsPage />)

    // OPUS is fixtured with rank "frontier", LOCAL with none.
    expect(await modelCell(OPUS.id, "Frontier")).toBeDefined()
    const user = userEvent.setup({ delay: null })
    await selectAgent(user, "opencode-acp")
    expect(await modelCell(LOCAL.id, "Unranked")).toBeDefined()
  })

  it("says what each rank means, in the Rank submenu", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<AgentsPage />)

    await openRank(user, OPUS.id)

    expect(
      await screen.findByText(
        "the vendor's most capable and most costly model, for the hardest work only",
      ),
    ).toBeDefined()
    expect(screen.getByText("a highly capable model, for hard work")).toBeDefined()
    expect(screen.getByText("the default for most tasks")).toBeDefined()
    expect(screen.getByText("the cheapest model that still earns a task")).toBeDefined()
    expect(screen.getByText("off the ladder — staffed only where a task names it")).toBeDefined()
  })

  it.each([
    ["Flagship", "flagship"],
    ["Frontier", "frontier"],
    ["Balanced", "balanced"],
    ["Fast", "fast"],
    ["Local", "local"],
  ])("sends %s as its lowercase word, with the id in the body", async (label, rank) => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<AgentsPage />)
    await selectAgent(user, "opencode-acp")
    await pickRank(user, LOCAL.id, label)

    await waitFor(() => {
      expect(lastWrite()).toMatchObject({
        method: "PUT",
        path: "/v1/models/rank",
        body: { id: LOCAL.id, rank },
      })
    })
  })

  it("sends null to clear a rank back to unranked", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<AgentsPage />)

    await pickRank(user, OPUS.id, "Unranked")

    await waitFor(() => expect(lastWrite()).toBeDefined())
    expect(lastWrite()).toMatchObject({ method: "PUT", path: "/v1/models/rank" })
    expect(lastWrite()?.body).toEqual({ id: OPUS.id, rank: null })
    expect(await modelCell(OPUS.id, "Unranked")).toBeDefined()
  })

  it("refreshes the catalog through the models query key after a change", async () => {
    const { queryClient } = renderScreen(<AgentsPage />)
    const user = userEvent.setup({ delay: null })
    const invalidated = vi.spyOn(queryClient, "invalidateQueries")

    await pickRank(user, OPUS.id, "Fast")

    await waitFor(() => expect(lastWrite()).toBeDefined())
    const keys = invalidated.mock.calls.map((call) => call[0]?.queryKey)
    expect(keys).toContainEqual(qk.models.lists("local"))
  })

  /**
   * The one refusal a rank write can get: no such model in the catalog. Said
   * here rather than swallowed, the same way a refused enable/disable is —
   * springing the picker back with nothing said would read as a pick that
   * never registered.
   */
  it("says why, where the daemon refuses to rank a model", async () => {
    const refusal = "no such model in the catalog"
    stubDaemon([CLAUDE_CODE], [OPUS, LOCAL], undefined, refusal)
    const user = userEvent.setup({ delay: null })
    renderScreen(
      <>
        <Toaster />
        <AgentsPage />
      </>,
    )

    await pickRank(user, OPUS.id, "Fast")

    expect(await screen.findByText(refusal)).toBeDefined()
    expect(await modelCell(OPUS.id, "Frontier")).toBeDefined()
  })
})

/** The checkboxes and the bar over the table: several rows edited in one write. */
describe("editing several models at once", () => {
  it("turns the selected models off through one batch write, and shows the answer in the rows", async () => {
    const user = userEvent.setup({ delay: null })
    stubDaemon([CLAUDE_CODE], [OPUS, aModel({ id: "claude-agent-acp:haiku" })])
    renderScreen(<AgentsPage />)

    await user.click(await screen.findByRole("checkbox", { name: "Select all models" }))
    await user.click(screen.getByRole("button", { name: "Turn off" }))

    await waitFor(() => expect(lastWrite()).toBeDefined())
    expect(lastWrite()).toMatchObject({ method: "PUT", path: "/v1/models/batch" })
    expect(lastWrite()?.body).toEqual({
      models: [
        { id: OPUS.id, enabled: false },
        { id: "claude-agent-acp:haiku", enabled: false },
      ],
    })
    await waitFor(async () => expect(await modelCell(OPUS.id, "Off")).toBeDefined())
  })

  it("says the daemon's refusal of a batch, and leaves the rows selected", async () => {
    const user = userEvent.setup({ delay: null })
    daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
      const request = input instanceof Request ? input : new Request(String(input), init)
      const { pathname } = new URL(request.url)
      if (pathname === "/v1/models/batch") {
        return errorResponse(409, "conflict", "it would leave no model enabled")
      }
      if (pathname === "/v1/models") return jsonResponse([OPUS])
      if (pathname === "/v1/models/ranking") return jsonResponse(NO_RANKING)
      if (pathname === "/v1/hosts" || pathname === "/v1/acp-agents") return jsonResponse([])
      return jsonResponse([CLAUDE_CODE])
    })
    renderScreen(
      <>
        <Toaster />
        <AgentsPage />
      </>,
    )

    await user.click(await screen.findByRole("checkbox", { name: `Select ${OPUS.id}` }))
    await user.click(screen.getByRole("button", { name: "Turn off" }))

    expect(await screen.findByText(/it would leave no model enabled/)).toBeDefined()
    expect(screen.getByText("1 model selected")).toBeDefined()
    expect(await modelCell(OPUS.id, "Available")).toBeDefined()
  })
})

/**
 * `POST /v1/acp-agents/refresh` reprobes the registry, so this is the one
 * control on the screen that is not a read of a query — the daemon answers
 * with the ACP registry alone, and it is the agent configs and the model
 * catalog behind the tabs that have to be asked again on its say.
 */
describe("refreshing the ACP agents", () => {
  it("posts to the refresh endpoint once, and reloads the configs, the ACP agents and the models", async () => {
    const user = userEvent.setup({ delay: null })
    const { queryClient } = renderScreen(<AgentsPage />)
    await screen.findByRole("tab", { name: /^claude-agent-acp/ })
    requests = []
    const invalidated = vi.spyOn(queryClient, "invalidateQueries")

    await user.click(screen.getByRole("button", { name: "Refresh" }))

    await waitFor(() => {
      expect(requests.filter((one) => one.path === "/v1/acp-agents/refresh")).toHaveLength(1)
    })
    // Reloaded because the refresh can move them, not because they were asked
    // for their own sake — a GET beside the POST is the proof of that.
    await waitFor(() => {
      expect(requests.some((one) => one.method === "GET" && one.path === "/v1/agents")).toBe(true)
    })
    expect(requests.some((one) => one.method === "GET" && one.path === "/v1/models")).toBe(true)
    // The ACP registry is not otherwise read by this screen, so its own
    // reload shows only as the invalidation the mutation asked for.
    const keys = invalidated.mock.calls.map((call) => call[0]?.queryKey)
    expect(keys).toContainEqual(qk.acpAgents.lists("local"))
    expect(keys).toContainEqual(qk.agents.lists("local"))
    expect(keys).toContainEqual(qk.models.lists("local"))
  })

  it("shows a pending state while the call is running", async () => {
    const user = userEvent.setup({ delay: null })
    let resolveRefresh: (() => void) | undefined
    daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
      const request = input instanceof Request ? input : new Request(String(input), init)
      const { pathname } = new URL(request.url)
      if (pathname === "/v1/acp-agents/refresh") {
        await new Promise<void>((resolve) => {
          resolveRefresh = resolve
        })
        return jsonResponse([])
      }
      if (pathname === "/v1/models") return jsonResponse([OPUS, LOCAL])
      if (pathname === "/v1/models/ranking") return jsonResponse(NO_RANKING)
      if (pathname === "/v1/hosts" || pathname === "/v1/acp-agents") return jsonResponse([])
      return jsonResponse([CLAUDE_CODE, CODEX, OPENCODE])
    })
    renderScreen(<AgentsPage />)
    await screen.findByRole("tab", { name: /^claude-agent-acp/ })

    const button = screen.getByRole("button", { name: "Refresh" })
    await user.click(button)

    await waitFor(() => expect(button.getAttribute("aria-busy")).toBe("true"))
    resolveRefresh?.()
    await waitFor(() => expect(button.getAttribute("aria-busy")).not.toBe("true"))
  })

  it("shows an error on a failed call, and keeps the screen as it was", async () => {
    const user = userEvent.setup({ delay: null })
    daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
      const request = input instanceof Request ? input : new Request(String(input), init)
      const { pathname } = new URL(request.url)
      if (pathname === "/v1/acp-agents/refresh") {
        return errorResponse(500, "internal", "the registry is not answering")
      }
      if (pathname === "/v1/models") return jsonResponse([OPUS, LOCAL])
      if (pathname === "/v1/models/ranking") return jsonResponse(NO_RANKING)
      if (pathname === "/v1/hosts" || pathname === "/v1/acp-agents") return jsonResponse([])
      return jsonResponse([CLAUDE_CODE, CODEX, OPENCODE])
    })
    renderScreen(
      <>
        <Toaster />
        <AgentsPage />
      </>,
    )
    await screen.findByRole("tab", { name: /^claude-agent-acp/ })

    await user.click(screen.getByRole("button", { name: "Refresh" }))

    expect(await screen.findByText(/the registry is not answering/)).toBeDefined()
    // Still the same three tabs — the failed refresh took nothing with it.
    expect(screen.getByRole("tab", { name: /^claude-agent-acp/ })).toBeDefined()
    expect(screen.getByRole("tab", { name: /^codex-acp/ })).toBeDefined()
    expect(screen.getByRole("tab", { name: /^opencode-acp/ })).toBeDefined()
  })
})

it("places Add agent, Refresh and the shown tab's model filters in the header", async () => {
  stubDaemon()
  renderScreen(
    <TestPageHeader>
      <AgentsPage />
    </TestPageHeader>,
  )

  const header = within(screen.getByRole("banner"))
  expect(header.getByRole("button", { name: "Add agent" })).toBeTruthy()
  expect(header.getByRole("button", { name: "Refresh" })).toBeTruthy()
  expect(await header.findByRole("searchbox", { name: "Search models" })).toBeTruthy()
  expect(header.getByRole("combobox", { name: "Filter by rank" })).toBeTruthy()
  expect(header.getByRole("combobox", { name: "Filter by available" })).toBeTruthy()

  await userEvent.setup({ delay: null }).click(screen.getByRole("tab", { name: "codex-acp" }))
  expect(header.queryByRole("searchbox", { name: "Search models" })).toBeNull()
  expect(header.getByRole("button", { name: "Refresh" })).toBeTruthy()
})
