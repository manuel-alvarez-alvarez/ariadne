// A deep import, straight at the module the patch below touches, as
// `format-value.test.ts` does.
import { getTimeSeriesValues } from "@perses-dev/components/dist/utils/time-series-data"
import { describe, expect, it } from "vitest"

const HOUR = 3_600_000
const DAY = 24 * HOUR

/**
 * The chart puts every sample of a series on a grid of the query's step. A day
 * of 23 or 25 hours starts off that grid, and its bar must keep its own time
 * (dashboards, "Bar of each calendar period"). `patches/` leaves the series of a calendar query as
 * they are,
 * and those of each other query to Perses.
 */
describe("getTimeSeriesValues", () => {
  it.each([23, 25])("keeps the time of each calendar bar around a day of %i hours", (hours) => {
    const bars: [number, number][] = [
      [0, 1],
      [DAY, 2],
      [DAY + hours * HOUR, 3],
      [2 * DAY + hours * HOUR, 4],
    ]
    const scale = { startMs: -DAY / 2, endMs: 2.5 * DAY + hours * HOUR, stepMs: DAY, rangeMs: 0 }
    const series = { name: "cost", values: bars, calendarPeriods: true }
    const values = getTimeSeriesValues(series, scale)
    expect([...values]).toEqual(bars)
    // The mark goes with the values, for the tooltip.
    expect(values).toHaveProperty("calendarPeriods", true)
  })

  it("puts a sample of each other series on the grid, as Perses does", () => {
    const scale = { startMs: 0, endMs: 3 * HOUR, stepMs: HOUR, rangeMs: 3 * HOUR }
    const values: [number, number][] = [
      [0, 1],
      [1.25 * HOUR, 2],
    ]
    expect(getTimeSeriesValues({ name: "cost", values }, scale)).toEqual([
      [0, 1],
      [HOUR, null],
      [2 * HOUR, 2],
      [3 * HOUR, null],
    ])
  })

  it("still fills a step that has no sample", () => {
    const scale = { startMs: 0, endMs: 3 * HOUR, stepMs: HOUR, rangeMs: 3 * HOUR }
    expect(getTimeSeriesValues({ name: "cost", values: [[2 * HOUR, 5]] }, scale)).toEqual([
      [0, null],
      [HOUR, null],
      [2 * HOUR, 5],
      [3 * HOUR, null],
    ])
  })
})
