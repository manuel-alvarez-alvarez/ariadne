// @vitest-environment jsdom

/**
 * The Explain action of the worktree browser and the walkthrough beside it: the
 * steps of an explanation, each opening its file at its lines.
 */

import { fireEvent, screen, waitFor, within } from "@testing-library/react"
import { afterEach, expect, it, vi } from "vitest"

import type { ExplanationDto } from "@/api"
import { daemonFetch, errorResponse, renderScreen } from "@/test/harness"
import { aWorktree, stubWorktree, type WorktreeStub } from "@/test/worktree"
import { WorktreeBrowser } from "./worktree-browser"

const TASK_ID = "01JTASK0000000000000000001"
const PREFIX = `/v1/tasks/${TASK_ID}`
const HEAD = "a".repeat(40)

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

const RENAMED = `diff --git a/src/before.ts b/src/after.ts
similarity index 90%
rename from src/before.ts
rename to src/after.ts
--- a/src/before.ts
+++ b/src/after.ts
@@ -1,2 +1,3 @@
 first kept
+inserted
 second kept
`

function explanation(overrides: Partial<ExplanationDto> = {}): ExplanationDto {
  return {
    id: "explanation-1",
    subject_kind: "task",
    subject_id: TASK_ID,
    head_sha: HEAD,
    session_id: "session-explainer",
    status: "done",
    steps: [
      {
        title: "The new lines",
        body: "This **replaces** the old text.",
        anchors: [{ path: "src/a.ts", start_line: 11, end_line: 12, side: "new" }],
      },
      {
        title: "The rename",
        body: "See `README.md:2` and (src/a.ts:11) for why. Not `nowhere.ts:3`.",
        anchors: [{ path: "src/before.ts", start_line: 2, end_line: 2, side: "old" }],
      },
    ],
    created_at: "2026-12-28T10:00:00Z",
    ...overrides,
  }
}

function worktree(overrides: Partial<WorktreeStub> = {}): WorktreeStub {
  return aWorktree({
    entries: [
      { path: "README.md", kind: "file" },
      { path: "src/a.ts", kind: "file", change: "modified" },
      { path: "src/after.ts", kind: "file", change: "renamed", from_path: "src/before.ts" },
    ],
    diffs: { "src/a.ts": MODIFIED, "src/after.ts": RENAMED },
    files: { "README.md": { text: "# Widgets\nline two\n" } },
    ...overrides,
  })
}

function renderBrowser(stub: WorktreeStub) {
  stubWorktree(PREFIX, stub)
  return renderScreen(<WorktreeBrowser subject={{ kind: "task", id: TASK_ID, host: "local" }} />, {
    route: `/goals?task=${TASK_ID}&tab=diff`,
  })
}

const explain = () => screen.findByRole("button", { name: "Explain" })
const walkthrough = () => screen.findByRole("region", { name: "Walkthrough" })
/** The steps of the pane, without the anchors each one lists. */
const stepsOf = (pane: HTMLElement) => [...pane.querySelectorAll("ol > li")] as HTMLElement[]
const marked = () =>
  [...document.querySelectorAll(".cm-focusLine")].map((line) => line.textContent?.trim())
const picked = (name: string) =>
  screen.getByRole("button", { name }).getAttribute("aria-current") === "true"

afterEach(() => Reflect.deleteProperty(Element.prototype, "scrollIntoView"))

it("starts an explanation of a task, then holds the action and links the explainer", async () => {
  const stub = worktree({ start: explanation({ status: "running", steps: [] }) })
  const { location } = renderBrowser(stub)

  fireEvent.click(await explain())

  const pane = await walkthrough()
  expect(within(pane).getByRole("status").textContent).toContain("Explaining the change")
  expect(stub.posted).toEqual([`${PREFIX}/explanations`])
  expect(((await explain()) as HTMLButtonElement).disabled).toBe(true)
  fireEvent.click(within(pane).getByRole("link", { name: "Explainer session" }))
  expect(location.url).toContain("session=session-explainer")
  expect(location.url).toContain("tab=sessions")
})

it("starts an explanation of a pull request under its own route", async () => {
  const stub = worktree({
    start: explanation({
      subject_kind: "pull_request",
      subject_id: "pull-42",
      status: "running",
      steps: [],
    }),
  })
  stubWorktree("/v1/pull-requests/pull-42", stub)
  renderScreen(<WorktreeBrowser subject={{ kind: "pull_request", id: "pull-42", host: "local" }} />)

  fireEvent.click(await explain())

  await walkthrough()
  expect(stub.posted).toEqual(["/v1/pull-requests/pull-42/explanations"])
})

it("shows the daemon's sentence when a start answers 409", async () => {
  renderBrowser(worktree({ start: "an explanation of this change runs already" }))

  fireEvent.click(await explain())

  expect(await screen.findByText("an explanation of this change runs already")).toBeTruthy()
})

it("shows a skeleton in place of the action until the explanation is read", async () => {
  stubWorktree(PREFIX, worktree())
  const answer = daemonFetch.getMockImplementation() as typeof daemonFetch
  daemonFetch.mockImplementation((input) =>
    (input as Request).url.endsWith("/explanation") ? new Promise(() => {}) : answer(input),
  )
  renderScreen(<WorktreeBrowser subject={{ kind: "task", id: TASK_ID, host: "local" }} />)

  expect(await screen.findByLabelText("Loading explanation")).toBeTruthy()
  expect(screen.queryByRole("button", { name: "Explain" })).toBeNull()
})

it("offers a retry when the explanation cannot be read", async () => {
  stubWorktree(PREFIX, worktree())
  const answer = daemonFetch.getMockImplementation() as typeof daemonFetch
  daemonFetch.mockImplementation(async (input) =>
    (input as Request).url.endsWith("/explanation")
      ? errorResponse(500, "internal", "the store is closed")
      : answer(input),
  )
  renderScreen(<WorktreeBrowser subject={{ kind: "task", id: TASK_ID, host: "local" }} />)

  const pane = await walkthrough()
  expect(within(pane).getByText(/the store is closed/)).toBeTruthy()
  expect(within(pane).getByRole("button", { name: /Retry|Try again/ })).toBeTruthy()
})

it("shows no pane for a change with no explanation", async () => {
  renderBrowser(worktree())

  // The action shows once the `404` is read, so the pane had its answer too.
  await explain()

  expect(screen.queryByRole("region", { name: "Walkthrough" })).toBeNull()
})

it("counts one step in the singular", async () => {
  const [only] = explanation().steps
  renderBrowser(worktree({ explanation: explanation({ steps: only ? [only] : [] }) }))

  expect(within(await walkthrough()).getByText("1 step")).toBeTruthy()
})

it("lists each step with its title, its Markdown body and its anchors", async () => {
  renderBrowser(worktree({ explanation: explanation() }))

  const pane = await walkthrough()
  const steps = stepsOf(pane)
  expect(steps).toHaveLength(2)
  expect(
    within(steps[0] as HTMLElement).getByRole("button", { name: "The new lines" }),
  ).toBeTruthy()
  expect(within(steps[0] as HTMLElement).getByText("replaces").tagName).toBe("STRONG")
  expect(
    within(steps[0] as HTMLElement).getByRole("button", { name: "src/a.ts:11-12" }),
  ).toBeTruthy()
  expect(
    within(steps[1] as HTMLElement).getByRole("button", { name: "src/before.ts:2 (old)" }),
  ).toBeTruthy()
})

it("opens the first anchor of a step at its lines, and a renamed file by its old path", async () => {
  renderBrowser(worktree({ explanation: explanation() }))
  const pane = await walkthrough()

  fireEvent.click(within(pane).getByRole("button", { name: "The new lines" }))
  await waitFor(() => expect(marked()).toEqual(["added line", "more lines"]))

  fireEvent.click(within(pane).getByRole("button", { name: "The rename" }))
  // Old line 2 is `second kept`, which is line 3 of the new file.
  await waitFor(() => expect(marked()).toEqual(["second kept"]))
  expect(picked("after.ts renamed from src/before.ts")).toBe(true)
})

it("moves from step to step with Previous and Next, stopping at each end", async () => {
  renderBrowser(worktree({ explanation: explanation() }))
  const pane = await walkthrough()
  const previous = within(pane).getByRole("button", { name: "Previous step" }) as HTMLButtonElement
  const next = within(pane).getByRole("button", { name: "Next step" }) as HTMLButtonElement
  const current = () =>
    stepsOf(pane).findIndex((step) => step.getAttribute("aria-current") === "step")
  expect(previous.disabled).toBe(true)

  fireEvent.click(next)
  expect(current()).toBe(0)
  expect(previous.disabled).toBe(true)
  fireEvent.click(next)
  expect(current()).toBe(1)
  expect(next.disabled).toBe(true)
  await waitFor(() => expect(marked()).toEqual(["second kept"]))
  fireEvent.click(previous)
  expect(current()).toBe(0)
  await waitFor(() => expect(marked()).toEqual(["added line", "more lines"]))
})

it("opens a path:line reference of a body at that line, and leaves an unknown path as text", async () => {
  const scrolled = vi.fn()
  Object.defineProperty(Element.prototype, "scrollIntoView", {
    configurable: true,
    value: scrolled,
  })
  renderBrowser(worktree({ explanation: explanation() }))
  const pane = await walkthrough()
  expect(within(pane).queryByRole("button", { name: "nowhere.ts:3" })).toBeNull()
  expect(within(pane).getByText("nowhere.ts:3").tagName).toBe("CODE")

  fireEvent.click(within(pane).getByRole("button", { name: "README.md:2" }))
  await waitFor(() =>
    expect(document.querySelector("[data-marked]")?.textContent?.trim()).toBe("line two"),
  )

  fireEvent.click(within(pane).getByRole("button", { name: "src/a.ts:11" }))
  await waitFor(() => expect(marked()).toEqual(["added line"]))
})

it("shows why an explanation failed, and explains again", async () => {
  const stub = worktree({
    explanation: explanation({ status: "failed", steps: [], error: "the agent quit early" }),
    start: explanation({ id: "explanation-2", status: "running", steps: [] }),
  })
  renderBrowser(stub)
  const pane = await walkthrough()
  expect(within(pane).getByText("the agent quit early")).toBeTruthy()

  fireEvent.click(within(pane).getByRole("button", { name: "Explain again" }))

  expect(await screen.findByText(/Explaining the change/)).toBeTruthy()
  expect(stub.posted).toEqual([`${PREFIX}/explanations`])
})

it("says the change moved where the head is not the one explained, and explains again", async () => {
  const stub = worktree({
    explanation: explanation({ head_sha: "c".repeat(40) }),
    start: explanation({ id: "explanation-2", status: "running", steps: [] }),
  })
  renderBrowser(stub)
  const pane = await walkthrough()
  expect(within(pane).getByText(/The change moved/)).toBeTruthy()

  fireEvent.click(within(pane).getByRole("button", { name: "Explain again" }))

  expect(await screen.findByText(/Explaining the change/)).toBeTruthy()
})

it("shows neither a notice nor a pane it has no reason for", async () => {
  renderBrowser(worktree({ explanation: explanation() }))
  const pane = await walkthrough()

  expect(within(pane).queryByText(/The change moved/)).toBeNull()
  expect(within(pane).queryByRole("button", { name: "Explain again" })).toBeNull()
})
