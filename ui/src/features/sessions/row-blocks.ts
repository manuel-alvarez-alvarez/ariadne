/**
 * The loaded sessions of several hosts in one order, in blocks.
 *
 * A reader can load thousands of rows, and a session event moves one of them. So
 * the rows are not one array that each event makes and sorts again. They are
 * blocks of at most {@link MOST} rows, and an event changes the blocks that the
 * row leaves and joins. Every other block stays the same object, and what a view
 * worked out of it stays true.
 */

import { compareSessions, type Host, type SessionRowDto, sessionOrder } from "@/api"

/** A session and the host that lists it. */
export interface ListedSession {
  session: SessionRowDto
  host: Host
}

export type RowBlock = readonly ListedSession[]

/** The loaded pages of one host. */
export interface RowSource {
  host: Host
  pages: readonly (readonly SessionRowDto[])[]
}

export interface RowBlocks {
  blocks: readonly RowBlock[]
  /** How many rows the blocks hold. */
  count: number
}

const SIZE = 50
const MOST = 2 * SIZE

const compareRows = (a: ListedSession, b: ListedSession) =>
  compareSessions(sessionOrder(a.session), sessionOrder(b.session))

/** All the rows that `keep` holds, sorted and cut into blocks. */
export function sortRows(
  sources: readonly RowSource[],
  keep: (row: ListedSession) => boolean,
): RowBlocks {
  const rows = sources
    .flatMap(({ host, pages }) => pages.flat().map((session) => ({ session, host })))
    .filter(keep)
    .sort(compareRows)
  const blocks: RowBlock[] = []
  for (let at = 0; at < rows.length; at += SIZE) blocks.push(rows.slice(at, at + SIZE))
  return { blocks, count: rows.length }
}

/**
 * The rows after an event, from those before it. `null` where the sources differ
 * in more rows than an event moves: a full page landed, or a host came or went.
 */
export function moveRows(
  before: RowBlocks,
  from: readonly RowSource[],
  to: readonly RowSource[],
  keep: (row: ListedSession) => boolean,
): RowBlocks | null {
  if (from.length !== to.length) return null
  const gone: ListedSession[] = []
  const come: ListedSession[] = []
  for (const [index, { host, pages }] of to.entries()) {
    const old = from[index]
    if (old?.host !== host) return null
    // A patch can split a page or join two, so they are matched by what they are.
    const were = new Set(old.pages)
    const are = new Set(pages)
    const had = new Set(old.pages.filter((page) => !are.has(page)).flat())
    const has = new Set(pages.filter((page) => !were.has(page)).flat())
    for (const session of had) if (!has.has(session)) gone.push({ session, host })
    for (const session of has) if (!had.has(session)) come.push({ session, host })
  }
  if (gone.length + come.length > SIZE) return null

  const blocks = [...before.blocks]
  let { count } = before
  for (const row of gone.filter(keep)) {
    const at = blockOf(blocks, row)
    const block = blocks[at] ?? []
    const next = block.filter(({ session }) => session !== row.session)
    // The order did not find it, so the rows are not what `from` says.
    if (next.length !== block.length - 1) return null
    const after = blocks[at + 1]
    if (after && next.length + after.length <= SIZE) blocks.splice(at, 2, [...next, ...after])
    else blocks.splice(at, 1, ...(next.length > 0 ? [next] : []))
    count -= 1
  }
  for (const row of come.filter(keep)) {
    const at = blockOf(blocks, row)
    const block = blocks[at] ?? []
    const follows = block.findIndex((one) => compareRows(row, one) < 0)
    const place = follows < 0 ? block.length : follows
    const next = [...block.slice(0, place), row, ...block.slice(place)]
    const cut = next.length > MOST ? [next.slice(0, SIZE), next.slice(SIZE)] : [next]
    blocks.splice(at, 1, ...cut)
    count += 1
  }
  return { blocks, count }
}

/** The block where the order puts a row: the first one that ends at it or after it. */
function blockOf(blocks: readonly RowBlock[], row: ListedSession): number {
  const at = blocks.findIndex((block) => {
    const last = block.at(-1)
    return last !== undefined && compareRows(row, last) <= 0
  })
  return at < 0 ? Math.max(0, blocks.length - 1) : at
}
