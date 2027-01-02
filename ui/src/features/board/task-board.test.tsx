// @vitest-environment jsdom
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { toast } from "sonner"
import { afterEach, beforeEach, expect, it, vi } from "vitest"

import type { AttentionListDto, SessionDto, TaskDto, TokenUsage, WorkflowStepDto } from "@/api"
import { dispatchDomainEvent } from "@/events/dispatch"
import {
  aFanOutStep,
  aParallelStep,
  aSession,
  aSessionPage,
  aStep,
  aTask,
  aTaskPage,
  aTaskRow,
  aTokenUsage,
  aWorkflow,
} from "@/test/fixtures"
import { daemonFetch, errorResponse, jsonResponse, renderScreen } from "@/test/harness"
import { BOX as BOX_HOST, forgetHosts, LOCAL, stubHosts } from "@/test/hosts"
import { ACTIVE_FILTER, type StatusFilter } from "./filters"
import { TaskBoard } from "./task-board"

/** The daemon id of `local` here, and of the other host `box`. */
const LOCAL_ID = "local-daemon"
const BOX_ID = "box-daemon"
const protocol = (daemon_id: string) => ({ protocol: "remote-tasks-v1", daemon_id })

afterEach(() => {
  forgetHosts()
  vi.restoreAllMocks()
})
beforeEach(() => localStorage.clear())

const EMPTY_DAEMON = {
  "/v1/attention": { items: [], complete: true },
  "/v1/sessions": aSessionPage([]),
}

/** The daemon of one host: these tasks, sessions and attention items, nothing else. */
function stubDaemon(
  tasks: (TaskDto & { last_activity_at?: string })[],
  sessions: SessionDto[] = [],
  attention: AttentionListDto = { items: [], complete: true },
) {
  daemonFetch.mockImplementation((input: Request | string | URL) => {
    const url = new URL(
      typeof input === "string" ? input : input instanceof URL ? input : input.url,
    )
    if (url.pathname === "/v1/tasks") {
      const page = aTaskPage(tasks)
      return Promise.resolve(
        jsonResponse({
          ...page,
          tasks: page.tasks.map((row) => ({
            ...row,
            last_activity_at: tasks.find(({ id }) => id === row.id)?.last_activity_at,
          })),
        }),
      )
    }
    const whole = tasks.find((task) => url.pathname === `/v1/tasks/${task.id}`)
    if (whole) return Promise.resolve(jsonResponse(whole))
    if (url.pathname === "/v1/remote-tasks/protocol")
      return Promise.resolve(jsonResponse(protocol(LOCAL_ID)))
    if (url.pathname === "/v1/attention") return Promise.resolve(jsonResponse(attention))
    if (url.pathname === "/v1/sessions")
      return Promise.resolve(jsonResponse(aSessionPage(sessions)))
    return Promise.resolve(jsonResponse([]))
  })
}

function board(props: { statuses?: StatusFilter; showHost?: boolean } = {}) {
  return renderScreen(<TaskBoard hosts={["local"]} {...props} />)
}

/** The title of each task row, top to bottom. */
function rowTitles(): string[] {
  return [...document.querySelectorAll("[data-row-title]")].map((title) => title.textContent ?? "")
}

/** What one column of a row says. */
function cell(line: Element | null, column: string): string | undefined {
  return line?.querySelector(`[data-column=${column}]`)?.textContent ?? undefined
}

/** The row of the task with this title, once the board shows it. */
async function rowOf(title: string): Promise<HTMLElement> {
  return (await screen.findByText(title)).closest("[data-task-row]") as HTMLElement
}

/** The text of the tooltip that a pointer over `node` opens. */
async function tooltipOf(node: Element): Promise<HTMLElement> {
  await userEvent.setup({ delay: null }).hover(node)
  return waitFor(() => {
    const open = document.querySelector<HTMLElement>("[data-slot=tooltip-content]")
    if (!open) throw new Error("no tooltip is open")
    return open
  })
}

/** The classes that would draw a box around an element. */
const BOX = /(^|\s)(border|border-dashed|bg-[\w/-]+|ring|shadow[\w-]*)(\s|$)/

it("draws each task as one row of one list, and counts them", async () => {
  stubDaemon([
    aTask({ id: "one", title: "First", status: "pending" }),
    aTask({ id: "two", title: "Second", status: "in_progress" }),
  ])
  board()

  expect(await screen.findByRole("heading", { name: "Tasks (2)" })).toBeTruthy()
  expect(rowTitles()).toEqual(["Second", "First"])
  // Each task with no parent and no subtask is a group of one row, with no line over it.
  expect(screen.queryByRole("group")).toBeNull()
})

it("makes a row one link to the task panel with one tab stop, its pull request and its menu outside the link", async () => {
  stubDaemon([
    aTask({
      id: "t1",
      title: "With a request",
      status: "failed",
      reason: "boom",
      pr_url: "https://github.com/acme/app/pull/412",
    }),
  ])
  board()

  const title = await screen.findByText("With a request")
  const row = title.closest("[data-task-row]") as HTMLElement
  const links = within(row).getAllByRole("link")
  const own = links.find((link) => link.contains(title))
  // The state icon starts the row, and the title follows it.
  expect(own?.firstElementChild?.firstElementChild?.getAttribute("data-column")).toBe("state")
  expect(own?.getAttribute("href")).toContain("task=t1")
  expect(within(own as HTMLElement).getByRole("img", { name: "Failed" })).toBeTruthy()
  const pr = within(row).getByRole("link", { name: /Pull request #412/ })
  expect(own?.contains(pr)).toBe(false)
  const menu = within(row).getByRole("button", { name: "More task actions" })
  expect(own?.contains(menu)).toBe(false)
  const stops = [...row.querySelectorAll<HTMLElement>("a, button, [tabindex]")].filter(
    (node) => node.tabIndex >= 0,
  )
  expect(stops).toEqual([own])
})

it("draws the board with no frame, and the count as a badge beside the Tasks heading", async () => {
  stubDaemon([
    aTask({ id: "one", title: "First", status: "pending" }),
    aTask({ id: "two", title: "Second", status: "in_progress" }),
  ])
  board()

  const heading = await screen.findByRole("heading", { name: "Tasks (2)" })
  expect(within(heading).getByText("2").dataset.slot).toBe("badge")
  expect(screen.getByRole("region", { name: "Tasks board" }).className).not.toMatch(BOX)
})

it("names the host in each task row", async () => {
  stubHosts({
    local: {
      ...EMPTY_DAEMON,
      "/v1/tasks": aTaskPage([
        aTask({ id: "here", title: "Here", host_daemon_id: LOCAL_ID }),
        aTask({ id: "there", title: "There", host_daemon_id: BOX_ID }),
      ]),
      "/v1/remote-tasks/protocol": protocol(LOCAL_ID),
    },
    box: { ...EMPTY_DAEMON, "/v1/remote-tasks/protocol": protocol(BOX_ID) },
  })
  renderScreen(<TaskBoard hosts={["local"]} showHost />)

  const host = async (title: string) =>
    (await screen.findByText(title))
      .closest("[data-task-row]")
      ?.querySelector("[data-column=host]")
      ?.querySelector("[aria-label]")
      ?.getAttribute("aria-label")
  expect(await host("Here")).toBe("local")
  expect(await host("There")).toBe("box")
})

it("hides terminal tasks under Active", async () => {
  stubDaemon([
    aTask({ id: "one", title: "Waiting", status: "pending" }),
    aTask({ id: "two", title: "Complete", status: "finished" }),
    aTask({ id: "three", title: "Cancelled task", status: "cancelled" }),
  ])
  board({ statuses: ACTIVE_FILTER })

  expect(await screen.findByRole("heading", { name: "Tasks (1)" })).toBeTruthy()
  expect(screen.getByText("Waiting")).toBeTruthy()
  expect(screen.queryByText("Complete")).toBeNull()
  expect(screen.queryByText("Cancelled task")).toBeNull()
})

it("names its columns in one line over the rows, and the host only where a row names one", async () => {
  stubDaemon([
    aTask({ id: "t1", title: "First", host_daemon_id: LOCAL_ID }),
    aTask({ id: "t2", title: "Second", host_daemon_id: LOCAL_ID }),
  ])
  const names = () =>
    [...document.querySelectorAll("[data-board-head]")].map((head) =>
      [...head.children].map((name) => name.textContent),
    )
  board()
  await rowOf("First")
  await waitFor(() =>
    expect(names()).toEqual([["Task", "Workflow", "Tokens", "Cost", "Updated", "PR"]]),
  )
  cleanup()

  board({ showHost: true })
  await rowOf("First")
  expect(names()).toEqual([["Task", "Host", "Workflow", "Tokens", "Cost", "Updated", "PR"]])
})

it("draws a row with no border and no fill, and tints it under the pointer and the focus", async () => {
  stubDaemon([aTask({ id: "t1", title: "Plain", status: "failed" })])
  board()

  const row = await rowOf("Plain")
  expect(row.className).not.toMatch(BOX)
  expect(row.className).toContain("hover:bg-muted/60")
  expect(row.className).toContain("has-[a:focus-visible]:bg-muted/60")
})

const STEPS: WorkflowStepDto[] = ["develop", "review", "land"].map((id) => ({
  ...(aWorkflow().steps[0] as WorkflowStepDto),
  id,
  title: id[0]?.toUpperCase() + id.slice(1),
  description: `What ${id} does`,
}))

/** The state of each mark of a row's pipeline, in order. */
const marks = (row: HTMLElement) =>
  [...row.querySelectorAll<HTMLElement>("[data-step-state]")].map((mark) => mark.dataset.stepState)

it("draws the workflow as one mark for each step, joined by lines, then the name of the current step", async () => {
  const task = (id: string, overrides: Partial<TaskDto>) =>
    aTask({ id, title: id, step: null, steps: STEPS, ...overrides })
  stubDaemon([
    task("Under way", { status: "in_progress", step: "review" }),
    task("Waits", { status: "pending" }),
    task("Landed", { status: "finished" }),
  ])
  board()

  const row = await rowOf("Under way")
  expect(marks(row)).toEqual(["done", "current", "ahead"])
  expect(row.querySelectorAll("[data-step-link]")).toHaveLength(2)
  expect(row.querySelector("[aria-current=step] [aria-label]")?.getAttribute("aria-label")).toBe(
    "Review",
  )
  // The name of the current step alone follows the marks.
  expect(cell(row, "steps")).toBe("Review")
  // A done step is a check, the current one is filled, and a later one is a ring.
  const [done, current, ahead] = row.querySelectorAll("[data-step-state] > span")
  expect(done?.querySelector("svg")).toBeTruthy()
  expect(current?.querySelector("svg")).toBeNull()
  expect(current?.className).toContain("bg-status-active")
  expect(ahead?.querySelector("svg")).toBeNull()
  expect(ahead?.className).toContain("bg-background")

  expect(marks(await rowOf("Waits"))).toEqual(["ahead", "ahead", "ahead"])
  expect(marks(await rowOf("Landed"))).toEqual(["done", "done", "done"])
  expect(cell(await rowOf("Landed"), "steps")).toBe("")
})

it("gives a mark for each step of a workflow of nine, with none folded", async () => {
  const steps = Array.from({ length: 9 }, (_, index) => ({
    ...(STEPS[0] as WorkflowStepDto),
    id: `s${index}`,
    title: `Step ${index}`,
  }))
  stubDaemon([aTask({ title: "Long", status: "in_progress", step: "s4", steps })])
  board()

  expect(marks(await rowOf("Long"))).toHaveLength(9)
})

it("says in the tooltip of a mark what the step is and who works it, with a link to the session", async () => {
  stubDaemon([
    aTask({
      id: "t1",
      title: "Staffed",
      steps: STEPS,
      status: "in_progress",
      step: "develop",
      agents: [
        {
          id: "a1",
          step: "develop",
          skills: ["coding", "research"],
          model: "codex-acp:o3",
          effort: "high",
          session_id: "session-1",
        },
      ],
    }),
  ])
  board()

  const row = await rowOf("Staffed")
  const tooltip = await tooltipOf(within(row).getByLabelText("Develop"))
  expect(await within(tooltip).findByText("codex-acp:o3 @ high")).toBeTruthy()
  expect(within(tooltip).getByText("Develop")).toBeTruthy()
  expect(within(tooltip).getByText("What develop does")).toBeTruthy()
  expect(within(tooltip).getByText("coding, research")).toBeTruthy()
  expect(within(tooltip).getByRole("link").getAttribute("href")).toContain("session=session-1")
})

it("names the model of a task with no workflow in the Workflow cell", async () => {
  const agent = { id: "a1", step: "", skills: ["coding"], model: "codex-acp:o3", effort: "high" }
  stubDaemon([aTask({ id: "n1", title: "Bump", steps: [], agents: [agent] })])
  board()

  const row = await rowOf("Bump")
  expect(cell(row, "steps")).toBe("codex-acp:o3")
  expect(marks(row)).toEqual([])
  const tooltip = await tooltipOf(row.querySelector("[data-model]") as Element)
  expect(await within(tooltip).findByText("codex-acp:o3 @ high")).toBeTruthy()
})

it("names the model from the whole task, once read, where the row of an older daemon has none", async () => {
  const agent = { id: "a1", step: "", skills: [], model: "codex-acp:o3", effort: "high" }
  const whole = aTask({ id: "n1", title: "Bump", steps: [], agents: [agent] })
  const { agent: _, ...older } = aTaskRow(whole)
  stubHosts({
    local: {
      ...EMPTY_DAEMON,
      "/v1/tasks": { ...aTaskPage([]), tasks: [older] },
      "/v1/tasks/n1": whole,
      "/v1/remote-tasks/protocol": protocol(LOCAL_ID),
    },
  })
  board()

  const row = await rowOf("Bump")
  expect(cell(row, "steps")).toBe("")
  fireEvent.pointerEnter(row)
  await waitFor(() => expect(cell(row, "steps")).toBe("codex-acp:o3"))
  expect(row.querySelector("p.sr-only")?.textContent).toContain("Model codex-acp:o3")
})

it("shows the input, the cached share and the output of a task, the cost in its own column, and a dash for no cost", async () => {
  const task = (id: string, usage: Partial<TokenUsage>) =>
    aTask({
      id,
      title: id,
      usage: { total: aTokenUsage(usage), agents: [] },
    })
  stubDaemon([
    task("Spend", {
      input_tokens: 3_000_000,
      cached_input_tokens: 2_000_000,
      output_tokens: 100_000,
      cost_usd: 4.21,
    }),
    task("Guess", { input_tokens: 1000, cost_usd: 0.2, cost_estimated: true }),
    task("Unpriced", { cost_usd: null }),
  ])
  board()

  expect(cell(await rowOf("Spend"), "tokens")).toBe("3M in, 66.7% cached, 100k out")
  expect(cell(await rowOf("Spend"), "cost")).toBe("cost $4.21")
  expect(cell(await rowOf("Guess"), "cost")).toBe("estimated cost ~$0.20")
  expect(cell(await rowOf("Unpriced"), "cost")).toBe("—")
})

it("gives the halves, the cached share, the cost and one line for each step in the tooltip of the tokens", async () => {
  const steps = STEPS.map((step) => (step.id === "land" ? { ...step, session: "develop" } : step))
  const spent = { input_tokens: 2000, cached_input_tokens: 1500, output_tokens: 300 }
  stubDaemon([
    aTask({
      id: "t1",
      title: "Spend",
      steps,
      usage: {
        total: aTokenUsage({ ...spent, cost_usd: 1.42 }),
        agents: [
          {
            agent_id: "a1",
            step: "develop",
            skills: ["coding"],
            usage: aTokenUsage({ ...spent, input_tokens: 1900, cost_usd: 1.4 }),
          },
        ],
      },
    }),
  ])
  board()

  const row = await rowOf("Spend")
  const tooltip = await tooltipOf(within(row).getByText("2k"))
  await within(tooltip).findByText("Develop")
  const halves = tooltip.querySelector(".grid")
  expect(halves?.textContent).toBe("Input2k75.0%Output300Cost$1.42")
  const lines = [...tooltip.querySelectorAll("dl > div")].map((line) => line.textContent)
  expect(lines).toEqual([
    expect.stringMatching(/^Develop1\.9k in, .*300 out, cost \$1\.40$/),
    "Reviewnot started",
    "Landshares Develop",
  ])
})

it("shows the last activity as a short age, and the request as a link that opens it", async () => {
  const url = "https://github.com/acme/app/pull/712"
  const minutes = (ago: number) => new Date(Date.now() - ago * 60_000 - 5000).toISOString()
  stubDaemon([
    aTask({ id: "t1", title: "Moved", updated_at: minutes(12), pr_url: url }),
    {
      ...aTask({ id: "t2", title: "Worked on", updated_at: minutes(12) }),
      last_activity_at: minutes(5),
    },
  ])
  board()

  const row = await rowOf("Moved")
  expect(cell(row, "updated")).toBe("12m")
  // The activity of a session is later than the task's own last change.
  await waitFor(async () => expect(cell(await rowOf("Worked on"), "updated")).toBe("5m"))
  const link = row.querySelector("[data-column=pr] a")
  expect(link?.textContent).toBe("#712")
  expect(link?.getAttribute("href")).toBe(url)
  expect(cell(await rowOf("Worked on"), "pr")).toBeUndefined()
})

it("moves a far task's activity from an event without reading tasks or sessions again", async () => {
  const minutes = (ago: number) => new Date(Date.now() - ago * 60_000 - 5000).toISOString()
  const task = aTask({
    id: "t1",
    title: "Far work",
    host: "box",
    updated_at: minutes(12),
  })
  stubDaemon([task])
  const { queryClient } = board()

  const row = await rowOf("Far work")
  expect(cell(row, "updated")).toBe("12m")
  const listRequests = () =>
    daemonFetch.mock.calls
      .map(([input]) => new URL(input instanceof Request ? input.url : input))
      .filter(({ pathname }) => pathname === "/v1/tasks" || pathname === "/v1/sessions")
  await waitFor(() =>
    expect(listRequests().some(({ pathname }) => pathname === "/v1/sessions")).toBe(true),
  )
  const before = listRequests().length

  act(() =>
    dispatchDomainEvent(queryClient, "local", {
      event: "session_updated",
      data: aSession({
        id: "far~t1~s1",
        task_id: task.id,
        host: "box",
        last_activity_at: minutes(3),
      }),
    }),
  )
  await waitFor(() => expect(cell(row, "updated")).toBe("3m"))
  act(() =>
    dispatchDomainEvent(queryClient, "local", {
      event: "task_updated",
      data: { task: { ...task, updated_at: minutes(8) } },
    }),
  )
  expect(cell(row, "updated")).toBe("3m")
  expect(listRequests()).toHaveLength(before)
  for (const url of listRequests().filter(({ pathname }) => pathname === "/v1/sessions")) {
    expect(url.searchParams.get("attention")).toBe("true")
  }
})

it("keeps the attention of each task current across filtered pages and session events", async () => {
  const task = aTask({ id: "t1", title: "Work" })
  const other = aTask({ id: "t2", title: "Plan" })
  const waiting = aSession({
    id: "waiting",
    task_id: task.id,
    attention_reason: "waiting_user",
  })
  const planner = aSession({
    id: "planner",
    task_id: other.id,
    attention_reason: "waiting_permission",
  })
  const item = (session: SessionDto, summary: string) => ({
    id: session.id,
    occurrence: "one",
    producer: "agent_request" as const,
    reason: "unknown" as const,
    summary,
    required_action: "Open the session.",
    since: "2026-03-01T10:00:00Z",
    affected: [
      {
        kind: "session" as const,
        id: session.id,
        label: session.id,
        task_id: session.task_id,
      },
    ],
    target: { kind: "console" as const, session_id: session.id },
  })
  const question = item(aSession({ id: "question", task_id: task.id }), "Answer the question")
  const planItem = item(planner, "Approve the plan")
  const taskItem = item(waiting, "Answer the task")
  const attention: AttentionListDto = {
    items: [question, planItem, taskItem],
    complete: true,
  }
  stubDaemon([task, other], [], attention)
  const fallback = daemonFetch.getMockImplementation()
  daemonFetch.mockImplementation(async (input, init) => {
    const url = new URL(input instanceof Request ? input.url : input)
    if (url.pathname !== "/v1/sessions") return fallback?.(input, init) ?? jsonResponse([])
    expect(url.searchParams.get("attention")).toBe("true")
    return url.searchParams.get("cursor") === "next"
      ? jsonResponse(aSessionPage([planner]))
      : jsonResponse({ ...aSessionPage([waiting]), next_cursor: "next" })
  })
  const { queryClient } = board()

  const row = await rowOf("Work")
  await within(await rowOf("Plan")).findByText("Waiting for permission")
  const blocks = row.nextElementSibling as HTMLElement
  await within(blocks).findByText("Answer the question")
  expect(within(row).queryByText("Waiting for you")).toBeNull()

  act(() =>
    dispatchDomainEvent(queryClient, "local", {
      event: "session_updated",
      data: { ...waiting, attention_reason: "waiting_permission" },
    }),
  )
  await within(row).findByText("Waiting for permission")
  await within(blocks).findByText("Answer the task")

  attention.items = [question]
  for (const session of [waiting, planner]) {
    act(() =>
      dispatchDomainEvent(queryClient, "local", {
        event: "session_updated",
        data: { ...session, attention_reason: null },
      }),
    )
  }
  await waitFor(() => {
    expect(screen.queryByText("Waiting for permission")).toBeNull()
    expect(screen.queryByText("Answer the task")).toBeNull()
    expect(screen.queryByText("Approve the plan")).toBeNull()
  })
  expect(within(blocks).getByText("Answer the question")).toBeTruthy()
  expect(
    daemonFetch.mock.calls.filter(
      ([input]) =>
        new URL(input instanceof Request ? input.url : input).pathname === "/v1/sessions",
    ),
  ).toHaveLength(2)
})

it("shows the execution host of a projected task in its row", async () => {
  stubHosts({
    local: {
      ...EMPTY_DAEMON,
      "/v1/tasks": aTaskPage([
        aTask({ id: "remote", title: "Remote work", host_daemon_id: BOX_ID }),
      ]),
      "/v1/remote-tasks/protocol": protocol(LOCAL_ID),
    },
    box: { ...EMPTY_DAEMON, "/v1/remote-tasks/protocol": protocol(BOX_ID) },
  })
  renderScreen(<TaskBoard hosts={["local"]} showHost />)
  expect(await screen.findByText("Remote work")).toBeTruthy()
  expect(await screen.findByRole("img", { name: "box" })).toBeTruthy()
})

it("draws each task with no parent and no subtask as a group of one row", async () => {
  stubDaemon([
    aTask({ id: "p1", title: "Parent", steps: [aFanOutStep()] }),
    aTask({ id: "s1", title: "Part", parent_id: "p1", parent_step: "deliver" }),
    aTask({ id: "n1", title: "Loose one", steps: [] }),
    aTask({ id: "n2", title: "Loose two", steps: [] }),
  ])
  board()

  const loose = await screen.findByText("Loose one")
  expect(loose.closest("[role=group]")).toBeNull()
  expect(screen.getByText("Loose two").closest("[role=group]")).toBeNull()
  const group = screen.getByRole("group", { name: "Parent: Subtasks" })
  expect(within(group).getByText("Part")).toBeTruthy()
  expect(within(group).queryByText("Loose one")).toBeNull()
  expect(screen.getByRole("heading", { name: "Tasks (4)" })).toBeTruthy()
})

it("names the host of a task in its row", async () => {
  stubDaemon([aTask({ id: "n1", title: "Loose here", host_daemon_id: LOCAL_ID, steps: [] })])
  board({ showHost: true })

  const row = (await screen.findByText("Loose here")).closest("[data-task-row]") as HTMLElement
  const cell = row.querySelector("[data-column=host]") as HTMLElement
  expect(within(cell).getByRole("img", { name: "local" })).toBeTruthy()
})

it("names the host that holds the daemon id of a task, not the host that lists it", async () => {
  stubHosts({
    local: {
      ...EMPTY_DAEMON,
      "/v1/tasks": aTaskPage([
        aTask({ id: "n1", title: "Loose there", host_daemon_id: BOX_ID, steps: [] }),
      ]),
      "/v1/remote-tasks/protocol": protocol(LOCAL_ID),
    },
    box: {
      ...EMPTY_DAEMON,
      "/v1/tasks": aTaskPage([]),
      "/v1/remote-tasks/protocol": protocol(BOX_ID),
    },
  })
  renderScreen(<TaskBoard hosts={["local", "box"]} showHost />)

  const row = (await screen.findByText("Loose there")).closest("[data-task-row]") as HTMLElement
  expect(
    row
      .querySelector("[data-column=host]")
      ?.querySelector("[aria-label]")
      ?.getAttribute("aria-label"),
  ).toBe("box")
})

it("names no host on a row while the board names none", async () => {
  stubDaemon([aTask({ id: "n1", title: "Loose here", host_daemon_id: LOCAL_ID, steps: [] })])
  board()

  const row = (await screen.findByText("Loose here")).closest("[data-task-row]") as HTMLElement
  expect(row.querySelector("[data-column=host]")?.textContent).toBe("")
})

/** A parent that is under way, or as `rest` says. */
const aParent = (id: string, title: string, rest: Partial<TaskDto> = {}) =>
  aTask({ id, title, status: "in_progress", step: "deliver", steps: [aFanOutStep()], ...rest })
const day = (date: number) => `2026-01-0${date}T00:00:00Z`

it("puts a tree that needs the user first, then live, then finished, newest change first", async () => {
  stubDaemon([
    aParent("p-live", "Live tree", { updated_at: day(1) }),
    aTask({ id: "l1", title: "Live part", parent_id: "p-live", updated_at: day(2) }),
    aParent("p-done", "Done tree", { status: "finished", step: null, updated_at: day(5) }),
    aTask({ id: "d1", title: "Done part", parent_id: "p-done", status: "finished" }),
    aTask({ id: "n-new", title: "Newer alone", steps: [], updated_at: day(3) }),
    aParent("p-failed", "Broken tree", { updated_at: day(1) }),
    aTask({
      id: "f1",
      title: "Broken part",
      parent_id: "p-failed",
      status: "failed",
      updated_at: day(1),
    }),
    aTask({
      id: "n-finished",
      title: "Finished alone",
      status: "finished",
      steps: [],
      updated_at: day(4),
    }),
  ])
  board()

  await screen.findByText("Live tree")
  expect(rowTitles()).toEqual([
    "Broken tree",
    "Broken part",
    "Newer alone",
    "Live tree",
    "Live part",
    // A finished parent starts folded.
    "Done tree",
    "Finished alone",
  ])
})

it("leaves a tree with a stalled subtask in its place", async () => {
  stubDaemon([
    aParent("plain", "Plain", { updated_at: day(3) }),
    aParent("stalled", "Stalled tree", { updated_at: day(2) }),
    aTask({ id: "s1", title: "Idle", parent_id: "stalled", stalled: true, updated_at: day(1) }),
  ])
  board()

  await screen.findByText("Plain")
  expect(rowTitles()).toEqual(["Plain", "Stalled tree", "Idle"])
})

it("hides a failed task under Active, below a parent and on its own, and shows it in the other views", async () => {
  stubDaemon([
    aTask({ id: "t-run", title: "Runs", status: "in_progress", steps: [aFanOutStep()] }),
    aTask({ id: "t-broke", title: "Broke", status: "failed", parent_id: "t-run" }),
    aTask({ id: "t-loose", title: "Loose broke", status: "failed", steps: [] }),
  ])
  board({ statuses: ACTIVE_FILTER })
  await rowOf("Runs")
  expect(rowTitles()).not.toContain("Broke")
  expect(rowTitles()).not.toContain("Loose broke")
  cleanup()

  board()
  await rowOf("Broke")
  await rowOf("Loose broke")
})

it("shows a far task once, though its source and its worker both list it", async () => {
  const task = aTask({
    id: "far-task",
    title: "Far loose task",
    execution_context: {
      source_parent: null,
      source_daemon_id: "source",
      execution_owner: "worker",
      workflow: { name: "saved", steps: [] },
      revision: 1,
      authorized: true,
      authorized_revision: 1,
    },
  })
  const EMPTY = { "/v1/attention": { items: [], complete: true }, "/v1/sessions": aSessionPage([]) }
  stubHosts({
    local: {
      ...EMPTY,
      "/v1/tasks": aTaskPage([task]),
      "/v1/remote-tasks/protocol": { protocol: "remote-tasks-v1", daemon_id: "source" },
    },
    box: {
      ...EMPTY,
      "/v1/tasks": aTaskPage([task]),
      "/v1/remote-tasks/protocol": { protocol: "remote-tasks-v1", daemon_id: "worker" },
    },
  })
  renderScreen(<TaskBoard hosts={["local", "box"]} />)
  expect(await screen.findByText("Far loose task")).toBeTruthy()
  expect(await screen.findByRole("heading", { name: "Tasks (1)" })).toBeTruthy()
  expect(screen.getAllByText("Far loose task")).toHaveLength(1)
})

it("adds a task's row when its task_created event arrives", async () => {
  const loose = aTask({ id: "n1", title: "Fresh and loose", steps: [] })
  stubDaemon([aTask({})])
  const { queryClient } = board()
  await screen.findByRole("heading", { name: "Tasks (1)" })
  expect(screen.queryByText("Fresh and loose")).toBeNull()

  stubDaemon([aTask({}), loose])
  act(() => dispatchDomainEvent(queryClient, "local", { event: "task_created", data: loose }))

  expect(await screen.findByText("Fresh and loose")).toBeTruthy()
  expect(screen.getByRole("heading", { name: "Tasks (2)" })).toBeTruthy()
})

it("shows only the empty state when the board has no task", async () => {
  stubDaemon([])
  renderScreen(<TaskBoard hosts={["local"]} empty={<p>Nothing here</p>} />)

  expect(await screen.findByText("Nothing here")).toBeTruthy()
  expect(screen.queryByRole("heading", { name: /Tasks/ })).toBeNull()
})

it("keeps the task warning and its Retry instead of the empty state when the tasks fail", async () => {
  daemonFetch.mockImplementation((input: Request | string | URL) => {
    const url = new URL(
      typeof input === "string" ? input : input instanceof URL ? input : input.url,
    )
    if (url.pathname === "/v1/tasks")
      return Promise.resolve(errorResponse(503, "unavailable", "down"))
    return Promise.resolve(jsonResponse([]))
  })
  renderScreen(<TaskBoard hosts={["local"]} empty={<p>Nothing here</p>} />)

  expect(await screen.findByRole("button", { name: /retry/i })).toBeTruthy()
  expect(screen.queryByText("Nothing here")).toBeNull()
})

/** The shape of an icon, so two states with one shape are told apart by colour alone. */
function shape(icon: HTMLElement): string {
  return [...icon.querySelectorAll("path, circle, rect, line, polyline")]
    .map((node) => node.outerHTML)
    .join("")
}

it("shows each task state as its own coloured icon with the word as its name and tooltip", async () => {
  const statuses = ["pending", "ready", "in_progress", "finished", "cancelled", "failed"] as const
  stubDaemon(statuses.map((status) => aTask({ id: `t-${status}`, title: status, status })))
  board()

  const words = ["Pending", "Ready", "In progress", "Finished", "Cancelled", "Failed"]
  const colours = [
    "text-status-pending",
    "text-status-ready",
    "text-status-active",
    "text-status-done",
    "text-muted-foreground",
    "text-status-danger",
  ]
  const shapes = new Set<string>()
  for (const [at, status] of statuses.entries()) {
    const row = (await screen.findByText(status)).closest("[data-task-row]") as HTMLElement
    const state = row.querySelector("[data-column=state]") as HTMLElement
    const icon = within(state).getByRole("img", { name: words[at] })
    expect(icon.className).toContain(colours[at] ?? "")
    expect(icon.querySelector("svg")).toBeTruthy()
    // The pill and its word are gone from the row.
    expect(state.textContent).toBe("")
    shapes.add(shape(icon))
  }
  expect(shapes.size).toBe(statuses.length)
})

it("shows a stalled task as a warning icon", async () => {
  stubDaemon([aTask({ id: "t1", title: "Idle", status: "in_progress", stalled: true })])
  board()

  const row = (await screen.findByText("Idle")).closest("[data-task-row]") as HTMLElement
  const icon = within(row).getByRole("img", { name: "Stalled" })
  expect(icon.className).toContain("text-status-warn-fg")
})

it("labels a far task on its row by the host that holds its daemon id, not its execution owner", async () => {
  stubHosts({
    local: {
      ...EMPTY_DAEMON,
      "/v1/tasks": aTaskPage([
        aTask({
          id: "t1",
          title: "Remote",
          host_daemon_id: BOX_ID,
          execution_context: {
            source_parent: null,
            source_daemon_id: LOCAL_ID,
            execution_owner: LOCAL_ID,
            workflow: { name: "saved", steps: [] },
            revision: 1,
            authorized: true,
            authorized_revision: 1,
          },
        }),
      ]),
      "/v1/remote-tasks/protocol": protocol(LOCAL_ID),
    },
    box: { ...EMPTY_DAEMON, "/v1/remote-tasks/protocol": protocol(BOX_ID) },
  })
  renderScreen(<TaskBoard hosts={["local"]} showHost />)

  const row = (await screen.findByText("Remote")).closest("[data-task-row]") as HTMLElement
  await waitFor(() =>
    expect(
      row
        .querySelector("[data-column=host]")
        ?.querySelector("[aria-label]")
        ?.getAttribute("aria-label"),
    ).toBe("box"),
  )
})

it("labels unresolved work as an unknown host on a row even with only local configured", async () => {
  stubDaemon([
    aTask({ id: "t1", title: "Mine", host_daemon_id: LOCAL_ID }),
    aTask({ id: "t2", title: "Stray", host_daemon_id: undefined }),
  ])
  board()

  const label = async (title: string) =>
    (await screen.findByText(title))
      .closest("[data-task-row]")
      ?.querySelector("[data-column=host]")
      ?.querySelector("[aria-label]")
      ?.getAttribute("aria-label")
  expect(await label("Stray")).toBe("unknown host")
  expect(await label("Mine")).toBeUndefined()
})

it("labels a far task of an unconfigured worker as an unknown host on its row", async () => {
  stubDaemon([
    aTask({
      id: "t1",
      title: "Remote",
      host_daemon_id: "unknown-worker",
      execution_context: {
        source_parent: null,
        source_daemon_id: "source",
        execution_owner: "unknown-worker",
        workflow: { name: "saved", steps: [] },
        revision: 1,
        authorized: true,
        authorized_revision: 1,
      },
    }),
  ])
  board()

  const row = (await screen.findByText("Remote")).closest("[data-task-row]") as HTMLElement
  expect(
    row
      .querySelector("[data-column=host]")
      ?.querySelector("[aria-label]")
      ?.getAttribute("aria-label"),
  ).toBe("unknown host")
})

it("names a waiting task's icon by its state word and keeps the dependencies in the tooltip", async () => {
  stubDaemon([
    aTask({ id: "t0", title: "First", status: "in_progress" }),
    aTask({
      id: "t1",
      title: "Second",
      status: "pending",
      depends_on: ["t0"],
    }),
  ])
  board()

  const row = (await screen.findByText("Second")).closest("[data-task-row]") as HTMLElement
  const icon = within(row).getByRole("img", { name: "Pending" })
  await userEvent.setup({ delay: null }).hover(icon)
  expect(
    (await screen.findAllByText("Pending — Waits for 1 task to merge")).length,
  ).toBeGreaterThan(0)
})

it("withholds far copies and the task count until daemon identities arrive", async () => {
  const far = aTask({
    id: "far",
    title: "Pending far work",
    execution_context: {
      source_parent: null,
      source_daemon_id: "source",
      execution_owner: "worker",
      workflow: { name: "saved", steps: [] },
      revision: 1,
      authorized: true,
      authorized_revision: 1,
    },
  })
  const seen = stubHosts({
    local: { "/v1/tasks": aTaskPage([far]) },
    box: { "/v1/tasks": aTaskPage([far]) },
  })
  renderScreen(<TaskBoard hosts={["local", "box"]} />)
  await waitFor(() =>
    expect(seen.filter((request) => request.url.pathname === "/v1/tasks")).toHaveLength(2),
  )
  expect(screen.queryByText("Pending far work")).toBeNull()
  expect(screen.getByLabelText("Loading task count")).toBeTruthy()
})

it("keeps a far task when another host has no identity", async () => {
  const far = aTask({
    id: "far",
    title: "Kept far work",
    execution_context: {
      source_parent: null,
      source_daemon_id: "source",
      execution_owner: "worker",
      workflow: { name: "saved", steps: [] },
      revision: 1,
      authorized: true,
      authorized_revision: 1,
    },
  })
  stubHosts(
    {
      local: {
        "/v1/tasks": aTaskPage([far]),
        "/v1/remote-tasks/protocol": { protocol: "remote-tasks-v1", daemon_id: "source" },
      },
    },
    [LOCAL, { ...BOX_HOST, name: "offline", status: "down", error: "down" }],
  )
  renderScreen(<TaskBoard hosts={["local", "offline"]} />)
  expect(await screen.findByText("Kept far work")).toBeTruthy()
})

it("gives the row of a task held by a host over capacity the daemon's wait reason in its description", async () => {
  const reason = "Waiting: host box is over capacity (memory 92 %)"
  stubDaemon([aTask({ id: "t1", title: "Held back", status: "ready", reason })])
  board()

  const row = (await screen.findByText("Held back")).closest("[data-task-row]") as HTMLElement
  const link = within(row).getByRole("link")
  expect(
    document.getElementById(link.getAttribute("aria-describedby") ?? "")?.textContent,
  ).toContain(reason)
})
it.each([
  ["subtask", "parent"],
  ["task", null],
] as const)(
  "keeps cancel pending and reports its result for an active row of a %s",
  async (_kind, parent_id) => {
    const task = aTask({ parent_id, status: "pending" })
    let respond: (response: Response) => void = () => {}
    const tasks = [task]
    stubDaemon(tasks)
    const success = vi.spyOn(toast, "success").mockImplementation(() => "cancelled")
    const read = daemonFetch.getMockImplementation()
    daemonFetch.mockImplementation((input) =>
      input instanceof Request && input.url.endsWith("/cancel")
        ? new Promise<Response>((resolve) => {
            respond = resolve
          })
        : (read?.(input) ?? Promise.resolve(jsonResponse([]))),
    )
    board({ statuses: ACTIVE_FILTER })

    const user = userEvent.setup({ delay: null })
    await user.click(await screen.findByRole("button", { name: "More task actions" }))
    await user.click(await screen.findByRole("menuitem", { name: "Cancel task" }))
    const dialog = await screen.findByRole("dialog")
    const confirm = within(dialog).getByRole("button", { name: "Cancel task" })

    await user.click(confirm)
    expect(screen.getByRole("dialog")).toBe(dialog)
    expect(confirm.getAttribute("aria-busy")).toBe("true")
    await act(() => respond(errorResponse(409, "conflict", "Cancel was refused")))
    expect(await within(dialog).findByText("Cancel was refused (conflict)")).toBeTruthy()

    await user.click(confirm)
    await waitFor(() => expect(confirm.getAttribute("aria-busy")).toBe("true"))
    const cancelled = { ...task, status: "cancelled" as const }
    tasks[0] = cancelled
    await act(() => respond(jsonResponse(cancelled)))
    await waitFor(() => {
      expect(success).toHaveBeenCalledWith("Task cancelled", {
        description: "Cancellation confirmed.",
      })
      expect(screen.queryByRole("dialog")).toBeNull()
      expect(rowTitles()).not.toContain(task.title)
    })
  },
)

it("marks a task that waits for the user", async () => {
  const steps = [
    { id: "specify", title: "Specify" },
    { id: "review-spec", title: "Review specification", gates: ["approved" as const] },
    { id: "plan", title: "Plan" },
  ].map((step) => aStep(step))
  const waiting = aTask({
    id: "T-WAIT",
    title: "Waits",
    status: "in_progress",
    step: "review-spec",
    wait: "approval",
    reason: "The specification holds.",
    steps,
  })
  const passed = aTask({
    ...waiting,
    id: "T-PASSED",
    title: "Passed",
    step: "plan",
    wait: null,
    reason: null,
    updated_at: "2026-06-01T00:00:00Z",
  })
  stubDaemon([passed, waiting])
  board()

  const row = await rowOf("Waits")
  expect(cell(row, "steps")).toContain("waits for you")
  expect(row.querySelector("[data-status-icon]")?.getAttribute("aria-label")).toBe("Waits for you")
  const current = row.querySelector('[data-step-state="current"]') as Element
  expect(current.querySelector(".bg-status-warn")).toBeTruthy()
  expect(current.querySelector("[data-gate-sign]")).toBeTruthy()
  expect(row.querySelectorAll("[data-gate-sign]")).toHaveLength(1)

  const done = (await rowOf("Passed")).querySelectorAll('[data-step-state="done"]')[1] as Element
  expect(done.querySelector("svg")).toBeTruthy()
  expect(done.querySelector("[data-gate-sign]")).toBeTruthy()
  // What waits for the user stands first, whatever changed last.
  expect(rowTitles()).toEqual(["Waits", "Passed"])
})

it("stacks the members in one mark", async () => {
  const steps = [
    aStep({ id: "build", title: "Build" }),
    aParallelStep(["Code", "Security", "Docs"]),
    aStep({ id: "land", title: "Land" }),
  ]
  const agent = (step: string, model: string, session_id: string) => ({
    id: `agent-${step}`,
    step,
    skills: ["code-review"],
    model,
    session_id,
  })
  stubDaemon([
    aTask({
      title: "Ship it",
      steps,
      step: "checks",
      members: [
        { id: "code", title: "Code", status: "completed", report: "No defect." },
        { id: "security", title: "Security", status: "running", report: null },
        { id: "docs", title: "Docs", status: "failed", report: "No page." },
      ],
      agents: [
        agent("code", "codex-acp:o3", "01JSESSION00000000000CODE"),
        agent("security", "codex-acp:o4", "01JSESSION000000000000SEC"),
        agent("docs", "codex-acp:o5", "01JSESSION00000000000DOCS"),
      ],
    }),
  ])
  board()
  const row = await rowOf("Ship it")

  // One mark for each step, and the small marks inside the one of the members.
  const marks = [...row.querySelectorAll("[data-step-state]")]
  expect(marks.map((mark) => mark.getAttribute("data-step-state"))).toEqual([
    "done",
    "current",
    "ahead",
  ])
  const small = (mark: Element | undefined) =>
    [...(mark?.querySelectorAll("[data-member-state]") ?? [])].map((one) =>
      one.getAttribute("data-member-state"),
    )
  expect(marks.map(small)).toEqual([[], ["done", "current", "failed"], []])

  // The tooltip names each member with its state, its model and its session.
  await userEvent.setup({ delay: null }).hover(within(row).getByLabelText("Checks"))
  const tooltip = (await screen.findByText("Code: done")).closest(
    "[data-slot=tooltip-content]",
  ) as HTMLElement
  expect(within(tooltip).getByText("Security: current")).toBeTruthy()
  expect(within(tooltip).getByText("Docs: failed")).toBeTruthy()
  for (const model of ["codex-acp:o3", "codex-acp:o4", "codex-acp:o5"])
    expect(await within(tooltip).findByText(model)).toBeTruthy()
  expect(
    within(tooltip)
      .getAllByRole("link")
      .map((link) => link.getAttribute("href")?.match(/01JSESSION\w+/)?.[0]),
  ).toEqual(["01JSESSION00000000000CODE", "01JSESSION000000000000SEC", "01JSESSION00000000000DOCS"])
})
