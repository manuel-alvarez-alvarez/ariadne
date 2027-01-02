/**
 * The repositories table in real layout, in Chromium and WebKit (desktop-app): what
 * jsdom cannot lay out. The wide columns fit with the longest values, and at the
 * narrowest window each row stacks its cells, with a word before each pill and
 * nothing scrolled or cut.
 */

import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { render, screen } from "@testing-library/react"
import { MemoryRouter } from "react-router-dom"
import { afterEach, expect, it } from "vitest"
import { page } from "vitest/browser"

import { TooltipProvider } from "@/components/ui/tooltip"
import { daemonFetch } from "@/test/browser-setup"
import { aForge, aRepository } from "@/test/fixtures"

import { RepositoriesPage } from "./repositories-page"

/**
 * The overview beside a pinned pane at the narrowest window (desktop-app,
 * "Width limit of the pinned inspector").
 */
const NARROWEST = 33.9 * 16
/** The widest table that still folds is under 60rem; from here the columns lie side by side. */
const THRESHOLD = 60 * 16
const WIDE = 1300

const SYNC = {
  state: "in_sync",
  error: null,
  missing_repositories: [{ id: "bare", forge: null }],
  skipped_permissions: 0,
  last_in_sync_at: "2026-12-05T08:00:00Z",
}
const LOCAL = {
  name: "local",
  kind: "local",
  status: "ready",
  endpoint: "http://127.0.0.1:7676",
  error: null,
  remote: null,
  sync: SYNC,
}
const host = (name: string, sync = {}) => ({
  ...LOCAL,
  name,
  kind: "direct",
  endpoint: "http://127.0.0.1:7676/worker",
  sync: { ...SYNC, ...sync },
})
const HOSTS = [
  LOCAL,
  host("desktop-build-worker-for-the-integration-test-environment-west-01"),
  host("mini"),
  host("far", { last_in_sync_at: null }),
]

/** Every value at its longest. */
const long = aRepository({
  id: "long",
  path: "/Users/someone/dev/workspace/clients/enterprise/a-checkout-with-a-name-that-goes-on-and-on",
  base_branch: "release/2026-12-long-term-support-of-the-enterprise-edition",
  default_workflow: "develop-review-and-babysit-with-a-human-approval-before-the-merge",
  permission_mode: "learn",
  forge: aForge({
    enabled: true,
    owner: "enterprise-platform-engineering",
    name: "a-repository-with-a-name-that-goes-on-and-on",
  }),
  // The address has no break in it, so it wraps inside.
  description: `The service that every client signs in to: https://docs.example.com/${"signin".repeat(14)}`,
})
const off = aRepository({ id: "off", path: "/home/me/dev/off", forge: aForge() })
/** No forge and no description. */
const bare = aRepository({ id: "bare", path: "/home/me/dev/bare", description: null })

async function mount(width: number, { hosts = HOSTS, theme = "light" } = {}) {
  await page.viewport(Math.max(width + 40, 640), 900)
  if (theme === "dark") document.documentElement.classList.add("dark")
  daemonFetch.mockImplementation(async (input: RequestInfo | URL) => {
    const { pathname } = new URL(input instanceof Request ? input.url : String(input))
    if (pathname === "/v1/hosts") return Response.json(hosts)
    if (pathname === "/v1/repositories") return Response.json([long, off, bare])
    if (pathname === "/v1/forge/tunnel")
      return Response.json({ enabled: true, state: "up", url: null, listen: null, error: null })
    return Response.json([])
  })
  const client = new QueryClient({ defaultOptions: { queries: { retry: false, gcTime: 0 } } })
  render(
    <QueryClientProvider client={client}>
      <TooltipProvider delay={0}>
        <MemoryRouter>
          <div className="bg-background" style={{ width: `${width}px` }}>
            <RepositoriesPage />
          </div>
        </MemoryRouter>
      </TooltipProvider>
    </QueryClientProvider>,
  )
  await screen.findByTitle(long.path)
  await screen.findByRole("group", { name: "Webhook: smee, not working" })
  await expect.poll(() => screen.queryAllByLabelText("Loading hosts")).toHaveLength(0)
}

afterEach(() => {
  document.documentElement.classList.remove("dark")
})

const box = (element: Element) => element.getBoundingClientRect()

type Cells = [HTMLElement, HTMLElement, HTMLElement, HTMLElement, HTMLElement, HTMLElement]

/** The cells of a row: Repository, Forge, Setup, Hosts, Description, Actions. */
function cellsOf(path: string): Cells {
  const row = screen.getByTitle(path).closest("tr") as HTMLElement
  const cells = [...row.querySelectorAll("td")]
  expect(cells).toHaveLength(6)
  return cells as HTMLElement[] as Cells
}

/** Nothing scrolls sideways, no part leaves its cell, and only a workflow's long name is cut. */
function expectNothingCut() {
  for (const pill of document.querySelectorAll("tr[data-table-row] [role=group]")) {
    const word = pill.querySelector("span.truncate") as HTMLElement
    expect(word.scrollWidth, `${pill.ariaLabel} is whole`).toBeLessThanOrEqual(word.clientWidth)
  }
  const port = document.querySelector("[data-slot=table-container]") as HTMLElement
  expect(port.scrollWidth).toBeLessThanOrEqual(port.clientWidth)
  for (const row of document.querySelectorAll("tr[data-table-row]")) {
    const outer = box(row)
    for (const cell of row.querySelectorAll("td")) {
      const edge = box(cell)
      expect(edge.left).toBeGreaterThanOrEqual(outer.left - 1)
      expect(edge.right).toBeLessThanOrEqual(outer.right + 1)
      for (const part of cell.querySelectorAll("a, button, [role=group], [title]")) {
        const drawn = box(part)
        expect(drawn.left, `"${part.textContent}" starts in its cell`).toBeGreaterThanOrEqual(
          edge.left - 1,
        )
        expect(drawn.right, `"${part.textContent}" ends in its cell`).toBeLessThanOrEqual(
          edge.right + 1,
        )
      }
    }
  }
}

/** The word drawn on the line of `pill`, before it. */
function wordBefore(pill: Element): string | null {
  const cell = pill.closest("td") as HTMLElement
  const words = [...cell.querySelectorAll("[data-pill-word]")].filter((word) => {
    const [a, b] = [box(word), box(pill)]
    return a.width > 0 && a.right <= b.left && a.top < b.bottom && a.bottom > b.top
  })
  return words.at(-1)?.textContent ?? null
}

for (const width of [THRESHOLD, WIDE])
  it(`fits the columns side by side in ${width} pixels, with the longest values`, async () => {
    await mount(width)
    const heads = [...document.querySelectorAll("th")]
    expect(heads.map((head) => head.textContent)).toEqual([
      "Repository",
      "Forge",
      "Setup",
      "Hosts",
      "Description",
      "Actions",
    ])
    for (const head of heads.slice(0, 5)) expect(box(head).height).toBeGreaterThan(20)
    for (const path of [long.path, off.path, bare.path]) {
      const cells = cellsOf(path).map(box)
      for (const [index, cell] of cells.entries())
        if (index > 0) {
          expect(cell.left).toBeGreaterThanOrEqual((cells[index - 1] as DOMRect).right - 1)
          expect(cell.top).toBe(cells[0]?.top)
        }
      expect(cells[4]?.width).toBeGreaterThanOrEqual(160)
    }
    expectNothingCut()
    // A long workflow name is cut, and never to its icon alone.
    expect(box(cellsOf(long.path)[2].querySelector("a") as Element).width).toBeGreaterThan(60)
    // The rows of Setup: the words align, and so do the pills.
    const [, , setup] = cellsOf(long.path)
    const pills = ["Workflow: ", "Landing: ", "Specification: ", "Permission mode: "].map(
      (name) => setup.querySelector(`[aria-label^="${name}"]`) as Element,
    )
    expect(pills.map(wordBefore)).toEqual(["Workflow", "Landing", "Spec", "Permissions"])
    for (const [index, pill] of pills.entries())
      if (index > 0) {
        expect(box(pill).left).toBe(box(pills[0] as Element).left)
        expect(box(pill).top).toBeGreaterThanOrEqual(box(pills[index - 1] as Element).bottom)
      }
  })

for (const theme of ["light", "dark"])
  it(`folds each repository row at the narrowest window, in the ${theme} theme, with a word before each pill and nothing scrolled or cut`, async () => {
    await mount(NARROWEST, { theme })
    // No headings: they are for screen readers alone.
    expect(box(document.querySelector("thead") as Element).height).toBeLessThanOrEqual(1)
    for (const path of [long.path, off.path, bare.path]) {
      const [repository, forge, setup, hosts, description, actions] = cellsOf(path).map(box) as [
        DOMRect,
        DOMRect,
        DOMRect,
        DOMRect,
        DOMRect,
        DOMRect,
      ]
      for (const [above, below] of [
        [repository, forge],
        [forge, setup],
        [setup, hosts],
        [hosts, description],
      ] as const) {
        expect(below.top).toBeGreaterThanOrEqual(above.bottom)
        expect(below.left).toBe(above.left)
      }
      expect(actions.left).toBeGreaterThanOrEqual(description.right)
    }
    expectNothingCut()

    const words = (path: string) =>
      cellsOf(path).flatMap((cell) =>
        [...cell.querySelectorAll("[role=group], a")].map((pill) => [
          wordBefore(pill),
          pill.textContent,
        ]),
      )
    expect(words(off.path)).toEqual([
      ["Forge", "GitHub · off"],
      ["Workflow", off.default_workflow],
      ["Landing", "Merge"],
      ["Spec", "OpenSpec"],
      ["Permissions", "Auto"],
      ["Hosts", "Checkout"],
      ["Hosts", "Checkout"],
      ["Hosts", "Not known yet"],
    ])
    expect(words(long.path).slice(0, 2)).toEqual([
      ["Forge", "GitHub"],
      ["Webhook", "smee"],
    ])
  })

it("folds with no Hosts cell when only local is listed", async () => {
  await mount(NARROWEST, { hosts: [LOCAL] })
  const row = screen.getByTitle(off.path).closest("tr") as HTMLElement
  expect(row.querySelectorAll("td")).toHaveLength(5)
  expect(row.textContent).not.toContain("Hosts")
  expectNothingCut()
})
