import { QueryClient } from "@tanstack/react-query"
import { describe, expect, it } from "vitest"

import { ApiError } from "./errors"
import { cacheRow, createQueryClient, dropRow, optimisticStatus, restoreCache } from "./queries"
import { qk } from "./query-keys"

const RUNNING = { id: "s1", status: "running", model: "stub:s1" }
const OTHER = { id: "s2", status: "running", model: "stub:s2" }

function seed(): QueryClient {
  const queryClient = new QueryClient()
  queryClient.setQueryData(qk.sessions.detail("local", "s1"), RUNNING)
  queryClient.setQueryData(qk.sessions.list("local", {}), [RUNNING, OTHER])
  queryClient.setQueryData(qk.sessions.list("local", { task: "t1" }), [RUNNING])
  return queryClient
}

describe("optimisticStatus", () => {
  it("flips the row in the detail entry and in every cached list, keeping its other fields", async () => {
    const queryClient = seed()

    await optimisticStatus(queryClient, qk.sessions, "local", "s1", "exited")

    expect(queryClient.getQueryData(qk.sessions.detail("local", "s1"))).toEqual({
      ...RUNNING,
      status: "exited",
    })
    expect(queryClient.getQueryData(qk.sessions.list("local", {}))).toEqual([
      { ...RUNNING, status: "exited" },
      // Every other row in the same list is left exactly as it was.
      OTHER,
    ])
    expect(queryClient.getQueryData(qk.sessions.list("local", { task: "t1" }))).toEqual([
      { ...RUNNING, status: "exited" },
    ])
  })

  it("flips the row on its page of a paged list, and puts it back", async () => {
    const queryClient = new QueryClient()
    const key = qk.sessions.pages("local", {})
    const list = {
      pages: [
        { sessions: [OTHER], total: 2 },
        { sessions: [RUNNING], total: 2 },
      ],
    }
    queryClient.setQueryData(key, list)

    const snapshot = await optimisticStatus(queryClient, qk.sessions, "local", "s1", "exited")
    expect(queryClient.getQueryData(key)).toEqual({
      pages: [list.pages[0], { sessions: [{ ...RUNNING, status: "exited" }], total: 2 }],
    })

    restoreCache(queryClient, snapshot)
    expect(queryClient.getQueryData(key)).toEqual(list)
  })

  it("restores what it found when the daemon refuses", async () => {
    const queryClient = seed()

    const snapshot = await optimisticStatus(queryClient, qk.sessions, "local", "s1", "exited")
    restoreCache(queryClient, snapshot)

    expect(queryClient.getQueryData(qk.sessions.detail("local", "s1"))).toEqual(RUNNING)
    expect(queryClient.getQueryData(qk.sessions.list("local", {}))).toEqual([RUNNING, OTHER])
    expect(queryClient.getQueryData(qk.sessions.list("local", { task: "t1" }))).toEqual([RUNNING])
  })

  it("patches nothing it was not holding, and invents no entry on rollback", async () => {
    const queryClient = new QueryClient()

    const snapshot = await optimisticStatus(queryClient, qk.sessions, "local", "s1", "exited")
    restoreCache(queryClient, snapshot)

    expect(queryClient.getQueryData(qk.sessions.detail("local", "s1"))).toBeUndefined()
    expect(queryClient.getQueryCache().getAll()).toHaveLength(0)
  })
})

describe("cacheRow", () => {
  it("writes the answered row into its detail entry and stales the lists", () => {
    const queryClient = seed()
    const renamed = { ...RUNNING, status: "exited" }

    cacheRow(queryClient, qk.sessions, "local", renamed)

    expect(queryClient.getQueryData(qk.sessions.detail("local", "s1"))).toEqual(renamed)
    // The lists are refetched rather than patched — the daemon decides the
    // order and which of them the row still belongs to.
    expect(queryClient.getQueryState(qk.sessions.list("local", {}))?.isInvalidated).toBe(true)
  })
})

describe("dropRow", () => {
  it("drops the row's own entry and stales the lists", () => {
    const queryClient = seed()

    dropRow(queryClient, qk.sessions, "local", "s1")

    expect(queryClient.getQueryData(qk.sessions.detail("local", "s1"))).toBeUndefined()
    expect(queryClient.getQueryState(qk.sessions.list("local", {}))?.isInvalidated).toBe(true)
  })
})

describe("createQueryClient's retry", () => {
  function retry(failureCount: number, error: Error): boolean {
    const client = createQueryClient()
    const fn = client.getDefaultOptions().queries?.retry
    if (typeof fn !== "function") throw new Error("retry is not a function")
    return fn(failureCount, error) as boolean
  }

  it("never retries a 502 whose body error is forge_error", () => {
    const error = new ApiError({ status: 502, code: "forge_error", message: "rate limited" })

    expect(retry(0, error)).toBe(false)
  })

  it("still retries another 502", () => {
    const error = new ApiError({ status: 502, code: "http_error", message: "bad gateway" })

    expect(retry(0, error)).toBe(true)
  })
})
