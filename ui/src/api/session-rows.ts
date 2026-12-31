import type { InfiniteData } from "@tanstack/react-query"

import type { Seat, SessionDto, SessionRowDto, SessionStatus } from "./types"

/** The filters of a paged sessions list: each one goes to `GET /v1/sessions`. */
export interface SessionPageFilters {
  goal?: string
  task?: string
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
interface SessionOrder {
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

/** The cached pages of one sessions list. */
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
 * a list of its goal or its task alone (`hosts`, "Worker sessions in a filtered
 * list").
 */
export function sessionBelongs(session: SessionRowDto, filters: SessionPageFilters): boolean {
  const far = session.id.startsWith("far~")
  if (far && (filters.pull_request || !(filters.goal || filters.task))) return false
  return sessionMatches(session, filters)
}

/** Whether a row passes the filters. One with no known title matches no search. */
export function sessionMatches(session: SessionRowDto, filters: SessionPageFilters): boolean {
  return (
    (!filters.goal || session.goal_id === filters.goal) &&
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

/**
 * The pages with a changed session written in, in the daemon's order, or taken
 * out where `belongs` says that the filters no longer hold it. A session whose
 * place is past the loaded pages is left to the page that holds it.
 *
 * `counted` says whether the total has a session that no loaded page holds.
 * Every row but the changed one stays the same object, so it is not drawn again.
 */
export function patchSessionPages(
  list: SessionPages,
  session: SessionRowDto,
  { belongs, counted, total }: { belongs: boolean; counted: boolean; total: number },
): SessionPages {
  const held = list.pages.some((page) => page.sessions.some((row) => row.id === session.id))
  const order = sessionOrder(session)
  const end = list.pages.at(-1)?.end
  const loaded = belongs && (!end || compareSessions(order, end) <= 0)
  const next = total + Number(belongs) - Number(held || counted)
  if (!held && !loaded && next === sessionTotal(list)) return list

  const pages = list.pages.map((page) => {
    const sessions = page.sessions.filter((row) => row.id !== session.id)
    return {
      ...page,
      total: next,
      sessions: sessions.length === page.sessions.length ? page.sessions : sessions,
    }
  })
  if (loaded) {
    const follows = (row: SessionRowDto) => compareSessions(order, sessionOrder(row)) < 0
    const at = pages.findIndex((page) => page.sessions.some(follows))
    const page = at < 0 ? pages.at(-1) : pages[at]
    if (page) {
      const place = at < 0 ? page.sessions.length : page.sessions.findIndex(follows)
      page.sessions = [...page.sessions.slice(0, place), session, ...page.sessions.slice(place)]
    }
  }
  return { ...list, pages }
}
