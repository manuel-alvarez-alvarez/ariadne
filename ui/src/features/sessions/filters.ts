/**
 * The sessions screen's filters, as URL search params.
 *
 * They live in the URL for the reason the tasks board's does: every other bit
 * of screen state is already there, a reload is routine in a hash-router
 * desktop app, and a narrowed screen is worth linking to. Each is one value —
 * `?status=failed`, `?seat=agent`, `?task=<id>`, `?tree=<id>` — and an
 * absent param is no filter.
 *
 * The last two are the daemon's own list filters, of which the URL has one at
 * most: `#/sessions?task=<id>` is every agent that has run for that task alone,
 * and `?tree=<id>` is those of its subtasks too, with a chip in the header
 * saying so. Everywhere else `?task=` opens a panel, which is why
 * `components/detail-panels.tsx` has to know that this screen claims it — the
 * one place in the app where a param means two things.
 *
 * The URL only lasts as long as the user is on the screen, and the sidebar
 * links to a bare `/sessions`. So every selection is mirrored into the
 * persisted settings and put back on an entry that carries none of its own
 * — see `restoreSessionFilters` and `use-session-filters.ts`, which follow the
 * tasks board's `filters.ts` / `use-status-filter.ts` pair.
 */

import {
  type Host,
  LOCAL_HOST,
  type Seat,
  type SessionPageFilters,
  type SessionStatus,
} from "@/api"
import { SEAT_LABELS } from "@/lib/format"

import { SESSION_STATUS_META } from "./session-display"

/** The params the filters travel in, alongside `?session=`. */
export const STATUS_PARAM = "status"
export const SEAT_PARAM = "seat"
/** The two that the chip stands for: one task, or a task with its subtasks. */
export const TASK_PARAM = "task"
export const TREE_PARAM = "tree"

/**
 * The host the chip's id belongs to, beside it. An id is only unique on the host
 * that minted it, so a chip without one is `local`'s, as a panel link without
 * `?host=` is.
 */
const TASK_HOST_PARAM = "task_host"

/** The params this screen remembers, and the only ones `filterBy` writes. */
export type FilterParam =
  | typeof STATUS_PARAM
  | typeof SEAT_PARAM
  | typeof TASK_PARAM
  | typeof TREE_PARAM

/** Which of the two the chip is about. */
type ScopeParam = typeof TASK_PARAM | typeof TREE_PARAM

/** What the list is narrowed to: a task of one host, alone or with its subtasks. */
export interface TaskScope {
  id: string
  host: Host
  withSubtasks: boolean
}

/** The params the chip travels in, host included, for the ones that clear it. */
export const SCOPE_QUERY_PARAMS = [TASK_PARAM, TREE_PARAM, TASK_HOST_PARAM]

/** No filter, in both dropdowns: the value a param that is absent stands for. */
export const ALL = "all"

/**
 * The three statuses a session with a live agent can be in. `GET /v1/sessions`
 * takes a single status, and lists these three where the request asks for no
 * status and not for `all` — see `SessionPageFilters.live`.
 */
export const LIVE = "live"

/**
 * Not a status either, and not even about one: the sessions the daemon has
 * raised a reason on. It sits in the status dropdown because it is what that
 * dropdown is opened for — "show me the ones I have to do something about" —
 * and because it is exclusive with picking a status, being a cut across all of
 * them. The daemon answers it, and `useSessionPages` drops what the strip does
 * not raise.
 */
export const ATTENTION = "attention"

/** Every status, in the order the badge ramp declares them (live ones first). */
export const STATUSES = Object.keys(SESSION_STATUS_META) as SessionStatus[]

export const SEATS = Object.keys(SEAT_LABELS) as Seat[]

/** A `?status=` this screen understands: a daemon status, `live`, or `attention`. */
export type StatusValue = SessionStatus | typeof LIVE | typeof ATTENTION

/**
 * A status out of the form the param travels in — which is also the form it is
 * remembered in between visits. Anything the daemon does not define is no
 * filter, the way an unknown `?status=` is on the board.
 */
function parseStatusFilter(value: string | null): StatusValue | null {
  if (value === LIVE) return LIVE
  if (value === ATTENTION) return ATTENTION
  return STATUSES.find((known) => known === value) ?? null
}

/** The same, for a seat: one of the daemon's, or no filter. */
function parseSeatFilter(value: string | null): Seat | null {
  return SEATS.find((known) => known === value) ?? null
}

/** What a `?status=` asks for, or `null` for no filter. */
export function readStatusFilter(params: URLSearchParams): StatusValue | null {
  return parseStatusFilter(params.get(STATUS_PARAM))
}

/** What a `?seat=` asks for, or `null` for no filter. */
export function readSeatFilter(params: URLSearchParams): Seat | null {
  return parseSeatFilter(params.get(SEAT_PARAM))
}

/**
 * The task that `?tree=` or `?task=` narrows the list to, or `null`. Its host is
 * `local` when the param of it is absent.
 *
 * There is no vocabulary to check it against the way a status or a seat is
 * checked — it is an id, and only the daemon knows which ones exist. An id
 * nothing answers for is a list with nothing in it and a chip that clears it,
 * which is a better answer than silently dropping what the URL asked for.
 */
export function readScope(params: URLSearchParams): TaskScope | null {
  const host = params.get(TASK_HOST_PARAM)?.trim() || LOCAL_HOST
  const tree = parseScopeFilter(params.get(TREE_PARAM))
  if (tree) return { id: tree, host, withSubtasks: true }
  const task = parseScopeFilter(params.get(TASK_PARAM))
  return task ? { id: task, host, withSubtasks: false } : null
}

function isScopeParam(param: FilterParam): param is ScopeParam {
  return param === TASK_PARAM || param === TREE_PARAM
}

function parseScopeFilter(value: string | null): string | null {
  const trimmed = value?.trim() ?? ""
  return trimmed.length > 0 ? trimmed : null
}

/**
 * The same params with one filter applied, every other one kept — an open
 * panel survives a change of filter.
 *
 * "All" drops the param rather than spelling a sentinel out: the unfiltered
 * screen is `/sessions`, not `/sessions?status=all`.
 */
export function withFilter(
  params: URLSearchParams,
  param: FilterParam,
  value: string,
  host: Host = LOCAL_HOST,
): URLSearchParams {
  const next = new URLSearchParams(params)
  if (value === ALL || value === "") next.delete(param)
  else next.set(param, value)
  if (isScopeParam(param)) {
    // One of the two at most, with the one host that both share.
    next.delete(param === TASK_PARAM ? TREE_PARAM : TASK_PARAM)
    if (!next.has(param) || host === LOCAL_HOST) next.delete(TASK_HOST_PARAM)
    else next.set(TASK_HOST_PARAM, host)
  }
  return next
}

/** `?status=` as the list's filters. */
export function statusFilters(
  value: StatusValue | null,
): Pick<SessionPageFilters, "status" | "live" | "attention"> {
  if (value === LIVE) return { live: true }
  if (value === ATTENTION) return { attention: true }
  return value ? { status: value } : {}
}

/** What the status trigger says. */
export function statusLabel(value: StatusValue | null): string {
  if (value === LIVE) return "Live"
  if (value === ATTENTION) return "Needs attention"
  return value ? SESSION_STATUS_META[value].label : "All statuses"
}

/** What the seat trigger says. */
export function seatFilterLabel(value: Seat | null): string {
  return value ? SEAT_LABELS[value] : "All seats"
}

/** The selections the screen was last left with, spelled as their params. */
interface RememberedFilters {
  status: string
  seat: string
  task: string
  tree: string
  taskHost: string
}

/**
 * The params the sessions route should be rewritten to when it is entered, or
 * `null` when the URL it was entered with already says everything.
 *
 * The URL stays the source of truth: a param on it — a deep link, a Back step,
 * a filter the user just set — is the answer, and the remembered value is only
 * consulted for the params it carries none of, which is what a sidebar link to
 * bare `/sessions` is. The two are restored independently, so an explicit
 * `?status=` still lets the remembered seat back in. Whatever else the URL
 * carries (an open `?session=` panel) is kept, so restoring a filter never
 * closes a panel.
 *
 * A remembered "all" restores to nothing rather than to a param, and a value
 * the daemon no longer defines is dropped: a filter the user cleared stays
 * cleared, and a stale one is no filter at all.
 */
export function restoreSessionFilters(
  params: URLSearchParams,
  remembered: RememberedFilters,
): URLSearchParams | null {
  let next = params
  if (!params.has(STATUS_PARAM)) {
    const status = parseStatusFilter(remembered.status)
    if (status) next = withFilter(next, STATUS_PARAM, status)
  }
  if (!params.has(SEAT_PARAM)) {
    const seat = parseSeatFilter(remembered.seat)
    if (seat) next = withFilter(next, SEAT_PARAM, seat)
  }
  if (!params.has(TASK_PARAM) && !params.has(TREE_PARAM)) {
    const param = parseScopeFilter(remembered.tree) ? TREE_PARAM : TASK_PARAM
    const id = parseScopeFilter(param === TREE_PARAM ? remembered.tree : remembered.task)
    if (id) next = withFilter(next, param, id, remembered.taskHost || LOCAL_HOST)
  }
  return next === params ? null : next
}
