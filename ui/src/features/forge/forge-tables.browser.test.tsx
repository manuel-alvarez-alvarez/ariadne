/**
 * The two Forge tables in real layout, in Chromium and WebKit (026, 028):
 * what jsdom cannot lay out. A row reads in one order and stays short; at the
 * narrowest Forge width, beside a pinned pane, nothing scrolls sideways and
 * no cell leaves its row; the keyboard meets the controls in the order the
 * eye does; the icons read in both themes; and both tables share one type
 * scale, one inset and one title style.
 */

import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { cleanup, render, screen } from "@testing-library/react"
import { MemoryRouter, useLocation } from "react-router-dom"
import { afterEach, expect, it } from "vitest"
import { page, userEvent } from "vitest/browser"

import type { IssueDto, PullRequestDto } from "@/api"
import { DetailPanels } from "@/components/detail-panels"
import { TooltipProvider } from "@/components/ui/tooltip"
import { IssuesPage } from "@/features/issues/issues-page"
import { NewDialogProvider } from "@/features/new/new-dialog-provider"
import { PullRequestsPage } from "@/features/pull-requests/pull-requests-page"
import { daemonFetch } from "@/test/browser-setup"
import { aForge, aRepository } from "@/test/fixtures"
import { pull } from "@/test/pull-request"

/** The overview beside a pinned pane at the narrowest window (015 rule 2). */
const NARROWEST = 33.9 * 16
/** A laptop window with the sidebar open. */
const WIDE = 1100
/** The widest table that still folds is under 60rem; from here the columns lie side by side. */
const THRESHOLD = 60 * 16

const SYNC = { state: "in_sync", error: null, missing_repositories: [], skipped_permissions: 0 }
const LOCAL = {
  name: "local",
  kind: "local",
  status: "ready",
  endpoint: "http://127.0.0.1:7676",
  error: null,
  remote: null,
  sync: SYNC,
}
/**
 * A named worker with a long name, so every row names its host (015 rule
 * 74). It answers at its own path of the stubbed daemon.
 */
const WORKER = {
  ...LOCAL,
  name: "desktop-build-worker-for-the-integration-test-environment-west-01",
  kind: "direct",
  endpoint: "http://127.0.0.1:7676/worker",
}

const repository = aRepository({ id: "repo", forge: aForge({ enabled: true }) })

/** A login with no break in it, longer than any column of the narrow layout. */
const LONG_LOGIN = "enterpriseserviceaccountloginthatgoesonandonwithoutanybreakinitatall_acme"

/** A request with every fact bad, and each session of Ariadne's work. */
const worked: PullRequestDto = {
  ...pull,
  title: "Refactor the scheduler so that a held host releases its permits before the next pass",
  author_login: LONG_LOGIN,
  checks: "failure",
  review_decision: "changes_requested",
  role: "author",
  origin_task_id: "task-1",
  session_id: "author-1",
  review_asked: true,
  review_session_id: "review-1",
  ariadne_review_result: "findings",
  babysit_asked: true,
  babysit_session_id: "keeper-1",
  head_branch: "dependabot/npm_and_yarn/ui/vite-7.3.1",
}
/** A request nobody works on. */
const quiet: PullRequestDto = {
  ...pull,
  id: "pull-7",
  number: 7,
  title: "Bump the gadget client",
}
/** A request both hosts list and both review, with every fact good. */
const shared: PullRequestDto = {
  ...pull,
  id: "pull-5",
  number: 5,
  title: "Name the widgets",
  checks: "success",
  review_decision: "approved",
  review_asked: true,
  review_session_id: "review-5",
  ariadne_review_result: "no_changes_required",
}

const issue: IssueDto = {
  number: 12,
  title: "Document how a goal becomes a landed change, with every step of the workflow named",
  body: "",
  url: "https://github.com/acme/widgets/issues/12",
  labels: ["documentation", "good first issue", "help wanted"],
  // A login longer than its column is wide: it breaks inside, never past it.
  assignees: ["octocat", LONG_LOGIN, "monalisa"],
  updated_at: "2026-10-01T00:00:00Z",
}

/**
 * Answer both daemons: one repository each, its requests and its issues, with
 * `extra` requests on `local`. The worker works on request 42, so its sessions
 * carry the worker's long name.
 */
function answer(
  readCopy: () => Promise<Response>,
  readWorkerIssues: () => Promise<Response>,
  extra: PullRequestDto[],
) {
  daemonFetch.mockImplementation(async (input: RequestInfo | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(input, init)
    const url = new URL(request.url)
    const worker = url.pathname.startsWith("/worker/")
    const path = url.pathname.replace(/^\/worker/, "")
    if (path === "/v1/hosts") return Response.json([LOCAL, WORKER])
    if (path === "/v1/repositories") return Response.json([repository])
    if (path === "/v1/pull-requests")
      return Response.json({
        pull_requests: worker ? [worked, shared] : [quiet, shared, ...extra],
        next_cursor: null,
      })
    if (path.startsWith("/v1/repositories/repo/pull-requests/")) return readCopy()
    if (path === "/v1/repositories/repo/issues")
      return worker ? readWorkerIssues() : Response.json([issue])
    return Response.json([])
  })
}

/** Mount `screen` in a box `width` CSS pixels wide, in `theme`. */
async function mount(
  tab: "pulls" | "issues",
  width: number,
  theme: "light" | "dark" = "light",
  {
    readCopy = async () => Response.json(quiet),
    readWorkerIssues = async () => Response.json([issue]),
    panels = false,
    extra = [] as PullRequestDto[],
  } = {},
) {
  await page.viewport(Math.max(width + 40, 640), 900)
  if (theme === "dark") document.documentElement.classList.add("dark")
  answer(readCopy, readWorkerIssues, extra)
  const client = new QueryClient({ defaultOptions: { queries: { retry: false, gcTime: 0 } } })
  render(
    <QueryClientProvider client={client}>
      <TooltipProvider delay={0}>
        <MemoryRouter
          initialEntries={[tab === "pulls" ? "/forge/pull-requests" : "/forge/issues?assigned=all"]}
        >
          <div data-testid="overview" className="bg-background" style={{ width: `${width}px` }}>
            {tab === "pulls" ? (
              <PullRequestsPage />
            ) : (
              <NewDialogProvider>
                <IssuesPage />
              </NewDialogProvider>
            )}
            <PanelLocation />
            {panels ? <DetailPanels /> : null}
          </div>
        </MemoryRouter>
      </TooltipProvider>
    </QueryClientProvider>,
  )
  if (tab === "pulls") {
    await screen.findByRole("row", { name: /^Open #42 / })
    await screen.findByRole("row", { name: /^Open #7 / })
  } else {
    await screen.findByRole("link", { name: /^#12 / })
  }
  // The host dots come in once the hosts answer.
  await expect.poll(() => document.querySelectorAll("[data-host-color]").length).toBeGreaterThan(0)
}

function PanelLocation() {
  const { search } = useLocation()
  return <output data-testid="panel-location">{search}</output>
}

afterEach(() => {
  document.documentElement.classList.remove("dark")
})

/** The rows of items, as the table draws them. */
function itemRows(): HTMLElement[] {
  return [...document.querySelectorAll<HTMLElement>("tr[data-table-row]")]
}

function box(element: Element) {
  return element.getBoundingClientRect()
}

/** Every drawn part of `row` stays inside the row, and every cell's parts inside their cell. */
function expectContained(row: HTMLElement) {
  const outer = box(row)
  for (const cell of row.querySelectorAll("td")) {
    const edge = box(cell)
    if (edge.width === 0) continue
    expect(edge.left, `a cell of ${row.ariaLabel} starts in its row`).toBeGreaterThanOrEqual(
      outer.left - 1,
    )
    expect(edge.right, `a cell of ${row.ariaLabel} ends in its row`).toBeLessThanOrEqual(
      outer.right + 1,
    )
    for (const part of cell.querySelectorAll("span, a, button, time, svg")) {
      const drawn = box(part)
      if (drawn.width === 0 || getComputedStyle(part).position === "absolute") continue
      expect(drawn.right, `"${part.textContent}" stays in its cell`).toBeLessThanOrEqual(
        edge.right + 1,
      )
      expect(drawn.left, `"${part.textContent}" stays in its cell`).toBeGreaterThanOrEqual(
        edge.left - 1,
      )
    }
  }
}

/** The table's own scrollport: it scrolls sideways when the table is wider than it. */
function scrollport(): HTMLElement {
  return document.querySelector("[data-slot=table-container]") as HTMLElement
}

/** Whether box `b` comes after box `a` as the eye reads: on a lower line, or further right on its line. */
function after(a: DOMRect, b: DOMRect): boolean {
  return b.top >= a.bottom - 1 || (b.left >= a.right - 1 && b.top < a.bottom && b.bottom > a.top)
}

/**
 * Each focusable part of `row` comes after the one before it in reading
 * order: within one cell on a lower line or further right, and from one cell
 * to the next a cell that comes after the other as the eye reads. The two
 * places of the work cell read left to right, each one from the top.
 */
function expectReadingOrder(row: HTMLElement) {
  const stops = [...row.querySelectorAll<HTMLElement>("a, button, [tabindex='0']")].filter(
    (each) => each.tabIndex >= 0 && box(each).width > 0,
  )
  expect(stops.length).toBeGreaterThan(2)
  for (const [index, stop] of stops.entries()) {
    const before = stops[index - 1]
    if (!before) continue
    const name = stop.ariaLabel ?? stop.textContent
    const [cellA, cellB] = [before.closest("td"), stop.closest("td")] as HTMLElement[]
    const [placeA, placeB] = [before, stop].map((each) => each.closest("[data-work-place]"))
    if (placeA && placeB && placeA !== placeB) {
      expect(after(box(placeA), box(placeB)) || box(placeB).left >= box(placeA).right - 1).toBe(
        true,
      )
    } else if (cellA === cellB) {
      const [a, b] = [box(before), box(stop)]
      const sameLine = Math.abs(a.top - b.top) < a.height / 2
      expect(sameLine ? b.left > a.left : b.top > a.top, `${name} follows in its cell`).toBe(true)
    } else {
      expect(after(box(cellA as Element), box(cellB as Element)), `${name} follows`).toBe(true)
    }
  }
}

type Cell = HTMLElement
type Six = [Cell, Cell, Cell, Cell, Cell, Cell]

/** The cells of request `number`, by the heading each stands under. */
function requestCells(number: number) {
  const row = screen.getByRole("row", { name: new RegExp(`^Open #${number} `) })
  const cells = [...row.querySelectorAll("td")]
  expect(cells).toHaveLength(6)
  const [request, ci, approval, work, updated, actions] = cells as HTMLElement[] as Six
  return { request, ci, approval, work, updated, actions }
}

const FACTS = ["ci", "approval", "work"] as const

/** The words a cell draws, in their order: each element with text of its own. */
function words(cell: Element): string[] {
  return [...cell.querySelectorAll("*")].flatMap((part) =>
    box(part).width === 0
      ? []
      : [...part.childNodes].flatMap((node) =>
          node.nodeType === Node.TEXT_NODE && node.textContent ? [node.textContent] : [],
        ),
  )
}

it("lays a wide request row in one order of columns, each first line on the title's line, and keeps the row short", async () => {
  await mount("pulls", WIDE)
  const row = screen.getByRole("row", { name: /^Open #7 / })
  const cells = [...row.querySelectorAll("td")].map(box)
  for (const [index, cell] of cells.entries())
    if (index > 0) expect(cell.left).toBeGreaterThan((cells[index - 1] as DOMRect).left)

  const middle = (rect: DOMRect) => rect.top + rect.height / 2
  const title = middle(box(row.querySelector("[data-item-title]") as Element))
  const icons = [...row.querySelectorAll("[data-status-icon] svg")].map(box)
  expect(icons).toHaveLength(4)
  const [state, ci, forge, ariadne] = icons as [DOMRect, DOMRect, DOMRect, DOMRect]
  for (const icon of [state, ci, forge]) expect(Math.abs(middle(icon) - title)).toBeLessThan(2)
  // The Ariadne review is the second line of the Approval cell.
  expect(ariadne.top).toBeGreaterThanOrEqual(forge.bottom)
  // The row is the title over its facts.
  expect(box(row).height).toBeLessThanOrEqual(64)
  expect(scrollport().scrollWidth).toBeLessThanOrEqual(scrollport().clientWidth)
})

it("lays the heading in one row, and aligns the words and the icons down each column", async () => {
  await mount("pulls", WIDE)
  expect(document.querySelectorAll("thead tr")).toHaveLength(1)
  const heads = [...document.querySelectorAll("th")]
  const head = (name: string) =>
    box(heads.find((each) => each.textContent === name) as HTMLTableCellElement)
  const lefts = (elements: Element[]) => elements.map((each) => box(each).left)
  const aligned = (values: number[]) =>
    expect(Math.max(...values) - Math.min(...values)).toBeLessThan(1)
  const rows = [42, 7, 5].map(requestCells)

  // The CI icons, under their heading, and the words after them.
  const ci = lefts(rows.map((cells) => cells.ci.querySelector("svg") as Element))
  aligned([...ci, head("CI").left + 12])
  aligned(lefts(rows.map((cells) => cells.ci.querySelector("[data-status-icon] + *") as Element)))
  // The approval words, and the icons after them, on both lines of each cell.
  const lines = rows.flatMap((cells) => [...cells.approval.querySelectorAll("[data-approval]")])
  aligned([
    ...lefts(lines.map((line) => line.firstElementChild as Element)),
    head("Approval").left + 12,
  ])
  aligned(lefts(lines.map((line) => line.querySelector("svg") as Element)))
  // The Review link stands in the second place, with or without a first one.
  const review = rows
    .flatMap((cells) => [...cells.work.querySelectorAll("[data-work=review]")])
    .map((link) => box(link).left)
  expect(review.length).toBeGreaterThan(1)
  aligned(review)
  const [first] = lefts([rows[0]?.work.querySelector("[data-work=task]") as Element])
  aligned([first as number, head("Ariadne work").left + 12])
  expect(Math.min(...review)).toBeGreaterThan((first as number) + 40)
})

for (const width of [THRESHOLD, 1024, WIDE]) {
  it(`fits the wide request columns in ${width} pixels, with a long login and a long host name`, async () => {
    await mount("pulls", width)
    // The columns lie side by side: the first icon is right of the request.
    const { request, ci } = requestCells(42)
    expect(box(ci).left).toBeGreaterThanOrEqual(box(request).right - 1)
    expect(box(ci).top).toBe(box(request).top)
    expect(scrollport().scrollWidth).toBeLessThanOrEqual(scrollport().clientWidth)
    for (const each of itemRows()) expectContained(each)
  })
}

for (const theme of ["light", "dark"] as const) {
  it(`folds each request row at the narrowest Forge width, in the ${theme} theme, with nothing scrolled or cut`, async () => {
    await mount("pulls", NARROWEST, theme)
    expect(scrollport().scrollWidth).toBeLessThanOrEqual(scrollport().clientWidth)
    for (const row of itemRows()) expectContained(row)

    for (const number of [42, 7]) {
      const cells = requestCells(number)
      const row = box(cells.request.closest("tr") as Element)
      // The request across the row, with the age in its line of facts.
      expect(box(cells.request).width).toBeGreaterThan(row.width * 0.8)
      const under = cells.request.querySelector("[data-item-facts]") as HTMLElement
      expect((under.textContent ?? "").replace(/\s+/g, " ")).toMatch(
        new RegExp(`^#${number} ?· ?by \\S+( you)? ?· ?\\S+$`),
      )
      expect(box(cells.updated).width).toBe(0)
      // Then the facts in one line, in their order, each word written once.
      const drawn = FACTS.map((name) => cells[name]).filter((cell) => box(cell).width > 0)
      expect(drawn.map(words)).toEqual(
        number === 42
          ? [
              ["CI", "Failing"],
              ["Forge", "Ariadne"],
              ["Task", "Babysit", "Review"],
            ]
          : [
              ["CI", "Running"],
              ["Forge", "Ariadne"],
            ],
      )
      // The first label stands under the title.
      const title = box(cells.request.querySelector("[data-item-title]") as Element)
      expect(Math.abs(box(drawn[0] as Element).left - title.left)).toBeLessThan(1)
      for (const [index, cell] of drawn.entries()) {
        expect(box(cell).top).toBeGreaterThanOrEqual(box(cells.request).bottom)
        if (index === 0) continue
        expect(Math.abs(box(cell).top - box(drawn[0] as Element).top)).toBeLessThan(2)
        expect(box(cell).left).toBeGreaterThan(box(drawn[index - 1] as Element).right)
      }
      // The menu ends that line, at the edge of the row.
      const last = box(drawn.at(-1) as Element)
      const menu = box(cells.actions)
      expect(menu.left).toBeGreaterThan(last.right)
      expect(row.right - menu.right).toBeLessThanOrEqual(13)
      expect(Math.abs((menu.top + menu.bottom) / 2 - (last.top + last.bottom) / 2)).toBeLessThan(2)
    }
  })
}

it("wraps the line of a request that both hosts work on, with nothing scrolled or cut", async () => {
  await mount("pulls", NARROWEST, "light", { extra: [worked] })
  const { request, ci, work } = requestCells(42)
  // Each host has a Task, a Babysit and a Review link: one line does not hold
  // them beside the other facts.
  expect(work.querySelectorAll("[data-work]")).toHaveLength(6)
  expect(box(ci).top).toBeGreaterThanOrEqual(box(request).bottom)
  expect(box(work).top).toBeGreaterThanOrEqual(box(ci).bottom)
  expect(scrollport().scrollWidth).toBeLessThanOrEqual(scrollport().clientWidth)
  for (const row of itemRows()) expectContained(row)
})

it("keeps the keyboard order of a wide request row the order it reads in", async () => {
  await mount("pulls", WIDE)
  expectReadingOrder(screen.getByRole("row", { name: /^Open #42 / }))
})

it("keeps the keyboard order of a narrow request row the order it reads in", async () => {
  await mount("pulls", NARROWEST)
  expectReadingOrder(screen.getByRole("row", { name: /^Open #42 / }))
})

it("lays a wide issue row in one order of columns, with nothing scrolled", async () => {
  await mount("issues", WIDE)
  const row = itemRows()[0] as HTMLElement
  const cells = [...row.querySelectorAll("td")].map(box)
  for (const [index, cell] of cells.entries())
    if (index > 0) expect(cell.left).toBeGreaterThan((cells[index - 1] as DOMRect).left)
  expect(scrollport().scrollWidth).toBeLessThanOrEqual(scrollport().clientWidth)
  expectContained(row)
  expectReadingOrder(row)
})

for (const theme of ["light", "dark"] as const) {
  it(`folds each issue row at the narrowest Forge width, in the ${theme} theme, with nothing scrolled or cut`, async () => {
    await mount("issues", NARROWEST, theme)
    expect(scrollport().scrollWidth).toBeLessThanOrEqual(scrollport().clientWidth)
    const row = itemRows()[0] as HTMLElement
    expectContained(row)
    const [item, labels, assignees, updated, control] = [...row.querySelectorAll("td")].map(box)
    expect(labels?.top).toBeGreaterThanOrEqual(item?.bottom ?? 0)
    expect(assignees?.top).toBeGreaterThanOrEqual(labels?.bottom ?? 0)
    expect(updated?.left).toBeGreaterThan(assignees?.left ?? 0)
    expect(control?.left).toBeGreaterThan(updated?.right ?? 0)
    expectReadingOrder(row)
  })
}

/** A colour as the browser draws it over `under`, as 0..255 channels. */
function drawn(css: string, under: string): [number, number, number] {
  const canvas = document.createElement("canvas")
  canvas.width = canvas.height = 1
  const context = canvas.getContext("2d", { willReadFrequently: true }) as CanvasRenderingContext2D
  context.fillStyle = under
  context.fillRect(0, 0, 1, 1)
  context.fillStyle = css
  context.fillRect(0, 0, 1, 1)
  const [r, g, b] = context.getImageData(0, 0, 1, 1).data
  return [r ?? 0, g ?? 0, b ?? 0]
}

function luminance([r, g, b]: [number, number, number]) {
  const [x, y, z] = [r, g, b].map((v) => {
    const s = v / 255
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4
  }) as [number, number, number]
  return 0.2126 * x + 0.7152 * y + 0.0722 * z
}

/** The contrast of an icon's own colour against the page it is drawn on. */
function contrastOf(icon: Element): number {
  const page = getComputedStyle(screen.getByTestId("overview")).backgroundColor
  const ground = drawn(page, "white")
  const ink = drawn(getComputedStyle(icon).color, `rgb(${ground.join(",")})`)
  const [x, y] = [luminance(ground), luminance(ink)]
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05)
}

/** One request for each value of each fact, so every icon of the table is drawn. */
const everyValue: PullRequestDto[] = [
  { checks: "success", review_decision: "approved", ariadne_review_result: "no_changes_required" },
  { checks: "failure", review_decision: "changes_requested", ariadne_review_result: "findings" },
  { checks: "pending", review_decision: "review_required", review_asked: true, draft: true },
  { checks: "none", review_decision: "none", state: "merged" },
  { checks: "?", review_decision: "?", ariadne_review_result: "?", state: "closed" },
].map((facts, index) => ({ ...pull, id: `pull-${100 + index}`, number: 100 + index, ...facts }))

for (const theme of ["light", "dark"] as const) {
  // An icon is a graphical object, for which WCAG AA asks 3:1 (1.4.11).
  it(`draws every icon of a request row at AA contrast in the ${theme} theme`, async () => {
    await mount("pulls", WIDE, theme, { extra: everyValue })
    const icons = [...document.querySelectorAll("tr[data-table-row] td:not(:last-child) svg")]
    const names = new Set(icons.map((icon) => icon.parentElement?.ariaLabel))
    for (const name of [
      "State: Open",
      "State: Draft",
      "State: Merged",
      "State: Closed",
      "CI checks: Passing",
      "CI checks: Failing",
      "CI checks: Running",
      "CI checks: No checks",
      "CI checks: Unknown",
      "Forge approval: Approved",
      "Ariadne review: Findings",
    ])
      expect(names).toContain(name)
    expect(document.querySelectorAll("[data-work]").length).toBeGreaterThan(3)
    for (const word of ["Passing", "Failing", "Running", "No checks", "Unknown"])
      expect(screen.getAllByText(word).length).toBeGreaterThan(0)
    // The text of a link asks for 4.5:1 (1.4.3).
    for (const link of document.querySelectorAll("[data-work]"))
      expect(contrastOf(link), `${link.ariaLabel} in ${theme}`).toBeGreaterThanOrEqual(4.5)
    for (const icon of icons)
      expect(
        contrastOf(icon),
        `${icon.parentElement?.ariaLabel} in ${theme}`,
      ).toBeGreaterThanOrEqual(3)
  })
}

it("draws both tables in one type scale, one inset and one title style", async () => {
  await mount("pulls", WIDE)
  const pullRow = screen.getByRole("row", { name: /^Open #7 / })
  const look = (row: Element) => {
    const [head] = document.querySelectorAll("th")
    const title = row.querySelector("[data-item-title]") as Element
    // An issue's title is a link, and a request's is plain text: they look the same.
    const text = title.querySelector("a") ?? title
    const facts = row.querySelector("[data-item-facts]") as Element
    const cell = row.querySelector("td") as Element
    const trigger = row.querySelector("button[aria-haspopup=menu]") as Element
    expect(trigger.querySelector(".lucide-ellipsis-vertical")).toBeTruthy()
    const frame = row.closest("[data-slot=table-container]")?.parentElement as Element
    const style = (element: Element) => getComputedStyle(element)
    return {
      frame: [style(frame).borderTopWidth, style(frame).borderTopLeftRadius],
      heading: [style(head as Element).fontSize, style(head as Element).color],
      cell: [style(cell).fontSize, style(cell).verticalAlign],
      trigger: [style(trigger).width, style(trigger).height, style(trigger).backgroundColor],
      title: [style(title).fontSize, style(title).fontWeight, style(title).lineHeight],
      text: [style(text).color, style(text).textDecorationLine],
      facts: [style(facts).fontSize, style(facts).color],
      inset: [style(cell).paddingLeft, style(cell).paddingTop],
    }
  }
  const pulls = look(pullRow)
  expect(pulls.frame).toEqual(["1px", "11.2px"])
  expect(pulls.heading[0]).toBe("12px")
  expect(pulls.cell).toEqual(["14px", "top"])
  expect(pulls.inset).toEqual(["12px", "10px"])
  expect(pulls.trigger.slice(0, 2)).toEqual(["28px", "28px"])
  cleanup()
  await mount("issues", WIDE)
  expect(look(itemRows()[0] as Element)).toEqual(pulls)
})

it("loads request actions on first open and returns keyboard focus after the menu or its dialog", async () => {
  let resolve!: (response: Response) => void
  const promise = new Promise<Response>((done) => {
    resolve = done
  })
  let reads = 0
  await mount("pulls", NARROWEST, "light", {
    readCopy: () => {
      reads += 1
      return promise
    },
  })
  const trigger = page.getByRole("button", { name: `Actions for #7 ${quiet.title}` })
  expect(reads).toBe(0)
  const button = trigger.element() as HTMLButtonElement
  button.focus()
  await userEvent.keyboard("{Enter}")
  await expect.element(page.getByRole("menuitem", { name: "Open", exact: true })).toHaveFocus()
  const loading = page.getByRole("menuitem", { name: "Review and babysit" })
  await expect.element(loading).toHaveAttribute("aria-disabled", "true")
  await expect.element(loading).toHaveAccessibleDescription("Loading actions…")
  await expect.poll(() => reads).toBe(1)
  await userEvent.keyboard("{Escape}")
  await expect.element(trigger).toHaveFocus()

  resolve(Response.json(quiet))
  await userEvent.keyboard("{ArrowDown}")
  const start = page.getByRole("menuitem", { name: "Start review" })
  await expect.element(start).toBeVisible()
  await userEvent.keyboard("{ArrowDown}")
  await expect.element(start).toHaveFocus()
  await userEvent.keyboard("{Enter}")
  const dialog = page.getByRole("dialog", { name: "Start an Ariadne review" })
  await expect.element(dialog).toBeVisible()
  await userEvent.click(dialog.getByRole("button", { name: "Cancel" }))
  await expect.element(trigger).toHaveFocus()
  expect(screen.getByTestId("panel-location").textContent).toBe("")
  expect(reads).toBe(1)
})

it("returns focus to the issue actions after dismissing Create goal", async () => {
  await mount("issues", NARROWEST)
  const trigger = page.getByRole("button", { name: `Actions for #12 ${issue.title}` })
  await trigger.click()
  await page.getByRole("menuitem", { name: "Create goal" }).click()
  const dialog = page.getByRole("dialog", { name: "New goal" })
  await expect.element(dialog).toBeVisible()
  await userEvent.keyboard("{Escape}")
  await expect.element(dialog).not.toBeInTheDocument()
  await expect.element(trigger).toHaveFocus()
})

it("lets global shortcuts reach the window from a closed row menu", async () => {
  await mount("issues", NARROWEST)
  const trigger = page.getByRole("button", { name: `Actions for #12 ${issue.title}` })
  const listener = new AbortController()
  const keys: string[] = []
  window.addEventListener(
    "keydown",
    (event) => {
      if ((event.ctrlKey || event.metaKey) && (event.key === "k" || event.key === ","))
        keys.push(event.key)
    },
    { signal: listener.signal },
  )
  try {
    const button = trigger.element() as HTMLButtonElement
    button.focus()
    await userEvent.keyboard("{Control>}k{/Control}{Meta>},{/Meta}")
    expect(keys).toEqual(["k", ","])
  } finally {
    listener.abort()
  }
})

it.each(["pointer", "keyboard"] as const)(
  "returns focus from a request panel opened through the row menu by %s",
  async (input) => {
    await mount("pulls", NARROWEST, "light", { panels: true })
    const trigger = page.getByRole("button", { name: `Actions for #7 ${quiet.title}` })
    if (input === "keyboard") {
      const button = trigger.element() as HTMLButtonElement
      button.focus()
      await userEvent.keyboard("{Enter}")
      await expect.element(page.getByRole("menuitem", { name: "Open", exact: true })).toHaveFocus()
      await userEvent.keyboard("{Enter}")
    } else {
      await trigger.click()
      await page.getByRole("menuitem", { name: "Open", exact: true }).click()
    }

    const pane = page.getByRole("region", { name: `#7 ${quiet.title}` })
    await expect.element(pane).toBeVisible()
    await expect.poll(() => pane.element().contains(document.activeElement)).toBe(true)
    await userEvent.keyboard("{Escape}")
    await expect.element(pane).not.toBeInTheDocument()
    await expect.element(trigger).toHaveFocus()
  },
)

it.each([
  { surface: "menu", result: "returns issues" },
  { surface: "dialog", result: "returns issues" },
  { surface: "dialog", result: "fails its read" },
] as const)(
  "keeps the issue action opener when another host $result with the $surface open",
  async ({ surface, result }) => {
    let finish!: (response: Response) => void
    const workerIssues = new Promise<Response>((resolve) => {
      finish = resolve
    })
    await mount("issues", NARROWEST, "light", { readWorkerIssues: () => workerIssues })
    const trigger = page.getByRole("button", { name: `Actions for #12 ${issue.title}` })
    await trigger.click()
    const item = page.getByRole("menuitem", { name: "Create goal" })
    const dialog = page.getByRole("dialog", { name: "New goal" })
    if (surface === "dialog") await item.click()
    const open = surface === "menu" ? item : dialog
    await expect.element(open).toBeVisible()

    const succeeds = result === "returns issues"
    finish(
      succeeds
        ? Response.json([{ ...issue, number: 13, title: "Worker issue" }])
        : Response.json({ error: { message: "Worker read failed" } }, { status: 500 }),
    )
    // A modal menu or dialog hides other content from the accessibility tree.
    const answer = succeeds ? "Worker issue" : "Could not refresh issues"
    await expect.element(page.getByText(answer, { exact: true })).toBeVisible()
    await expect.element(open).toBeVisible()
    await userEvent.keyboard("{Escape}")
    await expect.element(open).not.toBeInTheDocument()
    await expect.element(trigger).toHaveFocus()
  },
)
