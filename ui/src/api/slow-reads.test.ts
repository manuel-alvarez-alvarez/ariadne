// @vitest-environment jsdom

/**
 * How many slow reads of one host are on the wire at a time, and what waits.
 */

import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { renderHook } from "@testing-library/react"
import { createElement, type ReactNode } from "react"
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import { goalsQueryOptions } from "@/features/goals/queries"
import { pullRequestByKeyQueryOptions } from "@/features/pull-requests/queries"
import { sessionsQueryOptions } from "@/features/sessions/queries"
import { taskListQueryOptions } from "@/features/tasks/queries"
import {
  useWorktreeComments,
  worktreeDiffQueryOptions,
  worktreeFileQueryOptions,
  worktreeStatQueryOptions,
  worktreeTreeQueryOptions,
} from "@/features/tasks/worktree-queries"
import { forgetHosts, LOCAL } from "@/test/hosts"
import { daemonFetch } from "@/test/setup"

import { api, DEFAULT_BASE_URL, setApiBaseUrl, unwrap } from "./client"
import { rememberHosts } from "./hosts"
import { createSlowReadQueue } from "./slow-reads"

/** A request the daemon has received and not yet answered. */
interface Sent {
  path: string
  answer: (response?: Response) => void
  fail: () => void
}

/** A daemon that answers only when the test says so. */
function heldDaemon() {
  const sent: Sent[] = []
  daemonFetch.mockImplementation(
    (request: Request) =>
      new Promise<Response>((resolve, reject) => {
        const url = new URL(request.url)
        sent.push({
          path: url.host === "box.test:7676" ? `box:${url.pathname}` : url.pathname,
          answer: (response = Response.json([])) => resolve(response),
          fail: () => reject(new TypeError("Failed to fetch")),
        })
      }),
  )
  const paths = () => sent.map((request) => request.path)
  /** Every read asked before this one has had its turn once the daemon has it. */
  const fastRead = async () => {
    const before = paths().filter((path) => path === "/v1/attention").length
    void api("local").GET("/v1/attention")
    await vi.waitFor(() =>
      expect(paths().filter((path) => path === "/v1/attention")).toHaveLength(before + 1),
    )
  }
  const request = (path: string) => {
    const found = sent.find((each) => each.path === path)
    if (!found) throw new Error(`the daemon has no ${path}`)
    return found
  }
  const answer = (path: string, response?: Response) => request(path).answer(response)
  const fail = (path: string) => request(path).fail()
  return { sent, paths, fastRead, answer, fail }
}

type Daemon = ReturnType<typeof heldDaemon>

const diffPath = (id: string) => `/v1/tasks/${id}/diff`

function diff(id: string, signal?: AbortSignal) {
  return unwrap(
    api("local").GET("/v1/tasks/{id}/diff", {
      params: { path: { id } },
      parseAs: "text",
      signal,
    }),
  )
}

// Each test has its own address, so no read of an earlier one holds a place.
let address = 0
beforeEach(() => {
  address += 1
  setApiBaseUrl(`http://daemon-${address}.test:7676`)
})

afterEach(() => {
  forgetHosts()
  setApiBaseUrl(DEFAULT_BASE_URL)
})

describe("the slow reads of a host", () => {
  it("has two of six in flight, sends a fast read at once, and the others in order", async () => {
    const daemon = heldDaemon()
    for (const id of ["1", "2", "3", "4", "5", "6"]) void diff(id)

    await daemon.fastRead()
    expect(daemon.paths().sort()).toEqual(["/v1/attention", diffPath("1"), diffPath("2")])

    daemon.answer(diffPath("2"))
    await vi.waitFor(() => expect(daemon.sent).toHaveLength(4))
    await daemon.fastRead()
    expect(daemon.paths().slice(3).sort()).toEqual(["/v1/attention", diffPath("3")])
  })

  it("counts each host alone", async () => {
    const daemon = heldDaemon()
    rememberHosts([LOCAL, { ...LOCAL, name: "box", endpoint: "http://box.test:7676" }])
    for (const host of ["local", "local", "local", "box", "box", "box"]) {
      void api(host).GET("/v1/tasks")
    }

    await daemon.fastRead()
    expect(daemon.paths().sort()).toEqual([
      "/v1/attention",
      "/v1/tasks",
      "/v1/tasks",
      "box:/v1/tasks",
      "box:/v1/tasks",
    ])
  })

  it("keeps a read in flight until its body has arrived", async () => {
    const daemon = heldDaemon()
    const first = diff("1")
    for (const id of ["2", "3"]) void diff(id)
    await daemon.fastRead()

    let body!: ReadableStreamDefaultController<Uint8Array>
    daemon.answer(
      diffPath("1"),
      new Response(
        new ReadableStream<Uint8Array>({
          start: (controller) => {
            body = controller
          },
        }),
      ),
    )
    await daemon.fastRead()
    expect(daemon.paths()).not.toContain(diffPath("3"))

    body.enqueue(new TextEncoder().encode("+line"))
    body.close()
    await expect(first).resolves.toBe("+line")
    await vi.waitFor(() => expect(daemon.paths()).toContain(diffPath("3")))
  })

  it.each([
    ["its request fails", (daemon: Daemon) => daemon.fail(diffPath("1"))],
    [
      "its body breaks off",
      (daemon: Daemon) =>
        daemon.answer(
          diffPath("1"),
          new Response(new ReadableStream({ start: (body) => body.error(new Error("reset")) })),
        ),
    ],
  ])("frees the place of a read when %s", async (_, breakFirst) => {
    const daemon = heldDaemon()
    const first = diff("1")
    for (const id of ["2", "3"]) void diff(id)
    await daemon.fastRead()

    breakFirst(daemon)
    await expect(first).rejects.toThrow()
    await vi.waitFor(() => expect(daemon.paths()).toContain(diffPath("3")))
  })

  it("drops a read that is cancelled while it waits", async () => {
    const daemon = heldDaemon()
    for (const id of ["1", "2"]) void diff(id)
    const cancel = new AbortController()
    const third = diff("3", cancel.signal)
    void diff("4")
    await daemon.fastRead()

    cancel.abort()
    await expect(third).rejects.toThrow()

    daemon.answer(diffPath("1"))
    await vi.waitFor(() => expect(daemon.paths()).toContain(diffPath("4")))
    expect(daemon.paths()).not.toContain(diffPath("3"))
  })

  it("frees the place of a read that is cancelled in flight", async () => {
    const daemon = heldDaemon()
    const cancel = new AbortController()
    const first = diff("1", cancel.signal)
    for (const id of ["2", "3"]) void diff(id)
    await daemon.fastRead()

    cancel.abort()
    await expect(first).rejects.toThrow()
    await vi.waitFor(() => expect(daemon.paths()).toContain(diffPath("3")))
  })

  it("never runs a read that is cancelled before it starts", async () => {
    const run = createSlowReadQueue()
    const cancel = new AbortController()
    const read = vi.fn(async () => {})

    const cancelled = run(cancel.signal, read)
    cancel.abort()

    await expect(cancelled).rejects.toThrow()
    expect(read).not.toHaveBeenCalled()
  })

  it("leaves no listener on the signal of a read that ended", async () => {
    const run = createSlowReadQueue()
    const { signal } = new AbortController()
    const added = vi.spyOn(signal, "addEventListener")
    const removed = vi.spyOn(signal, "removeEventListener")

    await run(signal, async () => {})
    await expect(run(signal, () => Promise.reject(new Error("no")))).rejects.toThrow("no")

    expect(removed.mock.calls.map(([, listener]) => listener)).toEqual(
      added.mock.calls.map(([, listener]) => listener),
    )
  })

  const task = { kind: "task", id: "t", host: "local" } as const

  it.each([
    ["the task list", taskListQueryOptions("local"), "/v1/tasks"],
    ["the goal list", goalsQueryOptions("local"), "/v1/goals"],
    ["the session list", sessionsQueryOptions("local"), "/v1/sessions"],
    ["a file tree", worktreeTreeQueryOptions(task), "/v1/tasks/t/tree"],
    ["a file", worktreeFileQueryOptions(task, "a.rs"), "/v1/tasks/t/files"],
    ["the diff counts", worktreeStatQueryOptions(task), "/v1/tasks/t/diff"],
    ["a diff", worktreeDiffQueryOptions(task, "a.rs"), "/v1/tasks/t/diff"],
    [
      "a pull request",
      pullRequestByKeyQueryOptions("local", "r:1"),
      "/v1/repositories/r/pull-requests/1",
    ],
  ])("never sends %s whose query is cancelled while it waits", async (_, options, path) => {
    const daemon = heldDaemon()
    for (const id of ["1", "2"]) void diff(id)
    await daemon.fastRead()
    const queries = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    // The options differ in their data alone, which nothing here reads.
    const read = queries.fetchQuery(options as Parameters<QueryClient["fetchQuery"]>[0])
    const cancelled = expect(read).rejects.toThrow()

    await daemon.fastRead()
    await queries.cancelQueries()
    await cancelled
    for (const request of daemon.sent) request.answer()
    void diff("last")

    await vi.waitFor(() => expect(daemon.paths()).toContain(diffPath("last")))
    expect(daemon.paths()).not.toContain(path)
  })

  it("never sends the review comments that close while they wait", async () => {
    const daemon = heldDaemon()
    for (const id of ["1", "2"]) void diff(id)
    await daemon.fastRead()
    const queries = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    const wrapper = ({ children }: { children: ReactNode }) =>
      createElement(QueryClientProvider, { client: queries }, children)
    const panel = renderHook(
      () => useWorktreeComments({ kind: "pull_request", id: "p", host: "local" }, true),
      { wrapper },
    )

    await daemon.fastRead()
    expect(daemon.paths()).not.toContain("/v1/pull-requests/p/comments")

    panel.unmount()
    for (const request of daemon.sent) request.answer()
    void diff("last")
    await vi.waitFor(() => expect(daemon.paths()).toContain(diffPath("last")))
    expect(daemon.paths()).not.toContain("/v1/pull-requests/p/comments")
  })
})
