// @vitest-environment jsdom

/**
 * The task panel on a named host: it reads that host, its actions post there,
 * and the host's own event stream refreshes it.
 */

import { act, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, beforeEach, expect, it, vi } from "vitest"
import { DetailPanels } from "@/components/detail-panels"
import { EventStreamProvider } from "@/events/provider"
import { shortId } from "@/lib/format"
import { useSettingsStore } from "@/stores/settings"
import { FakeEventSource, stubEventSource } from "@/test/event-source"
import { aRepository, aSession, aSessionPage, aStep, aTask } from "@/test/fixtures"
import { errorResponse, renderScreen } from "@/test/harness"
import { headerMenuItem } from "@/test/header-menu"
import { forgetHosts, type SeenRequest, stubHosts } from "@/test/hosts"
import { byContent } from "@/test/text-content"

const BOX = "http://box.test:7676"
const TASK = aTask({ id: "01JBOXTASK000000000000000T", status: "failed" })

const opened = vi.hoisted(() => vi.fn())
vi.mock("@tauri-apps/api/core", () => ({ isTauri: () => true, invoke: opened }))

beforeEach(() => {
  stubEventSource()
  useSettingsStore.setState({ hostFilter: "" })
})
afterEach(() => forgetHosts())

function onBox(seen: SeenRequest[], method: string, path: string) {
  return seen.filter(
    (request) =>
      request.origin === BOX && request.method === method && request.url.pathname === path,
  )
}

it("reads the task of a named host and refreshes it on that host's stream", async () => {
  const seen = stubHosts({
    box: {
      [`/v1/tasks/${TASK.id}`]: TASK,
      "/v1/sessions": aSessionPage([]),
      [`/v1/tasks/${TASK.id}/transitions`]: [],
    },
  })
  renderScreen(
    <EventStreamProvider>
      <DetailPanels />
    </EventStreamProvider>,
    { route: `/tasks?task=${TASK.id}&host=box` },
  )
  expect(await screen.findByRole("heading", { name: TASK.title })).toBeTruthy()
  expect(onBox(seen, "GET", `/v1/tasks/${TASK.id}`)).toHaveLength(1)
  expect(
    seen.filter(
      (request) => request.url.pathname === `/v1/tasks/${TASK.id}` && request.origin !== BOX,
    ),
  ).toEqual([])

  // A rename the box writes is shown when the box's own stream says so.
  const stream = FakeEventSource.instances.find((one) => one.url.startsWith(BOX))
  if (!stream) throw new Error("no stream on box")
  act(() => {
    stream.succeed()
    stream.emit("task_updated", { task: { ...TASK, title: "Renamed on box" }, transition: null })
  })
  expect(await screen.findByRole("heading", { name: "Renamed on box" })).toBeTruthy()
})

it("names the host of the task panel under any pick while a named host is listed", async () => {
  useSettingsStore.setState({ hostFilter: "box" })
  stubHosts({
    box: {
      [`/v1/tasks/${TASK.id}`]: TASK,
      "/v1/sessions": aSessionPage([]),
      [`/v1/tasks/${TASK.id}/transitions`]: [],
    },
  })
  renderScreen(
    <EventStreamProvider>
      <DetailPanels />
    </EventStreamProvider>,
    { route: `/tasks?task=${TASK.id}&host=box` },
  )

  await screen.findByRole("heading", { name: TASK.title })
  await waitFor(() =>
    expect(
      [...document.querySelectorAll('[data-slot="host-icon"][aria-label]')].map((label) =>
        label.getAttribute("aria-label"),
      ),
    ).toEqual(["box"]),
  )
})

it("retries a failed task on the host the panel is open on", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = stubHosts({
    box: {
      [`/v1/tasks/${TASK.id}`]: TASK,
      "/v1/sessions": aSessionPage([]),
      [`/v1/tasks/${TASK.id}/transitions`]: [],
      [`/v1/tasks/${TASK.id}/retry`]: { ...TASK, status: "ready" },
    },
  })
  renderScreen(
    <EventStreamProvider>
      <DetailPanels />
    </EventStreamProvider>,
    { route: `/tasks?task=${TASK.id}&host=box` },
  )

  await user.click(await screen.findByRole("button", { name: "More task actions" }))
  await user.click(await screen.findByRole("menuitem", { name: "Retry task" }))

  await waitFor(() => expect(onBox(seen, "POST", `/v1/tasks/${TASK.id}/retry`)).toHaveLength(1))
  expect(seen.some((request) => request.method === "POST" && request.origin !== BOX)).toBe(false)
})

it("names the host in the title of a task that failed to load there", async () => {
  stubHosts({
    box: { [`/v1/tasks/${TASK.id}`]: () => errorResponse(500, "internal", "box is unwell") },
  })
  renderScreen(
    <EventStreamProvider>
      <DetailPanels />
    </EventStreamProvider>,
    { route: `/tasks?task=${TASK.id}&host=box` },
  )

  expect(await screen.findByText(byContent(`Could not load task ${TASK.id} on box`))).toBeTruthy()
})

it("opens a dependency of a task of a named host on that host", async () => {
  const dependency = aTask({ id: "01JBOXTASK000000000000000D", title: "Lay it" })
  stubHosts({
    box: {
      [`/v1/tasks/${TASK.id}`]: { ...TASK, status: "pending", depends_on: [dependency.id] },
      [`/v1/tasks/${dependency.id}`]: dependency,
      "/v1/sessions": aSessionPage([]),
      [`/v1/tasks/${TASK.id}/transitions`]: [],
    },
  })
  renderScreen(
    <EventStreamProvider>
      <DetailPanels />
    </EventStreamProvider>,
    { route: `/tasks?task=${TASK.id}&host=box` },
  )

  await screen.findAllByRole("link", { name: dependency.title })
  const hrefs = screen
    .getAllByRole("link", { name: dependency.title })
    .map((link) => link.getAttribute("href"))
  expect(new Set(hrefs)).toEqual(new Set([`/tasks?task=${dependency.id}&host=box`]))
})

it("opens the parent of a worker's subtask on the host that dispatched it", async () => {
  const user = userEvent.setup({ delay: null })
  const parent = aTask({ id: "01JSOURCETASK0000000000000", title: "Ship the widget" })
  const remote = aTask({
    ...TASK,
    parent_id: parent.id,
    parent_step: "deliver",
    execution_context: {
      source_parent: null,
      source_daemon_id: "source-id",
      execution_owner: "worker-id",
      workflow: { name: "saved", steps: [] },
      revision: 1,
      authorized: true,
      authorized_revision: 1,
    },
  })
  stubHosts({
    local: {
      "/v1/remote-tasks/protocol": { protocol: "remote-tasks-v1", daemon_id: "source-id" },
      [`/v1/tasks/${parent.id}`]: parent,
    },
    box: {
      [`/v1/tasks/${TASK.id}`]: remote,
      "/v1/remote-tasks/protocol": { protocol: "remote-tasks-v1", daemon_id: "worker-id" },
      "/v1/sessions": aSessionPage([]),
    },
  })
  const { location } = renderScreen(<DetailPanels />, { route: `/tasks?task=${TASK.id}&host=box` })
  await user.click(await screen.findByRole("button", { name: "Ship the widget" }))
  expect(location.url).toBe(`/tasks?task=${parent.id}`)
})

it("opens the console on the host of the task", async () => {
  const user = userEvent.setup({ delay: null })
  const task = aTask({ ...TASK, status: "in_progress", step: "build" })
  stubHosts({ box: { [`/v1/tasks/${task.id}`]: task, "/v1/sessions": aSessionPage([]) } })
  renderScreen(<DetailPanels />, { route: `/tasks?task=${task.id}&host=box` })

  await user.click(await headerMenuItem("More task actions", "Open console"))
  expect(opened).toHaveBeenCalledWith("open_console", { id: task.id, host: "box" })
})

it("edits a worker draft using its saved workflow", async () => {
  const user = userEvent.setup({ delay: null })
  const remote = aTask({
    ...TASK,
    status: "pending",
    execution_context: {
      source_parent: null,
      source_daemon_id: "source-id",
      execution_owner: "worker-id",
      workflow: {
        name: "saved",
        steps: [
          aStep({ id: "build", title: "Saved build", description: "", skills: [], ranks: [] }),
        ],
      },
      revision: 1,
      authorized: false,
      authorized_revision: null,
    },
  })
  stubHosts({
    box: {
      [`/v1/tasks/${TASK.id}`]: remote,
      "/v1/repositories": [aRepository({ id: remote.repo_id, path: "/worker/repo" })],
      "/v1/sessions": aSessionPage([]),
    },
  })
  renderScreen(<DetailPanels />, { route: `/tasks?task=${TASK.id}&host=box` })
  await user.click(await screen.findByRole("button", { name: "More task actions" }))
  await user.click(await screen.findByRole("menuitem", { name: "Edit task" }))
  expect(await screen.findByRole("dialog", { name: "Edit task" })).toBeTruthy()
  expect(screen.getAllByText("Saved build").length).toBeGreaterThan(0)
  expect(await screen.findByText("/worker/repo")).toBeTruthy()
  expect(screen.getByRole("combobox", { name: "Repository" }).hasAttribute("disabled")).toBe(true)
})

it("labels a named source task with the client's worker alias", async () => {
  const remote = aTask({
    ...TASK,
    host: "gpu",
    execution_context: {
      source_parent: null,
      source_daemon_id: "source-id",
      execution_owner: "worker-id",
      workflow: { name: "saved", steps: [] },
      revision: 1,
      authorized: true,
      authorized_revision: 1,
    },
  })
  stubHosts({
    local: { "/v1/remote-tasks/protocol": { protocol: "remote-tasks-v1", daemon_id: "worker-id" } },
    box: {
      [`/v1/tasks/${TASK.id}`]: remote,
      "/v1/remote-tasks/protocol": { protocol: "remote-tasks-v1", daemon_id: "source-id" },
      "/v1/sessions": aSessionPage([]),
    },
  })
  renderScreen(<DetailPanels />, { route: `/tasks?task=${TASK.id}&host=box` })
  expect(await screen.findByRole("img", { name: "local" })).toBeTruthy()
  expect(screen.queryByText("gpu")).toBeNull()
})

/** A far task of `local`, with a live session and an ended one, as its source lists them. */
function farTask() {
  const far = aTask({ id: "01JFARTASK0000000000000000", host: "box" })
  const session = (id: string, status: "running" | "exited") =>
    aSession({
      id: `far~${far.id}~${id}`,
      task_id: far.id,
      host: "box",
      status,
      ended_at: status === "exited" ? "2026-11-29T10:15:30Z" : null,
    })
  return {
    far,
    ended: session("01JFARSESS00000000000ENDED", "exited"),
    live: session("01JFARSESS00000000000LIVE0", "running"),
  }
}

/** Open the Sessions tab of the far task, and the session `open` picks. */
async function openFarSession(open: "live" | "ended") {
  const user = userEvent.setup({ delay: null })
  const { far, ended, live } = farTask()
  const seen = stubHosts({
    local: {
      [`/v1/tasks/${far.id}`]: far,
      "/v1/sessions": aSessionPage([ended, live]),
      [`/v1/sessions/${ended.id}`]: ended,
      [`/v1/sessions/${live.id}`]: live,
      [`/v1/tasks/${far.id}/transitions`]: [],
    },
  })
  const { location } = renderScreen(<DetailPanels />, { route: `/tasks?task=${far.id}` })
  await user.click(await screen.findByRole("tab", { name: /Sessions/ }))
  expect(await screen.findByText(shortId(live.id))).toBeTruthy()
  expect(screen.getByText(shortId(ended.id))).toBeTruthy()
  const picked = open === "live" ? live : ended
  await user.click(screen.getByText(shortId(picked.id)))

  await waitFor(() =>
    expect(new URLSearchParams(location.url.split("?")[1]).get("session")).toBe(picked.id),
  )
  await waitFor(() =>
    expect(
      seen.some(
        (request) => request.origin !== BOX && request.url.pathname === `/v1/sessions/${picked.id}`,
      ),
    ).toBe(true),
  )
  expect(screen.queryByText("Not a session of this task")).toBeNull()
}

it("lists the sessions of a far task, ended ones too, and opens a live one on its source", async () => {
  await openFarSession("live")
})

it("opens an ended session of a far task on its source", async () => {
  await openFarSession("ended")
})
