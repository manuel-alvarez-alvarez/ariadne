/**
 * How a host's load shows (spec 015, "Host load"): the three meters of the
 * Hosts table with the hover card of exact values, the pressure dot, and the
 * lines the host selectors put under a host name. All of it is read from the
 * host row the daemon sends (`stats`, `pressure`, `held`), so `host_updated`
 * repaints it with no read of its own.
 */

import type { HostStatsDto, PressureLevel } from "@/api"
import { HoverCard, HoverCardContent, HoverCardTrigger } from "@/components/ui/hover-card"
import { cn, formatAbsolute } from "@/lib/format"
import {
  diskUsedPercent,
  exactBytes,
  exactNumber,
  formatPercent,
  type HostLoad,
  heldNote,
  LEVEL_FILL,
  LEVEL_LABEL,
  loadSummary,
  worstLevel,
} from "@/lib/host-load"

/** One slim meter: a track, filled to `percent` in the colour of `level`. */
function Meter({
  label,
  percent,
  level,
}: {
  label: string
  percent: number
  level: PressureLevel
}) {
  const filled = Math.min(100, Math.max(0, percent))
  return (
    <span
      role="img"
      aria-label={`${label} ${formatPercent(percent)}, ${LEVEL_LABEL[level]}`}
      data-meter={label}
      data-level={level}
      className="block h-1.5 w-14 overflow-hidden rounded-full bg-muted"
    >
      <span
        className={cn("block h-full rounded-full", LEVEL_FILL[level])}
        style={{ width: `${filled}%` }}
      />
    </span>
  )
}

/** The values of one sample as the daemon measured them, one row each. */
function LoadDetails({ stats }: { stats: HostStatsDto }) {
  const rows: [string, string][] = [
    ["CPU", `${exactNumber(stats.cpu_percent)}%`],
    ["Load per core", `${exactNumber(stats.load_per_core)} (${stats.cores} cores)`],
    [
      "Memory used",
      `${exactNumber(stats.memory_used_percent)}% · ${exactBytes(stats.memory_total_bytes - stats.memory_available_bytes)}`,
    ],
    ["Memory total", exactBytes(stats.memory_total_bytes)],
    ["Swap used", exactBytes(stats.swap_used_bytes)],
    ["Disk free", exactBytes(stats.disk_free_bytes)],
    ["Disk total", exactBytes(stats.disk_total_bytes)],
    ["Sampled", formatAbsolute(stats.sampled_at)],
  ]
  return (
    <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-xs">
      {rows.map(([name, value]) => (
        <div key={name} className="col-span-2 grid grid-cols-subgrid">
          <dt className="text-muted-foreground">{name}</dt>
          <dd className="text-right tabular-nums">{value}</dd>
        </div>
      ))}
    </dl>
  )
}

/**
 * The Load cell of the Hosts table: CPU, Memory and Disk used as three
 * meters, each in the colour of its own level, and the exact values on hover
 * or focus. A host with no stats shows "No data".
 */
export function HostLoadCell({ load }: { load: HostLoad }) {
  const { stats, pressure } = load
  if (!stats) return <span className="text-muted-foreground">No data</span>
  return (
    <HoverCard>
      <HoverCardTrigger
        delay={150}
        closeDelay={100}
        render={<button type="button" aria-label={loadSummary(stats) ?? undefined} />}
        className="flex w-fit flex-col gap-1 rounded-sm py-0.5 focus-visible:ring-[3px] focus-visible:ring-ring/50 focus-visible:outline-none"
      >
        <Meter label="CPU" percent={stats.cpu_percent} level={pressure?.cpu ?? "ok"} />
        <Meter
          label="Memory"
          percent={stats.memory_used_percent}
          level={pressure?.memory ?? "ok"}
        />
        <Meter label="Disk used" percent={diskUsedPercent(stats)} level={pressure?.disk ?? "ok"} />
      </HoverCardTrigger>
      <HoverCardContent align="start" className="w-80">
        <LoadDetails stats={stats} />
      </HoverCardContent>
    </HoverCard>
  )
}

/** One dot in the colour of a host's worst level; nothing for a host with no pressure. */
export function PressureDot({ load, className }: { load: HostLoad; className?: string }) {
  const level = worstLevel(load)
  if (level === null) return null
  return (
    <span
      role="img"
      aria-label={`Load ${LEVEL_LABEL[level]}`}
      data-level={level}
      className={cn("inline-block size-2 shrink-0 rounded-full", LEVEL_FILL[level], className)}
    />
  )
}

/**
 * What a selector says under a host's name: the summary line of its load, and
 * for a held host the note that its new work waits. Nothing for a host with
 * no stats that is not held. In a select's own trigger it is hidden, so the
 * trigger stays one line.
 */
export function HostLoadLines({ load, className }: { load: HostLoad; className?: string }) {
  const summary = loadSummary(load.stats)
  const note = heldNote(load)
  if (!summary && !note) return null
  return (
    <>
      {summary ? (
        <span
          title={summary}
          className={cn(
            "truncate text-xs text-muted-foreground in-data-[slot=select-trigger]:hidden",
            className,
          )}
        >
          {summary}
        </span>
      ) : null}
      {note ? (
        <span
          title={note}
          className={cn(
            "truncate text-xs text-status-danger-fg in-data-[slot=select-trigger]:hidden",
            className,
          )}
        >
          {note}
        </span>
      ) : null}
    </>
  )
}
