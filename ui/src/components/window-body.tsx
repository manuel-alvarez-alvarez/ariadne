/**
 * The body of a long table, which mounts only the rows near the window.
 *
 * A row costs a menu, hints and layout, so a table that a reader scrolled a long
 * way down would pay for each row above it. A space takes their place, with the
 * height that they had when they were last drawn, or that of an average row
 * where they never were.
 *
 * The rows come in blocks. The height of a block is added up once, and again
 * only when the block is another one or a row of it was measured anew. So a draw
 * costs the mounted rows and the number of blocks, and not each loaded row.
 *
 * The row that last had the focus stays mounted wherever it is: the keyboard
 * scrolls from it, and a menu or a panel gives the focus back to it.
 *
 * Give the columns fixed widths. The browser measures the mounted rows alone,
 * and would move the columns during a scroll.
 */

import { Fragment, type ReactNode, useLayoutEffect, useReducer, useRef } from "react"

import { TableBody } from "@/components/ui/table"

/** How far past each edge of the window rows are mounted, in CSS pixels. */
const MARGIN = 800
/** The range moves in steps of this many rows, and not for each row that passes. */
const STEP = 10
/** The rows of the first draw, before anything is measured. */
const FIRST = 50

type Blocks<T> = readonly (readonly T[])[]

/** A row, and the block that held it when it was last seen. */
interface KeptRow<T> {
  key: string
  block: readonly T[]
}

/** Each block with the place of its first row. */
function* placed<T>(blocks: Blocks<T>): Generator<[block: readonly T[], from: number]> {
  let from = 0
  for (const block of blocks) {
    yield [block, from]
    from += block.length
  }
}

/** What was measured of the rows, for the life of the table. */
class Heights<T> {
  private readonly rows = new Map<string, number>()
  private readonly rowKey: (row: T) => string
  private sums = new WeakMap<readonly T[], number>()
  /**
   * The height of a row that was never drawn. It has one value for the life of
   * the table: a new one for each draw could move the range back and forth.
   */
  private average = 0

  constructor(rowKey: (row: T) => string) {
    this.rowKey = rowKey
  }

  get isMeasured(): boolean {
    return this.average > 0
  }

  key(row: T): string {
    return this.rowKey(row)
  }

  of(row: T): number {
    return this.rows.get(this.key(row)) ?? this.average
  }

  ofBlock(block: readonly T[]): number {
    let sum = this.sums.get(block)
    if (sum === undefined) {
      sum = block.reduce((height, row) => height + this.of(row), 0)
      this.sums.set(block, sum)
    }
    return sum
  }

  /** The height of the rows from one place up to another. */
  between(blocks: Blocks<T>, start: number, end: number): number {
    let sum = 0
    for (const [block, from] of placed(blocks)) {
      if (from >= end) break
      const to = from + block.length
      if (to <= start) continue
      if (from >= start && to <= end) sum += this.ofBlock(block)
      else for (const row of block.slice(Math.max(0, start - from), end - from)) sum += this.of(row)
    }
    return sum
  }

  measured(seen: readonly { row: T; block: readonly T[]; height: number }[]): void {
    if (!this.isMeasured && seen.length > 0) {
      this.average = seen.reduce((sum, { height }) => sum + height, 0) / seen.length
      this.sums = new WeakMap()
    }
    for (const { row, block, height } of seen) {
      if (this.of(row) !== height) this.sums.delete(block)
      this.rows.set(this.key(row), height)
    }
  }
}

export function WindowBody<T>({
  blocks,
  rowKey,
  renderRow,
  columns,
  children,
}: {
  /** The rows in order. A block that did not change stays the same array. */
  blocks: Blocks<T>
  rowKey: (row: T) => string
  /** One `<tr>`. */
  renderRow: (row: T) => ReactNode
  /** How many columns a space covers. */
  columns: number
  /** What follows the rows: the loading rows, or the empty row. */
  children?: ReactNode
}) {
  const body = useRef<HTMLTableSectionElement>(null)
  const range = useRef({ start: 0, end: FIRST })
  const heights = useRef<Heights<T>>(null)
  heights.current ??= new Heights(rowKey)
  const height = heights.current
  const rowOf = useRef(new WeakMap<Element, KeptRow<T>>())
  const focused = useRef<KeptRow<T> | null>(null)
  const drawnBlocks = useRef<ReadonlySet<readonly T[]>>(new Set())
  const [, redraw] = useReducer((count: number) => count + 1, 0)

  const count = blocks.reduce((sum, block) => sum + block.length, 0)

  const place = () => {
    if (!body.current) return
    const box = body.current.getBoundingClientRect()
    let next = { start: 0, end: FIRST }
    if (height.isMeasured) {
      const top = rowAt(blocks, height, -MARGIN - box.top)
      const bottom = rowAt(blocks, height, window.innerHeight + MARGIN - box.top)
      next = { start: Math.floor(top / STEP) * STEP, end: Math.ceil((bottom + 1) / STEP) * STEP }
    } else if (count > 0 && box.height === 0) {
      // Rows were drawn and have no height: there is no layout to fit them to.
      next = { start: 0, end: count }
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
    const at = cursor(blocks)
    const seen: { row: T; block: readonly T[]; height: number }[] = []
    for (const node of body.current?.rows ?? []) {
      const skipped = Number(node.dataset.tableSpace ?? 0)
      index += skipped
      if (skipped > 0) continue
      const here = at(index)
      if (!here) break
      const drawn = node.getBoundingClientRect().height
      if (drawn > 0) seen.push({ ...here, height: drawn })
      rowOf.current.set(node, { key: height.key(here.row), block: here.block })
      // A screen reader counts by these, since most rows are not there. The
      // heading is the first row.
      node.ariaRowIndex = String(index + 2)
      index += 1
    }
    height.measured(seen)
    drawnBlocks.current = new Set(blocks)
    const table = body.current?.closest("table")
    if (table) table.ariaRowCount = String(count + 1)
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

  const at = cursor(blocks)
  const drawn: ReactNode[] = []
  let from = 0
  const spaceTo = (index: number) => {
    if (index <= from) return
    drawn.push(
      <tr key={`space ${drawn.length}`} aria-hidden data-table-space={index - from}>
        <td colSpan={columns} style={{ height: height.between(blocks, from, index), padding: 0 }} />
      </tr>,
    )
  }
  const drawRow = (index: number) => {
    const row = at(index)?.row
    if (row === undefined) return
    spaceTo(index)
    drawn.push(<Fragment key={`row ${height.key(row)}`}>{renderRow(row)}</Fragment>)
    from = index + 1
  }
  const found = focused.current && find(blocks, height, focused.current, drawnBlocks.current)
  focused.current = found && { key: found.key, block: found.block }
  const { start, end } = range.current
  const kept = found?.index ?? -1
  if (kept >= 0 && kept < start) drawRow(kept)
  for (let index = start; index < Math.min(end, count); index += 1) drawRow(index)
  if (kept >= end) drawRow(kept)
  spaceTo(count)

  return (
    <TableBody
      ref={body}
      onFocus={(event) => {
        const row = event.target.closest("tr")
        focused.current = (row && rowOf.current.get(row)) ?? null
      }}
    >
      {drawn}
      {children}
    </TableBody>
  )
}

/** Reads rows by their place. Places that go up go through the blocks once. */
function cursor<T>(blocks: Blocks<T>) {
  let at = 0
  let from = 0
  return (index: number): { row: T; block: readonly T[] } | undefined => {
    if (index < from) {
      at = 0
      from = 0
    }
    for (let block = blocks[at]; block; block = blocks[++at]) {
      const row = block[index - from]
      if (row !== undefined) return { row, block }
      from += block.length
    }
    return undefined
  }
}

/** The place of the row at a height below the top of the body. */
function rowAt<T>(blocks: Blocks<T>, height: Heights<T>, y: number): number {
  let top = 0
  let index = 0
  for (const block of blocks) {
    const bottom = top + height.ofBlock(block)
    if (bottom < y) {
      top = bottom
      index += block.length
      continue
    }
    for (const row of block) {
      top += height.of(row)
      if (top >= y) return index
      index += 1
    }
  }
  return index
}

/**
 * Where a row is now, or `null` where it left. It is in the block that held it,
 * or that block changed: then it is in a block that was not drawn before, or in
 * none. So the blocks that stayed the same are not gone through.
 */
function find<T>(
  blocks: Blocks<T>,
  height: Heights<T>,
  kept: KeptRow<T>,
  drawn: ReadonlySet<readonly T[]>,
): (KeptRow<T> & { index: number }) | null {
  for (const [block, from] of placed(blocks)) {
    if (block !== kept.block && drawn.has(block)) continue
    const at = block.findIndex((row) => height.key(row) === kept.key)
    if (at >= 0) return { key: kept.key, block, index: from + at }
  }
  return null
}
