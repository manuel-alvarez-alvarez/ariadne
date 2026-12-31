/**
 * What a host's load reads as (desktop-app, "Source of the load and the hold of a host"): the one
 * worst level, the
 * percent each meter fills to, and the words of the summary line. The daemon
 * measures and judges (hosts); this only presents `HostDto.stats`, `pressure` and
 * `held`.
 */

import type { HostDto, HostStatsDto, PressureLevel } from "@/api"

/** The load facts of a host row, which every place that shows them reads. */
export type HostLoad = Pick<HostDto, "stats" | "pressure" | "held" | "held_reason">

/** The colour of a level: the status tokens, green, amber and red. */
export const LEVEL_FILL: Record<PressureLevel, string> = {
  ok: "bg-status-done",
  warn: "bg-status-warn",
  hold: "bg-status-danger",
}

/** The metrics of the Load column's meters, each with its own colour while `ok`. */
export type LoadMetric = "cpu" | "memory" | "disk"

/** The colour of a metric's meter at `ok`: blue CPU, violet Memory, teal Disk. */
const METRIC_FILL: Record<LoadMetric, string> = {
  cpu: "bg-status-active",
  memory: "bg-status-review",
  disk: "bg-status-ready",
}

/** The fill of a metric's meter: its own colour at `ok`, amber at `warn`, red at `hold`. */
export function meterFill(metric: LoadMetric, level: PressureLevel): string {
  return level === "ok" ? METRIC_FILL[metric] : LEVEL_FILL[level]
}

/** What a level is called to a reader of a dot. */
export const LEVEL_LABEL: Record<PressureLevel, string> = {
  ok: "ok",
  warn: "warning",
  hold: "over limit",
}

/** The disk used, from 0 to 100. */
export function diskUsedPercent(stats: HostStatsDto): number {
  return stats.disk_total_bytes > 0
    ? (100 * (stats.disk_total_bytes - stats.disk_free_bytes)) / stats.disk_total_bytes
    : 0
}

const UNITS = ["B", "KB", "MB", "GB", "TB", "PB"]

/** Bytes in the largest unit that keeps the number under 1024, one decimal under 100, with no ".0". */
export function formatBytes(bytes: number): string {
  let value = Math.max(0, bytes)
  let unit = 0
  while (value >= 1024 && unit < UNITS.length - 1) {
    value /= 1024
    unit += 1
  }
  const text =
    value < 100 && unit > 0 ? value.toFixed(1).replace(/\.0$/, "") : String(Math.round(value))
  return `${text} ${UNITS[unit]}`
}

/** A sampled number with at most one decimal and no ".0": 37.46 → "37.5", 8 → "8". */
export function oneDecimal(value: number): string {
  return value.toLocaleString("en-US", { maximumFractionDigits: 1, useGrouping: false })
}

/** A byte count in its unit and in full: "11.5 GB (12,368,000,000 B)". */
export function exactBytes(bytes: number): string {
  return `${formatBytes(bytes)} (${bytes.toLocaleString("en-US", { maximumFractionDigits: 0 })} B)`
}

/** A percent without decimals, as the summary and the hover card write it. */
export function formatPercent(value: number): string {
  return `${Math.round(value)}%`
}

/** "CPU 40% · Mem 72% · Disk 120 GB free", or null for a host with no stats. */
export function loadSummary(stats: HostStatsDto | null | undefined): string | null {
  if (!stats) return null
  return [
    `CPU ${formatPercent(stats.cpu_percent)}`,
    `Mem ${formatPercent(stats.memory_used_percent)}`,
    `Disk ${formatBytes(stats.disk_free_bytes)} free`,
  ].join(" · ")
}

/** The worst level of a host, or null for a host with no pressure. */
export function worstLevel(load: HostLoad): PressureLevel | null {
  return load.pressure?.level ?? null
}

/** The note a held host carries in a selector, or null for a host that is not held. */
export function heldNote(load: HostLoad): string | null {
  if (!load.held) return null
  return load.held_reason ? `New work waits: ${load.held_reason}` : "New work waits"
}
