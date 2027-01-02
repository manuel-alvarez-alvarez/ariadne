// @vitest-environment jsdom

import { screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { expect, it, vi } from "vitest"

import type { TaskDto } from "@/api"
import { qk, taskRow } from "@/api"
import { dispatchDomainEvent } from "@/events/dispatch"
import {
  aFanOutStep,
  aStep,
  aTask,
  aTaskList,
  aTaskPage,
  aTaskRow,
  aTokenUsage,
} from "@/test/fixtures"
import { daemonFetch, jsonResponse, renderScreen } from "@/test/harness"
import { BOX, LOCAL } from "@/test/hosts"
import { taskListQueryOptions } from "./queries"
import { TaskCard } from "./task-card"
import { TaskSubtasks } from "./task-subtasks"

const PARENT = aTask({ id: "parent", steps: [aFanOutStep()] })
const STEPS = [
  aStep({
    id: "build",
    title: "Build",
    description: "Build the change.",
    skills: ["coding"],
    ranks: [],
  }),
  aStep({
    id: "test",
    title: "Test",
    description: "Test the change.",
    skills: ["testing"],
    ranks: [],
  }),
  aStep({ id: "ship", title: "Ship", description: "Ship it.", skills: [], ranks: [] }),
]

const SESSION = "01JSESSION000000000000001"

function states() {
  return screen.getAllByRole("listitem").map((dot) => dot.getAttribute("data-step-state"))
}

function card(overrides: Partial<TaskDto>) {
  // The whole task is in the cache, as after a look at the card.
  renderScreen(<TaskCard host="local" task={aTaskRow(overrides)} steps={STEPS} />, {
    seed: (client) => {
      const task = aTask(overrides)
      client.setQueryData(qk.tasks.detail("local", task.id), task)
    },
  })
}

it.each([
  [{ status: "pending", depends_on: ["a", "b"] }, "Waits for 2 tasks"],
  [{ status: "ready", depends_on: ["a"] }, "Waits for 1 task"],
  [{ status: "pending", depends_on: [] }, "Waits"],
  [{ status: "failed", reason: "boom" }, "Failed"],
  [{ status: "cancelled" }, "Cancelled"],
  [{ status: "in_progress", stalled: true }, "Stalled"],
] as [Partial<TaskDto>, string][])("shows the state badge %#", (overrides, label) => {
  card(overrides)
  expect(screen.getByText(label)).toBeTruthy()
})

it("shows no state badge for a task under way", () => {
  card({ status: "in_progress", step: "test" })
  for (const label of ["Waits", "Failed", "Stalled", "Cancelled", "In progress"]) {
    expect(screen.queryByText(label)).toBeNull()
  }
  expect(screen.getByRole("link").textContent).not.toContain("claude-agent-acp:claude-sonnet-5")
  expect(
    document.getElementById(screen.getByRole("link").getAttribute("aria-describedby") ?? "")
      ?.textContent,
  ).toContain("Current step Test")
})

it("shows the colored remote host and its unreachable state", () => {
  renderScreen(
    <TaskCard
      host="local"
      task={aTaskRow({ host: "box", host_unreachable: true })}
      steps={STEPS}
    />,
    {
      seed: (client) => client.setQueryData(qk.hosts.list(), [LOCAL, { ...BOX, color: "blue" }]),
    },
  )
  const label = screen.getByRole("img", { name: "box" })
  expect(label.getAttribute("data-host-color")).toBe("blue")
  expect(label.getAttribute("title")).toBe("Host box cannot be reached; progress may be stale")
  expect(label.className).toContain("truncate")
  const described = screen.getByRole("link").getAttribute("aria-describedby") ?? ""
  expect(document.getElementById(described)?.textContent).toContain("Host box cannot be reached")
})

it("does not show a label for the local host", () => {
  card({ host: "local" })
  expect(screen.queryByRole("img", { name: "local" })).toBeNull()
})

it("updates the host label of a subtask from task_updated without a reload", async () => {
  const task = aTask({ parent_id: PARENT.id, host: "box", host_unreachable: false })
  const options = taskListQueryOptions("local", { parent: PARENT.id })
  const { queryClient } = renderScreen(<TaskSubtasks host="local" task={PARENT} steps={[]} />, {
    seed: (client) => {
      client.setQueryData(options.queryKey, aTaskList(aTaskPage([task])))
      client.setQueryData(qk.hosts.list(), [LOCAL, { ...BOX, color: "blue" }])
    },
  })
  expect(screen.getByRole("img", { name: "box" }).getAttribute("data-host-color")).toBe("blue")

  const moved = { ...task, host: "elsewhere", host_unreachable: true }
  daemonFetch.mockImplementation((input: Request | string | URL) => {
    const url = new URL(
      typeof input === "string" || input instanceof URL ? input : input.url,
      "http://x",
    )
    return Promise.resolve(jsonResponse(url.pathname === "/v1/tasks" ? aTaskPage([moved]) : []))
  })
  dispatchDomainEvent(queryClient, "local", {
    event: "task_updated",
    data: { task: moved, transition: null },
  })
  await waitFor(() => {
    expect(screen.queryByRole("img", { name: "box" })).toBeNull()
    expect(screen.getByRole("img", { name: "elsewhere" }).getAttribute("title")).toBe(
      "Host elsewhere cannot be reached; progress may be stale",
    )
  })
})

it("shows the current staffed model and compact task token totals", () => {
  card({
    status: "in_progress",
    step: "build",
    agents: [
      {
        id: "a1",
        step: "build",
        skills: ["coding"],
        model: "codex-acp:a-very-long-model-name",
        effort: "high",
      },
    ],
    usage: {
      total: aTokenUsage({ input_tokens: 1234, cached_input_tokens: 300, output_tokens: 56 }),
      agents: [],
    },
  })
  expect(screen.queryByText("codex-acp:a-very-long-model-name")).toBeNull()
  expect(
    document.getElementById(screen.getByRole("link").getAttribute("aria-describedby") ?? "")
      ?.textContent,
  ).toContain("Current model codex-acp:a-very-long-model-name")
  expect(screen.getByText("Build", { selector: "span.truncate" })).toBeTruthy()
  expect(screen.getByText("1.2k")).toBeTruthy()
  expect(screen.getByText("56")).toBeTruthy()
})

it("shows the cost beside the tokens of a card, and says it to the link's description", () => {
  const spent = aTokenUsage({ input_tokens: 10, output_tokens: 5, cost_usd: 1.42 })
  card({
    status: "in_progress",
    step: "build",
    agents: [],
    usage: {
      total: { ...spent, cost_estimated: true },
      agents: [{ agent_id: "a1", skills: [], step: "build", usage: spent }],
    },
  })
  const link = screen.getByRole("link")
  expect(screen.getByText("~$1.42")).toBeTruthy()
  const description = document.getElementById(link.getAttribute("aria-describedby") ?? "")
  expect(description?.textContent).toContain("build usage: 10 input, 5 output, cost $1.42")
  expect(description?.textContent).toContain(
    "Task tokens: 10 input, 5 output, estimated cost ~$1.42",
  )
})

it("shows no cost figure on a card whose cost is empty", () => {
  card({ status: "in_progress", step: "build" })
  expect(screen.getByRole("link").parentElement?.textContent).not.toContain("$")
  expect(screen.getByRole("link").parentElement?.textContent).not.toContain("cost")
})

it.each(["finished", "cancelled"] as const)(
  "shows token totals and the workflow without a model for %s tasks",
  (status) => {
    card({
      status,
      usage: { total: aTokenUsage(), agents: [] },
    })
    expect(screen.getAllByText("0").length).toBeGreaterThan(0)
    expect(screen.queryByText("claude-agent-acp:claude-sonnet-5")).toBeNull()
    expect(screen.getByRole("list", { name: "Workflow steps" })).toBeTruthy()
  },
)

it("puts a failed task's reason in its badge tooltip", async () => {
  card({ status: "failed", reason: "the build broke" })
  await userEvent.setup({ delay: null }).hover(screen.getByText("Failed"))
  expect((await screen.findAllByText("the build broke")).length).toBeGreaterThan(0)
})

it("draws a check before the current step, a mark on it and rings after", () => {
  card({ status: "in_progress", step: "test" })
  expect(states()).toEqual(["done", "current", "ahead"])
  const [first, second] = screen.getAllByRole("listitem")
  expect(first?.querySelector("svg.lucide-check")).toBeTruthy()
  expect(second?.getAttribute("aria-current")).toBe("step")
  expect(second?.querySelector("svg.lucide-check")).toBeNull()
})

it("keeps the workflow track for a finished task, every step done", () => {
  card({ status: "finished", step: null })
  expect(states()).toEqual(["done", "done", "done"])
})

it("draws every dot as a ring for a task with no step", () => {
  card({ status: "pending", step: null })
  expect(states()).toEqual(["ahead", "ahead", "ahead"])
})

it("tells the step, its agent and its session in a dot's tooltip", async () => {
  card({
    status: "in_progress",
    step: "build",
    agents: [
      {
        id: "a1",
        step: "build",
        skills: ["coding", "testing"],
        model: "codex-acp:o3",
        effort: "high",
        session_id: SESSION,
      },
    ],
  })
  await userEvent
    .setup({ delay: null })
    .hover(within(screen.getAllByRole("listitem")[0] as HTMLElement).getByLabelText("Build"))
  expect(await screen.findByText("Build the change.")).toBeTruthy()
  expect(screen.getByText("codex-acp:o3 @ high")).toBeTruthy()
  expect(screen.getByText("coding, testing")).toBeTruthy()
  expect(screen.getByRole("link", { name: /^session …/ })).toBeTruthy()
})

it("says none staffed for a step with no agent", async () => {
  card({ status: "in_progress", step: "build", agents: [] })
  await userEvent
    .setup({ delay: null })
    .hover(within(screen.getAllByRole("listitem")[2] as HTMLElement).getByLabelText("Ship"))
  expect(await screen.findByText("none staffed")).toBeTruthy()
})

it("links the pull request between the token figure and the time, and takes one tab stop", () => {
  card({ pr_url: "https://github.com/o/r/pull/7" })
  const pr = screen.getByRole("link", { name: /^Pull request #7\b/ })
  expect(pr.getAttribute("href")).toBe("https://github.com/o/r/pull/7")
  expect(pr.getAttribute("tabindex")).toBe("-1")
  expect(document.querySelector("time")).toBeTruthy()
  // The link's row holds an invisible slot between the figure and the time;
  // the figure is the flexible part, the slot and the time never shrink.
  const row = document.querySelector("[data-pr-slot]")?.parentElement as HTMLElement
  expect(row.children).toHaveLength(3)
  expect(row.children[0]?.className).toContain("flex-1")
  // Both end items shrink and the link is capped, so a narrow card cuts the
  // figure first and then bounds the two, rather than overflowing.
  expect(row.children[1]?.className).toContain("max-w-[40%]")
  expect(row.children[1]?.className).toContain("shrink")
  expect(row.children[1]?.className).not.toContain("shrink-0")
  expect(row.children[2]?.className).toContain("shrink")
  expect(row.children[2]?.className).not.toContain("shrink-0")
  expect(pr.parentElement?.className).toContain("bottom-1.5")
  const links = screen.getAllByRole("link")
  expect(links.filter((link) => link.getAttribute("tabindex") !== "-1")).toHaveLength(1)
})

it("sizes the slot like the link, for a URL with no request number", () => {
  card({ pr_url: "https://github.com/o/r/pull/123abc" })
  const pr = screen.getByRole("link", { name: /^Pull request/ })
  expect(pr.textContent).toBe("PR")
  expect(document.querySelector("[data-pr-slot]")?.textContent).toBe("PR")
})

it("shows no pull request link without a pr_url, and no branch", () => {
  card({ pr_url: null })
  expect(screen.queryByRole("link", { name: "Pull request" })).toBeNull()
  expect(screen.queryByText(/wire-the-sessions/)).toBeNull()
})

it("keeps a long workflow on one line and folds its far steps", () => {
  const many = Array.from({ length: 12 }, (_, i) =>
    aStep({
      id: `s${i}`,
      title: `S${i}`,
      description: "",
      skills: [],
      ranks: [],
    }),
  )
  renderScreen(<TaskCard host="local" task={aTaskRow({ step: "s11" })} steps={many} />)
  const track = screen.getByRole("list", { name: "Workflow steps" })
  expect(within(track).getAllByRole("listitem")).toHaveLength(12)
  expect(track.className).toContain("flex-nowrap")
  expect(track.className).toContain("overflow-hidden")
  expect(within(track).getAllByRole("listitem")[0]?.className).toContain("hidden")
})

it("shows the latest of the task's update and its sessions' activity", () => {
  renderScreen(
    <TaskCard
      host="local"
      task={{
        ...aTaskRow({ updated_at: "2026-01-01T00:00:00Z" }),
        last_activity_at: "2026-02-01T00:00:00Z",
      }}
      steps={STEPS}
    />,
  )
  expect(document.querySelector("time")?.getAttribute("datetime")).toBe("2026-02-01T00:00:00Z")
})

it("falls back to the task's update without session activity", () => {
  renderScreen(
    <TaskCard host="local" task={aTaskRow({ updated_at: "2026-01-01T00:00:00Z" })} steps={STEPS} />,
  )
  expect(document.querySelector("time")?.getAttribute("datetime")).toBe("2026-01-01T00:00:00Z")
})

it("lists the folded steps in the fold marker's tooltip", async () => {
  const many = Array.from({ length: 8 }, (_, i) =>
    aStep({
      id: `s${i}`,
      title: `S${i}`,
      description: `Does ${i}.`,
      skills: [],
      ranks: [],
    }),
  )
  renderScreen(
    <TaskCard host="local" task={aTaskRow({ status: "in_progress", step: "s7" })} steps={many} />,
  )
  await userEvent.setup({ delay: null }).hover(screen.getByLabelText("6 more steps"))
  expect(await screen.findByText("Does 0.")).toBeTruthy()
})

it("hovers the token figure into Input, Output and a row per step, with no tab stop inside the link", async () => {
  card({
    status: "in_progress",
    step: "build",
    agents: [],
    usage: {
      total: aTokenUsage({ input_tokens: 1234, cached_input_tokens: 300, output_tokens: 56 }),
      agents: [
        {
          agent_id: "a1",
          skills: [],
          step: "build",
          usage: aTokenUsage({ input_tokens: 1234, cached_input_tokens: 300, output_tokens: 56 }),
        },
      ],
    },
  })
  const link = screen.getByRole("link")
  expect(link.querySelectorAll("[tabindex]:not([tabindex='-1'])").length).toBe(0)
  await userEvent.setup({ delay: null }).hover(screen.getByText("1.2k"))
  expect((await screen.findAllByText("Input")).length).toBeGreaterThan(0)
  expect(screen.getAllByText("Output").length).toBeGreaterThan(0)
  expect(screen.getAllByText("Build").length).toBeGreaterThan(0)
})

it.each([
  ["finished", "border-status-done/40"],
  ["cancelled", "border-muted-foreground/40"],
  ["failed", "border-status-danger/40"],
] as const)("outlines a %s task with its status color", (status, border) => {
  card({ status })
  expect(screen.getByRole("link").parentElement?.classList.contains(border)).toBe(true)
})

it("anchors task usage and activity at the bottom of the card", () => {
  card({ title: "A task with a long title" })
  const link = screen.getByRole("link")
  expect(link.classList.contains("h-full")).toBe(true)
  expect(link.querySelector(".mt-auto")?.textContent).toContain("0")
})

it("links a local card to its panel and a remote card to its panel on its host", () => {
  renderScreen(
    <>
      <TaskCard
        host="local"
        task={aTaskRow({ id: "t-local", title: "Local card" })}
        steps={STEPS}
      />
      <TaskCard host="box" task={aTaskRow({ id: "t-box", title: "Remote card" })} steps={STEPS} />
    </>,
  )
  expect(screen.getByRole("link", { name: /Local card/ })).toBeTruthy()
  expect(screen.getByRole("link", { name: /Remote card/ }).getAttribute("href")).toContain(
    "host=box&task=t-box",
  )
})

it("labels a projected task by worker identity and keeps the source route", async () => {
  const worker = aTask({
    host: "gpu",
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
  const gpu = { ...BOX, name: "gpu", endpoint: "http://gpu.test:7676", color: "red" as const }
  const { stubHosts } = await import("@/test/hosts")
  stubHosts(
    {
      local: { "/v1/remote-tasks/protocol": { protocol: "remote-tasks-v1", daemon_id: "worker" } },
      box: { "/v1/remote-tasks/protocol": { protocol: "remote-tasks-v1", daemon_id: "source" } },
      at: {
        "http://gpu.test:7676": {
          "/v1/remote-tasks/protocol": { protocol: "remote-tasks-v1", daemon_id: "unrelated" },
        },
      },
    },
    [LOCAL, BOX, gpu],
  )
  renderScreen(<TaskCard host="box" task={taskRow(worker)} steps={STEPS} />)
  expect(await screen.findByRole("img", { name: "local" })).toBeTruthy()
  expect(screen.queryByText("gpu")).toBeNull()
  expect(screen.getByRole("link").getAttribute("href")).toContain("host=box")
})

it("labels an unknown execution owner as unconfigured after identities resolve", async () => {
  const { stubHosts } = await import("@/test/hosts")
  stubHosts(
    { local: { "/v1/remote-tasks/protocol": { protocol: "remote-tasks-v1", daemon_id: "other" } } },
    [LOCAL],
  )
  const task = aTask({
    host: "gpu",
    execution_context: {
      source_parent: null,
      source_daemon_id: "source",
      execution_owner: "unknown-worker",
      workflow: { name: "saved", steps: [] },
      revision: 1,
      authorized: true,
      authorized_revision: 1,
    },
  })
  renderScreen(<TaskCard host="box" task={taskRow(task)} steps={STEPS} />)
  expect(await screen.findByText("Unconfigured worker")).toBeTruthy()
  expect(screen.queryByText("gpu")).toBeNull()
})

it("shows why a task waits on a held host, in the daemon's words", () => {
  const reason = "Waiting: host box is over capacity (memory 92 %)"
  card({ status: "ready", reason })
  expect(screen.getByText(reason)).toBeTruthy()
  expect(
    document.getElementById(screen.getByRole("link").getAttribute("aria-describedby") ?? "")
      ?.textContent,
  ).toContain(reason)
})

it("shows no wait line for a task that has not been held", () => {
  card({ status: "ready", reason: null })
  expect(document.querySelector("[data-task-wait]")).toBeNull()
})

it("keeps the reason of a failed task in the badge hint, not on a wait line", () => {
  card({ status: "failed", reason: "the build broke" })
  expect(document.querySelector("[data-task-wait]")).toBeNull()
})

function stackedCard(stacked_on: string[], titles: Record<string, string>) {
  renderScreen(
    <TaskCard host="local" task={aTaskRow({ status: "in_progress", stacked_on })} steps={STEPS} />,
    {
      seed: (client) => {
        for (const [id, title] of Object.entries(titles)) {
          client.setQueryData(qk.tasks.detail("local", id), aTask({ id, title }))
        }
      },
    },
  )
}

it("shows a Stacked on badge with the upstream title", async () => {
  stackedCard(["up-1"], { "up-1": "Lay the schema" })
  const badge = await screen.findByRole("group", { name: "Stacked on Lay the schema" })
  expect(badge.textContent).toBe("Stacked on Lay the schema")
})

it("shows the first upstream title and a count of the others, with the full list as its name", async () => {
  stackedCard(["up-1", "up-2", "up-3"], {
    "up-1": "Lay the schema",
    "up-2": "Add the routes",
    "up-3": "Wire the screen",
  })
  const badge = await screen.findByRole("group", {
    name: "Stacked on Lay the schema, Add the routes, Wire the screen",
  })
  expect(badge.textContent).toBe("Stacked on Lay the schema +2")
})

it("shows no Stacked on badge when the task is stacked on nothing", () => {
  card({ status: "in_progress", stacked_on: [] })
  expect(screen.queryByText(/Stacked on/)).toBeNull()
})

it("drops the Stacked on badge when task_updated empties stacked_on", async () => {
  const task = aTask({ parent_id: PARENT.id, stacked_on: ["up-1"] })
  const options = taskListQueryOptions("local", { parent: PARENT.id })
  const { queryClient } = renderScreen(<TaskSubtasks host="local" task={PARENT} steps={[]} />, {
    seed: (client) => {
      client.setQueryData(options.queryKey, aTaskList(aTaskPage([task])))
      client.setQueryData(qk.tasks.detail("local", "up-1"), aTask({ id: "up-1", title: "Lay it" }))
    },
  })
  await screen.findByText("Stacked on Lay it")
  const updated = { ...task, stacked_on: [] }
  daemonFetch.mockImplementation((input: Request | string | URL) => {
    const url = new URL(
      typeof input === "string" || input instanceof URL ? input : input.url,
      "http://x",
    )
    return Promise.resolve(jsonResponse(url.pathname === "/v1/tasks" ? aTaskPage([updated]) : []))
  })
  dispatchDomainEvent(queryClient, "local", {
    event: "task_updated",
    data: { task: updated, transition: null },
  })
  await waitFor(() => expect(screen.queryByText(/Stacked on/)).toBeNull())
})

const SHARED_STEPS = [
  STEPS[0] as (typeof STEPS)[number],
  aStep({
    id: "fix",
    title: "Fix",
    description: "Fix it.",
    skills: [],
    ranks: [],
    session: "build",
  }),
]

function sharedCard(host = "local", taskHost?: string, route = "/tasks?task=t0") {
  const task = aTask({
    id: "t1",
    host: taskHost ?? host,
    status: "in_progress",
    step: "fix",
    agents: [
      {
        id: "a1",
        step: "build",
        skills: ["coding"],
        model: "codex-acp:o3",
        effort: "high",
        session_id: SESSION,
      },
    ],
  })
  renderScreen(<TaskCard host={host} task={taskRow(task)} steps={SHARED_STEPS} />, {
    route,
    seed: (client) => client.setQueryData(qk.tasks.detail(host, task.id), task),
  })
}

it("opens the shared session under the card's task, not the task of the open panel", async () => {
  sharedCard()
  await userEvent
    .setup({ delay: null })
    .hover(within(screen.getAllByRole("listitem")[1] as HTMLElement).getByLabelText("Fix"))
  const link = await screen.findByRole("link", { name: /^session …/ })
  expect(link.getAttribute("href")).toContain("task=t1")
  expect(link.getAttribute("href")).toContain(`session=${SESSION}`)
})

it("opens the shared session on the host of the card's own panel link", async () => {
  sharedCard("source", "worker")
  await userEvent
    .setup({ delay: null })
    .hover(within(screen.getAllByRole("listitem")[1] as HTMLElement).getByLabelText("Fix"))
  const link = await screen.findByRole("link", { name: /^session …/ })
  expect(link.getAttribute("href")).toContain("host=source")
  expect(link.getAttribute("href")).not.toContain("host=worker")
})

it("pushes the shared session link where no panel is open", async () => {
  const user = userEvent.setup({ delay: null })
  sharedCard("local", "local", "/tasks")
  await user.hover(within(screen.getAllByRole("listitem")[1] as HTMLElement).getByLabelText("Fix"))
  const push = vi.spyOn(window.history, "pushState")
  const link = await screen.findByRole("link", { name: /^session …/ })
  link.click()
  await waitFor(() => expect(window.location.search).toContain("task=t1"))
  expect(push).toHaveBeenCalledTimes(1)
  push.mockRestore()
})

it("describes a shared column by its owner's agent for a screen reader", () => {
  sharedCard()
  const hints = document.querySelector("p.sr-only")?.textContent ?? ""
  expect(hints).toContain("Step Fix: Fix it.; shares Build; codex-acp:o3 @ high")
  expect(hints).not.toContain("none staffed")
})
