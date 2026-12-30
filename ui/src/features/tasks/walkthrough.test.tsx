// @vitest-environment jsdom

/**
 * The control of the worktree browser that explains a change, and the steps of
 * an explanation: a card for each, in the diff at its lines, the control that
 * moves over them, and the mark of each file they are about.
 */

import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react"
import { afterEach, beforeEach, expect, it, vi } from "vitest"

import type { ExplanationDto } from "@/api"
import { dispatchDomainEvent } from "@/events/dispatch"
import { useSettingsStore } from "@/stores/settings"
import { daemonFetch, errorResponse, renderScreen } from "@/test/harness"
import { CATALOG, option } from "@/test/pin-picker-kit"
import { aWorktree, stubWorktree, type WorktreeStub } from "@/test/worktree"
import { WorktreeBrowser } from "./worktree-browser"
import type { WorktreeSubject } from "./worktree-queries"

const TASK_ID = "01JTASK0000000000000000001"
const PREFIX = `/v1/tasks/${TASK_ID}`
const HEAD = "a".repeat(40)
const SONNET = "claude-agent-acp:claude-sonnet-5"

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
    model: SONNET,
    effort: "high",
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
    models: CATALOG,
    ...overrides,
  })
}

const TASK = { kind: "task", id: TASK_ID, host: "local" } as const
const REQUEST = { kind: "pull_request", id: "pull-42", host: "local" } as const

function renderBrowser(stub: WorktreeStub, subject: WorktreeSubject = TASK) {
  stubWorktree(subject.kind === "task" ? PREFIX : `/v1/pull-requests/${subject.id}`, stub)
  return renderScreen(<WorktreeBrowser subject={subject} />, {
    route: `/goals?task=${TASK_ID}&tab=diff`,
  })
}

const explain = () => screen.findByRole("button", { name: "Explain" })
const notice = () => screen.findByRole("region", { name: "Explanation" })
const card = (name: string) => screen.findByRole("article", { name })
const bar = () => screen.findByRole("group", { name: "Steps" })
/** The control while it holds no steps. */
const control = () => screen.findByRole("group", { name: "Explanation control" })
const button = (name: string) => screen.getByRole("button", { name }) as HTMLButtonElement
const marked = () =>
  [...document.querySelectorAll(".cm-focusLine")].map((line) => line.textContent?.trim())
const picked = (name: string) => button(name).getAttribute("aria-current") === "true"
/** Whether `first` is drawn above `second`. */
const above = (first: Element, second: Element) =>
  first.compareDocumentPosition(second) === Node.DOCUMENT_POSITION_FOLLOWING

/** The element of each `scrollIntoView`, in order. */
function stubScroll(): Element[] {
  return vi.spyOn(Element.prototype, "scrollIntoView").mockImplementation(() => {}).mock
    .contexts as Element[]
}

/** The popover of the control, open on the picker of the next explanation. */
const picker = () => screen.findByRole("dialog", { name: "Explain the change" })
const start = () => button("Start explanation")

/** Pick a model of the open picker, and one of its efforts, as a user does. */
async function pick(model: string, effort: string) {
  fireEvent.click(within(await picker()).getByRole("button", { name: "Model to explain with" }))
  await screen.findByRole("listbox", { name: "Agents" })
  await waitFor(() => fireEvent.click(option("Agents", model.split(":")[0] as string)))
  fireEvent.click(option("Models", model))
  fireEvent.click(option("Efforts", effort))
}

beforeEach(() => useSettingsStore.setState({ explainModel: "", explainEffort: "" }))
afterEach(() => void vi.restoreAllMocks())

it("starts no explanation of a task until a model is picked, then shows it running", async () => {
  const stub = worktree({ start: explanation({ status: "running", steps: [] }) })
  const { location } = renderBrowser(stub)

  fireEvent.click(await explain())
  await picker()
  // The first use has no pick.
  expect(screen.getByText("Choose a model")).toBeTruthy()
  expect(start().disabled).toBe(true)
  await pick(SONNET, "low")
  expect(stub.posted).toEqual([])
  fireEvent.click(start())

  expect((await screen.findByRole("status")).textContent).toContain("Explaining")
  const running = await control()
  expect(stub.posted).toEqual([
    { path: `${PREFIX}/explanations`, body: { model: SONNET, effort: "low" } },
  ])
  // One control, with no notice row and no popover left open.
  expect(screen.queryByRole("button", { name: "Explain" })).toBeNull()
  expect(screen.queryByRole("region", { name: "Explanation" })).toBeNull()
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
  fireEvent.click(within(running).getByRole("link", { name: "Explainer session" }))
  expect(location.url).toContain("session=session-explainer")
  expect(location.url).toContain("tab=sessions")
})

it("opens the picker on the model and the effort of the last start", async () => {
  const stub = worktree({ start: explanation() })
  renderBrowser(stub)
  fireEvent.click(await explain())
  await pick(SONNET, "low")
  fireEvent.click(start())
  // The daemon kept one of this pick: its steps show at once.
  expect(within(await bar()).getByText("2 steps")).toBeTruthy()
  cleanup()

  renderBrowser(stub, REQUEST)
  fireEvent.click(await explain())
  const pane = await picker()
  expect(within(pane).getByRole("button", { name: "Model to explain with" }).textContent).toContain(
    "claude-sonnet-5 · low",
  )
  fireEvent.click(start())
  await waitFor(() => expect(stub.posted).toHaveLength(2))
  expect(stub.posted[1]).toEqual({
    path: "/v1/pull-requests/pull-42/explanations",
    body: { model: SONNET, effort: "low" },
  })
})

it("remembers a start whose answer comes after the reader left the panel", async () => {
  let answer: (started: ExplanationDto) => void = () => {}
  const stub = worktree({
    start: new Promise((resolve) => {
      answer = resolve
    }),
  })
  renderBrowser(stub)
  fireEvent.click(await explain())
  await pick(SONNET, "low")
  fireEvent.click(start())
  await waitFor(() => expect(stub.posted).toHaveLength(1))
  cleanup()
  expect(useSettingsStore.getState().explainModel).toBe("")

  answer(explanation({ status: "running", steps: [] }))
  await waitFor(() => expect(useSettingsStore.getState().explainModel).toBe(SONNET))
  expect(useSettingsStore.getState().explainEffort).toBe("low")
})

it("offers the models of the host of the panel", async () => {
  renderBrowser(worktree())
  await explain()
  const models = () =>
    daemonFetch.mock.calls.filter(([input]) =>
      new URL((input as Request).url).pathname.endsWith("/v1/models"),
    )
  expect(models()).toHaveLength(0)

  fireEvent.click(await explain())
  fireEvent.click(within(await picker()).getByRole("button", { name: "Model to explain with" }))

  await waitFor(() => expect(option("Agents", "codex-acp")).toBeTruthy())
  expect(models()).toHaveLength(1)
})

it("shows the daemon's sentence when a start answers 409, and keeps the pick", async () => {
  renderBrowser(worktree({ start: "an explanation of this change runs already" }))

  fireEvent.click(await explain())
  await pick(SONNET, "low")
  fireEvent.click(start())

  const pane = await picker()
  expect(await within(pane).findByText("an explanation of this change runs already")).toBeTruthy()
  expect(within(pane).getByText("claude-sonnet-5")).toBeTruthy()
  // A refused start is no last start.
  expect(useSettingsStore.getState().explainModel).toBe("")
})

it.each([
  { order: "after the end of the run", ends: true },
  { order: "before the end of the run", ends: false },
])("keeps the pick of a start refused $order", async ({ ends }) => {
  let answer: (refusal: string) => void = () => {}
  const stub = worktree({
    start: new Promise((resolve) => {
      answer = resolve
    }),
  })
  const { queryClient } = renderBrowser(stub)
  const tell = (overrides: Partial<ExplanationDto>) =>
    act(async () => {
      dispatchDomainEvent(queryClient, "local", {
        event: "explanation_updated",
        data: explanation({ steps: [], ...overrides }),
      })
    })
  fireEvent.click(await explain())
  await pick(SONNET, "low")
  fireEvent.click(start())
  await waitFor(() => expect(stub.posted).toHaveLength(1))

  // The daemon stores the explanation before its agent refuses the model.
  await tell({ status: "running" })
  expect(await screen.findByText(/Explaining/)).toBeTruthy()
  const failed = { status: "failed", error: "the agent does not run it" } as const
  if (ends) await tell(failed)
  await act(async () => answer("the agent does not run it"))
  if (!ends) await tell(failed)

  const pane = await picker()
  expect(await within(pane).findByText("the agent does not run it")).toBeTruthy()
  expect(within(pane).getByRole("button", { name: "Model to explain with" }).textContent).toContain(
    "claude-sonnet-5 · low",
  )
  expect(start().disabled).toBe(false)
  expect(useSettingsStore.getState().explainModel).toBe("")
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

  const pane = await notice()
  expect(within(pane).getByText(/the store is closed/)).toBeTruthy()
  expect(within(pane).getByRole("button", { name: /Retry|Try again/ })).toBeTruthy()
})

it("shows neither a notice nor a step bar for a change with no explanation", async () => {
  renderBrowser(worktree())

  // The action shows once the `404` is read, so both had their answer too.
  await explain()

  expect(screen.queryByRole("region", { name: "Explanation" })).toBeNull()
  expect(screen.queryByRole("group", { name: "Steps" })).toBeNull()
})

it("counts one step in the singular", async () => {
  const [only] = explanation().steps
  renderBrowser(worktree({ explanation: explanation({ steps: only ? [only] : [] }) }))

  expect(within(await bar()).getByText("1 step")).toBeTruthy()
})

it.each([
  { of: "a task", subject: TASK },
  { of: "a request", subject: REQUEST },
])(
  "shows a step of $of as a card above its first line, with no pane of steps",
  async ({ subject }) => {
    renderBrowser(worktree({ explanation: explanation() }), subject)

    const step = await card("The new lines")
    expect(within(step).getByText("The new lines")).toBeTruthy()
    expect(within(step).getByText("replaces").tagName).toBe("STRONG")
    expect(step.closest(".cm-editor")).toBeTruthy()
    expect(above(step, screen.getByText("added line"))).toBe(true)
    expect(above(screen.getByText("keep"), step)).toBe(true)
    // The card of another file is not on show, and no list holds it.
    expect(screen.getAllByRole("article")).toHaveLength(1)
    expect(screen.queryByText("The rename")).toBeNull()
    expect(screen.queryByRole("region", { name: "Explanation" })).toBeNull()
  },
)

it("shows the card of a step at each of its anchors", async () => {
  const anchors = [
    { path: "src/a.ts", start_line: 10, end_line: 10, side: "new" as const },
    { path: "src/a.ts", start_line: 12, end_line: 12, side: "new" as const },
    { path: "src/after.ts", start_line: 2, end_line: 2, side: "new" as const },
  ]
  renderBrowser(
    worktree({ explanation: explanation({ steps: [{ title: "Wide", body: "All.", anchors }] }) }),
  )

  const [first, second, ...more] = await screen.findAllByRole("article", { name: "Wide" })
  expect(more).toEqual([])
  expect(above(first as Element, screen.getByText("keep"))).toBe(true)
  expect(above(screen.getByText("added line"), second as Element)).toBe(true)
  expect(above(second as Element, screen.getByText("more lines"))).toBe(true)

  fireEvent.click(button("after.ts renamed from src/before.ts"))
  await waitFor(() => expect(screen.getByText("inserted")).toBeTruthy())
  expect(screen.getAllByRole("article", { name: "Wide" })).toHaveLength(1)
})

it("shows the card above the file for a line the diff leaves out and a file with no diff", async () => {
  const scrolled = stubScroll()
  const at = (path: string, start_line: number) => [
    { path, start_line, end_line: start_line, side: "new" as const },
  ]
  const steps = [
    { title: "Far away", body: "Line 90.", anchors: at("src/a.ts", 90) },
    { title: "Left alone", body: "Not changed.", anchors: at("README.md", 2) },
  ]
  renderBrowser(worktree({ explanation: explanation({ steps }) }))

  const far = await card("Far away")
  expect(far.closest(".cm-editor")).toBeNull()
  expect(above(far, screen.getByText("keep"))).toBe(true)

  fireEvent.click(button("Next step"))
  await waitFor(() => expect(scrolled.at(-1)?.contains(far)).toBe(true))
  fireEvent.click(button("Next step"))

  const alone = await card("Left alone")
  await waitFor(() => expect(scrolled.at(-1)?.contains(alone)).toBe(true))
  const code = document.querySelector("[data-code-block]") as Element
  expect(code.textContent).toContain("line two")
  expect(above(alone, code)).toBe(true)
})

it("shows a step of no file above the file on show while the bar is on it", async () => {
  const [first] = explanation().steps
  const steps = [...(first ? [first] : []), { title: "In short", body: "The end.", anchors: [] }]
  renderBrowser(worktree({ explanation: explanation({ steps }) }))
  await card("The new lines")
  expect(screen.queryByText("In short")).toBeNull()

  fireEvent.click(button("Next step"))
  fireEvent.click(button("Next step"))

  expect(above(await card("In short"), await screen.findByText("keep"))).toBe(true)
  expect(picked("a.ts modified")).toBe(true)
})

it("moves from step to step with Previous and Next, stopping at each end", async () => {
  const scrolled = stubScroll()
  renderBrowser(worktree({ explanation: explanation() }))
  const steps = await bar()
  expect(within(steps).getByText("2 steps")).toBeTruthy()
  expect(button("Previous step").disabled).toBe(true)

  fireEvent.click(button("Next step"))
  expect(within(steps).getByText("Step 1 of 2")).toBeTruthy()
  expect(button("Previous step").disabled).toBe(true)
  await waitFor(() => expect(marked()).toEqual(["added line", "more lines"]))
  const first = await card("The new lines")
  expect(first.getAttribute("aria-current")).toBe("step")
  await waitFor(() => expect(scrolled.at(-1)?.contains(first)).toBe(true))

  fireEvent.click(button("Next step"))
  expect(within(steps).getByText("Step 2 of 2")).toBeTruthy()
  expect(button("Next step").disabled).toBe(true)
  // Old line 2 is `second kept`, which is line 3 of the renamed file.
  await waitFor(() => expect(marked()).toEqual(["second kept"]))
  expect(picked("after.ts renamed from src/before.ts")).toBe(true)
  const second = await card("The rename")
  expect(above(second, screen.getByText("second kept"))).toBe(true)
  await waitFor(() => expect(scrolled.at(-1)?.contains(second)).toBe(true))

  fireEvent.click(button("Previous step"))
  expect(within(steps).getByText("Step 1 of 2")).toBeTruthy()
  await waitFor(() => expect(picked("a.ts modified")).toBe(true))
})

it("opens a path:line reference of a body at that line, and leaves an unknown path as text", async () => {
  const body = "See `README.md:2` and (src/before.ts:2) for why. Not `nowhere.ts:3`."
  const anchors = [{ path: "src/a.ts", start_line: 11, end_line: 11, side: "new" as const }]
  renderBrowser(
    worktree({ explanation: explanation({ steps: [{ title: "Why", body, anchors }] }) }),
  )
  const step = await card("Why")
  expect(within(step).queryByRole("button", { name: "nowhere.ts:3" })).toBeNull()
  expect(within(step).getByText("nowhere.ts:3").tagName).toBe("CODE")

  // The old path of a renamed file opens the file, at the line of its old side.
  fireEvent.click(within(step).getByRole("button", { name: "src/before.ts:2" }))
  await waitFor(() => expect(marked()).toEqual(["second kept"]))
  expect(picked("after.ts renamed from src/before.ts")).toBe(true)

  fireEvent.click(button("a.ts modified"))
  fireEvent.click(within(await card("Why")).getByRole("button", { name: "README.md:2" }))
  await waitFor(() =>
    expect(document.querySelector("[data-marked]")?.textContent?.trim()).toBe("line two"),
  )
})

it("shows why an explanation failed, and opens the picker to explain again", async () => {
  const stub = worktree({
    explanation: explanation({ status: "failed", steps: [], error: "the agent quit early" }),
    start: explanation({ id: "explanation-2", status: "running", steps: [] }),
  })
  useSettingsStore.setState({ explainModel: SONNET, explainEffort: "" })
  renderBrowser(stub)
  const pane = await notice()
  expect(within(pane).getByText("the agent quit early")).toBeTruthy()

  fireEvent.click(within(pane).getByRole("button", { name: "Explain again" }))
  await picker()
  expect(stub.posted).toEqual([])
  fireEvent.click(start())

  expect(await screen.findByText(/Explaining/)).toBeTruthy()
  expect(stub.posted.map((each) => each.body)).toEqual([{ model: SONNET }])
})

it("says the change moved where the head is not the one explained, and marks the control", async () => {
  renderBrowser(worktree({ explanation: explanation({ head_sha: "c".repeat(40) }) }))
  const pane = await notice()
  expect(within(pane).getByText(/The change moved/)).toBeTruthy()
  const open = within(await bar()).getByRole("button", { name: /2 steps$/ })
  expect(within(open).getByRole("img", { name: "Outdated" })).toBeTruthy()
  expect(open.className).not.toContain("bg-primary")

  // The steps stay to read, and Explain again opens the picker in their place.
  fireEvent.click(open)
  await screen.findByRole("dialog", { name: "Steps of the explanation" })
  fireEvent.click(within(pane).getByRole("button", { name: "Explain again" }))
  await picker()
})

it("marks the control of a failed explanation of an earlier head, and keeps its reason", async () => {
  const failed = explanation({ status: "failed", steps: [], error: "the agent quit early" })
  renderBrowser(worktree({ explanation: { ...failed, head_sha: "c".repeat(40) } }))
  const pane = await notice()
  expect(within(pane).getByText("the agent quit early")).toBeTruthy()
  expect(within(pane).getByText(/The change moved/)).toBeTruthy()
  const open = within(await control()).getByRole("button", { name: /Explain$/ })
  expect(within(open).getByRole("img", { name: "Outdated" })).toBeTruthy()

  fireEvent.click(within(pane).getByRole("button", { name: "Explain again" }))
  await picker()
  cleanup()

  // One of the head on show is not outdated.
  renderBrowser(worktree({ explanation: failed }))
  expect(within(await control()).queryByRole("img", { name: "Outdated" })).toBeNull()
})

it("fills the control of an explanation of the head on show with the accent", async () => {
  renderBrowser(worktree({ explanation: explanation() }))
  for (const each of within(await bar()).getAllByRole("button")) {
    expect(each.className).toContain("bg-primary")
  }
  expect(screen.queryByRole("button", { name: "Explain" })).toBeNull()
})

it("lists what the explanation ran on and its steps, and goes to the one picked", async () => {
  const scrolled = stubScroll()
  renderBrowser(worktree({ explanation: explanation() }))
  const steps = await bar()
  fireEvent.click(button("Next step"))
  fireEvent.click(within(steps).getByRole("button", { name: "Step 1 of 2" }))

  const pane = await screen.findByRole("dialog", { name: "Steps of the explanation" })
  for (const fact of [SONNET, "high", "aaaaaaaaaa"]) {
    expect(within(pane).getByText(fact)).toBeTruthy()
  }
  const rows = within(within(pane).getByRole("list", { name: "Steps" })).getAllByRole("button")
  expect(rows.map((row) => row.textContent)).toEqual([
    "1The new linessrc/a.ts",
    "2The renamesrc/before.ts",
  ])
  expect(rows.map((row) => row.getAttribute("aria-current"))).toEqual(["step", null])

  fireEvent.click(rows[1] as HTMLElement)
  expect(within(steps).getByText("Step 2 of 2")).toBeTruthy()
  await waitFor(() => expect(marked()).toEqual(["second kept"]))
  expect(picked("after.ts renamed from src/before.ts")).toBe(true)
  const second = await card("The rename")
  await waitFor(() => expect(scrolled.at(-1)?.contains(second)).toBe(true))
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
})

it("explains with another model from the list of the steps", async () => {
  const stub = worktree({
    explanation: explanation(),
    start: explanation({ id: "explanation-2", status: "running", steps: [] }),
  })
  renderBrowser(stub)
  fireEvent.click(within(await bar()).getByRole("button", { name: "2 steps" }))
  fireEvent.click(await screen.findByRole("button", { name: "Explain with another model" }))

  await pick("codex-acp:gpt-5.5", "high")
  fireEvent.click(start())

  await screen.findByRole("status")
  expect(stub.posted.map((each) => each.body)).toEqual([
    { model: "codex-acp:gpt-5.5", effort: "high" },
  ])
})

it("marks each file of the tree that a step is about", async () => {
  const at = (path: string) => [{ path, start_line: 1, end_line: 1, side: "new" as const }]
  const steps = [
    { title: "All", body: "The whole.", anchors: [] },
    { title: "One", body: "One.", anchors: at("src/a.ts") },
    { title: "Two", body: "Two.", anchors: [...at("src/a.ts"), ...at("README.md")] },
  ]
  renderBrowser(worktree({ explanation: explanation({ steps }) }))
  await bar()

  const files = screen.getByRole("navigation", { name: "Files of the change" })
  const lamps = () =>
    within(files)
      .getAllByRole("img")
      .map((lamp) => lamp.getAttribute("aria-label"))
  expect(lamps()).toEqual(["Explained in step 2, 3"])
  const lamp = within(files).getByRole("img", { name: "Explained in step 2, 3" })
  expect(button("a.ts modified").getAttribute("aria-describedby")).toBe(lamp.id)

  fireEvent.click(button("All files"))
  expect(lamps().sort()).toEqual(["Explained in step 2, 3", "Explained in step 3"])
  expect(button("README.md").getAttribute("aria-describedby")).toBeTruthy()
  expect(button("after.ts renamed from src/before.ts").hasAttribute("aria-describedby")).toBe(false)
})

it("numbers each card of a step, with a lamp and an accent edge", async () => {
  renderBrowser(worktree({ explanation: explanation() }))
  const step = await card("The new lines")
  const title = within(step).getByRole("heading", { name: "The new lines" })
  const row = title.parentElement as HTMLElement
  expect(within(row).getByText("1/2")).toBeTruthy()
  expect(row.querySelector(".lucide-lightbulb")).toBeTruthy()
  expect(step.className).toContain("border-l-primary")
})

it("moves to a step on the one blank line that replaced the text of a file", async () => {
  const scrolled = stubScroll()
  const blank = `diff --git a/src/a.ts b/src/a.ts
--- a/src/a.ts
+++ b/src/a.ts
@@ -1 +1 @@
-all the text
+
`
  const anchors = [{ path: "src/a.ts", start_line: 1, end_line: 1, side: "new" as const }]
  const steps = [{ title: "Emptied", body: "Nothing is left.", anchors }]
  renderBrowser(worktree({ diffs: { "src/a.ts": blank }, explanation: explanation({ steps }) }))
  const step = await card("Emptied")
  expect(step.closest(".cm-editor")).toBeTruthy()
  expect(above(screen.getByText("all the text"), step)).toBe(true)

  fireEvent.click(button("Next step"))

  await waitFor(() => expect(scrolled.at(-1)?.contains(step)).toBe(true))
  expect(document.querySelectorAll(".cm-focusLine")).toHaveLength(1)
})
