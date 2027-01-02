// @vitest-environment jsdom
import { screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { beforeEach, expect, it } from "vitest"
import { qk } from "@/api"
import { TaskBoard } from "@/features/board/task-board"
import { stubEventSource } from "@/test/event-source"
import { aFanOutStep, aSession, aTask, aTaskList, aTaskPage } from "@/test/fixtures"
import { daemonFetch, jsonResponse, renderScreen } from "@/test/harness"
import { DetailPanels } from "./detail-panels"

const parent = aTask({
  id: "t0",
  title: "Focus parent",
  step: "deliver",
  steps: [aFanOutStep()],
  subtasks: [{ step: "deliver", all: 1, done: 0, failed: 0 }],
})
const task = aTask({
  id: "t1",
  title: "Focus task",
  parent_id: parent.id,
  parent_step: "deliver",
})
const session = aSession({ id: "s1" })

beforeEach(() => {
  stubEventSource()
  daemonFetch.mockImplementation((input) => {
    const request = input instanceof Request ? input : new Request(String(input))
    const path = new URL(request.url).pathname
    if (request.method === "POST") {
      const row = path.includes("/t0/") ? parent : task
      return Promise.resolve(
        jsonResponse({ ...row, status: path.endsWith("/retry") ? "ready" : "cancelled" }),
      )
    }
    if (path === "/v1/tasks/t0") return Promise.resolve(jsonResponse(parent))
    if (path === "/v1/tasks/t1") return Promise.resolve(jsonResponse(task))
    if (path === "/v1/tasks") return Promise.resolve(jsonResponse(aTaskPage([task])))
    return new Promise(() => {})
  })
})

function mount(route: string, status = task.status) {
  return renderScreen(
    <>
      <TaskBoard hosts={["local"]} />
      <DetailPanels />
    </>,
    {
      route,
      seed: (client) => {
        client.setQueryData(qk.tasks.detail("local", parent.id), parent)
        client.setQueryData(qk.tasks.detail("local", task.id), { ...task, status })
        client.setQueryData(qk.tasks.list("local", {}), aTaskList(aTaskPage([parent, task])))
        client.setQueryData(
          qk.tasks.list("local", { parent: parent.id }),
          aTaskList(aTaskPage([task])),
        )
        client.setQueryData(qk.sessions.detail("local", session.id), session)
        client.setQueryData(qk.tasks.tree("local", task.id), {
          base_sha: "b".repeat(40),
          head_sha: "a".repeat(40),
          entries: [{ path: "a.txt", kind: "file", change: "modified" }],
        })
        client.setQueryData(
          qk.tasks.diff("local", task.id, "a.txt"),
          "diff --git a/a.txt b/a.txt\n--- a/a.txt\n+++ b/a.txt\n@@ -1 +1 @@\n-old\n+new\n",
        )
      },
    },
  )
}

async function expectPaneFocus() {
  await waitFor(() =>
    expect(
      document.querySelector('[data-slot="docked-pane"]')?.contains(document.activeElement),
    ).toBe(true),
  )
}

it("keeps focus in the task pane after opening a subtask from the panel of its parent", async () => {
  mount("/tasks")
  const user = userEvent.setup({ delay: null })
  await user.click(screen.getByRole("link", { name: new RegExp(parent.title) }))
  const pane = await screen.findByRole("region", { name: parent.title })
  await user.click(within(pane).getByRole("tab", { name: "Subtasks" }))
  await user.click(await within(pane).findByRole("link", { name: new RegExp(task.title) }))
  await screen.findByRole("heading", { name: task.title })
  await expectPaneFocus()
})

it("keeps focus in the pane after confirming Cancel task", async () => {
  mount("/tasks?task=t1", "in_progress")
  const user = userEvent.setup({ delay: null })
  await user.click(
    within(screen.getByRole("region", { name: task.title })).getByRole("button", {
      name: "More task actions",
    }),
  )
  await user.click(await screen.findByRole("menuitem", { name: "Cancel task" }))
  const dialog = await screen.findByRole("dialog")
  await waitFor(() => expect(dialog.contains(document.activeElement)).toBe(true))
  await user.click(within(dialog).getByRole("button", { name: "Cancel task" }))
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
  await expectPaneFocus()
})

it("keeps focus in the pane after selecting Retry task", async () => {
  mount("/tasks?task=t1", "failed")
  const user = userEvent.setup({ delay: null })
  await user.click(
    within(screen.getByRole("region", { name: task.title })).getByRole("button", {
      name: "More task actions",
    }),
  )
  await user.click(await screen.findByRole("menuitem", { name: "Retry task" }))
  await waitFor(() => expect(screen.queryByRole("menu")).toBeNull())
  await expectPaneFocus()
})

it.each([
  ["console", "/tasks?session=s1"],
  ["diff", "/tasks?task=t1&tab=diff"],
])("keeps focus in the pane after collapsing the %s", async (name, route) => {
  mount(route)
  const user = userEvent.setup({ delay: null })
  await user.click(await screen.findByRole("button", { name: `Expand the ${name}` }))
  await user.click(
    await screen.findByRole("button", { name: `Collapse the ${name} back into the panel` }),
  )
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
  await expectPaneFocus()
})

it("keeps focus in the pane across an expand and a collapse", async () => {
  mount("/tasks?task=t1")
  const user = userEvent.setup({ delay: null })
  await user.click(await screen.findByRole("button", { name: "Expand the panel" }))
  await expectPaneFocus()
  await user.click(screen.getByRole("button", { name: "Collapse the panel" }))
  await expectPaneFocus()
})

it("returns focus to the board opener after closing an expanded pane", async () => {
  mount("/tasks")
  const user = userEvent.setup({ delay: null })
  const opener = screen.getByRole("link", { name: new RegExp(parent.title) })
  await user.click(opener)
  await screen.findByRole("region", { name: parent.title })
  await user.click(screen.getByRole("button", { name: "Expand the panel" }))
  await user.keyboard("{Escape}")
  await waitFor(() => expect(document.querySelector('[data-slot="docked-pane"]')).toBeNull())
  await waitFor(() => expect(document.activeElement).toBe(opener))
})

it.each(["subtask", "parent breadcrumb"])(
  "returns focus to the board opener after closing the replacement %s",
  async (replacement) => {
    mount("/tasks")
    const user = userEvent.setup({ delay: null })
    const opener = screen.getByRole("link", { name: new RegExp(parent.title) })
    await user.click(opener)
    const pane = await screen.findByRole("region", { name: parent.title })
    await user.click(within(pane).getByRole("tab", { name: "Subtasks" }))
    await user.click(await within(pane).findByRole("link", { name: new RegExp(task.title) }))
    await screen.findByRole("heading", { name: task.title })
    if (replacement === "parent breadcrumb") {
      await user.click(await screen.findByRole("button", { name: parent.title }))
      await screen.findByRole("region", { name: parent.title })
    }
    await user.keyboard("{Escape}")
    await waitFor(() => expect(document.querySelector('[data-slot="docked-pane"]')).toBeNull())
    await waitFor(() => expect(document.activeElement).toBe(opener))
  },
)
