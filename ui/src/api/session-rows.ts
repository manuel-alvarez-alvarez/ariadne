import type { InfiniteData } from "@tanstack/react-query"

import { firstPlace } from "@/lib/first-place"
import type { Seat, SessionDto, SessionRowDto, SessionStatus } from "./types"

/** The filters of a paged sessions list: each one goes to `GET /v1/sessions`. */
export interface SessionPageFilters {
  task?: string
  /** The task with this id and each subtask below it. */
  tree?: string
  pull_request?: string
  status?: SessionStatus
  /** Only the sessions with a live agent: starting, running or idle. */
  live?: true
  /** Only the sessions with an attention reason. */
  attention?: true
  seat?: Seat
  /** The registry agent, the part of the model before its colon. */
  agent?: string
  /** An absolute path: the sessions in it or below it. */
  dir?: string
  since?: string
  until?: string
  /** Text of the title, without case. */
  q?: string
}

/** What the daemon orders a session by: last activity, then agent, then id. */
export interface SessionOrder {
  /** The whole second, and its fraction as nine digits. Null sorts last. */
  at: readonly [number, string] | null
  agent: string
  id: string
}

export interface SessionRowPage {
  sessions: SessionRowDto[]
  next_cursor: string | null
  /** How many sessions the filters leave, over every page. */
  total: number
  /**
   * The place of the last row at the time of the read, while more pages
   * follow. The next page starts there, wherever that row moves to.
   */
  end: SessionOrder | null
}

/**
 * The cached pages of one sessions list. Events move rows to the first page, so
 * a patch splits a page that grew and joins one that shrank to the next
 * ({@link patchSessionPages}). `pageParams` has one entry for each page that was
 * read, whatever became of its rows.
 */
export type SessionPages = InfiniteData<SessionRowPage, string | null>

/** An RFC 3339 time, compared to the nanosecond: the daemon keeps that much. */
function moment(value: string | null | undefined): SessionOrder["at"] {
  if (!value) return null
  const second = Date.parse(value.replace(/\.\d+/, ""))
  if (Number.isNaN(second)) return null
  return [second, (/\.(\d+)/.exec(value)?.[1] ?? "").padEnd(9, "0")]
}

type Moment = NonNullable<SessionOrder["at"]>

function compareMoments([a, aRest]: Moment, [b, bRest]: Moment): number {
  return a - b || (aRest < bRest ? -1 : aRest > bRest ? 1 : 0)
}

// A cached row never changes in place, so its order is read once.
const orders = new WeakMap<SessionDto, SessionOrder>()

export function sessionOrder(session: SessionDto): SessionOrder {
  let order = orders.get(session)
  if (!order) {
    order = {
      at: moment(session.last_activity_at ?? session.created_at),
      agent: agentOf(session),
      id: session.id,
    }
    orders.set(session, order)
  }
  return order
}

/** The daemon's order of a sessions list: negative where `a` comes first. */
export function compareSessions(a: SessionOrder, b: SessionOrder): number {
  if (a.at && b.at) {
    const later = compareMoments(b.at, a.at)
    if (later) return later
  } else if (a.at || b.at) {
    return a.at ? -1 : 1
  }
  if (a.agent !== b.agent) return a.agent < b.agent ? -1 : 1
  return a.id < b.id ? -1 : a.id > b.id ? 1 : 0
}

function agentOf(session: SessionDto): string {
  return session.model.split(":", 1)[0] ?? ""
}

const LIVE: readonly SessionStatus[] = ["starting", "running", "idle"]

/**
 * Whether the daemon lists a session under these filters. A far session is in
 * a list of its task or of a task above it alone (`hosts`, "Worker sessions in a
 * list of a task"). `inTree` is the answer for the `tree` filter, which no
 * field of a session gives.
 */
export function sessionBelongs(
  session: SessionRowDto,
  filters: SessionPageFilters,
  inTree = false,
): boolean {
  const far = session.id.startsWith("far~")
  if (far && (filters.pull_request || !(filters.task || filters.tree))) return false
  return sessionMatches(session, filters, inTree)
}

/** Whether a row passes the filters. One with no known title matches no search. */
export function sessionMatches(
  session: SessionRowDto,
  filters: SessionPageFilters,
  inTree = false,
): boolean {
  return (
    (!filters.tree || inTree) &&
    (!filters.task || session.task_id === filters.task) &&
    (!filters.pull_request || session.pull_request_id === filters.pull_request) &&
    (!filters.status || session.status === filters.status) &&
    (!filters.live || LIVE.includes(session.status)) &&
    (!filters.attention || session.attention_reason != null) &&
    (!filters.seat || session.seat === filters.seat) &&
    (!filters.agent || agentOf(session) === filters.agent) &&
    (!filters.dir || isUnder(session.worktree_path, filters.dir)) &&
    isWithin(sessionOrder(session).at, filters) &&
    (!filters.q || !!session.title?.toLowerCase().includes(filters.q.toLowerCase()))
  )
}

/** Whether `path` is `dir` or below it, by whole path parts. */
function isUnder(path: string | null | undefined, dir: string): boolean {
  const parts = (value: string) => value.split("/").filter((part) => part !== "" && part !== ".")
  const held = parts(path ?? "")
  return path != null && parts(dir).every((part, index) => part === held[index])
}

function isWithin(at: SessionOrder["at"], { since, until }: SessionPageFilters): boolean {
  const from = moment(since)
  const to = moment(until)
  return (
    (!from || (at !== null && compareMoments(at, from) >= 0)) &&
    (!to || (at !== null && compareMoments(at, to) <= 0))
  )
}

/** The total of a list: what the newest page read says. */
export function sessionTotal(list: Pick<SessionPages, "pages"> | undefined): number {
  return list?.pages.at(-1)?.total ?? 0
}

type CachedList = SessionRowDto[] | Pick<SessionPages, "pages">

// The rows of a cached list by id. A list can be long, so no event goes through
// it. For a list of pages the key is its last page: each patch makes that page
// anew, and a page that lands comes after it. So the index says what every page
// up to its key holds, and a page that landed is all there is to add.
const rowsById = new WeakMap<object, Map<string, SessionRowDto>>()

/** What an index can be of: a whole list, or each page of one. */
function partsOf(list: CachedList): readonly (SessionRowDto[] | SessionRowPage)[] {
  return Array.isArray(list) ? [list] : list.pages
}

function indexOf(list: CachedList): Map<string, SessionRowDto> {
  const parts = partsOf(list)
  const landed: (SessionRowDto[] | SessionRowPage)[] = []
  let from = parts.at(-1)
  while (from && !rowsById.has(from)) {
    landed.unshift(from)
    from = parts[parts.length - 1 - landed.length]
  }
  const rows = (from && rowsById.get(from)) ?? new Map<string, SessionRowDto>()
  for (const part of landed)
    for (const row of Array.isArray(part) ? part : part.sessions) rows.set(row.id, row)
  moveIndex(rows, from, parts.at(-1))
  return rows
}

/** An index follows one list as it changes, so the list before lets it go. */
function moveIndex(rows: Map<string, SessionRowDto>, from?: object, to?: object): void {
  if (from) rowsById.delete(from)
  if (to) rowsById.set(to, rows)
}

/** The row that a cached list holds for a session, on whichever page. */
export function heldRow(list: CachedList, id: string): SessionRowDto | undefined {
  return indexOf(list).get(id)
}

/** Hand the rows by id of a list on to the list that a patch of one session made of it. */
function keepIndex<T extends CachedList>(from: T, to: T, id: string, row?: SessionRowDto): T {
  const rows = indexOf(from)
  if (row) rows.set(id, row)
  else rows.delete(id)
  moveIndex(rows, partsOf(from).at(-1), partsOf(to).at(-1))
  return to
}

/**
 * The total after a page that was read while events arrived. `before` is the
 * total at the start of the read, `answered` that of the page, and the events
 * added `joined` sessions to the list and took `left` out of it.
 *
 * The daemon counted at some moment among those events, so an answer that they
 * explain has some of them, and all of them count. Any other answer has a change
 * that no event told, and it is the newest count there is.
 */
export function totalAfterRead(
  before: number,
  answered: number,
  { joined, left }: { joined: number; left: number },
): number {
  const explained = answered >= before - left && answered <= before + joined
  return explained ? before + joined - left : answered
}

/**
 * The pages with a changed session written in, in the daemon's order, or taken
 * out where `belongs` says that the filters no longer hold it. A session whose
 * place is past the loaded pages is left to the page that holds it.
 *
 * The order says which page has a row, so only the pages that change are copied,
 * and none gets longer than {@link MOST_ROWS}. Every row but the changed one stays
 * the same object, and is not drawn again.
 */
export function patchSessionPages(
  list: SessionPages,
  session: SessionRowDto,
  { belongs, total }: { belongs: boolean; total: number },
): SessionPages {
  const held = heldRow(list, session.id)
  const end = list.pages.at(-1)?.end
  const loaded = belongs && (!end || compareSessions(sessionOrder(session), end) <= 0)
  if (!held && !loaded && total === sessionTotal(list)) return list

  const pages = [...list.pages]
  const replace = (at: number, change: (page: SessionRowPage) => Partial<SessionRowPage>) => {
    const page = pages[at]
    if (page) pages[at] = { ...page, ...change(page) }
  }
  if (held) {
    const guess = pageOf(pages, held)
    const at = pages[guess]?.sessions.includes(held)
      ? guess
      : pages.findIndex((page) => page.sessions.includes(held))
    replace(at, ({ sessions }) => ({ sessions: exchangeRow(sessions, held, undefined) }))
    joinNext(pages, at)
  }
  if (loaded) {
    const at = pageOf(pages, session)
    replace(at, ({ sessions }) => ({ sessions: exchangeRow(sessions, undefined, session) }))
    split(pages, at)
  }
  replace(pages.length - 1, () => ({ total }))
  return keepIndex(list, { ...list, pages }, session.id, loaded ? session : undefined)
}

/** The most rows that a page keeps, and what a page has at most after a join. */
const MOST_ROWS = 100
const JOINED_ROWS = MOST_ROWS / 2

/** Cut a page that grew too long in two. The last part starts the next page. */
function split(pages: SessionRowPage[], at: number): void {
  const page = pages[at]
  if (!page || page.sessions.length <= MOST_ROWS) return
  const { sessions } = page
  pages.splice(
    at,
    1,
    { ...page, sessions: sessions.slice(0, JOINED_ROWS) },
    { ...page, sessions: sessions.slice(JOINED_ROWS) },
  )
}

/** Put a page that got short in front of the next one, which says what follows. */
function joinNext(pages: SessionRowPage[], at: number): void {
  const page = pages[at]
  const next = pages[at + 1]
  if (!page || !next) return
  const count = page.sessions.length
  if (count > 0 && count + next.sessions.length > JOINED_ROWS) return
  pages.splice(at, 2, { ...next, sessions: [...page.sessions, ...next.sessions] })
}

/**
 * The page where the order puts a session: the first one that ends at it or
 * after it. A page that events emptied still ends where the next one starts.
 */
function pageOf(pages: SessionRowPage[], session: SessionRowDto): number {
  const order = sessionOrder(session)
  // No page follows the last one, so it takes what is after all the others.
  return firstPlace(pages.length - 1, (index) => {
    const page = pages[index]
    const last = page?.sessions.at(-1)
    const end = last ? sessionOrder(last) : page?.end
    return !!end && compareSessions(end, order) < 0
  })
}

/**
 * A whole list with a changed session written in, in the daemon's order, or
 * taken out.
 */
export function patchWholeList(
  list: SessionRowDto[],
  session: SessionRowDto,
  belongs: boolean,
): SessionRowDto[] {
  const held = heldRow(list, session.id)
  if (!held && !belongs) return list
  const row = belongs ? session : undefined
  return keepIndex(list, exchangeRow(list, held, row), session.id, row)
}

/** A copy of ordered rows with `out` taken out and `into` put in its place. */
function exchangeRow(
  rows: SessionRowDto[],
  out: SessionRowDto | undefined,
  into: SessionRowDto | undefined,
): SessionRowDto[] {
  const next = [...rows]
  if (out) {
    const guess = placeOf(next, out)
    next.splice(next[guess] === out ? guess : next.indexOf(out), 1)
  }
  if (into) next.splice(placeOf(next, into), 0, into)
  return next
}

/** How many rows of an ordered list come before a session. */
function placeOf(list: SessionRowDto[], session: SessionRowDto): number {
  const order = sessionOrder(session)
  return firstPlace(list.length, (index) => {
    const row = list[index]
    return !!row && compareSessions(sessionOrder(row), order) < 0
  })
}
