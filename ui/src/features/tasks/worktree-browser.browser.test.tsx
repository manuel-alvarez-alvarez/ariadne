/**
 * The worktree browser in real layout, in Chromium and WebKit: what jsdom
 * cannot lay out. A request to open a file at a line range brings that range
 * into view inside the pane that scrolls, the walkthrough stands beside the
 * browser where there is room for both, and the expanded view keeps one size.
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
  explained?: boolean
}) {
  daemonFetch.mockImplementation(async (input) => {
    const url = new URL((input as Request).url)
    if (url.pathname.endsWith("/tree")) {
      return json({
        base_sha: "b".repeat(40),
        head_sha: "a".repeat(40),
        entries: [
          { path: "src/big.ts", kind: "file" },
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
        steps: [{ title: "One step", body: "What it does.", anchors: [] }],
        created_at: "2026-12-28T10:00:00Z",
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

it.each([
  { width: 1000, place: "beside" },
  { width: 560, place: "above" },
])("stands the walkthrough $place the browser at $width px", async ({ width, place }) => {
  mount({ width, explained: true, open: { path: "src/big.ts" } })

  const pane = await screen.findByRole("region", { name: "Walkthrough" })
  const tree = await screen.findByRole("navigation", { name: "Files of the change" })
  const walk = pane.getBoundingClientRect()
  const files = tree.getBoundingClientRect()
  if (place === "beside") {
    expect(walk.left).toBeGreaterThanOrEqual(files.right)
  } else {
    expect(walk.bottom).toBeLessThanOrEqual(files.top)
  }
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
