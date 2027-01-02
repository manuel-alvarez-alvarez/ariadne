// @vitest-environment jsdom

import { fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, expect, it, vi } from "vitest"
import { qk, rememberHosts } from "@/api"
import { HostPicker } from "@/components/host-picker"
import { forgeItemKey } from "@/features/forge/forge-hosts"
import { useSettingsStore } from "@/stores/settings"
import { factsOf } from "@/test/facts"
import { aForge, aModel, aRepository, aSession, aSessionPage } from "@/test/fixtures"
import { errorResponse, jsonResponse, renderScreen } from "@/test/harness"
import { headerMenuItem } from "@/test/header-menu"
import { BOX, forgetHosts, LOCAL, type SeenRequest, stubHosts } from "@/test/hosts"
import { pull } from "@/test/pull-request"
import { byContent } from "@/test/text-content"
import { PullRequestPanel } from "./pull-request-panel"
import { PullRequestsPage } from "./pull-requests-page"
import { useReviewTargets } from "./review-hosts"

const BOX_ORIGIN = "http://box.test:7676"

afterEach(() => {
  vi.restoreAllMocks()
  forgetHosts()
  useSettingsStore.setState({ hostFilter: "" })
})

/** The link of the "Kept by" fact, once the panel shows it. */
async function keeperLink() {
  await screen.findByText("the author of task")
  return within(factsOf().get("Kept by") as HTMLElement).getByRole("link")
}

it("links the task on the request host", async () => {
  rememberHosts([BOX])
  stubHosts({
    box: {
      "/v1/pull-requests/pull-42": { ...pull, origin_task_id: "task-42" },
      "/v1/repositories": [],
      "/v1/sessions": { sessions: [], next_cursor: null },
    },
  })
  renderScreen(<PullRequestPanel id="pull-42" onClose={() => {}} />, {
    route: "/forge/pull-requests?pr=pull-42&host=box",
  })
  const link = await keeperLink()
  expect(link.getAttribute("href")).toContain("host=box")
  expect(link.getAttribute("href")).toContain("task=task-42")
})

it("reads the selected session on the request host", async () => {
  rememberHosts([BOX])
  const seen = stubHosts({
    box: {
      "/v1/pull-requests/pull-42": pull,
      "/v1/sessions/session-42": () =>
        new Response(
          JSON.stringify({
            error: { code: "session_not_found", message: "Missing session" },
          }),
          { status: 404, headers: { "content-type": "application/json" } },
        ),
    },
  })
  renderScreen(<PullRequestPanel id="pull-42" onClose={() => {}} />, {
    route: "/forge/pull-requests?pr=pull-42&host=box&session=session-42",
  })
  await screen.findByText(/Could not load session/)
  expect(
    seen.some(
      (request) =>
        request.origin === "http://box.test:7676" &&
        request.url.pathname === "/v1/sessions/session-42",
    ),
  ).toBe(true)
})

it("shows one row for the same request on two hosts, with the session link of each", async () => {
  useSettingsStore.setState({ hostFilter: "" })
  const errors = vi.spyOn(console, "error")
  const repository = aRepository({ id: pull.repository_id, forge: aForge({ enabled: true }) })
  const kept = { ...pull, role: "author", origin_task_id: "task-1", session_id: "session-42" }
  const answers = {
    "/v1/repositories": [repository],
    "/v1/pull-requests": { pull_requests: [kept], next_cursor: null },
  }
  stubHosts({
    local: answers,
    box: {
      ...answers,
      "/v1/pull-requests": {
        pull_requests: [
          {
            ...kept,
            review_asked: true,
            review_session_id: "review-42",
            ariadne_review_result: "no_changes_required",
          },
        ],
        next_cursor: null,
      },
    },
  })
  renderScreen(
    <>
      <HostPicker />
      <PullRequestsPage />
    </>,
    { route: "/forge/pull-requests" },
  )
  const row = await screen.findByRole("row", { name: "Open #42 Fix widgets" })
  const box = await within(row).findByRole("link", { name: "Open the task session of #42 on box" })
  expect(box.getAttribute("href")).toContain("session=session-42")
  expect(box.getAttribute("href")).toContain("host=box")
  const review = within(row).getByRole("link", { name: "Open the review session of #42 on box" })
  // Each link stands in the place of its work.
  const place = (link: HTMLElement) => link.closest("[data-work-place]")
  expect(place(review)).not.toBe(place(box))
  const local = within(row).getByRole("link", { name: "Open the task session of #42 on local" })
  expect(local.getAttribute("href")).not.toContain("host=")
  expect(place(local)).toBe(place(box))
  expect(screen.getAllByRole("row", { name: "Open #42 Fix widgets" })).toHaveLength(1)
  expect(errors.mock.calls.flat().join(" ")).not.toMatch(/same key/)
  errors.mockRestore()
})

it("draws each work pill in the colour of the host of its session", async () => {
  const repository = aRepository({ id: pull.repository_id, forge: aForge({ enabled: true }) })
  const answers = (row: Partial<typeof pull>) => ({
    "/v1/repositories": [repository],
    "/v1/pull-requests": { pull_requests: [{ ...pull, ...row }], next_cursor: null },
  })
  stubHosts(
    {
      local: answers({ babysit_session_id: "babysit-42" }),
      box: answers({ review_session_id: "review-42" }),
    },
    [
      { ...LOCAL, color: "teal" },
      { ...BOX, color: "pink" },
    ],
  )
  renderScreen(
    <>
      <HostPicker />
      <PullRequestsPage />
    </>,
    { route: "/forge/pull-requests" },
  )
  const babysit = await screen.findByRole("link", {
    name: "Open the babysit session of #42 on local",
  })
  const review = await screen.findByRole("link", {
    name: "Open the review session of #42 on box",
  })
  await waitFor(() => {
    expect(babysit.classList).toContain("bg-host-teal-soft")
    expect(babysit.classList).toContain("text-host-teal-fg")
    expect(review.classList).toContain("bg-host-pink-soft")
    expect(review.classList).toContain("text-host-pink-fg")
  })
  // The icon takes the colour of the word: the plain host colour is under 3:1 on the pill.
  for (const [link, plain] of [
    [babysit, "text-host-teal"],
    [review, "text-host-pink"],
  ] as const) {
    const icon = link.querySelector('[data-slot="host-icon"]')
    expect(icon?.classList).toContain("text-current")
    expect(icon?.classList).not.toContain(plain)
  }
})

it("keeps the babysit before the review when the newest host only babysits", async () => {
  const repository = aRepository({ id: pull.repository_id, forge: aForge({ enabled: true }) })
  stubHosts({
    local: {
      "/v1/repositories": [repository],
      "/v1/pull-requests": {
        pull_requests: [{ ...pull, review_asked: true, review_session_id: "review-42" }],
        next_cursor: null,
      },
    },
    box: {
      "/v1/repositories": [repository],
      "/v1/pull-requests": {
        pull_requests: [
          {
            ...pull,
            updated_at: "2026-10-08T01:00:00Z",
            babysit_asked: true,
            babysit_session_id: "keeper-42",
          },
        ],
        next_cursor: null,
      },
    },
  })
  renderScreen(
    <>
      <HostPicker />
      <PullRequestsPage />
    </>,
    { route: "/forge/pull-requests" },
  )
  const row = await screen.findByRole("row", { name: "Open #42 Fix widgets" })
  await within(row).findByRole("link", { name: "Open the babysit session of #42 on box" })
  const work = within(row).getAllByRole("link", { name: /^Open the/ })
  expect(work.map((link) => link.getAttribute("aria-label"))).toEqual([
    "Open the babysit session of #42 on box",
    "Open the review session of #42 on local",
  ])
})

it("shows the panel host label when a named host is listed", async () => {
  rememberHosts([BOX])
  stubHosts({
    box: {
      "/v1/pull-requests/pull-42": pull,
      "/v1/repositories": [],
      "/v1/sessions": aSessionPage([]),
    },
  })
  renderScreen(<PullRequestPanel id="pull-42" onClose={() => {}} />, {
    route: "/forge/pull-requests?pr=pull-42&host=box",
  })
  expect(await screen.findByRole("img", { name: "box" })).toBeTruthy()
})

it("opens a session from the sessions tab on box", async () => {
  rememberHosts([BOX])
  const session = aSession({ id: "session-42", pull_request_id: "pull-42" })
  stubHosts({
    box: {
      "/v1/pull-requests/pull-42": pull,
      "/v1/repositories": [],
      "/v1/sessions": aSessionPage([session]),
      "/v1/sessions/session-42": session,
    },
  })
  const { location } = renderScreen(<PullRequestPanel id="pull-42" onClose={() => {}} />, {
    route: "/forge/pull-requests?pr=pull-42&host=box&tab=sessions",
  })
  fireEvent.click(await screen.findByRole("row", { name: /Open .* session/ }))
  expect(location.url).toContain("session=session-42")
  expect(location.url).toContain("host=box")
})

it.each([
  ["review", "Start an Ariadne review", "reviewer"],
  ["babysit", "Start Ariadne babysitting", "keeper"],
] as const)("opens the new %s console on box", async (action, title, seat) => {
  rememberHosts([BOX])
  const user = userEvent.setup({ delay: null })
  let started = false
  const session = aSession({ id: "session-new", seat, pull_request_id: "pull-42", task_id: null })
  const repository = aRepository({ id: pull.repository_id, forge: aForge({ enabled: true }) })
  const seen = stubHosts({
    local: {
      "/v1/repositories": [repository],
      "/v1/skills": [],
      // Local has the repository too, and does no work on the request.
      [`/v1/repositories/${pull.repository_id}/pull-requests/42`]: { ...pull, id: null },
    },
    box: {
      "/v1/pull-requests/pull-42": pull,
      "/v1/repositories": [repository],
      "/v1/models": [aModel({ id: "stub:review-model" })],
      "/v1/skills": [],
      "/v1/acp-agents": [],
      "/v1/sessions": () => jsonResponse(aSessionPage(started ? [session] : [])),
      "/v1/sessions/session-new": session,
      [`/v1/repositories/${pull.repository_id}/pull-requests/42/ariadne-${action}`]: (
        _url: URL,
        request: Request,
      ) => {
        if (request.method === "PUT") started = true
        return jsonResponse(pull)
      },
    },
  })
  const { location, queryClient } = renderScreen(
    <PullRequestPanel id="pull-42" onClose={() => {}} />,
    {
      route: "/forge/pull-requests?pr=pull-42&host=box",
    },
  )
  // The menu shows once every host that has the repository answered.
  fireEvent.click(await headerMenuItem("More pull request actions", `Start ${action}`))
  const dialog = await screen.findByRole("dialog", { name: title })
  fireEvent.click(within(dialog).getByRole("button", { name: "Model" }))
  fireEvent.click(await screen.findByText("stub:review-model"))
  await user.keyboard("{Escape}")
  fireEvent.click(within(dialog).getByRole("button", { name: `Start ${action}` }))
  await waitFor(() => expect(started).toBe(true))
  await queryClient.invalidateQueries()
  await screen.findByText("started")
  expect(screen.getByRole("tab", { name: "Console" }).getAttribute("aria-selected")).toBe("true")
  expect(location.url).toContain("session=session-new")
  expect(location.url).toContain("host=box")
  expect(
    seen.some(
      (request) =>
        request.origin === "http://box.test:7676" &&
        request.url.pathname === "/v1/sessions/session-new",
    ),
  ).toBe(true)
})

// One forge repository, registered on both hosts under ids of their own.
const forge = aForge({ enabled: true })
const LOCAL_REPO = aRepository({ id: "repo-local", forge })
const BOX_REPO = aRepository({ id: "repo-box", forge })
const localCopy = { ...pull, id: null, repository_id: "repo-local" }
const boxCopy = { ...pull, id: "pull-box", repository_id: "repo-box" }

/** `local` and `box` with the request, each answering it with `local` and `box`. */
function twoCopies(
  local: Partial<typeof pull>,
  box: Partial<typeof pull>,
  more: { local?: Record<string, unknown>; box?: Record<string, unknown> } = {},
) {
  rememberHosts([BOX])
  return stubHosts({
    local: {
      "/v1/repositories": [LOCAL_REPO],
      "/v1/repositories/repo-local/pull-requests/42": { ...localCopy, ...local },
      "/v1/sessions": aSessionPage([]),
      ...more.local,
    },
    box: {
      "/v1/repositories": [BOX_REPO],
      "/v1/repositories/repo-box/pull-requests/42": { ...boxCopy, ...box },
      "/v1/sessions": aSessionPage([]),
      ...more.box,
    },
  })
}

/**
 * The host label beside a piece of Ariadne's work in the panel, by desktop-app,
 * "Host in the heading of a panel".
 */
const hostOfWork = (text: string) =>
  screen
    .getByText(text)
    .closest('[data-slot="ariadne-work"]')
    ?.querySelector('[data-slot="host-icon"]')
    ?.getAttribute("aria-label")

const posted = (seen: SeenRequest[], origin: string, path: string, method: string) =>
  seen.some(
    (request) =>
      request.origin === origin && request.url.pathname === path && request.method === method,
  )

it("names the host that reviews and the task that keeps a request read on another host", async () => {
  twoCopies(
    { id: "pull-local", origin_task_id: "task-7" },
    {
      review_asked: true,
      operations: [{ operation: "review", task_id: "task-box" }],
    },
  )
  renderScreen(<PullRequestPanel id="repo-local:42" onClose={() => {}} />, {
    route: "/forge/pull-requests?pr=repo-local%3A42",
  })
  await screen.findByText("Ariadne reviewing")
  expect(hostOfWork("Ariadne reviewing")).toBe("box")
  expect(screen.queryByText("Ariadne")).toBeNull()
  const keptBy = factsOf().get("Kept by") as HTMLElement
  expect(within(keptBy).getByRole("img", { name: "local" })).toBeTruthy()
  const kept = within(keptBy).getByRole("link").getAttribute("href")
  expect(kept).toContain("task=task-7")
  expect(kept).not.toContain("host=")
  const review = screen.getByRole("link", { name: "Review task" }).getAttribute("href")
  expect(review).toContain("task=task-box")
  expect(review).toContain("host=box")
})

it("links the task that keeps the request on the host of the task", async () => {
  twoCopies({}, { origin_task_id: "task-9" })
  renderScreen(<PullRequestPanel id="repo-local:42" onClose={() => {}} />, {
    route: "/forge/pull-requests?pr=repo-local%3A42",
  })
  const link = await keeperLink()
  expect(link.getAttribute("href")).toContain("task=task-9")
  expect(link.getAttribute("href")).toContain("host=box")
  expect(await headerMenuItem("More pull request actions", "New babysit turn")).toBeTruthy()
  expect(screen.queryByRole("menuitem", { name: "Start babysit" })).toBeNull()
})

it("links the babysit task on the host that babysits", async () => {
  twoCopies(
    {},
    {
      babysit_asked: true,
      operations: [{ operation: "babysit", task_id: "task-sit" }],
    },
  )
  renderScreen(<PullRequestPanel id="repo-local:42" onClose={() => {}} />, {
    route: "/forge/pull-requests?pr=repo-local%3A42",
  })
  const link = await screen.findByRole("link", { name: "Babysit task" })
  expect(link.getAttribute("href")).toContain("task=task-sit")
  expect(link.getAttribute("href")).toContain("host=box")
})

it("sends New review turn and Stop review to the host that reviews, with its repository id", async () => {
  const seen = twoCopies(
    {},
    { review_asked: true },
    {
      box: {
        "/v1/repositories/repo-box/pull-requests/42/review-round": () => jsonResponse(boxCopy),
        "/v1/repositories/repo-box/pull-requests/42/ariadne-review": () =>
          jsonResponse({ ...boxCopy, review_asked: false }),
      },
    },
  )
  renderScreen(<PullRequestPanel id="repo-local:42" onClose={() => {}} />, {
    route: "/forge/pull-requests?pr=repo-local%3A42",
  })
  const turn = await headerMenuItem("More pull request actions", "New review turn")
  expect(screen.queryByRole("menuitem", { name: "Start review" })).toBeNull()
  fireEvent.click(turn)
  await waitFor(() =>
    expect(
      posted(seen, BOX_ORIGIN, "/v1/repositories/repo-box/pull-requests/42/review-round", "POST"),
    ).toBe(true),
  )
  fireEvent.click(await headerMenuItem("More pull request actions", "Stop review"))
  await waitFor(() =>
    expect(
      posted(seen, BOX_ORIGIN, "/v1/repositories/repo-box/pull-requests/42/ariadne-review", "PUT"),
    ).toBe(true),
  )
  expect(seen.some((request) => request.method !== "GET" && request.origin !== BOX_ORIGIN)).toBe(
    false,
  )
})

it("sends New babysit turn and Stop babysit to the host that keeps, with its repository id", async () => {
  const seen = twoCopies(
    {},
    { babysit_asked: true },
    {
      box: {
        "/v1/repositories/repo-box/pull-requests/42/keeper-turn": () => jsonResponse(boxCopy),
        "/v1/repositories/repo-box/pull-requests/42/ariadne-babysit": () =>
          jsonResponse({ ...boxCopy, babysit_asked: false }),
      },
    },
  )
  renderScreen(<PullRequestPanel id="repo-local:42" onClose={() => {}} />, {
    route: "/forge/pull-requests?pr=repo-local%3A42",
  })
  const turn = await headerMenuItem("More pull request actions", "New babysit turn")
  expect(screen.queryByRole("menuitem", { name: "Start babysit" })).toBeNull()
  fireEvent.click(turn)
  await waitFor(() =>
    expect(
      posted(seen, BOX_ORIGIN, "/v1/repositories/repo-box/pull-requests/42/keeper-turn", "POST"),
    ).toBe(true),
  )
  fireEvent.click(await headerMenuItem("More pull request actions", "Stop babysit"))
  await waitFor(() =>
    expect(
      posted(seen, BOX_ORIGIN, "/v1/repositories/repo-box/pull-requests/42/ariadne-babysit", "PUT"),
    ).toBe(true),
  )
  expect(seen.some((request) => request.method !== "GET" && request.origin !== BOX_ORIGIN)).toBe(
    false,
  )
})

it("lists the sessions of every host, each row named by its host, and opens one on its host", async () => {
  const localReview = aSession({ id: "session-local", seat: "reviewer", task_id: null })
  const boxKeeper = aSession({
    id: "session-box",
    seat: "keeper",
    task_id: null,
    pull_request_id: "pull-box",
  })
  const byRequest = (id: string, session: ReturnType<typeof aSession>) => (url: URL) =>
    jsonResponse(aSessionPage(url.searchParams.get("pull_request") === id ? [session] : []))
  const seen = twoCopies(
    { id: "pull-local" },
    {},
    {
      local: { "/v1/sessions": byRequest("pull-local", localReview) },
      box: {
        "/v1/sessions": byRequest("pull-box", boxKeeper),
        "/v1/sessions/session-box": boxKeeper,
      },
    },
  )
  const { location } = renderScreen(<PullRequestPanel id="repo-local:42" onClose={() => {}} />, {
    route: "/forge/pull-requests?pr=repo-local%3A42&tab=sessions",
  })
  const reviewer = await screen.findByRole("row", { name: /^Open Reviewer session/ })
  const keeper = await screen.findByRole("row", { name: /^Open Keeper session/ })
  expect(within(reviewer).getByRole("img", { name: "local" })).toBeTruthy()
  expect(within(keeper).getByRole("img", { name: "box" })).toBeTruthy()
  fireEvent.click(keeper)
  expect(location.url).toContain("session=session-box")
  expect(location.url).toContain("host=box")
  expect(location.url).toContain("pr=repo-box%3A42")
  await waitFor(() =>
    expect(posted(seen, BOX_ORIGIN, "/v1/sessions/session-box", "GET")).toBe(true),
  )
})

it("warns of a host it cannot read, by name and reason, and keeps the other hosts' work", async () => {
  twoCopies(
    { review_asked: true },
    {},
    {
      box: {
        "/v1/repositories/repo-box/pull-requests/42": () =>
          errorResponse(502, "forge_unavailable", "The forge did not answer"),
      },
    },
  )
  renderScreen(<PullRequestPanel id="repo-local:42" onClose={() => {}} />, {
    route: "/forge/pull-requests?pr=repo-local%3A42",
  })
  expect(await screen.findByText(byContent("Could not load the pull request on box"))).toBeTruthy()
  expect(screen.getByText(/The forge did not answer/)).toBeTruthy()
  expect(hostOfWork("Ariadne reviewing")).toBe("local")
  expect(await headerMenuItem("More pull request actions", "Stop review")).toBeTruthy()
})

it.each([
  ["review", { review_asked: true }, ["Stop review", "New review turn", "Start babysit"]],
  ["babysit", { babysit_asked: true }, ["Start review", "Stop babysit", "New babysit turn"]],
  ["babysit by a task", { origin_task_id: "task-9" }, ["Start review", "New babysit turn"]],
])(
  "starts no %s while box has not answered, and none once box holds the work",
  async (_work, work, items) => {
    let answered = false
    const seen = twoCopies(
      {},
      {},
      {
        box: {
          // Box answers only once the test lets it, with the work it holds.
          "/v1/repositories/repo-box/pull-requests/42": () =>
            answered ? jsonResponse({ ...boxCopy, ...work }) : undefined,
        },
      },
    )
    const { queryClient } = renderScreen(
      <PullRequestPanel id="repo-local:42" onClose={() => {}} />,
      {
        route: "/forge/pull-requests?pr=repo-local%3A42",
      },
    )
    expect(await screen.findByLabelText("Loading pull request actions")).toBeTruthy()
    expect(screen.queryByRole("button", { name: "More pull request actions" })).toBeNull()
    expect(screen.queryByRole("dialog")).toBeNull()
    answered = true
    await queryClient.invalidateQueries({ queryKey: qk.pullRequests.detail("box", "repo-box:42") })
    fireEvent.click(await screen.findByRole("button", { name: "More pull request actions" }))
    expect(
      (await screen.findAllByRole("menuitem")).map((item) => item.getAttribute("aria-label")),
    ).toEqual(items)
    expect(seen.some((request) => request.method === "PUT")).toBe(false)
  },
)

it.each([
  ["review", "Start review", "Start an Ariadne review", { review_asked: true }],
  ["babysit", "Start babysit", "Start Ariadne babysitting", { babysit_asked: true }],
  ["babysit by a task", "Start babysit", "Start Ariadne babysitting", { origin_task_id: "task-9" }],
] as const)(
  "closes an open %s dialog once box reports the work",
  async (_work, start, title, work) => {
    let holds = false
    const seen = twoCopies(
      {},
      {},
      {
        local: { "/v1/models": [aModel({ id: "stub:review-model" })], "/v1/skills": [] },
        box: {
          "/v1/repositories/repo-box/pull-requests/42": () =>
            jsonResponse(holds ? { ...boxCopy, ...work } : boxCopy),
        },
      },
    )
    const { queryClient } = renderScreen(
      <PullRequestPanel id="repo-local:42" onClose={() => {}} />,
      {
        route: "/forge/pull-requests?pr=repo-local%3A42",
      },
    )
    fireEvent.click(await headerMenuItem("More pull request actions", start))
    await screen.findByRole("dialog", { name: title })
    holds = true
    await queryClient.invalidateQueries({ queryKey: qk.pullRequests.detail("box", "repo-box:42") })
    await waitFor(() => expect(screen.queryByRole("dialog", { name: title })).toBeNull())
    fireEvent.click(await screen.findByRole("button", { name: "More pull request actions" }))
    await screen.findAllByRole("menuitem")
    expect(screen.queryByRole("menuitem", { name: start })).toBeNull()
    expect(seen.some((request) => request.method === "PUT")).toBe(false)
  },
)

it.each([
  ["review", "Start review", "Start an Ariadne review"],
  ["babysit", "Start babysit", "Start Ariadne babysitting"],
] as const)(
  "keeps an open %s dialog while a failing box is read again",
  async (_work, start, title) => {
    let hold = false
    twoCopies(
      {},
      {},
      {
        local: { "/v1/models": [aModel({ id: "stub:review-model" })], "/v1/skills": [] },
        box: {
          // Box fails, then holds its next read unanswered once the test says so.
          "/v1/repositories/repo-box/pull-requests/42": () =>
            hold ? undefined : errorResponse(502, "forge_unavailable", "The forge did not answer"),
        },
      },
    )
    const { queryClient } = renderScreen(
      <PullRequestPanel id="repo-local:42" onClose={() => {}} />,
      { route: "/forge/pull-requests?pr=repo-local%3A42" },
    )
    fireEvent.click(await headerMenuItem("More pull request actions", start))
    const dialog = await screen.findByRole("dialog", { name: title })
    hold = true
    void queryClient.invalidateQueries({ queryKey: qk.pullRequests.detail("box", "repo-box:42") })
    await waitFor(() =>
      expect(within(dialog).getByRole("button", { name: start }).hasAttribute("disabled")).toBe(
        true,
      ),
    )
    expect(screen.getByRole("dialog", { name: title })).toBe(dialog)
  },
)

function Targets() {
  const targets = useReviewTargets(pull, "local")
  return <output aria-label="Review targets">{targets.length}</output>
}
it("offers no review targets until the other hosts answer", async () => {
  stubHosts({ local: { "/v1/repositories": [] }, box: { "/v1/repositories": () => undefined } })
  renderScreen(<Targets />)
  await waitFor(() => expect(screen.getByLabelText("Review targets").textContent).toBe("0"))
})

it("keeps forge hostnames distinct while joining copies on Ariadne hosts", () => {
  const rows = [
    { ...aRepository({ id: "one", forge: aForge({ host: "github.com" }) }), host: "local" },
    { ...aRepository({ id: "two", forge: aForge({ host: "github.com" }) }), host: "box" },
    { ...aRepository({ id: "three", forge: aForge({ host: "forge.example" }) }), host: "box" },
  ]
  expect(forgeItemKey(rows, "local", "one", 42)).toBe(forgeItemKey(rows, "box", "two", 42))
  expect(forgeItemKey(rows, "local", "one", 42)).not.toBe(forgeItemKey(rows, "box", "three", 42))
})
