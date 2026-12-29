/**
 * The sessions screen: every agent Ariadne has run, newest activity first.
 *
 * The panels answer "what is this task's author doing"; this screen answers
 * the question no panel can — "what is running right now", and "which agent
 * failed while I was away". A row opens the session's own panel (`?session=`)
 * over this screen rather than navigating anywhere, so the list — and the
 * filters that produced it — stays behind it with the picked row still marked.
 *
 * `GET /v1/sessions` answers whole (see `queries.ts`). `status`, `seat`,
 * `goal` and `task` are asked of the daemon, or narrowed by its answer; the
 * agent, directory, activity window and search are applied to the rows here
 * (see {@link matchesBrowse}).
 */

import { useQueries, useQuery } from "@tanstack/react-query"
import { ListChecksIcon, type LucideIcon, SearchIcon, TargetIcon, XIcon } from "lucide-react"
import { useMemo } from "react"
import { useNavigate, useSearchParams } from "react-router-dom"

import {
  type GoalDto,
  type Host,
  type HostRow,
  type SessionDto,
  type SessionRowDto,
  type TaskRowDto,
  UNKNOWN_HOST,
  useHostLists,
} from "@/api"
import { HostListErrors } from "@/components/error-state"
import { HostCoverage } from "@/components/host-coverage"
import { HostLabel } from "@/components/host-label"
import { PageHeader } from "@/components/page-header"
import { ScrollableTable } from "@/components/scroll-edge"
import { TokenFigure } from "@/components/token-figure"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Skeleton } from "@/components/ui/skeleton"
import { TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table"
import { When } from "@/components/when"
import { goalsQueryOptions } from "@/features/goals/queries"
import { parseModelRef, pinLabel } from "@/features/models/model-ref"
import { PullRequestLink } from "@/features/pull-requests/pull-request-link"
import { taskQueryOptions, useTaskLists } from "@/features/tasks/queries"
import { useRunHostResolver } from "@/features/tasks/source-host"
import { sessionColumn } from "@/features/tasks/steps"
import { useHostSelection } from "@/hooks/use-host-filter"
import { useRowsShowHost } from "@/hooks/use-host-label"
import { cn, SEAT_LABELS, shortId } from "@/lib/format"
import { paths, sessionPanelFrom } from "@/routes/paths"
import { BROWSE_FILTER_PARAMS, type BrowseFilters, useBrowseFilters } from "./browse-filters"
import { ActivityFilter, AgentFilter, DirectoryFilter, FilterMenu, TypedFilter } from "./filter-bar"
import {
  ALL,
  ATTENTION,
  type FilterParam,
  GOAL_PARAM,
  LIVE,
  SEAT_PARAM,
  SEATS,
  STATUS_PARAM,
  STATUSES,
  seatFilterLabel,
  statusFilters,
  statusLabel,
  TASK_PARAM,
} from "./filters"
import { type SessionListFilters, sessionsQueryOptions } from "./queries"
import {
  SESSION_STATUS_META,
  SessionAttentionBadge,
  SessionStatusBadge,
  shownAttention,
} from "./session-display"
import { useSessionFilters } from "./use-session-filters"

const LOADING_ROWS = ["first", "second", "third"]
const SESSION_COLUMNS = [
  { key: "title", header: "Title", className: "min-w-56" },
  { key: "status", header: "Status" },
  { key: "work", header: "Work", className: "min-w-48" },
  { key: "agent", header: "Agent" },
  { key: "tokens", header: "Tokens", className: "text-right" },
  { key: "activity", header: "Last activity", className: "text-right" },
]
/** A session row: the host that listed it, and the host it runs on. */
type SessionRow = HostRow<SessionRowDto & { runHost: Host }>

function movedAt(session: SessionDto): string {
  return session.last_activity_at ?? session.created_at
}

/** What a row is about: the task it ran, the goal it planned, or the request it reviewed. */
/** Ids are one daemon's own, so a lookup is by host and id. */
function hostKey(host: string, id: string): string {
  return `${host}:${id}`
}

function byHostId<T extends { id: string }>(rows: HostRow<T>[]): Map<string, T> {
  return new Map(rows.map((row) => [hostKey(row.host, row.id), row]))
}

/** The goals and the loaded task rows that name what a session works on. */
interface Work {
  goals: Map<string, GoalDto>
  tasks: Map<string, TaskRowDto>
}

/**
 * The goal of a session. A far task's worker lists sessions of a goal that
 * another daemon has, so the goal is looked up there too.
 */
function goalOf(session: HostRow<SessionRowDto>, { goals }: Work): GoalDto | undefined {
  const id = session.goal_id
  return id ? (goals.get(hostKey(session.host, id)) ?? goals.get(id)) : undefined
}

function taskOf(session: HostRow<SessionRowDto>, { tasks }: Work): TaskRowDto | undefined {
  return tasks.get(hostKey(session.host, session.task_id ?? ""))
}

/** A task's title: from its loaded row, or from the session's own row for an older task. */
function taskTitleOf(session: HostRow<SessionRowDto>, work: Work): string | undefined {
  return session.task_id ? (taskOf(session, work)?.title ?? session.title ?? undefined) : undefined
}

function ariadneTitle(session: HostRow<SessionRowDto>, work: Work): string {
  if (session.task_id) return taskTitleOf(session, work) ?? shortId(session.task_id)
  if (session.goal_id) return goalOf(session, work)?.title ?? shortId(session.goal_id)
  return session.pull_request_id
    ? `Pull request ${shortId(session.pull_request_id)}`
    : shortId(session.id)
}

/**
 * The titles that no list gave: an event adds a session with no title, and its
 * task can be on a page that is not loaded. Each such task is read on its own.
 */
function useMissingTitles(
  sessions: HostRow<SessionRowDto>[],
  work: Work,
  enabled: boolean,
): { rows: HostRow<SessionRowDto>[]; loading: ReadonlySet<string> } {
  const missing = enabled
    ? sessions.filter((session) => session.task_id && taskTitleOf(session, work) === undefined)
    : []
  const keys = [...new Set(missing.map((one) => hostKey(one.host, one.task_id ?? "")))]
  const reads = useQueries({
    queries: keys.map((key) => {
      const at = key.indexOf(":")
      return taskQueryOptions(key.slice(0, at), key.slice(at + 1))
    }),
    combine: (results) => ({
      titles: results.map((result) => result.data?.title),
      pending: results.map((result) => result.isPending),
    }),
  })
  const titles = new Map(keys.map((key, index) => [key, reads.titles[index]]))
  return {
    rows: sessions.map((session) => {
      const title = titles.get(hostKey(session.host, session.task_id ?? ""))
      return title ? { ...session, title } : session
    }),
    loading: new Set(keys.filter((_, index) => reads.pending[index])),
  }
}

/** Whether a session matches the agent, directory, activity and search filters. */
function matchesBrowse(
  session: SessionDto,
  title: string,
  { agent, dir, since, until, q }: BrowseFilters,
): boolean {
  if (agent && parseModelRef(session.model)?.agent !== agent) return false
  if (dir && !(session.worktree_path ?? "").startsWith(dir)) return false
  const at = movedAt(session)
  if (since && new Date(at) < new Date(since)) return false
  if (until && new Date(at) > new Date(until)) return false
  if (q && !title.toLowerCase().includes(q.toLowerCase())) return false
  return true
}

export function SessionsPage() {
  const [search] = useSearchParams()
  const navigate = useNavigate()
  const {
    status,
    seat,
    goal,
    task,
    goalHost,
    taskHost,
    filterBy,
    clearFilters: clearSessionFilters,
  } = useSessionFilters()
  const browse = useBrowseFilters()

  // Every host the header's picker selected: the chips and filters apply to each.
  const selection = useHostSelection()
  // A far task's sessions are listed by its goal's daemon, so every reachable
  // host is read, and the screen shows the sessions that run on the selected ones.
  const hosts = selection.scope
  // A chip is one host's id: it applies while that host is read, even when the
  // selected host is a worker, since the daemon of the goal lists its sessions.
  // The URL and the remembered pick keep it for when it is read again.
  const goalScope = goal !== null && hosts.includes(goalHost) ? goal : null
  const taskScope = task !== null && hosts.includes(taskHost) ? task : null
  const baseFilters: SessionListFilters = {
    ...statusFilters(status),
    seat: seat ?? undefined,
  }
  // The goal and the task are ids of one daemon: ask only it, and show no
  // session another daemon lists, which is of other goals and tasks.
  const read = useHostLists(hosts, (host) =>
    sessionsQueryOptions(host, {
      ...baseFilters,
      goal: goalScope !== null && host === goalHost ? goalScope : undefined,
      task: taskScope !== null && host === taskHost ? taskScope : undefined,
    }),
  )
  const goals = useHostLists(hosts, (host) => goalsQueryOptions(host))
  const tasks = useTaskLists(hosts)
  const pending = selection.isPending || read.pending.length > 0
  const titlesPending = goals.pending.length > 0 || tasks.pending.length > 0
  const showHost = useRowsShowHost()
  const work: Work = useMemo(
    () => ({
      goals: new Map([...goals.rows.map((row) => [row.id, row] as const), ...byHostId(goals.rows)]),
      tasks: byHostId(tasks.rows),
    }),
    [goals.rows, tasks.rows],
  )
  const titled = useMissingTitles(read.rows, work, !titlesPending)
  // The sessions that run on a selected host, by `host_daemon_id`.
  const runHostOf = useRunHostResolver()
  const sessions = {
    ...read,
    rows: titled.rows.flatMap((row): SessionRow[] => {
      const runHost = runHostOf(row.host_daemon_id)
      if (goalScope !== null && row.host !== goalHost) return []
      if (taskScope !== null && row.host !== taskHost) return []
      return selection.selected.has(runHost) ? [{ ...row, runHost }] : []
    }),
  }

  const rows = useMemo(
    () =>
      sessions.rows
        .filter((session) => matchesBrowse(session, ariadneTitle(session, work), browse.filters))
        .sort((a, b) => movedAt(b).localeCompare(movedAt(a))),
    [sessions.rows, browse.filters, work],
  )

  const filtered =
    status !== null ||
    seat !== null ||
    goalScope !== null ||
    taskScope !== null ||
    BROWSE_FILTER_PARAMS.some((param) => browse.values[param])
  const clearFilters = () => clearSessionFilters(BROWSE_FILTER_PARAMS)

  function handleSelect(session: SessionRow) {
    void navigate(sessionPanelFrom(paths.sessions(), search, session.id, session.host))
  }

  return (
    <div className="flex flex-col gap-4">
      <PageHeader
        title="Sessions"
        description="Every agent Ariadne has run. Pick one to watch its console."
      />

      {/* The search first, since finding one conversation by what it was
          about is what the bar is used for most, with the count at the other end
          of its row. Under it, one compact trigger per
          filter, each naming what it filters and what it is set to. The two
          free-form ones — the directory and the activity window — open a
          popover rather than sitting in the bar as bare fields: an empty date
          field in WebKit shows today's date, which read as a filter that was
          set. */}
      <div className="flex flex-col gap-2">
        <div className="flex flex-wrap items-center gap-2">
          <div className="relative w-full max-w-md min-w-48 flex-1">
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

          <div className="ml-auto flex items-center gap-3">
            <div className="text-sm text-muted-foreground tabular-nums">
              {pending ? (
                <Skeleton className="h-4 w-28" />
              ) : (
                `${rows.length} of ${sessions.rows.length} sessions`
              )}
            </div>
          </div>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <AgentFilter
            value={browse.values.agent}
            hosts={selection.read}
            onSelect={(agent) => browse.filterBy("agent", agent)}
          />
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
          <FilterMenu
            what="Seat"
            value={seat ?? ALL}
            valueLabel={seat ? seatFilterLabel(seat) : null}
            onSelect={(value) => filterBy(SEAT_PARAM, value)}
            options={SEATS.map((known) => ({ value: known, label: SEAT_LABELS[known] }))}
            allLabel="All seats"
          />
          <DirectoryFilter value={browse.values.dir} onSettle={browse.filterBy} />
          <ActivityFilter
            since={browse.values.since}
            until={browse.values.until}
            onChange={browse.filterByMany}
          />

          {filtered ? (
            <Button variant="ghost" size="sm" onClick={clearFilters}>
              <XIcon />
              Clear filters
            </Button>
          ) : null}
        </div>
      </div>

      <ScopeChips
        goal={goalScope}
        goalHost={goalHost}
        task={taskScope}
        taskHost={taskHost}
        onClear={filterBy}
      />

      {selection.listed.length > 1 ? (
        <HostCoverage
          absent={selection.absent}
          loading={sessions.pending}
          hostCount={hosts.length}
        />
      ) : null}

      <HostListErrors
        what="sessions"
        errors={sessions.errors}
        hostCount={hosts.length}
        hasRows={rows.length > 0}
        onRetry={() => sessions.refetch()}
      />
      <SessionsTable
        rows={rows}
        pending={pending}
        titlePending={(session) =>
          titlesPending
            ? taskTitleOf(session, work) === undefined
            : titled.loading.has(hostKey(session.host, session.task_id ?? ""))
        }
        showHost={showHost}
        work={work}
        onSelect={handleSelect}
        onScope={filterBy}
      />
    </div>
  )
}

function SessionsTable({
  rows,
  pending,
  titlePending,
  showHost,
  work,
  onSelect,
  onScope,
}: {
  rows: SessionRow[]
  pending: boolean
  /** The title of a row is still being read. */
  titlePending: (session: SessionRow) => boolean
  showHost: boolean
  work: Work
  onSelect: (session: SessionRow) => void
  onScope: (param: FilterParam, id: string, host: Host) => void
}) {
  return (
    <ScrollableTable className="rounded-xl border">
      <TableHeader>
        <TableRow className="hover:bg-transparent">
          {SESSION_COLUMNS.map((column) => (
            <TableHead key={column.key} className={column.className}>
              {column.header}
            </TableHead>
          ))}
        </TableRow>
      </TableHeader>
      <TableBody>
        {rows.length ? (
          rows.map((session) => (
            <SessionRow
              key={`${session.host}:${session.id}`}
              session={session}
              showHost={showHost}
              title={titlePending(session) ? "" : ariadneTitle(session, work)}
              goalTitle={
                goalOf(session, work)?.title ??
                taskOf(session, work)?.execution_context?.source_goal?.title
              }
              taskTitle={taskTitleOf(session, work)}
              column={sessionColumn(session, taskOf(session, work), goalOf(session, work))}
              onSelect={() => onSelect(session)}
              onScope={onScope}
            />
          ))
        ) : !pending ? (
          <TableRow className="hover:bg-transparent">
            <TableCell colSpan={SESSION_COLUMNS.length} className="p-0">
              <p className="px-4 py-8 text-center text-sm text-muted-foreground">
                No sessions found.
              </p>
            </TableCell>
          </TableRow>
        ) : null}
        {pending ? <SessionLoadingRows /> : null}
      </TableBody>
    </ScrollableTable>
  )
}

function SessionLoadingRows() {
  return LOADING_ROWS.map((row) => (
    <TableRow key={row} className="hover:bg-transparent">
      {SESSION_COLUMNS.map((column) => (
        <TableCell key={column.key}>
          <Skeleton className="h-4 w-full" />
        </TableCell>
      ))}
    </TableRow>
  ))
}

function SessionRow({
  session,
  showHost,
  title,
  goalTitle,
  taskTitle,
  column,
  onSelect,
  onScope,
}: {
  session: SessionRow
  /** Name the host the session runs on, under All. */
  showHost: boolean
  title: string
  goalTitle: string | undefined
  taskTitle: string | undefined
  /** The workflow column a step agent staffs, which names it in place of its seat. */
  column: string | undefined
  onSelect: () => void
  /** Narrow the table to a goal or a task picked in the row, on the row's host. */
  onScope: (param: FilterParam, id: string, host: Host) => void
}) {
  const directory = session.worktree_path
  return (
    <TableRow
      tabIndex={0}
      className="cursor-pointer bg-background focus-visible:outline-none focus-visible:-outline-offset-2 focus-visible:ring-2 focus-visible:ring-ring/50"
      aria-label={title || "Loading title"}
      onClick={(event) => {
        const target = event.target as Element
        if (event.currentTarget.contains(target) && !target.closest("button, a")) onSelect()
      }}
      onKeyDown={(event) => {
        if (event.target !== event.currentTarget) return
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault()
          onSelect()
        }
      }}
    >
      <TableCell className="max-w-72">
        <span className="flex min-w-0 items-center gap-2">
          <span className="truncate" title={title}>
            {title || <Skeleton aria-label="Loading title" className="h-4 w-40" />}
          </span>
          {showHost || session.runHost === UNKNOWN_HOST ? (
            <HostLabel host={session.runHost} />
          ) : null}
        </span>
        {/* Where the agent ran: a goal's or a task's worktree. It rides under
            the title rather than taking a column of its own. */}
        {directory ? (
          <span
            className="block truncate font-mono text-xs text-muted-foreground"
            title={directory}
          >
            {directory}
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
          host={session.host}
          session={session}
          goalTitle={goalTitle}
          taskTitle={taskTitle}
          column={column}
          onScope={(param, id) => onScope(param, id, session.host)}
        />
      </TableCell>
      <TableCell className="max-w-40 truncate text-xs text-muted-foreground">
        {pinLabel(session.model, session.effort)}
      </TableCell>
      <TableCell className="text-right text-xs text-muted-foreground">
        <TokenFigure usage={session.usage} />
      </TableCell>
      <TableCell className="text-right tabular-nums text-muted-foreground">
        <When at={movedAt(session)} format="age" label="last activity" />
      </TableCell>
    </TableRow>
  )
}

/** The reason badge of a row, in the words the attention list uses. */
function RowAttention({ session }: { session: SessionDto }) {
  const attention = shownAttention(session)
  return attention ? <SessionAttentionBadge attention={attention} /> : null
}

/**
 * What an Ariadne session works on, in one cell: the seat it holds, the goal
 * it is under, and the task under that — a step agent's seat named by the
 * workflow column it staffs. The seat is a badge of one width, so
 * the goals and tasks of every row line up beside it. Picking the goal or the
 * task narrows the table to its sessions, the way the chips above it do. A
 * pull request session has neither: its request stands in their place, by
 * title, linked to the forge.
 */
function WorkCell({
  host,
  session,
  goalTitle,
  taskTitle,
  column,
  onScope,
}: {
  host: Host
  session: SessionDto
  goalTitle: string | undefined
  taskTitle: string | undefined
  column: string | undefined
  onScope: (param: FilterParam, id: string) => void
}) {
  const { goal_id: goalId, task_id: taskId, seat, pull_request_id: pullRequestId } = session
  if (!goalId && !taskId && !seat && !pullRequestId) return <Dash />
  return (
    <div className="flex min-w-0 items-start gap-2 text-xs">
      {seat ? (
        <Badge
          variant="outline"
          className="w-22 shrink-0 truncate font-normal text-muted-foreground"
        >
          {column ?? SEAT_LABELS[seat]}
        </Badge>
      ) : null}
      <div className="flex min-w-0 flex-col gap-0.5 pt-px">
        {goalId ? (
          <WorkLink
            icon={TargetIcon}
            name={goalTitle ?? shortId(goalId)}
            what="goal"
            onClick={() => onScope(GOAL_PARAM, goalId)}
          />
        ) : null}
        {taskId ? (
          <WorkLink
            icon={ListChecksIcon}
            name={taskTitle ?? shortId(taskId)}
            what="task"
            onClick={() => onScope(TASK_PARAM, taskId)}
            className="text-muted-foreground"
          />
        ) : null}
        {pullRequestId ? <PullRequestLink id={pullRequestId} host={host} /> : null}
      </div>
    </div>
  )
}

/** A goal or a task in the Work cell: its icon and name, narrowing to it. */
function WorkLink({
  icon: Icon,
  name,
  what,
  onClick,
  className,
}: {
  icon: LucideIcon
  name: string
  what: "goal" | "task"
  onClick: () => void
  className?: string
}) {
  return (
    <button
      type="button"
      title={`${what === "goal" ? "Goal" : "Task"}: ${name}`}
      aria-label={`Show the sessions of the ${what} ${name}`}
      onClick={onClick}
      className={cn(
        "flex min-w-0 items-center gap-1 rounded-sm text-left underline-offset-2 outline-none hover:text-foreground hover:underline focus-visible:ring-2 focus-visible:ring-ring",
        className,
      )}
    >
      <Icon aria-hidden className="size-3.5 shrink-0 text-muted-foreground" />
      <span className="min-w-0 truncate">{name}</span>
    </button>
  )
}

function Dash() {
  return <span>—</span>
}

/**
 * What the screen is narrowed to, and the way out of it.
 *
 * A goal or a task is a filter with no menu behind it — there is no list of
 * every goal worth putting in a dropdown, and a scope arrives as a link from
 * the work itself (`#/sessions?goal=<id>`) or as one deep link kept between
 * visits. So it shows as a chip: the thing's own name where the app knows it,
 * its short id where it does not, and one click to drop it.
 */
function ScopeChips({
  goal,
  goalHost,
  task,
  taskHost,
  onClear,
}: {
  goal: string | null
  goalHost: Host
  task: string | null
  taskHost: Host
  onClear: (param: FilterParam, value: string) => void
}) {
  const goals = useHostLists(goal === null ? [] : [goalHost], (host) => goalsQueryOptions(host))
  const scoped = useQuery({ ...taskQueryOptions(taskHost, task ?? ""), enabled: task !== null })

  if (!goal && !task) return null
  return (
    <div className="flex flex-wrap items-center gap-2">
      {goal ? (
        <ScopeChip
          what="Goal"
          name={goals.rows.find((one) => one.id === goal)?.title ?? shortId(goal)}
          onClear={() => onClear(GOAL_PARAM, ALL)}
        />
      ) : null}
      {task ? (
        <ScopeChip
          what="Task"
          name={scoped.data?.title ?? shortId(task)}
          onClear={() => onClear(TASK_PARAM, ALL)}
        />
      ) : null}
    </div>
  )
}

function ScopeChip({
  what,
  name,
  onClear,
}: {
  what: "Goal" | "Task"
  name: string
  onClear: () => void
}) {
  return (
    <Badge variant="outline" className="max-w-80 gap-1.5 pr-1 pl-2.5">
      <span className="text-muted-foreground">{what}</span>
      <span className="min-w-0 truncate" title={name}>
        {name}
      </span>
      <Button
        variant="ghost"
        size="icon"
        aria-label={`Show sessions for every ${what.toLowerCase()}`}
        onClick={onClear}
        className="size-6 rounded-full text-muted-foreground hover:text-foreground"
      >
        <XIcon className="size-4" />
      </Button>
    </Badge>
  )
}
