/**
 * The lines that join a task to the ones under it, on a goals board drawn as a
 * tree: each stands under the state icon of the task above, and turns to the
 * icon of the task below. They are decoration; the row's hidden hints name the
 * task it stands under.
 */

import { cn } from "@/lib/format"

/** Where a row stands in the tree of its group. */
export interface TreePlace {
  /** How many levels the row is indented. */
  level: number
  /**
   * For each level up to the row's own, whether its line goes on below the
   * row. The line of the row's own level always reaches the row.
   */
  through: boolean[]
  /** A task stands under this one, so a line starts at its icon. */
  stem: boolean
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
        const own = level === place.level && !passing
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
      {place.level > 0 && !passing && (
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
