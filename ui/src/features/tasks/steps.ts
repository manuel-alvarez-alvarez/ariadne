/**
 * A stepped goal's columns, as every screen names them.
 *
 * A goal run by a workflow carries its columns in `steps`, in order; a task of
 * it carries the id of the column it is in, and each agent the id of the
 * column it staffs. The wire only has ids, so every screen that names a column
 * asks here, and a column the goal no longer lists falls back to its id.
 */

import type { GoalDto, SessionDto, TaskDto, WorkflowStepDto } from "@/api"

/** The column an id names on the goal, if the goal has it. */
export function findStep(
  steps: readonly WorkflowStepDto[] | undefined,
  id: string | null | undefined,
): WorkflowStepDto | undefined {
  return id ? steps?.find((step) => step.id === id) : undefined
}

/** A column's title, or its id where the goal does not list it. */
export function stepTitle(steps: readonly WorkflowStepDto[] | undefined, id: string): string {
  return findStep(steps, id)?.title ?? id
}

/**
 * The column a session of seat `agent` staffs, by title — the name a step
 * agent is given in place of its seat, which is `agent` for every column and
 * says nothing on its own about which one it staffs. Undefined for any other
 * seat, and where the task is not at hand to say which column it is.
 */
export function sessionColumn(
  session: Pick<SessionDto, "seat" | "task_agent_id">,
  task: Pick<TaskDto, "agents" | "execution_context"> | undefined,
  goal: Pick<GoalDto, "steps"> | undefined,
): string | undefined {
  if (session.seat !== "agent") return undefined
  const step = task?.agents.find((agent) => agent.id === session.task_agent_id)?.step
  return step ? stepTitle(task?.execution_context?.workflow.steps ?? goal?.steps, step) : undefined
}

/** Whether a column shares the session of another column, and so has no agent of its own. */
export function isShared(step: Pick<WorkflowStepDto, "session">): boolean {
  return !!step.session
}

/**
 * The agent that works a column: its own, or for a column with `session:`
 * the agent of the column it names. Undefined where none is staffed.
 */
export function stepAgent(
  task: Pick<TaskDto, "agents">,
  step: WorkflowStepDto,
): TaskDto["agents"][number] | undefined {
  const owner = isShared(step) ? step.session : step.id
  return task.agents.find((agent) => agent.step === owner)
}
