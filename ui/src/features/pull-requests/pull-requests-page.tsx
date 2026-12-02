/**
 * The open pull requests of the enabled repositories (026, 029), the first
 * tab of the Forge screen: every one, the user's own, or the ones that ask
 * for their review. The author of the task that opened a request of the
 * user's keeps it (005).
 *
 * A row reads in one order: the request, its status, Ariadne's work on it,
 * its activity, and its actions. The request is its title over a line of
 * facts: the link to the forge, the author and the branches. The repository
 * is the heading of the row's group, so no row repeats it. Status is three
 * pills on one line: the checks, the forge approval and the state, each with
 * an icon and a word. Ariadne is one link pill per session: the work's name,
 * then how it stands. Activity is the unanswered count and the age. The row
 * ends in an Actions menu with the panel controls, and a click on the row
 * opens the panel. Both offer an Ariadne review and babysitting by hand (032).
 * The look is the Forge tables' own (`forge-table.tsx`).
 *
 * The daemon sends the list a page of 25 at a time, with the text filter
 * applied to every request first. The next
 * page loads as the table scrolls near its end. Every `pull_requests_changed`
 * reads it again from its first page; nothing adds or removes a request.
 *
 * Under many hosts a request every host lists is one row, matched by its forge
 * repository and its number. The row reads the newest forge facts among them,
 * and its Ariadne column names the host of each session it links.
 */

import { useMutation, useQuery } from "@tanstack/react-query"
import {
  ArrowRightIcon,
  BookMarkedIcon,
  CheckIcon,
  CircleCheckIcon,
  CircleDashedIcon,
  CircleDotDashedIcon,
  CircleHelpIcon,
  CircleMinusIcon,
  CircleXIcon,
  EllipsisIcon,
  EyeIcon,
  FileDiffIcon,
  GitMergeIcon,
  GitPullRequestClosedIcon,
  GitPullRequestDraftIcon,
  GitPullRequestIcon,
  type LucideIcon,
  MessageSquareIcon,
  RefreshCwIcon,
  UserCheckIcon,
  UserMinusIcon,
} from "lucide-react"
import { useEffect, useRef, useState } from "react"
import { Link, useLocation, useNavigate, useSearchParams } from "react-router-dom"

import { api, type Host, type HostRow, LOCAL_HOST, type PullRequestDto, unwrap } from "@/api"
import { DataTable } from "@/components/data-table"
import { EmptyState } from "@/components/empty-state"
import { ErrorState } from "@/components/error-state"
import { HostLabel } from "@/components/host-label"
import { PageHeader } from "@/components/page-header"
import { PrLink } from "@/components/pr-link"
import { Button } from "@/components/ui/button"
import { ButtonGroup } from "@/components/ui/button-group"
import { Skeleton } from "@/components/ui/skeleton"
import { TableCell, TableRow } from "@/components/ui/table"
import { When } from "@/components/when"
import { ForgeFilters, useNeedsRefresh, useSearchFilter } from "@/features/forge/forge-filters"
import {
  distinctEnabled,
  filterOption,
  forgeItemKey,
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
  UNKNOWN,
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
 * A line of the Ariadne column: the review session, the keeper session, or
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

/** The order of the Ariadne lines of one request, whatever host holds each. */
const SESSION_KINDS = Object.keys(SESSION_LINE) as SessionLine["kind"][]

/** How a line's work stands: its word, icon and tone. A task line only opens. */
function sessionPill(line: SessionLine): { text: string; icon?: LucideIcon; tone?: string } {
  if (line.kind === "author") return { text: "Open", icon: ArrowRightIcon }
  const progress = line.approved ? SESSION_PROGRESS.approved : SESSION_PROGRESS.ongoing
  return {
    text: progress.label,
    tone: progress.tone,
    icon: line.approved ? CheckIcon : CircleDotDashedIcon,
  }
}

/** A Status pill: what it is a pill of, its word, its icon and its tone. */
type StatusPill = { block: string; label: string; icon: LucideIcon; tone?: string; dot?: string }

/**
 * Each block's icons, by value. The icon tells the blocks apart and the word
 * says the value, so no pill leans on its colour alone.
 */
const CHECK_ICONS: Record<string, LucideIcon | undefined> = {
  success: CircleCheckIcon,
  failure: CircleXIcon,
  pending: CircleDashedIcon,
  none: CircleMinusIcon,
}
const REVIEW_ICONS: Record<string, LucideIcon | undefined> = {
  approved: UserCheckIcon,
  changes_requested: FileDiffIcon,
  review_required: EyeIcon,
  none: UserMinusIcon,
}
const STATE_ICONS: Record<string, LucideIcon | undefined> = {
  draft: GitPullRequestDraftIcon,
  active: GitPullRequestIcon,
  merged: GitMergeIcon,
  closed: GitPullRequestClosedIcon,
}

/**
 * The three Status pills of a request, in their order: the checks, the forge
 * approval and the state. A value this app does not know reads "Unknown".
 */
function statusPills(row: PullRequestDto): StatusPill[] {
  const checks = CHECKS[row.checks]
  const checksLabel = TABLE_CHECKS_LABEL[row.checks] ?? checks?.label
  const review = REVIEW[row.review_decision]
  const reviewLabel = review?.label ?? (row.review_decision === "none" ? "No decision" : undefined)
  const state = REQUEST_STATE[requestState(row)]
  return [
    {
      block: "CI",
      label: checksLabel ?? UNKNOWN,
      icon: (checksLabel && CHECK_ICONS[row.checks]) || CircleHelpIcon,
      tone: checks?.tone,
    },
    {
      block: "Forge",
      label: reviewLabel ?? UNKNOWN,
      icon: (reviewLabel && REVIEW_ICONS[row.review_decision]) || CircleHelpIcon,
      tone: review?.tone,
    },
    {
      block: "State",
      label: state?.label ?? UNKNOWN,
      icon: (state && STATE_ICONS[requestState(row)]) || CircleHelpIcon,
      tone: state?.tone,
    },
  ]
}

/** What the hint of each Status pill names its block as. */
const BLOCK_NAME: Record<string, string> = {
  CI: "CI checks",
  Forge: "Forge approval",
  State: "Request state",
}

/**
 * One Status pill: the icon and the word, its block named to a screen reader
 * first and in the hint. A pill with no tone is drawn outlined.
 */
function StatusPillView({ pill }: { pill: StatusPill }) {
  const Icon = pill.icon
  return (
    <span
      data-status-pill={pill.block}
      title={`${BLOCK_NAME[pill.block]}: ${pill.label}`}
      className={cn(
        "inline-flex h-5 max-w-full items-center gap-1 rounded-full border px-1.5 text-xs font-medium whitespace-nowrap",
        pill.tone ? `border-transparent ${pill.tone}` : "border-border text-foreground",
      )}
    >
      <Icon aria-hidden="true" className="size-3 shrink-0" />
      <span className="sr-only">{BLOCK_NAME[pill.block]}: </span>
      <span data-pill-value className="truncate">
        {pill.label}
      </span>
    </span>
  )
}

/**
 * The link pill of an Ariadne line: the work's name, muted, then how it
 * stands, in its tone. The whole pill opens the session.
 */
const WORK_PILL =
  "inline-flex h-5 items-stretch overflow-hidden rounded-full border text-xs font-medium whitespace-nowrap outline-none transition-colors hover:border-ring focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50"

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
  { header: "Request", className: HEAD },
  { header: "Status", className: HEAD },
  { header: "Ariadne", className: HEAD },
  { header: "Activity", className: `${HEAD} text-right` },
  // The actions column: named for screen readers alone.
  { className: HEAD },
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
      <div className={FORGE_TABLE}>
        <DataTable
          query={query}
          errorTitle="Could not load pull requests"
          columns={COLUMNS}
          empty={
            <EmptyState
              emphasis="quiet"
              icon={<GitPullRequestIcon className="size-5" />}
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
                  <RepositoryGroup
                    forge={
                      repositories.known.find(
                        (r) => r.host === row.host && r.id === row.repository_id,
                      )?.forge ?? null
                    }
                    label={label}
                    pending={hostsPending || !repositories.isSettled}
                    count={`${count}${rows.isComplete ? "" : " loaded"}`}
                  />
                ) : null}
                <PullRequestRow
                  row={row}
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
      </div>
      <NearEnd
        armed={rows.hasNextPage && !rows.isFetchingNextPage && rows.errors.length === 0}
        pages={rows.pages}
        onReach={() => rows.fetchNextPage()}
      />
    </div>
  )
}

/**
 * The Ariadne column of one request: per host, the review session and the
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

/**
 * The heading of a repository's group: the forge host, muted, then the
 * repository, and how many of its requests the table holds. The count says
 * "loaded" while a host still has pages to send.
 */
function RepositoryGroup({
  forge,
  label,
  pending,
  count,
}: {
  forge: { host: string; owner: string; name: string } | null
  /** The group's whole name, which stands in where no forge is known. */
  label: string
  /** The repositories have not answered: the name is not known yet. */
  pending: boolean
  count: string
}) {
  return (
    <TableRow data-forge-group className="bg-muted/40 hover:bg-muted/40">
      <TableCell colSpan={COLUMNS.length} className="px-3 py-1.5">
        <span className="flex min-w-0 items-center gap-2 text-xs">
          <BookMarkedIcon aria-hidden="true" className="size-3.5 shrink-0 text-muted-foreground" />
          {pending ? (
            <Skeleton aria-label="Loading repository" className="h-4 w-40" />
          ) : (
            <span data-repository={label} className="min-w-0 truncate font-mono">
              {forge ? (
                <>
                  <span className="text-muted-foreground">{forge.host}/</span>
                  <span className="font-medium">
                    {forge.owner}/{forge.name}
                  </span>
                </>
              ) : (
                <span className="font-medium">{label}</span>
              )}
            </span>
          )}
          <span
            data-group-count
            className="shrink-0 rounded-full border bg-background px-1.5 leading-4 text-muted-foreground tabular-nums"
          >
            {count}
          </span>
        </span>
      </TableCell>
    </TableRow>
  )
}

function PullRequestRow({
  row,
  showHost,
  sessions,
  onInspect,
}: {
  /** The newest of the request's rows: its forge facts. */
  row: HostRow<PullRequestDto>
  /** Whether the row names the host of each Ariadne line. */
  showHost: boolean
  sessions: SessionLine[]
  onInspect: () => void
}) {
  const unanswered = row.unanswered_comments ?? 0
  const working = sessions.length > 0
  return (
    <TableRow
      data-forge-row
      onClick={(event) => {
        if (!(event.target as Element).closest("a")) onInspect()
      }}
      onKeyDown={(event) => {
        if (event.key === "Enter" && event.target === event.currentTarget) onInspect()
      }}
      tabIndex={0}
      aria-label={`Open #${row.number} ${row.title}`}
      className={cn(ROW, "cursor-pointer")}
    >
      <TableCell className={ITEM_CELL}>
        <Item
          title={<ItemTitle>{row.title}</ItemTitle>}
          facts={
            <>
              <PrLink url={row.url} number={row.number} context={row.title} />
              <FactGap />
              {/* A login with no break in it breaks inside, never past the cell. */}
              <span className="min-w-0 [overflow-wrap:anywhere]">
                {row.role === "author" ? "by you" : `by ${row.author_login}`}
              </span>
              <FactGap />
              {/* A long branch name breaks where it must, never past the cell. */}
              <span data-branches className="min-w-0 font-mono [overflow-wrap:anywhere]">
                {row.head_branch} → {row.base_branch}
              </span>
            </>
          }
        />
      </TableCell>
      {/* With Ariadne at work the pills take a line of their own when the
          table is narrow; without, they share the activity's line. */}
      <TableCell className={cn(CELL, "whitespace-normal", working && LINE)}>
        <Pills inline>
          {statusPills(row).map((pill) => (
            <StatusPillView key={pill.block} pill={pill} />
          ))}
        </Pills>
      </TableCell>
      {/* The sessions that work on the request, one line each: each pill
          opens its own panel, over this screen. The row ignores a click on
          a link, so the space around the pills opens the request's panel. */}
      {/* Its minimum width lets a long host name wrap onto a second line,
          not a column of short ones. */}
      <TableCell className={cn(CELL, "min-w-48", !working && NO_LINE)}>
        {working ? (
          <div className="flex min-w-0 flex-col items-start gap-1">
            {sessions.map((session) => {
              const line = SESSION_LINE[session.kind]
              const pill = sessionPill(session)
              const Icon = pill.icon
              return (
                <span
                  key={`${session.kind}-${session.host}`}
                  data-session-line={session.kind}
                  className="flex max-w-full min-w-0 flex-wrap items-center gap-x-1.5 gap-y-1"
                >
                  <Link
                    to={session.to}
                    aria-label={
                      showHost
                        ? `Open ${line.name} of #${row.number} on ${session.host}`
                        : `Open ${line.name} of #${row.number}`
                    }
                    className={WORK_PILL}
                  >
                    <span data-work-kind className="flex items-center px-1.5 text-muted-foreground">
                      {line.label}
                    </span>{" "}
                    <span
                      data-work-state
                      className={cn(
                        "flex items-center gap-1 border-l px-1.5",
                        pill.tone ? `border-transparent ${pill.tone}` : "text-foreground",
                      )}
                    >
                      {Icon ? <Icon aria-hidden="true" className="size-3 shrink-0" /> : null}
                      {pill.text}
                    </span>
                  </Link>
                  {showHost ? <HostLabel host={session.host} className={ROW_HOST} /> : null}
                </span>
              )
            })}
          </div>
        ) : null}
      </TableCell>
      <TableCell className={ACTIVITY_CELL}>
        <Activity>
          <span
            data-unanswered
            title="Unanswered comments"
            className={cn(
              "inline-flex items-center gap-1",
              unanswered > 0 && "font-medium text-foreground",
            )}
          >
            <MessageSquareIcon aria-hidden="true" className="size-3.5" />
            {unanswered}
            <span className="sr-only"> unanswered</span>
          </span>
          <When at={row.updated_at} format="age" label="updated" />
        </Activity>
      </TableCell>
      {/* The menu and its dialogs render in portals, and React still
          bubbles their clicks through this cell: only a click on the cell
          itself, beside the button, reaches the row. */}
      <TableCell
        className={CONTROL_CELL}
        onClick={(event) => {
          if (event.target !== event.currentTarget) event.stopPropagation()
        }}
        onKeyDown={(event) => event.stopPropagation()}
      >
        <RowActions row={row} />
      </TableCell>
    </TableRow>
  )
}

/**
 * The Actions trigger, before it loads its menu. It looks as the menu's own
 * trigger does (`PullRequestHeader`), so the load moves nothing.
 */
function RowActions({ row }: { row: HostRow<PullRequestDto> }) {
  const [opened, setOpened] = useState(false)
  return opened ? (
    <LoadedRowActions row={row} />
  ) : (
    <Button
      variant="ghost"
      size="icon-sm"
      aria-label={`Actions for #${row.number}`}
      title="Actions"
      onClick={() => setOpened(true)}
    >
      <EllipsisIcon />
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
