import { BanIcon, PencilIcon, RotateCcwIcon, ServerIcon, Trash2Icon } from "lucide-react"
import { useRef, useState } from "react"
import { toast } from "sonner"

import { type Host, hasEnded, LOCAL_HOST, type TaskRowDto } from "@/api"
import { ConfirmDialog } from "@/components/confirm-dialog"
import { DeleteDialog } from "@/components/delete-dialog"
import { type HeaderAction, HeaderActions } from "@/components/header-actions"
import { describeError, plural } from "@/lib/format"
import { MoveTaskDialog } from "./move-task"
import { useCancelTask, useDeleteTask, useRetryTask } from "./queries"
import { canCancel, canEdit, canMove, canRetry, TASK_STATUS_META } from "./status"
import { openSubtasks } from "./subtasks"
import { EditTaskDialog } from "./task-form-dialog"

const RETRY_HINT = "Retry with the same branch and worktree"

export function TaskMenu({
  host,
  task,
  tabIndex,
  size,
  variant = "ghost",
  className,
  waitForCancel = false,
  leading = [],
  onDeleted,
}: {
  /** The daemon the task was read from, which receives the actions. */
  host: Host
  task: TaskRowDto
  /** `-1` on a card or a row, which is one tab stop: the panel has the keyboard route. */
  tabIndex?: number
  size?: "icon-xs" | "icon-sm"
  variant?: "ghost" | "outline"
  className?: string
  /** Keep cancellation from hiding its own dialog in lists that filter cancelled tasks. */
  waitForCancel?: boolean
  /** Actions of the surface itself, ahead of the task's own. */
  leading?: HeaderAction[]
  /** The task is gone: the panel that shows it closes. */
  onDeleted?: () => void
}) {
  const cancel = useCancelTask(host, task.id, !waitForCancel && !task.execution_context)
  const retry = useRetryTask(host, task.id)
  const deletion = useDeleteTask(host, task.id)
  const [open, setOpen] = useState<"edit" | "cancel" | "move" | "delete" | null>(null)

  const control = useRef<HTMLButtonElement>(null)
  // A cancel of a task also cancels each subtask of it that has not ended.
  const alsoCancelled = openSubtasks(task)

  const onHost = host === LOCAL_HOST ? "" : ` on ${host}`

  function retryTask() {
    retry.mutate(undefined, {
      onSuccess: (result) =>
        toast.success(
          `${result.status === "failed" ? "Retry requested" : "Task retried"}${onHost}`,
          {
            description:
              result.status === "failed"
                ? "The task remains failed until the worker acknowledges recovery."
                : result.status === "pending"
                  ? "Pending: waiting for dependencies or authorization."
                  : result.status === "ready"
                    ? "Ready to start, with the same branch and worktree."
                    : result.status === "in_progress"
                      ? "In progress, with the same branch and worktree."
                      : `Status: ${TASK_STATUS_META[result.status].label}`,
          },
        ),
      onError: (error) =>
        toast.error(`Could not retry${onHost}`, { description: describeError(error) }),
    })
  }

  function close() {
    setOpen(null)
    cancel.reset()
  }

  async function confirmCancel() {
    // The response can remove the row before its mutation observer runs callbacks.
    const result = await cancel.mutateAsync().catch(() => undefined)
    if (!result) return
    close()
    if (result.status === "cancelled")
      toast.success(`Task cancelled${onHost}`, { description: "Cancellation confirmed." })
    else if (result.status === "finished")
      toast.success(`Task finished before cancellation${onHost}`, {
        description: "The task completed.",
      })
    else
      toast.success(`Cancellation requested${onHost}`, {
        description: `Status: ${TASK_STATUS_META[result.status].label}`,
      })
  }

  return (
    <>
      <HeaderActions
        menuLabel="More task actions"
        controlRef={control}
        size={size}
        variant={variant}
        menu={{ tabIndex, className, mark: retry.isPending ? "Retrying task" : undefined }}
        actions={[
          ...leading,
          ...(canEdit(task.status)
            ? [{ label: "Edit task", icon: <PencilIcon />, onSelect: () => setOpen("edit") }]
            : []),
          ...(canRetry(task.status) || retry.isPending
            ? [
                {
                  label: retry.isPending ? "Retrying task" : "Retry task",
                  icon: <RotateCcwIcon />,
                  hint: RETRY_HINT,
                  pending: retry.isPending,
                  onSelect: retryTask,
                },
              ]
            : []),
          ...(canCancel(task.status)
            ? [
                {
                  label: "Cancel task",
                  icon: <BanIcon />,
                  destructive: true,
                  onSelect: () => setOpen("cancel"),
                },
              ]
            : []),
          {
            label: "Move to host",
            icon: <ServerIcon />,
            disabled: !canMove(task),
            onSelect: () => setOpen("move"),
          },
          ...(hasEnded(task.status)
            ? [
                {
                  label: "Delete task",
                  icon: <Trash2Icon />,
                  destructive: true,
                  onSelect: () => setOpen("delete"),
                },
              ]
            : []),
        ]}
      />

      {open === "move" && <MoveTaskDialog host={host} task={task} onClose={close} />}
      {open === "edit" && (
        <EditTaskDialog
          host={host}
          taskId={task.id}
          open
          onOpenChange={(next) => {
            if (!next) close()
          }}
        />
      )}

      <ConfirmDialog
        open={open === "cancel"}
        onClose={close}
        finalFocus={control}
        title="Cancel this task?"
        description={
          <>
            <strong>Cancelled</strong> is terminal: no agent will work on{" "}
            <span className="font-medium">{task.title}</span> again, and nothing moves it back.
            {alsoCancelled > 0
              ? ` ${plural(alsoCancelled, "subtask")} of it ${alsoCancelled === 1 ? "is" : "are"} cancelled too.`
              : null}
          </>
        }
        confirmLabel="Cancel task"
        // "Cancel" is the dangerous verb here, so the safe way out is spelled out.
        dismissLabel="Keep task"
        destructive
        pending={cancel.isPending}
        error={cancel.error}
        onConfirm={() => void confirmCancel()}
      />

      <DeleteDialog
        open={open === "delete"}
        onOpenChange={(next) => {
          if (!next) close()
        }}
        finalFocus={control}
        title="Delete this task?"
        description={
          <>
            <span className="font-medium text-foreground">{task.title}</span> and every session that
            ran it are removed for good. Its branch and its worktree stay on disk.
          </>
        }
        confirmLabel="Delete task"
        errorTitle="Could not delete the task"
        pending={deletion.isPending}
        inUseTitle="This task cannot be deleted now"
        inUseDescription="Nothing was deleted."
        onDelete={async () => {
          await deletion.mutateAsync()
          toast.success(`Task deleted${onHost}`, {
            description: task.title,
          })
        }}
        onDeleted={onDeleted}
      />
    </>
  )
}
