/**
 * What a user can do to a goal: add a task, complete it, cancel it, delete it.
 *
 * The last three are confirmed first — completing tears the goal's sessions down,
 * cancelling tears those and its worktrees down, deleting drops the goal and
 * every trace of it — and each surfaces the daemon's 409 in the dialog rather
 * than closing on a failure ("this goal is running again" is the one a user
 * will actually hit).
 *
 * They divide the lifecycle between them, the way `ariadne goal` does:
 * completing and cancelling belong to a goal that has not stopped, deleting to
 * one that has. So the menu always has something to show and every dialog is
 * always mounted. An action that goes away mid-flow (cancelling is optimistic,
 * so the goal is terminal by the time the request leaves) leaves its dialog
 * behind to finish, spinner, refusal and all.
 *
 * Completing is normally the orchestrator's own call, once its plan did what
 * the goal asked for. It is here for the goal whose orchestrator is gone or
 * will not start, which is otherwise one nothing can close.
 */

import { BanIcon, CircleCheckIcon, PlusIcon, Trash2Icon } from "lucide-react"
import { type RefObject, useEffect, useRef, useState } from "react"
import { toast } from "sonner"

import { type GoalDto, type Host, LOCAL_HOST } from "@/api"
import { ConfirmDialog } from "@/components/confirm-dialog"
import { DeleteDialog } from "@/components/delete-dialog"
import { type HeaderAction, HeaderActions } from "@/components/header-actions"
import { useCancelGoal, useCompleteGoal, useDeleteGoal } from "./queries"
import { isTerminalGoalStatus } from "./status"

export function GoalActions({
  host,
  goal,
  onNewTask,
  onDeleted,
}: {
  host: Host
  goal: GoalDto
  /** Opens the new task form; absent for a goal that takes no task. */
  onNewTask?: () => void
  /**
   * The goal has stopped existing, so whatever is showing it has to stop too.
   * The panel hands its own close in, so deleting leaves the board exactly the
   * way Escape would (see `routes/panel-history.ts`).
   */
  onDeleted?: () => void
}) {
  const [completeOpen, setCompleteOpen] = useState(false)
  const [cancelOpen, setCancelOpen] = useState(false)
  const [deleteOpen, setDeleteOpen] = useState(false)
  const cancel = useCancelGoal(host, goal.id)
  const complete = useCompleteGoal(host, goal.id)

  const control = useRef<HTMLButtonElement>(null)

  const actions: HeaderAction[] = []
  if (onNewTask)
    actions.push({ label: "New task", icon: <PlusIcon />, primary: true, onSelect: onNewTask })
  // Only an active goal can be completed: one still being planned has no plan
  // to have done anything.
  if (goal.status === "active")
    actions.push({
      label: "Complete goal",
      icon: <CircleCheckIcon />,
      primary: true,
      onSelect: () => setCompleteOpen(true),
    })
  // A running goal still owns agent sessions and git worktrees that only
  // cancelling tears down, so the daemon refuses to delete one — and Delete is
  // never offered rather than offered and refused.
  actions.push(
    isTerminalGoalStatus(goal.status)
      ? {
          label: "Delete goal",
          icon: <Trash2Icon />,
          destructive: true,
          onSelect: () => setDeleteOpen(true),
        }
      : {
          label: "Cancel goal",
          // The same icon the task's cancel wears: one verb, one glyph.
          icon: <BanIcon />,
          destructive: true,
          onSelect: () => setCancelOpen(true),
        },
  )

  return (
    <>
      <HeaderActions actions={actions} menuLabel="More goal actions" controlRef={control} />

      <CompleteGoalDialog
        host={host}
        goal={goal}
        open={completeOpen}
        onOpenChange={setCompleteOpen}
        complete={complete}
        finalFocus={control}
      />
      <CancelGoalDialog
        host={host}
        goal={goal}
        open={cancelOpen}
        onOpenChange={setCancelOpen}
        cancel={cancel}
        finalFocus={control}
      />
      <DeleteGoalDialog
        host={host}
        goal={goal}
        open={deleteOpen}
        onOpenChange={setDeleteOpen}
        onDeleted={onDeleted}
        finalFocus={control}
      />
    </>
  )
}

/**
 * Completing is the ordinary ending, so it is not destructive — but it is not
 * undoable either, and the daemon refuses it while a task is still going. The
 * refusal names those tasks, and it is shown here rather than swallowed.
 */
function CompleteGoalDialog({
  host,
  goal,
  open,
  onOpenChange,
  complete,
  finalFocus,
}: {
  host: Host
  goal: GoalDto
  open: boolean
  onOpenChange: (open: boolean) => void
  complete: ReturnType<typeof useCompleteGoal>
  finalFocus: RefObject<HTMLButtonElement | null>
}) {
  useEffect(() => {
    if (open) complete.reset()
  }, [open, complete.reset])

  async function confirm() {
    try {
      await complete.mutateAsync()
      toast.success(host === LOCAL_HOST ? "Goal completed" : `Goal completed on ${host}`, {
        description: goal.title,
      })
      onOpenChange(false)
    } catch {
      // Shown in the dialog.
    }
  }

  return (
    <ConfirmDialog
      open={open}
      onClose={() => onOpenChange(false)}
      className="sm:max-w-lg"
      finalFocus={finalFocus}
      title="Complete this goal?"
      description={
        <>
          <span className="font-medium text-foreground">{goal.title}</span> is done: its remaining
          sessions are torn down and nothing of it is picked up again. Ariadne refuses this while
          any task is still going.
        </>
      }
      confirmLabel="Complete goal"
      pending={complete.isPending}
      error={complete.error}
      errorTitle="Could not complete the goal"
      onConfirm={() => void confirm()}
    />
  )
}

function CancelGoalDialog({
  host,
  goal,
  open,
  onOpenChange,
  cancel,
  finalFocus,
}: {
  host: Host
  goal: GoalDto
  open: boolean
  onOpenChange: (open: boolean) => void
  /** Owned by `GoalActions`: the optimistic flip unmounts this dialog's action. */
  cancel: ReturnType<typeof useCancelGoal>
  finalFocus: RefObject<HTMLButtonElement | null>
}) {
  useEffect(() => {
    if (open) cancel.reset()
  }, [open, cancel.reset])

  async function confirm() {
    try {
      await cancel.mutateAsync()
      toast.success(host === LOCAL_HOST ? "Goal cancelled" : `Goal cancelled on ${host}`, {
        description: goal.title,
      })
      onOpenChange(false)
    } catch {
      // Shown in the dialog.
    }
  }

  return (
    <ConfirmDialog
      open={open}
      onClose={() => onOpenChange(false)}
      className="sm:max-w-lg"
      finalFocus={finalFocus}
      title="Cancel this goal?"
      description={
        <>
          <span className="font-medium text-foreground">{goal.title}</span> stops here: its running
          sessions are torn down and its unfinished tasks will not be picked up again. This cannot
          be undone.
        </>
      }
      confirmLabel="Cancel goal"
      // "Cancel" is the dangerous verb here, so the safe way out is spelled out.
      dismissLabel="Keep goal"
      destructive
      pending={cancel.isPending}
      error={cancel.error}
      errorTitle="Could not cancel the goal"
      onConfirm={() => void confirm()}
    />
  )
}

/**
 * Deleting is the one action with nothing after it: the goal and its tasks go,
 * and the daemon keeps no copy. So the question names what goes rather than
 * only asking whether to go ahead — the same thing `ariadne goal rm` asks
 * before it deletes.
 *
 * The 409 the daemon answers a goal that is running again with is handled by
 * `DeleteDialog`, along with the rest of the shape this shares with the
 * profile's and the repository's.
 */
function DeleteGoalDialog({
  host,
  goal,
  open,
  onOpenChange,
  onDeleted,
  finalFocus,
}: {
  host: Host
  goal: GoalDto
  open: boolean
  onOpenChange: (open: boolean) => void
  onDeleted?: () => void
  finalFocus: RefObject<HTMLButtonElement | null>
}) {
  const deleteGoal = useDeleteGoal(host, goal.id)

  return (
    <DeleteDialog
      open={open}
      onOpenChange={onOpenChange}
      className="sm:max-w-lg"
      finalFocus={finalFocus}
      title="Delete this goal?"
      description={
        <>
          <span className="font-medium text-foreground">{goal.title}</span> and everything under it
          — its tasks and every session that ran them — are removed for good. This cannot be undone
          and none of it can be recovered afterwards.
        </>
      }
      confirmLabel="Delete goal"
      errorTitle="Could not delete the goal"
      pending={deleteGoal.isPending}
      inUseTitle="This goal is running again"
      inUseDescription="Only a goal that has stopped can be deleted — cancel it first, which is what tears its sessions and worktrees down."
      onDelete={async () => {
        await deleteGoal.mutateAsync()
        toast.success(host === LOCAL_HOST ? "Goal deleted" : `Goal deleted on ${host}`, {
          description: goal.title,
        })
      }}
      onDeleted={onDeleted}
    />
  )
}
