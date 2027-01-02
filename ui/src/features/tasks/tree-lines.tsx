/**
 * The lines that join a task to the ones under it, on a tasks board drawn as a
 * tree: each stands under the state icon of the task above, and turns to the
 * icon of the task below. Where the indent grows no further, the two icons
 * stand in one column and the line goes straight down. They are decoration; the row's hidden hints name the
 * task it stands under.
 */

import { cn } from "@/lib/format"

/** Where a row stands in the tree of its group. */
export interface TreePlace {
  /** How many levels the row is indented. */
  level: number
  /**
   * How a line reaches the row's icon from the task it stands under: with a
   * turn from the level before, or straight from the row above at the deepest
   * level. None at the top, and none where the two rows cannot be joined.
   */
  join?: "turn" | "straight"
  /** For each level up to the row's own, whether its line goes on below the row. */
  through: boolean[]
  /** A line goes from the icon of this row to a task under it. */
  stem: boolean
}

/** The lines of a row that go on past the rows below it, and where they start. */
export interface PassingLines {
  place: TreePlace
  /** Where a row with no indent has its icon, in rem. */
  start: number
  /** How many levels the row stands below the row of no shown parent. */
  depth: number
}

/** One level of indent, in rem. */
export const LEVEL_REM = 1
/** From the start of a state icon (`size-3.5`) to its middle, in rem. */
const ICON_MIDDLE_REM = 0.4375

const LINE = "absolute bg-muted-foreground/40"

/**
 * The lines of one row, laid over its start. `start` is where a row with no
 * indent has its icon, in rem. With `passing`, only the lines that go on below
 * the row: those of what stands between the row and the next one.
 */
export function TreeLines({
  place,
  start,
  passing = false,
}: {
  place: TreePlace
  start: number
  passing?: boolean
}) {
  const x = (level: number) => `${start + (level - 1) * LEVEL_REM + ICON_MIDDLE_REM}rem`
  return (
    <span aria-hidden data-tree-lines className="pointer-events-none absolute inset-y-0 left-0">
      {place.through.map((through, index) => {
        const level = index + 1
        const own = level === place.level && place.join === "turn" && !passing
        if (!through && !own) return null
        return (
          <span
            key={level}
            data-tree-line={level}
            style={{ left: x(level) }}
            className={cn(LINE, "top-0 w-px", through ? "bottom-0" : "bottom-1/2")}
          />
        )
      })}
      {place.join === "straight" && !passing && (
        <span
          data-tree-straight
          style={{ left: x(place.level + 1) }}
          className={cn(LINE, "top-0 bottom-[calc(50%+0.4375rem)] w-px")}
        />
      )}
      {place.join === "turn" && !passing && (
        <span
          data-tree-turn
          style={{ left: x(place.level), width: `${LEVEL_REM - ICON_MIDDLE_REM}rem` }}
          className={cn(LINE, "top-1/2 h-px")}
        />
      )}
      {place.stem && (
        <span
          data-tree-stem
          style={{ left: x(place.level + 1) }}
          className={cn(LINE, "bottom-0 w-px", passing ? "top-0" : "top-[calc(50%+0.4375rem)]")}
        />
      )}
    </span>
  )
}
