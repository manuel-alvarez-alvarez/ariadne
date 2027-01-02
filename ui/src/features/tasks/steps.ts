/**
 * A stepped goal's columns, as every screen names them.
 *
 * A goal run by a workflow carries its columns in `steps`, in order; a task of
 * it carries the id of the column it is in, and each agent the id of the
 * column it staffs. The wire only has ids, so every screen that names a column
 * asks here, and a column the goal no longer lists falls back to its id.
 */

import type { GoalDto, SessionDto, TaskDto, TaskRowDto, WorkflowStepDto } from "@/api"

/**
 * A column as a task's track draws it. The list row of a task with no goal
 * has its columns without their descriptions.
 */
export type TrackStep = Pick<WorkflowStepDto, "id" | "title" | "session"> & {
  gates?: WorkflowStepDto["gates"]
  description?: string
  /** The members of a parallel step, in the order of its list. */
  members?: readonly Pick<WorkflowStepDto, "id" | "title">[] | null
}

/** The columns, each with the description that only the whole task has. */
export function describedSteps(
  steps: readonly TrackStep[],
  task: TaskDto | undefined,
): readonly TrackStep[] {
  const whole = task?.execution_context?.workflow.steps ?? task?.steps
  return steps.map((step) =>
    step.description === undefined ? (findStep(whole, step.id) ?? step) : step,
  )
}

/**
 * The one agent of a task with no workflow, whose step is empty. The list row
 * of a daemon older than the row's `agent` field has none; the whole task has.
 */
export function soloAgent(task: TaskRowDto, whole: TaskDto | undefined): TaskRowDto["agent"] {
  return task.agent ?? whole?.agents.find((agent) => !agent.step)
}

/** The column an id names on the goal, if the goal has it. */
export function findStep<S extends Pick<WorkflowStepDto, "id">>(
  steps: readonly S[] | undefined,
  id: string | null | undefined,
): S | undefined {
  return id ? steps?.find((step) => step.id === id) : undefined
}

/** A column, or the member of a parallel step, by its id. An agent names either. */
function findPart(
  steps: readonly Pick<TrackStep, "id" | "title" | "members">[] | undefined,
  id: string,
): Pick<TrackStep, "title"> | undefined {
  return (
    findStep(steps, id) ??
    findStep(
      steps?.flatMap((step) => step.members ?? []),
      id,
    )
  )
}

/** The title of a column or of a member, or its id where the goal does not list it. */
export function stepTitle(
  steps: readonly Pick<TrackStep, "id" | "title" | "members">[] | undefined,
  id: string,
): string {
  return findPart(steps, id)?.title ?? id
}

/**
 * The columns with each parallel step replaced by its members, which are what
 * an agent works: the rows of a form and of the usage of a task.
 */
export function agentSteps(steps: readonly WorkflowStepDto[]): WorkflowStepDto[]
export function agentSteps(steps: readonly TrackStep[]): TrackStep[]
export function agentSteps(steps: readonly TrackStep[]): TrackStep[] {
  return steps.flatMap(
    (step) => step.members?.map((member) => ({ ...step, members: null, ...member })) ?? [step],
  )
}

/**
 * The column a session of seat `agent` staffs, by title — the name a step
 * agent is given in place of its seat, which is `agent` for every column and
 * says nothing on its own about which one it staffs. Undefined for any other
 * seat. The title is the goal's, or the one of the task's own columns, and the
 * column's id where neither is at hand.
 */
export function sessionColumn(
  session: Pick<SessionDto, "seat" | "step">,
  task: { steps?: Parameters<typeof findPart>[0] } | undefined,
  goal: Pick<GoalDto, "steps"> | undefined,
): string | undefined {
  if (session.seat !== "agent" || !session.step) return undefined
  return (
    (findPart(goal?.steps, session.step) ?? findPart(task?.steps, session.step))?.title ??
    session.step
  )
}

/**
 * The columns a whole task is drawn by: those it runs, else its own where it
 * has no goal, else its goal's.
 */
export function taskSteps(task: TaskDto | undefined, goal: GoalDto | undefined): WorkflowStepDto[] {
  return (
    task?.execution_context?.workflow.steps ??
    (task && !task.goal_id ? task.steps : goal?.steps) ??
    []
  )
}

/** Whether only the goal of the task has the columns {@link taskSteps} answers. */
export function stepsNeedGoal(task: TaskDto | undefined): boolean {
  return task !== undefined && !task.execution_context && !!task.goal_id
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
  step: Pick<WorkflowStepDto, "id" | "session">,
): TaskDto["agents"][number] | undefined {
  const owner = isShared(step) ? step.session : step.id
  return task.agents.find((agent) => agent.step === owner)
}

export type StepState = "done" | "current" | "ahead"

/** Where the step at `index` is, for a task on the step at `current`. */
export function stepState(
  task: Pick<TaskRowDto, "status">,
  index: number,
  current: number,
): StepState {
  if (task.status === "finished") return "done"
  if (current < 0) return "ahead"
  if (index < current) return "done"
  return index === current ? "current" : "ahead"
}

/** Where a member of a parallel step is: as a step, or failed. */
export type MemberState = StepState | "failed"

const MEMBER_STATE = { running: "current", completed: "done", failed: "failed" } as const

/**
 * The state of a member of a parallel step that is itself in `state`. The task
 * says it for the step it is on alone: a member of another one is as its step.
 */
export function memberState(
  task: Pick<TaskRowDto, "members">,
  member: string,
  state: StepState,
): MemberState {
  const status = task.members?.find(({ id }) => id === member)?.status
  return state === "current" && status ? MEMBER_STATE[status] : state
}
