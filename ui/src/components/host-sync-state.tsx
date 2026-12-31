/**
 * The state line of one host (desktop-app, "State line of a host in the picker"): one phrase in
 * plain words,
 * such as `In sync · 2 min ago` or `Sync failed · 3 problems · next retry in
 * 40 s`, with one colour and one icon for each state, so no state depends on
 * its colour alone. The host picker's drop down shows it under each host's
 * name. The Hosts table shows the same state as a pill (`HostSyncPill`): its
 * word alone, with the time, the counts and the countdown in its hint.
 *
 * Healthy states are calm: a coloured icon beside muted words. A state that
 * needs the user draws its words in its own colour too. The line reads the
 * host row alone (`sync`, its reach), so `host_updated` repaints it, and a
 * clock of its own keeps its relative time and its retry countdown current.
 */

import {
  CircleCheckIcon,
  CircleXIcon,
  DatabaseIcon,
  HourglassIcon,
  LoaderCircleIcon,
  type LucideIcon,
  RotateCcwIcon,
  TriangleAlertIcon,
  UnplugIcon,
} from "lucide-react"
import { useEffect, useState } from "react"

import { type HostView, LOCAL_HOST } from "@/api"
import { FactPill } from "@/components/fact-pill"
import { cn, plural } from "@/lib/format"

/** Every state the line can say. */
type SyncStateKind =
  | "source"
  | "in_sync"
  | "warnings"
  | "syncing"
  | "restart"
  | "waiting"
  | "unreachable"
  | "failed"

/** The colour of a state. */
export type SyncTone = "muted" | "done" | "active" | "warn" | "danger"

const STATE_META: Record<SyncStateKind, { tone: SyncTone; icon: LucideIcon }> = {
  source: { tone: "muted", icon: DatabaseIcon },
  in_sync: { tone: "done", icon: CircleCheckIcon },
  warnings: { tone: "warn", icon: TriangleAlertIcon },
  syncing: { tone: "active", icon: LoaderCircleIcon },
  restart: { tone: "warn", icon: RotateCcwIcon },
  waiting: { tone: "warn", icon: HourglassIcon },
  unreachable: { tone: "danger", icon: UnplugIcon },
  failed: { tone: "danger", icon: CircleXIcon },
}

/** The icon's colour, and the words' colour, of each tone. */
const TONE_CLASS: Record<SyncTone, { icon: string; text: string }> = {
  muted: { icon: "text-muted-foreground", text: "text-muted-foreground" },
  done: { icon: "text-status-done", text: "text-muted-foreground" },
  active: { icon: "text-status-active", text: "text-muted-foreground" },
  warn: { icon: "text-status-warn", text: "text-status-warn-fg" },
  danger: { icon: "text-status-danger", text: "text-status-danger-fg" },
}

/**
 * What a host's state is. `local` is where the settings come from, and has no
 * sync of its own. A failed sync wins over everything else; then a host the
 * app cannot reach waits for it with work pending, or is not reachable.
 */
function stateOf(host: HostView): SyncStateKind {
  const { sync } = host
  if (host.name === LOCAL_HOST) return "source"
  if (sync.state === "failed") return "failed"
  if (host.url === null) return sync.state === "in_sync" ? "unreachable" : "waiting"
  if (sync.state === "pending_restart") return "restart"
  if (sync.state === "pending") return "syncing"
  return warningsOf(host) > 0 ? "warnings" : "in_sync"
}

function warningsOf(host: HostView): number {
  return (host.sync.problems ?? []).filter((problem) => problem.kind === "warning").length
}

function failuresOf(host: HostView): number {
  return (host.sync.problems ?? []).filter((problem) => problem.kind === "failure").length
}

/** A span of whole seconds in the line's short form: `40 s`, `3 min`, `2 h`, `5 d`. */
function span(seconds: number): string {
  if (seconds < 60) return `${seconds} s`
  const minutes = Math.floor(seconds / 60)
  if (minutes < 60) return `${minutes} min`
  const hours = Math.floor(minutes / 60)
  if (hours < 24) return `${hours} h`
  return `${Math.floor(hours / 24)} d`
}

/** How long ago `at` was: `just now`, `2 min ago`, `3 h ago`. */
export function ago(at: string, now: number): string {
  const seconds = Math.floor((now - Date.parse(at)) / 1000)
  if (Number.isNaN(seconds)) return at
  return seconds < 60 ? "just now" : `${span(seconds)} ago`
}

/** When a failed sync runs again: `next retry in 40 s`, or null with no retry ahead. */
function retryLabel(host: HostView, now: number): string | null {
  if (stateOf(host) !== "failed" || !host.sync.next_retry_at) return null
  const wait = Math.ceil((Date.parse(host.sync.next_retry_at) - now) / 1000)
  if (Number.isNaN(wait)) return null
  return wait > 0 ? `next retry in ${span(wait)}` : "retrying now"
}

/** The words of a host's state line at `now`. */
function syncStateLabel(host: HostView, now: number): string {
  const { sync } = host
  switch (stateOf(host)) {
    case "source":
      return "Source of settings"
    case "in_sync":
      return sync.last_in_sync_at ? `In sync · ${ago(sync.last_in_sync_at, now)}` : "In sync"
    case "warnings":
      return `In sync · ${plural(warningsOf(host), "warning")}`
    case "syncing":
      return "Syncing…"
    case "restart":
      return "Restart pending"
    case "waiting":
      return "Waiting for host"
    case "unreachable":
      return "Not reachable"
    case "failed": {
      const parts = ["Sync failed"]
      const failures = failuresOf(host)
      if (failures > 0) parts.push(plural(failures, "problem"))
      const retry = retryLabel(host, now)
      if (retry) parts.push(retry)
      return parts.join(" · ")
    }
  }
}

/** The time now, read again every `period` milliseconds while the caller is mounted. */
export function useClock(period: number): number {
  const [now, setNow] = useState(Date.now)
  useEffect(() => {
    setNow(Date.now())
    const timer = setInterval(() => setNow(Date.now()), period)
    return () => clearInterval(timer)
  }, [period])
  return now
}

/** A countdown moves each second; a relative time is coarse. */
const COUNTDOWN_MS = 1_000
const RELATIVE_MS = 15_000

/** The time now, as often as the words of `host` move. */
function useSyncClock(host: HostView): number {
  const counting = stateOf(host) === "failed" && Boolean(host.sync.next_retry_at)
  return useClock(counting ? COUNTDOWN_MS : RELATIVE_MS)
}

/** One host's state line: its icon and its words, in the colour of its state. */
export function HostSyncState({ host, className }: { host: HostView; className?: string }) {
  const state = stateOf(host)
  const now = useSyncClock(host)
  const { tone, icon: Icon } = STATE_META[state]
  return (
    <span
      data-sync-state={state}
      data-tone={tone}
      className={cn("flex min-w-0 items-center gap-1.5 text-xs", TONE_CLASS[tone].text, className)}
    >
      <Icon
        aria-hidden
        className={cn(
          "size-3.5 shrink-0",
          TONE_CLASS[tone].icon,
          state === "syncing" && "motion-safe:animate-spin",
        )}
      />
      <span className="min-w-0 break-words">{syncStateLabel(host, now)}</span>
    </span>
  )
}

/** The icon of a host's state alone, named for a screen reader: for a trigger with no room for words. */
export function HostSyncIcon({ host }: { host: HostView }) {
  const state = stateOf(host)
  const now = useClock(RELATIVE_MS)
  const { tone, icon: Icon } = STATE_META[state]
  const label = syncStateLabel(host, now)
  return (
    <span role="img" aria-label={label} title={label} data-tone={tone} className="flex">
      <Icon aria-hidden className={cn("size-3.5", TONE_CLASS[tone].icon)} />
    </span>
  )
}

/** The state as one word or phrase, with no time and no count. */
const STATE_WORD: Record<SyncStateKind, string> = {
  source: "Source of settings",
  in_sync: "In sync",
  warnings: "Warnings",
  syncing: "Syncing",
  restart: "Restart pending",
  waiting: "Waiting for host",
  unreachable: "Not reachable",
  failed: "Sync failed",
}

/** The tint of a pill in each tone. */
const TONE_PILL: Record<SyncTone, string> = {
  muted: "bg-muted text-foreground/75",
  done: "bg-status-done-soft text-status-done-fg",
  active: "bg-status-active-soft text-status-active-fg",
  warn: "bg-status-warn-soft text-status-warn-fg",
  danger: "bg-status-danger-soft text-status-danger-fg",
}

/** One host's sync state as a pill: the state word alone, and the rest in its hint. */
export function HostSyncPill({ host }: { host: HostView }) {
  const state = stateOf(host)
  const { tone, icon } = STATE_META[state]
  return (
    <FactPill
      fact="Sync"
      mark={{ label: STATE_WORD[state], icon, tone: TONE_PILL[tone] }}
      explanation={<SyncDetails host={host} />}
    />
  )
}

/** The hint of the pill. It mounts with the open hint, so its clock runs only then. */
function SyncDetails({ host }: { host: HostView }) {
  const now = useSyncClock(host)
  const last = host.sync.last_in_sync_at
  const failures = failuresOf(host)
  const warnings = warningsOf(host)
  const retry = retryLabel(host, now)
  return (
    <>
      <span>{last ? `Last in sync ${ago(last, now)}` : "Never in sync"}</span>
      {failures > 0 ? <span>{plural(failures, "problem")}</span> : null}
      {warnings > 0 ? <span>{plural(warnings, "warning")}</span> : null}
      {retry ? (
        <span className="tabular-nums">{`${retry.charAt(0).toUpperCase()}${retry.slice(1)}`}</span>
      ) : null}
    </>
  )
}
