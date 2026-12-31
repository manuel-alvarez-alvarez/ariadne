/**
 * The body of a long table, which mounts only the rows near the window.
 *
 * A row costs a menu, hints and layout, so a table that a reader scrolled a long
 * way down would pay for each row above it. A space takes their place, with the
 * height that they had when they were last drawn, or that of an average row
 * where they never were.
 *
 * The row that last had the focus stays mounted wherever it is: the keyboard
 * scrolls from it, and a menu or a panel gives the focus back to it.
 *
 * Give the columns fixed widths. The browser measures the mounted rows alone,
 * and would move the columns during a scroll.
 */

import { Fragment, type ReactNode, useLayoutEffect, useMemo, useReducer, useRef } from "react"

import { TableBody } from "@/components/ui/table"

/** How far past each edge of the window rows are mounted, in CSS pixels. */
const MARGIN = 800
/** The range moves in steps of this many rows, and not for each row that passes. */
const STEP = 10
/** The rows of the first draw, before anything is measured. */
const FIRST = 50

export function WindowBody<T>({
  rows,
  rowKey,
  renderRow,
  columns,
  children,
}: {
  rows: readonly T[]
  rowKey: (row: T) => string
  /** One `<tr>`. */
  renderRow: (row: T) => ReactNode
  /** How many columns a space covers. */
  columns: number
  /** What follows the rows: the loading rows, or the empty row. */
  children?: ReactNode
}) {
  // biome-ignore lint/correctness/useExhaustiveDependencies: a row has one key for its life
  const keys = useMemo(() => rows.map(rowKey), [rows])
  const body = useRef<HTMLTableSectionElement>(null)
  const range = useRef({ start: 0, end: FIRST })
  const heights = useRef(new Map<string, number>())
  const average = useRef(0)
  const keyOf = useRef(new WeakMap<Element, string>())
  const focused = useRef<string | null>(null)
  const [, redraw] = useReducer((count: number) => count + 1, 0)

  const heightAt = (index: number) => heights.current.get(keys[index] ?? "") ?? average.current

  const place = () => {
    if (!body.current) return
    const { top, height } = body.current.getBoundingClientRect()
    let next = { start: 0, end: keys.length }
    // A table with no layout has no view to fit its rows to.
    if (height > 0 && average.current > 0) {
      let index = 0
      let y = top
      while (index < keys.length && y + heightAt(index) < -MARGIN) y += heightAt(index++)
      const start = Math.floor(index / STEP) * STEP
      while (index < keys.length && y < window.innerHeight + MARGIN) y += heightAt(index++)
      next = { start, end: Math.ceil(index / STEP) * STEP }
    }
    if (next.start === range.current.start && next.end === range.current.end) return
    range.current = next
    redraw()
  }
  const latestPlace = useRef(place)
  latestPlace.current = place

  // Each draw can mount a row that was never measured, or move one.
  useLayoutEffect(() => {
    let index = 0
    const measured: number[] = []
    for (const row of body.current?.rows ?? []) {
      const skipped = Number(row.dataset.tableSpace ?? 0)
      index += skipped
      if (skipped > 0) continue
      const key = keys[index]
      if (key === undefined) break
      const { height } = row.getBoundingClientRect()
      if (height > 0) {
        heights.current.set(key, height)
        measured.push(height)
      }
      keyOf.current.set(row, key)
      // A screen reader counts by these, since most rows are not there. The
      // heading is the first row.
      row.ariaRowIndex = String(index + 2)
      index += 1
    }
    // One value for the life of the table: a new one for each draw could move
    // the range back and forth without end.
    if (average.current === 0 && measured.length > 0)
      average.current = measured.reduce((sum, height) => sum + height, 0) / measured.length
    const table = body.current?.closest("table")
    if (table) table.ariaRowCount = String(keys.length + 1)
    latestPlace.current()
  })

  useLayoutEffect(() => {
    const onMove = () => latestPlace.current()
    // A scroll event does not bubble, so that of the box around the table is
    // heard on its way down.
    document.addEventListener("scroll", onMove, { capture: true, passive: true })
    window.addEventListener("resize", onMove)
    return () => {
      document.removeEventListener("scroll", onMove, { capture: true })
      window.removeEventListener("resize", onMove)
    }
  }, [])

  const drawn: ReactNode[] = []
  let from = 0
  const spaceTo = (index: number) => {
    if (index <= from) return
    let height = 0
    for (let at = from; at < index; at += 1) height += heightAt(at)
    drawn.push(
      <tr key={`space ${drawn.length}`} aria-hidden data-table-space={index - from}>
        <td colSpan={columns} style={{ height, padding: 0 }} />
      </tr>,
    )
  }
  const drawRow = (index: number) => {
    const row = rows[index]
    if (row === undefined) return
    spaceTo(index)
    drawn.push(<Fragment key={`row ${keys[index]}`}>{renderRow(row)}</Fragment>)
    from = index + 1
  }
  const { start, end } = range.current
  const kept = focused.current === null ? -1 : keys.indexOf(focused.current)
  if (kept >= 0 && kept < start) drawRow(kept)
  for (let index = start; index < Math.min(end, rows.length); index += 1) drawRow(index)
  if (kept >= end) drawRow(kept)
  spaceTo(rows.length)

  return (
    <TableBody
      ref={body}
      onFocus={(event) => {
        const row = event.target.closest("tr")
        focused.current = (row && keyOf.current.get(row)) ?? null
      }}
    >
      {drawn}
      {children}
    </TableBody>
  )
}
