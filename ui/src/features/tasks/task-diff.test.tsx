// @vitest-environment jsdom

/**
 * The diff tab keeping up with the branch on its own.
 *
 * It carried a Refresh button until the daemon learned to say when a task's
 * branch head moved; now the only thing between a commit in the author's
 * worktree and this view is the stream. `dispatch.test.ts` pins what the event
 * does to the cache — this pins the whole path: a daemon pushing the event down
 * the app's one `EventSource`, and the diff on screen refetching with nothing
 * clicked. It is driven from the socket rather than from `dispatchDomainEvent`
 * for exactly that reason: the parts between them (the kind being one the
 * stream forwards at all, the provider handing it to the cache) are where this
 * would silently stop working.
 */

import { act, fireEvent, screen, waitFor, within } from "@testing-library/react"
import { beforeEach, expect, it } from "vitest"

import type { DomainEvent } from "@/api"
import { EventStreamProvider } from "@/events/provider"
import { type FakeEventSource, latestSource, stubEventSource } from "@/test/event-source"
import { aTask } from "@/test/fixtures"
import { renderScreen } from "@/test/harness"
import { asked, aWorktree, stubWorktree, type WorktreeStub } from "@/test/worktree"
import { TaskDiff } from "./task-diff"

const TASK = aTask()

/** The commit the branch moved to; the sha itself is not read by anything. */
const HEAD = "1ea7fca11ab1e0000000000000000000000000de"

const FIRST = `diff --git a/one.txt b/one.txt
--- a/one.txt
+++ b/one.txt
@@ -1 +1 @@
-old
+new
`

const SECOND = `diff --git a/two.txt b/two.txt
new file mode 100644
--- /dev/null
+++ b/two.txt
@@ -0,0 +1 @@
+just committed
`

/** The branch with one file changed. */
function oneFile(): Pick<WorktreeStub, "entries" | "diffs" | "stat"> {
  return {
    entries: [{ path: "one.txt", kind: "file", change: "modified" }],
    diffs: { "one.txt": FIRST },
    stat: " one.txt | 2 +-\n 1 file changed, 1 insertion(+), 1 deletion(-)\n",
  }
}

/** The branch after a commit that added `two.txt`. */
function twoFiles(): Pick<WorktreeStub, "entries" | "diffs" | "stat"> {
  return {
    entries: [
      { path: "one.txt", kind: "file", change: "modified" },
      { path: "two.txt", kind: "file", change: "added" },
    ],
    diffs: { "one.txt": FIRST, "two.txt": SECOND },
    stat: " one.txt | 2 +-\n two.txt | 1 +\n 2 files changed, 2 insertions(+), 1 deletion(-)\n",
  }
}

/** What the daemon answers next; the test moves it on. */
let stub: WorktreeStub

beforeEach(() => {
  stub = aWorktree(oneFile())
  stubWorktree(`/v1/tasks/${TASK.id}`, stub)
  stubEventSource()
})

/**
 * The tab under the app's own stream, with the daemon's end of it in hand:
 * what is returned pushes an event the way the daemon would.
 */
async function renderDiff(): Promise<(event: DomainEvent) => void> {
  renderScreen(
    <EventStreamProvider>
      <TaskDiff taskId={TASK.id} />
    </EventStreamProvider>,
    { route: "/goals" },
  )
  expect(await screen.findByRole("button", { name: "one.txt modified" })).toBeTruthy()

  const stream: FakeEventSource = latestSource()
  act(() => {
    stream.succeed()
    stream.beat()
  })
  return (event) =>
    act(() => {
      stream.emit(event.event, event.data)
    })
}

it("refetches the tree and the open file when the daemon says the branch head moved", async () => {
  const dispatch = await renderDiff()
  expect(asked(stub, "tree")).toHaveLength(1)
  expect(asked(stub, "diff")).toEqual(["one.txt"])
  Object.assign(stub, twoFiles())

  dispatch({
    event: "task_branch_updated",
    data: { task_id: TASK.id, goal_id: TASK.goal_id, branch: TASK.branch, head: HEAD },
  })

  // The file that the commit added is in the tree, and nothing was clicked.
  expect(await screen.findByRole("button", { name: "two.txt added" })).toBeTruthy()
  await waitFor(() => expect(asked(stub, "diff")).toEqual(["one.txt", "one.txt"]))
})

it("leaves the diff of another task alone", async () => {
  const dispatch = await renderDiff()
  Object.assign(stub, twoFiles())

  dispatch({
    event: "task_branch_updated",
    data: {
      task_id: "01JTASK0000000000000OTHER1",
      goal_id: TASK.goal_id,
      branch: "some-other-task-000002",
      head: HEAD,
    },
  })

  await waitFor(() => expect(asked(stub, "tree")).toHaveLength(1))
  expect(asked(stub, "diff")).toEqual(["one.txt"])
  expect(screen.queryByText("two.txt")).toBeNull()
})

it("refetches the tree and the file when the task itself transitions, since landing moves the diff", async () => {
  const dispatch = await renderDiff()
  Object.assign(stub, twoFiles())

  dispatch({
    event: "task_updated",
    data: {
      task: { ...TASK, status: "finished", merge_commit: HEAD },
      transition: {
        id: "01JTRAN0000000000000000001",
        actor: "daemon",
        from_status: "approved",
        to_status: "finished",
        created_at: TASK.updated_at,
      },
    },
  })

  expect(await screen.findByRole("button", { name: "two.txt added" })).toBeTruthy()
  await waitFor(() => expect(asked(stub, "diff")).toEqual(["one.txt", "one.txt"]))
})

it("refetches an open unchanged file when the branch head moves", async () => {
  stub.entries.push({ path: "notes.txt", kind: "file" })
  stub.files["notes.txt"] = { text: "before the commit" }
  const dispatch = await renderDiff()
  fireEvent.click(screen.getByRole("button", { name: "All files" }))
  fireEvent.click(await screen.findByRole("button", { name: "notes.txt" }))
  expect(await screen.findByText("before the commit")).toBeTruthy()
  stub.files["notes.txt"] = { text: "after the commit" }

  dispatch({
    event: "task_branch_updated",
    data: { task_id: TASK.id, goal_id: TASK.goal_id, branch: TASK.branch, head: HEAD },
  })

  expect(await screen.findByText("after the commit")).toBeTruthy()
})

it("keeps room on the right of the expanded diff for a Linux scrollbar", async () => {
  await renderDiff()

  fireEvent.click(screen.getByRole("button", { name: "Expand the diff" }))

  const scroll = await screen.findByTestId("diff-scroll")
  expect(scroll.className).toContain("pr-2")
})

it("filters the expanded diff's tree by name and shows each file's counts", async () => {
  Object.assign(stub, twoFiles())
  await renderDiff()
  fireEvent.click(screen.getByRole("button", { name: "Expand the diff" }))

  const nav = await screen.findByRole("navigation", { name: "Files of the change" })
  expect(await within(nav).findAllByText("+1")).toHaveLength(2)
  expect(within(nav).getAllByText("−1")).toHaveLength(1)
  expect(within(nav).getByText("one.txt")).toBeTruthy()
  fireEvent.change(within(nav).getByRole("searchbox"), { target: { value: "two" } })

  expect(within(nav).queryByText("one.txt")).toBeNull()
  expect(within(nav).getByText("two.txt")).toBeTruthy()
})

it("keeps the picked file when the diff moves into the expanded view", async () => {
  Object.assign(stub, twoFiles())
  await renderDiff()
  fireEvent.click(screen.getByRole("button", { name: "two.txt added" }))
  expect(await screen.findByText("just committed")).toBeTruthy()

  fireEvent.click(screen.getByRole("button", { name: "Expand the diff" }))

  const nav = await screen.findByRole("navigation", { name: "Files of the change" })
  expect(
    within(nav).getByRole("button", { name: "two.txt added" }).getAttribute("aria-current"),
  ).toBe("true")
  expect(await screen.findByText("just committed")).toBeTruthy()
})

it("steps to the next file, wrapping to the first from the last", async () => {
  Object.assign(stub, twoFiles())
  await renderDiff()
  fireEvent.click(screen.getByRole("button", { name: "Expand the diff" }))
  const nav = await screen.findByRole("navigation", { name: "Files of the change" })

  fireEvent.click(within(nav).getByRole("button", { name: "Next file" }))
  expect(
    within(nav).getByRole("button", { name: "two.txt added" }).getAttribute("aria-current"),
  ).toBe("true")
  fireEvent.click(within(nav).getByRole("button", { name: "Next file" }))
  expect(
    within(nav).getByRole("button", { name: "one.txt modified" }).getAttribute("aria-current"),
  ).toBe("true")
})

it("steps to the previous file, wrapping to the last from the start", async () => {
  Object.assign(stub, twoFiles())
  await renderDiff()
  fireEvent.click(screen.getByRole("button", { name: "Expand the diff" }))
  const nav = await screen.findByRole("navigation", { name: "Files of the change" })

  fireEvent.click(within(nav).getByRole("button", { name: "Previous file" }))

  expect(
    within(nav).getByRole("button", { name: "two.txt added" }).getAttribute("aria-current"),
  ).toBe("true")
  expect(await screen.findByText("just committed")).toBeTruthy()
})

it("offers no tree in the raw view", async () => {
  await renderDiff()
  fireEvent.click(screen.getByRole("button", { name: "Expand the diff" }))
  expect(await screen.findByRole("navigation", { name: "Files of the change" })).toBeTruthy()

  fireEvent.click(screen.getByRole("button", { name: /Raw/ }))

  expect(screen.queryByRole("navigation", { name: "Files of the change" })).toBeNull()
})

it("shows the empty state without a tree when the open expanded diff becomes empty", async () => {
  const dispatch = await renderDiff()
  fireEvent.click(screen.getByRole("button", { name: "Expand the diff" }))
  expect(await screen.findByRole("navigation", { name: "Files of the change" })).toBeTruthy()
  Object.assign(stub, { entries: [], diffs: {} })

  dispatch({
    event: "task_branch_updated",
    data: { task_id: TASK.id, goal_id: TASK.goal_id, branch: TASK.branch, head: HEAD },
  })

  expect(
    await screen.findByText("The branch exists but has no changes against its base yet"),
  ).toBeTruthy()
  expect(screen.queryByRole("navigation", { name: "Files of the change" })).toBeNull()
  // The dialog can still be left: its Collapse button stays enabled.
  const collapse = screen.getByRole("button", { name: "Collapse the diff back into the panel" })
  expect((collapse as HTMLButtonElement).disabled).toBe(false)
})

it("shows the tree beside the file in the compact view too", async () => {
  await renderDiff()
  expect(screen.getByRole("navigation", { name: "Files of the change" })).toBeTruthy()
  expect(screen.queryByTestId("diff-scroll")).toBeNull()
})
