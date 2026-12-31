/**
 * The answer guards of sessions-terminals-and-logs,
 * "Permission picker under its call", that need the transcript's real
 * geometry, in Chromium and WebKit (desktop-app,
 * "Lane of a request", "Guards of a permission answer"): a call out
 * of view, the waiting row, and a call taller than the transcript box
 * (`@/test/browser-console`).
 */

import { screen, within } from "@testing-library/react"
import { expect, it } from "vitest"
import { userEvent } from "vitest/browser"

import {
  aRun,
  dragScrollBar,
  filler,
  frames,
  holdBack,
  lines,
  mountConsole,
  posted,
  scrollBy,
  stubDaemon,
  transcript,
} from "@/test/browser-console"
import {
  aMessageStep,
  aPermissionStep,
  aSnapshot,
  aSubagentStep,
  aToolStep,
  aTurn,
  text,
} from "@/test/trajectory"

/** A session whose first turn waits on a permission under its call, and turns after it that fill the box. */
async function permissionFirst(subject = "rm -rf build") {
  const replies = stubDaemon()
  const turn = aTurn({ state: "running", ended_at: null, answer: [] })
  const permission = aPermissionStep(turn.id, { tool: { title: "Bash", subject, kind: "execute" } })
  const call = aToolStep(turn.id, {
    title: "Bash",
    subject,
    status: "pending",
    ended_at: null,
    tool_call_id: permission.tool_call_id,
  })
  mountConsole(
    aSnapshot([{ ...turn, steps: [call], attention: [permission] }, ...filler(5)]),
    "running",
  )
  await frames(2)
  // The call and its picker are in the fold of the closed run: the reader opens it.
  ;(transcript().querySelector("[data-run-handle]") as HTMLElement).click()
  await expect
    .poll(() => transcript().querySelector(`[data-request="${permission.id}"]`))
    .not.toBeNull()
  await frames(2)
  const block = transcript().querySelector<HTMLElement>(
    `[data-request="${permission.id}"]`,
  ) as HTMLElement
  const callRow = block.querySelector<HTMLElement>("[data-request-call]") as HTMLElement
  return { replies, block, callRow }
}

/** Where a row is, against the transcript box: above it, in it whole, or below it. */
function place(row: HTMLElement): "above" | "in" | "below" {
  const at = row.getBoundingClientRect()
  const box = transcript().getBoundingClientRect()
  if (at.top < box.top - 1) return "above"
  if (at.bottom > box.bottom + 1) return "below"
  return "in"
}

it("shows the call of a permission out of view on a click on its option, and answers only the next click", async () => {
  const { replies, block, callRow } = await permissionFirst()
  // The reader scrolls the call just above the top edge, with the options still in view.
  const box = transcript()
  await dragScrollBar(box, 0)
  await dragScrollBar(
    box,
    callRow.getBoundingClientRect().bottom - box.getBoundingClientRect().top + 2,
  )
  await frames(2)
  expect(place(callRow)).toBe("above")
  const reject = within(block).getByRole("option", { name: /Reject/ })
  expect(place(reject)).toBe("in")

  await userEvent.click(reject)
  await frames(2)
  expect(posted(replies, "/console/input")).toEqual([])
  expect(place(callRow)).toBe("in")

  await userEvent.click(within(block).getByRole("option", { name: /Reject/ }))
  await expect.poll(() => posted(replies, "/console/input")).toEqual([{ text: "reject" }])
})

it("shows a waiting row while the live permission is out of view, and a click on it shows the permission", async () => {
  const { replies, callRow } = await permissionFirst()
  await dragScrollBar(transcript(), 0)
  await frames(2)
  expect(screen.queryByRole("button", { name: "permission waiting" })).toBeNull()

  await dragScrollBar(transcript(), transcript().scrollHeight)
  await frames(2)
  expect(place(callRow)).toBe("above")
  const waiting = await screen.findByRole("button", { name: "permission waiting" })
  // The row sits in the status rows under the input, not over the transcript.
  const input = screen.getByRole("textbox", { name: "Message the agent" })
  expect(waiting.closest("[data-status-rows]")).not.toBeNull()
  expect(waiting.getBoundingClientRect().top).toBeGreaterThanOrEqual(
    input.getBoundingClientRect().bottom,
  )

  await userEvent.click(waiting)
  await frames(2)
  expect(place(callRow)).toBe("in")
  await expect.poll(() => screen.queryByRole("button", { name: "permission waiting" })).toBeNull()
  expect(posted(replies, "/console/input")).toEqual([])
})

it("answers with one click on an option in view where the call is taller than the transcript box", async () => {
  const { replies, block, callRow } = await permissionFirst(lines(60, "echo"))
  expect(callRow.getBoundingClientRect().height).toBeGreaterThan(
    transcript().getBoundingClientRect().height,
  )
  // The reader brings the options into view: the call cannot be whole in the box.
  await dragScrollBar(transcript(), 0)
  await frames(2)
  const reject = within(block).getByRole("option", { name: /Reject/ })
  await scrollBy(
    reject.getBoundingClientRect().top - transcript().getBoundingClientRect().top - 200,
  )
  expect(place(reject)).toBe("in")
  expect(place(callRow)).not.toBe("in")

  await userEvent.click(reject)
  await expect.poll(() => posted(replies, "/console/input")).toEqual([{ text: "reject" }])
})

it("opens the tab of a subagent's permission from the waiting row, and shows its call once the tab has loaded", async () => {
  const replies = stubDaemon()
  const turn = aTurn({ state: "running", ended_at: null, answer: [] })
  const subagent = aSubagentStep(turn.id)
  const lane = subagent.subagent_id
  const permission = aPermissionStep(turn.id, {
    subagent: { id: lane, title: subagent.title },
    tool: { title: "Bash", subject: "rm -rf lane", kind: "execute" },
  })
  const call = aToolStep(turn.id, {
    lane,
    title: "Bash",
    subject: "rm -rf lane",
    status: "pending",
    ended_at: null,
    tool_call_id: permission.tool_call_id,
  })
  // The lane's work after the call fills the box, so its end is far under the call.
  const messages = Array.from({ length: 8 }, (_, at) =>
    aMessageStep(turn.id, { lane, streaming: false, content: text(lines(4, `after ${at}`)) }),
  )
  // The route's envelope (trajectory): the main turn's header around the steps of the lane.
  replies.lanes[lane] = aSnapshot([
    {
      ...turn,
      steps: [call, ...messages],
      shown: messages,
      segments: [
        { ...aRun(call), before: messages[0]?.id ?? null, completed: 0, running: 1 },
        ...messages.map((one) => ({ type: "message" as const, id: one.id })),
      ],
    },
  ])
  const read = holdBack()
  replies.held["/trajectory"] = read.wait
  // The session's own lane holds a call of the same tool call id.
  const twin = aToolStep(turn.id, { tool_call_id: permission.tool_call_id })
  mountConsole(
    aSnapshot([{ ...turn, steps: [twin, subagent], attention: [permission] }], {
      subagents: [subagent],
    }),
    "running",
  )
  await frames(2)

  await userEvent.click(await screen.findByRole("button", { name: "permission waiting" }))
  read.release()
  const box = await screen.findByRole("log", { name: "Subagent transcript" })
  const callRow = () => box.querySelector<HTMLElement>(`[data-request-call="${permission.id}"]`)
  await expect.poll(callRow).not.toBeNull()
  await frames(2)
  const at = (callRow() as HTMLElement).getBoundingClientRect()
  const view = box.getBoundingClientRect()
  expect(at.top).toBeGreaterThanOrEqual(view.top - 1)
  expect(at.bottom).toBeLessThanOrEqual(view.bottom + 1)
  expect(box.scrollHeight - box.clientHeight - box.scrollTop).toBeGreaterThan(50)
})
