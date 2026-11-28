import type { LucideIcon } from "lucide-react"
import {
  CircleDashedIcon,
  CircleHelpIcon,
  CircleSlashIcon,
  CircleXIcon,
  Loader2Icon,
  PencilIcon,
  PlugZapIcon,
  RotateCcwIcon,
} from "lucide-react"
import { type ReactNode, useLayoutEffect, useRef, useState } from "react"

import { IconButton } from "@/components/icon-button"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { cn } from "@/lib/format"

import type { ConsoleStreamStatus } from "../trajectory/trajectory-stream"
import type { FailedSend } from "./console-view-state"

/** Where the load of older events stands; `start` is the session's first event shown. */
export type History = { state: "idle" | "loading" | "start" } | { state: "error"; message: string }

export function FailedMessage({
  one,
  onRetry,
  onEdit,
}: {
  one: FailedSend
  onRetry: () => void
  onEdit: () => void
}) {
  return (
    <div
      role="alert"
      data-block="failed"
      className="space-y-1.5 rounded-md border border-status-danger/40 bg-status-danger-soft/40 px-3 py-2 text-xs"
    >
      <p className="text-status-danger-fg">{one.message}</p>
      <p className="whitespace-pre-wrap break-words text-sm">{one.text}</p>
      <div className="flex gap-1.5">
        <IconButton size="icon-xs" icon={<RotateCcwIcon />} label="Retry" onClick={onRetry} />
        <IconButton size="icon-xs" icon={<PencilIcon />} label="Edit" onClick={onEdit} />
      </div>
    </div>
  )
}

export function HistoryLine({ history, onRetry }: { history: History; onRetry: () => void }) {
  if (history.state === "loading") {
    return (
      <div
        role="status"
        className="flex items-center gap-1.5 border-b px-3 py-1 font-mono text-xs text-muted-foreground"
      >
        <Loader2Icon className="size-3 animate-spin" aria-hidden />
        Loading older events…
      </div>
    )
  }
  if (history.state === "error") {
    return (
      <div
        role="alert"
        className="flex items-center gap-2 border-b px-3 py-1 font-mono text-xs text-status-danger-fg"
      >
        Could not load older events: {history.message}
        <IconButton size="icon-xs" icon={<RotateCcwIcon />} label="Retry" onClick={onRetry} />
      </div>
    )
  }
  return null
}

export function elapsedSeconds(since: string | undefined, now: number): number | undefined {
  if (since === undefined) return undefined
  const started = Date.parse(since)
  return Number.isNaN(started) ? undefined : Math.max(0, Math.floor((now - started) / 1000))
}

/** `12s`, or `1m 04s` past a minute: the CLI's turn clock. */
function clock(seconds: number): string {
  if (seconds < 60) return `${seconds}s`
  return `${Math.floor(seconds / 60)}m ${String(seconds % 60).padStart(2, "0")}s`
}

/** One fact of the second row: whole or not shown, never cut. */
export interface StatusFact {
  key: string
  /** What the fact says, drawn. */
  text: ReactNode
  /** What the fact is, for a screen reader: `Model: Opus 5.5`. */
  name: string
  hint?: string
  /** The colour class of a fact that warns. */
  tone?: string
  /** Where the fact drops when the row is too narrow: the highest first. None never drops. */
  drop?: number
}

/** The words of the first row. */
export type StateWord =
  | "starting"
  | "idle"
  | "thinking"
  | "running"
  | "waiting for you"
  | "failed"
  | "ended"

const STATE_LOOKS: Record<StateWord, { icon: LucideIcon; tone: string; spin?: boolean }> = {
  starting: { icon: Loader2Icon, tone: "text-muted-foreground", spin: true },
  idle: { icon: CircleDashedIcon, tone: "text-muted-foreground" },
  thinking: { icon: Loader2Icon, tone: "text-muted-foreground", spin: true },
  running: { icon: Loader2Icon, tone: "text-muted-foreground", spin: true },
  "waiting for you": { icon: CircleHelpIcon, tone: "text-status-warn" },
  failed: { icon: CircleXIcon, tone: "text-status-danger-fg" },
  ended: { icon: CircleSlashIcon, tone: "text-muted-foreground" },
}

/**
 * The two status rows under the composer. The first is the state icon, the
 * state word and the clock of the running turn. The second is the session's
 * facts, in the order the caller gives. Each row is one line: the second
 * wraps inside a clip of exactly one line. A row too narrow for its facts
 * drops the ones with a `drop` rank whole, the highest rank first, until the
 * rest fit; the clip is only the backstop for facts that never drop. The tool of a running
 * turn is cut with an ellipsis at half of the first row.
 */
export function StatusRow({
  state,
  turn,
  facts = [],
}: {
  state: StateWord
  /** The running turn: the title of its tool, and its clock. */
  turn?: { tool?: string; seconds?: number }
  facts?: StatusFact[]
}) {
  const firstLine = turn?.tool?.split("\n")[0] ?? ""
  const look = STATE_LOOKS[state]
  const Icon = look.icon
  return (
    <section aria-label="Session status" className="border-t px-3 py-1">
      <div
        data-row="state"
        className={cn(
          "flex h-4 items-center gap-x-1.5 overflow-hidden whitespace-nowrap font-mono text-xs leading-4",
          look.tone,
        )}
      >
        <Icon className={cn("size-3 shrink-0", look.spin && "animate-spin")} aria-hidden />
        {state === "running" && turn?.tool !== undefined ? (
          <Tooltip>
            <TooltipTrigger render={<span className="max-w-[50%] min-w-0 truncate" />}>
              running {firstLine}
            </TooltipTrigger>
            <TooltipContent className="break-words">{turn.tool}</TooltipContent>
          </Tooltip>
        ) : (
          <span>{state}</span>
        )}
        {turn?.seconds === undefined ? null : (
          <span className="shrink-0 text-muted-foreground">{clock(turn.seconds)}</span>
        )}
      </div>
      <Facts facts={facts} />
    </section>
  )
}

const FACT_GAP_PX = 12

/**
 * The facts of the second row. A copy of every fact, unseen, is measured at
 * its whole width; the row then shows the facts that fit its own width, and
 * drops the others whole in rank order. Where the row has no layout yet, all
 * show.
 */
function Facts({ facts }: { facts: StatusFact[] }) {
  const list = useRef<HTMLUListElement>(null)
  const ghost = useRef<HTMLUListElement>(null)
  const [dropped, setDropped] = useState("")
  const [width, setWidth] = useState(0)

  useLayoutEffect(() => {
    const element = list.current
    if (!element) return
    setWidth(element.clientWidth)
    if (typeof ResizeObserver === "undefined") return
    const observer = new ResizeObserver(() => setWidth(element.clientWidth))
    observer.observe(element)
    return () => observer.disconnect()
  }, [])

  useLayoutEffect(() => {
    const widths = [...(ghost.current?.children ?? [])].map(
      (child) => (child as HTMLElement).offsetWidth,
    )
    setDropped(fitFacts(facts, widths, width).join(" "))
  }, [facts, width])

  const gone = dropped.split(" ")
  return (
    <div className="relative h-4 overflow-hidden">
      <ul
        ref={list}
        aria-label="Session facts"
        data-row="facts"
        className="flex h-4 flex-wrap items-center gap-x-3 overflow-hidden whitespace-nowrap font-mono text-xs leading-4 text-muted-foreground *:h-4"
      >
        {facts
          .filter((fact) => !gone.includes(fact.key))
          .map((fact) => (
            <li key={fact.key} aria-label={fact.name} title={fact.hint} className={fact.tone}>
              {fact.text}
            </li>
          ))}
      </ul>
      <ul
        ref={ghost}
        aria-hidden
        className="pointer-events-none invisible absolute top-0 left-0 flex w-max items-center gap-x-3 whitespace-nowrap font-mono text-xs leading-4 *:h-4"
      >
        {facts.map((fact) => (
          <li key={fact.key}>{fact.text}</li>
        ))}
      </ul>
    </div>
  )
}

/** The keys to drop so that the rest fit `room` pixels: the highest rank first, never a fact with no rank. */
function fitFacts(facts: StatusFact[], widths: number[], room: number): string[] {
  if (room <= 0 || widths.length !== facts.length) return []
  const kept = new Set(facts.map((fact) => fact.key))
  const total = () =>
    facts.reduce((sum, fact, at) => (kept.has(fact.key) ? sum + (widths[at] ?? 0) : sum), 0) +
    FACT_GAP_PX * Math.max(0, kept.size - 1)
  const order = facts
    .filter((fact) => fact.drop !== undefined)
    .sort((a, b) => (b.drop ?? 0) - (a.drop ?? 0))
  const dropped: string[] = []
  for (const fact of order) {
    if (total() <= room) break
    kept.delete(fact.key)
    dropped.push(fact.key)
  }
  return dropped
}

export function StreamStatusLine({
  status,
  error,
}: {
  status: ConsoleStreamStatus
  error: string | null
}) {
  if (status === "reconnecting") {
    return (
      <span className="flex items-center gap-1.5 text-status-danger-fg">
        <PlugZapIcon className="size-3" />
        Lost the console, reconnecting…
        {error ? <span className="text-muted-foreground">({error})</span> : null}
      </span>
    )
  }
  if (status === "connecting") {
    return (
      <span className="flex items-center gap-1.5">
        <Loader2Icon className="size-3 animate-spin" aria-hidden />
        Connecting to the session's console…
      </span>
    )
  }
  return (
    <span className="flex items-center gap-1.5">
      <span className="size-1.5 shrink-0 animate-pulse rounded-full bg-status-done" aria-hidden />
      Live
    </span>
  )
}
