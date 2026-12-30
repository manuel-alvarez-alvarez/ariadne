// @vitest-environment jsdom

import { act, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { beforeEach, expect, it, vi } from "vitest"
import { qk } from "@/api"
import { Toaster } from "@/components/ui/sonner"
import { daemonFetch, jsonResponse, renderScreen } from "@/test/harness"
import { heldBox, LOCAL } from "@/test/hosts"
import { ReleaseUpdateNotifications, ReleaseUpdates } from "./release-updates"

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }))
vi.mock("@tauri-apps/api/core", () => ({
  Channel: class {},
  invoke,
  isTauri: () => true,
}))

const available = {
  status: "available",
  target: "local",
  current: "1.2.0",
  available: "v1.3.0",
  repository: "owner/ariadne",
  can_install: true,
  relaunch_desktop: false,
  message: "An update is available.",
}

beforeEach(() => {
  invoke.mockReset().mockResolvedValue(available)
  daemonFetch.mockResolvedValue(
    jsonResponse([
      { name: "local", kind: "local", status: "ready" },
      { ...heldBox(), name: "lab", kind: "ssh", endpoint: "/tmp/lab.sock" },
    ]),
  )
})

it("notifies at startup and installs a tagged release only after a click", async () => {
  invoke.mockImplementation(async (_command, args) =>
    args.tag
      ? {
          ...available,
          status: "installed",
          can_install: false,
          relaunch_desktop: true,
          message: "Quit and reopen Ariadne Desktop.",
        }
      : available,
  )

  renderScreen(
    <>
      <ReleaseUpdateNotifications />
      <ReleaseUpdates />
      <Toaster />
    </>,
  )
  const install = await screen.findByRole("button", { name: "Install v1.3.0 on this machine" })
  expect(await screen.findByText("Ariadne v1.3.0 is available")).toBeTruthy()
  expect(invoke.mock.calls.every(([, args]) => !args.tag)).toBe(true)

  const user = userEvent.setup({ delay: null })
  await user.click(install)
  expect(await screen.findByText("Quit and reopen Ariadne Desktop.")).toBeTruthy()
  expect(invoke).toHaveBeenLastCalledWith(
    "release_update",
    expect.objectContaining({ tag: "v1.3.0" }),
  )
})

it("checks a named SSH host through the connected daemon, from a list with its load and that it is held", async () => {
  invoke.mockImplementation(async (_command, args) =>
    args.host ? { ...available, target: args.host } : available,
  )
  renderScreen(<ReleaseUpdates />)
  const user = userEvent.setup({ delay: null })
  await waitFor(() =>
    expect(screen.getByRole("combobox", { name: "Update target" }).hasAttribute("disabled")).toBe(
      false,
    ),
  )
  await user.click(screen.getByRole("combobox", { name: "Update target" }))
  const lab = await screen.findByRole("option", { name: /lab/ })
  expect(within(lab).getByTitle("lab").querySelector("svg")).toBeTruthy()
  expect(within(lab).getByText("Held")).toBeTruthy()
  expect(within(lab).getByText("CPU 40% · Mem 92% · Disk 120 GB free")).toBeTruthy()
  await user.click(lab)
  await user.click(screen.getByRole("button", { name: "Check for updates" }))

  await waitFor(() =>
    expect(screen.getByRole("button", { name: "Install v1.3.0 on lab" })).toBeTruthy(),
  )
  expect(invoke).toHaveBeenLastCalledWith(
    "release_update",
    expect.objectContaining({ host: "lab", endpoint: expect.stringMatching(/^https?:\/\//) }),
  )
})

it("shows this machine as the target once the picked host is no longer listed", async () => {
  const { queryClient } = renderScreen(<ReleaseUpdates />)
  const user = userEvent.setup({ delay: null })
  const trigger = screen.getByRole("combobox", { name: "Update target" })
  await waitFor(() => expect(trigger.hasAttribute("disabled")).toBe(false))
  await user.click(trigger)
  await user.click(await screen.findByRole("option", { name: /lab/ }))
  const shown = () => trigger.querySelector("[data-slot=select-value]")?.textContent
  await waitFor(() => expect(shown()).toBe("lab"))

  act(() => void queryClient.setQueryData(qk.hosts.list(), [LOCAL]))

  await waitFor(() => expect(shown()).toBe("This machine"))
  await user.click(screen.getByRole("button", { name: "Check for updates" }))
  await screen.findByRole("button", { name: "Install v1.3.0 on this machine" })
  expect(invoke.mock.lastCall?.[1].host).toBeUndefined()
})

it("checks again after 24 hours without requesting an installation", async () => {
  vi.useFakeTimers()
  try {
    renderScreen(<ReleaseUpdateNotifications />)
    await act(() => vi.advanceTimersByTimeAsync(0))
    expect(invoke).toHaveBeenCalledTimes(1)
    await act(() => vi.advanceTimersByTimeAsync(24 * 60 * 60 * 1000 - 1))
    expect(invoke).toHaveBeenCalledTimes(1)
    await act(() => vi.advanceTimersByTimeAsync(1))
    expect(invoke).toHaveBeenCalledTimes(2)
    expect(invoke.mock.calls.every(([, args]) => !args.tag)).toBe(true)
  } finally {
    vi.useRealTimers()
  }
})
