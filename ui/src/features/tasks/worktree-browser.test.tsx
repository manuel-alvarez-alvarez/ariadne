// @vitest-environment jsdom

/**
 * The worktree browser: a tree of the files of a change with the changed ones
 * marked, and one file at a time beside it — its diff, read alone, or the
 * contents of a file the change left as it was.
 */

import { act, fireEvent, screen, waitFor, within } from "@testing-library/react"
import type { ComponentProps } from "react"
import { afterEach, beforeEach, expect, it, vi } from "vitest"

import { rememberHosts } from "@/api"
import { EmptyState } from "@/components/empty-state"
import { daemonFetch, renderScreen } from "@/test/harness"
import { BOX, forgetHosts } from "@/test/hosts"
import { asked, aWorktree, stubWorktree, type WorktreeStub } from "@/test/worktree"
import { WorktreeBrowser } from "./worktree-browser"

type WorktreeOpen = NonNullable<ComponentProps<typeof WorktreeBrowser>["open"]>

const TASK_ID = "01JTASK0000000000000000001"
const PREFIX = `/v1/tasks/${TASK_ID}`

const MODIFIED = `diff --git a/src/a.ts b/src/a.ts
--- a/src/a.ts
+++ b/src/a.ts
@@ -10,4 +10,4 @@
 keep
-gone
-also gone
+added line
+more lines
`

const ADDED = `diff --git a/src/lib/b.ts b/src/lib/b.ts
new file mode 100644
--- /dev/null
+++ b/src/lib/b.ts
@@ -0,0 +1,2 @@
+first of b
+second of b
`

const DELETED = `diff --git a/docs/old.md b/docs/old.md
deleted file mode 100644
--- a/docs/old.md
+++ /dev/null
@@ -1,2 +0,0 @@
-farewell text
-and more
`

const README = ["# Widgets", "line two", "line three", "line four"].join("\n")

function worktree(overrides: Partial<WorktreeStub> = {}): WorktreeStub {
  return aWorktree({
    entries: [
      { path: "README.md", kind: "file" },
      { path: "docs/old.md", kind: "file", change: "deleted" },
      { path: "src/a.ts", kind: "file", change: "modified" },
      { path: "src/lib/b.ts", kind: "file", change: "added" },
      { path: "src/main.rs", kind: "file" },
    ],
    diffs: {
      "": `${MODIFIED}${ADDED}${DELETED}`,
      "src/a.ts": MODIFIED,
      "src/lib/b.ts": ADDED,
      "docs/old.md": DELETED,
    },
    stat: [
      " docs/old.md    |  2 --",
      " src/a.ts       |  4 ++--",
      " src/lib/b.ts   |  2 ++",
      " 3 files changed, 4 insertions(+), 4 deletions(-)",
      "",
    ].join("\n"),
    files: {
      "README.md": { text: README },
      "src/main.rs": { text: "fn main() {}\n" },
    },
    ...overrides,
  })
}

function renderBrowser(stub: WorktreeStub, props: { open?: WorktreeOpen } = {}) {
  stubWorktree(PREFIX, stub)
  return renderScreen(
    <WorktreeBrowser subject={{ kind: "task", id: TASK_ID, host: "local" }} {...props} />,
  )
}

function stubScroll() {
  return vi.spyOn(Element.prototype, "scrollIntoView").mockImplementation(() => {})
}

beforeEach(() => forgetHosts())
afterEach(() => void vi.restoreAllMocks())

it("folds the entries by directory, marks each changed file and counts them", async () => {
  renderBrowser(worktree())

  const nav = await screen.findByRole("navigation", { name: "Files of the change" })
  expect(screen.getByText("3 files changed")).toBeTruthy()
  // The directories hold the changed files, and the unchanged ones are left out.
  for (const dir of ["docs", "src", "lib"]) {
    expect(within(nav).getByRole("button", { name: dir }).getAttribute("aria-expanded")).toBe(
      "true",
    )
  }
  expect(within(nav).getByRole("button", { name: "old.md deleted" })).toBeTruthy()
  expect(within(nav).getByRole("button", { name: "a.ts modified" })).toBeTruthy()
  expect(within(nav).getByRole("button", { name: "b.ts added" })).toBeTruthy()
  expect(within(nav).queryByRole("button", { name: "README.md" })).toBeNull()
  // A directory folds away its files.
  fireEvent.click(within(nav).getByRole("button", { name: "lib" }))
  expect(within(nav).queryByRole("button", { name: "b.ts added" })).toBeNull()
})

it("shows each changed file's added and removed lines, read once for the whole change", async () => {
  const stub = worktree()
  renderBrowser(stub)
  const nav = await screen.findByRole("navigation", { name: "Files of the change" })

  const row = (name: string) => within(nav).getByRole("button", { name })
  await waitFor(() => expect(within(row("a.ts modified")).getByText("+2")).toBeTruthy())
  expect(within(row("a.ts modified")).getByText("−2")).toBeTruthy()
  expect(within(row("b.ts added")).getByText("+2")).toBeTruthy()
  expect(within(row("b.ts added")).getByText("−0")).toBeTruthy()
  expect(within(row("old.md deleted")).getByText("−2")).toBeTruthy()
  expect(asked(stub, "stat")).toEqual([""])
})

it("says a binary file is binary in the tree, and counts a renamed file under its new path", async () => {
  renderBrowser(
    worktree({
      entries: [
        { path: "img.png", kind: "file", change: "modified" },
        { path: "src/new.ts", kind: "file", change: "renamed", from_path: "src/old.ts" },
      ],
      diffs: { "img.png": "", "src/new.ts": "" },
      stat: " img.png | Bin 10 -> 20 bytes\n src/{old.ts => new.ts} | 3 ++-\n 2 files changed\n",
    }),
  )
  const nav = await screen.findByRole("navigation", { name: "Files of the change" })

  expect(await within(nav).findByText("binary")).toBeTruthy()
  expect(within(nav).getByText("+2")).toBeTruthy()
  expect(within(nav).getByText("−1")).toBeTruthy()
})

it("counts a file whose name git quotes in its stat, such as a UTF-8 name", async () => {
  renderBrowser(
    worktree({
      entries: [{ path: "café.txt", kind: "file", change: "modified" }],
      diffs: { "café.txt": "" },
      stat: ' "caf\\303\\251.txt" | 3 ++-\n 1 file changed, 2 insertions(+), 1 deletion(-)\n',
    }),
  )
  const nav = await screen.findByRole("navigation", { name: "Files of the change" })

  expect(await within(nav).findByText("+2")).toBeTruthy()
  expect(within(nav).getByText("−1")).toBeTruthy()
})

it("marks a renamed file with the path it had", async () => {
  renderBrowser(
    worktree({
      entries: [{ path: "src/new.ts", kind: "file", change: "renamed", from_path: "src/old.ts" }],
      diffs: { "src/new.ts": "" },
    }),
  )

  expect(await screen.findByRole("button", { name: "new.ts renamed from src/old.ts" })).toBeTruthy()
})

it("opens a changed file's diff alone, read with its path", async () => {
  const stub = worktree()
  renderBrowser(stub)
  await screen.findByRole("navigation", { name: "Files of the change" })

  fireEvent.click(screen.getByRole("button", { name: "a.ts modified" }))

  expect(await screen.findByText("added line")).toBeTruthy()
  expect(asked(stub, "diff")).toEqual(["docs/old.md", "src/a.ts"])
  // The first changed file opened by itself; neither the whole diff nor a file's contents was read.
  expect(asked(stub, "files")).toEqual([])
  expect(screen.queryByText("first of b")).toBeNull()
})

it("opens a deleted file's diff", async () => {
  const stub = worktree()
  renderBrowser(stub)

  expect(await screen.findByText("farewell text")).toBeTruthy()
  expect(asked(stub, "diff")).toEqual(["docs/old.md"])
  expect(screen.getByText("deleted", { selector: "[data-slot=badge]" })).toBeTruthy()
})

it("opens an unchanged file's contents, highlighted by its extension", async () => {
  const stub = worktree()
  renderBrowser(stub)
  await screen.findByRole("navigation", { name: "Files of the change" })

  fireEvent.click(screen.getByRole("button", { name: "All files" }))
  fireEvent.click(await screen.findByRole("button", { name: "main.rs" }))

  // The highlighter splits the text into runs once its grammar has loaded: read the block whole.
  await waitFor(() =>
    expect(document.querySelector("[data-code-block]")?.textContent).toContain("fn main() {}"),
  )
  expect(document.querySelector("[data-code-language]")?.textContent).toBe("Rust")
  expect(asked(stub, "files")).toEqual(["src/main.rs"])
})

it("says a binary file is binary and shows no text", async () => {
  renderBrowser(
    worktree({
      files: { "README.md": { binary: true, size: 2048, text: null } },
    }),
  )
  await screen.findByRole("navigation", { name: "Files of the change" })

  fireEvent.click(screen.getByRole("button", { name: "All files" }))
  fireEvent.click(await screen.findByRole("button", { name: "README.md" }))

  expect(await screen.findByText(/Binary file of 2,048 bytes/)).toBeTruthy()
  expect(document.querySelector("[data-code-block]")).toBeNull()
})

it("says a truncated file is too large and shows no text", async () => {
  renderBrowser(
    worktree({
      files: { "README.md": { truncated: true, size: 3_000_000, text: null } },
    }),
  )
  await screen.findByRole("navigation", { name: "Files of the change" })

  fireEvent.click(screen.getByRole("button", { name: "All files" }))
  fireEvent.click(await screen.findByRole("button", { name: "README.md" }))

  expect(await screen.findByText(/larger than 1 MiB/)).toBeTruthy()
  expect(document.querySelector("[data-code-block]")).toBeNull()
})

it("shows the changed files by default and the whole tree on a toggle", async () => {
  renderBrowser(worktree())
  const nav = await screen.findByRole("navigation", { name: "Files of the change" })
  expect(screen.getByRole("button", { name: "Changed only" }).getAttribute("aria-pressed")).toBe(
    "true",
  )
  expect(within(nav).queryByRole("button", { name: "main.rs" })).toBeNull()

  fireEvent.click(screen.getByRole("button", { name: "All files" }))

  expect(within(nav).getByRole("button", { name: "main.rs" })).toBeTruthy()
  expect(within(nav).getByRole("button", { name: "README.md" })).toBeTruthy()
  fireEvent.click(screen.getByRole("button", { name: "Changed only" }))
  expect(within(nav).queryByRole("button", { name: "main.rs" })).toBeNull()
})

it("has no Raw toggle, and never reads the whole diff", async () => {
  const stub = worktree()
  renderBrowser(stub)
  expect(await screen.findByText("farewell text")).toBeTruthy()

  expect(screen.queryByRole("button", { name: /raw/i })).toBeNull()
  expect(asked(stub, "diff")).toEqual(["docs/old.md"])
})

it("holds back a file of more than 3000 lines, and shows it as plain text on Show anyway", async () => {
  const lines = Array.from({ length: 3001 }, (_, index) => `+row ${index + 1}`)
  const diff = [
    "diff --git a/big.txt b/big.txt",
    "new file mode 100644",
    "--- /dev/null",
    "+++ b/big.txt",
    "@@ -0,0 +1,3001 @@",
    ...lines,
    "",
  ].join("\n")
  renderBrowser(
    worktree({
      entries: [{ path: "big.txt", kind: "file", change: "added" }],
      diffs: { "big.txt": diff },
    }),
  )
  expect(await screen.findByText(/changed lines — too large to render/)).toBeTruthy()
  expect(document.querySelector("pre")).toBeNull()

  fireEvent.click(screen.getByRole("button", { name: "Show anyway" }))

  expect(document.querySelector("pre")?.textContent).toBe(diff.trimEnd())
  expect(document.querySelector(".cm-editor")).toBeNull()
})

it("shows text that is no file diff as plain text, above the file where there is one", async () => {
  renderBrowser(
    worktree({
      entries: [
        { path: "odd.txt", kind: "file", change: "modified" },
        { path: "src/a.ts", kind: "file", change: "modified" },
      ],
      diffs: { "odd.txt": "warning: not a diff\n", "src/a.ts": `warning: odd text\n${MODIFIED}` },
    }),
  )
  fireEvent.click(await screen.findByRole("button", { name: "odd.txt modified" }))
  expect((await screen.findByText(/warning: not a diff/)).tagName).toBe("PRE")

  fireEvent.click(screen.getByRole("button", { name: "a.ts modified" }))

  const text = await screen.findByText("warning: odd text")
  const line = await screen.findByText("added line")
  expect(text.compareDocumentPosition(line)).toBe(Node.DOCUMENT_POSITION_FOLLOWING)
})

it.each([
  { what: "a header with no path", diff: "diff --git malformed\nstray text\n" },
  { what: "a header and no hunk", diff: "diff --git a/src/a.ts b/src/a.ts\nstray text\n" },
])("shows a response of $what as plain text, whole", async ({ diff }) => {
  renderBrowser(
    worktree({
      entries: [{ path: "src/a.ts", kind: "file", change: "modified" }],
      diffs: { "src/a.ts": diff },
    }),
  )

  const text = await screen.findByText(/stray text/)
  expect(text.tagName).toBe("PRE")
  expect(text.textContent).toBe(diff.trimEnd())
  expect(screen.queryByText(/metadata only/)).toBeNull()
})

it("shows the text after a hunk that is no part of it, above the lines of the file", async () => {
  renderBrowser(
    worktree({
      entries: [{ path: "src/a.ts", kind: "file", change: "modified" }],
      diffs: { "src/a.ts": `${MODIFIED}error: read failed\n` },
    }),
  )

  const line = await screen.findByText("added line")
  const text = screen.getByText("error: read failed")
  expect(text.compareDocumentPosition(line)).toBe(Node.DOCUMENT_POSITION_FOLLOWING)
})

it("filters the tree by name and steps from one file to the next, wrapping", async () => {
  renderBrowser(worktree())
  const nav = await screen.findByRole("navigation", { name: "Files of the change" })

  fireEvent.change(within(nav).getByRole("searchbox"), { target: { value: "b.ts" } })
  expect(within(nav).queryByRole("button", { name: "a.ts modified" })).toBeNull()
  expect(within(nav).getByRole("button", { name: "b.ts added" })).toBeTruthy()
  fireEvent.change(within(nav).getByRole("searchbox"), { target: { value: "" } })

  // Opened on `docs/old.md`; the tree draws docs, then src's lib before its a.ts.
  fireEvent.click(within(nav).getByRole("button", { name: "Next file" }))
  expect(within(nav).getByRole("button", { name: "b.ts added" }).getAttribute("aria-current")).toBe(
    "true",
  )
  expect(await screen.findByText("first of b")).toBeTruthy()
  fireEvent.click(within(nav).getByRole("button", { name: "Previous file" }))
  fireEvent.click(within(nav).getByRole("button", { name: "Previous file" }))
  expect(
    within(nav).getByRole("button", { name: "a.ts modified" }).getAttribute("aria-current"),
  ).toBe("true")
})

it("opens a changed file at a line range of the new side and marks it", async () => {
  renderBrowser(worktree(), { open: { path: "src/a.ts", start: 11, end: 12, side: "new" } })

  await screen.findByText("added line")
  await waitFor(() => {
    const marked = [...document.querySelectorAll(".cm-focusLine")].map((line) =>
      line.textContent?.trim(),
    )
    expect(marked).toEqual(["added line", "more lines"])
  })
  expect(screen.getByRole("button", { name: "a.ts modified" }).getAttribute("aria-current")).toBe(
    "true",
  )
})

it("opens an unchanged file at a line range, on the whole tree, and scrolls it into view", async () => {
  const scrolled = stubScroll()
  renderBrowser(worktree(), { open: { path: "README.md", start: 2, end: 3 } })

  await waitFor(() =>
    expect(document.querySelector('[data-line="2"]')?.textContent?.trim()).toBe("line two"),
  )
  await waitFor(() => expect(scrolled).toHaveBeenCalled())
  expect(scrolled.mock.contexts.at(-1)).toBe(document.querySelector('[data-line="2"]'))
  const marked = [...document.querySelectorAll("[data-marked]")].map((line) =>
    line.textContent?.trim(),
  )
  expect(marked).toEqual(["line two", "line three"])
  expect(screen.getByRole("button", { name: "All files" }).getAttribute("aria-pressed")).toBe(
    "true",
  )
})

it("scrolls to the same range again when the same ask comes a second time", async () => {
  const scrolled = stubScroll()
  stubWorktree(PREFIX, worktree())
  const subject = { kind: "task", id: TASK_ID, host: "local" } as const
  const { rerender } = renderScreen(
    <WorktreeBrowser subject={subject} open={{ path: "README.md", start: 2 }} />,
  )
  await waitFor(() => expect(scrolled).toHaveBeenCalledTimes(1))

  rerender(<WorktreeBrowser subject={subject} open={{ path: "README.md", start: 2 }} />)

  await waitFor(() => expect(scrolled).toHaveBeenCalledTimes(2))
})

it("marks the same range of a diff again when the same ask comes a second time", async () => {
  stubWorktree(PREFIX, worktree())
  const subject = { kind: "task", id: TASK_ID, host: "local" } as const
  const ask = () => ({ path: "src/a.ts", start: 11, side: "new" as const })
  const { rerender } = renderScreen(<WorktreeBrowser subject={subject} open={ask()} />)
  await waitFor(() => expect(document.querySelectorAll(".cm-focusLine")).toHaveLength(1))
  // The reader scrolls away and clears nothing: the marks are the ones the ask drew.
  const before = document.querySelector(".cm-focusLine")

  rerender(<WorktreeBrowser subject={subject} open={ask()} />)

  await waitFor(() => expect(document.querySelector(".cm-focusLine")).not.toBe(before))
  expect(document.querySelectorAll(".cm-focusLine")).toHaveLength(1)
})

it("keeps an open unchanged file on show when the toggle goes back to Changed only", async () => {
  renderBrowser(worktree())
  await screen.findByRole("navigation", { name: "Files of the change" })
  fireEvent.click(screen.getByRole("button", { name: "All files" }))
  fireEvent.click(await screen.findByRole("button", { name: "main.rs" }))
  await waitFor(() =>
    expect(document.querySelector("[data-code-block]")?.textContent).toContain("fn main() {}"),
  )

  fireEvent.click(screen.getByRole("button", { name: "Changed only" }))

  expect(document.querySelector("[data-code-block]")?.textContent).toContain("fn main() {}")
  expect(screen.queryByText("farewell text")).toBeNull()
})

it("shows its empty state when the change empties", async () => {
  const stub = worktree()
  const { queryClient } = renderBrowser(stub)
  await screen.findByRole("navigation", { name: "Files of the change" })

  stub.entries = [{ path: "README.md", kind: "file" }]
  await act(() => queryClient.invalidateQueries())

  expect(
    await screen.findByText("The branch exists but has no changes against its base yet"),
  ).toBeTruthy()
})

it("shows what the caller says when a later file read answers 409", async () => {
  const stub = worktree()
  stubWorktree(PREFIX, stub)
  renderScreen(
    <WorktreeBrowser
      subject={{ kind: "task", id: TASK_ID, host: "local" }}
      unavailable={<EmptyState title="Nothing to read until a session runs" />}
    />,
  )
  await screen.findByText("farewell text")

  stub.refuse = 409
  fireEvent.click(screen.getByRole("button", { name: "a.ts modified" }))

  expect(await screen.findByText("Nothing to read until a session runs")).toBeTruthy()
})

it("opens another task in its own default view", async () => {
  stubWorktree("/v1/tasks", worktree())
  const first = { kind: "task", id: TASK_ID, host: "local" } as const
  const { rerender } = renderScreen(<WorktreeBrowser subject={first} />)
  await screen.findByRole("navigation", { name: "Files of the change" })
  fireEvent.click(screen.getByRole("button", { name: "All files" }))
  const pressed = async (name: string) =>
    (await screen.findByRole("button", { name })).getAttribute("aria-pressed")
  expect(await pressed("All files")).toBe("true")

  rerender(<WorktreeBrowser subject={{ ...first, id: "01JTASK0000000000000000002" }} />)

  // The other task's tree is read: the browser starts over rather than keeping the toggle.
  expect(await pressed("All files")).toBe("false")
  expect(await screen.findByRole("navigation", { name: "Files of the change" })).toBeTruthy()
})

it("opens a file again for a new ask", async () => {
  const stub = worktree()
  stubWorktree(PREFIX, stub)
  const subject = { kind: "task", id: TASK_ID, host: "local" } as const
  const { rerender } = renderScreen(<WorktreeBrowser subject={subject} />)
  await screen.findByRole("navigation", { name: "Files of the change" })

  rerender(<WorktreeBrowser subject={subject} open={{ path: "src/lib/b.ts" }} />)

  expect(await screen.findByText("first of b")).toBeTruthy()
})

it("shows the daemon's own words while the branch does not exist yet", async () => {
  renderBrowser(worktree({ refuse: 409 }))

  expect(await screen.findByText("The task has no branch yet")).toBeTruthy()
  expect(screen.queryByRole("navigation", { name: "Files of the change" })).toBeNull()
})

it("shows what the caller says in place of the daemon's words on a 409", async () => {
  const stub = worktree({ refuse: 409 })
  stubWorktree(PREFIX, stub)
  renderScreen(
    <WorktreeBrowser
      subject={{ kind: "task", id: TASK_ID, host: "local" }}
      unavailable={<EmptyState title="Nothing to read until a session runs" />}
    />,
  )

  expect(await screen.findByText("Nothing to read until a session runs")).toBeTruthy()
})

it("shows a skeleton until the tree has answered", () => {
  daemonFetch.mockImplementation(() => new Promise(() => {}))
  renderScreen(<WorktreeBrowser subject={{ kind: "task", id: TASK_ID, host: "local" }} />)

  expect(document.querySelectorAll("[data-slot=skeleton]").length).toBeGreaterThan(0)
  expect(screen.queryByText("No changes")).toBeNull()
})

it("says there are no changes when the branch has none yet", async () => {
  renderBrowser(worktree({ entries: [{ path: "README.md", kind: "file" }] }))

  expect(
    await screen.findByText("The branch exists but has no changes against its base yet"),
  ).toBeTruthy()
  expect(screen.getByText("No changes")).toBeTruthy()
})

it("reads a pull request's change under its own route, on the host it names", async () => {
  rememberHosts([BOX])
  const stub = worktree()
  stubWorktree("/v1/pull-requests/pull-42", stub)
  renderScreen(<WorktreeBrowser subject={{ kind: "pull_request", id: "pull-42", host: "box" }} />)

  expect(await screen.findByText("farewell text")).toBeTruthy()
  // The tree, the first file's diff and the counts, all of them on the host.
  await waitFor(() => expect(asked(stub, "stat")).toEqual([""]))
  expect(stub.seen.map((url) => url.origin)).toEqual([BOX.endpoint, BOX.endpoint, BOX.endpoint])
  expect(asked(stub, "tree")).toEqual([""])
  expect(asked(stub, "diff")).toEqual(["docs/old.md"])
  await act(async () => {})
})
