/**
 * The tasks board: one dense table of task rows under one line that names its
 * columns. Its `Group` control says how the rows stand: each subtask under its
 * parent (`subtasks.ts`), whose row has the chevron that folds them; in sections
 * by state; or as one flat list. Each form shows the same tasks (`boardTasks` in
 * `groups.ts`). With `Tree` on, a task stands under a task of its group that it
 * depends on (`task-tree.ts`). A review or babysit row stands under its original
 * task (`pairs.ts`), and folds with it; by state, only where the two are in one
 * section.
 *
 * The board is one grid and every line a subgrid of it (`board-columns.tsx`).
 * From the 33.9rem floor up the board never scrolls sideways: a narrow board hides
 * whole columns. Below the floor it scrolls sideways and cuts none.
 */

import { ChevronDownIcon, ChevronRightIcon } from "lucide-react"
import {
  type CSSProperties,
  type ReactNode,
  type RefObject,
  useCallback,
  useEffect,
  useMemo,
  useRef,
} from "react"

import {
  type Host,
  type HostRow,
  type HostView,
  latestActivity,
  type TaskRowDto,
  taskActivity,
} from "@/api"
import { HostListErrors, hostTitle, RefreshWarning } from "@/components/error-state"
import { HeaderToggle } from "@/components/header-toggle"
import { HostCoverage } from "@/components/host-coverage"
import { PageHeaderLead } from "@/components/page-header"
import { type PageHeaderFilter, PageHeaderFilters } from "@/components/page-header-filters"
import { SectionTitle } from "@/components/section-title"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { Skeleton } from "@/components/ui/skeleton"
import type { SessionAttention } from "@/features/sessions/session-display"
import { waitsForYou } from "@/features/tasks/approval"
import {
  BOARD_COLUMNS,
  BOARD_CONTAINER,
  BOARD_LINE,
  BoardHead,
  boardMarksWidth,
  boardTitleWidth,
  levelStart,
} from "@/features/tasks/board-columns"
import { MoreTasks } from "@/features/tasks/more-tasks"
import { countsWidth } from "@/features/tasks/pipeline"
import { useTaskLists } from "@/features/tasks/queries"
import {
  useDaemonIdentities,
  useRunHostResolver,
  withoutWorkerCopies,
} from "@/features/tasks/source-host"
import type { TrackStep } from "@/features/tasks/steps"
import { rowNamesHost, TaskRow } from "@/features/tasks/task-row"
import {
  LEVEL_REM,
  type PassingLines,
  TreeLines,
  type TreePlace,
} from "@/features/tasks/tree-lines"
import { cn } from "@/lib/format"
import {
  type AttentionItem,
  type BoardAttention,
  NO_BOARD_ATTENTION,
  taskAttentionReason,
  useBoardAttention,
} from "./attention"
import { AttentionBlock } from "./attention-block"
import { GROUP_BY, type GroupBy, useBoardGroup, useBoardTree } from "./board-prefs"
import { useCollapsedLanes } from "./collapsed-lanes"
import { isActiveFilter, NO_STATUS_FILTER, type StatusFilter } from "./filters"
import { boardTasks, flatOrder, type GroupOrder, orderGroups, stateSections } from "./groups"
import { originalsOf } from "./pairs"
import { subtaskTree } from "./subtasks"
import { taskTree } from "./task-tree"

/**
 * The board's own scrollport: sticky only works against the box that scrolls.
 * It fills {@link BOARD_FRAME}, which is what the edge fades are positioned
 * against — they have to sit outside the thing that scrolls under them. It
 * draws no frame: the rows sit on the screen itself, and the rounding is only
 * the shape of the keyboard's focus ring.
 *
 * `contain-paint` is what keeps that scrolling to *this* box. Without it the
 * rows hidden past the bottom edge still counted as overflow for the shell's
 * `<main>`, which scrolls the whole screen: measured in the Tauri window,
 * `main.scrollHeight` came back 4418px against a 712px port — with the board
 * itself correctly 249px tall — so the page scrolled behind a board that was
 * already scrolling, two vertical scrollbars, and the page header and the
 * attention strip slid away under the first one. Chromium counts it the same
 * way (4470 against 657), so this is not a WebKit workaround: it is the box
 * saying what it already means, that it draws nothing outside itself, which is
 * what stops the overflow reaching an ancestor scroller.
 *
 * It costs the board nothing: paint containment does not size anything, so
 * every height here is what it was, sticky still sticks to this scrollport,
 * and the focus ring below is this box's own rather than a descendant's — the
 * one thing containment would have clipped.
 */
const BOARD_BOX = "h-full rounded-lg contain-paint"

/**
 * The board's slot on the screen: the height it gets, and the fades' anchor.
 *
 * The height is flex's, from the fixed-height column in `tasks-page.tsx`,
 * and it lands the same in both engines — measured in the Tauri window, this
 * frame is what is left of `<main>` to the pixel. What differed there is only
 * what escapes the scrollport inside it; see {@link BOARD_BOX}.
 */
const BOARD_FRAME = "relative min-h-0 flex-1"

/** The list: the board's columns, a gap between groups, none inside one. */
const BOARD_LIST = cn(BOARD_COLUMNS, "min-w-[33.9rem] gap-y-1 px-3 pb-3")

/** A task row and the host it runs on, by the daemon id the listing sends with it. */
type BoardTask = HostRow<TaskRowDto & { executionHost: string }>

/**
 * The loaded tasks of the hosts the board reads: the newest page of each host,
 * and the older ones as the reader scrolls to the end. An active board reads the
 * live trees alone: a page of ended ones adds no row, and an old live task would
 * wait behind them.
 */
function useBoardTasks(hosts: readonly Host[], activeOnly: boolean) {
  const read = useTaskLists(hosts, activeOnly ? { live: true } : {})
  const runHostOf = useRunHostResolver()
  const rows = useMemo(
    () => read.rows.map((row) => ({ ...row, executionHost: runHostOf(row.host_daemon_id) })),
    [read.rows, runHostOf],
  )
  return { ...read, rows }
}

/** One task as the board draws it. */
interface BoardRow {
  /** Ids are only unique on the host that minted them. */
  key: string
  /** The host that lists the task, which its links carry. */
  host: Host
  /** The task, with `host` the one it runs on. */
  task: TaskRowDto
  /** The columns of its workflow. */
  steps: readonly TrackStep[]
  /** The keys of the tasks it depends on, which its own daemon lists. */
  dependsOn: string[]
  /** The key of the parent of a subtask, which its own daemon lists. */
  parentKey?: string
  /** The parent of a subtask, as a link: none where no host can open it. */
  parentId?: string
  /** The task that opened the request of this review or babysit. */
  original?: BoardRow
}

export function TaskBoard({
  hosts,
  selected,
  absent,
  statuses = NO_STATUS_FILTER,
  pending = false,
  query = "",
  showHost = false,
  empty,
  renderControls = (filters) => <PageHeaderFilters filters={filters} />,
}: {
  /** The hosts the board reads. */
  hosts: readonly Host[]
  /**
   * The hosts whose tasks the board shows, by where each task runs: a daemon
   * also lists the tasks it runs elsewhere. Every task, when not given.
   */
  selected?: ReadonlySet<Host>
  /** The listed hosts that the board does not read, where it says so. */
  absent?: readonly HostView[]
  /** The statuses the board is narrowed to; empty is every task. */
  statuses?: StatusFilter
  /** The hosts to read are not known yet. */
  pending?: boolean
  /** The title search. */
  query?: string
  /** Name each task row's host: the board shows more than one. */
  showHost?: boolean
  /** Drawn in place of the list once the board has read that there is no task. */
  empty?: ReactNode
  /** Join the board controls with the screen search in one filter strip. */
  renderControls?: (filters: readonly PageHeaderFilter[]) => ReactNode
}) {
  const activeOnly = isActiveFilter(statuses)
  const tasks = useBoardTasks(hosts, activeOnly)
  const onHost = useCallback(
    (task: BoardTask) => !selected || selected.has(task.executionHost),
    [selected],
  )
  // A far task is listed by its source and by its worker: the board shows the
  // source's copy alone, so this cut comes before every other one.
  const daemonIds = useDaemonIdentities(true)
  const identitiesLoading = daemonIds.isPending
  const identitiesPending = identitiesLoading && tasks.rows.some((row) => !!row.execution_context)
  const listed = useMemo(
    () =>
      withoutWorkerCopies(
        tasks.rows.filter((row) => !row.execution_context || !identitiesLoading),
        daemonIds,
      ),
    [tasks.rows, daemonIds, identitiesLoading],
  )
  const settled = tasks.isSettled && !pending && !identitiesPending
  // The live tasks alone cannot say that there is no task at all, so an active
  // board with none asks for the newest ones of every status.
  const noneLive = activeOnly && settled && !tasks.hasNextPage && !listed.some(onHost)
  const ended = useBoardTasks(noneLive ? hosts : NO_HOSTS, false)
  const noTask =
    !listed.some(onHost) && !tasks.hasNextPage && !ended.rows.some(onHost) && !ended.hasNextPage
  const attentionByHost = useBoardAttention(hosts)
  const attention = (host: Host) => attentionByHost.get(host) ?? NO_BOARD_ATTENTION
  // Some host gave no task at all: more than its older pages are missing.
  const unreadHost = tasks.pending.length > 0 || tasks.errors.some((one) => !one.cached)
  const { isCollapsed, setCollapsed } = useCollapsedLanes()
  const { groupBy, setGroupBy } = useBoardGroup()
  const { tree, setTree } = useBoardTree()
  // The title of every loaded task, a hidden one too, for the dependency marks
  // and the links to a parent.
  const titles = useMemo(
    () => new Map(tasks.rows.map((row) => [rowKey(row.host, row.id), row.title])),
    [tasks.rows],
  )
  // A fold of a section swaps its rows, so the fold button that was activated
  // may mount again: it takes the keyboard back.
  const refocus = useRef<string | null>(null)
  // The tasks the board shows, in every form of the list: those of a folded
  // parent too.
  const { shown, groups, subtasks, pairs } = useMemo(() => {
    const rows = boardTasks(listed, { statuses, onHost, query }).map((row) =>
      boardRow(row, daemonIds),
    )
    const originals = originalsOf(rows)
    const shown = rows.map((row) => ({ ...row, original: originals.get(row.key) }))
    const subtasks = subtaskTree(shown)
    // A subtask stands below its parent and a review or babysit below its
    // original task, so neither is a group of its own.
    const pairs = new Map<string, BoardRow[]>()
    for (const row of shown) {
      if (!row.original || subtasks.nested.has(row.key)) continue
      pairs.set(row.original.key, [...(pairs.get(row.original.key) ?? []), row])
    }
    const groups = shown.filter((row) => !row.original && !subtasks.nested.has(row.key))
    const below = { subtasks: subtasks.below, pairs }
    return {
      shown,
      // Active work first: what is asking for a person, then what is still
      // running, then what is done with.
      groups: orderGroups(groups, (row) => groupOrder(row, groupRows(row, below), attentionByHost)),
      subtasks,
      pairs,
    }
  }, [listed, statuses, onHost, query, daemonIds, attentionByHost])
  const total = shown.length
  // The Workflow column is as wide as the widest marks of any workflow it
  // shows, with the widest counts of subtasks beside them.
  const marksWidth = boardMarksWidth(
    shown.map((row) => row.steps.length),
    shown.some((row) => !!row.task.operation),
    shown.reduce((widest, row) => Math.max(widest, countsWidth(row.task)), 0),
  )
  const namesHost = shown.some((row) => rowNamesHost(row.task, showHost))
  const rowProps: RowProps = {
    attentionOf: attention,
    titles,
    tree,
    showHost,
    activeOnly,
    folds: { isCollapsed, setCollapsed, refocus },
  }

  /** The rows with what the forms with no parent rows sort them by. */
  const sortable = () =>
    shown.map((row) => ({
      ...row,
      flagged: attention(row.host).byTask.has(row.task.id),
      activity: taskActivity(row.task),
    }))

  // A host that answered before keeps its rows under a warning that they may be
  // outdated. One that never did has the load error.
  const outdated = tasks.errors.filter((one) => one.cached)
  const unread = tasks.errors.filter((one) => !one.cached)
  const warnings = (
    <>
      {absent ? (
        <HostCoverage absent={absent} loading={tasks.pending} hostCount={hosts.length} />
      ) : null}
      {outdated.map(({ host, error }) => (
        <RefreshWarning
          key={host}
          what={hostTitle("tasks", host, hosts.length)}
          error={error}
          onRetry={tasks.refetch}
          className="shrink-0"
        />
      ))}
      {unread.length > 0 ? (
        <div className="flex shrink-0 flex-col gap-4">
          <HostListErrors
            what="tasks"
            errors={unread}
            hostCount={hosts.length}
            hasRows={tasks.rows.length > 0}
            onRetry={tasks.refetch}
          />
        </div>
      ) : null}
    </>
  )

  const controls = renderControls([
    {
      id: "group",
      active: groupBy !== "parent",
      control: <GroupControl value={groupBy} onChange={setGroupBy} />,
    },
    {
      id: "tree",
      active: tree,
      control: <HeaderToggle label="Tree" pressed={tree} onChange={setTree} />,
    },
  ])

  // The empty state says that there is no task: it waits for the task reads, and
  // a failed one keeps its warning and its Retry instead.
  if (noTask && empty) {
    return (
      <>
        {controls}
        {warnings}
        {tasks.errors.length > 0 ? null : settled && (!noneLive || ended.isSettled) ? (
          empty
        ) : (
          <BoardSkeleton />
        )}
      </>
    )
  }

  return (
    <>
      {controls}
      <PageHeaderLead>
        {/* The count is a badge to the eye and "Tasks (N)" to a screen reader. */}
        <SectionTitle level="h2" className="flex items-center gap-1.5">
          <span className="@max-[72rem]/header:sr-only">Tasks</span>{" "}
          <span className="sr-only">(</span>
          <Badge variant="secondary" className="tabular-nums" title="Tasks on the board">
            {pending || tasks.pending.length > 0 || identitiesPending ? (
              <Skeleton aria-label="Loading task count" className="h-4 w-6" />
            ) : tasks.hasNextPage ? (
              `${total} loaded`
            ) : (
              total
            )}
          </Badge>
          <span className="sr-only">)</span>
        </SectionTitle>
      </PageHeaderLead>
      {/* Outside the frame: the board fills the frame's whole height, so a
          warning inside it would push the board past the frame's bottom edge. */}
      {warnings}
      <div className={BOARD_FRAME}>
        {/* A named region the keyboard can put focus into: a scrollport nothing
          can focus only scrolls under a pointer. It is also the container whose
          width decides which columns the rows show. */}
        <section
          aria-label="Tasks board"
          // biome-ignore lint/a11y/noNoninteractiveTabindex: a scroll container has to take focus to be scrollable by keyboard
          tabIndex={0}
          className={cn(
            BOARD_BOX,
            BOARD_CONTAINER,
            // The keyboard brings no row to a stop under the sticky column names.
            "scroll-pt-7 overflow-x-auto overflow-y-auto focus-visible:ring-[3px] focus-visible:ring-ring/50 focus-visible:outline-none",
          )}
        >
          <div
            className={BOARD_LIST}
            style={
              {
                // Only the list by parent indents a subtask under its parent.
                "--board-title": `${boardTitleWidth(tree, groupBy === "parent" ? subtasks.depth : 0)}rem`,
                "--board-marks": `${marksWidth}rem`,
              } as CSSProperties
            }
          >
            <BoardHead parent={groupBy !== "parent"} host={namesHost} />
            {total === 0 ? (
              unreadHost || settled ? (
                <Placeholder
                  text={
                    unreadHost || (tasks.rows.length === 0 && tasks.hasNextPage)
                      ? "Tasks are not loaded"
                      : query.trim()
                        ? "No task matches this search. Clear it to see more."
                        : `No ${activeOnly ? "active " : ""}tasks${tasks.hasNextPage ? " loaded" : ""}`
                  }
                />
              ) : null
            ) : groupBy === "parent" ? (
              groups.map((row) => (
                // Keep the row mounted when attention blocks appear or disappear.
                <div key={row.key} className={BOARD_LINE}>
                  <BoardRows
                    rows={[row, ...(pairs.get(row.key) ?? [])]}
                    subtasks={subtasks.below}
                    pairs={pairs}
                    {...rowProps}
                  />
                </div>
              ))
            ) : groupBy === "none" ? (
              // biome-ignore lint/a11y/useSemanticElements: this group is not a form control
              <div role="group" aria-label="All tasks" className={BOARD_LINE}>
                <BoardRows rows={flatOrder(sortable())} namesParent {...rowProps} />
              </div>
            ) : (
              stateSections(sortable()).map(({ section, tasks: rows }) => {
                const lane = `state:${section.id}`
                const collapsed = isCollapsed(lane, section.foldedAtFirst)
                return (
                  // biome-ignore lint/a11y/useSemanticElements: this group is not a form control
                  <div
                    key={section.id}
                    role="group"
                    aria-label={`${section.title}: Tasks`}
                    className={BOARD_LINE}
                  >
                    <div
                      data-section-line
                      className="col-span-full flex h-7 items-center gap-2 text-xs"
                    >
                      <FoldToggle
                        lane={lane}
                        title={section.title}
                        collapsed={collapsed}
                        refocus={refocus}
                        onToggle={() => setCollapsed(lane, !collapsed)}
                      />
                      <span className="text-sm font-medium">{section.title}</span>
                      <span className="text-muted-foreground tabular-nums">
                        {tasks.hasNextPage ? `${rows.length} loaded` : rows.length}
                      </span>
                    </div>
                    {collapsed ? null : <BoardRows rows={rows} inset namesParent {...rowProps} />}
                  </div>
                )
              })
            )}
            {pending || tasks.pending.length > 0 || identitiesPending ? (
              <div role="status" aria-label="Loading tasks">
                <BoardSkeleton />
              </div>
            ) : null}
            {/* A press that waits for a read belongs to the list of its view. */}
            <MoreTasks key={activeOnly ? "live" : "all"} lists={tasks} />
          </div>
        </section>
      </div>
    </>
  )
}

/** How the list is grouped, in the screen header. */
function GroupControl({ value, onChange }: { value: GroupBy; onChange: (next: GroupBy) => void }) {
  return (
    <Select
      items={GROUP_BY}
      value={value}
      onValueChange={(next) => {
        if (next) onChange(next)
      }}
    >
      <SelectTrigger aria-label="Group">
        <SelectValue />
      </SelectTrigger>
      <SelectContent align="end">
        {GROUP_BY.map((form) => (
          <SelectItem key={form.value} value={form.value}>
            {form.label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  )
}

/** What every row of the board takes, whatever group it stands in. */
interface RowProps {
  attentionOf: (host: Host) => BoardAttention
  /** The title of each loaded task, by its key. */
  titles: ReadonlyMap<string, string>
  /** A task stands under a task of its group that it depends on. */
  tree: boolean
  showHost: boolean
  activeOnly: boolean
  /** The folds that the board keeps, of which those of the parents are. */
  folds: {
    isCollapsed: (lane: string, byDefault: boolean) => boolean
    setCollapsed: (lane: string, collapsed: boolean) => void
    refocus: RefObject<string | null>
  }
}

/** No host: what a read that the board does not need asks. */
const NO_HOSTS: readonly Host[] = []

/** The shown subtasks of each parent, by its key, oldest first. */
type Subtasks = ReadonlyMap<string, readonly BoardRow[]>

/** The rows below one row: its subtasks, and the reviews and babysits of its request. */
interface Below {
  subtasks?: Subtasks
  pairs?: Subtasks
}

/** What the rows of one list take beside the board's own {@link RowProps}. */
interface ListProps extends RowProps, Below {
  /** The group has a line of its own over its rows. */
  inset?: boolean
  /** No row stands under its parent, so each names it in a column. */
  namesParent?: boolean
  /** How many levels the rows stand below the row of no shown parent. */
  depth?: number
  /** The lines of the rows that they stand below, which go on past them. */
  passing?: readonly PassingLines[]
}

/** The rows of one list, each with its attention blocks and its subtasks below it. */
function BoardRows({ rows: all, ...list }: ListProps & { rows: readonly BoardRow[] }) {
  const { tree, folds, subtasks, inset = false, depth = 0, passing = [] } = list
  const keys = new Set(all.map((row) => row.key))
  const nested = (row: BoardRow) => !!row.original && keys.has(row.original.key)
  const folded = (row: BoardRow) =>
    !!subtasks?.has(row.key) && folds.isCollapsed(laneOf(row.task), foldedAtFirst(row.task))
  // A review or babysit folds with the subtasks of its original task.
  const rows = all.filter((row) => !(row.original && nested(row) && folded(row.original)))
  // The chevron of one parent moves the icon of each row of the list, so the
  // icons stay in one column. Each row below a parent keeps that room, so a
  // subtask stands one level after the icon of its parent.
  const gutter = depth > 0 || rows.some((row) => subtasks?.has(row.key))
  const start = levelStart(inset, gutter, depth)
  // Without the tree no task stands under a dependency; a review or babysit
  // stands under its original task either way.
  const placed = taskTree(
    rows.map((row) => ({
      ...row,
      dependsOn: tree ? row.dependsOn : [],
      pairedWith:
        row.original && row.task.operation
          ? { key: row.original.key, operation: row.task.operation }
          : undefined,
    })),
  )
  const lines = placed.map(({ row, parent, place: at }) => {
    // With the tree off, only a row with a line of its own has a place.
    const place = tree || at.level > 0 || at.stem ? at : undefined
    return {
      row,
      place,
      // What stands between this row and the next one keeps the lines that go on.
      going: place ? [...passing, { place, start, depth }] : passing,
      under: nested(row) ? undefined : parent?.task,
      apart: !!row.original && !nested(row),
    }
  })
  /** The reviews and babysits of the row at `index`, which stand directly under it. */
  const pairsAt = (index: number) => {
    const end = lines.findIndex(
      ({ row }, at) => at > index && row.original?.key !== lines[index]?.row.key,
    )
    return lines.slice(index + 1, end < 0 ? undefined : end)
  }
  return lines.map((line, index) => {
    const { row } = line
    if (row.original && nested(row) && subtasks?.has(row.original.key)) return null
    const below = subtasks?.get(row.key)
    if (!below) return <OneRow key={row.key} line={line} gutter={gutter} {...list} />
    // The subtasks of a parent stand below its reviews and babysits.
    const pairs = pairsAt(index)
    const collapsed = folded(row)
    return (
      // biome-ignore lint/a11y/useSemanticElements: this group is not a form control
      <div
        key={row.key}
        role="group"
        aria-label={`${row.task.title}: Subtasks`}
        className={BOARD_LINE}
      >
        <OneRow line={line} gutter={gutter} below={below} collapsed={collapsed} {...list} />
        {pairs.map((pair) => (
          <OneRow key={pair.row.key} line={pair} gutter={gutter} {...list} />
        ))}
        {collapsed ? null : (
          <BoardRows
            {...list}
            rows={below.flatMap((subtask) => [subtask, ...(list.pairs?.get(subtask.key) ?? [])])}
            depth={depth + 1}
            passing={(pairs.at(-1) ?? line).going}
          />
        )}
      </div>
    )
  })
}

/** Finished and cancelled parents open folded unless the user chose otherwise. */
function foldedAtFirst(task: TaskRowDto): boolean {
  return task.status === "finished" || task.status === "cancelled"
}

/** What the fold of the subtasks of a parent is kept under (`collapsed-lanes.ts`). */
function laneOf(task: TaskRowDto): string {
  return `task:${task.id}`
}

/** One row of a list, with the lines that reach it and go on past it. */
interface RowLine {
  row: BoardRow
  /** Where the row stands in the tree of its list. */
  place?: TreePlace
  /** The lines that go on past what stands below the row. */
  going: readonly PassingLines[]
  /** The dependency that the row stands under. */
  under?: TaskRowDto
  /** The row does not stand under its original task. */
  apart: boolean
}

/** One row with its attention blocks below it. The row of a parent has the chevron that folds it. */
function OneRow({
  line,
  gutter,
  below,
  collapsed = false,
  inset = false,
  namesParent = false,
  depth = 0,
  passing,
  subtasks,
  attentionOf,
  titles,
  showHost,
  activeOnly,
  folds,
}: ListProps & {
  line: RowLine
  /** The row keeps the room of a chevron. */
  gutter: boolean
  /** The subtasks of a parent. */
  below?: readonly BoardRow[]
  collapsed?: boolean
}) {
  const { row, place, going, under, apart } = line
  const { host, task, steps, original, parentId } = row
  const own = attentionOf(host)
  const lane = laneOf(task)
  /** The badge of the first subtask that asks for a person, which a fold hides. */
  const flagBelow = (rows: readonly BoardRow[] | undefined): SessionAttention | undefined => {
    for (const { key, host, task } of rows ?? []) {
      const flag = attentionOf(host).byTask.get(task.id) ?? flagBelow(subtasks?.get(key))
      if (flag) return flag
    }
    return undefined
  }
  return (
    <>
      <TaskRow
        host={host}
        task={task}
        steps={steps}
        attention={own.byTask.get(task.id) ?? (collapsed ? flagBelow(below) : undefined)}
        // Only a subtask that stands under no row of its parent links to it.
        parent={
          parentId && depth === 0
            ? { id: parentId, title: titles.get(rowKey(host, parentId)) }
            : undefined
        }
        namesParent={namesParent}
        inset={inset}
        place={place}
        under={under?.title}
        dependencies={(task.depends_on ?? [])
          .filter((id) => id !== under?.id)
          .map((id) => ({ id, title: titles.get(rowKey(host, id)) }))}
        original={
          original && { host: original.host, id: original.task.id, title: original.task.title }
        }
        apart={apart}
        depth={depth}
        gutter={gutter}
        fold={
          below && (
            <FoldToggle
              lane={lane}
              title={task.title}
              collapsed={collapsed}
              refocus={folds.refocus}
              onToggle={() => folds.setCollapsed(lane, !collapsed)}
              className="size-5"
            />
          )
        }
        passing={passing}
        showHost={showHost}
        activeOnly={activeOnly}
      />
      <AttentionBlocks items={own.blocksByTask.get(task.id)} lines={going} />
    </>
  )
}

/** One muted line in place of the rows of a group that has none to show. */
function Placeholder({ text }: { text: string }) {
  return (
    <p
      data-board-placeholder
      className="col-span-full flex h-7 min-w-0 items-center pl-7 text-xs text-muted-foreground"
    >
      <span className="min-w-0 truncate">{text}</span>
    </p>
  )
}

/**
 * The items that name one task, each a block over the board's whole width,
 * directly below its row. `min-w-0` and the block's own wrapping
 * keep a long summary from widening the board past its floor.
 */
function AttentionBlocks({
  items,
  lines,
}: {
  items: readonly AttentionItem[] | undefined
  /** The lines of the tree that go on past the blocks. */
  lines: readonly PassingLines[]
}) {
  if (!items || items.length === 0) return null
  const drawn = lines.filter(({ place }) => place.stem || place.level > 0)
  const last = drawn.at(-1)
  return (
    <div
      data-attention-blocks
      className="relative col-span-full min-w-0"
      // The blocks stand at the right of every line that passes them.
      style={
        last && {
          paddingLeft: `${last.start + (last.place.level + (last.place.stem ? 1 : 0)) * LEVEL_REM}rem`,
        }
      }
    >
      {drawn.map(({ depth, ...one }) => (
        <TreeLines key={depth} {...one} passing />
      ))}
      <ul className="min-w-0 border-l-2 border-status-warn pl-3">
        {items.map((item) => (
          <AttentionBlock key={`${item.host}\n${item.id}`} item={item} expanded />
        ))}
      </ul>
    </div>
  )
}

/** The chevron of a parent or of a section line. */
function FoldToggle({
  lane,
  title,
  collapsed,
  refocus,
  onToggle,
  className,
}: {
  /** What the fold is kept under (`collapsed-lanes.ts`). */
  lane: string
  title: string
  collapsed: boolean
  refocus: RefObject<string | null>
  onToggle: () => void
  className?: string
}) {
  const button = useRef<HTMLButtonElement>(null)
  // Runs after each render: the button of the other state is the one mounted now.
  useEffect(() => {
    if (refocus.current !== lane) return
    refocus.current = null
    button.current?.focus()
  })
  return (
    <Button
      ref={button}
      variant="ghost"
      size="icon-xs"
      aria-expanded={!collapsed}
      aria-label={`${collapsed ? "Expand" : "Collapse"} ${title}`}
      className={className}
      onClick={() => {
        refocus.current = lane
        onToggle()
      }}
    >
      {collapsed ? <ChevronRightIcon /> : <ChevronDownIcon />}
    </Button>
  )
}

/** The loading board follows the shape of its rows. */
function BoardSkeleton() {
  return (
    <div className={BOARD_FRAME} aria-hidden>
      <div className={cn(BOARD_BOX, "overflow-hidden")}>
        <div className="px-4 py-2">
          <Skeleton className="h-3 w-20" />
        </div>
        {[0, 1, 2].map((group) => (
          <div key={group} className="flex flex-col gap-1 px-3 pb-2">
            <Skeleton className="h-6 w-1/2" />
            <Skeleton className="h-7 w-full" />
            <Skeleton className="h-7 w-full" />
          </div>
        ))}
      </div>
    </div>
  )
}

/** Every row of the group of `row`: itself, its reviews and babysits, and each subtask with its own. */
function groupRows(row: BoardRow, below: Below): BoardRow[] {
  const under = (map: Subtasks | undefined) =>
    (map?.get(row.key) ?? []).flatMap((one) => groupRows(one, below))
  return [row, ...under(below.pairs), ...under(below.subtasks)]
}

/**
 * Where the group of `top` sorts. It asks for a person when an agent of one of
 * its tasks is blocked, or when one of them waits for its approval or failed —
 * the same rule the attention strip lists a task by, so a row and the strip
 * above it never disagree about what is stuck.
 */
function groupOrder(
  top: BoardRow,
  rows: readonly BoardRow[],
  attention: ReadonlyMap<Host, BoardAttention>,
): GroupOrder {
  return {
    // A review or babysit may be listed by another host than its group's.
    needsAttention: rows.some(
      ({ host, task }) =>
        attention.get(host)?.byTask.has(task.id) ||
        waitsForYou(task) ||
        taskAttentionReason(task) !== null,
    ),
    terminal: foldedAtFirst(top.task),
    updatedAt: rows.reduce(
      (newest, { task }) => latestActivity(newest, task.updated_at) ?? newest,
      top.task.updated_at,
    ),
    id: top.task.id,
  }
}

/** A row's own key: ids are only unique on the host that minted them. */
function rowKey(host: Host, id: string): string {
  return `${host}\n${id}`
}

/** A listed task as a row of the board. */
function boardRow(row: BoardTask, daemonIds: ReadonlyMap<Host, string | undefined>): BoardRow {
  const owner = row.execution_context?.execution_owner
  // A worker does not have the parent of a far subtask, so no link opens it there.
  const onWorker = owner !== undefined && daemonIds.get(row.host) === owner
  return {
    key: rowKey(row.host, row.id),
    host: row.host,
    task: { ...row, host: row.executionHost },
    steps: row.steps ?? [],
    dependsOn: (row.depends_on ?? []).map((id) => rowKey(row.host, id)),
    parentKey: row.parent_id ? rowKey(row.host, row.parent_id) : undefined,
    parentId: onWorker ? undefined : (row.parent_id ?? undefined),
  }
}
