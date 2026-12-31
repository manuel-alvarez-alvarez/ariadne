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

/** What the running calls say in row 1: `3 tools · Run the tests`, the newest title last. */
function toolsSaid(tools: number, title: string): string {
  const count = `${tools} ${tools === 1 ? "tool" : "tools"}`
  return title ? `${count} · ${title}` : count
}

/** One fact of the row: whole or not shown, never cut. */
export interface StatusFact {
  key: string
  /** What the fact says, drawn. */
  text: ReactNode
  /** What the fact is, for a screen reader: `Model: Opus 5.5`. */
  name: string
  hint?: string
  /** The colour class of a fact that warns. */
  tone?: string
  /** Where the fact drops when the row is too narrow: the highest first. */
  drop?: number
  /** The fact stands at the right edge of the row. */
  edge?: boolean
  /** What the fact says once the fact `key` has dropped: the share says `ctx 42%` without its bar. */
  without?: { key: string; text: ReactNode }
}

/** The words of the state. */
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
 * Row 1 of the status rows under the input (sessions-terminals-and-logs,
 * "Two status rows"): the state icon,
 * the state word, the title of the running tool and the clock of the running
 * turn, then the facts in the order the caller gives. The row is one line. A
 * row too narrow for it cuts the tool with an ellipsis first, and then drops
 * the facts with a `drop` rank whole, the highest rank first, until the rest
 * fit. The tool of a running turn takes no more than half of the row.
 */
export function StatusRow({
  state,
  turn,
  facts = [],
}: {
  state: StateWord
  /** The running turn: how many calls run, the title of the newest, and its clock. */
  turn?: { tools?: number; tool?: string; seconds?: number }
  facts?: StatusFact[]
}) {
  const tools = turn?.tools ?? 0
  const firstLine = turn?.tool?.split("\n")[0] ?? ""
  const said = toolsSaid(tools, firstLine)
  const look = STATE_LOOKS[state]
  const Icon = look.icon
  const line = useRef<HTMLDivElement>(null)
  const lead = useRef<HTMLDivElement>(null)
  const ghost = useRef<HTMLUListElement>(null)
  const [dropped, setDropped] = useState("")
  const [width, setWidth] = useState(0)

  useLayoutEffect(() => {
    const element = line.current
    if (!element) return
    setWidth(element.clientWidth)
    if (typeof ResizeObserver === "undefined") return
    const observer = new ResizeObserver(() => setWidth(element.clientWidth))
    observer.observe(element)
    return () => observer.disconnect()
  }, [])

  // Each render: the state word, the clock and the facts move the room the facts have.
  useLayoutEffect(() => {
    const widths = [...(ghost.current?.children ?? [])].map(
      (child) => (child as HTMLElement).offsetWidth,
    )
    // The room is the row less what the tool never gives up: the icon, the clock, their gaps and
    // the least of the tool. The width of each is its own, so the sum does not move with the room.
    const parts = [...(lead.current?.children ?? [])] as HTMLElement[]
    const own = (part: HTMLElement) => part.getBoundingClientRect().width
    const fixed =
      parts.reduce(
        (sum, part) =>
          sum +
          (part.hasAttribute("data-tool") ? Math.min(TOOL_MIN_PX, part.scrollWidth) : own(part)),
        0,
      ) +
      LEAD_GAP_PX * Math.max(0, parts.length - 1)
    const room = width - fixed - FACT_GAP_PX
    setDropped(width <= 0 ? "" : fitFacts(facts, widths, room).join(" "))
  })

  const gone = dropped.split(" ")
  const shown = facts.filter((fact) => !gone.includes(fact.key))
  return (
    <section aria-label="Session status" className="relative">
      <div
        ref={line}
        data-row="line"
        className="flex h-4 items-center gap-x-3 overflow-hidden whitespace-nowrap font-mono text-xs leading-4"
      >
        <div
          ref={lead}
          data-row="state"
          className={cn("flex min-w-0 items-center gap-x-1.5", look.tone)}
        >
          <Icon className={cn("size-3 shrink-0", look.spin && "animate-spin")} aria-hidden />
          {state === "running" && tools > 0 ? (
            <Tooltip>
              <TooltipTrigger
                render={
                  <span
                    data-tool
                    className="min-w-0 truncate"
                    style={width > 0 ? { maxWidth: width / 2 } : undefined}
                  />
                }
              >
                running {said}
              </TooltipTrigger>
              <TooltipContent className="break-words">{turn?.tool ?? said}</TooltipContent>
            </Tooltip>
          ) : (
            <span>{state}</span>
          )}
          {turn?.seconds === undefined ? null : (
            <span className="shrink-0 text-muted-foreground">{clock(turn.seconds)}</span>
          )}
        </div>
        {shown.length === 0 ? null : (
          <ul
            aria-label="Session facts"
            data-row="facts"
            className="flex h-4 min-w-0 flex-1 items-center gap-x-3 overflow-hidden whitespace-nowrap text-muted-foreground *:h-4"
          >
            {shown.map((fact) => (
              <li
                key={fact.key}
                aria-label={fact.name}
                title={fact.hint}
                className={cn(fact.tone, fact.edge && "ml-auto")}
              >
                {fact.text}
              </li>
            ))}
          </ul>
        )}
      </div>
      {/* A copy of every fact, unseen, measured at its whole width. */}
      <ul
        ref={ghost}
        aria-hidden
        className="pointer-events-none invisible absolute top-0 left-0 flex w-max items-center gap-x-3 whitespace-nowrap font-mono text-xs leading-4 *:h-4"
      >
        {facts.map((fact) => (
          <li key={fact.key}>{fact.text}</li>
        ))}
      </ul>
    </section>
  )
}

const FACT_GAP_PX = 12
/** The gap of the state group: `gap-x-1.5`. */
const LEAD_GAP_PX = 6
/** The least of the tool that the row keeps before it drops a fact. */
const TOOL_MIN_PX = 64

/** The keys to drop so that the rest fit `room` pixels: the highest rank first, each whole. */
function fitFacts(
  facts: StatusFact[],
  widths: number[],
  room: number,
  gap = FACT_GAP_PX,
): string[] {
  if (widths.length !== facts.length) return []
  const kept = new Set(facts.map((fact) => fact.key))
  const total = () =>
    facts.reduce((sum, fact, at) => (kept.has(fact.key) ? sum + (widths[at] ?? 0) : sum), 0) +
    gap * Math.max(0, kept.size - 1)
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
      <span className="flex min-w-0 items-center gap-1.5 text-status-danger-fg">
        <PlugZapIcon className="size-3 shrink-0" />
        <span className="truncate" title={error ?? undefined}>
          Lost the console, reconnecting…
          {error ? <span className="text-muted-foreground"> ({error})</span> : null}
        </span>
      </span>
    )
  }
  if (status === "connecting") {
    return (
      <span className="flex min-w-0 items-center gap-1.5">
        <Loader2Icon className="size-3 shrink-0 animate-spin" aria-hidden />
        <span className="truncate">Connecting to the session's console…</span>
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

/** The least gap, in CSS pixels, between the two sides of row 2: two columns. */
const SIDE_GAP_PX = 16
/** The gap of the right side of row 2, `gap-x-2`; the left side's ` · ` is in each width. */
const USAGE_GAP_PX = 8

/**
 * Row 2 of the status rows (sessions-terminals-and-logs, "Two status rows"): `left` on the left
 * side, between
 * ` · `, and `right` against the right edge. A row too narrow for its facts
 * drops them whole, the highest `drop` rank first, until the rest fit. A fact
 * with `without` says its other text once that fact has dropped.
 */
export function FactRow({ left, right }: { left: StatusFact[]; right: StatusFact[] }) {
  const line = useRef<HTMLDivElement>(null)
  const ghost = useRef<HTMLUListElement>(null)
  const [width, setWidth] = useState(0)
  const [dropped, setDropped] = useState("")
  const all = [...left, ...right]

  useLayoutEffect(() => {
    const element = line.current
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
    setDropped(width <= 0 ? "" : fitFacts(all, widths, width - SIDE_GAP_PX, USAGE_GAP_PX).join(" "))
  })

  const gone = dropped.split(" ")
  const text = (fact: StatusFact) =>
    fact.without && gone.includes(fact.without.key) ? fact.without.text : fact.text
  const shownLeft = left.filter((fact) => !gone.includes(fact.key))
  const shownRight = right.filter((fact) => !gone.includes(fact.key))
  return (
    <section aria-label="Session details" className="relative">
      <div
        ref={line}
        data-row="details"
        className="flex h-4 items-center overflow-hidden whitespace-nowrap font-mono text-xs leading-4 text-muted-foreground"
      >
        <ul aria-label="Session" className="flex min-w-0 items-center *:h-4">
          {shownLeft.map((fact, at) => (
            <li key={fact.key} aria-label={fact.name} title={fact.hint} className={fact.tone}>
              {at > 0 ? <span aria-hidden>{"\u00a0·\u00a0"}</span> : null}
              {text(fact)}
            </li>
          ))}
        </ul>
        <ul aria-label="Usage" className="ml-auto flex shrink-0 items-center gap-x-2 pl-4 *:h-4">
          {shownRight.map((fact) => (
            <li key={fact.key} aria-label={fact.name} title={fact.hint} className={fact.tone}>
              {text(fact)}
            </li>
          ))}
        </ul>
      </div>
      {/* A copy of every fact, unseen, measured at its widest. */}
      <ul
        ref={ghost}
        aria-hidden
        className="pointer-events-none invisible absolute top-0 left-0 flex w-max items-center whitespace-nowrap font-mono text-xs leading-4 *:h-4"
      >
        {all.map((fact) => (
          <li key={fact.key}>
            {left.indexOf(fact) > 0 ? "\u00a0·\u00a0" : null}
            {fact.without?.text ?? fact.text}
          </li>
        ))}
      </ul>
    </section>
  )
}
