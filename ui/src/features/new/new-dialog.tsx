/**
 * "New": one dialog that starts a session, a task or a goal from a description.
 *
 * The switch at the top picks the kind. A session is a task with no goal and no
 * workflow, whose console opens after the create. There is no title field: the
 * daemon names the work from its description, except for an issue, whose own
 * title is sent.
 *
 * The settings open on what the last create of the kind was made with, so a
 * description and ⌘Enter are enough. What a value is, and why, is
 * `use-new-form.ts`. The dialog holds only the description and the edits: a
 * filled setting is no edit, so an untouched dialog closes with no question.
 *
 * A missing setting is named above the buttons and stops the create. The
 * daemon validates the rest, and its refusal keeps the dialog open as it is.
 */

import { ListPlusIcon, TargetIcon } from "lucide-react"
import { type ReactNode, type RefObject, useEffect, useRef, useState } from "react"
import { Link } from "react-router-dom"
import { toast } from "sonner"

import { ApiError, type Host, LOCAL_HOST } from "@/api"
import { ErrorState } from "@/components/error-state"
import {
  FormDialog,
  FormDialogBody,
  FormDialogContent,
  submitOnChord,
} from "@/components/form-dialog"
import { ValueSelect } from "@/components/form-select"
import { HostName } from "@/components/host-label"
import { HostOption } from "@/components/host-option"
import { MarkdownField } from "@/components/markdown-field"
import { Button } from "@/components/ui/button"
import { Field, FieldError, FieldLabel } from "@/components/ui/field"
import { Skeleton } from "@/components/ui/skeleton"
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { useCreateGoal } from "@/features/goals/queries"
import { RepositoryCombobox } from "@/features/goals/repository-combobox"
import { PinPicker } from "@/features/models/pin-picker"
import { NoRepositories } from "@/features/repositories/no-repositories"
import { SkillsField } from "@/features/skills/skills-input"
import { useCreateStandaloneTask } from "@/features/tasks/queries"
import { SharedColumnNote } from "@/features/tasks/shared-column-note"
import { NO_WORKFLOW, toCreateStandaloneTaskRequest } from "@/features/tasks/standalone-task-values"
import { isShared } from "@/features/tasks/steps"
import { NEW_KIND_SHORTCUTS } from "@/hooks/use-global-shortcuts"
import { useHostFilter } from "@/hooks/use-host-filter"
import { cn } from "@/lib/format"
import { matchesShortcut, shortcutLabel } from "@/lib/shortcuts"
import { TAB_ICONS } from "@/lib/tab-icons"
import { paths } from "@/routes/paths"
import { useSettingsStore } from "@/stores/settings"

import {
  type AgentRow,
  type Edits,
  isEdited,
  type NewKind,
  REPOSITORY_DEFAULT,
  usableHost,
  withHost,
} from "./choices"
import type { IssueStart } from "./open-new-context"
import { choicesOf, type NewForm, useNewForm } from "./use-new-form"

const KINDS: Record<NewKind, { label: string; icon: ReactNode; about: string }> = {
  session: {
    label: "Session",
    icon: <TAB_ICONS.sessions />,
    about: "One agent, with no goal and no workflow. Its console opens next.",
  },
  task: {
    label: "Task",
    icon: <ListPlusIcon />,
    about: "A task that belongs to no goal. Pick a workflow, or run it with none.",
  },
  goal: {
    label: "Goal",
    icon: <TargetIcon />,
    about: "The orchestrator reads the description, then proposes the tasks in its console.",
  },
}

const NO_EDITS: Edits = { agents: {} }

/** What a create made, and the host it is read on. */
export interface Created {
  kind: NewKind
  host: Host
  id: string
}

export function NewDialog({
  open,
  onOpenChange,
  initialKind,
  issue,
  finalFocus,
  onCreated,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  /** The kind the dialog opens on. */
  initialKind: NewKind
  issue?: IssueStart
  finalFocus?: RefObject<HTMLButtonElement | null>
  onCreated: (created: Created) => void
}) {
  const [kind, setKind] = useState(initialKind)
  const [description, setDescription] = useState(issue?.description ?? "")
  const [edits, setEdits] = useState(NO_EDITS)
  const descriptionRef = useRef<HTMLTextAreaElement>(null)
  const switchRef = useRef<HTMLDivElement>(null)
  const createGoal = useCreateGoal()
  const createTask = useCreateStandaloneTask()
  const saveChoices = useSettingsStore((state) => state.saveNewChoices)
  const setHostFilter = useSettingsStore((state) => state.setHostFilter)
  const pickedHosts = useHostFilter()

  // Each open starts clean, on the same render, so no draft shows first.
  const [wasOpen, setWasOpen] = useState(open)
  if (open !== wasOpen) {
    setWasOpen(open)
    if (open) {
      setKind(initialKind)
      setDescription(issue?.description ?? "")
      setEdits(NO_EDITS)
    }
  }
  const resetGoal = createGoal.reset
  const resetTask = createTask.reset
  useEffect(() => {
    if (!open) return
    resetGoal()
    resetTask()
  }, [open, resetGoal, resetTask])

  const form = useNewForm({ open, kind, issue, edits })
  const pending = createGoal.isPending || createTask.isPending
  const error = createGoal.error ?? createTask.error

  /** A refusal is about the values it was made with, so an edit takes it down. */
  function clearError() {
    if (!error) return
    resetGoal()
    resetTask()
  }
  function edit(change: (edits: Edits) => Edits) {
    clearError()
    setEdits(change)
  }
  function pickKind(next: NewKind) {
    if (pending || next === kind) return
    clearError()
    setKind(next)
  }

  // On the document, because the keyboard can be in a picker's popover or on
  // nothing at all, and because the form drops its keys while it cannot submit.
  const latestPick = useRef(pickKind)
  latestPick.current = pickKind
  useEffect(() => {
    if (!open) return
    function onKeyDown(event: KeyboardEvent) {
      const chord = NEW_KIND_SHORTCUTS.find((one) => matchesShortcut(event, one.chord))
      if (!chord || event.defaultPrevented) return
      // The question about a draft is a dialog over this one, with its own keys.
      const top = [...document.querySelectorAll('[data-slot="dialog-content"]')].at(-1)
      if (!top?.contains(switchRef.current)) return
      event.preventDefault()
      latestPick.current(chord.kind)
    }
    document.addEventListener("keydown", onKeyDown)
    return () => document.removeEventListener("keydown", onKeyDown)
  }, [open])

  // A control that left with its kind took the keyboard with it.
  // biome-ignore lint/correctness/useExhaustiveDependencies: runs for the change of kind
  useEffect(() => {
    if (open && document.activeElement === document.body) descriptionRef.current?.focus()
  }, [kind])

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
    if (!written || !form.ready || !form.agents || !form.host || pending) return
    const choices = choicesOf(form)
    try {
      const created = await (kind === "goal" ? sendGoal(form.agents, form.host) : sendTask())
      saveChoices(kind, choices)
      onOpenChange(false)
      onCreated(created)
    } catch {
      // Rendered inline by the dialog: the daemon's message is the useful part.
    }
  }

  async function sendGoal([orchestrator]: AgentRow[], host: Host): Promise<Created> {
    const goal = await createGoal.mutateAsync({
      host,
      body: {
        ...(issue ? { title: issue.title, issue_url: issue.issue_url } : {}),
        description,
        model: orchestrator?.model ?? "",
        ...(orchestrator?.effort ? { effort: orchestrator.effort } : {}),
        repository_ids: form.repositoryIds,
        ...(form.workflow && form.workflow !== REPOSITORY_DEFAULT
          ? { workflow: form.workflow }
          : {}),
      },
    })
    toast.success("Goal created", {
      description: goal.host === LOCAL_HOST ? goal.title : `${goal.title} on ${goal.host}`,
      // The board lists the picked hosts only: say how to see the new goal.
      ...(pickedHosts.includes(goal.host)
        ? {}
        : { action: { label: "Show all hosts", onClick: () => setHostFilter("") } }),
    })
    return { kind, host: goal.host, id: goal.id }
  }

  async function sendTask(): Promise<Created> {
    const task = await createTask.mutateAsync(
      toCreateStandaloneTaskRequest({
        title: issue?.title,
        description,
        repo_id: form.repositoryIds[0] ?? "",
        workflow: form.workflow ?? NO_WORKFLOW,
        host: form.host ?? LOCAL_HOST,
        agents: form.agents ?? [],
      }),
    )
    toast.success(kind === "session" ? "Session created" : "Task created", {
      description: task.title,
    })
    return { kind, host: LOCAL_HOST, id: task.id }
  }

  const word = KINDS[kind].label.toLowerCase()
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
        title={`New ${word}`}
        description={KINDS[kind].about}
        onSubmit={(event) => {
          event.preventDefault()
          void create()
        }}
        error={
          ApiError.is(error) ? { title: `Could not create ${word}`, error, showIcon: true } : null
        }
        submitLabel={`Create ${word}`}
        pending={pending}
        submitDisabled={!form.ready}
        disabledReason={reason}
        onKeyDown={submitOnChord}
      >
        <Tabs value={kind} onValueChange={(next) => pickKind(next as NewKind)} ref={switchRef}>
          <TabsList aria-label="What to start">
            {NEW_KIND_SHORTCUTS.map((one) => (
              <TabsTrigger
                key={one.kind}
                value={one.kind}
                icon={KINDS[one.kind].icon}
                label={KINDS[one.kind].label}
              >
                <kbd aria-hidden className="font-sans text-xs text-muted-foreground">
                  {shortcutLabel(one.chord)}
                </kbd>
              </TabsTrigger>
            ))}
          </TabsList>
        </Tabs>
        <FormDialogBody className="gap-4">
          <MarkdownField
            id="new-description"
            label="Description"
            placeholder={
              kind === "goal"
                ? "What should be achieved, and anything the orchestrator needs to know."
                : "What to do, and anything the agent needs to know."
            }
            short
            value={description}
            onChange={(event) => {
              clearError()
              setDescription(event.target.value)
            }}
            ref={descriptionRef}
          />
          <Settings kind={kind} form={form} onEdit={edit} />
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
          {form.repositories.data?.length === 0 && form.missing.length === 0 ? (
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
          {kind === "task" ? <Agents form={form} onEdit={edit} /> : null}
        </FormDialogBody>
      </FormDialogContent>
    </FormDialog>
  )
}

type OnEdit = (change: (edits: Edits) => Edits) => void

/** The edits with `change` made to one agent row. */
function withRow(edits: Edits, key: string, change: Edits["agents"][string]): Edits {
  return { ...edits, agents: { ...edits.agents, [key]: { ...edits.agents[key], ...change } } }
}

/** The settings of the kind, side by side in one row. */
function Settings({ kind, form, onEdit }: { kind: NewKind; form: NewForm; onEdit: OnEdit }) {
  const { host, owner, resolved, missing, hosts } = form
  const orchestrated = kind === "goal"
  const agent = kind === "task" ? undefined : form.agents?.[0]
  const offered = hosts.filter((one) => orchestrated || one.status === "ready" || one.name === host)

  return (
    <div className="flex flex-col gap-2">
      <div
        data-slot="new-settings"
        className={cn(
          "grid items-start gap-2",
          kind === "goal"
            ? "grid-cols-[minmax(0,5fr)_minmax(0,4fr)_minmax(0,6fr)_minmax(0,3fr)]"
            : "grid-cols-[minmax(0,5fr)_minmax(0,6fr)_minmax(0,3fr)]",
        )}
      >
        <Setting
          id="new-repositories"
          label={orchestrated ? "Repositories" : "Repository"}
          loading={!resolved && !form.repositories.isError ? "Loading repositories" : null}
          invalid={missing.length > 0}
        >
          <RepositoryCombobox
            id="new-repositories"
            compact
            single={!orchestrated}
            repositories={form.repositories.data ?? []}
            value={form.repositoryIds}
            onChange={(ids) => {
              // A pick that stays keeps the host it was made on.
              const kept = orchestrated
                ? (resolved ?? []).filter(
                    ({ pick, id }) =>
                      (id !== null && ids.includes(id)) || missing.some((one) => one.pick === pick),
                  )
                : []
              const added = ids.filter((id) => !kept.some((one) => one.id === id))
              onEdit((edits) => ({
                ...edits,
                repositories: [
                  ...kept.map((one) => one.pick),
                  ...added.map((id) => ({ host: owner ?? LOCAL_HOST, id })),
                ],
              }))
            }}
            missing={missing.map(({ pick, row }) => ({
              key: `${pick.host}:${pick.id}`,
              path: row?.path ?? pick.id,
              onRemove: () =>
                onEdit((edits) => ({
                  ...edits,
                  repositories: (resolved ?? [])
                    .map((one) => one.pick)
                    .filter((one) => one !== pick),
                })),
            }))}
            invalid={missing.length > 0}
          />
        </Setting>

        {kind === "session" ? null : (
          <Setting
            id="new-workflow"
            label="Workflow"
            loading={form.workflow === null ? "Loading workflows" : null}
          >
            <ValueSelect
              // A select per kind: Base UI takes the swap of the options for a
              // loss of the current one, and would put an earlier value back.
              key={kind}
              id="new-workflow"
              // A name too long for the row ends in an ellipsis.
              className="*:data-[slot=select-value]:block *:data-[slot=select-value]:truncate"
              value={form.workflow ?? ""}
              onChange={(workflow) => workflow && onEdit((edits) => ({ ...edits, workflow }))}
              options={[
                orchestrated
                  ? { value: REPOSITORY_DEFAULT, label: "Repository default" }
                  : { value: NO_WORKFLOW, label: "No workflow" },
                ...(form.workflows.data ?? []).map(({ name }) => ({ value: name, label: name })),
              ]}
            />
          </Setting>
        )}

        {kind === "task" ? null : (
          <Setting id="new-model" label="Model" loading={agent ? null : "Loading models"}>
            {agent ? (
              <RowPin id="new-model" label="Model" row={agent} {...{ form, onEdit }} />
            ) : null}
          </Setting>
        )}

        <Setting id="new-host" label="Host" loading={host === null ? "Loading hosts" : null}>
          <ValueSelect
            id="new-host"
            value={host ?? ""}
            invalid={form.hostDown !== null}
            onChange={(next) =>
              next &&
              next !== host &&
              onEdit((edits) => withHost(edits, kind, next, form.shownPicks))
            }
            options={offered.map((one) => ({
              value: one.name,
              label: one.name,
              disabled: !usableHost(kind, one),
            }))}
            // One line: the load of a host is for the list.
            renderValue={({ value }) => <HostName host={value} />}
            renderOption={({ value }) => {
              const row = hosts.find((one) => one.name === value)
              return <HostOption name={value} row={row} reason={row?.unreachable} />
            }}
          />
        </Setting>
      </div>

      {missing.length > 0 && owner !== null ? (
        <FieldError>
          <HostName host={owner} /> has no checkout of{" "}
          {missing
            .map(({ pick, row }) =>
              row?.forge ? `${row.forge.owner}/${row.forge.name}` : (row?.path ?? pick.id),
            )
            .join(", ")}
          .{" "}
          {orchestrated
            ? "Remove it here, add it on that host, or pick another host."
            : "Pick another repository, or add it on that host."}
        </FieldError>
      ) : null}
    </div>
  )
}

/** One setting of the row: its label over its control, or a skeleton until its value is known. */
function Setting({
  id,
  label,
  loading,
  invalid,
  children,
}: {
  id: string
  label: string
  /** What the skeleton says it waits for, or null once the value is known. */
  loading: string | null
  invalid?: boolean
  children: ReactNode
}) {
  return (
    <Field className="min-w-0 gap-1" data-invalid={invalid}>
      <FieldLabel htmlFor={id} className="text-xs text-muted-foreground">
        {label}
      </FieldLabel>
      {loading === null ? children : <Skeleton aria-label={loading} className="h-8 w-full" />}
    </Field>
  )
}

/** One agent's model and effort, from the catalog of the form's host. */
function RowPin({
  id,
  label,
  row,
  form,
  onEdit,
}: {
  id?: string
  label: string
  row: AgentRow
  form: NewForm
  onEdit: OnEdit
}) {
  return (
    <PinPicker
      id={id}
      host={form.host ?? LOCAL_HOST}
      label={label}
      model={row.model}
      effort={row.effort}
      onChange={(pin) => onEdit((edits) => withRow(edits, row.key, { pin }))}
      models={form.models.data}
    />
  )
}

/** One row for each column of the task's workflow, or the one agent's row. */
function Agents({ form, onEdit }: { form: NewForm; onEdit: OnEdit }) {
  const { agents, steps, skillNames } = form
  const row = (agent: AgentRow, title: string) => (
    <div key={agent.key} className="grid grid-cols-[8rem_minmax(0,1fr)_minmax(0,1fr)] gap-2">
      <span className="truncate pt-1.5 text-sm font-medium" title={title}>
        {title}
      </span>
      <SkillsField
        name={agent.key}
        ariaLabel={`${title} skills`}
        suggestions={skillNames}
        value={agent.skills}
        onChange={(skills) => onEdit((edits) => withRow(edits, agent.key, { skills }))}
      />
      <RowPin label={`${title} runs on`} row={agent} form={form} onEdit={onEdit} />
    </div>
  )
  return (
    <section aria-label="Agents" className="flex flex-col gap-2">
      {agents === null ? (
        <Skeleton aria-label="Loading agents" className="h-8 w-full" />
      ) : steps ? (
        // In column order, a column with `session:` among them with no agent of its own.
        steps.map((step) => {
          if (isShared(step)) return <SharedColumnNote key={step.id} step={step} steps={steps} />
          const agent = agents.find((one) => one.step === step.id)
          return agent ? row(agent, step.title) : null
        })
      ) : (
        agents.map((agent) => row(agent, "Agent"))
      )}
    </section>
  )
}
