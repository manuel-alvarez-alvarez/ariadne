/**
 * The layout of the console with real layout, in Chromium and WebKit (spec
 * 015, rules 89 to 89f): the regions in their order at every width, one
 * scroll, the plan checklist held to half of the free height, a place for
 * each tab, and the answer guards that need the transcript's real geometry.
 * Each test mounts the console in a box of 560 by 480 CSS pixels
 * (`@/test/browser-console`).
 */

import { screen, within } from "@testing-library/react"
import { expect, it } from "vitest"
import { userEvent } from "vitest/browser"

import type { StepDto, TrajectorySnapshotDto, TurnDto } from "@/api"
import {
  expectNear,
  filler,
  frames,
  lines,
  mountConsole,
  posted,
  scrollBy,
  stubDaemon,
  transcript,
} from "@/test/browser-console"
import {
  anId,
  aPermissionStep,
  aSnapshot,
  aSubagentStep,
  aToolStep,
  aTurn,
} from "@/test/trajectory"

type Plan = TrajectorySnapshotDto["plans"][number]

function aPlan(turnId: string, count: number): Plan {
  return {
    plan_id: anId(),
    variant: "entries",
    entries: Array.from({ length: count }, (_, at) => ({
      content: `Entry ${at + 1}`,
      status: at === 0 ? "completed" : at === 1 ? "in_progress" : "pending",
    })),
    turn_id: turnId,
    removed: false,
    updated_at: "2026-11-14T10:00:30Z",
  }
}

/** A session with turns that fill the box, two subagents, a plan with open entries and every fact. */
function fullSession(planEntries = 3) {
  const turns = filler(8)
  const last = turns.at(-1) as TurnDto
  const first = aSubagentStep(last.id, { title: "Explore the tests" })
  const second = aSubagentStep(last.id, {
    id: anId(),
    subagent_id: anId(),
    title: "Check the build",
  })
  const snapshot = aSnapshot(turns, {
    subagents: [first, second],
    plans: [aPlan(last.id, planEntries)],
  })
  snapshot.session = {
    ...snapshot.session,
    model: "opus",
    context: { used: 84_000, size: 200_000 },
    cost: { amount: 1.42, currency: "USD" },
    usage: { input_tokens: 1_200_000, cached_input_tokens: 1_069_200, output_tokens: 45_000 },
  }
  return { snapshot, first, second }
}

function consoleRoot(): HTMLElement {
  return document.querySelector<HTMLElement>("[data-console]") as HTMLElement
}

/** The plan line above the input: the plan outside the transcript. */
function planLine(): HTMLElement {
  const found = screen
    .getAllByRole("region", { name: "Plan" })
    .find((one) => !transcript().contains(one))
  if (!found) throw new Error("no plan line")
  return found
}

/** Each element of the console that scrolls: content taller than its box that it lets scroll. */
function scrollers(): Element[] {
  const root = consoleRoot()
  return [root, ...root.querySelectorAll("*")].filter((element) => {
    const overflow = getComputedStyle(element).overflowY
    return /auto|scroll/.test(overflow) && element.scrollHeight > element.clientHeight + 1
  })
}

it("draws the header, the transcript, the strip, the plan line, the input and two status rows in this order, and only the transcript scrolls, at every width", async () => {
  stubDaemon()
  mountConsole(fullSession().snapshot)
  await frames()
  const frame = consoleRoot().parentElement as HTMLElement

  for (const width of [560, 360, 240]) {
    frame.style.width = `${width}px`
    await frames()
    const regions = [
      consoleRoot().firstElementChild as HTMLElement,
      transcript(),
      screen.getByRole("navigation", { name: "Subagents" }),
      planLine(),
      screen.getByRole("textbox", { name: "Message the agent" }),
      screen.getByRole("region", { name: "Session status" }),
      screen.getByRole("region", { name: "Session details" }),
    ]
    const boxes = regions.map((region) => region.getBoundingClientRect())
    for (const [at, box] of boxes.entries()) {
      expect(box.height, `region ${at} at ${width} px`).toBeGreaterThan(0)
      const next = boxes[at + 1]
      if (next) expect(box.bottom, `region ${at} at ${width} px`).toBeLessThanOrEqual(next.top + 1)
    }
    const root = consoleRoot().getBoundingClientRect()
    expect(boxes.at(-1)?.bottom).toBeLessThanOrEqual(root.bottom + 1)
    expect(scrollers(), `at ${width} px`).toEqual([transcript()])
    expect(consoleRoot().scrollHeight).toBeLessThanOrEqual(consoleRoot().clientHeight + 1)
  }
})

it("holds the open plan checklist to half of the free height, and scrolls it inside", async () => {
  stubDaemon()
  mountConsole(fullSession(40).snapshot)
  await frames()
  await userEvent.click(within(planLine()).getByRole("button", { expanded: false }))
  await frames()

  const free = (planLine().parentElement as HTMLElement).getBoundingClientRect().height
  expect(planLine().getBoundingClientRect().height).toBeLessThanOrEqual(free / 2 + 1)
  const entries = within(planLine()).getByRole("list", { name: "Plan entries" })
  expect(entries.scrollHeight).toBeGreaterThan(entries.clientHeight)
  expect(transcript().clientHeight).toBeGreaterThan(0)
  // The checklist is the one box besides the transcript that holds more than it shows.
  expect(scrollers()).toEqual([transcript(), entries])
})

/** The box of the subagent tab that shows. */
function laneBox(): HTMLElement {
  return screen.getByRole("log", { name: "Subagent transcript" })
}

function laneTurns(subagent: StepDto & { type: "subagent" }): TrajectorySnapshotDto {
  return aSnapshot(filler(6).map((turn) => ({ ...turn, lane: subagent.subagent_id })))
}

/** Mount a session with two subagents, each with a lane of turns, and the links of its strip. */
async function withTabs() {
  const replies = stubDaemon()
  const { snapshot, first, second } = fullSession()
  replies.lanes[first.subagent_id] = laneTurns(first)
  replies.lanes[second.subagent_id] = laneTurns(second)
  mountConsole(snapshot)
  await frames()
  const strip = screen.getByRole("navigation", { name: "Subagents" })
  const open = async (title: string) => {
    await userEvent.click(within(strip).getByRole("button", { name: `Open subagent ${title}` }))
    await expect.poll(() => laneBox().textContent).toContain("Answer 6")
    await frames()
  }
  const main = async () => {
    await userEvent.click(within(strip).getByRole("button", { name: "main" }))
    await frames()
  }
  return { replies, open, main }
}

/** True where the box is at the end of its rows. */
function atEnd(box: HTMLElement): boolean {
  return box.scrollHeight - box.clientHeight - box.scrollTop < 1
}

it("keeps one place for each tab", async () => {
  const { open, main } = await withTabs()
  await scrollBy(-200)
  const mainTop = transcript().scrollTop

  await open("Explore the tests")
  laneBox().scrollTop -= 150
  await frames()
  const laneTop = laneBox().scrollTop

  await main()
  expectNear(transcript().scrollTop, mainTop)
  await open("Explore the tests")
  expectNear(laneBox().scrollTop, laneTop)
  await main()
  expectNear(transcript().scrollTop, mainTop)
})

it("follows the end of a tab at its end, and sends the input to the session from a tab", async () => {
  const { replies, open, main } = await withTabs()
  await open("Check the build")
  // A tab that opens follows its end, and keeps on following through main.
  expect(atEnd(laneBox())).toBe(true)
  await main()
  await open("Check the build")
  expect(atEnd(laneBox())).toBe(true)

  const input = screen.getByRole("textbox", { name: "Message the agent" })
  await userEvent.click(input)
  await userEvent.keyboard("Carry on{Enter}")
  await expect.poll(() => posted(replies, "/console/input")).toEqual([{ text: "Carry on" }])
})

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
    aSnapshot([{ ...turn, steps: [call], attention: [permission] }, ...filler(8)]),
    "running",
  )
  await frames()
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
  transcript().scrollTop = 0
  await frames()
  await scrollBy(
    callRow.getBoundingClientRect().bottom - transcript().getBoundingClientRect().top + 2,
  )
  expect(place(callRow)).toBe("above")
  const reject = within(block).getByRole("option", { name: /Reject/ })
  expect(place(reject)).toBe("in")

  await userEvent.click(reject)
  await frames()
  expect(posted(replies, "/console/input")).toEqual([])
  expect(place(callRow)).toBe("in")

  await userEvent.click(within(block).getByRole("option", { name: /Reject/ }))
  await expect.poll(() => posted(replies, "/console/input")).toEqual([{ text: "reject" }])
})

it("shows a waiting row while the live permission is out of view, and a click on it shows the permission", async () => {
  const { replies, callRow } = await permissionFirst()
  transcript().scrollTop = 0
  await frames()
  expect(screen.queryByRole("button", { name: "permission waiting" })).toBeNull()

  transcript().scrollTop = transcript().scrollHeight
  await frames()
  expect(place(callRow)).toBe("above")
  const waiting = await screen.findByRole("button", { name: "permission waiting" })
  // The row sits over the transcript region, above the input.
  const input = screen.getByRole("textbox", { name: "Message the agent" })
  expect(waiting.getBoundingClientRect().bottom).toBeLessThanOrEqual(
    input.getBoundingClientRect().top,
  )

  await userEvent.click(waiting)
  await frames()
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
  transcript().scrollTop = 0
  await frames()
  const reject = within(block).getByRole("option", { name: /Reject/ })
  await scrollBy(
    reject.getBoundingClientRect().top - transcript().getBoundingClientRect().top - 200,
  )
  expect(place(reject)).toBe("in")
  expect(place(callRow)).not.toBe("in")

  await userEvent.click(reject)
  await expect.poll(() => posted(replies, "/console/input")).toEqual([{ text: "reject" }])
})
