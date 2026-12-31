/** The size of the settings dialog in real layout (desktop-app, "Size of the settings dialog"). */

import { QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, render, screen, within } from "@testing-library/react"
import { MemoryRouter } from "react-router-dom"
import { beforeEach, expect, it, vi } from "vitest"
import { page, userEvent } from "vitest/browser"

import { createQueryClient, qk } from "@/api"
import { ReleaseUpdates } from "@/components/release-updates"
import { SettingsDialog } from "@/components/settings-dialog"
import { TooltipProvider } from "@/components/ui/tooltip"
import { useSettingsStore } from "@/stores/settings"
import { daemonFetch } from "@/test/browser-setup"
import { stubEventSource } from "@/test/event-source"

const LONG = "a-daemon-with-a-long-name-that-has-no-space-to-break-at.internal.example.com"

beforeEach(() => {
  stubEventSource()
  // A path keeps the address one that the stub of the daemon answers.
  useSettingsStore.setState({ baseUrl: `http://127.0.0.1:7676/${LONG}` })
  daemonFetch.mockImplementation(async (input) => {
    const url = input instanceof Request ? input.url : String(input)
    if (!url.endsWith("/v1/forge/tunnel")) return Response.json([])
    return Response.json({
      enabled: true,
      state: "down",
      error: `${LONG} refused the connection`,
      since: "2026-12-30T10:00:00Z",
    })
  })
  // The packaged app, so that every section is in the list.
  vi.stubGlobal("isTauri", true)
  vi.stubGlobal("__TAURI_INTERNALS__", {
    transformCallback: () => 1,
    invoke: async (command: string) =>
      command === "terminal_settings"
        ? { choice: { kind: "custom", command: `${LONG} {command}` }, options: [], error: LONG }
        : {
            target: LONG,
            current: "1.2.0",
            available: "v1.3.0",
            repository: `owner/${LONG}`,
            can_install: true,
            relaunch_desktop: false,
            status: "available",
            message: "An update is available.",
          },
  })
})

// 900 by 600 is the narrowest desktop window. A browser tab can be narrower.
it.each([
  { width: 400, height: 700 },
  { width: 900, height: 600 },
  { width: 1280, height: 800 },
])("keeps one size and overflows in no section at $width px", async ({ width, height }) => {
  await page.viewport(width, height)
  render(
    <QueryClientProvider client={createQueryClient()}>
      <TooltipProvider>
        <MemoryRouter>
          <SettingsDialog open onOpenChange={() => {}} />
        </MemoryRouter>
      </TooltipProvider>
    </QueryClientProvider>,
  )
  const popup = await screen.findByRole("dialog")
  await expect.poll(() => popup.getAnimations().length).toBe(0)
  await screen.findByText("Tunnel down")
  // The install button of another machine names it, so it is the longest one.
  fireEvent.click(screen.getByRole("tab", { name: "Updates" }))
  await userEvent.click(await screen.findByRole("combobox", { name: "Update target" }))
  const connected = await screen.findByRole("option", { name: /^Connected daemon/ })
  const label = within(connected).getByText(/^Connected daemon/)
  expect(label.getBoundingClientRect().right).toBeLessThanOrEqual(
    connected.getBoundingClientRect().right,
  )
  expect(connected.getBoundingClientRect().right).toBeLessThanOrEqual(width)
  await userEvent.click(connected)
  fireEvent.click(screen.getByText("Check for updates"))
  await screen.findByText(`Install v1.3.0 on ${LONG}`)
  fireEvent.click(screen.getByRole("tab", { name: "Connection" }))
  fireEvent.click(screen.getByText("Daemon setup help"))
  const size = popup.getBoundingClientRect()
  expect(size.left).toBeGreaterThanOrEqual(0)
  expect(size.right).toBeLessThanOrEqual(width)
  expect(size.bottom).toBeLessThanOrEqual(height)

  const tabs = screen.getAllByRole("tab")
  expect(tabs).toHaveLength(6)
  for (const tab of tabs) {
    fireEvent.click(tab)
    const name = tab.getAttribute("aria-label") as string
    // At once, not a frame later: two panes would share the width between them.
    const shown = [...popup.querySelectorAll('[role="tabpanel"]')].filter((each) =>
      each.checkVisibility(),
    )
    expect(shown, name).toHaveLength(1)
    const pane = await screen.findByRole("tabpanel", { name })
    expect(popup.getBoundingClientRect(), name).toEqual(size)
    expect(popup.scrollWidth, name).toBeLessThanOrEqual(popup.clientWidth)
    expect(popup.scrollHeight, name).toBeLessThanOrEqual(popup.clientHeight)
    expect(pane.scrollWidth, name).toBeLessThanOrEqual(pane.clientWidth)
    expect(tab.getBoundingClientRect().right, name).toBeLessThanOrEqual(
      pane.getBoundingClientRect().left,
    )
    // Each control stands whole between the edges of its pane.
    const box = pane.getBoundingClientRect()
    // A switch keeps a hidden checkbox of its own at the corner of the window.
    for (const control of pane.querySelectorAll(
      "button, input:not([aria-hidden]), select, summary, p",
    )) {
      const place = control.getBoundingClientRect()
      expect(place.left, `${name}: ${control.outerHTML}`).toBeGreaterThanOrEqual(box.left)
      expect(place.right, `${name}: ${control.outerHTML}`).toBeLessThanOrEqual(box.right)
    }
  }
})

it("uses the install button foreground for the target icon on its dark primary background", async () => {
  const client = createQueryClient()
  client.setQueryData(qk.hosts.list(), [
    { name: "lab", kind: "ssh", status: "ready", endpoint: "http://lab.test:7676", color: "teal" },
  ])
  render(
    <div className="dark">
      <QueryClientProvider client={client}>
        <ReleaseUpdates />
      </QueryClientProvider>
    </div>,
  )

  await userEvent.click(screen.getByRole("combobox", { name: "Update target" }))
  await userEvent.click(await screen.findByRole("option", { name: "lab" }))
  await userEvent.click(screen.getByRole("button", { name: "Check for updates" }))

  const install = await screen.findByRole("button", { name: "Install v1.3.0 on lab" })
  const icon = within(install).getByRole("img", { name: "lab" })
  expect(getComputedStyle(icon).color).toBe(getComputedStyle(install).color)
})
