import type { WorkflowStepDto } from "@/api"
import { stepTitle } from "./steps"

/**
 * The row of a column with `session:` in a task form: it has no model, effort
 * or skills to pick, and says whose agent works it.
 */
export function SharedColumnNote({
  step,
  steps,
}: {
  step: WorkflowStepDto
  steps: readonly WorkflowStepDto[]
}) {
  return (
    <div className="grid gap-2 sm:grid-cols-[10rem_1fr]">
      <span className="pt-0.5 text-sm font-medium">{step.title}</span>
      <span className="text-sm text-muted-foreground">
        Worked by the agent of {stepTitle(steps, step.session ?? "")}.
      </span>
    </div>
  )
}
