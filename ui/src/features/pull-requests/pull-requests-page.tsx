/**
 * The open pull requests of the enabled repositories (026, 029), the first
 * tab of the Forge screen: every one, the user's own, or the ones that ask
 * for their review. The author of the task that opened a request of the
 * user's keeps it (005).
 *
 * A row is the request and what it waits on: its checks, its review decision,
 * its state and the threads nobody answered, then the sessions that work on
 * it: a Review row, a Babysit row and the task's own session, each a label and
 * a pill that opens the session, laid as the Status rows. The
 * repository, the author and the branches are the request's second line, so
 * the table reads at a glance without a column for each. The row holds an
 * Actions menu with the panel controls. A click on the row opens the panel.
 * Both offer an Ariadne review and babysitting by hand (032).
 * The daemon sends the list a page of 25 at a time, with the text filter
 * applied to every request first. The next
 * page loads as the table scrolls near its end. Every `pull_requests_changed`
 * reads it again from its first page; nothing adds or removes a request.
 *
 * Under many hosts a request every host lists is one row, matched by its forge
 * repository and its number. The row reads the newest forge facts among them,
 * and its Session column names the host of each session it links.
 */

import { useMutation, useQuery } from "@tanstack/react-query"
import { RefreshCwIcon } from "lucide-react"
import { type ReactNode, useEffect, useRef, useState } from "react"
import { Link, useLocation, useNavigate, useSearchParams } from "react-router-dom"

import { api, type Host, type HostRow, LOCAL_HOST, type PullRequestDto, unwrap } from "@/api"
import { DataTable } from "@/components/data-table"
import { EmptyState } from "@/components/empty-state"
import { ErrorState } from "@/components/error-state"
import { HostLabel } from "@/components/host-label"
import { PageHeader } from "@/components/page-header"
import { PrLink } from "@/components/pr-link"
import { StatusBadge } from "@/components/status-badge"
import { Button } from "@/components/ui/button"
import { ButtonGroup } from "@/components/ui/button-group"
import { Skeleton } from "@/components/ui/skeleton"
import { TableCell, TableRow } from "@/components/ui/table"
import { When } from "@/components/when"
import {
  ForgeFilters,
  forgeName,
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
import { tunnelQueryOptions } from "@/features/repositories/queries"
import { useHostFilter, useHostSelection } from "@/hooks/use-host-filter"
import { useRowsShowHost } from "@/hooks/use-host-label"
import { cn } from "@/lib/format"
import { paths, sessionPanelFrom } from "@/routes/paths"

import { PullRequestHeader } from "./pull-request-panel"
import { pullRequestKey, usePullRequestLists } from "./queries"
import { useRequestCopies } from "./review-hosts"
import {
  CHECKS,
  REQUEST_STATE,
  REVIEW,
  requestState,
  SESSION_PROGRESS,
  TABLE_CHECKS_LABEL,
} from "./status"

/**
 * Whose requests the list holds: every open one of the repositories, the
 * user's own, or the ones that ask for their review.
 */
const WHOSE = [
  { value: null, label: "All", query: {} },
  { value: "author", label: "Mine", query: { role: "author" } },
  { value: "reviewer", label: "Review requests", query: { role: "reviewer", requested: true } },
] as const

/** The rows of one request, one per host that lists it, the newest first. */
type Listing = HostRow<PullRequestDto>[]

/**
 * A line of the Session column: the review session, the keeper session, or
 * the session of the task that opened the request, on one host.
 */
type SessionLine = {
  kind: "review" | "babysit" | "author"
  host: Host
  to: ReturnType<typeof sessionPanelFrom>
  /** Whether the work of a review or keeper line is approved. */
  approved?: boolean
}

const SESSION_LINE = {
  review: { label: "Review", name: "the review session" },
  babysit: { label: "Babysit", name: "the babysit session" },
  author: { label: "Task", name: "the session" },
} as const

/** The order of the Session lines of one request, whatever host holds each. */
const SESSION_KINDS = Object.keys(SESSION_LINE) as SessionLine["kind"][]

/** The pill text and tone of a Session line. */
function sessionPill(line: SessionLine): { text: string; tone?: string } {
  if (line.kind === "author") return { text: "Open" }
  const progress = line.approved ? SESSION_PROGRESS.approved : SESSION_PROGRESS.ongoing
  return { text: progress.label, tone: progress.tone }
}

/** The shape of a pill, for a Session row's link, which a `StatusBadge` cannot be. */
const LINK_PILL =
  "inline-flex h-5 w-fit items-center rounded-full border px-1.5 text-xs font-medium whitespace-nowrap underline-offset-3 hover:underline"

/**
 * One labelled row of the Status or Session column: the block's short name,
 * then its pill, laid on the column's grid as the Hosts table lays its meters.
 */
function StatusRow({
  name,
  line,
  children,
}: {
  name: string
  /** The kind of a Session line, which the row then names in place of its label. */
  line?: SessionLine["kind"]
  children: ReactNode
}) {
  return (
    <span
      data-status-row={line ? undefined : name}
      data-session-line={line}
      className="col-span-2 grid grid-cols-subgrid items-center"
    >
      <span className="text-[0.625rem] leading-none text-muted-foreground">{name}</span>
      {children}
    </span>
  )
}

/** Whether Ariadne works on the request on its row's host. */
function holdsWork(row: PullRequestDto): boolean {
  return Boolean(
    row.review_asked ||
      row.babysit_asked ||
      row.session_id ||
      row.origin_task_id ||
      (row.operations?.length ?? 0) > 0,
  )
}

/** The row whose host a click opens the panel on: one with Ariadne work, then `local`. */
function panelRow(listing: Listing): HostRow<PullRequestDto> {
  const working = listing.filter(holdsWork)
  const among = working.length > 0 ? working : listing
  return among.find((row) => row.host === LOCAL_HOST) ?? (among[0] as HostRow<PullRequestDto>)
}

const COLUMNS = [
  { header: "Request", className: "min-w-72" },
  { header: "Status" },
  { header: "Session" },
  { header: "Unanswered", className: "text-right" },
  { header: "Updated" },
  { header: "Actions" },
]

export function PullRequestsPage() {
  const [search] = useSearchParams()
  const navigate = useNavigate()
  const { pathname } = useLocation()
  const [repo, setRepo] = useSearchFilter("repo")
  const [role, setRole] = useSearchFilter("role")
  const whose = WHOSE.find((each) => each.value === role) ?? WHOSE[0]
  const [text, setText] = useSearchFilter("q")
  // The hosts the header picker selects. The repository filter is one forge
  // repository, which each host knows under an id of its own.
  const hosts = useHostFilter()
  const { isPending: hostsPending } = useHostSelection()
  const tunnel = useQuery(tunnelQueryOptions())
  const showHost = useRowsShowHost()
  const repositories = useHostRepositories(hosts)
  const enabled = distinctEnabled(repositories.rows)
  const queried = hosts.flatMap((host) => {
    const id = repo ? repositoryOn(repositories.known, repo, host) : undefined
    if (repo && id === undefined) return []
    return [{ host, filters: { repo: id, ...whose.query, q: text?.trim() || undefined } }]
  })
  const rows = usePullRequestLists(queried)
  const listed = rows.rows
    ? groupForgeItems(rows.rows, (row) =>
        forgeItemKey(repositories.known, row.host, row.repository_id, row.number),
      )
    : undefined
  const repositoryLabel = (row: HostRow<PullRequestDto>) => {
    const repository = repositories.known.find(
      (r) => r.host === row.host && r.id === row.repository_id,
    )
    const forge = repository?.forge
    return forge ? `${forge.host}/${forge.owner}/${forge.name}` : `${row.host}/${row.repository_id}`
  }
  listed?.sort((a, b) => {
    const first = a[0] as HostRow<PullRequestDto>
    const second = b[0] as HostRow<PullRequestDto>
    return (
      repositoryLabel(first).localeCompare(repositoryLabel(second)) || second.number - first.number
    )
  })
  const needsRefresh = useNeedsRefresh(
    repositories.rows.filter(
      (each) =>
        each.forge?.enabled &&
        (!repo || repositoryOn(repositories.known, repo, each.host) === each.id),
    ),
  )
  const refresh = useMutation({
    mutationFn: () =>
      Promise.all(
        queried.map(({ host, filters }) =>
          unwrap(
            api(host).POST("/v1/pull-requests/refresh", {
              params: { query: { repo: filters.repo } },
            }),
          ),
        ),
      ),
  })
  const query = {
    data: listed,
    isPending: rows.isPending,
    isError: rows.errors.length > 0,
    error: rows.errors[0]?.error,
    refetch: rows.refetch,
  }

  return (
    <div className="flex flex-col gap-4">
      <PageHeader
        title="Pull requests"
        description="The open pull requests of your repositories: yours, and the ones that ask for your review. A request a task opened is kept by that task's author."
        actions={
          // A live webhook brings every change here on its own: only a
          // repository that polls, or whose hook is down, waits for one.
          hostsPending || !repositories.isSettled || tunnel.isPending ? (
            <Skeleton aria-label="Loading refresh" className="h-9 w-24" />
          ) : needsRefresh ? (
            <Button variant="outline" pending={refresh.isPending} onClick={() => refresh.mutate()}>
              <RefreshCwIcon />
              Refresh
            </Button>
          ) : null
        }
      />
      <ForgeFilters
        repositories={enabled}
        repository={filterOption(enabled, repositories.known, repo)}
        onRepository={setRepo}
        query={text}
        onQuery={setText}
        placeholder="Filter by title or description"
      >
        <ButtonGroup aria-label="Whose requests">
          {WHOSE.map((each) => (
            <Button
              key={each.label}
              variant={each === whose ? "secondary" : "outline"}
              aria-pressed={each === whose}
              onClick={() => setRole(each.value)}
            >
              {each.label}
            </Button>
          ))}
        </ButtonGroup>
      </ForgeFilters>
      {refresh.error ? <ErrorState title="Could not refresh" error={refresh.error} /> : null}
      <DataTable
        query={query}
        errorTitle="Could not load pull requests"
        columns={COLUMNS}
        empty={
          <EmptyState
            emphasis="quiet"
            className="border-0 py-10"
            title={
              whose.value === "author"
                ? "You have no open pull requests"
                : whose.value === "reviewer"
                  ? "No pull requests ask for your review"
                  : "No open pull requests"
            }
            description="The open requests of the repositories with their forge enabled show up here."
          />
        }
        rowKey={(listing) => {
          const row = listing[0] as HostRow<PullRequestDto>
          return forgeItemKey(repositories.known, row.host, row.repository_id, row.number)
        }}
        renderRow={(listing) => {
          const row = listing[0] as HostRow<PullRequestDto>
          const opens = panelRow(listing)
          const label = repositoryLabel(row)
          const index = listed?.indexOf(listing) ?? 0
          const previous = listed?.[index - 1]?.[0]
          const groupStart = !previous || repositoryLabel(previous) !== label
          const count =
            listed?.filter((each) => each[0] && repositoryLabel(each[0]) === label).length ?? 0
          return (
            <>
              {groupStart ? (
                <TableRow className="bg-muted/40 hover:bg-muted/40">
                  <TableCell colSpan={COLUMNS.length}>
                    <span className="font-medium">{label}</span>{" "}
                    <span className="text-muted-foreground">
                      ({count}
                      {!rows.isComplete ? " loaded" : ""})
                    </span>
                  </TableCell>
                </TableRow>
              ) : null}
              <PullRequestRow
                row={row}
                repositoryPending={hostsPending || !repositories.isSettled}
                repository={forgeName(
                  repositories.rows.find((r) => r.host === row.host && r.id === row.repository_id),
                )}
                showHost={showHost}
                sessions={sessionLines(listing, showHost, (id, host) =>
                  sessionPanelFrom(pathname, search, id, host),
                )}
                onInspect={() =>
                  navigate(paths.pullRequest(pullRequestKey(opens), search, opens.host))
                }
              />
            </>
          )
        }}
      />
      <NearEnd
        armed={rows.hasNextPage && !rows.isFetchingNextPage && rows.errors.length === 0}
        pages={rows.pages}
        onReach={() => rows.fetchNextPage()}
      />
    </div>
  )
}

/**
 * The Session column of one request: per host, the review session and the
 * keeper session while each is asked, and the session of the task that
 * opened it. With one host named nowhere, one line of each kind.
 *
 * A review is approved once Ariadne approves the current head, and a keeper
 * session once the forge approves the request.
 */
function sessionLines(
  listing: Listing,
  showHost: boolean,
  to: (id: string, host: Host) => ReturnType<typeof sessionPanelFrom>,
): SessionLine[] {
  const newest = listing[0] as HostRow<PullRequestDto>
  const lines = listing.flatMap((each): SessionLine[] => [
    ...(each.review_session_id
      ? [
          {
            kind: "review" as const,
            host: each.host,
            to: to(each.review_session_id, each.host),
            approved:
              each.head_sha === newest.head_sha &&
              each.ariadne_review_result === "no_changes_required",
          },
        ]
      : []),
    ...(each.babysit_session_id
      ? [
          {
            kind: "babysit" as const,
            host: each.host,
            to: to(each.babysit_session_id, each.host),
            approved: newest.review_decision === "approved",
          },
        ]
      : []),
    // `session_id` is the task author's session only on a request a task
    // opened; on any other it is a review or keeper session.
    ...(each.session_id && each.origin_task_id && each.role === "author"
      ? [{ kind: "author" as const, host: each.host, to: to(each.session_id, each.host) }]
      : []),
  ])
  // Review, Babysit, then Task, each kind in the hosts' order: the sort is stable.
  lines.sort((a, b) => SESSION_KINDS.indexOf(a.kind) - SESSION_KINDS.indexOf(b.kind))
  return showHost
    ? lines
    : lines.filter((line, index) => lines.findIndex((each) => each.kind === line.kind) === index)
}

/** How close to the end of the table the next page starts to load. */
const NEAR_END_MARGIN = "0px 0px 400px 0px"

/**
 * A mark under the table that asks for the next page once it scrolls within
 * {@link NEAR_END_MARGIN} of the view. The observer is made again for each
 * new page: a mark still in view after a short page reports it at once.
 */
function NearEnd({
  armed,
  pages,
  onReach,
}: {
  armed: boolean
  pages: number
  onReach: () => void
}) {
  const mark = useRef<HTMLDivElement>(null)
  const reach = useRef(onReach)
  reach.current = onReach
  // A new page is a new observer, which reports where the mark is now.
  // biome-ignore lint/correctness/useExhaustiveDependencies: `pages` re-arms the observer
  useEffect(() => {
    const node = mark.current
    if (!armed || !node || typeof IntersectionObserver === "undefined") return
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) reach.current()
      },
      { rootMargin: NEAR_END_MARGIN },
    )
    observer.observe(node)
    return () => observer.disconnect()
  }, [armed, pages])
  return <div ref={mark} aria-hidden="true" />
}

function PullRequestRow({
  row,
  repository,
  repositoryPending,
  showHost,
  sessions,
  onInspect,
}: {
  /** The newest of the request's rows: its forge facts. */
  row: HostRow<PullRequestDto>
  repositoryPending: boolean
  repository: string
  /** Whether the row names the host of each session line. */
  showHost: boolean
  sessions: SessionLine[]
  onInspect: () => void
}) {
  const checks = CHECKS[row.checks]
  const review = REVIEW[row.review_decision]
  const state = REQUEST_STATE[requestState(row)]
  return (
    <TableRow
      onClick={(event) => {
        if (!(event.target as Element).closest("a")) onInspect()
      }}
      onKeyDown={(event) => {
        if (event.key === "Enter" && event.target === event.currentTarget) onInspect()
      }}
      tabIndex={0}
      aria-label={`Open #${row.number} ${row.title}`}
      className="cursor-pointer"
    >
      <TableCell className="max-w-md whitespace-normal">
        <div className="flex flex-col gap-0.5">
          <span className="flex flex-wrap items-center gap-2">
            <PrLink url={row.url} number={row.number} context={row.title} className="font-medium" />
            <span className="font-medium">{row.title}</span>
          </span>
          <span className="text-xs text-muted-foreground">
            {repositoryPending ? (
              <Skeleton aria-label="Loading repository" className="inline-block h-4 w-28" />
            ) : (
              <span className="font-mono">{repository || row.repository_id}</span>
            )}{" "}
            · {row.role === "author" ? "by you" : `by ${row.author_login}`} ·{" "}
            <span className="font-mono">{row.head_branch}</span> →{" "}
            <span className="font-mono">{row.base_branch}</span>
          </span>
        </div>
      </TableCell>
      <TableCell>
        <div className="grid w-fit grid-cols-[auto_auto] gap-x-1.5 gap-y-1">
          <StatusRow name="CI">
            <StatusBadge
              size="sm"
              label={TABLE_CHECKS_LABEL[row.checks] ?? checks?.label ?? "Unknown checks"}
              tone={checks?.tone}
              dot={checks?.dot}
            />
          </StatusRow>
          <StatusRow name="Forge">
            <StatusBadge
              size="sm"
              label={
                review?.label ??
                (row.review_decision === "none" ? "No decision" : "Unknown forge review decision")
              }
              tone={review?.tone}
            />
          </StatusRow>
          <StatusRow name="State">
            <StatusBadge
              size="sm"
              box={state?.tone ? "plain" : "outlined"}
              label={state?.label ?? "Unknown state"}
              tone={state?.tone}
            />
          </StatusRow>
        </div>
      </TableCell>
      {/* The sessions that work on the request, one labelled row each as the
          Status rows: each pill opens its own panel, over this screen. */}
      <TableCell onClick={(event) => event.stopPropagation()}>
        {sessions.length > 0 ? (
          <div className="grid w-fit grid-cols-[auto_auto] gap-x-1.5 gap-y-1">
            {sessions.map((session) => {
              const line = SESSION_LINE[session.kind]
              const pill = sessionPill(session)
              return (
                <StatusRow
                  key={`${session.kind}-${session.host}`}
                  name={line.label}
                  line={session.kind}
                >
                  <span className="flex items-center gap-1.5">
                    <Link
                      to={session.to}
                      aria-label={
                        showHost
                          ? `Open ${line.name} of #${row.number} on ${session.host}`
                          : `Open ${line.name} of #${row.number}`
                      }
                      className={cn(
                        LINK_PILL,
                        pill.tone ? `border-transparent ${pill.tone}` : "border-border",
                      )}
                    >
                      {pill.text}
                    </Link>
                    {showHost ? <HostLabel host={session.host} /> : null}
                  </span>
                </StatusRow>
              )
            })}
          </div>
        ) : null}
      </TableCell>
      <TableCell
        className={
          (row.unanswered_comments ?? 0) > 0
            ? "text-right font-medium tabular-nums"
            : "text-right text-muted-foreground tabular-nums"
        }
      >
        {row.unanswered_comments ?? 0}
      </TableCell>
      <TableCell className="text-muted-foreground">
        <When at={row.updated_at} format="age" label="updated" />
      </TableCell>
      <TableCell
        onClick={(event) => event.stopPropagation()}
        onKeyDown={(event) => event.stopPropagation()}
      >
        <RowActions row={row} />
      </TableCell>
    </TableRow>
  )
}

function RowActions({ row }: { row: HostRow<PullRequestDto> }) {
  const [opened, setOpened] = useState(false)
  return opened ? (
    <LoadedRowActions row={row} />
  ) : (
    <Button
      variant="outline"
      size="sm"
      aria-label={`Actions for #${row.number}`}
      onClick={() => setOpened(true)}
    >
      Actions
    </Button>
  )
}

function LoadedRowActions({ row }: { row: HostRow<PullRequestDto> }) {
  const { copies, settled } = useRequestCopies(row, row.host)
  return (
    <PullRequestHeader
      pull={row}
      host={row.host}
      copies={copies}
      settled={settled}
      menu
      onSessionStarted={() => {}}
    />
  )
}
