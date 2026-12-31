/**
 * The plans of the agent in the turn console (trajectory, "Plan of a lane").
 *
 * While a plan has an open entry, one plan line shows above the input (sessions-terminals-and-logs,
 * "Plan line above the input"): the count of the done entries, and the current entry. The line
 * is a disclosure that opens to the checklist: `☑` done, `◐` in progress,
 * `☐` to do. A checklist taller than its room scrolls inside it. A plan with
 * every entry done shows in the turn that last changed it, as the same line,
 * closed.
 *
 * A `markdown` plan with text shows as the same line, and opens to its text
 * as a Markdown block, rendered as a message is. The block has no scroll box
 * of its own: it is cut at the height the plan line may take (desktop-app,
 * "Height of the open plan checklist"). It never closes, so it stays
 * above the input until it is removed or replaced. A removed plan shows
 * nowhere, and nor does a plan with no entries and no text.
 */

import { ChevronDownIcon, ChevronRightIcon, ListChecksIcon } from "lucide-react"

import { useLayoutEffect, useRef, useState } from "react"

import type { TrajectorySnapshotDto } from "@/api"
import { Markdown } from "@/components/markdown"
import { cn } from "@/lib/format"

export type Plan = TrajectorySnapshotDto["plans"][number]
type Entry = Plan["entries"][number]

function isDone(entry: Entry): boolean {
  return entry.status === "completed"
}

/** Whether the console shows a plan at all: not removed, and with entries or text. */
function hasContent(plan: Plan): boolean {
  if (plan.removed) return false
  return plan.variant === "markdown" ? (plan.markdown ?? "").trim() !== "" : plan.entries.length > 0
}

/** Whether a plan is still open: a markdown plan always is, an entries plan while an entry is not done. */
function isOpen(plan: Plan): boolean {
  return plan.variant === "markdown" || !plan.entries.every(isDone)
}

/** The first line of a markdown plan with words, without its heading, quote and list marks. */
function planTitle(plan: Plan): string {
  const line = (plan.markdown ?? "")
    .split("\n")
    .map((row) => row.replace(/^[#>*+\-\s]+/, "").trimEnd())
    .find((row) => row !== "")
  return line ?? ""
}

/** The plan above the input: the newest one that is open. */
export function openPlan(plans: readonly Plan[]): Plan | undefined {
  return plans
    .filter((plan) => hasContent(plan) && isOpen(plan))
    .sort((a, b) => (a.updated_at < b.updated_at ? -1 : a.updated_at > b.updated_at ? 1 : 0))
    .at(-1)
}

/** The finished plans, by the turn that last changed each. */
export function finishedPlans(plans: readonly Plan[]): Map<string, Plan[]> {
  const byTurn = new Map<string, Plan[]>()
  for (const plan of plans) {
    if (!hasContent(plan) || isOpen(plan) || !plan.turn_id) continue
    byTurn.set(plan.turn_id, [...(byTurn.get(plan.turn_id) ?? []), plan])
  }
  return byTurn
}

/** The fold id of a plan's checklist, beside the turn ids in the console's folds. */
export function planFoldId(plan: Plan): string {
  return `plan:${plan.plan_id}`
}

/** The entry the agent works on now: the first in progress, else the first not done. */
function currentEntry(plan: Plan): Entry | undefined {
  return (
    plan.entries.find((entry) => entry.status === "in_progress") ??
    plan.entries.find((entry) => !isDone(entry))
  )
}

const MARKS: Record<string, { mark: string; tone: string }> = {
  completed: { mark: "☑", tone: "text-status-done-fg" },
  in_progress: { mark: "◐", tone: "text-status-active-fg" },
}

/** One plan as a line, `Plan 2/5 · <current entry>`, that opens to its checklist. */
export function PlanLine({
  plan,
  open,
  onToggle,
  className,
  windowed = false,
}: {
  plan: Plan
  open: boolean
  onToggle: () => void
  className?: string
  /**
   * The plan line above the input: its checklist takes no more than half of
   * the height its parent has, and shows a window of its entries there.
   */
  windowed?: boolean
}) {
  const markdown = plan.variant === "markdown"
  const done = plan.entries.filter(isDone).length
  const current = currentEntry(plan)
  const title = markdown ? planTitle(plan) : ""
  const label = markdown ? "Plan" : `Plan ${done}/${plan.entries.length}`
  const Chevron = open ? ChevronDownIcon : ChevronRightIcon
  const root = useRef<HTMLElement>(null)
  const [free, setFree] = useState(0)
  useLayoutEffect(() => {
    const parent = root.current?.parentElement
    if (!windowed || !open || !parent || typeof ResizeObserver === "undefined") return
    const observer = new ResizeObserver(() => setFree(parent.clientHeight))
    observer.observe(parent)
    setFree(parent.clientHeight)
    return () => observer.disconnect()
  }, [windowed, open])
  const rows = windowed && free > 0 ? Math.floor((free / 2 - HEAD_PX) / ROW_PX) : undefined
  const at = current ? plan.entries.indexOf(current) : 0
  // Where no row of the checklist fits under the line, the open checklist
  // takes the row of the line: its toggle, one entry and its counts.
  if (!markdown && open && rows !== undefined && rows < 1)
    return (
      <section
        ref={root}
        aria-label="Plan"
        data-plan-id={plan.plan_id}
        data-item={planFoldId(plan)}
        className={cn("flex min-h-0 flex-col font-mono text-xs", className)}
      >
        <div className="flex min-h-7 min-w-0 items-center gap-1.5">
          <button
            type="button"
            aria-expanded={open}
            onClick={onToggle}
            className="flex min-h-7 shrink-0 cursor-pointer items-center gap-1.5 rounded-md px-2 py-1.5 text-left text-muted-foreground outline-none hover:bg-muted/60 hover:text-foreground focus-visible:ring-3 focus-visible:ring-ring/50"
          >
            <Chevron aria-hidden className="size-3.5 shrink-0" />
            <ListChecksIcon aria-hidden className="size-3.5 shrink-0" />
            <span className="shrink-0 text-primary">{label}</span>
          </button>
          <Checklist entries={plan.entries} current={at} rows={1} tight />
        </div>
      </section>
    )
  return (
    <section
      ref={root}
      aria-label="Plan"
      data-plan-id={plan.plan_id}
      data-item={planFoldId(plan)}
      className={cn("flex min-h-0 flex-col font-mono text-xs", className)}
    >
      <button
        type="button"
        aria-expanded={open}
        onClick={onToggle}
        className="flex w-full min-w-0 min-h-7 shrink-0 cursor-pointer items-center gap-1.5 rounded-md px-2 py-1.5 text-left text-muted-foreground outline-none hover:bg-muted/60 hover:text-foreground focus-visible:ring-3 focus-visible:ring-ring/50"
      >
        <Chevron aria-hidden className="size-3.5 shrink-0" />
        <ListChecksIcon aria-hidden className="size-3.5 shrink-0" />
        <span className="shrink-0 text-primary">{label}</span>
        {markdown ? (
          <>
            <span aria-hidden>·</span>
            <span title={title} className="min-w-0 truncate text-foreground">
              {title}
            </span>
          </>
        ) : current ? (
          <>
            <span aria-hidden>·</span>
            <span title={current.content} className="min-w-0 truncate text-foreground">
              {current.content}
            </span>
          </>
        ) : (
          <>
            <span aria-hidden>·</span>
            <span>done</span>
          </>
        )}
      </button>
      {open ? (
        markdown ? (
          <div className="min-h-0 flex-1 overflow-hidden py-1 pl-6 font-sans">
            <Markdown className="max-w-[100ch]">{plan.markdown ?? ""}</Markdown>
          </div>
        ) : (
          <Checklist entries={plan.entries} current={at} rows={rows} />
        )
      ) : null}
    </section>
  )
}

/**
 * The height, in CSS pixels, of what the plan line takes besides the rows of
 * its checklist: its border, its padding, its line and the padding of the
 * checklist. Each row of a windowed checklist is `ROW_PX` high.
 */
const HEAD_PX = 41
const ROW_PX = 20

/** The most entries one notch of the wheel moves the window. */
const WHEEL_ROWS = 3

/**
 * The entries of a plan. Where `rows` says how many rows fit (the plan line
 * above the input), each entry takes one row, cut with its whole text on
 * hover. A checklist longer than its rows shows a window of its entries and
 * one row with the count above and the count below it; where only one row
 * fits, the counts sit in the row of the entry, and where none fits under the
 * plan line, that row is the plan line's own. A click on a count or the
 * wheel moves the window, so each entry can show with no scroll box of its
 * own (sessions-terminals-and-logs, "Plan line above the input"). In a turn, with no `rows`, each
 * entry shows whole.
 */
function Checklist({
  entries,
  current,
  rows,
  tight = false,
}: {
  entries: Plan["entries"]
  current: number
  rows?: number
  /** The checklist shares the row of the plan line. */
  tight?: boolean
}) {
  const total = entries.length
  const numbered = entries.map((entry, index) => ({ entry, index }))
  const windowed = rows !== undefined
  const all = !windowed || total <= rows
  const inline = !all && (rows ?? 0) < 2
  const size = all ? total : inline ? 1 : (rows ?? 2) - 1
  const [offset, setOffset] = useState<number | null>(null)
  const start = Math.min(Math.max(0, offset ?? current - 1), Math.max(0, total - size))
  const move = (by: number) => setOffset(Math.min(Math.max(0, start + by), total - size))
  const above = all ? 0 : start
  const below = all ? 0 : total - start - size
  const count = "shrink-0 cursor-pointer text-muted-foreground hover:text-foreground"
  const up =
    above > 0 ? (
      <button type="button" className={count} onClick={() => move(-size)}>
        ↑ {above} more
      </button>
    ) : null
  const down =
    below > 0 ? (
      <button type="button" className={count} onClick={() => move(size)}>
        ↓ {below} more
      </button>
    ) : null
  return (
    <div
      className={cn("min-h-0 overflow-hidden", tight ? "min-w-0 flex-1" : "py-1 pl-6")}
      onWheel={(event) => {
        if (all || event.deltaY === 0) return
        move(Math.sign(event.deltaY) * Math.min(WHEEL_ROWS, size))
      }}
    >
      <ul aria-label="Plan entries" className={cn(!windowed && "space-y-0.5")}>
        {numbered.slice(start, start + size).map(({ entry, index }) => {
          const look = MARKS[entry.status] ?? { mark: "☐", tone: "text-muted-foreground" }
          return (
            // Entries have no id of their own: a plan is replaced whole, and
            // the place of an entry names it.
            <li
              key={index}
              data-status={entry.status}
              className={cn("flex min-w-0 gap-2", windowed && "h-5 items-center")}
            >
              <span aria-hidden className={cn("shrink-0", look.tone)}>
                {look.mark}
              </span>
              <span
                title={windowed ? entry.content : undefined}
                className={cn(
                  "min-w-0",
                  windowed ? "flex-1 truncate" : "break-words",
                  isDone(entry) && "line-through",
                )}
              >
                {entry.content}
              </span>
              {inline ? (
                <span className="flex shrink-0 gap-2">
                  {up}
                  {down}
                </span>
              ) : null}
            </li>
          )
        })}
      </ul>
      {!all && !inline ? (
        <div className="flex h-5 items-center justify-between gap-2">
          {up ?? <span />}
          {down}
        </div>
      ) : null}
    </div>
  )
}
