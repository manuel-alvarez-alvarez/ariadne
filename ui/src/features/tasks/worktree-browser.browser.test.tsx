/**
 * The worktree browser in real layout, in Chromium and WebKit: what jsdom
 * cannot lay out. A request to open a file at a line range brings that range
 * into view inside the pane that scrolls, a step of the walkthrough brings its
 * card there, a card in the diff is as wide as the part of the diff that shows,
 * and the expanded view keeps one size.
 */

import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react"
import type { ComponentProps } from "react"
import { MemoryRouter } from "react-router-dom"
import { afterEach, expect, it } from "vitest"
import { userEvent } from "vitest/browser"

import { TooltipProvider } from "@/components/ui/tooltip"
import { daemonFetch } from "@/test/browser-setup"
import { WorktreeBrowser } from "./worktree-browser"

type WorktreeOpen = NonNullable<ComponentProps<typeof WorktreeBrowser>["open"]>

const LINES = Array.from({ length: 300 }, (_, index) => `const line${index + 1} = ${index + 1}`)

const LONG = `const long = "${"x".repeat(400)}"`
const DIFF = [
  "diff --git a/src/big.ts b/src/big.ts",
  "new file mode 100644",
  "--- /dev/null",
  "+++ b/src/big.ts",
  "@@ -0,0 +1,301 @@",
  ...[LONG, ...LINES].map((line) => `+${line}`),
  "",
].join("\n")

/** Tall cards, so a place that leaves one out is far off. */
const PROSE = Array.from({ length: 12 }, () => "What the lines below do, and why.").join("\n\n")
const aStep = (title: string, line: number, side: "old" | "new" = "new") => ({
  title,
  body: PROSE,
  anchors: [{ path: "src/big.ts", start_line: line, end_line: line, side }],
})
const STEPS = [1, 120, 121, 250].map((line, index) => aStep(`Card ${index + 1}`, line))
const MODEL = {
  id: "codex-acp:gpt-5.5",
  agent_id: "codex-acp",
  description: null,
  efforts: [],
  enabled: true,
  rank: null,
}
const COMMENT = {
  id: "rc-1",
  pull_request_id: "pull-1",
  thread_id: "thread-1",
  kind: "review_comment",
  author_login: "ana",
  author_is_bot: false,
  body: `Why? ${"a long remark on the line above ".repeat(12)}`,
  path: "src/big.ts",
  line: 1,
  created_at: "2026-12-28T10:00:00Z",
  answered: false,
  resolved: false,
}

function json(body: unknown): Response {
  return new Response(JSON.stringify(body), { headers: { "content-type": "application/json" } })
}

function mount({
  open,
  width = 560,
  explained = false,
  files = 1,
  explanation = {},
  steps = STEPS,
  diff = DIFF,
  comments = async () => [COMMENT],
}: {
  open?: WorktreeOpen
  width?: number
  /** The change is of one long file, with an explanation and a review thread. */
  explained?: boolean
  /** How many files of the tree the change is of. */
  files?: 1 | 2
  /**
   * What of the explanation is not as it is by default: done, of the head on
   * show. `null` is a change with none, and a function answers its read.
   */
  explanation?: Record<string, unknown> | null | (() => Promise<Response>)
  steps?: ReturnType<typeof aStep>[]
  diff?: string
  comments?: () => Promise<unknown[]>
}) {
  localStorage.clear()
  daemonFetch.mockImplementation(async (input) => {
    const url = new URL((input as Request).url)
    if (url.pathname.endsWith("/tree")) {
      return json({
        base_sha: "b".repeat(40),
        head_sha: "a".repeat(40),
        entries: [
          { path: "src/big.ts", kind: "file", ...(explained && { change: "added" }) },
          { path: "src/small.ts", kind: "file", ...(files === 2 && { change: "added" }) },
        ],
      })
    }
    if (url.pathname.endsWith("/explanation")) {
      if (!explained || explanation === null) return new Response("{}", { status: 404 })
      if (typeof explanation === "function") return explanation()
      return json({
        id: "explanation-1",
        subject_kind: "task",
        subject_id: "task-1",
        head_sha: "a".repeat(40),
        session_id: "session-1",
        model: "codex-acp:gpt-5.5",
        status: "done",
        steps,
        created_at: "2026-12-28T10:00:00Z",
        ...explanation,
      })
    }
    if (url.pathname === "/v1/models") return json([MODEL])
    if (url.pathname === "/v1/acp-agents") return json([])
    if (url.pathname === "/v1/pull-requests") {
      return json({ pull_requests: explained ? [{ id: "pull-1" }] : [], next_cursor: null })
    }
    if (url.pathname.endsWith("/comments")) return json(await comments())
    if (url.pathname.endsWith("/diff")) {
      return new Response(url.searchParams.has("stat") ? "" : diff, {
        headers: { "content-type": "text/plain" },
      })
    }
    const path = url.searchParams.get("path")
    return json({
      binary: false,
      head_sha: "a".repeat(40),
      path,
      size: 9000,
      text: path === "src/small.ts" ? "const small = 1" : LINES.join("\n"),
      truncated: false,
    })
  })
  render(
    <QueryClientProvider
      client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
    >
      <MemoryRouter>
        <TooltipProvider delay={0}>
          <div data-testid="box" style={{ width, height: 240, overflowY: "auto" }}>
            <WorktreeBrowser subject={{ kind: "task", id: "task-1", host: "local" }} open={open} />
          </div>
        </TooltipProvider>
      </MemoryRouter>
    </QueryClientProvider>,
  )
}

afterEach(cleanup)

/** End the enter animation, which a busy WebKit can hold for seconds, and leave the box at its size. */
function settle(dialog: HTMLElement) {
  for (const animation of dialog.getAnimations()) animation.finish()
  expect(dialog.getAnimations()).toEqual([])
}

it("brings the opened line range into view in the box that scrolls", async () => {
  mount({ open: { path: "src/big.ts", start: 200, end: 202 } })

  await expect
    .poll(() => document.querySelector('[data-line="200"]')?.textContent)
    .toContain("const line200 = 200")
  const line = document.querySelector('[data-line="200"]') as HTMLElement
  const box = screen.getByTestId("box")
  await expect
    .poll(() => {
      const at = line.closest("[data-line]")?.getBoundingClientRect()
      const frame = box.getBoundingClientRect()
      return at ? at.top >= frame.top && at.bottom <= frame.bottom : false
    })
    .toBe(true)
  // The box moved: the file is 300 lines and only 240 pixels of it show.
  expect(box.scrollTop).toBeGreaterThan(1000)
  expect(line.closest("[data-line]")?.hasAttribute("data-marked")).toBe(true)
})

it("brings the card of each step to the top of the box that scrolls", async () => {
  mount({ explained: true })
  await screen.findByRole("article", { name: "Card 1" })
  const box = screen.getByTestId("box")
  const top = (name: string) => {
    const card = screen.queryByRole("article", { name })
    return card ? card.getBoundingClientRect().top - box.getBoundingClientRect().top : undefined
  }

  const visit = async (go: string, name: string) => {
    fireEvent.click(screen.getByRole("button", { name: go }))
    // The top of the card, less the padding of its block.
    await expect.poll(() => top(name)).toBeGreaterThanOrEqual(-1)
    await expect.poll(() => top(name)).toBeLessThan(16)
  }
  for (const name of ["Card 1", "Card 2", "Card 3", "Card 4"]) await visit("Next step", name)
  for (const name of ["Card 3", "Card 2", "Card 1"]) await visit("Previous step", name)
})

it.each([
  { width: 1000, wrap: false },
  { width: 560, wrap: false },
  { width: 560, wrap: true },
])(
  "keeps a card as wide as the diff that shows, at $width px with wrap $wrap",
  async ({ width, wrap }) => {
    mount({ explained: true, width })
    const step = await screen.findByRole("article", { name: "Card 1" })
    const thread = await screen.findByRole("region", { name: /Review thread/ })
    const toggle = screen.getByRole("button", { name: "Wrap" })
    if (toggle.getAttribute("aria-pressed") !== String(wrap)) fireEvent.click(toggle)
    const scroller = document.querySelector(".cm-scroller") as HTMLElement
    const gutters = document.querySelector(".cm-gutters") as HTMLElement
    await expect.poll(() => scroller.scrollWidth > scroller.clientWidth).toBe(!wrap)

    const inside = () => {
      const frame = scroller.getBoundingClientRect()
      return [step, thread].map((card) => {
        const at = card.getBoundingClientRect()
        const left = at.left - frame.left - gutters.offsetWidth
        return left >= 0 && left < 20 && frame.right - at.right >= 0 && frame.right - at.right < 20
      })
    }
    await expect.poll(inside).toEqual([true, true])
    // A sideways scroll moves the code, and leaves the cards where they are.
    scroller.scrollLeft = 300
    await expect.poll(() => scroller.scrollLeft).toBe(wrap ? 0 : 300)
    await expect.poll(inside).toEqual([true, true])
    // The thread stands below its line and above the next: no text lies over another.
    const line = (text: string) =>
      [...document.querySelectorAll(".cm-line")]
        .find((each) => each.textContent?.startsWith(text))
        ?.getBoundingClientRect() as DOMRect
    const at = thread.getBoundingClientRect()
    expect(step.getBoundingClientRect().bottom).toBeLessThanOrEqual(line("const long").top)
    expect(at.top).toBeGreaterThanOrEqual(line("const long").bottom)
    expect(at.bottom).toBeLessThanOrEqual(line("const line1 =").top)
  },
)

it("shows no walkthrough around the browser, in the panel and in the expanded view", async () => {
  mount({ explained: true, width: 1000 })
  await screen.findByRole("article", { name: "Card 1" })
  const rect = (element: Element | null) => (element as Element).getBoundingClientRect()
  const files = () => screen.getByRole("navigation", { name: "Files of the change" })
  const toolbar = () => rect(screen.getByTestId("diff-toolbar"))
  /** Every card and every title of a step is inside the editor. */
  const strays = () =>
    [...document.querySelectorAll("article, h3")].filter((each) => !each.closest(".cm-editor"))

  const box = screen.getByTestId("box")
  expect(strays()).toEqual([])
  expect(files().offsetWidth).toBe(box.clientWidth)
  // The gap of the browser alone is between the toolbar and the files.
  expect(rect(files()).top - toolbar().bottom).toBeLessThanOrEqual(24)
  const editor = document.querySelector(".cm-editor") as HTMLElement
  // The border of the file on each side.
  expect(editor.offsetWidth).toBe(box.clientWidth - 2)

  fireEvent.click(screen.getByRole("button", { name: "Expand the diff" }))
  const dialog = await screen.findByRole("dialog")
  await within(dialog).findByRole("article", { name: "Card 1" })
  settle(dialog)

  expect(strays()).toEqual([])
  const pane = rect(within(dialog).getByTestId("diff-scroll"))
  expect(rect(files()).top - toolbar().bottom).toBeLessThanOrEqual(24)
  expect(pane.top).toBe(rect(files()).top)
  // The files and the diff take the width of the dialog, less its padding.
  expect(rect(files()).left - rect(dialog).left).toBeLessThanOrEqual(24)
  expect(rect(dialog).right - pane.right).toBeLessThanOrEqual(24)
  expect(pane.left - rect(files()).right).toBeLessThanOrEqual(16)
})

/** The narrowest inspector is 24rem; its border and its padding take 33 pixels. */
const NARROWEST = 24 * 16 - 33
/** The inspector as it opens the first time. */
const DEFAULT = 576 - 33

/**
 * The width from which the toolbar is one row: 28rem. Before the explanation
 * had one control, a change of one file had one row from 465 px, and one with
 * no changes from 454 px. So no change has more rows than it had.
 */
const ONE_ROW = 448
/** From the narrowest inspector to past the widest toolbar, and each side of a wrap. */
const WIDTHS = [
  ...Array.from({ length: 26 }, (_, index) => NARROWEST + index * 16),
  ONE_ROW - 1,
  ONE_ROW,
  450,
  ...Array.from({ length: 8 }, (_, index) => 465 + index),
  DEFAULT,
].sort((one, other) => one - other)

const never = () => new Promise<never>(() => {})
const RUNNING = { status: "running", steps: [] }
const FAILED = { status: "failed", steps: [], error: "it quit" }
const OLD_HEAD = { head_sha: "c".repeat(40) }

/**
 * Every state of the control: what the daemon answers, and what the control
 * then says. The first one is of a change with no explanation, and each other
 * one has the same toolbar at each width.
 */
const STATES: {
  state: string
  says: RegExp
  change: Parameters<typeof mount>[0]
  /** How many times the reader goes to the next step. */
  next?: number
  /** The notice row of the state is under the toolbar. */
  notice?: boolean
}[] = [
  { state: "no", says: /^Explain$/, change: { explanation: null } },
  { state: "an unread", says: /^$/, change: { explanation: never } },
  { state: "a running", says: /^Explaining…$/, change: { explanation: RUNNING } },
  { state: "a done", says: /^12 steps$/, change: {} },
  { state: "a read", says: /^Step 12 of 12$/, change: {}, next: 12 },
  {
    state: "a read, with comments to come,",
    says: /^Step 12 of 12$/,
    change: { comments: never },
    next: 12,
  },
  {
    state: "an outdated",
    says: /^Step 12 of 12$/,
    change: { explanation: OLD_HEAD },
    next: 12,
    notice: true,
  },
  { state: "a failed", says: /^Explain$/, change: { explanation: FAILED }, notice: true },
  {
    state: "a failed and outdated",
    says: /^Explain$/,
    change: { explanation: { ...FAILED, ...OLD_HEAD } },
    notice: true,
  },
]

const PLACES = [
  { files: 1, expanded: false },
  { files: 2, expanded: false },
  { files: 1, expanded: true },
] as const

it.each(STATES.flatMap((each) => PLACES.map((place) => ({ ...each, ...place }))))(
  "gives $state explanation no row and no pane at any width, with files $files and expanded $expanded",
  async ({ says, change, next = 0, notice = false, files: count, expanded }) => {
    const steps = Array.from({ length: 12 }, (_, index) => aStep(`Card ${index + 1}`, index + 1))
    mount({
      explained: true,
      files: count,
      steps,
      comments: async () => [],
      width: DEFAULT,
      ...change,
    })
    if (expanded) {
      const lift = await screen.findByRole("button", { name: "Expand the diff" })
      await expect.poll(() => (lift as HTMLButtonElement).disabled).toBe(false)
      fireEvent.click(lift)
      const dialog = await screen.findByRole("dialog")
      settle(dialog)
    }
    for (let at = 0; at < next; at += 1) {
      fireEvent.click(await screen.findByRole("button", { name: "Next step" }))
    }
    if (change?.explanation === never) await screen.findByLabelText("Loading explanation")
    else await screen.findByText(says)
    const reading = () => screen.queryByLabelText("Loading review comments") !== null
    await expect.poll(reading).toBe(change?.comments === never)

    const toolbar = screen.getByTestId("diff-toolbar")
    const files = screen.getByRole("navigation", { name: "Files of the change" })
    const frame = expanded ? screen.getByRole("dialog") : screen.getByTestId("box")
    // The dialog is as wide as the window, and its width would move over time.
    Object.assign(frame.style, { maxWidth: "none", transition: "none" })
    const inset = frame.offsetWidth - toolbar.offsetWidth
    const found = WIDTHS.map((width) => {
      frame.style.width = `${width + inset}px`
      const row = toolbar.firstElementChild as HTMLElement
      const between = files.getBoundingClientRect().top - toolbar.getBoundingClientRect().bottom
      return {
        width: toolbar.offsetWidth,
        height: toolbar.offsetHeight,
        inside: [row, ...row.children].every((each) => each.scrollWidth <= each.clientWidth),
        // The gap of the browser alone is between the toolbar and the files.
        apart: Math.round(between) > 12,
      }
    })
    // The width alone decides the height, and not the state.
    expect(found).toEqual(
      WIDTHS.map((width) => ({
        width,
        height: width < ONE_ROW ? 64 : 28,
        inside: true,
        apart: notice,
      })),
    )
  },
)

it("goes to the step picked in the list, with its card at the top of the box", async () => {
  mount({ explained: true })
  await screen.findByRole("article", { name: "Card 1" })
  await userEvent.click(screen.getByRole("button", { name: "4 steps" }))
  const list = await screen.findByRole("dialog", { name: "Steps of the explanation" })
  await userEvent.click(within(list).getByRole("button", { name: /Card 3/ }))

  const box = screen.getByTestId("box")
  const top = () => {
    const card = screen.queryByRole("article", { name: "Card 3" })
    return card ? card.getBoundingClientRect().top - box.getBoundingClientRect().top : undefined
  }
  await expect.poll(() => screen.queryByRole("dialog")).toBeNull()
  await frames()
  expect(top()).toBeGreaterThanOrEqual(-1)
  expect(top()).toBeLessThan(16)
})

it("keeps the picker open from Explain again until a model is picked in it", async () => {
  mount({ explained: true, explanation: { status: "failed", steps: [], error: "it quit" } })
  await userEvent.click(await screen.findByRole("button", { name: "Explain again" }))
  const pane = await screen.findByRole("dialog", { name: "Explain the change" })
  const start = () => within(pane).getByRole("button", { name: "Start explanation" })
  expect((start() as HTMLButtonElement).disabled).toBe(true)

  await userEvent.click(within(pane).getByRole("button", { name: "Model to explain with" }))
  await userEvent.click(await screen.findByRole("option", { name: "codex-acp:gpt-5.5" }))
  // Escape closes the inner popover alone.
  await userEvent.keyboard("{Escape}")
  await expect.poll(() => screen.queryByRole("listbox")).toBeNull()
  expect(pane.isConnected).toBe(true)
  await expect.poll(() => (start() as HTMLButtonElement).disabled).toBe(false)
})

/** Waits until the editor has measured and drawn: it does both in an animation frame. */
async function frames(count = 4): Promise<void> {
  for (let at = 0; at < count; at += 1) await new Promise(requestAnimationFrame)
}

/** The box of the line that starts with `text`, a deleted one included. */
function lineBox(text: string): DOMRect {
  const line = [...document.querySelectorAll(".cm-line, .cm-deletedLine")].find((each) =>
    each.textContent?.startsWith(text),
  )
  if (!line) throw new Error(`no line ${text}`)
  return line.getBoundingClientRect()
}

it("puts the card of a line that no hunk holds above the file, and brings it into view", async () => {
  mount({ explained: true, steps: [aStep("Near", 200), aStep("Far", 900)] })
  const far = await screen.findByRole("article", { name: "Far" })
  const file = document.querySelector(".cm-editor")?.closest("section") as HTMLElement
  expect(far.getBoundingClientRect().bottom).toBeLessThanOrEqual(file.getBoundingClientRect().top)
  const box = screen.getByTestId("box")
  const next = screen.getByRole("button", { name: "Next step" })
  const offset = (name: string) => {
    const card = screen.queryByRole("article", { name })
    return card
      ? Math.abs(card.getBoundingClientRect().top - box.getBoundingClientRect().top)
      : Number.POSITIVE_INFINITY
  }

  fireEvent.click(next)
  await expect.poll(() => offset("Near")).toBeLessThan(16)
  fireEvent.click(next)
  await expect.poll(() => offset("Far")).toBeLessThan(16)
})

it.each([
  { where: "below the first line in view", lineOf: (first: number) => first + 2 },
  { where: "just above the view", lineOf: (first: number) => first - 2 },
  { where: "far above the view", lineOf: () => 3 },
  { where: "above the file", lineOf: () => 900 },
])("keeps the reader's place when a comment arrives late $where", async ({ lineOf }) => {
  let answer: (comments: unknown[]) => void = () => {}
  const comments = new Promise<unknown[]>((resolve) => {
    answer = resolve
  })
  mount({ explained: true, steps: [aStep("Card", 1)], comments: () => comments })
  await screen.findByRole("article", { name: "Card" })
  const box = screen.getByTestId("box")
  // A box is as far as its content lets it: the editor takes its height in a later frame.
  await expect.poll(() => box.scrollHeight).toBeGreaterThan(4000)
  await frames()
  box.scrollTop = 2000
  // The lines around the place are drawn, and the place is at rest.
  const first = () => {
    const top = box.getBoundingClientRect().top
    return [...document.querySelectorAll(".cm-line")].find(
      (line) => line.getBoundingClientRect().top >= top,
    )
  }
  await expect.poll(() => first()?.textContent).toMatch(/^const line\d+ = /)
  await frames()
  const line = first() as Element
  const text = line.textContent
  const place = line.getBoundingClientRect().top
  const at = Number(/^const line(\d+)/.exec(text ?? "")?.[1])

  // Line 1 of the source is line 2 of the file.
  const before = box.scrollHeight
  answer([{ ...COMMENT, line: lineOf(at + 1) }])

  // A thread far from the view takes its height with no element drawn.
  await expect.poll(() => box.scrollHeight).toBeGreaterThan(before)
  await frames()
  expect(first()?.textContent).toBe(text)
  expect(Math.abs((first()?.getBoundingClientRect().top ?? 0) - place)).toBeLessThanOrEqual(1)
})

it.each([{ wrap: true }, { wrap: false }])(
  "puts a card between two deleted lines, each beside its number, with wrap $wrap",
  async ({ wrap }) => {
    const diff = [
      "diff --git a/src/big.ts b/src/big.ts",
      "--- a/src/big.ts",
      "+++ b/src/big.ts",
      "@@ -10,5 +10,3 @@",
      " kept above",
      `-gone one ${"long ".repeat(60)}`,
      "-gone two",
      "-gone three",
      "+came instead",
      " kept below",
      "",
    ].join("\n")
    mount({
      explained: true,
      diff,
      steps: [aStep("First", 11, "old"), aStep("Second", 12, "old")],
      comments: async () => [],
    })
    const toggle = await screen.findByRole("button", { name: "Wrap" })
    if (toggle.getAttribute("aria-pressed") !== String(wrap)) fireEvent.click(toggle)
    await screen.findByRole("article", { name: "Second" })

    const between = (name: string, before: string, after: string) => {
      const card = screen.getByRole("article", { name }).getBoundingClientRect()
      // The padding of the block alone is between the card and its line.
      const gap = lineBox(after).top - card.bottom
      return card.top >= lineBox(before).bottom && gap >= 0 && gap < 16
    }
    await expect.poll(() => between("First", "kept above", "gone one")).toBe(true)
    await expect.poll(() => between("Second", "gone one", "gone two")).toBe(true)
    const numberGaps = () =>
      ["gone one", "gone two", "gone three"].map((text, index) => {
        const number = document.querySelectorAll(".cm-deletedLineNumber")[index]
        return Math.abs((number?.getBoundingClientRect().top ?? 0) - lineBox(text).top) <= 1
      })
    await expect.poll(numberGaps).toEqual([true, true, true])

    const box = screen.getByTestId("box")
    const next = screen.getByRole("button", { name: "Next step" })
    for (const name of ["First", "Second"]) {
      fireEvent.click(next)
      await expect
        .poll(() => {
          const top = screen.getByRole("article", { name }).getBoundingClientRect().top
          return Math.abs(top - box.getBoundingClientRect().top)
        })
        .toBeLessThan(16)
    }
  },
)

it("puts a step and a thread at the deleted line of the hunk among repeated lines", async () => {
  const diff = [
    "diff --git a/src/big.ts b/src/big.ts",
    "--- a/src/big.ts",
    "+++ b/src/big.ts",
    "@@ -1,6 +1,7 @@",
    ...[" a", " a", " a", "+a", " b", " c", " a"],
    "@@ -13,4 +14,3 @@",
    ...[" c", " a", " a", "-a"],
    "",
  ].join("\n")
  mount({
    explained: true,
    diff,
    steps: [aStep("Gone", 16, "old")],
    comments: async () => [{ ...COMMENT, line: 16, side: "old" }],
  })
  const step = await screen.findByRole("article", { name: "Gone" })
  const thread = await screen.findByRole("region", { name: /Review thread/ })
  await frames()

  const rect = (element: Element) => element.getBoundingClientRect()
  const deleted = document.querySelectorAll(".cm-deletedLine")
  expect(deleted).toHaveLength(1)
  const line = rect(deleted[0] as Element)
  // Old line 16 is the last row: line 15 is above the step, and the thread is below them all.
  const above = rect([...document.querySelectorAll(".cm-line")].at(-1) as Element)
  expect(rect(step).top).toBeGreaterThanOrEqual(above.bottom)
  expect(line.top - rect(step).bottom).toBeGreaterThanOrEqual(0)
  expect(line.top - rect(step).bottom).toBeLessThan(16)
  expect(rect(thread).top - line.bottom).toBeGreaterThanOrEqual(0)
  expect(rect(thread).top - line.bottom).toBeLessThan(16)
  const number = document.querySelector(".cm-deletedLineNumber") as Element
  expect(number.textContent).toBe("16")
  expect(Math.abs(rect(number).top - line.top)).toBeLessThanOrEqual(1)
})

it("fills the window with the expanded view, whatever the length of the file", async () => {
  mount({ open: { path: "src/small.ts" } })
  await expect.poll(() => document.body.textContent).toContain("const small = 1")
  fireEvent.click(screen.getByRole("button", { name: "Expand the diff" }))
  const dialog = await screen.findByRole("dialog")
  const pane = within(dialog).getByTestId("diff-scroll")
  // The layout size, which the zoom of the opening animation does not change.
  const size = () => [dialog.offsetWidth, dialog.offsetHeight]
  // A margin of one rem on each side, as the expanded console and panel have.
  const full = [window.innerWidth - 32, window.innerHeight - 32]

  await expect.poll(() => pane.textContent).toContain("const small = 1")
  expect(size()).toEqual(full)
  const height = pane.offsetHeight
  // The pane takes the height the toolbar leaves, not the height of one line.
  expect(height).toBeGreaterThan(dialog.offsetHeight / 2)

  fireEvent.click(within(dialog).getByRole("button", { name: "Next file" }))
  await expect.poll(() => pane.textContent).toContain("const line300 = 300")
  expect(size()).toEqual(full)
  expect(pane.offsetHeight).toBe(height)
  expect(pane.scrollHeight).toBeGreaterThan(height)
})
