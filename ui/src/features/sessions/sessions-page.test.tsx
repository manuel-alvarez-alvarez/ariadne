// @vitest-environment jsdom

import { screen, within } from "@testing-library/react"
import { beforeEach, expect, it } from "vitest"

import { aSession, aSessionPage, aTask, aTokenUsage } from "@/test/fixtures"
import { daemonFetch, jsonResponse, renderScreen } from "@/test/harness"
import { TestPageHeader } from "@/test/page-header"

import { SessionsPage } from "./sessions-page"

const AGENT_A = "claude-agent-acp:claude-sonnet-5"
const AGENT_B = "codex-acp:gpt-6"

const BUILD = aSession({
  id: "01JSESS0000000000000000001",
  task_id: "01JTASK0000000000000000001",
  model: AGENT_A,
  worktree_path: "/work/alpha/build",
  last_activity_at: "2026-11-10T12:00:00Z",
  usage: aTokenUsage({ cost_usd: 1.42, cost_estimated: true }),
})
const DOCS = aSession({
  id: "01JSESS0000000000000000002",
  task_id: "01JTASK0000000000000000002",
  model: AGENT_B,
  worktree_path: "/work/beta/docs",
  last_activity_at: "2026-11-01T12:00:00Z",
})

beforeEach(() => {
  daemonFetch.mockImplementation((input: Request | string | URL, init?: RequestInit) => {
    const request = input instanceof Request ? input : new Request(input, init)
    const { pathname } = new URL(request.url)
    if (pathname === "/v1/sessions")
      return Promise.resolve(jsonResponse(aSessionPage([BUILD, DOCS])))
    if (pathname === "/v1/tasks") {
      return Promise.resolve(
        jsonResponse([
          aTask({ id: BUILD.task_id ?? "", title: "Build the parser" }),
          aTask({ id: DOCS.task_id ?? "", title: "Write the docs" }),
        ]),
      )
    }
    return Promise.resolve(jsonResponse([]))
  })
})

async function shownTitles(route: string): Promise<{ build: boolean; docs: boolean }> {
  renderScreen(<SessionsPage />, { route })
  await screen.findByText(/ of 2 sessions/)
  return {
    build: screen.queryByRole("row", { name: "Build the parser" }) !== null,
    docs: screen.queryByRole("row", { name: "Write the docs" }) !== null,
  }
}

it("lists every Ariadne session when no filter is set", async () => {
  expect(await shownTitles("/sessions")).toEqual({ build: true, docs: true })
})

it("shows the cost beside the tokens of a session, and no figure for an empty one", async () => {
  renderScreen(<SessionsPage />, { route: "/sessions" })
  const build = await screen.findByRole("row", { name: "Build the parser" })
  expect(within(build).getByText("~$1.42")).toBeTruthy()
  expect(build.textContent).toContain("out, estimated cost ~$1.42")
  const docs = screen.getByRole("row", { name: "Write the docs" })
  expect(docs.textContent).not.toContain("$")
  expect(docs.textContent).not.toContain("cost")
})

it("narrows the rows to the sessions of one agent", async () => {
  expect(await shownTitles("/sessions?agent=codex-acp")).toEqual({ build: false, docs: true })
})

it("narrows the rows to the sessions under a directory", async () => {
  expect(await shownTitles("/sessions?dir=/work/alpha")).toEqual({ build: true, docs: false })
})

it("narrows the rows to the sessions active since a day", async () => {
  expect(await shownTitles("/sessions?since=2026-11-05")).toEqual({ build: true, docs: false })
})

it("narrows the rows to the sessions active until a day", async () => {
  expect(await shownTitles("/sessions?until=2026-11-02")).toEqual({ build: false, docs: true })
})

it("narrows the rows to the titles a search matches, ignoring case", async () => {
  expect(await shownTitles("/sessions?q=PARSER")).toEqual({ build: true, docs: false })
})

it("starts no session of its own", async () => {
  renderScreen(<SessionsPage />, { route: "/sessions" })
  await screen.findByText(/ of 2 sessions/)
  expect(screen.queryByRole("button", { name: /new session/i })).toBeNull()
})

it("places the Sessions search, filters, clear button and count in the header", async () => {
  renderScreen(
    <TestPageHeader>
      <SessionsPage />
    </TestPageHeader>,
    { route: "/sessions?q=build" },
  )

  const header = within(screen.getByRole("banner"))
  expect(header.getByRole("textbox", { name: "Search titles" })).toHaveProperty("value", "build")
  for (const name of ["agent", "status", "seat", "directory", "activity"]) {
    expect(header.getByRole("button", { name: `Filter by ${name}` })).toBeTruthy()
  }
  expect(header.getByRole("button", { name: "Clear filters" })).toBeTruthy()
  expect(header.getByLabelText("Loading session count")).toBeTruthy()
  expect(await header.findByText("1 of 2 sessions")).toBeTruthy()
})
