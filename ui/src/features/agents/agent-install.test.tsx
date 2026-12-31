// @vitest-environment jsdom

/**
 * The install, upgrade and uninstall of a registry agent on the agents screen
 * (agent-install,
 * "Tabs of the Agents page", "Add agent dialog", "Running operation on the page"), against a
 * stubbed daemon.
 */

import { act, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, expect, it } from "vitest"

import type { AcpAgentDto } from "@/api"
import { dispatchDomainEvent } from "@/events/dispatch"
import { useSettingsStore } from "@/stores/settings"
import { anAcpAgent, anAgentConfig } from "@/test/fixtures"
import { errorResponse, jsonResponse, renderScreen } from "@/test/harness"
import { headerMenuItem } from "@/test/header-menu"
import { forgetHosts, LOCAL, stubHosts } from "@/test/hosts"
import { AgentsPage } from "./agents-page"

afterEach(() => {
  forgetHosts()
  useSettingsStore.setState({ hostFilter: "" })
})

const user = () => userEvent.setup({ delay: null })

const install = (version: string) => ({
  version,
  kind: "npx" as const,
  installed_at: "2026-12-28T10:00:00Z",
})

const installed = (overrides: Partial<AcpAgentDto> = {}) =>
  anAcpAgent({
    id: "claude-acp",
    name: "Claude Agent",
    kind: "npx",
    index_version: "1.0.0",
    install: install("1.0.0"),
    ...overrides,
  })

const available = (id: string, overrides: Partial<AcpAgentDto> = {}) =>
  anAcpAgent({
    id,
    name: id,
    status: "not_installed",
    command: [],
    kind: "binary",
    index_version: "2.0.0",
    ...overrides,
  })

const running = (overrides: Partial<NonNullable<AcpAgentDto["operation"]>> = {}) => ({
  action: "install" as const,
  version: "2.0.0",
  state: "running" as const,
  phase: "downloading" as const,
  received_bytes: 1024 * 1024,
  total_bytes: 4 * 1024 * 1024,
  started_at: "2026-12-28T10:00:00Z",
  ...overrides,
})

function answers(agents: AcpAgentDto[]) {
  return {
    "/v1/agents": agents
      .filter((agent) => agent.status !== "not_installed")
      .map((agent) => anAgentConfig({ agent_id: agent.id })),
    "/v1/models": [],
    "/v1/acp-agents": agents,
  }
}

const writes = (seen: ReturnType<typeof stubHosts>) =>
  seen
    .filter((request) => request.method !== "GET")
    .map(({ origin, method, url }) => `${method} ${origin}${url.pathname}`)

const LOCAL_URL = "http://127.0.0.1:7676"

it("gives no tab to an available agent and names a pinned one", async () => {
  stubHosts(
    {
      local: answers([
        installed(),
        anAcpAgent({ id: "mine", source: "config" }),
        available("codex-acp", { pinned: true }),
        available("gemini"),
      ]),
    },
    [LOCAL],
  )
  renderScreen(<AgentsPage />)

  expect(await screen.findByRole("tab", { name: "claude-acp" })).toBeDefined()
  expect(screen.getByRole("tab", { name: "mine" })).toBeDefined()
  expect(screen.queryByRole("tab", { name: "codex-acp" })).toBeNull()
  expect(screen.queryByRole("tab", { name: "gemini" })).toBeNull()

  const missing = screen.getByRole("list", { name: "Agents to install" })
  expect(within(missing).getByText("codex-acp")).toBeDefined()
  expect(within(missing).getByRole("button", { name: "Install codex-acp" })).toBeDefined()
  expect(within(missing).queryByText("gemini")).toBeNull()
})

it("installs from the add agent dialog on local", async () => {
  const listed = [
    available("codex-acp", { name: "Codex", description: "OpenAI coding agent" }),
    available("gemini", { name: "Gemini CLI" }),
    available("nobuild", { kind: null }),
  ]
  const seen = stubHosts({
    local: {
      ...answers(listed),
      "/v1/acp-agents": () => jsonResponse(listed),
      "/v1/acp-agents/codex-acp/install": () => {
        listed[0] = { ...(listed[0] as AcpAgentDto), operation: running() }
        return jsonResponse(listed[0], 202)
      },
    },
    box: answers([available("codex-acp")]),
  })
  renderScreen(<AgentsPage />)

  await user().click(await screen.findByRole("button", { name: "Add agent" }))
  const dialog = await screen.findByRole("dialog")
  expect(
    within(dialog).getByText("Ariadne installs the agent on the settings daemon."),
  ).toBeTruthy()
  const nobuild = await within(dialog).findByRole("button", { name: "Install nobuild" })
  expect((nobuild as HTMLButtonElement).disabled).toBe(true)
  expect(within(dialog).getByText("No build for this machine")).toBeDefined()

  await user().type(within(dialog).getByRole("searchbox", { name: "Search agents" }), "openai")
  expect(within(dialog).queryByText("Gemini CLI")).toBeNull()
  await user().click(within(dialog).getByRole("button", { name: "Install codex-acp" }))

  expect(await within(dialog).findByText("Downloading 1 MB of 4 MB")).toBeDefined()
  expect(
    (within(dialog).getByRole("button", { name: "Install codex-acp" }) as HTMLButtonElement)
      .disabled,
  ).toBe(true)
  expect(writes(seen)).toEqual([`POST ${LOCAL_URL}/v1/acp-agents/codex-acp/install`])
})

it("upgrades to the version of the index", async () => {
  const old = installed({ index_version: "1.2.0", upgrade_version: "1.2.0" })
  let listed = old
  const seen = stubHosts({
    local: {
      ...answers([old]),
      "/v1/acp-agents": () => jsonResponse([listed]),
      "/v1/acp-agents/claude-acp/upgrade": () => {
        listed = { ...old, operation: running({ action: "upgrade", phase: "installing" }) }
        return jsonResponse(listed, 202)
      },
    },
    box: answers([old]),
  })
  renderScreen(<AgentsPage />)

  const panel = await screen.findByRole("tabpanel")
  expect(await within(panel).findByText("1.0.0 · npx")).toBeDefined()
  await user().click(within(panel).getByRole("button", { name: "Upgrade to 1.2.0" }))

  await waitFor(() =>
    expect(
      (within(panel).getByRole("button", { name: "Upgrade to 1.2.0" }) as HTMLButtonElement)
        .disabled,
    ).toBe(true),
  )
  const uninstall = await headerMenuItem("Actions for claude-acp", "Uninstall")
  expect(uninstall.getAttribute("aria-disabled")).toBe("true")
  expect(writes(seen)).toEqual([`POST ${LOCAL_URL}/v1/acp-agents/claude-acp/upgrade`])
})

it("shows no upgrade where the index has no newer version", async () => {
  stubHosts({ local: answers([installed()]) }, [LOCAL])
  renderScreen(<AgentsPage />)

  const panel = await screen.findByRole("tabpanel")
  expect(await headerMenuItem("Actions for claude-acp", "Uninstall")).toBeDefined()
  expect(within(panel).queryByRole("button", { name: /^Upgrade/ })).toBeNull()
})

it("shows the newer version of an agent after a refresh", async () => {
  let listed = installed()
  stubHosts(
    {
      local: {
        ...answers([listed]),
        "/v1/acp-agents": () => jsonResponse([listed]),
        "/v1/acp-agents/refresh": () => {
          listed = installed({ index_version: "1.2.0", upgrade_version: "1.2.0" })
          return jsonResponse([listed])
        },
      },
    },
    [LOCAL],
  )
  renderScreen(<AgentsPage />)
  await screen.findByRole("button", { name: "Actions for claude-acp" })

  await user().click(screen.getByRole("button", { name: "Refresh" }))

  expect(await screen.findByRole("button", { name: "Upgrade to 1.2.0" })).toBeDefined()
  expect(screen.getByRole("tab", { name: "claude-acp" }).textContent).toContain("update")
})

it("refreshes local too where only a named host is selected", async () => {
  useSettingsStore.setState({ hostFilter: "box" })
  const refreshed = () => jsonResponse([installed()])
  const seen = stubHosts({
    local: { ...answers([installed()]), "/v1/acp-agents/refresh": refreshed },
    box: { ...answers([installed()]), "/v1/acp-agents/refresh": refreshed },
  })
  renderScreen(<AgentsPage />)
  await screen.findByRole("button", { name: "Actions for claude-acp" })

  await user().click(screen.getByRole("button", { name: "Refresh" }))

  await waitFor(() =>
    expect(writes(seen).sort()).toEqual([
      `POST ${LOCAL_URL}/v1/acp-agents/refresh`,
      "POST http://box.test:7676/v1/acp-agents/refresh",
    ]),
  )
})

it("asks before an uninstall", async () => {
  let refused = true
  const seen = stubHosts(
    {
      local: {
        ...answers([installed()]),
        "/v1/acp-agents/claude-acp/install": () =>
          refused
            ? errorResponse(409, "agent_in_use", "claude-acp runs in session s1")
            : jsonResponse(available("claude-acp")),
      },
    },
    [LOCAL],
  )
  renderScreen(<AgentsPage />)

  await user().click(await headerMenuItem("Actions for claude-acp", "Uninstall"))
  const dialog = await screen.findByRole("dialog")
  expect(writes(seen)).toEqual([])

  await user().click(within(dialog).getByRole("button", { name: "Uninstall" }))
  expect(await within(dialog).findByText(/claude-acp runs in session s1/)).toBeDefined()

  refused = false
  await user().click(within(dialog).getByRole("button", { name: "Uninstall" }))
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
  expect(writes(seen)).toEqual([
    `DELETE ${LOCAL_URL}/v1/acp-agents/claude-acp/install`,
    `DELETE ${LOCAL_URL}/v1/acp-agents/claude-acp/install`,
  ])
})

it("gives a custom agent no install, upgrade or uninstall control", async () => {
  stubHosts({ local: answers([anAcpAgent({ id: "mine", source: "config" })]) }, [LOCAL])
  renderScreen(<AgentsPage />)

  const panel = await screen.findByRole("tabpanel")
  await within(panel).findByText("ready")
  expect(within(panel).queryByRole("button", { name: /install|upgrade/i })).toBeNull()
  expect(within(panel).getByRole("button", { name: "Edit mine flags" })).toBeDefined()
  expect(within(panel).queryByRole("button", { name: "Actions for mine" })).toBeNull()
})

it("shows the progress and the error of an operation", async () => {
  stubHosts(
    {
      local: answers([
        installed({
          upgrade_version: "1.2.0",
          operation: running({
            action: "upgrade",
            state: "failed",
            received_bytes: null,
            total_bytes: null,
            error: "Checksum mismatch for claude-acp",
          }),
        }),
        available("codex-acp", { operation: running({ total_bytes: null }) }),
        available("gemini", {
          operation: running({ state: "failed", error: "npm ran out of time" }),
        }),
      ]),
    },
    [LOCAL],
  )
  renderScreen(<AgentsPage />)

  const panel = await screen.findByRole("tabpanel")
  expect(
    await within(panel).findByText("Upgrade failed: Checksum mismatch for claude-acp"),
  ).toBeDefined()
  // A failed operation leaves the controls, to try again.
  expect(
    (within(panel).getByRole("button", { name: "Upgrade to 1.2.0" }) as HTMLButtonElement).disabled,
  ).toBe(false)

  const missing = screen.getByRole("list", { name: "Agents to install" })
  expect(within(missing).getByText("Downloading 1 MB")).toBeDefined()
  expect(within(missing).getByText("Install failed: npm ran out of time")).toBeDefined()
  expect(
    (within(missing).getByRole("button", { name: "Install gemini" }) as HTMLButtonElement).disabled,
  ).toBe(false)
})

it("shows the version on each host", async () => {
  stubHosts({
    local: answers([installed()]),
    box: answers([installed({ install: install("0.9.0") })]),
  })
  renderScreen(<AgentsPage />)

  expect(await within(await screen.findByTestId("acp-local")).findByText("1.0.0")).toBeDefined()
  expect(within(await screen.findByTestId("acp-box")).getByText("0.9.0")).toBeDefined()
})

it("patches the agent of the host from the event", async () => {
  const seen = stubHosts({
    local: answers([installed()]),
    box: answers([installed({ install: install("0.9.0") })]),
  })
  const { queryClient } = renderScreen(<AgentsPage />)
  const box = await screen.findByTestId("acp-box")
  await within(box).findByText("0.9.0")
  const reads = (path: string) =>
    seen.filter((r) => r.origin === "http://box.test:7676" && r.url.pathname === path).length
  const before = { agents: reads("/v1/agents"), models: reads("/v1/models") }

  act(() =>
    dispatchDomainEvent(queryClient, "box", {
      event: "acp_agent_updated",
      data: installed({
        install: install("0.9.0"),
        operation: running({ action: "upgrade", phase: "probing", received_bytes: null }),
      }),
    }),
  )
  expect(await within(box).findByText("Probing")).toBeDefined()
  expect(within(screen.getByTestId("acp-local")).queryByText("Probing")).toBeNull()
  expect(reads("/v1/models")).toBe(before.models)

  act(() =>
    dispatchDomainEvent(queryClient, "box", {
      event: "acp_agent_updated",
      data: installed({ install: install("1.0.0") }),
    }),
  )
  expect(await within(box).findByText("1.0.0")).toBeDefined()
  await waitFor(() => {
    expect(reads("/v1/agents")).toBeGreaterThan(before.agents)
    expect(reads("/v1/models")).toBeGreaterThan(before.models)
  })
  expect(reads("/v1/acp-agents")).toBe(1)
})

it("keeps the add agent dialog open when the first agent appears", async () => {
  stubHosts({ local: answers([available("codex-acp"), available("gemini")]) }, [LOCAL])
  const { queryClient } = renderScreen(<AgentsPage />)
  await screen.findByText("No agents")

  await user().click(screen.getByRole("button", { name: "Add agent" }))
  const search = await screen.findByRole("searchbox", { name: "Search agents" })
  await user().type(search, "gem")
  act(() =>
    dispatchDomainEvent(queryClient, "local", {
      event: "acp_agent_updated",
      data: installed({ id: "codex-acp", operation: running({ phase: "probing" }) }),
    }),
  )

  expect(await screen.findByRole("tab", { name: "codex-acp", hidden: true })).toBeDefined()
  const dialog = screen.getByRole("dialog")
  expect(
    (within(dialog).getByRole("searchbox", { name: "Search agents" }) as HTMLInputElement).value,
  ).toBe("gem")
})

it("names both hosts where local's operation joins a selected host", async () => {
  useSettingsStore.setState({ hostFilter: "box" })
  stubHosts({
    local: answers([installed({ operation: running({ action: "upgrade" }) })]),
    box: answers([installed({ install: install("0.9.0") })]),
  })
  renderScreen(<AgentsPage />)

  expect(
    await within(await screen.findByTestId("acp-local")).findByRole("img", { name: "local" }),
  ).toBeDefined()
  expect(within(screen.getByTestId("acp-box")).getByRole("img", { name: "box" })).toBeDefined()
})

it("drops an uninstalled agent that left the index", async () => {
  stubHosts({ local: answers([installed({ index_version: null })]) }, [LOCAL])
  const { queryClient } = renderScreen(<AgentsPage />)
  await screen.findByRole("button", { name: "Actions for claude-acp" })

  act(() =>
    dispatchDomainEvent(queryClient, "local", {
      event: "acp_agent_updated",
      data: available("claude-acp", { index_version: null }),
    }),
  )
  await user().click(screen.getByRole("button", { name: "Add agent" }))

  const dialog = await screen.findByRole("dialog")
  expect(await within(dialog).findByText("No agent to add.")).toBeDefined()
})
