/**
 * Which task of the board a review or babysit row stands under: its original
 * task, the shown task with the same `pr_url` and no `operation`. The rows pair
 * through the request and never through ids, which are unique on one host only.
 */

import type { Host, TaskRowDto } from "@/api"

export type PrOperation = NonNullable<TaskRowDto["operation"]>

interface Row {
  key: string
  /** The host that lists the task. */
  host: Host
  task: Pick<TaskRowDto, "pr_url" | "operation">
}

/**
 * The original task of each review or babysit row that has one, by the key of
 * that row. Of two tasks with one request, the row takes the one its own host
 * lists, else the first.
 */
export function originalsOf<T extends Row>(shown: readonly T[]): Map<string, T> {
  const opened = new Map<string, T[]>()
  for (const row of shown) {
    const { pr_url, operation } = row.task
    if (!pr_url || operation) continue
    opened.set(pr_url, [...(opened.get(pr_url) ?? []), row])
  }
  const originals = new Map<string, T>()
  for (const row of shown) {
    const { pr_url, operation } = row.task
    if (!pr_url || !operation) continue
    const tasks = opened.get(pr_url)
    const original = tasks?.find((task) => task.host === row.host) ?? tasks?.[0]
    if (original) originals.set(row.key, original)
  }
  return originals
}
