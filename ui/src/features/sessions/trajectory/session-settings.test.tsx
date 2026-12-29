// @vitest-environment jsdom

/** The mode and the options in the status rows of the console (015, rule 135). */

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

async function openMenu() {
  await userEvent
    .setup({ delay: null })
    .click(await screen.findByRole("button", { name: "Mode and options" }))
  return screen.findByRole("menu")
}

it("lists the modes and each option with its values, and posts the picked one", async () => {
  console_()
  const menu = await openMenu()
  const mode = within(menu).getByRole("group", { name: "Mode" })
  expect(within(mode).getByRole("menuitemradio", { name: "Code" }).ariaChecked).toBe("true")
  const effort = within(menu).getByRole("group", { name: "Effort" })
  expect(within(effort).getByRole("menuitemradio", { name: "Low" }).ariaChecked).toBe("true")

  fireEvent.click(within(effort).getByRole("menuitemradio", { name: "High" }))
  await waitFor(() => expect(chosen).toEqual([{ option_id: "effort-id", value: "high" }]))
})

it("opens with Ctrl+G and picks a mode by keyboard", async () => {
  console_()
  await screen.findByRole("button", { name: "Mode and options" })
  const user = userEvent.setup({ delay: null })
  screen.getByRole("textbox").focus()
  await user.keyboard("{Control>}g{/Control}")
  const menu = await screen.findByRole("menu")
  const ask = within(menu).getByRole("menuitemradio", { name: "Ask" })
  await waitFor(() => expect(menu.contains(document.activeElement)).toBe(true))
  while (document.activeElement !== ask) await user.keyboard("{ArrowDown}")
  await user.keyboard("{Enter}")
  await waitFor(() => expect(chosen).toEqual([{ option_id: null, value: "ask" }]))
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
  const menu = await openMenu()
  const high = within(menu).getByRole("menuitemradio", { name: "High" })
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
