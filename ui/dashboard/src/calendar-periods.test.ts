/**
 * The bars over time (dashboards, "Bar of each calendar period"), through the installed Prometheus
 * query
 * plugin: `daemon` stands for the daemon's range query, and adds the charges
 * of each window `(t - range, t]`, as `xincrease()` does (dashboards,
 * "Window of each calendar period").
 * Charges and bars are written in local time, and `zone` sets what that is.
 */

import { getTimeSeriesData } from "@perses-dev/prometheus-plugin/lib/plugins/prometheus-time-series-query/get-time-series-data"
import { afterEach, describe, expect, it, vi } from "vitest"

import { withCalendarPeriods } from "./calendar-periods"

const HOUR = 3600
const UNIT: Record<string, number> = { s: 1, m: 60, h: HOUR, d: 24 * HOUR }

/** A charge of `usd` at a local time or a UTC instant. */
type Charge = [at: string, usd: number]

function seconds(at: string): number {
  return new Date(at).getTime() / 1000
}

/** A local `2026-12-30 06:00`. */
function local(ms: number): string {
  const at = new Date(ms)
  const two = (part: number) => String(part).padStart(2, "0")
  const day = `${at.getFullYear()}-${two(at.getMonth() + 1)}-${two(at.getDate())}`
  return `${day} ${two(at.getHours())}:${two(at.getMinutes())}`
}

function daemon(charges: Charge[]) {
  return {
    options: { datasourceUrl: "http://daemon" },
    async rangeQuery(params: { query: string; start: number; end: number; step: number }) {
      const [, amount, unit] = /\[(\d+)([smhd])\]/.exec(params.query) ?? []
      const range = Number(amount) * (UNIT[unit ?? ""] ?? Number.NaN)
      // The daemon refuses more points than this in one range query.
      if ((params.end - params.start) / params.step >= 11_000) {
        return { status: "error", error: "exceeded maximum resolution of 11,000 points" }
      }
      const values: [number, string][] = []
      for (let t = params.start; t <= params.end; t += params.step) {
        const held = charges.filter(([at]) => seconds(at) > t - range && seconds(at) <= t)
        if (held.length > 0) {
          values.push([t, String(held.reduce((total, [, usd]) => total + usd, 0))])
        }
      }
      const result = values.length > 0 ? [{ metric: { model: "opus" }, values }] : []
      return { status: "success", data: { resultType: "matrix", result } }
    },
  }
}

interface Run {
  zone: string
  now: string
  from: string
  /** Where the selected range ends; now, where it gives none. */
  to?: string
  bucket: "5m" | "1h" | "6h" | "1d"
  charges?: Charge[]
  calendar?: boolean
}

async function run({ zone, now, from, to, bucket, charges = [], calendar = true }: Run) {
  vi.stubEnv("TZ", zone)
  vi.useFakeTimers({ toFake: ["Date"] })
  vi.setSystemTime(new Date(now))
  const client = daemon(charges)
  const context = {
    timeRange: { start: new Date(from), end: new Date(to ?? now) },
    variableState: { bucket: { value: bucket, loading: false } },
    datasourceStore: {
      listDatasourceSelectItems: async () => [],
      getDatasource: async () => ({
        kind: "PrometheusDatasource",
        plugin: { kind: "PrometheusDatasource", spec: { directUrl: "http://daemon" } },
      }),
      getDatasourceClient: async () => client,
    },
  }
  const spec = {
    query: "sum by (model) (xincrease(ariadne_cost_total[$bucket]))",
    seriesNameFormat: "{{model}}",
    minStep: "$bucket",
    ...(calendar ? { calendarPeriods: true } : {}),
  }
  const query = withCalendarPeriods({ getTimeSeriesData })
  const data = await query.getTimeSeriesData(spec as never, context as never)
  // Each bar of the one series: the local time it names, and what it holds.
  const bars = (data.series[0]?.values ?? []).map(
    ([ms, value]) => [local(ms), value] as [string, number | null],
  )
  return { data, bars }
}

afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllEnvs()
})

describe("the bars of a calendar query", () => {
  it.each([
    "Europe/Madrid",
    "America/New_York",
    "Asia/Kolkata",
    "Asia/Kathmandu",
    "Pacific/Marquesas",
  ])("are one for each local day, the last with today so far, in %s", async (zone) => {
    const { bars } = await run({
      zone,
      now: "2026-12-30T12:00:00",
      from: "2026-12-28T12:00:00",
      bucket: "1d",
      charges: [
        ["2026-12-28T00:30:00", 1],
        ["2026-12-28T23:30:00", 2],
        ["2026-12-29T00:30:00", 4],
        ["2026-12-30T11:59:00", 8],
      ],
    })
    expect(bars).toEqual([
      ["2026-12-28 00:00", 3],
      ["2026-12-29 00:00", 4],
      ["2026-12-30 00:00", 8],
    ])
  })

  it("show today when the first charge is today, on a range of seven days", async () => {
    const { bars, data } = await run({
      zone: "Europe/Madrid",
      now: "2026-12-30T12:00:00",
      from: "2026-12-23T12:00:00",
      bucket: "1d",
      charges: [["2026-12-30T10:22:00", 22.78]],
    })
    expect(bars).toHaveLength(8)
    expect(bars.at(-1)).toEqual(["2026-12-30 00:00", 22.78])
    expect(bars.slice(0, -1).map(([, value]) => value)).toEqual(Array(7).fill(null))
    // The axis holds the last bar whole: it reaches past the bar's time.
    expect(local(data.timeRange?.end.getTime() ?? 0)).toBe("2026-12-30 12:00")
    expect(local(data.timeRange?.start.getTime() ?? 0)).toBe("2026-12-22 12:00")
    expect(data.stepMs).toBe(24 * HOUR * 1000)
  })

  it.each(["Europe/Madrid", "America/New_York", "Asia/Kolkata"])(
    "start at 00:00, 06:00, 12:00 and 18:00 for six hours, in %s",
    async (zone) => {
      const { bars } = await run({
        zone,
        now: "2026-12-30T12:30:00",
        from: "2026-12-29T13:00:00",
        bucket: "6h",
        charges: [
          ["2026-12-29T17:59:00", 1],
          ["2026-12-29T18:01:00", 2],
          ["2026-12-30T05:59:00", 3],
          ["2026-12-30T12:10:00", 4],
        ],
      })
      expect(bars).toEqual([
        ["2026-12-29 12:00", 1],
        ["2026-12-29 18:00", 2],
        ["2026-12-30 00:00", 3],
        ["2026-12-30 06:00", null],
        ["2026-12-30 12:00", 4],
      ])
    },
  )

  it.each(["Europe/Madrid", "America/New_York", "Asia/Kathmandu"])(
    "start at each local hour for one hour, in %s",
    async (zone) => {
      const { bars } = await run({
        zone,
        now: "2026-12-30T12:30:00",
        from: "2026-12-30T10:30:00",
        bucket: "1h",
        charges: [
          ["2026-12-30T10:05:00", 1],
          ["2026-12-30T11:05:00", 2],
          ["2026-12-30T12:05:00", 4],
        ],
      })
      expect(bars).toEqual([
        ["2026-12-30 10:00", 1],
        ["2026-12-30 11:00", 2],
        ["2026-12-30 12:00", 4],
      ])
    },
  )

  it("are whole periods on a range that ended before now", async () => {
    const { bars } = await run({
      zone: "Europe/Madrid",
      now: "2027-01-05T12:00:00",
      from: "2026-12-27T12:00:00",
      to: "2026-12-29T12:00:00",
      bucket: "1d",
      charges: [
        ["2026-12-27T01:00:00", 1],
        ["2026-12-29T23:00:00", 2],
      ],
    })
    expect(bars).toEqual([
      ["2026-12-27 00:00", 1],
      ["2026-12-28 00:00", null],
      ["2026-12-29 00:00", 2],
    ])
  })

  it("are all there on a range of more hours than one range query holds", async () => {
    const { bars } = await run({
      zone: "Asia/Kolkata",
      now: "2026-12-30T12:30:00",
      from: "2025-06-30T12:30:00",
      bucket: "1h",
      charges: [["2026-12-30T12:10:00", 1]],
    })
    expect(bars.length).toBeGreaterThan(13_000)
    expect(bars.at(-1)).toEqual(["2026-12-30 12:00", 1])
  })

  /** A charge of $1 each quarter of an hour from `first` to `now`. */
  function quarters(first: string, now: string): Charge[] {
    const charges: Charge[] = []
    for (let t = seconds(first) + 450; t < seconds(now); t += 900) {
      charges.push([new Date(t * 1000).toISOString(), 1])
    }
    return charges
  }

  // A day of 23 or 25 hours holds 92 or 100 charges, so the values prove that
  // each charge counts in one bar, and one time.
  it.each([
    // The clock skips 02:00, east of UTC.
    ["Europe/Madrid", "2026-03-29", ["28 00:00", "29 00:00", "30 00:00"], [96, 92, 96]],
    // The clock shows 02:00 two times.
    ["Europe/Madrid", "2026-10-25", ["24 00:00", "25 00:00", "26 00:00"], [96, 100, 96]],
    // West of UTC.
    ["America/New_York", "2026-03-08", ["07 00:00", "08 00:00", "09 00:00"], [96, 92, 96]],
    ["America/New_York", "2026-11-01", ["31 00:00", "01 00:00", "02 00:00"], [96, 100, 96]],
    // The clock skips midnight, so that day starts at 01:00.
    ["America/Havana", "2026-03-08", ["07 00:00", "08 01:00", "09 00:00"], [96, 92, 96]],
  ])("lose and repeat no charge in %s around %s", async (zone, change, starts, values) => {
    vi.stubEnv("TZ", zone)
    const noon = seconds(`${change}T12:00:00`) * 1000
    const before = local(noon - 24 * HOUR * 1000).slice(0, 10)
    const after = local(noon + 24 * HOUR * 1000).slice(0, 10)
    const next = local(noon + 48 * HOUR * 1000).slice(0, 10)
    const { bars } = await run({
      zone,
      now: `${next}T00:00:00`,
      from: `${before}T00:00:00`,
      bucket: "1d",
      charges: quarters(`${before}T00:00:00`, `${next}T00:00:00`),
    })
    expect(bars.map(([at]) => at.slice(8))).toEqual(starts)
    expect(bars.map(([at]) => at.slice(0, 10))).toEqual([before, change, after])
    expect(bars.map(([, value]) => value)).toEqual(values)
  })

  it("give the hour the clock shows two times a bar each time", async () => {
    const { data } = await run({
      zone: "Europe/Madrid",
      now: "2026-10-25T04:00:00",
      from: "2026-10-25T01:00:00",
      bucket: "1h",
      charges: [
        ["2026-10-25T00:30:00Z", 1], // 02:30, summer time
        ["2026-10-25T01:30:00Z", 2], // 02:30, winter time
      ],
    })
    expect(data.series[0]?.values.map(([ms, value]) => [local(ms), value])).toEqual([
      ["2026-10-25 01:00", null],
      ["2026-10-25 02:00", 1],
      ["2026-10-25 02:00", 2],
      ["2026-10-25 03:00", null],
    ])
  })

  it("mark their series, so that the chart keeps the time of each one", async () => {
    const at = { zone: "Europe/Madrid", now: "2026-12-30T12:00:00", from: "2026-12-29T12:00:00" }
    const charges: Charge[] = [["2026-12-29T06:30:00", 8]]
    const { data } = await run({ ...at, bucket: "1d", charges })
    expect(data.series[0]).toMatchObject({ calendarPeriods: true })
    const plain = await run({ ...at, bucket: "1d", charges, calendar: false })
    expect(plain.data.series[0]).not.toHaveProperty("calendarPeriods")
  })

  it("are the plain query's own for bars shorter than a quarter hour", async () => {
    const { data, bars } = await run({
      zone: "Europe/Madrid",
      now: "2026-12-30T12:00:00",
      from: "2026-12-30T11:00:00",
      bucket: "5m",
      charges: [["2026-12-30T11:02:00", 1]],
    })
    expect(data.series[0]).not.toHaveProperty("calendarPeriods")
    expect(bars).toEqual([["2026-12-30 11:05", 1]])
  })

  it("are the plain query's own without the calendar mark", async () => {
    const { bars } = await run({
      zone: "Europe/Madrid",
      now: "2026-12-30T12:00:00",
      from: "2026-12-28T12:00:00",
      bucket: "1d",
      charges: [["2026-12-29T01:00:00", 1]],
      calendar: false,
    })
    // Perses aligns the step to 01:00 UTC east of UTC, and the daemon gets it.
    expect(bars).toEqual([["2026-12-29 02:00", 1]])
  })
})
