/**
 * How a host's load shows (desktop-app, "Meters of the Load column"): the three meters of the
 * Hosts table with the hover card of exact values, the pressure dot, and the
 * lines the host selectors put under a host name. All of it is read from the
 * host row the daemon sends (`stats`, `pressure`, `held`), so `host_updated`
 * repaints it with no read of its own.
 */

import type { HostStatsDto, PressureLevel } from "@/api"
import { Badge } from "@/components/ui/badge"
import { HoverCard, HoverCardContent, HoverCardTrigger } from "@/components/ui/hover-card"
import { cn, formatAbsolute } from "@/lib/format"
import {
  diskUsedPercent,
  exactBytes,
  formatPercent,
  type HostLoad,
  heldNote,
  LEVEL_FILL,
  LEVEL_LABEL,
  type LoadMetric,
  loadSummary,
  meterFill,
  oneDecimal,
  worstLevel,
} from "@/lib/host-load"

/**
 * One labelled meter: the metric's short name, then a track filled to
 * `percent` in the metric's own colour, or amber or red once `level` warns or
 * holds.
 */
function Meter({
  metric,
  label,
  short,
  percent,
  level,
}: {
  metric: LoadMetric
  label: string
  short: string
  percent: number
  level: PressureLevel
}) {
  const filled = Math.min(100, Math.max(0, percent))
  return (
    <span className="col-span-2 grid grid-cols-subgrid items-center">
      <span aria-hidden="true" className="text-[0.625rem] leading-none text-muted-foreground">
        {short}
      </span>
      <span
        role="img"
        aria-label={`${label} ${formatPercent(percent)}, ${LEVEL_LABEL[level]}`}
        data-meter={label}
        data-level={level}
        className="block h-1.5 w-14 overflow-hidden rounded-full bg-muted"
      >
        <span
          className={cn("block h-full rounded-full", meterFill(metric, level))}
          style={{ width: `${filled}%` }}
        />
      </span>
    </span>
  )
}

/** The values of one sample, one row each, every number to at most one decimal. */
function LoadDetails({ stats }: { stats: HostStatsDto }) {
  const rows: [string, string][] = [
    ["CPU", `${oneDecimal(stats.cpu_percent)}%`],
    ["Load per core", `${oneDecimal(stats.load_per_core)} (${stats.cores} cores)`],
    [
      "Memory used",
      `${oneDecimal(stats.memory_used_percent)}% · ${exactBytes(stats.memory_total_bytes - stats.memory_available_bytes)}`,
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
 * labelled meters, each in its own colour until its level warns or holds, and
 * the values on hover or focus. A host with no stats shows "No data".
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
        className="grid w-fit grid-cols-[auto_auto] gap-x-1.5 gap-y-1 rounded-sm py-0.5 focus-visible:ring-[3px] focus-visible:ring-ring/50 focus-visible:outline-none"
      >
        <Meter
          metric="cpu"
          label="CPU"
          short="CPU"
          percent={stats.cpu_percent}
          level={pressure?.cpu ?? "ok"}
        />
        <Meter
          metric="memory"
          label="Memory"
          short="Mem"
          percent={stats.memory_used_percent}
          level={pressure?.memory ?? "ok"}
        />
        <Meter
          metric="disk"
          label="Disk used"
          short="Disk"
          percent={diskUsedPercent(stats)}
          level={pressure?.disk ?? "ok"}
        />
      </HoverCardTrigger>
      <HoverCardContent align="start" className="w-80">
        <LoadDetails stats={stats} />
      </HoverCardContent>
    </HoverCard>
  )
}

/** One dot in the colour of a host's worst level; nothing for a host with no pressure. */
function PressureDot({ load }: { load: HostLoad }) {
  const level = worstLevel(load)
  if (level === null) return null
  return (
    <span
      role="img"
      aria-label={`Load ${LEVEL_LABEL[level]}`}
      data-level={level}
      className={cn("inline-block size-2 shrink-0 rounded-full", LEVEL_FILL[level])}
    />
  )
}

/** The marks beside a host's name in a list of hosts: its pressure dot, and "Held" while it is held. */
export function HostLoadMarks({ load }: { load: HostLoad }) {
  return (
    <>
      <PressureDot load={load} />
      {load.held ? <Badge variant="destructive">Held</Badge> : null}
    </>
  )
}

/**
 * What a list of hosts says under a host's name: the summary line of its load,
 * and for a held host the note that its new work waits. Nothing for a host
 * with no stats that is not held. A line wraps, and never inside one fact.
 */
export function HostLoadLines({ load }: { load: HostLoad }) {
  const summary = loadSummary(load.stats)
  const note = heldNote(load)
  return (
    <>
      {summary ? (
        <span className="text-xs leading-snug text-muted-foreground tabular-nums">
          {summary.replaceAll(" ", "\u00a0").replaceAll("·\u00a0", "· ")}
        </span>
      ) : null}
      {note ? (
        <span className="text-xs leading-snug wrap-anywhere text-status-danger-fg">{note}</span>
      ) : null}
    </>
  )
}
