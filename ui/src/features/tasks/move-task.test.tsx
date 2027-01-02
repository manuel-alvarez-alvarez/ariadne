// @vitest-environment jsdom

/**
 * "Move to host": the menu of the card, the row and the panel, the host picker
 * it opens, and the `POST /v1/tasks/{id}/move` it sends. The daemon route is
 * answered by the stub, to the contract of the ticket.
 */

import { act, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, expect, it, vi } from "vitest"

import { qk, rememberHosts, type TaskDto, taskRow } from "@/api"
import { dispatchDomainEvent } from "@/events/dispatch"
import { aFanOutStep, aTask, aTaskList, aTaskPage } from "@/test/fixtures"
import { errorResponse, jsonResponse, renderScreen } from "@/test/harness"
import { BOX, forgetHosts, heldBox, LOCAL, loadedBox, stubHosts } from "@/test/hosts"
import { taskListQueryOptions } from "./queries"
import { TaskCard } from "./task-card"
import { TaskPanel } from "./task-panel"
import { TaskRow } from "./task-row"
import { TaskSubtasks } from "./task-subtasks"

const DOWN = { ...loadedBox(), name: "attic", status: "down" as const }
const HOSTS = [LOCAL, loadedBox(), DOWN]
const PENDING = aTask({ status: "pending" })
const MOVE = `/v1/tasks/${PENDING.id}/move`

afterEach(() => forgetHosts())

function user() {
  return userEvent.setup({ delay: null })
}

function surface(name: string, task: TaskDto) {
  if (name === "card") return <TaskCard host="local" task={taskRow(task)} steps={[]} />
  if (name === "row") return <TaskRow host="local" task={taskRow(task)} steps={[]} />
  return <TaskPanel host="local" taskId={task.id} onClose={() => {}} />
}

function show(name: string, task: TaskDto = PENDING) {
  return renderScreen(surface(name, task), {
    seed: (client) => {
      client.setQueryData(qk.tasks.detail("local", task.id), task)
      client.setQueryData(qk.hosts.list(), HOSTS)
    },
  })
}

async function openMenu() {
  await user().click(screen.getByRole("button", { name: "More task actions" }))
  return screen.findByRole("menuitem", { name: "Move to host" })
}

async function openPicker() {
  await user().click(await openMenu())
  return screen.findByRole("dialog", { name: "Move to host" })
}

async function pick(dialog: HTMLElement, name: RegExp) {
  await user().click(within(dialog).getByRole("combobox", { name: "Host" }))
  await user().click(await screen.findByRole("option", { name }))
}

function confirm(dialog: HTMLElement) {
  return user().click(within(dialog).getByRole("button", { name: "Move" }))
}

it.each(["card", "row"])("keeps the %s one tab stop beside its menu", (name) => {
  stubHosts({}, HOSTS)
  show(name)
  expect(screen.getByRole("button", { name: "More task actions" }).getAttribute("tabindex")).toBe(
    "-1",
  )
})

it.each(["card", "row", "panel"])("offers Move to host on the task %s", async (name) => {
  stubHosts({}, HOSTS)
  show(name)
  expect((await openMenu()).getAttribute("aria-disabled")).not.toBe("true")
})

it.each(["card", "row", "panel"])(
  "offers edit and cancel in the menu on the task %s",
  async (name) => {
    stubHosts({}, HOSTS)
    show(name)
    await openMenu()
    expect(screen.getByRole("menuitem", { name: "Edit task" })).toBeTruthy()
    expect(screen.getByRole("menuitem", { name: "Cancel task" })).toBeTruthy()
    expect(screen.queryByRole("menuitem", { name: "Retry task" })).toBeNull()
    expect(screen.queryByRole("button", { name: "Edit task" })).toBeNull()
    expect(screen.queryByRole("button", { name: "Cancel task" })).toBeNull()
  },
)

it("closes the panel on Escape from the focus tooltip of its first button", async () => {
  stubHosts({}, HOSTS)
  const task = aTask({ status: "finished" })
  const onClose = vi.fn()
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={onClose} />, {
    seed: (client) => client.setQueryData(qk.tasks.detail("local", task.id), task),
  })
  const button = screen.getByRole("button", { name: "More task actions" })
  await waitFor(() => expect(document.activeElement).toBe(button))
  await waitFor(() =>
    expect(document.querySelector('[data-slot="tooltip-content"]')).not.toBeNull(),
  )
  await user().keyboard("{Escape}")
  expect(onClose).toHaveBeenCalledTimes(1)
})

it("keeps the panel open on Escape in its open menu", async () => {
  stubHosts({}, HOSTS)
  const onClose = vi.fn()
  renderScreen(<TaskPanel host="local" taskId={PENDING.id} onClose={onClose} />, {
    seed: (client) => client.setQueryData(qk.tasks.detail("local", PENDING.id), PENDING),
  })
  await openMenu()
  await user().keyboard("{Escape}")
  await waitFor(() => expect(screen.queryByRole("menu")).toBeNull())
  expect(onClose).not.toHaveBeenCalled()
})

const STAFFED = PENDING.agents.map((agent) => ({ ...agent, session_id: "01JSESSION" }))

it.each([
  ["a pending task", { status: "pending" }, true],
  ["a ready task", { status: "ready" }, true],
  ["a failed task", { status: "failed" }, true],
  ["a task in progress", { status: "in_progress" }, false],
  ["a finished task", { status: "finished" }, false],
  ["a cancelled task", { status: "cancelled" }, false],
  ["a pending task with a running agent", { status: "pending", agents: STAFFED }, false],
  ["a failed task with a running agent", { status: "failed", agents: STAFFED }, false],
] as [string, Partial<TaskDto>, boolean][])("enables the item for %s: %#", async (_, task, on) => {
  stubHosts({}, HOSTS)
  show("card", aTask(task))
  expect((await openMenu()).getAttribute("aria-disabled") === "true").toBe(!on)
})

it("opens a picker of the ready hosts with their pressure dots, Automatic first", async () => {
  stubHosts({}, HOSTS)
  show("card")
  const dialog = await openPicker()
  const trigger = within(dialog).getByRole("combobox", { name: "Host" })
  expect(trigger.textContent).toContain("Automatic")
  await user().click(trigger)
  const options = await screen.findAllByRole("option")
  expect(options).toHaveLength(3)
  expect(options[0]?.textContent).toContain("Automatic")
  expect(options[1]?.textContent).toContain("local")
  expect(options[2]?.textContent).toContain("box")
  expect(within(options[2] as HTMLElement).getByRole("img", { name: /^Load / })).toBeTruthy()
})

it("shows the load of each host and that one is held in the picker, and only the name once picked", async () => {
  const hosts = [LOCAL, heldBox()]
  stubHosts({}, hosts)
  renderScreen(surface("card", PENDING), {
    seed: (client) => client.setQueryData(qk.hosts.list(), hosts),
  })
  const dialog = await openPicker()
  const trigger = within(dialog).getByRole("combobox", { name: "Host" })
  await user().click(trigger)
  const box = await screen.findByRole("option", { name: /box/ })
  expect(within(box).getByRole("img", { name: "Load over limit" })).toBeTruthy()
  expect(within(box).getByText("Held")).toBeTruthy()
  expect(within(box).getByText("CPU 40% · Mem 92% · Disk 120 GB free")).toBeTruthy()
  expect(within(box).getByText("New work waits: memory 92 %")).toBeTruthy()

  await user().click(box)
  await waitFor(() =>
    expect(trigger.querySelector("[data-slot=select-value]")?.textContent).toBe("box"),
  )
})

it("offers a ready host the daemon reaches through a socket, and posts it", async () => {
  const lab = { ...loadedBox(), name: "lab", kind: "ssh" as const, endpoint: "/tmp/lab.sock" }
  const seen = stubHosts({ local: { [MOVE]: PENDING } }, [LOCAL, lab])
  renderScreen(surface("card", PENDING), {
    seed: (client) => client.setQueryData(qk.hosts.list(), [LOCAL, lab]),
  })
  const dialog = await openPicker()
  await user().click(within(dialog).getByRole("combobox", { name: "Host" }))
  const option = await screen.findByRole("option", { name: /lab/ })
  expect(option.getAttribute("aria-disabled")).not.toBe("true")
  await user().click(option)
  await confirm(dialog)
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
  const posts = seen.filter((request) => request.method === "POST")
  expect(posts.map((request) => JSON.parse(request.body))).toEqual([{ host: "lab" }])
})

it.each([
  ["no host for Automatic", null, {}],
  ["the name of a picked host", /box/, { host: "box" }],
] as const)("posts %s to the move route", async (_, option, body) => {
  const seen = stubHosts({ local: { [MOVE]: PENDING } }, HOSTS)
  show("card")
  const dialog = await openPicker()
  if (option) await pick(dialog, option)
  expect(seen.filter((request) => request.method === "POST")).toEqual([])
  await confirm(dialog)
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
  const posts = seen.filter((request) => request.method === "POST")
  expect(posts.map((request) => request.url.pathname)).toEqual([MOVE])
  expect(JSON.parse(posts[0]?.body ?? "")).toEqual(body)
})

it.each([
  [400, "unknown host box"],
  [409, "the task has a running agent"],
])("shows the reason of a %i refusal and leaves the task as it was", async (status, reason) => {
  stubHosts({ local: { [MOVE]: () => errorResponse(status, "refused", reason) } }, HOSTS)
  const { queryClient } = show("panel")
  const dialog = await openPicker()
  await pick(dialog, /box/)
  await confirm(dialog)
  expect(await within(dialog).findByText(new RegExp(reason))).toBeTruthy()
  expect(queryClient.getQueryData(qk.tasks.detail("local", PENDING.id))).toEqual(PENDING)
})

it("shows the new host from the event stream after a move", async () => {
  const parent = aTask({ id: "parent", steps: [aFanOutStep()] })
  const pending: TaskDto = { ...PENDING, parent_id: parent.id }
  let task = pending
  stubHosts(
    { local: { [MOVE]: PENDING, "/v1/tasks": () => jsonResponse(aTaskPage([task])) } },
    HOSTS,
  )
  const options = taskListQueryOptions("local", { parent: parent.id })
  const { queryClient } = renderScreen(<TaskSubtasks host="local" task={parent} steps={[]} />, {
    seed: (client) => {
      client.setQueryData(options.queryKey, aTaskList(aTaskPage([pending])))
      client.setQueryData(qk.hosts.list(), HOSTS)
    },
  })
  const dialog = await openPicker()
  await pick(dialog, /box/)
  await confirm(dialog)
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
  expect(screen.queryByRole("img", { name: "box" })).toBeNull()

  task = { ...pending, host: "box" }
  act(() =>
    dispatchDomainEvent(queryClient, "local", {
      event: "task_updated",
      data: { task, transition: null },
    }),
  )
  expect(await screen.findByRole("img", { name: "box" })).toBeTruthy()
})

/** The hosts of the daemon on `box`: itself, one it names `gpu`, and one that is down. */
const GPU = { ...loadedBox(), name: "gpu" }
const BOX_HOSTS = [LOCAL, GPU, DOWN]

function showOnBox() {
  rememberHosts(HOSTS)
  return renderScreen(<TaskCard host="box" task={taskRow(PENDING)} steps={[]} />, {
    seed: (client) => client.setQueryData(qk.hosts.list(), HOSTS),
  })
}

async function openOptions(dialog: HTMLElement) {
  await user().click(await within(dialog).findByRole("combobox", { name: "Host" }))
  return screen.findAllByRole("option")
}

it("offers a task of a named host the ready hosts of that daemon, with their pressure dots", async () => {
  stubHosts({ box: { "/v1/hosts": BOX_HOSTS } }, HOSTS)
  showOnBox()
  const options = await openOptions(await openPicker())
  expect(options).toHaveLength(3)
  expect(options[0]?.textContent).toContain("Automatic")
  expect(options[1]?.textContent).toContain("local")
  expect(options[2]?.textContent).toContain("gpu")
  expect(within(options[2] as HTMLElement).getByRole("img", { name: /^Load / })).toBeTruthy()
})

it("posts a picked host of a named host's daemon to that daemon", async () => {
  const seen = stubHosts({ box: { "/v1/hosts": BOX_HOSTS, [MOVE]: PENDING } }, HOSTS)
  showOnBox()
  const dialog = await openPicker()
  await openOptions(dialog)
  await user().click(screen.getByRole("option", { name: /gpu/ }))
  await confirm(dialog)
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
  const posts = seen.filter((request) => request.method === "POST")
  expect(posts.map((request) => [request.origin, request.body])).toEqual([
    [new URL(BOX.endpoint ?? "").origin, '{"host":"gpu"}'],
  ])
})

it.each([
  ["card", TaskCard],
  ["row", TaskRow],
] as const)("retries from a %s on the task daemon", async (_name, Surface) => {
  const task = { ...PENDING, status: "failed" as const }
  const route = `/v1/tasks/${task.id}/retry`
  const seen = stubHosts({ box: { [route]: { ...task, status: "ready" } } }, HOSTS)
  rememberHosts(HOSTS)
  const { location } = renderScreen(<Surface host="box" task={taskRow(task)} steps={[]} />, {
    route: "/tasks",
  })

  await openMenu()
  await user().click(screen.getByRole("menuitem", { name: "Retry task" }))
  await waitFor(() =>
    expect(
      seen.filter((request) => request.method === "POST").map((request) => request.origin),
    ).toEqual([new URL(BOX.endpoint ?? "").origin]),
  )
  expect(location.url).toBe("/tasks")
})

it("follows host_updated of a named host in its open picker", async () => {
  stubHosts({ box: { "/v1/hosts": BOX_HOSTS } }, HOSTS)
  const { queryClient } = showOnBox()
  const dialog = await openPicker()
  await within(dialog).findByRole("combobox", { name: "Host" })
  act(() =>
    dispatchDomainEvent(queryClient, "box", {
      event: "host_updated",
      data: { ...DOWN, status: "ready" },
    }),
  )
  expect(await openOptions(dialog)).toHaveLength(4)
})

it("drops a host of a named host from its open picker on host_deleted", async () => {
  stubHosts({ box: { "/v1/hosts": BOX_HOSTS } }, HOSTS)
  const { queryClient } = showOnBox()
  const dialog = await openPicker()
  await within(dialog).findByRole("combobox", { name: "Host" })
  act(() => dispatchDomainEvent(queryClient, "box", { event: "host_deleted", data: GPU }))
  expect(await openOptions(dialog)).toHaveLength(2)
})

it("says a failed read of a named host's hosts, and reads them again on Retry", async () => {
  let fails = true
  stubHosts(
    {
      box: {
        "/v1/hosts": () =>
          fails ? errorResponse(400, "refused", "no host list") : jsonResponse(BOX_HOSTS),
      },
    },
    HOSTS,
  )
  showOnBox()
  const dialog = await openPicker()
  expect(await within(dialog).findByText(/no host list/)).toBeTruthy()
  // The description and the warning each draw the daemon's host as its label.
  expect(dialog.querySelectorAll("[data-host-color]").length).toBeGreaterThanOrEqual(3)
  fails = false
  await user().click(within(dialog).getByRole("button", { name: "Retry" }))
  await waitFor(() => expect(within(dialog).queryByText(/no host list/)).toBeNull())
  expect(await openOptions(dialog)).toHaveLength(3)
})
