/**
 * The sessions screen's filters: what it is showing, and how to change it.
 *
 * The URL is the source of truth while the user is on the screen — `?status=`,
 * `?seat=`, `?task=` and `?tree=` are what the list reads, what a link can be
 * shared as, and what Back walks. But the sidebar entry is a plain `/sessions`,
 * so leaving the screen and coming back would otherwise drop every selection on
 * the floor. They are therefore mirrored into the persisted settings as they
 * change, and a route entry carrying none of them is rewritten to the
 * remembered ones.
 *
 * The rewrite replaces rather than pushes, for the same reason changing a
 * filter does: a filter is not a place, and Back from the screen should leave
 * it rather than step through the URL it corrected itself from.
 *
 * This is the tasks board's `use-status-filter.ts`, for single-select params
 * instead of one multi-select one. `?task=` and `?tree=` are shown as one chip
 * rather than a dropdown: there is no list of every task worth putting in a
 * menu, and a scope usually arrives as a link from the work itself.
 */

import { useEffect } from "react"
import { useSearchParams } from "react-router-dom"

import type { Host, Seat } from "@/api"
import { useSettingsStore } from "@/stores/settings"

import {
  type FilterParam,
  readScope,
  readSeatFilter,
  readStatusFilter,
  restoreSessionFilters,
  SCOPE_QUERY_PARAMS,
  SEAT_PARAM,
  STATUS_PARAM,
  type StatusValue,
  type TaskScope,
  withFilter,
} from "./filters"

interface SessionFiltersState {
  /** The status the screen is narrowed to, or `null` for every status. */
  status: StatusValue | null
  /** The seat the screen is narrowed to, or `null` for every seat. */
  seat: Seat | null
  /** The task the screen is narrowed to, or `null` for every task. */
  scope: TaskScope | null
  /**
   * Apply a selection: to the URL, and to what the next visit will restore.
   * A task is an id of `host`, `local` when none is given.
   */
  filterBy: (param: FilterParam, value: string, host?: Host) => void
  /**
   * Drop the status and the seat, the task chip, and the other
   * params named with them, in one step — one navigation, so no one of them is
   * put back by the next.
   */
  clearFilters: (also: readonly string[]) => void
}

export function useSessionFilters(): SessionFiltersState {
  const [search, setSearch] = useSearchParams()
  const rememberedStatus = useSettingsStore((state) => state.sessionStatusFilter)
  const rememberedSeat = useSettingsStore((state) => state.sessionSeatFilter)
  const rememberedTask = useSettingsStore((state) => state.sessionTaskFilter)
  const rememberedTree = useSettingsStore((state) => state.sessionTreeFilter)
  const rememberStatus = useSettingsStore((state) => state.setSessionStatusFilter)
  const rememberSeat = useSettingsStore((state) => state.setSessionSeatFilter)
  const rememberTask = useSettingsStore((state) => state.setSessionTaskFilter)
  const rememberTree = useSettingsStore((state) => state.setSessionTreeFilter)
  const rememberedTaskHost = useSettingsStore((state) => state.sessionTaskHost)
  const rememberTaskHost = useSettingsStore((state) => state.setSessionTaskHost)

  // Read the restored params rather than waiting for the effect below to put
  // them in the URL: the list asks the daemon for the right status on its
  // first render, instead of loading the unfiltered one and replacing it.
  const restored = restoreSessionFilters(search, {
    status: rememberedStatus,
    seat: rememberedSeat,
    task: rememberedTask,
    tree: rememberedTree,
    taskHost: rememberedTaskHost,
  })
  const params = restored ?? search
  const status = readStatusFilter(params)
  const seat = readSeatFilter(params)
  const scope = readScope(params)
  const restoreTo = restored?.toString() ?? null

  useEffect(() => {
    if (restoreTo !== null) setSearch(restoreTo, { replace: true })
  }, [restoreTo, setSearch])

  // Covers the selections that arrive through the URL rather than through
  // `filterBy`: a deep link, a Back step. What the screen is showing is what
  // it will show next time, however it got there — and a param the daemon no
  // longer defines is remembered as the no filter it already reads as.
  useEffect(() => {
    rememberStatus(status ?? "")
  }, [status, rememberStatus])

  useEffect(() => {
    rememberSeat(seat ?? "")
  }, [seat, rememberSeat])

  const task = scope && !scope.withSubtasks ? scope.id : ""
  const tree = scope?.withSubtasks ? scope.id : ""
  const taskHost = scope?.host ?? ""
  useEffect(() => {
    rememberTask(task)
    rememberTree(tree)
    rememberTaskHost(taskHost)
  }, [task, tree, taskHost, rememberTask, rememberTree, rememberTaskHost])

  function filterBy(param: FilterParam, value: string, host?: Host) {
    const next = withFilter(search, param, value, host)
    // Remembered first, and synchronously: the render this navigation causes
    // asks `restoreSessionFilters` what to do, and a cleared filter would be
    // put straight back if the store still held the old one.
    if (param === STATUS_PARAM) rememberStatus(next.get(param) ?? "")
    else if (param === SEAT_PARAM) rememberSeat(next.get(param) ?? "")
    else {
      const scope = readScope(next)
      rememberTask(scope && !scope.withSubtasks ? scope.id : "")
      rememberTree(scope?.withSubtasks ? scope.id : "")
      rememberTaskHost(scope?.host ?? "")
    }
    setSearch(next, { replace: true })
  }

  function clearFilters(also: readonly string[]) {
    const next = new URLSearchParams(search)
    for (const param of [STATUS_PARAM, SEAT_PARAM, ...SCOPE_QUERY_PARAMS, ...also]) {
      next.delete(param)
    }
    rememberStatus("")
    rememberSeat("")
    rememberTask("")
    rememberTree("")
    rememberTaskHost("")
    setSearch(next, { replace: true })
  }

  return { status, seat, scope, filterBy, clearFilters }
}
