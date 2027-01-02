import { zodResolver } from "@hookform/resolvers/zod"
import { useQuery } from "@tanstack/react-query"
import { PlusIcon, XIcon } from "lucide-react"
import { useMemo } from "react"
import { Controller, useFieldArray, useForm } from "react-hook-form"
import { toast } from "sonner"

import { ApiError, type GoalDto, type Host, type TaskDto } from "@/api"
import { ErrorState } from "@/components/error-state"
import {
  FormDialog,
  FormDialogBody,
  FormDialogContent,
  submitOnChord,
  useClearErrorOnEdit,
  useResetOnOpen,
} from "@/components/form-dialog"
import { FormSelect } from "@/components/form-select"
import { MarkdownField } from "@/components/markdown-field"
import { Button } from "@/components/ui/button"
import { Field, FieldDescription, FieldError, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Skeleton } from "@/components/ui/skeleton"
import { goalQueryOptions } from "@/features/goals/queries"
import { RepositoryCombobox } from "@/features/goals/repository-combobox"
import { PinPicker } from "@/features/models/pin-picker"
import { modelsQueryOptions } from "@/features/models/queries"
import { repositoriesQueryOptions } from "@/features/repositories/queries"
import { skillsQueryOptions } from "@/features/skills/queries"
import { SkillsInput } from "@/features/skills/skills-input"
import { stepSkills } from "@/features/skills/step-skills"
import {
  taskQueryOptions,
  useCreateSubtask,
  useCreateTask,
  useEveryTaskPage,
  useTaskLists,
  useUpdateTask,
} from "./queries"
import { SharedColumnNote } from "./shared-column-note"
import { agentSteps, stepsNeedGoal, taskSteps } from "./steps"
import { type SubtaskPlace, subflowSteps } from "./subtasks"
import {
  type TaskFormValues,
  taskFormSchema,
  taskToFormValues,
  toCreateSubtaskRequest,
  toCreateTaskRequest,
  toUpdateTaskRequest,
} from "./task-form-values"

export function CreateTaskDialog(props: {
  /** The host of the goal: the task is created there. */
  host: Host
  goal: GoalDto
  open: boolean
  onOpenChange: (open: boolean) => void
  onCreated?: (task: TaskDto) => void
}) {
  return <TaskFormDialog {...props} />
}

/**
 * The form of a new subtask of `parent.task`, for its fan-out step
 * `parent.step`: one agent row for each step of the subflow, the repository of
 * the parent, and the other subtasks of the parent as dependencies.
 */
export function CreateSubtaskDialog(props: {
  /** The host of the parent: the subtask is created there. */
  host: Host
  parent: SubtaskPlace
  open: boolean
  onOpenChange: (open: boolean) => void
  onCreated?: (task: TaskDto) => void
}) {
  return <TaskFormDialog {...props} />
}

/** The form over the whole task, which a list row does not hold. */
export function EditTaskDialog({
  host,
  taskId,
  open,
  onOpenChange,
}: {
  host: Host
  taskId: string
  open: boolean
  onOpenChange: (open: boolean) => void
}) {
  const task = useQuery({ ...taskQueryOptions(host, taskId), enabled: open })
  if (task.data) {
    return (
      <TaskFormDialog host={host} editing={task.data} open={open} onOpenChange={onOpenChange} />
    )
  }
  return (
    <FormDialog open={open} onOpenChange={onOpenChange} dirty={false}>
      <FormDialogContent
        className="sm:max-w-2xl"
        title="Edit task"
        description="One workflow agent runs each column."
        onSubmit={(event) => event.preventDefault()}
        submitLabel="Save changes"
        pending={false}
        submitDisabled
      >
        <FormDialogBody>
          {task.error ? (
            <ErrorState
              showIcon
              title="Could not load task"
              error={task.error}
              onRetry={() => void task.refetch()}
            />
          ) : (
            <Skeleton aria-label="Loading task" className="h-80 w-full" />
          )}
        </FormDialogBody>
      </FormDialogContent>
    </FormDialog>
  )
}

function TaskFormDialog({
  host,
  goal,
  parent,
  editing,
  open,
  onOpenChange,
  onCreated,
}: {
  host: Host
  goal?: GoalDto
  /** The task and its fan-out step that a new subtask is for. */
  parent?: SubtaskPlace
  editing?: TaskDto
  open: boolean
  onOpenChange: (open: boolean) => void
  onCreated?: (task: TaskDto) => void
}) {
  const goalId = goal?.id ?? editing?.goal_id ?? ""
  // A subtask has no goal: its parent gives its steps and its repository.
  const needsGoal = !goal && !parent && stepsNeedGoal(editing)
  const detail = useQuery({ ...goalQueryOptions(host, goalId), enabled: open && needsGoal })
  const actualGoal = goal ?? detail.data
  const fanOut = parent?.step
  const subflow = useMemo(() => fanOut && subflowSteps(fanOut), [fanOut])
  const steps = subflow ?? (editing ? taskSteps(editing, actualGoal) : (actualGoal?.steps ?? []))
  const repositories = useQuery({
    ...repositoriesQueryOptions(host),
    enabled: open && (!!editing || !!parent),
  })
  const skills = useQuery({ ...skillsQueryOptions(), enabled: open })
  const models = useQuery({ ...modelsQueryOptions(host), enabled: open })
  // A task can depend on any task of its goal, and a subtask on any subtask of
  // its parent, so the choice is every page. A task with neither has no choice.
  const parentId = parent?.task.id ?? editing?.parent_id
  const tasks = useTaskLists(
    open && (parentId || goalId) ? [host] : [],
    parentId ? { parent: parentId } : { goal: goalId },
  )
  useEveryTaskPage(tasks, open)
  const create = useCreateTask(host, goalId)
  const createSubtask = useCreateSubtask(host)
  const update = useUpdateTask(host, editing?.id ?? "")
  const submit = editing ? update : parent ? createSubtask : create
  const defaults = useMemo(() => taskToFormValues(editing, steps), [editing, steps])
  const form = useForm<TaskFormValues>({
    resolver: zodResolver(taskFormSchema),
    defaultValues: defaults,
  })
  const dependencies = useFieldArray({ control: form.control, name: "depends_on" })
  useResetOnOpen(open, form, defaults, submit)
  useClearErrorOnEdit(form, submit)
  const agentValues = form.watch("agents")
  const hasModel = agentValues.every((agent) => agent.model.trim())
  const assigned = editing?.repo_id ?? parent?.task.repo_id
  const repository = assigned
    ? (repositories.data?.find((repo) => repo.id === assigned) ??
      (actualGoal?.repository?.id === assigned ? actualGoal.repository : undefined))
    : actualGoal?.repository
  const what = parent ? "subtask" : "task"
  const taskItems = tasks.rows
    .filter((task) => task.id !== editing?.id)
    .map((task) => ({ label: task.title, value: task.id }))
  const error = ApiError.is(submit.error) ? submit.error : null

  async function onSubmit(values: TaskFormValues) {
    try {
      const task = editing
        ? await update.mutateAsync(toUpdateTaskRequest(values))
        : parent
          ? await createSubtask.mutateAsync(
              toCreateSubtaskRequest(values, parent.task.id, parent.step.id),
            )
          : await create.mutateAsync(toCreateTaskRequest(values))
      toast.success(editing ? "Task updated" : parent ? "Subtask created" : "Task created", {
        description: task.title,
      })
      onOpenChange(false)
      if (!editing) onCreated?.(task)
    } catch {
      // Render the daemon error in the dialog.
    }
  }

  const goalPending = needsGoal && detail.isPending

  return (
    <FormDialog open={open} onOpenChange={onOpenChange} dirty={form.formState.isDirty}>
      <FormDialogContent
        className="sm:max-w-2xl"
        title={editing ? "Edit task" : `New ${what}`}
        description="One workflow agent runs each column."
        onSubmit={form.handleSubmit(onSubmit)}
        error={
          error
            ? {
                title: editing ? "Could not save task" : `Could not create ${what}`,
                error,
                showIcon: true,
              }
            : null
        }
        submitLabel={editing ? "Save changes" : `Create ${what}`}
        pending={submit.isPending}
        submitDisabled={goalPending || !hasModel}
        onKeyDown={submitOnChord}
      >
        <FormDialogBody>
          <Field data-invalid={form.formState.errors.title ? "" : undefined}>
            <FieldLabel htmlFor="task-title">Title</FieldLabel>
            <Input id="task-title" autoComplete="off" {...form.register("title")} />
            <FieldError>{form.formState.errors.title?.message}</FieldError>
          </Field>
          <Controller
            control={form.control}
            name="description"
            render={({ field }) => (
              <MarkdownField
                id="task-description"
                label="Description"
                description="Markdown for the workflow agents."
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
                name={field.name}
                ref={field.ref}
              />
            )}
          />
          <Field>
            <FieldLabel htmlFor="task-repo">Repository</FieldLabel>
            {goalPending || (assigned && !repository && repositories.isPending) ? (
              <Skeleton aria-label="Loading repository" className="h-9 w-full" />
            ) : (
              <RepositoryCombobox
                id="task-repo"
                repositories={repository ? [repository] : []}
                value={repository ? [repository.id] : []}
                onChange={() => {}}
                single
                disabled
              />
            )}
          </Field>
          <Field>
            <FieldLabel>Workflow agents</FieldLabel>
            <div className="flex flex-col gap-3">
              {goalPending ? <Skeleton aria-label="Loading steps" className="h-20 w-full" /> : null}
              {agentSteps(steps).map((step) => {
                const index = agentValues.findIndex((agent) => agent.step === step.id)
                if (index < 0) {
                  return <SharedColumnNote key={step.id} step={step} steps={steps} />
                }
                return (
                  <div key={step.id} className="grid gap-2 sm:grid-cols-[10rem_1fr_1fr]">
                    <span className="pt-2 text-sm font-medium">{step.title}</span>
                    <SkillsInput
                      control={form.control}
                      name={`agents.${index}.skills`}
                      ariaLabel={`${step.title} skills`}
                      suggestions={stepSkills(skills.data ?? [], step)}
                    />
                    <div>
                      <Controller
                        control={form.control}
                        name={`agents.${index}.model`}
                        render={({ field }) => (
                          <PinPicker
                            host={host}
                            label={`${step.title} runs on`}
                            model={field.value}
                            effort={agentValues[index]?.effort ?? ""}
                            onChange={(pin) => {
                              field.onChange(pin.model)
                              form.setValue(`agents.${index}.effort`, pin.effort, {
                                shouldDirty: true,
                              })
                            }}
                            models={models.data}
                          />
                        )}
                      />
                      {!agentValues[index]?.model.trim() ? (
                        <FieldDescription>Choose a model for {step.title}.</FieldDescription>
                      ) : null}
                    </div>
                  </div>
                )
              })}
            </div>
            <FieldDescription>Each row staffs one workflow column.</FieldDescription>
          </Field>
          {goalPending || !tasks.isComplete ? (
            <Skeleton aria-label="Loading dependencies" className="h-9 w-full" />
          ) : taskItems.length > 0 ? (
            <Field>
              <FieldLabel>Depends on</FieldLabel>
              {dependencies.fields.map((row, index) => (
                <div key={row.id} className="mb-2 flex gap-2">
                  <FormSelect
                    control={form.control}
                    name={`depends_on.${index}.task`}
                    ariaLabel={`Dependency ${index + 1}`}
                    placeholder={`Choose a ${what}`}
                    options={taskItems}
                    className="flex-1"
                  />
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon"
                    aria-label={`Remove dependency ${index + 1}`}
                    onClick={() => dependencies.remove(index)}
                  >
                    <XIcon />
                  </Button>
                </div>
              ))}
              <Button
                type="button"
                variant="outline"
                size="sm"
                className="self-start"
                onClick={() => dependencies.append({ task: "" })}
              >
                <PlusIcon />
                Add dependency
              </Button>
            </Field>
          ) : null}
        </FormDialogBody>
      </FormDialogContent>
    </FormDialog>
  )
}
