// @vitest-environment jsdom

/**
 * The mode and the options in the plus menu of the console (desktop-app,
 * "Mode and options in the plus menu").
 */

import { act, fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { beforeEach, expect, it } from "vitest"

import type { TrajectorySnapshotDto } from "@/api"
import { latestSource, stubEventSource } from "@/test/event-source"
import { daemonFetch, renderScreen } from "@/test/harness"
import { aSnapshot } from "@/test/trajectory"

import { TrajectoryConsole } from "./trajectory-console"

const SESSION_ID = "01JSESS0000000000000000009"

/** The bodies posted to the config route. */
let chosen: unknown[] = []

beforeEach(() => {
  stubEventSource()
  chosen = []
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(input, init)
    const path = new URL(request.url).pathname
    if (path.endsWith("/questions")) return Response.json([])
    if (path.endsWith("/config")) {
      chosen.push(JSON.parse(await request.text()))
      return new Response(null, { status: 202 })
    }
    return new Response(null, { status: 204 })
  })
})

const EFFORT = {
  id: "effort-id",
  name: "Effort",
  category: "thought_level",
  current_value: "low",
  values: [
    { value: "low", name: "Low" },
    { value: "high", name: "High" },
  ],
}

const MODES = {
  current_id: "code",
  available: [
    { id: "code", name: "Code" },
    { id: "ask", name: "Ask" },
  ],
}

type Session = TrajectorySnapshotDto["session"]

function console_(session: Partial<Session> = {}) {
  renderScreen(<TrajectoryConsole host="local" sessionId={SESSION_ID} status="idle" />)
  const snapshot = aSnapshot([])
  const state = {
    ...snapshot,
    session: { ...snapshot.session, mode: MODES, config_options: [EFFORT], ...session },
  }
  act(() => latestSource().emit("snapshot", state))
}

/** Open the plus menu, and the values of the setting `name` in it. */
async function openValues(name: string) {
  const user = userEvent.setup({ delay: null })
  await user.click(await screen.findByRole("button", { name: "Commands and session actions" }))
  await user.click(await screen.findByRole("button", { name: new RegExp(`^${name}`) }))
  return screen.findByRole("radiogroup", { name })
}

it("lists the mode and each option with its value, and posts the picked one", async () => {
  console_()
  const user = userEvent.setup({ delay: null })
  await user.click(await screen.findByRole("button", { name: "Commands and session actions" }))
  expect(screen.getByRole("button", { name: /^Mode/ }).textContent).toBe("ModeCode")
  expect(screen.getByRole("button", { name: /^Effort/ }).textContent).toBe("EffortLow")

  await user.click(screen.getByRole("button", { name: /^Effort/ }))
  const effort = screen.getByRole("radiogroup", { name: "Effort" })
  expect(within(effort).getByRole("radio", { name: "Low" }).ariaChecked).toBe("true")
  fireEvent.click(within(effort).getByRole("radio", { name: "High" }))

  await waitFor(() => expect(chosen).toEqual([{ option_id: "effort-id", value: "high" }]))
  await waitFor(() =>
    expect(document.activeElement).toBe(screen.getByRole("textbox", { name: "Message the agent" })),
  )
})

it("goes back from the values of an option to the whole menu", async () => {
  console_()
  await openValues("Effort")

  fireEvent.click(screen.getByRole("button", { name: "Back" }))

  expect(screen.queryByRole("radiogroup")).toBeNull()
  expect(document.activeElement).toBe(screen.getByRole("button", { name: /^Effort/ }))
})

it("opens with Ctrl+G and picks a mode by keyboard", async () => {
  console_()
  await screen.findByRole("button", { name: "Commands and session actions" })
  const user = userEvent.setup({ delay: null })
  screen.getByRole("textbox").focus()
  await user.keyboard("{Control>}g{/Control}")
  const mode = await screen.findByRole("button", { name: /^Mode/ })
  await waitFor(() => expect(document.activeElement).toBe(mode))
  await user.keyboard("{Enter}")
  expect(document.activeElement).toBe(screen.getByRole("radio", { name: "Code" }))
  await user.keyboard("{ArrowDown}{Enter}")
  await waitFor(() => expect(chosen).toEqual([{ option_id: null, value: "ask" }]))
})

it("opens nothing with Ctrl+G where the session has no mode and no option", async () => {
  console_({ mode: null, config_options: [] })
  screen.getByRole("textbox").focus()

  await userEvent.setup({ delay: null }).keyboard("{Control>}g{/Control}")

  expect(screen.queryByRole("textbox", { name: "Search commands and actions" })).toBeNull()
})

it("shows a choice as pending until the agent confirms it", async () => {
  console_({ choices: [{ id: "c1", option_id: "effort-id", value: "high", error: null }] })
  expect(await screen.findByText("Effort → High · pending")).toBeTruthy()

  act(() =>
    latestSource().emit("update", {
      rev: 2,
      ops: [
        {
          op: "session_patch",
          session: {
            ...aSnapshot([]).session,
            mode: MODES,
            config_options: [{ ...EFFORT, current_value: "high" }],
          },
        },
      ],
    }),
  )
  await waitFor(() => expect(screen.queryByText(/pending/)).toBeNull())
  const high = within(await openValues("Effort")).getByRole("radio", { name: "High" })
  expect(high.ariaChecked).toBe("true")
})

it("shows why a choice was refused beside the value that stays", async () => {
  console_({
    choices: [{ id: "c2", option_id: null, value: "ask", error: "not here" }],
  })
  expect((await screen.findByRole("alert")).textContent).toBe(
    "Mode → Ask refused, stays Code: not here",
  )
  fireEvent.click(screen.getByRole("button", { name: "Dismiss" }))
  expect(screen.queryByRole("alert")).toBeNull()
})
