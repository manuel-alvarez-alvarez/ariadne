// @vitest-environment jsdom

/**
 * The palette across hosts: it searches the goals, tasks and sessions of every
 * reachable host, whatever the pick, each row opens on its host, and the attach command names a
 * host that is not `local`.
 */

import { screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, beforeEach, expect, it, vi } from "vitest"

import { useSettingsStore } from "@/stores/settings"
import { aGoal, aSession, aSessionPage, aTask, aTaskPage } from "@/test/fixtures"
import { renderScreen } from "@/test/harness"
import { forgetHosts, stubHosts } from "@/test/hosts"
import { CommandPalette } from "./command-palette"

const opened = vi.hoisted(() => vi.fn())
vi.mock("@tauri-apps/api/core", () => ({ isTauri: () => true, invoke: opened }))

const GOAL = aGoal({ id: "01JBOXGOAL000000000000000B", title: "Goal on box" })
const TASK = aTask({ id: "01JBOXTASK000000000000000T", goal_id: GOAL.id, title: "Zebra on box" })
const MINE = aTask({ id: "01JLOCTASK000000000000000L", goal_id: "g", title: "Zebra on local" })
const SESSION = aSession({ id: "01JBOXSESS00000000000000S1", goal_id: GOAL.id, task_id: TASK.id })

const handlers = {
  onOpenChange: vi.fn(),
  onOpenSettings: vi.fn(),
  onOpenLogs: vi.fn(),
  onOpenShortcuts: vi.fn(),
  onToggleSidebar: vi.fn(),
}

const EMPTY = { "/v1/attention": { items: [], complete: true }, "/v1/repositories": [] }

beforeEach(() => {
  localStorage.clear()
  useSettingsStore.setState({ hostFilter: "" })
  opened.mockClear()
  stubHosts({
    local: {
      ...EMPTY,
      "/v1/goals": [],
      "/v1/tasks": aTaskPage([MINE]),
      "/v1/sessions": aSessionPage([]),
    },
    box: {
      ...EMPTY,
      "/v1/goals": [GOAL],
      "/v1/tasks": aTaskPage([TASK]),
      "/v1/sessions": aSessionPage([SESSION]),
    },
  })
})
afterEach(() => forgetHosts())

it("lists the tasks of every selected host, and opens a row on its own host", async () => {
  const user = userEvent.setup({ delay: null })
  const { location } = renderScreen(<CommandPalette open {...handlers} />, { route: "/goals" })

  await user.type(screen.getByRole("combobox"), "zebra")

  const remote = await screen.findByRole("option", { name: /^Zebra on box/ })
  expect(within(remote).getByRole("img", { name: "box" })).toBeTruthy()
  expect(screen.getByRole("option", { name: /^Zebra on local/ })).toBeTruthy()
  await user.click(remote)

  expect(location.url).toBe(`/goals?host=box&task=${TASK.id}`)
})

it("names local on a local row under All", async () => {
  const user = userEvent.setup({ delay: null })
  renderScreen(<CommandPalette open {...handlers} />, { route: "/goals" })

  await user.type(screen.getByRole("combobox"), "zebra")

  const mine = await screen.findByRole("option", { name: /^Zebra on local/ })
  expect(within(mine).getByRole("img", { name: "local" })).toBeTruthy()
  const remote = screen.getByRole("option", { name: /^Zebra on box/ })
  expect(within(remote).getByRole("img", { name: "box" })).toBeTruthy()
})

it("names the host of every row under one picked host", async () => {
  useSettingsStore.setState({ hostFilter: "box" })
  const user = userEvent.setup({ delay: null })
  renderScreen(<CommandPalette open {...handlers} />, { route: "/goals" })

  await user.type(screen.getByRole("combobox"), "zebra")

  const remote = await screen.findByRole("option", { name: /^Zebra on box/ })
  expect(within(remote).getByRole("img", { name: "box" })).toBeTruthy()
})

it("offers a new task in the open goal on its own host under another pick", async () => {
  useSettingsStore.setState({ hostFilter: "local" })
  stubHosts({
    local: {
      ...EMPTY,
      "/v1/goals": [],
      "/v1/tasks": aTaskPage([MINE]),
      "/v1/sessions": aSessionPage([]),
    },
    box: { ...EMPTY, [`/v1/goals/${GOAL.id}`]: GOAL },
  })
  renderScreen(<CommandPalette open {...handlers} />, { route: `/goals?goal=${GOAL.id}&host=box` })

  const item = await screen.findByRole("option", { name: /^New task in this goal/ })
  expect(item.textContent).toContain(GOAL.title)
})

it("searches the hosts outside the pick too", async () => {
  useSettingsStore.setState({ hostFilter: "box" })
  const user = userEvent.setup({ delay: null })
  renderScreen(<CommandPalette open {...handlers} />, { route: "/goals" })

  await user.type(screen.getByRole("combobox"), "zebra")

  await screen.findByRole("option", { name: /^Zebra on box/ })
  const mine = await screen.findByRole("option", { name: /^Zebra on local/ })
  expect(within(mine).getByRole("img", { name: "local" })).toBeTruthy()
})

it("opens the agents of a named host from Needs attention with the pick set to All hosts", async () => {
  useSettingsStore.setState({ hostFilter: "local" })
  stubHosts({
    local: {
      ...EMPTY,
      "/v1/goals": [],
      "/v1/tasks": aTaskPage([]),
      "/v1/sessions": aSessionPage([]),
    },
    box: {
      "/v1/goals": [],
      "/v1/tasks": aTaskPage([]),
      "/v1/sessions": aSessionPage([]),
      "/v1/repositories": [],
      "/v1/attention": {
        items: [
          {
            id: "box-agents",
            occurrence: "",
            producer: "recovery",
            reason: "resource",
            summary: "Summary of box-agents",
            required_action: "Sign in.",
            since: "2026-11-17T10:00:00Z",
            affected: [],
            target: { kind: "settings", section: "agents" },
          },
        ],
        complete: true,
      },
    },
  })
  const user = userEvent.setup({ delay: null })
  const { location } = renderScreen(<CommandPalette open {...handlers} />, { route: "/goals" })

  await user.click(await screen.findByRole("option", { name: /Summary of box-agents/ }))

  expect(location.url).toBe("/agents?host=box")
  expect(useSettingsStore.getState().hostFilter).toBe("")
})

it("opens the console with the host of the open session", async () => {
  const user = userEvent.setup({ delay: null })
  renderScreen(<CommandPalette open {...handlers} />, {
    route: `/sessions?session=${SESSION.id}&host=box`,
  })

  await user.click(await screen.findByText("Open console"))

  await waitFor(() => expect(opened).toHaveBeenCalled())
  expect(opened).toHaveBeenCalledWith("open_console", { id: SESSION.id, host: "box" })
})

it("opens the web console of the open session on its host, focused", async () => {
  const user = userEvent.setup({ delay: null })
  const { location } = renderScreen(<CommandPalette open {...handlers} />, {
    route: `/sessions?session=${SESSION.id}&host=box`,
  })

  await user.click(await screen.findByText("Open web console"))

  await waitFor(() => expect(location.url).toContain("tab=terminal"))
  expect(location.url).toContain(`session=${SESSION.id}`)
  expect(location.url).toContain("host=box")
})

it("opens the console of a local task with no host", async () => {
  const user = userEvent.setup({ delay: null })
  renderScreen(<CommandPalette open {...handlers} />, { route: `/goals?task=${MINE.id}` })

  await user.click(await screen.findByText("Open console"))

  await waitFor(() => expect(opened).toHaveBeenCalled())
  expect(opened).toHaveBeenCalledWith("open_console", { id: MINE.id, host: null })
})

it("shows a source projection and worker response as one task", async () => {
  const user = userEvent.setup({ delay: null })
  const task = aTask({
    id: "remote-task",
    goal_id: GOAL.id,
    title: "Unique remote task",
    execution_context: {
      source_goal: { daemon_id: "source", goal_id: GOAL.id, title: GOAL.title, description: "" },
      execution_owner: "worker",
      workflow: { name: "saved", steps: [] },
      revision: 1,
      authorized: true,
      authorized_revision: 1,
    },
  })
  stubHosts({
    local: {
      ...EMPTY,
      "/v1/goals": [GOAL],
      "/v1/tasks": aTaskPage([task]),
      "/v1/sessions": aSessionPage([]),
      "/v1/remote-tasks/protocol": { protocol: "remote-tasks-v1", daemon_id: "source" },
    },
    box: {
      ...EMPTY,
      "/v1/goals": [],
      "/v1/tasks": aTaskPage([task]),
      "/v1/sessions": aSessionPage([]),
      "/v1/remote-tasks/protocol": { protocol: "remote-tasks-v1", daemon_id: "worker" },
    },
  })
  const { location } = renderScreen(<CommandPalette open {...handlers} />, { route: "/goals" })
  await user.type(screen.getByRole("combobox"), "Unique remote task")
  await waitFor(() =>
    expect(screen.getAllByRole("option", { name: /^Unique remote task/ })).toHaveLength(1),
  )
  await user.click(screen.getByRole("option", { name: /^Unique remote task/ }))
  expect(location.url).toBe(`/goals?task=${task.id}`)
})
