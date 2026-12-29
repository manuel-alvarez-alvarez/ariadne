// @vitest-environment jsdom
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { expect, it, vi } from "vitest"
import { DetailPanels } from "@/components/detail-panels"
import { dispatchDomainEvent } from "@/events/dispatch"
import { aForge, aRepository } from "@/test/fixtures"
import { daemonFetch, jsonResponse, renderScreen } from "@/test/harness"
import { pull } from "@/test/pull-request"
import { PullRequestsPage } from "./pull-requests-page"

/** One page of `GET /v1/pull-requests`: the last one where `next` is null. */
function page(rows: (typeof pull)[], next: string | null = null) {
  return jsonResponse({ pull_requests: rows, next_cursor: next })
}

/**
 * An `IntersectionObserver` stand-in: jsdom has none. `reach()` tells the
 * newest observer that its mark under the table scrolled into view.
 */
function stubObserver() {
  type Callback = (entries: { isIntersecting: boolean }[]) => void
  const observers: Callback[] = []
  let made = 0
  vi.stubGlobal(
    "IntersectionObserver",
    class {
      callback: Callback
      constructor(callback: Callback) {
        this.callback = callback
        observers.push(callback)
        made += 1
      }
      observe() {}
      disconnect() {
        observers.splice(observers.indexOf(this.callback), 1)
      }
    },
  )
  return {
    reach: () => act(() => observers.at(-1)?.([{ isIntersecting: true }])),
    count: () => made,
  }
}

/** The search params of every `GET /v1/pull-requests` sent. */
function listsOf(requests: Request[]) {
  return requests
    .filter((r) => new URL(r.url).pathname === "/v1/pull-requests")
    .map((r) => new URL(r.url).searchParams)
}

it("renders rows, updates from an event, and opens the floating panel", async () => {
  let row = pull
  daemonFetch.mockImplementation(async (input) => {
    const request = input as Request
    const path = new URL(request.url).pathname
    if (path === "/v1/repositories")
      return jsonResponse([aRepository({ id: "repo", forge: aForge({ enabled: true }) })])
    if (path === "/v1/pull-requests") return page([row])
    return jsonResponse(row)
  })
  const { queryClient, location } = renderScreen(
    <>
      <PullRequestsPage />
      <DetailPanels />
    </>,
    { route: "/forge/pull-requests" },
  )
  expect(
    (await screen.findByRole("link", { name: /^Pull request #42\b/ })).getAttribute("href"),
  ).toBe(pull.url)
  row = { ...pull, checks: "success" }
  act(() =>
    dispatchDomainEvent(queryClient, "local", {
      event: "pull_requests_changed",
      data: { repository_id: "repo" },
    }),
  )
  expect(await screen.findByText("Passing")).toBeTruthy()
  expect(screen.getByRole("button", { name: "Actions for #42 Fix widgets" })).toBeTruthy()
  await userEvent
    .setup({ delay: null })
    .click(screen.getByRole("row", { name: "Open #42 Fix widgets" }))
  expect(location.url).toBe("/forge/pull-requests?pr=repo%3A42")
  expect(await screen.findByText("Unanswered comments")).toBeTruthy()
})

/** Render the table over one page of `rows`. */
function renderRows(rows: (typeof pull)[]) {
  daemonFetch.mockImplementation(async (input) => {
    const path = new URL((input as Request).url).pathname
    if (path === "/v1/pull-requests") return page(rows)
    return jsonResponse([])
  })
  return renderScreen(<PullRequestsPage />, { route: "/forge/pull-requests" })
}

/** The cell of `column` in the row of request `number`. */
async function cellOf(number: number, column: string) {
  const row = await screen.findByRole("row", { name: new RegExp(`^Open #${number} `) })
  const headers = screen.getAllByRole("columnheader").map((header) => header.textContent)
  return row.querySelectorAll("td")[headers.indexOf(column)] as HTMLElement
}

/** Each Status pill of request `number`: its block, then the word it shows. */
async function statusPillsOf(number: number) {
  const pills = (await cellOf(number, "Status")).querySelectorAll("[data-status-pill]")
  return [...pills].map(
    (pill) =>
      `${pill.getAttribute("data-status-pill")} ${pill.querySelector("[data-pill-value]")?.textContent}`,
  )
}

/** Each line of the Ariadne column of request `number`: the work's name, then how it stands. */
async function sessionRowsOf(number: number) {
  const rows = (await cellOf(number, "Ariadne")).querySelectorAll("[data-session-line]")
  return [...rows].map((row) => row.querySelector("a")?.textContent)
}

it("reads each row in one order: the request, its status, Ariadne's work, its activity, its actions", async () => {
  renderRows([pull])
  await cellOf(42, "Status")
  const headers = screen.getAllByRole("columnheader").map((header) => header.textContent)
  expect(headers).toEqual(["Request", "Status", "Ariadne", "Activity", "Actions"])
  // The actions column is named for a screen reader alone.
  expect(screen.getAllByRole("columnheader")[4]?.querySelector(".sr-only")).toBeTruthy()
})

it("shows the CI, forge approval and request state pills in that order in the Status column", async () => {
  renderRows([
    { ...pull, number: 1, checks: "pending", review_decision: "review_required", draft: true },
    { ...pull, number: 2, checks: "success", review_decision: "approved" },
    {
      ...pull,
      number: 3,
      checks: "failure",
      review_decision: "changes_requested",
      state: "merged",
    },
    { ...pull, number: 4, checks: "none", review_decision: "none", state: "closed" },
  ])
  expect(await statusPillsOf(1)).toEqual(["CI Pending", "Forge Review required", "State Draft"])
  expect(await statusPillsOf(2)).toEqual(["CI Passing", "Forge Approved", "State Active"])
  expect(await statusPillsOf(3)).toEqual(["CI Failing", "Forge Changes requested", "State Merged"])
  expect(await statusPillsOf(4)).toEqual(["CI No checks", "Forge No decision", "State Closed"])
  expect((await cellOf(1, "Request")).textContent).not.toContain("Draft")
})

it("shows Unknown in a Status pill whose value it does not know", async () => {
  renderRows([
    {
      ...pull,
      checks: "stale" as typeof pull.checks,
      review_decision: "dismissed" as typeof pull.review_decision,
      state: "locked" as typeof pull.state,
    },
  ])
  expect(await statusPillsOf(42)).toEqual(["CI Unknown", "Forge Unknown", "State Unknown"])
})

it("names the block of each Status pill and draws an icon beside its word, so no status is a colour alone", async () => {
  renderRows([{ ...pull, checks: "failure", review_decision: "approved" }])
  const pills = (await cellOf(42, "Status")).querySelectorAll("[data-status-pill]")
  expect([...pills].map((pill) => pill.textContent)).toEqual([
    "CI checks: Failing",
    "Forge approval: Approved",
    "Request state: Active",
  ])
  for (const pill of pills) {
    expect(pill.querySelector("svg[aria-hidden='true']")).toBeTruthy()
    expect(pill.getAttribute("title")).toBe(pill.textContent)
  }
})

it("names the request's repository in its group heading and not in its row", async () => {
  daemonFetch.mockImplementation(async (input) => {
    const path = new URL((input as Request).url).pathname
    if (path === "/v1/repositories")
      return jsonResponse([aRepository({ id: "repo", forge: aForge({ enabled: true }) })])
    if (path === "/v1/pull-requests") return page([pull])
    return jsonResponse([])
  })
  renderScreen(<PullRequestsPage />, { route: "/forge/pull-requests" })
  const heading = await waitFor(() => {
    const found = document.querySelector("[data-repository]")
    expect(found).toBeTruthy()
    return found as Element
  })
  expect(heading.textContent).toBe("github.com/acme/widgets")
  const request = await cellOf(42, "Request")
  expect(request.textContent).not.toContain("acme/widgets")
  // The author and the branches stay on the row; the link names the repository.
  expect(request.textContent).toContain("by someone")
  expect(request.querySelector("[data-branches]")?.textContent).toBe("fix → main")
  expect(
    within(request).getByRole("link", { name: "Pull request #42 in acme/widgets: Fix widgets" }),
  ).toBeTruthy()
})

it("has no Ariadne review column and no Ariadne pill in the Request column", async () => {
  renderRows([
    {
      ...pull,
      review_asked: true,
      review_session_id: "review-1",
      babysit_asked: true,
      babysit_session_id: "keeper-1",
    },
  ])
  const request = await cellOf(42, "Request")
  expect(request.textContent).not.toMatch(/Ariadne|Review|Babysit/)
  expect(screen.queryByRole("columnheader", { name: "Ariadne review" })).toBeNull()
})

it("shows a Review row whose pill links to the review session while Ariadne reviews", async () => {
  renderRows([
    {
      ...pull,
      number: 1,
      review_asked: true,
      review_session_id: "review-1",
      session_id: "review-1",
    },
    { ...pull, number: 2 },
  ])
  const link = await screen.findByRole("link", { name: "Open the review session of #1" })
  expect(link.textContent).toBe("Review Ongoing")
  expect(link.getAttribute("href")).toContain("session=review-1")
  // The newest session is the review session, so there is no Open link.
  expect(await sessionRowsOf(1)).toEqual(["Review Ongoing"])
  expect((await cellOf(2, "Ariadne")).textContent).toBe("")
})

it("shows the Review pill Approved only when Ariadne approves the current head, else Ongoing", async () => {
  const reviewing = { ...pull, review_asked: true, review_session_id: "review" }
  renderRows([
    { ...reviewing, number: 1, ariadne_review_result: "no_changes_required" },
    { ...reviewing, number: 2, ariadne_review_result: "findings" },
    { ...reviewing, number: 3, ariadne_review_result: "incomplete" },
    { ...reviewing, number: 4, ariadne_review_result: null },
  ])
  expect(await sessionRowsOf(1)).toEqual(["Review Approved"])
  expect(await sessionRowsOf(2)).toEqual(["Review Ongoing"])
  expect(await sessionRowsOf(3)).toEqual(["Review Ongoing"])
  expect(await sessionRowsOf(4)).toEqual(["Review Ongoing"])
})

it("shows a Babysit row whose pill links to the babysit session while Ariadne babysits", async () => {
  renderRows([
    {
      ...pull,
      role: "author",
      author_login: "me",
      babysit_asked: true,
      babysit_session_id: "keeper-1",
      session_id: "keeper-1",
    },
  ])
  const link = await screen.findByRole("link", { name: "Open the babysit session of #42" })
  expect(link.textContent).toBe("Babysit Ongoing")
  expect(link.getAttribute("href")).toContain("session=keeper-1")
  expect(await sessionRowsOf(42)).toEqual(["Babysit Ongoing"])
})

it("shows the Babysit pill Approved only when the forge approves the request, else Ongoing", async () => {
  const babysat = { ...pull, babysit_asked: true, babysit_session_id: "keeper" }
  renderRows([
    { ...babysat, number: 1, review_decision: "approved" },
    { ...babysat, number: 2, review_decision: "changes_requested" },
    { ...babysat, number: 3, review_decision: "none" },
  ])
  expect(await sessionRowsOf(1)).toEqual(["Babysit Approved"])
  expect(await sessionRowsOf(2)).toEqual(["Babysit Ongoing"])
  expect(await sessionRowsOf(3)).toEqual(["Babysit Ongoing"])
})

it("shows the Review row above the Babysit row when Ariadne does both", async () => {
  renderRows([
    {
      ...pull,
      review_asked: true,
      review_session_id: "review-1",
      ariadne_review_result: "no_changes_required",
      babysit_asked: true,
      babysit_session_id: "keeper-1",
    },
  ])
  expect(await sessionRowsOf(42)).toEqual(["Review Approved", "Babysit Ongoing"])
})

it("shows an Open link only for the session of the task that opened the request", async () => {
  renderRows([
    { ...pull, number: 1, role: "author", origin_task_id: "task-1", session_id: "author-1" },
    // A review that stopped leaves its session the newest on the request.
    { ...pull, number: 2, session_id: "review-old" },
  ])
  const open = await screen.findByRole("link", { name: "Open the session of #1" })
  expect(open.textContent).toBe("Task Open")
  expect(open.getAttribute("href")).toContain("session=author-1")
  expect(await sessionRowsOf(1)).toEqual(["Task Open"])
  expect((await cellOf(2, "Ariadne")).textContent).toBe("")
})

it("opens the request's panel from a click on empty space in the Ariadne cell, and its session from the pill", async () => {
  const { location } = renderRows([
    { ...pull, number: 1, review_asked: true, review_session_id: "review-1" },
    { ...pull, number: 2 },
  ])
  // An empty Ariadne cell, and the space beside a pill in a full one.
  fireEvent.click(await cellOf(2, "Ariadne"))
  expect(location.url).toBe("/forge/pull-requests?pr=repo%3A2")
  fireEvent.click((await cellOf(1, "Ariadne")).querySelector("[data-session-line]") as Element)
  expect(location.url).toBe("/forge/pull-requests?pr=repo%3A1")
  fireEvent.click(screen.getByRole("link", { name: "Open the review session of #1" }))
  expect(location.url).toBe("/forge/pull-requests?session=review-1")
})

it("opens the request's panel from a click beside the Actions button, and only the menu from the button", async () => {
  const { location } = renderRows([pull])
  fireEvent.click(await screen.findByRole("button", { name: "Actions for #42 Fix widgets" }))
  expect(location.url).toBe("/forge/pull-requests")
  const row = screen.getByRole("row", { name: /^Open #42 / })
  fireEvent.click(row.querySelectorAll("td")[4] as Element)
  expect(location.url).toBe("/forge/pull-requests?pr=repo%3A42")
})

it("opens the same request panel from the first menu item", async () => {
  const { location } = renderRows([pull])
  const user = userEvent.setup({ delay: null })
  await user.click(await screen.findByRole("button", { name: "Actions for #42 Fix widgets" }))
  const first = (await screen.findAllByRole("menuitem"))[0] as HTMLElement
  expect(first.textContent).toBe("Open")
  await user.click(first)
  expect(location.url).toBe("/forge/pull-requests?pr=repo%3A42")
})

it("lists every open request by default, narrows to mine or to review requests, and adds none by hand", async () => {
  const requests: Request[] = []
  daemonFetch.mockImplementation(async (input) => {
    const request = input as Request
    requests.push(request)
    if (new URL(request.url).pathname === "/v1/pull-requests") return page([pull])
    return jsonResponse([pull])
  })
  const { location } = renderScreen(<PullRequestsPage />, { route: "/forge/pull-requests" })
  await screen.findByRole("link", { name: /^Pull request #42\b/ })
  expect(screen.queryByRole("button", { name: "Add pull request" })).toBeNull()
  expect(screen.queryByRole("switch", { name: "Include closed and merged" })).toBeNull()
  const lists = () => listsOf(requests)
  const roles = () => lists().map((params) => params.get("role"))
  expect(roles()).toContain(null)
  expect(screen.getByRole("button", { name: "All" }).getAttribute("aria-pressed")).toBe("true")

  await userEvent.setup({ delay: null }).click(screen.getByRole("button", { name: "Mine" }))
  await waitFor(() => expect(roles()).toContain("author"))
  expect(location.url).toBe("/forge/pull-requests?role=author")
  await userEvent
    .setup({ delay: null })
    .click(screen.getByRole("button", { name: "Review requests" }))
  await waitFor(() =>
    expect(lists().some((p) => p.get("role") === "reviewer" && p.get("requested") === "true")).toBe(
      true,
    ),
  )
  // Open requests alone: nothing asks for the closed and merged ones.
  expect(requests.every((r) => new URL(r.url).searchParams.get("state") === null)).toBe(true)
})

it("filters and refreshes through the same routes as the CLI", async () => {
  const requests: Request[] = []
  daemonFetch.mockImplementation(async (input) => {
    const request = input as Request
    requests.push(request)
    if (new URL(request.url).pathname === "/v1/repositories")
      return jsonResponse([aRepository({ id: "repo", forge: aForge({ enabled: true }) })])
    if (request.method === "POST") return new Response(null, { status: 202 })
    if (new URL(request.url).pathname === "/v1/pull-requests") return page([pull])
    return jsonResponse([pull])
  })
  renderScreen(<PullRequestsPage />)
  await screen.findByRole("link", { name: /^Pull request #42\b/ })
  await userEvent
    .setup({ delay: null })
    .click(screen.getByRole("combobox", { name: "Filter by repository" }))
  await userEvent
    .setup({ delay: null })
    .click(await screen.findByRole("option", { name: "acme/widgets" }))
  await userEvent.setup({ delay: null }).click(screen.getByRole("button", { name: "Mine" }))
  await userEvent.setup({ delay: null }).click(screen.getByRole("button", { name: "Refresh" }))
  await waitFor(() => expect(requests.some((r) => r.method === "POST")).toBe(true))
  expect(
    requests.some(
      (r) =>
        new URL(r.url).searchParams.get("repo") === "repo" &&
        new URL(r.url).searchParams.get("role") === "author",
    ),
  ).toBe(true)
  expect(
    requests.some(
      (r) =>
        r.method === "POST" &&
        new URL(r.url).pathname === "/v1/pull-requests/refresh" &&
        new URL(r.url).searchParams.get("repo") === "repo",
    ),
  ).toBe(true)
})

it("opens a request's session panel from its row and shows its unanswered comments", async () => {
  const row = {
    ...pull,
    role: "author",
    origin_task_id: "task-1",
    session_id: "01JSESS00000000000000PULL1",
  }
  daemonFetch.mockImplementation(async (input) => {
    const path = new URL((input as Request).url).pathname
    if (path === "/v1/pull-requests") return page([row, { ...pull, id: "pull-7", number: 7 }])
    return jsonResponse([])
  })
  const { location } = renderScreen(<PullRequestsPage />, {
    route: "/forge/pull-requests?pr=repo%3A42",
  })
  const link = await screen.findByRole("link", { name: "Open the session of #42" })
  // A request with no session yet has nothing to open.
  expect(screen.queryByRole("link", { name: "Open the session of #7" })).toBeNull()
  expect(link.closest("tr")?.textContent).toContain(String(pull.unanswered_comments))
  await userEvent.setup({ delay: null }).click(link)
  expect(location.url).toBe(`/forge/pull-requests?session=${row.session_id}`)
})

it("sends the text filter to the daemon and shows every matching row across pages", async () => {
  const observer = stubObserver()
  const other = { ...pull, id: "pull-7", number: 7, title: "Add gadgets", body: "Ships gadgets." }
  const third = { ...pull, id: "pull-3", number: 3, title: "Fix more widgets" }
  const requests: Request[] = []
  daemonFetch.mockImplementation(async (input) => {
    const request = input as Request
    requests.push(request)
    if (new URL(request.url).pathname !== "/v1/pull-requests") return jsonResponse([])
    const params = new URL(request.url).searchParams
    if (!params.get("q")) return page([pull, other])
    // The daemon filters every request; the matches span two pages.
    return params.get("cursor") === "widgets-2" ? page([third]) : page([pull], "widgets-2")
  })
  const { location } = renderScreen(<PullRequestsPage />, { route: "/forge/pull-requests" })
  await screen.findByRole("link", { name: /^Pull request #7\b/ })

  fireEvent.change(screen.getByRole("searchbox", { name: "Filter by text" }), {
    target: { value: "widgets" },
  })
  await waitFor(() => expect(screen.queryByRole("link", { name: /^Pull request #7\b/ })).toBeNull())
  expect(listsOf(requests).some((params) => params.get("q") === "widgets")).toBe(true)
  expect(location.url).toBe("/forge/pull-requests?q=widgets")
  observer.reach()
  expect(await screen.findByRole("link", { name: /^Pull request #3\b/ })).toBeTruthy()
  expect(screen.getByRole("link", { name: /^Pull request #42\b/ })).toBeTruthy()
  expect(
    listsOf(requests).some((p) => p.get("q") === "widgets" && p.get("cursor") === "widgets-2"),
  ).toBe(true)
})

it("loads the next page near the end, and an event reads the list again from its first page", async () => {
  const observer = stubObserver()
  const seven = { ...pull, id: "pull-7", number: 7, title: "Add gadgets" }
  const requests: Request[] = []
  daemonFetch.mockImplementation(async (input) => {
    const request = input as Request
    requests.push(request)
    if (new URL(request.url).pathname !== "/v1/pull-requests") return jsonResponse([])
    return new URL(request.url).searchParams.get("cursor") === "page-2"
      ? page([seven])
      : page([pull], "page-2")
  })
  const { queryClient } = renderScreen(<PullRequestsPage />, { route: "/forge/pull-requests" })
  await screen.findByRole("link", { name: /^Pull request #42\b/ })
  // The first page alone, until the table scrolls near its end.
  expect(screen.queryByRole("link", { name: /^Pull request #7\b/ })).toBeNull()
  expect(listsOf(requests).map((p) => p.get("cursor"))).toEqual([null])
  const count = () => document.querySelector("[data-group-count]")?.textContent
  expect(count()).toBe("1 loaded")

  observer.reach()
  expect(await screen.findByRole("link", { name: /^Pull request #7\b/ })).toBeTruthy()
  expect(count()).toBe("2")
  // The last page has no cursor, so nothing is left to watch for.
  const observers = observer.count()
  observer.reach()
  expect(observer.count()).toBe(observers)

  requests.length = 0
  act(() =>
    dispatchDomainEvent(queryClient, "local", {
      event: "pull_requests_changed",
      data: { repository_id: "repo" },
    }),
  )
  await waitFor(() => expect(listsOf(requests).map((p) => p.get("cursor"))[0]).toBe(null))
})

it("stops loading pages by itself once the next page fails", async () => {
  const observer = stubObserver()
  const requests: Request[] = []
  daemonFetch.mockImplementation(async (input) => {
    const request = input as Request
    requests.push(request)
    if (new URL(request.url).pathname !== "/v1/pull-requests") return jsonResponse([])
    if (new URL(request.url).searchParams.get("cursor") === "page-2")
      return jsonResponse({ error: { code: "internal", message: "boom" } }, 500)
    return page([pull], "page-2")
  })
  renderScreen(<PullRequestsPage />, { route: "/forge/pull-requests" })
  await screen.findByRole("link", { name: /^Pull request #42\b/ })

  observer.reach()
  // The first page stays on screen, so the failed page reads as a failed refresh.
  expect(await screen.findByText("Could not refresh pull requests")).toBeTruthy()
  // The failed page leaves no live observer: the mark cannot ask again by itself.
  await act(async () => {})
  observer.reach()
  await act(async () => {})
  expect(listsOf(requests).map((p) => p.get("cursor"))).toEqual([null, "page-2"])
})

it("offers a refresh only while a repository in view polls or its webhook is down", async () => {
  const live = aRepository({
    id: "live",
    forge: aForge({ enabled: true, webhook: { ...aForge().webhook, state: "live" } }),
  })
  const polled = aRepository({
    id: "polled",
    forge: aForge({ enabled: true, name: "gadgets" }),
  })
  daemonFetch.mockImplementation(async (input) => {
    const path = new URL((input as Request).url).pathname
    if (path === "/v1/repositories") return jsonResponse([live, polled])
    if (path === "/v1/forge/tunnel")
      return jsonResponse({ enabled: true, state: "up", url: null, listen: null, since: null })
    if (path === "/v1/pull-requests") return page([pull])
    return jsonResponse([pull])
  })
  renderScreen(<PullRequestsPage />, { route: "/forge/pull-requests?repo=live" })
  await screen.findByRole("link", { name: /^Pull request #42\b/ })
  // The live webhook brings every change on its own.
  await waitFor(() => expect(screen.queryByRole("button", { name: "Refresh" })).toBeNull())

  await userEvent
    .setup({ delay: null })
    .click(screen.getByRole("combobox", { name: "Filter by repository" }))
  await userEvent
    .setup({ delay: null })
    .click(await screen.findByRole("option", { name: "acme/gadgets" }))
  expect(await screen.findByRole("button", { name: "Refresh" })).toBeTruthy()
})

it("shows skeletons for refresh and repository labels until remote data answers", async () => {
  daemonFetch.mockImplementation(async (input) => {
    const path = new URL((input as Request).url).pathname
    if (path === "/v1/hosts") return jsonResponse([])
    if (path === "/v1/pull-requests") return page([pull])
    return new Promise(() => {})
  })
  renderScreen(<PullRequestsPage />, { route: "/forge/pull-requests" })
  expect(await screen.findByLabelText("Loading repository")).toBeTruthy()
  expect(screen.getByLabelText("Loading refresh").getAttribute("data-slot")).toBe("skeleton")
  expect(screen.queryByRole("button", { name: "Refresh" })).toBeNull()
})

it("keeps PR links independent from row navigation and visible to the desktop opener", async () => {
  daemonFetch.mockImplementation(async (input) => {
    const path = new URL((input as Request).url).pathname
    if (path === "/v1/pull-requests") return page([pull])
    return jsonResponse([])
  })
  const { location } = renderScreen(<PullRequestsPage />, { route: "/forge/pull-requests" })
  const link = await screen.findByRole("link", { name: /^Pull request #42\b/ })
  const received = vi.fn()
  document.addEventListener("click", received)
  try {
    expect(fireEvent.click(link)).toBe(true)
    expect(received).toHaveBeenCalledTimes(1)
    expect(location.url).toBe("/forge/pull-requests")
  } finally {
    document.removeEventListener("click", received)
  }
})

it("groups repository requests alphabetically and orders numbers descending", async () => {
  daemonFetch.mockImplementation(async (input) => {
    const path = new URL((input as Request).url).pathname
    if (path === "/v1/repositories")
      return jsonResponse([
        aRepository({
          id: "z",
          forge: aForge({ host: "github.com", owner: "org", name: "zebra", enabled: true }),
        }),
        aRepository({
          id: "a",
          forge: aForge({ host: "github.com", owner: "org", name: "apple", enabled: true }),
        }),
      ])
    if (path === "/v1/pull-requests")
      return page([
        { ...pull, repository_id: "z", number: 90 },
        { ...pull, repository_id: "a", number: 2 },
        { ...pull, repository_id: "a", number: 12 },
      ])
    return jsonResponse([])
  })
  renderScreen(<PullRequestsPage />, { route: "/forge/pull-requests" })
  await waitFor(() =>
    expect(
      [...document.querySelectorAll("[data-repository]")].map((group) => group.textContent),
    ).toEqual(["github.com/org/apple", "github.com/org/zebra"]),
  )
  expect(
    screen
      .getAllByRole("row")
      .filter((row) => row.getAttribute("aria-label")?.startsWith("Open #"))
      .map((row) => row.getAttribute("aria-label")),
  ).toEqual(["Open #12 Fix widgets", "Open #2 Fix widgets", "Open #90 Fix widgets"])
})

it("offers row actions without opening the request panel", async () => {
  daemonFetch.mockImplementation(async (input) => {
    const path = new URL((input as Request).url).pathname
    if (path === "/v1/pull-requests") return page([pull])
    return jsonResponse([])
  })
  const { location } = renderScreen(<PullRequestsPage />, { route: "/forge/pull-requests" })
  const user = userEvent.setup({ delay: null })
  await user.click(await screen.findByRole("button", { name: "Actions for #42 Fix widgets" }))
  expect(await screen.findByRole("menuitem", { name: /Start review/ })).toBeTruthy()
  expect(screen.getByRole("menuitem", { name: /Start babysit/ })).toBeTruthy()
  expect(location.url).toBe("/forge/pull-requests")
  await user.click(screen.getByRole("menuitem", { name: /Start review/ }))
  expect(await screen.findByRole("dialog", { name: "Start an Ariadne review" })).toBeTruthy()
  expect(location.url).toBe("/forge/pull-requests")
})

it("shows action progress, blocks another submission, and reports errors on the row", async () => {
  let reject!: (reason: Error) => void
  let stops = 0
  const pending = new Promise<Response>((_, fail) => {
    reject = fail
  })
  daemonFetch.mockImplementation(async (input) => {
    const request = input as Request
    const path = new URL(request.url).pathname
    if (request.method === "PUT" && path.endsWith("/ariadne-review")) {
      stops += 1
      return pending
    }
    if (path === "/v1/pull-requests") return page([{ ...pull, review_asked: true }])
    return jsonResponse([])
  })
  renderScreen(<PullRequestsPage />, { route: "/forge/pull-requests" })
  const user = userEvent.setup({ delay: null })
  await user.click(await screen.findByRole("button", { name: "Actions for #42 Fix widgets" }))
  const stop = await screen.findByRole("menuitem", { name: "Stop review" })
  expect(stop.getAttribute("data-variant")).toBe("destructive")
  await user.click(stop)
  const trigger = screen.getByRole("button", { name: "Actions for #42 Fix widgets" })
  expect(screen.getByRole("status").textContent).toBe("Action in progress")
  await user.click(trigger)
  const busy = await screen.findByRole("menuitem", { name: "Stop review" })
  expect(busy.getAttribute("aria-disabled")).toBe("true")
  expect(busy.textContent).toContain("In progress")
  expect(stops).toBe(1)
  await act(async () => {
    reject(new Error("Connection refused"))
  })
  expect(await screen.findByText("Could not change Ariadne's review")).toBeTruthy()
  expect(screen.queryByText("Action in progress")).toBeNull()
})
