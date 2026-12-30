/**
 * The repositories screen: the checkouts Ariadne knows about, as one table.
 *
 * The table is five data columns wide and the row actions: Repository (the path
 * and, muted below, its base branch), Forge (`owner/name` over a pill for the
 * kind and the webhook pill), Setup (a labelled row each for the workflow and
 * the permission mode), Hosts (a pill per named host) and Description. The facts
 * are the pills of the Forge tables (`fact-pill.tsx`), and a narrow window folds
 * the table as it folds those (`forge-table.tsx`). The rows do not expand:
 * everything a repository is is already in the row, and the edit dialog is where
 * the rest of it happens.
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
  PlugIcon,
  PlusIcon,
  PowerOffIcon,
  Trash2Icon,
  UnlinkIcon,
  WorkflowIcon,
  XIcon,
} from "lucide-react"
import { type ReactNode, useRef, useState } from "react"

import {
  type ForgeDto,
  type ForgeTunnelDto,
  type HostView,
  LOCAL_HOST,
  type RepositoryDto,
  useHosts,
} from "@/api"
import { CopyableId, MiddleTruncated } from "@/components/copyable-id"
import { DataTable } from "@/components/data-table"
import { FactPill, type Mark } from "@/components/fact-pill"
import { HostDot } from "@/components/host-dot"
import { LocalNote } from "@/components/local-note"
import { PageHeader } from "@/components/page-header"
import { RowMenu, RowMenuItem } from "@/components/row-menu"
import { Button } from "@/components/ui/button"
import { Skeleton } from "@/components/ui/skeleton"
import { TableCell, TableRow } from "@/components/ui/table"
import { FOLDED_ONLY, LINE } from "@/features/forge/forge-table"
import { cn } from "@/lib/format"
import { paths } from "@/routes/paths"

import { DeleteRepositoryDialog } from "./delete-repository-dialog"
import { forgeKindLabel, forgeRepositoryLabel } from "./forge"
import { NoRepositories as SharedNoRepositories } from "./no-repositories"
import { permissionModeMark } from "./permission-modes"
import { repositoriesQueryOptions, tunnelQueryOptions } from "./queries"
import { RepositoryFormDialog } from "./repository-form-dialog"
import { WebhookPill } from "./webhook-pill"

const HOSTS_COLUMN = { header: "Hosts" }
const COLUMNS = [
  { header: "Repository" },
  { header: "Forge" },
  { header: "Setup" },
  HOSTS_COLUMN,
  { header: "Description" },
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
        fold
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
          the longest path there is. The folded cell has the whole row. */}
      <TableCell className={cn(LINE, "@min-[60rem]/table:max-w-44 @min-[75rem]/table:max-w-80")}>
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
      <TableCell className={cn(LINE, "@min-[60rem]/table:max-w-48")}>
        {repository.forge ? (
          <span className="flex flex-col gap-1">
            <MiddleTruncated
              value={`${repository.forge.owner}/${repository.forge.name}`}
              title={forgeRepositoryLabel(repository.forge)}
            />
            <span className="flex flex-wrap items-center gap-x-1.5 gap-y-1 text-xs">
              <PillWord folded>Forge</PillWord>
              <FactPill fact="Forge" mark={forgeMark(repository.forge)} />
              <PillWord folded>Webhook</PillWord>
              <WebhookPill forge={repository.forge} tunnel={tunnel} failed={tunnelFailed} />
            </span>
          </span>
        ) : (
          <span className="flex items-center gap-1.5 text-muted-foreground">
            <PillWord folded>Forge</PillWord>
            none
          </span>
        )}
      </TableCell>
      {/* The least width keeps the pills more than their icons in WebKit, which
          would shrink a cell whose content can be cut to nothing. */}
      <TableCell className={cn(LINE, "@min-[60rem]/table:max-w-56 @min-[60rem]/table:min-w-46")}>
        {/* The words share a column, so the pills align. */}
        <span className="grid grid-cols-[auto_minmax(0,1fr)] items-center gap-x-1.5 gap-y-1 text-xs">
          <PillWord>Workflow</PillWord>
          <FactPill
            fact="Workflow"
            mark={{
              label: repository.default_workflow,
              icon: WorkflowIcon,
              // The colour of a pill that is a link, as in the Forge tables.
              tone: "bg-status-review-soft text-status-review-fg",
            }}
            to={paths.workflow(repository.default_workflow)}
          />
          <PillWord>Permissions</PillWord>
          <FactPill fact="Permission mode" mark={permissionModeMark(repository.permission_mode)} />
        </span>
      </TableCell>
      {hostsPending ? (
        <TableCell className={LINE}>
          <Skeleton aria-label="Loading hosts" className="h-5 w-24" />
        </TableCell>
      ) : hosts.length === 0 ? null : (
        <TableCell className={LINE}>
          <span className="flex items-start gap-1.5 text-xs">
            <PillWord folded className="leading-5">
              Hosts
            </PillWord>
            <ul aria-label="Checkouts" className="flex min-w-0 flex-wrap gap-1">
              {hosts.map((host) => (
                <HostCheckout key={host.name} host={host} repository={repository} />
              ))}
            </ul>
          </span>
        </TableCell>
      )}
      {/* Wide enough to be a sentence rather than a word per line. The folded
          one shares its line with the menu, which the keyboard meets last. */}
      <TableCell className="whitespace-normal text-muted-foreground [overflow-wrap:anywhere] @max-[60rem]/table:col-span-2 @min-[60rem]/table:min-w-40">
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

/** The word before a pill. The pill's own name says the fact, so a screen reader skips the word. */
function PillWord({
  folded = false,
  className,
  children,
}: {
  /** Only the narrow layout, which has no headings, draws it. */
  folded?: boolean
  className?: string
  children: ReactNode
}) {
  return (
    <span
      aria-hidden="true"
      data-pill-word
      className={cn("text-muted-foreground", folded && FOLDED_ONLY, className)}
    >
      {children}
    </span>
  )
}

/** The forge's kind, and whether Ariadne works with it. */
function forgeMark(forge: ForgeDto): Mark {
  const kind = forgeKindLabel(forge.kind)
  return forge.enabled
    ? { label: kind, icon: PlugIcon, tone: "bg-status-ready-soft text-status-ready-fg" }
    : { label: `${kind} · off`, icon: PowerOffIcon, tone: "bg-muted text-foreground/75" }
}

/** What a host holds of a repository. Each state has its own icon. */
const CHECKOUT_MARKS = {
  held: {
    label: "Checkout",
    icon: CheckIcon,
    tone: "bg-status-done-soft text-status-done-fg",
  },
  missing: {
    label: "No checkout",
    icon: XIcon,
    tone: "bg-status-warn-soft text-status-warn-fg",
  },
  unmatched: {
    label: "No forge to match by",
    icon: UnlinkIcon,
    tone: "bg-muted text-foreground/75",
  },
  unknown: { label: "Not known yet", icon: MinusIcon, tone: "bg-muted text-foreground/75" },
} satisfies Record<string, Mark>

/**
 * One host's pill for a repository: its state, then the host's icon. A host that
 * never synced is not known yet, since its empty `missing_repositories` proves
 * nothing. The host's name is in the hint and the accessible name.
 */
function HostCheckout({ host, repository }: { host: HostView; repository: RepositoryDto }) {
  const missing = host.sync.missing_repositories.some((entry) => entry.id === repository.id)
  const state = !host.sync.last_in_sync_at
    ? "unknown"
    : !missing
      ? "held"
      : repository.forge
        ? "missing"
        : "unmatched"
  return (
    <li className="flex min-w-0">
      <FactPill
        fact={host.name}
        mark={CHECKOUT_MARKS[state]}
        trailing={<HostDot host={host.name} title="" className="size-3" decorative />}
      />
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
