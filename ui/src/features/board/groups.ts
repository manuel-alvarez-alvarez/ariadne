/**
 * Which tasks the board shows, and in what order its groups and its rows go.
 *
 * Pure, and apart from `task-board.tsx`, because the order is the board's whole
 * reading order.
 */

import { type HostRow, hasEnded, type TaskRowDto, type TaskStatus } from "@/api"
import { waitsForYou } from "@/features/tasks/approval"
import { isActiveFilter, type StatusFilter } from "./filters"

/** What the board orders a group by: a task with its subtasks, or one task alone. */
export interface GroupOrder {
  /** A task of it asks for a person: a flagged agent, a wait for the approval or a failure. */
  needsAttention: boolean
  /** Its task with no shown parent is finished or cancelled. */
  terminal: boolean
  /** The newest change of a task of the group. */
  updatedAt: string
  id: string
}

/**
 * Which band a group belongs to, lowest first: what is asking for a person,
 * then what is still moving, then what is done with.
 *
 * A band rather than a full ordering because the three answer different
 * questions — the first is "what do I have to do", the second "what is
 * running", the third "what happened" — and only the first two are why the
 * board is open.
 */
function band(order: GroupOrder): number {
  if (order.needsAttention) return 0
  return order.terminal ? 2 : 1
}

/**
 * The groups in the order the board lays them out: by band, then by when a task
 * of each one last moved, newest first. The id breaks the ties, so the order is
 * total and two renders of the same board agree.
 */
export function orderGroups<G>(groups: readonly G[], orderOf: (group: G) => GroupOrder): G[] {
  const orders = new Map(groups.map((group) => [group, orderOf(group)]))
  return [...groups].sort((a, b) => {
    const x = orders.get(a)
    const y = orders.get(b)
    if (!x || !y) return 0
    const byBand = band(x) - band(y)
    if (byBand !== 0) return byBand
    return Date.parse(y.updatedAt) - Date.parse(x.updatedAt) || y.id.localeCompare(x.id)
  })
}

/** One task as the board sorts it when it stands under no parent. */
interface TaskOrder {
  task: Pick<TaskRowDto, "id" | "status" | "stalled" | "wait">
  /** One of its sessions asks for a person. */
  flagged: boolean
  /** Its last activity, the one its row shows. */
  activity: string
}

/** A flagged, waiting for its approval, failed or stalled task. */
function needsUser({ task, flagged }: TaskOrder): boolean {
  return flagged || task.status === "failed" || waitsForYou(task) || !!task.stalled
}

function isEnded({ task }: TaskOrder): boolean {
  return task.status === "finished" || task.status === "cancelled"
}

/** Newest activity first; the id breaks the ties. */
function newestFirst(a: TaskOrder, b: TaskOrder): number {
  return Date.parse(b.activity) - Date.parse(a.activity) || b.task.id.localeCompare(a.task.id)
}

/** The tasks as one flat list: by the band of each, then by newest activity. */
export function flatOrder<T extends TaskOrder>(tasks: readonly T[]): T[] {
  const bandOf = (one: T) => (needsUser(one) ? 0 : isEnded(one) ? 2 : 1)
  return [...tasks].sort((a, b) => bandOf(a) - bandOf(b) || newestFirst(a, b))
}

/** The sections of the board grouped by state, in their order. */
const SECTIONS = [
  { id: "needs-you", title: "Needs you", foldedAtFirst: false },
  { id: "working", title: "Working", foldedAtFirst: false },
  { id: "waiting", title: "Waiting", foldedAtFirst: false },
  { id: "done", title: "Done", foldedAtFirst: true },
] as const

type Section = (typeof SECTIONS)[number]

function sectionOf(one: TaskOrder): Section["id"] {
  if (needsUser(one)) return "needs-you"
  if (isEnded(one)) return "done"
  return WAITING_STATUSES.includes(one.task.status) ? "waiting" : "working"
}

/** The tasks in their sections, newest activity first; no section is empty. */
export function stateSections<T extends TaskOrder>(
  tasks: readonly T[],
): { section: Section; tasks: T[] }[] {
  const sorted = [...tasks].sort(newestFirst)
  return SECTIONS.map((section) => ({
    section,
    tasks: sorted.filter((one) => sectionOf(one) === section.id),
  })).filter(({ tasks }) => tasks.length > 0)
}

const WAITING_STATUSES: readonly TaskStatus[] = ["pending", "ready"]

/** What a board narrows its loaded tasks by. */
interface BoardCut<T> {
  statuses: StatusFilter
  /** Whether the task runs on a selected host. */
  onHost: (row: HostRow<T>) => boolean
  /** The title search. */
  query: string
}

/**
 * The tasks that the board shows in every form of `Group`, in the order of
 * `rows`: by the status filter, then by the host selection, then by the title
 * search. A task that one of the last two keeps brings the tasks above it.
 *
 * `Active` hides each ended task. Every other filter takes a whole tree by the
 * status of its task with no loaded parent.
 */
export function boardTasks<T extends TaskRowDto>(
  rows: readonly HostRow<T>[],
  { statuses, onHost, query }: BoardCut<T>,
): HostRow<T>[] {
  const above = ancestry(rows)
  const shown = rows.filter((row) => {
    if (isActiveFilter(statuses)) return !hasEnded(row.status)
    const top = above(row).at(-1) ?? row
    return statuses.length === 0 || statuses.includes(top.status)
  })
  const placed = withAncestors(shown, onHost)
  const needle = query.trim().toLowerCase()
  return needle ? withAncestors(placed, (row) => row.title.toLowerCase().includes(needle)) : placed
}

/** The rows that `keep` takes, each with the listed tasks above it. */
function withAncestors<T extends TaskRowDto>(
  rows: readonly HostRow<T>[],
  keep: (row: HostRow<T>) => boolean,
): HostRow<T>[] {
  const above = ancestry(rows)
  const kept = new Set(rows.filter(keep).flatMap((row) => [row, ...above(row)]))
  return rows.filter((row) => kept.has(row))
}

/** The listed tasks above a row, its parent first. Its own daemon lists them. */
function ancestry<T extends TaskRowDto>(
  rows: readonly HostRow<T>[],
): (row: HostRow<T>) => HostRow<T>[] {
  const listed = new Map(rows.map((row) => [`${row.host}\n${row.id}`, row]))
  const parentOf = (row: HostRow<T>) =>
    row.parent_id ? listed.get(`${row.host}\n${row.parent_id}`) : undefined
  return (row) => {
    const way: HostRow<T>[] = []
    // The daemon refuses a cycle; a list that has one still ends here.
    for (let up = parentOf(row); up && up !== row && !way.includes(up); up = parentOf(up))
      way.push(up)
    return way
  }
}
