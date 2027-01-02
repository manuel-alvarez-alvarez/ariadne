import {
  type AgentAssignment,
  type CreateStandaloneTaskRequest,
  LOCAL_HOST,
  type WorkflowStepDto,
} from "@/api"
import { parseSkillNames as parseSkills } from "@/features/skills/parse"
import { agentSteps, isShared } from "./steps"

/** The workflow field's value for a task that runs no workflow. */
export const NO_WORKFLOW = "-"

/** One agent of the task: a column's, or the only one, whose `step` is empty. */
interface StaffedAgent {
  step: string
  /** Comma-separated names. */
  skills: string
  model: string
  effort: string
}

interface StandaloneTaskValues {
  /** Left out, the daemon names the task from its description. */
  title?: string
  description: string
  repo_id: string
  workflow: string
  /** Left out, the task uses the base branch of its repository. */
  base_branch?: string
  host: string
  agents: StaffedAgent[]
}

/**
 * The staffing rows of a workflow's columns, or the one row of no workflow. A
 * column with `session:` has no agent of its own, so it has no row, and a parallel
 * step has one for each member.
 */
export function staffingRows(steps: readonly WorkflowStepDto[] | null): StaffedAgent[] {
  if (steps === null) return [{ step: "", skills: "", model: "", effort: "" }]
  return agentSteps(steps)
    .filter((step) => !isShared(step))
    .map((step) => ({
      step: step.id,
      skills: step.skills.join(", "),
      model: "",
      effort: "",
    }))
}

export function toCreateStandaloneTaskRequest(
  values: StandaloneTaskValues,
): CreateStandaloneTaskRequest {
  const workflow = values.workflow === NO_WORKFLOW ? null : values.workflow
  const agents: AgentAssignment[] = values.agents.map((agent) => ({
    ...(workflow ? { step: agent.step } : {}),
    skills: parseSkills(agent.skills),
    model: agent.model.trim(),
    ...(agent.effort.trim() ? { effort: agent.effort.trim() } : {}),
  }))
  return {
    ...(values.title ? { title: values.title } : {}),
    description: values.description,
    repo_id: values.repo_id,
    ...(values.base_branch ? { base_branch: values.base_branch } : {}),
    ...(workflow ? { workflow } : {}),
    agents,
    ...(values.host && values.host !== LOCAL_HOST ? { host: values.host } : {}),
  }
}
