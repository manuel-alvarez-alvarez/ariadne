/**
 * "Waits for you", wherever it is said: a task whose agent passed a step with
 * the `approved` gate, and which waits there for the user.
 *
 * Like a stall ({@link import("./stalled").STALLED_META}) it is no status: the
 * task is `in_progress` and carries its `wait` on top.
 */

import { UserRoundCheckIcon } from "lucide-react"

import type { TaskRowDto, WorkflowStepDto } from "@/api"

export const APPROVAL_META = {
  label: "Waits for you",
  hint: "The agent passed the step. Approve it or send it back.",
  badge: "bg-status-warn-soft text-status-warn-fg",
  text: "text-status-warn-fg",
  icon: UserRoundCheckIcon,
  border: "border-status-warn/40",
} as const

export function waitsForYou(task: Pick<TaskRowDto, "wait">): boolean {
  return task.wait === "approval"
}

/** Whether the user approves the step before the task leaves it. */
export function needsApproval(step: Partial<Pick<WorkflowStepDto, "gates">>): boolean {
  return step.gates?.includes("approved") ?? false
}
