// @vitest-environment jsdom

/**
 * The sessions screens across hosts: the list merges the selected hosts, and
 * a remote session's panel and console talk to that session's host.
 */

import type { Query } from "@tanstack/react-query"
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, beforeEach, expect, it, vi } from "vitest"
import type { PullRequestDto, SessionRowDto } from "@/api"
import { DetailPanels } from "@/components/detail-panels"
import { Toaster } from "@/components/ui/sonner"
import { EventStreamProvider } from "@/events/provider"
import { useSettingsStore } from "@/stores/settings"
import { FakeEventSource, stubEventSource } from "@/test/event-source"
import { aGoal, aSession, aSessionPage, aStep, aTask, aTaskPage } from "@/test/fixtures"
import { errorResponse, jsonResponse, renderScreen } from "@/test/harness"
import {
  BOX as BOX_HOST,
  forgetHosts,
  LOCAL as LOCAL_HOST_ROW,
  LOCAL_ORIGIN,
  stubHosts,
} from "@/test/hosts"
import { openRowMenu } from "@/test/row-menu"
import { byContent } from "@/test/text-content"
import { aSnapshot, aTurn, text } from "@/test/trajectory"
import { SessionsList } from "./sessions-list"
import { SessionsPage } from "./sessions-page"

const BOX = "http://box.test:7676"
/** The daemon id each host answers with at `/v1/remote-tasks/protocol`. */
const LOCAL_ID = "local-daemon"
const BOX_ID = "box-daemon"
const protocol = (daemon_id: string) => ({ protocol: "remote-tasks-v1", daemon_id })

/** `stubHosts`, with `local` and `box` each answering its own daemon id. */
function stubDaemons(
  answers: Parameters<typeof stubHosts>[0],
  hosts?: Parameters<typeof stubHosts>[1],
) {
  return stubHosts(
    {
      ...answers,
      local: { "/v1/remote-tasks/protocol": protocol(LOCAL_ID), ...answers.local },
      box: { "/v1/remote-tasks/protocol": protocol(BOX_ID), ...answers.box },
    },
    hosts,
  )
}
const GOAL = aGoal({ id: "01JBOXGOAL000000000000000B", title: "Goal on box" })
const TASK = aTask({ id: "01JBOXTASK000000000000000T", goal_id: GOAL.id, title: "Task on box" })
const REMOTE = aSession({
  id: "01JBOXSESS00000000000000S1",
  goal_id: GOAL.id,
  task_id: TASK.id,
  host_daemon_id: BOX_ID,
})
const LOCAL: SessionRowDto = {
  ...aSession({
    id: "01JLOCSESS00000000000000S2",
    goal_id: "g-local",
    task_id: "t-local",
    host_daemon_id: LOCAL_ID,
  }),
  title: "Task on local",
}

beforeEach(() => {
  stubEventSource()
  localStorage.clear()
  useSettingsStore.setState({
    hostFilter: "",
    sessionStatusFilter: "",
    sessionSeatFilter: "",
    sessionGoalFilter: "",
    sessionTaskFilter: "",
  })
})
afterEach(() => forgetHosts())

it("merges the sessions of every host, each row naming its host, and opens one on its host", async () => {
  stubDaemons({
    local: {
      "/v1/sessions": aSessionPage([LOCAL]),
      "/v1/goals": [],
      "/v1/tasks": aTaskPage([]),
    },
    box: {
      "/v1/sessions": aSessionPage([REMOTE]),
      "/v1/goals": [GOAL],
      "/v1/tasks": aTaskPage([TASK]),
    },
  })
  renderScreen(<SessionsPage />, { route: "/sessions" })

  const title = await screen.findByRole("row", { name: "Task on box" })
  expect(within(title).getByRole("img", { name: "box" })).toBeTruthy()
  expect(
    [...document.querySelectorAll('[data-slot="host-icon"][aria-label]')]
      .map((badge) => badge.getAttribute("aria-label"))
      .sort(),
  ).toEqual(["box", "local"])
})

it("applies the picked host to the list and names no host", async () => {
  useSettingsStore.setState({ hostFilter: "box" })
  stubDaemons({
    local: { "/v1/sessions": aSessionPage([LOCAL]), "/v1/goals": [], "/v1/tasks": aTaskPage([]) },
    box: {
      "/v1/sessions": aSessionPage([REMOTE]),
      "/v1/goals": [GOAL],
      "/v1/tasks": aTaskPage([TASK]),
    },
  })
  renderScreen(<SessionsPage />, { route: "/sessions" })

  await screen.findByRole("row", { name: "Task on box" })
  expect(document.querySelectorAll('[data-slot="host-icon"][aria-label]')).toHaveLength(0)
  expect(screen.getByText("1 of 1 sessions")).toBeTruthy()
})

/** A far task's session as its goal's daemon lists it: `far~` id, run on box. */
const FAR = aSession({
  id: `far~${TASK.id}~01JBOXSESS00000000000000S3`,
  goal_id: "g-local",
  task_id: "t-local",
  host: "box",
  host_daemon_id: BOX_ID,
})

it.each([
  ["box", "Task on box"],
  ["local", "Task on local"],
])("reads under the pick %s that host alone, which lists what it runs", async (pick, title) => {
  useSettingsStore.setState({ hostFilter: pick })
  const seen = stubDaemons(BOTH)
  renderScreen(<SessionsPage />, { route: "/sessions" })

  expect(await screen.findByRole("row", { name: title })).toBeTruthy()
  expect(await screen.findByText("1 of 1 sessions")).toBeTruthy()
  const asked = seen.filter((one) => one.url.pathname === "/v1/sessions")
  expect(asked.map((one) => one.origin)).toEqual([pick === "box" ? BOX : LOCAL_ORIGIN])
})

it("reads one page under a pick while the daemon of that host has not said its id", async () => {
  useSettingsStore.setState({ hostFilter: "local" })
  const rows = Array.from({ length: 50 }, (_, index) => ({ ...LOCAL, id: `01JLOCSESS${index}` }))
  let identify = () => {}
  const identified = new Promise<void>((resolve) => {
    identify = resolve
  })
  const seen = stubDaemons(
    {
      local: {
        "/v1/remote-tasks/protocol": () => identified.then(() => jsonResponse(protocol(LOCAL_ID))),
        "/v1/sessions": aSessionPage(rows, { total: 200, next_cursor: "50" }),
        "/v1/goals": [],
        "/v1/tasks": aTaskPage([]),
        "/v1/acp-agents": [],
      },
    },
    [LOCAL_HOST_ROW],
  )
  const { queryClient } = renderScreen(<SessionsPage />, { route: "/sessions" })
  const asked = () => seen.filter((one) => one.url.pathname === "/v1/sessions")
  await waitFor(() => expect(asked()).not.toHaveLength(0))
  // Nothing but the id is still read, and the screen says that it loads.
  const others = { predicate: ({ queryKey }: Query) => queryKey[1] !== "remote-task-protocol" }
  await waitFor(() => expect(queryClient.isFetching(others)).toBe(0))
  expect(screen.getByLabelText("Loading session count")).toBeTruthy()

  await act(async () => identify())

  expect(await screen.findByText("50 of 200 sessions")).toBeTruthy()
  expect(asked()).toHaveLength(1)
})

it("shows a session of an unknown host only under All, with the label unknown host", async () => {
  const stranger = aSession({
    id: "01JSTRANGER0000000000000S4",
    goal_id: "g-local",
    task_id: "t-local",
    host_daemon_id: "stranger-daemon",
  })
  const answers = {
    local: {
      "/v1/sessions": aSessionPage([LOCAL, stranger]),
      "/v1/goals": [],
      "/v1/tasks": aTaskPage([]),
    },
    box: {
      "/v1/sessions": aSessionPage([REMOTE]),
      "/v1/goals": [GOAL],
      "/v1/tasks": aTaskPage([TASK]),
    },
  }
  for (const [pick, count] of [
    ["local", "1 of 2 sessions"],
    ["box", "1 of 1 sessions"],
    ["", "3 of 3 sessions"],
  ] as const) {
    useSettingsStore.setState({ hostFilter: pick })
    stubDaemons(answers)
    renderScreen(<SessionsPage />, { route: "/sessions" })
    expect(await screen.findByText(count)).toBeTruthy()
    if (pick === "") {
      expect(
        [...document.querySelectorAll('[data-slot="host-icon"][aria-label]')].map((badge) =>
          badge.getAttribute("aria-label"),
        ),
      ).toContain("unknown host")
    }
    cleanup()
    forgetHosts()
  }
})

it("labels a session of an unknown host even with only local configured", async () => {
  const stranger = aSession({
    id: "01JSTRANGER0000000000000S5",
    goal_id: "g-local",
    task_id: "t-local",
    host_daemon_id: undefined,
  })
  stubDaemons(
    {
      local: {
        "/v1/sessions": aSessionPage([LOCAL, stranger]),
        "/v1/goals": [],
        "/v1/tasks": aTaskPage([]),
      },
    },
    [LOCAL_HOST_ROW],
  )
  renderScreen(<SessionsPage />, { route: "/sessions" })

  expect(await screen.findByText("2 of 2 sessions")).toBeTruthy()
  // Only the stray names its host: the session of local names none.
  expect(
    [...document.querySelectorAll('[data-slot="host-icon"][aria-label]')].map((badge) =>
      badge.getAttribute("aria-label"),
    ),
  ).toEqual(["unknown host"])
})

it("names the host a far session runs on, and opens it on the goal's daemon", async () => {
  const user = userEvent.setup({ delay: null })
  stubDaemons({
    local: {
      "/v1/sessions": aSessionPage([FAR]),
      "/v1/goals": [],
      "/v1/tasks": aTaskPage([]),
      [`/v1/sessions/${FAR.id}`]: FAR,
    },
    box: { "/v1/sessions": aSessionPage([]), "/v1/goals": [], "/v1/tasks": aTaskPage([]) },
  })
  const { location } = renderScreen(<SessionsPage />, { route: "/sessions" })

  const row = await screen.findByTitle(FAR.id)
  const sessionRow = row.closest("tr")
  if (!sessionRow) throw new Error("Missing session row")
  expect(within(sessionRow).getByRole("img", { name: "box" })).toBeTruthy()
  await user.click(sessionRow)
  const opened = () => new URLSearchParams(location.url.split("?")[1])
  await waitFor(() => expect(opened().get("session")).toBe(FAR.id))
  expect(opened().has("host")).toBe(false)
})

it("names each row's host under a saved pick the daemon no longer lists", async () => {
  useSettingsStore.setState({ hostFilter: "gone" })
  stubDaemons({
    local: { "/v1/sessions": aSessionPage([LOCAL]), "/v1/goals": [], "/v1/tasks": aTaskPage([]) },
    box: {
      "/v1/sessions": aSessionPage([REMOTE]),
      "/v1/goals": [GOAL],
      "/v1/tasks": aTaskPage([TASK]),
    },
  })
  renderScreen(<SessionsPage />, { route: "/sessions" })

  const title = await screen.findByRole("row", { name: "Task on box" })
  expect(within(title).getByRole("img", { name: "box" })).toBeTruthy()
})

const BOTH = {
  local: { "/v1/sessions": aSessionPage([LOCAL]), "/v1/goals": [], "/v1/tasks": aTaskPage([]) },
  box: {
    "/v1/sessions": aSessionPage([REMOTE]),
    "/v1/goals": [GOAL],
    "/v1/tasks": aTaskPage([TASK]),
  },
}

it("says which listed host is not shown and why, with host badges on the rows", async () => {
  stubDaemons(BOTH, [LOCAL_HOST_ROW, { ...BOX_HOST, status: "down", error: "connection refused" }])
  renderScreen(<SessionsPage />, { route: "/sessions" })

  const line = (await screen.findByText(/^Not shown:/)) as HTMLElement
  expect(within(line).getByTitle("box").querySelector("svg")).toBeTruthy()
  expect(line.textContent).toBe("Not shown:box(connection refused)")
  await waitFor(() =>
    expect(
      [...document.querySelectorAll('[data-slot="host-icon"][aria-label]')]
        .filter((badge) => !badge.closest("p"))
        .map((badge) => badge.getAttribute("aria-label")),
    ).toEqual(["local"]),
  )
})

it("names the host that still loads while another has answered", async () => {
  stubDaemons({ ...BOTH, box: { "/v1/goals": [], "/v1/tasks": aTaskPage([]) } })
  renderScreen(<SessionsPage />, { route: "/sessions" })

  const loading = (await screen.findByText(/^Still loading:/)) as HTMLElement
  expect(within(loading).getByRole("img", { name: "box" })).toBeTruthy()
  expect(await screen.findByRole("row", { name: /local/ })).toBeTruthy()
})

it("keeps the host of a goal chip and applies it to that host's sessions under another pick", async () => {
  useSettingsStore.setState({ hostFilter: "local" })
  const seen = stubDaemons(BOTH)
  renderScreen(<SessionsPage />, { route: `/sessions?goal=${GOAL.id}&goal_host=box` })

  expect(await screen.findByRole("button", { name: "Show sessions for every goal" })).toBeTruthy()
  await waitFor(() =>
    expect(
      seen.some(
        (one) =>
          one.origin === BOX &&
          one.url.pathname === "/v1/sessions" &&
          one.url.searchParams.get("goal") === GOAL.id,
      ),
    ).toBe(true),
  )
  // The goal is box's id: no other daemon is asked with it.
  const asked = seen.filter((one) => one.url.pathname === "/v1/sessions" && one.origin !== BOX)
  expect(asked.every((one) => one.url.searchParams.get("goal") === null)).toBe(true)
  expect(useSettingsStore.getState().sessionGoalHost).toBe("box")
})

it("takes the host of a goal picked in a row, and Clear filters removes both chips", async () => {
  const user = userEvent.setup({ delay: null })
  stubDaemons({
    ...BOTH,
    box: { ...BOTH.box, "/v1/sessions": aSessionPage([{ ...REMOTE, status: "failed" }]) },
  })
  renderScreen(<SessionsPage />, { route: "/sessions?status=failed" })

  await user.click(
    await screen.findByRole("button", { name: "Show the sessions of the goal Goal on box" }),
  )
  await user.click(
    await screen.findByRole("button", { name: "Show the sessions of the task Task on box" }),
  )
  expect(useSettingsStore.getState().sessionGoalHost).toBe("box")
  expect(useSettingsStore.getState().sessionTaskHost).toBe("box")
  expect(screen.getByRole("button", { name: "Show sessions for every goal" })).toBeTruthy()
  expect(screen.getByRole("button", { name: "Show sessions for every task" })).toBeTruthy()

  await user.click(screen.getByRole("button", { name: "Clear filters" }))
  expect(screen.queryByRole("button", { name: "Show sessions for every goal" })).toBeNull()
  expect(screen.queryByRole("button", { name: "Show sessions for every task" })).toBeNull()
  expect(useSettingsStore.getState().sessionGoalFilter).toBe("")
  expect(useSettingsStore.getState().sessionTaskFilter).toBe("")
})

it("names the host of the session panel while a named host is listed", async () => {
  boxSession()

  await screen.findByRole("heading", { name: /./ })
  await waitFor(() =>
    expect(
      [...document.querySelectorAll('[data-slot="host-icon"][aria-label]')].map((label) =>
        label.getAttribute("aria-label"),
      ),
    ).toEqual(["box"]),
  )
})

function boxSession() {
  const seen = stubDaemons({
    box: {
      [`/v1/sessions/${REMOTE.id}`]: REMOTE,
      [`/v1/goals/${GOAL.id}`]: GOAL,
      [`/v1/tasks/${TASK.id}`]: TASK,
      [`/v1/sessions/${REMOTE.id}/console/input`]: () => new Response(null, { status: 204 }),
      [`/v1/sessions/${REMOTE.id}/console/cancel`]: () => new Response(null, { status: 204 }),
    },
  })
  renderScreen(
    <EventStreamProvider>
      <DetailPanels />
    </EventStreamProvider>,
    { route: `/sessions?session=${REMOTE.id}&host=box` },
  )
  return seen
}

async function consoleStream(): Promise<FakeEventSource> {
  return waitFor(() => {
    const stream = FakeEventSource.instances.find((one) => one.url.includes("/trajectory/stream"))
    if (!stream) throw new Error("no trajectory stream yet")
    return stream
  })
}

it("opens the trajectory stream of a remote session on its host and sends input there", async () => {
  const user = userEvent.setup({ delay: null })
  const seen = boxSession()
  const stream = await consoleStream()
  expect(stream.url).toBe(`${BOX}/v1/sessions/${REMOTE.id}/trajectory/stream`)

  act(() => {
    stream.succeed()
    stream.emit("snapshot", aSnapshot([aTurn({ answer: text("hello from box") })]))
  })
  expect(await screen.findByText("hello from box")).toBeTruthy()

  await user.type(screen.getByRole("textbox", { name: "Message the agent" }), "ping{Enter}")

  await waitFor(() =>
    expect(
      seen.filter(
        (request) => request.method === "POST" && request.url.pathname.endsWith("/console/input"),
      ),
    ).toHaveLength(1),
  )
  const sent = seen.find((request) => request.url.pathname.endsWith("/console/input"))
  expect(sent?.origin).toBe(BOX)
  expect(JSON.parse(sent?.body ?? "{}")).toEqual({ text: "ping" })
})

it("cancels a turn of a remote session on its host and shows the host's stream result", async () => {
  const seen = boxSession()
  const stream = await consoleStream()
  act(() => {
    stream.succeed()
    stream.emit("snapshot", aSnapshot([aTurn({ state: "running", ended_at: null, answer: [] })]))
  })

  await userEvent
    .setup({ delay: null })
    .click(await screen.findByRole("button", { name: "Send options" }))
  fireEvent.click(await screen.findByRole("menuitem", { name: "Stop the turn" }))

  await waitFor(() =>
    expect(seen.some((request) => request.url.pathname.endsWith("/console/cancel"))).toBe(true),
  )
  const cancel = seen.find((request) => request.url.pathname.endsWith("/console/cancel"))
  expect(cancel?.origin).toBe(BOX)
  expect(cancel?.method).toBe("POST")

  act(() =>
    stream.emit("snapshot", aSnapshot([aTurn({ answer: text("stopped on box") })], { rev: 2 })),
  )
  expect(await screen.findByText(byContent("stopped on box"))).toBeTruthy()
})

it("titles each row from its own host when two hosts share a goal and task id", async () => {
  const sameGoal = aGoal({ id: "01JSAMEGOAL000000000000000", title: "Goal of local" })
  const sameTask = aTask({
    id: "01JSAMETASK000000000000000",
    goal_id: sameGoal.id,
    title: "Task of local",
  })
  const here = aSession({
    id: "01JSAME00000000000000000L1",
    goal_id: sameGoal.id,
    task_id: sameTask.id,
  })
  const there = aSession({
    id: "01JSAME00000000000000000B1",
    goal_id: sameGoal.id,
    task_id: sameTask.id,
  })
  stubDaemons({
    local: {
      "/v1/sessions": aSessionPage([here]),
      "/v1/goals": [sameGoal],
      "/v1/tasks": aTaskPage([sameTask]),
    },
    box: {
      "/v1/sessions": aSessionPage([there]),
      "/v1/goals": [{ ...sameGoal, title: "Goal of box" }],
      "/v1/tasks": aTaskPage([{ ...sameTask, title: "Task of box" }]),
    },
  })
  renderScreen(<SessionsPage />, { route: "/sessions" })

  expect(await screen.findByRole("row", { name: "Task of box" })).toBeTruthy()
  expect(screen.getByRole("row", { name: "Task of local" })).toBeTruthy()
  expect(screen.getByText("Goal of box")).toBeTruthy()
})

it("keeps the rows of one host when another host fails to answer", async () => {
  stubDaemons({
    local: {
      ...BOTH.local,
      "/v1/sessions": () => errorResponse(500, "internal", "local is unwell"),
    },
    box: BOTH.box,
  })
  renderScreen(<SessionsPage />, { route: "/sessions" })

  expect(await screen.findByText(/local is unwell/)).toBeTruthy()
  expect(await screen.findByRole("row", { name: "Task on box" })).toBeTruthy()
  expect(screen.queryByText("No sessions found.")).toBeNull()
})

it("keeps the confirmed Kill and its error visible when the live row disappears", async () => {
  const user = userEvent.setup({ delay: null })
  let answer: (response: Response) => void = () => {}
  const path = `/v1/sessions/${REMOTE.id}/kill`
  const seen = stubDaemons({
    ...BOTH,
    box: {
      ...BOTH.box,
      [path]: () =>
        new Promise<Response>((resolve) => {
          answer = resolve
        }),
    },
  })
  renderScreen(<SessionsPage />, { route: "/sessions?status=live" })

  const menu = await openRowMenu(REMOTE.id)
  expect(menu.queryByRole("menuitem", { name: "Resume" })).toBeNull()
  await user.click(menu.getByRole("menuitem", { name: "Kill" }))
  const dialog = within(await screen.findByRole("dialog", { name: "Kill this session?" }))
  expect(seen.filter((request) => request.method === "POST")).toHaveLength(0)
  const kill = dialog.getByRole("button", { name: "Kill session" })
  await user.click(kill)
  await waitFor(() => expect(kill.getAttribute("aria-busy")).toBe("true"))
  await waitFor(() =>
    expect(screen.queryByRole("row", { name: "Task on box", hidden: true })).toBeNull(),
  )
  expect(
    seen
      .filter((request) => request.method === "POST")
      .map((request) => [request.origin, request.url.pathname]),
  ).toEqual([[BOX, path]])

  await act(async () => answer(errorResponse(409, "refused", "Cannot kill this session")))
  expect(await dialog.findByText(/Cannot kill this session/)).toBeTruthy()
  await user.click(dialog.getByRole("button", { name: "Cancel" }))
  expect(await screen.findByRole("row", { name: "Task on box" })).toBeTruthy()
})

it("resumes an ended session on the host of the panel list and offers no Switch for a cancelled goal", async () => {
  const ended = { ...REMOTE, task_id: null, status: "exited" as const }
  const path = `/v1/sessions/${ended.id}/resume`
  const seen = stubDaemons({
    box: {
      "/v1/sessions": aSessionPage([ended]),
      [`/v1/goals/${GOAL.id}`]: { ...GOAL, status: "cancelled" },
      [path]: () => jsonResponse({ ...ended, status: "running" }),
    },
  })
  const onSelect = vi.fn()
  const user = userEvent.setup({ delay: null })
  renderScreen(
    <>
      <Toaster />
      <SessionsList host="box" filters={{ goal: GOAL.id }} onSelect={onSelect} />
    </>,
    { route: "/goals" },
  )

  const menu = await openRowMenu(ended.id)
  await waitFor(() => expect(menu.queryByRole("menuitem", { name: "Switch" })).toBeNull())
  expect(menu.queryByRole("menuitem", { name: "Kill" })).toBeNull()
  await user.click(menu.getByRole("menuitem", { name: "Resume" }))

  expect(await screen.findByText("Session resumed")).toBeTruthy()
  expect(
    seen
      .filter((request) => request.method === "POST")
      .map((request) => [request.origin, request.url.pathname]),
  ).toEqual([[BOX, path]])
  expect(onSelect).toHaveBeenCalledWith(
    expect.objectContaining({ id: ended.id, status: "running" }),
  )
})

it("names the host in the titles of a session that failed to load there", async () => {
  stubDaemons({
    box: { [`/v1/sessions/${REMOTE.id}`]: () => errorResponse(500, "internal", "box is unwell") },
  })
  renderScreen(
    <EventStreamProvider>
      <DetailPanels />
    </EventStreamProvider>,
    { route: `/sessions?session=${REMOTE.id}&host=box` },
  )

  expect(await screen.findByText(byContent(/^Could not load session .* on box$/))).toBeTruthy()
})

it("names the host in the title of a sessions list that failed on a named host", async () => {
  stubDaemons({
    box: {
      [`/v1/tasks/${TASK.id}`]: TASK,
      [`/v1/goals/${GOAL.id}`]: GOAL,
      "/v1/sessions": () => errorResponse(500, "internal", "box is unwell"),
    },
  })
  renderScreen(
    <EventStreamProvider>
      <DetailPanels />
    </EventStreamProvider>,
    { route: `/goals?task=${TASK.id}&host=box&tab=sessions` },
  )

  expect(await screen.findByText(byContent("Could not load sessions on box"))).toBeTruthy()
})

it("names the host in the title of an activity tab that failed on a named host", async () => {
  const user = userEvent.setup({ delay: null })
  stubDaemons({
    box: {
      [`/v1/sessions/${REMOTE.id}`]: REMOTE,
      [`/v1/goals/${GOAL.id}`]: GOAL,
      [`/v1/tasks/${TASK.id}`]: TASK,
      "/v1/events": () => errorResponse(500, "internal", "box is unwell"),
    },
  })
  renderScreen(
    <EventStreamProvider>
      <DetailPanels />
    </EventStreamProvider>,
    { route: `/sessions?session=${REMOTE.id}&host=box` },
  )

  await user.click(await screen.findByRole("tab", { name: "Agent activity" }))
  expect(await screen.findByText(byContent("Could not load agent events on box"))).toBeTruthy()
})

it("reads the request link of a pull request session on the session's host", async () => {
  const session = aSession({ ...REMOTE, pull_request_id: "01JBOXPULL000000000000000P" })
  const pull = {
    id: session.pull_request_id,
    title: "Fix it on box",
    number: 7,
    url: "https://forge.test/acme/app/pull/7",
  } as PullRequestDto
  stubDaemons({
    box: {
      [`/v1/sessions/${session.id}`]: session,
      [`/v1/pull-requests/${session.pull_request_id}`]: pull,
    },
  })
  renderScreen(
    <EventStreamProvider>
      <DetailPanels />
    </EventStreamProvider>,
    { route: `/sessions?session=${session.id}&host=box` },
  )

  const link = await screen.findByRole("link", { name: /Fix it on box|#7/ })
  expect(link.getAttribute("href")).toBe(pull.url)
})

it("reads the request link of a pull request row of the sessions table on its host", async () => {
  const session = aSession({
    ...REMOTE,
    goal_id: null,
    task_id: null,
    pull_request_id: "01JBOXPULL000000000000000P",
  })
  const pull = {
    id: session.pull_request_id,
    title: "Fix it on box",
    number: 7,
    url: "https://forge.test/acme/app/pull/7",
  } as PullRequestDto
  stubDaemons({
    local: { "/v1/sessions": aSessionPage([]), "/v1/goals": [], "/v1/tasks": aTaskPage([]) },
    box: {
      "/v1/sessions": aSessionPage([session]),
      "/v1/goals": [],
      "/v1/tasks": aTaskPage([]),
      [`/v1/pull-requests/${session.pull_request_id}`]: pull,
    },
  })
  renderScreen(<SessionsPage />, { route: "/sessions" })

  const link = await screen.findByRole("link", { name: /Fix it on box|#7/ })
  expect(link.getAttribute("href")).toBe(pull.url)
})

it("links a worker session to its source goal without reading a worker goal", async () => {
  const task = aTask({
    ...TASK,
    execution_context: {
      source_goal: {
        daemon_id: "source-id",
        goal_id: GOAL.id,
        title: "Saved source",
        description: "",
      },
      execution_owner: "worker-id",
      workflow: { name: "saved", steps: [] },
      revision: 1,
      authorized: true,
      authorized_revision: 1,
    },
  })
  const seen = stubDaemons({
    local: { "/v1/remote-tasks/protocol": { protocol: "remote-tasks-v1", daemon_id: "source-id" } },
    box: {
      [`/v1/sessions/${REMOTE.id}`]: REMOTE,
      [`/v1/tasks/${TASK.id}`]: task,
      "/v1/remote-tasks/protocol": { protocol: "remote-tasks-v1", daemon_id: "worker-id" },
    },
  })
  renderScreen(<DetailPanels />, { route: `/sessions?session=${REMOTE.id}&host=box` })
  const link = await screen.findByRole("link", { name: "Saved source" })
  expect(link.getAttribute("href")).toContain(`goal=${GOAL.id}`)
  expect(link.getAttribute("href")).not.toContain("host=box")
  expect(
    seen.some(
      (request) => request.origin === BOX && request.url.pathname === `/v1/goals/${GOAL.id}`,
    ),
  ).toBe(false)
})

it("names a worker session by the task's saved workflow", async () => {
  const saved = aStep({
    id: "build",
    title: "Saved column",
    description: "",
    skills: [],
    ranks: [],
  })
  const task = aTask({
    ...TASK,
    agents: [{ id: "worker-agent", step: "build", skills: [], model: "codex:o3" }],
    steps: [saved],
    execution_context: {
      source_goal: { daemon_id: "source", goal_id: GOAL.id, title: "Source", description: "" },
      execution_owner: "worker",
      workflow: { name: "saved", steps: [saved] },
      revision: 1,
      authorized: true,
      authorized_revision: 1,
    },
  })
  const session = aSession({ ...REMOTE, seat: "agent", step: "build" })
  stubDaemons({
    local: { "/v1/sessions": aSessionPage([]), "/v1/goals": [], "/v1/tasks": aTaskPage([]) },
    box: {
      "/v1/sessions": aSessionPage([session]),
      "/v1/goals": [],
      "/v1/tasks": aTaskPage([task]),
    },
  })
  renderScreen(<SessionsPage />, { route: "/sessions" })
  expect(await screen.findByText("Saved column")).toBeTruthy()
  expect(screen.getByText("Source")).toBeTruthy()
})

it("shows every session of a goal chip under a worker pick, and names the host of each outside it", async () => {
  useSettingsStore.setState({ hostFilter: "box" })
  const sourceGoal = aGoal({ id: "g-local", title: "Goal on local" })
  const seen = stubDaemons({
    local: {
      "/v1/sessions": aSessionPage([LOCAL, FAR]),
      "/v1/goals": [sourceGoal],
      "/v1/tasks": aTaskPage([]),
    },
    box: BOTH.box,
  })
  renderScreen(<SessionsPage />, { route: `/sessions?goal=${sourceGoal.id}` })

  expect(await screen.findByRole("button", { name: "Show sessions for every goal" })).toBeTruthy()
  expect(await screen.findByText("2 of 2 sessions")).toBeTruthy()
  const rowOf = (id: string) => screen.getByTitle(id).closest("tr") as HTMLElement
  await waitFor(() =>
    expect(within(rowOf(LOCAL.id)).getByRole("img", { name: "local" })).toBeTruthy(),
  )
  await waitFor(() =>
    expect(rowOf(FAR.id).querySelector('[data-slot="host-icon"][aria-label]')).toBeNull(),
  )
  const asked = seen.filter((one) => one.url.pathname === "/v1/sessions")
  expect(asked.map((one) => one.origin)).toEqual([LOCAL_ORIGIN])
  expect(useSettingsStore.getState().sessionGoalHost).toBe("local")
})

it("keeps one order over the hosts, and holds an older row until the pages between are read", async () => {
  const at = (id: string, title: string, day: number): SessionRowDto => ({
    ...aSession({ id, last_activity_at: `2026-11-${day}T12:00:00Z` }),
    task_id: null,
    goal_id: null,
    title,
  })
  const page = (url: URL) =>
    jsonResponse(
      url.searchParams.has("cursor")
        ? aSessionPage([at("L3", "local 14", 14), at("L4", "local 12", 12)], { total: 4 })
        : aSessionPage([at("L1", "local 20", 20), at("L2", "local 18", 18)], {
            total: 4,
            next_cursor: "next",
          }),
    )
  stubDaemons({
    local: { ...BOTH.local, "/v1/sessions": page },
    box: {
      ...BOTH.box,
      "/v1/sessions": aSessionPage([
        at("B1", "box 19", 19),
        at("B2", "box 15", 15),
        at("B3", "box 13", 13),
      ]),
    },
  })
  renderScreen(<SessionsPage />, { route: "/sessions" })
  const names = () =>
    screen
      .getAllByRole("row")
      .map((row) => row.getAttribute("aria-label"))
      .filter(Boolean)

  expect(await screen.findByText("3 of 7 sessions")).toBeTruthy()
  expect(names()).toEqual(["local 20", "box 19", "local 18"])

  await userEvent
    .setup({ delay: null })
    .click(screen.getByRole("button", { name: "Load more sessions" }))
  expect(await screen.findByText("7 of 7 sessions")).toBeTruthy()
  expect(names()).toEqual([
    "local 20",
    "box 19",
    "local 18",
    "box 15",
    "local 14",
    "box 13",
    "local 12",
  ])
  expect(screen.queryByRole("button", { name: "Load more sessions" })).toBeNull()
})
