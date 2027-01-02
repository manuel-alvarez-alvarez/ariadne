/**
 * The sessions screen: every agent Ariadne has run, newest activity first.
 *
 * The panels answer "what is this task's author doing"; this screen answers
 * the question no panel can — "what is running right now", and "which agent
 * failed while I was away". A row opens the session's own panel (`?session=`)
 * over this screen rather than navigating anywhere, so the list — and the
 * filters that produced it — stays behind it with the picked row still marked.
 *
 * `GET /v1/sessions` answers in pages (see `useSessionPages`), and every filter
 * goes to the daemon with the request. The next page is read at the end of the
 * table. An event of one session changes one row, so each row is memoized on
 * the cached session and on plain values.
 */

import { useQueries, useQuery } from "@tanstack/react-query"
import { ListChecksIcon, ListTreeIcon, SearchIcon, XIcon } from "lucide-react"
import { memo, useCallback, useMemo, useRef, useState } from "react"
import { useNavigate, useSearchParams } from "react-router-dom"

import {
  type Host,
  type HostRow,
  type SessionDto,
  type SessionPageFilters,
  type SessionRowDto,
  type TaskRowDto,
  UNKNOWN_HOST,
} from "@/api"
import { DataTable, OpenTableRow, TableEmpty } from "@/components/data-table"
import { HostListErrors } from "@/components/error-state"
import { HostCoverage } from "@/components/host-coverage"
import { HostLabel } from "@/components/host-label"
import { IconButton } from "@/components/icon-button"
import { MoreRows } from "@/components/more-rows"
import { PageHeader } from "@/components/page-header"
import { TokenFigure } from "@/components/token-figure"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Skeleton } from "@/components/ui/skeleton"
import { TableCell } from "@/components/ui/table"
import { When } from "@/components/when"
import { pinLabel } from "@/features/models/model-ref"
import { PullRequestLink } from "@/features/pull-requests/pull-request-link"
import { taskQueryOptions, useTaskLists } from "@/features/tasks/queries"
import { useRunHosts } from "@/features/tasks/source-host"
import { sessionColumn } from "@/features/tasks/steps"
import { useHostSelection } from "@/hooks/use-host-filter"
import { useRowsShowHost } from "@/hooks/use-host-label"
import { SEAT_LABELS, shortId } from "@/lib/format"
import { paths, sessionPanelFrom } from "@/routes/paths"
import { BROWSE_FILTER_PARAMS, useBrowseFilters } from "./browse-filters"
import { ActivityFilter, AgentFilter, DirectoryFilter, FilterMenu, TypedFilter } from "./filter-bar"
import {
  ALL,
  ATTENTION,
  type FilterParam,
  LIVE,
  SEAT_PARAM,
  SEATS,
  STATUS_PARAM,
  STATUSES,
  seatFilterLabel,
  statusFilters,
  statusLabel,
  TASK_PARAM,
  type TaskScope,
  TREE_PARAM,
} from "./filters"
import { useSessionPages } from "./queries"
import type { ListedSession, RowBlock } from "./row-blocks"
import {
  SESSION_STATUS_META,
  SessionAttentionBadge,
  SessionStatusBadge,
  shownAttention,
} from "./session-display"
import { type SessionRowDialog, SessionRowDialogs, SessionRowMenu } from "./session-row-menu"
import { useSessionFilters } from "./use-session-filters"

const SESSION_COLUMNS = [
  { header: "Title", className: "w-56" },
  { header: "Status", className: "w-30" },
  { header: "Work", className: "w-52" },
  { header: "Agent", className: "w-36" },
  { header: "Tokens", alignRight: true, className: "w-52" },
  { header: "Last activity", alignRight: true, className: "w-26" },
  {},
]

function movedAt(session: SessionDto): string {
  return session.last_activity_at ?? session.created_at
}

/** Ids are one daemon's own, so a lookup is by host and id. */
function hostKey(host: string, id: string): string {
  return `${host}:${id}`
}

function byHostId<T extends { id: string }>(rows: HostRow<T>[]): Map<string, T> {
  return new Map(rows.map((row) => [hostKey(row.host, row.id), row]))
}

/** The loaded task rows that name what a session works on, by host and id. */
type Work = Map<string, TaskRowDto>

function taskOf({ session, host }: ListedSession, tasks: Work): TaskRowDto | undefined {
  return tasks.get(hostKey(host, session.task_id ?? ""))
}

/** A task's title: from its loaded row, or from the session's own row for an older task. */
function taskTitleOf(row: ListedSession, work: Work): string | undefined {
  return row.session.task_id
    ? (taskOf(row, work)?.title ?? row.session.title ?? undefined)
    : undefined
}

/** The title of a row that has no task: its request's. */
function otherTitleOf({ session }: ListedSession): string {
  const { id, title, pull_request_id: pull } = session
  return title ?? (pull ? `Pull request ${shortId(pull)}` : shortId(id))
}

const untitled = new WeakMap<RowBlock, RowBlock>()

/** The rows of a block whose session came with no title of its task: few, and found once. */
function untitledRows(block: RowBlock): RowBlock {
  let rows = untitled.get(block)
  if (!rows) {
    rows = block.filter(({ session }) => session.task_id && !session.title)
    untitled.set(block, rows)
  }
  return rows
}

/**
 * The titles that no list gave, by host and task: an event can add a session
 * whose task is on a page that is not loaded. Each such task is read on its own.
 */
function useMissingTitles(
  blocks: readonly RowBlock[],
  work: Work,
  enabled: boolean,
): ReadonlyMap<string, { title: string | undefined; isPending: boolean }> {
  const missing = enabled
    ? blocks.flatMap(untitledRows).filter((row) => taskTitleOf(row, work) === undefined)
    : []
  const keys = [...new Set(missing.map((row) => hostKey(row.host, row.session.task_id ?? "")))]
  const reads = useQueries({
    queries: keys.map((key) => {
      const at = key.indexOf(":")
      return taskQueryOptions(key.slice(0, at), key.slice(at + 1))
    }),
    combine: (results) =>
      results.map((result) => ({ title: result.data?.title, isPending: result.isPending })),
  })
  return new Map(
    keys.map((key, index) => [key, reads[index] ?? { title: undefined, isPending: true }]),
  )
}

/** One function for the life of the component, which calls the newest `callback`. */
function useStableCallback<A extends unknown[]>(callback: (...args: A) => void) {
  const latest = useRef(callback)
  latest.current = callback
  return useCallback((...args: A) => latest.current(...args), [])
}

export function SessionsPage() {
  const [search] = useSearchParams()
  const navigate = useNavigate()
  const { status, seat, scope, filterBy, clearFilters: clearSessionFilters } = useSessionFilters()
  const browse = useBrowseFilters()

  // Every host the host picker selected: the chips and filters apply to each.
  const selection = useHostSelection()
  // The chip is one host's id: it applies while that host is read, even when the
  // selected host is a worker, since the source of a far task lists its sessions.
  // The URL and the remembered pick keep it for when it is read again.
  const taskScope = scope && selection.scope.includes(scope.host) ? scope : null
  const scoped = taskScope !== null
  // The task is an id of one daemon: ask only it. It lists the sessions of the
  // task on every host, and its total counts them all, so all of them show.
  // With no chip, a daemon lists what it runs itself: ask the selected ones.
  const hosts = taskScope ? [taskScope.host] : selection.read
  const filters: SessionPageFilters = {
    ...statusFilters(status),
    ...browse.filters,
    seat: seat ?? undefined,
    ...(taskScope ? { [taskScope.withSubtasks ? TREE_PARAM : TASK_PARAM]: taskScope.id } : {}),
  }
  // Where each session runs, by `host_daemon_id`.
  const { runHostOf, pending: unidentified } = useRunHosts()
  const { selected } = selection
  const isPicked = useCallback(
    (session: SessionDto) => scoped || selected.has(runHostOf(session.host_daemon_id)),
    [scoped, selected, runHostOf],
  )
  // Until a picked host says its id, none of its rows shows. That is no reason to
  // read on. Under All, a row of a host with no known id shows at once.
  const isPlacing =
    !scoped && !selected.has(UNKNOWN_HOST) && hosts.some((host) => unidentified.has(host))
  const lists = useSessionPages(hosts, filters, isPicked, isPlacing)
  const tasks = useTaskLists(selection.scope)
  const pending = selection.isPending || isPlacing || lists.pending.length > 0
  const titlesPending = tasks.pending.length > 0
  const showHost = useRowsShowHost()
  const work: Work = useMemo(() => byHostId(tasks.rows), [tasks.rows])
  const filtered =
    status !== null ||
    seat !== null ||
    scoped ||
    BROWSE_FILTER_PARAMS.some((param) => browse.values[param])
  const clearFilters = () => clearSessionFilters(BROWSE_FILTER_PARAMS)

  const handleSelect = useStableCallback((session: SessionDto, host: Host) => {
    void navigate(sessionPanelFrom(paths.sessions(), search, session.id, host))
  })
  const handleScope = useStableCallback(filterBy)

  return (
    <div className="flex flex-col gap-4">
      <PageHeader
        title="Sessions"
        description="Every agent Ariadne has run. Pick one to watch its console."
        filters={[
          {
            id: "search",
            active: Boolean(browse.values.q),
            control: (
              <div className="relative w-48">
                <SearchIcon className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground" />
                <TypedFilter
                  label="Search titles"
                  placeholder="Search titles"
                  value={browse.values.q}
                  onSettle={browse.filterBy}
                  param="q"
                  className="pl-8"
                />
              </div>
            ),
          },
          {
            id: "agent",
            active: Boolean(browse.values.agent),
            control: (
              <AgentFilter
                value={browse.values.agent}
                hosts={selection.read}
                onSelect={(agent) => browse.filterBy("agent", agent)}
              />
            ),
          },
          {
            id: "status",
            active: status !== null,
            control: (
              <FilterMenu
                what="Status"
                value={status ?? ALL}
                valueLabel={status ? statusLabel(status) : null}
                onSelect={(value) => filterBy(STATUS_PARAM, value)}
                lead={[
                  { value: LIVE, label: "Live" },
                  { value: ATTENTION, label: "Needs attention" },
                ]}
                options={STATUSES.map((known) => ({
                  value: known,
                  label: SESSION_STATUS_META[known].label,
                }))}
                allLabel="All statuses"
              />
            ),
          },
          {
            id: "seat",
            active: seat !== null,
            control: (
              <FilterMenu
                what="Seat"
                value={seat ?? ALL}
                valueLabel={seat ? seatFilterLabel(seat) : null}
                onSelect={(value) => filterBy(SEAT_PARAM, value)}
                options={SEATS.map((known) => ({ value: known, label: SEAT_LABELS[known] }))}
                allLabel="All seats"
              />
            ),
          },
          {
            id: "directory",
            active: Boolean(browse.values.dir),
            control: <DirectoryFilter value={browse.values.dir} onSettle={browse.filterBy} />,
          },
          {
            id: "activity",
            active: Boolean(browse.values.since || browse.values.until),
            control: (
              <ActivityFilter
                since={browse.values.since}
                until={browse.values.until}
                onChange={browse.filterByMany}
              />
            ),
          },
          ...(taskScope
            ? [
                {
                  id: "task",
                  active: true,
                  control: (
                    <TaskScopeChip
                      scope={taskScope}
                      onWithSubtasks={(on) =>
                        filterBy(on ? TREE_PARAM : TASK_PARAM, taskScope.id, taskScope.host)
                      }
                      onClear={() => filterBy(TASK_PARAM, ALL)}
                    />
                  ),
                },
              ]
            : []),
          ...(filtered
            ? [
                {
                  id: "clear",
                  control: (
                    <Button variant="ghost" size="sm" onClick={clearFilters}>
                      <XIcon />
                      Clear filters
                    </Button>
                  ),
                },
              ]
            : []),
          {
            id: "count",
            control: (
              <div className="text-sm text-muted-foreground tabular-nums">
                {pending ? (
                  <Skeleton aria-label="Loading session count" className="h-4 w-28" />
                ) : (
                  `${lists.rows.count} of ${lists.total} sessions`
                )}
              </div>
            ),
          },
        ]}
      />

      {selection.listed.length > 1 ? (
        <HostCoverage absent={selection.absent} loading={lists.pending} hostCount={hosts.length} />
      ) : null}

      <HostListErrors
        what="sessions"
        errors={lists.errors}
        hostCount={hosts.length}
        hasRows={lists.rows.count > 0}
        onRetry={lists.refetch}
      />
      <SessionsTable
        blocks={lists.rows.blocks}
        runHostOf={runHostOf}
        // With no row on the pages that are read, the next page is on its way.
        pending={pending || lists.isReadingOn}
        more={lists.hasNextPage}
        failed={lists.errors.length + lists.pageErrors.length > 0}
        showHost={(host) => showHost || host === UNKNOWN_HOST || !selected.has(host)}
        work={work}
        titlesPending={titlesPending}
        onSelect={handleSelect}
        onScope={handleScope}
      />
      <HostListErrors
        what="more sessions"
        errors={lists.pageErrors}
        hostCount={hosts.length}
        hasRows
        onRetry={lists.retryPages}
      />
      {pending ? null : <MoreRows key={JSON.stringify(filters)} lists={lists} what="sessions" />}
    </div>
  )
}

function SessionsTable({
  blocks,
  runHostOf,
  pending,
  more,
  failed,
  showHost,
  work,
  titlesPending,
  onSelect,
  onScope,
}: {
  blocks: readonly RowBlock[]
  /** The host a session runs on, by its `host_daemon_id`. */
  runHostOf: ReturnType<typeof useRunHosts>["runHostOf"]
  pending: boolean
  /** Pages are left, so no row does not mean no session. */
  more: boolean
  /** A read failed and says so beside the table, so no row means nothing. */
  failed: boolean
  /** Whether a row names the host its session runs on. */
  showHost: (runHost: Host) => boolean
  work: Work
  /** The tasks that name the rows are still read. */
  titlesPending: boolean
  onSelect: (session: SessionDto, host: Host) => void
  onScope: (param: FilterParam, id: string, host: Host) => void
}) {
  const [dialog, setDialog] = useState<SessionRowDialog | null>(null)
  const missing = useMissingTitles(blocks, work, !titlesPending)
  return (
    <>
      <DataTable
        pinnedEnd
        blocks={blocks}
        keepRowsWhilePending
        label="Sessions"
        query={{ isPending: pending }}
        errorTitle="Could not load sessions"
        columns={SESSION_COLUMNS}
        empty={
          failed ? null : (
            <TableEmpty
              title={more ? "No session to show in the pages read so far." : "No sessions found."}
            />
          )
        }
        rowKey={({ session, host }) => hostKey(host, session.id)}
        renderRow={(row) => {
          const { session, host } = row
          const runHost = runHostOf(session.host_daemon_id)
          const task = taskOf(row, work)
          const read = missing.get(hostKey(host, session.task_id ?? ""))
          const taskTitle = taskTitleOf(row, work) ?? read?.title
          const loading = taskTitle === undefined && (titlesPending || !!read?.isPending)
          return (
            <SessionTableRow
              session={session}
              host={host}
              runHost={runHost}
              showHost={showHost(runHost)}
              title={
                !session.task_id
                  ? otherTitleOf(row)
                  : (taskTitle ?? (loading ? "" : shortId(session.task_id)))
              }
              taskTitle={taskTitle}
              column={sessionColumn(session, task)}
              onSelect={onSelect}
              onDialog={setDialog}
              onScope={onScope}
            />
          )
        }}
      />
      <SessionRowDialogs dialog={dialog} onClose={() => setDialog(null)} />
    </>
  )
}

/** One row, drawn again only when its session or one of its names changes. */
const SessionTableRow = memo(function SessionTableRow({
  session,
  host,
  runHost,
  showHost,
  title,
  taskTitle,
  column,
  onSelect,
  onDialog,
  onScope,
}: {
  session: SessionRowDto
  /** The host that lists the session, which its reads and actions go to. */
  host: Host
  runHost: Host
  /** Name the host the session runs on. */
  showHost: boolean
  /** Empty while it is read. */
  title: string
  taskTitle: string | undefined
  /** The workflow column a step agent staffs, which names it in place of its seat. */
  column: string | undefined
  onSelect: (session: SessionDto, host: Host) => void
  onDialog: (dialog: SessionRowDialog) => void
  /** Narrow the table to a seat or a task picked in the row, on the row's host. */
  onScope: (param: FilterParam, id: string, host: Host) => void
}) {
  const directory = session.worktree_path
  const id = shortId(session.id)
  return (
    <OpenTableRow onOpen={() => onSelect(session, host)} aria-label={title || "Loading title"}>
      <TableCell className="max-w-72">
        <span className="flex min-w-0 items-center gap-2">
          <span className="truncate" title={title === id ? session.id : title}>
            {title || <Skeleton aria-label="Loading title" className="h-4 w-40" />}
          </span>
          {showHost ? <HostLabel host={runHost} /> : null}
        </span>
        {title !== id || directory ? (
          <span className="flex items-center gap-2 font-mono text-xs text-muted-foreground">
            {title !== id ? <span title={session.id}>{id}</span> : null}
            {directory ? (
              <span className="truncate" title={directory}>
                {directory}
              </span>
            ) : null}
          </span>
        ) : null}
      </TableCell>
      <TableCell>
        <div className="flex flex-wrap items-center gap-1.5">
          <SessionStatusBadge status={session.status} />
          <RowAttention session={session} />
        </div>
      </TableCell>
      <TableCell className="max-w-64">
        <WorkCell
          host={host}
          session={session}
          taskTitle={taskTitle}
          column={column}
          onScope={(param, id) => onScope(param, id, host)}
        />
      </TableCell>
      <TableCell className="max-w-40 truncate text-muted-foreground">
        {pinLabel(session.model, session.effort)}
      </TableCell>
      <TableCell className="text-right text-xs text-muted-foreground">
        <TokenFigure usage={session.usage} />
      </TableCell>
      <TableCell className="text-right tabular-nums text-muted-foreground">
        <When at={movedAt(session)} format="age" label="last activity" />
      </TableCell>
      <TableCell className="text-right">
        <SessionRowMenu
          host={host}
          session={session}
          onSelect={(next) => onSelect(next, host)}
          onDialog={onDialog}
        />
      </TableCell>
    </OpenTableRow>
  )
})

/** The reason badge of a row, in the words the attention list uses. */
function RowAttention({ session }: { session: SessionDto }) {
  const attention = shownAttention(session)
  return attention ? <SessionAttentionBadge attention={attention} /> : null
}

/**
 * What an Ariadne session works on, in one cell: the seat it holds and the task
 * it is under — a step agent's seat named by the workflow column it staffs. The
 * seat is a badge of one width, so the tasks of every row line up beside it.
 * Picking the seat or the task narrows the table to its sessions, the way the
 * filters in the header do. A pull request session has no task: its request
 * stands in its place, by title, linked to the forge.
 */
function WorkCell({
  host,
  session,
  taskTitle,
  column,
  onScope,
}: {
  host: Host
  session: SessionDto
  taskTitle: string | undefined
  column: string | undefined
  onScope: (param: FilterParam, id: string) => void
}) {
  const { task_id: taskId, seat, pull_request_id: pullRequestId } = session
  if (!taskId && !seat && !pullRequestId) return <Dash />
  const taskName = taskId ? (taskTitle ?? shortId(taskId)) : ""
  return (
    <div className="flex min-w-0 items-start gap-2 text-xs">
      {seat ? (
        <Badge
          variant="outline"
          render={
            <button
              type="button"
              aria-label={`${column ?? SEAT_LABELS[seat]}: show the sessions of the seat ${SEAT_LABELS[seat]}`}
              onClick={() => onScope(SEAT_PARAM, seat)}
            />
          }
          className="w-22 shrink-0 truncate font-normal text-muted-foreground hover:text-foreground"
        >
          {column ?? SEAT_LABELS[seat]}
        </Badge>
      ) : null}
      <div className="flex min-w-0 flex-col gap-0.5 pt-px">
        {taskId ? (
          <button
            type="button"
            title={`Task: ${taskName}`}
            aria-label={`Show the sessions of the task ${taskName}`}
            onClick={() => onScope(TASK_PARAM, taskId)}
            className="flex min-w-0 items-center gap-1 rounded-sm text-left text-muted-foreground underline-offset-2 outline-none hover:text-foreground hover:underline focus-visible:ring-2 focus-visible:ring-ring"
          >
            <ListChecksIcon aria-hidden className="size-3.5 shrink-0 text-muted-foreground" />
            <span className="min-w-0 truncate">{taskName}</span>
          </button>
        ) : null}
        {pullRequestId ? <PullRequestLink id={pullRequestId} host={host} /> : null}
      </div>
    </div>
  )
}

function Dash() {
  return <span>—</span>
}

/**
 * What the screen is narrowed to, and the way out of it.
 *
 * A task is a filter with no menu behind it — there is no list of every task
 * worth putting in a dropdown, and a scope arrives as a link from the work
 * itself (`#/sessions?task=<id>`) or as one deep link kept between visits. So it
 * shows as a header chip: the task's own title where the app knows it, its short
 * id where it does not, a control that takes its subtasks in, and one click to
 * drop it.
 */
function TaskScopeChip({
  scope,
  onWithSubtasks,
  onClear,
}: {
  scope: TaskScope
  onWithSubtasks: (on: boolean) => void
  onClear: () => void
}) {
  const task = useQuery(taskQueryOptions(scope.host, scope.id))
  const name = task.data?.title ?? shortId(scope.id)
  return (
    <div className="flex h-8 max-w-96 items-center gap-1.5 rounded-lg border pl-2.5 text-xs font-medium">
      <span className="text-muted-foreground">Task</span>
      <span className="min-w-0 truncate" title={name}>
        {name}
      </span>
      {scope.withSubtasks ? (
        <span className="shrink-0 text-muted-foreground">with subtasks</span>
      ) : null}
      <span className="-my-px -mr-px flex">
        <IconButton
          variant={scope.withSubtasks ? "secondary" : "ghost"}
          size="icon"
          icon={<ListTreeIcon />}
          label="With subtasks"
          aria-pressed={scope.withSubtasks}
          onClick={() => onWithSubtasks(!scope.withSubtasks)}
          className="text-muted-foreground hover:text-foreground"
        />
        <IconButton
          variant="ghost"
          size="icon"
          icon={<XIcon />}
          label="Show sessions for every task"
          onClick={onClear}
          className="text-muted-foreground hover:text-foreground"
        />
      </span>
    </div>
  )
}
