// @vitest-environment node

/**
 * The totals of the shipped dashboard (dashboards, "Query of a range total"), through the installed
 * Prometheus query plugin. `daemon` stands for the daemon's two query routes:
 * it counts the events of the window that `[range] @ end()` names.
 */

import { getTimeSeriesData } from "@perses-dev/prometheus-plugin/lib/plugins/prometheus-time-series-query/get-time-series-data"
import { describe, expect, it } from "vitest"

import defaultDashboard from "../../../crates/ariadne-store/dashboards/default.json"

const MINUTE = 60
const DAY = 24 * 60 * MINUTE
const NOW = Date.UTC(2026, 11, 30, 18, 38, 55) / 1000
/** The width of a panel of the Now section, which sets the step of its range query. */
const PANEL_PIXELS = 200

/** One event a minute for the last hour, then ten more two days ago. */
const EVENTS = [
  ...Array.from({ length: 60 }, (_, index) => NOW - index * MINUTE),
  ...Array.from({ length: 10 }, (_, index) => NOW - 2 * DAY - index * MINUTE),
]

function countAt(query: string, end: number): string {
  const [, range] = /\[(\d+)s\] @ end\(\)/.exec(query) ?? []
  return String(EVENTS.filter((at) => at > end - Number(range) && at <= end).length)
}

const daemon = {
  options: { datasourceUrl: "http://daemon" },
  async instantQuery({ query, time }: { query: string; time: number }) {
    const result = [{ metric: {}, value: [time, countAt(query, time)] }]
    return { status: "success", data: { resultType: "vector", result } }
  },
  async rangeQuery({ query, start, end }: { query: string; start: number; end: number }) {
    const value = countAt(query, end)
    const values = [start, end].map((time) => [time, value])
    return { status: "success", data: { resultType: "matrix", result: [{ metric: {}, values }] } }
  },
}

/** The number that the panel shows on a range of `seconds` up to now. */
async function shown(panel: "tasks-finished" | "success-rate" | "cost", seconds: number) {
  const [query] = defaultDashboard.spec.panels[panel].spec.queries
  const context = {
    timeRange: { start: new Date((NOW - seconds) * 1000), end: new Date(NOW * 1000) },
    suggestedStepMs: (seconds * 1000) / PANEL_PIXELS,
    variableState: {
      __range: { value: `${seconds}s`, loading: false },
      repo: { value: "ariadne", loading: false },
      model: { value: "opus", loading: false },
    },
    datasourceStore: {
      listDatasourceSelectItems: async () => [],
      getDatasource: async () => ({
        kind: "PrometheusDatasource",
        plugin: { kind: "PrometheusDatasource", spec: { directUrl: "http://daemon" } },
      }),
      getDatasourceClient: async () => daemon,
    },
  }
  const data = await getTimeSeriesData(query?.spec.plugin.spec as never, context as never)
  return data.series[0]?.values.at(-1)?.[1]
}

describe("a total over the selected range", () => {
  it.each(["tasks-finished", "success-rate", "cost"] as const)(
    "counts up to now on a short and on a long range, in %s",
    async (panel) => {
      expect([await shown(panel, DAY), await shown(panel, 7 * DAY)]).toEqual([60, 70])
    },
  )
})
