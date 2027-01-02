/**
 * The task status vocabulary in one place: the order the board lays statuses
 * out in, how each one is labelled and coloured, and what the *user* actor is
 * allowed to do from it.
 *
 * `canCancel` / `canRetry` mirror the transition table in
 * `crates/ariadne-core/src/state_machine.rs` for `Actor::User`: cancel from any
 * non-terminal status, retry only from `failed`. `canEdit` mirrors the store's
 * `update_task` / `set_task_dependencies` guards the same way, and `canMove`
 * the move route's refusals. Offering a
 * button the daemon answers with `illegal_transition` (or a `409`) is worse
 * than not offering it at all.
 */

import type { LucideIcon } from "lucide-react"
import {
  BanIcon,
  CircleCheckIcon,
  CirclePlayIcon,
  CircleXIcon,
  ClockIcon,
  LoaderCircleIcon,
} from "lucide-react"

import type { TaskRowDto, TaskStatus } from "@/api"

import { waitsForYou } from "./approval"

/** Pipeline columns, in the order a task moves through them. */

interface StatusMeta {
  label: string
  /** What the status means, for tooltips and empty columns. */
  hint: string
  /** Badge classes, from the status ramp in `index.css`: it carries dark mode. */
  badge: string
  /** Solid dot classes, for the board column headers. */
  dot: string
  /** The board's icon: one shape for each status, so colour is not the only carrier. */
  icon: LucideIcon
  /** The icon's text colour, from the same ramp as the dot. */
  text: string
  /** Status-colored card border, when applicable. */
  border?: string
}

/**
 * The workflow owns columns, while status says whether the task has started,
 * completed, stopped, or failed.
 */
export const TASK_STATUS_META: Record<TaskStatus, StatusMeta> = {
  pending: {
    label: "Pending",
    hint: "Waiting for its dependencies or workflow.",
    badge: "bg-status-pending-soft text-status-pending-fg",
    dot: "bg-status-pending",
    icon: ClockIcon,
    text: "text-status-pending",
  },
  ready: {
    label: "Ready",
    hint: "Ready for its workflow to start.",
    badge: "bg-status-ready-soft text-status-ready-fg",
    dot: "bg-status-ready",
    icon: CirclePlayIcon,
    text: "text-status-ready",
  },
  in_progress: {
    label: "In progress",
    hint: "A workflow column is running.",
    badge: "bg-status-active-soft text-status-active-fg",
    dot: "bg-status-active",
    icon: LoaderCircleIcon,
    text: "text-status-active",
  },
  finished: {
    label: "Finished",
    hint: "The workflow completed.",
    badge: "bg-status-done-soft text-status-done-fg",
    dot: "bg-status-done",
    icon: CircleCheckIcon,
    text: "text-status-done",
    border: "border-status-done/40",
  },
  cancelled: {
    label: "Cancelled",
    hint: "Cancelled by the user.",
    badge: "bg-muted text-muted-foreground",
    dot: "bg-muted-foreground/60",
    icon: BanIcon,
    text: "text-muted-foreground",
    border: "border-muted-foreground/40",
  },
  failed: {
    label: "Failed",
    hint: "Unrecoverable failure; the user can retry it.",
    badge: "bg-status-danger-soft text-status-danger-fg",
    dot: "bg-status-danger",
    icon: CircleXIcon,
    text: "text-status-danger",
    border: "border-status-danger/40",
  },
}

/**
 * How loudly each status asks for a person, lowest first.
 *
 * A failure is waiting for a decision, then active workflow work, then tasks
 * that have not started, and finally completed work.
 */
const ATTENTION_RANK = {
  failed: 0,
  in_progress: 1,
  ready: 2,
  pending: 3,
  finished: 4,
  cancelled: 5,
} as const satisfies Record<TaskStatus, number>

/**
 * Orders a list of tasks by how much they want to be looked at: what needs the
 * user first, most recently touched first within the same status.
 */
export function compareByAttention(a: TaskRowDto, b: TaskRowDto): number {
  // A stalled agent and a wait for the user will not resolve themselves,
  // whatever status the task is parked in.
  const asks = (task: TaskRowDto) => !!task.stalled || waitsForYou(task)
  if (asks(a) !== asks(b)) return asks(a) ? -1 : 1
  const rank = ATTENTION_RANK[a.status] - ATTENTION_RANK[b.status]
  return rank !== 0 ? rank : Date.parse(b.updated_at) - Date.parse(a.updated_at)
}

/**
 * Terminal statuses are frozen: nothing, and nobody, moves a task out of them.
 *
 * `failed` is not one of them — the user can retry it, and a task waiting for
 * that decision is still one an agent may be started on again.
 */
function isTerminalTaskStatus(status: TaskStatus): boolean {
  return status === "finished" || status === "cancelled"
}

/** The user may cancel anything that has not reached a terminal status. */
export function canCancel(status: TaskStatus): boolean {
  return !isTerminalTaskStatus(status)
}

/** Retry is the one transition the user actor owns besides cancel: failed -> ready. */
export function canRetry(status: TaskStatus): boolean {
  return status === "failed"
}

/**
 * A task moves to another host only while nothing runs it: pending, ready or
 * failed, with no agent that has a live session.
 */
export function canMove(task: Pick<TaskRowDto, "status" | "running">): boolean {
  const waits = task.status === "pending" || task.status === "ready" || task.status === "failed"
  return waits && !task.running
}

/** Editing is available before workflow work begins. */
export function canEdit(status: TaskStatus): boolean {
  return status === "pending" || status === "ready"
}
