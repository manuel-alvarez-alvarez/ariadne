// @vitest-environment jsdom

/**
 * The agents screen over a settings daemon and a named host: one tab per agent
 * for every selected host at once, the flags, ranks and switches written to
 * `local` whichever host a row came from.
 */

import { act, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { toast } from "sonner"
import { afterEach, expect, it, vi } from "vitest"
import { dispatchDomainEvent } from "@/events/dispatch"
import { useSettingsStore } from "@/stores/settings"
import { aModel, anAcpAgent, anAgentConfig } from "@/test/fixtures"
import { jsonResponse, renderScreen } from "@/test/harness"
import { BOX, forgetHosts, LOCAL, stubHosts } from "@/test/hosts"
import { openRowMenu } from "@/test/row-menu"
import { byContent, contentOf } from "@/test/text-content"
import { AgentsPage } from "./agents-page"

afterEach(() => {
  vi.restoreAllMocks()
  forgetHosts()
  useSettingsStore.setState({ hostFilter: "" })
})

const MODEL = "claude-agent-acp:claude-opus-5"

function answers(flag: string, enabled: boolean) {
  return {
    "/v1/agents": [anAgentConfig({ extra_flags: [flag], default_flags: [] })],
    "/v1/models": [aModel({ id: MODEL, enabled })],
    "/v1/acp-agents": [],
    "/v1/models/enabled": (_url: URL, request: Request) =>
      request.method === "PUT" ? jsonResponse(aModel({ id: MODEL, enabled: !enabled })) : undefined,
  }
}

const user = () => userEvent.setup({ delay: null })
const localPuts = (seen: ReturnType<typeof stubHosts>) =>
  seen.filter((request) => request.method === "PUT" && request.origin === "http://127.0.0.1:7676")

async function modelRow(id = MODEL) {
  return within((await screen.findByText(id, { exact: true })).closest("tr") as HTMLElement)
}

async function chooseFast() {
  const menu = await openRowMenu(MODEL)
  menu.getByRole("menuitem", { name: "Rank" }).focus()
  await user().keyboard("{ArrowRight}")
  await user().click(await screen.findByRole("menuitemradio", { name: "Fast" }))
}

it("makes one tab and one row of an agent and a model two hosts share, with no switcher chips", async () => {
  stubHosts({ local: answers("--on-local", true), box: answers("--on-box", true) })
  renderScreen(<AgentsPage />)

  expect(await screen.findAllByRole("tab", { name: /claude-agent-acp/ })).toHaveLength(1)
  expect(
    await screen.findAllByRole("button", { name: /^Actions for claude-agent-acp:/ }),
  ).toHaveLength(1)
  expect(screen.queryByRole("group", { name: "Host" })).toBeNull()
  expect(screen.queryByRole("button", { name: "box" })).toBeNull()
  // The flags shown are local's, with no note of the host whose flags differ.
  expect(await screen.findByText("--on-local")).toBeTruthy()
  expect(screen.queryByText("--on-box")).toBeNull()
  expect(screen.queryByText(/not yet matching local/)).toBeNull()
})

it("names the hosts that offer a model in its Hosts column", async () => {
  stubHosts({
    local: answers("--on-local", true),
    box: {
      ...answers("--on-box", true),
      "/v1/models": [aModel({ id: MODEL }), aModel({ id: "claude-agent-acp:only-box" })],
    },
  })
  renderScreen(<AgentsPage />)

  const shared = (await screen.findByText(MODEL)).closest("tr") as HTMLElement
  expect(within(shared).getByRole("cell", { name: "localbox" })).toBeTruthy()
  const only = screen.getByText("claude-agent-acp:only-box").closest("tr") as HTMLElement
  expect(within(only).getByRole("cell", { name: "box" })).toBeTruthy()
})

it("writes a switch to local, whichever host the row came from", async () => {
  const seen = stubHosts({
    local: answers("--on-local", true),
    box: {
      ...answers("--on-box", true),
      "/v1/models": [aModel({ id: "claude-agent-acp:only-box" })],
    },
  })
  renderScreen(<AgentsPage />)

  await user().click(
    (await openRowMenu("claude-agent-acp:only-box")).getByRole("menuitem", { name: "Turn off" }),
  )

  await waitFor(() => expect(seen.some((request) => request.method === "PUT")).toBe(true))
  const writes = seen.filter((request) => request.method === "PUT")
  expect(writes).toHaveLength(1)
  expect(writes[0]?.origin).toBe("http://127.0.0.1:7676")
  expect(writes[0]?.url.pathname).toBe("/v1/models/enabled")
  expect(JSON.parse(writes[0]?.body ?? "{}")).toEqual({
    id: "claude-agent-acp:only-box",
    enabled: false,
  })
})

it("keeps the rank of a model only a remote host offers where it was picked, with no flicker", async () => {
  const stored = aModel({ id: MODEL, rank: null })
  stubHosts({
    local: {
      ...answers("--on-local", true),
      "/v1/models": [],
      "/v1/models/rank": () => jsonResponse({ ...stored, rank: "fast" }),
    },
    box: { ...answers("--on-box", true), "/v1/models": [stored] },
  })
  renderScreen(<AgentsPage />)

  await chooseFast()

  expect(await (await modelRow()).findByRole("cell", { name: "Fast" })).toBeTruthy()
})

it("reads local beside the picked host, and shows local's rank and switch", async () => {
  useSettingsStore.setState({ hostFilter: "box" })
  const seen = stubHosts({
    local: {
      ...answers("--on-local", true),
      "/v1/models": [aModel({ id: MODEL, rank: "frontier" })],
    },
    box: { ...answers("--on-box", true), "/v1/models": [aModel({ id: MODEL, rank: "fast" })] },
  })
  renderScreen(<AgentsPage />)

  expect(await (await modelRow()).findByRole("cell", { name: "Frontier" })).toBeTruthy()
  expect(screen.queryByRole("columnheader", { name: "Hosts" })).toBeNull()
  expect(
    seen.some(
      (request) =>
        request.origin === "http://127.0.0.1:7676" && request.url.pathname === "/v1/models",
    ),
  ).toBe(true)
})

it("shows only local when a named host goes down", async () => {
  stubHosts({ local: answers("--on-local", true) }, [
    LOCAL,
    { ...BOX, status: "down", error: "connection refused" },
  ])
  renderScreen(<AgentsPage />)

  expect(await screen.findByText("--on-local")).toBeTruthy()
  expect(
    await screen.findAllByRole("button", { name: /^Actions for claude-agent-acp:/ }),
  ).toHaveLength(1)
  expect(screen.queryByRole("columnheader", { name: "Hosts" })).toBeNull()
})

it("says which host's agents failed to load beside the agents of the host that answered, with a retry", async () => {
  let failing = true
  stubHosts({
    local: answers("--on-local", true),
    box: {
      ...answers("--on-box", true),
      "/v1/agents": () =>
        failing
          ? new Response(JSON.stringify({ error: { code: "boom", message: "box is broken" } }), {
              status: 500,
              headers: { "content-type": "application/json" },
            })
          : jsonResponse([anAgentConfig({ extra_flags: ["--on-box"], default_flags: [] })]),
    },
  })
  renderScreen(<AgentsPage />)

  expect(await screen.findByText(byContent("Could not load the agents on box"))).toBeTruthy()
  expect(await screen.findByText("--on-local")).toBeTruthy()

  failing = false
  await user().click(screen.getByRole("button", { name: "Retry" }))
  await waitFor(() =>
    expect(screen.queryByText(byContent("Could not load the agents on box"))).toBeNull(),
  )
})

const broken = () =>
  new Response(JSON.stringify({ error: { code: "boom", message: "it is broken" } }), {
    status: 500,
    headers: { "content-type": "application/json" },
  })

it("names the failed host beside a host that answered with no agents", async () => {
  stubHosts({
    local: { ...answers("--on-local", true), "/v1/agents": [] },
    box: { ...answers("--on-box", true), "/v1/agents": broken },
  })
  renderScreen(<AgentsPage />)

  expect(await screen.findByText(byContent("Could not load the agents on box"))).toBeTruthy()
  expect(await screen.findByText("No agents")).toBeTruthy()
  expect(screen.getByRole("button", { name: "Retry" })).toBeTruthy()
})

it("names every host whose agents failed, each with a retry, when none answered", async () => {
  stubHosts({
    local: { ...answers("--on-local", true), "/v1/agents": broken },
    box: { ...answers("--on-box", true), "/v1/agents": broken },
  })
  renderScreen(<AgentsPage />)

  expect(await screen.findByText(byContent("Could not load the agents on local"))).toBeTruthy()
  expect(await screen.findByText(byContent("Could not load the agents on box"))).toBeTruthy()
  expect(screen.getAllByRole("button", { name: "Retry" })).toHaveLength(2)
})

const OTHER = "opencode"

function twoAgents(flag: string, models: unknown[]) {
  return {
    ...answers(flag, true),
    "/v1/agents": [
      anAgentConfig({ extra_flags: [flag], default_flags: [] }),
      anAgentConfig({ agent_id: OTHER, extra_flags: [`${flag}-${OTHER}`], default_flags: [] }),
    ],
    "/v1/models": models,
  }
}

const skeletons = () => document.querySelectorAll('[data-slot="skeleton"]').length

it("shows a loading row, not 'No models', while a host's models load", async () => {
  stubHosts({
    local: { ...answers("--on-local", true), "/v1/models": [] },
    // The models of box never answer.
    box: { ...answers("--on-box", true), "/v1/models": () => new Promise<Response>(() => {}) },
  })
  renderScreen(<AgentsPage />)

  expect(await screen.findByText("--on-local")).toBeTruthy()
  await waitFor(() => expect(skeletons()).toBeGreaterThan(0))
  expect(screen.queryByText(/No models/)).toBeNull()
})

it("keeps the rows that arrived and appends a loading row while another host's models load", async () => {
  stubHosts({
    local: answers("--on-local", true),
    box: { ...answers("--on-box", true), "/v1/models": () => new Promise<Response>(() => {}) },
  })
  renderScreen(<AgentsPage />)

  expect(await screen.findByRole("button", { name: `Actions for ${MODEL}` })).toBeTruthy()
  expect(skeletons()).toBeGreaterThan(0)
})

it("says 'No models' once every host answered none", async () => {
  stubHosts({
    local: { ...answers("--on-local", true), "/v1/models": [] },
    box: { ...answers("--on-box", true), "/v1/models": [] },
  })
  renderScreen(<AgentsPage />)

  expect(await screen.findByText(/No models/)).toBeTruthy()
})

it("shows the error of a host's models in the table, with its name and Retry", async () => {
  let failing = true
  stubHosts({
    local: { ...answers("--on-local", true), "/v1/models": [] },
    box: {
      ...answers("--on-box", true),
      "/v1/models": () => (failing ? broken() : jsonResponse([aModel({ id: MODEL })])),
    },
  })
  renderScreen(<AgentsPage />)

  expect(
    await screen.findByText(byContent("Could not load the models on box: it is broken (boom)")),
  ).toBeTruthy()

  failing = false
  const retries = screen.getAllByRole("button", { name: "Retry" })
  await user().click(retries[retries.length - 1] as HTMLElement)
  expect(await screen.findByRole("button", { name: `Actions for ${MODEL}` })).toBeTruthy()
  expect(screen.queryByText(/Could not load the models on box/)).toBeNull()
})

it("counts the models of the agent over the hosts, one for each id, and the models turned off", async () => {
  stubHosts({
    local: {
      ...answers("--on-local", true),
      "/v1/models": [aModel({ id: "claude-agent-acp:a", enabled: false })],
    },
    box: {
      ...answers("--on-box", true),
      "/v1/models": [
        aModel({ id: "claude-agent-acp:a", enabled: false }),
        aModel({ id: "claude-agent-acp:b" }),
      ],
    },
  })
  renderScreen(<AgentsPage />)

  expect(await screen.findByLabelText("2 models")).toBeTruthy()

  await user().hover(screen.getByRole("button", { name: "Refresh" }))
  expect(await screen.findAllByText(byContent(/1 model turned off\./))).not.toHaveLength(0)
})

it("holds back a host's rank and switch until local's catalog answers", async () => {
  let release: (response: Response) => void = () => {}
  stubHosts({
    local: {
      ...answers("--on-local", true),
      "/v1/models": () => new Promise<Response>((resolve) => (release = resolve)),
    },
    box: {
      ...answers("--on-box", true),
      "/v1/models": [aModel({ id: MODEL, rank: "fast", enabled: false })],
    },
  })
  renderScreen(<AgentsPage />)

  expect(await screen.findByLabelText(`Loading ${MODEL} rank`)).toBeTruthy()
  expect(screen.getByLabelText(`Loading ${MODEL} available`)).toBeTruthy()
  expect(screen.queryByRole("button", { name: `Actions for ${MODEL}` })).toBeNull()

  release(jsonResponse([aModel({ id: MODEL, rank: "frontier", enabled: true })]))
  const row = await modelRow()
  expect(await row.findByRole("cell", { name: "Frontier" })).toBeTruthy()
  expect(row.getByRole("cell", { name: "Available" })).toBeTruthy()
})

it("holds back a host's flags until local's agents answer, and offers no edit meanwhile", async () => {
  let release: (response: Response) => void = () => {}
  stubHosts({
    local: {
      ...answers("--on-local", true),
      "/v1/agents": () => new Promise<Response>((resolve) => (release = resolve)),
    },
    box: answers("--on-box", true),
  })
  renderScreen(<AgentsPage />)

  expect(await screen.findByLabelText("Loading flags")).toBeTruthy()
  expect(screen.queryByText("--on-box")).toBeNull()
  expect(
    (screen.getByRole("button", { name: /Edit claude-agent-acp flags/ }) as HTMLButtonElement)
      .disabled,
  ).toBe(true)

  release(jsonResponse([anAgentConfig({ extra_flags: ["--on-local"], default_flags: [] })]))
  expect(await screen.findByText("--on-local")).toBeTruthy()
  expect(screen.queryByLabelText("Loading flags")).toBeNull()
})

it("waits for local's catalog before counting the models turned off", async () => {
  stubHosts({
    local: { ...answers("--on-local", true), "/v1/models": () => new Promise<Response>(() => {}) },
    box: answers("--on-box", true),
  })
  renderScreen(<AgentsPage />)

  await user().hover(await screen.findByRole("button", { name: "Refresh" }))
  expect(await screen.findByLabelText("Loading model count")).toBeTruthy()
})

it("keeps the tab an agent has on a host that lists it only through its ACP discovery", async () => {
  stubHosts({
    local: answers("--on-local", true),
    box: {
      ...answers("--on-box", true),
      "/v1/agents": [],
      "/v1/acp-agents": [anAcpAgent({ id: "gemini-acp" })],
    },
  })
  renderScreen(<AgentsPage />)

  expect(await screen.findByRole("tab", { name: /gemini-acp/ })).toBeTruthy()
  expect(screen.getByRole("tab", { name: /claude-agent-acp/ })).toBeTruthy()
})

it("shows what each host's discovery made of the agent, each host by its pill", async () => {
  stubHosts({
    local: { ...answers("--on-local", true), "/v1/acp-agents": [anAcpAgent()] },
    box: {
      ...answers("--on-box", true),
      "/v1/acp-agents": [
        anAcpAgent({ status: "ready", degraded: ["no_efforts", "no_restart_resume"] }),
      ],
    },
  })
  renderScreen(<AgentsPage />)

  const status = await screen.findByRole("list", { name: "ACP status" })
  const local = within(await within(status).findByTestId("acp-local"))
  expect(local.getByRole("img", { name: "local" })).toBeTruthy()
  expect(local.getByText("ready")).toBeTruthy()
  expect(local.queryByText("no_efforts")).toBeNull()
  const box = within(within(status).getByTestId("acp-box"))
  expect(box.getByRole("img", { name: "box" })).toBeTruthy()
  expect(box.getByText("ready")).toBeTruthy()
  expect(box.getByText("no_efforts")).toBeTruthy()
  expect(box.getByText("no_restart_resume")).toBeTruthy()
})

it("says a host rejected the agent, and why", async () => {
  stubHosts({
    local: { ...answers("--on-local", true), "/v1/acp-agents": [anAcpAgent()] },
    box: {
      ...answers("--on-box", true),
      "/v1/acp-agents": [
        anAcpAgent({ status: "rejected", rejection_reason: "no session/new support" }),
      ],
    },
  })
  renderScreen(<AgentsPage />)

  const box = within(await screen.findByTestId("acp-box"))
  expect(box.getByText("rejected")).toBeTruthy()
  expect(box.getByText("no session/new support")).toBeTruthy()
})

it("names no host in the ACP status where one host is selected", async () => {
  useSettingsStore.setState({ hostFilter: "box" })
  stubHosts({
    local: answers("--on-local", true),
    box: { ...answers("--on-box", true), "/v1/acp-agents": [anAcpAgent()] },
  })
  renderScreen(<AgentsPage />)

  const box = within(await screen.findByTestId("acp-box"))
  expect(box.getByText("ready")).toBeTruthy()
  expect(box.queryByRole("img", { name: "box" })?.getAttribute("aria-label")).toBeUndefined()
})

it("keeps the models selected on a tab only until the tab changes", async () => {
  stubHosts({
    local: twoAgents("--on-local", [aModel({ id: MODEL })]),
    box: twoAgents("--on-box", [aModel({ id: MODEL })]),
  })
  renderScreen(<AgentsPage />)

  await user().click(await screen.findByRole("checkbox", { name: `Select ${MODEL}` }))
  expect(screen.getByText("1 model selected")).toBeTruthy()

  await user().click(screen.getByRole("tab", { name: new RegExp(OTHER) }))
  await user().click(screen.getByRole("tab", { name: /claude-agent-acp/ }))
  expect(
    (await screen.findByRole("checkbox", { name: `Select ${MODEL}` })).getAttribute("aria-checked"),
  ).toBe("false")
  expect(screen.queryByText("1 model selected")).toBeNull()
})

it("names local in the flags dialog and writes the list to local, for an agent only a host lists", async () => {
  const success = vi.spyOn(toast, "success").mockImplementation(() => "")
  const seen = stubHosts({
    local: {
      ...answers("--on-local", true),
      "/v1/agents": [],
      "/v1/agents/claude-agent-acp": () =>
        jsonResponse(anAgentConfig({ extra_flags: ["--on-box"], default_flags: [] })),
    },
    box: answers("--on-box", true),
  })
  renderScreen(<AgentsPage />)

  await user().click(await screen.findByRole("button", { name: /Edit claude-agent-acp flags/ }))
  expect(
    await screen.findByRole("heading", { name: "claude-agent-acp flags on local" }),
  ).toBeTruthy()
  await user().click(screen.getByRole("button", { name: "Save flags" }))

  await waitFor(() => expect(success.mock.calls[0]?.[0]).toBe("Flags saved on local"))
  const writes = localPuts(seen)
  expect(writes).toHaveLength(1)
  expect(writes[0]?.url.pathname).toBe("/v1/agents/claude-agent-acp")
  expect(JSON.parse(writes[0]?.body ?? "{}")).toEqual({ extra_flags: ["--on-box"] })
})

it("toasts a model switched, and a rank the daemon refuses", async () => {
  const success = vi.spyOn(toast, "success").mockImplementation(() => "")
  const error = vi.spyOn(toast, "error").mockImplementation(() => "")
  stubHosts({
    local: {
      ...answers("--on-local", true),
      "/v1/models/rank": () =>
        new Response(JSON.stringify({ error: { code: "boom", message: "refused" } }), {
          status: 500,
          headers: { "content-type": "application/json" },
        }),
    },
    box: answers("--on-box", true),
  })
  renderScreen(<AgentsPage />)

  await user().click((await openRowMenu(MODEL)).getByRole("menuitem", { name: "Turn off" }))
  await waitFor(() => expect(contentOf(success.mock.calls[0]?.[0])).toBe("Model turned off"))

  await chooseFast()
  await waitFor(() => expect(contentOf(error.mock.calls[0]?.[0])).toBe("Could not change the rank"))
})

it("refreshes local after the hosts, and shows its ranks where a host's refresh failed", async () => {
  let rank: "fast" | null = null
  let failBox: () => void = () => {}
  let answerLocal: () => void = () => {}
  const seen = stubHosts({
    local: {
      ...answers("--on-local", true),
      "/v1/models": () => jsonResponse([aModel({ id: MODEL, rank })]),
      "/v1/acp-agents/refresh": () =>
        new Promise<Response>((resolve) => {
          answerLocal = () => {
            rank = "fast"
            resolve(jsonResponse([]))
          }
        }),
    },
    box: {
      ...answers("--on-box", true),
      "/v1/acp-agents/refresh": () =>
        new Promise<Response>((resolve) => {
          failBox = () => resolve(broken())
        }),
    },
  })
  const failed = vi.spyOn(toast, "error")
  renderScreen(<AgentsPage />)
  expect(await (await modelRow()).findByRole("cell", { name: "Unranked" })).toBeTruthy()
  const refreshes = () =>
    seen.filter((request) => request.url.pathname === "/v1/acp-agents/refresh")

  const button = screen.getByRole("button", { name: "Refresh" })
  await user().click(button)
  // `local` ranks what the hosts list, so it waits for their probes.
  await waitFor(() => expect(refreshes()).toHaveLength(1))
  expect(refreshes()[0]?.origin).not.toBe("http://127.0.0.1:7676")
  failBox()
  await waitFor(() => expect(refreshes()).toHaveLength(2))
  expect(button.getAttribute("aria-busy")).toBe("true")
  answerLocal()

  expect(await (await modelRow()).findByRole("cell", { name: "Fast" })).toBeTruthy()
  expect(failed).toHaveBeenCalled()
})

it("shows how far the ranking is, then how many models it left unranked", async () => {
  // What the daemon answers, and what its event then carries.
  let ranking = { running: true, total: 3, ranked: 1, failed: [] as string[] }
  stubHosts({
    local: {
      ...answers("--on-local", true),
      "/v1/models/ranking": () => jsonResponse(ranking),
    },
    box: answers("--on-box", true),
  })
  const { queryClient } = renderScreen(<AgentsPage />)
  const moveTo = (next: typeof ranking) => {
    ranking = next
    act(() => {
      dispatchDomainEvent(queryClient, "local", { event: "model_ranking_updated", data: next })
    })
  }

  expect((await screen.findByRole("status")).textContent).toBe("Ranking models: 1 of 3")

  moveTo({ running: false, total: 3, ranked: 2, failed: [MODEL] })
  await waitFor(() =>
    expect(screen.getByRole("status").textContent).toBe("1 of 3 models got no rank"),
  )
  await user().hover(screen.getByRole("status"))
  expect(
    await screen.findAllByText(byContent(new RegExp(`took too long for: ${MODEL}\\.`))),
  ).not.toHaveLength(0)

  moveTo({ running: false, total: 1, ranked: 1, failed: [] })
  await waitFor(() => expect(screen.queryByRole("status")).toBeNull())
})
