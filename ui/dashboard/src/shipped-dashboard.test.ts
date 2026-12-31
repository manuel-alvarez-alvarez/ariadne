// @vitest-environment node

/**
 * The shipped document is store-owned, but this package is the Perses runtime
 * that opens it. Exercise the installed Perses layout conversion directly:
 * mounting all of ViewDashboard in jsdom is its integration suite, not ours.
 */

import type { DashboardResource } from "@perses-dev/client"
import { convertLayoutsToPanelGroups } from "@perses-dev/dashboards/dist/context/DashboardProvider/panel-group-slice"
import { describe, expect, it } from "vitest"

import defaultDashboard from "../../../crates/ariadne-store/dashboards/default.json"

// The daemon's stored document has no project metadata. `page.tsx` adds that
// Perses-only field before rendering it, so this test needs only its spec.
const shippedDefault = defaultDashboard as unknown as DashboardResource

// The plugin spec of a panel is `UnknownSpec` to Perses's own types, so a
// legend check reaches through a cast, the same way `shippedDefault` itself does.
function legendOf(panel: string): { mode?: string; values?: string[] } | undefined {
  const spec = shippedDefault.spec.panels[panel]?.spec.plugin.spec as Record<string, unknown>
  return spec.legend as { mode?: string; values?: string[] } | undefined
}

describe("the shipped default dashboard", () => {
  it("has its four sections open, each with its own panels in order", () => {
    const nameOf = (ref: string) =>
      shippedDefault.spec.panels[ref.replace("#/spec/panels/", "")]?.spec.display?.name
    const sections = shippedDefault.spec.layouts.map((layout) =>
      "items" in layout.spec
        ? {
            title: layout.spec.display?.title,
            open: layout.spec.display?.collapse?.open,
            panels: layout.spec.items.map((item) => nameOf(item.content.$ref)),
          }
        : undefined,
    )
    expect(sections).toEqual([
      {
        title: "Now",
        open: true,
        panels: [
          "Active tasks",
          "Needs you now",
          "Live sessions",
          "Tasks finished",
          "Success rate",
          "Cost",
        ],
      },
      {
        title: "Activity and spend",
        open: true,
        panels: [
          "Tasks ended per $bucket by status",
          "Cost per $bucket by model",
          "Tokens per $bucket by model",
        ],
      },
      {
        title: "Health",
        open: true,
        panels: [
          "Agent launches by outcome",
          "API requests by status",
          "Scheduler pass",
          "Daemon memory",
          "Database size",
        ],
      },
      { title: "Logs", open: true, panels: ["Warnings and errors"] },
    ])
  })

  it("filters each panel by the repo and model variables its metric has a label for", () => {
    const names = shippedDefault.spec.variables.map((variable) => variable.spec.name)
    expect(names).toEqual(["repo", "model", "bucket"])
    // Each use of a metric that carries the two labels (metrics), and each filter.
    const labelled = /ariadne_(?:tasks_ended|tokens|cost)_total/g
    const filter = /repo=~"\$\{repo:regexliteral\}", model=~"\$\{model:regexliteral\}"\}/g
    const filtered: string[] = []
    for (const [name, panel] of Object.entries(shippedDefault.spec.panels)) {
      for (const query of panel.spec.queries ?? []) {
        const { query: text } = query.spec.plugin.spec as { query: string }
        const uses = [...text.matchAll(labelled)].length
        expect([...text.matchAll(filter)].length, name).toBe(uses)
        if (uses > 0) filtered.push(name)
      }
    }
    expect([...new Set(filtered)].sort()).toEqual([
      "cost",
      "cost-over-time",
      "success-rate",
      "tasks-finished",
      "tasks-over-time",
      "tokens-over-time",
    ])
  })

  it.each(["repo", "model"])("lists the %s values of the token, cost and task metrics", (name) => {
    const variable = shippedDefault.spec.variables.find((each) => each.spec.name === name)
    expect(variable?.spec).toMatchObject({
      plugin: {
        kind: "PrometheusLabelValuesVariable",
        spec: {
          labelName: name,
          matchers: [
            '{__name__=~"ariadne_tokens_total|ariadne_cost_total|ariadne_tasks_ended_total"}',
          ],
        },
      },
    })
  })

  it("uses Default as its display name while retaining default as its metadata name", () => {
    expect(shippedDefault.metadata.name).toBe("default")
    expect(shippedDefault.spec.display?.name).toBe("Default")
  })

  it("opens through the installed Perses layout converter", () => {
    expect(() => convertLayoutsToPanelGroups(shippedDefault.spec.layouts)).not.toThrow()
  })

  it("lays out every panel once, and refers to no panel it lacks", () => {
    const laidOut = shippedDefault.spec.layouts.flatMap((layout) =>
      "items" in layout.spec
        ? layout.spec.items.map((item) => item.content.$ref.replace("#/spec/panels/", ""))
        : [],
    )
    expect([...laidOut].sort()).toEqual(Object.keys(shippedDefault.spec.panels).sort())
  })

  it("names only the variables it declares or Perses builds in", () => {
    const declared = new Set(shippedDefault.spec.variables.map((variable) => variable.spec.name))
    const builtin = new Set(["__range", "__rate_interval", "__interval"])
    const used = JSON.stringify(shippedDefault.spec.panels).matchAll(/\$\{?(\w+)/g)
    const unknown = [...used]
      .map((match) => match[1] ?? "")
      .filter((name) => !declared.has(name) && !builtin.has(name))
    expect(unknown).toEqual([])
  })

  const SUM_OVER_TIME = ["tasks-over-time", "tokens-over-time", "cost-over-time"]

  it.each(SUM_OVER_TIME)("%s shows a table legend with the sum of each series", (panel) => {
    expect(legendOf(panel)).toMatchObject({ mode: "table", values: ["sum"] })
  })

  it("draws a bar for each calendar period in the three charts over time alone", () => {
    const marked: [string, string | undefined][] = []
    for (const [name, panel] of Object.entries(shippedDefault.spec.panels)) {
      for (const query of panel.spec.queries ?? []) {
        const spec = query.spec.plugin.spec as { calendarPeriods?: boolean; minStep?: string }
        if (spec.calendarPeriods) marked.push([name, spec.minStep])
      }
    }
    expect(marked).toEqual([
      // One query for each status.
      ["tasks-over-time", "$bucket"],
      ["tasks-over-time", "$bucket"],
      ["tasks-over-time", "$bucket"],
      ["cost-over-time", "$bucket"],
      ["tokens-over-time", "$bucket"],
    ])
  })

  it.each([
    ["cost", "sum(increase(ariadne_cost_total{"],
    ["cost-over-time", "sum by (model) (xincrease(ariadne_cost_total{"],
  ])("%s shows the cost in USD, under both variables", (name, total) => {
    const panel = shippedDefault.spec.panels[name]
    const query = panel?.spec.queries?.[0]?.spec.plugin.spec as { query: string } | undefined
    expect(query?.query).toContain(total)
    expect(query?.query).toMatch(/repo=~"\$\{repo:regexliteral\}"/)
    expect(query?.query).toMatch(/model=~"\$\{model:regexliteral\}"/)
    const spec = panel?.spec.plugin.spec as Record<string, unknown>
    expect(spec.format ?? (spec.yAxis as { format: unknown }).format).toEqual({
      unit: "usd",
      decimalPlaces: 2,
    })
  })

  const DAEMON_HEALTH = ["launches", "http-requests", "scheduler-tick", "memory", "db-size"]

  it.each(DAEMON_HEALTH)("%s keeps a plain list legend with no values", (panel) => {
    expect(legendOf(panel)).toMatchObject({ mode: "list" })
    expect(legendOf(panel)?.values).toBeUndefined()
  })
})
