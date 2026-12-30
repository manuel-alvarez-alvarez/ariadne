/** The place of Close in real layout: the top right corner, with nothing under it. */

import { QueryClientProvider } from "@tanstack/react-query"
import { render, screen } from "@testing-library/react"
import type { ReactNode } from "react"
import { MemoryRouter } from "react-router-dom"
import { beforeEach, expect, it } from "vitest"
import { page } from "vitest/browser"

import { createQueryClient } from "@/api"
import { ConfirmDialog } from "@/components/confirm-dialog"
import { SettingsDialog } from "@/components/settings-dialog"
import { TooltipProvider } from "@/components/ui/tooltip"
import { DaemonLogsDrawer } from "@/features/system/daemon-logs-drawer"
import { daemonFetch } from "@/test/browser-setup"
import { stubEventSource } from "@/test/event-source"

const noop = () => {}

beforeEach(() => {
  stubEventSource()
  daemonFetch.mockImplementation(async (input) => {
    const url = input instanceof Request ? input.url : String(input)
    if (!url.endsWith("/v1/forge/tunnel")) return Response.json([])
    return Response.json({ enabled: false, state: "off", since: "2026-12-30T10:00:00Z" })
  })
})

const OVERLAYS: { name: string; overlay: ReactNode }[] = [
  {
    name: "a dialog with a long title",
    overlay: (
      <ConfirmDialog
        open
        onClose={noop}
        onConfirm={noop}
        title="Delete the goal with a title that is too long for one row of a dialog?"
        description="There is no undo."
        confirmLabel="Delete"
      />
    ),
  },
  { name: "the settings dialog", overlay: <SettingsDialog open onOpenChange={noop} /> },
  { name: "the daemon logs drawer", overlay: <DaemonLogsDrawer open onOpenChange={noop} /> },
]

it.each(OVERLAYS.flatMap((each) => [400, 1280].map((width) => ({ ...each, width }))))(
  "puts Close at the top right of $name, over no other control, at $width px",
  async ({ overlay, width }) => {
    await page.viewport(width, 800)
    render(
      <QueryClientProvider client={createQueryClient()}>
        <TooltipProvider>
          <MemoryRouter>{overlay}</MemoryRouter>
        </TooltipProvider>
      </QueryClientProvider>,
    )
    const popup = await screen.findByRole("dialog")
    // The popup slides in: its place counts only once it stands. A pseudo-element
    // that goes away cancels its animation, so a cancelled one is over too.
    await expect.poll(() => popup.getAnimations().length).toBe(0)
    const frame = popup.getBoundingClientRect()
    // The settings dialog has a second Close, in its footer.
    const close = popup.querySelector<HTMLElement>('[data-slot="overlay-close"]') as HTMLElement
    const place = close.getBoundingClientRect()
    expect(frame.right - place.right).toBeLessThanOrEqual(16)
    expect(place.top - frame.top).toBeLessThanOrEqual(16)

    const others = [
      ...popup.querySelectorAll<HTMLElement>("button, a[href], input, select, summary"),
    ]
      .filter((control) => control !== close && control.checkVisibility())
      .map((control) => control.getBoundingClientRect())
    expect(others.length).toBeGreaterThan(0)
    for (const box of others) {
      const apart =
        box.right <= place.left ||
        box.left >= place.right ||
        box.bottom <= place.top ||
        box.top >= place.bottom
      expect(apart).toBe(true)
      // No control of the header row is to the right of Close.
      if (box.top < place.bottom) expect(box.right).toBeLessThanOrEqual(place.left)
    }
  },
)
