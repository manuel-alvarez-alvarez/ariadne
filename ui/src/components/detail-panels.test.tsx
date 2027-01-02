// @vitest-environment jsdom

/**
 * Focus across the one side panel, driven the way the app drives it: by the
 * URL.
 *
 * `DetailPanels` is the piece that decides which panel is open, and that
 * decision is exactly what focus depends on — so the real thing is mounted
 * rather than a stand-in for it. The daemon never answers, which is enough:
 * every panel has a pending state, and none of them needs data to be a pane
 * with focus in it.
 *
 * A subtask replaces its parent rather than stacking on it: the case worth
 * watching is that the parent's pane is gone outright, not merely hidden
 * behind the other's, once that navigation lands. Focus belongs to whichever
 * pane is mounted now; see `hooks/use-focus-return.ts`.
 *
 * Where that focus *lands* is the second thing here: the panel of a subtask opens on
 * its breadcrumb, which is therefore the one control in the app a deep link
 * puts a focus ring on before anything is clicked. It wears the app's own
 * ring rather than the browser's outline.
 */

import { act, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { type NavigateFunction, useNavigate } from "react-router-dom"
import { expect, it } from "vitest"
import { qk } from "@/api"
import { TaskBoard } from "@/features/board/task-board"
import { paths } from "@/routes/paths"
import { aFanOutStep, aTask, aTaskList, aTaskPage } from "@/test/fixtures"
import { daemonFetch, jsonResponse, renderScreen } from "@/test/harness"
import { DetailPanels } from "./detail-panels"

daemonFetch.mockImplementation(() => new Promise(() => {}))

// `globals` is off, so nothing unmounts a screen between tests but this.

/** The router's `navigate`, for URL changes no rendered control stands in for. */
let go: NavigateFunction | undefined
function Navigator() {
  go = useNavigate()
  return null
}

function mountPanels(at: string) {
  renderScreen(
    <>
      <Navigator />
      <DetailPanels />
    </>,
    { route: at },
  )
}

it("unmounts the session outright once a task replaces it, and focuses the task", async () => {
  mountPanels(`${paths.tasks()}?session=s1`)
  const sessionSheet = document.querySelector('[data-slot="docked-pane"]')
  if (!sessionSheet) throw new Error("no pane holding the session")
  // The pane takes focus on mount.
  await waitFor(() => expect(sessionSheet.contains(document.activeElement)).toBe(true))

  // A link to a task adds `?task=` and drops `?session=` in the one step.
  await act(async () => {
    go?.({ pathname: paths.tasks(), search: "?task=t1" })
  })

  // Gone outright, not merely hidden behind the task's sheet.
  expect(sessionSheet.isConnected).toBe(false)
  expect(document.querySelectorAll('[data-slot="docked-pane"]')).toHaveLength(1)

  const taskSheet = screen.getByText("Loading task").closest('[data-slot="docked-pane"]')
  if (!taskSheet) throw new Error("no sheet holding the task")
  await waitFor(() => expect(taskSheet.contains(document.activeElement)).toBe(true))
})

it("gives the breadcrumb of a subtask the app's own focus ring", async () => {
  const parent = aTask({ id: "t0", title: "Ship the board" })
  const task = aTask({ id: "t1", parent_id: parent.id, parent_step: "deliver" })
  renderScreen(<DetailPanels />, {
    route: `${paths.tasks()}?task=t1`,
    seed: (client) => {
      client.setQueryData(qk.tasks.detail("local", parent.id), parent)
      client.setQueryData(qk.tasks.detail("local", task.id), task)
    },
  })

  const nav = await screen.findByLabelText("Breadcrumb")
  const breadcrumb = nav.querySelector("button")
  if (!breadcrumb) throw new Error("no way back to the parent in the breadcrumb")
  await waitFor(() => expect(document.activeElement).toBe(breadcrumb))
  expect(breadcrumb.className).toContain("focus-visible:ring-3")
  expect(breadcrumb.className).toContain("outline-none")
})

it("opens a subtask in the place of its parent, and Escape empties the pane", async () => {
  const parent = aTask({
    id: "t0",
    title: "Ship the board",
    step: "deliver",
    steps: [aFanOutStep()],
    subtasks: [{ step: "deliver", all: 1, done: 0, failed: 0 }],
  })
  const task = aTask({
    id: "t1",
    title: "Wire the dispatcher",
    parent_id: parent.id,
    parent_step: "deliver",
  })
  daemonFetch.mockImplementation((input: Request | string | URL) => {
    const url = new URL(typeof input === "string" ? input : (input as Request).url)
    if (url.pathname === "/v1/tasks/t0") return Promise.resolve(jsonResponse(parent))
    if (url.pathname === "/v1/tasks/t1") return Promise.resolve(jsonResponse(task))
    if (url.pathname === "/v1/tasks") return Promise.resolve(jsonResponse(aTaskPage([task])))
    return new Promise(() => {})
  })
  const { location } = renderScreen(<DetailPanels />, {
    route: `${paths.tasks()}?task=t0&tab=subtasks`,
  })
  const user = userEvent.setup({ delay: null })
  await user.click(await screen.findByRole("link", { name: new RegExp(task.title) }))

  // One panel in the DOM: the subtask's. That of the parent is gone, not
  // stacked under it.
  expect(await screen.findByRole("heading", { name: task.title })).toBeDefined()
  expect(document.querySelectorAll('[data-slot="docked-pane"]')).toHaveLength(1)
  expect(location.url).toBe("/tasks?task=t1")

  await user.keyboard("{Escape}")
  // The board, with no panel — not back onto the parent it was followed from.
  await waitFor(() =>
    expect(document.querySelectorAll('[data-slot="docked-pane"]')).toHaveLength(0),
  )
})

it("floats a task over the board, and a click on its scrim closes the task", async () => {
  const first = aTask({ id: "t1", title: "First task" })
  const second = aTask({ id: "t2", title: "Second task" })
  const { location } = renderScreen(
    <>
      <main>
        <TaskBoard hosts={["local"]} />
      </main>
      <DetailPanels />
    </>,
    {
      route: "/tasks?task=t1",
      seed: (client) => {
        client.setQueryData(qk.tasks.detail("local", first.id), first)
        client.setQueryData(qk.tasks.list("local", {}), aTaskList(aTaskPage([first, second])))
      },
    },
  )
  const pane = screen.getByRole("region", { name: first.title })
  // A floating pane, not a modal: the board stays in the tree behind it.
  expect(screen.queryByRole("dialog")).toBeNull()
  expect(screen.getByRole("main").contains(pane)).toBe(false)
  const scrim = document.querySelector('[data-slot="docked-pane-scrim"]')
  if (!scrim) throw new Error("no scrim over the board")
  await userEvent.setup({ delay: null }).click(scrim)
  expect(location.url).toBe("/tasks")
  expect(document.querySelectorAll('[data-slot="docked-pane"]')).toHaveLength(0)
})

it("swaps the open task for another task the URL names", async () => {
  const first = aTask({ id: "t1", title: "First task" })
  const second = aTask({ id: "t2", title: "Second task" })
  renderScreen(
    <>
      <Navigator />
      <DetailPanels />
    </>,
    {
      route: `${paths.tasks()}?task=t1`,
      seed: (client) => {
        client.setQueryData(qk.tasks.detail("local", first.id), first)
        client.setQueryData(qk.tasks.detail("local", second.id), second)
        client.setQueryData(qk.tasks.list("local", {}), aTaskList(aTaskPage([first, second])))
      },
    },
  )
  expect(screen.getByRole("region", { name: first.title })).toBeDefined()
  await act(async () => {
    go?.({ pathname: paths.tasks(), search: "?task=t2" })
  })
  expect(await screen.findByRole("region", { name: second.title })).toBeDefined()
  expect(document.querySelectorAll('[data-slot="docked-pane"]')).toHaveLength(1)
})
