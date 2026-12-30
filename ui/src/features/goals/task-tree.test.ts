import { expect, it } from "vitest"

import { taskTree } from "./task-tree"

/** `C: A B` is a task C that depends on A and B; the rows are the list's order. */
function tree(...rows: string[]) {
  const tasks = rows.map((row) => {
    const [key = "", dependsOn = ""] = row.split(":")
    return { key, dependsOn: dependsOn.split(" ").filter(Boolean) }
  })
  return taskTree(tasks)
}

/** Each task on a line, indented as it is drawn. */
const drawn = (...rows: string[]) =>
  tree(...rows).map(({ row, place }) => "-".repeat(place.level) + row.key)

it("puts a task under its dependency, and keeps the order of the list among the rest", () => {
  expect(drawn("D: B", "C", "B: A", "E: A", "A")).toEqual(["C", "A", "-B", "--D", "-E"])
})

it("puts a task with two dependencies under the lower one of the list", () => {
  expect(drawn("C: A B", "B", "A")).toEqual(["B", "A", "-C"])
  expect(drawn("C: A B", "A", "B")).toEqual(["A", "B", "-C"])
})

it("takes the lowest of the drawn list, so a task is below each of its dependencies", () => {
  // B is over A in the plain list, and C is under A in the drawn one.
  expect(drawn("D: B C", "C: A", "B", "A")).toEqual(["B", "A", "-C", "--D"])
  // One dependency under the other: the deeper one is the lower one.
  expect(drawn("C: A B", "B: A", "A")).toEqual(["A", "-B", "--C"])
})

it("leaves a dependency of a different group out", () => {
  const [only] = tree("B: elsewhere")
  expect(only?.parent).toBeUndefined()
  expect(only?.place.level).toBe(0)
})

it("indents four levels at most", () => {
  const chain = ["G: F", "F: E", "E: D", "D: C", "C: B", "B: A", "A"]
  expect(drawn(...chain)).toEqual(["A", "-B", "--C", "---D", "----E", "----F", "----G"])
  expect(tree(...chain).map(({ parent }) => parent?.key)).toEqual([
    undefined,
    ..."ABCDEF".split(""),
  ])
})

it("joins a task past the fourth level to the row directly above it, and to no other", () => {
  const joins = (...rows: string[]) =>
    tree(...rows)
      .slice(4)
      .map(({ row, parent, place }) => [row.key, parent?.key, place.join, place.stem])
  const chain = ["E: D", "D: C", "C: B", "B: A", "A"]
  expect(joins("G: F", "F: E", ...chain)).toEqual([
    ["E", "D", "turn", true],
    ["F", "E", "straight", true],
    ["G", "F", "straight", false],
  ])
  // H also depends on E, but F and G stand between: no line can say so.
  expect(joins("G: F", "F: E", "H: E", ...chain)).toEqual([
    ["E", "D", "turn", true],
    ["F", "E", "straight", true],
    ["G", "F", "straight", false],
    ["H", undefined, undefined, false],
  ])
  // The line of the fourth level goes on past the deeper rows to Z.
  const past = tree("G: F", "F: E", ...chain, "Z: D").slice(4)
  expect(past.map(({ row, place }) => [row.key, place.through[3]])).toEqual([
    ["E", true],
    ["F", true],
    ["G", true],
    ["Z", false],
  ])
})

it("draws each task once in a list with a cycle", () => {
  expect(drawn("A: B", "B: A", "C").sort()).toEqual(["-A", "B", "C"])
})

it("carries the line of a level past the rows that stand between two of its tasks", () => {
  const places = tree("D: A", "C: B", "B: A", "A").map(({ row, place }) => [row.key, place])
  expect(places).toEqual([
    ["A", { level: 0, join: undefined, through: [], stem: true }],
    ["D", { level: 1, join: "turn", through: [true], stem: false }],
    ["B", { level: 1, join: "turn", through: [false], stem: true }],
    ["C", { level: 2, join: "turn", through: [false, false], stem: false }],
  ])
  const past = tree("D: A", "B: A", "C: D", "A").map(({ row, place }) => [row.key, place.through])
  expect(past).toEqual([
    ["A", []],
    ["D", [true]],
    ["C", [true, false]],
    ["B", [false]],
  ])
})

/** `p>A` and `b>A` are the review and the babysit of A. */
const paired = (...rows: string[]) =>
  taskTree(
    rows.map((row) => {
      const [name = "", original] = row.split(">")
      const [key = "", dependsOn = ""] = name.split(":")
      const operation = key.startsWith("p") ? ("review" as const) : ("babysit" as const)
      return {
        key,
        dependsOn: dependsOn.split(" ").filter(Boolean),
        pairedWith: original ? { key: original, operation } : undefined,
      }
    }),
  )

it("puts a review and a babysit under their original task, the review first, before its dependents", () => {
  const placed = paired("C: A", "b>A", "p>A", "A", "q>elsewhere")
  expect(placed.map(({ row, place }) => "-".repeat(place.level) + row.key)).toEqual([
    "A",
    "-p",
    "-b",
    "-C",
    "q",
  ])
  expect(placed.map(({ parent }) => parent?.key)).toEqual([undefined, "A", "A", "A", undefined])
})

it("indents a review one level under an original task at the deepest level, and joins past it", () => {
  const chain = ["F: E", "p>E", "E: D", "D: C", "C: B", "B: A", "A"]
  const placed = paired(...chain).slice(4)
  expect(placed.map(({ row, place }) => [row.key, place.level, place.join, place.stem])).toEqual([
    ["E", 4, "turn", true],
    ["p", 5, "turn", false],
    ["F", 4, "straight", false],
  ])
  // The line from E to F goes on past the review.
  expect(placed[1]?.place.through).toEqual([false, false, false, false, true])
  expect(placed[2]?.parent?.key).toBe("E")
})
