import type { WorkflowDto, WorkflowEntryDto, WorkflowStepDto } from "@/api"

/** The steps among `entries`: an include stands for the steps of another workflow. */
export function stepsOf(entries: readonly WorkflowEntryDto[]): WorkflowStepDto[] {
  return entries.flatMap((entry) => (entry.form === "include" ? [] : [entry]))
}

/** The step titles and the included names of a workflow, joined by ` · `. */
export function stepTitles(workflow: WorkflowDto): string {
  return workflow.steps
    .map((entry) => (entry.form === "include" ? entry.workflow : entry.title))
    .join(" · ")
}
