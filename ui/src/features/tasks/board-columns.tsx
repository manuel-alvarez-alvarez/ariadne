/**
 * The columns of the tasks board, and the line that names them.
 *
 * The board is one grid and each line a subgrid of it, so a column is as wide
 * as its widest cell down the whole board: Task, Parent, Host, Workflow, Tokens,
 * Cost, Updated, PR and the row's menu. A cell names its column with a class
 * of {@link COLUMN}, which also says at which width of the board (not of the
 * window) the column hides whole. A column with nothing in it takes no width;
 * there is no column gap, and each cell past the first pads itself.
 *
 * The title, the state, the pipeline marks, the tokens and the cost stay at
 * every width. The tokens and the cost never shrink below their widest figure.
 * The Workflow column takes the marks of the longest workflow on the board
 * ({@link boardMarksWidth}, as `--board-marks`), and from 60rem up room for a
 * step name too, up to 30% of the board. The task's title gives up its width
 * for it, down to `--board-title` ({@link boardTitleWidth}); then the marks
 * shrink to the width of the cell, which is a container of its own. So any
 * number of steps fits on the narrowest board the app draws (33.9rem, a pinned
 * inspector beside it).
 */

import { cn } from "@/lib/format"
import { pipelineWidth } from "./pipeline"
import { LEVEL_REM } from "./tree-lines"

export const BOARD_COLUMNS =
  "grid grid-cols-[minmax(var(--board-title,0rem),1fr)_auto_auto_minmax(max(4.5rem,min(11rem,var(--board-marks,0rem)_+_4rem)),min(max(12rem,var(--board-marks,0rem)_+_4rem),30cqw))_max-content_max-content_auto_auto_auto] @max-[60rem]/board:grid-cols-[minmax(var(--board-title,0rem),1fr)_auto_auto_minmax(4.5rem,min(var(--board-marks,0rem),30cqw))_max-content_max-content_auto_auto_auto] gap-x-0"

/** The container whose width the columns follow: the board, not the window. */
export const BOARD_CONTAINER = "@container/board"

/** A line that takes the board's columns: a row, its link, a section's own line. */
export const BOARD_LINE = "col-span-full grid grid-cols-subgrid items-center"

/** Where each column stands, and the board's width below which it hides. */
export const COLUMN = {
  title: "col-start-1 min-w-0",
  parent: "col-start-2 max-w-[10rem] min-w-0 pl-3 @max-[54rem]/board:hidden",
  host: "col-start-3 max-w-[6.75rem] min-w-0 pl-3 @max-[50rem]/board:hidden",
  steps: "col-start-4 min-w-0 pl-3 @max-[44rem]/board:pl-2",
  tokens: "col-start-5 pl-3 text-right whitespace-nowrap @max-[44rem]/board:pl-2",
  cost: "col-start-6 pl-3 text-right whitespace-nowrap @max-[44rem]/board:pl-2",
  updated: "col-start-7 pl-3 text-right whitespace-nowrap @max-[46rem]/board:hidden",
  pr: "col-start-8 min-w-0 pl-3 @max-[40rem]/board:hidden",
  menu: "col-start-9 px-1",
}

/**
 * The token figure of a line: on a narrow board the output goes under the input, in the 28 px.
 * It ends above the width where the PR column shows, so that the marks never lose both at once.
 */
export const BOARD_FIGURE =
  "@max-[44rem]/board:flex-col @max-[44rem]/board:items-end @max-[44rem]/board:gap-0 @max-[44rem]/board:leading-3"

/** The room of the chevron of a parent, before the state icon of its row, in rem. */
export const FOLD_REM = 1.25
/** A subtask row is indented no further than this many levels. */
const SUBTASK_LEVELS = 4

/**
 * Where the state icon of a row stands, in rem: under the title of a section, or at the
 * edge. With `gutter`, after the room of a chevron: a row of its list has one,
 * and the icons of the list stay in one column.
 */
const rowStart = (inset: boolean, gutter = false) =>
  (inset ? 1.75 : 0.3125) + (gutter ? FOLD_REM : 0)

/** {@link rowStart} of a row that stands `depth` levels below a row with no shown parent. */
export const levelStart = (inset: boolean, gutter: boolean, depth: number) =>
  rowStart(inset, gutter) + Math.min(depth, SUBTASK_LEVELS) * LEVEL_REM

/** What a model name needs to say something on a board too narrow for more. */
const MODEL_REM = 7
/** The one mark of a review or babysit and the name of the operation, whole. */
const OPERATION_REM = 4.5

/** The most that the Task column keeps from the marks on the narrowest board, in rem. */
const WIDEST_TITLE_REM = 15

/**
 * The least width of the Task column, in rem: the icon of a row under a
 * section line, some words of the title, the dot of the attention badge and the
 * dependency mark, and on a board drawn as a tree its four levels of indent.
 * `depth` is how many levels the deepest subtask row stands below its parent:
 * the column keeps their indent and the room of the chevrons too, so the
 * indentation takes its width from the title alone.
 */
export function boardTitleWidth(tree: boolean, depth = 0): number {
  const subtasks = depth > 0 ? FOLD_REM + Math.min(depth, SUBTASK_LEVELS) * LEVEL_REM : 0
  return Math.min((tree ? 13.5 : 11) + subtasks, WIDEST_TITLE_REM)
}

/**
 * What the Workflow column wants, in rem, for a board whose tasks have
 * workflows of these many steps; a task with none (0) shows a model name.
 * `operations` says that a row of it names a review or a babysit, and `counts`
 * is the widest that the subtask counts of one row are.
 */
export function boardMarksWidth(
  workflows: readonly number[],
  operations: boolean,
  counts = 0,
): number {
  if (workflows.length === 0) return 0
  // The cell's own `pl-3` on top of the widest one.
  const widths = workflows.map((count) => pipelineWidth(count) || MODEL_REM)
  return Math.max(...widths, operations ? OPERATION_REM : 0) + counts + 0.75
}

/** The names of the columns, in one line that stays at the top of the list. */
export function BoardHead({
  parent,
  host,
}: {
  /** The rows name their parents: no row stands under its own. */
  parent: boolean
  /** A row names its host. */
  host: boolean
}) {
  return (
    <div
      data-board-head
      className={cn(
        BOARD_LINE,
        "sticky top-0 z-20 h-6 border-b bg-background text-xs font-medium whitespace-nowrap text-muted-foreground",
      )}
    >
      <span className={cn(COLUMN.title, "pl-1")}>Task</span>
      {parent && <span className={COLUMN.parent}>Parent</span>}
      {host && <span className={COLUMN.host}>Host</span>}
      <span className={COLUMN.steps}>Workflow</span>
      <span className={COLUMN.tokens}>Tokens</span>
      <span className={COLUMN.cost}>Cost</span>
      <span className={COLUMN.updated}>Updated</span>
      <span className={COLUMN.pr}>PR</span>
    </div>
  )
}
