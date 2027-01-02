// @vitest-environment jsdom

/**
 * The palette's own half: the group that answers "what is waiting for me", and
 * the actions that only exist for what the screen underneath has open.
 *
 * `entries.test.ts` pins what a row says and where it goes; none of that says
 * whether the row is *offered*, which is what the conditions here decide — a
 * palette that lists "New task" over a screen with no goal open, or hides the
 * retry the moment it is the only thing worth clicking, is wrong in a way no
 * pure test can see.
 */

import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { useState } from "react"
import { beforeEach, expect, it, vi } from "vitest"

import {
  type AttentionListDto,
  type GoalDto,
  qk,
  type RepositoryDto,
  type SessionDto,
  type TaskDto,
} from "@/api"
import { DetailPanels } from "@/components/detail-panels"
import { NewDialogProvider } from "@/features/new/new-dialog-provider"
import { useStreamStore } from "@/stores/stream"
import {
  aGoal,
  aParallelStep,
  aRepository,
  aSession,
  aSessionPage,
  aSkill,
  aStep,
  aTask,
  aTaskPage,
} from "@/test/fixtures"
import { daemonFetch, jsonResponse, renderScreen } from "@/test/harness"
import { CommandPalette } from "./command-palette"

const GOAL: GoalDto = aGoal()
const TASK: TaskDto = aTask({ goal_id: GOAL.id })
/** The one thing on the board that is stuck, and so the one attention row. */
const STUCK: TaskDto = aTask({
  id: "01JTASK0000000000000STUCK1",
  title: "Land the migration",
  goal_id: GOAL.id,
  status: "failed",
})
const SESSION: SessionDto = aSession({ goal_id: GOAL.id, task_id: TASK.id })
const REPOSITORY: RepositoryDto = aRepository({
  id: "01JREPO00000000000000PLT",
  path: "/home/me/dev/ariadne",
})

function stubDaemon(tasks: TaskDto[] = [TASK, STUCK]) {
  daemonFetch.mockImplementation((input: Request | string | URL) => {
    const { pathname } = new URL(typeof input === "string" ? input : (input as Request).url)
    const task = tasks.find((candidate) => pathname === `/v1/tasks/${candidate.id}`)
    if (pathname === "/v1/attention") {
      const attention: AttentionListDto = {
        complete: true,
        items: tasks.includes(STUCK)
          ? [
              {
                id: `recovery:unknown:task:${STUCK.id}`,
                occurrence: "failed-task-1",
                producer: "recovery",
                reason: "unknown",
                summary: "Land the migration failed.",
                required_action: "Read the failure and retry the task.",
                since: STUCK.updated_at,
                affected: [{ kind: "task", id: STUCK.id, label: STUCK.title }],
                target: { kind: "task", task_id: STUCK.id },
              },
            ]
          : [],
      }
      return Promise.resolve(jsonResponse(attention))
    }
    const body =
      pathname === "/v1/goals"
        ? [GOAL]
        : pathname === `/v1/goals/${GOAL.id}`
          ? GOAL
          : pathname === "/v1/tasks"
            ? aTaskPage(tasks)
            : task
              ? task
              : pathname === "/v1/sessions"
                ? aSessionPage([SESSION])
                : pathname === "/v1/profiles"
                  ? [aSkill()]
                  : pathname === "/v1/repositories"
                    ? [REPOSITORY]
                    : []
    return Promise.resolve(jsonResponse(body))
  })
}

const handlers = {
  onOpenChange: vi.fn(),
  onOpenSettings: vi.fn(),
  onOpenLogs: vi.fn(),
  onOpenShortcuts: vi.fn(),
  onToggleSidebar: vi.fn(),
}

function renderPalette(route = "/goals") {
  return renderScreen(<CommandPalette open {...handlers} />, { route }).location
}

/** The rows of one group, in the order they are listed. */
function group(heading: string): HTMLElement {
  const title = screen.getByText(heading)
  const found = title.closest("[cmdk-group]")
  if (!(found instanceof HTMLElement)) throw new Error(`no ${heading} group`)
  return found
}

beforeEach(() => {
  stubDaemon()
  useStreamStore.setState({ status: "open" })
  for (const handler of Object.values(handlers)) handler.mockClear()
})

it("leads with what is stuck, before anything has been typed", async () => {
  renderPalette()

  const attention = await screen.findByText("Needs attention")
  const rows = within(group("Needs attention")).getAllByRole("option")
  expect(rows).toHaveLength(1)
  expect(rows[0]?.textContent).toContain("Land the migration")
  expect(rows[0]?.textContent).toContain("Failed")

  // Above the actions: it is the answer to the question asked first.
  expect(attention.compareDocumentPosition(screen.getByText("Actions"))).toBe(
    Node.DOCUMENT_POSITION_FOLLOWING,
  )
})

it("says nothing about attention when nothing is stuck", async () => {
  stubDaemon([TASK])
  renderPalette()

  await screen.findByText("Actions")
  expect(screen.queryByText("Needs attention")).toBeNull()
})

it("drops the attention group as soon as the entities can answer instead", async () => {
  const user = userEvent.setup({ delay: null })
  renderPalette()
  await screen.findByText("Needs attention")

  await user.type(screen.getByRole("combobox"), "migration")

  expect(screen.queryByText("Needs attention")).toBeNull()
  expect(await screen.findByText("Tasks")).toBeTruthy()
})

it("offers a new task in the goal whose panel is open", async () => {
  renderPalette(`/goals?goal=${GOAL.id}`)

  expect(await screen.findByText("New task in this goal")).toBeTruthy()
})

it("offers no new task in a goal that is still in planning", async () => {
  const planning = aGoal({ id: "01JPLANNING", status: "planning" })
  renderScreen(<CommandPalette open {...handlers} />, {
    route: `/goals?goal=${planning.id}`,
    seed: (client) => client.setQueryData(qk.goals.detail("local", planning.id), planning),
  })

  await screen.findByText("Actions")
  expect(screen.queryByText("New task in this goal")).toBeNull()
})

/** A task with no goal whose second step, `plan`, is its fan-out step. */
function aFanOutTask(overrides: Partial<TaskDto>): TaskDto {
  return aTask({
    id: "01JFANOUT0000000000000001",
    goal_id: null,
    title: "Ship the widget",
    status: "in_progress",
    workflow: "fan-out",
    steps: [
      aStep({ id: "design", title: "Design" }),
      aStep({ id: "plan", title: "Plan", subflow: [aStep({ id: "build", title: "Build" })] }),
    ],
    agents: [],
    ...overrides,
  })
}

it.each<[string, Partial<TaskDto>, boolean]>([
  ["in progress on its fan-out step", { step: "plan" }, true],
  ["in progress on the step before it", { step: "design" }, false],
  ["failed on its fan-out step", { step: "plan", status: "failed" }, false],
])(
  "offers New subtask only for an open task in progress on its fan-out step: %s",
  async (_, overrides, offered) => {
    const task = aFanOutTask(overrides)
    renderScreen(<CommandPalette open {...handlers} />, {
      route: `/goals?task=${task.id}`,
      seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
    })

    // The actions of the open task are there.
    await screen.findByText("Open console")
    expect(screen.queryByText("New subtask") !== null).toBe(offered)
  },
)

it("opens the form of a new subtask of the open task from New subtask", async () => {
  const user = userEvent.setup({ delay: null })
  const task = aFanOutTask({ step: "plan" })
  renderScreen(<CommandPalette open {...handlers} />, {
    route: `/goals?task=${task.id}`,
    seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
  })

  await user.click(await screen.findByText("New subtask"))

  expect(await screen.findByRole("dialog", { name: "New subtask" })).toBeTruthy()
  expect(handlers.onOpenChange).toHaveBeenCalledWith(false)
})

/**
 * The shell owns `open`, closing the dialog once a pick is made — which is
 * what uncovers the pane underneath. Every other test here only asserts on
 * the dialog's own content, where `open` staying `true` makes no difference;
 * this one needs the close to land, same as the app.
 */
function PaletteOverPane() {
  const [open, setOpen] = useState(true)
  return (
    <>
      <CommandPalette open={open} {...handlers} onOpenChange={setOpen} />
      <DetailPanels />
    </>
  )
}

it("replaces the open goal with a task picked from the palette, and Escape empties the pane rather than reopening the goal", async () => {
  const user = userEvent.setup({ delay: null })
  renderScreen(<PaletteOverPane />, { route: `/goals?goal=${GOAL.id}` })
  await user.type(await screen.findByRole("combobox"), "sessions screen")
  // `screen.getByText("Tasks")` is ambiguous here: the goal panel underneath
  // has its own "Tasks" tab. The cmdk group heading is the one carrying the
  // attribute cmdk itself renders.
  const tasksGroup = await waitFor(() => {
    const heading = [...document.querySelectorAll("[cmdk-group-heading]")].find(
      (el) => el.textContent === "Tasks",
    )
    const found = heading?.closest("[cmdk-group]")
    if (!(found instanceof HTMLElement)) throw new Error("no Tasks cmdk group")
    return found
  })
  await user.click(within(tasksGroup).getByText(TASK.title))

  // One panel in the DOM: the task's. The goal panel it replaced is gone,
  // not stacked under it.
  await waitFor(() =>
    expect(document.querySelectorAll('[data-slot="docked-pane"]')).toHaveLength(1),
  )
  expect(await screen.findByRole("heading", { name: TASK.title })).toBeDefined()

  await user.keyboard("{Escape}")
  // The board, with no panel — not back onto the goal it was opened from.
  await waitFor(() =>
    expect(document.querySelectorAll('[data-slot="docked-pane"]')).toHaveLength(0),
  )
})

it.each([
  ["New session", "New session"],
  ["New task", "New task"],
  ["New goal", "New goal"],
])("opens the New dialog on its kind from %s, over an open goal too", async (row, title) => {
  const user = userEvent.setup({ delay: null })
  renderScreen(
    <NewDialogProvider>
      <CommandPalette open {...handlers} />
    </NewDialogProvider>,
    { route: `/goals?goal=${GOAL.id}` },
  )
  await user.click(await screen.findByText(row))
  expect(await screen.findByRole("dialog", { name: title })).toBeTruthy()
})

it("offers both consoles for the session the screen has open", async () => {
  renderPalette(`/sessions?session=${SESSION.id}`)

  expect(await screen.findByText("Open console")).toBeTruthy()
  expect(screen.getByText("Open web console")).toBeTruthy()
})

it("acts on the goal and the task of a panel carried onto the sessions screen", async () => {
  renderPalette(`/sessions?panel_goal=${GOAL.id}`)

  expect(await screen.findByText("New task in this goal")).toBeTruthy()
})

it("offers both consoles for a task panel carried onto the sessions screen", async () => {
  renderPalette(`/sessions?panel_task=${TASK.id}`)

  expect(await screen.findByText("Open console")).toBeTruthy()
  expect(screen.getByText("Open web console")).toBeTruthy()
})

it("opens the web console on the session of the open task's current column", async () => {
  const task = aTask({ goal_id: GOAL.id, step: "build" })
  const session = aSession({
    goal_id: GOAL.id,
    task_id: task.id,
    task_agent_id: task.agents[0]?.id,
  })
  daemonFetch.mockImplementation((input: Request | string | URL) => {
    const { pathname } = new URL(typeof input === "string" ? input : (input as Request).url)
    const body =
      pathname === `/v1/tasks/${task.id}`
        ? task
        : pathname === "/v1/sessions"
          ? aSessionPage([session])
          : pathname === "/v1/attention"
            ? { items: [], complete: true }
            : []
    return Promise.resolve(jsonResponse(body))
  })
  const user = userEvent.setup({ delay: null })
  const location = renderPalette(`/goals?task=${task.id}`)

  const item = await screen.findByRole("option", { name: /Open web console/ })
  await waitFor(() => expect(item.getAttribute("aria-disabled")).not.toBe("true"))
  await user.click(item)

  await waitFor(() => expect(location.url).toContain(`session=${session.id}`))
  expect(location.url).toContain("tab=terminal")
})

it("opens the web console on the member of a parallel step that asks", async () => {
  const members = ["Lint", "Code", "Security"]
  const ids = members.map((title) => title.toLowerCase())
  const task = aTask({
    goal_id: null,
    step: "checks",
    steps: [aParallelStep(members)],
    members: members.map((title, index) => ({
      id: title.toLowerCase(),
      title,
      status: index === 0 ? "completed" : "running",
      report: null,
    })),
    agents: ids.map((id) => ({ id: `agent-${id}`, step: id, skills: [], model: "codex-acp:o3" })),
  })
  const session = (id: string, asks = false) =>
    aSession({
      id: `session-${id}`,
      goal_id: null,
      task_id: task.id,
      task_agent_id: `agent-${id}`,
      attention_reason: asks ? "waiting_input" : null,
    })
  const opened = async (sessions: SessionDto[]) => {
    daemonFetch.mockImplementation((input: Request | string | URL) => {
      const { pathname } = new URL(typeof input === "string" ? input : (input as Request).url)
      const body =
        pathname === `/v1/tasks/${task.id}`
          ? task
          : pathname === "/v1/sessions"
            ? aSessionPage(sessions)
            : pathname === "/v1/attention"
              ? { items: [], complete: true }
              : []
      return Promise.resolve(jsonResponse(body))
    })
    const location = renderPalette(`/goals?task=${task.id}`)
    const item = await screen.findByRole("option", { name: /Open web console/ })
    await waitFor(() => expect(item.getAttribute("aria-disabled")).not.toBe("true"))
    fireEvent.click(item)
    await waitFor(() => expect(location.url).toContain("tab=terminal"))
    cleanup()
    return new URL(location.url, "http://app").searchParams.get("session")
  }

  expect(await opened([session("security", true), session("code"), session("lint")])).toBe(
    "session-security",
  )
  // With no question open, the first member that runs, in the order of the step.
  expect(await opened([session("security"), session("code"), session("lint")])).toBe("session-code")
})

it("disables the web console of a task with no session in its current column", async () => {
  const task = aTask({ goal_id: GOAL.id, step: "build" })
  daemonFetch.mockImplementation((input: Request | string | URL) => {
    const { pathname } = new URL(typeof input === "string" ? input : (input as Request).url)
    const body =
      pathname === `/v1/tasks/${task.id}`
        ? task
        : pathname === "/v1/sessions"
          ? aSessionPage([aSession({ task_id: task.id, task_agent_id: task.agents[1]?.id })])
          : pathname === "/v1/attention"
            ? { items: [], complete: true }
            : []
    return Promise.resolve(jsonResponse(body))
  })
  renderPalette(`/goals?task=${task.id}`)

  const item = await screen.findByRole("option", { name: /Open web console/ })
  expect(item.getAttribute("aria-disabled")).toBe("true")
})

it("offers no console where no goal, task or session is open", async () => {
  renderPalette()

  await screen.findByText("Actions")
  expect(screen.queryByText("Open console")).toBeNull()
  expect(screen.queryByText("Open web console")).toBeNull()
})

it("keeps the retry out of the way while the daemon is answering", async () => {
  renderPalette()

  await screen.findByText("Actions")
  expect(screen.queryByText("Retry connection")).toBeNull()
})

it("offers the banner's retry while the daemon is unreachable", async () => {
  useStreamStore.setState({ status: "reconnecting" })
  renderPalette()

  expect(await screen.findByText("Retry connection")).toBeTruthy()
})

it("opens the daemon logs and the cheat sheet, which the shell owns", async () => {
  const user = userEvent.setup({ delay: null })
  renderPalette()

  await user.click(await screen.findByText("Open daemon logs"))
  expect(handlers.onOpenLogs).toHaveBeenCalled()

  await user.click(screen.getByText("Keyboard shortcuts"))
  expect(handlers.onOpenShortcuts).toHaveBeenCalled()
})

it("leaves the popup's own height to what is inside it", async () => {
  renderPalette()
  await screen.findByText("Actions")

  // The popup is `height: fit-content` and out of flow, so a percentage height
  // on the box it hugs is a cycle — and WebKit resolves that one to zero, which
  // is how the whole palette came to be clipped away in the Tauri window while
  // its scrim showed. jsdom lays nothing out, so the class is what can be
  // pinned here; the geometry was measured in the WebView. See
  // `@/components/ui/command`.
  const command = document.querySelector('[data-slot="command"]')
  expect(command?.className).not.toMatch(/(^|\s)(h-full|size-full)(\s|$)/)
})

it("opens the repositories screen on a repository from the palette", async () => {
  const user = userEvent.setup({ delay: null })
  const location = renderPalette("/goals")
  await screen.findByText("Actions")

  await user.type(screen.getByRole("combobox"), "ariadne")
  await user.click(await screen.findByText("ariadne"))

  expect(location.url).toBe("/repositories")
})

it("asks the daemon nothing until it is opened", async () => {
  renderScreen(<CommandPalette open={false} {...handlers} />, { route: "/goals" })

  // The attention group reads three lists with no `enabled` of their own; what
  // keeps them from being three requests on every screen is that the dialog
  // unmounts its whole subtree while it is closed. Only the hosts list, which
  // says which hosts the lists would be read from, is asked.
  await Promise.resolve()
  const paths = daemonFetch.mock.calls.map(([input]) => new URL(new Request(input).url).pathname)
  expect(paths.filter((path) => path !== "/v1/hosts")).toEqual([])
})
