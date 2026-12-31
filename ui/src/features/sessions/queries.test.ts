// @vitest-environment jsdom

import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { act, renderHook } from "@testing-library/react"
import { createElement, type ReactNode } from "react"
import { expect, it } from "vitest"

import { qk, type SessionPages, sessionTotal } from "@/api"
import { dispatchDomainEvent } from "@/events/dispatch"
import { aSession, aSessionList, aSessionPage } from "@/test/fixtures"
import { daemonFetch, errorResponse, jsonResponse } from "@/test/harness"

import { sessionsQueryOptions, useKillSession } from "./queries"

const FIRST = aSession({ id: "01JSESS000000000000000FIRST", worktree_path: "/tmp/wt" })
const SECOND = aSession({ id: "01JSESS00000000000000SECOND" })

/** The query of every `GET /v1/sessions` the test made, oldest first. */
function listings(): URLSearchParams[] {
  return daemonFetch.mock.calls
    .map(([input, init]) => (input instanceof Request ? input : new Request(input, init)))
    .map(({ url }) => new URL(url))
    .filter((url) => url.pathname === "/v1/sessions")
    .map((url) => url.searchParams)
}

it("reads every page of Ariadne's sessions, ended ones too, as session rows", async () => {
  daemonFetch.mockImplementation((input: Request | string | URL, init?: RequestInit) => {
    const url = new URL((input instanceof Request ? input : new Request(input, init)).url)
    return Promise.resolve(
      jsonResponse(
        url.searchParams.get("cursor") === "page-2"
          ? aSessionPage([SECOND])
          : aSessionPage([FIRST], { next_cursor: "page-2", total: 2 }),
      ),
    )
  })

  const sessions = await new QueryClient().fetchQuery(sessionsQueryOptions("local", { task: "t1" }))

  expect(sessions).toEqual([FIRST, SECOND])
  const [first, second] = listings()
  expect(first?.get("kind")).toBeNull()
  expect(first?.get("all")).toBe("true")
  expect(first?.get("task")).toBe("t1")
  expect(first?.get("cursor")).toBeNull()
  expect(second?.get("cursor")).toBe("page-2")
  expect(listings()).toHaveLength(2)
})

/** A killed session, last active before the loaded page of each list ends. */
const KILLED = aSession({ id: "k", status: "running", last_activity_at: "2026-11-01T00:00:00Z" })

/** A cache with pages left in its running and its exited list, and a kill of `KILLED` in it. */
function killIn(answer: () => Promise<Response>, known: "detail" | "row" = "detail") {
  daemonFetch.mockImplementation(answer)
  const client = new QueryClient()
  const row = (id: string, status: "running" | "exited") =>
    aSession({ id, status, last_activity_at: "2026-11-02T00:00:00Z" })
  const running = qk.sessions.pages("local", { status: "running" })
  const exited = qk.sessions.pages("local", { status: "exited" })
  const live = [row("r", "running"), ...(known === "row" ? [KILLED] : [])]
  client.setQueryData(running, aSessionList(7, live))
  client.setQueryData(exited, aSessionList(3, [row("e", "exited")]))
  if (known === "detail") client.setQueryData(qk.sessions.detail("local", KILLED.id), KILLED)
  const { result } = renderHook(() => useKillSession("local"), {
    wrapper: ({ children }: { children: ReactNode }) =>
      createElement(QueryClientProvider, { client }, children),
  })
  const totals = () =>
    [running, exited].map((key) => sessionTotal(client.getQueryData<SessionPages>(key)))
  return { client, totals, kill: () => act(() => result.current.mutateAsync(KILLED.id)) }
}

it("moves the totals of a kill once, with the answer and the event after it", async () => {
  const exited = { ...KILLED, status: "exited" as const }
  const { client, totals, kill } = killIn(async () => jsonResponse(exited))

  await kill()
  expect(totals()).toEqual([6, 4])

  dispatchDomainEvent(client, "local", { event: "session_updated", data: exited })
  expect(totals()).toEqual([6, 4])
})

it("moves the totals of a kill once, with the event before the answer", async () => {
  const exited = { ...KILLED, status: "exited" as const, ended_at: "2026-11-03T00:00:00Z" }
  const { client, totals, kill } = killIn(async () => {
    dispatchDomainEvent(client, "local", { event: "session_updated", data: exited })
    return jsonResponse(exited)
  })

  await kill()
  expect(totals()).toEqual([6, 4])
})

it.each(["detail", "row"] as const)(
  "puts the totals back when the daemon refuses a kill of a session known by its %s",
  async (known) => {
    const { client, totals, kill } = killIn(async () => {
      // The cache drops a detail that nothing shows.
      if (known === "row")
        client.removeQueries({ queryKey: qk.sessions.detail("local", KILLED.id) })
      return errorResponse(409, "refused", "No")
    }, known)

    await expect(kill()).rejects.toThrow("No")
    expect(totals()).toEqual([7, 3])
    expect(client.getQueryData(qk.sessions.detail("local", KILLED.id))).toEqual(KILLED)
  },
)
