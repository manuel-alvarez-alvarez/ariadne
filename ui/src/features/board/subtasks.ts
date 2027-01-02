/**
 * Which rows of the board stand below another one: a subtask below its parent,
 * where the board shows both (desktop-app, "Place of a subtask row"). A subtask
 * whose parent the board does not show stands on its own, as a task with no
 * parent does.
 */

import type { TaskRowDto } from "@/api"

interface Row {
  key: string
  /** The key of its parent, shown or not. */
  parentKey?: string
  task: Pick<TaskRowDto, "id" | "created_at">
}

interface SubtaskTree<T> {
  /** The shown subtasks of each parent, by its key, oldest first. */
  below: ReadonlyMap<string, readonly T[]>
  /** The keys of the rows that stand below their parent. */
  nested: ReadonlySet<string>
  /** How many levels the deepest of them stands below a row of no shown parent. */
  depth: number
}

/** The daemon lists the newest task first; under its parent the oldest is first. */
function oldestFirst(a: Row, b: Row): number {
  return (
    Date.parse(a.task.created_at) - Date.parse(b.task.created_at) ||
    a.task.id.localeCompare(b.task.id)
  )
}

export function subtaskTree<T extends Row>(shown: readonly T[]): SubtaskTree<T> {
  const keys = new Set(shown.map((row) => row.key))
  const hasParent = (row: T) => row.parentKey !== undefined && keys.has(row.parentKey)
  const children = new Map<string, T[]>()
  for (const row of shown) {
    if (!row.parentKey || !hasParent(row)) continue
    children.set(row.parentKey, [...(children.get(row.parentKey) ?? []), row])
  }
  const below = new Map<string, readonly T[]>()
  const nested = new Set<string>()
  let depth = 0
  // From the rows of no shown parent down: the daemon refuses a cycle, and a
  // list that has one still draws each of its tasks, on its own.
  const place = (rows: readonly T[], level: number) => {
    for (const row of rows) {
      const own = children.get(row.key)
      if (!own) continue
      const ordered = [...own].sort(oldestFirst)
      below.set(row.key, ordered)
      depth = Math.max(depth, level + 1)
      for (const subtask of ordered) nested.add(subtask.key)
      place(ordered, level + 1)
    }
  }
  place(
    shown.filter((row) => !hasParent(row)),
    0,
  )
  return { below, nested, depth }
}
