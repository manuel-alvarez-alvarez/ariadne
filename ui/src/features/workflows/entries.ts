import type { WorkflowDto, WorkflowEntryDto, WorkflowStepDto } from "@/api"

/** The steps among `entries`: an include stands for the steps of another workflow. */
export function stepsOf(entries: readonly WorkflowEntryDto[]): WorkflowStepDto[] {
  return entries.flatMap((entry) => (entry.form === "include" ? [] : [entry]))
}

/**
 * The steps that a task on `workflow` runs: each include replaced by the steps
 * of the workflow of `catalog` that it names, as the daemon copies them. An
 * include of no workflow of the catalog has none, and the daemon says so.
 */
export function expandedSteps(
  workflow: Pick<WorkflowDto, "name" | "steps">,
  catalog: readonly WorkflowDto[],
  path: readonly string[] = [],
): WorkflowStepDto[] {
  const way = [...path, workflow.name]
  return workflow.steps.flatMap((entry) => {
    if (entry.form !== "include") return [entry]
    const named = catalog.find(({ name }) => name === entry.workflow)
    return named && !way.includes(named.name) ? expandedSteps(named, catalog, way) : []
  })
}

/** The step titles and the included names of a workflow, joined by ` · `. */
export function stepTitles(workflow: WorkflowDto): string {
  return workflow.steps
    .map((entry) => (entry.form === "include" ? entry.workflow : entry.title))
    .join(" · ")
}
