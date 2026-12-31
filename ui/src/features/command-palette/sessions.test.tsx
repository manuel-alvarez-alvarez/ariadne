// @vitest-environment jsdom

/**
 * What the palette reads of the sessions: one page of the newest from each
 * reachable host, and one page of the matches of the typed text.
 */

import { screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, beforeEach, expect, it, vi } from "vitest"

import { qk, rememberHosts, type SessionRowDto } from "@/api"
import { aSession, aSessionPage, aTaskPage } from "@/test/fixtures"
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

function open() {
  const user = userEvent.setup({ delay: null })
  renderScreen(<CommandPalette open {...handlers} />, {
    route: "/goals",
    // The shell reads the hosts long before the palette opens.
    seed: (client) => {
      rememberHosts([LOCAL, BOX])
      client.setQueryData(qk.hosts.list(), [LOCAL, BOX])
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
