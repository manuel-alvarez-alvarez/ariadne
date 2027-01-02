import {
  type AgentAssignment,
  type CreateStandaloneTaskRequest,
  LOCAL_HOST,
  type WorkflowStepDto,
} from "@/api"
import { parseSkillNames as parseSkills } from "@/features/skills/parse"
import { agentSteps, isShared } from "./steps"

/** The agent of one step, or of one member of a parallel step. */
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
  /** The issue that the task came from. */
  issue_url?: string
  repo_id: string
  workflow: string
  /** Left out, the task uses the base branch of its repository. */
  base_branch?: string
  host: string
  agents: StaffedAgent[]
}

/**
 * The staffing rows of a workflow's columns. A
 * column with `session:` has no agent of its own, so it has no row, and a parallel
 * step has one for each member.
 */
export function staffingRows(steps: readonly WorkflowStepDto[]): StaffedAgent[] {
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
  const agents: AgentAssignment[] = values.agents.map((agent) => ({
    step: agent.step,
    skills: parseSkills(agent.skills),
    model: agent.model.trim(),
    ...(agent.effort.trim() ? { effort: agent.effort.trim() } : {}),
  }))
  return {
    ...(values.title ? { title: values.title } : {}),
    description: values.description,
    ...(values.issue_url ? { issue_url: values.issue_url } : {}),
    repo_id: values.repo_id,
    ...(values.base_branch ? { base_branch: values.base_branch } : {}),
    workflow: values.workflow,
    agents,
    ...(values.host && values.host !== LOCAL_HOST ? { host: values.host } : {}),
  }
}
