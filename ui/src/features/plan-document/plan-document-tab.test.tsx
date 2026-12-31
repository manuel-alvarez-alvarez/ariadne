// @vitest-environment jsdom

/** The Plan tab: reading, editing and saving the plan document of a goal. */

import type { QueryClient } from "@tanstack/react-query"
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { beforeEach, expect, it, vi } from "vitest"

import { type PlanDocumentDto, qk } from "@/api"
import { dispatchDomainEvent } from "@/events/dispatch"
import { aGoal, aPlanDocument, GOAL_ID } from "@/test/fixtures"
import { daemonFetch, errorResponse, jsonResponse, renderScreen } from "@/test/harness"

import { usePlanDrafts } from "./drafts"
import { PlanDocumentTab } from "./plan-document-tab"

const TAB = <PlanDocumentTab host="local" goalId={GOAL_ID} />
const TEXT = "# Plan: Ship it\n\n## Summary\n\n## Decisions\n\n## Task a: Build"
const PROBLEMS = [
  { line: 5, message: "the first problem" },
  { line: 7, message: "the second problem" },
]

beforeEach(() => usePlanDrafts.setState({ drafts: {} }))

/** The tab on `document`, of a goal in planning unless `status` says so. */
function show(document: PlanDocumentDto, status: "planning" | "active" = "planning") {
  return renderScreen(TAB, {
    seed: (client) => {
      client.setQueryData(qk.goals.detail("local", GOAL_ID), aGoal({ status }))
      client.setQueryData(qk.goals.plan("local", GOAL_ID), document)
    },
  })
}

/** Another author saves `document`. */
function saved(queryClient: QueryClient, document: PlanDocumentDto) {
  act(() =>
    dispatchDomainEvent(queryClient, "local", { event: "plan_document_updated", data: document }),
  )
}

const press = (name: string) => fireEvent.click(screen.getByRole("button", { name }))
const editor = () => screen.getByRole("textbox", { name: "Plan document" })
const typed = async (text: string) => {
  const user = userEvent.setup({ delay: null })
  await user.click(editor())
  await user.paste(text)
}

/** The daemon answers each save with `answer`, and keeps what it was sent. */
function saves(answer: (body: { text: string; base_revision: number }) => Response) {
  const bodies: { text: string; base_revision: number }[] = []
  daemonFetch.mockImplementation(async (input) => {
    const request = input as Request
    expect([request.method, new URL(request.url).pathname]).toEqual([
      "PUT",
      `/v1/goals/${GOAL_ID}/plan`,
    ])
    const body = await request.json()
    bodies.push(body)
    return answer(body)
  })
  return bodies
}

it("shows the rendered document with its revision, its author and its problems", () => {
  show(aPlanDocument({ revision: 4, text: TEXT, problems: PROBLEMS }))

  expect(screen.getByRole("heading", { name: "Plan: Ship it" })).toBeTruthy()
  expect(screen.getByText("Revision 4")).toBeTruthy()
  expect(screen.getByText("Orchestrator")).toBeTruthy()
  expect(screen.getByText("2 problems")).toBeTruthy()
  const problems = within(screen.getByRole("list", { name: "Problems of revision 4" }))
  expect(problems.getAllByRole("listitem").map((item) => item.textContent)).toEqual([
    "Line 5the first problem",
    "Line 7the second problem",
  ])
})

it("lists each of two problems that say the same of one line", () => {
  const problem = { line: 5, message: "`Skills` has an empty name in its list" }
  const errors = vi.spyOn(console, "error").mockImplementation(() => {})
  show(aPlanDocument({ text: TEXT, problems: [problem, problem] }))

  expect(screen.getAllByText(problem.message)).toHaveLength(2)
  expect(errors).not.toHaveBeenCalled()
  errors.mockRestore()
})

it("says that there is no document yet, and starts one", async () => {
  const bodies = saves((body) => jsonResponse(aPlanDocument({ author: "user", text: body.text })))
  show(aPlanDocument({ revision: 0, author: null, text: "" }))
  expect(screen.getByText("No plan document yet")).toBeTruthy()

  press("Edit")
  await typed("# Plan: Mine")
  press("Save")

  expect(await screen.findByText("Revision 1")).toBeTruthy()
  expect(bodies).toEqual([{ text: "# Plan: Mine", base_revision: 0 }])
})

it("marks each problem at its line in the text", () => {
  show(aPlanDocument({ text: TEXT, problems: PROBLEMS }))
  press("Edit")

  const marked = [...document.querySelectorAll(".cm-lintRange-error")].map(
    (mark) => mark.textContent,
  )
  expect(marked).toEqual(["## Decisions", "## Task a: Build"])
})

it("saves the text as a new revision on the one it started from", async () => {
  const bodies = saves((body) =>
    jsonResponse(aPlanDocument({ revision: 5, author: "user", text: body.text })),
  )
  show(aPlanDocument({ revision: 4, text: TEXT, problems: PROBLEMS }))
  press("Edit")
  expect(screen.getByRole<HTMLButtonElement>("button", { name: "Save" }).disabled).toBe(true)
  await typed("Mine\n")
  press("Save")

  expect(await screen.findByText("Revision 5")).toBeTruthy()
  expect(bodies).toEqual([{ text: `Mine\n${TEXT}`, base_revision: 4 }])
  expect(screen.getByText("You")).toBeTruthy()
  expect(screen.getByText("0 problems")).toBeTruthy()
  expect(document.querySelector(".cm-lintRange-error")).toBeNull()

  // The saved text is what the tab shows once the editor closes.
  press("Close")
  expect(screen.getByText("Mine")).toBeTruthy()
})

it("shows a save of another author without a reload, also in a draft with no edit", async () => {
  const { queryClient } = show(aPlanDocument({ text: TEXT }))
  saved(queryClient, aPlanDocument({ revision: 2, text: "# Plan: Second" }))
  expect(await screen.findByRole("heading", { name: "Plan: Second" })).toBeTruthy()

  press("Edit")
  saved(queryClient, aPlanDocument({ revision: 3, text: "# Plan: Third" }))
  expect(await screen.findByText("Revision 3")).toBeTruthy()
  expect(editor().textContent).toBe("# Plan: Third")
  expect(screen.queryByText("The plan document changed elsewhere")).toBeNull()
})

it("keeps an unsaved draft when the document changes elsewhere, and saves it on request", async () => {
  const bodies = saves((body) =>
    jsonResponse(aPlanDocument({ revision: 3, author: "user", text: body.text })),
  )
  const { queryClient } = show(aPlanDocument({ text: "theirs" }))
  press("Edit")
  await typed("mine and ")
  saved(queryClient, aPlanDocument({ revision: 2, text: "theirs again" }))

  expect(await screen.findByText("The plan document changed elsewhere")).toBeTruthy()
  expect(editor().textContent).toBe("mine and theirs")
  expect(screen.getByRole<HTMLButtonElement>("button", { name: "Save" }).disabled).toBe(true)

  press("Keep my draft")
  expect(screen.queryByText("The plan document changed elsewhere")).toBeNull()
  press("Save")
  expect(await screen.findByText("Revision 3")).toBeTruthy()
  expect(bodies).toEqual([{ text: "mine and theirs", base_revision: 2 }])
})

it("loads the new version over a draft on request", async () => {
  const { queryClient } = show(aPlanDocument({ text: "theirs" }))
  press("Edit")
  await typed("mine and ")
  saved(queryClient, aPlanDocument({ revision: 2, text: "theirs again" }))
  await screen.findByText("The plan document changed elsewhere")
  press("Load new version")

  expect(editor().textContent).toBe("theirs again")
  expect(screen.queryByText("Unsaved changes")).toBeNull()
})

it("keeps an unsaved draft and its marks while another tab shows", async () => {
  const view = show(aPlanDocument({ text: TEXT, problems: PROBLEMS }))
  press("Edit")
  await typed("One\nTwo\n")
  view.rerender(<p>The console</p>)
  view.rerender(TAB)

  expect(editor().textContent).toContain("OneTwo# Plan")
  expect(screen.getByText("Unsaved changes")).toBeTruthy()
  expect(document.querySelector(".cm-lintRange-error")?.textContent).toBe("## Decisions")

  press("Discard")
  expect(screen.getByRole("heading", { name: "Plan: Ship it" })).toBeTruthy()
  expect(screen.queryByText("Two")).toBeNull()
})

it("says why the daemon refused a save, and keeps the draft", async () => {
  daemonFetch.mockImplementation(async (input) =>
    (input as Request).method === "PUT"
      ? errorResponse(403, "forbidden", "not yours to save")
      : jsonResponse(aPlanDocument({ text: "theirs" })),
  )
  show(aPlanDocument({ text: "theirs" }))
  press("Edit")
  await typed("mine and ")
  press("Save")

  await waitFor(() => expect(screen.getByRole("alert").textContent).toContain("not yours to save"))
  expect(editor().textContent).toBe("mine and theirs")
})

it.each(["Keep my draft", "Load new version"])(
  "drops the refusal of a save on an old revision after %s",
  async (choice) => {
    daemonFetch.mockImplementation(async (input) =>
      (input as Request).method === "PUT"
        ? errorResponse(409, "conflict", "the plan document is at revision 2, not 1")
        : jsonResponse(aPlanDocument({ revision: 2, text: "theirs again" })),
    )
    show(aPlanDocument({ text: "theirs" }))
    press("Edit")
    await typed("mine and ")
    press("Save")
    await screen.findByText("The plan document changed elsewhere")

    press(choice)
    expect(await screen.findByText("Revision 2")).toBeTruthy()
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull())
  },
)

it("drops the refusal of a save when the other save holds the same text", async () => {
  daemonFetch.mockImplementation(async (input) =>
    (input as Request).method === "PUT"
      ? errorResponse(409, "conflict", "the plan document is at revision 2, not 1")
      : jsonResponse(aPlanDocument({ revision: 2, text: "mine and theirs" })),
  )
  show(aPlanDocument({ text: "theirs" }))
  press("Edit")
  await typed("mine and ")
  press("Save")

  expect(await screen.findByText("Revision 2")).toBeTruthy()
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull())
})

it("takes no edit once the goal has left planning, and keeps a draft readable", async () => {
  show(aPlanDocument({ text: TEXT }), "active")
  expect(screen.queryByRole("button", { name: "Edit" })).toBeNull()

  act(() =>
    usePlanDrafts.setState({
      drafts: { [`local/${GOAL_ID}`]: { base: aPlanDocument({ text: TEXT }), text: "mine" } },
    }),
  )
  expect(editor().textContent).toBe("mine")
  expect(screen.getByText("The goal is not in planning")).toBeTruthy()
  expect(screen.getByRole<HTMLButtonElement>("button", { name: "Save" }).disabled).toBe(true)
})

const button = (name: string) => screen.getByRole<HTMLButtonElement>("button", { name })

/** The daemon answers each approval with `answer`, and each read with `document` and `goal`. */
function approves(answer: () => Response, document: PlanDocumentDto, goal = aGoal()) {
  const revisions: number[] = []
  daemonFetch.mockImplementation(async (input) => {
    const request = input as Request
    const { pathname } = new URL(request.url)
    if (request.method === "POST") {
      expect(pathname).toBe(`/v1/goals/${GOAL_ID}/plan/approve`)
      revisions.push((await request.json()).revision)
      return answer()
    }
    return jsonResponse(pathname.endsWith("/plan") ? document : goal)
  })
  return revisions
}

it("approves the revision on screen, and then shows it as a record", async () => {
  const revisions = approves(
    () => jsonResponse({ status: "active", tasks: [] }),
    aPlanDocument({ revision: 4, text: TEXT, approved_revision: 4 }),
    aGoal({ status: "active" }),
  )
  show(aPlanDocument({ revision: 4, text: TEXT }))
  press("Approve")

  expect(await screen.findByText("Approved")).toBeTruthy()
  expect(revisions).toEqual([4])
  expect(screen.getByRole("heading", { name: "Plan: Ship it" })).toBeTruthy()
  expect(screen.queryByRole("button", { name: "Approve" })).toBeNull()
  expect(screen.queryByRole("button", { name: "Edit" })).toBeNull()
})

it("takes no approval of a revision with problems", () => {
  show(aPlanDocument({ text: TEXT, problems: PROBLEMS }))
  expect(button("Approve").disabled).toBe(true)
  press("Edit")
  expect(button("Approve").disabled).toBe(true)
})

it("takes no approval while the tab holds an unsaved draft", async () => {
  const revisions = approves(
    () => jsonResponse({ status: "active", tasks: [] }),
    aPlanDocument({ text: TEXT }),
  )
  show(aPlanDocument({ text: TEXT }))
  press("Edit")
  expect(button("Approve").disabled).toBe(false)
  await typed("Mine\n")
  expect(button("Approve").disabled).toBe(true)
  press("Approve")
  expect(revisions).toEqual([])

  press("Discard")
  expect(button("Approve").disabled).toBe(false)
})

it("says why the daemon refused an approval, until a new revision comes", async () => {
  approves(
    () => errorResponse(409, "conflict", "line 7: the model is off"),
    aPlanDocument({ text: TEXT }),
    aGoal({ status: "planning" }),
  )
  const { queryClient } = show(aPlanDocument({ text: TEXT }))
  press("Approve")

  await waitFor(() =>
    expect(screen.getByRole("alert").textContent).toContain("line 7: the model is off"),
  )
  saved(queryClient, aPlanDocument({ revision: 2, text: TEXT }))
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull())
  expect(button("Approve").disabled).toBe(false)
})

it("shows the approved record in place of an open draft with no edit", async () => {
  const { queryClient } = show(aPlanDocument({ text: TEXT }))
  press("Edit")
  saved(queryClient, aPlanDocument({ text: TEXT, approved_revision: 1 }))

  expect(await screen.findByText("Approved")).toBeTruthy()
  expect(screen.getByRole("heading", { name: "Plan: Ship it" })).toBeTruthy()
  expect(screen.queryByRole("textbox", { name: "Plan document" })).toBeNull()
})

it.each([
  [
    "a refused",
    () => Promise.resolve(errorResponse(409, "conflict", "the model is off")),
    "Approve",
  ],
  ["a pending", () => new Promise<Response>(() => {}), "Approving…"],
] as const)("keeps %s approval of one goal out of the tab of another", async (_, answer, shown) => {
  const other = "goal-2"
  const document = aPlanDocument({ text: TEXT })
  daemonFetch.mockImplementation((input) => {
    const request = input as Request
    if (request.method === "POST") return answer()
    const plan = new URL(request.url).pathname.endsWith("/plan")
    return Promise.resolve(jsonResponse(plan ? document : aGoal({ status: "planning" })))
  })
  const { queryClient, rerender } = show(document)
  press("Approve")
  await waitFor(() => expect(button(shown)).toBeTruthy())
  if (shown === "Approve") await screen.findByRole("alert")

  queryClient.setQueryData(
    qk.goals.detail("local", other),
    aGoal({ id: other, status: "planning" }),
  )
  queryClient.setQueryData(
    qk.goals.plan("local", other),
    aPlanDocument({ goal_id: other, text: TEXT }),
  )
  rerender(<PlanDocumentTab host="local" goalId={other} />)

  expect(screen.queryByRole("alert")).toBeNull()
  expect(button("Approve").disabled).toBe(false)
})

/** The daemon answers each send back with `answer`, and each read with `document`. */
function reviews(answer: () => Response, document: PlanDocumentDto) {
  const revisions: number[] = []
  daemonFetch.mockImplementation(async (input) => {
    const request = input as Request
    const url = new URL(request.url)
    if (request.method === "POST") {
      expect(url.pathname).toBe(`/v1/goals/${GOAL_ID}/plan/review`)
      revisions.push((await request.json()).revision)
      return answer()
    }
    return jsonResponse(document)
  })
  return revisions
}

it("sends the revision on screen back for review beside Approve with no note, also with problems", async () => {
  const reviewState = { revision: 2, session_id: "session-1" }
  const revisions = reviews(
    () => jsonResponse(reviewState),
    aPlanDocument({
      revision: 2,
      author: "user",
      text: TEXT,
      problems: PROBLEMS,
      review: reviewState,
    }),
  )
  show(aPlanDocument({ revision: 2, author: "user", text: TEXT, problems: PROBLEMS }))

  const sendBack = button("Send back")
  const approve = button("Approve")
  // Send back sits directly beside Approve, and works even when problems keep Approve off.
  expect(sendBack.nextElementSibling).toBe(approve)
  expect(sendBack.disabled).toBe(false)
  expect(approve.disabled).toBe(true)

  press("Send back")

  expect(await screen.findByText("Review in progress")).toBeTruthy()
  expect(revisions).toEqual([2])
  expect(button("Send back").disabled).toBe(true)
})

it("turns Send back off while the tab holds an unsaved draft, while a review runs, and after approval", async () => {
  const revisions = reviews(
    () => jsonResponse({ revision: 2, session_id: "session-1" }),
    aPlanDocument({ revision: 2, author: "user", text: TEXT }),
  )
  const { queryClient } = show(aPlanDocument({ revision: 2, author: "user", text: TEXT }))

  // Unsaved draft disables Send back.
  press("Edit")
  expect(button("Send back").disabled).toBe(false)
  await typed("Edited\n")
  expect(button("Send back").disabled).toBe(true)
  press("Send back")
  expect(revisions).toEqual([])
  press("Discard")
  expect(button("Send back").disabled).toBe(false)

  // Active review disables Send back, Approve, and Edit.
  saved(
    queryClient,
    aPlanDocument({
      revision: 2,
      author: "user",
      text: TEXT,
      review: { revision: 2, session_id: "session-1" },
    }),
  )
  expect(await screen.findByText("Review in progress")).toBeTruthy()
  expect(button("Send back").disabled).toBe(true)
  expect(button("Approve").disabled).toBe(true)
  expect(button("Edit").disabled).toBe(true)

  // After approval, Send back is gone along with Edit and Approve.
  saved(
    queryClient,
    aPlanDocument({ revision: 2, author: "user", text: TEXT, approved_revision: 2, review: null }),
  )
  expect(await screen.findByText("Approved")).toBeTruthy()
  expect(screen.queryByRole("button", { name: "Send back" })).toBeNull()
  expect(screen.queryByRole("button", { name: "Approve" })).toBeNull()
  expect(screen.queryByRole("button", { name: "Edit" })).toBeNull()
})

it("shows when a review runs in edit mode too, and clears that state when the review ends", async () => {
  const { queryClient } = show(aPlanDocument({ revision: 2, author: "user", text: TEXT }))
  press("Edit")
  await typed("More\n")
  expect(button("Save").disabled).toBe(false)

  saved(
    queryClient,
    aPlanDocument({
      revision: 2,
      author: "user",
      text: TEXT,
      review: { revision: 2, session_id: "session-1" },
    }),
  )
  expect(await screen.findByRole("status")).toBeTruthy()
  expect(screen.getByText("Review in progress")).toBeTruthy()
  expect(button("Save").disabled).toBe(true)
  expect(button("Send back").disabled).toBe(true)
  expect(button("Approve").disabled).toBe(true)

  saved(queryClient, aPlanDocument({ revision: 2, author: "user", text: TEXT, review: null }))
  await waitFor(() => expect(screen.queryByText("Review in progress")).toBeNull())
  expect(button("Save").disabled).toBe(false)
})

it("says why the daemon refused a send back, until a new revision comes", async () => {
  reviews(
    () => errorResponse(409, "conflict", "the goal has no live orchestrator session"),
    aPlanDocument({ revision: 2, author: "user", text: TEXT }),
  )
  const { queryClient } = show(aPlanDocument({ revision: 2, author: "user", text: TEXT }))
  press("Send back")

  await waitFor(() =>
    expect(screen.getByRole("alert").textContent).toContain(
      "the goal has no live orchestrator session",
    ),
  )
  saved(queryClient, aPlanDocument({ revision: 3, author: "user", text: TEXT }))
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull())
})

it("shows the difference between the last revision and the last revision of the other author under Changes", async () => {
  const rev1 = aPlanDocument({
    revision: 1,
    author: "orchestrator",
    text: "# Plan: Ship it\n\n## Summary\nOne widget.\n",
  })
  const rev3 = aPlanDocument({
    revision: 3,
    author: "user",
    text: "# Plan: Ship it\n\n## Summary\nTwo widgets.\n",
    other_author_revision: 1,
  })
  const rev4 = aPlanDocument({
    revision: 4,
    author: "orchestrator",
    text: "# Plan: Ship it\n\n## Summary\nTwo widgets, checked.\n",
    other_author_revision: 3,
  })
  const requested: string[] = []
  daemonFetch.mockImplementation(async (input) => {
    const url = new URL((input as Request).url)
    requested.push(`${url.pathname}${url.search}`)
    const rev = url.searchParams.get("revision")
    if (rev === "1") return jsonResponse(rev1)
    if (rev === "3") return jsonResponse(rev3)
    return jsonResponse(rev3)
  })

  // Before the other author has saved a revision, Changes is off.
  const { queryClient } = show(rev1)
  expect(button("Changes").disabled).toBe(true)

  // Once the user saves over the orchestrator's revision, Changes shows rev 1 -> rev 3.
  saved(queryClient, rev3)
  await waitFor(() => expect(button("Changes").disabled).toBe(false))
  press("Changes")

  expect(await screen.findByText("Revision 1 (Orchestrator) → Revision 3 (You)")).toBeTruthy()
  expect(requested).toEqual([`/v1/goals/${GOAL_ID}/plan?revision=1`])
  await waitFor(() => {
    expect(document.querySelector(".cm-deletedChunk")?.textContent).toContain("One widget.")
    expect(document.querySelector(".cm-changedLine")?.textContent).toContain("Two widgets.")
  })

  // When the orchestrator answers with rev 4, Changes updates to rev 3 -> rev 4.
  saved(queryClient, rev4)
  expect(await screen.findByText("Revision 3 (You) → Revision 4 (Orchestrator)")).toBeTruthy()
  expect(requested).toEqual([
    `/v1/goals/${GOAL_ID}/plan?revision=1`,
    `/v1/goals/${GOAL_ID}/plan?revision=3`,
  ])
  await waitFor(() => {
    expect(document.querySelector(".cm-deletedChunk")?.textContent).toContain("Two widgets.")
    expect(document.querySelector(".cm-changedLine")?.textContent).toContain(
      "Two widgets, checked.",
    )
  })

  // Toggling Changes off returns to the rendered Markdown view.
  press("Changes")
  expect(screen.getByRole("heading", { name: "Plan: Ship it" })).toBeTruthy()
})
