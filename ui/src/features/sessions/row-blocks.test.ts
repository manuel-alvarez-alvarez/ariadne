import { expect, it } from "vitest"

import type { SessionRowDto } from "@/api"
import { aSession } from "@/test/fixtures"

import {
  type ListedSession,
  moveRows,
  type RowBlocks,
  type RowSource,
  sortRows,
} from "./row-blocks"

const at = (minute: number) => new Date(Date.UTC(2026, 10, 10) + minute * 60_000).toISOString()
const session = (id: string, minute: number, overrides: Partial<SessionRowDto> = {}) =>
  aSession({ id, last_activity_at: at(minute), ...overrides })
const everyRow = () => true
const rowsOf = ({ blocks }: RowBlocks) => blocks.flat().map(({ session: { id } }) => id)

/** Two hosts with 200 sessions each, one after the other in time, on pages of 50. */
function twoHosts(): RowSource[] {
  return ["local", "box"].map((host, shift) => ({
    host,
    pages: Array.from({ length: 4 }, (_, page) =>
      Array.from({ length: 50 }, (_, index) => {
        const place = (page * 50 + index) * 2 + shift
        return session(`${host}-${place}`, -place)
      }),
    ),
  }))
}

/** The sources with one session of a host taken out of its page and put on the first one. */
function moved(sources: RowSource[], host: string, id: string, next?: SessionRowDto): RowSource[] {
  return sources.map((source) =>
    source.host !== host
      ? source
      : {
          host,
          pages: source.pages.map((page, index) => {
            const others = page.some((row) => row.id === id)
              ? page.filter((row) => row.id !== id)
              : page
            return index === 0 && next ? [next, ...others] : others
          }),
        },
  )
}

it("moves one session as a new sort would, and keeps the other blocks", () => {
  const from = twoHosts()
  const before = sortRows(from, everyRow)
  const to = moved(from, "box", "box-201", session("box-201", 5))

  const after = moveRows(before, from, to, everyRow)

  if (!after) throw new Error("sorted again")
  expect(rowsOf(after)).toEqual(rowsOf(sortRows(to, everyRow)))
  expect(rowsOf(after)[0]).toBe("box-201")
  expect(after.count).toBe(400)
  expect(after.blocks.filter((block) => !before.blocks.includes(block))).toHaveLength(2)
})

it("stays equal to a new sort over many events, in blocks that stay small", () => {
  const keep = ({ session }: ListedSession) => session.status !== "exited"
  let sources = twoHosts()
  let rows = sortRows(sources, keep)
  for (let event = 0; event < 600; event += 1) {
    const host = event % 3 === 0 ? "box" : "local"
    // A fixed walk over the places, so that a failure comes back.
    const place = ((event * 37) % 200) * 2 + (host === "box" ? 1 : 0)
    const id = event % 5 === 0 ? `${host}-new-${event}` : `${host}-${place}`
    const status = event % 7 === 0 ? "exited" : "running"
    const next = event % 11 === 0 ? undefined : session(id, event + 1, { status })
    const to = moved(sources, host, id, next)
    const after = moveRows(rows, sources, to, keep)
    if (!after) throw new Error(`sorted again at event ${event}`)
    rows = after
    sources = to
  }
  expect(rowsOf(rows)).toEqual(rowsOf(sortRows(sources, keep)))
  expect(rows.count).toBe(rows.blocks.flat().length)
  expect(Math.max(...rows.blocks.map((block) => block.length))).toBeLessThanOrEqual(100)
  expect(Math.min(...rows.blocks.map((block) => block.length))).toBeGreaterThan(0)
})

it("adds the first row of an empty list, and takes out the last one", () => {
  const empty: RowSource[] = [{ host: "local", pages: [[]] }]
  const one: RowSource[] = [{ host: "local", pages: [[session("a", 0)]] }]

  const added = moveRows(sortRows(empty, everyRow), empty, one, everyRow)
  expect(added && rowsOf(added)).toEqual(["a"])
  expect(added && moveRows(added, one, empty, everyRow)).toEqual({ blocks: [], count: 0 })
})

it("finds the one row that moved when its page was split or joined to another", () => {
  const from = twoHosts()
  const before = sortRows(from, everyRow)
  const [local, box] = from
  const [first = [], second = [], ...rest] = local?.pages ?? []
  if (!local || !box) throw new Error("no hosts")
  const next = session("local-0", 5)
  const row = [next, ...first.slice(1)]
  const split = [row.slice(0, 20), row.slice(20), second, ...rest]
  const joined = [[...row, ...second], ...rest]

  for (const pages of [split, joined]) {
    const to = [{ ...local, pages }, box]
    const after = moveRows(before, from, to, everyRow)
    expect(after && rowsOf(after)).toEqual(rowsOf(sortRows(to, everyRow)))
    expect(after?.blocks.filter((block) => !before.blocks.includes(block))).toHaveLength(1)
  }
})

it("adds a page that landed together with an event, and keeps the blocks before it", () => {
  const from = twoHosts()
  const before = sortRows(from, everyRow)
  const [local, box] = moved(from, "box", "box-201", session("box-201", 5))
  if (!local || !box) throw new Error("no hosts")
  const page = Array.from({ length: 50 }, (_, index) => session(`late-${index}`, -900 - index))
  const to = [local, { ...box, pages: [...box.pages, page] }]

  const after = moveRows(before, from, to, everyRow)

  expect(after && rowsOf(after)).toEqual(rowsOf(sortRows(to, everyRow)))
  // The event changes two blocks. The page fills the last one and cuts it.
  expect(before.blocks.filter((block) => !after?.blocks.includes(block))).toHaveLength(3)
})

it.each([1_000, 5_000])("looks at few of %i rows to move the one near the end", (count) => {
  let looks = 0
  const rows = Array.from({ length: count }, (_, index) => session(`s${index}`, -index))
  const pages = Array.from({ length: count / 50 }, (_, page) =>
    rows.slice(page * 50, page * 50 + 50),
  )
  const from: RowSource[] = [{ host: "local", pages }]
  const sorted = sortRows(from, everyRow)
  const before = {
    ...sorted,
    blocks: sorted.blocks.map((block) =>
      block.map(({ host, session }) => ({
        host,
        get session() {
          looks += 1
          return session
        },
      })),
    ),
  }
  const id = `s${count - 60}`
  const to = moved(from, "local", id, session(id, 1))

  const after = moveRows(before, from, to, everyRow)

  // One block of 50 rows is gone through, and few rows of the others.
  expect(looks).toBeLessThan(80)
  expect(after && rowsOf(after)).toEqual(rowsOf(sortRows(to, everyRow)))
})

it("asks for a new sort when many rows came or a host went", () => {
  const from = twoHosts()
  const before = sortRows(from, everyRow)
  const [local, box] = from
  if (!local || !box) throw new Error("no hosts")

  expect(moveRows(before, from, [local], everyRow)).toBeNull()
  const landed = {
    ...box,
    pages: [
      ...box.pages,
      Array.from({ length: 201 }, (_, index) => session(`late-${index}`, -900 - index)),
    ],
  }
  expect(moveRows(before, from, [local, landed], everyRow)).toBeNull()
})
