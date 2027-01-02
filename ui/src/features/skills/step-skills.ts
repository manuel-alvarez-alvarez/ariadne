/** The skills that the agent of one step can load. */

import type { SkillDto, WorkflowStepDto } from "@/api"

/**
 * The names of the skills that can staff the agent of `step`, or the one agent
 * of a task with no workflow for null. The playbook of the orchestrator is for
 * a step with a subflow alone.
 */
export function stepSkills(
  skills: readonly SkillDto[],
  step: Pick<WorkflowStepDto, "subflow"> | null,
): string[] {
  return skills
    .filter(
      ({ seat }) =>
        seat === "task" || (seat === "orchestrator" && (step?.subflow ?? null) !== null),
    )
    .map(({ name }) => name)
}
