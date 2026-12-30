// @vitest-environment jsdom
import { fireEvent, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { PinIcon, PinOffIcon } from "lucide-react"
import { type ReactElement, type ReactNode, useState } from "react"
import { renderToStaticMarkup } from "react-dom/server"
import { expect, it, vi } from "vitest"
import { renderScreen } from "@/test/harness"
import { InspectorLayoutContext } from "./inspector-layout-context"
import { PanelHeader } from "./panel-header"
import { PanelSheet } from "./panel-sheet"
import { Dialog, DialogContent } from "./ui/dialog"
import { OverlayHeader } from "./ui/overlay-header"

/** The shell's half of the pane: it holds the pin and takes the width. */
function Shell({ reserve, children }: { reserve: (width: number) => void; children: ReactNode }) {
  const [pinned, setPinned] = useState(false)
  return (
    <InspectorLayoutContext.Provider value={{ reserve, pinned, setPinned }}>
      {children}
    </InspectorLayoutContext.Provider>
  )
}

it("reserves overview space only when pinned and preserves content through fallback and expansion", () => {
  Object.defineProperty(window, "innerWidth", { configurable: true, value: 1440 })
  const reserve = vi.fn()
  renderScreen(
    <Shell reserve={reserve}>
      <PanelSheet onClose={() => {}}>
        <PanelHeader title="Thing" />
        <textarea aria-label="Draft" defaultValue="Keep this" />
      </PanelSheet>
    </Shell>,
  )
  const draft = screen.getByRole("textbox")
  const pane = screen.getByRole("region")
  expect(document.querySelector('[data-slot="docked-pane-scrim"]')).toBeTruthy()
  fireEvent.click(screen.getByRole("button", { name: "Pin inspector" }))
  expect(reserve).toHaveBeenLastCalledWith(576)
  expect(pane.getAttribute("data-pinned")).toBe("true")
  expect(document.querySelector('[data-slot="docked-pane-scrim"]')).toBeNull()
  fireEvent.click(screen.getByRole("button", { name: "Expand the panel" }))
  expect(reserve).toHaveBeenLastCalledWith(0)
  fireEvent.click(screen.getByRole("button", { name: "Collapse the panel" }))
  expect(reserve).toHaveBeenLastCalledWith(576)
  Object.defineProperty(window, "innerWidth", { configurable: true, value: 1000 })
  fireEvent(window, new Event("resize"))
  expect(reserve).toHaveBeenLastCalledWith(0)
  expect(screen.queryByRole("button", { name: "Unpin inspector" })).toBeNull()
  expect(document.querySelector('[data-slot="docked-pane-scrim"]')).toBeTruthy()
  Object.defineProperty(window, "innerWidth", { configurable: true, value: 1440 })
  fireEvent(window, new Event("resize"))
  expect(reserve).toHaveBeenLastCalledWith(576)
  expect(screen.getByRole("textbox")).toBe(draft)
  expect((draft as HTMLTextAreaElement).value).toBe("Keep this")
  fireEvent.click(screen.getByRole("button", { name: "Unpin inspector" }))
  expect(reserve).toHaveBeenLastCalledWith(0)
})

it("shows an icon-only pin control with a tooltip, without focus buttons", async () => {
  Object.defineProperty(window, "innerWidth", { configurable: true, value: 1440 })
  renderScreen(
    <Shell reserve={() => {}}>
      <PanelSheet onClose={() => {}}>
        <PanelHeader title="Thing" />
        Details
      </PanelSheet>
    </Shell>,
  )
  const pin = screen.getByRole("button", { name: "Pin inspector" })
  expect(pin.textContent).toBe("")
  fireEvent.focus(pin)
  await screen.findByText("Pin inspector", { selector: "[data-slot=tooltip-content]" })
  expect(pin.getAttribute("aria-pressed")).toBe("false")
  fireEvent.click(pin)
  expect(pin.getAttribute("aria-label")).toBe("Unpin inspector")
  expect(pin.getAttribute("aria-pressed")).toBe("true")
  expect(screen.queryByRole("button", { name: "Focus overview" })).toBeNull()
  expect(screen.queryByRole("button", { name: "Focus inspector" })).toBeNull()
})

/** The body of lucide's own SVG for an icon, to compare with what the button draws. */
function iconBody(icon: ReactElement) {
  const host = document.createElement("div")
  host.innerHTML = renderToStaticMarkup(icon)
  return host.querySelector("svg")?.innerHTML
}

it("shows a pin icon while unpinned and an unpin icon while pinned", () => {
  vi.stubGlobal("innerWidth", 1440)
  renderScreen(
    <Shell reserve={() => {}}>
      <PanelSheet onClose={() => {}}>
        <PanelHeader title="Thing" />
        Details
      </PanelSheet>
    </Shell>,
  )
  const pin = screen.getByRole("button", { name: "Pin inspector" })
  const body = () => pin.querySelector("svg")?.innerHTML
  expect(body()).toBe(iconBody(<PinIcon />))
  fireEvent.click(pin)
  expect(
    screen.getByRole("button", { name: "Unpin inspector" }).querySelector("svg")?.innerHTML,
  ).toBe(iconBody(<PinOffIcon />))
})

it("keeps nested confirmations modal and gives Escape to the dialog first", async () => {
  Object.defineProperty(window, "innerWidth", { configurable: true, value: 1440 })
  const close = vi.fn()
  function Content() {
    const [open, setOpen] = useState(false)
    return (
      <>
        <button type="button" onClick={() => setOpen(true)}>
          Confirm action
        </button>
        <Dialog open={open} onOpenChange={setOpen}>
          <DialogContent>
            <OverlayHeader title="Confirmation" description="Check the action." />
          </DialogContent>
        </Dialog>
      </>
    )
  }
  renderScreen(
    <Shell reserve={() => {}}>
      <PanelSheet onClose={close}>
        <PanelHeader title="Thing" />
        <Content />
      </PanelSheet>
    </Shell>,
  )
  const user = userEvent.setup({ delay: null })
  fireEvent.click(screen.getByRole("button", { name: "Pin inspector" }))
  await user.click(screen.getByRole("button", { name: "Confirm action" }))
  await waitFor(() =>
    expect(screen.getByRole("dialog").contains(document.activeElement)).toBe(true),
  )
  await user.tab()
  await waitFor(() =>
    expect(screen.getByRole("dialog").contains(document.activeElement)).toBe(true),
  )
  await user.keyboard("{Escape}")
  expect(screen.queryByRole("dialog")).toBeNull()
  expect(close).not.toHaveBeenCalled()
  expect(screen.getByRole("region")).toBeTruthy()
})
