/**
 * The tasks of one group of the board as a tree: a task stands under a task it
 * depends on.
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
 */

import type { TreePlace } from "@/features/tasks/tree-lines"

/** The indent grows no further than this; a deeper task stands at this level. */
const DEEPEST = 4

interface TreeTask {
  key: string
  /** The keys of the tasks it depends on, of this group or not. */
  dependsOn: readonly string[]
}

export interface Placed<T> {
  row: T
  /** The dependency it stands under, where a line joins the two. */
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
    let lowest: number[] = []
    for (const key of rows[index]?.dependsOn ?? []) {
      const dependency = indexOf.get(key)
      // The daemon refuses a cycle; a list that has one still draws each task.
      if (dependency === undefined || placing.has(dependency)) continue
      const way = wayTo(dependency)
      if (compareWays(way, lowest) > 0) lowest = way
    }
    placing.delete(index)
    const way = [...lowest, index]
    ways.set(index, way)
    return way
  }
  const placed = rows
    .map((row, index) => ({ row, way: wayTo(index) }))
    .sort((a, b) => compareWays(a.way, b.way))
  const nodes = placed.map(({ way }, at): TreeNode => {
    const depth = way.length - 1
    if (depth <= DEEPEST) return { level: depth, join: depth > 0 ? "turn" : undefined }
    const above = placed[at - 1]?.way.at(-1) === way.at(-2)
    return { level: DEEPEST, join: above ? "straight" : undefined }
  })
  const places = treePlaces(nodes)
  return placed.map(({ row, way }, index) => ({
    row,
    parent: nodes[index]?.join && rows[way.at(-2) ?? -1],
    place: places[index] as TreePlace,
  }))
}

/** Which of two ways stands higher in the list; a task stands over those under it. */
function compareWays(a: readonly number[], b: readonly number[]): number {
  const fork = a.findIndex((index, at) => index !== b[at])
  if (fork < 0) return a.length - b.length
  return (a[fork] as number) - (b[fork] ?? -1)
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
