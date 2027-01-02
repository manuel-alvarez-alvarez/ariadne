import { useQuery } from "@tanstack/react-query"
import { PlusIcon } from "lucide-react"
import { useState } from "react"
import { useBlocker, useSearchParams } from "react-router-dom"

import { ConfirmDialog } from "@/components/confirm-dialog"
import { EmptyState } from "@/components/empty-state"
import { EntityCombobox } from "@/components/entity-combobox"
import { ErrorState } from "@/components/error-state"
import { HeaderButton } from "@/components/header-button"
import { LocalNote } from "@/components/local-note"
import { PageHeader } from "@/components/page-header"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Skeleton } from "@/components/ui/skeleton"
import { WORKFLOW_PARAM } from "@/routes/paths"

import { CreateWorkflowDialog } from "./create-workflow-dialog"
import { stepTitles } from "./entries"
import { workflowsQueryOptions } from "./queries"
import { WorkflowEditor } from "./workflow-editor"

export function WorkflowsPage() {
  const [createOpen, setCreateOpen] = useState(false)
  const [search, setSearch] = useSearchParams()
  const selectedName = search.get(WORKFLOW_PARAM)
  const workflows = useQuery(workflowsQueryOptions("local"))
  const selected = workflows.data?.find((workflow) => workflow.name === selectedName)
  const [dirty, setDirty] = useState(false)
  const blocker = useBlocker(dirty)
  function select(name: string) {
    const next = new URLSearchParams(search)
    next.set(WORKFLOW_PARAM, name)
    setSearch(next)
  }
  function clearSelection() {
    const next = new URLSearchParams(search)
    next.delete(WORKFLOW_PARAM)
    setSearch(next, { replace: true })
  }
  return (
    <div className="flex h-full min-h-0 flex-col gap-4">
      <PageHeader
        title="Workflows"
        description="The ordered columns that move a task from work through its required checks."
        filters={
          workflows.isError
            ? []
            : [
                {
                  id: "document",
                  active: selectedName !== null,
                  control: workflows.isPending ? (
                    <Skeleton aria-label="Loading workflows" className="h-8 w-64" />
                  ) : (
                    <EntityCombobox
                      id="workflow-combobox"
                      label="Workflow"
                      className="w-64 sm:w-64"
                      entityLabel="workflow"
                      placeholder="Select a workflow…"
                      selectedName={selectedName}
                      onSelect={select}
                      entities={workflows.data.map((workflow) => ({
                        name: workflow.name,
                        details: workflow.invalid
                          ? `Line ${workflow.invalid.line}: ${workflow.invalid.message}`
                          : workflow.description || stepTitles(workflow),
                        builtin: workflow.builtin,
                        badge: workflow.invalid ? (
                          <Badge variant="destructive">no new task can run</Badge>
                        ) : undefined,
                      }))}
                    />
                  ),
                },
              ]
        }
        actions={
          <HeaderButton
            // Save is the one filled button while the document has changes.
            variant={dirty ? "outline" : "default"}
            icon={<PlusIcon />}
            label="New workflow"
            onClick={() => setCreateOpen(true)}
          />
        }
      />
      <LocalNote />
      {workflows.isPending ? (
        <Skeleton className="min-h-0 flex-1" />
      ) : workflows.isError ? (
        <ErrorState
          title="Could not load workflows"
          error={workflows.error}
          onRetry={() => void workflows.refetch()}
          showIcon
        />
      ) : (
        <div className="flex min-h-0 flex-1 flex-col gap-4">
          <section aria-label="Selected workflow" className="flex min-h-0 min-w-0 flex-1 flex-col">
            {selected ? (
              <WorkflowEditor
                key={selected.name}
                workflow={selected}
                onDeleted={clearSelection}
                onDirtyChange={setDirty}
              />
            ) : selectedName ? (
              <EmptyState
                emphasis="quiet"
                className="my-auto"
                title="No workflow by that name."
                action={
                  <Button variant="outline" size="sm" onClick={clearSelection}>
                    Clear selection
                  </Button>
                }
              />
            ) : (
              <EmptyState
                emphasis="quiet"
                className="my-auto"
                title="Select a workflow, or write one."
              />
            )}
          </section>
        </div>
      )}
      <CreateWorkflowDialog
        open={createOpen}
        onOpenChange={setCreateOpen}
        onCreated={(workflow) => select(workflow.name)}
      />
      <ConfirmDialog
        open={blocker.state === "blocked"}
        onClose={() => {
          if (blocker.state === "blocked") blocker.reset()
        }}
        title="Discard changes?"
        description="This workflow has unsaved changes. Leaving now drops them."
        confirmLabel="Discard"
        dismissLabel="Keep editing"
        destructive
        onConfirm={() => {
          if (blocker.state === "blocked") blocker.proceed()
        }}
      />
    </div>
  )
}
