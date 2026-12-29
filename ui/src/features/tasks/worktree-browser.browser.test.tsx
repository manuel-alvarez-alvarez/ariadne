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
const STEPS = [1, 120, 121, 250].map((line, index) => ({
  title: `Card ${index + 1}`,
  body: PROSE,
  anchors: [{ path: "src/big.ts", start_line: line, end_line: line + 1, side: "new" }],
}))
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
}: {
  open?: WorktreeOpen
  width?: number
  /** The change is of one long file, with an explanation and a review thread. */
  explained?: boolean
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
          { path: "src/small.ts", kind: "file" },
        ],
      })
    }
    if (url.pathname.endsWith("/explanation")) {
      if (!explained) return new Response("{}", { status: 404 })
      return json({
        id: "explanation-1",
        subject_kind: "task",
        subject_id: "task-1",
        head_sha: "a".repeat(40),
        session_id: "session-1",
        status: "done",
        steps: STEPS,
        created_at: "2026-12-28T10:00:00Z",
      })
    }
    if (url.pathname === "/v1/pull-requests") {
      return json({ pull_requests: explained ? [{ id: "pull-1" }] : [], next_cursor: null })
    }
    if (url.pathname.endsWith("/comments")) return json([COMMENT])
    if (url.pathname.endsWith("/diff")) {
      return new Response(url.searchParams.has("stat") ? "" : DIFF, {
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

it("shows no walkthrough beside the browser at 1000 px: the diff has the whole width", async () => {
  mount({ explained: true, width: 1000 })
  await screen.findByRole("article", { name: "Card 1" })

  const files = screen.getByRole("navigation", { name: "Files of the change" })
  const box = screen.getByTestId("box")
  expect(files.offsetWidth).toBe(box.clientWidth)
  const editor = document.querySelector(".cm-editor") as HTMLElement
  // The border of the file on each side.
  expect(editor.offsetWidth).toBe(box.clientWidth - 2)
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
