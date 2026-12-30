// @vitest-environment jsdom

import { readFileSync } from "node:fs"
import { join } from "node:path"
import { screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { useRef, useState } from "react"
import { describe, expect, it, vi } from "vitest"

import { ConfirmDialog } from "@/components/confirm-dialog"
import { type HeaderAction, HeaderActions } from "@/components/header-actions"
import { renderScreen } from "@/test/harness"

const action = (label: string, more: Partial<HeaderAction> = {}): HeaderAction => ({
  label,
  icon: <svg />,
  onSelect: vi.fn(),
  ...more,
})

function names() {
  return screen.getAllByRole("button").map((button) => button.getAttribute("aria-label"))
}

describe("HeaderActions", () => {
  it("draws at most two primary actions as icons, then one overflow menu", async () => {
    renderScreen(
      <HeaderActions
        menuLabel="More"
        actions={[
          action("One", { primary: true }),
          action("Two", { primary: true }),
          action("Three", { primary: true }),
          action("Four"),
        ]}
      />,
    )

    expect(names()).toEqual(["One", "Two", "More"])
    await userEvent.setup({ delay: null }).click(screen.getByRole("button", { name: "More" }))
    expect(
      (await screen.findAllByRole("menuitem")).map((item) => item.getAttribute("aria-label")),
    ).toEqual(["Three", "Four"])
  })

  it("keeps a destructive action in the menu, also when it is marked primary", async () => {
    renderScreen(
      <HeaderActions
        menuLabel="More"
        actions={[action("Delete", { primary: true, destructive: true })]}
      />,
    )

    expect(names()).toEqual(["More"])
    await userEvent.setup({ delay: null }).click(screen.getByRole("button", { name: "More" }))
    const item = await screen.findByRole("menuitem", { name: "Delete" })
    expect(item.getAttribute("data-variant")).toBe("destructive")
  })

  it("draws no menu when each action is an icon", () => {
    renderScreen(<HeaderActions menuLabel="More" actions={[action("Edit", { primary: true })]} />)

    expect(names()).toEqual(["Edit"])
  })

  it("names the group of a primary action", () => {
    renderScreen(
      <HeaderActions
        menuLabel="More"
        actions={[
          action("New turn", { primary: true, group: "Review" }),
          action("New turn", { primary: true, group: "Babysit" }),
        ]}
      />,
    )

    for (const name of ["Review", "Babysit"])
      expect(
        within(screen.getByRole("group", { name })).queryByRole("button", { name: "New turn" }),
      ).not.toBeNull()
  })

  it("returns the focus to the control that opened a dialog", async () => {
    const user = userEvent.setup({ delay: null })
    function Screen() {
      const control = useRef<HTMLButtonElement>(null)
      const [open, setOpen] = useState(false)
      return (
        <>
          <HeaderActions
            menuLabel="More"
            controlRef={control}
            actions={[
              action("Edit", { primary: true, onSelect: () => setOpen(true) }),
              action("Delete", { destructive: true, onSelect: () => setOpen(true) }),
            ]}
          />
          <ConfirmDialog
            open={open}
            onClose={() => setOpen(false)}
            finalFocus={control}
            title="Sure?"
            description="Really"
            confirmLabel="Yes"
            dismissLabel="Keep"
            onConfirm={() => {}}
          />
        </>
      )
    }
    renderScreen(<Screen />)

    await user.click(screen.getByRole("button", { name: "Edit" }))
    await user.click(await screen.findByRole("button", { name: "Keep" }))
    await waitFor(() => expect(document.activeElement?.getAttribute("aria-label")).toBe("Edit"))

    await user.click(screen.getByRole("button", { name: "More" }))
    await user.click(await screen.findByRole("menuitem", { name: "Delete" }))
    await user.click(await screen.findByRole("button", { name: "Keep" }))
    await waitFor(() => expect(document.activeElement?.getAttribute("aria-label")).toBe("More"))
  })
})

it("draws the actions of each surface", () => {
  const surfaces = [
    "goals/goal-actions.tsx",
    "tasks/task-actions.tsx",
    "sessions/session-actions.tsx",
    "pull-requests/pull-request-panel.tsx",
    "ai-gateways/ai-gateway-section.tsx",
    "permissions/ai-card.tsx",
    "agents/agents-page.tsx",
  ]
  const without = surfaces.filter(
    (path) =>
      !readFileSync(join(process.cwd(), "src/features", path), "utf8").includes("<HeaderActions"),
  )
  expect(without).toEqual([])
})
