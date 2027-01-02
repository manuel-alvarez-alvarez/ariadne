// @vitest-environment jsdom

/** The approval block of the task panel: the report, the two answers and the changes. */

import { fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { expect, it } from "vitest"

import type { TaskDto } from "@/api"
import { aSessionPage, aStep, aTask } from "@/test/fixtures"
import { daemonFetch, errorResponse, jsonResponse, renderScreen } from "@/test/harness"
import { TaskPanel } from "./task-panel"

const WAITING = aTask({
  goal_id: null,
  workflow: "specification",
  status: "in_progress",
  step: "review-spec",
  wait: "approval",
  reason: "The specification holds.\n\nEach claim has a test.",
  steps: [
    aStep({ id: "specify", title: "Specify" }),
    aStep({ id: "review-spec", title: "Review specification", gates: ["approved"] }),
    aStep({ id: "plan", title: "Plan" }),
  ],
})
const MOVED: TaskDto = { ...WAITING, step: "plan", wait: null, reason: null }

interface Sent {
  path: string
  body: unknown
}

/** The panel of `task` over a daemon that gives `answer` to each post. */
function panel(answer: () => Response, task = WAITING): Sent[] {
  const sent: Sent[] = []
  let current = task
  daemonFetch.mockImplementation(async (input: Request | string | URL) => {
    const request = input instanceof Request ? input : new Request(input)
    const path = new URL(request.url).pathname
    if (request.method === "POST") {
      sent.push({ path, body: await request.json() })
      const response = answer()
      if (response.ok) current = MOVED
      return response
    }
    if (path === `/v1/tasks/${task.id}`) return jsonResponse(current)
    // The reads of the Diff tab are not under test: they stay open.
    if (path !== "/v1/sessions") return new Promise<Response>(() => {})
    return jsonResponse(aSessionPage([]))
  })
  renderScreen(<TaskPanel host="local" taskId={task.id} onClose={() => {}} />)
  return sent
}

const block = () => screen.findByRole("region", { name: "Approval" })
const button = (root: HTMLElement, name: string) => within(root).getByRole("button", { name })

it("approves the step", async () => {
  const sent = panel(() => jsonResponse(MOVED))
  const approval = await block()
  expect(approval.textContent).toContain("Review specification")
  expect(within(approval).getByText("Each claim has a test.")).toBeTruthy()
  // The report is in the block alone, and the track names the wait.
  expect(screen.getAllByText("The specification holds.")).toHaveLength(1)
  const node = document.querySelector('ol [aria-current="step"]')
  expect(node?.textContent).toContain("waits for you")
  expect(screen.getByText("In progress · waits for you")).toBeTruthy()

  await userEvent.setup({ delay: null }).click(button(approval, "Approve"))
  await waitFor(() => expect(screen.queryByRole("region", { name: "Approval" })).toBeNull())
  expect(sent).toEqual([{ path: `/v1/tasks/${WAITING.id}/approve`, body: {} }])
})

it("shows why an approval was refused", async () => {
  panel(() => errorResponse(409, "step_gate_failed", "commit your work first"))
  const approval = await block()
  fireEvent.click(button(approval, "Approve"))
  expect((await within(approval).findByRole("alert")).textContent).toContain(
    "commit your work first",
  )
  expect(button(approval, "Approve")).toBeTruthy()
})

it("sends the note back", async () => {
  const sent = panel(() => jsonResponse(MOVED))
  const user = userEvent.setup({ delay: null })
  const approval = await block()
  await user.click(button(approval, "Send back"))
  const note = within(approval).getByRole("textbox")

  fireEvent.change(note, { target: { value: "  " } })
  await user.click(button(approval, "Send note"))
  expect(within(approval).getByText("A note is required.")).toBeTruthy()
  expect(sent).toEqual([])

  fireEvent.change(note, { target: { value: "" } })
  await user.type(note, "Cover the offline case")
  await user.click(button(approval, "Send note"))
  await waitFor(() => expect(screen.queryByRole("region", { name: "Approval" })).toBeNull())
  expect(sent).toEqual([
    { path: `/v1/tasks/${WAITING.id}/send-back`, body: { note: "Cover the offline case" } },
  ])
})

it("keeps the note after a failure", async () => {
  panel(() => errorResponse(409, "conflict", "host box is down"))
  const approval = await block()
  fireEvent.click(button(approval, "Send back"))
  fireEvent.change(within(approval).getByRole("textbox"), { target: { value: "Name the limit" } })
  fireEvent.click(button(approval, "Send note"))
  expect((await within(approval).findByRole("alert")).textContent).toContain("host box is down")
  expect((within(approval).getByRole("textbox") as HTMLTextAreaElement).value).toBe(
    "Name the limit",
  )
})

it("opens the changes with the actions in view", async () => {
  panel(() => jsonResponse(MOVED))
  const approval = await block()
  await userEvent.setup({ delay: null }).click(button(approval, "Changes"))
  await waitFor(() =>
    expect(screen.getByRole("tab", { name: "Diff" }).getAttribute("aria-selected")).toBe("true"),
  )
  // Outside the part of the panel that scrolls: nothing scrolls them away.
  for (const name of ["Approve", "Send back"])
    expect(button(approval, name).closest('[data-slot="pane-body"]')).toBeNull()
})

it("shows no block for a task that waits for no approval", async () => {
  panel(() => jsonResponse(MOVED), MOVED)
  expect(await screen.findByRole("heading", { name: MOVED.title })).toBeTruthy()
  expect(screen.queryByRole("region", { name: "Approval" })).toBeNull()
})
