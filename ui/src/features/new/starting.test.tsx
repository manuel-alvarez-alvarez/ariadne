// @vitest-environment jsdom

/**
 * What opens after a create: a task's panel at once, and the console of a
 * session or of a goal's orchestrator once its agent is up. A start that fails,
 * or never comes, opens the task or the goal with its reason.
 */

import { act, fireEvent, screen, waitFor } from "@testing-library/react"
import { afterEach, beforeEach, expect, it, vi } from "vitest"

import { type AttentionListDto, type DomainEvent, qk, type SessionDto } from "@/api"
import { dispatchDomainEvent } from "@/events/dispatch"
import { useSettingsStore } from "@/stores/settings"
import { aGoal, aModel, aRepository, aSession, aSessionPage, aTask } from "@/test/fixtures"
import { jsonResponse } from "@/test/harness"
import { BOX, forgetHosts, heldBox, LOCAL, stubHosts } from "@/test/hosts"
import { closed, describeWork, forgetChoices, openNewDialog, submit } from "@/test/new-dialog-kit"

const warned = vi.hoisted(() => vi.fn())
vi.mock("sonner", () => ({ toast: { success: vi.fn(), warning: warned, error: vi.fn() } }))

const MODEL = aModel()
const REPO = aRepository({ id: "repo" })
const TASK = aTask({ id: "t-new", goal_id: null, status: "ready", reason: null })
const GOAL = aGoal({ id: "g-new" })
const NO_ATTENTION: AttentionListDto = { complete: true, items: [] }

/** The item the daemon raises once it no longer starts the orchestrator. */
const GAVE_UP: AttentionListDto["items"][number] = {
  id: "recovery:unknown:orchestrator:g-new",
  occurrence: "",
  producer: "recovery",
  reason: "unknown",
  summary: "The goal's orchestrator could not start: no such model",
  required_action: "Read why it will not start, then resume it yourself.",
  since: "2026-12-30T10:00:00Z",
  affected: [{ kind: "goal", id: "g-new", label: "Goal" }],
  target: { kind: "goal", goal_id: "g-new" },
}

/** Everything one daemon answers; each part is replaceable. */
function answers(overrides: Record<string, unknown> = {}) {
  const post = (row: unknown) => (_url: URL, request: Request) =>
    request.method === "POST" ? jsonResponse(row, 201) : undefined
  return {
    "/v1/repositories": [REPO],
    "/v1/workflows": [],
    "/v1/models": [MODEL],
    "/v1/skills": [],
    "/v1/acp-agents": [],
    "/v1/tasks": post(TASK),
    "/v1/goals": post(GOAL),
    "/v1/tasks/t-new": TASK,
    "/v1/goals/g-new": GOAL,
    "/v1/sessions": aSessionPage([]),
    "/v1/attention": NO_ATTENTION,
    ...overrides,
  }
}

/** Create a `kind` on `host` from its saved choices, at `route`. */
async function create(
  kind: "session" | "task" | "goal",
  { host = "local", route = "/goals" } = {},
) {
  useSettingsStore.setState({
    newChoices: {
      [kind]: {
        host,
        repositories: [{ host: kind === "goal" ? host : "local", id: "repo" }],
        workflow: "-",
        agents: { "-/": { pin: { host, model: MODEL.id, effort: "" }, skills: null } },
      },
    },
  })
  const view = openNewDialog({ kind }, route)
  await waitFor(() =>
    expect(
      screen.getByRole("button", { name: kind === "task" ? "Agent runs on" : "Model" }).textContent,
    ).toContain("claude-sonnet-5"),
  )
  describeWork("Go")
  await waitFor(() =>
    expect(screen.getByRole("button", { name: `Create ${kind}` }).hasAttribute("disabled")).toBe(
      false,
    ),
  )
  submit(kind)
  await closed()
  return view
}

const starting = (kind: string) => screen.findByRole("dialog", { name: `Starting the ${kind}` })
const orchestrator = (overrides: Partial<SessionDto> = {}) =>
  aSession({ id: "s-new", goal_id: "g-new", task_id: null, seat: "orchestrator", ...overrides })
const worker = (overrides: Partial<SessionDto> = {}) =>
  aSession({ id: "s-new", goal_id: null, task_id: "t-new", ...overrides })

beforeEach(() => {
  forgetChoices()
  warned.mockClear()
})
afterEach(() => {
  forgetHosts()
  forgetChoices()
})

it("opens the panel of a created task over the screen", async () => {
  stubHosts({ local: answers() })
  const { location } = await create("task", { route: "/skills" })
  await waitFor(() => expect(location.url).toBe("/skills?task=t-new"))
  expect(screen.queryByRole("dialog")).toBeNull()
})

it("shows a starting state until the agent of a session is up, then opens its console", async () => {
  stubHosts({ local: answers() })
  const { queryClient, location } = await create("session", { route: "/goals?status=active" })
  await starting("session")
  expect(location.url).toBe("/goals?status=active")

  // What the event stream writes: first a session that starts, then one that runs.
  const list = qk.sessions.list("local", { task: "t-new" })
  await waitFor(() => expect(queryClient.getQueryData(list)).toEqual([]))
  act(() => void queryClient.setQueryData(list, [worker({ status: "starting" })]))
  expect(await starting("session")).toBeTruthy()
  act(() => void queryClient.setQueryData(list, [worker({ status: "running" })]))

  await waitFor(() =>
    expect(location.url).toBe("/goals?status=active&session=s-new&tab=terminal&focus=terminal"),
  )
  expect(screen.queryByRole("dialog")).toBeNull()
})

it("opens the console of a goal's orchestrator on the goal's host", async () => {
  stubHosts({
    local: answers(),
    box: answers({ "/v1/sessions": aSessionPage([orchestrator()]) }),
  })
  const { location } = await create("goal", { host: "box" })
  await waitFor(() =>
    expect(location.url).toBe("/goals?host=box&session=s-new&tab=terminal&focus=terminal"),
  )
})

it("shows the task with its reason when the start of a session fails", async () => {
  const failed = { ...TASK, status: "failed", reason: "the agent is not installed" }
  stubHosts({ local: answers({ "/v1/tasks/t-new": failed }) })
  const { location } = await create("session")
  await waitFor(() => expect(location.url).toBe("/goals?task=t-new"))
  expect(warned).toHaveBeenCalledWith(
    "The session did not start",
    expect.objectContaining({ description: "the agent is not installed" }),
  )
})

it("waits through an orchestrator the daemon starts again, and shows the goal once it gives up", async () => {
  stubHosts({
    local: answers({
      "/v1/sessions": aSessionPage([orchestrator({ status: "exited", attention_reason: null })]),
    }),
  })
  const { queryClient, location } = await create("goal", { route: "/skills" })
  await starting("goal")
  const list = qk.sessions.list("local", { goal: "g-new" })
  await waitFor(() => expect(queryClient.getQueryData(list)).toHaveLength(1))
  expect(await starting("goal")).toBeTruthy()

  act(
    () =>
      void queryClient.setQueryData(qk.attention.list("local"), {
        complete: true,
        items: [GAVE_UP],
      }),
  )
  await waitFor(() => expect(location.url).toBe("/goals?goal=g-new"))
  expect(warned).toHaveBeenCalledWith(
    "The goal did not start",
    expect.objectContaining({
      description: "The goal's orchestrator could not start: no such model",
    }),
  )
})

it("waits for the recorded reason of an orchestrator that is flagged before its item is read", async () => {
  const exited = orchestrator({ status: "exited", attention_reason: null })
  let answer: (list: AttentionListDto) => void = () => {}
  let reads = 0
  stubHosts({
    local: answers({
      "/v1/sessions": aSessionPage([exited]),
      "/v1/attention": () =>
        reads++ === 0
          ? jsonResponse(NO_ATTENTION)
          : new Promise<Response>((resolve) => {
              answer = (list) => resolve(jsonResponse(list))
            }),
    }),
  })
  const { queryClient, location } = await create("goal", { route: "/skills" })
  await starting("goal")
  await waitFor(() => {
    expect(queryClient.getQueryData(qk.attention.list("local"))).toEqual(NO_ATTENTION)
    expect(queryClient.getQueryData(qk.sessions.list("local", { goal: "g-new" }))).toHaveLength(1)
  })

  await act(async () =>
    dispatchDomainEvent(queryClient, "local", {
      event: "session_updated",
      data: { ...exited, attention_reason: "disconnected" },
    } satisfies DomainEvent),
  )
  await waitFor(() => expect(reads).toBe(2))
  expect(await starting("goal")).toBeTruthy()
  expect(warned).not.toHaveBeenCalled()

  await act(async () => answer({ complete: true, items: [GAVE_UP] }))
  await waitFor(() => expect(location.url).toBe("/goals?goal=g-new"))
  expect(warned).toHaveBeenCalledWith(
    "The goal did not start",
    expect.objectContaining({ description: GAVE_UP.summary }),
  )
})

it.each([
  ["a list with no session", { "/v1/sessions": aSessionPage([]) }, "New work waits: memory 92 %."],
  [
    "a daemon that does not answer",
    { "/v1/sessions": () => undefined },
    "New work waits: memory 92 %.",
  ],
])(
  "ends the wait after one minute with %s, and shows the goal with its reason",
  async (_, part, reason) => {
    vi.useFakeTimers({ shouldAdvanceTime: true })
    stubHosts({ local: answers(), box: answers(part) }, [LOCAL, heldBox()])
    const { location } = await create("goal", { host: "box" })
    await starting("goal")
    expect(await screen.findByText(reason)).toBeTruthy()

    act(() => void vi.advanceTimersByTime(60_000))
    await waitFor(() => expect(location.url).toBe("/goals?host=box&goal=g-new"))
    expect(warned).toHaveBeenCalledWith(
      "The goal did not start",
      expect.objectContaining({ description: reason }),
    )
  },
)

it("opens nothing by itself once the user leaves the wait", async () => {
  stubHosts({ local: answers() }, [LOCAL, BOX])
  const { queryClient, location } = await create("session")
  await starting("session")
  fireEvent.click(screen.getByRole("button", { name: "Close" }))
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull())
  act(
    () =>
      void queryClient.setQueryData(qk.sessions.list("local", { task: "t-new" }), [
        worker({ status: "running" }),
      ]),
  )
  expect(location.url).toBe("/goals")
})

it("opens the task at once where the user asks for it", async () => {
  stubHosts({ local: answers() })
  const { location } = await create("session")
  await starting("session")
  fireEvent.click(screen.getByRole("button", { name: "Open the task now" }))
  await waitFor(() => expect(location.url).toBe("/goals?task=t-new"))
  expect(warned).not.toHaveBeenCalled()
})
