/**
 * The bars over time (dashboards, "Bar of each calendar period"): one for each local calendar
 * period, the
 * one that is not complete included.
 *
 * The Prometheus query plugin asks one range query, with one window and one
 * step, and aligns both to whole steps with the sign of the time zone turned
 * round. So a day starts at no midnight and today has no bar, and no single
 * step could follow a clock change. A query marked `calendarPeriods` keeps
 * the plugin's variables and series names, and its daemon client asks one
 * window for each local period in place of that range query.
 */

import type { TimeSeriesQueryContext, TimeSeriesQueryPlugin } from "@perses-dev/plugin-system"
import { parseVariables, replaceVariable, replaceVariables } from "@perses-dev/plugin-system"
import type { PrometheusClient, PrometheusTimeSeriesQuerySpec } from "@perses-dev/prometheus-plugin"
import { parseDurationString } from "@perses-dev/spec"
import { milliseconds } from "date-fns"

/** What the bucket variable leaves in the query until each window has its width. */
const WINDOW = "__calendar_window__"

const DAY = 24 * 60 * 60
/** The daemon refuses a range query of more points. */
const MAX_POINTS = 11_000
/** Every time zone offset and clock change is a whole number of these. */
const QUARTER = 15 * 60

type Spec = PrometheusTimeSeriesQuerySpec & { calendarPeriods?: boolean }
type RangeQuery = PrometheusClient["rangeQuery"]
type Matrix = NonNullable<Awaited<ReturnType<RangeQuery>>["data"]>["result"]

/** A period in Unix seconds: `(start, end]`, cut at now where it is not complete. */
interface Period {
  start: number
  end: number
}

/**
 * The local periods of `width` seconds that the range `from` to `to` touches.
 * A period starts where the local date, or the part of the day, changes. An
 * hour that the clock shows two times is two periods.
 */
function localPeriods(from: number, to: number, width: number, now: number): Period[] {
  const nameOf = (time: number) => {
    const at = new Date(time * 1000)
    const part = Math.floor((at.getHours() * 3600 + at.getMinutes() * 60) / width)
    return `${at.getFullYear()}-${at.getMonth()}-${at.getDate()}-${part}`
  }
  const periods: Period[] = []
  let time = Math.floor(from / QUARTER) * QUARTER - 2 * DAY
  let name = nameOf(time)
  let start: number | undefined
  while (start === undefined || start < Math.min(to, now)) {
    time += QUARTER
    const next = nameOf(time)
    if (next !== name || (width === 3600 && new Date(time * 1000).getMinutes() === 0)) {
      if (start !== undefined && time > from) periods.push({ start, end: Math.min(time, now) })
      start = time
    }
    name = next
  }
  return periods
}

/**
 * Asks each period as a window of its own length, evaluated at its end, and
 * answers each value at the start of its period. Periods of one length in a row
 * share a range query.
 */
async function queryPeriods(
  periods: Period[],
  rangeQuery: RangeQuery,
  ...[params, options]: Parameters<RangeQuery>
): ReturnType<RangeQuery> {
  const runs: Period[][] = []
  for (const period of periods) {
    const run = runs.at(-1)
    const last = run?.at(-1)
    const same = last && last.end - last.start === period.end - period.start
    if (same && run && run.length < MAX_POINTS) run.push(period)
    else runs.push([period])
  }
  const starts = new Map(periods.map((period) => [period.end, period.start]))
  const series = new Map<string, Matrix[number]>()
  const warnings: string[] = []
  for (const run of runs) {
    const [first] = run as [Period]
    const seconds = first.end - first.start
    const response = await rangeQuery(
      {
        ...params,
        query: params.query.replaceAll(WINDOW, `${seconds}s`),
        start: first.end,
        end: (run.at(-1) as Period).end,
        step: seconds,
      },
      options,
    )
    if (response.status === "error") return response
    warnings.push(...(response.warnings ?? []))
    for (const { metric, values = [] } of (response.data?.result ?? []) as Matrix) {
      const key = JSON.stringify(Object.entries(metric).sort())
      const merged = series.get(key) ?? { metric, values: [] }
      for (const [time, value] of values) {
        merged.values?.push([starts.get(time) ?? time, value])
      }
      series.set(key, merged)
    }
  }
  return {
    status: "success",
    data: { resultType: "matrix", result: [...series.values()] },
    warnings,
  }
}

/** The width of a calendar query's bars: whole quarters that divide a day. */
function calendarWidth(spec: Spec, context: TimeSeriesQueryContext) {
  if (!spec.calendarPeriods || spec.instant || context.mode === "instant") return undefined
  const [variable] = parseVariables(spec.minStep ?? "")
  if (variable === undefined) return undefined
  const duration = parseDurationString(replaceVariables(spec.minStep ?? "", context.variableState))
  const seconds = milliseconds(duration) / 1000
  return seconds > 0 && seconds % QUARTER === 0 && DAY % seconds === 0
    ? { variable, seconds }
    : undefined
}

/** `plugin`, with a bar for each local period where the query asks for it. */
export function withCalendarPeriods<
  Plugin extends Pick<TimeSeriesQueryPlugin<PrometheusTimeSeriesQuerySpec>, "getTimeSeriesData">,
>(plugin: Plugin): Plugin {
  const getTimeSeriesData: Plugin["getTimeSeriesData"] = async (spec, context, abortSignal) => {
    const width = calendarWidth(spec, context)
    if (width === undefined) return plugin.getTimeSeriesData(spec, context, abortSignal)

    const periods = localPeriods(
      Math.floor(context.timeRange.start.getTime() / 1000),
      Math.ceil(context.timeRange.end.getTime() / 1000),
      width.seconds,
      Math.ceil(Date.now() / 1000),
    )
    const store = context.datasourceStore
    const data = await plugin.getTimeSeriesData(
      { ...spec, query: replaceVariable(spec.query, width.variable, WINDOW) },
      {
        ...context,
        datasourceStore: {
          ...store,
          getDatasourceClient: async <Client>(
            selector: Parameters<typeof store.getDatasourceClient>[0],
          ) => {
            const client = await store.getDatasourceClient<PrometheusClient>(selector)
            const rangeQuery: RangeQuery = (params, options) =>
              queryPeriods(periods, client.rangeQuery, params, options)
            return { ...client, rangeQuery } as Client
          },
        },
      },
      abortSignal,
    )

    const starts = periods.map((period) => period.start * 1000)
    const [first, last] = [starts[0], starts.at(-1)]
    if (first === undefined || last === undefined) return data
    const half = (width.seconds * 1000) / 2
    return {
      ...data,
      // The axis reaches half a bar past the first and the last bar's time.
      timeRange: { start: new Date(first - half), end: new Date(last + half) },
      stepMs: width.seconds * 1000,
      // Every series has every period, so the chart adds no point of its own.
      series: data.series.map((series) => {
        const values = new Map(series.values)
        return {
          ...series,
          // For the patched chart: keep each time, and name it in the tooltip.
          calendarPeriods: true,
          values: starts.map((start): [number, number | null] => [
            start,
            values.get(start) ?? null,
          ]),
        }
      }),
    }
  }
  return { ...plugin, getTimeSeriesData }
}
