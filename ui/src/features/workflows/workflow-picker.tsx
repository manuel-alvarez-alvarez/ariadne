/**
 * The workflow picker of the New dialog: each workflow of the catalog with its
 * name, its description and the titles of its steps. One whose document does
 * not parse is disabled and gives the reason. The trigger is one line, the
 * name alone, and the list is as wide as its texts need.
 */

import type { WorkflowDto } from "@/api"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"

import { expandedSteps } from "./entries"

export function WorkflowPicker({
  id,
  workflows,
  value,
  onChange,
}: {
  id: string
  workflows: readonly WorkflowDto[]
  /** The name of a workflow, or `""` for none yet. */
  value: string
  onChange: (name: string) => void
}) {
  return (
    <Select
      value={value || null}
      onValueChange={(next, { reason }) => {
        // Base UI puts the first value it had back when the list loses the
        // current one. Nobody picked that, so the value stays.
        const listed = workflows.some(({ name }) => name === value)
        if (next === null || (reason === "none" && !listed)) return
        onChange(next)
      }}
    >
      <SelectTrigger
        id={id}
        // A name too long for the row ends in an ellipsis.
        className="w-full *:data-[slot=select-value]:block *:data-[slot=select-value]:truncate"
      >
        <SelectValue placeholder="Pick a workflow" />
      </SelectTrigger>
      <SelectContent
        alignItemWithTrigger={false}
        align="start"
        className="w-max max-w-[min(28rem,var(--available-width))] min-w-(--anchor-width)"
      >
        {workflows.map((workflow) => (
          <SelectItem
            key={workflow.name}
            value={workflow.name}
            label={workflow.name}
            disabled={Boolean(workflow.invalid)}
          >
            <span className="flex min-w-0 flex-1 flex-col gap-0.5 wrap-anywhere whitespace-normal">
              <span data-slot="option-label">{workflow.name}</span>
              <WorkflowNotes workflow={workflow} catalog={workflows} />
            </span>
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  )
}

function WorkflowNotes({
  workflow,
  catalog,
}: {
  workflow: WorkflowDto
  catalog: readonly WorkflowDto[]
}) {
  const notes = workflow.invalid
    ? [`Line ${workflow.invalid.line}: ${workflow.invalid.message}`]
    : [
        workflow.description,
        expandedSteps(workflow, catalog)
          .map((step) => step.title)
          .join(" · "),
      ]
  return notes.map((note) =>
    note ? (
      <span key={note} className="text-xs leading-snug text-muted-foreground">
        {note}
      </span>
    ) : null,
  )
}
