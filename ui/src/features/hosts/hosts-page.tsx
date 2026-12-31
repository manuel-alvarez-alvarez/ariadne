/**
 * The Hosts screen: every host of the settings daemon's `GET /v1/hosts`, with
 * the facts `ariadne host ls` prints, live through `host_updated`.
 *
 * The table is five data columns wide and the row actions: Host (the icon and
 * the name over the kind and the endpoint), State (the Status, Held and Sync
 * pills), Load (three meters), Daemon (version and uptime) and Problem (the
 * whole error). The facts are the pills of the Forge tables (`fact-pill.tsx`),
 * and a narrow window folds the table as it folds those (`forge-table.tsx`).
 * The error of a host that answers is its last sync error or its sync warnings.
 *
 * Each row's "Sync now" asks for a full push to a named host
 * and "View logs" opens the shell's logs drawer on
 * the row's host.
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
 * the host picker does not change it.
 */

import { useMutation } from "@tanstack/react-query"
import {
  CircleCheckIcon,
  CircleXIcon,
  HourglassIcon,
  LoaderCircleIcon,
  PauseIcon,
  PencilIcon,
  PlusIcon,
  RefreshCwIcon,
  ScrollTextIcon,
  Trash2Icon,
  TriangleAlertIcon,
  UploadIcon,
} from "lucide-react"
import { type ReactNode, useContext, useRef, useState } from "react"
import { toast } from "sonner"

import { api, type HostView, LOCAL_HOST, unwrap, useHosts } from "@/api"
import { DataTable, TableEmpty } from "@/components/data-table"
import { FactPill, type Mark } from "@/components/fact-pill"
import { HostName } from "@/components/host-label"
import { HostLoadCell } from "@/components/host-load"
import { hostStatus } from "@/components/host-picker"
import { HostSyncPill } from "@/components/host-sync-state"
import { PageHeader } from "@/components/page-header"
import { RowMenu, RowMenuItem } from "@/components/row-menu"
import { Button } from "@/components/ui/button"
import { TableCell, TableRow } from "@/components/ui/table"
import { LINE, NO_LINE, PillWord } from "@/features/forge/forge-table"
import { OpenHostLogsContext } from "@/features/system/open-logs-context"
import { useHostDaemon } from "@/hooks/use-host-daemon"
import { cn, describeError, formatDuration } from "@/lib/format"
import { AddMachineDialog } from "./add-machine-dialog"
import { DiscardSetupDialog } from "./discard-setup-dialog"
import { HostFormDialog } from "./host-form-dialog"
import { type HostSetup, useHostSetups } from "./queries"
import { RemoveHostDialog } from "./remove-host-dialog"
import { UpdateMachineDialog } from "./update-machine-dialog"

const COLUMNS = [
  { header: "Host" },
  { header: "State" },
  { header: "Load" },
  { header: "Daemon" },
  { header: "Problem" },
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
        description="The machines this app reads. Add a machine, or edit or remove one here."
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
        fold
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
  const problem = host.unreachable ?? host.error ?? host.sync.error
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
      <HostCell name={name} kind={host.kind} address={host.endpoint} />
      <StateCell>
        <StatePill word="Status">
          <FactPill fact="Status" mark={hostStatus(host)} />
        </StatePill>
        {host.held ? (
          <StatePill word="Hold">
            <FactPill fact="Hold" mark={HELD_MARK} detail={host.held_reason ?? undefined} />
          </StatePill>
        ) : null}
        {name === LOCAL_HOST ? null : (
          <StatePill word="Sync">
            <HostSyncPill host={host} />
          </StatePill>
        )}
      </StateCell>
      <LoadCell>
        <HostLoadCell load={host} />
      </LoadCell>
      <DaemonCell last={!problem}>
        {host.url !== null && daemon
          ? `${daemon.version}${daemon.uptimeSecs === null ? "" : ` · up ${formatDuration(daemon.uptimeSecs)}`}`
          : "-"}
      </DaemonCell>
      <ProblemCell problem={problem} />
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
                    : `Sync now needs a ready host. This host is ${status}.`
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

/** The icon and the name of a host, over its kind and its address. */
function HostCell({
  name,
  kind,
  address,
}: {
  name: string
  kind: string
  address: string | null | undefined
}) {
  return (
    <TableCell className={cn(LINE, "whitespace-normal @min-[60rem]/table:min-w-56")}>
      <span className="flex min-w-0 flex-col gap-0.5">
        <HostName host={name} className="font-medium" wrap />
        <span className="text-xs text-muted-foreground [overflow-wrap:anywhere]">
          {kind}
          {address ? (
            <>
              {" · "}
              <span className="font-mono">{address}</span>
            </>
          ) : null}
        </span>
      </span>
    </TableCell>
  )
}

/** The pills of a row. The least width holds the longest state whole in WebKit too. */
function StateCell({ children }: { children: ReactNode }) {
  return (
    <TableCell className={cn(LINE, "whitespace-normal @min-[60rem]/table:min-w-40")}>
      <span className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs @min-[60rem]/table:gap-x-1">
        {children}
      </span>
    </TableCell>
  )
}

/** A pill and the word before it, which wrap as one. */
function StatePill({ word, children }: { word: string; children: ReactNode }) {
  return (
    <span className="flex min-w-0 items-center gap-1.5">
      <PillWord folded>{word}</PillWord>
      {children}
    </span>
  )
}

function LoadCell({ children }: { children: ReactNode }) {
  return (
    <TableCell className={LINE}>
      <span className="flex items-center gap-1.5">
        <PillWord folded className="text-xs">
          Load
        </PillWord>
        {children}
      </span>
    </TableCell>
  )
}

/** The daemon's facts. With no problem below, the folded cell shares its line with the menu. */
function DaemonCell({ last, children }: { last: boolean; children: ReactNode }) {
  return (
    <TableCell
      className={cn(
        last ? "@max-[60rem]/table:col-span-2" : LINE,
        "whitespace-normal @min-[60rem]/table:min-w-32",
      )}
    >
      <span className="flex items-baseline gap-1.5">
        <PillWord folded className="text-xs">
          Daemon
        </PillWord>
        <span className="min-w-0 [overflow-wrap:anywhere]">{children}</span>
      </span>
    </TableCell>
  )
}

/** The whole error. The folded one shares its line with the menu, which the keyboard meets last. */
function ProblemCell({ problem }: { problem: string | null | undefined }) {
  return (
    <TableCell
      className={cn(
        problem ? "@max-[60rem]/table:col-span-2" : NO_LINE,
        "whitespace-normal [overflow-wrap:anywhere] @min-[60rem]/table:min-w-40",
      )}
    >
      {problem || <span className="text-muted-foreground">-</span>}
    </TableCell>
  )
}

/** A host that starts no new work. */
const HELD_MARK: Mark = {
  label: "Held",
  icon: PauseIcon,
  tone: "bg-status-danger-soft text-status-danger-fg",
}

/** The icon and the tint of each state of a saved operation. */
const SETUP_MARKS: Record<HostSetup["state"], Omit<Mark, "label">> = {
  pending: { icon: HourglassIcon, tone: "bg-muted text-foreground/75" },
  running: { icon: LoaderCircleIcon, tone: "bg-status-active-soft text-status-active-fg" },
  incomplete: { icon: TriangleAlertIcon, tone: "bg-status-warn-soft text-status-warn-fg" },
  failed: { icon: CircleXIcon, tone: "bg-status-danger-soft text-status-danger-fg" },
  complete: { icon: CircleCheckIcon, tone: "bg-status-done-soft text-status-done-fg" },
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
  const problem = setup.steps.find((step) => step.error && !step.skipped)?.error
  const stopped = setup.state === "incomplete" || setup.state === "failed"
  return (
    <TableRow data-table-row>
      <HostCell name={setup.name} kind="ssh" address={setup.ssh} />
      <StateCell>
        <StatePill word="Status">
          <FactPill
            fact="Status"
            mark={{ ...SETUP_MARKS[setup.state], label: stateLabel(setup) }}
          />
        </StatePill>
      </StateCell>
      <LoadCell>-</LoadCell>
      <DaemonCell last={!problem}>-</DaemonCell>
      <ProblemCell problem={problem} />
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
