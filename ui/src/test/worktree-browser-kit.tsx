/**
 * What the browser tests of the worktree browser share: the change of one long
 * file with its explanation, a mount of the browser in a box that scrolls, and
 * the end of the dialog's enter animation.
 */

import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { render } from "@testing-library/react"
import type { ComponentProps } from "react"
import { MemoryRouter } from "react-router-dom"
import { expect } from "vitest"

import { TooltipProvider } from "@/components/ui/tooltip"
import { WorktreeBrowser } from "@/features/tasks/worktree-browser"
import { daemonFetch } from "./browser-setup"

type WorktreeOpen = NonNullable<ComponentProps<typeof WorktreeBrowser>["open"]>

export const LINES = Array.from(
  { length: 300 },
  (_, index) => `const line${index + 1} = ${index + 1}`,
)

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
export const aStep = (title: string, line: number, side: "old" | "new" = "new") => ({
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
export const COMMENT = {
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

export function mount({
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

/** End the enter animation, which a busy WebKit can hold for seconds, and leave the box at its size. */
export function settle(dialog: HTMLElement) {
  for (const animation of dialog.getAnimations()) animation.finish()
  expect(dialog.getAnimations()).toEqual([])
}
