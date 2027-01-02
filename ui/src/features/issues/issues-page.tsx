/**
 * Open issues read directly from enabled repository forges (issues-and-goals), the second
 * tab of the Forge screen. A row reads in one order: the issue, its labels,
 * who it is assigned to, its age, and the task it can start. The issue is its
 * title, a link to the forge, over a line of facts: its number, its
 * repository and, under many hosts, the dot of each host that lists it. The
 * labels are plain text after one tag icon. The look is the
 * Forge tables' own (`forge-table.tsx`), the Pull requests tab's.
 *
 * Under many hosts an issue every host lists is one row, matched by its forge
 * repository and its number, with the newest facts among them. Create task
 * opens on the picked host if it has the repository, else on `local`. The task
 * is created on `local`, so an issue of a repository that `local` has no
 * checkout of can start none.
 */
import { useQueries } from "@tanstack/react-query"
import { CircleDotIcon, ListPlusIcon, RefreshCwIcon, TagIcon, UsersIcon } from "lucide-react"
import { useRef } from "react"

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
import { DataTable, TableEmpty } from "@/components/data-table"
import { PageHeader } from "@/components/page-header"
import { RowMenu, RowMenuItem } from "@/components/row-menu"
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
  groupForgeItems,
  repositoryOn,
  useHostRepositories,
} from "@/features/forge/forge-hosts"
import {
  Activity,
  FactGap,
  ForgeLink,
  HostMark,
  ITEM_CELL,
  Item,
  ItemTitle,
  LINE,
  NO_LINE,
} from "@/features/forge/forge-table"
import { useOpenNew } from "@/features/new/open-new-context"
import { resolvePicks } from "@/features/repositories/pairing"
import { useHostSelection, usePickedHost } from "@/hooks/use-host-filter"
import { useRowsShowHost } from "@/hooks/use-host-label"
import { cn } from "@/lib/format"

type Row = { host: Host; repository: RepositoryDto; issue: IssueDto }

/**
 * Where Create task opens for `row`: the repository of the issue on `local`, or
 * null where it has none, and the host, which is `picked` if that one has the
 * repository too.
 */
function taskStart(
  known: readonly HostRow<RepositoryDto>[],
  row: Row,
  picked: Host | null,
): { host: Host; repository: string } | null {
  const on = (host: Host) =>
    resolvePicks(
      [{ host: row.host, id: row.repository.id }],
      host,
      known.filter((each) => each.host === host),
      known,
    )[0]?.id ?? null
  const repository = on(LOCAL_HOST)
  if (repository === null) return null
  return { host: picked !== null && on(picked) !== null ? picked : LOCAL_HOST, repository }
}

const COLUMNS = [
  { header: "Issue" },
  { header: "Labels" },
  { header: "Assignees" },
  { header: "Updated", alignRight: true },
  // The actions column: named for screen readers alone.
  {},
]

export function IssuesPage() {
  // The hosts the host picker selects, and the repositories each has.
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
  const openNew = useOpenNew()
  /** The row menu that opened the dialog, which takes the keyboard back. */
  const taskTrigger = useRef<HTMLButtonElement>(null)
  // The repository filter is one forge repository, whichever host has it.
  const visible = repositories.rows.filter(
    (repository) =>
      repository.forge?.enabled &&
      (!repositoryId ||
        repositoryOn(repositories.known, repositoryId, repository.host) === repository.id),
  )
  // `known` has the rows of every host that answered, and `local` is one of them.
  const noLocalList = repositories.knownPending.includes(LOCAL_HOST)
    ? "Loading repositories…"
    : repositories.knownErrors.some(({ host }) => host === LOCAL_HOST)
      ? "The repositories of local did not load"
      : null
  const needsRefresh = useNeedsRefresh(visible)
  const assigned = assignedToMe ? "me" : "all"
  const issueQueries = useQueries({
    queries: visible.map((repository) => ({
      queryKey: qk.issues.list(repository.host, repository.id, assigned),
      queryFn: ({ signal }: { signal: AbortSignal }) =>
        unwrap(
          api(repository.host).GET("/v1/repositories/{id}/issues", {
            params: { path: { id: repository.id }, query: { assigned } },
            signal,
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
      />
      <ForgeFilters
        repositories={enabled}
        repository={filterOption(enabled, repositories.known, repositoryId)}
        onRepository={setRepositoryId}
        query={text}
        onQuery={setText}
        placeholder="Filter by title or description"
        refresh={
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
        toggle={{
          id: "assigned-to-me",
          label: "Assigned to me",
          checked: assignedToMe,
          onChange: (checked) => setAssignedParam(checked ? null : "all"),
        }}
      />
      <DataTable
        fold
        keepRowsWhilePending
        query={query}
        errorTitle="Could not load issues"
        columns={COLUMNS}
        empty={
          <TableEmpty
            icon={<CircleDotIcon className="size-5" />}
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
          const start = taskStart(repositories.known, row, picked)
          const labelled = row.issue.labels.length > 0
          return (
            <TableRow data-table-row>
              <TableCell className={ITEM_CELL}>
                <Item
                  title={
                    <ItemTitle>
                      <ForgeLink
                        href={row.issue.url}
                        name={`#${row.issue.number} ${row.issue.title}`}
                      >
                        {row.issue.title}
                      </ForgeLink>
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
                      {showHost ? (
                        <>
                          <FactGap />
                          <span className="inline-flex flex-wrap items-center">
                            {group.map((each) => (
                              <HostMark key={each.host} host={each.host} />
                            ))}
                          </span>
                        </>
                      ) : null}
                    </>
                  }
                />
              </TableCell>
              {/* No label takes no line when the table is narrow. */}
              <TableCell
                className={cn("max-w-72 min-w-44 whitespace-normal", labelled ? LINE : NO_LINE)}
              >
                {labelled ? (
                  <span
                    data-labels
                    className="flex min-h-5 items-start gap-1 text-xs leading-5 text-muted-foreground"
                  >
                    <TagIcon aria-hidden="true" className="mt-0.75 size-3.5 shrink-0" />
                    <span className="sr-only">Labels: </span>
                    {/* The dot stays on the line of the label before it. */}
                    <span className="min-w-0 [overflow-wrap:anywhere]">
                      {row.issue.labels.join("\u00a0· ")}
                    </span>
                  </span>
                ) : null}
              </TableCell>
              <TableCell className="min-w-32 whitespace-normal">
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
              <TableCell className="text-right">
                <Activity>
                  <When at={row.issue.updated_at} format="age" label="updated" />
                </Activity>
              </TableCell>
              <TableCell className="text-right">
                <IssueActions
                  issue={row.issue}
                  disabledReason={
                    start
                      ? undefined
                      : (noLocalList ?? `local has no checkout of ${forgeName(row.repository)}`)
                  }
                  onCreate={(trigger) => {
                    if (!start) return
                    taskTrigger.current = trigger
                    openNew({
                      finalFocus: taskTrigger,
                      issue: {
                        title: row.issue.title,
                        description: `${row.issue.body}\n\nIssue: ${row.issue.url}`,
                        repository_id: start.repository,
                        issue_url: row.issue.url,
                        host: start.host,
                      },
                    })
                  }}
                />
              </TableCell>
            </TableRow>
          )
        }}
      />
    </div>
  )
}

function IssueActions({
  issue,
  disabledReason,
  onCreate,
}: {
  issue: IssueDto
  /** Why this issue can start no task. */
  disabledReason: string | undefined
  onCreate: (trigger: HTMLButtonElement | null) => void
}) {
  const trigger = useRef<HTMLButtonElement>(null)
  return (
    <RowMenu name={`#${issue.number} ${issue.title}`} triggerRef={trigger}>
      <RowMenuItem
        label="Create task"
        icon={<ListPlusIcon />}
        disabledReason={disabledReason}
        onClick={() => onCreate(trigger.current)}
      />
    </RowMenu>
  )
}
