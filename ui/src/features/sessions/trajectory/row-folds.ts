/**
 * The open groups and step details of the transcript, kept in the console's
 * view state (`console-view-state.ts`). A row moves between lists as its step
 * ends, and expand, collapse and a change of tab mount a new pane, so the
 * state cannot live in the row. Outside a transcript, as in the full view, a
 * row keeps its own state.
 */

import { createContext, useCallback, useContext, useState, useSyncExternalStore } from "react"

import { readViewState, updateViewState, watchViewState } from "../console/console-view-state"

/** The view key of the transcript the rows are in; none outside a transcript. */
export const ViewKeyContext = createContext<string | null>(null)

const NONE: Readonly<Record<string, boolean | string>> = {}

/** The id of the open state of a step's detail. */
export function detailFoldId(stepId: string): string {
  return `step:${stepId}`
}

/** The id of the open state of a group, by its first call. */
export function groupFoldId(firstId: string): string {
  return `group:${firstId}`
}

/** The id under which a run keeps the ended steps it holds below its closed handle. */
export function heldFoldId(runId: string): string {
  return `held:${runId}`
}

/** The view key of the transcript around, or null. */
export function useViewKey(): string | null {
  return useContext(ViewKeyContext)
}

/** The open rows of the transcript around, by row id, and the steps each run holds. */
export function useOpenRows(): Readonly<Record<string, boolean | string>> {
  const key = useViewKey()
  const watch = useCallback(
    (listener: () => void) => (key ? watchViewState(key, listener) : () => {}),
    [key],
  )
  return useSyncExternalStore(watch, () => (key ? readViewState(key).rowFolds : NONE))
}

/** Whether the row `id` is open, and the way to open or close it. */
export function useRowFold(id: string): [boolean, () => void] {
  const key = useViewKey()
  const rows = useOpenRows()
  const [local, setLocal] = useState(false)
  if (!key) return [local, () => setLocal((was) => !was)]
  return [
    rows[id] === true,
    () => {
      const kept = readViewState(key).rowFolds
      updateViewState(key, { rowFolds: { ...kept, [id]: kept[id] !== true } })
    },
  ]
}
