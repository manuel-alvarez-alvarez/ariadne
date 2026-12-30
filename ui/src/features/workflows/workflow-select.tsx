/**
 * A form's workflow picker: every workflow in the catalog, by name.
 *
 * Every repository runs a workflow, so its form offers real names only. The
 * New dialog has a picker of its own, where a goal can leave the choice to its
 * repository and a task can run no workflow.
 */

import { useQuery } from "@tanstack/react-query"
import type { Control, FieldPath, FieldValues } from "react-hook-form"

import type { Host } from "@/api"
import { FormSelect } from "@/components/form-select"
import { Skeleton } from "@/components/ui/skeleton"

import { workflowsQueryOptions } from "./queries"

/** The workflow a field names, or null where it is empty. */
export function pickedWorkflow(value: string): string | null {
  return value.trim() || null
}

export function WorkflowSelect<V extends FieldValues>({
  host,
  control,
  name,
  id,
  enabled,
}: {
  /** The host whose workflow catalog is offered. */
  host: Host
  control: Control<V>
  name: FieldPath<V>
  id: string
  /** Fetch the catalog only while the dialog holding this is open. */
  enabled: boolean
}) {
  const workflows = useQuery({ ...workflowsQueryOptions(host), enabled })
  if (workflows.isPending) return <Skeleton aria-label="Loading workflows" className="h-9 w-full" />
  return (
    <FormSelect
      control={control}
      name={name}
      id={id}
      options={(workflows.data ?? []).map(({ name }) => ({ value: name, label: name }))}
      placeholder="Pick a workflow"
    />
  )
}
