/**
 * The Status and Session columns of the Pull requests table in real layout,
 * in Chromium and WebKit (spec 026): each Status block is a pill on its own
 * row after its label, the rows aligned as the Hosts table aligns its meters,
 * and the Review and Babysit rows of the Session column are laid the same way.
 */

import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { render, screen } from "@testing-library/react"
import { MemoryRouter } from "react-router-dom"
import { expect, it } from "vitest"

import type { PullRequestDto } from "@/api"
import { TooltipProvider } from "@/components/ui/tooltip"
import { daemonFetch } from "@/test/browser-setup"
import { pull } from "@/test/pull-request"

import { PullRequestsPage } from "./pull-requests-page"

/** Mount the table over one page of `rows`, the daemon answering nothing else. */
async function mountTable(rows: PullRequestDto[]) {
  daemonFetch.mockImplementation(async (input: RequestInfo | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(input, init)
    if (new URL(request.url).pathname === "/v1/pull-requests")
      return Response.json({ pull_requests: rows, next_cursor: null })
    return Response.json([])
  })
  const client = new QueryClient({ defaultOptions: { queries: { retry: false, gcTime: 0 } } })
  render(
    <QueryClientProvider client={client}>
      <TooltipProvider delay={0}>
        <MemoryRouter initialEntries={["/forge/pull-requests"]}>
          <PullRequestsPage />
        </MemoryRouter>
      </TooltipProvider>
    </QueryClientProvider>,
  )
  await screen.findByRole("row", { name: /^Open #42 / })
}

/** The cell of `column` in the row of request 42. */
function cellOf(column: string): HTMLElement {
  const row = screen.getByRole("row", { name: /^Open #42 / })
  const headers = screen.getAllByRole("columnheader").map((header) => header.textContent)
  return row.querySelectorAll("td")[headers.indexOf(column)] as HTMLElement
}

/** Whether `element` is drawn as a pill: one short line with fully round ends. */
function expectPill(element: Element) {
  const box = element.getBoundingClientRect()
  const style = getComputedStyle(element)
  expect(box.height, `${element.textContent} is one short line`).toBeLessThanOrEqual(24)
  expect(box.width, `${element.textContent} is wider than tall`).toBeGreaterThan(box.height)
  expect(
    Number.parseFloat(style.borderTopLeftRadius),
    `${element.textContent} has round ends`,
  ).toBeGreaterThanOrEqual(box.height / 2)
}

/** The vertical middle of `element`. */
function middle(element: Element): number {
  const box = element.getBoundingClientRect()
  return box.top + box.height / 2
}

it("shows each Status block as a pill on its own row, the labels and pills in two aligned columns", async () => {
  await mountTable([{ ...pull, checks: "failure", review_decision: "changes_requested" }])
  const rows = [...cellOf("Status").querySelectorAll("[data-status-row]")]
  expect(rows.map((row) => row.getAttribute("data-status-row"))).toEqual(["CI", "Forge", "State"])

  const labels = rows.map((row) => row.children[0] as Element)
  const pills = rows.map((row) => row.children[1] as Element)
  expect(pills.map((pill) => pill.textContent)).toEqual(["Failing", "Changes requested", "Active"])
  for (const pill of pills) expectPill(pill)
  for (const [index, row] of rows.entries()) {
    // The label and its pill sit on one line.
    expect(
      Math.abs(middle(labels[index] as Element) - middle(pills[index] as Element)),
    ).toBeLessThan(1)
    // Each row starts under the one before it.
    const before = rows[index - 1]
    if (before)
      expect(row.getBoundingClientRect().top).toBeGreaterThanOrEqual(
        before.getBoundingClientRect().bottom,
      )
  }
  const lefts = (elements: Element[]) => elements.map((each) => each.getBoundingClientRect().left)
  const [labelLeft] = lefts(labels)
  const [pillLeft] = lefts(pills)
  for (const left of lefts(labels)) expect(Math.abs(left - (labelLeft as number))).toBeLessThan(1)
  for (const left of lefts(pills)) expect(Math.abs(left - (pillLeft as number))).toBeLessThan(1)
  // The pills start after the widest label.
  const labelRight = Math.max(...labels.map((label) => label.getBoundingClientRect().right))
  expect(pillLeft as number).toBeGreaterThan(labelRight)
})

it("shows the Review and Babysit rows of the Session column as the Status rows, each pill a link", async () => {
  await mountTable([
    {
      ...pull,
      review_asked: true,
      review_session_id: "review-1",
      ariadne_review_result: "no_changes_required",
      babysit_asked: true,
      babysit_session_id: "keeper-1",
    },
  ])
  const rows = [...cellOf("Session").querySelectorAll("[data-session-line]")]
  expect(rows.map((row) => row.getAttribute("data-session-line"))).toEqual(["review", "babysit"])

  const labels = rows.map((row) => row.children[0] as Element)
  const review = screen.getByRole("link", { name: "Open the review session of #42" })
  const babysit = screen.getByRole("link", { name: "Open the babysit session of #42" })
  expect(labels.map((label) => label.textContent)).toEqual(["Review", "Babysit"])
  expect([review.textContent, babysit.textContent]).toEqual(["Approved", "Ongoing"])
  for (const pill of [review, babysit]) expectPill(pill)

  // Each label and its pill sit on one line, and Babysit is under Review.
  expect(Math.abs(middle(labels[0] as Element) - middle(review))).toBeLessThan(1)
  expect(Math.abs(middle(labels[1] as Element) - middle(babysit))).toBeLessThan(1)
  expect(babysit.getBoundingClientRect().top).toBeGreaterThanOrEqual(
    review.getBoundingClientRect().bottom,
  )
  // The labels share a left edge, the pills another, after the widest label.
  const [reviewLabel, babysitLabel] = labels.map((label) => label.getBoundingClientRect())
  expect(Math.abs((reviewLabel?.left ?? 0) - (babysitLabel?.left ?? 0))).toBeLessThan(1)
  const pillLeft = review.getBoundingClientRect().left
  expect(Math.abs(babysit.getBoundingClientRect().left - pillLeft)).toBeLessThan(1)
  expect(pillLeft).toBeGreaterThan(Math.max(reviewLabel?.right ?? 0, babysitLabel?.right ?? 0))

  // The Session column comes right after the Status column.
  const headers = screen.getAllByRole("columnheader").map((header) => header.textContent)
  expect(headers.indexOf("Session")).toBe(headers.indexOf("Status") + 1)
})
