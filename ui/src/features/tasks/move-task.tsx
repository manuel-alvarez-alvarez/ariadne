import { useId, useState } from "react"
import { toast } from "sonner"

import { type Host, LOCAL_HOST, type TaskRowDto, useDaemonHosts } from "@/api"
import { ConfirmDialog } from "@/components/confirm-dialog"
import { RefreshWarning } from "@/components/error-state"
import { HostLabel, HostName } from "@/components/host-label"
import { HostOption } from "@/components/host-option"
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

/** The select's value for automatic placement; a host name is never empty. */
const AUTOMATIC = ""

export function MoveTaskDialog({
  host,
  task,
  onClose,
}: {
  host: Host
  task: Pick<TaskRowDto, "id" | "title">
  onClose: () => void
}) {
  const id = useId()
  const { hosts, isPending, error, refetch } = useDaemonHosts(host)
  const move = useMoveTask(host, task.id)
  const [target, setTarget] = useState(AUTOMATIC)
  const options = [
    AUTOMATIC,
    ...hosts.filter((one) => one.status === "ready").map((one) => one.name),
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
      confirmDisabled={isPending}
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
        {isPending ? (
          <Skeleton aria-label="Loading hosts" className="h-9 w-full" />
        ) : (
          <Select
            value={target}
            onValueChange={(value) => {
              setTarget(value ?? AUTOMATIC)
              move.reset()
            }}
            items={options.map((value) => ({ value, label: body(value) }))}
          >
            <SelectTrigger id={id} className="w-full">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {options.map((value) => (
                <SelectItem key={value} value={value}>
                  {body(value)}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        )}
        <FieldDescription>
          Automatic lets the daemon pick the host.
          {host === LOCAL_HOST ? null : (
            <>
              {" "}
              These are the hosts of <HostLabel host={host} />, where "local" is{" "}
              <HostLabel host={host} />.
            </>
          )}
        </FieldDescription>
        {error ? (
          <RefreshWarning
            what={
              host === LOCAL_HOST ? (
                "the hosts"
              ) : (
                <>
                  the hosts of <HostName host={host} />
                </>
              )
            }
            error={error}
            onRetry={refetch}
            cached={false}
          />
        ) : null}
      </Field>
    </ConfirmDialog>
  )
}
