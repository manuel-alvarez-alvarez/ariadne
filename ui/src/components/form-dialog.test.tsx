// @vitest-environment jsdom

/**
 * The guard itself, on a form small enough that nothing but the dismissal is
 * under test.
 *
 * Every *dismissal* funnels through the root's `onOpenChange`, so what has to
 * hold is the fork it takes: pristine, the parent hears the close it has
 * always heard; dirty, it hears nothing until the question has been answered,
 * and answering it "keep editing" has to leave the form exactly as it was
 * rather than reopen it from scratch.
 *
 * A submit is not a dismissal and must not be treated as one. The harness
 * closes on save the way every real form dialog does — by calling the
 * `onOpenChange` it was handed, which is the parent's own setter rather than
 * the guarded handler the dialog root gets — so a saved form closes on the
 * spot with nothing asked about a draft that is no longer a draft.
 */

import { render, screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { useState } from "react"
import { describe, expect, it, vi } from "vitest"

import { FormDialog, FormDialogBody } from "./form-dialog"
import { Button } from "./ui/button"
import { DialogClose, DialogContent, DialogFooter } from "./ui/dialog"
import { OverlayHeader } from "./ui/overlay-header"

/** A dialog whose dirtiness is whatever has been typed into its one field. */
function Harness({ onOpenChange }: { onOpenChange: (open: boolean) => void }) {
  const [text, setText] = useState("")
  return (
    <FormDialog open onOpenChange={onOpenChange} dirty={text.length > 0}>
      <DialogContent>
        <OverlayHeader title="Edit thing" />
        <label htmlFor="harness-brief">Brief</label>
        <input id="harness-brief" value={text} onChange={(event) => setText(event.target.value)} />
        <DialogFooter>
          <DialogClose render={<Button type="button" />}>Cancel</DialogClose>
          {/* What a submit handler does once its mutation has landed. */}
          <Button type="button" onClick={() => onOpenChange(false)}>
            Save
          </Button>
        </DialogFooter>
      </DialogContent>
    </FormDialog>
  )
}

describe("dismissing a pristine form", () => {
  it("closes on Escape, with nothing to ask about", async () => {
    const user = userEvent.setup({ delay: null })
    const onOpenChange = vi.fn()
    render(<Harness onOpenChange={onOpenChange} />)

    await user.keyboard("{Escape}")

    expect(onOpenChange).toHaveBeenCalledWith(false)
    expect(screen.queryByText("Discard changes?")).toBeNull()
  })

  it("closes on the form's own Cancel just the same", async () => {
    const user = userEvent.setup({ delay: null })
    const onOpenChange = vi.fn()
    render(<Harness onOpenChange={onOpenChange} />)

    await user.click(screen.getByRole("button", { name: "Cancel" }))

    expect(onOpenChange).toHaveBeenCalledWith(false)
    expect(screen.queryByText("Discard changes?")).toBeNull()
  })
})

describe("dismissing a form with unsaved input", () => {
  it("asks instead of closing, and keeps everything typed when the answer is no", async () => {
    const user = userEvent.setup({ delay: null })
    const onOpenChange = vi.fn()
    render(<Harness onOpenChange={onOpenChange} />)

    const field = screen.getByLabelText("Brief")
    await user.type(field, "a paragraph nobody wants to type twice")
    await user.keyboard("{Escape}")

    expect(await screen.findByText("Discard changes?")).toBeDefined()
    expect(onOpenChange).not.toHaveBeenCalled()

    await user.click(screen.getByRole("button", { name: "Keep editing" }))

    expect(screen.queryByText("Discard changes?")).toBeNull()
    expect(onOpenChange).not.toHaveBeenCalled()
    expect((screen.getByLabelText("Brief") as HTMLInputElement).value).toBe(
      "a paragraph nobody wants to type twice",
    )
  })

  it("closes once the discard is confirmed", async () => {
    const user = userEvent.setup({ delay: null })
    const onOpenChange = vi.fn()
    render(<Harness onOpenChange={onOpenChange} />)

    await user.type(screen.getByLabelText("Brief"), "typed")
    await user.click(screen.getByRole("button", { name: "Cancel" }))

    await user.click(await screen.findByRole("button", { name: "Discard" }))

    expect(onOpenChange).toHaveBeenCalledWith(false)
  })

  it("asks on an outside press too, which is the click that started all this", async () => {
    const user = userEvent.setup({ delay: null })
    const onOpenChange = vi.fn()
    render(<Harness onOpenChange={onOpenChange} />)

    await user.type(screen.getByLabelText("Brief"), "typed")
    await user.click(document.body)

    expect(await screen.findByText("Discard changes?")).toBeDefined()
    expect(onOpenChange).not.toHaveBeenCalled()
  })
})

describe("saving a form with unsaved input", () => {
  it("closes on the spot, with no draft left to ask about", async () => {
    const user = userEvent.setup({ delay: null })
    const onOpenChange = vi.fn()
    render(<Harness onOpenChange={onOpenChange} />)

    await user.type(screen.getByLabelText("Brief"), "a paragraph worth saving")
    await user.click(screen.getByRole("button", { name: "Save" }))

    expect(onOpenChange).toHaveBeenCalledWith(false)
    expect(screen.queryByText("Discard changes?")).toBeNull()
  })
})

describe("the scroll area of a form dialog", () => {
  it("keeps room on the right for a Linux scrollbar, whatever the engine supports", () => {
    render(
      <FormDialogBody>
        <input aria-label="Field" />
      </FormDialogBody>,
    )

    const body = screen.getByLabelText("Field").closest("[data-slot=field-group]")
    expect(body?.className).toContain("pr-2")
    expect(body?.className).toContain("scrollbar-gutter:stable")
  })
})
