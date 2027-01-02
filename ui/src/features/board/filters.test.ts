import { describe, expect, it } from "vitest"

import {
  DEFAULT_TASK_STATUS_FILTER,
  NO_STATUS_FILTER,
  readStatusFilter,
  restoreStatusFilter,
  serializeStatusFilter,
  TASK_STATUSES,
  toggleStatusFilter,
  withStatusFilter,
} from "./filters"

describe("readStatusFilter", () => {
  it("reads the statuses of a task", () => {
    expect(readStatusFilter(new URLSearchParams("status=pending"))).toEqual(["pending"])
  })

  it("reads several comma-separated statuses", () => {
    expect(readStatusFilter(new URLSearchParams("status=finished,pending"))).toEqual([
      "pending",
      "finished",
    ])
  })

  it("falls back to no filter for a missing status", () => {
    expect(readStatusFilter(new URLSearchParams(""))).toEqual(NO_STATUS_FILTER)
    expect(readStatusFilter(new URLSearchParams("status="))).toEqual(NO_STATUS_FILTER)
  })

  it("drops the values the daemon does not define", () => {
    expect(readStatusFilter(new URLSearchParams("status=nonsense"))).toEqual(NO_STATUS_FILTER)
    expect(readStatusFilter(new URLSearchParams("status=in_progress,nonsense"))).toEqual([
      "in_progress",
    ])
    expect(readStatusFilter(new URLSearchParams("status=,,in_progress,"))).toEqual(["in_progress"])
  })

  it("reads a selection of every status as no filter", () => {
    const every = new URLSearchParams(`status=${TASK_STATUSES.join(",")}`)
    expect(readStatusFilter(every)).toEqual(NO_STATUS_FILTER)
  })
})

describe("withStatusFilter", () => {
  it("keeps the params the panels own", () => {
    const next = withStatusFilter(new URLSearchParams("host=box&task=t1"), ["in_progress"])
    expect(next.get("host")).toBe("box")
    expect(next.get("task")).toBe("t1")
    expect(next.get("status")).toBe("in_progress")
  })

  it("serializes several statuses in lifecycle order", () => {
    const next = withStatusFilter(new URLSearchParams(""), ["finished", "in_progress"])
    expect(next.get("status")).toBe("in_progress,finished")
  })

  it("gives equal selections equal URLs", () => {
    const one = withStatusFilter(new URLSearchParams(""), ["finished", "in_progress"])
    const other = withStatusFilter(new URLSearchParams(""), [
      "in_progress",
      "finished",
      "in_progress",
    ])
    expect(one.toString()).toBe(other.toString())
  })

  it("drops the param when the filter is off", () => {
    const next = withStatusFilter(
      new URLSearchParams("status=in_progress&host=box"),
      NO_STATUS_FILTER,
    )
    expect(next.has("status")).toBe(false)
    expect(next.get("host")).toBe("box")
  })

  it("drops the param when every status is selected", () => {
    const next = withStatusFilter(new URLSearchParams("status=in_progress"), TASK_STATUSES)
    expect(next.has("status")).toBe(false)
  })

  it("round-trips a single status through the URL", () => {
    const next = withStatusFilter(new URLSearchParams(""), ["finished"])
    expect(readStatusFilter(next)).toEqual(["finished"])
  })

  it("round-trips several statuses through the URL", () => {
    const filter = ["pending", "finished"] as const
    expect(readStatusFilter(withStatusFilter(new URLSearchParams(""), filter))).toEqual(filter)
  })
})

describe("toggleStatusFilter", () => {
  it("checks a status onto the selection, in order", () => {
    expect(toggleStatusFilter(["finished"], "in_progress")).toEqual(["in_progress", "finished"])
  })

  it("unchecks a status off the selection", () => {
    expect(toggleStatusFilter(["in_progress", "finished"], "in_progress")).toEqual(["finished"])
  })

  it("lands back on no filter when the last status is unchecked", () => {
    expect(toggleStatusFilter(["in_progress"], "in_progress")).toEqual(NO_STATUS_FILTER)
  })

  it("lands back on no filter when every status ends up selected", () => {
    const allButOne = TASK_STATUSES.filter((status) => status !== "cancelled")
    expect(toggleStatusFilter(allButOne, "cancelled")).toEqual(NO_STATUS_FILTER)
  })
})

describe("serializeStatusFilter", () => {
  it("spells a selection the way the param does", () => {
    expect(serializeStatusFilter(["finished", "in_progress"])).toBe("in_progress,finished")
  })

  it("spells no filter, and every status, as nothing at all", () => {
    expect(serializeStatusFilter(NO_STATUS_FILTER)).toBe("")
    expect(serializeStatusFilter(TASK_STATUSES)).toBe("")
  })

  it("round-trips a remembered selection", () => {
    const filter = ["pending", "finished"] as const
    expect(
      readStatusFilter(new URLSearchParams(`status=${serializeStatusFilter(filter)}`)),
    ).toEqual(filter)
  })
})

describe("restoreStatusFilter", () => {
  it("puts the remembered filter back on a bare entry", () => {
    const next = restoreStatusFilter(new URLSearchParams(""), "in_progress,finished")
    expect(next?.get("status")).toBe("in_progress,finished")
  })

  it("keeps a panel the entry was opened on", () => {
    const next = restoreStatusFilter(new URLSearchParams("host=box"), "in_progress")
    expect(next?.get("host")).toBe("box")
    expect(next?.get("status")).toBe("in_progress")
  })

  it("leaves an explicit filter alone, whatever is remembered", () => {
    expect(restoreStatusFilter(new URLSearchParams("status=pending"), "in_progress")).toBeNull()
  })

  it("leaves an explicitly empty filter alone", () => {
    expect(restoreStatusFilter(new URLSearchParams("status="), "in_progress")).toBeNull()
  })

  it("restores nothing when the filter was cleared", () => {
    expect(restoreStatusFilter(new URLSearchParams(""), "")).toBeNull()
  })

  it("restores nothing from a value the daemon no longer defines", () => {
    expect(restoreStatusFilter(new URLSearchParams(""), "nonsense")).toBeNull()
  })
})

describe("the default filter", () => {
  it("opens the board on the work that is still moving", () => {
    // Not "all statuses": a few weeks in, that is a wall of finished tasks.
    expect(readStatusFilter(new URLSearchParams(`status=${DEFAULT_TASK_STATUS_FILTER}`))).toEqual([
      "pending",
      "ready",
      "in_progress",
    ])
  })

  it("is spelled the way the param and the settings store spell one", () => {
    expect(
      serializeStatusFilter(
        readStatusFilter(new URLSearchParams(`status=${DEFAULT_TASK_STATUS_FILTER}`)),
      ),
    ).toBe(DEFAULT_TASK_STATUS_FILTER)
  })

  it("is put back on a bare entry, like any remembered filter", () => {
    const next = restoreStatusFilter(new URLSearchParams(""), DEFAULT_TASK_STATUS_FILTER)
    expect(next?.get("status")).toBe("pending,ready,in_progress")
  })
})
