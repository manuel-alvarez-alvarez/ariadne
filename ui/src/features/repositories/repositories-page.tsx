/**
 * The repositories screen: the checkouts Ariadne knows about, as one table.
 *
 * The table is five data columns wide and the row actions: Repository (the path
 * and, muted below, its base branch), Forge (the kind, `owner/name` and the
 * webhook pill), Setup (the workflow and, below, the permission mode), Hosts (a
 * pill per named host) and Description. The rows do not expand — everything a
 * repository is is already in the row, and the edit dialog is where the rest of
 * it happens. That is the one deliberate difference from the profiles screen
 * this otherwise follows.
 *
 * Goals reference these live: a goal is created against registered
 * repositories, and an edit here shows up in every goal that works in one.
 * Nothing polls — the SSE dispatcher invalidates the list, so a repository
 * registered from the CLI shows up on its own.
 */

import { useQuery } from "@tanstack/react-query"
import {
  CheckIcon,
  GitBranchIcon,
  MinusIcon,
  PencilIcon,
  PlusIcon,
  Trash2Icon,
  XIcon,
} from "lucide-react"
import { useRef, useState } from "react"
import { Link } from "react-router-dom"
import { type ForgeTunnelDto, type HostView, LOCAL_HOST, type RepositoryDto, useHosts } from "@/api"
import { CopyableId, MiddleTruncated } from "@/components/copyable-id"
import { DataTable } from "@/components/data-table"
import { HostLabel } from "@/components/host-label"
import { LocalNote } from "@/components/local-note"
import { PageHeader } from "@/components/page-header"
import { RowMenu, RowMenuItem } from "@/components/row-menu"
import { Button } from "@/components/ui/button"
import { Skeleton } from "@/components/ui/skeleton"
import { TableCell, TableRow } from "@/components/ui/table"
import { cn } from "@/lib/format"
import { paths } from "@/routes/paths"

import { DeleteRepositoryDialog } from "./delete-repository-dialog"
import { forgeKindLabel, forgeRepositoryLabel } from "./forge"
import { NoRepositories as SharedNoRepositories } from "./no-repositories"
import { permissionModeLabel } from "./permission-modes"
import { repositoriesQueryOptions, tunnelQueryOptions } from "./queries"
import { RepositoryFormDialog } from "./repository-form-dialog"
import { WebhookPill } from "./webhook-pill"

const HOSTS_COLUMN = { header: "Hosts" }
const COLUMNS = [
  { header: "Repository" },
  { header: "Forge" },
  { header: "Setup" },
  HOSTS_COLUMN,
  // Wide enough to be a sentence rather than a word per line: what made the
  // rows of this table 130px tall was a description with nothing to wrap in.
  { header: "Description", className: "min-w-48" },
  {},
]

export function RepositoriesPage() {
  // The dialogs keep their subject after closing so the exit animation still
  // has something to render; only `open` flips on close.
  const dialogTrigger = useRef<HTMLButtonElement>(null)
  const [formOpen, setFormOpen] = useState(false)
  const [editing, setEditing] = useState<RepositoryDto | null>(null)
  const [deleteOpen, setDeleteOpen] = useState(false)
  const [deleting, setDeleting] = useState<RepositoryDto | null>(null)

  const repositories = useQuery(repositoriesQueryOptions("local"))
  // Whether a polling hook is the tunnel being off or a hook that failed.
  const tunnel = useQuery(tunnelQueryOptions())
  const { hosts, isPending } = useHosts()
  const named = hosts.filter((host) => host.name !== LOCAL_HOST)

  function openCreate() {
    setEditing(null)
    setFormOpen(true)
  }

  function openEdit(repository: RepositoryDto, trigger: HTMLButtonElement | null) {
    dialogTrigger.current = trigger
    setEditing(repository)
    setFormOpen(true)
  }

  function openDelete(repository: RepositoryDto, trigger: HTMLButtonElement | null) {
    dialogTrigger.current = trigger
    setDeleting(repository)
    setDeleteOpen(true)
  }

  return (
    <div className="flex flex-col gap-4">
      <PageHeader
        title="Repositories"
        description="The git checkouts goals are created against. Each row shows the path and the branch task worktrees are cut from, the forge and its webhook, the workflow and how agents' permission requests are answered, the hosts that hold a checkout, and what it is for."
        actions={
          <Button onClick={openCreate}>
            <PlusIcon />
            Register repository
          </Button>
        }
      />
      <LocalNote />

      <DataTable
        pinnedEnd
        query={repositories}
        errorTitle="Could not load repositories"
        columns={
          !isPending && named.length === 0
            ? COLUMNS.filter((column) => column !== HOSTS_COLUMN)
            : COLUMNS
        }
        empty={<NoRepositories onCreate={openCreate} />}
        rowKey={(repository) => repository.id}
        renderRow={(repository) => (
          <RepositoryRow
            repository={repository}
            tunnel={tunnel.data}
            tunnelFailed={tunnel.isError}
            hosts={named}
            hostsPending={isPending}
            onEdit={(trigger) => openEdit(repository, trigger)}
            onDelete={(trigger) => openDelete(repository, trigger)}
          />
        )}
      />

      <RepositoryFormDialog
        finalFocus={editing ? dialogTrigger : undefined}
        open={formOpen}
        onOpenChange={setFormOpen}
        repository={editing}
      />
      <DeleteRepositoryDialog
        finalFocus={dialogTrigger}
        open={deleteOpen}
        onOpenChange={setDeleteOpen}
        repository={deleting}
      />
    </div>
  )
}

function RepositoryRow({
  repository,
  tunnel,
  tunnelFailed,
  hosts,
  hostsPending,
  onEdit,
  onDelete,
}: {
  repository: RepositoryDto
  tunnel: ForgeTunnelDto | undefined
  tunnelFailed: boolean
  hostsPending: boolean
  hosts: HostView[]
  onEdit: (trigger: HTMLButtonElement | null) => void
  onDelete: (trigger: HTMLButtonElement | null) => void
}) {
  const trigger = useRef<HTMLButtonElement>(null)
  return (
    <TableRow data-table-row>
      {/* The path is what this screen is visited for: it is read here on its
          way into a terminal, so it is one click onto the clipboard rather
          than a retype, and the ellipsis goes in the middle — the checkout's
          own name is the last segment, which cutting the end would take.
          `max-w-*` on the cell is what makes the ellipsis possible at all: the
          cell's own `whitespace-nowrap` would otherwise widen the column to
          the longest path there is. It is a hard cap below `lg`, where the
          full width the path would take is the width the description needs to
          be prose. */}
      <TableCell className="max-w-36 lg:max-w-96">
        <span className="flex flex-col gap-0.5">
          <span className="font-medium">
            <CopyableId value={repository.path} label="repository path" truncate="middle" />
          </span>
          <span
            className="flex items-center gap-1 text-muted-foreground"
            title={`Base branch ${repository.base_branch}`}
          >
            <GitBranchIcon aria-hidden className="size-3.5 shrink-0" />
            <MiddleTruncated value={repository.base_branch} title={repository.base_branch} />
          </span>
        </span>
      </TableCell>
      <TableCell>
        {repository.forge ? (
          <span className="flex flex-col gap-0.5" title={forgeRepositoryLabel(repository.forge)}>
            <span>
              {forgeKindLabel(repository.forge.kind)}
              {repository.forge.enabled ? null : (
                <span className="text-muted-foreground"> · off</span>
              )}
            </span>
            <span className="font-mono text-muted-foreground">
              {repository.forge.owner}/{repository.forge.name}
            </span>
            <WebhookPill forge={repository.forge} tunnel={tunnel} failed={tunnelFailed} />
          </span>
        ) : (
          <span className="text-muted-foreground">none</span>
        )}
      </TableCell>
      <TableCell className="max-w-24 lg:max-w-56">
        <span className="flex flex-col gap-0.5">
          <Link
            to={paths.workflow(repository.default_workflow)}
            className="flex min-w-0 rounded-xs underline-offset-3 outline-none hover:underline focus-visible:ring-3 focus-visible:ring-ring/50"
          >
            <MiddleTruncated
              value={repository.default_workflow}
              title={repository.default_workflow}
            />
          </Link>
          <span className="text-muted-foreground">
            {permissionModeLabel(repository.permission_mode)}
          </span>
        </span>
      </TableCell>
      {hostsPending ? (
        <TableCell>
          <Skeleton aria-label="Loading hosts" className="h-5 w-24" />
        </TableCell>
      ) : hosts.length === 0 ? null : (
        <TableCell>
          <ul aria-label="Checkouts" className="flex flex-wrap gap-1">
            {hosts.map((host) => (
              <HostCheckout key={host.name} host={host} repository={repository} />
            ))}
          </ul>
        </TableCell>
      )}
      <TableCell className="min-w-48 whitespace-normal text-muted-foreground">
        {repository.description ?? <span className="italic">no description</span>}
      </TableCell>
      <TableCell className="text-right">
        <RowMenu name={repository.path} triggerRef={trigger}>
          <RowMenuItem label="Edit" icon={<PencilIcon />} onClick={() => onEdit(trigger.current)} />
          <RowMenuItem
            label="Remove"
            icon={<Trash2Icon />}
            destructive
            onClick={() => onDelete(trigger.current)}
          />
        </RowMenu>
      </TableCell>
    </TableRow>
  )
}

/**
 * One host's pill for a repository: a check for a checkout, dimmed with a muted
 * cross without one, and a dash for a host that never synced, whose empty
 * `missing_repositories` proves nothing. The reason is the tooltip and the
 * accessible name, since the pill itself is only the host's name.
 */
function HostCheckout({ host, repository }: { host: HostView; repository: RepositoryDto }) {
  const known = Boolean(host.sync.last_in_sync_at)
  const missing =
    known && host.sync.missing_repositories.some((entry) => entry.id === repository.id)
  const reason = !known
    ? "Not known yet"
    : !missing
      ? "checkout"
      : repository.forge
        ? "no checkout"
        : "no forge to match by"
  const title = known ? `${host.name}: ${reason}` : reason
  const Icon = !known ? MinusIcon : missing ? XIcon : CheckIcon
  return (
    <li>
      <span
        role="img"
        aria-label={`${host.name}: ${reason}`}
        title={title}
        className={cn("inline-flex items-center gap-1", missing ? "opacity-60" : undefined)}
      >
        <HostLabel host={host.name} title={title} />
        <Icon
          aria-hidden
          className={cn("size-3.5", known && !missing ? undefined : "text-muted-foreground")}
        />
      </span>
    </li>
  )
}

function NoRepositories({ onCreate }: { onCreate: () => void }) {
  return (
    <SharedNoRepositories
      // The table's own frame is the box here.
      emphasis="quiet"
      className="border-0 py-10"
      // This is the screen that registers them, so the way out is the form.
      action={
        <Button variant="outline" size="sm" onClick={onCreate}>
          <PlusIcon />
          Register repository
        </Button>
      }
    />
  )
}
