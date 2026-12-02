/**
 * The one look of the two Forge tables (026, 028): a list in the manner of
 * the GitHub and Linear lists, one item to a row, read left to right.
 *
 * A row leads with its item, two lines high: the title, then a muted line of
 * facts. The columns after it hold pills and short text on the title's line,
 * and the last column holds the row's control. Every cell is top-aligned, so
 * the first pill, the first session and the age share the title's line.
 *
 * The table is its own container. Below 60rem of it, it stops being a
 * table in its layout and lays each row as a small grid: the item across the
 * whole width, the pill columns under it, and the age and the control on the
 * row's last line. Nothing scrolls sideways and no column is cut, down to
 * the 33.9rem the Forge screen has beside a pinned pane (015 rule 2). Each
 * class spells its 60rem out: Tailwind reads class names from the source
 * text, so a name built at run time draws nothing.
 */

import type { ReactNode } from "react"

import { cn } from "@/lib/format"

/**
 * The frame around a Forge table: the container its width is read from, and
 * the narrow layout of the rows the table draws itself — its header, its
 * loading rows, its empty row and a group's heading.
 */
export const FORGE_TABLE = [
  // The narrow layout starts below 60rem of table: the width where the wide
  // columns, each pill row on one line, stop fitting.
  "@container/forge",
  "@max-[60rem]/forge:[&_table]:block @max-[60rem]/forge:[&_tbody]:block",
  // The column headings name nothing once the columns fold into one.
  "@max-[60rem]/forge:[&_thead]:sr-only",
  // A row the table draws itself is one column, and a loading row two lines.
  "@max-[60rem]/forge:[&_tbody>tr:not([data-forge-row])]:grid",
  "@max-[60rem]/forge:[&_tbody>tr:not([data-forge-row])>td:nth-child(n+3)]:hidden",
].join(" ")

/** A heading cell: small, muted, on the cells' own inset. */
export const HEAD = "h-9 px-3 text-xs font-medium text-muted-foreground"

/**
 * A row of items: in the narrow layout a grid of the item's width, the age
 * and the control, which each cell takes its place in.
 */
export const ROW = [
  "@max-[60rem]/forge:grid @max-[60rem]/forge:grid-cols-[minmax(0,1fr)_auto_auto]",
  "@max-[60rem]/forge:items-center @max-[60rem]/forge:gap-x-3 @max-[60rem]/forge:gap-y-2",
  "@max-[60rem]/forge:px-3 @max-[60rem]/forge:py-2.5 @max-[60rem]/forge:[&>td]:p-0",
].join(" ")

/** A cell of a row: top-aligned, on the table's inset. */
export const CELL = "px-3 py-2.5 align-top"

/** A cell that takes a line of its own in the narrow layout. */
export const LINE = "@max-[60rem]/forge:col-span-full"

/** A cell with nothing to show, which takes no line in the narrow layout. */
export const NO_LINE = "@max-[60rem]/forge:hidden"

/** The item cell: the widest, and the one that wraps. */
export const ITEM_CELL = cn(CELL, LINE, "w-full min-w-56 whitespace-normal")

/** The title of an item, on the first line of its row. */
export function ItemTitle({ children }: { children: ReactNode }) {
  return <span className="text-sm leading-5 font-medium [overflow-wrap:anywhere]">{children}</span>
}

/** The muted line of facts under an item's title, each fact apart from the next. */
function ItemFacts({ children }: { children: ReactNode }) {
  return (
    <span className="flex min-w-0 flex-wrap items-center gap-x-1.5 gap-y-0.5 text-xs leading-4 text-muted-foreground">
      {children}
    </span>
  )
}

/** The mark between two facts of {@link ItemFacts}. */
export function FactGap() {
  return <span aria-hidden="true">·</span>
}

/** The item cell's two lines: the title, then its facts. */
export function Item({ title, facts }: { title: ReactNode; facts: ReactNode }) {
  return (
    <div className="flex min-w-0 flex-col gap-1">
      {title}
      <ItemFacts>{facts}</ItemFacts>
    </div>
  )
}

/**
 * The pills of a cell, on the title's line. `inline` keeps them on that one
 * line while the table is wide; in the narrow layout they always wrap.
 */
export function Pills({ children, inline = false }: { children: ReactNode; inline?: boolean }) {
  return (
    <div
      className={cn(
        "flex min-h-5 flex-wrap items-center gap-1",
        inline && "@min-[60rem]/forge:flex-nowrap",
      )}
    >
      {children}
    </div>
  )
}

/** The cell of the age and other short facts, right-aligned on the title's line. */
export const ACTIVITY_CELL = cn(CELL, "text-right")

/** The short facts of {@link ACTIVITY_CELL}. */
export function Activity({ children }: { children: ReactNode }) {
  return (
    <div className="flex h-5 items-center justify-end gap-3 text-xs whitespace-nowrap text-muted-foreground tabular-nums">
      {children}
    </div>
  )
}

/**
 * A host label in a row: it wraps inside its cell, never past it, so a long
 * host name stays whole to read and never widens its column.
 */
export const ROW_HOST =
  "h-auto min-h-5 max-w-full justify-start text-left whitespace-normal [overflow-wrap:anywhere]"

/** The control cell, the last one, as narrow as its control. */
export const CONTROL_CELL = cn(CELL, "w-0 py-2 pl-0 text-right @max-[60rem]/forge:w-auto")
