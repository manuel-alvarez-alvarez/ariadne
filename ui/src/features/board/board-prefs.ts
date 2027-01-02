/**
 * How *this* reader lays out the tasks board, remembered across restarts.
 *
 * Local rather than URL state, as the folds are (`collapsed-lanes.ts`): a
 * shared link names a task, not the way someone reads the list. A store that
 * cannot be read or written (a webview with storage disabled) degrades to the
 * defaults.
 */

import { useCallback, useState } from "react"

const GROUP_KEY = "ariadne.board.group"
const TREE_KEY = "ariadne.board.tree"

/** The forms of the list: each subtask under its parent, in sections by state, or flat. */
export const GROUP_BY = [
  { value: "parent", label: "Subtasks under their task" },
  { value: "state", label: "Group by status" },
  { value: "none", label: "No group" },
] as const

export type GroupBy = (typeof GROUP_BY)[number]["value"]

export function useBoardGroup(): { groupBy: GroupBy; setGroupBy: (next: GroupBy) => void } {
  const [stored, setStored] = useStored(GROUP_KEY)
  // Anything that is not a form, such as one of an earlier release, reads as the default.
  const groupBy = GROUP_BY.find((form) => form.value === stored)?.value ?? "parent"
  return { groupBy, setGroupBy: setStored }
}

/** Whether a task stands under a task it depends on; only an explicit "on" says so. */
export function useBoardTree(): { tree: boolean; setTree: (next: boolean) => void } {
  const [stored, setStored] = useStored(TREE_KEY)
  const setTree = useCallback((next: boolean) => setStored(next ? "on" : "off"), [setStored])
  return { tree: stored === "on", setTree }
}

/** One stored word, and the way to change it. */
function useStored(key: string): [string | null, (next: string) => void] {
  const [value, setValue] = useState(() => load(key))
  const store = useCallback(
    (next: string) => {
      setValue(next)
      save(key, next)
    },
    [key],
  )
  return [value, store]
}

function load(key: string): string | null {
  try {
    return localStorage.getItem(key)
  } catch {
    return null
  }
}

function save(key: string, value: string): void {
  try {
    localStorage.setItem(key, value)
  } catch {
    // A board that cannot remember the form still takes it for this run.
  }
}
