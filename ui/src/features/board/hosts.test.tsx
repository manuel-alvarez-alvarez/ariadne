// @vitest-environment jsdom

/**
 * The board across hosts: it merges the tasks of the selected hosts by where
 * each one runs, and names the hosts it does not show. The attention strip
 * answers a remote host's question on that host.
 */

import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react"
import { afterEach, beforeEach, expect, it, vi } from "vitest"
import type { AttentionItemDto } from "@/api"
import { EventStreamProvider } from "@/events/provider"
import { useSettingsStore } from "@/stores/settings"
import { FakeEventSource, stubEventSource } from "@/test/event-source"
import { aFanOutStep, aSessionPage, aTask, aTaskPage } from "@/test/fixtures"
import { errorResponse, jsonResponse, renderScreen } from "@/test/harness"
import { BOX, forgetHosts, LOCAL, stubHosts } from "@/test/hosts"
import { byContent } from "@/test/text-content"
import { AttentionPopover } from "./attention-strip"
import { TasksPage } from "./tasks-page"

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

/** A task of each host, run on the host that lists it. */
const MY_TASK = aTask({
  id: "01JLOCALTASK00000000000000",
  title: "Task on local",
  host_daemon_id: LOCAL_ID,
})
const THEIR_TASK = aTask({
  id: "01JBOXTASK0000000000000000",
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
  useSettingsStore.setState({ taskStatusFilter: "", hostFilter: "" })
})

afterEach(() => {
  forgetHosts()
  useSettingsStore.setState({ hostFilter: "" })
})

it("merges the tasks of every host under All, each row naming its host", async () => {
  stubDaemons({
    local: { ...EMPTY, "/v1/tasks": aTaskPage([MY_TASK]) },
    box: { ...EMPTY, "/v1/tasks": aTaskPage([THEIR_TASK]) },
  })
  renderScreen(<TasksPage />, { route: "/tasks" })

  const theirs = await screen.findByRole("link", { name: new RegExp(THEIR_TASK.title) })
  expect(theirs.getAttribute("href")).toBe(`/tasks?host=box&task=${THEIR_TASK.id}`)
  await screen.findByText(MY_TASK.title)
  expect(rowHosts()).toEqual(["box", "local"])
})

it("shows a parent for a subtask on the picked host", async () => {
  useSettingsStore.setState({ hostFilter: "box" })
  const parent = aTask({
    id: "01JPARENT00000000000000000",
    title: "Parent on local",
    host_daemon_id: LOCAL_ID,
    steps: [aFanOutStep()],
  })
  const part = (id: string, title: string, host_daemon_id: string) =>
    aTask({ id, title, host_daemon_id, parent_id: parent.id, parent_step: "deliver" })
  stubDaemons({
    local: {
      ...EMPTY,
      "/v1/tasks": aTaskPage([
        part("01JPARTNEAR000000000000000", "Part on local", LOCAL_ID),
        part("01JPARTFAR0000000000000000", "Part on box", BOX_ID),
        parent,
        MY_TASK,
      ]),
    },
    box: { ...EMPTY, "/v1/tasks": aTaskPage([THEIR_TASK]) },
  })
  renderScreen(<TasksPage />, { route: "/tasks" })

  // The parent runs on local, and comes with its subtask on box.
  const group = await screen.findByRole("group", { name: "Parent on local: Subtasks" })
  expect(within(group).getByText("Part on box")).toBeTruthy()
  expect(await screen.findByText(THEIR_TASK.title)).toBeTruthy()
  expect(screen.queryByText("Part on local")).toBeNull()
  expect(screen.queryByText(MY_TASK.title)).toBeNull()
})

it("shows under the local pick only the tasks that run on this machine", async () => {
  useSettingsStore.setState({ hostFilter: "local" })
  const FAR_TASK = aTask({
    id: "01JFARTASK0000000000000000",
    title: "Far task of local",
    host_daemon_id: BOX_ID,
  })
  stubDaemons({
    local: { ...EMPTY, "/v1/tasks": aTaskPage([MY_TASK, FAR_TASK]) },
    box: { ...EMPTY, "/v1/tasks": aTaskPage([THEIR_TASK]) },
  })
  renderScreen(<TasksPage />, { route: "/tasks" })

  expect(await screen.findByText(MY_TASK.title)).toBeTruthy()
  expect(screen.queryByText(FAR_TASK.title)).toBeNull()
  expect(screen.queryByText(THEIR_TASK.title)).toBeNull()
})

it("shows work of an unknown host only under All, with the label unknown host", async () => {
  const STRANGER = aTask({
    id: "01JSTRANGER000000000000000",
    title: "Task of a stranger",
    host_daemon_id: "stranger-daemon",
  })
  const UNSTAMPED = aTask({
    id: "01JUNSTAMPED00000000000000",
    title: "Task without a daemon id",
    host_daemon_id: undefined,
  })
  const answers = {
    local: {
      ...EMPTY,
      "/v1/tasks": aTaskPage([MY_TASK, STRANGER, UNSTAMPED]),
    },
    box: { ...EMPTY, "/v1/tasks": aTaskPage([THEIR_TASK]) },
  }
  for (const pick of ["local", "box"]) {
    useSettingsStore.setState({ hostFilter: pick })
    stubDaemons(answers)
    renderScreen(<TasksPage />, { route: "/tasks" })
    await screen.findByText(pick === "local" ? MY_TASK.title : THEIR_TASK.title)
    expect(screen.queryByText(STRANGER.title)).toBeNull()
    expect(screen.queryByText(UNSTAMPED.title)).toBeNull()
    cleanup()
    forgetHosts()
  }

  useSettingsStore.setState({ hostFilter: "" })
  stubDaemons(answers)
  renderScreen(<TasksPage />, { route: "/tasks" })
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
    title: "Loose far task",
    host_daemon_id: BOX_ID,
    execution_context: {
      source_parent: null,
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
      local: { ...EMPTY, "/v1/tasks": aTaskPage([far]) },
      // The worker lists its own copy of the task, under the same id.
      box: { ...EMPTY, "/v1/tasks": aTaskPage([far]) },
    })
    renderScreen(<TasksPage />, { route: "/tasks" })
    if (pick === "local") {
      // It runs on box, so the local pick shows none of it.
      await screen.findByText("No tasks yet")
      expect(titles()).toHaveLength(0)
    } else {
      await waitFor(() => expect(titles()).toHaveLength(1))
      // The row is the source's: its panel opens on the daemon of the source, local.
      expect(screen.getByRole("link", { name: new RegExp(far.title) }).getAttribute("href")).toBe(
        `/tasks?task=${far.id}`,
      )
    }
    cleanup()
    forgetHosts()
  }
})

it("shows only the tasks of the picked host, and names no host on them", async () => {
  useSettingsStore.setState({ hostFilter: "box" })
  stubDaemons({
    local: { ...EMPTY, "/v1/tasks": aTaskPage([MY_TASK]) },
    box: { ...EMPTY, "/v1/tasks": aTaskPage([THEIR_TASK]) },
  })
  renderScreen(<TasksPage />, { route: "/tasks" })

  await screen.findByText(THEIR_TASK.title)
  expect(screen.queryByText(MY_TASK.title)).toBeNull()
  expect(document.querySelectorAll('[data-slot="host-icon"][aria-label]')).toHaveLength(0)
  expect(rowHosts()).toEqual([])
})

it("names each task's host under a saved pick the daemon no longer lists", async () => {
  useSettingsStore.setState({ hostFilter: "gone" })
  stubDaemons({
    local: { ...EMPTY, "/v1/tasks": aTaskPage([MY_TASK]) },
    box: { ...EMPTY, "/v1/tasks": aTaskPage([THEIR_TASK]) },
  })
  renderScreen(<TasksPage />, { route: "/tasks" })

  await screen.findByText(THEIR_TASK.title)
  await screen.findByText(MY_TASK.title)
  expect(rowHosts()).toEqual(["box", "local"])
})

it("keeps the host of the tasks that stay when a named host goes down", async () => {
  stubDaemons({ local: { ...EMPTY, "/v1/tasks": aTaskPage([MY_TASK]) } }, [
    LOCAL,
    { ...BOX, status: "down", error: "connection refused" },
  ])
  renderScreen(<TasksPage />, { route: "/tasks" })

  await screen.findByText(MY_TASK.title)
  await waitFor(() => expect(rowHosts()).toEqual(["local"]))
})

it("names no host on the tasks with only local listed", async () => {
  stubDaemons({ local: { ...EMPTY, "/v1/tasks": aTaskPage([MY_TASK]) } }, [LOCAL])
  renderScreen(<TasksPage />, { route: "/tasks" })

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
    local: { ...EMPTY, "/v1/attention": { items: [STUCK], complete: true } },
    box: EMPTY,
  })
  renderScreen(<AttentionPopover />, { route: "/tasks" })

  fireEvent.click(await screen.findByRole("button", { name: /Needs attention, 1 items/ }))
  const row = (await screen.findByText(STUCK.summary)).closest("li") as HTMLElement
  expect(within(row).getByRole("img", { name: "local" })).toBeTruthy()
})

it("lists the attention rows of every host under one picked host, each naming its host", async () => {
  useSettingsStore.setState({ hostFilter: "box" })
  stubDaemons({
    local: { ...EMPTY, "/v1/attention": { items: [STUCK], complete: true } },
    box: EMPTY,
  })
  renderScreen(<AttentionPopover />, { route: "/tasks" })

  fireEvent.click(await screen.findByRole("button", { name: /Needs attention, 1 items/ }))
  const row = (await screen.findByText(STUCK.summary)).closest("li") as HTMLElement
  expect(within(row).getByRole("img", { name: "local" })).toBeTruthy()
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
    local: EMPTY,
    box: {
      ...EMPTY,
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
    { route: "/tasks" },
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
  stubDaemons({ local: EMPTY }, [LOCAL, { ...BOX, status: "down", error: "connection refused" }])
  renderScreen(<TasksPage />, { route: "/tasks" })

  const line = (await screen.findByText(/^Not shown:/)) as HTMLElement
  expect(within(line).getByTitle("box").querySelector("svg")).toBeTruthy()
  expect(line.textContent).toBe("Not shown:box(connection refused)")
})

it("names the host that still loads while another has answered, over skeleton rows", async () => {
  stubDaemons({
    local: { ...EMPTY, "/v1/tasks": aTaskPage([MY_TASK]) },
    box: { "/v1/sessions": aSessionPage([]) },
  })
  renderScreen(<TasksPage />, { route: "/tasks" })

  await screen.findByText(MY_TASK.title)
  const loading = screen.getByText(/^Still loading:/) as HTMLElement
  expect(within(loading).getByRole("img", { name: "box" })).toBeTruthy()
  expect(screen.getByRole("status", { name: "Loading tasks" })).toBeTruthy()
})

it("names the host whose tasks did not load, local too, and keeps those of the others", async () => {
  stubDaemons({
    local: { ...EMPTY, "/v1/tasks": failing("tasks broke on local") },
    box: { ...EMPTY, "/v1/tasks": aTaskPage([THEIR_TASK]) },
  })
  renderScreen(<TasksPage />, { route: "/tasks" })

  const warning = await screen.findByText(byContent("Could not load tasks on local"))
  const alert = warning.closest("[role=alert]") as HTMLElement
  expect(within(alert).getByText(/tasks broke on local/)).toBeTruthy()
  expect(within(alert).queryByText(/may be outdated/)).toBeNull()
  expect(await screen.findByText(THEIR_TASK.title)).toBeTruthy()
})
