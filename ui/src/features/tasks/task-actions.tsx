import { BanIcon, PencilIcon, RotateCcwIcon, ServerIcon } from "lucide-react"
import { useRef, useState } from "react"
import { toast } from "sonner"

import type { Host, TaskRowDto } from "@/api"
import { ConfirmDialog } from "@/components/confirm-dialog"
import { type HeaderAction, HeaderActions } from "@/components/header-actions"
import { describeError } from "@/lib/format"
import { MoveTaskDialog } from "./move-task"
import { useCancelTask, useRetryTask } from "./queries"
import { canCancel, canEdit, canMove, canRetry, TASK_STATUS_META } from "./status"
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
  /** Actions of the surface itself, ahead of the task's own: the panel's icons. */
  leading?: HeaderAction[]
}) {
  const cancel = useCancelTask(host, task.id, !waitForCancel && !task.execution_context)
  const retry = useRetryTask(host, task.id)
  const [open, setOpen] = useState<"edit" | "cancel" | "move" | null>(null)

  const control = useRef<HTMLButtonElement>(null)

  function retryTask() {
    retry.mutate(undefined, {
      onSuccess: (result) =>
        toast.success(result.status === "failed" ? "Retry requested" : "Task retried", {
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
        }),
      onError: (error) => toast.error("Could not retry", { description: describeError(error) }),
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
      toast.success("Task cancelled", { description: "Cancellation confirmed." })
    else if (result.status === "finished")
      toast.success("Task finished before cancellation", { description: "The task completed." })
    else
      toast.success("Cancellation requested", {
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
    </>
  )
}
