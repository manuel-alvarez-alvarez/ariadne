/**
 * Open issues read directly from enabled repository forges (028), the second
 * tab of the Forge screen. A row reads in one order: the issue, its labels,
 * who it is assigned to, its age, and the goal it can start. The issue is its
 * title, a link to the forge, over a line of facts: its number, its
 * repository and, under many hosts, the hosts that list it. The look is the
 * Forge tables' own (`forge-table.tsx`), the Pull requests tab's.
 *
 * Under many hosts an issue every host lists is one row, matched by its forge
 * repository and its number, with the newest facts among them. Create goal
 * opens on the picked host if it has the repository, else on `local`, else on
 * the first host that has it.
 */
import { useQueries } from "@tanstack/react-query"
import { CircleDotIcon, RefreshCwIcon, TargetIcon, UsersIcon } from "lucide-react"
import { useState } from "react"

import {
  api,
  type Host,
  type HostRow,
  type IssueDto,
  LOCAL_HOST,
  qk,
  type RepositoryDto,
  unwrap,
} from "@/api"
import { DataTable } from "@/components/data-table"
import { EmptyState } from "@/components/empty-state"
import { HostLabel } from "@/components/host-label"
import { PageHeader } from "@/components/page-header"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { TableCell, TableRow } from "@/components/ui/table"
import { When } from "@/components/when"
import {
  ForgeFilters,
  forgeName,
  matchesText,
  useNeedsRefresh,
  useSearchFilter,
} from "@/features/forge/forge-filters"
import {
  distinctEnabled,
  filterOption,
  forgeItemKey,
  forgeKey,
  groupForgeItems,
  repositoryOn,
  useHostRepositories,
} from "@/features/forge/forge-hosts"
import {
  ACTIVITY_CELL,
  Activity,
  CELL,
  CONTROL_CELL,
  FactGap,
  FORGE_TABLE,
  HEAD,
  ITEM_CELL,
  Item,
  ItemTitle,
  LINE,
  NO_LINE,
  Pills,
  ROW,
  ROW_HOST,
} from "@/features/forge/forge-table"
import { CreateGoalDialog } from "@/features/goals/create-goal-dialog"
import { useHostSelection, usePickedHost } from "@/hooks/use-host-filter"
import { useRowsShowHost } from "@/hooks/use-host-label"
import { cn } from "@/lib/format"

type Row = { host: Host; repository: RepositoryDto; issue: IssueDto }

/**
 * Where Create goal opens for `row`: on `picked` if it has the repository,
 * else on `local`, else on the first host that has it, with that host's id
 * for the repository.
 */
function goalHost(
  known: readonly HostRow<RepositoryDto>[],
  row: Row,
  picked: Host | null,
): { host: Host; repository: string } {
  const key = forgeKey(row.repository)
  const having = known.filter((each) =>
    key === null ? each.host === row.host && each.id === row.repository.id : forgeKey(each) === key,
  )
  const on =
    having.find((each) => each.host === picked) ??
    having.find((each) => each.host === LOCAL_HOST) ??
    having[0]
  return on
    ? { host: on.host, repository: on.id }
    : { host: row.host, repository: row.repository.id }
}

const COLUMNS = [
  { header: "Issue", className: HEAD },
  { header: "Labels", className: HEAD },
  { header: "Assignees", className: HEAD },
  { header: "Updated", className: `${HEAD} text-right` },
  // The actions column: named for screen readers alone.
  { className: HEAD },
]

export function IssuesPage() {
  // The hosts the header picker selects, and the repositories each has.
  const selection = useHostSelection()
  const hosts = selection.read
  const showHost = useRowsShowHost()
  const repositories = useHostRepositories(hosts)
  const enabled = distinctEnabled(repositories.rows)
  const [repositoryId, setRepositoryId] = useSearchFilter("repo")
  // Assigned to me unless the URL says otherwise.
  const [assignedParam, setAssignedParam] = useSearchFilter("assigned")
  const assignedToMe = assignedParam !== "all"
  const [text, setText] = useSearchFilter("q")
  const picked = usePickedHost()
  const [selected, setSelected] = useState<{ row: Row; host: Host; repository: string } | null>(
    null,
  )
  const [dialogOpen, setDialogOpen] = useState(false)
  // The repository filter is one forge repository, whichever host has it.
  const visible = repositories.rows.filter(
    (repository) =>
      repository.forge?.enabled &&
      (!repositoryId ||
        repositoryOn(repositories.known, repositoryId, repository.host) === repository.id),
  )
  const needsRefresh = useNeedsRefresh(visible)
  const assigned = assignedToMe ? "me" : "all"
  const issueQueries = useQueries({
    queries: visible.map((repository) => ({
      queryKey: qk.issues.list(repository.host, repository.id, assigned),
      queryFn: () =>
        unwrap(
          api(repository.host).GET("/v1/repositories/{id}/issues", {
            params: { path: { id: repository.id }, query: { assigned } },
          }),
        ),
    })),
  })
  const listed: Row[] = issueQueries
    .flatMap((query, index) => {
      const repository = visible[index]
      return repository
        ? (query.data ?? []).map((issue) => ({ host: repository.host, repository, issue }))
        : []
    })
    // Most recently updated first, whichever host it is on.
    .sort((a, b) =>
      a.issue.updated_at < b.issue.updated_at
        ? 1
        : a.issue.updated_at > b.issue.updated_at
          ? -1
          : 0,
    )
    .filter(({ issue }) =>
      matchesText(text, [
        `#${issue.number}`,
        issue.title,
        issue.body,
        ...issue.labels,
        ...issue.assignees,
      ]),
    )
  // One row per issue, whichever hosts list it: the newest first.
  const rows = groupForgeItems(listed, (row) =>
    forgeItemKey(repositories.known, row.host, row.repository.id, row.issue.number),
  )
  const query = {
    data: rows,
    isPending:
      selection.isPending ||
      repositories.pending.length > 0 ||
      issueQueries.some((result) => result.isPending),
    isError: repositories.errors.length > 0 || issueQueries.some((result) => result.isError),
    error: repositories.errors[0]?.error ?? issueQueries.find((result) => result.error)?.error,
    refetch: () => {
      repositories.refetch()
      issueQueries.forEach((result) => void result.refetch())
    },
  }

  return (
    <div className="flex flex-col gap-4">
      <PageHeader
        title="Issues"
        description="Open issues from enabled repositories, read from the forge each time."
        actions={
          // No ledger stands behind this list, as one does behind the pull
          // requests: the issues are read from the forge on every load, so a
          // refresh reads them again. A live webhook tells the screen to on
          // its own (`issues_changed`), so only polling needs the button.
          needsRefresh ? (
            <Button
              variant="outline"
              pending={issueQueries.some((result) => result.isFetching)}
              onClick={() => issueQueries.forEach((result) => void result.refetch())}
            >
              <RefreshCwIcon />
              Refresh
            </Button>
          ) : null
        }
      />
      <ForgeFilters
        repositories={enabled}
        repository={filterOption(enabled, repositories.known, repositoryId)}
        onRepository={setRepositoryId}
        query={text}
        onQuery={setText}
        placeholder="Filter by title or description"
        toggle={{
          id: "assigned-to-me",
          label: "Assigned to me",
          checked: assignedToMe,
          onChange: (checked) => setAssignedParam(checked ? null : "all"),
        }}
      />
      <div className={FORGE_TABLE}>
        <DataTable
          keepRowsWhilePending
          query={query}
          errorTitle="Could not load issues"
          columns={COLUMNS}
          empty={
            <EmptyState
              emphasis="quiet"
              icon={<CircleDotIcon className="size-5" />}
              className="border-0 py-10"
              title={assignedToMe ? "No open issues are assigned to you" : "No open issues"}
              description={
                assignedToMe
                  ? "Turn off Assigned to me to see every open issue of the enabled repositories."
                  : "Open issues of the repositories with their forge enabled show up here."
              }
            />
          }
          rowKey={(group) => {
            const row = group[0] as Row
            return forgeItemKey(repositories.known, row.host, row.repository.id, row.issue.number)
          }}
          renderRow={(group) => {
            const row = group[0] as Row
            const labelled = row.issue.labels.length > 0
            return (
              <TableRow data-forge-row className={ROW}>
                <TableCell className={ITEM_CELL}>
                  <Item
                    title={
                      <ItemTitle>
                        <a
                          href={row.issue.url}
                          target="_blank"
                          rel="noreferrer"
                          aria-label={`#${row.issue.number} ${row.issue.title}`}
                          className="underline-offset-3 hover:underline"
                        >
                          {row.issue.title}
                        </a>
                      </ItemTitle>
                    }
                    facts={
                      <>
                        <span className="inline-flex items-center gap-1 tabular-nums">
                          <CircleDotIcon aria-hidden="true" className="size-3.5 shrink-0" />#
                          {row.issue.number}
                        </span>
                        <FactGap />
                        <span className="min-w-0 font-mono break-all">
                          {forgeName(row.repository)}
                        </span>
                        {showHost
                          ? group.map((each) => (
                              <HostLabel key={each.host} host={each.host} className={ROW_HOST} />
                            ))
                          : null}
                      </>
                    }
                  />
                </TableCell>
                {/* No label takes no line when the table is narrow. */}
                <TableCell
                  className={cn(
                    CELL,
                    "max-w-72 min-w-44 whitespace-normal",
                    labelled ? LINE : NO_LINE,
                  )}
                >
                  {labelled ? (
                    <Pills>
                      {row.issue.labels.map((label) => (
                        <Badge
                          key={label}
                          variant="outline"
                          title={label}
                          className="max-w-full justify-start"
                        >
                          <span className="truncate">{label}</span>
                        </Badge>
                      ))}
                    </Pills>
                  ) : null}
                </TableCell>
                <TableCell className={cn(CELL, "min-w-32 whitespace-normal")}>
                  {row.issue.assignees.length > 0 ? (
                    <span
                      data-assignees
                      className="flex min-h-5 items-start gap-1 text-xs leading-5 text-muted-foreground"
                    >
                      <UsersIcon aria-hidden="true" className="mt-0.75 size-3.5 shrink-0" />
                      <span className="sr-only">Assigned to </span>
                      {/* A list breaks between two names first. A login
                          longer than the cell breaks inside, never past it;
                          the cell's minimum width keeps the column readable. */}
                      <span className="min-w-0 [overflow-wrap:anywhere]">
                        {row.issue.assignees.join(", ")}
                      </span>
                    </span>
                  ) : null}
                </TableCell>
                <TableCell className={ACTIVITY_CELL}>
                  <Activity>
                    <When at={row.issue.updated_at} format="age" label="updated" />
                  </Activity>
                </TableCell>
                <TableCell className={CONTROL_CELL}>
                  <Button
                    size="sm"
                    variant="outline"
                    onClick={() => {
                      setSelected({ row, ...goalHost(repositories.known, row, picked) })
                      setDialogOpen(true)
                    }}
                  >
                    <TargetIcon />
                    Create goal
                  </Button>
                </TableCell>
              </TableRow>
            )
          }}
        />
      </div>
      <CreateGoalDialog
        open={dialogOpen}
        onOpenChange={setDialogOpen}
        initial={
          selected
            ? {
                title: selected.row.issue.title,
                description: `${selected.row.issue.body}\n\nIssue: ${selected.row.issue.url}`,
                repository_id: selected.repository,
                issue_url: selected.row.issue.url,
                host: selected.host,
              }
            : undefined
        }
      />
    </div>
  )
}
