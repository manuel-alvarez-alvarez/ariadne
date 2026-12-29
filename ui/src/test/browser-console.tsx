/**
 * The turn console in a real browser, at a fixed size, for the tests that
 * measure its layout (`*.browser.test.tsx`). The daemon is the `fetch` stub of
 * `browser-setup.ts` and the `EventSource` stand-in of `event-source.ts`: a test
 * fills the replies below and emits the trajectory on the stream.
 */

import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { act, render, screen } from "@testing-library/react"
import { useState } from "react"
import { MemoryRouter } from "react-router-dom"
import { expect } from "vitest"
import { commands, userEvent } from "vitest/browser"
import type { QuestionDto, StepDto, TrajectorySnapshotDto, TurnDto } from "@/api"
import { DockedPane, PaneBody, PaneHeader, PaneTitle } from "@/components/ui/docked-pane"
import { TooltipProvider } from "@/components/ui/tooltip"
import { consoleViewKey, updateViewState } from "@/features/sessions/console/console-view-state"
import { SessionDetailView } from "@/features/sessions/session-detail-view"
import { TrajectoryConsole } from "@/features/sessions/trajectory/trajectory-console"

import { daemonFetch } from "./browser-setup"
import { latestSource, stubEventSource } from "./event-source"
import { aSession, aTokenUsage } from "./fixtures"
import { anId, anUpdate, aSnapshot, aSubagentStep, aToolStep, aTurn, text } from "./trajectory"

const DAEMON = "http://127.0.0.1:7676"

/** One step of real mouse input, at a point in CSS pixels of the test's window. */
type PointerStep = { type: "move" | "down" | "up"; x: number; y: number }

declare module "vitest/internal/browser" {
  interface BrowserCommands {
    /** Real mouse input by the driver (`vitest.browser.config.ts`). */
    pointer: (steps: PointerStep[]) => Promise<void>
    /** Real touch input by the driver, in Chromium alone. */
    touch: (steps: { type: "start" | "move" | "end"; x: number; y: number }[]) => Promise<void>
  }
}

export const SESSION_ID = "01JSESSBROWSER000000000001"
/** A second session the same console can show. */
export const OTHER_SESSION_ID = "01JSESSBROWSER000000000002"

/** What the stub daemon answers, filled by a test before it acts. */
export type Replies = {
  /** The typed detail of a tool call step, by step id. */
  details: Record<string, unknown>
  /** The whole answer of a step's detail route, by step id, where a test reads each call. */
  items: Record<string, (raw: boolean) => Response | Promise<Response>>
  /** The pages of older turns, in the order the console asks for them. */
  older: TrajectorySnapshotDto[]
  /** The steps of a turn, by turn id: one page holds them all. */
  steps: Record<string, StepDto[]>
  /** A reply the test holds back, by path end, a post too: it answers when the test resolves it. */
  held: Record<string, Promise<void>>
  /** The trajectory of a subagent's lane, by subagent id. */
  lanes: Record<string, TrajectorySnapshotDto>
  /** Each post the console made, with its path and its body. */
  posts: { path: string; body: unknown }[]
  /** The paths that `GET /console/files` lists. */
  files: string[]
  /** The open questions that `GET /questions` lists. */
  questions: QuestionDto[]
}

export function stubDaemon(): Replies {
  const replies: Replies = {
    details: {},
    items: {},
    older: [],
    steps: {},
    held: {},
    lanes: {},
    posts: [],
    files: [],
    questions: [],
  }
  stubEventSource()
  daemonFetch.mockImplementation(async (input: RequestInfo | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(input, init)
    const url = new URL(request.url)
    const path = url.pathname.replace(/^\/v1\/sessions\/[^/]+/, "")
    const hold = async () => {
      for (const [end, wait] of Object.entries(replies.held)) if (path.endsWith(end)) await wait
    }
    if (request.method === "POST") {
      const body = await request.text()
      replies.posts.push({ path, body: body ? JSON.parse(body) : null })
      await hold()
      return new Response(null, { status: 204 })
    }
    await hold()
    const item = path.match(/^\/trajectory\/items\/([^/]+)$/)?.[1]
    const answer = item ? replies.items[item] : undefined
    if (answer) return answer(url.searchParams.get("raw") === "true")
    if (item) {
      const detail = replies.details[item]
      if (!detail) return new Response(null, { status: 404 })
      return Response.json({
        id: item,
        tool_call_id: "call",
        title: "call",
        status: "completed",
        detail_rev: 1,
        detail,
      })
    }
    const turn = path.match(/^\/trajectory\/turns\/([^/]+)\/steps$/)?.[1]
    if (turn) return Response.json({ steps: replies.steps[turn] ?? [], earlier_steps: 0 })
    const lane = url.searchParams.get("subagent")
    if (path === "/trajectory" && lane) {
      const snapshot = replies.lanes[lane]
      return snapshot ? Response.json(snapshot) : new Response(null, { status: 404 })
    }
    if (path === "/trajectory") {
      const page = replies.older.shift()
      return page ? Response.json(page) : new Response(null, { status: 404 })
    }
    if (path === "/console/files") return Response.json({ paths: replies.files })
    if (path === "/questions") return Response.json(replies.questions)
    return new Response(null, { status: 204 })
  })
  return replies
}

/** The box the console fills, as a session panel gives it. */
const BOX = { width: 560, height: 480 }

/** The switches of the frame: one unmounts the console, as a change of tab does, one picks its session. */
let frame: { show: (shown: boolean) => void; pick: (sessionId: string) => void } = {
  show: () => {},
  pick: () => {},
}

function Frame({ status }: { status: "running" | "idle" }) {
  const [shown, show] = useState(true)
  const [sessionId, pick] = useState(SESSION_ID)
  frame = { show, pick }
  return (
    <div style={{ width: BOX.width, height: BOX.height, display: "flex" }}>
      {shown ? (
        <TrajectoryConsole
          host="local"
          sessionId={sessionId}
          status={status}
          className="h-full w-full"
        />
      ) : null}
    </div>
  )
}

/** The kept-view key of the console of the browser tests' session. */
export function consoleKey(sessionId = SESSION_ID): string {
  return consoleViewKey("local", DAEMON, sessionId)
}

/** Mount the console, open its stream and send `snapshot` on it. */
export function mountConsole(snapshot: TrajectorySnapshotDto, status: "running" | "idle" = "idle") {
  // The kept views live in memory for the whole file: each test starts on none.
  for (const id of [SESSION_ID, OTHER_SESSION_ID])
    updateViewState(consoleViewKey("local", DAEMON, id), {
      draft: "",
      failed: [],
      scrollTop: 0,
      following: true,
      newOutput: false,
      oldest: undefined,
      anchor: undefined,
      blockFolds: {},
      rowFolds: {},
      runReads: {},
      turnEarlier: {},
    })
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false, gcTime: 0 }, mutations: { retry: false } },
  })
  render(
    <QueryClientProvider client={queryClient}>
      <TooltipProvider delay={0}>
        <MemoryRouter>
          <Frame status={status} />
        </MemoryRouter>
      </TooltipProvider>
    </QueryClientProvider>,
  )
  return open(snapshot)
}

/**
 * Mount the console in the real height chain of the session panel: the
 * docked pane, its body, the session view, its tabs and the console. The
 * window is the viewport of the browser tests.
 */
export function mountDocked(snapshot: TrajectorySnapshotDto, status: "running" | "idle" = "idle") {
  updateViewState(consoleViewKey("local", DAEMON, SESSION_ID), {
    draft: "",
    failed: [],
    scrollTop: 0,
    following: true,
    newOutput: false,
    oldest: undefined,
    anchor: undefined,
    blockFolds: {},
    rowFolds: {},
    runReads: {},
    turnEarlier: {},
  })
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false, gcTime: 0 }, mutations: { retry: false } },
  })
  const session = aSession({ id: SESSION_ID, status, goal_id: null, task_id: null })
  render(
    <QueryClientProvider client={queryClient}>
      <TooltipProvider delay={0}>
        <MemoryRouter initialEntries={[`/sessions?session=${SESSION_ID}`]}>
          <DockedPane onClose={() => {}}>
            <PaneHeader>
              <PaneTitle>Session</PaneTitle>
            </PaneHeader>
            <PaneBody>
              <SessionDetailView host="local" session={session} />
            </PaneBody>
          </DockedPane>
        </MemoryRouter>
      </TooltipProvider>
    </QueryClientProvider>,
  )
  return open(snapshot)
}

/** Unmount the console and mount it again with the stream's new snapshot. */
export function mountAgain(snapshot: TrajectorySnapshotDto) {
  act(() => frame.show(false))
  act(() => frame.show(true))
  return open(snapshot)
}

/** Show another session in the same console, and send `snapshot` on its stream. */
export function showSession(sessionId: string, snapshot: TrajectorySnapshotDto) {
  act(() => frame.pick(sessionId))
  return open(snapshot)
}

/** Open the newest stream, as the daemon accepts it, and send `snapshot` on it. */
export function open(snapshot: TrajectorySnapshotDto) {
  const source = latestSource()
  act(() => {
    source.succeed()
    source.emit("snapshot", snapshot)
  })
  return source
}

export function transcript(): HTMLElement {
  return screen.getByRole("log", { name: "Console transcript" })
}

/** The bodies the console posted to a path that ends with `end`. */
export function posted(replies: Replies, end: string): unknown[] {
  return replies.posts.filter((one) => one.path.endsWith(end)).map((one) => one.body)
}

/** The top of `element`, in CSS pixels from the top of the transcript box. */
export function offset(element: Element): number {
  return element.getBoundingClientRect().top - transcript().getBoundingClientRect().top
}

/** The distance from the end of the transcript box, in CSS pixels. */
export function fromEnd(): number {
  const box = transcript()
  return box.scrollHeight - box.clientHeight - box.scrollTop
}

/** Wait for the browser to draw `count` frames: the layout settles, and the observers report. */
export async function frames(count = 3): Promise<void> {
  for (let index = 0; index < count; index += 1)
    await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()))
}

/** A reply the test answers by hand: `release` lets it through. */
export function holdBack(): { wait: Promise<void>; release: () => void } {
  let release = () => {}
  const wait = new Promise<void>((resolve) => {
    release = resolve
  })
  return { wait, release }
}

/** `count` numbered lines of text. */
export const lines = (count: number, word = "line") =>
  Array.from({ length: count }, (_, index) => `${word} ${index + 1}`).join("\n")

/** Turns that fill the box: each is taller than a third of it. */
export function filler(count = 6, from = 1): TurnDto[] {
  return Array.from({ length: count }, (_, index) =>
    aTurn({ answer: text(`Answer ${from + index}\n\n${lines(4, "detail")}`) }),
  )
}

/** A run segment of `steps` ended steps, from `first`. */
export function aRun(
  first: StepDto,
  steps = 1,
): Extract<TurnDto["segments"][number], { type: "run" }> {
  return {
    type: "run",
    id: first.id,
    before: null,
    steps,
    completed: steps,
    failed: 0,
    cancelled: 0,
    interrupted: 0,
    running: 0,
    messages: 0,
    questions: 0,
    started_at: "2026-11-14T10:00:00Z",
    ended_at: "2026-11-14T10:00:17Z",
  }
}

/** The article of a turn. */
export function article(turn: TurnDto): HTMLElement {
  const found = transcript().querySelector<HTMLElement>(`[data-turn-id="${turn.id}"]`)
  if (!found) throw new Error(`turn ${turn.id} is not drawn`)
  return found
}

/** The row of a step. */
export function row(step: StepDto): HTMLElement {
  const found = transcript().querySelector<HTMLElement>(`button[data-step-id="${step.id}"]`)
  if (!found) throw new Error(`step ${step.id} has no row`)
  return found
}

/** A named section of an open step detail. */
export function section(step: StepDto, name: string): HTMLElement {
  const found = transcript().querySelector<HTMLElement>(
    `[data-step-detail="${step.id}"] [data-section="${name}"]`,
  )
  if (!found) throw new Error(`step ${step.id} has no section ${name}`)
  return found
}

/** The Jump to latest button, while it shows. */
export function jump() {
  return screen.queryByRole("button", { name: /Jump to latest/ })
}

/** The turn whose article crosses the top edge of the box, and its offset. */
export function turnAtTop(turns: TurnDto[]): { turn: TurnDto; at: number } {
  const top = transcript().getBoundingClientRect().top
  for (const turn of turns) {
    const box = article(turn).getBoundingClientRect()
    if (box.bottom > top) return { turn, at: box.top - top }
  }
  throw new Error("no turn crosses the top edge")
}

/**
 * The same place on the screen: WebKit keeps a whole-pixel scroll offset
 * under rows laid out in fractions of a pixel, so a place can round by 1 px.
 */
export function expectNear(actual: number, expected: number) {
  expect(Math.abs(actual - expected)).toBeLessThanOrEqual(1)
}

/** Real mouse input, by the driver. */
export function pointer(steps: PointerStep[]): Promise<void> {
  return commands.pointer(steps)
}

/** The reader clicks the mouse at a point of the window: what is drawn on top there takes it. */
export async function clickAt(x: number, y: number) {
  await pointer([
    { type: "move", x, y },
    { type: "down", x, y },
    { type: "up", x, y },
  ])
}

/** The reader clicks the middle of `element` with the mouse. */
export async function clickOn(element: Element) {
  const at = element.getBoundingClientRect()
  await clickAt(at.left + at.width / 2, at.top + at.height / 2)
}

/**
 * The reader drags the scroll bar of `box` to `top`, with a real press and a
 * real release of the mouse on the right edge of the box. The headless
 * browsers draw no scroll bar, so the test moves the box between the two.
 * Only the reader's input moves a view that follows away from the end, so a
 * bare write of the offset is the box's own move.
 */
export async function dragScrollBar(box: HTMLElement, top: number) {
  const edge = box.getBoundingClientRect()
  const x = edge.right - 3
  const y = edge.top + edge.height / 2
  await pointer([
    { type: "move", x, y },
    { type: "down", x, y },
  ])
  box.scrollTop = top
  await frames(1)
  await pointer([{ type: "up", x, y }])
}

/** The reader drags the scroll bar until `element` shows at the top of the transcript. */
export async function scrollToShow(element: Element) {
  await dragScrollBar(transcript(), transcript().scrollTop + offset(element))
  await frames()
}

/** The reader scrolls the box by `by` CSS pixels, by its scroll bar. */
export async function scrollBy(by: number) {
  await dragScrollBar(transcript(), transcript().scrollTop + by)
  await frames()
}

/**
 * The reader puts a finger on the middle of `box` and moves it down by `by`
 * CSS pixels before lifting it: the browser scrolls the box up natively. In
 * Chromium alone, as the driver gives touch there.
 */
export async function touchDrag(box: Element, by: number) {
  const at = box.getBoundingClientRect()
  const x = at.left + at.width / 2
  const y = at.top + at.height / 3
  const steps = 10
  await commands.touch([
    { type: "start", x, y },
    ...Array.from({ length: steps }, (_, step) => ({
      type: "move" as const,
      x,
      y: y + ((step + 1) * by) / steps,
    })),
    { type: "end", x, y: y + by },
  ])
}

/** The reader taps `element` near its top left, with no move: in Chromium alone. */
export async function touchTap(element: Element) {
  const at = element.getBoundingClientRect()
  const x = at.left + 2
  const y = at.top + Math.min(8, at.height / 2)
  await commands.touch([
    { type: "start", x, y },
    { type: "end", x, y },
  ])
}

/**
 * The reader presses the mouse on `element`, near its top left, and drags it
 * `by` CSS pixels to the right before the release: over text, a selection.
 */
export async function dragOver(element: Element, by: number) {
  const at = element.getBoundingClientRect()
  const x = at.left + 2
  const y = at.top + Math.min(8, at.height / 2)
  await pointer([
    { type: "move", x, y },
    { type: "down", x, y },
    { type: "move", x: x + by, y },
    { type: "up", x: x + by, y },
  ])
}

let rev = 1

/** The stream sends the ops of one new revision, and the test does not wait for a frame. */
export function streamNow(ops: Parameters<typeof anUpdate>[1]) {
  rev += 1
  act(() => latestSource().emit("update", anUpdate(rev, ops)))
}

/** The stream sends the ops of one new revision. */
export async function stream(ops: Parameters<typeof anUpdate>[1]) {
  streamNow(ops)
  await frames()
}

/** The stream adds one tool call step to `turn`. */
export function streamStep(turn: TurnDto) {
  return stream([{ op: "item_upsert", step: aToolStep(turn.id) }])
}

/**
 * The agent writes output into `turn` on each drawn frame, one paragraph of
 * its answer at a time, until the returned stop is called.
 */
export function streamEachFrame(turn: TurnDto): () => void {
  let on = true
  let paragraphs = 0
  const tick = () => {
    if (!on) return
    paragraphs += 1
    rev += 1
    const answer = text(
      Array.from({ length: paragraphs }, (_, at) => `Part ${at + 1}`).join("\n\n"),
    )
    act(() =>
      latestSource().emit(
        "update",
        anUpdate(rev, [{ op: "turn_upsert", turn: { ...turn, answer } }]),
      ),
    )
    requestAnimationFrame(tick)
  }
  requestAnimationFrame(tick)
  return () => {
    on = false
  }
}

/**
 * The scroll offset of the transcript box on each drawn frame from the first
 * frame after the reader's first wheel turn or key, until the returned stop
 * is called; the stop gives the offsets. Before that input, a view that
 * follows moves with the output.
 */
export function watchScroll(): () => number[] {
  const box = transcript()
  const seen: number[] = []
  let input = false
  const onInput = () => {
    input = true
  }
  box.addEventListener("wheel", onInput, { capture: true, passive: true })
  box.addEventListener("keydown", onInput, { capture: true })
  let on = true
  const tick = () => {
    if (!on) return
    if (input) seen.push(box.scrollTop)
    requestAnimationFrame(tick)
  }
  requestAnimationFrame(tick)
  return () => {
    on = false
    box.removeEventListener("wheel", onInput, { capture: true })
    box.removeEventListener("keydown", onInput, { capture: true })
    return seen
  }
}

/** How far the view moved from the first offset to the last one. */
export function moved(offsets: number[]): number {
  return (offsets.at(-1) ?? 0) - (offsets[0] ?? 0)
}

/**
 * The reader turns the wheel over the transcript `times` times, by `by` CSS
 * pixels each. It returns once the offset has rested for `rest` frames.
 */
export async function turnWheel(by: number, times: number, rest = 5) {
  await userEvent.wheel(transcript(), { delta: { y: by }, times })
  await frames(2)
  // WebKit applies a wheel turn some frames late on a slow runner: wait until the offset rests.
  let rested = 0
  let last = transcript().scrollTop
  for (let frame = 0; frame < 90 && rested < rest; frame += 1) {
    await frames(1)
    const now = transcript().scrollTop
    rested = now === last ? rested + 1 : 0
    last = now
  }
}

/**
 * The largest move of the view against the direction `up` from one frame to
 * the next: zero where the view moved only the reader's way, or stood.
 */
export function largestMoveBack(offsets: number[], up: boolean): number {
  let back = 0
  for (let at = 1; at < offsets.length; at += 1) {
    const move = (offsets[at] as number) - (offsets[at - 1] as number)
    back = Math.max(back, up ? move : -move)
  }
  return back
}

/** A running session: turns that fill the box, and the running turn at the end. */
export async function runningSession() {
  stubDaemon()
  const earlier = filler()
  const running = aTurn({ state: "running", ended_at: null, answer: [] })
  mountConsole(aSnapshot([...earlier, running]), "running")
  await frames()
  return { earlier, running }
}

// ── The whole console: its regions, its plan line and its subagents ──────

type Plan = TrajectorySnapshotDto["plans"][number]

export function aPlan(turnId: string, count: number): Plan {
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
export function fullSession(planEntries = 3) {
  const turns = filler(6)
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
    usage: aTokenUsage({
      input_tokens: 1_200_000,
      cached_input_tokens: 1_069_200,
      output_tokens: 45_000,
    }),
  }
  return { snapshot, first, second }
}

export function consoleRoot(): HTMLElement {
  return document.querySelector<HTMLElement>("[data-console]") as HTMLElement
}

/** The plan line above the input: the plan outside the transcript. */
export function planLine(): HTMLElement {
  const found = screen
    .getAllByRole("region", { name: "Plan" })
    .find((one) => !transcript().contains(one))
  if (!found) throw new Error("no plan line")
  return found
}

/** Each element of the console that scrolls: content taller than its box that it lets scroll. */
export function scrollers(): Element[] {
  const root = consoleRoot()
  return [root, ...root.querySelectorAll("*")].filter((element) => {
    const overflow = getComputedStyle(element).overflowY
    return /auto|scroll/.test(overflow) && element.scrollHeight > element.clientHeight + 1
  })
}
