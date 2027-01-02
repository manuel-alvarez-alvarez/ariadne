import { z } from "zod"

import type {
  AgentAssignment,
  CreateStandaloneTaskRequest,
  TaskDto,
  UpdateTaskRequest,
  WorkflowStepDto,
} from "@/api"
import { modelRefField } from "@/features/models/model-ref"
import { parseSkillNames as parseSkills } from "@/features/skills/parse"
import { agentSteps, isShared } from "./steps"

export const taskFormSchema = z.object({
  title: z.string().trim().min(1, "Give the task a title."),
  description: z.string(),
  agents: z.array(
    z.object({
      step: z.string(),
      skills: z.string(),
      model: modelRefField(),
      effort: z.string(),
    }),
  ),
  depends_on: z.array(z.object({ task: z.string() })),
})

export type TaskFormValues = z.infer<typeof taskFormSchema>

/** The one agent of a task that an earlier release made with no workflow: it has no step. */
const NO_STEP: WorkflowStepDto = {
  id: "",
  title: "Agent",
  description: "",
  form: "agent",
  gates: [],
  ranks: [],
  skills: [],
  members: null,
  subflow: null,
}

/** The rows of the form: one for each step and member, or the one agent of a task with no step. */
export function formSteps(steps: readonly WorkflowStepDto[]) {
  return steps.length > 0 ? agentSteps(steps) : [NO_STEP]
}

export function taskToFormValues(
  task: TaskDto | undefined,
  steps: readonly WorkflowStepDto[],
): TaskFormValues {
  return {
    title: task?.title ?? "",
    description: task?.description ?? "",
    // A column with `session:` has no agent of its own, so it has no row, and a
    // parallel step has one for each member.
    agents: formSteps(steps)
      .filter((step) => !isShared(step))
      .map((step) => {
        const agent = task?.agents.find((candidate) => candidate.step === step.id)
        return {
          step: step.id,
          skills: (agent?.skills ?? step.skills).join(", "),
          model: agent?.model ?? "",
          effort: agent?.effort ?? "",
        }
      }),
    depends_on: (task?.depends_on ?? []).map((dependency) => ({ task: dependency })),
  }
}

function assignments(values: TaskFormValues): AgentAssignment[] {
  return values.agents.map((agent) => ({
    ...(agent.step ? { step: agent.step } : {}),
    skills: parseSkills(agent.skills),
    model: agent.model.trim(),
    ...(agent.effort.trim() ? { effort: agent.effort.trim() } : {}),
  }))
}

function dependsOn(values: TaskFormValues): string[] {
  return [...new Set(values.depends_on.map((row) => row.task).filter(Boolean))]
}

/**
 * The create of a subtask of `parent`, for its fan-out step `step`. The parent
 * gives the repository, the workflow, the base and the host, so the request
 * names none of them.
 */
export function toCreateSubtaskRequest(
  values: TaskFormValues,
  parent: string,
  step: string,
): CreateStandaloneTaskRequest {
  return {
    title: values.title.trim(),
    description: values.description,
    parent_id: parent,
    parent_step: step,
    agents: assignments(values),
    depends_on: dependsOn(values),
  }
}

export function toUpdateTaskRequest(values: TaskFormValues): UpdateTaskRequest {
  return {
    title: values.title.trim(),
    description: values.description,
    agents: assignments(values),
    depends_on: dependsOn(values),
  }
}
