// @vitest-environment jsdom

/** The fold of the session facts: in the menu of the panel, and remembered. */

import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react"
import { beforeEach, expect, it } from "vitest"
import { useSettingsStore } from "@/stores/settings"
import { latestSource, stubEventSource } from "@/test/event-source"
import { aSession, aTokenUsage } from "@/test/fixtures"
import { daemonFetch, jsonResponse, renderScreen } from "@/test/harness"
import { headerMenuItem } from "@/test/header-menu"
import { stubHosts } from "@/test/hosts"
import { anUpdate, aSnapshot, aTurn } from "@/test/trajectory"

import { SessionDetailView, SessionPanelHeader } from "./session-detail-view"

const session = aSession({ id: "01JSESS0000000000000000001", status: "idle" })

beforeEach(() => {
  localStorage.clear()
  useSettingsStore.setState({ sessionFactsOpen: true })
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

const factsItem = (name: string) => headerMenuItem("More session actions", name)

it("folds and opens the session facts from the menu of the panel", async () => {
  renderPanel()
  expect(screen.getByText("Agent session id")).toBeTruthy()
  expect(screen.queryByRole("button", { name: "Collapse session facts" })).toBeNull()

  fireEvent.click(await factsItem("Collapse session facts"))
  expect(screen.queryByText("Agent session id")).toBeNull()

  await waitFor(() => expect(screen.queryByRole("menu")).toBeNull())
  fireEvent.click(await factsItem("Expand session facts"))
  expect(screen.getByText("Agent session id")).toBeTruthy()
})

it("keeps the fold across a restart of the app", async () => {
  renderPanel()
  fireEvent.click(await factsItem("Collapse session facts"))
  cleanup()

  // A restart: the store starts from its default and reads what was saved.
  const saved = localStorage.getItem("ariadne.settings") ?? ""
  useSettingsStore.setState({ sessionFactsOpen: true })
  localStorage.setItem("ariadne.settings", saved)
  await useSettingsStore.persist.rehydrate()

  renderPanel()
  expect(screen.queryByText("Agent session id")).toBeNull()
  expect(await factsItem("Expand session facts")).toBeTruthy()
})

it("opens the facts when the user has not folded them", async () => {
  renderPanel()
  expect(screen.getByText("Agent session id")).toBeTruthy()
  expect(await factsItem("Collapse session facts")).toBeTruthy()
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

it("holds the seat, the step, the agent, the effort, the mode and the tokens in the open facts, and no host with only local listed", () => {
  renderPanel()
  readFacts()

  const labels = within(document.body)
    .getAllByText(/^(Seat|Step|Host|Agent|Effort|Mode|Tokens|Model|Context)$/)
    .map((one) => one.textContent)
  expect(labels).toEqual(["Seat", "Step", "Agent", "Effort", "Mode", "Tokens"])
  const value = (label: string) => screen.getByText(label).nextElementSibling?.textContent
  expect(value("Seat")).toBe("Reviewer")
  expect(value("Step")).toBe("review")
  expect(value("Agent")).toBe("codex-acp")
  expect(value("Effort")).toBe("high")
  expect(value("Mode")).toBe("Code")
})

it("names the host of the panel in the open facts, whatever the snapshot says", async () => {
  stubHosts({})
  renderPanel("box")
  await waitFor(() => expect(latestSource()).toBeTruthy())
  const { snapshot } = readFacts()
  act(() =>
    latestSource().emit(
      "update",
      anUpdate(2, [{ op: "session_patch", session: { ...snapshot.session, host: "local" } }]),
    ),
  )

  const label = await screen.findByText("Host")
  expect(label.nextElementSibling?.querySelector("[aria-label]")?.getAttribute("aria-label")).toBe(
    "box",
  )
})

it("shows no live fact of the session the panel left", () => {
  const view = renderPanel()
  readFacts()
  expect(screen.getByText("Mode")).toBeTruthy()

  const other = aSession({ id: "01JSESS0000000000000000002", status: "idle" })
  view.rerender(
    <>
      <SessionPanelHeader host="local" session={other} />
      <SessionDetailView host="local" session={other} />
    </>,
  )

  expect(screen.queryByText("Mode")).toBeNull()
})

it("follows the tokens of the trajectory in the open facts", () => {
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

it("shows no fact two times: the model, the context and the cost stay in the console row", async () => {
  renderPanel()
  readFacts()

  // The row of the console holds them, once.
  expect(screen.getAllByLabelText("Model: opus")).toHaveLength(1)
  expect(screen.getAllByLabelText("Context used: 25%")).toHaveLength(1)

  fireEvent.click(await factsItem("Collapse session facts"))
  // Folded, the panel shows no model or tokens of its own.
  expect(screen.getAllByLabelText("Model: opus")).toHaveLength(1)
  expect(screen.queryByText("Tokens")).toBeNull()
  expect(screen.queryByText("build-1")).toBeNull()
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
