// @vitest-environment jsdom

/**
 * A task panel carried onto the sessions screen, where `?task=` is the list's
 * filter and not a panel.
 */

import { fireEvent, screen } from "@testing-library/react"
import { expect, it, vi } from "vitest"

import { qk } from "@/api"
import { aFanOutStep, aTask } from "@/test/fixtures"
import { renderScreen } from "@/test/harness"
import { headerMenuItem } from "@/test/header-menu"

import { TaskPanel } from "./task-panel"

// The dialog is not what is proven here, only where the subtask it creates opens.
vi.mock("./task-form-dialog", async (original) => ({
  ...(await original<object>()),
  CreateSubtaskDialog: ({ onCreated }: { onCreated: (task: { id: string }) => void }) => (
    <button type="button" onClick={() => onCreated(aTask({ id: "t9" }))}>
      Finish the new subtask
    </button>
  ),
}))

it("opens a subtask made in a carried panel in its place on Sessions, filtering nothing", async () => {
  const task = aTask({ id: "t1", step: "deliver", steps: [aFanOutStep()] })
  const { location } = renderScreen(
    <TaskPanel host="local" taskId={task.id} onClose={() => {}} />,
    {
      route: "/sessions?panel_task=t1",
      seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
    },
  )

  fireEvent.click(await headerMenuItem("More task actions", "New subtask"))
  fireEvent.click(await screen.findByRole("button", { name: "Finish the new subtask" }))

  expect(location.url).toBe("/sessions?panel_task=t9")
})
