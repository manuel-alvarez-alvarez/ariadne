// @vitest-environment jsdom

/**
 * The sections of the settings dialog (desktop-app, "One settings section at a time"), and its
 * webhook
 * tunnel against a stubbed daemon (webhooks-and-tunnel).
 *
 * The daemon URL is a local store write with nothing to stub; the tunnel is
 * the daemon's own switch, written the moment it is flipped, and its state is
 * read back off what the daemon answers. The browser test beside this file
 * proves the size of the dialog.
 */

import { act, fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { beforeEach, describe, expect, it, vi } from "vitest"

import { DEFAULT_BASE_URL, type ForgeTunnelDto, type HostDto, qk } from "@/api"
import { ThemeProvider } from "@/components/theme-provider"
import { Toaster } from "@/components/ui/sonner"
import { useSettingsStore } from "@/stores/settings"
import { useStreamStore } from "@/stores/stream"
import { daemonFetch, jsonResponse, renderScreen } from "@/test/harness"
import { BOX, LOCAL } from "@/test/hosts"
import { SettingsDialog } from "./settings-dialog"

function aTunnel(overrides: Partial<ForgeTunnelDto> = {}): ForgeTunnelDto {
  return {
    enabled: true,
    state: "up",
    url: "https://smee.io/Tl13s4JZbHs6Ww60eXq7Ab",
    listen: "127.0.0.1:49152",
    since: "2026-10-08T10:00:00.000Z",
    error: null,
    ...overrides,
  }
}

/** What `GET /v1/forge/tunnel` answers; a `PUT` moves its switch. */
let tunnel: ForgeTunnelDto

/** What `GET /v1/hosts` answers. */
let hosts: HostDto[] = []

/** The bodies of every `PUT /v1/forge/tunnel`. */
let tunnelWrites: unknown[] = []

beforeEach(() => {
  useStreamStore.getState().reset()
  tunnel = aTunnel()
  tunnelWrites = []
  hosts = [LOCAL]
  useSettingsStore.setState({ baseUrl: DEFAULT_BASE_URL, diagnosticsEnabled: true })
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(String(input), init)
    if (request.method === "PUT") {
      const body = (await request.json()) as { enabled: boolean }
      tunnelWrites.push(body)
      tunnel = body.enabled ? aTunnel() : aTunnel({ enabled: false, state: "off", url: null })
    }
    if (new URL(request.url).pathname === "/v1/hosts") return jsonResponse(hosts)
    return jsonResponse(tunnel)
  })
})

/** The packaged app: its native side answers the terminal and release reads. */
function stubDesktop() {
  const invoke = vi.fn(async (command: string) =>
    command === "terminal_settings"
      ? { choice: { kind: "automatic" }, options: [], error: null }
      : {
          target: "local",
          current: "1.2.0",
          available: null,
          repository: null,
          can_install: false,
          relaunch_desktop: false,
          status: "current",
          message: "Ariadne is up to date.",
        },
  )
  vi.stubGlobal("isTauri", true)
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke, transformCallback: () => 1 })
  return invoke
}

const sections = () => screen.getAllByRole("tab").map((tab) => tab.textContent)

/** Shows a section, for a test whose claim is about what the section holds. */
function show(name: string) {
  fireEvent.click(screen.getByRole("tab", { name }))
  return screen.getByRole("tabpanel", { name })
}

describe("SettingsDialog", () => {
  it("lists the six sections in order in the desktop app, and opens on Connection", () => {
    stubDesktop()
    renderScreen(<SettingsDialog open onOpenChange={() => {}} />)

    expect(sections()).toEqual([
      "Connection",
      "Display",
      "Updates",
      "Terminal",
      "Webhook tunnel",
      "Diagnostics",
    ])
    expect(screen.getByRole("tablist", { name: "Settings sections" })).toBeDefined()
    expect(screen.getByRole("tab", { selected: true }).textContent).toBe("Connection")
  })

  it("lists no Updates and no Terminal section in a browser tab", () => {
    renderScreen(<SettingsDialog open onOpenChange={() => {}} />)
    expect(sections()).toEqual(["Connection", "Display", "Webhook tunnel", "Diagnostics"])
  })

  it("shows the settings of one section at a time", async () => {
    stubDesktop()
    renderScreen(<SettingsDialog open onOpenChange={() => {}} />)
    const settings: [string, () => HTMLElement | null][] = [
      ["Connection", () => screen.queryByRole("textbox", { name: "Daemon URL" })],
      ["Display", () => screen.queryByRole("combobox", { name: "Theme" })],
      ["Updates", () => screen.queryByRole("combobox", { name: "Update target" })],
      ["Terminal", () => screen.queryByRole("combobox", { name: "Terminal" })],
      ["Webhook tunnel", () => screen.queryByRole("switch", { name: "Webhook tunnel" })],
      ["Diagnostics", () => screen.queryByRole("switch", { name: /Send app diagnostics/ })],
    ]
    // The tunnel shows its switch once the daemon answers.
    await screen.findByText("Tunnel up")

    for (const [name] of settings) {
      const pane = show(name)
      expect(screen.getAllByRole("tabpanel")).toEqual([pane])
      expect(within(pane).getByRole("heading", { name })).toBeDefined()
      for (const [owner, setting] of settings) {
        expect(setting() !== null, `${owner} while ${name} shows`).toBe(owner === name)
      }
    }
  })

  it("says in each section when its settings apply", () => {
    stubDesktop()
    renderScreen(<SettingsDialog open onOpenChange={() => {}} />)
    const applies = (name: string) =>
      show(name).querySelector('[data-slot="settings-apply"]')?.textContent

    expect(applies("Connection")).toBe("Applies when you save the address.")
    expect(applies("Display")).toBe("Applies immediately.")
    expect(applies("Updates")).toBe(
      "Applies immediately. An install starts only when you click it.",
    )
    expect(applies("Terminal")).toBe(
      "Applies immediately. A custom command applies when you save it.",
    )
    expect(applies("Webhook tunnel")).toBe("Applies immediately.")
    expect(applies("Diagnostics")).toBe("Applies immediately.")
  })

  it("opens on Connection again after another section was shown", () => {
    const { rerender } = renderScreen(<SettingsDialog open onOpenChange={() => {}} />)
    show("Diagnostics")
    rerender(<SettingsDialog open={false} onOpenChange={() => {}} />)
    rerender(<SettingsDialog open onOpenChange={() => {}} />)
    expect(screen.getByRole("tab", { selected: true }).textContent).toBe("Connection")
  })

  it("moves through the sections with the arrow keys and marks the current one", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<SettingsDialog open onOpenChange={() => {}} />)
    const tab = (name: string) => screen.getByRole("tab", { name })
    await waitFor(() => expect(document.activeElement).toBe(tab("Connection")))
    expect(screen.getByRole("tablist").getAttribute("aria-orientation")).toBe("vertical")

    await user.keyboard("{ArrowDown}")
    await waitFor(() => expect(tab("Display").getAttribute("aria-selected")).toBe("true"))
    expect(document.activeElement).toBe(tab("Display"))
    expect(tab("Connection").getAttribute("aria-selected")).toBe("false")
    expect(screen.getByRole("tabpanel", { name: "Display" })).toBeDefined()

    await user.keyboard("{ArrowUp}")
    await waitFor(() => expect(tab("Connection").getAttribute("aria-selected")).toBe("true"))
  })

  it("keeps a typed daemon URL while another section shows", () => {
    renderScreen(<SettingsDialog open onOpenChange={() => {}} />)
    fireEvent.change(screen.getByLabelText("Daemon URL"), {
      target: { value: "http://localhost:9999" },
    })
    show("Diagnostics")
    show("Connection")
    expect((screen.getByLabelText("Daemon URL") as HTMLInputElement).value).toBe(
      "http://localhost:9999",
    )
  })

  it("picks the theme in Display, and keeps it", async () => {
    const user = userEvent.setup({ delay: null })
    localStorage.removeItem("ariadne.theme")
    renderScreen(
      <ThemeProvider>
        <SettingsDialog open onOpenChange={() => {}} />
      </ThemeProvider>,
    )
    const theme = within(show("Display")).getByRole("combobox", { name: "Theme" })
    expect(theme.textContent).toContain("System")

    await user.click(theme)
    expect((await screen.findAllByRole("option")).map((each) => each.textContent)).toEqual([
      "Light",
      "Dark",
      "System",
    ])
    await user.click(screen.getByRole("option", { name: "Dark" }))
    await waitFor(() => expect(document.documentElement.classList.contains("dark")).toBe(true))
    expect(localStorage.getItem("ariadne.theme")).toBe("dark")
    localStorage.removeItem("ariadne.theme")
    document.documentElement.classList.remove("dark")
  })

  it("shows the host picker in Display only with a named host", async () => {
    const { queryClient } = renderScreen(<SettingsDialog open onOpenChange={() => {}} />)
    const display = show("Display")
    await waitFor(() => expect(within(display).queryByText("Host")).toBeNull())
    expect(within(display).queryByRole("button", { name: "Host" })).toBeNull()

    hosts = [LOCAL, BOX]
    await act(() => queryClient.invalidateQueries({ queryKey: qk.hosts.list() }))
    expect(await within(display).findByRole("button", { name: "Host" })).toBeDefined()
  })

  it("has no Hosts section", () => {
    renderScreen(<SettingsDialog open onOpenChange={() => {}} />)
    expect(screen.queryByRole("tab", { name: "Hosts" })).toBeNull()
    expect(screen.queryByRole("table")).toBeNull()
    expect(screen.queryByText("Hosts")).toBeNull()
    expect(screen.queryByLabelText("Worker name")).toBeNull()
  })

  it("sends app diagnostics by default and lets the user disable them", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<SettingsDialog open onOpenChange={() => {}} />)

    show("Diagnostics")
    const toggle = screen.getByRole("switch", { name: "Send app diagnostics to the daemon" })
    expect(toggle.getAttribute("aria-checked")).toBe("true")
    await user.click(toggle)
    expect(useSettingsStore.getState().diagnosticsEnabled).toBe(false)
  })

  it("saves the daemon URL from the button beside the field, and closes", async () => {
    const user = userEvent.setup({ delay: null })
    const onOpenChange = vi.fn()
    renderScreen(
      <>
        <Toaster />
        <SettingsDialog open onOpenChange={onOpenChange} />
      </>,
    )

    await waitFor(() => expect(document.activeElement?.textContent).toBe("Connection"))
    const field = screen.getByLabelText("Daemon URL")
    await user.clear(field)
    await user.type(field, "http://localhost:9999")
    await user.click(screen.getByRole("button", { name: "Save address" }))

    expect(await screen.findByText("Daemon URL updated")).toBeDefined()
    expect(
      within(screen.getByRole("region", { name: "Connection recovery" })).getByText(
        "http://localhost:9999",
      ),
    ).toBeDefined()
    expect(useSettingsStore.getState().baseUrl).toBe("http://localhost:9999")
    expect(onOpenChange).toHaveBeenCalledWith(false)
  })

  it("shows the field error and saves nothing for an invalid URL", async () => {
    const user = userEvent.setup({ delay: null })
    const onOpenChange = vi.fn()
    renderScreen(<SettingsDialog open onOpenChange={onOpenChange} />)

    await waitFor(() => expect(document.activeElement?.textContent).toBe("Connection"))
    const field = screen.getByLabelText("Daemon URL")
    await user.clear(field)
    await user.type(field, "not a url")
    await user.click(screen.getByRole("button", { name: "Save address" }))

    expect(await screen.findByText("Not a valid URL, e.g. http://127.0.0.1:7676")).toBeDefined()
    expect(useSettingsStore.getState().baseUrl).toBe(DEFAULT_BASE_URL)
    expect(onOpenChange).not.toHaveBeenCalled()
  })

  it("keeps the footer to Close alone", () => {
    renderScreen(<SettingsDialog open onOpenChange={() => {}} />)

    const footer = document.querySelector<HTMLElement>('[data-slot="dialog-footer"]')
    expect(footer).not.toBeNull()
    expect(
      footer &&
        within(footer)
          .getAllByRole("button")
          .map((b) => b.textContent),
    ).toEqual(["Close"])
    expect(screen.queryByRole("button", { name: "Cancel" })).toBeNull()
  })

  it("resets only the daemon URL draft from the button beside the field", async () => {
    useSettingsStore.setState({ baseUrl: "http://localhost:9999", diagnosticsEnabled: false })
    renderScreen(<SettingsDialog open onOpenChange={() => {}} />)

    const field = screen.getByLabelText("Daemon URL") as HTMLInputElement
    const reset = screen.getByRole("button", { name: "Reset to default" })
    expect(field.nextElementSibling).toBe(reset)
    await userEvent.setup({ delay: null }).click(reset)

    expect(field.value).toBe(DEFAULT_BASE_URL)
    expect(useSettingsStore.getState().baseUrl).toBe("http://localhost:9999")
    expect(useSettingsStore.getState().diagnosticsEnabled).toBe(false)
    expect(tunnelWrites).toEqual([])
  })

  it("says what the tunnel is for, shows its state, and its switch turns it off and on", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<SettingsDialog open onOpenChange={() => {}} />)

    show("Webhook tunnel")
    expect(screen.getByText(/forwards to the daemon/)).toBeDefined()
    expect(await screen.findByText("Tunnel up")).toBeDefined()
    expect(screen.getByText("https://smee.io/Tl13s4JZbHs6Ww60eXq7Ab")).toBeDefined()
    const toggle = screen.getByRole("switch", { name: "Webhook tunnel" })
    expect(toggle.getAttribute("aria-checked")).toBe("true")

    await user.click(toggle)
    expect(await screen.findByText("Tunnel off")).toBeDefined()
    expect(
      screen.getByRole("switch", { name: "Webhook tunnel" }).getAttribute("aria-checked"),
    ).toBe("false")

    await user.click(screen.getByRole("switch", { name: "Webhook tunnel" }))
    expect(await screen.findByText("Tunnel up")).toBeDefined()
    expect(tunnelWrites).toEqual([{ enabled: false }, { enabled: true }])
  })

  it("says why a tunnel that is on is down", async () => {
    tunnel = aTunnel({ state: "down", url: null, error: "connection refused" })
    renderScreen(<SettingsDialog open onOpenChange={() => {}} />)

    expect(await screen.findByText("Tunnel down")).toBeDefined()
    expect(screen.getByText("connection refused")).toBeDefined()
  })

  it("shows the saved address and live connection state with recovery guidance", () => {
    renderScreen(<SettingsDialog open onOpenChange={() => {}} />)
    expect(screen.getByText(/Configured address:/)).toBeDefined()
    expect(screen.getByText(/Connection: Connecting/)).toBeDefined()
    expect(screen.getByRole("button", { name: "Retry connection" }).textContent).toBe("")
    expect(screen.getByText(/Start the daemon/)).toBeDefined()
  })

  it("announces stream changes without moving focus and gives neutral failure guidance", async () => {
    const user = userEvent.setup({ delay: null })
    renderScreen(<SettingsDialog open onOpenChange={() => {}} />)
    await waitFor(() => expect(document.activeElement?.textContent).toBe("Connection"))
    const field = screen.getByLabelText("Daemon URL")
    await user.click(field)
    act(() => useStreamStore.getState().setStatus("reconnecting"))
    expect(screen.getByRole("status").textContent).toContain("Disconnected")
    expect(screen.getByText(/The connection failed/)).toBeDefined()
    expect(document.activeElement).toBe(field)
    act(() => useStreamStore.getState().markOpen())
    expect(screen.getByRole("status").textContent).toContain("Connected")
    expect(screen.queryByText(/The connection failed/)).toBeNull()
    expect(document.activeElement).toBe(field)
  })
})
