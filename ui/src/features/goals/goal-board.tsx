/**
 * The goals board: one dense table of task rows under one line that names its
 * columns. Its `Group` control says how the rows stand: the rows of one goal
 * adjacent under the goal's own line, where a task with no goal is a group of
 * one row, but for a review or babysit; in sections by state; or as one flat
 * list. Each form shows the same tasks. With `Tree` on, a task stands under a
 * task of its group that it depends on (`task-tree.ts`). A review or babysit
 * row stands under its original task (`pairs.ts`), in the group of that task;
 * by state, only where the two are in one section. By goal, a subtask stands
 * under its parent (`subtasks.ts`), whose row has the chevron that folds its
 * subtasks; in the other forms each subtask is a row of the list.
 *
 * A goal's facts are in its line, shown at rest, with no background, border
 * or frame. A folded goal is the line with its summary, and a goal with no
 * shown task the line and one muted line that says why.
 *
 * The board is one grid and every line a subgrid of it (`board-columns.tsx`),
 * so the goal's token figure sits in the token column over its rows' figures.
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
import { Link } from "react-router-dom"

import {
  type GoalDto,
  type Host,
  type HostRow,
  hasEnded,
  type TaskRowDto,
  taskActivity,
} from "@/api"
import { RefreshWarning } from "@/components/error-state"
import { HeaderToggle } from "@/components/header-toggle"
import { HostName } from "@/components/host-label"
import { PageHeaderLead } from "@/components/page-header"
import { type PageHeaderFilter, PageHeaderFilters } from "@/components/page-header-filters"
import { SectionTitle } from "@/components/section-title"
import { StatusIcon } from "@/components/status-icon"
import { CostTotal, goalUsageRows, TokenFigure } from "@/components/token-figure"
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
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { type SessionAttention, SessionAttentionBadge } from "@/features/sessions/session-display"
import { waitsForYou } from "@/features/tasks/approval"
import {
  BOARD_COLUMNS,
  BOARD_CONTAINER,
  BOARD_FIGURE,
  BOARD_LINE,
  BoardHead,
  boardMarksWidth,
  boardTitleWidth,
  COLUMN,
  rowStart,
} from "@/features/tasks/board-columns"
import { MoreTasks } from "@/features/tasks/more-tasks"
import { countsWidth } from "@/features/tasks/pipeline"
import { useTaskLists } from "@/features/tasks/queries"
import {
  useDaemonIdentities,
  useRunHostResolver,
  withoutWorkerCopies,
} from "@/features/tasks/source-host"
import { stepTitle, type TrackStep } from "@/features/tasks/steps"
import { rowNamesHost, TaskRow } from "@/features/tasks/task-row"
import { LEVEL_REM, TreeLines, type TreePlace } from "@/features/tasks/tree-lines"
import { cn, formatAbsolute, plural } from "@/lib/format"
import { paths } from "@/routes/paths"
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
import {
  flatOrder,
  type GroupOrder,
  goalCounts,
  goallessTasks,
  goalSummary,
  orderGroups,
  stateSections,
} from "./groups"
import { originalsOf } from "./pairs"
import { GOAL_STATUS_META, isTerminalGoalStatus } from "./status"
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
 * The height is flex's, from the fixed-height column in `goals-list-page.tsx`,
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
 * The loaded tasks of the hosts the board reads, goal-less ones too: the newest
 * page of each host, and the older ones as the reader scrolls to the end. An
 * active board reads no task it hides for its ended goal: a page of those adds
 * no row, and an old task of a live goal would wait behind them.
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

/** Whether the board shows a goal's task: `Active` hides the ended and the failed ones. */
function isShown(task: TaskRowDto, activeOnly: boolean): boolean {
  return !activeOnly || !hasEnded(task.status)
}

/** One task as the board draws it. */
interface BoardRow {
  /** Ids are only unique on the host that minted them. */
  key: string
  /** The host that lists the task, which its links carry. */
  host: Host
  /** The task, with `host` the one it runs on. */
  task: TaskRowDto
  /** The columns of its goal's workflow, or of its own. */
  steps: readonly TrackStep[]
  goal?: HostRow<GoalDto>
  /** The keys of the tasks it depends on, which its own daemon lists. */
  dependsOn: string[]
  /** The key of the parent of a subtask, which its own daemon lists. */
  parentKey?: string
  /** The task that opened the request of this review or babysit. */
  original?: BoardRow
}

/**
 * One group of the list by goal: a goal with its tasks, or one task with no
 * goal. `paired` are the reviews and babysits of those tasks, which no count of
 * the group's own tasks takes in.
 */
type BoardGroup = { key: string; paired: BoardRow[] } & (
  | { kind: "goal"; goal: HostRow<GoalDto>; rows: BoardRow[] }
  | { kind: "task"; row: BoardRow }
)

export function GoalBoard({
  hosts,
  selected,
  goals: allGoals,
  pending = false,
  activeOnly = false,
  query = "",
  showHost = false,
  empty,
  renderControls = (filters) => <PageHeaderFilters filters={filters} />,
}: {
  /** The hosts the board reads; each goal's tasks are read on its own host. */
  hosts: readonly Host[]
  /**
   * The hosts whose tasks the board shows, by where each task runs: a goal's
   * daemon lists the tasks it runs elsewhere. Every task, when not given.
   */
  selected?: ReadonlySet<Host>
  goals: HostRow<GoalDto>[]
  pending?: boolean
  activeOnly?: boolean
  /** The title search, which narrows the tasks with no goal too. */
  query?: string
  /** Name each task row's host: the board shows more than one. */
  showHost?: boolean
  /** Drawn in place of the list once the board has read that it has nothing. */
  empty?: ReactNode
  /** Join the board controls with the screen search in one filter strip. */
  renderControls?: (filters: readonly PageHeaderFilter[]) => ReactNode
}) {
  const tasks = useBoardTasks(hosts, activeOnly)
  // The rows that run on a selected host, by `host_daemon_id`; a worker copy
  // is left out by its source copy, so that cut comes first.
  const runsOnSelected = useCallback(
    (task: BoardTask) => !selected || selected.has(task.executionHost),
    [selected],
  )
  const byGoal = useMemo(
    () => groupByGoal(tasks.rows.filter(runsOnSelected), allGoals),
    [tasks.rows, runsOnSelected, allGoals],
  )
  // A goal is shown where it lives on a selected host, and where a task of it
  // runs on one.
  const goals = useMemo(
    () =>
      allGoals.filter(
        (goal) => !selected || selected.has(goal.host) || byGoal.has(rowKey(goal.host, goal.id)),
      ),
    [allGoals, byGoal, selected],
  )
  // Which rows and goals are asking for a person.
  const attentionByHost = useBoardAttention(hosts)
  const attention = (host: Host) => attentionByHost.get(host) ?? NO_BOARD_ATTENTION
  // The hosts whose tasks are not all on screen: failed with no last read, not
  // answered yet, or with pages left. Their goals are not empty, only unread.
  const unread = useMemo(
    () =>
      new Set<Host>([
        ...tasks.errors.filter((one) => !one.cached).map((one) => one.host),
        ...tasks.pending,
        ...tasks.partial,
      ]),
    [tasks.errors, tasks.pending, tasks.partial],
  )
  // Some host gave no task at all: more than its older pages are missing.
  const unreadHost = [...unread].some((host) => !tasks.partial.includes(host))
  const { isCollapsed, setCollapsed } = useCollapsedLanes()
  const { groupBy, setGroupBy } = useBoardGroup()
  const { tree, setTree } = useBoardTree()
  // The title of every loaded task, a hidden one too, for the dependency marks.
  const titles = useMemo(
    () => new Map(tasks.rows.map((row) => [rowKey(row.host, row.id), row.title])),
    [tasks.rows],
  )
  // Folding swaps the goal's rows for its summary, so the fold button is mounted
  // again: the goal it was on takes the keyboard back.
  const refocus = useRef<string | null>(null)
  const visible = (task: TaskRowDto) => isShown(task, activeOnly)
  // A far task with no goal is listed by its source and by its worker, both
  // with no goal: the board shows the source's copy alone.
  const daemonIds = useDaemonIdentities(true)
  const identitiesLoading = daemonIds.isPending
  const identitiesPending = identitiesLoading && tasks.rows.some((row) => !!row.execution_context)
  const noGoal = useMemo(
    () =>
      goallessTasks(
        withoutWorkerCopies(
          tasks.rows.filter((row) => !row.execution_context || !identitiesLoading),
          daemonIds,
        ).filter(runsOnSelected),
        activeOnly,
        query,
      ).map((row) => boardRow(row)),
    [tasks.rows, daemonIds, identitiesLoading, runsOnSelected, activeOnly, query],
  )
  // The tasks the board shows, in every form of the list: those of a folded
  // goal and of a folded parent too. A review or babysit has no goal, and takes
  // its original task here.
  const { shown, groups, subtasks } = useMemo(() => {
    const goalTasks = goals.flatMap((goal) =>
      (byGoal.get(rowKey(goal.host, goal.id)) ?? []).filter((row) => isShown(row.task, activeOnly)),
    )
    const originals = originalsOf([...goalTasks, ...noGoal])
    const goalless = noGoal.map((row) => ({ ...row, original: originals.get(row.key) }))
    // A subtask stands below its parent where the board shows that one: it is
    // no group of its own, and no review or babysit stands under it.
    const subtasks = subtaskTree([...goalTasks, ...goalless])
    const apart = goalless.filter((row) => !subtasks.nested.has(row.key))
    const pairedWith = (rows: readonly BoardRow[]) => {
      const keys = new Set(rows.map((row) => row.key))
      return apart.filter((row) => row.original && keys.has(row.original.key))
    }
    // Active work first: what is asking for a person, then what is still
    // running, then what is done with — goals and goal-less tasks by one rule.
    const all: BoardGroup[] = [
      ...goals.map((goal): BoardGroup => {
        const key = rowKey(goal.host, goal.id)
        const rows = byGoal.get(key) ?? []
        return { kind: "goal", key, goal, rows, paired: pairedWith(rows) }
      }),
      ...apart
        .filter((row) => !row.original || subtasks.nested.has(row.original.key))
        .map((row): BoardGroup => ({ kind: "task", key: row.key, row, paired: pairedWith([row]) })),
    ]
    return {
      shown: [...goalTasks, ...goalless],
      groups: orderGroups(all, (group) => groupOrder(group, attentionByHost)),
      subtasks,
    }
  }, [goals, byGoal, noGoal, activeOnly, attentionByHost])
  const total = shown.length
  // The Workflow column is as wide as the widest marks of any workflow it
  // shows, with the widest counts of subtasks beside them.
  const marksWidth = boardMarksWidth(
    [...goals.map((goal) => goal.steps.length), ...noGoal.map((row) => row.steps.length)],
    noGoal.some((row) => !!row.task.operation),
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

  /** The rows with what the forms without a goal line sort them by. */
  const sortable = () =>
    shown.map((row) => {
      const own = attention(row.host)
      return {
        ...row,
        flagged: own.byTask.has(row.task.id),
        activity: taskActivity(row.task),
      }
    })

  const warnings = (
    <>
      {tasks.errors.map(({ host, error, cached }) => (
        <RefreshWarning
          key={host}
          what={
            <>
              tasks on <HostName host={host} />
            </>
          }
          cached={cached}
          error={error}
          onRetry={tasks.refetch}
          className="shrink-0"
        />
      ))}
    </>
  )

  const controls = renderControls([
    {
      id: "group",
      active: groupBy !== "goal",
      control: <GroupControl value={groupBy} onChange={setGroupBy} />,
    },
    {
      id: "tree",
      active: tree,
      control: <HeaderToggle label="Tree" pressed={tree} onChange={setTree} />,
    },
  ])

  // The empty state says the board read nothing: it waits for the task reads, and
  // a failed one keeps its warning and its Retry instead.
  if (groups.length === 0 && empty && !tasks.hasNextPage) {
    return (
      <>
        {controls}
        {tasks.errors.length > 0 ? (
          warnings
        ) : tasks.isSettled && !pending && !identitiesPending ? (
          empty
        ) : (
          <BoardSkeleton />
        )}
      </>
    )
  }

  // A host whose tasks failed or are still loading keeps its goals and says
  // they are not loaded; a failure has a warning of its own, also when every
  // host failed.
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
          aria-label="Goals board"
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
                // Only the list by goal indents a subtask under its parent.
                "--board-title": `${boardTitleWidth(tree, groupBy === "goal" ? subtasks.depth : 0)}rem`,
                "--board-marks": `${marksWidth}rem`,
              } as CSSProperties
            }
          >
            <BoardHead goal={groupBy !== "goal"} host={namesHost} />
            {groupBy === "goal" ? (
              groups.map((group) => {
                // Keep the row mounted when attention blocks appear or disappear.
                if (group.kind === "task")
                  return (
                    <div key={group.key} className={BOARD_LINE}>
                      <BoardRows
                        rows={[group.row, ...group.paired]}
                        subtasks={subtasks.below}
                        {...rowProps}
                      />
                    </div>
                  )
                const { goal } = group
                // Finished goals open folded unless the user chose otherwise.
                const collapsed = isCollapsed(goal.id, isTerminalGoalStatus(goal.status))
                return (
                  <GoalGroup
                    key={group.key}
                    goal={goal}
                    rows={group.rows}
                    paired={group.paired}
                    subtasks={subtasks.below}
                    unread={unread.has(goal.host)}
                    visible={visible}
                    collapsed={collapsed}
                    refocus={refocus}
                    onToggle={() => setCollapsed(goal.id, !collapsed)}
                    {...rowProps}
                  />
                )
              })
            ) : total === 0 ? (
              unreadHost || (tasks.isSettled && !pending && !identitiesPending) ? (
                <Placeholder
                  text={
                    unreadHost || (tasks.rows.length === 0 && tasks.hasNextPage)
                      ? UNREAD
                      : `No ${activeOnly ? "active " : ""}tasks${tasks.hasNextPage ? " loaded" : ""}`
                  }
                />
              ) : null
            ) : groupBy === "none" ? (
              // biome-ignore lint/a11y/useSemanticElements: this group is not a form control
              <div role="group" aria-label="All tasks" className={BOARD_LINE}>
                <BoardRows rows={flatOrder(sortable())} namesGoal {...rowProps} />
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
                    {collapsed ? null : <BoardRows rows={rows} inset namesGoal {...rowProps} />}
                  </div>
                )
              })
            )}
            {pending || tasks.pending.length > 0 || identitiesPending ? (
              <div role="status" aria-label="Loading goals">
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

/** The shown subtasks of each parent, by its key, oldest first. */
type Subtasks = ReadonlyMap<string, readonly BoardRow[]>

/** The rows of one group, each with its attention blocks and its subtasks below it. */
function BoardRows({
  rows,
  inset = false,
  namesGoal = false,
  subtasks,
  ...rowProps
}: RowProps & {
  rows: readonly BoardRow[]
  /** The group has a line of its own over its rows. */
  inset?: boolean
  /** No goal line stands over the rows, so each names its goal. */
  namesGoal?: boolean
  /** Where the list draws each subtask below its parent. */
  subtasks?: Subtasks
}) {
  const { tree } = rowProps
  const keys = new Set(rows.map((row) => row.key))
  // The chevron of one parent moves the icon of each row of the list, so the
  // icons stay in one column.
  const gutter = rows.some((row) => subtasks?.has(row.key))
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
  return placed.map(({ row, parent, place: at }) => {
    const nested = !!row.original && keys.has(row.original.key)
    return (
      <RowWithSubtasks
        key={row.key}
        row={row}
        inset={inset}
        gutter={gutter}
        namesGoal={namesGoal}
        // With the tree off, only a row with a line of its own has a place.
        place={tree || at.level > 0 || at.stem ? at : undefined}
        under={nested ? undefined : parent?.task}
        apart={!!row.original && !nested}
        subtasks={subtasks}
        {...rowProps}
      />
    )
  })
}

/** Finished and cancelled parents open folded unless the user chose otherwise. */
function foldedAtFirst(task: TaskRowDto): boolean {
  return task.status === "finished" || task.status === "cancelled"
}

/**
 * One row with its attention blocks below it. The row of a parent has the
 * chevron that folds its subtasks, and stands with their rows in one named
 * group: each of them one level further in, with its own subtasks below it.
 */
function RowWithSubtasks({
  row,
  inset,
  gutter,
  namesGoal = false,
  depth = 0,
  place,
  passing,
  under,
  apart = false,
  subtasks,
  ...rowProps
}: RowProps & {
  row: BoardRow
  inset: boolean
  /** The row keeps the room of a chevron. */
  gutter: boolean
  namesGoal?: boolean
  /** How many levels the row stands below the row of no shown parent. */
  depth?: number
  /** Where the row stands in the tree of its group. */
  place?: TreePlace
  /** The lines of the row that it stands below, which go on past it. */
  passing?: TreePlace
  /** The dependency that the row stands under. */
  under?: TaskRowDto
  /** The row does not stand under its original task. */
  apart?: boolean
  subtasks?: Subtasks
}) {
  const { key, host, task, steps, goal, original } = row
  const { attentionOf, titles, showHost, activeOnly, folds } = rowProps
  const own = attentionOf(host)
  const below = subtasks?.get(key)
  const lane = `task:${task.id}`
  const collapsed = folds.isCollapsed(lane, foldedAtFirst(task))
  // The lines of the tree go on past the blocks and the subtasks of the row.
  const lines = place ?? passing
  const lineage = (
    <>
      <TaskRow
        host={host}
        task={task}
        steps={steps}
        attention={own.byTask.get(task.id)}
        goal={namesGoal ? goal : undefined}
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
        // Only a subtask that stands under no row of its parent links to it.
        parentId={depth === 0 ? (task.parent_id ?? undefined) : undefined}
        showHost={showHost}
        activeOnly={activeOnly}
      />
      <AttentionBlocks
        items={own.blocksByTask.get(task.id)}
        place={lines}
        start={rowStart(inset, gutter)}
      />
      {collapsed
        ? null
        : below?.map((subtask) => (
            <RowWithSubtasks
              key={subtask.key}
              row={subtask}
              inset={inset}
              // Each row below a parent keeps the room of a chevron, so a
              // subtask stands one level after the icon of its parent.
              gutter
              depth={depth + 1}
              passing={lines}
              subtasks={subtasks}
              {...rowProps}
            />
          ))}
    </>
  )
  if (!below) return lineage
  return (
    // biome-ignore lint/a11y/useSemanticElements: this group is not a form control
    <div role="group" aria-label={`${task.title}: Subtasks`} className={BOARD_LINE}>
      {lineage}
    </div>
  )
}

/** One muted line in place of the rows of a group that has none to show. */
function Placeholder({ text }: { text: string }) {
  return (
    <p
      data-goal-placeholder
      className="col-span-full flex h-7 min-w-0 items-center pl-7 text-xs text-muted-foreground"
    >
      <span className="min-w-0 truncate">{text}</span>
    </p>
  )
}

function GoalGroup({
  goal,
  rows,
  paired,
  subtasks,
  unread,
  visible,
  collapsed,
  refocus,
  onToggle,
  ...rowProps
}: RowProps & {
  goal: HostRow<GoalDto>
  rows: BoardRow[]
  /** The reviews and babysits of the goal's tasks. */
  paired: BoardRow[]
  /** The shown subtasks of each parent, which stand below it. */
  subtasks: Subtasks
  /**
   * The goal's host has not given its tasks, or has pages of them left: the
   * goal's counts are not known, and an empty goal is not "No tasks".
   */
  unread: boolean
  visible: (task: TaskRowDto) => boolean
  collapsed: boolean
  refocus: RefObject<string | null>
  onToggle: () => void
}) {
  // The whole host's index; the goal takes its own items out of it. An
  // orchestrator belongs to no task, so it has no row to be flagged on: the
  // goal's own line is the only place it can ask for a person.
  const attention = rowProps.attentionOf(goal.host)
  const orchestrator = attention.byGoal.get(goal.id)
  const tasks = rows.map((row) => row.task)
  const shown = rows.filter((row) => visible(row.task))
  const counts = goalCounts(tasks)
  const label = `${goal.title}: Tasks`

  return (
    // biome-ignore lint/a11y/useSemanticElements: this group is not a form control
    <div role="group" aria-label={label} className={BOARD_LINE}>
      <GoalLine
        goal={goal}
        tasks={tasks}
        unread={unread}
        orchestrator={orchestrator}
        collapsed={collapsed}
        refocus={refocus}
        onToggle={onToggle}
      >
        {collapsed ? (
          <span className="min-w-0 truncate text-muted-foreground">
            {unread ? loadedText(tasks) : goalSummary(tasks)}
          </span>
        ) : unread ? null : (
          <span className="shrink-0 text-muted-foreground">
            {counts.finished}/{counts.pipeline}
          </span>
        )}
      </GoalLine>
      {/* A folded goal shows no block: its line keeps the badge. */}
      {collapsed ? null : <AttentionBlocks items={attention.blocksByGoal.get(goal.id)} />}
      {collapsed ? null : shown.length === 0 ? (
        <Placeholder text={placeholderText(goal, tasks, unread)} />
      ) : (
        <BoardRows rows={[...shown, ...paired]} inset subtasks={subtasks} {...rowProps} />
      )}
    </div>
  )
}

/**
 * The items that name one task or goal, each a block over the board's whole
 * width, directly below its row or line. `min-w-0` and the block's own wrapping
 * keep a long summary from widening the board past its floor.
 */
function AttentionBlocks({
  items,
  place,
  start = 0,
}: {
  items: readonly AttentionItem[] | undefined
  /** Where the row stands in a tree: its lines go on past the blocks. */
  place?: TreePlace
  /** Where the lines start, in rem. */
  start?: number
}) {
  if (!items || items.length === 0) return null
  const lines = place && (place.stem || place.level > 0) ? place : undefined
  return (
    <div
      data-attention-blocks
      className="relative col-span-full min-w-0"
      // The blocks stand at the right of every line that passes them.
      style={
        lines && {
          paddingLeft: `${start + (lines.level + (lines.stem ? 1 : 0)) * LEVEL_REM}rem`,
        }
      }
    >
      {lines && <TreeLines place={lines} start={start} passing />}
      <ul className="min-w-0 border-l-2 border-status-warn pl-3">
        {items.map((item) => (
          <AttentionBlock key={`${item.host}\n${item.id}`} item={item} expanded />
        ))}
      </ul>
    </div>
  )
}

/** The chevron of a goal line or of a section line. */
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

/** The goal's title as a link to its panel, with the rest of the goal in its tooltip. */
function GoalTitle({
  goal,
  tasks,
  unread,
}: {
  goal: HostRow<GoalDto>
  tasks: TaskRowDto[]
  unread: boolean
}) {
  const counts = goalCounts(tasks)
  const repo = goal.repository
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <Link
            to={paths.goal(goal.id, goal.host)}
            className="min-w-0 truncate text-sm font-medium underline-offset-4 hover:underline"
          />
        }
      >
        {goal.title}
      </TooltipTrigger>
      <TooltipContent className="flex-col items-start gap-0.5">
        <span className="font-medium">{goal.title}</span>
        {repo ? (
          <span className="text-background/70">
            {repo.path} [{goal.base_branch || repo.base_branch}]
          </span>
        ) : null}
        <span className="text-background/70">created {formatAbsolute(goal.created_at)}</span>
        <span className="text-background/70">
          {unread
            ? loadedText(tasks)
            : `${counts.finished}/${counts.pipeline} done · ${counts.failed} failed · ${counts.stalled} stalled`}
        </span>
      </TooltipContent>
    </Tooltip>
  )
}

/**
 * A goal's own line, shown at rest: the fold chevron, the title link, the
 * status, what the caller puts in (a count or a summary) and the
 * orchestrator's flag, then the tokens and the cost of the whole goal in their
 * columns, over its rows' own figures.
 */
function GoalLine({
  goal,
  tasks,
  unread,
  orchestrator,
  collapsed,
  refocus,
  onToggle,
  children,
}: {
  goal: HostRow<GoalDto>
  tasks: TaskRowDto[]
  unread: boolean
  orchestrator?: SessionAttention
  collapsed: boolean
  refocus: RefObject<string | null>
  onToggle: () => void
  children: ReactNode
}) {
  const status = GOAL_STATUS_META[goal.status]
  return (
    <div
      data-goal-line
      data-goal-folded={collapsed ? "" : undefined}
      className={cn(BOARD_LINE, "h-7 text-xs")}
    >
      {/* Clipped, so a very narrow board never draws it over the token figure;
          the padding keeps the chevron's and the link's focus rings inside. */}
      <div className="col-span-4 -ml-[3px] flex min-w-0 items-center gap-2 overflow-hidden py-[3px] pl-[3px] whitespace-nowrap">
        <FoldToggle
          lane={goal.id}
          title={goal.title}
          collapsed={collapsed}
          refocus={refocus}
          onToggle={onToggle}
        />
        <GoalTitle goal={goal} tasks={tasks} unread={unread} />
        <StatusIcon icon={status.icon} label={status.label} tone={status.text} />
        {children}
        {orchestrator ? <SessionAttentionBadge size="sm" attention={orchestrator} /> : null}
      </div>
      {/* What the whole goal has cost, by the daemon's own total — the
          orchestrator and every column's agents. The hint behind it names the
          halves and splits the total by who spent it. */}
      <span data-column="tokens" className={cn(COLUMN.tokens, "text-muted-foreground")}>
        <TokenFigure
          usage={goal.usage.total}
          cost={false}
          className={BOARD_FIGURE}
          rows={goalUsageRows(goal.usage, (step) => stepTitle(goal.steps, step))}
        />
      </span>
      <span data-column="cost" className={cn(COLUMN.cost, "text-muted-foreground")}>
        <CostTotal usage={goal.usage.total} />
      </span>
    </div>
  )
}

const UNREAD = "Tasks are not loaded"

/** What a goal says in place of its counts while they are not known. */
function loadedText(tasks: TaskRowDto[]): string {
  return tasks.length === 0 ? UNREAD : `${plural(tasks.length, "task")} loaded`
}

/** What a goal with no shown task says in place of its rows. */
function placeholderText(goal: GoalDto, tasks: TaskRowDto[], unread: boolean): string {
  if (tasks.length === 0 && unread) return UNREAD
  if (tasks.length > 0) return unread ? "No active tasks loaded" : "No active tasks"
  return goal.status === "planning"
    ? "No tasks yet — the orchestrator is still working"
    : "No tasks"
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

/**
 * Where a group sorts. A goal asks for a person when its orchestrator is
 * blocked, one of its agents is, or one of its tasks waits for its approval or failed — the
 * same rule the attention strip lists a task by, so a row and the strip above
 * it never disagree about what is stuck. A task with no goal takes the same
 * rule by its own state.
 */
function groupOrder(group: BoardGroup, attention: ReadonlyMap<Host, BoardAttention>): GroupOrder {
  const of = (host: Host) => attention.get(host) ?? NO_BOARD_ATTENTION
  // A review or babysit may be listed by another host than its group's.
  const flagged = ({ host, task }: BoardRow) =>
    of(host).byTask.has(task.id) || waitsForYou(task) || taskAttentionReason(task) !== null
  if (group.kind === "task") {
    const { task } = group.row
    return {
      needsAttention: [group.row, ...group.paired].some(flagged),
      terminal: task.status === "finished" || task.status === "cancelled",
      updatedAt: task.updated_at,
      id: task.id,
    }
  }
  const { goal, rows, paired } = group
  return {
    needsAttention: of(goal.host).byGoal.has(goal.id) || [...rows, ...paired].some(flagged),
    terminal: isTerminalGoalStatus(goal.status),
    updatedAt: goal.updated_at,
    id: goal.id,
  }
}

/** A row's own key: ids are only unique on the host that minted them. */
function rowKey(host: Host, id: string): string {
  return `${host}\n${id}`
}

/** A listed task as a row of the board: under its goal, or on its own columns. */
function boardRow(row: BoardTask, goal?: HostRow<GoalDto>): BoardRow {
  return {
    key: rowKey(row.host, row.id),
    host: row.host,
    task: { ...row, host: row.executionHost },
    steps: goal ? goal.steps : (row.steps ?? []),
    goal,
    dependsOn: (row.depends_on ?? []).map((id) => rowKey(row.host, id)),
    parentKey: row.parent_id ? rowKey(row.host, row.parent_id) : undefined,
  }
}

/** Group the listed goals' tasks, each on its goal's host. */
function groupByGoal(tasks: BoardTask[], goals: HostRow<GoalDto>[]): Map<string, BoardRow[]> {
  const groups = new Map<string, BoardRow[]>()
  const shown = new Map(goals.map((goal) => [rowKey(goal.host, goal.id), goal]))
  for (const task of tasks) {
    // A task with no goal is a group of its own.
    if (!task.goal_id) continue
    const key = rowKey(task.host, task.goal_id)
    // Only the goals the board shows get a group.
    const goal = shown.get(key)
    if (!goal) continue
    let group = groups.get(key)
    if (!group) {
      group = []
      groups.set(key, group)
    }
    group.push(boardRow(task, goal))
  }
  return groups
}
