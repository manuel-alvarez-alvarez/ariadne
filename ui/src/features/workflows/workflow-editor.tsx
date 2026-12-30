import { RefreshCwIcon, Trash2Icon, Undo2Icon } from "lucide-react"
import { useEffect, useRef, useState } from "react"
import { toast } from "sonner"

import type { WorkflowDto } from "@/api"
import { ConfirmDialog } from "@/components/confirm-dialog"
import { DocumentEditor } from "@/components/document-editor"
import { EditorActions } from "@/components/editor-actions"
import { Alert, AlertAction, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Field, FieldLabel } from "@/components/ui/field"
import { describeError } from "@/lib/format"

import { useDeleteWorkflow, useResetWorkflow, useUpdateWorkflow } from "./queries"
import { useWorkflowEditing } from "./use-workflow-editing"
import { workflowLanguage } from "./workflow-language"
import { WorkflowPreview } from "./workflow-preview"

export function WorkflowEditor({
  workflow,
  onDeleted,
  onDirtyChange,
}: {
  workflow: WorkflowDto
  onDeleted: () => void
  onDirtyChange?: (dirty: boolean) => void
}) {
  const [document, setDocument] = useState(workflow.document)
  const [changedElsewhere, setChangedElsewhere] = useState(false)
  const [confirmReset, setConfirmReset] = useState(false)
  const [confirmDelete, setConfirmDelete] = useState(false)
  const control = useRef<HTMLButtonElement | null>(null)
  const name = useRef(workflow.name)
  const synced = useRef(workflow.document)
  const saving = useRef<string | null>(null)
  const draft = useRef(document)
  draft.current = document
  const update = useUpdateWorkflow()
  const reset = useResetWorkflow()
  const remove = useDeleteWorkflow()
  const { parsed, problems, extensions } = useWorkflowEditing(document)

  useEffect(() => {
    if (workflow.name !== name.current) {
      name.current = workflow.name
      synced.current = workflow.document
      saving.current = null
      setDocument(workflow.document)
      setChangedElsewhere(false)
      return
    }
    if (workflow.document === synced.current) return
    if (saving.current === workflow.document) {
      synced.current = workflow.document
      saving.current = null
      return
    }
    if (draft.current === synced.current) {
      synced.current = workflow.document
      setDocument(workflow.document)
    } else setChangedElsewhere(true)
  }, [workflow.name, workflow.document])

  const dirty = document !== workflow.document
  useEffect(() => {
    onDirtyChange?.(dirty)
    return () => onDirtyChange?.(false)
  }, [dirty, onDirtyChange])
  function loadRow() {
    synced.current = workflow.document
    setDocument(workflow.document)
    setChangedElsewhere(false)
  }

  function save() {
    saving.current = document
    update.mutate(
      { name: workflow.name, body: { document } },
      {
        onError: (error) => {
          saving.current = null
          toast.error("Could not save workflow", { description: describeError(error) })
        },
      },
    )
  }

  return (
    <div className="grid min-h-0 flex-1 grid-cols-2 gap-4">
      <EditorActions
        documentId="workflow-document"
        dirty={dirty}
        saving={update.isPending}
        onSave={save}
        onDiscard={loadRow}
        controlRef={control}
        menuLabel="More workflow actions"
        action={
          workflow.builtin
            ? {
                label: "Reset",
                icon: <Undo2Icon />,
                disabled: reset.isPending,
                onSelect: () => setConfirmReset(true),
              }
            : {
                label: "Delete",
                icon: <Trash2Icon />,
                destructive: true,
                onSelect: () => setConfirmDelete(true),
              }
        }
      />
      <section aria-label="Workflow editor" className="flex min-h-0 min-w-0 flex-col gap-4">
        {changedElsewhere ? (
          <Alert>
            <RefreshCwIcon />
            <AlertTitle>This workflow changed elsewhere</AlertTitle>
            <AlertDescription>
              Your edits are kept here. Load the new version to see it.
            </AlertDescription>
            <AlertAction>
              <Button size="sm" variant="outline" onClick={loadRow}>
                Load new version
              </Button>
            </AlertAction>
          </Alert>
        ) : null}
        <Field className="flex min-h-0 flex-1 flex-col">
          <div className="flex items-baseline gap-2">
            <FieldLabel id="workflow-document-label" htmlFor="workflow-document">
              Document
            </FieldLabel>
            <Badge variant={workflow.builtin ? "secondary" : "outline"}>
              {workflow.builtin ? "shipped" : "yours"}
            </Badge>
          </div>
          <DocumentEditor
            id="workflow-document"
            labelId="workflow-document-label"
            value={document}
            onChange={setDocument}
            language={workflowLanguage}
            problems={problems}
            extensions={extensions}
          />
        </Field>
        {update.error ? (
          <p role="alert" className="text-destructive text-sm">
            {describeError(update.error)}
          </p>
        ) : null}
      </section>
      <WorkflowPreview parsed={parsed} />
      <ConfirmDialog
        open={confirmReset}
        onClose={() => setConfirmReset(false)}
        finalFocus={control}
        title={`Reset ${workflow.name}?`}
        description="Discard this workflow document and restore the shipped version."
        confirmLabel="Reset"
        pending={reset.isPending}
        error={reset.error}
        onConfirm={() =>
          reset.mutate(workflow.name, {
            onSuccess: () => setConfirmReset(false),
            onError: (error) =>
              toast.error("Could not reset workflow", { description: describeError(error) }),
          })
        }
      />
      <ConfirmDialog
        open={confirmDelete}
        onClose={() => setConfirmDelete(false)}
        finalFocus={control}
        title={`Delete ${workflow.name}?`}
        description="Delete this workflow permanently."
        confirmLabel="Delete"
        destructive
        pending={remove.isPending}
        error={remove.error}
        onConfirm={() =>
          remove.mutate(workflow.name, {
            onSuccess: () => {
              onDirtyChange?.(false)
              onDeleted()
            },
            onError: (error) =>
              toast.error("Could not delete workflow", { description: describeError(error) }),
          })
        }
      />
    </div>
  )
}
