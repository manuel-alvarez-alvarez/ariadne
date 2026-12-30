/**
 * The columns of the goals board, and the line that names them.
 *
 * The board is one grid and each line a subgrid of it, so a column is as wide
 * as its widest cell down the whole board: Task, Goal, Host, Workflow, Tokens,
 * Cost, Updated, PR and the row's menu. A cell names its column with a class
 * of {@link COLUMN}, which also says at which width of the board (not of the
 * window) the column hides whole. A column with nothing in it takes no width;
 * there is no column gap, and each cell past the first pads itself.
 *
 * The title, the state, the pipeline marks, the tokens and the cost stay at
 * every width. The tokens and the cost never shrink below their widest figure,
 * and the Workflow column is at least `--board-marks` wide, the marks of the
 * longest workflow on the board ({@link boardMarksWidth}). Below 60rem the
 * step names hide and the column is that wide exactly. The task's title alone
 * gives up its width. On the narrowest board the app draws (33.9rem, a pinned
 * inspector beside it) all of them fit.
 */

import { cn } from "@/lib/format"
import { pipelineWidth } from "./pipeline"

export const BOARD_COLUMNS =
  "grid grid-cols-[minmax(0,1fr)_auto_auto_minmax(var(--board-marks,0rem),12rem)_max-content_max-content_auto_auto_auto] @max-[60rem]/board:grid-cols-[minmax(0,1fr)_auto_auto_var(--board-marks,0rem)_max-content_max-content_auto_auto_auto] gap-x-0"

/** The container whose width the columns follow: the board, not the window. */
export const BOARD_CONTAINER = "@container/board"

/** A line that takes the board's columns: a row, its link, a goal's own line. */
export const BOARD_LINE = "col-span-full grid grid-cols-subgrid items-center"

/** Where each column stands, and the board's width below which it hides. */
export const COLUMN = {
  title: "col-start-1 min-w-0",
  goal: "col-start-2 max-w-[10rem] min-w-0 pl-3 @max-[54rem]/board:hidden",
  host: "col-start-3 max-w-[6.75rem] min-w-0 pl-3 @max-[50rem]/board:hidden",
  steps: "col-start-4 min-w-0 pl-3",
  tokens: "col-start-5 pl-3 text-right whitespace-nowrap",
  cost: "col-start-6 pl-3 text-right whitespace-nowrap",
  updated: "col-start-7 pl-3 text-right whitespace-nowrap @max-[46rem]/board:hidden",
  pr: "col-start-8 min-w-0 pl-3 @max-[40rem]/board:hidden",
  menu: "col-start-9 px-1",
}

/** Where the state icon of a row stands, in rem: under a goal's title, or at the edge. */
export const rowStart = (inset: boolean) => (inset ? 1.75 : 0.3125)

/** What a model name needs to say something on a board too narrow for more. */
const MODEL_REM = 7

/**
 * The Workflow column's floor, in rem, for a board whose tasks have workflows
 * of these many steps; a task with none (0) shows a model name.
 */
export function boardMarksWidth(workflows: readonly number[]): number {
  if (workflows.length === 0) return 0
  // The cell's own `pl-3` on top of the widest one.
  return Math.max(...workflows.map((count) => pipelineWidth(count) || MODEL_REM)) + 0.75
}

/** The names of the columns, in one line that stays at the top of the list. */
export function BoardHead({
  goal,
  host,
}: {
  /** The rows name their goals: no goal line stands over them. */
  goal: boolean
  /** A row names its host. */
  host: boolean
}) {
  return (
    <div
      data-board-head
      className={cn(
        BOARD_LINE,
        "sticky top-11 z-20 h-6 border-b bg-background text-xs font-medium whitespace-nowrap text-muted-foreground",
      )}
    >
      <span className={cn(COLUMN.title, "pl-1")}>Task</span>
      {goal && <span className={COLUMN.goal}>Goal</span>}
      {host && <span className={COLUMN.host}>Host</span>}
      <span className={cn(COLUMN.steps, "truncate")}>Workflow</span>
      <span className={COLUMN.tokens}>Tokens</span>
      <span className={COLUMN.cost}>Cost</span>
      <span className={COLUMN.updated}>Updated</span>
      <span className={COLUMN.pr}>PR</span>
    </div>
  )
}
