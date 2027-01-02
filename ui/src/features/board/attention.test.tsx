// @vitest-environment jsdom

/**
 * `useAttention`'s own rule for `exhausted`, for a task a recovery item
 * already names, and for a recovery item with no task or session of its
 * own: `GET /v1/attention`, not the bare session flag or task status,
 * decides whether any of them raises a row.
 *
 * `AttentionAlerts`' title count is the simplest surface this list answers
 * through — the rest of its folding (a task and its session as one row, the
 * ordering, the three stamps a row ages by) is `attention-alerts.test.tsx`'s
 * and the CLI's own `attention.rs` tests' business, not this task's.
 */

import type { QueryClient } from "@tanstack/react-query"
import { fireEvent, screen, waitFor } from "@testing-library/react"
import { beforeEach, expect, it, vi } from "vitest"

import type { AttentionItemDto, SessionDto, TaskDto } from "@/api"
import { aSession, aSessionPage, aTask, aTaskPage } from "@/test/fixtures"
import { daemonFetch, jsonResponse, renderScreen } from "@/test/harness"
import {
  type AttentionItem,
  attentionAffectedLinks,
  attentionSubject,
  recoveryHeadline,
} from "./attention"
import { AttentionAlerts } from "./attention-alerts"
import { AttentionBlock } from "./attention-block"
import { AttentionPopover } from "./attention-strip"

/** Healthy by default; the duplicate-row test fails it on its own. */
const TASK = aTask({})

/** What the daemon answers right now; a test sets these before it renders. */
let sessions: SessionDto[]
let recoveryItems: AttentionItemDto[]
let recoveryComplete: boolean

function stubDaemon() {
  daemonFetch.mockImplementation((input: Request | string | URL) => {
    const { pathname } = new URL(
      typeof input === "string" ? input : input instanceof URL ? input : input.url,
    )
    const body =
      pathname === "/v1/tasks"
        ? aTaskPage([TASK])
        : pathname === "/v1/attention"
          ? { items: recoveryItems, complete: recoveryComplete }
          : aSessionPage(sessions)
    return Promise.resolve(jsonResponse(body))
  })
}

beforeEach(() => {
  sessions = []
  recoveryItems = []
  recoveryComplete = true
  document.title = "Ariadne Desktop"
  vi.stubGlobal("matchMedia", (query: string) => ({
    matches: false,
    media: query,
    onchange: null,
    addEventListener() {},
    removeEventListener() {},
    addListener() {},
    removeListener() {},
    dispatchEvent: () => false,
  }))
  stubDaemon()
})

function renderAlerts() {
  return renderScreen(<AttentionAlerts />, { route: "/profiles" })
}

/** Every query this screen reads has answered — a redraw is settled, not a
 * title that still happens to read "Ariadne Desktop" because nothing has
 * come back yet. */
async function settled(queryClient: QueryClient) {
  await waitFor(() => expect(queryClient.isFetching()).toBe(0))
}

it("raises no row for an exhausted session recovery has not given up on", async () => {
  sessions = [aSession({ attention_reason: "exhausted", attention_since: "2026-01-01" })]
  const { queryClient } = renderAlerts()
  await settled(queryClient)

  expect(document.title).toBe("Ariadne Desktop")
})

it("raises a row for an exhausted session only once a quota item names it", async () => {
  const exhausted = aSession({ attention_reason: "exhausted", attention_since: "2026-01-01" })
  sessions = [exhausted]
  recoveryItems = [
    {
      id: "recovery:quota:claude-sonnet-5",
      occurrence: "",
      producer: "recovery",
      reason: "quota",
      summary: "claude-sonnet-5 hit a usage limit.",
      required_action: "Raise the quota, or switch models.",
      since: "2026-01-01T00:00:00Z",
      affected: [{ kind: "session", id: exhausted.id, label: "claude-sonnet-5" }],
      target: { kind: "console", session_id: exhausted.id },
    },
  ]
  renderAlerts()

  await waitFor(() => expect(document.title).toBe("(1) Ariadne"))
})

it("counts a resource or configuration item that names no session", async () => {
  recoveryItems = [
    {
      id: "recovery:resource:descriptor-limit",
      occurrence: "",
      producer: "recovery",
      reason: "resource",
      summary: "The daemon ran out of file descriptors.",
      required_action: "Free file descriptors, then retry the task.",
      since: "2026-01-01T00:00:00Z",
      affected: [{ kind: "task", id: "01OTHER", label: "another task" }],
      target: { kind: "task", task_id: "01OTHER" },
    },
  ]
  renderAlerts()

  await waitFor(() => expect(document.title).toBe("(1) Ariadne"))
})

it("does not also count a task's own row once a recovery item already names it", async () => {
  const failed = aTask({ id: "01FAILED", status: "failed" })
  recoveryItems = [
    {
      id: "recovery:resource:descriptor-limit",
      occurrence: "",
      producer: "recovery",
      reason: "resource",
      summary: "The daemon ran out of file descriptors.",
      required_action: "Free file descriptors, then retry the task.",
      since: "2026-01-01T00:00:00Z",
      affected: [{ kind: "task", id: failed.id, label: failed.title }],
      target: { kind: "task", task_id: failed.id },
    },
  ]
  daemonFetch.mockImplementation((input: Request | string | URL) => {
    const { pathname } = new URL(
      typeof input === "string" ? input : input instanceof URL ? input : input.url,
    )
    const body =
      pathname === "/v1/tasks"
        ? aTaskPage([failed])
        : pathname === "/v1/attention"
          ? { items: recoveryItems, complete: true }
          : aSessionPage([])
    return Promise.resolve(jsonResponse(body))
  })
  const { queryClient } = renderAlerts()
  await settled(queryClient)

  // One row — the recovery item's — not two: `failed`'s own generic row
  // would otherwise also count this same task.
  await waitFor(() => expect(document.title).toBe("(1) Ariadne"))
})

it("raises no row for a failed task once a complete recovery read has nothing to say about it", async () => {
  // A complete, empty `/v1/attention` is what the daemon answers while a
  // failed task's own orchestrator is still the one being told of it —
  // that silence is the whole point of the suppression (scheduler-attention-and-watchdogs), and it
  // must
  // read the same as "recovery looked and found nothing", not as "recovery
  // never named this task so fall back to the bare status". A membership
  // check on recovery's own `affected` lists cannot tell those two apart;
  // only `complete` can.
  const failed = aTask({ id: "01FAILED", status: "failed" })
  daemonFetch.mockImplementation((input: Request | string | URL) => {
    const { pathname } = new URL(
      typeof input === "string" ? input : input instanceof URL ? input : input.url,
    )
    const body =
      pathname === "/v1/tasks"
        ? aTaskPage([failed])
        : pathname === "/v1/attention"
          ? { items: [], complete: true }
          : aSessionPage([])
    return Promise.resolve(jsonResponse(body))
  })
  const { queryClient } = renderAlerts()
  await settled(queryClient)

  expect(document.title).toBe("Ariadne Desktop")
})

it("raises no row for a task-tied stalled or disconnected session", async () => {
  sessions = [
    aSession({
      id: "01STALLED",
      task_id: TASK.id,
      attention_reason: "stalled",
      attention_since: "2026-01-01",
    }),
    aSession({
      id: "01DEAD",
      task_id: TASK.id,
      attention_reason: "disconnected",
    }),
  ]
  const { queryClient } = renderAlerts()
  await settled(queryClient)

  // Automatic recovery (a nudge, then a relaunch) is still trying both —
  // only once the task itself fails is either this list's business.
  expect(document.title).toBe("Ariadne Desktop")
})

it("raises no row of its own for the disconnected flag of a session with no task", async () => {
  // A mere crash, not a give-up: `retire_disconnected` raises this flag
  // well before the scheduler's own spawn-retry budget runs out, and a
  // relaunch may still be coming. Only once recovery's own item says the
  // budget is actually spent (`recovery:unknown:orchestrator:...`) is
  // this list's business — read below with every other recovery cause,
  // never derived from the bare flag here.
  sessions = [
    aSession({
      id: "01ORCH",
      task_id: null,
      seat: "orchestrator",
      attention_reason: "disconnected",
    }),
  ]
  const { queryClient } = renderAlerts()
  await settled(queryClient)

  expect(document.title).toBe("Ariadne Desktop")
})

it("raises a row for an orchestrator once recovery's own give-up item names its task", async () => {
  sessions = [
    aSession({
      id: "01ORCH",
      task_id: TASK.id,
      seat: "orchestrator",
      attention_reason: "disconnected",
    }),
  ]
  recoveryItems = [
    {
      id: "recovery:unknown:orchestrator:01TASK",
      occurrence: "",
      producer: "recovery",
      reason: "unknown",
      summary: "The task's orchestrator will not start.",
      required_action: "Read why it will not start, then resume it yourself.",
      since: "2026-01-01T00:00:00Z",
      affected: [{ kind: "task", id: TASK.id, label: TASK.title }],
      target: { kind: "console", session_id: "01ORCH" },
    },
  ]
  renderAlerts()

  await waitFor(() => expect(document.title).toBe("(1) Ariadne"))
})

it("never reads an incomplete recovery read as nothing needing attention", async () => {
  recoveryComplete = false
  const { queryClient } = renderAlerts()
  await settled(queryClient)

  // Zero items under a read that did not finish is unknown, not quiet —
  // the title says so, distinct from the true all-clear.
  expect(document.title).toBe("(!) Ariadne")
})

function aRecoveryRow(item: AttentionItemDto): AttentionItem {
  return {
    host: "local",
    id: item.id,
    at: item.since,
    taskId: null,
    task: undefined,
    taskReason: null,
    session: undefined,
    sessionReason: null,
    recovery: item,
  }
}

it("does not offer dead session links for grouped recovery", () => {
  const row = aRecoveryRow({
    id: "recovery:quota:claude-sonnet-5:spent-its-automatic-switch-budget",
    occurrence: "",
    producer: "recovery",
    reason: "quota",
    summary: "claude-sonnet-5 hit a usage limit.",
    required_action: "Raise the quota.",
    since: "2026-01-01T00:00:00Z",
    affected: [
      { kind: "session", id: "01SA", label: "01TASKA (3 switch(es))" },
      { kind: "session", id: "01SB", label: "01TASKB (3 switch(es))" },
    ],
    target: { kind: "console", session_id: "01SA" },
  })
  const search = new URLSearchParams()
  const links = attentionAffectedLinks(row, search, "/tasks")
  expect(links).toBeNull()
})

it("gives a single-session quota item no extra links of its own", () => {
  const row = aRecoveryRow({
    id: "recovery:quota:claude-sonnet-5:spent-its-automatic-switch-budget",
    occurrence: "",
    producer: "recovery",
    reason: "quota",
    summary: "claude-sonnet-5 hit a usage limit.",
    required_action: "Raise the quota.",
    since: "2026-01-01T00:00:00Z",
    affected: [{ kind: "session", id: "01SA", label: "01TASKA (3 switch(es))" }],
    target: { kind: "console", session_id: "01SA" },
  })
  expect(attentionAffectedLinks(row, new URLSearchParams(), "/tasks")).toBeNull()
})

it("opens the task of an approval item", async () => {
  recoveryItems = [
    {
      id: `approval:${TASK.id}`,
      occurrence: "",
      producer: "approval",
      reason: "unknown",
      summary: "The specification holds.",
      required_action: "Approve the step Review specification, or send it back with a note.",
      since: "2026-01-01T00:00:00Z",
      affected: [{ kind: "task", id: TASK.id, label: TASK.title }],
      target: { kind: "task", task_id: TASK.id },
    },
  ]
  const item: AttentionItem = {
    host: "local",
    id: `approval:${TASK.id}`,
    at: "2026-01-01T00:00:00Z",
    taskId: null,
    task: undefined,
    taskReason: null,
    session: undefined,
    sessionReason: null,
    recovery: recoveryItems[0],
  }
  expect(attentionSubject(item)).toBe("The specification holds.")
  expect(recoveryHeadline(recoveryItems[0] as AttentionItemDto)).toBe("Approval needed")
  renderScreen(
    <ul>
      <AttentionBlock item={item} expanded />
    </ul>,
    { route: "/tasks" },
  )
  const link = await screen.findByLabelText("Open task")
  expect(link.getAttribute("href")).toContain(`task=${TASK.id}`)
})

it("filters by a task, and by no task, in the drawer", async () => {
  const other = aTask({ id: "01OTHER", title: "Other work" })
  const about = (id: string, task: TaskDto | null): AttentionItemDto => ({
    id,
    occurrence: "",
    producer: "recovery",
    reason: "resource",
    summary: `Summary of ${id}`,
    required_action: "Free resources.",
    since: "2026-01-01T00:00:00Z",
    affected: task ? [{ kind: "task", id: task.id, label: task.title }] : [],
    target: { kind: "settings", section: "agents" },
  })
  recoveryItems = [about("one", TASK), about("two", other), about("machine", null)]
  renderScreen(<AttentionPopover />, { route: "/tasks" })
  fireEvent.click(await screen.findByRole("button", { name: /Needs attention/ }))
  fireEvent.click(await screen.findByRole("button", { name: "View all" }))

  const pick = await screen.findByLabelText<HTMLSelectElement>("Task")
  const offered = () => [...pick.options].map((option) => option.text)
  await waitFor(() => expect(offered()).toContain("Other work"))
  const choose = (text: string) =>
    fireEvent.change(pick, {
      target: { value: [...pick.options].find((option) => option.text === text)?.value },
    })
  const summaries = () => screen.getAllByText(/^Summary of/).map((one) => one.textContent)

  choose("Other work")
  expect(summaries()).toEqual(["Summary of two"])
  choose("No task")
  expect(summaries()).toEqual(["Summary of machine"])
})
