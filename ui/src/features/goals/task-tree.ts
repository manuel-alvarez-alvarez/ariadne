/**
 * The tasks of one group of the board as a tree: a task stands under a task it
 * depends on, and a review or babysit under its original task.
 *
 * A task with more than one dependency in the group stands under the lowest of
 * them in the drawn list, so it is below every one of them. That place depends
 * on where each dependency stands itself, so a task is placed after them. A
 * task placed later goes between others and never changes their order, so what
 * was the lowest stays the lowest.
 *
 * The indent stops at the fourth level. A deeper task stands at that level too,
 * joined by a straight line to its dependency where that is the row directly
 * above. Where other rows stand between, no line can show the join, so the
 * task has no `parent` and its mark counts the dependency.
 *
 * A review or babysit stands one level under its original task, also past the
 * fourth, before the tasks that depend on that task: the review first. Those
 * rows stand between no dependency and its dependent.
 */

import type { TreePlace } from "@/features/tasks/tree-lines"
import type { PrOperation } from "./pairs"

/** The indent grows no further than this; a deeper task stands at this level. */
const DEEPEST = 4

interface TreeTask {
  key: string
  /** The keys of the tasks it depends on, of this group or not. */
  dependsOn: readonly string[]
  /** The original task of a review or babysit, of this group or not. */
  pairedWith?: { key: string; operation: PrOperation }
}

/** The order of the rows under one original task. */
const OPERATIONS: readonly PrOperation[] = ["review", "babysit"]

export interface Placed<T> {
  row: T
  /** The task it stands under, where a line joins the two. */
  parent?: T
  place: TreePlace
}

export function taskTree<T extends TreeTask>(rows: readonly T[]): Placed<T>[] {
  const indexOf = new Map(rows.map((row, index) => [row.key, index]))
  // The way to each task from the top of its tree, as indexes into `rows`. Two
  // ways compare as the two tasks stand in the list.
  const ways = new Map<number, number[]>()
  const placing = new Set<number>()
  const wayTo = (index: number): number[] => {
    const known = ways.get(index)
    if (known) return known
    placing.add(index)
    const way = pairedWay(index) ?? [...lowestDependency(index), index]
    placing.delete(index)
    ways.set(index, way)
    return way
  }
  const lowestDependency = (index: number): number[] => {
    let lowest: number[] = []
    for (const key of rows[index]?.dependsOn ?? []) {
      const dependency = indexOf.get(key)
      // The daemon refuses a cycle; a list that has one still draws each task.
      if (dependency === undefined || placing.has(dependency)) continue
      const way = wayTo(dependency)
      if (compareWays(way, lowest) > 0) lowest = way
    }
    return lowest
  }
  // A step below zero stands over every dependent of the original task.
  const pairedWay = (index: number): number[] | undefined => {
    const pair = rows[index]?.pairedWith
    const original = pair && indexOf.get(pair.key)
    if (!pair || original === undefined || placing.has(original)) return undefined
    const rank = OPERATIONS.indexOf(pair.operation) - OPERATIONS.length
    return [...wayTo(original), rank * rows.length + index]
  }
  const placed = rows
    .map((row, index) => ({ row, way: wayTo(index) }))
    .sort((a, b) => compareWays(a.way, b.way))
  const paired = (way: readonly number[]) => (way.at(-1) ?? 0) < 0
  const indexAt = (step: number) => ((step % rows.length) + rows.length) % rows.length
  // The last task over each place that is no review or babysit.
  let above: number | undefined
  const nodes = placed.map(({ way }): TreeNode => {
    const depth = way.length - 1
    if (paired(way)) return { level: Math.min(depth - 1, DEEPEST) + 1, join: "turn" }
    const over = above
    above = way.at(-1)
    if (depth <= DEEPEST) return { level: depth, join: depth > 0 ? "turn" : undefined }
    return { level: DEEPEST, join: over === way.at(-2) ? "straight" : undefined }
  })
  const places = treePlaces(nodes)
  return placed.map(({ row, way }, index) => ({
    row,
    parent: nodes[index]?.join ? rows[indexAt(way.at(-2) as number)] : undefined,
    place: places[index] as TreePlace,
  }))
}

/** Which of two ways stands higher in the list; a task stands over those under it. */
function compareWays(a: readonly number[], b: readonly number[]): number {
  const fork = a.findIndex((index, at) => index !== b[at])
  if (fork < 0 || fork === b.length) return a.length - b.length
  return (a[fork] as number) - (b[fork] as number)
}

type TreeNode = Pick<TreePlace, "level" | "join">

/** The lines of each row, from the levels and the joins of the rows down the list. */
function treePlaces(nodes: readonly TreeNode[]): TreePlace[] {
  // Read from the last row up: for each level, whether a line of that level
  // reaches a row below this one, with no row of a lower level between them.
  let below: boolean[] = []
  return [...nodes]
    .reverse()
    .map(({ level, join }): TreePlace => {
      const place = {
        level,
        join,
        through: Array.from({ length: level }, (_, at) => below[at + 1] ?? false),
        stem: below[level + 1] ?? false,
      }
      below = below.slice(0, level + 1)
      if (join === "turn") below[level] = true
      if (join === "straight") below[level + 1] = true
      return place
    })
    .reverse()
}
