// @vitest-environment jsdom

import { QueryClientProvider } from "@tanstack/react-query"
import { fireEvent, render, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { beforeEach, expect, it, vi } from "vitest"
import { createQueryClient } from "@/api/queries"
import { renderScreen } from "@/test/harness"
import { TerminalSettings } from "./terminal-settings"

const { invoke, isTauri } = vi.hoisted(() => ({ invoke: vi.fn(), isTauri: vi.fn() }))
vi.mock("@tauri-apps/api/core", () => ({ invoke, isTauri }))

const options = [
  { id: "terminal", name: "Terminal.app", installed: true },
  { id: "ghostty", name: "Ghostty", installed: true },
]

/** What `terminal_settings` answers; `set_terminal` moves its choice. */
let state: { choice: unknown; options: typeof options; error: string | null }

beforeEach(() => {
  isTauri.mockReturnValue(true)
  state = { choice: { kind: "automatic" }, options, error: null }
  invoke.mockReset().mockImplementation(async (command, args) => {
    if (command === "set_terminal") state = { ...state, choice: args.choice, error: null }
    return state
  })
})

async function picker() {
  const select = (await screen.findByLabelText("Terminal")) as HTMLSelectElement
  await waitFor(() => expect(select.disabled).toBe(false))
  return select
}

it("shows nothing in a browser tab", () => {
  isTauri.mockReturnValue(false)
  renderScreen(<TerminalSettings />)
  expect(screen.queryByLabelText("Terminal")).toBeNull()
  expect(invoke).not.toHaveBeenCalled()
})

it("saves a known terminal as soon as it is picked", async () => {
  renderScreen(<TerminalSettings />)
  const select = await picker()
  expect(select.value).toBe("automatic")
  await userEvent.setup({ delay: null }).selectOptions(select, "Ghostty")
  await waitFor(() => expect(select.value).toBe("known:ghostty"))
  expect(invoke).toHaveBeenLastCalledWith("set_terminal", {
    choice: { kind: "known", id: "ghostty" },
  })
})

it("saves a custom command on Enter without submitting the form around it", async () => {
  const submit = vi.fn((event: React.FormEvent) => event.preventDefault())
  renderScreen(
    <form onSubmit={submit}>
      <TerminalSettings />
      <button type="submit">Save address</button>
    </form>,
  )
  const user = userEvent.setup({ delay: null })
  await user.selectOptions(await picker(), "Custom command")
  expect(invoke).not.toHaveBeenCalledWith("set_terminal", expect.anything())
  const input = screen.getByLabelText("Terminal command")
  fireEvent.change(input, { target: { value: "foot {command}" } })
  await user.type(input, "{Enter}")
  await waitFor(() =>
    expect(invoke).toHaveBeenLastCalledWith("set_terminal", {
      choice: { kind: "custom", command: "foot {command}" },
    }),
  )
  expect(submit).not.toHaveBeenCalled()
})

it("shows why a command was refused and keeps what was typed", async () => {
  renderScreen(<TerminalSettings />)
  const user = userEvent.setup({ delay: null })
  await user.selectOptions(await picker(), "Custom command")
  const input = screen.getByLabelText("Terminal command") as HTMLInputElement
  fireEvent.change(input, { target: { value: "foot" } })
  invoke.mockRejectedValueOnce("Put {command} in the command once.")
  await user.click(screen.getByRole("button", { name: "Save command" }))
  expect(await screen.findByText("Put {command} in the command once.")).toBeTruthy()
  expect(input.value).toBe("foot")
})

it("names a saved terminal that is gone", async () => {
  state = {
    choice: { kind: "known", id: "ghostty" },
    options: [{ id: "ghostty", name: "Ghostty", installed: false }],
    error: null,
  }
  renderScreen(<TerminalSettings />)
  const select = await picker()
  expect(select.selectedOptions[0]?.textContent).toBe("Ghostty (not installed)")
})

it("selects nothing for a setting it cannot read, so Automatic can be saved", async () => {
  state = { ...state, error: "The saved terminal setting is not valid." }
  renderScreen(<TerminalSettings />)
  const select = await picker()
  expect(screen.getByText("The saved terminal setting is not valid.")).toBeTruthy()
  expect(select.selectedOptions[0]?.textContent).toBe("Choose a terminal")
  await userEvent.setup({ delay: null }).selectOptions(select, "Automatic")
  await waitFor(() => expect(select.value).toBe("automatic"))
  expect(invoke).toHaveBeenLastCalledWith("set_terminal", { choice: { kind: "automatic" } })
  expect(screen.queryByText("The saved terminal setting is not valid.")).toBeNull()
  expect(screen.queryByText("Choose a terminal")).toBeNull()
})

it("looks for installed terminals again each time it opens", async () => {
  const client = createQueryClient()
  const open = () =>
    render(
      <QueryClientProvider client={client}>
        <TerminalSettings />
      </QueryClientProvider>,
    )
  state = { ...state, options: options.slice(0, 1) }
  const first = open()
  await picker()
  expect(screen.queryByText("Ghostty")).toBeNull()
  first.unmount()
  state = { ...state, options }
  open()
  expect(await screen.findByText("Ghostty")).toBeTruthy()
})
