/**
 * The limit on the slow reads of one host.
 *
 * The daemon speaks HTTP/1.1, so the webview opens at most 6 connections to a
 * host, and each event stream holds one. A few reads of 2 s took the rest, and
 * every other read waited for them. So the client sends no more than
 * {@link AT_A_TIME} slow reads to a host at once, and a fast read always finds
 * a free connection.
 */

import type { paths } from "./schema"

/**
 * Every slow read the app makes, by its route: the reads that reach `git` or
 * the forge, and the full lists, which grow with use.
 */
const SLOW_READS: ReadonlySet<string> = new Set<keyof paths>([
  // Full lists.
  "/v1/goals",
  "/v1/sessions",
  "/v1/tasks",
  // Reads that reach `git`.
  "/v1/pull-requests/{id}/diff",
  "/v1/pull-requests/{id}/files",
  "/v1/pull-requests/{id}/tree",
  "/v1/sessions/{id}/console/files",
  "/v1/tasks/{id}/diff",
  "/v1/tasks/{id}/files",
  "/v1/tasks/{id}/tree",
  // Reads that reach the forge.
  "/v1/pull-requests/{id}/comments",
  "/v1/repositories/{id}/issues",
  "/v1/repositories/{id}/pull-requests/{number}",
])

export function isSlowRead(method: string, route: string): boolean {
  return method === "GET" && SLOW_READS.has(route)
}

const AT_A_TIME = 2

/**
 * The queue of one host. It runs no more than {@link AT_A_TIME} reads at once
 * and the others in the order they came. A read whose `signal` aborts while it
 * waits leaves the queue, and never runs.
 */
export function createSlowReadQueue() {
  let running = 0
  const waiting: (() => void)[] = []

  function turn(signal: AbortSignal): Promise<void> {
    if (signal.aborted) return Promise.reject(signal.reason)
    if (running < AT_A_TIME) {
      running += 1
      return Promise.resolve()
    }
    return new Promise((resolve, reject) => {
      const start = () => {
        signal.removeEventListener("abort", leave)
        resolve()
      }
      const leave = () => {
        waiting.splice(waiting.indexOf(start), 1)
        reject(signal.reason)
      }
      signal.addEventListener("abort", leave, { once: true })
      waiting.push(start)
    })
  }

  return async function run<T>(signal: AbortSignal, read: () => Promise<T>): Promise<T> {
    await turn(signal)
    let leave: (() => void) | undefined
    try {
      // The signal can abort after the turn came and before the read starts.
      if (signal.aborted) throw signal.reason
      // A cancelled read frees its place at once, whenever `read` settles.
      const cancelled = new Promise<never>((_, reject) => {
        leave = () => reject(signal.reason)
        signal.addEventListener("abort", leave, { once: true })
      })
      return await Promise.race([read(), cancelled])
    } finally {
      if (leave) signal.removeEventListener("abort", leave)
      // The place passes straight to the next one, so `running` holds.
      const next = waiting.shift()
      if (next) next()
      else running -= 1
    }
  }
}
