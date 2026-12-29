import { BanIcon, EllipsisVerticalIcon, PencilIcon, RotateCcwIcon, ServerIcon } from "lucide-react"
import { useId, useState } from "react"
import { toast } from "sonner"

import type { Host, TaskRowDto } from "@/api"
import { ConfirmDialog } from "@/components/confirm-dialog"
import { IconButton } from "@/components/icon-button"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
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
}) {
  const cancel = useCancelTask(host, task.id, !waitForCancel && !task.execution_context)
  const retry = useRetryTask(host, task.id)
  const [open, setOpen] = useState<"edit" | "cancel" | "move" | null>(null)

  const retryHintId = useId()
  const showEdit = canEdit(task.status)
  const showCancel = canCancel(task.status)
  const showRetry = canRetry(task.status)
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
      <DropdownMenu>
        <DropdownMenuTrigger
          tabIndex={tabIndex}
          render={
            <IconButton
              icon={<EllipsisVerticalIcon />}
              label="More task actions"
              size={size}
              variant={variant}
              tabIndex={tabIndex}
              className={className}
              mark={retry.isPending ? "Retrying task" : undefined}
            />
          }
        />
        <DropdownMenuContent align="end" className="w-auto min-w-40">
          {showEdit && (
            <DropdownMenuItem onClick={() => setOpen("edit")}>
              <PencilIcon />
              Edit task
            </DropdownMenuItem>
          )}
          {(showRetry || retry.isPending) && (
            <DropdownMenuItem
              aria-label={retry.isPending ? "Retrying task" : "Retry task"}
              aria-describedby={retryHintId}
              disabled={retry.isPending}
              onClick={() => {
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
                  onError: (error) =>
                    toast.error("Could not retry", { description: describeError(error) }),
                })
              }}
            >
              <RotateCcwIcon />
              <span>
                {retry.isPending ? "Retrying task…" : "Retry task"}
                <span id={retryHintId} className="block text-xs text-muted-foreground">
                  {RETRY_HINT}
                </span>
              </span>
            </DropdownMenuItem>
          )}
          {showCancel && (
            <DropdownMenuItem variant="destructive" onClick={() => setOpen("cancel")}>
              <BanIcon />
              Cancel task
            </DropdownMenuItem>
          )}
          <DropdownMenuItem disabled={!canMove(task)} onClick={() => setOpen("move")}>
            <ServerIcon />
            Move to host
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>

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
