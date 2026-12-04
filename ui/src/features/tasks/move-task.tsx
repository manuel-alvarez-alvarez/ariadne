/**
 * "Move to host": the menu item of the task card, the task row and the task
 * panel, and the picker it opens.
 *
 * The item is offered on every task and enabled where {@link canMove} says so;
 * the daemon is still the authority, and its refusal is shown in the dialog as
 * it came. Nothing is patched before it answers: where an automatic placement
 * lands is the daemon's answer, and the new host arrives with `task_updated`.
 *
 * The hosts offered are the settings daemon's. A task read from a named host
 * is moved by that daemon, whose host names this app does not list, so only
 * "Automatic" is offered for it.
 */

import { EllipsisVerticalIcon, ServerIcon } from "lucide-react"
import { useId, useState } from "react"
import { toast } from "sonner"

import { type Host, LOCAL_HOST, type TaskDto, useHosts } from "@/api"
import { ConfirmDialog } from "@/components/confirm-dialog"
import { HostOption } from "@/components/host-option"
import { IconButton } from "@/components/icon-button"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { Skeleton } from "@/components/ui/skeleton"
import { useMoveTask } from "./queries"
import { canMove } from "./status"

/** The select's value for automatic placement; a host name is never empty. */
const AUTOMATIC = ""

export function TaskMenu({
  host,
  task,
  tabIndex,
  size,
  variant = "ghost",
  className,
}: {
  /** The daemon the task was read from, which takes the move. */
  host: Host
  task: TaskDto
  /** `-1` on a card or a row, which is one tab stop: the panel has the keyboard route. */
  tabIndex?: number
  size?: "icon-xs" | "icon-sm"
  variant?: "ghost" | "outline"
  className?: string
}) {
  const [moving, setMoving] = useState(false)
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
            />
          }
        />
        <DropdownMenuContent align="end" className="w-auto min-w-40">
          <DropdownMenuItem disabled={!canMove(task)} onClick={() => setMoving(true)}>
            <ServerIcon />
            Move to host
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      {/* Mounted only while open: a board of tasks reads no hosts for it, and
          each opening starts on "Automatic" with no earlier refusal. */}
      {moving && <MoveTaskDialog host={host} task={task} onClose={() => setMoving(false)} />}
    </>
  )
}

function MoveTaskDialog({
  host,
  task,
  onClose,
}: {
  host: Host
  task: TaskDto
  onClose: () => void
}) {
  const id = useId()
  const { hosts, isPending } = useHosts()
  const move = useMoveTask(host, task.id)
  const [target, setTarget] = useState(AUTOMATIC)
  const listed = host === LOCAL_HOST
  const options = [
    { value: AUTOMATIC, label: "Automatic" },
    ...(listed ? hosts.filter((one) => one.status === "ready") : []).map((one) => ({
      value: one.name,
      label: one.name,
    })),
  ]
  const body = (value: string) =>
    value === AUTOMATIC ? (
      "Automatic"
    ) : (
      <HostOption name={value} row={hosts.find((one) => one.name === value)} />
    )

  return (
    <ConfirmDialog
      open
      onClose={onClose}
      title="Move to host"
      description={
        <>
          Pick where <span className="font-medium">{task.title}</span> runs.
        </>
      }
      confirmLabel="Move"
      pending={move.isPending}
      confirmDisabled={listed && isPending}
      error={move.error}
      errorTitle="Could not move task"
      onConfirm={() =>
        move.mutate(target === AUTOMATIC ? null : target, {
          onSuccess: (result) => {
            onClose()
            toast.success("Task moved", { description: result.title })
          },
        })
      }
    >
      <Field>
        <FieldLabel htmlFor={id}>Host</FieldLabel>
        {listed && isPending ? (
          <Skeleton aria-label="Loading hosts" className="h-9 w-full" />
        ) : (
          <Select
            value={target}
            onValueChange={(value) => {
              setTarget(value ?? AUTOMATIC)
              move.reset()
            }}
            items={options.map((option) => ({ value: option.value, label: body(option.value) }))}
          >
            <SelectTrigger id={id} className="w-full">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {options.map((option) => (
                <SelectItem key={option.value} value={option.value}>
                  {body(option.value)}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        )}
        <FieldDescription>
          {listed
            ? "Automatic lets the daemon pick the host."
            : `Automatic lets ${host} pick. This app does not list the hosts of ${host}.`}
        </FieldDescription>
      </Field>
    </ConfirmDialog>
  )
}
