/**
 * The tabs of the transcript region with real layout, in Chromium and WebKit
 * (desktop-app, "Tabs of the transcript region"): a place for each tab, the follow of a tab at its
 * end,
 * `New output` in a held tab, and the input that sends to the session from a
 * tab (`@/test/browser-console`).
 */

import { screen, within } from "@testing-library/react"
import { expect, it } from "vitest"
import { userEvent } from "vitest/browser"

import type { StepDto, TrajectorySnapshotDto } from "@/api"
import {
  aRun,
  consoleKey,
  dragScrollBar,
  expectNear,
  filler,
  frames,
  fullSession,
  jump,
  mountAgain,
  mountConsole,
  posted,
  scrollBy,
  stream,
  stubDaemon,
  transcript,
} from "@/test/browser-console"
import { aMessageStep, aSnapshot, aToolStep } from "@/test/trajectory"

import { updateViewState } from "../console/console-view-state"
import { laneViewKey } from "./lane-transcript"

/** The box of the subagent tab that shows. */
function laneBox(): HTMLElement {
  return screen.getByRole("log", { name: "Subagent transcript" })
}

/**
 * The lane of a subagent as the route answers `?subagent=<id>` (trajectory): each
 * turn is the header of the main turn around the steps of the lane, here one
 * message of the lane with the turn's answer.
 */
function laneTurns(subagent: StepDto & { type: "subagent" }): TrajectorySnapshotDto {
  return aSnapshot(
    filler(4).map((turn) => {
      const message = aMessageStep(turn.id, {
        lane: subagent.subagent_id,
        streaming: false,
        content: turn.answer,
      })
      return {
        ...turn,
        steps: [message],
        shown: [message],
        segments: [{ type: "message", id: message.id }],
      }
    }),
  )
}

/** Mount a session with two subagents, each with a lane of turns, and the links of its strip. */
async function withTabs() {
  const replies = stubDaemon()
  const { snapshot, first, second } = fullSession()
  // Each test starts on no kept place of a tab.
  for (const one of [first, second])
    updateViewState(laneViewKey(consoleKey(), one.subagent_id), {
      following: true,
      scrollTop: 0,
      anchor: undefined,
      rowFolds: {},
    })
  replies.lanes[first.subagent_id] = laneTurns(first)
  replies.lanes[second.subagent_id] = laneTurns(second)
  mountConsole(snapshot)
  await frames(2)
  const strip = screen.getByRole("navigation", { name: "Subagents" })
  const open = async (title: string) => {
    // The claims are about the places of the tabs, not the click: a plain click opens one.
    within(strip)
      .getByRole("button", { name: `Open subagent ${title}` })
      .click()
    await expect.poll(() => laneBox().textContent).toContain("Answer 4")
    await frames(2)
  }
  const main = async () => {
    within(strip).getByRole("button", { name: "main" }).click()
    await frames(2)
  }
  return { replies, open, main, first, snapshot }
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
  await dragScrollBar(laneBox(), laneBox().scrollTop - 150)
  await frames(2)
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
  await userEvent.fill(input, "Carry on")
  await userEvent.keyboard("{Enter}")
  await expect.poll(() => posted(replies, "/console/input")).toEqual([{ text: "Carry on" }])
})

it("moves a held subagent tab to its end and follows on a send of a prompt", async () => {
  const { replies, open } = await withTabs()
  await open("Explore the tests")
  await dragScrollBar(laneBox(), laneBox().scrollTop - 150)
  await expect.poll(() => jump()).not.toBeNull()
  expect(atEnd(laneBox())).toBe(false)

  const input = screen.getByRole("textbox", { name: "Message the agent" })
  await userEvent.fill(input, "Carry on")
  await userEvent.keyboard("{Enter}")
  await expect.poll(() => posted(replies, "/console/input")).toEqual([{ text: "Carry on" }])
  await frames(2)
  expect(atEnd(laneBox())).toBe(true)
  expect(jump()).toBeNull()
})

it("marks New output in a held subagent tab when the agent writes in its lane, and follows again on a click", async () => {
  const { replies, open, first } = await withTabs()
  await open("Explore the tests")
  await dragScrollBar(laneBox(), laneBox().scrollTop - 150)
  // The tab holds once its box tells of the reader's scroll.
  await expect.poll(() => jump()).not.toBeNull()
  expect(jump()?.textContent).not.toContain("New output")

  const snapshot = replies.lanes[first.subagent_id]
  const turn = snapshot?.turns.at(-1)
  if (!snapshot || !turn) throw new Error("the lane has no turn")
  const grow = aToolStep(turn.id, {
    lane: first.subagent_id,
    title: "Grow",
    status: "running",
    ended_at: null,
  })
  // The route reads the lane again with the new step in a run of its own.
  replies.lanes[first.subagent_id] = {
    ...snapshot,
    turns: [
      ...snapshot.turns.slice(0, -1),
      {
        ...turn,
        steps: [...turn.steps, grow],
        segments: [...turn.segments, { ...aRun(grow), completed: 0, running: 1, ended_at: null }],
      },
    ],
  }
  await stream([{ op: "item_upsert", step: grow }])
  await expect.poll(() => jump()?.textContent).toContain("New output")
  await userEvent.click(jump() as HTMLElement)
  await frames(2)
  expect(atEnd(laneBox())).toBe(true)
})

it("puts the place of a tab back in a pane mounted again", async () => {
  const { open, snapshot } = await withTabs()
  await open("Explore the tests")
  await dragScrollBar(laneBox(), laneBox().scrollTop - 150)
  await expect.poll(() => jump()).not.toBeNull()
  const laneTop = laneBox().scrollTop

  // Expand, Collapse and a change of tab each mount a new pane.
  mountAgain(snapshot)
  await frames(2)
  const strip = screen.getByRole("navigation", { name: "Subagents" })
  await userEvent.click(
    within(strip).getByRole("button", { name: "Open subagent Explore the tests" }),
  )
  await expect.poll(() => laneBox().textContent).toContain("Answer 4")
  await frames(2)
  expectNear(laneBox().scrollTop, laneTop)
})
