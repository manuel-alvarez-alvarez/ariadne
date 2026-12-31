// @vitest-environment jsdom

/** The facts of a session, its host in the heading, and what the view says of a wait. */

import { act, fireEvent, screen, waitFor, within } from "@testing-library/react"
import { beforeEach, expect, it } from "vitest"
import { qk } from "@/api"
import { useSettingsStore } from "@/stores/settings"
import { latestSource, stubEventSource } from "@/test/event-source"
import { factLabels, factsOf, isWide } from "@/test/facts"
import { aGoal, aSession, aTask, aTokenUsage } from "@/test/fixtures"
import { daemonFetch, jsonResponse, renderScreen } from "@/test/harness"
import { headerMenuItem } from "@/test/header-menu"
import { stubHosts } from "@/test/hosts"
import { anUpdate, aSnapshot, aTurn } from "@/test/trajectory"

import { SessionDetailView, SessionPanelHeader } from "./session-detail-view"

const session = aSession({ id: "01JSESS0000000000000000001", status: "idle" })

beforeEach(() => {
  localStorage.clear()
  stubEventSource()
  daemonFetch.mockImplementation(async () => jsonResponse([]))
})

function renderPanel(host = "local", shown = session) {
  return renderScreen(
    <>
      <SessionPanelHeader host={host} session={shown} />
      <SessionDetailView host={host} session={shown} />
    </>,
  )
}

it("lists every fact of a session that has them, in one order", () => {
  const task = aTask()
  const goal = aGoal()
  const shown = {
    ...session,
    pull_request_id: "pull-42",
    step: "build",
    switched_from: "01JSESS0000000000000000009",
    worktree_path: "/home/me/.ariadne/worktrees/fix-the-board",
    internal_session_id: "agent-session-1",
    attention_reason: "waiting_input" as const,
    attention_since: "2026-10-01T00:00:00Z",
  }
  renderScreen(<SessionDetailView host="local" session={shown} />, {
    seed: (client) => {
      client.setQueryData(qk.tasks.detail("local", task.id), task)
      client.setQueryData(qk.goals.detail("local", goal.id), goal)
    },
  })

  expect(factLabels()).toEqual([
    "Goal",
    "Task",
    "Pull request",
    "Step",
    "Model",
    "Continues",
    "Directory",
    "Agent session id",
    "Tokens",
    "Needs attention since",
  ])
  const facts = factsOf()
  expect(isWide(facts.get("Directory"))).toBe(true)
  for (const [label, copy] of [
    ["Continues", "Copy continued session id"],
    ["Directory", "Copy working directory"],
    ["Agent session id", "Copy agent session id"],
  ] as const) {
    const value = facts.get(label) as HTMLElement
    expect(value.querySelector(".font-mono")).toBeTruthy()
    expect(within(value).getByRole("button", { name: copy })).toBeTruthy()
  }
  expect(facts.get("Pull request")?.querySelector(".lucide-git-pull-request")).toBeTruthy()
  for (const label of ["Goal", "Task", "Continues"]) {
    const link = within(factsOf().get(label) as HTMLElement).getByRole("link")
    expect(link.className).toContain("hover:underline")
  }
})

it("always shows the facts, whatever an earlier release saved", async () => {
  // What a release with the fold saved.
  localStorage.setItem(
    "ariadne.settings",
    JSON.stringify({ state: { sessionFactsOpen: false }, version: 1 }),
  )
  await useSettingsStore.persist.rehydrate()
  renderPanel()

  expect(screen.getByText("Tokens")).toBeTruthy()
  await headerMenuItem("More session actions", "Open console")
  expect(screen.queryByRole("menuitem", { name: /session facts/ })).toBeNull()
})

it("shows no fact that has no value", () => {
  renderPanel("local", { ...session, goal_id: null, task_id: null })

  expect(factLabels()).toEqual(["Model", "Tokens"])
  expect(factsOf().get("Tokens")?.textContent).toContain("0 in")
})

function readFacts() {
  const source = latestSource()
  const snapshot = aSnapshot([aTurn()])
  snapshot.session = {
    ...snapshot.session,
    seat: "reviewer",
    step: "review",
    host: "build-1",
    agent: "codex-acp",
    model: "opus",
    effort: "high",
    mode: { current_id: "code", available: [{ id: "code", name: "Code" }] },
    context: { used: 50_000, size: 200_000 },
    cost: { amount: 0.42, currency: "USD" },
  }
  act(() => {
    source.succeed()
    source.emit("snapshot", snapshot)
  })
  return { source, snapshot }
}

it("shows the agent, the model and the effort of the trajectory as one fact", () => {
  renderPanel()
  expect(factsOf().get("Model")?.textContent).toBe("claude-agent-acp:claude-sonnet-5")
  readFacts()

  const facts = factsOf()
  expect(facts.get("Model")?.textContent).toBe("codex-acp:opus @ high")
  expect(facts.get("Step")?.textContent).toBe("review")
  for (const label of ["Seat", "Host", "Mode", "Agent", "Effort"])
    expect(facts.has(label)).toBe(false)
})

it("names the host of the panel in the heading, whatever the snapshot says", async () => {
  stubHosts({})
  renderPanel("box")
  await waitFor(() => expect(latestSource()).toBeTruthy())
  readFacts()

  const icon = await screen.findByRole("img", { name: "box" })
  expect(icon.closest('[data-slot="pane-header"]')).toBeTruthy()
  expect(factsOf().has("Host")).toBe(false)
})

it("names no host in the heading with only local listed", () => {
  renderPanel()

  expect(document.querySelector('[data-slot="host-icon"]')).toBeNull()
})

it("shows no live fact of the session the panel left", () => {
  const view = renderPanel()
  readFacts()
  expect(factsOf().get("Step")?.textContent).toBe("review")

  const other = aSession({ id: "01JSESS0000000000000000002", status: "idle" })
  view.rerender(
    <>
      <SessionPanelHeader host="local" session={other} />
      <SessionDetailView host="local" session={other} />
    </>,
  )

  expect(factsOf().has("Step")).toBe(false)
  expect(factsOf().get("Model")?.textContent).toBe("claude-agent-acp:claude-sonnet-5")
})

it("follows the tokens of the trajectory in the facts", () => {
  renderPanel()
  const { source, snapshot } = readFacts()
  const tokens = () => screen.getByText("Tokens").nextElementSibling?.textContent ?? ""
  const before = tokens()

  act(() =>
    source.emit(
      "update",
      anUpdate(2, [
        {
          op: "session_patch",
          session: {
            ...snapshot.session,
            usage: aTokenUsage({
              input_tokens: 123_000,
              output_tokens: 45_000,
              cached_input_tokens: 0,
            }),
          },
        },
      ]),
    ),
  )
  expect(tokens()).not.toBe(before)
  expect(tokens()).toContain("123k")
})

it("shows the cost beside the tokens of the session panel", () => {
  renderPanel("local", { ...session, usage: aTokenUsage({ cost_usd: 1.42 }) })

  expect(screen.getByText("Tokens").nextElementSibling?.textContent).toContain("out, cost $1.42")
})

it("keeps the context and the cost of the turn in the console row alone", () => {
  renderPanel()
  readFacts()

  expect(screen.getAllByLabelText("Context used: 25%")).toHaveLength(1)
  expect(factsOf().has("Context")).toBe(false)
  expect(factsOf().has("Cost")).toBe(false)
})

it("says a session that waits for a login needs a login", () => {
  renderPanel("local", { ...session, status: "running", attention_reason: "waiting_input" })
  const snapshot = aSnapshot([aTurn()])

  act(() => {
    latestSource().succeed()
    latestSource().emit("snapshot", {
      ...snapshot,
      session: { ...snapshot.session, login: { methods: [] } },
    })
  })

  expect(screen.getByText(/login methods in the console below/)).toBeTruthy()
})

it("says on the activity tab that a session waits for a login", async () => {
  const snapshot = aSnapshot([aTurn()])
  daemonFetch.mockImplementation(async (input: Request | string | URL) => {
    const { pathname } = new URL(input instanceof Request ? input.url : input)
    return jsonResponse(
      pathname === `/v1/sessions/${session.id}/trajectory`
        ? { ...snapshot, session: { ...snapshot.session, login: { methods: [] } } }
        : [],
    )
  })

  renderScreen(
    <SessionDetailView
      host="local"
      session={{ ...session, status: "running", attention_reason: "waiting_input" }}
    />,
    { route: "/sessions?tab=activity" },
  )

  expect(await screen.findByText(/login methods in the console below/)).toBeTruthy()
})

it("has a Plan tab for the orchestrator of a goal alone", () => {
  const goalId = "01JGOAL0000000000000000001"
  const view = renderScreen(
    <SessionDetailView
      host="local"
      session={{ ...session, seat: "orchestrator", goal_id: goalId, task_id: null }}
    />,
  )
  fireEvent.click(screen.getByRole("tab", { name: "Plan" }))
  expect(view.location.url).toBe("/?tab=plan")
  expect(screen.getByLabelText("Loading the plan document")).toBeTruthy()

  // The same URL on another seat reads as the console.
  view.rerender(
    <SessionDetailView host="local" session={{ ...session, seat: "agent", goal_id: goalId }} />,
  )
  expect(screen.queryByRole("tab", { name: "Plan" })).toBeNull()
  expect(screen.getByRole("tab", { name: "Console" }).getAttribute("aria-selected")).toBe("true")
})

it.each([
  [
    "long",
    "Draw every facts block in one design and remove the collapse option",
    "-with-a-long-name",
  ],
  ["short", "Draw the facts", ""],
])("gives a %s title and model pin the width of its length", (length, title, suffix) => {
  const task = aTask({ title })
  const goal = aGoal({ title })
  renderScreen(
    <SessionDetailView
      host="local"
      session={{ ...session, model: `claude-agent-acp:sonnet${suffix}`, effort: "high" }}
    />,
    {
      seed: (client) => {
        client.setQueryData(qk.tasks.detail("local", task.id), task)
        client.setQueryData(qk.goals.detail("local", goal.id), goal)
      },
    },
  )

  const facts = factsOf()
  for (const label of ["Goal", "Task", "Model"])
    expect(isWide(facts.get(label))).toBe(length === "long")
  // A title is never cut: it wraps.
  expect(within(facts.get("Task") as HTMLElement).getByText(title).className).not.toContain(
    "truncate",
  )
})
