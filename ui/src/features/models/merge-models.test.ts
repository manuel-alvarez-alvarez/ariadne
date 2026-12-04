import { expect, it } from "vitest"
import type { HostRow, ModelDto } from "@/api"
import { aModel, anEffort } from "@/test/fixtures"
import { filterModels, mergeModels, NO_FILTERS } from "./merge-models"

const ID = "claude-agent-acp:claude-opus-5"

function row(host: string, overrides: Partial<ModelDto> = {}): HostRow<ModelDto> {
  return { ...aModel({ id: ID, ...overrides }), host }
}

it("makes one row of a model that two hosts offer, and names both hosts", () => {
  const merged = mergeModels([row("local"), row("box")], ["local", "box"])

  expect(merged).toHaveLength(1)
  expect(merged[0]?.hosts).toEqual(["local", "box"])
})

it("takes the rank and the switch of local where local lists the model", () => {
  const merged = mergeModels(
    [row("box", { rank: "fast", enabled: false }), row("local", { rank: "frontier" })],
    ["box"],
  )

  expect(merged[0]).toMatchObject({ rank: "frontier", enabled: true, hosts: ["box"] })
})

it("takes the host's own rank and switch for a model local does not list", () => {
  const merged = mergeModels([row("box", { rank: "fast", enabled: false })], ["box"])

  expect(merged[0]).toMatchObject({ rank: "fast", enabled: false, differs: [] })
})

it("says which host differs from local, and in what", () => {
  const merged = mergeModels(
    [
      row("local", { rank: "frontier" }),
      row("box", { rank: "fast" }),
      row("far", { rank: "frontier", enabled: false }),
      row("same", { rank: "frontier" }),
    ],
    ["local", "box", "far", "same"],
  )

  expect(merged[0]?.differs).toEqual([
    { host: "box", rank: true, enabled: false },
    { host: "far", rank: false, enabled: true },
  ])
})

it("adds no row for a model only an unselected host offers", () => {
  const merged = mergeModels(
    [row("local", { id: "claude-agent-acp:only-local" }), row("box")],
    ["box"],
  )

  expect(merged.map((model) => model.id)).toEqual([ID])
})

it("joins the efforts of the hosts and keeps the default one marked", () => {
  const merged = mergeModels(
    [
      row("local", { efforts: [anEffort({ id: "low" }), anEffort({ id: "high" })] }),
      row("box", { efforts: [anEffort({ id: "high", default: true }), anEffort({ id: "max" })] }),
    ],
    ["local", "box"],
  )

  expect(merged[0]?.efforts.map((effort) => [effort.id, effort.default])).toEqual([
    ["low", false],
    ["high", true],
    ["max", false],
  ])
})

const MODELS = mergeModels(
  [
    row("local", { id: "a:one", description: "Strong reasoning", rank: "frontier" }),
    row("local", { id: "a:two", enabled: false }),
    row("box", { id: "a:three", rank: "fast", description: "Cheap" }),
  ],
  ["local", "box"],
)

const ids = (filters: Partial<typeof NO_FILTERS>) =>
  filterModels(MODELS, { ...NO_FILTERS, ...filters }).map((model) => model.id)

it("matches the text against the id and the description, in any case", () => {
  expect(ids({ search: "TWO" })).toEqual(["a:two"])
  expect(ids({ search: "reasoning" })).toEqual(["a:one"])
})

it("filters by rank, with unranked as its own choice", () => {
  expect(ids({ rank: "fast" })).toEqual(["a:three"])
  expect(ids({ rank: "unranked" })).toEqual(["a:two"])
})

it("filters by whether a model is available, and by the host that offers it", () => {
  expect(ids({ available: "off" })).toEqual(["a:two"])
  expect(ids({ available: "available" })).toEqual(["a:one", "a:three"])
  expect(ids({ host: "box" })).toEqual(["a:three"])
})

it("lets a row through only when every control agrees", () => {
  expect(ids({ search: "a:", rank: "frontier", available: "available", host: "local" })).toEqual([
    "a:one",
  ])
  expect(ids({ rank: "frontier", host: "box" })).toEqual([])
})
