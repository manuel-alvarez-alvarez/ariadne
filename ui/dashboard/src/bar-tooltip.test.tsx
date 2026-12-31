// @vitest-environment jsdom

/**
 * The tooltip of a stacked bar is ECharts's own, which names no time. It must
 * give the date and time of the bar (dashboards, "Bar of each calendar period"), so `patches/`
 * gives it a
 * formatter. The chart itself is a stand-in here: jsdom draws none.
 */

import { TimeSeriesChartBase } from "@perses-dev/timeseries-chart-plugin/lib/TimeSeriesChartBase"
import { render } from "@testing-library/react"
import { afterEach, describe, expect, it, vi } from "vitest"

interface Tooltip {
  formatter?: (params: unknown) => string
}

const { drawn } = vi.hoisted(() => ({ drawn: [] as { tooltip?: Tooltip }[] }))

vi.mock("@perses-dev/components", async (importOriginal) => {
  const { format } = await import("date-fns")
  return {
    ...(await importOriginal<object>()),
    EChart: ({ option }: { option: { tooltip?: Tooltip } }) => {
      drawn.push(option)
      return null
    },
    useTimeZone: () => ({
      timeZone: "local",
      formatWithUserTimeZone: (date: Date, pattern: string) => format(date, pattern),
    }),
    useChartsContext: () => ({ chartsTheme: { noDataOption: {} }, enablePinning: false }),
  }
})

/** What the chart's tooltip says of one bar, of a calendar query or not. */
function tooltip(isStackedBar: boolean, calendar = true) {
  drawn.length = 0
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  )
  render(
    <TimeSeriesChartBase
      height={100}
      data={[{ name: "opus", values: Object.assign([], calendar && { calendarPeriods: true }) }]}
      seriesMapping={[]}
      format={{ unit: "usd", decimalPlaces: 2 }}
      isStackedBar={isStackedBar}
    />,
  )
  return drawn.at(-1)?.tooltip
}

afterEach(() => {
  vi.unstubAllEnvs()
})

describe("the tooltip of a stacked bar", () => {
  it.each(["Europe/Madrid", "Asia/Kathmandu"])(
    "gives the date and time of the bar, its series and its value, in %s",
    (zone) => {
      vi.stubEnv("TZ", zone)
      const text = tooltip(true)?.formatter?.({
        value: [new Date("2026-12-30T06:00:00").getTime(), 8],
        seriesName: "opus <b>",
        marker: "<span></span>",
      })
      const shown = new DOMParser().parseFromString(text ?? "", "text/html").body
      expect(shown.textContent).toBe("Dec 30, 2026 - 06:00opus <b> $8.00")
    },
  )

  it("leaves the tooltip of a line chart to Perses", () => {
    expect(tooltip(false)?.formatter).toBeUndefined()
  })

  it("leaves the tooltip of a bar chart that asks for no calendar periods to Perses", () => {
    expect(tooltip(true, false)?.formatter).toBeUndefined()
  })
})
