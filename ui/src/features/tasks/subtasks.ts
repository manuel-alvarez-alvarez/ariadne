/**
 * The subtasks of a task, wherever a screen asks about them.
 *
 * A fan-out step is a step with a `subflow`: the steps that each subtask of it
 * runs. The task counts its subtasks by fan-out step in `subtasks`, and waits
 * for them with `wait: "subtasks"` while it is `in_progress` on that step. A
 * new subtask is taken only then, on that step
 * (`goal-and-task-lifecycle`, "Creation of a subtask").
 */

import { useQuery } from "@tanstack/react-query"

import type { Host, TaskDto, TaskRowDto, WorkflowStepDto } from "@/api"
import { stepsOf } from "@/features/workflows/entries"
import { taskQueryOptions } from "./queries"
import { findStep, taskSteps } from "./steps"

/** A task on its fan-out step, and that step: where a new subtask goes. */
export interface SubtaskPlace {
  task: TaskDto
  step: WorkflowStepDto
}

/** The steps that each subtask of a fan-out step runs. */
export function subflowSteps(step: Pick<WorkflowStepDto, "subflow">): WorkflowStepDto[] {
  return stepsOf(step.subflow ?? [])
}

/** Whether a task has a fan-out step, and so can have subtasks. */
export function hasFanOut(
  task: Pick<TaskRowDto, "subtasks">,
  steps: readonly Pick<WorkflowStepDto, "subflow">[],
): boolean {
  return (task.subtasks?.length ?? 0) > 0 || steps.some((step) => !!step.subflow)
}

/**
 * What a subtask calls its parent. `read` is the title that the host of the
 * parent gave. A worker's copy can have neither that host nor its own title for
 * the parent, and then says what its source saved.
 */
export function parentTitle(
  task: Pick<TaskDto, "parent_title" | "execution_context">,
  read: string | undefined,
): string {
  return task.parent_title ?? read ?? task.execution_context?.source_goal?.title ?? "Parent task"
}

/**
 * Where a new subtask of `task` goes: the fan-out step that the task is in
 * progress on. Null for a task on another step, or one that is not in progress.
 */
export function subtaskPlace(
  task: TaskDto | undefined,
  steps: readonly WorkflowStepDto[],
): SubtaskPlace | null {
  if (task?.status !== "in_progress") return null
  const step = findStep(steps, task.step)
  return step?.subflow ? { task, step } : null
}

/**
 * The {@link subtaskPlace} of the task `taskId` of `host`, from the cache
 * entries that the panel of the task reads. Null while they load, and with no
 * task.
 */
export function useSubtaskPlace(host: Host, taskId: string | null): SubtaskPlace | null {
  const task = useQuery({ ...taskQueryOptions(host, taskId ?? ""), enabled: !!taskId })
  return taskId ? subtaskPlace(task.data, taskSteps(task.data)) : null
}

/** The count of the subtasks of one fan-out step of a task. */
export function subtaskCount(
  task: Pick<TaskRowDto, "subtasks">,
  step: string | null | undefined,
): NonNullable<TaskRowDto["subtasks"]>[number] | undefined {
  return step ? task.subtasks?.find((count) => count.step === step) : undefined
}

/**
 * How many subtasks a task in progress waits for on its fan-out step: those
 * that are not finished, cancelled or failed. Null for a task that waits for
 * no subtask.
 */
export function awaitedSubtasks(
  task: Pick<TaskRowDto, "wait" | "step" | "subtasks">,
): number | null {
  if (task.wait !== "subtasks") return null
  const count = subtaskCount(task, task.step)
  return count ? Math.max(0, count.all - count.done - count.failed) : 0
}

/**
 * How many subtasks a cancel of the task cancels with it: each one that is not
 * finished or cancelled, a failed one too.
 */
export function openSubtasks(task: Pick<TaskRowDto, "subtasks">): number {
  return (task.subtasks ?? []).reduce((open, count) => open + count.all - count.done, 0)
}
