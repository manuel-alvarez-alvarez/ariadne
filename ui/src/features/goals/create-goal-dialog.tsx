/**
 * `ariadne goal create`, as a form.
 *
 * Repositories are picked, not typed: a goal is created against checkouts that
 * are already registered (`/repositories`), which is where a new one is added
 * — the checks that make a path a repository belong on the screen that owns
 * them, not on every form that needs one. With none registered the field is an
 * empty state pointing there.
 *
 * What the orchestrator runs on is one choice made in one control: a model, written
 * `<agent>:<model>` — the registry agent and, after a `:`, the model of it —
 * and the effort that model is run at. A model is required and the empty effort
 * uses the model's default effort.
 *
 * The workflow the goal's tasks move through is picked here too, and starts
 * out as the first repository's own default: a preselect the dialog makes,
 * not the user, so it must not be what makes an otherwise untouched form ask
 * about walking away. Picking the workflow by hand before or after that
 * stands. The workflow says how a task ends, so the dialog sends no landing:
 * a goal with no workflow ends its tasks the way its repository's default
 * landing says.
 *
 * The goal lives on one host, picked in the model picker's host column where
 * the app has more than one:
 * its tasks and its agents run there. It starts on the header's pick, or on
 * `local` under All. The repositories, the workflows and the models offered
 * are that host's, so a change of host reloads them and clears the workflow
 * and the model with its effort picked on the host before. The picked
 * repositories stay: each one becomes the new host's checkout of the same
 * forge repository (`repositories/pairing.ts`). One the host has no checkout of
 * stays in the field, is named under it, and nothing is created until it is
 * removed or the host changes. The toast after a create on a named host names
 * it, and offers "Show all hosts" when the pick leaves the new goal out.
 *
 * Everything else the daemon still validates: the client only catches what it
 * can know on its own (empty title, nothing picked) and shows the daemon's
 * error envelope verbatim.
 */

import { zodResolver } from "@hookform/resolvers/zod"
import { useQuery } from "@tanstack/react-query"
import { type RefObject, useEffect, useRef } from "react"
import { Controller, useForm } from "react-hook-form"
import { Link } from "react-router-dom"
import { toast } from "sonner"
import { z } from "zod"
import {
  ApiError,
  type CreateGoalRequest,
  type GoalDto,
  type Host,
  type HostRow,
  LOCAL_HOST,
  useHostLists,
  useHosts,
} from "@/api"
import { ErrorState } from "@/components/error-state"
import {
  FormDialog,
  FormDialogBody,
  FormDialogContent,
  submitOnChord,
  useClearErrorOnEdit,
  useResetOnOpen,
} from "@/components/form-dialog"
import { HostLabel } from "@/components/host-label"
import { MarkdownField } from "@/components/markdown-field"
import { Button } from "@/components/ui/button"
import { Field, FieldDescription, FieldError, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Skeleton } from "@/components/ui/skeleton"
import { modelRefField } from "@/features/models/model-ref"
import { PinPicker } from "@/features/models/pin-picker"
import { modelsQueryOptions } from "@/features/models/queries"
import { NoRepositories as SharedNoRepositories } from "@/features/repositories/no-repositories"
import { resolvePicks } from "@/features/repositories/pairing"
import { repositoriesQueryOptions } from "@/features/repositories/queries"
import { pickedWorkflow, WorkflowSelect } from "@/features/workflows/workflow-select"
import { useHostFilter, usePickedHost } from "@/hooks/use-host-filter"
import { paths } from "@/routes/paths"
import { useSettingsStore } from "@/stores/settings"

import { useCreateGoal } from "./queries"
import { RepositoryCombobox } from "./repository-combobox"

const formSchema = z.object({
  title: z.string().trim().min(1, "Give the goal a title."),
  description: z.string(),
  // Free text: the catalog only suggests, and a model it does not carry is
  // handed to the agent named before the `:` as typed.
  model: modelRefField(),
  // The effort that model is run at, scoped by the box beside it; empty is
  // whatever the agent runs it at.
  effort: z.string(),
  // Each with the host it was picked on, which its id belongs to: a change of
  // host keeps the picks and looks them up on the new one.
  repositories: z
    .array(z.object({ host: z.string(), id: z.string() }))
    .min(1, "Pick at least one repository."),
  // A workflow's name, or empty for none.
  workflow: z.string(),
  // The host the goal is created on.
  host: z.string(),
})

type CreateGoalForm = z.infer<typeof formSchema>

const DEFAULT_VALUES: CreateGoalForm = {
  title: "",
  description: "",
  model: "",
  effort: "",
  repositories: [],
  workflow: "",
  // Empty until the dialog opens on a host (see `usePickedHost`).
  host: "",
}

export function CreateGoalDialog({
  open,
  finalFocus,
  onOpenChange,
  onCreated,
  initial,
}: {
  open: boolean
  finalFocus?: RefObject<HTMLButtonElement | null>
  onOpenChange: (open: boolean) => void
  /** The created goal, and the host it lives on. */
  onCreated?: (goal: HostRow<GoalDto>) => void
  /** A goal filled from an issue of one of `local`'s repositories. */
  initial?: {
    title: string
    description: string
    repository_id: string
    issue_url: string
    /** The host the issue was read on, which the goal is created on; `local` without it. */
    host?: Host
  }
}) {
  const picked = usePickedHost()
  const { hosts, isPending: hostsPending } = useHosts()
  const pickedHosts = useHostFilter()
  const setHostFilter = useSettingsStore((state) => state.setHostFilter)
  // The header's pick, unless the app cannot reach that host: then `local`.
  const pickedHost =
    picked !== null && hosts.some((one) => one.name === picked && one.url === null)
      ? LOCAL_HOST
      : picked
  const form = useForm<CreateGoalForm>({
    resolver: zodResolver(formSchema),
    defaultValues: DEFAULT_VALUES,
  })
  const errors = form.formState.errors
  // Empty until the header's pick is known (`usePickedHost`): nothing is
  // read on a host the goal may not be created on.
  const chosen = form.watch("host")
  const host = chosen || LOCAL_HOST
  const ready = open && chosen !== ""
  // One host is no choice: the picker offers hosts once there are two.
  const hostChoices =
    hosts.length > 1 || host !== LOCAL_HOST
      ? hosts.map((one) => ({ host: one.name, reason: one.unreachable, load: one }))
      : undefined

  const repositories = useQuery({ ...repositoriesQueryOptions(host), enabled: ready })
  const models = useQuery({ ...modelsQueryOptions(host), enabled: ready })
  const createGoal = useCreateGoal()

  const picks = form.watch("repositories")
  // The hosts other picks were made on: their lists say what those picks are.
  const otherHosts = [...new Set(picks.map((pick) => pick.host))].filter((one) => one !== host)
  const others = useHostLists(ready ? otherHosts : [], repositoriesQueryOptions)
  // Null until the lists that say what each pick is on this host have answered.
  const resolved =
    otherHosts.length === 0 || (repositories.data && others.isSettled)
      ? resolvePicks(picks, host, repositories.data ?? [], others.rows)
      : null
  const repositoryIds = (resolved ?? []).flatMap((one) => one.id ?? [])
  const missing = (resolved ?? [])
    .filter((one) => one.id === null)
    .map(({ pick }) => ({
      pick,
      row: others.rows.find((row) => row.host === pick.host && row.id === pick.id),
    }))
  const repositoriesReady = resolved !== null && missing.length === 0

  useResetOnOpen(
    open,
    form,
    initial
      ? {
          ...DEFAULT_VALUES,
          title: initial.title,
          description: initial.description,
          repositories: [{ host: initial.host ?? LOCAL_HOST, id: initial.repository_id }],
          host: initial.host ?? LOCAL_HOST,
        }
      : { ...DEFAULT_VALUES, host: pickedHost ?? "" },
    createGoal,
  )
  useClearErrorOnEdit(form, createGoal)

  // The header's pick is only known once the settings daemon has listed the
  // hosts, which can be after the dialog opened: follow it until the user
  // picks a host here. A goal filled from an issue is on the host
  // the issues tab gives it.
  useEffect(() => {
    if (!open || initial || pickedHost === null || form.getFieldState("host").isDirty) return
    form.setValue("host", pickedHost, { shouldDirty: false })
  }, [open, initial, pickedHost, form])

  // The effort the orchestrator is pinned at, which the picker holds beside
  // the model: one control, two fields.
  const chosenEffort = form.watch("effort")

  // The workflow starts out as the first picked repository's own default — a
  // preselect the dialog makes, not a sync kept up past a pick by hand, so a
  // workflow the user already picked is never taken back.
  const firstRepositoryId = repositoryIds[0]
  const workflowPicked = useRef(false)
  useEffect(() => {
    if (open) workflowPicked.current = false
  }, [open])
  useEffect(() => {
    if (!firstRepositoryId || workflowPicked.current) return
    const repository = repositories.data?.find((one) => one.id === firstRepositoryId)
    if (!repository) return
    form.setValue("workflow", repository.default_workflow ?? "", { shouldDirty: false })
  }, [firstRepositoryId, repositories.data, form])

  async function onSubmit(values: CreateGoalForm) {
    // The chord submits past a disabled button.
    if (!repositoriesReady) return
    const model = values.model.trim()
    const effort = values.effort.trim()
    const workflow = pickedWorkflow(values.workflow)
    const body: CreateGoalRequest = {
      title: values.title.trim(),
      description: values.description,
      ...(initial ? { issue_url: initial.issue_url } : {}),
      model,
      ...(effort.length > 0 ? { effort } : {}),
      repository_ids: repositoryIds,
      ...(workflow ? { workflow } : {}),
    }
    try {
      const goal = await createGoal.mutateAsync({ host: values.host || LOCAL_HOST, body })
      toast.success("Goal created", {
        description:
          goal.host === LOCAL_HOST ? (
            goal.title
          ) : (
            <>
              {goal.title} on <HostLabel host={goal.host} />
            </>
          ),
        // The board lists the picked hosts only: say how to see the new goal.
        ...(pickedHosts.includes(goal.host)
          ? {}
          : { action: { label: "Show all hosts", onClick: () => setHostFilter("") } }),
      })
      onOpenChange(false)
      onCreated?.(goal)
    } catch {
      // Rendered inline by the dialog: the daemon's message is the useful part.
    }
  }

  return (
    <FormDialog open={open} onOpenChange={onOpenChange} dirty={form.formState.isDirty}>
      <FormDialogContent
        finalFocus={finalFocus}
        className="sm:max-w-2xl"
        title="New goal"
        description="The orchestrator reads the description, then proposes the tasks in the goal thread."
        onSubmit={form.handleSubmit(onSubmit)}
        error={
          ApiError.is(createGoal.error)
            ? { title: "Could not create goal", error: createGoal.error, showIcon: true }
            : null
        }
        submitLabel="Create goal"
        pending={createGoal.isPending}
        submitDisabled={form.watch("model").trim().length === 0 || !repositoriesReady}
        onKeyDown={submitOnChord}
      >
        <FormDialogBody>
          <Field data-invalid={errors.title ? "" : undefined}>
            <FieldLabel htmlFor="goal-title">Title</FieldLabel>
            <Input
              id="goal-title"
              autoComplete="off"
              aria-invalid={errors.title ? true : undefined}
              {...form.register("title")}
            />
            <FieldError>{errors.title?.message}</FieldError>
          </Field>

          <Controller
            control={form.control}
            name="description"
            render={({ field }) => (
              <MarkdownField
                id="goal-description"
                label="Description"
                description="Markdown. This is the orchestrator's brief."
                placeholder="What should be achieved, and anything the orchestrator needs to know."
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
                name={field.name}
                ref={field.ref}
              />
            )}
          />

          <Controller
            control={form.control}
            name="repositories"
            render={({ field }) => (
              <Field data-invalid={errors.repositories || missing.length > 0 ? "" : undefined}>
                {/* One control to point a `for` at, now that the row of
                    checkboxes is a single combobox: the label names the
                    trigger, and the picked set is spelled out in it. */}
                <FieldLabel htmlFor="goal-repositories">Repositories</FieldLabel>
                {repositories.isPending || (repositories.isSuccess && resolved === null) ? (
                  <LoadingRepositories />
                ) : repositories.isError ? (
                  <ErrorState
                    title="Could not load repositories"
                    error={repositories.error}
                    onRetry={() => void repositories.refetch()}
                  />
                ) : repositories.data.length === 0 && missing.length === 0 ? (
                  <NoRepositories onLeave={() => onOpenChange(false)} />
                ) : (
                  <RepositoryCombobox
                    id="goal-repositories"
                    repositories={repositories.data}
                    value={repositoryIds}
                    onChange={(ids) => {
                      // A pick that stays keeps the host it was made on.
                      const kept = (resolved ?? []).filter(
                        (one) => one.id === null || ids.includes(one.id),
                      )
                      field.onChange([
                        ...kept.map((one) => one.pick),
                        ...ids
                          .filter((id) => !kept.some((one) => one.id === id))
                          .map((id) => ({ host, id })),
                      ])
                    }}
                    missing={missing.map(({ pick, row }) => ({
                      key: `${pick.host}:${pick.id}`,
                      path: row?.path ?? pick.id,
                      onRemove: () =>
                        field.onChange(
                          field.value.filter((one) => one.host !== pick.host || one.id !== pick.id),
                        ),
                    }))}
                    invalid={errors.repositories || missing.length > 0 ? true : undefined}
                  />
                )}
                <FieldDescription>
                  The checkouts the orchestrator splits this goal across. Task worktrees are
                  branched off each one's base branch.
                </FieldDescription>
                <FieldError>{errors.repositories?.message}</FieldError>
                {missing.length > 0 ? (
                  <FieldError>
                    <HostLabel host={host} /> has no checkout of{" "}
                    {missing
                      .map(({ pick, row }) =>
                        row?.forge
                          ? `${row.forge.owner}/${row.forge.name}`
                          : (row?.path ?? pick.id),
                      )
                      .join(", ")}
                    . Remove it here, add it on that host, or pick another host.
                  </FieldError>
                ) : null}
              </Field>
            )}
          />

          <Field>
            <FieldLabel htmlFor="goal-workflow">Workflow</FieldLabel>
            <WorkflowSelect
              host={host}
              control={form.control}
              name="workflow"
              id="goal-workflow"
              enabled={ready}
              allowInherit
              onValueChange={() => {
                workflowPicked.current = true
              }}
            />
            <FieldDescription>
              The columns every task of this goal moves through, one agent each. Starts from the
              first repository picked above.
            </FieldDescription>
          </Field>

          <Field data-invalid={errors.model ? "" : undefined}>
            <FieldLabel htmlFor="goal-pin">Orchestrator runs on</FieldLabel>
            <Controller
              control={form.control}
              name="model"
              render={({ field }) =>
                hostsPending ? (
                  <Skeleton aria-label="Loading hosts" className="h-9 w-full" />
                ) : (
                  <PinPicker
                    host={host}
                    hosts={hostChoices}
                    id="goal-pin"
                    label="Orchestrator runs on"
                    model={field.value}
                    effort={chosenEffort}
                    onChange={(pin) => {
                      if (pin.host !== host) {
                        // Workflows are the old host's own. The repositories
                        // stay, and are looked up on the new host.
                        form.setValue("host", pin.host, { shouldDirty: true })
                        form.setValue("workflow", "", { shouldDirty: true })
                        workflowPicked.current = false
                      }
                      field.onChange(pin.model)
                      form.setValue("effort", pin.effort, { shouldDirty: true })
                    }}
                    models={models.data}
                    invalid={errors.model ? true : undefined}
                  />
                )
              }
            />
            {!form.watch("model").trim() ? (
              <FieldDescription>Choose a model for the orchestrator.</FieldDescription>
            ) : null}
            {errors.model ? (
              <FieldError>{errors.model.message}</FieldError>
            ) : (
              <FieldDescription>
                The host the goal lives on, then the agent and, after a <code>:</code>, the model of
                it. The goal's tasks and agents run on that host.
              </FieldDescription>
            )}
          </Field>
        </FormDialogBody>
      </FormDialogContent>
    </FormDialog>
  )
}

/** Standing in for a list whose length is not known until it arrives. */
function LoadingRepositories() {
  return (
    <div className="flex flex-col gap-2 rounded-lg border p-3">
      <Skeleton className="h-4 w-2/3" />
      <Skeleton className="h-4 w-1/2" />
    </div>
  )
}

/**
 * Nothing to pick, and the way out of that.
 *
 * Select-only on purpose: registering a checkout is its own screen's job —
 * the daemon opens it, resolves the branch and checks it has commits — so the
 * dialog links there rather than growing a second form inside itself. What the
 * state is *called* is shared with that screen (`no-repositories.tsx`); only
 * the way out is this dialog's own.
 */
function NoRepositories({ onLeave }: { onLeave: () => void }) {
  return (
    <SharedNoRepositories
      emphasis="quiet"
      action={
        <Button
          variant="outline"
          size="sm"
          // The dialog is modal, so it has to come down with the navigation or
          // it would sit over the screen it just sent the user to.
          onClick={onLeave}
          render={<Link to={paths.repositories()} />}
        >
          Go to Repositories
        </Button>
      }
    />
  )
}
