// @vitest-environment jsdom

/**
 * The panel over one pull request: its facts read as a person reads them,
 * its description rendered, its sessions, and what can be done to it — an
 * Ariadne review or babysit on any open request, on the model and skills
 * the user picks, and the removal of one added by hand.
 */

import { fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { expect, it } from "vitest"

import type { AttentionItemDto, PullRequestDto, RepositoryDto } from "@/api"
import { dispatchDomainEvent } from "@/events/dispatch"
import { type AttentionItem, attentionTarget } from "@/features/goals/attention"
import { factLabels, factsOf, isWide } from "@/test/facts"
import { aGoal, aModel, aSession, aSessionPage, aStep, aTask } from "@/test/fixtures"
import { daemonFetch, jsonResponse, renderScreen } from "@/test/harness"
import { headerMenuItem } from "@/test/header-menu"
import { pull } from "@/test/pull-request"
import { asked, aWorktree, stubWorktree } from "@/test/worktree"
import { PullRequestPanel } from "./pull-request-panel"

const SKILLS = ["code-review", "research", "pr-reviewer", "pr-babysit", "orchestration"].map(
  (name) => ({
    name,
    seat:
      name === "orchestration" ? "orchestrator" : name === "pr-reviewer" ? "pull_request" : "task",
    summary: `${name} summary`,
    builtin: true,
    document: "",
    document_is_default: true,
    created_at: "2026-10-01T00:00:00Z",
    updated_at: "2026-10-01T00:00:00Z",
  }),
)

/** A daemon answering the request as `row`, and recording every write. */
function daemon(
  row: () => PullRequestDto,
  writes: Request[] = [],
  repositories: RepositoryDto[] = [],
) {
  daemonFetch.mockImplementation(async (input) => {
    const request = input as Request
    const path = new URL(request.url).pathname
    if (request.method !== "GET") writes.push(request.clone())
    if (request.method === "DELETE") return new Response(null, { status: 204 })
    if (path === "/v1/models") return jsonResponse([aModel({ id: "stub:review-model" })])
    if (path === "/v1/skills") return jsonResponse(SKILLS)
    if (path === "/v1/sessions") return jsonResponse({ sessions: [], next_cursor: null })
    if (path === "/v1/repositories") return jsonResponse(repositories)
    if (path === "/v1/acp-agents") return jsonResponse([])
    return jsonResponse(row())
  })
}

it("opens the request named by an attention link", async () => {
  const asked: string[] = []
  daemon(() => pull)
  const answer = daemonFetch.getMockImplementation()
  daemonFetch.mockImplementation(async (input) => {
    asked.push(new URL((input as Request).url).pathname)
    return answer?.(input)
  })
  const recovery: AttentionItemDto = {
    id: "ready",
    occurrence: "",
    producer: "pull_request",
    reason: "unknown",
    summary: "Ready to merge",
    required_action: "Merge",
    since: "2026-01-01T00:00:00Z",
    affected: [],
    target: { kind: "pull_request", pull_request_id: "pull-42" },
  }
  const item: AttentionItem = {
    host: "local",
    id: "ready",
    goalId: "",
    goal: undefined,
    at: "2026-01-01T00:00:00Z",
    taskId: null,
    task: undefined,
    taskReason: null,
    session: undefined,
    sessionReason: null,
    recovery,
  }
  const target = attentionTarget(item, new URLSearchParams(), "/goals")
  const id = new URLSearchParams(target.search).get("pr") ?? ""
  renderScreen(<PullRequestPanel id={id} onClose={() => {}} />)
  expect(await screen.findByText("#42 Fix widgets")).toBeTruthy()
  expect(asked).toContain("/v1/pull-requests/pull-42")
  expect(asked.some((path) => path.includes("NaN"))).toBe(false)
})

it("reads its facts by name, renders its description, links the forge, and removes nothing", async () => {
  const asked: string[] = []
  daemon(() => ({ ...pull, body: "## Summary\n\n- Fixes **widgets** on an empty list." }))
  const answer = daemonFetch.getMockImplementation()
  daemonFetch.mockImplementation(async (input) => {
    asked.push(new URL((input as Request).url).pathname)
    return answer?.(input)
  })
  renderScreen(<PullRequestPanel id="repo:42" onClose={() => {}} />)

  await screen.findByText("#42 Fix widgets")
  // Read off the forge by its repository and number.
  expect(asked).toContain("/v1/repositories/repo/pull-requests/42")
  expect(factLabels()).toEqual([
    "Request",
    "Repository",
    "Author",
    "Branches",
    "Head",
    "Unanswered comments",
    "Base",
  ])
  expect(screen.queryByText("head_sha")).toBeNull()
  expect(screen.getByRole("heading", { name: "Summary" })).toBeTruthy()
  expect(screen.getByText("widgets").tagName).toBe("STRONG")
  const forge = screen.getByRole("link", { name: /^Pull request #42\b/ })
  expect(forge.getAttribute("href")).toBe(pull.url)
  // Ariadne lets go of a request on its own: nothing removes one by hand.
  expect(screen.queryByRole("button", { name: "Remove" })).toBeNull()
})

it("shows each branch and the head commit with its icon, in mono text with a copy button", async () => {
  daemon(() => ({
    ...pull,
    head_sha: "0123456789abcdef0123456789abcdef01234567",
    unanswered_comments: 0,
    origin_task_id: "task-7",
    failed_checks: [{ name: "lint", url: "https://ci.example/lint", conclusion: "failure" }],
  }))
  renderScreen(<PullRequestPanel id="repo:42" onClose={() => {}} />)
  await screen.findByText("Kept by")

  expect(factLabels().slice(-4)).toEqual([
    "Unanswered comments",
    "Base",
    "Kept by",
    "Failed checks",
  ])
  const facts = factsOf()
  const branches = facts.get("Branches") as HTMLElement
  expect(branches.textContent).toBe("fix→main")
  expect(branches.querySelectorAll(".lucide-git-branch")).toHaveLength(2)
  expect(branches.querySelectorAll(".font-mono").length).toBeGreaterThanOrEqual(2)
  expect(
    within(branches)
      .getAllByRole("button")
      .map((one) => one.ariaLabel),
  ).toEqual(["Copy head branch", "Copy base branch"])
  const head = facts.get("Head") as HTMLElement
  expect(head.querySelector(".font-mono")?.textContent).toBe("0123456789")
  expect(head.querySelector(".lucide-git-commit-horizontal")).toBeTruthy()
  expect(within(head).getByRole("button", { name: "Copy head commit" })).toBeTruthy()
  expect(facts.get("Request")?.querySelector(".lucide-git-pull-request")).toBeTruthy()
  // A count of zero is a value.
  expect(facts.get("Unanswered comments")?.textContent).toBe("0")
  expect(isWide(branches)).toBe(true)
  expect(isWide(facts.get("Failed checks"))).toBe(true)
  for (const label of ["Request", "Kept by", "Failed checks"])
    expect(within(facts.get(label) as HTMLElement).getByRole("link").className).toContain(
      "hover:underline",
    )
  expect(
    within(facts.get("Kept by") as HTMLElement).getByRole("button", { name: "Copy task id" }),
  ).toBeTruthy()
})

it("links each failed check to its run, and lists the request's review sessions", async () => {
  const asked: string[] = []
  daemon(() => ({
    ...pull,
    behind_base: true,
    failed_checks: [
      { name: "lint", url: "https://ci.example/lint", conclusion: "failure" },
      { name: "deploy", url: "", conclusion: "cancelled" },
    ],
  }))
  const fetch = daemonFetch.getMockImplementation()
  daemonFetch.mockImplementation(async (input) => {
    asked.push((input as Request).url)
    return fetch?.(input)
  })
  renderScreen(<PullRequestPanel id="repo:42" onClose={() => {}} />, {
    route: "/forge/pull-requests?pr=repo%3A42",
  })
  const lint = await screen.findByRole("link", { name: "lint" })
  expect(lint.getAttribute("href")).toBe("https://ci.example/lint")
  expect(screen.getByText("deploy")).toBeTruthy()
  expect(screen.queryByRole("link", { name: "deploy" })).toBeNull()
  expect(screen.getByText("Ahead of the head")).toBeTruthy()

  await userEvent.setup({ delay: null }).click(screen.getByRole("tab", { name: "Sessions" }))
  expect(await screen.findByText("No Ariadne session on this request yet")).toBeTruthy()
  expect(asked.some((url) => new URL(url).searchParams.get("pull_request") === "pull-42")).toBe(
    true,
  )
})

it("starts and stops a review of a Dependabot request without a review assignment", async () => {
  const user = userEvent.setup({ delay: null })
  let row: PullRequestDto = { ...pull, author_login: "dependabot[bot]", review_requested: false }
  const review = aSession({
    id: "01JSESS0000000000000REVIEW",
    seat: "reviewer",
    goal_id: null,
    task_id: null,
    pull_request_id: "pull-42",
  })
  const writes: Request[] = []
  daemon(() => row, writes)
  const update = daemonFetch.getMockImplementation()
  daemonFetch.mockImplementation(async (input) => {
    const request = input as Request
    const path = new URL(request.url).pathname
    if (request.method === "PUT") {
      const body = (await request.clone().json()) as { asked: boolean; skills?: string[] }
      row = { ...row, review_asked: body.asked, review_skills: body.skills ?? [] }
    }
    // The daemon starts the review session a moment after the ask.
    if (path === "/v1/sessions" && row.review_asked) return jsonResponse(aSessionPage([review]))
    if (path === `/v1/sessions/${review.id}`) return jsonResponse(review)
    return update?.(input)
  })
  const { location } = renderScreen(<PullRequestPanel id="repo:42" onClose={() => {}} />, {
    route: "/forge/pull-requests?pr=repo%3A42",
  })

  await user.click(await headerMenuItem("More pull request actions", "Start review"))
  const dialog = await screen.findByRole("dialog", { name: "Start an Ariadne review" })
  const start = within(dialog).getByRole("button", { name: "Start review" })
  expect(start.hasAttribute("disabled")).toBe(true)

  await user.click(within(dialog).getByRole("button", { name: "Model" }))
  const models = await screen.findByRole("listbox", { name: "Models" })
  // One host has the repository: the picker has no host column.
  expect(screen.queryByRole("listbox", { name: "Hosts" })).toBeNull()
  await user.click(within(models).getByText("stub:review-model"))
  await user.keyboard("{Escape}")
  const skills = within(dialog).getByRole("group", { name: "Skills" })
  const playbook = within(skills).getByRole("button", { name: "pr-reviewer" })
  expect(playbook.getAttribute("aria-pressed")).toBe("true")
  expect(playbook.hasAttribute("disabled")).toBe(true)
  // Nothing beside the playbook is picked to start with.
  expect(
    within(skills).getByRole("button", { name: "code-review" }).getAttribute("aria-pressed"),
  ).toBe("false")
  expect(within(skills).queryByRole("button", { name: "orchestration" })).toBeNull()
  expect(within(skills).queryByRole("button", { name: "pr-babysit" })).toBeNull()
  await user.click(within(skills).getByRole("button", { name: "code-review" }))
  await user.click(within(skills).getByRole("button", { name: "research" }))
  await user.click(within(dialog).getByRole("button", { name: "Start review" }))

  await waitFor(() => expect(writes).toHaveLength(1))
  expect(await writes[0]?.json()).toEqual({
    asked: true,
    model: "stub:review-model",
    skills: ["code-review", "research"],
  })
  // The dialog closes, and the panel opens the review's session once it is up.
  await waitFor(() =>
    expect(screen.queryByRole("dialog", { name: "Start an Ariadne review" })).toBeNull(),
  )
  await waitFor(() => expect(location.url).toContain(`session=${review.id}`), { timeout: 4000 })
  expect(location.url).toContain("tab=sessions")

  // Back on the request, the review can be stopped. The panel shows a
  // loading placeholder header until the session's own query resolves
  // (`session.data && ours`, `PullRequestSessionView`), then swaps in
  // `SessionPanelHeader` — a different branch of the same ternary, so
  // React mounts it whole rather than patching the placeholder's own
  // breadcrumb button in place. A click on a button `findByRole` resolved
  // just before that swap lands on the node the swap is about to tear
  // down, so wait for the swapped-in header's own content first — the
  // "started" stamp only it renders — before querying the breadcrumb at
  // all, since by then the swap that would strand a click has already
  // happened.
  await screen.findByText("started")
  await user.click(screen.getByRole("button", { name: /#42 Fix widgets/ }))
  await waitFor(() => expect(location.url).not.toContain("session="))
  await user.click(await headerMenuItem("More pull request actions", "Stop review"))
  await waitFor(() => expect(writes).toHaveLength(2))
  expect(await writes[1]?.json()).toEqual({ asked: false })
})

it("offers a manual Start review on every request that asks for my review", async () => {
  daemon(() => pull)
  renderScreen(<PullRequestPanel id="repo:42" onClose={() => {}} />)
  await screen.findByText("#42 Fix widgets")
  expect(await headerMenuItem("More pull request actions", "Start review")).toBeTruthy()
})

it("links the task of a review", async () => {
  daemon(() => ({
    ...pull,
    review_asked: true,
    operations: [{ operation: "review", task_id: "01TASK" }],
  }))
  renderScreen(<PullRequestPanel id="repo:42" onClose={() => {}} />)
  const link = await screen.findByRole("link", { name: "Review task" })
  expect(link.getAttribute("href")).toContain("task=01TASK")
})

it("links the task of a babysit", async () => {
  daemon(() => ({
    ...pull,
    babysit_asked: true,
    operations: [{ operation: "babysit", task_id: "01TASK" }],
  }))
  renderScreen(<PullRequestPanel id="repo:42" onClose={() => {}} />)
  const link = await screen.findByRole("link", { name: "Babysit task" })
  expect(link.getAttribute("href")).toContain("task=01TASK")
})

it("opens the console of a review resumed on the same session", async () => {
  const user = userEvent.setup({ delay: null })
  let row: PullRequestDto = {
    ...pull,
    role: "author",
    author_login: "me",
    review_model: "stub:review-model",
  }
  const ended = aSession({
    id: "01JSESS000000000000ENDED1",
    seat: "reviewer",
    status: "exited",
    goal_id: null,
    task_id: null,
    pull_request_id: "pull-42",
  })
  daemon(() => row)
  const answer = daemonFetch.getMockImplementation()
  daemonFetch.mockImplementation(async (input) => {
    const request = input as Request
    const path = new URL(request.url).pathname
    if (request.method === "PUT") row = { ...row, review_asked: true }
    // The daemon resumes the last review on its own row once asked.
    const review = row.review_asked ? { ...ended, status: "idle" as const } : ended
    if (path === "/v1/sessions") return jsonResponse(aSessionPage([review]))
    if (path === `/v1/sessions/${ended.id}`) return jsonResponse(review)
    return answer?.(input)
  })
  const { location } = renderScreen(<PullRequestPanel id="repo:42" onClose={() => {}} />, {
    route: "/forge/pull-requests?pr=repo%3A42",
  })

  await user.click(await headerMenuItem("More pull request actions", "Start review"))
  const dialog = await screen.findByRole("dialog", { name: "Start an Ariadne review" })
  await user.click(within(dialog).getByRole("button", { name: "Start review" }))
  await waitFor(() => expect(location.url).toContain(`session=${ended.id}`), { timeout: 4000 })
})

it("starts and stops babysitting a Dependabot request without a review assignment", async () => {
  const user = userEvent.setup({ delay: null })
  let row: PullRequestDto = { ...pull, author_login: "dependabot[bot]", review_requested: false }
  const keeper = aSession({
    id: "01JSESS0000000000000KEEPER",
    seat: "keeper",
    goal_id: null,
    task_id: null,
    pull_request_id: "pull-42",
  })
  const writes: Request[] = []
  daemon(() => row, writes)
  const update = daemonFetch.getMockImplementation()
  daemonFetch.mockImplementation(async (input) => {
    const request = input as Request
    const path = new URL(request.url).pathname
    if (request.method === "PUT") {
      const body = (await request.clone().json()) as { asked: boolean; skills?: string[] }
      row = { ...row, babysit_asked: body.asked, babysit_skills: body.skills ?? [] }
    }
    // The daemon starts the keeper session a moment after the ask.
    if (path === "/v1/sessions" && row.babysit_asked) return jsonResponse(aSessionPage([keeper]))
    if (path === `/v1/sessions/${keeper.id}`) return jsonResponse(keeper)
    return update?.(input)
  })
  const { location } = renderScreen(<PullRequestPanel id="repo:42" onClose={() => {}} />, {
    route: "/forge/pull-requests?pr=repo%3A42",
  })

  await user.click(await headerMenuItem("More pull request actions", "Start babysit"))
  const dialog = await screen.findByRole("dialog", { name: "Start Ariadne babysitting" })
  const start = within(dialog).getByRole("button", { name: "Start babysit" })
  expect(start.hasAttribute("disabled")).toBe(true)

  await user.click(within(dialog).getByRole("button", { name: "Model" }))
  const models = await screen.findByRole("listbox", { name: "Models" })
  await user.click(within(models).getByText("stub:review-model"))
  await user.keyboard("{Escape}")
  const skills = within(dialog).getByRole("group", { name: "Skills" })
  const playbook = within(skills).getByRole("button", { name: "pr-babysit" })
  expect(playbook.getAttribute("aria-pressed")).toBe("true")
  expect(playbook.hasAttribute("disabled")).toBe(true)
  // Nothing beside the playbook is picked to start with.
  expect(
    within(skills).getByRole("button", { name: "code-review" }).getAttribute("aria-pressed"),
  ).toBe("false")
  expect(within(skills).queryByRole("button", { name: "orchestration" })).toBeNull()
  await user.click(within(skills).getByRole("button", { name: "code-review" }))
  await user.click(within(dialog).getByRole("button", { name: "Start babysit" }))

  await waitFor(() => expect(writes).toHaveLength(1))
  expect(await writes[0]?.json()).toEqual({
    asked: true,
    model: "stub:review-model",
    skills: ["code-review"],
  })
  // The dialog closes, and the panel opens the keeper session once it is up.
  await waitFor(() =>
    expect(screen.queryByRole("dialog", { name: "Start Ariadne babysitting" })).toBeNull(),
  )
  await waitFor(() => expect(location.url).toContain(`session=${keeper.id}`), { timeout: 4000 })
  expect(location.url).toContain("tab=sessions")

  // Back on the request, babysitting can be stopped (see the comment on the
  // review test above for why the "started" stamp is waited on first).
  await screen.findByText("started")
  await user.click(screen.getByRole("button", { name: /#42 Fix widgets/ }))
  await waitFor(() => expect(location.url).not.toContain("session="))
  await user.click(await headerMenuItem("More pull request actions", "Stop babysit"))
  await waitFor(() => expect(writes).toHaveLength(2))
  expect(await writes[1]?.json()).toEqual({ asked: false })
})

it("offers Start babysit on a request of mine that no task keeps", async () => {
  daemon(() => ({ ...pull, role: "author", author_login: "me" }))
  renderScreen(<PullRequestPanel id="repo:42" onClose={() => {}} />)
  await screen.findByText("#42 Fix widgets")
  expect(await headerMenuItem("More pull request actions", "Start babysit")).toBeTruthy()
})

it("offers Start babysit on a request that asks for my review", async () => {
  daemon(() => pull)
  renderScreen(<PullRequestPanel id="repo:42" onClose={() => {}} />)
  await screen.findByText("#42 Fix widgets")
  expect(await headerMenuItem("More pull request actions", "Start babysit")).toBeTruthy()
})

it("offers no Start babysit on a request of mine a task already keeps", async () => {
  daemon(() => ({ ...pull, role: "author", author_login: "me", origin_task_id: "task-1" }))
  renderScreen(<PullRequestPanel id="repo:42" onClose={() => {}} />)
  expect(await headerMenuItem("More pull request actions", "New babysit turn")).toBeTruthy()
  expect(screen.queryByRole("menuitem", { name: "Start babysit" })).toBeNull()
})

it.each(["alice", "dependabot[bot]"])(
  "offers both actions on an unassigned PR by %s",
  async (author) => {
    daemon(() => ({ ...pull, author_login: author, review_requested: false }))
    renderScreen(<PullRequestPanel id="repo:42" onClose={() => {}} />)
    await screen.findByText("#42 Fix widgets")
    expect(await headerMenuItem("More pull request actions", "Start review")).toBeTruthy()
    expect(screen.getByRole("menuitem", { name: "Start babysit" })).toBeTruthy()
  },
)

it.each(["closed", "merged"] as const)("offers neither start action on a %s PR", async (state) => {
  daemon(() => ({ ...pull, state }))
  renderScreen(<PullRequestPanel id="repo:42" onClose={() => {}} />)
  await screen.findByText("#42 Fix widgets")
  expect(screen.queryByRole("button", { name: "More pull request actions" })).toBeNull()
})

it("asks for another review round and shows the daemon refusal", async () => {
  const writes: Request[] = []
  daemon(() => ({ ...pull, review_asked: true }), writes)
  const answer = daemonFetch.getMockImplementation()
  daemonFetch.mockImplementation(async (input) => {
    const request = input as Request
    if (new URL(request.url).pathname.endsWith("/review-round")) {
      writes.push(request.clone())
      return jsonResponse({ error: { code: "conflict", message: "No review is asked" } }, 409)
    }
    return answer?.(input) ?? jsonResponse(pull)
  })
  renderScreen(<PullRequestPanel id="repo:42" onClose={() => {}} />)
  await userEvent
    .setup({ delay: null })
    .click(await headerMenuItem("More pull request actions", "New review turn"))
  expect(writes.at(0)?.method).toBe("POST")
  expect(new URL(writes.at(0)?.url ?? "").pathname).toBe(
    `/v1/repositories/${pull.repository_id}/pull-requests/${pull.number}/review-round`,
  )
  expect(await screen.findByText(/No review is asked/)).toBeTruthy()
})

it("asks for a keeper turn on a task kept request and shows the daemon refusal", async () => {
  const writes: Request[] = []
  daemon(() => ({ ...pull, origin_task_id: "task-1" }), writes)
  const answer = daemonFetch.getMockImplementation()
  daemonFetch.mockImplementation(async (input) => {
    const request = input as Request
    if (new URL(request.url).pathname.endsWith("/keeper-turn")) {
      writes.push(request.clone())
      return jsonResponse(
        { error: { code: "conflict", message: "Nobody keeps this request" } },
        409,
      )
    }
    return answer?.(input) ?? jsonResponse(pull)
  })
  renderScreen(<PullRequestPanel id="repo:42" onClose={() => {}} />)
  await userEvent
    .setup({ delay: null })
    .click(await headerMenuItem("More pull request actions", "New babysit turn"))
  expect(writes.at(0)?.method).toBe("POST")
  expect(new URL(writes.at(0)?.url ?? "").pathname).toBe(
    `/v1/repositories/${pull.repository_id}/pull-requests/${pull.number}/keeper-turn`,
  )
  expect(await screen.findByText(/Nobody keeps this request/)).toBeTruthy()
})

it.each([
  ["nothing runs", {}, ["Start review", "Start babysit"]],
  [
    "a review and a babysit run",
    { review_asked: true, babysit_asked: true },
    ["Stop review", "New review turn", "Stop babysit", "New babysit turn"],
  ],
  ["a task keeps it", { origin_task_id: "task-1" }, ["Start review", "New babysit turn"]],
])("puts each action in the menu, and none as an icon, when %s", async (_case, row, items) => {
  daemon(() => ({ ...pull, ...row }))
  renderScreen(<PullRequestPanel id="repo:42" onClose={() => {}} />)
  await headerMenuItem("More pull request actions", items[0] as string)
  expect(screen.getAllByRole("menuitem").map((item) => item.getAttribute("aria-label"))).toEqual(
    items,
  )
  for (const name of items) expect(screen.queryByRole("button", { name, hidden: true })).toBeNull()
})

const CHANGE = `diff --git a/src/a.ts b/src/a.ts
--- a/src/a.ts
+++ b/src/a.ts
@@ -1 +1 @@
-before
+after the review began
`

/** The daemon answering the request as `row`, and its browse routes from `stub`. */
function daemonBrowsing(row: PullRequestDto, stub: ReturnType<typeof aWorktree>) {
  daemon(() => row)
  const answer = daemonFetch.getMockImplementation()
  stubWorktree(`/v1/pull-requests/${row.id}`, stub, async (request) => answer?.(request))
}

it("browses the change of a request a session works on, one file at a time", async () => {
  const stub = aWorktree({
    entries: [
      { path: "src/a.ts", kind: "file", change: "modified" },
      { path: "src/b.ts", kind: "file" },
    ],
    diffs: { "src/a.ts": CHANGE },
    files: { "src/b.ts": { text: "export const b = 2\n" } },
  })
  daemonBrowsing(pull, stub)
  renderScreen(<PullRequestPanel id="pull-42" onClose={() => {}} />, {
    route: "/forge/pull-requests?pr=pull-42",
  })
  await screen.findByText("#42 Fix widgets")

  await userEvent.setup({ delay: null }).click(screen.getByRole("tab", { name: "Diff" }))

  expect(await screen.findByText("after the review began")).toBeTruthy()
  expect(screen.getByText("1 file changed")).toBeTruthy()
  expect(asked(stub, "diff")).toEqual(["src/a.ts"])
  fireEvent.click(screen.getByRole("button", { name: "All files" }))
  fireEvent.click(await screen.findByRole("button", { name: "b.ts" }))
  // The highlighter splits the text into runs once its grammar has loaded: read the block whole.
  await waitFor(() =>
    expect(document.querySelector("[data-code-block]")?.textContent).toContain(
      "export const b = 2",
    ),
  )
  expect(asked(stub, "files")).toEqual(["src/b.ts"])
})

it("says that the repository holds no commit of the request, with Start review beside it", async () => {
  const user = userEvent.setup({ delay: null })
  daemonBrowsing(pull, aWorktree({ refuse: 409 }))
  renderScreen(<PullRequestPanel id="pull-42" onClose={() => {}} />, {
    route: "/forge/pull-requests?pr=pull-42&tab=changes",
  })

  const changes = await screen.findByRole("tabpanel", { name: "Diff" })
  expect(
    await within(changes).findByText("The repository holds no commit of this request"),
  ).toBeTruthy()
  await user.click(within(changes).getByRole("button", { name: "Start review" }))

  expect(await screen.findByRole("dialog", { name: "Start an Ariadne review" })).toBeTruthy()
})

it("shows the daemon's reason for a range it cannot tell, not that no commit is held", async () => {
  daemonBrowsing(pull, aWorktree({ refuse: 502 }))
  renderScreen(<PullRequestPanel id="pull-42" onClose={() => {}} />, {
    route: "/forge/pull-requests?pr=pull-42&tab=changes",
  })

  const changes = await screen.findByRole("tabpanel", { name: "Diff" })
  expect(await within(changes).findByText("Could not load the change")).toBeTruthy()
  // The sentence that the stub gives for the daemon's.
  expect(within(changes).getByText(/The task has no branch yet/)).toBeTruthy()
  expect(within(changes).queryByText("The repository holds no commit of this request")).toBeNull()
})

it("reads no change of a request Ariadne does not work on, and says why", async () => {
  const asks: string[] = []
  daemon(() => ({ ...pull, id: null }))
  const answer = daemonFetch.getMockImplementation()
  daemonFetch.mockImplementation(async (input) => {
    asks.push(new URL((input as Request).url).pathname)
    return answer?.(input)
  })
  renderScreen(<PullRequestPanel id="repo:42" onClose={() => {}} />, {
    route: "/forge/pull-requests?pr=repo%3A42&tab=changes",
  })

  const changes = await screen.findByRole("tabpanel", { name: "Diff" })
  expect(
    await within(changes).findByText("The change shows after a review or babysit session starts"),
  ).toBeTruthy()
  expect(asks.filter((path) => path.endsWith("/tree"))).toEqual([])
})

/**
 * The Diff tab of a request, with the app's own cache: a read stays fresh
 * until something invalidates it.
 */
async function openChanges() {
  let row: PullRequestDto = pull
  const stub = aWorktree({
    entries: [
      { path: "src/a.ts", kind: "file", change: "modified" },
      { path: "src/b.ts", kind: "file" },
    ],
    diffs: { "src/a.ts": CHANGE },
    files: { "src/b.ts": { text: "export const b = 2\n" } },
  })
  daemon(() => row)
  const answer = daemonFetch.getMockImplementation()
  stubWorktree("/v1/pull-requests/pull-42", stub, async (request) => answer?.(request))
  const { queryClient } = renderScreen(<PullRequestPanel id="pull-42" onClose={() => {}} />, {
    route: "/forge/pull-requests?pr=pull-42&tab=changes",
    seed: (client) =>
      client.setDefaultOptions({
        queries: { retry: false, staleTime: Number.POSITIVE_INFINITY },
      }),
  })
  await screen.findByText("after the review began")
  await waitFor(() => expect(queryClient.isFetching()).toBe(0))
  return {
    stub,
    /** The daemon answers the request as changed by `next`, and says it moved. */
    async move(next: Partial<PullRequestDto>) {
      row = { ...row, ...next }
      dispatchDomainEvent(queryClient, "local", {
        event: "pull_requests_changed",
        data: { repository_id: "repo" },
      })
      // The new title is on screen only once the new row is: its effects ran.
      await screen.findByText(`#42 ${row.title}`)
      await waitFor(() => expect(queryClient.isFetching()).toBe(0))
    },
    reads: () => ({
      tree: asked(stub, "tree").length,
      stat: asked(stub, "stat").length,
      diff: asked(stub, "diff").length,
      files: asked(stub, "files").length,
    }),
  }
}

it("reads the change once, and not again while its head and base stay", async () => {
  const changes = await openChanges()
  expect(changes.reads()).toEqual({ tree: 1, stat: 1, diff: 1, files: 0 })

  await changes.move({ title: "Fix widgets again" })

  expect(changes.reads()).toEqual({ tree: 1, stat: 1, diff: 1, files: 0 })
})

it.each([
  ["head", { head_sha: "c".repeat(40) }],
  ["base", { base_branch: "release" }],
])("reads the tree, stat, diff and files again when the %s moves", async (_, moved) => {
  const changes = await openChanges()
  fireEvent.click(screen.getByRole("button", { name: "All files" }))
  fireEvent.click(await screen.findByRole("button", { name: "b.ts" }))
  await waitFor(() => expect(changes.reads().files).toBe(1))

  await changes.move({ title: "Moved", ...moved })

  expect(changes.reads()).toEqual({ tree: 2, stat: 2, diff: 1, files: 2 })
  // The diff off screen is read again when it is next shown.
  fireEvent.click(screen.getByRole("button", { name: /^a\.ts/ }))
  await waitFor(() => expect(changes.reads().diff).toBe(2))
})

it("reads the change again when its tab opens again", async () => {
  const user = userEvent.setup({ delay: null })
  const changes = await openChanges()

  await user.click(screen.getByRole("tab", { name: "Description" }))
  await user.click(screen.getByRole("tab", { name: "Diff" }))

  await waitFor(() => expect(changes.reads()).toEqual({ tree: 2, stat: 2, diff: 2, files: 0 }))
})

/** A request that a task of a goal keeps, with one session on each of its two columns. */
function keptByTask(goal: () => Response | Promise<Response>) {
  const step = (id: string, title: string) =>
    aStep({
      id,
      title,
      description: "",
      skills: [],
      ranks: [],
    })
  const task = aTask({
    id: "task-1",
    goal_id: "goal-1",
    agents: ["develop", "review"].map((id) => ({
      id: `agent-${id}`,
      step: id,
      skills: [],
      model: "stub:model",
    })),
  })
  const sessions = ["develop", "review"].map((id) =>
    aSession({ id: `session-${id}`, task_id: "task-1", task_agent_id: `agent-${id}`, step: id }),
  )
  daemon(() => ({ ...pull, role: "author", origin_task_id: "task-1" }))
  const answer = daemonFetch.getMockImplementation()
  daemonFetch.mockImplementation(async (input) => {
    const url = new URL((input as Request).url)
    if (url.pathname === "/v1/tasks/task-1") return jsonResponse(task)
    if (url.pathname === "/v1/goals/goal-1") return goal()
    if (url.pathname === "/v1/sessions" && url.searchParams.get("task") === "task-1") {
      return jsonResponse(aSessionPage(sessions))
    }
    return answer?.(input)
  })
  renderScreen(<PullRequestPanel id="repo:42" onClose={() => {}} />, {
    route: "/forge/pull-requests?pr=repo%3A42&tab=sessions",
  })
  return aGoal({
    id: "goal-1",
    steps: [step("develop", "Write the code"), step("review", "Check the code")],
  })
}

it("names each task workflow session by the title of its agent's workflow step", async () => {
  let answer: (response: Response) => void = () => {}
  const goal = keptByTask(
    () =>
      new Promise((resolve) => {
        answer = resolve
      }),
  )

  // No step is named, not even by its id, before the goal answers.
  expect(await screen.findAllByLabelText("Loading step")).toHaveLength(2)
  expect(screen.queryByText("develop")).toBeNull()
  answer(jsonResponse(goal))

  const develop = (await screen.findByText("Write the code")).closest("tr") as HTMLElement
  const review = screen.getByText("Check the code").closest("tr") as HTMLElement
  expect(within(develop).getByTitle("session-develop")).toBeTruthy()
  expect(within(review).getByTitle("session-review")).toBeTruthy()
})
