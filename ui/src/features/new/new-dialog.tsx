/**
 * "New": the one dialog that creates a task, from a description, a repository
 * and a workflow. There is no title field: the daemon names the task from its
 * description, except for an issue, whose own title is sent.
 *
 * The settings open on what the last create was made with, and the workflow on
 * the default of the repository, so a description and ⌘Enter are enough. What a
 * value is, and why, is `use-new-form.ts`. The dialog holds only the description
 * and the edits: a filled setting is no edit, so an untouched dialog closes with
 * no question.
 *
 * A missing setting is named above the buttons and stops the create. The
 * daemon validates the rest, and its refusal keeps the dialog open as it is.
 */

import { CopyCheckIcon } from "lucide-react"
import { type ReactNode, type RefObject, useEffect, useRef, useState } from "react"
import { Link } from "react-router-dom"
import { toast } from "sonner"

import { ApiError, LOCAL_HOST } from "@/api"
import { ErrorState } from "@/components/error-state"
import {
  FormDialog,
  FormDialogBody,
  FormDialogContent,
  submitOnChord,
} from "@/components/form-dialog"
import { HostName } from "@/components/host-label"
import { HostSelect } from "@/components/host-select"
import { IconButton } from "@/components/icon-button"
import { MarkdownField } from "@/components/markdown-field"
import { Button } from "@/components/ui/button"
import { Field, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Skeleton } from "@/components/ui/skeleton"
import { RepositoryCombobox } from "@/features/board/repository-combobox"
import { PinPicker } from "@/features/models/pin-picker"
import { NoRepositories } from "@/features/repositories/no-repositories"
import { SkillsField } from "@/features/skills/skills-input"
import { useCreateStandaloneTask } from "@/features/tasks/queries"
import { SharedColumnNote } from "@/features/tasks/shared-column-note"
import { toCreateStandaloneTaskRequest } from "@/features/tasks/standalone-task-values"
import { agentSteps, isShared } from "@/features/tasks/steps"
import { WorkflowPicker } from "@/features/workflows/workflow-picker"
import { useHostFilter } from "@/hooks/use-host-filter"
import { paths } from "@/routes/paths"
import { useSettingsStore } from "@/stores/settings"

import {
  type AgentRow,
  type Edits,
  isEdited,
  list,
  pinForAll,
  usableHost,
  withHost,
  withRows,
} from "./choices"
import type { IssueStart } from "./open-new-context"
import { choicesOf, type NewForm, useNewForm } from "./use-new-form"

const NO_EDITS: Edits = { agents: {} }

export function NewDialog({
  open,
  onOpenChange,
  issue,
  finalFocus,
  onCreated,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  issue?: IssueStart
  finalFocus?: RefObject<HTMLButtonElement | null>
  /** Takes the id of the new task, which is always one of `local`. */
  onCreated: (task: string) => void
}) {
  const [description, setDescription] = useState(issue?.description ?? "")
  const [edits, setEdits] = useState(NO_EDITS)
  /** What the last "Use for all steps" left as it was. */
  const [copyNote, setCopyNote] = useState<string | null>(null)
  const descriptionRef = useRef<HTMLTextAreaElement>(null)
  const createTask = useCreateStandaloneTask()
  const saveChoices = useSettingsStore((state) => state.saveNewChoices)
  const pickedHosts = useHostFilter()
  const setHostFilter = useSettingsStore((state) => state.setHostFilter)

  // Each open starts clean, on the same render, so no draft shows first.
  const [wasOpen, setWasOpen] = useState(open)
  if (open !== wasOpen) {
    setWasOpen(open)
    if (open) {
      setDescription(issue?.description ?? "")
      setEdits(NO_EDITS)
      setCopyNote(null)
    }
  }
  const { reset, isPending: pending, error } = createTask
  useEffect(() => {
    if (open) reset()
  }, [open, reset])

  const form = useNewForm({ open, issue, edits })

  /** A refusal is about the values it was made with, so an edit takes it down. */
  function clearError() {
    if (error) reset()
  }
  function edit(change: (edits: Edits) => Edits) {
    clearError()
    setCopyNote(null)
    setEdits(change)
  }

  function copyToAll(from: AgentRow) {
    if (!form.agents || !form.host) return
    const { agents, refused } = pinForAll({
      from,
      rows: form.agents,
      steps: form.steps,
      host: form.host,
      models: form.models.data,
    })
    edit((edits) => withRows(edits, agents))
    if (refused.length > 0)
      setCopyNote(
        `The rank of this model is not permitted for ${list(refused)}. The model there did not change.`,
      )
  }

  const written = description.trim() !== ""
  const unavailableHost = form.hostDown === null ? null : form.host
  const reason =
    !written || unavailableHost !== null || form.problems.length > 0 ? (
      <>
        {written ? null : "Write a description. "}
        {unavailableHost !== null ? (
          <>
            <HostName host={unavailableHost} /> cannot be reached: {form.hostDown}.{" "}
          </>
        ) : null}
        {form.problems.join(" ")}
      </>
    ) : null

  async function create() {
    // The chord submits past a disabled button.
    const { host, repository, workflow, agents } = form
    if (!written || !form.ready || !host || !repository || !workflow || !agents || pending) return
    try {
      const task = await createTask.mutateAsync(
        toCreateStandaloneTaskRequest({
          title: issue?.title,
          description,
          issue_url: issue?.issue_url,
          repo_id: repository.id,
          base_branch: edits.base?.trim(),
          workflow,
          host,
          agents,
        }),
      )
      saveChoices(choicesOf(host, repository.id, agents))
      toast.success("Task created", {
        description: host === LOCAL_HOST ? task.title : `${task.title} on ${host}`,
        // The board shows the picked hosts only: say how to see the new task.
        ...(pickedHosts.includes(host)
          ? {}
          : { action: { label: "Show all hosts", onClick: () => setHostFilter("") } }),
      })
      onOpenChange(false)
      onCreated(task.id)
    } catch {
      // Rendered inline by the dialog: the daemon's message is the useful part.
    }
  }

  return (
    <FormDialog
      open={open}
      // A create in flight is not taken back by a close.
      onOpenChange={(next) => pending || onOpenChange(next)}
      dirty={!pending && (description !== (issue?.description ?? "") || isEdited(edits))}
    >
      <FormDialogContent
        className="sm:max-w-3xl"
        initialFocus={descriptionRef}
        finalFocus={finalFocus}
        title="New task"
        description="Describe the work. The workflow says which agents do it, and in which steps."
        onSubmit={(event) => {
          event.preventDefault()
          void create()
        }}
        error={
          ApiError.is(error) ? { title: "Could not create task", error, showIcon: true } : null
        }
        submitLabel="Create task"
        pending={pending}
        submitDisabled={!form.ready}
        disabledReason={reason}
        onKeyDown={submitOnChord}
      >
        <FormDialogBody className="gap-4">
          <MarkdownField
            id="new-description"
            label="Description"
            placeholder="What to do, and anything the agents need to know."
            short
            value={description}
            onChange={(event) => {
              clearError()
              setDescription(event.target.value)
            }}
            ref={descriptionRef}
          />
          <Settings form={form} onEdit={edit} />
          <Field className="gap-1">
            <FieldLabel htmlFor="new-base" className="text-xs text-muted-foreground">
              Base branch
            </FieldLabel>
            <Input
              id="new-base"
              autoCapitalize="off"
              autoCorrect="off"
              spellCheck={false}
              placeholder={form.repository?.base_branch}
              value={edits.base ?? ""}
              onChange={(event) => {
                const base = event.target.value || undefined
                edit((edits) => ({ ...edits, base }))
              }}
            />
          </Field>
          {form.failed.map((one) => (
            <ErrorState
              key={one.what}
              title={
                <>
                  Could not load {one.what} on <HostName host={one.host} />
                </>
              }
              error={one.error}
              onRetry={one.retry}
            />
          ))}
          {form.repositories.data?.length === 0 ? (
            <NoRepositories
              emphasis="quiet"
              action={
                <Button
                  variant="outline"
                  size="sm"
                  // The dialog is modal, so it comes down with the navigation.
                  onClick={() => onOpenChange(false)}
                  render={<Link to={paths.repositories()} />}
                >
                  Go to Repositories
                </Button>
              }
            />
          ) : null}
          <Agents form={form} onEdit={edit} onCopyToAll={copyToAll} note={copyNote} />
        </FormDialogBody>
      </FormDialogContent>
    </FormDialog>
  )
}

type OnEdit = (change: (edits: Edits) => Edits) => void

/** The repository, the workflow and the host, side by side in one row. */
function Settings({ form, onEdit }: { form: NewForm; onEdit: OnEdit }) {
  const { host, hosts, repositories, repository, workflow } = form
  return (
    <div
      data-slot="new-settings"
      className="grid grid-cols-[minmax(0,5fr)_minmax(0,6fr)_minmax(0,3fr)] items-start gap-2"
    >
      <Setting
        id="new-repository"
        label="Repository"
        loading={repositories.isPending ? "Loading repositories" : null}
      >
        <RepositoryCombobox
          id="new-repository"
          compact
          repositories={repositories.data ?? []}
          value={repository?.id ?? null}
          onChange={(repository) => onEdit((edits) => ({ ...edits, repository }))}
        />
      </Setting>

      <Setting
        id="new-workflow"
        label="Workflow"
        loading={workflow === null ? "Loading workflows" : null}
      >
        <WorkflowPicker
          id="new-workflow"
          workflows={form.workflows.data ?? []}
          value={workflow ?? ""}
          onChange={(workflow) => onEdit((edits) => ({ ...edits, workflow }))}
        />
      </Setting>

      <Setting id="new-host" label="Host" loading={host === null ? "Loading hosts" : null}>
        <HostSelect
          id="new-host"
          hosts={hosts.filter((one) => usableHost(one) || one.name === host)}
          value={host ?? ""}
          invalid={form.hostDown !== null}
          isDisabled={(one) => !usableHost(one)}
          onChange={(next) => next !== host && onEdit((edits) => withHost(edits, next))}
        />
      </Setting>
    </div>
  )
}

/** One setting of the row: its label over its control, or a skeleton until its value is known. */
function Setting({
  id,
  label,
  loading,
  children,
}: {
  id: string
  label: string
  /** What the skeleton says it waits for, or null once the value is known. */
  loading: string | null
  children: ReactNode
}) {
  return (
    <Field className="min-w-0 gap-1">
      <FieldLabel htmlFor={id} className="text-xs text-muted-foreground">
        {label}
      </FieldLabel>
      {loading === null ? children : <Skeleton aria-label={loading} className="h-8 w-full" />}
    </Field>
  )
}

/** One row for each step and each member that takes an agent, in the order of the workflow. */
function Agents({
  form,
  onEdit,
  onCopyToAll,
  note,
}: {
  form: NewForm
  onEdit: OnEdit
  onCopyToAll: (row: AgentRow) => void
  /** What the last "Use for all steps" left as it was. */
  note: string | null
}) {
  const { agents, steps, host } = form
  const row = (agent: AgentRow, title: string) => (
    <div key={agent.key} className="grid grid-cols-[8rem_minmax(0,1fr)_minmax(0,1fr)_2rem] gap-2">
      <span className="truncate pt-1.5 text-sm font-medium" title={title}>
        {title}
      </span>
      <SkillsField
        name={agent.key}
        ariaLabel={`${title} skills`}
        suggestions={agent.knownSkills}
        value={agent.skills}
        onChange={(skills) => onEdit((edits) => withRows(edits, { [agent.key]: { skills } }))}
      />
      <PinPicker
        host={host ?? LOCAL_HOST}
        label={`${title} runs on`}
        model={agent.model}
        effort={agent.effort}
        onChange={(pin) => onEdit((edits) => withRows(edits, { [agent.key]: { pin } }))}
        models={form.models.data}
      />
      {agent.model && agents && agents.length > 1 ? (
        <IconButton
          icon={<CopyCheckIcon />}
          size="icon"
          variant="ghost"
          label={`Use for all steps: the model of ${title}`}
          tooltip="Use for all steps"
          onClick={() => onCopyToAll(agent)}
        />
      ) : null}
    </div>
  )
  return (
    <section aria-label="Agents" className="flex flex-col gap-2">
      {agents === null ? (
        <Skeleton aria-label="Loading agents" className="h-8 w-full" />
      ) : (
        // In step order, a step with `session:` among them with no agent of its own.
        agentSteps(steps).map((step) => {
          if (isShared(step)) return <SharedColumnNote key={step.id} step={step} steps={steps} />
          const agent = agents.find((one) => one.step === step.id)
          return agent ? row(agent, step.title) : null
        })
      )}
      {note ? (
        <p role="status" className="text-sm text-muted-foreground">
          {note}
        </p>
      ) : null}
    </section>
  )
}
