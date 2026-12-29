/** Item titles, facts and pills shared by the Forge tabs. */

import type { ReactNode } from "react"

import { cn } from "@/lib/format"

/** A cell that takes a line of its own in the narrow layout. */
export const LINE = "@max-[60rem]/table:col-span-full"

/** A cell with nothing to show, which takes no line in the narrow layout. */
export const NO_LINE = "@max-[60rem]/table:hidden"

/** The item cell: the widest, and the one that wraps. */
export const ITEM_CELL = cn(LINE, "w-full min-w-56 whitespace-normal")

/** The title of an item, on the first line of its row. */
export function ItemTitle({ children }: { children: ReactNode }) {
  return <span className="leading-5 font-medium [overflow-wrap:anywhere]">{children}</span>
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
        inline && "@min-[60rem]/table:flex-nowrap",
      )}
    >
      {children}
    </div>
  )
}

/** The short facts right-aligned on the title's line. */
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
