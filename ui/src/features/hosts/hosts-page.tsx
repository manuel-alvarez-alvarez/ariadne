/**
 * The Hosts screen: every host of the settings daemon's `GET /v1/hosts`, with
 * the facts `ariadne host ls` prints — name, kind, status, endpoint and
 * error — and its load and hold (a Load column of three meters, a Held badge),
 * live through `host_updated`. A Sync column shows each named host's sync
 * state line (`HostSyncState`). The error of a host that answers is its last
 * sync error or its sync warnings.
 *
 * Each row's "Sync now" asks for a full push to a named host
 * and "View logs" opens the shell's logs drawer on
 * the row's host. The actions column is held against the trailing edge, so a
 * narrow window scrolls the facts under it.
 *
 * Configured hosts and installed machines share this list. "Add machine"
 * opens one step-by-step dialog that installs Ariadne through SSH or connects
 * to a daemon that already runs (`add-machine-dialog.tsx`). Each row's Edit
 * and Remove change a host through `PATCH` and `DELETE /v1/hosts`; the table
 * follows `host_updated` and `host_deleted`. A host with a saved setup has an
 * "Update" action (`update-machine-dialog.tsx`). A saved setup that is not
 * complete has its own row, with "Continue setup" and, once it stopped,
 * "Discard setup". `GET /v1/host-setups` has no event, so the table reads it
 * every second while an operation runs. The screen reads `local` only, so
 * the header's host picker does not change it.
 */

import { useMutation } from "@tanstack/react-query"
import {
  PencilIcon,
  PlusIcon,
  RefreshCwIcon,
  ScrollTextIcon,
  Trash2Icon,
  UploadIcon,
} from "lucide-react"
import { useContext, useRef, useState } from "react"
import { toast } from "sonner"

import { api, type HostView, LOCAL_HOST, unwrap, useHosts } from "@/api"
import { DataTable, TableEmpty } from "@/components/data-table"
import { HostLabel } from "@/components/host-label"
import { HostLoadCell } from "@/components/host-load"
import { hostStatus } from "@/components/host-picker"
import { HostSyncState } from "@/components/host-sync-state"
import { PageHeader } from "@/components/page-header"
import { RowMenu, RowMenuItem } from "@/components/row-menu"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { TableCell, TableRow } from "@/components/ui/table"
import { OpenHostLogsContext } from "@/features/system/open-logs-context"
import { useHostDaemon } from "@/hooks/use-host-daemon"
import { describeError, formatDuration } from "@/lib/format"
import { AddMachineDialog } from "./add-machine-dialog"
import { DiscardSetupDialog } from "./discard-setup-dialog"
import { HostFormDialog } from "./host-form-dialog"
import { type HostSetup, useHostSetups } from "./queries"
import { RemoveHostDialog } from "./remove-host-dialog"
import { UpdateMachineDialog } from "./update-machine-dialog"

const COLUMNS = [
  { header: "Name" },
  { header: "Kind" },
  { header: "Status" },
  { header: "Sync" },
  { header: "Load" },
  { header: "Endpoint", className: "min-w-36" },
  { header: "Error", className: "min-w-28" },
  { header: "Daemon" },
  {},
]

type Row = { host: HostView; setup?: never } | { host?: never; setup: HostSetup }

export function HostsPage() {
  const { hosts, loaded, error, isPending, refetch } = useHosts()
  const setupQuery = useHostSetups()
  const setups = setupQuery.data ?? []
  const rows: Row[] = [
    ...(isPending ? [] : hosts.map((host) => ({ host }))),
    ...setups.filter((setup) => setup.state !== "complete").map((setup) => ({ setup })),
  ]
  const dialogTrigger = useRef<HTMLButtonElement>(null)
  const [updating, setUpdating] = useState<HostSetup | null>(null)
  const [continuing, setContinuing] = useState<string | null>(null)
  const [discarding, setDiscarding] = useState<string | null>(null)
  const [addOpen, setAddOpen] = useState(false)
  const [formOpen, setFormOpen] = useState(false)
  const [editing, setEditing] = useState<HostView | null>(null)
  const [removeOpen, setRemoveOpen] = useState(false)
  const [removing, setRemoving] = useState<string | null>(null)
  return (
    <div className="flex flex-col gap-4">
      <PageHeader
        title="Hosts"
        description="The machines this app reads. Add a machine, or edit or remove one here. local is the daemon of this machine."
        actions={
          <Button
            onClick={() => {
              dialogTrigger.current = null
              setContinuing(null)
              setAddOpen(true)
            }}
          >
            <PlusIcon />
            Add machine
          </Button>
        }
      />
      <DataTable
        pinnedEnd
        keepRowsWhilePending
        loadingLabel={isPending ? "Loading hosts" : "Loading saved setups"}
        columns={COLUMNS}
        query={{
          data: rows,
          cached: loaded,
          isPending: isPending || setupQuery.isPending,
          isError: Boolean(error),
          error,
          refetch,
        }}
        errorTitle="Could not load the hosts"
        empty={<TableEmpty title="No hosts" />}
        rowKey={(row) => (row.setup ? `setup:${row.setup.name}` : `host:${row.host.name}`)}
        renderRow={(row) => {
          if (row.setup) {
            const setup = row.setup
            return (
              <SetupRow
                setup={setup}
                onContinue={(trigger) => {
                  dialogTrigger.current = trigger
                  if (setup.operation === "update") {
                    setUpdating(setup)
                  } else {
                    setContinuing(setup.name)
                    setAddOpen(true)
                  }
                }}
                onDiscard={(trigger) => {
                  dialogTrigger.current = trigger
                  setDiscarding(setup.name)
                }}
              />
            )
          }
          const host = row.host
          const saved = setups.find((setup) => setup.name === host.name)
          return (
            <HostRow
              host={host}
              onUpdate={
                !setupQuery.isPending &&
                saved &&
                (saved.state === "complete" || saved.operation === "update")
                  ? (trigger) => {
                      dialogTrigger.current = trigger
                      setUpdating(saved)
                    }
                  : undefined
              }
              onEdit={(trigger) => {
                dialogTrigger.current = trigger
                setEditing(host)
                setFormOpen(true)
              }}
              onRemove={(trigger) => {
                dialogTrigger.current = trigger
                setRemoving(host.name)
                setRemoveOpen(true)
              }}
            />
          )
        }}
      />
      <UpdateMachineDialog
        finalFocus={dialogTrigger}
        setup={updating}
        onOpenChange={(open) => !open && setUpdating(null)}
      />
      <AddMachineDialog
        finalFocus={continuing ? dialogTrigger : undefined}
        open={addOpen}
        onOpenChange={setAddOpen}
        continueSetup={continuing}
      />
      <DiscardSetupDialog
        finalFocus={dialogTrigger}
        name={discarding}
        onClose={() => setDiscarding(null)}
      />
      <HostFormDialog
        finalFocus={dialogTrigger}
        open={formOpen}
        onOpenChange={setFormOpen}
        host={editing}
      />
      <RemoveHostDialog
        finalFocus={dialogTrigger}
        open={removeOpen}
        onOpenChange={setRemoveOpen}
        name={removing}
      />
    </div>
  )
}

type OpenDialog = (trigger: HTMLButtonElement | null) => void

/** One host: what the app reaches of it, and the daemon its stream names. */
function HostRow({
  host,
  onUpdate,
  onEdit,
  onRemove,
}: {
  host: HostView
  onUpdate?: OpenDialog
  onEdit: OpenDialog
  onRemove: OpenDialog
}) {
  const daemon = useHostDaemon(host.name)
  const openLogs = useContext(OpenHostLogsContext)
  const trigger = useRef<HTMLButtonElement>(null)
  const { name, status } = host
  const reconnect = useMutation({
    mutationFn: () =>
      unwrap(api(LOCAL_HOST).POST("/v1/hosts/{name}/reconnect", { params: { path: { name } } })),
    onError: (error) =>
      toast.error(`Could not reconnect ${name}`, { description: describeError(error) }),
  })
  const sync = useMutation({
    mutationFn: () =>
      unwrap(api(LOCAL_HOST).POST("/v1/hosts/{name}/sync", { params: { path: { name } } })),
    onError: (error) =>
      toast.error(`Could not sync ${name}`, { description: describeError(error) }),
  })
  return (
    <TableRow data-table-row>
      <TableCell>
        <HostLabel host={host.name} />
      </TableCell>
      <TableCell>{host.kind}</TableCell>
      <TableCell>
        <span className="flex flex-wrap items-center gap-1.5">
          {hostStatus(host).label}
          {host.held ? (
            <Badge variant="destructive">
              {host.held_reason ? `Held: ${host.held_reason}` : "Held"}
            </Badge>
          ) : null}
        </span>
      </TableCell>
      <TableCell className="min-w-36 whitespace-normal">
        {host.name === LOCAL_HOST ? "-" : <HostSyncState host={host} />}
      </TableCell>
      <TableCell>
        <HostLoadCell load={host} />
      </TableCell>
      <TableCell className="font-mono break-all whitespace-normal">
        {host.endpoint ?? "-"}
      </TableCell>
      <TableCell className="break-words whitespace-normal">
        {host.unreachable ?? host.error ?? host.sync.error ?? "-"}
      </TableCell>
      <TableCell>
        {host.url !== null && daemon
          ? `${daemon.version}${daemon.uptimeSecs === null ? "" : ` · up ${formatDuration(daemon.uptimeSecs)}`}`
          : "-"}
      </TableCell>
      <TableCell className="text-right">
        <RowMenu name={name} triggerRef={trigger} busy={sync.isPending || reconnect.isPending}>
          {onUpdate ? (
            <RowMenuItem label="Update" onClick={() => onUpdate(trigger.current)} />
          ) : null}
          {name !== LOCAL_HOST ? (
            <>
              <RowMenuItem
                label="Reconnect"
                icon={<RefreshCwIcon />}
                pending={reconnect.isPending}
                onClick={() => reconnect.mutate()}
              />
              <RowMenuItem
                label="Sync now"
                icon={<UploadIcon />}
                pending={sync.isPending}
                disabledReason={
                  status === "ready"
                    ? undefined
                    : `Sync now needs a ready host. ${name} is ${status}.`
                }
                onClick={() => sync.mutate()}
              />
            </>
          ) : null}
          <RowMenuItem label="View logs" icon={<ScrollTextIcon />} onClick={() => openLogs(name)} />
          <RowMenuItem label="Edit" icon={<PencilIcon />} onClick={() => onEdit(trigger.current)} />
          {name !== LOCAL_HOST ? (
            <RowMenuItem
              label="Remove"
              icon={<Trash2Icon />}
              destructive
              onClick={() => onRemove(trigger.current)}
            />
          ) : null}
        </RowMenu>
      </TableCell>
    </TableRow>
  )
}

/** The state of a saved operation, as the row says it. */
function stateLabel(setup: HostSetup): string {
  const noun = setup.operation === "update" ? "Update" : "Setup"
  return `${noun} ${setup.state}`
}

/**
 * A saved setup or update that is not complete. An update continues in the
 * update dialog, and only a setup is discarded: the daemon keeps update records.
 */
function SetupRow({
  setup,
  onContinue,
  onDiscard,
}: {
  setup: HostSetup
  onContinue: OpenDialog
  onDiscard: OpenDialog
}) {
  const trigger = useRef<HTMLButtonElement>(null)
  const stopped = setup.state === "incomplete" || setup.state === "failed"
  return (
    <TableRow data-table-row>
      <TableCell>{setup.name}</TableCell>
      <TableCell>ssh</TableCell>
      <TableCell>{stateLabel(setup)}</TableCell>
      <TableCell>-</TableCell>
      <TableCell>-</TableCell>
      <TableCell className="font-mono break-all whitespace-normal">{setup.ssh}</TableCell>
      <TableCell className="break-words whitespace-normal">
        {setup.steps.find((step) => step.error && !step.skipped)?.error ?? "-"}
      </TableCell>
      <TableCell>-</TableCell>
      <TableCell className="text-right">
        <RowMenu name={`${setup.name} ${setup.operation}`} triggerRef={trigger}>
          <RowMenuItem
            label={setup.operation === "update" ? "Continue update" : "Continue setup"}
            onClick={() => onContinue(trigger.current)}
          />
          {stopped && setup.operation === "setup" ? (
            <RowMenuItem
              label="Discard setup"
              destructive
              onClick={() => onDiscard(trigger.current)}
            />
          ) : null}
        </RowMenu>
      </TableCell>
    </TableRow>
  )
}
