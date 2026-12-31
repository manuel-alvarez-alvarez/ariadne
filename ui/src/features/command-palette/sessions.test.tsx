// @vitest-environment jsdom

/**
 * What the palette reads of the sessions: one page of the newest from each
 * reachable host, and one page of the matches of the typed text.
 */

import type { QueryClient } from "@tanstack/react-query"
import { screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, beforeEach, expect, it, vi } from "vitest"

import { qk, rememberHosts, type SessionRowDto } from "@/api"
import { aGoal, aSession, aSessionList, aSessionPage, aTask, aTaskPage } from "@/test/fixtures"
import { jsonResponse, renderScreen } from "@/test/harness"
import { BOX, forgetHosts, LOCAL, LOCAL_ORIGIN, type SeenRequest, stubHosts } from "@/test/hosts"
import { CommandPalette } from "./command-palette"

const NEWEST: SessionRowDto = {
  ...aSession({ id: "01JNEWEST00000000000000S01", seat: "reviewer" }),
  title: "Fresh work",
}
/** Older than the newest page, so only the daemon's search finds it. */
const OLD_LOCAL: SessionRowDto = {
  ...aSession({ id: "01JOLDLOCAL0000000000000S2", goal_id: null, task_id: null }),
  title: "Zebra migration",
}
const OLD_BOX: SessionRowDto = {
  ...aSession({ id: "01JOLDBOX000000000000000S3", goal_id: null, task_id: null }),
  title: "Zebra crossing",
}

const handlers = {
  onOpenChange: vi.fn(),
  onOpenSettings: vi.fn(),
  onOpenLogs: vi.fn(),
  onOpenShortcuts: vi.fn(),
  onToggleSidebar: vi.fn(),
}

/** Each daemon says that a second page follows, whatever it is asked. */
function daemon(newest: SessionRowDto[], matches: SessionRowDto[]) {
  return {
    "/v1/attention": { items: [], complete: true },
    "/v1/repositories": [],
    "/v1/goals": [],
    "/v1/tasks": aTaskPage([]),
    "/v1/sessions": (url: URL) =>
      jsonResponse(
        url.searchParams.has("cursor")
          ? aSessionPage([])
          : aSessionPage(url.searchParams.has("q") ? matches : newest, { next_cursor: "more" }),
      ),
  }
}

let seen: SeenRequest[]

beforeEach(() => {
  seen = stubHosts({ local: daemon([NEWEST], [OLD_LOCAL]), box: daemon([], [OLD_BOX]) })
})
afterEach(() => forgetHosts())

/** The `origin q` of each sessions read so far, and its page size and cursor. */
function sessionReads() {
  return seen
    .filter(({ url }) => url.pathname === "/v1/sessions")
    .map(({ origin, url }) => ({
      host: origin === LOCAL_ORIGIN ? "local" : "box",
      q: url.searchParams.get("q"),
      all: url.searchParams.get("all"),
      limit: url.searchParams.get("limit"),
      cursor: url.searchParams.get("cursor"),
    }))
    .sort((a, b) => `${a.host} ${a.q}`.localeCompare(`${b.host} ${b.q}`))
}

function read(host: string, q: string | null) {
  return { host, q, all: "true", limit: "50", cursor: null }
}

function open(seed?: (client: QueryClient) => void) {
  const user = userEvent.setup({ delay: null })
  renderScreen(<CommandPalette open {...handlers} />, {
    route: "/goals",
    // The shell reads the hosts long before the palette opens.
    seed: (client) => {
      rememberHosts([LOCAL, BOX])
      client.setQueryData(qk.hosts.list(), [LOCAL, BOX])
      seed?.(client)
    },
  })
  return user
}

it("reads one page of the newest sessions from each host before any text", async () => {
  open()

  await waitFor(() => expect(sessionReads()).toEqual([read("box", null), read("local", null)]))
})

it("searches each host once for the text, after a pause in the typing", async () => {
  const user = open()
  await waitFor(() => expect(sessionReads()).toHaveLength(2))

  await user.type(screen.getByRole("combobox"), "zebra")

  expect(await screen.findByRole("option", { name: /Zebra migration/ })).toBeTruthy()
  expect(await screen.findByRole("option", { name: /Zebra crossing/ })).toBeTruthy()
  // One read for the whole text, none for a part of it, and no next page.
  expect(sessionReads()).toEqual([
    read("box", null),
    read("box", "zebra"),
    read("local", null),
    read("local", "zebra"),
  ])
})

it("shows a session one time when both reads return it", async () => {
  seen = stubHosts({ local: daemon([OLD_LOCAL], [OLD_LOCAL]), box: daemon([], [OLD_BOX]) })
  const user = open()

  await user.type(screen.getByRole("combobox"), "zebra")

  // The row of box is there once the searches have answered.
  await screen.findByRole("option", { name: /Zebra crossing/ })
  expect(screen.getAllByRole("option", { name: /Zebra migration/ })).toHaveLength(1)
})

it("lists a match of the daemon whose row names its task or its goal", async () => {
  const task = aTask({ id: "01JTASKPARSER000000000000T", title: "Parser" })
  const goal = aGoal({ id: "01JGOALSHIP0000000000000G", title: "Ship it" })
  const ofTask = {
    ...aSession({ id: "01JOFTASK000000000000000S4", task_id: task.id }),
    title: "Zebra of the task",
  }
  const ofGoal = {
    ...aSession({ id: "01JOFGOAL000000000000000S5", goal_id: goal.id, task_id: null }),
    title: "Zebra of the goal",
  }
  stubHosts({
    local: { ...daemon([], [ofTask, ofGoal]), "/v1/tasks": aTaskPage([task]), "/v1/goals": [goal] },
    box: daemon([], []),
  })
  const user = open()

  await user.type(screen.getByRole("combobox"), "zebra")

  expect(await screen.findByRole("option", { name: /· Parser/ })).toBeTruthy()
  expect(await screen.findByRole("option", { name: /· Ship it/ })).toBeTruthy()
})

it("drops the matches of an earlier text while the new one waits", async () => {
  const user = open()
  await user.type(screen.getByRole("combobox"), "zebra")
  await screen.findByRole("option", { name: /Zebra migration/ })

  // The row matches "agent" by its seat, which the daemon was not asked for.
  await user.type(screen.getByRole("combobox"), " agent")

  expect(screen.queryByRole("option", { name: /Zebra migration/ })).toBeNull()
})

it("matches by the other fields the first page alone of a list that holds more", async () => {
  const later = { ...OLD_LOCAL, seat: "orchestrator" as const }
  const user = open((client) =>
    // As the Sessions screen leaves it, two pages in.
    client.setQueryData(qk.sessions.pages("local", {}), aSessionList(2, [NEWEST], [later])),
  )

  await user.type(screen.getByRole("combobox"), "orchestrator")

  await screen.findByText("No matches.")
  expect(screen.queryByRole("option", { name: /Zebra migration/ })).toBeNull()
})

it("says that it searches until the hosts answer the text", async () => {
  const user = open()

  await user.type(screen.getByRole("combobox"), "qqqq")

  expect(screen.getByText("Searching…")).toBeTruthy()
  expect(await screen.findByText("No matches.")).toBeTruthy()
})

it("matches a newest session by its other fields too, in any order of words", async () => {
  const user = open()

  await user.type(screen.getByRole("combobox"), "work reviewer")

  expect(await screen.findByRole("option", { name: /Fresh work/ })).toBeTruthy()
})

it("reads no session while it is closed, over an open task too", async () => {
  renderScreen(<CommandPalette open={false} {...handlers} />, {
    route: `/goals?task=${NEWEST.task_id}`,
  })

  // The host list is the last read that the closed palette waits for.
  await waitFor(() => expect(seen.some(({ url }) => url.pathname === "/v1/hosts")).toBe(true))
  expect(sessionReads()).toEqual([])
})
