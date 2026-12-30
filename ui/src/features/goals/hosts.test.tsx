// @vitest-environment jsdom

/**
 * The goal screens across hosts: the board merges the selected hosts' goals,
 * a goal's panel opens on its host, the goal dialog reads the host it creates
 * on, and the attention strip answers a remote host's question on that host.
 */

import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, beforeEach, expect, it, vi } from "vitest"
import type { AttentionItemDto } from "@/api"
import { DetailPanels } from "@/components/detail-panels"
import { EventStreamProvider } from "@/events/provider"
import { useSettingsStore } from "@/stores/settings"
import { FakeEventSource, stubEventSource } from "@/test/event-source"
import { aGoal, aSessionPage, aTask, aTaskPage } from "@/test/fixtures"
import { errorResponse, jsonResponse, renderScreen } from "@/test/harness"
import { headerMenuItem } from "@/test/header-menu"
import { BOX, forgetHosts, LOCAL, stubHosts } from "@/test/hosts"
import { byContent, contentOf } from "@/test/text-content"
import { AttentionPopover } from "./attention-strip"
import { GoalsListPage } from "./goals-list-page"

/** The daemon id each host answers with at `/v1/remote-tasks/protocol`. */
const LOCAL_ID = "local-daemon"
const BOX_ID = "box-daemon"
const protocol = (daemon_id: string) => ({ protocol: "remote-tasks-v1", daemon_id })

/** `stubHosts`, with `local` and `box` each answering its own daemon id. */
function stubDaemons(
  answers: Parameters<typeof stubHosts>[0],
  hosts?: Parameters<typeof stubHosts>[1],
) {
  return stubHosts(
    {
      ...answers,
      local: { "/v1/remote-tasks/protocol": protocol(LOCAL_ID), ...answers.local },
      box: { "/v1/remote-tasks/protocol": protocol(BOX_ID), ...answers.box },
    },
    hosts,
  )
}

const MINE = aGoal({ id: "01JLOCALGOAL0000000000000A", title: "Goal on local" })
const THEIRS = aGoal({ id: "01JBOXGOAL000000000000000B", title: "Goal on box" })
/** A task of each goal, run on the goal's own host. */
const MY_TASK = aTask({
  id: "01JLOCALTASK00000000000000",
  goal_id: MINE.id,
  title: "Task on local",
  host_daemon_id: LOCAL_ID,
})
const THEIR_TASK = aTask({
  id: "01JBOXTASK0000000000000000",
  goal_id: THEIRS.id,
  title: "Task on box",
  host_daemon_id: BOX_ID,
})

type ToastOptions = { description: string; action: { label: string; onClick: () => void } }
const toasted = vi.hoisted(() => vi.fn<(title: string, options?: ToastOptions) => void>())
vi.mock("sonner", () => ({ toast: { success: toasted, error: vi.fn(), dismiss: vi.fn() } }))

const opened = vi.hoisted(() => vi.fn())
vi.mock("@tauri-apps/api/core", () => ({ isTauri: () => true, invoke: opened }))

/** What every list the board and its strip read answers when it has nothing. */
const EMPTY = {
  "/v1/tasks": aTaskPage([]),
  "/v1/sessions": aSessionPage([]),
  "/v1/attention": { items: [], complete: true },
}

beforeEach(() => {
  localStorage.clear()
  useSettingsStore.setState({ goalStatusFilter: "", hostFilter: "" })
})

afterEach(() => {
  forgetHosts()
  useSettingsStore.setState({ hostFilter: "" })
})

it("merges the goals of every host under All, each task row naming its host and no goal line", async () => {
  stubDaemons({
    local: { ...EMPTY, "/v1/goals": [MINE], "/v1/tasks": aTaskPage([MY_TASK]) },
    box: { ...EMPTY, "/v1/goals": [THEIRS], "/v1/tasks": aTaskPage([THEIR_TASK]) },
  })
  renderScreen(<GoalsListPage />, { route: "/goals" })

  const theirs = await screen.findByRole("link", { name: THEIRS.title })
  expect(screen.getByRole("link", { name: MINE.title })).toBeTruthy()
  expect(theirs.getAttribute("href")).toBe(`/goals?goal=${THEIRS.id}&host=box`)
  await screen.findByText(MY_TASK.title)
  await screen.findByText(THEIR_TASK.title)
  expect(rowHosts()).toEqual(["box", "local"])
  expect(document.querySelectorAll('[data-goal-line] [data-slot="host-icon"]')).toHaveLength(0)
})

it("reads each goal from its own daemon, and shows under a pick the tasks that run on it", async () => {
  useSettingsStore.setState({ hostFilter: "box" })
  const FAR_TASK = aTask({
    id: "01JFARTASK0000000000000000",
    goal_id: MINE.id,
    title: "Far task of a local goal",
    host_daemon_id: BOX_ID,
  })
  const seen = stubDaemons({
    local: { ...EMPTY, "/v1/goals": [MINE], "/v1/tasks": aTaskPage([MY_TASK, FAR_TASK]) },
    box: { ...EMPTY, "/v1/goals": [THEIRS], "/v1/tasks": aTaskPage([THEIR_TASK]) },
  })
  renderScreen(<GoalsListPage />, { route: "/goals" })

  // The goal lives on local and the task runs on box: both are shown.
  expect(await screen.findByText(FAR_TASK.title)).toBeTruthy()
  expect(screen.getByRole("link", { name: MINE.title })).toBeTruthy()
  expect(screen.getByText(THEIR_TASK.title)).toBeTruthy()
  expect(screen.getByRole("link", { name: THEIRS.title })).toBeTruthy()
  expect(screen.queryByText(MY_TASK.title)).toBeNull()
  expect(
    seen.some(
      (request) => request.origin.includes("127.0.0.1") && request.url.pathname === "/v1/goals",
    ),
  ).toBe(true)
})

it("shows under the local pick only the tasks that run on this machine", async () => {
  useSettingsStore.setState({ hostFilter: "local" })
  const FAR_TASK = aTask({
    id: "01JFARTASK0000000000000000",
    goal_id: MINE.id,
    title: "Far task of a local goal",
    host_daemon_id: BOX_ID,
  })
  stubDaemons({
    local: { ...EMPTY, "/v1/goals": [MINE], "/v1/tasks": aTaskPage([MY_TASK, FAR_TASK]) },
    box: { ...EMPTY, "/v1/goals": [THEIRS], "/v1/tasks": aTaskPage([THEIR_TASK]) },
  })
  renderScreen(<GoalsListPage />, { route: "/goals" })

  expect(await screen.findByText(MY_TASK.title)).toBeTruthy()
  expect(screen.queryByText(FAR_TASK.title)).toBeNull()
  expect(screen.queryByText(THEIR_TASK.title)).toBeNull()
  expect(screen.queryByRole("link", { name: THEIRS.title })).toBeNull()
})

it("shows work of an unknown host only under All, with the label unknown host", async () => {
  const STRANGER = aTask({
    id: "01JSTRANGER000000000000000",
    goal_id: MINE.id,
    title: "Task of a stranger",
    host_daemon_id: "stranger-daemon",
  })
  const UNSTAMPED = aTask({
    id: "01JUNSTAMPED00000000000000",
    goal_id: MINE.id,
    title: "Task without a daemon id",
    host_daemon_id: undefined,
  })
  const answers = {
    local: {
      ...EMPTY,
      "/v1/goals": [MINE],
      "/v1/tasks": aTaskPage([MY_TASK, STRANGER, UNSTAMPED]),
    },
    box: { ...EMPTY, "/v1/goals": [THEIRS], "/v1/tasks": aTaskPage([THEIR_TASK]) },
  }
  for (const pick of ["local", "box"]) {
    useSettingsStore.setState({ hostFilter: pick })
    stubDaemons(answers)
    renderScreen(<GoalsListPage />, { route: "/goals" })
    await screen.findByText(pick === "local" ? MY_TASK.title : THEIR_TASK.title)
    expect(screen.queryByText(STRANGER.title)).toBeNull()
    expect(screen.queryByText(UNSTAMPED.title)).toBeNull()
    cleanup()
    forgetHosts()
  }

  useSettingsStore.setState({ hostFilter: "" })
  stubDaemons(answers)
  renderScreen(<GoalsListPage />, { route: "/goals" })
  const label = async (title: string) =>
    (await screen.findByText(title))
      .closest("[data-task-row]")
      ?.querySelector("[data-column=host]")
      ?.querySelector("[aria-label]")
      ?.getAttribute("aria-label")
  expect(await label(STRANGER.title)).toBe("unknown host")
  expect(await label(UNSTAMPED.title)).toBe("unknown host")
  expect(await label(MY_TASK.title)).toBe("local")
})

it("shows a far task once under every pick, with no worker copy beside its source", async () => {
  const far = aTask({
    id: "01JFARLOOSE000000000000000",
    goal_id: null,
    title: "Loose far task",
    host_daemon_id: BOX_ID,
    execution_context: {
      source_daemon_id: LOCAL_ID,
      execution_owner: BOX_ID,
      workflow: { name: "saved", steps: [] },
      revision: 1,
      authorized: true,
      authorized_revision: 1,
    },
  })
  const titles = () => screen.queryAllByText(far.title)
  for (const pick of ["", "box", "local"]) {
    useSettingsStore.setState({ hostFilter: pick })
    stubDaemons({
      local: { ...EMPTY, "/v1/goals": [], "/v1/tasks": aTaskPage([far]) },
      // The worker lists its own copy of the task, under the same id.
      box: { ...EMPTY, "/v1/goals": [], "/v1/tasks": aTaskPage([far]) },
    })
    renderScreen(<GoalsListPage />, { route: "/goals" })
    if (pick === "local") {
      // It runs on box, so the local pick shows none of it.
      await screen.findByRole("heading", { name: /^Tasks/ })
      await waitFor(() => expect(titles()).toHaveLength(0))
    } else {
      await waitFor(() => expect(titles()).toHaveLength(1))
      // The row is the source's: its panel opens on the goal's daemon, local.
      expect(screen.getByRole("link", { name: new RegExp(far.title) }).getAttribute("href")).toBe(
        `/goals?task=${far.id}`,
      )
    }
    cleanup()
    forgetHosts()
  }
})

it("shows only the picked host's goals and tasks, and names no host on them", async () => {
  useSettingsStore.setState({ hostFilter: "box" })
  stubDaemons({
    local: { ...EMPTY, "/v1/goals": [MINE], "/v1/tasks": aTaskPage([MY_TASK]) },
    box: { ...EMPTY, "/v1/goals": [THEIRS], "/v1/tasks": aTaskPage([THEIR_TASK]) },
  })
  renderScreen(<GoalsListPage />, { route: "/goals" })

  expect(await screen.findByRole("link", { name: THEIRS.title })).toBeTruthy()
  await screen.findByText(THEIR_TASK.title)
  expect(screen.queryByText(MINE.title)).toBeNull()
  expect(screen.queryByText(MY_TASK.title)).toBeNull()
  expect(document.querySelectorAll('[data-slot="host-icon"][aria-label]')).toHaveLength(0)
  expect(rowHosts()).toEqual([])
})

it("names each task's host under a saved pick the daemon no longer lists", async () => {
  useSettingsStore.setState({ hostFilter: "gone" })
  stubDaemons({
    local: { ...EMPTY, "/v1/goals": [MINE], "/v1/tasks": aTaskPage([MY_TASK]) },
    box: { ...EMPTY, "/v1/goals": [THEIRS], "/v1/tasks": aTaskPage([THEIR_TASK]) },
  })
  renderScreen(<GoalsListPage />, { route: "/goals" })

  await screen.findByText(THEIR_TASK.title)
  await screen.findByText(MY_TASK.title)
  expect(rowHosts()).toEqual(["box", "local"])
})

it("keeps the host of the tasks that stay when a named host goes down", async () => {
  stubDaemons({ local: { ...EMPTY, "/v1/goals": [MINE], "/v1/tasks": aTaskPage([MY_TASK]) } }, [
    LOCAL,
    { ...BOX, status: "down", error: "connection refused" },
  ])
  renderScreen(<GoalsListPage />, { route: "/goals" })

  await screen.findByText(MY_TASK.title)
  await waitFor(() => expect(rowHosts()).toEqual(["local"]))
})

it("names no host on the goals or tasks with only local listed", async () => {
  stubDaemons({ local: { ...EMPTY, "/v1/goals": [MINE], "/v1/tasks": aTaskPage([MY_TASK]) } }, [
    LOCAL,
  ])
  renderScreen(<GoalsListPage />, { route: "/goals" })

  await screen.findByText(MY_TASK.title)
  expect(document.querySelectorAll('[data-slot="host-icon"][aria-label]')).toHaveLength(0)
  expect(rowHosts()).toEqual([])
})

const STUCK: AttentionItemDto = {
  id: "recovery:resource:descriptor-limit",
  occurrence: "",
  producer: "recovery",
  reason: "resource",
  summary: "The daemon ran out of file descriptors.",
  required_action: "Free file descriptors, then retry the task.",
  since: "2026-11-17T10:00:00Z",
  affected: [{ kind: "task", id: "01OTHER", label: "another task" }],
  target: { kind: "task", task_id: "01OTHER" },
}

it("names local on a local attention row under All", async () => {
  stubDaemons({
    local: { ...EMPTY, "/v1/goals": [], "/v1/attention": { items: [STUCK], complete: true } },
    box: { ...EMPTY, "/v1/goals": [] },
  })
  renderScreen(<AttentionPopover />, { route: "/goals" })

  fireEvent.click(await screen.findByRole("button", { name: /Needs attention, 1 items/ }))
  const row = (await screen.findByText(STUCK.summary)).closest("li") as HTMLElement
  expect(within(row).getByRole("img", { name: "local" })).toBeTruthy()
})

it("lists the attention rows of every host under one picked host, each naming its host", async () => {
  useSettingsStore.setState({ hostFilter: "box" })
  stubDaemons({
    local: { ...EMPTY, "/v1/goals": [], "/v1/attention": { items: [STUCK], complete: true } },
    box: { ...EMPTY, "/v1/goals": [] },
  })
  renderScreen(<AttentionPopover />, { route: "/goals" })

  fireEvent.click(await screen.findByRole("button", { name: /Needs attention, 1 items/ }))
  const row = (await screen.findByText(STUCK.summary)).closest("li") as HTMLElement
  expect(within(row).getByRole("img", { name: "local" })).toBeTruthy()
})

it("names the goal panel's host, local included, while a named host is listed", async () => {
  stubEventSource()
  stubDaemons({ local: { ...EMPTY, [`/v1/goals/${MINE.id}`]: MINE } })
  renderScreen(<DetailPanels />, { route: `/goals?goal=${MINE.id}` })

  await screen.findByRole("heading", { name: MINE.title })
  await waitFor(() =>
    expect(
      [...document.querySelectorAll('[data-slot="host-icon"][aria-label]')].map((label) =>
        label.getAttribute("aria-label"),
      ),
    ).toEqual(["local"]),
  )
})

it("names no host in the goal panel with only local listed", async () => {
  stubEventSource()
  stubDaemons({ local: { ...EMPTY, [`/v1/goals/${MINE.id}`]: MINE } }, [LOCAL])
  renderScreen(<DetailPanels />, { route: `/goals?goal=${MINE.id}` })

  await screen.findByRole("heading", { name: MINE.title })
  expect(document.querySelectorAll('[data-slot="host-icon"][aria-label]')).toHaveLength(0)
})

it("opens the console of a goal of a named host with its host", async () => {
  const user = userEvent.setup({ delay: null })
  stubEventSource()
  stubDaemons({ box: { ...EMPTY, [`/v1/goals/${THEIRS.id}`]: THEIRS } })
  renderScreen(
    <EventStreamProvider>
      <DetailPanels />
    </EventStreamProvider>,
    { route: `/goals?goal=${THEIRS.id}&host=box` },
  )

  await screen.findByRole("heading", { name: THEIRS.title })
  await user.click(screen.getByRole("button", { name: "Actions" }))
  await user.click(await screen.findByRole("menuitem", { name: "Open console" }))

  await waitFor(() => expect(opened).toHaveBeenCalled())
  expect(opened).toHaveBeenCalledWith("open_console", { id: THEIRS.id, host: "box" })
})

it("opens a goal's panel on the host its link names", async () => {
  const seen = stubDaemons({
    box: { ...EMPTY, [`/v1/goals/${THEIRS.id}`]: THEIRS },
  })
  stubEventSource()
  renderScreen(
    <EventStreamProvider>
      <DetailPanels />
    </EventStreamProvider>,
    { route: `/goals?goal=${THEIRS.id}&host=box` },
  )

  expect(await screen.findByRole("heading", { name: THEIRS.title })).toBeTruthy()
  expect(seen.find((request) => request.url.pathname === `/v1/goals/${THEIRS.id}`)?.origin).toBe(
    "http://box.test:7676",
  )
})

it("shows a question a remote host's stream delivers, and answers it on that host", async () => {
  stubEventSource()
  const question: AttentionItemDto = {
    id: "question:q1",
    occurrence: "q1",
    producer: "agent_request",
    reason: "unknown",
    summary: "Pick a database",
    required_action: "Answer the question",
    since: "2026-11-17T10:00:00Z",
    affected: [{ kind: "session", id: "s-box", label: "orchestrator" }],
    target: { kind: "console", session_id: "s-box" },
  }
  let asked: AttentionItemDto[] = []
  const seen = stubDaemons({
    local: { ...EMPTY, "/v1/goals": [] },
    box: {
      ...EMPTY,
      "/v1/goals": [],
      "/v1/attention": () => jsonResponse({ items: asked, complete: true }),
      "/v1/sessions/s-box/questions": [
        {
          id: "q1",
          session_id: "s-box",
          message: "Which database?",
          schema: {
            type: "object",
            properties: {
              db: {
                type: "string",
                title: "Database",
                oneOf: [
                  { const: "pg", title: "Postgres" },
                  { const: "sqlite", title: "SQLite" },
                ],
              },
            },
          },
          created_at: "2026-11-17T10:00:00Z",
        },
      ],
      "/v1/sessions/s-box/questions/q1/answer": () => new Response(null, { status: 204 }),
    },
  })
  renderScreen(
    <EventStreamProvider>
      <AttentionPopover />
    </EventStreamProvider>,
    { route: "/goals" },
  )
  const box = await waitFor(() => {
    const source = FakeEventSource.instances.find((one) => one.url.startsWith("http://box.test"))
    if (!source) throw new Error("no stream on box yet")
    return source
  })

  asked = [question]
  act(() => {
    box.succeed()
    box.emit("attention_changed", {})
  })

  fireEvent.click(await screen.findByRole("button", { name: /Needs attention, 1 items/ }))
  const card = await screen.findByRole("region", { name: "Agent question" })
  const row = card.closest("li") as HTMLElement
  expect(within(row).getByRole("img", { name: "box" })).toBeTruthy()
  fireEvent.click(within(card).getByRole("button", { name: /Postgres/ }))

  await waitFor(() =>
    expect(seen.some((request) => request.url.pathname.endsWith("/answer"))).toBe(true),
  )
  const answer = seen.find((request) => request.url.pathname.endsWith("/answer"))
  expect(answer?.origin).toBe("http://box.test:7676")
  expect(answer?.method).toBe("POST")
  expect(answer?.url.pathname).toBe("/v1/sessions/s-box/questions/q1/answer")
  expect(JSON.parse(answer?.body ?? "{}")).toEqual({ action: "accept", content: { db: "pg" } })
})

/** The host each task row names, sorted; a row that names none is left out. */
function rowHosts(): string[] {
  return [...document.querySelectorAll("[data-task-row] [data-column=host]")]
    .map((cell) => cell.querySelector("[aria-label]")?.getAttribute("aria-label") ?? "")
    .filter(Boolean)
    .sort()
}

function failing(message: string) {
  return () => errorResponse(500, "internal", message)
}

it("says which listed host is not shown and why", async () => {
  stubDaemons({ local: { ...EMPTY, "/v1/goals": [MINE] } }, [
    LOCAL,
    { ...BOX, status: "down", error: "connection refused" },
  ])
  renderScreen(<GoalsListPage />, { route: "/goals" })

  const line = (await screen.findByText(/^Not shown:/)) as HTMLElement
  expect(within(line).getByTitle("box").querySelector("svg")).toBeTruthy()
  expect(line.textContent).toBe("Not shown:box(connection refused)")
})

it("names the host that still loads while another has answered", async () => {
  stubDaemons({
    local: { ...EMPTY, "/v1/goals": [MINE] },
    box: { "/v1/tasks": aTaskPage([]), "/v1/sessions": aSessionPage([]) },
  })
  renderScreen(<GoalsListPage />, { route: "/goals" })

  await screen.findByRole("link", { name: MINE.title })
  const loading = screen.getByText(/^Still loading:/) as HTMLElement
  expect(within(loading).getByRole("img", { name: "box" })).toBeTruthy()
})

it("says the tasks of a host are not loaded in its goals, and names the host, local too", async () => {
  stubDaemons({
    local: { ...EMPTY, "/v1/goals": [MINE], "/v1/tasks": failing("tasks broke on local") },
    box: { ...EMPTY, "/v1/goals": [THEIRS] },
  })
  renderScreen(<GoalsListPage />, { route: "/goals" })

  const warning = await screen.findByText(byContent("Could not load tasks on local"))
  const alert = warning.closest("[role=alert]") as HTMLElement
  expect(within(alert).getByText(/tasks broke on local/)).toBeTruthy()
  expect(within(alert).queryByText(/may be outdated/)).toBeNull()
  const goal = screen.getByRole("group", { name: `${MINE.title}: Tasks` })
  expect(within(goal).getByText("Tasks are not loaded")).toBeTruthy()
  // Box answers on its own: its reads can land after the error of local.
  const other = await screen.findByRole("group", { name: `${THEIRS.title}: Tasks` })
  expect(await within(other).findByText(/No tasks/)).toBeTruthy()
})

it("says the last read may be outdated only while one is on screen", async () => {
  let broken = false
  stubDaemons(
    {
      local: {
        ...EMPTY,
        "/v1/goals": [MINE],
        "/v1/tasks": () => (broken ? failing("gone")() : jsonResponse([])),
      },
    },
    [LOCAL],
  )
  const { queryClient } = renderScreen(<GoalsListPage />, { route: "/goals" })
  await screen.findByRole("link", { name: MINE.title })
  broken = true
  await act(() => queryClient.invalidateQueries({ queryKey: ["local", "tasks"] }))

  expect(await screen.findByText(byContent("Could not refresh tasks on local"))).toBeTruthy()
  expect(screen.getByText(/may be outdated/)).toBeTruthy()
})

it("keeps the goals and says tasks are not loaded when every host's task read fails", async () => {
  stubDaemons({ local: { ...EMPTY, "/v1/goals": [MINE], "/v1/tasks": failing("tasks broke") } }, [
    LOCAL,
  ])
  renderScreen(<GoalsListPage />, { route: "/goals" })

  expect(await screen.findByText(byContent("Could not load tasks on local"))).toBeTruthy()
  const goal = screen.getByRole("group", { name: `${MINE.title}: Tasks` })
  expect(within(goal).getByText("Tasks are not loaded")).toBeTruthy()
  expect(within(goal).queryByText(/No tasks/)).toBeNull()
})

it("shows the goals as not loaded while every task read is pending", async () => {
  stubDaemons({ local: { "/v1/goals": [MINE], "/v1/sessions": aSessionPage([]) } }, [LOCAL])
  renderScreen(<GoalsListPage />, { route: "/goals" })

  const goal = await screen.findByRole("group", { name: `${MINE.title}: Tasks` })
  expect(within(goal).getByText("Tasks are not loaded")).toBeTruthy()
  expect(within(goal).queryByText(/No tasks/)).toBeNull()
})

it("names the host in the title of a goal that failed to load there", async () => {
  stubEventSource()
  stubDaemons({
    box: { [`/v1/goals/${THEIRS.id}`]: () => errorResponse(500, "internal", "unwell") },
  })
  renderScreen(
    <EventStreamProvider>
      <DetailPanels />
    </EventStreamProvider>,
    { route: `/goals?goal=${THEIRS.id}&host=box` },
  )

  expect(await screen.findByText(byContent("Could not load goal on box"))).toBeTruthy()
})

it("names the host in the toast of a goal action on a named host", async () => {
  const user = userEvent.setup({ delay: null })
  stubEventSource()
  stubDaemons({
    box: {
      ...EMPTY,
      [`/v1/goals/${THEIRS.id}`]: THEIRS,
      [`/v1/goals/${THEIRS.id}/cancel`]: { ...THEIRS, status: "cancelled" },
    },
  })
  renderScreen(
    <EventStreamProvider>
      <DetailPanels />
    </EventStreamProvider>,
    { route: `/goals?goal=${THEIRS.id}&host=box` },
  )

  await user.click(await headerMenuItem("More goal actions", "Cancel goal"))
  const dialog = await screen.findByRole("dialog")
  await user.click(within(dialog).getByRole("button", { name: "Cancel goal" }))

  await waitFor(() => expect(toasted).toHaveBeenCalled())
  expect(contentOf(toasted.mock.calls[0]?.[0])).toBe("Goal cancelled on box")
})

it("keeps skeleton rows below answered goals until every host answers", async () => {
  stubDaemons({
    local: { ...EMPTY, "/v1/goals": [MINE] },
    box: { "/v1/tasks": aTaskPage([]), "/v1/sessions": aSessionPage([]) },
  })
  renderScreen(<GoalsListPage />, { route: "/goals" })
  await screen.findByRole("link", { name: MINE.title })
  expect(screen.getByLabelText("Loading goals")).toBeTruthy()
})
