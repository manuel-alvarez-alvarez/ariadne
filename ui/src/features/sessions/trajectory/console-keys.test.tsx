// @vitest-environment jsdom

/**
 * The terminal keys of the turn console (sessions-terminals-and-logs,
 * "Two zones of the screen", "Enter in the input zone", "Cursor keys of the
 * transcript", "Wheel scroll of the transcript", "Content of the input zone",
 * "Keys hint of row 1", "Keys overlay"), in the form the browser gives them (desktop-app,
 * "Two key zones of the console", "Cursor of the transcript", "Raw view key", "Up
 * and Down in the input", "Key that opens the key overlay"): the two
 * zones, the cursor over the items of the transcript, the prompt history of
 * the input, and the `?` overlay.
 */

import { act, fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, beforeEach, expect, it, vi } from "vitest"

import type { TrajectorySnapshotDto } from "@/api"
import { latestSource, stubEventSource } from "@/test/event-source"
import { daemonFetch, renderScreen } from "@/test/harness"
import {
  aMessageStep,
  anId,
  aPermissionStep,
  aSnapshot,
  aToolStep,
  aTurn,
  text,
} from "@/test/trajectory"

import { consoleViewKey, updateViewState } from "../console/console-view-state"
import { TrajectoryConsole } from "./trajectory-console"

const SESSION_ID = "01JSESSKEYS000000000000001"

const posts: { path: string; body: string }[] = []

beforeEach(() => {
  updateViewState(consoleViewKey("local", "http://127.0.0.1:7676", SESSION_ID), {
    draft: "",
    failed: [],
    scrollTop: 0,
    following: true,
    oldest: undefined,
    anchor: undefined,
    blockFolds: {},
    rowFolds: {},
    runReads: {},
    answering: null,
    permissions: {},
  })
  stubEventSource()
  posts.length = 0
  daemonFetch.mockImplementation(async (input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(input, init)
    const url = new URL(request.url)
    if (request.method === "POST") {
      posts.push({ path: url.pathname, body: await request.text() })
      return new Response(null, { status: 204 })
    }
    if (url.pathname.endsWith("/questions")) return Response.json([])
    return new Response(null, { status: 204 })
  })
})

afterEach(() => {
  vi.restoreAllMocks()
})

function renderConsole(snapshot: TrajectorySnapshotDto, status: "running" | "idle" = "idle") {
  const view = renderScreen(
    <TrajectoryConsole host="local" sessionId={SESSION_ID} status={status} />,
  )
  const source = latestSource()
  act(() => {
    source.succeed()
    source.emit("snapshot", snapshot)
  })
  return { ...view, source }
}

const transcript = () => screen.getByRole("log", { name: "Console transcript" })
const input = () => screen.getByRole("textbox", { name: "Message the agent" })
const cursorKey = () => transcript().querySelector("[data-cursor]")?.getAttribute("data-item")

/** Two turns: a prompt and a message each, and a closed run in the second. */
function aConversation() {
  const first = aTurn({
    prompt: { id: anId(), brief: null, content: text("First prompt"), source: "console" },
    answer: [],
  })
  const reply = aMessageStep(first.id, { content: text("First reply") })
  const second = aTurn({
    prompt: { id: anId(), brief: null, content: text("Second prompt"), source: "console" },
    answer: [],
  })
  const tool = aToolStep(second.id, { title: "Read file", kind: "read", status: "completed" })
  const last = aMessageStep(second.id, { content: text("Second reply") })
  return {
    first: { ...first, steps: [reply] },
    second: { ...second, steps: [tool, last] },
    tool,
    reply,
    last,
  }
}

it("gives the keys to the transcript on Escape from an idle empty input, and back on Escape", async () => {
  const { first, second } = aConversation()
  renderConsole(aSnapshot([first, second]))
  const user = userEvent.setup({ delay: null })

  input().focus()
  await user.keyboard("{Escape}")
  expect(document.activeElement).toBe(transcript())

  await user.keyboard("{Escape}")
  expect(document.activeElement).toBe(input())
})

it("leaves Tab to the browser: the transcript is one tab stop and Tab never moves between zones itself", async () => {
  const { first, second } = aConversation()
  renderConsole(aSnapshot([first, second]))

  expect(transcript().tabIndex).toBe(0)
  input().focus()
  const tab = new KeyboardEvent("keydown", { key: "Tab", bubbles: true, cancelable: true })
  input().dispatchEvent(tab)
  expect(tab.defaultPrevented).toBe(false)
})

it("moves the cursor through the items with Down, Up, j and k, from the newest item the keys come with", async () => {
  const { first, second, reply, last } = aConversation()
  renderConsole(aSnapshot([first, second]))
  const user = userEvent.setup({ delay: null })
  act(() => transcript().focus())

  // The keys come to the transcript with the cursor on its newest item.
  expect(cursorKey()).toBe(`message:${last.id}`)
  await user.keyboard("{ArrowUp}")
  expect(cursorKey()).toBe(`run:${second.steps[0]?.id}`)
  await user.keyboard("{ArrowDown}")
  expect(cursorKey()).toBe(`message:${last.id}`)
  await user.keyboard("k")
  expect(cursorKey()).toBe(`run:${second.steps[0]?.id}`)
  await user.keyboard("{ArrowUp}")
  expect(cursorKey()).toBe(`prompt:${second.id}`)
  await user.keyboard("j")
  expect(cursorKey()).toBe(`run:${second.steps[0]?.id}`)
  await user.keyboard("{Home}")
  expect(cursorKey()).toBe(`prompt:${first.id}`)
  await user.keyboard("{ArrowDown}")
  expect(cursorKey()).toBe(`message:${reply.id}`)
  await user.keyboard("{End}")
  expect(cursorKey()).toBe(`message:${last.id}`)
})

it("opens the item at the cursor with Enter and Right, and closes it with Left", async () => {
  const { first, second, tool } = aConversation()
  renderConsole(aSnapshot([first, second]))
  const user = userEvent.setup({ delay: null })
  transcript().focus()
  await user.keyboard("{End}{ArrowUp}")
  const run = transcript().querySelector(`[data-item="run:${tool.id}"]`)
  const head = within(run as HTMLElement).getAllByRole("button")[0] as HTMLElement
  expect(head.getAttribute("aria-expanded")).toBe("false")

  await user.keyboard("{Enter}")
  expect(head.getAttribute("aria-expanded")).toBe("true")
  await user.keyboard("{ArrowLeft}")
  expect(head.getAttribute("aria-expanded")).toBe("false")
  await user.keyboard("{ArrowRight}")
  expect(head.getAttribute("aria-expanded")).toBe("true")
})

it("copies the text of the message at the cursor with y", async () => {
  const { first, second } = aConversation()
  renderConsole(aSnapshot([first, second]))
  const user = userEvent.setup({ delay: null })
  const write = vi.fn(async () => undefined)
  vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText: write } })
  transcript().focus()
  await user.keyboard("{End}")

  await user.keyboard("y")

  await waitFor(() => expect(write).toHaveBeenCalledWith("Second reply"))
})

it("shows the raw view of the call at the cursor with r", async () => {
  const { first, second, tool } = aConversation()
  renderConsole(aSnapshot([first, second]))
  const user = userEvent.setup({ delay: null })
  transcript().focus()
  await user.keyboard("{End}{ArrowUp}{Enter}")
  const run = transcript().querySelector(`[data-item="run:${tool.id}"]`) as HTMLElement
  // The run's call is drawn as a step item under the handle.
  await waitFor(() => expect(run.querySelector(`[data-item="step:${tool.id}"]`)).not.toBeNull())
  await user.keyboard("{ArrowDown}")
  expect(cursorKey()).toBe(`step:${tool.id}`)

  await user.keyboard("r")

  await waitFor(() =>
    expect(
      within(transcript()).getByRole("button", { name: "Raw" }).getAttribute("aria-pressed"),
    ).toBe("true"),
  )
})

it("sends a typed character in the transcript zone to the input", async () => {
  const { first, second } = aConversation()
  renderConsole(aSnapshot([first, second]))
  const user = userEvent.setup({ delay: null })
  transcript().focus()

  await user.keyboard("x")

  expect(document.activeElement).toBe(input())
  expect((input() as HTMLTextAreaElement).value).toBe("x")
})

it("walks the prompt history with Up and Down once the caret is on the first or the last row, and brings the draft back", async () => {
  const { first, second } = aConversation()
  renderConsole(aSnapshot([first, second]))
  const user = userEvent.setup({ delay: null })
  input().focus()
  await user.keyboard("draft one{Shift>}{Enter}{/Shift}draft two")
  const box = input() as HTMLTextAreaElement
  expect(box.value).toBe("draft one\ndraft two")

  // On the last row, Up moves through the rows first: the browser moves the caret.
  await user.keyboard("{ArrowUp}")
  expect(box.value).toBe("draft one\ndraft two")
  box.setSelectionRange(3, 3)
  // On the first row, Up goes to the newest prompt, then to the one before.
  await user.keyboard("{ArrowUp}")
  expect(box.value).toBe("Second prompt")
  await user.keyboard("{ArrowUp}")
  expect(box.value).toBe("First prompt")
  await user.keyboard("{ArrowDown}")
  expect(box.value).toBe("Second prompt")
  await user.keyboard("{ArrowDown}")
  expect(box.value).toBe("draft one\ndraft two")
})

it("opens the key overlay with ? from the transcript zone and from an empty input, and types it into a box with text", async () => {
  const { first, second } = aConversation()
  renderConsole(aSnapshot([first, second]))
  const user = userEvent.setup({ delay: null })
  const heading = (name: string) => screen.queryByRole("heading", { name })

  input().focus()
  await user.keyboard("a?")
  expect((input() as HTMLTextAreaElement).value).toBe("a?")
  expect(heading("Transcript")).toBeNull()
  await user.keyboard("{Backspace}{Backspace}")

  await user.keyboard("?")
  const dialog = await screen.findByRole("dialog", { name: "Console keys" })
  for (const zone of ["Input", "Permission", "Question", "Transcript", "Everywhere"])
    expect(within(dialog).getByRole("heading", { name: zone })).toBeTruthy()
  await user.keyboard("{Escape}")
  await waitFor(() => expect(screen.queryByRole("dialog", { name: "Console keys" })).toBeNull())

  transcript().focus()
  await user.keyboard("?")
  expect(await screen.findByRole("dialog", { name: "Console keys" })).toBeTruthy()
})

it("closes the key overlay on an Escape that reaches the console before the overlay takes focus", async () => {
  const { first, second } = aConversation()
  renderConsole(aSnapshot([first, second]))
  const box = input()

  fireEvent.click(screen.getByRole("button", { name: "? keys" }))
  await screen.findByRole("dialog", { name: "Console keys" })
  // The overlay moves focus in a later frame; an Escape before then has the input as its target.
  fireEvent.keyDown(box, { key: "Escape" })

  await waitFor(() => expect(screen.queryByRole("dialog", { name: "Console keys" })).toBeNull())
})

it("keeps the expanded console open on Escape from its empty input, and gives the keys to the transcript", async () => {
  const { first, second } = aConversation()
  renderConsole(aSnapshot([first, second]))

  fireEvent.click(screen.getByRole("button", { name: "Expand the console" }))
  await screen.findByRole("dialog", { name: "Session console" })
  const box = input()
  box.focus()
  fireEvent.keyDown(box, { key: "Escape" })

  expect(screen.getByRole("dialog", { name: "Session console" })).toBeTruthy()
  await waitFor(() => expect(document.activeElement).toBe(transcript()))
})

it("shows `? keys` in status row 1 and opens the overlay on a click", async () => {
  const { first, second } = aConversation()
  renderConsole(aSnapshot([first, second]))

  fireEvent.click(screen.getByRole("button", { name: "? keys" }))

  expect(await screen.findByRole("dialog", { name: "Console keys" })).toBeTruthy()
})

it("opens an image at full size and closes it with Escape", async () => {
  const turn = aTurn({ answer: [{ type: "image", uri: "https://example.com/image.png" }] })
  renderConsole(aSnapshot([turn]))
  const user = userEvent.setup({ delay: null })
  await user.click(screen.getByRole("button", { name: /open image/i }))
  expect(screen.getByRole("dialog", { name: "Full-size image" })).toBeTruthy()
  await user.keyboard("{Escape}")
  await waitFor(() => expect(screen.queryByRole("dialog", { name: "Full-size image" })).toBeNull())
})

it("makes the request the cursor lands on live, and the input's keys then answer nothing while two wait", async () => {
  const user = userEvent.setup({ delay: null })
  const turn = aTurn({ state: "running", ended_at: null, answer: [] })
  const older = aPermissionStep(turn.id)
  const newer = aPermissionStep(turn.id)
  const callOf = (permission: typeof older) =>
    aToolStep(turn.id, {
      status: "pending",
      ended_at: null,
      tool_call_id: permission.tool_call_id,
    })
  // A turn's attention lists the newest first.
  renderConsole(
    aSnapshot([{ ...turn, steps: [callOf(older), callOf(newer)], attention: [newer, older] }]),
    "running",
  )
  // The calls are in the fold of their closed run: the reader opens it.
  fireEvent.click(transcript().querySelector("[data-run-handle]") as Element)
  const block = (step: { id: string }) =>
    transcript().querySelector(`[data-item="permission:${step.id}"]`) as HTMLElement
  // The oldest pending permission is live by default.
  expect(block(older).hasAttribute("data-live")).toBe(true)

  transcript().focus()
  await user.keyboard("{End}")
  for (let step = 0; step < 6 && !cursorKey()?.endsWith(newer.id); step += 1)
    await user.keyboard("{ArrowUp}")
  expect(cursorKey()).toBe(`permission:${newer.id}`)
  expect(block(newer).hasAttribute("data-live")).toBe(true)
  expect(block(older).hasAttribute("data-live")).toBe(false)

  // Two permissions wait: a key of the input answers neither (sessions-terminals-and-logs,
  // "Enter with two pending permissions").
  await user.keyboard("{Escape}")
  expect(document.activeElement).toBe(input())
  await user.keyboard("1{Enter}")
  expect(posts.filter((one) => one.path.endsWith("/console/input"))).toEqual([])
})

it("sends no prompt on an Enter that ends a text composition", async () => {
  const user = userEvent.setup({ delay: null })
  renderConsole(aSnapshot([aTurn()]))
  await user.click(input())
  await user.keyboard("こんにちは")
  fireEvent.keyDown(input(), { key: "Enter", isComposing: true })
  fireEvent.keyDown(input(), { key: "Enter", keyCode: 229 })
  expect(posts.filter((one) => one.path.endsWith("/console/input"))).toEqual([])
  expect((input() as HTMLTextAreaElement).value).toBe("こんにちは")
})

it("makes the request live that the cursor goes to on End when the transcript takes the keys", async () => {
  const turn = aTurn({ state: "running", ended_at: null, answer: [] })
  const older = aPermissionStep(turn.id)
  const newer = aPermissionStep(turn.id)
  const callOf = (permission: typeof older) =>
    aToolStep(turn.id, { status: "pending", ended_at: null, tool_call_id: permission.tool_call_id })
  // A turn's attention lists the newest first.
  renderConsole(
    aSnapshot([{ ...turn, steps: [callOf(older), callOf(newer)], attention: [newer, older] }]),
    "running",
  )
  // The calls are in the fold of their closed run: the reader opens it.
  fireEvent.click(transcript().querySelector("[data-run-handle]") as Element)
  const block = (step: { id: string }) =>
    transcript().querySelector(`[data-item="permission:${step.id}"]`) as HTMLElement
  expect(block(older).hasAttribute("data-live")).toBe(true)

  // The keys come to the transcript, and End goes to its newest item, the newer request.
  act(() => transcript().focus())
  fireEvent.keyDown(transcript(), { key: "End" })
  expect(cursorKey()).toBe(`permission:${newer.id}`)
  expect(block(newer).hasAttribute("data-live")).toBe(true)
  expect(block(older).hasAttribute("data-live")).toBe(false)
})
