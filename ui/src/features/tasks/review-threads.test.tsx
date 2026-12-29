// @vitest-environment jsdom

/**
 * The forge's review comments in the worktree browser: each thread below its
 * line in the diff, the same for a request and for the task that opened it.
 */

import { act, fireEvent, screen, waitFor, within } from "@testing-library/react"
import { expect, it } from "vitest"

import { renderScreen } from "@/test/harness"
import { aComment, aWorktree, stubWorktree, type WorktreeStub } from "@/test/worktree"
import { WorktreeBrowser } from "./worktree-browser"

const TASK = { kind: "task", id: "task-1", host: "local" } as const
const REQUEST = { kind: "pull_request", id: "pull-42", host: "local" } as const

const MODIFIED = `diff --git a/src/a.ts b/src/a.ts
--- a/src/a.ts
+++ b/src/a.ts
@@ -10,3 +10,3 @@
 keep
-gone
+added line
 last line
`

const DELETED = `diff --git a/src/old.ts b/src/old.ts
deleted file mode 100644
--- a/src/old.ts
+++ /dev/null
@@ -1,2 +0,0 @@
-farewell
-and more
`

function worktree(overrides: Partial<WorktreeStub> = {}): WorktreeStub {
  return aWorktree({
    entries: [
      { path: "README.md", kind: "file" },
      { path: "src/a.ts", kind: "file", change: "modified" },
      { path: "src/old.ts", kind: "file", change: "deleted" },
    ],
    diffs: { "src/a.ts": MODIFIED, "src/old.ts": DELETED },
    files: { "README.md": { text: "# Widgets\n" } },
    ...overrides,
  })
}

function renderBrowser(stub: WorktreeStub, subject: typeof TASK | typeof REQUEST = REQUEST) {
  stubWorktree(subject === TASK ? "/v1/tasks/task-1" : "/v1/pull-requests/pull-42", stub)
  return renderScreen(<WorktreeBrowser subject={subject} />)
}

const thread = (where: string) => screen.findByRole("region", { name: `Review thread on ${where}` })
/** Whether `first` is drawn above `second`. */
const above = (first: Element, second: Element) =>
  first.compareDocumentPosition(second) === Node.DOCUMENT_POSITION_FOLLOWING
/** The read of the comments is over. */
const read = () =>
  waitFor(() => expect(screen.queryByLabelText("Loading review comments")).toBeNull())

it.each([
  { of: "a request", subject: REQUEST, request: undefined },
  { of: "the request a task opened", subject: TASK, request: "pull-7" },
])(
  "shows a thread of $of below its line, with each comment in order",
  async ({ subject, request }) => {
    const stub = worktree({
      request,
      comments: [
        aComment({
          id: "rc-2",
          author_login: "ben",
          body: "Because it is **new**.",
          in_reply_to: "rc-1",
          created_at: "2026-12-28T11:00:00Z",
        }),
        aComment(),
      ],
    })
    renderBrowser(stub, subject)

    const card = await thread("src/a.ts:11")
    expect(card.closest(".cm-editor")).toBeTruthy()
    expect(above(screen.getByText("added line"), card)).toBe(true)
    expect(above(card, screen.getByText("last line"))).toBe(true)
    const [first, second, ...more] = within(card).getAllByRole("listitem")
    expect(more).toEqual([])
    expect(within(first as HTMLElement).getByText("ana")).toBeTruthy()
    expect(within(first as HTMLElement).getByText("Why this line?")).toBeTruthy()
    expect(first?.querySelector("time")?.dateTime).toBe("2026-12-28T10:00:00Z")
    expect(within(second as HTMLElement).getByText("ben")).toBeTruthy()
    expect(within(second as HTMLElement).getByText("new").tagName).toBe("STRONG")
    // Read alone: nothing to answer or to resolve it with.
    expect(within(card).queryAllByRole("button")).toEqual([])
    expect(within(card).queryByRole("textbox")).toBeNull()
    expect(stub.commentReads).toEqual([`/v1/pull-requests/${request ?? "pull-42"}/comments`])
  },
)

it("shows none for a task with no request, and asks the forge nothing", async () => {
  const stub = worktree({ comments: [aComment()] })
  renderBrowser(stub, TASK)

  await screen.findByText("added line")
  await read()

  expect(screen.queryByText("Why this line?")).toBeNull()
  expect(stub.commentReads).toEqual([])
})

it("shows a resolved thread collapsed, and opens it on a click", async () => {
  renderBrowser(worktree({ comments: [aComment({ resolved: true })] }))
  const card = await thread("src/a.ts:11")
  const toggle = within(card).getByRole("button", { name: /Resolved · ana · 1 comment/ })
  expect(toggle.getAttribute("aria-expanded")).toBe("false")
  expect(within(card).queryByText("Why this line?")).toBeNull()

  fireEvent.click(toggle)

  expect(within(card).getByText("Why this line?")).toBeTruthy()
  expect(toggle.getAttribute("aria-expanded")).toBe("true")
})

it("lists a comment with no shown line above its file, and none that is on no file", async () => {
  renderBrowser(
    worktree({
      comments: [
        aComment({ id: "rc-1", thread_id: "t1", line: 90, body: "Far from here." }),
        aComment({ id: "rc-2", thread_id: "t2", line: null, body: "The whole file." }),
        aComment({ id: "rc-3", thread_id: "t3", path: "README.md", line: 1, body: "And this?" }),
        aComment({ id: "ic-4", thread_id: "conversation", path: null, line: null, body: "Hello." }),
      ],
    }),
  )

  for (const where of ["src/a.ts:90", "src/a.ts"]) {
    const card = await thread(where)
    expect(card.closest(".cm-editor")).toBeNull()
    expect(above(card, screen.getByText("keep"))).toBe(true)
  }
  expect(screen.queryByText("And this?")).toBeNull()

  fireEvent.click(screen.getByRole("button", { name: "All files" }))
  fireEvent.click(await screen.findByRole("button", { name: "README.md" }))
  const card = await thread("README.md:1")
  expect(above(card, document.querySelector("[data-code-block]") as Element)).toBe(true)
  expect(screen.queryByText("Hello.")).toBeNull()
})

it.each([
  { side: "old", line: "gone", next: "added line" },
  { side: "new", line: "added line", next: "last line" },
] as const)(
  "shows a thread of line 11 of the $side side below that line",
  async ({ side, line, next }) => {
    // Line 11 is `gone` before the change and `added line` after it.
    renderBrowser(worktree({ comments: [aComment({ line: 11, side })] }))

    const card = await thread("src/a.ts:11")
    expect(above(screen.getByText(line), card)).toBe(true)
    expect(above(card, screen.getByText(next))).toBe(true)
  },
)

it("lists an outdated thread above its file, though the diff shows a line of its number", async () => {
  renderBrowser(worktree({ comments: [aComment({ line: 11, side: "new", outdated: true })] }))

  const card = await thread("src/a.ts:11")
  expect(card.closest(".cm-editor")).toBeNull()
  expect(above(card, screen.getByText("keep"))).toBe(true)
  expect(within(card).getByText("Outdated · line 11")).toBeTruthy()
})

it("shows a thread of a deleted file below its line", async () => {
  renderBrowser(worktree({ comments: [aComment({ path: "src/old.ts", line: 1 })] }))
  fireEvent.click(await screen.findByRole("button", { name: "old.ts deleted" }))

  const card = await thread("src/old.ts:1")
  expect(above(screen.getByText("farewell"), card)).toBe(true)
  expect(above(card, screen.getByText("and more"))).toBe(true)
})

it("says why the comments could not be read, and reads them again", async () => {
  const stub = worktree({ comments: 502 })
  renderBrowser(stub)
  expect(await screen.findByText("Could not load the review comments")).toBeTruthy()
  stub.comments = [aComment()]

  fireEvent.click(screen.getByRole("button", { name: /Retry|Try again/ }))

  expect(await thread("src/a.ts:11")).toBeTruthy()
  expect(screen.queryByText("Could not load the review comments")).toBeNull()
})

it("keeps a resolved thread open when a newer comment arrives", async () => {
  const stub = worktree({ comments: [aComment({ resolved: true })] })
  const { queryClient } = renderBrowser(stub)
  fireEvent.click(within(await thread("src/a.ts:11")).getByRole("button"))
  stub.comments = [
    aComment({ resolved: true }),
    aComment({ id: "rc-9", thread_id: "t9", line: 12, body: "One more." }),
  ]

  await act(() => queryClient.invalidateQueries())

  expect(await screen.findByText("One more.")).toBeTruthy()
  expect(screen.getByText("Why this line?")).toBeTruthy()
})
