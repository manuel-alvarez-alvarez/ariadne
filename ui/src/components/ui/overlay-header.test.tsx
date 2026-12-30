// @vitest-environment jsdom

import { screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { type ReactNode, useState } from "react"
import { expect, it } from "vitest"

import { Dialog, DialogContent } from "@/components/ui/dialog"
import { OverlayHeader } from "@/components/ui/overlay-header"
import { Sheet, SheetContent } from "@/components/ui/sheet"
import { renderScreen } from "@/test/harness"

const sources = import.meta.glob<string>("/src/**/*.tsx", {
  eager: true,
  query: "?raw",
  import: "default",
})

it("is the one header of each sheet and each dialog", () => {
  const overlays = Object.entries(sources).filter(
    ([path, source]) =>
      !path.includes(".test.") &&
      !/components\/ui\/(dialog|sheet|overlay-header)\.tsx$/.test(path) &&
      /<(Dialog|Sheet)Content\b/.test(source),
  )

  // A glob that finds nothing proves nothing.
  expect(overlays.length).toBeGreaterThan(10)
  const contents = (source: string) => source.match(/<(Dialog|Sheet)Content\b/g)?.length
  const headers = (source: string) => source.match(/<OverlayHeader\b/g)?.length
  expect(
    overlays.filter(([, source]) => headers(source) !== contents(source)).map(([path]) => path),
  ).toEqual([])
})

it("is the only place that draws the title of an overlay", () => {
  const writers = Object.entries(sources)
    .filter(([path]) => !path.includes(".test."))
    .filter(([, source]) => /Primitive\.(Title|Description)\b|<(Dialog|Sheet)Title\b/.test(source))
    .map(([path]) => path)

  expect(writers).toEqual(["/src/components/ui/overlay-header.tsx"])
})

function Opened({ kind, children }: { kind: "dialog" | "sheet"; children?: ReactNode }) {
  const [open, setOpen] = useState(true)
  const header = <OverlayHeader title="Thing" description="What it is" />
  return kind === "dialog" ? (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogContent>
        {header}
        {children}
      </DialogContent>
    </Dialog>
  ) : (
    <Sheet open={open} onOpenChange={setOpen}>
      <SheetContent>
        {header}
        {children}
      </SheetContent>
    </Sheet>
  )
}

it.each(["dialog", "sheet"] as const)(
  "opens a %s on its first control after Close",
  async (kind) => {
    renderScreen(
      <Opened kind={kind}>
        <button type="button">First</button>
      </Opened>,
    )

    const overlay = await screen.findByRole("dialog", { name: "Thing", description: "What it is" })
    await waitFor(() => expect(document.activeElement?.textContent).toBe("First"))
    expect(within(overlay).getAllByRole("button")[0]?.getAttribute("aria-label")).toBe("Close")
  },
)

it.each(["dialog", "sheet"] as const)(
  "closes a %s with one Escape while Close shows its tooltip",
  async (kind) => {
    const user = userEvent.setup({ delay: null })
    renderScreen(
      <Opened kind={kind}>
        <button type="button">First</button>
      </Opened>,
    )
    await waitFor(() => expect(document.activeElement?.textContent).toBe("First"))

    await user.tab({ shift: true })
    expect(document.activeElement?.getAttribute("aria-label")).toBe("Close")
    await screen.findByText("Close", { selector: "[data-slot=tooltip-content]" })
    await user.keyboard("{Escape}")

    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
  },
)
