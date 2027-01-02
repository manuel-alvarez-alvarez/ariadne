// @vitest-environment jsdom

import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { act, renderHook, waitFor } from "@testing-library/react"
import { createElement, type ReactNode } from "react"
import { describe, expect, it } from "vitest"

import { ApiError } from "./errors"
import { cacheRow, createQueryClient, dropRow, useRowAction } from "./queries"
import { qk } from "./query-keys"

const RUNNING = { id: "s1", status: "running", model: "stub:s1" }
const OTHER = { id: "s2", status: "running", model: "stub:s2" }

function seed(): QueryClient {
  const queryClient = new QueryClient()
  queryClient.setQueryData(qk.repositories.detail("local", "s1"), RUNNING)
  queryClient.setQueryData(qk.repositories.list("local", {}), [RUNNING, OTHER])
  queryClient.setQueryData(qk.repositories.list("local", { limit: 1 }), [RUNNING])
  return queryClient
}

describe("useRowAction with a status known in advance", () => {
  /** Starts the action on `s1`, and gives the way to end it. */
  async function start(queryClient: QueryClient) {
    let answer: (row: typeof RUNNING) => void = () => {}
    let refuse: (error: Error) => void = () => {}
    let asked = false
    const { result } = renderHook(
      () =>
        useRowAction(
          qk.repositories,
          "local",
          "s1",
          () => {
            asked = true
            return new Promise<typeof RUNNING>((resolve, reject) => {
              answer = resolve
              refuse = reject
            })
          },
          { optimistic: "exited" },
        ),
      {
        wrapper: ({ children }: { children: ReactNode }) =>
          createElement(QueryClientProvider, { client: queryClient }, children),
      },
    )
    act(() => result.current.mutate())
    await waitFor(() => expect(asked).toBe(true))
    return {
      answer: (row: typeof RUNNING) => act(async () => answer(row)),
      refuse: () => act(async () => refuse(new Error("no"))),
    }
  }

  it("flips the row in the detail entry and in every cached list, keeping its other fields", async () => {
    const queryClient = seed()

    const { answer } = await start(queryClient)

    expect(queryClient.getQueryData(qk.repositories.detail("local", "s1"))).toEqual({
      ...RUNNING,
      status: "exited",
    })
    expect(queryClient.getQueryData(qk.repositories.list("local", {}))).toEqual([
      { ...RUNNING, status: "exited" },
      // Every other row in the same list is left exactly as it was.
      OTHER,
    ])
    expect(queryClient.getQueryData(qk.repositories.list("local", { limit: 1 }))).toEqual([
      { ...RUNNING, status: "exited" },
    ])
    await answer({ ...RUNNING, status: "exited" })
  })

  it("restores what it found when the daemon refuses", async () => {
    const queryClient = seed()

    const { refuse } = await start(queryClient)
    await refuse()

    expect(queryClient.getQueryData(qk.repositories.detail("local", "s1"))).toEqual(RUNNING)
    expect(queryClient.getQueryData(qk.repositories.list("local", {}))).toEqual([RUNNING, OTHER])
    expect(queryClient.getQueryData(qk.repositories.list("local", { limit: 1 }))).toEqual([RUNNING])
  })

  it("patches nothing it was not holding, and invents no entry on rollback", async () => {
    const queryClient = new QueryClient()

    const { refuse } = await start(queryClient)
    await refuse()

    expect(queryClient.getQueryData(qk.repositories.detail("local", "s1"))).toBeUndefined()
    expect(queryClient.getQueryCache().getAll()).toHaveLength(0)
  })
})

describe("cacheRow", () => {
  it("writes the answered row into its detail entry and stales the lists", () => {
    const queryClient = seed()
    const renamed = { ...RUNNING, status: "exited" }

    cacheRow(queryClient, qk.repositories, "local", renamed)

    expect(queryClient.getQueryData(qk.repositories.detail("local", "s1"))).toEqual(renamed)
    // The lists are refetched rather than patched — the daemon decides the
    // order and which of them the row still belongs to.
    expect(queryClient.getQueryState(qk.repositories.list("local", {}))?.isInvalidated).toBe(true)
  })
})

describe("dropRow", () => {
  it("drops the row's own entry and stales the lists", () => {
    const queryClient = seed()

    dropRow(queryClient, qk.repositories, "local", "s1")

    expect(queryClient.getQueryData(qk.repositories.detail("local", "s1"))).toBeUndefined()
    expect(queryClient.getQueryState(qk.repositories.list("local", {}))?.isInvalidated).toBe(true)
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
