/**
 * What the test files of the New dialog share: the dialog under its provider,
 * opened the way a screen opens it, and the steps that fill it.
 */

import { fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { expect } from "vitest"

import { NewDialogProvider } from "@/features/new/new-dialog-provider"
import { type NewRequest, useOpenNew } from "@/features/new/open-new-context"
import { useSettingsStore } from "@/stores/settings"
import { renderScreen } from "./harness"

function Opener({ request }: { request: NewRequest }) {
  const openNew = useOpenNew()
  return (
    <button type="button" onClick={() => openNew(request)}>
      Open New
    </button>
  )
}

/** Mount the provider at `route` and open the dialog with `request`. */
export function openNewDialog(request: NewRequest = {}, route = "/goals") {
  const view = renderScreen(
    <NewDialogProvider>
      <Opener request={request} />
    </NewDialogProvider>,
    { route },
  )
  openAgain()
  return view
}

/** Open the dialog again, after it closed. */
export function openAgain() {
  fireEvent.click(screen.getByRole("button", { name: "Open New", hidden: true }))
}

/** Forget the last choices and the header's pick, as a first run has them. */
export function forgetChoices() {
  localStorage.clear()
  useSettingsStore.setState({ hostFilter: "", lastNewKind: "goal", newChoices: {} })
}

export const dialog = (kind: "session" | "task" | "goal") =>
  screen.findByRole("dialog", { name: `New ${kind}` })

export function describeWork(text: string) {
  fireEvent.change(screen.getByRole("textbox", { name: "Description" }), {
    target: { value: text },
  })
}

/** Pick an option of the select named `name`. */
export async function choose(name: string, option: string | RegExp) {
  // The select takes a pick from a real pointer only.
  const user = userEvent.setup({ delay: null })
  await user.click(await screen.findByRole("combobox", { name }))
  await user.click(await screen.findByRole("option", { name: option }))
}

/** Pick the repository whose path matches, and close the search. */
export async function pickRepository(path: RegExp) {
  const field = await screen.findByRole("combobox", { name: /^Repositor(y|ies)$/ })
  fireEvent.click(field)
  fireEvent.click(await screen.findByRole("option", { name: path }))
  if (field.getAttribute("aria-expanded") === "true") fireEvent.click(field)
  await waitFor(() => expect(screen.queryByPlaceholderText("Search repositories…")).toBeNull())
}

/** Pick `model`, and `effort` of it where one is named, in the picker named `name`. */
export async function pickModel(model: string, effort?: string, name = "Model") {
  const pin = await screen.findByRole("button", { name })
  fireEvent.click(pin)
  fireEvent.click(within(await screen.findByRole("listbox", { name: "Models" })).getByText(model))
  if (effort)
    fireEvent.click(
      within(await screen.findByRole("listbox", { name: "Efforts" })).getByText(effort, {
        selector: "[data-slot=option-label]",
      }),
    )
  if (pin.getAttribute("aria-expanded") === "true") fireEvent.click(pin)
  await waitFor(() => expect(screen.queryByRole("listbox", { name: "Models" })).toBeNull())
}

export function submit(kind: "session" | "task" | "goal") {
  fireEvent.click(screen.getByRole("button", { name: `Create ${kind}` }))
}

/** What the control named `name` reads as. */
export async function shown(role: "combobox" | "button", name: string): Promise<string> {
  return (await screen.findByRole(role, { name })).textContent ?? ""
}

/** Wait for the create to end: the choices are saved, and the dialog is gone. */
export function closed() {
  return waitFor(() => expect(screen.queryByRole("dialog", { name: /^New / })).toBeNull())
}
