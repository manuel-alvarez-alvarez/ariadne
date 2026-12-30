/**
 * The open pull requests of the enabled repositories (026, 029), the first
 * tab of the Forge screen: every one, the user's own, or the ones that ask
 * for their review. The author of the task that opened a request of the
 * user's keeps it (005).
 *
 * A row is a grid of signals: the request, CI, Approval, Ariadne work and its
 * age. The request is its state icon and its title, over its number, a link to
 * the forge, and its author. CI is the icon and the word of its value, and
 * Approval the forge approval over the Ariadne review (`status.ts`); a good
 * value is quiet and a bad one is loud. Ariadne work links the sessions at
 * work in two fixed places: the Task or Babysit one, then the Review one. A
 * place with no session is empty. The repository is the heading of the row's group, so no
 * row repeats it. The row ends in its age and an Actions menu with the panel
 * controls, and a click on the row opens the panel. Both offer an Ariadne
 * review and babysitting by hand (032). The look is the Forge tables' own
 * (`forge-table.tsx`).
 *
 * The daemon sends the list a page of 25 at a time, with the text filter
 * applied to every request first. The next
 * page loads as the table scrolls near its end. Every `pull_requests_changed`
 * reads it again from its first page; nothing adds or removes a request.
 *
 * Under many hosts a request every host lists is one row, matched by its forge
 * repository and its number. The row reads the newest forge facts among them
 * and the worst Ariadne result, and each session link has the dot of its host.
 */

import { useMutation, useQuery } from "@tanstack/react-query"
import {
  BabyIcon,
  BookMarkedIcon,
  EyeIcon,
  GitPullRequestIcon,
  type LucideIcon,
  PlayIcon,
  RefreshCwIcon,
} from "lucide-react"
import { useState } from "react"
import { Link, useLocation, useNavigate, useSearchParams } from "react-router-dom"

import { api, type Host, type HostRow, LOCAL_HOST, type PullRequestDto, unwrap } from "@/api"
import { DataTable, TableEmpty } from "@/components/data-table"
import { ErrorState } from "@/components/error-state"
import { HostDot } from "@/components/host-dot"
import { NearEnd } from "@/components/near-end"
import { PageHeader } from "@/components/page-header"
import { pullRequestName } from "@/components/pr-link"
import { StatusIcon } from "@/components/status-icon"
import { Button } from "@/components/ui/button"
import { ButtonGroup } from "@/components/ui/button-group"
import { Skeleton } from "@/components/ui/skeleton"
import { TableCell, TableRow } from "@/components/ui/table"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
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
  Activity,
  FactGap,
  FOLDED_ONLY,
  ForgeLink,
  HOST_HINT,
  ITEM_CELL,
  Item,
  ItemTitle,
  NO_LINE,
} from "@/features/forge/forge-table"
import { tunnelQueryOptions } from "@/features/repositories/queries"
import { useHostFilter, useHostSelection } from "@/hooks/use-host-filter"
import { useRowsShowHost } from "@/hooks/use-host-label"
import { cn } from "@/lib/format"
import { paths, sessionPanelFrom } from "@/routes/paths"

import { PullRequestHeader } from "./pull-request-panel"
import { pullRequestKey, usePullRequestLists } from "./queries"
import { useRequestCopies } from "./review-hosts"
import { ariadneMark, checksMark, type Mark, reviewMark, stateMark } from "./status"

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

/** A session at work on the request, on one host. */
type Work = {
  kind: "task" | "review" | "babysit"
  host: Host
  to: ReturnType<typeof sessionPanelFrom>
}

/** The sessions of Ariadne's work: the word and the icon of each link. */
const WORK: Record<Work["kind"], { word: string; icon: LucideIcon }> = {
  task: { word: "Task", icon: PlayIcon },
  review: { word: "Review", icon: EyeIcon },
  babysit: { word: "Babysit", icon: BabyIcon },
}

/** The two places of the work cell, side by side, and the sessions each one holds. */
const PLACES: Work["kind"][][] = [["task", "babysit"], ["review"]]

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
  { header: "Request" },
  { header: "CI" },
  { header: "Approval" },
  { header: "Ariadne work" },
  { header: "Updated", alignRight: true },
  // The actions column: named for screen readers alone.
  {},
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
      />
      <ForgeFilters
        repositories={enabled}
        repository={filterOption(enabled, repositories.known, repo)}
        onRepository={setRepo}
        query={text}
        onQuery={setText}
        placeholder="Filter by title or description"
        refresh={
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
        view={{
          id: "whose",
          active: whose.value !== null,
          control: (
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
          ),
        }}
      />
      {refresh.error ? <ErrorState title="Could not refresh" error={refresh.error} /> : null}
      <DataTable
        fold
        query={query}
        errorTitle="Could not load pull requests"
        columns={COLUMNS}
        empty={
          <TableEmpty
            icon={<GitPullRequestIcon className="size-5" />}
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
                ariadne={ariadneMark(listing)}
                showHost={showHost}
                work={sessionsAtWork(listing, showHost, (id, host) =>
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
 * The sessions at work on one request: per host, the review session and the
 * keeper session while each is asked, and the session of the task that opened
 * it. With one host named nowhere, one session of each kind.
 */
function sessionsAtWork(
  listing: Listing,
  showHost: boolean,
  to: (id: string, host: Host) => Work["to"],
): Work[] {
  const work = listing.flatMap((each): Work[] => {
    const session = (kind: Work["kind"], id: string | null | undefined) =>
      id ? [{ kind, host: each.host, to: to(id, each.host) }] : []
    return [
      // `session_id` is the task author's session only on a request a task
      // opened; on any other it is a review or keeper session.
      ...session("task", each.origin_task_id && each.role === "author" ? each.session_id : null),
      ...session("review", each.review_session_id),
      ...session("babysit", each.babysit_session_id),
    ]
  })
  return showHost
    ? work
    : work.filter((one, index) => work.findIndex((each) => each.kind === one.kind) === index)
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
      <TableCell colSpan={COLUMNS.length} data-table-group>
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

/** One fact as its icon. Its name says the fact and its value, and so does its hint. */
function FactIcon({ fact, mark }: { fact: string; mark: Mark }) {
  return (
    <StatusIcon
      icon={mark.icon}
      label={`${fact}: ${mark.label}`}
      tone={mark.tone}
      // The row is the tab stop: its panel says each fact in words.
      hintTabIndex={-1}
      className="[&_svg]:size-4"
    />
  )
}

/**
 * The CI cell: the icon of the value, then its word. In the narrow layout, which
 * has no headings, "CI" stands before them.
 */
function ChecksCell({ mark }: { mark: Mark }) {
  return (
    <TableCell>
      <span className="flex min-h-5 items-center gap-x-1.5 text-xs whitespace-nowrap">
        <span aria-hidden="true" className={cn("text-muted-foreground", FOLDED_ONLY)}>
          CI
        </span>
        <FactIcon fact="CI checks" mark={mark} />
        {/* The icon's name says the value. */}
        <span aria-hidden="true">{mark.label}</span>
      </span>
    </TableCell>
  )
}

/**
 * The Approval cell: the forge approval over the Ariadne review, each a word
 * and its icon. The words share a column, so the icons align. In the narrow
 * layout both stand on the one line of facts.
 */
function ApprovalCell({ forge, ariadne }: { forge: Mark; ariadne: Mark }) {
  return (
    <TableCell>
      <span className="grid w-max grid-cols-[auto_auto] items-center gap-x-1.5 text-xs leading-5 @max-[60rem]/table:flex @max-[60rem]/table:gap-x-2">
        {[
          { word: "Forge", fact: "Forge approval", mark: forge },
          { word: "Ariadne", fact: "Ariadne review", mark: ariadne },
        ].map(({ word, fact, mark }) => (
          <span
            key={word}
            data-approval
            className="contents @max-[60rem]/table:flex @max-[60rem]/table:items-center @max-[60rem]/table:gap-x-1.5"
          >
            {/* The icon's name says the fact. */}
            <span aria-hidden="true" className="text-muted-foreground">
              {word}
            </span>
            <FactIcon fact={fact} mark={mark} />
          </span>
        ))}
      </span>
    </TableCell>
  )
}

/**
 * The Ariadne work cell: two places of one width, so the Review links align
 * down the table. A place holds one link for each session, one under another.
 * In the narrow layout the links stand in the line of facts, and an empty place
 * takes no room.
 */
function WorkCell({ work, number, showHost }: { work: Work[]; number: number; showHost: boolean }) {
  return (
    <TableCell className={work.length > 0 ? undefined : NO_LINE}>
      <span className="grid w-max grid-cols-[repeat(2,4.75rem)] gap-x-2 @max-[60rem]/table:flex @max-[60rem]/table:w-auto @max-[60rem]/table:flex-wrap @max-[60rem]/table:gap-x-2">
        {PLACES.map((kinds) => {
          const links = kinds.flatMap((kind) => work.filter((each) => each.kind === kind))
          return (
            <span
              key={kinds[0]}
              data-work-place
              className={cn(
                "flex flex-col items-start @max-[60rem]/table:flex-row @max-[60rem]/table:flex-wrap @max-[60rem]/table:gap-x-2",
                links.length === 0 && "@max-[60rem]/table:hidden",
              )}
            >
              {links.map((each) => (
                <WorkLink
                  key={`${each.kind} ${each.host}`}
                  work={each}
                  number={number}
                  showHost={showHost}
                />
              ))}
            </span>
          )
        })}
      </span>
    </TableCell>
  )
}

/** A session at work, a link to its panel: its icon, its word and its host's icon. */
function WorkLink({ work, number, showHost }: { work: Work; number: number; showHost: boolean }) {
  const { word, icon: Icon } = WORK[work.kind]
  const name = `Open the ${work.kind} session of #${number}${showHost ? ` on ${work.host}` : ""}`
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <Link
            to={work.to}
            aria-label={name}
            data-work={work.kind}
            // The target is taller than the line and leaves the line its height.
            className="-my-0.5 inline-flex h-6 items-center gap-1 rounded-sm text-xs whitespace-nowrap text-status-review outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring @max-[60rem]/table:gap-0.5"
          />
        }
      >
        <Icon aria-hidden="true" className="size-4 shrink-0" />
        {word}
        {showHost ? <HostDot host={work.host} className="size-3" decorative /> : null}
      </TooltipTrigger>
      <TooltipContent className={HOST_HINT}>{name}</TooltipContent>
    </Tooltip>
  )
}

/**
 * The narrow layout of a request row: the request across it, then its facts in
 * one line that wraps, under the title, and the menu at the end of that line,
 * where the keyboard meets it last. The table's own fold is a grid, so each
 * rule here overrides it.
 */
const FOLDED_ROW =
  "@max-[60rem]/table:flex! @max-[60rem]/table:flex-wrap @max-[60rem]/table:gap-x-2.5! @max-[60rem]/table:pl-9!"

/** The request starts at the row's edge, so its icon hangs before the facts. */
const FOLDED_REQUEST = "@max-[60rem]/table:-ml-6 @max-[60rem]/table:basis-[calc(100%+1.5rem)]"

function PullRequestRow({
  row,
  ariadne,
  showHost,
  work,
  onInspect,
}: {
  /** The newest of the request's rows: its forge facts. */
  row: HostRow<PullRequestDto>
  /** The Ariadne review of its newest commit, over every host. */
  ariadne: Mark
  /** Whether each session names its host. */
  showHost: boolean
  work: Work[]
  onInspect: () => void
}) {
  const age = <When at={row.updated_at} format="age" label="updated" />
  return (
    <TableRow
      data-table-row
      onClick={(event) => {
        // React also bubbles clicks from the action dialogs' portals.
        const target = event.target as Element
        if (event.currentTarget.contains(target) && !target.closest("a")) onInspect()
      }}
      onKeyDown={(event) => {
        if (event.key === "Enter" && event.target === event.currentTarget) onInspect()
      }}
      tabIndex={0}
      aria-label={`Open #${row.number} ${row.title}`}
      className={cn("cursor-pointer", FOLDED_ROW)}
    >
      <TableCell className={cn(ITEM_CELL, FOLDED_REQUEST)}>
        <Item
          icon={<FactIcon fact="State" mark={stateMark(row)} />}
          title={<ItemTitle>{row.title}</ItemTitle>}
          facts={
            <>
              <ForgeLink
                href={row.url}
                name={pullRequestName(row.url, row.number, row.title)}
                className="tabular-nums hover:text-foreground"
              >
                #{row.number}
              </ForgeLink>
              <FactGap />
              {/* A login with no break in it breaks inside, never past the cell. */}
              <span className="min-w-0 [overflow-wrap:anywhere]">
                {row.role === "author" ? "by you" : `by ${row.author_login}`}
              </span>
              <span className={cn("inline-flex gap-1.5 tabular-nums", FOLDED_ONLY)}>
                <FactGap />
                {age}
              </span>
            </>
          }
        />
      </TableCell>
      <ChecksCell mark={checksMark(row)} />
      <ApprovalCell forge={reviewMark(row)} ariadne={ariadne} />
      {/* The row ignores a click on a link, so the space around the links
          opens the request's panel, and each link its session's. */}
      <WorkCell work={work} number={row.number} showHost={showHost} />
      {/* The narrow layout has the age under the title. */}
      <TableCell className={cn("text-right", NO_LINE)}>
        <Activity>{age}</Activity>
      </TableCell>
      <TableCell className="text-right @max-[60rem]/table:ml-auto">
        <RowActions row={row} onInspect={onInspect} />
      </TableCell>
    </TableRow>
  )
}

/** Read the other hosts' copies on first open, keeping the trigger mounted. */
function RowActions({ row, onInspect }: { row: HostRow<PullRequestDto>; onInspect: () => void }) {
  const [loaded, setLoaded] = useState(false)
  const { copies, settled } = useRequestCopies(row, row.host, loaded)
  return (
    <PullRequestHeader
      pull={row}
      host={row.host}
      copies={copies}
      settled={loaded && settled}
      rowMenu={{ onInspect, onOpen: () => setLoaded(true), loaded }}
      onSessionStarted={() => {}}
    />
  )
}
