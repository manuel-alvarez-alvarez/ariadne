/**
 * Output that the stream brings later than its update: a step detail that the
 * console reads again at a new `detail_rev` grows only once the read answers.
 * The block tells the transcript, so the growth counts as new output for the
 * `New output` mark (spec 015, rule 96e).
 */

import { createContext, useContext, useLayoutEffect, useRef } from "react"

/** Call it before a block grows from the stream; outside a transcript it does nothing. */
export const StreamGrowthContext = createContext<() => void>(() => {})

/**
 * Tell the transcript when `value` changes from one read to the next. The
 * first read is the reader's own, as when a detail opens, and is not output,
 * unless `first` says the stream already moved on before it answered.
 */
export function useStreamGrowth(value: unknown, first = false) {
  const note = useContext(StreamGrowthContext)
  const last = useRef<unknown>(undefined)
  useLayoutEffect(() => {
    if (value === undefined) return
    if ((first || last.current !== undefined) && last.current !== value) note()
    last.current = value
  }, [value, first, note])
}
