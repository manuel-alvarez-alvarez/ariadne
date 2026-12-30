// @vitest-environment jsdom
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { expect, it, vi } from "vitest"
import { DetailPanels } from "@/components/detail-panels"
import { dispatchDomainEvent } from "@/events/dispatch"
import { aForge, aRepository } from "@/test/fixtures"
import { daemonFetch, jsonResponse, renderScreen } from "@/test/harness"
import { stubObserver } from "@/test/near-end"
import { TestPageHeader } from "@/test/page-header"
import { pull } from "@/test/pull-request"
import { PullRequestsPage } from "./pull-requests-page"

/** One page of `GET /v1/pull-requests`: the last one where `next` is null. */
function page(rows: (typeof pull)[], next: string | null = null) {
  return jsonResponse({ pull_requests: rows, next_cursor: next })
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
  expect(await screen.findByRole("group", { name: "CI checks: Passing" })).toBeTruthy()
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

/** The one icon of `column` in the row of request `number`: its words, its shape and its colour. */
async function iconOf(number: number, column: string, name?: RegExp) {
  const icon = within(await cellOf(number, column)).getByRole("img", { name })
  const shape = [...(icon.querySelector("svg")?.classList ?? [])].find((name) =>
    name.startsWith("lucide-"),
  )
  return {
    name: icon.getAttribute("aria-label"),
    shape,
    tone: [...icon.classList].find((name) => name.startsWith("text-")),
  }
}

/** The one pill of `column` in the row of request `number`: its name, its word, its shape and its tint. */
async function pillOf(number: number, column: string, name?: RegExp) {
  const pill = within(await cellOf(number, column)).getByRole("group", { name })
  const classes = [...pill.classList]
  expect(classes).toContain("rounded-full")
  return {
    name: pill.getAttribute("aria-label"),
    word: pill.textContent,
    shape: [...(pill.querySelector("svg")?.classList ?? [])].find((name) =>
      name.startsWith("lucide-"),
    ),
    tint: classes.find((name) => name.startsWith("bg-")),
  }
}

const GOOD = "bg-status-done-soft"
const BAD = "bg-status-danger-soft"
const RUNNING = "bg-status-active-soft"
const WAITING = "bg-status-warn-soft"
const QUIET = "bg-muted"

/** The two rows of the Ariadne work cell of request `number`. */
async function placesOf(number: number) {
  const cell = await cellOf(number, "Ariadne work")
  return [...cell.querySelectorAll<HTMLElement>("[data-work-place]")]
}

/** The words and the names of the links in each of the two rows. */
async function workOf(number: number) {
  return (await placesOf(number)).map((place) =>
    within(place)
      .queryAllByRole("link")
      .map((link) => [link.textContent, link.getAttribute("aria-label")]),
  )
}

it("heads the table with one row of headings, none over another", async () => {
  renderRows([pull])
  await cellOf(42, "CI")
  expect(document.querySelectorAll("thead tr")).toHaveLength(1)
  expect(screen.getAllByRole("columnheader").map((head) => head.textContent)).toEqual([
    "Request",
    "CI",
    "Approval",
    "Ariadne work",
    "Updated",
    "Actions",
  ])
  expect(document.querySelector("thead th[scope=colgroup]")).toBeNull()
  // The actions column is named for a screen reader alone.
  expect(screen.getAllByRole("columnheader")[5]?.querySelector(".sr-only")).toBeTruthy()
})

it("shows the forge approval over the Ariadne review, each a pill after its word", async () => {
  renderRows([{ ...pull, review_decision: "approved", ariadne_review_result: "findings" }])
  const lines = [...(await cellOf(42, "Approval")).querySelectorAll("[data-approval]")]
  expect(
    lines.map((line) => [
      line.firstElementChild?.textContent,
      line.lastElementChild?.textContent,
      line.lastElementChild?.ariaLabel,
    ]),
  ).toEqual([
    ["Forge", "Approved", "Forge approval: Approved"],
    ["Ariadne", "Findings", "Ariadne review: Findings"],
  ])
})

it("shows the state of a request as one icon before its title", async () => {
  renderRows([
    { ...pull, number: 1 },
    { ...pull, number: 2, draft: true },
    { ...pull, number: 3, state: "merged" },
    { ...pull, number: 4, state: "closed" },
    { ...pull, number: 5, state: "locked" },
  ])
  expect(await iconOf(1, "Request")).toEqual({
    name: "State: Open",
    shape: "lucide-git-pull-request",
    tone: "text-foreground",
  })
  expect(await iconOf(2, "Request")).toEqual({
    name: "State: Draft",
    shape: "lucide-git-pull-request-draft",
    tone: "text-muted-foreground",
  })
  expect((await iconOf(3, "Request")).name).toBe("State: Merged")
  expect((await iconOf(4, "Request")).name).toBe("State: Closed")
  expect((await iconOf(5, "Request")).name).toBe("State: Unknown")
  const cell = await cellOf(1, "Request")
  const [icon, title] = [within(cell).getByRole("img"), within(cell).getByText("Fix widgets")]
  expect(icon.compareDocumentPosition(title) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
})

it("links only the number to the forge, under a plain title and before the author", async () => {
  const { location } = renderRows([
    { ...pull, number: 1 },
    { ...pull, number: 2, role: "author", author_login: "me" },
  ])
  const request = await cellOf(1, "Request")
  const link = within(request).getByRole("link")
  expect(link.textContent).toBe("#1")
  expect(link.getAttribute("href")).toBe(pull.url)
  const facts = request.querySelector("[data-item-facts]") as HTMLElement
  expect(facts.textContent).toMatch(/^#1·by someone/)
  expect(facts.contains(link)).toBe(true)
  expect((await cellOf(2, "Request")).querySelector("[data-item-facts]")?.textContent).toMatch(
    /^#2·by you/,
  )
  // No branch and no unanswered comment count anywhere in the row.
  const row = request.closest("tr") as HTMLElement
  expect(row.textContent).not.toMatch(/→|unanswered|fix\b/)

  // The number opens only the forge; the title opens the panel.
  fireEvent.click(link)
  expect(location.url).toBe("/forge/pull-requests")
  fireEvent.click(within(request).getByText("Fix widgets"))
  expect(location.url).toBe("/forge/pull-requests?pr=repo%3A1")
})

it.each([
  ["success", "Passing", "lucide-check", GOOD],
  ["failure", "Failing", "lucide-x", BAD],
  ["pending", "Running", "lucide-loader-circle", RUNNING],
  ["none", "No checks", "lucide-minus", QUIET],
  ["stale", "Unknown", "lucide-circle-question-mark", QUIET],
])("shows the checks %s as a pill in the CI column", async (checks, word, shape, tint) => {
  renderRows([{ ...pull, checks }])
  expect(await pillOf(42, "CI")).toEqual({ name: `CI checks: ${word}`, word, shape, tint })
  // The narrow layout's "CI" label stands before it.
  expect((await cellOf(42, "CI")).textContent).toBe(`CI${word}`)
})

it.each([
  ["approved", "Approved", "lucide-check", GOOD],
  ["changes_requested", "Changes requested", "lucide-x", BAD],
  ["review_required", "Review required", "lucide-clock", WAITING],
  ["none", "No decision", "lucide-minus", QUIET],
  ["dismissed", "Unknown", "lucide-circle-question-mark", QUIET],
])(
  "shows the forge decision %s as a pill on the Forge row",
  async (review_decision, word, shape, tint) => {
    renderRows([{ ...pull, review_decision }])
    expect(await pillOf(42, "Approval", /^Forge approval/)).toEqual({
      name: `Forge approval: ${word}`,
      word,
      shape,
      tint,
    })
  },
)

it.each([
  ["no_changes_required", false, "No changes required", "lucide-check", GOOD],
  ["findings", true, "Findings", "lucide-x", BAD],
  ["incomplete", false, "Incomplete", "lucide-triangle-exclamation-point", WAITING],
  [null, true, "In progress", "lucide-loader-circle", RUNNING],
  [null, false, "No review", "lucide-minus", QUIET],
  ["postponed", false, "Unknown", "lucide-circle-question-mark", QUIET],
])(
  "shows the review result %s, asked %s, as a pill on the Ariadne row",
  async (ariadne_review_result, review_asked, word, shape, tint) => {
    renderRows([{ ...pull, ariadne_review_result, review_asked }])
    expect(await pillOf(42, "Approval", /^Ariadne review/)).toEqual({
      name: `Ariadne review: ${word}`,
      word,
      shape,
      tint,
    })
  },
)

it("names the fact and the value of a pill in its hint", async () => {
  renderRows([
    {
      ...pull,
      checks: "failure",
      review_decision: "approved",
      review_asked: true,
      review_session_id: "review-1",
    },
  ])
  const user = userEvent.setup({ delay: null })
  const hint = () => document.querySelector("[data-slot=tooltip-content]")?.textContent
  await user.hover(within(await cellOf(42, "CI")).getByRole("group"))
  await waitFor(() => expect(hint()).toBe("CI checks: Failing"))
  const approval = within(await cellOf(42, "Approval"))
  await user.hover(approval.getByRole("group", { name: /^Forge approval/ }))
  await waitFor(() => expect(hint()).toBe("Forge approval: Approved"))
  await user.hover(approval.getByRole("group", { name: /^Ariadne review/ }))
  await waitFor(() => expect(hint()).toBe("Ariadne review: In progress"))
  await user.hover(within(await cellOf(42, "Ariadne work")).getByRole("link"))
  await waitFor(() => expect(hint()).toBe("Open the review session of #42"))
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
  // The link names the repository.
  expect(
    within(request).getByRole("link", { name: "Pull request #42 in acme/widgets: Fix widgets" }),
  ).toBeTruthy()
})

it("links the review session in the second row while Ariadne reviews", async () => {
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
  expect(link.getAttribute("href")).toContain("session=review-1")
  expect(link.querySelector("svg.lucide-scan-search")).toBeTruthy()
  // The newest session is the review session, so the first row has no Task link.
  expect(await workOf(1)).toEqual([[], [["Review", "Open the review session of #1"]]])
  expect(await workOf(2)).toEqual([[], []])
  expect((await cellOf(2, "Ariadne work")).textContent).toBe("")
})

it("links the keeper session in the first row while Ariadne babysits", async () => {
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
  expect(link.getAttribute("href")).toContain("session=keeper-1")
  expect(link.querySelector("svg.lucide-baby")).toBeTruthy()
  expect(await workOf(42)).toEqual([[["Babysit", "Open the babysit session of #42"]], []])
})

it("links in the first row only the session of the task that opened the request", async () => {
  renderRows([
    { ...pull, number: 1, role: "author", origin_task_id: "task-1", session_id: "author-1" },
    // A review that stopped leaves its session the newest on the request.
    { ...pull, number: 2, session_id: "review-old" },
  ])
  const open = await screen.findByRole("link", { name: "Open the task session of #1" })
  expect(open.getAttribute("href")).toContain("session=author-1")
  expect(open.querySelector("svg.lucide-list-checks")).toBeTruthy()
  expect(await workOf(1)).toEqual([[["Task", "Open the task session of #1"]], []])
  expect(await workOf(2)).toEqual([[], []])
})

it("draws each session as a pill, apart from the colours of the values", async () => {
  renderRows([
    {
      ...pull,
      checks: "failure",
      role: "author",
      origin_task_id: "task-1",
      session_id: "author-1",
      review_asked: true,
      review_session_id: "review-1",
      babysit_asked: true,
      babysit_session_id: "keeper-1",
    },
  ])
  const row = (await cellOf(42, "CI")).closest("tr") as HTMLElement
  expect(await workOf(42)).toEqual([
    [
      ["Task", "Open the task session of #42"],
      ["Babysit", "Open the babysit session of #42"],
    ],
    [["Review", "Open the review session of #42"]],
  ])
  const links = [...row.querySelectorAll("[data-work]")]
  expect(links).toHaveLength(3)
  // `local` has no colour of its own, so its sessions are grey.
  await waitFor(() => {
    for (const link of links)
      expect([...link.classList]).toEqual(
        expect.arrayContaining(["rounded-full", "bg-host-grey-soft"]),
      )
  })
  for (const value of row.querySelectorAll("[role=group]"))
    expect([...value.classList]).not.toContain("bg-host-grey-soft")
})

it("opens the request's panel from a click on the space of a work cell, and its session from the link", async () => {
  const { location } = renderRows([
    { ...pull, number: 1, review_asked: true, review_session_id: "review-1" },
    { ...pull, number: 2 },
  ])
  // An empty cell, an empty row of it, and the space beside a link.
  fireEvent.click(await cellOf(2, "Ariadne work"))
  expect(location.url).toBe("/forge/pull-requests?pr=repo%3A2")
  fireEvent.click((await placesOf(1))[0] as HTMLElement)
  expect(location.url).toBe("/forge/pull-requests?pr=repo%3A1")
  fireEvent.click((await placesOf(2))[1] as HTMLElement)
  expect(location.url).toBe("/forge/pull-requests?pr=repo%3A2")
  fireEvent.click((await placesOf(1))[1] as HTMLElement)
  expect(location.url).toBe("/forge/pull-requests?pr=repo%3A1")
  fireEvent.click(screen.getByRole("link", { name: "Open the review session of #1" }))
  expect(location.url).toBe("/forge/pull-requests?session=review-1")
})

it("opens the request's panel from a click beside the Actions button, and only the menu from the button", async () => {
  const { location } = renderRows([pull])
  fireEvent.click(await screen.findByRole("button", { name: "Actions for #42 Fix widgets" }))
  expect(location.url).toBe("/forge/pull-requests")
  const row = screen.getByRole("row", { name: /^Open #42 / })
  fireEvent.click(row.querySelector("td:last-child") as Element)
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

it("opens a request's session panel from its row", async () => {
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
  const link = await screen.findByRole("link", { name: "Open the task session of #42" })
  // A request with no session yet has nothing to open.
  expect(screen.queryByRole("link", { name: "Open the task session of #7" })).toBeNull()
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

it("places the Pull requests filters in the header", () => {
  renderScreen(
    <TestPageHeader>
      <PullRequestsPage />
    </TestPageHeader>,
    { route: "/forge/pull-requests" },
  )

  const header = within(screen.getByRole("banner"))
  expect(header.getByRole("searchbox", { name: "Filter by text" })).toBeTruthy()
  expect(header.getByRole("combobox", { name: "Filter by repository" })).toBeTruthy()
  expect(header.getByRole("group", { name: "Whose requests" })).toBeTruthy()
  expect(header.getByLabelText("Loading refresh")).toBeTruthy()
})
